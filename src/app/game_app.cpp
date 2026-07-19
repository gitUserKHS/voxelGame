#include "koa/app/game_app.hpp"

#include <algorithm>
#include <utility>

namespace koa::app {
namespace {

bool isWorldOverlay(ScreenId screen) noexcept {
  return screen == ScreenId::Pause || screen == ScreenId::Journal ||
         screen == ScreenId::Palette || screen == ScreenId::PhotoMode;
}

bool isWorldScreen(ScreenId screen) noexcept {
  return screen == ScreenId::Playing || isWorldOverlay(screen);
}

constexpr std::uint8_t kPauseMenuItemCount = 4;

PauseMenuItem offsetPauseMenuItem(PauseMenuItem item, int offset) noexcept {
  const auto current = static_cast<int>(item);
  const auto count = static_cast<int>(kPauseMenuItemCount);
  return static_cast<PauseMenuItem>((current + offset + count) % count);
}

} // namespace

bool GameApp::isValidWorldId(std::string_view worldId) noexcept {
  if (worldId.empty() || worldId.size() > 48) return false;
  return std::all_of(worldId.begin(), worldId.end(), [](char value) {
    const auto c = static_cast<unsigned char>(value);
    return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') ||
           (c >= '0' && c <= '9') || c == '-' || c == '_';
  });
}

bool GameApp::canTransition(ScreenId from, ScreenId to, bool hasActiveWorld) noexcept {
  if (from == to) return true;
  switch (from) {
    case ScreenId::Title:
      return to == ScreenId::WorldSelect || to == ScreenId::Settings ||
             to == ScreenId::Credits || to == ScreenId::Loading || to == ScreenId::Error;
    case ScreenId::WorldSelect:
      return to == ScreenId::Title || to == ScreenId::WorldCreate ||
             to == ScreenId::Loading || to == ScreenId::Settings || to == ScreenId::Error;
    case ScreenId::WorldCreate:
      return to == ScreenId::WorldSelect || to == ScreenId::Loading || to == ScreenId::Error;
    case ScreenId::Loading:
      return to == ScreenId::Playing || to == ScreenId::Title ||
             to == ScreenId::WorldSelect || to == ScreenId::WorldCreate ||
             to == ScreenId::Error;
    case ScreenId::Playing:
      return hasActiveWorld && (to == ScreenId::Pause || to == ScreenId::Journal ||
             to == ScreenId::Palette || to == ScreenId::PhotoMode ||
             to == ScreenId::Settings || to == ScreenId::Saving || to == ScreenId::Error);
    case ScreenId::Pause:
      return hasActiveWorld && (to == ScreenId::Playing || to == ScreenId::Settings ||
             to == ScreenId::Saving || to == ScreenId::Error);
    case ScreenId::Journal:
    case ScreenId::Palette:
    case ScreenId::PhotoMode:
      return hasActiveWorld && (to == ScreenId::Playing || to == ScreenId::Pause ||
             to == ScreenId::Settings || to == ScreenId::Saving || to == ScreenId::Error);
    case ScreenId::Settings:
      return to == ScreenId::Title || to == ScreenId::WorldSelect ||
             (hasActiveWorld && isWorldScreen(to));
    case ScreenId::Credits:
      return to == ScreenId::Title;
    case ScreenId::Saving:
      return to == ScreenId::Playing || to == ScreenId::Title || to == ScreenId::Error;
    case ScreenId::Error:
      return to == ScreenId::Title || to == ScreenId::WorldSelect ||
             (hasActiveWorld && (to == ScreenId::Playing || to == ScreenId::Pause));
  }
  return false;
}

bool GameApp::navigate(ScreenId target) noexcept {
  if (target == screen_) return true;
  if (!canTransition(screen_, target, hasActiveWorld())) return false;
  const auto source = screen_;
  if (target == ScreenId::Settings) returnScreen_ = screen_;
  screen_ = target;
  if (source == ScreenId::Playing && target == ScreenId::Pause) {
    pauseMenuSelection_ = PauseMenuItem::Resume;
  }
  return true;
}

bool GameApp::back() noexcept {
  switch (screen_) {
    case ScreenId::WorldSelect: return navigate(ScreenId::Title);
    case ScreenId::WorldCreate: return navigate(ScreenId::WorldSelect);
    case ScreenId::Playing: return navigate(ScreenId::Pause);
    case ScreenId::Pause:
    case ScreenId::Journal:
    case ScreenId::Palette:
    case ScreenId::PhotoMode:
      return navigate(ScreenId::Playing);
    case ScreenId::Settings:
      return navigate(returnScreen_);
    case ScreenId::Credits:
      return navigate(ScreenId::Title);
    case ScreenId::Error:
      return recoverFromError();
    default:
      return false;
  }
}

bool GameApp::selectPreviousPauseItem() noexcept {
  if (screen_ != ScreenId::Pause) return false;
  pauseMenuSelection_ = offsetPauseMenuItem(pauseMenuSelection_, -1);
  return true;
}

bool GameApp::selectNextPauseItem() noexcept {
  if (screen_ != ScreenId::Pause) return false;
  pauseMenuSelection_ = offsetPauseMenuItem(pauseMenuSelection_, 1);
  return true;
}

bool GameApp::confirmPauseSelection() noexcept {
  if (screen_ != ScreenId::Pause) return false;
  switch (pauseMenuSelection_) {
    case PauseMenuItem::Resume:
      return navigate(ScreenId::Playing);
    case PauseMenuItem::Settings:
      return navigate(ScreenId::Settings);
    case PauseMenuItem::ReturnToTitle:
      return beginSave(SaveDestination::Title);
    case PauseMenuItem::SaveAndQuit:
      return beginSave(SaveDestination::Exit);
  }
  return false;
}

bool GameApp::beginWorldLoad(std::string worldId) {
  if (!isValidWorldId(worldId)) return false;
  if (screen_ != ScreenId::Title && screen_ != ScreenId::WorldSelect &&
      screen_ != ScreenId::WorldCreate) {
    return false;
  }
  if (!canTransition(screen_, ScreenId::Loading, hasActiveWorld())) return false;
  loadingOriginScreen_ = screen_;
  pendingWorldId_ = std::move(worldId);
  screen_ = ScreenId::Loading;
  errorMessage_.clear();
  return true;
}

bool GameApp::completeWorldLoad() noexcept {
  if (screen_ != ScreenId::Loading || pendingWorldId_.empty()) return false;
  activeWorldId_ = std::move(pendingWorldId_);
  pendingWorldId_.clear();
  screen_ = ScreenId::Playing;
  return true;
}

bool GameApp::cancelWorldLoad() noexcept {
  if (screen_ != ScreenId::Loading) return false;
  pendingWorldId_.clear();
  screen_ = loadingOriginScreen_;
  if (screen_ != ScreenId::Title && screen_ != ScreenId::WorldSelect &&
      screen_ != ScreenId::WorldCreate) {
    screen_ = ScreenId::WorldSelect;
  }
  return true;
}

bool GameApp::beginSave(SaveDestination destination) noexcept {
  if (!hasActiveWorld() || (!isWorldScreen(screen_) && screen_ != ScreenId::Settings)) return false;
  if (screen_ == ScreenId::Settings && !isWorldScreen(returnScreen_)) return false;
  saveOriginScreen_ = screen_ == ScreenId::Settings ? returnScreen_ : screen_;
  saveDestination_ = destination;
  screen_ = ScreenId::Saving;
  return true;
}

bool GameApp::completeSave() noexcept {
  if (screen_ != ScreenId::Saving) return false;
  switch (saveDestination_) {
    case SaveDestination::ReturnToGame:
      screen_ = isWorldScreen(saveOriginScreen_) ? saveOriginScreen_ : ScreenId::Playing;
      break;
    case SaveDestination::Title:
      abandonWorld();
      break;
    case SaveDestination::Exit:
      abandonWorld();
      exitRequested_ = true;
      break;
  }
  return true;
}

void GameApp::fail(std::string message, ScreenId recoveryScreen) noexcept {
  if (screen_ == ScreenId::Loading) pendingWorldId_.clear();
  if (recoveryScreen == ScreenId::Loading || recoveryScreen == ScreenId::Saving ||
      recoveryScreen == ScreenId::Settings || recoveryScreen == ScreenId::Error ||
      (isWorldScreen(recoveryScreen) && !hasActiveWorld())) {
    recoveryScreen = hasActiveWorld() ? ScreenId::Pause : ScreenId::Title;
  }
  errorMessage_ = std::move(message);
  errorRecoveryScreen_ = recoveryScreen;
  screen_ = ScreenId::Error;
}

bool GameApp::recoverFromError() noexcept {
  if (screen_ != ScreenId::Error ||
      !canTransition(ScreenId::Error, errorRecoveryScreen_, hasActiveWorld())) {
    return false;
  }
  screen_ = errorRecoveryScreen_;
  errorMessage_.clear();
  return true;
}

void GameApp::abandonWorld() noexcept {
  activeWorldId_.clear();
  pendingWorldId_.clear();
  errorMessage_.clear();
  returnScreen_ = ScreenId::Title;
  loadingOriginScreen_ = ScreenId::Title;
  saveOriginScreen_ = ScreenId::Playing;
  saveDestination_ = SaveDestination::ReturnToGame;
  pauseMenuSelection_ = PauseMenuItem::Resume;
  screen_ = ScreenId::Title;
}

bool GameApp::simulationPaused() const noexcept {
  return hasActiveWorld() && screen_ != ScreenId::Playing;
}

} // namespace koa::app
