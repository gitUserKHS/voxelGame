#include "koa/game/photo_mode.hpp"

#include <algorithm>
#include <cmath>
#include <iomanip>
#include <sstream>

namespace koa {
namespace {

double normalizedTicks(double value) noexcept {
  if (!std::isfinite(value)) return 0.0;
  value = std::fmod(value, 24000.0);
  return value < 0.0 ? value + 24000.0 : value;
}

double length(DVec3 value) noexcept {
  return std::sqrt(value.x * value.x + value.y * value.y + value.z * value.z);
}

} // namespace

bool PhotoModeController::enter(const PhotoModeSnapshot& snapshot) noexcept {
  if (snapshot_) return false;
  snapshot_ = snapshot;
  camera_ = snapshot.camera;
  camera_.fovDegrees = std::clamp(camera_.fovDegrees, 30.0f, 90.0f);
  camera_.exposureEv = std::clamp(camera_.exposureEv, -2.0f, 2.0f);
  camera_.pitch = std::clamp(camera_.pitch, -1.54, 1.54);
  previewTicks_ = normalizedTicks(snapshot.worldTicks);
  previewWeather_ = PhotoWeather::Automatic;
  return true;
}

std::optional<PhotoModeSnapshot> PhotoModeController::leave() noexcept {
  if (!snapshot_) return std::nullopt;
  auto restored = snapshot_;
  snapshot_.reset();
  return restored;
}

void PhotoModeController::move(DVec3 displacement) noexcept {
  if (!snapshot_ || !std::isfinite(displacement.x) || !std::isfinite(displacement.y) ||
      !std::isfinite(displacement.z)) return;
  DVec3 candidate{camera_.position.x + displacement.x,
                  camera_.position.y + displacement.y,
                  camera_.position.z + displacement.z};
  DVec3 fromEntry{candidate.x - snapshot_->camera.position.x,
                  candidate.y - snapshot_->camera.position.y,
                  candidate.z - snapshot_->camera.position.z};
  const double distance = length(fromEntry);
  if (distance > MaxCameraDistance) {
    const double scale = MaxCameraDistance / std::max(distance, 1.0e-9);
    candidate = {snapshot_->camera.position.x + fromEntry.x * scale,
                 snapshot_->camera.position.y + fromEntry.y * scale,
                 snapshot_->camera.position.z + fromEntry.z * scale};
  }
  camera_.position = candidate;
}

void PhotoModeController::rotate(double deltaYaw, double deltaPitch) noexcept {
  if (!snapshot_ || !std::isfinite(deltaYaw) || !std::isfinite(deltaPitch)) return;
  camera_.yaw += deltaYaw;
  camera_.pitch = std::clamp(camera_.pitch + deltaPitch, -1.54, 1.54);
}

void PhotoModeController::setFov(float degrees) noexcept {
  if (!std::isfinite(degrees)) return;
  camera_.fovDegrees = std::clamp(degrees, 30.0f, 90.0f);
}

void PhotoModeController::setExposure(float ev) noexcept {
  if (!std::isfinite(ev)) return;
  camera_.exposureEv = std::clamp(ev, -2.0f, 2.0f);
}

void PhotoModeController::setPreviewTicks(double ticks) noexcept {
  previewTicks_ = normalizedTicks(ticks);
}

void PhotoModeController::setPreviewWeather(PhotoWeather weather) noexcept {
  previewWeather_ = weather;
}

CaptureSize PhotoModeController::chooseCaptureSize(std::uint32_t nativeWidth,
                                                   std::uint32_t nativeHeight,
                                                   bool requestTwoTimes,
                                                   std::uint32_t maxDimension) noexcept {
  if (nativeWidth == 0 || nativeHeight == 0 || maxDimension == 0) return {};
  if (!requestTwoTimes || nativeWidth > maxDimension / 2 || nativeHeight > maxDimension / 2) {
    return {std::min(nativeWidth, maxDimension), std::min(nativeHeight, maxDimension), false};
  }
  return {nativeWidth * 2, nativeHeight * 2, true};
}

std::filesystem::path PhotoModeController::makeCapturePath(
  const std::filesystem::path& directory, std::uint64_t unixMilliseconds) {
  std::ostringstream filename;
  filename << "KoaVoxel_" << std::setfill('0') << std::setw(13) << unixMilliseconds << ".png";
  return directory / filename.str();
}

} // namespace koa
