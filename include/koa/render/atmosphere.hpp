#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <vector>

namespace koa {

// Host-side mirror of the std140 atmosphere block shared by the sky, voxel,
// sun-shaft, and final-composite shaders. Five vec4 values intentionally keep
// this block at 80 bytes without consuming any more push-constant space.
struct alignas(16) AtmosphereState {
  // x: cloud coverage, y: precipitation, z: surface wetness,
  // w: rainbow strength.
  std::array<float,4> weather{0.18f,0.0f,0.0f,0.0f};
  // x: cloud coverage, y: westward drift speed (metres/second),
  // z: cloud cell size, w: cloud-shadow strength.
  std::array<float,4> cloud{0.52f,0.60f,16.0f,0.22f};
  // x: shaft intensity, y: radial tap count (4/8/12),
  // z: glare reduction, w: shaft pass enabled.
  std::array<float,4> shafts{0.62f,8.0f,0.0f,1.0f};
  // x: rain density, y: streak length, z: ripple strength,
  // w: rain quality scale.
  std::array<float,4> rain{0.0f,0.72f,0.0f,1.0f};
  // x: exposure compensation in EV, y: reduced-glare mode,
  // z: photo-preview blend, w: reserved.
  std::array<float,4> post{0.0f,0.0f,0.0f,0.0f};
};

static_assert(sizeof(AtmosphereState)==80);
static_assert(alignof(AtmosphereState)==16);
static_assert(offsetof(AtmosphereState,weather)==0);
static_assert(offsetof(AtmosphereState,cloud)==16);
static_assert(offsetof(AtmosphereState,shafts)==32);
static_assert(offsetof(AtmosphereState,rain)==48);
static_assert(offsetof(AtmosphereState,post)==64);

enum class WeatherPhase : std::uint32_t {
  Clear=0,
  Cloudy=1,
  GentleRain=2,
  Clearing=3
};

struct WeatherControllerState {
  WeatherPhase phase{WeatherPhase::Clear};
  double phaseSeconds{};
  double phaseDurationSeconds{};
  std::uint64_t cycle{};
  float wetness{};
  bool rainbowEligible{};
};

struct WeatherSample {
  WeatherPhase phase{WeatherPhase::Clear};
  float cloudCoverage{0.18f};
  float precipitation{};
  float wetness{};
  float rainbowStrength{};
};

// Deterministic, persistence-friendly clear -> cloudy -> gentle-rain ->
// clearing controller. Astronomical time is deliberately not an input, so
// direct time controls cannot make the weather jump.
class WeatherController {
public:
  explicit WeatherController(std::uint64_t seed=0x4b6f61566f78656cULL);
  WeatherController(std::uint64_t seed, const WeatherControllerState& restored);

  void update(double deltaSeconds, bool paused=false);
  void restore(const WeatherControllerState& restored);
  [[nodiscard]] WeatherControllerState state() const noexcept;
  [[nodiscard]] WeatherSample sample() const noexcept;
  [[nodiscard]] std::uint64_t seed() const noexcept { return seed_; }

private:
  [[nodiscard]] double durationFor(WeatherPhase phase, std::uint64_t cycle) const noexcept;
  [[nodiscard]] bool rainbowFor(std::uint64_t cycle) const noexcept;
  void advancePhase() noexcept;

  std::uint64_t seed_{};
  WeatherControllerState state_{};
};

// Converts the deterministic weather envelope into the renderer's fixed-size
// std140 block. The caller can override quality and photo/accessibility values
// afterward without changing WeatherController persistence.
[[nodiscard]] AtmosphereState atmosphereStateFor(
  const WeatherSample& weather,
  int atmosphereQuality=1,
  bool reduceGlare=false) noexcept;

// Dedicated cloud vertex type. Its layout intentionally matches VoxelVertex so
// the existing vertex input can be reused while cloud buffers remain entirely
// independent from terrain buffers and terrain streaming revisions.
struct CloudVertex {
  float x{},y{},z{};
  float nx{},ny{},nz{};
  float u{},v{};
  std::uint16_t material{65535u};
};

static_assert(sizeof(CloudVertex)==36);
static_assert(offsetof(CloudVertex,x)==0);
static_assert(offsetof(CloudVertex,nx)==12);
static_assert(offsetof(CloudVertex,u)==24);
static_assert(offsetof(CloudVertex,material)==32);

struct CloudMesh {
  std::vector<CloudVertex> vertices;
  std::vector<std::uint32_t> indices;
  float effectiveCellSize{8.0f};
  double completedDriftMetres{};
  bool usedCoarseFallback{};
  std::uint64_t generationToken{};

  [[nodiscard]] std::size_t byteSize() const noexcept {
    return vertices.size()*sizeof(CloudVertex)+indices.size()*sizeof(std::uint32_t);
  }
};

struct CloudMeshConfig {
  std::uint64_t seed{0x436c6f75644b6f61ULL};
  double centerX{};
  double centerZ{};
  float radiusMetres{320.0f};
  float cellSize{8.0f};
  float minimumY{194.0f};
  float maximumY{220.0f};
  float coverage{0.52f};
  double animationTimeSeconds{};
  float driftSpeed{0.60f};
  std::size_t maxVertices{120000};
  std::size_t maxBytes{5u*1024u*1024u};
  std::uint64_t generationToken{};
};

class CloudMeshGenerator {
public:
  [[nodiscard]] CloudMesh generate(const CloudMeshConfig& config) const;

  // Public for deterministic overlap/seam tests and for matching cheap cloud
  // shadows without depending on a generated mesh window.
  [[nodiscard]] static float sampleDensity(
    double logicalWorldX,
    double logicalWorldZ,
    std::uint64_t seed) noexcept;
};

} // namespace koa
