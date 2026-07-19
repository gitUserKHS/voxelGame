#pragma once

#include "koa/world/types.hpp"
#include <cstddef>
#include <functional>

namespace koa {

class BlockRegistry;
class World;

enum class CollisionCell {
  Empty,
  Solid,
  Unloaded
};

enum class UnloadedCollisionPolicy {
  PassThrough,
  Solid
};

using CollisionCellQuery = std::function<CollisionCell(int x, int y, int z)>;

struct PlayerCollisionConfig {
  // The public position is the camera/eye position. The collider extends
  // eyeHeight below it and height-eyeHeight above it.
  double halfWidth{0.30};
  double height{1.80};
  double eyeHeight{1.62};
  double maxSubstepDistance{0.45};
  double skinWidth{1.0e-5};
  std::size_t maxSubsteps{128};
  UnloadedCollisionPolicy unloadedPolicy{UnloadedCollisionPolicy::PassThrough};
};

struct PlayerCollisionResult {
  DVec3 eyePosition{};
  DVec3 appliedDisplacement{};
  bool hitX{};
  bool hitY{};
  bool hitZ{};
  bool touchedUnloaded{};
  std::size_t substeps{};

  bool collided() const noexcept { return hitX || hitY || hitZ; }
};

// Returns true when a unit voxel would overlap the player collider. This is
// used by creative placement so the player cannot create a solid block around
// their own body and begin the next frame embedded in terrain.
bool playerColliderOverlapsBlock(
    DVec3 eyePosition,
    IVec3 block,
    const PlayerCollisionConfig& config = {});

// Moves a player-shaped AABB using substeps and swept, axis-separated voxel
// tests. Unloaded cells are handled according to config.unloadedPolicy.
PlayerCollisionResult movePlayerWithCollisions(
    DVec3 eyePosition,
    DVec3 displacement,
    const CollisionCellQuery& query,
    const PlayerCollisionConfig& config = {});

// World adapter that only reads already-resident sections. It never calls
// World::ensureSection() and therefore never generates terrain during a
// collision query. BlockDefinition::collidable decides solidity.
PlayerCollisionResult movePlayerWithCollisions(
    World& world,
    const BlockRegistry& blocks,
    DVec3 eyePosition,
    DVec3 displacement,
    const PlayerCollisionConfig& config = {});

} // namespace koa
