#include "koa/render/vulkan_renderer.hpp"
#include "koa/render/atmosphere.hpp"
#include "koa/app/game_app.hpp"
#include "koa/app/input_router.hpp"
#include "koa/app/settings.hpp"
#include "koa/app/world_catalog.hpp"
#include "koa/audio/audio_engine.hpp"
#include "koa/game/adventure.hpp"
#include "koa/game/creative_inventory.hpp"
#include "koa/game/creative_mode.hpp"
#include "koa/game/photo_mode.hpp"
#include "koa/game/player_collision.hpp"
#include "koa/world/storage.hpp"
#include "koa/world/adventure_world_generator.hpp"
#include "koa/world/world.hpp"
#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#endif
#include <GLFW/glfw3.h>
#include <chrono>
#include <cmath>
#include <iostream>
#include <memory>
#include <string>
#include <array>
#include <vector>
#include <algorithm>
#include <filesystem>
#include <cstdlib>
#include <deque>
#include <fstream>
#include <future>
#include <limits>
#include <optional>
#include <span>
#include <thread>
#include <unordered_map>
#include <unordered_set>
#include "koa/world/greedy_mesher.hpp"

namespace {
struct Player { koa::DVec3 position{0.0,110.0,0.0}; double yaw{-1.5708}; double pitch{-0.25}; };
struct MouseInput {
  double lastX{},lastY{},deltaX{},deltaY{},scrollY{};
  bool initialized{},captured{true};
  std::string typedAscii;
};
struct WindowPlacement { int x{100},y{100},width{1280},height{720}; bool valid{}; };
struct ScenicSpawn { koa::DVec3 position{0.0,110.0,0.0}; double yaw{-1.5708}; double pitch{-0.25}; };
struct CachedSectionMesh { koa::SectionMesh mesh; bool built{}; bool dirty{}; };
struct MeshJobResult { koa::SectionCoord coord{}; koa::SectionMesh mesh; std::uint64_t revision{}; bool valid{}; };
struct PendingMeshJob { koa::SectionCoord coord{}; std::future<MeshJobResult> future; };
struct PendingSave { koa::SectionCoord coord{}; std::uint64_t revision{}; std::future<bool> future; };
struct SaveBatchResult {
  std::vector<koa::SectionCoord> succeeded;
  std::vector<koa::SectionCoord> failed;

  void append(SaveBatchResult&& other){
    succeeded.insert(succeeded.end(),other.succeeded.begin(),other.succeeded.end());
    failed.insert(failed.end(),other.failed.begin(),other.failed.end());
  }
};
struct ExplicitSaveFlow {
  bool active{};
  std::size_t initialDirtySections{};
  std::unordered_map<koa::SectionCoord,unsigned,koa::SectionCoordHash> regionFailures;
  unsigned lightweightFailures{};
  std::chrono::steady_clock::time_point retryAfter{};
  float progress{};

  void reset(){
    active=false;
    initialDirtySections=0;
    regionFailures.clear();
    lightweightFailures=0;
    retryAfter={};
    progress=0.0f;
  }
};
struct PendingCloudMesh { std::uint64_t token{}; std::future<koa::CloudMesh> future; };
struct UploadedMeshRange {
  std::size_t vertexOffset{},vertexCapacity{};
  std::size_t indexOffset{},indexCapacity{};
  std::size_t shadowIndexOffset{},shadowIndexCapacity{};
};
struct CameraBasis { koa::DVec3 forward{}, right{}, up{}; };
void cursorPositionCallback(GLFWwindow* window,double x,double y){auto* mouse=static_cast<MouseInput*>(glfwGetWindowUserPointer(window));if(!mouse)return;if(!mouse->initialized){mouse->lastX=x;mouse->lastY=y;mouse->initialized=true;return;}if(mouse->captured){mouse->deltaX+=x-mouse->lastX;mouse->deltaY+=y-mouse->lastY;}mouse->lastX=x;mouse->lastY=y;}
void scrollCallback(GLFWwindow* window,double,double y){auto* mouse=static_cast<MouseInput*>(glfwGetWindowUserPointer(window));if(mouse)mouse->scrollY+=y;}
void characterCallback(GLFWwindow* window,unsigned int codepoint){
  auto* mouse=static_cast<MouseInput*>(glfwGetWindowUserPointer(window));
  if(!mouse||mouse->captured||codepoint<32u||codepoint>126u||mouse->typedAscii.size()>=32u)return;
  mouse->typedAscii.push_back(static_cast<char>(codepoint));
}
koa::DVec3 forward(const Player& p){const double cp=std::cos(p.pitch);return {std::cos(p.yaw)*cp,std::sin(p.pitch),std::sin(p.yaw)*cp};}
std::array<float,16> multiply(const std::array<float,16>& a,const std::array<float,16>& b){std::array<float,16> o{};for(int r=0;r<4;++r)for(int c=0;c<4;++c)for(int k=0;k<4;++k)o[r*4+c]+=a[r*4+k]*b[k*4+c];return o;}
CameraBasis cameraBasis(const Player& p){
  const auto f=forward(p);
  koa::DVec3 right{-f.z,0,f.x};
  const double rl=std::max(1.0e-9,std::sqrt(right.x*right.x+right.z*right.z));
  right.x/=rl;right.z/=rl;
  koa::DVec3 up{-right.z*f.y,right.z*f.x-right.x*f.z,right.x*f.y};
  return {f,right,up};
}
std::array<float,16> cameraMatrix(const Player& p,float aspect,float fovDegrees){
  const auto basis=cameraBasis(p);const auto f=basis.forward;const auto right=basis.right;const auto up=basis.up;
  std::array<float,16> view{static_cast<float>(right.x),static_cast<float>(up.x),static_cast<float>(-f.x),0,static_cast<float>(right.y),static_cast<float>(up.y),static_cast<float>(-f.y),0,static_cast<float>(right.z),static_cast<float>(up.z),static_cast<float>(-f.z),0,static_cast<float>(-(right.x*p.position.x+right.y*p.position.y+right.z*p.position.z)),static_cast<float>(-(up.x*p.position.x+up.y*p.position.y+up.z*p.position.z)),static_cast<float>(f.x*p.position.x+f.y*p.position.y+f.z*p.position.z),1};
  const float q=1.0f/std::tan(fovDegrees*3.14159265f/360.0f);std::array<float,16> projection{};projection[0]=q/aspect;projection[5]=-q;projection[11]=-1.0f;projection[14]=0.08f;return multiply(view,projection);
}
koa::DVec3 normalized(koa::DVec3 v){const double l=std::max(1e-9,std::sqrt(v.x*v.x+v.y*v.y+v.z*v.z));return {v.x/l,v.y/l,v.z/l};}
koa::DVec3 cross(koa::DVec3 a,koa::DVec3 b){return {a.y*b.z-a.z*b.y,a.z*b.x-a.x*b.z,a.x*b.y-a.y*b.x};}
double dot(koa::DVec3 a,koa::DVec3 b){return a.x*b.x+a.y*b.y+a.z*b.z;}
double smooth01(double edge0,double edge1,double x){const double t=std::clamp((x-edge0)/std::max(1.0e-9,edge1-edge0),0.0,1.0);return t*t*(3.0-2.0*t);}
koa::DVec3 worldSunDirectionFromTicks(double ticks){
  constexpr double tau=6.28318530718;
  ticks=std::fmod(ticks,24000.0);
  if(ticks<0.0)ticks+=24000.0;
  // KoaVoxel's fixed world-space sun path:
  //   0 ticks     : sunrise on the world east horizon  (+X)
  //   6000 ticks  : noon, high overhead                (+Y)
  //   12000 ticks : sunset on the world west horizon   (-X)
  //   18000 ticks : midnight below the world           (-Y)
  const double solar=(ticks/24000.0)*tau;
  return normalized({std::cos(solar),std::sin(solar),0.0});
}
float worldDaylightFromTicks(double ticks){
  ticks=std::fmod(ticks,24000.0);
  if(ticks<0.0)ticks+=24000.0;
  if(ticks<900.0)return static_cast<float>(0.20+0.80*smooth01(0.0,900.0,ticks));
  if(ticks<11000.0)return 1.0f;
  if(ticks<13000.0)return static_cast<float>(1.0-0.98*smooth01(11000.0,13000.0,ticks));
  if(ticks<23000.0)return 0.02f;
  return static_cast<float>(0.02+0.18*smooth01(23000.0,24000.0,ticks));
}

std::filesystem::path applicationDataRoot(){
  const char* localAppData=std::getenv("LOCALAPPDATA");
  return (localAppData?std::filesystem::path(localAppData):std::filesystem::temp_directory_path())/"KoaVoxel";
}

koa::TerrainPreset terrainPresetFor(const koa::app::WorldMetadata& world){
  if(world.presetId=="highlands")return koa::TerrainPreset::Highlands;
  if(world.presetId=="archipelago")return koa::TerrainPreset::Archipelago;
  return koa::TerrainPreset::Balanced;
}

koa::CreativeInventoryUnlockState creativeInventoryUnlocks(const koa::JournalState& journal){
  koa::CreativeInventoryUnlockState unlocks;
  unlocks.defaultLockReason="Complete the related journal challenge";
  for(const auto& definition:koa::ChallengeEngine::definitions()){
    if(koa::ChallengeEngine::isBlockUnlocked(journal,definition.rewardBlock)){
      unlocks.unlockedDecorations.insert(definition.rewardBlock);
    }else{
      unlocks.lockReasons.emplace(definition.rewardBlock,
        std::string("Journal reward: ")+std::string(definition.id));
    }
  }
  return unlocks;
}

void packInventoryText(std::string_view text,std::array<std::array<float,4>,4>& target,bool displayName=false){
  for(auto& group:target)group.fill(0.0f);
  const std::size_t count=std::min<std::size_t>(16,text.size());
  for(std::size_t i=0;i<count;++i){
    char value=text[i];
    if(displayName&&value=='_')value=' ';
    else if(value>='a'&&value<='z')value=static_cast<char>(value-('a'-'A'));
    target[i/4][i%4]=static_cast<float>(static_cast<unsigned char>(value));
  }
}

struct ControlMenuEntry {
  koa::app::Action action{};
  std::string_view name;
};

constexpr std::array kControlMenuEntries{
  ControlMenuEntry{koa::app::Action::MoveForward,"MOVE FORWARD"},
  ControlMenuEntry{koa::app::Action::MoveBackward,"MOVE BACK"},
  ControlMenuEntry{koa::app::Action::MoveLeft,"MOVE LEFT"},
  ControlMenuEntry{koa::app::Action::MoveRight,"MOVE RIGHT"},
  ControlMenuEntry{koa::app::Action::FlyUp,"JUMP FLY UP"},
  ControlMenuEntry{koa::app::Action::FlyDown,"FLY DOWN"},
  ControlMenuEntry{koa::app::Action::Boost,"FAST MOVE"},
  ControlMenuEntry{koa::app::Action::ToggleFlight,"TOGGLE FLIGHT"},
  ControlMenuEntry{koa::app::Action::RemoveBlock,"REMOVE BLOCK"},
  ControlMenuEntry{koa::app::Action::PlaceBlock,"PLACE BLOCK"},
  ControlMenuEntry{koa::app::Action::PickBlock,"PICK BLOCK"},
  ControlMenuEntry{koa::app::Action::Hotbar1,"HOTBAR 1"},
  ControlMenuEntry{koa::app::Action::Hotbar2,"HOTBAR 2"},
  ControlMenuEntry{koa::app::Action::Hotbar3,"HOTBAR 3"},
  ControlMenuEntry{koa::app::Action::Hotbar4,"HOTBAR 4"},
  ControlMenuEntry{koa::app::Action::Hotbar5,"HOTBAR 5"},
  ControlMenuEntry{koa::app::Action::Hotbar6,"HOTBAR 6"},
  ControlMenuEntry{koa::app::Action::Hotbar7,"HOTBAR 7"},
  ControlMenuEntry{koa::app::Action::Hotbar8,"HOTBAR 8"},
  ControlMenuEntry{koa::app::Action::Hotbar9,"HOTBAR 9"},
  ControlMenuEntry{koa::app::Action::OpenPalette,"OPEN INVENTORY"},
  ControlMenuEntry{koa::app::Action::OpenJournal,"OPEN JOURNAL"},
  ControlMenuEntry{koa::app::Action::EnterPhotoMode,"PHOTO MODE"},
  ControlMenuEntry{koa::app::Action::CapturePhoto,"CAPTURE PHOTO"},
  ControlMenuEntry{koa::app::Action::ToggleSettings,"OPEN SETTINGS"},
  ControlMenuEntry{koa::app::Action::PauseTime,"PAUSE TIME"},
  ControlMenuEntry{koa::app::Action::StepTimeBackward,"TIME BACK"},
  ControlMenuEntry{koa::app::Action::StepTimeForward,"TIME FORWARD"},
  ControlMenuEntry{koa::app::Action::CycleTime,"CYCLE TIME"},
};

std::string controlBindingDisplay(std::optional<koa::app::InputBinding> binding){
  if(!binding)return "UNBOUND";
  std::string text=koa::app::InputRouter::bindingText(*binding);
  if(text.starts_with("key:"))text.erase(0,4);
  else if(text.starts_with("mouse:")){text.replace(0,6,"MOUSE ");}
  else if(text.starts_with("wheel:")){text.replace(0,6,"WHEEL ");}
  for(char& value:text){
    if(value>='a'&&value<='z')value=static_cast<char>(value-('a'-'A'));
  }
  return text;
}

std::int64_t unixSecondsNow(){
  return std::chrono::duration_cast<std::chrono::seconds>(
    std::chrono::system_clock::now().time_since_epoch()).count();
}

std::optional<std::vector<std::byte>> readStateBytes(const std::filesystem::path& path){
  std::error_code error;
  const auto size=std::filesystem::file_size(path,error);
  if(error||size>16u*1024u*1024u)return std::nullopt;
  std::ifstream input(path,std::ios::binary);
  if(!input)return std::nullopt;
  std::vector<std::byte> bytes(static_cast<std::size_t>(size));
  if(!bytes.empty())input.read(reinterpret_cast<char*>(bytes.data()),static_cast<std::streamsize>(bytes.size()));
  if(!input&&!bytes.empty())return std::nullopt;
  return bytes;
}

bool replaceStateFile(const std::filesystem::path& path,std::span<const std::byte> bytes){
  std::error_code error;
  std::filesystem::create_directories(path.parent_path(),error);
  if(error)return false;
  auto temporary=path;temporary+=".tmp";
  auto backup=path;backup+=".bak";
  std::filesystem::remove(temporary,error);error.clear();
  {
    std::ofstream output(temporary,std::ios::binary|std::ios::trunc);
    if(!output)return false;
    if(!bytes.empty())output.write(reinterpret_cast<const char*>(bytes.data()),static_cast<std::streamsize>(bytes.size()));
    output.flush();
    if(!output)return false;
  }
  if(std::filesystem::exists(path,error)){
    error.clear();
    std::filesystem::copy_file(path,backup,std::filesystem::copy_options::overwrite_existing,error);
    if(error){std::filesystem::remove(temporary,error);return false;}
  }
#ifdef _WIN32
  if(!MoveFileExW(temporary.c_str(),path.c_str(),MOVEFILE_REPLACE_EXISTING|MOVEFILE_WRITE_THROUGH)){
    std::filesystem::remove(temporary,error);return false;
  }
#else
  std::filesystem::rename(temporary,path,error);
  if(error){std::filesystem::remove(temporary,error);return false;}
#endif
  return true;
}

template<class Value,class Parse>
std::optional<Value> loadStateWithBackup(const std::filesystem::path& path,Parse&& parse){
  if(const auto bytes=readStateBytes(path))if(auto value=parse(*bytes))return value;
  auto backup=path;backup+=".bak";
  if(const auto bytes=readStateBytes(backup))return parse(*bytes);
  return std::nullopt;
}

int viewRadiusIndex(int radius){return radius<=4?0:(radius<=6?1:2);}
int fovIndex(float fov){return fov<65.0f?0:(fov<75.0f?1:(fov<85.0f?2:3));}
int sensitivityIndex(float value){return value<0.0010f?0:(value<0.00165f?1:2);}
float sensitivityFromIndex(int index){constexpr std::array<float,3> values{0.00075f,0.00125f,0.0020f};return values[std::clamp(index,0,2)];}
float effectQuality(int quality,float low,float medium,float high){return quality<=0?low:(quality==1?medium:high);}
float shadowStrengthFor(int quality){return effectQuality(quality,0.0f,0.62f,1.0f);}
float atmosphereStrengthFor(int quality){return effectQuality(quality,0.68f,1.0f,1.28f);}
float waterStrengthFor(int quality){return effectQuality(quality,0.55f,1.0f,1.25f);}

koa::audio::BlockSound blockSoundFor(koa::BlockId id){
  using koa::audio::BlockSound;
  if(id==koa::Dirt||id==koa::Grass||id==koa::Clay||id==koa::Mud)return BlockSound::Soil;
  if(id==koa::Sand||id==koa::Gravel||id==koa::DreamSand)return BlockSound::Sand;
  if(id==koa::Log||id==koa::PineLog||id==koa::RuneWood)return BlockSound::Wood;
  if(id==koa::Leaves||id==koa::PineLeaves||id==koa::BloomingVine||id==koa::Silverleaf)return BlockSound::Leaves;
  if(id==koa::Water||id==koa::Ice)return BlockSound::Water;
  if(id==koa::StarGlass||id==koa::Tideglass)return BlockSound::Glass;
  if(id==koa::GlowCrystal||id==koa::Moonstone||id==koa::SunTile||id==koa::PrismTile||id==koa::AmberLantern)return BlockSound::Crystal;
  return BlockSound::Stone;
}

void applyQualityPreset(koa::app::Settings& settings,int preset){
  settings.qualityPreset=std::clamp(preset,0,2);
  if(settings.qualityPreset==0){settings.viewRadius=4;settings.shadowQuality=1;settings.atmosphereQuality=0;settings.waterQuality=0;}
  else if(settings.qualityPreset==1){settings.viewRadius=6;settings.shadowQuality=2;settings.atmosphereQuality=1;settings.waterQuality=1;}
  else{settings.viewRadius=8;settings.shadowQuality=2;settings.atmosphereQuality=2;settings.waterQuality=2;}
  settings.proceduralPbr=true;
}

koa::RenderSettings makeRenderSettings(const koa::app::Settings& app){
  koa::RenderSettings render;
  render.preset=app.qualityPreset<=0?koa::GraphicsPreset::Performance75:(app.qualityPreset==1?koa::GraphicsPreset::Balanced60:koa::GraphicsPreset::Cinematic45);
  render.viewDistance=app.viewRadius;
  render.shadowQuality=std::max(1,app.shadowQuality);
  render.proceduralPbr=app.proceduralPbr;
  render.realtimeShadows=true;
  render.atmosphereStrength=atmosphereStrengthFor(app.atmosphereQuality);
  render.waterQuality=waterStrengthFor(app.waterQuality);
  render.targetFrameMs=app.qualityPreset<=0?13.3f:(app.qualityPreset==1?16.7f:22.2f);
  return render;
}

void setFullscreenWindow(GLFWwindow* window,bool fullscreen,WindowPlacement& placement){
  if(fullscreen){
    if(glfwGetWindowMonitor(window)==nullptr){
      glfwGetWindowPos(window,&placement.x,&placement.y);
      glfwGetWindowSize(window,&placement.width,&placement.height);
      placement.width=std::max(640,placement.width);placement.height=std::max(360,placement.height);placement.valid=true;
    }
    GLFWmonitor* monitor=glfwGetPrimaryMonitor();
    const GLFWvidmode* mode=monitor?glfwGetVideoMode(monitor):nullptr;
    if(monitor&&mode)glfwSetWindowMonitor(window,monitor,0,0,mode->width,mode->height,mode->refreshRate);
  }else if(glfwGetWindowMonitor(window)!=nullptr){
    if(!placement.valid){placement={100,100,1280,720,true};}
    glfwSetWindowMonitor(window,nullptr,placement.x,placement.y,placement.width,placement.height,GLFW_DONT_CARE);
  }
}
std::array<float,16> lightMatrix(const koa::DVec3& center,koa::DVec3 sun){
  sun=normalized(sun);
  const koa::DVec3 forwardDir=normalized({-sun.x,-sun.y,-sun.z});
  const koa::DVec3 reference=std::abs(forwardDir.y)>0.92?koa::DVec3{0.0,0.0,1.0}:koa::DVec3{0.0,1.0,0.0};
  const koa::DVec3 right=normalized(cross(reference,forwardDir));
  const koa::DVec3 up=cross(forwardDir,right);
  const double shadowDistance=210.0;
  const koa::DVec3 eye{center.x-forwardDir.x*shadowDistance,center.y-forwardDir.y*shadowDistance,center.z-forwardDir.z*shadowDistance};
  std::array<float,16> view{
    static_cast<float>(right.x),static_cast<float>(up.x),static_cast<float>(forwardDir.x),0,
    static_cast<float>(right.y),static_cast<float>(up.y),static_cast<float>(forwardDir.y),0,
    static_cast<float>(right.z),static_cast<float>(up.z),static_cast<float>(forwardDir.z),0,
    static_cast<float>(-dot(right,eye)),static_cast<float>(-dot(up,eye)),static_cast<float>(-dot(forwardDir,eye)),1
  };
  const float radius=155.0f,nearPlane=8.0f,farPlane=470.0f;
  std::array<float,16> projection{};
  projection[0]=1.0f/radius;
  projection[5]=-1.0f/radius;
  projection[10]=1.0f/(farPlane-nearPlane);
  projection[14]=-nearPlane/(farPlane-nearPlane);
  projection[15]=1.0f;
  return multiply(view,projection);
}

std::uint32_t texHash(std::uint32_t x){x^=x>>16;x*=0x7feb352dU;x^=x>>15;x*=0x846ca68bU;return x^(x>>16);}

std::array<std::uint8_t,7> uiGlyphRows(char c){
  using R=std::array<std::uint8_t,7>;
  switch(c){
    case 'A':return R{14,17,17,31,17,17,17}; case 'B':return R{30,17,17,30,17,17,30};
    case 'C':return R{14,17,16,16,16,17,14}; case 'D':return R{30,17,17,17,17,17,30};
    case 'E':return R{31,16,16,30,16,16,31}; case 'F':return R{31,16,16,30,16,16,16};
    case 'G':return R{14,17,16,23,17,17,15}; case 'H':return R{17,17,17,31,17,17,17};
    case 'I':return R{14,4,4,4,4,4,14}; case 'J':return R{7,2,2,2,18,18,12};
    case 'K':return R{17,18,20,24,20,18,17}; case 'L':return R{16,16,16,16,16,16,31};
    case 'M':return R{17,27,21,21,17,17,17}; case 'N':return R{17,25,21,19,17,17,17};
    case 'O':return R{14,17,17,17,17,17,14}; case 'P':return R{30,17,17,30,16,16,16};
    case 'Q':return R{14,17,17,17,21,18,13}; case 'R':return R{30,17,17,30,20,18,17};
    case 'S':return R{15,16,16,14,1,1,30}; case 'T':return R{31,4,4,4,4,4,4};
    case 'U':return R{17,17,17,17,17,17,14}; case 'V':return R{17,17,17,17,17,10,4};
    case 'W':return R{17,17,17,21,21,21,10}; case 'X':return R{17,17,10,4,10,17,17};
    case 'Y':return R{17,17,10,4,4,4,4}; case 'Z':return R{31,1,2,4,8,16,31};
    case '0':return R{14,17,19,21,25,17,14}; case '1':return R{4,12,4,4,4,4,14};
    case '2':return R{14,17,1,2,4,8,31}; case '3':return R{30,1,1,14,1,1,30};
    case '4':return R{2,6,10,18,31,2,2}; case '5':return R{31,16,16,30,1,1,30};
    case '6':return R{14,16,16,30,17,17,14}; case '7':return R{31,1,2,4,8,8,8};
    case '8':return R{14,17,17,14,17,17,14}; case '9':return R{14,17,17,15,1,1,14};
    case '-':return R{0,0,0,31,0,0,0}; case '_':return R{0,0,0,0,0,0,31}; case '+':return R{0,4,4,31,4,4,0};
    case ':':return R{0,4,4,0,4,4,0}; case '/':return R{1,2,2,4,8,8,16};
    case '<':return R{2,4,8,16,8,4,2}; case '>':return R{8,4,2,1,2,4,8};
    case '[':return R{14,8,8,8,8,8,14}; case ']':return R{14,2,2,2,2,2,14};
    case '|':return R{4,4,4,4,4,4,4}; case '.':return R{0,0,0,0,0,4,4};
    default:return R{};
  }
}

koa::TextureArray makeBlockTextures(){
  constexpr std::uint32_t kUiGlyphCount=64;
  constexpr int size=128;
  koa::TextureArray out;out.width=size;out.height=size;out.layers=koa::BlockCount+kUiGlyphCount;out.rgba.assign(static_cast<std::size_t>(size)*size*4*out.layers,255);
  const std::array<std::array<std::uint8_t,3>,koa::BlockCount> base{{
    {{0,0,0}},{{112,115,112}},{{119,78,43}},{{82,137,61}},{{210,190,126}},{{42,105,184}},
    {{232,240,244}},{{28,28,31}},{{45,45,45}},{{174,132,102}},{{112,70,38}},{{59,119,58}},
    {{135,158,164}},{{103,99,92}},{{32,236,255}},{{48,53,65}},{{168,94,82}},{{184,178,146}},
    {{218,122,60}},{{255,206,64}},{{55,235,255}},{{170,224,255}},{{86,58,31}},{{90,48,22}},
    {{37,91,48}},{{64,120,62}},{{133,148,194}},{{82,136,218}},{{38,150,171}},{{221,158,67}},
    {{79,112,70}},{{116,70,42}},{{210,221,233}},{{157,105,218}},{{244,148,42}},{{69,157,88}},
    {{119,151,139}},{{181,154,194}}
  }};
  auto put=[&](koa::BlockId id,int x,int y,std::array<std::uint8_t,4> c){const std::size_t o=(static_cast<std::size_t>(id)*size*size+y*size+x)*4;out.rgba[o]=c[0];out.rgba[o+1]=c[1];out.rgba[o+2]=c[2];out.rgba[o+3]=c[3];};
  auto isLeafLike=[](koa::BlockId id){return id==koa::Leaves||id==koa::PineLeaves||id==koa::BloomingVine||id==koa::Silverleaf;};
  auto isWoodLike=[](koa::BlockId id){return id==koa::Log||id==koa::PineLog||id==koa::RuneWood;};
  auto isCrystalLike=[](koa::BlockId id){return id==koa::GlowCrystal||id==koa::Moonstone||id==koa::StarGlass||id==koa::Tideglass||id==koa::PrismTile||id==koa::AmberLantern;};
  for(koa::BlockId id=0;id<koa::BlockCount;++id)for(int y=0;y<size;++y)for(int x=0;x<size;++x){
    if(id==koa::Air){put(id,x,y,{0,0,0,0});continue;}
    const auto b=base[id];
    const auto fine=texHash(static_cast<std::uint32_t>(id*977+x*43+y*131));
    const auto medium=texHash(static_cast<std::uint32_t>(id*1907+(x/4)*83+(y/4)*211));
    const auto broad=texHash(static_cast<std::uint32_t>(id*4051+(x/16)*307+(y/16)*557));
    int jitter=static_cast<int>(fine%13)-6+static_cast<int>(medium%17)-8+static_cast<int>(broad%15)-7;
    float shade=1.0f;
    if(id==koa::Grass&&y<size/4)shade=1.18f;
    if(isWoodLike(id))shade=((x/7)%3==0)?1.13f:0.91f;
    if(isLeafLike(id))shade=(fine&8)?1.16f:0.86f;
    if(id==koa::Water||id==koa::Tideglass)shade=0.91f+0.17f*static_cast<float>((x+y+(fine&15))%19)/18.0f;
    if(id==koa::Sand||id==koa::DreamSand)jitter=static_cast<int>(fine%12)-3+static_cast<int>(broad%9)-4;
    if(id==koa::Snow||id==koa::Cloudstone)jitter=static_cast<int>(fine%9)-2;
    if(id==koa::MossBrick){
      const bool mortar=(x%32<3)||(y%24<3)||((y/24)%2==1&&x%32>28);
      if(mortar){shade=0.55f;jitter=-12;}
    }
    if(id==koa::SunTile||id==koa::PrismTile){
      const int edge=std::min({x%32,31-x%32,y%32,31-y%32});
      if(edge<3)shade=0.62f;else if(edge>11)shade=1.16f;
    }
    if(id==koa::RuneWood&&((x+y/2)%31<3)){shade=1.45f;jitter=18;}
    std::array<std::uint8_t,4> c{static_cast<std::uint8_t>(std::clamp(static_cast<int>(b[0]*shade)+jitter,0,255)),static_cast<std::uint8_t>(std::clamp(static_cast<int>(b[1]*shade)+jitter,0,255)),static_cast<std::uint8_t>(std::clamp(static_cast<int>(b[2]*shade)+jitter,0,255)),255};
    if((id==koa::CoalOre||id==koa::IronOre||id==koa::CopperOre||id==koa::GoldOre||id==koa::DiamondOre)&&((fine%53)<4||((x-y+128)%37<3&&medium%3==0)))c={base[id][0],base[id][1],base[id][2],255};
    if(isCrystalLike(id)&&fine%41<5){c[0]=static_cast<std::uint8_t>(std::min(255,static_cast<int>(c[0])+45));c[1]=static_cast<std::uint8_t>(std::min(255,static_cast<int>(c[1])+55));c[2]=static_cast<std::uint8_t>(std::min(255,static_cast<int>(c[2])+65));}
    if(id==koa::Bedrock&&(x%19<3||y%17<3))c={18,18,20,255};
    if(isLeafLike(id)){
      const float dx=static_cast<float>((x%23)-11),dy=static_cast<float>((y%19)-9);
      const bool open=(dx*dx+dy*dy>150.0f)&&((fine&7u)<3u);
      c[3]=open?0:255;
      if(id==koa::BloomingVine&&fine%97<5)c={244,132,191,255};
    }
    put(id,x,y,c);
  }
  for(std::uint32_t glyph=0;glyph<kUiGlyphCount;++glyph){
    const std::uint32_t layer=koa::BlockCount+glyph;
    const std::size_t begin=static_cast<std::size_t>(layer)*size*size*4;
    std::fill(out.rgba.begin()+static_cast<std::ptrdiff_t>(begin),out.rgba.begin()+static_cast<std::ptrdiff_t>(begin+size*size*4),std::uint8_t{0});
    const auto rows=uiGlyphRows(static_cast<char>(32+glyph));
    for(int row=0;row<7;++row)for(int col=0;col<5;++col){
      if((rows[row]&(1u<<(4-col)))==0)continue;
      for(int py=0;py<16;++py)for(int px=0;px<16;++px){
        const int x=24+col*16+px,y=8+row*16+py;
        const std::size_t o=begin+static_cast<std::size_t>(y*size+x)*4;
        out.rgba[o]=255;out.rgba[o+1]=255;out.rgba[o+2]=255;out.rgba[o+3]=255;
      }
    }
  }
  std::cout<<"Generated original 128x128 material textures for "<<koa::BlockCount-1<<" blocks\n";
  return out;
}

ScenicSpawn chooseSpawn(const koa::TerrainGenerator& generator){
  ScenicSpawn fallback;
  double bestScore=-1.0e30;
  ScenicSpawn best=fallback;
  bool found=false;

  auto isWaterColumn=[&](int x,int z){
    const auto biome=generator.biomeAt(x,z);
    const int h=generator.surfaceHeight(x,z);
    return h<=koa::kSeaLevel||biome==koa::Biome::Ocean||(biome==koa::Biome::Beach&&h<=koa::kSeaLevel+1);
  };

  for(int wz=-640;wz<=640;wz+=32)for(int wx=-640;wx<=640;wx+=32){
    const auto waterBiome=generator.biomeAt(wx,wz);
    const int waterSurface=generator.surfaceHeight(wx,wz);
    if(!isWaterColumn(wx,wz))continue;
    int waterCount=0;
    for(int dz=-64;dz<=64;dz+=16)for(int dx=-64;dx<=64;dx+=16)if(isWaterColumn(wx+dx,wz+dz))++waterCount;
    if(waterCount<20&&waterBiome!=koa::Biome::Ocean)continue;

    int landX=0,landZ=0,landH=koa::kSeaLevel;
    double bestLandScore=-1.0e30;
    for(int dz=-128;dz<=128;dz+=16)for(int dx=-128;dx<=128;dx+=16){
      const int dist2=dx*dx+dz*dz;
      if(dist2<42*42||dist2>128*128)continue;
      const int lx=wx+dx,lz=wz+dz;
      const auto landBiome=generator.biomeAt(lx,lz);
      if(landBiome==koa::Biome::Ocean||landBiome==koa::Biome::Desert)continue;
      const int lh=generator.surfaceHeight(lx,lz);
      if(lh<koa::kSeaLevel+3||lh>118)continue;
      int minNearH=999;
      int maxNearH=-999;
      for(int oz=-24;oz<=24;oz+=16)for(int ox=-24;ox<=24;ox+=16){
        const int nh=generator.surfaceHeight(lx+ox,lz+oz);
        minNearH=std::min(minNearH,nh);
        maxNearH=std::max(maxNearH,nh);
      }
      const int localRelief=maxNearH-minNearH;
      if(localRelief>42)continue;
      const double dist=std::sqrt(static_cast<double>(dist2));
      double score=480.0-std::abs(dist-82.0)*3.1-std::abs(static_cast<double>(lh-(koa::kSeaLevel+14)))*2.1-static_cast<double>(localRelief)*2.7;
      if(landBiome==koa::Biome::Forest)score+=260.0;
      else if(landBiome==koa::Biome::Plains)score+=200.0;
      else if(landBiome==koa::Biome::Beach)score+=130.0;
      else if(landBiome==koa::Biome::Swamp)score+=70.0;
      else if(landBiome==koa::Biome::Highlands)score+=30.0;
      else if(landBiome==koa::Biome::SnowyPeaks)score-=80.0;
      if(score>bestLandScore){bestLandScore=score;landX=lx;landZ=lz;landH=lh;}
    }
    if(bestLandScore<-1.0e20)continue;

      const double waterBalance=220.0-std::abs(static_cast<double>(waterCount)-42.0)*5.0;
      const double openWater=std::min(static_cast<double>(waterCount),58.0)*2.0-std::max(0.0,static_cast<double>(waterCount)-68.0)*5.0;
      const double score=bestLandScore+waterBalance+openWater-std::abs(wx)*0.025-std::abs(wz)*0.025-std::abs(static_cast<double>(waterSurface-koa::kSeaLevel))*0.8;
    if(score>bestScore){
      bestScore=score;found=true;
      const double posY=static_cast<double>(koa::kSeaLevel)+26.0;
      const double dx=static_cast<double>(landX-wx),dz=static_cast<double>(landZ-wz);
      const double horizontal=std::max(1.0,std::sqrt(dx*dx+dz*dz));
      const double dirX=dx/horizontal,dirZ=dz/horizontal;
      best.position={static_cast<double>(wx)-dirX*10.0+0.5,posY,static_cast<double>(wz)-dirZ*10.0+0.5};
      best.yaw=std::atan2(dz,dx);
      best.pitch=std::clamp(std::atan2(static_cast<double>(landH+9)-posY,horizontal+10.0)-0.06,-0.34,-0.12);
    }
  }

  if(found)return best;

  for(int z=-512;z<=512;z+=16)for(int x=-512;x<=512;x+=16){
    const auto biome=generator.biomeAt(x,z);
    if(biome==koa::Biome::Ocean||biome==koa::Biome::Desert||biome==koa::Biome::SnowyPeaks)continue;
    const int h=generator.surfaceHeight(x,z);
    if(h<koa::kSeaLevel+3||h>122)continue;

    int waterX=0,waterZ=0,waterH=koa::kSeaLevel;
    double bestWaterScore=-1.0e30;
    for(int dz=-96;dz<=96;dz+=8)for(int dx=-96;dx<=96;dx+=8){
      const int dist2=dx*dx+dz*dz;
      if(dist2<18*18||dist2>96*96)continue;
      const int wx=x+dx,wz=z+dz;
      const auto wb=generator.biomeAt(wx,wz);
      const int wh=generator.surfaceHeight(wx,wz);
      const bool water=(wh<=koa::kSeaLevel)||(wb==koa::Biome::Ocean)||(wb==koa::Biome::Beach&&wh<=koa::kSeaLevel+1);
      if(!water)continue;
      const double dist=std::sqrt(static_cast<double>(dist2));
      const double score=220.0-std::abs(dist-54.0)*3.5-std::abs(wh-koa::kSeaLevel)*0.8;
      if(score>bestWaterScore){bestWaterScore=score;waterX=wx;waterZ=wz;waterH=wh;}
    }
    if(bestWaterScore<-1.0e20)continue;

    double score=bestWaterScore-std::abs(static_cast<double>(h-(koa::kSeaLevel+14)))*2.0-(std::abs(x)+std::abs(z))*0.035;
    if(biome==koa::Biome::Forest)score+=190.0;
    else if(biome==koa::Biome::Plains)score+=150.0;
    else if(biome==koa::Biome::Beach)score+=95.0;
    else if(biome==koa::Biome::Swamp)score+=35.0;
    else if(biome==koa::Biome::Highlands)score-=45.0;

    if(score>bestScore){
      bestScore=score;found=true;
      const double posY=static_cast<double>(h)+16.0;
      const double dx=static_cast<double>(waterX-x),dz=static_cast<double>(waterZ-z);
      const double horizontal=std::max(1.0,std::sqrt(dx*dx+dz*dz));
      best.position={static_cast<double>(x)+0.5,posY,static_cast<double>(z)+0.5};
      best.yaw=std::atan2(dz,dx);
      best.pitch=std::clamp(std::atan2(static_cast<double>(std::min(waterH,koa::kSeaLevel)+3)-posY,horizontal),-0.46,-0.13);
    }
  }

  if(found)return best;
  for(int radius=0;radius<=512;radius+=32)for(int z=-radius;z<=radius;z+=16)for(int x=-radius;x<=radius;x+=16){
    const auto biome=generator.biomeAt(x,z);const int h=generator.surfaceHeight(x,z);
    if((biome==koa::Biome::Plains||biome==koa::Biome::Forest)&&h>koa::kSeaLevel+2&&h<125)return {{static_cast<double>(x)+0.5,static_cast<double>(h)+12.0,static_cast<double>(z)+0.5},-1.5708,-0.25};
  }
  return fallback;
}
}

int runGame() {
  const auto settingsFile=applicationDataRoot()/"settings.ini";
  const auto controlsFile=applicationDataRoot()/"controls.ini";
  koa::app::Settings appSettings=koa::app::loadSettings(settingsFile);
  koa::app::WorldCatalog worldCatalog(applicationDataRoot()/"worlds");
  auto catalogSnapshot=worldCatalog.refresh(true);
  for(const auto& warning:catalogSnapshot.warnings)std::cerr<<"World catalog: "<<warning<<'\n';
  koa::app::WorldMetadata activeWorld;
  if(catalogSnapshot.worlds.empty()){
    const auto created=worldCatalog.createWorld({"코아의 첫 세계","",koa::app::WorldPreset::Balanced});
    if(!created){
      std::cerr<<"World creation failed: "<<created.error.message<<'\n';
      return 1;
    }
    activeWorld=*created.world;
  }else{
    activeWorld=catalogSnapshot.worlds.front();
  }
  bool recoveredSession=false;
  auto restoredSession=worldCatalog.loadSession(activeWorld.id,&recoveredSession);
  if(recoveredSession)std::cerr<<"Recovered session state from backup for "<<activeWorld.id<<'\n';
  koa::app::GameApp gameApp;
  koa::app::InputRouter inputRouter;
  if(std::filesystem::exists(controlsFile)&&!inputRouter.loadBindings(controlsFile)){
    std::cerr<<"Controls file was invalid; safe defaults were restored\n";
  }
  koa::audio::AudioEngine audio;
  audio.setVolumes({appSettings.masterVolume,appSettings.musicVolume,appSettings.ambientVolume,
    appSettings.sfxVolume,appSettings.uiVolume});
  std::string audioWarning;
  if(!audio.initialize(audioWarning)){
    if(!audioWarning.empty())std::cerr<<audioWarning<<'\n';
  }else{
    std::cout<<"XAudio2 procedural audio initialized\n";
  }
  if(!glfwInit()){std::cerr<<"GLFW initialization failed\n";return 1;}
  glfwWindowHint(GLFW_CLIENT_API,GLFW_NO_API);
  glfwWindowHint(GLFW_RESIZABLE,GLFW_FALSE);
  GLFWmonitor* startupMonitor=appSettings.fullscreen?glfwGetPrimaryMonitor():nullptr;
  const GLFWvidmode* startupMode=startupMonitor?glfwGetVideoMode(startupMonitor):nullptr;
  const int startupWidth=startupMode?startupMode->width:1280;
  const int startupHeight=startupMode?startupMode->height:720;
  auto* window=glfwCreateWindow(startupWidth,startupHeight,"KoaVoxel - loading",startupMonitor,nullptr);
  if(!window){glfwTerminate();return 1;}
  WindowPlacement windowPlacement;
  koa::RenderSettings renderSettings=makeRenderSettings(appSettings);
  auto renderer=std::make_unique<koa::VulkanRenderer>();std::string error;
  if(!renderer->initialize(window,renderSettings,error)){
    std::cerr<<error<<'\n';
    renderer.reset();
    glfwDestroyWindow(window);
    glfwTerminate();
    return 2;
  }
  float runtimeShadowStrength=shadowStrengthFor(appSettings.shadowQuality);
  float runtimeAtmosphereStrength=atmosphereStrengthFor(appSettings.atmosphereQuality);
  float runtimeWaterQuality=waterStrengthFor(appSettings.waterQuality);
  renderer->setRuntimeQuality(runtimeShadowStrength,runtimeAtmosphereStrength,runtimeWaterQuality,appSettings.proceduralPbr);
  int highSpikeWindows=0,severeSpikeWindows=0,lowFpsWindows=0,calmWindows=0;
  auto tuneRuntimeQuality=[&](double measuredFps,double spikeMs,bool sceneStreaming){
    const double targetFps=1000.0/std::max(1.0f,renderSettings.targetFrameMs);
    const float requestedShadowStrength=shadowStrengthFor(appSettings.shadowQuality);
    runtimeShadowStrength=std::min(runtimeShadowStrength,requestedShadowStrength);
    if(requestedShadowStrength<=0.001f){
      highSpikeWindows=severeSpikeWindows=lowFpsWindows=calmWindows=0;
      renderer->setRuntimeQuality(0.0f,runtimeAtmosphereStrength,runtimeWaterQuality,appSettings.proceduralPbr);
      return;
    }
    if(sceneStreaming){
      highSpikeWindows=0;
      severeSpikeWindows=0;
      lowFpsWindows=0;
      calmWindows=0;
      renderer->setRuntimeQuality(runtimeShadowStrength,runtimeAtmosphereStrength,runtimeWaterQuality,appSettings.proceduralPbr);
      return;
    }
    const bool severe=spikeMs>=35.0;
    const bool high=spikeMs>=28.0;
    const bool lowFps=measuredFps<targetFps*0.90;
    severeSpikeWindows=severe?severeSpikeWindows+1:0;
    highSpikeWindows=(high&&!severe)?highSpikeWindows+1:(severe?highSpikeWindows:0);
    lowFpsWindows=(lowFps&&!severe)?lowFpsWindows+1:0;
    if(severeSpikeWindows>=2){
      runtimeShadowStrength=0.0f;
      severeSpikeWindows=0;
      lowFpsWindows=0;
      calmWindows=0;
    }else if(highSpikeWindows>=2){
      runtimeShadowStrength=std::max(0.35f,runtimeShadowStrength-0.20f);
      highSpikeWindows=0;
      lowFpsWindows=0;
      calmWindows=0;
    }else if(lowFpsWindows>=2){
      runtimeShadowStrength=std::max(0.0f,runtimeShadowStrength-0.25f);
      lowFpsWindows=0;
      calmWindows=0;
    }else if(spikeMs<26.0&&measuredFps>targetFps*0.97){
      ++calmWindows;
      if(calmWindows>=5){
        runtimeShadowStrength=std::min(requestedShadowStrength,runtimeShadowStrength+0.10f);
        calmWindows=0;
      }
    }else{
      calmWindows=0;
    }
    renderer->setRuntimeQuality(runtimeShadowStrength,runtimeAtmosphereStrength,runtimeWaterQuality,appSettings.proceduralPbr);
  };

  const std::uint64_t seed=activeWorld.seed;
  const auto terrainPreset=terrainPresetFor(activeWorld);
  koa::TerrainGenerator terrainProbe(seed,terrainPreset);
  Player player;
  const auto spawn=chooseSpawn(terrainProbe);
  const bool resumeExisting=restoredSession&&
    (restoredSession->playSeconds>0||activeWorld.totalPlaySeconds>0);
  if(resumeExisting){
    player.position={restoredSession->playerX,restoredSession->playerY,restoredSession->playerZ};
    player.yaw=restoredSession->yaw;player.pitch=restoredSession->pitch;
  }else{
    player.position=spawn.position;player.yaw=spawn.yaw;player.pitch=spawn.pitch;
  }
  koa::HotbarState hotbar;
  koa::PlayerMovementState movementState(
    restoredSession&&!restoredSession->flying?koa::PlayerMovementMode::Walking:koa::PlayerMovementMode::Flying);
  koa::WorldClock worldClock(restoredSession?restoredSession->worldTicks:1000.0);
  if(restoredSession){
    hotbar.restore(restoredSession->hotbar,restoredSession->selectedHotbarSlot);
    worldClock.setPaused(restoredSession->worldTimePaused);
  }
  koa::WeatherControllerState weatherRestore{};
  if(restoredSession){
    weatherRestore.phase=static_cast<koa::WeatherPhase>(std::min<std::uint8_t>(restoredSession->weatherState,3));
    weatherRestore.wetness=static_cast<float>(restoredSession->wetness);
  }
  koa::WeatherController weather(seed,weatherRestore);
  if(restoredSession){
    weatherRestore=weather.state();
    weatherRestore.phaseSeconds=weatherRestore.phaseDurationSeconds*restoredSession->weatherProgress;
    weather.restore(weatherRestore);
  }
  koa::PhotoModeController photoMode;
  const std::filesystem::path activeWorldDirectory=worldCatalog.worldDirectory(activeWorld.id);
  std::optional<koa::LandmarkManifest> landmarkManifest;
  if(!activeWorld.classic()){
    const auto manifestPath=activeWorldDirectory/"landmarks.dat";
    landmarkManifest=loadStateWithBackup<koa::LandmarkManifest>(manifestPath,[](std::span<const std::byte> bytes){
      return koa::LandmarkManifest::deserialize(bytes);
    });
    if(!landmarkManifest){
      const int spawnX=static_cast<int>(std::floor(spawn.position.x));
      const int spawnZ=static_cast<int>(std::floor(spawn.position.z));
      const koa::IVec3 landmarkSpawn{spawnX,terrainProbe.surfaceHeight(spawnX,spawnZ)+1,spawnZ};
      landmarkManifest=koa::LandmarkPlanner::plan(seed,landmarkSpawn,terrainProbe);
      const auto bytes=landmarkManifest->serialize();
      if(!replaceStateFile(manifestPath,bytes))std::cerr<<"Could not persist landmark manifest\n";
    }
  }
  auto generator=std::make_unique<koa::AdventureWorldGenerator>(seed,terrainPreset,landmarkManifest);
  const koa::AdventureWorldGenerator* terrainProfile=generator.get();
  koa::JournalState journal;
  if(const auto restoredJournal=loadStateWithBackup<koa::JournalState>(activeWorldDirectory/"journal.dat",[](std::span<const std::byte> bytes){
       return koa::JournalState::deserialize(bytes);
     }))journal=*restoredJournal;
  koa::LandmarkDiscoveryTracker discoveryTracker;
  const std::filesystem::path saveRoot=activeWorldDirectory/"regions";
  auto storage=std::make_shared<koa::RegionStorage>(saveRoot,seed);
  koa::World world(std::move(generator),storage);
  std::vector<PendingSave> pendingSaves;
  std::unordered_set<koa::SectionCoord,koa::SectionCoordHash> savingSections;
  auto collectSaves=[&](bool waitAll){
    SaveBatchResult result;
    for(std::size_t i=0;i<pendingSaves.size();){
      auto& save=pendingSaves[i];
      if(!waitAll&&save.future.wait_for(std::chrono::milliseconds(0))!=std::future_status::ready){++i;continue;}
      bool ok=false;
      try{
        ok=save.future.get();
      }catch(const std::exception& ex){
        std::cerr<<"Save job failed for section "<<save.coord.x<<","<<save.coord.y<<","<<save.coord.z<<": "<<ex.what()<<'\n';
      }catch(...){
        std::cerr<<"Save job failed for section "<<save.coord.x<<","<<save.coord.y<<","<<save.coord.z<<'\n';
      }
      savingSections.erase(save.coord);
      if(ok&&world.markSaved(save.coord,save.revision)){
        result.succeeded.push_back(save.coord);
      }else if(!ok){
        std::cerr<<"Save job reported failure for section "<<save.coord.x<<","<<save.coord.y<<","<<save.coord.z<<'\n';
        result.failed.push_back(save.coord);
      }
      pendingSaves.erase(pendingSaves.begin()+static_cast<std::ptrdiff_t>(i));
    }
    return result;
  };
  auto scheduleDirtySaves=[&](int maxNewSaves){
    SaveBatchResult result=collectSaves(false);
    int scheduled=0;
    for(auto& section:world.dirtySectionSnapshots(static_cast<std::size_t>(maxNewSaves),savingSections)){
      if(scheduled>=maxNewSaves)break;
      savingSections.insert(section->coord);
      try{
        pendingSaves.push_back({section->coord,section->revision,storage->save(section)});
        ++scheduled;
      }catch(const std::exception& ex){
        std::cerr<<"Could not schedule save for section "<<section->coord.x<<","<<section->coord.y<<","<<section->coord.z<<": "<<ex.what()<<'\n';
        savingSections.erase(section->coord);
        result.failed.push_back(section->coord);
      }catch(...){
        std::cerr<<"Could not schedule save for section "<<section->coord.x<<","<<section->coord.y<<","<<section->coord.z<<'\n';
        savingSections.erase(section->coord);
        result.failed.push_back(section->coord);
      }
    }
    return result;
  };
  koa::BlockRegistry registry;
  koa::CreativeInventory creativeInventory(registry,creativeInventoryUnlocks(journal),4);
  koa::GreedyMesher mesher(registry);
  koa::PlayerCollisionConfig collisionConfig;
  collisionConfig.unloadedPolicy=koa::UnloadedCollisionPolicy::Solid;
  auto blockTextures=makeBlockTextures();
  std::string textureError;
  if(!renderer->uploadTextureArray(blockTextures,textureError)){
    std::cerr<<textureError<<'\n';
    renderer.reset();
    glfwDestroyWindow(window);
    glfwTerminate();
    return 3;
  }
  auto sectionFromPosition=[](double v){return koa::floorDiv(static_cast<int>(std::floor(v)),koa::kSectionSize);};
  int sceneRadius=appSettings.viewRadius;
  int fullDetailRadius=std::min(2,sceneRadius);
  constexpr int kSectionMinY=-2;
  constexpr int kSectionMaxY=7;
  int loadedCenterX=sectionFromPosition(player.position.x),loadedCenterZ=sectionFromPosition(player.position.z);
  int loadedCenterY=sectionFromPosition(player.position.y);
  int prefetchCenterX=loadedCenterX,prefetchCenterZ=loadedCenterZ;
  double prefetchHoldSeconds=0.0;
  std::unordered_map<koa::SectionCoord,CachedSectionMesh,koa::SectionCoordHash> sceneCache;
  std::deque<koa::SectionCoord> rebuildQueue;
  std::unordered_set<koa::SectionCoord,koa::SectionCoordHash> queuedSections;
  std::vector<PendingMeshJob> meshJobs;
  std::unordered_set<koa::SectionCoord,koa::SectionCoordHash> buildingSections;
  std::unordered_set<koa::SectionCoord,koa::SectionCoordHash> wantedSections;
  // Keep the exact world revision represented by the last successful GPU
  // upload. A CPU-ready section (or a freshly edited revision) must not be
  // treated as visible until its matching mesh is actually on the GPU.
  std::unordered_map<koa::SectionCoord,std::uint64_t,koa::SectionCoordHash> uploadedSectionRevisions;
  std::unordered_map<koa::SectionCoord,UploadedMeshRange,koa::SectionCoordHash> uploadedMeshRanges;
  std::unordered_set<koa::SectionCoord,koa::SectionCoordHash> retainedSectionsScratch;
  bool combinedMeshDirty=false;
  int streamedThisWindow=0;
  int sectionsSinceUpload=0;
  double skySeconds=0.0;
  std::optional<PendingCloudMesh> pendingCloudMesh;
  std::optional<koa::CloudMesh> activeCloudMesh;
  std::uint64_t requestedCloudToken=0;
  double requestedCloudCenterX=std::numeric_limits<double>::quiet_NaN();
  double requestedCloudCenterZ=std::numeric_limits<double>::quiet_NaN();
  double requestedCloudTime=-1000.0;
  float requestedCloudCoverage=-1.0f;
  std::vector<koa::VoxelVertex> combinedVertices;
  std::vector<std::uint32_t> combinedIndices;
  std::vector<std::uint32_t> shadowIndices;
  const unsigned hardwareThreads=std::max(1u,std::thread::hardware_concurrency());
  const int maxMeshJobs=std::clamp(static_cast<int>(hardwareThreads>2?hardwareThreads-2:1),1,3);
  std::unordered_map<koa::SectionCoord,std::array<int,2>,koa::SectionCoordHash> surfaceBandCache;
  surfaceBandCache.reserve(512);
  const auto surfaceBandForColumn=[&](int sx,int sz){
    const koa::SectionCoord cacheKey{sx,0,sz};
    if(const auto found=surfaceBandCache.find(cacheKey);found!=surfaceBandCache.end())return found->second;
    const int x0=sx*koa::kSectionSize,z0=sz*koa::kSectionSize;
    // Probe beyond the section edge as well as its center. Trees are rooted in
    // neighboring feature cells and can extend back into this render column.
    constexpr std::array<int,3> probes{-4,16,35};
    int minSurface=koa::kWorldMaxY,maxSurface=koa::kWorldMinY;
    for(const int zProbe:probes)for(const int xProbe:probes){
      const int height=terrainProfile->surfaceHeight(x0+xProbe,z0+zProbe);
      minSurface=std::min(minSurface,height);
      maxSurface=std::max(maxSurface,height);
    }
    // Keep one solid section below the sampled surface and enough space above
    // it for the tallest deterministic tree canopy. Five samples plus this
    // padding avoids cutting off narrow ridges without streaming every cave.
    const int minY=std::clamp(koa::floorDiv(minSurface,koa::kSectionSize)-1,kSectionMinY,kSectionMaxY);
    const int maxY=std::clamp(koa::floorDiv(maxSurface+14,koa::kSectionSize)+1,kSectionMinY,kSectionMaxY);
    const std::array<int,2> band{minY,std::max(minY,maxY)};
    surfaceBandCache.emplace(cacheKey,band);
    return band;
  };
  const koa::CollisionCellQuery playerCollisionQuery=[&](int x,int y,int z){
    if(y<koa::kWorldMinY||y>koa::kWorldMaxY)return koa::CollisionCell::Empty;
    const koa::SectionCoord coord{
      koa::floorDiv(x,koa::kSectionSize),
      koa::floorDiv(y,koa::kSectionSize),
      koa::floorDiv(z,koa::kSectionSize)};
    // CPU generation happens inside the worker before its mesh is collected.
    // Requiring the last successful combined upload prevents movement into a
    // section that exists for collision but is still invisible to the player.
    const auto worldRevision=world.revisionOf(coord);
    const auto uploaded=uploadedSectionRevisions.find(coord);
    if(!worldRevision||uploaded==uploadedSectionRevisions.end()||uploaded->second!=*worldRevision)return koa::CollisionCell::Unloaded;
    const koa::BlockId id=world.getBlock(x,y,z,false);
    if(id>=registry.size())return koa::CollisionCell::Solid;
    return registry.get(id).collidable?koa::CollisionCell::Solid:koa::CollisionCell::Empty;
  };
  auto unloadDistantWorldSections=[&](std::size_t maxCount){
    retainedSectionsScratch.clear();
    retainedSectionsScratch.reserve(wantedSections.size()+sceneCache.size()+buildingSections.size()+savingSections.size());
    retainedSectionsScratch.insert(wantedSections.begin(),wantedSections.end());
    for(const auto& [coord,_]:sceneCache)retainedSectionsScratch.insert(coord);
    retainedSectionsScratch.insert(buildingSections.begin(),buildingSections.end());
    retainedSectionsScratch.insert(savingSections.begin(),savingSections.end());
    return world.unloadCleanSectionsExcept(retainedSectionsScratch,maxCount);
  };
  auto sectionPriority=[&](koa::SectionCoord coord){
    const int dx=coord.x-loadedCenterX,dz=coord.z-loadedCenterZ;
    const int pdx=coord.x-prefetchCenterX,pdz=coord.z-prefetchCenterZ;
    const int currentDistance2=dx*dx+dz*dz;
    const int predictedDistance2=pdx*pdx+pdz*pdz;
    const int cameraSectionY=sectionFromPosition(player.position.y);
    const bool dirty=[](const auto& cache,koa::SectionCoord c){
      const auto it=cache.find(c);
      return it!=cache.end()&&it->second.dirty;
    }(sceneCache,coord);
    const int immediate=currentDistance2<=4?currentDistance2*8:
      64+std::min(currentDistance2*8,predictedDistance2*6+8);
    return (dirty?-1000000:0)+immediate+std::abs(coord.y-cameraSectionY)*3+(coord.y<0?8:0);
  };
  auto queueSection=[&](koa::SectionCoord coord){
    if(!wantedSections.contains(coord)||buildingSections.contains(coord))return;
    if(!queuedSections.insert(coord).second)return;
    const int priority=sectionPriority(coord);
    auto insertAt=rebuildQueue.begin();
    while(insertAt!=rebuildQueue.end()&&sectionPriority(*insertAt)<=priority)++insertAt;
    rebuildQueue.insert(insertAt,coord);
  };
  auto refreshWantedSections=[&](int centerX,int centerZ){
    struct PrioritizedSection { int priority{}; koa::SectionCoord coord{}; };
    std::vector<PrioritizedSection> sorted;
    std::unordered_set<koa::SectionCoord,koa::SectionCoordHash> refreshedWanted;
    sorted.reserve(1024);
    refreshedWanted.reserve(1024);
    auto appendColumn=[&](int sx,int sz,int minY,int maxY){
      for(int y=minY;y<=maxY;++y){
        const koa::SectionCoord coord{sx,y,sz};
        if(refreshedWanted.insert(coord).second)sorted.push_back({sectionPriority(coord),coord});
      }
    };
    for(int dz=-sceneRadius;dz<=sceneRadius;++dz)for(int dx=-sceneRadius;dx<=sceneRadius;++dx){
      const int dist2=dx*dx+dz*dz;
      if(dist2>sceneRadius*sceneRadius)continue;
      if(dist2<=fullDetailRadius*fullDetailRadius)appendColumn(centerX+dx,centerZ+dz,kSectionMinY,kSectionMaxY);
      else{
        const auto band=surfaceBandForColumn(centerX+dx,centerZ+dz);
        appendColumn(centerX+dx,centerZ+dz,band[0],band[1]);
      }
    }
    // Only the visible surface band is extended into the predicted direction.
    // This gives boosted creative flight roughly two seconds of generation lead
    // without doubling underground generation or the resident world footprint.
    if(prefetchCenterX!=centerX||prefetchCenterZ!=centerZ){
      for(int dz=-sceneRadius;dz<=sceneRadius;++dz)for(int dx=-sceneRadius;dx<=sceneRadius;++dx){
        if(dx*dx+dz*dz>sceneRadius*sceneRadius)continue;
        const int sx=prefetchCenterX+dx,sz=prefetchCenterZ+dz;
        const int currentDx=sx-centerX,currentDz=sz-centerZ;
        if(currentDx*currentDx+currentDz*currentDz<=sceneRadius*sceneRadius)continue;
        const auto band=surfaceBandForColumn(sx,sz);
        appendColumn(sx,sz,band[0],band[1]);
      }
    }
    // Collision treats genuinely missing sections as solid so fast flight can
    // never enter terrain that has not arrived. A compact flight bubble keeps
    // that safety rule transparent even far above the generated landscape.
    const int flightY=sectionFromPosition(player.position.y);
    const int worldSectionMin=koa::floorDiv(koa::kWorldMinY,koa::kSectionSize);
    const int worldSectionMax=koa::floorDiv(koa::kWorldMaxY,koa::kSectionSize);
    auto appendFlightBubble=[&](int anchorX,int anchorZ){
      const int minY=std::max(worldSectionMin,flightY-1);
      const int maxY=std::min(worldSectionMax,flightY+1);
      if(minY>maxY)return;
      for(int dz=-1;dz<=1;++dz)for(int dx=-1;dx<=1;++dx)appendColumn(anchorX+dx,anchorZ+dz,minY,maxY);
    };
    appendFlightBubble(centerX,centerZ);
    if(prefetchCenterX!=centerX||prefetchCenterZ!=centerZ)appendFlightBubble(prefetchCenterX,prefetchCenterZ);
    std::sort(sorted.begin(),sorted.end(),[](const auto& a,const auto& b){
      if(a.priority!=b.priority)return a.priority<b.priority;
      if(a.coord.y!=b.coord.y)return a.coord.y<b.coord.y;
      if(a.coord.x!=b.coord.x)return a.coord.x<b.coord.x;
      return a.coord.z<b.coord.z;
    });
    wantedSections=std::move(refreshedWanted);
    // Rebuild the queue instead of retaining its old order. At high speed the
    // old front can already be behind the player, starving the newly exposed
    // forward rim even though those sections are now more urgent.
    rebuildQueue.clear();
    queuedSections.clear();
    for(const auto& item:sorted){
      const auto coord=item.coord;
      auto cached=sceneCache.find(coord);
      if((cached==sceneCache.end()||!cached->second.built||cached->second.dirty)&&!buildingSections.contains(coord)){
        queuedSections.insert(coord);
        rebuildQueue.push_back(coord);
      }
    }
    const int retainRadius=sceneRadius+1;
    for(auto it=sceneCache.begin();it!=sceneCache.end();){
      const int dx=it->first.x-centerX,dz=it->first.z-centerZ;
      const int dist2=dx*dx+dz*dz;
      const int pdx=it->first.x-prefetchCenterX,pdz=it->first.z-prefetchCenterZ;
      const int predictedDist2=pdx*pdx+pdz*pdz;
      const bool farUnderground=std::min(dist2,predictedDist2)>fullDetailRadius*fullDetailRadius&&it->first.y<0;
      const bool outsideRetainedWindows=dist2>retainRadius*retainRadius&&predictedDist2>retainRadius*retainRadius;
      if(outsideRetainedWindows||farUnderground){
        if(it->second.built)combinedMeshDirty=true;
        queuedSections.erase(it->first);
        it=sceneCache.erase(it);
      }else ++it;
    }
    const int bandRetainRadius=sceneRadius+4;
    for(auto it=surfaceBandCache.begin();it!=surfaceBandCache.end();){
      const int dx=it->first.x-centerX,dz=it->first.z-centerZ;
      const int pdx=it->first.x-prefetchCenterX,pdz=it->first.z-prefetchCenterZ;
      if(dx*dx+dz*dz>bandRetainRadius*bandRetainRadius&&
         pdx*pdx+pdz*pdz>bandRetainRadius*bandRetainRadius)it=surfaceBandCache.erase(it);
      else ++it;
    }
    unloadDistantWorldSections(256);
  };
  auto rebuildEditedSectionNow=[&](int x,int y,int z){
    const koa::SectionCoord base{koa::floorDiv(x,koa::kSectionSize),koa::floorDiv(y,koa::kSectionSize),koa::floorDiv(z,koa::kSectionSize)};
    auto section=world.snapshotSection(base);
    if(!section)return false;
    auto mesh=mesher.build(*section);
    for(auto& v:mesh.vertices){
      v.x+=base.x*koa::kSectionSize;
      v.y+=base.y*koa::kSectionSize;
      v.z+=base.z*koa::kSectionSize;
    }
    auto& cached=sceneCache[base];
    cached.mesh=std::move(mesh);
    cached.built=true;
    cached.dirty=false;
    combinedMeshDirty=true;
    ++sectionsSinceUpload;
    // A worker that was already launched is harmless: revision validation will
    // discard or deduplicate its result. Avoid launching a redundant queued job.
    queuedSections.erase(base);
    rebuildQueue.erase(std::remove(rebuildQueue.begin(),rebuildQueue.end(),base),rebuildQueue.end());
    return true;
  };
  auto launchSceneJobs=[&](int maxNewJobs){
    int launched=0;
    int attempts=0;
    const int maxAttempts=static_cast<int>(rebuildQueue.size())+maxNewJobs+8;
    while(!rebuildQueue.empty()&&launched<maxNewJobs&&static_cast<int>(meshJobs.size())<maxMeshJobs&&attempts<maxAttempts){
      ++attempts;
      const auto coord=rebuildQueue.front();
      rebuildQueue.pop_front();
      queuedSections.erase(coord);
      if(!wantedSections.contains(coord))continue;
      if(buildingSections.contains(coord)){
        if(queuedSections.insert(coord).second)rebuildQueue.push_back(coord);
        continue;
      }
      buildingSections.insert(coord);
      try{
        meshJobs.push_back({coord,std::async(std::launch::async,[&world,&mesher,coord]{
          auto section=world.snapshotSection(coord);
          if(!section)return MeshJobResult{coord,{},0,false};
          auto mesh=mesher.build(*section);
          for(auto& v:mesh.vertices){
            v.x+=coord.x*koa::kSectionSize;
            v.y+=coord.y*koa::kSectionSize;
            v.z+=coord.z*koa::kSectionSize;
          }
          return MeshJobResult{coord,std::move(mesh),section->revision,true};
        })});
        ++launched;
      }catch(const std::exception& ex){
        std::cerr<<"Could not launch mesh job for section "<<coord.x<<","<<coord.y<<","<<coord.z<<": "<<ex.what()<<'\n';
        buildingSections.erase(coord);
        if(queuedSections.insert(coord).second)rebuildQueue.push_front(coord);
        break;
      }catch(...){
        std::cerr<<"Could not launch mesh job for section "<<coord.x<<","<<coord.y<<","<<coord.z<<'\n';
        buildingSections.erase(coord);
        if(queuedSections.insert(coord).second)rebuildQueue.push_front(coord);
        break;
      }
    }
    return launched;
  };
  auto collectSceneWork=[&](double budgetMs,int maxSections){
    const auto start=std::chrono::steady_clock::now();
    int processed=0;
    for(std::size_t i=0;i<meshJobs.size()&&processed<maxSections;){
      const auto elapsedMs=std::chrono::duration<double,std::milli>(std::chrono::steady_clock::now()-start).count();
      if(processed>0&&elapsedMs>=budgetMs)break;
      auto& job=meshJobs[i];
      if(job.future.wait_for(std::chrono::milliseconds(0))!=std::future_status::ready){++i;continue;}
      MeshJobResult result{};
      try{
        result=job.future.get();
      }catch(const std::exception& ex){
        std::cerr<<"Mesh job failed for section "<<job.coord.x<<","<<job.coord.y<<","<<job.coord.z<<": "<<ex.what()<<'\n';
        result.coord=job.coord;
        result.valid=false;
      }catch(...){
        std::cerr<<"Mesh job failed for section "<<job.coord.x<<","<<job.coord.y<<","<<job.coord.z<<'\n';
        result.coord=job.coord;
        result.valid=false;
      }
      buildingSections.erase(job.coord);
      meshJobs.erase(meshJobs.begin()+static_cast<std::ptrdiff_t>(i));
      if(!result.valid){
        if(wantedSections.contains(result.coord))queueSection(result.coord);
        continue;
      }
      if(!wantedSections.contains(result.coord))continue;
      const auto currentRevision=world.revisionOf(result.coord);
      if(!currentRevision){queueSection(result.coord);continue;}
      if(*currentRevision!=result.revision){
        const auto currentCache=sceneCache.find(result.coord);
        if(currentCache==sceneCache.end()||!currentCache->second.built||currentCache->second.dirty||
           currentCache->second.mesh.sourceRevision!=*currentRevision)queueSection(result.coord);
        continue;
      }
      auto& cached=sceneCache[result.coord];
      if(cached.built&&!cached.dirty&&cached.mesh.sourceRevision==result.revision)continue;
      cached.mesh=std::move(result.mesh);
      cached.built=true;
      cached.dirty=false;
      combinedMeshDirty=true;
      ++processed;
      ++streamedThisWindow;
      ++sectionsSinceUpload;
    }
    return processed;
  };
  auto pumpSceneWork=[&](double budgetMs,int maxLaunches,int maxCompletions){
    launchSceneJobs(maxLaunches);
    const int completed=collectSceneWork(budgetMs,maxCompletions);
    if(maxLaunches>0&&completed>0)launchSceneJobs(std::max(1,maxLaunches-completed));
    return completed;
  };
  const auto castsNearShadow=[&](koa::SectionCoord coord){
    constexpr int kShadowMeshRadius=3;
    const int dx=coord.x-loadedCenterX,dz=coord.z-loadedCenterZ;
    const int dist2=dx*dx+dz*dz;
    return dist2<=kShadowMeshRadius*kShadowMeshRadius&&coord.y>=0&&coord.y<=kSectionMaxY;
  };
  auto uploadCombinedMesh=[&](){
    if(!combinedMeshDirty)return true;
    auto paddedVertexCount=[](std::size_t count){
      const std::size_t padded=count+std::max<std::size_t>(128,(count+7)/8);
      return ((padded+63)/64)*64;
    };
    auto paddedIndexCount=[](std::size_t count){
      const std::size_t padded=count+std::max<std::size_t>(192,(count+7)/8);
      return ((padded+95)/96)*96;
    };
    std::size_t vertexCount=0,indexCount=0,shadowIndexCount=0;
    for(const auto& [coord,cached]:sceneCache)if(cached.built){
      vertexCount+=paddedVertexCount(cached.mesh.vertices.size());
      indexCount+=paddedIndexCount(cached.mesh.indices.size());
      if(castsNearShadow(coord))shadowIndexCount+=paddedIndexCount(cached.mesh.indices.size());
    }
    if(vertexCount>static_cast<std::size_t>(std::numeric_limits<std::uint32_t>::max())){
      std::cerr<<"Combined voxel vertex slots exceed 32-bit index space\n";
      return false;
    }
    combinedVertices.clear();
    combinedIndices.clear();
    shadowIndices.clear();
    if(combinedVertices.capacity()<vertexCount)combinedVertices.reserve(vertexCount+vertexCount/8);
    if(combinedIndices.capacity()<indexCount)combinedIndices.reserve(indexCount+indexCount/8);
    if(shadowIndices.capacity()<shadowIndexCount)shadowIndices.reserve(shadowIndexCount+shadowIndexCount/8);
    std::unordered_map<koa::SectionCoord,UploadedMeshRange,koa::SectionCoordHash> nextMeshRanges;
    nextMeshRanges.reserve(sceneCache.size());
    for(const auto& [coord,cached]:sceneCache){
      if(!cached.built)continue;
      UploadedMeshRange range;
      range.vertexOffset=combinedVertices.size();
      range.vertexCapacity=paddedVertexCount(cached.mesh.vertices.size());
      if(range.vertexOffset>std::numeric_limits<std::uint32_t>::max()||
         range.vertexCapacity>static_cast<std::size_t>(std::numeric_limits<std::uint32_t>::max())-range.vertexOffset){
        std::cerr<<"Combined voxel vertex slots exceed 32-bit index space\n";
        return false;
      }
      combinedVertices.resize(range.vertexOffset+range.vertexCapacity);
      std::copy(cached.mesh.vertices.begin(),cached.mesh.vertices.end(),combinedVertices.begin()+static_cast<std::ptrdiff_t>(range.vertexOffset));
      const auto base=static_cast<std::uint32_t>(range.vertexOffset);
      range.indexOffset=combinedIndices.size();
      range.indexCapacity=paddedIndexCount(cached.mesh.indices.size());
      combinedIndices.resize(range.indexOffset+range.indexCapacity,base);
      for(std::size_t i=0;i<cached.mesh.indices.size();++i)combinedIndices[range.indexOffset+i]=base+cached.mesh.indices[i];
      if(castsNearShadow(coord)){
        range.shadowIndexOffset=shadowIndices.size();
        range.shadowIndexCapacity=range.indexCapacity;
        shadowIndices.resize(range.shadowIndexOffset+range.shadowIndexCapacity,base);
        for(std::size_t i=0;i<cached.mesh.indices.size();++i)shadowIndices[range.shadowIndexOffset+i]=base+cached.mesh.indices[i];
      }
      nextMeshRanges.emplace(coord,range);
    }
    std::string uploadError;
    if(!renderer->uploadMesh(combinedVertices,combinedIndices,uploadError)){
      std::cerr<<uploadError<<'\n';
      uploadedMeshRanges.clear();
      uploadedSectionRevisions.clear();
      return false;
    }
    if(!renderer->uploadShadowIndices(shadowIndices,uploadError)){
      std::cerr<<uploadError<<'\n';
      // The scene buffer may already use the new layout. Discard old CPU/GPU
      // range handles so a later edit cannot patch stale offsets before retry.
      uploadedMeshRanges.clear();
      uploadedSectionRevisions.clear();
      return false;
    }
    uploadedSectionRevisions.clear();
    uploadedSectionRevisions.reserve(sceneCache.size());
    for(const auto& [coord,cached]:sceneCache)if(cached.built)uploadedSectionRevisions.emplace(coord,cached.mesh.sourceRevision);
    uploadedMeshRanges=std::move(nextMeshRanges);
    combinedMeshDirty=false;
    sectionsSinceUpload=0;
    return true;
  };
  auto uploadEditedSectionRange=[&](koa::SectionCoord coord){
    const auto cachedIt=sceneCache.find(coord);
    const auto rangeIt=uploadedMeshRanges.find(coord);
    if(cachedIt==sceneCache.end()||!cachedIt->second.built||rangeIt==uploadedMeshRanges.end())return false;
    const auto& mesh=cachedIt->second.mesh;
    const auto& range=rangeIt->second;
    if(mesh.vertices.size()>range.vertexCapacity||mesh.indices.size()>range.indexCapacity)return false;
    if((range.shadowIndexCapacity>0)!=castsNearShadow(coord))return false;
    if(range.vertexOffset+range.vertexCapacity>combinedVertices.size()||
       range.indexOffset+range.indexCapacity>combinedIndices.size()||
       (range.shadowIndexCapacity>0&&range.shadowIndexOffset+range.shadowIndexCapacity>shadowIndices.size()))return false;

    std::copy(mesh.vertices.begin(),mesh.vertices.end(),combinedVertices.begin()+static_cast<std::ptrdiff_t>(range.vertexOffset));
    const auto base=static_cast<std::uint32_t>(range.vertexOffset);
    std::fill(combinedIndices.begin()+static_cast<std::ptrdiff_t>(range.indexOffset),
      combinedIndices.begin()+static_cast<std::ptrdiff_t>(range.indexOffset+range.indexCapacity),base);
    for(std::size_t i=0;i<mesh.indices.size();++i)combinedIndices[range.indexOffset+i]=base+mesh.indices[i];
    if(range.shadowIndexCapacity>0){
      std::fill(shadowIndices.begin()+static_cast<std::ptrdiff_t>(range.shadowIndexOffset),
        shadowIndices.begin()+static_cast<std::ptrdiff_t>(range.shadowIndexOffset+range.shadowIndexCapacity),base);
      for(std::size_t i=0;i<mesh.indices.size();++i)shadowIndices[range.shadowIndexOffset+i]=base+mesh.indices[i];
    }

    std::string uploadError;
    const auto vertexSpan=std::span<const koa::VoxelVertex>(combinedVertices.data()+range.vertexOffset,mesh.vertices.size());
    const auto indexSpan=std::span<const std::uint32_t>(combinedIndices.data()+range.indexOffset,range.indexCapacity);
    const auto shadowSpan=range.shadowIndexCapacity>0
      ?std::span<const std::uint32_t>(shadowIndices.data()+range.shadowIndexOffset,range.shadowIndexCapacity)
      :std::span<const std::uint32_t>{};
    if(!renderer->updateMeshRanges(range.vertexOffset,vertexSpan,range.indexOffset,indexSpan,
       range.shadowIndexOffset,shadowSpan,uploadError)){
      std::cerr<<uploadError<<'\n';
      return false;
    }
    uploadedSectionRevisions[coord]=mesh.sourceRevision;
    return true;
  };
  auto requestCloudMesh=[&](const koa::WeatherSample& sample,bool force){
    if(pendingCloudMesh)return;
    const float radius=std::clamp(static_cast<float>(sceneRadius*koa::kSectionSize+128),256.0f,384.0f);
    const double movedX=std::isfinite(requestedCloudCenterX)?player.position.x-requestedCloudCenterX:radius;
    const double movedZ=std::isfinite(requestedCloudCenterZ)?player.position.z-requestedCloudCenterZ:radius;
    const bool moved=movedX*movedX+movedZ*movedZ>=static_cast<double>(radius*0.35f)*static_cast<double>(radius*0.35f);
    const bool coverageChanged=std::abs(sample.cloudCoverage-requestedCloudCoverage)>=0.10f;
    const bool driftRefresh=skySeconds-requestedCloudTime>=60.0;
    if(!force&&activeCloudMesh&&!moved&&!coverageChanged&&!driftRefresh)return;
    koa::CloudMeshConfig config;
    config.seed=seed^0x436c6f75644b6f61ULL;
    config.centerX=player.position.x;
    config.centerZ=player.position.z;
    config.radiusMetres=radius;
    config.cellSize=appSettings.cloudQuality<=0?16.0f:(appSettings.cloudQuality==1?8.0f:6.0f);
    config.coverage=sample.cloudCoverage;
    config.animationTimeSeconds=skySeconds;
    config.generationToken=++requestedCloudToken;
    requestedCloudCenterX=config.centerX;requestedCloudCenterZ=config.centerZ;
    requestedCloudCoverage=config.coverage;requestedCloudTime=skySeconds;
    PendingCloudMesh pending;
    pending.token=config.generationToken;
    pending.future=std::async(std::launch::async,[config]{return koa::CloudMeshGenerator{}.generate(config);});
    pendingCloudMesh=std::move(pending);
  };
  auto collectCloudMesh=[&](bool wait){
    if(!pendingCloudMesh)return true;
    if(!wait&&pendingCloudMesh->future.wait_for(std::chrono::milliseconds(0))!=std::future_status::ready)return true;
    try{
      auto mesh=pendingCloudMesh->future.get();
      const auto token=pendingCloudMesh->token;
      pendingCloudMesh.reset();
      if(token!=requestedCloudToken||mesh.generationToken!=token)return true;
      std::string cloudError;
      if(!renderer->uploadCloudMesh(mesh,cloudError)){
        std::cerr<<"Cloud mesh upload failed; retaining the previous mesh: "<<cloudError<<'\n';
        return false;
      }
      activeCloudMesh=std::move(mesh);
    }catch(const std::exception& ex){
      std::cerr<<"Cloud generation failed; retaining the previous mesh: "<<ex.what()<<'\n';
      pendingCloudMesh.reset();
      return false;
    }catch(...){
      std::cerr<<"Cloud generation failed; retaining the previous mesh\n";
      pendingCloudMesh.reset();
      return false;
    }
    return true;
  };
  auto recreateRenderer=[&](bool applyWindowMode){
    if(renderer){renderer->waitIdle();renderer.reset();}
    if(applyWindowMode)setFullscreenWindow(window,appSettings.fullscreen,windowPlacement);
    int width=0,height=0;
    for(int attempt=0;attempt<120;++attempt){
      glfwPollEvents();glfwGetFramebufferSize(window,&width,&height);
      if(width>0&&height>0)break;
      glfwWaitEventsTimeout(0.01);
    }
    if(width<=0||height<=0){std::cerr<<"Window framebuffer did not become available after display mode change\n";return false;}
    renderSettings=makeRenderSettings(appSettings);
    renderer=std::make_unique<koa::VulkanRenderer>();
    std::string recreateError;
    if(!renderer->initialize(window,renderSettings,recreateError)){std::cerr<<"Renderer recreation failed: "<<recreateError<<'\n';renderer.reset();return false;}
    if(!renderer->uploadTextureArray(blockTextures,recreateError)){std::cerr<<"Texture restore failed: "<<recreateError<<'\n';renderer.reset();return false;}
    if(!combinedVertices.empty()&&!renderer->uploadMesh(combinedVertices,combinedIndices,recreateError)){std::cerr<<"Mesh restore failed: "<<recreateError<<'\n';renderer.reset();return false;}
    if(!shadowIndices.empty()&&!renderer->uploadShadowIndices(shadowIndices,recreateError)){std::cerr<<"Shadow restore failed: "<<recreateError<<'\n';renderer.reset();return false;}
    if(activeCloudMesh&&!renderer->uploadCloudMesh(*activeCloudMesh,recreateError)){std::cerr<<"Cloud restore failed: "<<recreateError<<'\n';}
    renderer->setRuntimeQuality(runtimeShadowStrength,runtimeAtmosphereStrength,runtimeWaterQuality,appSettings.proceduralPbr);
    return true;
  };
  bool runtimeFailed=false;
  refreshWantedSections(loadedCenterX,loadedCenterZ);
  launchSceneJobs(maxMeshJobs);
  const auto warmupDeadline=std::chrono::steady_clock::now()+std::chrono::milliseconds(150);
  while(std::chrono::steady_clock::now()<warmupDeadline&&!glfwWindowShouldClose(window)){
    glfwPollEvents();
    pumpSceneWork(1.4,maxMeshJobs,4);
    std::this_thread::sleep_for(std::chrono::milliseconds(1));
  }
  // Upload the accumulated warmup batch once. Re-uploading the entire growing
  // combined mesh for every completed section makes the nominal deadline moot.
  if(combinedMeshDirty&&!uploadCombinedMesh()){
    runtimeFailed=true;
    glfwSetWindowShouldClose(window,GLFW_TRUE);
  }
  requestCloudMesh(weather.sample(),true);
  MouseInput mouse;glfwSetWindowUserPointer(window,&mouse);glfwSetCursorPosCallback(window,cursorPositionCallback);glfwSetScrollCallback(window,scrollCallback);glfwSetCharCallback(window,characterCallback);
  glfwSetInputMode(window,GLFW_CURSOR,GLFW_CURSOR_NORMAL);
  if(glfwRawMouseMotionSupported())glfwSetInputMode(window,GLFW_RAW_MOUSE_MOTION,GLFW_FALSE);
  bool mouseCaptured=false,settingsOpen=false;
  int settingsRow=0;
  bool controlsPage=false,controlsCapture=false;
  std::size_t controlsActionIndex=0,controlsBindingSlot=0;
  int controlsStatus=0;
  std::optional<koa::app::InputBinding> controlsPendingConflict;
  int titleSelection=0;
  int worldSelection=0;
  bool leftWas=false,rightWas=false,middleWas=false;
  bool backspaceWas=false,rWas=false;
  auto setMouseCapture=[&](bool capture){
    mouseCaptured=capture;mouse.captured=capture;mouse.initialized=false;mouse.deltaX=mouse.deltaY=mouse.scrollY=0.0;
    glfwSetInputMode(window,GLFW_CURSOR,capture?GLFW_CURSOR_DISABLED:GLFW_CURSOR_NORMAL);
    if(glfwRawMouseMotionSupported())glfwSetInputMode(window,GLFW_RAW_MOUSE_MOTION,capture?GLFW_TRUE:GLFW_FALSE);
  };
  const std::uint64_t basePlaySeconds=std::max(activeWorld.totalPlaySeconds,restoredSession?restoredSession->playSeconds:0ULL);
  double sessionElapsedSeconds=0.0;
  double sessionSaveTimer=0.0;
  koa::DVec3 previousJournalPosition=player.position;
  std::optional<koa::PhotoRecord> pendingPhotoRecord;
  auto captureSession=[&]{
    koa::app::SessionState session;
    session.playerX=player.position.x;session.playerY=player.position.y;session.playerZ=player.position.z;
    session.yaw=player.yaw;session.pitch=player.pitch;
    session.worldTicks=worldClock.ticks();session.worldTimePaused=worldClock.paused();
    session.hotbar=hotbar.slots();session.selectedHotbarSlot=static_cast<std::uint8_t>(hotbar.selectedSlot());
    if(restoredSession){
      session.beaconSet=restoredSession->beaconSet;session.beaconX=restoredSession->beaconX;
      session.beaconY=restoredSession->beaconY;session.beaconZ=restoredSession->beaconZ;
      session.tutorialStep=restoredSession->tutorialStep;session.tutorialSkipped=restoredSession->tutorialSkipped;
      session.trackedObjectiveId=restoredSession->trackedObjectiveId;
    }
    const auto weatherState=weather.state();
    session.weatherState=static_cast<std::uint8_t>(weatherState.phase);
    session.weatherProgress=weatherState.phaseDurationSeconds>0.0
      ?std::clamp(weatherState.phaseSeconds/weatherState.phaseDurationSeconds,0.0,1.0):0.0;
    session.wetness=weatherState.wetness;
    session.playSeconds=basePlaySeconds+static_cast<std::uint64_t>(sessionElapsedSeconds);
    session.flying=movementState.flying();
    return session;
  };
  auto saveSessionAndJournal=[&]{
    koa::app::CatalogError saveError;
    const auto session=captureSession();
    bool ok=worldCatalog.saveSession(activeWorld.id,session,&saveError);
    if(!ok)std::cerr<<"Session save failed: "<<saveError.message<<'\n';
    const auto journalBytes=journal.serialize();
    if(!replaceStateFile(activeWorldDirectory/"journal.dat",journalBytes)){
      std::cerr<<"Journal save failed\n";ok=false;
    }
    activeWorld.lastPlayedUnixSeconds=unixSecondsNow();
    activeWorld.totalPlaySeconds=session.playSeconds;
    if(!worldCatalog.updateMetadata(activeWorld,&saveError)){
      std::cerr<<"World metadata save failed: "<<saveError.message<<'\n';ok=false;
    }
    return ok;
  };
  constexpr std::size_t kExplicitSaveConcurrency=8;
  constexpr int kExplicitSaveLaunchesPerFrame=4;
  constexpr unsigned kExplicitSaveMaximumFailures=3;
  constexpr auto kExplicitSaveRetryDelay=std::chrono::milliseconds(150);
  ExplicitSaveFlow explicitSave;
  auto failExplicitSave=[&](std::string message){
    explicitSave.reset();
    gameApp.fail(std::move(message),koa::app::ScreenId::Pause);
  };
  auto observeExplicitSaveResults=[&](SaveBatchResult&& result,const std::chrono::steady_clock::time_point now){
    for(const auto& coord:result.succeeded)explicitSave.regionFailures.erase(coord);
    bool retryNeeded=false;
    for(const auto& coord:result.failed){
      retryNeeded=true;
      const unsigned failures=++explicitSave.regionFailures[coord];
      std::cerr<<"Explicit save retry "<<failures<<"/"<<kExplicitSaveMaximumFailures<<" for section "
        <<coord.x<<","<<coord.y<<","<<coord.z<<'\n';
      if(failures>=kExplicitSaveMaximumFailures)return false;
    }
    if(retryNeeded)explicitSave.retryAfter=now+kExplicitSaveRetryDelay;
    return true;
  };
  auto pumpExplicitSave=[&](const std::chrono::steady_clock::time_point now){
    if(gameApp.screen()!=koa::app::ScreenId::Saving){
      if(explicitSave.active)explicitSave.reset();
      return;
    }
    if(!explicitSave.active){
      explicitSave.reset();
      explicitSave.active=true;
      explicitSave.initialDirtySections=world.dirtySections().size();
      explicitSave.retryAfter=now;
      std::cout<<"Explicit save started with "<<explicitSave.initialDirtySections<<" dirty sections\n";
    }

    if(!observeExplicitSaveResults(collectSaves(false),now)){
      failExplicitSave("World region save failed after three attempts. Your world is still open.");
      return;
    }

    auto dirtyCount=world.dirtySections().size();
    if(explicitSave.initialDirtySections==0)explicitSave.progress=0.90f;
    else{
      const auto remaining=std::min(dirtyCount,explicitSave.initialDirtySections);
      explicitSave.progress=0.90f*static_cast<float>(explicitSave.initialDirtySections-remaining)/
        static_cast<float>(explicitSave.initialDirtySections);
    }

    if(dirtyCount==0&&pendingSaves.empty()){
      explicitSave.progress=0.96f;
      if(now<explicitSave.retryAfter)return;
      if(saveSessionAndJournal()){
        std::cout<<"Explicit save completed\n";
        explicitSave.progress=1.0f;
        if(!gameApp.completeSave()){
          failExplicitSave("The saved world could not finish its menu transition.");
          return;
        }
        explicitSave.reset();
        return;
      }
      ++explicitSave.lightweightFailures;
      if(explicitSave.lightweightFailures>=kExplicitSaveMaximumFailures){
        failExplicitSave("Session, journal, or world metadata could not be saved after three attempts. Your world is still open.");
        return;
      }
      std::cerr<<"Explicit state save retry "<<explicitSave.lightweightFailures<<"/"<<kExplicitSaveMaximumFailures<<'\n';
      explicitSave.retryAfter=now+kExplicitSaveRetryDelay;
      return;
    }

    if(now<explicitSave.retryAfter||pendingSaves.size()>=kExplicitSaveConcurrency)return;
    const auto available=kExplicitSaveConcurrency-pendingSaves.size();
    const int launches=static_cast<int>(std::min<std::size_t>(available,kExplicitSaveLaunchesPerFrame));
    if(!observeExplicitSaveResults(scheduleDirtySaves(launches),now)){
      failExplicitSave("World region save could not be scheduled after three attempts. Your world is still open.");
    }
  };
  auto last=std::chrono::steady_clock::now();double titleTimer=0.0,autosave=0.0,fps=0.0,uploadTimer=0.0,maxFrameMs=0.0,heavyStreamTrickleTimer=0.0,collisionBlockedTimer=0.0;int titleFrames=0;

  while(!glfwWindowShouldClose(window)){
    glfwPollEvents();const auto now=std::chrono::steady_clock::now();const double dt=std::min(0.05,std::chrono::duration<double>(now-last).count());last=now;
    inputRouter.beginFrame();
    koa::app::ModifierMask modifiers=0;
    if(glfwGetKey(window,GLFW_KEY_LEFT_SHIFT)==GLFW_PRESS||glfwGetKey(window,GLFW_KEY_RIGHT_SHIFT)==GLFW_PRESS)modifiers|=koa::app::modifierMask(koa::app::Modifier::Shift);
    if(glfwGetKey(window,GLFW_KEY_LEFT_CONTROL)==GLFW_PRESS||glfwGetKey(window,GLFW_KEY_RIGHT_CONTROL)==GLFW_PRESS)modifiers|=koa::app::modifierMask(koa::app::Modifier::Control);
    if(glfwGetKey(window,GLFW_KEY_LEFT_ALT)==GLFW_PRESS||glfwGetKey(window,GLFW_KEY_RIGHT_ALT)==GLFW_PRESS)modifiers|=koa::app::modifierMask(koa::app::Modifier::Alt);
    if(glfwGetKey(window,GLFW_KEY_LEFT_SUPER)==GLFW_PRESS||glfwGetKey(window,GLFW_KEY_RIGHT_SUPER)==GLFW_PRESS)modifiers|=koa::app::modifierMask(koa::app::Modifier::Super);
    inputRouter.setModifiers(modifiers);
    auto routeKey=[&](koa::app::Key key,int glfwKey){inputRouter.setButton(koa::app::InputDevice::Keyboard,static_cast<std::uint16_t>(key),glfwGetKey(window,glfwKey)==GLFW_PRESS);};
    for(int key=0;key<26;++key)routeKey(
      static_cast<koa::app::Key>(static_cast<int>(koa::app::Key::A)+key),GLFW_KEY_A+key);
    for(int key=0;key<9;++key)routeKey(
      static_cast<koa::app::Key>(static_cast<int>(koa::app::Key::Num1)+key),GLFW_KEY_1+key);
    routeKey(koa::app::Key::Space,GLFW_KEY_SPACE);
    routeKey(koa::app::Key::LeftShift,GLFW_KEY_LEFT_SHIFT);routeKey(koa::app::Key::RightShift,GLFW_KEY_RIGHT_SHIFT);
    routeKey(koa::app::Key::LeftControl,GLFW_KEY_LEFT_CONTROL);routeKey(koa::app::Key::RightControl,GLFW_KEY_RIGHT_CONTROL);
    routeKey(koa::app::Key::LeftBracket,GLFW_KEY_LEFT_BRACKET);routeKey(koa::app::Key::RightBracket,GLFW_KEY_RIGHT_BRACKET);
    routeKey(koa::app::Key::Enter,GLFW_KEY_ENTER);routeKey(koa::app::Key::Escape,GLFW_KEY_ESCAPE);routeKey(koa::app::Key::Tab,GLFW_KEY_TAB);
    routeKey(koa::app::Key::ArrowUp,GLFW_KEY_UP);routeKey(koa::app::Key::ArrowDown,GLFW_KEY_DOWN);
    routeKey(koa::app::Key::ArrowLeft,GLFW_KEY_LEFT);routeKey(koa::app::Key::ArrowRight,GLFW_KEY_RIGHT);
    routeKey(koa::app::Key::F2,GLFW_KEY_F2);routeKey(koa::app::Key::F6,GLFW_KEY_F6);
    routeKey(koa::app::Key::F10,GLFW_KEY_F10);routeKey(koa::app::Key::F11,GLFW_KEY_F11);
    routeKey(koa::app::Key::Backspace,GLFW_KEY_BACKSPACE);
    inputRouter.setButton(koa::app::InputDevice::MouseButton,static_cast<std::uint16_t>(koa::app::MouseButton::Left),glfwGetMouseButton(window,GLFW_MOUSE_BUTTON_LEFT)==GLFW_PRESS);
    inputRouter.setButton(koa::app::InputDevice::MouseButton,static_cast<std::uint16_t>(koa::app::MouseButton::Right),glfwGetMouseButton(window,GLFW_MOUSE_BUTTON_RIGHT)==GLFW_PRESS);
    inputRouter.setButton(koa::app::InputDevice::MouseButton,static_cast<std::uint16_t>(koa::app::MouseButton::Middle),glfwGetMouseButton(window,GLFW_MOUSE_BUTTON_MIDDLE)==GLFW_PRESS);
    if(mouse.scrollY>0.0)inputRouter.pulse(koa::app::InputDevice::MouseWheel,static_cast<std::uint16_t>(koa::app::WheelDirection::Up));
    else if(mouse.scrollY<0.0)inputRouter.pulse(koa::app::InputDevice::MouseWheel,static_cast<std::uint16_t>(koa::app::WheelDirection::Down));
    const bool escapePressed=inputRouter.pressed(koa::app::Action::MenuBack);
    const bool settingsPressed=inputRouter.pressed(koa::app::Action::ToggleSettings);
    const bool upPressed=inputRouter.pressed(koa::app::Action::MenuUp),downPressed=inputRouter.pressed(koa::app::Action::MenuDown);
    const bool leftKeyPressed=inputRouter.pressed(koa::app::Action::MenuLeft),rightKeyPressed=inputRouter.pressed(koa::app::Action::MenuRight),enterPressed=inputRouter.pressed(koa::app::Action::MenuAccept);
    const bool altHeld=glfwGetKey(window,GLFW_KEY_LEFT_ALT)==GLFW_PRESS||glfwGetKey(window,GLFW_KEY_RIGHT_ALT)==GLFW_PRESS;
    const bool fullscreenPressed=inputRouter.pressed(koa::app::Action::ToggleFullscreen)||(enterPressed&&altHeld);
    const bool pauseTimePressed=inputRouter.pressed(koa::app::Action::PauseTime),previousTimePressed=inputRouter.pressed(koa::app::Action::StepTimeBackward),nextTimePressed=inputRouter.pressed(koa::app::Action::StepTimeForward),cycleTimePressed=inputRouter.pressed(koa::app::Action::CycleTime);
    const bool toggleFlightPressed=inputRouter.pressed(koa::app::Action::ToggleFlight);
    const bool backspaceDown=glfwGetKey(window,GLFW_KEY_BACKSPACE)==GLFW_PRESS;
    const bool rDown=glfwGetKey(window,GLFW_KEY_R)==GLFW_PRESS;
    const bool playing=gameApp.screen()==koa::app::ScreenId::Playing;
    if(playing){worldClock.update(dt);weather.update(dt);skySeconds+=dt;sessionElapsedSeconds+=dt;sessionSaveTimer+=dt;}
    maxFrameMs=std::max(maxFrameMs,dt*1000.0);
    const bool left=glfwGetMouseButton(window,GLFW_MOUSE_BUTTON_LEFT)==GLFW_PRESS;
    const bool rightClick=glfwGetMouseButton(window,GLFW_MOUSE_BUTTON_RIGHT)==GLFW_PRESS;
    const bool middle=glfwGetMouseButton(window,GLFW_MOUSE_BUTTON_MIDDLE)==GLFW_PRESS;
    bool controlsInputConsumed=false;
    if(gameApp.screen()==koa::app::ScreenId::Settings&&controlsPage&&controlsCapture){
      if(escapePressed){
        controlsCapture=false;controlsStatus=0;controlsInputConsumed=true;audio.playUi(false);
      }else if(const auto candidate=inputRouter.takeNewlyPressedBinding()){
        const auto action=kControlMenuEntries[controlsActionIndex].action;
        const auto result=inputRouter.rebind(action,controlsBindingSlot,*candidate,koa::app::ConflictPolicy::Cancel);
        controlsCapture=false;controlsInputConsumed=true;
        if(result.status==koa::app::RebindStatus::Applied){
          controlsPendingConflict.reset();controlsStatus=4;
          if(!inputRouter.saveBindings(controlsFile))std::cerr<<"Could not save controls\n";
          audio.playUi(true);
        }else if(result.status==koa::app::RebindStatus::Conflict){
          controlsPendingConflict=*candidate;controlsStatus=2;audio.playUi(false);
        }else{
          controlsPendingConflict.reset();controlsStatus=3;audio.playUi(false);
        }
      }
    }
    bool openedSettingsThisFrame=false;
    auto enterLoadedWorld=[&]{
      if(gameApp.beginWorldLoad(activeWorld.id)&&gameApp.completeWorldLoad()){
        setMouseCapture(true);audio.playUi(true);return true;
      }
      return false;
    };
    if(gameApp.screen()==koa::app::ScreenId::Title){
      if(upPressed)titleSelection=(titleSelection+4)%5;
      if(downPressed)titleSelection=(titleSelection+1)%5;
      if(enterPressed&&!altHeld){
        if(titleSelection==0)enterLoadedWorld();
        else if(titleSelection==1)gameApp.navigate(koa::app::ScreenId::WorldSelect);
        else if(titleSelection==2){openedSettingsThisFrame=gameApp.navigate(koa::app::ScreenId::Settings);}
        else if(titleSelection==3)gameApp.navigate(koa::app::ScreenId::Credits);
        else glfwSetWindowShouldClose(window,GLFW_TRUE);
        audio.playUi(true);
      }
    }else if(gameApp.screen()==koa::app::ScreenId::WorldSelect){
      const int worldCount=std::max(1,static_cast<int>(catalogSnapshot.worlds.size()));
      if(upPressed)worldSelection=(worldSelection+worldCount-1)%worldCount;
      if(downPressed)worldSelection=(worldSelection+1)%worldCount;
      if(enterPressed&&!altHeld){
        if(worldSelection==0)enterLoadedWorld();
        else std::cerr<<"Selected world will become active after returning to the title\n";
      }
      if(escapePressed)gameApp.back();
    }else if(gameApp.screen()==koa::app::ScreenId::Credits){
      if(escapePressed||enterPressed)gameApp.back();
    }else if(gameApp.screen()==koa::app::ScreenId::Pause){
      if(settingsPressed){
        openedSettingsThisFrame=gameApp.navigate(koa::app::ScreenId::Settings);
        audio.playUi(true);
      }else if(escapePressed){
        gameApp.back();audio.playUi(true);
      }else{
        if(upPressed){gameApp.selectPreviousPauseItem();audio.playUi(false);}
        if(downPressed){gameApp.selectNextPauseItem();audio.playUi(false);}
        bool activatePauseItem=enterPressed&&!altHeld;
        if(left&&!leftWas){
          int windowWidth=1,windowHeight=1,framebufferWidth=1,framebufferHeight=1;
          double cursorX=0.0,cursorY=0.0;
          glfwGetWindowSize(window,&windowWidth,&windowHeight);glfwGetFramebufferSize(window,&framebufferWidth,&framebufferHeight);glfwGetCursorPos(window,&cursorX,&cursorY);
          const float uiScale=std::clamp(static_cast<float>(framebufferHeight)/720.0f,0.75f,1.65f);
          const float canvasWidth=static_cast<float>(framebufferWidth)/uiScale,canvasHeight=static_cast<float>(framebufferHeight)/uiScale;
          const float pixelX=static_cast<float>(cursorX)*static_cast<float>(framebufferWidth)/std::max(1,windowWidth)/uiScale;
          const float pixelY=static_cast<float>(cursorY)*static_cast<float>(framebufferHeight)/std::max(1,windowHeight)/uiScale;
          const float panelHalfX=std::min(350.0f,canvasWidth*0.45f),panelHalfY=std::min(260.0f,canvasHeight*0.43f);
          const float centerX=canvasWidth*0.5f,top=canvasHeight*0.5f-panelHalfY;
          const int clickedRow=static_cast<int>(std::round((pixelY-(top+124.0f))/50.0f));
          const float clickedCenterY=top+124.0f+static_cast<float>(clickedRow)*50.0f;
          if(clickedRow>=0&&clickedRow<4&&std::abs(pixelY-clickedCenterY)<=19.0f&&
             pixelX>=centerX-panelHalfX+62.0f&&pixelX<=centerX+panelHalfX-62.0f){
            const auto target=static_cast<koa::app::PauseMenuItem>(clickedRow);
            while(gameApp.pauseMenuSelection()!=target)gameApp.selectNextPauseItem();
            activatePauseItem=true;
          }
        }
        if(activatePauseItem){
          const auto selected=gameApp.pauseMenuSelection();
          if(gameApp.confirmPauseSelection()){
            audio.playUi(true);
            openedSettingsThisFrame=selected==koa::app::PauseMenuItem::Settings;
          }
        }
      }
    }else{
      if(controlsInputConsumed){
        // A captured physical input belongs exclusively to the rebinding UI.
      }else if(settingsPressed){
        if(gameApp.screen()==koa::app::ScreenId::Settings){gameApp.back();controlsPage=false;controlsCapture=false;}
        else openedSettingsThisFrame=gameApp.navigate(koa::app::ScreenId::Settings);
        audio.playUi(true);
      }else if(escapePressed){
        if(gameApp.screen()==koa::app::ScreenId::Settings&&controlsPage){
          controlsPage=false;controlsCapture=false;controlsPendingConflict.reset();controlsStatus=0;audio.playUi(false);
        }else{
          gameApp.back();audio.playUi(true);
        }
      }
      if(gameApp.screen()==koa::app::ScreenId::Playing&&inputRouter.pressed(koa::app::Action::OpenJournal))gameApp.navigate(koa::app::ScreenId::Journal);
      else if(gameApp.screen()==koa::app::ScreenId::Journal&&inputRouter.pressed(koa::app::Action::OpenJournal))gameApp.back();
      if(gameApp.screen()==koa::app::ScreenId::Playing&&inputRouter.pressed(koa::app::Action::OpenPalette)){
        creativeInventory.applyUnlockState(creativeInventoryUnlocks(journal));
        creativeInventory.selectBlock(hotbar.selectedBlock());
        std::cout<<"Creative inventory opened: "<<creativeInventory.visibleCount()<<" visible blocks, page "
          <<(creativeInventory.page()+1)<<"/"<<creativeInventory.pageCount()<<'\n';
        gameApp.navigate(koa::app::ScreenId::Palette);
      }
      else if(gameApp.screen()==koa::app::ScreenId::Palette&&inputRouter.pressed(koa::app::Action::OpenPalette))gameApp.back();
      if(gameApp.screen()==koa::app::ScreenId::Playing&&inputRouter.pressed(koa::app::Action::EnterPhotoMode)){
        koa::PhotoModeSnapshot snapshot;
        snapshot.camera={{player.position.x,player.position.y,player.position.z},player.yaw,player.pitch,appSettings.fovDegrees,0.0f};
        snapshot.worldTicks=worldClock.ticks();snapshot.effectSeconds=skySeconds;snapshot.astronomicalPaused=worldClock.paused();
        snapshot.weatherState=static_cast<std::uint32_t>(weather.state().phase);
        if(photoMode.enter(snapshot))gameApp.navigate(koa::app::ScreenId::PhotoMode);
      }else if(gameApp.screen()==koa::app::ScreenId::PhotoMode&&inputRouter.pressed(koa::app::Action::EnterPhotoMode)){
        photoMode.leave();gameApp.back();
      }
    }
    pumpExplicitSave(now);
    if(gameApp.exitRequested())glfwSetWindowShouldClose(window,GLFW_TRUE);
    std::array<bool,koa::HotbarState::SlotCount> hotbarPressed{};
    for(std::size_t i=0;i<hotbarPressed.size();++i){
      hotbarPressed[i]=inputRouter.pressed(static_cast<koa::app::Action>(
        static_cast<int>(koa::app::Action::Hotbar1)+static_cast<int>(i)));
    }
    if(gameApp.screen()==koa::app::ScreenId::Palette){
      if(leftKeyPressed)creativeInventory.moveSelection(-1,0);
      if(rightKeyPressed)creativeInventory.moveSelection(1,0);
      if(upPressed)creativeInventory.moveSelection(0,-1);
      if(downPressed)creativeInventory.moveSelection(0,1);
      const bool inventoryLeftClick=left&&!leftWas;
      const bool inventoryRightClick=rightClick&&!rightWas;
      if(inventoryLeftClick||inventoryRightClick){
        int windowWidth=1,windowHeight=1,framebufferWidth=1,framebufferHeight=1;
        double cursorX=0.0,cursorY=0.0;
        glfwGetWindowSize(window,&windowWidth,&windowHeight);glfwGetFramebufferSize(window,&framebufferWidth,&framebufferHeight);glfwGetCursorPos(window,&cursorX,&cursorY);
        const float uiScale=std::clamp(static_cast<float>(framebufferHeight)/720.0f,0.75f,1.65f);
        const float canvasWidth=static_cast<float>(framebufferWidth)/uiScale,canvasHeight=static_cast<float>(framebufferHeight)/uiScale;
        const float pixelX=static_cast<float>(cursorX)*static_cast<float>(framebufferWidth)/std::max(1,windowWidth)/uiScale;
        const float pixelY=static_cast<float>(cursorY)*static_cast<float>(framebufferHeight)/std::max(1,windowHeight)/uiScale;
        const float panelHalfX=std::min(430.0f,canvasWidth*0.47f),panelHalfY=std::min(330.0f,canvasHeight*0.46f);
        const float centerX=canvasWidth*0.5f,top=canvasHeight*0.5f-panelHalfY;
        bool handledClick=false;
        if(inventoryLeftClick){
          const int tab=static_cast<int>(std::round((pixelX-centerX)/160.0f+1.5f));
          const float tabCenterX=centerX+(static_cast<float>(tab)-1.5f)*160.0f;
          if(tab>=0&&tab<4&&std::abs(pixelX-tabCenterX)<=72.0f&&std::abs(pixelY-(top+80.0f))<=17.0f){
            creativeInventory.setCategory(static_cast<koa::CreativeInventoryCategory>(tab));
            audio.playUi(false);handledClick=true;
          }
        }
        if(!handledClick&&inventoryRightClick&&std::abs(pixelX-centerX)<=panelHalfX-42.0f&&std::abs(pixelY-(top+120.0f))<=17.0f){
          creativeInventory.clearSearch();audio.playUi(false);handledClick=true;
        }
        if(!handledClick){
          const int column=static_cast<int>(std::round((pixelX-centerX)/54.0f))+4;
          const int row=static_cast<int>(std::round((pixelY-(top+177.0f))/53.0f));
          const float cellX=centerX+static_cast<float>(column-4)*54.0f;
          const float cellY=top+177.0f+static_cast<float>(row)*53.0f;
          if(column>=0&&column<9&&row>=0&&row<4&&std::abs(pixelX-cellX)<=23.0f&&std::abs(pixelY-cellY)<=23.0f&&
             creativeInventory.selectPageCell(static_cast<std::size_t>(column),static_cast<std::size_t>(row))){
            if(inventoryLeftClick)audio.playUi(creativeInventory.assignSelectedToCurrentSlot(hotbar));
            else audio.playUi(false);
            handledClick=true;
          }
        }
        if(!handledClick&&inventoryLeftClick){
          const int slot=static_cast<int>(std::round((pixelX-centerX)/43.0f))+4;
          const float slotX=centerX+static_cast<float>(slot-4)*43.0f;
          if(slot>=0&&slot<9&&std::abs(pixelX-slotX)<=18.5f&&std::abs(pixelY-(top+462.0f))<=18.5f){
            hotbar.selectSlot(static_cast<std::size_t>(slot));audio.playUi(false);
          }
        }
      }
      if(inputRouter.pressed(koa::app::Action::MenuNextTab)){
        const auto next=(static_cast<unsigned>(creativeInventory.category())+1u)%4u;
        creativeInventory.setCategory(static_cast<koa::CreativeInventoryCategory>(next));
        audio.playUi(false);
      }
      std::string inventorySearch(creativeInventory.search());
      bool searchChanged=false;
      if(backspaceDown&&!backspaceWas&&!inventorySearch.empty()){
        if((modifiers&koa::app::modifierMask(koa::app::Modifier::Control))!=0)inventorySearch.clear();
        else inventorySearch.pop_back();
        searchChanged=true;
      }
      for(char value:mouse.typedAscii){
        const bool accepted=(value>='a'&&value<='z')||(value>='A'&&value<='Z')||
          (value>='0'&&value<='9')||value=='_'||value=='-'||value==' ';
        if(accepted&&inventorySearch.size()<16u){inventorySearch.push_back(value);searchChanged=true;}
      }
      if(searchChanged)creativeInventory.setSearch(inventorySearch);
      if(std::abs(mouse.scrollY)>=0.5){
        if(mouse.scrollY>0.0)creativeInventory.previousPage();
        else creativeInventory.nextPage();
        mouse.scrollY=0.0;
      }
      for(std::size_t i=0;i<hotbarPressed.size();++i){
        if(hotbarPressed[i]){hotbar.selectSlot(i);audio.playUi(false);}
      }
      if(enterPressed&&!altHeld){
        audio.playUi(creativeInventory.assignSelectedToCurrentSlot(hotbar));
      }
    }else{
      mouse.typedAscii.clear();
      if(gameApp.screen()!=koa::app::ScreenId::Playing)mouse.scrollY=0.0;
    }
    mouse.typedAscii.clear();
    settingsOpen=gameApp.screen()==koa::app::ScreenId::Settings;
    const bool worldCamera=gameApp.screen()==koa::app::ScreenId::Playing||gameApp.screen()==koa::app::ScreenId::PhotoMode;
    if(mouseCaptured!=worldCamera)setMouseCapture(worldCamera);

    bool requestFullscreenChange=false,settingsChanged=false;
    if(fullscreenPressed){appSettings.fullscreen=!appSettings.fullscreen;requestFullscreenChange=true;}
    if(settingsOpen&&!openedSettingsThisFrame){
      if(!controlsInputConsumed&&inputRouter.pressed(koa::app::Action::MenuNextTab)){
        controlsPage=!controlsPage;controlsCapture=false;controlsPendingConflict.reset();controlsStatus=0;audio.playUi(false);
      }
      if(controlsPage){
        if(!controlsInputConsumed&&!controlsCapture){
          bool selectionChanged=false;
          if(leftKeyPressed){
            controlsActionIndex=(controlsActionIndex+kControlMenuEntries.size()-1)%kControlMenuEntries.size();selectionChanged=true;
          }
          if(rightKeyPressed){
            controlsActionIndex=(controlsActionIndex+1)%kControlMenuEntries.size();selectionChanged=true;
          }
          if(upPressed||downPressed){controlsBindingSlot=1-controlsBindingSlot;selectionChanged=true;}
          if(selectionChanged){controlsPendingConflict.reset();controlsStatus=0;audio.playUi(false);}

          const auto selectedAction=kControlMenuEntries[controlsActionIndex].action;
          if(backspaceDown&&!backspaceWas){
            if(inputRouter.clearBinding(selectedAction,controlsBindingSlot)){
              controlsPendingConflict.reset();controlsStatus=4;
              if(!inputRouter.saveBindings(controlsFile))std::cerr<<"Could not save controls\n";
              audio.playUi(true);
            }else{controlsStatus=3;audio.playUi(false);}
          }else if(rDown&&!rWas){
            inputRouter.resetDefaults();controlsPendingConflict.reset();controlsStatus=4;
            if(!inputRouter.saveBindings(controlsFile))std::cerr<<"Could not save controls\n";
            audio.playUi(true);
          }else if(enterPressed&&!altHeld){
            if(controlsPendingConflict){
              const auto result=inputRouter.rebind(selectedAction,controlsBindingSlot,*controlsPendingConflict,
                koa::app::ConflictPolicy::ReplaceExisting);
              controlsPendingConflict.reset();
              if(result.status==koa::app::RebindStatus::Applied){
                controlsStatus=4;if(!inputRouter.saveBindings(controlsFile))std::cerr<<"Could not save controls\n";audio.playUi(true);
              }else{controlsStatus=3;audio.playUi(false);}
            }else{
              controlsCapture=true;controlsStatus=1;audio.playUi(true);
            }
          }
        }
      }else{
        if(upPressed)settingsRow=(settingsRow+9)%10;
        if(downPressed)settingsRow=(settingsRow+1)%10;
        int adjustment=leftKeyPressed?-1:(rightKeyPressed?1:0);
        if(enterPressed&&!altHeld&&adjustment==0)adjustment=1;
        const int menuClickDirection=(left&&!leftWas)?1:((rightClick&&!rightWas)?-1:0);
        if(menuClickDirection!=0){
          int windowWidth=1,windowHeight=1,framebufferWidth=1,framebufferHeight=1;
          double cursorX=0.0,cursorY=0.0;
          glfwGetWindowSize(window,&windowWidth,&windowHeight);glfwGetFramebufferSize(window,&framebufferWidth,&framebufferHeight);glfwGetCursorPos(window,&cursorX,&cursorY);
          const float uiScale=std::clamp(static_cast<float>(framebufferHeight)/720.0f,0.75f,1.65f);
          const float canvasWidth=static_cast<float>(framebufferWidth)/uiScale,canvasHeight=static_cast<float>(framebufferHeight)/uiScale;
          const float pixelX=static_cast<float>(cursorX)*static_cast<float>(framebufferWidth)/std::max(1,windowWidth)/uiScale;
          const float pixelY=static_cast<float>(cursorY)*static_cast<float>(framebufferHeight)/std::max(1,windowHeight)/uiScale;
          const float panelHalfX=std::min(360.0f,canvasWidth*0.46f),panelHalfY=std::min(300.0f,canvasHeight*0.46f);
          const float panelCenterX=canvasWidth*0.5f,top=canvasHeight*0.5f-panelHalfY,rowStart=top+78.0f;
          const int clickedRow=static_cast<int>(std::round((pixelY-rowStart-8.0f)/38.0f));
          const float clickedCenterY=rowStart+static_cast<float>(clickedRow)*38.0f+8.0f;
          if(clickedRow>=0&&clickedRow<10&&std::abs(pixelY-clickedCenterY)<=18.0f&&pixelX>=panelCenterX-panelHalfX+24.0f&&pixelX<=panelCenterX+panelHalfX-24.0f){settingsRow=clickedRow;adjustment=menuClickDirection;}
        }
        if(adjustment!=0){
          settingsChanged=true;
          const int oldRadius=appSettings.viewRadius;
          const bool oldFullscreen=appSettings.fullscreen;
          switch(settingsRow){
            case 0:appSettings.fullscreen=!appSettings.fullscreen;break;
            case 1:applyQualityPreset(appSettings,std::clamp(appSettings.qualityPreset+adjustment,0,2));break;
            case 2:{const int index=std::clamp(viewRadiusIndex(appSettings.viewRadius)+adjustment,0,2);appSettings.viewRadius=std::array<int,3>{4,6,8}[index];break;}
            case 3:{const int index=std::clamp(fovIndex(appSettings.fovDegrees)+adjustment,0,3);appSettings.fovDegrees=std::array<float,4>{60.0f,70.0f,80.0f,90.0f}[index];break;}
            case 4:{const int index=std::clamp(sensitivityIndex(appSettings.mouseSensitivity)+adjustment,0,2);appSettings.mouseSensitivity=sensitivityFromIndex(index);break;}
            case 5:appSettings.shadowQuality=std::clamp(appSettings.shadowQuality+adjustment,0,2);break;
            case 6:appSettings.atmosphereQuality=std::clamp(appSettings.atmosphereQuality+adjustment,0,2);break;
            case 7:appSettings.waterQuality=std::clamp(appSettings.waterQuality+adjustment,0,2);break;
            case 8:appSettings.proceduralPbr=!appSettings.proceduralPbr;break;
            case 9:appSettings.adaptiveQuality=!appSettings.adaptiveQuality;break;
            default:break;
          }
          appSettings=koa::app::sanitizeSettings(appSettings);
          requestFullscreenChange=requestFullscreenChange||(oldFullscreen!=appSettings.fullscreen);
          if(oldRadius!=appSettings.viewRadius){sceneRadius=appSettings.viewRadius;fullDetailRadius=std::min(2,sceneRadius);refreshWantedSections(loadedCenterX,loadedCenterZ);}
          renderSettings=makeRenderSettings(appSettings);
          runtimeShadowStrength=shadowStrengthFor(appSettings.shadowQuality);
          runtimeAtmosphereStrength=atmosphereStrengthFor(appSettings.atmosphereQuality);
          runtimeWaterQuality=waterStrengthFor(appSettings.waterQuality);
          highSpikeWindows=severeSpikeWindows=lowFpsWindows=calmWindows=0;
          if(renderer)renderer->setRuntimeQuality(runtimeShadowStrength,runtimeAtmosphereStrength,runtimeWaterQuality,appSettings.proceduralPbr);
        }
      }
    }
    backspaceWas=backspaceDown;
    rWas=rDown;
    if(settingsChanged){
      audio.setVolumes({appSettings.masterVolume,appSettings.musicVolume,appSettings.ambientVolume,
        appSettings.sfxVolume,appSettings.uiVolume});
      audio.playUi(true);
      koa::app::saveSettings(settingsFile,appSettings);
    }
    if(requestFullscreenChange){
      koa::app::saveSettings(settingsFile,appSettings);
      if(!recreateRenderer(true)){runtimeFailed=true;glfwSetWindowShouldClose(window,GLFW_TRUE);break;}
      mouse.initialized=false;mouse.deltaX=mouse.deltaY=mouse.scrollY=0.0;
      runtimeShadowStrength=shadowStrengthFor(appSettings.shadowQuality);
      runtimeAtmosphereStrength=atmosphereStrengthFor(appSettings.atmosphereQuality);
      runtimeWaterQuality=waterStrengthFor(appSettings.waterQuality);
      renderer->setRuntimeQuality(runtimeShadowStrength,runtimeAtmosphereStrength,runtimeWaterQuality,appSettings.proceduralPbr);
      highSpikeWindows=severeSpikeWindows=lowFpsWindows=calmWindows=0;
      last=std::chrono::steady_clock::now();titleTimer=0.0;titleFrames=0;maxFrameMs=0.0;
    }

    const bool photoActive=gameApp.screen()==koa::app::ScreenId::PhotoMode&&photoMode.active();
    if(mouseCaptured){
      const double sensitivity=appSettings.mouseSensitivity;
      if(photoActive)photoMode.rotate(mouse.deltaX*sensitivity,-mouse.deltaY*sensitivity);
      else if(gameApp.screen()==koa::app::ScreenId::Playing){player.yaw+=mouse.deltaX*sensitivity;player.pitch=std::clamp(player.pitch-mouse.deltaY*sensitivity,-1.54,1.54);}
    }
    mouse.deltaX=mouse.deltaY=0;
    Player viewPlayer=player;
    if(photoActive){const auto& camera=photoMode.camera();viewPlayer.position=camera.position;viewPlayer.yaw=camera.yaw;viewPlayer.pitch=camera.pitch;}
    auto f=forward(viewPlayer);koa::DVec3 flat{f.x,0,f.z};const double flatLen=std::max(1e-6,std::sqrt(flat.x*flat.x+flat.z*flat.z));flat.x/=flatLen;flat.z/=flatLen;koa::DVec3 right{-flat.z,0,flat.x};
    if(gameApp.screen()==koa::app::ScreenId::Playing&&toggleFlightPressed){
      movementState.toggleMode();audio.playUi(true);saveSessionAndJournal();
    }
    const bool movementInputActive=mouseCaptured&&
      (gameApp.screen()==koa::app::ScreenId::Playing||photoActive);
    const bool forwardHeld=movementInputActive&&inputRouter.held(koa::app::Action::MoveForward);
    movementState.updateForwardTap(dt,forwardHeld,
      movementInputActive&&inputRouter.pressed(koa::app::Action::MoveForward));
    const bool fastMovement=movementInputActive&&
      (inputRouter.held(koa::app::Action::Boost)||movementState.fastForward());
    const double movementSpeed=photoActive||movementState.flying()
      ?(fastMovement?32.0:12.0):(fastMovement?8.5:5.5);
    const double speed=movementSpeed*dt;
    koa::DVec3 desiredDisplacement{};
    auto move=[&](koa::DVec3 v,double s){desiredDisplacement.x+=v.x*s;desiredDisplacement.y+=v.y*s;desiredDisplacement.z+=v.z*s;};
    double moveForward=0.0,moveRight=0.0,movementWorldX=0.0,movementWorldZ=0.0;
    bool horizontalMovement=false;
    if(movementInputActive){
      if(forwardHeld)moveForward+=1;
      if(inputRouter.held(koa::app::Action::MoveBackward))moveForward-=1;
      if(inputRouter.held(koa::app::Action::MoveRight))moveRight+=1;
      if(inputRouter.held(koa::app::Action::MoveLeft))moveRight-=1;
      const double moveLength=std::sqrt(moveForward*moveForward+moveRight*moveRight);
      if(moveLength>0.0){
        movementWorldX=(flat.x*moveForward+right.x*moveRight)/moveLength;
        movementWorldZ=(flat.z*moveForward+right.z*moveRight)/moveLength;
        move({movementWorldX,0.0,movementWorldZ},speed);
        horizontalMovement=true;
      }
      if(photoActive||movementState.flying()){
        if(inputRouter.held(koa::app::Action::FlyUp))desiredDisplacement.y+=speed;
        if(inputRouter.held(koa::app::Action::FlyDown))desiredDisplacement.y-=speed;
      }else{
        if(inputRouter.pressed(koa::app::Action::FlyUp))movementState.tryJump();
        movementState.applyWalkingGravity(dt);
        desiredDisplacement.y+=movementState.verticalVelocity()*dt;
      }
    }
    bool streamingBlockedByCollision=false;
    if(photoActive){
      photoMode.move(desiredDisplacement);
      const auto& camera=photoMode.camera();viewPlayer.position=camera.position;viewPlayer.yaw=camera.yaw;viewPlayer.pitch=camera.pitch;
      f=forward(viewPlayer);
    }else if(gameApp.screen()==koa::app::ScreenId::Playing){
      const double requestedVerticalDisplacement=desiredDisplacement.y;
      const auto collision=koa::movePlayerWithCollisions(player.position,desiredDisplacement,playerCollisionQuery,collisionConfig);
      player.position=collision.eyePosition;viewPlayer=player;
      movementState.resolveVerticalCollision(collision.hitY,requestedVerticalDisplacement);
      streamingBlockedByCollision=collision.touchedUnloaded;
    }
    if(gameApp.screen()==koa::app::ScreenId::Playing){
      for(std::size_t i=0;i<hotbarPressed.size();++i)if(hotbarPressed[i])hotbar.selectSlot(i);
      if(std::abs(mouse.scrollY)>=0.5){hotbar.scroll(mouse.scrollY>0.0?-1:1);mouse.scrollY=0.0;}
      if(pauseTimePressed)worldClock.togglePaused();
      if(previousTimePressed)worldClock.stepTicks(-1000.0);
      if(nextTimePressed)worldClock.stepTicks(1000.0);
      if(cycleTimePressed){constexpr std::array<double,4> times{0.0,6000.0,12000.0,18000.0};double chosen=0.0;for(double time:times)if(time>worldClock.ticks()+50.0){chosen=time;break;}worldClock.setTicks(chosen);}
    }
    bool edited=false,editedMeshReady=false;
    koa::SectionCoord editedSection{};
    const bool combinedDirtyBeforeEdit=combinedMeshDirty;
    const int sectionsSinceUploadBeforeEdit=sectionsSinceUpload;
    const auto blockSection=[](koa::IVec3 block){
      return koa::SectionCoord{koa::floorDiv(block.x,koa::kSectionSize),koa::floorDiv(block.y,koa::kSectionSize),koa::floorDiv(block.z,koa::kSectionSize)};
    };
    const auto renderRevisionCurrent=[&](koa::IVec3 block){
      const auto coord=blockSection(block);
      const auto worldRevision=world.revisionOf(coord);
      const auto uploaded=uploadedSectionRevisions.find(coord);
      return worldRevision&&uploaded!=uploadedSectionRevisions.end()&&uploaded->second==*worldRevision;
    };
    const bool pickBlockPressed=inputRouter.pressed(koa::app::Action::PickBlock);
    const bool removeBlockPressed=inputRouter.pressed(koa::app::Action::RemoveBlock);
    const bool placeBlockPressed=inputRouter.pressed(koa::app::Action::PlaceBlock);
    if(gameApp.screen()==koa::app::ScreenId::Playing&&mouseCaptured&&pickBlockPressed){
      if(auto hit=world.raycast(player.position,f,12.0,koa::RaycastMode::AnyNonAir)){
        creativeInventory.applyUnlockState(creativeInventoryUnlocks(journal));
        creativeInventory.middlePick(hit->id,hotbar);
      }
    }
    if(gameApp.screen()==koa::app::ScreenId::Playing&&mouseCaptured&&(removeBlockPressed||placeBlockPressed)){
      if(auto hit=world.raycast(player.position,f,12.0,koa::RaycastMode::AnyNonAir)){
        if(removeBlockPressed&&renderRevisionCurrent(hit->block)){
          const auto removedId=hit->id;
          edited=world.setBlock(hit->block.x,hit->block.y,hit->block.z,koa::Air);
          if(edited)audio.playBlock(blockSoundFor(removedId),false);
          if(edited){editedSection=blockSection(hit->block);editedMeshReady=rebuildEditedSectionNow(hit->block.x,hit->block.y,hit->block.z);}
        }else if(placeBlockPressed&&hit->previous!=hit->block&&renderRevisionCurrent(hit->block)&&renderRevisionCurrent(hit->previous)){
          const auto selectedBlock=hotbar.selectedBlock();
          const bool blocksPlayer=registry.get(selectedBlock).collidable&&
            koa::playerColliderOverlapsBlock(player.position,hit->previous,collisionConfig);
          edited=!blocksPlayer&&world.setBlock(hit->previous.x,hit->previous.y,hit->previous.z,selectedBlock);
          if(edited)audio.playBlock(blockSoundFor(selectedBlock),true);
          if(edited){editedSection=blockSection(hit->previous);editedMeshReady=rebuildEditedSectionNow(hit->previous.x,hit->previous.y,hit->previous.z);}
        }
      }
    }
    if(edited&&editedMeshReady){
      if(uploadEditedSectionRange(editedSection)){
        combinedMeshDirty=combinedDirtyBeforeEdit;
        sectionsSinceUpload=sectionsSinceUploadBeforeEdit;
        if(!combinedDirtyBeforeEdit)uploadTimer=0.0;
      }else{
        if(!uploadCombinedMesh()){runtimeFailed=true;glfwSetWindowShouldClose(window,GLFW_TRUE);break;}
        uploadTimer=0.0;
      }
    }
    leftWas=left;rightWas=rightClick;middleWas=middle;
    const int sx=sectionFromPosition(player.position.x),sy=sectionFromPosition(player.position.y),sz=sectionFromPosition(player.position.z);
    int desiredPrefetchX=prefetchCenterX,desiredPrefetchZ=prefetchCenterZ;
    if(horizontalMovement){
      const int lookAheadSections=(movementState.flying()&&fastMovement)?2:1;
      int leadX=static_cast<int>(std::lround(movementWorldX*lookAheadSections));
      int leadZ=static_cast<int>(std::lround(movementWorldZ*lookAheadSections));
      if(leadX==0&&leadZ==0){
        if(std::abs(movementWorldX)>=std::abs(movementWorldZ))leadX=movementWorldX>=0.0?1:-1;
        else leadZ=movementWorldZ>=0.0?1:-1;
      }
      desiredPrefetchX=sx+leadX;
      desiredPrefetchZ=sz+leadZ;
      prefetchHoldSeconds=0.35;
    }else{
      prefetchHoldSeconds=std::max(0.0,prefetchHoldSeconds-dt);
      if(prefetchHoldSeconds<=0.0){desiredPrefetchX=sx;desiredPrefetchZ=sz;}
    }
    const bool centerChanged=sx!=loadedCenterX||sz!=loadedCenterZ;
    const bool verticalCenterChanged=sy!=loadedCenterY;
    const bool predictionChanged=desiredPrefetchX!=prefetchCenterX||desiredPrefetchZ!=prefetchCenterZ;
    if(centerChanged){loadedCenterX=sx;loadedCenterZ=sz;}
    if(verticalCenterChanged)loadedCenterY=sy;
    if(predictionChanged){prefetchCenterX=desiredPrefetchX;prefetchCenterZ=desiredPrefetchZ;}
    if(centerChanged||verticalCenterChanged||predictionChanged)refreshWantedSections(loadedCenterX,loadedCenterZ);
    const auto backlog=rebuildQueue.size()+meshJobs.size();
    const bool frameVeryHeavy=dt>0.023;
    const bool frameStable=dt<0.017;
    heavyStreamTrickleTimer+=dt;
    if(streamingBlockedByCollision)collisionBlockedTimer+=dt;
    else collisionBlockedTimer=0.0;
    int meshJobsThisFrame=0;
    if(frameVeryHeavy){
      if(streamingBlockedByCollision||heavyStreamTrickleTimer>=0.15){meshJobsThisFrame=1;heavyStreamTrickleTimer=0.0;}
    }else{
      meshJobsThisFrame=(backlog>160&&frameStable)?3:((backlog>48&&frameStable)?2:1);
      heavyStreamTrickleTimer=0.0;
    }
    const int processedThisFrame=pumpSceneWork(meshJobsThisFrame>=3?3.0:(meshJobsThisFrame==2?2.0:1.0),meshJobsThisFrame,frameVeryHeavy?1:3);
    uploadTimer+=dt;
    const bool uploadOnLightFrame=!frameVeryHeavy&&
      (processedThisFrame==0||(processedThisFrame<=1&&dt<(streamingBlockedByCollision?0.023:0.017)));
    // Under sustained load, only a collision safety stop may force an upload
    // onto a heavy frame. This bounded escape hatch prevents a permanent wall
    // without adding ordinary predictive uploads to already slow frames.
    const bool emergencyUnblockUpload=frameVeryHeavy&&streamingBlockedByCollision&&processedThisFrame==0&&collisionBlockedTimer>=0.20;
    const bool predictiveStreaming=prefetchCenterX!=loadedCenterX||prefetchCenterZ!=loadedCenterZ;
    const int uploadBatchSize=streamingBlockedByCollision?16:(predictiveStreaming?32:64);
    const double uploadDeadline=streamingBlockedByCollision?0.20:(predictiveStreaming?0.45:0.65);
    const bool shouldUploadMesh=combinedMeshDirty&&(uploadOnLightFrame||emergencyUnblockUpload)&&
      ((rebuildQueue.empty()&&meshJobs.empty())||sectionsSinceUpload>=uploadBatchSize||uploadTimer>uploadDeadline||emergencyUnblockUpload);
    if(shouldUploadMesh){
      if(!uploadCombinedMesh()){runtimeFailed=true;glfwSetWindowShouldClose(window,GLFW_TRUE);break;}
      uploadTimer=0.0;
    }
    if(gameApp.screen()==koa::app::ScreenId::Playing){
      const double dx=player.position.x-previousJournalPosition.x;
      const double dy=player.position.y-previousJournalPosition.y;
      const double dz=player.position.z-previousJournalPosition.z;
      journal.addTravelDistance(std::sqrt(dx*dx+dy*dy+dz*dz));
      previousJournalPosition=player.position;
      journal.discoverBiome(terrainProfile->biomeAt(static_cast<int>(std::floor(player.position.x)),static_cast<int>(std::floor(player.position.z))));
      if(landmarkManifest){
        const auto discoveries=discoveryTracker.update(*landmarkManifest,journal,player.position,dt,[&](koa::SectionCoord coord){
          const auto revision=world.revisionOf(coord);
          const auto uploaded=uploadedSectionRevisions.find(coord);
          return revision&&uploaded!=uploadedSectionRevisions.end()&&uploaded->second==*revision;
        });
        for(const auto& id:discoveries){
          const auto found=std::find_if(landmarkManifest->landmarks.begin(),landmarkManifest->landmarks.end(),[&](const auto& landmark){return landmark.id==id;});
          if(found!=landmarkManifest->landmarks.end()&&journal.discoverLandmark(found->id,found->kind))audio.playUi(true);
        }
      }
      const auto challengeUpdate=koa::ChallengeEngine::evaluate(journal);
      if(!challengeUpdate.unlocked.empty())creativeInventory.applyUnlockState(creativeInventoryUnlocks(journal));
    }else previousJournalPosition=player.position;
    int fbw=1,fbh=1;
    glfwGetFramebufferSize(window,&fbw,&fbh);
    if(fbw<=0||fbh<=0){glfwWaitEventsTimeout(0.05);continue;}
    if(renderer&&renderer->surfaceNeedsRefresh()){
      if(!recreateRenderer(false)){runtimeFailed=true;glfwSetWindowShouldClose(window,GLFW_TRUE);break;}
      mouse.initialized=false;mouse.deltaX=mouse.deltaY=mouse.scrollY=0.0;
      highSpikeWindows=severeSpikeWindows=lowFpsWindows=calmWindows=0;
      last=std::chrono::steady_clock::now();titleTimer=0.0;titleFrames=0;maxFrameMs=0.0;
      glfwGetFramebufferSize(window,&fbw,&fbh);
    }
    const auto weatherSample=weather.sample();
    requestCloudMesh(weatherSample,false);
    collectCloudMesh(false);
    auto atmosphere=koa::atmosphereStateFor(weatherSample,appSettings.atmosphereQuality,appSettings.reduceGlare);
    atmosphere.cloud[2]=activeCloudMesh?activeCloudMesh->effectiveCellSize:(appSettings.cloudQuality<=0?16.0f:8.0f);
    atmosphere.post[0]=photoActive?photoMode.camera().exposureEv:0.0f;
    atmosphere.post[2]=photoActive?1.0f:0.0f;
    atmosphere.post[3]=activeCloudMesh?static_cast<float>(activeCloudMesh->completedDriftMetres):0.0f;
    renderer->setAtmosphereState(atmosphere);
    audio.setPaused(gameApp.screen()!=koa::app::ScreenId::Playing&&gameApp.screen()!=koa::app::ScreenId::PhotoMode);
    audio.setWeather(weatherSample.precipitation,weatherSample.cloudCoverage);
    const float aspect=static_cast<float>(fbw)/std::max(1,fbh);
    const float cameraFov=photoActive?photoMode.camera().fovDegrees:appSettings.fovDegrees;
    const double renderTicks=photoActive?photoMode.previewTicks():worldClock.ticks();
    const auto basis=cameraBasis(viewPlayer);
    const float tanHalfFov=std::tan(cameraFov*3.14159265f/360.0f);
    const auto sun=worldSunDirectionFromTicks(renderTicks);
    const float sunlight=worldDaylightFromTicks(renderTicks);
    renderer->setViewProjection(cameraMatrix(viewPlayer,aspect,cameraFov),lightMatrix(viewPlayer.position,sun),{static_cast<float>(viewPlayer.position.x),static_cast<float>(viewPlayer.position.y),static_cast<float>(viewPlayer.position.z)});
    renderer->setCameraBasis(
      {static_cast<float>(basis.right.x*tanHalfFov*aspect),static_cast<float>(basis.right.y*tanHalfFov*aspect),static_cast<float>(basis.right.z*tanHalfFov*aspect)},
      {static_cast<float>(basis.up.x*tanHalfFov),static_cast<float>(basis.up.y*tanHalfFov),static_cast<float>(basis.up.z*tanHalfFov)},
      {static_cast<float>(basis.forward.x),static_cast<float>(basis.forward.y),static_cast<float>(basis.forward.z)}
    );
    renderer->setSunDirection({static_cast<float>(sun.x),static_cast<float>(sun.y),static_cast<float>(sun.z)},static_cast<float>(std::fmod(skySeconds,100000.0)));
    float overlayMode=0.0f;
    switch(gameApp.screen()){
      case koa::app::ScreenId::Settings:overlayMode=1.0f;break;
      case koa::app::ScreenId::Title:overlayMode=2.0f;break;
      case koa::app::ScreenId::WorldSelect:overlayMode=3.0f;break;
      case koa::app::ScreenId::Pause:overlayMode=4.0f;break;
      case koa::app::ScreenId::Journal:overlayMode=5.0f;break;
      case koa::app::ScreenId::Palette:overlayMode=6.0f;break;
      case koa::app::ScreenId::PhotoMode:overlayMode=7.0f;break;
      case koa::app::ScreenId::Credits:overlayMode=8.0f;break;
      case koa::app::ScreenId::Loading:overlayMode=9.0f;break;
      case koa::app::ScreenId::Saving:overlayMode=10.0f;break;
      case koa::app::ScreenId::Error:overlayMode=11.0f;break;
      default:break;
    }
    const int overlaySelection=gameApp.screen()==koa::app::ScreenId::Settings?settingsRow:
      (gameApp.screen()==koa::app::ScreenId::Title?titleSelection:
      (gameApp.screen()==koa::app::ScreenId::Pause?static_cast<int>(gameApp.pauseMenuSelection()):worldSelection));
    koa::OverlayState overlay;
    overlay.header={overlayMode,static_cast<float>(overlaySelection),static_cast<float>(hotbar.selectedSlot()),appSettings.fullscreen?1.0f:0.0f};
    overlay.graphics={static_cast<float>(appSettings.qualityPreset),static_cast<float>(viewRadiusIndex(appSettings.viewRadius)),static_cast<float>(fovIndex(appSettings.fovDegrees)),static_cast<float>(appSettings.shadowQuality)};
    overlay.effects={static_cast<float>(appSettings.atmosphereQuality),static_cast<float>(appSettings.waterQuality),appSettings.proceduralPbr?1.0f:0.0f,appSettings.adaptiveQuality?1.0f:0.0f};
    overlay.gameplay={static_cast<float>(sensitivityIndex(appSettings.mouseSensitivity)),worldClock.paused()?1.0f:0.0f,
      gameApp.screen()==koa::app::ScreenId::Saving?explicitSave.progress:(movementState.flying()?1.0f:0.0f),static_cast<float>(std::fmod(skySeconds,1000.0))};
    const auto& slots=hotbar.slots();
    overlay.hotbar0={static_cast<float>(slots[0]),static_cast<float>(slots[1]),static_cast<float>(slots[2]),static_cast<float>(slots[3])};
    overlay.hotbar1={static_cast<float>(slots[4]),static_cast<float>(slots[5]),static_cast<float>(slots[6]),static_cast<float>(slots[7])};
    overlay.hotbar2={static_cast<float>(slots[8]),0.0f,0.0f,0.0f};
    for(auto& items:overlay.inventoryItems)items.fill(-100.0f);
    overlay.inventoryMeta={0.0f,0.0f,fastMovement?1.0f:0.0f,0.0f};
    if(gameApp.screen()==koa::app::ScreenId::Settings&&controlsPage){
      overlay.inventoryMeta={1.0f,static_cast<float>(controlsBindingSlot),controlsCapture?1.0f:0.0f,static_cast<float>(controlsStatus)};
      const auto& control=kControlMenuEntries[controlsActionIndex];
      packInventoryText(control.name,overlay.inventorySearch,true);
      const auto visibleBinding=controlsPendingConflict?controlsPendingConflict:inputRouter.binding(control.action,controlsBindingSlot);
      packInventoryText(controlBindingDisplay(visibleBinding),overlay.inventoryName,true);
    }else if(gameApp.screen()==koa::app::ScreenId::Palette){
      const auto pageItems=creativeInventory.pageEntryIndices();
      const auto selectedCell=creativeInventory.selectedPageCell().value_or(0);
      const auto* selectedEntry=creativeInventory.selectedEntry();
      overlay.inventoryMeta={static_cast<float>(creativeInventory.category()),static_cast<float>(selectedCell),
        static_cast<float>(pageItems.size()),static_cast<float>(creativeInventory.page())};
      overlay.inventoryPage={static_cast<float>(creativeInventory.pageCount()),static_cast<float>(creativeInventory.search().size()),
        selectedEntry&&selectedEntry->unlocked?1.0f:0.0f,static_cast<float>(hotbar.selectedSlot())};
      for(std::size_t cell=0;cell<pageItems.size()&&cell<36u;++cell){
        const auto* entry=creativeInventory.pageEntry(cell);
        if(!entry)continue;
        const float encoded=entry->unlocked?static_cast<float>(entry->block):-static_cast<float>(entry->block+1u);
        overlay.inventoryItems[cell/4][cell%4]=encoded;
      }
      packInventoryText(creativeInventory.search(),overlay.inventorySearch);
      if(selectedEntry)packInventoryText(selectedEntry->name,overlay.inventoryName,true);
    }
    renderer->setOverlayState(overlay);
    if(inputRouter.pressed(koa::app::Action::CapturePhoto)&&
       (gameApp.screen()==koa::app::ScreenId::Playing||photoActive)&&
       journal.photos().size()<koa::kMaximumJournalPhotos){
      const auto milliseconds=static_cast<std::uint64_t>(std::chrono::duration_cast<std::chrono::milliseconds>(
        std::chrono::system_clock::now().time_since_epoch()).count());
      const auto capturePath=koa::PhotoModeController::makeCapturePath(activeWorldDirectory/"photos",milliseconds);
      std::string captureError;
      const bool requestTwoTimes=(modifiers&koa::app::modifierMask(koa::app::Modifier::Shift))!=0;
      if(renderer->requestScreenshot({capturePath,requestTwoTimes},captureError)){
        koa::PhotoRecord record;
        record.relativePath=capturePath.lexically_relative(activeWorldDirectory).generic_string();
        record.position=viewPlayer.position;record.worldTicks=renderTicks;
        record.biome=terrainProfile->biomeAt(static_cast<int>(std::floor(viewPlayer.position.x)),static_cast<int>(std::floor(viewPlayer.position.z)));
        record.distanceFromHome=std::sqrt((viewPlayer.position.x-spawn.position.x)*(viewPlayer.position.x-spawn.position.x)+
          (viewPlayer.position.z-spawn.position.z)*(viewPlayer.position.z-spawn.position.z));
        if(restoredSession&&restoredSession->beaconSet){
          const double dx=viewPlayer.position.x-restoredSession->beaconX,dz=viewPlayer.position.z-restoredSession->beaconZ;
          record.nearBeacon=dx*dx+dz*dz<=32.0*32.0;
        }
        if(landmarkManifest){
          double nearest=28.0*28.0;
          for(const auto& landmark:landmarkManifest->landmarks){
            const double dx=viewPlayer.position.x-landmark.anchor.x,dz=viewPlayer.position.z-landmark.anchor.z;
            if(dx*dx+dz*dz<=nearest){nearest=dx*dx+dz*dz;record.landmarkId=landmark.id;}
          }
        }
        pendingPhotoRecord=std::move(record);
        saveSessionAndJournal();
      }else std::cerr<<"Screenshot request failed: "<<captureError<<'\n';
    }
    if(!renderer->drawFrame(sunlight)){
      std::cerr<<"Vulkan frame submission or presentation failed\n";
      runtimeFailed=true;
      break;
    }
    if(pendingPhotoRecord){
      const auto screenshot=renderer->screenshotResult();
      if(screenshot.status==koa::ScreenshotStatus::Saved){
        journal.recordPhoto(std::move(*pendingPhotoRecord));pendingPhotoRecord.reset();
        const auto challengeUpdate=koa::ChallengeEngine::evaluate(journal);
        if(!challengeUpdate.unlocked.empty())creativeInventory.applyUnlockState(creativeInventoryUnlocks(journal));
        saveSessionAndJournal();audio.playUi(true);
      }else if(screenshot.status==koa::ScreenshotStatus::Failed){
        std::cerr<<"Screenshot failed: "<<screenshot.error<<'\n';pendingPhotoRecord.reset();
      }
    }
    audio.update(dt);
    titleTimer+=dt;++titleFrames;autosave+=dt;
    if(titleTimer>1.0){
      unloadDistantWorldSections(64);
      fps=static_cast<double>(titleFrames)/std::max(0.001,titleTimer);
      if(appSettings.adaptiveQuality)tuneRuntimeQuality(fps,maxFrameMs,!rebuildQueue.empty()||!meshJobs.empty()||streamedThisWindow>0||combinedMeshDirty||sectionsSinceUpload>0);
      else{runtimeShadowStrength=shadowStrengthFor(appSettings.shadowQuality);runtimeAtmosphereStrength=atmosphereStrengthFor(appSettings.atmosphereQuality);runtimeWaterQuality=waterStrengthFor(appSettings.waterQuality);renderer->setRuntimeQuality(runtimeShadowStrength,runtimeAtmosphereStrength,runtimeWaterQuality,appSettings.proceduralPbr);}
      std::string title;
      if(gameApp.screen()==koa::app::ScreenId::Saving){
        title="KoaVoxel | Saving "+std::to_string(static_cast<int>(std::round(explicitSave.progress*100.0f)))+
          "% | pending "+std::to_string(pendingSaves.size());
      }else{
        title="KoaVoxel Creative | "+renderer->deviceName()+
          " | "+std::to_string(static_cast<int>(fps))+" fps"+
          " | stream "+std::to_string(static_cast<int>(rebuildQueue.size()+meshJobs.size()))+
          " built "+std::to_string(streamedThisWindow)+
          " | world "+std::to_string(world.loadedSectionCount())+
          " | spike "+std::to_string(static_cast<int>(maxFrameMs))+"ms"+
          " | sh "+std::to_string(static_cast<int>(runtimeShadowStrength*100.0f))+
          " | sun "+std::to_string(static_cast<int>(worldClock.ticks()))+
          " | RT "+(renderer->rayTracingAvailable()?"available":"fallback")+
          " | xyz "+std::to_string(static_cast<int>(player.position.x))+
          " "+std::to_string(static_cast<int>(player.position.y))+
          " "+std::to_string(static_cast<int>(player.position.z));
      }
      glfwSetWindowTitle(window,title.c_str());
      titleTimer=0;titleFrames=0;streamedThisWindow=0;maxFrameMs=0.0;
    }
    if(gameApp.screen()!=koa::app::ScreenId::Saving)collectSaves(false);
    if(autosave>8.0){autosave=0;if(gameApp.screen()!=koa::app::ScreenId::Saving)scheduleDirtySaves(8);}
    if(gameApp.screen()==koa::app::ScreenId::Pause&&escapePressed){saveSessionAndJournal();sessionSaveTimer=0.0;}
    if(sessionSaveTimer>=15.0){saveSessionAndJournal();sessionSaveTimer=0.0;}
  }
  collectCloudMesh(true);
  for(auto& job:meshJobs)if(job.future.valid())job.future.wait();
  for(int pass=0;pass<8;++pass){
    scheduleDirtySaves(64);
    if(pendingSaves.empty()){
      if(world.dirtySections().empty())break;
      continue;
    }
    collectSaves(true);
    if(world.dirtySections().empty())break;
  }
  saveSessionAndJournal();
  koa::app::saveSettings(settingsFile,appSettings);
  if(renderer){
    renderer->waitIdle();
    renderer.reset();
  }
  glfwDestroyWindow(window);
  glfwTerminate();
  return runtimeFailed?4:0;
}

std::filesystem::path logPath(){
  const char* localAppData=std::getenv("LOCALAPPDATA");
  const std::filesystem::path base=localAppData?std::filesystem::path(localAppData):std::filesystem::temp_directory_path();
  return base/"KoaVoxel"/"logs"/"latest.log";
}

int guardedRun() {
  std::ofstream logFile;
  std::streambuf* oldCout=nullptr;
  std::streambuf* oldCerr=nullptr;
  try{
    const auto path=logPath();
    std::filesystem::create_directories(path.parent_path());
    logFile.open(path,std::ios::out|std::ios::trunc);
    if(logFile){
      oldCout=std::cout.rdbuf(logFile.rdbuf());
      oldCerr=std::cerr.rdbuf(logFile.rdbuf());
      std::cout<<"KoaVoxel log started at "<<path.string()<<'\n';
    }
  }catch(...){
  }
  try {
    const int result=runGame();
    if(logFile)logFile<<"KoaVoxel exited with code "<<result<<'\n';
    if(oldCout)std::cout.rdbuf(oldCout);
    if(oldCerr)std::cerr.rdbuf(oldCerr);
    return result;
  } catch (const std::exception& ex) {
    std::cerr<<"Fatal error: "<<ex.what()<<'\n';
  } catch (...) {
    std::cerr<<"Fatal error: unknown exception\n";
  }
  glfwTerminate();
  if(oldCout)std::cout.rdbuf(oldCout);
  if(oldCerr)std::cerr.rdbuf(oldCerr);
  return 1;
}

#ifdef _WIN32
int WINAPI WinMain(HINSTANCE,HINSTANCE,LPSTR,int) {
  return guardedRun();
}
#else
int main() {
  return guardedRun();
}
#endif
