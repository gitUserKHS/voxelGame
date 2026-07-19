#include "koa/game/creative_inventory.hpp"
#include "koa/game/creative_mode.hpp"
#include <algorithm>
#include <limits>
#include <stdexcept>

namespace koa {
namespace {

constexpr bool placeable(BlockId block) noexcept {
  return block != Air && block != Bedrock && block < BlockCount;
}

CreativeInventoryCategory categoryFor(BlockId block) noexcept {
  if (isAdventureDecoration(block) || block == GlowCrystal) {
    return CreativeInventoryCategory::Decorative;
  }
  switch (block) {
    case Stone:
    case Clay:
    case Deepslate:
    case Granite:
    case Limestone:
      return CreativeInventoryCategory::Building;
    default:
      // Future append-only base blocks remain visible and deterministic even
      // before a hand-authored category is added.
      return CreativeInventoryCategory::Nature;
  }
}

char foldAscii(char value) noexcept {
  return value >= 'A' && value <= 'Z'
      ? static_cast<char>(value + ('a' - 'A'))
      : value;
}

bool containsAsciiCaseInsensitive(std::string_view text, std::string_view needle) noexcept {
  if (needle.empty()) return true;
  if (needle.size() > text.size()) return false;
  for (std::size_t start = 0; start + needle.size() <= text.size(); ++start) {
    bool match = true;
    for (std::size_t i = 0; i < needle.size(); ++i) {
      if (foldAscii(text[start + i]) != foldAscii(needle[i])) {
        match = false;
        break;
      }
    }
    if (match) return true;
  }
  return false;
}

} // namespace

CreativeInventory::CreativeInventory(
    const BlockRegistry& blocks,
    CreativeInventoryUnlockState unlocks,
    std::size_t rowsPerPage)
    : rowsPerPage_(std::clamp<std::size_t>(rowsPerPage, 1, MaximumRowsPerPage)) {
  rebuild(blocks, unlocks);
}

void CreativeInventory::rebuild(
    const BlockRegistry& blocks,
    const CreativeInventoryUnlockState& unlocks) {
  if (blocks.size() != static_cast<std::size_t>(BlockCount)) {
    throw std::logic_error("BlockRegistry and append-only BlockCount are out of sync");
  }
  if (blocks.size() > static_cast<std::size_t>(std::numeric_limits<BlockId>::max())) {
    throw std::overflow_error("creative inventory exceeds BlockId range");
  }

  entries_.clear();
  entries_.reserve(blocks.size() >= 2 ? blocks.size() - 2 : 0);
  for (std::size_t numericId = 0; numericId < blocks.size(); ++numericId) {
    const auto block = static_cast<BlockId>(numericId);
    const auto& definition = blocks.get(block);
    if (definition.id != block) {
      throw std::logic_error("BlockRegistry order no longer matches persisted BlockId values");
    }
    if (!placeable(block)) continue;

    CreativeInventoryEntry item;
    item.block = block;
    item.name = definition.name;
    item.category = categoryFor(block);
    if (isAdventureDecoration(block)) {
      item.unlocked = unlocks.unlockedDecorations.contains(block);
      if (!item.unlocked) {
        const auto reason = unlocks.lockReasons.find(block);
        item.lockReason = reason != unlocks.lockReasons.end() && !reason->second.empty()
            ? reason->second
            : unlocks.defaultLockReason;
        if (item.lockReason.empty()) item.lockReason = "Locked by journal progress";
      }
    }
    entries_.push_back(std::move(item));
  }

  // Numeric BlockId ordering is part of the save-format contract and remains
  // stable when new blocks are appended.
  std::sort(entries_.begin(), entries_.end(), [](const auto& left, const auto& right) {
    return left.block < right.block;
  });
  refilter();
}

void CreativeInventory::applyUnlockState(const CreativeInventoryUnlockState& unlocks) {
  const auto preferred = selectedBlock();
  for (auto& item : entries_) {
    if (!isAdventureDecoration(item.block)) {
      item.unlocked = true;
      item.lockReason.clear();
      continue;
    }
    item.unlocked = unlocks.unlockedDecorations.contains(item.block);
    item.lockReason.clear();
    if (!item.unlocked) {
      const auto reason = unlocks.lockReasons.find(item.block);
      item.lockReason = reason != unlocks.lockReasons.end() && !reason->second.empty()
          ? reason->second
          : unlocks.defaultLockReason;
      if (item.lockReason.empty()) item.lockReason = "Locked by journal progress";
    }
  }
  refilter(preferred);
}

const CreativeInventoryEntry* CreativeInventory::entry(BlockId block) const noexcept {
  const auto found = std::lower_bound(
      entries_.begin(), entries_.end(), block,
      [](const CreativeInventoryEntry& item, BlockId id) { return item.block < id; });
  return found != entries_.end() && found->block == block ? &*found : nullptr;
}

void CreativeInventory::setCategory(CreativeInventoryCategory category) {
  const auto preferred = selectedBlock();
  category_ = category;
  refilter(preferred);
}

void CreativeInventory::setSearch(std::string_view search) {
  const auto preferred = selectedBlock();
  search_.assign(search);
  refilter(preferred);
}

void CreativeInventory::clearSearch() {
  setSearch({});
}

void CreativeInventory::refilter(std::optional<BlockId> preferredBlock) {
  filteredEntries_.clear();
  filteredEntries_.reserve(entries_.size());
  for (std::size_t i = 0; i < entries_.size(); ++i) {
    const auto& item = entries_[i];
    const bool categoryMatches = category_ == CreativeInventoryCategory::All ||
                                 item.category == category_;
    if (categoryMatches && containsAsciiCaseInsensitive(item.name, search_)) {
      filteredEntries_.push_back(i);
    }
  }

  selectedVisibleIndex_ = NoSelection;
  if (preferredBlock) {
    const auto found = std::find_if(
        filteredEntries_.begin(), filteredEntries_.end(),
        [&](std::size_t index) { return entries_[index].block == *preferredBlock; });
    if (found != filteredEntries_.end()) {
      selectedVisibleIndex_ = static_cast<std::size_t>(
          std::distance(filteredEntries_.begin(), found));
    }
  }
  if (selectedVisibleIndex_ == NoSelection && !filteredEntries_.empty()) {
    selectedVisibleIndex_ = 0;
  }
  updatePageFromSelection();
}

std::size_t CreativeInventory::pageCount() const noexcept {
  if (filteredEntries_.empty()) return 0;
  return (filteredEntries_.size() + pageCapacity() - 1) / pageCapacity();
}

std::span<const std::size_t> CreativeInventory::pageEntryIndices() const noexcept {
  if (filteredEntries_.empty()) return {};
  const std::size_t start = page_ * pageCapacity();
  if (start >= filteredEntries_.size()) return {};
  const std::size_t count = std::min(pageCapacity(), filteredEntries_.size() - start);
  return std::span<const std::size_t>(filteredEntries_).subspan(start, count);
}

const CreativeInventoryEntry* CreativeInventory::pageEntry(std::size_t cell) const noexcept {
  const auto indices = pageEntryIndices();
  return cell < indices.size() ? &entries_[indices[cell]] : nullptr;
}

const CreativeInventoryEntry* CreativeInventory::selectedEntry() const noexcept {
  if (selectedVisibleIndex_ >= filteredEntries_.size()) return nullptr;
  return &entries_[filteredEntries_[selectedVisibleIndex_]];
}

std::optional<BlockId> CreativeInventory::selectedBlock() const noexcept {
  const auto* selected = selectedEntry();
  return selected ? std::optional<BlockId>(selected->block) : std::nullopt;
}

std::optional<std::size_t> CreativeInventory::selectedVisibleIndex() const noexcept {
  return selectedVisibleIndex_ < filteredEntries_.size()
      ? std::optional<std::size_t>(selectedVisibleIndex_)
      : std::nullopt;
}

std::optional<std::size_t> CreativeInventory::selectedPageCell() const noexcept {
  if (selectedVisibleIndex_ >= filteredEntries_.size()) return std::nullopt;
  return selectedVisibleIndex_ - page_ * pageCapacity();
}

bool CreativeInventory::selectVisibleIndex(std::size_t index) noexcept {
  if (index >= filteredEntries_.size()) return false;
  selectedVisibleIndex_ = index;
  updatePageFromSelection();
  return true;
}

bool CreativeInventory::selectPageCell(std::size_t column, std::size_t row) noexcept {
  if (column >= Columns || row >= rowsPerPage_) return false;
  return selectVisibleIndex(page_ * pageCapacity() + row * Columns + column);
}

bool CreativeInventory::selectBlock(BlockId block) noexcept {
  for (std::size_t i = 0; i < filteredEntries_.size(); ++i) {
    if (entries_[filteredEntries_[i]].block == block) return selectVisibleIndex(i);
  }
  return false;
}

bool CreativeInventory::moveSelection(int columnDelta, int rowDelta) noexcept {
  if (selectedVisibleIndex_ >= filteredEntries_.size()) return false;
  const auto current = static_cast<long long>(selectedVisibleIndex_);
  const auto last = static_cast<long long>(filteredEntries_.size() - 1);
  const auto lastRow = last / static_cast<long long>(Columns);
  const auto currentRow = current / static_cast<long long>(Columns);
  const auto currentColumn = current % static_cast<long long>(Columns);
  const auto targetRow = std::clamp(
      currentRow + static_cast<long long>(rowDelta), 0LL, lastRow);
  const auto targetColumn = std::clamp(
      currentColumn + static_cast<long long>(columnDelta),
      0LL, static_cast<long long>(Columns - 1));
  const auto target = std::min(last, targetRow * static_cast<long long>(Columns) + targetColumn);
  return selectVisibleIndex(static_cast<std::size_t>(target));
}

bool CreativeInventory::setPage(std::size_t page) noexcept {
  if (page >= pageCount()) return false;
  page_ = page;
  selectedVisibleIndex_ = page * pageCapacity();
  return true;
}

bool CreativeInventory::nextPage() noexcept {
  return page_ + 1 < pageCount() && setPage(page_ + 1);
}

bool CreativeInventory::previousPage() noexcept {
  return page_ > 0 && setPage(page_ - 1);
}

void CreativeInventory::updatePageFromSelection() noexcept {
  page_ = selectedVisibleIndex_ < filteredEntries_.size()
      ? selectedVisibleIndex_ / pageCapacity()
      : 0;
}

bool CreativeInventory::assignSelectedToCurrentSlot(HotbarState& hotbar) const noexcept {
  const auto* selected = selectedEntry();
  return selected && selected->unlocked && hotbar.assign(selected->block);
}

bool CreativeInventory::assignSelectedToSlot(
    HotbarState& hotbar, std::size_t slot) const noexcept {
  const auto* selected = selectedEntry();
  return selected && selected->unlocked && hotbar.assignToSlot(slot, selected->block);
}

bool CreativeInventory::middlePick(BlockId block, HotbarState& hotbar) noexcept {
  const auto* item = entry(block);
  if (!item || !item->unlocked || !hotbar.pick(block)) return false;
  // Keep an active category/search intact. If the picked block is visible, the
  // grid follows it; otherwise only the hotbar changes.
  selectBlock(block);
  return true;
}

} // namespace koa
