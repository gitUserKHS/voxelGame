# KoaVoxel Agent Instructions

This repository is a Windows C++20/Vulkan voxel sandbox. Before making changes, every AI agent working in this repo must read and follow:

1. `AGENTS.md` - this file.
2. `.agent` - project workflow, build/test commands, and current architecture notes.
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
- The goal is an original voxel sandbox with a Minecraft-like genre feel.
- Target hardware remains RTX 4060 8GB-class, aiming for smooth 1440p play.
- Prefer stable raster/RT-like effects over expensive full RT.
- Preserve responsiveness. Avoid work that causes Windows "Not Responding" during streaming or rendering.

## Build / Test

Use the Visual Studio developer environment wrapper:

```powershell
cmd.exe /d /s /c "call ""C:\Program Files\Microsoft Visual Studio\18\Community\Common7\Tools\VsDevCmd.bat"" -arch=x64 -host_arch=x64 && cmake --build --preset windows-debug --config Release"
```

Run core tests:

```powershell
ctest --preset core-only
```

Executable:

```text
build\debug\Release\koa_voxel.exe
```

Runtime log:

```text
%LOCALAPPDATA%\KoaVoxel\logs\latest.log
```

## Rendering Rule: No Screen-space Sun Hacks

The sun, moon, glare, and sky must be world-space sky-dome effects.

- World time creates `sunDir`.
- Camera basis + screen pixel creates `rayDir`.
- Sky/sun/final glare are derived from `dot(rayDir, sunDir)`.
- Do not reintroduce `stableSunScreen`, pitch-stabilized screen anchoring, UV-attached sun disks, or camera-relative fake suns.
- If the sky feels inverted or mouse-attached, inspect projection Y flip, camera basis, and push constant layout before adding tricks.

Read `docs/SKY_SUN_RENDERING.md` before changing:

- `src/main.cpp` camera/time/light code
- `src/render/vulkan_renderer.cpp` push constants or render passes
- `shaders/sky.frag`
- `shaders/final.frag`
- `shaders/voxel.frag`
- `shaders/voxel.vert`

## Verification Expectations

For normal code/shader changes:

1. Build Release.
2. Run `ctest --preset core-only`.
3. For rendering/control changes, visually test mouse yaw and pitch in-game.
4. For crash/freeze reports, inspect `%LOCALAPPDATA%\KoaVoxel\logs\latest.log`.
