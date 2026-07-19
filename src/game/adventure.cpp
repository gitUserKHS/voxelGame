#include "koa/game/adventure.hpp"
#include <algorithm>
#include <array>
#include <bit>
#include <cmath>
#include <deque>
#include <limits>
#include <numbers>
#include <stdexcept>
#include <type_traits>

namespace koa {
namespace {

constexpr std::uint32_t kManifestMagic = 0x4C414F4BU; // KOAL
constexpr std::uint32_t kJournalMagic = 0x4A414F4BU;  // KOAJ
constexpr std::uint16_t kStateVersion = 1;
constexpr std::size_t kHeaderBytes = 16;

void appendU8(std::vector<std::byte>& out, std::uint8_t value) {
  out.push_back(static_cast<std::byte>(value));
}
void appendU16(std::vector<std::byte>& out, std::uint16_t value) {
  for (int i = 0; i < 2; ++i) appendU8(out, static_cast<std::uint8_t>(value >> (i * 8)));
}
void appendU32(std::vector<std::byte>& out, std::uint32_t value) {
  for (int i = 0; i < 4; ++i) appendU8(out, static_cast<std::uint8_t>(value >> (i * 8)));
}
void appendU64(std::vector<std::byte>& out, std::uint64_t value) {
  for (int i = 0; i < 8; ++i) appendU8(out, static_cast<std::uint8_t>(value >> (i * 8)));
}
void appendI32(std::vector<std::byte>& out, std::int32_t value) {
  appendU32(out, std::bit_cast<std::uint32_t>(value));
}
void appendF64(std::vector<std::byte>& out, double value) {
  appendU64(out, std::bit_cast<std::uint64_t>(value));
}
void appendString(std::vector<std::byte>& out, std::string_view value) {
  appendU16(out, static_cast<std::uint16_t>(value.size()));
  for (const char ch : value) appendU8(out, static_cast<std::uint8_t>(ch));
}

std::uint32_t crc32(std::span<const std::byte> bytes) {
  std::uint32_t crc = 0xffffffffU;
  for (const std::byte byte : bytes) {
    crc ^= std::to_integer<std::uint8_t>(byte);
    for (int bit = 0; bit < 8; ++bit) {
      crc = (crc >> 1) ^ (0xedb88320U & (0U - (crc & 1U)));
    }
  }
  return ~crc;
}

std::vector<std::byte> wrapState(std::uint32_t magic, const std::vector<std::byte>& payload) {
  std::vector<std::byte> result;
  result.reserve(kHeaderBytes + payload.size());
  appendU32(result, magic);
  appendU16(result, kStateVersion);
  appendU16(result, 0);
  appendU32(result, static_cast<std::uint32_t>(payload.size()));
  appendU32(result, crc32(payload));
  result.insert(result.end(), payload.begin(), payload.end());
  return result;
}

class ByteReader {
public:
  explicit ByteReader(std::span<const std::byte> bytes) : bytes_(bytes) {}

  std::optional<std::uint8_t> u8() {
    if (cursor_ >= bytes_.size()) return std::nullopt;
    return std::to_integer<std::uint8_t>(bytes_[cursor_++]);
  }
  std::optional<std::uint16_t> u16() {
    std::uint16_t value{};
    for (int i = 0; i < 2; ++i) {
      const auto byte = u8(); if (!byte) return std::nullopt;
      value |= static_cast<std::uint16_t>(*byte) << (i * 8);
    }
    return value;
  }
  std::optional<std::uint32_t> u32() {
    std::uint32_t value{};
    for (int i = 0; i < 4; ++i) {
      const auto byte = u8(); if (!byte) return std::nullopt;
      value |= static_cast<std::uint32_t>(*byte) << (i * 8);
    }
    return value;
  }
  std::optional<std::uint64_t> u64() {
    std::uint64_t value{};
    for (int i = 0; i < 8; ++i) {
      const auto byte = u8(); if (!byte) return std::nullopt;
      value |= static_cast<std::uint64_t>(*byte) << (i * 8);
    }
    return value;
  }
  std::optional<std::int32_t> i32() {
    const auto value = u32();
    return value ? std::optional<std::int32_t>(std::bit_cast<std::int32_t>(*value)) : std::nullopt;
  }
  std::optional<double> f64() {
    const auto value = u64();
    return value ? std::optional<double>(std::bit_cast<double>(*value)) : std::nullopt;
  }
  std::optional<std::string> string(std::size_t maximumLength) {
    const auto length = u16();
    if (!length || *length > maximumLength || cursor_ + *length > bytes_.size()) return std::nullopt;
    std::string result;
    result.reserve(*length);
    for (std::uint16_t i = 0; i < *length; ++i) result.push_back(static_cast<char>(*u8()));
    return result;
  }
  bool finished() const noexcept { return cursor_ == bytes_.size(); }

private:
  std::span<const std::byte> bytes_;
  std::size_t cursor_{};
};

std::optional<std::span<const std::byte>> unwrapState(
    std::span<const std::byte> bytes, std::uint32_t expectedMagic) {
  if (bytes.size() < kHeaderBytes) return std::nullopt;
  ByteReader header(bytes.first(kHeaderBytes));
  const auto magic = header.u32();
  const auto version = header.u16();
  const auto reserved = header.u16();
  const auto payloadLength = header.u32();
  const auto checksum = header.u32();
  if (!magic || !version || !reserved || !payloadLength || !checksum ||
      *magic != expectedMagic || *version != kStateVersion || *reserved != 0 ||
      *payloadLength != bytes.size() - kHeaderBytes) return std::nullopt;
  const auto payload = bytes.subspan(kHeaderBytes);
  if (crc32(payload) != *checksum) return std::nullopt;
  return payload;
}

bool validId(std::string_view id, bool allowEmpty = false) {
  if (id.empty()) return allowEmpty;
  if (id.size() > 48) return false;
  for (const unsigned char ch : id) {
    if ((ch >= 'a' && ch <= 'z') || (ch >= '0' && ch <= '9') ||
        ch == '.' || ch == '_' || ch == '-') continue;
    return false;
  }
  return true;
}

bool validPhotoPath(std::string_view path) {
  return !path.empty() && path.size() <= 260 && path.find("..") == std::string_view::npos &&
         path.front() != '/' && path.front() != '\\' && path.find(':') == std::string_view::npos;
}

std::uint64_t splitmix64(std::uint64_t value) {
  value += 0x9e3779b97f4a7c15ULL;
  value = (value ^ (value >> 30)) * 0xbf58476d1ce4e5b9ULL;
  value = (value ^ (value >> 27)) * 0x94d049bb133111ebULL;
  return value ^ (value >> 31);
}

double unitFromHash(std::uint64_t value) {
  return static_cast<double>(value >> 11) * (1.0 / 9007199254740992.0);
}

std::uint8_t biomeBit(Biome biome) {
  const auto index = static_cast<std::uint8_t>(biome);
  return index < kBiomeCount ? static_cast<std::uint8_t>(1U << index) : 0;
}

std::uint8_t toolBit(BuildTool tool) {
  const auto index = static_cast<std::uint8_t>(tool);
  return index < static_cast<std::uint8_t>(BuildTool::Count)
      ? static_cast<std::uint8_t>(1U << index) : 0;
}

double normalizedTicks(double ticks) {
  if (!std::isfinite(ticks)) return 0.0;
  ticks = std::fmod(ticks, 24000.0);
  return ticks < 0.0 ? ticks + 24000.0 : ticks;
}

double circularTickDistance(double a, double b) {
  const double direct = std::abs(normalizedTicks(a) - normalizedTicks(b));
  return std::min(direct, 24000.0 - direct);
}

struct RelativeVoxel { int x{}, y{}, z{}; BlockId block{Air}; };

void addVoxel(std::vector<RelativeVoxel>& out, int x, int y, int z, BlockId block) {
  out.push_back({x, y, z, block});
}

std::array<std::vector<RelativeVoxel>, static_cast<std::size_t>(LandmarkKind::Count)>
makeLandmarkTemplates() {
  std::array<std::vector<RelativeVoxel>, static_cast<std::size_t>(LandmarkKind::Count)> templates;

  auto& dawn = templates[static_cast<std::size_t>(LandmarkKind::DawnShrine)];
  for (int z = -4; z <= 4; ++z) for (int x = -4; x <= 4; ++x) {
    const bool rim = std::abs(x) == 4 || std::abs(z) == 4;
    addVoxel(dawn, x, 0, z, rim ? SunTile : Limestone);
  }
  for (const auto p : std::array<IVec3, 4>{{{-3,1,-3},{3,1,-3},{-3,1,3},{3,1,3}}}) {
    for (int y = 1; y <= 5; ++y) addVoxel(dawn, p.x, y, p.z, y == 3 ? SunTile : RuneWood);
  }
  for (int x = -3; x <= 3; ++x) {
    addVoxel(dawn, x, 6, -3, SunTile); addVoxel(dawn, x, 6, 3, SunTile);
  }
  for (int z = -3; z <= 3; ++z) {
    addVoxel(dawn, -3, 6, z, SunTile); addVoxel(dawn, 3, 6, z, SunTile);
  }
  addVoxel(dawn, 0, 1, 0, Moonstone); addVoxel(dawn, 0, 4, 0, AmberLantern);

  auto& moon = templates[static_cast<std::size_t>(LandmarkKind::MoonWell)];
  for (int z = -5; z <= 5; ++z) for (int x = -5; x <= 5; ++x) {
    const int r2 = x*x + z*z;
    if (r2 <= 25 && r2 >= 15) addVoxel(moon, x, 0, z, Moonstone);
    else if (r2 < 15) addVoxel(moon, x, 0, z, Water);
  }
  for (const auto p : std::array<IVec3, 4>{{{-4,1,0},{4,1,0},{0,1,-4},{0,1,4}}}) {
    for (int y = 1; y <= 3; ++y) addVoxel(moon, p.x, y, p.z, StarGlass);
    addVoxel(moon, p.x, 4, p.z, Moonstone);
  }
  addVoxel(moon, 0, 1, 0, Tideglass);

  auto& arch = templates[static_cast<std::size_t>(LandmarkKind::SkyArch)];
  for (int y = 0; y <= 7; ++y) {
    addVoxel(arch, -5, y, 0, Cloudstone); addVoxel(arch, 5, y, 0, Cloudstone);
    if (y < 4) { addVoxel(arch, -4, y, 0, Cloudstone); addVoxel(arch, 4, y, 0, Cloudstone); }
  }
  for (int x = -5; x <= 5; ++x) {
    const int rise = static_cast<int>(std::llround(std::sqrt(std::max(0, 25 - x*x)) * 0.55));
    addVoxel(arch, x, 8 + rise, 0, x == 0 ? PrismTile : Cloudstone);
  }
  for (int x = -7; x <= 7; ++x) addVoxel(arch, x, 0, 0, Cloudstone);

  auto& observatory = templates[static_cast<std::size_t>(LandmarkKind::RuinedObservatory)];
  for (int z = -6; z <= 6; ++z) for (int x = -6; x <= 6; ++x) {
    const int r2 = x*x + z*z;
    if (r2 <= 36) addVoxel(observatory, x, 0, z, (x+z)%5 == 0 ? PrismTile : MossBrick);
    if (r2 >= 30 && r2 <= 40 && !(x > 1 && z < -2)) {
      addVoxel(observatory, x, 1, z, Limestone);
      if ((x + 2*z) % 3 != 0) addVoxel(observatory, x, 2, z, Limestone);
    }
  }
  for (int y = 1; y <= 4; ++y) addVoxel(observatory, 0, y, 0, RuneWood);
  for (int i = 0; i <= 5; ++i) addVoxel(observatory, i, 4 + i/2, 0, StarGlass);

  auto& elder = templates[static_cast<std::size_t>(LandmarkKind::ElderTreeSanctuary)];
  for (int z = -5; z <= 5; ++z) for (int x = -5; x <= 5; ++x) {
    if (x*x + z*z <= 25) addVoxel(elder, x, 0, z, MossBrick);
  }
  for (int y = 1; y <= 10; ++y) {
    addVoxel(elder, 0, y, 0, RuneWood);
    if (y <= 5) { addVoxel(elder, 1, y, 0, RuneWood); addVoxel(elder, 0, y, 1, RuneWood); }
  }
  for (int y = 7; y <= 12; ++y) for (int z = -5; z <= 5; ++z) for (int x = -5; x <= 5; ++x) {
    const int distance = x*x + z*z + (y-9)*(y-9)*2;
    if (distance <= 27 && (x + y + z) % 5 != 0) addVoxel(elder, x, y, z, Silverleaf);
  }
  for (const auto p : std::array<IVec3, 4>{{{-4,6,0},{4,7,1},{1,6,-4},{-1,7,4}}}) {
    for (int y = p.y; y >= 2; --y) addVoxel(elder, p.x, y, p.z, BloomingVine);
  }

  auto& grotto = templates[static_cast<std::size_t>(LandmarkKind::CrystalGrotto)];
  for (int z = -6; z <= 6; ++z) for (int x = -6; x <= 6; ++x) {
    const int r2 = x*x + z*z;
    if (r2 <= 36) addVoxel(grotto, x, 0, z, Deepslate);
    if (r2 >= 28 && r2 <= 40) {
      const int wallHeight = 2 + ((x*x + 3*z*z) % 5);
      for (int y = 1; y <= wallHeight; ++y) addVoxel(grotto, x, y, z, Deepslate);
    }
  }
  for (const auto p : std::array<IVec3, 7>{{{-3,1,-2},{2,1,-3},{4,1,1},{-4,1,2},{0,1,3},{1,1,0},{-1,1,1}}}) {
    const int height = 2 + positiveMod(p.x*7 + p.z*11, 4);
    for (int y = 1; y <= height; ++y) addVoxel(grotto, p.x, y, p.z,
        y == height ? GlowCrystal : PrismTile);
  }

  return templates;
}

const auto& landmarkTemplates() {
  static const auto templates = makeLandmarkTemplates();
  return templates;
}

void setWorldBlock(Section& section, int worldX, int worldY, int worldZ, BlockId block) {
  if (worldY < kWorldMinY || worldY > kWorldMaxY) return;
  if (floorDiv(worldX, kSectionSize) != section.coord.x ||
      floorDiv(worldY, kSectionSize) != section.coord.y ||
      floorDiv(worldZ, kSectionSize) != section.coord.z) return;
  section.set(positiveMod(worldX, kSectionSize), positiveMod(worldY, kSectionSize),
              positiveMod(worldZ, kSectionSize), block);
}

bool sectionIntersects(const Section& section, const BlockBounds& bounds) {
  const std::int64_t minX = static_cast<std::int64_t>(section.coord.x) * kSectionSize;
  const std::int64_t minY = static_cast<std::int64_t>(section.coord.y) * kSectionSize;
  const std::int64_t minZ = static_cast<std::int64_t>(section.coord.z) * kSectionSize;
  return bounds.maximum.x >= minX && bounds.minimum.x < minX + kSectionSize &&
         bounds.maximum.y >= minY && bounds.minimum.y < minY + kSectionSize &&
         bounds.maximum.z >= minZ && bounds.minimum.z < minZ + kSectionSize;
}

std::vector<std::string> sortedStrings(const std::unordered_set<std::string>& values) {
  std::vector<std::string> sorted(values.begin(), values.end());
  std::sort(sorted.begin(), sorted.end());
  return sorted;
}

} // namespace

bool BlockBounds::valid() const noexcept {
  return minimum.x <= maximum.x && minimum.y <= maximum.y && minimum.z <= maximum.z;
}

bool BlockBounds::contains(IVec3 position) const noexcept {
  return valid() && position.x >= minimum.x && position.x <= maximum.x &&
         position.y >= minimum.y && position.y <= maximum.y &&
         position.z >= minimum.z && position.z <= maximum.z;
}

std::string_view landmarkKindId(LandmarkKind kind) noexcept {
  constexpr std::array<std::string_view, static_cast<std::size_t>(LandmarkKind::Count)> ids{{
    "dawn_shrine", "moon_well", "sky_arch", "ruined_observatory",
    "elder_tree_sanctuary", "crystal_grotto"}};
  const auto index = static_cast<std::size_t>(kind);
  return index < ids.size() ? ids[index] : std::string_view{};
}

bool LandmarkManifest::valid() const noexcept {
  if (landmarks.size() != kAdventureLandmarkCount) return false;
  std::array<int, static_cast<std::size_t>(LandmarkKind::Count)> kindCounts{};
  std::unordered_set<std::string> ids;
  for (const auto& landmark : landmarks) {
    const auto kind = static_cast<std::size_t>(landmark.kind);
    if (kind >= kindCounts.size() || !validId(landmark.id) || !ids.insert(landmark.id).second ||
        landmark.anchor.y < kWorldMinY || landmark.anchor.y > kWorldMaxY ||
        !landmark.buildZone.valid() || !std::isfinite(landmark.discoveryRadius) ||
        landmark.discoveryRadius < 1.0 || landmark.discoveryRadius > 128.0) return false;
    const std::int64_t sx = static_cast<std::int64_t>(landmark.buildZone.maximum.x) - landmark.buildZone.minimum.x + 1;
    const std::int64_t sy = static_cast<std::int64_t>(landmark.buildZone.maximum.y) - landmark.buildZone.minimum.y + 1;
    const std::int64_t sz = static_cast<std::int64_t>(landmark.buildZone.maximum.z) - landmark.buildZone.minimum.z + 1;
    if (sx < 1 || sy < 1 || sz < 1 || sx > 32 || sy > 32 || sz > 32) return false;
    ++kindCounts[kind];
  }
  if (std::any_of(kindCounts.begin(), kindCounts.end(), [](int count) { return count != 2; })) return false;
  for (std::size_t a = 0; a < landmarks.size(); ++a) {
    const double ax = static_cast<double>(landmarks[a].anchor.x - spawn.x);
    const double az = static_cast<double>(landmarks[a].anchor.z - spawn.z);
    const double distance = std::hypot(ax, az);
    if (!((distance >= 192.0 && distance <= 512.0) ||
          (distance >= 640.0 && distance <= 1280.0))) return false;
    for (std::size_t b = a + 1; b < landmarks.size(); ++b) {
      const double dx = static_cast<double>(landmarks[a].anchor.x) - landmarks[b].anchor.x;
      const double dz = static_cast<double>(landmarks[a].anchor.z) - landmarks[b].anchor.z;
      if (std::hypot(dx, dz) < 160.0) return false;
    }
  }
  return true;
}

LandmarkManifest LandmarkPlanner::plan(
    std::uint64_t seed, IVec3 spawn, const SurfaceHeight& surfaceHeight) {
  if (!surfaceHeight) throw std::invalid_argument("landmark planner needs a surface-height query");
  LandmarkManifest manifest;
  manifest.seed = seed;
  manifest.spawn = spawn;
  manifest.landmarks.reserve(kAdventureLandmarkCount);
  const double baseAngle = unitFromHash(splitmix64(seed ^ 0x4b6f614c616e64ULL)) *
                           (2.0 * std::numbers::pi);
  for (std::size_t kindIndex = 0;
       kindIndex < static_cast<std::size_t>(LandmarkKind::Count); ++kindIndex) {
    for (int ring = 0; ring < 2; ++ring) {
      const auto hash = splitmix64(seed ^ (kindIndex * 0x9e3779b97f4a7c15ULL) ^
                                   (static_cast<std::uint64_t>(ring) << 48));
      const int radius = ring == 0
          ? 194 + static_cast<int>(hash % 317ULL)
          : 642 + static_cast<int>(hash % 637ULL);
      const double jitter = (unitFromHash(splitmix64(hash)) - 0.5) * 0.04;
      const double angle = baseAngle +
          (static_cast<double>(kindIndex) + (ring == 0 ? 0.0 : 0.5)) *
              (2.0 * std::numbers::pi / 6.0) + jitter;
      const int x = spawn.x + static_cast<int>(std::llround(std::cos(angle) * radius));
      const int z = spawn.z + static_cast<int>(std::llround(std::sin(angle) * radius));
      const int y = std::clamp(surfaceHeight(x, z) + 1, kWorldMinY + 2, kWorldMaxY - 20);
      const int zoneCenterX = x + static_cast<int>(std::llround(std::cos(angle) * 18.0));
      const int zoneCenterZ = z + static_cast<int>(std::llround(std::sin(angle) * 18.0));
      LandmarkRecord record;
      record.kind = static_cast<LandmarkKind>(kindIndex);
      record.id = "landmark." + std::string(landmarkKindId(record.kind)) +
                  (ring == 0 ? ".near" : ".far");
      record.anchor = {x, y, z};
      record.buildZone = {{zoneCenterX - 7, y + 1, zoneCenterZ - 7},
                          {zoneCenterX + 8, y + 16, zoneCenterZ + 8}};
      manifest.landmarks.push_back(std::move(record));
    }
  }
  if (!manifest.valid()) throw std::runtime_error("deterministic landmark plan violated placement invariants");
  return manifest;
}

LandmarkManifest LandmarkPlanner::plan(
    std::uint64_t seed, IVec3 spawn, const TerrainGenerator& terrain) {
  return plan(seed, spawn, [&terrain](int x, int z) { return terrain.surfaceHeight(x, z); });
}

void LandmarkTemplateLibrary::applyToSection(
    const LandmarkManifest& manifest, Section& section) {
  if (!manifest.valid()) return;
  for (const auto& landmark : manifest.landmarks) {
    if (sectionIntersects(section, landmark.buildZone)) {
      const auto& zone = landmark.buildZone;
      for (int y = zone.minimum.y; y <= zone.maximum.y; ++y) {
        for (int z = zone.minimum.z; z <= zone.maximum.z; ++z) {
          for (int x = zone.minimum.x; x <= zone.maximum.x; ++x) {
            setWorldBlock(section, x, y, z, Air);
          }
        }
      }
      for (int z = zone.minimum.z; z <= zone.maximum.z; ++z) {
        for (int x = zone.minimum.x; x <= zone.maximum.x; ++x) {
          setWorldBlock(section, x, zone.minimum.y - 1, z, MossBrick);
        }
      }
    }
    const auto& voxels = landmarkTemplates()[static_cast<std::size_t>(landmark.kind)];
    for (const auto& voxel : voxels) {
      setWorldBlock(section, landmark.anchor.x + voxel.x, landmark.anchor.y + voxel.y,
                    landmark.anchor.z + voxel.z, voxel.block);
    }
  }
}

std::vector<std::byte> LandmarkManifest::serialize() const {
  if (!valid()) return {};
  std::vector<std::byte> payload;
  appendU64(payload, seed);
  appendI32(payload, spawn.x); appendI32(payload, spawn.y); appendI32(payload, spawn.z);
  appendU8(payload, static_cast<std::uint8_t>(landmarks.size()));
  for (const auto& landmark : landmarks) {
    appendString(payload, landmark.id);
    appendU8(payload, static_cast<std::uint8_t>(landmark.kind));
    appendI32(payload, landmark.anchor.x); appendI32(payload, landmark.anchor.y); appendI32(payload, landmark.anchor.z);
    appendI32(payload, landmark.buildZone.minimum.x); appendI32(payload, landmark.buildZone.minimum.y); appendI32(payload, landmark.buildZone.minimum.z);
    appendI32(payload, landmark.buildZone.maximum.x); appendI32(payload, landmark.buildZone.maximum.y); appendI32(payload, landmark.buildZone.maximum.z);
    appendF64(payload, landmark.discoveryRadius);
  }
  return wrapState(kManifestMagic, payload);
}

std::optional<LandmarkManifest> LandmarkManifest::deserialize(std::span<const std::byte> bytes) {
  const auto payload = unwrapState(bytes, kManifestMagic);
  if (!payload) return std::nullopt;
  ByteReader reader(*payload);
  LandmarkManifest result;
  const auto seedValue = reader.u64();
  const auto sx = reader.i32(), sy = reader.i32(), sz = reader.i32();
  const auto count = reader.u8();
  if (!seedValue || !sx || !sy || !sz || !count || *count != kAdventureLandmarkCount) return std::nullopt;
  result.seed = *seedValue; result.spawn = {*sx, *sy, *sz};
  result.landmarks.reserve(*count);
  for (std::uint8_t i = 0; i < *count; ++i) {
    LandmarkRecord record;
    const auto id = reader.string(48); const auto kind = reader.u8();
    const auto ax = reader.i32(), ay = reader.i32(), az = reader.i32();
    const auto minX = reader.i32(), minY = reader.i32(), minZ = reader.i32();
    const auto maxX = reader.i32(), maxY = reader.i32(), maxZ = reader.i32();
    const auto radius = reader.f64();
    if (!id || !kind || !ax || !ay || !az || !minX || !minY || !minZ ||
        !maxX || !maxY || !maxZ || !radius) return std::nullopt;
    record.id = *id; record.kind = static_cast<LandmarkKind>(*kind);
    record.anchor = {*ax, *ay, *az};
    record.buildZone = {{*minX, *minY, *minZ}, {*maxX, *maxY, *maxZ}};
    record.discoveryRadius = *radius;
    result.landmarks.push_back(std::move(record));
  }
  if (!reader.finished() || !result.valid()) return std::nullopt;
  return result;
}

bool JournalState::discoverBiome(Biome biome) noexcept {
  const std::uint8_t bit = biomeBit(biome);
  if (bit == 0 || (biomeMask_ & bit) != 0) return false;
  biomeMask_ = static_cast<std::uint8_t>(biomeMask_ | bit);
  return true;
}

bool JournalState::discoverLandmark(std::string_view id, LandmarkKind kind) {
  if (!validId(id) || static_cast<std::size_t>(kind) >= static_cast<std::size_t>(LandmarkKind::Count)) return false;
  return landmarks_.try_emplace(std::string(id), kind).second;
}

bool JournalState::isLandmarkDiscovered(std::string_view id) const {
  return landmarks_.find(std::string(id)) != landmarks_.end();
}

void JournalState::addTravelDistance(double blocks) noexcept {
  if (std::isfinite(blocks) && blocks > 0.0) travelDistance_ += blocks;
}

void JournalState::recordBuild(
    BuildTool tool, std::size_t placedBlocksInBuildZone,
    std::span<const BlockId> usedBlocks) {
  const std::uint8_t bit = toolBit(tool);
  if (bit != 0) toolMask_ = static_cast<std::uint8_t>(toolMask_ | bit);
  if (placedBlocksInBuildZone > 0) {
    buildZoneBlockCount_ += placedBlocksInBuildZone;
    if (buildOperationCount_ != std::numeric_limits<std::uint32_t>::max()) ++buildOperationCount_;
  }
  for (const BlockId block : usedBlocks) {
    if (block > Air && block < BlockCount && block != Bedrock) buildBlocks_.insert(block);
  }
}

bool JournalState::recordPhoto(PhotoRecord photo) {
  if (photos_.size() >= kMaximumJournalPhotos || !validPhotoPath(photo.relativePath) ||
      !validPhotoPath(photo.thumbnailPath) || !validId(photo.landmarkId, true) ||
      biomeBit(photo.biome) == 0 || !std::isfinite(photo.position.x) ||
      !std::isfinite(photo.position.y) || !std::isfinite(photo.position.z) ||
      !std::isfinite(photo.worldTicks) || !std::isfinite(photo.distanceFromHome) ||
      photo.distanceFromHome < 0.0) return false;
  photo.worldTicks = normalizedTicks(photo.worldTicks);
  photos_.push_back(std::move(photo));
  return true;
}

void JournalState::setTutorialStep(std::uint8_t step) noexcept {
  tutorialStep_ = std::min<std::uint8_t>(step, 6);
}

std::size_t JournalState::discoveredBiomeCount() const noexcept {
  return std::popcount(static_cast<unsigned int>(biomeMask_));
}

std::size_t JournalState::discoveredLandmarkKindCount() const noexcept {
  std::uint8_t kinds{};
  for (const auto& [_, kind] : landmarks_) {
    const auto index = static_cast<std::uint8_t>(kind);
    if (index < static_cast<std::uint8_t>(LandmarkKind::Count))
      kinds = static_cast<std::uint8_t>(kinds | (1U << index));
  }
  return std::popcount(static_cast<unsigned int>(kinds));
}

bool JournalState::usedTool(BuildTool tool) const noexcept {
  const std::uint8_t bit = toolBit(tool);
  return bit != 0 && (toolMask_ & bit) != 0;
}

bool JournalState::hasGoldenHourLandmarkPhoto() const noexcept {
  return std::any_of(photos_.begin(), photos_.end(), [](const PhotoRecord& photo) {
    return !photo.landmarkId.empty() &&
           (circularTickDistance(photo.worldTicks, 0.0) <= 1500.0 ||
            circularTickDistance(photo.worldTicks, 12000.0) <= 1500.0);
  });
}

std::size_t JournalState::photographedBiomeCount() const noexcept {
  std::uint8_t mask{};
  for (const auto& photo : photos_) mask = static_cast<std::uint8_t>(mask | biomeBit(photo.biome));
  return std::popcount(static_cast<unsigned int>(mask));
}

bool JournalState::hasHomePhoto() const noexcept {
  return std::any_of(photos_.begin(), photos_.end(),
                     [](const PhotoRecord& photo) { return photo.nearBeacon; });
}

bool JournalState::hasFarPhoto() const noexcept {
  return std::any_of(photos_.begin(), photos_.end(),
                     [](const PhotoRecord& photo) { return photo.distanceFromHome >= 512.0; });
}

bool JournalState::completeChallenge(std::string_view id) {
  return validId(id) && completedChallenges_.insert(std::string(id)).second;
}

bool JournalState::unlockContent(std::string_view id) {
  return validId(id) && unlockedContent_.insert(std::string(id)).second;
}

bool JournalState::challengeCompleted(std::string_view id) const {
  return completedChallenges_.find(std::string(id)) != completedChallenges_.end();
}

bool JournalState::contentUnlocked(std::string_view id) const {
  return unlockedContent_.find(std::string(id)) != unlockedContent_.end();
}

std::vector<std::byte> JournalState::serialize() const {
  if (landmarks_.size() > kAdventureLandmarkCount || photos_.size() > kMaximumJournalPhotos ||
      completedChallenges_.size() > kAdventureChallengeCount ||
      unlockedContent_.size() > kAdventureChallengeCount) return {};
  std::vector<std::byte> payload;
  appendU8(payload, biomeMask_);
  appendU8(payload, toolMask_);
  appendU8(payload, tutorialStep_);
  appendU8(payload, 0);
  appendU32(payload, buildOperationCount_);
  appendU64(payload, buildZoneBlockCount_);
  appendF64(payload, travelDistance_);

  std::vector<std::pair<std::string, LandmarkKind>> landmarks(landmarks_.begin(), landmarks_.end());
  std::sort(landmarks.begin(), landmarks.end(), [](const auto& a, const auto& b) { return a.first < b.first; });
  appendU8(payload, static_cast<std::uint8_t>(landmarks.size()));
  for (const auto& [id, kind] : landmarks) {
    if (!validId(id)) return {};
    appendString(payload, id); appendU8(payload, static_cast<std::uint8_t>(kind));
  }

  std::vector<BlockId> buildBlocks(buildBlocks_.begin(), buildBlocks_.end());
  std::sort(buildBlocks.begin(), buildBlocks.end());
  appendU16(payload, static_cast<std::uint16_t>(buildBlocks.size()));
  for (const BlockId block : buildBlocks) appendU16(payload, block);

  appendU8(payload, static_cast<std::uint8_t>(photos_.size()));
  for (const auto& photo : photos_) {
    if (!validPhotoPath(photo.relativePath) || !validPhotoPath(photo.thumbnailPath) ||
        !validId(photo.landmarkId, true)) return {};
    appendString(payload, photo.relativePath); appendString(payload, photo.thumbnailPath);
    appendF64(payload, photo.position.x); appendF64(payload, photo.position.y); appendF64(payload, photo.position.z);
    appendF64(payload, normalizedTicks(photo.worldTicks));
    appendU8(payload, static_cast<std::uint8_t>(photo.biome));
    appendString(payload, photo.landmarkId);
    appendF64(payload, photo.distanceFromHome);
    appendU8(payload, photo.nearBeacon ? 1 : 0);
  }

  const auto completed = sortedStrings(completedChallenges_);
  appendU8(payload, static_cast<std::uint8_t>(completed.size()));
  for (const auto& id : completed) { if (!validId(id)) return {}; appendString(payload, id); }
  const auto unlocked = sortedStrings(unlockedContent_);
  appendU8(payload, static_cast<std::uint8_t>(unlocked.size()));
  for (const auto& id : unlocked) { if (!validId(id)) return {}; appendString(payload, id); }
  return wrapState(kJournalMagic, payload);
}

std::optional<JournalState> JournalState::deserialize(std::span<const std::byte> bytes) {
  const auto payload = unwrapState(bytes, kJournalMagic);
  if (!payload) return std::nullopt;
  ByteReader reader(*payload);
  JournalState result;
  const auto biomes = reader.u8(), tools = reader.u8(), tutorial = reader.u8(), reserved = reader.u8();
  const auto operations = reader.u32();
  const auto zoneBlocks = reader.u64();
  const auto travel = reader.f64();
  constexpr std::uint8_t validBiomeMask = static_cast<std::uint8_t>((1U << kBiomeCount) - 1U);
  constexpr std::uint8_t validToolMask = static_cast<std::uint8_t>((1U << static_cast<unsigned>(BuildTool::Count)) - 1U);
  if (!biomes || !tools || !tutorial || !reserved || !operations || !zoneBlocks || !travel ||
      (*biomes & ~validBiomeMask) != 0 || (*tools & ~validToolMask) != 0 ||
      *tutorial > 6 || *reserved != 0 || !std::isfinite(*travel) || *travel < 0.0) return std::nullopt;
  result.biomeMask_ = *biomes; result.toolMask_ = *tools; result.tutorialStep_ = *tutorial;
  result.buildOperationCount_ = *operations; result.buildZoneBlockCount_ = *zoneBlocks;
  result.travelDistance_ = *travel;

  const auto landmarkCount = reader.u8();
  if (!landmarkCount || *landmarkCount > kAdventureLandmarkCount) return std::nullopt;
  for (std::uint8_t i = 0; i < *landmarkCount; ++i) {
    const auto id = reader.string(48); const auto kind = reader.u8();
    if (!id || !kind || !result.discoverLandmark(*id, static_cast<LandmarkKind>(*kind))) return std::nullopt;
  }

  const auto buildBlockCount = reader.u16();
  if (!buildBlockCount || *buildBlockCount > BlockCount) return std::nullopt;
  for (std::uint16_t i = 0; i < *buildBlockCount; ++i) {
    const auto block = reader.u16();
    if (!block || *block == Air || *block == Bedrock || *block >= BlockCount ||
        !result.buildBlocks_.insert(*block).second) return std::nullopt;
  }

  const auto photoCount = reader.u8();
  if (!photoCount || *photoCount > kMaximumJournalPhotos) return std::nullopt;
  for (std::uint8_t i = 0; i < *photoCount; ++i) {
    PhotoRecord photo;
    const auto path = reader.string(260), thumbnail = reader.string(260);
    const auto x = reader.f64(), y = reader.f64(), z = reader.f64(), ticks = reader.f64();
    const auto biome = reader.u8(); const auto landmark = reader.string(48);
    const auto distance = reader.f64(); const auto nearBeacon = reader.u8();
    if (!path || !thumbnail || !x || !y || !z || !ticks || !biome || !landmark ||
        !distance || !nearBeacon || *nearBeacon > 1) return std::nullopt;
    photo.relativePath = *path; photo.thumbnailPath = *thumbnail;
    photo.position = {*x, *y, *z}; photo.worldTicks = *ticks;
    photo.biome = static_cast<Biome>(*biome); photo.landmarkId = *landmark;
    photo.distanceFromHome = *distance; photo.nearBeacon = *nearBeacon != 0;
    if (!result.recordPhoto(std::move(photo))) return std::nullopt;
  }

  const auto completedCount = reader.u8();
  if (!completedCount || *completedCount > kAdventureChallengeCount) return std::nullopt;
  for (std::uint8_t i = 0; i < *completedCount; ++i) {
    const auto id = reader.string(48);
    if (!id || !result.completeChallenge(*id)) return std::nullopt;
  }
  const auto unlockedCount = reader.u8();
  if (!unlockedCount || *unlockedCount > kAdventureChallengeCount) return std::nullopt;
  for (std::uint8_t i = 0; i < *unlockedCount; ++i) {
    const auto id = reader.string(48);
    if (!id || !result.unlockContent(*id)) return std::nullopt;
  }
  if (!reader.finished()) return std::nullopt;
  return result;
}

std::vector<std::string> LandmarkDiscoveryTracker::update(
    const LandmarkManifest& manifest, const JournalState& journal,
    DVec3 playerPosition, double deltaSeconds,
    const ExactGpuSectionVisible& exactGpuSectionVisible) {
  std::vector<std::string> discoveries;
  if (!manifest.valid() || !std::isfinite(playerPosition.x) ||
      !std::isfinite(playerPosition.y) || !std::isfinite(playerPosition.z) ||
      !std::isfinite(deltaSeconds) || deltaSeconds <= 0.0) return discoveries;
  const double dwellContribution = std::min(deltaSeconds, 0.25);
  for (const auto& landmark : manifest.landmarks) {
    if (journal.isLandmarkDiscovered(landmark.id)) {
      dwellSeconds_.erase(landmark.id); announced_.erase(landmark.id); continue;
    }
    if (announced_.contains(landmark.id)) continue;
    const double dx = playerPosition.x - (static_cast<double>(landmark.anchor.x) + 0.5);
    const double dy = playerPosition.y - (static_cast<double>(landmark.anchor.y) + 0.5);
    const double dz = playerPosition.z - (static_cast<double>(landmark.anchor.z) + 0.5);
    const SectionCoord section{floorDiv(landmark.anchor.x, kSectionSize),
                               floorDiv(landmark.anchor.y, kSectionSize),
                               floorDiv(landmark.anchor.z, kSectionSize)};
    const bool closeEnough = dx*dx + dy*dy + dz*dz <=
                             landmark.discoveryRadius * landmark.discoveryRadius;
    const bool exactlyVisible = exactGpuSectionVisible && exactGpuSectionVisible(section);
    if (!closeEnough || !exactlyVisible) {
      dwellSeconds_.erase(landmark.id);
      continue;
    }
    double& dwell = dwellSeconds_[landmark.id];
    dwell += dwellContribution;
    if (dwell >= 1.0) {
      discoveries.push_back(landmark.id);
      announced_.insert(landmark.id);
      dwellSeconds_.erase(landmark.id);
    }
  }
  return discoveries;
}

std::span<const ChallengeDefinition, kAdventureChallengeCount>
ChallengeEngine::definitions() noexcept {
  static constexpr std::array<ChallengeDefinition, kAdventureChallengeCount> definitions{{
    {"journal.first_landmark", "decor.moonstone", Moonstone},
    {"journal.three_landmark_kinds", "decor.star_glass", StarGlass},
    {"journal.biome_wanderer", "decor.tideglass", Tideglass},
    {"journal.all_landmarks", "decor.sun_tile", SunTile},
    {"builder.first_sanctuary", "decor.moss_brick", MossBrick},
    {"builder.material_harmony", "decor.rune_wood", RuneWood},
    {"builder.shape_apprentice", "decor.cloudstone", Cloudstone},
    {"builder.grand_work", "decor.prism_tile", PrismTile},
    {"builder.tool_master", "decor.amber_lantern", AmberLantern},
    {"photo.golden_hour_landmark", "decor.blooming_vine", BloomingVine},
    {"photo.biome_album", "decor.silverleaf", Silverleaf},
    {"photo.home_and_far", "decor.dream_sand", DreamSand}
  }};
  return definitions;
}

ChallengeUpdate ChallengeEngine::evaluate(JournalState& journal) {
  const std::array<bool, kAdventureChallengeCount> complete{{
    journal.discoveredLandmarkCount() >= 1,
    journal.discoveredLandmarkKindCount() >= 3,
    journal.discoveredBiomeCount() >= 5 && journal.travelDistance() >= 1000.0,
    journal.discoveredLandmarkCount() >= kAdventureLandmarkCount,
    journal.buildZoneBlockCount() >= 64,
    journal.distinctBuildBlockCount() >= 8,
    journal.usedTool(BuildTool::Line) && journal.usedTool(BuildTool::Plane) &&
      journal.usedTool(BuildTool::Box),
    journal.buildZoneBlockCount() >= 512,
    journal.buildOperationCount() >= 10 && journal.usedTool(BuildTool::Single) &&
      journal.usedTool(BuildTool::Brush) && journal.usedTool(BuildTool::Line) &&
      journal.usedTool(BuildTool::Plane) && journal.usedTool(BuildTool::Box),
    journal.hasGoldenHourLandmarkPhoto(),
    journal.photographedBiomeCount() >= 4,
    journal.hasHomePhoto() && journal.hasFarPhoto()
  }};
  ChallengeUpdate update;
  const auto allDefinitions = definitions();
  for (std::size_t i = 0; i < complete.size(); ++i) {
    if (!complete[i]) continue;
    const auto& definition = allDefinitions[i];
    if (journal.completeChallenge(definition.id)) update.completed.emplace_back(definition.id);
    if (journal.unlockContent(definition.rewardContentId)) update.unlocked.emplace_back(definition.rewardContentId);
  }
  return update;
}

bool ChallengeEngine::isBlockUnlocked(const JournalState& journal, BlockId block) noexcept {
  if (block == Air || block == Bedrock || block >= BlockCount) return false;
  if (!isAdventureDecoration(block)) return true;
  for (const auto& definition : definitions()) {
    if (definition.rewardBlock == block) return journal.contentUnlocked(definition.rewardContentId);
  }
  return false;
}

BuildValidationResult BuildChallengeValidator::validate(
    World& world, const BlockRegistry& blocks, const BlockBounds& zone,
    const BuildRequirement& requirement) {
  BuildValidationResult result;
  if (!zone.valid()) return result;
  const std::int64_t sx = static_cast<std::int64_t>(zone.maximum.x) - zone.minimum.x + 1;
  const std::int64_t sy = static_cast<std::int64_t>(zone.maximum.y) - zone.minimum.y + 1;
  const std::int64_t sz = static_cast<std::int64_t>(zone.maximum.z) - zone.minimum.z + 1;
  if (sx < 1 || sy < 1 || sz < 1 || sx > 32 || sy > 32 || sz > 32 ||
      sx * sy * sz > 32768) return result;

  std::unordered_set<IVec3, IVec3Hash> occupied;
  std::unordered_set<BlockId> distinct;
  occupied.reserve(static_cast<std::size_t>(std::min<std::int64_t>(sx * sy * sz, 4096)));
  int minimumY = std::numeric_limits<int>::max();
  int maximumY = std::numeric_limits<int>::min();
  for (int y = zone.minimum.y; y <= zone.maximum.y; ++y) {
    if (y < kWorldMinY || y > kWorldMaxY) continue;
    for (int z = zone.minimum.z; z <= zone.maximum.z; ++z) {
      for (int x = zone.minimum.x; x <= zone.maximum.x; ++x) {
        const BlockId block = world.getBlock(x, y, z, false);
        if (block == Air || block >= BlockCount) continue;
        const IVec3 position{x, y, z};
        occupied.insert(position); distinct.insert(block);
        minimumY = std::min(minimumY, y); maximumY = std::max(maximumY, y);
        if (blocks.get(block).emission > 0.0f) result.hasLight = true;
      }
    }
  }
  result.blockCount = occupied.size();
  result.distinctBlocks = distinct.size();
  result.heightSpan = occupied.empty() ? 0 : maximumY - minimumY + 1;

  const std::array<IVec3, 7> anchorCells{{
    requirement.anchor,
    {requirement.anchor.x+1, requirement.anchor.y, requirement.anchor.z},
    {requirement.anchor.x-1, requirement.anchor.y, requirement.anchor.z},
    {requirement.anchor.x, requirement.anchor.y+1, requirement.anchor.z},
    {requirement.anchor.x, requirement.anchor.y-1, requirement.anchor.z},
    {requirement.anchor.x, requirement.anchor.y, requirement.anchor.z+1},
    {requirement.anchor.x, requirement.anchor.y, requirement.anchor.z-1}}};
  result.touchesAnchor = std::any_of(anchorCells.begin(), anchorCells.end(),
      [&occupied](const IVec3& cell) { return occupied.contains(cell); });

  if (!occupied.empty()) {
    std::unordered_set<IVec3, IVec3Hash> visited;
    std::deque<IVec3> queue;
    queue.push_back(*occupied.begin()); visited.insert(*occupied.begin());
    constexpr std::array<IVec3, 6> neighbors{{
      {1,0,0},{-1,0,0},{0,1,0},{0,-1,0},{0,0,1},{0,0,-1}}};
    while (!queue.empty()) {
      const IVec3 current = queue.front(); queue.pop_front();
      for (const auto& offset : neighbors) {
        const IVec3 next{current.x + offset.x, current.y + offset.y, current.z + offset.z};
        if (occupied.contains(next) && visited.insert(next).second) queue.push_back(next);
      }
    }
    result.connected = visited.size() == occupied.size();
  }

  result.passed = result.blockCount >= requirement.minimumBlocks &&
                  result.distinctBlocks >= requirement.minimumDistinctBlocks &&
                  result.heightSpan >= requirement.minimumHeightSpan &&
                  (!requirement.requireConnected || result.connected) &&
                  (!requirement.requireAnchorTouch || result.touchesAnchor) &&
                  (!requirement.requireLight || result.hasLight);
  return result;
}

} // namespace koa
