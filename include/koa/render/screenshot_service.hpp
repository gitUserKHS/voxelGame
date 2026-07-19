#pragma once

#include <cstdint>
#include <filesystem>
#include <memory>
#include <string>
#include <vector>

namespace koa {

inline constexpr std::uint32_t MaxScreenshotWidth = 7680;
inline constexpr std::uint32_t MaxScreenshotHeight = 4320;

enum class ScreenshotStatus : std::uint8_t {
  Idle,
  Queued,
  Capturing,
  Encoding,
  Saved,
  Failed
};

struct ScreenshotRequest {
  std::filesystem::path outputPath;
  bool requestTwoTimes{};
  std::uint32_t maxWidth{MaxScreenshotWidth};
  std::uint32_t maxHeight{MaxScreenshotHeight};
  // Photo captures are clean by default. Callers may opt in when they
  // intentionally want the current HUD/menu embedded in the PNG.
  bool includeUserInterface{};
};

inline constexpr float ScreenshotHiddenOverlayMode = 12.0f;

constexpr float screenshotOverlayMode(float visibleMode,
                                      bool includeUserInterface) noexcept {
  return includeUserInterface ? visibleMode : ScreenshotHiddenOverlayMode;
}

struct ScreenshotResult {
  ScreenshotStatus status{ScreenshotStatus::Idle};
  std::filesystem::path outputPath;
  std::uint32_t width{};
  std::uint32_t height{};
  bool requestedTwoTimes{};
  bool supersampled{};
  bool usedNativeFallback{};
  std::string error;

  bool complete() const noexcept {
    return status == ScreenshotStatus::Saved || status == ScreenshotStatus::Failed;
  }
};

enum class ScreenshotPixelOrder : std::uint8_t {
  Bgra8,
  Rgba8
};

struct ScreenshotPixels {
  std::uint32_t width{};
  std::uint32_t height{};
  std::uint32_t rowStride{};
  ScreenshotPixelOrder order{ScreenshotPixelOrder::Bgra8};
  std::vector<std::uint8_t> bytes;
};

// Owns the slow filesystem/PNG portion of screenshot capture. Vulkan readback
// is deliberately kept in VulkanRenderer; WIC encoding runs on this service's
// worker so a large 4K PNG cannot block world streaming or window messages.
class ScreenshotService {
public:
  ScreenshotService();
  ~ScreenshotService();
  ScreenshotService(const ScreenshotService&) = delete;
  ScreenshotService& operator=(const ScreenshotService&) = delete;

  bool submit(ScreenshotPixels pixels,
              const ScreenshotRequest& request,
              bool usedNativeFallback,
              std::string& error);
  ScreenshotResult result() const;
  bool busy() const;
  void reset();
  void wait();

private:
  struct Impl;
  std::unique_ptr<Impl> impl_;
};

} // namespace koa
