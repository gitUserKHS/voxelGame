# Sky, Sun, Moon, Clouds, and Lighting Model

Last updated: 2026-07-19

This document exists because the user repeatedly noticed when the sky or sun felt attached to mouse pitch. Future agents must read this before changing sky, sun, clouds, final glare, camera basis, projection, or lighting.

## Required Mental Model

KoaVoxel uses a world-space sky dome.

The sun does not live in screen space. It does not follow mouse pitch. It is a world direction derived from time.

```text
worldClock.ticks() -> worldSunDirectionFromTicks() -> sunDir
player camera + screen pixel -> rayDir
dot(rayDir, sunDir) -> visible sun disk, glow, glare, and sun shafts
```

When the player looks up or down, `rayDir` changes because the camera is looking at a different part of the sky. That is normal. The sun only appears if that ray points near `sunDir`.

## Time and Sun Direction

Location: `src/main.cpp`

Function:

```cpp
koa::DVec3 worldSunDirectionFromTicks(double ticks)
```

Current mapping:

- `0 ticks`: sunrise on world east horizon, `+X`
- `6000 ticks`: noon, high overhead, `+Y`
- `12000 ticks`: sunset on world west horizon, `-X`
- `18000 ticks`: midnight below the world, `-Y`

Formula:

```cpp
solar = (ticks / 24000.0) * tau;
sunDir = normalize({ cos(solar), sin(solar), 0.0 });
```

`koa::WorldClock` owns the astronomical clock. The main loop advances it with:

```cpp
worldClock.update(dt);
```

The default rate is 20 ticks per second and the value wraps into `[0, 24000)`.
Current default creative time bindings are:

- `P`: pause/resume `WorldClock`.
- `[` / `]`: step by -1000 / +1000 ticks.
- `T`: cycle to the next one of 0, 6000, 12000, and 18000 ticks.

These operations are routed through `InputRouter` actions rather than literal
key checks. The live Settings Controls page can remap them, and the custom
bindings persist in `%LOCALAPPDATA%\KoaVoxel\controls.ini`. The key names above
remain the defaults; rebinding them does not change the astronomical model.

`skySeconds` is a separate monotonic animation clock used by cloud and water motion. Pausing `WorldClock` intentionally does not freeze those material animations.

## Camera Basis and Sky Ray

Location:

- `src/main.cpp`
- `src/render/vulkan_renderer.cpp`
- `shaders/sky.frag`
- `shaders/final.frag`

The CPU passes camera basis through push constants:

- `cameraRight`
- `cameraUp`
- `cameraForward`

`cameraRight` and `cameraUp` are already scaled on the CPU by `tan(fov/2)` and aspect ratio. FOV changes therefore affect terrain projection and sky/final ray reconstruction consistently.

The sky/final shaders reconstruct a world-space ray:

```glsl
vec2 ndc = uv * 2.0 - 1.0;
ndc.y = -ndc.y;
vec3 rayDir = normalize(
  pc.cameraForward.xyz +
  pc.cameraRight.xyz * ndc.x +
  pc.cameraUp.xyz * ndc.y
);
```

The `ndc.y = -ndc.y` line is intentional. The terrain projection flips clip-space Y for Vulkan, so sky/final ray reconstruction must match it.

## Sun Disk / Glow / Glare

Locations:

- `shaders/sky.frag`
- `shaders/final.frag`

Use:

```glsl
float sunDot = saturate(dot(rayDir, sunDir));
```

Examples:

- Sun disk: high threshold on `sunDot`.
- Sun aureole/glow: high power of `sunDot`.
- Final glare: high power of `sunDot`.

Do not use:

- `stableSunScreen`
- screen-space sun UVs
- pitch-stabilized screen coordinates
- camera-relative sun positions
- hardcoded light vectors

Those hide symptoms but break the world-space model.

Final glare is also depth-aware:

- reverse-Z scene depth is sampled at descriptor binding `3`;
- clear sky remains at depth `0.0`;
- terrain and world-space cloud geometry write positive depth;
- `final.frag` multiplies glare and radial rays by this sky visibility mask.

This prevents a correctly positioned world-space sun from still glowing through a mountain or cloud. Keep the depth sampled usage, descriptor, stored depth attachment, and depth-to-read barrier together.

## Analytical Atmosphere and Sky Color

Location: `shaders/sky.frag`

The sky combines an elevation-dependent day/night base with a low-cost analytical single-scattering approximation. It is intentionally much cheaper than volumetric ray marching.

- `rayDir.y` determines elevation, zenith blend, and horizon density.
- Rayleigh phase supplies the broad blue dome:

```glsl
float rayleigh = 0.75 * (1.0 + scatteringCosine * scatteringCosine);
```

- A forward Mie/Henyey-Greenstein-style phase with anisotropy `0.76` supplies warm aerosol haze toward the sun.
- `exp(-abs(rayDir.y) * 6.5)` concentrates haze near the horizon.
- `sunDir.y` drives daylight/twilight transitions and warm sunset color.
- Sun, moon, and procedural stars are evaluated from world-space directions. Star cells use world-space angular/elevation coordinates, not screen UVs.
- `renderParams.y` scales atmosphere strength at runtime for the settings menu and adaptive quality path.

The visible gradient changes when the player looks up/down because the camera is looking at a different elevation of the sky dome. That is correct. If it feels inverted, check the Y flip or camera basis, not the sun formula.

## Clouds

Locations:

- `src/render/atmosphere.cpp::CloudMeshGenerator`
- `src/main.cpp` asynchronous cloud generation/adoption
- `src/render/vulkan_renderer.cpp::uploadCloudMesh()`
- `shaders/voxel.vert`
- `shaders/voxel.frag`

Clouds are world-space voxel geometry, not a sky texture.

- Reserved material id: `65535`
- Current cloud altitude: Y `194..220`, normally using an 8-metre cell (quality/budget may choose a coarser cell).
- Cloud generation and GPU buffers are independent from terrain meshes and terrain revisions.
- Vertex shader applies time-based drift using `pc.sunDirection.w`.
- Fragment shader treats cloud material as soft bright cloud shading.
- Generated vertices already include the completed whole-cell drift recorded in `CloudMesh::completedDriftMetres`.
- The active mesh's completed distance is sent in `AtmosphereState.post.w`; the vertex shader subtracts `time * speed - completedDrift` without `mod`, so an old mesh keeps moving smoothly while a newer asynchronous mesh is still being prepared.
- Only the newest generation token is adopted, and cloud refreshes never dirty or upload terrain geometry.
- `shaders/voxel.frag::fakeCloudShadow()` uses independent low-cost continuous noise with the matching westward `0.60 * time` drift. It is an approximate soft shadow field, not an exact projection of every hashed cloud cell.

Do not move clouds back into `sky.frag` as screen-space UV noise. If clouds need improvement, prefer:

1. Better world-space cloud placement.
2. Better cloud mesh silhouettes.
3. Better cloud material lighting.

## HDR Ownership

`sky.frag` and `voxel.frag` output linear HDR scene color. They must not independently tone-map or apply display gamma. `final.frag` owns bloom, the one ACES tone map, color grading, and output to the preferred sRGB swapchain. This preserves bright sun/crystal values for bloom and avoids double gamma.

The HUD and settings panel are composited in `final.frag` after tone mapping. Keep overlay colors out of the HDR exposure/bloom path.

## Common Failure Modes

### "Sun moves when looking up/down"

Check:

- Did someone reintroduce screen-space sun positioning?
- Is `rayDir` reconstructed with the same Y convention as terrain?
- Are `cameraRight`, `cameraUp`, `cameraForward` correct?
- Is any shader using `viewRay · sunDir` to create a fake sun-like blob on geometry or clouds?

### "Sky feels upside down"

Check:

- `ndc.y = -ndc.y` in both `sky.frag` and `final.frag`.
- CPU projection still uses Vulkan Y flip.

### "Atmosphere looks camera-attached or rotates incorrectly"

Check:

- Rayleigh/Mie phase terms must use `dot(rayDir, sunDir)`.
- Horizon density must use world-space ray elevation, not screen `uv.y`.
- Stars must use world-space angular/elevation coordinates.
- Do not replace analytical scattering with screen-space gradient or flare positioning.

### "Clouds feel stuck to the camera"

Check:

- Cloud visuals should come from world-space cloud geometry.
- Avoid `skyUv` cloud noise.
- Avoid camera-relative offsets for cloud placement.
- Check that `AtmosphereState.post.w` matches the active mesh's `completedDriftMetres` and both the generator and vertex shader use the same speed (`0.60`).
- Do not restore `mod(time * speed, cellSize)`; delayed mesh replacement would make that rollover visible as a jump.

### "Lighting direction feels camera-attached"

Check:

- All direct lighting must use `pc.sunDirection.xyz`.
- Shadow matrix must be generated from the same `sunDir`.
- Do not derive lighting from camera direction except for view-dependent specular/fresnel terms.

## Required Verification for Sky Changes

After changing sky/sun/cloud/camera rendering:

1. Build Release.
2. Run `ctest --preset core-only`.
3. Launch `build\debug\Release\koa_voxel.exe`.
4. Check:
   - look up/down at the sun,
   - rotate yaw while keeping pitch stable,
   - look at clouds while moving,
   - compare terrain shadow direction to sun direction,
   - use the bound time actions (defaults `P`, `[`/`]`, and `T`) to inspect
     sunrise, noon, sunset, midnight, moon, and stars,
   - verify pausing world time does not freeze cloud or water animation,
   - compare low/high atmosphere settings without changing the sun's position.
