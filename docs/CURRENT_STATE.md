# KoaVoxel Current State

Last updated: 2026-12-08

## Project Goal

KoaVoxel is a 100% pure Rust Windows voxel sandbox (`wgpu` on Vulkan/DX12 + `WGSL` + `winit` + `egui` + `cpal`). The target is a warm-cinematic, photorealistic voxel landscape with Creative building and Survival exploration, wide visibility, smooth streaming, and high-FPS play on RTX 4060 8GB-class hardware.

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

Verified on 2026-12-08.

- `cargo test --release` passed 36 integration tests and one audio mixer test. The release build completed without compiler warnings.
- `--verify-screenshots` captured fourteen 1600×900 scenes, including world mode selection, the Survival inventory and crafting list, the held sword and a world drop, and the empty Creative hand. The Vulkan run on an RTX 4060 exited cleanly. The log recorded the driver's present-mode warning and zero `wgpu` validation errors.
- A fresh Survival launch and reload passed 12 window responsiveness checks and closed with exit code 0. The save retained Survival mode, the reload restored walking, and the inventory cleared an unowned hotbar slot. The stereo device initialized normally.

## Major Implemented Systems

### 플레이 가이드

- **월드 모드**는 생성 화면에서 골라. 크리에이티브에서는 `Space`를 두 번 눌러 비행하고 `E`에서 전체 아이템을 골라 무제한으로 설치할 수 있어. 기존 월드는 크리에이티브로 열려. 서바이벌에서는 빈손으로 시작하고 비행이 잠겨. 좌클릭을 길게 눌러 자원을 캐고, 떨어진 아이템에 다가가면 주워. `Q`로 손에 든 아이템을 하나 버릴 수 있어.
- **제작**은 서바이벌의 `E` → 제작에서 해. 통나무로 판자를 만들고, 판자로 곡괭이를 만들어. 곡괭이로 캐 얻은 조약돌은 괭이, 검, 도끼, 양동이 재료로 사용해. 핫바 슬롯을 고른 뒤 아이템 목록에서 아이템을 누르면 손에 들어.
- **농사**는 `E`에서 괭이를 골라 지상 세계의 흙에 우클릭하면 시작할 수 있어. 씨앗을 들고 밭에 심어. 익은 햇곡을 우클릭하면 다시 자라는 밭과 햇곡 3개, 씨앗 1개를 얻어. 가까운 물이나 비가 성장을 빠르게 해. 들풀을 베어서도 씨앗을 얻을 수 있어.
- **목축**은 햇곡을 들고 양에게 우클릭으로 먹이면 돼. 가까운 두 마리가 먹이를 먹으면 새끼가 태어나고, 자란 양의 양털은 `F`로 거둘 수 있어. 먹이를 준 양과 성장 상태는 월드 저장에 함께 기록돼.
- **거래**는 주민을 바라보고 `F`나 우클릭으로 열어. 햇곡과 양털을 주화로 바꾸고, 주화로 씨앗과 곡물빵을 살 수 있어. 마을 의뢰는 햇곡과 양털을 함께 받고 일출마다 갱신돼.
- **전투**는 좌클릭으로 공격하고 검을 든 채 우클릭을 길게 눌러 전방을 방어해. 서바이벌에서는 달리기, 점프, 공격과 방어에 기력이 들고, 곡물빵을 들고 우클릭하면 체력과 기력이 회복돼. 패배하거나 공허에 떨어지면 현재 차원의 시작점에서 다시 일어나.
- **차원문**은 완성된 입구를 가까이서 바라보고 `F`를 약 1.35초 동안 눌러 열어. 문이 열린 12초 안에 통과하면 돼. 화산 심연과 하늘섬의 차원문은 지상 세계로 돌아가는 길이야. 기본 상호작용 키는 설정에서 바꿀 수 있어.

### World, Dimensions, Fluids, Random Ticks, Structures, Lighting & Streaming (`src/world/`)
- 100 append-only block IDs include garden soil and three Sungrain growth stages at IDs 96–99. Region storage accepts existing block IDs and writes crop stages as part of the voxel data.
- **Real Breakable Flora & Support Cascades (`src/world/trees.rs`, `mesher.rs`, `world.rs`)**: All surface grass, wildflowers, ferns, reeds, shrubs, mushrooms, lily pads, kelp, and petal carpets are real stored `BlockId`s (`populate_section_flora`) rather than phantom mesher quads. Breaking ground support (`GRASS`, `WATER`, `SAND`/`CACTUS`) triggers `World::cascade_unsupported_around` so flora and stacked cacti break cleanly without reviving upon ground replacement.
- **Living World Random Ticks (`src/world/random_tick.rs`)**: Configurable `randomTickSpeed` drives lit `GRASS`/`SAVANNA_GRASS` spreading onto nearby `DIRT` (`dx,dz in -1..=1, dy in -3..=1`), dark covered-grass decay back to `DIRT`, heat-source `ICE` melting, `REED`/`CACTUS`/`KELP` growth, wet moss cobblestone weathering, and mud-to-clay baking.
- **Authentic Flowing Fluids & Bucket Mechanics (`src/world/fluids.rs`, `mesher.rs`)**: Fluids ignore solid-block break/place (`RaycastMode::SolidOnly`) and are collected/placed with Empty/Water/Lava Buckets. Cellular simulation supports steepest-descent BFS downhill routing, draining, 2×2 infinite water sources, flora washing, and water+lava reactions (`OBSIDIAN`, `COBBLESTONE`, `STONE`).
- The **terrain generator** uses cached bilinear columns and world-aligned trilinear density grids for terrain, biome lookup, and feature elevations. Surface material checks include the voxel layer above section boundaries. Ember and Aether generation reuse horizontal noise across density layers.
- Trees use the same root height and full crown reach in every section. Structure and road footprints reserve clearance for entire trees before stamping. Fallen logs require four consecutive supported ground cells. These generation fixes apply when a section is generated.
- **Village** road centerlines connect to the plaza with one-block elevation steps. Parcels reserve the rotated foundation, roof, and windmill clearance, with paths from entrances to streets. Starter gateways sit outside village bounds. Procedural placement and `/locate` use the same reservations, and Aether pavilions require island ground below the center and corners.
- `World::ensure_safe_spawn_position` loads sections as ground and body clearance are checked. Fresh worlds start in `MovementMode::Walking`.
- Padded `34×34×34` skylight + emissive blocklight BFS solver (`compute_chunk_light_with_gen` sealing deep caves from surface skylight leaks) & neighbor-aware greedy mesher (`build_section_mesh_with_world`) rendering ONLY real stored voxels with 4-corner smooth AO + sky/block lighting and waterlogged `KELP`.
- **Streaming** covers the full build height (Y -64 through 319) in nearby columns. Workers generate column metadata, and the frame loop uses cached bounds as they become available. Empty sections skip neighbor generation, lighting, and meshing. CPU eviction retains the neighboring data needed by active meshes, and upload checks the revisions used for lighting and geometry. Fluid, random-tick, command, and neighboring edit rebuilds share the bounded background queue.
- **Region storage** loads existing `KOAV` v1 sections. Autosave and exit flush serialize writes of the latest dirty revision per section and replace the destination atomically. Failed saves keep the active world's dirty sections available for retry. Unsaved sections use the revised generator, so old and new generated features can meet at region boundaries.
- **World metadata** stores the Creative or Survival choice at creation. Saves that predate this field load as Creative. Seeds above the TOML signed integer range are stored as decimal strings, and existing integer seeds load directly.

### Living Voxel Entities, Combat, Chat & Authentic Controls (`src/game/`)
- **Entity Combat & AI (`src/game/entities.rs`)**: 7 articulated voxel species (`MeadowSheep`, `WoodlandDeer`, `ForestFox`, `SkySongbird`, `Villager`, `EmberWisp`, `StarlightWisp`) with `raycast_entity`, `damage_entity` knockback/hurt-flash/panic flee/topple death animation, mini HP bar below crosshair, `/summon`, and `/kill`.
- The spawn cycle populates villages as players approach their loaded terrain.
- Living entities resolve body collisions with nearby entities and the local player. Ember wisps approach and strike players. Damage, stamina, guard direction, recovery food, and same-dimension respawn are part of the single-player simulation.
- `Homestead` stores cultivated plots, managed sheep, health, and trade commissions. The unified `Inventory` stores item counts and hotbar assignments. Existing saved pouch contents migrate into it on load. Drops retain their dimension and motion in the session save and expire after five minutes of active gameplay.
- **Chat and commands** support `Tab` completion and command history. Creative enables world-editing, item, flight and time-changing commands. Survival supports inspection commands such as `/pos`, `/seed`, `/locate` and `/time query`. `/gamemode` reports the mode saved in world metadata.
- **Player controls** share crouching with ledge protection, swimming, view bobbing, and sprint FOV. Creative enables double-tap `Space` flight and time presets. Survival adds stamina and the elapsed mining time for the targeted block and selected tool. `F1` hides the HUD.
- Coordinate arguments must be finite and within ±8,000,000 blocks. `/fill` validates the 4,096-block and 64-section limits before applying its block batch and updating affected lighting, fluids, and dependent plants. The HUD, journal, and `/locate biome` report Overworld biomes only in the Overworld.

### Photorealistic `wgpu`/WGSL Render Graph (`src/render/`)
1. **3-Cascade CSM Shadow Maps (`shadow.wgsl`, `entity_shadow.wgsl`)**: Texel-snapped cascades covering both terrain/flora cutouts and living entities.
2. **Scene G-Buffer + HDR Radiance + Entities + Sky (`voxel.wgsl`, `entity.wgsl`, `sky.wgsl`)**: `Rgba16Float` HDR color + `Rgba16Float` world normal/roughness + Reverse-Z `Depth32Float`. Uses `64×64×91` procedural PBR arrays (7 mips, 16× anisotropy), stronger tactical normal relief, deep voxel AO, leaf SSS, golden emissive blocklight flicker, shimmering night aurora ribbon, cave below-horizon darkening (`y < 52`), rock-steady fixed `view_radius * 32.0` horizon fog, and world-space sky dome (`z = 0.0`).
3. **Half-Res GTAO + Bilateral Blur (`gtao.wgsl`)**: Horizon-based AO in `R8Unorm`.
4. **Half-Res 3D Volumetric Clouds (`clouds.wgsl`) & Volumetric God-Rays (`volumetrics.wgsl`)**: Depth-clipped 3D Perlin-Worley clouds at `Y = 215..295` with golden-hour silver lining + boosted 3D CSM-marched volumetric god-ray shafts.
5. **Translucent Water, Flowing Lava, Portals, Particles & Block Wireframe (`water.wgsl`, `particles.wgsl`, `wireframe.wgsl`)**: Depth-guarded water caustics & ripples, animated molten lava veins & cooling basalt crusts, swirling portals, 384 world-anchored GPU particles, and targeted block wireframe highlight.
6. **5-Mip Karis Bloom (`bloom.wgsl`)**: Lowered `0.85` HDR bloom threshold for vivid sun/lava/portal glow.
7. **Final compositing** filters geometry edges before bloom and atmospheric effects, then applies exposure, AgX grading, and submersion tint. The first-person view renders the arm and selected item after compositing and before the HUD. The searchable inventory shares tool, resource, and block icons with the hotbar. Survival HUD shows health, stamina, and mining progress.

### Procedural audio

- The stereo mixer adds differentiated grass, gravel, wood, stone, snow, and water foley, plus cues for impact, defense, digging, harvesting, feeding, trade, and gateway resonance.
- Weather, daylight, terrain shelter, depth, and dimension shape the ambience. Overworld wildlife, Ember Depths rumble, and Aether Isles wind share a smoothly changing stereo mix with an original procedural bell motif. Immersion damps the mix and nearby active gateways hum.
- A bounded event queue feeds the fixed voice pool. The output stream supports floating-point and common integer device formats and falls back to silence when the device is unavailable.
