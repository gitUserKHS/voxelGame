#include "koa/world/greedy_mesher.hpp"
#include "koa/world/storage.hpp"
#include "koa/world/world.hpp"
#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <filesystem>
#include <iostream>
#include <limits>
#include <stdexcept>
#include <unordered_set>

#define CHECK(condition) do { if (!(condition)) { std::cerr<<"CHECK failed at line "<<__LINE__<<": " #condition "\n"; throw std::runtime_error("CHECK failed: " #condition); } } while (false)

namespace {
std::uint64_t hashSection(const koa::Section& s){std::uint64_t h=1469598103934665603ULL;for(auto b:s.blocks){h^=b;h*=1099511628211ULL;}return h;}
class FastTestGenerator final : public koa::IWorldGenerator {
public:
  explicit FastTestGenerator(std::uint64_t seed):seed_(seed){}
  std::shared_ptr<koa::Section> generate(koa::SectionCoord coord) const override {
    auto section=std::make_shared<koa::Section>();section->coord=coord;section->state=koa::SectionState::CpuReady;section->revision=1;return section;
  }
  std::uint64_t seed() const override {return seed_;}
private:
  std::uint64_t seed_{};
};
}

int main(){
  constexpr std::uint64_t seed=123456789;
  koa::TerrainGenerator a(seed),b(seed),different(seed+1);
  const auto p=a.generate({-3,1,7}),q=b.generate({-3,1,7});
  CHECK(hashSection(*p)==hashSection(*q));
  CHECK(hashSection(*p)!=hashSection(*different.generate({-3,1,7})));
  const std::array<koa::IVec3,8> terrainProbes{{
    {-4097,0,-2049},{-1024,0,31},{-1,0,-1},{0,0,0},
    {31,0,32},{1025,0,-3073},{4096,0,4096},{8191,0,-17}
  }};
  for(const auto& probe:terrainProbes){
    CHECK(a.surfaceHeight(probe.x,probe.z)==b.surfaceHeight(probe.x,probe.z));
    CHECK(a.biomeAt(probe.x,probe.z)==b.biomeAt(probe.x,probe.z));
  }

  int minimumHeight=std::numeric_limits<int>::max(),maximumHeight=std::numeric_limits<int>::min();
  int oceanColumns=0,beachColumns=0,nearSeaBeachColumns=0,landColumns=0;
  int lowlandColumns=0,hillColumns=0,mountainColumns=0;
  int surfaceProbeX=0,surfaceProbeZ=0;bool hasSurfaceProbe=false;
  for(int z=-4096;z<=4096;z+=64)for(int x=-4096;x<=4096;x+=64){
    const int height=a.surfaceHeight(x,z);const auto biome=a.biomeAt(x,z);
    minimumHeight=std::min(minimumHeight,height);maximumHeight=std::max(maximumHeight,height);
    if(biome==koa::Biome::Ocean){++oceanColumns;CHECK(height<koa::kSeaLevel);}
    else {++landColumns;if(height<=82)++lowlandColumns;else if(height<=125)++hillColumns;else ++mountainColumns;}
    if(biome==koa::Biome::Beach){++beachColumns;if(std::abs(height-koa::kSeaLevel)<=4)++nearSeaBeachColumns;}
    if(!hasSurfaceProbe&&(biome==koa::Biome::Plains||biome==koa::Biome::Forest||
       biome==koa::Biome::Desert||biome==koa::Biome::Swamp||biome==koa::Biome::SnowyPeaks)){
      surfaceProbeX=x;surfaceProbeZ=z;hasSurfaceProbe=true;
    }
  }
  CHECK(oceanColumns>0&&beachColumns>0&&landColumns>0);
  CHECK(lowlandColumns>0&&hillColumns>0&&mountainColumns>0);
  CHECK(nearSeaBeachColumns*5>=beachColumns*4);
  CHECK(minimumHeight<=koa::kSeaLevel-9);
  CHECK(maximumHeight>=koa::kSeaLevel+42);
  CHECK(maximumHeight-minimumHeight>=68);
  CHECK(hasSurfaceProbe);
  const int probedHeight=a.surfaceHeight(surfaceProbeX,surfaceProbeZ);
  const auto surfaceSection=a.generate({koa::floorDiv(surfaceProbeX,koa::kSectionSize),
    koa::floorDiv(probedHeight,koa::kSectionSize),koa::floorDiv(surfaceProbeZ,koa::kSectionSize)});
  const auto probedSurface=surfaceSection->get(koa::positiveMod(surfaceProbeX,koa::kSectionSize),
    koa::positiveMod(probedHeight,koa::kSectionSize),koa::positiveMod(surfaceProbeZ,koa::kSectionSize));
  CHECK(probedSurface==koa::Grass||probedSurface==koa::Snow||probedSurface==koa::Sand||probedSurface==koa::Mud);

  int maximumNeighborStep=0,maximumStepX=0,maximumStepZ=0,maximumNeighborX=0,maximumNeighborZ=0;
  for(int z=-768;z<=768;z+=12)for(int x=-768;x<=768;x+=12){
    const int center=a.surfaceHeight(x,z);
    const int stepX=std::abs(center-a.surfaceHeight(x+1,z));
    const int stepZ=std::abs(center-a.surfaceHeight(x,z+1));
    if(stepX>maximumNeighborStep){maximumNeighborStep=stepX;maximumStepX=x;maximumStepZ=z;maximumNeighborX=x+1;maximumNeighborZ=z;}
    if(stepZ>maximumNeighborStep){maximumNeighborStep=stepZ;maximumStepX=x;maximumStepZ=z;maximumNeighborX=x;maximumNeighborZ=z+1;}
  }
  std::cout<<"Terrain range "<<minimumHeight<<".."<<maximumHeight
    <<", max neighbor step "<<maximumNeighborStep<<" from "<<maximumStepX<<","<<maximumStepZ
    <<" ("<<a.surfaceHeight(maximumStepX,maximumStepZ)<<") to "<<maximumNeighborX<<","<<maximumNeighborZ
    <<" ("<<a.surfaceHeight(maximumNeighborX,maximumNeighborZ)<<"), coast samples "
    <<nearSeaBeachColumns<<"/"<<beachColumns<<"\n";
  CHECK(maximumNeighborStep<=8);
  for(int seam=-5;seam<=5;++seam)for(int along=-96;along<=96;along+=7){
    const int edge=seam*koa::kSectionSize;
    CHECK(std::abs(a.surfaceHeight(edge-1,along)-a.surfaceHeight(edge,along))<=8);
    CHECK(std::abs(a.surfaceHeight(along,edge-1)-a.surfaceHeight(along,edge))<=8);
  }
  std::array<int,koa::BlockCount> generatedCounts{};
  bool undergroundAir=false;double sectionGenerationMs=0.0;int generatedSections=0;
  for(int sz=-2;sz<=2;++sz)for(int sx=-2;sx<=2;++sx)for(int sy=-2;sy<=4;++sy){
    const auto generationStart=std::chrono::steady_clock::now();
    const auto section=a.generate({sx,sy,sz});
    sectionGenerationMs+=std::chrono::duration<double,std::milli>(std::chrono::steady_clock::now()-generationStart).count();
    ++generatedSections;
    for(int y=0;y<koa::kSectionSize;++y)for(int z=0;z<koa::kSectionSize;++z)for(int x=0;x<koa::kSectionSize;++x){
      const koa::BlockId id=section->get(x,y,z);
      if(id<koa::BlockCount)++generatedCounts[id];
      const int wx=sx*koa::kSectionSize+x,wy=sy*koa::kSectionSize+y,wz=sz*koa::kSectionSize+z;
      if(id==koa::Air&&wy<a.surfaceHeight(wx,wz)-8&&wy<150)undergroundAir=true;
    }
  }
  CHECK(generatedCounts[koa::Water]>0);
  CHECK(generatedCounts[koa::Deepslate]>0);
  CHECK(generatedCounts[koa::CoalOre]+generatedCounts[koa::IronOre]+generatedCounts[koa::CopperOre]+generatedCounts[koa::GoldOre]+generatedCounts[koa::DiamondOre]>0);
  CHECK(undergroundAir);
  std::cout<<"Generated "<<generatedSections<<" terrain sections in "<<sectionGenerationMs
    <<" ms ("<<(sectionGenerationMs/generatedSections)<<" ms/section)\n";
  CHECK(koa::floorDiv(-1,32)==-1&&koa::positiveMod(-1,32)==31);
  koa::World world(std::make_unique<koa::TerrainGenerator>(seed));
  world.setBlock(-2,100,-1,koa::Air);
  CHECK(world.setBlock(-1,100,-1,koa::GlowCrystal));
  CHECK(world.getBlock(-1,100,-1)==koa::GlowCrystal);
  const auto revisionBeforeNoOp=world.revisionOf({-1,3,-1});CHECK(revisionBeforeNoOp);CHECK(!world.setBlock(-1,100,-1,koa::GlowCrystal));CHECK(world.revisionOf({-1,3,-1})==revisionBeforeNoOp);
  auto hit=world.raycast({-1.5,100.5,-0.5},{1,0,0},4);CHECK(hit&&hit->id==koa::GlowCrystal);
  koa::World unloading(std::make_unique<FastTestGenerator>(seed));
  const koa::SectionCoord retainedCoord{0,3,0},evictableCoord{10,3,0},referencedCoord{20,3,0},dirtyCoord{30,3,0},saveProtectedCoord{40,3,0};
  unloading.ensureSection(retainedCoord);
  const auto evictableSnapshot=unloading.snapshotSection(evictableCoord);CHECK(evictableSnapshot);
  auto referenced=unloading.ensureSection(referencedCoord);
  unloading.ensureSection(saveProtectedCoord);
  const int dirtyX=dirtyCoord.x*koa::kSectionSize,dirtyY=dirtyCoord.y*koa::kSectionSize,dirtyZ=dirtyCoord.z*koa::kSectionSize;
  const auto dirtyBefore=unloading.getBlock(dirtyX,dirtyY,dirtyZ);
  const auto dirtyAfter=dirtyBefore==koa::GlowCrystal?koa::Stone:koa::GlowCrystal;
  CHECK(unloading.setBlock(dirtyX,dirtyY,dirtyZ,dirtyAfter));
  std::unordered_set<koa::SectionCoord,koa::SectionCoordHash> protectedSections{retainedCoord,saveProtectedCoord};
  CHECK(unloading.loadedSectionCount()==5);
  CHECK(unloading.unloadCleanSectionsExcept(protectedSections,1)==1);
  CHECK(!unloading.revisionOf(evictableCoord));
  CHECK(unloading.revisionOf(retainedCoord)&&unloading.revisionOf(referencedCoord)&&unloading.revisionOf(dirtyCoord)&&unloading.revisionOf(saveProtectedCoord));
  CHECK(unloading.getBlock(dirtyX,dirtyY,dirtyZ)==dirtyAfter);
  referenced.reset();
  protectedSections.erase(saveProtectedCoord);
  CHECK(unloading.unloadCleanSectionsExcept(protectedSections,8)==2);
  CHECK(unloading.loadedSectionCount()==2);
  CHECK(!unloading.revisionOf(referencedCoord)&&!unloading.revisionOf(saveProtectedCoord));
  const auto regenerated=unloading.snapshotSection(evictableCoord);CHECK(regenerated&&hashSection(*regenerated)==hashSection(*evictableSnapshot));
  koa::World flying(std::make_unique<FastTestGenerator>(seed));
  for(int center=0;center<512;++center){
    const koa::SectionCoord current{center,0,0};flying.ensureSection(current);
    std::unordered_set<koa::SectionCoord,koa::SectionCoordHash> flightWindow{current};
    flying.unloadCleanSectionsExcept(flightWindow,8);
    CHECK(flying.loadedSectionCount()==1);
  }
  koa::BlockRegistry blocks;CHECK(blocks.size()==koa::BlockCount);koa::GreedyMesher mesher(blocks);koa::Section one;one.set(1,1,1,koa::Stone);one.revision=4;const auto mesh=mesher.build(one);CHECK(mesh.vertices.size()==24&&mesh.indices.size()==36&&mesh.sourceRevision==4);
  const auto dir=std::filesystem::temp_directory_path()/"koa_voxel_test";std::filesystem::remove_all(dir);
  auto storage=std::make_shared<koa::RegionStorage>(dir,seed);auto section=std::make_shared<koa::Section>();section->coord={-1,3,-1};section->blocks.fill(koa::Stone);section->set(31,4,31,koa::GlowCrystal);section->state=koa::SectionState::Dirty;
  CHECK(storage->save(section).get());auto loaded=storage->load(section->coord).get();CHECK(loaded&&hashSection(**loaded)==hashSection(*section));
  section->set(31,4,31,koa::DiamondOre);++section->revision;
  CHECK(storage->save(section).get());auto replaced=storage->load(section->coord).get();CHECK(replaced&&hashSection(**replaced)==hashSection(*section)&&(**replaced).get(31,4,31)==koa::DiamondOre);
  koa::World persisted(std::make_unique<koa::TerrainGenerator>(seed),storage);CHECK(persisted.getBlock(-1,100,-1)==koa::DiamondOre);std::filesystem::remove_all(dir);
  std::cout<<"All KoaVoxel world tests passed\n";return 0;
}
