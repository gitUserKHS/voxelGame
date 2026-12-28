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
};

@group(0) @binding(0) var<uniform> frame: FrameUniform;
@group(1) @binding(0) var albedo_tex: texture_2d_array<f32>;
@group(1) @binding(3) var block_sampler: sampler;

struct In {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) layer: u32,
};

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) color: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) @interpolate(flat) layer: u32,
};

@vertex
fn vs_held(v: In) -> Out {
    let aspect = frame.screen_size_and_inv.x / frame.screen_size_and_inv.y;
    let z = -v.position.z;
    let focal = 1.94;
    var output: Out;
    output.clip = vec4<f32>(v.position.x * focal / aspect, v.position.y * focal, z - 0.04, z);
    output.normal = v.normal;
    output.color = v.color;
    output.uv = v.uv;
    output.layer = v.layer;
    return output;
}

@fragment
fn fs_held(v: Out) -> @location(0) vec4<f32> {
    var color = pow(v.color, vec3<f32>(2.2));
    if v.layer == 0xfffffffeu {
        // Glowing part: keeps its own light at any hour.
        let rim = 0.82 + 0.18 * max(normalize(v.normal).y, 0.0);
        return vec4<f32>(clamp(v.color * rim, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
    }
    if v.layer != 0xffffffffu {
        let tex = textureSampleLevel(albedo_tex, block_sampler, v.uv, i32(v.layer), 0.0);
        if tex.a < 0.18 { discard; }
        color = tex.rgb;
    }
    let key = max(dot(normalize(v.normal), normalize(vec3<f32>(-0.48, 0.83, 0.42))), 0.0);
    let day = frame.cam_pos_and_day.w;
    let warmth = clamp(frame.sun_color_and_intensity.rgb, vec3<f32>(0.45), vec3<f32>(1.0));
    let lit = color * mix(vec3<f32>(0.68, 0.78, 0.95), warmth, day) * (0.51 + key * 0.49) * mix(0.61, 1.04, day);
    return vec4<f32>(pow(clamp(lit, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2)), 1.0);
}
