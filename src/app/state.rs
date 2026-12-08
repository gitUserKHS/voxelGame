#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenState {
    Title,
    WorldSelect,
    Playing,
    Chat,
    Pause,
    Inventory,
    Trade,
    Journal,
    PhotoMode,
    Settings,
}

impl ScreenState {
    pub fn wants_cursor_grab(self) -> bool {
        matches!(self, ScreenState::Playing | ScreenState::PhotoMode)
    }

    pub fn pauses_world_sim(self) -> bool {
        !matches!(self, ScreenState::Playing | ScreenState::Chat)
    }
}
