#include "koa/render/atmosphere.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <limits>

namespace koa {
namespace {

constexpr double kClearMinimum=360.0;
constexpr double kClearMaximum=600.0;
constexpr double kCloudyMinimum=240.0;
constexpr double kCloudyMaximum=420.0;
constexpr double kRainMinimum=120.0;
constexpr double kRainMaximum=240.0;
constexpr double kClearingMinimum=180.0;
constexpr double kClearingMaximum=300.0;

std::uint64_t splitMix64(std::uint64_t value) noexcept {
  value+=0x9e3779b97f4a7c15ULL;
  value=(value^(value>>30U))*0xbf58476d1ce4e5b9ULL;
  value=(value^(value>>27U))*0x94d049bb133111ebULL;
  return value^(value>>31U);
}

double unitFromHash(std::uint64_t value) noexcept {
  constexpr double scale=1.0/static_cast<double>(std::uint64_t{1}<<53U);
  return static_cast<double>(value>>11U)*scale;
}

float saturate(float value) noexcept {
  return std::clamp(value,0.0f,1.0f);
}

float smooth01(float value) noexcept {
  const float t=saturate(value);
  return t*t*(3.0f-2.0f*t);
}

double finiteOr(double value,double fallback) noexcept {
  return std::isfinite(value)?value:fallback;
}

float finiteOr(float value,float fallback) noexcept {
  return std::isfinite(value)?value:fallback;
}

std::int64_t fastFloor(double value) noexcept {
  const auto truncated=static_cast<std::int64_t>(value);
  return value<static_cast<double>(truncated)?truncated-1:truncated;
}

float hashGrid(std::int64_t x,std::int64_t z,std::uint64_t seed) noexcept {
  const auto ux=static_cast<std::uint64_t>(x);
  const auto uz=static_cast<std::uint64_t>(z);
  return static_cast<float>(unitFromHash(splitMix64(
    seed^(ux*0x9e3779b185ebca87ULL)^(uz*0xc2b2ae3d27d4eb4fULL))));
}

float valueNoise(double x,double z,double frequency,std::uint64_t seed) noexcept {
  const double scaledX=x*frequency;
  const double scaledZ=z*frequency;
  const auto x0=fastFloor(scaledX);
  const auto z0=fastFloor(scaledZ);
  float fx=static_cast<float>(scaledX-static_cast<double>(x0));
  float fz=static_cast<float>(scaledZ-static_cast<double>(z0));
  fx=fx*fx*(3.0f-2.0f*fx);
  fz=fz*fz*(3.0f-2.0f*fz);
  const float a=hashGrid(x0,z0,seed);
  const float b=hashGrid(x0+1,z0,seed);
  const float c=hashGrid(x0,z0+1,seed);
  const float d=hashGrid(x0+1,z0+1,seed);
  return std::lerp(std::lerp(a,b,fx),std::lerp(c,d,fx),fz);
}

std::size_t flatIndex(int x,int y,int z,int sizeX,int sizeY) noexcept {
  return static_cast<std::size_t>((z*sizeY+y)*sizeX+x);
}

struct FaceDefinition {
  int dx{},dy{},dz{};
  float nx{},ny{},nz{};
  std::array<std::array<float,3>,4> corners{};
};

constexpr std::array<FaceDefinition,6> kFaces{{
  { 1, 0, 0, 1, 0, 0, {{{1,0,0},{1,1,0},{1,1,1},{1,0,1}}}},
  {-1, 0, 0,-1, 0, 0, {{{0,0,1},{0,1,1},{0,1,0},{0,0,0}}}},
  { 0, 1, 0, 0, 1, 0, {{{0,1,1},{1,1,1},{1,1,0},{0,1,0}}}},
  { 0,-1, 0, 0,-1, 0, {{{0,0,0},{1,0,0},{1,0,1},{0,0,1}}}},
  { 0, 0, 1, 0, 0, 1, {{{1,0,1},{1,1,1},{0,1,1},{0,0,1}}}},
  { 0, 0,-1, 0, 0,-1, {{{0,0,0},{0,1,0},{1,1,0},{1,0,0}}}}
}};

bool meshWithinBudget(const CloudMesh& mesh,const CloudMeshConfig& config) noexcept {
  return mesh.vertices.size()<=config.maxVertices&&mesh.byteSize()<=config.maxBytes;
}

} // namespace

WeatherController::WeatherController(std::uint64_t seed):seed_(seed) {
  state_.phase=WeatherPhase::Clear;
  state_.phaseDurationSeconds=durationFor(state_.phase,0);
}

WeatherController::WeatherController(
  std::uint64_t seed,
  const WeatherControllerState& restored):seed_(seed) {
  restore(restored);
}

double WeatherController::durationFor(WeatherPhase phase,std::uint64_t cycle) const noexcept {
  double minimum=kClearMinimum;
  double maximum=kClearMaximum;
  switch(phase){
    case WeatherPhase::Cloudy: minimum=kCloudyMinimum;maximum=kCloudyMaximum;break;
    case WeatherPhase::GentleRain: minimum=kRainMinimum;maximum=kRainMaximum;break;
    case WeatherPhase::Clearing: minimum=kClearingMinimum;maximum=kClearingMaximum;break;
    case WeatherPhase::Clear: default: break;
  }
  const auto phaseKey=static_cast<std::uint64_t>(phase)+1ULL;
  const double random=unitFromHash(splitMix64(seed_^cycle*0xd6e8feb86659fd93ULL^phaseKey*0xa0761d6478bd642fULL));
  return std::lerp(minimum,maximum,random);
}

bool WeatherController::rainbowFor(std::uint64_t cycle) const noexcept {
  const double chance=unitFromHash(splitMix64(seed_^cycle*0xe7037ed1a0b428dbULL^0x7261696e626f77ULL));
  return chance<0.18;
}

void WeatherController::advancePhase() noexcept {
  switch(state_.phase){
    case WeatherPhase::Clear:
      state_.phase=WeatherPhase::Cloudy;
      state_.rainbowEligible=false;
      break;
    case WeatherPhase::Cloudy:
      state_.phase=WeatherPhase::GentleRain;
      break;
    case WeatherPhase::GentleRain:
      state_.phase=WeatherPhase::Clearing;
      state_.rainbowEligible=rainbowFor(state_.cycle);
      break;
    case WeatherPhase::Clearing:
    default:
      state_.phase=WeatherPhase::Clear;
      state_.rainbowEligible=false;
      ++state_.cycle;
      break;
  }
  state_.phaseSeconds=0.0;
  state_.phaseDurationSeconds=durationFor(state_.phase,state_.cycle);
}

void WeatherController::update(double deltaSeconds,bool paused) {
  if(paused||!std::isfinite(deltaSeconds)||deltaSeconds<=0.0)return;
  // Prevent an accidental clock discontinuity from monopolising a frame. The
  // weather clock is persisted, not reconstructed from wall-clock time.
  double remaining=std::min(deltaSeconds,3600.0);
  while(remaining>0.0){
    const double phaseRemaining=std::max(0.0,state_.phaseDurationSeconds-state_.phaseSeconds);
    if(phaseRemaining<=1.0e-9){
      advancePhase();
      continue;
    }
    const double step=std::min(remaining,phaseRemaining);
    if(state_.phase==WeatherPhase::GentleRain){
      state_.wetness=saturate(state_.wetness+static_cast<float>(step/25.0));
    }else{
      state_.wetness=saturate(state_.wetness-static_cast<float>(step/150.0));
    }
    state_.phaseSeconds+=step;
    remaining-=step;
    if(state_.phaseSeconds+1.0e-9>=state_.phaseDurationSeconds)advancePhase();
  }
}

void WeatherController::restore(const WeatherControllerState& restored) {
  state_=restored;
  const auto phaseValue=static_cast<std::uint32_t>(state_.phase);
  if(phaseValue>static_cast<std::uint32_t>(WeatherPhase::Clearing))state_.phase=WeatherPhase::Clear;
  state_.wetness=saturate(finiteOr(state_.wetness,0.0f));
  state_.phaseDurationSeconds=finiteOr(state_.phaseDurationSeconds,0.0);
  const double expected=durationFor(state_.phase,state_.cycle);
  if(state_.phaseDurationSeconds<=0.0)state_.phaseDurationSeconds=expected;
  state_.phaseSeconds=std::clamp(finiteOr(state_.phaseSeconds,0.0),0.0,state_.phaseDurationSeconds);
  if(state_.phase!=WeatherPhase::Clearing)state_.rainbowEligible=false;
}

WeatherControllerState WeatherController::state() const noexcept {
  return state_;
}

WeatherSample WeatherController::sample() const noexcept {
  WeatherSample result{};
  result.phase=state_.phase;
  result.wetness=state_.wetness;
  const float elapsed=static_cast<float>(state_.phaseSeconds);
  const float duration=static_cast<float>(std::max(state_.phaseDurationSeconds,1.0));
  const float remaining=std::max(0.0f,duration-elapsed);
  switch(state_.phase){
    case WeatherPhase::Clear:
      result.cloudCoverage=0.18f;
      break;
    case WeatherPhase::Cloudy: {
      const float blend=smooth01(elapsed/45.0f);
      result.cloudCoverage=std::lerp(0.18f,0.72f,blend);
      break;
    }
    case WeatherPhase::GentleRain: {
      result.cloudCoverage=std::lerp(0.72f,0.92f,smooth01(elapsed/20.0f));
      const float fadeIn=smooth01(elapsed/12.0f);
      const float fadeOut=smooth01(remaining/20.0f);
      result.precipitation=fadeIn*fadeOut;
      break;
    }
    case WeatherPhase::Clearing:
    default: {
      result.cloudCoverage=std::lerp(0.72f,0.18f,smooth01(elapsed/45.0f));
      if(state_.rainbowEligible){
        const float appear=smooth01(elapsed/18.0f);
        const float disappear=smooth01(remaining/50.0f);
        result.rainbowStrength=appear*disappear*state_.wetness;
      }
      break;
    }
  }
  return result;
}

AtmosphereState atmosphereStateFor(
  const WeatherSample& weather,
  int atmosphereQuality,
  bool reduceGlare) noexcept {
  const int quality=std::clamp(atmosphereQuality,0,2);
  AtmosphereState state{};
  state.weather={
    saturate(weather.cloudCoverage),
    saturate(weather.precipitation),
    saturate(weather.wetness),
    saturate(weather.rainbowStrength)};
  state.cloud={state.weather[0],0.60f,quality==0?16.0f:8.0f,std::lerp(0.12f,0.28f,state.weather[0])};
  const float glareScale=reduceGlare?0.34f:1.0f;
  state.shafts={
    (quality==0?0.30f:(quality==1?0.62f:0.88f))*glareScale,
    quality==0?4.0f:(quality==1?8.0f:12.0f),
    reduceGlare?1.0f:0.0f,
    1.0f};
  const float rainQuality=quality==0?0.50f:(quality==1?1.0f:2.0f);
  state.rain={state.weather[1]*rainQuality,0.72f,state.weather[1]*0.65f,rainQuality};
  state.post={0.0f,reduceGlare?1.0f:0.0f,0.0f,0.0f};
  return state;
}

float CloudMeshGenerator::sampleDensity(
  double logicalWorldX,
  double logicalWorldZ,
  std::uint64_t seed) noexcept {
  if(!std::isfinite(logicalWorldX)||!std::isfinite(logicalWorldZ))return 0.0f;
  const float warpX=valueNoise(logicalWorldX,logicalWorldZ,0.0032,seed^0xa511e9b3ULL)-0.5f;
  const float warpZ=valueNoise(logicalWorldX+197.0,logicalWorldZ-313.0,0.0032,seed^0x63d83595ULL)-0.5f;
  const double x=logicalWorldX+static_cast<double>(warpX)*46.0;
  const double z=logicalWorldZ+static_cast<double>(warpZ)*46.0;
  const float broad=valueNoise(x,z,0.0060,seed^0x9e3779b9ULL);
  const float detail=valueNoise(x-71.0,z+43.0,0.0155,seed^0x85ebca6bULL);
  const float wisps=valueNoise(x+227.0,z-109.0,0.0310,seed^0xc2b2ae35ULL);
  return saturate(broad*0.66f+detail*0.27f+wisps*0.07f);
}

CloudMesh CloudMeshGenerator::generate(const CloudMeshConfig& requested) const {
  CloudMeshConfig config=requested;
  config.radiusMetres=std::clamp(finiteOr(config.radiusMetres,320.0f),32.0f,1024.0f);
  config.cellSize=std::clamp(finiteOr(config.cellSize,8.0f),4.0f,32.0f);
  config.minimumY=finiteOr(config.minimumY,194.0f);
  config.maximumY=finiteOr(config.maximumY,220.0f);
  if(config.maximumY<config.minimumY+config.cellSize)config.maximumY=config.minimumY+config.cellSize;
  config.coverage=std::clamp(finiteOr(config.coverage,0.52f),0.0f,1.0f);
  config.animationTimeSeconds=std::max(0.0,finiteOr(config.animationTimeSeconds,0.0));
  config.driftSpeed=std::clamp(finiteOr(config.driftSpeed,0.60f),0.0f,4.0f);
  config.maxVertices=std::max<std::size_t>(config.maxVertices,24);
  config.maxBytes=std::max<std::size_t>(config.maxBytes,1024);

  auto build=[&](float cellSize)->CloudMesh {
    CloudMesh mesh{};
    mesh.effectiveCellSize=cellSize;
    mesh.generationToken=config.generationToken;
    const double drift=std::floor(config.animationTimeSeconds*config.driftSpeed/static_cast<double>(cellSize))*static_cast<double>(cellSize);
    mesh.completedDriftMetres=drift;
    const int radiusCells=std::max(1,static_cast<int>(std::ceil(config.radiusMetres/cellSize)));
    const int centerLogicalX=static_cast<int>(std::floor((finiteOr(config.centerX,0.0)+drift)/cellSize));
    const int centerLogicalZ=static_cast<int>(std::floor(finiteOr(config.centerZ,0.0)/cellSize));
    const int sizeX=radiusCells*2+3;
    const int sizeZ=sizeX;
    const int sizeY=std::max(1,static_cast<int>(std::ceil((config.maximumY-config.minimumY)/cellSize)));
    const int logicalMinX=centerLogicalX-radiusCells-1;
    const int logicalMinZ=centerLogicalZ-radiusCells-1;
    std::vector<std::uint8_t> occupied(static_cast<std::size_t>(sizeX)*sizeY*sizeZ,0);
    const float threshold=std::lerp(0.78f,0.48f,config.coverage);
    const double radiusSquared=static_cast<double>(config.radiusMetres+cellSize)*static_cast<double>(config.radiusMetres+cellSize);

    for(int z=0;z<sizeZ;++z){
      for(int x=0;x<sizeX;++x){
        const int logicalX=logicalMinX+x;
        const int logicalZ=logicalMinZ+z;
        const double displayX=(static_cast<double>(logicalX)+0.5)*cellSize-drift;
        const double displayZ=(static_cast<double>(logicalZ)+0.5)*cellSize;
        const double dx=displayX-config.centerX;
        const double dz=displayZ-config.centerZ;
        if(dx*dx+dz*dz>radiusSquared)continue;
        const double logicalWorldX=(static_cast<double>(logicalX)+0.5)*cellSize;
        const double logicalWorldZ=(static_cast<double>(logicalZ)+0.5)*cellSize;
        const float density=sampleDensity(logicalWorldX,logicalWorldZ,config.seed);
        if(density<=threshold)continue;
        const float body=smooth01((density-threshold)/std::max(1.0f-threshold,0.001f));
        const float baseNoise=valueNoise(logicalWorldX,logicalWorldZ,0.0045,config.seed^0x27d4eb2fULL);
        const int baseLayer=(sizeY>2&&baseNoise>0.72f)?1:0;
        const int desiredLayers=1+static_cast<int>(std::floor(body*static_cast<float>(std::max(1,sizeY-1))));
        const int layers=std::clamp(desiredLayers,1,sizeY-baseLayer);
        for(int y=baseLayer;y<baseLayer+layers;++y)occupied[flatIndex(x,y,z,sizeX,sizeY)]=1;
      }
    }

    auto isOccupied=[&](int x,int y,int z){
      return x>=0&&x<sizeX&&y>=0&&y<sizeY&&z>=0&&z<sizeZ&&occupied[flatIndex(x,y,z,sizeX,sizeY)]!=0;
    };
    mesh.vertices.reserve(std::min<std::size_t>(config.maxVertices,static_cast<std::size_t>(sizeX)*sizeZ*8));
    mesh.indices.reserve(std::min<std::size_t>(config.maxBytes/sizeof(std::uint32_t),mesh.vertices.capacity()*3/2));
    for(int z=0;z<sizeZ;++z){
      for(int y=0;y<sizeY;++y){
        for(int x=0;x<sizeX;++x){
          if(!isOccupied(x,y,z))continue;
          const float x0=static_cast<float>(static_cast<double>(logicalMinX+x)*cellSize-drift);
          const float z0=static_cast<float>(static_cast<double>(logicalMinZ+z)*cellSize);
          const float y0=config.minimumY+static_cast<float>(y)*cellSize;
          const float ySize=std::min(cellSize,config.maximumY-y0);
          for(const auto& face:kFaces){
            if(isOccupied(x+face.dx,y+face.dy,z+face.dz))continue;
            const std::size_t prospectiveVertices=mesh.vertices.size()+4;
            const std::size_t prospectiveIndices=mesh.indices.size()+6;
            const std::size_t prospectiveBytes=prospectiveVertices*sizeof(CloudVertex)+prospectiveIndices*sizeof(std::uint32_t);
            if(prospectiveVertices>config.maxVertices||prospectiveBytes>config.maxBytes){
              mesh.vertices.clear();
              mesh.indices.clear();
              return mesh;
            }
            const auto base=static_cast<std::uint32_t>(mesh.vertices.size());
            for(std::size_t corner=0;corner<4;++corner){
              const auto& c=face.corners[corner];
              CloudVertex vertex{};
              vertex.x=x0+c[0]*cellSize;
              vertex.y=y0+c[1]*ySize;
              vertex.z=z0+c[2]*cellSize;
              vertex.nx=face.nx;vertex.ny=face.ny;vertex.nz=face.nz;
              vertex.u=(corner==1||corner==2)?1.0f:0.0f;
              vertex.v=(corner>=2)?1.0f:0.0f;
              vertex.material=65535u;
              mesh.vertices.push_back(vertex);
            }
            mesh.indices.insert(mesh.indices.end(),{base,base+1,base+2,base,base+2,base+3});
          }
        }
      }
    }
    return mesh;
  };

  CloudMesh mesh=build(config.cellSize);
  if(mesh.vertices.empty()&&config.coverage>0.0f&&config.cellSize<32.0f){
    mesh=build(std::min(32.0f,config.cellSize*2.0f));
    mesh.usedCoarseFallback=true;
  }
  if(!meshWithinBudget(mesh,config)){
    mesh.vertices.clear();
    mesh.indices.clear();
  }
  return mesh;
}

} // namespace koa
