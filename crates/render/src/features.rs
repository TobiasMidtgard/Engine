//! Extending the renderer with render features.
//!
//! A [`RenderFeature`] owns its GPU resources and hooks into fixed points of the frame:
//!
//! 1. `prepare` — read the world, cull, upload buffers (CPU side, `&mut World` access). A
//!    feature that only reads the world prepares in `prepare_shared` instead, beside the other
//!    such features on other threads (see [`RenderFeature::prepares_shared`]).
//! 2. `compute` — record compute or offscreen passes (particles, simulation, clouds). A feature
//!    that asked for the cloud shadow map ([`RenderFeature::cloud_shadows`]) draws it here.
//! 3. `draw_environment` — draw into the sky environment map (ambient light + reflections).
//! 4. `draw_shadow` — draw depth into one shadow cascade, or into the top-down sky occlusion
//!    map when the index is [`SKY_OCCLUSION_VIEW`](crate::shadows::SKY_OCCLUSION_VIEW);
//!    `draw_far_shadow` — big casters (terrain, mountains) into the coarse far shadow map.
//! 5. `draw_prepass` — draw depth, normals and motion of opaque geometry. Ambient occlusion,
//!    contact shadows and temporal anti-aliasing are computed from it before the scene is
//!    shaded, so opaque features should implement it (geometry without it still renders, it
//!    just gets no ambient occlusion or contact shadows, and only camera motion for TAA).
//!    `before_scene` — record compute work that reads the prepass and lighting maps, right
//!    before the scene pass (the strand renderer's hair).
//! 6. `draw` — draw into the HDR scene in a [`RenderPhase`] (opaque → sky → transparent).
//! 7. `overlay` — draw onto the final tonemapped image (UI, debug text, editor gizmos).
//!
//! Group 0 is bound by the renderer before `draw_prepass`/`draw`/`draw_environment` (frame
//! data, lights, shadows, environment map, ambient occlusion and the prepass maps; see
//! `shaders/lib_frame.wgsl`) and before `draw_shadow` (the cascade's
//! [`ShadowView`](crate::shadows::ShadowViewUniform)). Features use groups 1+.
//!
//! The camera is jittered by a fraction of a pixel every frame when temporal anti-aliasing is
//! on: use `frame.view_proj` for rasterizing (it includes the jitter) and, in the prepass,
//! `motion_clip`/`prev_motion_clip` for motion vectors. Overlays get an unjittered frame.
//!
//! Register a feature with [`RenderAppExt::add_render_feature`]. Water, terrain, particles,
//! volumetric clouds, foliage and UI are all built this way.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use engine_assets::{Assets, Handle};
use engine_core::App;
use engine_core::diagnostics::Diagnostics;

use crate::cloud_shadows::{CloudShadowRequest, CloudShadowTarget};
use crate::frame::ViewData;
use crate::image_cache::{ImageCache, ImageTexture};
use crate::material_library::{MaterialLibrary, MaterialMaps, MaterialPreset, MaterialTextures};
use crate::ray_scene::{GroundAlbedoView, RaySceneOut, RayView};
use crate::settings::RenderSettings;
use crate::shadows::ShadowTiles;
use crate::texture::Image;

/// Shared types and pure functions (no bindings). Requires `engine_world::GUST_WAVES_WGSL`
/// before it ([`compose_shader`] puts it there).
pub const SHADER_LIB_TYPES: &str = include_str!("shaders/lib_types.wgsl");
/// Group 0 frame bindings, shadows, PBR shading and fog. Requires `SHADER_LIB_TYPES`.
pub const SHADER_LIB_FRAME: &str = include_str!("shaders/lib_frame.wgsl");
/// The atmosphere: sky radiance, sunlight transmittance, aerial perspective. Requires
/// `SHADER_LIB_TYPES` and `SHADER_LIB_FRAME`.
pub const SHADER_LIB_ATMOSPHERE: &str = include_str!("shaders/lib_atmosphere.wgsl");

/// Which part of the scene pass a draw belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RenderPhase {
    /// Depth-tested, depth-writing geometry.
    Opaque,
    /// The sky, drawn where nothing opaque was drawn.
    Sky,
    /// Blended geometry and effects, drawn after the sky. Can read the scene color and depth
    /// copies when a feature asks for them with [`RenderFeature::needs_scene_copy`].
    Transparent,
}

/// Texture formats used by the renderer's targets.
#[derive(Debug, Clone, Copy)]
pub struct Formats {
    pub hdr: wgpu::TextureFormat,
    pub depth: wgpu::TextureFormat,
    pub ldr: wgpu::TextureFormat,
    pub shadow: wgpu::TextureFormat,
    pub env: wgpu::TextureFormat,
    /// Prepass normals (octahedral normal xy, roughness, written flag).
    pub normal: wgpu::TextureFormat,
    /// Prepass motion vectors (uv delta).
    pub motion: wgpu::TextureFormat,
    /// Ambient occlusion.
    pub ao: wgpu::TextureFormat,
}

/// Device, queue, shared layouts and samplers. Everything a feature needs to build pipelines.
pub struct GpuShared {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub formats: Formats,
    /// Layout of group 0 in scene and environment passes.
    pub frame_layout: wgpu::BindGroupLayout,
    /// Layout of group 0 in shadow passes.
    pub shadow_view_layout: wgpu::BindGroupLayout,
    pub linear_clamp: wgpu::Sampler,
    pub linear_repeat: wgpu::Sampler,
    pub nearest_clamp: wgpu::Sampler,
    /// Adapter name, backend etc.
    pub adapter_info: wgpu::AdapterInfo,
    /// Optional features the device has (e.g. `DEPTH_CLIP_CONTROL`).
    pub features: wgpu::Features,
    /// Generated material textures (presets), built on first use and shared by every feature.
    pub materials: MaterialLibrary,
    /// The renderer's uploaded [`Image`]s, shared by every feature (see
    /// [`GpuShared::image_texture`] and [`crate::image_cache`]).
    pub images: ImageCache,
    /// This frame's upload allowance, shared by every feature (see [`UploadBudget`]).
    pub uploads: UploadBudget,
    /// GPU work queued besides the frame's passes, for the slow-frame log (see
    /// [`crate::perf`]).
    pub(crate) side_work: crate::perf::SideWork,
    /// Command buffers recorded besides the frame (texture compression), submitted with the
    /// next frame's own commands, before them (see [`GpuShared::submit_with_frame`]).
    pub(crate) side_commands: std::sync::Mutex<SideCommands>,
    /// Compile pipelines ahead (`RenderSettings::pipeline_warmup` for this run): a feature
    /// whose pipelines wait for their first use builds them in `init` instead, which runs
    /// beside the other features' at start, rather than on the frame that first needs them.
    pub warm_pipelines: bool,
    /// A feature's own steps inside its `prepare` this frame (the meshes'), named in the
    /// slow-frame log line under the renderer's steps.
    pub(crate) prepare_steps: std::sync::Mutex<Vec<(&'static str, f32)>>,
    /// Mip chains drawn on the GPU for large images (`mipmaps`).
    pub(crate) mips: crate::mipmaps::MipGenerator,
    /// Shader modules, layouts and pipelines by description (`crate::gpu_cache`).
    pub(crate) cache: crate::gpu_cache::GpuCache,
    /// The canopy map (frame binding 26): the meshes set its crowns, the renderer binds it.
    pub(crate) canopy: crate::canopy::CanopyMap,
    /// The renderer gave the frame's ray scene up for the rest of the run
    /// ([`GpuShared::ray_scene_given_up`]).
    pub(crate) ray_scene_off: std::sync::atomic::AtomicBool,
}

impl GpuShared {
    /// Whether the device traces rays on its own hardware: ray queries with the hit
    /// triangle's corners (`Features::EXPERIMENTAL_RAY_QUERY` and
    /// `EXPERIMENTAL_RAY_HIT_VERTEX_RETURN`, both or neither, see `gpu.rs`). Probe GI and world
    /// reflections trace their rays that way when they can, through the frame's ray scene
    /// (`crate::ray_scene`, which also needs two structures in a stage).
    pub fn ray_queries(&self) -> bool {
        self.features.contains(crate::gpu::RAY_QUERY_FEATURES)
    }

    /// Whether the renderer gave the frame's ray scene up for the rest of the run: its
    /// builds failed too often, so the rays walk the probes' own scene in software and no
    /// feature is asked for its part any more (`ray_scene::wanted`).
    pub fn ray_scene_given_up(&self) -> bool {
        self.ray_scene_off
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The layout of the frame's ray scene's group ([`FrameContext::ray_group`]), for a
    /// feature's own pipeline that traces the scene (compute and fragment stages;
    /// [`crate::ray_scene::water_reflection_lib`] binds it at 3); `None` where the device can't
    /// hold the scene (no ray queries that take two structures in a stage). The same object at
    /// every call, the one the scene's group is made with.
    pub fn ray_group_layout(&self) -> Option<wgpu::BindGroupLayout> {
        crate::ray_scene::RayScene::supported(self)
            .then(|| crate::ray_scene::RayScene::layout(self))
    }
}

/// See [`GpuShared::side_commands`].
#[derive(Default)]
pub(crate) struct SideCommands {
    pub commands: Vec<wgpu::CommandBuffer>,
    /// Run right after their submit (readbacks).
    pub after: Vec<Box<dyn FnOnce() + Send>>,
}

/// How many bytes the features may upload this frame (`RenderSettings::upload_mb_per_frame`
/// in play; while a `LoadingBudget` is present, as much as fits in its `budget_ms`), so a
/// burst of new meshes and textures spreads over frames instead of stalling one. After Unity's
/// Async Upload Pipeline (a time slice per frame) and Unreal's streaming, which spreads its
/// requests over frames.
///
/// A feature asks [`take`](Self::take) before uploading a new mesh or image: on `false` it
/// draws without it this frame and asks again next frame. Anything asked while budget is left
/// goes, however large (the overshoot comes off the next frames), so big items can't starve
/// behind small ones. New versions of what is already on the GPU (edited meshes, repainted
/// images) always go, so edits show at once. What was refused shows as
/// `render.pending_upload_mb`, each item counted once however often it is asked: zero once
/// everything asked for is on the GPU (a loading screen can wait for that).
#[derive(Debug, Default)]
pub struct UploadBudget {
    state: std::sync::Mutex<BudgetState>,
}

#[derive(Debug, Default)]
struct BudgetState {
    /// Bytes left this frame (`u64::MAX`: no limit).
    left: u64,
    /// What the last frame went over its budget by, taken off this one.
    debt: u64,
    /// A new item went this frame (the first always goes, so the queue always moves).
    took_new: bool,
    /// Bytes uploaded and refused this frame.
    uploaded: u64,
    refused: u64,
    /// Items refused this frame (each counts once in `refused`).
    refused_keys: std::collections::HashSet<u64>,
    /// Uploads stop at this time (while loading).
    deadline: Option<std::time::Instant>,
    /// Bytes of updates (new versions of what is on the GPU) this frame.
    updated: u64,
    /// What went over the current report window, by item: (uploads, bytes).
    window: HashMap<u64, (u32, u64)>,
    window_frames: u32,
    window_bytes: u64,
    window_started: Option<std::time::Instant>,
}

/// A window of frames that uploaded a lot in play (see [`UploadBudget::report`]).
#[derive(Debug, Clone, PartialEq)]
pub struct UploadReport {
    pub frames: u32,
    /// Bytes a frame, averaged over the window.
    pub bytes_per_frame: u64,
    /// The items that uploaded most: (key, uploads, bytes), most bytes first.
    pub top: Vec<(u64, u32, u64)>,
    /// Items uploaded in the window.
    pub items: usize,
}

/// A report window ends after this many frames or [`REPORT_SECS`], whichever comes first.
const REPORT_FRAMES: u32 = 120;
const REPORT_SECS: f32 = 5.0;
/// Windows that uploaded less than this a frame on average aren't reported.
const REPORT_BYTES_PER_FRAME: u64 = 1 << 20;

impl UploadBudget {
    fn state(&self) -> std::sync::MutexGuard<'_, BudgetState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Start a frame with `bytes` to spend (`u64::MAX`: no limit) and maybe a deadline.
    pub fn begin_frame(&self, bytes: u64, deadline: Option<std::time::Instant>) {
        let mut s = self.state();
        if bytes == u64::MAX {
            s.left = u64::MAX;
            s.debt = 0;
        } else {
            // At most a few frames' worth carries over.
            let debt = s.debt.min(bytes);
            s.left = bytes - debt;
            s.debt = (s.debt - debt).min(bytes.saturating_mul(3));
        }
        s.took_new = false;
        s.uploaded = 0;
        s.updated = 0;
        s.refused = 0;
        s.refused_keys.clear();
        s.deadline = deadline;
    }

    /// Whether this frame's uploads are paced by a byte budget (a game in play). Without one
    /// (headless, or behind a loading screen) everything asked for goes at once, so work for
    /// an upload is better done where it is asked than handed to a worker.
    pub fn paced(&self) -> bool {
        let s = self.state();
        s.left != u64::MAX && s.deadline.is_none()
    }

    /// Item `key` of `bytes` is wanted but not ready to upload this frame (a worker is still
    /// preparing it): counted as pending, like one [`take`](Self::take) refused.
    pub fn waiting(&self, key: u64, bytes: u64) {
        let mut s = self.state();
        if s.refused_keys.insert(key) {
            s.refused += bytes;
        }
    }

    /// Whether the item `key` (unique per mesh or image and use) may upload `bytes` this frame;
    /// `update`: a new version of something already on the GPU, which always goes. Counted
    /// when it may; recorded once as pending when not.
    pub fn take(&self, key: u64, bytes: u64, update: bool) -> bool {
        let mut s = self.state();
        if update {
            // Shares the frame's bandwidth, but never waits.
            if s.left != u64::MAX {
                s.left = s.left.saturating_sub(bytes);
            }
            s.uploaded += bytes;
            s.updated += bytes;
            s.record(key, bytes);
            return true;
        }
        let late = s.deadline.is_some_and(|d| std::time::Instant::now() >= d);
        if !s.took_new || (!late && s.left > 0) {
            if s.left != u64::MAX {
                let over = bytes.saturating_sub(s.left);
                s.left -= bytes - over;
                s.debt += over;
            }
            s.took_new = true;
            s.uploaded += bytes;
            s.record(key, bytes);
            true
        } else {
            if s.refused_keys.insert(key) {
                s.refused += bytes;
            }
            false
        }
    }

    /// Bytes uploaded through [`take`](Self::take) this frame.
    pub fn uploaded(&self) -> u64 {
        self.state().uploaded
    }

    /// Bytes refused this frame: waiting for a later one.
    pub fn pending(&self) -> u64 {
        self.state().refused
    }

    /// Bytes of new versions of items already on the GPU this frame (edited meshes, repainted
    /// images).
    pub fn updated(&self) -> u64 {
        self.state().updated
    }

    /// After a frame: once a window of frames is over ([`REPORT_FRAMES`] or [`REPORT_SECS`]),
    /// what it uploaded, when that was more than [`REPORT_BYTES_PER_FRAME`] a frame in play (no
    /// loading deadline). An item among the top uploading in most of the window's frames is
    /// re-uploaded every frame: its asset changes every frame.
    pub fn report(&self) -> Option<UploadReport> {
        let mut s = self.state();
        let now = std::time::Instant::now();
        let started = *s.window_started.get_or_insert(now);
        s.window_frames += 1;
        if s.window_frames < REPORT_FRAMES && (now - started).as_secs_f32() < REPORT_SECS {
            return None;
        }
        let frames = std::mem::take(&mut s.window_frames);
        let bytes = std::mem::take(&mut s.window_bytes);
        let window = std::mem::take(&mut s.window);
        s.window_started = Some(now);
        let bytes_per_frame = bytes / frames as u64;
        if s.deadline.is_some() || bytes_per_frame < REPORT_BYTES_PER_FRAME {
            return None;
        }
        let items = window.len();
        let mut top: Vec<(u64, u32, u64)> =
            window.into_iter().map(|(k, (n, b))| (k, n, b)).collect();
        top.sort_by_key(|&(k, _, b)| (std::cmp::Reverse(b), k));
        top.truncate(6);
        Some(UploadReport {
            frames,
            bytes_per_frame,
            top,
            items,
        })
    }
}

impl BudgetState {
    fn record(&mut self, key: u64, bytes: u64) {
        let e = self.window.entry(key).or_insert((0, 0));
        e.0 += 1;
        e.1 += bytes;
        self.window_bytes += bytes;
    }
}

impl GpuShared {
    /// Submit `commands` with the next frame's, before them, instead of on their own: a
    /// `queue.submit` on the main thread waits for the render thread's submit and present.
    /// Writes they depend on (`queue.write_buffer`) go with the next submit anyway, so they
    /// stay ahead of them. `after` runs right after that submit.
    pub(crate) fn submit_with_frame(
        &self,
        commands: wgpu::CommandBuffer,
        after: Option<Box<dyn FnOnce() + Send>>,
    ) {
        let mut side = self.side_commands.lock().unwrap_or_else(|e| e.into_inner());
        side.commands.push(commands);
        side.after.extend(after);
    }

    /// The commands queued by [`submit_with_frame`](Self::submit_with_frame).
    pub(crate) fn take_side_commands(&self) -> SideCommands {
        std::mem::take(&mut *self.side_commands.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Compile WGSL composed as `lib_types` (+ `lib_frame` when `with_frame`) + `source`. The
    /// same label and source give the module compiled the first time (`crate::gpu_cache`).
    pub fn shader(&self, label: &str, source: &str, with_frame: bool) -> wgpu::ShaderModule {
        self.cache.shader(label, source, with_frame, || {
            let mut code = compose_shader(source, with_frame);
            // (Entry points that ask for the depth test first are the usual ones where the
            // device can't promise it.)
            if !self
                .features
                .contains(wgpu::Features::SHADER_EARLY_DEPTH_TEST)
            {
                code = code.replace("@early_depth_test(force)", "");
            }
            self.device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some(label),
                    source: wgpu::ShaderSource::Wgsl(code.into()),
                })
        })
    }

    /// `device.create_bind_group_layout`, or the layout made before with the same description
    /// (`crate::gpu_cache`): pipelines made from it are shared too.
    pub fn bind_group_layout(
        &self,
        desc: &wgpu::BindGroupLayoutDescriptor,
    ) -> wgpu::BindGroupLayout {
        self.cache.bind_group_layout(&self.device, desc)
    }

    /// `device.create_pipeline_layout`, or the one made before with the same description.
    pub fn pipeline_layout(&self, desc: &wgpu::PipelineLayoutDescriptor) -> wgpu::PipelineLayout {
        self.cache.pipeline_layout(&self.device, desc)
    }

    /// `device.create_render_pipeline`, or the pipeline made before with the same description
    /// (same modules and layout handles, from [`shader`](Self::shader) and
    /// [`pipeline_layout`](Self::pipeline_layout)): a second view compiles nothing.
    pub fn render_pipeline(&self, desc: &wgpu::RenderPipelineDescriptor) -> wgpu::RenderPipeline {
        self.cache.render_pipeline(&self.device, desc)
    }

    /// `device.create_compute_pipeline`, or the pipeline made before with the same description.
    pub fn compute_pipeline(
        &self,
        desc: &wgpu::ComputePipelineDescriptor,
    ) -> wgpu::ComputePipeline {
        self.cache.compute_pipeline(&self.device, desc)
    }

    /// The GPU-resident textures of a material preset at `size`² texels (a power of two,
    /// 64..4096), generating them the first time they are asked for. Feature shaders can bind
    /// the views like any texture (base color is an sRGB view).
    pub fn material_textures(&self, preset: MaterialPreset, size: u32) -> Arc<MaterialTextures> {
        self.materials.get(self, preset, size)
    }

    /// The renderer's own GPU copy of an image asset, ready to bind: uploaded with its mip chain
    /// the first time any feature asks for it and again when its asset gets new pixels, and
    /// shared by every feature that asks (one upload per image and color space). `color`: the
    /// slot holds color (base color, emissive), so an sRGB RGBA8 image is sampled through an sRGB
    /// view; data slots (normal, metallic/roughness, occlusion, masks) pass false. `None` while
    /// the image is still loading, or when it cannot be uploaded (invalid data, too large).
    ///
    /// Ask every frame the image is drawn (images nobody asks for in 600 frames leave the GPU),
    /// and rebuild a bind group that binds [`ImageTexture::view`] when [`ImageTexture::id`]
    /// changes. Use this rather than uploading `Image::data` yourself: with
    /// `RenderSettings::release_image_pixels` the renderer frees the CPU pixels of images
    /// uploaded here, and this keeps returning their texture.
    pub fn image_texture(
        &self,
        images: &Assets<Image>,
        handle: Handle<Image>,
        color: bool,
    ) -> Option<Arc<ImageTexture>> {
        self.images.get(self, images, handle, color)
    }

    /// Like [`image_texture`](Self::image_texture) for a slot that reads the image as `usage`,
    /// which decides how the renderer may block-compress it (`RenderSettings::texture_compression`):
    /// [`TextureUse::Red`] for one-channel slots, [`TextureUse::Exact`] for data that must stay
    /// exact.
    pub fn image_texture_for(
        &self,
        images: &Assets<Image>,
        handle: Handle<Image>,
        usage: crate::image_cache::TextureUse,
    ) -> Option<Arc<ImageTexture>> {
        self.images.get_for(self, images, handle, usage)
    }

    /// Copy a preset's maps back to the CPU (mip 0), generating them first if needed. Blocks
    /// until the GPU is done. For tests and exporting.
    pub fn read_material_maps(
        &self,
        preset: MaterialPreset,
        size: u32,
    ) -> Result<MaterialMaps, String> {
        self.materials.read_back(self, preset, size)
    }

    /// Standard depth state for scene passes (reverse-Z: greater is closer).
    pub fn depth_state(&self, write: bool) -> wgpu::DepthStencilState {
        wgpu::DepthStencilState {
            format: self.formats.depth,
            depth_write_enabled: Some(write),
            depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }
    }

    /// Color targets of the depth prepass, in order: normals and motion vectors. A prepass
    /// pipeline uses these with `depth_state(true)` and returns `PrepassOutput` from its
    /// fragment shader (see `prepass_output` in `lib_frame.wgsl`).
    pub fn prepass_targets(&self) -> [Option<wgpu::ColorTargetState>; 2] {
        [self.formats.normal, self.formats.motion].map(|format| {
            Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })
        })
    }

    /// The target of `RenderFeature::draw_subsurface_color`: sRGB color, no blending. Such a
    /// pipeline uses `depth_state(false)` (the pass tests against the opaque scene's depth and
    /// can't write it).
    pub fn subsurface_color_target(&self) -> wgpu::ColorTargetState {
        wgpu::ColorTargetState {
            format: crate::subsurface::COLOR_FORMAT,
            blend: None,
            write_mask: wgpu::ColorWrites::ALL,
        }
    }

    /// Depth state for shadow passes (standard Z, hardware slope bias).
    pub fn shadow_depth_state(&self) -> wgpu::DepthStencilState {
        wgpu::DepthStencilState {
            format: self.formats.shadow,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: wgpu::DepthBiasState {
                constant: 2,
                slope_scale: 2.0,
                clamp: 0.0,
            },
        }
    }
}

/// Iterate a read-only query over a shared world, counting as changed what changed since
/// `last_run` (a tick the caller keeps, from [`take_change_tick`]) rather than since the
/// world's last change tick: what `World::last_change_tick_scope` does, without `&mut World`,
/// for [`RenderFeature::prepare_shared`].
pub fn iter_since<'w, 's, D, F>(
    query: &'s mut QueryState<D, F>,
    world: &'w World,
    last_run: bevy_ecs::change_detection::Tick,
) -> bevy_ecs::query::QueryIter<'w, 's, D::ReadOnly, F>
where
    D: bevy_ecs::query::QueryData,
    D::ReadOnly: bevy_ecs::query::IterQueryData,
    F: bevy_ecs::query::QueryFilter,
{
    // Also checks that the query belongs to this world.
    query.update_archetypes(world);
    let this_run = world.read_change_tick();
    // SAFETY: the query is made read-only (`as_readonly`) and reads through a shared borrow of
    // the whole world for `'w`, so nothing writes what it reads; `update_archetypes` checked
    // the world is the query's.
    unsafe {
        query
            .as_readonly()
            .query_unchecked_manual_with_ticks(
                world.as_unsafe_world_cell_readonly(),
                last_run,
                this_run,
            )
            .into_iter()
    }
}

/// The world's change tick, moved on by one (what `World::increment_change_tick` does, from a
/// shared borrow): changes from here on get a newer tick, so a later
/// [`iter_since`] with the returned tick finds them.
pub fn take_change_tick(world: &World) -> bevy_ecs::change_detection::Tick {
    world
        .as_unsafe_world_cell_readonly()
        .increment_change_tick()
}

/// Build the full WGSL source for a feature shader. The source's directives (`enable ...;`
/// lines, which WGSL wants before any declaration) go first, above the libraries; an empty line
/// keeps each one's place, so the source's own lines stay where they were.
pub fn compose_shader(source: &str, with_frame: bool) -> String {
    let directive = |line: &str| line.trim_start().starts_with("enable ");
    let mut directives = String::new();
    let mut rest = std::borrow::Cow::Borrowed(source);
    if source.lines().any(directive) {
        let mut body = String::with_capacity(source.len());
        for line in source.split_inclusive('\n') {
            if directive(line) {
                directives.push_str(line.trim());
                directives.push('\n');
                body.push('\n');
            } else {
                body.push_str(line);
            }
        }
        rest = std::borrow::Cow::Owned(body);
    }
    let source = rest.as_ref();
    let mut code = String::with_capacity(
        directives.len()
            + engine_world::GUST_WAVES_WGSL.len()
            + SHADER_LIB_TYPES.len()
            + SHADER_LIB_FRAME.len()
            + SHADER_LIB_ATMOSPHERE.len()
            + source.len()
            + 3,
    );
    code.push_str(&directives);
    // The gust fronts (`GustWaves`, `gust_waves`) that plants, grass and anything else moving
    // in the wind evaluate the same way.
    code.push_str(engine_world::GUST_WAVES_WGSL);
    code.push('\n');
    code.push_str(SHADER_LIB_TYPES);
    code.push('\n');
    if with_frame {
        code.push_str(SHADER_LIB_FRAME);
        code.push('\n');
        code.push_str(SHADER_LIB_ATMOSPHERE);
        code.push('\n');
    }
    code.push_str(source);
    code
}

/// Validate composed WGSL without a GPU (used by tests and hot-reload). Returns a readable
/// error with line context on failure.
pub fn validate_wgsl(label: &str, code: &str) -> Result<(), String> {
    use wgpu::naga;
    let module = naga::front::wgsl::parse_str(code)
        .map_err(|e| format!("{label}: {}", e.emit_to_string(code)))?;
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .map_err(|e| format!("{label}: {}", e.emit_to_string(code)))?;
    Ok(())
}

/// Read-only per-frame state given to features while drawing.
#[derive(Clone, Copy)]
pub struct FrameContext<'a> {
    pub gpu: &'a GpuShared,
    /// Group 0 frame bindings (`lib_frame.wgsl`) for passes a feature records itself, such as
    /// overlays. During `compute` and `draw_environment` it still holds last frame's
    /// environment map; during `overlay` its matrices are unjittered.
    pub frame_group: &'a wgpu::BindGroup,
    pub view: &'a ViewData,
    pub settings: &'a RenderSettings,
    /// Scene color copy (HDR, pre-exposed) taken after the sky; valid in the transparent phase.
    pub scene_color_copy: &'a wgpu::TextureView,
    /// Scene depth copy (reverse-Z) taken after the sky; valid in the transparent phase.
    pub scene_depth_copy: &'a wgpu::TextureView,
    /// The final LDR image (overlays draw here).
    pub ldr: &'a wgpu::TextureView,
    /// The cloud shadow map to draw into: set only in [`RenderFeature::compute`], and only for
    /// the feature whose [`RenderFeature::cloud_shadows`] asked for it this frame (see
    /// [`crate::cloud_shadows`]). It has been cleared to 1 (no shadow). During `compute`,
    /// `frame_group` binds a white stand-in in its place (frame binding 22), so the pass that
    /// draws the map can bind `frame_group` too.
    pub cloud_shadows: Option<CloudShadowTarget<'a>>,
    /// The frame's ray scene's group, for a pipeline with [`GpuShared::ray_group_layout`] where
    /// it binds it (the water's bodies: group 3, [`crate::ray_scene::water_reflection_lib`]).
    /// `Some` only in the main view, from [`RenderFeature::before_scene`] on, in a frame with the
    /// scene, whose builds this frame's commands recorded before; `None` in extra views, in
    /// `compute`, and without the scene (its switch off, no device support, given up), where a
    /// feature draws with a pipeline that doesn't trace
    /// ([`crate::ray_scene::WATER_REFLECTION_STUB`]). A new object whenever the scene's buffers
    /// grow or the scene is made again: take it here each frame. Bind it once a pass, after every
    /// group below it: each bind that reaches a draw costs the render thread a walk of the
    /// scene's instances at submit (at most about 0.37 ms on the RTX 5080's PC at the scene's
    /// caps), and setting a lower group afterwards binds it again.
    pub ray_group: Option<&'a wgpu::BindGroup>,
}

/// The shared depth prepass's targets, for [`RenderFeature::prepass_own`].
pub struct PrepassTargets<'a> {
    /// Normals and roughness ([`Formats::normal`]).
    pub normal: &'a wgpu::TextureView,
    /// Motion vectors ([`Formats::motion`]).
    pub motion: &'a wgpu::TextureView,
    /// The scene's depth (reverse-Z).
    pub depth: &'a wgpu::TextureView,
    /// Their size in pixels.
    pub size: (u32, u32),
    /// The prepass's group 0: the frame bindings, with stand-ins for what the prepass draws.
    pub group: &'a wgpu::BindGroup,
}

/// A change to the world left by a shared prepare ([`PrepareOut::defer`]).
type WorldChange = Box<dyn FnOnce(&mut World) + Send + Sync>;

/// What a feature's [`RenderFeature::prepare_shared`] leaves for the world, applied after
/// every feature's shared prepare has finished, in feature order: `Diagnostics` values,
/// changes to resources, and the steps it timed.
#[derive(Default)]
pub struct PrepareOut {
    metrics: Vec<(String, f64)>,
    steps: Vec<(&'static str, f32)>,
    deferred: Vec<WorldChange>,
    /// Wall time of the feature's `prepare_shared` (milliseconds), set by the renderer.
    pub(crate) ms: f32,
}

impl PrepareOut {
    /// Set `Diagnostics` value `key` once the shared prepares are done.
    pub fn set(&mut self, key: impl Into<String>, value: f64) {
        self.metrics.push((key.into(), value));
    }

    /// Change the world once the shared prepares are done (insert or update a resource).
    pub fn defer(&mut self, change: impl FnOnce(&mut World) + Send + Sync + 'static) {
        self.deferred.push(Box::new(change));
    }

    /// A step the feature timed inside its prepare ("meshes: gather"), for the slow-frame log
    /// and `render.extra_views_cpu.*`.
    pub fn step(&mut self, name: &'static str, ms: f32) {
        self.steps.push((name, ms));
    }

    /// Apply to the world; returns the timed steps. Leaves `self` empty for the next frame
    /// (its allocations kept).
    pub(crate) fn apply(&mut self, world: &mut World) -> std::vec::Drain<'_, (&'static str, f32)> {
        if !self.metrics.is_empty()
            && let Some(mut d) = world.get_resource_mut::<Diagnostics>()
        {
            for (key, value) in self.metrics.drain(..) {
                d.set(&key, value);
            }
        }
        self.metrics.clear();
        for change in self.deferred.drain(..) {
            change(world);
        }
        self.steps.drain(..)
    }
}

/// Counters a feature reports for `render.stats`.
#[derive(Debug, Default, Clone, Copy)]
pub struct FeatureStats {
    pub draw_calls: u32,
    pub instances: u32,
    pub triangles: u64,
    pub culled: u32,
}

/// A pluggable piece of the renderer. See the module docs for the frame order.
#[allow(unused_variables)]
pub trait RenderFeature: Send + Sync + 'static {
    /// Unique name, shown in stats and logs.
    fn name(&self) -> &str;

    /// Draw order within a phase (lower first).
    fn order(&self) -> i32 {
        0
    }

    /// Create pipelines and persistent resources. Called once when the GPU is ready.
    fn init(&mut self, gpu: &GpuShared) {}

    /// The output size changed.
    fn resize(&mut self, gpu: &GpuShared, width: u32, height: u32) {}

    /// Gather and upload this frame's data.
    fn prepare(
        &mut self,
        world: &mut World,
        gpu: &GpuShared,
        view: &ViewData,
        settings: &RenderSettings,
    ) {
    }

    /// Whether this feature prepares in [`prepare_serial`](Self::prepare_serial) and
    /// [`prepare_shared`](Self::prepare_shared) instead of [`prepare`](Self::prepare). Asked
    /// every frame.
    ///
    /// The shared prepares of all features that say so run at the same time, on several
    /// threads, each with the world borrowed shared: the frame's preparation takes about as
    /// long as the slowest of them instead of their sum (as Unreal calls its scene proxies'
    /// `GetDynamicMeshElements` in parallel, `IsParallelGatherDynamicMeshElementsEnabled`).
    fn prepares_shared(&self) -> bool {
        false
    }

    /// The short part of a shared prepare that needs the world mutably, run first, one
    /// feature after another: create `QueryState`s (`world.query()`) and resources. Keep it
    /// short; the work goes in [`prepare_shared`](Self::prepare_shared).
    fn prepare_serial(
        &mut self,
        world: &mut World,
        gpu: &GpuShared,
        view: &ViewData,
        settings: &RenderSettings,
    ) {
    }

    /// Gather and upload this frame's data, reading the world shared, beside the other features
    /// that prepare shared (on another thread). Iterate queries made in
    /// [`prepare_serial`](Self::prepare_serial) with `QueryState::iter(world)` (or
    /// [`crate::features::iter_since`] for change ticks of the feature's own); what the world
    /// should get (diagnostics, resources) goes in `out`, applied after all of them finish.
    /// `gpu` is shared by all of them at once: its caches and the upload budget lock inside.
    fn prepare_shared(
        &mut self,
        world: &World,
        gpu: &GpuShared,
        view: &ViewData,
        settings: &RenderSettings,
        out: &mut PrepareOut,
    ) {
    }

    /// The part of the frame's preparation that reads no world: cull, sort, build draw lists
    /// and write buffers from what `prepare` copied out of the world. Runs after every
    /// feature's `prepare` and before `compute`, on the render thread when the renderer is
    /// pipelined, so the simulation of the next frame overlaps it (pipelined-rendering.md, as
    /// Unreal's scene proxies and Bevy's prepare after extract). `diagnostics` reach the
    /// world's `Diagnostics` with the frame's other `render.*` metrics.
    fn prepare_frame(
        &mut self,
        gpu: &GpuShared,
        view: &ViewData,
        settings: &RenderSettings,
        diagnostics: &mut Diagnostics,
    ) {
    }

    /// Tell the ray scene what this feature has for rays to hit: its geometries
    /// ([`RaySceneOut::geometry`]) and where they stand ([`RaySceneOut::place`]), and what
    /// left ([`RaySceneOut::remove`]). Called once a frame after every feature's
    /// [`prepare_frame`](Self::prepare_frame), on the render thread, without the world; only
    /// on devices that trace rays on their own hardware ([`GpuShared::ray_queries`]) and
    /// while the ray scene is on. The scene keeps what it was told: a feature says what
    /// changed, and looks at everything again when `view.epoch` changes.
    fn ray_scene(&mut self, _gpu: &GpuShared, _view: &RayView, _out: &mut RaySceneOut<'_>) {}

    /// The version of what this feature draws into the ground colour map, or `None` when it
    /// draws nothing there (`trial_cut_more::RAY_GROUND_MAP`, `ray_scene/ground.rs`): the
    /// frame's rays read the map for the `Ground` instances of the features that answer
    /// `Some`, placed or kept, in place of their rows' one colour. Asked once a frame on the
    /// render thread, main view only, just before [`ray_scene`](Self::ray_scene), while the
    /// map is on ([`crate::ray_scene::ground_map_wanted`]). Answer `Some` only once you can
    /// draw (your pipeline and groups made): an empty picture is kept until the version
    /// changes. Change the version whenever your picture would, by what reached the GPU in
    /// world space (an upload or a bake that landed, a patch built again), never for a
    /// camera-relative value nor for a world shift that only moves (the map moves with it). A
    /// change has the map drawn again, at most every 8th frame.
    fn ground_albedo_version(&self) -> Option<u64> {
        None
    }

    /// Draw this feature's albedo, seen from straight above, into the ground colour map: the
    /// base colour only (linear, alpha 1 where drawn), nothing that depends on the eye, the sun
    /// or the time. Called only in a frame whose
    /// [`ground_albedo_version`](Self::ground_albedo_version) was `Some` and that draws the map
    /// again: the main view's, after the ray scene's builds and before its rays. The pass is
    /// the renderer's: group 0 is set to `ctx.frame_group`; the colour target is
    /// [`GroundAlbedoView::FORMAT`], `view.size` texels square, cleared to transparent black;
    /// the depth is `gpu.formats.depth`, cleared to 0 (use `gpu.depth_state(true)`); single
    /// sampled. `view.view_proj` takes camera-relative positions to clip space (reverse-Z,
    /// straight down, row 0 at the least z, column 0 at the least x); cull with
    /// `view.contains_sphere`. Every buffer the call writes (its matrix, its list of what it
    /// draws) must be one no other pass of the frame reads: the frame is one submit, so a
    /// write here lands before every pass of it.
    fn draw_ground_albedo(
        &mut self,
        pass: &mut wgpu::RenderPass<'_>,
        view: &GroundAlbedoView,
        ctx: &FrameContext,
    ) {
    }

    /// Record compute or offscreen work before the scene is drawn.
    fn compute(&mut self, encoder: &mut wgpu::CommandEncoder, ctx: &FrameContext) {}

    /// [`compute`](Self::compute) for a feature whose work the GPU profile should show in
    /// parts: `part` starts a pass of that name there (the renderer has started
    /// "compute <name>" before the call). The renderer calls this one.
    fn compute_parts(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        ctx: &FrameContext,
        part: &mut dyn FnMut(&mut wgpu::CommandEncoder, &'static str),
    ) {
        let _ = part;
        self.compute(encoder, ctx);
    }

    /// The cloud shadow map this feature draws this frame, if any (the weather module's clouds;
    /// see [`crate::cloud_shadows`]). Called every frame after `prepare`. When it returns a
    /// request, `compute` gets the map, placed around the camera, in `ctx.cloud_shadows`, and
    /// everything the sun lights is shaded by it. The first feature (in `order`) that asks
    /// gets it. Nothing asks by default: the map stays 1 and costs nothing.
    fn cloud_shadows(&self) -> Option<CloudShadowRequest> {
        None
    }

    /// Draw into the environment map (equirectangular, radiance not pre-exposed).
    fn draw_environment(&self, pass: &mut wgpu::RenderPass<'_>, ctx: &FrameContext) {}

    /// Draw depth into shadow cascade `cascade` (cull with `ctx.view.cascades`), or into the
    /// sky occlusion map when `cascade == SKY_OCCLUSION_VIEW` (cull with
    /// `ctx.view.sky_occlusion.contains_sphere`). Anything that roofs over the ground (rock,
    /// buildings, canopies) should draw into both. Called every frame, on top of the map's
    /// static image (see [`RenderFeature::draw_shadow_static`]): what moves goes here.
    fn draw_shadow(&self, pass: &mut wgpu::RenderPass<'_>, cascade: usize, ctx: &FrameContext) {}

    /// The tiles of shadow map `map` (a cascade, `SKY_OCCLUSION_VIEW` or `FAR_SHADOW_MAP`) this
    /// frame's `draw_shadow` (`draw_far_shadow` for the far map) draws into. **A feature that
    /// draws moving casters must name them here**: a map is put back to its static image only
    /// in the tiles named the frame before, and a map nobody names tiles in is not drawn into
    /// at all. A caster drawn outside its tiles leaves its shadow behind when it moves on.
    /// Add each caster's bounding sphere with [`ShadowTiles::add_sphere`], or answer
    /// [`ShadowTiles::ALL`] for casters spread over the map. Asked after `prepare_frame`,
    /// once or twice a map; nothing by default (`crates/render/tests/shadow_tiles.rs` checks
    /// that every feature in the workspace that draws shadows answers).
    fn shadow_moving(&self, map: usize, ctx: &FrameContext) -> ShadowTiles {
        ShadowTiles::NONE
    }

    /// Draw depth into inset shadow map `inset`: one person's own sun shadow map
    /// (`ctx.view.shadow_insets[inset]`, a millimeter or two per texel; characters week R1).
    /// Draw only the casters [`crate::shadows::ShadowInset::casts`] keeps (the person, what they
    /// wear and hold), with the same pipeline and group 0 layout as `draw_shadow`. The shading
    /// takes the darker of it and the cascades, so a nose, a hat brim or an arm shades the face
    /// and body crisply. Features that draw people implement it; nothing is drawn by default.
    fn draw_inset_shadow(&self, pass: &mut wgpu::RenderPass<'_>, inset: usize, ctx: &FrameContext) {
    }

    /// Draw depth into face `face` of a lamp's cube shadow map
    /// (`ctx.view.lamp_shadows[lamp]`, its faces `faces[face]`, culled with `face_holds`):
    /// the casters in the lamp's reach, with the same pipeline and group 0 layout as
    /// `draw_shadow` (a perspective view, standard depth). Called only on frames the lamp's
    /// faces are drawn again (see [`lamp_shadow_changed`](Self::lamp_shadow_changed)), after
    /// the face is cleared. Nothing is drawn by default: the feature's things cast no lamp
    /// shadows.
    fn draw_lamp_shadow(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        lamp: usize,
        face: usize,
        ctx: &FrameContext,
    ) {
    }

    /// Whether this feature's casters in lamp `lamp`'s reach (`ctx.view.lamp_shadows[lamp]`)
    /// changed since the last frame (one moved, came or went), so its faces must be drawn again.
    /// Asked after `prepare_frame`. A feature that draws moving casters (people) answers true
    /// while they move.
    fn lamp_shadow_changed(&self, lamp: usize) -> bool {
        false
    }

    /// Draw depth into the far shadow map: one coarse map (texels of several meters) around the
    /// camera that gives sun shadows beyond the cascades, out to
    /// `RenderSettings::far_shadow_distance`. Draw only what is big enough to show at that
    /// resolution, culled with `ctx.view.far_shadow.casts(center, radius)`: terrain, mountains,
    /// cliffs, large buildings. Same pipeline and group 0 layout as `draw_shadow`. Features that
    /// don't implement it simply cast no shadows past the cascades. Called every frame, like
    /// `draw_shadow`.
    fn draw_far_shadow(&self, pass: &mut wgpu::RenderPass<'_>, ctx: &FrameContext) {}

    /// Draw the casters that hold still into shadow map `map`'s static image: a cascade
    /// (`0..MAX_CASCADES`, cull with `ctx.view.cascades.sphere_in_square`: the whole square,
    /// whatever the camera looks at), the sky occlusion map (`SKY_OCCLUSION_VIEW`) or the far
    /// map (`FAR_SHADOW_MAP`). Called only on frames the image is drawn again
    /// (`static_redraw` on the map's view); the other frames the image is copied and
    /// `draw_shadow`/`draw_far_shadow` draw on top. So terrain, buildings and still props cost
    /// nothing most frames. A caster that starts moving must leave the image: say so with
    /// [`RenderFeature::shadow_static_changed`].
    fn draw_shadow_static(&self, pass: &mut wgpu::RenderPass<'_>, map: usize, ctx: &FrameContext) {}

    /// Whether what this feature draws into `map`'s static image changed (a caster added,
    /// removed, moved or turned still), so the image must be drawn again. Asked after
    /// `prepare_frame`; the image is drawn again the next frame.
    fn shadow_static_changed(&self, map: usize) -> bool {
        false
    }

    /// Whether casters that turned still join `map`'s static image this frame, drawn into it
    /// with [`draw_shadow_join`](Self::draw_shadow_join) on top of what it holds, rather than
    /// the whole image drawn again. Asked after `prepare_frame`, on frames it isn't drawn again.
    fn shadow_joins(&self, map: usize) -> bool {
        false
    }

    /// The tiles of `map` the casters joining its static image this frame draw into (asked
    /// when [`shadow_joins`](Self::shadow_joins)): the map is put back to the image there.
    /// The whole map unless the feature says.
    fn shadow_join_tiles(&self, map: usize) -> ShadowTiles {
        ShadowTiles::ALL
    }

    /// Draw the casters joining `map`'s static image (see
    /// [`shadow_joins`](Self::shadow_joins)), as [`draw_shadow_static`](Self::draw_shadow_static)
    /// would draw them.
    fn draw_shadow_join(&self, pass: &mut wgpu::RenderPass<'_>, map: usize, ctx: &FrameContext) {}

    /// Draw the depth prepass: opaque geometry with depth writes, returning `PrepassOutput`
    /// (world normal, roughness, motion) into [`GpuShared::prepass_targets`]. Use the same
    /// vertex math as the opaque draw and mark the clip position `@invariant`, so the opaque
    /// pass's depth test (`GreaterEqual`) passes exactly where the prepass drew. Alpha-masked
    /// geometry discards the same pixels as in the opaque pass.
    fn draw_prepass(&self, pass: &mut wgpu::RenderPass<'_>, ctx: &FrameContext) {}

    /// The depth prepass is recorded and `depth` (reverse-Z) holds what it drew. Record work
    /// that tests against it (virtual geometry's occlusion culling) and return true to draw
    /// more into the prepass with [`draw_prepass_late`](Self::draw_prepass_late).
    fn after_prepass(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        depth: &wgpu::TextureView,
        ctx: &FrameContext,
    ) -> bool {
        false
    }

    /// Draw into the depth prepass again (same targets and group 0, contents kept) when some
    /// feature's `after_prepass` returned true: what turned out visible only then.
    fn draw_prepass_late(&self, pass: &mut wgpu::RenderPass<'_>, ctx: &FrameContext) {}

    /// This frame the feature draws in [`prepass_own`](Self::prepass_own) (the frame profiler
    /// then times it apart, as `render.gpu.prepass: <feature> stored`).
    fn has_prepass_own(&self) -> bool {
        false
    }

    /// Record a prepass of the feature's own over the shared prepass's targets, for geometry
    /// that writes more than the shared prepass holds (the meshes' stored material,
    /// mesh_once.rs). Called right after the shared prepass (`late` false: `after_prepass`
    /// comes next and sees its depth) and again after the late prepass when there was one
    /// (`late` true). The pass keeps what the targets hold and binds `targets.group` at 0.
    fn prepass_own(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &PrepassTargets,
        late: bool,
        ctx: &FrameContext,
    ) {
    }

    /// Record work right before the scene pass, once everything shading reads is ready: the
    /// prepass depth (frame binding 12), ambient occlusion, reflections, bounce light and fog,
    /// all bound in `ctx.frame_group`. `motion` is the prepass's motion target: a feature may
    /// draw over it (with a render pass of its own) where it will draw something the prepass
    /// didn't, so temporal anti-aliasing follows that instead of what is behind it (the strand
    /// renderer rasterizes hair here). Called for the main view and extra views.
    fn before_scene(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        motion: &wgpu::TextureView,
        ctx: &FrameContext,
    ) {
    }

    /// Draw into the HDR scene.
    fn draw(&self, phase: RenderPhase, pass: &mut wgpu::RenderPass<'_>, ctx: &FrameContext) {}

    /// Whether the transparent phase needs `scene_color_copy`/`scene_depth_copy`.
    fn needs_scene_copy(&self) -> bool {
        false
    }

    /// Whether this frame draws skin that scatters light under it: pixels its prepass marks
    /// with `prepass_output_subsurface`, whose scene pass leaves specular light in alpha. The
    /// subsurface pass runs after the opaque scene while any feature says so (see
    /// `subsurface.rs`).
    fn needs_subsurface(&self) -> bool {
        false
    }

    /// Post-scatter color (Jimenez et al. 2015, HDRP's "post-scatter" texturing): the color
    /// the subsurface pass multiplies into its pixels' diffuse light after the blur, so
    /// freckles and pores stay sharp and fair skin keeps its tint. Called right before the
    /// blur, only while `needs_subsurface()` and the pass runs (`subsurface_width` above 0, a
    /// perspective view); group 0 is the frame group, as in the scene pass. Draw with
    /// `GpuShared::subsurface_color_target()` and `depth_state(false)`, returning the color
    /// (rgb, alpha 1) where the scene pass lit the skin without it (albedo 1, or the square root
    /// of the albedo here and in the lighting, HDRP's pre-and-post mode). The color applies to
    /// marked pixels only (scatter strength above 0); pixels nobody draws keep 1.
    fn draw_subsurface_color(&self, pass: &mut wgpu::RenderPass<'_>, ctx: &FrameContext) {}

    /// Draw onto the tonemapped LDR image.
    fn overlay(&mut self, encoder: &mut wgpu::CommandEncoder, ctx: &FrameContext) {}

    /// Whether `overlay` also draws in extra views (`ExtraView` cameras, such as an editor's
    /// split scene views), with that view's context (its LDR image, viewport, scene depth copy
    /// and unjittered frame group). Off by default: most overlays are the game's window-wide
    /// UI, drawn once over the main view. Overlays that belong to the scene, such as debug
    /// lines and selection outlines, turn it on.
    fn overlay_in_extra_views(&self) -> bool {
        false
    }

    fn stats(&self) -> FeatureStats {
        FeatureStats::default()
    }

    /// Virtual geometry clusters the camera drew (their triangles are in `stats().triangles`).
    /// Kept out of `FeatureStats` so features in other crates can keep building it field by
    /// field.
    fn clusters_drawn(&self) -> u32 {
        0
    }

    /// Optional JSON describing the feature's state (for `render.stats`).
    fn describe(&self) -> serde_json::Value {
        serde_json::Value::Null
    }
}

/// Features waiting for the GPU to be ready.
#[derive(Resource, Default)]
pub struct PendingRenderFeatures(pub Vec<Box<dyn RenderFeature>>);

/// Adds [`RenderAppExt::add_render_feature`] to [`App`].
pub trait RenderAppExt {
    fn add_render_feature(&mut self, feature: impl RenderFeature) -> &mut Self;
}

impl RenderAppExt for App {
    fn add_render_feature(&mut self, feature: impl RenderFeature) -> &mut Self {
        self.world
            .get_resource_or_init::<PendingRenderFeatures>()
            .0
            .push(Box::new(feature));
        self
    }
}

/// Past this size a [`GrowBuffer`] grows by a quarter instead of doubling.
const GROW_STEP_FROM: u64 = 64 << 20;

/// What a buffer of `capacity` bytes grows to for `size` bytes (more than it holds): the next
/// power of two up to [`GROW_STEP_FROM`], then what is asked or a quarter more than it holds,
/// whichever is more, in whole MiB, so a large buffer isn't mostly empty (a power of two past
/// 256 MB can leave half of it so); no more than `most` unless `size` is.
fn grown_capacity(capacity: u64, size: u64, most: u64) -> u64 {
    let grown = if size > GROW_STEP_FROM {
        const MIB: u64 = 1 << 20;
        size.max(capacity + capacity / 4).div_ceil(MIB) * MIB
    } else {
        size.max(256).next_power_of_two()
    };
    grown.min(most.max(size))
}

/// A GPU buffer that grows when data doesn't fit ([`grown_capacity`]).
pub struct GrowBuffer {
    pub buffer: wgpu::Buffer,
    capacity: u64,
    usage: wgpu::BufferUsages,
    label: &'static str,
}

impl GrowBuffer {
    pub fn new(
        device: &wgpu::Device,
        label: &'static str,
        usage: wgpu::BufferUsages,
        capacity: u64,
    ) -> Self {
        Self::exact(device, label, usage, grown_capacity(0, capacity, u64::MAX))
    }

    fn exact(
        device: &wgpu::Device,
        label: &'static str,
        usage: wgpu::BufferUsages,
        capacity: u64,
    ) -> Self {
        let usage = usage | wgpu::BufferUsages::COPY_DST;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: capacity,
            usage,
            mapped_at_creation: false,
        });
        Self {
            buffer,
            capacity,
            usage,
            label,
        }
    }

    /// What the buffer grows to for `size` bytes, more than it holds ([`grown_capacity`]),
    /// still bindable whole (as storage) where the size allows.
    fn grown_capacity(&self, device: &wgpu::Device, size: u64) -> u64 {
        let limits = device.limits();
        let most = limits
            .max_buffer_size
            .min(limits.max_storage_buffer_binding_size);
        grown_capacity(self.capacity, size, most)
    }

    /// Upload `data`; returns true when the buffer was recreated (rebuild bind groups).
    pub fn write(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, data: &[u8]) -> bool {
        let grown = self.reserve(device, data.len() as u64);
        if !data.is_empty() {
            queue.write_buffer(&self.buffer, 0, data);
        }
        grown
    }

    /// Make room for `size` bytes (contents are lost when it grows); returns true when the
    /// buffer was recreated (rebuild bind groups). For writes through
    /// `Queue::write_buffer_with`, straight into staging memory.
    pub fn reserve(&mut self, device: &wgpu::Device, size: u64) -> bool {
        let grown = size > self.capacity;
        if grown {
            let capacity = self.grown_capacity(device, size);
            *self = Self::exact(device, self.label, self.usage, capacity);
        }
        grown
    }

    pub fn capacity(&self) -> u64 {
        self.capacity
    }

    /// Make room for `size` bytes keeping the first `kept`: a grown buffer gets them by a copy
    /// on the GPU (submitted here), so only new data crosses from the CPU. Needs `COPY_SRC` in
    /// the usage (else what was kept is lost). Returns true when the buffer was recreated.
    pub fn grow_keeping(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: u64,
        kept: u64,
    ) -> bool {
        if size <= self.capacity {
            return false;
        }
        let capacity = self.grown_capacity(device, size);
        let grown = Self::exact(device, self.label, self.usage, capacity);
        let old = std::mem::replace(self, grown);
        let kept = kept.min(old.capacity) & !(wgpu::COPY_BUFFER_ALIGNMENT - 1);
        if kept > 0 && old.usage.contains(wgpu::BufferUsages::COPY_SRC) {
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("grow buffer"),
            });
            encoder.copy_buffer_to_buffer(&old.buffer, 0, &self.buffer, 0, kept);
            queue.submit([encoder.finish()]);
        }
        true
    }
}

#[cfg(test)]
mod grow_buffer_tests {
    use super::grown_capacity;

    const MB: u64 = 1 << 20;

    #[test]
    fn a_large_buffer_grows_a_quarter_at_a_time() {
        let most = u64::MAX;
        // Small ones double, to the next power of two.
        assert_eq!(grown_capacity(256, 1000, most), 1024);
        assert_eq!(grown_capacity(0, 10, most), 256);
        assert_eq!(grown_capacity(32 * MB, 64 * MB, most), 64 * MB);
        // Past 64 MB: what is asked or a quarter more, in whole MiB.
        assert_eq!(grown_capacity(64 * MB, 65 * MB, most), 80 * MB);
        assert_eq!(grown_capacity(64 * MB, 300 * MB + 5, most), 301 * MB);
        // A 300 MB ask is not rounded up to 512 MB.
        assert_eq!(grown_capacity(MB, 300 * MB, most), 300 * MB);
        // No more than the device binds whole, unless the ask itself is more.
        assert_eq!(grown_capacity(200 * MB, 210 * MB, 220 * MB), 220 * MB);
        assert_eq!(grown_capacity(200 * MB, 230 * MB, 220 * MB), 230 * MB);
    }
}

#[cfg(test)]
mod upload_budget_tests {
    use super::UploadBudget;

    const MB: u64 = 1 << 20;

    #[test]
    fn big_items_are_not_starved_by_small_ones() {
        // 16 MB a frame; every frame a small image asks first, then a 64 MB texture.
        let b = UploadBudget::default();
        let mut big_went = None;
        for frame in 0..8 {
            b.begin_frame(16 * MB, None);
            assert!(b.take(1000 + frame, MB, false));
            if b.take(7, 64 * MB, false) {
                big_went = Some(frame);
                break;
            }
        }
        assert_eq!(big_went, Some(0), "the big texture waited");
        // Its overshoot comes off the next frames, but the first new upload still goes.
        b.begin_frame(16 * MB, None);
        assert!(b.take(1, MB, false));
        assert!(!b.take(2, MB, false));
    }

    #[test]
    fn pending_counts_each_item_once_and_edits_always_go() {
        let b = UploadBudget::default();
        b.begin_frame(MB, None);
        assert!(b.take(1, 2 * MB, false));
        // The same image asked by three materials: counted once.
        for _ in 0..3 {
            assert!(!b.take(2, 4 * MB, false));
        }
        assert_eq!(b.pending(), 4 * MB);
        // A new version of a resident mesh goes even with the budget spent.
        assert!(b.take(3, 8 * MB, true));
        assert_eq!(b.uploaded(), 10 * MB);
    }

    #[test]
    fn a_window_of_heavy_uploads_names_what_uploads_every_frame() {
        let b = UploadBudget::default();
        let mut report = None;
        for frame in 0..super::REPORT_FRAMES as u64 {
            b.begin_frame(16 * MB, None);
            // An edited mesh every frame, and some new images now and then.
            assert!(b.take(7, 2 * MB, true));
            if frame % 10 == 0 {
                assert!(b.take(100 + frame, MB, false));
            }
            report = b.report();
            assert_eq!(b.updated(), 2 * MB);
        }
        let report = report.expect("a report after the window");
        assert_eq!(report.frames, super::REPORT_FRAMES);
        assert_eq!(report.items, 13);
        assert_eq!(
            report.top[0],
            (
                7,
                super::REPORT_FRAMES,
                2 * MB * super::REPORT_FRAMES as u64
            )
        );
        assert!(report.top.len() <= 6);
        // Light windows, and loading ones, aren't reported.
        for _ in 0..super::REPORT_FRAMES {
            b.begin_frame(16 * MB, None);
            b.take(8, MB / 4, true);
            assert_eq!(b.report(), None);
        }
        let later = std::time::Instant::now() + std::time::Duration::from_secs(60);
        for _ in 0..super::REPORT_FRAMES {
            b.begin_frame(16 * MB, Some(later));
            b.take(9, 4 * MB, true);
            assert_eq!(b.report(), None);
        }
    }
}

#[cfg(test)]
mod compose_tests {
    use super::compose_shader;

    #[test]
    fn directives_go_above_the_libraries() {
        let source = "// a feature\nenable wgpu_ray_query;\n  enable wgpu_ray_query_vertex_return;\nfn f() {}\n";
        let code = compose_shader(source, true);
        assert!(code.starts_with("enable wgpu_ray_query;\nenable wgpu_ray_query_vertex_return;\n"));
        let directives = code
            .lines()
            .filter(|l| l.trim_start().starts_with("enable "));
        assert_eq!(directives.count(), 2, "each directive once");
        // The source's lines keep their places within it.
        assert!(code.ends_with("// a feature\n\n\nfn f() {}\n"));
        // A source without directives composes as before.
        let plain = compose_shader("fn f() {}\n", true);
        assert!(plain.starts_with(engine_world::GUST_WAVES_WGSL));
        assert!(plain.ends_with("\nfn f() {}\n"));
    }
}
