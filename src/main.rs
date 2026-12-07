#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use glam::Vec3;
use koa_voxel::app::input::{Action, ControlsConfig, InputState};
use koa_voxel::app::settings::{app_data_root, CloudStyle, Settings};
use koa_voxel::app::state::ScreenState;
use koa_voxel::app::world_catalog::{
    derive_seed, list_worlds, load_journal, load_session, save_journal, save_session,
    save_world_meta, worlds_root, SessionSave, WorldMeta,
};
use koa_voxel::audio::AudioEngine;
use koa_voxel::game::clock::{world_daylight_from_ticks, world_sun_direction_from_ticks, WorldClock};
use koa_voxel::game::commands::{execute_chat_input, CommandContext, GameRules};
use koa_voxel::game::entities::{EntityManager, EntityVertex};
use koa_voxel::game::photo::{next_photo_path, save_rgba_png, PhotoModeState};
use koa_voxel::game::player::{
    camera_basis, move_player_in_world_with_sneak, player_overlaps_block, HotbarState,
    MovementMode, PlayerCollisionConfig, PlayerMovementState,
};
use koa_voxel::game::weather::WeatherController;
use koa_voxel::render::atmosphere::generate_voxel_clouds;
use koa_voxel::render::renderer::Renderer;
use koa_voxel::render::ui::{build_ui, configure_korean_fonts, UiCommand, UiState};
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
use koa_voxel::world::types::{DVec3, IVec3, SectionCoord, SECTION_SIZE_I32};
use koa_voxel::world::world::{RaycastMode, World};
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
    entities: EntityManager,
    entity_verts: Vec<EntityVertex>,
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
                last_played_secs: now_secs(),
            };
            let _ = save_world_meta(&app_root, &meta);
            worlds.push(meta.clone());
            meta
        };

        let world_dir = worlds_root(&app_root).join(&active_meta.id);
        let (dimension, world, streamer, player_pos, yaw, pitch, movement, hotbar, clock, weather, journal, entities) =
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
            entities,
            entity_verts: Vec::new(),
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

    fn save_all(&mut self) {
        if self.verify.is_some() {
            return;
        }
        let world_dir = worlds_root(&self.app_root).join(&self.active_meta.id);
        let _ = self.streamer.flush_all_dirty_sync(&self.world);
        let session = SessionSave {
            pos: [self.player_pos.x, self.player_pos.y, self.player_pos.z],
            yaw: self.yaw,
            pitch: self.pitch,
            ticks: self.clock.ticks(),
            movement_mode: self.movement.mode,
            hotbar: self.hotbar.clone(),
            weather: self.weather.state().clone(),
            dimension: self.dimension,
        };
        let _ = save_session(&world_dir, &session);
        let _ = save_journal(&world_dir, &self.journal);
        self.active_meta.last_played_secs = now_secs();
        let _ = save_world_meta(&self.app_root, &self.active_meta);
        let _ = self.settings.save(&self.settings_path);
        let _ = self.controls.save(&self.controls_path);
    }

    fn switch_world(&mut self, meta: WorldMeta) {
        self.save_all();
        self.active_meta = meta;
        let world_dir = worlds_root(&self.app_root).join(&self.active_meta.id);
        let (dim, world, streamer, pos, yaw, pitch, movement, hotbar, clock, weather, journal, entities) =
            open_world_instance(&self.active_meta, &world_dir, &self.blocks, false);
        self.dimension = dim;
        self.world = world;
        self.streamer = streamer;
        self.fluids.clear();
        self.random_ticker = RandomTicker::new();
        self.custom_spawn = None;
        self.entities = entities;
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
        if self.verify.is_none() {
            let _ = self.streamer.flush_all_dirty_sync(&self.world);
        }
        let world_dir = worlds_root(&self.app_root).join(&self.active_meta.id);
        let (world, streamer, spawn) = build_world_for_dimension(
            &self.active_meta,
            &world_dir,
            &self.blocks,
            target,
            self.verify.is_some(),
        );
        let prefer_ground = target != DimensionId::Overworld;
        let safe_pos = world.ensure_safe_spawn_position(
            &self.blocks,
            spawn.position,
            self.collision_cfg.eye_height,
            prefer_ground,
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
        self.last_cloud_gen_time = -100.0;
        self.entities = EntityManager::new(
            self.active_meta.seed ^ (target as u64).wrapping_mul(0x9e3779b9),
        );
        self.entities
            .ensure_initial_population(self.player_pos, &self.world, &self.blocks);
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
                        let eye_hint = DVec3::new(vc.x as f64 + 19.0, vc.y as f64 + 9.0, vc.z as f64 + 18.0);
                        self.player_pos = self.world.ensure_safe_spawn_position(
                            &self.blocks,
                            eye_hint,
                            self.collision_cfg.eye_height,
                            false,
                        );
                        let dx = vc.x as f64 + 0.5 - self.player_pos.x;
                        let dz = vc.z as f64 + 0.5 - self.player_pos.z;
                        let dy = vc.y as f64 + 2.5 - self.player_pos.y;
                        self.yaw = dz.atan2(dx);
                        self.pitch = (dy / (dx * dx + dz * dz).sqrt().max(1.0))
                            .atan()
                            .clamp(-0.5, 0.25);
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
        self.portal_cooldown = (self.portal_cooldown - dt as f32).max(0.0);
        self.attack_cooldown = (self.attack_cooldown - dt).max(0.0);
        if !self.screen.pauses_world_sim() {
            self.sky_seconds += dt;
            if self.gamerules.do_daylight_cycle {
                self.clock.update(dt);
            }
            self.weather.update(dt, !self.gamerules.do_weather_cycle);

            if playing_input && self.input.action_pressed(&self.controls, Action::ToggleTimePause) {
                self.clock.paused = !self.clock.paused;
            }
            if playing_input && self.input.action_pressed(&self.controls, Action::StepTimeBack) {
                self.clock.step_ticks(-1000.0);
            }
            if playing_input && self.input.action_pressed(&self.controls, Action::StepTimeForward) {
                self.clock.step_ticks(1000.0);
            }
            if playing_input && self.input.action_pressed(&self.controls, Action::CycleTimePreset) {
                self.clock.cycle_preset();
            }
            if playing_input && self.input.action_pressed(&self.controls, Action::CycleWeather) {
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
            self.movement.update_space_tap(dt, up_held, up_pressed);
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
            let is_fast = sprint_held || self.movement.fast_forward;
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
                        if up_held && self.movement.grounded {
                            self.movement.try_jump();
                        }
                        self.movement.apply_gravity(dt * self.dimension.gravity_scale());
                    }
                    disp.y = self.movement.vertical_velocity * dt;
                }
            }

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
            self.movement.resolve_vertical_collision(col_res.hit_y, disp.y);
            let horiz_step = ((self.player_pos.x - prev_pos.x).powi(2)
                + (self.player_pos.z - prev_pos.z).powi(2))
            .sqrt();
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
                if self.footstep_accum >= 2.1 {
                    self.footstep_accum = 0.0;
                    let ground_blk = self.world.get_block(
                        self.player_pos.x.floor() as i32,
                        (self.player_pos.y - self.collision_cfg.eye_height - 0.15).floor() as i32,
                        self.player_pos.z.floor() as i32,
                        false,
                    );
                    let soft = matches!(
                        ground_blk,
                        block_id::GRASS
                            | block_id::SAVANNA_GRASS
                            | block_id::DIRT
                            | block_id::SAND
                            | block_id::SNOW
                            | block_id::MOSS_BLOCK
                    );
                    self.audio.play_footstep(soft);
                }
            } else {
                self.footstep_accum = 0.0;
            }

            let biome = self
                .world
                .generator()
                .biome_at(self.player_pos.x.floor() as i32, self.player_pos.z.floor() as i32);
            let newly_discovered = self.journal.record_biome(biome);
            if self.verify.is_none() && self.last_biome != Some(biome) && (self.last_biome.is_some() || newly_discovered) {
                self.ui_state.show_biome_banner(biome.name_ko(), biome.name_en());
            }
            self.last_biome = Some(biome);

            // Walk-through glowing dimension portals
            if self.verify.is_none() && self.portal_cooldown <= 0.0 {
                let px_i = self.player_pos.x.floor() as i32;
                let pz_i = self.player_pos.z.floor() as i32;
                let feet_y = (self.player_pos.y - self.collision_cfg.eye_height + 0.3).floor() as i32;
                let torso_y = (self.player_pos.y - 0.3).floor() as i32;
                let mut portal_hit = None;
                for py in [feet_y, torso_y] {
                    let b = self.world.get_block(px_i, py, pz_i, false);
                    if b == block_id::RIFT_PORTAL {
                        portal_hit = Some(if self.dimension == DimensionId::EmberDepths {
                            DimensionId::Overworld
                        } else {
                            DimensionId::EmberDepths
                        });
                        break;
                    } else if b == block_id::AETHER_PORTAL {
                        portal_hit = Some(if self.dimension == DimensionId::AetherIsles {
                            DimensionId::Overworld
                        } else {
                            DimensionId::AetherIsles
                        });
                        break;
                    }
                }
                if let Some(target_dim) = portal_hit {
                    self.switch_dimension(target_dim);
                }
            }

            // Update living world entities, flowing fluids & random ticks
            self.entities.update_with_spawning(
                dt,
                self.player_pos,
                &self.world,
                &self.blocks,
                self.gamerules.do_mob_spawning,
            );
            if self.gamerules.do_fluid_flow {
                let fluid_touched = self.fluids.step(dt as f32, &self.world, &self.blocks);
                if !fluid_touched.is_empty() {
                    if let Some(r) = &mut self.renderer {
                        for c in fluid_touched {
                            let mesh = WorldStreamer::build_sync(&self.world, &self.blocks, c);
                            r.upload_chunk_mesh(mesh, self.sky_seconds as f32, true);
                        }
                    }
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
                if !rt_touched.is_empty() {
                    if let Some(r) = &mut self.renderer {
                        for c in rt_touched.into_iter().take(4) {
                            let mesh = WorldStreamer::build_sync(&self.world, &self.blocks, c);
                            r.upload_chunk_mesh(mesh, self.sky_seconds as f32, true);
                        }
                    }
                }
            }

            // Raycast block + entity target
            let sel = self.hotbar.selected_block();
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

            if entity_is_target {
                let eh = entity_hit.unwrap();
                targeted_block = None;
                target_entity_hud_owned = Some((eh.kind.name_ko().to_string(), eh.hp, eh.max_hp));
            } else {
                targeted_block = hit_opt.map(|h| h.block_pos);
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

            if playing_input && self.input.cursor_grabbed && entity_is_target && do_break {
                let eh = entity_hit.unwrap();
                if self.attack_cooldown <= 0.0 {
                    self.attack_cooldown = 0.28;
                    if let Some(res) = self.entities.damage_entity(eh.id, 4.0, view_basis.forward) {
                        if res.applied {
                            self.audio.play_entity_hit(res.killed);
                            if res.killed {
                                target_entity_hud_owned = None;
                            } else {
                                target_entity_hud_owned = Some((
                                    res.kind.name_ko().to_string(),
                                    res.remaining_hp,
                                    res.max_hp,
                                ));
                            }
                        }
                    }
                }
            } else if playing_input
                && self.input.cursor_grabbed
                && (do_break || do_place || self.input.middle_pressed)
            {
                if let Some(hit) = hit_opt {
                    if self.input.middle_pressed {
                        self.hotbar.pick(hit.block);
                        self.audio.play_ui_click();
                    } else if do_break && hit.block != block_id::BEDROCK && !is_fluid(hit.block) {
                        self.break_repeat_timer = 0.18;
                        let replacement = if hit.block == block_id::KELP {
                            let has_water_adj = [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (0, 1, 0)]
                                .iter()
                                .any(|&(dx, dy, dz)| {
                                    is_water_or_waterlogged(self.world.get_block(
                                        hit.block_pos.x + dx,
                                        hit.block_pos.y + dy,
                                        hit.block_pos.z + dz,
                                        false,
                                    ))
                                });
                            if has_water_adj {
                                block_id::WATER
                            } else {
                                block_id::AIR
                            }
                        } else {
                            block_id::AIR
                        };
                        if let Some(coord) = self.world.set_block(
                            hit.block_pos.x,
                            hit.block_pos.y,
                            hit.block_pos.z,
                            replacement,
                        ) {
                            self.rebuild_edited_neighborhood(coord, hit.block_pos);
                            self.fluids.notify_neighbors(hit.block_pos, &self.world);
                            for (cpos, ccoord) in self.world.cascade_unsupported_around(hit.block_pos) {
                                self.rebuild_edited_neighborhood(ccoord, cpos);
                                self.fluids.notify_neighbors(cpos, &self.world);
                            }
                            self.journal.blocks_broken += 1;
                            self.audio.play_block_break();
                        }
                    } else if do_place {
                        self.place_repeat_timer = 0.20;
                        if sel == block_id::BUCKET_EMPTY {
                            if is_water_source(hit.block) || is_lava_source(hit.block) {
                                let scooped_water = is_water_source(hit.block);
                                if let Some(coord) = self.world.set_block(
                                    hit.block_pos.x,
                                    hit.block_pos.y,
                                    hit.block_pos.z,
                                    block_id::AIR,
                                ) {
                                    self.rebuild_edited_neighborhood(coord, hit.block_pos);
                                    self.fluids.notify_neighbors(hit.block_pos, &self.world);
                                    for (cpos, ccoord) in self.world.cascade_unsupported_around(hit.block_pos) {
                                        self.rebuild_edited_neighborhood(ccoord, cpos);
                                        self.fluids.notify_neighbors(cpos, &self.world);
                                    }
                                    self.audio.play_block_break();
                                    self.ui_state.show_toast(if scooped_water {
                                        "💧 물 한 양동이를 퍼냈습니다"
                                    } else {
                                        "🔥 용암 한 양동이를 퍼냈습니다"
                                    });
                                }
                            }
                        } else if sel == block_id::BUCKET_WATER || sel == block_id::BUCKET_LAVA {
                            let place_pos = hit.previous_pos;
                            let target_cur = self.world.get_block(place_pos.x, place_pos.y, place_pos.z, false);
                            if !self.blocks.get(target_cur).collidable {
                                let src = if sel == block_id::BUCKET_WATER {
                                    block_id::WATER
                                } else {
                                    block_id::LAVA
                                };
                                if let Some(coord) =
                                    self.world.set_block(place_pos.x, place_pos.y, place_pos.z, src)
                                {
                                    self.rebuild_edited_neighborhood(coord, place_pos);
                                    self.fluids.notify_neighbors(place_pos, &self.world);
                                    self.journal.blocks_placed += 1;
                                    self.audio.play_block_place();
                                }
                            }
                        } else if !is_bucket(sel) {
                            let place_pos = if is_replaceable_flora(hit.block) && !is_flora(sel) {
                                hit.block_pos
                            } else {
                                hit.previous_pos
                            };
                            let overlaps = self.blocks.get(sel).collidable
                                && player_overlaps_block(self.player_pos, place_pos, &self.collision_cfg);
                            if needs_support(sel) && !self.world.has_valid_support_at(place_pos, sel) {
                                self.ui_state.show_toast("이 위치에는 심을 수 없습니다");
                            } else if !overlaps {
                                if let Some(coord) =
                                    self.world.set_block(place_pos.x, place_pos.y, place_pos.z, sel)
                                {
                                    self.rebuild_edited_neighborhood(coord, place_pos);
                                    self.fluids.notify_neighbors(place_pos, &self.world);
                                    for (cpos, ccoord) in self.world.cascade_unsupported_around(place_pos) {
                                        self.rebuild_edited_neighborhood(ccoord, cpos);
                                        self.fluids.notify_neighbors(cpos, &self.world);
                                    }
                                    self.journal.blocks_placed += 1;
                                    self.audio.play_block_place();
                                }
                            }
                        }
                    }
                }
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
            for res in self.streamer.poll_meshes(max_uploads) {
                r.upload_chunk_mesh(res.mesh, self.sky_seconds as f32, false);
            }
            r.retain_chunks(self.streamer.retain_set());
            self.world
                .unload_clean_sections_except(self.streamer.retain_set(), 32);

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

        // Autosave dirty sections & session every 10 seconds
        if self.verify.is_none() && self.last_autosave.elapsed() > Duration::from_secs(10) {
            self.last_autosave = Instant::now();
            self.streamer.enqueue_dirty_saves(&self.world, 16);
            self.streamer.drain_save_acks();
        }

        let verify_shot_name = self.handle_verify_step();

        let active_ticks = if self.screen == ScreenState::PhotoMode {
            self.photo.time_override.unwrap_or_else(|| self.clock.ticks())
        } else {
            self.clock.ticks()
        };
        let weather_sample = self.weather.sample();
        let daylight = world_daylight_from_ticks(active_ticks);
        self.audio.update(
            self.settings.master_volume,
            self.settings.music_volume,
            self.settings.ambient_volume,
            self.settings.sfx_volume,
            weather_sample.precipitation,
            daylight,
        );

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
        let biome = self
            .world
            .generator()
            .biome_at(active_pos.x.floor() as i32, active_pos.z.floor() as i32);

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
                    biome as u8 as u32,
                    &self.entity_verts,
                    &self.entity_indices,
                    targeted_block,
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
                                        biome: biome.name_en().into(),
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
                self.save_all();
                self.screen = ScreenState::Title;
                self.sync_cursor_grab();
            }
            UiCommand::SaveAndQuit => {
                self.save_all();
                event_loop.exit();
            }
            UiCommand::SwitchWorld(id) => {
                if let Some(meta) = self.worlds.iter().find(|w| w.id == id).cloned() {
                    self.switch_world(meta);
                }
            }
            UiCommand::SwitchDimension(dim) => {
                self.switch_dimension(dim);
                self.screen = ScreenState::Playing;
                self.sync_cursor_grab();
            }
            UiCommand::CreateWorld { name, seed, preset } => {
                let s = derive_seed(&seed);
                let id = format!("world-{}", now_secs());
                let meta = WorldMeta {
                    id,
                    name: if name.trim().is_empty() { "새 월드".into() } else { name.trim().to_string() },
                    seed: s,
                    preset,
                    last_played_secs: now_secs(),
                };
                let _ = save_world_meta(&self.app_root, &meta);
                self.switch_world(meta);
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
                        custom_spawn: &mut self.custom_spawn,
                        blocks: &self.blocks,
                        eye_height: self.collision_cfg.eye_height,
                    };
                    execute_chat_input(&mut self.ui_state.chat, &line, &mut ctx)
                };
                for p in outcome.notify_positions {
                    self.fluids.notify_neighbors(p, &self.world);
                }
                if let Some(r) = &mut self.renderer {
                    for c in outcome.touched_coords {
                        let mesh = WorldStreamer::build_sync(&self.world, &self.blocks, c);
                        r.upload_chunk_mesh(mesh, self.sky_seconds as f32, true);
                    }
                }
                if let Some(target_dim) = outcome.switch_dimension {
                    self.switch_dimension(target_dim);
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
        let mut to_rebuild = vec![center_coord];
        let lx = block_pos.x.rem_euclid(SECTION_SIZE_I32);
        let ly = block_pos.y.rem_euclid(SECTION_SIZE_I32);
        let lz = block_pos.z.rem_euclid(SECTION_SIZE_I32);
        if lx == 0 { to_rebuild.push(SectionCoord::new(center_coord.x - 1, center_coord.y, center_coord.z)); }
        if lx == SECTION_SIZE_I32 - 1 { to_rebuild.push(SectionCoord::new(center_coord.x + 1, center_coord.y, center_coord.z)); }
        if ly == 0 { to_rebuild.push(SectionCoord::new(center_coord.x, center_coord.y - 1, center_coord.z)); }
        if ly == SECTION_SIZE_I32 - 1 { to_rebuild.push(SectionCoord::new(center_coord.x, center_coord.y + 1, center_coord.z)); }
        if lz == 0 { to_rebuild.push(SectionCoord::new(center_coord.x, center_coord.y, center_coord.z - 1)); }
        if lz == SECTION_SIZE_I32 - 1 { to_rebuild.push(SectionCoord::new(center_coord.x, center_coord.y, center_coord.z + 1)); }

        if let Some(r) = &mut self.renderer {
            for c in to_rebuild {
                let mesh = WorldStreamer::build_sync(&self.world, &self.blocks, c);
                r.upload_chunk_mesh(mesh, self.sky_seconds as f32, true);
            }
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
                self.save_all();
                event_loop.exit();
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
) {
    let session = if skip_storage { None } else { load_session(world_dir) };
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
            HotbarState::default(),
            1800.0,
            None,
        )
    };
    hotbar.sanitize();

    let eye_height = PlayerCollisionConfig::default().eye_height;
    let prefer_ground = session.is_none();
    let pos = world.ensure_safe_spawn_position(blocks, raw_pos, eye_height, prefer_ground);

    let mut movement = PlayerMovementState::default();
    movement.mode = mode;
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
    journal.unlock_all_creative();

    let mut entities = EntityManager::new(meta.seed ^ (dimension as u64).wrapping_mul(0x9e3779b9));
    entities.ensure_initial_population(pos, &world, blocks);

    (
        dimension, world, streamer, pos, yaw, pitch, movement, hotbar, clock, weather, journal,
        entities,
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
