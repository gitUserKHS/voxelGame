#include "koa/app/settings.hpp"

#include <algorithm>
#include <charconv>
#include <cmath>
#include <fstream>
#include <iomanip>
#include <limits>
#include <optional>
#include <string>
#include <string_view>
#include <system_error>
#include <type_traits>

#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif

namespace koa::app {
namespace {

std::string_view trim(std::string_view value) {
  constexpr std::string_view whitespace = " \t\r\n";
  const auto first = value.find_first_not_of(whitespace);
  if (first == std::string_view::npos) return {};
  const auto last = value.find_last_not_of(whitespace);
  return value.substr(first, last - first + 1);
}

template <typename T>
std::optional<T> parseNumber(std::string_view text) {
  text = trim(text);
  if (text.empty()) return std::nullopt;
  T value{};
  const char* const begin = text.data();
  const char* const end = begin + text.size();
  const auto result = std::from_chars(begin, end, value);
  if (result.ec != std::errc{} || result.ptr != end) return std::nullopt;
  if constexpr (std::is_floating_point_v<T>) {
    if (!std::isfinite(value)) return std::nullopt;
  }
  return value;
}

std::optional<bool> parseBool(std::string_view text) {
  text = trim(text);
  if (text == "1" || text == "true" || text == "TRUE" || text == "True") return true;
  if (text == "0" || text == "false" || text == "FALSE" || text == "False") return false;
  return std::nullopt;
}

int sanitizeViewRadius(int value) noexcept {
  value = std::clamp(value, 4, 8);
  if (value <= 4) return 4;
  if (value <= 6) return 6;
  return 8;
}

float sanitizeUnitFloat(float value, float fallback) noexcept {
  if (!std::isfinite(value)) return fallback;
  return std::clamp(value, 0.0f, 1.0f);
}

bool replaceAtomically(const std::filesystem::path& temporary,
                       const std::filesystem::path& destination) {
#ifdef _WIN32
  return MoveFileExW(temporary.c_str(), destination.c_str(),
                     MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) != FALSE;
#else
  std::error_code error;
  std::filesystem::rename(temporary, destination, error);
  return !error;
#endif
}

} // namespace

Settings sanitizeSettings(Settings settings) noexcept {
  const Settings defaults;
  settings.qualityPreset = std::clamp(settings.qualityPreset, kMinQualityLevel, kMaxQualityLevel);
  settings.viewRadius = sanitizeViewRadius(settings.viewRadius);
  if (!std::isfinite(settings.fovDegrees)) settings.fovDegrees = defaults.fovDegrees;
  if (!std::isfinite(settings.mouseSensitivity)) settings.mouseSensitivity = defaults.mouseSensitivity;
  settings.fovDegrees = std::clamp(settings.fovDegrees, kMinFovDegrees, kMaxFovDegrees);
  settings.mouseSensitivity = std::clamp(settings.mouseSensitivity, kMinMouseSensitivity, kMaxMouseSensitivity);
  settings.shadowQuality = std::clamp(settings.shadowQuality, kMinQualityLevel, kMaxQualityLevel);
  settings.atmosphereQuality = std::clamp(settings.atmosphereQuality, kMinQualityLevel, kMaxQualityLevel);
  settings.waterQuality = std::clamp(settings.waterQuality, kMinQualityLevel, kMaxQualityLevel);
  if (settings.language != "ko-KR" && settings.language != "en-US") {
    settings.language = defaults.language;
  }
  settings.windowX = std::clamp(settings.windowX, -32768, 32767);
  settings.windowY = std::clamp(settings.windowY, -32768, 32767);
  settings.windowWidth = std::clamp(settings.windowWidth, kMinWindowWidth, kMaxWindowWidth);
  settings.windowHeight = std::clamp(settings.windowHeight, kMinWindowHeight, kMaxWindowHeight);
  settings.frameLimit = settings.frameLimit <= 0
                          ? 0
                          : std::clamp(settings.frameLimit, kMinFrameLimit, kMaxFrameLimit);
  settings.cloudQuality = std::clamp(settings.cloudQuality, kMinQualityLevel, kMaxQualityLevel);
  settings.sunShaftQuality = std::clamp(settings.sunShaftQuality, kMinQualityLevel, kMaxQualityLevel);
  settings.masterVolume = sanitizeUnitFloat(settings.masterVolume, defaults.masterVolume);
  settings.musicVolume = sanitizeUnitFloat(settings.musicVolume, defaults.musicVolume);
  settings.ambientVolume = sanitizeUnitFloat(settings.ambientVolume, defaults.ambientVolume);
  settings.sfxVolume = sanitizeUnitFloat(settings.sfxVolume, defaults.sfxVolume);
  settings.uiVolume = sanitizeUnitFloat(settings.uiVolume, defaults.uiVolume);
  if (!std::isfinite(settings.uiScale)) settings.uiScale = defaults.uiScale;
  settings.uiScale = std::clamp(settings.uiScale, kMinUiScale, kMaxUiScale);
  return settings;
}

Settings loadSettings(const std::filesystem::path& path) {
  Settings settings;
  std::ifstream input(path);
  if (!input) return settings;

  std::string line;
  while (std::getline(input, line)) {
    auto text = trim(line);
    if (text.empty() || text.front() == '#' || text.front() == ';') continue;
    const auto separator = text.find('=');
    if (separator == std::string_view::npos) continue;

    auto key = trim(text.substr(0, separator));
    const auto value = trim(text.substr(separator + 1));
    if (key.size() >= 3 && static_cast<unsigned char>(key[0]) == 0xef &&
        static_cast<unsigned char>(key[1]) == 0xbb && static_cast<unsigned char>(key[2]) == 0xbf) {
      key.remove_prefix(3);
      key = trim(key);
    }

    if (key == "fullscreen") {
      if (const auto parsed = parseBool(value)) settings.fullscreen = *parsed;
    } else if (key == "quality_preset") {
      if (const auto parsed = parseNumber<int>(value)) settings.qualityPreset = *parsed;
    } else if (key == "view_radius") {
      if (const auto parsed = parseNumber<int>(value)) settings.viewRadius = *parsed;
    } else if (key == "fov_degrees") {
      if (const auto parsed = parseNumber<float>(value)) settings.fovDegrees = *parsed;
    } else if (key == "mouse_sensitivity") {
      if (const auto parsed = parseNumber<float>(value)) settings.mouseSensitivity = *parsed;
    } else if (key == "shadow_quality") {
      if (const auto parsed = parseNumber<int>(value)) settings.shadowQuality = *parsed;
    } else if (key == "atmosphere_quality") {
      if (const auto parsed = parseNumber<int>(value)) settings.atmosphereQuality = *parsed;
    } else if (key == "water_quality") {
      if (const auto parsed = parseNumber<int>(value)) settings.waterQuality = *parsed;
    } else if (key == "procedural_pbr") {
      if (const auto parsed = parseBool(value)) settings.proceduralPbr = *parsed;
    } else if (key == "adaptive_quality") {
      if (const auto parsed = parseBool(value)) settings.adaptiveQuality = *parsed;
    } else if (key == "language") {
      settings.language = std::string(value);
    } else if (key == "window_placement_valid") {
      if (const auto parsed = parseBool(value)) settings.windowPlacementValid = *parsed;
    } else if (key == "window_x") {
      if (const auto parsed = parseNumber<int>(value)) settings.windowX = *parsed;
    } else if (key == "window_y") {
      if (const auto parsed = parseNumber<int>(value)) settings.windowY = *parsed;
    } else if (key == "window_width") {
      if (const auto parsed = parseNumber<int>(value)) settings.windowWidth = *parsed;
    } else if (key == "window_height") {
      if (const auto parsed = parseNumber<int>(value)) settings.windowHeight = *parsed;
    } else if (key == "vsync") {
      if (const auto parsed = parseBool(value)) settings.vsync = *parsed;
    } else if (key == "frame_limit") {
      if (const auto parsed = parseNumber<int>(value)) settings.frameLimit = *parsed;
    } else if (key == "invert_y") {
      if (const auto parsed = parseBool(value)) settings.invertY = *parsed;
    } else if (key == "cloud_quality") {
      if (const auto parsed = parseNumber<int>(value)) settings.cloudQuality = *parsed;
    } else if (key == "sun_shaft_quality") {
      if (const auto parsed = parseNumber<int>(value)) settings.sunShaftQuality = *parsed;
    } else if (key == "master_volume") {
      if (const auto parsed = parseNumber<float>(value)) settings.masterVolume = *parsed;
    } else if (key == "music_volume") {
      if (const auto parsed = parseNumber<float>(value)) settings.musicVolume = *parsed;
    } else if (key == "ambient_volume") {
      if (const auto parsed = parseNumber<float>(value)) settings.ambientVolume = *parsed;
    } else if (key == "sfx_volume") {
      if (const auto parsed = parseNumber<float>(value)) settings.sfxVolume = *parsed;
    } else if (key == "ui_volume") {
      if (const auto parsed = parseNumber<float>(value)) settings.uiVolume = *parsed;
    } else if (key == "ui_scale") {
      if (const auto parsed = parseNumber<float>(value)) settings.uiScale = *parsed;
    } else if (key == "show_crosshair") {
      if (const auto parsed = parseBool(value)) settings.showCrosshair = *parsed;
    } else if (key == "reduce_glare") {
      if (const auto parsed = parseBool(value)) settings.reduceGlare = *parsed;
    } else if (key == "pause_on_focus_loss") {
      if (const auto parsed = parseBool(value)) settings.pauseOnFocusLoss = *parsed;
    } else if (key == "mute_on_focus_loss") {
      if (const auto parsed = parseBool(value)) settings.muteOnFocusLoss = *parsed;
    } else if (key == "tutorial_hints") {
      if (const auto parsed = parseBool(value)) settings.tutorialHints = *parsed;
    }
  }

  return sanitizeSettings(settings);
}

bool saveSettings(const std::filesystem::path& path, const Settings& source) {
  if (path.empty()) return false;
  std::error_code error;
  const auto parent = path.parent_path();
  if (!parent.empty()) {
    std::filesystem::create_directories(parent, error);
    if (error) return false;
  }

  auto temporary = path;
  temporary += ".tmp";
  const Settings settings = sanitizeSettings(source);
  {
    std::ofstream output(temporary, std::ios::out | std::ios::trunc);
    if (!output) return false;
    output << "# KoaVoxel settings\n"
           << "version=2\n"
           << "fullscreen=" << (settings.fullscreen ? 1 : 0) << '\n'
           << "quality_preset=" << settings.qualityPreset << '\n'
           << "view_radius=" << settings.viewRadius << '\n'
           << std::setprecision(std::numeric_limits<float>::max_digits10)
           << "fov_degrees=" << settings.fovDegrees << '\n'
           << "mouse_sensitivity=" << settings.mouseSensitivity << '\n'
           << "shadow_quality=" << settings.shadowQuality << '\n'
           << "atmosphere_quality=" << settings.atmosphereQuality << '\n'
           << "water_quality=" << settings.waterQuality << '\n'
           << "procedural_pbr=" << (settings.proceduralPbr ? 1 : 0) << '\n'
           << "adaptive_quality=" << (settings.adaptiveQuality ? 1 : 0) << '\n'
           << "language=" << settings.language << '\n'
           << "window_placement_valid=" << (settings.windowPlacementValid ? 1 : 0) << '\n'
           << "window_x=" << settings.windowX << '\n'
           << "window_y=" << settings.windowY << '\n'
           << "window_width=" << settings.windowWidth << '\n'
           << "window_height=" << settings.windowHeight << '\n'
           << "vsync=" << (settings.vsync ? 1 : 0) << '\n'
           << "frame_limit=" << settings.frameLimit << '\n'
           << "invert_y=" << (settings.invertY ? 1 : 0) << '\n'
           << "cloud_quality=" << settings.cloudQuality << '\n'
           << "sun_shaft_quality=" << settings.sunShaftQuality << '\n'
           << "master_volume=" << settings.masterVolume << '\n'
           << "music_volume=" << settings.musicVolume << '\n'
           << "ambient_volume=" << settings.ambientVolume << '\n'
           << "sfx_volume=" << settings.sfxVolume << '\n'
           << "ui_volume=" << settings.uiVolume << '\n'
           << "ui_scale=" << settings.uiScale << '\n'
           << "show_crosshair=" << (settings.showCrosshair ? 1 : 0) << '\n'
           << "reduce_glare=" << (settings.reduceGlare ? 1 : 0) << '\n'
           << "pause_on_focus_loss=" << (settings.pauseOnFocusLoss ? 1 : 0) << '\n'
           << "mute_on_focus_loss=" << (settings.muteOnFocusLoss ? 1 : 0) << '\n'
           << "tutorial_hints=" << (settings.tutorialHints ? 1 : 0) << '\n';
    output.flush();
    if (!output) {
      output.close();
      std::filesystem::remove(temporary, error);
      return false;
    }
    output.close();
    if (!output) {
      std::filesystem::remove(temporary, error);
      return false;
    }
  }

  if (replaceAtomically(temporary, path)) return true;
  std::filesystem::remove(temporary, error);
  return false;
}

} // namespace koa::app
