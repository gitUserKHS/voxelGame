#pragma once

#include <filesystem>
#include <string>

namespace koa::app {

inline constexpr int kMinQualityLevel = 0;
inline constexpr int kMaxQualityLevel = 2;
inline constexpr float kMinFovDegrees = 60.0f;
inline constexpr float kMaxFovDegrees = 90.0f;
inline constexpr float kMinMouseSensitivity = 0.00025f;
inline constexpr float kMaxMouseSensitivity = 0.005f;
inline constexpr int kMinWindowWidth = 640;
inline constexpr int kMaxWindowWidth = 7680;
inline constexpr int kMinWindowHeight = 360;
inline constexpr int kMaxWindowHeight = 4320;
inline constexpr int kMinFrameLimit = 30;
inline constexpr int kMaxFrameLimit = 240;
inline constexpr float kMinUiScale = 0.75f;
inline constexpr float kMaxUiScale = 1.50f;

struct Settings {
  bool fullscreen{true};
  int qualityPreset{1};
  int viewRadius{6};
  float fovDegrees{70.0f};
  float mouseSensitivity{0.00125f};
  int shadowQuality{2};
  int atmosphereQuality{1};
  int waterQuality{1};
  bool proceduralPbr{true};
  bool adaptiveQuality{true};

  // Version 2 settings. Defaults preserve the version 1 presentation while
  // providing the game shell with stable values before its UI is available.
  std::string language{"ko-KR"};
  bool windowPlacementValid{false};
  int windowX{100};
  int windowY{100};
  int windowWidth{1280};
  int windowHeight{720};
  bool vsync{true};
  int frameLimit{0}; // 0 means uncapped (or display paced when vsync is enabled).
  bool invertY{false};
  int cloudQuality{1};
  int sunShaftQuality{1};
  float masterVolume{0.80f};
  float musicVolume{0.45f};
  float ambientVolume{0.70f};
  float sfxVolume{0.80f};
  float uiVolume{0.75f};
  float uiScale{1.0f};
  bool showCrosshair{true};
  bool reduceGlare{false};
  bool pauseOnFocusLoss{true};
  bool muteOnFocusLoss{true};
  bool tutorialHints{true};

  bool operator==(const Settings&) const = default;
};

Settings sanitizeSettings(Settings settings) noexcept;
Settings loadSettings(const std::filesystem::path& path);
bool saveSettings(const std::filesystem::path& path, const Settings& settings);

} // namespace koa::app
