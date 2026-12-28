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
    gate_signal: vec4<f32>,
};

struct AtmosphereUniform {
    weather: vec4<f32>,
    cloud: vec4<f32>,
    lighting: vec4<f32>,
    water: vec4<f32>,
    post: vec4<f32>,
};

struct ChunkFadeUniform {
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: FrameUniform;
@group(0) @binding(1) var<uniform> atmo: AtmosphereUniform;
@group(0) @binding(2) var hdr_opaque_copy: texture_2d<f32>;
@group(0) @binding(3) var scene_depth: texture_depth_2d;
@group(0) @binding(4) var albedo_tex: texture_2d_array<f32>;
@group(0) @binding(5) var linear_sampler: sampler;
@group(0) @binding(6) var block_sampler: sampler;

@group(1) @binding(0) var<uniform> chunk_draw: ChunkFadeUniform;

struct VertexIn {
    @location(0) pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) packed: u32,
};

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) normal_idx: u32,
    @location(3) sky_light: f32,
    @location(4) block_light: f32,
    @location(5) @interpolate(flat) block_id: u32,
    @location(6) @interpolate(flat) tex_layer: u32,
};

const PI: f32 = 3.14159265359;

fn face_normal(idx: u32) -> vec3<f32> {
    switch idx {
        case 0u: { return vec3<f32>(1.0, 0.0, 0.0); }
        case 1u: { return vec3<f32>(-1.0, 0.0, 0.0); }
        case 2u: { return vec3<f32>(0.0, 1.0, 0.0); }
        case 3u: { return vec3<f32>(0.0, -1.0, 0.0); }
        case 4u: { return vec3<f32>(0.0, 0.0, 1.0); }
        default: { return vec3<f32>(0.0, 0.0, -1.0); }
    }
}

fn hash12(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn value_noise2(p: vec2<f32>) -> f32 {
    let i = floor(p);
    var f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    let a = hash12(i);
    let b = hash12(i + vec2<f32>(1.0, 0.0));
    let c = hash12(i + vec2<f32>(0.0, 1.0));
    let d = hash12(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

/// Slope of the open water: six wave trains bent by drifting currents so crests never line up in a grid.
/// Short waves calm down with distance, where they would only shimmer.
fn wave_slope(p: vec2<f32>, t: f32, dist: f32) -> vec2<f32> {
    let bend = value_noise2(p * 0.11 + vec2<f32>(t * 0.05, -t * 0.03)) * 6.0;
    let stir = value_noise2(p * 0.34 + vec2<f32>(-t * 0.09, t * 0.07)) * 4.5;
    let calm = mix(0.45, 1.25, value_noise2(p * 0.023 + vec2<f32>(t * 0.02, 4.0)));
    var waves = array<vec4<f32>, 6>(
        vec4<f32>(0.91, 0.41, 0.42, 0.34), vec4<f32>(-0.34, 0.94, 0.71, 0.32), vec4<f32>(0.62, -0.78, 1.17, 0.30),
        vec4<f32>(-0.86, -0.51, 1.93, 0.27), vec4<f32>(0.17, 0.98, 3.13, 0.24), vec4<f32>(0.98, -0.20, 4.90, 0.20),
    );
    var s = vec2<f32>(0.0);
    for (var i = 0; i < 6; i++) {
        let w = waves[i];
        let phase = dot(w.xy, p) * w.z + t * (0.7 + sqrt(w.z) * 1.25) + bend * (0.5 + 0.12 * f32(i)) + stir * 0.22 * f32(i);
        s += w.xy * cos(phase) * w.w * (1.0 - smoothstep(70.0 / w.z, 190.0 / w.z, dist));
    }
    return s * calm;
}

fn water_normal(wp: vec3<f32>, geom_n: vec3<f32>, t: f32, precip: f32, amp: f32) -> vec3<f32> {
    let p = wp.xz;
    let slope = wave_slope(p, t, distance(wp, frame.cam_pos_and_day.xyz));
    var dx = -slope.x;
    var dz = -slope.y;

    // Rain ripples
    if precip > 0.01 {
        let cell = floor(p * 0.85);
        let lp = fract(p * 0.85) - 0.5;
        let phase = fract(t * 1.15 + hash12(cell) * 7.3);
        let r = length(lp);
        let ring = sin((r - phase * 0.45) * 34.0) * exp(-abs(r - phase * 0.45) * 14.0) * (1.0 - phase);
        dx += lp.x * ring * precip * 0.45;
        dz += lp.y * ring * precip * 0.45;
    }

    if abs(geom_n.y) > 0.5 {
        return normalize(vec3<f32>(dx * 0.11 * amp, geom_n.y, dz * 0.11 * amp));
    }
    return normalize(geom_n + vec3<f32>(dx, 0.0, dz) * 0.06 * amp);
}

/// Distance to the nearest seam between irregular plates (0 on the seam).
fn plate_seams(p: vec2<f32>) -> f32 {
    let base = floor(p);
    var near = 9.0;
    var second = 9.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let cell = base + vec2<f32>(f32(x), f32(y));
            let point = cell + vec2<f32>(hash12(cell), hash12(cell + 31.7)) * 0.9;
            let d = distance(p, point);
            if d < near {
                second = near;
                near = d;
            } else if d < second {
                second = d;
            }
        }
    }
    return second - near;
}

fn caustic_pattern(p: vec2<f32>, t: f32) -> f32 {
    let p1 = p * 0.85 + vec2<f32>(t * 0.18, -t * 0.12);
    let p2 = p * 1.15 + vec2<f32>(-t * 0.14, t * 0.21);
    let c1 = abs(sin(p1.x + sin(p1.y * 1.3)) + cos(p1.y + cos(p1.x * 1.2)));
    let c2 = abs(sin(p2.x * 1.2 - cos(p2.y)) + cos(p2.y * 1.1 + sin(p2.x)));
    let v = 1.0 - clamp(min(c1, c2) * 0.48, 0.0, 1.0);
    return pow(v, 3.2);
}

fn bayer4x4(pos: vec2<i32>) -> f32 {
    let x = u32(pos.x) & 3u;
    let y = u32(pos.y) & 3u;
    let a = x ^ y;
    let b0 = ((a & 1u) << 3u) | ((y & 1u) << 2u);
    let b1 = (((a >> 1u) & 1u) << 1u) | ((y >> 1u) & 1u);
    return (f32(b0 | b1) + 0.5) / 16.0;
}

fn compute_sky_fog_color(view_ray: vec3<f32>, sun_dir: vec3<f32>, day: f32) -> vec3<f32> {
    let upward = clamp(view_ray.y, 0.0, 1.0);
    let horizon_band = exp(-abs(view_ray.y) * 6.0);
    let sun_lift = sun_dir.y;
    let twilight = smoothstep(-0.22, 0.08, sun_lift) * (1.0 - smoothstep(0.15, 0.50, sun_lift));
    let overcast = clamp(atmo.weather.x * 0.58 + atmo.weather.y * 0.42, 0.0, 1.0);

    let night_horizon = vec3<f32>(0.032, 0.045, 0.088);
    let night_zenith = vec3<f32>(0.005, 0.009, 0.028);
    let zenith_blend = pow(upward, 0.44);
    var fog = mix(
        mix(night_horizon, night_zenith, zenith_blend),
        mix(frame.sky_horizon_and_exposure.rgb, frame.sky_zenith_and_fog.rgb, zenith_blend),
        day,
    );

    let sun_dot = max(dot(view_ray, sun_dir), 0.0);
    let sunset_fwd = pow(sun_dot, 3.5);
    fog += vec3<f32>(1.0, 0.34, 0.14) * twilight * horizon_band * (0.14 + sunset_fwd * 0.42);

    let overcast_col = mix(vec3<f32>(0.24, 0.30, 0.38), vec3<f32>(0.34, 0.40, 0.48), upward);
    fog = mix(fog, overcast_col * mix(0.28, 0.96, day), overcast * 0.46);

    let sun_col = frame.sun_color_and_intensity.rgb * frame.sun_color_and_intensity.w;
    fog += sun_col * pow(sun_dot, 8.0) * 0.12 * day;
    return fog;
}

fn sky_fallback(rd: vec3<f32>, sun_dir: vec3<f32>, day: f32) -> vec3<f32> {
    let up = clamp(rd.y, 0.0, 1.0);
    let sky = mix(frame.sky_horizon_and_exposure.rgb, frame.sky_zenith_and_fog.rgb, pow(up, 0.5));
    let night_sky = mix(vec3<f32>(0.03, 0.045, 0.09), vec3<f32>(0.008, 0.015, 0.04), pow(up, 0.5));
    var col = mix(night_sky, sky, day);
    let sun_dot = max(dot(rd, sun_dir), 0.0);
    col += frame.sun_color_and_intensity.rgb * pow(sun_dot, 32.0) * 0.45 * day;
    return col;
}

@vertex
fn vs_water(in: VertexIn) -> VertexOut {
    let n_idx = in.packed & 0x7u;
    let sky_q = (in.packed >> 5u) & 0xFu;
    let blk_q = (in.packed >> 9u) & 0xFu;
    let blk_id = (in.packed >> 13u) & 0xFFu;
    let tex_layer = (in.packed >> 21u) & 0x1FFu;

    // Waves live in the normals alone: moving the corners of merged quads would tear slits between them.
    let wp = in.pos;

    var out: VertexOut;
    out.clip_pos = frame.view_proj * vec4<f32>(wp, 1.0);
    out.world_pos = wp;
    out.uv = in.uv;
    out.normal_idx = n_idx;
    out.sky_light = f32(sky_q) / 15.0;
    out.block_light = f32(blk_q) / 15.0;
    out.block_id = blk_id;
    out.tex_layer = tex_layer;
    return out;
}

fn is_water_block(id: u32) -> bool {
    return id == 5u || (id >= 64u && id <= 71u);
}

fn is_lava_block(id: u32) -> bool {
    return id >= 72u && id <= 80u;
}

@fragment
fn fs_water(in: VertexOut, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
    let screen_dims = frame.screen_size_and_inv.xy;
    let screen_uv = clamp(in.clip_pos.xy * frame.screen_size_and_inv.zw, vec2<f32>(0.001), vec2<f32>(0.999));
    let px = clamp(vec2<i32>(in.clip_pos.xy), vec2<i32>(0), vec2<i32>(screen_dims) - 1);

    var geom_n = face_normal(in.normal_idx);
    if !is_front {
        geom_n = -geom_n;
    }

    let t = frame.sun_dir_and_time.w;
    let day = clamp(frame.cam_pos_and_day.w, 0.0, 1.0);
    let sun_dir = normalize(frame.sun_dir_and_time.xyz);
    let view_dir = normalize(frame.cam_pos_and_day.xyz - in.world_pos);
    let water_q = frame.render_flags_0.y;
    let precip = clamp(atmo.weather.y, 0.0, 1.0);

    let bg_depth = textureLoad(scene_depth, px, 0);
    var bg_wp = in.world_pos - view_dir * 45.0;
    var water_thickness = 32.0;
    if bg_depth > 0.00001 {
        let ndc = vec2<f32>(screen_uv.x * 2.0 - 1.0, 1.0 - screen_uv.y * 2.0);
        let wp_h = frame.inv_view_proj * vec4<f32>(ndc, bg_depth, 1.0);
        bg_wp = wp_h.xyz / max(wp_h.w, 1e-6);
        water_thickness = max(length(bg_wp - in.world_pos), 0.01);
    }

    let chunk_fade = clamp(chunk_draw.params.x, 0.0, 1.0);
    if chunk_fade < 0.995 {
        if chunk_fade <= 0.01 || bayer4x4(px) > chunk_fade {
            discard;
        }
    }

    // Molten Lava path (72..=80)
    if is_lava_block(in.block_id) {
        // Dark plates drift apart over bright melt; on falls everything pours downward instead.
        let falls = abs(geom_n.y) < 0.5;
        var p = in.world_pos.xz * 0.36 + vec2<f32>(t * 0.020, -t * 0.014);
        if falls {
            p = vec2<f32>((in.world_pos.x + in.world_pos.z) * 0.62, in.world_pos.y * 0.26 + t * 0.34);
        }
        let stir = vec2<f32>(value_noise2(p * 1.7 + vec2<f32>(t * 0.05, 3.0)), value_noise2(p * 1.7 + vec2<f32>(9.0, -t * 0.04))) - 0.5;
        let seams = plate_seams(p + stir * 0.55);
        let surge = value_noise2(p * 0.45 + vec2<f32>(-t * 0.06, t * 0.045));
        let tex_col = textureSampleLevel(albedo_tex, block_sampler, in.uv, i32(in.tex_layer), 0.0);
        let grain = dot(tex_col.rgb, vec3<f32>(0.3, 0.59, 0.11));
        let width = mix(0.10, 0.42, smoothstep(0.30, 0.80, surge)) + select(0.0, 0.12, falls);
        let heat = clamp(1.0 - smoothstep(width * 0.25, width, seams) + (surge - 0.45) * 0.35 + (grain - 0.5) * 0.18, 0.0, 1.0);
        let melt = mix(vec3<f32>(0.95, 0.12, 0.008), vec3<f32>(1.0, 0.62, 0.12), heat * heat);
        let plate = vec3<f32>(0.075, 0.032, 0.026) * (0.6 + grain * 0.9) + vec3<f32>(0.34, 0.035, 0.004) * (0.35 + surge * 0.65);
        var col = mix(plate, melt * (1.0 + heat * 1.1), smoothstep(0.12, 0.55, heat));
        let horiz_dist = length(in.world_pos.xz - frame.cam_pos_and_day.xz);
        let render_dist = max(atmo.post.y, 96.0);
        let edge_fade = smoothstep(render_dist * 0.68, render_dist * 0.96, horiz_dist);
        let fade_mist = (1.0 - chunk_fade) * 0.85;
        let fog_col = compute_sky_fog_color(-view_dir, sun_dir, day);
        col = mix(col, fog_col, clamp(max(edge_fade, fade_mist), 0.0, 1.0));
        return vec4<f32>(max(col, vec3<f32>(0.0)), 1.0);
    }

    // Glass / Ice / Clear Glass / Portal path
    if !is_water_block(in.block_id) {
        let is_rift_portal = in.block_id == 62u;
        let is_aether_portal = in.block_id == 63u;
        let resonance = abs(frame.gate_signal.w)
            * (1.0 - smoothstep(2.5, 3.4, distance(in.world_pos, frame.gate_signal.xyz)));
        var sample_uv = in.uv;
        if is_rift_portal || is_aether_portal {
            let d = sample_uv - vec2<f32>(0.5, 0.5);
            let r = length(d);
            let ang = atan2(d.y, d.x) + t * mix(0.18, 2.2, resonance) - r * 7.5;
            sample_uv = clamp(vec2<f32>(0.5, 0.5) + vec2<f32>(cos(ang), sin(ang)) * r, vec2<f32>(0.02), vec2<f32>(0.98));
        }
        let tex_col = textureSampleLevel(albedo_tex, block_sampler, sample_uv, i32(in.tex_layer), 0.0);
        let refract_uv = clamp(screen_uv + geom_n.xz * 0.010, vec2<f32>(0.002), vec2<f32>(0.998));
        let bg = textureSampleLevel(hdr_opaque_copy, linear_sampler, refract_uv, 0.0).rgb;
        let ndv = max(dot(geom_n, view_dir), 0.0);
        let fresnel = 0.04 + 0.96 * pow(1.0 - ndv, 4.5);
        let refl = sky_fallback(reflect(-view_dir, geom_n), sun_dir, day);
        let tint_amt = select(0.42, 0.18, in.block_id == 59u);
        var emit = select(0.0, select(0.7, 2.2, in.block_id == 27u), in.block_id == 27u || in.block_id == 28u);
        var portal_glow = vec3<f32>(0.0);
        if is_rift_portal {
            let ripple = 0.65 + 0.35 * sin(t * 4.5 + length(in.uv - 0.5) * 18.0);
            emit = 3.2 * ripple;
            portal_glow = vec3<f32>(0.78, 0.24, 1.0) * 1.45 * ripple;
        } else if is_aether_portal {
            let ripple = 0.65 + 0.35 * sin(t * 4.2 + length(in.uv - 0.5) * 16.0);
            emit = 3.1 * ripple;
            portal_glow = vec3<f32>(0.32, 0.88, 1.0) * 1.35 * ripple;
        }
        if is_rift_portal || is_aether_portal {
            emit *= mix(0.06, 1.0, resonance);
            portal_glow *= mix(0.07, 1.0, resonance);
        }
        var col = mix(bg * mix(vec3<f32>(1.0), tex_col.rgb, tint_amt), refl, fresnel * 0.72) + tex_col.rgb * emit * 0.45 + portal_glow;
        if in.block_id == 59u {
            // The frame and glints of clear panes are painted on, lit by the sky and by lamps.
            let lit = vec3<f32>(0.72, 0.78, 0.86) * (0.03 + 0.62 * day * in.sky_light) + vec3<f32>(1.0, 0.72, 0.42) * in.block_light * 0.6;
            col = mix(col, tex_col.rgb * lit, smoothstep(0.16, 0.75, tex_col.a) * 0.92);
        }
        let horiz_dist = length(in.world_pos.xz - frame.cam_pos_and_day.xz);
        let render_dist = max(atmo.post.y, 56.0);
        let edge_fade = smoothstep(render_dist * 0.66, render_dist * 0.96, horiz_dist);
        let fade_mist = (1.0 - chunk_fade) * 0.85;
        let fog_col = compute_sky_fog_color(-view_dir, sun_dir, day);
        col = mix(col, fog_col, clamp(max(edge_fade, fade_mist), 0.0, 1.0));
        return vec4<f32>(max(col, vec3<f32>(0.0)), 1.0);
    }

    // Photorealistic Translucent Water (source & flowing levels 64..=71)
    let flow_shift = select(vec3<f32>(0.0), vec3<f32>(t * 1.4, 0.0, t * 1.4), in.block_id != 5u);
    let n = water_normal(in.world_pos + flow_shift, geom_n, t, precip, atmo.water.z);
    let ndv = max(dot(n, view_dir), 0.001);
    let fresnel = 0.02 + 0.98 * pow(1.0 - ndv, 5.0);

    // Depth-guarded underwater refraction
    let refract_scale = clamp(water_thickness * 0.25, 0.0, 1.0) * 0.022 * clamp(water_q * 0.5, 0.3, 1.0);
    let refr_uv = clamp(screen_uv + n.xz * refract_scale, vec2<f32>(0.002), vec2<f32>(0.998));
    let refr_px = clamp(vec2<i32>(refr_uv * screen_dims), vec2<i32>(0), vec2<i32>(screen_dims) - 1);
    let refr_depth = textureLoad(scene_depth, refr_px, 0);
    // Avoid pulling foreground terrain into refraction
    let use_refr = refr_depth < in.clip_pos.z;
    let final_refr_uv = select(screen_uv, refr_uv, use_refr);
    var underwater_col = textureSampleLevel(hdr_opaque_copy, linear_sampler, final_refr_uv, 0.0).rgb;

    // Animated world-space underwater caustics on sunlit seabed
    if bg_depth > 0.00001 && water_thickness < 22.0 {
        let caust = caustic_pattern(bg_wp.xz + bg_wp.y * 0.2, t);
        let caust_fade = exp(-water_thickness * 0.14) * day * smoothstep(0.02, 0.3, sun_dir.y);
        underwater_col += underwater_col * vec3<f32>(0.45, 0.92, 0.95) * caust * caust_fade * 1.15;
    }

    // Beer-Lambert emerald-turquoise -> deep sapphire absorption
    let absorption = exp(-water_thickness * vec3<f32>(0.34, 0.13, 0.085) * atmo.water.y);
    let deep_scatter = vec3<f32>(0.012, 0.11, 0.17) * mix(0.18, 1.0, day) * in.sky_light;
    let refracted = underwater_col * absorption + deep_scatter * (1.0 - absorption.g);

    // Screen-Space Reflection (SSR) with world-space sky fallback
    let refl_dir = reflect(-view_dir, n);
    var refl_col = sky_fallback(refl_dir, sun_dir, day);
    if water_q > 1.5 && refl_dir.y > -0.35 {
        let ssr_steps = i32(atmo.water.w);
        var ray_p = in.world_pos + n * 0.06;
        var step_len = 0.65;
        for (var s = 0; s < 24; s++) {
            if s >= ssr_steps {
                break;
            }
            ray_p += refl_dir * step_len;
            step_len *= 1.16;
            let clip = frame.view_proj * vec4<f32>(ray_p, 1.0);
            if clip.w <= 0.01 {
                break;
            }
            let r_ndc = clip.xyz / clip.w;
            let r_uv = vec2<f32>(r_ndc.x * 0.5 + 0.5, 0.5 - r_ndc.y * 0.5);
            if r_uv.x < 0.02 || r_uv.x > 0.98 || r_uv.y < 0.02 || r_uv.y > 0.98 || r_ndc.z <= 0.0 {
                break;
            }
            let r_px = clamp(vec2<i32>(r_uv * screen_dims), vec2<i32>(0), vec2<i32>(screen_dims) - 1);
            let scene_z = textureLoad(scene_depth, r_px, 0);
            if scene_z > r_ndc.z && scene_z - r_ndc.z < 0.018 {
                let edge_fade = smoothstep(0.02, 0.12, r_uv.x) * (1.0 - smoothstep(0.88, 0.98, r_uv.x))
                    * smoothstep(0.02, 0.12, r_uv.y) * (1.0 - smoothstep(0.88, 0.98, r_uv.y));
                let ssr_sample = textureSampleLevel(hdr_opaque_copy, linear_sampler, r_uv, 0.0).rgb;
                refl_col = mix(refl_col, ssr_sample, edge_fade * 0.88);
                break;
            }
        }
    }

    // Crisp sun & moon glitter (GGX sparkle)
    let half_vec = normalize(sun_dir + view_dir);
    let sun_spec = pow(max(dot(n, half_vec), 0.0), 260.0) * 5.2 * day * smoothstep(0.0, 0.15, sun_dir.y);
    let sun_sheen = pow(max(dot(n, half_vec), 0.0), 32.0) * 0.42 * day * smoothstep(0.0, 0.15, sun_dir.y);
    let sun_col = frame.sun_color_and_intensity.rgb * frame.sun_color_and_intensity.w;

    // Gentle shoreline contact foam
    let foam_noise = sin(in.world_pos.x * 3.2 + t * 1.6) * cos(in.world_pos.z * 3.1 - t * 1.3) * 0.5 + 0.5;
    let shore_foam = (1.0 - smoothstep(0.02, 0.42, water_thickness)) * smoothstep(0.32, 0.85, foam_noise) * 0.35;

    var water_col = mix(refracted, refl_col, clamp(fresnel * mix(0.65, 1.0, clamp(water_q * 0.5, 0.0, 1.0)), 0.04, 0.96));
    water_col += sun_col * (sun_spec + sun_sheen) * in.sky_light;
    water_col = mix(water_col, vec3<f32>(0.88, 0.95, 0.97) * mix(0.25, 1.0, day), shore_foam);

    // Circular continuous horizon fade matching sky dome + smooth chunk fade mist
    let dist = length(frame.cam_pos_and_day.xyz - in.world_pos);
    let horiz_dist = length(in.world_pos.xz - frame.cam_pos_and_day.xz);
    let render_dist = max(atmo.post.y, 56.0);
    let edge_fade = smoothstep(render_dist * 0.62, render_dist * 0.92, horiz_dist);
    let fade_mist = (1.0 - chunk_fade) * 0.85;
    let base_fog = clamp(1.0 - exp(-max(dist - 36.0, 0.0) * 0.00046 * frame.sky_zenith_and_fog.w), 0.0, 0.85);
    let fog_amt = clamp(max(max(base_fog, edge_fade), fade_mist), 0.0, 1.0);
    let view_ray = -view_dir;
    let fog_col = compute_sky_fog_color(view_ray, sun_dir, day);
    water_col = mix(water_col, fog_col, fog_amt);

    return vec4<f32>(max(water_col, vec3<f32>(0.0)), 1.0);
}
