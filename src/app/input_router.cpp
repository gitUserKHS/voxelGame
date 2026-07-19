#include "koa/app/input_router.hpp"

#include <algorithm>
#include <array>
#include <cctype>
#include <charconv>
#include <fstream>
#include <system_error>

#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif

namespace koa::app {
namespace {

constexpr ModifierMask kKnownModifierMask =
  modifierMask(Modifier::Shift) | modifierMask(Modifier::Control) |
  modifierMask(Modifier::Alt) | modifierMask(Modifier::Super);

constexpr std::array<std::string_view, InputRouter::ActionCount> kActionIds{
  "move_forward", "move_backward", "move_left", "move_right", "fly_up", "fly_down", "boost",
  "remove_block", "place_block", "pick_block",
  "hotbar_1", "hotbar_2", "hotbar_3", "hotbar_4", "hotbar_5", "hotbar_6", "hotbar_7", "hotbar_8", "hotbar_9",
  "open_palette", "open_journal", "move_beacon", "photo_mode", "capture_photo", "toggle_settings",
  "toggle_fullscreen", "pause_time", "step_time_backward", "step_time_forward", "cycle_time",
  "undo", "redo", "tool_brush", "tool_line", "tool_plane", "tool_box",
  "menu_up", "menu_down", "menu_left", "menu_right", "menu_accept", "menu_back", "menu_next_tab",
  "toggle_flight"
};

struct KeyName { Key key; std::string_view name; };
constexpr std::array kKeyNames{
  KeyName{Key::A, "A"}, KeyName{Key::B, "B"}, KeyName{Key::C, "C"}, KeyName{Key::D, "D"},
  KeyName{Key::E, "E"}, KeyName{Key::F, "F"}, KeyName{Key::G, "G"}, KeyName{Key::H, "H"},
  KeyName{Key::I, "I"}, KeyName{Key::J, "J"}, KeyName{Key::K, "K"}, KeyName{Key::L, "L"},
  KeyName{Key::M, "M"}, KeyName{Key::N, "N"}, KeyName{Key::O, "O"}, KeyName{Key::P, "P"},
  KeyName{Key::Q, "Q"}, KeyName{Key::R, "R"}, KeyName{Key::S, "S"}, KeyName{Key::T, "T"},
  KeyName{Key::U, "U"}, KeyName{Key::V, "V"}, KeyName{Key::W, "W"}, KeyName{Key::X, "X"},
  KeyName{Key::Y, "Y"}, KeyName{Key::Z, "Z"},
  KeyName{Key::Num1, "1"}, KeyName{Key::Num2, "2"}, KeyName{Key::Num3, "3"},
  KeyName{Key::Num4, "4"}, KeyName{Key::Num5, "5"}, KeyName{Key::Num6, "6"},
  KeyName{Key::Num7, "7"}, KeyName{Key::Num8, "8"}, KeyName{Key::Num9, "9"},
  KeyName{Key::Space, "Space"}, KeyName{Key::LeftShift, "LeftShift"},
  KeyName{Key::RightShift, "RightShift"}, KeyName{Key::LeftControl, "LeftControl"},
  KeyName{Key::RightControl, "RightControl"}, KeyName{Key::LeftBracket, "LeftBracket"},
  KeyName{Key::RightBracket, "RightBracket"}, KeyName{Key::Enter, "Enter"},
  KeyName{Key::Escape, "Escape"}, KeyName{Key::Tab, "Tab"}, KeyName{Key::ArrowUp, "ArrowUp"},
  KeyName{Key::ArrowDown, "ArrowDown"}, KeyName{Key::ArrowLeft, "ArrowLeft"},
  KeyName{Key::ArrowRight, "ArrowRight"}, KeyName{Key::F2, "F2"}, KeyName{Key::F6, "F6"},
  KeyName{Key::F10, "F10"}, KeyName{Key::F11, "F11"}, KeyName{Key::Backspace, "Backspace"},
};

std::string_view trim(std::string_view value) noexcept {
  constexpr std::string_view whitespace = " \t\r\n";
  const auto first = value.find_first_not_of(whitespace);
  if (first == std::string_view::npos) return {};
  const auto last = value.find_last_not_of(whitespace);
  return value.substr(first, last - first + 1);
}

std::string_view keyName(Key key) noexcept {
  const auto found = std::find_if(kKeyNames.begin(), kKeyNames.end(),
                                  [key](const KeyName& entry) { return entry.key == key; });
  return found == kKeyNames.end() ? std::string_view{} : found->name;
}

std::optional<Key> keyFromName(std::string_view name) noexcept {
  const auto found = std::find_if(kKeyNames.begin(), kKeyNames.end(),
                                  [name](const KeyName& entry) { return entry.name == name; });
  if (found == kKeyNames.end()) return std::nullopt;
  return found->key;
}

bool bindingConflicts(InputBinding first, InputBinding second) noexcept {
  if (first.device != second.device || first.code != second.code) return false;
  return first.modifiers == 0 || second.modifiers == 0 || first.modifiers == second.modifiers;
}

bool requiresHeldInput(Action action) noexcept {
  switch (action) {
    case Action::MoveForward:
    case Action::MoveBackward:
    case Action::MoveLeft:
    case Action::MoveRight:
    case Action::FlyUp:
    case Action::FlyDown:
    case Action::Boost:
      return true;
    default:
      return false;
  }
}

ModifierMask modifierForKey(Key key) noexcept {
  switch (key) {
    case Key::LeftShift:
    case Key::RightShift:
      return modifierMask(Modifier::Shift);
    case Key::LeftControl:
    case Key::RightControl:
      return modifierMask(Modifier::Control);
    default:
      return 0;
  }
}

bool replaceAtomically(const std::filesystem::path& temporary,
                       const std::filesystem::path& destination) {
#ifdef _WIN32
  return MoveFileExW(temporary.c_str(), destination.c_str(),
                     MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) != FALSE;
#else
  std::error_code error;
  std::filesystem::rename(temporary, destination, error);
  return !error;
#endif
}

} // namespace

InputBinding InputBinding::keyboard(Key key, ModifierMask modifiers) noexcept {
  return {InputDevice::Keyboard, static_cast<std::uint16_t>(key), modifiers};
}

InputBinding InputBinding::mouse(MouseButton button) noexcept {
  return {InputDevice::MouseButton, static_cast<std::uint16_t>(button), 0};
}

InputBinding InputBinding::wheel(WheelDirection direction) noexcept {
  return {InputDevice::MouseWheel, static_cast<std::uint16_t>(direction), 0};
}

InputRouter::InputRouter() { resetDefaults(); }

void InputRouter::resetDefaults() noexcept {
  for (auto& actionBindings : bindings_) actionBindings = {};
  const auto set = [this](Action action, InputBinding binding, std::size_t slot = 0) {
    bindings_[index(action)][slot] = binding;
  };

  set(Action::MoveForward, InputBinding::keyboard(Key::W));
  set(Action::MoveBackward, InputBinding::keyboard(Key::S));
  set(Action::MoveLeft, InputBinding::keyboard(Key::A));
  set(Action::MoveRight, InputBinding::keyboard(Key::D));
  set(Action::FlyUp, InputBinding::keyboard(Key::Space));
  set(Action::FlyDown, InputBinding::keyboard(Key::LeftShift));
  set(Action::Boost, InputBinding::keyboard(Key::LeftControl));
  set(Action::RemoveBlock, InputBinding::mouse(MouseButton::Left));
  set(Action::PlaceBlock, InputBinding::mouse(MouseButton::Right));
  set(Action::PickBlock, InputBinding::mouse(MouseButton::Middle));
  constexpr std::array<Key, 9> hotbarKeys{Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5,
                                          Key::Num6, Key::Num7, Key::Num8, Key::Num9};
  for (std::size_t i = 0; i < hotbarKeys.size(); ++i) {
    set(static_cast<Action>(index(Action::Hotbar1) + i), InputBinding::keyboard(hotbarKeys[i]));
  }
  set(Action::OpenPalette, InputBinding::keyboard(Key::E));
  set(Action::OpenJournal, InputBinding::keyboard(Key::J));
  set(Action::MoveBeacon, InputBinding::keyboard(Key::B));
  set(Action::EnterPhotoMode, InputBinding::keyboard(Key::F6));
  set(Action::CapturePhoto, InputBinding::keyboard(Key::F2));
  set(Action::ToggleSettings, InputBinding::keyboard(Key::F10));
  set(Action::ToggleFullscreen, InputBinding::keyboard(Key::F11));
  set(Action::PauseTime, InputBinding::keyboard(Key::P));
  set(Action::StepTimeBackward, InputBinding::keyboard(Key::LeftBracket));
  set(Action::StepTimeForward, InputBinding::keyboard(Key::RightBracket));
  set(Action::CycleTime, InputBinding::keyboard(Key::T));
  set(Action::Undo, InputBinding::keyboard(Key::Z, modifierMask(Modifier::Control)));
  set(Action::Redo, InputBinding::keyboard(Key::Y, modifierMask(Modifier::Control)));
  set(Action::ToolBrush, InputBinding::keyboard(Key::G));
  set(Action::ToolLine, InputBinding::keyboard(Key::L));
  set(Action::ToolPlane, InputBinding::keyboard(Key::N));
  set(Action::ToolBox, InputBinding::keyboard(Key::X));
  set(Action::MenuUp, InputBinding::keyboard(Key::ArrowUp));
  set(Action::MenuDown, InputBinding::keyboard(Key::ArrowDown));
  set(Action::MenuLeft, InputBinding::keyboard(Key::ArrowLeft));
  set(Action::MenuRight, InputBinding::keyboard(Key::ArrowRight));
  set(Action::MenuAccept, InputBinding::keyboard(Key::Enter));
  set(Action::MenuBack, InputBinding::keyboard(Key::Escape));
  set(Action::MenuNextTab, InputBinding::keyboard(Key::Tab));
  set(Action::ToggleFlight, InputBinding::keyboard(Key::F));
  clearAll();
}

const InputRouter::Bindings& InputRouter::bindings(Action action) const noexcept {
  static const Bindings empty{};
  return isKnownAction(action) ? bindings_[index(action)] : empty;
}

std::optional<InputBinding> InputRouter::binding(Action action, std::size_t slot) const noexcept {
  if (!isKnownAction(action) || slot >= BindingSlots) return std::nullopt;
  return bindings_[index(action)][slot];
}

RebindResult InputRouter::rebind(Action action, std::size_t slot, InputBinding newBinding,
                                 ConflictPolicy policy) noexcept {
  if (!isKnownAction(action) || slot >= BindingSlots || !isValidBinding(newBinding)) {
    return {RebindStatus::InvalidBinding, std::nullopt, 0};
  }
  // A wheel notch is an instantaneous pulse. Continuous movement actions must
  // retain a button/key binding that can remain held across frames.
  if (newBinding.device == InputDevice::MouseWheel && requiresHeldInput(action)) {
    return {RebindStatus::InvalidBinding, std::nullopt, 0};
  }
  if (isFixedRecoveryAction(action)) {
    return {RebindStatus::FixedRecoveryAction, std::nullopt, 0};
  }

  std::optional<Action> conflictAction;
  std::size_t conflictSlot = 0;
  std::array<std::pair<std::size_t, std::size_t>, ActionCount * BindingSlots> conflicts{};
  std::size_t conflictCount = 0;
  for (std::size_t actionIndex = 0; actionIndex < ActionCount; ++actionIndex) {
    for (std::size_t bindingSlot = 0; bindingSlot < BindingSlots; ++bindingSlot) {
      if (actionIndex == index(action) && bindingSlot == slot) continue;
      const auto& existing = bindings_[actionIndex][bindingSlot];
      if (existing && bindingConflicts(*existing, newBinding)) {
        if (!conflictAction) {
          conflictAction = static_cast<Action>(actionIndex);
          conflictSlot = bindingSlot;
        }
        if (isFixedRecoveryAction(static_cast<Action>(actionIndex))) {
          return {RebindStatus::FixedRecoveryAction, static_cast<Action>(actionIndex), bindingSlot};
        }
        conflicts[conflictCount++] = {actionIndex, bindingSlot};
      }
    }
  }

  if (conflictAction && policy == ConflictPolicy::Cancel) {
    return {RebindStatus::Conflict, conflictAction, conflictSlot};
  }
  for (std::size_t conflictIndex = 0; conflictIndex < conflictCount; ++conflictIndex) {
    const auto [actionIndex, bindingSlot] = conflicts[conflictIndex];
    bindings_[actionIndex][bindingSlot].reset();
  }
  bindings_[index(action)][slot] = newBinding;
  refreshAfterBindingChange();
  return {RebindStatus::Applied, conflictAction, conflictSlot};
}

bool InputRouter::clearBinding(Action action, std::size_t slot) noexcept {
  if (!isKnownAction(action) || slot >= BindingSlots || isFixedRecoveryAction(action)) return false;
  bindings_[index(action)][slot].reset();
  refreshAfterBindingChange();
  return true;
}

void InputRouter::beginFrame() noexcept {
  pressed_.fill(false);
  released_.fill(false);
  newlyPressedBinding_.reset();
}

void InputRouter::setModifiers(ModifierMask modifiers) noexcept {
  modifiers_ = modifiers & kKnownModifierMask;
  recomputeHeld();
}

void InputRouter::setButton(InputDevice device, std::uint16_t code, bool down) noexcept {
  if (device == InputDevice::MouseWheel) {
    if (down) pulse(device, code);
    return;
  }
  const PhysicalInput input{device, code};
  const auto first = downInputs_.begin();
  const auto end = first + static_cast<std::ptrdiff_t>(downInputCount_);
  const auto found = std::find(first, end, input);
  if (down && found == end && downInputCount_ < DownInputCapacity) {
    downInputs_[downInputCount_++] = input;
    InputBinding candidate{device, code, device == InputDevice::Keyboard ? modifiers_ : 0};
    if (device == InputDevice::Keyboard) {
      candidate.modifiers &= static_cast<ModifierMask>(~modifierForKey(static_cast<Key>(code)));
    }
    if (!newlyPressedBinding_ && isValidBinding(candidate)) newlyPressedBinding_ = candidate;
  }
  if (!down && found != end) {
    std::move(found + 1, end, found);
    --downInputCount_;
  }
  recomputeHeld();
}

void InputRouter::pulse(InputDevice device, std::uint16_t code) noexcept {
  if (device != InputDevice::MouseWheel) return;
  const InputBinding candidate{device, code, 0};
  if (!newlyPressedBinding_ && isValidBinding(candidate)) newlyPressedBinding_ = candidate;
  for (std::size_t actionIndex = 0; actionIndex < ActionCount; ++actionIndex) {
    const bool matches = std::any_of(bindings_[actionIndex].begin(), bindings_[actionIndex].end(),
      [device, code, this](const std::optional<InputBinding>& candidate) {
        return candidate && candidate->device == device && candidate->code == code &&
               (candidate->modifiers == 0 || candidate->modifiers == modifiers_);
      });
    if (matches) pressed_[actionIndex] = true;
  }
}

void InputRouter::clearAll() noexcept {
  downInputCount_ = 0;
  modifiers_ = 0;
  held_.fill(false);
  pressed_.fill(false);
  released_.fill(false);
  newlyPressedBinding_.reset();
}

std::optional<InputBinding> InputRouter::takeNewlyPressedBinding() noexcept {
  auto result = newlyPressedBinding_;
  newlyPressedBinding_.reset();
  return result;
}

bool InputRouter::held(Action action) const noexcept {
  return isKnownAction(action) && held_[index(action)];
}

bool InputRouter::pressed(Action action) const noexcept {
  return isKnownAction(action) && pressed_[index(action)];
}

bool InputRouter::released(Action action) const noexcept {
  return isKnownAction(action) && released_[index(action)];
}

bool InputRouter::isFixedRecoveryAction(Action action) noexcept {
  return action == Action::ToggleFullscreen || action == Action::MenuUp ||
         action == Action::MenuDown || action == Action::MenuLeft ||
         action == Action::MenuRight || action == Action::MenuAccept ||
         action == Action::MenuBack || action == Action::MenuNextTab;
}

bool InputRouter::isValidBinding(InputBinding binding) noexcept {
  if ((binding.modifiers & ~kKnownModifierMask) != 0) return false;
  switch (binding.device) {
    case InputDevice::Keyboard:
      return binding.code > static_cast<std::uint16_t>(Key::Unknown) &&
             binding.code <= static_cast<std::uint16_t>(Key::Backspace);
    case InputDevice::MouseButton:
      return binding.modifiers == 0 && binding.code >= static_cast<std::uint16_t>(MouseButton::Left) &&
             binding.code <= static_cast<std::uint16_t>(MouseButton::Middle);
    case InputDevice::MouseWheel:
      return binding.modifiers == 0 && binding.code >= static_cast<std::uint16_t>(WheelDirection::Up) &&
             binding.code <= static_cast<std::uint16_t>(WheelDirection::Down);
  }
  return false;
}

std::string_view InputRouter::actionId(Action action) noexcept {
  return isKnownAction(action) ? kActionIds[index(action)] : std::string_view{};
}

std::optional<Action> InputRouter::actionFromId(std::string_view id) noexcept {
  const auto found = std::find(kActionIds.begin(), kActionIds.end(), id);
  if (found == kActionIds.end()) return std::nullopt;
  return static_cast<Action>(std::distance(kActionIds.begin(), found));
}

std::string InputRouter::bindingText(InputBinding binding) {
  if (!isValidBinding(binding)) return {};
  std::string result;
  if (binding.device == InputDevice::Keyboard) {
    result = "key:";
    result += keyName(static_cast<Key>(binding.code));
    if ((binding.modifiers & modifierMask(Modifier::Control)) != 0) result += "+Ctrl";
    if ((binding.modifiers & modifierMask(Modifier::Shift)) != 0) result += "+Shift";
    if ((binding.modifiers & modifierMask(Modifier::Alt)) != 0) result += "+Alt";
    if ((binding.modifiers & modifierMask(Modifier::Super)) != 0) result += "+Super";
  } else if (binding.device == InputDevice::MouseButton) {
    result = "mouse:";
    switch (static_cast<MouseButton>(binding.code)) {
      case MouseButton::Left: result += "Left"; break;
      case MouseButton::Right: result += "Right"; break;
      case MouseButton::Middle: result += "Middle"; break;
    }
  } else {
    result = static_cast<WheelDirection>(binding.code) == WheelDirection::Up ? "wheel:Up" : "wheel:Down";
  }
  return result;
}

std::optional<InputBinding> InputRouter::parseBinding(std::string_view text) noexcept {
  if (text.starts_with("mouse:")) {
    const auto value = text.substr(6);
    if (value == "Left") return InputBinding::mouse(MouseButton::Left);
    if (value == "Right") return InputBinding::mouse(MouseButton::Right);
    if (value == "Middle") return InputBinding::mouse(MouseButton::Middle);
    return std::nullopt;
  }
  if (text == "wheel:Up") return InputBinding::wheel(WheelDirection::Up);
  if (text == "wheel:Down") return InputBinding::wheel(WheelDirection::Down);
  if (!text.starts_with("key:")) return std::nullopt;

  text.remove_prefix(4);
  const auto separator = text.find('+');
  const auto key = keyFromName(text.substr(0, separator));
  if (!key) return std::nullopt;
  ModifierMask modifiers = 0;
  if (separator == std::string_view::npos) return InputBinding::keyboard(*key);

  auto remainder = text.substr(separator + 1);
  while (!remainder.empty()) {
    const auto next = remainder.find('+');
    const auto modifier = remainder.substr(0, next);
    ModifierMask bit = 0;
    if (modifier == "Ctrl") bit = modifierMask(Modifier::Control);
    else if (modifier == "Shift") bit = modifierMask(Modifier::Shift);
    else if (modifier == "Alt") bit = modifierMask(Modifier::Alt);
    else if (modifier == "Super") bit = modifierMask(Modifier::Super);
    else return std::nullopt;
    if ((modifiers & bit) != 0) return std::nullopt;
    modifiers |= bit;
    if (next == std::string_view::npos) break;
    remainder.remove_prefix(next + 1);
  }
  return InputBinding::keyboard(*key, modifiers);
}

bool InputRouter::loadBindings(const std::filesystem::path& path) {
  resetDefaults();
  if (path.empty()) return false;

  std::ifstream input(path);
  if (!input) return false;

  struct PendingOverride {
    Action action{};
    std::size_t slot{};
    std::optional<InputBinding> binding;
  };
  std::array<std::optional<PendingOverride>, ActionCount * BindingSlots> overrides{};
  bool versionSeen = false;
  bool versionValid = true;
  std::string line;
  while (std::getline(input, line)) {
    auto text = trim(line);
    if (text.empty() || text.front() == '#' || text.front() == ';') continue;
    if (static_cast<unsigned char>(text.front()) == 0xef && text.size() >= 3 &&
        static_cast<unsigned char>(text[1]) == 0xbb &&
        static_cast<unsigned char>(text[2]) == 0xbf) {
      text = trim(text.substr(3));
      if (text.empty()) continue;
    }
    const auto separator = text.find('=');
    if (separator == std::string_view::npos) continue;
    const auto key = trim(text.substr(0, separator));
    const auto value = trim(text.substr(separator + 1));
    if (key == "version") {
      if (versionSeen || value != "1") versionValid = false;
      versionSeen = true;
      continue;
    }

    const auto slotSeparator = key.rfind('.');
    if (slotSeparator == std::string_view::npos) continue;
    const auto action = actionFromId(key.substr(0, slotSeparator));
    if (!action || isFixedRecoveryAction(*action)) continue;
    const auto slotText = key.substr(slotSeparator + 1);
    unsigned slot = 0;
    const auto parsedSlot = std::from_chars(slotText.data(), slotText.data() + slotText.size(), slot);
    if (parsedSlot.ec != std::errc{} || parsedSlot.ptr != slotText.data() + slotText.size() ||
        slot >= BindingSlots) {
      continue;
    }

    std::optional<InputBinding> binding;
    if (value != "none") {
      binding = parseBinding(value);
      if (!binding) continue;
    }
    const auto overrideIndex = index(*action) * BindingSlots + slot;
    overrides[overrideIndex] = PendingOverride{*action, slot, binding};
  }
  if (!input.eof() || !versionSeen || !versionValid) {
    resetDefaults();
    return false;
  }

  for (const auto& override : overrides) {
    if (!override) continue;
    if (!override->binding) {
      clearBinding(override->action, override->slot);
      continue;
    }
    // ReplaceExisting is deterministic for a file previously written by this
    // class, while rebind still rejects every collision with a recovery key.
    rebind(override->action, override->slot, *override->binding,
           ConflictPolicy::ReplaceExisting);
  }
  clearAll();
  return true;
}

bool InputRouter::saveBindings(const std::filesystem::path& path) const {
  if (path.empty()) return false;
  std::error_code error;
  const auto parent = path.parent_path();
  if (!parent.empty()) {
    std::filesystem::create_directories(parent, error);
    if (error) return false;
  }

  auto temporary = path;
  temporary += ".tmp";
  {
    std::ofstream output(temporary, std::ios::out | std::ios::trunc);
    if (!output) return false;
    output << "# KoaVoxel controls\nversion=1\n";
    for (std::size_t actionIndex = 0; actionIndex < ActionCount; ++actionIndex) {
      const auto action = static_cast<Action>(actionIndex);
      for (std::size_t slot = 0; slot < BindingSlots; ++slot) {
        output << actionId(action) << '.' << slot << '=';
        const auto& candidate = bindings_[actionIndex][slot];
        output << (candidate ? bindingText(*candidate) : std::string{"none"}) << '\n';
      }
    }
    output.flush();
    if (!output) {
      output.close();
      std::filesystem::remove(temporary, error);
      return false;
    }
    output.close();
    if (!output) {
      std::filesystem::remove(temporary, error);
      return false;
    }
  }

  if (replaceAtomically(temporary, path)) return true;
  std::filesystem::remove(temporary, error);
  return false;
}

bool InputRouter::bindingActive(const InputBinding& binding) const noexcept {
  if (binding.device == InputDevice::MouseWheel) return false;
  if (binding.modifiers != 0 && binding.modifiers != modifiers_) return false;
  const auto first = downInputs_.begin();
  const auto end = first + static_cast<std::ptrdiff_t>(downInputCount_);
  return std::find(first, end, PhysicalInput{binding.device, binding.code}) != end;
}

void InputRouter::recomputeHeld() noexcept {
  for (std::size_t actionIndex = 0; actionIndex < ActionCount; ++actionIndex) {
    const bool nowHeld = std::any_of(bindings_[actionIndex].begin(), bindings_[actionIndex].end(),
      [this](const std::optional<InputBinding>& candidate) {
        return candidate && bindingActive(*candidate);
      });
    if (nowHeld && !held_[actionIndex]) pressed_[actionIndex] = true;
    if (!nowHeld && held_[actionIndex]) released_[actionIndex] = true;
    held_[actionIndex] = nowHeld;
  }
}

void InputRouter::refreshAfterBindingChange() noexcept {
  // Keep the physical-down set so the key that completed a capture cannot be
  // rediscovered as a fresh press on the following frame. The rebound action
  // becomes held silently and will produce a normal press only after release.
  for (std::size_t actionIndex = 0; actionIndex < ActionCount; ++actionIndex) {
    held_[actionIndex] = std::any_of(bindings_[actionIndex].begin(), bindings_[actionIndex].end(),
      [this](const std::optional<InputBinding>& candidate) {
        return candidate && bindingActive(*candidate);
      });
  }
  pressed_.fill(false);
  released_.fill(false);
  newlyPressedBinding_.reset();
}

} // namespace koa::app
