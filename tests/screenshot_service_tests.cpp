#include "koa/render/screenshot_service.hpp"

#include <array>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <iostream>

#define CHECK(condition) do { if (!(condition)) { \
  std::cerr << "CHECK failed at line " << __LINE__ << ": " #condition "\n"; \
  return EXIT_FAILURE; } } while (false)

int main() {
  namespace fs = std::filesystem;
  const auto root = fs::temp_directory_path() / "koavoxel-screenshot-tests";
  std::error_code ec;
  fs::remove_all(root, ec);

  koa::ScreenshotPixels pixels;
  pixels.width = 2;
  pixels.height = 2;
  pixels.rowStride = 8;
  pixels.order = koa::ScreenshotPixelOrder::Rgba8;
  pixels.bytes = {
    255, 0, 0, 255,   0, 255, 0, 255,
    0, 0, 255, 255,   255, 255, 255, 255
  };

  koa::ScreenshotRequest request;
  request.outputPath = root / "tiny";
  request.requestTwoTimes = true;
  CHECK(!request.includeUserInterface);
  CHECK(koa::screenshotOverlayMode(7.0f, request.includeUserInterface) ==
        koa::ScreenshotHiddenOverlayMode);
  request.includeUserInterface = true;
  CHECK(koa::screenshotOverlayMode(7.0f, request.includeUserInterface) == 7.0f);
  request.includeUserInterface = false;

  koa::ScreenshotService service;
  std::string error;
  CHECK(service.submit(std::move(pixels), request, true, error));
  service.wait();
  const auto result = service.result();
  CHECK(result.status == koa::ScreenshotStatus::Saved);
  CHECK(result.width == 2 && result.height == 2);
  CHECK(result.requestedTwoTimes);
  CHECK(!result.supersampled && result.usedNativeFallback);
  CHECK(result.outputPath.extension() == ".png");
  CHECK(fs::exists(result.outputPath));

  std::ifstream input(result.outputPath, std::ios::binary);
  std::array<unsigned char, 8> signature{};
  input.read(reinterpret_cast<char*>(signature.data()), signature.size());
  const std::array<unsigned char, 8> pngSignature{137, 80, 78, 71, 13, 10, 26, 10};
  CHECK(signature == pngSignature);

  service.reset();
  CHECK(service.result().status == koa::ScreenshotStatus::Idle);

  koa::ScreenshotPixels invalid;
  invalid.width = 2;
  invalid.height = 2;
  invalid.rowStride = 7;
  invalid.bytes.resize(16);
  error.clear();
  CHECK(!service.submit(std::move(invalid), request, false, error));
  CHECK(!error.empty());

  fs::remove_all(root, ec);
  std::cout << "Screenshot service tests passed\n";
  return EXIT_SUCCESS;
}
