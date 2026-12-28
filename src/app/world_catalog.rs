use crate::game::drops::DroppedItems;
use crate::game::items::WorldMode;
use crate::game::player::{HotbarState, MovementMode};
use crate::game::homestead::Homestead;
use crate::game::weather::WeatherState;
use crate::world::adventure::JournalState;
use crate::world::dimension::DimensionId;
use crate::world::terrain::{CityRule, TerrainPreset};
use crate::world::types::DVec3;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorldMeta {
    pub id: String,
    pub name: String,
    #[serde(serialize_with = "serialize_seed", deserialize_with = "deserialize_seed")]
    pub seed: u64,
    pub preset: TerrainPreset,
    #[serde(default)]
    pub mode: WorldMode,
    /// Which cities the terrain holds. Worlds saved before City mode keep their old ones.
    #[serde(default)]
    pub cities: CityRule,
    pub last_played_secs: u64,
}

fn serialize_seed<S: serde::Serializer>(seed: &u64, serializer: S) -> Result<S::Ok, S::Error> {
    match i64::try_from(*seed) {
        Ok(value) => serializer.serialize_i64(value),
        Err(_) => serializer.serialize_str(&seed.to_string()),
    }
}

fn deserialize_seed<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Seed {
        Number(u64),
        Decimal(String),
    }
    match Seed::deserialize(deserializer)? {
        Seed::Number(value) => Ok(value),
        Seed::Decimal(value) => value.parse().map_err(serde::de::Error::custom),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SessionSave {
    pub pos: [f64; 3],
    pub yaw: f64,
    pub pitch: f64,
    pub ticks: f64,
    pub movement_mode: MovementMode,
    pub hotbar: HotbarState,
    pub weather: WeatherState,
    #[serde(default)]
    pub dimension: DimensionId,
    #[serde(default)]
    pub homestead: Homestead,
    #[serde(default)]
    pub dropped_items: DroppedItems,
    #[serde(default)]
    pub gamerules: crate::game::commands::GameRules,
    /// Respawn point set with `/spawnpoint`.
    #[serde(default)]
    pub custom_spawn: Option<[f64; 3]>,
}

impl WorldMeta {
    /// City rule for a world created now in `mode`.
    pub fn cities_for(mode: WorldMode) -> CityRule {
        if mode.city() { CityRule::Metropolis } else { CityRule::None }
    }
}

impl SessionSave {
    pub fn position(&self) -> DVec3 {
        DVec3::new(self.pos[0], self.pos[1], self.pos[2])
    }
}

pub fn worlds_root(app_root: &Path) -> PathBuf {
    app_root.join("worlds")
}

pub fn derive_seed(seed_input: &str) -> u64 {
    let trimmed = seed_input.trim();
    if trimmed.is_empty() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x4B4F_4156_2026);
        return crate::world::terrain::hash64(now);
    }
    if let Ok(num) = trimmed.parse::<u64>() {
        return num;
    }
    let mut h = 0xcbf29ce484222325_u64;
    for b in trimmed.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn list_worlds(app_root: &Path) -> Vec<WorldMeta> {
    list_folder(&worlds_root(app_root))
}

/// Worlds waiting in the trash, newest first.
pub fn list_deleted(app_root: &Path) -> Vec<WorldMeta> {
    list_folder(&trash_root(app_root))
}

fn list_folder(root: &Path) -> Vec<WorldMeta> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut list = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let id = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        if id == "default" || id.is_empty() {
            continue;
        }
        let meta_path = path.join("world.toml");
        if let Ok(raw) = fs::read_to_string(&meta_path) {
            if let Ok(mut meta) = toml::from_str::<WorldMeta>(&raw) {
                meta.id.clone_from(&id);
                list.push(meta);
                continue;
            }
        }
        // Adopt natural-v2 or any existing folder cleanly
        list.push(WorldMeta {
            id: id.clone(),
            name: if id == "natural-v2" {
                "코아의 첫 번째 월드".into()
            } else {
                id
            },
            seed: 424242,
            preset: TerrainPreset::Balanced,
            mode: WorldMode::Creative,
            cities: CityRule::Scattered,
            last_played_secs: 0,
        });
    }
    list.sort_by(|a, b| b.last_played_secs.cmp(&a.last_played_secs));
    list
}

pub fn save_world_meta(app_root: &Path, meta: &WorldMeta) -> std::io::Result<()> {
    let dir = worlds_root(app_root).join(&meta.id);
    fs::create_dir_all(&dir)?;
    let path = dir.join("world.toml");
    let tmp = dir.join("world.toml.tmp");
    let text = toml::to_string_pretty(meta).map_err(std::io::Error::other)?;
    fs::write(&tmp, text)?;
    fs::rename(tmp, path)?;
    Ok(())
}

pub fn load_session(world_dir: &Path) -> Option<SessionSave> {
    let raw = fs::read_to_string(world_dir.join("session.toml")).ok()?;
    toml::from_str(&raw).ok()
}

pub fn save_session(world_dir: &Path, session: &SessionSave) -> std::io::Result<()> {
    fs::create_dir_all(world_dir)?;
    let path = world_dir.join("session.toml");
    let tmp = world_dir.join("session.toml.tmp");
    let text = toml::to_string_pretty(session).map_err(std::io::Error::other)?;
    fs::write(&tmp, text)?;
    fs::rename(tmp, path)?;
    Ok(())
}

pub fn load_journal(world_dir: &Path) -> JournalState {
    let Ok(raw) = fs::read_to_string(world_dir.join("journal.toml")) else {
        return JournalState::default();
    };
    toml::from_str(&raw).unwrap_or_default()
}

pub fn save_journal(world_dir: &Path, journal: &JournalState) -> std::io::Result<()> {
    fs::create_dir_all(world_dir)?;
    let path = world_dir.join("journal.toml");
    let tmp = world_dir.join("journal.toml.tmp");
    let text = toml::to_string_pretty(journal).map_err(std::io::Error::other)?;
    fs::write(&tmp, text)?;
    fs::rename(tmp, path)?;
    Ok(())
}

/// Copies the saved session aside once, before an upgrade drops part of it.
pub fn backup_session(world_dir: &Path, tag: &str) -> bool {
    let (from, to) = (world_dir.join("session.toml"), world_dir.join(format!("session.{tag}.toml")));
    if from.exists() && !to.exists() {
        if let Err(err) = fs::copy(&from, &to) {
            log::warn!("Could not back up {}: {err}", from.display());
            return false;
        }
    }
    true
}

/// Longest world name kept, in characters.
pub const WORLD_NAME_LIMIT: usize = 32;

/// `name` trimmed and shortened for a world list, or `fallback` if nothing is left.
pub fn clean_world_name(name: &str, fallback: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).take(WORLD_NAME_LIMIT).collect();
    let name = name.trim();
    if name.is_empty() { fallback.to_string() } else { name.to_string() }
}

/// Deleted worlds wait here until they are restored or removed for good.
pub fn trash_root(app_root: &Path) -> PathBuf {
    app_root.join("deleted_worlds")
}

/// Whether `id` names one plain folder, so joining it can never leave the worlds root.
fn plain_folder(id: &str) -> bool {
    let mut parts = Path::new(id).components();
    matches!((parts.next(), parts.next()), (Some(std::path::Component::Normal(p)), None) if p == id)
}

/// Moves folder `id` from one root to the other and returns the name it has there.
fn move_world(from: &Path, to: &Path, id: &str) -> std::io::Result<String> {
    if !plain_folder(id) || !from.join(id).is_dir() {
        return Err(std::io::Error::new(std::io::ErrorKind::NotFound, format!("no world folder {id:?}")));
    }
    fs::create_dir_all(to)?;
    let name = (1..).map(|n| if n == 1 { id.to_string() } else { format!("{id}-{n}") })
        .find(|name| !to.join(name).exists()).unwrap_or_default();
    fs::rename(from.join(id), to.join(&name))?;
    Ok(name)
}

/// Moves a world out of the list. Its files stay until `purge_world`.
pub fn delete_world(app_root: &Path, id: &str) -> std::io::Result<String> {
    move_world(&worlds_root(app_root), &trash_root(app_root), id)
}

/// Brings a deleted world back and returns its id, which changes if the old one is taken.
pub fn restore_world(app_root: &Path, id: &str) -> std::io::Result<String> {
    move_world(&trash_root(app_root), &worlds_root(app_root), id)
}

/// Removes a deleted world for good. This can take a while for a large world.
pub fn purge_world(app_root: &Path, id: &str) -> std::io::Result<()> {
    if !plain_folder(id) {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, format!("bad world folder {id:?}")));
    }
    fs::remove_dir_all(trash_root(app_root).join(id))
}
