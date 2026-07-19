#version 460

layout(set=0,binding=0) uniform sampler2DArray blockTextures;
layout(set=0,binding=1) uniform sampler2D shadowMap;
layout(std140,set=0,binding=5) uniform AtmosphereUniform {
  vec4 weather;
  vec4 cloud;
  vec4 shafts;
  vec4 rain;
  vec4 post;
} atmosphere;
layout(push_constant) uniform PushConstants { mat4 viewProjection; mat4 lightViewProjection; vec4 cameraAndLight; vec4 renderParams; vec4 sunDirection; vec4 sunPosition; vec4 cameraRight; vec4 cameraUp; vec4 cameraForward; } pc;
layout(location=0) in vec3 worldPosition;
layout(location=1) in vec3 normal;
layout(location=2) in vec2 uv;
layout(location=3) flat in uint material;
layout(location=4) in vec4 lightClipPosition;
layout(location=0) out vec4 outColor;

const float PI = 3.14159265359;

float saturate(float v) { return clamp(v, 0.0, 1.0); }
vec3 saturate(vec3 v) { return clamp(v, vec3(0.0), vec3(1.0)); }

float hash13(vec3 p) {
  p = fract(p * 0.1031);
  p += dot(p, p.yzx + 33.33);
  return fract((p.x + p.y) * p.z);
}

float luminance(vec3 c) {
  return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

float valueNoise2(vec2 p) {
  vec2 i = floor(p);
  vec2 f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  float a = hash13(vec3(i, 17.0));
  float b = hash13(vec3(i + vec2(1.0, 0.0), 17.0));
  float c = hash13(vec3(i + vec2(0.0, 1.0), 17.0));
  float d = hash13(vec3(i + vec2(1.0, 1.0), 17.0));
  return mix(mix(a, b, f.x), mix(c, d, f.x), f.y);
}

float roughnessOf(uint layer) {
  if (layer == 5u) return 0.065;          // water
  if (layer == 14u) return 0.16;          // glow crystal
  if (layer == 19u || layer == 20u) return 0.26;
  if (layer == 21u) return 0.10;          // ice
  if (layer == 26u) return 0.42;          // moonstone
  if (layer == 27u) return 0.08;          // star glass
  if (layer == 28u) return 0.06;          // tideglass
  if (layer == 29u) return 0.35;          // sun tile
  if (layer == 30u) return 0.91;          // moss brick
  if (layer == 31u) return 0.80;          // rune wood
  if (layer == 32u) return 0.66;          // cloudstone
  if (layer == 33u) return 0.24;          // prism tile
  if (layer == 34u) return 0.22;          // amber lantern
  if (layer == 35u) return 0.82;          // blooming vine
  if (layer == 36u) return 0.62;          // silverleaf
  if (layer == 37u) return 0.73;          // dream sand
  if (layer == 4u || layer == 13u || layer == 22u) return 0.92;
  if (layer == 11u || layer == 24u) return 0.84;
  return 0.68;
}

float specularOf(uint layer) {
  if (layer == 5u || layer == 21u) return 1.0;
  if (layer == 14u) return 0.8;
  if (layer == 19u || layer == 20u) return 0.75;
  if (layer == 27u || layer == 28u) return 1.0;
  if (layer == 33u) return 0.78;
  if (layer == 34u) return 0.72;
  if (layer == 26u || layer == 29u || layer == 36u) return 0.52;
  if (layer == 18u || layer == 9u) return 0.45;
  if (layer == 6u) return 0.38;
  return 0.22;
}

float emissionOf(uint layer) {
  if (layer == 14u) return 5.0;
  if (layer == 26u) return 1.4;
  if (layer == 27u) return 2.8;
  if (layer == 28u) return 0.6;
  if (layer == 29u) return 1.8;
  if (layer == 31u) return 0.25;
  if (layer == 33u) return 1.0;
  if (layer == 34u) return 7.0;
  if (layer == 35u) return 0.7;
  if (layer == 36u) return 0.35;
  if (layer == 37u) return 0.3;
  return 0.0;
}

float metallicOf(uint layer) {
  if (layer == 19u) return 0.55;
  if (layer == 9u || layer == 20u) return 0.15;
  if (layer == 18u) return 0.25;
  if (layer == 29u) return 0.18;
  if (layer == 33u) return 0.22;
  if (layer == 34u) return 0.12;
  if (layer == 27u || layer == 36u) return 0.08;
  if (layer == 26u) return 0.05;
  return 0.0;
}

bool isLeaf(uint layer) {
  return layer == 11u || layer == 24u || layer == 35u || layer == 36u;
}

bool isWaterLike(uint layer) {
  return layer == 5u || layer == 21u;
}

bool isDecorativeGlass(uint layer) {
  return layer == 27u || layer == 28u;
}

float blockEdgeAmbient(uint layer, vec2 texUv, vec3 geometricN) {
  if (isWaterLike(layer) || isDecorativeGlass(layer) || isLeaf(layer) || emissionOf(layer) > 1.0) return 1.0;
  vec2 f = fract(texUv);
  vec2 edge = min(f, 1.0 - f);
  float edgeLine = 1.0 - smoothstep(0.018, 0.105, min(edge.x, edge.y));
  float corner = (1.0 - smoothstep(0.018, 0.18, edge.x)) * (1.0 - smoothstep(0.018, 0.18, edge.y));
  float faceWeight = geometricN.y > 0.5 ? 0.55 : 0.82;
  return 1.0 - (edgeLine * 0.090 + corner * 0.070) * faceWeight;
}

float waterWave(vec2 p) {
  float a = sin(p.x * 0.42 + p.y * 0.19);
  float b = sin(p.x * 0.16 - p.y * 0.31 + 1.7);
  float c = sin((p.x + p.y) * 0.09 + 2.4);
  return (a * 0.50 + b * 0.34 + c * 0.16);
}

vec3 skyReflection(vec3 viewDir, float daylight) {
  float up = saturate(viewDir.y * 0.5 + 0.5);
  vec3 horizon = mix(vec3(0.31, 0.37, 0.50), vec3(0.48, 0.64, 0.79), daylight);
  vec3 zenith = mix(vec3(0.035, 0.065, 0.14), vec3(0.075, 0.27, 0.62), daylight);
  return mix(horizon, zenith, up);
}

vec3 sampleAlbedo(uint layer, vec2 texUv, out float materialAlpha) {
  vec4 materialSample = texture(blockTextures, vec3(fract(texUv), float(layer)));
  materialAlpha = materialSample.a;
  vec3 albedo = materialSample.rgb;
  if (layer == 3u) albedo *= vec3(0.82, 0.91, 0.77);       // grounded meadow grass
  if (isLeaf(layer)) albedo = min(albedo * vec3(0.98, 1.035, 0.96), vec3(1.0));
  if (layer == 5u) albedo = mix(albedo, vec3(0.025, 0.24, 0.49), 0.34);
  if (layer == 6u) albedo = mix(albedo, vec3(0.96, 0.99, 1.0), 0.48);
  if (layer == 21u) albedo = mix(albedo, vec3(0.62, 0.82, 0.90), 0.24);
  if (layer == 26u) albedo = mix(albedo, vec3(0.36, 0.46, 0.78), 0.24);
  if (layer == 27u) albedo = mix(albedo, vec3(0.24, 0.53, 0.92), 0.48);
  if (layer == 28u) albedo = mix(albedo, vec3(0.04, 0.48, 0.60), 0.42);
  if (layer == 29u) albedo = mix(albedo, vec3(1.00, 0.58, 0.16), 0.18);
  if (layer == 33u) albedo = mix(albedo, vec3(0.64, 0.35, 0.92), 0.26);
  if (layer == 34u) albedo = mix(albedo, vec3(1.00, 0.36, 0.055), 0.30);
  if (layer == 36u) albedo = mix(albedo, vec3(0.68, 0.84, 0.82), 0.24);
  float luma = luminance(albedo);
  albedo = mix(vec3(luma), albedo, (isWaterLike(layer) || isDecorativeGlass(layer)) ? 0.94 : 0.84);
  return albedo;
}

vec3 faceTangent(vec3 n) {
  if (abs(n.y) > 0.85) return vec3(1.0, 0.0, 0.0);
  return normalize(cross(vec3(0.0, 1.0, 0.0), n));
}

vec3 perturbNormal(uint layer, vec2 texUv, vec3 n) {
  if (layer == 5u) {
    vec2 waterDrift = vec2(pc.sunDirection.w * 0.34, -pc.sunDirection.w * 0.21);
    vec2 p = texUv * 32.0 + worldPosition.xz * 0.045 + waterDrift;
    float wx = waterWave(p + vec2(0.35, 0.0)) - waterWave(p - vec2(0.35, 0.0));
    float wz = waterWave(p + vec2(0.0, 0.35)) - waterWave(p - vec2(0.0, 0.35));
    vec3 t = faceTangent(n);
    vec3 b = normalize(cross(n, t));
    return normalize(n + t * wx * 0.13 + b * wz * 0.13);
  }
  float bump = isWaterLike(layer) ? 0.026 : (isLeaf(layer) ? 0.038 : 0.060);
  if (layer == 6u || layer == 14u || layer == 21u || isDecorativeGlass(layer) || layer == 34u) bump *= 0.45;
  vec2 cell = floor(fract(texUv) * 8.0);
  float hL = hash13(vec3(cell + vec2(-1.0, 0.0), float(layer)));
  float hR = hash13(vec3(cell + vec2( 1.0, 0.0), float(layer)));
  float hD = hash13(vec3(cell + vec2(0.0, -1.0), float(layer)));
  float hU = hash13(vec3(cell + vec2(0.0,  1.0), float(layer)));
  vec3 t = faceTangent(n);
  vec3 b = normalize(cross(n, t));
  return normalize(n + (hL - hR) * t * bump + (hD - hU) * b * bump);
}

float fakeCloudShadow(vec3 p) {
  float t = pc.sunDirection.w;
  float driftSpeed = max(atmosphere.cloud.y, 0.0);
  // Match the westward world-cloud drift: a cloud cell translated by
  // -speed*t is sampled from its original field position at worldX + speed*t.
  vec2 q = vec2(p.x + t * driftSpeed, p.z) * 0.010;
  float a = valueNoise2(q);
  float b = valueNoise2(q * 0.42 + vec2(19.7, -4.3));
  float cloud = smoothstep(0.53, 0.79, a * 0.64 + b * 0.36);
  float coverage = saturate(atmosphere.cloud.x);
  float shadowStrength = saturate(atmosphere.cloud.w) * smoothstep(0.08, 0.80, coverage);
  return mix(1.0, 1.0 - shadowStrength, cloud);
}

float sampleSunShadow(vec3 n, vec3 sunDir) {
  vec3 proj = lightClipPosition.xyz / max(lightClipPosition.w, 0.0001);
  vec2 shadowUv = proj.xy * 0.5 + 0.5;
  if (shadowUv.x <= 0.001 || shadowUv.x >= 0.999 || shadowUv.y <= 0.001 || shadowUv.y >= 0.999 || proj.z <= 0.0 || proj.z >= 1.0) return 1.0;
  float bias = max(0.00075, 0.0038 * (1.0 - saturate(dot(n, sunDir))));
  vec2 texel = 1.0 / vec2(textureSize(shadowMap, 0));
  float visibility = 0.0;
  float weightSum = 0.0;
  for (int y = -1; y <= 1; ++y) {
    for (int x = -1; x <= 1; ++x) {
      vec2 tap = vec2(float(x), float(y));
      float w = (x == 0 && y == 0) ? 1.60 : ((abs(x) + abs(y) == 1) ? 1.00 : 0.72);
      float shadowDepth = texture(shadowMap, shadowUv + tap * texel * 1.55).r;
      visibility += (proj.z - bias <= shadowDepth ? 1.0 : 0.20) * w;
      weightSum += w;
    }
  }
  float avg = visibility / max(weightSum, 0.0001);
  return smoothstep(0.08, 0.92, avg);
}

void main() {
  bool cloudBlock = material == 65535u;
  uint layer = cloudBlock ? 6u : min(material, 37u);
  float shadowStrength = saturate(pc.renderParams.x);
  float atmosphereStrength = clamp(pc.renderParams.y, 0.0, 1.5);
  float waterQuality = clamp(pc.renderParams.z, 0.0, 1.5);
  float proceduralPbr = saturate(pc.renderParams.w);
  float precipitation = saturate(atmosphere.weather.y);
  float worldWetness = saturate(atmosphere.weather.z);
  vec3 geometricN = normalize(normal);
  vec3 n = geometricN;
  if (!cloudBlock && proceduralPbr > 0.001) {
    n = normalize(mix(geometricN, perturbNormal(layer, uv, geometricN), proceduralPbr));
  }
  vec3 viewDir = normalize(pc.cameraAndLight.xyz - worldPosition);
  vec3 viewRay = -viewDir;

  float materialAlpha = 1.0;
  vec3 albedo = sampleAlbedo(layer, uv, materialAlpha);
  if (!cloudBlock && isLeaf(layer) && materialAlpha < 0.34) discard;
  if (cloudBlock) {
    float puff = hash13(floor(worldPosition * vec3(0.09, 0.0, 0.09)));
    float rim = pow(1.0 - saturate(abs(dot(geometricN, viewDir))), 1.7);
    albedo = mix(vec3(0.82, 0.88, 0.96), vec3(1.0, 0.985, 0.90), 0.62 + puff * 0.30 + rim * 0.08);
  }
  if (!cloudBlock && proceduralPbr > 0.001) {
    float macroVariation = valueNoise2(worldPosition.xz * 0.035 + vec2(float(layer) * 3.1, float(layer) * -1.7));
    albedo *= mix(1.0, mix(0.97, 1.04, macroVariation), proceduralPbr);
  }
  float surfaceWetness = (!cloudBlock && !isWaterLike(layer))
    ? worldWetness * smoothstep(-0.15, 0.78, geometricN.y)
    : 0.0;
  albedo *= 1.0 - surfaceWetness * 0.18;
  float daylight = saturate(pc.cameraAndLight.w);
  vec3 sunDir = normalize(pc.sunDirection.xyz);
  vec3 sunColor = mix(vec3(1.00, 0.46, 0.24), vec3(1.00, 0.93, 0.78), daylight);
  vec3 skyColor = mix(vec3(0.16, 0.21, 0.36), vec3(0.31, 0.49, 0.74), daylight);
  vec3 horizonColor = mix(vec3(0.43, 0.31, 0.36), vec3(0.52, 0.66, 0.80), daylight);
  vec3 groundBounce = vec3(0.17, 0.20, 0.14);

  float ndl = saturate(dot(n, sunDir));
  float hemi = 0.5 + 0.5 * n.y;
  float sideOcclusion = cloudBlock ? 1.0 : (geometricN.y < -0.5 ? 0.76 : (abs(geometricN.y) < 0.2 ? 0.94 : 1.0));
  float edgeAmbient = 1.0;
  float microCavity = 1.0;
  if (!cloudBlock && proceduralPbr > 0.001) {
    edgeAmbient = mix(1.0, blockEdgeAmbient(layer, uv, geometricN), proceduralPbr);
    microCavity = mix(1.0, mix(0.90, 1.08, luminance(albedo)), proceduralPbr);
  }
  float cloudShadow = 1.0;
  float castShadow = 1.0;
  if (!cloudBlock && shadowStrength > 0.001 && daylight > 0.08) {
    cloudShadow = fakeCloudShadow(worldPosition);
    castShadow = mix(1.0, sampleSunShadow(n, sunDir), smoothstep(0.08, 0.60, daylight) * shadowStrength);
  }
  float sunVisibility = mix(0.08, 1.0, daylight) * cloudShadow * castShadow;
  float sunShape = smoothstep(0.02, 0.62, ndl);
  float litMask = smoothstep(0.10, 0.58, ndl) * castShadow * cloudShadow * daylight;

  vec3 ambientLight = skyColor * (0.23 + 0.30 * hemi) + groundBounce * (0.24 * (1.0 - hemi));
  ambientLight *= mix(0.76, 1.0, castShadow);
  vec3 directLight = sunColor * (ndl * 0.92 + sunShape * 0.22) * sunVisibility;
  vec3 diffuse = albedo * (ambientLight + directLight) * sideOcclusion * edgeAmbient * microCavity;
  vec3 coolShade = diffuse * vec3(0.78, 0.84, 1.00);
  vec3 warmSun = diffuse * vec3(1.12, 1.04, 0.88);
  diffuse = mix(coolShade, warmSun, smoothstep(0.18, 0.82, litMask));

  float roughness = cloudBlock ? 0.98 : roughnessOf(layer);
  float specular = cloudBlock ? 0.06 : specularOf(layer);
  roughness = mix(roughness, max(0.08, roughness * 0.48), surfaceWetness);
  specular = mix(specular, min(1.0, specular * 1.75 + 0.12), surfaceWetness);
  vec3 halfSum = sunDir + viewDir;
  float halfLengthSquared = dot(halfSum, halfSum);
  float ndh = halfLengthSquared > 0.000001
    ? saturate(dot(n, halfSum * inversesqrt(halfLengthSquared)))
    : 0.0;
  float ndv = saturate(dot(n, viewDir));
  float gloss = mix(16.0, 420.0, pow(1.0 - roughness, 1.7));
  float fresnel = pow(1.0 - ndv, 5.0);
  vec3 specularColor = mix(vec3(0.04), albedo, metallicOf(layer));
  vec3 highlight = specularColor * pow(ndh, gloss) * specular * (1.0 + fresnel * 1.5) * sunVisibility * 2.55;
  highlight += skyColor * pow(1.0 - ndv, 2.8) * specular * (0.05 + 0.10 * hemi) * daylight;

  if (layer == 5u) {
    float sparkle = pow(saturate(dot(reflect(-sunDir, n), viewDir)), 96.0);
    float fresnelWater = pow(1.0 - ndv, 3.0);
    float waveLineA = pow(saturate(sin(worldPosition.x * 0.23 + worldPosition.z * 0.13) * 0.5 + 0.5), 8.0);
    float waveLineB = pow(saturate(sin(worldPosition.x * 0.07 - worldPosition.z * 0.19 + 1.7) * 0.5 + 0.5), 9.0);
    float softNoise = valueNoise2(worldPosition.xz * 0.018 + vec2(pc.sunDirection.w * 0.012, -pc.sunDirection.w * 0.006));
    float glitter = waveLineA * waveLineB * ndl * daylight * mix(0.25, 0.80, softNoise);
    float foam = smoothstep(0.70, 1.18, waveLineA * 0.56 + waveLineB * 0.42 + softNoise * 0.25) * daylight * saturate(n.y * 1.4);
    float rainRipple = sin(length(fract(worldPosition.xz * 0.37) - 0.5) * 42.0 - pc.sunDirection.w * 15.0);
    rainRipple = pow(saturate(rainRipple * 0.5 + 0.5), 9.0) * precipitation * atmosphere.rain.z;
    vec3 reflectedSky = skyReflection(reflect(-viewDir, n), daylight);
    vec3 deepWater = vec3(0.018, 0.13, 0.22);
    vec3 shallowTint = vec3(0.035, 0.27, 0.34);
    diffuse = mix(diffuse * vec3(0.56, 0.82, 1.02), reflectedSky * 1.08, (0.20 + fresnelWater * 0.44) * waterQuality);
    diffuse = mix(shallowTint, diffuse, 0.64);
    diffuse = mix(deepWater, diffuse, 0.86);
    diffuse += vec3(0.70, 0.86, 0.90) * foam * 0.034 * waterQuality;
    highlight += vec3(0.84, 0.93, 0.96) * sparkle * 1.30 * daylight * waterQuality;
    highlight += vec3(0.58, 0.78, 0.84) * glitter * 0.13 * waterQuality;
    highlight += vec3(0.62, 0.78, 0.84) * rainRipple * 0.10 * waterQuality;
  } else if (layer == 21u) {
    float iceFresnel = pow(1.0 - ndv, 4.0);
    vec3 reflectedSky = skyReflection(reflect(-viewDir, n), daylight);
    diffuse = mix(diffuse, reflectedSky * 0.72, iceFresnel * 0.34 * waterQuality);
    highlight += vec3(0.72, 0.86, 0.92) * iceFresnel * 0.18 * daylight * waterQuality;
  } else if (isDecorativeGlass(layer)) {
    // The main voxel pass is intentionally opaque/depth-writing for stable
    // greedy-mesh rendering. Use strong transmission-like sky tint and a
    // dielectric Fresnel response to read as glass without order-dependent
    // alpha blending or a second full-resolution pass.
    float glassFresnel = pow(1.0 - ndv, 4.2);
    vec3 reflectedSky = skyReflection(reflect(-viewDir, n), daylight);
    vec3 innerTint = layer == 27u ? vec3(0.10, 0.30, 0.74) : vec3(0.025, 0.35, 0.46);
    diffuse = mix(innerTint * (0.30 + 0.24 * hemi), reflectedSky * 0.94,
      0.22 + glassFresnel * 0.58);
    diffuse += albedo * (layer == 27u ? 0.18 : 0.13);
    highlight += vec3(0.76, 0.92, 1.0) * glassFresnel * (0.28 + daylight * 0.24);
  }

  if (isLeaf(layer)) {
    float translucency = pow(saturate(dot(-sunDir, viewDir)), 2.0) * 0.30 * daylight;
    diffuse += albedo * vec3(0.30, 0.48, 0.22) * translucency;
  }

  if (layer == 6u) {
    diffuse += vec3(0.22, 0.30, 0.42) * pow(1.0 - ndv, 2.0) * daylight;
  }
  if (cloudBlock) {
    // Clouds live in world space; avoid view-ray based backlighting because it
    // reads as a fake sun that moves when the camera pitches up/down.
    float backLight = pow(saturate(dot(n, sunDir) * 0.5 + 0.5), 2.0) * daylight;
    diffuse = albedo * (
      skyColor * 0.46 +
      horizonColor * 0.18 +
      sunColor * (0.28 + 0.54 * ndl) * daylight
    );
    diffuse += sunColor * backLight * 0.10;
    float cloudHeight = saturate((worldPosition.y - 194.0) / 26.0);
    vec3 coolUnderside = vec3(0.47, 0.56, 0.70);
    diffuse = mix(diffuse * coolUnderside, diffuse, 0.42 + cloudHeight * 0.58);
  }

  vec3 emission = albedo * emissionOf(layer);
  float viewSun = saturate(dot(viewRay, sunDir));
  vec3 color = diffuse + highlight + emission;

  float dist = length(pc.cameraAndLight.xyz - worldPosition);
  float heightMist = exp(-max(worldPosition.y - 60.0, 0.0) * 0.004);
  float densityFog = 1.0 - exp(-dist * (0.00050 + heightMist * 0.00052));
  float distanceHaze = smoothstep(44.0, 150.0, dist) * 0.32;
  float fog = saturate(max(densityFog * 0.64, distanceHaze));
  fog = saturate(fog + precipitation * smoothstep(18.0, 120.0, dist) * 0.18);
  vec3 fogColor = mix(horizonColor, skyColor, saturate(viewRay.y * 0.5 + 0.5));
  fogColor += sunColor * pow(viewSun, 9.0) * daylight * 0.12 * atmosphereStrength;
  color = mix(color, fogColor, fog * 0.42 * atmosphereStrength);
  color += skyColor * pow(saturate(viewRay.y * 0.5 + 0.5), 2.0) * 0.024 * daylight * atmosphereStrength;
  // Preserve linear HDR values for the final pass. Tone mapping, bloom, color
  // grading, and the sRGB conversion belong in exactly one place.
  outColor = vec4(max(color, vec3(0.0)), 1.0);
}
