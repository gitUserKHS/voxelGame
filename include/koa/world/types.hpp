#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <functional>

namespace koa {

using BlockId = std::uint16_t;
constexpr int kSectionSize = 32;
constexpr int kSectionVolume = kSectionSize * kSectionSize * kSectionSize;
constexpr int kWorldMinY = -64;
constexpr int kWorldMaxY = 319;
constexpr int kSeaLevel = 62;

struct IVec3 {
  int x{};
  int y{};
  int z{};
  constexpr bool operator==(const IVec3&) const = default;
};

struct IVec3Hash {
  std::size_t operator()(const IVec3& p) const noexcept {
    auto mix = [](std::uint64_t v) {
      v ^= v >> 30; v *= 0xbf58476d1ce4e5b9ULL;
      v ^= v >> 27; v *= 0x94d049bb133111ebULL;
      return v ^ (v >> 31);
    };
    return static_cast<std::size_t>(mix(static_cast<std::uint32_t>(p.x)) ^
      (mix(static_cast<std::uint32_t>(p.y)) << 1) ^
      (mix(static_cast<std::uint32_t>(p.z)) << 2));
  }
};

struct DVec3 {
  double x{};
  double y{};
  double z{};
};

struct SectionCoord {
  int x{};
  int y{};
  int z{};
  constexpr bool operator==(const SectionCoord&) const = default;
};

struct SectionCoordHash {
  std::size_t operator()(const SectionCoord& p) const noexcept {
    auto mix = [](std::uint64_t v) {
      v ^= v >> 30; v *= 0xbf58476d1ce4e5b9ULL;
      v ^= v >> 27; v *= 0x94d049bb133111ebULL;
      return v ^ (v >> 31);
    };
    return static_cast<std::size_t>(mix(static_cast<std::uint32_t>(p.x)) ^
      (mix(static_cast<std::uint32_t>(p.y)) << 1) ^
      (mix(static_cast<std::uint32_t>(p.z)) << 2));
  }
};

constexpr int floorDiv(int value, int divisor) {
  const int q = value / divisor;
  const int r = value % divisor;
  return q - ((r != 0 && ((r < 0) != (divisor < 0))) ? 1 : 0);
}

constexpr int positiveMod(int value, int divisor) {
  const int r = value % divisor;
  return r < 0 ? r + divisor : r;
}

constexpr std::size_t blockIndex(int x, int y, int z) {
  return static_cast<std::size_t>(x + kSectionSize * (z + kSectionSize * y));
}

enum class SectionState : std::uint8_t { Missing, Queued, Generating, CpuReady, GpuReady, Dirty };

struct Section {
  SectionCoord coord{};
  std::array<BlockId, kSectionVolume> blocks{};
  SectionState state{SectionState::Missing};
  std::uint64_t revision{};

  BlockId get(int x, int y, int z) const { return blocks[blockIndex(x, y, z)]; }
  void set(int x, int y, int z, BlockId id) { blocks[blockIndex(x, y, z)] = id; }
};

} // namespace koa
