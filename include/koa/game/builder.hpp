#pragma once

#include "koa/world/world.hpp"
#include <cstddef>
#include <deque>
#include <functional>
#include <optional>
#include <span>
#include <vector>

namespace koa {

enum class BuildTool : std::uint8_t { Single, Brush, Line, Plane, Box, Count };
enum class BuildPlaneAxis : std::uint8_t { X, Y, Z };

enum class BuildPlanStatus : std::uint8_t {
  Ready,
  Empty,
  InvalidSize,
  InvalidBlock,
  InvalidCoordinate,
  TooManyBlocks,
  TooManySections
};

struct BuildPlanResult {
  BuildPlanStatus status{BuildPlanStatus::Empty};
  std::vector<BlockEdit> edits;
  bool ready() const noexcept { return status == BuildPlanStatus::Ready; }
};

class BuildPlanner {
public:
  using PlacementFilter = std::function<bool(const IVec3&)>;

  // Shapes return nullopt when a requested dimension is outside the creative
  // limits or when the preview itself would exceed one atomic command.
  static std::optional<std::vector<IVec3>> brush(IVec3 center, int radius);
  static std::optional<std::vector<IVec3>> line(IVec3 from, IVec3 to);
  static std::optional<std::vector<IVec3>> plane(
      IVec3 minimumCorner, BuildPlaneAxis normal, int width, int height);
  static std::optional<std::vector<IVec3>> box(
      IVec3 cornerA, IVec3 cornerB, bool hollow = false);

  // Captures expected values for an atomic World::applyBlockBatch call. The
  // optional filter is evaluated before loading a section and is intended for
  // player-AABB exclusion or protected landmark cells.
  static BuildPlanResult prepareEdits(
      World& world, std::span<const IVec3> positions, BlockId replacement,
      const PlacementFilter& filter = {});
};

enum class HistoryActionStatus : std::uint8_t {
  Applied,
  NothingToDo,
  Rejected
};

struct HistoryActionResult {
  HistoryActionStatus status{HistoryActionStatus::NothingToDo};
  BlockBatchResult batch;
};

class BuilderHistory {
public:
  static constexpr std::size_t MaxCommands = 64;
  static constexpr std::size_t MaxBytes = 16U * 1024U * 1024U;

  HistoryActionResult execute(World& world, BuildTool tool,
                              std::span<const BlockEdit> edits);
  HistoryActionResult undo(World& world);
  HistoryActionResult redo(World& world);
  void clear() noexcept;

  bool canUndo() const noexcept { return !undo_.empty(); }
  bool canRedo() const noexcept { return !redo_.empty(); }
  std::size_t undoCount() const noexcept { return undo_.size(); }
  std::size_t redoCount() const noexcept { return redo_.size(); }
  std::size_t memoryBytes() const noexcept { return memoryBytes_; }

private:
  struct Command {
    BuildTool tool{BuildTool::Single};
    std::vector<BlockEdit> edits;
    std::size_t bytes{};
  };

  void clearRedo() noexcept;
  void trimToBudget() noexcept;
  std::deque<Command> undo_;
  std::deque<Command> redo_;
  std::size_t memoryBytes_{};
};

} // namespace koa
