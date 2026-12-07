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
@group(0) @binding(2) var hdr_color: texture_2d<f32>;
@group(0) @binding(3) var scene_depth: texture_depth_2d;
@group(0) @binding(4) var gtao_tex: texture_2d<f32>;
@group(0) @binding(5) var cloud_tex: texture_2d<f32>;
@group(0) @binding(6) var volumetric_tex: texture_2d<f32>;
@group(0) @binding(7) var bloom_tex: texture_2d<f32>;
@group(0) @binding(8) var linear_sampler: sampler;

struct FullscreenOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_composite(@builtin(vertex_index) vid: u32) -> FullscreenOut {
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

fn world_anchored_rain(ray_dir: vec3<f32>) -> f32 {
    let precip = clamp(atmo.weather.y, 0.0, 1.0);
    if precip <= 0.002 {
        return 0.0;
    }
    var best = 0.0;
    let time = frame.sun_dir_and_time.w;
    for (var i = 0; i < 3; i++) {
        let dist = 9.0 + f32(i) * 12.0;
        let p = frame.cam_pos_and_day.xyz + ray_dir * dist;
        let cell = floor(p.xz * 0.44);
        let seed = hash12(cell + vec2<f32>(f32(i) * 17.0, 3.7));
        let horiz = length(fract(p.xz * 0.44) - 0.5);
        let falling = fract((p.y - time * 16.0 - seed * 31.0) * 0.19);
        let streak = (1.0 - smoothstep(0.030, 0.085, horiz))
            * smoothstep(0.0, 0.15, falling)
            * (1.0 - smoothstep(0.58, 0.97, falling));
        best = max(best, streak * (0.42 + 0.58 * seed));
    }
    return best * precip * smoothstep(-0.25, 0.35, ray_dir.y);
}

// AgX filmic approximation (Troy Sobotka) for silky highlight rolloff & preserved hue under bright sun/bloom
fn agx_default_contrast(x: vec3<f32>) -> vec3<f32> {
    let x2 = x * x;
    let x4 = x2 * x2;
    return 15.5 * x4 * x2
        - 40.14 * x4 * x
        + 31.96 * x4
        - 6.868 * x2 * x
        + 0.4298 * x2
        + 0.1191 * x
        - 0.00232;
}

fn agx_tonemap(color: vec3<f32>) -> vec3<f32> {
    let agx_mat = mat3x3<f32>(
        vec3<f32>(0.84247906, 0.04232824, 0.04237565),
        vec3<f32>(0.07843360, 0.87846864, 0.07843360),
        vec3<f32>(0.07922375, 0.07916613, 0.87914297),
    );
    let agx_inv = mat3x3<f32>(
        vec3<f32>(1.19687900, -0.05289685, -0.05297163),
        vec3<f32>(-0.09802088, 1.15190313, -0.09804345),
        vec3<f32>(-0.09902974, -0.09896118, 1.15107367),
    );
    var v = agx_mat * max(color, vec3<f32>(1e-5));
    let min_ev = -12.47393;
    let max_ev = 4.026069;
    v = clamp(log2(v), vec3<f32>(min_ev), vec3<f32>(max_ev));
    v = (v - min_ev) / (max_ev - min_ev);
    v = agx_default_contrast(v);
    v = agx_inv * v;
    return clamp(v, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn sample_graded_hdr(uv: vec2<f32>) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let ray_dir = normalize(
        frame.cam_forward.xyz
            + frame.cam_right_scaled.xyz * ndc.x
            + frame.cam_up_scaled.xyz * ndc.y
    );

    let px = clamp(vec2<i32>(uv * frame.screen_size_and_inv.xy), vec2<i32>(0), vec2<i32>(frame.screen_size_and_inv.xy) - 1);
    let depth = textureLoad(scene_depth, px, 0);
    var color = textureSampleLevel(hdr_color, linear_sampler, uv, 0.0).rgb;

    // Gentle GTAO modulation on opaque terrain
    if depth > 0.00001 {
        let gtao = textureSampleLevel(gtao_tex, linear_sampler, uv, 0.0).r;
        color *= mix(1.0, gtao, 0.58 * atmo.lighting.w);
    }

    // Composite 3D Volumetric Clouds (depth-clipped in clouds pass; sky & mountain occlusion intact)
    if frame.render_flags_1.z < 0.5 {
        let cloud = textureSampleLevel(cloud_tex, linear_sampler, uv, 0.0);
        color = color * cloud.a + cloud.rgb;
    }

    // World-space depth-masked sun corona (only visible when sky is unoccluded)
    let sun_dir = normalize(frame.sun_dir_and_time.xyz);
    let sun_dot = max(dot(ray_dir, sun_dir), 0.0);
    let day = clamp(frame.cam_pos_and_day.w, 0.0, 1.0);
    let sky_mask = 1.0 - smoothstep(0.0, 0.00002, depth);
    let glare_scale = select(1.0, 0.30, frame.render_flags_1.w > 0.5);
    let corona = pow(sun_dot, 36.0) * sky_mask * day * smoothstep(-0.04, 0.12, sun_dir.y) * glare_scale;
    color += frame.sun_color_and_intensity.rgb * corona * 0.32 * mix(1.0, 0.25, clamp(atmo.weather.x, 0.0, 1.0));

    // Volumetric god-rays + multi-mip bloom
    let shafts = textureSampleLevel(volumetric_tex, linear_sampler, uv, 0.0).rgb;
    let bloom = textureSampleLevel(bloom_tex, linear_sampler, uv, 0.0).rgb;
    color += shafts + bloom * atmo.lighting.y * 0.19;

    // Underwater or molten lava immersion tint when camera eye is submerged
    let submersion = atmo.post.z;
    if submersion > 1.5 {
        color = mix(color, vec3<f32>(0.98, 0.30, 0.04), 0.72);
    } else if submersion > 0.01 {
        let uw = clamp(submersion, 0.0, 1.0);
        color = mix(color, color * vec3<f32>(0.36, 0.78, 0.90) + vec3<f32>(0.01, 0.06, 0.10), uw * 0.75);
    }

    // World-anchored gentle rain streaks
    let rain = world_anchored_rain(ray_dir);
    color += vec3<f32>(0.62, 0.72, 0.85) * rain * mix(0.18, 0.45, day);

    return color;
}

fn color_grade(ldr: vec3<f32>, mood: f32) -> vec3<f32> {
    let l = dot(ldr, vec3<f32>(0.2126, 0.7152, 0.0722));
    var col = ldr;

    if mood < 0.5 {
        // Mood 0: Warm Cinematic (Complementary / BSL / Ghibli golden sunlight + lush greens)
        let sat = 1.16;
        col = mix(vec3<f32>(l), col, sat);
        let shadows = vec3<f32>(0.95, 0.98, 1.05);
        let highlights = vec3<f32>(1.06, 1.01, 0.94);
        col *= mix(shadows, highlights, smoothstep(0.14, 0.80, l));
    } else if mood < 1.5 {
        // Mood 1: Natural Photoreal (SEUS / Bliss crisp neutral realism)
        let sat = 1.03;
        col = mix(vec3<f32>(l), col, sat);
        col = pow(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.02));
    } else {
        // Mood 2: Dreamy Solas (rose-violet dusk, soft dreamy glow)
        let sat = 1.14;
        col = mix(vec3<f32>(l), col, sat);
        let shadows = vec3<f32>(0.98, 0.95, 1.06);
        let highlights = vec3<f32>(1.05, 0.98, 1.02);
        col *= mix(shadows, highlights, smoothstep(0.15, 0.85, l));
    }
    return clamp(col, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn post_pixel(uv: vec2<f32>) -> vec3<f32> {
    let hdr = sample_graded_hdr(uv);
    let exposure = pow(2.0, frame.sky_horizon_and_exposure.w) * 1.15;
    let ldr = agx_tonemap(hdr * exposure);
    return color_grade(ldr, frame.render_flags_1.x);
}

fn post_pixel_fast(uv: vec2<f32>) -> vec3<f32> {
    var color = textureSampleLevel(hdr_color, linear_sampler, uv, 0.0).rgb;
    if frame.render_flags_1.z < 0.5 {
        let cloud = textureSampleLevel(cloud_tex, linear_sampler, uv, 0.0);
        color = color * cloud.a + cloud.rgb;
    }
    let exposure = pow(2.0, frame.sky_horizon_and_exposure.w) * 1.15;
    let ldr = agx_tonemap(color * exposure);
    return color_grade(ldr, frame.render_flags_1.x);
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return pow(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(2.2));
}

@fragment
fn fs_composite(in: FullscreenOut) -> @location(0) vec4<f32> {
    let inv = frame.screen_size_and_inv.zw;

    let c = post_pixel(in.uv);
    let n = post_pixel_fast(in.uv + vec2<f32>(0.0, -inv.y));
    let s = post_pixel_fast(in.uv + vec2<f32>(0.0,  inv.y));
    let w = post_pixel_fast(in.uv + vec2<f32>(-inv.x, 0.0));
    let e = post_pixel_fast(in.uv + vec2<f32>( inv.x, 0.0));

    let lc = dot(c, vec3<f32>(0.299, 0.587, 0.114));
    let ln = dot(n, vec3<f32>(0.299, 0.587, 0.114));
    let ls = dot(s, vec3<f32>(0.299, 0.587, 0.114));
    let lw = dot(w, vec3<f32>(0.299, 0.587, 0.114));
    let le = dot(e, vec3<f32>(0.299, 0.587, 0.114));

    let l_min = min(lc, min(min(ln, ls), min(lw, le)));
    let l_max = max(lc, max(max(ln, ls), max(lw, le)));
    let contrast = l_max - l_min;

    var final_col = c;
    if contrast > max(0.06, l_max * 0.14) {
        let dir = vec2<f32>(-((ln + ls) * 0.5 - lc), (lw + le) * 0.5 - lc);
        let dir_n = clamp(dir / max(max(abs(dir.x), abs(dir.y)), 1e-4), vec2<f32>(-1.5), vec2<f32>(1.5)) * inv * 0.75;
        let s1 = post_pixel_fast(clamp(in.uv - dir_n, vec2<f32>(0.001), vec2<f32>(0.999)));
        let s2 = post_pixel_fast(clamp(in.uv + dir_n, vec2<f32>(0.001), vec2<f32>(0.999)));
        final_col = mix(c, (s1 + s2) * 0.5, 0.45);
    }

    // Gentle cinematic vignette
    let vig = 1.0 - smoothstep(0.45, 1.35, length(in.uv - vec2<f32>(0.5))) * 0.14;
    final_col *= vig;

    // AgX produces display-referred sRGB matching our Unorm swapchain & egui UI directly.
    return vec4<f32>(clamp(final_col, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
