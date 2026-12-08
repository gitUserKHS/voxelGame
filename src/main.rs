#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use glam::Vec3;
use koa_voxel::app::input::{Action, ControlsConfig, InputState};
use koa_voxel::app::settings::{app_data_root, CloudStyle, Settings};
use koa_voxel::app::state::ScreenState;
use koa_voxel::app::world_catalog::{
    derive_seed, list_worlds, load_journal, load_session, save_journal, save_session,
    save_world_meta, worlds_root, SessionSave, WorldMeta,
};
use koa_voxel::audio::{AudioCue, AudioEngine, FootSurface};
use koa_voxel::game::clock::{world_daylight_from_ticks, world_sun_direction_from_ticks, WorldClock};
use koa_voxel::game::commands::{execute_chat_input, CommandContext, GameRules};
use koa_voxel::game::drops::DroppedItems;
use koa_voxel::game::entities::{EntityManager, EntityVertex};
use koa_voxel::game::gates::{is_gate_block, Gate, GateResonance};
use koa_voxel::game::homestead::{Homestead, MAX_HEALTH, MAX_STAMINA, OFFERS};
use koa_voxel::game::items::{self, item, ItemId, ItemStack, WorldMode, RECIPES};
use koa_voxel::game::photo::{next_photo_path, save_rgba_png, PhotoModeState};
use koa_voxel::game::player::{
    camera_basis, move_player_in_world_with_sneak, player_overlaps_block, HotbarState,
    MovementMode, PlayerCollisionConfig, PlayerMovementState,
};
use koa_voxel::game::weather::WeatherController;
use koa_voxel::render::atmosphere::generate_voxel_clouds;
use koa_voxel::render::item_models::{emit_drop, HeldView, ItemMesh};
use koa_voxel::render::renderer::Renderer;
use koa_voxel::render::ui::{build_ui, configure_korean_fonts, AdventureUi, UiCommand, UiState};
use koa_voxel::world::adventure::{JournalState, LandmarkManifest, PhotoRecord};
use koa_voxel::world::block::{
    block_id, is_bucket, is_flora, is_fluid, is_lava, is_lava_source, is_replaceable_flora,
    is_water, is_water_or_waterlogged, is_water_source, needs_support, BlockRegistry,
};
use koa_voxel::world::dimension::DimensionId;
use koa_voxel::world::fluids::FluidSimulator;
use koa_voxel::world::random_tick::RandomTicker;
use koa_voxel::world::storage::RegionStorage;
use koa_voxel::world::streaming::WorldStreamer;
use koa_voxel::world::structures::StructureManifest;
use koa_voxel::world::terrain::{find_dimension_spawn, Biome, ScenicSpawn, TerrainPreset};
use koa_voxel::world::types::{DVec3, IVec3, SectionCoord, WORLD_COORD_LIMIT};
use koa_voxel::world::world::{RaycastHit, RaycastMode, World};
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

struct VerifyMode {
    out_dir: PathBuf,
    step: usize,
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
    verify: Option<VerifyMode>,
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
        let active_meta = if verify_dir.is_some() {
            WorldMeta {
                id: "verify-scenic".into(),
                name: "시네마틱 검증 월드".into(),
                seed: 424242,
                preset: TerrainPreset::Balanced,
                mode: WorldMode::Creative,
                last_played_secs: 0,
            }
        } else if let Some(first) = worlds.first() {
            first.clone()
        } else {
            let meta = WorldMeta {
                id: "adventure-v1".into(),
                name: "코아의 모험 월드".into(),
                seed: 424242,
                preset: TerrainPreset::Balanced,
                mode: WorldMode::Creative,
                last_played_secs: now_secs(),
            };
            let _ = save_world_meta(&app_root, &meta);
            worlds.push(meta.clone());
            meta
        };

        let world_dir = worlds_root(&app_root).join(&active_meta.id);
        let (dimension, world, streamer, player_pos, yaw, pitch, movement, hotbar, clock, weather, journal, entities, homestead, dropped_items) =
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
            gamerules: GameRules::default(),
            custom_spawn: None,
            attack_cooldown: 0.0,
            stamina: MAX_STAMINA,
            damage_cooldown: 0.0,
            stagger: DVec3::default(),
            dawn: homestead.dawns,
            homestead,
            dropped_items,
            mining: None,
            mining_fraction: 0.0,
            hand_swing: 0.0,
            sprint_exhausted: false,
            crop_seconds: 0.0,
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
            ui_state: UiState::default(),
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
            verify: verify_dir.map(|out_dir| VerifyMode {
                out_dir,
                step: 0,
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
        let world_dir = worlds_root(&self.app_root).join(&self.active_meta.id);
        if !self.save_regions() {
            return false;
        }
        self.record_livestock();
        self.homestead.dawns = self.dawn;
        let session = SessionSave {
            pos: [self.player_pos.x, self.player_pos.y, self.player_pos.z],
            yaw: self.yaw,
            pitch: self.pitch,
            ticks: self.clock.ticks(),
            movement_mode: self.movement.mode,
            hotbar: self.hotbar.clone(),
            weather: self.weather.state().clone(),
            dimension: self.dimension,
            homestead: self.homestead.clone(),
            dropped_items: self.dropped_items.clone(),
        };
        self.active_meta.last_played_secs = now_secs();
        if let Err(err) = save_session(&world_dir, &session)
            .and_then(|()| save_journal(&world_dir, &self.journal))
            .and_then(|()| save_world_meta(&self.app_root, &self.active_meta))
        {
            log::error!("Could not save world session: {err}");
            self.ui_state.show_toast("월드 진행 상태를 저장하지 못했어. 저장 공간을 확인해 줘.");
            return false;
        }
        let _ = self.settings.save(&self.settings_path);
        let _ = self.controls.save(&self.controls_path);
        true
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
        }
    }

    fn switch_world(&mut self, meta: WorldMeta) {
        if !self.save_all() {
            return;
        }
        self.active_meta = meta;
        let world_dir = worlds_root(&self.app_root).join(&self.active_meta.id);
        let (dim, world, streamer, pos, yaw, pitch, movement, hotbar, clock, weather, journal, entities, homestead, dropped_items) =
            open_world_instance(&self.active_meta, &world_dir, &self.blocks, false);
        self.dimension = dim;
        self.world = world;
        self.streamer = streamer;
        self.fluids.clear();
        self.random_ticker = RandomTicker::new();
        self.gamerules = GameRules::default();
        self.custom_spawn = None;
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
        self.world = world;
        self.streamer = streamer;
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
        }
        if let Some(r) = &mut self.renderer {
            r.clear_chunks();
        }
        self.ui_state
            .show_toast(format!("✨ {} 차원으로 이동했습니다!", target.name_ko()));
    }

    fn sync_cursor_grab(&mut self) {
        let want = self.verify.is_none() && self.screen.wants_cursor_grab();
        if let Some(w) = &self.window {
            if want != self.input.cursor_grabbed {
                if want {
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
                    find_dimension_spawn(self.world.seed(), self.world.preset(), DimensionId::Overworld);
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

    fn open_verification_gate(&mut self) {
        let Some(anchor) = self.world.structures().and_then(|m| m.placements.first()).map(|s| s.anchor) else { return };
        let _ = self.world.get_block(anchor.x, anchor.y + 3, anchor.z, true);
        if let Some(gate) = Gate::from_cell(&self.world, IVec3::new(anchor.x, anchor.y + 3, anchor.z)) {
            self.gate.update(Some(gate), true, 1.5);
        }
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
                for dy in -1..=3 {
                    let id = match dy {
                        -1 => block_id::DIRT,
                        0 if dz == 0 => block_id::WATER,
                        0 if dx.abs() <= 3 && dz.abs() <= 2 => block_id::GARDEN_SOIL,
                        0 => block_id::OAK_PLANKS,
                        1 if dx.abs() <= 3 && dz.abs() <= 2 && dz != 0 => {
                            block_id::SUNGRAIN_SEEDLING + (dx + 3) as u16 % 3
                        }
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
            DVec3::new(x as f64 + 3.5, y as f64 + 1.0, z as f64 + 3.5));
        self.entities.feed_sheep(sheep);
        self.hotbar.assign(item::SEED);
        self.player_pos = DVec3::new(x as f64 - 6.0, y as f64 + 5.2, z as f64 + 4.0);
        self.yaw = -0.54;
        self.pitch = -0.48;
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
            if self.ui_state.rebinding_action.is_some() {
                self.ui_state.rebinding_action = None;
            } else {
                self.screen = match self.screen {
                    ScreenState::Title => ScreenState::Title,
                    ScreenState::WorldSelect => ScreenState::Title,
                    ScreenState::Playing => ScreenState::Pause,
                    ScreenState::Chat
                    | ScreenState::Pause
                    | ScreenState::Inventory
                    | ScreenState::Trade
                    | ScreenState::Journal
                    | ScreenState::PhotoMode => {
                        if self.screen == ScreenState::PhotoMode {
                            self.photo.exit();
                        }
                        ScreenState::Playing
                    }
                    ScreenState::Settings => self.prev_screen_before_settings,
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
            } else if self.input.action_pressed(&self.controls, Action::TogglePhotoMode) {
                self.photo.enter(
                    self.player_pos,
                    self.yaw,
                    self.pitch,
                    self.settings.fov_degrees,
                    self.settings.exposure_ev,
                );
                self.screen = ScreenState::PhotoMode;
                self.sync_cursor_grab();
            }
        } else if self.screen == ScreenState::Inventory
            && self.input.action_pressed(&self.controls, Action::ToggleInventory)
        {
            self.screen = ScreenState::Playing;
            self.sync_cursor_grab();
        } else if self.screen == ScreenState::Journal
            && self.input.action_pressed(&self.controls, Action::ToggleJournal)
        {
            self.screen = ScreenState::Playing;
            self.sync_cursor_grab();
        } else if self.screen == ScreenState::PhotoMode
            && self.input.action_pressed(&self.controls, Action::TogglePhotoMode)
        {
            self.photo.exit();
            self.screen = ScreenState::Playing;
            self.sync_cursor_grab();
        }

        if matches!(self.screen, ScreenState::Playing | ScreenState::PhotoMode)
            && self.input.action_pressed(&self.controls, Action::CapturePhoto)
        {
            self.pending_photo_capture = true;
        }

        if self.screen == ScreenState::Playing
            && self.input.action_pressed(&self.controls, Action::ToggleHud)
        {
            self.hide_hud = !self.hide_hud;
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
            let fwd_held = playing_input && self.input.action_held(&self.controls, Action::MoveForward);
            let fwd_pressed = playing_input && self.input.action_pressed(&self.controls, Action::MoveForward);
            self.movement.update_forward_tap(dt, fwd_held, fwd_pressed);

            let up_held = playing_input && self.input.action_held(&self.controls, Action::MoveUp);
            let up_pressed = playing_input && self.input.action_pressed(&self.controls, Action::MoveUp);
            if survival {
                self.movement.mode = MovementMode::Walking;
            } else {
                self.movement.update_space_tap(dt, up_held, up_pressed);
            }
            let down_held = playing_input && self.input.action_held(&self.controls, Action::MoveDown);

            let px_cur = self.player_pos.x.floor() as i32;
            let pz_cur = self.player_pos.z.floor() as i32;
            let feet_y_cur = (self.player_pos.y - self.collision_cfg.eye_height + 0.15).floor() as i32;
            let eye_y_cur = self.player_pos.y.floor() as i32;
            let feet_b = self.world.get_block(px_cur, feet_y_cur, pz_cur, false);
            let eye_b = self.world.get_block(px_cur, eye_y_cur, pz_cur, false);
            let in_water = is_water_or_waterlogged(feet_b) || is_water_or_waterlogged(eye_b);
            let in_lava = is_lava(feet_b) || is_lava(eye_b);
            player_in_fluid_ui = in_water || in_lava;

            let sprint_held = playing_input && self.input.action_held(&self.controls, Action::Sprint);
            let wants_sprint = sprint_held || self.movement.fast_forward;
            if !wants_sprint || self.stamina >= 22.0 { self.sprint_exhausted = false; }
            let is_fast = wants_sprint && (!survival || (!self.sprint_exhausted && self.stamina > 1.0));
            let held_item = self.hotbar.selected_item();
            let guarding = playing_input && held_item == item::SWORD && self.input.right_held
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
            if self.movement.mode == MovementMode::Walking && (in_water || in_lava) {
                h_speed *= if in_lava { 0.45 } else { 0.65 };
            }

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
            if playing_input && self.input.action_held(&self.controls, Action::MoveBackward) {
                wish = wish - basis.forward;
            }
            if playing_input && self.input.action_held(&self.controls, Action::MoveRight) {
                wish = wish + basis.right;
            }
            if playing_input && self.input.action_held(&self.controls, Action::MoveLeft) {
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
                            && self.movement.try_jump() && survival
                        {
                            self.stamina -= 7.0;
                        }
                        self.movement.apply_gravity(dt * self.dimension.gravity_scale());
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
            let landing_speed = -self.movement.vertical_velocity;
            self.movement.resolve_vertical_collision(col_res.hit_y || hit_entity_y, requested_y);
            let horiz_step = ((self.player_pos.x - prev_pos.x).powi(2)
                + (self.player_pos.z - prev_pos.z).powi(2))
            .sqrt();
            if survival {
                let rate = if guarding { -9.0 } else if is_fast && horiz_step > 0.001 && !self.movement.sneaking {
                    -18.0
                } else { 15.0 };
                self.stamina = (self.stamina + rate * dt as f32).clamp(0.0, MAX_STAMINA);
                if wants_sprint && self.stamina <= 1.0 { self.sprint_exhausted = true; }
                if (col_res.hit_y || hit_entity_y) && requested_y < 0.0 && landing_speed > 11.0
                    && !in_water && !in_lava && !col_res.touched_unloaded
                {
                    self.homestead.health = (self.homestead.health - ((landing_speed - 10.0) * 0.72) as f32).max(0.0);
                    self.audio.play(AudioCue::Hurt);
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
                self.update_adventure(dt, guarding);
            }
            let feet = self.player_pos - DVec3::new(0.0, self.collision_cfg.eye_height, 0.0);
            if self.dropped_items.step(&self.world, &self.blocks, &mut self.hotbar, feet, dt as f32) > 0 {
                self.audio.play_ui_click();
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
                self.player_pos.y + self.movement.crouch_eye_offset,
                self.player_pos.z,
            );
            let hit_opt = if playing_input {
                self.world.raycast(eye_ray_pos, view_basis.forward, 8.0, rc_mode)
            } else {
                None
            };
            let entity_hit = if playing_input {
                self.entities.raycast_entity(eye_ray_pos, view_basis.forward, 5.0)
            } else {
                None
            };
            let entity_is_target = entity_hit
                .is_some_and(|eh| hit_opt.is_none_or(|bh| eh.distance < bh.distance));
            let interact = playing_input && self.input.cursor_grabbed
                && self.input.action_pressed(&self.controls, Action::Interact);
            let use_right = playing_input && self.input.cursor_grabbed && self.input.right_pressed;
            let mut handled = self.update_gate(hit_opt, entity_is_target, playing_input, dt as f32);
            if !handled && (interact || use_right) && entity_is_target {
                if let Some(eh) = entity_hit {
                    handled = self.interact_entity(eh, interact);
                }
            }
            if !handled && use_right {
                handled = self.use_hand_item(hit_opt);
            }

            if entity_is_target {
                let eh = entity_hit.unwrap();
                targeted_block = None;
                target_entity_hud_owned = Some((eh.kind.name_ko().to_string(), eh.hp, eh.max_hp));
                use koa_voxel::game::entities::EntityKind;
                self.interact_prompt = match eh.kind {
                    EntityKind::Villager => Some(format!("{} · 거래하기", self.interaction_key())),
                    EntityKind::MeadowSheep => Some(format!("{} · 양털 거두기  /  햇곡을 들고 우클릭", self.interaction_key())),
                    _ => self.interact_prompt.take(),
                };
            } else {
                targeted_block = hit_opt.map(|h| h.block_pos);
                if hit_opt.is_some_and(|hit| hit.block == block_id::SUNGRAIN_RIPE) {
                    self.interact_prompt = Some("우클릭 · 햇곡 수확".into());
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
                        let blade = sel == item::SWORD;
                        if survival { self.stamina -= if blade { 12.0 } else { 8.0 }; }
                        self.hand_swing = 0.28;
                        self.attack_cooldown = if blade { 0.43 } else { 0.30 };
                        if let Some(res) = self.entities.damage_entity(eh.id, if blade { 7.0 } else { 3.0 }, view_basis.forward) {
                            if res.applied {
                                self.audio.play_entity_hit(res.killed);
                                if res.killed {
                                    self.drop_entity_loot(eh.id, res.kind);
                                    target_entity_hud_owned = None;
                                } else {
                                    target_entity_hud_owned = Some((res.kind.name_ko().to_string(), res.remaining_hp, res.max_hp));
                                }
                            }
                        }
                    }
                } else if let Some(hit) = hit_opt {
                    if self.input.middle_pressed && (mode.creative() || self.hotbar.count(hit.block) > 0) {
                        self.hotbar.pick(hit.block);
                        self.audio.play_ui_click();
                    } else if do_break && hit.block != block_id::BEDROCK && !is_fluid(hit.block) && !is_gate_block(hit.block) {
                        self.mine_block(hit, sel, dt as f32);
                    } else {
                        self.mining = None;
                        if do_place && !is_gate_block(hit.block) {
                            self.place_repeat_timer = 0.20;
                            self.place_item(hit, sel);
                        }
                    }
                } else {
                    self.mining = None;
                    if self.input.left_pressed { self.hand_swing = 0.25; }
                }
            } else {
                self.mining = None;
            }
        } else if self.screen == ScreenState::PhotoMode {
            if self.input.cursor_grabbed {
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
                self.photo.camera_position = self.photo.camera_position + move_v.normalized() * 14.0 * dt;
                self.photo.clamp_camera();
            }
        } else if self.screen == ScreenState::Title {
            // Gentle slow orbital breeze on title screen
            self.sky_seconds += dt;
            self.yaw += dt * 0.045;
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
                let bob_y = if self.verify.is_none() {
                    self.movement.bob_phase.sin().abs() * 0.045 * self.movement.bob_amount
                } else {
                    0.0
                };
                let bob_fov = if self.verify.is_none() {
                    self.movement.fov_boost
                } else {
                    0.0
                };
                (
                    DVec3::new(
                        self.player_pos.x,
                        self.player_pos.y + self.movement.crouch_eye_offset + bob_y,
                        self.player_pos.z,
                    ),
                    self.yaw,
                    self.pitch,
                    (self.settings.fov_degrees + bob_fov).clamp(45.0, 115.0),
                    None,
                )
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
            r.retain_chunks(self.streamer.retain_set());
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
        let sheltered = self.dimension == DimensionId::Overworld && active_pos.y + 6.0
            < self.world.generator().surface_height(active_pos.x.floor() as i32, active_pos.z.floor() as i32) as f64;
        self.audio.update(
            [self.settings.master_volume, self.settings.music_volume, self.settings.ambient_volume, self.settings.sfx_volume],
            weather_sample.precipitation, daylight, self.dimension, submersion_mode > 0, sheltered,
            signal.abs() * (1.0 - gate_distance as f32 / 14.0).clamp(0.0, 1.0),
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
                        mining: self.mining_fraction,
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
            egui_state.handle_platform_output(window, full_output.platform_output);
            let prims = ctx.tessellate(full_output.shapes, full_output.pixels_per_point);
            Some((full_output.textures_delta, prims, full_output.pixels_per_point))
        } else {
            None
        };

        // Render frame
        self.entities
            .build_mesh(&mut self.entity_verts, &mut self.entity_indices);
        for drop in self.dropped_items.nearby(self.dimension, active_pos) {
            emit_drop(drop, &self.blocks, &mut self.entity_verts, &mut self.entity_indices);
        }
        if matches!(self.screen, ScreenState::Playing | ScreenState::Chat) {
            self.held_mesh.held(&self.blocks, HeldView {
                item: self.hotbar.selected_item(),
                bob_phase: self.movement.bob_phase as f32,
                bob_amount: self.movement.bob_amount as f32,
                swing: 1.0 - self.hand_swing / 0.28,
                guard: self.input.right_held && self.hotbar.selected_item() == item::SWORD,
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
                    self.photo.exit();
                }
                self.screen = ScreenState::Playing;
                self.sync_cursor_grab();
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
                    && RECIPES.get(index).is_some_and(|recipe| self.hotbar.exchange(recipe.inputs, recipe.result))
                {
                    self.audio.play(AudioCue::Trade);
                }
            }
            UiCommand::Trade(index) => {
                let nearby = self.trader.is_some_and(|id| self.entities.entities.iter().any(|e| {
                    e.id == id && e.hp > 0.0 && (e.pos - self.player_pos).length() < 6.0
                }));
                if nearby && OFFERS.get(index).is_some_and(|&offer| self.homestead.trade(&mut self.hotbar, offer, self.dawn)) {
                    self.audio.play(AudioCue::Trade);
                    self.ui_state.show_toast(if OFFERS[index].commission { "오늘의 마을 의뢰 완료" } else { "교환 완료" });
                }
            }
            UiCommand::CreateWorld { name, seed, preset, mode } => {
                let s = derive_seed(&seed);
                let created = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
                let meta = WorldMeta {
                    id: format!("world-{}", created.as_nanos()),
                    name: if name.trim().is_empty() { "새 월드".into() } else { name.trim().to_string() },
                    seed: s,
                    preset,
                    mode,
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
        let reward = match kind {
            EntityKind::MeadowSheep => ItemStack::new(item::FLEECE, 1),
            EntityKind::EmberWisp | EntityKind::StarlightWisp => ItemStack::new(item::TOKEN, 1),
            _ => return,
        };
        if let Some(actor) = self.entities.entities.iter().find(|e| e.id == entity) {
            self.dropped_items.spawn(self.dimension, actor.pos + DVec3::new(0.0, 0.4, 0.0),
                reward, DVec3::new(0.0, 2.4, 0.0), 0.30);
        }
    }

    fn mine_block(&mut self, hit: RaycastHit, held: ItemId, dt: f32) {
        let creative = self.active_meta.mode.creative();
        if !creative {
            let p = hit.block_pos;
            let (last, block, tool, old_time) = self.mining.unwrap_or((p, hit.block, held, 0.0));
            let previous = if last == p && block == hit.block && tool == held { old_time } else { 0.0 };
            let elapsed = previous + dt;
            let duration = items::mining_seconds(hit.block, held, &self.blocks);
            self.mining = Some((p, hit.block, held, elapsed));
            self.mining_fraction = (elapsed / duration).clamp(0.0, 1.0);
            if (previous * 4.0).floor() != (elapsed * 4.0).floor() || previous == 0.0 {
                self.hand_swing = 0.23;
            }
            if elapsed < duration { return; }
        }
        let p = hit.block_pos;
        let pos = Self::block_center(p);
        let rewards = items::block_drops(hit.block, held);
        if !creative && !self.dropped_items.room_for(self.dimension, pos, &rewards, 0.30) {
            self.ui_state.show_toast("근처에 떨어진 아이템을 먼저 주워 줘.");
            return;
        }
        let kelp_water = hit.block == block_id::KELP
            && [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (0, 1, 0)].iter()
                .any(|&(dx, dy, dz)| is_water_or_waterlogged(self.world.get_block(p.x + dx, p.y + dy, p.z + dz, false)));
        let replacement = if kelp_water { block_id::WATER } else { block_id::AIR };
        if !self.commit_player_edit(p, replacement) { return; }
        if !creative {
            for (i, stack) in rewards.into_iter().enumerate() {
                self.dropped_items.spawn(self.dimension, pos, stack,
                    DVec3::new(if i == 0 { 1.0 } else { -0.8 }, 2.15, 0.65), 0.30);
            }
        }
        self.mining = None;
        self.mining_fraction = 0.0;
        self.break_repeat_timer = 0.16;
        self.hand_swing = 0.25;
        self.journal.blocks_broken += 1;
        self.audio.play_block_break(FootSurface::of(hit.block));
    }

    fn commit_player_edit(&mut self, p: IVec3, block: ItemId) -> bool {
        let Some(coord) = self.world.set_block(p.x, p.y, p.z, block) else { return false };
        self.rebuild_edited_neighborhood(coord, p);
        self.fluids.notify_neighbors(p, &self.world);
        for (pos, _) in self.world.cascade_unsupported_around(p) {
            self.refresh_farm_block(pos);
            self.fluids.notify_neighbors(pos, &self.world);
        }
        true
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
            if block != block_id::AIR && self.blocks.get(p_block).collidable { return; }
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
        let Some(block) = items::placeable_block(held) else { return };
        let p = if is_replaceable_flora(hit.block) && !is_flora(block) { hit.block_pos } else { hit.previous_pos };
        let current = self.world.get_block(p.x, p.y, p.z, false);
        if self.blocks.get(current).collidable
            || (self.blocks.get(block).collidable && player_overlaps_block(self.player_pos, p, &self.collision_cfg))
        {
            return;
        }
        if needs_support(block) && !self.world.has_valid_support_at(p, block) { return; }
        if self.commit_player_edit(p, block) {
            self.hotbar.consume(mode, held, 1);
            self.hand_swing = 0.20;
            self.journal.blocks_placed += 1;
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
            EntityKind::Villager => {
                self.trader = Some(entity.id);
                self.screen = ScreenState::Trade;
                self.audio.play_ui_click();
                self.sync_cursor_grab();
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
        if let Some(hit) = hit.filter(|h| h.block == block_id::SUNGRAIN_RIPE) {
            let pos = Self::block_center(hit.block_pos);
            let rewards = [ItemStack::new(item::GRAIN, 3), ItemStack::new(item::SEED, 1)];
            if self.can_give_resources(pos, &rewards) && self.homestead.harvest(&self.world, hit.block_pos) {
                self.give_resources(pos, &rewards);
                self.refresh_farm_block(hit.block_pos);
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
            item::RATION => {
                if !mode.creative() && (self.homestead.health < MAX_HEALTH || self.stamina < MAX_STAMINA)
                    && self.hotbar.spend(item::RATION, 1)
                {
                    self.homestead.health = (self.homestead.health + 6.0).min(MAX_HEALTH);
                    self.stamina = (self.stamina + 22.0).min(MAX_STAMINA);
                    self.hand_swing = 0.26;
                    self.audio.play(AudioCue::Eat);
                }
                true
            }
            _ => false,
        }
    }

    fn refresh_farm_block(&mut self, p: IVec3) {
        for coord in SectionCoord::mesh_dependents(p) {
            self.streamer.request_rebuild(coord);
        }
    }

    fn update_adventure(&mut self, dt: f64, guarding: bool) {
        self.crop_seconds += dt as f32;
        if self.crop_seconds >= 1.0 {
            let rain = self.weather.sample().precipitation > 0.30;
            for changed in self.homestead.grow(&self.world, self.player_pos, self.crop_seconds, rain) {
                self.refresh_farm_block(changed);
            }
            self.crop_seconds = 0.0;
        }
        let feet = self.player_pos - DVec3::new(0.0, self.collision_cfg.eye_height, 0.0);
        let survival = !self.active_meta.mode.creative();
        if survival && self.damage_cooldown <= 0.0 {
            let hazard = self.world.get_block(feet.x.floor() as i32, feet.y.floor() as i32, feet.z.floor() as i32, false);
            let threat = self.entities.hostile_in_reach(feet);
            if is_lava(hazard) || threat.is_some() {
                let blocked = guarding && threat.is_some_and(|p| {
                    (p - feet).normalized().dot(camera_basis(self.yaw, 0.0).forward) > 0.12
                });
                self.homestead.health -= if blocked { 0.5 } else { 3.0 };
                if let Some(source) = threat {
                    let away = DVec3::new(feet.x - source.x, 0.0, feet.z - source.z).normalized();
                    self.stagger = away * if blocked { 1.2 } else { 6.0 };
                }
                self.damage_cooldown = 0.90;
                self.audio.play(if blocked { AudioCue::Parry } else { AudioCue::Hurt });
            }
        }
        let void_y = if self.dimension == DimensionId::AetherIsles { 30.0 } else { -88.0 };
        if (survival && self.homestead.health <= 0.0) || self.player_pos.y < void_y {
            let drop_position = feet + DVec3::new(0.0, 0.55, 0.0);
            if survival && feet.y >= void_y && self.dropped_items.room_for(self.dimension, drop_position, self.hotbar.contents(), 1.6) {
                for (index, stack) in self.hotbar.take_contents().into_iter().enumerate() {
                    let angle = index as f64 * 2.39996;
                    self.dropped_items.spawn(self.dimension, drop_position,
                        stack, DVec3::new(angle.cos() * 2.1, 2.2, angle.sin() * 2.1), 1.6);
                }
            }
            let spawn = find_dimension_spawn(self.world.seed(), self.world.preset(), self.dimension);
            self.player_pos = self.world.ensure_safe_spawn_position(&self.blocks, spawn.position,
                self.collision_cfg.eye_height, true);
            self.movement.vertical_velocity = 0.0;
            self.stagger = DVec3::default();
            self.homestead.health = MAX_HEALTH;
            self.stamina = MAX_STAMINA;
            self.sprint_exhausted = false;
            self.damage_cooldown = 2.0;
            self.ui_state.show_toast("이 차원의 시작 지점에서 다시 일어났어.");
        }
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
                    // Still allow Esc/F10/F11/F3 through
                    if !matches!(event, WindowEvent::KeyboardInput { .. } | WindowEvent::CloseRequested | WindowEvent::Resized(_)) {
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
    let spawn = find_dimension_spawn(meta.seed, meta.preset, dimension);
    let spawn_xz = (spawn.position.x.floor() as i32, spawn.position.z.floor() as i32);
    let landmarks = if dimension == DimensionId::Overworld {
        Some(LandmarkManifest::generate(
            meta.seed,
            meta.preset,
            IVec3::new(spawn_xz.0, spawn.position.y.floor() as i32, spawn_xz.1),
        ))
    } else {
        None
    };
    let structures = Some(Arc::new(StructureManifest::generate_with_yaw(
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
    ));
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
    let (mut homestead, mut dropped_items) = session.map(|s| (s.homestead, s.dropped_items)).unwrap_or_default();
    homestead.sanitize();
    dropped_items.sanitize();
    homestead.import_legacy_pack(&mut hotbar);
    hotbar.sanitize(meta.mode);
    if dimension == DimensionId::Overworld {
        entities.restore_livestock(&homestead.livestock);
    }

    (
        dimension, world, streamer, pos, yaw, pitch, movement, hotbar, clock, weather, journal,
        entities, homestead, dropped_items,
    )
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut verify_dir: Option<PathBuf> = None;
    while let Some(arg) = args.next() {
        if arg == "--verify-screenshots" {
            if let Some(dir) = args.next() {
                verify_dir = Some(PathBuf::from(dir));
            }
        }
    }

    let event_loop = EventLoop::new().expect("failed to create winit event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = AppRuntime::new(verify_dir);
    event_loop.run_app(&mut app).expect("event loop error");
}
