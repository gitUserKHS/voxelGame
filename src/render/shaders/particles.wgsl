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

struct ParticleUniform {
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: FrameUniform;
@group(0) @binding(1) var<uniform> part: ParticleUniform;

struct ParticleOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) local_uv: vec2<f32>,
    @location(1) color: vec3<f32>,
    @location(2) alpha: f32,
    @location(3) @interpolate(flat) shape_mode: u32,
};

fn hash3(id: u32) -> vec3<f32> {
    let p = vec3<f32>(f32(id) * 0.1031, f32(id) * 0.1030, f32(id) * 0.0973);
    var q = fract(p * vec3<f32>(443.897, 441.423, 437.195));
    q += dot(q, q.yzx + 19.19);
    return fract((q.xxy + q.yzz) * q.zyx);
}

const QUAD_CORNERS: array<vec2<f32>, 6> = array<vec2<f32>, 6>(
    vec2<f32>(-1.0, -1.0),
    vec2<f32>( 1.0, -1.0),
    vec2<f32>( 1.0,  1.0),
    vec2<f32>(-1.0, -1.0),
    vec2<f32>( 1.0,  1.0),
    vec2<f32>(-1.0,  1.0),
);

@vertex
fn vs_particles(@builtin(vertex_index) vid: u32, @builtin(instance_index) iid: u32) -> ParticleOut {
    let rnd = hash3(iid + 1u);
    let t = frame.sun_dir_and_time.w;
    let cam_pos = frame.cam_pos_and_day.xyz;
    let biome_id = u32(part.params.x + 0.5);
    let day = part.params.y;
    let precip = part.params.z;
    let underwater = part.params.w;

    let is_ember_dim = biome_id == 101u && underwater < 0.5;
    let is_aether_dim = biome_id == 102u && underwater < 0.5;
    let is_night = !is_ember_dim && !is_aether_dim && day < 0.36 && precip < 0.25 && underwater < 0.5;
    let is_cherry = biome_id == 6u;
    let is_autumn = biome_id == 5u;
    let is_snow = biome_id == 7u || biome_id == 8u;

    let box_size = vec3<f32>(26.0, 18.0, 26.0);
    var drift = vec3<f32>(t * 0.28, -t * 0.12, t * 0.16);
    if is_ember_dim {
        drift = vec3<f32>(sin(t * 1.1 + rnd.y * 6.28) * 1.8, t * 2.1, cos(t * 0.9 + rnd.z * 6.28) * 1.8);
    } else if is_aether_dim {
        drift = vec3<f32>(sin(t * 0.6 + rnd.y * 6.28) * 1.6, sin(t * 0.8 + rnd.x * 6.28) * 0.9 + t * 0.35, cos(t * 0.5 + rnd.z * 6.28) * 1.6);
    } else if is_night {
        drift = vec3<f32>(sin(t * 0.45 + rnd.y * 6.28) * 1.4, sin(t * 0.65 + rnd.x * 6.28) * 0.8, cos(t * 0.4 + rnd.z * 6.28) * 1.4);
    } else if is_cherry || is_autumn {
        drift = vec3<f32>(t * 1.15 + sin(t * 1.3 + rnd.z * 6.28) * 0.9, -t * 0.85, t * 0.45);
    } else if is_snow {
        drift = vec3<f32>(t * 0.85, -t * 1.65, t * 0.55);
    } else if underwater > 0.5 {
        drift = vec3<f32>(sin(t * 0.8 + rnd.x * 5.0) * 0.3, t * 0.75, cos(t * 0.7 + rnd.z * 5.0) * 0.3);
    }

    let anchor = cam_pos - box_size * 0.5;
    let raw_p = rnd * box_size + drift;
    let wrapped = raw_p - floor((raw_p - anchor) / box_size) * box_size;

    let dist = length(wrapped - cam_pos);
    let far_fade = select(12.0, 18.0, is_ember_dim || is_aether_dim || is_night || is_cherry || is_autumn || is_snow);
    let dist_fade = smoothstep(2.0, 4.2, dist) * (1.0 - smoothstep(far_fade * 0.62, far_fade, dist));

    var col = vec3<f32>(1.0, 0.88, 0.52) * 1.05;
    var size = 0.026;
    var vis_alpha = 0.22;
    var shape_mode = 0u;

    if underwater > 0.5 {
        col = vec3<f32>(0.65, 0.92, 0.98) * 1.0;
        size = 0.036;
        vis_alpha = 0.42;
    } else if is_ember_dim {
        let flicker = 0.6 + 0.4 * sin(t * (3.2 + rnd.x * 2.5) + rnd.z * 10.0);
        col = mix(vec3<f32>(1.0, 0.36, 0.06), vec3<f32>(1.0, 0.82, 0.25), rnd.y) * 3.4;
        size = 0.055 * (0.7 + 0.5 * rnd.z);
        vis_alpha = 0.88 * flicker;
    } else if is_aether_dim {
        let twinkle = smoothstep(0.1, 0.95, 0.5 + 0.5 * sin(t * (2.0 + rnd.x * 1.8) + rnd.z * 14.0));
        col = mix(vec3<f32>(0.45, 0.92, 1.0), vec3<f32>(0.98, 0.78, 1.0), rnd.y) * 2.6;
        size = 0.062 * (0.7 + 0.45 * twinkle);
        vis_alpha = 0.82 * twinkle;
    } else if is_night {
        let blink = smoothstep(0.15, 0.95, 0.5 + 0.5 * sin(t * (1.8 + rnd.x * 1.6) + rnd.z * 12.0));
        col = mix(vec3<f32>(0.92, 1.0, 0.42), vec3<f32>(1.0, 0.82, 0.34), rnd.y) * 3.0;
        size = 0.068 * (0.75 + 0.45 * blink);
        vis_alpha = 0.85 * blink * select(0.0, 1.0, (iid % 2u) == 0u);
    } else if is_cherry {
        col = mix(vec3<f32>(1.0, 0.68, 0.82), vec3<f32>(1.0, 0.88, 0.94), rnd.y) * 1.15;
        size = 0.075;
        vis_alpha = 0.85 * day;
        shape_mode = 1u;
    } else if is_autumn {
        col = mix(vec3<f32>(0.94, 0.30, 0.15), vec3<f32>(0.98, 0.72, 0.18), rnd.y) * 1.10;
        size = 0.082;
        vis_alpha = 0.85 * day;
        shape_mode = 1u;
    } else if is_snow {
        col = vec3<f32>(0.94, 0.97, 1.0) * mix(0.35, 1.0, day);
        size = 0.042;
        vis_alpha = 0.55;
    } else {
        // Subtle near-field golden sunlit pollen motes (keep half sparse to avoid sky dots)
        col = vec3<f32>(1.0, 0.88, 0.54) * 1.0;
        size = 0.025;
        vis_alpha = 0.24 * smoothstep(0.35, 0.85, day) * (1.0 - precip * 0.9) * select(0.0, 1.0, (iid % 3u) == 0u);
    }

    let right = vec3<f32>(frame.view[0][0], frame.view[1][0], frame.view[2][0]);
    let up = vec3<f32>(frame.view[0][1], frame.view[1][1], frame.view[2][1]);
    var c = QUAD_CORNERS[vid];
    let wp = wrapped + (right * c.x + up * c.y) * size;

    if shape_mode == 1u {
        let ang = t * (1.8 + rnd.y) + rnd.x * 6.28318;
        let ca = cos(ang);
        let sa = sin(ang);
        c = vec2<f32>(c.x * ca - c.y * sa, c.x * sa + c.y * ca);
    }

    var out: ParticleOut;
    out.clip_pos = frame.view_proj * vec4<f32>(wp, 1.0);
    out.local_uv = c;
    out.color = col;
    out.alpha = vis_alpha * dist_fade;
    out.shape_mode = shape_mode;
    return out;
}

@fragment
fn fs_particles(in: ParticleOut) -> @location(0) vec4<f32> {
    var r2 = dot(in.local_uv, in.local_uv);
    if in.shape_mode == 1u {
        // Gently elongated petal / fallen leaf silhouette
        r2 = in.local_uv.x * in.local_uv.x + (in.local_uv.y * 1.95) * (in.local_uv.y * 1.95);
    }
    let mask = select(exp(-r2 * 3.4) * (1.0 - smoothstep(0.50, 1.0, r2)), 1.0 - smoothstep(0.42, 0.92, r2), in.shape_mode == 1u);
    let a = clamp(in.alpha * mask, 0.0, 1.0);
    if a < 0.01 {
        discard;
    }
    return vec4<f32>(in.color, a);
}
