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

struct AtmosphereUniform {
    weather: vec4<f32>,
    cloud: vec4<f32>,
    lighting: vec4<f32>,
    water: vec4<f32>,
    post: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: FrameUniform;
@group(0) @binding(1) var<uniform> atmo: AtmosphereUniform;
@group(0) @binding(2) var cloud_noise_3d: texture_3d<f32>;
@group(0) @binding(3) var cloud_sampler: sampler;
@group(0) @binding(4) var scene_depth: texture_depth_2d;

struct FullscreenOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_clouds(@builtin(vertex_index) vid: u32) -> FullscreenOut {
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
    return (1.0 - g2) / (4.0 * 3.14159265 * pow(max(0.05, 1.0 + g2 - 2.0 * g * cos_theta), 1.5));
}

fn sample_cloud_density(p: vec3<f32>, coverage: f32, min_y: f32, max_y: f32) -> f32 {
    let h = clamp((p.y - min_y) / max(max_y - min_y, 1.0), 0.0, 1.0);
    // Cumulus vertical height profile: flat-ish soft base, rounded billowing tops
    let height_profile = smoothstep(0.0, 0.22, h) * (1.0 - smoothstep(0.45, 1.0, h));
    if height_profile <= 0.001 {
        return 0.0;
    }

    let t = frame.sun_dir_and_time.w;
    let drift = max(atmo.cloud.y, 0.0) * t * 1.4;
    let coord_base = vec3<f32>(p.x + drift, p.y * 1.15, p.z) * 0.0019;
    let n_base = textureSampleLevel(cloud_noise_3d, cloud_sampler, coord_base, 0.0);

    // Base Perlin-Worley + medium/fine Worley erosion for crisp cumulus edges
    let shape = n_base.r * 0.70 + n_base.g * 0.30;
    let cov_thresh = mix(0.64, 0.34, clamp(coverage, 0.0, 1.0));
    var d = smoothstep(cov_thresh, cov_thresh + 0.26, shape * height_profile + (1.0 - height_profile) * -0.05);
    if d <= 0.001 {
        return 0.0;
    }

    let detail_coord = vec3<f32>(p.x + drift * 1.15, p.y * 1.4, p.z) * 0.0068;
    let n_det = textureSampleLevel(cloud_noise_3d, cloud_sampler, detail_coord, 0.0);
    let erode = (1.0 - n_det.b) * 0.35 + (1.0 - n_det.a) * 0.18;
    d = clamp(d - erode * (1.0 - d * 0.65) * 0.48, 0.0, 1.0);
    return d * 0.85;
}

@fragment
fn fs_clouds(in: FullscreenOut) -> @location(0) vec4<f32> {
    // Only run when Volumetric 3D clouds are selected (cloud_style == 0)
    if frame.render_flags_1.z > 0.5 {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    let ndc = vec2<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0);
    let ray_dir = normalize(
        frame.cam_forward.xyz
            + frame.cam_right_scaled.xyz * ndc.x
            + frame.cam_up_scaled.xyz * ndc.y
    );

    let cam_pos = frame.cam_pos_and_day.xyz;
    let min_y = atmo.cloud.z;
    let max_y = atmo.cloud.w;

    // Intersect world-space cloud slab [min_y, max_y]
    if abs(ray_dir.y) < 0.004 && (cam_pos.y < min_y || cam_pos.y > max_y) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    var t0 = 0.0;
    var t1 = 0.0;
    if abs(ray_dir.y) >= 0.004 {
        let ta = (min_y - cam_pos.y) / ray_dir.y;
        let tb = (max_y - cam_pos.y) / ray_dir.y;
        let t_near = min(ta, tb);
        let t_far = max(ta, tb);
        if t_far <= 0.0 {
            return vec4<f32>(0.0, 0.0, 0.0, 1.0);
        }
        t0 = max(t_near, 0.0);
        t1 = min(t_far, 1800.0);
    } else {
        t0 = 0.0;
        t1 = 1200.0;
    }

    // Clip against scene terrain depth so mountains naturally occlude clouds
    let full_dims = vec2<i32>(textureDimensions(scene_depth));
    let full_coord = clamp(vec2<i32>(in.uv * vec2<f32>(full_dims)), vec2<i32>(0), full_dims - 1);
    let d_ndc = textureLoad(scene_depth, full_coord, 0);
    if d_ndc > 0.00001 {
        let wp_h = frame.inv_view_proj * vec4<f32>(ndc, d_ndc, 1.0);
        let wp = wp_h.xyz / max(wp_h.w, 1e-6);
        let scene_dist = length(wp - cam_pos);
        t1 = min(t1, scene_dist);
    }

    if t1 <= t0 + 0.5 {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    let steps = 36;
    let march_len = min(t1 - t0, 960.0);
    let dt = march_len / f32(steps);
    let jitter = hash12(in.pos.xy + fract(frame.sun_dir_and_time.w) * 17.0);

    let sun_dir = normalize(frame.sun_dir_and_time.xyz);
    let cos_sun = dot(ray_dir, sun_dir);
    let phase = mix(hg_phase(cos_sun, 0.68), hg_phase(cos_sun, -0.25), 0.28);

    let daylight = clamp(frame.cam_pos_and_day.w, 0.0, 1.0);
    let sun_col = frame.sun_color_and_intensity.rgb * frame.sun_color_and_intensity.w;
    let sky_top = frame.sky_zenith_and_fog.rgb;
    let sky_bot = frame.sky_horizon_and_exposure.rgb;

    let coverage = clamp(atmo.cloud.x, 0.0, 1.0);
    let precip = clamp(atmo.weather.y, 0.0, 1.0);

    var accum_rgb = vec3<f32>(0.0);
    var transmittance = 1.0;

    for (var i = 0; i < 36; i++) {
        if transmittance < 0.02 {
            break;
        }
        let t = t0 + (f32(i) + jitter) * dt;
        let p = cam_pos + ray_dir * t;
        let density = sample_cloud_density(p, coverage, min_y, max_y);
        if density > 0.002 {
            // 4-step sun-direction self-shadowing
            var sun_od = 0.0;
            for (var s = 1; s <= 4; s++) {
                let sp = p + sun_dir * (f32(s) * 14.0);
                sun_od += sample_cloud_density(sp, coverage, min_y, max_y) * 14.0;
            }
            let beer = exp(-sun_od * 0.055);
            let powder = 1.0 - exp(-sun_od * 0.13);
            let sun_trans = mix(beer, beer * powder * 1.9, 0.45);

            let h_frac = clamp((p.y - min_y) / max(max_y - min_y, 1.0), 0.0, 1.0);
            let golden = 1.0 - smoothstep(0.05, 0.34, sun_dir.y);
            let rim_warm = mix(vec3<f32>(0.22, 0.28, 0.38), vec3<f32>(0.92, 0.42, 0.24), golden * (1.0 - h_frac * 0.7));
            let amb_col = mix(sky_bot * 0.35, sky_top * 0.65 + rim_warm * daylight, h_frac)
                * mix(0.08, 1.0, daylight)
                * mix(1.0, 0.55, precip);

            let lit_sun = sun_col * sun_trans * (0.24 + phase * 3.6) * smoothstep(-0.04, 0.14, sun_dir.y);
            let sample_col = (amb_col + lit_sun) * mix(1.0, 0.65, precip);

            let step_od = density * dt * 0.036;
            let step_trans = exp(-step_od);
            let integ = (sample_col - sample_col * step_trans);
            accum_rgb += transmittance * integ;
            transmittance *= step_trans;
        }
    }

    // Smooth horizon distance fade so far clouds melt softly into atmospheric haze
    let dist_fade = 1.0 - smoothstep(450.0, 1450.0, t0);
    let final_trans = mix(1.0, transmittance, dist_fade);
    let final_rgb = accum_rgb * dist_fade;

    return vec4<f32>(max(final_rgb, vec3<f32>(0.0)), clamp(final_trans, 0.0, 1.0));
}
