#include "koa/world/block.hpp"
#include <stdexcept>

namespace koa {

BlockRegistry::BlockRegistry() {
  blocks_ = {
    {Air, "air", false, false, false, false, 1.0f, 0.0f, 0.0f, 0},
    {Stone, "stone", true, true, false, true, 0.82f, 0.0f, 0.0f, 1},
    {Dirt, "dirt", true, true, false, true, 0.95f, 0.0f, 0.0f, 2},
    {Grass, "grass", true, true, false, true, 0.9f, 0.0f, 0.0f, 3},
    {Sand, "sand", true, true, false, true, 0.88f, 0.0f, 0.0f, 4},
    {Water, "water", false, false, true, false, 0.08f, 0.0f, 0.0f, 5},
    {Snow, "snow", true, true, false, true, 0.72f, 0.0f, 0.0f, 6},
    {Bedrock, "bedrock", true, true, false, true, 0.92f, 0.0f, 0.0f, 7},
    {CoalOre, "coal_ore", true, true, false, true, 0.86f, 0.0f, 0.0f, 8},
    {IronOre, "iron_ore", true, true, false, true, 0.78f, 0.15f, 0.0f, 9},
    {Log, "log", true, true, false, true, 0.9f, 0.0f, 0.0f, 10},
    {Leaves, "leaves", true, false, false, true, 0.86f, 0.0f, 0.0f, 11},
    {Clay, "clay", true, true, false, true, 0.9f, 0.0f, 0.0f, 12},
    {Gravel, "gravel", true, true, false, true, 0.94f, 0.0f, 0.0f, 13},
    {GlowCrystal, "glow_crystal", true, true, false, true, 0.18f, 0.05f, 8.0f, 14},
    {Deepslate, "deepslate", true, true, false, true, 0.9f, 0.0f, 0.0f, 15},
    {Granite, "granite", true, true, false, true, 0.84f, 0.0f, 0.0f, 16},
    {Limestone, "limestone", true, true, false, true, 0.82f, 0.0f, 0.0f, 17},
    {CopperOre, "copper_ore", true, true, false, true, 0.78f, 0.25f, 0.0f, 18},
    {GoldOre, "gold_ore", true, true, false, true, 0.7f, 0.55f, 0.0f, 19},
    {DiamondOre, "diamond_ore", true, true, false, true, 0.56f, 0.15f, 0.0f, 20},
    {Ice, "ice", true, false, false, true, 0.05f, 0.0f, 0.0f, 21},
    {Mud, "mud", true, true, false, true, 0.96f, 0.0f, 0.0f, 22},
    {PineLog, "pine_log", true, true, false, true, 0.92f, 0.0f, 0.0f, 23},
    {PineLeaves, "pine_leaves", true, false, false, true, 0.9f, 0.0f, 0.0f, 24},
    {Cactus, "cactus", true, true, false, true, 0.86f, 0.0f, 0.0f, 25},
    {Moonstone, "moonstone", true, true, false, true, 0.42f, 0.05f, 1.4f, 26},
    {StarGlass, "star_glass", true, false, false, true, 0.08f, 0.08f, 2.8f, 27},
    {Tideglass, "tideglass", true, false, false, true, 0.06f, 0.02f, 0.6f, 28},
    {SunTile, "sun_tile", true, true, false, true, 0.35f, 0.18f, 1.8f, 29},
    {MossBrick, "moss_brick", true, true, false, true, 0.91f, 0.0f, 0.0f, 30},
    {RuneWood, "rune_wood", true, true, false, true, 0.80f, 0.0f, 0.25f, 31},
    {Cloudstone, "cloudstone", true, true, false, true, 0.66f, 0.0f, 0.0f, 32},
    {PrismTile, "prism_tile", true, true, false, true, 0.24f, 0.22f, 1.0f, 33},
    {AmberLantern, "amber_lantern", true, true, false, true, 0.22f, 0.12f, 7.0f, 34},
    {BloomingVine, "blooming_vine", false, false, false, false, 0.82f, 0.0f, 0.7f, 35},
    {Silverleaf, "silverleaf", true, false, false, true, 0.62f, 0.08f, 0.35f, 36},
    {DreamSand, "dream_sand", true, true, false, true, 0.73f, 0.02f, 0.3f, 37}
  };
}

const BlockDefinition& BlockRegistry::get(BlockId id) const {
  if (id >= blocks_.size()) throw std::out_of_range("unknown block id");
  return blocks_[id];
}

BlockId BlockRegistry::find(std::string_view name) const {
  for (const auto& block : blocks_) if (block.name == name) return block.id;
  return Air;
}

} // namespace koa
