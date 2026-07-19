#pragma once

#include "koa/world/types.hpp"
#include <string>
#include <string_view>
#include <vector>

namespace koa {

enum BuiltinBlock : BlockId {
  Air,
  Stone,
  Dirt,
  Grass,
  Sand,
  Water,
  Snow,
  Bedrock,
  CoalOre,
  IronOre,
  Log,
  Leaves,
  Clay,
  Gravel,
  GlowCrystal,
  Deepslate,
  Granite,
  Limestone,
  CopperOre,
  GoldOre,
  DiamondOre,
  Ice,
  Mud,
  PineLog,
  PineLeaves,
  Cactus,
  // Adventure-v1 decoration IDs are append-only. Existing region files store
  // the numeric BlockId, so never reorder the entries above or below this
  // marker once a released world can contain them.
  Moonstone,
  StarGlass,
  Tideglass,
  SunTile,
  MossBrick,
  RuneWood,
  Cloudstone,
  PrismTile,
  AmberLantern,
  BloomingVine,
  Silverleaf,
  DreamSand,
  BlockCount
};

static_assert(Cactus == 25, "legacy block IDs must remain stable");
static_assert(Moonstone == 26 && DreamSand == 37,
              "adventure decoration IDs must remain append-only");

constexpr bool isAdventureDecoration(BlockId id) noexcept {
  return id >= Moonstone && id <= DreamSand;
}

struct BlockDefinition {
  BlockId id{};
  std::string name;
  bool solid{};
  bool opaque{};
  bool liquid{};
  bool collidable{};
  float roughness{1.0f};
  float metallic{};
  float emission{};
  std::uint16_t textureLayer{};
};

class BlockRegistry {
public:
  BlockRegistry();
  const BlockDefinition& get(BlockId id) const;
  BlockId find(std::string_view name) const;
  std::size_t size() const { return blocks_.size(); }
private:
  std::vector<BlockDefinition> blocks_;
};

} // namespace koa
