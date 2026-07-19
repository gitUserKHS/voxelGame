#version 460

layout(set=0,binding=2) uniform sampler2D sceneColor;
layout(set=0,binding=3) uniform sampler2D sceneDepth;
layout(set=0,binding=0) uniform sampler2DArray blockTextures;
layout(std140,set=0,binding=5) uniform AtmosphereUniform {
  vec4 weather;
  vec4 cloud;
  vec4 shafts;
  vec4 rain;
  vec4 post;
} atmosphere;
// Half-resolution, depth-aware world-sun shafts. This is deliberately a
// texture of light accumulated from the world-space sun, never a screen-UV
// substitute for the sun disk itself.
layout(set=0,binding=6) uniform sampler2D sunShafts;
layout(std140,set=0,binding=4) uniform OverlayUniform {
  vec4 header;
  vec4 graphics;
  vec4 effects;
  vec4 gameplay;
  vec4 hotbar0;
  vec4 hotbar1;
  vec4 hotbar2;
  vec4 inventoryMeta;
  vec4 inventoryPage;
  vec4 inventoryItems[9];
  vec4 inventorySearch[4];
  vec4 inventoryName[4];
} ui;
layout(push_constant) uniform PushConstants { mat4 viewProjection; mat4 lightViewProjection; vec4 cameraAndLight; vec4 renderParams; vec4 sunDirection; vec4 sunPosition; vec4 cameraRight; vec4 cameraUp; vec4 cameraForward; } pc;
layout(location=0) in vec2 skyUv;
layout(location=0) out vec4 outColor;

float saturate(float v) { return clamp(v, 0.0, 1.0); }
vec3 saturate(vec3 v) { return clamp(v, vec3(0.0), vec3(1.0)); }

float luminance(vec3 c) {
  return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

vec3 acesFilm(vec3 x) {
  const float a = 2.51;
  const float b = 0.03;
  const float c = 2.43;
  const float d = 0.59;
  const float e = 0.14;
  return saturate((x * (a * x + b)) / (x * (c * x + d) + e));
}

vec3 brightPart(vec3 c, float threshold, float knee) {
  float l = luminance(c);
  float soft = saturate((l - threshold + knee) / max(2.0 * knee, 0.0001));
  float amount = max(l - threshold, 0.0) + soft * soft * knee;
  return c * (amount / max(l, 0.0001));
}

float hash12(vec2 p) {
  vec3 p3 = fract(vec3(p.xyx) * 0.1031);
  p3 += dot(p3, p3.yzx + 33.33);
  return fract((p3.x + p3.y) * p3.z);
}

// The sample points are expressed in world coordinates around the camera.
// It is not physically exact volumetric rain, but it stays tied to vertical
// world cells while remaining a tiny post-process cost.
float worldAnchoredRain(vec3 rayDir, vec2 uv) {
  float precipitation = saturate(atmosphere.weather.y);
  if (precipitation <= 0.001) return 0.0;
  float best = 0.0;
  float time = pc.sunDirection.w;
  for (int i = 0; i < 3; ++i) {
    float distance = 10.0 + float(i) * 13.0;
    vec3 p = pc.cameraAndLight.xyz + rayDir * distance;
    vec2 cell = floor(p.xz * 0.42);
    float seed = hash12(cell + vec2(float(i) * 17.0, 3.7));
    float horizontal = length(fract(p.xz * 0.42) - 0.5);
    float falling = fract((p.y - time * 16.0 - seed * 31.0) * 0.19);
    float streak = (1.0 - smoothstep(0.032, 0.090, horizontal)) *
      smoothstep(0.0, 0.16, falling) * (1.0 - smoothstep(0.58, 0.97, falling));
    best = max(best, streak * (0.42 + 0.58 * seed));
  }
  // Quiet the very near-horizontal view where the short ray approximation
  // would otherwise turn into a dense screen curtain.
  return best * precipitation * smoothstep(-0.25, 0.35, rayDir.y) * atmosphere.rain.w;
}

float roundedBox(vec2 p, vec2 center, vec2 halfSize, float radius) {
  vec2 q = abs(p - center) - halfSize + radius;
  float distanceToEdge = min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - radius;
  return 1.0 - smoothstep(-0.7, 0.7, distanceToEdge);
}

#define P4(a,b,c,d) (uint(a) | (uint(b) << 8u) | (uint(c) << 16u) | (uint(d) << 24u))
const uvec4 labels[103] = uvec4[](
  uvec4(P4(83,69,84,84),P4(73,78,71,83),0,0),                         // SETTINGS
  uvec4(P4(70,85,76,76),P4(83,67,82,69),P4(69,78,0,0),0),             // FULLSCREEN
  uvec4(P4(81,85,65,76),P4(73,84,89,0),0,0),                           // QUALITY
  uvec4(P4(86,73,69,87),P4(32,68,73,83),P4(84,65,78,67),P4(69,0,0,0)),// VIEW DISTANCE
  uvec4(P4(70,79,86,0),0,0,0),                                        // FOV
  uvec4(P4(83,72,65,68),P4(79,87,83,0),0,0),                           // SHADOWS
  uvec4(P4(65,84,77,79),P4(83,80,72,69),P4(82,69,0,0),0),              // ATMOSPHERE
  uvec4(P4(87,65,84,69),P4(82,0,0,0),0,0),                             // WATER
  uvec4(P4(80,66,82,32),P4(77,65,84,69),P4(82,73,65,76),P4(83,0,0,0)),// PBR MATERIALS
  uvec4(P4(65,68,65,80),P4(84,73,86,69),0,0),                          // ADAPTIVE
  uvec4(P4(83,69,78,83),P4(73,84,73,86),P4(73,84,89,0),0),             // SENSITIVITY
  uvec4(P4(79,78,0,0),0,0,0),                                         // ON
  uvec4(P4(79,70,70,0),0,0,0),                                        // OFF
  uvec4(P4(70,65,83,84),0,0,0),                                       // FAST
  uvec4(P4(66,65,76,65),P4(78,67,69,68),0,0),                          // BALANCED
  uvec4(P4(67,73,78,69),P4(77,65,84,73),P4(67,0,0,0),0),               // CINEMATIC
  uvec4(P4(76,79,87,0),0,0,0),                                        // LOW
  uvec4(P4(77,69,68,73),P4(85,77,0,0),0,0),                            // MEDIUM
  uvec4(P4(72,73,71,72),0,0,0),                                       // HIGH
  uvec4(P4(65,82,82,79),P4(87,83,32,67),P4(72,65,78,71),P4(69,0,0,0)),// ARROWS CHANGE
  uvec4(P4(69,78,84,69),P4(82,32,65,80),P4(80,76,89,0),0),             // ENTER APPLY
  uvec4(P4(69,83,67,32),P4(67,76,79,83),P4(69,0,0,0),0),               // ESC CLOSE
  uvec4(P4(67,82,69,65),P4(84,73,86,69),P4(32,77,79,68),P4(69,0,0,0)),// CREATIVE MODE
  uvec4(P4(80,65,85,83),P4(69,68,0,0),0,0),                            // PAUSED
  uvec4(P4(52,32,67,72),P4(85,78,75,83),0,0),                          // 4 CHUNKS
  uvec4(P4(54,32,67,72),P4(85,78,75,83),0,0),                          // 6 CHUNKS
  uvec4(P4(56,32,67,72),P4(85,78,75,83),0,0),                          // 8 CHUNKS
  uvec4(P4(54,48,0,0),0,0,0),                                        // 60
  uvec4(P4(55,48,0,0),0,0,0),                                        // 70
  uvec4(P4(56,48,0,0),0,0,0),                                        // 80
  uvec4(P4(57,48,0,0),0,0,0),                                        // 90
  uvec4(P4(79,80,69,78),P4(32,83,69,84),P4(84,73,78,71),P4(83,0,0,0)),// OPEN SETTINGS
  uvec4(P4(70,49,49,32),P4(70,85,76,76),P4(83,67,82,69),P4(69,78,0,0)),// F11 FULLSCREEN
  uvec4(P4(87,72,69,69),P4(76,32,66,76),P4(79,67,75,83),0),           // WHEEL BLOCKS
  uvec4(P4(75,79,65,86),P4(79,88,69,76),0,0),                         // KOAVOXEL
  uvec4(P4(67,79,78,84),P4(73,78,85,69),0,0),                         // CONTINUE
  uvec4(P4(87,79,82,76),P4(68,83,0,0),0,0),                           // WORLDS
  uvec4(P4(67,82,69,68),P4(73,84,83,0),0,0),                          // CREDITS
  uvec4(P4(69,88,73,84),0,0,0),                                      // EXIT
  uvec4(P4(83,69,76,69),P4(67,84,32,87),P4(79,82,76,68),0),           // SELECT WORLD
  uvec4(P4(65,67,84,73),P4(86,69,32,87),P4(79,82,76,68),0),           // ACTIVE WORLD
  uvec4(P4(69,78,84,69),P4(82,32,80,76),P4(65,89,0,0),0),             // ENTER PLAY
  uvec4(P4(71,65,77,69),P4(32,80,65,85),P4(83,69,68,0),0),            // GAME PAUSED
  uvec4(P4(82,69,83,85),P4(77,69,0,0),0,0),                           // RESUME
  uvec4(P4(74,79,85,82),P4(78,65,76,0),0,0),                          // JOURNAL
  uvec4(P4(66,73,79,77),P4(69,83,0,0),0,0),                           // BIOMES
  uvec4(P4(76,65,78,68),P4(77,65,82,75),P4(83,0,0,0),0),              // LANDMARKS
  uvec4(P4(67,72,65,76),P4(76,69,78,71),P4(69,83,0,0),0),             // CHALLENGES
  uvec4(P4(66,76,79,67),P4(75,32,80,65),P4(76,69,84,84),P4(69,0,0,0)),// BLOCK PALETTE
  uvec4(P4(65,76,76,32),P4(66,76,79,67),P4(75,83,32,79),P4(80,69,78,0)),// ALL BLOCKS OPEN
  uvec4(P4(80,72,79,84),P4(79,32,77,79),P4(68,69,0,0),0),             // PHOTO MODE
  uvec4(P4(67,65,80,84),P4(85,82,69,0),0,0),                           // CAPTURE
  uvec4(P4(67,76,79,83),P4(69,0,0,0),0,0),                            // CLOSE
  uvec4(P4(69,83,67,32),P4(66,65,67,75),0,0),                         // ESC BACK
  uvec4(P4(79,82,73,71),P4(73,78,65,76),P4(32,86,79,88),P4(69,76,0,0)),// ORIGINAL VOXEL
  uvec4(P4(77,65,68,69),P4(32,70,79,82),P4(32,68,65,89),P4(85,78,0,0)),// MADE FOR DAYUN
  uvec4(P4(76,79,65,68),P4(73,78,71,0),0,0),                          // LOADING
  uvec4(P4(83,65,86,73),P4(78,71,0,0),0,0),                           // SAVING
  uvec4(P4(69,82,82,79),P4(82,0,0,0),0,0),                            // ERROR
  uvec4(P4(80,65,76,69),P4(84,84,69,0),0,0),                          // PALETTE
  uvec4(P4(74,79,85,82),P4(78,65,76,0),0,0),                          // JOURNAL
  uvec4(P4(80,72,79,84),P4(79,0,0,0),0,0),                            // PHOTO
  uvec4(P4(69,78,84,69),P4(82,32,83,69),P4(76,69,67,84),0),           // ENTER SELECT
  uvec4(P4(80,69,65,67),P4(69,70,85,76),P4(32,65,68,86),P4(69,78,84,0)),// PEACEFUL ADVENT
  uvec4(P4(49,50,32,76),P4(65,78,68,77),P4(65,82,75,83),0),           // 12 LANDMARKS
  uvec4(P4(56,32,66,73),P4(79,77,69,83),0,0),                         // 8 BIOMES
  uvec4(P4(66,85,73,76),P4(68,32,69,88),P4(80,76,79,82),P4(69,0,0,0)),// BUILD EXPLORE
  uvec4(P4(82,69,84,85),P4(82,78,32,84),P4(79,32,84,73),P4(84,76,69,0)),// RETURN TO TITLE
  uvec4(P4(83,65,86,69),P4(32,65,78,68),P4(32,81,85,73),P4(84,0,0,0)),// SAVE AND QUIT
  uvec4(P4(73,78,86,69),P4(78,84,79,82),P4(89,0,0,0),0),              // INVENTORY
  uvec4(P4(67,82,69,65),P4(84,73,86,69),0,0),                         // CREATIVE
  uvec4(P4(65,76,76,0),0,0,0),                                       // ALL
  uvec4(P4(78,65,84,85),P4(82,69,0,0),0,0),                           // NATURE
  uvec4(P4(66,85,73,76),P4(68,73,78,71),0,0),                         // BUILDING
  uvec4(P4(68,69,67,79),P4(82,65,84,73),P4(86,69,0,0),0),             // DECORATIVE
  uvec4(P4(83,69,65,82),P4(67,72,0,0),0,0),                           // SEARCH
  uvec4(P4(83,69,76,69),P4(67,84,69,68),0,0),                         // SELECTED
  uvec4(P4(80,65,71,69),0,0,0),                                      // PAGE
  uvec4(P4(84,65,82,71),P4(69,84,32,83),P4(76,79,84,0),0),            // TARGET SLOT
  uvec4(P4(69,78,84,69),P4(82,32,65,83),P4(83,73,71,78),0),           // ENTER ASSIGN
  uvec4(P4(84,65,66,32),P4(67,65,84,69),P4(71,79,82,89),0),           // TAB CATEGORY
  uvec4(P4(84,89,80,69),P4(32,84,79,32),P4(83,69,65,82),P4(67,72,0,0)),// TYPE TO SEARCH
  uvec4(P4(49,45,57,32),P4(84,65,82,71),P4(69,84,0,0),0),             // 1-9 TARGET
  uvec4(P4(65,82,82,79),P4(87,83,32,77),P4(79,86,69,0),0),            // ARROWS MOVE
  uvec4(P4(76,79,67,75),P4(69,68,0,0),0,0),                           // LOCKED
  uvec4(P4(70,73,78,73),P4(83,72,32,67),P4(72,65,76,76),P4(69,78,71,69)),// FINISH CHALLENGE
  uvec4(P4(69,83,67,32),P4(82,69,83,85),P4(77,69,0,0),0),             // ESC RESUME
  uvec4(P4(67,79,78,84),P4(82,79,76,83),0,0),                         // CONTROLS
  uvec4(P4(65,67,84,73),P4(79,78,0,0),0,0),                           // ACTION
  uvec4(P4(80,82,73,77),P4(65,82,89,0),0,0),                          // PRIMARY
  uvec4(P4(83,69,67,79),P4(78,68,65,82),P4(89,0,0,0),0),              // SECONDARY
  uvec4(P4(66,73,78,68),P4(73,78,71,0),0,0),                          // BINDING
  uvec4(P4(69,78,84,69),P4(82,32,82,69),P4(66,73,78,68),0),           // ENTER REBIND
  uvec4(P4(66,65,67,75),P4(83,80,65,67),P4(69,32,67,76),P4(69,65,82,0)),// BACKSPACE CLEAR
  uvec4(P4(82,32,82,69),P4(83,69,84,32),P4(68,69,70,65),P4(85,76,84,83)),// R RESET DEFAULTS
  uvec4(P4(84,65,66,32),P4(71,82,65,80),P4(72,73,67,83),0),           // TAB GRAPHICS
  uvec4(P4(80,82,69,83),P4(83,32,65,32),P4(75,69,89,0),0),            // PRESS A KEY
  uvec4(P4(69,78,84,69),P4(82,32,82,69),P4(80,76,65,67),P4(69,0,0,0)),// ENTER REPLACE
  uvec4(P4(78,79,84,32),P4(65,76,76,79),P4(87,69,68,0),0),            // NOT ALLOWED
  uvec4(P4(83,65,86,69),P4(68,0,0,0),0,0),                            // SAVED
  uvec4(P4(87,65,76,75),P4(73,78,71,0),0,0),                          // WALKING
  uvec4(P4(70,76,89,73),P4(78,71,0,0),0,0),                           // FLYING
  uvec4(P4(84,65,66,32),P4(67,79,78,84),P4(82,79,76,83),0)            // TAB CONTROLS
);
const int labelLengths[103] = int[](8,10,7,13,3,7,10,5,13,8,11,2,3,4,8,9,3,6,4,13,11,9,13,6,8,8,8,2,2,2,2,13,14,12,
  8,8,6,7,4,12,12,10,11,6,7,6,9,10,13,15,10,7,5,8,14,14,7,6,5,7,7,5,12,15,12,8,13,
  15,13,9,8,3,6,8,10,6,8,4,11,12,12,14,10,11,6,16,10,
  8,6,7,9,7,12,15,16,12,11,13,11,5,7,6,12);

uint labelCharacter(int label, int index) {
  uint packed = labels[label][index >> 2];
  return (packed >> (uint(index & 3) * 8u)) & 255u;
}

float textMask(vec2 p, vec2 origin, float scale, int label) {
  vec2 local = (p - origin) / scale;
  if (local.x < 0.0 || local.y < 0.0 || local.y >= 16.0) return 0.0;
  int character = int(floor(local.x / 10.0));
  if (character < 0 || character >= labelLengths[label]) return 0.0;
  uint code = labelCharacter(label, character);
  vec2 glyphUv = vec2(fract(local.x / 10.0), local.y / 16.0);
  // Material layers 0..37 are reserved for BlockId. Glyphs are appended after
  // BlockCount so UI text can never sample the new adventure decorations.
  float layer = 38.0 + float(code - 32u);
  return texture(blockTextures, vec3(glyphUv, layer)).a;
}

uint inventoryTextCharacter(int index, bool selectedName) {
  vec4 packed = selectedName
    ? ui.inventoryName[index >> 2]
    : ui.inventorySearch[index >> 2];
  return uint(clamp(round(packed[index & 3]), 0.0, 255.0));
}

float inventoryTextMask(vec2 p, vec2 origin, float scale, bool selectedName) {
  vec2 local = (p - origin) / scale;
  if (local.x < 0.0 || local.y < 0.0 || local.y >= 16.0) return 0.0;
  int character = int(floor(local.x / 10.0));
  if (character < 0 || character >= 16) return 0.0;
  uint code = inventoryTextCharacter(character, selectedName);
  if (code < 32u || code > 126u) return 0.0;
  vec2 glyphUv = vec2(fract(local.x / 10.0), local.y / 16.0);
  return texture(blockTextures, vec3(glyphUv, 38.0 + float(code - 32u))).a;
}

float glyphMask(vec2 p, vec2 origin, float scale, uint code) {
  vec2 local = (p - origin) / scale;
  if (local.x < 0.0 || local.y < 0.0 || local.x >= 10.0 || local.y >= 16.0 ||
      code < 32u || code > 126u) return 0.0;
  return texture(blockTextures,
    vec3(vec2(local.x / 10.0, local.y / 16.0), 38.0 + float(code - 32u))).a;
}

float inventoryItem(int index) {
  return ui.inventoryItems[index >> 2][index & 3];
}

float hotbarLayer(int slot) {
  if (slot < 4) return ui.hotbar0[slot];
  if (slot < 8) return ui.hotbar1[slot - 4];
  return ui.hotbar2.x;
}

int qualityLabel(int quality) {
  return quality <= 0 ? 16 : (quality == 1 ? 17 : 18);
}

int settingValueLabel(int row) {
  if (row == 0) return ui.header.w > 0.5 ? 11 : 12;
  if (row == 1) return 13 + clamp(int(round(ui.graphics.x)), 0, 2);
  if (row == 2) return 24 + clamp(int(round(ui.graphics.y)), 0, 2);
  if (row == 3) return 27 + clamp(int(round(ui.graphics.z)), 0, 3);
  if (row == 4) return qualityLabel(clamp(int(round(ui.gameplay.x)), 0, 2));
  if (row == 5) {
    int shadow = int(round(ui.graphics.w));
    return shadow <= 0 ? 12 : (shadow == 1 ? 16 : 18);
  }
  if (row == 6) return qualityLabel(clamp(int(round(ui.effects.x)), 0, 2));
  if (row == 7) return qualityLabel(clamp(int(round(ui.effects.y)), 0, 2));
  if (row == 8) return ui.effects.z > 0.5 ? 11 : 12;
  return ui.effects.w > 0.5 ? 11 : 12;
}

void main() {
  vec2 uv = clamp(skyUv, vec2(0.0), vec2(1.0));
  vec2 ndc = uv * 2.0 - 1.0;
  // Same Y flip as the sky pass, matching the terrain projection.
  ndc.y = -ndc.y;
  vec3 rayDir = normalize(pc.cameraForward.xyz + pc.cameraRight.xyz * ndc.x + pc.cameraUp.xyz * ndc.y);
  vec3 sunDir = normalize(pc.sunDirection.xyz);
  float sunDot = saturate(dot(rayDir, sunDir));
  vec2 texel = 1.0 / vec2(textureSize(sceneColor, 0));
  float day = saturate(pc.cameraAndLight.w);
  float atmosphereStrength = clamp(pc.renderParams.y, 0.0, 1.5);
  float waterQuality = clamp(pc.renderParams.z, 0.0, 1.5);

  vec3 color = texture(sceneColor, uv).rgb;

  float bloomThreshold = mix(0.82, 0.68, day) - atmosphereStrength * 0.04;
  // A compact nine-tap bloom keeps the wide soft glow while nearly halving
  // full-resolution scene samples compared with the previous composite.
  vec3 bloom = brightPart(color, bloomThreshold, 0.22) * 0.20;
  bloom += brightPart(texture(sceneColor, uv + texel * vec2( 2.5,  0.0)).rgb, bloomThreshold, 0.23) * 0.115;
  bloom += brightPart(texture(sceneColor, uv + texel * vec2(-2.5,  0.0)).rgb, bloomThreshold, 0.23) * 0.115;
  bloom += brightPart(texture(sceneColor, uv + texel * vec2( 0.0,  2.5)).rgb, bloomThreshold, 0.23) * 0.115;
  bloom += brightPart(texture(sceneColor, uv + texel * vec2( 0.0, -2.5)).rgb, bloomThreshold, 0.23) * 0.115;
  bloom += brightPart(texture(sceneColor, uv + texel * vec2( 5.0,  5.0)).rgb, bloomThreshold, 0.26) * 0.070;
  bloom += brightPart(texture(sceneColor, uv + texel * vec2(-5.0,  5.0)).rgb, bloomThreshold, 0.26) * 0.070;
  bloom += brightPart(texture(sceneColor, uv + texel * vec2( 5.0, -5.0)).rgb, bloomThreshold, 0.26) * 0.070;
  bloom += brightPart(texture(sceneColor, uv + texel * vec2(-5.0, -5.0)).rgb, bloomThreshold, 0.26) * 0.070;

  // Post sun glare follows the same world-space sky ray as the sun disk.
  float sunVisible = smoothstep(-0.04, 0.10, sunDir.y);
  float reverseDepth = texture(sceneDepth, uv).r;
  float skyVisibility = 1.0 - smoothstep(0.0, 0.00001, reverseDepth);
  float glareScale = 1.0 - saturate(atmosphere.shafts.z) * 0.72;
  float sunGlare = pow(sunDot, 128.0) * sunVisible * day * atmosphereStrength * skyVisibility * glareScale;
  float radialRay = pow(sunDot, 18.0) * smoothstep(0.0, 0.95, rayDir.y * 0.5 + 0.5) * sunVisible * day * atmosphereStrength * skyVisibility * 0.28 * glareScale;
  vec3 sunColor = mix(vec3(1.0, 0.45, 0.22), vec3(1.0, 0.82, 0.48), day);

  color += bloom * mix(0.20, 0.38, atmosphereStrength);
  color += sunColor * (sunGlare * 0.020 + radialRay * 0.014);
  color += texture(sunShafts, uv).rgb * saturate(atmosphere.shafts.x);

  float rain = worldAnchoredRain(rayDir, uv);
  // The value is intentionally subtle. Rain brightens only in the HDR scene
  // response and remains beneath the post-tone-map HUD.
  color += vec3(0.33, 0.42, 0.52) * rain * (0.12 + 0.18 * day);

  float exposure = mix(0.94, 1.02, day) * mix(0.98, 1.035, atmosphereStrength);
  exposure *= exp2(clamp(atmosphere.post.x, -2.0, 2.0));
  vec3 filmic = acesFilm(color * exposure);
  color = mix(saturate(color), filmic, 0.68);

  float sat = mix(0.97, 1.01, day) + waterQuality * 0.004;
  color = mix(vec3(luminance(color)), color, sat);
  color *= vec3(1.020, 1.000, 0.985);

  // The preferred swapchain is sRGB, so the attachment performs the only
  // linear-to-display conversion. Applying a manual gamma here would double it.
  color = saturate(color);

  // Lightweight creative HUD. It is composed after tone mapping so its values
  // are stable UI colors and do not feed bloom or photographic exposure.
  vec2 pixelResolution = vec2(textureSize(sceneColor, 0));
  float uiScale = clamp(pixelResolution.y / 720.0, 0.75, 1.65);
  vec2 canvas = pixelResolution / uiScale;
  vec2 p = gl_FragCoord.xy / uiScale;
  // Mode 12 is a renderer-owned clean-capture mode. The visible overlay state
  // is restored on the following frame; no UI branch runs for the PNG frame.
  int uiMode = clamp(int(round(ui.header.x)), 0, 12);

  if (uiMode == 12) {
    // Intentionally empty: preserve the fully graded scene without gameplay
    // HUD, menus, or the photo-mode help strip.
  } else if (uiMode == 0) {
    vec2 crossCenter = canvas * 0.5;
    if (all(lessThanEqual(abs(p - crossCenter), vec2(9.0)))) {
      float crossOuter = max(
        roundedBox(p, crossCenter, vec2(1.6, 8.0), 1.0),
        roundedBox(p, crossCenter, vec2(8.0, 1.6), 1.0));
      float crossInner = max(
        roundedBox(p, crossCenter, vec2(0.65, 6.2), 0.5),
        roundedBox(p, crossCenter, vec2(6.2, 0.65), 0.5));
      color = mix(color, vec3(0.02, 0.025, 0.035), crossOuter * 0.82);
      color = mix(color, vec3(0.96, 0.99, 1.0), crossInner * 0.94);
    }

    const float slotStep = 46.0;
    vec2 hotbarCenter = vec2(canvas.x * 0.5, canvas.y - 38.0);
    int selectedSlot = clamp(int(round(ui.header.z)), 0, 8);
    if (all(lessThanEqual(abs(p - hotbarCenter), vec2(slotStep * 4.0 + 22.0, 22.0)))) {
      for (int slot = 0; slot < 9; ++slot) {
        vec2 center = hotbarCenter + vec2(float(slot - 4) * slotStep, 0.0);
        float outer = roundedBox(p, center, vec2(21.0), 5.0);
        float inner = roundedBox(p, center, vec2(slot == selectedSlot ? 17.8 : 19.0), 3.5);
        float border = saturate(outer - inner);
        color = mix(color, vec3(0.025, 0.035, 0.055), inner * 0.78);
        vec3 borderColor = slot == selectedSlot ? vec3(0.50, 0.94, 1.0) : vec3(0.62, 0.69, 0.76);
        color = mix(color, borderColor, border * (slot == selectedSlot ? 0.96 : 0.55));
        vec2 iconUv = (p - (center - vec2(13.0))) / 26.0;
        if (all(greaterThanEqual(iconUv, vec2(0.0))) && all(lessThanEqual(iconUv, vec2(1.0)))) {
          vec4 icon = texture(blockTextures, vec3(iconUv, hotbarLayer(slot)));
          float iconMask = roundedBox(p, center, vec2(13.0), 2.0) * icon.a;
          vec3 iconColor = mix(icon.rgb * 0.70, icon.rgb * 1.12, iconUv.y);
          color = mix(color, iconColor, iconMask * 0.92);
        }
      }
    }

    float titleShadow = textMask(p, vec2(21.5, 21.5), 0.92, 22);
    float title = textMask(p, vec2(20.0, 20.0), 0.92, 22);
    color = mix(color, vec3(0.01), titleShadow * 0.75);
    color = mix(color, vec3(0.67, 0.96, 1.0), title);
    color = mix(color, vec3(0.92), textMask(p, vec2(20.0, 42.0), 0.72, 31) * 0.88);
    color = mix(color, vec3(0.92), textMask(p, vec2(20.0, 58.0), 0.72, 32) * 0.88);
    color = mix(color, vec3(0.88), textMask(p, vec2(20.0, 74.0), 0.72, 33) * 0.82);
    int movementLabel = ui.gameplay.z > 0.5 ? 101 : 100;
    vec3 movementColor = ui.gameplay.z > 0.5 ? vec3(0.48, 0.92, 1.0) : vec3(0.58, 1.0, 0.70);
    color = mix(color, movementColor, textMask(p, vec2(20.0, 92.0), 0.76, movementLabel) * 0.94);
    if (ui.inventoryMeta.z > 0.5) {
      color = mix(color, vec3(1.0, 0.78, 0.32), textMask(p, vec2(92.0, 92.0), 0.76, 13) * 0.96);
    }
    if (ui.gameplay.y > 0.5) {
      float pauseWidth = float(labelLengths[23]) * 10.0 * 0.82;
      color = mix(color, vec3(1.0, 0.76, 0.30), textMask(p, vec2(canvas.x - pauseWidth - 20.0, 20.0), 0.82, 23));
    }
  } else if (uiMode == 1) {
    color *= 0.25;
    vec2 panelCenter = canvas * 0.5;
    vec2 panelHalf = vec2(min(360.0, canvas.x * 0.46), min(300.0, canvas.y * 0.46));
    float panel = roundedBox(p, panelCenter, panelHalf, 16.0);
    float panelInner = roundedBox(p, panelCenter, panelHalf - vec2(2.0), 14.0);
    color = mix(color, vec3(0.045, 0.065, 0.095), panel * 0.97);
    color = mix(color, vec3(0.065, 0.095, 0.135), panelInner * 0.46);
    float top = panelCenter.y - panelHalf.y;
    bool controlsPage = ui.inventoryMeta.x > 0.5;
    int settingsHeader = controlsPage ? 87 : 0;
    float headerWidth = float(labelLengths[settingsHeader]) * 10.0 * 1.55;
    color = mix(color, vec3(0.70, 0.96, 1.0), textMask(p, vec2(panelCenter.x - headerWidth * 0.5, top + 25.0), 1.55, settingsHeader));
    float divider = roundedBox(p, vec2(panelCenter.x, top + 58.0), vec2(panelHalf.x - 28.0, 0.65), 0.5);
    color = mix(color, vec3(0.20, 0.55, 0.72), divider * 0.72);

    if (!controlsPage) {
      const int rowLabels[10] = int[](1,2,3,4,10,5,6,7,8,9);
      int selectedRow = clamp(int(round(ui.header.y)), 0, 9);
      float rowStart = top + 78.0;
      for (int row = 0; row < 10; ++row) {
        float rowY = rowStart + float(row) * 38.0;
        if (row == selectedRow) {
          float selected = roundedBox(p, vec2(panelCenter.x, rowY + 8.0), vec2(panelHalf.x - 28.0, 16.0), 5.0);
          color = mix(color, vec3(0.10, 0.32, 0.45), selected * 0.88);
        }
        vec3 labelColor = row == selectedRow ? vec3(0.86, 0.98, 1.0) : vec3(0.72, 0.79, 0.86);
        color = mix(color, labelColor, textMask(p, vec2(panelCenter.x - panelHalf.x + 42.0, rowY), 0.92, rowLabels[row]));
        int valueLabel = settingValueLabel(row);
        vec3 valueColor = row == selectedRow ? vec3(0.46, 0.94, 1.0) : vec3(0.86, 0.89, 0.92);
        color = mix(color, valueColor, textMask(p, vec2(panelCenter.x + 92.0, rowY), 0.92, valueLabel));
      }
      float footerY = panelCenter.y + panelHalf.y - 37.0;
      float hintX = panelCenter.x - 252.0;
      color = mix(color, vec3(0.63, 0.72, 0.80), textMask(p, vec2(hintX, footerY), 0.66, 19));
      color = mix(color, vec3(0.63, 0.72, 0.80), textMask(p, vec2(hintX + 112.0, footerY), 0.66, 20));
      color = mix(color, vec3(0.63, 0.72, 0.80), textMask(p, vec2(hintX + 224.0, footerY), 0.66, 102));
      color = mix(color, vec3(0.63, 0.72, 0.80), textMask(p, vec2(hintX + 340.0, footerY), 0.66, 21));
    } else {
      float cardLeft = panelCenter.x - panelHalf.x + 42.0;
      float valueLeft = cardLeft + 154.0;
      color = mix(color, vec3(0.55, 0.88, 0.96), textMask(p, vec2(cardLeft, top + 104.0), 0.82, 88));
      color = mix(color, vec3(0.93, 0.98, 1.0), inventoryTextMask(p, vec2(valueLeft, top + 104.0), 0.82, false));

      int slotLabel = ui.inventoryMeta.y > 0.5 ? 90 : 89;
      float slotCard = roundedBox(p, vec2(panelCenter.x, top + 168.0), vec2(panelHalf.x - 56.0, 20.0), 6.0);
      color = mix(color, vec3(0.08, 0.28, 0.40), slotCard * 0.90);
      float slotWidth = float(labelLengths[slotLabel]) * 10.0 * 0.90;
      color = mix(color, vec3(0.55, 0.95, 1.0), textMask(p, vec2(panelCenter.x - slotWidth * 0.5, top + 161.0), 0.90, slotLabel));

      color = mix(color, vec3(0.55, 0.88, 0.96), textMask(p, vec2(cardLeft, top + 222.0), 0.82, 91));
      color = mix(color, vec3(0.98, 0.89, 0.70), inventoryTextMask(p, vec2(valueLeft, top + 222.0), 0.82, true));

      int controlStatus = clamp(int(round(ui.inventoryMeta.w)), 0, 4);
      int statusLabel = controlStatus == 1 ? 96 : (controlStatus == 2 ? 97 :
        (controlStatus == 3 ? 98 : (controlStatus == 4 ? 99 : 92)));
      vec3 statusColor = controlStatus == 2 ? vec3(1.0, 0.76, 0.32) :
        (controlStatus == 3 ? vec3(1.0, 0.47, 0.42) : vec3(0.60, 0.95, 1.0));
      float statusWidth = float(labelLengths[statusLabel]) * 10.0 * 0.92;
      color = mix(color, statusColor, textMask(p, vec2(panelCenter.x - statusWidth * 0.5, top + 278.0), 0.92, statusLabel));

      color = mix(color, vec3(0.66, 0.75, 0.82), textMask(p, vec2(cardLeft, top + 336.0), 0.68, 19));
      color = mix(color, vec3(0.66, 0.75, 0.82), textMask(p, vec2(cardLeft, top + 366.0), 0.68, 93));
      color = mix(color, vec3(0.66, 0.75, 0.82), textMask(p, vec2(cardLeft, top + 396.0), 0.68, 94));
      color = mix(color, vec3(0.66, 0.75, 0.82), textMask(p, vec2(cardLeft, top + 426.0), 0.68, 95));
      color = mix(color, vec3(0.66, 0.75, 0.82), textMask(p, vec2(cardLeft, top + 456.0), 0.68, 49));
    }
  } else if (uiMode == 6) {
    // Full creative inventory. Filtering, sorting, lock state, paging, and
    // assignment are owned by the CPU; this pass only presents the exact
    // visible page supplied through the std140 overlay block.
    color *= 0.20;
    vec2 panelCenter = canvas * 0.5;
    vec2 panelHalf = vec2(min(430.0, canvas.x * 0.47), min(330.0, canvas.y * 0.46));
    float panel = roundedBox(p, panelCenter, panelHalf, 18.0);
    float panelInner = roundedBox(p, panelCenter, panelHalf - vec2(2.0), 16.0);
    color = mix(color, vec3(0.026, 0.043, 0.069), panel * 0.98);
    color = mix(color, vec3(0.060, 0.103, 0.145), panelInner * 0.44);
    float top = panelCenter.y - panelHalf.y;

    float creativeWidth = float(labelLengths[70]) * 10.0 * 1.25;
    float inventoryWidth = float(labelLengths[69]) * 10.0 * 1.25;
    float titleWidth = creativeWidth + inventoryWidth + 14.0;
    float titleX = panelCenter.x - titleWidth * 0.5;
    color = mix(color, vec3(0.72, 0.97, 1.0),
      textMask(p, vec2(titleX, top + 18.0), 1.25, 70));
    color = mix(color, vec3(0.93, 0.80, 1.0),
      textMask(p, vec2(titleX + creativeWidth + 14.0, top + 18.0), 1.25, 69));
    float divider = roundedBox(p, vec2(panelCenter.x, top + 54.0), vec2(panelHalf.x - 32.0, 0.7), 0.5);
    color = mix(color, vec3(0.21, 0.62, 0.82), divider * 0.74);

    const int categoryLabels[4] = int[](71, 72, 73, 74);
    int category = clamp(int(round(ui.inventoryMeta.x)), 0, 3);
    for (int tab = 0; tab < 4; ++tab) {
      vec2 tabCenter = vec2(panelCenter.x + (float(tab) - 1.5) * 160.0, top + 80.0);
      float tabOuter = roundedBox(p, tabCenter, vec2(72.0, 17.0), 6.0);
      float tabInner = roundedBox(p, tabCenter, vec2(69.5, 14.5), 4.5);
      color = mix(color, tab == category ? vec3(0.09, 0.37, 0.51) : vec3(0.055, 0.105, 0.145), tabInner * 0.90);
      color = mix(color, tab == category ? vec3(0.47, 0.93, 1.0) : vec3(0.25, 0.40, 0.50),
        saturate(tabOuter - tabInner) * (tab == category ? 0.95 : 0.65));
      float tabWidth = float(labelLengths[categoryLabels[tab]]) * 10.0 * 0.72;
      color = mix(color, tab == category ? vec3(0.91, 0.99, 1.0) : vec3(0.68, 0.76, 0.82),
        textMask(p, vec2(tabCenter.x - tabWidth * 0.5, tabCenter.y - 6.0), 0.72, categoryLabels[tab]));
    }

    vec2 searchCenter = vec2(panelCenter.x, top + 120.0);
    vec2 searchHalf = vec2(panelHalf.x - 42.0, 17.0);
    float searchOuter = roundedBox(p, searchCenter, searchHalf, 6.0);
    float searchInner = roundedBox(p, searchCenter, searchHalf - vec2(2.0), 4.5);
    color = mix(color, vec3(0.018, 0.035, 0.052), searchInner * 0.94);
    color = mix(color, vec3(0.20, 0.52, 0.67), saturate(searchOuter - searchInner) * 0.82);
    float searchLeft = panelCenter.x - searchHalf.x;
    color = mix(color, vec3(0.49, 0.84, 0.92),
      textMask(p, vec2(searchLeft + 12.0, searchCenter.y - 6.0), 0.72, 75));
    int searchLength = clamp(int(round(ui.inventoryPage.y)), 0, 16);
    vec2 searchOrigin = vec2(searchLeft + 88.0, searchCenter.y - 6.0);
    if (searchLength > 0) {
      color = mix(color, vec3(0.91, 0.97, 1.0), inventoryTextMask(p, searchOrigin, 0.72, false));
      float cursorPulse = step(0.48, fract(ui.gameplay.w * 1.25));
      float cursor = roundedBox(p,
        vec2(searchOrigin.x + float(searchLength) * 7.2 + 1.0, searchCenter.y), vec2(0.7, 7.0), 0.4);
      color = mix(color, vec3(0.65, 0.95, 1.0), cursor * cursorPulse);
    } else {
      color = mix(color, vec3(0.38, 0.48, 0.57),
        textMask(p, searchOrigin, 0.64, 81));
    }

    int visibleCount = clamp(int(round(ui.inventoryMeta.z)), 0, 36);
    int selectedItem = clamp(int(round(ui.inventoryMeta.y)), 0, 35);
    if (abs(p.x - panelCenter.x) <= 250.0 && p.y >= top + 148.0 && p.y <= top + 360.0) {
      for (int item = 0; item < 36; ++item) {
        if (item >= visibleCount) break;
        float encoded = inventoryItem(item);
        if (encoded <= -50.0) continue;
        bool locked = encoded < 0.0;
        float layer = clamp(locked ? -encoded - 1.0 : encoded, 0.0, 37.0);
        int column = item % 9;
        int row = item / 9;
        vec2 center = vec2(panelCenter.x + float(column - 4) * 54.0,
          top + 177.0 + float(row) * 53.0);
        float outer = roundedBox(p, center, vec2(23.0), 5.0);
        float inner = roundedBox(p, center, vec2(20.2), 3.8);
        bool selected = item == selectedItem;
        color = mix(color, locked ? vec3(0.050, 0.060, 0.072) : vec3(0.075, 0.125, 0.165), inner * 0.94);
        color = mix(color, selected ? vec3(0.50, 0.94, 1.0) : vec3(0.24, 0.37, 0.45),
          saturate(outer - inner) * (selected ? 0.98 : 0.70));
        vec2 iconUv = (p - (center - vec2(16.0))) / 32.0;
        if (all(greaterThanEqual(iconUv, vec2(0.0))) && all(lessThanEqual(iconUv, vec2(1.0)))) {
          vec4 icon = texture(blockTextures, vec3(iconUv, layer));
          float iconMask = roundedBox(p, center, vec2(16.0), 2.5) * icon.a;
          vec3 iconColor = mix(icon.rgb * 0.72, icon.rgb * 1.10, iconUv.y);
          if (locked) iconColor = mix(vec3(luminance(iconColor)), iconColor, 0.18) * 0.50;
          color = mix(color, iconColor, iconMask * (locked ? 0.72 : 0.96));
        }
        if (locked) {
          color = mix(color, vec3(0.012, 0.016, 0.022), inner * 0.28);
          float lockWidth = float(labelLengths[84]) * 10.0 * 0.50;
          color = mix(color, vec3(0.92, 0.67, 0.48),
            textMask(p, vec2(center.x - lockWidth * 0.5, center.y - 4.0), 0.50, 84));
        }
      }
    }

    vec2 infoCenter = vec2(panelCenter.x, top + 385.0);
    vec2 infoHalf = vec2(panelHalf.x - 42.0, 21.0);
    float infoBox = roundedBox(p, infoCenter, infoHalf, 6.0);
    color = mix(color, vec3(0.035, 0.070, 0.098), infoBox * 0.92);
    float infoLeft = panelCenter.x - infoHalf.x;
    color = mix(color, vec3(0.50, 0.83, 0.91),
      textMask(p, vec2(infoLeft + 12.0, infoCenter.y - 6.0), 0.70, 76));
    if (visibleCount > 0) {
      color = mix(color, vec3(0.92, 0.98, 1.0),
        inventoryTextMask(p, vec2(infoLeft + 88.0, infoCenter.y - 7.0), 0.82, true));
      if (ui.inventoryPage.z > 0.5) {
        color = mix(color, vec3(0.55, 0.94, 1.0),
          textMask(p, vec2(panelCenter.x + panelHalf.x - 146.0, infoCenter.y - 5.0), 0.62, 79));
      } else {
        color = mix(color, vec3(1.0, 0.62, 0.40),
          textMask(p, vec2(panelCenter.x + 92.0, infoCenter.y - 6.0), 0.68, 84));
        color = mix(color, vec3(0.88, 0.70, 0.58),
          textMask(p, vec2(panelCenter.x + 144.0, infoCenter.y - 5.0), 0.55, 85));
      }
    }

    int page = clamp(int(round(ui.inventoryMeta.w)) + 1, 1, 9);
    int pageCount = clamp(int(round(ui.inventoryPage.x)), 1, 9);
    int targetSlot = clamp(int(round(ui.inventoryPage.w)), 0, 8);
    float detailY = top + 422.0;
    float pageX = panelCenter.x - panelHalf.x + 54.0;
    color = mix(color, vec3(0.58, 0.74, 0.82), textMask(p, vec2(pageX, detailY), 0.72, 77));
    color = mix(color, vec3(0.89, 0.96, 1.0), glyphMask(p, vec2(pageX + 40.0, detailY), 0.72, uint(48 + page)));
    color = mix(color, vec3(0.48, 0.60, 0.68), glyphMask(p, vec2(pageX + 50.0, detailY), 0.72, 47u));
    color = mix(color, vec3(0.89, 0.96, 1.0), glyphMask(p, vec2(pageX + 60.0, detailY), 0.72, uint(48 + pageCount)));
    float targetX = panelCenter.x + 94.0;
    color = mix(color, vec3(0.58, 0.74, 0.82), textMask(p, vec2(targetX, detailY), 0.72, 78));
    color = mix(color, vec3(0.57, 0.95, 1.0), glyphMask(p, vec2(targetX + 88.0, detailY), 0.72, uint(49 + targetSlot)));

    vec2 targetBarCenter = vec2(panelCenter.x, top + 462.0);
    for (int slot = 0; slot < 9; ++slot) {
      vec2 center = targetBarCenter + vec2(float(slot - 4) * 43.0, 0.0);
      float outer = roundedBox(p, center, vec2(18.5), 4.0);
      float inner = roundedBox(p, center, vec2(slot == targetSlot ? 15.0 : 16.0), 2.8);
      color = mix(color, vec3(0.028, 0.048, 0.067), inner * 0.94);
      color = mix(color, slot == targetSlot ? vec3(0.53, 0.96, 1.0) : vec3(0.31, 0.43, 0.51),
        saturate(outer - inner) * (slot == targetSlot ? 0.98 : 0.66));
      vec2 iconUv = (p - (center - vec2(12.0))) / 24.0;
      if (all(greaterThanEqual(iconUv, vec2(0.0))) && all(lessThanEqual(iconUv, vec2(1.0)))) {
        vec4 icon = texture(blockTextures, vec3(iconUv, hotbarLayer(slot)));
        color = mix(color, icon.rgb, icon.a * 0.90);
      }
    }

    float hintsLeft = panelCenter.x - panelHalf.x + 62.0;
    float hintsRight = panelCenter.x + panelHalf.x;
    color = mix(color, vec3(0.63, 0.74, 0.82), textMask(p, vec2(hintsLeft, top + 505.0), 0.66, 83));
    color = mix(color, vec3(0.63, 0.74, 0.82), textMask(p, vec2(panelCenter.x - 66.0, top + 505.0), 0.66, 79));
    color = mix(color, vec3(0.63, 0.74, 0.82), textMask(p, vec2(hintsRight - 136.0, top + 505.0), 0.66, 82));
    color = mix(color, vec3(0.53, 0.68, 0.77), textMask(p, vec2(hintsLeft, top + 534.0), 0.66, 80));
    color = mix(color, vec3(0.53, 0.68, 0.77), textMask(p, vec2(panelCenter.x - 50.0, top + 534.0), 0.66, 81));
    color = mix(color, vec3(0.53, 0.68, 0.77), textMask(p, vec2(hintsRight - 116.0, top + 534.0), 0.66, 53));
  } else if (uiMode == 7) {
    // Photo mode deliberately hides the gameplay HUD. Only a compact control
    // strip remains, keeping the captured scene clean while controls stay
    // discoverable before F2 is pressed.
    vec2 stripCenter = vec2(canvas.x * 0.5, canvas.y - 28.0);
    float strip = roundedBox(p, stripCenter, vec2(245.0, 20.0), 8.0);
    color = mix(color, vec3(0.025, 0.040, 0.060), strip * 0.78);
    color = mix(color, vec3(0.68, 0.96, 1.0), textMask(p, vec2(stripCenter.x - 222.0, stripCenter.y - 8.0), 0.78, 50));
    color = mix(color, vec3(0.92), textMask(p, vec2(stripCenter.x - 92.0, stripCenter.y - 7.0), 0.70, 51));
    color = mix(color, vec3(0.80), textMask(p, vec2(stripCenter.x + 48.0, stripCenter.y - 7.0), 0.70, 52));
  } else {
    color *= (uiMode == 2 ? 0.18 : 0.28);
    vec2 panelCenter = canvas * 0.5;
    vec2 panelHalf = vec2(min(350.0, canvas.x * 0.45), min(260.0, canvas.y * 0.43));
    float panel = roundedBox(p, panelCenter, panelHalf, 18.0);
    float panelInner = roundedBox(p, panelCenter, panelHalf - vec2(2.0), 16.0);
    color = mix(color, vec3(0.028, 0.045, 0.072), panel * 0.975);
    color = mix(color, vec3(0.060, 0.100, 0.145), panelInner * 0.42);
    float top = panelCenter.y - panelHalf.y;

    int headerLabel = uiMode == 2 ? 34 : (uiMode == 3 ? 39 : (uiMode == 4 ? 42 :
      (uiMode == 5 ? 44 : (uiMode == 6 ? 48 : (uiMode == 8 ? 54 :
      (uiMode == 9 ? 56 : (uiMode == 10 ? 57 : 58)))))));
    float headerScale = uiMode == 2 ? 2.0 : 1.45;
    float headerWidth = float(labelLengths[headerLabel]) * 10.0 * headerScale;
    color = mix(color, vec3(0.69, 0.96, 1.0), textMask(p, vec2(panelCenter.x - headerWidth * 0.5, top + 31.0), headerScale, headerLabel));
    float divider = roundedBox(p, vec2(panelCenter.x, top + 72.0), vec2(panelHalf.x - 30.0, 0.7), 0.5);
    color = mix(color, vec3(0.20, 0.61, 0.82), divider * 0.72);

    if (uiMode == 2) {
      float subtitleWidth = float(labelLengths[63]) * 10.0 * 0.78;
      color = mix(color, vec3(0.86, 0.77, 0.96), textMask(p, vec2(panelCenter.x - subtitleWidth * 0.5, top + 79.0), 0.78, 63));
      const int titleRows[5] = int[](35, 36, 0, 37, 38);
      int selected = clamp(int(round(ui.header.y)), 0, 4);
      for (int row = 0; row < 5; ++row) {
        float rowY = top + 125.0 + float(row) * 47.0;
        if (row == selected) {
          float selection = roundedBox(p, vec2(panelCenter.x, rowY + 9.0), vec2(150.0, 19.0), 7.0);
          color = mix(color, vec3(0.10, 0.38, 0.54), selection * 0.88);
        }
        float width = float(labelLengths[titleRows[row]]) * 10.0;
        color = mix(color, row == selected ? vec3(0.88, 0.99, 1.0) : vec3(0.68, 0.76, 0.84),
          textMask(p, vec2(panelCenter.x - width * 0.5, rowY), 1.0, titleRows[row]));
      }
    } else if (uiMode == 3) {
      float item = roundedBox(p, vec2(panelCenter.x, top + 132.0), vec2(panelHalf.x - 48.0, 35.0), 9.0);
      color = mix(color, vec3(0.09, 0.30, 0.43), item * 0.85);
      color = mix(color, vec3(0.86, 0.98, 1.0), textMask(p, vec2(panelCenter.x - 92.0, top + 120.0), 0.95, 40));
      color = mix(color, vec3(0.64, 0.91, 1.0), textMask(p, vec2(panelCenter.x - 58.0, top + 181.0), 0.78, 41));
      color = mix(color, vec3(0.65, 0.72, 0.80), textMask(p, vec2(panelCenter.x - 48.0, panelCenter.y + panelHalf.y - 40.0), 0.68, 53));
    } else if (uiMode == 4) {
      const int pauseRows[4] = int[](43, 0, 67, 68);
      int selected = clamp(int(round(ui.header.y)), 0, 3);
      for (int row = 0; row < 4; ++row) {
        float rowY = top + 116.0 + float(row) * 50.0;
        vec2 rowCenter = vec2(panelCenter.x, rowY + 8.0);
        float rowOuter = roundedBox(p, rowCenter, vec2(panelHalf.x - 62.0, 19.0), 7.0);
        float rowInner = roundedBox(p, rowCenter, vec2(panelHalf.x - 65.0, 16.0), 5.0);
        color = mix(color, row == selected ? vec3(0.09, 0.35, 0.49) : vec3(0.045, 0.085, 0.118), rowInner * 0.90);
        color = mix(color, row == selected ? vec3(0.49, 0.93, 1.0) : vec3(0.18, 0.30, 0.38),
          saturate(rowOuter - rowInner) * (row == selected ? 0.94 : 0.58));
        float width = float(labelLengths[pauseRows[row]]) * 10.0 * 0.92;
        color = mix(color, row == selected ? vec3(0.91, 0.99, 1.0) : vec3(0.70, 0.78, 0.84),
          textMask(p, vec2(panelCenter.x - width * 0.5, rowY), 0.92, pauseRows[row]));
      }
      float footerWidth = float(labelLengths[86]) * 10.0 * 0.66;
      color = mix(color, vec3(0.58, 0.69, 0.77),
        textMask(p, vec2(panelCenter.x - footerWidth * 0.5,
          panelCenter.y + panelHalf.y - 39.0), 0.66, 86));
    } else if (uiMode == 5) {
      const int journalRows[4] = int[](45, 46, 47, 64);
      for (int row = 0; row < 4; ++row) {
        float rowY = top + 112.0 + float(row) * 50.0;
        float card = roundedBox(p, vec2(panelCenter.x, rowY + 9.0), vec2(panelHalf.x - 54.0, 18.0), 6.0);
        color = mix(color, vec3(0.07, 0.18, 0.27), card * 0.82);
        color = mix(color, vec3(0.76, 0.91, 0.96), textMask(p, vec2(panelCenter.x - panelHalf.x + 70.0, rowY), 0.88, journalRows[row]));
      }
      color = mix(color, vec3(0.65, 0.72, 0.80), textMask(p, vec2(panelCenter.x - 40.0, panelCenter.y + panelHalf.y - 34.0), 0.66, 53));
    } else if (uiMode == 8) {
      color = mix(color, vec3(0.88, 0.98, 1.0), textMask(p, vec2(panelCenter.x - 90.0, top + 124.0), 1.0, 54));
      color = mix(color, vec3(0.90, 0.72, 0.86), textMask(p, vec2(panelCenter.x - 92.0, top + 171.0), 0.88, 55));
      color = mix(color, vec3(0.66, 0.76, 0.84), textMask(p, vec2(panelCenter.x - 57.0, top + 224.0), 0.72, 66));
    } else if (uiMode == 10) {
      float progress = clamp(ui.gameplay.z, 0.0, 1.0);
      float pulse = 0.72 + 0.28 * sin(ui.gameplay.w * 3.0);
      color = mix(color, vec3(0.55, 0.92, 1.0),
        textMask(p, vec2(panelCenter.x - headerWidth * 0.35, top + 124.0), 0.70, headerLabel) * pulse);

      vec2 barCenter = vec2(panelCenter.x, top + 182.0);
      vec2 barHalf = vec2(panelHalf.x - 76.0, 9.0);
      float barOuter = roundedBox(p, barCenter, barHalf, 6.0);
      float barInner = roundedBox(p, barCenter, barHalf - vec2(2.0), 4.5);
      color = mix(color, vec3(0.020, 0.040, 0.060), barInner * 0.96);
      color = mix(color, vec3(0.25, 0.55, 0.68), saturate(barOuter - barInner) * 0.88);
      float fillWidth = max(0.0, (barHalf.x - 3.0) * 2.0 * progress);
      if (fillWidth > 0.5) {
        float fillHalf = fillWidth * 0.5;
        vec2 fillCenter = vec2(barCenter.x - barHalf.x + 3.0 + fillHalf, barCenter.y);
        float fill = roundedBox(p, fillCenter, vec2(fillHalf, 5.0), min(4.0, fillHalf));
        vec3 fillColor = mix(vec3(0.18, 0.64, 0.82), vec3(0.55, 0.95, 1.0), progress);
        color = mix(color, fillColor, fill * 0.96);
      }
    } else {
      float pulse = 0.65 + 0.35 * sin(ui.gameplay.w * 3.0);
      color = mix(color, uiMode == 11 ? vec3(1.0, 0.48, 0.42) : vec3(0.55, 0.92, 1.0),
        textMask(p, vec2(panelCenter.x - headerWidth * 0.35, top + 134.0), 0.70, headerLabel) * pulse);
    }
  }

  outColor = vec4(saturate(color), 1.0);
}
