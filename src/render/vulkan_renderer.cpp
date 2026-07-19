#include "koa/render/vulkan_renderer.hpp"
#include <volk.h>
#include <GLFW/glfw3.h>
#include <algorithm>
#include <array>
#include <cmath>
#include <cstring>
#include <limits>
#include <optional>
#include <set>
#include <vector>
#include <fstream>
#include <functional>
#include <cstddef>
#include <filesystem>

namespace koa {

static_assert(sizeof(CloudVertex)==sizeof(VoxelVertex));
static_assert(offsetof(CloudVertex,x)==offsetof(VoxelVertex,x));
static_assert(offsetof(CloudVertex,nx)==offsetof(VoxelVertex,nx));
static_assert(offsetof(CloudVertex,u)==offsetof(VoxelVertex,u));
static_assert(offsetof(CloudVertex,material)==offsetof(VoxelVertex,texture));

struct VulkanRenderer::Impl {
  GLFWwindow* window{};
  VkInstance instance{};
  VkSurfaceKHR surface{};
  VkPhysicalDevice physical{};
  VkDevice device{};
  VkQueue graphicsQueue{};
  VkQueue presentQueue{};
  std::uint32_t graphicsFamily{}, presentFamily{};
  VkSwapchainKHR swapchain{};
  VkFormat format{};
  VkExtent2D extent{};
  std::vector<VkImage> images;
  std::vector<VkImageView> imageViews;
  std::vector<VkCommandBuffer> commands;
  VkCommandPool commandPool{};
  static constexpr std::size_t frames=1;
  std::array<VkSemaphore,frames> acquired{};
  std::array<VkSemaphore,frames> rendered{};
  std::array<VkFence,frames> fences{};
  std::size_t frame{};
  VkImage depthImage{};
  VkDeviceMemory depthMemory{};
  VkImageView depthView{};
  VkSampler depthSampler{};
  static constexpr std::uint32_t shadowSize=1024;
  bool shadowsRequested{true};
  bool realtimeShadows{true};
  bool proceduralPbr{true};
  VkImage shadowImage{};
  VkDeviceMemory shadowMemory{};
  VkImageView shadowView{};
  VkSampler shadowSampler{};
  VkFormat sceneFormat{VK_FORMAT_R16G16B16A16_SFLOAT};
  VkImage sceneImage{};
  VkDeviceMemory sceneMemory{};
  VkImageView sceneView{};
  VkSampler sceneSampler{};
  VkImage shaftImage{};
  VkDeviceMemory shaftMemory{};
  VkImageView shaftView{};
  VkSampler shaftSampler{};
  VkExtent2D shaftExtent{};
  // The shaft target survives across frames, unlike the transient command
  // buffer. Track its layout so a second frame never claims it is undefined.
  VkImageLayout shaftLayout{VK_IMAGE_LAYOUT_UNDEFINED};
  VkDescriptorSetLayout descriptorSetLayout{};
  VkDescriptorPool descriptorPool{};
  VkDescriptorSet textureSet{};
  VkBuffer overlayBuffer{};
  VkDeviceMemory overlayMemory{};
  void* overlayMapped{};
  OverlayState overlay{};
  VkBuffer atmosphereBuffer{};
  VkDeviceMemory atmosphereMemory{};
  void* atmosphereMapped{};
  AtmosphereState atmosphere{};
  VkImage textureImage{};
  VkDeviceMemory textureMemory{};
  VkImageView textureView{};
  VkSampler textureSampler{};
  VkPipelineLayout pipelineLayout{};
  VkPipeline pipeline{};
  VkPipeline shadowPipeline{};
  VkPipeline skyPipeline{};
  VkPipeline shaftPipeline{};
  VkPipeline finalPipeline{};
  VkBuffer vertexBuffer{};
  VkDeviceMemory vertexMemory{};
  VkBuffer indexBuffer{};
  VkDeviceMemory indexMemory{};
  VkDeviceSize vertexCapacityBytes{};
  VkDeviceSize indexCapacityBytes{};
  std::uint32_t indexCount{};
  VkBuffer shadowIndexBuffer{};
  VkDeviceMemory shadowIndexMemory{};
  VkDeviceSize shadowIndexCapacityBytes{};
  std::uint32_t shadowIndexCount{};
  VkBuffer cloudVertexBuffer{};
  VkDeviceMemory cloudVertexMemory{};
  VkBuffer cloudIndexBuffer{};
  VkDeviceMemory cloudIndexMemory{};
  VkDeviceSize cloudVertexCapacityBytes{};
  VkDeviceSize cloudIndexCapacityBytes{};
  std::uint32_t cloudIndexCount{};
  ScreenshotService screenshotService;
  std::optional<ScreenshotRequest> queuedScreenshot;
  std::optional<ScreenshotRequest> copiedScreenshot;
  ScreenshotResult screenshotState{};
  VkBuffer screenshotBuffer{};
  VkDeviceMemory screenshotMemory{};
  VkDeviceSize screenshotCapacityBytes{};
  std::uint32_t screenshotWidth{};
  std::uint32_t screenshotHeight{};
  ScreenshotPixelOrder screenshotPixelOrder{ScreenshotPixelOrder::Bgra8};
  bool screenshotTransferSupported{};
  bool screenshotCopyInFlight{};
  struct Push {
    std::array<float,16> viewProjection{};
    std::array<float,16> lightViewProjection{};
    std::array<float,4> cameraAndLight{0,0,0,1};
    std::array<float,4> renderParams{1,1,1,1};
    std::array<float,4> sunDirection{-0.36f,0.84f,0.25f,1.0f};
    std::array<float,4> sunPosition{0.0f,1000.0f,0.0f,1.0f};
    std::array<float,4> cameraRight{1,0,0,0};
    std::array<float,4> cameraUp{0,1,0,0};
    std::array<float,4> cameraForward{0,0,-1,0};
  } push;
  static_assert(sizeof(Push)==240);
  bool rt{};
  bool surfaceOutOfDate{};
  std::string gpu{"Unavailable"};

  void cleanup() {
    if(device) vkDeviceWaitIdle(device);
    screenshotService.wait();
    if(device) {
      if(screenshotBuffer) vkDestroyBuffer(device,screenshotBuffer,nullptr);
      if(screenshotMemory) vkFreeMemory(device,screenshotMemory,nullptr);
      if(vertexBuffer) vkDestroyBuffer(device,vertexBuffer,nullptr);
      if(vertexMemory) vkFreeMemory(device,vertexMemory,nullptr);
      if(indexBuffer) vkDestroyBuffer(device,indexBuffer,nullptr);
      if(indexMemory) vkFreeMemory(device,indexMemory,nullptr);
      if(shadowIndexBuffer) vkDestroyBuffer(device,shadowIndexBuffer,nullptr);
      if(shadowIndexMemory) vkFreeMemory(device,shadowIndexMemory,nullptr);
      if(cloudVertexBuffer) vkDestroyBuffer(device,cloudVertexBuffer,nullptr);
      if(cloudVertexMemory) vkFreeMemory(device,cloudVertexMemory,nullptr);
      if(cloudIndexBuffer) vkDestroyBuffer(device,cloudIndexBuffer,nullptr);
      if(cloudIndexMemory) vkFreeMemory(device,cloudIndexMemory,nullptr);
      if(overlayMapped&&overlayMemory) vkUnmapMemory(device,overlayMemory);
      if(overlayBuffer) vkDestroyBuffer(device,overlayBuffer,nullptr);
      if(overlayMemory) vkFreeMemory(device,overlayMemory,nullptr);
      if(atmosphereMapped&&atmosphereMemory) vkUnmapMemory(device,atmosphereMemory);
      if(atmosphereBuffer) vkDestroyBuffer(device,atmosphereBuffer,nullptr);
      if(atmosphereMemory) vkFreeMemory(device,atmosphereMemory,nullptr);
      if(textureSampler) vkDestroySampler(device,textureSampler,nullptr);
      if(textureView) vkDestroyImageView(device,textureView,nullptr);
      if(textureImage) vkDestroyImage(device,textureImage,nullptr);
      if(textureMemory) vkFreeMemory(device,textureMemory,nullptr);
      if(shadowSampler) vkDestroySampler(device,shadowSampler,nullptr);
      if(shadowView) vkDestroyImageView(device,shadowView,nullptr);
      if(shadowImage) vkDestroyImage(device,shadowImage,nullptr);
      if(shadowMemory) vkFreeMemory(device,shadowMemory,nullptr);
      if(sceneSampler) vkDestroySampler(device,sceneSampler,nullptr);
      if(sceneView) vkDestroyImageView(device,sceneView,nullptr);
      if(sceneImage) vkDestroyImage(device,sceneImage,nullptr);
      if(sceneMemory) vkFreeMemory(device,sceneMemory,nullptr);
      if(shaftSampler) vkDestroySampler(device,shaftSampler,nullptr);
      if(shaftView) vkDestroyImageView(device,shaftView,nullptr);
      if(shaftImage) vkDestroyImage(device,shaftImage,nullptr);
      if(shaftMemory) vkFreeMemory(device,shaftMemory,nullptr);
      if(finalPipeline) vkDestroyPipeline(device,finalPipeline,nullptr);
      if(shaftPipeline) vkDestroyPipeline(device,shaftPipeline,nullptr);
      if(skyPipeline) vkDestroyPipeline(device,skyPipeline,nullptr);
      if(shadowPipeline) vkDestroyPipeline(device,shadowPipeline,nullptr);
      if(pipeline) vkDestroyPipeline(device,pipeline,nullptr);
      if(pipelineLayout) vkDestroyPipelineLayout(device,pipelineLayout,nullptr);
      if(descriptorPool) vkDestroyDescriptorPool(device,descriptorPool,nullptr);
      if(descriptorSetLayout) vkDestroyDescriptorSetLayout(device,descriptorSetLayout,nullptr);
      if(depthSampler) vkDestroySampler(device,depthSampler,nullptr);
      if(depthView) vkDestroyImageView(device,depthView,nullptr);
      if(depthImage) vkDestroyImage(device,depthImage,nullptr);
      if(depthMemory) vkFreeMemory(device,depthMemory,nullptr);
      for(auto v:imageViews) if(v) vkDestroyImageView(device,v,nullptr);
      for(auto f:fences) if(f) vkDestroyFence(device,f,nullptr);
      for(auto s:rendered) if(s) vkDestroySemaphore(device,s,nullptr);
      for(auto s:acquired) if(s) vkDestroySemaphore(device,s,nullptr);
      if(commandPool) vkDestroyCommandPool(device,commandPool,nullptr);
      if(swapchain) vkDestroySwapchainKHR(device,swapchain,nullptr);
      vkDestroyDevice(device,nullptr);
    }
    if(surface&&instance) vkDestroySurfaceKHR(instance,surface,nullptr);
    if(instance) vkDestroyInstance(instance,nullptr);
  }

  std::uint32_t memoryType(std::uint32_t bits,VkMemoryPropertyFlags flags) const {
    VkPhysicalDeviceMemoryProperties props{};vkGetPhysicalDeviceMemoryProperties(physical,&props);
    for(std::uint32_t i=0;i<props.memoryTypeCount;++i)if((bits&(1u<<i))&&(props.memoryTypes[i].propertyFlags&flags)==flags)return i;
    return UINT32_MAX;
  }

  bool submitImmediate(const std::function<void(VkCommandBuffer)>& record) {
    VkCommandBufferAllocateInfo ai{VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO};
    ai.commandPool=commandPool;ai.level=VK_COMMAND_BUFFER_LEVEL_PRIMARY;ai.commandBufferCount=1;
    VkCommandBuffer cmd{};
    if(vkAllocateCommandBuffers(device,&ai,&cmd)!=VK_SUCCESS)return false;
    VkCommandBufferBeginInfo bi{VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
    bi.flags=VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT;
    if(vkBeginCommandBuffer(cmd,&bi)!=VK_SUCCESS)return false;
    record(cmd);
    if(vkEndCommandBuffer(cmd)!=VK_SUCCESS)return false;
    VkSubmitInfo si{VK_STRUCTURE_TYPE_SUBMIT_INFO};si.commandBufferCount=1;si.pCommandBuffers=&cmd;
    const bool ok=vkQueueSubmit(graphicsQueue,1,&si,VK_NULL_HANDLE)==VK_SUCCESS&&vkQueueWaitIdle(graphicsQueue)==VK_SUCCESS;
    vkFreeCommandBuffers(device,commandPool,1,&cmd);
    return ok;
  }
};

VulkanRenderer::VulkanRenderer():impl_(std::make_unique<Impl>()){}
VulkanRenderer::~VulkanRenderer(){impl_->cleanup();}

namespace {

std::optional<ScreenshotPixelOrder> screenshotOrderFor(VkFormat format) {
  switch (format) {
    case VK_FORMAT_B8G8R8A8_SRGB:
    case VK_FORMAT_B8G8R8A8_UNORM:
      return ScreenshotPixelOrder::Bgra8;
    case VK_FORMAT_R8G8B8A8_SRGB:
    case VK_FORMAT_R8G8B8A8_UNORM:
      return ScreenshotPixelOrder::Rgba8;
    default:
      return std::nullopt;
  }
}

} // namespace

bool VulkanRenderer::initialize(GLFWwindow* window,const RenderSettings& settings,std::string& error) {
  impl_->window=window;
  RenderSettings effective=settings;
  switch(effective.preset){
    case GraphicsPreset::Performance75:
      effective.shadowQuality=std::min(effective.shadowQuality,1);
      effective.targetFrameMs=13.3f;
      effective.atmosphereStrength=std::min(effective.atmosphereStrength,0.86f);
      effective.waterQuality=std::min(effective.waterQuality,0.82f);
      break;
    case GraphicsPreset::Cinematic45:
      effective.shadowQuality=std::max(effective.shadowQuality,2);
      effective.targetFrameMs=22.2f;
      effective.atmosphereStrength=std::max(effective.atmosphereStrength,1.18f);
      effective.waterQuality=std::max(effective.waterQuality,1.12f);
      break;
    case GraphicsPreset::Balanced60:
    default:
      break;
  }
  impl_->proceduralPbr=effective.proceduralPbr;
  impl_->shadowsRequested=effective.realtimeShadows&&effective.shadowQuality>0;
  impl_->realtimeShadows=impl_->shadowsRequested;
  impl_->push.renderParams={
    impl_->shadowsRequested?1.0f:0.0f,
    std::clamp(effective.atmosphereStrength,0.0f,1.5f),
    std::clamp(effective.waterQuality,0.0f,1.5f),
    impl_->proceduralPbr?1.0f:0.0f
  };
  if(volkInitialize()!=VK_SUCCESS){error="Vulkan loader initialization failed";return false;}
  std::uint32_t extCount=0; const char** glfwExt=glfwGetRequiredInstanceExtensions(&extCount);
  if(!glfwExt){error="GLFW did not provide Vulkan extensions";return false;}
  std::vector<const char*> extensions(glfwExt,glfwExt+extCount);
  VkApplicationInfo app{VK_STRUCTURE_TYPE_APPLICATION_INFO}; app.pApplicationName="KoaVoxel"; app.applicationVersion=VK_MAKE_VERSION(0,1,0); app.pEngineName="Koa Engine"; app.apiVersion=VK_API_VERSION_1_3;
  VkInstanceCreateInfo ici{VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO}; ici.pApplicationInfo=&app; ici.enabledExtensionCount=static_cast<std::uint32_t>(extensions.size()); ici.ppEnabledExtensionNames=extensions.data();
  if(vkCreateInstance(&ici,nullptr,&impl_->instance)!=VK_SUCCESS){error="vkCreateInstance failed";return false;}
  volkLoadInstance(impl_->instance);
  if(glfwCreateWindowSurface(impl_->instance,window,nullptr,&impl_->surface)!=VK_SUCCESS){error="Window surface creation failed";return false;}

  std::uint32_t gpuCount=0; vkEnumeratePhysicalDevices(impl_->instance,&gpuCount,nullptr);
  std::vector<VkPhysicalDevice> gpus(gpuCount); vkEnumeratePhysicalDevices(impl_->instance,&gpuCount,gpus.data());
  int best=-1;
  for(auto gpu:gpus){
    VkPhysicalDeviceProperties props{}; vkGetPhysicalDeviceProperties(gpu,&props);
    std::uint32_t qc=0; vkGetPhysicalDeviceQueueFamilyProperties(gpu,&qc,nullptr); std::vector<VkQueueFamilyProperties> qs(qc); vkGetPhysicalDeviceQueueFamilyProperties(gpu,&qc,qs.data());
    std::optional<std::uint32_t> gf,pf;
    for(std::uint32_t i=0;i<qc;++i){if(qs[i].queueFlags&VK_QUEUE_GRAPHICS_BIT)gf=i;VkBool32 supported=false;vkGetPhysicalDeviceSurfaceSupportKHR(gpu,i,impl_->surface,&supported);if(supported)pf=i;}
    std::uint32_t ec=0;vkEnumerateDeviceExtensionProperties(gpu,nullptr,&ec,nullptr);std::vector<VkExtensionProperties> eps(ec);vkEnumerateDeviceExtensionProperties(gpu,nullptr,&ec,eps.data());
    bool swap=false;for(const auto& e:eps)if(std::strcmp(e.extensionName,VK_KHR_SWAPCHAIN_EXTENSION_NAME)==0)swap=true;
    const int score=(props.deviceType==VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU?1000:0)+static_cast<int>(props.limits.maxImageDimension2D);
    if(gf&&pf&&swap&&score>best){best=score;impl_->physical=gpu;impl_->graphicsFamily=*gf;impl_->presentFamily=*pf;impl_->gpu=props.deviceName;}
  }
  if(!impl_->physical){error="No Vulkan 1.3 swapchain-capable GPU found";return false;}

  std::uint32_t ec=0;vkEnumerateDeviceExtensionProperties(impl_->physical,nullptr,&ec,nullptr);std::vector<VkExtensionProperties> eps(ec);vkEnumerateDeviceExtensionProperties(impl_->physical,nullptr,&ec,eps.data());
  auto has=[&](const char* name){return std::any_of(eps.begin(),eps.end(),[&](const auto& e){return std::strcmp(e.extensionName,name)==0;});};
  impl_->rt=effective.rayTracing&&has(VK_KHR_ACCELERATION_STRUCTURE_EXTENSION_NAME)&&has(VK_KHR_RAY_TRACING_PIPELINE_EXTENSION_NAME)&&has(VK_KHR_DEFERRED_HOST_OPERATIONS_EXTENSION_NAME);
  impl_->shadowsRequested=effective.realtimeShadows&&effective.shadowQuality>0;
  impl_->realtimeShadows=impl_->shadowsRequested&&impl_->push.renderParams[0]>0.05f;
  std::vector<const char*> devExt{VK_KHR_SWAPCHAIN_EXTENSION_NAME};
  if(impl_->rt){devExt.push_back(VK_KHR_ACCELERATION_STRUCTURE_EXTENSION_NAME);devExt.push_back(VK_KHR_RAY_TRACING_PIPELINE_EXTENSION_NAME);devExt.push_back(VK_KHR_DEFERRED_HOST_OPERATIONS_EXTENSION_NAME);}
  const float priority=1.0f; std::vector<VkDeviceQueueCreateInfo> qcis; std::set<std::uint32_t> families{impl_->graphicsFamily,impl_->presentFamily};
  for(auto family:families){VkDeviceQueueCreateInfo q{VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO};q.queueFamilyIndex=family;q.queueCount=1;q.pQueuePriorities=&priority;qcis.push_back(q);}
  VkPhysicalDeviceVulkan13Features f13{VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES};f13.synchronization2=VK_TRUE;f13.dynamicRendering=VK_TRUE;
  VkPhysicalDeviceBufferDeviceAddressFeatures bda{VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_BUFFER_DEVICE_ADDRESS_FEATURES};
  VkPhysicalDeviceAccelerationStructureFeaturesKHR asf{VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ACCELERATION_STRUCTURE_FEATURES_KHR};
  VkPhysicalDeviceRayTracingPipelineFeaturesKHR rtf{VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_RAY_TRACING_PIPELINE_FEATURES_KHR};
  if(impl_->rt){f13.pNext=&bda;bda.bufferDeviceAddress=VK_TRUE;bda.pNext=&asf;asf.accelerationStructure=VK_TRUE;asf.pNext=&rtf;rtf.rayTracingPipeline=VK_TRUE;}
  VkDeviceCreateInfo dci{VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO};dci.pNext=&f13;dci.queueCreateInfoCount=static_cast<std::uint32_t>(qcis.size());dci.pQueueCreateInfos=qcis.data();dci.enabledExtensionCount=static_cast<std::uint32_t>(devExt.size());dci.ppEnabledExtensionNames=devExt.data();
  if(vkCreateDevice(impl_->physical,&dci,nullptr,&impl_->device)!=VK_SUCCESS){error="vkCreateDevice failed";return false;}
  volkLoadDevice(impl_->device);vkGetDeviceQueue(impl_->device,impl_->graphicsFamily,0,&impl_->graphicsQueue);vkGetDeviceQueue(impl_->device,impl_->presentFamily,0,&impl_->presentQueue);

  VkSurfaceCapabilitiesKHR caps{};vkGetPhysicalDeviceSurfaceCapabilitiesKHR(impl_->physical,impl_->surface,&caps);
  std::uint32_t fc=0;vkGetPhysicalDeviceSurfaceFormatsKHR(impl_->physical,impl_->surface,&fc,nullptr);std::vector<VkSurfaceFormatKHR> formats(fc);vkGetPhysicalDeviceSurfaceFormatsKHR(impl_->physical,impl_->surface,&fc,formats.data());
  auto selected=formats.front();for(auto f:formats)if(f.format==VK_FORMAT_B8G8R8A8_SRGB){selected=f;break;}impl_->format=selected.format;
  const auto screenshotOrder=screenshotOrderFor(impl_->format);
  impl_->screenshotTransferSupported=
    screenshotOrder.has_value()&&
    (caps.supportedUsageFlags&VK_IMAGE_USAGE_TRANSFER_SRC_BIT)!=0;
  if(screenshotOrder)impl_->screenshotPixelOrder=*screenshotOrder;
  VkFormatProperties sceneProps{};vkGetPhysicalDeviceFormatProperties(impl_->physical,impl_->sceneFormat,&sceneProps);
  const auto sceneRequired=VK_FORMAT_FEATURE_COLOR_ATTACHMENT_BIT|VK_FORMAT_FEATURE_SAMPLED_IMAGE_BIT;
  if((sceneProps.optimalTilingFeatures&sceneRequired)!=sceneRequired)impl_->sceneFormat=impl_->format;
  int width=0,height=0;glfwGetFramebufferSize(window,&width,&height);impl_->extent=caps.currentExtent.width!=UINT32_MAX?caps.currentExtent:VkExtent2D{static_cast<std::uint32_t>(width),static_cast<std::uint32_t>(height)};
  std::uint32_t imageCount=std::clamp(caps.minImageCount+1,caps.minImageCount,caps.maxImageCount?caps.maxImageCount:UINT32_MAX);
  VkSwapchainCreateInfoKHR sci{VK_STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR};sci.surface=impl_->surface;sci.minImageCount=imageCount;sci.imageFormat=selected.format;sci.imageColorSpace=selected.colorSpace;sci.imageExtent=impl_->extent;sci.imageArrayLayers=1;sci.imageUsage=VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT|VK_IMAGE_USAGE_TRANSFER_DST_BIT;
  if(impl_->screenshotTransferSupported)sci.imageUsage|=VK_IMAGE_USAGE_TRANSFER_SRC_BIT;
  const std::array<std::uint32_t,2> qfi{impl_->graphicsFamily,impl_->presentFamily};if(impl_->graphicsFamily!=impl_->presentFamily){sci.imageSharingMode=VK_SHARING_MODE_CONCURRENT;sci.queueFamilyIndexCount=2;sci.pQueueFamilyIndices=qfi.data();}else sci.imageSharingMode=VK_SHARING_MODE_EXCLUSIVE;
  sci.preTransform=caps.currentTransform;sci.compositeAlpha=VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR;sci.presentMode=VK_PRESENT_MODE_FIFO_KHR;sci.clipped=VK_TRUE;
  if(vkCreateSwapchainKHR(impl_->device,&sci,nullptr,&impl_->swapchain)!=VK_SUCCESS){error="Swapchain creation failed";return false;}
  vkGetSwapchainImagesKHR(impl_->device,impl_->swapchain,&imageCount,nullptr);impl_->images.resize(imageCount);vkGetSwapchainImagesKHR(impl_->device,impl_->swapchain,&imageCount,impl_->images.data());
  impl_->imageViews.resize(imageCount);
  for(std::uint32_t i=0;i<imageCount;++i){VkImageViewCreateInfo vi{VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO};vi.image=impl_->images[i];vi.viewType=VK_IMAGE_VIEW_TYPE_2D;vi.format=impl_->format;vi.subresourceRange={VK_IMAGE_ASPECT_COLOR_BIT,0,1,0,1};if(vkCreateImageView(impl_->device,&vi,nullptr,&impl_->imageViews[i])!=VK_SUCCESS){error="Swapchain image view creation failed";return false;}}

  VkImageCreateInfo di{VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO};di.imageType=VK_IMAGE_TYPE_2D;di.format=VK_FORMAT_D32_SFLOAT;di.extent={impl_->extent.width,impl_->extent.height,1};di.mipLevels=1;di.arrayLayers=1;di.samples=VK_SAMPLE_COUNT_1_BIT;di.tiling=VK_IMAGE_TILING_OPTIMAL;di.usage=VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT|VK_IMAGE_USAGE_SAMPLED_BIT;di.initialLayout=VK_IMAGE_LAYOUT_UNDEFINED;
  if(vkCreateImage(impl_->device,&di,nullptr,&impl_->depthImage)!=VK_SUCCESS){error="Depth image creation failed";return false;}VkMemoryRequirements dmr{};vkGetImageMemoryRequirements(impl_->device,impl_->depthImage,&dmr);VkMemoryAllocateInfo dma{VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO};dma.allocationSize=dmr.size;dma.memoryTypeIndex=impl_->memoryType(dmr.memoryTypeBits,VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT);if(dma.memoryTypeIndex==UINT32_MAX||vkAllocateMemory(impl_->device,&dma,nullptr,&impl_->depthMemory)!=VK_SUCCESS){error="Depth memory allocation failed";return false;}vkBindImageMemory(impl_->device,impl_->depthImage,impl_->depthMemory,0);VkImageViewCreateInfo dvi{VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO};dvi.image=impl_->depthImage;dvi.viewType=VK_IMAGE_VIEW_TYPE_2D;dvi.format=VK_FORMAT_D32_SFLOAT;dvi.subresourceRange={VK_IMAGE_ASPECT_DEPTH_BIT,0,1,0,1};if(vkCreateImageView(impl_->device,&dvi,nullptr,&impl_->depthView)!=VK_SUCCESS){error="Depth view creation failed";return false;}VkSamplerCreateInfo dsi{VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO};dsi.magFilter=VK_FILTER_NEAREST;dsi.minFilter=VK_FILTER_NEAREST;dsi.mipmapMode=VK_SAMPLER_MIPMAP_MODE_NEAREST;dsi.addressModeU=VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE;dsi.addressModeV=VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE;dsi.addressModeW=VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE;dsi.maxLod=0.0f;if(vkCreateSampler(impl_->device,&dsi,nullptr,&impl_->depthSampler)!=VK_SUCCESS){error="Depth sampler creation failed";return false;}
  VkImageCreateInfo siImg{VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO};siImg.imageType=VK_IMAGE_TYPE_2D;siImg.format=VK_FORMAT_D32_SFLOAT;siImg.extent={Impl::shadowSize,Impl::shadowSize,1};siImg.mipLevels=1;siImg.arrayLayers=1;siImg.samples=VK_SAMPLE_COUNT_1_BIT;siImg.tiling=VK_IMAGE_TILING_OPTIMAL;siImg.usage=VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT|VK_IMAGE_USAGE_SAMPLED_BIT;siImg.initialLayout=VK_IMAGE_LAYOUT_UNDEFINED;
  if(vkCreateImage(impl_->device,&siImg,nullptr,&impl_->shadowImage)!=VK_SUCCESS){error="Shadow image creation failed";return false;}VkMemoryRequirements smr{};vkGetImageMemoryRequirements(impl_->device,impl_->shadowImage,&smr);VkMemoryAllocateInfo sma{VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO};sma.allocationSize=smr.size;sma.memoryTypeIndex=impl_->memoryType(smr.memoryTypeBits,VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT);if(sma.memoryTypeIndex==UINT32_MAX||vkAllocateMemory(impl_->device,&sma,nullptr,&impl_->shadowMemory)!=VK_SUCCESS){error="Shadow memory allocation failed";return false;}vkBindImageMemory(impl_->device,impl_->shadowImage,impl_->shadowMemory,0);VkImageViewCreateInfo svi{VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO};svi.image=impl_->shadowImage;svi.viewType=VK_IMAGE_VIEW_TYPE_2D;svi.format=VK_FORMAT_D32_SFLOAT;svi.subresourceRange={VK_IMAGE_ASPECT_DEPTH_BIT,0,1,0,1};if(vkCreateImageView(impl_->device,&svi,nullptr,&impl_->shadowView)!=VK_SUCCESS){error="Shadow view creation failed";return false;}VkSamplerCreateInfo ssi{VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO};ssi.magFilter=VK_FILTER_LINEAR;ssi.minFilter=VK_FILTER_LINEAR;ssi.mipmapMode=VK_SAMPLER_MIPMAP_MODE_NEAREST;ssi.addressModeU=VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER;ssi.addressModeV=VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER;ssi.addressModeW=VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER;ssi.borderColor=VK_BORDER_COLOR_FLOAT_OPAQUE_WHITE;ssi.maxLod=0.0f;if(vkCreateSampler(impl_->device,&ssi,nullptr,&impl_->shadowSampler)!=VK_SUCCESS){error="Shadow sampler creation failed";return false;}
  VkImageCreateInfo sceneImg{VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO};sceneImg.imageType=VK_IMAGE_TYPE_2D;sceneImg.format=impl_->sceneFormat;sceneImg.extent={impl_->extent.width,impl_->extent.height,1};sceneImg.mipLevels=1;sceneImg.arrayLayers=1;sceneImg.samples=VK_SAMPLE_COUNT_1_BIT;sceneImg.tiling=VK_IMAGE_TILING_OPTIMAL;sceneImg.usage=VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT|VK_IMAGE_USAGE_SAMPLED_BIT;sceneImg.initialLayout=VK_IMAGE_LAYOUT_UNDEFINED;
  if(vkCreateImage(impl_->device,&sceneImg,nullptr,&impl_->sceneImage)!=VK_SUCCESS){error="Scene color image creation failed";return false;}VkMemoryRequirements cmr{};vkGetImageMemoryRequirements(impl_->device,impl_->sceneImage,&cmr);VkMemoryAllocateInfo cma{VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO};cma.allocationSize=cmr.size;cma.memoryTypeIndex=impl_->memoryType(cmr.memoryTypeBits,VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT);if(cma.memoryTypeIndex==UINT32_MAX||vkAllocateMemory(impl_->device,&cma,nullptr,&impl_->sceneMemory)!=VK_SUCCESS){error="Scene color memory allocation failed";return false;}vkBindImageMemory(impl_->device,impl_->sceneImage,impl_->sceneMemory,0);VkImageViewCreateInfo cvi{VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO};cvi.image=impl_->sceneImage;cvi.viewType=VK_IMAGE_VIEW_TYPE_2D;cvi.format=impl_->sceneFormat;cvi.subresourceRange={VK_IMAGE_ASPECT_COLOR_BIT,0,1,0,1};if(vkCreateImageView(impl_->device,&cvi,nullptr,&impl_->sceneView)!=VK_SUCCESS){error="Scene color view creation failed";return false;}VkSamplerCreateInfo csi{VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO};csi.magFilter=VK_FILTER_LINEAR;csi.minFilter=VK_FILTER_LINEAR;csi.mipmapMode=VK_SAMPLER_MIPMAP_MODE_NEAREST;csi.addressModeU=VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE;csi.addressModeV=VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE;csi.addressModeW=VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE;csi.maxLod=0.0f;if(vkCreateSampler(impl_->device,&csi,nullptr,&impl_->sceneSampler)!=VK_SUCCESS){error="Scene color sampler creation failed";return false;}

  // Sun shafts are optional. A failure here leaves a valid renderer with the
  // final shader bound to the scene image and the shaft intensity forced to
  // zero; it must never make the game fail to start.
  impl_->shaftExtent={
    std::max(1u,impl_->extent.width/2u),
    std::max(1u,impl_->extent.height/2u)};
  auto createOptionalShaftTarget=[&](){
    VkImageCreateInfo imageInfo{VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO};
    imageInfo.imageType=VK_IMAGE_TYPE_2D;
    imageInfo.format=impl_->sceneFormat;
    imageInfo.extent={impl_->shaftExtent.width,impl_->shaftExtent.height,1};
    imageInfo.mipLevels=1;
    imageInfo.arrayLayers=1;
    imageInfo.samples=VK_SAMPLE_COUNT_1_BIT;
    imageInfo.tiling=VK_IMAGE_TILING_OPTIMAL;
    imageInfo.usage=VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT|VK_IMAGE_USAGE_SAMPLED_BIT;
    imageInfo.initialLayout=VK_IMAGE_LAYOUT_UNDEFINED;
    if(vkCreateImage(impl_->device,&imageInfo,nullptr,&impl_->shaftImage)!=VK_SUCCESS)return false;
    VkMemoryRequirements requirements{};
    vkGetImageMemoryRequirements(impl_->device,impl_->shaftImage,&requirements);
    VkMemoryAllocateInfo allocation{VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO};
    allocation.allocationSize=requirements.size;
    allocation.memoryTypeIndex=impl_->memoryType(requirements.memoryTypeBits,VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT);
    if(allocation.memoryTypeIndex==UINT32_MAX||vkAllocateMemory(impl_->device,&allocation,nullptr,&impl_->shaftMemory)!=VK_SUCCESS){
      vkDestroyImage(impl_->device,impl_->shaftImage,nullptr);impl_->shaftImage=VK_NULL_HANDLE;return false;
    }
    if(vkBindImageMemory(impl_->device,impl_->shaftImage,impl_->shaftMemory,0)!=VK_SUCCESS){
      vkDestroyImage(impl_->device,impl_->shaftImage,nullptr);vkFreeMemory(impl_->device,impl_->shaftMemory,nullptr);
      impl_->shaftImage=VK_NULL_HANDLE;impl_->shaftMemory=VK_NULL_HANDLE;return false;
    }
    VkImageViewCreateInfo viewInfo{VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO};
    viewInfo.image=impl_->shaftImage;viewInfo.viewType=VK_IMAGE_VIEW_TYPE_2D;viewInfo.format=impl_->sceneFormat;
    viewInfo.subresourceRange={VK_IMAGE_ASPECT_COLOR_BIT,0,1,0,1};
    if(vkCreateImageView(impl_->device,&viewInfo,nullptr,&impl_->shaftView)!=VK_SUCCESS){
      vkDestroyImage(impl_->device,impl_->shaftImage,nullptr);vkFreeMemory(impl_->device,impl_->shaftMemory,nullptr);
      impl_->shaftImage=VK_NULL_HANDLE;impl_->shaftMemory=VK_NULL_HANDLE;return false;
    }
    VkSamplerCreateInfo samplerInfo=csi;
    if(vkCreateSampler(impl_->device,&samplerInfo,nullptr,&impl_->shaftSampler)!=VK_SUCCESS){
      vkDestroyImageView(impl_->device,impl_->shaftView,nullptr);vkDestroyImage(impl_->device,impl_->shaftImage,nullptr);vkFreeMemory(impl_->device,impl_->shaftMemory,nullptr);
      impl_->shaftView=VK_NULL_HANDLE;impl_->shaftImage=VK_NULL_HANDLE;impl_->shaftMemory=VK_NULL_HANDLE;return false;
    }
    return true;
  };
  (void)createOptionalShaftTarget();

  auto shaderModule=[&](const char* filename)->VkShaderModule{const auto path=std::filesystem::u8path(std::string(KOA_SHADER_DIR)+"/"+filename);std::ifstream in(path,std::ios::binary|std::ios::ate);if(!in)return VK_NULL_HANDLE;const auto size=in.tellg();std::vector<std::uint32_t> code(static_cast<std::size_t>(size)/4);in.seekg(0);in.read(reinterpret_cast<char*>(code.data()),size);VkShaderModuleCreateInfo sm{VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO};sm.codeSize=code.size()*4;sm.pCode=code.data();VkShaderModule module{};return vkCreateShaderModule(impl_->device,&sm,nullptr,&module)==VK_SUCCESS?module:VK_NULL_HANDLE;};
  VkShaderModule vert=shaderModule("voxel.vert.spv"),frag=shaderModule("voxel.frag.spv"),skyVert=shaderModule("sky.vert.spv"),skyFrag=shaderModule("sky.frag.spv"),finalFrag=shaderModule("final.frag.spv"),shaftFrag=shaderModule("sun_shafts.frag.spv");if(!vert||!frag||!skyVert||!skyFrag||!finalFrag){error="Compiled render shaders could not be loaded";return false;}
  std::array<VkDescriptorSetLayoutBinding,7> setBindings{};
  for(std::uint32_t i=0;i<4;++i){
    setBindings[i].binding=i;
    setBindings[i].descriptorType=VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER;
    setBindings[i].descriptorCount=1;
    setBindings[i].stageFlags=VK_SHADER_STAGE_FRAGMENT_BIT;
  }
  setBindings[4].binding=4;
  setBindings[4].descriptorType=VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER;
  setBindings[4].descriptorCount=1;
  setBindings[4].stageFlags=VK_SHADER_STAGE_FRAGMENT_BIT;
  setBindings[5].binding=5;
  setBindings[5].descriptorType=VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER;
  setBindings[5].descriptorCount=1;
  setBindings[5].stageFlags=VK_SHADER_STAGE_VERTEX_BIT|VK_SHADER_STAGE_FRAGMENT_BIT;
  setBindings[6].binding=6;
  setBindings[6].descriptorType=VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER;
  setBindings[6].descriptorCount=1;
  setBindings[6].stageFlags=VK_SHADER_STAGE_FRAGMENT_BIT;
  VkDescriptorSetLayoutCreateInfo dsli{VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO};
  dsli.bindingCount=static_cast<std::uint32_t>(setBindings.size());dsli.pBindings=setBindings.data();
  if(vkCreateDescriptorSetLayout(impl_->device,&dsli,nullptr,&impl_->descriptorSetLayout)!=VK_SUCCESS){error="Texture descriptor layout creation failed";return false;}
  std::array<VkDescriptorPoolSize,2> poolSizes{{
    {VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER,5},
    {VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER,2}
  }};
  VkDescriptorPoolCreateInfo dpi{VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO};dpi.maxSets=1;dpi.poolSizeCount=static_cast<std::uint32_t>(poolSizes.size());dpi.pPoolSizes=poolSizes.data();
  if(vkCreateDescriptorPool(impl_->device,&dpi,nullptr,&impl_->descriptorPool)!=VK_SUCCESS){error="Texture descriptor pool creation failed";return false;}
  VkDescriptorSetAllocateInfo dsai{VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO};dsai.descriptorPool=impl_->descriptorPool;dsai.descriptorSetCount=1;dsai.pSetLayouts=&impl_->descriptorSetLayout;if(vkAllocateDescriptorSets(impl_->device,&dsai,&impl_->textureSet)!=VK_SUCCESS){error="Texture descriptor allocation failed";return false;}
  VkBufferCreateInfo obi{VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO};obi.size=sizeof(OverlayState);obi.usage=VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT;obi.sharingMode=VK_SHARING_MODE_EXCLUSIVE;
  if(vkCreateBuffer(impl_->device,&obi,nullptr,&impl_->overlayBuffer)!=VK_SUCCESS){error="Overlay uniform buffer creation failed";return false;}
  VkMemoryRequirements omr{};vkGetBufferMemoryRequirements(impl_->device,impl_->overlayBuffer,&omr);
  VkMemoryAllocateInfo oma{VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO};oma.allocationSize=omr.size;oma.memoryTypeIndex=impl_->memoryType(omr.memoryTypeBits,VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT|VK_MEMORY_PROPERTY_HOST_COHERENT_BIT);
  if(oma.memoryTypeIndex==UINT32_MAX||vkAllocateMemory(impl_->device,&oma,nullptr,&impl_->overlayMemory)!=VK_SUCCESS){error="Overlay uniform memory allocation failed";return false;}
  if(vkBindBufferMemory(impl_->device,impl_->overlayBuffer,impl_->overlayMemory,0)!=VK_SUCCESS||vkMapMemory(impl_->device,impl_->overlayMemory,0,sizeof(OverlayState),0,&impl_->overlayMapped)!=VK_SUCCESS){error="Overlay uniform mapping failed";return false;}
  std::memcpy(impl_->overlayMapped,&impl_->overlay,sizeof(OverlayState));

  VkBufferCreateInfo abi{VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO};abi.size=sizeof(AtmosphereState);abi.usage=VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT;abi.sharingMode=VK_SHARING_MODE_EXCLUSIVE;
  if(vkCreateBuffer(impl_->device,&abi,nullptr,&impl_->atmosphereBuffer)!=VK_SUCCESS){error="Atmosphere uniform buffer creation failed";return false;}
  VkMemoryRequirements amr{};vkGetBufferMemoryRequirements(impl_->device,impl_->atmosphereBuffer,&amr);
  VkMemoryAllocateInfo ama{VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO};ama.allocationSize=amr.size;ama.memoryTypeIndex=impl_->memoryType(amr.memoryTypeBits,VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT|VK_MEMORY_PROPERTY_HOST_COHERENT_BIT);
  if(ama.memoryTypeIndex==UINT32_MAX||vkAllocateMemory(impl_->device,&ama,nullptr,&impl_->atmosphereMemory)!=VK_SUCCESS){error="Atmosphere uniform memory allocation failed";return false;}
  if(vkBindBufferMemory(impl_->device,impl_->atmosphereBuffer,impl_->atmosphereMemory,0)!=VK_SUCCESS||vkMapMemory(impl_->device,impl_->atmosphereMemory,0,sizeof(AtmosphereState),0,&impl_->atmosphereMapped)!=VK_SUCCESS){error="Atmosphere uniform mapping failed";return false;}
  std::memcpy(impl_->atmosphereMapped,&impl_->atmosphere,sizeof(AtmosphereState));

  VkDescriptorImageInfo shadowInfo{impl_->shadowSampler,impl_->shadowView,VK_IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL};
  VkDescriptorImageInfo sceneInfo{impl_->sceneSampler,impl_->sceneView,VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL};
  VkDescriptorImageInfo depthInfo{impl_->depthSampler,impl_->depthView,VK_IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL};
  VkDescriptorImageInfo shaftInfo{
    impl_->shaftSampler?impl_->shaftSampler:impl_->sceneSampler,
    impl_->shaftView?impl_->shaftView:impl_->sceneView,
    VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL};
  VkDescriptorBufferInfo overlayInfo{impl_->overlayBuffer,0,sizeof(OverlayState)};
  VkDescriptorBufferInfo atmosphereInfo{impl_->atmosphereBuffer,0,sizeof(AtmosphereState)};
  std::array<VkWriteDescriptorSet,6> baseWrites{};
  for(auto& write:baseWrites)write={VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET};
  baseWrites[0].dstSet=impl_->textureSet;baseWrites[0].dstBinding=1;baseWrites[0].descriptorCount=1;baseWrites[0].descriptorType=VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER;baseWrites[0].pImageInfo=&shadowInfo;
  baseWrites[1].dstSet=impl_->textureSet;baseWrites[1].dstBinding=2;baseWrites[1].descriptorCount=1;baseWrites[1].descriptorType=VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER;baseWrites[1].pImageInfo=&sceneInfo;
  baseWrites[2].dstSet=impl_->textureSet;baseWrites[2].dstBinding=3;baseWrites[2].descriptorCount=1;baseWrites[2].descriptorType=VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER;baseWrites[2].pImageInfo=&depthInfo;
  baseWrites[3].dstSet=impl_->textureSet;baseWrites[3].dstBinding=4;baseWrites[3].descriptorCount=1;baseWrites[3].descriptorType=VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER;baseWrites[3].pBufferInfo=&overlayInfo;
  baseWrites[4].dstSet=impl_->textureSet;baseWrites[4].dstBinding=5;baseWrites[4].descriptorCount=1;baseWrites[4].descriptorType=VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER;baseWrites[4].pBufferInfo=&atmosphereInfo;
  baseWrites[5].dstSet=impl_->textureSet;baseWrites[5].dstBinding=6;baseWrites[5].descriptorCount=1;baseWrites[5].descriptorType=VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER;baseWrites[5].pImageInfo=&shaftInfo;
  vkUpdateDescriptorSets(impl_->device,static_cast<std::uint32_t>(baseWrites.size()),baseWrites.data(),0,nullptr);
  VkPushConstantRange pushRange{VK_SHADER_STAGE_VERTEX_BIT|VK_SHADER_STAGE_FRAGMENT_BIT,0,sizeof(Impl::Push)};VkPipelineLayoutCreateInfo pli{VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO};pli.setLayoutCount=1;pli.pSetLayouts=&impl_->descriptorSetLayout;pli.pushConstantRangeCount=1;pli.pPushConstantRanges=&pushRange;if(vkCreatePipelineLayout(impl_->device,&pli,nullptr,&impl_->pipelineLayout)!=VK_SUCCESS){error="Pipeline layout creation failed";return false;}
  std::array<VkPipelineShaderStageCreateInfo,2> stages{};stages[0]={VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO};stages[0].stage=VK_SHADER_STAGE_VERTEX_BIT;stages[0].module=vert;stages[0].pName="main";stages[1]={VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO};stages[1].stage=VK_SHADER_STAGE_FRAGMENT_BIT;stages[1].module=frag;stages[1].pName="main";
  VkVertexInputBindingDescription binding{0,sizeof(VoxelVertex),VK_VERTEX_INPUT_RATE_VERTEX};std::array<VkVertexInputAttributeDescription,4> attrs{{{0,0,VK_FORMAT_R32G32B32_SFLOAT,offsetof(VoxelVertex,x)},{1,0,VK_FORMAT_R32G32B32_SFLOAT,offsetof(VoxelVertex,nx)},{2,0,VK_FORMAT_R32G32_SFLOAT,offsetof(VoxelVertex,u)},{3,0,VK_FORMAT_R16_UINT,offsetof(VoxelVertex,texture)}}};VkPipelineVertexInputStateCreateInfo vis{VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO};vis.vertexBindingDescriptionCount=1;vis.pVertexBindingDescriptions=&binding;vis.vertexAttributeDescriptionCount=static_cast<std::uint32_t>(attrs.size());vis.pVertexAttributeDescriptions=attrs.data();
  VkPipelineInputAssemblyStateCreateInfo ia{VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO};ia.topology=VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST;VkPipelineViewportStateCreateInfo vp{VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO};vp.viewportCount=1;vp.scissorCount=1;VkPipelineRasterizationStateCreateInfo rs{VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO};rs.polygonMode=VK_POLYGON_MODE_FILL;rs.cullMode=VK_CULL_MODE_BACK_BIT;rs.frontFace=VK_FRONT_FACE_COUNTER_CLOCKWISE;rs.lineWidth=1.0f;VkPipelineMultisampleStateCreateInfo ms{VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO};ms.rasterizationSamples=VK_SAMPLE_COUNT_1_BIT;VkPipelineDepthStencilStateCreateInfo ds{VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO};ds.depthTestEnable=VK_TRUE;ds.depthWriteEnable=VK_TRUE;ds.depthCompareOp=VK_COMPARE_OP_GREATER_OR_EQUAL;VkPipelineColorBlendAttachmentState cba{};cba.colorWriteMask=VK_COLOR_COMPONENT_R_BIT|VK_COLOR_COMPONENT_G_BIT|VK_COLOR_COMPONENT_B_BIT|VK_COLOR_COMPONENT_A_BIT;VkPipelineColorBlendStateCreateInfo cb{VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO};cb.attachmentCount=1;cb.pAttachments=&cba;std::array<VkDynamicState,2> dyns{VK_DYNAMIC_STATE_VIEWPORT,VK_DYNAMIC_STATE_SCISSOR};VkPipelineDynamicStateCreateInfo dyn{VK_STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO};dyn.dynamicStateCount=2;dyn.pDynamicStates=dyns.data();VkPipelineRenderingCreateInfo rendering{VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO};rendering.colorAttachmentCount=1;rendering.pColorAttachmentFormats=&impl_->sceneFormat;const VkFormat depthFormat=VK_FORMAT_D32_SFLOAT;rendering.depthAttachmentFormat=depthFormat;VkGraphicsPipelineCreateInfo gpi{VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO};gpi.pNext=&rendering;gpi.stageCount=2;gpi.pStages=stages.data();gpi.pVertexInputState=&vis;gpi.pInputAssemblyState=&ia;gpi.pViewportState=&vp;gpi.pRasterizationState=&rs;gpi.pMultisampleState=&ms;gpi.pDepthStencilState=&ds;gpi.pColorBlendState=&cb;gpi.pDynamicState=&dyn;gpi.layout=impl_->pipelineLayout;if(vkCreateGraphicsPipelines(impl_->device,VK_NULL_HANDLE,1,&gpi,nullptr,&impl_->pipeline)!=VK_SUCCESS){error="Voxel graphics pipeline creation failed";return false;}
  std::array<VkPipelineShaderStageCreateInfo,2> skyStages{};skyStages[0]={VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO};skyStages[0].stage=VK_SHADER_STAGE_VERTEX_BIT;skyStages[0].module=skyVert;skyStages[0].pName="main";skyStages[1]={VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO};skyStages[1].stage=VK_SHADER_STAGE_FRAGMENT_BIT;skyStages[1].module=skyFrag;skyStages[1].pName="main";VkPipelineVertexInputStateCreateInfo skyVis{VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO};VkPipelineRasterizationStateCreateInfo skyRs=rs;skyRs.cullMode=VK_CULL_MODE_NONE;VkPipelineDepthStencilStateCreateInfo skyDs{VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO};skyDs.depthTestEnable=VK_FALSE;skyDs.depthWriteEnable=VK_FALSE;VkPipelineRenderingCreateInfo skyRendering{VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO};skyRendering.colorAttachmentCount=1;skyRendering.pColorAttachmentFormats=&impl_->sceneFormat;VkGraphicsPipelineCreateInfo skyGpi{VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO};skyGpi.pNext=&skyRendering;skyGpi.stageCount=2;skyGpi.pStages=skyStages.data();skyGpi.pVertexInputState=&skyVis;skyGpi.pInputAssemblyState=&ia;skyGpi.pViewportState=&vp;skyGpi.pRasterizationState=&skyRs;skyGpi.pMultisampleState=&ms;skyGpi.pDepthStencilState=&skyDs;skyGpi.pColorBlendState=&cb;skyGpi.pDynamicState=&dyn;skyGpi.layout=impl_->pipelineLayout;if(vkCreateGraphicsPipelines(impl_->device,VK_NULL_HANDLE,1,&skyGpi,nullptr,&impl_->skyPipeline)!=VK_SUCCESS){error="Sky graphics pipeline creation failed";return false;}
  if(shaftFrag&&impl_->shaftImage){
    std::array<VkPipelineShaderStageCreateInfo,2> shaftStages{};
    shaftStages[0]={VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO};shaftStages[0].stage=VK_SHADER_STAGE_VERTEX_BIT;shaftStages[0].module=skyVert;shaftStages[0].pName="main";
    shaftStages[1]={VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO};shaftStages[1].stage=VK_SHADER_STAGE_FRAGMENT_BIT;shaftStages[1].module=shaftFrag;shaftStages[1].pName="main";
    VkPipelineRenderingCreateInfo shaftRendering{VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO};shaftRendering.colorAttachmentCount=1;shaftRendering.pColorAttachmentFormats=&impl_->sceneFormat;
    VkGraphicsPipelineCreateInfo shaftGpi{VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO};shaftGpi.pNext=&shaftRendering;shaftGpi.stageCount=2;shaftGpi.pStages=shaftStages.data();shaftGpi.pVertexInputState=&skyVis;shaftGpi.pInputAssemblyState=&ia;shaftGpi.pViewportState=&vp;shaftGpi.pRasterizationState=&skyRs;shaftGpi.pMultisampleState=&ms;shaftGpi.pDepthStencilState=&skyDs;shaftGpi.pColorBlendState=&cb;shaftGpi.pDynamicState=&dyn;shaftGpi.layout=impl_->pipelineLayout;
    if(vkCreateGraphicsPipelines(impl_->device,VK_NULL_HANDLE,1,&shaftGpi,nullptr,&impl_->shaftPipeline)!=VK_SUCCESS)impl_->shaftPipeline=VK_NULL_HANDLE;
  }
  std::array<VkPipelineShaderStageCreateInfo,2> finalStages{};finalStages[0]={VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO};finalStages[0].stage=VK_SHADER_STAGE_VERTEX_BIT;finalStages[0].module=skyVert;finalStages[0].pName="main";finalStages[1]={VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO};finalStages[1].stage=VK_SHADER_STAGE_FRAGMENT_BIT;finalStages[1].module=finalFrag;finalStages[1].pName="main";VkPipelineRasterizationStateCreateInfo finalRs=rs;finalRs.cullMode=VK_CULL_MODE_NONE;VkPipelineDepthStencilStateCreateInfo finalDs{VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO};finalDs.depthTestEnable=VK_FALSE;finalDs.depthWriteEnable=VK_FALSE;VkPipelineRenderingCreateInfo finalRendering{VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO};finalRendering.colorAttachmentCount=1;finalRendering.pColorAttachmentFormats=&impl_->format;VkGraphicsPipelineCreateInfo finalGpi{VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO};finalGpi.pNext=&finalRendering;finalGpi.stageCount=2;finalGpi.pStages=finalStages.data();finalGpi.pVertexInputState=&skyVis;finalGpi.pInputAssemblyState=&ia;finalGpi.pViewportState=&vp;finalGpi.pRasterizationState=&finalRs;finalGpi.pMultisampleState=&ms;finalGpi.pDepthStencilState=&finalDs;finalGpi.pColorBlendState=&cb;finalGpi.pDynamicState=&dyn;finalGpi.layout=impl_->pipelineLayout;if(vkCreateGraphicsPipelines(impl_->device,VK_NULL_HANDLE,1,&finalGpi,nullptr,&impl_->finalPipeline)!=VK_SUCCESS){error="Final composite pipeline creation failed";return false;}
  VkPipelineShaderStageCreateInfo shadowStage{VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO};shadowStage.stage=VK_SHADER_STAGE_VERTEX_BIT;shadowStage.module=vert;shadowStage.pName="main";VkPipelineDepthStencilStateCreateInfo shadowDs{VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO};shadowDs.depthTestEnable=VK_TRUE;shadowDs.depthWriteEnable=VK_TRUE;shadowDs.depthCompareOp=VK_COMPARE_OP_LESS_OR_EQUAL;VkPipelineRasterizationStateCreateInfo shadowRs=rs;shadowRs.depthBiasEnable=VK_TRUE;shadowRs.depthBiasConstantFactor=1.25f;shadowRs.depthBiasSlopeFactor=1.75f;VkPipelineRenderingCreateInfo shadowRendering{VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO};shadowRendering.depthAttachmentFormat=depthFormat;VkGraphicsPipelineCreateInfo shadowGpi{VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO};shadowGpi.pNext=&shadowRendering;shadowGpi.stageCount=1;shadowGpi.pStages=&shadowStage;shadowGpi.pVertexInputState=&vis;shadowGpi.pInputAssemblyState=&ia;shadowGpi.pViewportState=&vp;shadowGpi.pRasterizationState=&shadowRs;shadowGpi.pMultisampleState=&ms;shadowGpi.pDepthStencilState=&shadowDs;shadowGpi.pDynamicState=&dyn;shadowGpi.layout=impl_->pipelineLayout;if(vkCreateGraphicsPipelines(impl_->device,VK_NULL_HANDLE,1,&shadowGpi,nullptr,&impl_->shadowPipeline)!=VK_SUCCESS){error="Shadow pipeline creation failed";return false;}
  if(shaftFrag)vkDestroyShaderModule(impl_->device,shaftFrag,nullptr);vkDestroyShaderModule(impl_->device,finalFrag,nullptr);vkDestroyShaderModule(impl_->device,skyVert,nullptr);vkDestroyShaderModule(impl_->device,skyFrag,nullptr);vkDestroyShaderModule(impl_->device,vert,nullptr);vkDestroyShaderModule(impl_->device,frag,nullptr);
  VkCommandPoolCreateInfo pci{VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO};pci.flags=VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT;pci.queueFamilyIndex=impl_->graphicsFamily;vkCreateCommandPool(impl_->device,&pci,nullptr,&impl_->commandPool);
  impl_->commands.resize(imageCount);VkCommandBufferAllocateInfo cai{VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO};cai.commandPool=impl_->commandPool;cai.level=VK_COMMAND_BUFFER_LEVEL_PRIMARY;cai.commandBufferCount=imageCount;vkAllocateCommandBuffers(impl_->device,&cai,impl_->commands.data());
  for(std::size_t i=0;i<Impl::frames;++i){VkSemaphoreCreateInfo si{VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO};vkCreateSemaphore(impl_->device,&si,nullptr,&impl_->acquired[i]);vkCreateSemaphore(impl_->device,&si,nullptr,&impl_->rendered[i]);VkFenceCreateInfo fi{VK_STRUCTURE_TYPE_FENCE_CREATE_INFO};fi.flags=VK_FENCE_CREATE_SIGNALED_BIT;vkCreateFence(impl_->device,&fi,nullptr,&impl_->fences[i]);}
  return true;
}

bool VulkanRenderer::drawFrame(float daylight) {
  auto& r=*impl_;
  const auto f=r.frame%Impl::frames;
  if(vkWaitForFences(r.device,1,&r.fences[f],VK_TRUE,UINT64_MAX)!=VK_SUCCESS)return false;

  // The single in-flight fence also makes the prior frame's transfer visible
  // to the host. Copy the staging bytes quickly, then let WIC compress them on
  // ScreenshotService's worker rather than blocking window messages here.
  if(r.screenshotCopyInFlight&&r.copiedScreenshot){
    const auto byteCount=static_cast<std::uint64_t>(r.screenshotWidth)*r.screenshotHeight*4u;
    ScreenshotPixels pixels;
    pixels.width=r.screenshotWidth;
    pixels.height=r.screenshotHeight;
    pixels.rowStride=r.screenshotWidth*4u;
    pixels.order=r.screenshotPixelOrder;
    pixels.bytes.resize(static_cast<std::size_t>(byteCount));
    void* mapped{};
    std::string captureError;
    if(!r.screenshotMemory||vkMapMemory(r.device,r.screenshotMemory,0,byteCount,0,&mapped)!=VK_SUCCESS){
      captureError="Screenshot staging memory could not be mapped";
    }else{
      std::memcpy(pixels.bytes.data(),mapped,pixels.bytes.size());
      vkUnmapMemory(r.device,r.screenshotMemory);
      if(!r.screenshotService.submit(std::move(pixels),*r.copiedScreenshot,
                                     r.copiedScreenshot->requestTwoTimes,captureError)){
        // submit() supplies a user-facing error and gameplay continues.
      }
    }
    if(!captureError.empty()){
      r.screenshotState.status=ScreenshotStatus::Failed;
      r.screenshotState.error=std::move(captureError);
    }
    r.copiedScreenshot.reset();
    r.screenshotCopyInFlight=false;
  }
  const auto encoderState=r.screenshotService.result();
  if(encoderState.status!=ScreenshotStatus::Idle)r.screenshotState=encoderState;

  if(r.queuedScreenshot){
    const auto byteCount=static_cast<std::uint64_t>(r.extent.width)*r.extent.height*4u;
    auto failCapture=[&](std::string message){
      r.screenshotState.status=ScreenshotStatus::Failed;
      r.screenshotState.error=std::move(message);
      r.queuedScreenshot.reset();
    };
    if(!r.screenshotTransferSupported){
      failCapture("The current Vulkan surface cannot be copied for screenshots");
    }else if(r.extent.width!=r.screenshotState.width||r.extent.height!=r.screenshotState.height){
      failCapture("The window size changed before the screenshot was captured");
    }else if(byteCount==0||byteCount>std::numeric_limits<VkDeviceSize>::max()){
      failCapture("Screenshot staging size overflowed");
    }else if(r.screenshotCapacityBytes<byteCount){
      if(r.screenshotBuffer)vkDestroyBuffer(r.device,r.screenshotBuffer,nullptr);
      if(r.screenshotMemory)vkFreeMemory(r.device,r.screenshotMemory,nullptr);
      r.screenshotBuffer=VK_NULL_HANDLE;
      r.screenshotMemory=VK_NULL_HANDLE;
      r.screenshotCapacityBytes=0;
      VkBufferCreateInfo bufferInfo{VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO};
      bufferInfo.size=byteCount;
      bufferInfo.usage=VK_BUFFER_USAGE_TRANSFER_DST_BIT;
      bufferInfo.sharingMode=VK_SHARING_MODE_EXCLUSIVE;
      if(vkCreateBuffer(r.device,&bufferInfo,nullptr,&r.screenshotBuffer)!=VK_SUCCESS){
        failCapture("Screenshot staging buffer allocation failed");
      }else{
        VkMemoryRequirements requirements{};
        vkGetBufferMemoryRequirements(r.device,r.screenshotBuffer,&requirements);
        VkMemoryAllocateInfo allocation{VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO};
        allocation.allocationSize=requirements.size;
        allocation.memoryTypeIndex=r.memoryType(
          requirements.memoryTypeBits,
          VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT|VK_MEMORY_PROPERTY_HOST_COHERENT_BIT);
        if(allocation.memoryTypeIndex==UINT32_MAX||
           vkAllocateMemory(r.device,&allocation,nullptr,&r.screenshotMemory)!=VK_SUCCESS||
           vkBindBufferMemory(r.device,r.screenshotBuffer,r.screenshotMemory,0)!=VK_SUCCESS){
          if(r.screenshotMemory)vkFreeMemory(r.device,r.screenshotMemory,nullptr);
          if(r.screenshotBuffer)vkDestroyBuffer(r.device,r.screenshotBuffer,nullptr);
          r.screenshotBuffer=VK_NULL_HANDLE;
          r.screenshotMemory=VK_NULL_HANDLE;
          failCapture("Screenshot staging memory allocation failed");
        }else{
          r.screenshotCapacityBytes=requirements.size;
        }
      }
    }
    if(r.queuedScreenshot){
      r.screenshotWidth=r.extent.width;
      r.screenshotHeight=r.extent.height;
    }
  }
  if(r.overlayMapped){
    OverlayState gpuOverlay=r.overlay;
    // Keep the normal overlay state alive for the following frame, but use a
    // no-UI composite mode for the exact frame copied into the screenshot.
    // This removes both the gameplay HUD and PHOTO MODE control strip.
    if(r.queuedScreenshot){
      gpuOverlay.header[0]=screenshotOverlayMode(
        gpuOverlay.header[0],r.queuedScreenshot->includeUserInterface);
    }
    std::memcpy(r.overlayMapped,&gpuOverlay,sizeof(OverlayState));
  }
  if(r.atmosphereMapped){
    AtmosphereState gpuAtmosphere=r.atmosphere;
    if(!r.shaftImage||!r.shaftPipeline){
      gpuAtmosphere.shafts[0]=0.0f;
      gpuAtmosphere.shafts[3]=0.0f;
    }
    std::memcpy(r.atmosphereMapped,&gpuAtmosphere,sizeof(AtmosphereState));
  }

  std::uint32_t image=0;
  VkResult result=vkAcquireNextImageKHR(r.device,r.swapchain,UINT64_MAX,r.acquired[f],VK_NULL_HANDLE,&image);
  if(result==VK_ERROR_OUT_OF_DATE_KHR){r.surfaceOutOfDate=true;return true;}
  if(result!=VK_SUCCESS&&result!=VK_SUBOPTIMAL_KHR)return false;
  if(result==VK_SUBOPTIMAL_KHR)r.surfaceOutOfDate=true;
  vkResetFences(r.device,1,&r.fences[f]);

  VkCommandBuffer cmd=r.commands[image];
  vkResetCommandBuffer(cmd,0);
  VkCommandBufferBeginInfo bi{VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
  vkBeginCommandBuffer(cmd,&bi);

  std::array<VkImageMemoryBarrier2,3> barriers{};
  barriers[0]={VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2};
  barriers[0].srcStageMask=VK_PIPELINE_STAGE_2_NONE;
  barriers[0].dstStageMask=VK_PIPELINE_STAGE_2_COLOR_ATTACHMENT_OUTPUT_BIT;
  barriers[0].dstAccessMask=VK_ACCESS_2_COLOR_ATTACHMENT_WRITE_BIT;
  barriers[0].oldLayout=VK_IMAGE_LAYOUT_UNDEFINED;
  barriers[0].newLayout=VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL;
  barriers[0].image=r.sceneImage;
  barriers[0].subresourceRange={VK_IMAGE_ASPECT_COLOR_BIT,0,1,0,1};
  barriers[1]={VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2};
  barriers[1].srcStageMask=VK_PIPELINE_STAGE_2_NONE;
  barriers[1].dstStageMask=VK_PIPELINE_STAGE_2_EARLY_FRAGMENT_TESTS_BIT;
  barriers[1].dstAccessMask=VK_ACCESS_2_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT;
  barriers[1].oldLayout=VK_IMAGE_LAYOUT_UNDEFINED;
  barriers[1].newLayout=VK_IMAGE_LAYOUT_DEPTH_ATTACHMENT_OPTIMAL;
  barriers[1].image=r.depthImage;
  barriers[1].subresourceRange={VK_IMAGE_ASPECT_DEPTH_BIT,0,1,0,1};
  barriers[2]={VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2};
  barriers[2].srcStageMask=VK_PIPELINE_STAGE_2_NONE;
  barriers[2].dstStageMask=VK_PIPELINE_STAGE_2_EARLY_FRAGMENT_TESTS_BIT;
  barriers[2].dstAccessMask=VK_ACCESS_2_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT;
  barriers[2].oldLayout=VK_IMAGE_LAYOUT_UNDEFINED;
  barriers[2].newLayout=VK_IMAGE_LAYOUT_DEPTH_ATTACHMENT_OPTIMAL;
  barriers[2].image=r.shadowImage;
  barriers[2].subresourceRange={VK_IMAGE_ASPECT_DEPTH_BIT,0,1,0,1};
  VkDependencyInfo dep{VK_STRUCTURE_TYPE_DEPENDENCY_INFO};
  dep.imageMemoryBarrierCount=static_cast<std::uint32_t>(barriers.size());
  dep.pImageMemoryBarriers=barriers.data();
  vkCmdPipelineBarrier2(cmd,&dep);

  const float day=std::clamp(daylight,0.0f,1.0f);
  r.push.cameraAndLight[3]=day;

  VkClearValue clearDepth{};
  clearDepth.depthStencil={1.0f,0};
  VkRenderingAttachmentInfo shadowAttachment{VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO};
  shadowAttachment.imageView=r.shadowView;
  shadowAttachment.imageLayout=VK_IMAGE_LAYOUT_DEPTH_ATTACHMENT_OPTIMAL;
  shadowAttachment.loadOp=VK_ATTACHMENT_LOAD_OP_CLEAR;
  shadowAttachment.storeOp=VK_ATTACHMENT_STORE_OP_STORE;
  shadowAttachment.clearValue=clearDepth;
  VkRenderingInfo shadowRi{VK_STRUCTURE_TYPE_RENDERING_INFO};
  shadowRi.renderArea={{0,0},{Impl::shadowSize,Impl::shadowSize}};
  shadowRi.layerCount=1;
  shadowRi.pDepthAttachment=&shadowAttachment;
  vkCmdBeginRendering(cmd,&shadowRi);
  if(r.realtimeShadows&&r.shadowIndexCount&&r.vertexBuffer&&r.shadowIndexBuffer&&r.shadowPipeline){
    VkViewport shadowViewport{0,0,static_cast<float>(Impl::shadowSize),static_cast<float>(Impl::shadowSize),0,1};
    VkRect2D shadowScissor{{0,0},{Impl::shadowSize,Impl::shadowSize}};
    vkCmdSetViewport(cmd,0,1,&shadowViewport);
    vkCmdSetScissor(cmd,0,1,&shadowScissor);
    Impl::Push shadowPush=r.push;
    shadowPush.viewProjection=r.push.lightViewProjection;
    vkCmdBindPipeline(cmd,VK_PIPELINE_BIND_POINT_GRAPHICS,r.shadowPipeline);
    const VkDeviceSize offset=0;
    vkCmdBindVertexBuffers(cmd,0,1,&r.vertexBuffer,&offset);
    vkCmdBindIndexBuffer(cmd,r.shadowIndexBuffer,0,VK_INDEX_TYPE_UINT32);
    vkCmdPushConstants(cmd,r.pipelineLayout,VK_SHADER_STAGE_VERTEX_BIT|VK_SHADER_STAGE_FRAGMENT_BIT,0,sizeof(Impl::Push),&shadowPush);
    vkCmdDrawIndexed(cmd,r.shadowIndexCount,1,0,0,0);
  }
  vkCmdEndRendering(cmd);

  VkImageMemoryBarrier2 shadowRead{VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2};
  shadowRead.srcStageMask=VK_PIPELINE_STAGE_2_EARLY_FRAGMENT_TESTS_BIT|VK_PIPELINE_STAGE_2_LATE_FRAGMENT_TESTS_BIT;
  shadowRead.srcAccessMask=VK_ACCESS_2_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT;
  shadowRead.dstStageMask=VK_PIPELINE_STAGE_2_FRAGMENT_SHADER_BIT;
  shadowRead.dstAccessMask=VK_ACCESS_2_SHADER_SAMPLED_READ_BIT;
  shadowRead.oldLayout=VK_IMAGE_LAYOUT_DEPTH_ATTACHMENT_OPTIMAL;
  shadowRead.newLayout=VK_IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL;
  shadowRead.image=r.shadowImage;
  shadowRead.subresourceRange={VK_IMAGE_ASPECT_DEPTH_BIT,0,1,0,1};
  dep.imageMemoryBarrierCount=1;
  dep.pImageMemoryBarriers=&shadowRead;
  vkCmdPipelineBarrier2(cmd,&dep);

  VkClearValue clearColor{};
  clearColor.color={{0.008f+0.12f*day,0.014f+0.31f*day,0.035f+0.52f*day,1.0f}};
  clearDepth.depthStencil={0.0f,0};
  VkRenderingAttachmentInfo sceneAttachment{VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO};
  sceneAttachment.imageView=r.sceneView;
  sceneAttachment.imageLayout=VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL;
  sceneAttachment.loadOp=VK_ATTACHMENT_LOAD_OP_CLEAR;
  sceneAttachment.storeOp=VK_ATTACHMENT_STORE_OP_STORE;
  sceneAttachment.clearValue=clearColor;
  VkRenderingAttachmentInfo depthAttachment{VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO};
  depthAttachment.imageView=r.depthView;
  depthAttachment.imageLayout=VK_IMAGE_LAYOUT_DEPTH_ATTACHMENT_OPTIMAL;
  depthAttachment.loadOp=VK_ATTACHMENT_LOAD_OP_CLEAR;
  depthAttachment.storeOp=VK_ATTACHMENT_STORE_OP_STORE;
  depthAttachment.clearValue=clearDepth;
  VkRenderingInfo sceneRi{VK_STRUCTURE_TYPE_RENDERING_INFO};
  sceneRi.renderArea={{0,0},r.extent};
  sceneRi.layerCount=1;
  sceneRi.colorAttachmentCount=1;
  sceneRi.pColorAttachments=&sceneAttachment;
  sceneRi.pDepthAttachment=&depthAttachment;
  vkCmdBeginRendering(cmd,&sceneRi);
  VkViewport viewport{0,0,static_cast<float>(r.extent.width),static_cast<float>(r.extent.height),0,1};
  VkRect2D scissor{{0,0},r.extent};
  vkCmdSetViewport(cmd,0,1,&viewport);
  vkCmdSetScissor(cmd,0,1,&scissor);
  if(r.skyPipeline){
    vkCmdBindPipeline(cmd,VK_PIPELINE_BIND_POINT_GRAPHICS,r.skyPipeline);
    vkCmdBindDescriptorSets(cmd,VK_PIPELINE_BIND_POINT_GRAPHICS,r.pipelineLayout,0,1,&r.textureSet,0,nullptr);
    vkCmdPushConstants(cmd,r.pipelineLayout,VK_SHADER_STAGE_VERTEX_BIT|VK_SHADER_STAGE_FRAGMENT_BIT,0,sizeof(Impl::Push),&r.push);
    vkCmdDraw(cmd,3,1,0,0);
  }
  if(r.indexCount&&r.textureView){
    vkCmdBindPipeline(cmd,VK_PIPELINE_BIND_POINT_GRAPHICS,r.pipeline);
    vkCmdBindDescriptorSets(cmd,VK_PIPELINE_BIND_POINT_GRAPHICS,r.pipelineLayout,0,1,&r.textureSet,0,nullptr);
    const VkDeviceSize offset=0;
    vkCmdBindVertexBuffers(cmd,0,1,&r.vertexBuffer,&offset);
    vkCmdBindIndexBuffer(cmd,r.indexBuffer,0,VK_INDEX_TYPE_UINT32);
    vkCmdPushConstants(cmd,r.pipelineLayout,VK_SHADER_STAGE_VERTEX_BIT|VK_SHADER_STAGE_FRAGMENT_BIT,0,sizeof(Impl::Push),&r.push);
    vkCmdDrawIndexed(cmd,r.indexCount,1,0,0,0);
  }
  if(r.cloudIndexCount&&r.textureView&&r.cloudVertexBuffer&&r.cloudIndexBuffer){
    vkCmdBindPipeline(cmd,VK_PIPELINE_BIND_POINT_GRAPHICS,r.pipeline);
    vkCmdBindDescriptorSets(cmd,VK_PIPELINE_BIND_POINT_GRAPHICS,r.pipelineLayout,0,1,&r.textureSet,0,nullptr);
    const VkDeviceSize offset=0;
    vkCmdBindVertexBuffers(cmd,0,1,&r.cloudVertexBuffer,&offset);
    vkCmdBindIndexBuffer(cmd,r.cloudIndexBuffer,0,VK_INDEX_TYPE_UINT32);
    vkCmdPushConstants(cmd,r.pipelineLayout,VK_SHADER_STAGE_VERTEX_BIT|VK_SHADER_STAGE_FRAGMENT_BIT,0,sizeof(Impl::Push),&r.push);
    vkCmdDrawIndexed(cmd,r.cloudIndexCount,1,0,0,0);
  }
  vkCmdEndRendering(cmd);

  std::array<VkImageMemoryBarrier2,3> compositeBarriers{};
  compositeBarriers[0]={VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2};
  compositeBarriers[0].srcStageMask=VK_PIPELINE_STAGE_2_COLOR_ATTACHMENT_OUTPUT_BIT;
  compositeBarriers[0].srcAccessMask=VK_ACCESS_2_COLOR_ATTACHMENT_WRITE_BIT;
  compositeBarriers[0].dstStageMask=VK_PIPELINE_STAGE_2_FRAGMENT_SHADER_BIT;
  compositeBarriers[0].dstAccessMask=VK_ACCESS_2_SHADER_SAMPLED_READ_BIT;
  compositeBarriers[0].oldLayout=VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL;
  compositeBarriers[0].newLayout=VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL;
  compositeBarriers[0].image=r.sceneImage;
  compositeBarriers[0].subresourceRange={VK_IMAGE_ASPECT_COLOR_BIT,0,1,0,1};
  compositeBarriers[1]={VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2};
  compositeBarriers[1].srcStageMask=VK_PIPELINE_STAGE_2_NONE;
  compositeBarriers[1].dstStageMask=VK_PIPELINE_STAGE_2_COLOR_ATTACHMENT_OUTPUT_BIT;
  compositeBarriers[1].dstAccessMask=VK_ACCESS_2_COLOR_ATTACHMENT_WRITE_BIT;
  compositeBarriers[1].oldLayout=VK_IMAGE_LAYOUT_UNDEFINED;
  compositeBarriers[1].newLayout=VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL;
  compositeBarriers[1].image=r.images[image];
  compositeBarriers[1].subresourceRange={VK_IMAGE_ASPECT_COLOR_BIT,0,1,0,1};
  compositeBarriers[2]={VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2};
  compositeBarriers[2].srcStageMask=VK_PIPELINE_STAGE_2_EARLY_FRAGMENT_TESTS_BIT|VK_PIPELINE_STAGE_2_LATE_FRAGMENT_TESTS_BIT;
  compositeBarriers[2].srcAccessMask=VK_ACCESS_2_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT;
  compositeBarriers[2].dstStageMask=VK_PIPELINE_STAGE_2_FRAGMENT_SHADER_BIT;
  compositeBarriers[2].dstAccessMask=VK_ACCESS_2_SHADER_SAMPLED_READ_BIT;
  compositeBarriers[2].oldLayout=VK_IMAGE_LAYOUT_DEPTH_ATTACHMENT_OPTIMAL;
  compositeBarriers[2].newLayout=VK_IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL;
  compositeBarriers[2].image=r.depthImage;
  compositeBarriers[2].subresourceRange={VK_IMAGE_ASPECT_DEPTH_BIT,0,1,0,1};
  dep.imageMemoryBarrierCount=static_cast<std::uint32_t>(compositeBarriers.size());
  dep.pImageMemoryBarriers=compositeBarriers.data();
  vkCmdPipelineBarrier2(cmd,&dep);

  if(r.shaftImage){
    VkImageMemoryBarrier2 shaftWrite{VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2};
    shaftWrite.srcStageMask=r.shaftLayout==VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL
      ? VK_PIPELINE_STAGE_2_FRAGMENT_SHADER_BIT : VK_PIPELINE_STAGE_2_NONE;
    shaftWrite.srcAccessMask=r.shaftLayout==VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL
      ? VK_ACCESS_2_SHADER_SAMPLED_READ_BIT : VK_ACCESS_2_NONE;
    shaftWrite.dstStageMask=VK_PIPELINE_STAGE_2_COLOR_ATTACHMENT_OUTPUT_BIT;
    shaftWrite.dstAccessMask=VK_ACCESS_2_COLOR_ATTACHMENT_WRITE_BIT;
    shaftWrite.oldLayout=r.shaftLayout;
    shaftWrite.newLayout=VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL;
    shaftWrite.image=r.shaftImage;
    shaftWrite.subresourceRange={VK_IMAGE_ASPECT_COLOR_BIT,0,1,0,1};
    dep.imageMemoryBarrierCount=1;
    dep.pImageMemoryBarriers=&shaftWrite;
    vkCmdPipelineBarrier2(cmd,&dep);

    VkClearValue clearShafts{};
    clearShafts.color={{0.0f,0.0f,0.0f,1.0f}};
    VkRenderingAttachmentInfo shaftAttachment{VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO};
    shaftAttachment.imageView=r.shaftView;
    shaftAttachment.imageLayout=VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL;
    shaftAttachment.loadOp=VK_ATTACHMENT_LOAD_OP_CLEAR;
    shaftAttachment.storeOp=VK_ATTACHMENT_STORE_OP_STORE;
    shaftAttachment.clearValue=clearShafts;
    VkRenderingInfo shaftRi{VK_STRUCTURE_TYPE_RENDERING_INFO};
    shaftRi.renderArea={{0,0},r.shaftExtent};
    shaftRi.layerCount=1;
    shaftRi.colorAttachmentCount=1;
    shaftRi.pColorAttachments=&shaftAttachment;
    vkCmdBeginRendering(cmd,&shaftRi);
    VkViewport shaftViewport{0,0,static_cast<float>(r.shaftExtent.width),static_cast<float>(r.shaftExtent.height),0,1};
    VkRect2D shaftScissor{{0,0},r.shaftExtent};
    vkCmdSetViewport(cmd,0,1,&shaftViewport);
    vkCmdSetScissor(cmd,0,1,&shaftScissor);
    if(r.shaftPipeline){
      vkCmdBindPipeline(cmd,VK_PIPELINE_BIND_POINT_GRAPHICS,r.shaftPipeline);
      vkCmdBindDescriptorSets(cmd,VK_PIPELINE_BIND_POINT_GRAPHICS,r.pipelineLayout,0,1,&r.textureSet,0,nullptr);
      vkCmdPushConstants(cmd,r.pipelineLayout,VK_SHADER_STAGE_VERTEX_BIT|VK_SHADER_STAGE_FRAGMENT_BIT,0,sizeof(Impl::Push),&r.push);
      vkCmdDraw(cmd,3,1,0,0);
    }
    vkCmdEndRendering(cmd);

    VkImageMemoryBarrier2 shaftRead{VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2};
    shaftRead.srcStageMask=VK_PIPELINE_STAGE_2_COLOR_ATTACHMENT_OUTPUT_BIT;
    shaftRead.srcAccessMask=VK_ACCESS_2_COLOR_ATTACHMENT_WRITE_BIT;
    shaftRead.dstStageMask=VK_PIPELINE_STAGE_2_FRAGMENT_SHADER_BIT;
    shaftRead.dstAccessMask=VK_ACCESS_2_SHADER_SAMPLED_READ_BIT;
    shaftRead.oldLayout=VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL;
    shaftRead.newLayout=VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL;
    shaftRead.image=r.shaftImage;
    shaftRead.subresourceRange={VK_IMAGE_ASPECT_COLOR_BIT,0,1,0,1};
    dep.imageMemoryBarrierCount=1;
    dep.pImageMemoryBarriers=&shaftRead;
    vkCmdPipelineBarrier2(cmd,&dep);
    r.shaftLayout=VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL;
  }

  VkRenderingAttachmentInfo finalAttachment{VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO};
  finalAttachment.imageView=r.imageViews[image];
  finalAttachment.imageLayout=VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL;
  finalAttachment.loadOp=VK_ATTACHMENT_LOAD_OP_CLEAR;
  finalAttachment.storeOp=VK_ATTACHMENT_STORE_OP_STORE;
  finalAttachment.clearValue=clearColor;
  VkRenderingInfo finalRi{VK_STRUCTURE_TYPE_RENDERING_INFO};
  finalRi.renderArea={{0,0},r.extent};
  finalRi.layerCount=1;
  finalRi.colorAttachmentCount=1;
  finalRi.pColorAttachments=&finalAttachment;
  vkCmdBeginRendering(cmd,&finalRi);
  vkCmdSetViewport(cmd,0,1,&viewport);
  vkCmdSetScissor(cmd,0,1,&scissor);
  if(r.finalPipeline){
    vkCmdBindPipeline(cmd,VK_PIPELINE_BIND_POINT_GRAPHICS,r.finalPipeline);
    vkCmdBindDescriptorSets(cmd,VK_PIPELINE_BIND_POINT_GRAPHICS,r.pipelineLayout,0,1,&r.textureSet,0,nullptr);
    vkCmdPushConstants(cmd,r.pipelineLayout,VK_SHADER_STAGE_VERTEX_BIT|VK_SHADER_STAGE_FRAGMENT_BIT,0,sizeof(Impl::Push),&r.push);
    vkCmdDraw(cmd,3,1,0,0);
  }
  vkCmdEndRendering(cmd);

  const bool captureFrame=r.queuedScreenshot.has_value()&&r.screenshotBuffer&&
                          r.screenshotMemory&&r.screenshotTransferSupported;
  if(captureFrame){
    VkImageMemoryBarrier2 transferSource{VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2};
    transferSource.srcStageMask=VK_PIPELINE_STAGE_2_COLOR_ATTACHMENT_OUTPUT_BIT;
    transferSource.srcAccessMask=VK_ACCESS_2_COLOR_ATTACHMENT_WRITE_BIT;
    transferSource.dstStageMask=VK_PIPELINE_STAGE_2_TRANSFER_BIT;
    transferSource.dstAccessMask=VK_ACCESS_2_TRANSFER_READ_BIT;
    transferSource.oldLayout=VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL;
    transferSource.newLayout=VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL;
    transferSource.srcQueueFamilyIndex=VK_QUEUE_FAMILY_IGNORED;
    transferSource.dstQueueFamilyIndex=VK_QUEUE_FAMILY_IGNORED;
    transferSource.image=r.images[image];
    transferSource.subresourceRange={VK_IMAGE_ASPECT_COLOR_BIT,0,1,0,1};
    dep.imageMemoryBarrierCount=1;
    dep.pImageMemoryBarriers=&transferSource;
    vkCmdPipelineBarrier2(cmd,&dep);

    VkBufferImageCopy copy{};
    copy.imageSubresource={VK_IMAGE_ASPECT_COLOR_BIT,0,0,1};
    copy.imageExtent={r.extent.width,r.extent.height,1};
    vkCmdCopyImageToBuffer(cmd,r.images[image],VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
                           r.screenshotBuffer,1,&copy);

    std::array<VkImageMemoryBarrier2,1> imageBarriers{};
    imageBarriers[0]={VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2};
    imageBarriers[0].srcStageMask=VK_PIPELINE_STAGE_2_TRANSFER_BIT;
    imageBarriers[0].srcAccessMask=VK_ACCESS_2_TRANSFER_READ_BIT;
    imageBarriers[0].dstStageMask=VK_PIPELINE_STAGE_2_NONE;
    imageBarriers[0].oldLayout=VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL;
    imageBarriers[0].newLayout=VK_IMAGE_LAYOUT_PRESENT_SRC_KHR;
    imageBarriers[0].srcQueueFamilyIndex=VK_QUEUE_FAMILY_IGNORED;
    imageBarriers[0].dstQueueFamilyIndex=VK_QUEUE_FAMILY_IGNORED;
    imageBarriers[0].image=r.images[image];
    imageBarriers[0].subresourceRange={VK_IMAGE_ASPECT_COLOR_BIT,0,1,0,1};
    VkBufferMemoryBarrier2 hostRead{VK_STRUCTURE_TYPE_BUFFER_MEMORY_BARRIER_2};
    hostRead.srcStageMask=VK_PIPELINE_STAGE_2_TRANSFER_BIT;
    hostRead.srcAccessMask=VK_ACCESS_2_TRANSFER_WRITE_BIT;
    hostRead.dstStageMask=VK_PIPELINE_STAGE_2_HOST_BIT;
    hostRead.dstAccessMask=VK_ACCESS_2_HOST_READ_BIT;
    hostRead.srcQueueFamilyIndex=VK_QUEUE_FAMILY_IGNORED;
    hostRead.dstQueueFamilyIndex=VK_QUEUE_FAMILY_IGNORED;
    hostRead.buffer=r.screenshotBuffer;
    hostRead.offset=0;
    hostRead.size=static_cast<VkDeviceSize>(r.screenshotWidth)*r.screenshotHeight*4u;
    VkDependencyInfo captureDependency{VK_STRUCTURE_TYPE_DEPENDENCY_INFO};
    captureDependency.bufferMemoryBarrierCount=1;
    captureDependency.pBufferMemoryBarriers=&hostRead;
    captureDependency.imageMemoryBarrierCount=static_cast<std::uint32_t>(imageBarriers.size());
    captureDependency.pImageMemoryBarriers=imageBarriers.data();
    vkCmdPipelineBarrier2(cmd,&captureDependency);
  }else{
    VkImageMemoryBarrier2 present{VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2};
    present.srcStageMask=VK_PIPELINE_STAGE_2_COLOR_ATTACHMENT_OUTPUT_BIT;
    present.srcAccessMask=VK_ACCESS_2_COLOR_ATTACHMENT_WRITE_BIT;
    present.dstStageMask=VK_PIPELINE_STAGE_2_NONE;
    present.oldLayout=VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL;
    present.newLayout=VK_IMAGE_LAYOUT_PRESENT_SRC_KHR;
    present.image=r.images[image];
    present.subresourceRange={VK_IMAGE_ASPECT_COLOR_BIT,0,1,0,1};
    dep.imageMemoryBarrierCount=1;
    dep.pImageMemoryBarriers=&present;
    vkCmdPipelineBarrier2(cmd,&dep);
  }
  vkEndCommandBuffer(cmd);

  const VkPipelineStageFlags waitStage=VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT;
  VkSubmitInfo submit{VK_STRUCTURE_TYPE_SUBMIT_INFO};
  submit.waitSemaphoreCount=1;
  submit.pWaitSemaphores=&r.acquired[f];
  submit.pWaitDstStageMask=&waitStage;
  submit.commandBufferCount=1;
  submit.pCommandBuffers=&cmd;
  submit.signalSemaphoreCount=1;
  submit.pSignalSemaphores=&r.rendered[f];
  if(vkQueueSubmit(r.graphicsQueue,1,&submit,r.fences[f])!=VK_SUCCESS){
    if(captureFrame){
      r.screenshotState.status=ScreenshotStatus::Failed;
      r.screenshotState.error="Screenshot GPU submission failed";
      r.queuedScreenshot.reset();
    }
    return false;
  }
  if(captureFrame){
    r.copiedScreenshot=std::move(r.queuedScreenshot);
    r.queuedScreenshot.reset();
    r.screenshotCopyInFlight=true;
    r.screenshotState.status=ScreenshotStatus::Capturing;
  }

  VkPresentInfoKHR pi{VK_STRUCTURE_TYPE_PRESENT_INFO_KHR};
  pi.waitSemaphoreCount=1;
  pi.pWaitSemaphores=&r.rendered[f];
  pi.swapchainCount=1;
  pi.pSwapchains=&r.swapchain;
  pi.pImageIndices=&image;
  result=vkQueuePresentKHR(r.presentQueue,&pi);
  if(result==VK_ERROR_OUT_OF_DATE_KHR||result==VK_SUBOPTIMAL_KHR)r.surfaceOutOfDate=true;
  ++r.frame;
  return result==VK_SUCCESS||result==VK_SUBOPTIMAL_KHR||result==VK_ERROR_OUT_OF_DATE_KHR;
}

bool VulkanRenderer::uploadTextureArray(const TextureArray& textures,std::string& error) {
  auto& r=*impl_;
  const VkDeviceSize byteSize=static_cast<VkDeviceSize>(textures.rgba.size());
  const VkDeviceSize expected=static_cast<VkDeviceSize>(textures.width)*textures.height*textures.layers*4;
  if(!r.device||!r.commandPool){error="Renderer is not initialized";return false;}
  if(textures.width==0||textures.height==0||textures.layers==0||byteSize!=expected){error="Invalid texture array data";return false;}
  vkDeviceWaitIdle(r.device);

  auto destroyBuffer=[&](VkBuffer& buffer,VkDeviceMemory& memory){if(buffer)vkDestroyBuffer(r.device,buffer,nullptr);if(memory)vkFreeMemory(r.device,memory,nullptr);buffer=VK_NULL_HANDLE;memory=VK_NULL_HANDLE;};
  auto destroyTexture=[&](){if(r.textureSampler)vkDestroySampler(r.device,r.textureSampler,nullptr);if(r.textureView)vkDestroyImageView(r.device,r.textureView,nullptr);if(r.textureImage)vkDestroyImage(r.device,r.textureImage,nullptr);if(r.textureMemory)vkFreeMemory(r.device,r.textureMemory,nullptr);r.textureSampler=VK_NULL_HANDLE;r.textureView=VK_NULL_HANDLE;r.textureImage=VK_NULL_HANDLE;r.textureMemory=VK_NULL_HANDLE;};

  VkBuffer stagingBuffer{};VkDeviceMemory stagingMemory{};
  VkBufferCreateInfo bi{VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO};bi.size=byteSize;bi.usage=VK_BUFFER_USAGE_TRANSFER_SRC_BIT;bi.sharingMode=VK_SHARING_MODE_EXCLUSIVE;
  if(vkCreateBuffer(r.device,&bi,nullptr,&stagingBuffer)!=VK_SUCCESS){error="Texture staging buffer creation failed";return false;}
  VkMemoryRequirements br{};vkGetBufferMemoryRequirements(r.device,stagingBuffer,&br);
  VkMemoryAllocateInfo bai{VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO};bai.allocationSize=br.size;bai.memoryTypeIndex=r.memoryType(br.memoryTypeBits,VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT|VK_MEMORY_PROPERTY_HOST_COHERENT_BIT);
  if(bai.memoryTypeIndex==UINT32_MAX||vkAllocateMemory(r.device,&bai,nullptr,&stagingMemory)!=VK_SUCCESS){error="Texture staging memory allocation failed";destroyBuffer(stagingBuffer,stagingMemory);return false;}
  vkBindBufferMemory(r.device,stagingBuffer,stagingMemory,0);
  void* mapped{};if(vkMapMemory(r.device,stagingMemory,0,byteSize,0,&mapped)!=VK_SUCCESS){error="Texture staging map failed";destroyBuffer(stagingBuffer,stagingMemory);return false;}
  std::memcpy(mapped,textures.rgba.data(),static_cast<std::size_t>(byteSize));vkUnmapMemory(r.device,stagingMemory);

  destroyTexture();
  VkImageCreateInfo ii{VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO};ii.imageType=VK_IMAGE_TYPE_2D;ii.format=VK_FORMAT_R8G8B8A8_SRGB;ii.extent={textures.width,textures.height,1};ii.mipLevels=1;ii.arrayLayers=textures.layers;ii.samples=VK_SAMPLE_COUNT_1_BIT;ii.tiling=VK_IMAGE_TILING_OPTIMAL;ii.usage=VK_IMAGE_USAGE_TRANSFER_DST_BIT|VK_IMAGE_USAGE_SAMPLED_BIT;ii.sharingMode=VK_SHARING_MODE_EXCLUSIVE;ii.initialLayout=VK_IMAGE_LAYOUT_UNDEFINED;
  if(vkCreateImage(r.device,&ii,nullptr,&r.textureImage)!=VK_SUCCESS){error="Texture image creation failed";destroyBuffer(stagingBuffer,stagingMemory);return false;}
  VkMemoryRequirements ir{};vkGetImageMemoryRequirements(r.device,r.textureImage,&ir);
  VkMemoryAllocateInfo iai{VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO};iai.allocationSize=ir.size;iai.memoryTypeIndex=r.memoryType(ir.memoryTypeBits,VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT);
  if(iai.memoryTypeIndex==UINT32_MAX||vkAllocateMemory(r.device,&iai,nullptr,&r.textureMemory)!=VK_SUCCESS){error="Texture memory allocation failed";destroyTexture();destroyBuffer(stagingBuffer,stagingMemory);return false;}
  vkBindImageMemory(r.device,r.textureImage,r.textureMemory,0);

  const bool uploaded=r.submitImmediate([&](VkCommandBuffer cmd){
    VkImageMemoryBarrier barrier{VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER};barrier.srcAccessMask=0;barrier.dstAccessMask=VK_ACCESS_TRANSFER_WRITE_BIT;barrier.oldLayout=VK_IMAGE_LAYOUT_UNDEFINED;barrier.newLayout=VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL;barrier.srcQueueFamilyIndex=VK_QUEUE_FAMILY_IGNORED;barrier.dstQueueFamilyIndex=VK_QUEUE_FAMILY_IGNORED;barrier.image=r.textureImage;barrier.subresourceRange={VK_IMAGE_ASPECT_COLOR_BIT,0,1,0,textures.layers};
    vkCmdPipelineBarrier(cmd,VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT,VK_PIPELINE_STAGE_TRANSFER_BIT,0,0,nullptr,0,nullptr,1,&barrier);
    std::vector<VkBufferImageCopy> copies;copies.reserve(textures.layers);
    const VkDeviceSize layerSize=static_cast<VkDeviceSize>(textures.width)*textures.height*4;
    for(std::uint32_t layer=0;layer<textures.layers;++layer){VkBufferImageCopy copy{};copy.bufferOffset=layerSize*layer;copy.imageSubresource={VK_IMAGE_ASPECT_COLOR_BIT,0,layer,1};copy.imageExtent={textures.width,textures.height,1};copies.push_back(copy);}
    vkCmdCopyBufferToImage(cmd,stagingBuffer,r.textureImage,VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL,static_cast<std::uint32_t>(copies.size()),copies.data());
    barrier.srcAccessMask=VK_ACCESS_TRANSFER_WRITE_BIT;barrier.dstAccessMask=VK_ACCESS_SHADER_READ_BIT;barrier.oldLayout=VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL;barrier.newLayout=VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL;
    vkCmdPipelineBarrier(cmd,VK_PIPELINE_STAGE_TRANSFER_BIT,VK_PIPELINE_STAGE_FRAGMENT_SHADER_BIT,0,0,nullptr,0,nullptr,1,&barrier);
  });
  destroyBuffer(stagingBuffer,stagingMemory);
  if(!uploaded){error="Texture upload command failed";destroyTexture();return false;}

  VkImageViewCreateInfo vi{VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO};vi.image=r.textureImage;vi.viewType=VK_IMAGE_VIEW_TYPE_2D_ARRAY;vi.format=VK_FORMAT_R8G8B8A8_SRGB;vi.subresourceRange={VK_IMAGE_ASPECT_COLOR_BIT,0,1,0,textures.layers};
  if(vkCreateImageView(r.device,&vi,nullptr,&r.textureView)!=VK_SUCCESS){error="Texture image view creation failed";destroyTexture();return false;}
  VkSamplerCreateInfo si{VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO};si.magFilter=VK_FILTER_NEAREST;si.minFilter=VK_FILTER_NEAREST;si.mipmapMode=VK_SAMPLER_MIPMAP_MODE_NEAREST;si.addressModeU=VK_SAMPLER_ADDRESS_MODE_REPEAT;si.addressModeV=VK_SAMPLER_ADDRESS_MODE_REPEAT;si.addressModeW=VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE;si.maxLod=0.0f;
  if(vkCreateSampler(r.device,&si,nullptr,&r.textureSampler)!=VK_SUCCESS){error="Texture sampler creation failed";destroyTexture();return false;}
  VkDescriptorImageInfo imageInfo{r.textureSampler,r.textureView,VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL};VkWriteDescriptorSet write{VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET};write.dstSet=r.textureSet;write.dstBinding=0;write.descriptorCount=1;write.descriptorType=VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER;write.pImageInfo=&imageInfo;vkUpdateDescriptorSets(r.device,1,&write,0,nullptr);
  return true;
}

bool VulkanRenderer::uploadMesh(std::span<const VoxelVertex> vertices,std::span<const std::uint32_t> indices,std::string& error){
  auto& r=*impl_;
  if(!r.device){error="Cannot upload a voxel mesh before renderer initialization";return false;}
  if(vertices.empty()!=indices.empty()){error="Voxel vertices and indices must both be empty or non-empty";return false;}
  if(indices.size()>std::numeric_limits<std::uint32_t>::max()){error="Voxel mesh index count exceeds the renderer limit";return false;}
  for(auto fence:r.fences)if(fence)vkWaitForFences(r.device,1,&fence,VK_TRUE,UINT64_MAX);
  if(vertices.empty()){
    r.indexCount=0;
    return true;
  }

  auto destroy=[&](VkBuffer& buffer,VkDeviceMemory& memory,VkDeviceSize& capacity){
    if(buffer)vkDestroyBuffer(r.device,buffer,nullptr);
    if(memory)vkFreeMemory(r.device,memory,nullptr);
    buffer=VK_NULL_HANDLE;memory=VK_NULL_HANDLE;capacity=0;
  };
  auto create=[&](VkDeviceSize size,VkBufferUsageFlags usage,VkBuffer& buffer,VkDeviceMemory& memory,VkDeviceSize& capacity){
    VkBufferCreateInfo bi{VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO};
    bi.size=size;bi.usage=usage;bi.sharingMode=VK_SHARING_MODE_EXCLUSIVE;
    if(vkCreateBuffer(r.device,&bi,nullptr,&buffer)!=VK_SUCCESS)return false;
    VkMemoryRequirements req{};vkGetBufferMemoryRequirements(r.device,buffer,&req);
    VkMemoryAllocateInfo ai{VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO};
    ai.allocationSize=req.size;
    ai.memoryTypeIndex=r.memoryType(req.memoryTypeBits,VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT|VK_MEMORY_PROPERTY_HOST_COHERENT_BIT);
    if(ai.memoryTypeIndex==UINT32_MAX||vkAllocateMemory(r.device,&ai,nullptr,&memory)!=VK_SUCCESS){if(buffer)vkDestroyBuffer(r.device,buffer,nullptr);buffer=VK_NULL_HANDLE;return false;}
    if(vkBindBufferMemory(r.device,buffer,memory,0)!=VK_SUCCESS){destroy(buffer,memory,capacity);return false;}
    capacity=size;
    return true;
  };
  auto upload=[&](VkDeviceSize size,VkBufferUsageFlags usage,VkBuffer& buffer,VkDeviceMemory& memory,VkDeviceSize& capacity,const void* data){
    if(capacity<size){
      destroy(buffer,memory,capacity);
      const VkDeviceSize padded=std::max<VkDeviceSize>(size+size/3,4*1024*1024);
      if(!create(padded,usage,buffer,memory,capacity))return false;
    }
    void* mapped{};
    if(vkMapMemory(r.device,memory,0,size,0,&mapped)!=VK_SUCCESS)return false;
    std::memcpy(mapped,data,static_cast<std::size_t>(size));
    vkUnmapMemory(r.device,memory);
    return true;
  };
  if(!upload(vertices.size_bytes(),VK_BUFFER_USAGE_VERTEX_BUFFER_BIT,r.vertexBuffer,r.vertexMemory,r.vertexCapacityBytes,vertices.data())||
     !upload(indices.size_bytes(),VK_BUFFER_USAGE_INDEX_BUFFER_BIT,r.indexBuffer,r.indexMemory,r.indexCapacityBytes,indices.data())){
    error="Voxel GPU buffer upload failed";
    destroy(r.vertexBuffer,r.vertexMemory,r.vertexCapacityBytes);
    destroy(r.indexBuffer,r.indexMemory,r.indexCapacityBytes);
    r.indexCount=0;
    return false;
  }
  r.indexCount=static_cast<std::uint32_t>(indices.size());
  return true;
}

bool VulkanRenderer::uploadShadowIndices(std::span<const std::uint32_t> indices,std::string& error){
  auto& r=*impl_;
  if(!r.device){error="Cannot upload shadow indices before renderer initialization";return false;}
  if(indices.size()>std::numeric_limits<std::uint32_t>::max()){error="Shadow index count exceeds the renderer limit";return false;}
  for(auto fence:r.fences)if(fence)vkWaitForFences(r.device,1,&fence,VK_TRUE,UINT64_MAX);

  auto destroy=[&](VkBuffer& buffer,VkDeviceMemory& memory,VkDeviceSize& capacity){
    if(buffer)vkDestroyBuffer(r.device,buffer,nullptr);
    if(memory)vkFreeMemory(r.device,memory,nullptr);
    buffer=VK_NULL_HANDLE;memory=VK_NULL_HANDLE;capacity=0;
  };
  if(indices.empty()){
    r.shadowIndexCount=0;
    return true;
  }
  auto create=[&](VkDeviceSize size,VkBufferUsageFlags usage,VkBuffer& buffer,VkDeviceMemory& memory,VkDeviceSize& capacity){
    VkBufferCreateInfo bi{VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO};
    bi.size=size;bi.usage=usage;bi.sharingMode=VK_SHARING_MODE_EXCLUSIVE;
    if(vkCreateBuffer(r.device,&bi,nullptr,&buffer)!=VK_SUCCESS)return false;
    VkMemoryRequirements req{};vkGetBufferMemoryRequirements(r.device,buffer,&req);
    VkMemoryAllocateInfo ai{VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO};
    ai.allocationSize=req.size;
    ai.memoryTypeIndex=r.memoryType(req.memoryTypeBits,VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT|VK_MEMORY_PROPERTY_HOST_COHERENT_BIT);
    if(ai.memoryTypeIndex==UINT32_MAX||vkAllocateMemory(r.device,&ai,nullptr,&memory)!=VK_SUCCESS){if(buffer)vkDestroyBuffer(r.device,buffer,nullptr);buffer=VK_NULL_HANDLE;return false;}
    if(vkBindBufferMemory(r.device,buffer,memory,0)!=VK_SUCCESS){destroy(buffer,memory,capacity);return false;}
    capacity=size;
    return true;
  };
  const VkDeviceSize size=indices.size_bytes();
  if(r.shadowIndexCapacityBytes<size){
    destroy(r.shadowIndexBuffer,r.shadowIndexMemory,r.shadowIndexCapacityBytes);
    const VkDeviceSize padded=std::max<VkDeviceSize>(size+size/3,1024*1024);
    if(!create(padded,VK_BUFFER_USAGE_INDEX_BUFFER_BIT,r.shadowIndexBuffer,r.shadowIndexMemory,r.shadowIndexCapacityBytes)){
      error="Shadow index buffer allocation failed";
      r.shadowIndexCount=0;
      return false;
    }
  }
  void* mapped{};
  if(vkMapMemory(r.device,r.shadowIndexMemory,0,size,0,&mapped)!=VK_SUCCESS){error="Shadow index buffer map failed";return false;}
  std::memcpy(mapped,indices.data(),static_cast<std::size_t>(size));
  vkUnmapMemory(r.device,r.shadowIndexMemory);
  r.shadowIndexCount=static_cast<std::uint32_t>(indices.size());
  return true;
}

bool VulkanRenderer::uploadCloudMesh(
  std::span<const CloudVertex> vertices,
  std::span<const std::uint32_t> indices,
  std::string& error){
  auto& r=*impl_;
  constexpr std::size_t kMaximumCloudVertices=120000;
  constexpr std::size_t kMaximumCloudBytes=5u*1024u*1024u;
  if(!r.device){error="Cannot upload a cloud mesh before renderer initialization";return false;}
  if(vertices.empty()!=indices.empty()){error="Cloud vertices and indices must both be empty or non-empty";return false;}
  if(vertices.size()>kMaximumCloudVertices||vertices.size_bytes()>kMaximumCloudBytes||
     indices.size_bytes()>kMaximumCloudBytes-vertices.size_bytes()){
    error="Cloud mesh exceeds the 120k-vertex / 5 MiB renderer budget";
    return false;
  }
  if(indices.size()>std::numeric_limits<std::uint32_t>::max()){
    error="Cloud mesh index count exceeds the renderer limit";
    return false;
  }
  if(std::any_of(indices.begin(),indices.end(),[&](std::uint32_t index){return index>=vertices.size();})){
    error="Cloud mesh contains an out-of-range vertex index";
    return false;
  }
  std::array<VkFence,Impl::frames> activeFences{};
  std::uint32_t activeFenceCount=0;
  for(auto fence:r.fences)if(fence)activeFences[activeFenceCount++]=fence;
  if(activeFenceCount&&vkWaitForFences(r.device,activeFenceCount,activeFences.data(),VK_TRUE,UINT64_MAX)!=VK_SUCCESS){
    error="Waiting for the cloud mesh upload failed";
    return false;
  }
  if(vertices.empty()){
    r.cloudIndexCount=0;
    return true;
  }

  auto destroy=[&](VkBuffer& buffer,VkDeviceMemory& memory,VkDeviceSize& capacity){
    if(buffer)vkDestroyBuffer(r.device,buffer,nullptr);
    if(memory)vkFreeMemory(r.device,memory,nullptr);
    buffer=VK_NULL_HANDLE;memory=VK_NULL_HANDLE;capacity=0;
  };
  auto allocate=[&](VkDeviceSize requested,VkBufferUsageFlags usage,VkBuffer& buffer,VkDeviceMemory& memory,VkDeviceSize& capacity){
    if(capacity>=requested)return true;
    destroy(buffer,memory,capacity);
    const VkDeviceSize padded=std::min<VkDeviceSize>(kMaximumCloudBytes,std::max<VkDeviceSize>(requested+requested/4,256u*1024u));
    VkBufferCreateInfo info{VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO};info.size=padded;info.usage=usage;info.sharingMode=VK_SHARING_MODE_EXCLUSIVE;
    if(vkCreateBuffer(r.device,&info,nullptr,&buffer)!=VK_SUCCESS)return false;
    VkMemoryRequirements requirements{};vkGetBufferMemoryRequirements(r.device,buffer,&requirements);
    VkMemoryAllocateInfo allocation{VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO};allocation.allocationSize=requirements.size;allocation.memoryTypeIndex=r.memoryType(requirements.memoryTypeBits,VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT|VK_MEMORY_PROPERTY_HOST_COHERENT_BIT);
    if(allocation.memoryTypeIndex==UINT32_MAX||vkAllocateMemory(r.device,&allocation,nullptr,&memory)!=VK_SUCCESS){
      vkDestroyBuffer(r.device,buffer,nullptr);buffer=VK_NULL_HANDLE;return false;
    }
    if(vkBindBufferMemory(r.device,buffer,memory,0)!=VK_SUCCESS){destroy(buffer,memory,capacity);return false;}
    capacity=padded;
    return true;
  };
  if(!allocate(vertices.size_bytes(),VK_BUFFER_USAGE_VERTEX_BUFFER_BIT,r.cloudVertexBuffer,r.cloudVertexMemory,r.cloudVertexCapacityBytes)||
     !allocate(indices.size_bytes(),VK_BUFFER_USAGE_INDEX_BUFFER_BIT,r.cloudIndexBuffer,r.cloudIndexMemory,r.cloudIndexCapacityBytes)){
    error="Cloud GPU buffer allocation failed";
    r.cloudIndexCount=0;
    return false;
  }
  auto copy=[&](VkDeviceMemory memory,VkDeviceSize size,const void* data){
    void* mapped{};
    if(vkMapMemory(r.device,memory,0,size,0,&mapped)!=VK_SUCCESS)return false;
    std::memcpy(mapped,data,static_cast<std::size_t>(size));
    vkUnmapMemory(r.device,memory);
    return true;
  };
  if(!copy(r.cloudVertexMemory,vertices.size_bytes(),vertices.data())||
     !copy(r.cloudIndexMemory,indices.size_bytes(),indices.data())){
    error="Cloud GPU buffer mapping failed";
    r.cloudIndexCount=0;
    return false;
  }
  r.cloudIndexCount=static_cast<std::uint32_t>(indices.size());
  return true;
}

bool VulkanRenderer::updateMeshRanges(
  std::size_t vertexOffset,
  std::span<const VoxelVertex> vertices,
  std::size_t indexOffset,
  std::span<const std::uint32_t> indices,
  std::size_t shadowIndexOffset,
  std::span<const std::uint32_t> shadowIndices,
  std::string& error){
  auto& r=*impl_;
  if(!r.device){error="Cannot update voxel mesh ranges before renderer initialization";return false;}
  if(vertices.empty()&&indices.empty()&&shadowIndices.empty())return true;

  struct ByteRange {
    std::size_t offset{};
    std::size_t size{};
  };
  auto validate=[&](
    const char* label,
    std::size_t elementOffset,
    std::size_t elementCount,
    std::size_t elementSize,
    VkBuffer buffer,
    VkDeviceMemory memory,
    VkDeviceSize capacity,
    ByteRange& range){
    if(elementCount==0)return true;
    if(!buffer||!memory||capacity==0){error=std::string(label)+" buffer is not allocated";return false;}
    if(elementOffset>std::numeric_limits<std::size_t>::max()/elementSize||
       elementCount>std::numeric_limits<std::size_t>::max()/elementSize){
      error=std::string(label)+" range byte calculation overflowed";
      return false;
    }
    range.offset=elementOffset*elementSize;
    range.size=elementCount*elementSize;
    const auto deviceOffset=static_cast<VkDeviceSize>(range.offset);
    const auto deviceSize=static_cast<VkDeviceSize>(range.size);
    if(static_cast<std::size_t>(deviceOffset)!=range.offset||
       static_cast<std::size_t>(deviceSize)!=range.size){
      error=std::string(label)+" range exceeds Vulkan device-size limits";
      return false;
    }
    if(deviceOffset>capacity||deviceSize>capacity-deviceOffset){
      error=std::string(label)+" range exceeds the allocated buffer capacity";
      return false;
    }
    return true;
  };

  ByteRange vertexRange{};
  ByteRange indexRange{};
  ByteRange shadowIndexRange{};
  if(!validate("Voxel vertex",vertexOffset,vertices.size(),sizeof(VoxelVertex),r.vertexBuffer,r.vertexMemory,r.vertexCapacityBytes,vertexRange)||
     !validate("Voxel index",indexOffset,indices.size(),sizeof(std::uint32_t),r.indexBuffer,r.indexMemory,r.indexCapacityBytes,indexRange)||
     !validate("Shadow index",shadowIndexOffset,shadowIndices.size(),sizeof(std::uint32_t),r.shadowIndexBuffer,r.shadowIndexMemory,r.shadowIndexCapacityBytes,shadowIndexRange)){
    return false;
  }

  std::array<VkFence,Impl::frames> activeFences{};
  std::uint32_t activeFenceCount=0;
  for(auto fence:r.fences)if(fence)activeFences[activeFenceCount++]=fence;
  if(activeFenceCount&&vkWaitForFences(r.device,activeFenceCount,activeFences.data(),VK_TRUE,UINT64_MAX)!=VK_SUCCESS){
    error="Waiting for voxel mesh range updates failed";
    return false;
  }

  void* vertexMapped{};
  void* indexMapped{};
  void* shadowIndexMapped{};
  bool vertexIsMapped=false;
  bool indexIsMapped=false;
  bool shadowIndexIsMapped=false;
  auto map=[&](bool requested,VkDeviceMemory memory,void*& mapped,bool& isMapped,const char* label){
    if(!requested)return true;
    if(vkMapMemory(r.device,memory,0,VK_WHOLE_SIZE,0,&mapped)!=VK_SUCCESS){
      error=std::string(label)+" buffer map failed";
      return false;
    }
    isMapped=true;
    return true;
  };
  if(!map(!vertices.empty(),r.vertexMemory,vertexMapped,vertexIsMapped,"Voxel vertex")||
     !map(!indices.empty(),r.indexMemory,indexMapped,indexIsMapped,"Voxel index")||
     !map(!shadowIndices.empty(),r.shadowIndexMemory,shadowIndexMapped,shadowIndexIsMapped,"Shadow index")){
    if(shadowIndexIsMapped)vkUnmapMemory(r.device,r.shadowIndexMemory);
    if(indexIsMapped)vkUnmapMemory(r.device,r.indexMemory);
    if(vertexIsMapped)vkUnmapMemory(r.device,r.vertexMemory);
    return false;
  }

  if(vertexIsMapped)std::memcpy(static_cast<std::byte*>(vertexMapped)+vertexRange.offset,vertices.data(),vertexRange.size);
  if(indexIsMapped)std::memcpy(static_cast<std::byte*>(indexMapped)+indexRange.offset,indices.data(),indexRange.size);
  if(shadowIndexIsMapped)std::memcpy(static_cast<std::byte*>(shadowIndexMapped)+shadowIndexRange.offset,shadowIndices.data(),shadowIndexRange.size);

  if(shadowIndexIsMapped)vkUnmapMemory(r.device,r.shadowIndexMemory);
  if(indexIsMapped)vkUnmapMemory(r.device,r.indexMemory);
  if(vertexIsMapped)vkUnmapMemory(r.device,r.vertexMemory);
  return true;
}

void VulkanRenderer::setViewProjection(const std::array<float,16>& matrix,const std::array<float,16>& lightMatrix,const std::array<float,3>& cameraPosition){impl_->push.viewProjection=matrix;impl_->push.lightViewProjection=lightMatrix;impl_->push.cameraAndLight[0]=cameraPosition[0];impl_->push.cameraAndLight[1]=cameraPosition[1];impl_->push.cameraAndLight[2]=cameraPosition[2];}

void VulkanRenderer::setCameraBasis(const std::array<float,3>& rightScaled,const std::array<float,3>& upScaled,const std::array<float,3>& forward){
  impl_->push.cameraRight={rightScaled[0],rightScaled[1],rightScaled[2],0.0f};
  impl_->push.cameraUp={upScaled[0],upScaled[1],upScaled[2],0.0f};
  impl_->push.cameraForward={forward[0],forward[1],forward[2],0.0f};
}

void VulkanRenderer::setSunDirection(const std::array<float,3>& direction,float skyTimeSeconds){
  const float len=std::max(1.0e-6f,std::sqrt(direction[0]*direction[0]+direction[1]*direction[1]+direction[2]*direction[2]));
  const float x=direction[0]/len;
  const float y=direction[1]/len;
  const float z=direction[2]/len;
  impl_->push.sunDirection={x,y,z,skyTimeSeconds};
  constexpr float sunDistance=900.0f;
  impl_->push.sunPosition={
    impl_->push.cameraAndLight[0]+x*sunDistance,
    impl_->push.cameraAndLight[1]+y*sunDistance,
    impl_->push.cameraAndLight[2]+z*sunDistance,
    1.0f
  };
}

void VulkanRenderer::setRuntimeQuality(float shadowStrength,float atmosphereStrength,float waterQuality,bool proceduralPbr){
  auto& r=*impl_;
  const float shadow=r.shadowsRequested?std::clamp(shadowStrength,0.0f,1.0f):0.0f;
  r.push.renderParams[0]=shadow;
  r.push.renderParams[1]=std::clamp(atmosphereStrength,0.0f,1.5f);
  r.push.renderParams[2]=std::clamp(waterQuality,0.0f,1.5f);
  r.proceduralPbr=proceduralPbr;
  r.push.renderParams[3]=proceduralPbr?1.0f:0.0f;
  r.realtimeShadows=r.shadowsRequested&&shadow>0.05f;
}

void VulkanRenderer::setOverlayState(const OverlayState& state){
  auto& r=*impl_;
  r.overlay=state;
}

void VulkanRenderer::setAtmosphereState(const AtmosphereState& state){
  AtmosphereState sanitized{};
  auto finite=[](float value,float fallback){return std::isfinite(value)?value:fallback;};
  sanitized.weather={
    std::clamp(finite(state.weather[0],sanitized.weather[0]),0.0f,1.0f),
    std::clamp(finite(state.weather[1],sanitized.weather[1]),0.0f,1.0f),
    std::clamp(finite(state.weather[2],sanitized.weather[2]),0.0f,1.0f),
    std::clamp(finite(state.weather[3],sanitized.weather[3]),0.0f,1.0f)};
  sanitized.cloud={
    std::clamp(finite(state.cloud[0],sanitized.cloud[0]),0.0f,1.0f),
    std::clamp(finite(state.cloud[1],sanitized.cloud[1]),0.0f,4.0f),
    std::clamp(finite(state.cloud[2],sanitized.cloud[2]),4.0f,32.0f),
    std::clamp(finite(state.cloud[3],sanitized.cloud[3]),0.0f,1.0f)};
  sanitized.shafts={
    std::clamp(finite(state.shafts[0],sanitized.shafts[0]),0.0f,2.0f),
    std::clamp(finite(state.shafts[1],sanitized.shafts[1]),4.0f,12.0f),
    std::clamp(finite(state.shafts[2],sanitized.shafts[2]),0.0f,1.0f),
    std::clamp(finite(state.shafts[3],sanitized.shafts[3]),0.0f,1.0f)};
  sanitized.rain={
    std::clamp(finite(state.rain[0],sanitized.rain[0]),0.0f,2.0f),
    std::clamp(finite(state.rain[1],sanitized.rain[1]),0.1f,2.0f),
    std::clamp(finite(state.rain[2],sanitized.rain[2]),0.0f,1.0f),
    std::clamp(finite(state.rain[3],sanitized.rain[3]),0.0f,2.0f)};
  sanitized.post={
    std::clamp(finite(state.post[0],sanitized.post[0]),-4.0f,4.0f),
    std::clamp(finite(state.post[1],sanitized.post[1]),0.0f,1.0f),
    std::clamp(finite(state.post[2],sanitized.post[2]),0.0f,1.0f),
    0.0f};
  impl_->atmosphere=sanitized;
}

bool VulkanRenderer::requestScreenshot(const ScreenshotRequest& request,std::string& error){
  auto& r=*impl_;
  if(!r.device||!r.swapchain){
    error="Cannot capture a screenshot before renderer initialization";
    return false;
  }
  if(request.outputPath.empty()){
    error="Screenshot output path is empty";
    return false;
  }
  if(r.queuedScreenshot||r.screenshotCopyInFlight||r.screenshotService.busy()){
    error="A screenshot is already in progress";
    return false;
  }
  if(!r.screenshotTransferSupported){
    error="The current Vulkan surface format does not support screenshot readback";
    return false;
  }
  const auto maxWidth=std::min(request.maxWidth,MaxScreenshotWidth);
  const auto maxHeight=std::min(request.maxHeight,MaxScreenshotHeight);
  if(maxWidth==0||maxHeight==0){
    error="Screenshot limits must be non-zero";
    return false;
  }
  if(r.extent.width==0||r.extent.height==0||
     r.extent.width>maxWidth||r.extent.height>maxHeight){
    error="Native framebuffer exceeds the requested screenshot safety limit";
    return false;
  }

  ScreenshotRequest normalized=request;
  normalized.maxWidth=maxWidth;
  normalized.maxHeight=maxHeight;
  if(normalized.outputPath.extension()!=".png"&&normalized.outputPath.extension()!=".PNG"){
    normalized.outputPath+=".png";
  }
  r.screenshotService.reset();
  r.queuedScreenshot=normalized;
  r.screenshotState={};
  r.screenshotState.status=ScreenshotStatus::Queued;
  r.screenshotState.outputPath=normalized.outputPath;
  r.screenshotState.width=r.extent.width;
  r.screenshotState.height=r.extent.height;
  r.screenshotState.requestedTwoTimes=normalized.requestTwoTimes;
  // The current renderer owns native-size attachments. A 2x request is never
  // allowed to rebuild the live swapchain or risk an out-of-memory device loss;
  // it safely records the native frame and reports the fallback explicitly.
  r.screenshotState.supersampled=false;
  r.screenshotState.usedNativeFallback=normalized.requestTwoTimes;
  error.clear();
  return true;
}

ScreenshotResult VulkanRenderer::screenshotResult()const{
  const auto encoderState=impl_->screenshotService.result();
  return encoderState.status==ScreenshotStatus::Idle?impl_->screenshotState:encoderState;
}

bool VulkanRenderer::surfaceNeedsRefresh()const{
  if(!impl_->window||!impl_->device)return false;
  int width=0,height=0;
  glfwGetFramebufferSize(impl_->window,&width,&height);
  if(width<=0||height<=0)return false;
  return impl_->surfaceOutOfDate||impl_->extent.width!=static_cast<std::uint32_t>(width)||impl_->extent.height!=static_cast<std::uint32_t>(height);
}

void VulkanRenderer::waitIdle(){if(impl_->device)vkDeviceWaitIdle(impl_->device);}
const std::string& VulkanRenderer::deviceName()const{return impl_->gpu;}
bool VulkanRenderer::rayTracingAvailable()const{return impl_->rt;}

} // namespace koa
