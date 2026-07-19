#pragma once

#include "koa/game/builder.hpp"
#include "koa/world/terrain_generator.hpp"
#include <array>
#include <cstddef>
#include <cstdint>
#include <functional>
#include <optional>
#include <span>
#include <string>
#include <string_view>
#include <unordered_map>
#include <unordered_set>
#include <vector>

namespace koa {

constexpr std::size_t kAdventureLandmarkCount = 12;
constexpr std::size_t kAdventureChallengeCount = 12;
constexpr std::size_t kBiomeCount = 8;
constexpr std::size_t kMaximumJournalPhotos = 100;

struct BlockBounds {
  IVec3 minimum{};
  IVec3 maximum{};

  bool valid() const noexcept;
  bool contains(IVec3 position) const noexcept;
};

enum class LandmarkKind : std::uint8_t {
  DawnShrine,
  MoonWell,
  SkyArch,
  RuinedObservatory,
  ElderTreeSanctuary,
  CrystalGrotto,
  Count
};

std::string_view landmarkKindId(LandmarkKind kind) noexcept;

struct LandmarkRecord {
  std::string id;
  LandmarkKind kind{LandmarkKind::DawnShrine};
  IVec3 anchor{};
  BlockBounds buildZone{};
  double discoveryRadius{28.0};
};

class LandmarkManifest {
public:
  std::uint64_t seed{};
  IVec3 spawn{};
  std::vector<LandmarkRecord> landmarks;

  bool valid() const noexcept;
  std::vector<std::byte> serialize() const;
  static std::optional<LandmarkManifest> deserialize(std::span<const std::byte> bytes);
};

class LandmarkPlanner {
public:
  using SurfaceHeight = std::function<int(int, int)>;

  static LandmarkManifest plan(std::uint64_t seed, IVec3 spawn,
                               const SurfaceHeight& surfaceHeight);
  static LandmarkManifest plan(std::uint64_t seed, IVec3 spawn,
                               const TerrainGenerator& terrain);
};

// The terrain generator integration calls this only for newly generated
// sections. Loaded region sections must bypass it, preserving existing edits.
class LandmarkTemplateLibrary {
public:
  static void applyToSection(const LandmarkManifest& manifest, Section& section);
};

struct PhotoRecord {
  std::string relativePath;
  std::string thumbnailPath;
  DVec3 position{};
  double worldTicks{};
  Biome biome{Biome::Plains};
  std::string landmarkId;
  double distanceFromHome{};
  bool nearBeacon{};
};

class JournalState {
public:
  bool discoverBiome(Biome biome) noexcept;
  bool discoverLandmark(std::string_view id, LandmarkKind kind);
  bool isLandmarkDiscovered(std::string_view id) const;
  void addTravelDistance(double blocks) noexcept;
  void recordBuild(BuildTool tool, std::size_t placedBlocksInBuildZone,
                   std::span<const BlockId> usedBlocks);
  bool recordPhoto(PhotoRecord photo);
  void setTutorialStep(std::uint8_t step) noexcept;

  std::size_t discoveredBiomeCount() const noexcept;
  std::size_t discoveredLandmarkCount() const noexcept { return landmarks_.size(); }
  std::size_t discoveredLandmarkKindCount() const noexcept;
  double travelDistance() const noexcept { return travelDistance_; }
  std::uint64_t buildZoneBlockCount() const noexcept { return buildZoneBlockCount_; }
  std::size_t distinctBuildBlockCount() const noexcept { return buildBlocks_.size(); }
  std::uint32_t buildOperationCount() const noexcept { return buildOperationCount_; }
  bool usedTool(BuildTool tool) const noexcept;
  bool hasGoldenHourLandmarkPhoto() const noexcept;
  std::size_t photographedBiomeCount() const noexcept;
  bool hasHomePhoto() const noexcept;
  bool hasFarPhoto() const noexcept;
  std::uint8_t tutorialStep() const noexcept { return tutorialStep_; }
  const std::vector<PhotoRecord>& photos() const noexcept { return photos_; }

  bool completeChallenge(std::string_view id);
  bool unlockContent(std::string_view id);
  bool challengeCompleted(std::string_view id) const;
  bool contentUnlocked(std::string_view id) const;

  std::vector<std::byte> serialize() const;
  static std::optional<JournalState> deserialize(std::span<const std::byte> bytes);

private:
  friend class ChallengeEngine;
  std::uint8_t biomeMask_{};
  std::unordered_map<std::string, LandmarkKind> landmarks_;
  double travelDistance_{};
  std::uint64_t buildZoneBlockCount_{};
  std::unordered_set<BlockId> buildBlocks_;
  std::uint8_t toolMask_{};
  std::uint32_t buildOperationCount_{};
  std::uint8_t tutorialStep_{};
  std::vector<PhotoRecord> photos_;
  std::unordered_set<std::string> completedChallenges_;
  std::unordered_set<std::string> unlockedContent_;
};

class LandmarkDiscoveryTracker {
public:
  using ExactGpuSectionVisible = std::function<bool(SectionCoord)>;

  std::vector<std::string> update(
      const LandmarkManifest& manifest, const JournalState& journal,
      DVec3 playerPosition, double deltaSeconds,
      const ExactGpuSectionVisible& exactGpuSectionVisible);
  void reset() noexcept { dwellSeconds_.clear(); announced_.clear(); }

private:
  std::unordered_map<std::string, double> dwellSeconds_;
  std::unordered_set<std::string> announced_;
};

struct ChallengeDefinition {
  std::string_view id;
  std::string_view rewardContentId;
  BlockId rewardBlock{};
};

struct ChallengeUpdate {
  std::vector<std::string> completed;
  std::vector<std::string> unlocked;
};

class ChallengeEngine {
public:
  static std::span<const ChallengeDefinition, kAdventureChallengeCount> definitions() noexcept;
  static ChallengeUpdate evaluate(JournalState& journal);
  static bool isBlockUnlocked(const JournalState& journal, BlockId block) noexcept;
};

struct BuildRequirement {
  std::size_t minimumBlocks{};
  std::size_t minimumDistinctBlocks{};
  int minimumHeightSpan{};
  bool requireConnected{};
  bool requireAnchorTouch{};
  bool requireLight{};
  IVec3 anchor{};
};

struct BuildValidationResult {
  std::size_t blockCount{};
  std::size_t distinctBlocks{};
  int heightSpan{};
  bool connected{};
  bool touchesAnchor{};
  bool hasLight{};
  bool passed{};
};

class BuildChallengeValidator {
public:
  static BuildValidationResult validate(
      World& world, const BlockRegistry& blocks, const BlockBounds& zone,
      const BuildRequirement& requirement);
};

} // namespace koa
