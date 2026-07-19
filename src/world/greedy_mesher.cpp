#include "koa/world/greedy_mesher.hpp"
#include <array>

namespace koa {
namespace {

constexpr int N = kSectionSize;

bool faceVisible(const BlockRegistry& blocks, BlockId id, BlockId neighbor) {
  if (id == Air) return false;
  if (neighbor == Air) return true;
  const auto& def = blocks.get(id);
  const auto& other = blocks.get(neighbor);
  return !(other.opaque || (!def.opaque && neighbor == id));
}

void addQuad(SectionMesh& mesh, const BlockDefinition& def,
             const std::array<std::array<float, 3>, 4>& p,
             float nx, float ny, float nz, float width, float height) {
  const auto base = static_cast<std::uint32_t>(mesh.vertices.size());
  mesh.vertices.push_back({p[0][0], p[0][1], p[0][2], nx, ny, nz, 0.0f, 0.0f, def.textureLayer});
  mesh.vertices.push_back({p[1][0], p[1][1], p[1][2], nx, ny, nz, width, 0.0f, def.textureLayer});
  mesh.vertices.push_back({p[2][0], p[2][1], p[2][2], nx, ny, nz, width, height, def.textureLayer});
  mesh.vertices.push_back({p[3][0], p[3][1], p[3][2], nx, ny, nz, 0.0f, height, def.textureLayer});
  mesh.indices.insert(mesh.indices.end(), {base, base + 1, base + 2, base, base + 2, base + 3});
}

template <typename Emit>
void mergeMask(std::array<BlockId, N * N>& mask, Emit&& emit) {
  for (int v = 0; v < N; ++v) {
    int u = 0;
    while (u < N) {
      const BlockId id = mask[static_cast<std::size_t>(u + v * N)];
      if (id == Air) {
        ++u;
        continue;
      }

      int width = 1;
      while (u + width < N && mask[static_cast<std::size_t>(u + width + v * N)] == id) ++width;

      int height = 1;
      bool canGrow = true;
      while (v + height < N && canGrow) {
        for (int du = 0; du < width; ++du) {
          if (mask[static_cast<std::size_t>(u + du + (v + height) * N)] != id) {
            canGrow = false;
            break;
          }
        }
        if (canGrow) ++height;
      }

      emit(id, u, v, width, height);
      for (int dv = 0; dv < height; ++dv) {
        for (int du = 0; du < width; ++du) {
          mask[static_cast<std::size_t>(u + du + (v + dv) * N)] = Air;
        }
      }
      u += width;
    }
  }
}

} // namespace

SectionMesh GreedyMesher::build(const Section& section) const {
  SectionMesh mesh;
  mesh.sourceRevision = section.revision;
  mesh.vertices.reserve(4096);
  mesh.indices.reserve(6144);

  auto local = [&](int x, int y, int z) -> BlockId {
    if (x < 0 || y < 0 || z < 0 || x >= N || y >= N || z >= N) return Air;
    return section.get(x, y, z);
  };

  std::array<BlockId, N * N> mask{};

  // +X / -X faces. Mask coordinates are u=z, v=y.
  for (int x = 0; x < N; ++x) {
    mask.fill(Air);
    for (int y = 0; y < N; ++y) for (int z = 0; z < N; ++z) {
      const BlockId id = section.get(x, y, z);
      if (faceVisible(blocks_, id, local(x + 1, y, z))) mask[static_cast<std::size_t>(z + y * N)] = id;
    }
    mergeMask(mask, [&](BlockId id, int z, int y, int w, int h) {
      const float X = static_cast<float>(x + 1), Y = static_cast<float>(y), Z = static_cast<float>(z);
      addQuad(mesh, blocks_.get(id), {{{X, Y, Z}, {X, Y + h, Z}, {X, Y + h, Z + w}, {X, Y, Z + w}}}, 1.0f, 0.0f, 0.0f, static_cast<float>(h), static_cast<float>(w));
    });

    mask.fill(Air);
    for (int y = 0; y < N; ++y) for (int z = 0; z < N; ++z) {
      const BlockId id = section.get(x, y, z);
      if (faceVisible(blocks_, id, local(x - 1, y, z))) mask[static_cast<std::size_t>(z + y * N)] = id;
    }
    mergeMask(mask, [&](BlockId id, int z, int y, int w, int h) {
      const float X = static_cast<float>(x), Y = static_cast<float>(y), Z = static_cast<float>(z);
      addQuad(mesh, blocks_.get(id), {{{X, Y, Z + w}, {X, Y + h, Z + w}, {X, Y + h, Z}, {X, Y, Z}}}, -1.0f, 0.0f, 0.0f, static_cast<float>(h), static_cast<float>(w));
    });
  }

  // +Y / -Y faces. Mask coordinates are u=x, v=z.
  for (int y = 0; y < N; ++y) {
    mask.fill(Air);
    for (int z = 0; z < N; ++z) for (int x = 0; x < N; ++x) {
      const BlockId id = section.get(x, y, z);
      if (faceVisible(blocks_, id, local(x, y + 1, z))) mask[static_cast<std::size_t>(x + z * N)] = id;
    }
    mergeMask(mask, [&](BlockId id, int x, int z, int w, int h) {
      const float X = static_cast<float>(x), Y = static_cast<float>(y + 1), Z = static_cast<float>(z);
      addQuad(mesh, blocks_.get(id), {{{X, Y, Z + h}, {X + w, Y, Z + h}, {X + w, Y, Z}, {X, Y, Z}}}, 0.0f, 1.0f, 0.0f, static_cast<float>(w), static_cast<float>(h));
    });

    mask.fill(Air);
    for (int z = 0; z < N; ++z) for (int x = 0; x < N; ++x) {
      const BlockId id = section.get(x, y, z);
      if (faceVisible(blocks_, id, local(x, y - 1, z))) mask[static_cast<std::size_t>(x + z * N)] = id;
    }
    mergeMask(mask, [&](BlockId id, int x, int z, int w, int h) {
      const float X = static_cast<float>(x), Y = static_cast<float>(y), Z = static_cast<float>(z);
      addQuad(mesh, blocks_.get(id), {{{X, Y, Z}, {X + w, Y, Z}, {X + w, Y, Z + h}, {X, Y, Z + h}}}, 0.0f, -1.0f, 0.0f, static_cast<float>(w), static_cast<float>(h));
    });
  }

  // +Z / -Z faces. Mask coordinates are u=x, v=y.
  for (int z = 0; z < N; ++z) {
    mask.fill(Air);
    for (int y = 0; y < N; ++y) for (int x = 0; x < N; ++x) {
      const BlockId id = section.get(x, y, z);
      if (faceVisible(blocks_, id, local(x, y, z + 1))) mask[static_cast<std::size_t>(x + y * N)] = id;
    }
    mergeMask(mask, [&](BlockId id, int x, int y, int w, int h) {
      const float X = static_cast<float>(x), Y = static_cast<float>(y), Z = static_cast<float>(z + 1);
      addQuad(mesh, blocks_.get(id), {{{X + w, Y, Z}, {X + w, Y + h, Z}, {X, Y + h, Z}, {X, Y, Z}}}, 0.0f, 0.0f, 1.0f, static_cast<float>(h), static_cast<float>(w));
    });

    mask.fill(Air);
    for (int y = 0; y < N; ++y) for (int x = 0; x < N; ++x) {
      const BlockId id = section.get(x, y, z);
      if (faceVisible(blocks_, id, local(x, y, z - 1))) mask[static_cast<std::size_t>(x + y * N)] = id;
    }
    mergeMask(mask, [&](BlockId id, int x, int y, int w, int h) {
      const float X = static_cast<float>(x), Y = static_cast<float>(y), Z = static_cast<float>(z);
      addQuad(mesh, blocks_.get(id), {{{X, Y, Z}, {X, Y + h, Z}, {X + w, Y + h, Z}, {X + w, Y, Z}}}, 0.0f, 0.0f, -1.0f, static_cast<float>(h), static_cast<float>(w));
    });
  }

  return mesh;
}

} // namespace koa
