use crate::world::block::{half_solid, shape_of, BlockRegistry};
use crate::world::types::{DVec3, IVec3, BlockId, SectionCoord, WORLD_MAX_Y, WORLD_MIN_Y};
use crate::world::world::World;
use serde::{Deserialize, Serialize};

pub use crate::game::items::Inventory as HotbarState;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MovementMode {
    Walking,
    Flying,
}

impl MovementMode {
    pub fn label_ko(self) -> &'static str {
        match self {
            MovementMode::Walking => "걷기",
            MovementMode::Flying => "비행",
        }
    }
}

#[derive(Clone, Debug)]
pub struct PlayerMovementState {
    pub mode: MovementMode,
    pub vertical_velocity: f64,
    pub grounded: bool,
    pub fast_forward: bool,
    pub sneaking: bool,
    pub crouch_eye_offset: f64,
    /// How far the drawn eye and body still trail below the feet after stepping up, and its speed.
    pub step_lag: f64,
    step_speed: f64,
    pub fly_vel: DVec3,
    pub bob_phase: f64,
    pub bob_amount: f64,
    pub fov_boost: f32,
    first_tap_armed: bool,
    release_observed: bool,
    first_tap_elapsed: f64,
    forward_was_held: bool,
    space_first_tap_armed: bool,
    space_release_observed: bool,
    space_first_tap_elapsed: f64,
    space_was_held: bool,
}

impl Default for PlayerMovementState {
    fn default() -> Self {
        Self {
            mode: MovementMode::Walking,
            vertical_velocity: 0.0,
            grounded: false,
            fast_forward: false,
            sneaking: false,
            crouch_eye_offset: 0.0,
            step_lag: 0.0,
            step_speed: 0.0,
            fly_vel: DVec3::default(),
            bob_phase: 0.0,
            bob_amount: 0.0,
            fov_boost: 0.0,
            first_tap_armed: false,
            release_observed: false,
            first_tap_elapsed: 0.0,
            forward_was_held: false,
            space_first_tap_armed: false,
            space_release_observed: false,
            space_first_tap_elapsed: 0.0,
            space_was_held: false,
        }
    }
}

impl PlayerMovementState {
    pub const FLY_NORMAL: f64 = 12.5;
    pub const FLY_FAST: f64 = 28.0;
    pub const WALK_NORMAL: f64 = 4.6;
    pub const WALK_FAST: f64 = 7.2;
    pub const WALK_SNEAK: f64 = 1.6;
    pub const WALK_GRAVITY: f64 = -30.0;
    pub const WALK_TERMINAL_FALL: f64 = -50.0;
    pub const WALK_JUMP_SPEED: f64 = 8.9;
    pub const DOUBLE_TAP_WINDOW: f64 = 0.30;

    /// Eases the eye up after steps like a damped spring, so a flight of stairs feels like a ramp.
    pub fn ease_step(&mut self, dt: f64) {
        const PULL: f64 = 22.0;
        let a = self.step_speed + PULL * self.step_lag;
        let k = (-PULL * dt).exp();
        self.step_lag = (self.step_lag + a * dt) * k;
        self.step_speed = (self.step_speed - PULL * a * dt) * k;
    }

    /// The feet rose by `rise` at once; the eye stays where it was for now.
    pub fn absorb_step(&mut self, rise: f64) {
        self.step_lag = (self.step_lag - rise).max(-1.1);
    }

    /// Offset of the drawn eye from the standing one: crouching and steps still being climbed.
    pub fn eye_shift(&self) -> f64 {
        self.crouch_eye_offset + self.step_lag
    }

    pub fn toggle_mode(&mut self) {
        self.mode = match self.mode {
            MovementMode::Flying => MovementMode::Walking,
            MovementMode::Walking => MovementMode::Flying,
        };
        self.vertical_velocity = 0.0;
        self.grounded = false;
        self.fly_vel = DVec3::default();
    }

    pub fn update_space_tap(&mut self, dt: f64, held: bool, pressed: bool) -> bool {
        if self.space_first_tap_armed {
            self.space_first_tap_elapsed += dt.max(0.0);
            if self.space_first_tap_elapsed > Self::DOUBLE_TAP_WINDOW {
                self.space_first_tap_armed = false;
                self.space_release_observed = false;
                self.space_first_tap_elapsed = 0.0;
            }
        }
        if self.space_was_held && !held && self.space_first_tap_armed {
            self.space_release_observed = true;
        }
        let mut toggled = false;
        if pressed && held && !self.space_was_held {
            if self.space_first_tap_armed && self.space_release_observed {
                self.toggle_mode();
                self.space_first_tap_armed = false;
                self.space_release_observed = false;
                self.space_first_tap_elapsed = 0.0;
                toggled = true;
            } else {
                self.space_first_tap_armed = true;
                self.space_release_observed = false;
                self.space_first_tap_elapsed = 0.0;
            }
        }
        self.space_was_held = held;
        toggled
    }

    pub fn update_fluid_physics(
        &mut self,
        dt: f64,
        in_water: bool,
        in_lava: bool,
        space_held: bool,
        shift_held: bool,
    ) {
        if self.mode != MovementMode::Walking || (!in_water && !in_lava) {
            return;
        }
        if space_held {
            let swim_up = if in_lava { 3.2 } else { 4.8 };
            self.vertical_velocity = self.vertical_velocity.max(swim_up);
        } else if shift_held {
            self.vertical_velocity = -3.8;
        } else {
            let sink_g = if in_lava { -5.0 } else { -3.5 };
            self.vertical_velocity = (self.vertical_velocity + sink_g * dt).clamp(-2.8, 4.8);
        }
    }

    pub fn update_forward_tap(&mut self, dt: f64, held: bool, pressed: bool) {
        if self.first_tap_armed {
            self.first_tap_elapsed += dt.max(0.0);
            if self.first_tap_elapsed > Self::DOUBLE_TAP_WINDOW {
                self.first_tap_armed = false;
                self.release_observed = false;
                self.first_tap_elapsed = 0.0;
            }
        }
        if self.forward_was_held && !held {
            if self.first_tap_armed {
                self.release_observed = true;
            }
            self.fast_forward = false;
        }
        if pressed && held && !self.forward_was_held {
            if self.first_tap_armed && self.release_observed {
                self.fast_forward = true;
                self.first_tap_armed = false;
                self.release_observed = false;
                self.first_tap_elapsed = 0.0;
            } else {
                self.first_tap_armed = true;
                self.release_observed = false;
                self.first_tap_elapsed = 0.0;
                self.fast_forward = false;
            }
        }
        if !held {
            self.fast_forward = false;
        }
        self.forward_was_held = held;
    }

    pub fn apply_gravity(&mut self, dt: f64) {
        if self.mode == MovementMode::Walking {
            self.vertical_velocity =
                (self.vertical_velocity + Self::WALK_GRAVITY * dt.max(0.0)).max(Self::WALK_TERMINAL_FALL);
        }
    }

    pub fn try_jump(&mut self) -> bool {
        if self.mode == MovementMode::Walking && self.grounded {
            self.vertical_velocity = Self::WALK_JUMP_SPEED;
            self.grounded = false;
            true
        } else {
            false
        }
    }

    pub fn resolve_vertical_collision(&mut self, hit_y: bool, requested_dy: f64) {
        if !requested_dy.is_finite() {
            return;
        }
        if self.mode == MovementMode::Flying {
            if requested_dy < 0.0 && hit_y {
                // Authentic Minecraft Creative auto-land when descending onto ground
                self.mode = MovementMode::Walking;
                self.grounded = true;
                self.vertical_velocity = 0.0;
                self.fly_vel = DVec3::default();
            }
            return;
        }
        if requested_dy < 0.0 {
            self.grounded = hit_y;
        } else if requested_dy > 0.0 && hit_y {
            self.grounded = false;
        }
        if hit_y {
            self.vertical_velocity = 0.0;
        }
    }
}

/// First-person view or one of the two orbiting third-person views (`F5`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CameraView {
    #[default]
    FirstPerson,
    ThirdPersonBack,
    ThirdPersonFront,
}

impl CameraView {
    pub const fn next(self) -> Self {
        match self {
            Self::FirstPerson => Self::ThirdPersonBack,
            Self::ThirdPersonBack => Self::ThirdPersonFront,
            Self::ThirdPersonFront => Self::FirstPerson,
        }
    }
    pub const fn label_ko(self) -> &'static str {
        match self {
            Self::FirstPerson => "1인칭 시점",
            Self::ThirdPersonBack => "3인칭 시점 (뒤)",
            Self::ThirdPersonFront => "3인칭 시점 (앞)",
        }
    }
    pub const fn is_first_person(self) -> bool {
        matches!(self, Self::FirstPerson)
    }
}

/// Distance the third-person camera keeps from the eye when nothing blocks it.
pub const THIRD_PERSON_DISTANCE: f64 = 4.2;

/// Places the camera for `view`. `blocked_at` returns how far along a ray from the eye
/// the first solid block lies, so the camera never ends up inside terrain.
pub fn third_person_camera(
    view: CameraView,
    eye: DVec3,
    yaw: f64,
    pitch: f64,
    blocked_at: impl FnOnce(DVec3, DVec3, f64) -> Option<f64>,
) -> (DVec3, f64, f64) {
    let forward = camera_basis(yaw, pitch).forward;
    let (dir, cam_yaw, cam_pitch) = match view {
        CameraView::FirstPerson => return (eye, yaw, pitch),
        CameraView::ThirdPersonBack => (forward * -1.0, yaw, pitch),
        CameraView::ThirdPersonFront => (forward, yaw + std::f64::consts::PI, -pitch),
    };
    let reach = blocked_at(eye, dir, THIRD_PERSON_DISTANCE + 0.3)
        .map_or(THIRD_PERSON_DISTANCE, |hit| (hit - 0.3).clamp(0.2, THIRD_PERSON_DISTANCE));
    (eye + dir * reach, cam_yaw, cam_pitch)
}

#[derive(Clone, Copy, Debug)]
pub struct CameraBasis {
    pub forward: DVec3,
    pub right: DVec3,
    pub up: DVec3,
}

pub fn camera_basis(yaw: f64, pitch: f64) -> CameraBasis {
    let cp = pitch.cos();
    let f = DVec3::new(yaw.cos() * cp, pitch.sin(), yaw.sin() * cp).normalized();
    let right = DVec3::new(-f.z, 0.0, f.x).normalized();
    let up = right.cross(f).normalized();
    CameraBasis {
        forward: f,
        right,
        up,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollisionCell {
    Empty,
    Solid,
    /// Slab or stair state: only some of its half-block cells are solid.
    Partial(BlockId),
    Unloaded,
}

#[derive(Clone, Copy, Debug)]
pub struct PlayerCollisionConfig {
    pub half_width: f64,
    pub height: f64,
    pub eye_height: f64,
    pub max_substep_distance: f64,
    pub skin_width: f64,
    pub max_substeps: usize,
    pub solid_unloaded: bool,
}

impl Default for PlayerCollisionConfig {
    fn default() -> Self {
        Self {
            half_width: 0.3,
            height: 1.8,
            eye_height: 1.62,
            max_substep_distance: 0.2,
            skin_width: 0.001,
            max_substeps: 32,
            solid_unloaded: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PlayerCollisionResult {
    pub eye_position: DVec3,
    pub hit_x: bool,
    pub hit_y: bool,
    pub hit_z: bool,
    pub touched_unloaded: bool,
    /// Height gained by walking up a slab or stair.
    pub stepped: f64,
}

#[derive(Clone, Copy)]
struct Aabb {
    min: DVec3,
    max: DVec3,
}

const EPS: f64 = 1.0e-9;

fn player_aabb(eye: DVec3, cfg: &PlayerCollisionConfig) -> Aabb {
    Aabb {
        min: DVec3::new(eye.x - cfg.half_width, eye.y - cfg.eye_height, eye.z - cfg.half_width),
        max: DVec3::new(
            eye.x + cfg.half_width,
            eye.y - cfg.eye_height + cfg.height,
            eye.z + cfg.half_width,
        ),
    }
}

/// Highest ledge a grounded player walks up without jumping.
const STEP_HEIGHT: f64 = 0.5;

// Collision works on a grid of half blocks, the resolution of slabs and stairs.
#[inline]
fn lower_cell(v: f64) -> i32 {
    (v * 2.0 + EPS).floor() as i32
}

#[inline]
fn upper_cell(v: f64) -> i32 {
    (v * 2.0 - EPS).floor() as i32
}

fn cell_blocks<F>(
    query: &F,
    x: i32,
    y: i32,
    z: i32,
    cfg: &PlayerCollisionConfig,
    res: &mut PlayerCollisionResult,
) -> bool
where
    F: Fn(i32, i32, i32) -> CollisionCell,
{
    match query(x >> 1, y >> 1, z >> 1) {
        CollisionCell::Partial(id) => half_solid(id, x & 1, y & 1, z & 1),
        CollisionCell::Unloaded => {
            res.touched_unloaded = true;
            cfg.solid_unloaded
        }
        CollisionCell::Solid => true,
        CollisionCell::Empty => false,
    }
}

fn plane_blocks<F>(
    box_: &Aabb,
    axis: usize,
    plane: i32,
    query: &F,
    cfg: &PlayerCollisionConfig,
    res: &mut PlayerCollisionResult,
) -> bool
where
    F: Fn(i32, i32, i32) -> CollisionCell,
{
    match axis {
        0 => {
            for y in lower_cell(box_.min.y)..=upper_cell(box_.max.y) {
                for z in lower_cell(box_.min.z)..=upper_cell(box_.max.z) {
                    if cell_blocks(query, plane, y, z, cfg, res) {
                        return true;
                    }
                }
            }
            false
        }
        1 => {
            for x in lower_cell(box_.min.x)..=upper_cell(box_.max.x) {
                for z in lower_cell(box_.min.z)..=upper_cell(box_.max.z) {
                    if cell_blocks(query, x, plane, z, cfg, res) {
                        return true;
                    }
                }
            }
            false
        }
        _ => {
            for x in lower_cell(box_.min.x)..=upper_cell(box_.max.x) {
                for y in lower_cell(box_.min.y)..=upper_cell(box_.max.y) {
                    if cell_blocks(query, x, y, plane, cfg, res) {
                        return true;
                    }
                }
            }
            false
        }
    }
}

fn sweep_axis<F>(
    box_: &mut Aabb,
    axis: usize,
    amount: f64,
    query: &F,
    cfg: &PlayerCollisionConfig,
    res: &mut PlayerCollisionResult,
) -> bool
where
    F: Fn(i32, i32, i32) -> CollisionCell,
{
    if amount.abs() <= EPS {
        return false;
    }
    let get = |v: DVec3| match axis {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    };
    let leading = if amount > 0.0 {
        get(box_.max)
    } else {
        get(box_.min)
    };
    let mut allowed = amount;
    let mut blocked = false;

    if amount > 0.0 {
        let first = upper_cell(leading) + 1;
        let last = upper_cell(leading + amount);
        for cell in first..=last {
            if plane_blocks(box_, axis, cell, query, cfg, res) {
                allowed = (cell as f64 * 0.5 - cfg.skin_width - leading).clamp(0.0, amount);
                blocked = true;
                break;
            }
        }
    } else {
        let first = lower_cell(leading) - 1;
        let last = lower_cell(leading + amount);
        for cell in (last..=first).rev() {
            if plane_blocks(box_, axis, cell, query, cfg, res) {
                allowed = ((cell + 1) as f64 * 0.5 + cfg.skin_width - leading).clamp(amount, 0.0);
                blocked = true;
                break;
            }
        }
    }

    match axis {
        0 => {
            box_.min.x += allowed;
            box_.max.x += allowed;
        }
        1 => {
            box_.min.y += allowed;
            box_.max.y += allowed;
        }
        _ => {
            box_.min.z += allowed;
            box_.max.z += allowed;
        }
    }
    blocked
}

pub fn move_player_with_collisions<F>(
    eye_position: DVec3,
    displacement: DVec3,
    query: F,
    cfg: &PlayerCollisionConfig,
) -> PlayerCollisionResult
where
    F: Fn(i32, i32, i32) -> CollisionCell,
{
    let mut res = PlayerCollisionResult {
        eye_position,
        ..Default::default()
    };
    let greatest = displacement
        .x
        .abs()
        .max(displacement.y.abs())
        .max(displacement.z.abs());
    if greatest <= EPS {
        return res;
    }
    let substeps = ((greatest / cfg.max_substep_distance).ceil() as usize)
        .clamp(1, cfg.max_substeps);
    let step = DVec3::new(
        displacement.x / substeps as f64,
        displacement.y / substeps as f64,
        displacement.z / substeps as f64,
    );
    let mut box_ = player_aabb(eye_position, cfg);
    for _ in 0..substeps {
        res.hit_x = sweep_axis(&mut box_, 0, step.x, &query, cfg, &mut res) || res.hit_x;
        res.hit_y = sweep_axis(&mut box_, 1, step.y, &query, cfg, &mut res) || res.hit_y;
        res.hit_z = sweep_axis(&mut box_, 2, step.z, &query, cfg, &mut res) || res.hit_z;
    }
    res.eye_position = DVec3::new(
        (box_.min.x + box_.max.x) * 0.5,
        box_.min.y + cfg.eye_height,
        (box_.min.z + box_.max.z) * 0.5,
    );
    res
}

pub fn move_player_in_world(
    world: &World,
    blocks: &BlockRegistry,
    eye_position: DVec3,
    displacement: DVec3,
    cfg: &PlayerCollisionConfig,
) -> PlayerCollisionResult {
    move_player_in_world_with_sneak(world, blocks, eye_position, displacement, cfg, false)
}

pub fn has_ground_support(
    world: &World,
    blocks: &BlockRegistry,
    eye: DVec3,
    cfg: &PlayerCollisionConfig,
) -> bool {
    let b = player_aabb(eye, cfg);
    let half = |v: f64| (v * 2.0).floor() as i32;
    let check_y = half(b.min.y - 0.12);
    for z in half(b.min.z + 0.04)..=half(b.max.z - 0.04) {
        for x in half(b.min.x + 0.04)..=half(b.max.x - 0.04) {
            let id = world.get_block(x >> 1, check_y >> 1, z >> 1, false);
            if blocks.get(id).collidable && half_solid(id, x & 1, check_y & 1, z & 1) {
                return true;
            }
        }
    }
    false
}

pub fn move_player_in_world_with_sneak(
    world: &World,
    blocks: &BlockRegistry,
    eye_position: DVec3,
    mut displacement: DVec3,
    cfg: &PlayerCollisionConfig,
    sneak_edge_guard: bool,
) -> PlayerCollisionResult {
    if sneak_edge_guard && has_ground_support(world, blocks, eye_position, cfg) {
        let cand_x = DVec3::new(eye_position.x + displacement.x, eye_position.y, eye_position.z);
        if !has_ground_support(world, blocks, cand_x, cfg) {
            displacement.x = 0.0;
        }
        let cand_z = DVec3::new(eye_position.x + displacement.x, eye_position.y, eye_position.z + displacement.z);
        if !has_ground_support(world, blocks, cand_z, cfg) {
            displacement.z = 0.0;
        }
    }
    let query = |x: i32, y: i32, z: i32| {
            if !(WORLD_MIN_Y..=WORLD_MAX_Y).contains(&y) {
                return CollisionCell::Empty;
            }
            let c = SectionCoord::from_world_block(x, y, z);
            if world.revision_of(c).is_none() {
                return CollisionCell::Unloaded;
            }
            let id = world.get_block(x, y, z, false);
            if !blocks.get(id).collidable {
                CollisionCell::Empty
            } else if shape_of(id).is_some() || crate::world::block::is_bed(id) {
                CollisionCell::Partial(id)
            } else {
                CollisionCell::Solid
            }
    };
    let flat = move_player_with_collisions(eye_position, displacement, query, cfg);
    let walking = displacement.y <= 0.0 && (flat.hit_x || flat.hit_z)
        && has_ground_support(world, blocks, eye_position, cfg);
    if !walking {
        return flat;
    }
    // Blocked while standing: try again from half a block higher, then settle back down.
    let up = move_player_with_collisions(eye_position, DVec3::new(0.0, STEP_HEIGHT + 0.01, 0.0), query, cfg);
    let across = move_player_with_collisions(up.eye_position, DVec3::new(displacement.x, 0.0, displacement.z), query, cfg);
    let down = move_player_with_collisions(across.eye_position,
        DVec3::new(0.0, eye_position.y - across.eye_position.y - 0.01, 0.0), query, cfg);
    let gain = |p: DVec3| (p.x - eye_position.x).powi(2) + (p.z - eye_position.z).powi(2);
    if down.hit_y && !up.touched_unloaded && !across.touched_unloaded
        && gain(down.eye_position) > gain(flat.eye_position) + 1.0e-6
    {
        PlayerCollisionResult { eye_position: down.eye_position, hit_x: across.hit_x, hit_y: true, hit_z: across.hit_z, touched_unloaded: false,
            stepped: (down.eye_position.y - eye_position.y).max(0.0) }
    } else {
        flat
    }
}

pub fn player_overlaps_block(
    eye_position: DVec3,
    block: IVec3,
    cfg: &PlayerCollisionConfig,
) -> bool {
    let b = player_aabb(eye_position, cfg);
    let bx0 = block.x as f64;
    let by0 = block.y as f64;
    let bz0 = block.z as f64;
    b.max.x > bx0 + cfg.skin_width
        && b.min.x < bx0 + 1.0 - cfg.skin_width
        && b.max.y > by0 + cfg.skin_width
        && b.min.y < by0 + 1.0 - cfg.skin_width
        && b.max.z > bz0 + cfg.skin_width
        && b.min.z < bz0 + 1.0 - cfg.skin_width
}
