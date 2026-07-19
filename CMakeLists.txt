cmake_minimum_required(VERSION 3.24)
project(KoaVoxel VERSION 0.1.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

option(KOAVOXEL_BUILD_APP "Build the Vulkan desktop application" ON)
option(KOAVOXEL_BUILD_TESTS "Build deterministic world tests" ON)

add_library(koa_world
    src/game/adventure.cpp
    src/game/builder.cpp
    src/game/creative_inventory.cpp
    src/game/creative_mode.cpp
    src/game/photo_mode.cpp
    src/world/adventure_world_generator.cpp
    src/world/block.cpp
    src/world/terrain_generator.cpp
    src/world/world.cpp
    src/world/storage.cpp
    src/world/greedy_mesher.cpp
)
target_include_directories(koa_world PUBLIC include)
target_compile_definitions(koa_world PUBLIC NOMINMAX WIN32_LEAN_AND_MEAN)
if(MSVC)
  target_compile_options(koa_world PRIVATE /W4 /permissive- /utf-8)
else()
  target_compile_options(koa_world PRIVATE -Wall -Wextra -Wpedantic)
endif()

add_library(koa_settings
    src/app/settings.cpp
)
target_include_directories(koa_settings PUBLIC include)
target_compile_definitions(koa_settings PUBLIC NOMINMAX WIN32_LEAN_AND_MEAN)
if(MSVC)
  target_compile_options(koa_settings PRIVATE /W4 /permissive- /utf-8)
else()
  target_compile_options(koa_settings PRIVATE -Wall -Wextra -Wpedantic)
endif()

add_library(koa_app_shell
    src/app/game_app.cpp
    src/app/input_router.cpp
    src/app/world_catalog.cpp
)
target_include_directories(koa_app_shell PUBLIC include)
target_compile_definitions(koa_app_shell PUBLIC NOMINMAX WIN32_LEAN_AND_MEAN)
if(MSVC)
  target_compile_options(koa_app_shell PRIVATE /W4 /permissive- /utf-8)
else()
  target_compile_options(koa_app_shell PRIVATE -Wall -Wextra -Wpedantic)
endif()

add_library(koa_atmosphere
    src/render/atmosphere.cpp
)
target_include_directories(koa_atmosphere PUBLIC include)
target_compile_definitions(koa_atmosphere PUBLIC NOMINMAX WIN32_LEAN_AND_MEAN)
if(MSVC)
  target_compile_options(koa_atmosphere PRIVATE /W4 /permissive- /utf-8)
else()
  target_compile_options(koa_atmosphere PRIVATE -Wall -Wextra -Wpedantic)
endif()

add_library(koa_screenshot
    src/render/screenshot_service.cpp
)
target_include_directories(koa_screenshot PUBLIC include)
target_compile_definitions(koa_screenshot PUBLIC NOMINMAX WIN32_LEAN_AND_MEAN)
if(WIN32)
  target_link_libraries(koa_screenshot PUBLIC windowscodecs ole32)
endif()
if(MSVC)
  target_compile_options(koa_screenshot PRIVATE /W4 /permissive- /utf-8)
else()
  target_compile_options(koa_screenshot PRIVATE -Wall -Wextra -Wpedantic)
endif()

add_library(koa_audio
    src/audio/audio_engine.cpp
)
target_include_directories(koa_audio PUBLIC include)
target_compile_definitions(koa_audio PUBLIC NOMINMAX WIN32_LEAN_AND_MEAN)
if(WIN32)
  target_link_libraries(koa_audio PUBLIC xaudio2 ole32)
endif()
if(MSVC)
  target_compile_options(koa_audio PRIVATE /W4 /permissive- /utf-8)
else()
  target_compile_options(koa_audio PRIVATE -Wall -Wextra -Wpedantic)
endif()

add_library(koa_player_collision
    src/game/player_collision.cpp
)
target_include_directories(koa_player_collision PUBLIC include)
target_link_libraries(koa_player_collision PUBLIC koa_world)
target_compile_definitions(koa_player_collision PUBLIC NOMINMAX WIN32_LEAN_AND_MEAN)
if(MSVC)
  target_compile_options(koa_player_collision PRIVATE /W4 /permissive- /utf-8)
else()
  target_compile_options(koa_player_collision PRIVATE -Wall -Wextra -Wpedantic)
endif()

if(KOAVOXEL_BUILD_APP)
  include(FetchContent)
  set(GLFW_BUILD_DOCS OFF CACHE BOOL "" FORCE)
  set(GLFW_BUILD_TESTS OFF CACHE BOOL "" FORCE)
  set(GLFW_BUILD_EXAMPLES OFF CACHE BOOL "" FORCE)
  FetchContent_Declare(glfw
    GIT_REPOSITORY https://github.com/glfw/glfw.git
    GIT_TAG 3.4)
  FetchContent_Declare(vulkan_headers
    GIT_REPOSITORY https://github.com/KhronosGroup/Vulkan-Headers.git
    GIT_TAG vulkan-sdk-1.4.304.1)
  FetchContent_Declare(volk
    GIT_REPOSITORY https://github.com/zeux/volk.git
    GIT_TAG 1.4.304)
  set(BUILD_TESTING OFF CACHE BOOL "" FORCE)
  set(ENABLE_GLSLANG_BINARIES ON CACHE BOOL "" FORCE)
  set(ENABLE_OPT OFF CACHE BOOL "" FORCE)
  set(ENABLE_HLSL OFF CACHE BOOL "" FORCE)
  FetchContent_Declare(glslang
    GIT_REPOSITORY https://github.com/KhronosGroup/glslang.git
    GIT_TAG 15.1.0)
  FetchContent_MakeAvailable(glfw vulkan_headers volk glslang)
  target_link_libraries(volk PUBLIC Vulkan::Headers)

  add_executable(koa_voxel
    src/main.cpp
    src/render/vulkan_renderer.cpp
  )
  if(WIN32)
    set_target_properties(koa_voxel PROPERTIES WIN32_EXECUTABLE TRUE)
  endif()
  target_include_directories(koa_voxel PRIVATE include ${vulkan_headers_SOURCE_DIR}/include)
  target_link_libraries(koa_voxel PRIVATE koa_world koa_settings koa_app_shell koa_atmosphere koa_screenshot koa_audio koa_player_collision glfw volk)
  if(WIN32)
    target_link_libraries(koa_voxel PRIVATE windowscodecs ole32)
  endif()
  target_compile_definitions(koa_voxel PRIVATE VK_NO_PROTOTYPES GLFW_INCLUDE_NONE)
  set(SHADER_OUTPUT_DIR "${CMAKE_CURRENT_BINARY_DIR}/shaders")
  add_custom_command(OUTPUT "${SHADER_OUTPUT_DIR}/voxel.vert.spv"
    COMMAND ${CMAKE_COMMAND} -E make_directory "${SHADER_OUTPUT_DIR}"
    COMMAND $<TARGET_FILE:glslang-standalone> -V --target-env vulkan1.3
            -o "${SHADER_OUTPUT_DIR}/voxel.vert.spv" "${CMAKE_CURRENT_SOURCE_DIR}/shaders/voxel.vert"
    DEPENDS shaders/voxel.vert glslang-standalone VERBATIM)
  add_custom_command(OUTPUT "${SHADER_OUTPUT_DIR}/voxel.frag.spv"
    COMMAND $<TARGET_FILE:glslang-standalone> -V --target-env vulkan1.3
            -o "${SHADER_OUTPUT_DIR}/voxel.frag.spv" "${CMAKE_CURRENT_SOURCE_DIR}/shaders/voxel.frag"
    DEPENDS shaders/voxel.frag glslang-standalone VERBATIM)
  add_custom_command(OUTPUT "${SHADER_OUTPUT_DIR}/sky.vert.spv"
    COMMAND $<TARGET_FILE:glslang-standalone> -V --target-env vulkan1.3
            -o "${SHADER_OUTPUT_DIR}/sky.vert.spv" "${CMAKE_CURRENT_SOURCE_DIR}/shaders/sky.vert"
    DEPENDS shaders/sky.vert glslang-standalone VERBATIM)
  add_custom_command(OUTPUT "${SHADER_OUTPUT_DIR}/sky.frag.spv"
    COMMAND $<TARGET_FILE:glslang-standalone> -V --target-env vulkan1.3
            -o "${SHADER_OUTPUT_DIR}/sky.frag.spv" "${CMAKE_CURRENT_SOURCE_DIR}/shaders/sky.frag"
    DEPENDS shaders/sky.frag glslang-standalone VERBATIM)
  add_custom_command(OUTPUT "${SHADER_OUTPUT_DIR}/final.frag.spv"
    COMMAND $<TARGET_FILE:glslang-standalone> -V --target-env vulkan1.3
            -o "${SHADER_OUTPUT_DIR}/final.frag.spv" "${CMAKE_CURRENT_SOURCE_DIR}/shaders/final.frag"
    DEPENDS shaders/final.frag glslang-standalone VERBATIM)
  add_custom_command(OUTPUT "${SHADER_OUTPUT_DIR}/sun_shafts.frag.spv"
    COMMAND $<TARGET_FILE:glslang-standalone> -V --target-env vulkan1.3
            -o "${SHADER_OUTPUT_DIR}/sun_shafts.frag.spv" "${CMAKE_CURRENT_SOURCE_DIR}/shaders/sun_shafts.frag"
    DEPENDS shaders/sun_shafts.frag glslang-standalone VERBATIM)
  add_custom_target(koa_shaders DEPENDS
    "${SHADER_OUTPUT_DIR}/voxel.vert.spv"
    "${SHADER_OUTPUT_DIR}/voxel.frag.spv"
    "${SHADER_OUTPUT_DIR}/sky.vert.spv"
    "${SHADER_OUTPUT_DIR}/sky.frag.spv"
    "${SHADER_OUTPUT_DIR}/final.frag.spv"
    "${SHADER_OUTPUT_DIR}/sun_shafts.frag.spv")
  add_dependencies(koa_voxel koa_shaders)
  target_compile_definitions(koa_voxel PRIVATE KOA_SHADER_DIR="${SHADER_OUTPUT_DIR}" KOA_ASSET_DIR="${CMAKE_CURRENT_SOURCE_DIR}/assets")
  if(MSVC)
    target_compile_options(koa_voxel PRIVATE /W4 /permissive- /utf-8)
  endif()
endif()

if(KOAVOXEL_BUILD_TESTS)
  enable_testing()
  add_executable(koa_world_tests tests/world_tests.cpp)
  target_link_libraries(koa_world_tests PRIVATE koa_world)
  add_test(NAME koa_world_tests COMMAND koa_world_tests)
  add_executable(koa_creative_tests tests/creative_mode_tests.cpp)
  target_link_libraries(koa_creative_tests PRIVATE koa_world)
  add_test(NAME koa_creative_tests COMMAND koa_creative_tests)
  add_executable(koa_creative_inventory_tests tests/creative_inventory_tests.cpp)
  target_link_libraries(koa_creative_inventory_tests PRIVATE koa_world)
  add_test(NAME koa_creative_inventory_tests COMMAND koa_creative_inventory_tests)
  add_executable(koa_settings_tests tests/settings_tests.cpp)
  target_link_libraries(koa_settings_tests PRIVATE koa_settings)
  add_test(NAME koa_settings_tests COMMAND koa_settings_tests)
  add_executable(koa_player_collision_tests tests/player_collision_tests.cpp)
  target_link_libraries(koa_player_collision_tests PRIVATE koa_player_collision)
  add_test(NAME koa_player_collision_tests COMMAND koa_player_collision_tests)
  add_executable(koa_adventure_tests tests/adventure_tests.cpp)
  target_link_libraries(koa_adventure_tests PRIVATE koa_world)
  add_test(NAME koa_adventure_tests COMMAND koa_adventure_tests)
  add_executable(koa_adventure_world_generator_tests tests/adventure_world_generator_tests.cpp)
  target_link_libraries(koa_adventure_world_generator_tests PRIVATE koa_world)
  add_test(NAME koa_adventure_world_generator_tests COMMAND koa_adventure_world_generator_tests)
  add_executable(koa_app_shell_tests tests/app_shell_tests.cpp)
  target_link_libraries(koa_app_shell_tests PRIVATE koa_app_shell koa_settings)
  add_test(NAME koa_app_shell_tests COMMAND koa_app_shell_tests)
  add_executable(koa_atmosphere_tests tests/atmosphere_tests.cpp)
  target_link_libraries(koa_atmosphere_tests PRIVATE koa_atmosphere)
  add_test(NAME koa_atmosphere_tests COMMAND koa_atmosphere_tests)
  add_executable(koa_photo_mode_tests tests/photo_mode_tests.cpp)
  target_link_libraries(koa_photo_mode_tests PRIVATE koa_world)
  add_test(NAME koa_photo_mode_tests COMMAND koa_photo_mode_tests)
  add_executable(koa_screenshot_service_tests tests/screenshot_service_tests.cpp)
  target_link_libraries(koa_screenshot_service_tests PRIVATE koa_screenshot)
  add_test(NAME koa_screenshot_service_tests COMMAND koa_screenshot_service_tests)
  add_executable(koa_terrain_preset_tests tests/terrain_preset_tests.cpp)
  target_link_libraries(koa_terrain_preset_tests PRIVATE koa_world)
  add_test(NAME koa_terrain_preset_tests COMMAND koa_terrain_preset_tests)
endif()
