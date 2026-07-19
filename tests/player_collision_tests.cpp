#include "koa/game/player_collision.hpp"

#include "koa/world/block.hpp"
#include "koa/world/world.hpp"
#include <cmath>
#include <iostream>
#include <memory>
#include <stdexcept>

#define CHECK(condition) do { if (!(condition)) throw std::runtime_error("CHECK failed: " #condition); } while (false)
#define CHECK_NEAR(actual, expected, tolerance) do { if (std::abs((actual) - (expected)) > (tolerance)) throw std::runtime_error("CHECK_NEAR failed: " #actual); } while (false)

namespace {

constexpr double kEyeHeight = 1.62;
constexpr double kSkin = 1.0e-5;

class EmptyGenerator final : public koa::IWorldGenerator {
public:
  std::shared_ptr<koa::Section> generate(koa::SectionCoord coord) const override {
    auto section = std::make_shared<koa::Section>();
    section->coord = coord;
    section->blocks.fill(koa::Air);
    section->state = koa::SectionState::CpuReady;
    return section;
  }

  std::uint64_t seed() const override { return 17; }
};

koa::CollisionCell solidWhen(bool condition) {
  return condition ? koa::CollisionCell::Solid : koa::CollisionCell::Empty;
}

void testWallStopsMovement() {
  const koa::CollisionCellQuery wall = [](int x, int, int) { return solidWhen(x == 2); };
  const auto result = koa::movePlayerWithCollisions(
      {0.5, kEyeHeight, 0.5},
      {5.0, 0.0, 0.0},
      wall);

  CHECK(result.hitX);
  CHECK(!result.hitY && !result.hitZ);
  CHECK_NEAR(result.eyePosition.x, 2.0 - 0.30 - kSkin, 1.0e-8);
  CHECK_NEAR(result.eyePosition.y, kEyeHeight, 1.0e-8);
  CHECK_NEAR(result.eyePosition.z, 0.5, 1.0e-8);
}

void testFloorAndCeiling() {
  const koa::CollisionCellQuery floor = [](int, int y, int) { return solidWhen(y == -1); };
  const auto down = koa::movePlayerWithCollisions(
      {0.5, kEyeHeight, 0.5},
      {0.0, -4.0, 0.0},
      floor);
  CHECK(down.hitY);
  CHECK_NEAR(down.eyePosition.y, kEyeHeight, 1.0e-8);

  const koa::CollisionCellQuery ceiling = [](int, int y, int) { return solidWhen(y == 3); };
  const auto up = koa::movePlayerWithCollisions(
      {0.5, kEyeHeight, 0.5},
      {0.0, 5.0, 0.0},
      ceiling);
  CHECK(up.hitY);
  CHECK_NEAR(up.eyePosition.y, 3.0 - (1.80 - kEyeHeight) - kSkin, 1.0e-8);
}

void testDiagonalMovementSlidesAlongWall() {
  const koa::CollisionCellQuery wall = [](int x, int, int) { return solidWhen(x == 1); };
  const auto result = koa::movePlayerWithCollisions(
      {0.4, kEyeHeight, 0.5},
      {2.0, 0.0, 2.0},
      wall);

  CHECK(result.hitX);
  CHECK(!result.hitZ);
  CHECK_NEAR(result.eyePosition.x, 1.0 - 0.30 - kSkin, 1.0e-8);
  CHECK_NEAR(result.eyePosition.z, 2.5, 1.0e-8);
}

void testLargeDeltaCannotTunnel() {
  koa::PlayerCollisionConfig config;
  config.maxSubstepDistance = 0.25;
  config.maxSubsteps = 4;
  const koa::CollisionCellQuery wall = [](int x, int, int) { return solidWhen(x == 5); };
  const auto result = koa::movePlayerWithCollisions(
      {0.5, kEyeHeight, 0.5},
      {100.0, 0.0, 0.0},
      wall,
      config);

  CHECK(result.substeps == 4);
  CHECK(result.hitX);
  CHECK_NEAR(result.eyePosition.x, 5.0 - 0.30 - kSkin, 1.0e-8);
}

void testNegativeCoordinates() {
  const koa::CollisionCellQuery wall = [](int x, int, int) { return solidWhen(x == -3); };
  const auto result = koa::movePlayerWithCollisions(
      {-0.5, kEyeHeight, -0.5},
      {-5.0, 0.0, 0.0},
      wall);

  CHECK(result.hitX);
  CHECK_NEAR(result.eyePosition.x, -2.0 + 0.30 + kSkin, 1.0e-8);
  CHECK_NEAR(result.eyePosition.z, -0.5, 1.0e-8);
}

void testWaterIsPassableAndStoneIsSolid() {
  koa::World world(std::make_unique<EmptyGenerator>());
  CHECK(world.setBlock(1, 0, 0, koa::Water));
  CHECK(world.setBlock(3, 0, 0, koa::Stone));
  koa::BlockRegistry blocks;

  const auto result = koa::movePlayerWithCollisions(
      world,
      blocks,
      {0.5, kEyeHeight, 0.5},
      {8.0, 0.0, 0.0});
  CHECK(result.hitX);
  CHECK_NEAR(result.eyePosition.x, 3.0 - 0.30 - kSkin, 1.0e-8);
}

void testUnloadedWorldCellsDoNotGenerate() {
  koa::World world(std::make_unique<EmptyGenerator>());
  koa::BlockRegistry blocks;
  CHECK(world.loadedSectionCount() == 0);

  const auto result = koa::movePlayerWithCollisions(
      world,
      blocks,
      {0.5, kEyeHeight, 0.5},
      {10.0, 0.0, 0.0});
  CHECK(!result.collided());
  CHECK(result.touchedUnloaded);
  CHECK_NEAR(result.eyePosition.x, 10.5, 1.0e-8);
  CHECK(world.loadedSectionCount() == 0);

  koa::PlayerCollisionConfig solidBoundary;
  solidBoundary.unloadedPolicy = koa::UnloadedCollisionPolicy::Solid;
  const auto stopped = koa::movePlayerWithCollisions(
      world,
      blocks,
      {0.5, kEyeHeight, 0.5},
      {10.0, 0.0, 0.0},
      solidBoundary);
  CHECK(stopped.hitX);
  CHECK(stopped.touchedUnloaded);
  CHECK(world.loadedSectionCount() == 0);
}

void testPlacementOverlapUsesPlayerBody() {
  const koa::DVec3 eye{0.5, kEyeHeight, 0.5};
  CHECK(koa::playerColliderOverlapsBlock(eye, {0, 0, 0}));
  CHECK(koa::playerColliderOverlapsBlock(eye, {0, 1, 0}));
  CHECK(!koa::playerColliderOverlapsBlock(eye, {1, 0, 0}));
  CHECK(!koa::playerColliderOverlapsBlock(eye, {0, -1, 0}));
}

} // namespace

int main() {
  try {
    testWallStopsMovement();
    testFloorAndCeiling();
    testDiagonalMovementSlidesAlongWall();
    testLargeDeltaCannotTunnel();
    testNegativeCoordinates();
    testWaterIsPassableAndStoneIsSolid();
    testUnloadedWorldCellsDoNotGenerate();
    testPlacementOverlapUsesPlayerBody();
    std::cout << "All KoaVoxel player-collision tests passed\n";
    return 0;
  } catch (const std::exception& error) {
    std::cerr << error.what() << '\n';
    return 1;
  }
}
