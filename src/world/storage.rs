use crate::world::block::block_id;
use crate::world::types::{
    BlockId, Section, SectionCoord, SectionState, SECTION_VOLUME,
};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const KOAV_MAGIC: u32 = 0x4B4F_4156; // "KOAV"
const KOAV_VERSION: u16 = 1;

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
        let tmp_path = self
            .root
            .join(format!("s.{}.{}.{}.region.tmp", section.coord.x, section.coord.y, section.coord.z));

        {
            let mut file = File::create(&tmp_path)?;
            let mut buf = Vec::with_capacity(32 + runs.len() * 4);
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
            file.sync_data()?;
        }

        replace_atomically(&tmp_path, &final_path)
    }

    pub fn load_now(&self, coord: SectionCoord) -> Option<Arc<Section>> {
        let path = self.path_for(coord);
        let mut file = File::open(&path).ok()?;
        let mut data = Vec::new();
        file.read_to_end(&mut data).ok()?;

        // Header is 32 bytes in C++ KOAV format (magic4 + ver2 + res2 + seed8 + coord12 + runs4 = 32)
        if data.len() < 32 {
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
            || data.len() < 32 + runs_count * 4
        {
            return None;
        }

        let mut section = Section::new(coord);
        let mut cursor = 0usize;
        for i in 0..runs_count {
            let off = 32 + i * 4;
            let block = u16::from_le_bytes(data[off..off + 2].try_into().ok()?);
            let count = u16::from_le_bytes(data[off + 2..off + 4].try_into().ok()?) as usize;
            if count == 0
                || cursor + count > SECTION_VOLUME
                || (block as usize) >= block_id::BLOCK_COUNT
            {
                return None;
            }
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

fn replace_atomically(tmp: &Path, dst: &Path) -> io::Result<()> {
    if dst.exists() {
        // On Windows fs::rename overwrites in modern Rust std, fallback cleanly
        if let Err(e) = fs::rename(tmp, dst) {
            let _ = fs::remove_file(dst);
            fs::rename(tmp, dst).map_err(|_| e)?;
        }
    } else {
        fs::rename(tmp, dst)?;
    }
    Ok(())
}
