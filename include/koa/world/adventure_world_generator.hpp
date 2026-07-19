#pragma once

#include "koa/game/adventure.hpp"

#include <cstdint>
#include <memory>
#include <optional>

namespace koa {

// Decorates the deterministic terrain generator with an optional, persisted
// landmark manifest. World invokes generators only after storage misses, so
// templates become part of a newly generated section and never overwrite a
// section restored from region storage.
class AdventureWorldGenerator final : public IWorldGenerator {
public:
  explicit AdventureWorldGenerator(
      std::uint64_t worldSeed,
      TerrainPreset preset = TerrainPreset::Balanced,
      std::optional<LandmarkManifest> landmarkManifest = std::nullopt);

  // Convenience factory for a new adventure-v1 world. Classic worlds should
  // construct the class without a manifest.
  static std::unique_ptr<AdventureWorldGenerator> createAdventure(
      std::uint64_t worldSeed, TerrainPreset preset, IVec3 spawn);

  std::shared_ptr<Section> generate(SectionCoord coord) const override;
  std::uint64_t seed() const override { return terrain_.seed(); }

  TerrainPreset preset() const noexcept { return terrain_.preset(); }
  int surfaceHeight(int worldX, int worldZ) const;
  Biome biomeAt(int worldX, int worldZ) const;
  const TerrainGenerator& terrainProfile() const noexcept { return terrain_; }
  const std::optional<LandmarkManifest>& landmarkManifest() const noexcept {
    return landmarkManifest_;
  }
  bool appliesLandmarks() const noexcept { return landmarkManifest_.has_value(); }

private:
  TerrainGenerator terrain_;
  std::optional<LandmarkManifest> landmarkManifest_;
};

} // namespace koa
