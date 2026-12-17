use crate::world::block::block_id;
use crate::world::types::{
    BlockId, Section, SectionCoord, SectionState, SECTION_VOLUME,
};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

const KOAV_MAGIC: u32 = 0x4B4F_4156; // "KOAV"
const KOAV_VERSION: u16 = 1;
const HEADER_BYTES: usize = 32;
const MAX_REGION_BYTES: usize = HEADER_BYTES + SECTION_VOLUME * 4;
static NEXT_TEMP_FILE: AtomicU64 = AtomicU64::new(0);

pub struct RegionStorage {
    root: PathBuf,
    seed: u64,
}

impl RegionStorage {
    pub fn new(root: PathBuf, seed: u64) -> io::Result<Self> {
        fs::create_dir_all(&root)?;
        Ok(Self { root, seed })
    }

    pub fn path_for(&self, c: SectionCoord) -> PathBuf {
        self.root.join(format!("s.{}.{}.{}.region", c.x, c.y, c.z))
    }

    pub fn save_now(&self, section: &Section) -> io::Result<()> {
        let mut runs: Vec<(BlockId, u16)> = Vec::with_capacity(512);
        for &id in section.blocks.iter() {
            if let Some(last) = runs.last_mut() {
                if last.0 == id && last.1 < u16::MAX {
                    last.1 += 1;
                    continue;
                }
            }
            runs.push((id, 1));
        }

        let final_path = self.path_for(section.coord);
        let suffix = NEXT_TEMP_FILE.fetch_add(1, Ordering::Relaxed);
        let tmp_path = final_path.with_extension(format!("region.{}.{suffix}.tmp", std::process::id()));
        let mut file = OpenOptions::new().write(true).create_new(true).open(&tmp_path)?;
        let result = (|| {
            let mut buf = Vec::with_capacity(HEADER_BYTES + runs.len() * 4);
            buf.extend_from_slice(&KOAV_MAGIC.to_le_bytes());
            buf.extend_from_slice(&KOAV_VERSION.to_le_bytes());
            buf.extend_from_slice(&0u16.to_le_bytes());
            buf.extend_from_slice(&self.seed.to_le_bytes());
            buf.extend_from_slice(&section.coord.x.to_le_bytes());
            buf.extend_from_slice(&section.coord.y.to_le_bytes());
            buf.extend_from_slice(&section.coord.z.to_le_bytes());
            buf.extend_from_slice(&(runs.len() as u32).to_le_bytes());
            for (block, count) in &runs {
                buf.extend_from_slice(&block.to_le_bytes());
                buf.extend_from_slice(&count.to_le_bytes());
            }
            file.write_all(&buf)?;
            file.sync_data()
        })();
        drop(file);
        let result = result.and_then(|()| fs::rename(&tmp_path, &final_path));
        if result.is_err() {
            let _ = fs::remove_file(&tmp_path);
        }
        result
    }

    pub fn load_now(&self, coord: SectionCoord) -> Option<Arc<Section>> {
        let path = self.path_for(coord);
        let file = File::open(&path).ok()?;
        let mut data = Vec::new();
        file.take((MAX_REGION_BYTES + 1) as u64).read_to_end(&mut data).ok()?;

        // Header is 32 bytes in C++ KOAV format (magic4 + ver2 + res2 + seed8 + coord12 + runs4 = 32)
        if !(HEADER_BYTES..=MAX_REGION_BYTES).contains(&data.len()) {
            return None;
        }
        let magic = u32::from_le_bytes(data[0..4].try_into().ok()?);
        let version = u16::from_le_bytes(data[4..6].try_into().ok()?);
        let seed = u64::from_le_bytes(data[8..16].try_into().ok()?);
        let cx = i32::from_le_bytes(data[16..20].try_into().ok()?);
        let cy = i32::from_le_bytes(data[20..24].try_into().ok()?);
        let cz = i32::from_le_bytes(data[24..28].try_into().ok()?);
        let runs_count = u32::from_le_bytes(data[28..32].try_into().ok()?) as usize;

        if magic != KOAV_MAGIC
            || version != KOAV_VERSION
            || seed != self.seed
            || cx != coord.x
            || cy != coord.y
            || cz != coord.z
            || runs_count > SECTION_VOLUME
            || data.len() != HEADER_BYTES + runs_count * 4
        {
            return None;
        }

        let mut section = Section::new(coord);
        let mut cursor = 0usize;
        for i in 0..runs_count {
            let off = HEADER_BYTES + i * 4;
            let block = u16::from_le_bytes(data[off..off + 2].try_into().ok()?);
            let count = u16::from_le_bytes(data[off + 2..off + 4].try_into().ok()?) as usize;
            if count == 0
                || cursor + count > SECTION_VOLUME
                || (block as usize) >= block_id::BLOCK_COUNT
            {
                return None;
            }
            section.may_have_crops |= crate::world::block::is_sungrain(block);
            section.blocks[cursor..cursor + count].fill(block);
            cursor += count;
        }
        if cursor != SECTION_VOLUME {
            return None;
        }
        section.state = SectionState::CpuReady;
        section.revision = 1;
        Some(Arc::new(section))
    }
}
