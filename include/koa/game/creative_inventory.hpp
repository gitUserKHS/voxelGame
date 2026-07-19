#pragma once

#include "koa/world/block.hpp"
#include <cstddef>
#include <cstdint>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <unordered_map>
#include <unordered_set>
#include <vector>

namespace koa {

class HotbarState;

enum class CreativeInventoryCategory : std::uint8_t {
  All,
  Nature,
  Building,
  Decorative
};

struct CreativeInventoryEntry {
  BlockId block{Air};
  std::string name;
  CreativeInventoryCategory category{CreativeInventoryCategory::Building};
  bool unlocked{true};
  std::string lockReason;
};

// The adventure journal can derive this snapshot by testing every decoration
// with ChallengeEngine::isBlockUnlocked(). Base placeable blocks deliberately
// ignore this set and always remain available in creative mode.
struct CreativeInventoryUnlockState {
  std::unordered_set<BlockId> unlockedDecorations;
  std::unordered_map<BlockId, std::string> lockReasons;
  std::string defaultLockReason{"Complete the related journal challenge"};
};

class CreativeInventory {
public:
  static constexpr std::size_t Columns = 9;
  static constexpr std::size_t DefaultRowsPerPage = 5;
  static constexpr std::size_t MaximumRowsPerPage = 64;

  explicit CreativeInventory(
      const BlockRegistry& blocks,
      CreativeInventoryUnlockState unlocks = {},
      std::size_t rowsPerPage = DefaultRowsPerPage);

  void applyUnlockState(const CreativeInventoryUnlockState& unlocks);

  const std::vector<CreativeInventoryEntry>& allEntries() const noexcept { return entries_; }
  const CreativeInventoryEntry* entry(BlockId block) const noexcept;

  CreativeInventoryCategory category() const noexcept { return category_; }
  void setCategory(CreativeInventoryCategory category);
  std::string_view search() const noexcept { return search_; }
  void setSearch(std::string_view search);
  void clearSearch();

  std::size_t rowsPerPage() const noexcept { return rowsPerPage_; }
  std::size_t pageCapacity() const noexcept { return Columns * rowsPerPage_; }
  std::size_t visibleCount() const noexcept { return filteredEntries_.size(); }
  std::size_t pageCount() const noexcept;
  std::size_t page() const noexcept { return page_; }
  std::span<const std::size_t> pageEntryIndices() const noexcept;
  const CreativeInventoryEntry* pageEntry(std::size_t cell) const noexcept;

  const CreativeInventoryEntry* selectedEntry() const noexcept;
  std::optional<BlockId> selectedBlock() const noexcept;
  std::optional<std::size_t> selectedVisibleIndex() const noexcept;
  std::optional<std::size_t> selectedPageCell() const noexcept;

  bool selectVisibleIndex(std::size_t index) noexcept;
  bool selectPageCell(std::size_t column, std::size_t row) noexcept;
  bool selectBlock(BlockId block) noexcept;
  bool moveSelection(int columnDelta, int rowDelta) noexcept;
  bool setPage(std::size_t page) noexcept;
  bool nextPage() noexcept;
  bool previousPage() noexcept;

  bool assignSelectedToCurrentSlot(HotbarState& hotbar) const noexcept;
  bool assignSelectedToSlot(HotbarState& hotbar, std::size_t slot) const noexcept;
  bool middlePick(BlockId block, HotbarState& hotbar) noexcept;

private:
  static constexpr std::size_t NoSelection = static_cast<std::size_t>(-1);

  void rebuild(const BlockRegistry& blocks, const CreativeInventoryUnlockState& unlocks);
  void refilter(std::optional<BlockId> preferredBlock = std::nullopt);
  void updatePageFromSelection() noexcept;

  std::vector<CreativeInventoryEntry> entries_;
  std::vector<std::size_t> filteredEntries_;
  CreativeInventoryCategory category_{CreativeInventoryCategory::All};
  std::string search_;
  std::size_t rowsPerPage_{DefaultRowsPerPage};
  std::size_t selectedVisibleIndex_{NoSelection};
  std::size_t page_{};
};

} // namespace koa
