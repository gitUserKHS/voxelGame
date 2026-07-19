#include "koa/game/adventure.hpp"
#include "koa/game/builder.hpp"
#include "koa/world/block.hpp"
#include "koa/world/world.hpp"

#include <array>
#include <cstddef>
#include <iostream>
#include <memory>
#include <stdexcept>
#include <vector>

#define CHECK(condition) do { if (!(condition)) { \
  std::cerr << "CHECK failed at line " << __LINE__ << ": " #condition "\n"; \
  throw std::runtime_error("CHECK failed: " #condition); } } while (false)

namespace {

class EmptyGenerator final : public koa::IWorldGenerator {
public:
  std::shared_ptr<koa::Section> generate(koa::SectionCoord coord) const override {
    auto section = std::make_shared<koa::Section>();
    section->coord = coord;
    section->blocks.fill(koa::Air);
    section->state = koa::SectionState::CpuReady;
    section->revision = 1;
    return section;
  }
  std::uint64_t seed() const override { return 0xA11CE55ULL; }
};

koa::World makeWorld() { return koa::World(std::make_unique<EmptyGenerator>()); }

void testBlockBatchIsAtomic() {
  auto world = makeWorld();
  const std::array<koa::BlockEdit, 2> edits{{
      {{0, 4, 0}, koa::Air, koa::Stone},
      {{33, 4, 0}, koa::Air, koa::Moonstone},
  }};
  const auto result = world.applyBlockBatch(edits);
  CHECK(result.status == koa::BlockBatchStatus::Applied);
  CHECK(result.changedBlocks == 2);
  CHECK(result.revisions.size() == 2);
  CHECK(world.getBlock(0, 4, 0) == koa::Stone);
  CHECK(world.getBlock(33, 4, 0) == koa::Moonstone);

  const std::array<koa::BlockEdit, 2> mismatched{{
      {{0, 4, 0}, koa::Stone, koa::Dirt},
      {{33, 4, 0}, koa::Air, koa::Dirt},
  }};
  const auto rejected = world.applyBlockBatch(mismatched);
  CHECK(rejected.status == koa::BlockBatchStatus::ExpectedMismatch);
  CHECK(world.getBlock(0, 4, 0) == koa::Stone);
  CHECK(world.getBlock(33, 4, 0) == koa::Moonstone);

  const std::array<koa::BlockEdit, 2> duplicate{{
      {{1, 4, 0}, koa::Air, koa::Stone},
      {{1, 4, 0}, koa::Air, koa::Dirt},
  }};
  CHECK(world.applyBlockBatch(duplicate).status == koa::BlockBatchStatus::DuplicatePosition);
  CHECK(world.getBlock(1, 4, 0) == koa::Air);
}

void testBuilderAndHistory() {
  auto world = makeWorld();
  const auto brush = koa::BuildPlanner::brush({0, 4, 0}, 2);
  CHECK(brush && brush->size() > 1);
  CHECK(!koa::BuildPlanner::brush({0, 4, 0}, 4));
  const auto line = koa::BuildPlanner::line({0, 4, 0}, {63, 4, 0});
  CHECK(line && line->size() == 64);
  CHECK(!koa::BuildPlanner::line({0, 4, 0}, {64, 4, 0}));
  CHECK(koa::BuildPlanner::plane({0, 4, 0}, koa::BuildPlaneAxis::Y, 32, 32));
  CHECK(!koa::BuildPlanner::plane({0, 4, 0}, koa::BuildPlaneAxis::Y, 33, 1));
  const auto hollow = koa::BuildPlanner::box({0, 4, 0}, {3, 7, 3}, true);
  CHECK(hollow && hollow->size() == 56);

  const auto plan = koa::BuildPlanner::prepareEdits(world, *brush, koa::PrismTile,
      [](const koa::IVec3& position) { return position.x != 0 || position.y != 4 || position.z != 0; });
  CHECK(plan.ready());
  for (const auto& edit : plan.edits) CHECK(!(edit.position == koa::IVec3{0, 4, 0}));

  koa::BuilderHistory history;
  CHECK(history.execute(world, koa::BuildTool::Brush, plan.edits).status == koa::HistoryActionStatus::Applied);
  CHECK(history.canUndo());
  CHECK(world.getBlock(1, 4, 0) == koa::PrismTile);
  CHECK(history.undo(world).status == koa::HistoryActionStatus::Applied);
  CHECK(world.getBlock(1, 4, 0) == koa::Air);
  CHECK(history.redo(world).status == koa::HistoryActionStatus::Applied);
  CHECK(world.getBlock(1, 4, 0) == koa::PrismTile);
  CHECK(history.memoryBytes() > 0);
}

void testLandmarksAndTemplates() {
  const auto heights = [](int, int) { return 84; };
  const auto manifest = koa::LandmarkPlanner::plan(0x12345678ULL, {0, 85, 0}, heights);
  CHECK(manifest.valid());
  CHECK(manifest.landmarks.size() == koa::kAdventureLandmarkCount);
  CHECK(manifest.serialize() == koa::LandmarkPlanner::plan(0x12345678ULL, {0, 85, 0}, heights).serialize());
  const auto restored = koa::LandmarkManifest::deserialize(manifest.serialize());
  CHECK(restored && restored->serialize() == manifest.serialize());
  auto corrupted = manifest.serialize();
  corrupted.back() ^= std::byte{0x01};
  CHECK(!koa::LandmarkManifest::deserialize(corrupted));

  const auto& landmark = manifest.landmarks.front();
  koa::Section section;
  section.coord = {koa::floorDiv(landmark.anchor.x, koa::kSectionSize),
                   koa::floorDiv(landmark.anchor.y, koa::kSectionSize),
                   koa::floorDiv(landmark.anchor.z, koa::kSectionSize)};
  section.blocks.fill(koa::Stone);
  koa::LandmarkTemplateLibrary::applyToSection(manifest, section);
  CHECK(section.get(koa::positiveMod(landmark.anchor.x, koa::kSectionSize),
                    koa::positiveMod(landmark.anchor.y, koa::kSectionSize),
                    koa::positiveMod(landmark.anchor.z, koa::kSectionSize)) != koa::Stone);
}

void testJournalDiscoveryChallengesAndValidation() {
  const auto manifest = koa::LandmarkPlanner::plan(7, {0, 80, 0}, [](int, int) { return 79; });
  koa::JournalState journal;
  for (unsigned i = 0; i < koa::kBiomeCount; ++i)
    CHECK(journal.discoverBiome(static_cast<koa::Biome>(i)));
  for (const auto& landmark : manifest.landmarks)
    CHECK(journal.discoverLandmark(landmark.id, landmark.kind));
  journal.addTravelDistance(1000.0);
  const std::array<koa::BlockId, 8> palette{{koa::Stone, koa::Dirt, koa::Grass, koa::Sand,
                                               koa::Water, koa::Snow, koa::CoalOre, koa::IronOre}};
  journal.recordBuild(koa::BuildTool::Single, 64, palette);
  journal.recordBuild(koa::BuildTool::Brush, 64, palette);
  journal.recordBuild(koa::BuildTool::Line, 128, palette);
  journal.recordBuild(koa::BuildTool::Plane, 128, palette);
  journal.recordBuild(koa::BuildTool::Box, 128, palette);
  // Tool master deliberately asks for repeated, varied construction work.
  for (int i = 0; i < 5; ++i) journal.recordBuild(koa::BuildTool::Single, 1, {});
  for (unsigned i = 0; i < 4; ++i) {
    koa::PhotoRecord photo{"photos/a" + std::to_string(i) + ".png",
                            "photos/a" + std::to_string(i) + "_thumb.png",
                            {static_cast<double>(i), 90.0, 0.0}, i == 0 ? 0.0 : 6000.0,
                            static_cast<koa::Biome>(i), manifest.landmarks[i].id,
                            i == 3 ? 512.0 : 10.0, i == 0};
    CHECK(journal.recordPhoto(std::move(photo)));
  }
  const auto update = koa::ChallengeEngine::evaluate(journal);
  CHECK(update.completed.size() == koa::kAdventureChallengeCount);
  CHECK(update.unlocked.size() == koa::kAdventureChallengeCount);
  CHECK(koa::ChallengeEngine::isBlockUnlocked(journal, koa::DreamSand));
  CHECK(!koa::ChallengeEngine::isBlockUnlocked(journal, koa::Air));
  const auto restored = koa::JournalState::deserialize(journal.serialize());
  CHECK(restored && restored->discoveredLandmarkCount() == koa::kAdventureLandmarkCount);
  CHECK(restored->photos().size() == 4);

  koa::LandmarkDiscoveryTracker tracker;
  const auto& target = manifest.landmarks.front();
  const koa::DVec3 atTarget{static_cast<double>(target.anchor.x) + 0.5,
                             static_cast<double>(target.anchor.y) + 0.5,
                             static_cast<double>(target.anchor.z) + 0.5};
  CHECK(tracker.update(manifest, koa::JournalState{}, atTarget, 1.0,
                       [](koa::SectionCoord) { return false; }).empty());
  std::vector<std::string> discovered;
  for (int i = 0; i < 4; ++i) {
    const auto update = tracker.update(manifest, koa::JournalState{}, atTarget, 0.25,
                                       [](koa::SectionCoord) { return true; });
    discovered.insert(discovered.end(), update.begin(), update.end());
  }
  CHECK(discovered.size() == 1 && discovered.front() == target.id);

  auto world = makeWorld();
  koa::BlockRegistry blocks;
  for (int x = 0; x < 4; ++x) for (int z = 0; z < 4; ++z)
    CHECK(world.setBlock(x, 4, z, x == 0 && z == 0 ? koa::AmberLantern : koa::Stone));
  const koa::BuildRequirement requirement{16, 2, 1, true, true, true, {0, 4, 0}};
  const auto validation = koa::BuildChallengeValidator::validate(world, blocks, {{0, 4, 0}, {3, 4, 3}}, requirement);
  CHECK(validation.passed && validation.connected && validation.hasLight && validation.touchesAnchor);
}

} // namespace

int main() {
  testBlockBatchIsAtomic();
  testBuilderAndHistory();
  testLandmarksAndTemplates();
  testJournalDiscoveryChallengesAndValidation();
  std::cout << "All KoaVoxel adventure tests passed\n";
  return 0;
}
