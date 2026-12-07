use crate::world::block::{block_id, is_lava, is_placeable, is_water, BlockRegistry};
use crate::world::types::{BlockId, DVec3, IVec3, SectionCoord, WORLD_MAX_Y, WORLD_MIN_Y};
use crate::world::world::World;
use serde::{Deserialize, Serialize};

pub const HOTBAR_SLOTS: usize = 9;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HotbarState {
    pub slots: [BlockId; HOTBAR_SLOTS],
    pub selected: usize,
}

impl Default for HotbarState {
    fn default() -> Self {
        Self {
            slots: [
                block_id::GRASS,
                block_id::STONE,
                block_id::OAK_PLANKS,
                block_id::LOG,
                block_id::CLEAR_GLASS,
                block_id::BUCKET_EMPTY,
                block_id::BUCKET_WATER,
                block_id::BUCKET_LAVA,
                block_id::AMBER_LANTERN,
            ],
            selected: 0,
        }
    }
}

impl HotbarState {
    pub fn selected_block(&self) -> BlockId {
        self.slots[self.selected.min(HOTBAR_SLOTS - 1)]
    }

    pub fn select(&mut self, slot: usize) {
        if slot < HOTBAR_SLOTS {
            self.selected = slot;
        }
    }

    pub fn scroll(&mut self, offset: i32) {
        let len = HOTBAR_SLOTS as i32;
        self.selected = ((self.selected as i32 + offset).rem_euclid(len)) as usize;
    }

    pub fn assign(&mut self, block: BlockId) -> bool {
        if !is_placeable(block) {
            return false;
        }
        self.slots[self.selected] = block;
        true
    }

    pub fn assign_slot(&mut self, slot: usize, block: BlockId) -> bool {
        if slot >= HOTBAR_SLOTS || !is_placeable(block) {
            return false;
        }
        self.slots[slot] = block;
        self.selected = slot;
        true
    }

    pub fn pick(&mut self, block: BlockId) -> bool {
        let normalized = if is_water(block) {
            block_id::BUCKET_WATER
        } else if is_lava(block) {
            block_id::BUCKET_LAVA
        } else {
            block
        };
        if !is_placeable(normalized) {
            return false;
        }
        if let Some(pos) = self.slots.iter().position(|&b| b == normalized) {
            self.selected = pos;
        } else {
            self.slots[self.selected] = normalized;
        }
        true
    }

    pub fn sanitize(&mut self) {
        for slot in &mut self.slots {
            if is_water(*slot) {
                *slot = block_id::BUCKET_WATER;
            } else if is_lava(*slot) {
                *slot = block_id::BUCKET_LAVA;
            } else if !is_placeable(*slot) {
                *slot = block_id::GRASS;
            }
        }
        self.selected = self.selected.min(HOTBAR_SLOTS - 1);
    }
}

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

#[inline]
fn lower_cell(v: f64) -> i32 {
    (v + EPS).floor() as i32
}

#[inline]
fn upper_cell(v: f64) -> i32 {
    (v - EPS).floor() as i32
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
    match query(x, y, z) {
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
                allowed = (cell as f64 - cfg.skin_width - leading).clamp(0.0, amount);
                blocked = true;
                break;
            }
        }
    } else {
        let first = lower_cell(leading) - 1;
        let last = lower_cell(leading + amount);
        for cell in (last..=first).rev() {
            if plane_blocks(box_, axis, cell, query, cfg, res) {
                allowed = ((cell + 1) as f64 + cfg.skin_width - leading).clamp(amount, 0.0);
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

fn has_ground_support(
    world: &World,
    blocks: &BlockRegistry,
    eye: DVec3,
    cfg: &PlayerCollisionConfig,
) -> bool {
    let b = player_aabb(eye, cfg);
    let check_y = (b.min.y - 0.12).floor() as i32;
    let x0 = (b.min.x + 0.04).floor() as i32;
    let x1 = (b.max.x - 0.04).floor() as i32;
    let z0 = (b.min.z + 0.04).floor() as i32;
    let z1 = (b.max.z - 0.04).floor() as i32;
    for z in z0..=z1 {
        for x in x0..=x1 {
            let id = world.get_block(x, check_y, z, false);
            if blocks.get(id).collidable {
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
    move_player_with_collisions(
        eye_position,
        displacement,
        |x, y, z| {
            if !(WORLD_MIN_Y..=WORLD_MAX_Y).contains(&y) {
                return CollisionCell::Empty;
            }
            let c = SectionCoord::from_world_block(x, y, z);
            if world.revision_of(c).is_none() {
                return CollisionCell::Unloaded;
            }
            let id = world.get_block(x, y, z, false);
            if blocks.get(id).collidable {
                CollisionCell::Solid
            } else {
                CollisionCell::Empty
            }
        },
        cfg,
    )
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
