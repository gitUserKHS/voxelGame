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

struct EntityIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
};

struct EntityShadowOut {
    @builtin(position) clip_pos: vec4<f32>,
};

@vertex
fn vs_entity_shadow(in: EntityIn) -> EntityShadowOut {
    let cascade_idx = clamp(u32(pass_params.data0.x + 0.5), 0u, 2u);
    var out: EntityShadowOut;
    out.clip_pos = shadow.cascade_vp[cascade_idx] * vec4<f32>(in.pos, 1.0);
    return out;
}
