struct FrameUniform {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    view: mat4x4<f32>,
    cam_pos_and_day: vec4<f32>,
    cam_forward: vec4<f32>,
    cam_right_scaled: vec4<f32>,
    cam_up_scaled: vec4<f32>,
    sun_dir_and_time: vec4<f32>,
    sun_color_and_intensity: vec4<f32>,
    sky_zenith_and_fog: vec4<f32>,
    sky_horizon_and_exposure: vec4<f32>,
    screen_size_and_inv: vec4<f32>,
    render_flags_0: vec4<f32>,
    render_flags_1: vec4<f32>,
};

struct ShadowUniform {
    cascade_vp: array<mat4x4<f32>, 3>,
    cascade_splits: vec4<f32>,
    shadow_params: vec4<f32>,
};

struct AtmosphereUniform {
    weather: vec4<f32>,
    cloud: vec4<f32>,
    lighting: vec4<f32>,
    water: vec4<f32>,
    post: vec4<f32>,
};

struct PassParams {
    data0: vec4<f32>,
    data1: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: FrameUniform;
@group(0) @binding(1) var<uniform> shadow: ShadowUniform;
@group(0) @binding(2) var<uniform> atmo: AtmosphereUniform;

@group(1) @binding(0) var albedo_tex: texture_2d_array<f32>;
@group(1) @binding(1) var normal_tex: texture_2d_array<f32>;
@group(1) @binding(2) var orm_tex: texture_2d_array<f32>;
@group(1) @binding(3) var block_sampler: sampler;
@group(1) @binding(4) var shadow_map: texture_depth_2d_array;
@group(1) @binding(5) var shadow_sampler: sampler_comparison;

struct EntityIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
};

struct EntityOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) view_depth: f32,
};

struct FragmentOut {
    @location(0) hdr_color: vec4<f32>,
    @location(1) normal_rough: vec4<f32>,
};

const PI: f32 = 3.14159265359;

@vertex
fn vs_entity(in: EntityIn) -> EntityOut {
    let view_pos = frame.view * vec4<f32>(in.pos, 1.0);
    var out: EntityOut;
    out.clip_pos = frame.view_proj * vec4<f32>(in.pos, 1.0);
    out.world_pos = in.pos;
    out.normal = in.normal;
    out.color = in.color;
    out.view_depth = -view_pos.z;
    return out;
}

@fragment
fn fs_entity(in: EntityOut) -> FragmentOut {
    let n = normalize(in.normal);
    let albedo = in.color.rgb;
    let emission = in.color.a;
    let daylight = clamp(frame.cam_pos_and_day.w, 0.0, 1.0);
    let sun_dir = normalize(frame.sun_dir_and_time.xyz);
    let moon_dir = normalize(-sun_dir + vec3<f32>(0.06, 0.04, -0.05));
    let view_dir = normalize(frame.cam_pos_and_day.xyz - in.world_pos);
    let view_ray = -view_dir;

    let sun_col = frame.sun_color_and_intensity.rgb * frame.sun_color_and_intensity.w;
    let sky_col = frame.sky_zenith_and_fog.rgb;
    let horizon_col = frame.sky_horizon_and_exposure.rgb;

    // Simple 1-tap shadow lookup for entities
    var csm_vis = 1.0;
    if frame.render_flags_0.x > 0.5 && daylight > 0.04 {
        let c_idx = i32(select(1, 0, in.view_depth < shadow.cascade_splits.x));
        let bias_wp = in.world_pos + n * 0.06;
        let lclip = shadow.cascade_vp[c_idx] * vec4<f32>(bias_wp, 1.0);
        let ndc = lclip.xyz / max(lclip.w, 0.0001);
        let suv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        let in_bounds = suv.x > 0.002 && suv.x < 0.998 && suv.y > 0.002 && suv.y < 0.998 && ndc.z > 0.0 && ndc.z < 1.0;
        let tap = textureSampleCompareLevel(shadow_map, shadow_sampler, clamp(suv, vec2<f32>(0.001), vec2<f32>(0.999)), c_idx, clamp(ndc.z - 0.0005, 0.0, 1.0));
        csm_vis = select(1.0, tap, in_bounds);
    }

    let ndl = max(dot(n, sun_dir), 0.0);
    let direct = (albedo / PI) * sun_col * ndl * csm_vis * smoothstep(-0.02, 0.12, sun_dir.y);
    let moon_ndl = max(dot(n, moon_dir), 0.0);
    let night_w = clamp(1.0 - smoothstep(0.08, 0.42, daylight), 0.0, 1.0);
    let moon = (albedo / PI) * vec3<f32>(0.18, 0.25, 0.42) * moon_ndl * night_w;

    let hemi = 0.5 + 0.5 * n.y;
    let sky_amb = mix(horizon_col * 0.55, sky_col * 0.85, hemi);
    let ground_amb = mix(vec3<f32>(0.04, 0.05, 0.04), vec3<f32>(0.22, 0.24, 0.16), daylight);
    let ambient = albedo * (sky_amb * 0.68 + ground_amb * 0.42);
    let emit = albedo * emission;

    var color = direct + moon + ambient + emit;

    let dist = length(frame.cam_pos_and_day.xyz - in.world_pos);
    let horiz_dist = length(in.world_pos.xz - frame.cam_pos_and_day.xz);
    let render_dist = max(atmo.post.y, 96.0);
    let edge_fade = smoothstep(render_dist * 0.68, render_dist * 0.96, horiz_dist);
    let fog_amt = clamp(max(1.0 - exp(-max(dist - 36.0, 0.0) * 0.00046 * frame.sky_zenith_and_fog.w), edge_fade), 0.0, 1.0);

    let zenith_blend = pow(clamp(view_ray.y, 0.0, 1.0), 0.44);
    let fog_col = mix(
        mix(vec3<f32>(0.032, 0.045, 0.088), vec3<f32>(0.005, 0.009, 0.028), zenith_blend),
        mix(horizon_col, sky_col, zenith_blend),
        daylight,
    );
    color = mix(color, fog_col, fog_amt);

    var out: FragmentOut;
    out.hdr_color = vec4<f32>(max(color, vec3<f32>(0.0)), 1.0);
    out.normal_rough = vec4<f32>(n * 0.5 + 0.5, 0.65);
    return out;
}
