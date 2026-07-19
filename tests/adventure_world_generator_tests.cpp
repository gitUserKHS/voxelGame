#include "koa/world/adventure_world_generator.hpp"
#include "koa/world/block.hpp"
#include "koa/world/world.hpp"

#include <future>
#include <iostream>
#include <memory>
#include <optional>
#include <stdexcept>

#define CHECK(condition) do { if (!(condition)) { \
  std::cerr << "CHECK failed at line " << __LINE__ << ": " #condition "\n"; \
  throw std::runtime_error("CHECK failed: " #condition); } } while (false)

namespace {

class LoadedSectionStorage final : public koa::IChunkStorage {
public:
  LoadedSectionStorage(koa::SectionCoord coord, koa::BlockId fill)
      : coord_(coord), fill_(fill) {}

  std::optional<std::shared_ptr<koa::Section>> loadNow(
      koa::SectionCoord coord) override {
    if (!(coord == coord_)) return std::nullopt;
    auto section = std::make_shared<koa::Section>();
    section->coord = coord;
    section->blocks.fill(fill_);
    section->state = koa::SectionState::CpuReady;
    section->revision = 41;
    return section;
  }

  std::future<std::optional<std::shared_ptr<koa::Section>>> load(
      koa::SectionCoord coord) override {
    return std::async(std::launch::deferred,
        [this, coord] { return loadNow(coord); });
  }

  std::future<bool> save(std::shared_ptr<const koa::Section>) override {
    return std::async(std::launch::deferred, [] { return true; });
  }

  void flush() override {}

private:
  koa::SectionCoord coord_{};
  koa::BlockId fill_{koa::Air};
};

koa::SectionCoord sectionAt(koa::IVec3 position) {
  return {koa::floorDiv(position.x, koa::kSectionSize),
          koa::floorDiv(position.y, koa::kSectionSize),
          koa::floorDiv(position.z, koa::kSectionSize)};
}

void testClassicMatchesTerrainExactly() {
  constexpr std::uint64_t seed = 0xC1A551CULL;
  for (const auto preset : {koa::TerrainPreset::Balanced,
                            koa::TerrainPreset::Highlands,
                            koa::TerrainPreset::Archipelago}) {
    koa::TerrainGenerator terrain(seed, preset);
    koa::AdventureWorldGenerator classic(seed, preset);
    CHECK(!classic.appliesLandmarks());
    CHECK(classic.seed() == seed);
    CHECK(classic.preset() == preset);
    CHECK(classic.surfaceHeight(-117, 241) == terrain.surfaceHeight(-117, 241));
    CHECK(classic.biomeAt(-117, 241) == terrain.biomeAt(-117, 241));

    const koa::SectionCoord coord{-4, 2, 7};
    const auto expected = terrain.generate(coord);
    const auto actual = classic.generate(coord);
    CHECK(actual->coord == expected->coord);
    CHECK(actual->state == expected->state);
    CHECK(actual->revision == expected->revision);
    CHECK(actual->blocks == expected->blocks);
  }
}

void testAdventureAppliesDeterministicTemplates() {
  constexpr std::uint64_t seed = 0xAD0E1701ULL;
  koa::TerrainGenerator terrain(seed, koa::TerrainPreset::Highlands);
  const koa::IVec3 spawn{0, terrain.surfaceHeight(0, 0) + 1, 0};
  auto adventure = koa::AdventureWorldGenerator::createAdventure(
      seed, koa::TerrainPreset::Highlands, spawn);
  CHECK(adventure->appliesLandmarks());
  CHECK(adventure->landmarkManifest());
  CHECK(adventure->landmarkManifest()->valid());
  CHECK(adventure->landmarkManifest()->seed == seed);

  const auto& landmark = adventure->landmarkManifest()->landmarks.front();
  const auto coord = sectionAt(landmark.anchor);
  const auto natural = terrain.generate(coord);
  const auto decorated = adventure->generate(coord);
  const auto lx = koa::positiveMod(landmark.anchor.x, koa::kSectionSize);
  const auto ly = koa::positiveMod(landmark.anchor.y, koa::kSectionSize);
  const auto lz = koa::positiveMod(landmark.anchor.z, koa::kSectionSize);
  CHECK(natural->get(lx, ly, lz) != decorated->get(lx, ly, lz));
  CHECK(decorated->revision == 1);
  CHECK(decorated->state == koa::SectionState::CpuReady);

  auto sameAdventure = koa::AdventureWorldGenerator::createAdventure(
      seed, koa::TerrainPreset::Highlands, spawn);
  CHECK(sameAdventure->landmarkManifest()->serialize() ==
        adventure->landmarkManifest()->serialize());
  CHECK(sameAdventure->generate(coord)->blocks == decorated->blocks);
}

void testLoadedSectionBypassesLandmarkDecoration() {
  constexpr std::uint64_t seed = 0x510AEDULL;
  koa::TerrainGenerator terrain(seed);
  const koa::IVec3 spawn{0, terrain.surfaceHeight(0, 0) + 1, 0};
  auto generator = koa::AdventureWorldGenerator::createAdventure(
      seed, koa::TerrainPreset::Balanced, spawn);
  const auto coord = sectionAt(generator->landmarkManifest()->landmarks.front().anchor);
  auto storage = std::make_shared<LoadedSectionStorage>(coord, koa::Bedrock);
  koa::World world(std::move(generator), storage);

  const auto loaded = world.ensureSection(coord);
  CHECK(loaded->revision == 41);
  CHECK(loaded->state == koa::SectionState::CpuReady);
  for (const auto block : loaded->blocks) CHECK(block == koa::Bedrock);
}

void testRejectsMismatchedManifest() {
  constexpr std::uint64_t seed = 99;
  koa::TerrainGenerator terrain(seed);
  auto manifest = koa::LandmarkPlanner::plan(
      seed, {0, terrain.surfaceHeight(0, 0) + 1, 0}, terrain);
  manifest.seed = seed + 1;
  bool threw = false;
  try {
    [[maybe_unused]] koa::AdventureWorldGenerator invalid(
        seed, koa::TerrainPreset::Balanced, std::move(manifest));
  } catch (const std::invalid_argument&) {
    threw = true;
  }
  CHECK(threw);
}

} // namespace

int main() {
  testClassicMatchesTerrainExactly();
  testAdventureAppliesDeterministicTemplates();
  testLoadedSectionBypassesLandmarkDecoration();
  testRejectsMismatchedManifest();
  std::cout << "All KoaVoxel adventure world generator tests passed\n";
  return 0;
}
