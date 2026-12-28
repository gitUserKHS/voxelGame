#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenState {
    Title,
    WorldSelect,
    Playing,
    Chat,
    Pause,
    Inventory,
    Trade,
    /// City hall: economy, companies, politics and planning of one city.
    City,
    /// A storage box's contents next to the player's bag.
    Storage,
    /// Inscription table: carve runes into the held tool.
    Inscription,
    Journal,
    PhotoMode,
    Settings,
    /// The player died; the world waits for them to rise again.
    Death,
    /// Creative building tools.
    Toolbox,
}

impl ScreenState {
    /// Screens that always lock the cursor. Photo mode grabs it only while looking around.
    pub fn wants_cursor_grab(self) -> bool {
        matches!(self, ScreenState::Playing)
    }

    pub fn pauses_world_sim(self) -> bool {
        !matches!(self, ScreenState::Playing | ScreenState::Chat)
    }
}
