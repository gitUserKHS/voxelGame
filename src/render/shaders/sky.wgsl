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

struct SkyOut {
    @invariant @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_sky(@builtin(vertex_index) vid: u32) -> SkyOut {
    let x = f32((vid << 1u) & 2u);
    let y = f32(vid & 2u);
    var out: SkyOut;
    // Reverse-Z far plane is 0.0; drawn with CompareFunction::Equal so sky only runs on uncovered pixels!
    out.clip_pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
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

fn rayleigh_phase(cos_theta: f32) -> f32 {
    return 0.75 * (1.0 + cos_theta * cos_theta);
}

fn mie_phase(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let d = max(0.045, 1.0 + g2 - 2.0 * g * cos_theta);
    return (1.0 - g2) / (d * sqrt(d));
}

struct SkyFragOut {
    @location(0) hdr_color: vec4<f32>,
    @location(1) normal_rough: vec4<f32>,
};

@fragment
fn fs_sky(in: SkyOut) -> SkyFragOut {
    // World-space ray reconstruction matching right-handed glam perspective (+Y up)
    let ndc = vec2<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0);
    let ray_dir = normalize(
        frame.cam_forward.xyz
            + frame.cam_right_scaled.xyz * ndc.x
            + frame.cam_up_scaled.xyz * ndc.y
    );

    let sun_dir = normalize(frame.sun_dir_and_time.xyz);
    let moon_dir = normalize(-sun_dir + vec3<f32>(0.06, 0.04, -0.05));
    let cos_sun = clamp(dot(ray_dir, sun_dir), -1.0, 1.0);
    let sun_dot = max(cos_sun, 0.0);
    let moon_dot = max(dot(ray_dir, moon_dir), 0.0);

    let day = clamp(frame.cam_pos_and_day.w, 0.0, 1.0);
    let night = clamp(1.0 - smoothstep(0.08, 0.48, day), 0.0, 1.0);
    let sun_lift = sun_dir.y;
    let twilight = smoothstep(-0.22, 0.08, sun_lift) * (1.0 - smoothstep(0.15, 0.50, sun_lift));
    let time = frame.sun_dir_and_time.w;
    let overcast = clamp(atmo.weather.x * 0.58 + atmo.weather.y * 0.42, 0.0, 1.0);

    let elevation = ray_dir.y;
    let upward = clamp(elevation, 0.0, 1.0);
    let horizon_band = exp(-abs(elevation) * 6.0);

    let night_horizon = vec3<f32>(0.032, 0.045, 0.088);
    let night_zenith = vec3<f32>(0.005, 0.009, 0.028);
    let day_horizon = frame.sky_horizon_and_exposure.rgb;
    let day_zenith = frame.sky_zenith_and_fog.rgb;

    let zenith_blend = pow(upward, 0.44);
    var sky = mix(
        mix(night_horizon, night_zenith, zenith_blend),
        mix(day_horizon, day_zenith, zenith_blend),
        day,
    );

    // Rayleigh & Mie single scattering (world-space)
    let rayleigh = rayleigh_phase(cos_sun);
    let mie = mie_phase(cos_sun, 0.78);
    let rayleigh_col = vec3<f32>(0.11, 0.28, 0.62);
    let aerosol_col = mix(vec3<f32>(1.0, 0.48, 0.24), vec3<f32>(1.0, 0.92, 0.76), smoothstep(0.0, 0.55, sun_lift));

    sky += rayleigh_col * rayleigh * (0.018 + horizon_band * 0.032) * day;
    sky += aerosol_col * mie * (0.004 + horizon_band * 0.012) * smoothstep(-0.10, 0.12, sun_lift);

    // Warm apricot/coral/gold golden-hour twilight band toward the sun
    let sunset_fwd = pow(sun_dot, 3.2);
    sky += vec3<f32>(1.0, 0.36, 0.14) * twilight * horizon_band * (0.22 + sunset_fwd * 0.72);
    let dusk_upper = exp(-pow((ray_dir.y - 0.24) * 3.8, 2.0));
    sky += vec3<f32>(0.31, 0.12, 0.31) * twilight * dusk_upper * (0.36 + sunset_fwd * 0.30);

    // Overcast storm blend
    let overcast_col = mix(vec3<f32>(0.24, 0.30, 0.38), vec3<f32>(0.34, 0.40, 0.48), upward);
    sky = mix(sky, overcast_col * mix(0.28, 0.96, day), overcast * 0.46);

    // Crisp world-space sun disk & aureole
    let sun_vis = smoothstep(-0.04, 0.10, sun_lift);
    let sun_disk = smoothstep(0.99945, 0.99985, sun_dot) * sun_vis;
    let sun_aureole = pow(sun_dot, 48.0) * sun_vis;
    let forward_haze = pow(sun_dot, 13.0) * sun_vis * (1.0 - smoothstep(0.12, 0.53, sun_lift));
    let sun_col = mix(vec3<f32>(1.0, 0.46, 0.20), vec3<f32>(1.0, 0.95, 0.84), smoothstep(0.02, 0.55, sun_lift));
    let weather_trans = mix(1.0, 0.28, overcast);
    sky += sun_col * (sun_disk * 8.2 + sun_aureole * 0.57 + forward_haze * 0.20) * weather_trans;

    // World-space moon & soft halo
    let moon_vis = night * smoothstep(-0.02, 0.12, moon_dir.y);
    let moon_disk = smoothstep(0.99925, 0.99978, moon_dot) * moon_vis;
    let moon_glow = pow(moon_dot, 72.0) * moon_vis;
    sky += vec3<f32>(0.68, 0.78, 1.0) * (moon_disk * 2.2 + moon_glow * 0.16) * weather_trans;

    // World-space twinkling starfield + soft Milky Way band
    if night > 0.005 && ray_dir.y > 0.01 {
        let star_a = atan2(ray_dir.z, ray_dir.x) * 110.0;
        let star_b = ray_dir.y * 165.0;
        let cell = floor(vec2<f32>(star_a, star_b));
        let seed = hash12(cell);
        let twinkle = mix(0.68, 1.22, hash12(cell + vec2<f32>(floor(time * 0.9), 3.1)));
        let star_mask = smoothstep(0.991, 1.0, seed) * smoothstep(0.03, 0.40, ray_dir.y) * night * weather_trans;
        let star_tint = mix(vec3<f32>(0.76, 0.84, 1.0), vec3<f32>(1.0, 0.90, 0.74), hash12(cell + vec2<f32>(7.0, 13.0)));
        sky += star_tint * star_mask * twinkle * 1.15;

        // Smooth organic Milky Way diagonal ribbon in world space (zero blocky hash cells!)
        let mw_coord = dot(ray_dir, normalize(vec3<f32>(0.55, 0.62, -0.56)));
        let mw_band = exp(-mw_coord * mw_coord * 14.0) * smoothstep(0.05, 0.45, ray_dir.y) * night * weather_trans;
        let mw_uv = vec2<f32>(ray_dir.x * 16.0 + ray_dir.z * 9.0, ray_dir.y * 18.0);
        let mw_dust = value_noise2(mw_uv) * 0.65 + value_noise2(mw_uv * 2.3 + vec2<f32>(7.1, -3.4)) * 0.35;
        sky += vec3<f32>(0.032, 0.046, 0.088) * mw_band * mix(0.55, 1.35, mw_dust);

        // Gentle emerald-teal world-space night aurora ribbon
        let aur_wave = sin(ray_dir.x * 7.5 + ray_dir.z * 5.0 + time * 0.18) * 0.5 + 0.5;
        let aur_band = smoothstep(0.14, 0.42, ray_dir.y) * (1.0 - smoothstep(0.48, 0.78, ray_dir.y));
        let aur_n = value_noise2(vec2<f32>(ray_dir.x * 9.0 + time * 0.06, ray_dir.z * 9.0));
        sky += mix(vec3<f32>(0.06, 0.52, 0.44), vec3<f32>(0.24, 0.18, 0.58), aur_wave)
            * aur_band * aur_n * night * weather_trans * 0.14;
    }

    // Clearing-rain world-space double rainbow around anti-solar ray
    let rainbow_amt = clamp(atmo.weather.w, 0.0, 1.0) * (1.0 - clamp(atmo.weather.y, 0.0, 1.0));
    if rainbow_amt > 0.005 {
        let anti_cos = dot(ray_dir, -sun_dir);
        let rc = (anti_cos - 0.743145) / 0.0085;
        let rb = vec3<f32>(
            exp(-pow(rc - 1.65, 2.0) * 1.45) + exp(-pow(rc - 0.92, 2.0) * 1.85),
            exp(-pow(rc - 0.14, 2.0) * 1.40) + exp(-pow(rc + 0.44, 2.0) * 1.75),
            exp(-pow(rc + 1.32, 2.0) * 1.35),
        );
        let rb_window = smoothstep(0.04, 0.18, sun_dir.y) * (1.0 - smoothstep(0.66, 0.84, sun_dir.y));
        let rb_horiz = smoothstep(-0.01, 0.10, ray_dir.y);
        sky += rb * rainbow_amt * rb_window * rb_horiz * 0.26;
    }

    // Below horizon blend (underground camera sees deep dark earth instead of sky glare)
    if elevation < 0.0 {
        let ground_fade = smoothstep(-0.02, -0.32, elevation);
        let underground_mask = 1.0 - smoothstep(42.0, 56.0, frame.cam_pos_and_day.y);
        let earth_col = mix(vec3<f32>(0.025, 0.035, 0.065), day_horizon * 0.62, day);
        sky = mix(sky, mix(earth_col, vec3<f32>(0.010, 0.012, 0.018), underground_mask), ground_fade);
    }

    var out: SkyFragOut;
    out.hdr_color = vec4<f32>(max(sky, vec3<f32>(0.0)), 1.0);
    out.normal_rough = vec4<f32>(0.5, 1.0, 0.5, 1.0);
    return out;
}
