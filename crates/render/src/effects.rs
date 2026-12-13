//! Screen-space effects built on the depth prepass: ground-truth ambient occlusion (GTAO),
//! screen-space reflections (SSR), screen-space global illumination (SSGI) and temporal
//! anti-aliasing (TAA).
//!
//! ```text
//! prepass (depth, normals, motion) → copy depth → GTAO → edge-aware blur → mip chain of the
//! previous frame's image → SSR (traces the prepass depth, gathers from the previous frame's
//! image and its mips) → SSGI trace (same inputs) → temporal blend
//! → blur → [scene shading reads the AO, SSR and GI] … transparent → TAA resolve into the
//! history → copy back to the HDR target (without TAA, the HDR image is copied into the history
//! for next frame's reflections and bounce light)
//! ```

use bytemuck::{Pod, Zeroable};
use engine_core::prelude::*;

use crate::features::GpuShared;
use crate::renderer::{fullscreen_pass, fullscreen_pipeline, layout_entry};
use crate::targets::{Targets, Tex};

/// Jitter sequence length (Halton 2, 3).
pub const JITTER_SAMPLES: u64 = 8;
/// Smallest weight of the current frame once the history has converged.
const TAA_MIN_ALPHA: f32 = 0.1;

/// Profiler rows (`crate::perf`) for bounce light's passes after the trace, in `encode_gi`'s
/// order (trace, temporal, near blur, wide blur, and on half-size targets the spread): the
/// trace stays under the "bounce light" row the renderer starts.
const GI_ROWS: [Option<&str>; 5] = [
    None,
    Some("bounce light: temporal"),
    Some("bounce light: blur near"),
    Some("bounce light: blur"),
    Some("bounce light: spread"),
];
/// Levels of the blurred previous-frame chain for glossy reflections (half resolution and down).
const SSR_CHAIN_LEVELS: u32 = 6;

/// Sub-pixel jitter (pixels, in −0.5..0.5) for frame `index`: the Halton (2, 3) sequence.
pub fn jitter(index: u64) -> Vec2 {
    jitter_upscaled(index, 1.0)
}

/// Jitter sequence length when temporal anti-aliasing upscales by `ratio` (output pixels per
/// scene pixel, per axis): each output pixel should see about as many samples as at native
/// resolution, so the sequence grows with the area ratio (AMD FSR 2: 8 · ratio²), to a power of
/// two for the Sobol sequence.
pub fn jitter_samples(ratio: f32) -> u64 {
    if ratio <= 1.0 {
        return JITTER_SAMPLES;
    }
    ((JITTER_SAMPLES as f32 * ratio * ratio).ceil() as u64)
        .next_power_of_two()
        .clamp(JITTER_SAMPLES, 64)
}

/// [`jitter`] for a scene upscaled by `ratio` (scene pixels). Upscaling uses the first two
/// dimensions of the Sobol sequence: over each power-of-two run they put the same number of
/// samples in every half, quarter, … of the pixel in both directions at once, so the output
/// pixels inside one scene pixel each gather an even spread of samples. (Halton (2, 3) favors
/// different horizontal offsets in the top and bottom halves, which leaves every other output
/// row of thin vertical detail shifted.)
pub fn jitter_upscaled(index: u64, ratio: f32) -> Vec2 {
    let n = jitter_samples(ratio);
    let i = index % n;
    if ratio <= 1.0 {
        return Vec2::new(halton(i + 1, 2) - 0.5, halton(i + 1, 3) - 0.5);
    }
    let i = i as u32;
    let half_cell = 0.5 / n as f32;
    let unit = |bits: u32| (bits as f64 / 4_294_967_296.0) as f32 + half_cell - 0.5;
    Vec2::new(unit(i.reverse_bits()), unit(sobol_second(i)))
}

/// The second dimension of the Sobol sequence, as a 32-bit fraction.
fn sobol_second(mut i: u32) -> u32 {
    let mut v = 1u32 << 31;
    let mut r = 0;
    while i != 0 {
        if i & 1 != 0 {
            r ^= v;
        }
        i >>= 1;
        v ^= v >> 1;
    }
    r
}

/// Element `i` of the Halton low-discrepancy sequence in `base` (0..1).
pub(crate) fn halton(mut i: u64, base: u64) -> f32 {
    let mut f = 1.0f32;
    let mut r = 0.0f32;
    while i > 0 {
        f /= base as f32;
        r += f * (i % base) as f32;
        i /= base;
    }
    r
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct TaaUniform {
    params: [f32; 4],
}

/// GPU resources of the screen-space effects. Bind groups follow the targets (rebuilt on
/// resize).
pub struct ScreenEffects {
    ao_layout: wgpu::BindGroupLayout,
    gtao: wgpu::RenderPipeline,
    blur: wgpu::RenderPipeline,
    gtao_group: wgpu::BindGroup,
    blur_group: wgpu::BindGroup,
    /// The screen light pass (screen_light.wgsl).
    light: wgpu::RenderPipeline,
    /// Its group 1 where the sun's trace is not joined (an extra view, a frame without the
    /// trace): 1x1 stand-ins and a join that is off (`sun_join_layout`).
    no_sun_join: wgpu::BindGroup,
    /// Sorts the lamps into the screen's tiles (lamp_tiles.wgsl).
    lamp_tiles: wgpu::RenderPipeline,
    ssr_layout: wgpu::BindGroupLayout,
    ssr: wgpu::RenderPipeline,
    /// SSR input groups, indexed by the history written this frame (they read the other one).
    ssr_groups: [wgpu::BindGroup; 2],
    /// Downsampling into the blurred mip chain glossy reflections gather from.
    chain_layout: wgpu::BindGroupLayout,
    chain_pipeline: wgpu::RenderPipeline,
    chain: ReflectionChain,
    /// Every pixel's reflection (`trial_cut_more::RAY_REFLECTIONS`): the chain's first level
    /// from its trace, the levels below it with the share that met something, and the resolve
    /// into `targets.ssr` (ssr_chain.wgsl `fs_chain_raw`, `fs_chain_cover`; ssr.wgsl
    /// `fs_reflect_resolve`). The chain is the picture's: a frame fills it one way or the other.
    chain_raw: wgpu::RenderPipeline,
    chain_cover: wgpu::RenderPipeline,
    /// The chain's key (ssr_chain.wgsl `fs_key_raw`, `fs_key_cover`): the surface under each
    /// of its texels, which tells the resolve whether a texel's average comes from a tap's
    /// surface. Made the first time it is drawn (dropped with the targets).
    key_layout: wgpu::BindGroupLayout,
    key_raw: wgpu::RenderPipeline,
    key_cover: wgpu::RenderPipeline,
    key: Option<ChainKey>,
    /// The resolve's inputs: `ssr_layout`'s and the key (binding 6).
    resolve_layout: wgpu::BindGroupLayout,
    reflect_resolve: wgpu::RenderPipeline,
    gi_layout: wgpu::BindGroupLayout,
    gi_trace: wgpu::RenderPipeline,
    gi_temporal: wgpu::RenderPipeline,
    gi_blur_near: wgpu::RenderPipeline,
    gi_blur: wgpu::RenderPipeline,
    /// The blurs' output (`GiGroups::out`), for …
    gi_out_layout: wgpu::BindGroupLayout,
    /// … the blurs over tiles (`trial_cut_more::SCREEN_BLUR_TILES`): near, wide.
    gi_blur_tiles: [wgpu::ComputePipeline; 2],
    /// The half-size way's pipelines (`trial_cut::BOUNCE_HALF`): trace, temporal, near blur,
    /// wide blur, and the spread back to every pixel.
    gi_half_pipelines: [wgpu::RenderPipeline; 5],
    /// Its targets and groups, made the first frame it is on at this size.
    gi_half: Option<GiHalf>,
    /// Whether the last bounce light was made the half-size way (the histories are apart).
    gi_was_half: bool,
    /// GI groups: trace (indexed like `ssr_groups`), temporal and blur (indexed by the GI
    /// history written this frame).
    gi_groups: GiGroups,
    /// GI history slot written this frame.
    gi_current: usize,
    /// Whether the GI history holds last frame's bounce light. False after a frame without it
    /// (a camera cut, GI off), when the history still holds an older view's.
    gi_history_ready: bool,
    taa_layout: wgpu::BindGroupLayout,
    taa: wgpu::RenderPipeline,
    taa_params: wgpu::Buffer,
    /// TAA input groups, indexed by the history written this frame.
    taa_groups: [wgpu::BindGroup; 2],
    /// The reactive mask: where the transparent phase drew something thin (taa_reactive.wgsl).
    reactive_layout: wgpu::BindGroupLayout,
    reactive: wgpu::RenderPipeline,
    reactive_group: wgpu::BindGroup,
    /// History slot written this frame.
    current: usize,
    /// Frames blended into the history since the last reset.
    accumulated: u32,
    /// Whether the history holds a previous frame of the same size.
    history_ready: bool,
}

impl ScreenEffects {
    pub fn new(shared: &GpuShared, targets: &Targets) -> Self {
        use wgpu::ShaderStages as S;
        let device = &shared.device;
        let float_tex = |binding| {
            layout_entry(
                binding,
                S::FRAGMENT,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            )
        };
        let depth_tex = |binding| {
            layout_entry(
                binding,
                S::FRAGMENT,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            )
        };
        let ao_layout = shared.bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ambient occlusion inputs"),
            entries: &[float_tex(0), float_tex(1), depth_tex(2)],
        });
        let ssr_layout = shared.bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("screen-space reflection inputs"),
            entries: &[
                float_tex(0),
                depth_tex(1),
                float_tex(2),
                float_tex(3),
                float_tex(4),
                float_tex(5),
            ],
        });
        let chain_layout = shared.bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("reflection chain input"),
            entries: &[
                float_tex(0),
                layout_entry(
                    1,
                    S::FRAGMENT,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
            ],
        });
        let key_layout = shared.bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ray reflection chain key input"),
            entries: &[depth_tex(2), float_tex(3)],
        });
        let resolve_layout = shared.bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ray reflections resolve inputs"),
            entries: &[
                float_tex(0),
                depth_tex(1),
                float_tex(2),
                float_tex(3),
                float_tex(4),
                float_tex(5),
                float_tex(6),
            ],
        });
        // Fragment and compute: the blurs over tiles are compute passes.
        let gi_entry = |binding, sample_type| {
            layout_entry(
                binding,
                S::FRAGMENT | S::COMPUTE,
                wgpu::BindingType::Texture {
                    sample_type,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            )
        };
        let float = wgpu::TextureSampleType::Float { filterable: true };
        let gi_layout = shared.bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("screen-space gi inputs"),
            entries: &[
                gi_entry(0, float),
                gi_entry(1, wgpu::TextureSampleType::Depth),
                gi_entry(2, float),
                gi_entry(3, float),
                gi_entry(4, float),
                gi_entry(5, float),
            ],
        });
        let gi_out_layout = shared.bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("screen-space gi blur output"),
            entries: &[layout_entry(
                0,
                S::COMPUTE,
                wgpu::BindingType::StorageTexture {
                    access: wgpu::StorageTextureAccess::WriteOnly,
                    format: shared.formats.hdr,
                    view_dimension: wgpu::TextureViewDimension::D2,
                },
            )],
        });
        let taa_layout = shared.bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("taa inputs"),
            entries: &[
                float_tex(0),
                float_tex(1),
                float_tex(2),
                depth_tex(3),
                layout_entry(
                    4,
                    S::FRAGMENT,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                float_tex(5),
            ],
        });
        let reactive_layout = shared.bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("taa reactive inputs"),
            entries: &[float_tex(0), float_tex(1)],
        });
        let gtao_module = shared.shader("gtao", include_str!("shaders/gtao.wgsl"), true);
        let taa_module = shared.shader("taa", include_str!("shaders/taa.wgsl"), true);
        let ao_layouts = [&shared.frame_layout, &ao_layout];
        let gtao = fullscreen_pipeline(
            shared,
            "gtao",
            &gtao_module,
            "vs_ao",
            "fs_gtao",
            &ao_layouts,
            shared.formats.ao,
            None,
        );
        let blur = fullscreen_pipeline(
            shared,
            "gtao blur",
            &gtao_module,
            "vs_ao",
            "fs_blur",
            &ao_layouts,
            shared.formats.ao,
            None,
        );
        let join_layout = sun_join_layout(shared);
        let light = light_pipeline(shared, &join_layout);
        let no_sun_join = no_sun_join_group(shared, &join_layout);
        let lamp_tiles = lamp_tiles_pipeline(shared);
        let ssr_module = shared.shader("ssr", include_str!("shaders/ssr.wgsl"), true);
        let ssr = fullscreen_pipeline(
            shared,
            "screen-space reflections",
            &ssr_module,
            "vs_ssr",
            "fs_ssr",
            &[&shared.frame_layout, &ssr_layout],
            shared.formats.hdr,
            None,
        );
        let chain_module =
            shared.shader("ssr_chain", include_str!("shaders/ssr_chain.wgsl"), false);
        let chain_pipeline = fullscreen_pipeline(
            shared,
            "reflection chain",
            &chain_module,
            "vs_chain",
            "fs_chain",
            &[&chain_layout],
            shared.formats.hdr,
            None,
        );
        let chain_raw = fullscreen_pipeline(
            shared,
            "ray reflection chain",
            &chain_module,
            "vs_chain",
            "fs_chain_raw",
            &[&chain_layout],
            shared.formats.hdr,
            None,
        );
        let chain_cover = fullscreen_pipeline(
            shared,
            "ray reflection chain level",
            &chain_module,
            "vs_chain",
            "fs_chain_cover",
            &[&chain_layout],
            shared.formats.hdr,
            None,
        );
        let key_raw = fullscreen_pipeline(
            shared,
            "ray reflection chain key",
            &chain_module,
            "vs_chain",
            "fs_key_raw",
            &[&key_layout],
            CHAIN_KEY_FORMAT,
            None,
        );
        let key_cover = fullscreen_pipeline(
            shared,
            "ray reflection chain key level",
            &chain_module,
            "vs_chain",
            "fs_key_cover",
            &[&chain_layout],
            CHAIN_KEY_FORMAT,
            None,
        );
        let reflect_resolve = fullscreen_pipeline(
            shared,
            "ray reflections resolve",
            &ssr_module,
            "vs_ssr",
            "fs_reflect_resolve",
            &[&shared.frame_layout, &resolve_layout],
            shared.formats.hdr,
            None,
        );
        let gi_module = shared.shader("ssgi", include_str!("shaders/ssgi.wgsl"), true);
        let gi_pipeline = |label, entry| {
            fullscreen_pipeline(
                shared,
                label,
                &gi_module,
                "vs_gi",
                entry,
                &[&shared.frame_layout, &gi_layout],
                shared.formats.hdr,
                None,
            )
        };
        let gi_trace = gi_pipeline("screen-space gi trace", "fs_trace");
        let gi_temporal = gi_pipeline("screen-space gi temporal", "fs_temporal");
        let gi_blur_near = gi_pipeline("screen-space gi blur near", "fs_blur_near");
        let gi_blur = gi_pipeline("screen-space gi blur", "fs_blur");
        let gi_blur_tiles = ["cs_blur_near", "cs_blur"].map(|entry| {
            let layout = shared.pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("screen-space gi blur tiles"),
                bind_group_layouts: &[
                    Some(&shared.frame_layout),
                    Some(&gi_layout),
                    Some(&gi_out_layout),
                ],
                immediate_size: 0,
            });
            shared.compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&layout),
                module: &gi_module,
                entry_point: Some(entry),
                // Every texel of the tile is written before any is read.
                compilation_options: wgpu::PipelineCompilationOptions {
                    zero_initialize_workgroup_memory: false,
                    ..Default::default()
                },
                cache: None,
            })
        });
        let gi_half_pipelines = [
            gi_pipeline("screen-space gi trace, half", "fs_trace_half"),
            gi_pipeline("screen-space gi temporal, half", "fs_temporal_half"),
            gi_pipeline("screen-space gi blur near, half", "fs_blur_near_half"),
            gi_pipeline("screen-space gi blur, half", "fs_blur_half"),
            gi_pipeline("screen-space gi spread", "fs_spread"),
        ];
        let taa = fullscreen_pipeline(
            shared,
            "taa resolve",
            &taa_module,
            "vs_taa",
            "fs_taa",
            &[&shared.frame_layout, &taa_layout],
            shared.formats.hdr,
            None,
        );
        let reactive_module = shared.shader(
            "taa_reactive",
            include_str!("shaders/taa_reactive.wgsl"),
            false,
        );
        let reactive = fullscreen_pipeline(
            shared,
            "taa reactive mask",
            &reactive_module,
            "vs_reactive",
            "fs_reactive",
            &[&reactive_layout],
            shared.formats.ao,
            None,
        );
        let taa_params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("taa params"),
            size: std::mem::size_of::<TaaUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (gtao_group, blur_group, taa_groups) =
            Self::groups(shared, targets, &ao_layout, &taa_layout, &taa_params);
        let chain = ReflectionChain::new(shared, targets, &chain_layout);
        let ssr_groups = Self::ssr_groups(shared, targets, &ssr_layout, &chain.view);
        let gi_groups = GiGroups::new(shared, targets, &gi_layout, &gi_out_layout);
        let reactive_group = Self::reactive_group(shared, targets, &reactive_layout);
        Self {
            ao_layout,
            gtao,
            blur,
            gtao_group,
            blur_group,
            light,
            no_sun_join,
            lamp_tiles,
            ssr_layout,
            ssr,
            ssr_groups,
            chain_layout,
            chain_pipeline,
            chain,
            chain_raw,
            chain_cover,
            key_layout,
            key_raw,
            key_cover,
            key: None,
            resolve_layout,
            reflect_resolve,
            gi_layout,
            gi_trace,
            gi_temporal,
            gi_blur_near,
            gi_blur,
            gi_out_layout,
            gi_blur_tiles,
            gi_half_pipelines,
            gi_half: None,
            gi_was_half: false,
            gi_groups,
            gi_current: 0,
            gi_history_ready: false,
            taa_layout,
            taa,
            taa_params,
            taa_groups,
            reactive_layout,
            reactive,
            reactive_group,
            current: 0,
            accumulated: 0,
            history_ready: false,
        }
    }

    fn reactive_group(
        shared: &GpuShared,
        t: &Targets,
        layout: &wgpu::BindGroupLayout,
    ) -> wgpu::BindGroup {
        shared.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("taa reactive inputs"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&t.hdr.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&t.color_copy.view),
                },
            ],
        })
    }

    #[allow(clippy::type_complexity)]
    fn groups(
        shared: &GpuShared,
        t: &Targets,
        ao_layout: &wgpu::BindGroupLayout,
        taa_layout: &wgpu::BindGroupLayout,
        taa_params: &wgpu::Buffer,
    ) -> (wgpu::BindGroup, wgpu::BindGroup, [wgpu::BindGroup; 2]) {
        let device = &shared.device;
        fn view(v: &wgpu::TextureView) -> wgpu::BindingResource<'_> {
            wgpu::BindingResource::TextureView(v)
        }
        let ao_group = |label: &str, input: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: ao_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: view(input),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: view(&t.prepass_normal.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: view(&t.prepass_depth.view),
                    },
                ],
            })
        };
        // The main pass doesn't read binding 0; any float texture that isn't its target will do.
        let gtao_group = ao_group("gtao inputs", &t.ao.view);
        let blur_group = ao_group("gtao blur inputs", &t.ao_raw.view);
        let taa_groups = [0, 1].map(|current| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("taa inputs"),
                layout: taa_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: view(&t.hdr.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: view(&t.history[1 - current].view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: view(&t.motion.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: view(&t.depth.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: taa_params.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: view(&t.reactive.view),
                    },
                ],
            })
        });
        (gtao_group, blur_group, taa_groups)
    }

    fn ssr_groups(
        shared: &GpuShared,
        t: &Targets,
        layout: &wgpu::BindGroupLayout,
        chain: &wgpu::TextureView,
    ) -> [wgpu::BindGroup; 2] {
        fn view(v: &wgpu::TextureView) -> wgpu::BindingResource<'_> {
            wgpu::BindingResource::TextureView(v)
        }
        [0, 1].map(|current| {
            shared.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("screen-space reflection inputs"),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: view(&t.prepass_normal.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: view(&t.prepass_depth.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: view(&t.motion.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: view(&t.history[1 - current].view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: view(chain),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: view(&t.world_reflection.view),
                    },
                ],
            })
        })
    }

    /// The targets were recreated: rebuild bind groups and drop the history.
    pub fn resize(&mut self, shared: &GpuShared, targets: &Targets) {
        let (gtao_group, blur_group, taa_groups) = Self::groups(
            shared,
            targets,
            &self.ao_layout,
            &self.taa_layout,
            &self.taa_params,
        );
        self.gtao_group = gtao_group;
        self.blur_group = blur_group;
        self.taa_groups = taa_groups;
        self.reactive_group = Self::reactive_group(shared, targets, &self.reactive_layout);
        self.chain = ReflectionChain::new(shared, targets, &self.chain_layout);
        self.key = None;
        self.ssr_groups = Self::ssr_groups(shared, targets, &self.ssr_layout, &self.chain.view);
        self.gi_groups = GiGroups::new(shared, targets, &self.gi_layout, &self.gi_out_layout);
        self.gi_half = None;
        self.history_ready = false;
        self.gi_history_ready = false;
        self.accumulated = 0;
    }

    /// A frame without every pixel's reflection: the chain's key goes with them (9.8 MB at
    /// 2560x1440), made again by the first frame that has them.
    pub fn drop_reflect_key(&mut self) {
        self.key = None;
    }

    /// Forget the history (camera cut, anti-aliasing turned off).
    pub fn reset_history(&mut self) {
        self.history_ready = false;
        self.gi_history_ready = false;
        self.accumulated = 0;
    }

    /// Note a frame rendered without bounce light: the GI history now lags behind, so the next
    /// `encode_gi` starts it over.
    pub fn skip_gi(&mut self) {
        self.gi_history_ready = false;
    }

    /// Record ambient occlusion: GTAO into `ao_raw`, blurred into `ao`. `prepass_group` is the
    /// frame group whose screen-space maps are stand-ins (the passes write the real ones).
    /// `mark` starts a profiler row (`crate::perf`) before the blur.
    pub fn encode_ao(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        prepass_group: &wgpu::BindGroup,
        mark: &mut dyn FnMut(&mut wgpu::CommandEncoder, &'static str),
    ) {
        {
            let mut pass = fullscreen_pass(encoder, "gtao", &targets.ao_raw.view, true);
            pass.set_pipeline(&self.gtao);
            pass.set_bind_group(0, prepass_group, &[]);
            pass.set_bind_group(1, &self.gtao_group, &[]);
            pass.draw(0..3, 0..1);
        }
        mark(encoder, "ambient occlusion: blur");
        let mut pass = fullscreen_pass(encoder, "gtao blur", &targets.ao.view, true);
        pass.set_pipeline(&self.blur);
        pass.set_bind_group(0, prepass_group, &[]);
        pass.set_bind_group(1, &self.blur_group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// Record the screen light maps (`Targets::light_a`, `light_b`, `light_gi`) from the
    /// prepass. `light_group` is the frame group with the prepass's depth and normals bound and
    /// stand-ins for the maps drawn after it.
    /// The screen light pass. `sun_join`: its group 1 with the sun's trace of this frame
    /// (ray_scene/sun.rs `SunTrace::join_group`; `None`: not joined).
    pub fn encode_light(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        light_group: &wgpu::BindGroup,
        sun_join: Option<&wgpu::BindGroup>,
    ) {
        let attachment = |view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("screen light"),
            color_attachments: &[
                attachment(&targets.light_a.view),
                attachment(&targets.light_b.view),
                attachment(&targets.light_gi.view),
                attachment(&targets.light_fog.view),
                attachment(&targets.light_fog_through.view),
            ],
            ..Default::default()
        });
        pass.set_pipeline(&self.light);
        pass.set_bind_group(0, light_group, &[]);
        pass.set_bind_group(1, sun_join.unwrap_or(&self.no_sun_join), &[]);
        pass.draw(0..3, 0..1);
    }

    /// Sort the lamps into the screen's tiles (lamp_tiles.wgsl) from the prepass's depth: a
    /// bit per lamp in `targets.lamp_tiles`. `light_group` as for `encode_light`.
    pub fn encode_lamp_tiles(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        light_group: &wgpu::BindGroup,
    ) {
        let layers = [0, 1].map(|i| targets.lamp_tiles.layer_view(i));
        let attachment = |view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("lamp tiles"),
            color_attachments: &[attachment(&layers[0]), attachment(&layers[1])],
            ..Default::default()
        });
        pass.set_pipeline(&self.lamp_tiles);
        pass.set_bind_group(0, light_group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// Whether the history holds the previous frame's image (for screen-space reflections).
    pub fn has_previous(&self) -> bool {
        self.history_ready
    }

    /// Last frame's finished picture (what `has_previous` says is there; another texture of
    /// the history before), pre-exposed by the frame's `reflections.y`. Until this frame's
    /// anti-aliasing or [`keep_frame`](Self::keep_frame).
    pub fn previous_picture<'t>(&self, targets: &'t Targets) -> &'t crate::targets::Tex {
        &targets.history[1 - self.current]
    }

    /// Record screen-space reflections into `targets.ssr` from the prepass and the previous
    /// frame's image (`has_previous` must be true), after blurring that image into a mip chain
    /// for glossy reflections. `prepass_group` as for `encode_ao`.
    pub fn encode_ssr(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        prepass_group: &wgpu::BindGroup,
    ) {
        for (level, target) in self.chain.levels.iter().enumerate() {
            let group = match level {
                0 => &self.chain.first[self.current],
                _ => &self.chain.rest[level - 1],
            };
            let mut pass = fullscreen_pass(encoder, "reflection chain", target, true);
            pass.set_pipeline(&self.chain_pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
        let mut pass =
            fullscreen_pass(encoder, "screen-space reflections", &targets.ssr.view, true);
        pass.set_pipeline(&self.ssr);
        pass.set_bind_group(0, prepass_group, &[]);
        pass.set_bind_group(1, &self.ssr_groups[self.current], &[]);
        pass.draw(0..3, 0..1);
    }

    /// Record every pixel's reflection (`trial_cut_more::RAY_REFLECTIONS`) into `targets.ssr`,
    /// in place of [`encode_ssr`](Self::encode_ssr): the reflection chain built over `raw`
    /// (probe_gi ray_reflect.wgsl's trace, the view's size: radiance, distance to the hit)
    /// with the share that met something, and its key (the surface under each texel), then
    /// each pixel's reflection blurred over its lobe from the trace and the chain (ssr.wgsl
    /// `fs_reflect_resolve`). `prepass_group` as for `encode_ao`.
    pub fn encode_reflect_resolve(
        &mut self,
        shared: &GpuShared,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        prepass_group: &wgpu::BindGroup,
        raw: &wgpu::TextureView,
    ) {
        let first = shared.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ray reflection chain input"),
            layout: &self.chain_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(raw),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&shared.linear_clamp),
                },
            ],
        });
        for (level, target) in self.chain.levels.iter().enumerate() {
            let (pipeline, group) = match level {
                0 => (&self.chain_raw, &first),
                _ => (&self.chain_cover, &self.chain.rest[level - 1]),
            };
            let mut pass = fullscreen_pass(encoder, "ray reflection chain", target, true);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
        let key = self.key.get_or_insert_with(|| {
            ChainKey::new(
                shared,
                targets,
                self.chain.levels.len() as u32,
                &self.key_layout,
                &self.chain_layout,
            )
        });
        for (level, target) in key.levels.iter().enumerate() {
            let (pipeline, group) = match level {
                0 => (&self.key_raw, &key.first),
                _ => (&self.key_cover, &key.rest[level - 1]),
            };
            let mut pass = fullscreen_pass(encoder, "ray reflection chain key", target, true);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
        fn view(binding: u32, view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
            wgpu::BindGroupEntry {
                binding,
                resource: wgpu::BindingResource::TextureView(view),
            }
        }
        // (The picture at 3 is read by `fs_ssr` alone.)
        let inputs = shared.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ray reflection resolve inputs"),
            layout: &self.resolve_layout,
            entries: &[
                view(0, &targets.prepass_normal.view),
                view(1, &targets.prepass_depth.view),
                view(2, &targets.motion.view),
                view(3, &targets.history[1 - self.current].view),
                view(4, &self.chain.view),
                view(5, raw),
                view(6, &key.view),
            ],
        });
        let mut pass = fullscreen_pass(encoder, "ray reflections resolve", &targets.ssr.view, true);
        pass.set_pipeline(&self.reflect_resolve);
        pass.set_bind_group(0, prepass_group, &[]);
        pass.set_bind_group(1, &inputs, &[]);
        pass.draw(0..3, 0..1);
    }

    /// Record screen-space global illumination into `targets.gi`: trace from the prepass into
    /// the previous frame's image, blend with the GI history, blur. Same requirements as
    /// `encode_ssr`. `half`: on half-size targets, spread to every pixel at the end
    /// (`trial_cut::BOUNCE_HALF`). `mark` starts a profiler row (`crate::perf`) before each
    /// pass after the trace.
    #[allow(clippy::too_many_arguments)]
    pub fn encode_gi(
        &mut self,
        shared: &GpuShared,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        prepass_group: &wgpu::BindGroup,
        half: bool,
        tiles: bool,
        mark: &mut dyn FnMut(&mut wgpu::CommandEncoder, &'static str),
    ) {
        if half != self.gi_was_half {
            self.gi_was_half = half;
            self.gi_history_ready = false;
        }
        if half {
            self.encode_gi_half(shared, encoder, targets, prepass_group, mark);
            return;
        }
        // (Its targets are for the frames it is on.)
        self.gi_half = None;
        let g = self.gi_current;
        if !self.gi_history_ready {
            // The history read this frame is from before a frame without bounce light, such as
            // the view before a camera cut; where its depths happen to match it would ghost in
            // (a daylit tree over a dark cave). Depth 0 in alpha disables the blend.
            fullscreen_pass(
                encoder,
                "screen-space gi history reset",
                &targets.gi_history[1 - g].view,
                true,
            );
        }
        let passes = [
            (
                "screen-space gi trace",
                &self.gi_trace,
                &self.gi_groups.trace[self.current],
                &targets.gi_raw.view,
            ),
            (
                "screen-space gi temporal",
                &self.gi_temporal,
                &self.gi_groups.temporal[g],
                &targets.gi_history[g].view,
            ),
            // The trace's target is free again: the near blur goes there, and the wide blur
            // reads it through the temporal pass's inputs.
            (
                "screen-space gi blur near",
                &self.gi_blur_near,
                &self.gi_groups.blur[g],
                &targets.gi_raw.view,
            ),
            (
                "screen-space gi blur",
                &self.gi_blur,
                &self.gi_groups.temporal[g],
                &targets.gi.view,
            ),
        ];
        for (i, (label, pipeline, group, out)) in passes.into_iter().enumerate() {
            if let Some(row) = GI_ROWS.get(i).copied().flatten() {
                mark(encoder, row);
            }
            // The blurs (passes 2 and 3) over tiles: workgroups of 16x16 pixels (near) and
            // 8x8 (wide, its taps 3 apart), as in ssgi.wgsl.
            if tiles && i >= 2 {
                let blur = i - 2;
                let side = [16, 8][blur];
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some(label),
                    timestamp_writes: None,
                });
                pass.set_pipeline(&self.gi_blur_tiles[blur]);
                pass.set_bind_group(0, prepass_group, &[]);
                pass.set_bind_group(1, group, &[]);
                pass.set_bind_group(2, &self.gi_groups.out[blur], &[]);
                pass.dispatch_workgroups(
                    targets.width.div_ceil(side),
                    targets.height.div_ceil(side),
                    1,
                );
                continue;
            }
            let mut pass = fullscreen_pass(encoder, label, out, true);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, prepass_group, &[]);
            pass.set_bind_group(1, group, &[]);
            pass.draw(0..3, 0..1);
        }
        self.gi_current = 1 - g;
        self.gi_history_ready = true;
    }

    /// `encode_gi` the half-size way: the trace, the history and both blurs on targets half as
    /// wide and high (a quarter of the pixels), then one full-size pass that spreads the result
    /// to every pixel by depth and normal.
    fn encode_gi_half(
        &mut self,
        shared: &GpuShared,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        prepass_group: &wgpu::BindGroup,
        mark: &mut dyn FnMut(&mut wgpu::CommandEncoder, &'static str),
    ) {
        let g = self.gi_current;
        let half = self
            .gi_half
            .get_or_insert_with(|| GiHalf::new(shared, targets, &self.gi_layout));
        if !self.gi_history_ready {
            fullscreen_pass(
                encoder,
                "screen-space gi history reset",
                &half.history[1 - g].view,
                true,
            );
        }
        let [trace, temporal, blur_near, blur, spread] = &self.gi_half_pipelines;
        let passes = [
            (
                "screen-space gi trace",
                trace,
                &self.gi_groups.trace[self.current],
                &half.raw.view,
            ),
            (
                "screen-space gi temporal",
                temporal,
                &half.temporal[g],
                &half.history[g].view,
            ),
            (
                "screen-space gi blur near",
                blur_near,
                &half.blur_near[g],
                &half.raw.view,
            ),
            // Last frame's history was read by the temporal pass and is free until the next
            // frame writes it: the wide blur goes there.
            (
                "screen-space gi blur",
                blur,
                &half.blur[g],
                &half.history[1 - g].view,
            ),
            (
                "screen-space gi spread",
                spread,
                &half.spread[g],
                &targets.gi.view,
            ),
        ];
        for (i, (label, pipeline, group, out)) in passes.into_iter().enumerate() {
            if let Some(row) = GI_ROWS.get(i).copied().flatten() {
                mark(encoder, row);
            }
            let mut pass = fullscreen_pass(encoder, label, out, true);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, prepass_group, &[]);
            pass.set_bind_group(1, group, &[]);
            pass.draw(0..3, 0..1);
        }
        self.gi_current = 1 - g;
        self.gi_history_ready = true;
    }

    /// Without TAA: keep the finished HDR image as the previous frame for next frame's
    /// reflections and bounce light.
    pub fn keep_frame(&mut self, encoder: &mut wgpu::CommandEncoder, targets: &Targets) {
        encoder.copy_texture_to_texture(
            targets.hdr.texture.as_image_copy(),
            targets.history[self.current].texture.as_image_copy(),
            wgpu::Extent3d {
                width: targets.width,
                height: targets.height,
                depth_or_array_layers: 1,
            },
        );
        self.current = 1 - self.current;
        self.history_ready = true;
    }

    /// Record the TAA resolve of `targets.hdr` into the history and copy the result back into
    /// `targets.hdr`, or into `targets.upscaled` when the history is larger (temporal
    /// upscaling). `history_valid` is false after a camera cut.
    /// Mark where the transparent phase just drew something thin, from the scene before it
    /// (`targets.color_copy`) and after (`targets.hdr`), for `encode_taa`.
    pub fn encode_reactive(&self, encoder: &mut wgpu::CommandEncoder, targets: &Targets) {
        let mut pass = fullscreen_pass(encoder, "taa reactive mask", &targets.reactive.view, true);
        pass.set_pipeline(&self.reactive);
        pass.set_bind_group(0, &self.reactive_group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// `reactive`: how much the mask from `encode_reactive` this frame counts (0 when it
    /// wasn't drawn).
    pub fn encode_taa(
        &mut self,
        shared: &GpuShared,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        scene_group: &wgpu::BindGroup,
        history_valid: bool,
        reactive: f32,
    ) {
        if !history_valid || !self.history_ready {
            self.accumulated = 0;
        }
        let valid = history_valid && self.history_ready;
        let u = TaaUniform {
            params: [
                if valid { 1.0 } else { 0.0 },
                self.accumulated as f32,
                TAA_MIN_ALPHA,
                reactive,
            ],
        };
        shared
            .queue
            .write_buffer(&self.taa_params, 0, bytemuck::bytes_of(&u));
        let out = &targets.history[self.current];
        {
            let mut pass = fullscreen_pass(encoder, "taa resolve", &out.view, true);
            pass.set_pipeline(&self.taa);
            pass.set_bind_group(0, scene_group, &[]);
            pass.set_bind_group(1, &self.taa_groups[self.current], &[]);
            pass.draw(0..3, 0..1);
        }
        let dst = targets.post();
        encoder.copy_texture_to_texture(
            out.texture.as_image_copy(),
            dst.texture.as_image_copy(),
            wgpu::Extent3d {
                width: dst.width,
                height: dst.height,
                depth_or_array_layers: 1,
            },
        );
        self.current = 1 - self.current;
        self.accumulated = (self.accumulated + 1).min(255);
        self.history_ready = true;
    }
}

/// Bind groups of the screen-space GI passes.
/// The previous frame's image at half resolution and blurred further down a mip chain, which
/// glossy screen-space reflections gather from (see ssr_chain.wgsl).
struct ReflectionChain {
    _texture: wgpu::Texture,
    /// All levels, for sampling.
    view: wgpu::TextureView,
    /// One view per level, for drawing into.
    levels: Vec<wgpu::TextureView>,
    /// Input of level 0, indexed by the history written this frame (they read the other one).
    first: [wgpu::BindGroup; 2],
    /// Input of level `i + 1`: level `i`.
    rest: Vec<wgpu::BindGroup>,
}

impl ReflectionChain {
    fn new(shared: &GpuShared, t: &Targets, layout: &wgpu::BindGroupLayout) -> Self {
        let width = t.width.div_ceil(2).max(1);
        let height = t.height.div_ceil(2).max(1);
        let count = SSR_CHAIN_LEVELS.min(width.min(height).ilog2() + 1);
        let texture = shared.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("reflection chain"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: shared.formats.hdr,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let levels: Vec<_> = (0..count)
            .map(|level| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    label: Some("reflection chain level"),
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let group = |input: &wgpu::TextureView| {
            shared.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("reflection chain input"),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(input),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&shared.linear_clamp),
                    },
                ],
            })
        };
        let first = [0, 1].map(|current| group(&t.history[1 - current].view));
        let rest = levels[..levels.len() - 1].iter().map(group).collect();
        Self {
            _texture: texture,
            view,
            levels,
            first,
            rest,
        }
    }
}

/// The format of the reflection chain's key (ssr_chain.wgsl `fs_key_raw`).
const CHAIN_KEY_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// The reflection chain's key (`trial_cut_more::RAY_REFLECTIONS`): the surface under each
/// texel of the chain, as many levels as it, for ssr.wgsl `fs_reflect_resolve` to take a chain
/// texel's average only where it comes from a tap's surface (ssr_chain.wgsl `fs_key_raw`,
/// `fs_key_cover`).
struct ChainKey {
    _texture: wgpu::Texture,
    /// All levels, for sampling.
    view: wgpu::TextureView,
    /// One view per level, for drawing into.
    levels: Vec<wgpu::TextureView>,
    /// Input of level 0: the prepass depth and normals.
    first: wgpu::BindGroup,
    /// Input of level `i + 1`: level `i`.
    rest: Vec<wgpu::BindGroup>,
}

impl ChainKey {
    fn new(
        shared: &GpuShared,
        t: &Targets,
        count: u32,
        first_layout: &wgpu::BindGroupLayout,
        layout: &wgpu::BindGroupLayout,
    ) -> Self {
        let texture = shared.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("reflection chain key"),
            size: wgpu::Extent3d {
                width: t.width.div_ceil(2).max(1),
                height: t.height.div_ceil(2).max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: count.max(1),
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: CHAIN_KEY_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let levels: Vec<_> = (0..count.max(1))
            .map(|level| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    label: Some("reflection chain key level"),
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let first = shared.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("reflection chain key input"),
            layout: first_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&t.prepass_depth.view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&t.prepass_normal.view),
                },
            ],
        });
        let rest = levels[..levels.len() - 1]
            .iter()
            .map(|input| {
                shared.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("reflection chain key level input"),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(input),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&shared.linear_clamp),
                        },
                    ],
                })
            })
            .collect();
        Self {
            _texture: texture,
            view,
            levels,
            first,
            rest,
        }
    }
}

struct GiGroups {
    /// Indexed by the TAA history written this frame (they read the other one).
    trace: [wgpu::BindGroup; 2],
    /// Indexed by the GI history written this frame.
    temporal: [wgpu::BindGroup; 2],
    blur: [wgpu::BindGroup; 2],
    /// The blurs over tiles' outputs: the near blur's (`gi_raw`), the wide one's (`gi`).
    out: [wgpu::BindGroup; 2],
}

/// A group of the bounce light's inputs: prepass normal, depth, motion, previous frame, GI
/// input, GI history. Each pass reads only some of them; the rest get any texture it doesn't
/// write.
fn gi_group(
    shared: &GpuShared,
    t: &Targets,
    layout: &wgpu::BindGroupLayout,
    label: &str,
    previous: &Tex,
    input: &Tex,
    history: &Tex,
) -> wgpu::BindGroup {
    let views = [
        &t.prepass_normal.view,
        &t.prepass_depth.view,
        &t.motion.view,
        &previous.view,
        &input.view,
        &history.view,
    ];
    let entries: Vec<_> = views
        .iter()
        .enumerate()
        .map(|(i, v)| wgpu::BindGroupEntry {
            binding: i as u32,
            resource: wgpu::BindingResource::TextureView(v),
        })
        .collect();
    shared.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &entries,
    })
}

/// The half-size bounce light's targets and input groups (`Effects::encode_gi_half`).
struct GiHalf {
    /// The trace, then the near blur.
    raw: Tex,
    /// The temporal result of this frame and of the last; the last one's then holds the wide
    /// blur until the next frame writes it.
    history: [Tex; 2],
    /// Indexed by the GI history written this frame, all four.
    temporal: [wgpu::BindGroup; 2],
    blur_near: [wgpu::BindGroup; 2],
    blur: [wgpu::BindGroup; 2],
    spread: [wgpu::BindGroup; 2],
}

impl GiHalf {
    fn new(shared: &GpuShared, t: &Targets, layout: &wgpu::BindGroupLayout) -> Self {
        let tex = |label: &str| {
            Tex::new(
                &shared.device,
                label,
                t.width.div_ceil(2),
                t.height.div_ceil(2),
                shared.formats.hdr,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            )
        };
        let raw = tex("screen-space gi trace, half");
        let history = [0, 1].map(|i| tex(&format!("screen-space gi history {i}, half")));
        let group = |label, input: &Tex, other: &Tex| {
            gi_group(shared, t, layout, label, &t.history[0], input, other)
        };
        Self {
            temporal: [0, 1].map(|g| {
                group(
                    "screen-space gi temporal inputs, half",
                    &raw,
                    &history[1 - g],
                )
            }),
            blur_near: [0, 1].map(|g| {
                group(
                    "screen-space gi blur near inputs, half",
                    &history[g],
                    &history[1 - g],
                )
            }),
            blur: [0, 1].map(|g| group("screen-space gi blur inputs, half", &raw, &history[g])),
            spread: [0, 1].map(|g| {
                group(
                    "screen-space gi spread inputs",
                    &history[1 - g],
                    &history[g],
                )
            }),
            raw,
            history,
        }
    }
}

impl GiGroups {
    fn new(
        shared: &GpuShared,
        t: &Targets,
        layout: &wgpu::BindGroupLayout,
        out_layout: &wgpu::BindGroupLayout,
    ) -> Self {
        let group = |label, previous: &Tex, input: &Tex, history: &Tex| {
            gi_group(shared, t, layout, label, previous, input, history)
        };
        let out = |tex: &Tex| {
            shared.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("screen-space gi blur output"),
                layout: out_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&tex.view),
                }],
            })
        };
        Self {
            out: [out(&t.gi_raw), out(&t.gi)],
            trace: [0, 1].map(|current| {
                group(
                    "screen-space gi trace inputs",
                    &t.history[1 - current],
                    &t.gi,
                    &t.gi_history[0],
                )
            }),
            temporal: [0, 1].map(|g| {
                group(
                    "screen-space gi temporal inputs",
                    &t.history[0],
                    &t.gi_raw,
                    &t.gi_history[1 - g],
                )
            }),
            blur: [0, 1].map(|g| {
                group(
                    "screen-space gi blur inputs",
                    &t.history[0],
                    &t.gi_history[g],
                    &t.gi_history[1 - g],
                )
            }),
        }
    }
}

/// Whether the camera jumped so far between two frames that the previous image is useless (a
/// teleport or a cut to another camera), as opposed to fast but continuous motion such as a
/// spaceship at 10 km/s. `prev_step` is the camera's movement the frame before.
///
/// A camera that stood still or crept along cuts once it jumps [`CUT_STEP_M`]: tour stops and
/// gallery shots are often only 10 to 20 m apart and face nearly the same way, and keeping the
/// last stop's history there smears a ghost of it over the new view.
pub fn is_camera_cut(
    prev_origin: DVec3,
    prev_rotation: Quat,
    origin: DVec3,
    rotation: Quat,
    prev_step: f64,
) -> bool {
    let step = (origin - prev_origin).length();
    let turned = prev_rotation.angle_between(rotation);
    turned > 45f32.to_radians() || step > CUT_STEP_M.max(4.0 * prev_step)
}

/// Smallest jump [`is_camera_cut`] calls a cut (meters in one frame).
pub const CUT_STEP_M: f64 = 5.0;

/// The lamp tiles' pipeline: one fullscreen triangle over the tiles, into both layers.
fn lamp_tiles_pipeline(shared: &GpuShared) -> wgpu::RenderPipeline {
    let module = shared.shader("lamp tiles", include_str!("shaders/lamp_tiles.wgsl"), true);
    let pipeline_layout = shared.pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("lamp tiles"),
        bind_group_layouts: &[Some(&shared.frame_layout)],
        immediate_size: 0,
    });
    let target = Some(wgpu::ColorTargetState {
        format: crate::targets::LAMP_TILE_FORMAT,
        blend: None,
        write_mask: wgpu::ColorWrites::ALL,
    });
    shared.render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("lamp tiles"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_tiles"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_tiles"),
            compilation_options: Default::default(),
            targets: &[target.clone(), target],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The screen light pass's pipeline: one fullscreen triangle into the five light maps.
/// Group 1 of the screen light pass (screen_light.wgsl): the sun's trace kept over the frames,
/// the shadow maps' still images, the join's uniform (ray_scene/sun.rs `JoinUniform`). One
/// layout for every view (`GpuShared::bind_group_layout` keeps it), shared with the trace.
pub(crate) fn sun_join_layout(shared: &GpuShared) -> wgpu::BindGroupLayout {
    use wgpu::ShaderStages as S;
    shared.bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("screen light sun join"),
        entries: &[
            layout_entry(
                0,
                S::FRAGMENT,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            layout_entry(
                1,
                S::FRAGMENT,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2Array,
                    multisampled: false,
                },
            ),
            layout_entry(
                2,
                S::FRAGMENT,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
        ],
    })
}

/// The light pass's group 1 where nothing is joined: a 1x1 history, a 1x1 still image and a
/// uniform of zeros (`sun_join.params.x` 0: the pass takes `shadow_factor`, as without it).
fn no_sun_join_group(shared: &GpuShared, layout: &wgpu::BindGroupLayout) -> wgpu::BindGroup {
    let device = &shared.device;
    let one = |label, format, dimension| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(dimension),
                ..Default::default()
            })
    };
    let history = one(
        "screen light sun join (none): history",
        crate::ray_scene::SUN_HISTORY_FORMAT,
        wgpu::TextureViewDimension::D2,
    );
    let images = one(
        "screen light sun join (none): still images",
        wgpu::TextureFormat::Depth32Float,
        wgpu::TextureViewDimension::D2Array,
    );
    let uniform = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("screen light sun join (none)"),
        size: crate::ray_scene::SUN_JOIN_UNIFORM_SIZE,
        usage: wgpu::BufferUsages::UNIFORM,
        mapped_at_creation: false,
    });
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("screen light sun join (none)"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&history),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&images),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: uniform.as_entire_binding(),
            },
        ],
    })
}

fn light_pipeline(shared: &GpuShared, join_layout: &wgpu::BindGroupLayout) -> wgpu::RenderPipeline {
    let module = shared.shader(
        "screen light",
        include_str!("shaders/screen_light.wgsl"),
        true,
    );
    let pipeline_layout = shared.pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("screen light"),
        bind_group_layouts: &[Some(&shared.frame_layout), Some(join_layout)],
        immediate_size: 0,
    });
    let target = |format| {
        Some(wgpu::ColorTargetState {
            format,
            blend: None,
            write_mask: wgpu::ColorWrites::ALL,
        })
    };
    shared.render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("screen light"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_light"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_light"),
            compilation_options: Default::default(),
            targets: &[
                target(crate::targets::LIGHT_FORMAT),
                target(crate::targets::LIGHT_FORMAT),
                target(shared.formats.hdr),
                target(shared.formats.hdr),
                target(crate::targets::FOG_THROUGH_FORMAT),
            ],
        }),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upscaling_spreads_the_jitter_evenly_over_the_output_pixels() {
        assert_eq!(jitter_samples(1.0), JITTER_SAMPLES);
        assert_eq!(jitter_samples(0.5), JITTER_SAMPLES);
        assert_eq!(jitter_samples(1.25), 16);
        assert_eq!(jitter_samples(1.5), 32);
        assert_eq!(jitter_samples(2.0), 32);
        assert_eq!(jitter_upscaled(3, 1.0), jitter(3));
        // At twice the size, each quarter of the scene pixel (one output pixel) gets a quarter
        // of the samples, centered in it.
        let mut sums = [Vec2::ZERO; 4];
        let mut counts = [0; 4];
        for i in 0..32 {
            let j = jitter_upscaled(i, 2.0);
            assert!(j.abs().max_element() < 0.5, "{j}");
            let q = usize::from(j.x >= 0.0) + 2 * usize::from(j.y >= 0.0);
            counts[q] += 1;
            sums[q] += j;
        }
        assert_eq!(counts, [8; 4]);
        for (q, sum) in sums.iter().enumerate() {
            let center = Vec2::new(
                if q & 1 == 1 { 0.25 } else { -0.25 },
                if q & 2 == 2 { 0.25 } else { -0.25 },
            );
            let mean = *sum / 8.0;
            assert!((mean - center).length() < 0.02, "quarter {q}: {mean}");
        }
    }

    #[test]
    fn jitter_covers_the_pixel_evenly() {
        let samples: Vec<Vec2> = (0..JITTER_SAMPLES).map(jitter).collect();
        for s in &samples {
            assert!(s.x.abs() <= 0.5 && s.y.abs() <= 0.5, "{s}");
            assert!(*s != Vec2::ZERO, "a zero jitter would look like TAA is off");
        }
        let mean = samples.iter().copied().sum::<Vec2>() / samples.len() as f32;
        assert!(mean.length() < 0.1, "biased jitter {mean}");
        // Quadrants are all visited.
        for (sx, sy) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
            assert!(
                samples.iter().any(|s| s.x * sx > 0.0 && s.y * sy > 0.0),
                "quadrant {sx},{sy} never sampled: {samples:?}"
            );
        }
    }

    #[test]
    fn cuts_are_jumps_not_fast_motion() {
        let q = Quat::IDENTITY;
        let a = DVec3::ZERO;
        // Walking, driving, a spaceship cruising at 10 km/s (167 m per frame).
        assert!(!is_camera_cut(a, q, DVec3::new(0.1, 0.0, 0.0), q, 0.1));
        assert!(!is_camera_cut(a, q, DVec3::new(167.0, 0.0, 0.0), q, 166.0));
        // A sprint at a few frames per second, a car's camera speeding up.
        assert!(!is_camera_cut(a, q, DVec3::new(4.0, 0.0, 0.0), q, 0.0));
        assert!(!is_camera_cut(a, q, DVec3::new(11.0, 0.0, 0.0), q, 3.0));
        // Teleport and a cut to a camera facing the other way.
        assert!(is_camera_cut(a, q, DVec3::new(500.0, 0.0, 0.0), q, 0.0));
        assert!(is_camera_cut(a, q, a, Quat::from_rotation_y(3.0), 0.0));
        // The next tour stop, 15 m along and turned 30 degrees, from a still camera.
        let turn = Quat::from_rotation_y(30f32.to_radians());
        assert!(is_camera_cut(a, q, DVec3::new(15.0, 0.0, 0.0), turn, 0.0));
        assert!(is_camera_cut(a, q, DVec3::new(6.0, 0.0, 0.0), q, 0.02));
    }
}
