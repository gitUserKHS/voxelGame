#include "koa/game/creative_mode.hpp"
#include "koa/world/world.hpp"
#include <cmath>
#include <iostream>
#include <limits>
#include <memory>
#include <stdexcept>

#define CHECK(condition) do { if (!(condition)) throw std::runtime_error("CHECK failed: " #condition); } while (false)
#define CHECK_NEAR(actual, expected, tolerance) do { if (std::abs((actual) - (expected)) > (tolerance)) throw std::runtime_error("CHECK_NEAR failed: " #actual); } while (false)

namespace {

class EmptyGenerator final : public koa::IWorldGenerator {
public:
  std::shared_ptr<koa::Section> generate(koa::SectionCoord coord) const override {
    auto section = std::make_shared<koa::Section>();
    section->coord = coord;
    section->blocks.fill(koa::Air);
    section->state = koa::SectionState::CpuReady;
    return section;
  }

  std::uint64_t seed() const override { return 7; }
};

void testHotbar() {
  koa::HotbarState hotbar;
  CHECK(hotbar.selectedSlot() == 0);
  CHECK(hotbar.selectedBlock() == koa::Stone);
  CHECK(hotbar.slots()[4] == koa::Water);

  CHECK(hotbar.selectSlot(8));
  CHECK(hotbar.selectedBlock() == koa::Cactus);
  CHECK(!hotbar.selectSlot(koa::HotbarState::SlotCount));
  CHECK(hotbar.selectedSlot() == 8);

  hotbar.scroll(1);
  CHECK(hotbar.selectedSlot() == 0);
  hotbar.scroll(-1);
  CHECK(hotbar.selectedSlot() == 8);
  hotbar.scroll(19);
  CHECK(hotbar.selectedSlot() == 0);

  CHECK(hotbar.pick(koa::Grass));
  CHECK(hotbar.selectedSlot() == 1);
  CHECK(hotbar.selectedBlock() == koa::Grass);

  CHECK(hotbar.selectSlot(4));
  CHECK(hotbar.pick(koa::DiamondOre));
  CHECK(hotbar.selectedSlot() == 4);
  CHECK(hotbar.selectedBlock() == koa::DiamondOre);
  koa::HotbarState::Slots restored{koa::Moonstone, koa::StarGlass, koa::Air, koa::Bedrock,
    static_cast<koa::BlockId>(koa::BlockCount + 2), koa::Grass, koa::Sand,
    koa::AmberLantern, koa::DreamSand};
  hotbar.restore(restored, 99);
  CHECK(hotbar.selectedSlot() == 8);
  CHECK(hotbar.slots()[0] == koa::Moonstone);
  CHECK(hotbar.slots()[2] == koa::Stone);
  CHECK(hotbar.slots()[3] == koa::Stone);
  CHECK(hotbar.slots()[4] == koa::Stone);
  const auto unchanged = hotbar.slots();
  CHECK(!hotbar.pick(koa::Air));
  CHECK(!hotbar.pick(koa::BlockCount));
  CHECK(hotbar.slots() == unchanged);
}

void testWorldClock() {
  koa::WorldClock clock(23990.0);
  clock.update(1.0);
  CHECK(clock.ticks() == 10.0);

  clock.setPaused(true);
  clock.update(3.0);
  CHECK(clock.ticks() == 10.0);
  clock.togglePaused();
  CHECK(!clock.paused());

  clock.setTicks(-1.0);
  CHECK(clock.ticks() == 23999.0);
  clock.stepTicks(2.0);
  CHECK(clock.ticks() == 1.0);
  clock.setTicks(24001.0);
  CHECK(clock.ticks() == 1.0);

  clock.setTicksPerSecond(40.0);
  clock.update(0.5);
  CHECK(clock.ticks() == 21.0);
  clock.setTicksPerSecond(-5.0);
  CHECK(clock.ticksPerSecond() == 0.0);
  clock.update(10.0);
  CHECK(clock.ticks() == 21.0);
}

void testRaycastModes() {
  koa::World world(std::make_unique<EmptyGenerator>());
  CHECK(world.setBlock(0, 0, 0, koa::Water));
  CHECK(world.setBlock(1, 0, 0, koa::Stone));

  const koa::DVec3 origin{-1.5, 0.5, 0.5};
  const koa::DVec3 direction{1.0, 0.0, 0.0};
  const auto defaultHit = world.raycast(origin, direction, 4.0);
  CHECK(defaultHit);
  CHECK(defaultHit->id == koa::Stone);
  CHECK((defaultHit->block == koa::IVec3{1, 0, 0}));
  CHECK((defaultHit->previous == koa::IVec3{0, 0, 0}));

  const auto solidHit = world.raycast(origin, direction, 4.0, koa::RaycastMode::SolidOnly);
  CHECK(solidHit && solidHit->block == defaultHit->block);

  const auto anyHit = world.raycast(origin, direction, 4.0, koa::RaycastMode::AnyNonAir);
  CHECK(anyHit);
  CHECK(anyHit->id == koa::Water);
  CHECK((anyHit->block == koa::IVec3{0, 0, 0}));
  CHECK((anyHit->previous == koa::IVec3{-1, 0, 0}));
}

void pressForward(koa::PlayerMovementState& movement, double deltaSeconds = 0.0) {
  movement.updateForwardTap(deltaSeconds, true, true);
}

void releaseForward(koa::PlayerMovementState& movement, double deltaSeconds = 0.0) {
  movement.updateForwardTap(deltaSeconds, false, false);
}

void testForwardDoubleTap() {
  koa::PlayerMovementState movement;
  CHECK(movement.flying());
  CHECK(!movement.walking());
  CHECK(!movement.fastForward());
  CHECK_NEAR(movement.doubleTapWindowSeconds(), 0.30, 1.0e-12);

  // One press never enables fast movement, regardless of how long it is held.
  pressForward(movement);
  movement.updateForwardTap(0.15, true, false);
  CHECK(!movement.fastForward());
  releaseForward(movement, 0.05);
  CHECK(!movement.fastForward());
  movement.resetTransient();

  // A released second press inside the window latches fast movement only for
  // the lifetime of that second press.
  pressForward(movement, 0.05);
  releaseForward(movement, 0.05);
  pressForward(movement, 0.10);
  CHECK(movement.fastForward());
  movement.updateForwardTap(0.50, true, false);
  CHECK(movement.fastForward());
  releaseForward(movement);
  CHECK(!movement.fastForward());
  movement.resetTransient();

  // A duplicate pressed report while still held cannot satisfy the required
  // release between taps.
  pressForward(movement);
  movement.updateForwardTap(0.05, true, true);
  CHECK(!movement.fastForward());
  releaseForward(movement, 0.05);
  pressForward(movement, 0.05);
  CHECK(movement.fastForward());
}

void testForwardDoubleTapExpiryAndConfiguration() {
  koa::PlayerMovementState movement(koa::PlayerMovementMode::Flying, 0.10);
  CHECK_NEAR(movement.doubleTapWindowSeconds(), 0.10, 1.0e-12);
  pressForward(movement);
  releaseForward(movement, 0.05);
  pressForward(movement, 0.051);
  CHECK(!movement.fastForward());

  // The expired second press becomes a fresh first press.
  releaseForward(movement, 0.01);
  pressForward(movement, 0.01);
  CHECK(movement.fastForward());

  // Exactly on the boundary is valid.
  movement.resetTransient();
  pressForward(movement);
  releaseForward(movement, 0.15);
  pressForward(movement, 0.15);
  CHECK(!movement.fastForward()); // Configured window is still 0.10 seconds.
  movement.setDoubleTapWindowSeconds(0.30);
  pressForward(movement);
  releaseForward(movement, 0.15);
  pressForward(movement, 0.15);
  CHECK(movement.fastForward());

  movement.setDoubleTapWindowSeconds(std::numeric_limits<double>::quiet_NaN());
  CHECK_NEAR(movement.doubleTapWindowSeconds(), 0.30, 1.0e-12);
  movement.setDoubleTapWindowSeconds(-1.0);
  CHECK_NEAR(movement.doubleTapWindowSeconds(), 0.30, 1.0e-12);

  // Invalid frame deltas are sanitized to zero and cannot expire a valid tap.
  pressForward(movement);
  releaseForward(movement, std::numeric_limits<double>::infinity());
  pressForward(movement, -2.0);
  CHECK(movement.fastForward());
}

void testMovementModeResetAndWalkingPhysics() {
  koa::PlayerMovementState movement;
  pressForward(movement);
  releaseForward(movement, 0.05);
  pressForward(movement, 0.05);
  CHECK(movement.fastForward());

  movement.toggleMode();
  CHECK(movement.walking());
  CHECK(!movement.fastForward());
  CHECK(!movement.grounded());
  CHECK_NEAR(movement.verticalVelocity(), 0.0, 1.0e-12);

  movement.applyWalkingGravity(0.10);
  CHECK_NEAR(movement.verticalVelocity(), -2.8, 1.0e-12);
  movement.resolveVerticalCollision(true, -0.28);
  CHECK(movement.grounded());
  CHECK_NEAR(movement.verticalVelocity(), 0.0, 1.0e-12);
  CHECK(movement.tryJump());
  CHECK(!movement.grounded());
  CHECK_NEAR(movement.verticalVelocity(), 8.5, 1.0e-12);
  CHECK(!movement.tryJump());
  movement.applyWalkingGravity(0.10);
  CHECK_NEAR(movement.verticalVelocity(), 5.7, 1.0e-12);
  movement.resolveVerticalCollision(true, 0.57);
  CHECK(!movement.grounded());
  CHECK_NEAR(movement.verticalVelocity(), 0.0, 1.0e-12);

  movement.applyWalkingGravity(100.0);
  CHECK_NEAR(movement.verticalVelocity(), -48.0, 1.0e-12);
  movement.applyWalkingGravity(std::numeric_limits<double>::quiet_NaN());
  CHECK_NEAR(movement.verticalVelocity(), -48.0, 1.0e-12);

  movement.toggleMode();
  CHECK(movement.flying());
  CHECK_NEAR(movement.verticalVelocity(), 0.0, 1.0e-12);
  CHECK(!movement.tryJump());
  movement.applyWalkingGravity(1.0);
  CHECK_NEAR(movement.verticalVelocity(), 0.0, 1.0e-12);

  movement.reset(koa::PlayerMovementMode::Walking);
  CHECK(movement.walking());
  CHECK(!movement.fastForward());
  movement.reset();
  CHECK(movement.flying());
}

} // namespace

int main() {
  try {
    testHotbar();
    testWorldClock();
    testRaycastModes();
    testForwardDoubleTap();
    testForwardDoubleTapExpiryAndConfiguration();
    testMovementModeResetAndWalkingPhysics();
    std::cout << "All KoaVoxel creative-mode tests passed\n";
    return 0;
  } catch (const std::exception& error) {
    std::cerr << error.what() << '\n';
    return 1;
  }
}
