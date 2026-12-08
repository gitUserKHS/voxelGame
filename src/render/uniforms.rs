use bytemuck::{Pod, Zeroable};

/// Main per-frame uniform buffer (all `[f32; 4]` / `[[f32; 4]; 4]` for zero WGSL padding bugs).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct FrameUniform {
    pub view_proj: [[f32; 4]; 4],
    pub inv_view_proj: [[f32; 4]; 4],
    pub view: [[f32; 4]; 4],
    /// xyz = camera world pos, w = daylight (0.02..1.0)
    pub cam_pos_and_day: [f32; 4],
    /// xyz = normalized camera forward, w = near_plane
    pub cam_forward: [f32; 4],
    /// xyz = camera right * tan(fov/2) * aspect, w = fov_rad
    pub cam_right_scaled: [f32; 4],
    /// xyz = camera up * tan(fov/2), w = aspect
    pub cam_up_scaled: [f32; 4],
    /// xyz = normalized world sun_dir, w = sky_seconds (monotonic)
    pub sun_dir_and_time: [f32; 4],
    /// rgb = direct sun linear HDR color, w = sun_intensity
    pub sun_color_and_intensity: [f32; 4],
    /// rgb = sky zenith linear color, w = fog_density
    pub sky_zenith_and_fog: [f32; 4],
    /// rgb = sky horizon linear color, w = exposure_ev
    pub sky_horizon_and_exposure: [f32; 4],
    /// xy = width, height, zw = 1/width, 1/height
    pub screen_size_and_inv: [f32; 4],
    /// x = shadow_quality (0..2), y = water_quality (0..2), z = godrays_quality (0..2), w = gtao_enabled (0/1)
    pub render_flags_0: [f32; 4],
    /// x = color_mood (0..2), y = bloom_strength, z = cloud_style (0=vol,1=vox,2=off), w = reduce_glare (0/1)
    pub render_flags_1: [f32; 4],
    /// World position and signed resonance of the one active or charging gateway.
    pub gate_signal: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<FrameUniform>() == 16 * 4 * 3 + 16 * 12);

/// 3-Cascade CSM Shadow uniform buffer.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct ShadowUniform {
    pub cascade_vp: [[[f32; 4]; 4]; 3],
    /// x, y, z = far view-space split distances; w = cascade_count (2 or 3)
    pub cascade_splits: [f32; 4],
    /// x = texel_size_0, y = texel_size_1, z = texel_size_2, w = shadow_strength
    pub shadow_params: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<ShadowUniform>() == 64 * 3 + 32);

/// Weather, cloud, lighting, water, and post-process parameters.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct AtmosphereUniform {
    /// x = cloud_coverage, y = precipitation, z = wetness, w = rainbow_strength
    pub weather: [f32; 4],
    /// x = coverage, y = drift_speed (0.60), z = cloud_min_y (185), w = cloud_max_y (258)
    pub cloud: [f32; 4],
    /// x = mood_id, y = bloom_strength, z = godray_strength, w = gtao_strength
    pub lighting: [f32; 4],
    /// x = water_quality, y = water_clarity, z = wave_amp, w = ssr_steps
    pub water: [f32; 4],
    /// x = exposure_ev, y = reduce_glare, z = underwater_factor, w = voxel_cloud_completed_drift
    pub post: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<AtmosphereUniform>() == 80);

/// Small push-like uniform for shadow cascade index & bloom mip passes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct PassParamsUniform {
    pub data0: [f32; 4],
    pub data1: [f32; 4],
}

/// Per-chunk fade-in uniform (bound via dynamic offset).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct ChunkFadeUniform {
    /// x = fade (0..1), y = is_water (0/1), z,w = reserved
    pub params: [f32; 4],
}

/// Targeted block wireframe highlight uniform.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct WireframeUniform {
    /// xyz = block integer world coords, w = enabled (1.0)
    pub block_pos: [f32; 4],
}

/// GPU world-anchored atmospheric particle parameters.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct ParticleUniform {
    /// x = biome_id as f32, y = daylight, z = rain_precip, w = underwater
    pub params: [f32; 4],
}
