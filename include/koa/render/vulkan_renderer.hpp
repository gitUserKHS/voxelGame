#pragma once

#include <cstdint>
#include <cstddef>
#include <memory>
#include <string>
#include <array>
#include <span>
#include <vector>
#include "koa/render/atmosphere.hpp"
#include "koa/render/screenshot_service.hpp"
#include "koa/world/greedy_mesher.hpp"

struct GLFWwindow;

namespace koa {

enum class GraphicsPreset {
  Balanced60,
  Performance75,
  Cinematic45
};

struct RenderSettings {
  GraphicsPreset preset{GraphicsPreset::Balanced60};
  bool rayTracing{true};
  int viewDistance{16};
  float internalScale{0.75f};
  int shadowQuality{2};
  int reflectionQuality{2};
  int volumetricQuality{2};
  bool proceduralPbr{true};
  bool realtimeShadows{true};
  float targetFrameMs{16.7f};
  float atmosphereStrength{1.0f};
  float waterQuality{1.0f};
  std::uint64_t meshBudgetBytes{2500ULL*1024*1024};
  std::uint64_t textureBudgetBytes{1000ULL*1024*1024};
  std::uint64_t accelerationStructureBudgetBytes{1500ULL*1024*1024};
};

struct TextureArray {
  std::uint32_t width{};
  std::uint32_t height{};
  std::uint32_t layers{};
  std::vector<std::uint8_t> rgba;
};

// Host-updated uniform used by the final composite for the creative HUD and
// menus. Keeping UI data out of the already-large push constant block avoids
// device-limit surprises while requiring no UI draw pass. Every member is one
// std140 vec4 (or an array of vec4s); keep this declaration synchronized with
// OverlayUniform in shaders/final.frag.
struct alignas(16) OverlayState {
  // x: screen mode, y: selected menu row, z: selected hotbar slot,
  // w: fullscreen enabled.
  std::array<float,4> header{};
  // x: quality preset, y: view radius index, z: FOV index,
  // w: shadow quality index.
  std::array<float,4> graphics{};
  // x: atmosphere quality, y: water quality, z: procedural PBR,
  // w: adaptive quality.
  std::array<float,4> effects{};
  // x: sensitivity index, y: clock paused, z: save progress while Saving or
  // the walking/flying mode marker otherwise, w: menu/status pulse timer.
  std::array<float,4> gameplay{};
  // Nine block texture layers, stored as floats because GLSL std140 keeps
  // vec4 arrays compact and portable.
  std::array<float,4> hotbar0{};
  std::array<float,4> hotbar1{};
  std::array<float,4> hotbar2{};
  // Contextual overlay state. In the creative inventory: x category
  // (all/nature/building/decorative), y selected item on the current page,
  // z visible item count, w zero-based page. In Settings/Controls: x page
  // marker, y binding slot, z capture marker, w status code. During gameplay,
  // z is the fast-movement HUD marker.
  std::array<float,4> inventoryMeta{};
  // page: x page count, y search length, z selected item is unlocked,
  // w zero-based target hotbar slot.
  std::array<float,4> inventoryPage{};
  // Up to 36 visible BlockIds in row-major 9x4 order. A non-negative value is
  // an unlocked texture layer, -(BlockId+1) is locked, and -100 is empty.
  std::array<std::array<float,4>,9> inventoryItems{};
  // ASCII character codes (zero padded), four characters per vec4. Search and
  // selected-name strings are intentionally capped at 16 characters so the UI
  // ABI remains compact and deterministic.
  std::array<std::array<float,4>,4> inventorySearch{};
  std::array<std::array<float,4>,4> inventoryName{};
};

static_assert(sizeof(OverlayState)==416);
static_assert(offsetof(OverlayState,header)==0);
static_assert(offsetof(OverlayState,graphics)==16);
static_assert(offsetof(OverlayState,effects)==32);
static_assert(offsetof(OverlayState,gameplay)==48);
static_assert(offsetof(OverlayState,hotbar0)==64);
static_assert(offsetof(OverlayState,hotbar1)==80);
static_assert(offsetof(OverlayState,hotbar2)==96);
static_assert(offsetof(OverlayState,inventoryMeta)==112);
static_assert(offsetof(OverlayState,inventoryPage)==128);
static_assert(offsetof(OverlayState,inventoryItems)==144);
static_assert(offsetof(OverlayState,inventorySearch)==288);
static_assert(offsetof(OverlayState,inventoryName)==352);

class VulkanRenderer {
public:
  VulkanRenderer();
  ~VulkanRenderer();
  VulkanRenderer(const VulkanRenderer&)=delete;
  VulkanRenderer& operator=(const VulkanRenderer&)=delete;
  bool initialize(GLFWwindow* window, const RenderSettings& settings, std::string& error);
  bool drawFrame(float daylight);
  bool uploadTextureArray(const TextureArray& textures, std::string& error);
  bool uploadMesh(std::span<const VoxelVertex> vertices, std::span<const std::uint32_t> indices, std::string& error);
  bool uploadShadowIndices(std::span<const std::uint32_t> indices, std::string& error);
  // Cloud data owns separate GPU buffers and never changes terrain mesh
  // capacities, section revisions, or the streaming upload schedule.
  bool uploadCloudMesh(std::span<const CloudVertex> vertices, std::span<const std::uint32_t> indices, std::string& error);
  bool uploadCloudMesh(const CloudMesh& mesh, std::string& error) {
    return uploadCloudMesh(mesh.vertices,mesh.indices,error);
  }
  bool updateMeshRanges(
    std::size_t vertexOffset,
    std::span<const VoxelVertex> vertices,
    std::size_t indexOffset,
    std::span<const std::uint32_t> indices,
    std::size_t shadowIndexOffset,
    std::span<const std::uint32_t> shadowIndices,
    std::string& error);
  void setViewProjection(const std::array<float,16>& matrix, const std::array<float,16>& lightMatrix, const std::array<float,3>& cameraPosition);
  void setCameraBasis(const std::array<float,3>& rightScaled, const std::array<float,3>& upScaled, const std::array<float,3>& forward);
  void setSunDirection(const std::array<float,3>& direction, float skyTimeSeconds);
  void setRuntimeQuality(float shadowStrength, float atmosphereStrength, float waterQuality, bool proceduralPbr = true);
  void setOverlayState(const OverlayState& state);
  void setAtmosphereState(const AtmosphereState& state);
  // Queues a capture of the next fully composited frame. GPU readback happens
  // in drawFrame and PNG compression is asynchronous, so failure only changes
  // screenshotResult() and never terminates gameplay.
  bool requestScreenshot(const ScreenshotRequest& request, std::string& error);
  ScreenshotResult screenshotResult() const;
  bool surfaceNeedsRefresh() const;
  void waitIdle();
  const std::string& deviceName() const;
  bool rayTracingAvailable() const;
private:
  struct Impl;
  std::unique_ptr<Impl> impl_;
};

} // namespace koa
