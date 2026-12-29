use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use winit::keyboard::KeyCode;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Action {
    MoveForward,
    MoveBackward,
    MoveLeft,
    MoveRight,
    MoveUp,
    MoveDown,
    Sprint,
    OpenChat,
    ToggleHud,
    ToggleInventory,
    Interact,
    DropItem,
    ToggleJournal,
    TogglePhotoMode,
    CapturePhoto,
    ToggleTimePause,
    StepTimeBack,
    StepTimeForward,
    CycleTimePreset,
    CycleWeather,
    ToggleDebugF3,
    ToggleCameraView,
    OpenCityHall,
    OpenToolbox,
}

impl Action {
    pub const ALL: [Action; 24] = [
        Action::MoveForward,
        Action::MoveBackward,
        Action::MoveLeft,
        Action::MoveRight,
        Action::MoveUp,
        Action::MoveDown,
        Action::Sprint,
        Action::OpenChat,
        Action::ToggleHud,
        Action::ToggleInventory,
        Action::Interact,
        Action::DropItem,
        Action::ToggleJournal,
        Action::TogglePhotoMode,
        Action::CapturePhoto,
        Action::ToggleTimePause,
        Action::StepTimeBack,
        Action::StepTimeForward,
        Action::CycleTimePreset,
        Action::CycleWeather,
        Action::ToggleDebugF3,
        Action::ToggleCameraView,
        Action::OpenCityHall,
        Action::OpenToolbox,
    ];

    pub fn label_ko(self) -> &'static str {
        match self {
            Action::MoveForward => "앞으로 이동",
            Action::MoveBackward => "뒤로 이동",
            Action::MoveLeft => "왼쪽 이동",
            Action::MoveRight => "오른쪽 이동",
            Action::MoveUp => "점프 / 더블탭 비행",
            Action::MoveDown => "웅크리기 / 하강",
            Action::Sprint => "달리기 / 빠른 비행",
            Action::OpenChat => "채팅 / 명령어 열기",
            Action::ToggleHud => "HUD 숨김 전환",
            Action::ToggleInventory => "인벤토리",
            Action::Interact => "차원문 / 주민 / 가축 / 탈것 상호작용",
            Action::DropItem => "선택한 아이템 버리기",
            Action::ToggleJournal => "탐험 일지",
            Action::TogglePhotoMode => "포토 모드",
            Action::CapturePhoto => "스크린샷 촬영",
            Action::ToggleTimePause => "시간 일시정지",
            Action::StepTimeBack => "시간 되감기",
            Action::StepTimeForward => "시간 앞당기기",
            Action::CycleTimePreset => "시간대 전환",
            Action::CycleWeather => "날씨 전환",
            Action::ToggleDebugF3 => "성능/디버그 표시",
            Action::ToggleCameraView => "1인칭 / 3인칭 시점 전환",
            Action::OpenCityHall => "시청 열기 (도시 시뮬)",
            Action::OpenToolbox => "설계 도구 (크리에이티브)",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ControlsConfig {
    pub bindings: HashMap<Action, String>,
}

impl Default for ControlsConfig {
    fn default() -> Self {
        let mut b = HashMap::new();
        b.insert(Action::MoveForward, "KeyW".into());
        b.insert(Action::MoveBackward, "KeyS".into());
        b.insert(Action::MoveLeft, "KeyA".into());
        b.insert(Action::MoveRight, "KeyD".into());
        b.insert(Action::MoveUp, "Space".into());
        b.insert(Action::MoveDown, "ShiftLeft".into());
        b.insert(Action::Sprint, "ControlLeft".into());
        b.insert(Action::OpenChat, "KeyT".into());
        b.insert(Action::ToggleHud, "F1".into());
        b.insert(Action::ToggleInventory, "KeyE".into());
        b.insert(Action::Interact, "KeyF".into());
        b.insert(Action::DropItem, "KeyQ".into());
        b.insert(Action::ToggleJournal, "KeyJ".into());
        b.insert(Action::TogglePhotoMode, "F6".into());
        b.insert(Action::CapturePhoto, "F2".into());
        b.insert(Action::ToggleTimePause, "KeyP".into());
        b.insert(Action::StepTimeBack, "BracketLeft".into());
        b.insert(Action::StepTimeForward, "BracketRight".into());
        b.insert(Action::CycleTimePreset, "KeyG".into());
        b.insert(Action::CycleWeather, "KeyY".into());
        b.insert(Action::ToggleDebugF3, "F3".into());
        b.insert(Action::ToggleCameraView, "F5".into());
        b.insert(Action::OpenCityHall, "KeyB".into());
        b.insert(Action::OpenToolbox, "KeyV".into());
        Self { bindings: b }
    }
}

impl ControlsConfig {
    pub fn load(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        let mut loaded: Self = toml::from_str(&raw).unwrap_or_default();
        if !loaded.bindings.contains_key(&Action::OpenChat)
            && loaded
                .bindings
                .get(&Action::CycleTimePreset)
                .map(|s| s.as_str())
                == Some("KeyT")
        {
            loaded.bindings.insert(Action::CycleTimePreset, "KeyG".into());
        }
        let def = Self::default();
        for (k, v) in def.bindings {
            loaded.bindings.entry(k).or_insert(v);
        }
        loaded
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, text)?;
        if path.exists() {
            let _ = fs::remove_file(path);
        }
        fs::rename(tmp, path)?;
        Ok(())
    }
}

pub fn keycode_to_str(code: KeyCode) -> Option<&'static str> {
    Some(match code {
        KeyCode::KeyA => "KeyA",
        KeyCode::KeyB => "KeyB",
        KeyCode::KeyC => "KeyC",
        KeyCode::KeyD => "KeyD",
        KeyCode::KeyE => "KeyE",
        KeyCode::KeyF => "KeyF",
        KeyCode::KeyG => "KeyG",
        KeyCode::KeyH => "KeyH",
        KeyCode::KeyI => "KeyI",
        KeyCode::KeyJ => "KeyJ",
        KeyCode::KeyK => "KeyK",
        KeyCode::KeyL => "KeyL",
        KeyCode::KeyM => "KeyM",
        KeyCode::KeyN => "KeyN",
        KeyCode::KeyO => "KeyO",
        KeyCode::KeyP => "KeyP",
        KeyCode::KeyQ => "KeyQ",
        KeyCode::KeyR => "KeyR",
        KeyCode::KeyS => "KeyS",
        KeyCode::KeyT => "KeyT",
        KeyCode::KeyU => "KeyU",
        KeyCode::KeyV => "KeyV",
        KeyCode::KeyW => "KeyW",
        KeyCode::KeyX => "KeyX",
        KeyCode::KeyY => "KeyY",
        KeyCode::KeyZ => "KeyZ",
        KeyCode::Space => "Space",
        KeyCode::ShiftLeft => "ShiftLeft",
        KeyCode::ShiftRight => "ShiftRight",
        KeyCode::ControlLeft => "ControlLeft",
        KeyCode::ControlRight => "ControlRight",
        KeyCode::BracketLeft => "BracketLeft",
        KeyCode::BracketRight => "BracketRight",
        KeyCode::Slash => "Slash",
        KeyCode::F1 => "F1",
        KeyCode::F2 => "F2",
        KeyCode::F3 => "F3",
        KeyCode::F4 => "F4",
        KeyCode::F5 => "F5",
        KeyCode::F6 => "F6",
        KeyCode::F7 => "F7",
        KeyCode::F8 => "F8",
        KeyCode::F9 => "F9",
        KeyCode::F12 => "F12",
        _ => return None,
    })
}

pub fn str_to_keycode(name: &str) -> Option<KeyCode> {
    Some(match name {
        "KeyA" => KeyCode::KeyA,
        "KeyB" => KeyCode::KeyB,
        "KeyC" => KeyCode::KeyC,
        "KeyD" => KeyCode::KeyD,
        "KeyE" => KeyCode::KeyE,
        "KeyF" => KeyCode::KeyF,
        "KeyG" => KeyCode::KeyG,
        "KeyH" => KeyCode::KeyH,
        "KeyI" => KeyCode::KeyI,
        "KeyJ" => KeyCode::KeyJ,
        "KeyK" => KeyCode::KeyK,
        "KeyL" => KeyCode::KeyL,
        "KeyM" => KeyCode::KeyM,
        "KeyN" => KeyCode::KeyN,
        "KeyO" => KeyCode::KeyO,
        "KeyP" => KeyCode::KeyP,
        "KeyQ" => KeyCode::KeyQ,
        "KeyR" => KeyCode::KeyR,
        "KeyS" => KeyCode::KeyS,
        "KeyT" => KeyCode::KeyT,
        "KeyU" => KeyCode::KeyU,
        "KeyV" => KeyCode::KeyV,
        "KeyW" => KeyCode::KeyW,
        "KeyX" => KeyCode::KeyX,
        "KeyY" => KeyCode::KeyY,
        "KeyZ" => KeyCode::KeyZ,
        "Space" => KeyCode::Space,
        "ShiftLeft" => KeyCode::ShiftLeft,
        "ShiftRight" => KeyCode::ShiftRight,
        "ControlLeft" => KeyCode::ControlLeft,
        "ControlRight" => KeyCode::ControlRight,
        "BracketLeft" => KeyCode::BracketLeft,
        "BracketRight" => KeyCode::BracketRight,
        "Slash" => KeyCode::Slash,
        "F1" => KeyCode::F1,
        "F2" => KeyCode::F2,
        "F3" => KeyCode::F3,
        "F4" => KeyCode::F4,
        "F5" => KeyCode::F5,
        "F6" => KeyCode::F6,
        "F7" => KeyCode::F7,
        "F8" => KeyCode::F8,
        "F9" => KeyCode::F9,
        "F12" => KeyCode::F12,
        _ => return None,
    })
}

pub struct InputState {
    pub held_keys: HashSet<KeyCode>,
    pub pressed_keys: HashSet<KeyCode>,
    pub mouse_delta: (f64, f64),
    pub scroll_y: f32,
    pub left_pressed: bool,
    pub right_pressed: bool,
    pub middle_pressed: bool,
    pub left_held: bool,
    attack_held: bool,
    pub right_held: bool,
    pub cursor_grabbed: bool,
}

impl Default for InputState {
    fn default() -> Self {
        Self {
            held_keys: HashSet::new(),
            pressed_keys: HashSet::new(),
            mouse_delta: (0.0, 0.0),
            scroll_y: 0.0,
            left_pressed: false,
            right_pressed: false,
            middle_pressed: false,
            left_held: false,
            attack_held: false,
            right_held: false,
            cursor_grabbed: false,
        }
    }
}

impl InputState {
    /// Forgets every held key and button, for when the window loses focus.
    pub fn release_all(&mut self) {
        self.held_keys.clear();
        self.left_held = false;
        self.attack_held = false;
        self.right_held = false;
        self.end_frame();
    }

    /// Once this press targets a creature, knockback or death must not expose a mining repeat.
    pub fn may_mine(&mut self, entity_target: bool) -> bool {
        if self.left_pressed || !self.left_held {
            self.attack_held = false;
        }
        self.attack_held |= entity_target && (self.left_pressed || self.left_held);
        !self.attack_held
    }

    pub fn end_frame(&mut self) {
        self.pressed_keys.clear();
        self.mouse_delta = (0.0, 0.0);
        self.scroll_y = 0.0;
        self.left_pressed = false;
        self.right_pressed = false;
        self.middle_pressed = false;
    }

    pub fn action_held(&self, controls: &ControlsConfig, action: Action) -> bool {
        controls
            .bindings
            .get(&action)
            .and_then(|s| str_to_keycode(s))
            .is_some_and(|k| self.held_keys.contains(&k))
    }

    pub fn action_pressed(&self, controls: &ControlsConfig, action: Action) -> bool {
        controls
            .bindings
            .get(&action)
            .and_then(|s| str_to_keycode(s))
            .is_some_and(|k| self.pressed_keys.contains(&k))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attack_never_becomes_mining_until_next_press() {
        let mut input = InputState::default();
        input.left_held = true;
        input.left_pressed = true;
        assert!(!input.may_mine(true));
        input.end_frame();
        for _ in 0..60 {
            assert!(!input.may_mine(false));
        }
        input.left_pressed = true; // released and pressed again between frames
        assert!(input.may_mine(false));
        input.end_frame();
        assert!(input.may_mine(false));
        assert!(!input.may_mine(true));
        input.release_all();
        assert!(input.may_mine(false));
    }
}
