#include "koa/app/settings.hpp"

#include <chrono>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <limits>
#include <stdexcept>
#include <string>

#define CHECK(condition) do { if (!(condition)) throw std::runtime_error("CHECK failed: " #condition); } while (false)

namespace {

class TemporaryDirectory {
public:
  TemporaryDirectory() {
    const auto suffix = std::chrono::steady_clock::now().time_since_epoch().count();
    path_ = std::filesystem::temp_directory_path() / ("koa_settings_test_" + std::to_string(suffix));
    std::filesystem::create_directories(path_);
  }
  ~TemporaryDirectory() {
    std::error_code error;
    std::filesystem::remove_all(path_, error);
  }
  const std::filesystem::path& path() const { return path_; }

private:
  std::filesystem::path path_;
};

} // namespace

int main() {
  using koa::app::Settings;

  const Settings defaults;
  CHECK(defaults.fullscreen);
  CHECK(defaults.qualityPreset == 1);
  CHECK(defaults.viewRadius == 6);
  CHECK(defaults.fovDegrees == 70.0f);
  CHECK(defaults.mouseSensitivity == 0.00125f);
  CHECK(defaults.shadowQuality == 2);
  CHECK(defaults.atmosphereQuality == 1);
  CHECK(defaults.waterQuality == 1);
  CHECK(defaults.proceduralPbr);
  CHECK(defaults.adaptiveQuality);

  Settings nonFinite = defaults;
  nonFinite.fovDegrees = std::numeric_limits<float>::quiet_NaN();
  nonFinite.mouseSensitivity = std::numeric_limits<float>::quiet_NaN();
  CHECK(koa::app::sanitizeSettings(nonFinite) == defaults);

  TemporaryDirectory temporary;
  const auto missingPath = temporary.path() / "missing.ini";
  CHECK(koa::app::loadSettings(missingPath) == defaults);

  const auto malformedPath = temporary.path() / "malformed.ini";
  {
    std::ofstream output(malformedPath);
    output << "# comments and unknown keys are ignored\n"
           << "unknown_key=123\n"
           << "fullscreen=false\n"
           << "quality_preset=99\n"
           << "view_radius=7\n"
           << "fov_degrees=200\n"
           << "mouse_sensitivity=-4\n"
           << "shadow_quality=-9\n"
           << "atmosphere_quality=not-a-number\n"
           << "water_quality=2\n"
           << "procedural_pbr=maybe\n"
           << "adaptive_quality=0\n"
           << "line_without_separator\n";
  }
  const auto malformed = koa::app::loadSettings(malformedPath);
  CHECK(!malformed.fullscreen);
  CHECK(malformed.qualityPreset == 2);
  CHECK(malformed.viewRadius == 8);
  CHECK(malformed.fovDegrees == koa::app::kMaxFovDegrees);
  CHECK(malformed.mouseSensitivity == koa::app::kMinMouseSensitivity);
  CHECK(malformed.shadowQuality == 0);
  CHECK(malformed.atmosphereQuality == defaults.atmosphereQuality);
  CHECK(malformed.waterQuality == 2);
  CHECK(malformed.proceduralPbr == defaults.proceduralPbr);
  CHECK(!malformed.adaptiveQuality);

  const auto nestedPath = temporary.path() / "nested" / "settings.ini";
  Settings first;
  first.fullscreen = false;
  first.qualityPreset = -1;
  first.viewRadius = 5;
  first.fovDegrees = 55.0f;
  first.mouseSensitivity = 0.00375f;
  first.shadowQuality = 1;
  first.atmosphereQuality = 2;
  first.waterQuality = 0;
  first.proceduralPbr = false;
  first.adaptiveQuality = false;
  CHECK(koa::app::saveSettings(nestedPath, first));
  CHECK(std::filesystem::exists(nestedPath));
  auto temporaryPath = nestedPath;
  temporaryPath += ".tmp";
  CHECK(!std::filesystem::exists(temporaryPath));
  const auto firstLoaded = koa::app::loadSettings(nestedPath);
  CHECK(!firstLoaded.fullscreen);
  CHECK(firstLoaded.qualityPreset == 0);
  CHECK(firstLoaded.viewRadius == 6);
  CHECK(firstLoaded.fovDegrees == koa::app::kMinFovDegrees);
  CHECK(firstLoaded.mouseSensitivity == first.mouseSensitivity);
  CHECK(firstLoaded.shadowQuality == 1);
  CHECK(firstLoaded.atmosphereQuality == 2);
  CHECK(firstLoaded.waterQuality == 0);
  CHECK(!firstLoaded.proceduralPbr);
  CHECK(!firstLoaded.adaptiveQuality);

  Settings replacement;
  replacement.fullscreen = true;
  replacement.qualityPreset = 2;
  replacement.viewRadius = 4;
  replacement.fovDegrees = 89.5f;
  replacement.mouseSensitivity = 0.0005f;
  replacement.shadowQuality = 0;
  replacement.atmosphereQuality = 0;
  replacement.waterQuality = 2;
  CHECK(koa::app::saveSettings(nestedPath, replacement));
  CHECK(koa::app::loadSettings(nestedPath) == replacement);
  CHECK(!std::filesystem::exists(temporaryPath));

  CHECK(!koa::app::saveSettings(temporary.path(), replacement));
  CHECK(!koa::app::saveSettings({}, replacement));

  std::cout << "All KoaVoxel settings tests passed\n";
  return 0;
}
