//! [`ParticleFeature`]: simulates and draws particles on the GPU, and draws trails and beams.
//!
//! Each frame:
//!
//! 1. `prepare` turns the [`ParticleFrame`] built by [`crate::emitter::tick_effects`] into
//!    GPU tables: one [`GpuEmitter`] per live emitter (camera-relative), update jobs covering
//!    every emitter's ring of slots, and spawn jobs for the new particles. Trails and beams
//!    become camera-facing ribbon triangles.
//! 2. `compute` clears freshly allocated rings, then runs `cs_update` (move, collide and
//!    relight every live particle), `cs_spawn` (write the new ones) and `cs_sub_spawn`
//!    (particles that hit something or died feeding other layers) from
//!    `shaders/particles_sim.wgsl`. World-space particles are stored camera-relative and
//!    shifted by the camera's movement, so they stay precise anywhere in a solar system.
//!    Last, `cs_sort` (`shaders/particles_sort.wgsl`) orders each visible layer's slots far
//!    to near.
//! 3. `draw` (transparent phase) draws ribbons, then each visible emitter far to near as one
//!    instanced quad per slot in that order (`shaders/particles_draw.wgsl`), softened against
//!    the scene depth copy. Layers of [`Debris`](crate::Debris) draw instead as solid pieces, one
//!    instanced mesh per slot, in the depth prepass, the opaque phase and the nearer shadow
//!    cascades (`shaders/debris*.wgsl`).
//!
//! A frame rendered twice (a screenshot right after the scheduled render) is simulated once.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use bytemuck::Zeroable;
use engine_assets::Assets;
use engine_core::math::{DVec3, Mat3, Vec3};
use engine_render::image_cache::TextureUse;
use engine_render::shadows::ShadowTiles;
use engine_render::wgpu;
use engine_render::wgpu::util::DeviceExt;
use engine_render::{
    FeatureStats, FrameContext, GpuShared, GrowBuffer, Image, ImageTexture, PrepareOut,
    RenderFeature, RenderPhase, RenderSettings, ViewData,
};

use crate::debris;
use crate::effect::Sprite;
use crate::emitter::{MAX_CURSORS, ParticleFrame, PoolRange, VfxSettings};
use crate::gpu::{
    CHUNK, GpuEmitter, GpuParticle, GpuSim, GpuSpawn, GpuSubEvent, GpuUpdate, NO_CURSOR,
    RibbonVertex,
};
use crate::sheets;
use crate::shift::PendingShift;
use crate::trail::{Ribbons, build_ribbon};

/// Shared particle structs and helpers.
pub const SHADER_COMMON: &str = include_str!("shaders/particles_common.wgsl");
/// Fog in front of particles (needs `lib_frame`).
pub const SHADER_FOG: &str = include_str!("shaders/particles_fog.wgsl");
/// Debris pieces: bindings, the piece a slot draws, dissolve and materials.
pub const SHADER_DEBRIS_COMMON: &str = include_str!("shaders/debris_common.wgsl");
/// Debris in the depth prepass and the opaque phase (`vs_debris`, `fs_debris_prepass`,
/// `fs_debris`).
pub const SHADER_DEBRIS: &str = include_str!("shaders/debris.wgsl");
/// Debris in the shadow cascades (`vs_debris_shadow`).
pub const SHADER_DEBRIS_SHADOW: &str = include_str!("shaders/debris_shadow.wgsl");
/// Simulation kernels (`cs_update`, `cs_spawn`).
pub const SHADER_SIM: &str = include_str!("shaders/particles_sim.wgsl");
/// Particle sprites (`vs_particle`, `fs_particle`).
pub const SHADER_DRAW: &str = include_str!("shaders/particles_draw.wgsl");
/// Sorting each layer's particles far to near (`cs_sort`).
pub const SHADER_SORT: &str = include_str!("shaders/particles_sort.wgsl");
/// Trails and beams (`vs_ribbon`, `fs_ribbon`).
pub const SHADER_RIBBONS: &str = include_str!("shaders/ribbons.wgsl");

/// A particle shader's own source with the shared particle code in front (then composed with
/// `lib_types` + `lib_frame` by the renderer).
pub fn particle_shader(source: &str) -> String {
    format!("{SHADER_COMMON}\n{SHADER_FOG}\n{source}")
}

/// A debris shader's own source with the shared particle and debris code in front. Scene
/// passes are then composed with `lib_frame`; the shadow pass only with `lib_types`.
pub fn debris_shader(source: &str) -> String {
    format!("{SHADER_COMMON}\n{SHADER_DEBRIS_COMMON}\n{source}")
}

/// Most slots one `cs_sort` workgroup sorts; longer rings are sorted in runs of this many.
const SORT_MAX: u32 = 2048;

/// One run of a layer's slots for `cs_sort` (`SortJob` in `particles_sort.wgsl`), with the
/// distances its keys span.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct GpuSortJob {
    first: u32,
    count: u32,
    near: f32,
    far: f32,
}

/// Nearest shadow cascades debris draws into (the far ones are too coarse for it).
const DEBRIS_SHADOW_CASCADES: usize = 2;
/// Farthest debris casts shadows from, meters.
const DEBRIS_SHADOW_DISTANCE: f32 = 60.0;
/// Farthest smoke and dust cast shadows from, meters.
const PARTICLE_SHADOW_DISTANCE: f32 = 120.0;
/// Most particle slots that draw shadows per frame (nearest layers first), which bounds the
/// fill a big smoke cloud can cost.
const PARTICLE_SHADOW_SLOTS: u32 = 30_000;

/// Whether a layer's particles cast stochastic shadows: lit, alpha-blended smoke and dust
/// (not glows, flames, sparks, haze or water, which let the light through or give it off).
fn casts_particle_shadow(e: &GpuEmitter) -> bool {
    let sprite = e.spin_look[2];
    let matter = sprite == Sprite::Smoke.code()
        || sprite == Sprite::Dust.code()
        || sprite == Sprite::Billow.code();
    matter && e.shade[1] > 0.5 && e.shade[2] < 0.5 && e.look[3] > 0.0
}

const PARTICLE_BYTES: u64 = std::mem::size_of::<GpuParticle>() as u64;
const INITIAL_SLOTS: u32 = 1 << 16;
/// Workgroups per dispatch dimension.
const MAX_GROUPS: u32 = 65_535;
/// Most sub-emitter events (hits, deaths and flights feeding other layers) in one frame; the
/// rest are dropped.
const MAX_SUB_EVENTS: u32 = 1 << 16;
/// Events per `cs_sub_spawn` workgroup.
const SUB_GROUP: u32 = 64;
/// Exposure that glow values are authored for (EV100 14, a bright overcast day).
const GLOW_REFERENCE_EV100: f32 = 14.0;

/// Multiplier for authored glow (cd/m²) at the camera's current pre-exposure, so effects keep
/// their color at night and still read by day. `weight` 1 is physical, 0 ignores exposure.
pub fn glow_scale(exposure: f32, weight: f32) -> f32 {
    let reference = engine_render::frame::ev100_to_exposure(GLOW_REFERENCE_EV100);
    if exposure <= 0.0 {
        return 1.0;
    }
    (reference / exposure).powf(1.0 - weight.clamp(0.0, 1.0))
}

struct Gpu {
    update: wgpu::ComputePipeline,
    spawn: wgpu::ComputePipeline,
    sub_spawn: wgpu::ComputePipeline,
    sort: wgpu::ComputePipeline,
    draw: wgpu::RenderPipeline,
    ribbon: wgpu::RenderPipeline,
    debris: wgpu::RenderPipeline,
    debris_prepass: wgpu::RenderPipeline,
    debris_shadow: wgpu::RenderPipeline,
    smoke_shadow: wgpu::RenderPipeline,
    sim_layout: wgpu::BindGroupLayout,
    sort_layout: wgpu::BindGroupLayout,
    draw_layout: wgpu::BindGroupLayout,
    debris_layout: wgpu::BindGroupLayout,
    /// Every debris piece's vertices ([`debris::pieces`]).
    pieces: wgpu::Buffer,
    particles: wgpu::Buffer,
    /// The slot each instance draws: every visible layer's ring sorted far to near.
    order: wgpu::Buffer,
    slots: u32,
    /// The previous particle buffer and its size, copied into the new one after growing.
    old_particles: Option<(wgpu::Buffer, u64)>,
    emitters: GrowBuffer,
    spawns: GrowBuffer,
    updates: GrowBuffer,
    /// A count, then this frame's [`GpuSortJob`]s.
    sort_jobs: GrowBuffer,
    sim: wgpu::Buffer,
    /// What the view being drawn adds to the particles' camera-relative positions: the origin
    /// the simulation ran against minus this view's (zero in the main view).
    view_shift: wgpu::Buffer,
    /// Sub-emitter events: a count, then the events (cleared each frame).
    events: wgpu::Buffer,
    /// Spawn cursors of layers fed by sub-emitters (kept from frame to frame).
    cursors: wgpu::Buffer,
    ribbons: GrowBuffer,
    sim_group: Option<wgpu::BindGroup>,
    sort_group: Option<wgpu::BindGroup>,
    draw_group: Option<wgpu::BindGroup>,
    debris_group: Option<wgpu::BindGroup>,
    /// View size the bind groups' scene copies were made for.
    bound_size: (u32, u32),
    /// Baked smoke sheets (group 2 of the draw pipelines, see [`sheets`]).
    sheet_layout: wgpu::BindGroupLayout,
    sheet_info: wgpu::Buffer,
    /// A 1x1 stand-in bound where a sheet's map is not loaded.
    sheet_dummy: wgpu::TextureView,
    sheet_group: Option<wgpu::BindGroup>,
    /// `ImageTexture::id` of every bound map (0 for the stand-in).
    sheet_bound: [u64; sheets::KINDS * sheets::MAPS],
}

/// Draws particles, trails and beams. Added by [`crate::VfxPlugin`].
#[derive(Default)]
pub struct ParticleFeature {
    gpu: Option<Gpu>,
    /// Baked smoke and dust sheets, asked for on the first prepare.
    sheets: sheets::SheetHandles,
    /// Most particle slots one storage binding can hold on this device.
    device_slots: u32,
    emitters: Vec<GpuEmitter>,
    spawns: Vec<GpuSpawn>,
    updates: Vec<GpuUpdate>,
    cleared: Vec<PoolRange>,
    /// Visible emitters: view depth, first slot, slot count (drawn far to near).
    draws: Vec<(f32, u32, u32)>,
    /// Runs of visible layers to sort far to near.
    sort_jobs: Vec<GpuSortJob>,
    /// Visible debris layers: first slot, slot count.
    debris_draws: Vec<(u32, u32)>,
    /// Debris layers near enough to cast shadows: first slot, slot count.
    debris_shadows: Vec<(u32, u32)>,
    /// For each of `debris_shadows`, the part of each near cascade its pieces' shadows are
    /// drawn within, in texels (x, y, width, height; none: outside the map).
    debris_shadow_rects: Vec<[Option<[u32; 4]>; DEBRIS_SHADOW_CASCADES]>,
    /// The tiles of each near cascade those parts cover.
    debris_tiles: [ShadowTiles; DEBRIS_SHADOW_CASCADES],
    /// Smoke and dust layers that cast shadows, nearest first: distance, first slot, slot count.
    particle_shadows: Vec<(f32, u32, u32)>,
    /// Most sub-emitter events this frame (bounds the `cs_sub_spawn` dispatch).
    sub_events: u32,
    ribbon_vertices: Vec<RibbonVertex>,
    ribbon_count: u32,
    last_frame: Option<u64>,
    last_origin: Option<DVec3>,
    /// A re-anchor taken in `prepare_serial` for this frame's step.
    reanchor: Option<engine_world::WorldShift>,
    /// Run the simulation in this frame's `compute` (false when re-rendering a frame).
    simulate: bool,
    /// Sort again in `compute` without stepping: a view whose eye is not the one the frame
    /// was stepped for (a portal's or a mirror's).
    resort: bool,
    soft: bool,
    /// Some emitter this frame draws heat haze or a portal (needs the scene color copy).
    haze: bool,
    /// Colliding particles also hit last frame's scene depth (needs the scene depth copy).
    scene_collision: bool,
    /// Lit smoke shades itself from the sun (`VfxSettings::self_shadow`).
    self_shadow: bool,
    skipped: u32,
    stats: FeatureStats,
}

impl ParticleFeature {
    /// Sort every visible layer's ring far to near from the view's eye.
    fn sort_pass(encoder: &mut wgpu::CommandEncoder, g: &Gpu, jobs: u32) {
        let (true, Some(group)) = (jobs > 0, &g.sort_group) else {
            return;
        };
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("vfx sort"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&g.sort);
        pass.set_bind_group(0, group, &[]);
        let (x, y) = dispatch_size(jobs);
        pass.dispatch_workgroups(x, y, 1);
    }

    /// Particle slots the GPU buffer holds now.
    pub fn slots(&self) -> u32 {
        self.gpu.as_ref().map_or(0, |g| g.slots)
    }
}

fn storage(
    binding: u32,
    read_only: bool,
    visibility: wgpu::ShaderStages,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn write_view_shift(gpu: &GpuShared, g: &Gpu, shift: Vec3) {
    gpu.queue.write_buffer(
        &g.view_shift,
        0,
        bytemuck::cast_slice(&shift.extend(0.0).to_array()),
    );
}

fn uniform(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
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

fn particle_buffer(device: &wgpu::Device, slots: u32) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("vfx particles"),
        size: slots as u64 * PARTICLE_BYTES,
        usage: wgpu::BufferUsages::STORAGE
            | wgpu::BufferUsages::COPY_DST
            | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    })
}

/// The draw order of `slots` slots, each drawing itself until the first sort.
fn order_buffer(gpu: &GpuShared, slots: u32) -> wgpu::Buffer {
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("vfx draw order"),
        size: slots as u64 * 4,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let identity: Vec<u32> = (0..slots).collect();
    gpu.queue
        .write_buffer(&buffer, 0, bytemuck::cast_slice(&identity));
    buffer
}

/// Premultiplied blending: alpha 0 adds light, alpha 1 covers what's behind.
const PREMULTIPLIED: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    },
};

const RIBBON_ATTRIBUTES: [wgpu::VertexAttribute; 7] = wgpu::vertex_attr_array![
    0 => Float32x3, 1 => Float32, 2 => Float32x4, 3 => Float32, 4 => Float32, 5 => Float32,
    6 => Float32
];

/// Workgroup counts for `jobs` one-workgroup jobs (2D past the per-dimension limit).
fn dispatch_size(jobs: u32) -> (u32, u32) {
    if jobs <= MAX_GROUPS {
        (jobs, 1)
    } else {
        (MAX_GROUPS, jobs.div_ceil(MAX_GROUPS))
    }
}

impl RenderFeature for ParticleFeature {
    fn name(&self) -> &str {
        "vfx_particles"
    }

    /// After other transparent geometry (water surfaces), so splashes draw over them.
    fn order(&self) -> i32 {
        100
    }

    fn init(&mut self, gpu: &GpuShared) {
        let device = &gpu.device;
        let limit = device.limits().max_storage_buffer_binding_size;
        self.device_slots = (limit / PARTICLE_BYTES).min(u32::MAX as u64) as u32;

        let compute = wgpu::ShaderStages::COMPUTE;
        let sim_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vfx sim"),
            entries: &[
                storage(0, false, compute),
                storage(1, true, compute),
                storage(2, true, compute),
                storage(3, true, compute),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: compute,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: compute,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                storage(6, false, compute),
                storage(7, false, compute),
            ],
        });
        let draw_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vfx draw"),
            entries: &[
                storage(0, true, wgpu::ShaderStages::VERTEX),
                storage(1, true, wgpu::ShaderStages::VERTEX),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                storage(4, true, wgpu::ShaderStages::VERTEX),
                uniform(5, wgpu::ShaderStages::VERTEX),
            ],
        });

        let both = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        let sheet_texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let sheet_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vfx sheets"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: both,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                sheet_texture(2),
                sheet_texture(3),
                sheet_texture(4),
                sheet_texture(5),
                sheet_texture(6),
                sheet_texture(7),
                sheet_texture(8),
                sheet_texture(9),
                sheet_texture(10),
            ],
        });
        let sheet_info = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vfx sheet info"),
            size: std::mem::size_of::<GpuSheetInfo>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sheet_dummy = gpu
            .device
            .create_texture_with_data(
                &gpu.queue,
                &wgpu::TextureDescriptor {
                    label: Some("vfx sheet stand-in"),
                    size: wgpu::Extent3d {
                        width: 1,
                        height: 1,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                },
                wgpu::util::TextureDataOrder::LayerMajor,
                &[128, 128, 128, 0],
            )
            .create_view(&Default::default());

        let sim_shader = gpu.shader("vfx sim", &particle_shader(SHADER_SIM), true);
        let sim_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vfx sim"),
            bind_group_layouts: &[Some(&gpu.frame_layout), Some(&sim_layout)],
            immediate_size: 0,
        });
        let kernel = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&sim_pipeline_layout),
                module: &sim_shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let update = kernel("cs_update");
        let spawn = kernel("cs_spawn");
        let sub_spawn = kernel("cs_sub_spawn");

        let sort_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vfx sort"),
            entries: &[
                storage(0, true, compute),
                storage(1, true, compute),
                storage(2, true, compute),
                storage(3, false, compute),
                uniform(4, compute),
            ],
        });
        let sort_shader = gpu.shader(
            "vfx sort",
            &format!("{SHADER_COMMON}\n{SHADER_SORT}"),
            false,
        );
        let sort = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("cs_sort"),
            layout: Some(
                &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("vfx sort"),
                    bind_group_layouts: &[Some(&sort_layout)],
                    immediate_size: 0,
                }),
            ),
            module: &sort_shader,
            entry_point: Some("cs_sort"),
            compilation_options: Default::default(),
            cache: None,
        });

        let target = [Some(wgpu::ColorTargetState {
            format: gpu.formats.hdr,
            blend: Some(PREMULTIPLIED),
            write_mask: wgpu::ColorWrites::ALL,
        })];
        let draw_shader = gpu.shader("vfx particles", &particle_shader(SHADER_DRAW), true);
        let draw_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vfx particles"),
            bind_group_layouts: &[
                Some(&gpu.frame_layout),
                Some(&draw_layout),
                Some(&sheet_layout),
            ],
            immediate_size: 0,
        });
        let draw = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vfx particles"),
            layout: Some(&draw_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &draw_shader,
                entry_point: Some("vs_particle"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(gpu.depth_state(false)),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &draw_shader,
                entry_point: Some("fs_particle"),
                compilation_options: Default::default(),
                targets: &target,
            }),
            multiview_mask: None,
            cache: None,
        });
        // Smoke and dust shadows: boxes along each puff's shadow, multiplying the scene behind.
        let smoke_shadow = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vfx smoke shadows"),
            layout: Some(&draw_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &draw_shader,
                entry_point: Some("vs_smoke_shadow"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            // Back faces only: each pixel of the box is drawn once, from outside or inside.
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: Some(wgpu::Face::Front),
                ..Default::default()
            },
            // The box's back faces lie behind the ground it shadows: no depth test (the shader
            // reads the scene depth itself).
            depth_stencil: Some(wgpu::DepthStencilState {
                depth_compare: Some(wgpu::CompareFunction::Always),
                ..gpu.depth_state(false)
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &draw_shader,
                entry_point: Some("fs_smoke_shadow"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: gpu.formats.hdr,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::Zero,
                            dst_factor: wgpu::BlendFactor::Src,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::Zero,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let ribbon_shader = gpu.shader("vfx ribbons", &particle_shader(SHADER_RIBBONS), true);
        let ribbon_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("vfx ribbons"),
                bind_group_layouts: &[Some(&gpu.frame_layout)],
                immediate_size: 0,
            });
        let ribbon = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vfx ribbons"),
            layout: Some(&ribbon_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &ribbon_shader,
                entry_point: Some("vs_ribbon"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<RibbonVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &RIBBON_ATTRIBUTES,
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(gpu.depth_state(false)),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &ribbon_shader,
                entry_point: Some("fs_ribbon"),
                compilation_options: Default::default(),
                targets: &target,
            }),
            multiview_mask: None,
            cache: None,
        });

        // Debris: solid pieces in the prepass, the opaque phase and the shadow cascades.
        let debris_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vfx debris"),
            entries: &[
                storage(0, true, wgpu::ShaderStages::VERTEX),
                storage(1, true, wgpu::ShaderStages::VERTEX),
                storage(2, true, wgpu::ShaderStages::VERTEX),
                uniform(3, wgpu::ShaderStages::VERTEX),
            ],
        });
        let debris_scene_shader = gpu.shader("vfx debris", &debris_shader(SHADER_DEBRIS), true);
        let debris_shadow_shader = gpu.shader(
            "vfx debris shadow",
            &debris_shader(SHADER_DEBRIS_SHADOW),
            false,
        );
        let debris_scene_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vfx debris"),
            bind_group_layouts: &[Some(&gpu.frame_layout), Some(&debris_layout)],
            immediate_size: 0,
        });
        let debris_shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vfx debris shadow"),
            bind_group_layouts: &[Some(&gpu.shadow_view_layout), Some(&debris_layout)],
            immediate_size: 0,
        });
        // Pieces are thin enough in places that both sides can show.
        let solid = wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        };
        let debris_pipeline = |label, fs, targets: &[Option<wgpu::ColorTargetState>]| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&debris_scene_layout),
                vertex: wgpu::VertexState {
                    module: &debris_scene_shader,
                    entry_point: Some("vs_debris"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: solid,
                depth_stencil: Some(gpu.depth_state(true)),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &debris_scene_shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let debris = debris_pipeline(
            "vfx debris",
            "fs_debris",
            &[Some(wgpu::ColorTargetState {
                format: gpu.formats.hdr,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        );
        let debris_prepass = debris_pipeline(
            "vfx debris prepass",
            "fs_debris_prepass",
            &gpu.prepass_targets(),
        );
        let debris_shadow = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vfx debris shadow"),
            layout: Some(&debris_shadow_layout),
            vertex: wgpu::VertexState {
                module: &debris_shadow_shader,
                entry_point: Some("vs_debris_shadow"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                unclipped_depth: gpu.features.contains(wgpu::Features::DEPTH_CLIP_CONTROL),
                ..solid
            },
            depth_stencil: Some(gpu.shadow_depth_state()),
            multisample: Default::default(),
            fragment: None,
            multiview_mask: None,
            cache: None,
        });
        let piece_vertices = debris::pieces();
        let pieces = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vfx debris pieces"),
            size: std::mem::size_of_val(piece_vertices.as_slice()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue
            .write_buffer(&pieces, 0, bytemuck::cast_slice(&piece_vertices));

        let storage_usage = wgpu::BufferUsages::STORAGE;
        let slots = INITIAL_SLOTS.min(self.device_slots.max(1024));
        let events = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vfx sub events"),
            size: 16 + MAX_SUB_EVENTS as u64 * std::mem::size_of::<GpuSubEvent>() as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let cursors = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vfx sub cursors"),
            size: MAX_CURSORS as u64 * 4,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        self.gpu = Some(Gpu {
            update,
            spawn,
            sub_spawn,
            sort,
            draw,
            ribbon,
            debris,
            debris_prepass,
            debris_shadow,
            smoke_shadow,
            sim_layout,
            sort_layout,
            draw_layout,
            debris_layout,
            pieces,
            particles: particle_buffer(device, slots),
            order: order_buffer(gpu, slots),
            slots,
            old_particles: None,
            emitters: GrowBuffer::new(
                device,
                "vfx emitters",
                storage_usage,
                64 * std::mem::size_of::<GpuEmitter>() as u64,
            ),
            spawns: GrowBuffer::new(device, "vfx spawns", storage_usage, 64 * 1024),
            updates: GrowBuffer::new(device, "vfx updates", storage_usage, 64 * 1024),
            sort_jobs: GrowBuffer::new(device, "vfx sort jobs", storage_usage, 16 * 1024),
            sim: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("vfx sim"),
                size: std::mem::size_of::<GpuSim>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            view_shift: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("vfx view shift"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            events,
            cursors,
            ribbons: GrowBuffer::new(
                device,
                "vfx ribbons",
                wgpu::BufferUsages::VERTEX,
                4096 * std::mem::size_of::<RibbonVertex>() as u64,
            ),
            sim_group: None,
            sort_group: None,
            draw_group: None,
            debris_group: None,
            bound_size: (0, 0),
            sheet_layout,
            sheet_info,
            sheet_dummy,
            sheet_group: None,
            sheet_bound: [u64::MAX; sheets::KINDS * sheets::MAPS],
        });
    }

    fn resize(&mut self, _gpu: &GpuShared, _width: u32, _height: u32) {
        // The scene depth copy is recreated with the other size-dependent targets.
        if let Some(g) = &mut self.gpu {
            g.draw_group = None;
            g.debris_group = None;
        }
    }

    fn prepares_shared(&self) -> bool {
        true
    }

    fn prepare_serial(
        &mut self,
        world: &mut World,
        _gpu: &GpuShared,
        view: &ViewData,
        _settings: &RenderSettings,
    ) {
        // The only write: take a re-anchor the world left for the particles (read in
        // `prepare_shared`, beside the other features).
        if self.gpu.is_none() {
            return;
        }
        self.sheets.request(world);
        let frame = world.get_resource::<ParticleFrame>().map(|f| f.frame);
        // Extra views (portals, mirrors) draw before the main view, which steps the frame.
        if !view.extra_view && frame.is_some() && frame != self.last_frame {
            self.reanchor = world
                .get_resource_mut::<PendingShift>()
                .and_then(|mut p| p.0.take());
        }
    }

    fn prepare_shared(
        &mut self,
        world: &World,
        gpu: &GpuShared,
        view: &ViewData,
        _settings: &RenderSettings,
        out: &mut PrepareOut,
    ) {
        self.stats = FeatureStats::default();
        self.simulate = false;
        self.resort = false;
        let Some(g) = self.gpu.as_mut() else {
            return;
        };
        bind_sheets(g, &self.sheets, world, gpu);
        let settings = world
            .get_resource::<VfxSettings>()
            .cloned()
            .unwrap_or_default();
        if !settings.enabled {
            self.clear_draws();
            self.ribbon_count = 0;
            return;
        }
        self.soft = settings.soft_particles;
        self.scene_collision = settings.scene_collision;
        self.self_shadow = settings.self_shadow;

        // Ribbons follow the camera every time the frame is drawn.
        self.ribbon_vertices.clear();
        if let Some(ribbons) = world.get_resource::<Ribbons>() {
            let out = &mut self.ribbon_vertices;
            ribbons.for_each_ribbon(|points, style, additive| {
                build_ribbon(points, view.origin, style, additive, out);
            });
        }
        let glow = glow_scale(view.exposure, settings.glow_exposure);
        for v in &mut self.ribbon_vertices {
            for c in &mut v.color[..3] {
                *c *= glow;
            }
        }
        self.ribbon_count = self.ribbon_vertices.len() as u32;
        if self.ribbon_count > 0 {
            g.ribbons.write(
                &gpu.device,
                &gpu.queue,
                bytemuck::cast_slice(&self.ribbon_vertices),
            );
        }

        let Some(frame_number) = world.get_resource::<ParticleFrame>().map(|f| f.frame) else {
            self.clear_draws();
            return;
        };
        // Drawn again in the same frame (a screenshot), or an extra view (a portal's or a
        // mirror's, drawn before the main view steps the frame): show the particles as the
        // last step left them, seen from this view's eye. They are kept relative to the eye
        // the step ran for, so this view adds the difference.
        if self.last_frame == Some(frame_number) || view.extra_view {
            let Some(mut sim_origin) = self.last_origin else {
                self.clear_draws();
                return;
            };
            if view.extra_view
                && self.last_frame != Some(frame_number)
                && let Some(s) = world
                    .get_resource::<PendingShift>()
                    .and_then(|p| p.0.as_ref())
            {
                // The step to come re-anchors the world: the last eye moves with it.
                sim_origin = s.point(sim_origin);
            }
            let shift = (sim_origin - view.origin).as_vec3();
            self.resort = shift != Vec3::ZERO;
            write_view_shift(gpu, g, shift);
            self.fill_stats();
            return;
        }
        self.last_frame = Some(frame_number);
        self.simulate = true;
        self.haze = false;
        write_view_shift(gpu, g, Vec3::ZERO);
        // If the world re-anchored since the last step, the last camera origin moves with it
        // and the particles turn and pick up the old frame's motion.
        let reanchor = self.reanchor.take();
        let mut turn = None;
        if let (Some(s), Some(last)) = (reanchor, self.last_origin.as_mut()) {
            let old = *last;
            *last = s.point(old);
            if !s.is_translation_only()
                || s.velocity != DVec3::ZERO
                || s.angular_velocity != DVec3::ZERO
            {
                let r = s.rotation.as_quat();
                let carried = s.velocity + s.angular_velocity.cross(s.rotation * old);
                turn = Some((r, carried.as_vec3(), s.angular_velocity.as_vec3()));
            }
        }
        let frame = world.resource::<ParticleFrame>();
        let shift = self
            .last_origin
            .map_or(Vec3::ZERO, |o| (o - view.origin).as_vec3());
        self.last_origin = Some(view.origin);

        // Grow the particle buffer to the pool's high-water mark.
        let need = frame.pool_high_water.min(self.device_slots);
        if need > g.slots {
            let slots = need
                .next_power_of_two()
                .max(INITIAL_SLOTS)
                .min(self.device_slots);
            let old = std::mem::replace(&mut g.particles, particle_buffer(&gpu.device, slots));
            // Keep any copy still waiting from an earlier growth (it holds the live data).
            if g.old_particles.is_none() {
                g.old_particles = Some((old, g.slots as u64 * PARTICLE_BYTES));
            }
            g.order = order_buffer(gpu, slots);
            g.slots = slots;
            g.sim_group = None;
            g.sort_group = None;
            g.draw_group = None;
            g.debris_group = None;
        }

        // Emitter table, update and spawn jobs, and the draw list.
        self.emitters.clear();
        self.updates.clear();
        self.spawns.clear();
        self.draws.clear();
        self.sort_jobs.clear();
        self.debris_draws.clear();
        self.debris_shadows.clear();
        self.debris_shadow_rects.clear();
        self.debris_tiles = Default::default();
        self.particle_shadows.clear();
        self.skipped = 0;
        self.sub_events = 0;
        let max_draw = settings.draw_distance.max(1.0);
        // Table index + 1 of each frame emitter (0 when skipped), for sub-emitter targets.
        let mut table = Vec::with_capacity(frame.emitters.len());
        let mut next = 0;
        for fe in &frame.emitters {
            if fe.range.end() > g.slots {
                table.push(0);
            } else {
                next += 1;
                table.push(next);
            }
        }
        for fe in &frame.emitters {
            if fe.range.end() > g.slots {
                self.skipped += 1;
                continue;
            }
            let index = self.emitters.len() as u32;
            let rel = view.relative(fe.origin);
            let prev = view.relative(fe.prev_origin);
            let mut e = fe.gpu;
            e.origin[..3].copy_from_slice(&rel.to_array());
            e.prev[..3].copy_from_slice(&prev.to_array());
            match fe.plane {
                Some((point, normal)) => {
                    let d = -normal.dot(view.relative(point));
                    e.plane = [normal.x, normal.y, normal.z, d];
                    e.collide[3] = 1.0;
                }
                None => e.collide[3] = 0.0,
            }
            e.shade[0] *= glow;
            if !self.soft {
                e.shade[3] = 0.0;
            }
            if e.spin_look[2] == Sprite::Haze.code() {
                if settings.heat_haze {
                    self.haze = true;
                } else {
                    e.look[3] = 0.0;
                }
            }
            // A portal shows the scene behind it, swirled.
            if e.spin_look[2] == Sprite::Vortex.code() {
                self.haze = true;
            }
            let PoolRange { base, len } = fe.range;
            e.ring = [base, len, fe.cursor.unwrap_or(NO_CURSOR), 0];
            for k in 0..3 {
                e.sub_target[k] = match e.sub_target[k] {
                    0 => 0,
                    t => table.get(t as usize - 1).copied().unwrap_or(0),
                };
                if e.sub_target[k] != 0 {
                    self.sub_events = self.sub_events.saturating_add(len);
                }
            }
            self.emitters.push(e);

            let mut k = 0;
            while k < len {
                self.updates.push(GpuUpdate {
                    emitter: index,
                    first: base + k,
                    count: CHUNK.min(len - k),
                    _pad: 0,
                });
                k += CHUNK;
            }
            for run in &fe.runs {
                let count = run.count.min(len);
                let from = view.relative(run.from);
                let to = view.relative(run.to);
                let mut k = 0;
                while k < count {
                    self.spawns.push(GpuSpawn {
                        emitter: index,
                        base,
                        capacity: len,
                        ring_start: (run.ring_start + k) % len.max(1),
                        count: CHUNK.min(count - k),
                        index: k,
                        run_count: count,
                        seed: run.seed,
                        from: [from.x, from.y, from.z, run.dt],
                        to: [to.x, to.y, to.z, run.pre_age],
                    });
                    k += CHUNK;
                }
            }

            let reach = fe.reach.max(0.5);
            let solid = e.direction[3] > 0.5;
            if solid && rel.length() - reach < DEBRIS_SHADOW_DISTANCE {
                // Its shadows are drawn within where its pieces land, and cut to that
                // (`draw_shadow`): the map is put back only in the tiles named here, so a
                // piece that got further would leave its shadow behind.
                let mut rects = [None; DEBRIS_SHADOW_CASCADES];
                for (c, rect) in rects.iter_mut().enumerate() {
                    let mut tiles = ShadowTiles::NONE;
                    tiles.add_sphere(view, c, rel, fe.landing_reach.max(0.5));
                    *rect = tiles.rects(view.cascades.map_size).first().copied();
                    self.debris_tiles[c].add(tiles);
                }
                if rects.iter().any(Option::is_some) {
                    self.debris_shadows.push((base, len));
                    self.debris_shadow_rects.push(rects);
                }
            }
            // Off-screen smoke still shadows what is on screen, so no frustum test here.
            if !solid
                && settings.particle_shadows
                && casts_particle_shadow(&e)
                && rel.length() - reach < PARTICLE_SHADOW_DISTANCE
            {
                self.particle_shadows.push((rel.length(), base, len));
            }
            if rel.length() - reach > max_draw || !view.frustum.intersects_sphere(rel, reach) {
                self.stats.culled += 1;
                continue;
            }
            if solid {
                self.debris_draws.push((base, len));
            } else {
                self.draws.push((view.view_depth(rel), base, len));
                let distance = rel.length();
                let mut k = 0;
                while k < len {
                    self.sort_jobs.push(GpuSortJob {
                        first: base + k,
                        count: SORT_MAX.min(len - k),
                        near: (distance - reach).max(0.0),
                        far: distance + reach,
                    });
                    k += SORT_MAX;
                }
            }
        }
        // Far to near, so nearer effects blend over farther ones.
        self.draws.sort_by(|a, b| b.0.total_cmp(&a.0));
        self.particle_shadows.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.cleared.clear();
        self.cleared
            .extend(frame.cleared.iter().filter(|r| r.end() <= g.slots).copied());

        let (device, queue) = (&gpu.device, &gpu.queue);
        let mut grown = false;
        if !self.emitters.is_empty() {
            grown |= g
                .emitters
                .write(device, queue, bytemuck::cast_slice(&self.emitters));
        }
        if !self.updates.is_empty() {
            grown |= g
                .updates
                .write(device, queue, bytemuck::cast_slice(&self.updates));
        }
        if !self.spawns.is_empty() {
            grown |= g
                .spawns
                .write(device, queue, bytemuck::cast_slice(&self.spawns));
        }
        if !self.sort_jobs.is_empty() {
            let mut bytes = Vec::with_capacity(16 + self.sort_jobs.len() * 16);
            bytes.extend_from_slice(bytemuck::cast_slice(&[
                self.sort_jobs.len() as u32,
                0,
                0,
                0,
            ]));
            bytes.extend_from_slice(bytemuck::cast_slice(&self.sort_jobs));
            if g.sort_jobs.write(device, queue, &bytes) {
                g.sort_group = None;
            }
        }
        if grown {
            g.sim_group = None;
            g.sort_group = None;
            g.draw_group = None;
            g.debris_group = None;
        }
        let sim = GpuSim {
            shift: [shift.x, shift.y, shift.z, view.time],
            counts: [
                self.updates.len() as u32,
                self.spawns.len() as u32,
                (view.frame_index & 0xFFFF_FFFF) as u32,
                self.sub_events.min(MAX_SUB_EVENTS),
            ],
            // Last frame's depth is in the old frame's axes after a turn: skip it for a frame.
            depth: [
                f32::from(self.scene_collision && !view.orthographic && turn.is_none()),
                view.near,
                0.25,
                f32::from(self.self_shadow),
            ],
            turn: match turn {
                Some((r, ..)) => {
                    let m = Mat3::from_quat(r);
                    [
                        m.x_axis.extend(1.0).to_array(),
                        m.y_axis.extend(0.0).to_array(),
                        m.z_axis.extend(0.0).to_array(),
                    ]
                }
                None => [[0.0; 4]; 3],
            },
            frame_velocity: turn.map_or([0.0; 4], |(_, v, _)| v.extend(0.0).to_array()),
            frame_spin: turn.map_or([0.0; 4], |(.., w)| w.extend(0.0).to_array()),
        };
        queue.write_buffer(&g.sim, 0, bytemuck::bytes_of(&sim));

        let slots = g.slots;
        self.fill_stats();
        let skipped = self.skipped;
        out.set("vfx.gpu_slots", slots as f64);
        out.set("vfx.drawn_emitters", self.draws.len() as f64);
        out.set("vfx.skipped_emitters", skipped as f64);
    }

    fn compute(&mut self, encoder: &mut wgpu::CommandEncoder, ctx: &FrameContext) {
        let Some(g) = self.gpu.as_mut() else {
            return;
        };
        let device = &ctx.gpu.device;
        // The scene copies are recreated when the view is resized.
        let size = (ctx.view.width, ctx.view.height);
        if g.bound_size != size {
            g.bound_size = size;
            g.sim_group = None;
            g.draw_group = None;
            g.debris_group = None;
        }
        if let Some((old, bytes)) = g.old_particles.take() {
            encoder.copy_buffer_to_buffer(&old, 0, &g.particles, 0, bytes);
        }
        if g.sim_group.is_none() {
            g.sim_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("vfx sim"),
                layout: &g.sim_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: g.particles.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: g.emitters.buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: g.spawns.buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: g.updates.buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: g.sim.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::TextureView(ctx.scene_depth_copy),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: g.events.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 7,
                        resource: g.cursors.as_entire_binding(),
                    },
                ],
            }));
        }
        if g.draw_group.is_none() {
            g.draw_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("vfx draw"),
                layout: &g.draw_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: g.particles.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: g.emitters.buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(ctx.scene_depth_copy),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(ctx.scene_color_copy),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: g.order.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: g.view_shift.as_entire_binding(),
                    },
                ],
            }));
        }
        if g.sort_group.is_none() {
            g.sort_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("vfx sort"),
                layout: &g.sort_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: g.particles.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: g.emitters.buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: g.sort_jobs.buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: g.order.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: g.view_shift.as_entire_binding(),
                    },
                ],
            }));
        }
        if g.debris_group.is_none() {
            g.debris_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("vfx debris"),
                layout: &g.debris_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: g.particles.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: g.emitters.buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: g.pieces.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: g.view_shift.as_entire_binding(),
                    },
                ],
            }));
        }
        if !self.simulate {
            // Another view of a frame already stepped: sort for this view's eye.
            if self.resort {
                Self::sort_pass(encoder, g, self.sort_jobs.len() as u32);
            }
            return;
        }
        for r in &self.cleared {
            encoder.clear_buffer(
                &g.particles,
                r.base as u64 * PARTICLE_BYTES,
                Some(r.len as u64 * PARTICLE_BYTES),
            );
        }
        let Some(group) = &g.sim_group else {
            return;
        };
        let sub_events = self.sub_events.min(MAX_SUB_EVENTS);
        if sub_events > 0 {
            encoder.clear_buffer(&g.events, 0, Some(16));
        }
        for (pipeline, jobs, label) in [
            (&g.update, self.updates.len() as u32, "vfx update"),
            (&g.spawn, self.spawns.len() as u32, "vfx spawn"),
            (
                &g.sub_spawn,
                sub_events.div_ceil(SUB_GROUP),
                "vfx sub spawn",
            ),
        ] {
            if jobs == 0 {
                continue;
            }
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some(label),
                timestamp_writes: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, ctx.frame_group, &[]);
            pass.set_bind_group(1, group, &[]);
            let (x, y) = dispatch_size(jobs);
            pass.dispatch_workgroups(x, y, 1);
        }
        Self::sort_pass(encoder, g, self.sort_jobs.len() as u32);
    }

    fn draw_prepass(&self, pass: &mut wgpu::RenderPass<'_>, _ctx: &FrameContext) {
        if let Some(g) = &self.gpu {
            self.draw_debris(pass, &g.debris_prepass, &self.debris_draws);
        }
    }

    fn shadow_moving(&self, map: usize, _ctx: &FrameContext) -> ShadowTiles {
        match self.debris_tiles.get(map) {
            Some(tiles) if self.gpu.is_some() => *tiles,
            _ => ShadowTiles::NONE,
        }
    }

    fn draw_shadow(&self, pass: &mut wgpu::RenderPass<'_>, cascade: usize, ctx: &FrameContext) {
        let (true, Some(g)) = (cascade < DEBRIS_SHADOW_CASCADES, &self.gpu) else {
            return;
        };
        let (false, Some(group)) = (self.debris_shadows.is_empty(), &g.debris_group) else {
            return;
        };
        pass.set_pipeline(&g.debris_shadow);
        pass.set_bind_group(1, group, &[]);
        if ctx.view.extra_view {
            // Its maps are drawn whole every frame, and the parts were worked out for the
            // main view's.
            for &(base, len) in &self.debris_shadows {
                pass.draw(0..debris::VERTICES as u32, base..base + len);
            }
            return;
        }
        let mut cut = false;
        for (&(base, len), rects) in self.debris_shadows.iter().zip(&self.debris_shadow_rects) {
            if let Some([x, y, w, h]) = rects[cascade] {
                pass.set_scissor_rect(x, y, w, h);
                pass.draw(0..debris::VERTICES as u32, base..base + len);
                cut = true;
            }
        }
        if cut {
            let size = ctx.view.cascades.map_size;
            pass.set_scissor_rect(0, 0, size, size);
        }
    }

    fn draw(&self, phase: RenderPhase, pass: &mut wgpu::RenderPass<'_>, _ctx: &FrameContext) {
        let Some(g) = &self.gpu else {
            return;
        };
        if phase == RenderPhase::Opaque {
            self.draw_debris(pass, &g.debris, &self.debris_draws);
            return;
        }
        if phase != RenderPhase::Transparent {
            return;
        }
        if let (false, Some(group), Some(sheet_group)) = (
            self.particle_shadows.is_empty(),
            &g.draw_group,
            &g.sheet_group,
        ) {
            pass.set_pipeline(&g.smoke_shadow);
            pass.set_bind_group(1, group, &[]);
            pass.set_bind_group(2, sheet_group, &[]);
            let mut budget = PARTICLE_SHADOW_SLOTS;
            for &(_, base, len) in &self.particle_shadows {
                let n = len.min(budget);
                if n == 0 {
                    break;
                }
                pass.draw(0..36, base..base + n);
                budget -= n;
            }
        }
        if self.ribbon_count > 0 {
            pass.set_pipeline(&g.ribbon);
            pass.set_vertex_buffer(0, g.ribbons.buffer.slice(..));
            pass.draw(0..self.ribbon_count, 0..1);
        }
        if let (false, Some(group), Some(sheet_group)) =
            (self.draws.is_empty(), &g.draw_group, &g.sheet_group)
        {
            pass.set_pipeline(&g.draw);
            pass.set_bind_group(1, group, &[]);
            pass.set_bind_group(2, sheet_group, &[]);
            for &(_, base, len) in &self.draws {
                pass.draw(0..4, base..base + len);
            }
        }
    }

    fn needs_scene_copy(&self) -> bool {
        ((self.soft || self.haze || self.scene_collision) && !self.draws.is_empty())
            || !self.particle_shadows.is_empty()
    }

    fn stats(&self) -> FeatureStats {
        self.stats
    }

    fn describe(&self) -> serde_json::Value {
        serde_json::json!({
            "gpu_slots": self.slots(),
            "emitters": self.emitters.len(),
            "drawn_emitters": self.draws.len(),
            "debris_layers": self.debris_draws.len(),
            "update_jobs": self.updates.len(),
            "spawn_jobs": self.spawns.len(),
            "sub_event_budget": self.sub_events.min(MAX_SUB_EVENTS),
            "ribbon_vertices": self.ribbon_count,
            "skipped_emitters": self.skipped,
        })
    }
}

/// [`sheets`]' uniform: per kind, the grid, frames and flags, then pixels per frame and gain.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct GpuSheetInfo {
    kinds: [[f32; 4]; sheets::KINDS],
    cells: [[f32; 4]; sheets::KINDS],
}

/// Average lit fraction the baker's lightmaps leave over a puff; the shader divides it out so
/// sheet smoke is about as bright as the light computed for it.
const SHEET_MEAN_LIGHT: f32 = 0.4;

/// Bind the loaded sheets' maps (the renderer's shared copies, asked for every frame as its
/// cache requires) and the stand-in for the rest; rebuild the group when any map changes.
fn bind_sheets(g: &mut Gpu, sheets: &sheets::SheetHandles, world: &World, gpu: &GpuShared) {
    let images = world.get_resource::<Assets<Image>>();
    let mut maps: [Option<Arc<ImageTexture>>; sheets::KINDS * sheets::MAPS] = Default::default();
    let mut info = GpuSheetInfo::zeroed();
    for (kind, sheet) in sheets.kinds.iter().enumerate() {
        let (Some((handles, meta)), Some(images)) = (sheet, images) else {
            continue;
        };
        for (m, handle) in handles.iter().enumerate() {
            if let Some(handle) = handle {
                maps[kind * sheets::MAPS + m] =
                    gpu.image_texture_for(images, *handle, TextureUse::Linear);
            }
        }
        let [a, b, mv] = [0, 1, 2].map(|m| maps[kind * sheets::MAPS + m].as_ref());
        let (Some(a), Some(_)) = (a, b) else {
            continue;
        };
        let flags = if mv.is_some() { 2.0 } else { 1.0 };
        info.kinds[kind] = [
            meta.grid[0] as f32,
            meta.grid[1] as f32,
            meta.frames as f32,
            flags,
        ];
        info.cells[kind] = [
            a.width as f32 / meta.grid[0] as f32,
            a.height as f32 / meta.grid[1] as f32,
            1.0 / SHEET_MEAN_LIGHT,
            0.0,
        ];
    }
    let ids = std::array::from_fn(|i| maps[i].as_ref().map_or(0, |t| t.id));
    if g.sheet_group.is_some() && ids == g.sheet_bound {
        return;
    }
    gpu.queue
        .write_buffer(&g.sheet_info, 0, bytemuck::bytes_of(&info));
    let view = |i: usize| maps[i].as_ref().map_or(&g.sheet_dummy, |t| &t.view);
    let mut entries = vec![
        wgpu::BindGroupEntry {
            binding: 0,
            resource: g.sheet_info.as_entire_binding(),
        },
        wgpu::BindGroupEntry {
            binding: 1,
            resource: wgpu::BindingResource::Sampler(&gpu.linear_clamp),
        },
    ];
    for i in 0..sheets::KINDS * sheets::MAPS {
        entries.push(wgpu::BindGroupEntry {
            binding: 2 + i as u32,
            resource: wgpu::BindingResource::TextureView(view(i)),
        });
    }
    g.sheet_group = Some(gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("vfx sheets"),
        layout: &g.sheet_layout,
        entries: &entries,
    }));
    g.sheet_bound = ids;
}

impl ParticleFeature {
    fn clear_draws(&mut self) {
        self.draws.clear();
        self.sort_jobs.clear();
        self.debris_draws.clear();
        self.debris_shadows.clear();
        self.debris_shadow_rects.clear();
        self.debris_tiles = Default::default();
        self.particle_shadows.clear();
    }

    fn fill_stats(&mut self) {
        let culled = self.stats.culled;
        let debris_slots: u32 = self.debris_draws.iter().map(|d| d.1).sum();
        self.stats = FeatureStats {
            draw_calls: (self.draws.len() + self.debris_draws.len()) as u32
                + u32::from(self.ribbon_count > 0),
            instances: self.draws.iter().map(|d| d.2).sum::<u32>() + debris_slots,
            triangles: self.draws.iter().map(|d| d.2 as u64 * 2).sum::<u64>()
                + self.ribbon_count as u64 / 3
                + debris_slots as u64 * (debris::VERTICES as u64 / 3),
            culled,
        };
    }

    /// Each debris layer as one instanced draw of every slot's piece.
    fn draw_debris(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipeline: &wgpu::RenderPipeline,
        layers: &[(u32, u32)],
    ) {
        let Some(g) = &self.gpu else {
            return;
        };
        let (false, Some(group)) = (layers.is_empty(), &g.debris_group) else {
            return;
        };
        pass.set_pipeline(pipeline);
        pass.set_bind_group(1, group, &[]);
        for &(base, len) in layers {
            pass.draw(0..debris::VERTICES as u32, base..base + len);
        }
    }
}

/// An all-zero (dead) particle, for tests and tools.
pub fn dead_particle() -> GpuParticle {
    GpuParticle::zeroed()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn validate(label: &str, source: &str) {
        let code = engine_render::compose_shader(&particle_shader(source), true);
        engine_render::validate_wgsl(label, &code).unwrap();
    }

    #[test]
    fn shaders_validate() {
        validate("particles_sim", SHADER_SIM);
        validate("particles_draw", SHADER_DRAW);
        validate("ribbons", SHADER_RIBBONS);
        let debris = engine_render::compose_shader(&debris_shader(SHADER_DEBRIS), true);
        engine_render::validate_wgsl("debris", &debris).unwrap();
        // Shadow passes have their own group 0, so no frame bindings.
        let shadow = engine_render::compose_shader(&debris_shader(SHADER_DEBRIS_SHADOW), false);
        engine_render::validate_wgsl("debris_shadow", &shadow).unwrap();
        let sort = engine_render::compose_shader(&format!("{SHADER_COMMON}\n{SHADER_SORT}"), false);
        engine_render::validate_wgsl("particles_sort", &sort).unwrap();
    }

    #[test]
    fn sort_shader_matches_its_jobs() {
        assert!(SHADER_SORT.contains(&format!("const SORT_MAX: u32 = {SORT_MAX}u;")));
        assert!(SHADER_SORT.contains(&format!("array<u32, {SORT_MAX}>")));
        assert_eq!(std::mem::size_of::<GpuSortJob>(), 16);
        // Run indices fit below the 16-bit distance in a key.
        const { assert!(SORT_MAX <= 1 << 16) };
    }

    #[test]
    fn debris_shader_constants_match_the_meshes() {
        assert!(SHADER_DEBRIS_COMMON.contains(&format!(
            "const DEBRIS_VARIANTS: u32 = {}u;",
            debris::VARIANTS
        )));
        assert!(SHADER_DEBRIS_COMMON.contains(&format!(
            "const DEBRIS_VERTICES: u32 = {}u;",
            debris::VERTICES
        )));
        assert_eq!(std::mem::size_of::<debris::DebrisVertex>(), 32);
    }

    #[test]
    fn ribbon_attributes_match_the_vertex() {
        let last = RIBBON_ATTRIBUTES.last().unwrap();
        assert_eq!(last.offset + 4, std::mem::size_of::<RibbonVertex>() as u64);
        assert_eq!(RIBBON_ATTRIBUTES[2].offset, 16);
    }

    #[test]
    fn glow_keeps_its_color_at_night_and_reads_by_day() {
        use engine_render::frame::ev100_to_exposure;
        let on_screen = |ev: f32, w: f32| {
            let e = ev100_to_exposure(ev);
            20_000.0 * glow_scale(e, w) * e
        };
        // Physical: 2000x brighter on screen at dusk than at noon (11 stops).
        assert!(on_screen(4.0, 1.0) / on_screen(15.0, 1.0) > 1000.0);
        // Default: a few times brighter, so a torch blooms at night without turning white.
        let ratio = on_screen(4.0, 0.15) / on_screen(15.0, 0.15);
        assert!((2.0..5.0).contains(&ratio), "{ratio}");
        assert!((glow_scale(ev100_to_exposure(14.0), 0.15) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn big_dispatches_go_2d() {
        assert_eq!(dispatch_size(10), (10, 1));
        let (x, y) = dispatch_size(200_000);
        assert!(x * y >= 200_000 && x <= MAX_GROUPS);
    }

    #[test]
    fn shader_structs_match_rust_sizes() {
        // The WGSL Emitter has 23 vec4s, 16 colors and 4 size vec4s.
        assert!(SHADER_COMMON.contains("color: array<vec4<f32>, 16>"));
        assert!(SHADER_COMMON.contains("size_curve: array<vec4<f32>, 4>"));
        assert_eq!(std::mem::size_of::<GpuEmitter>(), 43 * 16);
        assert!(dead_particle().age >= dead_particle().life);
    }
}
