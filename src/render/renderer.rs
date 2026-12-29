use crate::app::settings::{CloudStyle, Settings};
use crate::game::clock::{world_daylight_from_ticks, world_sun_direction_from_ticks};
use crate::game::entities::EntityVertex;
use crate::game::weather::WeatherSample;
use crate::render::atmosphere::VoxelCloudMesh;
use crate::render::frustum::Frustum;
use crate::render::item_models::{ItemMesh, ItemVertex, HELD_BOXES};
use crate::render::textures::{
    generate_procedural_textures, CLOUD_3D_SIZE, MIP_LEVELS, TEX_SIZE,
};
use crate::render::uniforms::{
    AtmosphereUniform, ChunkFadeUniform, FrameUniform, ParticleUniform, PassParamsUniform,
    ShadowUniform, WireframeUniform,
};
use crate::world::block::{tex_layer, BlockRegistry};
use crate::world::dimension::DimensionId;
use crate::world::mesher::{SectionMesh, SubMesh, VoxelVertex};
use crate::world::types::{IVec3, SectionCoord, SECTION_SIZE_I32};
use glam::{Mat4, Vec3, Vec4};
use rustc_hash::FxHashMap;
use std::sync::Arc;
use wgpu::util::DeviceExt;
use winit::window::Window;

const SHADOW_RES: u32 = 2048;
const BLOOM_MIPS: usize = 5;
const CHUNK_FADE_BUCKETS: usize = 64;
const CHUNK_FADE_SECS: f32 = 0.28;
const PARTICLE_COUNT: u32 = 384;

struct GpuSubMesh {
    vb: wgpu::Buffer,
    ib: wgpu::Buffer,
    index_count: u32,
}

#[allow(dead_code)]
struct GpuChunk {
    coord: SectionCoord,
    revision: u64,
    upload_time: f32,
    opaque: Option<GpuSubMesh>,
    cutout: Option<GpuSubMesh>,
    water: Option<GpuSubMesh>,
}

#[allow(dead_code)]
struct RenderTargets {
    width: u32,
    height: u32,
    half_w: u32,
    half_h: u32,
    hdr_color: wgpu::Texture,
    hdr_color_view: wgpu::TextureView,
    hdr_opaque_copy: wgpu::Texture,
    hdr_opaque_copy_view: wgpu::TextureView,
    g_normal_rough: wgpu::Texture,
    g_normal_rough_view: wgpu::TextureView,
    scene_depth: wgpu::Texture,
    scene_depth_view: wgpu::TextureView,
    scene_depth_copy: wgpu::Texture,
    scene_depth_copy_view: wgpu::TextureView,
    gtao_raw: wgpu::Texture,
    gtao_raw_view: wgpu::TextureView,
    gtao_blur: wgpu::Texture,
    gtao_blur_view: wgpu::TextureView,
    clouds: wgpu::Texture,
    clouds_view: wgpu::TextureView,
    volumetrics: wgpu::Texture,
    volumetrics_view: wgpu::TextureView,
    bloom_mips: Vec<(wgpu::Texture, wgpu::TextureView, u32, u32)>,
}

pub struct RenderStats {
    pub gpu_name: String,
    pub backend: String,
    pub uploaded_chunks: usize,
    pub visible_chunks: usize,
}

pub struct Renderer {
    /// Strength of the red moon tint on the night sky (0..1).
    pub red_moon: f32,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    gpu_name: String,
    backend_name: String,

    targets: RenderTargets,

    // Persistent GPU resources
    _albedo_tex: wgpu::Texture,
    albedo_view: wgpu::TextureView,
    _normal_tex: wgpu::Texture,
    _normal_view: wgpu::TextureView,
    _orm_tex: wgpu::Texture,
    _orm_view: wgpu::TextureView,
    _cloud_3d_tex: wgpu::Texture,
    cloud_3d_view: wgpu::TextureView,

    _shadow_tex: wgpu::Texture,
    shadow_array_view: wgpu::TextureView,
    shadow_cascade_views: [wgpu::TextureView; 3],

    block_sampler: wgpu::Sampler,
    linear_sampler: wgpu::Sampler,
    cloud_sampler: wgpu::Sampler,
    shadow_sampler: wgpu::Sampler,

    frame_buf: wgpu::Buffer,
    shadow_buf: wgpu::Buffer,
    atmo_buf: wgpu::Buffer,
    wireframe_buf: wgpu::Buffer,
    particle_buf: wgpu::Buffer,
    _chunk_fade_buf: wgpu::Buffer,
    chunk_fade_stride: u32,
    shadow_pass_bufs: [wgpu::Buffer; 3],
    bloom_down_bufs: [wgpu::Buffer; BLOOM_MIPS],
    bloom_up_bufs: [wgpu::Buffer; BLOOM_MIPS - 1],

    // Bind groups (recreated when resize changes render targets)
    global_bg: wgpu::BindGroup,
    sky_bg: wgpu::BindGroup,
    voxel_tex_bg: wgpu::BindGroup,
    chunk_fade_bg: wgpu::BindGroup,
    wireframe_bg: wgpu::BindGroup,
    particle_bg: wgpu::BindGroup,
    shadow_bgs: [wgpu::BindGroup; 3],
    gtao_bg: wgpu::BindGroup,
    gtao_blur_bg: wgpu::BindGroup,
    clouds_bg: wgpu::BindGroup,
    volumetrics_bg: wgpu::BindGroup,
    water_bg: wgpu::BindGroup,
    bloom_down_bgs: Vec<wgpu::BindGroup>,
    bloom_up_bgs: Vec<wgpu::BindGroup>,
    composite_bg: wgpu::BindGroup,

    // Layouts needed for resize rebuild
    gtao_bgl: wgpu::BindGroupLayout,
    clouds_bgl: wgpu::BindGroupLayout,
    volumetrics_bgl: wgpu::BindGroupLayout,
    water_bgl: wgpu::BindGroupLayout,
    bloom_bgl: wgpu::BindGroupLayout,
    composite_bgl: wgpu::BindGroupLayout,

    // Pipelines
    shadow_pipeline: wgpu::RenderPipeline,
    entity_shadow_pipeline: wgpu::RenderPipeline,
    opaque_pipeline: wgpu::RenderPipeline,
    cutout_pipeline: wgpu::RenderPipeline,
    entity_pipeline: wgpu::RenderPipeline,
    voxel_cloud_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    gtao_pipeline: wgpu::RenderPipeline,
    gtao_blur_pipeline: wgpu::RenderPipeline,
    clouds_pipeline: wgpu::RenderPipeline,
    volumetrics_pipeline: wgpu::RenderPipeline,
    water_pipeline: wgpu::RenderPipeline,
    wireframe_pipeline: wgpu::RenderPipeline,
    particles_pipeline: wgpu::RenderPipeline,
    bloom_down_pipeline: wgpu::RenderPipeline,
    bloom_up_pipeline: wgpu::RenderPipeline,
    composite_pipeline: wgpu::RenderPipeline,
    held_pipeline: wgpu::RenderPipeline,
    held_vb: wgpu::Buffer,
    held_ib: wgpu::Buffer,

    chunks: FxHashMap<SectionCoord, GpuChunk>,
    uploaded_revs: FxHashMap<SectionCoord, u64>,
    entity_vb: wgpu::Buffer,
    entity_vb_cap: usize,
    entity_ib: wgpu::Buffer,
    entity_ib_cap: usize,
    entity_index_count: u32,
    block_icon_images: Vec<egui::ColorImage>,
    voxel_cloud_mesh: Option<GpuSubMesh>,
    voxel_cloud_completed_drift: f64,
    effective_horizon_dist: f32,
    target_horizon_dist: f32,

    pub egui_renderer: egui_wgpu::Renderer,
}

impl Renderer {
    pub fn new(window: Arc<Window>) -> Result<Self, String> {
        let size = window.inner_size();
        let width = size.width.max(1);
        let height = size.height.max(1);

        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN | wgpu::Backends::DX12,
            ..Default::default()
        });

        let surface = instance
            .create_surface(window)
            .map_err(|e| format!("create_surface failed: {e}"))?;

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .ok_or_else(|| "No suitable GPU adapter found".to_string())?;

        let info = adapter.get_info();
        let gpu_name = info.name.clone();
        let backend_name = format!("{:?}", info.backend);
        log::info!("Selected GPU: {} ({:?})", gpu_name, info.backend);

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("koa-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))
        .map_err(|e| format!("request_device failed: {e}"))?;

        let caps = surface.get_capabilities(&adapter);
        // egui-wgpu prefers non-sRGB (Bgra8Unorm / Rgba8Unorm), and AgX outputs display-sRGB directly!
        let surface_format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .unwrap_or(caps.formats[0]);

        let present_mode = if caps.present_modes.contains(&wgpu::PresentMode::Mailbox) {
            wgpu::PresentMode::Mailbox
        } else if caps.present_modes.contains(&wgpu::PresentMode::Fifo) {
            wgpu::PresentMode::Fifo
        } else {
            caps.present_modes[0]
        };

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            width,
            height,
            present_mode,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let targets = create_render_targets(&device, width, height);

        // Generate procedural PBR textures + 3D cloud noise + 3D isometric UI icons
        let proc_tex = generate_procedural_textures();
        let registry = BlockRegistry::new();
        let mut block_icon_images =
            crate::render::icons::generate_block_icon_images(&registry, &proc_tex);
        block_icon_images.extend(crate::render::icons::generate_equipment_icons(&registry));
        let layers = tex_layer::TEXTURE_LAYER_COUNT;

        let upload_array = |label: &str, format: wgpu::TextureFormat, mips: &[Vec<u8>]| {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: TEX_SIZE,
                    height: TEX_SIZE,
                    depth_or_array_layers: layers,
                },
                mip_level_count: MIP_LEVELS,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            for (mip, data) in mips.iter().enumerate() {
                let mip_size = (TEX_SIZE >> mip).max(1);
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &tex,
                        mip_level: mip as u32,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    data,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(mip_size * 4),
                        rows_per_image: Some(mip_size),
                    },
                    wgpu::Extent3d {
                        width: mip_size,
                        height: mip_size,
                        depth_or_array_layers: layers,
                    },
                );
            }
            let view = tex.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            });
            (tex, view)
        };

        let (albedo_tex, albedo_view) = upload_array(
            "albedo-array",
            wgpu::TextureFormat::Rgba8UnormSrgb,
            &proc_tex.albedo_mips,
        );
        let (normal_tex, normal_view) = upload_array(
            "normal-array",
            wgpu::TextureFormat::Rgba8Unorm,
            &proc_tex.normal_mips,
        );
        let (orm_tex, orm_view) = upload_array(
            "orm-array",
            wgpu::TextureFormat::Rgba8Unorm,
            &proc_tex.orm_mips,
        );

        let cloud_3d_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cloud-3d"),
            size: wgpu::Extent3d {
                width: CLOUD_3D_SIZE,
                height: CLOUD_3D_SIZE,
                depth_or_array_layers: CLOUD_3D_SIZE,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &cloud_3d_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &proc_tex.cloud_noise_3d,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(CLOUD_3D_SIZE * 4),
                rows_per_image: Some(CLOUD_3D_SIZE),
            },
            wgpu::Extent3d {
                width: CLOUD_3D_SIZE,
                height: CLOUD_3D_SIZE,
                depth_or_array_layers: CLOUD_3D_SIZE,
            },
        );
        let cloud_3d_view = cloud_3d_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let shadow_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("csm-shadow"),
            size: wgpu::Extent3d {
                width: SHADOW_RES,
                height: SHADOW_RES,
                depth_or_array_layers: 3,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shadow_array_view = shadow_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let shadow_cascade_views = std::array::from_fn(|i| {
            shadow_tex.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: i as u32,
                array_layer_count: Some(1),
                ..Default::default()
            })
        });

        let block_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("block-sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            anisotropy_clamp: 16,
            ..Default::default()
        });

        let linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("linear-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let cloud_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("cloud-3d-sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow-pcf-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });

        let mk_uniform = |label: &str, size: usize| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };

        let frame_buf = mk_uniform("frame-ubo", std::mem::size_of::<FrameUniform>());
        let shadow_buf = mk_uniform("shadow-ubo", std::mem::size_of::<ShadowUniform>());
        let atmo_buf = mk_uniform("atmo-ubo", std::mem::size_of::<AtmosphereUniform>());
        let wireframe_buf = mk_uniform("wireframe-ubo", std::mem::size_of::<WireframeUniform>());
        let particle_buf = mk_uniform("particle-ubo", std::mem::size_of::<ParticleUniform>());

        let chunk_fade_stride = device.limits().min_uniform_buffer_offset_alignment.max(256);
        let chunk_fade_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("chunk-fade-dyn-ubo"),
            size: (CHUNK_FADE_BUCKETS as u64) * (chunk_fade_stride as u64),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        for i in 0..CHUNK_FADE_BUCKETS {
            let fade = i as f32 / (CHUNK_FADE_BUCKETS - 1) as f32;
            let u = ChunkFadeUniform {
                params: [fade, 0.0, 0.0, 0.0],
            };
            queue.write_buffer(
                &chunk_fade_buf,
                (i as u64) * (chunk_fade_stride as u64),
                bytemuck::bytes_of(&u),
            );
        }

        let shadow_pass_bufs = std::array::from_fn(|i| {
            mk_uniform(&format!("shadow-pass-{i}"), std::mem::size_of::<PassParamsUniform>())
        });
        let bloom_down_bufs = std::array::from_fn(|i| {
            mk_uniform(&format!("bloom-down-{i}"), std::mem::size_of::<PassParamsUniform>())
        });
        let bloom_up_bufs = std::array::from_fn(|i| {
            mk_uniform(&format!("bloom-up-{i}"), std::mem::size_of::<PassParamsUniform>())
        });

        // Bind group layouts
        let global_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("global-bgl"),
            entries: &[
                ubo_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                ubo_entry(1, wgpu::ShaderStages::VERTEX_FRAGMENT),
                ubo_entry(2, wgpu::ShaderStages::VERTEX_FRAGMENT),
            ],
        });

        let voxel_tex_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("voxel-tex-bgl"),
            entries: &[
                tex_entry(0, wgpu::ShaderStages::FRAGMENT, wgpu::TextureViewDimension::D2Array, wgpu::TextureSampleType::Float { filterable: true }),
                tex_entry(1, wgpu::ShaderStages::FRAGMENT, wgpu::TextureViewDimension::D2Array, wgpu::TextureSampleType::Float { filterable: true }),
                tex_entry(2, wgpu::ShaderStages::FRAGMENT, wgpu::TextureViewDimension::D2Array, wgpu::TextureSampleType::Float { filterable: true }),
                sampler_entry(3, wgpu::ShaderStages::FRAGMENT, wgpu::SamplerBindingType::Filtering),
                tex_entry(4, wgpu::ShaderStages::FRAGMENT, wgpu::TextureViewDimension::D2Array, wgpu::TextureSampleType::Depth),
                sampler_entry(5, wgpu::ShaderStages::FRAGMENT, wgpu::SamplerBindingType::Comparison),
            ],
        });

        let shadow_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow-bgl"),
            entries: &[
                ubo_entry(0, wgpu::ShaderStages::VERTEX),
                ubo_entry(1, wgpu::ShaderStages::VERTEX),
                tex_entry(2, wgpu::ShaderStages::FRAGMENT, wgpu::TextureViewDimension::D2Array, wgpu::TextureSampleType::Float { filterable: true }),
                sampler_entry(3, wgpu::ShaderStages::FRAGMENT, wgpu::SamplerBindingType::Filtering),
            ],
        });

        let sky_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sky-bgl"),
            entries: &[
                ubo_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                ubo_entry(1, wgpu::ShaderStages::FRAGMENT),
            ],
        });

        let gtao_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("gtao-bgl"),
            entries: &[
                ubo_entry(0, wgpu::ShaderStages::FRAGMENT),
                tex_entry(1, wgpu::ShaderStages::FRAGMENT, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Depth),
                tex_entry(2, wgpu::ShaderStages::FRAGMENT, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Float { filterable: true }),
                tex_entry(3, wgpu::ShaderStages::FRAGMENT, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Float { filterable: true }),
                sampler_entry(4, wgpu::ShaderStages::FRAGMENT, wgpu::SamplerBindingType::Filtering),
            ],
        });

        let clouds_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("clouds-bgl"),
            entries: &[
                ubo_entry(0, wgpu::ShaderStages::FRAGMENT),
                ubo_entry(1, wgpu::ShaderStages::FRAGMENT),
                tex_entry(2, wgpu::ShaderStages::FRAGMENT, wgpu::TextureViewDimension::D3, wgpu::TextureSampleType::Float { filterable: true }),
                sampler_entry(3, wgpu::ShaderStages::FRAGMENT, wgpu::SamplerBindingType::Filtering),
                tex_entry(4, wgpu::ShaderStages::FRAGMENT, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Depth),
            ],
        });

        let volumetrics_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("volumetrics-bgl"),
            entries: &[
                ubo_entry(0, wgpu::ShaderStages::FRAGMENT),
                ubo_entry(1, wgpu::ShaderStages::FRAGMENT),
                ubo_entry(2, wgpu::ShaderStages::FRAGMENT),
                tex_entry(3, wgpu::ShaderStages::FRAGMENT, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Depth),
                tex_entry(4, wgpu::ShaderStages::FRAGMENT, wgpu::TextureViewDimension::D2Array, wgpu::TextureSampleType::Depth),
                sampler_entry(5, wgpu::ShaderStages::FRAGMENT, wgpu::SamplerBindingType::Comparison),
            ],
        });

        let water_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("water-bgl"),
            entries: &[
                ubo_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                ubo_entry(1, wgpu::ShaderStages::VERTEX_FRAGMENT),
                tex_entry(2, wgpu::ShaderStages::FRAGMENT, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Float { filterable: true }),
                tex_entry(3, wgpu::ShaderStages::FRAGMENT, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Depth),
                tex_entry(4, wgpu::ShaderStages::FRAGMENT, wgpu::TextureViewDimension::D2Array, wgpu::TextureSampleType::Float { filterable: true }),
                sampler_entry(5, wgpu::ShaderStages::FRAGMENT, wgpu::SamplerBindingType::Filtering),
                sampler_entry(6, wgpu::ShaderStages::FRAGMENT, wgpu::SamplerBindingType::Filtering),
            ],
        });

        let bloom_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bloom-bgl"),
            entries: &[
                tex_entry(0, wgpu::ShaderStages::FRAGMENT, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Float { filterable: true }),
                sampler_entry(1, wgpu::ShaderStages::FRAGMENT, wgpu::SamplerBindingType::Filtering),
                ubo_entry(2, wgpu::ShaderStages::FRAGMENT),
            ],
        });

        let composite_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("composite-bgl"),
            entries: &[
                ubo_entry(0, wgpu::ShaderStages::FRAGMENT),
                ubo_entry(1, wgpu::ShaderStages::FRAGMENT),
                tex_entry(2, wgpu::ShaderStages::FRAGMENT, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Float { filterable: true }),
                tex_entry(3, wgpu::ShaderStages::FRAGMENT, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Depth),
                tex_entry(4, wgpu::ShaderStages::FRAGMENT, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Float { filterable: true }),
                tex_entry(5, wgpu::ShaderStages::FRAGMENT, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Float { filterable: true }),
                tex_entry(6, wgpu::ShaderStages::FRAGMENT, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Float { filterable: true }),
                tex_entry(7, wgpu::ShaderStages::FRAGMENT, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Float { filterable: true }),
                sampler_entry(8, wgpu::ShaderStages::FRAGMENT, wgpu::SamplerBindingType::Filtering),
            ],
        });

        let chunk_fade_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("chunk-fade-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: std::num::NonZeroU64::new(std::mem::size_of::<ChunkFadeUniform>() as u64),
                },
                count: None,
            }],
        });

        let wireframe_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("wireframe-bgl"),
            entries: &[
                ubo_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                ubo_entry(1, wgpu::ShaderStages::VERTEX_FRAGMENT),
            ],
        });

        let particle_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("particle-bgl"),
            entries: &[
                ubo_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                ubo_entry(1, wgpu::ShaderStages::VERTEX_FRAGMENT),
            ],
        });

        // Create shaders
        let shadow_mod = device.create_shader_module(wgpu::include_wgsl!("shaders/shadow.wgsl"));
        let entity_shadow_mod =
            device.create_shader_module(wgpu::include_wgsl!("shaders/entity_shadow.wgsl"));
        let entity_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("entity"),
            source: wgpu::ShaderSource::Wgsl(concat!(
                include_str!("shaders/entity.wgsl"), "\n", include_str!("shaders/sun_shadows.wgsl")
            ).into()),
        });
        let voxel_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("voxel"),
            source: wgpu::ShaderSource::Wgsl(concat!(
                include_str!("shaders/voxel.wgsl"), "\n", include_str!("shaders/sun_shadows.wgsl")
            ).into()),
        });
        let sky_mod = device.create_shader_module(wgpu::include_wgsl!("shaders/sky.wgsl"));
        let gtao_mod = device.create_shader_module(wgpu::include_wgsl!("shaders/gtao.wgsl"));
        let clouds_mod = device.create_shader_module(wgpu::include_wgsl!("shaders/clouds.wgsl"));
        let vol_mod = device.create_shader_module(wgpu::include_wgsl!("shaders/volumetrics.wgsl"));
        let water_mod = device.create_shader_module(wgpu::include_wgsl!("shaders/water.wgsl"));
        let wireframe_mod = device.create_shader_module(wgpu::include_wgsl!("shaders/wireframe.wgsl"));
        let particles_mod = device.create_shader_module(wgpu::include_wgsl!("shaders/particles.wgsl"));
        let bloom_mod = device.create_shader_module(wgpu::include_wgsl!("shaders/bloom.wgsl"));
        let comp_mod = device.create_shader_module(wgpu::include_wgsl!("shaders/composite.wgsl"));

        let voxel_vbl = [wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<VoxelVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x2, offset: 12, shader_location: 1 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Uint32, offset: 20, shader_location: 2 },
            ],
        }];

        let shadow_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow-pl"),
            bind_group_layouts: &[&shadow_bgl],
            push_constant_ranges: &[],
        });
        let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow-pipeline"),
            layout: Some(&shadow_pl),
            vertex: wgpu::VertexState {
                module: &shadow_mod,
                entry_point: Some("vs_shadow"),
                buffers: &voxel_vbl,
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shadow_mod,
                entry_point: Some("fs_shadow"),
                targets: &[],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                front_face: wgpu::FrontFace::Ccw,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: wgpu::DepthBiasState {
                    constant: 2,
                    slope_scale: 1.5,
                    clamp: 0.0,
                },
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        let voxel_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("voxel-pl"),
            bind_group_layouts: &[&global_bgl, &voxel_tex_bgl, &chunk_fade_bgl],
            push_constant_ranges: &[],
        });
        let scene_targets = [
            Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba16Float,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            }),
            Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba16Float,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            }),
        ];
        let mk_voxel_pipe = |label: &str, vs: &str, fs: &str, cull: Option<wgpu::Face>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&voxel_pl),
                vertex: wgpu::VertexState {
                    module: &voxel_mod,
                    entry_point: Some(vs),
                    buffers: &voxel_vbl,
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &voxel_mod,
                    entry_point: Some(fs),
                    targets: &scene_targets,
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: cull,
                    front_face: wgpu::FrontFace::Ccw,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: true,
                    depth_compare: wgpu::CompareFunction::GreaterEqual,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
        };

        let opaque_pipeline = mk_voxel_pipe("opaque-pipe", "vs_main", "fs_main", Some(wgpu::Face::Back));
        let cutout_pipeline = mk_voxel_pipe("cutout-pipe", "vs_main", "fs_main", None);
        let voxel_cloud_pipeline = mk_voxel_pipe("vcloud-pipe", "vs_voxel_cloud", "fs_voxel_cloud", Some(wgpu::Face::Back));

        let entity_vbl = [wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<EntityVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 24, shader_location: 2 },
            ],
        }];
        let entity_shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("entity-shadow-pipeline"),
            layout: Some(&shadow_pl),
            vertex: wgpu::VertexState {
                module: &entity_shadow_mod,
                entry_point: Some("vs_entity_shadow"),
                buffers: &entity_vbl,
                compilation_options: Default::default(),
            },
            fragment: None,
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: Some(wgpu::Face::Back),
                front_face: wgpu::FrontFace::Ccw,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: wgpu::DepthBiasState {
                    constant: 2,
                    slope_scale: 1.5,
                    clamp: 0.0,
                },
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let entity_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("entity-pl"),
            bind_group_layouts: &[&global_bgl, &voxel_tex_bgl],
            push_constant_ranges: &[],
        });
        let entity_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("entity-pipeline"),
            layout: Some(&entity_pl),
            vertex: wgpu::VertexState {
                module: &entity_mod,
                entry_point: Some("vs_entity"),
                buffers: &entity_vbl,
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &entity_mod,
                entry_point: Some("fs_entity"),
                targets: &scene_targets,
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: Some(wgpu::Face::Back),
                front_face: wgpu::FrontFace::Ccw,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::GreaterEqual,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let entity_vb_cap = 4096usize;
        let entity_ib_cap = 6144usize;
        let entity_vb = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("entity-vb"),
            size: (entity_vb_cap * std::mem::size_of::<EntityVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let entity_ib = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("entity-ib"),
            size: (entity_ib_cap * std::mem::size_of::<u32>()) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let sky_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sky-pl"),
            bind_group_layouts: &[&sky_bgl],
            push_constant_ranges: &[],
        });
        let sky_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sky-pipe"),
            layout: Some(&sky_pl),
            vertex: wgpu::VertexState {
                module: &sky_mod,
                entry_point: Some("vs_sky"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &sky_mod,
                entry_point: Some("fs_sky"),
                targets: &scene_targets,
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::Equal,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        let mk_fs_pipe = |label: &str,
                          layout: &wgpu::BindGroupLayout,
                          module: &wgpu::ShaderModule,
                          vs: &str,
                          fs: &str,
                          format: wgpu::TextureFormat,
                          blend: Option<wgpu::BlendState>| {
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[layout],
                push_constant_ranges: &[],
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some(vs),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(fs),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
        };

        let gtao_pipeline = mk_fs_pipe("gtao-pipe", &gtao_bgl, &gtao_mod, "vs_fullscreen", "fs_gtao", wgpu::TextureFormat::R8Unorm, None);
        let gtao_blur_pipeline = mk_fs_pipe("gtao-blur-pipe", &gtao_bgl, &gtao_mod, "vs_fullscreen", "fs_gtao_blur", wgpu::TextureFormat::R8Unorm, None);
        let clouds_pipeline = mk_fs_pipe("clouds-pipe", &clouds_bgl, &clouds_mod, "vs_clouds", "fs_clouds", wgpu::TextureFormat::Rgba16Float, None);
        let volumetrics_pipeline = mk_fs_pipe("vol-pipe", &volumetrics_bgl, &vol_mod, "vs_volumetrics", "fs_volumetrics", wgpu::TextureFormat::Rgba16Float, None);

        let water_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("water-pl"),
            bind_group_layouts: &[&water_bgl, &chunk_fade_bgl],
            push_constant_ranges: &[],
        });
        let water_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("water-pipe"),
            layout: Some(&water_pl),
            vertex: wgpu::VertexState {
                module: &water_mod,
                entry_point: Some("vs_water"),
                buffers: &voxel_vbl,
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &water_mod,
                entry_point: Some("fs_water"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                front_face: wgpu::FrontFace::Ccw,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::GreaterEqual,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        let wireframe_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("wireframe-pl"),
            bind_group_layouts: &[&wireframe_bgl],
            push_constant_ranges: &[],
        });
        let wireframe_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("wireframe-pipe"),
            layout: Some(&wireframe_pl),
            vertex: wgpu::VertexState {
                module: &wireframe_mod,
                entry_point: Some("vs_wireframe"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &wireframe_mod,
                entry_point: Some("fs_wireframe"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::GreaterEqual,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        let particle_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("particles-pl"),
            bind_group_layouts: &[&particle_bgl],
            push_constant_ranges: &[],
        });
        let particles_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("particles-pipe"),
            layout: Some(&particle_pl),
            vertex: wgpu::VertexState {
                module: &particles_mod,
                entry_point: Some("vs_particles"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &particles_mod,
                entry_point: Some("fs_particles"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::GreaterEqual,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        let bloom_down_pipeline = mk_fs_pipe("bloom-down", &bloom_bgl, &bloom_mod, "vs_bloom", "fs_downsample", wgpu::TextureFormat::Rgba16Float, None);
        let bloom_up_pipeline = mk_fs_pipe(
            "bloom-up",
            &bloom_bgl,
            &bloom_mod,
            "vs_bloom",
            "fs_upsample",
            wgpu::TextureFormat::Rgba16Float,
            Some(wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent::OVER,
            }),
        );

        let composite_pipeline = mk_fs_pipe("composite-pipe", &composite_bgl, &comp_mod, "vs_composite", "fs_composite", surface_format, None);
        let held_shader = device.create_shader_module(wgpu::include_wgsl!("shaders/held_item.wgsl"));
        let held_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("held-item-layout"),
            bind_group_layouts: &[&global_bgl, &voxel_tex_bgl],
            push_constant_ranges: &[],
        });
        let held_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("held-item-pipeline"),
            layout: Some(&held_layout),
            vertex: wgpu::VertexState {
                module: &held_shader,
                entry_point: Some("vs_held"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<ItemVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Float32x2, 4 => Uint32
                    ],
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &held_shader,
                entry_point: Some("fs_held"),
                targets: &[Some(surface_format.into())],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let held_vb = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("held-item-vertices"),
            size: (HELD_BOXES * 24 * std::mem::size_of::<ItemVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let held_ib = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("held-item-indices"),
            size: (HELD_BOXES * 36 * std::mem::size_of::<u32>()) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let global_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("global-bg"),
            layout: &global_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: frame_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: shadow_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: atmo_buf.as_entire_binding() },
            ],
        });

        let sky_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sky-bg"),
            layout: &sky_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: frame_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: atmo_buf.as_entire_binding() },
            ],
        });

        let voxel_tex_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("voxel-tex-bg"),
            layout: &voxel_tex_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&albedo_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&normal_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&orm_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&block_sampler) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&shadow_array_view) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&shadow_sampler) },
            ],
        });

        let chunk_fade_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("chunk-fade-bg"),
            layout: &chunk_fade_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &chunk_fade_buf,
                    offset: 0,
                    size: std::num::NonZeroU64::new(std::mem::size_of::<ChunkFadeUniform>() as u64),
                }),
            }],
        });

        let wireframe_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("wireframe-bg"),
            layout: &wireframe_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: frame_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wireframe_buf.as_entire_binding() },
            ],
        });

        let particle_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("particle-bg"),
            layout: &particle_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: frame_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: particle_buf.as_entire_binding() },
            ],
        });

        let shadow_bgs = std::array::from_fn(|i| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(&format!("shadow-bg-{i}")),
                layout: &shadow_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: shadow_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: shadow_pass_bufs[i].as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&albedo_view) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&block_sampler) },
                ],
            })
        });

        let (gtao_bg, gtao_blur_bg, clouds_bg, volumetrics_bg, water_bg, bloom_down_bgs, bloom_up_bgs, composite_bg) =
            rebuild_target_bgs(
                &device,
                &targets,
                &frame_buf,
                &shadow_buf,
                &atmo_buf,
                &albedo_view,
                &cloud_3d_view,
                &shadow_array_view,
                &linear_sampler,
                &block_sampler,
                &cloud_sampler,
                &shadow_sampler,
                &bloom_down_bufs,
                &bloom_up_bufs,
                &gtao_bgl,
                &clouds_bgl,
                &volumetrics_bgl,
                &water_bgl,
                &bloom_bgl,
                &composite_bgl,
            );

        let egui_renderer = egui_wgpu::Renderer::new(&device, surface_format, None, 1, false);

        Ok(Self {
            red_moon: 0.0,
            surface,
            device,
            queue,
            config,
            gpu_name,
            backend_name,
            targets,
            _albedo_tex: albedo_tex,
            albedo_view,
            _normal_tex: normal_tex,
            _normal_view: normal_view,
            _orm_tex: orm_tex,
            _orm_view: orm_view,
            _cloud_3d_tex: cloud_3d_tex,
            cloud_3d_view,
            _shadow_tex: shadow_tex,
            shadow_array_view,
            shadow_cascade_views,
            block_sampler,
            linear_sampler,
            cloud_sampler,
            shadow_sampler,
            frame_buf,
            shadow_buf,
            atmo_buf,
            wireframe_buf,
            particle_buf,
            _chunk_fade_buf: chunk_fade_buf,
            chunk_fade_stride,
            shadow_pass_bufs,
            bloom_down_bufs,
            bloom_up_bufs,
            global_bg,
            sky_bg,
            voxel_tex_bg,
            chunk_fade_bg,
            wireframe_bg,
            particle_bg,
            shadow_bgs,
            gtao_bg,
            gtao_blur_bg,
            clouds_bg,
            volumetrics_bg,
            water_bg,
            bloom_down_bgs,
            bloom_up_bgs,
            composite_bg,
            gtao_bgl,
            clouds_bgl,
            volumetrics_bgl,
            water_bgl,
            bloom_bgl,
            composite_bgl,
            shadow_pipeline,
            entity_shadow_pipeline,
            opaque_pipeline,
            cutout_pipeline,
            entity_pipeline,
            voxel_cloud_pipeline,
            sky_pipeline,
            gtao_pipeline,
            gtao_blur_pipeline,
            clouds_pipeline,
            volumetrics_pipeline,
            water_pipeline,
            wireframe_pipeline,
            particles_pipeline,
            bloom_down_pipeline,
            bloom_up_pipeline,
            composite_pipeline,
            held_pipeline,
            held_vb,
            held_ib,
            chunks: FxHashMap::default(),
            uploaded_revs: FxHashMap::default(),
            entity_vb,
            entity_vb_cap,
            entity_ib,
            entity_ib_cap,
            entity_index_count: 0,
            block_icon_images,
            voxel_cloud_mesh: None,
            voxel_cloud_completed_drift: 0.0,
            effective_horizon_dist: 320.0,
            target_horizon_dist: 320.0,
            egui_renderer,
        })
    }

    pub fn gpu_name(&self) -> &str {
        &self.gpu_name
    }

    pub fn backend_name(&self) -> &str {
        &self.backend_name
    }

    pub fn surface_format(&self) -> wgpu::TextureFormat {
        self.config.format
    }

    pub fn extent(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    pub fn uploaded_revisions(&self) -> &FxHashMap<SectionCoord, u64> {
        &self.uploaded_revs
    }

    pub fn uploaded_chunk_count(&self) -> usize {
        self.chunks.len()
    }

    pub fn resize(&mut self, width: u32, height: u32, vsync: bool) {
        if width == 0 || height == 0 {
            return;
        }
        let target_pm = if vsync {
            wgpu::PresentMode::Fifo
        } else {
            wgpu::PresentMode::Mailbox
        };
        if self.config.width == width
            && self.config.height == height
            && self.config.present_mode == target_pm
        {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.config.present_mode = target_pm;
        self.surface.configure(&self.device, &self.config);
        self.targets = create_render_targets(&self.device, width, height);
        let bgs = rebuild_target_bgs(
            &self.device,
            &self.targets,
            &self.frame_buf,
            &self.shadow_buf,
            &self.atmo_buf,
            &self.albedo_view,
            &self.cloud_3d_view,
            &self.shadow_array_view,
            &self.linear_sampler,
            &self.block_sampler,
            &self.cloud_sampler,
            &self.shadow_sampler,
            &self.bloom_down_bufs,
            &self.bloom_up_bufs,
            &self.gtao_bgl,
            &self.clouds_bgl,
            &self.volumetrics_bgl,
            &self.water_bgl,
            &self.bloom_bgl,
            &self.composite_bgl,
        );
        self.gtao_bg = bgs.0;
        self.gtao_blur_bg = bgs.1;
        self.clouds_bg = bgs.2;
        self.volumetrics_bg = bgs.3;
        self.water_bg = bgs.4;
        self.bloom_down_bgs = bgs.5;
        self.bloom_up_bgs = bgs.6;
        self.composite_bg = bgs.7;
    }

    pub fn upload_chunk_mesh(&mut self, mesh: SectionMesh, current_time: f32, instant_fade: bool) {
        let mk_sub = |label: &str, sub: &SubMesh| -> Option<GpuSubMesh> {
            if sub.indices.is_empty() || sub.vertices.is_empty() {
                return None;
            }
            let vb = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytemuck::cast_slice(&sub.vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let ib = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytemuck::cast_slice(&sub.indices),
                usage: wgpu::BufferUsages::INDEX,
            });
            Some(GpuSubMesh {
                vb,
                ib,
                index_count: sub.indices.len() as u32,
            })
        };

        let upload_time = if instant_fade {
            current_time - CHUNK_FADE_SECS - 1.0
        } else if let Some(prev) = self.chunks.get(&mesh.coord) {
            prev.upload_time
        } else {
            current_time
        };

        let gpu = GpuChunk {
            coord: mesh.coord,
            revision: mesh.revision,
            upload_time,
            opaque: mk_sub("chunk-opaque", &mesh.opaque),
            cutout: mk_sub("chunk-cutout", &mesh.cutout),
            water: mk_sub("chunk-water", &mesh.water),
        };
        self.uploaded_revs.insert(mesh.coord, mesh.revision);
        self.chunks.insert(mesh.coord, gpu);
    }

    pub fn retain_chunks(&mut self, wanted: &rustc_hash::FxHashSet<SectionCoord>) {
        self.chunks.retain(|c, _| wanted.contains(c));
        self.uploaded_revs.retain(|c, _| wanted.contains(c));
    }

    pub fn clear_chunks(&mut self) {
        self.chunks.clear();
        self.uploaded_revs.clear();
        self.entity_index_count = 0;
    }

    pub fn take_block_icon_images(&mut self) -> Vec<egui::ColorImage> {
        std::mem::take(&mut self.block_icon_images)
    }

    pub fn all_fades_complete(&self, now_secs: f32) -> bool {
        self.chunks
            .values()
            .all(|c| now_secs - c.upload_time >= CHUNK_FADE_SECS)
    }

    pub fn effective_horizon_dist(&self) -> f32 {
        self.effective_horizon_dist
    }

    pub fn horizon_progress(&self) -> f32 {
        if self.target_horizon_dist <= 1.0 {
            1.0
        } else {
            (self.effective_horizon_dist / self.target_horizon_dist).clamp(0.0, 1.0)
        }
    }

    #[inline]
    fn chunk_fade_offset(&self, upload_time: f32, now_secs: f32) -> u32 {
        let elapsed = (now_secs - upload_time).max(0.0);
        let t = smoothstep(0.0, CHUNK_FADE_SECS, elapsed);
        let slot = ((t * (CHUNK_FADE_BUCKETS - 1) as f32).round() as usize)
            .min(CHUNK_FADE_BUCKETS - 1);
        (slot as u32) * self.chunk_fade_stride
    }

    pub fn upload_voxel_cloud_mesh(&mut self, mesh: VoxelCloudMesh) {
        if mesh.indices.is_empty() || mesh.vertices.is_empty() {
            self.voxel_cloud_mesh = None;
            return;
        }
        let vb = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vcloud-vb"),
            contents: bytemuck::cast_slice(&mesh.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let ib = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("vcloud-ib"),
            contents: bytemuck::cast_slice(&mesh.indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        self.voxel_cloud_completed_drift = mesh.completed_drift_metres;
        self.voxel_cloud_mesh = Some(GpuSubMesh {
            vb,
            ib,
            index_count: mesh.indices.len() as u32,
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_frame(
        &mut self,
        cam_pos: Vec3,
        cam_forward: Vec3,
        cam_right: Vec3,
        cam_up: Vec3,
        fov_deg: f32,
        exposure_override: Option<f32>,
        world_ticks: f64,
        sky_seconds: f64,
        _dt: f32,
        dimension: DimensionId,
        biome_id: u32,
        entity_verts: &[EntityVertex],
        entity_indices: &[u32],
        held_mesh: &ItemMesh,
        targeted_block: Option<IVec3>,
        gate_signal: [f32; 4],
        weather: WeatherSample,
        submersion_mode: u32,
        settings: &Settings,
        egui_paint: Option<(&egui::TexturesDelta, &[egui::ClippedPrimitive], f32)>,
        capture_rgba: Option<&mut Vec<u8>>,
        capture_with_ui: bool,
    ) -> Result<RenderStats, wgpu::SurfaceError> {
        let w = self.config.width.max(1);
        let h = self.config.height.max(1);
        let aspect = w as f32 / h as f32;
        let fov_rad = fov_deg.to_radians();
        let near = 0.1_f32;

        let held_index_count = held_mesh.indices.len() as u32;
        if held_index_count > 0 {
            self.queue.write_buffer(&self.held_vb, 0, bytemuck::cast_slice(&held_mesh.vertices));
            self.queue.write_buffer(&self.held_ib, 0, bytemuck::cast_slice(&held_mesh.indices));
        }

        if !entity_verts.is_empty() && !entity_indices.is_empty() {
            if entity_verts.len() > self.entity_vb_cap {
                self.entity_vb_cap = entity_verts.len().next_power_of_two();
                self.entity_vb = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("entity-vb"),
                    size: (self.entity_vb_cap * std::mem::size_of::<EntityVertex>()) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
            }
            if entity_indices.len() > self.entity_ib_cap {
                self.entity_ib_cap = entity_indices.len().next_power_of_two();
                self.entity_ib = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("entity-ib"),
                    size: (self.entity_ib_cap * std::mem::size_of::<u32>()) as u64,
                    usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
            }
            self.queue.write_buffer(&self.entity_vb, 0, bytemuck::cast_slice(entity_verts));
            self.queue.write_buffer(&self.entity_ib, 0, bytemuck::cast_slice(entity_indices));
            self.entity_index_count = entity_indices.len() as u32;
        } else {
            self.entity_index_count = 0;
        }

        let view = Mat4::look_to_rh(cam_pos, cam_forward, cam_up);
        let proj = Mat4::perspective_infinite_reverse_rh(fov_rad, aspect, near);
        let view_proj = proj * view;
        let inv_view_proj = view_proj.inverse();

        let sun_d = world_sun_direction_from_ticks(world_ticks);
        let sun_dir = Vec3::new(sun_d.x as f32, sun_d.y as f32, sun_d.z as f32).normalize();
        let mut daylight = world_daylight_from_ticks(world_ticks);

        let sun_warmth = smoothstep(0.02, 0.55, sun_dir.y);
        let mut sun_col = Vec3::new(1.0, 0.44, 0.16).lerp(Vec3::new(1.0, 0.96, 0.86), sun_warmth);
        let horizon_warmth = 1.0 - smoothstep(0.04, 0.48, sun_dir.y);
        let mut sun_intensity = (4.9 + horizon_warmth * 0.75) * daylight.max(0.02);

        let (mut zenith_col, mut horizon_col) = match settings.color_mood {
            crate::app::settings::ColorMood::WarmCinematic => (
                Vec3::new(0.012, 0.088, 0.46),
                Vec3::new(0.14, 0.36, 0.72).lerp(Vec3::new(0.86, 0.40, 0.20), (1.0 - sun_warmth) * daylight),
            ),
            crate::app::settings::ColorMood::NaturalPhotoreal => (
                Vec3::new(0.014, 0.085, 0.38),
                Vec3::new(0.10, 0.27, 0.56),
            ),
            crate::app::settings::ColorMood::DreamySolas => (
                Vec3::new(0.032, 0.095, 0.44),
                Vec3::new(0.20, 0.32, 0.68).lerp(Vec3::new(0.72, 0.30, 0.48), (1.0 - sun_warmth) * daylight),
            ),
        };
        let mut effective_fog = settings.fog_density;
        let mut effective_clouds = weather.cloud_coverage;
        match dimension {
            DimensionId::Overworld => {}
            DimensionId::EmberDepths => {
                daylight = 0.34;
                sun_col = Vec3::new(1.0, 0.42, 0.14);
                sun_intensity = 1.05;
                zenith_col = Vec3::new(0.24, 0.06, 0.04);
                horizon_col = Vec3::new(0.74, 0.25, 0.09);
                effective_fog = settings.fog_density * 1.45;
                effective_clouds = 0.0;
            }
            DimensionId::AetherIsles => {
                daylight = daylight.max(0.88);
                sun_col = Vec3::new(1.0, 0.94, 0.98);
                sun_intensity = 3.45;
                zenith_col = Vec3::new(0.04, 0.14, 0.48);
                horizon_col = Vec3::new(0.38, 0.62, 0.88);
            }
        }

        let half_tan = (fov_rad * 0.5).tan();
        let frame_u = FrameUniform {
            view_proj: view_proj.to_cols_array_2d(),
            inv_view_proj: inv_view_proj.to_cols_array_2d(),
            view: view.to_cols_array_2d(),
            cam_pos_and_day: [cam_pos.x, cam_pos.y, cam_pos.z, daylight],
            cam_forward: [cam_forward.x, cam_forward.y, cam_forward.z, near],
            cam_right_scaled: [
                cam_right.x * half_tan * aspect,
                cam_right.y * half_tan * aspect,
                cam_right.z * half_tan * aspect,
                fov_rad,
            ],
            cam_up_scaled: [
                cam_up.x * half_tan,
                cam_up.y * half_tan,
                cam_up.z * half_tan,
                aspect,
            ],
            sun_dir_and_time: [sun_dir.x, sun_dir.y, sun_dir.z, sky_seconds as f32],
            sun_color_and_intensity: [sun_col.x, sun_col.y, sun_col.z, sun_intensity],
            sky_zenith_and_fog: [zenith_col.x, zenith_col.y, zenith_col.z, effective_fog],
            sky_horizon_and_exposure: [
                horizon_col.x,
                horizon_col.y,
                horizon_col.z,
                exposure_override.unwrap_or(settings.exposure_ev),
            ],
            screen_size_and_inv: [w as f32, h as f32, 1.0 / w as f32, 1.0 / h as f32],
            render_flags_0: [
                settings.shadow_quality as f32,
                settings.water_quality as f32,
                settings.godrays_quality as f32,
                if settings.gtao_enabled { 1.0 } else { 0.0 },
            ],
            render_flags_1: [
                settings.color_mood as u8 as f32,
                settings.bloom_strength,
                settings.cloud_style as u8 as f32,
                if settings.reduce_glare { 1.0 } else { 0.0 },
            ],
            gate_signal,
        };
        self.queue.write_buffer(&self.frame_buf, 0, bytemuck::bytes_of(&frame_u));

        // 3-Cascade texel-snapped CSM matrices
        let splits = [28.0_f32, 86.0_f32, 220.0_f32];
        let cascade_count = if settings.shadow_quality >= 2 { 3 } else { 2 };
        let cascade_vp = [
            compute_cascade_vp(cam_pos, cam_forward, sun_dir, fov_rad, aspect, near, splits[0], SHADOW_RES),
            compute_cascade_vp(cam_pos, cam_forward, sun_dir, fov_rad, aspect, splits[0] * 0.8, splits[1], SHADOW_RES),
            compute_cascade_vp(cam_pos, cam_forward, sun_dir, fov_rad, aspect, splits[1] * 0.8, splits[2], SHADOW_RES),
        ];

        let shadow_u = ShadowUniform {
            cascade_vp: [
                cascade_vp[0].to_cols_array_2d(),
                cascade_vp[1].to_cols_array_2d(),
                cascade_vp[2].to_cols_array_2d(),
            ],
            cascade_splits: [splits[0], splits[1], splits[2], cascade_count as f32],
            shadow_params: [
                1.0 / SHADOW_RES as f32,
                1.0 / SHADOW_RES as f32,
                1.0 / SHADOW_RES as f32,
                if settings.shadow_quality >= 2 { 1.0 } else { 0.5 },
            ],
        };
        self.queue.write_buffer(&self.shadow_buf, 0, bytemuck::bytes_of(&shadow_u));

        let now_f32 = sky_seconds as f32;
        let fixed_horizon = ((settings.view_radius as f32) * 32.0).max(96.0);
        self.target_horizon_dist = fixed_horizon;
        self.effective_horizon_dist = fixed_horizon;

        let atmo_u = AtmosphereUniform {
            weather: [
                effective_clouds,
                if dimension == DimensionId::EmberDepths { 0.0 } else { weather.precipitation },
                if dimension == DimensionId::EmberDepths { 0.0 } else { weather.wetness },
                if dimension == DimensionId::EmberDepths { 0.0 } else { weather.rainbow_strength },
            ],
            cloud: [effective_clouds, 0.60, 215.0, 295.0],
            lighting: [
                // Red moon strength; -1 marks the Ember Depths, whose caverns glow without skylight.
                match dimension {
                    DimensionId::Overworld => self.red_moon,
                    DimensionId::EmberDepths => -1.0,
                    DimensionId::AetherIsles => 0.0,
                },
                settings.bloom_strength,
                if settings.godrays_quality >= 2 { 1.0 } else if settings.godrays_quality == 1 { 0.65 } else { 0.0 },
                if settings.gtao_enabled { 1.0 } else { 0.0 },
            ],
            water: [
                settings.water_quality as f32,
                1.0,
                1.0,
                if settings.water_quality >= 2 { 24.0 } else { 0.0 },
            ],
            post: [
                exposure_override.unwrap_or(settings.exposure_ev),
                fixed_horizon,
                submersion_mode as f32,
                self.voxel_cloud_completed_drift as f32,
            ],
        };
        self.queue.write_buffer(&self.atmo_buf, 0, bytemuck::bytes_of(&atmo_u));

        if let Some(tb) = targeted_block {
            let wu = WireframeUniform {
                block_pos: [tb.x as f32, tb.y as f32, tb.z as f32, 1.0],
            };
            self.queue.write_buffer(&self.wireframe_buf, 0, bytemuck::bytes_of(&wu));
        }
        let particle_biome = match dimension {
            DimensionId::Overworld => biome_id as f32,
            DimensionId::EmberDepths => 101.0,
            DimensionId::AetherIsles => 102.0,
        };
        let pu = ParticleUniform {
            params: [
                particle_biome,
                daylight,
                if dimension == DimensionId::EmberDepths { 0.0 } else { weather.precipitation },
                if submersion_mode == 1 { 1.0 } else { 0.0 },
            ],
        };
        self.queue.write_buffer(&self.particle_buf, 0, bytemuck::bytes_of(&pu));

        for (i, buf) in self.shadow_pass_bufs.iter().enumerate() {
            let p = PassParamsUniform {
                data0: [i as f32, sky_seconds as f32, 0.0, 0.0],
                data1: [0.0; 4],
            };
            self.queue.write_buffer(buf, 0, bytemuck::bytes_of(&p));
        }

        for i in 0..BLOOM_MIPS {
            let (src_w, src_h) = if i == 0 {
                (w, h)
            } else {
                (self.targets.bloom_mips[i - 1].2, self.targets.bloom_mips[i - 1].3)
            };
            let p = PassParamsUniform {
                data0: [
                    1.0 / src_w.max(1) as f32,
                    1.0 / src_h.max(1) as f32,
                    if i == 0 { 1.0 } else { 0.0 },
                    0.85,
                ],
                data1: [0.0; 4],
            };
            self.queue.write_buffer(&self.bloom_down_bufs[i], 0, bytemuck::bytes_of(&p));
        }

        for i in 0..(BLOOM_MIPS - 1) {
            let src_idx = BLOOM_MIPS - 1 - i;
            let src_w = self.targets.bloom_mips[src_idx].2;
            let src_h = self.targets.bloom_mips[src_idx].3;
            let p = PassParamsUniform {
                data0: [
                    1.0 / src_w.max(1) as f32,
                    1.0 / src_h.max(1) as f32,
                    1.25,
                    0.0,
                ],
                data1: [0.0; 4],
            };
            self.queue.write_buffer(&self.bloom_up_bufs[i], 0, bytemuck::bytes_of(&p));
        }

        // Frustum cull visible chunks
        let cam_frustum = Frustum::from_view_proj(view_proj);
        let mut visible_coords: Vec<SectionCoord> = self
            .chunks
            .keys()
            .copied()
            .filter(|c| {
                let bmin = Vec3::new(
                    (c.x * SECTION_SIZE_I32) as f32,
                    (c.y * SECTION_SIZE_I32) as f32,
                    (c.z * SECTION_SIZE_I32) as f32,
                );
                let bmax = bmin + Vec3::splat(SECTION_SIZE_I32 as f32);
                cam_frustum.intersects_aabb(bmin, bmax)
            })
            .collect();

        // Sort near-to-far for early-Z efficiency
        visible_coords.sort_unstable_by_key(|c| {
            let cx = c.x * SECTION_SIZE_I32 + 16 - cam_pos.x as i32;
            let cy = c.y * SECTION_SIZE_I32 + 16 - cam_pos.y as i32;
            let cz = c.z * SECTION_SIZE_I32 + 16 - cam_pos.z as i32;
            cx * cx + cy * cy + cz * cz
        });

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("koa-frame"),
        });

        // Pass 1: 3-Cascade CSM Shadow Maps
        if settings.shadow_quality > 0 && daylight > 0.04 {
            for c_idx in 0..cascade_count {
                let c_frustum = Frustum::from_view_proj(cascade_vp[c_idx]);
                let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("csm-pass"),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.shadow_cascade_views[c_idx],
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                });
                rpass.set_pipeline(&self.shadow_pipeline);
                rpass.set_bind_group(0, &self.shadow_bgs[c_idx], &[]);
                for chunk in self.chunks.values() {
                    if now_f32 - chunk.upload_time < 0.15 {
                        continue;
                    }
                    let bmin = Vec3::new(
                        (chunk.coord.x * SECTION_SIZE_I32) as f32,
                        (chunk.coord.y * SECTION_SIZE_I32) as f32,
                        (chunk.coord.z * SECTION_SIZE_I32) as f32,
                    );
                    if !c_frustum.intersects_aabb(bmin, bmin + Vec3::splat(SECTION_SIZE_I32 as f32)) {
                        continue;
                    }
                    if let Some(sub) = &chunk.opaque {
                        rpass.set_vertex_buffer(0, sub.vb.slice(..));
                        rpass.set_index_buffer(sub.ib.slice(..), wgpu::IndexFormat::Uint32);
                        rpass.draw_indexed(0..sub.index_count, 0, 0..1);
                    }
                    if let Some(sub) = &chunk.cutout {
                        rpass.set_vertex_buffer(0, sub.vb.slice(..));
                        rpass.set_index_buffer(sub.ib.slice(..), wgpu::IndexFormat::Uint32);
                        rpass.draw_indexed(0..sub.index_count, 0, 0..1);
                    }
                }
                if self.entity_index_count > 0 {
                    rpass.set_pipeline(&self.entity_shadow_pipeline);
                    rpass.set_bind_group(0, &self.shadow_bgs[c_idx], &[]);
                    rpass.set_vertex_buffer(0, self.entity_vb.slice(..));
                    rpass.set_index_buffer(self.entity_ib.slice(..), wgpu::IndexFormat::Uint32);
                    rpass.draw_indexed(0..self.entity_index_count, 0, 0..1);
                }
            }
        }

        // Pass 2: Opaque + Cutout + Sky (Reverse-Z)
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene-pass"),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment {
                        view: &self.targets.hdr_color_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: &self.targets.g_normal_rough_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.5, g: 1.0, b: 0.5, a: 1.0 }),
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                ],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.targets.scene_depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });

            rpass.set_bind_group(0, &self.global_bg, &[]);
            rpass.set_bind_group(1, &self.voxel_tex_bg, &[]);
            let full_fade_off = ((CHUNK_FADE_BUCKETS - 1) as u32) * self.chunk_fade_stride;
            let mut last_off = u32::MAX;

            rpass.set_pipeline(&self.opaque_pipeline);
            for coord in &visible_coords {
                if let Some(chunk) = self.chunks.get(coord) {
                    if let Some(sub) = &chunk.opaque {
                        let off = self.chunk_fade_offset(chunk.upload_time, now_f32);
                        if off != last_off {
                            rpass.set_bind_group(2, &self.chunk_fade_bg, &[off]);
                            last_off = off;
                        }
                        rpass.set_vertex_buffer(0, sub.vb.slice(..));
                        rpass.set_index_buffer(sub.ib.slice(..), wgpu::IndexFormat::Uint32);
                        rpass.draw_indexed(0..sub.index_count, 0, 0..1);
                    }
                }
            }

            rpass.set_pipeline(&self.cutout_pipeline);
            for coord in &visible_coords {
                if let Some(chunk) = self.chunks.get(coord) {
                    if let Some(sub) = &chunk.cutout {
                        let off = self.chunk_fade_offset(chunk.upload_time, now_f32);
                        if off != last_off {
                            rpass.set_bind_group(2, &self.chunk_fade_bg, &[off]);
                            last_off = off;
                        }
                        rpass.set_vertex_buffer(0, sub.vb.slice(..));
                        rpass.set_index_buffer(sub.ib.slice(..), wgpu::IndexFormat::Uint32);
                        rpass.draw_indexed(0..sub.index_count, 0, 0..1);
                    }
                }
            }

            if self.entity_index_count > 0 {
                rpass.set_pipeline(&self.entity_pipeline);
                rpass.set_bind_group(0, &self.global_bg, &[]);
                rpass.set_bind_group(1, &self.voxel_tex_bg, &[]);
                rpass.set_vertex_buffer(0, self.entity_vb.slice(..));
                rpass.set_index_buffer(self.entity_ib.slice(..), wgpu::IndexFormat::Uint32);
                rpass.draw_indexed(0..self.entity_index_count, 0, 0..1);
            }

            if settings.cloud_style == CloudStyle::VoxelWorld {
                if let Some(vcloud) = &self.voxel_cloud_mesh {
                    rpass.set_pipeline(&self.voxel_cloud_pipeline);
                    rpass.set_bind_group(2, &self.chunk_fade_bg, &[full_fade_off]);
                    rpass.set_vertex_buffer(0, vcloud.vb.slice(..));
                    rpass.set_index_buffer(vcloud.ib.slice(..), wgpu::IndexFormat::Uint32);
                    rpass.draw_indexed(0..vcloud.index_count, 0, 0..1);
                }
            }

            // Sky drawn last at z=0.0 (Equal depth test) so occluded pixels are completely skipped
            rpass.set_pipeline(&self.sky_pipeline);
            rpass.set_bind_group(0, &self.sky_bg, &[]);
            rpass.draw(0..3, 0..1);
        }

        // Copy current frame scene depth once before Pass 4B volumetrics and Pass 5 water
        encoder.copy_texture_to_texture(
            self.targets.scene_depth.as_image_copy(),
            self.targets.scene_depth_copy.as_image_copy(),
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );

        // Pass 3: Half-res GTAO + Blur
        {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("gtao-raw"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.targets.gtao_raw_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::WHITE), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            rp.set_pipeline(&self.gtao_pipeline);
            rp.set_bind_group(0, &self.gtao_bg, &[]);
            rp.draw(0..3, 0..1);
        }
        {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("gtao-blur"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.targets.gtao_blur_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::WHITE), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            rp.set_pipeline(&self.gtao_blur_pipeline);
            rp.set_bind_group(0, &self.gtao_blur_bg, &[]);
            rp.draw(0..3, 0..1);
        }

        // Pass 4A: 3D Volumetric Clouds
        {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("clouds-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.targets.clouds_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            rp.set_pipeline(&self.clouds_pipeline);
            rp.set_bind_group(0, &self.clouds_bg, &[]);
            rp.draw(0..3, 0..1);
        }

        // Pass 4B: 3D Volumetric God-Rays
        {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("volumetrics-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.targets.volumetrics_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            rp.set_pipeline(&self.volumetrics_pipeline);
            rp.set_bind_group(0, &self.volumetrics_bg, &[]);
            rp.draw(0..3, 0..1);
        }

        // Pass 5: Copy opaque HDR color -> hdr_opaque_copy, render Water & Glass + Particles + Wireframe
        encoder.copy_texture_to_texture(
            self.targets.hdr_color.as_image_copy(),
            self.targets.hdr_opaque_copy.as_image_copy(),
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("water-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.targets.hdr_color_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.targets.scene_depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            rp.set_pipeline(&self.water_pipeline);
            rp.set_bind_group(0, &self.water_bg, &[]);
            let mut last_off = u32::MAX;
            for coord in visible_coords.iter().rev() {
                if let Some(chunk) = self.chunks.get(coord) {
                    if let Some(sub) = &chunk.water {
                        let off = self.chunk_fade_offset(chunk.upload_time, now_f32);
                        if off != last_off {
                            rp.set_bind_group(1, &self.chunk_fade_bg, &[off]);
                            last_off = off;
                        }
                        rp.set_vertex_buffer(0, sub.vb.slice(..));
                        rp.set_index_buffer(sub.ib.slice(..), wgpu::IndexFormat::Uint32);
                        rp.draw_indexed(0..sub.index_count, 0, 0..1);
                    }
                }
            }

            // GPU world-anchored atmospheric particles (pollen, petals, autumn leaves, fireflies)
            rp.set_pipeline(&self.particles_pipeline);
            rp.set_bind_group(0, &self.particle_bg, &[]);
            rp.draw(0..6, 0..PARTICLE_COUNT);

            // Crisp targeted block wireframe highlight
            if targeted_block.is_some() {
                rp.set_pipeline(&self.wireframe_pipeline);
                rp.set_bind_group(0, &self.wireframe_bg, &[]);
                rp.draw(0..24, 0..1);
            }
        }

        // Pass 6: 5-Mip Dual-Kawase / Jimenez Bloom
        for i in 0..BLOOM_MIPS {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bloom-down"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.targets.bloom_mips[i].1,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            rp.set_pipeline(&self.bloom_down_pipeline);
            rp.set_bind_group(0, &self.bloom_down_bgs[i], &[]);
            rp.draw(0..3, 0..1);
        }
        for i in 0..(BLOOM_MIPS - 1) {
            let dst_idx = BLOOM_MIPS - 2 - i;
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bloom-up"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.targets.bloom_mips[dst_idx].1,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            rp.set_pipeline(&self.bloom_up_pipeline);
            rp.set_bind_group(0, &self.bloom_up_bgs[i], &[]);
            rp.draw(0..3, 0..1);
        }

        // Update egui GPU textures/buffers
        let screen_desc = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [w, h],
            pixels_per_point: egui_paint.as_ref().map(|e| e.2).unwrap_or(1.0),
        };
        if let Some((tdelta, prims, _)) = egui_paint {
            for (id, delta) in &tdelta.set {
                self.egui_renderer.update_texture(&self.device, &self.queue, *id, delta);
            }
            self.egui_renderer.update_buffers(&self.device, &self.queue, &mut encoder, prims, &screen_desc);
        }

        let draw_final = |encoder: &mut wgpu::CommandEncoder, view: &wgpu::TextureView, with_ui: bool| {
            let egui_paint = if with_ui { egui_paint } else { None };
            let color = |load| [Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
            })];
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("composite"),
                color_attachments: &color(wgpu::LoadOp::Clear(wgpu::Color::BLACK)),
                ..Default::default()
            });
            let mut pass = pass.forget_lifetime();
            pass.set_pipeline(&self.composite_pipeline);
            pass.set_bind_group(0, &self.composite_bg, &[]);
            pass.draw(0..3, 0..1);
            if held_index_count == 0 {
                if let Some((_, prims, _)) = egui_paint {
                    self.egui_renderer.render(&mut pass, prims, &screen_desc);
                }
                return;
            }
            drop(pass);

            // All scene effects have consumed depth by this point. Reuse the attachment
            // with a fresh clear for the view model, then discard it until the next frame.
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("held-item"),
                    color_attachments: &color(wgpu::LoadOp::Load),
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.targets.scene_depth_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard,
                        }),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                });
                pass.set_pipeline(&self.held_pipeline);
                pass.set_bind_group(0, &self.global_bg, &[]);
                pass.set_bind_group(1, &self.voxel_tex_bg, &[]);
                pass.set_vertex_buffer(0, self.held_vb.slice(..));
                pass.set_index_buffer(self.held_ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..held_index_count, 0, 0..1);
            }

            if let Some((_, prims, _)) = egui_paint {
                let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("hud"),
                    color_attachments: &color(wgpu::LoadOp::Load),
                    ..Default::default()
                });
                self.egui_renderer.render(&mut pass.forget_lifetime(), prims, &screen_desc);
            }
        };

        // Optional clean offscreen screenshot capture into surface_format -> converted to RGBA8
        let mut capture_staging: Option<(wgpu::Buffer, u32)> = None;
        if capture_rgba.is_some() {
            let bytes_per_row = ((w * 4 + 255) / 256) * 256;
            let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("capture-staging"),
                size: (bytes_per_row * h) as u64,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let cap_tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("capture-tex-native"),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.config.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let cap_view = cap_tex.create_view(&Default::default());
            draw_final(&mut encoder, &cap_view, capture_with_ui);
            encoder.copy_texture_to_buffer(
                cap_tex.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &buf,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(bytes_per_row),
                        rows_per_image: Some(h),
                    },
                },
                wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
            capture_staging = Some((buf, bytes_per_row));
        }

        let output = self.surface.get_current_texture()?;
        let swap_view = output.texture.create_view(&Default::default());
        draw_final(&mut encoder, &swap_view, true);

        self.queue.submit(std::iter::once(encoder.finish()));

        if let (Some(out_rgba), Some((buf, bpr))) = (capture_rgba, capture_staging) {
            let slice = buf.slice(..);
            let (tx, rx) = std::sync::mpsc::channel();
            slice.map_async(wgpu::MapMode::Read, move |r| {
                let _ = tx.send(r);
            });
            self.device.poll(wgpu::Maintain::Wait);
            if rx.recv().ok().and_then(|r| r.ok()).is_some() {
                let mapped = slice.get_mapped_range();
                out_rgba.clear();
                out_rgba.reserve((w * h * 4) as usize);
                let is_bgra = matches!(
                    self.config.format,
                    wgpu::TextureFormat::Bgra8UnormSrgb | wgpu::TextureFormat::Bgra8Unorm
                );
                for y in 0..h {
                    let row = &mapped[(y * bpr) as usize..(y * bpr + w * 4) as usize];
                    if is_bgra {
                        for px in row.chunks_exact(4) {
                            out_rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
                        }
                    } else {
                        for px in row.chunks_exact(4) {
                            out_rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
                        }
                    }
                }
            }
        }

        output.present();

        if let Some((tdelta, _, _)) = egui_paint {
            for id in &tdelta.free {
                self.egui_renderer.free_texture(id);
            }
        }

        Ok(RenderStats {
            gpu_name: self.gpu_name.clone(),
            backend: self.backend_name.clone(),
            uploaded_chunks: self.chunks.len(),
            visible_chunks: visible_coords.len(),
        })
    }
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn compute_cascade_vp(
    cam_pos: Vec3,
    cam_fwd: Vec3,
    sun_dir: Vec3,
    fov_rad: f32,
    aspect: f32,
    near: f32,
    far: f32,
    shadow_res: u32,
) -> Mat4 {
    let center = cam_pos + cam_fwd * ((near + far) * 0.5);
    let half_far_height = (fov_rad * 0.5).tan() * far;
    let half_depth = (far - near) * 0.5;
    let radius = (half_depth * half_depth + half_far_height.powi(2) * (1.0 + aspect * aspect)).sqrt();
    let radius = (radius * 16.0).ceil() / 16.0 + 0.25;
    let light_view = Mat4::look_to_rh(center + sun_dir * (radius + 140.0), -sun_dir, Vec3::Z);

    // Texel snapping eliminates shadow shimmering on camera movement
    let texel_size = (radius * 2.0) / shadow_res as f32;
    let light_space_origin = (light_view * Vec4::W).truncate();
    let snapped_x = (light_space_origin.x / texel_size).round() * texel_size;
    let snapped_y = (light_space_origin.y / texel_size).round() * texel_size;
    let dx = snapped_x - light_space_origin.x;
    let dy = snapped_y - light_space_origin.y;
    let snap_offset = Mat4::from_translation(Vec3::new(dx, dy, 0.0));

    let light_proj = Mat4::orthographic_rh(-radius, radius, -radius, radius, 0.5, radius * 2.0 + 280.0);
    light_proj * snap_offset * light_view
}

fn ubo_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn tex_entry(
    binding: u32,
    visibility: wgpu::ShaderStages,
    view_dimension: wgpu::TextureViewDimension,
    sample_type: wgpu::TextureSampleType,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Texture {
            sample_type,
            view_dimension,
            multisampled: false,
        },
        count: None,
    }
}

fn sampler_entry(
    binding: u32,
    visibility: wgpu::ShaderStages,
    ty: wgpu::SamplerBindingType,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Sampler(ty),
        count: None,
    }
}

fn create_render_targets(device: &wgpu::Device, width: u32, height: u32) -> RenderTargets {
    let half_w = (width / 2).max(1);
    let half_h = (height / 2).max(1);

    let mk_tex = |label: &str, w: u32, h: u32, format: wgpu::TextureFormat, usage: wgpu::TextureUsages| {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        (tex, view)
    };

    let color_usage = wgpu::TextureUsages::RENDER_ATTACHMENT
        | wgpu::TextureUsages::TEXTURE_BINDING
        | wgpu::TextureUsages::COPY_SRC
        | wgpu::TextureUsages::COPY_DST;

    let (hdr_color, hdr_color_view) = mk_tex("hdr-color", width, height, wgpu::TextureFormat::Rgba16Float, color_usage);
    let (hdr_opaque_copy, hdr_opaque_copy_view) = mk_tex("hdr-opaque-copy", width, height, wgpu::TextureFormat::Rgba16Float, color_usage);
    let (g_normal_rough, g_normal_rough_view) = mk_tex("g-normal-rough", width, height, wgpu::TextureFormat::Rgba16Float, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
    let (scene_depth, scene_depth_view) = mk_tex("scene-depth", width, height, wgpu::TextureFormat::Depth32Float, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC);
    let (scene_depth_copy, scene_depth_copy_view) = mk_tex("scene-depth-copy", width, height, wgpu::TextureFormat::Depth32Float, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);

    let (gtao_raw, gtao_raw_view) = mk_tex("gtao-raw", half_w, half_h, wgpu::TextureFormat::R8Unorm, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
    let (gtao_blur, gtao_blur_view) = mk_tex("gtao-blur", half_w, half_h, wgpu::TextureFormat::R8Unorm, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
    let (clouds, clouds_view) = mk_tex("clouds-half", half_w, half_h, wgpu::TextureFormat::Rgba16Float, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
    let (volumetrics, volumetrics_view) = mk_tex("volumetrics-half", half_w, half_h, wgpu::TextureFormat::Rgba16Float, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);

    let mut bloom_mips = Vec::with_capacity(BLOOM_MIPS);
    for i in 0..BLOOM_MIPS {
        let mw = (half_w >> i).max(1);
        let mh = (half_h >> i).max(1);
        let (t, v) = mk_tex(
            &format!("bloom-mip-{i}"),
            mw,
            mh,
            wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        bloom_mips.push((t, v, mw, mh));
    }

    RenderTargets {
        width,
        height,
        half_w,
        half_h,
        hdr_color,
        hdr_color_view,
        hdr_opaque_copy,
        hdr_opaque_copy_view,
        g_normal_rough,
        g_normal_rough_view,
        scene_depth,
        scene_depth_view,
        scene_depth_copy,
        scene_depth_copy_view,
        gtao_raw,
        gtao_raw_view,
        gtao_blur,
        gtao_blur_view,
        clouds,
        clouds_view,
        volumetrics,
        volumetrics_view,
        bloom_mips,
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn rebuild_target_bgs(
    device: &wgpu::Device,
    targets: &RenderTargets,
    frame_buf: &wgpu::Buffer,
    shadow_buf: &wgpu::Buffer,
    atmo_buf: &wgpu::Buffer,
    albedo_view: &wgpu::TextureView,
    cloud_3d_view: &wgpu::TextureView,
    shadow_array_view: &wgpu::TextureView,
    linear_sampler: &wgpu::Sampler,
    block_sampler: &wgpu::Sampler,
    cloud_sampler: &wgpu::Sampler,
    shadow_sampler: &wgpu::Sampler,
    bloom_down_bufs: &[wgpu::Buffer; BLOOM_MIPS],
    bloom_up_bufs: &[wgpu::Buffer; BLOOM_MIPS - 1],
    gtao_bgl: &wgpu::BindGroupLayout,
    clouds_bgl: &wgpu::BindGroupLayout,
    volumetrics_bgl: &wgpu::BindGroupLayout,
    water_bgl: &wgpu::BindGroupLayout,
    bloom_bgl: &wgpu::BindGroupLayout,
    composite_bgl: &wgpu::BindGroupLayout,
) -> (
    wgpu::BindGroup,
    wgpu::BindGroup,
    wgpu::BindGroup,
    wgpu::BindGroup,
    wgpu::BindGroup,
    Vec<wgpu::BindGroup>,
    Vec<wgpu::BindGroup>,
    wgpu::BindGroup,
) {
    let gtao_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("gtao-bg"),
        layout: gtao_bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: frame_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&targets.scene_depth_view) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&targets.g_normal_rough_view) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&targets.gtao_blur_view) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(linear_sampler) },
        ],
    });
    let gtao_blur_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("gtao-blur-bg"),
        layout: gtao_bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: frame_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&targets.scene_depth_view) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&targets.g_normal_rough_view) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&targets.gtao_raw_view) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(linear_sampler) },
        ],
    });
    let clouds_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("clouds-bg"),
        layout: clouds_bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: frame_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: atmo_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(cloud_3d_view) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(cloud_sampler) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&targets.scene_depth_view) },
        ],
    });
    let volumetrics_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("volumetrics-bg"),
        layout: volumetrics_bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: frame_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: shadow_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: atmo_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&targets.scene_depth_copy_view) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(shadow_array_view) },
            wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(shadow_sampler) },
        ],
    });
    let water_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("water-bg"),
        layout: water_bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: frame_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: atmo_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&targets.hdr_opaque_copy_view) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&targets.scene_depth_copy_view) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(albedo_view) },
            wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(linear_sampler) },
            wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(block_sampler) },
        ],
    });

    let mut bloom_down_bgs = Vec::with_capacity(BLOOM_MIPS);
    for i in 0..BLOOM_MIPS {
        let src_view = if i == 0 {
            &targets.hdr_color_view
        } else {
            &targets.bloom_mips[i - 1].1
        };
        bloom_down_bgs.push(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&format!("bloom-down-bg-{i}")),
            layout: bloom_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(src_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(linear_sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: bloom_down_bufs[i].as_entire_binding() },
            ],
        }));
    }

    let mut bloom_up_bgs = Vec::with_capacity(BLOOM_MIPS - 1);
    for i in 0..(BLOOM_MIPS - 1) {
        let src_idx = BLOOM_MIPS - 1 - i;
        bloom_up_bgs.push(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&format!("bloom-up-bg-{i}")),
            layout: bloom_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&targets.bloom_mips[src_idx].1) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(linear_sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: bloom_up_bufs[i].as_entire_binding() },
            ],
        }));
    }

    let composite_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("composite-bg"),
        layout: composite_bgl,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: frame_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: atmo_buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&targets.hdr_color_view) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&targets.scene_depth_copy_view) },
            wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&targets.gtao_blur_view) },
            wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&targets.clouds_view) },
            wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&targets.volumetrics_view) },
            wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&targets.bloom_mips[0].1) },
            wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::Sampler(linear_sampler) },
        ],
    });

    (
        gtao_bg,
        gtao_blur_bg,
        clouds_bg,
        volumetrics_bg,
        water_bg,
        bloom_down_bgs,
        bloom_up_bgs,
        composite_bg,
    )
}
