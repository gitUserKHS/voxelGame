#include "koa/app/game_app.hpp"
#include "koa/app/input_router.hpp"
#include "koa/app/settings.hpp"
#include "koa/app/world_catalog.hpp"

#include <bit>
#include <chrono>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <stdexcept>
#include <string>

#define CHECK(condition) do { if (!(condition)) throw std::runtime_error("CHECK failed: " #condition); } while (false)

namespace {

class TemporaryDirectory {
public:
  TemporaryDirectory() {
    const auto suffix = std::chrono::steady_clock::now().time_since_epoch().count();
    path_ = std::filesystem::temp_directory_path() / ("koa_app_shell_test_" + std::to_string(suffix));
    std::filesystem::create_directories(path_);
  }

  ~TemporaryDirectory() {
    std::error_code error;
    std::filesystem::remove_all(path_, error);
  }

  const std::filesystem::path& path() const noexcept { return path_; }

private:
  std::filesystem::path path_;
};

void corruptFile(const std::filesystem::path& path) {
  std::ofstream output(path, std::ios::binary | std::ios::trunc);
  CHECK(static_cast<bool>(output));
  output << "not a KoaVoxel state file";
  output.close();
  CHECK(static_cast<bool>(output));
}

void testGameApp() {
  using koa::app::GameApp;
  using koa::app::PauseMenuItem;
  using koa::app::SaveDestination;
  using koa::app::ScreenId;

  GameApp app;
  CHECK(app.screen() == ScreenId::Title);
  CHECK(!app.hasActiveWorld());
  CHECK(!app.simulationPaused());
  CHECK(!app.back());
  CHECK(!app.selectPreviousPauseItem());
  CHECK(!app.selectNextPauseItem());
  CHECK(!app.confirmPauseSelection());
  CHECK(app.navigate(ScreenId::Settings));
  CHECK(app.returnScreen() == ScreenId::Title);
  CHECK(app.navigate(ScreenId::Settings));
  CHECK(app.back());
  CHECK(app.screen() == ScreenId::Title);

  CHECK(app.beginWorldLoad("world-alpha"));
  CHECK(app.screen() == ScreenId::Loading);
  CHECK(app.cancelWorldLoad());
  CHECK(app.screen() == ScreenId::Title);

  CHECK(app.navigate(ScreenId::WorldSelect));
  CHECK(app.navigate(ScreenId::Settings));
  CHECK(app.returnScreen() == ScreenId::WorldSelect);
  CHECK(app.back());
  CHECK(app.screen() == ScreenId::WorldSelect);
  CHECK(app.navigate(ScreenId::WorldCreate));
  CHECK(app.beginWorldLoad("world-alpha"));
  CHECK(app.cancelWorldLoad());
  CHECK(app.screen() == ScreenId::WorldCreate);
  CHECK(app.back());
  CHECK(app.beginWorldLoad("world-alpha"));
  CHECK(app.completeWorldLoad());
  CHECK(app.hasActiveWorld());
  CHECK(app.acceptsWorldInput());

  CHECK(app.navigate(ScreenId::Journal));
  CHECK(app.back());
  CHECK(app.screen() == ScreenId::Playing);
  CHECK(app.navigate(ScreenId::Palette));
  CHECK(app.simulationPaused());
  CHECK(app.navigate(ScreenId::Settings));
  CHECK(app.back());
  CHECK(app.screen() == ScreenId::Palette);
  CHECK(app.beginSave(SaveDestination::ReturnToGame));
  CHECK(app.completeSave());
  CHECK(app.screen() == ScreenId::Palette);
  CHECK(app.back());
  CHECK(app.screen() == ScreenId::Playing);
  CHECK(app.navigate(ScreenId::PhotoMode));
  CHECK(app.navigate(ScreenId::Settings));
  CHECK(app.returnScreen() == ScreenId::PhotoMode);
  CHECK(app.back());
  CHECK(app.screen() == ScreenId::PhotoMode);
  CHECK(app.back());
  CHECK(app.screen() == ScreenId::Playing);

  // Esc opens Pause with Resume selected; Esc again always resumes.
  CHECK(app.back());
  CHECK(app.screen() == ScreenId::Pause);
  CHECK(app.pauseMenuSelection() == PauseMenuItem::Resume);
  CHECK(app.selectPreviousPauseItem());
  CHECK(app.pauseMenuSelection() == PauseMenuItem::SaveAndQuit);
  CHECK(app.selectNextPauseItem());
  CHECK(app.pauseMenuSelection() == PauseMenuItem::Resume);
  CHECK(app.back());
  CHECK(app.screen() == ScreenId::Playing);

  // Enter on Settings preserves Pause as its return target and keeps the
  // selected row when the settings screen closes.
  CHECK(app.back());
  CHECK(app.selectNextPauseItem());
  CHECK(app.pauseMenuSelection() == PauseMenuItem::Settings);
  CHECK(app.confirmPauseSelection());
  CHECK(app.screen() == ScreenId::Settings);
  CHECK(app.returnScreen() == ScreenId::Pause);
  CHECK(app.navigate(ScreenId::Settings));
  CHECK(app.returnScreen() == ScreenId::Pause);
  CHECK(app.back());
  CHECK(app.screen() == ScreenId::Pause);
  CHECK(app.pauseMenuSelection() == PauseMenuItem::Settings);
  CHECK(app.back());
  CHECK(app.screen() == ScreenId::Playing);

  // Return to title is a save destination. The active world stays alive until
  // the owner reports that the save job completed.
  CHECK(app.back());
  CHECK(app.selectNextPauseItem());
  CHECK(app.selectNextPauseItem());
  CHECK(app.pauseMenuSelection() == PauseMenuItem::ReturnToTitle);
  CHECK(app.confirmPauseSelection());
  CHECK(app.screen() == ScreenId::Saving);
  CHECK(app.saveDestination() == SaveDestination::Title);
  CHECK(app.hasActiveWorld());
  CHECK(app.simulationPaused());
  CHECK(!app.acceptsWorldInput());
  CHECK(!app.back());

  // A failed asynchronous flush retains the active world and returns to the
  // pause menu, where the same destination can be retried safely.
  app.fail("region save failed", ScreenId::Pause);
  CHECK(app.screen() == ScreenId::Error);
  CHECK(app.hasActiveWorld());
  CHECK(app.recoverFromError());
  CHECK(app.screen() == ScreenId::Pause);
  CHECK(app.pauseMenuSelection() == PauseMenuItem::ReturnToTitle);
  CHECK(app.confirmPauseSelection());
  CHECK(app.screen() == ScreenId::Saving);
  CHECK(app.completeSave());
  CHECK(app.screen() == ScreenId::Title);
  CHECK(!app.hasActiveWorld());
  CHECK(!app.exitRequested());

  // Save & quit also waits for main to finish the save before publishing the
  // exit request; GameApp never closes the native window itself.
  CHECK(app.beginWorldLoad("world-quit"));
  CHECK(app.completeWorldLoad());
  CHECK(app.back());
  CHECK(app.selectPreviousPauseItem());
  CHECK(app.pauseMenuSelection() == PauseMenuItem::SaveAndQuit);
  CHECK(app.confirmPauseSelection());
  CHECK(app.screen() == ScreenId::Saving);
  CHECK(app.saveDestination() == SaveDestination::Exit);
  CHECK(app.hasActiveWorld());
  CHECK(!app.exitRequested());
  CHECK(app.completeSave());
  CHECK(app.screen() == ScreenId::Title);
  CHECK(!app.hasActiveWorld());
  CHECK(app.exitRequested());
  app.clearExitRequest();
  CHECK(!app.exitRequested());

  CHECK(app.navigate(ScreenId::WorldSelect));
  CHECK(app.beginWorldLoad("world-beta"));
  app.fail("loader failed", ScreenId::WorldSelect);
  CHECK(app.pendingWorldId().empty());
  CHECK(app.screen() == ScreenId::Error);
  CHECK(app.recoverFromError());
  CHECK(app.screen() == ScreenId::WorldSelect);
  CHECK(!GameApp::isValidWorldId(""));
  CHECK(!GameApp::isValidWorldId("../unsafe"));
  CHECK(GameApp::isValidWorldId("world_2-okay"));
}

void testInputRouter() {
  using koa::app::Action;
  using koa::app::ConflictPolicy;
  using koa::app::InputBinding;
  using koa::app::InputDevice;
  using koa::app::InputRouter;
  using koa::app::Key;
  using koa::app::RebindStatus;
  using koa::app::WheelDirection;

  InputRouter input;
  CHECK(static_cast<std::uint8_t>(Action::MenuNextTab) == 42);
  CHECK(static_cast<std::uint8_t>(Action::ToggleFlight) == 43);
  CHECK(input.binding(Action::ToggleFlight, 0) == InputBinding::keyboard(Key::F));
  CHECK(InputRouter::actionId(Action::ToggleFlight) == "toggle_flight");
  CHECK(InputRouter::actionFromId("toggle_flight") == Action::ToggleFlight);
  CHECK(!InputRouter::actionFromId("unknown_action"));
  input.beginFrame();
  input.setButton(InputDevice::Keyboard, static_cast<std::uint16_t>(Key::W), true);
  CHECK(input.held(Action::MoveForward));
  CHECK(input.pressed(Action::MoveForward));
  input.beginFrame();
  CHECK(input.held(Action::MoveForward));
  CHECK(!input.pressed(Action::MoveForward));
  input.setButton(InputDevice::Keyboard, static_cast<std::uint16_t>(Key::W), false);
  CHECK(input.released(Action::MoveForward));

  CHECK(!input.clearBinding(Action::MenuBack, 0));
  const auto protectedConflict = input.rebind(Action::OpenPalette, 0,
                                              InputBinding::keyboard(Key::F11),
                                              ConflictPolicy::ReplaceExisting);
  CHECK(protectedConflict.status == RebindStatus::FixedRecoveryAction);

  const auto conflict = input.rebind(Action::ToolBrush, 0, InputBinding::keyboard(Key::T),
                                     ConflictPolicy::Cancel);
  CHECK(conflict.status == RebindStatus::Conflict);
  CHECK(conflict.conflictAction == Action::CycleTime);
  CHECK(input.rebind(Action::ToolBrush, 0, InputBinding::keyboard(Key::T),
                     ConflictPolicy::ReplaceExisting));
  CHECK(!input.binding(Action::CycleTime, 0));

  CHECK(input.rebind(Action::OpenPalette, 1, InputBinding::wheel(WheelDirection::Up),
                     ConflictPolicy::ReplaceExisting));
  input.beginFrame();
  input.pulse(InputDevice::MouseWheel, static_cast<std::uint16_t>(WheelDirection::Up));
  CHECK(input.pressed(Action::OpenPalette));
  const auto invalidContinuousWheel = input.rebind(
    Action::MoveForward, 0, InputBinding::wheel(WheelDirection::Down),
    ConflictPolicy::ReplaceExisting);
  CHECK(invalidContinuousWheel.status == RebindStatus::InvalidBinding);
  CHECK(input.binding(Action::MoveForward, 0) == InputBinding::keyboard(Key::W));
  const auto parsed = InputRouter::parseBinding("key:Z+Ctrl");
  CHECK(parsed && InputRouter::bindingText(*parsed) == "key:Z+Ctrl");
  CHECK(!InputRouter::parseBinding("key:W+Nope"));
  const auto invalidAction = static_cast<Action>(255);
  CHECK(!input.binding(invalidAction, 0));
  CHECK(!input.held(invalidAction));
  CHECK(InputRouter::actionId(invalidAction).empty());

  const auto backspace = InputRouter::parseBinding("key:Backspace");
  CHECK(backspace == InputBinding::keyboard(Key::Backspace));
  CHECK(InputRouter::bindingText(*backspace) == "key:Backspace");

  InputRouter capture;
  capture.beginFrame();
  capture.setModifiers(koa::app::modifierMask(koa::app::Modifier::Control));
  capture.setButton(InputDevice::Keyboard, static_cast<std::uint16_t>(Key::LeftControl), true);
  auto captured = capture.takeNewlyPressedBinding();
  CHECK(captured == InputBinding::keyboard(Key::LeftControl));
  CHECK(!capture.takeNewlyPressedBinding());
  capture.beginFrame();
  capture.setButton(InputDevice::Keyboard, static_cast<std::uint16_t>(Key::LeftControl), true);
  CHECK(!capture.takeNewlyPressedBinding());
  capture.setButton(InputDevice::Keyboard, static_cast<std::uint16_t>(Key::LeftControl), false);
  capture.setButton(InputDevice::Keyboard, static_cast<std::uint16_t>(Key::Z), true);
  captured = capture.takeNewlyPressedBinding();
  CHECK(captured == InputBinding::keyboard(Key::Z,
    koa::app::modifierMask(koa::app::Modifier::Control)));
  capture.setButton(InputDevice::Keyboard, static_cast<std::uint16_t>(Key::Z), false);
  capture.beginFrame();
  capture.setModifiers(0);
  capture.setButton(InputDevice::MouseButton,
                    static_cast<std::uint16_t>(koa::app::MouseButton::Right), true);
  CHECK(capture.takeNewlyPressedBinding() ==
        InputBinding::mouse(koa::app::MouseButton::Right));
  capture.beginFrame();
  capture.pulse(InputDevice::MouseWheel, static_cast<std::uint16_t>(WheelDirection::Down));
  CHECK(capture.takeNewlyPressedBinding() == InputBinding::wheel(WheelDirection::Down));

  InputRouter heldDuringCapture;
  heldDuringCapture.beginFrame();
  heldDuringCapture.setButton(InputDevice::Keyboard, static_cast<std::uint16_t>(Key::Q), true);
  CHECK(heldDuringCapture.takeNewlyPressedBinding() == InputBinding::keyboard(Key::Q));
  CHECK(heldDuringCapture.rebind(Action::OpenPalette, 0, InputBinding::keyboard(Key::Q),
                                 ConflictPolicy::ReplaceExisting));
  CHECK(heldDuringCapture.held(Action::OpenPalette));
  CHECK(!heldDuringCapture.pressed(Action::OpenPalette));
  heldDuringCapture.beginFrame();
  heldDuringCapture.setButton(InputDevice::Keyboard, static_cast<std::uint16_t>(Key::Q), true);
  CHECK(!heldDuringCapture.pressed(Action::OpenPalette));
  heldDuringCapture.setButton(InputDevice::Keyboard, static_cast<std::uint16_t>(Key::Q), false);
  heldDuringCapture.beginFrame();
  heldDuringCapture.setButton(InputDevice::Keyboard, static_cast<std::uint16_t>(Key::Q), true);
  CHECK(heldDuringCapture.pressed(Action::OpenPalette));

  InputRouter superChord;
  CHECK(superChord.rebind(Action::OpenPalette, 0,
                          InputBinding::keyboard(Key::Q,
                            koa::app::modifierMask(koa::app::Modifier::Super)),
                          ConflictPolicy::ReplaceExisting));
  superChord.beginFrame();
  superChord.setModifiers(koa::app::modifierMask(koa::app::Modifier::Super));
  superChord.setButton(InputDevice::Keyboard, static_cast<std::uint16_t>(Key::Q), true);
  CHECK(superChord.pressed(Action::OpenPalette));
}

void testControlBindingPersistence(const std::filesystem::path& root) {
  using koa::app::Action;
  using koa::app::ConflictPolicy;
  using koa::app::InputBinding;
  using koa::app::InputRouter;
  using koa::app::Key;

  const auto path = root / "controls" / "controls.ini";
  InputRouter customized;
  CHECK(customized.rebind(Action::MoveForward, 0, InputBinding::keyboard(Key::Q),
                          ConflictPolicy::ReplaceExisting));
  CHECK(customized.clearBinding(Action::ToggleFlight, 0));
  CHECK(customized.rebind(Action::ToggleFlight, 1, InputBinding::keyboard(Key::Backspace),
                          ConflictPolicy::ReplaceExisting));
  CHECK(customized.saveBindings(path));
  CHECK(std::filesystem::exists(path));
  auto temporaryPath = path;
  temporaryPath += ".tmp";
  CHECK(!std::filesystem::exists(temporaryPath));

  InputRouter restored;
  CHECK(restored.loadBindings(path));
  CHECK(restored.binding(Action::MoveForward, 0) == InputBinding::keyboard(Key::Q));
  CHECK(!restored.binding(Action::ToggleFlight, 0));
  CHECK(restored.binding(Action::ToggleFlight, 1) == InputBinding::keyboard(Key::Backspace));
  CHECK(restored.binding(Action::MenuBack, 0) == InputBinding::keyboard(Key::Escape));
  CHECK(restored.binding(Action::ToggleFullscreen, 0) == InputBinding::keyboard(Key::F11));

  const auto malformed = root / "controls-malformed.ini";
  {
    std::ofstream output(malformed);
    output << "version=1\n"
           << "move_forward.0=key:R\n"
           << "move_forward.1=not-a-binding\n"
           << "toggle_flight.0=none\n"
           << "menu_back.0=key:Q\n"
           << "open_palette.0=key:F11\n"
           << "unknown_action.0=key:X\n"
           << "fly_up.9=key:C\n"
           << "line_without_separator\n";
  }
  InputRouter safe;
  CHECK(safe.loadBindings(malformed));
  CHECK(safe.binding(Action::MoveForward, 0) == InputBinding::keyboard(Key::R));
  CHECK(!safe.binding(Action::MoveForward, 1));
  CHECK(!safe.binding(Action::ToggleFlight, 0));
  CHECK(safe.binding(Action::MenuBack, 0) == InputBinding::keyboard(Key::Escape));
  CHECK(safe.binding(Action::OpenPalette, 0) == InputBinding::keyboard(Key::E));

  const auto wrongVersion = root / "controls-wrong-version.ini";
  {
    std::ofstream output(wrongVersion);
    output << "version=2\nmove_forward.0=key:R\n";
  }
  CHECK(!safe.loadBindings(wrongVersion));
  CHECK(safe.binding(Action::MoveForward, 0) == InputBinding::keyboard(Key::W));
  CHECK(safe.binding(Action::ToggleFlight, 0) == InputBinding::keyboard(Key::F));

  CHECK(safe.rebind(Action::MoveForward, 0, InputBinding::keyboard(Key::Q),
                    ConflictPolicy::ReplaceExisting));
  CHECK(!safe.loadBindings(root / "missing-controls.ini"));
  CHECK(safe.binding(Action::MoveForward, 0) == InputBinding::keyboard(Key::W));
  CHECK(!safe.saveBindings({}));
}

void testSettingsV2(const std::filesystem::path& root) {
  using koa::app::Settings;
  const auto legacy = root / "legacy.ini";
  {
    std::ofstream output(legacy);
    output << "fullscreen=0\nview_radius=4\nfov_degrees=75\n";
  }
  const auto loadedLegacy = koa::app::loadSettings(legacy);
  CHECK(!loadedLegacy.fullscreen);
  CHECK(loadedLegacy.viewRadius == 4);
  CHECK(loadedLegacy.language == "ko-KR");
  CHECK(loadedLegacy.vsync);
  CHECK(loadedLegacy.cloudQuality == 1);

  Settings settings;
  settings.language = "en-US";
  settings.windowPlacementValid = true;
  settings.windowX = -800;
  settings.windowY = 240;
  settings.windowWidth = 1920;
  settings.windowHeight = 1080;
  settings.vsync = false;
  settings.frameLimit = 144;
  settings.invertY = true;
  settings.cloudQuality = 2;
  settings.sunShaftQuality = 0;
  settings.masterVolume = 0.35f;
  settings.uiScale = 1.25f;
  settings.reduceGlare = true;
  const auto path = root / "settings-v2.ini";
  CHECK(koa::app::saveSettings(path, settings));
  CHECK(koa::app::loadSettings(path) == settings);
}

void testWorldCatalog(const std::filesystem::path& root) {
  using koa::app::CatalogError;
  using koa::app::CreateWorldRequest;
  using koa::app::SessionState;
  using koa::app::WorldCatalog;
  using koa::app::WorldPreset;

  CHECK(koa::app::deriveWorldSeed("42", 9) == 42);
  CHECK(koa::app::deriveWorldSeed("+42", 9) == 42);
  CHECK(koa::app::deriveWorldSeed("-42", 9) == std::bit_cast<std::uint64_t>(std::int64_t{-42}));
  CHECK(koa::app::deriveWorldSeed("", 9) == koa::app::splitMix64(9));
  CHECK(koa::app::deriveWorldSeed("garden", 9) == koa::app::splitMix64(koa::app::fnv1a64("garden")));
  CHECK(koa::app::isValidWorldName("Koa world"));
  CHECK(!koa::app::isValidWorldName("\n"));
  CHECK(koa::app::isValidContentId("landmark.dawn-shrine"));

  WorldCatalog catalog(root / "worlds");
  const CreateWorldRequest request{"Koa's Garden", "123456", WorldPreset::Highlands};
  const auto created = catalog.createWorld(request, 0x1234);
  CHECK(created);
  const auto world = *created.world;
  CHECK(world.generatorId == "adventure-v1");
  CHECK(world.presetId == "highlands");
  CHECK(world.seed == 123456);
  const auto directory = catalog.worldDirectory(world.id);
  CHECK(std::filesystem::is_directory(directory / "regions"));
  CHECK(std::filesystem::is_directory(directory / "photos"));
  const auto snapshot = catalog.refresh(false);
  CHECK(snapshot.worlds.size() == 1);
  CHECK(snapshot.worlds.front() == world);

  SessionState first;
  first.playerX = 12.5;
  first.playerY = 170.0;
  first.yaw = 0.6;
  first.trackedObjectiveId = "landmark.dawn-shrine";
  first.beaconSet = true;
  first.beaconX = 24.0;
  first.weatherState = 2;
  first.weatherProgress = 0.4;
  first.flying = false;
  CatalogError error;
  CHECK(catalog.saveSession(world.id, first, &error));
  SessionState second = first;
  second.playerX = 999.0;
  second.weatherProgress = 1.0;
  CHECK(catalog.saveSession(world.id, second, &error));
  corruptFile(directory / koa::app::kSessionStateFileName);
  bool recovered = false;
  const auto recoveredSession = catalog.loadSession(world.id, &recovered);
  CHECK(recovered);
  CHECK(recoveredSession && *recoveredSession == first);

  auto updatedMetadata = world;
  updatedMetadata.lastPlayedUnixSeconds += 5;
  updatedMetadata.totalPlaySeconds = 12;
  CHECK(catalog.updateMetadata(updatedMetadata, &error));
  corruptFile(directory / koa::app::kWorldMetadataFileName);
  const auto recoveredMetadata = koa::app::loadWorldMetadata(
      directory / koa::app::kWorldMetadataFileName, &recovered);
  CHECK(recovered);
  CHECK(recoveredMetadata && *recoveredMetadata == world);
}

} // namespace

int main() {
  try {
    TemporaryDirectory temporary;
    testGameApp();
    testInputRouter();
    testControlBindingPersistence(temporary.path());
    testSettingsV2(temporary.path());
    testWorldCatalog(temporary.path());
    std::cout << "All KoaVoxel app shell tests passed\n";
    return 0;
  } catch (const std::exception& error) {
    std::cerr << error.what() << '\n';
    return 1;
  }
}
