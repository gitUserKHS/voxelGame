#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use glam::Vec3;
use koa_voxel::app::input::{Action, ControlsConfig, InputState};
use koa_voxel::app::settings::{app_data_root, CloudStyle, Settings};
use koa_voxel::app::state::ScreenState;
use koa_voxel::app::world_catalog::{
    backup_session, clean_world_name, delete_world, list_deleted, purge_world, restore_world,
    derive_seed, list_worlds, load_journal, load_session, save_journal, save_session,
    save_world_meta, worlds_root, SessionSave, WorldMeta,
};
use koa_voxel::audio::{AudioCue, AudioEngine, FootSurface, Soundscape};
use koa_voxel::game::clock::{world_daylight_from_ticks, world_sun_direction_from_ticks, WorldClock};
use koa_voxel::game::commands::{execute_chat_input, CommandContext, GameRules};
use koa_voxel::game::drops::DroppedItems;
use koa_voxel::game::entities::{EntityManager, EntityVertex};
use koa_voxel::game::gates::{is_gate_block, Gate, GateResonance};
use koa_voxel::game::homestead::{Homestead, MAX_HEALTH, MAX_HUNGER, MAX_STAMINA, OFFERS};
use koa_voxel::game::items::{self, item, EquipSlot, ItemId, ItemStack, NearbyStations, WorldMode, RECIPES};
use koa_voxel::game::photo::{next_photo_path, save_rgba_png, PhotoModeState};
use koa_voxel::game::economy::{absolute_hour, activity_at, hour_of_day, Activity, EconomyEvent, Good, Job, VillageEconomy};
use koa_voxel::game::quests::{bow_power, treasure_loot, Arrow, Challenge, FishingLine};
use koa_voxel::game::player::{
    camera_basis, move_player_in_world_with_sneak, player_overlaps_block, third_person_camera,
    CameraView, HotbarState, MovementMode, PlayerCollisionConfig, PlayerMovementState,
};
use koa_voxel::game::weather::WeatherController;
use koa_voxel::render::atmosphere::generate_voxel_clouds;
use koa_voxel::render::item_models::{emit_drop, HeldView, ItemMesh};
use koa_voxel::render::renderer::Renderer;
use koa_voxel::render::ui::{build_ui, configure_korean_fonts, AdventureUi, PlayHud, WorldDialog, UiCommand, UiState};
use koa_voxel::world::adventure::{JournalState, LandmarkManifest, PhotoRecord};
use koa_voxel::world::block::{
    block_id, BedPart, is_bed, is_bucket, is_climbable, is_flora, is_fluid, is_lava, is_lava_source, is_replaceable_flora,
    is_water, is_water_or_waterlogged, is_water_source, needs_support, BlockRegistry, is_circuit,
};
use koa_voxel::game::alchemy::{Effect, Rune};
use koa_voxel::world::terrain::hash64;
use koa_voxel::world::dimension::DimensionId;
use koa_voxel::world::fluids::FluidSimulator;
use koa_voxel::world::random_tick::RandomTicker;
use koa_voxel::world::storage::RegionStorage;
use koa_voxel::world::streaming::WorldStreamer;
use koa_voxel::world::structures::StructureManifest;
use koa_voxel::world::metro;
use koa_voxel::world::terrain::{find_world_spawn, Biome, CityRule, ScenicSpawn, TerrainPreset};
use koa_voxel::world::types::{DVec3, IVec3, SectionCoord, WORLD_COORD_LIMIT};
use koa_voxel::world::world::{BlockBatchStatus, BlockEdit, RaycastHit, RaycastMode, World};
use koa_voxel::world::structures::locate_nearest_structure;
use log::{LevelFilter, Metadata, Record};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

mod play;
use play::Play;

struct FileLogger {
    file: Mutex<File>,
}

impl log::Log for FileLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= log::Level::Info
    }

    fn log(&self, record: &Record) {
        if self.enabled(record.metadata()) {
            if let Ok(mut f) = self.file.lock() {
                let _ = writeln!(f, "[{}] {}", record.level(), record.args());
                let _ = f.flush();
            }
        }
    }

    fn flush(&self) {
        if let Ok(mut f) = self.file.lock() {
            let _ = f.flush();
        }
    }
}

fn init_logging(app_root: &std::path::Path) {
    let logs_dir = app_root.join("logs");
    let _ = fs::create_dir_all(&logs_dir);
    let log_path = logs_dir.join("latest.log");
    if let Ok(file) = OpenOptions::new().create(true).write(true).truncate(true).open(&log_path) {
        let logger = Box::new(FileLogger {
            file: Mutex::new(file),
        });
        let _ = log::set_boxed_logger(logger);
        log::set_max_level(LevelFilter::Info);
    }

    std::panic::set_hook(Box::new(|info| {
        log::error!("PANIC: {info}");
    }));
}

/// egui-winit shows the OS pointer when it receives a visible cursor icon.
/// Keep its cursor cache in sync with winit's mouse grab, including photo look.
fn window_cursor(grabbed: bool, requested: egui::CursorIcon) -> egui::CursorIcon {
    if grabbed { egui::CursorIcon::None } else { requested }
}

struct VerifyMode {
    out_dir: PathBuf,
    step: usize,
    last: usize,
    sub_frame: usize,
    warmup_start: Option<Instant>,
    teleport_start: Option<Instant>,
    done: bool,
}

struct AppRuntime {
    app_root: PathBuf,
    settings_path: PathBuf,
    controls_path: PathBuf,
    settings: Settings,
    controls: ControlsConfig,
    blocks: Arc<BlockRegistry>,

    worlds: Vec<WorldMeta>,
    active_meta: WorldMeta,
    dimension: DimensionId,
    world: Arc<World>,
    streamer: WorldStreamer,
    fluids: FluidSimulator,
    random_ticker: RandomTicker,
    gamerules: GameRules,
    custom_spawn: Option<DVec3>,
    attack_cooldown: f64,
    stamina: f32,
    damage_cooldown: f32,
    stagger: DVec3,
    homestead: Homestead,
    dropped_items: DroppedItems,
    mining: Option<(IVec3, ItemId, ItemId, f32)>,
    mining_fraction: f32,
    hand_swing: f32,
    sprint_exhausted: bool,
    crop_seconds: f32,
    /// Accumulated survival effort that drains hunger.
    exhaustion: f32,
    /// Seconds since the last hunger regeneration/starvation step.
    vitals_timer: f32,
    stations: NearbyStations,
    station_scan_timer: f32,
    /// Streamer scan generation whose retain set the renderer last applied.
    retained_scan: u64,
    night_warned: Option<u64>,
    dawn: u64,
    gate: GateResonance,
    interact_prompt: Option<String>,
    trader: Option<u64>,
    entities: EntityManager,
    entity_verts: Vec<EntityVertex>,
    held_mesh: ItemMesh,
    entity_indices: Vec<u32>,
    portal_cooldown: f32,
    hide_hud: bool,
    break_repeat_timer: f64,
    place_repeat_timer: f64,

    player_pos: DVec3,
    player_vel_xz: (f32, f32),
    last_biome: Option<Biome>,
    footstep_accum: f64,
    yaw: f64,
    pitch: f64,
    movement: PlayerMovementState,
    collision_cfg: PlayerCollisionConfig,
    hotbar: HotbarState,
    clock: WorldClock,
    weather: WeatherController,
    journal: JournalState,
    photo: PhotoModeState,
    sky_seconds: f64,
    last_cloud_gen_time: f64,

    screen: ScreenState,
    prev_screen_before_settings: ScreenState,
    ui_state: UiState,
    input: InputState,
    last_pressed_key: Option<KeyCode>,

    audio: AudioEngine,
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    egui_state: Option<egui_winit::State>,
    block_icons: Vec<egui::TextureHandle>,

    last_frame: Instant,
    last_autosave: Instant,
    fps_smooth: f32,
    frame_ms_smooth: f32,
    pending_photo_capture: bool,
    /// Capture the next photo without the egui overlay.
    photo_capture_clean: bool,
    /// Right button held in photo mode: the cursor is grabbed for looking around.
    photo_looking: bool,
    camera: CameraView,
    arrows: Vec<Arrow>,
    bow_charge: f32,
    fishing: Option<FishingLine>,
    /// Nearest structure for the explorer compass: label and anchor.
    compass_target: Option<(&'static str, IVec3)>,
    compass_timer: f32,
    spyglass_time: f32,
    challenge_seen_dim: Option<DimensionId>,
    economy_timer: f32,
    city_timer: f32,
    city_build_timer: f32,
    city_build_cursor: usize,
    /// Whether streaming knows how tall the city's buildings have grown.
    city_ready: bool,
    /// City whose hall screen is open.
    city_view: Option<usize>,
    /// City the player is standing in.
    city_inside: Option<[i32; 3]>,
    /// Storage box whose screen is open.
    storage_open: Option<IVec3>,
    /// Verification gallery anchors.
    gallery_storage: IVec3,
    gallery_table: IVec3,
    /// Inscription table whose screen is open.
    inscription_table: Option<IVec3>,
    /// Pressure plates held down, with seconds left before they release.
    pressed_plates: Vec<(IVec3, f32)>,
    /// Breath left underwater (seconds).
    air: f32,
    drown_timer: f32,
    mending_timer: f32,
    /// Lit blast barrels and the seconds left on their fuse.
    fuses: Vec<(IVec3, f32)>,
    gliding: bool,
    glide_distance: f64,
    /// Active night raid: village center and the wraiths sent against it.
    raid: Option<([i32; 3], Vec<u64>)>,
    /// World weather saved when photo mode starts; photo previews never change the real world.
    photo_weather_backup: Option<koa_voxel::game::weather::WeatherState>,
    /// Effects, building tools, traffic, night events and death.
    play: Play,
    verify: Option<VerifyMode>,
    verify_scenic: bool,
}

impl AppRuntime {
    fn new(verify_dir: Option<PathBuf>) -> Self {
        let app_root = app_data_root();
        init_logging(&app_root);
        log::info!("KoaVoxel pure Rust starting...");

        let settings_path = app_root.join("settings.toml");
        let controls_path = app_root.join("controls.toml");
        let mut settings = Settings::load(&settings_path);
        if verify_dir.is_some() {
            settings.fullscreen = false;
            settings.vsync = false;
            settings.view_radius = 8;
        }
        let controls = ControlsConfig::load(&controls_path);
        let blocks = Arc::new(BlockRegistry::new());

        let mut worlds = list_worlds(&app_root);
        let ui_state = UiState {
            deleted_worlds: if verify_dir.is_some() { Vec::new() } else { list_deleted(&app_root) },
            ..UiState::default()
        };
        let active_meta = if verify_dir.is_some() {
            WorldMeta {
                id: "verify-scenic".into(),
                name: "시네마틱 검증 월드".into(),
                seed: 424242,
                preset: TerrainPreset::Grand,
                mode: WorldMode::Creative,
                cities: CityRule::None,
                last_played_secs: 0,
            }
        } else if let Some(first) = worlds.first() {
            first.clone()
        } else {
            let meta = first_world();
            let _ = save_world_meta(&app_root, &meta);
            worlds.push(meta.clone());
            meta
        };

        let world_dir = worlds_root(&app_root).join(&active_meta.id);
        let (dimension, world, streamer, player_pos, yaw, pitch, movement, hotbar, clock, weather, journal, entities, homestead, dropped_items, gamerules, custom_spawn) =
            open_world_instance(&active_meta, &world_dir, &blocks, verify_dir.is_some());

        let screen = if verify_dir.is_some() {
            ScreenState::Playing
        } else {
            ScreenState::Title
        };

        Self {
            app_root,
            settings_path,
            controls_path,
            settings,
            controls,
            blocks,
            worlds,
            active_meta,
            dimension,
            world,
            streamer,
            fluids: FluidSimulator::new(),
            random_ticker: RandomTicker::new(),
            gamerules,
            custom_spawn,
            attack_cooldown: 0.0,
            stamina: MAX_STAMINA,
            damage_cooldown: 0.0,
            stagger: DVec3::default(),
            dawn: homestead.dawns,
            play: Play::with_health(homestead.health),
            homestead,
            dropped_items,
            mining: None,
            mining_fraction: 0.0,
            hand_swing: 0.0,
            sprint_exhausted: false,
            crop_seconds: 0.0,
            exhaustion: 0.0,
            vitals_timer: 0.0,
            stations: NearbyStations::default(),
            station_scan_timer: 0.0,
            retained_scan: u64::MAX,
            night_warned: None,
            gate: GateResonance::default(),
            trader: None,
            interact_prompt: None,
            entities,
            entity_verts: Vec::new(),
            held_mesh: ItemMesh::default(),
            entity_indices: Vec::new(),
            portal_cooldown: 0.0,
            hide_hud: false,
            break_repeat_timer: 0.0,
            place_repeat_timer: 0.0,
            player_pos,
            player_vel_xz: (0.0, 0.0),
            last_biome: None,
            footstep_accum: 0.0,
            yaw,
            pitch,
            movement,
            collision_cfg: PlayerCollisionConfig::default(),
            hotbar,
            clock,
            weather,
            journal,
            photo: PhotoModeState::default(),
            sky_seconds: 0.0,
            last_cloud_gen_time: -100.0,
            screen,
            prev_screen_before_settings: ScreenState::Title,
            ui_state,
            input: InputState::default(),
            last_pressed_key: None,
            audio: AudioEngine::try_new(),
            window: None,
            renderer: None,
            egui_state: None,
            block_icons: Vec::new(),
            last_frame: Instant::now(),
            last_autosave: Instant::now(),
            fps_smooth: 60.0,
            frame_ms_smooth: 16.6,
            pending_photo_capture: false,
            photo_capture_clean: false,
            photo_looking: false,
            camera: CameraView::FirstPerson,
            arrows: Vec::new(),
            bow_charge: 0.0,
            fishing: None,
            compass_target: None,
            compass_timer: 0.0,
            spyglass_time: 0.0,
            challenge_seen_dim: None,
            economy_timer: 0.0,
            city_timer: 0.0,
            city_build_timer: 0.0,
            city_build_cursor: 0,
            city_ready: false,
            city_view: None,
            city_inside: None,
            storage_open: None,
            gallery_storage: IVec3::default(),
            gallery_table: IVec3::default(),
            inscription_table: None,
            pressed_plates: Vec::new(),
            air: MAX_AIR,
            drown_timer: 0.0,
            mending_timer: 0.0,
            fuses: Vec::new(),
            gliding: false,
            glide_distance: 0.0,
            raid: None,
            photo_weather_backup: None,
            verify_scenic: false,
            verify: verify_dir.map(|out_dir| VerifyMode {
                out_dir,
                step: 0,
                last: usize::MAX,
                sub_frame: 0,
                warmup_start: None,
                teleport_start: None,
                done: false,
            }),
        }
    }

    fn save_all(&mut self) -> bool {
        if self.verify.is_some() {
            return true;
        }
        // Leaving from the death screen counts as getting up again.
        self.respawn();
        if !self.save_regions() {
            return false;
        }
        if let Err(err) = self.write_session() {
            log::error!("Could not save world session: {err}");
            self.ui_state.show_toast("월드 진행 상태를 저장하지 못했어. 저장 공간을 확인해 줘.");
            return false;
        }
        let _ = self.settings.save(&self.settings_path);
        let _ = self.controls.save(&self.controls_path);
        true
    }

    /// Writes everything about the world except its blocks.
    fn write_session(&mut self) -> std::io::Result<()> {
        let world_dir = worlds_root(&self.app_root).join(&self.active_meta.id);
        self.record_livestock();
        self.homestead.dawns = self.dawn;
        let session = SessionSave {
            pos: [self.player_pos.x, self.player_pos.y, self.player_pos.z],
            yaw: self.yaw,
            pitch: self.pitch,
            ticks: self.clock.ticks(),
            movement_mode: self.movement.mode,
            hotbar: self.hotbar.clone(),
            // Photo mode only previews weather; the real one waits in the backup.
            weather: self.photo_weather_backup.clone().unwrap_or_else(|| self.weather.state().clone()),
            dimension: self.dimension,
            homestead: self.homestead.clone(),
            dropped_items: self.dropped_items.clone(),
            gamerules: self.gamerules.clone(),
            custom_spawn: self.custom_spawn.map(|p| [p.x, p.y, p.z]),
        };
        self.active_meta.last_played_secs = now_secs();
        save_session(&world_dir, &session)?;
        save_journal(&world_dir, &self.journal)?;
        save_world_meta(&self.app_root, &self.active_meta)
    }

    fn save_regions(&mut self) -> bool {
        if self.verify.is_some() || self.streamer.flush_all_dirty_sync(&self.world) {
            return true;
        }
        self.ui_state.show_toast("월드 블록 저장에 실패했어. 저장 공간을 확인한 뒤 다시 시도해 줘.");
        false
    }

    fn record_livestock(&mut self) {
        if self.dimension == DimensionId::Overworld {
            self.homestead.livestock = self.entities.livestock();
            self.homestead.companions = self.entities.companions();
        }
    }

    // Coordinates and entity IDs belong to one world and dimension only.
    fn clear_local_events(&mut self) {
        self.city_ready = false;
        self.city_inside = None;
        self.city_view = None;
        self.city_timer = 0.0;
        self.city_build_cursor = 0;
        self.ui_state.city_policy = None;
        self.play.leave_area();
        self.raid = None;
        self.storage_open = None;
        self.inscription_table = None;
        self.pressed_plates.clear();
        self.fuses.clear();
        self.arrows.clear();
        self.fishing = None;
        self.compass_target = None;
        self.compass_timer = 0.0;
    }

    fn switch_world(&mut self, meta: WorldMeta) {
        if self.save_all() {
            self.open_world(meta, false);
        }
    }

    fn refresh_worlds(&mut self) {
        self.worlds = list_worlds(&self.app_root);
        self.ui_state.deleted_worlds = list_deleted(&self.app_root);
        self.ui_state.show_deleted &= !self.ui_state.deleted_worlds.is_empty();
    }

    /// Changes a world's name or mode. The terrain itself never changes.
    fn edit_world(&mut self, id: &str, name: &str, mode: WorldMode) {
        let active = self.active_meta.id == id;
        let found = if active { Some(self.active_meta.clone()) } else { self.worlds.iter().find(|w| w.id == id).cloned() };
        let Some(mut meta) = found else { return };
        // City worlds have their own terrain, so nothing turns into or out of one.
        let new_mode = if meta.mode.city() || mode.city() { meta.mode } else { mode };
        let reload = active && new_mode != meta.mode;
        if reload && !self.save_all() {
            return;
        }
        meta.name = clean_world_name(name, &meta.name);
        meta.mode = new_mode;
        if let Err(err) = save_world_meta(&self.app_root, &meta) {
            log::error!("Could not save world {id}: {err}");
            self.ui_state.show_toast("바꾼 내용을 저장하지 못했어. 저장 공간을 확인해 줘.");
            return;
        }
        if reload {
            self.open_world(meta, false);
            self.screen = ScreenState::WorldSelect;
            self.sync_cursor_grab();
        } else if active {
            self.active_meta = meta;
        }
        self.refresh_worlds();
        self.ui_state.show_toast("월드를 바꿨어.");
    }

    /// Moves a world to the trash. If it is the open one, another world is opened first.
    fn delete_world(&mut self, id: &str) {
        if self.active_meta.id == id {
            if !self.save_all() {
                return;
            }
            let next = self.worlds.iter().find(|w| w.id != id).cloned().unwrap_or_else(|| {
                WorldMeta { id: format!("world-{}", now_secs()), name: "새 월드".into(), seed: derive_seed(""), ..first_world() }
            });
            if let Err(err) = save_world_meta(&self.app_root, &next) {
                log::error!("Could not save world {}: {err}", next.id);
                self.ui_state.show_toast("다른 월드를 열지 못해서 지우지 않았어.");
                return;
            }
            // Opening the next world stops every thread that still writes to this one.
            self.open_world(next, false);
            self.screen = ScreenState::WorldSelect;
            self.sync_cursor_grab();
        }
        match delete_world(&self.app_root, id) {
            Ok(_) => self.ui_state.show_toast("월드를 휴지통으로 옮겼어. 되살릴 수 있어."),
            Err(err) => {
                log::error!("Could not delete world {id}: {err}");
                self.ui_state.show_toast("월드를 지우지 못했어. 다른 프로그램이 폴더를 쓰고 있을 수 있어.");
            }
        }
        self.refresh_worlds();
    }

    /// Loads `meta` and resets everything that belonged to the previous world.
    fn open_world(&mut self, meta: WorldMeta, skip_storage: bool) {
        self.clear_local_events();
        self.active_meta = meta;
        let world_dir = worlds_root(&self.app_root).join(&self.active_meta.id);
        let (dim, world, streamer, pos, yaw, pitch, movement, hotbar, clock, weather, journal, entities, homestead, dropped_items, gamerules, custom_spawn) =
            open_world_instance(&self.active_meta, &world_dir, &self.blocks, skip_storage);
        self.dimension = dim;
        self.world = world;
        self.streamer = streamer;
        self.fluids.clear();
        self.random_ticker = RandomTicker::new();
        self.gamerules = gamerules;
        self.custom_spawn = custom_spawn;
        self.play = Play::with_health(homestead.health);
        self.photo_weather_backup = None;
        self.entities = entities;
        self.dawn = homestead.dawns;
        self.homestead = homestead;
        self.dropped_items = dropped_items;
        self.mining = None;
        self.mining_fraction = 0.0;
        self.hand_swing = 0.0;
        self.attack_cooldown = 0.0;
        self.break_repeat_timer = 0.0;
        self.place_repeat_timer = 0.0;
        self.sprint_exhausted = false;
        self.stamina = MAX_STAMINA;
        self.exhaustion = 0.0;
        self.vitals_timer = 0.0;
        self.stations = NearbyStations::default();
        self.retained_scan = u64::MAX;
        self.night_warned = None;
        self.damage_cooldown = 0.0;
        self.stagger = DVec3::default();
        self.crop_seconds = 0.0;
        self.gate = GateResonance::default();
        self.trader = None;
        self.portal_cooldown = 0.0;
        self.player_pos = pos;
        self.player_vel_xz = (0.0, 0.0);
        self.last_biome = None;
        self.footstep_accum = 0.0;
        self.yaw = yaw;
        self.pitch = pitch;
        self.movement = movement;
        self.hotbar = hotbar;
        self.clock = clock;
        self.weather = weather;
        self.journal = journal;
        self.worlds = list_worlds(&self.app_root);
        if let Some(r) = &mut self.renderer {
            r.clear_chunks();
        }
        self.screen = ScreenState::Playing;
        self.sync_cursor_grab();
    }

    fn switch_dimension(&mut self, target: DimensionId) {
        if self.dimension == target {
            return;
        }
        if self.verify.is_none() && self.dimension != DimensionId::Overworld && target != DimensionId::Overworld {
            return;
        }
        if !self.save_regions() {
            self.portal_cooldown = 3.0;
            return;
        }
        self.record_livestock();
        let world_dir = worlds_root(&self.app_root).join(&self.active_meta.id);
        let (world, streamer, spawn) = build_world_for_dimension(
            &self.active_meta,
            &world_dir,
            &self.blocks,
            target,
            self.verify.is_some(),
        );
        let return_pos = if target == DimensionId::Overworld && self.verify.is_none() {
            self.homestead.overworld_return.take().map(|[x, y, z]| DVec3::new(x, y, z))
        } else { None };
        let safe_pos = world.ensure_safe_spawn_position(
            &self.blocks,
            return_pos.unwrap_or(spawn.position),
            self.collision_cfg.eye_height,
            target != DimensionId::Overworld,
        );
        self.dimension = target;
        self.clear_local_events();
        self.world = world;
        self.streamer = streamer;
        self.retained_scan = u64::MAX;
        self.fluids.clear();
        self.player_pos = safe_pos;
        self.yaw = spawn.yaw;
        self.pitch = spawn.pitch;
        self.player_vel_xz = (0.0, 0.0);
        self.movement.vertical_velocity = 0.0;
        self.last_biome = None;
        self.portal_cooldown = 3.0;
        self.gate = GateResonance::default();
        self.damage_cooldown = 1.5;
        self.stagger = DVec3::default();
        self.trader = None;
        self.last_cloud_gen_time = -100.0;
        self.entities = EntityManager::new(
            self.active_meta.seed ^ (target as u64).wrapping_mul(0x9e3779b9),
        );
        self.entities
            .ensure_initial_population(self.player_pos, &self.world, &self.blocks);
        if target == DimensionId::Overworld {
            self.entities.restore_livestock(&self.homestead.livestock);
            self.entities.restore_companions(&self.homestead.companions);
        }
        if let Some(r) = &mut self.renderer {
            r.clear_chunks();
        }
        self.ui_state
            .show_toast(format!("✨ {} 차원으로 이동했습니다!", target.name_ko()));
    }

    /// Player eye position including crouch and view bobbing.
    fn eye_position(&self) -> DVec3 {
        let bob_y = if self.verify.is_none() && self.camera.is_first_person() {
            self.movement.bob_phase.sin().abs() * 0.045 * self.movement.bob_amount
        } else {
            0.0
        };
        DVec3::new(self.player_pos.x, self.player_pos.y + self.movement.eye_shift() + bob_y, self.player_pos.z)
    }

    /// Camera position, yaw and pitch for the current first- or third-person view.
    fn camera_view(&self) -> (DVec3, f64, f64) {
        let world = &self.world;
        third_person_camera(self.camera, self.eye_position(), self.yaw, self.pitch, |origin, dir, max| {
            world.raycast(origin, dir, max, RaycastMode::SolidOnly).map(|hit| hit.distance)
        })
    }

    fn enter_photo_mode(&mut self) {
        if self.screen == ScreenState::PhotoMode {
            return;
        }
        let (eye, _, _) = self.camera_view();
        self.photo.enter(eye, self.yaw, self.pitch, self.settings.fov_degrees, self.settings.exposure_ev);
        self.photo_weather_backup = Some(self.weather.state().clone());
        self.photo_looking = false;
        self.mining = None;
        self.screen = ScreenState::PhotoMode;
        self.sync_cursor_grab();
    }

    fn leave_photo_mode(&mut self) {
        self.photo.exit();
        self.photo_looking = false;
        if let Some(state) = self.photo_weather_backup.take() {
            self.weather.restore(state);
        }
    }

    fn sync_cursor_grab(&mut self) {
        let want = self.verify.is_none()
            && (self.screen.wants_cursor_grab() || (self.screen == ScreenState::PhotoMode && self.photo_looking));
        if let Some(w) = &self.window {
            if want != self.input.cursor_grabbed {
                if want {
                    if let Some(state) = &self.egui_state {
                        egui::DragAndDrop::clear_payload(state.egui_ctx());
                    }
                    let ok = w
                        .set_cursor_grab(CursorGrabMode::Locked)
                        .or_else(|_| w.set_cursor_grab(CursorGrabMode::Confined))
                        .is_ok();
                    w.set_cursor_visible(!ok);
                    self.input.cursor_grabbed = ok;
                } else {
                    let _ = w.set_cursor_grab(CursorGrabMode::None);
                    w.set_cursor_visible(true);
                    self.input.cursor_grabbed = false;
                }
            }
        }
    }

    fn toggle_fullscreen(&mut self) {
        self.settings.fullscreen = !self.settings.fullscreen;
        if let Some(w) = &self.window {
            if self.settings.fullscreen {
                w.set_fullscreen(Some(Fullscreen::Borderless(None)));
            } else {
                w.set_fullscreen(None);
            }
        }
        let _ = self.settings.save(&self.settings_path);
    }

    fn handle_verify_step(&mut self) -> Option<String> {
        let step = self.verify.as_ref()?.step;
        let sub_frame = self.verify.as_ref()?.sub_frame;
        if self.verify.as_ref()?.done {
            return None;
        }
        if step > self.verify.as_ref()?.last {
            self.verify.as_mut()?.done = true;
            return None;
        }
        // Wait until surrounding terrain has finished streaming and faded in smoothly before snapping screenshots
        let (uploaded, fades_ok, horizon_ok) = self
            .renderer
            .as_ref()
            .map(|r| {
                (
                    r.uploaded_chunk_count(),
                    r.all_fades_complete(self.sky_seconds as f32),
                    r.horizon_progress() >= 0.94,
                )
            })
            .unwrap_or((0, false, false));

        if let Some(v) = &mut self.verify {
            let warmup_start = *v.warmup_start.get_or_insert_with(Instant::now);
            let warmup_elapsed = warmup_start.elapsed().as_secs_f32();
            let ready = uploaded >= 240
                && self.streamer.in_flight_count() == 0
                && fades_ok
                && horizon_ok;
            if warmup_elapsed < 1.2 || (!ready && warmup_elapsed < 12.0) {
                return None;
            }
        }

        let wait_for_teleport = |verify: &mut Option<VerifyMode>, streamer: &WorldStreamer| -> bool {
            let Some(v) = verify.as_mut() else {
                return false;
            };
            let Some(t0) = v.teleport_start else {
                return false;
            };
            let elapsed = t0.elapsed().as_secs_f32();
            let ready = uploaded >= 140 && streamer.in_flight_count() == 0 && fades_ok;
            elapsed < 0.9 || (!ready && elapsed < 8.0)
        };

        let name = match step {
            0 => {
                self.clock.set_ticks(1800.0); // Golden morning
                self.screen = ScreenState::Playing;
                "01_morning.png"
            }
            1 => {
                // Starter Grand Village plaza view + villagers + flowing water/lava waterfall test
                self.clock.set_ticks(3200.0);
                self.screen = ScreenState::Playing;
                if self.verify.as_ref().unwrap().teleport_start.is_none() {
                    if let Some(vc) = self.world.village_centers().first().copied() {
                        let eye_hint = DVec3::new(vc.x as f64 + 29.0, vc.y as f64 + 34.0, vc.z as f64 + 27.0);
                        self.player_pos = self.world.ensure_safe_spawn_position(
                            &self.blocks,
                            eye_hint,
                            self.collision_cfg.eye_height,
                            false,
                        );
                        let dx = vc.x as f64 + 0.5 - self.player_pos.x;
                        let dz = vc.z as f64 + 0.5 - self.player_pos.z;
                        let dy = vc.y as f64 + 2.5 - self.player_pos.y;
                        self.movement.mode = MovementMode::Flying;
                        self.movement.vertical_velocity = 0.0;
                        self.yaw = dz.atan2(dx);
                        self.pitch = (dy / (dx * dx + dz * dz).sqrt().max(1.0))
                            .atan()
                            .clamp(-0.85, 0.25);
                    }
                    self.verify.as_mut().unwrap().teleport_start = Some(Instant::now());
                    return None;
                }
                if wait_for_teleport(&mut self.verify, &self.streamer) {
                    return None;
                }
                if sub_frame == 0 {
                    if let Some(vc) = self.world.village_centers().first().copied() {
                        // Place a stepped stone basin with flowing water & lava right next to the plaza
                        let bx = vc.x + 7;
                        let bz = vc.z + 5;
                        let by = vc.y + 1;
                        let _ = self.world.set_block(bx, by + 2, bz, block_id::WATER);
                        let _ = self.world.set_block(bx, by + 2, bz + 5, block_id::LAVA);
                        self.fluids.notify_neighbors(IVec3::new(bx, by + 2, bz), &self.world);
                        self.fluids.notify_neighbors(IVec3::new(bx, by + 2, bz + 5), &self.world);
                        for _ in 0..10 {
                            let touched = self.fluids.step(0.4, &self.world, &self.blocks);
                            if let Some(r) = &mut self.renderer {
                                for c in touched {
                                    let mesh = WorldStreamer::build_sync(&self.world, &self.blocks, c);
                                    r.upload_chunk_mesh(mesh, self.sky_seconds as f32, true);
                                }
                            }
                        }
                    }
                    self.entities
                        .ensure_initial_population(self.player_pos, &self.world, &self.blocks);
                    self.entities
                        .update(0.1, self.player_pos, &self.world, &self.blocks);
                }
                "02_village_waterfall.png"
            }
            2 => {
                self.clock.set_ticks(11700.0); // Warm sunset
                self.yaw = std::f64::consts::PI - 0.15;
                self.pitch = 0.04;
                self.screen = ScreenState::Playing;
                "03_sunset.png"
            }
            3 => {
                self.clock.set_ticks(18000.0); // Midnight stars & moon + lanterns
                if sub_frame == 0 {
                    self.movement.mode = MovementMode::Walking;
                    let basis = camera_basis(self.yaw, 0.0);
                    let lantern_x = (self.player_pos.x + basis.forward.x * 5.0).floor() as i32;
                    let lantern_z = (self.player_pos.z + basis.forward.z * 5.0).floor() as i32;
                    let surface_y = self.world.generator().surface_height(lantern_x, lantern_z);
                    let mut touched = Vec::new();
                    for (dx, id) in [
                        (0, block_id::AMBER_LANTERN),
                        (2, block_id::GLOW_CRYSTAL),
                        (-2, block_id::MOONSTONE),
                    ] {
                        if let Some(c) =
                            self.world.set_block(lantern_x + dx, surface_y + 1, lantern_z, id)
                        {
                            touched.push(c);
                        }
                    }
                    for c in touched {
                        let mesh = WorldStreamer::build_sync(&self.world, &self.blocks, c);
                        if let Some(r) = &mut self.renderer {
                            r.upload_chunk_mesh(mesh, self.sky_seconds as f32, true);
                        }
                    }
                    let desired = DVec3::new(
                        lantern_x as f64 - basis.forward.x * 6.0,
                        surface_y as f64 + 2.5,
                        lantern_z as f64 - basis.forward.z * 6.0,
                    );
                    self.player_pos = self.world.ensure_safe_spawn_position(
                        &self.blocks,
                        desired,
                        self.collision_cfg.eye_height,
                        false,
                    );
                    self.pitch = -0.05;
                }
                self.screen = ScreenState::Playing;
                "04_night.png"
            }
            4 => {
                // Fiery volcanic Ember Depths dimension
                self.clock.set_ticks(6000.0);
                self.screen = ScreenState::Playing;
                if self.dimension != DimensionId::EmberDepths
                    || self.verify.as_ref().unwrap().teleport_start.is_none()
                {
                    self.switch_dimension(DimensionId::EmberDepths);
                    self.pitch = -0.08;
                    self.verify.as_mut().unwrap().teleport_start = Some(Instant::now());
                    return None;
                }
                if wait_for_teleport(&mut self.verify, &self.streamer) {
                    return None;
                }
                if sub_frame == 0 {
                    self.entities
                        .ensure_initial_population(self.player_pos, &self.world, &self.blocks);
                    self.entities
                        .update(0.1, self.player_pos, &self.world, &self.blocks);
                    self.open_verification_gate();
                }
                "05_ember_dimension.png"
            }
            5 => {
                // Luminous floating sky islands (Aether Isles)
                self.clock.set_ticks(3000.0);
                self.screen = ScreenState::Playing;
                if self.dimension != DimensionId::AetherIsles
                    || self.verify.as_ref().unwrap().teleport_start.is_none()
                {
                    self.switch_dimension(DimensionId::AetherIsles);
                    self.pitch = -0.10;
                    self.verify.as_mut().unwrap().teleport_start = Some(Instant::now());
                    return None;
                }
                if wait_for_teleport(&mut self.verify, &self.streamer) {
                    return None;
                }
                if sub_frame == 0 {
                    self.entities
                        .ensure_initial_population(self.player_pos, &self.world, &self.blocks);
                    self.entities
                        .update(0.1, self.player_pos, &self.world, &self.blocks);
                    self.open_verification_gate();
                }
                "06_aether_dimension.png"
            }
            6 => {
                // Overworld morning with 3D isometric Creative Inventory UI open
                self.clock.set_ticks(1800.0);
                if self.dimension != DimensionId::Overworld
                    || self.verify.as_ref().unwrap().teleport_start.is_none()
                {
                    self.switch_dimension(DimensionId::Overworld);
                    self.verify.as_mut().unwrap().teleport_start = Some(Instant::now());
                    return None;
                }
                if wait_for_teleport(&mut self.verify, &self.streamer) {
                    return None;
                }
                self.screen = ScreenState::Inventory;
                "07_ui_inventory.png"
            }
            7 => {
                // World-space sky/sun/cloud pitch check at sunset from scenic overlook
                self.clock.set_ticks(11700.0);
                let scenic =
                    find_world_spawn(self.world.seed(), self.world.preset(), DimensionId::Overworld, self.active_meta.cities);
                self.player_pos = self.world.ensure_safe_spawn_position(
                    &self.blocks,
                    scenic.position,
                    self.collision_cfg.eye_height,
                    false,
                );
                self.yaw = std::f64::consts::PI - 0.15;
                self.pitch = 0.34;
                self.screen = ScreenState::Playing;
                "08_pitch_check.png"
            }
            8 => {
                if self.verify.as_ref().unwrap().teleport_start.is_none() {
                    self.prepare_farm_verification();
                    self.verify.as_mut().unwrap().teleport_start = Some(Instant::now());
                    return None;
                }
                if wait_for_teleport(&mut self.verify, &self.streamer) { return None; }
                "09_homestead.png"
            }
            9 => {
                if self.verify.as_ref().unwrap().teleport_start.is_none() {
                    self.hotbar.add(ItemStack::new(item::GRAIN, 8));
                    self.hotbar.add(ItemStack::new(item::FLEECE, 3));
                    self.hotbar.add(ItemStack::new(item::TOKEN, 4));
                    let trader = self.entities.summon(koa_voxel::game::entities::EntityKind::Villager,
                        self.player_pos - DVec3::new(0.0, 2.5, 0.0));
                    self.trader = Some(trader);
                    self.screen = ScreenState::Trade;
                    self.verify.as_mut().unwrap().teleport_start = Some(Instant::now());
                    return None;
                }
                if wait_for_teleport(&mut self.verify, &self.streamer) { return None; }
                "10_village_trade.png"
            }
            10 => {
                if sub_frame == 0 {
                    self.active_meta.mode = WorldMode::Survival;
                    self.screen = ScreenState::Playing;
                    self.movement.mode = MovementMode::Walking;
                    self.hotbar = HotbarState::empty();
                    self.hotbar.collect(ItemStack::new(item::SWORD, 1));
                    self.hotbar.collect(ItemStack::new(item::HOE, 1));
                    self.hotbar.collect(ItemStack::new(item::SEED, 3));
                    self.hotbar.collect(ItemStack::new(block_id::LOG, 2));
                    self.hotbar.collect(ItemStack::new(block_id::COBBLESTONE, 4));
                    self.hotbar.collect(ItemStack::new(block_id::OAK_PLANKS, 3));
                    let ground = (self.player_pos.y - 5.2).round() + 1.0;
                    self.player_pos = DVec3::new(self.player_pos.x + 3.5,
                        ground + self.collision_cfg.eye_height, self.player_pos.z - 0.45);
                    self.yaw = -0.31;
                    self.pitch = -0.45;
                    self.dropped_items.spawn(self.dimension,
                        DVec3::new(self.player_pos.x + 2.5, ground + 0.2, self.player_pos.z - 0.4),
                        ItemStack::new(block_id::COBBLESTONE, 2), DVec3::default(), 4.0);
                }
                "11_survival_held_drop.png"
            }
            11 => {
                self.screen = ScreenState::Inventory;
                self.ui_state.show_recipes = true;
                "12_survival_inventory.png"
            }
            12 => {
                self.screen = ScreenState::WorldSelect;
                self.ui_state.new_world_mode = WorldMode::Survival;
                "13_world_modes.png"
            }
            13 => {
                self.screen = ScreenState::Playing;
                self.active_meta.mode = WorldMode::Creative;
                self.hotbar = HotbarState::empty();
                "14_creative_empty_hand.png"
            }
            14 => {
                // Survival night camp: workbench, kiln, bedroll, wool and a dusk wraith.
                self.clock.set_ticks(13_400.0);
                self.entities.daylight = world_daylight_from_ticks(self.clock.ticks());
                if sub_frame == 0 {
                    self.prepare_camp_verification();
                }
                "15_survival_camp_night.png"
            }
            15 => {
                self.screen = ScreenState::Inventory;
                self.ui_state.show_recipes = true;
                self.station_scan_timer = 0.0;
                "16_station_crafting.png"
            }
            16 => {
                // Third person from behind: armored avatar with a sword at the camp.
                self.screen = ScreenState::Playing;
                self.clock.set_ticks(2600.0);
                self.entities.daylight = world_daylight_from_ticks(self.clock.ticks());
                self.camera = CameraView::ThirdPersonBack;
                for id in [item::IRON_HELMET, item::IRON_ARMOR, item::IRON_LEGGINGS, item::IRON_BOOTS] {
                    self.hotbar.equip(WorldMode::Creative, id);
                }
                self.hotbar.equip(WorldMode::Creative, item::GLIDER);
                self.hotbar.pick(item::IRON_SWORD);
                if sub_frame == 0 {
                    // Face the open valley so the camera has room behind the player.
                    self.yaw += std::f64::consts::PI;
                }
                self.pitch = -0.22;
                "17_third_person_back.png"
            }
            17 => {
                // Front view holding the explorer compass (target marker on the compass strip).
                self.camera = CameraView::ThirdPersonFront;
                if sub_frame == 0 {
                    self.yaw -= std::f64::consts::PI;
                    self.hotbar.collect(ItemStack::new(item::EXPLORER_COMPASS, 1));
                    self.hotbar.pick(item::EXPLORER_COMPASS);
                    self.compass_timer = 0.0;
                }
                self.pitch = 0.08;
                "18_third_person_front.png"
            }
            18 => {
                self.camera = CameraView::FirstPerson;
                self.screen = ScreenState::Journal;
                self.ui_state.journal_tab = 1;
                for c in [Challenge::FirstLog, Challenge::Workbench, Challenge::Kiln, Challenge::IronAge,
                    Challenge::CozyNight, Challenge::TreasureHunter, Challenge::Armored]
                {
                    self.journal.challenges.unlock(c);
                }
                if sub_frame == 0 {
                    self.ui_state.show_achievement(Challenge::TreasureHunter.icon(), Challenge::TreasureHunter.title(),
                        Challenge::TreasureHunter.goal());
                }
                "19_journal_challenges.png"
            }
            19 => {
                self.screen = ScreenState::Pause;
                "20_pause_menu.png"
            }
            20 => {
                // Photo mode looking back at the player's avatar at golden hour.
                if sub_frame == 0 {
                    self.screen = ScreenState::Playing;
                    self.enter_photo_mode();
                    let f = camera_basis(self.yaw, 0.0).forward;
                    let r = camera_basis(self.yaw, 0.0).right;
                    self.photo.camera_position = self.eye_position() + f * 3.0 + r * 1.2 + DVec3::new(0.0, 0.3, 0.0);
                    self.photo.yaw = self.yaw + std::f64::consts::PI - 0.35;
                    self.photo.pitch = -0.12;
                    self.photo.time_override = Some(11_600.0);
                }
                "21_photo_mode_avatar.png"
            }
            21 => {
                // Village market: a small simulated economy after three days.
                if sub_frame == 0 {
                    self.leave_photo_mode();
                    self.screen = ScreenState::Trade;
                    let c = IVec3::new(self.player_pos.x.floor() as i32, self.player_pos.y.floor() as i32 - 2,
                        self.player_pos.z.floor() as i32 + 3);
                    let hour = absolute_hour(self.dawn, self.clock.ticks());
                    let mut eco = self.new_village_economy(c, hour - 72);
                    eco.advance_to(hour);
                    self.homestead.villages.push(eco);
                    let id = self.entities.summon(koa_voxel::game::entities::EntityKind::Villager,
                        DVec3::new(f64::from(c.x) + 0.5, self.player_pos.y - 1.6, f64::from(c.z) + 0.5));
                    if let Some(e) = self.entities.entities.iter_mut().find(|e| e.id == id) {
                        e.citizen = Some(([c.x, c.y, c.z], 0));
                    }
                    self.trader = Some(id);
                    self.hotbar.collect(ItemStack::new(item::TOKEN, 12));
                    self.hotbar.collect(ItemStack::new(item::GRAIN, 16));
                    self.ui_state.trade_tab = 1;
                }
                "22_village_market.png"
            }
            22 => {
                self.ui_state.trade_tab = 2;
                "23_village_citizens.png"
            }
            23 => {
                // Inside a buried vault with a lit blast barrel.
                if self.verify.as_ref().unwrap().teleport_start.is_none() {
                    self.screen = ScreenState::Playing;
                    let origin = IVec3::new(self.player_pos.x.floor() as i32, 80, self.player_pos.z.floor() as i32);
                    let manifest = self.world.structures().map(|m| &**m);
                    if let Some((_, a)) = locate_nearest_structure(self.world.generator(), manifest, origin, "vault") {
                        self.player_pos = DVec3::new(f64::from(a.x) + 0.5, f64::from(a.y) + self.collision_cfg.eye_height + 0.05,
                            f64::from(a.z) + 2.5);
                        self.movement.mode = MovementMode::Flying;
                        self.movement.vertical_velocity = 0.0;
                    }
                    self.verify.as_mut().unwrap().teleport_start = Some(Instant::now());
                    return None;
                }
                if wait_for_teleport(&mut self.verify, &self.streamer) { return None; }
                if sub_frame == 0 {
                    let p = self.player_pos;
                    let (ax, ay, az) = (p.x.floor() as i32, (p.y - self.collision_cfg.eye_height).floor() as i32, p.z.floor() as i32 - 2);
                    let mut best: Option<(IVec3, i32)> = None;
                    for dz in -6..=6 {
                        for dx in -6..=6 {
                            let q = IVec3::new(ax + dx, ay, az + dz);
                            if self.world.get_block(q.x, q.y, q.z, false) == block_id::BLAST_BARREL && best.is_none() {
                                best = Some((q, dx));
                            }
                        }
                    }
                    self.yaw = -std::f64::consts::FRAC_PI_2;
                    if let Some((q, _)) = best {
                        self.fuses.push((q, 60.0));
                        let d = DVec3::new(f64::from(q.x) + 0.5 - p.x, 0.0, f64::from(q.z) + 0.5 - p.z);
                        self.yaw = d.z.atan2(d.x) + 0.6;
                    }
                    self.pitch = -0.28;
                    self.camera = CameraView::FirstPerson;
                    self.hotbar.collect(ItemStack::new(item::GLIDER, 1));
                    self.hotbar.pick(item::GLIDER);
                }
                "24_buried_vault.png"
            }
            24 => {
                // The city world: the whole skyline from a hovering camera to the south.
                if self.verify.as_ref().unwrap().teleport_start.is_none() {
                    self.fuses.clear();
                    self.load_verify_world(WorldMode::City);
                    self.movement.mode = MovementMode::Flying;
                    self.player_pos = DVec3::new(-60.0, f64::from(metro::STREET_Y) + 105.0, 235.0);
                    self.yaw = -1.36;
                    self.pitch = -0.30;
                    self.clock.set_ticks(2700.0);
                    self.verify.as_mut().unwrap().teleport_start = Some(Instant::now());
                    return None;
                }
                if wait_for_teleport(&mut self.verify, &self.streamer) { return None; }
                "25_city_skyline.png"
            }
            25 => {
                // City hall after ten simulated days.
                if sub_frame == 0 {
                    let hour = absolute_hour(self.dawn, self.clock.ticks());
                    let c = metro::CENTER;
                    let mut city = koa_voxel::game::city::CityState::new([c.x, c.y, c.z], self.active_meta.seed, hour - 240);
                    city.advance_to(hour);
                    city.reputation = 40.0;
                    self.homestead.cities = vec![city];
                    self.city_view = Some(0);
                    self.hotbar.collect(ItemStack::new(item::TOKEN, 40));
                    self.screen = ScreenState::City;
                    self.ui_state.city_tab = 0;
                }
                "26_city_hall_overview.png"
            }
            26 => {
                self.ui_state.city_tab = 1;
                "27_city_firms.png"
            }
            27 => {
                if sub_frame == 0 {
                    let gov = &mut self.homestead.cities[0].gov;
                    gov.player_mayor = true;
                    gov.mayor = "다윤".into();
                    gov.party = koa_voxel::game::city::PARTY_COUNT as u8;
                    self.ui_state.city_tab = 3;
                }
                "28_city_politics_mayor.png"
            }
            28 => {
                self.ui_state.city_tab = 4;
                self.ui_state.city_lot = 6;
                "29_city_planning.png"
            }
            29 => {
                self.ui_state.city_tab = 2;
                "30_city_market.png"
            }
            30 => {
                self.ui_state.city_tab = 5;
                "35_city_freight.png"
            }
            31..=37 => {
                if self.verify.as_ref().unwrap().teleport_start.is_none() {
                    self.screen = ScreenState::Playing;
                    self.movement.fly_vel = DVec3::default();
                    let y = f64::from(metro::STREET_Y) + 1.0;
                    // Position, yaw, pitch and time of each view.
                    let (x, up, z, yaw, pitch, ticks) = match step {
                        31 => (metro::gap_center(8) + 1.0, 2.2, 196.0, -1.50, 0.10, 2700.0),
                        32 => (metro::gap_center(18) + 3.6, 9.7, 15.0, -1.82, -0.05, 3400.0),
                        33 => (-150.0, 16.0, -84.0, -0.24, -0.08, 9400.0),
                        34 => (-190.0, 215.0, 190.0, -0.78, -0.72, 3600.0),
                        35 => (-60.0, 78.0, 180.0, -1.36, -0.16, 16_500.0),
                        36 => (metro::gap_center(8) + 1.0, 2.2, 120.0, -1.50, 0.16, 17_000.0),
                        _ => {
                            let (px, _) = metro::Site::FunPark.center();
                            (f64::from(px) - 25.0, 2.6, metro::gap_center(8) + 3.0, -0.80, 0.30, 16_000.0)
                        }
                    };
                    self.player_pos = DVec3::new(x, y + up, z);
                    self.yaw = yaw;
                    self.pitch = pitch;
                    self.hide_hud = step != 31;
                    self.clock.set_ticks(ticks);
                    self.verify.as_mut().unwrap().teleport_start = Some(Instant::now());
                    return None;
                }
                if wait_for_teleport(&mut self.verify, &self.streamer) { return None; }
                if step == 32 && sub_frame == 0 && !self.play.traffic.train_stopped()
                    && self.verify.as_ref().unwrap().teleport_start.is_some_and(|t| t.elapsed().as_secs_f32() < 15.0)
                {
                    return None;
                }
                match step {
                    31 => "36_city_street.png",
                    32 => "37_city_monorail.png",
                    33 => "38_city_river.png",
                    34 => "39_city_aerial.png",
                    35 => "42_city_night_skyline.png",
                    36 => "43_city_night_street.png",
                    _ => "44_city_night_park.png",
                }
            }
            38 => {
                // Homestead gallery: lever-powered wire, lamps and a door, ladder, storage, cauldron and table.
                if self.verify.as_ref().unwrap().teleport_start.is_none() {
                    self.load_verify_world(WorldMode::Creative);
                    self.clock.set_ticks(2300.0);
                    self.verify.as_mut().unwrap().teleport_start = Some(Instant::now());
                    return None;
                }
                if wait_for_teleport(&mut self.verify, &self.streamer) { return None; }
                if sub_frame == 0 {
                    self.build_homestead_gallery();
                    let id = self.entities.summon(koa_voxel::game::entities::EntityKind::ForestFox,
                        self.player_pos + camera_basis(self.yaw, 0.0).forward * 3.0 - DVec3::new(0.0, self.collision_cfg.eye_height, 0.0));
                    self.entities.tame(id);
                }
                "31_homestead_circuits.png"
            }
            39 => {
                if sub_frame == 0 {
                    let p = self.gallery_storage;
                    self.open_storage(p);
                    if let Some(bi) = self.open_storage_index() {
                        for stack in [ItemStack::new(block_id::OAK_PLANKS, 64), ItemStack::new(item::IRON_INGOT, 12),
                            ItemStack::new(item::POTION_SWIFT, 2), ItemStack::new(block_id::WIRE_OFF, 24),
                            ItemStack::new(item::DIAMOND, 3), ItemStack::new(item::COOKED_MEAT, 9)]
                        {
                            self.homestead.storage[bi].put(stack);
                        }
                    }
                    for stack in [ItemStack::new(item::POTION_MIGHT, 1), ItemStack::new(item::GLASS_VIAL, 3),
                        ItemStack::new(block_id::LADDER, 8), ItemStack::new(block_id::LAMP_OFF, 2)]
                    {
                        self.hotbar.collect(stack);
                    }
                }
                "32_storage_box.png"
            }
            40 => {
                if sub_frame == 0 {
                    self.active_meta.mode = WorldMode::Survival;
                    self.homestead.experience = koa_voxel::game::alchemy::points_for_level(9) + 5;
                    self.homestead.effects.add(Effect::Swift, 140.0);
                    self.homestead.effects.add(Effect::Might, 75.0);
                    self.homestead.inscriptions.push(koa_voxel::game::alchemy::Inscription {
                        item: item::IRON_SWORD, rune: Rune::Keen, rank: 1,
                    });
                    self.hotbar.collect(ItemStack::new(item::IRON_SWORD, 1));
                    self.hotbar.collect(ItemStack::new(item::DUSK_SHARD, 4));
                    self.hotbar.pick(item::IRON_SWORD);
                    self.inscription_table = Some(self.gallery_table);
                    self.screen = ScreenState::Inscription;
                }
                "33_inscription_table.png"
            }
            41 => {
                // Survival HUD with the experience bar and running potion effects.
                self.screen = ScreenState::Playing;
                self.inscription_table = None;
                "34_effects_hud.png"
            }
            42 | 43 => {
                if self.verify.as_ref().unwrap().teleport_start.is_none() {
                    self.active_meta.mode = WorldMode::Creative;
                    self.movement.mode = MovementMode::Flying;
                    self.movement.vertical_velocity = 0.0;
                    self.movement.fly_vel = DVec3::default();
                    self.camera = CameraView::FirstPerson;
                    self.screen = ScreenState::Playing;
                    self.clock.set_ticks(2300.0);
                    let manifest = self.world.structures().map(|m| m.as_ref());
                    if let Some((_, a)) = locate_nearest_structure(self.world.generator(), manifest,
                        IVec3::new(0, 80, 0), "garden")
                    {
                        log::info!("verify: garden at {a:?}");
                        let site = koa_voxel::world::structures::garden_in_cell(self.world.generator(), manifest, a)?;
                        let eye = if step == 42 { site.local_position(18, 19, 26) } else { site.local_position(0, 4, 10) };
                        self.player_pos = DVec3::new(eye.x as f64 + 0.5, eye.y as f64, eye.z as f64 + 0.5);
                        self.yaw = site.entrance_yaw() - if step == 42 { 0.605 } else { 0.0 };
                        self.homestead.effects.clear();
                        self.hotbar.pick(item::HOE);
                    } else {
                        log::warn!("verify: no garden near spawn");
                    }
                    self.verify.as_mut().unwrap().teleport_start = Some(Instant::now());
                    return None;
                }
                if wait_for_teleport(&mut self.verify, &self.streamer) { return None; }
                self.pitch = if step == 42 { -0.40 } else { 0.015 };
                if step == 42 { "40_sun_garden.png" } else { "41_tree_house.png" }
            }
            44 | 45 => {
                // Night creatures by torchlight, then the boss under a red moon.
                if self.verify.as_ref().unwrap().teleport_start.is_none() {
                    self.load_verify_world(WorldMode::Survival);
                    self.build_night_stage();
                    self.verify.as_mut().unwrap().teleport_start = Some(Instant::now());
                    return None;
                }
                self.entities.red_moon = step == 45;
                if wait_for_teleport(&mut self.verify, &self.streamer) { return None; }
                if sub_frame == 0 { self.cast_night_stage(step == 45); }
                if step == 44 { "45_night_creatures.png" } else { "46_dusk_lord_red_moon.png" }
            }
            46 => {
                if sub_frame == 0 {
                    self.entities.red_moon = false;
                    self.play.cause = "어스름 군주에게 당했어";
                    self.homestead.health = 0.0;
                    self.die(false);
                }
                "47_death_screen.png"
            }
            47 | 48 => {
                // Every building stamp on open ground, then the toolbox over it.
                if self.verify.as_ref().unwrap().teleport_start.is_none() {
                    if step == 47 {
                        self.load_verify_world(WorldMode::Creative);
                        self.build_stamp_stage();
                    }
                    self.verify.as_mut().unwrap().teleport_start = Some(Instant::now());
                    return None;
                }
                if wait_for_teleport(&mut self.verify, &self.streamer) || self.play.tools.busy() { return None; }
                if step == 47 { "48_building_stamps.png" } else {
                    self.screen = ScreenState::Toolbox;
                    "49_toolbox.png"
                }
            }
            49 => {
                if sub_frame == 0 {
                    self.screen = ScreenState::Playing;
                    self.clock.set_ticks(17_500.0);
                    self.pitch = 0.30;
                    let at = self.feet() + camera_basis(self.yaw, 0.0).forward * 34.0;
                    self.play.effects.fireworks(at, 14);
                    self.verify.as_mut().unwrap().teleport_start = Some(Instant::now());
                }
                if self.play.effects.particle_count() < 520
                    && self.verify.as_ref().unwrap().teleport_start.is_some_and(|t| t.elapsed().as_secs_f32() < 5.0)
                {
                    self.verify.as_mut().unwrap().sub_frame = 1;
                    return None;
                }
                "50_fireworks.png"
            }
            50 => {
                self.screen = ScreenState::Title;
                self.worlds = vec![self.active_meta.clone()];
                self.clock.set_ticks(2300.0);
                self.pitch = -0.05;
                "51_title.png"
            }
            51 => {
                self.screen = ScreenState::WorldSelect;
                "52_world_select.png"
            }
            52 => {
                self.screen = ScreenState::Inventory;
                "53_creative_inventory.png"
            }
            53..=66 => {
                // The grand landforms, then ground-level views of turf, forest floors and rock.
                let i = step - 53;
                if self.verify.as_ref().unwrap().teleport_start.is_none() {
                    if self.active_meta.mode != WorldMode::Creative || !self.verify_scenic {
                        self.load_verify_world(WorldMode::Creative);
                        self.verify_scenic = true;
                    }
                    self.screen = ScreenState::Playing;
                    self.hide_hud = true;
                    self.clock.set_ticks(if i % 3 == 2 { 9800.0 } else { 3400.0 });
                    self.view_scenery(i);
                    self.verify.as_mut().unwrap().teleport_start = Some(Instant::now());
                    return None;
                }
                if wait_for_teleport(&mut self.verify, &self.streamer) { return None; }
                ["54_peak.png", "55_canyon.png", "56_lake.png", "57_volcano.png", "58_stone_towers.png", "59_sea_towers.png",
                    "60_mesa.png", "61_dunes.png", "62_icebergs.png", "63_forest_floor.png", "64_autumn.png", "65_cherry.png",
                    "66_cliff_close.png", "67_meadow_close.png"][i]
            }
            67 => {
                // The bag with a full set of armor, wings and spare pieces.
                self.hide_hud = false;
                self.clock.set_ticks(3000.0);
                self.active_meta.mode = WorldMode::Survival;
                self.hotbar = HotbarState::empty();
                for (id, n) in [(item::DIAMOND_SWORD, 1), (item::IRON_PICKAXE, 1), (item::BOW, 1), (item::ARROW, 48), (item::APPLE, 7), (block_id::TORCH, 32),
                    (block_id::OAK_PLANKS, 64), (item::IRON_INGOT, 14), (item::FEATHER, 9), (item::FLEECE, 6), (item::DIAMOND, 3), (item::COPPER_INGOT, 5),
                    (item::IRON_HELMET, 1), (item::DIAMOND_ARMOR, 1), (item::IRON_LEGGINGS, 1), (item::DIAMOND_BOOTS, 1), (item::GLIDER, 1),
                    (item::IRON_ARMOR, 1), (item::IRON_BOOTS, 1)]
                {
                    self.hotbar.collect(ItemStack::new(id, n));
                }
                for id in [item::IRON_HELMET, item::DIAMOND_ARMOR, item::IRON_LEGGINGS, item::DIAMOND_BOOTS, item::GLIDER] {
                    self.hotbar.equip(WorldMode::Survival, id);
                }
                self.ui_state.show_recipes = false;
                self.screen = ScreenState::Inventory;
                "68_equipment.png"
            }
            68..=70 => {
                // Editing, deleting and restoring worlds.
                self.screen = ScreenState::WorldSelect;
                let sample = |id: &str, name: &str, mode, hours: u64| WorldMeta {
                    id: id.into(), name: name.into(), mode, last_played_secs: now_secs() - hours * 3600, ..first_world()
                };
                self.worlds = vec![self.active_meta.clone(), sample("a", "바닷가 오두막", WorldMode::Survival, 5), sample("b", "하늘 성 짓기", WorldMode::Creative, 60)];
                self.ui_state.deleted_worlds = vec![sample("c", "연습용 월드", WorldMode::Creative, 200)];
                self.ui_state.show_deleted = step == 70;
                self.ui_state.world_dialog = match step {
                    68 => Some(WorldDialog::Edit { id: "a".into(), name: "바닷가 오두막".into(), mode: WorldMode::Creative }),
                    69 => Some(WorldDialog::Delete { id: "a".into() }),
                    _ => None,
                };
                ["69_world_edit.png", "70_world_delete.png", "71_world_trash.png"][step - 68]
            }
            71 => {
                // Gliding on spread wings, seen from behind.
                self.screen = ScreenState::Playing;
                self.camera = CameraView::ThirdPersonBack;
                self.movement.mode = MovementMode::Flying;
                if sub_frame == 0 {
                    self.player_pos.y += 14.0;
                }
                self.pitch = -0.3;
                self.gliding = true;
                "72_wings_gliding.png"
            }
            72..=82 => {
                // Villages from above, each kind of building from its street, then a home inside.
                if self.verify.as_ref().unwrap().teleport_start.is_none() {
                    self.screen = ScreenState::Playing;
                    self.gliding = false;
                    self.camera = CameraView::FirstPerson;
                    self.hide_hud = true;
                    self.clock.set_ticks(3600.0);
                    self.view_village(step - 72);
                    self.verify.as_mut().unwrap().teleport_start = Some(Instant::now());
                    return None;
                }
                if wait_for_teleport(&mut self.verify, &self.streamer) { return None; }
                ["73_village_above.png", "74_village_above_far.png", "75_cottage.png", "76_l_hall.png", "77_blacksmith.png",
                    "78_market_hall.png", "79_farm.png", "80_barn.png", "81_belltower.png", "82_windmill.png", "83_home_inside.png"][step - 72]
            }
            83 => {
                use koa_voxel::game::entities::EntityKind::*;
                if self.verify.as_ref().unwrap().teleport_start.is_none() {
                    self.load_verify_world(WorldMode::Creative);
                    self.gamerules.do_mob_spawning = false;
                    self.hide_hud = true;
                    self.clock.set_ticks(3800.0);
                    let o = self.verify_yard(8, 10);
                    self.pitch = -0.28;
                    let p = IVec3::new(o.x + 2, o.y, o.z + 1);
                    self.commit_player_edit(p, block_id::BED_FOOT);
                    self.verify.as_mut().unwrap().teleport_start = Some(Instant::now());
                    return None;
                }
                if wait_for_teleport(&mut self.verify, &self.streamer) { return None; }
                self.entities.clear();
                let feet = self.feet();
                for (kind, x, y, z, yaw) in [
                    (WoodlandDeer, 4.4, 0.0, -2.6, 2.2), (MeadowSheep, 3.5, 0.0, -1.35, 2.55),
                    (ForestFox, 2.6, 0.0, -0.32, 2.4), (SkySongbird, 3.3, 1.58, -0.43, 2.56),
                    (Villager, 4.1, 0.0, 2.22, 3.55), (MeadowHen, 2.95, 0.0, 2.02, 3.66),
                ] {
                    self.entities.summon(kind, DVec3::new(feet.x + x, feet.y.round() + y, feet.z + z));
                    let e = self.entities.entities.last_mut().unwrap();
                    e.yaw = yaw;
                    e.moving = false;
                    e.tamed = kind == ForestFox;
                    e.variant = 0;
                }
                "84_meadow_friends.png"
            }
            84..=89 => {
                use koa_voxel::world::caves::Kind;
                if self.verify.as_ref().unwrap().teleport_start.is_none() {
                    self.load_verify_world(WorldMode::Creative);
                    self.gamerules.do_mob_spawning = false;
                    self.hide_hud = true;
                    self.clock.set_ticks(5200.0);
                    self.movement.mode = MovementMode::Flying;
                    let kind = if matches!(step, 85 | 87) { Kind::Mine } else { Kind::Cave };
                    let gen = self.world.generator();
                    let site = match step {
                        86 => gen.locate_large_cave(IVec3::default()),
                        88 | 89 => (-10..10).flat_map(|z| (-10..10).map(move |x| (x,z)))
                            .filter_map(|(x,z)| gen.cave_cell(x*64,z*64))
                            .find(|c| c.kind == Kind::Cave && c.length() < 88 &&
                                if step == 88 { c.mouth.y >= 115 } else { c.mouth.y <= 72 }),
                        _ => gen.locate_cave(IVec3::default(), kind),
                    }.expect("verification cave");
                    let point = |f,s,h| {
                        let p = site.at(f,s);
                        DVec3::new(p.x as f64 + 0.5, p.y as f64 + h, p.z as f64 + 0.5)
                    };
                    let (eye, target) = match step {
                        84 => (point(0,0,2.6), point(10,0,2.1)),
                        87 => (point(3,0,1.65), point(6,0,1.5)),
                        88 | 89 => (point(-4,1,4.2),point(7,0,2.8)),
                        85 => (point(5,2,2.12), point(7,0,1.6)),
                        _ => (point(45,0,2.0), point(56,0,4.0)),
                    };
                    self.aim_from(eye,target);
                    if step == 87 {
                        use koa_voxel::game::minecart::Controls;
                        for k in -52..=0 {
                            let (p,_) = site.rail_bed(false,k);
                            for dy in [0,3] { self.world.get_block(p.x,p.y+dy,p.z,true); }
                        }
                        assert!(self.update_cart(true,false,true));
                        let ride = self.play.cart.as_mut().expect("board minecart");
                        for _ in 0..240 {
                            ride.advance(&self.world, Controls { thrust:1, ..Controls::default() }, 0.025);
                            if ride.cart.offset >= -7.0 { break; }
                        }
                        assert!(ride.cart.offset >= -7.0);
                        ride.speed = 0.0;
                        self.hold_seat();
                        self.hide_hud = false;
                    }
                    self.verify.as_mut().unwrap().teleport_start = Some(Instant::now());
                    return None;
                }
                if wait_for_teleport(&mut self.verify, &self.streamer) { return None; }
                ["85_cave_mouth.png", "86_mine.png", "87_crystal_hall.png", "88_minecart.png",
                 "89_high_cave.png", "90_low_cave.png"][step-84]
            }
            90..=97 => {
                // A hand-laid railway: the whole loop, the ride up its hill, the rider and the items.
                if step == 90 && self.verify.as_ref().unwrap().teleport_start.is_none() {
                    self.load_verify_world(WorldMode::Creative);
                    self.gamerules.do_mob_spawning = false;
                    self.clock.set_ticks(2600.0);
                    self.verify.as_mut().unwrap().teleport_start = Some(Instant::now());
                    return None;
                }
                if step == 90 && wait_for_teleport(&mut self.verify, &self.streamer) { return None; }
                if sub_frame == 0 || step == 97 {
                    self.view_railway(step - 90);
                }
                ["91_railway.png", "92_cart_ride.png", "93_cart_rider.png", "94_rail_close.png", "95_rail_items.png",
                 "96_junction_turn.png", "97_treasure_window.png", "98_open_chest.png"][step - 90]
            }
            98 => {
                // A mine car half way round the junction, seen from the hall.
                if self.verify.as_ref().unwrap().teleport_start.is_none() {
                    use koa_voxel::game::minecart::{Controls, ParkedCart, Ride};
                    self.load_verify_world(WorldMode::Creative);
                    self.gamerules.do_mob_spawning = false;
                    self.hide_hud = true;
                    self.movement.mode = MovementMode::Flying;
                    let site = self.world.generator().locate_cave(IVec3::default(), koa_voxel::world::caves::Kind::Mine).expect("verification mine");
                    for k in -52..=6 {
                        for cross in [false, true] {
                            let (p, _) = site.rail_bed(cross, k.max(if cross { -6 } else { -52 }));
                            for dy in [0, 3] { self.world.get_block(p.x, p.y + dy, p.z, true); }
                        }
                    }
                    let mut ride = Ride::board(site, ParkedCart::at_mine(site, &[]));
                    for _ in 0..600 {
                        ride.advance(&self.world, Controls { thrust: 1, steer: 1, ..Controls::default() }, 0.02);
                        if ride.cart.offset > -0.5 || ride.cart.cross { break; }
                    }
                    log::info!("verify: mine car at {:.2}, crossed {}, stopped {}", ride.cart.offset, ride.cart.cross, ride.stopped);
                    assert!(ride.cart.offset.abs() < 1.0);
                    self.camera = CameraView::ThirdPersonBack;
                    self.yaw = site.yaw() + 0.35;
                    self.pitch = -0.6;
                    ride.speed = 0.0;
                    self.play.cart = Some(ride);
                    self.hold_seat();
                    self.verify.as_mut().unwrap().teleport_start = Some(Instant::now());
                    return None;
                }
                if wait_for_teleport(&mut self.verify, &self.streamer) { return None; }
                "99_mine_turn.png"
            }
            _ => {
                self.verify.as_mut().unwrap().done = true;
                return None;
            }
        };

        let v = self.verify.as_mut()?;
        if v.sub_frame < 3 {
            v.sub_frame += 1;
            None
        } else {
            v.sub_frame = 0;
            v.step += 1;
            v.teleport_start = None;
            Some(name.to_string())
        }
    }

    /// Looks at a village from above, or at one kind of building (verification only).
    fn view_village(&mut self, i: usize) {
        use koa_voxel::world::structures::{cached_village_plan, procedural_village_centers_near, VillageBuildingKind::*};
        let gen = self.world.generator().clone();
        self.active_meta.mode = WorldMode::Creative;
        self.movement.mode = MovementMode::Flying;
        self.movement.vertical_velocity = 0.0;
        let mut plans: Vec<_> = self.world.structures().map(|m| m.village_plans.clone()).unwrap_or_default();
        for c in procedural_village_centers_near(&gen, IVec3::new(0, 80, 0), 1600).into_iter().take(9) {
            let _ = self.world.get_block(c.x, c.y, c.z, true);
            if let Some(p) = cached_village_plan(&gen, c) {
                plans.push((*p).clone());
            }
        }
        if i == 0 {
            for p in &plans {
                log::info!("verify: village at {:?} with {} buildings, {} road tiles", p.center, p.buildings.len(), p.roads.len());
            }
        }
        let (eye, target) = if i < 2 {
            let Some(p) = plans.iter().max_by_key(|p| (p.buildings.len(), if i == 0 { p.roads.len() } else { p.grades.len() })) else { return };
            let c = DVec3::new(f64::from(p.center.x), f64::from(p.center.y), f64::from(p.center.z));
            (c + DVec3::new(-38.0, 40.0, 34.0), c)
        } else {
            let kind = [Cottage, LHall, Blacksmith, MarketHall, FarmPlot, BarnStable, Belltower, Windmill, Cottage][i - 2];
            // A different village for each kind shows the regional materials too.
            let skip = i * 2 % plans.len().max(1);
            plans.rotate_left(skip);
            let Some(b) = plans.iter().flat_map(|p| &p.buildings).find(|b| b.kind == kind) else {
                log::warn!("verify: no {kind:?}");
                return;
            };
            let c = DVec3::new(f64::from(b.anchor.x) + 0.5, f64::from(b.anchor.y) + f64::from(b.wall_h) * 0.5, f64::from(b.anchor.z) + 0.5);
            let (fx, fz) = match b.rot & 3 { 0 => (0.0, 1.0), 1 => (-1.0, 0.0), 2 => (0.0, -1.0), _ => (1.0, 0.0) };
            if i == 10 {
                let inside = f64::from(b.half_d) - 1.2;
                let floor = f64::from(b.anchor.y) + 1.0;
                let eye = DVec3::new(c.x + fx * inside, floor + 1.75, c.z + fz * inside);
                self.aim_from(eye, DVec3::new(c.x - fx * 2.0, floor + 1.0, c.z - fz * 2.0));
                return;
            }
            // The clearest of several spots in front: far from every other house of the village.
            let far = 10.0 + f64::from(b.wall_h) * 0.7;
            let eye = (-3..=3).map(|k| {
                let a = f64::from(k) * 0.28;
                let (ax, az) = (fx * a.cos() - fz * a.sin(), fz * a.cos() + fx * a.sin());
                c + DVec3::new(ax * far, 3.0 + f64::from(b.wall_h) * 0.45, az * far)
            }).max_by_key(|e| {
                plans.iter().flat_map(|p| &p.buildings).filter(|o| o.anchor != b.anchor)
                    .map(|o| (0..3).map(|s| {
                        let q = *e + (c - *e) * (f64::from(s) * 0.25);
                        ((q.x - f64::from(o.anchor.x)).abs() - f64::from(o.half_w)).max((q.z - f64::from(o.anchor.z)).abs() - f64::from(o.half_d)) as i64
                    }).min().unwrap_or(0))
                    .min().unwrap_or(0).min(6)
            }).unwrap_or(c);
            (eye, c)
        };
        self.aim_from(eye, target);
    }

    fn aim_from(&mut self, eye: DVec3, target: DVec3) {
        let d = target - eye;
        self.player_pos = eye;
        self.yaw = d.z.atan2(d.x);
        self.pitch = (d.y / (d.x * d.x + d.z * d.z).sqrt().max(1.0)).atan();
    }

    /// Moves the camera to a viewpoint of the `i`th kind of scenery (verification only).
    fn view_scenery(&mut self, i: usize) {
        use koa_voxel::world::landform::{locate_landform, Landform};
        let gen = self.world.generator().clone();
        self.movement.mode = MovementMode::Flying;
        self.movement.vertical_velocity = 0.0;
        let look = |app: &mut Self, eye: DVec3, target: DVec3| {
            let d = target - eye;
            app.player_pos = eye;
            app.yaw = d.z.atan2(d.x);
            app.pitch = (d.y / (d.x * d.x + d.z * d.z).sqrt().max(1.0)).atan().clamp(-1.2, 1.2);
        };
        let start = self.player_pos;
        let origin = IVec3::new(start.x as i32, start.y as i32, start.z as i32);
        if let Some(&kind) = Landform::ALL.get(i) {
            let Some(p) = locate_landform(&gen, origin, kind) else {
                log::warn!("verify: no {kind:?} within reach");
                return;
            };
            log::info!("verify: {kind:?} at {p:?}");
            let (dist, lift, aim) = match kind {
                Landform::Peak => (150.0, 20.0, -30.0),
                Landform::Canyon => (46.0, 22.0, 14.0),
                Landform::Lake => (62.0, 24.0, 0.0),
                Landform::Volcano => (74.0, 42.0, -2.0),
                Landform::Towers | Landform::SeaTowers => (84.0, 8.0, -14.0),
                Landform::Mesa => (96.0, 14.0, -18.0),
                Landform::Dunes => (60.0, 16.0, -6.0),
                Landform::Icebergs => (58.0, 14.0, 4.0),
            };
            // The clearest of 24 directions: nothing on the way may rise above the line of sight.
            let target = DVec3::new(f64::from(p.x), f64::from(p.y) + aim, f64::from(p.z));
            let best = (0..24).map(|k| {
                let a = f64::from(k) * std::f64::consts::TAU / 24.0;
                let (ex, ez) = (target.x + a.cos() * dist, target.z + a.sin() * dist);
                let ground = f64::from(gen.dry_height(ex as i32, ez as i32));
                let eye = DVec3::new(ex, (ground + 8.0).max(target.y - aim * 0.5 + lift), ez);
                let hidden: f64 = (1..10).map(|s| {
                    let q = eye + (target - eye) * (f64::from(s) / 14.0);
                    (f64::from(gen.dry_height(q.x as i32, q.z as i32)) + 6.0 - q.y).max(0.0)
                }).sum();
                (hidden + (ground - target.y).abs() * 0.05, eye)
            }).min_by(|a, b| a.0.total_cmp(&b.0));
            look(self, best.unwrap().1, target);
            return;
        }
        let biome = match i {
            9 => Biome::OakBirchForest,
            10 => Biome::AutumnGrove,
            11 => Biome::CherryHills,
            12 => Biome::AlpineTaiga,
            _ => Biome::Meadow,
        };
        let Some(p) = koa_voxel::world::terrain::locate_nearest_biome(&gen, origin, biome) else { return };
        // Walk inward from the border so the biome fills the view.
        let spot = (0..160).map(|k| (p.x + (k % 13 - 6) * 12, p.z + (k / 13 - 6) * 12)).filter(|&(x, z)| {
            gen.biome_at(x, z) == biome && gen.biome_at(x + 24, z) == biome && !gen.pool_near(x, z, 4)
        }).max_by_key(|&(x, z)| {
            let h = gen.surface_height(x, z);
            let rough = [(6, 0), (12, 0), (6, 6), (6, -6)].map(|(dx, dz)| (gen.surface_height(x + dx, z + dz) - h).abs()).into_iter().sum::<i32>();
            if i == 12 { rough } else { -rough }
        }).unwrap_or((p.x, p.z));
        let h = f64::from(gen.dry_height(spot.0, spot.1));
        let eye = self.world.ensure_safe_spawn_position(&self.blocks, DVec3::new(f64::from(spot.0) + 0.5, h + 3.0, f64::from(spot.1) + 0.5), self.collision_cfg.eye_height, false);
        self.player_pos = eye;
        self.yaw = 0.0;
        self.pitch = if i == 13 { -0.42 } else { -0.10 };
    }

    /// Builds a floating showcase of the homestead blocks in front of the player (verification only).
    fn build_homestead_gallery(&mut self) {
        self.active_meta.mode = WorldMode::Creative;
        self.movement.mode = MovementMode::Walking;
        self.movement.vertical_velocity = 0.0;
        self.yaw = 0.0;
        self.pitch = -0.22;
        self.camera = CameraView::FirstPerson;
        let basis = camera_basis(self.yaw, 0.0);
        let f = (basis.forward.x.round() as i32, basis.forward.z.round() as i32);
        let r = (basis.right.x.round() as i32, basis.right.z.round() as i32);
        let eye = self.collision_cfg.eye_height;
        let feet = IVec3::new(self.player_pos.x.floor() as i32, (self.player_pos.y - eye).floor() as i32, self.player_pos.z.floor() as i32);
        let at = |i: i32, d: i32, h: i32| IVec3::new(feet.x + r.0 * i + f.0 * d, feet.y + h, feet.z + r.1 * i + f.1 * d);
        let mut edits: Vec<(IVec3, u16)> = Vec::new();
        for i in -7..=7 {
            for d in -2..=8 {
                edits.push((at(i, d, -1), block_id::COBBLESTONE));
                for h in 0..5 {
                    edits.push((at(i, d, h), if d == 8 && h < 4 { block_id::BRICKS } else { block_id::AIR }));
                }
            }
        }
        let lever = at(-5, 4, 0);
        let mut parts = vec![
            (lever, block_id::LEVER_ON),
            (at(-4, 4, 0), block_id::WIRE_OFF), (at(-3, 4, 0), block_id::WIRE_OFF),
            (at(-2, 4, 0), block_id::WIRE_OFF), (at(-1, 4, 0), block_id::WIRE_OFF),
            (at(-4, 5, 0), block_id::LAMP_OFF), (at(-2, 5, 0), block_id::LAMP_OFF),
            (at(0, 4, 0), block_id::DOOR_CLOSED), (at(0, 4, 1), block_id::DOOR_CLOSED),
            (at(-6, 2, 0), block_id::PLATE_OFF), (at(-6, 3, 0), block_id::WIRE_OFF), (at(-6, 4, 0), block_id::LAMP_OFF),
            (at(2, 4, 0), block_id::DOOR_CLOSED), (at(2, 4, 1), block_id::DOOR_CLOSED),
            (at(3, 4, 0), block_id::STORAGE_BOX), (at(4, 4, 0), block_id::HERB_CAULDRON),
            (at(6, 5, 0), block_id::INSCRIPTION_TABLE),
        ];
        for h in 0..4 {
            parts.push((at(1, 7, h), block_id::LADDER));
        }
        for i in 4..=7 {
            for h in 0..2 {
                parts.push((at(i, 7, h), block_id::BOOKSHELF));
            }
        }
        edits.extend(parts);
        let mut changed = rustc_hash::FxHashSet::default();
        for (p, id) in edits {
            if self.world.set_block(p.x, p.y, p.z, id).is_some() {
                changed.extend(SectionCoord::mesh_dependents(p));
            }
        }
        self.run_circuit(lever);
        self.gallery_storage = at(3, 4, 0);
        self.gallery_table = at(6, 5, 0);
        if let Some(renderer) = &mut self.renderer {
            for coord in changed {
                let mesh = WorldStreamer::build_sync(&self.world, &self.blocks, coord);
                renderer.upload_chunk_mesh(mesh, self.sky_seconds as f32, true);
            }
        }
        self.player_pos = DVec3::new(feet.x as f64 + 0.5, feet.y as f64 + eye + 0.02, feet.z as f64 + 0.5);
    }

    /// Lays a railway with the same calls a player's clicks make, then looks at it (verification only).
    fn view_railway(&mut self, scene: usize) {
        use koa_voxel::game::carts;
        use koa_voxel::world::rail::{is_rail, Rail};
        use koa_voxel::world::world::RaycastHit;
        let eye = DVec3::new(0.0, self.collision_cfg.eye_height, 0.0);
        self.camera = CameraView::FirstPerson;
        self.hide_hud = scene != 1;
        if scene == 0 {
            self.active_meta.mode = WorldMode::Creative;
            self.movement.mode = MovementMode::Flying;
            let base = IVec3::new(self.player_pos.x.floor() as i32, (self.player_pos.y - eye.y).floor() as i32 + 2, self.player_pos.z.floor() as i32);
            self.gallery_storage = base;
            let at = |x: i32, y: i32, z: i32| IVec3::new(base.x + x, base.y + y, base.z + z);
            // The far side climbs three blocks and comes down again.
            let hill = |x: i32, z: i32| if z == 8 { (3 - (x.abs() - 1).max(0)).max(0) } else { 0 };
            for x in -11..=11 {
                for z in -4..=12 {
                    for y in -3..12 {
                        let id = if y == -1 { block_id::GRASS } else if y < -1 { block_id::DIRT } else if y < hill(x, z) { block_id::COBBLESTONE } else { block_id::AIR };
                        self.world.set_block(base.x + x, base.y + y, base.z + z, id);
                    }
                }
            }
            let mut track: Vec<(i32, i32, u8)> = (-7..=7).map(|x| (x, 0, 0)).collect();
            track.extend((1..=8).map(|z| (7, z, 1)));
            track.extend((-7..=6).rev().map(|x| (x, 8, 2)));
            track.extend((1..=7).rev().map(|z| (-7, z, 3)));
            // A siding that meets the near side in a junction.
            track.extend((1..=5).rev().map(|z| (3, z, 3)));
            for (x, z, ahead) in track {
                self.yaw = f64::from(ahead) * std::f64::consts::FRAC_PI_2;
                let p = at(x, hill(x, z), z);
                let below = IVec3::new(p.x, p.y - 1, p.z);
                let hit = RaycastHit { block_pos: below, previous_pos: p, block: self.world.get_block(below.x, below.y, below.z, false), distance: 3.0 };
                let held = if z == 0 && (-4..=-1).contains(&x) { block_id::BOOSTER_RAIL } else { block_id::RAIL };
                self.place_rail(&hit, held);
                assert!(is_rail(self.world.get_block(p.x, p.y, p.z, false)), "rail at {x} {z}");
            }
            let lever = at(-3, 0, -1);
            self.world.set_block(lever.x, lever.y, lever.z, block_id::LEVER_ON);
            self.run_circuit(lever);
            let coords: rustc_hash::FxHashSet<SectionCoord> = (-12..=12).flat_map(|x| (-5..=13).flat_map(move |z| (-3..12).map(move |y| (x, y, z))))
                .map(|(x, y, z)| SectionCoord::from_world_block(base.x + x, base.y + y, base.z + z)).collect();
            if let Some(r) = &mut self.renderer {
                for c in coords {
                    r.upload_chunk_mesh(WorldStreamer::build_sync(&self.world, &self.blocks, c), self.sky_seconds as f32, true);
                }
            }
            self.homestead.carts.clear();
            for (x, z) in [(-6, 0), (7, 4), (3, 4)] {
                let p = at(x, 0, z);
                self.yaw = 0.0;
                self.place_cart(&RaycastHit { block_pos: p, previous_pos: p, block: self.world.get_block(p.x, p.y, p.z, false), distance: 3.0 });
            }
            assert_eq!(self.homestead.carts.len(), 3);
            self.aim_from(DVec3::new(f64::from(base.x) - 6.0, f64::from(base.y) + 7.5, f64::from(base.z) - 8.0),
                DVec3::new(f64::from(base.x) + 0.8, f64::from(base.y), f64::from(base.z) + 4.0));
            return;
        }
        let base = self.gallery_storage;
        let spot = |x: f64, y: f64, z: f64| DVec3::new(f64::from(base.x) + x, f64::from(base.y) + y, f64::from(base.z) + z);
        if scene == 5 {
            // The cart leaves the boosters and is steered into the siding.
            self.screen = ScreenState::Playing;
            self.homestead.carts.truncate(1);
            let cart = &mut self.homestead.carts[0];
            let start = spot(1.5, 0.125, 0.5);
            (cart.pos, cart.vel, cart.yaw) = ([start.x, start.y, start.z], [3.0, 0.0, 0.0], 0.0);
            let id = cart.id;
            let drive = carts::Drive { steer: 1, right: DVec3::new(0.0, 0.0, 1.0), ..Default::default() };
            for _ in 0..200 {
                carts::update(&mut self.homestead.carts, &self.world, &self.blocks, self.dimension, self.player_pos, Some((id, drive)), 0.01);
                let c = &self.homestead.carts[0];
                if c.position().z > spot(0.0, 0.0, 2.1).z { break; }
            }
            let c = &mut self.homestead.carts[0];
            log::info!("verify: junction cart at {:?} heading {:.2}", c.pos, c.yaw);
            c.vel = [0.0; 3];
            self.aim_from(spot(1.9, 3.4, -1.9), spot(3.4, 0.0, 1.0));
            return;
        }
        if scene >= 6 {
            let p = IVec3::new(base.x - 1, base.y, base.z + 4);
            if scene == 6 {
                self.commit_player_edit(p, block_id::TREASURE_CHEST);
                self.aim_from(spot(-0.5, 2.0, 1.4), spot(-0.5, 0.6, 4.5));
                for (id, n) in [(block_id::OAK_PLANKS, 64), (item::COAL, 12), (item::ARROW, 20), (item::IRON_INGOT, 7), (block_id::RAIL, 48)] {
                    self.hotbar.add(ItemStack::new(id, n));
                }
                self.hide_hud = false;
                self.find_treasure(p);
                self.open_storage(p);
            } else {
                self.screen = ScreenState::Playing;
                self.aim_from(spot(0.6, 2.3, 2.2), spot(-0.5, 1.0, 4.5));
                self.play.lid.2 = 1.0;
            }
            return;
        }
        if scene == 4 {
            self.hide_hud = false;
            self.ui_state.inv_search = "레일".into();
            self.screen = ScreenState::Inventory;
            return;
        }
        if scene == 3 {
            self.play.seat = None;
            self.aim_from(spot(-5.4, 1.9, -2.6), spot(-2.0, 0.0, 0.8));
            return;
        }
        if scene == 1 {
            for (slot, id) in [block_id::RAIL, item::CURVED_RAIL, block_id::BOOSTER_RAIL, item::MINE_CART, block_id::LEVER_OFF].into_iter().enumerate() {
                self.hotbar.slots[slot] = id;
            }
            self.hotbar.select(1);
            self.homestead.carts.truncate(1);
            let id = self.homestead.carts[0].id;
            self.board_cart(id);
        }
        // Ride from the boosters to a chosen place, exactly as the frame loop would.
        let id = self.homestead.carts[0].id;
        self.homestead.carts[0].vel = [4.0, 0.0, 0.0];
        for _ in 0..1500 {
            self.drive_cart(1.0 / 60.0, false);
            let p = self.homestead.carts[0].position();
            let there = if scene == 1 { p.z > spot(0.0, 0.0, 8.0).z && p.x < spot(5.2, 0.0, 0.0).x } else { p.z < spot(0.0, 0.0, 5.0).z && p.x < spot(-6.0, 0.0, 0.0).x };
            if there { break; }
        }
        let cart = carts::find(&self.homestead.carts, id).expect("cart").clone();
        let under = IVec3::new(cart.pos[0].floor() as i32, (cart.pos[1] + 0.02).floor() as i32, cart.pos[2].floor() as i32);
        log::info!("verify: cart {:?} at {:.1} m/s on {:?}", cart.pos, cart.speed(), Rail::from_id(self.world.get_block(under.x, under.y, under.z, false)));
        assert!(cart.on_rail && self.in_cart());
        self.homestead.carts[0].vel = [0.0; 3];
        self.hold_seat();
        self.pitch = -0.12;
        if scene == 2 {
            self.camera = CameraView::ThirdPersonFront;
        }
    }

    /// Replaces the verification world with a fresh one of `mode`; nothing is saved.
    fn load_verify_world(&mut self, mode: WorldMode) {
        self.open_world(WorldMeta {
            id: "verify-scenic".into(),
            name: "시네마틱 검증 월드".into(),
            seed: 424242,
            preset: TerrainPreset::Grand,
            mode,
            cities: WorldMeta::cities_for(mode),
            last_played_secs: now_secs(),
        }, true);
        self.city_view = None;
        self.hide_hud = false;
        self.camera = CameraView::FirstPerson;
        // Nearby terrain must exist before a scene builds on it.
        let p = self.player_pos;
        for dx in -2..=2 {
            for dz in -2..=2 {
                for dy in -1..=1 {
                    let _ = self.world.get_block(p.x as i32 + dx * 32, p.y as i32 + dy * 32, p.z as i32 + dz * 32, true);
                }
            }
        }
    }

    /// A flat stone yard in front of the player for staged scenes.
    fn verify_yard(&mut self, half: i32, depth: i32) -> IVec3 {
        let feet = self.feet();
        let o = IVec3::new(feet.x.floor() as i32, feet.y.floor() as i32 + 1, feet.z.floor() as i32);
        self.yaw = 0.0;
        for dx in -6..=depth {
            for dz in -half..=half {
                for dy in -5..40 {
                    let id = match dy {
                        -1 => if (dx + dz) % 7 == 0 { block_id::COBBLESTONE } else { block_id::GRASS },
                        d if d < 0 => block_id::DIRT,
                        _ => block_id::AIR,
                    };
                    self.world.set_block(o.x + dx, o.y + dy, o.z + dz, id);
                }
            }
        }
        self.player_pos = DVec3::new(f64::from(o.x) + 0.5, f64::from(o.y) + self.collision_cfg.eye_height + 0.02, f64::from(o.z) + 0.5);
        o
    }

    fn build_night_stage(&mut self) {
        self.gamerules.do_mob_spawning = false;
        let o = self.verify_yard(16, 26);
        self.clock.set_ticks(17_000.0);
        self.pitch = -0.08;
        let torches: &[(i32, i32)] = &[(4, -5), (4, 5), (9, -8), (9, 0), (9, 8)];
        for &(dx, dz) in torches {
            self.world.set_block(o.x + dx, o.y, o.z + dz, block_id::TORCH);
        }
        self.hotbar.collect(ItemStack::new(item::DAWN_BLADE, 1));
        self.hotbar.pick(item::DAWN_BLADE);
    }

    /// Puts the creatures in their places right before the shot.
    fn cast_night_stage(&mut self, boss: bool) {
        use koa_voxel::game::entities::EntityKind;
        self.entities.entities.clear();
        self.homestead.health = MAX_HEALTH;
        self.play.hurt = 0.0;
        self.damage_cooldown = 5.0;
        let feet = self.feet();
        let o = IVec3::new(feet.x.floor() as i32, feet.y.round() as i32, feet.z.floor() as i32);
        let at = |dx: f64, dz: f64| DVec3::new(f64::from(o.x) + dx, f64::from(o.y), f64::from(o.z) + dz);
        let cast: &[(EntityKind, f64, f64)] = if boss { &[(EntityKind::DuskLord, 9.0, 0.5)] } else {
            &[(EntityKind::DuskWraith, 6.5, -4.0), (EntityKind::ThornArcher, 7.0, -1.6), (EntityKind::CaveCrawler, 5.5, 0.6),
                (EntityKind::Puffcap, 6.5, 2.6), (EntityKind::WildBoar, 7.0, 5.0), (EntityKind::MeadowHen, 4.6, 3.4)]
        };
        for &(kind, dx, dz) in cast {
            let id = self.entities.summon(kind, at(dx, dz));
            if let Some(e) = self.entities.entities.iter_mut().find(|e| e.id == id) {
                e.yaw = std::f32::consts::PI;
            }
        }
    }

    fn build_stamp_stage(&mut self) {
        use koa_voxel::game::build::Stamp;
        let o = self.verify_yard(44, 74);
        self.clock.set_ticks(2600.0);
        self.movement.mode = MovementMode::Flying;
        let mut edits = Vec::new();
        for (i, stamp) in Stamp::ALL.into_iter().enumerate() {
            let (row, col) = (i as i32 / 5, i as i32 % 5);
            let (cx, cz) = (o.x + 22 + row * 28, o.z - 34 + col * 17);
            edits.extend(stamp.blocks().into_iter().map(|(p, id)| (IVec3::new(cx + p.x, o.y + p.y, cz + p.z), id)));
        }
        self.play.tools.begin(edits);
        self.play.tools.corner_a = Some(IVec3::new(o.x + 6, o.y, o.z - 4));
        self.play.tools.corner_b = Some(IVec3::new(o.x + 10, o.y + 4, o.z + 4));
        self.player_pos.y += 15.0;
        self.pitch = -0.32;
    }

    fn open_verification_gate(&mut self) {
        let Some(anchor) = self.world.structures().and_then(|m| m.placements.first()).map(|s| s.anchor) else { return };
        let _ = self.world.get_block(anchor.x, anchor.y + 3, anchor.z, true);
        if let Some(gate) = Gate::from_cell(&self.world, IVec3::new(anchor.x, anchor.y + 3, anchor.z)) {
            self.gate.update(Some(gate), true, 1.5);
        }
    }

    fn prepare_camp_verification(&mut self) {
        self.active_meta.mode = WorldMode::Survival;
        self.screen = ScreenState::Playing;
        self.movement.mode = MovementMode::Walking;
        self.homestead.hunger = 13.0;
        self.hotbar = HotbarState::empty();
        for stack in [
            ItemStack::new(item::IRON_PICKAXE, 1), ItemStack::new(item::IRON_SWORD, 1),
            ItemStack::new(item::COAL, 6), ItemStack::new(block_id::IRON_ORE, 3),
            ItemStack::new(item::RAW_MEAT, 4), ItemStack::new(block_id::OAK_PLANKS, 12),
            ItemStack::new(item::DIAMOND, 2), ItemStack::new(item::GOLD_INGOT, 2),
            ItemStack::new(item::DUSK_SHARD, 2),
        ] {
            self.hotbar.collect(stack);
        }
        self.hotbar.select(0);
        // Camp on open ground a little away from the verification farm.
        let start = self.player_pos + DVec3::new(-14.0, 0.0, -10.0);
        let ground_at = |world: &World, blocks: &BlockRegistry, x: i32, z: i32| -> i32 {
            let top = world.generator().surface_height(x, z) + 24;
            (top - 48..=top).rev()
                .find(|&y| {
                    let def = blocks.get(world.get_block(x, y, z, true));
                    def.collidable && !def.is_leaf
                })
                .unwrap_or(top - 24) + 1
        };
        let (sx, sz) = (start.x.floor() as i32, start.z.floor() as i32);
        let feet = ground_at(&self.world, &self.blocks, sx, sz);
        self.player_pos = DVec3::new(sx as f64 + 0.5, feet as f64 + self.collision_cfg.eye_height + 0.05, sz as f64 + 0.5);
        self.yaw = 0.35;
        let basis = camera_basis(self.yaw, 0.0);
        let right = basis.right;
        let origin = self.player_pos + basis.forward * 3.0;
        let mut changed = rustc_hash::FxHashSet::default();
        for (offset, id) in [(-2.4, block_id::WORKBENCH), (-0.8, block_id::KILN), (0.8, block_id::BED_FOOT), (2.4, block_id::WOOL), (4.0, block_id::TREASURE_CHEST)] {
            let x = (origin.x + right.x * offset).floor() as i32;
            let z = (origin.z + right.z * offset).floor() as i32;
            let y = ground_at(&self.world, &self.blocks, x, z);
            if id == block_id::BED_FOOT {
                for (dy, part) in [(-1, block_id::OAK_PLANKS), (0, block_id::BED_HEAD), (1, block_id::AIR), (2, block_id::AIR)] {
                    self.world.set_block(x + 1, y + dy, z, part);
                    changed.extend(SectionCoord::mesh_dependents(IVec3::new(x + 1, y + dy, z)));
                }
            }
            for dy in 0..3 {
                let block = if dy == 0 { id } else { block_id::AIR };
                if self.world.set_block(x, y + dy, z, block).is_some() {
                    changed.extend(SectionCoord::mesh_dependents(IVec3::new(x, y + dy, z)));
                }
            }
        }
        if let Some(renderer) = &mut self.renderer {
            for coord in changed {
                let mesh = WorldStreamer::build_sync(&self.world, &self.blocks, coord);
                renderer.upload_chunk_mesh(mesh, self.sky_seconds as f32, true);
            }
        }
        let wraith_xz = origin + basis.forward * 3.0 + right * 0.5;
        let wy = ground_at(&self.world, &self.blocks, wraith_xz.x.floor() as i32, wraith_xz.z.floor() as i32);
        self.entities.summon(koa_voxel::game::entities::EntityKind::DuskWraith,
            DVec3::new(wraith_xz.x, wy as f64, wraith_xz.z));
        self.pitch = -0.30;
    }

    fn prepare_farm_verification(&mut self) {
        self.clock.set_ticks(2400.0);
        self.screen = ScreenState::Playing;
        self.movement.mode = MovementMode::Flying;
        let x = self.player_pos.x.floor() as i32 + 7;
        let z = self.player_pos.z.floor() as i32;
        let y = self.world.generator().surface_height(x, z) + 1;
        let mut changed = rustc_hash::FxHashSet::default();
        for dz in -3_i32..=3 {
            for dx in -4_i32..=4 {
                let surface = koa_voxel::world::structures::farm_surface(
                    4, 3, dx, dz, block_id::LOG, self.active_meta.seed,
                );
                for dy in -2..=7 {
                    let id = match dy {
                        -2 => block_id::DIRT,
                        -1 => block_id::CLAY,
                        0..=2 => surface[dy as usize],
                        _ => block_id::AIR,
                    };
                    if self.world.set_block(x + dx, y + dy, z + dz, id).is_some() {
                        changed.extend(SectionCoord::mesh_dependents(IVec3::new(x + dx, y + dy, z + dz)));
                    }
                }
            }
        }
        if let Some(renderer) = &mut self.renderer {
            for coord in changed {
                let mesh = WorldStreamer::build_sync(&self.world, &self.blocks, coord);
                renderer.upload_chunk_mesh(mesh, self.sky_seconds as f32, true);
            }
        }
        let sheep = self.entities.summon(koa_voxel::game::entities::EntityKind::MeadowSheep,
            DVec3::new(x as f64 + 2.5, y as f64 + 2.0, z as f64 + 3.5));
        self.entities.feed_sheep(sheep);
        self.hotbar.assign(item::SEED);
        self.player_pos = DVec3::new(x as f64 - 7.5, y as f64 + 7.5, z as f64 + 5.0);
        self.yaw = -0.52;
        self.pitch = -0.58;
    }

    fn update_and_render(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let raw_dt = (now - self.last_frame).as_secs_f64().clamp(0.0001, 0.05);
        let dt = if self.verify.is_some() {
            raw_dt.max(1.0 / 60.0)
        } else {
            raw_dt
        };
        self.last_frame = now;
        let inst_fps = 1.0 / raw_dt as f32;
        self.fps_smooth = self.fps_smooth * 0.9 + inst_fps * 0.1;
        self.frame_ms_smooth = self.frame_ms_smooth * 0.9 + (raw_dt as f32 * 1000.0) * 0.1;
        self.ui_state.tick(dt as f32);

        // Handle Esc & global shortcuts
        if self.input.pressed_keys.contains(&KeyCode::F11) {
            self.toggle_fullscreen();
        }
        if self.input.pressed_keys.contains(&KeyCode::F10) {
            if self.screen == ScreenState::Settings {
                self.screen = self.prev_screen_before_settings;
            } else {
                self.prev_screen_before_settings = self.screen;
                self.screen = ScreenState::Settings;
            }
            self.sync_cursor_grab();
        }
        if self.input.pressed_keys.contains(&KeyCode::Escape) {
            if matches!(self.screen, ScreenState::Inventory | ScreenState::Storage)
                && self.egui_state.as_ref().is_some_and(|state| egui::DragAndDrop::has_any_payload(state.egui_ctx()))
            {
                // egui cancels the drag on Escape. Keep the bag open.
            } else if self.ui_state.rebinding_action.is_some() {
                self.ui_state.rebinding_action = None;
            } else if self.ui_state.world_dialog.take().is_some() {
                // Esc only closes the question about a world.
            } else {
                self.screen = match self.screen {
                    ScreenState::Title => ScreenState::Title,
                    ScreenState::WorldSelect => ScreenState::Title,
                    ScreenState::Playing => ScreenState::Pause,
                    ScreenState::Chat
                    | ScreenState::Pause
                    | ScreenState::Inventory
                    | ScreenState::Trade
                    | ScreenState::City
                    | ScreenState::Storage
                    | ScreenState::Inscription
                    | ScreenState::Journal
                    | ScreenState::Toolbox
                    | ScreenState::PhotoMode => {
                        if self.screen == ScreenState::PhotoMode {
                            self.leave_photo_mode();
                        }
                        ScreenState::Playing
                    }
                    ScreenState::Settings => self.prev_screen_before_settings,
                    ScreenState::Death => ScreenState::Death,
                };
                self.sync_cursor_grab();
            }
        }

        if self.screen == ScreenState::Playing {
            if self.input.action_pressed(&self.controls, Action::OpenChat) {
                self.ui_state.chat.open("");
                self.screen = ScreenState::Chat;
                self.sync_cursor_grab();
            } else if self.input.pressed_keys.contains(&KeyCode::Slash) {
                self.ui_state.chat.open("/");
                self.screen = ScreenState::Chat;
                self.sync_cursor_grab();
            } else if self.input.action_pressed(&self.controls, Action::ToggleInventory) {
                self.screen = ScreenState::Inventory;
                self.sync_cursor_grab();
            } else if self.input.action_pressed(&self.controls, Action::ToggleJournal) {
                self.screen = ScreenState::Journal;
                self.sync_cursor_grab();
            } else if self.active_meta.mode.city() && self.input.action_pressed(&self.controls, Action::OpenCityHall) {
                self.open_city_hall(self.ui_state.city_tab);
            } else if self.active_meta.mode.creative() && self.input.action_pressed(&self.controls, Action::OpenToolbox) {
                self.screen = ScreenState::Toolbox;
                self.sync_cursor_grab();
            } else if self.input.action_pressed(&self.controls, Action::TogglePhotoMode) {
                self.enter_photo_mode();
            }
        } else if matches!(self.screen, ScreenState::Inventory | ScreenState::Storage)
            && !self.egui_state.as_ref().is_some_and(|state| state.egui_ctx().wants_keyboard_input())
            && self.input.action_pressed(&self.controls, Action::ToggleInventory)
        {
            self.screen = ScreenState::Playing;
            self.sync_cursor_grab();
        } else if (self.screen == ScreenState::Journal
            && self.input.action_pressed(&self.controls, Action::ToggleJournal))
            || (self.screen == ScreenState::Toolbox && self.input.action_pressed(&self.controls, Action::OpenToolbox))
        {
            self.screen = ScreenState::Playing;
            self.sync_cursor_grab();
        } else if self.screen == ScreenState::PhotoMode
            && self.input.action_pressed(&self.controls, Action::TogglePhotoMode)
        {
            self.leave_photo_mode();
            self.screen = ScreenState::Playing;
            self.sync_cursor_grab();
        }
        if self.screen == ScreenState::PhotoMode
            && self.input.action_pressed(&self.controls, Action::ToggleHud)
        {
            self.photo.hide_hud = !self.photo.hide_hud;
        }

        if matches!(self.screen, ScreenState::Playing | ScreenState::PhotoMode)
            && self.input.action_pressed(&self.controls, Action::CapturePhoto)
        {
            self.pending_photo_capture = true;
            self.photo_capture_clean = self.screen == ScreenState::PhotoMode;
        }

        if self.screen == ScreenState::Playing
            && self.input.action_pressed(&self.controls, Action::ToggleHud)
        {
            self.hide_hud = !self.hide_hud;
        }
        if self.screen == ScreenState::Playing
            && self.input.action_pressed(&self.controls, Action::ToggleCameraView)
        {
            self.camera = self.camera.next();
            self.ui_state.show_toast(format!("🎥 {}", self.camera.label_ko()));
        }
        if self.screen != ScreenState::Chat
            && self.input.action_pressed(&self.controls, Action::ToggleDebugF3)
        {
            self.settings.show_debug_f3 = !self.settings.show_debug_f3;
        }

        // Simulation update
        let mut targeted_block: Option<IVec3> = None;
        let mut target_entity_hud_owned: Option<(String, f32, f32)> = None;
        let mut player_in_fluid_ui = false;
        let playing_input = self.screen == ScreenState::Playing;
        let mode = self.active_meta.mode;
        let survival = !mode.creative();
        self.portal_cooldown = (self.portal_cooldown - dt as f32).max(0.0);
        self.attack_cooldown = (self.attack_cooldown - dt).max(0.0);
        self.damage_cooldown = (self.damage_cooldown - dt as f32).max(0.0);
        self.interact_prompt = None;
        self.hand_swing = (self.hand_swing - dt as f32).max(0.0);
        self.mining_fraction = 0.0;
        if !playing_input { self.mining = None; }
        if !self.screen.pauses_world_sim() {
            self.sky_seconds += dt;
            if self.gamerules.do_daylight_cycle {
                let before = self.clock.ticks();
                self.clock.update(dt);
                if self.clock.ticks() < before {
                    self.dawn = self.dawn.saturating_add(1);
                }
            }
            self.weather.update(dt, !self.gamerules.do_weather_cycle);
            self.entities.daylight = world_daylight_from_ticks(self.clock.ticks());
            self.entities.hostile_targeting = survival && self.play.death.is_none();
            self.entities.hostile_spawning = !mode.city();

            if !survival && playing_input && self.input.action_pressed(&self.controls, Action::ToggleTimePause) {
                self.clock.paused = !self.clock.paused;
            }
            if !survival && playing_input && self.input.action_pressed(&self.controls, Action::StepTimeBack) {
                self.clock.step_ticks(-1000.0);
            }
            if !survival && playing_input && self.input.action_pressed(&self.controls, Action::StepTimeForward) {
                self.clock.step_ticks(1000.0);
            }
            if !survival && playing_input && self.input.action_pressed(&self.controls, Action::CycleTimePreset) {
                self.clock.cycle_preset();
            }
            if !survival && playing_input && self.input.action_pressed(&self.controls, Action::CycleWeather) {
                self.weather.cycle_phase();
            }

            // Mouse look
            if playing_input && self.input.cursor_grabbed {
                let sens = self.settings.mouse_sensitivity as f64;
                self.yaw += self.input.mouse_delta.0 * sens;
                let y_sign = if self.settings.invert_y { 1.0 } else { -1.0 };
                self.pitch = (self.pitch + self.input.mouse_delta.1 * sens * y_sign)
                    .clamp(-1.54, 1.54);
            }

            // Hotbar selection
            if playing_input && self.input.scroll_y.abs() > 0.05 {
                let dir = if self.input.scroll_y > 0.0 { -1 } else { 1 };
                self.hotbar.scroll(dir);
            }
            let num_keys = [
                KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3,
                KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6,
                KeyCode::Digit7, KeyCode::Digit8, KeyCode::Digit9,
            ];
            if playing_input {
                for (idx, nk) in num_keys.iter().enumerate() {
                    if self.input.pressed_keys.contains(nk) {
                        self.hotbar.select(idx);
                    }
                }
            }

            // Authentic Minecraft Movement: Space double-tap toggles Flying <-> Walking, Shift sneaks/descends, Wx2/Ctrl sprints
            self.drive_cart(dt, playing_input);
            let on_foot = playing_input && !self.in_cart();
            let fwd_held = on_foot && self.input.action_held(&self.controls, Action::MoveForward);
            let fwd_pressed = on_foot && self.input.action_pressed(&self.controls, Action::MoveForward);
            self.movement.update_forward_tap(dt, fwd_held, fwd_pressed);

            let up_held = on_foot && self.input.action_held(&self.controls, Action::MoveUp);
            let up_pressed = on_foot && self.input.action_pressed(&self.controls, Action::MoveUp);
            if survival {
                self.movement.mode = MovementMode::Walking;
            } else {
                self.movement.update_space_tap(dt, up_held, up_pressed);
            }
            let down_held = on_foot && self.input.action_held(&self.controls, Action::MoveDown);

            let px_cur = self.player_pos.x.floor() as i32;
            let pz_cur = self.player_pos.z.floor() as i32;
            let feet_y_cur = (self.player_pos.y - self.collision_cfg.eye_height + 0.15).floor() as i32;
            let eye_y_cur = self.player_pos.y.floor() as i32;
            let feet_b = self.world.get_block(px_cur, feet_y_cur, pz_cur, false);
            let eye_b = self.world.get_block(px_cur, eye_y_cur, pz_cur, false);
            let in_water = is_water_or_waterlogged(feet_b) || is_water_or_waterlogged(eye_b);
            let in_lava = is_lava(feet_b) || is_lava(eye_b);
            player_in_fluid_ui = in_water || in_lava;

            let sprint_held = on_foot && self.input.action_held(&self.controls, Action::Sprint);
            let wants_sprint = sprint_held || self.movement.fast_forward;
            if !wants_sprint || self.stamina >= 22.0 { self.sprint_exhausted = false; }
            let is_fast = wants_sprint && (!survival
                || (!self.sprint_exhausted && self.stamina > 1.0 && self.homestead.hunger > 6.0));
            let held_item = self.hotbar.selected_item();
            let guarding = on_foot && items::is_sword(held_item) && self.input.right_held
                && (!survival || self.stamina >= 10.0);
            self.movement.sneaking = self.movement.mode == MovementMode::Walking && down_held && !in_water && !in_lava;
            let target_crouch = if self.movement.sneaking { -0.35 } else { 0.0 };
            self.movement.crouch_eye_offset += (target_crouch - self.movement.crouch_eye_offset) * (dt * 18.0).min(1.0);

            let mut h_speed = match self.movement.mode {
                MovementMode::Flying => {
                    if is_fast { PlayerMovementState::FLY_FAST } else { PlayerMovementState::FLY_NORMAL }
                }
                MovementMode::Walking => {
                    if self.movement.sneaking {
                        PlayerMovementState::WALK_SNEAK
                    } else if is_fast {
                        PlayerMovementState::WALK_FAST
                    } else {
                        PlayerMovementState::WALK_NORMAL
                    }
                }
            };
            if self.movement.mode == MovementMode::Walking && self.homestead.effects.has(Effect::Swift) {
                h_speed *= 1.35;
            }
            if self.movement.mode == MovementMode::Walking && (in_water || in_lava) {
                h_speed *= if in_lava { 0.45 } else if self.homestead.effects.has(Effect::Gills) { 1.05 } else { 0.65 };
            }
            let on_ladder = is_climbable(feet_b) || is_climbable(eye_b);
            let on_lift = feet_b == block_id::LIFT || eye_b == block_id::LIFT;

            let target_fov_boost = if is_fast && fwd_held {
                if self.movement.mode == MovementMode::Flying { 9.0 } else { 5.5 }
            } else {
                0.0
            };
            self.movement.fov_boost += (target_fov_boost - self.movement.fov_boost) * (dt as f32 * 10.0).min(1.0);

            let basis = camera_basis(self.yaw, 0.0);
            let mut wish = DVec3::default();
            if fwd_held {
                wish = wish + basis.forward;
            }
            if on_foot && self.input.action_held(&self.controls, Action::MoveBackward) {
                wish = wish - basis.forward;
            }
            if on_foot && self.input.action_held(&self.controls, Action::MoveRight) {
                wish = wish + basis.right;
            }
            if on_foot && self.input.action_held(&self.controls, Action::MoveLeft) {
                wish = wish - basis.right;
            }
            if wish.length() > 1e-6 {
                wish = wish.normalized() * h_speed;
            }

            let mut disp = DVec3::new(wish.x * dt, 0.0, wish.z * dt);
            match self.movement.mode {
                MovementMode::Flying => {
                    let mut target_vy = 0.0;
                    if up_held {
                        target_vy += h_speed;
                    }
                    if down_held {
                        target_vy -= h_speed;
                    }
                    let target_vel = DVec3::new(wish.x, target_vy, wish.z);
                    let blend = (dt * 12.0).min(1.0);
                    self.movement.fly_vel = self.movement.fly_vel + (target_vel - self.movement.fly_vel) * blend;
                    disp = self.movement.fly_vel * dt;
                }
                MovementMode::Walking => {
                    if in_water || in_lava {
                        self.movement.update_fluid_physics(dt, in_water, in_lava, up_held, down_held);
                    } else {
                        if up_held && self.movement.grounded && (!survival || self.stamina >= 7.0)
                            && self.movement.try_jump()
                        {
                            if self.homestead.effects.has(Effect::Leap) {
                                self.movement.vertical_velocity *= 1.38;
                            }
                            if survival {
                                self.stamina -= 7.0;
                                self.exhaustion += 0.05;
                            }
                        }
                        self.movement.apply_gravity(dt * self.dimension.gravity_scale());
                        if on_lift {
                            // Lifts carry the player: jump or walk to rise, sneak to sink.
                            self.movement.vertical_velocity = if self.movement.sneaking { -14.0 }
                                else if fwd_held || up_held { 14.0 } else { 0.0 };
                        } else if on_ladder {
                            // Ladders: walk into them or hold jump to climb, sneak to hold on.
                            self.movement.vertical_velocity = if fwd_held || up_held {
                                3.4
                            } else if self.movement.sneaking {
                                0.0
                            } else {
                                self.movement.vertical_velocity.max(-2.6)
                            };
                        } else if self.homestead.effects.has(Effect::Feather) {
                            self.movement.vertical_velocity = self.movement.vertical_velocity.max(-7.0);
                        }
                        // Wings: hold jump while falling to sail forward slowly.
                        let can_glide = self.hotbar.can_glide();
                        if !can_glide && self.movement.vertical_velocity < -6.0 && self.hotbar.count(item::GLIDER) > 0
                            && self.input.action_pressed(&self.controls, Action::MoveUp)
                        {
                            self.ui_state.show_toast("날개를 등에 달아야 활공할 수 있어. 가방에서 입어 줘.");
                        }
                        let boosted = self.play.boost > 0.0;
                        self.gliding = can_glide && up_held && !self.movement.grounded
                            && (self.movement.vertical_velocity < -1.0 || boosted);
                        if self.gliding {
                            // A firework pushes the glider up and forward for a moment.
                            self.movement.vertical_velocity = if boosted { 7.0 } else { self.movement.vertical_velocity.max(-2.4) };
                            let speed = if boosted { 25.0 } else { 9.5 };
                            if boosted {
                                let tail = self.feet() + DVec3::new(0.0, 1.2, 0.0);
                                self.play.effects.sparks(tail, [1.0, 0.7, 0.3], 3, 2.0);
                            }
                            let glide = camera_basis(self.yaw, 0.0).forward * speed;
                            disp.x = glide.x * dt + wish.x * dt * 0.3;
                            disp.z = glide.z * dt + wish.z * dt * 0.3;
                            self.glide_distance += speed * dt;
                            if self.glide_distance >= 30.0 {
                                self.unlock(Challenge::Daredevil);
                            }
                        }
                    }
                    disp.y = self.movement.vertical_velocity * dt;
                }
            }

            disp = disp + self.stagger * dt;
            self.stagger = self.stagger * (-8.0 * dt).exp();
            let requested_y = disp.y;
            let (disp, hit_entity_y) = self.entities.constrain_player(self.player_pos, disp, &self.collision_cfg);
            let prev_pos = self.player_pos;
            let edge_guard = self.movement.sneaking && self.movement.grounded && !in_water && !in_lava;
            let col_res = move_player_in_world_with_sneak(
                &self.world,
                &self.blocks,
                self.player_pos,
                disp,
                &self.collision_cfg,
                edge_guard,
            );
            self.player_pos = col_res.eye_position;
            self.movement.ease_step(dt);
            self.movement.absorb_step(col_res.stepped);
            let landing_speed = -self.movement.vertical_velocity;
            self.movement.resolve_vertical_collision(col_res.hit_y || hit_entity_y, requested_y);
            // Passengers go where their seat goes.
            let prev_pos = if self.hold_seat() { self.player_pos } else { prev_pos };
            if self.movement.grounded {
                self.glide_distance = 0.0;
            }
            let feet_block = self.world.get_block(self.player_pos.x.floor() as i32,
                (self.player_pos.y - self.collision_cfg.eye_height - 0.08).floor() as i32,
                self.player_pos.z.floor() as i32, false);
            let sprung = feet_block == block_id::SPRING_PAD && self.movement.mode == MovementMode::Walking
                && self.movement.grounded && !self.movement.sneaking;
            if sprung {
                // Spring pads launch the player about eight blocks up and cancel fall damage.
                self.movement.vertical_velocity = 18.0;
                self.movement.grounded = false;
                self.audio.play(AudioCue::Launch);
                let feet = self.feet();
                self.play.effects.puff(feet, [0.6, 0.9, 0.5], 14, 0.5);
            }
            let horiz_step = ((self.player_pos.x - prev_pos.x).powi(2)
                + (self.player_pos.z - prev_pos.z).powi(2))
            .sqrt();
            if survival {
                let rate = if guarding { -9.0 } else if is_fast && horiz_step > 0.001 && !self.movement.sneaking {
                    -18.0
                } else { 15.0 };
                self.stamina = (self.stamina + rate * dt as f32).clamp(0.0, MAX_STAMINA);
                if wants_sprint && self.stamina <= 1.0 { self.sprint_exhausted = true; }
                self.exhaustion += dt as f32 * if is_fast && horiz_step > 0.001 { 0.075 } else { 0.0125 };
                if (col_res.hit_y || hit_entity_y) && requested_y < 0.0 && landing_speed > 11.0 && !sprung
                    && !in_water && !in_lava && !col_res.touched_unloaded && !on_ladder
                    && !self.homestead.effects.has(Effect::Feather)
                {
                    let skin = if self.homestead.effects.has(Effect::Stoneskin) { 0.6 } else { 1.0 };
                    self.homestead.health = (self.homestead.health - ((landing_speed - 10.0) * 0.72) as f32 * skin).max(0.0);
                    self.play.cause = "높은 곳에서 떨어졌어";
                    self.audio.play(AudioCue::Fall);
                    let feet = self.feet();
                    self.play.effects.puff(feet, [0.55, 0.50, 0.44], 18, 0.7);
                }
            }
            if self.movement.mode == MovementMode::Walking && self.movement.grounded && horiz_step > 1e-4 {
                self.movement.bob_phase += horiz_step * 2.4;
                self.movement.bob_amount += (1.0 - self.movement.bob_amount) * (dt * 12.0).min(1.0);
            } else {
                self.movement.bob_amount *= 1.0 - (dt * 10.0).min(1.0);
            }
            self.journal.travel_distance += (self.player_pos - prev_pos).length();
            self.player_vel_xz = (
                ((self.player_pos.x - prev_pos.x) / dt) as f32,
                ((self.player_pos.z - prev_pos.z) / dt) as f32,
            );

            if self.movement.mode == MovementMode::Walking && self.movement.grounded {
                self.footstep_accum += horiz_step;
                if self.footstep_accum >= if self.movement.sneaking { 1.6 } else { 1.42 } {
                    self.footstep_accum = 0.0;
                    let ground_blk = self.world.get_block(
                        self.player_pos.x.floor() as i32,
                        (self.player_pos.y - self.collision_cfg.eye_height - 0.15).floor() as i32,
                        self.player_pos.z.floor() as i32,
                        false,
                    );
                    self.audio.play_footstep(FootSurface::of(ground_blk));
                }
            } else {
                self.footstep_accum = 0.0;
            }

            if self.dimension == DimensionId::Overworld {
                let biome = self.world.generator()
                    .biome_at(self.player_pos.x.floor() as i32, self.player_pos.z.floor() as i32);
                let newly_discovered = self.journal.record_biome(biome);
                if self.verify.is_none() && self.last_biome != Some(biome)
                    && (self.last_biome.is_some() || newly_discovered)
                {
                    self.ui_state.show_biome_banner(biome.name_ko(), biome.name_en());
                }
                self.last_biome = Some(biome);
            }

            // Update living world entities, flowing fluids & random ticks
            self.entities.update_with_spawning(
                dt,
                self.player_pos,
                &self.world,
                &self.blocks,
                self.gamerules.do_mob_spawning,
            );
            if self.verify.is_none() {
                self.update_adventure(dt);
            }
            self.update_gear(dt as f32);
            self.update_plates(dt as f32);
            self.update_companions(dt as f32);
            self.update_villages(dt as f32);
            self.update_cities(dt as f32);
            let feet = self.player_pos - DVec3::new(0.0, self.collision_cfg.eye_height, 0.0);
            let bag = self.hotbar.contents().to_vec();
            if self.dropped_items.step(&self.world, &self.blocks, &mut self.hotbar, feet, dt as f32) > 0 {
                self.note_pickups(&bag);
            }
            if playing_input && self.input.cursor_grabbed && self.input.action_pressed(&self.controls, Action::DropItem) {
                self.drop_selected();
            }
            if self.gamerules.do_fluid_flow {
                let fluid_touched = self.fluids.step(dt as f32, &self.world, &self.blocks);
                for c in fluid_touched {
                    self.streamer.request_rebuild(c);
                }
            }
            if self.verify.is_none() && self.gamerules.random_tick_speed > 0 {
                let rt_touched = self.random_ticker.step(
                    dt as f32,
                    self.player_pos,
                    self.gamerules.random_tick_speed,
                    &self.world,
                    &self.blocks,
                    &mut self.fluids,
                );
                for c in rt_touched {
                    self.streamer.request_rebuild(c);
                }
            }

            // Raycast block + entity target
            let sel = self.hotbar.selected_item();
            let rc_mode = if sel == block_id::BUCKET_EMPTY {
                RaycastMode::AnyNonAir
            } else {
                RaycastMode::SolidOnly
            };
            let view_basis = camera_basis(self.yaw, self.pitch);
            let eye_ray_pos = DVec3::new(
                self.player_pos.x,
                self.player_pos.y + self.movement.eye_shift(),
                self.player_pos.z,
            );
            let hit_opt = if playing_input {
                self.world.raycast(eye_ray_pos, view_basis.forward, 8.0, rc_mode)
            } else {
                None
            };
            let entity_hit = if playing_input {
                self.entities.raycast_entity(eye_ray_pos, view_basis.forward, 8.0)
            } else {
                None
            };
            // Block reach is longer than melee reach. A creature in between still
            // shields the block even if the player is just too far away to attack.
            let entity_in_front = entity_hit.is_some_and(|eh| hit_opt.is_none_or(|bh| eh.distance < bh.distance));
            let entity_is_target = entity_in_front && entity_hit.is_some_and(|eh| eh.distance <= 5.0);
            let interact = playing_input && self.input.cursor_grabbed
                && self.input.action_pressed(&self.controls, Action::Interact);
            let use_right = playing_input && self.input.cursor_grabbed && self.input.right_pressed;
            self.play.aim = hit_opt.map(|h| h.previous_pos);
            let cart_used = self.update_cart(interact, use_right, playing_input);
            let mut handled = cart_used || self.update_ride(interact)
                || self.update_gate(hit_opt, entity_is_target, playing_input, dt as f32);
            if !cart_used && sel == item::BUILD_ROD && mode.creative() && playing_input && self.input.cursor_grabbed {
                if self.input.left_pressed || self.input.right_pressed {
                    let left = self.input.left_pressed;
                    self.use_build_rod(hit_opt, left);
                }
                // The rod marks corners; it never breaks or places by itself.
                handled = true;
            }
            if !handled && (interact || use_right) && entity_is_target {
                if let Some(eh) = entity_hit {
                    handled = self.interact_entity(eh, interact);
                }
            }
            // Bow: hold the use button to draw, release to loose an arrow.
            if !cart_used && sel == item::BOW && playing_input && self.input.cursor_grabbed {
                let has_arrow = mode.creative() || self.hotbar.count(item::ARROW) > 0;
                if self.input.right_held && has_arrow && self.hotbar.can_use(mode, item::BOW) {
                    self.bow_charge += dt as f32;
                } else if self.bow_charge > 0.0 {
                    let power = bow_power(self.bow_charge);
                    self.bow_charge = 0.0;
                    if power > 0.12 && (mode.creative() || self.hotbar.spend(item::ARROW, 1)) {
                        let mut arrow = Arrow::fire(eye_ray_pos, view_basis.forward, power, self.dimension);
                        arrow.damage *= 1.0 + 0.25 * f32::from(self.homestead.rune_rank(item::BOW, Rune::Power));
                        self.arrows.push(arrow);
                        self.hand_swing = 0.18;
                        self.audio.play(AudioCue::BowShot);
                    }
                } else if use_right && !has_arrow {
                    self.ui_state.show_toast("화살이 없어. 작업대에서 만들 수 있어.");
                }
                handled = handled || use_right || self.input.right_held;
            } else {
                self.bow_charge = 0.0;
            }
            // Spyglass: hold the use button to zoom.
            if sel == item::SPYGLASS && playing_input && self.input.right_held && self.hotbar.can_use(mode, sel) {
                self.spyglass_time += dt as f32;
                handled = true;
                if self.spyglass_time > 1.0 {
                    self.unlock(Challenge::FarSight);
                }
            } else {
                self.spyglass_time = 0.0;
            }
            if !handled && use_right {
                handled = self.use_hand_item(hit_opt);
            }
            if handled && (use_right || interact) {
                // Holding the button after using something must not start placing blocks.
                self.place_repeat_timer = 0.35;
            }

            if cart_used {
                targeted_block = None;
            } else if entity_is_target {
                let eh = entity_hit.unwrap();
                targeted_block = None;
                target_entity_hud_owned = Some((self.entity_label(eh.id, eh.kind), eh.hp, eh.max_hp));
                use koa_voxel::game::entities::EntityKind;
                self.interact_prompt = match eh.kind {
                    EntityKind::Villager => Some(format!("{} · 거래하기", self.interaction_key())),
                    EntityKind::MeadowSheep => Some(format!("{} · 양털 거두기  /  햇곡을 들고 우클릭", self.interaction_key())),
                    _ => self.interact_prompt.take(),
                };
            } else {
                targeted_block = hit_opt.map(|h| h.block_pos);
                match hit_opt.map(|hit| hit.block) {
                    Some(block_id::SERVER_RACK) if !self.movement.sneaking && self.city_inside.is_some() => {
                        self.interact_prompt = Some("우클릭 · 시청 물류 의뢰".into());
                    }
                    Some(block_id::SUNGRAIN_RIPE) => self.interact_prompt = Some("우클릭 · 햇곡 수확".into()),
                    Some(block_id::BLAST_BARREL) if !self.movement.sneaking => {
                        self.interact_prompt = Some("우클릭 · 도화선 붙이기 (3초 뒤 폭발)".into());
                    }
                    Some(block_id::TREASURE_CHEST) if !self.movement.sneaking => {
                        self.interact_prompt = Some("우클릭 · 보물 상자 열기".into());
                    }
                    Some(block_id::DUSK_ALTAR) if !self.movement.sneaking => {
                        self.interact_prompt = Some("우클릭 · 어스름 조각 3개를 바쳐 군주 부르기 (밤)".into());
                    }
                    Some(block_id::DUSK_CORE) => {
                        self.interact_prompt = Some("어스름 핵 · 부수면 더는 무리를 부르지 못해".into());
                    }
                    Some(id) if is_bed(id) && !self.movement.sneaking => {
                        self.interact_prompt = Some("우클릭 · 잠자기 / 다시 일어날 곳으로 정하기".into());
                    }
                    Some(block_id::WORKBENCH | block_id::KILN) if survival && !self.movement.sneaking => {
                        self.interact_prompt = Some("우클릭 · 제작 열기".into());
                    }
                    _ => {}
                }
            }

            if playing_input && self.input.left_held {
                self.break_repeat_timer -= dt;
            } else {
                self.break_repeat_timer = 0.0;
            }
            if playing_input && self.input.right_held {
                self.place_repeat_timer -= dt;
            } else {
                self.place_repeat_timer = 0.0;
            }
            let may_mine = self.input.may_mine(entity_in_front || self.play.aimed_cart.is_some());
            let do_break = playing_input
                && (self.input.left_pressed
                    || (self.input.left_held && self.break_repeat_timer <= 0.0));
            let do_place = playing_input
                && (self.input.right_pressed
                    || (self.input.right_held && self.place_repeat_timer <= 0.0));

            if !handled && playing_input && self.input.cursor_grabbed {
                if entity_is_target && do_break {
                    self.mining = None;
                    let eh = entity_hit.unwrap();
                    if self.attack_cooldown <= 0.0 && (!survival || self.stamina >= 12.0) && !guarding {
                        let blade = items::is_sword(sel);
                        if survival {
                            self.stamina -= if blade { 12.0 } else { 8.0 };
                            self.exhaustion += 0.1;
                        }
                        self.hand_swing = 0.28;
                        self.attack_cooldown = if blade { 0.43 } else { 0.30 };
                        let base = if self.hotbar.can_use(mode, sel) {
                            items::attack_damage(sel) + 2.0 * f32::from(self.homestead.rune_rank(sel, Rune::Keen))
                        } else { 3.0 };
                        // Striking while falling lands a critical hit.
                        let crit = self.movement.mode == MovementMode::Walking && !self.movement.grounded
                            && self.movement.vertical_velocity < -0.4 && !in_water && !in_lava && !on_ladder && !self.gliding;
                        let damage = base * if self.homestead.effects.has(Effect::Might) { 1.5 } else { 1.0 }
                            * if crit { 1.5 } else { 1.0 };
                        self.audio.play(AudioCue::Swing);
                        if let Some(res) = self.entities.damage_entity(eh.id, damage, view_basis.forward) {
                            if res.applied {
                                self.audio.play_entity_hit(res.killed);
                                self.show_hit(eye_ray_pos + view_basis.forward * eh.distance, damage, crit, res.killed);
                                if res.killed {
                                    self.on_creature_defeated(eh.id, res.kind);
                                    target_entity_hud_owned = None;
                                } else {
                                    target_entity_hud_owned = Some((self.entity_label(eh.id, res.kind), res.remaining_hp, res.max_hp));
                                }
                            }
                        }
                    }
                } else if let Some(hit) = hit_opt {
                    let picked = koa_voxel::world::block::base_state(hit.block);
                    if self.input.middle_pressed && (mode.creative() || self.hotbar.count(picked) > 0) {
                        self.hotbar.pick(picked);
                        self.audio.play_ui_click();
                    } else if do_break && may_mine && hit.block != block_id::BEDROCK && !is_fluid(hit.block) && !is_gate_block(hit.block) {
                        self.mine_block(hit, sel, dt as f32);
                    } else {
                        self.mining = None;
                        let interactive = (is_bed(hit.block) || matches!(hit.block, block_id::WORKBENCH | block_id::KILN
                            | block_id::TREASURE_CHEST | block_id::BLAST_BARREL | block_id::STORAGE_BOX
                            | block_id::DOOR_CLOSED | block_id::DOOR_OPEN | block_id::LEVER_OFF | block_id::LEVER_ON
                            | block_id::HERB_CAULDRON | block_id::INSCRIPTION_TABLE | block_id::DUSK_ALTAR)
                            || hit.block == block_id::SERVER_RACK && self.city_inside.is_some())
                            && !self.movement.sneaking;
                        if do_place && !is_gate_block(hit.block) && !interactive {
                            self.place_repeat_timer = 0.20;
                            self.place_item(hit, sel);
                        }
                    }
                } else {
                    self.mining = None;
                    if self.input.left_pressed {
                        self.hand_swing = 0.25;
                        self.audio.play(AudioCue::Swing);
                    }
                }
            } else {
                self.mining = None;
            }
            self.update_build_tools();
            self.update_play(dt as f32);
        } else if self.screen == ScreenState::Death {
            // The world goes on behind the death screen, but nothing touches the player.
            self.sky_seconds += dt;
            self.entities.hostile_targeting = false;
            self.entities.update_with_spawning(dt, self.player_pos, &self.world, &self.blocks, false);
            self.update_play(dt as f32);
        } else if self.screen == ScreenState::PhotoMode {
            // Entities hold still for the shot, but clouds, water and foliage keep moving.
            self.sky_seconds += dt;
            // The cursor stays free for the photo controls; hold the right button to look.
            let looking = self.input.right_held && self.verify.is_none();
            if looking != self.photo_looking {
                self.photo_looking = looking;
                self.sync_cursor_grab();
            }
            if self.photo_looking && self.input.cursor_grabbed {
                let sens = self.settings.mouse_sensitivity as f64;
                self.photo.yaw += self.input.mouse_delta.0 * sens;
                let y_sign = if self.settings.invert_y { 1.0 } else { -1.0 };
                self.photo.pitch = (self.photo.pitch + self.input.mouse_delta.1 * sens * y_sign)
                    .clamp(-1.54, 1.54);
            }
            let b = camera_basis(self.photo.yaw, 0.0);
            let mut move_v = DVec3::default();
            if self.input.action_held(&self.controls, Action::MoveForward) { move_v = move_v + b.forward; }
            if self.input.action_held(&self.controls, Action::MoveBackward) { move_v = move_v - b.forward; }
            if self.input.action_held(&self.controls, Action::MoveRight) { move_v = move_v + b.right; }
            if self.input.action_held(&self.controls, Action::MoveLeft) { move_v = move_v - b.right; }
            if self.input.action_held(&self.controls, Action::MoveUp) { move_v.y += 1.0; }
            if self.input.action_held(&self.controls, Action::MoveDown) { move_v.y -= 1.0; }
            if move_v.length() > 1e-6 {
                let speed = if self.input.action_held(&self.controls, Action::Sprint) { 36.0 } else { 14.0 };
                self.photo.camera_position = self.photo.camera_position + move_v.normalized() * speed * dt;
                self.photo.clamp_camera();
            }
        } else if self.screen == ScreenState::Title {
            // Gentle slow orbital breeze on title screen; the saved view stays as it was.
            self.sky_seconds += dt;
            self.play.title_yaw += dt * 0.045;
        }

        // Crafting stations near the player (scanned while the inventory is open).
        self.station_scan_timer -= dt as f32;
        if self.screen == ScreenState::Inventory && self.station_scan_timer <= 0.0 {
            self.station_scan_timer = 0.25;
            let feet = self.player_pos - DVec3::new(0.0, self.collision_cfg.eye_height, 0.0);
            let world = &self.world;
            self.stations = items::find_nearby_stations(
                |x, y, z| world.get_block(x, y, z, false),
                [feet.x.floor() as i32, feet.y.floor() as i32, feet.z.floor() as i32],
            );
        } else if self.screen != ScreenState::Inventory {
            self.station_scan_timer = 0.0;
        }

        // Choose active camera & time
        let (active_pos, active_yaw, active_pitch, active_fov, active_exp) =
            if self.screen == ScreenState::PhotoMode {
                (
                    self.photo.camera_position,
                    self.photo.yaw,
                    self.photo.pitch,
                    self.photo.fov_override,
                    Some(self.photo.exposure_override),
                )
            } else {
                let bob_fov = if self.verify.is_none() {
                    self.movement.fov_boost
                } else {
                    0.0
                };
                let (pos, mut yaw, mut pitch) = self.camera_view();
                if matches!(self.screen, ScreenState::Title | ScreenState::WorldSelect) {
                    yaw += self.play.title_yaw;
                } else if self.verify.is_none() {
                    let (sway, nod) = self.play.effects.camera_offset();
                    yaw += f64::from(sway);
                    pitch = (pitch + f64::from(nod)).clamp(-1.54, 1.54);
                }
                let zoom = if self.spyglass_time > 0.0 { 0.22 } else { 1.0 };
                let fov = (self.settings.fov_degrees + bob_fov).clamp(45.0, 115.0) * zoom;
                (pos, yaw, pitch, fov, None)
            };

        // Stream chunks around camera (frustum-first + velocity look-ahead + smooth fade-in)
        let center_sec = SectionCoord::from_world_block(
            active_pos.x.floor() as i32,
            active_pos.y.floor() as i32,
            active_pos.z.floor() as i32,
        );
        let cam_fwd_basis = camera_basis(active_yaw, 0.0);
        if let Some(r) = &mut self.renderer {
            self.streamer.update_wanted(
                center_sec,
                (cam_fwd_basis.forward.x as f32, cam_fwd_basis.forward.z as f32),
                self.player_vel_xz,
                self.settings.view_radius,
                r.uploaded_revisions(),
                &self.world,
            );
            let max_uploads = 24;
            for res in self.streamer.poll_meshes(&self.world, max_uploads) {
                r.upload_chunk_mesh(res.mesh, self.sky_seconds as f32, false);
            }
            if self.retained_scan != self.streamer.scan_generation() {
                self.retained_scan = self.streamer.scan_generation();
                r.retain_chunks(self.streamer.retain_set());
            }
            self.streamer.prune_cpu_sections(&self.world);

            if self.settings.cloud_style == CloudStyle::VoxelWorld
                && (self.sky_seconds - self.last_cloud_gen_time > 8.0 || self.last_cloud_gen_time < 0.0)
            {
                let vmesh = generate_voxel_clouds(
                    active_pos.x,
                    active_pos.z,
                    self.weather.sample().cloud_coverage,
                    self.sky_seconds,
                    self.world.seed(),
                );
                r.upload_voxel_cloud_mesh(vmesh);
                self.last_cloud_gen_time = self.sky_seconds;
            }
        }

        // Autosave dirty sections every 10 seconds.
        if self.verify.is_none() && self.last_autosave.elapsed() > Duration::from_secs(10) {
            self.last_autosave = Instant::now();
            self.streamer.enqueue_dirty_saves(&self.world, 16);
        }
        if self.verify.is_none() && !matches!(self.screen, ScreenState::Title | ScreenState::WorldSelect) {
            self.autosave_session();
        }

        let verify_shot_name = self.handle_verify_step();

        let active_ticks = if self.screen == ScreenState::PhotoMode {
            self.photo.time_override.unwrap_or_else(|| self.clock.ticks())
        } else {
            self.clock.ticks()
        };
        let weather_sample = self.weather.sample();
        let daylight = world_daylight_from_ticks(active_ticks);
        let eye_block = self.world.get_block(
            active_pos.x.floor() as i32,
            active_pos.y.floor() as i32,
            active_pos.z.floor() as i32,
            false,
        );
        let submersion_mode: u32 = if is_lava(eye_block) {
            2
        } else if is_water(eye_block) {
            1
        } else {
            0
        };
        let [gx, gy, gz, signal] = self.gate.signal();
        let gate_distance = (active_pos - DVec3::new(gx as f64, gy as f64, gz as f64)).length();
        let gate_hum = signal.abs() * (1.0 - gate_distance as f32 / 14.0).clamp(0.0, 1.0);
        let scape = self.soundscape(active_pos, weather_sample.precipitation, daylight, submersion_mode > 0, gate_hum);
        self.audio.update(
            [self.settings.master_volume, self.settings.music_volume, self.settings.ambient_volume, self.settings.sfx_volume],
            self.dimension, scape,
        );
        let biome = (self.dimension == DimensionId::Overworld).then(|| {
            self.world.generator().biome_at(active_pos.x.floor() as i32, active_pos.z.floor() as i32)
        });

        let sun_dir_now = world_sun_direction_from_ticks(active_ticks);
        let sun_azimuth = sun_dir_now.z.atan2(sun_dir_now.x);

        // Run egui UI
        let mut ui_cmd = UiCommand::None;
        let is_fast_ui = self.movement.fast_forward || (playing_input && self.input.action_held(&self.controls, Action::Sprint));
        let target_hud_ref = target_entity_hud_owned
            .as_ref()
            .map(|(n, hp, max)| (n.as_str(), *hp, *max));
        let guard = self.guard();
        let market_village = self.trader_village();
        let city_view = self.viewed_city();
        let storage_view = if self.screen == ScreenState::Storage { self.open_storage_index() } else { None };
        let shelves_view = match (self.screen, self.inscription_table) {
            (ScreenState::Inscription, Some(t)) => self.shelves_near(t),
            _ => 0,
        };
        let compass_hud = (self.hotbar.selected_item() == item::EXPLORER_COMPASS)
            .then_some(self.compass_target).flatten()
            .map(|(label, pos)| {
                let dx = f64::from(pos.x) + 0.5 - self.player_pos.x;
                let dz = f64::from(pos.z) + 0.5 - self.player_pos.z;
                (structure_label_ko(label), dz.atan2(dx), (dx * dx + dz * dz).sqrt() as f32)
            });
        let floats = self.float_labels(active_pos, active_yaw, active_pitch, active_fov);
        let boss_hud = self.entities.boss().filter(|b| (b.pos - self.player_pos).length() < 90.0).map(|b| (b.hp, b.max_hp));
        let egui_output = if let (Some(window), Some(egui_state), Some(renderer)) =
            (&self.window, &mut self.egui_state, &self.renderer)
        {
            let raw_input = egui_state.take_egui_input(window);
            let ctx = egui_state.egui_ctx().clone();
            let full_output = ctx.run(raw_input, |ctx| {
                ui_cmd = build_ui(
                    ctx,
                    self.screen,
                    &mut self.ui_state,
                    &mut self.settings,
                    &mut self.controls,
                    &mut self.hotbar,
                    AdventureUi {
                        mode: self.active_meta.mode, homestead: &self.homestead, stamina: self.stamina,
                        dawn: self.dawn, prompt: self.interact_prompt.as_deref(),
                        mining: self.mining_fraction, stations: self.stations,
                        guard,
                        compass: compass_hud,
                        spyglass: self.spyglass_time > 0.0,
                        bow_charge: self.bow_charge,
                        fishing: self.fishing.as_ref().map(|line| line.biting()),
                        camera_label: self.camera.label_ko(),
                        crosshair: self.camera != CameraView::ThirdPersonFront,
                        challenges: self.journal.challenges,
                        market: market_village.map(|v| &self.homestead.villages[v]),
                        city: city_view.map(|ci| &self.homestead.cities[ci]),
                        mayor_hud: self.active_meta.mode.city().then(|| self.homestead.cities.first()).flatten(),
                        hour: absolute_hour(self.dawn, self.clock.ticks()),
                        storage: storage_view.map(|i| &self.homestead.storage[i]),
                        treasure: self.storage_open.is_some_and(|p| self.world.get_block(p.x, p.y, p.z, false) == block_id::TREASURE_CHEST),
                        shelves: shelves_view,
                        air: self.air,
                        play: PlayHud {
                            floats: &floats,
                            pickups: &self.play.pickups,
                            hurt: self.play.hurt,
                            boss: boss_hud,
                            red_moon: self.entities.red_moon,
                            tools: &self.play.tools,
                            death: self.play.death.as_ref(),
                        },
                    },
                    &mut self.clock,
                    &mut self.weather,
                    weather_sample,
                    &mut self.photo,
                    &self.journal,
                    &self.blocks,
                    &self.block_icons,
                    &self.worlds,
                    &self.active_meta.id,
                    self.dimension,
                    self.movement.mode,
                    is_fast_ui,
                    self.movement.sneaking,
                    player_in_fluid_ui,
                    self.hide_hud,
                    active_pos,
                    biome,
                    active_yaw,
                    sun_azimuth,
                    daylight > 0.25,
                    renderer.effective_horizon_dist(),
                    self.streamer.in_flight_count(),
                    self.entities.count(),
                    target_hud_ref,
                    self.fps_smooth,
                    self.frame_ms_smooth,
                    renderer.gpu_name(),
                    renderer.backend_name(),
                    renderer.uploaded_chunk_count(),
                    renderer.uploaded_chunk_count(),
                    self.last_pressed_key,
                );
            });
            let mut platform = full_output.platform_output;
            platform.cursor_icon = window_cursor(self.input.cursor_grabbed, platform.cursor_icon);
            egui_state.handle_platform_output(window, platform);
            let prims = ctx.tessellate(full_output.shapes, full_output.pixels_per_point);
            Some((full_output.textures_delta, prims, full_output.pixels_per_point))
        } else {
            None
        };

        // Render frame
        self.entities
            .build_mesh_for_view(Some(active_pos), &mut self.entity_verts, &mut self.entity_indices);
        for drop in self.dropped_items.nearby(self.dimension, active_pos) {
            emit_drop(drop, &self.blocks, &mut self.entity_verts, &mut self.entity_indices);
        }
        // Draw the avatar whenever the camera sits outside the head (third person or a
        // photo camera that has drifted away from the eye).
        let show_avatar = (!self.camera.is_first_person() || self.screen == ScreenState::PhotoMode)
            && (active_pos - self.eye_position()).length() > 1.1;
        if show_avatar && !matches!(self.screen, ScreenState::Title | ScreenState::WorldSelect) {
            self.emit_avatar();
        }
        if !matches!(self.screen, ScreenState::Title | ScreenState::WorldSelect) {
            self.emit_gear();
        }
        self.emit_play(active_pos, active_yaw, active_pitch, daylight);
        if matches!(self.screen, ScreenState::Playing | ScreenState::Chat) && self.camera.is_first_person() && !self.hide_hud {
            self.held_mesh.held(&self.blocks, HeldView {
                item: self.hotbar.selected_item(),
                bob_phase: self.movement.bob_phase as f32,
                bob_amount: self.movement.bob_amount as f32,
                swing: 1.0 - self.hand_swing / 0.28,
                guard: self.input.right_held && items::is_sword(self.hotbar.selected_item()),
            });
        } else {
            self.held_mesh.clear();
        }
        let basis = camera_basis(active_yaw, active_pitch);
        let cam_pos_f = Vec3::new(active_pos.x as f32, active_pos.y as f32, active_pos.z as f32);
        let cam_fwd = Vec3::new(basis.forward.x as f32, basis.forward.y as f32, basis.forward.z as f32);
        let cam_right = Vec3::new(basis.right.x as f32, basis.right.y as f32, basis.right.z as f32);
        let cam_up = Vec3::new(basis.up.x as f32, basis.up.y as f32, basis.up.z as f32);

        let want_capture = self.pending_photo_capture || verify_shot_name.is_some();
        let clean_capture = self.pending_photo_capture && self.photo_capture_clean && verify_shot_name.is_none();
        let mut captured_pixels = if want_capture { Some(Vec::new()) } else { None };

        if let (Some(r), Some(w)) = (&mut self.renderer, &self.window) {
            let sz = w.inner_size();
            if sz.width > 0 && sz.height > 0 {
                r.resize(sz.width, sz.height, self.settings.vsync);
                let egui_ref = egui_output
                    .as_ref()
                    .map(|(td, pr, ppp)| (td, pr.as_slice(), *ppp));
                match r.render_frame(
                    cam_pos_f,
                    cam_fwd,
                    cam_right,
                    cam_up,
                    active_fov,
                    active_exp,
                    active_ticks,
                    self.sky_seconds,
                    dt as f32,
                    self.dimension,
                    biome.map_or(0, |b| b as u32),
                    &self.entity_verts,
                    &self.entity_indices,
                    &self.held_mesh,
                    targeted_block,
                    self.gate.signal(),
                    weather_sample,
                    submersion_mode,
                    &self.settings,
                    egui_ref,
                    captured_pixels.as_mut(),
                    !clean_capture,
                ) {
                    Ok(stats) => {
                        if let Some(shot_name) = verify_shot_name {
                            if let Some(rgba) = &captured_pixels {
                                let (ew, eh) = r.extent();
                                let out_path = self.verify.as_ref().unwrap().out_dir.join(&shot_name);
                                let _ = save_rgba_png(&out_path, ew, eh, rgba);
                                log::info!(
                                    "Saved verify screenshot {} ({}x{}) | FPS={:.1} ({:.2}ms) | GPU={} | chunks={}",
                                    shot_name, ew, eh, self.fps_smooth, self.frame_ms_smooth, stats.gpu_name, stats.uploaded_chunks
                                );
                            }
                        } else if self.pending_photo_capture {
                            self.pending_photo_capture = false;
                            if let Some(rgba) = &captured_pixels {
                                let (ew, eh) = r.extent();
                                let photos_dir = worlds_root(&self.app_root).join(&self.active_meta.id).join("photos");
                                let p = next_photo_path(&photos_dir);
                                if save_rgba_png(&p, ew, eh, rgba).is_ok() {
                                    self.journal.photos.push(PhotoRecord {
                                        path: p.to_string_lossy().into_owned(),
                                        timestamp_secs: now_secs(),
                                        biome: biome.map_or(self.dimension.name_en(), Biome::name_en).into(),
                                        world_ticks: active_ticks,
                                    });
                                    self.ui_state.show_toast("📸 스크린샷이 저장되었습니다!");
                                    if self.screen == ScreenState::PhotoMode {
                                        self.unlock(Challenge::Photographer);
                                    }
                                }
                            }
                        }
                    }
                    Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                        r.resize(sz.width, sz.height, self.settings.vsync);
                    }
                    Err(e) => {
                        log::warn!("Render error: {e:?}");
                    }
                }
            }
        }

        // Execute UI commands
        match ui_cmd {
            UiCommand::Resume | UiCommand::EnterWorld => {
                if self.screen == ScreenState::PhotoMode {
                    self.leave_photo_mode();
                }
                self.screen = if self.play.death.is_some() { ScreenState::Death } else { ScreenState::Playing };
                self.sync_cursor_grab();
            }
            UiCommand::Respawn => self.respawn(),
            UiCommand::Build(cmd) => self.build_command(cmd),
            UiCommand::OpenScreen(ScreenState::PhotoMode) => {
                self.enter_photo_mode();
            }
            UiCommand::OpenScreen(next) => {
                if next == ScreenState::Settings {
                    self.prev_screen_before_settings = self.screen;
                }
                self.screen = next;
                self.sync_cursor_grab();
            }
            UiCommand::SaveAndReturnTitle => {
                if self.save_all() {
                    self.screen = ScreenState::Title;
                    self.sync_cursor_grab();
                }
            }
            UiCommand::SaveAndQuit => {
                if self.save_all() {
                    event_loop.exit();
                }
            }
            UiCommand::SwitchWorld(id) => {
                if let Some(meta) = self.worlds.iter().find(|w| w.id == id).cloned() {
                    self.switch_world(meta);
                }
            }
            UiCommand::Craft(index) => {
                if !self.active_meta.mode.creative()
                    && RECIPES.get(index).is_some_and(|recipe| {
                        self.stations.has(recipe.station) && self.hotbar.exchange(recipe.inputs, recipe.result)
                    })
                {
                    self.audio.play(AudioCue::Trade);
                    self.journal.items_crafted = self.journal.items_crafted.saturating_add(1);
                    if RECIPES[index].station == items::Station::Cauldron {
                        self.unlock(Challenge::Brewer);
                    }
                    if matches!(RECIPES[index].station, items::Station::Kiln | items::Station::Cauldron) {
                        self.gain_experience(1);
                    }
                    match RECIPES[index].result.item {
                        block_id::WORKBENCH => self.unlock(Challenge::Workbench),
                        block_id::KILN => self.unlock(Challenge::Kiln),
                        item::IRON_PICKAXE => self.unlock(Challenge::IronAge),
                        block_id::TORCH => self.unlock(Challenge::Torchbearer),
                        _ => {}
                    }
                }
            }
            UiCommand::Trade(index) => {
                let nearby = self.trader.is_some_and(|id| self.entities.entities.iter().any(|e| {
                    e.id == id && e.hp > 0.0 && (e.pos - self.player_pos).length() < 6.0
                }));
                if nearby && OFFERS.get(index).is_some_and(|&offer| self.homestead.trade(&mut self.hotbar, offer, self.dawn)) {
                    self.audio.play(AudioCue::Trade);
                    self.ui_state.show_toast(if OFFERS[index].commission { "오늘의 마을 의뢰 완료" } else { "교환 완료" });
                    self.unlock(Challenge::Trader);
                }
            }
            UiCommand::CreateWorld { name, seed, preset, mode } => {
                let s = derive_seed(&seed);
                let created = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
                let meta = WorldMeta {
                    id: format!("world-{}", created.as_nanos()),
                    name: clean_world_name(&name, "새 월드"),
                    seed: s,
                    preset,
                    mode,
                    cities: WorldMeta::cities_for(mode),
                    last_played_secs: created.as_secs(),
                };
                match save_world_meta(&self.app_root, &meta) {
                    Ok(()) => self.switch_world(meta),
                    Err(error) => {
                        log::error!("Could not create world: {error}");
                        self.ui_state.show_toast("새 월드를 저장하지 못했어. 저장 공간을 확인해 줘.");
                    }
                }
            }
            UiCommand::CapturePhoto => {
                self.pending_photo_capture = true;
                self.photo_capture_clean = true;
            }
            UiCommand::ToggleFullscreen => {
                self.toggle_fullscreen();
            }
            UiCommand::ResetControls => {
                self.controls = ControlsConfig::default();
                let _ = self.controls.save(&self.controls_path);
                self.ui_state.show_toast("조작 키가 기본값으로 초기화되었습니다");
            }
            UiCommand::SubmitChat(line) => {
                let before = self.player_pos;
                let outcome = {
                    let mut ctx = CommandContext {
                        player_pos: &mut self.player_pos,
                        yaw: &mut self.yaw,
                        pitch: &mut self.pitch,
                        movement: &mut self.movement,
                        hotbar: &mut self.hotbar,
                        clock: &mut self.clock,
                        weather: &mut self.weather,
                        world: &self.world,
                        entities: &mut self.entities,
                        fluids: &mut self.fluids,
                        gamerules: &mut self.gamerules,
                        dimension: self.dimension,
                        mode: self.active_meta.mode,
                        custom_spawn: &mut self.custom_spawn,
                        blocks: &self.blocks,
                        eye_height: self.collision_cfg.eye_height,
                    };
                    execute_chat_input(&mut self.ui_state.chat, &line, &mut ctx)
                };
                if self.player_pos != before {
                    self.play.cart = None;
                    self.play.seat = None;
                    self.play.ride = None;
                }
                for p in outcome.notify_positions {
                    self.fluids.notify_neighbors(p, &self.world);
                }
                for c in outcome.touched_coords {
                    self.streamer.request_rebuild(c);
                }
                self.screen = ScreenState::Playing;
                self.sync_cursor_grab();
            }
            UiCommand::CloseChat => {
                self.screen = ScreenState::Playing;
                self.sync_cursor_grab();
            }
            UiCommand::None => {}
            UiCommand::MarketBuy(index) => {
                if let Some(&good) = Good::ALL.get(index) {
                    self.market_trade(good, true);
                }
            }
            UiCommand::MarketSell(index) => {
                if let Some(&good) = Good::ALL.get(index) {
                    self.market_trade(good, false);
                }
            }
            UiCommand::CityDelivery(_)
            | UiCommand::CityBuy(_)
            | UiCommand::CitySell(_)
            | UiCommand::CityInvest(_)
            | UiCommand::CityClaimDividends
            | UiCommand::CityCommission(..)
            | UiCommand::CityDemolish(_)
            | UiCommand::CityBuild(..)
            | UiCommand::CityPolicy(..)
            | UiCommand::CityDonate(_)
            | UiCommand::CityRunForMayor => self.handle_city_command(ui_cmd),
            UiCommand::StorageTake(id, count) => self.storage_transfer(id, count, false),
            UiCommand::StorageStore(id, count) => self.storage_transfer(id, count, true),
            UiCommand::StorageTakeTo(id, slot) => {
                self.storage_transfer(id, items::STACK_LIMIT, false);
                if self.hotbar.count(id) > 0 && slot < self.hotbar.slots.len() {
                    // Already on the hotbar: the two slots trade places.
                    match self.hotbar.slots.iter().position(|&i| i == id) {
                        Some(old) => self.hotbar.slots.swap(old, slot),
                        None => self.hotbar.slots[slot] = id,
                    }
                }
            }
            UiCommand::StorageTakeAll => {
                let Some(bi) = self.open_storage_index() else { return };
                let moved = self.homestead.storage[bi].take_all(&mut self.hotbar);
                if !self.homestead.storage[bi].items.is_empty() {
                    self.ui_state.show_toast("가방이 가득 찬 종류는 상자에 남겨 뒀어.");
                }
                if moved > 0 { self.audio.play(AudioCue::Pickup); }
            }
            UiCommand::StorageStoreMatching => {
                let Some(bi) = self.open_storage_index() else { return };
                if self.homestead.storage[bi].store_matching(&mut self.hotbar) > 0 {
                    self.audio.play(AudioCue::Pickup);
                }
            }
            UiCommand::Inscribe(rune) => self.inscribe(rune),
            UiCommand::Patronage => {
                if let Some(v) = self.trader_village() {
                    let creative = self.active_meta.mode.creative();
                    if creative || self.hotbar.count(item::TOKEN) >= 5 {
                        if !creative {
                            self.hotbar.spend(item::TOKEN, 5);
                        }
                        self.homestead.villages[v].patronage(5);
                        self.audio.play(AudioCue::Trade);
                        self.ui_state.show_toast("💛 마을을 후원했어. 주민들의 기분이 좋아졌어!");
                    } else {
                        self.ui_state.show_toast("후원하려면 주화 5개가 필요해.");
                    }
                }
            }
            UiCommand::Equip(id) => self.wear(id),
            UiCommand::Unequip(slot) => {
                if self.hotbar.unequip(self.active_meta.mode, slot) {
                    self.audio.play_ui_click();
                } else {
                    self.ui_state.show_toast("가방에 벗은 장비를 넣을 자리가 없어.");
                }
            }
            UiCommand::EditWorld { id, name, mode } => self.edit_world(&id, &name, mode),
            UiCommand::DeleteWorld(id) => self.delete_world(&id),
            UiCommand::RestoreWorld(id) => {
                match restore_world(&self.app_root, &id) {
                    Ok(_) => self.ui_state.show_toast("월드를 되살렸어."),
                    Err(err) => {
                        log::error!("Could not restore world {id}: {err}");
                        self.ui_state.show_toast("월드를 되살리지 못했어. 저장 폴더를 확인해 줘.");
                    }
                }
                self.refresh_worlds();
            }
            UiCommand::PurgeWorld(id) => {
                // Thousands of region files: remove them off the main thread.
                self.ui_state.deleted_worlds.retain(|w| w.id != id);
                let root = self.app_root.clone();
                std::thread::spawn(move || {
                    if let Err(err) = purge_world(&root, &id) {
                        log::error!("Could not remove world {id}: {err}");
                    }
                });
                self.ui_state.show_toast("월드를 완전히 지웠어.");
            }
        }

        if let Some(v) = &self.verify {
            if v.done {
                log::info!("Verification screenshots complete! Exiting cleanly.");
                event_loop.exit();
            }
        }

        self.input.end_frame();
        self.last_pressed_key = None;
    }

    fn village_index(&self, center: [i32; 3]) -> Option<usize> {
        self.homestead.villages.iter().position(|v| v.center[0] == center[0] && v.center[2] == center[2])
    }

    /// Economy and citizen behind a villager entity.
    fn citizen_of(&self, entity_id: u64) -> Option<(usize, usize)> {
        let (village, index) = self.entities.entities.iter().find(|e| e.id == entity_id)?.citizen?;
        let v = self.village_index(village)?;
        (usize::from(index) < self.homestead.villages[v].citizens.len()).then_some((v, usize::from(index)))
    }

    fn city_index(&self, center: [i32; 3]) -> Option<usize> {
        self.homestead.cities.iter().position(|c| c.center[0] == center[0] && c.center[2] == center[2])
    }

    /// City and resident behind a city villager entity.
    fn city_citizen_of(&self, entity_id: u64) -> Option<(usize, usize)> {
        let (center, index) = self.entities.entities.iter().find(|e| e.id == entity_id)?.citizen?;
        let ci = self.city_index(center)?;
        (usize::from(index) < self.homestead.cities[ci].residents.len()).then_some((ci, usize::from(index)))
    }

    fn entity_label(&self, id: u64, kind: koa_voxel::game::entities::EntityKind) -> String {
        if self.entities.entities.iter().any(|e| e.id == id && e.tamed) {
            return "💛 동료 여우".to_string();
        }
        if let Some((ci, r)) = self.city_citizen_of(id) {
            let city = &self.homestead.cities[ci];
            let resident = &city.residents[r];
            let hour = absolute_hour(self.dawn, self.clock.ticks());
            let job = resident.employer.map_or("구직 중", |e| koa_voxel::game::city::job_title(city.lots[usize::from(e)].state.kind));
            return format!("{} · {job} · {}", resident.name, koa_voxel::game::city::resident_activity(hour, resident).label());
        }
        if let Some((v, c)) = self.citizen_of(id) {
            let eco = &self.homestead.villages[v];
            let citizen = &eco.citizens[c];
            let hour = absolute_hour(self.dawn, self.clock.ticks());
            return format!("{} {} · {}", citizen.job.icon(), citizen.name, activity_at(hour, citizen).label());
        }
        kind.name_ko().to_string()
    }

    /// Runs village economies near the player, steers villagers through their day and
    /// starts night raids on prosperous villages.
    fn update_villages(&mut self, dt: f32) {
        self.economy_timer -= dt;
        if self.economy_timer > 0.0 || self.dimension != DimensionId::Overworld {
            return;
        }
        self.economy_timer = 1.5;
        let hour = absolute_hour(self.dawn, self.clock.ticks());
        let player = self.player_pos;
        let mut centers: Vec<IVec3> = self.world.nearby_village_centers(player).into_iter()
            .filter(|c| (f64::from(c.x) - player.x).powi(2) + (f64::from(c.z) - player.z).powi(2) < 160.0 * 160.0)
            .collect();
        centers.sort_by_key(|c| (i64::from(c.x) - player.x as i64).pow(2) + (i64::from(c.z) - player.z as i64).pow(2));
        for (rank, c) in centers.iter().enumerate() {
            let center = [c.x, c.y, c.z];
            let v = match self.village_index(center) {
                Some(v) => v,
                None => {
                    let eco = self.new_village_economy(*c, hour);
                    self.homestead.villages.push(eco);
                    self.homestead.villages.len() - 1
                }
            };
            let events = self.homestead.villages[v].advance_to(hour);
            if rank == 0 {
                self.report_economy(events);
            }
            // Daily routine: work, shop on the plaza, sleep at home.
            let eco = &self.homestead.villages[v];
            let goals: Vec<(u16, DVec3, bool)> = eco.citizens.iter().enumerate().map(|(i, citizen)| {
                let activity = activity_at(hour, citizen);
                let spot = match activity {
                    Activity::Working => citizen.work,
                    Activity::Sleeping => citizen.home,
                    Activity::Shopping | Activity::Resting => {
                        let a = i as f64 * 0.785;
                        [center[0] + (a.cos() * 4.0) as i32, center[1], center[2] + (a.sin() * 4.0) as i32]
                    }
                };
                (i as u16, DVec3::new(f64::from(spot[0]) + 0.5, f64::from(spot[1]), f64::from(spot[2]) + 0.5),
                    activity == Activity::Sleeping)
            }).collect();
            for (i, target, idle) in goals {
                self.entities.set_villager_goal(center, i, target, idle);
            }
            self.maybe_start_raid(v, hour);
        }
        // Raiders that burned in the sun or were left far behind end the raid without a reward.
        if let Some((_, ids)) = &mut self.raid {
            let entities = &self.entities.entities;
            ids.retain(|id| entities.iter().any(|e| e.id == *id && e.hp > 0.0));
            if ids.is_empty() {
                self.raid = None;
                self.ui_state.show_toast("습격하던 망령들이 흩어졌어.");
            }
        }
    }

    fn new_village_economy(&self, c: IVec3, hour: i64) -> VillageEconomy {
        use koa_voxel::world::structures::{cached_village_plan, VillageBuildingKind as K};
        let mut homes = Vec::new();
        let mut workplaces = Vec::new();
        let cached = cached_village_plan(self.world.generator(), c);
        let starter = self.world.structures().and_then(|m| m.village_plans.iter()
            .find(|p| p.center.x == c.x && p.center.z == c.z));
        if let Some(plan) = starter.or(cached.as_deref()) {
            for b in &plan.buildings {
                let p = [b.anchor.x, b.anchor.y, b.anchor.z];
                match b.kind {
                    K::Cottage | K::LHall => homes.push(p),
                    K::FarmPlot => workplaces.push((Job::Farmer, p)),
                    K::MarketHall => workplaces.push((Job::Baker, p)),
                    K::BarnStable => workplaces.push((Job::Shepherd, p)),
                    K::Blacksmith => workplaces.push((Job::Smith, p)),
                    K::Windmill => workplaces.push((Job::Farmer, p)),
                    _ => {}
                }
            }
        }
        if homes.is_empty() {
            for i in 0..4 {
                let a = f64::from(i) * 1.57 + 0.7;
                homes.push([c.x + (a.cos() * 12.0) as i32, c.y, c.z + (a.sin() * 12.0) as i32]);
            }
        }
        let seed = koa_voxel::world::terrain::hash64(self.active_meta.seed ^ (c.x as i64 as u64).wrapping_mul(31) ^ (c.z as i64 as u64).wrapping_mul(131));
        VillageEconomy::new([c.x, c.y, c.z], seed, hour, &homes, &workplaces)
    }

    fn report_economy(&mut self, events: Vec<EconomyEvent>) {
        use koa_voxel::game::commands::ChatTone;
        for event in events.into_iter().take(3) {
            let (text, tone) = match event {
                EconomyEvent::JobChange { name, from, to, reason } => (
                    format!("📈 {name} 님이 {} → {}{}(으)로 일을 바꿨어 ({} 값이 좋아서)", from.label(), to.icon(), to.label(), reason.label()),
                    ChatTone::System,
                ),
                EconomyEvent::Shortage(good) => (format!("⚠ 마을에 {}이(가) 모자라 값이 오르고 있어", good.label()), ChatTone::Warning),
                EconomyEvent::Hungry(name) => (format!("😟 {name} 님이 배고파해. 마을에 먹을거리가 부족해"), ChatTone::Warning),
            };
            self.ui_state.chat.push_msg(text, tone);
        }
    }

    fn maybe_start_raid(&mut self, v: usize, hour: i64) {
        let survival = !self.active_meta.mode.creative();
        let day = hour.div_euclid(24);
        let hod = hour_of_day(hour);
        let eco = &self.homestead.villages[v];
        let center = eco.center;
        let near = (f64::from(center[0]) - self.player_pos.x).powi(2) + (f64::from(center[2]) - self.player_pos.z).powi(2) < 72.0 * 72.0;
        if !survival || !near || !(15..=19).contains(&hod) || eco.raid_day == Some(day) || self.raid.is_some()
            || !self.gamerules.do_mob_spawning
        {
            return;
        }
        let prosperity = eco.prosperity();
        let seed = eco.seed;
        self.homestead.villages[v].raid_day = Some(day);
        let roll = koa_voxel::world::terrain::hash64(seed ^ day as u64) % 100;
        if prosperity < 40.0 || roll >= 45 {
            return;
        }
        let count = (2 + (prosperity / 80.0) as usize).min(4);
        let mut ids = Vec::new();
        for i in 0..count {
            let a = i as f64 * std::f64::consts::TAU / count as f64 + (roll as f64) * 0.1;
            let x = center[0] + (a.cos() * 20.0) as i32;
            let z = center[2] + (a.sin() * 20.0) as i32;
            let y = self.world.generator().surface_height(x, z) + 1;
            let id = self.entities.summon(koa_voxel::game::entities::EntityKind::DuskWraith,
                DVec3::new(f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5));
            if let Some(e) = self.entities.entities.iter_mut().find(|e| e.id == id) {
                e.home = DVec3::new(f64::from(center[0]), f64::from(y), f64::from(center[2]));
            }
            ids.push(id);
        }
        self.raid = Some((center, ids));
        self.audio.play(AudioCue::Growl);
        self.ui_state.show_toast(format!("🔥 마을에 어스름 망령 {count}마리가 몰려와! 주민들을 지켜 줘"));
    }

    fn on_raider_defeated(&mut self, id: u64) {
        let Some((center, ids)) = &mut self.raid else { return };
        if !ids.contains(&id) { return; }
        ids.retain(|&r| r != id);
        let center = *center;
        let remaining = ids.len();
        if let Some(v) = self.village_index(center) {
            self.homestead.villages[v].reputation = (self.homestead.villages[v].reputation + 4.0).min(100.0);
            if remaining == 0 {
                self.homestead.villages[v].patronage(0);
                for c in &mut self.homestead.villages[v].citizens {
                    c.happiness = (c.happiness + 0.2).min(1.0);
                }
            }
        }
        if remaining == 0 {
            self.raid = None;
            let reward = [ItemStack::new(item::TOKEN, 4)];
            let pos = self.player_pos;
            if self.can_give_resources(pos, &reward) {
                self.give_resources(pos, &reward);
            }
            self.ui_state.show_toast("🛡 습격을 막아냈어! 주민들이 고마움의 주화 4개를 건넸어");
            self.unlock(Challenge::Guardian);
        }
    }

    /// Simulates nearby cities, rebuilds their lots in the world, moves residents through
    /// their day and stages night raids.
    fn update_cities(&mut self, dt: f32) {
        if self.dimension != DimensionId::Overworld || !self.active_meta.mode.city() {
            return;
        }
        self.city_build_timer -= dt;
        if self.city_build_timer <= 0.0 {
            self.city_build_timer = 0.12;
            self.step_city_builder();
        }
        self.city_timer -= dt;
        if self.city_timer > 0.0 {
            return;
        }
        self.city_timer = 1.5;
        let hour = absolute_hour(self.dawn, self.clock.ticks());
        let p = self.player_pos;
        let (c, seed) = (metro::CENTER, self.active_meta.seed);
        let center = [c.x, c.y, c.z];
        let ci = match self.city_index(center) {
            Some(ci) => ci,
            None => {
                self.homestead.cities.push(koa_voxel::game::city::CityState::new(center, seed, hour));
                self.homestead.cities.len() - 1
            }
        };
        if !self.city_ready {
            // Buildings raised since generation may stand taller than the terrain cache expects.
            self.city_ready = true;
            for (i, lot) in self.homestead.cities[ci].lots.iter().enumerate() {
                let o = metro::lot_origin(c, i);
                self.streamer.raise_columns(o.x, o.z, metro::LOT_SIZE, o.y + lot.visual_height + 2);
            }
        }
        let events = self.homestead.cities[ci].advance_to(hour);
        self.report_city(ci, events);
        self.check_city_milestone(ci);
        let inside = metro::inside_city(c, p.x.floor() as i32, p.z.floor() as i32, 12).then_some(ci);
        let inside_center = inside.map(|ci| self.homestead.cities[ci].center);
        if inside_center != self.city_inside {
            if let Some(ci) = inside {
                let city = &self.homestead.cities[ci];
                let text = format!("🌆 {}에 온 걸 환영해! 인구 {}명 · [{}] 키로 시청을 열어 도시를 운영해 봐",
                    city.name, city.population(), self.key_label(Action::OpenCityHall));
                self.ui_state.show_toast(text);
                self.unlock(Challenge::CityLights);
            }
            self.city_inside = inside_center;
        }
        if let Some(ci) = inside {
            self.steer_city_residents(ci, hour);
        }
    }

    fn report_city(&mut self, ci: usize, events: Vec<koa_voxel::game::city::CityEvent>) {
        use koa_voxel::game::city::CityTone;
        use koa_voxel::game::commands::ChatTone;
        for e in events.into_iter().rev().take(4).collect::<Vec<_>>().into_iter().rev() {
            let tone = match e.tone {
                CityTone::Good => ChatTone::Success,
                CityTone::Bad => ChatTone::Warning,
                CityTone::Info | CityTone::Politics => ChatTone::System,
            };
            if e.tone == CityTone::Politics && self.homestead.cities[ci].gov.player_mayor {
                self.unlock(Challenge::Mayor);
            }
            self.ui_state.chat.push_msg(e.text, tone);
        }
    }

    fn steer_city_residents(&mut self, ci: usize, hour: i64) {
        use koa_voxel::world::city::LotKind;
        use metro::lot_origin;
        let city = &self.homestead.cities[ci];
        let center = IVec3::new(city.center[0], city.center[1], city.center[2]);
        let mut plans = Vec::new();
        for idx in 0..city.residents.len() {
            let (activity, lot) = city.resident_destination(hour, idx);
            let o = lot_origin(center, lot);
            // Each resident gets a spot on the lot's front sidewalk.
            let x = o.x + 2 + ((idx * 5) % 12) as i32;
            let z = o.z + 15;
            let pos = DVec3::new(f64::from(x) + 0.5, f64::from(center.y) + 1.0, f64::from(z) + 0.5);
            let variant = match city.residents[idx].employer.map(|e| city.lots[usize::from(e)].state.kind) {
                Some(LotKind::Barracks) => 5,
                Some(LotKind::Factory | LotKind::PowerPlant) => 4,
                Some(LotKind::Office | LotKind::TechLab | LotKind::CityHall) => 3,
                _ => (idx % 3) as u8,
            };
            let d2 = (pos.x - self.player_pos.x).powi(2) + (pos.z - self.player_pos.z).powi(2);
            if d2 < 100.0 * 100.0 {
                plans.push((idx as u16, pos, activity == koa_voxel::game::city::CityActivity::Sleeping, variant, d2));
            }
        }
        let tag_center = city.center;
        plans.sort_by(|a,b| a.4.total_cmp(&b.4));
        plans.truncate(44);
        self.entities.entities.retain(|e| !e.citizen.is_some_and(|(c,i)| c == tag_center && !plans.iter().any(|plan| plan.0 == i)));
        for (idx, pos, idle, variant, _) in plans {
            self.entities.ensure_citizen((tag_center, idx), pos, variant);
            let mut target = pos;
            if let Some(e) = self.entities.entities.iter_mut().find(|e| e.citizen == Some((tag_center,idx))) {
                e.variant = variant;
                let (cx,cz) = (f64::from(center.x),f64::from(center.z));
                if let Some((wx,wz)) = metro::crossing_waypoint(e.pos.x-cx,e.pos.z-cz,pos.z-cz) {
                    target.x = cx + wx;
                    target.z = cz + wz;
                }
            }
            self.entities.set_villager_goal(tag_center, idx, target, idle);
        }
    }

    /// Pays out the mayor's current milestone once it is reached.
    fn check_city_milestone(&mut self, ci: usize) {
        let Some(done) = self.homestead.cities[ci].claim_milestone() else { return };
        self.ui_state.show_toast(format!("🏆 시장 목표 달성: {} · 시 금고 +{:.0}", done.title, done.reward));
        self.ui_state.chat.push_msg(format!("🏆 {} 목표를 이뤘어! 특별 교부금 {:.0}이 들어왔어.", done.title, done.reward),
            koa_voxel::game::commands::ChatTone::Success);
        self.audio.play(AudioCue::Achievement);
        self.celebrate(6);
        if self.homestead.cities[ci].milestone().is_none() {
            self.unlock(Challenge::GreatMayor);
        }
    }

    /// True when every section a lot's buildings can touch is loaded.
    fn city_lot_loaded(&self, origin: IVec3, height: i32) -> bool {
        use metro::LOT_SIZE;
        let top = origin.y + height + 3;
        let mut y = origin.y;
        loop {
            for (dx, dz) in [(0, 0), (LOT_SIZE - 1, 0), (0, LOT_SIZE - 1), (LOT_SIZE - 1, LOT_SIZE - 1)] {
                if self.world.get_section(SectionCoord::from_world_block(origin.x + dx, y, origin.z + dz)).is_none() {
                    return false;
                }
            }
            if y == top { break; }
            y = (y + koa_voxel::world::types::SECTION_SIZE_I32).min(top);
        }
        true
    }

    /// Moves a few lots of the nearest city one step toward what the simulation wants:
    /// demolishing from the top down, then building layer by layer with scaffolding.
    fn step_city_builder(&mut self) {
        use koa_voxel::world::city::LotKind;
        use metro::{building_block, lot_origin, LOT_COUNT, LOT_SIZE};
        const LAYERS: i32 = 4;
        let p = self.player_pos;
        let Some(ci) = self.city_index([metro::CENTER.x, metro::CENTER.y, metro::CENTER.z]) else { return };
        let c = self.homestead.cities[ci].center;
        let center = IVec3::new(c[0], c[1], c[2]);
        let feet = p.y - self.collision_cfg.eye_height;
        let mut changed = rustc_hash::FxHashSet::default();
        let mut budget = 3;
        for k in 0..LOT_COUNT {
            if budget == 0 {
                break;
            }
            let i = (self.city_build_cursor + k) % LOT_COUNT;
            let lot = &self.homestead.cities[ci].lots[i];
            if lot.state.kind.corridor() { continue; }
            let (want, want_h) = lot.desired_visual();
            let building = lot.construction.is_some() && want.kind != LotKind::Vacant;
            let scaffold_goal = if building { lot.visual_height + 2 } else { 0 };
            if lot.visual == want && lot.visual_height >= want_h && lot.scaffold == scaffold_goal {
                continue;
            }
            let o = lot_origin(center, i);
            let reach = want_h.max(lot.visual_height).max(lot.scaffold);
            self.streamer.raise_columns(o.x, o.z, LOT_SIZE, o.y + reach + 3);
            if !self.city_lot_loaded(o, reach) {
                continue;
            }
            // Never wall the player in: wait while they stand on the lot near the working layer.
            let on_lot = p.x >= f64::from(o.x) - 1.0 && p.x <= f64::from(o.x + LOT_SIZE) + 1.0
                && p.z >= f64::from(o.z) - 1.0 && p.z <= f64::from(o.z + LOT_SIZE) + 1.0;
            let layer_y = f64::from(o.y + lot.visual_height + 1);
            if on_lot && (layer_y - feet).abs() < 3.5 {
                continue;
            }
            budget -= 1;
            let world = &self.world;
            let lot = &mut self.homestead.cities[ci].lots[i];
            let mut put = |x: i32, y: i32, z: i32, id: koa_voxel::world::types::BlockId| {
                let wp = IVec3::new(o.x + x, o.y + y, o.z + z);
                let current = world.get_block(wp.x, wp.y, wp.z, false);
                if is_bed(current) || matches!(current, block_id::STORAGE_BOX | block_id::TREASURE_CHEST) { return; }
                if current != id && world.set_block(wp.x, wp.y, wp.z, id).is_some() {
                    changed.extend(SectionCoord::mesh_dependents(wp));
                }
            };
            if lot.visual != want {
                if lot.scaffold > 0 {
                    for y in 1..=lot.scaffold {
                        put(LOT_SIZE - 1, y, LOT_SIZE - 1, block_id::AIR);
                    }
                    lot.scaffold = 0;
                }
                if lot.visual_height > 0 {
                    for _ in 0..LAYERS * 2 {
                        if lot.visual_height == 0 {
                            break;
                        }
                        let y = lot.visual_height;
                        for z in 0..LOT_SIZE {
                            for x in 0..LOT_SIZE {
                                put(x, y, z, block_id::AIR);
                            }
                        }
                        lot.visual_height -= 1;
                    }
                } else {
                    for z in 0..LOT_SIZE {
                        for x in 0..LOT_SIZE {
                            put(x, 0, z, building_block(want, x, 0, z));
                        }
                    }
                    lot.visual = want;
                }
            } else {
                for _ in 0..LAYERS {
                    if lot.visual_height >= want_h { break; }
                    lot.visual_height += 1;
                    let y = lot.visual_height;
                    for z in 0..LOT_SIZE {
                        for x in 0..LOT_SIZE {
                            put(x, y, z, building_block(want, x, y, z));
                        }
                    }
                }
            }
            let scaffold_goal = if building { lot.visual_height + 2 } else { 0 };
            if building && lot.visual == want {
                while lot.scaffold < scaffold_goal {
                    lot.scaffold += 1;
                    put(LOT_SIZE - 1, lot.scaffold, LOT_SIZE - 1, block_id::SCAFFOLD);
                }
            } else if lot.scaffold > 0 {
                for y in 1..=lot.scaffold {
                    let id = if y <= lot.visual_height { building_block(lot.visual, LOT_SIZE - 1, y, LOT_SIZE - 1) } else { block_id::AIR };
                    put(LOT_SIZE - 1, y, LOT_SIZE - 1, id);
                }
                lot.scaffold = 0;
            }
        }
        self.city_build_cursor = (self.city_build_cursor + 1) % LOT_COUNT;
        for coord in changed {
            self.streamer.request_rebuild(coord);
        }
    }

    /// City whose hall screen is open, if it still exists.
    fn viewed_city(&self) -> Option<usize> {
        self.city_view.filter(|&ci| ci < self.homestead.cities.len())
    }

    fn city_market_trade(&mut self, good: koa_voxel::game::city::CityGood, buy: bool) {
        let Some(ci) = self.viewed_city() else { return };
        let creative = self.active_meta.mode.creative();
        let city = &self.homestead.cities[ci];
        let item_id = good.item();
        let ok = if buy {
            let (units, tokens) = city.buy_quote(good);
            let goods = ItemStack::new(item_id, units);
            city.can_sell_to_player(good)
                && (creative || self.hotbar.count(item::TOKEN) >= tokens)
                && self.hotbar.can_receive(goods)
                && {
                    if !creative {
                        self.hotbar.spend(item::TOKEN, tokens);
                    }
                    self.hotbar.collect(goods);
                    self.homestead.cities[ci].player_bought(good);
                    true
                }
        } else {
            let (units, tokens) = city.sell_quote(good);
            let pay = ItemStack::new(item::TOKEN, tokens);
            city.can_buy_from_player(good)
                && (creative || self.hotbar.count(item_id) >= units)
                && self.hotbar.can_receive(pay)
                && {
                    if !creative {
                        self.hotbar.spend(item_id, units);
                        self.hotbar.collect(pay);
                    }
                    self.homestead.cities[ci].player_sold(good);
                    true
                }
        };
        if ok {
            self.audio.play(AudioCue::Trade);
            self.journal.market_trades = self.journal.market_trades.saturating_add(1);
            if self.journal.market_trades >= 10 {
                self.unlock(Challenge::Tycoon);
            }
        } else {
            self.ui_state.show_toast(if buy { "주화나 도시 재고가 부족해." } else { "물건이 부족하거나 거래소 자금이 모자라." });
        }
    }

    /// Takes `tokens` from the player (free in Creative). False when they cannot pay.
    fn pay_tokens(&mut self, tokens: u16) -> bool {
        if self.active_meta.mode.creative() {
            return true;
        }
        if self.hotbar.count(item::TOKEN) < tokens {
            self.ui_state.show_toast(format!("주화 {tokens}개가 필요해."));
            return false;
        }
        self.hotbar.spend(item::TOKEN, tokens);
        true
    }

    fn handle_city_command(&mut self, cmd: UiCommand) {
        use koa_voxel::game::city::{CityGood, CityState};
        use koa_voxel::world::city::LotKind;
        let Some(ci) = self.viewed_city() else { return };
        let hour = absolute_hour(self.dawn, self.clock.ticks());
        match cmd {
            UiCommand::CityDelivery(i) => {
                let creative = self.active_meta.mode.creative();
                if self.homestead.cities[ci].deliver(i, &mut self.hotbar, creative) {
                    self.audio.play(AudioCue::Trade);
                    self.ui_state.show_toast("납품 완료! 도시 재고가 늘고 평판이 3 올랐어.");
                    self.unlock(Challenge::Courier);
                    self.gain_experience(4);
                } else {
                    self.ui_state.show_toast("이미 납품했거나 재료 또는 가방 공간이 부족해.");
                }
            }
            UiCommand::CityBuy(g) => {
                if let Some(&good) = CityGood::ALL.get(g) {
                    self.city_market_trade(good, true);
                }
            }
            UiCommand::CitySell(g) => {
                if let Some(&good) = CityGood::ALL.get(g) {
                    self.city_market_trade(good, false);
                }
            }
            UiCommand::CityInvest(f) => {
                if f < self.homestead.cities[ci].firms.len() && self.pay_tokens(5) {
                    self.homestead.cities[ci].invest(f, 5);
                    let name = self.homestead.cities[ci].firms[f].name.clone();
                    self.audio.play(AudioCue::Trade);
                    self.ui_state.show_toast(format!("📈 {name}에 주화 5개를 투자했어. 이익이 나면 매일 배당금이 쌓여"));
                }
            }
            UiCommand::CityClaimDividends => {
                let tokens = self.homestead.cities[ci].claim_dividends();
                if tokens == 0 {
                    self.ui_state.show_toast("아직 받을 배당금이 1주화도 안 돼.");
                    return;
                }
                let stack = [ItemStack::new(item::TOKEN, tokens)];
                let pos = self.player_pos;
                if self.can_give_resources(pos, &stack) {
                    self.give_resources(pos, &stack);
                    self.audio.play(AudioCue::Trade);
                    self.ui_state.show_toast(format!("💰 배당금 주화 {tokens}개를 받았어!"));
                    self.unlock(Challenge::Shareholder);
                } else {
                    self.homestead.cities[ci].player_dividends += f32::from(tokens);
                    self.ui_state.show_toast("가방이 꽉 찼어.");
                }
            }
            UiCommand::CityCommission(lot, kind) => {
                let Some(&kind) = LotKind::ALL.get(kind) else { return };
                let cost = CityState::commission_cost(kind);
                let vacant = self.homestead.cities[ci].lots.get(lot).is_some_and(|l| l.state.kind == LotKind::Vacant && l.construction.is_none());
                if kind.buildable() && vacant && self.pay_tokens(cost) {
                    self.homestead.cities[ci].commission(lot, kind, cost, hour);
                    self.audio.play(AudioCue::Trade);
                    self.ui_state.show_toast(format!("🔨 {}{} 공사를 의뢰했어. 가까이 있으면 올라가는 걸 볼 수 있어", kind.icon(), kind.label()));
                }
            }
            UiCommand::CityDemolish(lot) => {
                if self.homestead.cities[ci].order_demolition(lot) {
                    self.ui_state.show_toast("🚧 철거 명령을 내렸어.");
                } else {
                    self.ui_state.show_toast("지금은 철거할 수 없어.");
                }
            }
            UiCommand::CityBuild(lot, kind) => {
                let Some(&kind) = LotKind::ALL.get(kind) else { return };
                if self.homestead.cities[ci].order_build(lot, kind, hour) {
                    self.ui_state.show_toast(format!("🔨 시 예산으로 {}{} 공사를 시작했어", kind.icon(), kind.label()));
                } else {
                    self.ui_state.show_toast("시 금고가 부족하거나 지을 수 없는 자리야.");
                }
            }
            UiCommand::CityPolicy(tax, budget) => {
                self.homestead.cities[ci].set_policy(tax, budget);
                self.ui_state.show_toast("📜 새 정책을 공포했어.");
            }
            UiCommand::CityDonate(party) => {
                if self.pay_tokens(3) {
                    self.homestead.cities[ci].donate_to_party(party, 3);
                    self.ui_state.show_toast("📮 후원금을 보냈어. 다음 선거에서 지지가 늘어날 거야");
                }
            }
            UiCommand::CityRunForMayor => {
                if self.homestead.cities[ci].run_for_mayor() {
                    self.ui_state.show_toast("📮 시장 선거에 출마했어! 평판과 시민 행복이 표로 이어져");
                } else {
                    self.ui_state.show_toast("출마하려면 이 도시 평판이 30 이상이어야 해.");
                }
            }
            _ => {}
        }
    }

    fn open_city_hall(&mut self, tab: u8) {
        let Some(ci) = self.city_index([metro::CENTER.x, metro::CENTER.y, metro::CENTER.z]) else { return };
        self.city_view = Some(ci);
        self.ui_state.city_policy = None;
        self.ui_state.city_tab = tab;
        self.screen = ScreenState::City;
        self.audio.play_ui_click();
        self.sync_cursor_grab();
    }

    /// Short label of the key bound to `action`, for prompts.
    fn key_label(&self, action: Action) -> String {
        self.controls.bindings.get(&action).map(|k| k.trim_start_matches("Key").to_string()).unwrap_or_default()
    }

    /// Village market of the current trader, if any.
    fn trader_village(&self) -> Option<usize> {
        self.trader.and_then(|id| self.citizen_of(id)).map(|(v, _)| v)
    }

    fn market_trade(&mut self, good: Good, buy: bool) {
        let Some(v) = self.trader_village() else { return };
        let mode = self.active_meta.mode;
        let eco = &self.homestead.villages[v];
        let item_id = good.item();
        let ok = if buy {
            let (units, tokens) = eco.buy_quote(good);
            let goods = ItemStack::new(item_id, units);
            eco.can_sell_to_player(good)
                && (mode.creative() || self.hotbar.count(item::TOKEN) >= tokens)
                && self.hotbar.can_receive(goods)
                && {
                    if !mode.creative() {
                        self.hotbar.spend(item::TOKEN, tokens);
                    }
                    self.hotbar.collect(goods);
                    self.homestead.villages[v].player_bought(good);
                    true
                }
        } else {
            let (units, tokens) = eco.sell_quote(good);
            let pay = ItemStack::new(item::TOKEN, tokens);
            eco.can_buy_from_player(good)
                && (mode.creative() || self.hotbar.count(item_id) >= units)
                && self.hotbar.can_receive(pay)
                && {
                    if !mode.creative() {
                        self.hotbar.spend(item_id, units);
                        self.hotbar.collect(pay);
                    }
                    self.homestead.villages[v].player_sold(good);
                    true
                }
        };
        if ok {
            self.audio.play(AudioCue::Trade);
            self.journal.market_trades = self.journal.market_trades.saturating_add(1);
            if self.journal.market_trades >= 10 {
                self.unlock(Challenge::Tycoon);
            }
            self.unlock(Challenge::Trader);
        } else {
            self.ui_state.show_toast(if buy { "주화나 마을 재고가 부족해." } else { "물건이 부족하거나 마을 금고가 비었어." });
        }
    }

    fn unlock(&mut self, challenge: Challenge) {
        if self.verify.is_some() || !self.journal.challenges.unlock(challenge) {
            return;
        }
        self.ui_state.show_achievement(challenge.icon(), challenge.title(), challenge.goal());
        self.gain_experience(10);
        self.audio.play(AudioCue::Achievement);
        self.ui_state.chat.push_msg(format!("🏆 도전과제 달성: {} — {}", challenge.title(), challenge.goal()),
            koa_voxel::game::commands::ChatTone::Success);
    }

    fn on_creature_defeated(&mut self, id: u64, kind: koa_voxel::game::entities::EntityKind) {
        self.journal.creatures_defeated = self.journal.creatures_defeated.saturating_add(1);
        self.gain_experience(kind.experience());
        self.drop_entity_loot(id, kind);
        if kind.is_night_stalker() {
            self.unlock(Challenge::WraithHunter);
            self.on_raider_defeated(id);
        } else if kind == koa_voxel::game::entities::EntityKind::DuskLord {
            let at = self.entities.entities.iter().find(|e| e.id == id).map_or(self.player_pos, |e| e.pos);
            self.on_boss_defeated(at);
        }
    }

    /// Fills a treasure chest the first time someone opens or breaks it. Its contents are kept
    /// like a storage box's from then on, so an emptied chest stays empty.
    fn find_treasure(&mut self, p: IVec3) {
        if self.homestead.storage_at(self.dimension, [p.x, p.y, p.z]).is_some() { return; }
        let garden = koa_voxel::world::structures::garden_in_cell(
            self.world.generator(), self.world.structures().map(|m| m.as_ref()), p,
        ).is_some_and(|site| site.local_position(2, 6, -2) == p);
        let mut items = treasure_loot(self.active_meta.seed, [p.x, p.y, p.z], self.dimension);
        if garden {
            items.push(ItemStack::new(block_id::SUN_TILE, 9));
        }
        let pos = Self::block_center(p) + DVec3::new(0.0, 0.6, 0.0);
        self.homestead.storage.push(koa_voxel::game::alchemy::StorageBox { dimension: self.dimension, pos: [p.x, p.y, p.z], items });
        self.journal.treasures_opened = self.journal.treasures_opened.saturating_add(1);
        self.play.effects.sparks(pos, [1.0, 0.84, 0.36], 40, 4.5);
        self.unlock(Challenge::TreasureHunter);
        if garden {
            self.unlock(Challenge::Gardener);
            self.ui_state.chat.push_msg(
                "온실지기의 메모  ·  밭 흙 바로 아래에 태양 타일을 깔면 햇곡이 두 배 빨리 자라. 괭이로 익은 햇곡을 우클릭하면 주변 3×3칸을 함께 수확해.",
                koa_voxel::game::commands::ChatTone::Success,
            );
        }
        if let Some(ci) = self.city_inside.and_then(|center| self.city_index(center)) {
            let city = &self.homestead.cities[ci];
            let [x,y,z] = city.center;
            if p.y == y + 45 && metro::lot_at(IVec3::new(x,y,z),p.x,p.z)
                .is_some_and(|i| city.lots[i].state.kind == koa_voxel::world::city::LotKind::Observatory) {
                self.unlock(Challenge::Skyline);
            }
        }
        self.gain_experience(8);
        if self.dimension == DimensionId::Overworld && p.y < self.world.generator().surface_height(p.x, p.z) - 10 {
            self.unlock(Challenge::Delver);
        }
    }

    /// Extends the clicked face by one layer: up to 3×3 matching blocks, each copied outward.
    fn use_builder_wand(&mut self, hit: RaycastHit) {
        let n = IVec3::new(
            hit.previous_pos.x - hit.block_pos.x,
            hit.previous_pos.y - hit.block_pos.y,
            hit.previous_pos.z - hit.block_pos.z,
        );
        let block = hit.block;
        let mode = self.active_meta.mode;
        if is_bed(block) || items::placeable_block(block).is_none() || is_fluid(block) || is_gate_block(block)
            || matches!(block, block_id::BEDROCK | block_id::TREASURE_CHEST)
        {
            self.ui_state.show_toast("이 블록은 지팡이로 늘릴 수 없어.");
            return;
        }
        let (u, v) = if n.x != 0 {
            (IVec3::new(0, 1, 0), IVec3::new(0, 0, 1))
        } else if n.y != 0 {
            (IVec3::new(1, 0, 0), IVec3::new(0, 0, 1))
        } else {
            (IVec3::new(1, 0, 0), IVec3::new(0, 1, 0))
        };
        let mut placed = 0;
        for a in -1..=1 {
            for b in -1..=1 {
                if !mode.creative() && self.hotbar.count(block) == 0 {
                    break;
                }
                let base = IVec3::new(hit.block_pos.x + u.x * a + v.x * b, hit.block_pos.y + u.y * a + v.y * b,
                    hit.block_pos.z + u.z * a + v.z * b);
                let target = IVec3::new(base.x + n.x, base.y + n.y, base.z + n.z);
                if self.world.get_block(base.x, base.y, base.z, false) != block {
                    continue;
                }
                let current = self.world.get_block(target.x, target.y, target.z, false);
                if current != block_id::AIR && !is_replaceable_flora(current) {
                    continue;
                }
                if player_overlaps_block(self.player_pos, target, &self.collision_cfg) {
                    continue;
                }
                if self.commit_player_edit(target, block) {
                    if !mode.creative() {
                        self.hotbar.spend(block, 1);
                    }
                    placed += 1;
                }
            }
        }
        if placed > 0 {
            self.journal.blocks_placed += placed;
            self.hand_swing = 0.22;
            self.audio.play_block_place(FootSurface::of(block));
        } else if !mode.creative() && self.hotbar.count(block) == 0 {
            self.ui_state.show_toast("늘릴 블록이 가방에 있어야 해.");
        }
    }

    /// Blows up the barrel at `center`: clears a rough sphere, hurts what is nearby and
    /// sets off other barrels caught in the blast.
    fn explode(&mut self, center: IVec3) {
        if self.world.get_block(center.x, center.y, center.z, false) != block_id::BLAST_BARREL {
            return;
        }
        let survival = !self.active_meta.mode.creative();
        let radius = 3.4_f64;
        let r = radius.ceil() as i32;
        let mut changed = rustc_hash::FxHashSet::default();
        let mut drops = Vec::new();
        let mut chained = Vec::new();
        let mut removed = Vec::new();
        let seed = koa_voxel::world::terrain::hash64(self.active_meta.seed ^ (center.x as i64 as u64) ^ ((center.z as i64 as u64) << 20));
        for dy in -r..=r {
            for dz in -r..=r {
                for dx in -r..=r {
                    let d = f64::from(dx * dx + dy * dy + dz * dz).sqrt();
                    let jitter = (koa_voxel::world::terrain::hash64(seed ^ ((dx + 8) as u64) ^ (((dy + 8) as u64) << 8) ^ (((dz + 8) as u64) << 16)) % 100) as f64 / 100.0;
                    if d > radius - 0.6 * jitter {
                        continue;
                    }
                    let p = IVec3::new(center.x + dx, center.y + dy, center.z + dz);
                    let b = self.world.get_block(p.x, p.y, p.z, false);
                    if b == block_id::AIR || b == block_id::BEDROCK || is_gate_block(b) || is_fluid(b) || b == block_id::TREASURE_CHEST {
                        continue;
                    }
                    if b == block_id::BLAST_BARREL && p != center {
                        chained.push(p);
                        continue;
                    }
                    if b == block_id::STORAGE_BOX {
                        // Never lose what was stored: the box survives when its contents cannot spill.
                        if !self.spill_storage(p) { continue; }
                    }
                    if let Some(partner) = self.world.bed_partner_removal(p, b) {
                        let q = partner.position;
                        if self.world.set_block(q.x, q.y, q.z, block_id::AIR).is_some() {
                            changed.extend(SectionCoord::mesh_dependents(q));
                            removed.push(q);
                            self.fluids.notify_neighbors(q, &self.world);
                        }
                    }
                    if let Some(coord) = self.world.set_block(p.x, p.y, p.z, block_id::AIR) {
                        changed.extend(SectionCoord::mesh_dependents(p));
                        changed.insert(coord);
                        removed.push(p);
                        self.fluids.notify_neighbors(p, &self.world);
                        if survival && b != block_id::BLAST_BARREL && drops.len() < 10 && jitter < 0.3 {
                            let reward = items::block_drops(b, items::EMPTY)[0];
                            if reward.count > 0 {
                                drops.push((Self::block_center(p), reward));
                            }
                        }
                    }
                }
            }
        }
        // Plants and other supported blocks left hanging over the crater fall too.
        for p in removed {
            for (pos, _) in self.world.cascade_unsupported_around(p) {
                changed.extend(SectionCoord::mesh_dependents(pos));
            }
        }
        for coord in changed {
            self.streamer.request_rebuild(coord);
        }
        let c = Self::block_center(center);
        for (pos, stack) in drops {
            let away = (pos - c).normalized();
            self.dropped_items.spawn(self.dimension, pos, stack, away * 3.0 + DVec3::new(0.0, 3.0, 0.0), 0.3);
        }
        for p in chained {
            if !self.fuses.iter().any(|(f, _)| *f == p) {
                self.fuses.push((p, 0.4));
            }
        }
        self.play.effects.explosion(c);
        self.play.effects.shake(((1.0 - (c - self.player_pos).length() / 40.0) as f32).max(0.0));
        self.sound_at(AudioCue::Explosion, c, 140.0);
        self.damage_cooldown = 0.0;
        self.blast_damage(c, 6.0, 16.0, 14.0, "폭발에 휘말렸어");
        self.unlock(Challenge::Demolition);
    }

    /// Throws the contents of a storage box on the ground and forgets the box. False (and
    /// nothing changes) when there is no room for them.
    fn spill_storage(&mut self, p: IVec3) -> bool {
        let Some(bi) = self.homestead.storage_at(self.dimension, [p.x, p.y, p.z]) else { return true };
        let pos = Self::block_center(p);
        let contents = self.homestead.storage[bi].items.clone();
        if !self.dropped_items.room_for(self.dimension, pos, &contents, 1.0) {
            return false;
        }
        for (i, stack) in contents.into_iter().enumerate() {
            let a = i as f64 * 2.39996;
            self.dropped_items.spawn(self.dimension, pos, stack, DVec3::new(a.cos() * 1.6, 2.2, a.sin() * 1.6), 1.0);
        }
        self.homestead.storage.swap_remove(bi);
        true
    }

    fn use_fishing_rod(&mut self) {
        if let Some(line) = self.fishing.take() {
            self.hand_swing = 0.2;
            if line.biting() {
                let mut stack = line.catch();
                let lure = f32::from(self.homestead.rune_rank(item::FISHING_ROD, Rune::Lure));
                let roll = (hash64(u64::from(self.journal.fish_caught) ^ (self.sky_seconds * 977.0) as u64) >> 11) as f32 / (1u64 << 53) as f32;
                if roll < 0.15 * lure {
                    stack.count = stack.count.saturating_add(1);
                }
                self.gain_experience(2);
                if !self.active_meta.mode.creative() && !self.hotbar.can_receive(stack) {
                    self.dropped_items.spawn(self.dimension, self.player_pos, stack, DVec3::default(), 0.3);
                } else {
                    self.hotbar.collect(stack);
                }
                self.journal.fish_caught = self.journal.fish_caught.saturating_add(1);
                self.audio.play(AudioCue::Splash);
                let label = items::definition(stack.item, &self.blocks).map_or("무언가", |d| d.label);
                self.ui_state.show_toast(format!("🎣 {}을(를) 낚았어!", label));
                self.unlock(Challenge::FirstCatch);
            }
            return;
        }
        let eye = self.eye_position();
        let forward = camera_basis(self.yaw, self.pitch).forward;
        let hit = self.world.raycast(eye, forward, 24.0, RaycastMode::AnyNonAir);
        match hit {
            Some(h) if is_water_or_waterlogged(h.block) => {
                let bobber = DVec3::new(f64::from(h.block_pos.x) + 0.5, f64::from(h.block_pos.y) + 0.86,
                    f64::from(h.block_pos.z) + 0.5);
                let seed = (self.sky_seconds * 1000.0) as u64 ^ self.journal.fish_caught.wrapping_mul(0x9E37);
                self.fishing = Some(FishingLine::cast(bobber, seed));
                self.hand_swing = 0.24;
                self.audio.play(AudioCue::Splash);
            }
            _ => self.ui_state.show_toast("가까운 물을 겨눠서 낚싯대를 던져."),
        }
    }

    /// Arrows, fishing, the explorer compass and travel challenges.
    fn update_gear(&mut self, dt: f32) {
        // Arrows
        let mut arrows = std::mem::take(&mut self.arrows);
        let mut defeated = Vec::new();
        let survival = !self.active_meta.mode.creative();
        let feet = self.player_pos - DVec3::new(0.0, self.collision_cfg.eye_height, 0.0);
        arrows.retain_mut(|arrow| {
            if arrow.dimension != self.dimension {
                return false;
            }
            if arrow.stuck {
                arrow.age += dt;
                if arrow.hostile { return arrow.age < 8.0; }
                let near = (arrow.pos - (feet + DVec3::new(0.0, 0.6, 0.0))).length() < 1.5;
                if near && survival && arrow.age > 0.4 && self.hotbar.can_receive(ItemStack::new(item::ARROW, 1)) {
                    self.hotbar.collect(ItemStack::new(item::ARROW, 1));
                    return false;
                }
                return arrow.age < 60.0;
            }
            let (start, vel, len) = arrow.integrate(f64::from(dt));
            let dir = vel.normalized();
            if arrow.hostile {
                let reach = self.world.raycast(start, dir, len, RaycastMode::SolidOnly).map_or(len, |b| b.distance);
                if survival && self.play.death.is_none() && self.arrow_hits_player(start, dir, reach, arrow.damage) {
                    return false;
                }
            } else if let Some(eh) = self.entities.raycast_entity(start, dir, len + 0.1) {
                let block_first = self.world.raycast(start, dir, len, RaycastMode::SolidOnly)
                    .is_some_and(|b| b.distance < eh.distance);
                if !block_first {
                    if let Some(res) = self.entities.damage_entity(eh.id, arrow.damage, dir) {
                        if res.applied {
                            self.audio.play_entity_hit(res.killed);
                            self.show_hit(start + dir * eh.distance, arrow.damage, false, res.killed);
                            if (arrow.origin - start).length() >= 16.0 {
                                defeated.push((0, None));
                            }
                            if res.killed {
                                defeated.push((eh.id, Some(res.kind)));
                            }
                        }
                    }
                    return false;
                }
            }
            if let Some(b) = self.world.raycast(start, dir, len, RaycastMode::SolidOnly) {
                arrow.pos = start + dir * (b.distance - 0.05).max(0.0);
                arrow.stuck = true;
                arrow.age = 0.0;
                self.sound_at(AudioCue::ArrowHit, arrow.pos, 24.0);
                return true;
            }
            arrow.age < 12.0 && arrow.pos.y > -128.0
        });
        self.arrows = arrows;
        for (id, kind) in defeated {
            match kind {
                Some(kind) => self.on_creature_defeated(id, kind),
                None => self.unlock(Challenge::Marksman),
            }
        }

        // Blast barrels
        if !self.fuses.is_empty() {
            let mut ready = Vec::new();
            for (p, t) in &mut self.fuses {
                *t -= dt;
                if *t <= 0.0 {
                    ready.push(*p);
                }
            }
            self.fuses.retain(|(_, t)| *t > 0.0);
            for i in 0..self.fuses.len() {
                let c = Self::block_center(self.fuses[i].0) + DVec3::new(0.0, 0.62, 0.0);
                self.play.effects.sparks(c, [1.0, 0.66, 0.24], 1, 2.2);
            }
            for p in ready {
                self.explode(p);
            }
        }

        // Fishing
        let rod_held = self.hotbar.selected_item() == item::FISHING_ROD;
        if let Some(line) = &mut self.fishing {
            let far = (line.bobber - self.player_pos).length() > 30.0;
            if !rod_held || far || !matches!(self.screen, ScreenState::Playing | ScreenState::Chat) {
                self.fishing = None;
            } else if line.update(dt) {
                self.audio.play(AudioCue::Splash);
                self.ui_state.show_toast("🎣 찌가 물렸어! 지금 우클릭!");
            }
        }

        // Explorer compass
        let compass = self.hotbar.selected_item() == item::EXPLORER_COMPASS;
        if compass {
            self.compass_timer -= dt;
            if self.compass_timer <= 0.0 {
                self.compass_timer = 3.0;
                let origin = IVec3::new(self.player_pos.x.floor() as i32, self.player_pos.y.floor() as i32,
                    self.player_pos.z.floor() as i32);
                let queries: &[&str] = match self.dimension {
                    DimensionId::Overworld => &["keep", "pyramid", "watchtower", "vault", "garden", "mine", "cave"],
                    DimensionId::EmberDepths => &["citadel"],
                    DimensionId::AetherIsles => &["pavilion"],
                };
                let manifest = self.world.structures().map(|m| &**m);
                let mut best: Option<(&'static str, IVec3, i64)> = None;
                for q in queries {
                    if let Some((label, pos)) = locate_nearest_structure(self.world.generator(), manifest, origin, q) {
                        let d = i64::from(pos.x - origin.x).pow(2) + i64::from(pos.z - origin.z).pow(2);
                        if best.is_none_or(|b| d < b.2) {
                            best = Some((label, pos, d));
                        }
                    }
                }
                self.compass_target = best.map(|(l, p, _)| (l, p));
            }
            if let Some((_, pos)) = self.compass_target {
                let d = DVec3::new(f64::from(pos.x) - self.player_pos.x, 0.0, f64::from(pos.z) - self.player_pos.z).length();
                if d < 14.0 {
                    self.unlock(Challenge::Pathfinder);
                }
            }
        }

        // Travel and dimension challenges
        if self.challenge_seen_dim != Some(self.dimension) {
            self.challenge_seen_dim = Some(self.dimension);
            match self.dimension {
                DimensionId::EmberDepths => self.unlock(Challenge::EmberVisitor),
                DimensionId::AetherIsles => self.unlock(Challenge::SkyVisitor),
                DimensionId::Overworld => {}
            }
        }
        if self.journal.travel_distance >= 2000.0 {
            self.unlock(Challenge::Wanderer);
        }
    }

    fn emit_gear(&mut self) {
        use koa_voxel::game::entities::emit_segment;
        for arrow in &self.arrows {
            if arrow.dimension != self.dimension {
                continue;
            }
            let dir = if arrow.vel.length() > 1e-3 { arrow.vel.normalized() } else { DVec3::new(1.0, 0.0, 0.0) };
            let tail = arrow.pos - dir * 0.62;
            emit_segment(tail, arrow.pos, 0.045, [0.42, 0.28, 0.14, 0.0], &mut self.entity_verts, &mut self.entity_indices);
            emit_segment(arrow.pos - dir * 0.08, arrow.pos, 0.07, [0.55, 0.55, 0.58, 0.0], &mut self.entity_verts, &mut self.entity_indices);
            emit_segment(tail, tail + dir * 0.14, 0.10, [0.90, 0.88, 0.84, 0.0], &mut self.entity_verts, &mut self.entity_indices);
        }
        for &(p, t) in &self.fuses {
            if (t * 6.0) as i32 % 2 == 0 {
                let c = DVec3::new(f64::from(p.x) + 0.5, f64::from(p.y), f64::from(p.z) + 0.5);
                emit_segment(c - DVec3::new(0.0, 0.01, 0.0), c + DVec3::new(0.0, 1.02, 0.0), 1.04,
                    [1.0, 0.95, 0.85, 0.9], &mut self.entity_verts, &mut self.entity_indices);
            }
        }
        if let Some(line) = &self.fishing {
            let float = line.float_position();
            let b = camera_basis(self.yaw, self.pitch);
            let tip = if self.camera.is_first_person() {
                self.eye_position() + b.forward * 0.9 + b.right * 0.42 + DVec3::new(0.0, 0.05, 0.0)
            } else {
                self.eye_position() + camera_basis(self.yaw, 0.0).forward * 1.3 + camera_basis(self.yaw, 0.0).right * 0.36
                    + DVec3::new(0.0, 0.1, 0.0)
            };
            emit_segment(tip, float, 0.012, [0.86, 0.86, 0.80, 0.0], &mut self.entity_verts, &mut self.entity_indices);
            emit_segment(float - DVec3::new(0.0, 0.06, 0.0), float + DVec3::new(0.0, 0.06, 0.0), 0.16,
                [0.86, 0.16, 0.12, if line.biting() { 0.6 } else { 0.0 }], &mut self.entity_verts, &mut self.entity_indices);
            emit_segment(float + DVec3::new(0.0, 0.06, 0.0), float + DVec3::new(0.0, 0.14, 0.0), 0.12,
                [0.94, 0.94, 0.92, 0.0], &mut self.entity_verts, &mut self.entity_indices);
        }
    }

    fn emit_avatar(&mut self) {
        use koa_voxel::game::entities::{emit_player_avatar, AvatarPose};
        let held = self.hotbar.selected_item();
        let usable = held != items::EMPTY && self.hotbar.can_use(self.active_meta.mode, held);
        let held_color = usable.then(|| items::definition(held, &self.blocks)).flatten()
            .map(|def| def.color.map(|c| (f32::from(c) / 255.0).powf(2.2)));
        let pose = AvatarPose {
            feet: self.player_pos + DVec3::new(0.0, self.movement.step_lag - self.collision_cfg.eye_height, 0.0),
            yaw: self.yaw as f32,
            head_pitch: self.pitch as f32,
            walk_phase: (self.movement.bob_phase * 1.3) as f32,
            walk_amount: self.movement.bob_amount as f32,
            swing: if self.hand_swing > 0.0 { 1.0 - self.hand_swing / 0.28 } else { 0.0 },
            sneaking: self.movement.sneaking,
            seated: self.in_cart(),
            held: held_color.filter(|_| !self.in_cart()),
            held_is_block: items::placeable_block(held).is_some(),
            armor: [EquipSlot::Head, EquipSlot::Chest, EquipSlot::Legs, EquipSlot::Feet].map(|s| {
                items::definition(self.hotbar.worn(s), &self.blocks).filter(|d| d.id != items::EMPTY)
                    .map(|d| d.color.map(|c| (f32::from(c) / 255.0).powf(2.2) * 0.9))
            }),
            wings: self.hotbar.can_glide().then_some(if self.gliding { 1.0 } else { 0.0 }),
        };
        emit_player_avatar(&pose, &mut self.entity_verts, &mut self.entity_indices);
    }

    fn rebuild_edited_neighborhood(&mut self, center_coord: SectionCoord, block_pos: IVec3) {
        for c in SectionCoord::mesh_dependents(block_pos).filter(|&c| c != center_coord) {
            self.streamer.request_rebuild(c);
        }
        if let Some(r) = &mut self.renderer {
            let mesh = WorldStreamer::build_sync(&self.world, &self.blocks, center_coord);
            r.upload_chunk_mesh(mesh, self.sky_seconds as f32, true);
        }
    }

    fn block_center(p: IVec3) -> DVec3 {
        DVec3::new(p.x as f64 + 0.5, p.y as f64 + 0.42, p.z as f64 + 0.5)
    }

    fn drop_selected(&mut self) {
        let held = self.hotbar.selected_item();
        if !self.hotbar.can_use(self.active_meta.mode, held) { return; }
        let pos = self.player_pos - DVec3::new(0.0, 0.6, 0.0);
        let forward = camera_basis(self.yaw, 0.0).forward;
        if self.dropped_items.spawn(self.dimension, pos, ItemStack::new(held, 1),
            forward * 5.8 + DVec3::new(0.0, 1.5, 0.0), 0.75)
        {
            self.hotbar.consume(self.active_meta.mode, held, 1);
            self.hand_swing = 0.18;
        }
    }

    fn drop_entity_loot(&mut self, entity: u64, kind: koa_voxel::game::entities::EntityKind) {
        if self.active_meta.mode.creative() { return; }
        use koa_voxel::game::entities::EntityKind;
        let rewards: &[ItemStack] = match kind {
            EntityKind::MeadowSheep => &[ItemStack::new(item::FLEECE, 1), ItemStack::new(item::RAW_MEAT, 1)],
            EntityKind::WoodlandDeer => &[ItemStack::new(item::RAW_MEAT, 2)],
            EntityKind::ForestFox => &[ItemStack::new(item::RAW_MEAT, 1)],
            EntityKind::EmberWisp => &[ItemStack::new(item::TOKEN, 1), ItemStack::new(item::COAL, 1)],
            EntityKind::StarlightWisp => &[ItemStack::new(item::TOKEN, 1)],
            EntityKind::DuskWraith if entity % 3 == 0 => &[ItemStack::new(item::DUSK_SHARD, 1), ItemStack::new(item::COAL, 1)],
            EntityKind::DuskWraith => &[ItemStack::new(item::DUSK_SHARD, 1)],
            EntityKind::ThornArcher => &[ItemStack::new(item::THORN, 2), ItemStack::new(item::ARROW, 2)],
            EntityKind::CaveCrawler => &[ItemStack::new(item::CAVE_SILK, 2)],
            EntityKind::Puffcap => &[ItemStack::new(item::SPORE_DUST, 2)],
            EntityKind::WildBoar => &[ItemStack::new(item::RAW_MEAT, 3)],
            EntityKind::MeadowHen => &[ItemStack::new(item::FEATHER, 2), ItemStack::new(item::RAW_MEAT, 1)],
            EntityKind::DuskLord => &[ItemStack::new(item::DUSK_HEART, 1), ItemStack::new(item::DUSK_SHARD, 6),
                ItemStack::new(item::DIAMOND, 4), ItemStack::new(item::TOKEN, 20)],
            EntityKind::SkySongbird => &[ItemStack::new(item::FEATHER, 1)],
            EntityKind::Villager => return,
        };
        if let Some(actor) = self.entities.entities.iter().find(|e| e.id == entity) {
            let pos = actor.pos + DVec3::new(0.0, 0.4, 0.0);
            for (index, &stack) in rewards.iter().enumerate() {
                let a = index as f64 * 2.39996;
                self.dropped_items.spawn(self.dimension, pos, stack, DVec3::new(a.cos() * 0.7, 2.4, a.sin() * 0.7), 0.30);
            }
        }
    }

    fn mine_block(&mut self, hit: RaycastHit, held: ItemId, dt: f32) {
        let creative = self.active_meta.mode.creative();
        if !creative {
            let p = hit.block_pos;
            let (last, block, tool, old_time) = self.mining.unwrap_or((p, hit.block, held, 0.0));
            let previous = if last == p && block == hit.block && tool == held { old_time } else { 0.0 };
            let elapsed = previous + dt;
            self.exhaustion += dt * 0.02;
            let held = if self.hotbar.can_use(WorldMode::Survival, held) { held } else { items::EMPTY };
            let haste = f32::from(self.homestead.rune_rank(held, Rune::Haste));
            let duration = items::mining_seconds(hit.block, held, &self.blocks) / (1.0 + 0.3 * haste);
            self.mining = Some((p, hit.block, held, elapsed));
            self.mining_fraction = (elapsed / duration).clamp(0.0, 1.0);
            if (previous * 4.0).floor() != (elapsed * 4.0).floor() || previous == 0.0 {
                self.hand_swing = 0.23;
                self.dig_effects(&hit);
            }
            if elapsed < duration { return; }
        }
        let p = hit.block_pos;
        let pos = Self::block_center(p);
        let tool = if creative || self.hotbar.can_use(WorldMode::Survival, held) { held } else { items::EMPTY };
        let rewards = items::block_drops(hit.block, tool);
        if !creative && !self.dropped_items.room_for(self.dimension, pos, &rewards, 0.30) {
            self.ui_state.show_toast("근처에 떨어진 아이템을 먼저 주워 줘.");
            return;
        }
        if matches!(hit.block, block_id::STORAGE_BOX | block_id::TREASURE_CHEST) {
            if hit.block == block_id::TREASURE_CHEST { self.find_treasure(p); }
            if !self.spill_storage(p) {
                self.ui_state.show_toast("물건이 쏟아질 자리가 없어. 먼저 상자를 비워 줘.");
                return;
            }
        }
        let kelp_water = hit.block == block_id::KELP
            && [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (0, 1, 0)].iter()
                .any(|&(dx, dy, dz)| is_water_or_waterlogged(self.world.get_block(p.x + dx, p.y + dy, p.z + dz, false)));
        let replacement = if kelp_water { block_id::WATER } else { block_id::AIR };
        if !self.commit_player_edit(p, replacement) { return; }
        self.break_effects(p, hit.block);
        self.mirror_edit(p, block_id::AIR);
        if !creative {
            for (i, stack) in rewards.into_iter().enumerate() {
                self.dropped_items.spawn(self.dimension, pos, stack,
                    DVec3::new(if i == 0 { 1.0 } else { -0.8 }, 2.15, 0.65), 0.30);
            }
        }
        if matches!(hit.block, block_id::DOOR_CLOSED | block_id::DOOR_OPEN) {
            for dy in [1, -1] {
                let q = IVec3::new(p.x, p.y + dy, p.z);
                if matches!(self.world.get_block(q.x, q.y, q.z, false), block_id::DOOR_CLOSED | block_id::DOOR_OPEN) {
                    self.commit_player_edit(q, block_id::AIR);
                }
            }
        }
        if is_circuit(hit.block) {
            self.run_circuit(p);
        }
        if !creative {
            let xp = koa_voxel::game::alchemy::mining_experience(hit.block);
            if xp > 0 && rewards[0].count > 0 {
                self.gain_experience(xp);
                let bounty = f32::from(self.homestead.rune_rank(tool, Rune::Bounty));
                let roll = (hash64(((p.x as u64) << 40) ^ ((p.y as u64) << 20) ^ (p.z as u64) ^ u64::from(self.journal.blocks_broken)) >> 11) as f32
                    / (1u64 << 53) as f32;
                if roll < 0.2 * bounty {
                    self.dropped_items.spawn(self.dimension, pos, rewards[0], DVec3::new(-0.4, 2.3, 0.4), 0.30);
                }
            }
        }
        self.mining = None;
        self.mining_fraction = 0.0;
        self.break_repeat_timer = 0.16;
        self.hand_swing = 0.25;
        self.journal.blocks_broken += 1;
        if matches!(hit.block, block_id::LOG | block_id::PINE_LOG | block_id::BIRCH_LOG
            | block_id::CHERRY_LOG | block_id::ACACIA_LOG | block_id::PALM_LOG)
        {
            self.unlock(Challenge::FirstLog);
        }
        if !creative {
            if hit.block == block_id::DUSK_CORE {
                self.gain_experience(30);
                self.play.effects.explosion(pos);
                self.audio.play(AudioCue::Victory);
                self.unlock(Challenge::DungeonBreaker);
            }
            if hit.block == block_id::DIAMOND_ORE && items::pickaxe_tier(tool) >= 3 {
                self.unlock(Challenge::Diamond);
            }
            if let Some(bonus) = items::bonus_drop(hit.block, [p.x, p.y, p.z], self.active_meta.seed) {
                self.dropped_items.spawn(self.dimension, pos, bonus, DVec3::new(0.2, 2.0, -0.6), 0.30);
            }
        }
        self.audio.play_block_break(FootSurface::of(hit.block));
    }

    fn commit_player_edit(&mut self, p: IVec3, block: ItemId) -> bool {
        let old = self.world.get_block(p.x, p.y, p.z, false);
        if let Some(part) = BedPart::from_id(block) {
            let (q, _) = part.partner(p);
            let foot = if part.head { q } else { p };
            let Some(edits) = self.world.plan_bed(&self.blocks, foot, part.turns) else {
                self.ui_state.show_toast("잠자리를 놓으려면 평평한 바닥 두 칸이 필요해.");
                return false;
            };
            if edits.iter().any(|e| player_overlaps_block(self.player_pos, e.position, &self.collision_cfg)) {
                self.ui_state.show_toast("한 걸음 뒤로 물러나서 잠자리를 놓아 줘.");
                return false;
            }
            return self.commit_bed(edits);
        }
        if let Some(partner) = self.world.bed_partner_removal(p, old) {
            return self.commit_bed([BlockEdit { position: p, expected: old, replacement: block }, partner]);
        }
        let Some(coord) = self.world.set_block(p.x, p.y, p.z, block) else { return false };
        self.after_player_edit(p, old, block, coord, true);
        true
    }

    fn commit_bed(&mut self, edits: [BlockEdit; 2]) -> bool {
        if self.world.apply_block_batch(&edits).status != BlockBatchStatus::Applied { return false; }
        let mut last = None;
        for e in edits {
            let p = e.position;
            let coord = SectionCoord::from_world_block(p.x, p.y, p.z);
            self.after_player_edit(p, e.expected, e.replacement, coord, last != Some(coord));
            last = Some(coord);
        }
        true
    }

    fn after_player_edit(&mut self, p: IVec3, old: ItemId, block: ItemId, coord: SectionCoord, rebuild: bool) {
        self.remember_edit(p, old, block);
        if block != block_id::AIR {
            // Builds above the natural terrain must stay streamed in from afar.
            self.streamer.raise_columns(p.x, p.z, 1, p.y + 1);
        }
        if rebuild {
            self.rebuild_edited_neighborhood(coord, p);
        } else {
            for c in SectionCoord::mesh_dependents(p).filter(|&c| c != coord) {
                self.streamer.request_rebuild(c);
            }
        }
        self.fluids.notify_neighbors(p, &self.world);
        self.settle_rails(p);
        let above = self.world.get_block(p.x, p.y + 1, p.z, false);
        for (pos, _) in self.world.cascade_unsupported_around(p) {
            if koa_voxel::world::rail::is_rail(above) && pos == IVec3::new(p.x, p.y + 1, p.z) {
                // A rail that lost its bed comes loose as an item.
                if !self.active_meta.mode.creative() {
                    self.dropped_items.spawn(self.dimension, Self::block_center(pos),
                        items::block_drops(above, items::EMPTY)[0], DVec3::new(0.5, 1.8, 0.4), 0.30);
                }
                self.run_circuit(pos);
            }
            self.refresh_farm_block(pos);
            self.fluids.notify_neighbors(pos, &self.world);
        }
    }

    fn place_item(&mut self, hit: RaycastHit, held: ItemId) {
        let mode = self.active_meta.mode;
        if !self.hotbar.can_use(mode, held) { return; }
        if is_bucket(held) {
            let (p, block, returned) = match held {
                block_id::BUCKET_EMPTY if is_water_source(hit.block) => (hit.block_pos, block_id::AIR, block_id::BUCKET_WATER),
                block_id::BUCKET_EMPTY if is_lava_source(hit.block) => (hit.block_pos, block_id::AIR, block_id::BUCKET_LAVA),
                block_id::BUCKET_WATER => (hit.previous_pos, block_id::WATER, block_id::BUCKET_EMPTY),
                block_id::BUCKET_LAVA => (hit.previous_pos, block_id::LAVA, block_id::BUCKET_EMPTY),
                _ => return,
            };
            let p_block = self.world.get_block(p.x, p.y, p.z, false);
            if block != block_id::AIR && (self.blocks.get(p_block).collidable || koa_voxel::world::rail::is_rail(p_block)) { return; }
            let reward = ItemStack::new(returned, 1);
            if !mode.creative() && !self.hotbar.can_receive(reward) { return; }
            if self.commit_player_edit(p, block) {
                if !mode.creative() {
                    self.hotbar.spend(held, 1);
                    self.hotbar.add(reward);
                    self.hotbar.assign(returned);
                }
                self.place_repeat_timer = 0.45;
                self.hand_swing = 0.22;
                self.audio.play(AudioCue::Splash);
            }
            return;
        }
        if held == item::MINE_CART { return self.place_cart(&hit); }
        if held == item::CURVED_RAIL || koa_voxel::world::rail::is_rail(held) { return self.place_rail(&hit, held); }
        let Some(block) = items::placeable_block(held) else { return };
        if let Some(whole) = self.completed_slab(block, &hit) {
            if !player_overlaps_block(self.player_pos, hit.block_pos, &self.collision_cfg) && self.commit_player_edit(hit.block_pos, whole) {
                self.hotbar.consume(mode, held, 1);
                self.hand_swing = 0.20;
                self.journal.blocks_placed += 1;
                self.audio.play_block_place(FootSurface::of(whole));
            }
            return;
        }
        let block = self.orient_block(block, &hit);
        let p = if is_replaceable_flora(hit.block) && !is_flora(block) { hit.block_pos } else { hit.previous_pos };
        let current = self.world.get_block(p.x, p.y, p.z, false);
        if self.blocks.get(current).collidable || koa_voxel::world::rail::is_rail(current)
            || (self.blocks.get(block).collidable && player_overlaps_block(self.player_pos, p, &self.collision_cfg))
        {
            return;
        }
        if needs_support(block) && !self.world.has_valid_support_at(p, block) { return; }
        if self.commit_player_edit(p, block) {
            if block == block_id::DOOR_CLOSED {
                // Doors are two blocks tall when there is room.
                let up = IVec3::new(p.x, p.y + 1, p.z);
                let above = self.world.get_block(up.x, up.y, up.z, false);
                if above == block_id::AIR || is_replaceable_flora(above) {
                    self.commit_player_edit(up, block_id::DOOR_CLOSED);
                }
            }
            if is_circuit(block) {
                self.run_circuit(p);
            }
            self.mirror_edit(p, block);
            self.hotbar.consume(mode, held, 1);
            self.hand_swing = 0.20;
            self.journal.blocks_placed += 1;
            if self.journal.blocks_placed >= 500 {
                self.unlock(Challenge::Builder);
            }
            self.audio.play_block_place(FootSurface::of(block));
        }
    }

    fn interaction_key(&self) -> &str {
        self.controls.bindings.get(&Action::Interact)
            .map(|key| key.strip_prefix("Key").unwrap_or(key))
            .unwrap_or("F")
    }

    fn update_gate(&mut self, hit: Option<koa_voxel::world::world::RaycastHit>, entity_target: bool,
        playing: bool, dt: f32) -> bool
    {
        if self.verify.is_some() { return false; }
        let aimed = if playing && !entity_target {
            hit.filter(|h| h.distance <= 6.0 && is_gate_block(h.block))
                .and_then(|h| Gate::from_cell(&self.world, h.block_pos))
        } else { None };
        let held = playing && self.input.cursor_grabbed && self.input.action_held(&self.controls, Action::Interact);
        if self.gate.update(aimed, held, dt) {
            if self.dimension == DimensionId::Overworld {
                self.homestead.overworld_return = Some([self.player_pos.x, self.player_pos.y, self.player_pos.z]);
            }
            self.audio.play(AudioCue::Gate);
        }
        if let Some(aimed) = aimed {
            if let Some(dest) = aimed.destination(self.dimension) {
                self.interact_prompt = Some(if self.gate.is_open(aimed) {
                    format!("{} · 열린 차원문 안으로 들어가", dest.name_ko())
                } else {
                    format!("{} · {} 길게 눌러 공명  {:0.0}%", dest.name_ko(), self.interaction_key(), self.gate.progress() * 100.0)
                });
            }
        }
        if !playing || self.portal_cooldown > 0.0 { return false; }
        let p = self.player_pos;
        for y in [p.y - 0.35, p.y - self.collision_cfg.eye_height + 0.25] {
            let cell = IVec3::new(p.x.floor() as i32, y.floor() as i32, p.z.floor() as i32);
            if let Some(gate) = Gate::from_cell(&self.world, cell).filter(|&gate| self.gate.is_open(gate)) {
                if let Some(target) = gate.destination(self.dimension) {
                    self.switch_dimension(target);
                    self.audio.play(AudioCue::Transit);
                    return true;
                }
            }
        }
        false
    }

    fn interact_entity(&mut self, entity: koa_voxel::game::entities::EntityHit, interact: bool) -> bool {
        use koa_voxel::game::entities::EntityKind;
        match entity.kind {
            EntityKind::Villager if self.city_citizen_of(entity.id).is_some() => {
                self.city_view = self.city_citizen_of(entity.id).map(|(ci, _)| ci);
                self.ui_state.city_policy = None;
                self.screen = ScreenState::City;
                self.audio.play_ui_click();
                self.sync_cursor_grab();
                true
            }
            EntityKind::Villager => {
                self.trader = Some(entity.id);
                self.screen = ScreenState::Trade;
                self.audio.play_ui_click();
                self.sync_cursor_grab();
                true
            }
            EntityKind::ForestFox if !interact
                && matches!(self.hotbar.selected_item(), item::RAW_MEAT | item::RAW_FISH | item::COOKED_MEAT) =>
            {
                let food = self.hotbar.selected_item();
                let tamed = self.entities.entities.iter().any(|e| e.id == entity.id && e.tamed);
                if tamed {
                    self.ui_state.show_toast("💛 이미 네 동료야. 곁에서 망령을 막아 줄 거야.");
                } else if self.hotbar.can_use(self.active_meta.mode, food) && self.entities.tame(entity.id) {
                    self.hotbar.consume(self.active_meta.mode, food, 1);
                    self.hand_swing = 0.22;
                    self.audio.play(AudioCue::Feed);
                    self.ui_state.show_toast("💛 여우가 마음을 열었어! 이제 너를 따라다니며 망령과 싸워 줄 거야.");
                    self.unlock(Challenge::BestFriend);
                } else {
                    self.ui_state.show_toast("고기나 생선이 필요해. 동료는 최대 8마리까지야.");
                }
                true
            }
            EntityKind::MeadowSheep if !interact && self.hotbar.selected_item() == item::GRAIN => {
                if self.hotbar.can_use(self.active_meta.mode, item::GRAIN) && self.entities.feed_sheep(entity.id) {
                    self.hotbar.consume(self.active_meta.mode, item::GRAIN, 1);
                    self.hand_swing = 0.22;
                    self.audio.play(AudioCue::Feed);
                    self.ui_state.show_toast("햇곡을 먹인 양은 이 근처에서 머물러요.");
                } else {
                    self.ui_state.show_toast("햇곡이 필요하거나, 아직 먹이를 먹을 때가 아니에요.");
                }
                true
            }
            EntityKind::MeadowSheep if interact => {
                let pos = self.player_pos - DVec3::new(0.0, 0.6, 0.0);
                let stack = ItemStack::new(item::FLEECE, 1);
                if self.can_give_resources(pos, &[stack]) && self.entities.collect_fleece(entity.id) {
                    self.give_resources(pos, &[stack]);
                    self.audio.play(AudioCue::Harvest);
                    self.ui_state.show_toast("양털 1개를 거뒀어요.");
                } else {
                    self.ui_state.show_toast("먹이를 준 다 자란 양의 양털이 자라면 거둘 수 있어요.");
                }
                true
            }
            _ => false,
        }
    }

    fn can_give_resources(&self, pos: DVec3, rewards: &[ItemStack]) -> bool {
        if self.active_meta.mode.creative() {
            rewards.iter().all(|&stack| self.hotbar.can_receive(stack))
        } else {
            self.dropped_items.room_for(self.dimension, pos, rewards, 0.30)
        }
    }

    fn give_resources(&mut self, pos: DVec3, rewards: &[ItemStack]) {
        for (index, &stack) in rewards.iter().enumerate() {
            if self.active_meta.mode.creative() {
                self.hotbar.collect(stack);
            } else {
                let kick = DVec3::new(if index == 0 { 0.7 } else { -0.65 }, 1.8, 0.3);
                self.dropped_items.spawn(self.dimension, pos, stack, kick, 0.30);
            }
        }
    }

    fn use_hand_item(&mut self, hit: Option<RaycastHit>) -> bool {
        let sneaking = self.movement.sneaking;
        if let Some(hit) = hit.filter(|h| h.block == block_id::DUSK_ALTAR && !sneaking) {
            self.use_dusk_altar(hit.block_pos);
            return true;
        }
        if !sneaking && hit.is_some_and(|h| h.block == block_id::SERVER_RACK) {
            if self.city_inside.is_some() {
                self.open_city_hall(5);
                return true;
            }
        }
        if let Some(hit) = hit.filter(|h| is_bed(h.block) && !sneaking) {
            if let Some(anchor) = self.world.bed_anchor(hit.block_pos) {
                self.use_bedroll(anchor);
            } else {
                self.ui_state.show_toast("잠자리 한쪽이 없어. 거두고 다시 놓아 줘.");
            }
            return true;
        }
        if let Some(hit) = hit.filter(|h| !sneaking && matches!(h.block, block_id::DOOR_CLOSED | block_id::DOOR_OPEN)) {
            self.toggle_door(hit.block_pos);
            return true;
        }
        if let Some(hit) = hit.filter(|h| !sneaking && matches!(h.block, block_id::LEVER_OFF | block_id::LEVER_ON)) {
            let p = hit.block_pos;
            let next = if hit.block == block_id::LEVER_OFF { block_id::LEVER_ON } else { block_id::LEVER_OFF };
            if self.world.set_block(p.x, p.y, p.z, next).is_some() {
                self.refresh_farm_block(p);
                self.run_circuit(p);
                self.audio.play(AudioCue::Click);
                self.hand_swing = 0.2;
            }
            return true;
        }
        if let Some(hit) = hit.filter(|h| !sneaking && h.block == block_id::STORAGE_BOX) {
            self.open_storage(hit.block_pos);
            return true;
        }
        if let Some(hit) = hit.filter(|h| !sneaking && h.block == block_id::INSCRIPTION_TABLE) {
            self.inscription_table = Some(hit.block_pos);
            self.screen = ScreenState::Inscription;
            self.audio.play_ui_click();
            self.sync_cursor_grab();
            return true;
        }
        if let Some(_hit) = hit.filter(|h| {
            matches!(h.block, block_id::WORKBENCH | block_id::KILN | block_id::HERB_CAULDRON) && !sneaking && !self.active_meta.mode.creative()
        }) {
            self.ui_state.show_recipes = true;
            self.station_scan_timer = 0.0;
            self.screen = ScreenState::Inventory;
            self.audio.play_ui_click();
            self.sync_cursor_grab();
            return true;
        }
        if let Some(hit) = hit.filter(|h| h.block == block_id::BLAST_BARREL && !sneaking) {
            if !self.fuses.iter().any(|(p, _)| *p == hit.block_pos) {
                self.fuses.push((hit.block_pos, 3.0));
                self.audio.play(AudioCue::Fuse);
                self.ui_state.show_toast("💣 도화선에 불이 붙었어! 얼른 피해!");
            }
            return true;
        }
        if let Some(hit) = hit.filter(|h| h.block == block_id::TREASURE_CHEST && !sneaking) {
            self.find_treasure(hit.block_pos);
            self.open_storage(hit.block_pos);
            return true;
        }
        if let Some(hit) = hit.filter(|h| h.block == block_id::SUNGRAIN_RIPE) {
            let pos = Self::block_center(hit.block_pos);
            let sweep = !sneaking && self.hotbar.selected_item() == item::HOE
                && self.hotbar.can_use(self.active_meta.mode, item::HOE);
            let targets = Homestead::harvest_targets(&self.world, hit.block_pos, sweep);
            let rewards = |n: u16| [ItemStack::new(item::GRAIN, n * 3), ItemStack::new(item::SEED, n)];
            if !self.can_give_resources(pos, &rewards(targets.len() as u16)) {
                self.ui_state.show_toast("수확물을 담을 공간이 부족해. 웅크리고 우클릭하면 한 포기씩 거둘 수 있어.");
                return true;
            }
            let mut n = 0;
            for p in targets {
                if self.homestead.harvest(&self.world, p) {
                    self.refresh_farm_block(p);
                    n += 1;
                }
            }
            if n > 0 {
                self.give_resources(pos, &rewards(n));
                if n >= 6 { self.unlock(Challenge::Reaper); }
                self.hand_swing = 0.23;
                self.audio.play(AudioCue::Harvest);
            }
            return true;
        }
        let held = self.hotbar.selected_item();
        let mode = self.active_meta.mode;
        if !self.hotbar.can_use(mode, held) { return false; }
        match held {
            item::HOE => {
                if let Some(hit) = hit.filter(|h| self.dimension == DimensionId::Overworld
                    && Homestead::till(&self.world, h.block_pos))
                {
                    self.refresh_farm_block(hit.block_pos);
                    for (p, _) in self.world.cascade_unsupported_around(hit.block_pos) {
                        self.refresh_farm_block(p);
                    }
                    self.audio.play(AudioCue::Till);
                    self.hand_swing = 0.23;
                } else {
                    self.ui_state.show_toast("지상 세계의 잔디나 흙 위를 겨눠 밭을 만들어.");
                }
                true
            }
            item::SEED => {
                if let Some(hit) = hit.filter(|h| self.homestead.plant(&self.world, h.block_pos)) {
                    self.hotbar.consume(mode, item::SEED, 1);
                    self.refresh_farm_block(IVec3::new(hit.block_pos.x, hit.block_pos.y + 1, hit.block_pos.z));
                    self.audio.play(AudioCue::Till);
                    self.hand_swing = 0.21;
                } else {
                    self.ui_state.show_toast("빈 밭과 햇곡 씨앗이 필요해.");
                }
                true
            }
            item::RECALL_CHARM => {
                if self.dimension != DimensionId::Overworld {
                    self.ui_state.show_toast("귀환 부적은 지상 세계에서만 길을 찾을 수 있어.");
                } else if self.hotbar.consume(mode, item::RECALL_CHARM, 1) {
                    let target = self.respawn_position();
                    self.player_pos = target;
                    self.movement.vertical_velocity = 0.0;
                    self.stagger = DVec3::default();
                    self.damage_cooldown = 1.5;
                    self.audio.play(AudioCue::Transit);
                    self.ui_state.show_toast("귀환 부적이 빛나며 너를 돌려보냈어.");
                }
                true
            }
            id if items::equip_slot(id).is_some() => {
                self.wear(id);
                true
            }
            item::BUILDER_WAND => {
                if let Some(hit) = hit {
                    self.use_builder_wand(hit);
                }
                true
            }
            item::FIREWORK => {
                self.use_firework();
                true
            }
            item::FISHING_ROD => {
                self.use_fishing_rod();
                true
            }
            item::EXPLORER_COMPASS => {
                self.compass_timer = 0.0;
                match self.compass_target {
                    Some((label, pos)) => {
                        let d = DVec3::new(f64::from(pos.x) - self.player_pos.x, 0.0, f64::from(pos.z) - self.player_pos.z).length();
                        self.ui_state.show_toast(format!("🗺 {} · 약 {:.0}블록", structure_label_ko(label), d));
                    }
                    None => self.ui_state.show_toast("🗺 바늘이 방향을 찾는 중이야…"),
                }
                true
            }
            id if Effect::of_potion(id).is_some() => {
                let (effect, seconds) = Effect::of_potion(id).unwrap_or((Effect::Swift, 0.0));
                if self.hotbar.consume(mode, id, 1) {
                    self.homestead.effects.add(effect, seconds);
                    if !mode.creative() {
                        let vial = ItemStack::new(item::GLASS_VIAL, 1);
                        if self.hotbar.can_receive(vial) {
                            self.hotbar.add(vial);
                        }
                    }
                    self.hand_swing = 0.26;
                    self.audio.play(AudioCue::Eat);
                    self.ui_state.show_toast(format!("{} {} 효과가 {:.0}초 동안 이어져", effect.icon(), effect.label(), seconds));
                }
                true
            }
            id if items::food_value(id).is_some() => {
                let (hunger, health) = items::food_value(id).unwrap_or_default();
                let wants = self.homestead.hunger < MAX_HUNGER
                    || self.homestead.health < MAX_HEALTH
                    || self.stamina < MAX_STAMINA;
                if !mode.creative() && wants && self.hotbar.spend(id, 1) {
                    self.homestead.hunger = (self.homestead.hunger + hunger).min(MAX_HUNGER);
                    self.homestead.health = (self.homestead.health + health).min(MAX_HEALTH);
                    self.stamina = (self.stamina + 22.0).min(MAX_STAMINA);
                    self.hand_swing = 0.26;
                    self.audio.play(AudioCue::Eat);
                    if id == item::GOLDEN_APPLE {
                        self.unlock(Challenge::GoldenFeast);
                    }
                } else if !mode.creative() && !wants {
                    self.ui_state.show_toast("지금은 배가 불러.");
                }
                true
            }
            _ => false,
        }
    }

    // ---------------------------------------------------------------------------------
    // Homestead blocks, circuits, potions, experience and companions

    /// Recomputes the resonance circuit around `origin` and applies the result.
    fn run_circuit(&mut self, origin: IVec3) {
        let world = &self.world;
        let update = koa_voxel::game::circuits::solve(|p| world.get_block(p.x, p.y, p.z, false), origin);
        let mut lit = false;
        for (p, id) in update.changes {
            lit |= id == block_id::LAMP_ON;
            if self.world.set_block(p.x, p.y, p.z, id).is_some() {
                self.refresh_farm_block(p);
            }
        }
        for p in update.ignite {
            if !self.fuses.iter().any(|(q, _)| *q == p) {
                self.fuses.push((p, 1.5));
            }
        }
        if lit {
            self.unlock(Challenge::Engineer);
        }
    }

    fn toggle_door(&mut self, p: IVec3) {
        let cur = self.world.get_block(p.x, p.y, p.z, false);
        let target = if cur == block_id::DOOR_CLOSED { block_id::DOOR_OPEN } else { block_id::DOOR_CLOSED };
        let mut parts = vec![p];
        for dy in [1, -1] {
            let q = IVec3::new(p.x, p.y + dy, p.z);
            if matches!(self.world.get_block(q.x, q.y, q.z, false), block_id::DOOR_CLOSED | block_id::DOOR_OPEN) {
                parts.push(q);
            }
        }
        if target == block_id::DOOR_CLOSED && parts.iter().any(|&q| self.player_overlaps(q)) {
            self.ui_state.show_toast("문간에 서 있으면 문을 닫을 수 없어.");
            return;
        }
        for q in parts {
            if self.world.set_block(q.x, q.y, q.z, target).is_some() {
                self.refresh_farm_block(q);
            }
        }
        self.hand_swing = 0.2;
        self.audio.play(AudioCue::Door);
    }

    /// Whether the player's body overlaps block cell `p`.
    fn player_overlaps(&self, p: IVec3) -> bool {
        let feet = self.player_pos - DVec3::new(0.0, self.collision_cfg.eye_height, 0.0);
        let r = 0.3;
        let h = self.collision_cfg.eye_height + 0.2;
        feet.x + r > f64::from(p.x) && feet.x - r < f64::from(p.x + 1)
            && feet.z + r > f64::from(p.z) && feet.z - r < f64::from(p.z + 1)
            && feet.y + h > f64::from(p.y) && feet.y < f64::from(p.y + 1)
    }

    fn open_storage(&mut self, p: IVec3) {
        if self.homestead.storage_at(self.dimension, [p.x, p.y, p.z]).is_none() {
            self.homestead.storage.push(koa_voxel::game::alchemy::StorageBox {
                dimension: self.dimension,
                pos: [p.x, p.y, p.z],
                items: Vec::new(),
            });
        }
        self.storage_open = Some(p);
        let away = Self::block_center(p) - self.player_pos;
        self.play.lid = (p, away.z.atan2(away.x), 0.0);
        self.hand_swing = 0.24;
        self.screen = ScreenState::Storage;
        self.audio.play(AudioCue::Chest);
        self.sync_cursor_grab();
    }

    fn open_storage_index(&self) -> Option<usize> {
        let p = self.storage_open?;
        self.homestead.storage_at(self.dimension, [p.x, p.y, p.z])
    }

    /// Moves items between the bag and the open storage box.
    fn storage_transfer(&mut self, id: ItemId, count: u16, store: bool) {
        let Some(bi) = self.open_storage_index() else { return };
        if store {
            let have = self.hotbar.count(id).min(count);
            if have == 0 { return; }
            let moved = self.homestead.storage[bi].put(ItemStack::new(id, have));
            if moved > 0 {
                self.hotbar.spend(id, moved);
            } else {
                self.ui_state.show_toast("보관함에 자리가 없어 (최대 27종류).");
            }
        } else {
            let room = items::STACK_LIMIT.saturating_sub(self.hotbar.count(id));
            let moved = self.homestead.storage[bi].take(id, count.min(room));
            if moved > 0 {
                self.hotbar.collect(ItemStack::new(id, moved));
            } else {
                self.ui_state.show_toast(format!("이 물건은 가방에 {}개까지만 들어가.", items::STACK_LIMIT));
            }
        }
        self.audio.play_ui_click();
    }

    /// Bookshelves around an inscription table (two blocks out, floor and one up).
    fn shelves_near(&self, p: IVec3) -> u32 {
        let mut n = 0;
        for dy in 0..=1 {
            for dz in -2..=2 {
                for dx in -2..=2 {
                    if self.world.get_block(p.x + dx, p.y + dy, p.z + dz, false) == block_id::BOOKSHELF {
                        n += 1;
                    }
                }
            }
        }
        n
    }

    fn inscribe(&mut self, rune: usize) {
        use koa_voxel::game::alchemy::{max_rank_for_shelves, points_for_level, Inscription, MAX_RANK};
        let Some(&rune) = Rune::ALL.get(rune) else { return };
        let Some(table) = self.inscription_table else { return };
        let held = self.hotbar.selected_item();
        if !rune.fits(held) {
            self.ui_state.show_toast("이 룬은 지금 든 도구에 새길 수 없어.");
            return;
        }
        let rank = self.homestead.rune_rank(held, rune) + 1;
        let limit = max_rank_for_shelves(self.shelves_near(table));
        if rank > MAX_RANK || rank > limit {
            self.ui_state.show_toast(if rank > MAX_RANK { "이미 최고 단계야." } else { "더 높은 단계는 각인대 주변에 서가가 더 필요해." });
            return;
        }
        let (levels, shards) = Rune::cost(rank);
        let creative = self.active_meta.mode.creative();
        let level = self.homestead.level();
        if !creative {
            if level < levels || self.hotbar.count(item::DUSK_SHARD) < shards {
                self.ui_state.show_toast(format!("레벨 {levels}과 어스름 조각 {shards}개가 필요해."));
                return;
            }
            if shards > 0 {
                self.hotbar.spend(item::DUSK_SHARD, shards);
            }
            let spent = points_for_level(level) - points_for_level(level - levels);
            self.homestead.experience = self.homestead.experience.saturating_sub(spent);
        }
        match self.homestead.inscriptions.iter_mut().find(|i| i.item == held && i.rune == rune) {
            Some(i) => i.rank = rank,
            None => self.homestead.inscriptions.push(Inscription { item: held, rune, rank }),
        }
        let label = items::definition(held, &self.blocks).map_or("도구", |d| d.label);
        self.ui_state.show_toast(format!("✨ {label}에 {} {}단계를 새겼어!", rune.label(), rank));
        self.audio.play(AudioCue::Trade);
        self.unlock(Challenge::Inscriber);
    }

    /// Puts on one item from the bag.
    fn wear(&mut self, id: items::ItemId) {
        let Some(slot) = items::equip_slot(id) else { return };
        let label = items::definition(id, &self.blocks).map_or("장비", |d| d.label);
        if self.hotbar.equip(self.active_meta.mode, id) {
            self.hand_swing = 0.24;
            self.audio.play(AudioCue::Parry);
            if slot == EquipSlot::Back {
                self.ui_state.show_toast(format!("{label} 장착! 떨어질 때 Space를 누르고 있으면 활공해."));
            } else {
                self.ui_state.show_toast(format!("🛡 {label} 장착! 받는 피해 -{:.0}%", self.guard() * 100.0));
                self.unlock(Challenge::Armored);
            }
        } else if self.hotbar.worn(slot) == id {
            self.ui_state.show_toast("이미 입고 있어. 가방을 열면 벗을 수 있어.");
        } else {
            self.ui_state.show_toast("가방에 벗은 장비를 넣을 자리가 없어.");
        }
    }

    /// Fraction of damage kept off by worn armor and its guard rune.
    fn guard(&self) -> f32 {
        let chest = self.hotbar.worn(EquipSlot::Chest);
        let rune = if chest == items::EMPTY { 0 } else { self.homestead.rune_rank(chest, Rune::Guard) };
        (self.hotbar.protection() + 0.08 * f32::from(rune)).min(items::MAX_PROTECTION)
    }

    /// Damage multiplier from armor, the guard rune and stoneskin.
    fn damage_scale(&self) -> f32 {
        (1.0 - self.guard()) * if self.homestead.effects.has(Effect::Stoneskin) { 0.6 } else { 1.0 }
    }

    fn gain_experience(&mut self, points: u32) {
        if self.active_meta.mode.creative() || points == 0 {
            return;
        }
        let before = self.homestead.level();
        self.homestead.experience = self.homestead.experience.saturating_add(points);
        let after = self.homestead.level();
        if after > before {
            self.ui_state.show_toast(format!("✨ 레벨 {after}! 각인대에서 도구에 룬을 새길 수 있어"));
            self.audio.play(AudioCue::LevelUp);
            let at = self.feet() + DVec3::new(0.0, 0.8, 0.0);
            self.play.effects.sparks(at, [0.6, 1.0, 0.45], 30, 4.0);
        }
    }

    /// Potion timers, regeneration and breath underwater.
    fn update_effects(&mut self, dt: f32) {
        for ended in self.homestead.effects.tick(dt) {
            self.ui_state.show_toast(format!("{} {} 효과가 끝났어", ended.icon(), ended.label()));
        }
        if self.active_meta.mode.creative() {
            self.air = MAX_AIR;
            return;
        }
        if self.homestead.effects.has(Effect::Mending) && self.homestead.health < MAX_HEALTH {
            self.mending_timer += dt;
            if self.mending_timer >= 1.2 {
                self.mending_timer = 0.0;
                self.homestead.health = (self.homestead.health + 1.0).min(MAX_HEALTH);
            }
        }
        let eye = self.player_pos;
        let head = self.world.get_block(eye.x.floor() as i32, eye.y.floor() as i32, eye.z.floor() as i32, false);
        if is_water(head) && !self.homestead.effects.has(Effect::Gills) {
            self.air = (self.air - dt).max(0.0);
            if self.air <= 0.0 {
                self.drown_timer += dt;
                if self.drown_timer >= 1.0 {
                    self.drown_timer = 0.0;
                    self.homestead.health = (self.homestead.health - 2.0).max(0.0);
                    self.play.cause = "물속에서 숨이 막혔어";
                    self.audio.play(AudioCue::Hurt);
                }
            }
        } else {
            self.air = (self.air + dt * 4.0).min(MAX_AIR);
            self.drown_timer = 0.0;
        }
    }

    /// Presses plates under the player and creatures and releases empty ones.
    fn update_plates(&mut self, dt: f32) {
        let eye = self.collision_cfg.eye_height;
        let mut feet: Vec<IVec3> = vec![IVec3::new(
            self.player_pos.x.floor() as i32,
            (self.player_pos.y - eye + 0.05).floor() as i32,
            self.player_pos.z.floor() as i32,
        )];
        let player = self.player_pos;
        feet.extend(self.entities.entities.iter()
            .filter(|e| e.hp > 0.0 && (e.pos - player).length() < 48.0)
            .map(|e| IVec3::new(e.pos.x.floor() as i32, (e.pos.y + 0.05).floor() as i32, e.pos.z.floor() as i32)));
        feet.extend(self.homestead.carts.iter().filter(|c| c.dimension == self.dimension).map(|c| c.position())
            .filter(|p| (*p - player).length() < 128.0)
            .map(|p| IVec3::new(p.x.floor() as i32, (p.y + 0.05).floor() as i32, p.z.floor() as i32)));
        for p in feet {
            match self.world.get_block(p.x, p.y, p.z, false) {
                block_id::PLATE_OFF => {
                    if self.world.set_block(p.x, p.y, p.z, block_id::PLATE_ON).is_some() {
                        self.refresh_farm_block(p);
                        self.run_circuit(p);
                        self.audio.play(AudioCue::Click);
                    }
                    self.pressed_plates.push((p, 0.6));
                }
                block_id::PLATE_ON => match self.pressed_plates.iter_mut().find(|(q, _)| *q == p) {
                    Some(entry) => entry.1 = 0.6,
                    None => self.pressed_plates.push((p, 0.6)),
                },
                _ => {}
            }
        }
        let mut released = Vec::new();
        self.pressed_plates.retain_mut(|(p, t)| {
            *t -= dt;
            if *t <= 0.0 {
                released.push(*p);
                false
            } else {
                true
            }
        });
        for p in released {
            if self.world.get_block(p.x, p.y, p.z, false) == block_id::PLATE_ON
                && self.world.set_block(p.x, p.y, p.z, block_id::PLATE_OFF).is_some()
            {
                self.refresh_farm_block(p);
                self.run_circuit(p);
            }
        }
    }

    /// Tamed foxes follow the player and bite hostiles.
    fn update_companions(&mut self, dt: f32) {
        if self.dimension != DimensionId::Overworld {
            return;
        }
        for (id, dir, damage) in self.entities.update_companions(self.player_pos, dt, &self.world, &self.blocks) {
            if let Some(res) = self.entities.damage_entity(id, damage, dir) {
                if res.applied && res.killed {
                    self.on_creature_defeated(id, res.kind);
                }
            }
        }
    }

    fn refresh_farm_block(&mut self, p: IVec3) {
        for coord in SectionCoord::mesh_dependents(p) {
            self.streamer.request_rebuild(coord);
        }
    }

    fn update_adventure(&mut self, dt: f64) {
        self.update_effects(dt as f32);
        self.crop_seconds += dt as f32;
        if self.crop_seconds >= 1.0 {
            let rain = self.weather.sample().precipitation > 0.30;
            for changed in self.homestead.grow(&self.world, self.player_pos, self.crop_seconds, rain) {
                self.refresh_farm_block(changed);
            }
            self.crop_seconds = 0.0;
        }
        let feet = self.feet();
        let survival = !self.active_meta.mode.creative();
        if survival && self.damage_cooldown <= 0.0 {
            let hazard = self.world.get_block(feet.x.floor() as i32, feet.y.floor() as i32, feet.z.floor() as i32, false);
            if let Some((source, damage)) = self.entities.hostile_in_reach(feet) {
                let cause = self.attack_cause(source);
                self.hurt_player(damage, Some(source), cause);
            } else if is_lava(hazard) && !self.homestead.effects.has(Effect::Ember) {
                self.hurt_player(3.0, None, "용암에 데었어");
            }
        }
        if survival {
            self.update_vitals(dt as f32);
        }
        let void_y = if self.dimension == DimensionId::AetherIsles { 30.0 } else { -88.0 };
        let in_void = self.player_pos.y < void_y;
        if in_void || (survival && self.homestead.health <= 0.0) {
            self.die(in_void);
        }
    }

    /// Hunger drain, well-fed regeneration and starvation.
    fn update_vitals(&mut self, dt: f32) {
        while self.exhaustion >= 1.0 {
            self.exhaustion -= 1.0;
            self.homestead.hunger = (self.homestead.hunger - 1.0).max(0.0);
        }
        self.vitals_timer += dt;
        if self.homestead.hunger >= 15.0 && self.homestead.health < MAX_HEALTH {
            if self.vitals_timer >= 2.5 {
                self.vitals_timer = 0.0;
                self.homestead.health = (self.homestead.health + 1.0).min(MAX_HEALTH);
                self.exhaustion += 0.6;
            }
        } else if self.homestead.hunger <= 0.0 {
            if self.vitals_timer >= 4.0 {
                self.vitals_timer = 0.0;
                if self.homestead.health > 1.0 {
                    self.homestead.health = (self.homestead.health - 1.0).max(1.0);
                    self.audio.play(AudioCue::Hurt);
                    self.ui_state.show_toast("배가 너무 고파. 빵이나 고기를 먹어.");
                }
            }
        } else {
            self.vitals_timer = self.vitals_timer.min(2.5);
        }
    }

    /// The saved bedroll, if it still exists in the loaded Overworld.
    fn valid_bed(&self) -> Option<IVec3> {
        let [x, y, z] = self.homestead.bed?;
        if self.dimension != DimensionId::Overworld { return None; }
        self.world.bed_anchor(IVec3::new(x, y, z))
    }

    /// Bedroll (Overworld) > `/spawnpoint` > the dimension's starting point.
    fn respawn_position(&mut self) -> DVec3 {
        let eye = self.collision_cfg.eye_height;
        if let Some(bed) = self.valid_bed() {
            let above = DVec3::new(bed.x as f64 + 0.5, bed.y as f64 + 1.0 + eye, bed.z as f64 + 0.5);
            return self.world.ensure_safe_spawn_position(&self.blocks, above, eye, true);
        }
        if self.dimension == DimensionId::Overworld && self.homestead.bed.take().is_some() {
            self.ui_state.show_toast("잠자리가 사라져서 시작 지점으로 돌아왔어.");
        }
        let target = self.custom_spawn.unwrap_or_else(|| {
            find_world_spawn(self.world.seed(), self.world.preset(), self.dimension, self.active_meta.cities).position
        });
        self.world.ensure_safe_spawn_position(&self.blocks, target, eye, true)
    }

    fn use_bedroll(&mut self, pos: IVec3) {
        if self.dimension != DimensionId::Overworld {
            self.ui_state.show_toast("이 차원에서는 잠이 오지 않아…");
            return;
        }
        self.homestead.bed = Some([pos.x, pos.y, pos.z]);
        self.hand_swing = 0.2;
        let ticks = self.clock.ticks();
        let night = !(0.0..12_300.0).contains(&ticks);
        if !night {
            self.ui_state.show_toast("💤 여기를 다시 일어날 곳으로 기억했어. 밤이 되면 잘 수 있어.");
            return;
        }
        if self.entities.hostiles_near(self.player_pos, 10.0) > 0 {
            self.ui_state.show_toast("근처에 어스름 무리가 있어서 잠들 수 없어!");
            return;
        }
        if self.entities.red_moon {
            self.ui_state.show_toast("붉은 달이 떠 있는 동안에는 도무지 잠이 오지 않아…");
            return;
        }
        // Sleep through the night: sunrise, a new dawn and a rested body.
        self.clock.set_ticks(300.0);
        self.dawn = self.dawn.saturating_add(1);
        self.night_warned = None;
        if !self.active_meta.mode.creative() {
            self.homestead.health = (self.homestead.health + 4.0).min(MAX_HEALTH);
            self.stamina = MAX_STAMINA;
            self.exhaustion += 1.5;
        }
        self.ui_state.show_toast("🌅 푹 자고 일어났더니 아침이야!");
        self.unlock(Challenge::CozyNight);
        self.audio.play(AudioCue::Gate);
    }
}

impl ApplicationHandler for AppRuntime {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let mut attrs = Window::default_attributes()
            .with_title("KoaVoxel · Pure Rust Shader Engine")
            .with_inner_size(LogicalSize::new(1600.0, 900.0));
        if self.settings.fullscreen && self.verify.is_none() {
            attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(None)));
        }
        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("failed to create window"),
        );

        let mut renderer = Renderer::new(Arc::clone(&window)).expect("failed to init wgpu renderer");
        let egui_ctx = egui::Context::default();
        configure_korean_fonts(&egui_ctx);
        let icon_images = renderer.take_block_icon_images();
        self.block_icons = icon_images
            .into_iter()
            .enumerate()
            .map(|(i, img)| {
                egui_ctx.load_texture(format!("block_icon_{i}"), img, egui::TextureOptions::LINEAR)
            })
            .collect();
        let egui_state = egui_winit::State::new(
            egui_ctx,
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            None,
        );

        self.window = Some(window);
        self.renderer = Some(renderer);
        self.egui_state = Some(egui_state);
        self.sync_cursor_grab();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if let Some(egui_state) = &mut self.egui_state {
            if let Some(w) = &self.window {
                let resp = egui_state.on_window_event(w, &event);
                if resp.consumed && !self.input.cursor_grabbed {
                    // Still allow keys, window events and button releases through so a
                    // button released over the UI never stays stuck down in the game.
                    let release = matches!(event, WindowEvent::MouseInput { state: ElementState::Released, .. });
                    if !release && !matches!(event, WindowEvent::KeyboardInput { .. } | WindowEvent::CloseRequested | WindowEvent::Resized(_)) {
                        return;
                    }
                }
            }
        }

        match event {
            WindowEvent::CloseRequested => {
                if self.save_all() {
                    event_loop.exit();
                }
            }
            WindowEvent::Resized(size) => {
                if let Some(r) = &mut self.renderer {
                    r.resize(size.width, size.height, self.settings.vsync);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    match event.state {
                        ElementState::Pressed => {
                            if !event.repeat {
                                self.input.pressed_keys.insert(code);
                                self.last_pressed_key = Some(code);
                            }
                            self.input.held_keys.insert(code);
                        }
                        ElementState::Released => {
                            self.input.held_keys.remove(&code);
                        }
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let held = state == ElementState::Pressed;
                match button {
                    MouseButton::Left => {
                        self.input.left_held = held;
                        if held {
                            self.input.left_pressed = true;
                        }
                    }
                    MouseButton::Right => {
                        self.input.right_held = held;
                        if held {
                            self.input.right_pressed = true;
                        }
                    }
                    MouseButton::Middle if held => self.input.middle_pressed = true,
                    _ => {}
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let y = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(pos) => pos.y as f32 / 32.0,
                };
                self.input.scroll_y += y;
            }
            WindowEvent::Focused(false) => {
                // Key releases never arrive while another window has the focus.
                self.input.release_all();
                if let Some(state) = &self.egui_state {
                    egui::DragAndDrop::clear_payload(state.egui_ctx());
                }
                if self.screen == ScreenState::Playing && self.verify.is_none() {
                    self.screen = ScreenState::Pause;
                    self.sync_cursor_grab();
                }
            }
            WindowEvent::RedrawRequested => {
                self.update_and_render(event_loop);
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _el: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event {
            if self.input.cursor_grabbed {
                self.input.mouse_delta.0 += delta.0;
                self.input.mouse_delta.1 += delta.1;
            }
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }
}

#[allow(clippy::type_complexity)]
fn build_world_for_dimension(
    meta: &WorldMeta,
    world_dir: &std::path::Path,
    blocks: &Arc<BlockRegistry>,
    dimension: DimensionId,
    skip_storage: bool,
) -> (Arc<World>, WorldStreamer, ScenicSpawn) {
    let storage = if skip_storage {
        None
    } else {
        let reg_seed = meta.seed ^ (dimension as u64).wrapping_mul(0x517cc1b727220a95);
        RegionStorage::new(world_dir.join(dimension.region_subdir()), reg_seed)
            .ok()
            .map(Arc::new)
    };
    let metropolis = dimension == DimensionId::Overworld && meta.cities == CityRule::Metropolis;
    let spawn = find_world_spawn(meta.seed, meta.preset, dimension, meta.cities);
    let spawn_xz = (spawn.position.x.floor() as i32, spawn.position.z.floor() as i32);
    let landmarks = if dimension == DimensionId::Overworld && !metropolis {
        Some(LandmarkManifest::generate(
            meta.seed,
            meta.preset,
            IVec3::new(spawn_xz.0, spawn.position.y.floor() as i32, spawn_xz.1),
        ))
    } else {
        None
    };
    // The metropolis brings its own landmarks; a starter village would sit in the middle of it.
    let structures = (!metropolis).then(|| Arc::new(StructureManifest::generate_with_yaw(
        meta.seed,
        meta.preset,
        dimension,
        spawn_xz,
        spawn.yaw,
    )));
    let world = Arc::new(World::new_with_dimension(
        meta.seed,
        meta.preset,
        dimension,
        landmarks,
        structures,
        storage,
    ).with_cities(meta.cities));
    let streamer = WorldStreamer::new(Arc::clone(&world), Arc::clone(blocks));
    (world, streamer, spawn)
}

#[allow(clippy::type_complexity)]
fn open_world_instance(
    meta: &WorldMeta,
    world_dir: &std::path::Path,
    blocks: &Arc<BlockRegistry>,
    skip_storage: bool,
) -> (
    DimensionId,
    Arc<World>,
    WorldStreamer,
    DVec3,
    f64,
    f64,
    PlayerMovementState,
    HotbarState,
    WorldClock,
    WeatherController,
    JournalState,
    EntityManager,
    Homestead,
    DroppedItems,
    GameRules,
    Option<DVec3>,
) {
    let session = if skip_storage {
        None
    } else {
        load_session(world_dir).filter(|s| {
            s.pos.iter().all(|coord| coord.is_finite() && coord.abs() <= WORLD_COORD_LIMIT)
                && s.yaw.is_finite() && s.pitch.is_finite() && s.ticks.is_finite()
        })
    };
    let dimension = session
        .as_ref()
        .map(|s| s.dimension)
        .unwrap_or(DimensionId::Overworld);
    let (world, streamer, spawn) =
        build_world_for_dimension(meta, world_dir, blocks, dimension, skip_storage);

    let (raw_pos, yaw, pitch, mode, mut hotbar, ticks, weather_state) = if let Some(s) = &session {
        (
            s.position(),
            s.yaw,
            s.pitch,
            s.movement_mode,
            s.hotbar.clone(),
            s.ticks,
            Some(s.weather.clone()),
        )
    } else {
        (
            spawn.position,
            spawn.yaw,
            spawn.pitch,
            MovementMode::Walking,
            if meta.mode.creative() { HotbarState::default() } else { HotbarState::empty() },
            1800.0,
            None,
        )
    };
    let eye_height = PlayerCollisionConfig::default().eye_height;
    let prefer_ground = session.is_none();
    let pos = world.ensure_safe_spawn_position(blocks, raw_pos, eye_height, prefer_ground);

    let mut movement = PlayerMovementState::default();
    movement.mode = if meta.mode.creative() { mode } else { MovementMode::Walking };
    let clock = WorldClock::new(ticks, 20.0);
    let mut weather = WeatherController::new(meta.seed);
    if let Some(ws) = weather_state {
        weather.restore(ws);
    }
    let mut journal = if skip_storage {
        JournalState::default()
    } else {
        load_journal(world_dir)
    };
    if meta.mode.creative() { journal.unlock_all_creative(); }

    let mut entities = EntityManager::new(meta.seed ^ (dimension as u64).wrapping_mul(0x9e3779b9));
    entities.ensure_initial_population(pos, &world, blocks);
    let gamerules = session.as_ref().map(|s| s.gamerules.clone()).unwrap_or_default();
    let custom_spawn = session.as_ref().and_then(|s| s.custom_spawn)
        .filter(|p| p.iter().all(|v| v.is_finite() && v.abs() <= WORLD_COORD_LIMIT))
        .map(|[x, y, z]| DVec3::new(x, y, z));
    let (mut homestead, mut dropped_items) = session.map(|s| (s.homestead, s.dropped_items)).unwrap_or_default();
    if !meta.mode.city() && !homestead.cities.is_empty() {
        // City simulation moved to City worlds. Keep a copy of the old session, then let it go.
        // If the copy fails, the idle records simply stay in the session.
        if backup_session(world_dir, "before-city-mode") {
            log::info!("City simulation removed from {}: it now has its own world mode", meta.id);
            homestead.cities.clear();
        }
    }
    homestead.sanitize();
    dropped_items.sanitize();
    homestead.import_legacy_pack(&mut hotbar);
    hotbar.sanitize(meta.mode);
    if dimension == DimensionId::Overworld {
        entities.restore_livestock(&homestead.livestock);
        entities.restore_companions(&homestead.companions);
    }

    (
        dimension, world, streamer, pos, yaw, pitch, movement, hotbar, clock, weather, journal,
        entities, homestead, dropped_items, gamerules, custom_spawn,
    )
}

/// The world made when there is none to open.
fn first_world() -> WorldMeta {
    WorldMeta {
        id: "adventure-v1".into(),
        name: "코아의 모험 월드".into(),
        seed: 424242,
        preset: TerrainPreset::Grand,
        mode: WorldMode::Survival,
        cities: CityRule::None,
        last_played_secs: now_secs(),
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Seconds of breath underwater.
const MAX_AIR: f32 = 10.0;

/// Korean name for a structure label from `locate_nearest_structure`.
fn structure_label_ko(label: &str) -> &'static str {
    match label {
        "Stone Keep" => "돌 성채",
        "Desert Pyramid" => "사막 피라미드",
        "Alpine Watchtower" => "고산 감시탑",
        "Ember Citadel" => "화염 성채",
        "Aether Pavilion" => "하늘 정자",
        "Buried Vault" => "지하 보관소",
        "폐광 입구" => "폐광 입구",
        "동굴 입구" => "동굴 입구",
        "Sun Garden" => "햇살 온실",
        "City" => "도시",
        "Village" => "마을",
        _ => "유적",
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut verify_dir: Option<PathBuf> = None;
    let mut verify_range = (0, usize::MAX);
    while let Some(arg) = args.next() {
        if arg == "--verify-screenshots" {
            if let Some(dir) = args.next() {
                verify_dir = Some(PathBuf::from(dir));
            }
        } else if arg == "--verify-range" {
            // First and last scene to capture, such as 53-63.
            if let Some((a, b)) = args.next().as_deref().and_then(|r| r.split_once('-')) {
                verify_range = (a.parse().unwrap_or(0), b.parse().unwrap_or(usize::MAX));
            }
        }
    }

    let event_loop = EventLoop::new().expect("failed to create winit event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = AppRuntime::new(verify_dir);
    if let Some(v) = &mut app.verify {
        (v.step, v.last) = verify_range;
    }
    event_loop.run_app(&mut app).expect("event loop error");
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::CursorIcon;

    #[test]
    fn mouse_look_overrides_ui_cursor_until_the_grab_ends() {
        for icon in [CursorIcon::Default, CursorIcon::Grab, CursorIcon::Text, CursorIcon::None] {
            assert_eq!(window_cursor(true, icon), CursorIcon::None);
            assert_eq!(window_cursor(false, icon), icon);
        }
    }
}
