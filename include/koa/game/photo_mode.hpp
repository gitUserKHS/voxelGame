#pragma once

#include "koa/world/types.hpp"

#include <cstdint>
#include <filesystem>
#include <optional>

namespace koa {

enum class PhotoWeather : std::uint8_t { Automatic, Clear, Cloudy, GentleRain, Rainbow };

struct PhotoCamera {
  DVec3 position{};
  double yaw{};
  double pitch{};
  float fovDegrees{70.0f};
  float exposureEv{};
};

struct PhotoModeSnapshot {
  PhotoCamera camera{};
  double worldTicks{};
  double effectSeconds{};
  bool astronomicalPaused{};
  std::uint32_t weatherState{};
};

struct CaptureSize {
  std::uint32_t width{};
  std::uint32_t height{};
  bool supersampled{};
};

class PhotoModeController {
public:
  static constexpr double MaxCameraDistance = 64.0;

  bool active() const noexcept { return snapshot_.has_value(); }
  const PhotoCamera& camera() const noexcept { return camera_; }
  PhotoCamera& camera() noexcept { return camera_; }
  PhotoWeather previewWeather() const noexcept { return previewWeather_; }
  double previewTicks() const noexcept { return previewTicks_; }

  bool enter(const PhotoModeSnapshot& snapshot) noexcept;
  std::optional<PhotoModeSnapshot> leave() noexcept;
  void move(DVec3 displacement) noexcept;
  void rotate(double deltaYaw, double deltaPitch) noexcept;
  void setFov(float degrees) noexcept;
  void setExposure(float ev) noexcept;
  void setPreviewTicks(double ticks) noexcept;
  void setPreviewWeather(PhotoWeather weather) noexcept;

  static CaptureSize chooseCaptureSize(std::uint32_t nativeWidth,
                                       std::uint32_t nativeHeight,
                                       bool requestTwoTimes,
                                       std::uint32_t maxDimension = 7680) noexcept;
  static std::filesystem::path makeCapturePath(const std::filesystem::path& directory,
                                               std::uint64_t unixMilliseconds);

private:
  std::optional<PhotoModeSnapshot> snapshot_;
  PhotoCamera camera_{};
  double previewTicks_{};
  PhotoWeather previewWeather_{PhotoWeather::Automatic};
};

} // namespace koa
