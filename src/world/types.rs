use std::fmt;

pub type BlockId = u16;

pub const SECTION_SIZE: usize = 32;
pub const SECTION_SIZE_I32: i32 = 32;
pub const SECTION_VOLUME: usize = SECTION_SIZE * SECTION_SIZE * SECTION_SIZE;
pub const WORLD_MIN_Y: i32 = -64;
pub const WORLD_MAX_Y: i32 = 319;
pub const WORLD_COORD_LIMIT: f64 = 8_000_000.0;
pub const SEA_LEVEL: i32 = 62;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default, serde::Serialize, serde::Deserialize)]
pub struct IVec3 {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl IVec3 {
    #[inline]
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Default)]
pub struct DVec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl DVec3 {
    #[inline]
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub fn length(self) -> f64 {
        (self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }

    #[inline]
    pub fn normalized(self) -> Self {
        let len = self.length().max(1.0e-12);
        Self {
            x: self.x / len,
            y: self.y / len,
            z: self.z / len,
        }
    }

    #[inline]
    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    #[inline]
    pub fn cross(self, other: Self) -> Self {
        Self {
            x: self.y * other.z - self.z * other.y,
            y: self.z * other.x - self.x * other.z,
            z: self.x * other.y - self.y * other.x,
        }
    }
}

impl std::ops::Add for DVec3 {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl std::ops::Sub for DVec3 {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

impl std::ops::Mul<f64> for DVec3 {
    type Output = Self;
    #[inline]
    fn mul(self, rhs: f64) -> Self {
        Self::new(self.x * rhs, self.y * rhs, self.z * rhs)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct SectionCoord {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl SectionCoord {
    #[inline]
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub const fn from_world_block(wx: i32, wy: i32, wz: i32) -> Self {
        Self {
            x: floor_div(wx, SECTION_SIZE_I32),
            y: floor_div(wy, SECTION_SIZE_I32),
            z: floor_div(wz, SECTION_SIZE_I32),
        }
    }

    /// Meshing reads a one-block border and skylight samples the full section above.
    pub fn mesh_dependents(pos: IVec3) -> impl Iterator<Item = Self> {
        let x0 = floor_div(pos.x.saturating_sub(1), SECTION_SIZE_I32);
        let x1 = floor_div(pos.x.saturating_add(1), SECTION_SIZE_I32);
        let z0 = floor_div(pos.z.saturating_sub(1), SECTION_SIZE_I32);
        let z1 = floor_div(pos.z.saturating_add(1), SECTION_SIZE_I32);
        let y0 = (floor_div(pos.y, SECTION_SIZE_I32) - 1).max(WORLD_MIN_Y / SECTION_SIZE_I32);
        let y1 = floor_div(pos.y.saturating_add(1), SECTION_SIZE_I32).min(WORLD_MAX_Y / SECTION_SIZE_I32);
        (y0..=y1).flat_map(move |y| {
            (z0..=z1).flat_map(move |z| (x0..=x1).map(move |x| Self::new(x, y, z)))
        })
    }
}

impl fmt::Display for SectionCoord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({}, {}, {})", self.x, self.y, self.z)
    }
}

#[inline]
pub const fn floor_div(value: i32, divisor: i32) -> i32 {
    value.div_euclid(divisor)
}

#[inline]
pub const fn pos_mod(value: i32, divisor: i32) -> i32 {
    value.rem_euclid(divisor)
}

#[inline]
pub const fn block_index(x: usize, y: usize, z: usize) -> usize {
    x + SECTION_SIZE * (z + SECTION_SIZE * y)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SectionState {
    Missing = 0,
    Queued = 1,
    Generating = 2,
    CpuReady = 3,
    GpuReady = 4,
    Dirty = 5,
}

#[derive(Clone)]
pub struct Section {
    pub coord: SectionCoord,
    pub blocks: Box<[BlockId; SECTION_VOLUME]>,
    /// Conservative hint for the growth tick. A harvested field can keep this
    /// flag until the next load, but untouched terrain never needs scanning.
    pub(crate) may_have_crops: bool,
    pub state: SectionState,
    pub revision: u64,
}

impl Section {
    pub fn new(coord: SectionCoord) -> Self {
        Self {
            coord,
            blocks: Box::new([0; SECTION_VOLUME]),
            may_have_crops: false,
            state: SectionState::Missing,
            revision: 0,
        }
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize, z: usize) -> BlockId {
        self.blocks[block_index(x, y, z)]
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, z: usize, id: BlockId) {
        self.may_have_crops |= crate::world::block::is_sungrain(id);
        self.blocks[block_index(x, y, z)] = id;
    }
}
