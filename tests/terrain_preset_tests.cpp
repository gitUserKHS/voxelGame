#include "koa/world/terrain_generator.hpp"

#include <algorithm>
#include <cstdlib>
#include <iostream>

#define CHECK(condition) do { if (!(condition)) { \
  std::cerr << "CHECK failed at line " << __LINE__ << ": " #condition "\n"; \
  return EXIT_FAILURE; } } while (false)

int main() {
  constexpr std::uint64_t seed = 0xC0C0A20260214ULL;
  koa::TerrainGenerator implicitBalanced(seed);
  koa::TerrainGenerator balanced(seed, koa::TerrainPreset::Balanced);
  koa::TerrainGenerator highlands(seed, koa::TerrainPreset::Highlands);
  koa::TerrainGenerator archipelago(seed, koa::TerrainPreset::Archipelago);

  long long balancedHeight = 0;
  long long highlandHeight = 0;
  long long islandHeight = 0;
  int samples = 0;
  int balancedWater = 0;
  int islandWater = 0;
  bool highlandDiffers = false;
  bool islandDiffers = false;

  for (int z = -768; z <= 768; z += 48) {
    for (int x = -768; x <= 768; x += 48) {
      const int b = balanced.surfaceHeight(x, z);
      const int h = highlands.surfaceHeight(x, z);
      const int a = archipelago.surfaceHeight(x, z);
      CHECK(implicitBalanced.surfaceHeight(x, z) == b);
      CHECK(implicitBalanced.biomeAt(x, z) == balanced.biomeAt(x, z));
      balancedHeight += b;
      highlandHeight += h;
      islandHeight += a;
      balancedWater += b <= koa::kSeaLevel ? 1 : 0;
      islandWater += a <= koa::kSeaLevel ? 1 : 0;
      highlandDiffers = highlandDiffers || h != b;
      islandDiffers = islandDiffers || a != b;
      ++samples;
    }
  }

  CHECK(samples > 0);
  CHECK(highlandDiffers);
  CHECK(islandDiffers);
  CHECK(highlandHeight > balancedHeight);
  CHECK(islandHeight < balancedHeight);
  CHECK(islandWater > balancedWater);

  std::cout << "Terrain preset tests passed\n";
  return EXIT_SUCCESS;
}
