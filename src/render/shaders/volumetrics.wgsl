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

@group(0) @binding(0) var<uniform> frame: FrameUniform;
@group(0) @binding(1) var<uniform> shadow: ShadowUniform;
@group(0) @binding(2) var<uniform> atmo: AtmosphereUniform;
@group(0) @binding(3) var scene_depth: texture_depth_2d;
@group(0) @binding(4) var shadow_map: texture_depth_2d_array;
@group(0) @binding(5) var shadow_sampler: sampler_comparison;

struct FullscreenOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_volumetrics(@builtin(vertex_index) vid: u32) -> FullscreenOut {
    let x = f32((vid << 1u) & 2u);
    let y = f32(vid & 2u);
    var out: FullscreenOut;
    out.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
}

fn hash12(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn hg_phase(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    return (1.0 - g2) / (4.0 * 3.14159265 * pow(max(0.08, 1.0 + g2 - 2.0 * g * cos_theta), 1.5));
}

fn volume_shadow_layer(wp: vec3<f32>, c: i32) -> f32 {
    let light_clip = shadow.cascade_vp[c] * vec4<f32>(wp, 1.0);
    let ndc = light_clip.xyz / max(light_clip.w, 0.0001);
    let suv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let valid = suv.x > 0.002 && suv.x < 0.998 && suv.y > 0.002 && suv.y < 0.998 && ndc.z > 0.0 && ndc.z < 1.0;
    let vis = textureSampleCompareLevel(
        shadow_map,
        shadow_sampler,
        clamp(suv, vec2<f32>(0.001), vec2<f32>(0.999)),
        c,
        clamp(ndc.z, 0.0, 1.0),
    );
    return select(1.0, vis, valid);
}

fn shadow_at_world(wp: vec3<f32>, depth: f32) -> f32 {
    if frame.render_flags_0.x < 0.5 {
        return 1.0;
    }
    let last = i32(shadow.cascade_splits.w) - 1;
    var layer = 0;
    if depth >= shadow.cascade_splits.x { layer = 1; }
    if depth >= shadow.cascade_splits.y { layer = last; }
    let split = shadow.cascade_splits[layer];
    if depth >= split { return 1.0; }
    let near_vis = volume_shadow_layer(wp, layer);
    let blend = smoothstep(split * 0.82, split, depth);
    var far_vis = 1.0;
    if layer < last && blend > 0.0 {
        far_vis = volume_shadow_layer(wp, layer + 1);
    }
    return mix(near_vis, far_vis, blend);
}

@fragment
fn fs_volumetrics(in: FullscreenOut) -> @location(0) vec4<f32> {
    let godray_q = frame.render_flags_0.z;
    let day = clamp(frame.cam_pos_and_day.w, 0.0, 1.0);
    let sun_dir = normalize(frame.sun_dir_and_time.xyz);
    let sun_lift = smoothstep(-0.04, 0.14, sun_dir.y);

    if godray_q < 0.5 || day < 0.04 || sun_lift < 0.01 {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    let ndc = vec2<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0);
    let ray_dir = normalize(
        frame.cam_forward.xyz
            + frame.cam_right_scaled.xyz * ndc.x
            + frame.cam_up_scaled.xyz * ndc.y
    );

    let full_dims = vec2<i32>(textureDimensions(scene_depth));
    let full_coord = clamp(vec2<i32>(in.uv * vec2<f32>(full_dims)), vec2<i32>(0), full_dims - 1);
    let d_ndc = textureLoad(scene_depth, full_coord, 0);

    var max_dist = 135.0;
    if d_ndc > 0.00001 {
        let wp_h = frame.inv_view_proj * vec4<f32>(ndc, d_ndc, 1.0);
        let wp = wp_h.xyz / max(wp_h.w, 1e-6);
        max_dist = min(length(wp - frame.cam_pos_and_day.xyz), 135.0);
    }

    if max_dist < 1.0 {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    let steps = select(10, 16, godray_q > 1.5);
    let dt = max_dist / f32(steps);
    let jitter = mix(0.30, 0.70, hash12(in.pos.xy));

    let cos_theta = dot(ray_dir, sun_dir);
    let phase = mix(0.08, 1.35, pow(max(cos_theta, 0.0), 4.0) * hg_phase(cos_theta, 0.72));
    let sky_damp = select(0.24, 1.0, d_ndc > 0.00001);
    let glare_scale = select(1.0, 0.35, frame.render_flags_1.w > 0.5);
    let weather_dim = mix(1.0, 0.40, clamp(atmo.weather.x, 0.0, 1.0));

    var accum = 0.0;
    let to_view_depth = dot(ray_dir, frame.cam_forward.xyz);
    for (var i = 0; i < 16; i++) {
        if i >= steps {
            break;
        }
        let t = 0.5 + (f32(i) + jitter) * dt;
        let p = frame.cam_pos_and_day.xyz + ray_dir * t;
        let vis = shadow_at_world(p, t * to_view_depth);
        let height_density = exp(-max(p.y - 56.0, 0.0) * 0.015) * 0.75 + 0.25;
        accum += vis * height_density * dt;
    }

    let sun_col = frame.sun_color_and_intensity.rgb * frame.sun_color_and_intensity.w;
    let golden_boost = mix(1.0, 1.68, 1.0 - smoothstep(0.05, 0.40, sun_dir.y));
    let scatter = (accum / 135.0) * phase * sky_damp * sun_lift * day * weather_dim * glare_scale * atmo.lighting.z;
    return vec4<f32>(max(sun_col * scatter * 0.24 * golden_boost, vec3<f32>(0.0)), 1.0);
}
