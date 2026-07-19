#include "koa/render/atmosphere.hpp"

#include <algorithm>
#include <cassert>
#include <cmath>
#include <cstdint>
#include <iostream>

namespace {

bool nearlyEqual(float a,float b,float epsilon=1.0e-5f){
  return std::abs(a-b)<=epsilon;
}

void weatherIsDeterministicAndPauseSafe(){
  koa::WeatherController first(0x12345678ULL);
  koa::WeatherController second(0x12345678ULL);
  for(int i=0;i<10000;++i){
    first.update(0.1);
    second.update(0.1);
  }
  const auto a=first.state();
  const auto b=second.state();
  assert(a.phase==b.phase);
  assert(std::abs(a.phaseSeconds-b.phaseSeconds)<1.0e-9);
  assert(std::abs(a.phaseDurationSeconds-b.phaseDurationSeconds)<1.0e-9);
  assert(nearlyEqual(a.wetness,b.wetness));

  const auto paused=first.state();
  first.update(30.0,true);
  const auto stillPaused=first.state();
  assert(paused.phase==stillPaused.phase);
  assert(paused.phaseSeconds==stillPaused.phaseSeconds);
  assert(paused.wetness==stillPaused.wetness);
}

void weatherTransitionsAndRestores(){
  koa::WeatherController controller(77);
  bool sawCloudy=false;
  bool sawRain=false;
  bool sawClearing=false;
  float maximumWetness=0.0f;
  for(int second=0;second<1800;++second){
    controller.update(1.0);
    const auto weather=controller.sample();
    sawCloudy|=weather.phase==koa::WeatherPhase::Cloudy;
    sawRain|=weather.phase==koa::WeatherPhase::GentleRain;
    sawClearing|=weather.phase==koa::WeatherPhase::Clearing;
    maximumWetness=std::max(maximumWetness,weather.wetness);
    assert(weather.cloudCoverage>=0.0f&&weather.cloudCoverage<=1.0f);
    assert(weather.precipitation>=0.0f&&weather.precipitation<=1.0f);
  }
  assert(sawCloudy&&sawRain&&sawClearing);
  assert(maximumWetness>0.95f);

  const auto saved=controller.state();
  koa::WeatherController restored(77,saved);
  controller.update(83.25);
  restored.update(83.25);
  const auto expected=controller.state();
  const auto actual=restored.state();
  assert(expected.phase==actual.phase);
  assert(std::abs(expected.phaseSeconds-actual.phaseSeconds)<1.0e-9);
  assert(nearlyEqual(expected.wetness,actual.wetness));
}

void atmosphereBlockMatchesStd140Contract(){
  koa::WeatherSample weather{};
  weather.cloudCoverage=0.8f;
  weather.precipitation=0.7f;
  weather.wetness=0.6f;
  weather.rainbowStrength=0.4f;
  const auto state=koa::atmosphereStateFor(weather,2,true);
  static_assert(sizeof(state)==80);
  assert(nearlyEqual(state.weather[0],0.8f));
  assert(nearlyEqual(state.weather[1],0.7f));
  assert(state.shafts[1]==12.0f);
  assert(state.shafts[2]==1.0f);
  assert(state.shafts[0]<0.4f);
  assert(state.rain[0]>1.0f);
}

void cloudFieldIsWorldAnchoredAndDeterministic(){
  constexpr std::uint64_t seed=0xfeedfaceULL;
  const float a=koa::CloudMeshGenerator::sampleDensity(144.0,-72.0,seed);
  const float b=koa::CloudMeshGenerator::sampleDensity(144.0,-72.0,seed);
  const float c=koa::CloudMeshGenerator::sampleDensity(144.0,-72.0,seed+1);
  assert(a==b);
  assert(a>=0.0f&&a<=1.0f);
  assert(c>=0.0f&&c<=1.0f);
  assert(a!=c);

  koa::CloudMeshConfig config{};
  config.seed=seed;
  config.centerX=0.0;
  config.centerZ=0.0;
  config.radiusMetres=128.0f;
  config.coverage=0.75f;
  config.animationTimeSeconds=12.0;
  config.generationToken=9;
  koa::CloudMeshGenerator generator;
  const auto first=generator.generate(config);
  const auto second=generator.generate(config);
  assert(!first.vertices.empty());
  assert(first.vertices.size()==second.vertices.size());
  assert(first.indices==second.indices);
  assert(first.generationToken==9);
  assert(first.byteSize()<=config.maxBytes);
  assert(first.vertices.size()<=config.maxVertices);
  for(const auto index:first.indices)assert(index<first.vertices.size());
  for(std::size_t i=0;i<first.vertices.size();++i){
    assert(first.vertices[i].x==second.vertices[i].x);
    assert(first.vertices[i].y==second.vertices[i].y);
    assert(first.vertices[i].z==second.vertices[i].z);
    assert(first.vertices[i].material==65535u);
  }
}

void cloudBudgetFallsBackWithoutPartialGeometry(){
  koa::CloudMeshConfig config{};
  config.radiusMetres=256.0f;
  config.coverage=1.0f;
  config.maxVertices=2000;
  config.maxBytes=100000;
  koa::CloudMeshGenerator generator;
  const auto mesh=generator.generate(config);
  assert(mesh.vertices.size()<=config.maxVertices);
  assert(mesh.byteSize()<=config.maxBytes);
  assert(mesh.vertices.empty()==mesh.indices.empty());
  assert(mesh.usedCoarseFallback||!mesh.vertices.empty());
}

} // namespace

int main(){
  weatherIsDeterministicAndPauseSafe();
  weatherTransitionsAndRestores();
  atmosphereBlockMatchesStd140Contract();
  cloudFieldIsWorldAnchoredAndDeterministic();
  cloudBudgetFallsBackWithoutPartialGeometry();
  std::cout<<"atmosphere tests passed\n";
  return 0;
}
