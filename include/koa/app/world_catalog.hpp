#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

namespace koa::app {

inline constexpr std::size_t kMaxWorlds = 16;
inline constexpr std::size_t kMaxWorldNameCodepoints = 32;
inline constexpr std::size_t kMaxContentIdBytes = 48;
inline constexpr std::uint64_t kNaturalV2ClassicSeed = 0xC0C0A20260214ULL;
inline constexpr std::string_view kWorldMetadataFileName = "world.dat";
inline constexpr std::string_view kSessionStateFileName = "session.dat";

enum class WorldPreset : std::uint8_t { Balanced, Highlands, Archipelago };

struct WorldMetadata {
  std::string id;
  std::string name;
  std::string generatorId{"adventure-v1"};
  std::string presetId{"balanced"};
  std::uint64_t seed{};
  std::int64_t createdUnixSeconds{};
  std::int64_t lastPlayedUnixSeconds{};
  std::uint64_t totalPlaySeconds{};

  bool operator==(const WorldMetadata&) const = default;
  bool classic() const noexcept { return generatorId == "natural-v2"; }
};

struct SessionState {
  double playerX{};
  double playerY{128.0};
  double playerZ{};
  double yaw{};
  double pitch{};
  double worldTicks{1000.0};
  bool worldTimePaused{};
  std::array<std::uint16_t, 9> hotbar{1, 3, 2, 4, 5, 10, 11, 14, 25};
  std::uint8_t selectedHotbarSlot{};
  bool beaconSet{};
  double beaconX{};
  double beaconY{128.0};
  double beaconZ{};
  std::uint8_t tutorialStep{};
  bool tutorialSkipped{};
  std::uint8_t weatherState{};
  double weatherProgress{};
  double wetness{};
  std::string trackedObjectiveId;
  std::uint64_t playSeconds{};
  // Appended to the session payload in 2026-07. Older payloads omit this byte
  // and load as flying to preserve the original creative-mode behavior.
  bool flying{true};

  bool operator==(const SessionState&) const = default;
};

enum class CatalogErrorCode : std::uint8_t {
  None,
  InvalidName,
  InvalidPreset,
  LimitReached,
  InvalidWorldId,
  NotFound,
  CorruptState,
  IoFailure,
};

struct CatalogError {
  CatalogErrorCode code{CatalogErrorCode::None};
  std::string message;
  explicit operator bool() const noexcept { return code != CatalogErrorCode::None; }
};

struct CatalogSnapshot {
  std::vector<WorldMetadata> worlds;
  std::vector<std::string> warnings;
};

struct CreateWorldRequest {
  std::string name;
  std::string seedText;
  WorldPreset preset{WorldPreset::Balanced};
};

struct CreateWorldResult {
  std::optional<WorldMetadata> world;
  CatalogError error;
  explicit operator bool() const noexcept { return world.has_value(); }
};

bool isValidWorldId(std::string_view id) noexcept;
bool isValidContentId(std::string_view id) noexcept;
bool isValidWorldName(std::string_view name) noexcept;
std::string sanitizeWorldName(std::string_view name);
std::string_view presetId(WorldPreset preset) noexcept;

std::uint64_t fnv1a64(std::string_view text) noexcept;
std::uint64_t splitMix64(std::uint64_t value) noexcept;
std::uint64_t deriveWorldSeed(std::string_view seedText, std::uint64_t emptySeedEntropy) noexcept;

WorldMetadata sanitizeWorldMetadata(WorldMetadata metadata);
SessionState sanitizeSessionState(SessionState session) noexcept;

bool saveWorldMetadata(const std::filesystem::path& path, const WorldMetadata& metadata);
std::optional<WorldMetadata> loadWorldMetadata(const std::filesystem::path& path,
                                               bool* recoveredFromBackup = nullptr);
bool saveSessionState(const std::filesystem::path& path, const SessionState& session);
std::optional<SessionState> loadSessionState(const std::filesystem::path& path,
                                             bool* recoveredFromBackup = nullptr);

class WorldCatalog {
public:
  explicit WorldCatalog(std::filesystem::path worldsRoot);

  const std::filesystem::path& root() const noexcept { return root_; }
  std::filesystem::path worldDirectory(std::string_view worldId) const;
  CatalogSnapshot refresh(bool adoptNaturalV2 = true);
  CreateWorldResult createWorld(const CreateWorldRequest& request,
                                std::optional<std::uint64_t> entropy = std::nullopt);
  bool updateMetadata(const WorldMetadata& metadata, CatalogError* error = nullptr);
  std::optional<SessionState> loadSession(std::string_view worldId,
                                          bool* recoveredFromBackup = nullptr) const;
  bool saveSession(std::string_view worldId, const SessionState& session,
                   CatalogError* error = nullptr) const;

private:
  bool adoptClassicWorld(CatalogSnapshot& snapshot);
  std::string makeWorldId(std::string_view name, std::uint64_t seed,
                          std::uint64_t entropy) const;

  std::filesystem::path root_;
};

} // namespace koa::app
