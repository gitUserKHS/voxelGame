#include "koa/world/adventure_world_generator.hpp"

#include <stdexcept>
#include <utility>

namespace koa {

AdventureWorldGenerator::AdventureWorldGenerator(
    std::uint64_t worldSeed, TerrainPreset preset,
    std::optional<LandmarkManifest> landmarkManifest)
    : terrain_(worldSeed, preset), landmarkManifest_(std::move(landmarkManifest)) {
  if (landmarkManifest_ && !landmarkManifest_->valid()) {
    throw std::invalid_argument("adventure world generator needs a valid landmark manifest");
  }
  if (landmarkManifest_ && landmarkManifest_->seed != worldSeed) {
    throw std::invalid_argument("landmark manifest seed does not match the world seed");
  }
}

std::unique_ptr<AdventureWorldGenerator> AdventureWorldGenerator::createAdventure(
    std::uint64_t worldSeed, TerrainPreset preset, IVec3 spawn) {
  TerrainGenerator terrain(worldSeed, preset);
  auto manifest = LandmarkPlanner::plan(worldSeed, spawn, terrain);
  return std::make_unique<AdventureWorldGenerator>(
      worldSeed, preset, std::move(manifest));
}

std::shared_ptr<Section> AdventureWorldGenerator::generate(SectionCoord coord) const {
  auto section = terrain_.generate(coord);
  if (landmarkManifest_) {
    LandmarkTemplateLibrary::applyToSection(*landmarkManifest_, *section);
  }
  return section;
}

int AdventureWorldGenerator::surfaceHeight(int worldX, int worldZ) const {
  return terrain_.surfaceHeight(worldX, worldZ);
}

Biome AdventureWorldGenerator::biomeAt(int worldX, int worldZ) const {
  return terrain_.biomeAt(worldX, worldZ);
}

} // namespace koa
