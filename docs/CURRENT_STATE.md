# KoaVoxel Current State

Last updated: 2026-07-19

## Project Goal

KoaVoxel is an original Windows C++20/Vulkan voxel creative sandbox. The target is scenic, realistic-looking voxel terrain with immediate flying/building controls, wide visibility, responsive streaming, and smooth 1440p play on RTX 4060 8GB-class hardware.

The repository does not bundle Mojang/Minecraft assets, names, code, shader code, resource-pack contents, or seed-compatible generation. It aims for an original game in the same broad voxel-sandbox genre.

## Current Executable

```text
build\debug\Release\koa_voxel.exe
```

Runtime files:

```text
World root:       %LOCALAPPDATA%\KoaVoxel\worlds\<world-id>
Region sections:  %LOCALAPPDATA%\KoaVoxel\worlds\<world-id>\regions
Photos:           %LOCALAPPDATA%\KoaVoxel\worlds\<world-id>\photos
Settings:         %LOCALAPPDATA%\KoaVoxel\settings.ini
Controls:         %LOCALAPPDATA%\KoaVoxel\controls.ini
Log:              %LOCALAPPDATA%\KoaVoxel\logs\latest.log
```

Each catalog world can also contain `world.dat`, `session.dat`, `journal.dat`,
and (for adventure worlds) `landmarks.dat`. The catalog may adopt an existing
`worlds\natural-v2` directory as a Classic entry; the older `worlds\default`
directory remains hidden and untouched.

## Current Build/Test Status

Required verification commands:

```powershell
cmd.exe /d /s /c "call ""C:\Program Files\Microsoft Visual Studio\18\Community\Common7\Tools\VsDevCmd.bat"" -arch=x64 -host_arch=x64 && cmake --build --preset windows-debug --config Release"
cmd.exe /d /s /c "call ""C:\Program Files\Microsoft Visual Studio\18\Community\Common7\Tools\VsDevCmd.bat"" -arch=x64 -host_arch=x64 && cmake --build --preset core-only"
ctest --preset core-only
```

The core-only preset currently contains twelve tests:

- `koa_world_tests`: world generation, editing, raycasting, storage, and related world behavior.
- `koa_creative_tests`: nine-slot hotbar, 24000-tick world clock, Walking/Flying
  state, forward-action double tap, walking gravity/jump, and collision reset.
- `koa_creative_inventory_tests`: deterministic placeable-block inventory,
  Air/Bedrock exclusion, categories, case-insensitive search, paging, reward
  locks, selection, middle-pick rules, and hotbar assignment.
- `koa_settings_tests`: defaults, sanitization, parsing, round-trip save/load, and malformed-input handling.
- `koa_player_collision_tests`: floor/wall/ceiling collision, wall sliding, large-delta tunneling resistance, negative coordinates, water, unloaded-section policy, and player-safe placement overlap.
- `koa_adventure_tests`: landmark manifest/journal serialization, discovery dwell,
  challenge idempotency, build validation, block batches, and undo/redo behavior.
- `koa_adventure_world_generator_tests`: landmark decoration only on newly
  generated sections and Classic/adventure compatibility.
- `koa_app_shell_tests`: app-state transitions, physical binding capture,
  conflicts, fixed recovery actions, `controls.ini` persistence/fallback,
  movement-mode session round-trip, catalog seed determinism, world limits,
  and CRC/backup recovery.
- `koa_atmosphere_tests`: weather transitions/persistence, cloud continuity,
  generation tokens, budgets, and 80-byte std140 layout.
- `koa_photo_mode_tests`: free-camera bounds, preview-state restoration,
  capture-size fallback, and photo-path behavior.
- `koa_screenshot_service_tests`: PNG publication and screenshot worker state.
- `koa_terrain_preset_tests`: balanced, highlands, and archipelago preset
  determinism and terrain-boundary regressions.

Latest verification on 2026-07-19: the current Release executable rebuilt and
`ctest --preset core-only` completed 12/12 with zero failures. Computer Use
exercised title, play, the four-item Esc pause menu, explicit save-and-quit, the
Settings Controls page, binding capture/save feedback, and the Walking/Flying
HUD. The save-and-quit window closed normally, and a longer live pass reported
about 74 fps. `latest.log` recorded `XAudio2 procedural audio initialized`,
explicit save start/completion, and process code 0 with no mastering-voice
warning. The prior pass also covered pause-to-settings/back, return-to-title
save, inventory search, category filtering, locked rewards, hotbar assignment,
2560x1440 `F11`, photo mode with `F2`, and journal. No Windows `Not Responding`
state was observed.

## Major Implemented Systems

### Application shell, catalog, and save state

- `GameApp` defines `Title`, `WorldSelect`, `WorldCreate`, `Loading`, `Playing`,
  `Pause`, `Journal`, `Palette`, `PhotoMode`, `Settings`, `Credits`, `Saving`,
  and `Error`, with explicit transition/back/pause rules.
- The live loop currently exposes title, world select, play, pause, journal,
  palette, photo mode, settings, and credits. Loading completes synchronously;
  interactive world creation and saving/error recovery choices are still
  incomplete.
- Startup refreshes a maximum-16-world catalog, adopts `natural-v2` as Classic
  when present, and preloads the most recently played catalog entry behind the
  title. If none exists, it creates a balanced `adventure-v1` world. The visible
  world-select list does not yet swap the already constructed runtime world;
  only the first/preloaded entry can currently be entered.
- World names, fixed content IDs, numeric/string/empty seed derivation, and the
  balanced/highlands/archipelago metadata presets are implemented and tested.
  Metadata and session state use versioned little-endian CRC-protected records
  with `.tmp` publication and `.bak` recovery.
- Block sections keep the existing 8-second asynchronous autosave. Session,
  journal, and metadata save every 15 seconds of active play, on pause, after a
  successful photo, and during shutdown.

### Fullscreen, HUD, and settings

- Startup loads settings before creating the GLFW window. The default is native
  primary-monitor fullscreen; windowed startup currently uses 1280×720. A
  fullscreen round trip remembers placement for the current process, but the
  persisted version-2 window-placement fields are not yet applied by `main.cpp`.
- `F11` and `Alt+Enter` toggle fullscreen. The transition tears down and recreates the Vulkan renderer/surface/swapchain, then restores the texture array and current scene/shadow meshes.
- Swapchain `OUT_OF_DATE`/`SUBOPTIMAL` results and framebuffer-size mismatches request a safe renderer refresh instead of immediately terminating the game.
- `Esc` is state-aware Back: play opens Pause; pause, journal, creative
  inventory, or photo mode returns to play; title submenus return to their
  parent. The Pause menu contains Resume, Settings, Return to Title, and Save
  and Quit. The latter two enter `Saving` and use a frame-driven save pump that
  keeps event/render processing alive, polls outstanding jobs, caps concurrency
  at eight, and launches at most four region jobs per frame. Region and
  session/journal/metadata failures retry up to three times with 150 ms backoff
  before entering recoverable `Error`; the active world is not discarded.
  `F10` separately opens/closes Settings.
- The final composite pass draws an original code-generated 5×7 ASCII font,
  crosshair, nine-slot textured hotbar, selected-slot highlight, Creative label,
  time pause status, title/world/pause/journal/palette/photo/credits panels, and
  settings panel. The Saving panel includes a live progress bar, and the native
  window title also reports save percentage and pending-job count.
- The 416-byte `OverlayState` uses descriptor binding 4. It contains base HUD,
  pause selection, creative-inventory metadata, a 9x4 page, search/name text,
  target-hotbar data, and the Controls page's action/binding/capture status in
  repurposed overlay fields. CPU updates occur only after waiting for the frame
  fence, avoiding writes while the GPU may still read the uniform buffer.
- Material texture layers occupy 0..37 and the code-generated ASCII glyph atlas starts at layer 38, keeping HUD text stable as append-only block IDs grow.
- Settings has `Graphics` and `Controls` pages selected with fixed `Tab`.
  Graphics exposes fullscreen, graphics preset, view radius, FOV, mouse
  sensitivity, shadow quality, atmosphere quality, water quality, procedural
  PBR, and adaptive quality.
- Settings are sanitized and atomically saved through a temporary file to `%LOCALAPPDATA%\KoaVoxel\settings.ini` whenever they change and again at shutdown.
- Controls exposes the gameplay actions currently routed by `main.cpp`. Each has
  Primary and Secondary binding slots; keyboard keys with modifiers, mouse
  buttons, and wheel directions can be captured. Wheel pulses are rejected for
  continuous movement/up/down/boost actions because they cannot remain held.
  Left/right selects an action,
  up/down selects a slot, `Enter` begins capture, `Backspace` clears the slot,
  and `R` restores every default. A conflicting ordinary binding requires a
  second `Enter` to replace it; `Esc` cancels capture or returns to Graphics.
- Applied control changes are immediately saved through a sibling `.tmp` file
  to version-1 `%LOCALAPPDATA%\KoaVoxel\controls.ini`. Missing/unreadable files
  and unsupported file versions restore all defaults; malformed individual
  entries are ignored while valid entries load and the affected action retains
  its safe default. `Esc`, arrows, `Enter`, `Tab`, and `F11` remain fixed
  recovery actions that cannot be rebound, cleared, or displaced.
- Settings version 2 also persists `ko-KR`/`en-US`, window placement, VSync/frame
  limit, invert-Y, cloud/shaft quality, five audio volumes, UI scale, glare,
  focus, crosshair, and tutorial fields. Several of these fields are not yet
  exposed or consumed by the current ten-row settings panel.
- The planned DirectWrite Korean/English atlas and independent UI pipeline are
  not implemented. Despite the `ko-KR` default, the present renderer UI remains
  shader-generated ASCII.

Current defaults:

```text
Fullscreen:       on
Preset:           balanced
View radius:      6 sections
FOV:              70 degrees
Sensitivity:      medium
Shadows:          high
Atmosphere:       medium
Water:            medium
Procedural PBR:   on
Adaptive quality: on
Language:         ko-KR (persisted; ASCII renderer UI today)
Cloud quality:    medium
Sun shafts:       medium (persisted field; live taps follow atmosphere quality)
UI scale:         1.0
Reduce glare:     off
```

Preset application also updates view radius and effect levels:

- Fast: radius 4, low shadows, low atmosphere, low water.
- Balanced: radius 6, high shadows, medium atmosphere, medium water.
- Cinematic: radius 8, high shadows, high atmosphere, high water.

Individual rows remain adjustable after choosing a preset.

### Creative-first gameplay

- Movement now has explicit Walking and Flying states. `F` toggles them, the HUD
  displays `WALKING` or `FLYING`, and `session.dat` restores the selected state.
  The appended session byte is backward-compatible: older sessions without it
  and invalid/unknown modes safely default to Flying.
- The default bindings remain `WASD` for horizontal movement. Flying uses
  `Space`/left `Shift` for up/down; Walking uses `Space` to jump and applies
  gravity, terminal fall speed, landing, and ceiling collision. Left `Ctrl`
  enables fast movement in either state.
- Pressing the currently bound Move Forward action twice within 0.30 seconds,
  with a release between presses, enables fast movement while the second press
  stays held. This follows the action after rebinding rather than testing a
  literal `W` key. The HUD adds `FAST` while either Boost or the double tap is
  active.
- Current normal/fast speeds are 12/32 blocks per second while Flying and
  5.5/8.5 while Walking. Photo-mode movement retains 12/32 flight speed.
- Movement uses a horizontal movement basis independent of camera pitch, so looking up/down does not translate the player vertically.
- Movement is resolved through a 0.6-wide, 1.8-high swept voxel AABB. Axis-separated sweeps prevent tunneling at the capped frame delta and preserve natural wall sliding; water remains passable.
- The game uses the collision module's solid-unloaded policy. A compact current/predicted flight bubble keeps air sections resident, while a section whose exact world revision has not completed the latest combined GPU upload temporarily blocks entry instead of allowing invisible movement or embedding when terrain arrives.
- Left mouse removes blocks, right mouse places the selected block, and middle mouse picks the targeted non-air block into the active hotbar slot.
- Right-click placement is rejected when the new collidable voxel would overlap the player's full body AABB, preventing a new frame from starting embedded in a block.
- A visible block edit synchronously rebuilds its section and immediately patches only that section's padded scene and shadow GPU ranges. Collision and rendering therefore switch to the edited revision together; raycast edits into a not-yet-visible revision are rejected. If an edit exceeds its reserved range or shadow membership changed, the safe fallback is one full combined upload.
- Creative raycasts reach 12 blocks and use `RaycastMode::AnyNonAir`, allowing water and other non-air blocks to be selected or removed.
- Number keys `1`-`9` and the mouse wheel select a persistent nine-slot hotbar state.
- `E` opens the complete creative inventory. It deterministically lists all 36
  placeable BlockIds in append-only ID order while hiding Air and Bedrock. The
  24 base blocks are available immediately; the 12 adventure decorations stay
  visible but locked until their journal reward is present.
- Inventory controls support All/Nature/Building/Decorative tabs, printable
  ASCII case-insensitive search, Backspace/Ctrl+Backspace editing, arrow-key
  selection, mouse-wheel paging, locked-item explanations, `1`-`9` or lower
  hotbar target selection, and Enter/left-click assignment. Middle-pick uses
  the same unlock rules. The inventory page is 9 columns by 4 rows in the live
  overlay and preserves its filter/selection for the session.
- `J` toggles Journal, `F6` toggles Photo Mode, and `F2` captures from normal
  play or Photo Mode. `F10` opens Settings and `Esc` opens Pause/back as
  described above.
- `WorldClock` owns the 24000-tick day cycle. `P` pauses it, `[`/`]` steps by 1000 ticks, and `T` cycles through sunrise, noon, sunset, and midnight.
- Pausing astronomical time with `P` does not stop `skySeconds`, so cloud and
  water animation remains alive during play. App overlays pause the whole live
  simulation, including astronomical time, weather, and `skySeconds`.
- `InputRouter` now routes and persists the active gameplay actions shown in the
  live Controls page. It also defines beacon, undo/redo, and brush/line/plane/box
  actions, but `main.cpp` does not yet execute those systems and they are
  intentionally absent from the playable Controls list.

### Adventure journal and building foundation

- New `adventure-v1` worlds use balanced, highlands, or archipelago terrain and
  persist 12 deterministic landmarks (two of each of six original kinds).
  Landmark templates apply only after a region-storage miss, so saved sections
  and edits are never overwritten. Classic `natural-v2` worlds receive no
  retroactive landmarks.
- The journal records 8 biome types, landmark discoveries, travel distance,
  building facts, challenge completions/unlocks, tutorial step, and up to 100
  photo records. A landmark needs one second within 28 blocks while its exact
  section revision is visible on the GPU.
- Twelve challenge definitions and twelve append-only decorative BlockIds are
  present, and reward application is idempotent in `JournalState`. The live
  inventory derives its decoration unlock state from those rewards, displays
  locked entries/reasons, and refreshes after challenge completion.
- `World::applyBlockBatch()`, shape planning for radius-1..3 brush, 64-block
  line, 32x32 plane/box dimensions, player/protection filtering, 4096-block and
  64-section limits, build validation, and expected-value undo/redo (64 commands
  or 16 MiB) are implemented and tested as core APIs.
- These builder APIs are not yet connected to live block-tool execution. The
  creative inventory now has search, categories, lock explanations, paging,
  and hotbar assignment, but shape previews and runtime brush/line/plane/box
  controls remain pending. Beacon movement, objective tracking UI, and the
  six-step Koa tutorial are also not yet live.

### Realistic-but-fast rendering

- Renderer uses an offscreen linear HDR scene pass, a half-resolution sun-shaft
  pass, and one final composite pass.
- The shaft pass projects the actual world-space sun, samples reverse-Z depth,
  and uses 4/8/12 taps for low/medium/high atmosphere quality. The final pass
  composites it with bloom and a restrained corona, then owns the one ACES tone
  map, color grade, and preferred-sRGB output conversion.
- Reverse-Z scene depth at descriptor binding 3 masks final glare behind terrain and world-space clouds.
- `shaders/sky.frag` reconstructs a world-space view ray and applies a low-cost analytical single-scattering approximation:
  - Rayleigh phase for the broad blue dome.
  - Forward Mie/Henyey-Greenstein-style aerosol lobe for warm haze around the sun.
  - elevation-based horizon density, twilight color, world-space sun/moon disks, and procedural night stars.
- One time-derived world-space `sunDir` is shared by the shadow light matrix, voxel lighting, sky sun disk/glow, and final glare.
- `shaders/voxel.frag` includes procedural normal/roughness/specular variation, block-edge ambient/cavity shaping, leaf alpha cutout/translucency, moving water waves and Fresnel highlights, distinct ice response, a low-cost cloud-shadow approximation with matching drift speed, and distance-based aerial perspective. All 38 append-only block layers are recognized; the adventure decorations have their own roughness, metallic/specular, emissive, glass-like, and foliage responses.
- World-space cloud geometry uses reserved material `65535` in an independent mesh/buffer around Y 194..220. Its asynchronously generated vertices already contain completed whole-cell drift; `AtmosphereState.post.w` carries that completed distance so the vertex shader applies only continuously accumulated residual drift without a modulo rollover or terrain remesh.
- Cloud generation uses world-coordinate density, adopts only the latest
  generation token, retains the previous moving mesh until replacement, and is
  capped at 120k vertices / 5 MiB with one coarser-cell retry. Cloud refreshes
  never dirty terrain sections or terrain GPU revisions.
- The sky pass intentionally contains no cloud texture/noise, preventing clouds from sticking to the camera or leaking into water/horizon pixels.
- Shadow map size remains 1024. Stable raster/RT-like effects are preferred over expensive full ray tracing.

Descriptor ABI used by the combined render set:

```text
0 block texture array
1 shadow map
2 HDR scene color
3 reverse-Z scene depth
4 OverlayState UBO (416-byte std140)
5 AtmosphereState UBO (80-byte std140)
6 half-resolution sun-shaft sampler
```

The 240-byte push-constant block remains unchanged.

### Automatic weather and procedural audio

- `WeatherController` deterministically cycles clear (6-10 min), cloudy
  (4-7 min), gentle rain (2-4 min), and clearing (3-5 min). Cloud/rain envelopes
  blend smoothly; wetness rises over 25 seconds of rain and dries over 150
  seconds. Phase progress and wetness are saved in the session.
- Shaders render world-anchored rain streaks, darker/lower-roughness wet blocks,
  water ripples, and a low-probability clearing rainbow in world space. Weather
  update pauses outside `Playing`.
- The XAudio2 engine procedurally synthesizes UI cues, material-specific block
  placement/removal, wind, rain, and a soft music bed. It bundles no third-party
  game audio. Initialization now establishes a COM apartment, tries the default
  mastering voice and then enumerated active render endpoints, and reports exact
  HRESULT diagnostics. Partial source-voice failures roll back atomically so a
  later retry is safe; complete initialization failure still degrades to silence.

### Photo capture foundation

- `F6` enters a 64-block-radius free camera and freezes live player/time/weather
  simulation; leaving returns to the unmodified world state. `F2` captures in
  play or photo mode, while `Shift+F2` requests 2x.
- `VulkanRenderer::requestScreenshot()` queues the next fully composited,
  post-tone-map framebuffer instead of capturing the linear HDR scene before
  its final color grade or HUD decision.
- Photo requests default to a clean capture. For the exact copied frame the
  renderer substitutes a no-UI overlay mode, so the gameplay HUD and Photo
  Mode control strip stay visible on screen normally but are absent from the
  published PNG.
- The GPU copies at native framebuffer size into one host-coherent staging
  buffer. After the following frame fence, only the byte copy is performed on
  the main thread; Windows Imaging Component PNG compression and atomic
  `.tmp` publication run on `ScreenshotService`'s worker.
- Capture is capped at 7680x4320, only one request may be active, and unsupported
  surface formats, allocation errors, or WIC failures become a queryable failed
  result without stopping rendering. A requested 2x shot currently falls back
  to native resolution and reports that fallback explicitly rather than
  rebuilding live render targets or risking a VRAM spike.
- Successful captures are written below the active world's `photos` directory
  and then committed to the journal with position, world time, biome, nearby
  landmark, home distance, and beacon proximity metadata. The journal limit is
  100 records.
- The controller implements FOV 30-90, exposure -2..+2 EV, preview time/weather,
  and exact snapshot restoration, but the current runtime UI does not expose
  controls for those values. 320x180 thumbnail generation and a photo gallery
  are not implemented yet.

### Streaming, persistence, and responsiveness

- `AdventureWorldGenerator` wraps each terrain preset with an optional persisted landmark manifest. Classic worlds omit the manifest and remain terrain-identical; adventure worlds apply deterministic landmark templates only after a storage miss, so restored sections and player edits are never overwritten.
- The active generator uses shared, low-frequency domain-warped continental/uplift/erosion fields. Ocean shelves, beaches, plains, rolling hills, eroded ridges, and mountains blend continuously instead of switching height formulas at biome boundaries.
- Meandering zero-contour rivers use a widened smooth bank transition and attenuated mountain carving. True trilinear 3D value noise drives sealed cheese caves, intersecting tunnel fields, caverns, ravines, and aquifers.
- Deterministic terrain tests sample Y 37..220 for the regression seed, with a maximum one-block neighbor step of 6. Full-detail terrain and tree canopies fit generated section Y -2..7.
- Missing sections load from region storage before deterministic generation; block edits survive restart.
- Missing or corrupt section files safely fall back to deterministic generation.
- Region saves write a temporary file and replace the prior section atomically with write-through semantics on Windows, avoiding a delete-before-rename data-loss window.
- Setting a block to its existing value does not increment revision, schedule a save, or rebuild a mesh.
- Mesh generation and upload work are gated by frame cost. Heavy frames can skip mesh work, and ordinary combined mesh uploads wait for light frames. The initial 150 ms warmup batches all completed sections into one upload instead of repeatedly uploading a growing combined mesh.
- Full uploads build CPU-mirrored per-section vertex/index/shadow slots with proportional and minimum spare capacity. Normal creative edits update one slot after one frame-fence wait, fill unused index space with degenerate triangles, and preserve those CPU mirrors for fullscreen/surface recreation instead of copying the whole scene on every click.
- Horizontal movement predicts the travel direction: normal movement prefetches
  one section ahead, while fast Flying movement prefetches two whether Boost or
  the forward double tap activated it. A cached 3x3 height probe grid extends
  beyond each column edge and selects a conservatively padded surface/tree
  section band for both the distant view and forward rim, so Y 200+ peaks and
  cross-boundary canopies are retained while deep caves remain near-field work.
- Height-band results are cached by X/Z section and pruned outside bounded current/predicted windows. Full cave detail is limited to radius 2; farther columns keep their padded visible band, cutting initial and per-step generation without flattening distant mountains.
- A 3x3-column, three-section-tall flight bubble follows the current and predicted centers. It also refreshes when the player's vertical section changes, so solid-unloaded collision does not impose an artificial flight ceiling above terrain.
- A streaming-window change now rebuilds and re-sorts the pending mesh queue instead of preserving its obsolete order. Dirty and near-current meshes remain highest priority, then the predicted forward window; queued work that has fallen behind or left the wanted set is discarded before launch.
- Predictive flight shortens the light-frame upload batch from 64 sections / 0.65 seconds to 32 sections / 0.45 seconds. If collision reaches a section that is not yet uploaded, the temporary safety stop permits one bounded job on a heavy frame and uses a 16-section / 0.20-second deadline; only after that wait may it perform a heavy-frame emergency upload to release the stop. Ordinary predictive uploads never pile onto a >23 ms frame. Even without a collision stop, sustained heavy frames still launch one job every 0.15 seconds rather than starving the queue indefinitely.
- Long creative flights keep the world cache bounded: view, render-cache, mesh-build, and save-in-flight sections are retained; only clean ready sections with no external owner are unloaded. Movement refreshes remove at most 256 at once and the once-per-second maintenance pass removes at most 64, avoiding both unbounded RAM growth and a large cleanup stall.
- The window title includes `world N` so resident world-section count can be watched during streaming tests.
- The shadow pass reuses scene vertices and uploads only near-field shadow indices.
- Runtime adaptive quality watches FPS and spike windows, lowers runtime shadow strength conservatively, respects the user's requested ceiling, and avoids reacting while streaming is active. Fullscreen/surface recreation resets frame measurements and restores the requested quality so display-mode transition time is not mistaken for sustained GPU load.
- Disabling procedural PBR skips its normal perturbation, macro-noise, edge, and cavity work. Disabling shadows skips both PCF sampling and moving cloud-shadow noise; those shadow samples are also skipped at night, while the shadow target remains cleared to a defined depth before any possible sampling.
- The normal HUD gates crosshair and hotbar shape work to their small screen regions instead of evaluating every rounded slot across all 1440p pixels.
- The Vulkan renderer intentionally uses one frame in flight for stable ownership of shared scene, depth, and shadow images.
- Renderer recreation or frame submission/presentation failures are logged and return a nonzero process code instead of being reported as a clean exit.

## Required Sky/Sun Model

The fundamental model is:

```text
worldClock.ticks() -> sunDir
camera basis + screen pixel -> rayDir
dot(rayDir, sunDir) -> scattering / sun disk / glow / glare
```

Do not reintroduce `stableSunScreen`, pitch-stabilized coordinates, screen-UV sun disks, or camera-relative fake suns. If the sky feels inverted or attached to the mouse, inspect the projection Y flip, camera basis, and shared push-constant layout first.

## User Preference Notes

다윤 wants:

- Beautiful, bright, scenic, realistic-looking voxel landscapes.
- Fullscreen presentation with an understandable in-game settings panel.
- Creative flying, fast block editing, a visible hotbar, and direct time controls.
- Wide view distance without Windows “Not Responding” or long upload stalls.
- Sunlight, shadows, water, clouds, and atmosphere that feel like a shader pack but remain practical on RTX 4060-class hardware.
- A sky, sun, and clouds that feel anchored to the world rather than to mouse motion.

If a visual change conflicts with responsiveness, prefer a balanced, configurable implementation and document the tradeoff.

## Known Cautions

- The visible sky gradient changes with pitch because the player is looking at a different part of the world-space dome. That is correct.
- Vulkan terrain projection flips clip-space Y; both `sky.frag` and `final.frag` must flip reconstructed `ndc.y` to match.
- Push-constant layouts must remain identical across C++ and every shader using them.
- Final depth sampling is descriptor binding 3, the overlay UBO is binding 4,
  the 80-byte atmosphere UBO is binding 5, and the sun-shaft sampler is binding
  6. Keep descriptor layouts, pools, barriers, and shader declarations
  synchronized.
- Fullscreen changes currently rebuild the renderer rather than performing a small in-place swapchain recreation. Preserve texture/mesh restoration and check the runtime log if this path changes.
- Cloud geometry is deliberately simple. Improve world-space placement, silhouettes, or material lighting before considering a different representation.
- Runtime stutters usually come from world streaming, mesh rebuilds, or GPU upload pacing. Inspect those systems before reducing visual quality globally.
- `natural-v2` is adopted as a Classic catalog world without terrain
  regeneration. Old `%LOCALAPPDATA%\KoaVoxel\worlds\default` sections stay
  hidden and preserved; mixing those whole-section saves with the current
  generator would create boundary cliffs.
- The current menu text is ASCII and the world/tutorial/photo/build-tool
  controls are intentionally partial. Do not describe DirectWrite Korean UI,
  arbitrary live world switching/creation, live large-edit tools,
  beacon/objective interaction, photo thumbnails, or photo preview controls as
  completed. Creative-inventory search/categories/locks/hotbar assignment and
  the active gameplay control-remapping page are implemented.
- A renderer ABI change such as expanding `OverlayState` should be followed by
  a clean-first Release rebuild if incremental Ninja/MSVC dependency tracking
  leaves an older object; mismatched UBO size appears as blank new UI fields.
