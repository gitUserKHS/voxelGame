#include "koa/game/photo_mode.hpp"

#include <cmath>
#include <cstdlib>
#include <iostream>

#define CHECK(condition) do { if (!(condition)) { \
  std::cerr << "CHECK failed at line " << __LINE__ << ": " #condition "\n"; \
  return EXIT_FAILURE; } } while (false)

int main() {
  koa::PhotoModeController photo;
  koa::PhotoModeSnapshot snapshot;
  snapshot.camera.position = {10.0, 80.0, -4.0};
  snapshot.camera.yaw = 1.0;
  snapshot.camera.pitch = -0.2;
  snapshot.camera.fovDegrees = 70.0f;
  snapshot.worldTicks = 25000.0;
  snapshot.effectSeconds = 42.0;
  snapshot.astronomicalPaused = false;
  snapshot.weatherState = 2;

  CHECK(photo.enter(snapshot));
  CHECK(!photo.enter(snapshot));
  CHECK(photo.active());
  CHECK(std::abs(photo.previewTicks() - 1000.0) < 0.001);
  photo.move({1000.0, 0.0, 0.0});
  CHECK(std::abs(photo.camera().position.x - 74.0) < 0.001);
  photo.setFov(120.0f);
  photo.setExposure(-5.0f);
  CHECK(photo.camera().fovDegrees == 90.0f);
  CHECK(photo.camera().exposureEv == -2.0f);
  photo.setPreviewTicks(-1000.0);
  CHECK(std::abs(photo.previewTicks() - 23000.0) < 0.001);
  photo.setPreviewWeather(koa::PhotoWeather::Rainbow);
  CHECK(photo.previewWeather() == koa::PhotoWeather::Rainbow);

  const auto twoTimes = koa::PhotoModeController::chooseCaptureSize(2560, 1440, true);
  CHECK(twoTimes.width == 5120 && twoTimes.height == 2880 && twoTimes.supersampled);
  const auto fallback = koa::PhotoModeController::chooseCaptureSize(4096, 2160, true);
  CHECK(fallback.width == 4096 && fallback.height == 2160 && !fallback.supersampled);
  CHECK(koa::PhotoModeController::makeCapturePath("shots", 123).filename() ==
        "KoaVoxel_0000000000123.png");

  const auto restored = photo.leave();
  CHECK(restored.has_value());
  CHECK(restored->worldTicks == snapshot.worldTicks);
  CHECK(restored->weatherState == snapshot.weatherState);
  CHECK(!photo.active());
  CHECK(!photo.leave());

  std::cout << "Photo mode tests passed\n";
  return EXIT_SUCCESS;
}
