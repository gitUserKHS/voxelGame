#version 460

layout(push_constant) uniform PushConstants { mat4 viewProjection; mat4 lightViewProjection; vec4 cameraAndLight; vec4 renderParams; vec4 sunDirection; vec4 sunPosition; vec4 cameraRight; vec4 cameraUp; vec4 cameraForward; } pc;
layout(std140,set=0,binding=5) uniform AtmosphereUniform {
  vec4 weather;
  vec4 cloud;
  vec4 shafts;
  vec4 rain;
  vec4 post;
} atmosphere;
layout(location=0) in vec2 skyUv;
layout(location=0) out vec4 outColor;

float saturate(float v) { return clamp(v, 0.0, 1.0); }

float hash12(vec2 p) {
  vec3 p3 = fract(vec3(p.xyx) * 0.1031);
  p3 += dot(p3, p3.yzx + 33.33);
  return fract((p3.x + p3.y) * p3.z);
}

float rayleighPhase(float cosineTheta) {
  return 0.75 * (1.0 + cosineTheta * cosineTheta);
}

float miePhase(float cosineTheta, float anisotropy) {
  float g2 = anisotropy * anisotropy;
  float d = max(0.045, 1.0 + g2 - 2.0 * anisotropy * cosineTheta);
  return (1.0 - g2) / (d * sqrt(d));
}

void main() {
  vec2 uv = skyUv;
  vec2 ndc = uv * 2.0 - 1.0;
  // Match the Vulkan projection used by the terrain pass. The camera projection
  // flips clip-space Y, so sky unprojection must flip screen Y as well.
  ndc.y = -ndc.y;
  vec3 rayDir = normalize(pc.cameraForward.xyz + pc.cameraRight.xyz * ndc.x + pc.cameraUp.xyz * ndc.y);
  vec3 sunDir = normalize(pc.sunDirection.xyz);
  vec3 moonDir = normalize(-sunDir + vec3(0.06, 0.03, -0.04));
  float sunDot = saturate(dot(rayDir, sunDir));
  float scatteringCosine = clamp(dot(rayDir, sunDir), -1.0, 1.0);
  float moonDot = saturate(dot(rayDir, moonDir));
  float day = saturate(pc.cameraAndLight.w);
  float night = saturate(1.0 - smoothstep(0.10, 0.52, day));
  float sunLift = sunDir.y;
  float twilight = smoothstep(-0.24, 0.08, sunLift) * (1.0 - smoothstep(0.18, 0.54, sunLift));
  float cloudTime = pc.sunDirection.w;
  float atmosphereStrength = clamp(pc.renderParams.y, 0.0, 1.5);
  float cloudCoverage = saturate(atmosphere.weather.x);
  float precipitation = saturate(atmosphere.weather.y);
  float elevation = rayDir.y;
  float upward = saturate(elevation);
  float horizonBand = exp(-abs(elevation) * 6.5);

  vec3 nightHorizon = vec3(0.045, 0.050, 0.082);
  vec3 nightZenith = vec3(0.006, 0.010, 0.030);
  vec3 dayHorizon = vec3(0.43, 0.61, 0.76);
  vec3 dayZenith = vec3(0.035, 0.17, 0.48);
  float zenithBlend = pow(upward, 0.42);
  vec3 sky = mix(
    mix(nightHorizon, nightZenith, zenithBlend),
    mix(dayHorizon, dayZenith, zenithBlend),
    day
  );

  // Low-cost single-scattering approximation. Rayleigh gives the broad blue
  // dome while a forward Henyey-Greenstein lobe supplies the warm aerosol haze.
  // Both are functions of world-space view and sun directions only.
  float rayleigh = rayleighPhase(scatteringCosine);
  float mie = miePhase(scatteringCosine, 0.76);
  vec3 rayleighColor = vec3(0.12, 0.29, 0.60);
  vec3 aerosolColor = mix(vec3(1.00, 0.45, 0.23), vec3(1.00, 0.90, 0.72), smoothstep(0.02, 0.58, sunLift));
  sky += rayleighColor * rayleigh * (0.018 + horizonBand * 0.028) * day * atmosphereStrength;
  sky += aerosolColor * mie * (0.0035 + horizonBand * 0.0075) * smoothstep(-0.08, 0.08, sunLift) * atmosphereStrength;
  float sunsetForward = pow(sunDot, 4.0);
  sky += vec3(1.00, 0.29, 0.11) * twilight * horizonBand * (0.055 + sunsetForward * 0.24) * atmosphereStrength;
  float overcast = saturate(cloudCoverage * 0.58 + precipitation * 0.42);
  vec3 overcastSky = mix(vec3(0.28, 0.35, 0.45), vec3(0.42, 0.48, 0.56), upward);
  sky = mix(sky, overcastSky * mix(0.48, 1.0, day), overcast * 0.42);

  // True world-space sky dome: sun/moon/glow are functions of the view ray and
  // the fixed world sun direction. No screen-space anchoring or pitch hacks.
  float sunVisible = smoothstep(-0.04, 0.10, sunLift);
  float disk = smoothstep(0.99955, 0.99988, sunDot) * sunVisible;
  float aureole = pow(sunDot, 64.0) * sunVisible;
  vec3 sunColor = mix(vec3(1.0, 0.42, 0.20), vec3(1.0, 0.93, 0.76), smoothstep(0.02, 0.58, sunLift));
  float weatherTransmittance = mix(1.0, 0.36, overcast);
  sky += sunColor * (disk * 4.6 + aureole * 0.34 * atmosphereStrength) * weatherTransmittance;
  sky += vec3(0.70, 0.82, 0.94) * horizonBand * day * 0.035 * atmosphereStrength;

  float moonDisk = smoothstep(0.99925, 0.99982, moonDot) * night;
  float moonGlow = pow(moonDot, 96.0) * night;
  sky += vec3(0.55, 0.66, 0.96) * (moonDisk * 1.7 + moonGlow * 0.12) * atmosphereStrength;
  if (night > 0.001 && rayDir.y > 0.02) {
    float starCoordA = atan(rayDir.z, rayDir.x) * 92.0;
    float starCoordB = rayDir.y * 140.0;
    vec2 starCell = floor(vec2(starCoordA, starCoordB));
    float starSeed = hash12(starCell);
    float starTwinkle = mix(0.72, 1.16, hash12(starCell + floor(cloudTime * 0.8)));
    float stars = smoothstep(0.992, 1.0, starSeed) * smoothstep(0.04, 0.42, rayDir.y) * night;
    sky += vec3(0.76, 0.84, 1.0) * stars * starTwinkle * 0.78;
  }

  // Clouds are rendered as actual world-space voxel geometry at Y=192.
  // Keep the sky pass cloud-free so clouds cannot appear as a screen-space texture or water artifact.

  // A clearing-rain rainbow is an angular world-space ring around the
  // anti-solar direction. It remains fixed to sunDir while yaw and pitch only
  // select a different ray through the sky dome.
  float rainbowAmount = saturate(atmosphere.weather.w) * (1.0 - precipitation);
  float antiSolarCosine = dot(rayDir, -sunDir);
  float rainbowCoordinate = (antiSolarCosine - 0.743145) / 0.0075;
  vec3 rainbow = vec3(
    exp(-pow(rainbowCoordinate - 1.70, 2.0) * 1.45) + exp(-pow(rainbowCoordinate - 0.95, 2.0) * 1.90),
    exp(-pow(rainbowCoordinate - 0.15, 2.0) * 1.40) + exp(-pow(rainbowCoordinate + 0.45, 2.0) * 1.75),
    exp(-pow(rainbowCoordinate + 1.35, 2.0) * 1.35));
  float rainbowSunWindow = smoothstep(0.04, 0.18, sunDir.y) * (1.0 - smoothstep(0.66, 0.84, sunDir.y));
  float rainbowHorizon = smoothstep(-0.01, 0.10, rayDir.y);
  sky += rainbow * rainbowAmount * rainbowSunWindow * rainbowHorizon * 0.18 * atmosphereStrength;

  float vignette = 1.0 - smoothstep(0.28, 1.28, length(uv - vec2(0.5)));
  sky *= mix(0.975, 1.015, vignette);
  sky *= mix(0.96, 1.035, day) * (1.0 + 0.025 * (atmosphereStrength - 1.0));
  float skyLuma = dot(sky, vec3(0.2126, 0.7152, 0.0722));
  sky = mix(vec3(skyLuma), sky, mix(1.025, 1.055, day));
  // Keep the sun and moon above 1.0 in the HDR scene target so the final
  // composite can create a soft photographic bloom before one tone map.
  outColor = vec4(max(sky, vec3(0.0)), 1.0);
}
