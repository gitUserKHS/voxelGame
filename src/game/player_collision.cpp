#include "koa/game/player_collision.hpp"

#include "koa/world/block.hpp"
#include "koa/world/world.hpp"
#include <algorithm>
#include <array>
#include <cmath>
#include <stdexcept>

namespace koa {
namespace {

constexpr double kBoundaryEpsilon = 1.0e-9;

struct Aabb {
  DVec3 min{};
  DVec3 max{};
};

bool finite(DVec3 value) {
  return std::isfinite(value.x) && std::isfinite(value.y) && std::isfinite(value.z);
}

void validate(const PlayerCollisionConfig& config) {
  if (!std::isfinite(config.halfWidth) || config.halfWidth <= 0.0 ||
      !std::isfinite(config.height) || config.height <= 0.0 ||
      !std::isfinite(config.eyeHeight) || config.eyeHeight <= 0.0 || config.eyeHeight > config.height ||
      !std::isfinite(config.maxSubstepDistance) || config.maxSubstepDistance <= 0.0 ||
      !std::isfinite(config.skinWidth) || config.skinWidth < 0.0 ||
      config.skinWidth >= config.halfWidth || config.skinWidth * 2.0 >= config.height ||
      config.maxSubsteps == 0) {
    throw std::invalid_argument("invalid player collision configuration");
  }
}

Aabb playerAabb(DVec3 eyePosition, const PlayerCollisionConfig& config) {
  return {
      {eyePosition.x - config.halfWidth,
       eyePosition.y - config.eyeHeight,
       eyePosition.z - config.halfWidth},
      {eyePosition.x + config.halfWidth,
       eyePosition.y - config.eyeHeight + config.height,
       eyePosition.z + config.halfWidth}};
}

int lowerCell(double value) {
  return static_cast<int>(std::floor(value + kBoundaryEpsilon));
}

int upperCell(double value) {
  return static_cast<int>(std::floor(value - kBoundaryEpsilon));
}

bool cellBlocks(
    const CollisionCellQuery& query,
    int x,
    int y,
    int z,
    const PlayerCollisionConfig& config,
    PlayerCollisionResult& result) {
  const CollisionCell cell = query(x, y, z);
  if (cell == CollisionCell::Unloaded) {
    result.touchedUnloaded = true;
    return config.unloadedPolicy == UnloadedCollisionPolicy::Solid;
  }
  return cell == CollisionCell::Solid;
}

bool planeBlocks(
    const Aabb& box,
    int axis,
    int plane,
    const CollisionCellQuery& query,
    const PlayerCollisionConfig& config,
    PlayerCollisionResult& result) {
  if (axis == 0) {
    for (int y = lowerCell(box.min.y); y <= upperCell(box.max.y); ++y) {
      for (int z = lowerCell(box.min.z); z <= upperCell(box.max.z); ++z) {
        if (cellBlocks(query, plane, y, z, config, result)) return true;
      }
    }
    return false;
  }
  if (axis == 1) {
    for (int x = lowerCell(box.min.x); x <= upperCell(box.max.x); ++x) {
      for (int z = lowerCell(box.min.z); z <= upperCell(box.max.z); ++z) {
        if (cellBlocks(query, x, plane, z, config, result)) return true;
      }
    }
    return false;
  }
  for (int x = lowerCell(box.min.x); x <= upperCell(box.max.x); ++x) {
    for (int y = lowerCell(box.min.y); y <= upperCell(box.max.y); ++y) {
      if (cellBlocks(query, x, y, plane, config, result)) return true;
    }
  }
  return false;
}

double& axisValue(DVec3& value, int axis) {
  if (axis == 0) return value.x;
  if (axis == 1) return value.y;
  return value.z;
}

double axisValue(const DVec3& value, int axis) {
  if (axis == 0) return value.x;
  if (axis == 1) return value.y;
  return value.z;
}

bool sweepAxis(
    Aabb& box,
    int axis,
    double amount,
    const CollisionCellQuery& query,
    const PlayerCollisionConfig& config,
    PlayerCollisionResult& result) {
  if (std::abs(amount) <= kBoundaryEpsilon) return false;

  const double leading = amount > 0.0 ? axisValue(box.max, axis) : axisValue(box.min, axis);
  double allowed = amount;
  bool blocked = false;

  if (amount > 0.0) {
    const int first = upperCell(leading) + 1;
    const int last = upperCell(leading + amount);
    for (int cell = first; cell <= last; ++cell) {
      if (!planeBlocks(box, axis, cell, query, config, result)) continue;
      allowed = std::clamp(static_cast<double>(cell) - config.skinWidth - leading, 0.0, amount);
      blocked = true;
      break;
    }
  } else {
    const int first = lowerCell(leading) - 1;
    const int last = lowerCell(leading + amount);
    for (int cell = first; cell >= last; --cell) {
      if (!planeBlocks(box, axis, cell, query, config, result)) continue;
      allowed = std::clamp(
          static_cast<double>(cell + 1) + config.skinWidth - leading,
          amount,
          0.0);
      blocked = true;
      break;
    }
  }

  axisValue(box.min, axis) += allowed;
  axisValue(box.max, axis) += allowed;
  return blocked;
}

} // namespace

bool playerColliderOverlapsBlock(
    DVec3 eyePosition,
    IVec3 block,
    const PlayerCollisionConfig& config) {
  if (!finite(eyePosition)) {
    throw std::invalid_argument("player collision input must be finite");
  }
  validate(config);
  const Aabb box = playerAabb(eyePosition, config);
  const double blockMinX = static_cast<double>(block.x);
  const double blockMinY = static_cast<double>(block.y);
  const double blockMinZ = static_cast<double>(block.z);
  const double blockMaxX = blockMinX + 1.0;
  const double blockMaxY = blockMinY + 1.0;
  const double blockMaxZ = blockMinZ + 1.0;
  return box.max.x > blockMinX + config.skinWidth &&
         box.min.x < blockMaxX - config.skinWidth &&
         box.max.y > blockMinY + config.skinWidth &&
         box.min.y < blockMaxY - config.skinWidth &&
         box.max.z > blockMinZ + config.skinWidth &&
         box.min.z < blockMaxZ - config.skinWidth;
}

PlayerCollisionResult movePlayerWithCollisions(
    DVec3 eyePosition,
    DVec3 displacement,
    const CollisionCellQuery& query,
    const PlayerCollisionConfig& config) {
  if (!query) throw std::invalid_argument("collision query is empty");
  if (!finite(eyePosition) || !finite(displacement)) {
    throw std::invalid_argument("player collision input must be finite");
  }
  const DVec3 requestedEnd{
      eyePosition.x + displacement.x,
      eyePosition.y + displacement.y,
      eyePosition.z + displacement.z};
  if (!finite(requestedEnd)) throw std::invalid_argument("player collision result must be finite");
  validate(config);

  PlayerCollisionResult result{};
  result.eyePosition = eyePosition;
  const double greatestMove = std::max({
      std::abs(displacement.x),
      std::abs(displacement.y),
      std::abs(displacement.z)});
  if (greatestMove <= kBoundaryEpsilon) return result;

  const double requestedSteps = std::ceil(greatestMove / config.maxSubstepDistance);
  result.substeps = requestedSteps >= static_cast<double>(config.maxSubsteps)
      ? config.maxSubsteps
      : std::max<std::size_t>(1, static_cast<std::size_t>(requestedSteps));
  const DVec3 step{
      displacement.x / static_cast<double>(result.substeps),
      displacement.y / static_cast<double>(result.substeps),
      displacement.z / static_cast<double>(result.substeps)};

  Aabb box = playerAabb(eyePosition, config);
  for (std::size_t index = 0; index < result.substeps; ++index) {
    result.hitX = sweepAxis(box, 0, step.x, query, config, result) || result.hitX;
    result.hitY = sweepAxis(box, 1, step.y, query, config, result) || result.hitY;
    result.hitZ = sweepAxis(box, 2, step.z, query, config, result) || result.hitZ;
  }

  result.eyePosition = {
      (box.min.x + box.max.x) * 0.5,
      box.min.y + config.eyeHeight,
      (box.min.z + box.max.z) * 0.5};
  result.appliedDisplacement = {
      result.eyePosition.x - eyePosition.x,
      result.eyePosition.y - eyePosition.y,
      result.eyePosition.z - eyePosition.z};
  return result;
}

PlayerCollisionResult movePlayerWithCollisions(
    World& world,
    const BlockRegistry& blocks,
    DVec3 eyePosition,
    DVec3 displacement,
    const PlayerCollisionConfig& config) {
  struct ResidencyEntry {
    SectionCoord coord{};
    bool loaded{};
  };
  std::array<ResidencyEntry, 16> residencyCache{};
  std::size_t residencyCount = 0;
  auto isLoaded = [&](SectionCoord coord) {
    for (std::size_t index = 0; index < residencyCount; ++index) {
      if (residencyCache[index].coord == coord) return residencyCache[index].loaded;
    }
    const bool loaded = world.revisionOf(coord).has_value();
    if (residencyCount < residencyCache.size()) {
      residencyCache[residencyCount++] = {coord, loaded};
    }
    return loaded;
  };
  const CollisionCellQuery query = [&](int x, int y, int z) {
    if (y < kWorldMinY || y > kWorldMaxY) return CollisionCell::Empty;
    const SectionCoord coord{
        floorDiv(x, kSectionSize),
        floorDiv(y, kSectionSize),
        floorDiv(z, kSectionSize)};
    if (!isLoaded(coord)) return CollisionCell::Unloaded;

    const BlockId id = world.getBlock(x, y, z, false);
    if (id >= blocks.size()) return CollisionCell::Solid;
    return blocks.get(id).collidable ? CollisionCell::Solid : CollisionCell::Empty;
  };
  return movePlayerWithCollisions(eyePosition, displacement, query, config);
}

} // namespace koa
