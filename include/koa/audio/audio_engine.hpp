#pragma once

#include <cstdint>
#include <memory>
#include <string>

namespace koa::audio {

struct VolumeSettings {
  float master{0.85f};
  float music{0.42f};
  float ambient{0.70f};
  float effects{0.82f};
  float ui{0.72f};
};

enum class BlockSound : std::uint8_t {
  Stone,
  Soil,
  Sand,
  Wood,
  Leaves,
  Glass,
  Water,
  Crystal
};

// Small, failure-tolerant XAudio2 wrapper. All samples are synthesized by the
// application at startup, so the game does not depend on external audio assets.
class AudioEngine {
public:
  AudioEngine();
  ~AudioEngine();
  AudioEngine(const AudioEngine&) = delete;
  AudioEngine& operator=(const AudioEngine&) = delete;

  bool initialize(std::string& error);
  bool available() const noexcept;
  void setVolumes(VolumeSettings settings) noexcept;
  const VolumeSettings& volumes() const noexcept;
  void setPaused(bool paused) noexcept;
  void setWeather(float precipitation, float wind) noexcept;
  void update(double deltaSeconds) noexcept;
  void playUi(bool confirm = true) noexcept;
  void playBlock(BlockSound material, bool placed) noexcept;

private:
  struct Impl;
  std::unique_ptr<Impl> impl_;
};

} // namespace koa::audio
