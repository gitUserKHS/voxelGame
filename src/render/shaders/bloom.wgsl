struct PassParams {
    data0: vec4<f32>,
    data1: vec4<f32>,
};

@group(0) @binding(0) var src_tex: texture_2d<f32>;
@group(0) @binding(1) var linear_sampler: sampler;
@group(0) @binding(2) var<uniform> params: PassParams;

struct FullscreenOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_bloom(@builtin(vertex_index) vid: u32) -> FullscreenOut {
    let x = f32((vid << 1u) & 2u);
    let y = f32(vid & 2u);
    var out: FullscreenOut;
    out.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn karis_weight(c: vec3<f32>) -> f32 {
    return 1.0 / (1.0 + luma(c));
}

fn soft_threshold(c: vec3<f32>, threshold: f32, knee: f32) -> vec3<f32> {
    let l = luma(c);
    let soft = clamp((l - threshold + knee) / max(2.0 * knee, 0.0001), 0.0, 1.0);
    let contrib = max(l - threshold, 0.0) + soft * soft * knee;
    return c * (contrib / max(l, 0.0001));
}

@fragment
fn fs_downsample(in: FullscreenOut) -> @location(0) vec4<f32> {
    let tx = params.data0.xy; // 1 / src_size
    let is_first = params.data0.z > 0.5;
    let threshold = params.data0.w;

    let a = textureSampleLevel(src_tex, linear_sampler, in.uv + vec2<f32>(-2.0, -2.0) * tx, 0.0).rgb;
    let b = textureSampleLevel(src_tex, linear_sampler, in.uv + vec2<f32>( 0.0, -2.0) * tx, 0.0).rgb;
    let c = textureSampleLevel(src_tex, linear_sampler, in.uv + vec2<f32>( 2.0, -2.0) * tx, 0.0).rgb;
    let d = textureSampleLevel(src_tex, linear_sampler, in.uv + vec2<f32>(-1.0, -1.0) * tx, 0.0).rgb;
    let e = textureSampleLevel(src_tex, linear_sampler, in.uv + vec2<f32>( 1.0, -1.0) * tx, 0.0).rgb;
    let f = textureSampleLevel(src_tex, linear_sampler, in.uv + vec2<f32>(-2.0,  0.0) * tx, 0.0).rgb;
    let g = textureSampleLevel(src_tex, linear_sampler, in.uv, 0.0).rgb;
    let h = textureSampleLevel(src_tex, linear_sampler, in.uv + vec2<f32>( 2.0,  0.0) * tx, 0.0).rgb;
    let i = textureSampleLevel(src_tex, linear_sampler, in.uv + vec2<f32>(-1.0,  1.0) * tx, 0.0).rgb;
    let j = textureSampleLevel(src_tex, linear_sampler, in.uv + vec2<f32>( 1.0,  1.0) * tx, 0.0).rgb;
    let k = textureSampleLevel(src_tex, linear_sampler, in.uv + vec2<f32>(-2.0,  2.0) * tx, 0.0).rgb;
    let l = textureSampleLevel(src_tex, linear_sampler, in.uv + vec2<f32>( 0.0,  2.0) * tx, 0.0).rgb;
    let m = textureSampleLevel(src_tex, linear_sampler, in.uv + vec2<f32>( 2.0,  2.0) * tx, 0.0).rgb;

    var res: vec3<f32>;
    if is_first {
        // Karis-averaged 5 groups prevent single bright sub-pixel fireflies
        let g0 = (a + b + f + g) * 0.25;
        let g1 = (b + c + g + h) * 0.25;
        let g2 = (f + g + k + l) * 0.25;
        let g3 = (g + h + l + m) * 0.25;
        let g4 = (d + e + i + j) * 0.25;

        let s0 = soft_threshold(g0, threshold, 0.35);
        let s1 = soft_threshold(g1, threshold, 0.35);
        let s2 = soft_threshold(g2, threshold, 0.35);
        let s3 = soft_threshold(g3, threshold, 0.35);
        let s4 = soft_threshold(g4, threshold, 0.35);

        let w0 = karis_weight(s0) * 0.125;
        let w1 = karis_weight(s1) * 0.125;
        let w2 = karis_weight(s2) * 0.125;
        let w3 = karis_weight(s3) * 0.125;
        let w4 = karis_weight(s4) * 0.5;
        res = (s0 * w0 + s1 * w1 + s2 * w2 + s3 * w3 + s4 * w4) / max(w0 + w1 + w2 + w3 + w4, 0.0001);
    } else {
        res = g * 0.125
            + (a + c + k + m) * 0.03125
            + (b + f + h + l) * 0.0625
            + (d + e + i + j) * 0.125;
    }

    return vec4<f32>(max(res, vec3<f32>(0.0)), 1.0);
}

@fragment
fn fs_upsample(in: FullscreenOut) -> @location(0) vec4<f32> {
    let r = params.data0.xy * params.data0.z; // filter radius
    let a = textureSampleLevel(src_tex, linear_sampler, in.uv + vec2<f32>(-r.x, -r.y), 0.0).rgb;
    let b = textureSampleLevel(src_tex, linear_sampler, in.uv + vec2<f32>( 0.0, -r.y), 0.0).rgb;
    let c = textureSampleLevel(src_tex, linear_sampler, in.uv + vec2<f32>( r.x, -r.y), 0.0).rgb;
    let d = textureSampleLevel(src_tex, linear_sampler, in.uv + vec2<f32>(-r.x,  0.0), 0.0).rgb;
    let e = textureSampleLevel(src_tex, linear_sampler, in.uv, 0.0).rgb;
    let f = textureSampleLevel(src_tex, linear_sampler, in.uv + vec2<f32>( r.x,  0.0), 0.0).rgb;
    let g = textureSampleLevel(src_tex, linear_sampler, in.uv + vec2<f32>(-r.x,  r.y), 0.0).rgb;
    let h = textureSampleLevel(src_tex, linear_sampler, in.uv + vec2<f32>( 0.0,  r.y), 0.0).rgb;
    let i = textureSampleLevel(src_tex, linear_sampler, in.uv + vec2<f32>( r.x,  r.y), 0.0).rgb;

    let tent = e * 4.0 + (b + d + f + h) * 2.0 + (a + c + g + i);
    return vec4<f32>(max(tent * (1.0 / 16.0), vec3<f32>(0.0)), 1.0);
}
