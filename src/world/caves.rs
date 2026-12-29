//! Walk-in cave systems. A cell owns its entire gallery and the tree clearance
//! around the mouth. Every section evaluates the same world-space cross sections.
use super::block::block_id::*;
use super::dimension::DimensionId;
use super::terrain::{hash64, Biome, CityRule, ColumnChunkData, ColumnSample, TerrainGenerator};
use super::types::{block_index, BlockId, IVec3, Section, SEA_LEVEL, SECTION_SIZE_I32};
use parking_lot::RwLock;
use rustc_hash::FxHashMap;

const CELL: i32 = 128;
const SMALL: i32 = CELL / 2;
pub const HALL: i32 = 54;
pub const MAIN_TRACK: std::ops::RangeInclusive<i32> = -52..=30;
pub const SIDE_TRACK: std::ops::RangeInclusive<i32> = -26..=26;
const DROP: i32 = 22;

#[derive(Default)]
pub(crate) struct CaveMap {
    pub protected: Vec<(IVec3, i32)>,
    hollows: RwLock<FxHashMap<(i32, i32), Option<Cave>>>,
    cells: RwLock<FxHashMap<(i32, i32), Option<Cave>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Cave,
    Mine,
}

impl Kind {
    pub fn parse(name: &str) -> Option<Self> {
        match name.to_lowercase().as_str() {
            "cave" | "동굴" => Some(Self::Cave),
            "mine" | "mineshaft" | "광산" | "폐광" => Some(Self::Mine),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Cave => "동굴 입구",
            Self::Mine => "폐광 입구",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cave {
    /// Air block at the player's feet.
    pub mouth: IVec3,
    pub kind: Kind,
    dx: i32,
    dz: i32,
    seed: u64,
    compact: bool,
}

impl TerrainGenerator {
    /// Large caves and mines keep their old coordinates. Smaller hillside
    /// openings can occupy each of the four quadrants of an unused cell.
    pub fn cave_cell(&self, x: i32, z: i32) -> Option<Cave> {
        if self.dimension() != DimensionId::Overworld {
            return None;
        }
        self.large_site(x, z).or_else(|| self.hollow(x, z))
    }

    pub(crate) fn large_site(&self, x: i32, z: i32) -> Option<Cave> {
        let cell = (x.div_euclid(CELL), z.div_euclid(CELL));
        if let Some(site) = self.caves.cells.read().get(&cell) {
            return *site;
        }
        let site = self.plan_cave(cell.0 * CELL + CELL / 2, cell.1 * CELL + CELL / 2);
        let mut cache = self.caves.cells.write();
        if cache.len() >= 4096 {
            cache.clear();
        }
        cache.insert(cell, site);
        site
    }

    fn plan_cave(&self, x: i32, z: i32) -> Option<Cave> {
        if self.dimension() != DimensionId::Overworld
            || (self.cities() == CityRule::Metropolis
                && super::metro::inside_city(super::metro::CENTER, x, z, 56))
            || super::structures::sites_near(self, x, z, 74)
            || self
                .caves
                .protected
                .iter()
                .any(|(p, r)| (p.x - x).abs() <= r + 56 && (p.z - z).abs() <= r + 56)
            || self.pool_near(x, z, 62)
        {
            return None;
        }
        let seed =
            hash64(self.seed() ^ 0x6c617069_7300a311 ^ ((x as u32 as u64) << 32) ^ z as u32 as u64);
        let kind = if seed % 8 < 3 { Kind::Mine } else { Kind::Cave };
        let mut best = None;
        let mut score = i32::MIN;
        // Prefer a hillside rising into the cell, but also allow sinkholes on plains.
        for i in 0..4 {
            let (dx, dz) = [(1, 0), (0, 1), (-1, 0), (0, -1)][(i + ((seed >> 8) & 3) as usize) & 3];
            let offset = 4 * (((seed >> (12 + 3 * i)) % 5) as i32 - 2);
            let mx = x - 40 * dx - offset * dz;
            let mz = z - 40 * dz + offset * dx;
            let col = self.generated_column(mx, mz);
            let h = col.surface;
            if h < SEA_LEVEL + 5
                || col.overhang_strength > 0.06
                || h > super::types::WORLD_MAX_Y - 12
            {
                continue;
            }
            let cave = Cave {
                mouth: IVec3::new(mx, h + 1, mz),
                dx,
                dz,
                seed,
                compact: false,
                kind,
            };
            let ground = |f, s| {
                let p = cave.at(f, s);
                self.generated_column(p.x, p.z).surface
            };
            let gain = (ground(8, 0) - h).min(10) + (ground(16, 0) - h).min(8);
            if gain <= score
                || ground(-4, 0) < h - 4
                || [-4, 4].iter().any(|&s| ground(0, s) <= SEA_LEVEL + 1)
                || (4..=88).step_by(4).any(|f| {
                    let y = ground(f, 0);
                    y < SEA_LEVEL + 2 || y < cave.floor(f) + if f < 12 { 0 } else { 6 }
                })
                || (-36..=36)
                    .step_by(4)
                    .any(|s| ground(56, s) < (h - 7).max(SEA_LEVEL + 2))
                || [48, 52, 60].into_iter().any(|f| {
                    [-28, -12, 12, 28]
                        .into_iter()
                        .any(|s| ground(f, s) < (h - 12).max(SEA_LEVEL + 2))
                })
            {
                continue;
            }
            best = Some(cave);
            score = gain;
        }
        best
    }

    fn hollow(&self, x: i32, z: i32) -> Option<Cave> {
        let key = (x.div_euclid(SMALL), z.div_euclid(SMALL));
        if let Some(site) = self.caves.hollows.read().get(&key) {
            return *site;
        }
        let site = self.plan_hollow(key.0 * SMALL + 32, key.1 * SMALL + 32);
        let mut cache = self.caves.hollows.write();
        if cache.len() >= 8192 {
            cache.clear();
        }
        cache.insert(key, site);
        site
    }

    fn plan_hollow(&self, x: i32, z: i32) -> Option<Cave> {
        let seed =
            hash64(self.seed() ^ 0xe603da19cb82a541 ^ ((x as u32 as u64) << 32) ^ z as u32 as u64);
        if seed % 5 == 0
            || (self.cities() == CityRule::Metropolis
                && super::metro::inside_city(super::metro::CENTER, x, z, 30))
            || super::structures::sites_near(
                self,
                x,
                z,
                if self.cities() == CityRule::Scattered {
                    54
                } else {
                    30
                },
            )
            || self
                .caves
                .protected
                .iter()
                .any(|(p, r)| (p.x - x).abs() <= r + 30 && (p.z - z).abs() <= r + 30)
            || self.pool_near(x, z, 34)
        {
            return None;
        }
        // Probe the slope toward the interior, including cliffs and dry river banks.
        // The approach need not have room for a whole mine under it.
        let mut best = None;
        let mut score = i32::MIN;
        for i in 0..8 {
            let (dx, dz) = [(1, 0), (0, 1), (-1, 0), (0, -1)][(i + ((seed >> 5) & 3) as usize) & 3];
            let off = 4 * ((seed >> (8 + 3 * i)) % 5) as i32 - 8;
            let reach = if i < 4 { 20 } else { 12 };
            let mx = x - reach * dx - off * dz;
            let mz = z - reach * dz + off * dx;
            let col = self.generated_column(mx, mz);
            if col.surface <= col.water_level + 1 {
                continue;
            }
            let h = self.overworld_surface(mx, mz, col);
            if h <= col.water_level + 1
                || h > super::types::WORLD_MAX_Y - 14
                || (h - col.surface).abs() > 3
            {
                continue;
            }
            let site = Cave {
                mouth: IVec3::new(mx, h + 1, mz),
                kind: Kind::Cave,
                dx,
                dz,
                seed,
                compact: true,
            };
            let ground = |f, s| {
                let p = site.at(f, s);
                self.generated_column(p.x, p.z).surface
            };
            let gain = (ground(8, 0) - h).clamp(-8, 10) + (ground(12, 0) - h).clamp(-8, 8);
            if gain <= score
                || ground(-4, 0) > h + 3
                || [-4, 4].into_iter().any(|s| ground(0, s) <= SEA_LEVEL)
                || (4..=site.length()).step_by(4).any(|f| {
                    let y = ground(f, 0);
                    y <= SEA_LEVEL || y < site.floor(f) + if f < 12 { 0 } else { 4 }
                })
            {
                continue;
            }
            score = gain;
            best = Some(site);
            if gain >= 15 {
                break;
            }
        }
        best
    }

    pub fn locate_cave(&self, origin: IVec3, kind: Kind) -> Option<Cave> {
        self.search_sites(origin, kind, kind == Kind::Cave)
    }

    pub fn locate_large_cave(&self, origin: IVec3) -> Option<Cave> {
        self.search_sites(origin, Kind::Cave, false)
    }

    fn search_sites(&self, origin: IVec3, kind: Kind, small: bool) -> Option<Cave> {
        if self.dimension() != DimensionId::Overworld {
            return None;
        }
        let mut best = None;
        let mut distance = i64::MAX;
        for ring in 0..=10_i32 {
            if distance <= i64::from(ring * CELL).pow(2) {
                break;
            }
            for z in -ring..=ring {
                for x in -ring..=ring {
                    if x.abs().max(z.abs()) != ring {
                        continue;
                    }
                    let cx = origin.x.div_euclid(CELL) * CELL + x * CELL;
                    let cz = origin.z.div_euclid(CELL) * CELL + z * CELL;
                    let site = self.large_site(cx, cz);
                    let mut consider = |cave: Cave| {
                        let d = i64::from(cave.mouth.x - origin.x).pow(2)
                            + i64::from(cave.mouth.z - origin.z).pow(2);
                        if cave.kind == kind && d < distance {
                            distance = d;
                            best = Some(cave);
                        }
                    };
                    if let Some(cave) = site {
                        consider(cave);
                    } else if small {
                        for (u, v) in [(0, 0), (SMALL, 0), (0, SMALL), (SMALL, SMALL)] {
                            if let Some(c) = self.hollow(cx + u, cz + v) {
                                consider(c);
                            }
                        }
                    }
                }
            }
        }
        best
    }
}

impl Cave {
    pub fn yaw(self) -> f64 {
        f64::from(self.dz).atan2(f64::from(self.dx))
    }

    /// Feet along the descent at a given forward and lateral offset.
    pub fn at(self, f: i32, s: i32) -> IVec3 {
        IVec3::new(
            self.mouth.x + f * self.dx - s * self.dz,
            self.floor(f) + 1,
            self.mouth.z + f * self.dz + s * self.dx,
        )
    }

    /// Plank bed, and whether the sleeper is raised by half a block. Both
    /// the terrain writer and the live cart sample this same longitudinal grade.
    pub fn rail_bed(self, cross: bool, offset: i32) -> (IVec3, bool) {
        let (f, s) = if cross {
            (HALL, offset)
        } else {
            (HALL + offset, 0)
        };
        let mut p = self.at(f, s);
        let branch = if self.seed & 128 == 0 { s } else { -s };
        p.y -= 1 + (branch - 13).max(0) / 2;
        let half = if cross {
            branch >= 15 && branch % 2 == 1
        } else {
            (f <= 44 || f >= 66) && f % 2 == 0
        };
        (p, half)
    }

    fn local(self, x: i32, z: i32) -> (i32, i32) {
        let (x, z) = (x - self.mouth.x, z - self.mouth.z);
        (x * self.dx + z * self.dz, z * self.dx - x * self.dz)
    }

    pub fn length(self) -> i32 {
        if self.compact {
            28 + 4 * ((self.seed >> 44) % 4) as i32
        } else {
            88
        }
    }

    fn floor(self, f: i32) -> i32 {
        if self.compact {
            let grade = 3 + ((self.seed >> 36) % 4) as i32;
            return self.mouth.y - 1 - (f.max(0) * grade / 8);
        }
        if self.kind == Kind::Mine {
            return self.mouth.y - 1 - (f.max(0) / 2).min(DROP) - (f - 64).max(0) / 2;
        }
        self.mouth.y - 1 - (f.max(0) / 2).min(DROP) - (f - 64).max(0) * 2 / 3
    }

    pub(crate) fn clears_tree(self, x: i32, z: i32) -> bool {
        let (f, s) = self.local(x, z);
        (-8..=24).contains(&f) && s.abs() <= 10
    }

    fn bend(self, f: i32) -> f64 {
        let phase = (self.seed >> 32) as f64 * std::f64::consts::TAU / u32::MAX as f64;
        if self.kind == Kind::Mine {
            return 0.0;
        }
        if f > 64 {
            let t = f64::from(f - 64);
            (t * 0.2 + phase).sin() * t * 0.33
        } else if f >= 44 {
            0.0
        } else {
            let t = f64::from(f) * std::f64::consts::PI / 44.0;
            t.sin() * (t * 2.0 + phase).sin() * 5.0
        }
    }

    pub(crate) fn carve(self, section: &mut Section, cols: &ColumnChunkData) {
        let (ox, oy, oz) = (
            section.coord.x * SECTION_SIZE_I32,
            section.coord.y * SECTION_SIZE_I32,
            section.coord.z * SECTION_SIZE_I32,
        );
        if oy > self.mouth.y + 16 || oy + SECTION_SIZE_I32 <= self.floor(self.length()) - 1 {
            return;
        }
        for z in 0..SECTION_SIZE_I32 {
            for x in 0..SECTION_SIZE_I32 {
                let (f, s) = self.local(ox + x, oz + z);
                if !(0..=self.length()).contains(&f) || (s.abs() > 12 && !(40..=68).contains(&f)) {
                    continue;
                }
                let col = cols.get(x as usize + 1, z as usize + 1);
                if col.surface <= col.water_level || col.cave_ceiling < super::types::WORLD_MAX_Y {
                    continue;
                }
                let mut put = |y: i32, id: BlockId| {
                    if (0..SECTION_SIZE_I32).contains(&(y - oy)) {
                        section.blocks[block_index(x as usize, (y - oy) as usize, z as usize)] = id;
                    }
                    // The actual overhang may differ from the sampled surface.
                    // Check support even for the first plant in the next section.
                    if (0..SECTION_SIZE_I32).contains(&(y + 1 - oy)) {
                        let above = &mut section.blocks
                            [block_index(x as usize, (y + 1 - oy) as usize, z as usize)];
                        if super::block::is_flora(*above)
                            && !super::block::has_valid_ground_support(*above, id)
                        {
                            *above = AIR;
                        }
                    }
                };
                self.carve_column(f, s, col, &mut put);
            }
        }
    }

    fn carve_column(self, f: i32, s: i32, col: ColumnSample, put: &mut impl FnMut(i32, BlockId)) {
        let surface = col.surface;
        let hash = hash64(self.seed ^ ((f as u64) << 32) ^ s as u32 as u64);
        let chip = (hash % 3) as i32 - 1;
        let mine = self.kind == Kind::Mine;
        let lateral = s.abs();
        let d = (f64::from(s) - self.bend(f)).abs();
        let rib = f64::from(f - HALL);
        let phase = ((self.seed >> 8) & 255) as f64 * 0.025;
        let bulge = (f64::from(f) * 0.38 + phase).sin();
        // Cross-cut through the great hall. One fork descends, the other ends in a lode.
        let sign = if self.seed & 128 == 0 { 1 } else { -1 };
        let branch = s * sign;
        let curve = if mine {
            0.0
        } else {
            (f64::from(s) * 0.22 + phase).sin() * 4.0
        };
        let cross = (rib - curve).abs();
        let hall = (rib / 11.0).powi(2) + (f64::from(s) / (11.5 + bulge)).powi(2);
        let room = !self.compact && hall < 1.0 + f64::from(chip) * 0.07;
        let fork = !self.compact
            && lateral >= 8
            && (-30..=39).contains(&branch)
            && cross
                <= if mine {
                    2.5
                } else {
                    3.4 + 0.4 * f64::from(chip)
                };
        let gallery = mine && f <= 44 && lateral <= 3;
        let radius = if self.compact {
            // An eroded lip and an offset pocket opening into the existing deep noise.
            let pocket = (1.0 - ((f - 22) as f64 / 10.0).powi(2)).max(0.0);
            3.9 + bulge * 0.85
                + f64::from(chip) * 0.4
                + f64::from((10 - f).max(0)) * 0.3
                + pocket * 3.6
        } else if mine && f <= 44 {
            3.2
        } else {
            3.7 + bulge + f64::from(chip) * 0.4 + f64::from((12 - f).max(0)) * 0.16
        };
        if !room && !fork && d > radius {
            return;
        }

        let mut floor = self.floor(f);
        let mut height = if gallery {
            6
        } else {
            (3.0 + (radius * radius - d * d).max(0.0).sqrt() * 1.15).round() as i32 + chip
        };
        if fork && !room {
            floor = self.floor(HALL) - (branch - 13).max(0) / 2;
            height = if mine { 5 } else { 6 + chip - cross as i32 / 2 };
        }
        if room {
            floor = self.floor(HALL);
            height = 5 + (10.0 * (1.0 - hall).max(0.0).sqrt()) as i32 + chip;
        }
        // Don't cut into open water or build exposed bridges over a ravine.
        if (surface < floor - 1 && !(self.compact && f == 0 && lateral <= 1))
            || (f >= 16 && surface < floor + 3)
        {
            return;
        }
        // Leave hanging teeth in the existing ceiling. Placing stone here
        // would suspend it in mid-air where another cavern cuts through.
        let shoulder = room && lateral > 3 && cross > 2.5;
        if shoulder && hash % 4 == 0 {
            height -= 2 + chip;
        }
        for y in floor + 1..=floor + height {
            put(y, AIR);
        }

        let rock = if hash % 5 == 0 {
            GRAVEL
        } else if floor < 32 {
            DEEPSLATE
        } else {
            STONE
        };
        let lip = match col.biome {
            Biome::Desert | Biome::Beach | Biome::TropicalLagoon | Biome::Ocean => {
                [SAND, SANDSTONE]
            }
            Biome::VolcanicCoast => [BASALT, SLATE],
            Biome::Badlands => [RED_SAND, TERRACOTTA_OCHRE],
            Biome::SnowyPeaks | Biome::AlpineTaiga => [PALE_ROCK, SLATE],
            _ if self.mouth.y >= 115 => [SLATE, PALE_ROCK],
            _ => [MOSS_BLOCK, MOSSY_ROCK],
        };
        if f > 0 || lateral < 2 {
            let ground = match (f, hash % 5) {
                (0..=5, 0..=1) if !mine => lip[0],
                (0..=10, 2..=3) if !mine => lip[1],
                _ => rock,
            };
            put(floor, ground);
            if f > 12 {
                // A tapering rock shelf when the passage meets a deeper void.
                put(floor - 1, if chip < 0 { SLATE } else { STONE });
            }
        }
        // Ore patches span adjacent columns and continue below the tread.
        if f >= 10 {
            let patch = hash64(self.seed ^ ((f / 3) as u64) << 32 ^ s.div_euclid(3) as u32 as u64);
            let ore = match patch % 7 {
                0 if floor < 32 => GOLD_ORE,
                1 | 2 => IRON_ORE,
                3 | 4 => COPPER_ORE,
                _ => COAL_ORE,
            };
            if patch % 11 == 0 && hash % 5 != 0 {
                put(floor, ore);
                if chip > 0 {
                    put(floor - 1, ore);
                }
            }
            if (fork && branch <= -28) || (f >= self.length() - 2 && d <= 2.0) {
                put(
                    floor,
                    if f >= 86 && floor < 32 {
                        GOLD_ORE
                    } else {
                        IRON_ORE
                    },
                );
            }
        }

        if mine
            && ((s == 0 && MAIN_TRACK.contains(&(f - HALL)))
                || (f == HALL && SIDE_TRACK.contains(&s)))
        {
            let (bed, half) = if s == 0 {
                self.rail_bed(false, f - HALL)
            } else {
                self.rail_bed(true, s)
            };
            put(bed.y, OAK_PLANKS);
            if half {
                put(bed.y + 1, SHAPED);
            }
            // Clearance for the car and its passenger, even under a low arch.
            for y in bed.y + 1 + i32::from(half)..=bed.y + 3 {
                put(y, AIR);
            }
            // The centre of each lintel still spans the track.
            if !gallery && (!fork || room) {
                return;
            }
        }

        if gallery || (mine && fork && !room) {
            let (along, across) = if gallery { (f, s) } else { (lateral, f - HALL) };
            let width = if gallery { 3 } else { 2 };
            let beam = along % 8 == 4;
            if across.abs() <= 1 {
                // Half-height treads let a grounded player walk back up the incline.
                if (gallery && f > 0 && f % 2 == 0) || (!gallery && branch > 13 && branch % 2 == 1)
                {
                    put(floor + 1, SHAPED);
                }
                if along % 4 == 0 || hash % 7 == 0 {
                    put(floor, OAK_PLANKS);
                }
            }
            if beam {
                let lintel = floor + if gallery { 5 } else { 4 };
                put(lintel, LOG);
                if across.abs() == width {
                    put(floor, COBBLESTONE);
                    for y in floor + 1..lintel {
                        put(y, PINE_LOG);
                    }
                } else if across.abs() == width - 1 {
                    put(lintel - 1, OAK_PLANKS);
                    if (across > 0) == (along % 16 == 4) || along == 4 {
                        put(lintel - 2, AMBER_LANTERN);
                    }
                }
            }
            if !gallery && branch == -27 && across == 1 {
                put(floor + 1, TREASURE_CHEST);
            }
            return;
        }

        // Keep the crossing paths open between rooted spires and hanging teeth.
        if shoulder {
            let spire = [(5, 6), (-5, -5), (-4, 7), (6, -6)]
                .into_iter()
                .map(|(u, v)| (f - HALL - u).pow(2) + (branch - v).pow(2))
                .min()
                .unwrap();
            if spire <= 5 {
                let n = if spire == 0 {
                    5 + chip
                } else {
                    4 - spire / 2 + chip
                };
                for y in 1..=n {
                    put(floor + y, if y <= n / 2 { SLATE } else { PALE_ROCK });
                }
                if spire == 0 {
                    put(floor + n + 1, GLOW_CRYSTAL);
                } else if spire <= 2 && chip == 1 {
                    put(floor + n + 1, MOONSTONE);
                }
            } else {
                for y in 1..=(hall * 2.5) as i32 + chip {
                    put(floor + y, rock);
                }
            }
        } else if !room
            && (if fork {
                cross >= 2.0
            } else {
                d >= radius - 1.25
            })
        {
            if chip > 0 && f > 0 {
                put(floor + 1, if f < 10 { lip[1] } else { rock });
            }
            if f >= 9 && (hash % 13 == 0 || (f == 11 && s > 0)) {
                put(floor + 1 + chip.max(0), GLOW_CRYSTAL);
            }
        }
    }
}
