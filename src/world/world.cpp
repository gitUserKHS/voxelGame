#include "koa/world/world.hpp"
#include <algorithm>
#include <cmath>
#include <limits>
#include <mutex>

namespace koa {

World::World(std::unique_ptr<IWorldGenerator> generator, std::shared_ptr<IChunkStorage> storage)
    : generator_(std::move(generator)), storage_(std::move(storage)) {}

std::shared_ptr<Section> World::ensureSection(SectionCoord coord) {
  {
    std::shared_lock lock(mutex_);
    if (auto it = sections_.find(coord); it != sections_.end()) return it->second;
  }
  std::shared_ptr<Section> generated;
  if (storage_) {
    try {
      if (auto loaded = storage_->loadNow(coord)) generated = std::move(*loaded);
    } catch (...) {
      // A missing, corrupt, or temporarily unreadable save must not prevent
      // deterministic terrain generation from keeping the world playable.
    }
  }
  if (!generated) generated = generator_->generate(coord);
  std::unique_lock lock(mutex_);
  auto [it, inserted] = sections_.try_emplace(coord, generated);
  return inserted ? generated : it->second;
}

std::shared_ptr<Section> World::snapshotSection(SectionCoord coord) {
  ensureSection(coord);
  std::shared_lock lock(mutex_);
  auto it = sections_.find(coord);
  if (it == sections_.end()) return nullptr;
  return std::make_shared<Section>(*it->second);
}

std::optional<std::uint64_t> World::revisionOf(SectionCoord coord) const {
  std::shared_lock lock(mutex_);
  auto it = sections_.find(coord);
  if (it == sections_.end()) return std::nullopt;
  return it->second->revision;
}

bool World::markSaved(SectionCoord coord, std::uint64_t revision) {
  std::unique_lock lock(mutex_);
  auto it = sections_.find(coord);
  if (it == sections_.end() || it->second->revision != revision || it->second->state != SectionState::Dirty) return false;
  it->second->state = SectionState::CpuReady;
  return true;
}

void World::insert(std::shared_ptr<Section> section) {
  std::unique_lock lock(mutex_);
  sections_[section->coord] = std::move(section);
}

BlockId World::getBlock(int x, int y, int z, bool generate) {
  if (y < kWorldMinY || y > kWorldMaxY) return Air;
  const SectionCoord coord{floorDiv(x, kSectionSize), floorDiv(y, kSectionSize), floorDiv(z, kSectionSize)};
  std::shared_ptr<Section> section;
  {
    std::shared_lock lock(mutex_);
    if (auto it = sections_.find(coord); it != sections_.end()) section = it->second;
  }
  if (!section && generate) section = ensureSection(coord);
  return section ? section->get(positiveMod(x, kSectionSize), positiveMod(y, kSectionSize), positiveMod(z, kSectionSize)) : Air;
}

bool World::setBlock(int x, int y, int z, BlockId id) {
  if (y < kWorldMinY || y > kWorldMaxY || id >= BlockCount) return false;
  auto section = ensureSection({floorDiv(x, kSectionSize), floorDiv(y, kSectionSize), floorDiv(z, kSectionSize)});
  std::unique_lock lock(mutex_);
  const int localX = positiveMod(x, kSectionSize);
  const int localY = positiveMod(y, kSectionSize);
  const int localZ = positiveMod(z, kSectionSize);
  if (section->get(localX, localY, localZ) == id) return false;
  section->set(localX, localY, localZ, id);
  section->state = SectionState::Dirty;
  ++section->revision;
  return true;
}

BlockBatchResult World::applyBlockBatch(std::span<const BlockEdit> edits) {
  BlockBatchResult result;
  if (edits.empty()) return result;
  if (edits.size() > MaxBatchChanges) {
    result.status = BlockBatchStatus::TooManyChanges;
    return result;
  }

  std::unordered_set<IVec3, IVec3Hash> positions;
  std::unordered_set<SectionCoord, SectionCoordHash> sectionCoords;
  positions.reserve(edits.size());
  sectionCoords.reserve(std::min(edits.size(), MaxBatchSections));
  for (const auto& edit : edits) {
    if (edit.position.y < kWorldMinY || edit.position.y > kWorldMaxY) {
      result.status = BlockBatchStatus::InvalidCoordinate;
      return result;
    }
    if (edit.expected >= BlockCount || edit.replacement >= BlockCount) {
      result.status = BlockBatchStatus::InvalidBlock;
      return result;
    }
    if (!positions.insert(edit.position).second) {
      result.status = BlockBatchStatus::DuplicatePosition;
      return result;
    }
    sectionCoords.insert({floorDiv(edit.position.x, kSectionSize),
                          floorDiv(edit.position.y, kSectionSize),
                          floorDiv(edit.position.z, kSectionSize)});
    if (sectionCoords.size() > MaxBatchSections) {
      result.status = BlockBatchStatus::TooManySections;
      return result;
    }
  }

  // Finish all potentially throwing storage/generator work before acquiring
  // the commit lock. A load failure therefore cannot leave a partial edit.
  // Keep a strong reference to every section through validation and commit.
  // Without this, a concurrent streaming cleanup could evict a clean section
  // after ensureSection() and before the expected-value check below. That was
  // safe in the sense that it rejected the batch, but made large edits
  // needlessly flaky while flying through an unload boundary.
  std::vector<std::shared_ptr<Section>> commitSections;
  commitSections.reserve(sectionCoords.size());
  for (const auto& coord : sectionCoords) commitSections.push_back(ensureSection(coord));

  std::unique_lock lock(mutex_);
  for (const auto& edit : edits) {
    const SectionCoord coord{floorDiv(edit.position.x, kSectionSize),
                             floorDiv(edit.position.y, kSectionSize),
                             floorDiv(edit.position.z, kSectionSize)};
    const auto it = sections_.find(coord);
    if (it == sections_.end() ||
        it->second->get(positiveMod(edit.position.x, kSectionSize),
                        positiveMod(edit.position.y, kSectionSize),
                        positiveMod(edit.position.z, kSectionSize)) != edit.expected) {
      result.status = BlockBatchStatus::ExpectedMismatch;
      return result;
    }
  }

  std::unordered_set<SectionCoord, SectionCoordHash> changedSections;
  changedSections.reserve(sectionCoords.size());
  for (const auto& edit : edits) {
    if (edit.expected == edit.replacement) continue;
    const SectionCoord coord{floorDiv(edit.position.x, kSectionSize),
                             floorDiv(edit.position.y, kSectionSize),
                             floorDiv(edit.position.z, kSectionSize)};
    auto& section = sections_.at(coord);
    section->set(positiveMod(edit.position.x, kSectionSize),
                 positiveMod(edit.position.y, kSectionSize),
                 positiveMod(edit.position.z, kSectionSize), edit.replacement);
    changedSections.insert(coord);
    ++result.changedBlocks;
  }

  if (changedSections.empty()) return result;
  result.revisions.reserve(changedSections.size());
  for (const auto& coord : changedSections) {
    auto& section = sections_.at(coord);
    const std::uint64_t before = section->revision;
    section->state = SectionState::Dirty;
    ++section->revision;
    result.revisions.push_back({coord, before, section->revision});
  }
  std::sort(result.revisions.begin(), result.revisions.end(), [](const auto& a, const auto& b) {
    if (a.coord.x != b.coord.x) return a.coord.x < b.coord.x;
    if (a.coord.y != b.coord.y) return a.coord.y < b.coord.y;
    return a.coord.z < b.coord.z;
  });
  result.status = BlockBatchStatus::Applied;
  return result;
}

std::optional<RaycastHit> World::raycast(DVec3 o, DVec3 d, double maxDistance) {
  return raycast(o, d, maxDistance, RaycastMode::SolidOnly);
}

std::optional<RaycastHit> World::raycast(DVec3 o, DVec3 d, double maxDistance, RaycastMode mode) {
  const double length = std::sqrt(d.x*d.x + d.y*d.y + d.z*d.z);
  if (length < 1e-9 || maxDistance <= 0.0) return std::nullopt;
  d = {d.x / length, d.y / length, d.z / length};
  IVec3 cell{static_cast<int>(std::floor(o.x)), static_cast<int>(std::floor(o.y)), static_cast<int>(std::floor(o.z))};
  IVec3 previous = cell;
  const IVec3 step{d.x >= 0 ? 1 : -1, d.y >= 0 ? 1 : -1, d.z >= 0 ? 1 : -1};
  auto firstT = [](double pos, double dir, int cellPos, int s) {
    if (std::abs(dir) < 1e-12) return std::numeric_limits<double>::infinity();
    const double boundary = static_cast<double>(cellPos + (s > 0 ? 1 : 0));
    return (boundary - pos) / dir;
  };
  DVec3 tMax{firstT(o.x,d.x,cell.x,step.x), firstT(o.y,d.y,cell.y,step.y), firstT(o.z,d.z,cell.z,step.z)};
  const DVec3 tDelta{d.x == 0 ? std::numeric_limits<double>::infinity() : std::abs(1.0/d.x),
                     d.y == 0 ? std::numeric_limits<double>::infinity() : std::abs(1.0/d.y),
                     d.z == 0 ? std::numeric_limits<double>::infinity() : std::abs(1.0/d.z)};
  double distance = 0.0;
  while (distance <= maxDistance) {
    const BlockId block = getBlock(cell.x, cell.y, cell.z);
    const bool hitBlock = block != Air && (mode == RaycastMode::AnyNonAir || block != Water);
    if (hitBlock) return RaycastHit{cell, previous, block, distance};
    previous = cell;
    if (tMax.x <= tMax.y && tMax.x <= tMax.z) { distance=tMax.x; tMax.x+=tDelta.x; cell.x+=step.x; }
    else if (tMax.y <= tMax.z) { distance=tMax.y; tMax.y+=tDelta.y; cell.y+=step.y; }
    else { distance=tMax.z; tMax.z+=tDelta.z; cell.z+=step.z; }
  }
  return std::nullopt;
}

std::vector<std::shared_ptr<Section>> World::dirtySections() const {
  std::vector<std::shared_ptr<Section>> result;
  std::shared_lock lock(mutex_);
  for (const auto& [_, section] : sections_) if (section->state == SectionState::Dirty) result.push_back(section);
  return result;
}

std::vector<std::shared_ptr<Section>> World::dirtySectionSnapshots(std::size_t maxCount, const std::unordered_set<SectionCoord, SectionCoordHash>& skip) const {
  std::vector<std::shared_ptr<Section>> result;
  result.reserve(std::min<std::size_t>(maxCount, 32));
  std::shared_lock lock(mutex_);
  for (const auto& [coord, section] : sections_) {
    if (result.size() >= maxCount) break;
    if (section->state != SectionState::Dirty || skip.contains(coord)) continue;
    result.push_back(std::make_shared<Section>(*section));
  }
  return result;
}

std::size_t World::unloadCleanSectionsExcept(
    const std::unordered_set<SectionCoord, SectionCoordHash>& retained,
    std::size_t maxCount) {
  if (maxCount == 0) return 0;
  std::size_t unloaded = 0;
  std::unique_lock lock(mutex_);
  for (auto it = sections_.begin(); it != sections_.end() && unloaded < maxCount;) {
    const auto& section = it->second;
    const bool clean = section->state == SectionState::CpuReady || section->state == SectionState::GpuReady;
    if (retained.contains(it->first) || !clean || section.use_count() != 1) {
      ++it;
      continue;
    }
    it = sections_.erase(it);
    ++unloaded;
  }
  return unloaded;
}

std::size_t World::loadedSectionCount() const {
  std::shared_lock lock(mutex_);
  return sections_.size();
}

} // namespace koa
