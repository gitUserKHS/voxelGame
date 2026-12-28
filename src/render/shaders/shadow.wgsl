struct ShadowUniform {
    cascade_vp: array<mat4x4<f32>, 3>,
    cascade_splits: vec4<f32>,
    shadow_params: vec4<f32>,
};

struct PassParams {
    data0: vec4<f32>,
    data1: vec4<f32>,
};

@group(0) @binding(0) var<uniform> shadow: ShadowUniform;
@group(0) @binding(1) var<uniform> pass_params: PassParams;
@group(0) @binding(2) var albedo_tex: texture_2d_array<f32>;
@group(0) @binding(3) var block_sampler: sampler;

struct VertexIn {
    @location(0) pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) packed: u32,
};

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) tex_layer: u32,
    @location(2) @interpolate(flat) is_cutout: u32,
};

@vertex
fn vs_shadow(in: VertexIn) -> VertexOut {
    let cascade_idx = clamp(u32(pass_params.data0.x + 0.5), 0u, 2u);
    let blk_id = (in.packed >> 13u) & 0xFFu;
    let tex_layer = (in.packed >> 21u) & 0x1FFu;
    let sway = (in.packed >> 30u) & 1u;
    let flora_top = (in.packed >> 31u) & 1u;

    var wp = in.pos;
    if sway == 1u && flora_top == 1u {
        let t = pass_params.data0.y;
        wp.x += sin(t * 2.1 + wp.x * 0.7 + wp.z * 0.5) * 0.08;
        wp.z += cos(t * 1.7 + wp.z * 0.8) * 0.06;
    }

    var out: VertexOut;
    out.clip_pos = shadow.cascade_vp[cascade_idx] * vec4<f32>(wp, 1.0);
    out.uv = in.uv;
    out.tex_layer = tex_layer;
    out.is_cutout = select(0u, 1u, sway == 1u || (blk_id >= 84u && blk_id <= 95u) || (blk_id >= 121u && blk_id <= 129u) || blk_id == 145u);
    return out;
}

@fragment
fn fs_shadow(in: VertexOut) {
    if in.is_cutout == 1u {
        let a = textureSampleLevel(albedo_tex, block_sampler, in.uv, i32(in.tex_layer), 0.0).a;
        if a < 0.45 {
            discard;
        }
    }
}
