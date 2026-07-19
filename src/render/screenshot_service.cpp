#include "koa/render/screenshot_service.hpp"

#include <algorithm>
#include <cstring>
#include <future>
#include <iomanip>
#include <limits>
#include <mutex>
#include <sstream>
#include <system_error>
#include <thread>

#ifdef _WIN32
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#include <wincodec.h>
#include <wrl/client.h>
#endif

namespace koa {
namespace {

bool validPixels(const ScreenshotPixels& pixels, std::string& error) {
  if (pixels.width == 0 || pixels.height == 0) {
    error = "Screenshot dimensions must be non-zero";
    return false;
  }
  if (pixels.width > MaxScreenshotWidth || pixels.height > MaxScreenshotHeight) {
    error = "Screenshot exceeds the 7680x4320 safety limit";
    return false;
  }
  if (pixels.width > std::numeric_limits<std::uint32_t>::max() / 4u) {
    error = "Screenshot row size overflowed";
    return false;
  }
  const auto minimumStride = pixels.width * 4u;
  if (pixels.rowStride < minimumStride) {
    error = "Screenshot row stride is too small";
    return false;
  }
  const auto required = static_cast<std::uint64_t>(pixels.rowStride) * pixels.height;
  if (required > pixels.bytes.size()) {
    error = "Screenshot pixel buffer is truncated";
    return false;
  }
  return true;
}

std::filesystem::path pngPath(std::filesystem::path path) {
  if (path.extension() != ".png" && path.extension() != ".PNG") {
    path += ".png";
  }
  return path;
}

#ifdef _WIN32

std::string hresultMessage(const char* operation, HRESULT value) {
  std::ostringstream message;
  message << operation << " failed (HRESULT 0x" << std::hex << std::uppercase
          << static_cast<std::uint32_t>(value) << ')';
  return message.str();
}

bool replaceFile(const std::filesystem::path& temporary,
                 const std::filesystem::path& destination,
                 std::string& error) {
  if (MoveFileExW(temporary.c_str(), destination.c_str(),
                  MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)) {
    return true;
  }
  error = "Could not atomically publish the screenshot (Win32 " +
          std::to_string(GetLastError()) + ')';
  return false;
}

bool encodeWicPng(ScreenshotPixels pixels,
                  const std::filesystem::path& destination,
                  std::string& error) {
  using Microsoft::WRL::ComPtr;

  const HRESULT apartment = CoInitializeEx(nullptr, COINIT_MULTITHREADED);
  const bool uninitialize = SUCCEEDED(apartment);
  if (FAILED(apartment) && apartment != RPC_E_CHANGED_MODE) {
    error = hresultMessage("COM initialization", apartment);
    return false;
  }
  struct ApartmentGuard {
    bool active{};
    ~ApartmentGuard() { if (active) CoUninitialize(); }
  } apartmentGuard{uninitialize};

  if (pixels.order == ScreenshotPixelOrder::Rgba8) {
    for (std::uint32_t y = 0; y < pixels.height; ++y) {
      auto* row = pixels.bytes.data() + static_cast<std::size_t>(y) * pixels.rowStride;
      for (std::uint32_t x = 0; x < pixels.width; ++x) {
        std::swap(row[x * 4u], row[x * 4u + 2u]);
      }
    }
  }

  std::error_code filesystemError;
  const auto parent = destination.parent_path();
  if (!parent.empty()) {
    std::filesystem::create_directories(parent, filesystemError);
    if (filesystemError) {
      error = "Could not create the screenshot directory: " + filesystemError.message();
      return false;
    }
  }

  auto temporary = destination;
  temporary += ".tmp";
  std::filesystem::remove(temporary, filesystemError);
  filesystemError.clear();

  ComPtr<IWICImagingFactory> factory;
  HRESULT hr = CoCreateInstance(CLSID_WICImagingFactory, nullptr,
                                CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&factory));
  if (FAILED(hr)) {
    error = hresultMessage("WIC factory creation", hr);
    return false;
  }

  ComPtr<IWICStream> stream;
  hr = factory->CreateStream(&stream);
  if (SUCCEEDED(hr)) hr = stream->InitializeFromFilename(temporary.c_str(), GENERIC_WRITE);
  if (FAILED(hr)) {
    error = hresultMessage("Screenshot output stream creation", hr);
    return false;
  }

  ComPtr<IWICBitmapEncoder> encoder;
  hr = factory->CreateEncoder(GUID_ContainerFormatPng, nullptr, &encoder);
  if (SUCCEEDED(hr)) hr = encoder->Initialize(stream.Get(), WICBitmapEncoderNoCache);
  if (FAILED(hr)) {
    error = hresultMessage("PNG encoder initialization", hr);
    std::filesystem::remove(temporary, filesystemError);
    return false;
  }

  ComPtr<IWICBitmapFrameEncode> frame;
  ComPtr<IPropertyBag2> properties;
  hr = encoder->CreateNewFrame(&frame, &properties);
  if (SUCCEEDED(hr)) hr = frame->Initialize(properties.Get());
  if (SUCCEEDED(hr)) hr = frame->SetSize(pixels.width, pixels.height);
  WICPixelFormatGUID pixelFormat = GUID_WICPixelFormat32bppBGRA;
  if (SUCCEEDED(hr)) hr = frame->SetPixelFormat(&pixelFormat);
  if (SUCCEEDED(hr) && !IsEqualGUID(pixelFormat, GUID_WICPixelFormat32bppBGRA)) {
    hr = WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT;
  }
  const auto bufferBytes = static_cast<std::uint64_t>(pixels.rowStride) * pixels.height;
  if (SUCCEEDED(hr) && bufferBytes <= std::numeric_limits<UINT>::max()) {
    hr = frame->WritePixels(pixels.height, pixels.rowStride,
                            static_cast<UINT>(bufferBytes), pixels.bytes.data());
  } else if (SUCCEEDED(hr)) {
    hr = HRESULT_FROM_WIN32(ERROR_ARITHMETIC_OVERFLOW);
  }
  if (SUCCEEDED(hr)) hr = frame->Commit();
  if (SUCCEEDED(hr)) hr = encoder->Commit();
  if (FAILED(hr)) {
    error = hresultMessage("PNG encoding", hr);
    frame.Reset();
    encoder.Reset();
    stream.Reset();
    std::filesystem::remove(temporary, filesystemError);
    return false;
  }

  frame.Reset();
  encoder.Reset();
  stream.Reset();
  if (!replaceFile(temporary, destination, error)) {
    std::filesystem::remove(temporary, filesystemError);
    return false;
  }
  return true;
}

#else

bool encodeWicPng(ScreenshotPixels,
                  const std::filesystem::path&,
                  std::string& error) {
  error = "PNG screenshots require the Windows Imaging Component";
  return false;
}

#endif

} // namespace

struct ScreenshotService::Impl {
  mutable std::mutex mutex;
  std::jthread worker;
  ScreenshotResult state{};
  bool encoding{};
};

ScreenshotService::ScreenshotService() : impl_(std::make_unique<Impl>()) {}

ScreenshotService::~ScreenshotService() {
  wait();
}

bool ScreenshotService::submit(ScreenshotPixels pixels,
                               const ScreenshotRequest& request,
                               bool usedNativeFallback,
                               std::string& error) {
  if (!validPixels(pixels, error)) return false;
  if (request.outputPath.empty()) {
    error = "Screenshot output path is empty";
    return false;
  }

  {
    std::scoped_lock lock(impl_->mutex);
    if (impl_->encoding) {
      error = "A screenshot is already being encoded";
      return false;
    }
  }
  if (impl_->worker.joinable()) impl_->worker.join();

  ScreenshotResult initial;
  initial.status = ScreenshotStatus::Encoding;
  initial.outputPath = pngPath(request.outputPath);
  initial.width = pixels.width;
  initial.height = pixels.height;
  initial.requestedTwoTimes = request.requestTwoTimes;
  initial.supersampled = false;
  initial.usedNativeFallback = usedNativeFallback;
  {
    std::scoped_lock lock(impl_->mutex);
    impl_->state = initial;
    impl_->encoding = true;
  }

  impl_->worker = std::jthread(
    [this, pixels = std::move(pixels), initial = std::move(initial)]() mutable {
      ScreenshotResult completed = initial;
      try {
        if (encodeWicPng(std::move(pixels), completed.outputPath, completed.error)) {
          completed.status = ScreenshotStatus::Saved;
        } else {
          completed.status = ScreenshotStatus::Failed;
        }
      } catch (const std::exception& exception) {
        completed.status = ScreenshotStatus::Failed;
        completed.error = std::string("Screenshot encoding failed: ") + exception.what();
      } catch (...) {
        completed.status = ScreenshotStatus::Failed;
        completed.error = "Screenshot encoding failed with an unknown error";
      }
      std::scoped_lock lock(impl_->mutex);
      impl_->state = std::move(completed);
      impl_->encoding = false;
    });
  return true;
}

ScreenshotResult ScreenshotService::result() const {
  std::scoped_lock lock(impl_->mutex);
  return impl_->state;
}

bool ScreenshotService::busy() const {
  std::scoped_lock lock(impl_->mutex);
  return impl_->encoding;
}

void ScreenshotService::reset() {
  {
    std::scoped_lock lock(impl_->mutex);
    if (impl_->encoding) return;
  }
  if (impl_->worker.joinable()) impl_->worker.join();
  std::scoped_lock lock(impl_->mutex);
  impl_->state = {};
}

void ScreenshotService::wait() {
  if (impl_ && impl_->worker.joinable()) impl_->worker.join();
}

} // namespace koa
