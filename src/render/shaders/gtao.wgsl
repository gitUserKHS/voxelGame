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

@group(0) @binding(0) var<uniform> frame: FrameUniform;
@group(0) @binding(1) var scene_depth: texture_depth_2d;
@group(0) @binding(2) var g_normal_rough: texture_2d<f32>;
@group(0) @binding(3) var gtao_src: texture_2d<f32>;
@group(0) @binding(4) var linear_sampler: sampler;

struct FullscreenOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_fullscreen(@builtin(vertex_index) vid: u32) -> FullscreenOut {
    let x = f32((vid << 1u) & 2u);
    let y = f32(vid & 2u);
    var out: FullscreenOut;
    out.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
}

fn reconstruct_world_pos(uv: vec2<f32>, depth: f32) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let wp = frame.inv_view_proj * vec4<f32>(ndc, depth, 1.0);
    return wp.xyz / max(wp.w, 1e-6);
}

fn hash12(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

@fragment
fn fs_gtao(in: FullscreenOut) -> @location(0) f32 {
    if frame.render_flags_0.w < 0.5 {
        return 1.0;
    }

    let full_dims = vec2<i32>(textureDimensions(scene_depth));
    let full_coord = clamp(vec2<i32>(in.uv * vec2<f32>(full_dims)), vec2<i32>(0), full_dims - 1);
    let center_d = textureLoad(scene_depth, full_coord, 0);
    if center_d <= 0.00001 {
        return 1.0;
    }

    let center_wp = reconstruct_world_pos(in.uv, center_d);
    let center_n = normalize(textureLoad(g_normal_rough, full_coord, 0).xyz * 2.0 - 1.0);
    let view_dist = length(frame.cam_pos_and_day.xyz - center_wp);
    if view_dist > 160.0 {
        return 1.0;
    }

    let rot = hash12(in.pos.xy) * 6.2831853;
    let radius_px = clamp(28.0 / max(view_dist * 0.08, 1.0), 4.0, 22.0);
    let inv_full = vec2<f32>(1.0) / vec2<f32>(full_dims);

    var occ = 0.0;
    let dirs = 6;
    let steps = 2;
    for (var d = 0; d < dirs; d++) {
        let ang = rot + f32(d) * (6.2831853 / f32(dirs));
        let dir_uv = vec2<f32>(cos(ang), sin(ang)) * inv_full * radius_px;
        for (var s = 1; s <= steps; s++) {
            let suv = clamp(in.uv + dir_uv * (f32(s) / f32(steps)), vec2<f32>(0.001), vec2<f32>(0.999));
            let sc = clamp(vec2<i32>(suv * vec2<f32>(full_dims)), vec2<i32>(0), full_dims - 1);
            let sd = textureLoad(scene_depth, sc, 0);
            if sd > 0.00001 {
                let swp = reconstruct_world_pos(suv, sd);
                let delta = swp - center_wp;
                let dist2 = dot(delta, delta);
                if dist2 > 0.001 && dist2 < 6.25 {
                    let vn = dot(center_n, delta * inverseSqrt(dist2));
                    let falloff = 1.0 - dist2 / 6.25;
                    occ += max(vn - 0.14, 0.0) * falloff;
                }
            }
        }
    }

    let ao = 1.0 - clamp(occ * 0.24, 0.0, 0.65);
    let dist_fade = smoothstep(110.0, 160.0, view_dist);
    return mix(ao, 1.0, dist_fade);
}

@fragment
fn fs_gtao_blur(in: FullscreenOut) -> @location(0) f32 {
    if frame.render_flags_0.w < 0.5 {
        return 1.0;
    }
    let dims = textureDimensions(gtao_src);
    let inv = vec2<f32>(1.0) / vec2<f32>(dims);
    let center = textureSampleLevel(gtao_src, linear_sampler, in.uv, 0.0).r;
    var sum = center * 0.25;
    var wsum = 0.25;

    let offsets = array<vec2<f32>, 8>(
        vec2<f32>(-1.0, 0.0), vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, -1.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0),
        vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, 1.0)
    );
    for (var i = 0; i < 8; i++) {
        let s = textureSampleLevel(gtao_src, linear_sampler, clamp(in.uv + offsets[i] * inv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).r;
        let w = max(0.1, 1.0 - abs(s - center) * 3.0);
        sum += s * w;
        wsum += w;
    }
    return sum / wsum;
}
