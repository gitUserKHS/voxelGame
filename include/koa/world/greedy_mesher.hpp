#pragma once

#include "koa/world/block.hpp"
#include <vector>

namespace koa {

struct VoxelVertex { float x{}, y{}, z{}; float nx{}, ny{}, nz{}; float u{}, v{}; std::uint16_t texture{}; };
struct SectionMesh { std::vector<VoxelVertex> vertices; std::vector<std::uint32_t> indices; std::uint64_t sourceRevision{}; };

class GreedyMesher {
public:
  explicit GreedyMesher(const BlockRegistry& blocks) : blocks_(blocks) {}
  SectionMesh build(const Section& section) const;
private:
  const BlockRegistry& blocks_;
};

} // namespace koa
