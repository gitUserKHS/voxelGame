#pragma once

#include <cstdint>
#include <string>
#include <string_view>

namespace koa::app {

enum class ScreenId : std::uint8_t {
  Title,
  WorldSelect,
  WorldCreate,
  Loading,
  Playing,
  Pause,
  Journal,
  Palette,
  PhotoMode,
  Settings,
  Credits,
  Saving,
  Error,
};

enum class SaveDestination : std::uint8_t {
  ReturnToGame,
  Title,
  Exit,
};

enum class PauseMenuItem : std::uint8_t {
  Resume,
  Settings,
  ReturnToTitle,
  SaveAndQuit,
};

// Owns only top-level application flow. Rendering, world lifetime, and save
// jobs stay in their respective systems; callers report their completion here.
class GameApp {
public:
  ScreenId screen() const noexcept { return screen_; }
  ScreenId returnScreen() const noexcept { return returnScreen_; }
  const std::string& activeWorldId() const noexcept { return activeWorldId_; }
  const std::string& pendingWorldId() const noexcept { return pendingWorldId_; }
  const std::string& errorMessage() const noexcept { return errorMessage_; }
  bool hasActiveWorld() const noexcept { return !activeWorldId_.empty(); }
  bool exitRequested() const noexcept { return exitRequested_; }
  PauseMenuItem pauseMenuSelection() const noexcept { return pauseMenuSelection_; }
  SaveDestination saveDestination() const noexcept { return saveDestination_; }

  bool navigate(ScreenId target) noexcept;
  bool back() noexcept;

  // Pause-menu input is intentionally modeled here rather than in the renderer.
  // Selection changes are accepted only while Pause is active. Confirming a
  // save action enters Saving; the caller owns the save job and reports its
  // completion through completeSave().
  bool selectPreviousPauseItem() noexcept;
  bool selectNextPauseItem() noexcept;
  bool confirmPauseSelection() noexcept;

  bool beginWorldLoad(std::string worldId);
  bool completeWorldLoad() noexcept;
  bool cancelWorldLoad() noexcept;

  bool beginSave(SaveDestination destination) noexcept;
  bool completeSave() noexcept;
  void fail(std::string message, ScreenId recoveryScreen) noexcept;
  bool recoverFromError() noexcept;

  void abandonWorld() noexcept;
  void requestExit() noexcept { exitRequested_ = true; }
  void clearExitRequest() noexcept { exitRequested_ = false; }

  bool simulationPaused() const noexcept;
  bool acceptsWorldInput() const noexcept { return screen_ == ScreenId::Playing; }

  static bool isValidWorldId(std::string_view worldId) noexcept;
  static bool canTransition(ScreenId from, ScreenId to, bool hasActiveWorld) noexcept;

private:
  ScreenId screen_{ScreenId::Title};
  ScreenId returnScreen_{ScreenId::Title};
  ScreenId errorRecoveryScreen_{ScreenId::Title};
  ScreenId loadingOriginScreen_{ScreenId::Title};
  ScreenId saveOriginScreen_{ScreenId::Playing};
  SaveDestination saveDestination_{SaveDestination::ReturnToGame};
  PauseMenuItem pauseMenuSelection_{PauseMenuItem::Resume};
  std::string activeWorldId_;
  std::string pendingWorldId_;
  std::string errorMessage_;
  bool exitRequested_{};
};

} // namespace koa::app
