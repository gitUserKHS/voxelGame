# Sky, Sun, Moon, Clouds, and Lighting Model

Last updated: 2026-12-08

This document defines KoaVoxel's strict world-space atmospheric and lighting model. All future agents must preserve this model when editing sky, sun, clouds, volumetrics, water reflections, camera basis, or shaders.

## Required Mental Model

KoaVoxel uses a true world-space sky dome and 3D world-space volumetric atmosphere.

The sun, moon, stars, clouds, and god-rays do NOT live in screen space and never follow mouse pitch.

```text
WorldClock.ticks() -> world_sun_direction_from_ticks() -> sun_dir
Camera basis + pixel UV -> ray_dir
dot(ray_dir, sun_dir) -> Rayleigh/Mie scattering, sun disk, aureole, corona, cloud phase, god-ray phase
```

## Time and Sun Direction

Location: `src/game/clock.rs`

- `0 ticks`: sunrise on world east horizon (`+X`)
- `6000 ticks`: noon overhead (`+Y` with gentle `0.18` Z tilt for 3D shadow relief)
- `12000 ticks`: sunset on world west horizon (`-X`)
- `18000 ticks`: midnight below the world (`-Y`)
- Default start: `1800 ticks` (warm golden morning)

`sky_seconds` is a monotonic animation clock in `FrameUniform.sun_dir_and_time.w` for clouds, water waves, wind sway, and rain streaks. Pausing `WorldClock` (`P`) freezes astronomical time without freezing material/cloud motion.

## Camera Basis and Sky Ray

Locations:
- `src/game/player.rs::camera_basis()`
- `src/render/renderer.rs` (`FrameUniform`, Reverse-Z `Mat4::perspective_infinite_reverse_rh`)
- `src/render/shaders/sky.wgsl`
- `src/render/shaders/clouds.wgsl`
- `src/render/shaders/volumetrics.wgsl`
- `src/render/shaders/composite.wgsl`

`FrameUniform` passes `cam_forward`, `cam_right_scaled` (`right * tan(fov/2) * aspect`), and `cam_up_scaled` (`up * tan(fov/2)`). In WGSL (matching right-handed `glam` perspective with `+Y` up and `uv = (0,0)` at top-left):

```wgsl
let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
let ray_dir = normalize(
    frame.cam_forward.xyz
        + frame.cam_right_scaled.xyz * ndc.x
        + frame.cam_up_scaled.xyz * ndc.y
);
```

Do not use screen-space sun UVs, `stableSunScreen`, or pitch-stabilized sun coordinates.

- **Overworld Sky Enhancements (`sky.wgsl`)**: Includes a world-space subtle emerald/violet nighttime aurora ribbon and camera-altitude cave below-horizon darkening (`cam_pos.y < 52.0`) while keeping all sky scattering, sun/moon corona, and twilight gradients purely dependent on world-space `ray_dir` and `dot(ray_dir, sun_dir)`.

## Below the Horizon

- `haze_below_horizon(ray_dir, sun_dir, day)` in `sky.wgsl` colors rays below the horizon with the same world-space haze that distant terrain and water fade to. Keep it in step with `compute_sky_fog_color` in `voxel.wgsl` and `water.wgsl`, or the edge of the loaded world shows against the sky.
- Underground cameras still see dark earth there.

## Stars and Red Moon

- Stars come from `star_layer(ray_dir, ...)` in `sky.wgsl`: round points on the sky sphere, chosen per cell of a direction-space grid. They never depend on screen coordinates.
- `atmo.lighting.x` carries the red moon strength (0–1) in the Overworld. It tints the moon disk and halo, the night horizon and zenith, and the moonlight in `voxel.wgsl` and `entity.wgsl`. The moon stays at `dot(ray_dir, moon_dir)`.
- The value `-1` marks the Ember Depths, where `voxel.wgsl` raises the ambient floor. Clamp with `max(atmo.lighting.x, 0.0)` when using it as a tint.

## Clouds (World-Space 3D Volumetric & Optional Voxel)

1. **Volumetric 3D Clouds (`src/render/shaders/clouds.wgsl`, default)**:
   - Intersects world-space ray `(cam_pos, ray_dir)` with slab `Y = 215..295`, clipped by `scene_depth` so tall mountains occlude clouds naturally.
   - Samples the `64³` tileable 3D Perlin-Worley texture at `(p.x + drift, p.y, p.z)` with 4-step sun-direction self-shadowing, Beer-Powder multiple scattering, golden-hour warm silver-lining, and dual-lobe Henyey-Greenstein phase (`dot(ray_dir, sun_dir)`).
   - Nighttime base brightness scales down with `daylight` so night clouds remain subdued sky-lit silhouettes rather than glowing white.
2. **Optional Voxel Clouds (`src/render/atmosphere.rs`, `voxel.wgsl::fs_voxel_cloud`)**:
   - World-anchored voxel cloud geometry at `Y = 194..220` with continuous drift via `atmo.post.w`.

## Tone Mapping, Submersion & Swapchain Format

- Terrain and entities share `sun_shadows.wgsl`. The PCF kernel uses fixed symmetric offsets with smooth depth transitions. The cascade projection snaps a world-origin reference to the shadow texel grid and takes its radius from the view frustum dimensions.
- Volumetric sunlight uses view-space depth for cascade selection and blends between adjacent shadow maps. Sunset haze and the aureole still derive from the world-space sun angle.
- `composite.wgsl` filters base HDR geometry edges before compositing atmospheric light and bloom. The same optical effects apply on both sides of every filtered edge.
- An active gateway contributes a signed resonance at its world position. Its pane brightens and casts local color onto terrain within seven blocks.
- Scene passes (`voxel.wgsl`, `entity.wgsl`, `sky.wgsl`, `clouds.wgsl`, `volumetrics.wgsl`, `water.wgsl`, `bloom.wgsl`) operate strictly in **linear HDR** (`Rgba16Float`), with a `0.85` highlight bloom threshold in `Renderer` / `bloom.wgsl`.
- Multi-dimension sky/fog tinting (`Overworld`, `EmberDepths`, `AetherIsles`) adjusts atmospheric scattering palette, fixed `view_radius * 32.0` horizon distance (`atmo.post.y`), and volumetric cloud coverage in `Renderer::render_frame`, while strictly preserving world-space `dot(ray_dir, sun_dir)` without screen-space sun hacks.
- `composite.wgsl` owns exposure + **AgX filmic tone mapping** + color mood grading (`WarmCinematic`, `NaturalPhotoreal`, `DreamySolas`) + water/molten-lava camera submersion tinting, outputting display-referred sRGB to a non-sRGB `Unorm` (`Bgra8Unorm` / `Rgba8Unorm`) swapchain so both the 3D AgX scene and `egui` frosted-glass UI blend with accurate gamma and crisp dark contrast.
- `held_item.wgsl` projects the first-person arm and selected item in camera space using a fixed focal length. It draws after scene compositing with a fresh depth clear, before the HUD. The view model receives daylight and sun tint from the frame uniforms. Terrain, dropped items, and atmospheric effects use the world-space scene passes.
