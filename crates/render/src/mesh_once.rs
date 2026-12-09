//! Meshes work out their material once a pixel ([`trial_cut::MESHES_ONCE`], a trial cut).
//!
//! The usual way draws every opaque mesh twice: the depth prepass runs the whole material
//! (textures, triplanar blends, parallax, detail, weather) for the normals and roughness, at
//! every layer it happens to draw, and the scene pass runs it again at every pixel before
//! lighting it, once for each triangle that touches the pixel's 2x2 block.
//!
//! With the cut on, the opaque meshes leave the shared prepass for a pass of their own right
//! after it ([`RenderFeature::prepass_own`]). It writes what the shared prepass writes (depth,
//! normals, roughness, motion) and stores the rest of the material beside it (mesh.wgsl
//! `fs_once`, [`FORMATS`]). The scene pass draws none of them: one triangle over the screen
//! lights each stored pixel once (mesh_once.wgsl). So the material is worked out in one pass
//! instead of two, the meshes' vertices are drawn once instead of twice, and the lighting runs
//! once a pixel.
//!
//! With the depth first ([`trial_cut::MESHES_DEPTH_FIRST`]), only the material is left to that
//! pass, drawn where the depth is equal. The depth itself is drawn in the shared prepass, at the
//! meshes' place among the features: it is then in the depth buffer before the ground's stored
//! pass and before the grass and the scenery, which used to work out and write every pixel a
//! mesh was about to cover (69% of the plaza's picture at 2560x1440, 66% of the forest's).
//! Meshes drawn as clusters (virtual geometry) go the same way.
//!
//! Impostors keep the usual way, as do extra views and debug views.
//!
//! [`trial_cut::MESHES_ONCE`]: crate::settings::trial_cut::MESHES_ONCE
//! [`trial_cut::MESHES_DEPTH_FIRST`]: crate::settings::trial_cut::MESHES_DEPTH_FIRST
//! [`RenderFeature::prepass_own`]: crate::features::RenderFeature::prepass_own

use crate::features::{GpuShared, PrepassTargets};

/// What the meshes' own prepass stores beside the shared prepass's normals and motion, in the
/// order of mesh.wgsl's `OnceOutput`: albedo and occlusion; emissive light and parallax
/// self-shadowing; the smooth normal and the side in view; metallic, subsurface, reflectance
/// and alpha; the depth drawn and the kind of surface.
pub(crate) const FORMATS: [wgpu::TextureFormat; 5] = [
    wgpu::TextureFormat::Rgba16Float,
    wgpu::TextureFormat::Rgba16Float,
    wgpu::TextureFormat::Rgba16Float,
    wgpu::TextureFormat::Rgba8Unorm,
    wgpu::TextureFormat::Rg32Float,
];

/// Bytes a pixel of the pass's seven color targets together (normals 8, motion 4, then
/// [`FORMATS`]), as wgpu counts them against `Limits::max_color_attachment_bytes_per_sample`
/// (32 unless the GPU gives more).
const BYTES: u32 = 48;

/// Whether the device can run the pass at all.
pub(crate) fn supported(gpu: &GpuShared) -> bool {
    let limits = gpu.device.limits();
    limits.max_color_attachment_bytes_per_sample >= BYTES && limits.max_color_attachments >= 7
}

/// The color targets of a mesh pipeline drawn in the pass.
pub(crate) fn color_targets(gpu: &GpuShared) -> Vec<Option<wgpu::ColorTargetState>> {
    let mut targets = gpu.prepass_targets().to_vec();
    targets.extend(FORMATS.map(|format| {
        Some(wgpu::ColorTargetState {
            format,
            blend: None,
            write_mask: wgpu::ColorWrites::ALL,
        })
    }));
    targets
}

struct Stored {
    size: (u32, u32),
    views: [wgpu::TextureView; 5],
    group: wgpu::BindGroup,
}

pub(crate) struct MeshOnce {
    layout: wgpu::BindGroupLayout,
    light: wgpu::RenderPipeline,
    stored: Option<Stored>,
    /// The meshes' pipelines for the pass, indexed like `MeshFeature::pipelines`.
    pub(crate) pipelines: Vec<Option<wgpu::RenderPipeline>>,
    /// With `trial_cut::MESHES_DEPTH_FIRST`: the pipelines that draw their depth only, into
    /// the shared prepass (over its targets, which they leave alone), and those that then draw
    /// the material in the pass of their own where the depth is equal.
    pub(crate) depth: Vec<Option<wgpu::RenderPipeline>>,
    /// The depth step of the batches without holes ([`Draws::DepthSolid`]).
    pub(crate) depth_solid: Vec<Option<wgpu::RenderPipeline>>,
    /// The depth step of the batches with holes ([`Draws::DepthHoles`]).
    pub(crate) depth_holes: Vec<Option<wgpu::RenderPipeline>>,
    pub(crate) at_depth: Vec<Option<wgpu::RenderPipeline>>,
}

/// The motion target's place among the prepass's color targets (`GpuShared::prepass_targets`),
/// where the depth step marks its instances (mesh.wgsl `slot_mark`).
const MOTION_TARGET: usize = 1;

/// The instances' marks (`trial_cut_more::MESHES_SEEN_ONLY`): a word for each instance number
/// plus one the motion target can hold (mesh.wgsl `SLOT_LIMIT`), the first the frame's switch.
pub(crate) const SEEN_BYTES: u64 = 4 * 4_194_304;

/// The pass over the picture that marks the instances the depth step left in view
/// (mesh_seen.wgsl).
pub(crate) struct SeenMarks {
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    /// The words (group 1 binding 3 of the meshes' programs).
    pub(crate) buffer: wgpu::Buffer,
}

impl SeenMarks {
    pub(crate) fn new(gpu: &GpuShared) -> Self {
        let device = &gpu.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("meshes seen"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let shader = gpu.shader("meshes seen", include_str!("shaders/mesh_seen.wgsl"), false);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("meshes seen"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("meshes seen"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("mark"),
            compilation_options: Default::default(),
            cache: None,
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("meshes seen"),
            size: SEEN_BYTES,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            layout,
            buffer,
        }
    }

    /// Before the meshes' material step: with `on`, mark the instances whose numbers the
    /// depth step left in `motion` (from a cleared slate unless `late`); without, clear the
    /// switch so that the material step draws every instance.
    pub(crate) fn encode(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        motion: &wgpu::TextureView,
        size: (u32, u32),
        on: bool,
        late: bool,
    ) {
        if !on {
            if !late {
                encoder.clear_buffer(&self.buffer, 0, Some(4));
            }
            return;
        }
        if !late {
            encoder.clear_buffer(&self.buffer, 0, None);
        }
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("meshes seen"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(motion),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.buffer.as_entire_binding(),
                },
            ],
        });
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some(if late {
                "meshes seen (late)"
            } else {
                "meshes seen"
            }),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(size.0.div_ceil(8).max(1), size.1.div_ceil(8).max(1), 1);
    }
}

/// What a pipeline of the pass draws.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Draws {
    /// Depth and material together (`fs_once`).
    Whole,
    /// Depth only, first (`fs_once_depth`; the color targets are not written).
    Depth,
    /// [`Draws::Depth`] for a material without holes (not alpha-tested): the position alone
    /// (`vs_once_depth`, `fs_once_depth_solid`), the same depth for less vertex work.
    DepthSolid,
    /// [`Draws::Depth`] for an alpha-tested material: what finds its holes, without last
    /// frame's place or the motion (`vs_once_depth_holes`, `fs_once_depth`).
    DepthHoles,
    /// The material where the depth drawn first is equal, tested before the program
    /// (`fs_once_early`).
    AtDepth,
}

impl Draws {
    pub(crate) fn fragment(self) -> &'static str {
        match self {
            Draws::Whole => "fs_once",
            Draws::Depth | Draws::DepthHoles => "fs_once_depth",
            Draws::DepthSolid => "fs_once_depth_solid",
            Draws::AtDepth => "fs_once_early",
        }
    }

    /// Its vertex program (mesh.wgsl).
    pub(crate) fn vertex(self) -> &'static str {
        match self {
            Draws::DepthSolid => "vs_once_depth",
            Draws::DepthHoles => "vs_once_depth_holes",
            // (Draws every instance unless `trial_cut_more::MESHES_SEEN_ONLY` marked them.)
            Draws::AtDepth => "vs_once_seen",
            Draws::Whole | Draws::Depth => "vs_once",
        }
    }

    /// Whether it draws the depth step (no color written but the instance's mark,
    /// `slot_mark`, into the motion target).
    pub(crate) fn depth_only(self) -> bool {
        matches!(self, Draws::Depth | Draws::DepthSolid | Draws::DepthHoles)
    }

    /// The pass's color targets as a pipeline of this kind writes them.
    pub(crate) fn targets(
        self,
        targets: &[Option<wgpu::ColorTargetState>],
    ) -> Vec<Option<wgpu::ColorTargetState>> {
        let mut targets = targets.to_vec();
        if self.depth_only() {
            for (i, t) in targets.iter_mut().enumerate() {
                if let Some(t) = t
                    && i != MOTION_TARGET
                {
                    t.write_mask = wgpu::ColorWrites::empty();
                }
            }
        }
        targets
    }

    /// Its depth state: `write` is the prepass's (test and write), `equal` the opaque scene
    /// pass's (equal, nothing written).
    pub(crate) fn depth(
        self,
        write: &wgpu::DepthStencilState,
        equal: &wgpu::DepthStencilState,
    ) -> wgpu::DepthStencilState {
        if self == Draws::AtDepth {
            equal.clone()
        } else {
            write.clone()
        }
    }
}

impl MeshOnce {
    pub(crate) fn new(gpu: &GpuShared, variants: usize) -> Self {
        let device = &gpu.device;
        let entries: Vec<_> = (0..FORMATS.len() as u32)
            .map(|binding| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            })
            .collect();
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("meshes once"),
            entries: &entries,
        });
        let shader = gpu.shader("mesh once", include_str!("shaders/mesh_once.wgsl"), true);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("meshes once"),
            bind_group_layouts: &[Some(&gpu.frame_layout), Some(&layout)],
            immediate_size: 0,
        });
        let light = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("meshes lit once"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_once_light"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            // The shader gives each pixel the prepass's depth: equal to the scene's depth
            // unless something has been drawn in front since.
            depth_stencil: Some(wgpu::DepthStencilState {
                depth_compare: Some(wgpu::CompareFunction::Equal),
                ..gpu.depth_state(false)
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_once_light"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: gpu.formats.hdr,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            layout,
            light,
            stored: None,
            pipelines: (0..variants).map(|_| None).collect(),
            depth: (0..variants).map(|_| None).collect(),
            depth_solid: (0..variants).map(|_| None).collect(),
            depth_holes: (0..variants).map(|_| None).collect(),
            at_depth: (0..variants).map(|_| None).collect(),
        }
    }

    /// Bytes of video memory the stored material takes now.
    pub(crate) fn bytes(&self) -> u64 {
        self.stored
            .as_ref()
            .map_or(0, |s| u64::from(s.size.0) * u64::from(s.size.1) * 36)
    }

    fn stored(&mut self, device: &wgpu::Device, size: (u32, u32)) -> &Stored {
        if self.stored.as_ref().is_none_or(|s| s.size != size) {
            let views = FORMATS.map(|format| {
                device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some("meshes once"),
                        size: wgpu::Extent3d {
                            width: size.0.max(1),
                            height: size.1.max(1),
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                            | wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    })
                    .create_view(&Default::default())
            });
            let entries: Vec<_> = views
                .iter()
                .enumerate()
                .map(|(i, view)| wgpu::BindGroupEntry {
                    binding: i as u32,
                    resource: wgpu::BindingResource::TextureView(view),
                })
                .collect();
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("meshes once"),
                layout: &self.layout,
                entries: &entries,
            });
            self.stored = Some(Stored { size, views, group });
        }
        self.stored.as_ref().expect("made above")
    }

    /// The meshes' own prepass over the shared prepass's targets (kept) and the stored
    /// material (cleared, or kept when `late`), with the prepass's group 0 bound.
    pub(crate) fn pass<'e>(
        &mut self,
        device: &wgpu::Device,
        encoder: &'e mut wgpu::CommandEncoder,
        shared: &PrepassTargets,
        late: bool,
    ) -> wgpu::RenderPass<'e> {
        let stored = self.stored(device, shared.size);
        let keep = wgpu::Operations {
            load: wgpu::LoadOp::Load,
            store: wgpu::StoreOp::Store,
        };
        let own = wgpu::Operations {
            load: if late {
                wgpu::LoadOp::Load
            } else {
                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
            },
            store: wgpu::StoreOp::Store,
        };
        let mut colors: Vec<Option<wgpu::RenderPassColorAttachment>> = Vec::with_capacity(7);
        for view in [shared.normal, shared.motion] {
            colors.push(Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: keep,
            }));
        }
        for view in &stored.views {
            colors.push(Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: own,
            }));
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(if late {
                "prepass: meshes once (late)"
            } else {
                "prepass: meshes once"
            }),
            color_attachments: &colors,
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: shared.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_bind_group(0, shared.group, &[]);
        pass
    }

    /// In the scene pass (frame group bound): light every stored pixel. Leaves its own group
    /// bound at 1.
    pub(crate) fn light(&self, pass: &mut wgpu::RenderPass<'_>) {
        let Some(stored) = &self.stored else {
            return;
        };
        pass.set_pipeline(&self.light);
        pass.set_bind_group(1, &stored.group, &[]);
        pass.draw(0..3, 0..1);
    }
}
