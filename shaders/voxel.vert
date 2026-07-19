#version 460
layout(push_constant) uniform PushConstants { mat4 viewProjection; mat4 lightViewProjection; vec4 cameraAndLight; vec4 renderParams; vec4 sunDirection; vec4 sunPosition; vec4 cameraRight; vec4 cameraUp; vec4 cameraForward; } pc;
layout(std140,set=0,binding=5) uniform AtmosphereUniform {
  vec4 weather;
  vec4 cloud;
  vec4 shafts;
  vec4 rain;
  vec4 post;
} atmosphere;
layout(location=0) in vec3 inPosition;
layout(location=1) in vec3 inNormal;
layout(location=2) in vec2 inUv;
layout(location=3) in uint inMaterial;
layout(location=0) out vec3 worldPosition;
layout(location=1) out vec3 normal;
layout(location=2) out vec2 uv;
layout(location=3) flat out uint material;
layout(location=4) out vec4 lightClipPosition;
void main(){
  vec4 p=vec4(inPosition,1.0);
  if(inMaterial==65535u){
    float driftSpeed=max(atmosphere.cloud.y,0.0);
    // Cloud vertices already include the whole-cell drift completed when the
    // active asynchronous mesh was generated. Move that same mesh by only the
    // distance accumulated since then. This remains continuous even when a
    // replacement mesh arrives late and avoids a mod(cellSize) rollover snap.
    float totalDrift=max(pc.sunDirection.w,0.0)*driftSpeed;
    float uploadedDrift=max(atmosphere.post.w,0.0);
    p.x-=max(totalDrift-uploadedDrift,0.0);
  }
  gl_Position=pc.viewProjection*p;
  worldPosition=p.xyz;
  normal=inNormal;
  uv=inUv;
  material=inMaterial;
  lightClipPosition=pc.lightViewProjection*p;
}
