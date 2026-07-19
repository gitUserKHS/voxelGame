#include "koa/game/builder.hpp"
#include <algorithm>
#include <cmath>
#include <limits>
#include <unordered_set>

namespace koa {
namespace {

std::size_t commandBytes(std::size_t edits) {
  return sizeof(BuildTool) + sizeof(std::size_t) + edits * sizeof(BlockEdit);
}

std::vector<BlockEdit> reversedEdits(const std::vector<BlockEdit>& edits) {
  std::vector<BlockEdit> reversed;
  reversed.reserve(edits.size());
  for (const auto& edit : edits) {
    reversed.push_back({edit.position, edit.replacement, edit.expected});
  }
  return reversed;
}

bool withinWorld(const IVec3& p) {
  return p.y >= kWorldMinY && p.y <= kWorldMaxY;
}

} // namespace

std::optional<std::vector<IVec3>> BuildPlanner::brush(IVec3 center, int radius) {
  if (radius < 1 || radius > 3) return std::nullopt;
  std::vector<IVec3> result;
  const int radiusSquared = radius * radius;
  for (int y = -radius; y <= radius; ++y) {
    for (int z = -radius; z <= radius; ++z) {
      for (int x = -radius; x <= radius; ++x) {
        if (x * x + y * y + z * z > radiusSquared) continue;
        result.push_back({center.x + x, center.y + y, center.z + z});
      }
    }
  }
  return result;
}

std::optional<std::vector<IVec3>> BuildPlanner::line(IVec3 from, IVec3 to) {
  const int dx = std::abs(to.x - from.x);
  const int dy = std::abs(to.y - from.y);
  const int dz = std::abs(to.z - from.z);
  const int steps = std::max({dx, dy, dz});
  if (steps + 1 > 64) return std::nullopt;
  std::vector<IVec3> result;
  result.reserve(static_cast<std::size_t>(steps + 1));
  std::unordered_set<IVec3, IVec3Hash> seen;
  for (int i = 0; i <= steps; ++i) {
    const double t = steps == 0 ? 0.0 : static_cast<double>(i) / steps;
    const IVec3 p{
      static_cast<int>(std::llround(from.x + (to.x - from.x) * t)),
      static_cast<int>(std::llround(from.y + (to.y - from.y) * t)),
      static_cast<int>(std::llround(from.z + (to.z - from.z) * t))};
    if (seen.insert(p).second) result.push_back(p);
  }
  return result;
}

std::optional<std::vector<IVec3>> BuildPlanner::plane(
    IVec3 origin, BuildPlaneAxis normal, int width, int height) {
  if (width < 1 || height < 1 || width > 32 || height > 32) return std::nullopt;
  std::vector<IVec3> result;
  result.reserve(static_cast<std::size_t>(width * height));
  for (int v = 0; v < height; ++v) {
    for (int u = 0; u < width; ++u) {
      switch (normal) {
        case BuildPlaneAxis::X: result.push_back({origin.x, origin.y + v, origin.z + u}); break;
        case BuildPlaneAxis::Y: result.push_back({origin.x + u, origin.y, origin.z + v}); break;
        case BuildPlaneAxis::Z: result.push_back({origin.x + u, origin.y + v, origin.z}); break;
      }
    }
  }
  return result;
}

std::optional<std::vector<IVec3>> BuildPlanner::box(
    IVec3 a, IVec3 b, bool hollow) {
  const IVec3 minimum{std::min(a.x, b.x), std::min(a.y, b.y), std::min(a.z, b.z)};
  const IVec3 maximum{std::max(a.x, b.x), std::max(a.y, b.y), std::max(a.z, b.z)};
  const int sx = maximum.x - minimum.x + 1;
  const int sy = maximum.y - minimum.y + 1;
  const int sz = maximum.z - minimum.z + 1;
  if (sx > 32 || sy > 32 || sz > 32) return std::nullopt;

  std::vector<IVec3> result;
  result.reserve(std::min<std::size_t>(World::MaxBatchChanges,
      static_cast<std::size_t>(sx) * sy * sz));
  for (int y = minimum.y; y <= maximum.y; ++y) {
    for (int z = minimum.z; z <= maximum.z; ++z) {
      for (int x = minimum.x; x <= maximum.x; ++x) {
        const bool boundary = x == minimum.x || x == maximum.x ||
                              y == minimum.y || y == maximum.y ||
                              z == minimum.z || z == maximum.z;
        if (hollow && !boundary) continue;
        result.push_back({x, y, z});
        if (result.size() > World::MaxBatchChanges) return std::nullopt;
      }
    }
  }
  return result;
}

BuildPlanResult BuildPlanner::prepareEdits(
    World& world, std::span<const IVec3> positions, BlockId replacement,
    const PlacementFilter& filter) {
  BuildPlanResult result;
  if (replacement >= BlockCount) {
    result.status = BuildPlanStatus::InvalidBlock;
    return result;
  }
  if (positions.empty()) return result;

  std::unordered_set<IVec3, IVec3Hash> unique;
  std::unordered_set<SectionCoord, SectionCoordHash> sections;
  unique.reserve(std::min<std::size_t>(positions.size(), World::MaxBatchChanges));
  result.edits.reserve(std::min<std::size_t>(positions.size(), World::MaxBatchChanges));
  for (const auto& position : positions) {
    if (!withinWorld(position)) {
      result.edits.clear();
      result.status = BuildPlanStatus::InvalidCoordinate;
      return result;
    }
    if (!unique.insert(position).second || (filter && !filter(position))) continue;
    const SectionCoord coord{floorDiv(position.x, kSectionSize),
                             floorDiv(position.y, kSectionSize),
                             floorDiv(position.z, kSectionSize)};
    sections.insert(coord);
    if (sections.size() > World::MaxBatchSections) {
      result.edits.clear();
      result.status = BuildPlanStatus::TooManySections;
      return result;
    }
    const BlockId before = world.getBlock(position.x, position.y, position.z);
    if (before == replacement) continue;
    result.edits.push_back({position, before, replacement});
    if (result.edits.size() > World::MaxBatchChanges) {
      result.edits.clear();
      result.status = BuildPlanStatus::TooManyBlocks;
      return result;
    }
  }
  result.status = result.edits.empty() ? BuildPlanStatus::Empty : BuildPlanStatus::Ready;
  return result;
}

HistoryActionResult BuilderHistory::execute(
    World& world, BuildTool tool, std::span<const BlockEdit> edits) {
  HistoryActionResult result;
  result.batch = world.applyBlockBatch(edits);
  if (!result.batch.succeeded()) {
    result.status = HistoryActionStatus::Rejected;
    return result;
  }
  if (result.batch.status == BlockBatchStatus::NoChanges) return result;

  Command command;
  command.tool = tool;
  command.edits.assign(edits.begin(), edits.end());
  command.edits.erase(std::remove_if(command.edits.begin(), command.edits.end(),
      [](const BlockEdit& edit) { return edit.expected == edit.replacement; }), command.edits.end());
  command.bytes = commandBytes(command.edits.size());
  clearRedo();
  memoryBytes_ += command.bytes;
  undo_.push_back(std::move(command));
  trimToBudget();
  result.status = HistoryActionStatus::Applied;
  return result;
}

HistoryActionResult BuilderHistory::undo(World& world) {
  HistoryActionResult result;
  if (undo_.empty()) return result;
  const auto reversed = reversedEdits(undo_.back().edits);
  result.batch = world.applyBlockBatch(reversed);
  if (!result.batch.succeeded()) {
    result.status = HistoryActionStatus::Rejected;
    return result;
  }
  redo_.push_back(std::move(undo_.back()));
  undo_.pop_back();
  result.status = HistoryActionStatus::Applied;
  return result;
}

HistoryActionResult BuilderHistory::redo(World& world) {
  HistoryActionResult result;
  if (redo_.empty()) return result;
  result.batch = world.applyBlockBatch(redo_.back().edits);
  if (!result.batch.succeeded()) {
    result.status = HistoryActionStatus::Rejected;
    return result;
  }
  undo_.push_back(std::move(redo_.back()));
  redo_.pop_back();
  result.status = HistoryActionStatus::Applied;
  return result;
}

void BuilderHistory::clear() noexcept {
  undo_.clear();
  redo_.clear();
  memoryBytes_ = 0;
}

void BuilderHistory::clearRedo() noexcept {
  for (const auto& command : redo_) memoryBytes_ -= command.bytes;
  redo_.clear();
}

void BuilderHistory::trimToBudget() noexcept {
  auto commandCount = [&] { return undo_.size() + redo_.size(); };
  while ((commandCount() > MaxCommands || memoryBytes_ > MaxBytes) && !undo_.empty()) {
    memoryBytes_ -= undo_.front().bytes;
    undo_.pop_front();
  }
  while ((commandCount() > MaxCommands || memoryBytes_ > MaxBytes) && !redo_.empty()) {
    memoryBytes_ -= redo_.front().bytes;
    redo_.pop_front();
  }
}

} // namespace koa
