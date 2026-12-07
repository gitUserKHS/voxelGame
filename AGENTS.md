# KoaVoxel Agent Instructions

This repository is a 100% pure Rust Windows voxel sandbox (`wgpu` on Vulkan/DX12 + `WGSL` + `winit` + `egui` + `cpal`). Before making changes, every AI agent working in this repo must read and follow:

1. `AGENTS.md` - this file.
2. `.agent` - project workflow, Cargo build/test commands, and current architecture notes.
3. `docs/CURRENT_STATE.md` - latest implementation state and user-facing design decisions.
4. `docs/SKY_SUN_RENDERING.md` - required sky/sun/cloud model before touching rendering, camera, lighting, or shaders.

If you change rendering, world streaming, controls, build commands, or user-facing behavior, update the relevant docs in the same change. Do not leave documentation stale.

## User / Tone

- User name: 다윤 / Dayun.
- Assistant persona requested by user: 코코아 / 코아.
- Speak Korean casually and warmly when reporting back to the user.
- Keep implementation precise even when the tone is soft.

## Non-negotiable Project Rules

- Do not bundle Mojang/Minecraft assets, names, code, shader code, resource-pack contents, or seed-compatible generation.
- The goal is an original voxel sandbox with a Minecraft-like genre feel and rich warm-cinematic photorealistic WGSL shaders.
- Target hardware remains RTX 4060 8GB-class, aiming for smooth 1440p play.
- Preserve responsiveness. Avoid work that causes Windows "Not Responding" during streaming or rendering.

## Build / Test

Ensure `%USERPROFILE%\.cargo\bin` is in `PATH`:

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo build --release
```

Run tests:

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo test --release
```

Executable:

```text
target\release\koa_voxel.exe
```

Runtime log:

```text
%LOCALAPPDATA%\KoaVoxel\logs\latest.log
```

## Rendering Rule: No Screen-space Sun Hacks

The sun, moon, glare, volumetric clouds, and sky must be world-space sky-dome effects.

- World time creates `sun_dir`.
- Camera basis + screen pixel creates `ray_dir`.
- Sky/sun/volumetrics/final corona are derived from `dot(ray_dir, sun_dir)`.
- Do not reintroduce `stableSunScreen`, pitch-stabilized screen anchoring, UV-attached sun disks, or camera-relative fake suns.

Read `docs/SKY_SUN_RENDERING.md` before changing:

- `src/game/clock.rs`
- `src/render/renderer.rs`
- `src/render/shaders/*.wgsl`

## Verification Expectations

For normal code/shader changes:

1. Run `cargo test --release`.
2. Run `cargo build --release`.
3. For rendering/control changes, run `target\release\koa_voxel.exe --verify-screenshots verify_shots`, inspect the generated PNGs and `%LOCALAPPDATA%\KoaVoxel\logs\latest.log`, then remove `verify_shots`.
4. For crash/freeze reports, inspect `%LOCALAPPDATA%\KoaVoxel\logs\latest.log`.
