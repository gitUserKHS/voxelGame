#pragma once

#include "koa/world/types.hpp"
#include <cstdint>
#include <memory>

namespace koa {

class IWorldGenerator {
public:
  virtual ~IWorldGenerator() = default;
  virtual std::shared_ptr<Section> generate(SectionCoord coord) const = 0;
  virtual std::uint64_t seed() const = 0;
};

enum class Biome : std::uint8_t { Ocean, Beach, Plains, Forest, Desert, Swamp, Highlands, SnowyPeaks };
enum class TerrainPreset : std::uint8_t { Balanced, Highlands, Archipelago };

class TerrainGenerator final : public IWorldGenerator {
public:
  explicit TerrainGenerator(std::uint64_t worldSeed, TerrainPreset preset = TerrainPreset::Balanced)
    : seed_(worldSeed), preset_(preset) {}
  std::shared_ptr<Section> generate(SectionCoord coord) const override;
  std::uint64_t seed() const override { return seed_; }
  TerrainPreset preset() const noexcept { return preset_; }
  int surfaceHeight(int worldX, int worldZ) const;
  Biome biomeAt(int worldX, int worldZ) const;
private:
  struct ClimateSample {
    double continental{};
    double temperature{};
    double humidity{};
    double uplift{};
    double erosion{};
    double riverDistance{};
    double riverMask{};
    double warpX{};
    double warpZ{};
  };

  struct ColumnSample {
    int surface{};
    Biome biome{Biome::Plains};
    double riverDistance{};
    double ravineDistance{};
  };

  std::uint64_t seed_;
  TerrainPreset preset_{TerrainPreset::Balanced};
  double noise2(double x, double z, std::uint64_t salt) const;
  double noise3(double x, double y, double z, std::uint64_t salt) const;
  double fbm2(double x, double z, std::uint64_t salt, int octaves) const;
  ClimateSample sampleClimate(int worldX, int worldZ) const;
  Biome classifyBiome(const ClimateSample& climate) const;
  ColumnSample sampleColumn(int worldX, int worldZ) const;
};

} // namespace koa
