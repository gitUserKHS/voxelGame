#pragma once

#include "koa/world/block.hpp"
#include "koa/world/storage.hpp"
#include "koa/world/terrain_generator.hpp"
#include <memory>
#include <optional>
#include <shared_mutex>
#include <span>
#include <unordered_map>
#include <unordered_set>
#include <vector>

namespace koa {

struct RaycastHit {
  IVec3 block{};
  IVec3 previous{};
  BlockId id{};
  double distance{};
};

enum class RaycastMode {
  SolidOnly,
  AnyNonAir
};

struct BlockEdit {
  IVec3 position{};
  BlockId expected{Air};
  BlockId replacement{Air};
};

enum class BlockBatchStatus : std::uint8_t {
  Applied,
  NoChanges,
  TooManyChanges,
  TooManySections,
  InvalidCoordinate,
  InvalidBlock,
  DuplicatePosition,
  ExpectedMismatch
};

struct SectionRevisionChange {
  SectionCoord coord{};
  std::uint64_t before{};
  std::uint64_t after{};
};

struct BlockBatchResult {
  BlockBatchStatus status{BlockBatchStatus::NoChanges};
  std::size_t changedBlocks{};
  std::vector<SectionRevisionChange> revisions;

  bool succeeded() const noexcept {
    return status == BlockBatchStatus::Applied || status == BlockBatchStatus::NoChanges;
  }
};

class World {
public:
  static constexpr std::size_t MaxBatchChanges = 4096;
  static constexpr std::size_t MaxBatchSections = 64;

  explicit World(std::unique_ptr<IWorldGenerator> generator, std::shared_ptr<IChunkStorage> storage = {});
  BlockId getBlock(int x, int y, int z, bool generate = true);
  bool setBlock(int x, int y, int z, BlockId id);
  // Applies the entire expected-value batch or none of it. Duplicate cells are
  // rejected so history commands have one unambiguous before/after value.
  BlockBatchResult applyBlockBatch(std::span<const BlockEdit> edits);
  std::optional<RaycastHit> raycast(DVec3 origin, DVec3 direction, double maxDistance);
  std::optional<RaycastHit> raycast(DVec3 origin, DVec3 direction, double maxDistance, RaycastMode mode);
  std::shared_ptr<Section> ensureSection(SectionCoord coord);
  std::shared_ptr<Section> snapshotSection(SectionCoord coord);
  std::optional<std::uint64_t> revisionOf(SectionCoord coord) const;
  bool markSaved(SectionCoord coord, std::uint64_t revision);
  void insert(std::shared_ptr<Section> section);
  std::vector<std::shared_ptr<Section>> dirtySections() const;
  std::vector<std::shared_ptr<Section>> dirtySectionSnapshots(std::size_t maxCount, const std::unordered_set<SectionCoord, SectionCoordHash>& skip) const;
  // Removes only ready, unmodified sections owned solely by the world. Dirty,
  // retained, in-flight, and externally referenced sections remain resident.
  std::size_t unloadCleanSectionsExcept(const std::unordered_set<SectionCoord, SectionCoordHash>& retained, std::size_t maxCount);
  std::size_t loadedSectionCount() const;
  std::uint64_t seed() const { return generator_->seed(); }
private:
  std::unique_ptr<IWorldGenerator> generator_;
  std::shared_ptr<IChunkStorage> storage_;
  mutable std::shared_mutex mutex_;
  std::unordered_map<SectionCoord, std::shared_ptr<Section>, SectionCoordHash> sections_;
};

} // namespace koa
