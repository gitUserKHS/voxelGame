#pragma once

#include "koa/world/block.hpp"
#include <array>
#include <cstddef>
#include <cstdint>

namespace koa {

class HotbarState {
public:
  static constexpr std::size_t SlotCount = 9;
  using Slots = std::array<BlockId, SlotCount>;

  HotbarState();

  const Slots& slots() const noexcept { return slots_; }
  std::size_t selectedSlot() const noexcept { return selectedSlot_; }
  BlockId selectedBlock() const noexcept { return slots_[selectedSlot_]; }

  bool selectSlot(std::size_t slot) noexcept;
  void scroll(int slotOffset) noexcept;
  bool assign(BlockId block) noexcept;
  bool assignToSlot(std::size_t slot, BlockId block) noexcept;
  bool pick(BlockId block) noexcept;
  void restore(const Slots& slots, std::size_t selectedSlot) noexcept;

  static constexpr bool isAssignable(BlockId block) noexcept {
    return block != Air && block != Bedrock && block < BlockCount;
  }

private:
  Slots slots_{};
  std::size_t selectedSlot_{};
};

class WorldClock {
public:
  static constexpr double TicksPerDay = 24000.0;
  static constexpr double DefaultTicksPerSecond = 20.0;

  explicit WorldClock(double ticks = 1000.0, double ticksPerSecond = DefaultTicksPerSecond) noexcept;

  double ticks() const noexcept { return ticks_; }
  double ticksPerSecond() const noexcept { return ticksPerSecond_; }
  bool paused() const noexcept { return paused_; }

  void update(double deltaSeconds) noexcept;
  void setTicks(double ticks) noexcept;
  void stepTicks(double deltaTicks) noexcept;
  void setTicksPerSecond(double ticksPerSecond) noexcept;
  void setPaused(bool paused) noexcept { paused_ = paused; }
  void togglePaused() noexcept { paused_ = !paused_; }

  static double normalizeTicks(double ticks) noexcept;

private:
  double ticks_{};
  double ticksPerSecond_{DefaultTicksPerSecond};
  bool paused_{};
};

enum class PlayerMovementMode : std::uint8_t {
  Walking,
  Flying,
};

// Deterministic, input-device-independent state used by the live creative
// movement path. The caller supplies the mapped MoveForward action state, so
// double-tap fast movement continues to work after a control is rebound.
class PlayerMovementState {
public:
  static constexpr double DefaultDoubleTapWindowSeconds = 0.30;
  static constexpr double WalkingGravityMetresPerSecondSquared = -28.0;
  static constexpr double WalkingJumpSpeedMetresPerSecond = 8.5;
  static constexpr double WalkingTerminalFallSpeedMetresPerSecond = -48.0;

  explicit PlayerMovementState(
      PlayerMovementMode mode = PlayerMovementMode::Flying,
      double doubleTapWindowSeconds = DefaultDoubleTapWindowSeconds) noexcept;

  PlayerMovementMode mode() const noexcept { return mode_; }
  bool walking() const noexcept { return mode_ == PlayerMovementMode::Walking; }
  bool flying() const noexcept { return mode_ == PlayerMovementMode::Flying; }
  bool fastForward() const noexcept { return fastForward_; }
  double doubleTapWindowSeconds() const noexcept { return doubleTapWindowSeconds_; }
  double verticalVelocity() const noexcept { return verticalVelocity_; }
  bool grounded() const noexcept { return grounded_; }

  // forwardPressed is the mapped action's rising edge. A second rising edge is
  // accepted only after the first press has been observed released and while
  // the configured window is still open. Fast movement ends on release.
  void updateForwardTap(
      double deltaSeconds,
      bool forwardHeld,
      bool forwardPressed) noexcept;

  void setDoubleTapWindowSeconds(double seconds) noexcept;
  void setMode(PlayerMovementMode mode) noexcept;
  void toggleMode() noexcept;
  void reset(PlayerMovementMode mode = PlayerMovementMode::Flying) noexcept;
  void resetTransient() noexcept;

  // Walking physics helpers. Gravity deliberately runs while grounded so the
  // collision sweep continues to probe the floor. The caller should pass the
  // resulting vertical displacement and then report the collision result.
  void applyWalkingGravity(double deltaSeconds) noexcept;
  bool tryJump() noexcept;
  void resolveVerticalCollision(bool hitY, double requestedVerticalDisplacement) noexcept;

private:
  static PlayerMovementMode sanitizeMode(PlayerMovementMode mode) noexcept;
  static double sanitizeDoubleTapWindow(double seconds) noexcept;
  static double sanitizeDeltaSeconds(double deltaSeconds) noexcept;
  void clearForwardTap() noexcept;

  PlayerMovementMode mode_{PlayerMovementMode::Flying};
  double doubleTapWindowSeconds_{DefaultDoubleTapWindowSeconds};
  double firstTapElapsedSeconds_{};
  double verticalVelocity_{};
  bool firstTapArmed_{};
  bool releaseObserved_{};
  bool forwardWasHeld_{};
  bool fastForward_{};
  bool grounded_{};
};

} // namespace koa
