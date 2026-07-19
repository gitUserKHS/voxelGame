#pragma once

#include "koa/world/types.hpp"
#include <filesystem>
#include <future>
#include <memory>
#include <optional>

namespace koa {

class IChunkStorage {
public:
  virtual ~IChunkStorage() = default;
  virtual std::optional<std::shared_ptr<Section>> loadNow(SectionCoord coord) = 0;
  virtual std::future<std::optional<std::shared_ptr<Section>>> load(SectionCoord coord) = 0;
  virtual std::future<bool> save(std::shared_ptr<const Section> section) = 0;
  virtual void flush() = 0;
};

class RegionStorage final : public IChunkStorage {
public:
  RegionStorage(std::filesystem::path root, std::uint64_t seed);
  std::optional<std::shared_ptr<Section>> loadNow(SectionCoord coord) override;
  std::future<std::optional<std::shared_ptr<Section>>> load(SectionCoord coord) override;
  std::future<bool> save(std::shared_ptr<const Section> section) override;
  void flush() override {}
private:
  std::filesystem::path pathFor(SectionCoord coord) const;
  std::filesystem::path root_;
  std::uint64_t seed_;
};

} // namespace koa
