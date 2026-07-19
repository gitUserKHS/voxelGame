#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <optional>
#include <string>
#include <string_view>

namespace koa::app {

enum class Action : std::uint8_t {
  MoveForward,
  MoveBackward,
  MoveLeft,
  MoveRight,
  FlyUp,
  FlyDown,
  Boost,
  RemoveBlock,
  PlaceBlock,
  PickBlock,
  Hotbar1,
  Hotbar2,
  Hotbar3,
  Hotbar4,
  Hotbar5,
  Hotbar6,
  Hotbar7,
  Hotbar8,
  Hotbar9,
  OpenPalette,
  OpenJournal,
  MoveBeacon,
  EnterPhotoMode,
  CapturePhoto,
  ToggleSettings,
  ToggleFullscreen,
  PauseTime,
  StepTimeBackward,
  StepTimeForward,
  CycleTime,
  Undo,
  Redo,
  ToolBrush,
  ToolLine,
  ToolPlane,
  ToolBox,
  MenuUp,
  MenuDown,
  MenuLeft,
  MenuRight,
  MenuAccept,
  MenuBack,
  MenuNextTab,
  // Append new actions immediately before Count so persisted/numeric action
  // values already shipped by earlier builds never move.
  ToggleFlight,
  Count,
};

enum class InputDevice : std::uint8_t { Keyboard, MouseButton, MouseWheel };

enum class Key : std::uint16_t {
  Unknown,
  A, B, C, D, E, F, G, H, I, J, K, L, M,
  N, O, P, Q, R, S, T, U, V, W, X, Y, Z,
  Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8, Num9,
  Space,
  LeftShift,
  RightShift,
  LeftControl,
  RightControl,
  LeftBracket,
  RightBracket,
  Enter,
  Escape,
  Tab,
  ArrowUp,
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  F2,
  F6,
  F10,
  F11,
  Backspace,
};

enum class MouseButton : std::uint16_t { Left = 1, Right = 2, Middle = 3 };
enum class WheelDirection : std::uint16_t { Up = 1, Down = 2 };

enum class Modifier : std::uint8_t {
  Shift = 1u << 0u,
  Control = 1u << 1u,
  Alt = 1u << 2u,
  Super = 1u << 3u,
};

using ModifierMask = std::uint8_t;

constexpr ModifierMask modifierMask(Modifier modifier) noexcept {
  return static_cast<ModifierMask>(modifier);
}

struct InputBinding {
  InputDevice device{InputDevice::Keyboard};
  std::uint16_t code{};
  ModifierMask modifiers{};

  bool operator==(const InputBinding&) const = default;

  static InputBinding keyboard(Key key, ModifierMask modifiers = 0) noexcept;
  static InputBinding mouse(MouseButton button) noexcept;
  static InputBinding wheel(WheelDirection direction) noexcept;
};

enum class ConflictPolicy : std::uint8_t { Cancel, ReplaceExisting };
enum class RebindStatus : std::uint8_t {
  Applied,
  InvalidBinding,
  FixedRecoveryAction,
  Conflict,
};

struct RebindResult {
  RebindStatus status{RebindStatus::Applied};
  std::optional<Action> conflictAction;
  std::size_t conflictSlot{};

  explicit operator bool() const noexcept { return status == RebindStatus::Applied; }
};

class InputRouter {
public:
  static constexpr std::size_t BindingSlots = 2;
  static constexpr std::size_t ActionCount = static_cast<std::size_t>(Action::Count);
  using Bindings = std::array<std::optional<InputBinding>, BindingSlots>;

  InputRouter();

  void resetDefaults() noexcept;
  const Bindings& bindings(Action action) const noexcept;
  std::optional<InputBinding> binding(Action action, std::size_t slot) const noexcept;
  RebindResult rebind(Action action, std::size_t slot, InputBinding newBinding,
                      ConflictPolicy policy) noexcept;
  bool clearBinding(Action action, std::size_t slot) noexcept;

  void beginFrame() noexcept;
  void setModifiers(ModifierMask modifiers) noexcept;
  void setButton(InputDevice device, std::uint16_t code, bool down) noexcept;
  void pulse(InputDevice device, std::uint16_t code) noexcept;
  void clearAll() noexcept;

  // Returns the first physical button/wheel transition observed in the
  // current frame, independently of which Action (if any) it is bound to.
  // The value is consumed so a held input cannot be captured repeatedly.
  std::optional<InputBinding> takeNewlyPressedBinding() noexcept;

  bool held(Action action) const noexcept;
  bool pressed(Action action) const noexcept;
  bool released(Action action) const noexcept;

  static bool isFixedRecoveryAction(Action action) noexcept;
  static bool isValidBinding(InputBinding binding) noexcept;
  static std::string_view actionId(Action action) noexcept;
  static std::optional<Action> actionFromId(std::string_view id) noexcept;
  static std::string bindingText(InputBinding binding);
  static std::optional<InputBinding> parseBinding(std::string_view text) noexcept;

  // Controls files are path-agnostic so the app can place them below its
  // per-user data root while tests can use isolated temporary directories.
  // Loading always starts from safe defaults and never mutates fixed recovery
  // actions. Saving publishes through a sibling .tmp file atomically.
  bool loadBindings(const std::filesystem::path& path);
  bool saveBindings(const std::filesystem::path& path) const;

private:
  struct PhysicalInput {
    InputDevice device{};
    std::uint16_t code{};
    bool operator==(const PhysicalInput&) const = default;
  };

  static constexpr std::size_t DownInputCapacity = 64;

  static std::size_t index(Action action) noexcept { return static_cast<std::size_t>(action); }
  static bool isKnownAction(Action action) noexcept { return index(action) < ActionCount; }
  bool bindingActive(const InputBinding& binding) const noexcept;
  void recomputeHeld() noexcept;
  void refreshAfterBindingChange() noexcept;

  std::array<Bindings, ActionCount> bindings_{};
  std::array<bool, ActionCount> held_{};
  std::array<bool, ActionCount> pressed_{};
  std::array<bool, ActionCount> released_{};
  std::array<PhysicalInput, DownInputCapacity> downInputs_{};
  std::size_t downInputCount_{};
  ModifierMask modifiers_{};
  std::optional<InputBinding> newlyPressedBinding_;
};

} // namespace koa::app
