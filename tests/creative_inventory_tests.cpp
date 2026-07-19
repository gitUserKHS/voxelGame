#include "koa/game/creative_inventory.hpp"
#include "koa/game/creative_mode.hpp"
#include <algorithm>
#include <array>
#include <iostream>
#include <stdexcept>
#include <vector>

#define CHECK(condition) do { if (!(condition)) throw std::runtime_error("CHECK failed: " #condition); } while (false)

namespace {

koa::CreativeInventoryUnlockState allDecorationsUnlocked() {
  koa::CreativeInventoryUnlockState result;
  for (koa::BlockId block = koa::Moonstone; block <= koa::DreamSand; ++block) {
    result.unlockedDecorations.insert(block);
  }
  return result;
}

void testCompleteDeterministicCatalog() {
  koa::BlockRegistry blocks;
  koa::CreativeInventoryUnlockState unlocks;
  unlocks.unlockedDecorations.insert(koa::Moonstone);
  unlocks.defaultLockReason = "Finish a journal challenge";
  unlocks.lockReasons.emplace(koa::DreamSand, "Take the home-and-far photos");
  koa::CreativeInventory inventory(blocks, unlocks);

  CHECK(inventory.allEntries().size() == static_cast<std::size_t>(koa::BlockCount) - 2);
  CHECK(inventory.visibleCount() == inventory.allEntries().size());
  CHECK(inventory.allEntries().front().block == koa::Stone);
  CHECK(inventory.allEntries().back().block == koa::DreamSand);

  std::array<bool, koa::BlockCount> seen{};
  koa::BlockId previous = koa::Air;
  for (const auto& item : inventory.allEntries()) {
    CHECK(item.block != koa::Air);
    CHECK(item.block != koa::Bedrock);
    CHECK(item.block < koa::BlockCount);
    CHECK(!seen[item.block]);
    CHECK(item.block > previous);
    CHECK(item.name == blocks.get(item.block).name);
    seen[item.block] = true;
    previous = item.block;
  }
  for (koa::BlockId block = koa::Stone; block < koa::BlockCount; ++block) {
    CHECK(seen[block] == (block != koa::Bedrock));
  }

  CHECK(inventory.entry(koa::Air) == nullptr);
  CHECK(inventory.entry(koa::Bedrock) == nullptr);
  CHECK(inventory.entry(koa::BlockCount) == nullptr);
  CHECK(inventory.entry(koa::Stone)->unlocked);
  CHECK(inventory.entry(koa::Stone)->lockReason.empty());
  CHECK(inventory.entry(koa::Moonstone)->unlocked);
  CHECK(inventory.entry(koa::Moonstone)->lockReason.empty());
  CHECK(!inventory.entry(koa::StarGlass)->unlocked);
  CHECK(inventory.entry(koa::StarGlass)->lockReason == "Finish a journal challenge");
  CHECK(inventory.entry(koa::DreamSand)->lockReason == "Take the home-and-far photos");

  koa::CreativeInventory second(blocks, unlocks);
  CHECK(second.allEntries().size() == inventory.allEntries().size());
  for (std::size_t i = 0; i < inventory.allEntries().size(); ++i) {
    CHECK(second.allEntries()[i].block == inventory.allEntries()[i].block);
  }
}

void testCategoriesAndAsciiSearch() {
  koa::BlockRegistry blocks;
  koa::CreativeInventory inventory(blocks, allDecorationsUnlocked());

  inventory.setCategory(koa::CreativeInventoryCategory::Nature);
  CHECK(inventory.selectBlock(koa::Water));
  CHECK(!inventory.selectBlock(koa::Stone));
  CHECK(!inventory.selectBlock(koa::Moonstone));

  inventory.setCategory(koa::CreativeInventoryCategory::Building);
  CHECK(inventory.selectBlock(koa::Stone));
  CHECK(inventory.selectBlock(koa::Limestone));
  CHECK(!inventory.selectBlock(koa::Water));

  inventory.setCategory(koa::CreativeInventoryCategory::Decorative);
  CHECK(inventory.selectBlock(koa::GlowCrystal));
  CHECK(inventory.selectBlock(koa::Moonstone));
  CHECK(!inventory.selectBlock(koa::Dirt));

  inventory.setCategory(koa::CreativeInventoryCategory::All);
  inventory.setSearch("PiNe_LeAvEs");
  CHECK(inventory.visibleCount() == 1);
  CHECK(inventory.selectedBlock() == koa::PineLeaves);

  inventory.setSearch("ORE");
  CHECK(inventory.visibleCount() == 5);
  for (const auto index : inventory.pageEntryIndices()) {
    const auto& item = inventory.allEntries()[index];
    CHECK(item.name.find("ore") != std::string::npos);
  }

  inventory.setSearch("no_such_block");
  CHECK(inventory.visibleCount() == 0);
  CHECK(inventory.pageCount() == 0);
  CHECK(!inventory.selectedEntry());
  CHECK(!inventory.selectedBlock());
  CHECK(inventory.pageEntryIndices().empty());
  CHECK(!inventory.nextPage());
  CHECK(!inventory.previousPage());

  inventory.clearSearch();
  CHECK(inventory.visibleCount() == inventory.allEntries().size());
  CHECK(inventory.selectedBlock() == koa::Stone);
}

void testNineColumnGridAndPaging() {
  koa::BlockRegistry blocks;
  koa::CreativeInventory minimumRows(blocks, allDecorationsUnlocked(), 0);
  CHECK(minimumRows.rowsPerPage() == 1);
  koa::CreativeInventory maximumRows(
      blocks, allDecorationsUnlocked(), static_cast<std::size_t>(-1));
  CHECK(maximumRows.rowsPerPage() == koa::CreativeInventory::MaximumRowsPerPage);

  koa::CreativeInventory inventory(blocks, allDecorationsUnlocked(), 2);
  CHECK(inventory.rowsPerPage() == 2);
  CHECK(inventory.pageCapacity() == 18);
  CHECK(inventory.pageCount() == 2);
  CHECK(inventory.page() == 0);
  CHECK(inventory.selectedVisibleIndex() == 0);
  CHECK(inventory.selectedPageCell() == 0);
  CHECK(inventory.pageEntryIndices().size() == 18);

  CHECK(inventory.selectPageCell(8, 1));
  CHECK(inventory.selectedVisibleIndex() == 17);
  CHECK(inventory.selectedPageCell() == 17);
  CHECK(!inventory.selectPageCell(9, 0));
  CHECK(!inventory.selectPageCell(0, 2));

  CHECK(inventory.nextPage());
  CHECK(inventory.page() == 1);
  CHECK(inventory.selectedVisibleIndex() == 18);
  CHECK(inventory.selectedPageCell() == 0);
  CHECK(inventory.pageEntryIndices().size() == 18);
  CHECK(!inventory.nextPage());
  CHECK(!inventory.setPage(2));

  CHECK(inventory.previousPage());
  CHECK(inventory.page() == 0);
  CHECK(!inventory.previousPage());

  CHECK(inventory.selectVisibleIndex(8));
  CHECK(inventory.moveSelection(1, 0));
  CHECK(inventory.selectedVisibleIndex() == 8); // right edge clamps
  CHECK(inventory.moveSelection(0, 1));
  CHECK(inventory.selectedVisibleIndex() == 17);
  CHECK(inventory.moveSelection(0, 1));
  CHECK(inventory.selectedVisibleIndex() == 26);
  CHECK(inventory.page() == 1);
  CHECK(inventory.moveSelection(-99, 99));
  CHECK(inventory.selectedVisibleIndex() == 27); // last row, first column
}

void testHotbarAssignmentUnlocksAndMiddlePick() {
  koa::BlockRegistry blocks;
  koa::CreativeInventory inventory(blocks);
  koa::HotbarState hotbar;

  CHECK(inventory.selectBlock(koa::Water));
  CHECK(inventory.assignSelectedToCurrentSlot(hotbar));
  CHECK(hotbar.selectedSlot() == 0);
  CHECK(hotbar.selectedBlock() == koa::Water);

  CHECK(inventory.selectBlock(koa::DiamondOre));
  CHECK(inventory.assignSelectedToSlot(hotbar, 4));
  CHECK(hotbar.selectedSlot() == 4);
  CHECK(hotbar.slots()[4] == koa::DiamondOre);
  CHECK(!inventory.assignSelectedToSlot(hotbar, koa::HotbarState::SlotCount));

  CHECK(inventory.selectBlock(koa::Moonstone));
  const auto beforeLockedAssignment = hotbar.slots();
  CHECK(!inventory.assignSelectedToCurrentSlot(hotbar));
  CHECK(!inventory.middlePick(koa::Moonstone, hotbar));
  CHECK(hotbar.slots() == beforeLockedAssignment);

  auto unlocks = allDecorationsUnlocked();
  inventory.applyUnlockState(unlocks);
  CHECK(inventory.selectedBlock() == koa::Moonstone);
  CHECK(inventory.selectedEntry()->unlocked);
  CHECK(inventory.assignSelectedToSlot(hotbar, 8));
  CHECK(hotbar.selectedSlot() == 8);
  CHECK(hotbar.selectedBlock() == koa::Moonstone);

  inventory.setCategory(koa::CreativeInventoryCategory::Nature);
  CHECK(inventory.middlePick(koa::Grass, hotbar));
  CHECK(hotbar.selectedBlock() == koa::Grass); // selects the existing default slot
  CHECK(inventory.selectedBlock() == koa::Grass);

  inventory.setSearch("pine");
  const auto selectedBeforeHiddenPick = inventory.selectedBlock();
  CHECK(inventory.middlePick(koa::Water, hotbar));
  CHECK(hotbar.selectedBlock() == koa::Water);
  CHECK(inventory.selectedBlock() == selectedBeforeHiddenPick);

  CHECK(!inventory.middlePick(koa::Air, hotbar));
  CHECK(!inventory.middlePick(koa::Bedrock, hotbar));
  CHECK(!inventory.middlePick(koa::BlockCount, hotbar));
  CHECK(!hotbar.assign(koa::Air));
  CHECK(!hotbar.assign(koa::Bedrock));
  CHECK(!hotbar.assign(koa::BlockCount));
  CHECK(!hotbar.assignToSlot(koa::HotbarState::SlotCount, koa::Stone));
}

} // namespace

int main() {
  testCompleteDeterministicCatalog();
  testCategoriesAndAsciiSearch();
  testNineColumnGridAndPaging();
  testHotbarAssignmentUnlocksAndMiddlePick();
  std::cout << "All KoaVoxel creative-inventory tests passed\n";
  return 0;
}
