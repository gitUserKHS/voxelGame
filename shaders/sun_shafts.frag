#version 460

layout(set=0,binding=3) uniform sampler2D sceneDepth;
layout(std140,set=0,binding=5) uniform AtmosphereUniform {
  vec4 weather;
  vec4 cloud;
  vec4 shafts;
  vec4 rain;
  vec4 post;
} atmosphere;
layout(push_constant) uniform PushConstants {
  mat4 viewProjection;
  mat4 lightViewProjection;
  vec4 cameraAndLight;
  vec4 renderParams;
  vec4 sunDirection;
  vec4 sunPosition;
  vec4 cameraRight;
  vec4 cameraUp;
  vec4 cameraForward;
} pc;
layout(location=0) in vec2 skyUv;
layout(location=0) out vec4 outColor;

float saturate(float v) { return clamp(v, 0.0, 1.0); }

void main() {
  float enabled = saturate(atmosphere.shafts.w);
  float day = saturate(pc.cameraAndLight.w);
  float sunLift = smoothstep(-0.04, 0.12, normalize(pc.sunDirection.xyz).y);
  vec4 sunClip = pc.viewProjection * vec4(pc.sunPosition.xyz, 1.0);
  if (enabled <= 0.001 || day <= 0.001 || sunLift <= 0.001 || sunClip.w <= 0.0001) {
    outColor = vec4(0.0);
    return;
  }

  vec2 sunUv = sunClip.xy / sunClip.w * 0.5 + 0.5;
  // A sun behind the camera cannot produce visible world-space shafts.
  if (any(lessThan(sunUv, vec2(-0.18))) || any(greaterThan(sunUv, vec2(1.18)))) {
    outColor = vec4(0.0);
    return;
  }

  vec2 uv = clamp(skyUv, vec2(0.0), vec2(1.0));
  float taps = clamp(atmosphere.shafts.y, 4.0, 12.0);
  vec2 toSun = sunUv - uv;
  float spread = length(toSun);
  float accumulation = 0.0;
  float weightSum = 0.0;
  for (int i = 0; i < 12; ++i) {
    if (float(i) + 0.5 >= taps) break;
    float t = (float(i) + 0.5) / taps;
    vec2 sampleUv = clamp(uv + toSun * t, vec2(0.0), vec2(1.0));
    // Reverse-Z clear sky is zero. Terrain, foliage, and cloud geometry all
    // write positive depth and block the light along this radial path.
    float reverseDepth = texture(sceneDepth, sampleUv).r;
    float sky = 1.0 - smoothstep(0.0, 0.00001, reverseDepth);
    float weight = mix(1.0, 0.22, t);
    accumulation += sky * weight;
    weightSum += weight;
  }
  float visibility = accumulation / max(weightSum, 0.0001);
  float source = exp(-spread * 3.1) * smoothstep(0.0, 0.85, 1.0 - spread);
  float weatherTransmission = mix(1.0, 0.42, saturate(atmosphere.weather.x));
  vec3 warm = mix(vec3(1.0, 0.34, 0.12), vec3(1.0, 0.82, 0.48), day);
  float intensity = visibility * source * day * sunLift * weatherTransmission;
  outColor = vec4(warm * intensity * 0.46, 1.0);
}
