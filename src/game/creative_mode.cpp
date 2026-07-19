#include "koa/game/creative_mode.hpp"
#include <algorithm>
#include <cmath>
#include <iterator>

namespace koa {

HotbarState::HotbarState()
    : slots_{Stone, Grass, Dirt, Sand, Water, Log, Leaves, GlowCrystal, Cactus} {}

bool HotbarState::selectSlot(std::size_t slot) noexcept {
  if (slot >= SlotCount) return false;
  selectedSlot_ = slot;
  return true;
}

void HotbarState::scroll(int slotOffset) noexcept {
  constexpr int count = static_cast<int>(SlotCount);
  const int offset = slotOffset % count;
  const int selected = (static_cast<int>(selectedSlot_) + offset + count) % count;
  selectedSlot_ = static_cast<std::size_t>(selected);
}

bool HotbarState::assign(BlockId block) noexcept {
  if (!isAssignable(block)) return false;
  slots_[selectedSlot_] = block;
  return true;
}

bool HotbarState::assignToSlot(std::size_t slot, BlockId block) noexcept {
  if (slot >= SlotCount || !isAssignable(block)) return false;
  slots_[slot] = block;
  selectedSlot_ = slot;
  return true;
}

bool HotbarState::pick(BlockId block) noexcept {
  if (!isAssignable(block)) return false;
  if (const auto found = std::find(slots_.begin(), slots_.end(), block); found != slots_.end()) {
    selectedSlot_ = static_cast<std::size_t>(std::distance(slots_.begin(), found));
  } else {
    slots_[selectedSlot_] = block;
  }
  return true;
}

void HotbarState::restore(const Slots& slots, std::size_t selectedSlot) noexcept {
  slots_ = slots;
  for (auto& block : slots_) {
    if (!isAssignable(block)) block = Stone;
  }
  selectedSlot_ = std::min(selectedSlot, SlotCount - 1);
}

WorldClock::WorldClock(double ticks, double ticksPerSecond) noexcept
    : ticks_(normalizeTicks(ticks)) {
  setTicksPerSecond(ticksPerSecond);
}

void WorldClock::update(double deltaSeconds) noexcept {
  if (paused_ || !std::isfinite(deltaSeconds) || deltaSeconds <= 0.0) return;
  stepTicks(deltaSeconds * ticksPerSecond_);
}

void WorldClock::setTicks(double ticks) noexcept {
  ticks_ = normalizeTicks(ticks);
}

void WorldClock::stepTicks(double deltaTicks) noexcept {
  if (!std::isfinite(deltaTicks)) return;
  ticks_ = normalizeTicks(ticks_ + deltaTicks);
}

void WorldClock::setTicksPerSecond(double ticksPerSecond) noexcept {
  ticksPerSecond_ = std::isfinite(ticksPerSecond) ? std::max(0.0, ticksPerSecond) : DefaultTicksPerSecond;
}

double WorldClock::normalizeTicks(double ticks) noexcept {
  if (!std::isfinite(ticks)) return 0.0;
  ticks = std::fmod(ticks, TicksPerDay);
  return ticks < 0.0 ? ticks + TicksPerDay : ticks;
}

PlayerMovementState::PlayerMovementState(
    PlayerMovementMode mode,
    double doubleTapWindowSeconds) noexcept
    : mode_(sanitizeMode(mode)),
      doubleTapWindowSeconds_(sanitizeDoubleTapWindow(doubleTapWindowSeconds)) {}

void PlayerMovementState::updateForwardTap(
    double deltaSeconds,
    bool forwardHeld,
    bool forwardPressed) noexcept {
  if (firstTapArmed_) {
    firstTapElapsedSeconds_ += sanitizeDeltaSeconds(deltaSeconds);
    if (firstTapElapsedSeconds_ > doubleTapWindowSeconds_) {
      firstTapArmed_ = false;
      releaseObserved_ = false;
      firstTapElapsedSeconds_ = 0.0;
    }
  }

  const bool releasedThisFrame = forwardWasHeld_ && !forwardHeld;
  if (releasedThisFrame) {
    if (firstTapArmed_) releaseObserved_ = true;
    fastForward_ = false;
  }

  // Ignore duplicate rising-edge reports while the physical/mapped action is
  // still held. This makes the required release between taps explicit.
  const bool pressedThisFrame = forwardPressed && forwardHeld && !forwardWasHeld_;
  if (pressedThisFrame) {
    if (firstTapArmed_ && releaseObserved_) {
      fastForward_ = true;
      firstTapArmed_ = false;
      releaseObserved_ = false;
      firstTapElapsedSeconds_ = 0.0;
    } else {
      firstTapArmed_ = true;
      releaseObserved_ = false;
      firstTapElapsedSeconds_ = 0.0;
      fastForward_ = false;
    }
  }

  if (!forwardHeld) fastForward_ = false;
  forwardWasHeld_ = forwardHeld;
}

void PlayerMovementState::setDoubleTapWindowSeconds(double seconds) noexcept {
  doubleTapWindowSeconds_ = sanitizeDoubleTapWindow(seconds);
  clearForwardTap();
}

void PlayerMovementState::setMode(PlayerMovementMode mode) noexcept {
  mode = sanitizeMode(mode);
  if (mode_ == mode) return;
  mode_ = mode;
  resetTransient();
}

void PlayerMovementState::toggleMode() noexcept {
  setMode(flying() ? PlayerMovementMode::Walking : PlayerMovementMode::Flying);
}

void PlayerMovementState::reset(PlayerMovementMode mode) noexcept {
  mode_ = sanitizeMode(mode);
  resetTransient();
}

void PlayerMovementState::resetTransient() noexcept {
  clearForwardTap();
  verticalVelocity_ = 0.0;
  grounded_ = false;
}

void PlayerMovementState::applyWalkingGravity(double deltaSeconds) noexcept {
  if (!walking()) return;
  const double dt = sanitizeDeltaSeconds(deltaSeconds);
  verticalVelocity_ = std::max(
      WalkingTerminalFallSpeedMetresPerSecond,
      verticalVelocity_ + WalkingGravityMetresPerSecondSquared * dt);
}

bool PlayerMovementState::tryJump() noexcept {
  if (!walking() || !grounded_) return false;
  verticalVelocity_ = WalkingJumpSpeedMetresPerSecond;
  grounded_ = false;
  return true;
}

void PlayerMovementState::resolveVerticalCollision(
    bool hitY,
    double requestedVerticalDisplacement) noexcept {
  if (!walking() || !std::isfinite(requestedVerticalDisplacement)) return;
  if (requestedVerticalDisplacement < 0.0) grounded_ = hitY;
  else if (requestedVerticalDisplacement > 0.0 && hitY) grounded_ = false;
  if (hitY) verticalVelocity_ = 0.0;
}

PlayerMovementMode PlayerMovementState::sanitizeMode(PlayerMovementMode mode) noexcept {
  return mode == PlayerMovementMode::Walking || mode == PlayerMovementMode::Flying
      ? mode
      : PlayerMovementMode::Flying;
}

double PlayerMovementState::sanitizeDoubleTapWindow(double seconds) noexcept {
  return std::isfinite(seconds) && seconds > 0.0
      ? seconds
      : DefaultDoubleTapWindowSeconds;
}

double PlayerMovementState::sanitizeDeltaSeconds(double deltaSeconds) noexcept {
  return std::isfinite(deltaSeconds) && deltaSeconds > 0.0 ? deltaSeconds : 0.0;
}

void PlayerMovementState::clearForwardTap() noexcept {
  firstTapElapsedSeconds_ = 0.0;
  firstTapArmed_ = false;
  releaseObserved_ = false;
  forwardWasHeld_ = false;
  fastForward_ = false;
}

} // namespace koa
