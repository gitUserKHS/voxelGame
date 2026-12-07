# KoaVoxel Current State

Last updated: 2026-12-08

## Project Goal

KoaVoxel is a 100% pure Rust Windows voxel sandbox (`wgpu` on Vulkan/DX12 + `WGSL` + `winit` + `egui` + `cpal`). The target is a warm-cinematic, photorealistic voxel landscape with responsive creative building/flying, wide visibility, smooth streaming, and high-FPS play on RTX 4060 8GB-class hardware.

The repository does not bundle Mojang/Minecraft assets, names, code, shader code, resource-pack contents, or seed-compatible generation.

## Current Executable & Runtime Paths

```text
Executable: target\release\koa_voxel.exe
World root: %LOCALAPPDATA%\KoaVoxel\worlds\<world-id>
Regions:    %LOCALAPPDATA%\KoaVoxel\worlds\<world-id>\regions
Photos:     %LOCALAPPDATA%\KoaVoxel\worlds\<world-id>\photos
Settings:   %LOCALAPPDATA%\KoaVoxel\settings.toml
Controls:   %LOCALAPPDATA%\KoaVoxel\controls.toml
Log:        %LOCALAPPDATA%\KoaVoxel\logs\latest.log
```

## Build & Verification Status

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo test --release
cargo build --release
.\target\release\koa_voxel.exe --verify-screenshots verify_shots
```

Latest verified results (2026-12-08):
- `cargo test --release`: 26/26 tests in `tests/core_tests.rs` passed (`0.23s`), zero compiler warnings.
- `cargo build --release`: clean zero-warning Release build.
- `--verify-screenshots`: exited `0` with zero `wgpu` validation errors, rendering 1684–1799 chunks at 254.9–589.1 FPS (`1.74–8.85 ms`) on NVIDIA GeForce RTX 4060 (Vulkan) across morning (real breakable flora), organic village + waterfall, sunset, night aurora, Ember Depths dimension, Aether Isles dimension, 3D Isometric Inventory UI + flora/buckets, and pitch check.
- ~20-second normal launch smoke test: `smoke samples=9 notResponding=0 exitedEarly=False`.

## Major Implemented Systems

### World, Dimensions, Fluids, Random Ticks, Structures, Lighting & Streaming (`src/world/`)
- 96 append-only `BlockId`s (`0..=95`, keeping `0..=83` save-compatible; adds `MAGMA`, `OBSIDIAN`, `RIFT_PORTAL`, `AETHER_PORTAL`, stepped flowing `WATER_FLOW_1..=7`/`WATER_FALLING`/`LAVA`/`LAVA_FLOW_1..=7`/`LAVA_FALLING`, `BUCKET_EMPTY`/`BUCKET_WATER`/`BUCKET_LAVA`, and 12 real flora voxels `84..=95` `TALL_GRASS`..`PETAL_CARPET`) with 91 texture layers (`0..=90`) and PBR metadata.
- **Real Breakable Flora & Support Cascades (`src/world/trees.rs`, `mesher.rs`, `world.rs`)**: All surface grass, wildflowers, ferns, reeds, shrubs, mushrooms, lily pads, kelp, and petal carpets are real stored `BlockId`s (`populate_section_flora`) rather than phantom mesher quads. Breaking ground support (`GRASS`, `WATER`, `SAND`/`CACTUS`) triggers `World::cascade_unsupported_around` so flora and stacked cacti break cleanly without reviving upon ground replacement.
- **Living World Random Ticks (`src/world/random_tick.rs`)**: Configurable `randomTickSpeed` drives lit `GRASS`/`SAVANNA_GRASS` spreading onto nearby `DIRT` (`dx,dz in -1..=1, dy in -3..=1`), dark covered-grass decay back to `DIRT`, heat-source `ICE` melting, `REED`/`CACTUS`/`KELP` growth, wet moss cobblestone weathering, and mud-to-clay baking.
- **Authentic Flowing Fluids & Bucket Mechanics (`src/world/fluids.rs`, `mesher.rs`)**: Fluids ignore solid-block break/place (`RaycastMode::SolidOnly`) and are collected/placed with Empty/Water/Lava Buckets. Cellular simulation supports steepest-descent BFS downhill routing, draining, 2×2 infinite water sources, flora washing, and water+lava reactions (`OBSIDIAN`, `COBBLESTONE`, `STONE`).
- **Noisium / C2ME-inspired fast terrain pipeline (`src/world/terrain.rs`)**: Column-cached `ColumnChunkData` (`11×11` coarse climate bilinear grid), `9×9×9` 3D density trilinear interpolation, direct section slice writes, 14 Earth-inspired biomes, deep-cave floor estimation `(min_surf - 64).min(0)` with underground lava pools, `find_dimension_spawn`, and `locate_nearest_biome`.
- **Organic Procedural Villages & Varied Structures (`src/world/structures.rs`, `adventure.rs`)**: Villages generate seed-unique branching/curved road networks, water bridges, 7 biome palettes, and non-overlapping street-facing buildings (`VillagePlan`). All standalone structures (`StoneKeep`, `DesertPyramid`, `AlpineWatchtower`, `EmberRiftGate`, `AetherSkyGate`, `EmberCitadel`, `AetherPavilion`) and all 6 landmark archetypes (`adventure.rs`) vary by seed & cardinal rotation, with `locate_nearest_structure` and `384×384` infinite grid placement.
- Safe spawn guarantee (`World::ensure_safe_spawn_position`): synchronously validates standable solid non-fluid ground and open head clearance, starting fresh worlds in `MovementMode::Walking`.
- Padded `34×34×34` skylight + emissive blocklight BFS solver (`compute_chunk_light_with_gen` sealing deep caves from surface skylight leaks) & neighbor-aware greedy mesher (`build_section_mesh_with_world`) rendering ONLY real stored voxels with 4-corner smooth AO + sky/block lighting and waterlogged `KELP`.
- Background `WorldStreamer` thread pool (`(n-1).clamp(4, 12)` workers, `crossbeam-channel`, 64-way `World::gen_locks` deduplication) with expanded `d2 <= 36` full-depth underground loading (`s_lo <= 0`), eye/below-horizon vertical section prioritization (eliminating cave X-ray), frustum-first + velocity look-ahead ordering, and atomic `KOAV` v1 RLE region storage per dimension.

### Living Voxel Entities, Combat, Chat & Authentic Controls (`src/game/`)
- **Entity Combat & AI (`src/game/entities.rs`)**: 7 articulated voxel species (`MeadowSheep`, `WoodlandDeer`, `ForestFox`, `SkySongbird`, `Villager`, `EmberWisp`, `StarlightWisp`) with `raycast_entity`, `damage_entity` knockback/hurt-flash/panic flee/topple death animation, mini HP bar below crosshair, `/summon`, and `/kill`.
- **Chat & Minecraft Commands (`src/game/commands.rs`, `src/app/state.rs`, `src/render/ui.rs`)**: `ScreenState::Chat` (`T` / `/` to open, world keeps ticking while typing, `Tab` autocompletion, command history) supporting `/help`, `/tp` (with `~` relative coords, `spawn`, `village`), `/time`, `/weather`, `/gamemode`/`/fly`, `/give`, `/setblock`, `/fill`, `/summon`, `/kill`, `/locate <structure|biome>`, `/gamerule` (`doDaylightCycle`, `doWeatherCycle`, `doMobSpawning`, `doFluidFlow`, `randomTickSpeed`), `/dimension`, `/seed`, `/spawnpoint`, `/pos`, `/clear`, `/clearchat`.
- **Minecraft-style Player Controls (`src/game/player.rs`, `src/app/input.rs`)**: Double-tap `Space` flight toggle (`Walking <-> Flying`) with automatic landing on ground contact, `Left Shift` sneaking (smooth `-0.35` crouch offset + ledge edge-guard), fluid swimming & buoyancy, view bobbing + sprint FOV boost, hold-to-break/place repeat timers, `G` time preset cycling, and `F1` HUD hide toggle.

### Photorealistic `wgpu`/WGSL Render Graph (`src/render/`)
1. **3-Cascade CSM Shadow Maps (`shadow.wgsl`, `entity_shadow.wgsl`)**: Texel-snapped cascades covering both terrain/flora cutouts and living entities.
2. **Scene G-Buffer + HDR Radiance + Entities + Sky (`voxel.wgsl`, `entity.wgsl`, `sky.wgsl`)**: `Rgba16Float` HDR color + `Rgba16Float` world normal/roughness + Reverse-Z `Depth32Float`. Uses `64×64×91` procedural PBR arrays (7 mips, 16× anisotropy), stronger tactical normal relief, deep voxel AO, leaf SSS, golden emissive blocklight flicker, shimmering night aurora ribbon, cave below-horizon darkening (`y < 52`), rock-steady fixed `view_radius * 32.0` horizon fog, and world-space sky dome (`z = 0.0`).
3. **Half-Res GTAO + Bilateral Blur (`gtao.wgsl`)**: Horizon-based AO in `R8Unorm`.
4. **Half-Res 3D Volumetric Clouds (`clouds.wgsl`) & Volumetric God-Rays (`volumetrics.wgsl`)**: Depth-clipped 3D Perlin-Worley clouds at `Y = 215..295` with golden-hour silver lining + boosted 3D CSM-marched volumetric god-ray shafts.
5. **Translucent Water, Flowing Lava, Portals, Particles & Block Wireframe (`water.wgsl`, `particles.wgsl`, `wireframe.wgsl`)**: Depth-guarded water caustics & ripples, animated molten lava veins & cooling basalt crusts, swirling portals, 384 world-anchored GPU particles, and targeted block wireframe highlight.
6. **5-Mip Karis Bloom (`bloom.wgsl`)**: Lowered `0.85` HDR bloom threshold for vivid sun/lava/portal glow.
7. **Final Composite (`composite.wgsl`) + 3D Isometric Icon & Metallic Bucket `egui` UI (`icons.rs`, `ui.rs`) + Procedural Audio (`audio/mod.rs`)**: Exposure + AgX tone mapping + water/lava submersion tint + FXAA, **48×48 software-rendered 3D isometric voxel block & metallic bucket icons** across the 6-column Creative Inventory and 9-slot Hotbar, `F1` HUD toggle, Dimension badge & Journal quick-travel buttons, compass strip, biome banner, and `cpal` procedural audio.
