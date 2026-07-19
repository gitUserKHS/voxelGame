#include "koa/app/world_catalog.hpp"

#include <algorithm>
#include <array>
#include <bit>
#include <charconv>
#include <chrono>
#include <cmath>
#include <fstream>
#include <iomanip>
#include <limits>
#include <random>
#include <span>
#include <sstream>
#include <system_error>
#include <utility>

#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif

namespace koa::app {
namespace {

constexpr std::uint32_t kStateVersion = 1;
constexpr std::size_t kEnvelopeHeaderBytes = 24;
constexpr std::size_t kMaxStateFileBytes = 1024 * 1024;
constexpr std::array<std::uint8_t, 8> kMetadataMagic{'K', 'O', 'A', 'W', 'M', 'E', 'T', 'A'};
constexpr std::array<std::uint8_t, 8> kSessionMagic{'K', 'O', 'A', 'S', 'E', 'S', 'S', '1'};

std::string_view trimAscii(std::string_view value) noexcept {
  constexpr std::string_view whitespace = " \t\r\n";
  const auto first = value.find_first_not_of(whitespace);
  if (first == std::string_view::npos) return {};
  const auto last = value.find_last_not_of(whitespace);
  return value.substr(first, last - first + 1);
}

bool validUtf8(std::string_view text, std::size_t* codepoints = nullptr) noexcept {
  std::size_t count = 0;
  for (std::size_t offset = 0; offset < text.size();) {
    const auto lead = static_cast<std::uint8_t>(text[offset]);
    std::uint32_t value = 0;
    std::size_t length = 0;
    if (lead <= 0x7f) {
      value = lead;
      length = 1;
    } else if (lead >= 0xc2 && lead <= 0xdf) {
      value = lead & 0x1fu;
      length = 2;
    } else if (lead >= 0xe0 && lead <= 0xef) {
      value = lead & 0x0fu;
      length = 3;
    } else if (lead >= 0xf0 && lead <= 0xf4) {
      value = lead & 0x07u;
      length = 4;
    } else {
      return false;
    }
    if (offset + length > text.size()) return false;
    for (std::size_t index = 1; index < length; ++index) {
      const auto continuation = static_cast<std::uint8_t>(text[offset + index]);
      if ((continuation & 0xc0u) != 0x80u) return false;
      value = (value << 6u) | (continuation & 0x3fu);
    }
    if ((length == 3 && value < 0x800u) || (length == 4 && value < 0x10000u) ||
        value > 0x10ffffu || (value >= 0xd800u && value <= 0xdfffu)) {
      return false;
    }
    if (value < 0x20u || value == 0x7fu) return false;
    ++count;
    offset += length;
  }
  if (codepoints) *codepoints = count;
  return true;
}

bool validMetadata(const WorldMetadata& metadata) noexcept {
  if (!isValidWorldId(metadata.id) || !isValidWorldName(metadata.name)) return false;
  if (metadata.generatorId == "natural-v2") return metadata.presetId == "classic";
  if (metadata.generatorId != "adventure-v1") return false;
  return metadata.presetId == "balanced" || metadata.presetId == "highlands" ||
         metadata.presetId == "archipelago";
}

class ByteWriter {
public:
  void u8(std::uint8_t value) { bytes_.push_back(value); }
  void u16(std::uint16_t value) {
    u8(static_cast<std::uint8_t>(value));
    u8(static_cast<std::uint8_t>(value >> 8u));
  }
  void u32(std::uint32_t value) {
    for (int shift = 0; shift < 32; shift += 8) u8(static_cast<std::uint8_t>(value >> shift));
  }
  void u64(std::uint64_t value) {
    for (int shift = 0; shift < 64; shift += 8) u8(static_cast<std::uint8_t>(value >> shift));
  }
  void f64(double value) { u64(std::bit_cast<std::uint64_t>(value)); }
  bool string(std::string_view value) {
    if (value.size() > std::numeric_limits<std::uint16_t>::max()) return false;
    u16(static_cast<std::uint16_t>(value.size()));
    bytes_.insert(bytes_.end(), value.begin(), value.end());
    return true;
  }
  void append(std::span<const std::uint8_t> bytes) {
    bytes_.insert(bytes_.end(), bytes.begin(), bytes.end());
  }
  const std::vector<std::uint8_t>& bytes() const noexcept { return bytes_; }
  std::vector<std::uint8_t> take() noexcept { return std::move(bytes_); }

private:
  std::vector<std::uint8_t> bytes_;
};

class ByteReader {
public:
  explicit ByteReader(std::span<const std::uint8_t> bytes) : bytes_(bytes) {}

  bool u8(std::uint8_t& value) {
    if (remaining() < 1) return false;
    value = bytes_[offset_++];
    return true;
  }
  bool u16(std::uint16_t& value) {
    std::uint8_t low = 0, high = 0;
    if (!u8(low) || !u8(high)) return false;
    value = static_cast<std::uint16_t>(low | (static_cast<std::uint16_t>(high) << 8u));
    return true;
  }
  bool u32(std::uint32_t& value) {
    value = 0;
    for (int shift = 0; shift < 32; shift += 8) {
      std::uint8_t part = 0;
      if (!u8(part)) return false;
      value |= static_cast<std::uint32_t>(part) << shift;
    }
    return true;
  }
  bool u64(std::uint64_t& value) {
    value = 0;
    for (int shift = 0; shift < 64; shift += 8) {
      std::uint8_t part = 0;
      if (!u8(part)) return false;
      value |= static_cast<std::uint64_t>(part) << shift;
    }
    return true;
  }
  bool f64(double& value) {
    std::uint64_t bits = 0;
    if (!u64(bits)) return false;
    value = std::bit_cast<double>(bits);
    return true;
  }
  bool string(std::string& value, std::size_t maximumBytes) {
    std::uint16_t length = 0;
    if (!u16(length) || length > maximumBytes || remaining() < length) return false;
    value.assign(reinterpret_cast<const char*>(bytes_.data() + offset_), length);
    offset_ += length;
    return true;
  }
  std::size_t remaining() const noexcept { return bytes_.size() - offset_; }

private:
  std::span<const std::uint8_t> bytes_;
  std::size_t offset_{};
};

std::uint32_t crc32(std::span<const std::uint8_t> bytes) noexcept {
  std::uint32_t crc = 0xffffffffu;
  for (const auto byte : bytes) {
    crc ^= byte;
    for (int bit = 0; bit < 8; ++bit) {
      const std::uint32_t mask = 0u - (crc & 1u);
      crc = (crc >> 1u) ^ (0xedb88320u & mask);
    }
  }
  return ~crc;
}

std::vector<std::uint8_t> makeEnvelope(const std::array<std::uint8_t, 8>& magic,
                                       std::span<const std::uint8_t> payload) {
  if (payload.size() > std::numeric_limits<std::uint32_t>::max()) return {};
  ByteWriter writer;
  writer.append(magic);
  writer.u32(kStateVersion);
  writer.u32(static_cast<std::uint32_t>(payload.size()));
  writer.u32(crc32(payload));
  writer.u32(0);
  writer.append(payload);
  return writer.take();
}

std::optional<std::span<const std::uint8_t>> envelopePayload(
    const std::vector<std::uint8_t>& bytes, const std::array<std::uint8_t, 8>& magic) noexcept {
  if (bytes.size() < kEnvelopeHeaderBytes ||
      !std::equal(magic.begin(), magic.end(), bytes.begin())) {
    return std::nullopt;
  }
  ByteReader reader(std::span<const std::uint8_t>(bytes).subspan(8, 16));
  std::uint32_t version = 0, payloadSize = 0, storedCrc = 0, reserved = 1;
  if (!reader.u32(version) || !reader.u32(payloadSize) || !reader.u32(storedCrc) ||
      !reader.u32(reserved) || version != kStateVersion || reserved != 0 ||
      payloadSize != bytes.size() - kEnvelopeHeaderBytes) {
    return std::nullopt;
  }
  const auto payload = std::span<const std::uint8_t>(bytes).subspan(kEnvelopeHeaderBytes);
  if (crc32(payload) != storedCrc) return std::nullopt;
  return payload;
}

std::optional<std::vector<std::uint8_t>> readFile(const std::filesystem::path& path) {
  std::error_code error;
  const auto size = std::filesystem::file_size(path, error);
  if (error || size > kMaxStateFileBytes) return std::nullopt;
  std::ifstream input(path, std::ios::binary);
  if (!input) return std::nullopt;
  std::vector<std::uint8_t> bytes(static_cast<std::size_t>(size));
  if (!bytes.empty()) input.read(reinterpret_cast<char*>(bytes.data()), static_cast<std::streamsize>(bytes.size()));
  if (!input && !bytes.empty()) return std::nullopt;
  return bytes;
}

bool flushFileToDisk(const std::filesystem::path& path) noexcept {
#ifdef _WIN32
  const HANDLE file = CreateFileW(path.c_str(), GENERIC_READ | GENERIC_WRITE,
                                  FILE_SHARE_READ, nullptr, OPEN_EXISTING,
                                  FILE_ATTRIBUTE_NORMAL, nullptr);
  if (file == INVALID_HANDLE_VALUE) return false;
  const bool flushed = FlushFileBuffers(file) != FALSE;
  CloseHandle(file);
  return flushed;
#else
  (void)path;
  return true;
#endif
}

bool writeFile(const std::filesystem::path& path, std::span<const std::uint8_t> bytes) {
  std::ofstream output(path, std::ios::binary | std::ios::trunc);
  if (!output) return false;
  if (!bytes.empty()) output.write(reinterpret_cast<const char*>(bytes.data()),
                                   static_cast<std::streamsize>(bytes.size()));
  output.flush();
  if (!output) return false;
  output.close();
  return output && flushFileToDisk(path);
}

bool replaceAtomically(const std::filesystem::path& temporary,
                       const std::filesystem::path& destination) noexcept {
#ifdef _WIN32
  return MoveFileExW(temporary.c_str(), destination.c_str(),
                     MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) != FALSE;
#else
  std::error_code error;
  std::filesystem::rename(temporary, destination, error);
  return !error;
#endif
}

bool atomicWriteWithBackup(const std::filesystem::path& destination,
                           std::span<const std::uint8_t> bytes,
                           const std::optional<std::vector<std::uint8_t>>& validPrevious) {
  if (destination.empty() || !destination.has_filename()) return false;
  std::error_code error;
  const auto parent = destination.parent_path();
  if (!parent.empty()) {
    std::filesystem::create_directories(parent, error);
    if (error) return false;
  }

  auto temporary = destination;
  temporary += ".tmp";
  auto backup = destination;
  backup += ".bak";
  auto backupTemporary = backup;
  backupTemporary += ".tmp";
  std::filesystem::remove(temporary, error);
  error.clear();
  std::filesystem::remove(backupTemporary, error);

  if (!writeFile(temporary, bytes)) {
    std::filesystem::remove(temporary, error);
    return false;
  }
  if (validPrevious) {
    if (!writeFile(backupTemporary, *validPrevious) || !replaceAtomically(backupTemporary, backup)) {
      std::filesystem::remove(temporary, error);
      std::filesystem::remove(backupTemporary, error);
      return false;
    }
  }
  if (!replaceAtomically(temporary, destination)) {
    std::filesystem::remove(temporary, error);
    return false;
  }
  return true;
}

std::vector<std::uint8_t> serializeMetadata(const WorldMetadata& source) {
  const auto metadata = sanitizeWorldMetadata(source);
  if (!validMetadata(metadata)) return {};
  ByteWriter payload;
  if (!payload.string(metadata.id) || !payload.string(metadata.name) ||
      !payload.string(metadata.generatorId) || !payload.string(metadata.presetId)) {
    return {};
  }
  payload.u64(metadata.seed);
  payload.u64(static_cast<std::uint64_t>(metadata.createdUnixSeconds));
  payload.u64(static_cast<std::uint64_t>(metadata.lastPlayedUnixSeconds));
  payload.u64(metadata.totalPlaySeconds);
  return makeEnvelope(kMetadataMagic, payload.bytes());
}

std::optional<WorldMetadata> parseMetadata(const std::vector<std::uint8_t>& bytes) {
  const auto payload = envelopePayload(bytes, kMetadataMagic);
  if (!payload) return std::nullopt;
  ByteReader reader(*payload);
  WorldMetadata metadata;
  std::uint64_t created = 0, lastPlayed = 0;
  if (!reader.string(metadata.id, kMaxContentIdBytes) || !reader.string(metadata.name, 128) ||
      !reader.string(metadata.generatorId, kMaxContentIdBytes) ||
      !reader.string(metadata.presetId, kMaxContentIdBytes) || !reader.u64(metadata.seed) ||
      !reader.u64(created) || !reader.u64(lastPlayed) || !reader.u64(metadata.totalPlaySeconds) ||
      reader.remaining() != 0) {
    return std::nullopt;
  }
  metadata.createdUnixSeconds = static_cast<std::int64_t>(created);
  metadata.lastPlayedUnixSeconds = static_cast<std::int64_t>(lastPlayed);
  if (!validMetadata(metadata) || metadata.createdUnixSeconds < 0 ||
      metadata.lastPlayedUnixSeconds < metadata.createdUnixSeconds) {
    return std::nullopt;
  }
  return metadata;
}

std::vector<std::uint8_t> serializeSession(const SessionState& source) {
  const auto session = sanitizeSessionState(source);
  ByteWriter payload;
  payload.f64(session.playerX); payload.f64(session.playerY); payload.f64(session.playerZ);
  payload.f64(session.yaw); payload.f64(session.pitch); payload.f64(session.worldTicks);
  payload.u8(session.worldTimePaused ? 1 : 0);
  for (const auto block : session.hotbar) payload.u16(block);
  payload.u8(session.selectedHotbarSlot);
  payload.u8(session.beaconSet ? 1 : 0);
  payload.f64(session.beaconX); payload.f64(session.beaconY); payload.f64(session.beaconZ);
  payload.u8(session.tutorialStep);
  payload.u8(session.tutorialSkipped ? 1 : 0);
  payload.u8(session.weatherState);
  payload.f64(session.weatherProgress);
  payload.f64(session.wetness);
  if (!payload.string(session.trackedObjectiveId)) return {};
  payload.u64(session.playSeconds);
  payload.u8(session.flying ? 1 : 0);
  return makeEnvelope(kSessionMagic, payload.bytes());
}

std::optional<SessionState> parseSession(const std::vector<std::uint8_t>& bytes) {
  const auto payload = envelopePayload(bytes, kSessionMagic);
  if (!payload) return std::nullopt;
  ByteReader reader(*payload);
  SessionState session;
  std::uint8_t paused = 0, beaconSet = 0, tutorialSkipped = 0, flying = 1;
  if (!reader.f64(session.playerX) || !reader.f64(session.playerY) || !reader.f64(session.playerZ) ||
      !reader.f64(session.yaw) || !reader.f64(session.pitch) || !reader.f64(session.worldTicks) ||
      !reader.u8(paused)) {
    return std::nullopt;
  }
  for (auto& block : session.hotbar) if (!reader.u16(block)) return std::nullopt;
  if (!reader.u8(session.selectedHotbarSlot) || !reader.u8(beaconSet) ||
      !reader.f64(session.beaconX) || !reader.f64(session.beaconY) || !reader.f64(session.beaconZ) ||
      !reader.u8(session.tutorialStep) || !reader.u8(tutorialSkipped) ||
      !reader.u8(session.weatherState) || !reader.f64(session.weatherProgress) ||
      !reader.f64(session.wetness) ||
      !reader.string(session.trackedObjectiveId, kMaxContentIdBytes) ||
      !reader.u64(session.playSeconds)) {
    return std::nullopt;
  }
  // The movement-mode byte is an append-only extension. Accept legacy
  // payloads with no trailing byte and default them to flying.
  if (reader.remaining() == 1) {
    if (!reader.u8(flying)) return std::nullopt;
  } else if (reader.remaining() != 0) {
    return std::nullopt;
  }
  if (paused > 1 || beaconSet > 1 || flying > 1 ||
      tutorialSkipped > 1 || session.selectedHotbarSlot >= session.hotbar.size() ||
      session.tutorialStep > 6 || session.weatherState > 3 ||
      (!session.trackedObjectiveId.empty() && !isValidContentId(session.trackedObjectiveId))) {
    return std::nullopt;
  }
  const std::array<double, 11> finiteValues{session.playerX, session.playerY, session.playerZ,
    session.yaw, session.pitch, session.worldTicks, session.beaconX, session.beaconY,
    session.beaconZ, session.weatherProgress, session.wetness};
  if (!std::all_of(finiteValues.begin(), finiteValues.end(), [](double value) { return std::isfinite(value); })) {
    return std::nullopt;
  }
  session.worldTimePaused = paused != 0;
  session.beaconSet = beaconSet != 0;
  session.tutorialSkipped = tutorialSkipped != 0;
  session.flying = flying != 0;
  return sanitizeSessionState(std::move(session));
}

template <typename Value, typename Parser>
std::optional<Value> loadWithBackup(const std::filesystem::path& path, bool* recovered,
                                    Parser&& parser) {
  if (recovered) *recovered = false;
  if (const auto primary = readFile(path)) {
    if (auto value = parser(*primary)) return value;
  }
  auto backup = path;
  backup += ".bak";
  if (const auto bytes = readFile(backup)) {
    if (auto value = parser(*bytes)) {
      if (recovered) *recovered = true;
      return value;
    }
  }
  return std::nullopt;
}

template <typename Parser>
std::optional<std::vector<std::uint8_t>> validPreviousBytes(const std::filesystem::path& path,
                                                           Parser&& parser) {
  auto bytes = readFile(path);
  if (!bytes || !parser(*bytes)) return std::nullopt;
  return bytes;
}

std::int64_t unixSecondsNow() noexcept {
  return std::chrono::duration_cast<std::chrono::seconds>(
           std::chrono::system_clock::now().time_since_epoch()).count();
}

void setError(CatalogError* error, CatalogErrorCode code, std::string message) {
  if (error) *error = {code, std::move(message)};
}

} // namespace

bool isValidWorldId(std::string_view id) noexcept {
  if (id.empty() || id.size() > kMaxContentIdBytes) return false;
  return std::all_of(id.begin(), id.end(), [](char value) {
    const auto c = static_cast<unsigned char>(value);
    return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') ||
           (c >= '0' && c <= '9') || c == '-' || c == '_';
  });
}

bool isValidContentId(std::string_view id) noexcept {
  if (id.empty() || id.size() > kMaxContentIdBytes) return false;
  return std::all_of(id.begin(), id.end(), [](char value) {
    const auto c = static_cast<unsigned char>(value);
    return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') ||
           (c >= '0' && c <= '9') || c == '-' || c == '_' || c == '.';
  });
}

bool isValidWorldName(std::string_view name) noexcept {
  name = trimAscii(name);
  std::size_t codepoints = 0;
  return !name.empty() && validUtf8(name, &codepoints) &&
         codepoints >= 1 && codepoints <= kMaxWorldNameCodepoints;
}

std::string sanitizeWorldName(std::string_view name) {
  name = trimAscii(name);
  return isValidWorldName(name) ? std::string(name) : std::string{};
}

std::string_view presetId(WorldPreset preset) noexcept {
  switch (preset) {
    case WorldPreset::Balanced: return "balanced";
    case WorldPreset::Highlands: return "highlands";
    case WorldPreset::Archipelago: return "archipelago";
  }
  return {};
}

std::uint64_t fnv1a64(std::string_view text) noexcept {
  std::uint64_t hash = 14695981039346656037ULL;
  for (const auto value : text) {
    hash ^= static_cast<std::uint8_t>(value);
    hash *= 1099511628211ULL;
  }
  return hash;
}

std::uint64_t splitMix64(std::uint64_t value) noexcept {
  value += 0x9e3779b97f4a7c15ULL;
  value = (value ^ (value >> 30u)) * 0xbf58476d1ce4e5b9ULL;
  value = (value ^ (value >> 27u)) * 0x94d049bb133111ebULL;
  return value ^ (value >> 31u);
}

std::uint64_t deriveWorldSeed(std::string_view seedText, std::uint64_t emptySeedEntropy) noexcept {
  seedText = trimAscii(seedText);
  if (seedText.empty()) return splitMix64(emptySeedEntropy);
  auto numeric = seedText;
  if (numeric.starts_with('+')) numeric.remove_prefix(1);
  std::uint64_t value = 0;
  if (!numeric.empty()) {
    const auto parsed = std::from_chars(numeric.data(), numeric.data() + numeric.size(), value, 10);
    if (parsed.ec == std::errc{} && parsed.ptr == numeric.data() + numeric.size()) return value;
  }
  if (seedText.starts_with('-') && seedText.size() > 1) {
    std::int64_t signedValue = 0;
    const auto parsed = std::from_chars(seedText.data(), seedText.data() + seedText.size(), signedValue, 10);
    if (parsed.ec == std::errc{} && parsed.ptr == seedText.data() + seedText.size()) {
      return std::bit_cast<std::uint64_t>(signedValue);
    }
  }
  return splitMix64(fnv1a64(seedText));
}

WorldMetadata sanitizeWorldMetadata(WorldMetadata metadata) {
  metadata.name = sanitizeWorldName(metadata.name);
  if (metadata.createdUnixSeconds < 0) metadata.createdUnixSeconds = 0;
  if (metadata.lastPlayedUnixSeconds < metadata.createdUnixSeconds) {
    metadata.lastPlayedUnixSeconds = metadata.createdUnixSeconds;
  }
  return metadata;
}

SessionState sanitizeSessionState(SessionState session) noexcept {
  const SessionState defaults;
  const auto coordinate = [](double value, double fallback) {
    return std::isfinite(value) ? std::clamp(value, -30000000.0, 30000000.0) : fallback;
  };
  session.playerX = coordinate(session.playerX, defaults.playerX);
  session.playerY = coordinate(session.playerY, defaults.playerY);
  session.playerZ = coordinate(session.playerZ, defaults.playerZ);
  session.beaconX = coordinate(session.beaconX, defaults.beaconX);
  session.beaconY = coordinate(session.beaconY, defaults.beaconY);
  session.beaconZ = coordinate(session.beaconZ, defaults.beaconZ);
  if (!std::isfinite(session.yaw)) session.yaw = defaults.yaw;
  session.yaw = std::remainder(session.yaw, 6.28318530717958647692);
  if (!std::isfinite(session.pitch)) session.pitch = defaults.pitch;
  session.pitch = std::clamp(session.pitch, -1.54, 1.54);
  if (!std::isfinite(session.worldTicks)) session.worldTicks = defaults.worldTicks;
  session.worldTicks = std::fmod(session.worldTicks, 24000.0);
  if (session.worldTicks < 0.0) session.worldTicks += 24000.0;
  session.selectedHotbarSlot = std::min<std::uint8_t>(session.selectedHotbarSlot, 8);
  session.tutorialStep = std::min<std::uint8_t>(session.tutorialStep, 6);
  session.weatherState = std::min<std::uint8_t>(session.weatherState, 3);
  if (!std::isfinite(session.weatherProgress)) session.weatherProgress = 0.0;
  if (!std::isfinite(session.wetness)) session.wetness = 0.0;
  session.weatherProgress = std::clamp(session.weatherProgress, 0.0, 1.0);
  session.wetness = std::clamp(session.wetness, 0.0, 1.0);
  if (!session.trackedObjectiveId.empty() && !isValidContentId(session.trackedObjectiveId)) {
    session.trackedObjectiveId.clear();
  }
  return session;
}

bool saveWorldMetadata(const std::filesystem::path& path, const WorldMetadata& metadata) {
  const auto bytes = serializeMetadata(metadata);
  if (bytes.empty()) return false;
  return atomicWriteWithBackup(path, bytes, validPreviousBytes(path, parseMetadata));
}

std::optional<WorldMetadata> loadWorldMetadata(const std::filesystem::path& path,
                                               bool* recoveredFromBackup) {
  return loadWithBackup<WorldMetadata>(path, recoveredFromBackup, parseMetadata);
}

bool saveSessionState(const std::filesystem::path& path, const SessionState& session) {
  const auto bytes = serializeSession(session);
  if (bytes.empty()) return false;
  return atomicWriteWithBackup(path, bytes, validPreviousBytes(path, parseSession));
}

std::optional<SessionState> loadSessionState(const std::filesystem::path& path,
                                             bool* recoveredFromBackup) {
  return loadWithBackup<SessionState>(path, recoveredFromBackup, parseSession);
}

WorldCatalog::WorldCatalog(std::filesystem::path worldsRoot) : root_(std::move(worldsRoot)) {}

std::filesystem::path WorldCatalog::worldDirectory(std::string_view worldId) const {
  return isValidWorldId(worldId) ? root_ / std::string(worldId) : std::filesystem::path{};
}

bool WorldCatalog::adoptClassicWorld(CatalogSnapshot& snapshot) {
  const auto directory = root_ / "natural-v2";
  std::error_code error;
  if (!std::filesystem::is_directory(directory, error)) return true;
  const auto metadataPath = directory / kWorldMetadataFileName;
  auto backupPath = metadataPath;
  backupPath += ".bak";
  if (std::filesystem::exists(metadataPath, error) || std::filesystem::exists(backupPath, error)) return true;

  const auto now = unixSecondsNow();
  WorldMetadata metadata{
    "natural-v2", "클래식 월드", "natural-v2", "classic",
    kNaturalV2ClassicSeed, now, now, 0
  };
  // Normalize the display name even when an older source checkout carried a
  // mojibake literal here; the persisted UTF-8 metadata remains stable.
  metadata.name = "클래식 월드";
  if (!saveWorldMetadata(metadataPath, metadata)) {
    snapshot.warnings.emplace_back("natural-v2 Classic metadata adoption failed");
    return false;
  }
  return true;
}

CatalogSnapshot WorldCatalog::refresh(bool adoptNaturalV2) {
  CatalogSnapshot snapshot;
  if (root_.empty()) {
    snapshot.warnings.emplace_back("world catalog root is empty");
    return snapshot;
  }
  if (adoptNaturalV2) adoptClassicWorld(snapshot);

  std::error_code error;
  if (!std::filesystem::exists(root_, error)) return snapshot;
  std::filesystem::directory_iterator iterator(root_, error);
  if (error) {
    snapshot.warnings.emplace_back("world catalog directory could not be opened");
    return snapshot;
  }
  for (const auto& entry : iterator) {
    if (!entry.is_directory(error)) continue;
    const auto directoryName = entry.path().filename().string();
    if (directoryName == "default" || directoryName == "trash" ||
        directoryName.ends_with(".creating") || !isValidWorldId(directoryName)) {
      continue;
    }
    bool recovered = false;
    const auto metadata = loadWorldMetadata(entry.path() / kWorldMetadataFileName, &recovered);
    if (!metadata) {
      snapshot.warnings.push_back("ignored invalid world metadata: " + directoryName);
      continue;
    }
    if (metadata->id != directoryName) {
      snapshot.warnings.push_back("ignored world with mismatched id: " + directoryName);
      continue;
    }
    if (recovered) snapshot.warnings.push_back("recovered world metadata from backup: " + directoryName);
    snapshot.worlds.push_back(*metadata);
  }
  std::sort(snapshot.worlds.begin(), snapshot.worlds.end(), [](const auto& first, const auto& second) {
    if (first.lastPlayedUnixSeconds != second.lastPlayedUnixSeconds) {
      return first.lastPlayedUnixSeconds > second.lastPlayedUnixSeconds;
    }
    if (first.createdUnixSeconds != second.createdUnixSeconds) {
      return first.createdUnixSeconds > second.createdUnixSeconds;
    }
    return first.id < second.id;
  });
  if (snapshot.worlds.size() > kMaxWorlds) {
    snapshot.worlds.resize(kMaxWorlds);
    snapshot.warnings.emplace_back("world catalog contains more than 16 worlds; older entries are hidden");
  }
  return snapshot;
}

std::string WorldCatalog::makeWorldId(std::string_view name, std::uint64_t seed,
                                      std::uint64_t entropy) const {
  for (std::uint64_t attempt = 0; attempt < 256; ++attempt) {
    const auto value = splitMix64(fnv1a64(name) ^ seed ^ entropy ^ attempt);
    std::ostringstream stream;
    stream << "world-" << std::hex << std::nouppercase << std::setfill('0') << std::setw(16) << value;
    const auto id = stream.str();
    std::error_code error;
    if (!std::filesystem::exists(root_ / id, error) &&
        !std::filesystem::exists(root_ / (id + ".creating"), error)) {
      return id;
    }
  }
  return {};
}

CreateWorldResult WorldCatalog::createWorld(const CreateWorldRequest& request,
                                            std::optional<std::uint64_t> entropy) {
  CreateWorldResult result;
  const auto name = sanitizeWorldName(request.name);
  if (name.empty()) {
    result.error = {CatalogErrorCode::InvalidName, "world name must contain 1-32 valid UTF-8 characters"};
    return result;
  }
  const auto preset = presetId(request.preset);
  if (preset.empty()) {
    result.error = {CatalogErrorCode::InvalidPreset, "unknown world preset"};
    return result;
  }
  if (refresh(true).worlds.size() >= kMaxWorlds) {
    result.error = {CatalogErrorCode::LimitReached, "the 16-world limit has been reached"};
    return result;
  }

  if (!entropy) {
    std::random_device random;
    const auto clock = static_cast<std::uint64_t>(std::chrono::steady_clock::now().time_since_epoch().count());
    entropy = (static_cast<std::uint64_t>(random()) << 32u) ^ random() ^ clock;
  }
  const auto seed = deriveWorldSeed(request.seedText, *entropy);
  const auto id = makeWorldId(name, seed, *entropy);
  if (id.empty()) {
    result.error = {CatalogErrorCode::IoFailure, "could not allocate a unique world id"};
    return result;
  }

  const auto staging = root_ / (id + ".creating");
  const auto destination = root_ / id;
  std::error_code error;
  std::filesystem::create_directories(staging / "regions", error);
  if (!error) std::filesystem::create_directories(staging / "photos", error);
  if (error) {
    std::filesystem::remove_all(staging, error);
    result.error = {CatalogErrorCode::IoFailure, "could not create the world directory"};
    return result;
  }

  const auto now = unixSecondsNow();
  WorldMetadata metadata{id, name, "adventure-v1", std::string(preset), seed, now, now, 0};
  if (!saveWorldMetadata(staging / kWorldMetadataFileName, metadata) ||
      !saveSessionState(staging / kSessionStateFileName, SessionState{})) {
    std::filesystem::remove_all(staging, error);
    result.error = {CatalogErrorCode::IoFailure, "could not write initial world state"};
    return result;
  }
  std::filesystem::rename(staging, destination, error);
  if (error) {
    std::filesystem::remove_all(staging, error);
    result.error = {CatalogErrorCode::IoFailure, "could not publish the new world"};
    return result;
  }
  result.world = std::move(metadata);
  return result;
}

bool WorldCatalog::updateMetadata(const WorldMetadata& metadata, CatalogError* error) {
  if (error) *error = {};
  if (!validMetadata(metadata)) {
    setError(error, CatalogErrorCode::InvalidWorldId, "world metadata is invalid");
    return false;
  }
  const auto directory = worldDirectory(metadata.id);
  std::error_code filesystemError;
  if (directory.empty() || !std::filesystem::is_directory(directory, filesystemError)) {
    setError(error, CatalogErrorCode::NotFound, "world directory does not exist");
    return false;
  }
  if (!saveWorldMetadata(directory / kWorldMetadataFileName, metadata)) {
    setError(error, CatalogErrorCode::IoFailure, "world metadata could not be saved");
    return false;
  }
  return true;
}

std::optional<SessionState> WorldCatalog::loadSession(std::string_view worldId,
                                                      bool* recoveredFromBackup) const {
  const auto directory = worldDirectory(worldId);
  if (directory.empty()) {
    if (recoveredFromBackup) *recoveredFromBackup = false;
    return std::nullopt;
  }
  return loadSessionState(directory / kSessionStateFileName, recoveredFromBackup);
}

bool WorldCatalog::saveSession(std::string_view worldId, const SessionState& session,
                               CatalogError* error) const {
  if (error) *error = {};
  const auto directory = worldDirectory(worldId);
  std::error_code filesystemError;
  if (directory.empty()) {
    setError(error, CatalogErrorCode::InvalidWorldId, "world id is invalid");
    return false;
  }
  if (!std::filesystem::is_directory(directory, filesystemError)) {
    setError(error, CatalogErrorCode::NotFound, "world directory does not exist");
    return false;
  }
  if (!saveSessionState(directory / kSessionStateFileName, session)) {
    setError(error, CatalogErrorCode::IoFailure, "session state could not be saved");
    return false;
  }
  return true;
}

} // namespace koa::app
