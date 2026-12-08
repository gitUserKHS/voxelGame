// Shared by terrain and entities so shadow softness and cascade transitions agree.
const SHADOW_DISK: array<vec2<f32>, 12> = array<vec2<f32>, 12>(
    vec2<f32>(1.0, 0.0), vec2<f32>(-1.0, 0.0),
    vec2<f32>(0.0, 1.0), vec2<f32>(0.0, -1.0),
    vec2<f32>(0.55, 0.55), vec2<f32>(-0.55, 0.55),
    vec2<f32>(0.55, -0.55), vec2<f32>(-0.55, -0.55),
    vec2<f32>(0.30, 0.17), vec2<f32>(-0.30, -0.17),
    vec2<f32>(-0.17, 0.30), vec2<f32>(0.17, -0.30)
);

fn sun_shadow_layer(wp: vec3<f32>, n: vec3<f32>, l: vec3<f32>, layer: i32) -> f32 {
    let slope = 1.0 - clamp(dot(n, l), 0.0, 1.0);
    let biased = wp + n * (0.028 + 0.026 * f32(layer)) * (0.25 + slope);
    let clip = shadow.cascade_vp[layer] * vec4<f32>(biased, 1.0);
    let ndc = clip.xyz / clip.w;
    let uv = ndc.xy * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5);
    let radius = shadow.shadow_params.x * mix(3.0, 2.3, l.y) / (1.0 + f32(layer) * 0.28);
    let edge = min(min(uv.x, uv.y), min(1.0 - uv.x, 1.0 - uv.y));
    if edge <= radius || ndc.z <= 0.0 || ndc.z >= 1.0 {
        return 1.0;
    }
    let depth = ndc.z - 0.00028;
    var sum = textureSampleCompareLevel(shadow_map, shadow_sampler, uv, layer, depth) * 2.0;
    let taps = select(8, 12, shadow.shadow_params.w > 0.8);
    for (var i = 0; i < taps; i++) {
        sum += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + SHADOW_DISK[i] * radius, layer, depth);
    }
    return mix(1.0, sum / f32(taps + 2), smoothstep(radius, radius * 2.0, edge));
}

fn sun_shadow(wp: vec3<f32>, n: vec3<f32>, l: vec3<f32>, view_depth: f32) -> f32 {
    if frame.render_flags_0.x < 0.5 || frame.cam_pos_and_day.w <= 0.04 {
        return 1.0;
    }
    let last = i32(shadow.cascade_splits.w) - 1;
    let final_split = shadow.cascade_splits[last];
    if view_depth >= final_split {
        return 1.0;
    }
    var layer = 0;
    if view_depth >= shadow.cascade_splits.x {
        layer = 1;
    }
    if view_depth >= shadow.cascade_splits.y {
        layer = last;
    }
    let split = shadow.cascade_splits[layer];
    let fade = smoothstep(split * 0.82, split, view_depth);
    let near_vis = sun_shadow_layer(wp, n, l, layer);
    var far_vis = 1.0;
    if layer < last && fade > 0.0 {
        far_vis = sun_shadow_layer(wp, n, l, layer + 1);
    }
    let visibility = mix(near_vis, far_vis, fade);
    return mix(1.0, visibility, smoothstep(0.04, 0.15, frame.cam_pos_and_day.w));
}
