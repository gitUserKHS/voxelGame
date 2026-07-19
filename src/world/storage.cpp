#include "koa/world/storage.hpp"
#include "koa/world/block.hpp"
#include <fstream>
#include <algorithm>
#include <vector>

#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif

namespace koa {
namespace {
constexpr std::uint32_t kMagic = 0x4B4F4156; // KOAV
struct Header { std::uint32_t magic{kMagic}; std::uint16_t version{1}; std::uint16_t reserved{}; std::uint64_t seed{}; SectionCoord coord{}; std::uint32_t runs{}; };
struct Run { BlockId block{}; std::uint16_t count{}; };

bool replaceAtomically(const std::filesystem::path& temporary, const std::filesystem::path& destination) {
#ifdef _WIN32
  return MoveFileExW(temporary.c_str(), destination.c_str(),
                     MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) != FALSE;
#else
  std::error_code error;
  std::filesystem::rename(temporary, destination, error);
  return !error;
#endif
}
}

RegionStorage::RegionStorage(std::filesystem::path root, std::uint64_t seed) : root_(std::move(root)), seed_(seed) {
  std::filesystem::create_directories(root_);
}

std::filesystem::path RegionStorage::pathFor(SectionCoord c) const {
  return root_ / ("s." + std::to_string(c.x) + "." + std::to_string(c.y) + "." + std::to_string(c.z) + ".region");
}

std::future<bool> RegionStorage::save(std::shared_ptr<const Section> section) {
  auto snapshot = std::make_shared<Section>(*section);
  return std::async(std::launch::async, [this, snapshot] {
    std::vector<Run> runs;
    for (BlockId id : snapshot->blocks) {
      if (!runs.empty() && runs.back().block == id && runs.back().count < UINT16_MAX) ++runs.back().count;
      else runs.push_back({id, 1});
    }
    Header header; header.seed=seed_; header.coord=snapshot->coord; header.runs=static_cast<std::uint32_t>(runs.size());
    const auto finalPath=pathFor(snapshot->coord);
    const std::filesystem::path tempPath=finalPath.string()+".tmp";
    { std::ofstream out(tempPath, std::ios::binary | std::ios::trunc);
      if (!out) return false;
      out.write(reinterpret_cast<const char*>(&header), sizeof(header));
      out.write(reinterpret_cast<const char*>(runs.data()), static_cast<std::streamsize>(runs.size()*sizeof(Run)));
      out.flush(); if (!out) return false;
    }
    if (replaceAtomically(tempPath, finalPath)) return true;
    std::error_code ec;
    std::filesystem::remove(tempPath, ec);
    return false;
  });
}

std::optional<std::shared_ptr<Section>> RegionStorage::loadNow(SectionCoord coord) {
  std::ifstream in(pathFor(coord), std::ios::binary); if (!in) return std::nullopt;
  Header h; in.read(reinterpret_cast<char*>(&h), sizeof(h));
  if (!in || h.magic!=kMagic || h.version!=1 || h.seed!=seed_ || !(h.coord==coord) || h.runs>kSectionVolume) return std::nullopt;
  auto section=std::make_shared<Section>(); section->coord=coord;
  std::size_t cursor=0;
  for (std::uint32_t i=0;i<h.runs;++i) { Run run; in.read(reinterpret_cast<char*>(&run),sizeof(run));
    if (!in || run.count==0 || cursor+run.count>section->blocks.size() || run.block>=BlockCount) return std::nullopt;
    std::fill_n(section->blocks.begin()+static_cast<std::ptrdiff_t>(cursor),run.count,run.block); cursor+=run.count;
  }
  if (cursor!=section->blocks.size()) return std::nullopt;
  section->state=SectionState::CpuReady; section->revision=1; return section;
}

std::future<std::optional<std::shared_ptr<Section>>> RegionStorage::load(SectionCoord coord) {
  return std::async(std::launch::async, [this, coord] { return loadNow(coord); });
}

} // namespace koa
