#include "koa/world/terrain_generator.hpp"
#include "koa/world/block.hpp"
#include <algorithm>
#include <cmath>

namespace koa {
namespace {
std::uint64_t hash64(std::uint64_t x) {
  x += 0x9e3779b97f4a7c15ULL;
  x = (x ^ (x >> 30)) * 0xbf58476d1ce4e5b9ULL;
  x = (x ^ (x >> 27)) * 0x94d049bb133111ebULL;
  return x ^ (x >> 31);
}
double unit(std::uint64_t x) { return static_cast<double>(hash64(x) >> 11) * (1.0 / 9007199254740992.0); }
double fade(double t) { return t * t * t * (t * (t * 6.0 - 15.0) + 10.0); }
double lerp(double a, double b, double t) { return a + (b - a) * t; }
double clamp01(double v) { return std::clamp(v, 0.0, 1.0); }
double smoothstep(double a, double b, double x) {
  const double t = clamp01((x - a) / (b - a));
  return t * t * (3.0 - 2.0 * t);
}
double columnRandom(std::uint64_t seed, int x, int z, std::uint64_t salt) {
  return unit(seed ^ salt ^ hash64(static_cast<std::uint32_t>(x)) ^
    (hash64(static_cast<std::uint32_t>(z)) << 1));
}
bool insideSection(int wx, int wy, int wz, int ox, int oy, int oz) {
  return wx >= ox && wx < ox + kSectionSize &&
         wy >= oy && wy < oy + kSectionSize &&
         wz >= oz && wz < oz + kSectionSize;
}
}

double TerrainGenerator::noise2(double x, double z, std::uint64_t salt) const {
  const int xi = static_cast<int>(std::floor(x));
  const int zi = static_cast<int>(std::floor(z));
  const double tx = fade(x - xi), tz = fade(z - zi);
  auto sample = [&](int px, int pz) {
    return unit(seed_ ^ salt ^ hash64(static_cast<std::uint32_t>(px)) ^
      (hash64(static_cast<std::uint32_t>(pz)) << 1)) * 2.0 - 1.0;
  };
  return lerp(lerp(sample(xi, zi), sample(xi + 1, zi), tx),
              lerp(sample(xi, zi + 1), sample(xi + 1, zi + 1), tx), tz);
}

double TerrainGenerator::noise3(double x, double y, double z, std::uint64_t salt) const {
  const int xi = static_cast<int>(std::floor(x));
  const int yi = static_cast<int>(std::floor(y));
  const int zi = static_cast<int>(std::floor(z));
  const double tx = fade(x - xi), ty = fade(y - yi), tz = fade(z - zi);
  auto sample = [&](int px, int py, int pz) {
    return unit(seed_ ^ salt ^ hash64(static_cast<std::uint32_t>(px)) ^
      (hash64(static_cast<std::uint32_t>(py)) << 1) ^
      (hash64(static_cast<std::uint32_t>(pz)) << 2)) * 2.0 - 1.0;
  };
  const double z0 = lerp(
    lerp(sample(xi, yi, zi), sample(xi + 1, yi, zi), tx),
    lerp(sample(xi, yi + 1, zi), sample(xi + 1, yi + 1, zi), tx), ty);
  const double z1 = lerp(
    lerp(sample(xi, yi, zi + 1), sample(xi + 1, yi, zi + 1), tx),
    lerp(sample(xi, yi + 1, zi + 1), sample(xi + 1, yi + 1, zi + 1), tx), ty);
  return lerp(z0, z1, tz);
}

double TerrainGenerator::fbm2(double x, double z, std::uint64_t salt, int octaves) const {
  double sum = 0.0, amplitude = 0.5, frequency = 1.0, norm = 0.0;
  for (int i = 0; i < octaves; ++i) {
    sum += noise2(x * frequency, z * frequency, salt + i * 0x10001ULL) * amplitude;
    norm += amplitude; amplitude *= 0.5; frequency *= 2.03;
  }
  return sum / norm;
}

TerrainGenerator::ClimateSample TerrainGenerator::sampleClimate(int x, int z) const {
  ClimateSample out;
  // Low-frequency domain warping breaks up the obvious axis-aligned contours of
  // value noise. The warp is deliberately shared by terrain and rivers so every
  // field remains deterministic and continuous across section boundaries.
  out.warpX = noise2(x / 820.0, z / 820.0, 3) * 92.0 +
    noise2(x / 310.0, z / 310.0, 5) * 21.0;
  out.warpZ = noise2(x / 820.0, z / 820.0, 7) * 92.0 +
    noise2(x / 310.0, z / 310.0, 9) * 21.0;
  const double wx = static_cast<double>(x) + out.warpX;
  const double wz = static_cast<double>(z) + out.warpZ;

  out.continental = fbm2(wx / 1180.0, wz / 1180.0, 11, 5);
  out.temperature = fbm2(wx / 930.0, wz / 930.0, 29, 3) -
    std::abs(static_cast<double>(z)) / 13500.0;
  out.humidity = fbm2(wx / 780.0, wz / 780.0, 47, 3);
  out.uplift = fbm2(wx / 610.0, wz / 610.0, 71, 4);
  out.erosion = clamp01(0.5 + fbm2(wx / 430.0, wz / 430.0, 83, 4) * 0.5);

  // Presets reshape the same continuous fields instead of selecting unrelated
  // height formulae. Balanced intentionally remains byte-for-byte compatible
  // with natural-v2 saves and deterministic regression tests.
  if (preset_ == TerrainPreset::Highlands) {
    out.continental = std::clamp(out.continental + 0.055, -1.0, 1.0);
    out.uplift = std::clamp(out.uplift * 1.16 + 0.075, -1.0, 1.0);
    out.erosion = clamp01(out.erosion * 0.90);
  } else if (preset_ == TerrainPreset::Archipelago) {
    out.continental = std::clamp(out.continental * 0.86 - 0.145, -1.0, 1.0);
    out.uplift = std::clamp(out.uplift * 0.78 - 0.025, -1.0, 1.0);
    out.erosion = clamp01(0.12 + out.erosion * 0.88);
  }

  // A zero contour creates an unbroken river network. A smaller secondary field
  // makes it meander without changing abruptly at section edges.
  const double riverField = fbm2((x + out.warpX * 1.55) / 470.0,
    (z + out.warpZ * 1.55) / 470.0, 303, 4);
  const double riverMeander = noise2((x - out.warpZ * 0.35) / 155.0,
    (z + out.warpX * 0.35) / 155.0, 317) * 0.10;
  out.riverDistance = std::abs(riverField + riverMeander);
  // The broad smooth bank is important at mountain crossings: a narrow mask can
  // turn a continuous noise field into a several-block one-column cliff once the
  // final height is quantized to voxels.
  out.riverMask = 1.0 - smoothstep(0.012, 0.094, out.riverDistance);
  return out;
}

Biome TerrainGenerator::classifyBiome(const ClimateSample& climate) const {
  const double mountainPotential = 0.5 + climate.uplift * 0.5 +
    climate.continental * 0.28 - (climate.erosion - 0.5) * 0.30;
  if (climate.continental < -0.275) return Biome::Ocean;
  if (climate.continental < -0.135 ||
      (climate.riverMask > 0.58 && climate.continental < 0.26)) return Biome::Beach;
  if (climate.temperature < -0.32 && mountainPotential > 0.53) return Biome::SnowyPeaks;
  if (mountainPotential > 0.69 || climate.continental > 0.46) return Biome::Highlands;
  if (climate.temperature > 0.31 && climate.humidity < -0.10) return Biome::Desert;
  if (climate.humidity > 0.43 && climate.continental < 0.16 &&
      mountainPotential < 0.58) return Biome::Swamp;
  if (climate.humidity > 0.05) return Biome::Forest;
  return Biome::Plains;
}

Biome TerrainGenerator::biomeAt(int x, int z) const {
  return classifyBiome(sampleClimate(x, z));
}

TerrainGenerator::ColumnSample TerrainGenerator::sampleColumn(int x, int z) const {
  const ClimateSample climate = sampleClimate(x, z);
  const double wx = static_cast<double>(x) + climate.warpX;
  const double wz = static_cast<double>(z) + climate.warpZ;
  const double detail = fbm2(wx / 104.0, wz / 104.0, 131, 3);
  const double rolling = fbm2(wx / 245.0, wz / 245.0, 137, 4);
  const double ridgeRaw = fbm2(wx / 515.0, wz / 515.0, 101, 5);
  const double ridge = 1.0 - std::abs(ridgeRaw);
  const double ridgeShape = std::pow(smoothstep(0.38, 0.88, ridge), 1.45);

  const double landBlend = smoothstep(-0.285, -0.115, climate.continental);
  const double inland = smoothstep(-0.14, 0.43, climate.continental);
  const double mountainPotential = 0.5 + climate.uplift * 0.5 +
    climate.continental * 0.28 - (climate.erosion - 0.5) * 0.30;
  const double hillMask = smoothstep(0.39, 0.63, mountainPotential) * landBlend;
  const double mountainMask = smoothstep(0.60, 0.79, mountainPotential) *
    smoothstep(-0.10, 0.14, climate.continental);
  const double erosionFactor = lerp(1.0, 0.38, smoothstep(0.48, 0.84, climate.erosion));

  const double oceanShelf = smoothstep(-0.47, -0.26, climate.continental);
  const double oceanFloor = 39.0 + oceanShelf * 12.0 + detail * 3.2;
  const double landBase = 65.0 + inland * 14.0 +
    rolling * (4.5 + hillMask * 5.5);
  const double hillRelief = hillMask * (5.0 + ridgeShape * 16.0) * erosionFactor;
  const double mountainRelief = mountainMask * (19.0 + ridgeShape * 92.0) * erosionFactor;
  double height = lerp(oceanFloor,
    landBase + hillRelief + mountainRelief + detail * (2.8 + mountainMask * 4.2), landBlend);

  // Blend the continental crossing toward sea level instead of switching height
  // formulas at a biome boundary; this creates broad beaches and coastal shelves.
  const double coastBand = 1.0 - smoothstep(0.025, 0.125,
    std::abs(climate.continental + 0.195));
  height = lerp(height, kSeaLevel - 1.0 + detail * 1.4, coastBand * 0.82);

  const double desertMask = smoothstep(0.23, 0.42, climate.temperature) *
    (1.0 - smoothstep(-0.18, 0.04, climate.humidity)) * landBlend;
  if (desertMask > 0.0) {
    height += fbm2(wx / 67.0, wz / 67.0, 331, 3) * 5.5 * desertMask;
  }

  const double swampMask = smoothstep(0.34, 0.55, climate.humidity) *
    (1.0 - smoothstep(0.10, 0.28, climate.continental)) *
    (1.0 - smoothstep(0.51, 0.65, mountainPotential)) * landBlend;
  height = lerp(height, kSeaLevel + 1.0 + detail * 1.3, swampMask * 0.76);

  // Rivers descend to the common water table in lowlands. Mountain uplift fades
  // the carve rather than producing a sheer sea-level trench through every peak.
  const double riverCarve = climate.riverMask * landBlend * (1.0 - mountainMask * 0.68);
  const double riverBed = kSeaLevel - 3.0 +
    smoothstep(0.0, 0.094, climate.riverDistance) * 1.8;
  height = lerp(height, riverBed, riverCarve * 0.94);

  const double ravineField = noise2((x + climate.warpX * 0.55) / 86.0,
    (z + climate.warpZ * 0.55) / 340.0, 401) +
    noise2((x - climate.warpZ) / 230.0, (z + climate.warpX) / 230.0, 409) * 0.14;

  ColumnSample out;
  out.surface = std::clamp(static_cast<int>(std::round(height)),
    kWorldMinY + 2, kWorldMaxY - 8);
  out.biome = classifyBiome(climate);
  out.riverDistance = climate.riverDistance;
  out.ravineDistance = std::abs(ravineField);
  return out;
}

int TerrainGenerator::surfaceHeight(int x, int z) const {
  return sampleColumn(x, z).surface;
}

std::shared_ptr<Section> TerrainGenerator::generate(SectionCoord coord) const {
  auto out = std::make_shared<Section>();
  out->coord = coord;
  out->state = SectionState::Generating;
  const int ox = coord.x * kSectionSize, oy = coord.y * kSectionSize, oz = coord.z * kSectionSize;

  for (int z = 0; z < kSectionSize; ++z) for (int x = 0; x < kSectionSize; ++x) {
    const int wx = ox + x, wz = oz + z;
    const ColumnSample column = sampleColumn(wx, wz);
    const int surface = column.surface;
    const Biome biome = column.biome;
    const bool coldWater = biome == Biome::SnowyPeaks && surface <= kSeaLevel + 2;
    for (int y = 0; y < kSectionSize; ++y) {
      const int wy = oy + y;
      BlockId block = Air;
      if (wy <= kWorldMinY) block = Bedrock;
      else if (wy <= surface) {
        const double depthBlocks = static_cast<double>(surface - wy);
        const double depth = clamp01(depthBlocks / 96.0);
        const double surfaceSeal = smoothstep(6.0, 20.0, depthBlocks);
        const double worldBottomFade = smoothstep(kWorldMinY + 4.0, kWorldMinY + 17.0,
          static_cast<double>(wy));
        const double highFade = 1.0 - smoothstep(150.0, 196.0, static_cast<double>(wy));
        const double caveStrength = surfaceSeal * worldBottomFade * highFade;
        double cheese = 0.0;
        bool cave = false;
        if (caveStrength > 0.02) {
          cheese = noise3(wx / 70.0, wy / 50.0, wz / 70.0, 151) +
            noise3(wx / 30.0, wy / 27.0, wz / 30.0, 157) * 0.31;
          const double tunnelA = noise3(wx / 43.0, wy / 31.0, wz / 43.0, 181);
          const double tunnelB = noise3(wx / 71.0 + 13.0, wy / 38.0,
            wz / 39.0 - 5.0, 191);
          const double tunnelDistance = std::sqrt(tunnelA * tunnelA + tunnelB * tunnelB);
          const double cavern = noise3(wx / 116.0, wy / 64.0, wz / 116.0, 199);
          const double ravineVertical = smoothstep(-40.0, -14.0, static_cast<double>(wy)) *
            (1.0 - smoothstep(std::min(112.0, surface - 18.0),
                             std::min(137.0, surface - 7.0), static_cast<double>(wy)));
          cave = cheese > lerp(0.69, 0.555, caveStrength) ||
            tunnelDistance < 0.050 + caveStrength * (0.030 + depth * 0.012) ||
            (wy < 52 && cavern > lerp(0.59, 0.455, caveStrength)) ||
            (column.ravineDistance < 0.022 + ravineVertical * 0.017 &&
             ravineVertical > 0.0 && wy < surface - 10);
        }
        if (!cave) {
          if (wy == surface) {
            if (biome == Biome::Desert || biome == Biome::Beach) block = Sand;
            else if (biome == Biome::Ocean && surface < kSeaLevel - 7) block =
              (column.riverDistance < 0.03 ? Clay : Gravel);
            else if (biome == Biome::Swamp) block = Mud;
            else if (biome == Biome::SnowyPeaks || surface > 162) block = Snow;
            else if (biome == Biome::Highlands && surface > 118) block = Stone;
            else block = Grass;
          } else if (wy > surface - 4) {
            if (biome == Biome::Desert || biome == Biome::Beach) block = Sand;
            else if (biome == Biome::Ocean && surface < kSeaLevel - 5) block = (wy > surface - 2 ? Gravel : Clay);
            else if (biome == Biome::Swamp) block = Mud;
            else block = Dirt;
          } else {
            const double ore = noise3(wx / 9.0, wy / 7.0, wz / 9.0, 223);
            const double vein = noise3(wx / 17.0 + 4.0, wy / 13.0, wz / 17.0 - 7.0, 229);
            const double stonePatch = noise3(wx / 34.0, wy / 28.0, wz / 34.0, 241);
            if (wy < -12 && ore > 0.87 && vein > 0.32) block = DiamondOre;
            else if (wy < 36 && ore < -0.84 && vein > 0.18) block = GoldOre;
            else if (wy > 5 && wy < 126 && ore > 0.76) block = CopperOre;
            else if (wy < 104 && ore > 0.66) block = IronOre;
            else if (wy < 168 && ore < -0.67) block = CoalOre;
            else if (wy < -42 && ore > 0.93) block = GlowCrystal;
            else if (wy < -10) block = Deepslate;
            else if (stonePatch > 0.54) block = Granite;
            else if (stonePatch < -0.58) block = Limestone;
            else block = Stone;
          }
        } else {
          const double aquifer = noise3(wx / 96.0, wy / 52.0, wz / 96.0, 277);
          if (wy <= 28 && aquifer > -0.20) block = Water;
          else if (wy <= kSeaLevel && (biome == Biome::Ocean || biome == Biome::Beach)) block = Water;
          else if (wy < -46 && cheese > 0.70) block = GlowCrystal;
        }
      } else if (wy <= kSeaLevel) {
        block = (coldWater && wy == kSeaLevel) ? Ice : Water;
      }
      out->set(x, y, z, block);
    }
  }

  auto setWorld = [&](int wx, int wy, int wz, BlockId id) {
    if (!insideSection(wx, wy, wz, ox, oy, oz) || wy < kWorldMinY || wy > kWorldMaxY) return;
    out->set(wx - ox, wy - oy, wz - oz, id);
  };
  auto getWorldLocal = [&](int wx, int wy, int wz) -> BlockId {
    if (!insideSection(wx, wy, wz, ox, oy, oz)) return Air;
    return out->get(wx - ox, wy - oy, wz - oz);
  };

  const int minCellX = floorDiv(ox - 10, 8), maxCellX = floorDiv(ox + kSectionSize + 10, 8);
  const int minCellZ = floorDiv(oz - 10, 8), maxCellZ = floorDiv(oz + kSectionSize + 10, 8);
  for (int cz = minCellZ; cz <= maxCellZ; ++cz) for (int cx = minCellX; cx <= maxCellX; ++cx) {
    const int rootX = cx * 8 + static_cast<int>(columnRandom(seed_, cx, cz, 601) * 8.0);
    const int rootZ = cz * 8 + static_cast<int>(columnRandom(seed_, cx, cz, 607) * 8.0);
    const ColumnSample rootColumn = sampleColumn(rootX, rootZ);
    const int rootY = rootColumn.surface;
    const Biome biome = rootColumn.biome;
    const double roll = columnRandom(seed_, cx, cz, 613);
    const bool canTree = (biome == Biome::Forest && roll < 0.42) ||
      (biome == Biome::Plains && roll < 0.055) ||
      (biome == Biome::Swamp && roll < 0.20) ||
      (biome == Biome::Highlands && roll < 0.08) ||
      (biome == Biome::SnowyPeaks && rootY < 172 && roll < 0.12);
    const bool canCactus = biome == Biome::Desert && roll < 0.16;

    if (canCactus && rootY >= kSeaLevel - 1) {
      const int height = 2 + static_cast<int>(columnRandom(seed_, cx, cz, 619) * 3.0);
      for (int dy = 1; dy <= height; ++dy) {
        const BlockId here = getWorldLocal(rootX, rootY + dy, rootZ);
        if (here == Air || here == Water) setWorld(rootX, rootY + dy, rootZ, Cactus);
      }
      continue;
    }

    if (!canTree || rootY <= kSeaLevel - 2) continue;
    const bool pine = biome == Biome::SnowyPeaks || biome == Biome::Highlands ||
      columnRandom(seed_, cx, cz, 631) > 0.72;
    const int trunkHeight = (pine ? 6 : 4) + static_cast<int>(columnRandom(seed_, cx, cz, 637) * (pine ? 6.0 : 4.0));
    const BlockId log = pine ? PineLog : Log;
    const BlockId leaf = pine ? PineLeaves : Leaves;
    for (int dy = 1; dy <= trunkHeight; ++dy) setWorld(rootX, rootY + dy, rootZ, log);

    if (pine) {
      for (int dy = trunkHeight - 4; dy <= trunkHeight + 2; ++dy) {
        const int radius = std::max(1, 3 - (dy - (trunkHeight - 4)) / 2);
        for (int dz = -radius; dz <= radius; ++dz) for (int dx = -radius; dx <= radius; ++dx) {
          if (std::abs(dx) + std::abs(dz) <= radius + 1 &&
              columnRandom(seed_, rootX + dx, rootZ + dz, 701 + dy) > 0.10) {
            const BlockId here = getWorldLocal(rootX + dx, rootY + dy, rootZ + dz);
            if (here == Air || here == Water || here == Leaves || here == PineLeaves) setWorld(rootX + dx, rootY + dy, rootZ + dz, leaf);
          }
        }
      }
    } else {
      const int canopyY = rootY + trunkHeight;
      const int radius = biome == Biome::Swamp ? 3 : 2;
      for (int dy = -2; dy <= 2; ++dy) for (int dz = -radius; dz <= radius; ++dz) for (int dx = -radius; dx <= radius; ++dx) {
        const int dist = std::abs(dx) + std::abs(dz) + std::max(0, std::abs(dy) - 1);
        if (dist <= radius + 1 && columnRandom(seed_, rootX + dx, rootZ + dz, 709 + dy) > 0.12) {
          const BlockId here = getWorldLocal(rootX + dx, canopyY + dy, rootZ + dz);
          if (here == Air || here == Water || here == Leaves || here == PineLeaves) setWorld(rootX + dx, canopyY + dy, rootZ + dz, leaf);
        }
      }
    }
  }

  out->state = SectionState::CpuReady;
  out->revision = 1;
  return out;
}

} // namespace koa
