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

struct WireframeUniform {
    block_pos: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: FrameUniform;
@group(0) @binding(1) var<uniform> wire: WireframeUniform;

struct WireOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) edge_fade: f32,
};

// 12 edges x 2 vertices = 24 vertices
const CUBE_EDGES: array<vec3<f32>, 24> = array<vec3<f32>, 24>(
    // Bottom face
    vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(1.0, 0.0, 0.0),
    vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(1.0, 0.0, 1.0),
    vec3<f32>(1.0, 0.0, 1.0), vec3<f32>(0.0, 0.0, 1.0),
    vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(0.0, 0.0, 0.0),
    // Top face
    vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 1.0, 0.0),
    vec3<f32>(1.0, 1.0, 0.0), vec3<f32>(1.0, 1.0, 1.0),
    vec3<f32>(1.0, 1.0, 1.0), vec3<f32>(0.0, 1.0, 1.0),
    vec3<f32>(0.0, 1.0, 1.0), vec3<f32>(0.0, 1.0, 0.0),
    // Vertical pillars
    vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0),
    vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(1.0, 1.0, 0.0),
    vec3<f32>(1.0, 0.0, 1.0), vec3<f32>(1.0, 1.0, 1.0),
    vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(0.0, 1.0, 1.0),
);

@vertex
fn vs_wireframe(@builtin(vertex_index) vid: u32) -> WireOut {
    let corner = CUBE_EDGES[vid];
    let inflate = 0.004;
    let local = corner * (1.0 + inflate * 2.0) - vec3<f32>(inflate);
    let wp = wire.block_pos.xyz + local;
    var out: WireOut;
    out.clip_pos = frame.view_proj * vec4<f32>(wp, 1.0);
    // Slight Reverse-Z bias toward camera so outline sits cleanly above block faces
    out.clip_pos.z += 0.00018 * out.clip_pos.w;
    out.edge_fade = wire.block_pos.w;
    return out;
}

@fragment
fn fs_wireframe(in: WireOut) -> @location(0) vec4<f32> {
    let pulse = 0.82 + 0.18 * sin(frame.sun_dir_and_time.w * 3.2);
    return vec4<f32>(1.0, 0.96, 0.86, 0.82 * pulse * in.edge_fade);
}
