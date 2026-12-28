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

struct ChunkFadeUniform {
    params: vec4<f32>,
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

@group(2) @binding(0) var<uniform> chunk_draw: ChunkFadeUniform;

struct VertexIn {
    @location(0) pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) packed: u32,
};

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) view_depth: f32,
    @location(3) @interpolate(flat) normal_idx: u32,
    @location(4) ao: f32,
    @location(5) sky_light: f32,
    @location(6) block_light: f32,
    @location(7) @interpolate(flat) block_id: u32,
    @location(8) @interpolate(flat) tex_layer: u32,
    @location(9) @interpolate(flat) is_flora: u32,
};

struct FragmentOut {
    @location(0) hdr_color: vec4<f32>,
    @location(1) normal_rough: vec4<f32>,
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

fn face_tangent(idx: u32) -> vec3<f32> {
    switch idx {
        case 0u: { return vec3<f32>(0.0, 0.0, 1.0); }
        case 1u: { return vec3<f32>(0.0, 0.0, -1.0); }
        case 2u: { return vec3<f32>(1.0, 0.0, 0.0); }
        case 3u: { return vec3<f32>(1.0, 0.0, 0.0); }
        case 4u: { return vec3<f32>(-1.0, 0.0, 0.0); }
        default: { return vec3<f32>(1.0, 0.0, 0.0); }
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

fn world_cloud_shadow(wp: vec3<f32>) -> f32 {
    let t = frame.sun_dir_and_time.w;
    let drift_speed = max(atmo.cloud.y, 0.0);
    let q = vec2<f32>(wp.x + t * drift_speed, wp.z) * 0.0085;
    let a = value_noise2(q);
    let b = value_noise2(q * 0.43 + vec2<f32>(19.7, -4.3));
    let c = smoothstep(0.48, 0.78, a * 0.62 + b * 0.38);
    let cov = clamp(atmo.weather.x, 0.0, 1.0);
    let strength = mix(0.14, 0.45, cov) * smoothstep(0.08, 0.80, cov);
    return mix(1.0, 1.0 - strength, c);
}

fn emission_of(id: u32) -> f32 {
    switch id {
        case 14u: { return 6.8; } // GlowCrystal
        case 20u: { return 0.45; } // DiamondOre glint
        case 26u: { return 1.8; } // Moonstone
        case 27u: { return 2.8; } // StarGlass
        case 28u: { return 0.9; } // Tideglass
        case 29u: { return 2.2; } // SunTile
        case 31u: { return 1.1; } // RuneWood
        case 33u: { return 1.4; } // PrismTile
        case 34u: { return 8.5; } // AmberLantern
        case 35u: { return 1.2; } // BloomingVine
        case 36u: { return 0.7; } // Silverleaf
        case 37u: { return 0.55; } // DreamSand
        case 60u: { return 6.2; } // Magma
        case 62u: { return 5.5; } // RiftPortal
        case 63u: { return 5.5; } // AetherPortal
        case 101u: { return 1.4; } // Kiln fire mouth
        case 114u: { return 0.35; } // LitWindow by day; rooms light up at night below
        case 115u: { return 3.4; } // NeonSign
        case 117u: { return 2.2; } // ServerRack
        case 127u: { return 2.6; } // live resonance wire
        case 131u: { return 6.0; } // LampOn
        case 141u, 142u: { return 4.6; } // neon tubes
        case 145u: { return 2.4; } // LiftShaft
        case 146u: { return 9.0; } // Torch
        case 148u: { return 3.6; } // DuskAltar
        case 149u: { return 5.0; } // DuskCore
        case 72u, 73u, 74u, 75u, 76u, 77u, 78u, 79u, 80u: { return 7.5; } // Lava
        default: { return 0.0; }
    }
}

/// Lit rooms behind facade glass: whole windows switch on after dusk, each room with its
/// own lamp color, some staying dark. Purely a function of the world cell.
fn room_light(id: u32, wp: vec3<f32>, n: vec3<f32>, daylight: f32) -> vec3<f32> {
    let office = id == 113u || (id >= 135u && id <= 137u);
    if !(office || id == 114u || id == 138u) {
        return vec3<f32>(0.0);
    }
    let night = 1.0 - smoothstep(0.16, 0.52, daylight);
    if night <= 0.0 {
        return vec3<f32>(0.0);
    }
    let inside = wp - n * 0.4;
    let room = floor(inside / select(vec3<f32>(2.0, 3.0, 2.0), vec3<f32>(3.0, 4.0, 3.0), office));
    let h = hash12(vec2<f32>(room.x * 3.7 + room.y * 17.3, room.z * 5.1 - room.y * 7.9));
    let tone = hash12(vec2<f32>(room.z * 2.9 + room.y * 3.1, room.x * 6.3 + 11.0));
    let share = select(select(0.62, 0.92, id == 114u), 0.44, office);
    let lit = step(h, share) * night;
    let warm = mix(vec3<f32>(1.0, 0.62, 0.28), vec3<f32>(1.0, 0.82, 0.54), tone);
    let color = select(warm, mix(warm, vec3<f32>(0.72, 0.88, 1.0), step(0.66, tone)), office);
    return color * lit * mix(0.55, 1.65, fract(h * 13.7));
}

fn is_leaf_or_flora(id: u32) -> bool {
    return id == 11u
        || id == 24u
        || id == 35u
        || id == 36u
        || id == 39u
        || id == 41u
        || id == 42u
        || id == 43u
        || id == 45u
        || id == 47u
        || (id >= 84u && id <= 95u)
        || (id >= 97u && id <= 99u);
}

fn bayer4x4(pos: vec2<i32>) -> f32 {
    let x = u32(pos.x) & 3u;
    let y = u32(pos.y) & 3u;
    let a = x ^ y;
    let b0 = ((a & 1u) << 3u) | ((y & 1u) << 2u);
    let b1 = (((a >> 1u) & 1u) << 1u) | ((y >> 1u) & 1u);
    return (f32(b0 | b1) + 0.5) / 16.0;
}

fn triplanar_detail(wp: vec3<f32>, n: vec3<f32>) -> f32 {
    let w = pow(abs(n), vec3<f32>(4.0));
    let w_sum = max(w.x + w.y + w.z, 1e-4);
    let nx = value_noise2(wp.zy * 0.24);
    let ny = value_noise2(wp.xz * 0.24);
    let nz = value_noise2(wp.xy * 0.24);
    return (nx * w.x + ny * w.y + nz * w.z) / w_sum;
}

fn compute_sky_fog_color(view_ray: vec3<f32>, sun_dir: vec3<f32>, day: f32) -> vec3<f32> {
    let upward = clamp(view_ray.y, 0.0, 1.0);
    let horizon_band = exp(-abs(view_ray.y) * 6.0);
    let sun_lift = sun_dir.y;
    let twilight = smoothstep(-0.22, 0.08, sun_lift) * (1.0 - smoothstep(0.15, 0.50, sun_lift));
    let overcast = clamp(atmo.weather.x * 0.58 + atmo.weather.y * 0.42, 0.0, 1.0);

    let night_horizon = mix(vec3<f32>(0.032, 0.045, 0.088), vec3<f32>(0.115, 0.020, 0.022), max(atmo.lighting.x, 0.0));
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

// 16-tap Vogel disk offsets
fn ggx_direct(
    albedo: vec3<f32>,
    n: vec3<f32>,
    v: vec3<f32>,
    l: vec3<f32>,
    radiance: vec3<f32>,
    roughness: f32,
    metallic: f32,
    specular_tint: f32,
) -> vec3<f32> {
    let ndl = max(dot(n, l), 0.0);
    let ndv = max(dot(n, v), 0.0001);
    if ndl <= 0.0001 {
        return vec3<f32>(0.0);
    }
    let h = normalize(l + v);
    let ndh = max(dot(n, h), 0.0);
    let vdh = max(dot(v, h), 0.0);

    let alpha = max(roughness * roughness, 0.045);
    let a2 = alpha * alpha;
    let denom = ndh * ndh * (a2 - 1.0) + 1.0;
    let d = a2 / max(PI * denom * denom, 0.0005);

    let k = (roughness + 1.0) * (roughness + 1.0) * 0.125;
    let gv = ndv / (ndv * (1.0 - k) + k);
    let gl = ndl / (ndl * (1.0 - k) + k);

    let f0_diel = mix(0.03, 0.065, specular_tint);
    let f0 = mix(vec3<f32>(f0_diel), albedo, metallic);
    let fresnel = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - vdh, 5.0);

    let spec = (d * gv * gl) / max(4.0 * ndv * ndl, 0.02) * fresnel;
    let kd = (vec3<f32>(1.0) - fresnel) * (1.0 - metallic);
    return (kd * albedo / PI + spec) * radiance * ndl;
}

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    let n_idx = in.packed & 0x7u;
    let ao_q = (in.packed >> 3u) & 0x3u;
    let sky_q = (in.packed >> 5u) & 0xFu;
    let blk_q = (in.packed >> 9u) & 0xFu;
    let blk_id = (in.packed >> 13u) & 0xFFu;
    let tex_layer = (in.packed >> 21u) & 0x1FFu;
    let sway = (in.packed >> 30u) & 1u;
    let flora_top = (in.packed >> 31u) & 1u;

    var wp = in.pos;
    if sway == 1u {
        let t = frame.sun_dir_and_time.w;
        let gust = sin(t * 1.45 + wp.x * 0.25 + wp.z * 0.18) * 0.5 + 0.5;
        if flora_top == 1u {
            wp.x += (sin(t * 2.4 + wp.x * 0.8 + wp.z * 0.6) * 0.08 + gust * 0.04);
            wp.z += cos(t * 1.9 + wp.z * 0.7) * 0.06;
        } else if is_leaf_or_flora(blk_id) && blk_id < 84u {
            // Subtle organic sway on tree leaf canopies (flora roots stay firmly anchored)
            let phase = wp.x * 0.55 + wp.y * 0.35 + wp.z * 0.45;
            wp.x += sin(t * 1.85 + phase) * 0.032;
            wp.y += cos(t * 1.50 + phase * 1.3) * 0.016;
            wp.z += sin(t * 1.65 - phase * 0.9) * 0.028;
        }
    }

    let view_pos = frame.view * vec4<f32>(wp, 1.0);
    var out: VertexOut;
    out.clip_pos = frame.view_proj * vec4<f32>(wp, 1.0);
    out.world_pos = wp;
    out.uv = in.uv;
    out.view_depth = -view_pos.z;
    out.normal_idx = n_idx;
    out.ao = f32(ao_q) / 3.0;
    out.sky_light = f32(sky_q) / 15.0;
    out.block_light = f32(blk_q) / 15.0;
    out.block_id = blk_id;
    out.tex_layer = tex_layer;
    out.is_flora = flora_top;
    return out;
}

/// How a texture layer hides its repetition: 1 = any direction, 2 = sideways only (turf fringes and beds).
fn variation_of(layer: u32) -> u32 {
    switch layer {
        case 1u, 2u, 4u, 6u, 7u, 12u, 13u, 16u, 22u, 37u, 56u, 60u, 70u, 72u, 159u, 162u, 164u, 165u, 166u, 167u, 168u, 169u: { return 1u; }
        case 15u, 48u, 49u, 50u, 51u, 61u, 73u, 158u, 161u, 163u: { return 2u; }
        default: { return 0u; }
    }
}

/// Darker and lighter beds running level through a whole cliff.
fn strata_of(id: u32) -> f32 {
    switch id {
        case 1u, 16u: { return 0.55; }
        case 15u, 48u, 49u, 50u, 51u, 212u: { return 0.8; }
        case 210u: { return 1.0; }
        default: { return 0.0; }
    }
}

/// Meadows, forest floors and canopies drift between sunny, lush and dry hues.
fn is_living_ground(id: u32) -> bool {
    return id == 3u || id == 53u || id == 56u || id == 214u || (id >= 84u && id <= 90u);
}

@fragment
fn fs_main(in: VertexOut, @builtin(front_facing) is_front: bool) -> FragmentOut {
    var albedo_sample = textureSample(albedo_tex, block_sampler, in.uv, i32(in.tex_layer));
    var normal_sample = textureSample(normal_tex, block_sampler, in.uv, i32(in.tex_layer));
    // A second copy of natural ground, turned and enlarged in world space, fades in and out so no tile repeats.
    let flat_t = face_tangent(in.normal_idx);
    let level = in.normal_idx == 2u || in.normal_idx == 3u;
    let plane = vec2<f32>(dot(in.world_pos, flat_t), select(-in.world_pos.y, in.world_pos.z, level));
    let plane_dx = dpdx(plane);
    let plane_dy = dpdy(plane);
    let variation = variation_of(in.tex_layer);
    if variation != 0u {
        // Any direction: rotate by ~53 degrees and enlarge; sideways: stretch along the horizon only.
        var m = mat2x2<f32>(0.42, 0.56, -0.56, 0.42);
        if variation == 2u { m = mat2x2<f32>(0.62, 0.0, 0.0, 1.0); }
        let uv2 = m * plane + vec2<f32>(0.37, 0.0);
        let a2 = textureSampleGrad(albedo_tex, block_sampler, uv2, i32(in.tex_layer), m * plane_dx, m * plane_dy);
        let n2 = textureSampleGrad(normal_tex, block_sampler, uv2, i32(in.tex_layer), m * plane_dx, m * plane_dy);
        let w2 = smoothstep(0.34, 0.66, value_noise2(plane * 0.61 + vec2<f32>(7.3, 2.9)));
        albedo_sample = mix(albedo_sample, a2, w2);
        // Turn the second normal back into the face's own axes.
        let t2 = (n2.xy * 2.0 - 1.0) * m;
        normal_sample = mix(normal_sample, vec4<f32>(t2 / max(length(m[0]), 0.001) * 0.5 + 0.5, n2.zw), w2);
    }
    let orm_sample = textureSample(orm_tex, block_sampler, in.uv, i32(in.tex_layer));

    let chunk_fade = clamp(chunk_draw.params.x, 0.0, 1.0);
    if chunk_fade < 0.995 {
        if chunk_fade <= 0.01 || bayer4x4(vec2<i32>(in.clip_pos.xy)) > chunk_fade {
            discard;
        }
    }

    // Leaves, flora and shaped homestead parts (door windows, ladder gaps) are alpha-tested.
    let shaped_cutout = (in.block_id >= 121u && in.block_id <= 129u) || in.block_id == 145u;
    if (is_leaf_or_flora(in.block_id) || shaped_cutout) && albedo_sample.a < 0.42 {
        discard;
    }

    var geom_n = face_normal(in.normal_idx);
    if !is_front {
        geom_n = -geom_n;
    }
    let tang = face_tangent(in.normal_idx);
    // Texture v runs south on level faces and down on walls.
    let bitang = select(vec3<f32>(0.0, -1.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), level);
    let n_ts = normal_sample.xyz * 2.0 - 1.0;
    let dist = length(frame.cam_pos_and_day.xyz - in.world_pos);
    let normal_fade = 1.0 - smoothstep(52.0, 150.0, dist);
    var n = normalize(geom_n + (tang * n_ts.x + bitang * n_ts.y) * 1.02 * normal_fade);

    var albedo = albedo_sample.rgb;
    // Multi-scale triplanar organic & geological world detail to eliminate cliff/meadow tiling
    let macro_n = value_noise2(in.world_pos.xz * 0.042 + vec2<f32>(f32(in.block_id) * 2.3, -1.7));
    let tri_n = triplanar_detail(in.world_pos, geom_n);
    let micro_n = value_noise2(in.world_pos.xz * 0.72 + in.world_pos.y * 0.31);
    let micro_w = 1.0 - smoothstep(14.0, 42.0, dist);
    albedo *= mix(0.92, 1.08, macro_n * 0.55 + tri_n * 0.45);
    albedo *= mix(1.0, mix(0.95, 1.05, micro_n), micro_w * 0.65);
    if is_living_ground(in.block_id) {
        let region = value_noise2(in.world_pos.xz * 0.011 + vec2<f32>(3.1, 8.7));
        let patchy = value_noise2(in.world_pos.xz * 0.071 + vec2<f32>(-5.2, 1.4));
        let hue = clamp(region * 0.68 + patchy * 0.42 - 0.05, 0.0, 1.0);
        albedo *= mix(vec3<f32>(0.84, 0.98, 0.92), vec3<f32>(1.16, 1.05, 0.84), hue);
    }
    let strata = strata_of(in.block_id);
    if strata > 0.0 {
        let fold = value_noise2(in.world_pos.xz * 0.021) * 9.0 + value_noise2(in.world_pos.xz * 0.11) * 1.6;
        let bed = value_noise2(vec2<f32>((in.world_pos.y + fold) * 0.37, 4.5)) * 0.6
            + value_noise2(vec2<f32>((in.world_pos.y + fold) * 1.13, 9.5)) * 0.4;
        albedo *= 1.0 + (mix(vec3<f32>(0.80, 0.79, 0.80), vec3<f32>(1.17, 1.13, 1.05), bed) - 1.0) * strata;
    }
    if in.block_id == 96u {
        let furrow = abs(fract(in.world_pos.x * 3.0) - 0.5);
        albedo *= mix(0.52, 0.91, smoothstep(0.08, 0.33, furrow));
    }

    var roughness = clamp(orm_sample.r + (micro_n - 0.5) * 0.08 * micro_w, 0.04, 0.98);
    let metallic = orm_sample.g;
    let tex_ao = orm_sample.b;
    let emissive_mask = orm_sample.a;

    // Rain wetness & reflective top-face puddles
    let world_wet = clamp(atmo.weather.z, 0.0, 1.0);
    let surface_wet = world_wet * smoothstep(0.15, 0.85, geom_n.y) * smoothstep(0.35, 0.95, in.sky_light);
    let puddle_noise = value_noise2(in.world_pos.xz * 0.16);
    let puddle = surface_wet * smoothstep(0.56, 0.72, puddle_noise);
    albedo *= 1.0 - surface_wet * 0.22;
    roughness = mix(roughness, max(0.06, roughness * 0.42), surface_wet);
    roughness = mix(roughness, 0.04, puddle);
    n = normalize(mix(n, geom_n, puddle * 0.85));

    let daylight = clamp(frame.cam_pos_and_day.w, 0.0, 1.0);
    let sun_dir = normalize(frame.sun_dir_and_time.xyz);
    let moon_dir = normalize(-sun_dir + vec3<f32>(0.06, 0.04, -0.05));
    let view_dir = normalize(frame.cam_pos_and_day.xyz - in.world_pos);
    let view_ray = -view_dir;

    let sun_warmth = smoothstep(0.02, 0.55, sun_dir.y);
    let sun_col = frame.sun_color_and_intensity.rgb * frame.sun_color_and_intensity.w;
    let sky_col = frame.sky_zenith_and_fog.rgb;
    let horizon_col = frame.sky_horizon_and_exposure.rgb;

    let csm_vis = sun_shadow(in.world_pos, geom_n, sun_dir, in.view_depth);
    let cloud_shad = world_cloud_shadow(in.world_pos);
    let weather_dim = mix(1.0, 0.35, clamp(atmo.weather.x * 0.55 + atmo.weather.y * 0.45, 0.0, 1.0));
    let sun_vis = csm_vis * cloud_shad * weather_dim * smoothstep(-0.02, 0.12, sun_dir.y);

    // Direct sun PBR
    var direct = ggx_direct(albedo, n, view_dir, sun_dir, sun_col, roughness, metallic, 0.55) * sun_vis;

    // Gentle cool silver moonlight at night
    let night_w = clamp(1.0 - smoothstep(0.08, 0.42, daylight), 0.0, 1.0) * smoothstep(0.0, 0.25, moon_dir.y);
    let moon_col = mix(vec3<f32>(0.18, 0.25, 0.42), vec3<f32>(0.52, 0.09, 0.07), max(atmo.lighting.x, 0.0)) * night_w;
    direct += ggx_direct(albedo, n, view_dir, moon_dir, moon_col, roughness, metallic, 0.35) * in.sky_light;

    // Leaf & wildflower backlit Subsurface Scattering (biome-tinted!)
    if is_leaf_or_flora(in.block_id) {
        let back_lit = clamp(dot(-geom_n, sun_dir), 0.0, 1.0);
        let fwd_scatter = pow(clamp(dot(view_ray, sun_dir), 0.0, 1.0), 3.0);
        let sss = (back_lit * 0.45 + fwd_scatter * 0.65) * sun_vis * mix(0.95, 0.55, sun_warmth);
        var sss_tint = vec3<f32>(0.62, 0.96, 0.28);
        if in.block_id == 41u || in.block_id == 95u {
            sss_tint = vec3<f32>(1.0, 0.72, 0.86);
        } else if in.block_id == 42u || in.block_id == 87u {
            sss_tint = vec3<f32>(1.0, 0.44, 0.24);
        } else if in.block_id == 43u || in.block_id == 85u {
            sss_tint = vec3<f32>(1.0, 0.82, 0.28);
        } else if in.block_id == 86u {
            sss_tint = vec3<f32>(0.55, 0.78, 1.0);
        }
        direct += albedo * sss_tint * sss * 1.15;
    }

    // Hemisphere sky/ground GI + warm indirect sun bounce + smooth Voxel AO + Skylight
    let hemi = 0.5 + 0.5 * n.y;
    let sky_ambient = mix(horizon_col * 0.60, sky_col * 0.92, hemi);
    let ground_bounce = mix(vec3<f32>(0.03, 0.04, 0.035), vec3<f32>(0.24, 0.25, 0.16), daylight)
        + sun_col * (0.065 * (1.0 - hemi) * smoothstep(0.0, 0.4, sun_dir.y));

    let voxel_ao = mix(0.32, 1.0, in.ao) * mix(0.72, 1.0, tex_ao);
    // Ember caverns are lit by their own haze, so they never fall to cave darkness.
    let sky_floor = select(0.05, 0.62, atmo.lighting.x < -0.5);
    let sky_factor = mix(sky_floor, 1.0, pow(in.sky_light, 1.35));
    let ambient = albedo * (sky_ambient * 0.66 + ground_bounce * 0.46) * sky_factor * voxel_ao * (1.0 - metallic * 0.5);

    // Warm golden candlelight blocklight (lanterns, lava, crystals, moonstone)
    let flicker = 0.94 + 0.06 * sin(frame.sun_dir_and_time.w * 4.5 + in.world_pos.x * 0.9 + in.world_pos.z * 1.1);
    let blk_curve = pow(in.block_light, 1.38) * 3.15 * flicker;
    let light_tint = mix(vec3<f32>(1.0, 0.63, 0.28), vec3<f32>(1.0, 0.84, 0.54), in.block_light);
    let block_lit = albedo * light_tint * blk_curve * voxel_ao;

    // Fresnel sky specular sheen (wet puddles, polished stone, and ores)
    let ndv = max(dot(n, view_dir), 0.001);
    let sheen_f = pow(1.0 - ndv, 4.2) * (1.0 - roughness) * mix(0.24, 0.92, puddle);
    let sheen = mix(horizon_col, sky_col, 0.5) * sheen_f * in.sky_light;

    // Homestead and city parts mark their glowing texels exactly; older blocks glow a little all over.
    let floor_glow = select(0.25, 0.0, in.block_id == 101u || in.block_id >= 113u);
    // Neon signs and tubes are switched down in daylight.
    let neon = in.block_id == 115u || in.block_id == 141u || in.block_id == 142u;
    let dimmer = select(1.0, mix(1.0, 0.30, smoothstep(0.25, 0.65, daylight)), neon);
    let emit = albedo * emission_of(in.block_id) * dimmer * max(emissive_mask, floor_glow)
        + room_light(in.block_id, in.world_pos, geom_n, daylight) * emissive_mask;

    let gate_delta = frame.gate_signal.xyz - in.world_pos;
    let gate_distance = length(gate_delta);
    let gate_falloff = abs(frame.gate_signal.w) * (1.0 - smoothstep(2.0, 7.0, gate_distance));
    let gate_facing = 0.30 + 0.70 * max(dot(n, gate_delta / max(gate_distance, 0.001)), 0.0);
    let gate_color = select(vec3<f32>(0.27, 0.82, 1.0), vec3<f32>(0.80, 0.32, 1.0), frame.gate_signal.w < 0.0);
    var color = direct + ambient + block_lit + sheen + emit + albedo * gate_color * gate_falloff * gate_facing;

    // Valley height mist + smooth aerial perspective + circular continuous horizon fade + chunk load mist
    let fog_scale = frame.sky_zenith_and_fog.w;
    let horiz_dist = length(in.world_pos.xz - frame.cam_pos_and_day.xz);
    let render_dist = max(atmo.post.y, 56.0);
    let edge_fade = smoothstep(render_dist * 0.66, render_dist * 0.96, horiz_dist);
    let fade_mist = (1.0 - chunk_fade) * 0.85;
    let height_mist = exp(-max(in.world_pos.y - 58.0, 0.0) * 0.022) * (0.45 + 0.55 * clamp(atmo.weather.z, 0.0, 1.0));
    let dist_fog = 1.0 - exp(-max(dist - 36.0, 0.0) * (0.00046 + height_mist * 0.00080) * fog_scale);
    let precip_fog = clamp(atmo.weather.y, 0.0, 1.0) * smoothstep(14.0, 120.0, dist) * 0.36;
    let fog_amt = clamp(max(max(max(dist_fog, precip_fog), edge_fade), fade_mist), 0.0, 1.0);

    let fog_col = compute_sky_fog_color(view_ray, sun_dir, daylight);
    color = mix(color, fog_col, fog_amt);

    var out: FragmentOut;
    out.hdr_color = vec4<f32>(max(color, vec3<f32>(0.0)), 1.0);
    out.normal_rough = vec4<f32>(n * 0.5 + 0.5, roughness);
    return out;
}

/// Optional Voxel-style Clouds path (drawn into scene pass when user picks Voxel Clouds)
@vertex
fn vs_voxel_cloud(in: VertexIn) -> VertexOut {
    let n_idx = in.packed & 0x7u;
    var wp = in.pos;
    let drift_speed = max(atmo.cloud.y, 0.0);
    let total_drift = max(frame.sun_dir_and_time.w, 0.0) * drift_speed;
    let uploaded_drift = max(atmo.post.w, 0.0);
    wp.x -= max(total_drift - uploaded_drift, 0.0);

    let view_pos = frame.view * vec4<f32>(wp, 1.0);
    var out: VertexOut;
    out.clip_pos = frame.view_proj * vec4<f32>(wp, 1.0);
    out.world_pos = wp;
    out.uv = in.uv;
    out.view_depth = -view_pos.z;
    out.normal_idx = n_idx;
    out.ao = 1.0;
    out.sky_light = 1.0;
    out.block_light = 0.0;
    out.block_id = 32u;
    out.tex_layer = 32u;
    out.is_flora = 0u;
    return out;
}

@fragment
fn fs_voxel_cloud(in: VertexOut) -> FragmentOut {
    let geom_n = face_normal(in.normal_idx);
    let sun_dir = normalize(frame.sun_dir_and_time.xyz);
    let daylight = clamp(frame.cam_pos_and_day.w, 0.0, 1.0);
    let cloud_core = smoothstep(0.12, 0.78, clamp(in.uv.x, 0.0, 1.0));
    let cloud_h = clamp(in.uv.y, 0.0, 1.0);
    let top_f = smoothstep(0.18, 0.92, geom_n.y);
    let bot_f = smoothstep(0.18, 0.92, -geom_n.y);

    var base = mix(
        mix(vec3<f32>(0.44, 0.52, 0.64), vec3<f32>(0.74, 0.80, 0.86), cloud_h),
        mix(vec3<f32>(0.62, 0.70, 0.80), vec3<f32>(0.96, 0.98, 1.00), cloud_h),
        cloud_core,
    );
    base = mix(base, vec3<f32>(1.0, 1.02, 1.06), top_f * (0.58 + cloud_core * 0.2));
    base = mix(base, vec3<f32>(0.32, 0.40, 0.54), bot_f * (0.62 - cloud_core * 0.18));

    let sun_facing = smoothstep(-0.05, 0.72, dot(geom_n, sun_dir));
    let sun_col = frame.sun_color_and_intensity.rgb * frame.sun_color_and_intensity.w * 0.25;
    let sky_col = frame.sky_zenith_and_fog.rgb;
    var color = base * mix(0.06, 0.95, daylight) + sky_col * (0.06 + top_f * 0.10) + sun_col * sun_facing * daylight;

    var out: FragmentOut;
    out.hdr_color = vec4<f32>(max(color, vec3<f32>(0.0)), 1.0);
    out.normal_rough = vec4<f32>(geom_n * 0.5 + 0.5, 0.98);
    return out;
}
