//! Drawing terrains: quadtree selection, parallel patch building, a pool of GPU vertex
//! slots, shadows, and the ground maps (footprints, wetness, puddles, snow) the shader reads.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Condvar, Mutex};

// (Fixed-seed foldhash: the patches' and still images' maps are looked up thousands of times a
// frame, and SipHash dominated those lookups.)
use bevy_platform::collections::{HashMap, HashSet};
use bytemuck::{Pod, Zeroable};
use engine_core::math::{DAffine3, DQuat, DVec2, DVec3, IVec2, Mat3, UVec2, Vec3};
use engine_core::prelude::*;
use engine_render::features::{
    FeatureStats, FrameContext, GpuShared, GrowBuffer, PrepareOut, RenderFeature, RenderPhase,
};
use engine_render::frame::ViewData;
use engine_render::settings::RenderSettings;
use engine_render::shadows::{FAR_SHADOW_MAP, ShadowTiles};
use engine_render::{
    GroundAlbedoView, RayClass, RayGeometryState, RayKey, RayLook, RaySceneOut, RaySource,
    RaySphere, RayView,
};
use engine_world::{Grid2, SurfaceCell, SurfaceLayers};

use crate::chunk::{
    ChunkSource, QUADS, SKIP_LISTS, SkipCost, TerrainVertex, VERTS_PER_CHUNK, build_chunk,
    chunk_indices_skipping,
};
use crate::cube::NodeKey;
use crate::deform::{DeformationMap, SLOTS};
use crate::far_look::{FarLook, FarLookPages};
use crate::lights::{CityLights, NO_PAGE, NightPages};
use crate::lod::{Lod, SelectInput};
use crate::materials::{self, BakedMaterials, MATERIAL_COUNT};
use crate::paint_map::{PAINT_MAP_HALF_M, PAINT_MAP_TEXEL_M, PaintMap};
use crate::track_map::{TRACK_TEXEL_M, TrackMap};
use crate::wear::{PathWear, TILE, WearSettings};
use crate::{TerrainRuntime, TerrainSettings, Terrains};

const SHADER: &str = include_str!("terrain.wgsl");
const SHADOW_SHADER: &str = include_str!("terrain_shadow.wgsl");

/// Patches per GPU vertex buffer page.
const SLOTS_PER_PAGE: u32 = 256;
/// Frames a patch may go unused before its slot is reused.
const STALE_FRAMES: u64 = 300;
/// Detail of the patches drawn into the far shadow map, relative to the view's.
const FAR_SHADOW_DETAIL: f64 = 0.5;
/// Most [`TerrainSettings::patch_budget`] may raise the detail.
const MAX_BOOST: f64 = 4.0;
/// Most finished patches uploaded to the GPU in one frame (the rest wait for the next).
const MAX_UPLOADS_PER_FRAME: usize = 64;
/// And no more once uploading has taken this long in a frame (ms), after the first few.
const UPLOAD_BUDGET_MS: f64 = 1.5;
/// Patches always uploaded in a frame, whatever the time.
const MIN_UPLOADS_PER_FRAME: usize = 8;
/// Frames over which the weather's surface layers are sent to the GPU again, a band of rows
/// at a time.
const SURFACE_UPLOAD_FRAMES: u32 = 6;
/// Patches a planet keeps queued for the workers at most (the most urgent).
const MAX_QUEUED: usize = 256;
/// A terrain that moved goes on in the ray scene's moving structure until it has held still
/// this many frames (as the mesh feature's things do).
const RAY_STILL_FRAMES: u64 = 90;
/// The rays' ground keeps the view's own detail (what the cascades' still images draw) within
/// this distance of the camera, meters: the 80 m within which pixels are to trace the sun and
/// the 64 m of such a ray (plan-corrected.md of the ray-traced lighting round, step 5).
const RAY_FINE_REACH_M: f64 = 144.0;
/// Beyond [`RAY_FINE_REACH_M`] the rays' ground splits only while closer than this many patch
/// sizes, so no patch there is smaller than a third of its distance: what lies that far is met
/// only by rays that go far, and the whole far reach fits under the cap on patches.
const RAY_FAR_SPLIT: f64 = 1.5;

/// The `TERRAIN_OFF` parts extra views leave out (a lake's mirror is drawn at half resolution
/// and rippled; Unreal's reflection captures and HDRP's planar probes strip the same way):
/// 1 material textures (each material's mean color and roughness instead: about a ninth of
/// the ground's pixel cost at the lake shore), 2 rock's larger scales, 4 parallax relief.
const EXTRA_VIEW_OFF: u32 = 1 | 2 | 4;
/// A drawn patch's children replace it at `split_factor` patch sizes; it takes over from
/// them again only past this many times that, so the detail doesn't flicker back and forth
/// at the boundary (or a patch budget easing up and down).
const MERGE_HYSTERESIS: f64 = 1.15;
/// A moving camera's patches are built ahead along its path, so a fast flight doesn't outrun
/// them (a coarse parent stands in until its children are built): twice the measured time
/// from asking for a patch to drawing it, within these seconds.
const LOOK_AHEAD_S: f64 = 3.0;
const LOOK_AHEAD_MIN_S: f64 = 0.75;
/// But no farther ahead than this, meters.
const LOOK_AHEAD_MAX_M: f64 = 3_000.0;
/// Faster than this the camera jumped (a teleport, a tour stop), meters per second.
const JUMP_SPEED: f64 = 5_000.0;

/// Per-draw data (instance vertex buffer).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct ChunkInstance {
    /// Patch origin relative to the camera, meters.
    origin: [f32; 3],
    /// Index into the planet array.
    planet: u32,
    /// Vertex spacing (m), quadtree level, and the camera distances where the geomorph
    /// toward the parent patch starts and ends (0 = off).
    lod: [f32; 4],
    /// The night glow page the patch samples (see [`NightPages::lookup`]).
    night: [f32; 4],
}

impl ChunkInstance {
    fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
            5 => Float32x3, 6 => Uint32, 7 => Float32x4, 12 => Float32x4
        ];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<ChunkInstance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &ATTRS,
        }
    }
}

/// Most cut-outs the shaders test a pixel against (the nearest to the camera).
const MAX_DRAWN_CUTS: usize = 32;

/// The cut-outs near the camera (uniform). Matches `Cuts` in terrain.wgsl and
/// terrain_shadow.wgsl: for each box three rows taking a camera-relative point to the box's
/// own frame, scaled so the box is the unit cube (inside: every |row · (p, 1)| under 1).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct CutsGpu {
    count: [u32; 4],
    rows: [[f32; 4]; MAX_DRAWN_CUTS * 3],
}

impl CutsGpu {
    /// The nearest [`MAX_DRAWN_CUTS`] of `cuts` (camera-relative center, world rotation, half
    /// extents).
    fn new(mut cuts: Vec<(DVec3, DQuat, DVec3)>) -> Self {
        cuts.sort_by(|a, b| {
            (a.0.length() - a.2.length()).total_cmp(&(b.0.length() - b.2.length()))
        });
        let mut out = Self::zeroed();
        for (i, (center, rotation, half)) in cuts.iter().take(MAX_DRAWN_CUTS).enumerate() {
            for (k, (axis, h)) in [(DVec3::X, half.x), (DVec3::Y, half.y), (DVec3::Z, half.z)]
                .into_iter()
                .enumerate()
            {
                let a = *rotation * axis / h.max(1e-3);
                out.rows[i * 3 + k] = [a.x as f32, a.y as f32, a.z as f32, -a.dot(*center) as f32];
            }
            out.count[0] = i as u32 + 1;
        }
        out
    }
}

/// Ground material info (uniform). Matches `Materials` in terrain.wgsl.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct MaterialsGpu {
    /// Per material: (mean albedo rgb, tile meters), (mean roughness, mean occlusion,
    /// height range m, 0).
    info: [[f32; 4]; 2 * MATERIAL_COUNT],
    /// Textures ready (0/1).
    flags: [f32; 4],
}

impl MaterialsGpu {
    fn from_baked(baked: Option<&BakedMaterials>) -> Self {
        let mut out = Self {
            info: [[0.0; 4]; 2 * MATERIAL_COUNT],
            flags: [0.0; 4],
        };
        for (i, m) in materials::GroundMaterial::ALL.iter().enumerate() {
            let (albedo, rough, occl, height, tile) = baked
                .and_then(|b| b.stats.get(i))
                .map(|s| {
                    (
                        s.mean_albedo,
                        s.mean_roughness,
                        s.mean_occlusion,
                        s.height_m,
                        s.tile_m,
                    )
                })
                .unwrap_or(([0.5; 3], 0.8, 1.0, 0.0, m.tile_m()));
            out.info[2 * i] = [albedo[0], albedo[1], albedo[2], tile];
            out.info[2 * i + 1] = [rough, occl, height, 0.0];
        }
        out.flags[0] = if baked.is_some() { 1.0 } else { 0.0 };
        out
    }
}

/// Per-terrain shading data (storage buffer). Matches `PlanetGpu` in terrain.wgsl.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct PlanetGpu {
    /// Columns of the terrain-local → world rotation.
    rot: [[f32; 4]; 3],
    /// Terrain origin relative to the camera (xyz), base radius (w).
    center: [f32; 4],
    /// lush, dry, soil, rock, sand, snow, dark, ocean, mud, concrete (rgb + unused).
    colors: [[f32; 4]; 10],
    /// snow below °C, rock slope, vegetation (0/1), ocean surface (0/1).
    params: [f32; 4],
    /// sphere (0/1), crater density, largest crater radius, crater seed.
    params2: [f32; 4],
    /// How far the terrain moved in the world since last frame (xyz, for motion vectors).
    motion: [f32; 4],
    /// Regolith scattering (0..1), rayed craters in `rays`, young areas in `young`, smallest
    /// crater radius (m).
    params3: [f32; 4],
    /// Rayed craters: planet-local unit direction of the center (xyz), radius on the ground
    /// (w, meters).
    rays: [[f32; 4]; MAX_RAYED],
    /// Young ground with few craters: planet-local direction of the middle times its youth
    /// (xyz), angular radius (w, radians).
    young: [[f32; 4]; MAX_YOUNG],
    /// Night lights of towns and cities (0..1), the distance from which the world's own
    /// lamps glow from their pages (m), lava glow (cd/m²), melt latitude (rad).
    params4: [f32; 4],
    /// The far look ([`FarLook`](crate::FarLook)): layer in the map array (−1: none), how
    /// strongly it tints the ground up close; the climate goes by the angle from the star
    /// (`Climate::substellar`, 0/1); shore mats (`TerrainPalette::shore_mats`).
    far: [f32; 4],
    /// The far look's mean linear albedo (rgb, unused), farmland (w, `TerrainPalette::farmland`).
    far_mean: [f32; 4],
}

/// Rayed craters per planet the shader draws.
const MAX_RAYED: usize = 8;
/// Young areas per planet the shader thins craters in.
const MAX_YOUNG: usize = 12;

/// Ground maps around the focus (uniform). Matches `Maps` in terrain.wgsl.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable, Default)]
struct MapsGpu {
    /// Deformation grid: origin x/z relative to the camera, cell size, cells per side.
    deform: [f32; 4],
    /// Surface layers grid: origin x/z relative to the camera, cell size, cells per side.
    surface: [f32; 4],
    /// deformation on, surface layers on, LOD debug colors, unused.
    flags: [f32; 4],
    /// Wetness, puddle depth, snow depth and scorch beyond the surface layers' grid.
    far: [f32; 4],
    /// Worn paths window: its corner relative to the camera, cell size.
    wear_origin: [f32; 4],
    /// The window's column axis (world), cells per side.
    wear_u: [f32; 4],
    /// The window's row axis (world), 1 when paths are drawn.
    wear_v: [f32; 4],
    /// The coarse window of paths: its corner relative to the camera, cell size.
    wear_far: [f32; 4],
    /// The hand-made ground's paint map ([`PaintMap`]): texel (0, 0)'s center relative to
    /// the camera, texel size.
    paint_origin: [f32; 4],
    /// Its column axis (world), texels per side.
    paint_u: [f32; 4],
    /// Its row axis (world), 1 when there is a map.
    paint_v: [f32; 4],
    /// The home spot's up (world), unused.
    paint_up: [f32; 4],
    /// Where the deformation grid's window starts in its texture (it wraps around): as a share
    /// of the texture, and in cells.
    deform_base: [f32; 4],
    /// Where the surface layers' grid starts in its texture (it wraps around,
    /// [`SurfaceUpload`]): as a share of the texture, unused.
    surface_base: [f32; 4],
    /// The roads' map around the camera ([`TrackMap`], the paint map texture's third layer):
    /// texel (0, 0)'s center relative to the camera, texel size.
    track_origin: [f32; 4],
    /// Its column axis (world), texels per side.
    track_u: [f32; 4],
    /// Its row axis (world), 1 when there is a map.
    track_v: [f32; 4],
}

/// A print the shader draws sharp. Matches `Print` in terrain.wgsl.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable, Default)]
struct PrintGpu {
    /// Center relative to the deformation grid's corner (x/z), forward (x/z).
    at: [f32; 4],
    /// Half width, half length, depth (m), rim share.
    size: [f32; 4],
    /// Grid depth at the center when pressed, contact kind, cell kind, unused.
    info: [f32; 4],
}

/// A contact kind as `print_distance` in terrain.wgsl numbers it.
fn contact_code(k: engine_world::ContactKind) -> f32 {
    use engine_world::ContactKind as C;
    match k {
        C::Foot => 0.0,
        C::Paw => 1.0,
        C::Hoof => 2.0,
        C::Wheel => 3.0,
        C::Track => 4.0,
        C::Body => 5.0,
    }
}

struct Gpu {
    pipeline: wgpu::RenderPipeline,
    /// The scene pass for extra views (a lake's mirror, a portal): without the parts a
    /// half-resolution, rippled picture can't show ([`EXTRA_VIEW_OFF`]).
    extra_view_pipeline: wgpu::RenderPipeline,
    /// Depth, normals and motion for ambient occlusion, contact shadows and anti-aliasing.
    prepass_pipeline: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    /// The ground once a pixel (`trial_cut::GROUND_ONCE`, terrain.wgsl): the patches drawn in
    /// a pass of the ground's own, for the prepass and to write down what their vertices
    /// carry at each pixel, the triangle over the screen that colors the pixels from that,
    /// its targets' layout as group 2, and the targets while the main view is drawn that way.
    ground_pipeline: wgpu::RenderPipeline,
    /// The same for the patches a cut-out reaches, and the shadow maps' (they discard the
    /// pixels in the boxes, [`crate::cutout`]), with the boxes near the camera.
    ground_cut_pipeline: wgpu::RenderPipeline,
    shadow_cut_pipeline: wgpu::RenderPipeline,
    cuts: wgpu::Buffer,
    once_pipeline: wgpu::RenderPipeline,
    once_layout: wgpu::BindGroupLayout,
    once: Option<OnceTargets>,
    /// Rivers' and lakes' surfaces over their beds (blended, after the opaque scene).
    water_pipeline: wgpu::RenderPipeline,
    /// Its group 2 (the scene's color and depth copies), by the copies it binds.
    water_layout: wgpu::BindGroupLayout,
    water_groups: Vec<([wgpu::TextureView; 2], wgpu::BindGroup)>,
    water_group_now: usize,
    layout: wgpu::BindGroupLayout,
    index: wgpu::Buffer,
    /// First index and count of each of [`SKIP_LISTS`] in `index` (the first is the whole
    /// grid's).
    index_lists: [(u32, u32); SKIP_LISTS.len()],
    instances: GrowBuffer,
    /// Indirect arguments of every draw list, in [`DrawList`] order (multi-draw only).
    draw_args: Option<GrowBuffer>,
    planets: GrowBuffer,
    maps: wgpu::Buffer,
    sampler: wgpu::Sampler,
    deform_tex: Option<(wgpu::Texture, wgpu::TextureView, u32)>,
    /// The two newest prints reaching each deformation cell (Rg16Uint, slot + 1).
    print_ids: Option<(wgpu::Texture, wgpu::TextureView)>,
    /// Print shapes ([`SLOTS`] of them).
    prints: wgpu::Buffer,
    surface_tex: Option<(wgpu::Texture, wgpu::TextureView, u32, u32)>,
    /// Worn paths around the camera (R8, cells per side).
    wear_tex: Option<(wgpu::Texture, wgpu::TextureView, u32)>,
    /// Ground material arrays: albedo + height, normal + roughness + occlusion.
    mat_albedo: wgpu::TextureView,
    mat_normal: wgpu::TextureView,
    mat_info: wgpu::Buffer,
    mat_sampler: wgpu::Sampler,
    /// Resolution of the uploaded material textures (0 = placeholders).
    mat_size: u32,
    /// Resolution and scan folder of the uploaded materials.
    mat_key: Option<(u32, Option<PathBuf>)>,
    /// Materials built from scans.
    mat_scanned: usize,
    /// City lights: the night glow of the world's own lamps.
    night: NightPages,
    /// Planets' looks from afar (see [`FarLook`](crate::FarLook)).
    far_looks: FarLookPages,
    /// The hand-made ground's paint ([`PaintMap`]): paint and tint layers (RGBA8), and the
    /// map's texel (0, 0) center in the overlay's frame, texel size and texels per side.
    paint_tex: (wgpu::Texture, wgpu::TextureView),
    paint_map: Option<([f64; 2], f64, u32)>,
    /// The overlay paint baked or being baked (its function's address), and the bake.
    paint_key: Option<usize>,
    paint_bake: Option<std::thread::JoinHandle<PaintMap>>,
    /// A baked paint map going up a band of rows a frame (32 MB at once was a hitch), and the
    /// next row; the shader uses it once all of it is up.
    paint_upload: Option<(PaintMap, u32)>,
    /// The roads' map in the paint texture's third layer: its texel (0, 0) center in the
    /// overlay's frame, texel size and texels per side; the tracks it was baked from (their
    /// function's address) and the bake under way.
    track_map: Option<([f64; 2], f64, u32)>,
    track_key: Option<usize>,
    track_bake: Option<std::thread::JoinHandle<TrackMap>>,
    group: Option<wgpu::BindGroup>,
}

/// A 3-layer RGBA8 array for a paint map's paint and tint, `size` texels a side (empty until
/// [`write_paint_rows`] fills it; 1×1 without a map), and the roads' map around the camera
/// ([`write_track_map`]).
fn paint_texture(gpu: &GpuShared, size: u32) -> (wgpu::Texture, wgpu::TextureView) {
    let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("terrain paint map"),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 3,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    (tex, view)
}

/// Two `MATERIAL_COUNT`-layer texture arrays (albedo + height in sRGB, normal + roughness +
/// occlusion linear) holding `baked`, or flat 1×1 placeholders.
fn material_arrays(
    gpu: &GpuShared,
    baked: Option<&BakedMaterials>,
) -> (wgpu::TextureView, wgpu::TextureView) {
    let (size, mips) = baked.map(|b| (b.size, b.mip_count)).unwrap_or((1, 1));
    let make = |label: &str, format: wgpu::TextureFormat, data: Option<&Vec<Vec<Vec<u8>>>>| {
        let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: MATERIAL_COUNT as u32,
            },
            mip_level_count: mips,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for layer in 0..MATERIAL_COUNT {
            for mip in 0..mips {
                let w = (size >> mip).max(1);
                let flat = [128u8, 128, 204, 255];
                let bytes: &[u8] = match data {
                    Some(d) => &d[layer][mip as usize],
                    None => &flat,
                };
                gpu.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &tex,
                        mip_level: mip,
                        origin: wgpu::Origin3d {
                            x: 0,
                            y: 0,
                            z: layer as u32,
                        },
                        aspect: wgpu::TextureAspect::All,
                    },
                    bytes,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(w * 4),
                        rows_per_image: Some(w),
                    },
                    wgpu::Extent3d {
                        width: w,
                        height: w,
                        depth_or_array_layers: 1,
                    },
                );
            }
        }
        tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        })
    };
    (
        make(
            "terrain material albedo",
            wgpu::TextureFormat::Rgba8UnormSrgb,
            baked.map(|b| &b.albedo_height),
        ),
        make(
            "terrain material normals",
            wgpu::TextureFormat::Rgba8Unorm,
            baked.map(|b| &b.normal_rough_ao),
        ),
    )
}

struct ChunkGpu {
    slot: u32,
    /// Which upload of its terrain's this is: an edited patch built again keeps its slot.
    stamp: u32,
    origin: DVec3,
    center: DVec3,
    radius: f64,
    spacing: f64,
    /// A river's or lake's surface shows over the patch.
    water: bool,
    skip: SkipCost,
    /// A cut-out reaches the patch ([`crate::cutout`]): drawn with the pipelines that cut.
    cut: bool,
    /// Then its grid without the triangles in a cut-out, for the ray-traced scene (with ray
    /// queries): the index buffer and its count.
    ray_index: Option<(Arc<wgpu::Buffer>, u32)>,
}

/// The ground patches a shadow map's still image holds, each with its upload stamp.
type StillPatches = HashMap<(Entity, NodeKey), u32>;

/// The ground in a shadow map's still image (`trial_cut_more::GROUND_STILL`), one for each
/// cascade and one for the far map. On the frames the image is drawn the ground of the map's
/// whole square goes into it (a walk of its own: the cascades' is the view's without the
/// frustum, the far map's a level coarser); on the others only the patches it doesn't hold
/// are drawn on top (the camera went on and the view chose other levels, or patches
/// arrived). What the image holds of a place at another level stays under them: a patch
/// splits and merges at its parent's shape, and the image is drawn again before the camera
/// has gone 8% of the map's radius (`engine_render::shadows::STATIC_MARGIN`), which keeps
/// the shapes within about a texel of each other. An edited patch built again asks for the
/// image to be drawn again (the old ground must leave it), and so does a top layer grown to
/// half the patches, at most every [`STILL_HOLD`]. An image drawn while the ground was still
/// loading holds parents standing in for their patches, far from their own shape: it is
/// drawn again once the ground is there, and every [`STILL_LOADING`] until then. While a
/// terrain with ground in the map moves, the ground is drawn every frame (the other planets
/// move every frame and cast nothing here).
#[derive(Default)]
struct GroundStill {
    /// The switch is on and no terrain with patches in the map moved since last frame.
    wanted: bool,
    /// The image is drawn this frame, with the ground in it.
    into_image: bool,
    /// What the image holds of the ground (each patch's upload stamp) and when it was drawn.
    /// `None`: no ground, all of it is drawn on top every frame.
    image: Option<(StillPatches, std::time::Instant)>,
    /// The image should be drawn again (`shadow_static_changed`).
    ask: bool,
    /// The terrains' places last frame, and the terrains with patches in the map then.
    poses: HashMap<Entity, u64>,
    casters: HashSet<Entity>,
    /// The terrain last put in `casters` this frame (each terrain's patches come together).
    last_caster: Option<Entity>,
    /// This frame: the map's patches, those of them drawn on top, an edited one seen.
    all: usize,
    top: usize,
    edited: bool,
    /// This frame the map's walk lacks patches (parents stand in), and the image was drawn
    /// on such a frame.
    lacking: bool,
    provisional: bool,
    /// Times the image was drawn with the ground in it (for `describe`).
    drawn: u32,
}

/// A shadow map's still image holds the ground at least this long before an edit or a grown
/// top layer draws it again.
const STILL_HOLD: std::time::Duration = std::time::Duration::from_millis(250);
/// An image drawn while the ground was loading is drawn again this often until it is there.
const STILL_LOADING: std::time::Duration = std::time::Duration::from_secs(1);
/// The far map's place among the feature's [`GroundStill`]s (after the cascades').
const FAR_STILL: usize = engine_render::shadows::MAX_CASCADES;

/// Which [`GroundStill`] holds shadow map `map`'s ground.
fn still_of(map: usize) -> Option<usize> {
    match map {
        engine_render::shadows::FAR_SHADOW_MAP => Some(FAR_STILL),
        c if c < FAR_STILL => Some(c),
        _ => None,
    }
}

impl GroundStill {
    /// Starts a main view's frame at `now`: `on` (the switch, with the map in use), the
    /// terrains' places, and whether the map's still image is drawn this frame.
    fn begin(
        &mut self,
        on: bool,
        poses: &HashMap<Entity, u64>,
        redraw: bool,
        now: std::time::Instant,
    ) {
        let moved = self
            .casters
            .iter()
            .any(|e| poses.get(e) != self.poses.get(e));
        self.wanted = on && !moved;
        self.poses.clone_from(poses);
        self.casters.clear();
        self.last_caster = None;
        self.into_image = self.wanted && redraw;
        self.drawn += self.into_image as u32;
        if redraw {
            self.image = self.wanted.then(|| (HashMap::new(), now));
        }
        (self.all, self.top, self.edited, self.lacking) = (0, 0, false, false);
    }

    /// The map's walk lacks patches this frame: parents are drawn in their place.
    fn lacks(&mut self) {
        self.lacking = true;
    }

    /// A patch for the map this frame (`stamp`: its upload): whether it is drawn, into the
    /// image on the frames the image is drawn and on top of it on the others.
    fn patch(&mut self, id: (Entity, NodeKey), stamp: u32) -> bool {
        self.all += 1;
        if self.last_caster != Some(id.0) {
            self.casters.insert(id.0);
            self.last_caster = Some(id.0);
        }
        let held = match &mut self.image {
            Some((held, _)) if self.wanted => held,
            _ => return true,
        };
        if self.into_image {
            held.insert(id, stamp);
            return true;
        }
        let in_image = held.get(&id);
        self.edited |= in_image.is_some_and(|&s| s != stamp);
        let top = in_image != Some(&stamp);
        self.top += top as usize;
        top
    }

    /// Ends the frame: whether to ask for the image.
    fn end(&mut self, now: std::time::Instant) {
        if self.into_image {
            self.provisional = self.lacking;
        }
        self.ask = match (self.wanted, &self.image) {
            (true, Some((_, at))) => {
                let held = now.duration_since(*at);
                let stale =
                    self.edited || self.top * 2 > self.all || (self.provisional && !self.lacking);
                (stale && held >= STILL_HOLD) || (self.provisional && held >= STILL_LOADING)
            }
            // Into the image, or out of it.
            (true, None) | (false, Some(_)) => true,
            (false, None) => false,
        };
    }
}

struct PlanetState {
    lod: Lod,
    version: u64,
    edits_seen: usize,
    /// Patches uploaded so far (`ChunkGpu::stamp`).
    uploads: u32,
    chunks: HashMap<NodeKey, ChunkGpu>,
    /// Built patches to rebuild in place (edited), nearest first when drained.
    rebuild: Vec<NodeKey>,
    /// Patches being built on the workers or queued for them (see [`PatchWorkers`]).
    building: HashSet<NodeKey>,
    /// When each of them was first asked for.
    asked: HashMap<NodeKey, std::time::Instant>,
    /// Smoothed time from asking for a patch to uploading it (s).
    latency_s: f64,
    /// World position last frame (motion vectors for moving planets).
    last_position: Option<DVec3>,
    /// The shape's rayed craters, packed for the shader.
    rays: [[f32; 4]; MAX_RAYED],
    rayed: usize,
    /// The shape's young areas, packed for the shader.
    young: [[f32; 4]; MAX_YOUNG],
    young_count: usize,
    /// Detail multiplier from [`TerrainSettings::patch_budget`] (1 = none).
    boost: f64,
    /// Terrain-local camera position last frame and when, and its smoothed velocity.
    last_camera: Option<(DVec3, std::time::Instant)>,
    camera_velocity: DVec3,
}

impl PlanetState {
    fn new(t: &TerrainRuntime, src: &ChunkSource) -> Self {
        let mut rays = [[0.0; 4]; MAX_RAYED];
        let mut rayed = 0;
        if src.map.is_sphere() {
            for ((dir, r), slot) in t.config.shape.rayed_craters().into_iter().zip(&mut rays) {
                *slot = [dir.x as f32, dir.y as f32, dir.z as f32, r as f32];
                rayed += 1;
            }
        }
        let mut young = [[0.0; 4]; MAX_YOUNG];
        let mut young_count = 0;
        if src.map.is_sphere() {
            let shape = &t.config.shape;
            for (a, slot) in shape.landforms.young_areas(shape.radius_m).zip(&mut young) {
                let c = a.center * a.youth;
                *slot = [c.x as f32, c.y as f32, c.z as f32, a.angle as f32];
                young_count += 1;
            }
        }
        Self {
            lod: Lod::new(src.map, t.config.height_range(), t.config.finest_spacing_m),
            version: t.version,
            edits_seen: 0,
            uploads: 0,
            chunks: HashMap::new(),
            rebuild: Vec::new(),
            building: HashSet::new(),
            asked: HashMap::new(),
            latency_s: 0.5,
            last_position: None,
            rays,
            rayed,
            young,
            young_count,
            boost: 1.0,
            last_camera: None,
            camera_velocity: DVec3::ZERO,
        }
    }
}

/// What the ground's vertices carry at each pixel of a view (`fs_ground` in terrain.wgsl).
struct OnceTargets {
    size: (u32, u32),
    views: [wgpu::TextureView; ONCE_FORMATS.len()],
    group: wgpu::BindGroup,
}

/// Its targets, in the order of `GroundOut` after the prepass's two and of group 2's bindings
/// from 2 on.
const ONCE_FORMATS: [wgpu::TextureFormat; 6] = [
    wgpu::TextureFormat::Rgba16Float,
    wgpu::TextureFormat::Rgba16Float,
    wgpu::TextureFormat::Rgba16Float,
    wgpu::TextureFormat::Rg32Float,
    wgpu::TextureFormat::Rgba32Uint,
    wgpu::TextureFormat::Rgba8Unorm,
];
/// Bytes a pixel of the ground's pass (the prepass's normals 8 and motion 4, then the six), as
/// wgpu counts them against `Limits::max_color_attachment_bytes_per_sample` (32 unless the
/// GPU gives more), and its color targets.
const ONCE_BYTES: u32 = 64;
const ONCE_TARGETS: u32 = 8;

impl OnceTargets {
    fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, size: (u32, u32)) -> Self {
        let views = ONCE_FORMATS.map(|format| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("terrain ground once"),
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
                binding: 2 + i as u32,
                resource: wgpu::BindingResource::TextureView(view),
            })
            .collect();
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("terrain ground once"),
            layout,
            entries: &entries,
        });
        Self { size, views, group }
    }
}

#[derive(Clone, Copy)]
struct Draw {
    slot: u32,
    instance: u32,
    /// Which of [`SKIP_LISTS`] it is drawn with.
    list: u8,
    /// A cut-out reaches it: drawn with the pipeline that cuts (each list holds these
    /// first, [`split_cut`]).
    cut: bool,
}

/// Where a list's patches a cut-out reaches end (they come first: drawn with the pipeline that
/// discards, they write their depth late, and the patches behind them, drawn after, still
/// meet it early).
fn split_cut(draws: &[Draw]) -> usize {
    draws.partition_point(|d| d.cut)
}

/// `draw_indexed_indirect` arguments (wgpu's `DrawIndexedIndirectArgs` layout).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct DrawArgs {
    index_count: u32,
    instance_count: u32,
    first_index: u32,
    base_vertex: i32,
    first_instance: u32,
}

/// The draw lists, in the order their indirect arguments are written.
#[derive(Clone, Copy)]
enum DrawList {
    Scene,
    Water,
    Shadow(usize),
    FarShadow,
    /// The scene's patches with a night glow page (drawn after `fs_once`).
    Glow,
}

impl DrawList {
    fn index(self) -> usize {
        match self {
            DrawList::Scene => 0,
            DrawList::Water => 1,
            DrawList::Shadow(i) => 2 + i,
            DrawList::FarShadow => 6,
            DrawList::Glow => 7,
        }
    }
}

/// Fixed-size vertex slots in a few large buffers.
#[derive(Default)]
struct SlotPool {
    pages: Vec<wgpu::Buffer>,
    free: Vec<u32>,
    capacity: u32,
    /// The frame's ray scene builds the ground's structures straight from the pages
    /// (`BufferUsages::BLAS_INPUT`, which a device without ray queries refuses).
    blas: bool,
}

impl SlotPool {
    fn alloc(&mut self, device: &wgpu::Device, max: u32) -> Option<u32> {
        if self.free.is_empty() {
            self.grow(device, max);
        }
        self.free.pop()
    }

    /// Add a page of free slots (none past `max`).
    fn grow(&mut self, device: &wgpu::Device, max: u32) {
        if self.capacity + SLOTS_PER_PAGE > max.max(SLOTS_PER_PAGE) {
            return;
        }
        let page = self.pages.len() as u32;
        self.pages
            .push(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("terrain patches"),
                size: (SLOTS_PER_PAGE as usize
                    * VERTS_PER_CHUNK
                    * std::mem::size_of::<TerrainVertex>()) as u64,
                usage: wgpu::BufferUsages::VERTEX
                    | wgpu::BufferUsages::COPY_DST
                    | if self.blas {
                        wgpu::BufferUsages::BLAS_INPUT
                    } else {
                        wgpu::BufferUsages::empty()
                    },
                mapped_at_creation: false,
            }));
        self.capacity += SLOTS_PER_PAGE;
        // Hand out slots low to high.
        self.free
            .extend((page * SLOTS_PER_PAGE..(page + 1) * SLOTS_PER_PAGE).rev());
    }

    fn release(&mut self, slot: u32) {
        self.free.push(slot);
    }

    fn write(&self, queue: &wgpu::Queue, slot: u32, vertices: &[TerrainVertex]) {
        let page = (slot / SLOTS_PER_PAGE) as usize;
        let offset = (slot % SLOTS_PER_PAGE) as usize
            * VERTS_PER_CHUNK
            * std::mem::size_of::<TerrainVertex>();
        queue.write_buffer(
            &self.pages[page],
            offset as u64,
            bytemuck::cast_slice(vertices),
        );
    }

    fn used(&self) -> u32 {
        self.capacity - self.free.len() as u32
    }
}

/// The terrain render feature (added by [`TerrainPlugin`](crate::TerrainPlugin)).
#[derive(Default)]
pub struct TerrainFeature {
    gpu: Option<Gpu>,
    planets: HashMap<Entity, PlanetState>,
    pool: SlotPool,
    draws: Vec<Draw>,
    /// Patches with a river's or lake's surface on them (the water pass).
    water_draws: Vec<Draw>,
    shadow_draws: [Vec<Draw>; 4],
    /// Patches drawn into the far shadow map (big shadows beyond the cascades).
    far_shadow_draws: Vec<Draw>,
    /// The tiles of each map (the cascades, then the far map at [`FAR_STILL`]) the patches
    /// drawn on top of its still image cover.
    shadow_tiles: [ShadowTiles; FAR_STILL + 1],
    /// The ground kept in the shadow maps' still images (`trial_cut_more::GROUND_STILL`): the
    /// cascades', then the far map's ([`FAR_STILL`]).
    stills: [GroundStill; FAR_STILL + 1],
    /// Draw each list's runs of patches on one vertex page with one
    /// `multi_draw_indexed_indirect` (`RenderSettings::multi_draw_indirect`, where the GPU
    /// takes a first instance in indirect draws): a few commands a pass instead of one per
    /// patch.
    multi_draw: bool,
    /// This view draws the ground once a pixel (set in `prepare_shared`): the patches in the
    /// ground's own pass (`prepass_own`), not in the shared prepass or the scene pass.
    once_now: bool,
    /// The patches a night glow page lies on: where it glows, `fs_main` colors them.
    glow_draws: Vec<Draw>,
    /// Where each [`DrawList`]'s arguments start in the indirect buffer.
    list_args: [u32; 8],
    args: Vec<DrawArgs>,
    deform_generation: u64,
    /// The footprint grid the texture holds ([`DeformationMap::epoch`]).
    deform_epoch: u64,
    /// What the weather layers' texture holds ([`SurfaceUpload`]).
    surface: SurfaceUpload,
    /// The paths drawn: terrain, region, window corner (cells), generation.
    wear_window: Option<(Entity, usize, IVec2, IVec2, u64)>,
    wear_frame: u64,
    frame: u64,
    stats: FeatureStats,
    built_last_frame: usize,
    /// Patch builds run on these threads, never in the frame.
    workers: Option<PatchWorkers>,
    /// Patches built and waiting for an upload slot in a later frame.
    finished: Vec<FinishedPatch>,
    /// This frame's view is an extra one (a mirror, a portal): set in `prepare_serial`.
    extra_view: bool,
    /// The lamps, for where the renderer's own lights hand over to the lamp pages (made in
    /// `prepare_serial`, read in `prepare_shared`).
    lamps: Option<QueryState<(&'static engine_render::PointLight, &'static GlobalTransform)>>,
    /// What `prepare_serial` uploaded from resources it changes (the footprints and the worn
    /// paths take their dirty tiles): the maps so far, whether the bind group must be made
    /// again, and the steps timed.
    serial: Option<(MapsGpu, bool, Steps)>,
    /// The ground in the frame's ray scene ([`RenderFeature::ray_scene`]).
    rays: GroundRays,
    /// The ground's albedo for the rays' ground colour map.
    ground_map: GroundMapDraw,
}

/// The ground in the frame's ray scene (`engine_render::ray_scene`, while it is on): each patch
/// a structure of its own, built straight from its slot of a vertex page with the shared index
/// list (its grid and skirts), and one instance of it of class `Ground`. Which patches: the
/// view's walk again without the frustum, within the rays' far reach of the camera
/// (`RenderSettings::ray_far_reach`), at the view's own detail, which is what the cascades'
/// still images draw, within `RAY_FINE_REACH_M` (144 m, where the sun's rays from the traced
/// pixels are to run), and no patch smaller than a third of its distance past it
/// (`RAY_FAR_SPLIT`); the nearest [`RayView::ground_patches`] of all terrains. That
/// walk asks the workers for what it lacks after every other, so the ground behind the camera
/// is built too, and its patches count as seen and stay. A hit takes the air's ground colour
/// (`Atmosphere::ground_color`, what the sky gave for the ground before) until the ground
/// draws a colour map for the rays.
#[derive(Default)]
struct GroundRays {
    /// This frame's patches, nearest first (the main view's, while the scene is wanted).
    patches: Vec<RayPatch>,
    /// The patches placed in the scene, to take out those that leave.
    placed: HashSet<RayKey>,
    /// Each terrain's place when last seen and the frame it last moved (0: never), counted as
    /// [`RayView::frame`].
    poses: HashMap<Entity, (DVec3, DQuat, u64)>,
    /// What a hit on the ground reflects (linear).
    albedo: [f32; 3],
}

/// A patch for the ray scene this frame.
struct RayPatch {
    key: RayKey,
    version: u64,
    slot: u32,
    /// A cut patch's own index list ([`ChunkGpu::ray_index`]).
    index: Option<(Arc<wgpu::Buffer>, u32)>,
    to_world: DAffine3,
    sphere: RaySphere,
    /// From the camera to the patch's bounding sphere, meters.
    distance: f64,
    /// The frame its terrain last moved (0: never).
    moved: u64,
}

impl GroundRays {
    /// Terrain `e` stands at `pos`, `rot` in frame `frame`: the frame it last moved.
    fn moved(&mut self, e: Entity, pos: DVec3, rot: DQuat, frame: u64) -> u64 {
        let last = self.poses.entry(e).or_insert((pos, rot, 0));
        if last.0 != pos || last.1 != rot {
            *last = (pos, rot, frame);
        }
        last.2
    }
}

/// The ray scene's name for patch `key` of terrain `e` (as geometry and as instance).
fn ray_key(e: Entity, key: NodeKey) -> RayKey {
    let node = ((key.level as u64) << 56)
        | ((key.face as u64) << 48)
        | ((key.x as u64 & 0xff_ffff) << 24)
        | (key.y as u64 & 0xff_ffff);
    RayKey(e.to_bits(), node)
}

/// The version of a patch's triangles for the ray scene: a new one at each upload (`stamp`),
/// and another for the same stamp of a terrain's next version (its patches' stamps start
/// again).
fn ray_version(terrain_version: u64, stamp: u32) -> u64 {
    terrain_version.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ stamp as u64
}

/// The frame from which a patch of a terrain that last moved in frame `moved` holds still (0:
/// it never moves), as the mesh feature has it: what moved only with a world shift the scene
/// followed (`shifted`) holds still, unless the scene has it already (`placed`), which tells a
/// move of the terrain's own from the shift's.
fn ray_still_from(moved: u64, shifted: u64, placed: bool) -> u64 {
    if moved == 0 || (moved == shifted && !placed) {
        0
    } else {
        moved + RAY_STILL_FRAMES
    }
}

/// `TERRAIN_OFF` for the ground colour map: the material means, no rock's larger scales, no
/// parallax ([`EXTRA_VIEW_OFF`]), and `OFF_GROUND_MAP` (terrain.wgsl: the albedo alone, with
/// nothing that depends on the eye, the sun or the time).
const GROUND_MAP_OFF: u32 = EXTRA_VIEW_OFF | 1024;

/// The ground's albedo seen from straight above, which the frame's rays read where they hit
/// the ground (`trial_cut_more::RAY_GROUND_MAP`, step 11 of the ray-traced lighting round; the
/// renderer owns the map, [`GroundAlbedoView`]), in place of the air's one ground colour
/// (`GroundRays::albedo`). The patches over the map's square are drawn through its view with
/// `fs_ground_map` (terrain.wgsl), morph off, when the renderer asks
/// ([`RenderFeature::draw_ground_albedo`]). Which patches: from each casting terrain's roots
/// down, the children of a patch while those the square needs are resident and their
/// vertices still at least a texel apart (so 0.75 to 1.5 m, a quad to a texel or two), within
/// [`GroundAlbedoView::REACH_FROM_EYE_M`] of the camera along x and z and the map's depth
/// ([`GroundAlbedoView::HALF_DEPTH_M`]) along y (the map's square wherever its centre stands).
/// A child outside the square never holds the descent back: on a round planet the LOD leaves
/// the children behind the horizon unbuilt. It draws what the other walks keep resident: it
/// asks for nothing and marks nothing seen, so where only coarser patches are there it draws
/// those (the paint map goes per pixel on them, as in the view). The version
/// ([`RenderFeature::ground_albedo_version`]) goes over what reaches the GPU in world space,
/// for the terrains with a patch in the square only (the other planets move every frame): the
/// patches and their uploads, each such terrain's data but its camera-relative place and its
/// own moves (a world shift moves them all, and the map follows it itself); the weather's
/// layers, the worn paths as the main view's window holds them, the paint map once all of it
/// is up, the materials; the trees' reach in the rays and the switches the shader reads. Not
/// the footprints, the wind or the time, which the map leaves out (terrain.wgsl,
/// `ground_map_on`).
#[derive(Default)]
struct GroundMapDraw {
    /// What the map may draw this frame (the main view's walk).
    patches: Vec<MapPatch>,
    /// The version over it (`None`: nothing to draw, or nothing to draw with yet).
    version: Option<u64>,
    /// `RenderSettings::ray_caster_reach` this frame: the canopy starts past it in the map.
    reach: f32,
    /// Each terrain's place when last seen and how often it moved by itself while the map was
    /// wanted, and the world shifts read so far.
    poses: HashMap<Entity, (DVec3, DQuat, u64)>,
    shifts: bevy_ecs::message::MessageCursor<engine_world::WorldShift>,
    gpu: Option<GroundMapPass>,
}

/// A patch the ground colour map may draw, world space (the map's camera is the main view's,
/// known when it draws).
struct MapPatch {
    origin: DVec3,
    center: DVec3,
    radius: f32,
    planet: u32,
    slot: u32,
    spacing: f32,
    level: u8,
}

/// The ground colour map's view (uniform). Matches `GroundMapView` in terrain.wgsl.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct GroundMapGpu {
    view_proj: [[f32; 4]; 4],
    /// Its centre relative to the camera (x, z), the trees' reach in the rays (m), unused.
    center: [f32; 4],
}

/// The map's pipeline (made once the map is first wanted), its view as group 2, and its own
/// instances: buffers that only the map's pass reads (the call writes them, and the frame is
/// one submit).
struct GroundMapPass {
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    group: wgpu::BindGroup,
    instances: GrowBuffer,
}

impl GroundMapDraw {
    /// A new frame of the main view: count, for each terrain, whether it moved by itself since
    /// the last one (a world shift in between moves them all).
    fn begin(&mut self, world: &World, terrains: &Terrains, on: bool) {
        use bevy_ecs::message::Messages;
        let shift = world
            .get_resource::<Messages<engine_world::WorldShift>>()
            .and_then(|m| self.shifts.read(m).copied().reduce(|a, b| a.then(&b)));
        self.patches.clear();
        self.version = None;
        if !on {
            self.poses.clear();
            return;
        }
        self.poses.retain(|e, _| terrains.entries.contains_key(e));
        for (e, t) in &terrains.entries {
            let moves = self.poses.get(e).map_or(0, |&(p, q, moves)| {
                let (p, q) = shift.map_or((p, q), |s| (s.point(p), (s.rotation * q).normalize()));
                let moved = (t.position - p).length() > 1e-3 || t.rotation.angle_between(q) > 1e-6;
                moves + u64::from(moved)
            });
            self.poses.insert(*e, (t.position, t.rotation, moves));
        }
    }

    /// How often terrain `e` moved by itself while the map was wanted.
    fn moves(&self, e: Entity) -> u64 {
        self.poses.get(&e).map_or(0, |p| p.2)
    }
}

/// The patches of `chunks` (a terrain's resident ones, `lod` its tree) the ground colour map
/// draws ([`GroundMapDraw`]) within `inside` (a terrain-local bounding sphere): a texel or two
/// between vertices at most. A patch's children are taken while every child the map needs is
/// resident. One outside the square (as the LOD bounds it, or would) does not count, nor one
/// behind the horizon from `eye` (terrain-local), which the view's walk never builds: on a
/// planet the patch beside the eye's is hundreds of km across from level 3 on, its bounding
/// sphere holds the eye, and it would keep a patch thousands of km across in the map.
fn ground_map_walk(
    lod: &Lod,
    chunks: &HashMap<NodeKey, ChunkGpu>,
    eye: DVec3,
    inside: &dyn Fn(DVec3, f64) -> bool,
) -> Vec<NodeKey> {
    let texel = GroundAlbedoView::TEXEL_M as f64;
    let mut out = Vec::new();
    let mut stack: Vec<NodeKey> = (0..lod.map.roots()).map(NodeKey::root).collect();
    while let Some(key) = stack.pop() {
        let Some(c) = chunks.get(&key) else {
            continue;
        };
        if !inside(c.center, c.radius) {
            continue;
        }
        // (A child's bounds as the LOD's walk takes them: its own, or estimated from its
        // parent's heights.)
        let heights = lod
            .nodes
            .get(&key)
            .map_or(lod.height_range, |b| (b.min_height, b.max_height));
        let needed = |k: &NodeKey| {
            let b = lod
                .nodes
                .get(k)
                .copied()
                .unwrap_or_else(|| lod.estimate(*k, heights.0, heights.1));
            inside(b.center, b.radius) && !lod.behind_horizon_from(*k, &b, eye)
        };
        let children = key.children();
        if c.spacing * 0.5 >= texel
            && children
                .iter()
                .all(|k| chunks.contains_key(k) || !needed(k))
        {
            // (Those not resident are passed over when popped.)
            stack.extend(children);
        } else {
            out.push(key);
        }
    }
    out
}

/// The weather's surface layers on the GPU (wetness, puddles, snow, scorch: a grid that
/// follows the focus, `engine_world::SurfaceLayers`). The texture wraps around, as a clipmap's
/// does (Asirvatham and Hoppe, "Terrain Rendering Using GPU-Based Geometry Clipmaps", GPU Gems
/// 2, ch. 2): when the grid moves, its cells keep their texels and only the strips that came
/// into it are sent. The rest goes a band of rows a frame ([`SURFACE_UPLOAD_FRAMES`]), and only
/// where a value changed, so neither the weather's slow changes nor flying cost a spike.
#[derive(Default)]
struct SurfaceUpload {
    /// The grid's origin when last sent.
    origin: Option<DVec2>,
    /// The texel of the grid's cell (0, 0).
    base: UVec2,
    /// The half floats in the texture, texel by texel (4 a texel).
    sent: Vec<u16>,
    /// The bits of the four `f32`s each texel's halves were converted from, texel by texel.
    /// `sent[4 t..4 t + 4]` is always their `f16_bits` (all zero to begin with: +0.0, whose
    /// halves are 0), so a cell whose bits are still these needs no conversion: on dry or
    /// settled ground a band of 86 x 512 cells is a compare a cell instead of four conversions.
    src: Vec<[u32; 4]>,
    /// The next band's first texel row.
    row: u32,
    /// Wetness and snow depth beyond the grid (see [`beyond_grid`]).
    far: [f32; 2],
    /// Texel rectangles sent so far (the ground colour map's version counts them).
    writes: u64,
    /// The world shifts read so far: one that only moves carries `origin` with the grid's.
    shifts: bevy_ecs::message::MessageCursor<engine_world::WorldShift>,
}

impl SurfaceUpload {
    /// A world shift that only moves carries the weather's grid with its cells as they are
    /// (engine_world's shift.rs), so it carries what was sent too, and nothing is sent again;
    /// a shift that turns has the grid sampled again, which [`Self::refresh`] follows.
    fn follow(&mut self, s: &engine_world::WorldShift) {
        if s.is_translation_only()
            && let Some(o) = &mut self.origin
        {
            *o += DVec2::new(s.translation.x, s.translation.z);
        }
    }

    fn update(
        &mut self,
        g: &Grid2<SurfaceCell>,
        fresh: bool,
        tex: &wgpu::Texture,
        queue: &wgpu::Queue,
    ) {
        let w = g.width;
        for [x, y, cw, ch] in self.refresh(g, fresh) {
            self.writes += 1;
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x, y, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                bytemuck::cast_slice(&self.sent),
                wgpu::TexelCopyBufferLayout {
                    offset: ((y * w + x) * 8) as u64,
                    bytes_per_row: Some(w * 8),
                    rows_per_image: Some(ch),
                },
                wgpu::Extent3d {
                    width: cw,
                    height: ch,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    /// Bring `sent` up to date for this frame; the texel rectangles to send (x, y, w, h).
    fn refresh(&mut self, g: &Grid2<SurfaceCell>, fresh: bool) -> Vec<[u32; 4]> {
        let (w, h) = (g.width, g.height);
        if w == 0 || h == 0 {
            return Vec::new();
        }
        // The move in whole cells, if it keeps some of the grid.
        let shift = self.origin.and_then(|o| {
            let s = (g.origin - o) / g.cell as f64;
            let r = s.round();
            ((s - r).abs().max_element() < 1e-3 && r.x.abs() < w as f64 && r.y.abs() < h as f64)
                .then(|| IVec2::new(r.x as i32, r.y as i32))
        });
        let n = (w * h) as usize * 4;
        let mut rects: Vec<[u32; 4]> = Vec::new();
        match shift {
            Some(d) if !fresh && self.sent.len() == n => {
                if d != IVec2::ZERO {
                    self.base = UVec2::new(
                        (self.base.x as i32 + d.x).rem_euclid(w as i32) as u32,
                        (self.base.y as i32 + d.y).rem_euclid(h as i32) as u32,
                    );
                    self.origin = Some(g.origin);
                    // The columns and rows that came in (grid cells), as texel spans.
                    let span = |d: i32, size: u32, base: u32| -> Option<(u32, u32)> {
                        let (from, len) = if d > 0 {
                            (size - d as u32, d as u32)
                        } else if d < 0 {
                            (0, (-d) as u32)
                        } else {
                            return None;
                        };
                        Some(((from + base) % size, len))
                    };
                    if let Some((x0, len)) = span(d.x, w, self.base.x) {
                        self.convert(g, [x0, 0, len, h]);
                        split_wrap(x0, len, w, |x, cw| rects.push([x, 0, cw, h]));
                    }
                    if let Some((y0, len)) = span(d.y, h, self.base.y) {
                        self.convert(g, [0, y0, w, len]);
                        split_wrap(y0, len, h, |y, ch| rects.push([0, y, w, ch]));
                    }
                }
                let band = h.div_ceil(SURFACE_UPLOAD_FRAMES);
                let (y0, y1) = (self.row, (self.row + band).min(h));
                self.row = if y1 >= h { 0 } else { y1 };
                if self.convert(g, [0, y0, w, y1 - y0]) {
                    rects.push([0, y0, w, y1 - y0]);
                }
                if self.row == 0 {
                    self.far = beyond_grid(g);
                }
            }
            _ => {
                self.origin = Some(g.origin);
                self.base = UVec2::ZERO;
                self.row = 0;
                self.sent.clear();
                self.sent.resize(n, 0);
                self.src.clear();
                self.src.resize(n / 4, [0; 4]);
                self.convert(g, [0, 0, w, h]);
                rects.push([0, 0, w, h]);
                self.far = beyond_grid(g);
            }
        }
        rects
    }

    /// Convert the grid's cells in a rectangle of texels (it may wrap around) into `sent`.
    /// True when any changed. A cell with the bits its texel was last converted from (`src`)
    /// is skipped: the same bits give the same halves, which `sent` holds already.
    fn convert(&mut self, g: &Grid2<SurfaceCell>, [x0, y0, cw, ch]: [u32; 4]) -> bool {
        let (w, h) = (g.width, g.height);
        let base = self.base;
        let mut changed = false;
        for ty in (y0..y0 + ch).map(|y| y % h) {
            let gy = (ty + h - base.y) % h;
            let row = &g.data[(gy * w) as usize..((gy + 1) * w) as usize];
            // The texel columns x0.. (wrapping at w) in runs that are runs of grid columns
            // too: texel tx holds grid column (tx + w - base.x) % w.
            let (mut tx, mut left) = (x0 % w, cw);
            while left > 0 {
                let gx = (tx + w - base.x) % w;
                let run = left.min(w - tx).min(w - gx);
                let at = (ty * w + tx) as usize;
                let cells = &row[gx as usize..(gx + run) as usize];
                let srcs = &mut self.src[at..at + run as usize];
                let sent = &mut self.sent[at * 4..(at + run as usize) * 4];
                for ((c, src), out) in cells.iter().zip(srcs).zip(sent.as_chunks_mut::<4>().0) {
                    let bits = [
                        c.wetness.to_bits(),
                        c.puddle_m.to_bits(),
                        c.snow_m.to_bits(),
                        c.scorch.to_bits(),
                    ];
                    if *src == bits {
                        continue;
                    }
                    *src = bits;
                    let half = [
                        f16_bits(c.wetness),
                        f16_bits(c.puddle_m),
                        f16_bits(c.snow_m),
                        f16_bits(c.scorch),
                    ];
                    if *out != half {
                        out.copy_from_slice(&half);
                        changed = true;
                    }
                }
                tx = (tx + run) % w;
                left -= run;
            }
        }
        changed
    }
}

/// `f(start, len)` for the one or two runs a span of `len` from `start` takes in `0..size`
/// (it wraps around).
fn split_wrap(start: u32, len: u32, size: u32, mut f: impl FnMut(u32, u32)) {
    let first = len.min(size - start);
    f(start, first);
    if len > first {
        f(0, len - first);
    }
}

/// How wet and snowy the ground is beyond the weather's grid around the player: like the open
/// ground along the grid's rim. The upper quartile of its last few cells, so shelters, fires
/// and the strip a move has just uncovered (empty until the weather fills it) don't count.
fn beyond_grid(g: &Grid2<SurfaceCell>) -> [f32; 2] {
    let ring = 4.min(g.width / 2).min(g.height / 2);
    let (mut wet, mut snow) = (Vec::new(), Vec::new());
    for y in 0..g.height {
        let row = &g.data[(y * g.width) as usize..((y + 1) * g.width) as usize];
        let edge_row = y < ring || y >= g.height - ring;
        let (left, rest) = row.split_at(if edge_row { row.len() } else { ring as usize });
        let right = &rest[rest.len() - if edge_row { 0 } else { ring as usize }..];
        for c in left.iter().chain(right) {
            wet.push(c.wetness);
            snow.push(c.snow_m);
        }
    }
    let upper_quartile = |v: &mut Vec<f32>| {
        if v.is_empty() {
            return 0.0;
        }
        let i = v.len() * 3 / 4;
        *v.select_nth_unstable_by(i, f32::total_cmp).1
    };
    [upper_quartile(&mut wet), upper_quartile(&mut snow)]
}

/// IEEE half-precision bits for an `f32` (round to nearest, flush tiny values to zero).
pub fn f16_bits(x: f32) -> u16 {
    let bits = x.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    let mant = bits & 0x7f_ffff;
    if exp <= 0 {
        return sign;
    }
    if exp >= 31 {
        return sign | 0x7c00;
    }
    let m = (mant + 0x1000) >> 13;
    if m & 0x400 != 0 {
        // Mantissa rounding overflowed into the exponent.
        let e = exp + 1;
        if e >= 31 {
            return sign | 0x7c00;
        }
        return sign | ((e as u16) << 10);
    }
    sign | ((exp as u16) << 10) | (m as u16)
}

impl TerrainFeature {
    fn rebuild_group(&mut self, gpu_shared: &GpuShared) {
        let Some(gpu) = self.gpu.as_mut() else {
            return;
        };
        let (Some(deform), Some(ids), Some(surface), Some(wear)) = (
            &gpu.deform_tex,
            &gpu.print_ids,
            &gpu.surface_tex,
            &gpu.wear_tex,
        ) else {
            return;
        };
        gpu.group = Some(
            gpu_shared
                .device
                .create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("terrain"),
                    layout: &gpu.layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: gpu.planets.buffer.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: gpu.maps.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::TextureView(&deform.1),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: wgpu::BindingResource::TextureView(&surface.1),
                        },
                        wgpu::BindGroupEntry {
                            binding: 4,
                            resource: wgpu::BindingResource::Sampler(&gpu.sampler),
                        },
                        wgpu::BindGroupEntry {
                            binding: 5,
                            resource: gpu.mat_info.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 6,
                            resource: wgpu::BindingResource::TextureView(&gpu.mat_albedo),
                        },
                        wgpu::BindGroupEntry {
                            binding: 7,
                            resource: wgpu::BindingResource::TextureView(&gpu.mat_normal),
                        },
                        wgpu::BindGroupEntry {
                            binding: 8,
                            resource: wgpu::BindingResource::Sampler(&gpu.mat_sampler),
                        },
                        wgpu::BindGroupEntry {
                            binding: 9,
                            resource: wgpu::BindingResource::TextureView(&wear.1),
                        },
                        wgpu::BindGroupEntry {
                            binding: 10,
                            resource: wgpu::BindingResource::TextureView(&gpu.night.view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 11,
                            resource: wgpu::BindingResource::TextureView(&ids.1),
                        },
                        wgpu::BindGroupEntry {
                            binding: 12,
                            resource: gpu.prints.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 13,
                            resource: wgpu::BindingResource::TextureView(&gpu.far_looks.view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 14,
                            resource: wgpu::BindingResource::TextureView(&gpu.paint_tex.1),
                        },
                        wgpu::BindGroupEntry {
                            binding: 15,
                            resource: gpu.cuts.as_entire_binding(),
                        },
                    ],
                }),
        );
    }

    /// Swap in the baked ground materials once the background bake is done.
    fn upload_materials(
        &mut self,
        gpu_shared: &GpuShared,
        resolution: u32,
        scans: Option<PathBuf>,
    ) {
        let Some(gpu) = self.gpu.as_mut() else {
            return;
        };
        let key = (resolution.next_power_of_two().max(16), scans);
        if resolution == 0 || gpu.mat_key.as_ref() == Some(&key) {
            return;
        }
        let Some(baked) = materials::shared(resolution, key.1.as_deref()) else {
            return;
        };
        let (albedo, normal) = material_arrays(gpu_shared, Some(&baked));
        gpu.mat_albedo = albedo;
        gpu.mat_normal = normal;
        gpu.mat_size = baked.size;
        gpu.mat_scanned = baked.scanned();
        gpu.mat_key = Some(key);
        gpu_shared.queue.write_buffer(
            &gpu.mat_info,
            0,
            bytemuck::bytes_of(&MaterialsGpu::from_baked(Some(&baked))),
        );
        self.rebuild_group(gpu_shared);
    }

    /// Upload the worn paths around the camera: the window of the nearest region of paths,
    /// moved in whole tiles as the camera goes, and the tiles in it that changed. Two layers:
    /// the cells themselves near the camera, and four times coarser cells (how much of each is
    /// bare path) over a window four times wider, so paths still show from hills and the air.
    /// Returns whether the texture was recreated.
    fn upload_wear(
        &mut self,
        world: &mut World,
        gpu_shared: &GpuShared,
        view: &ViewData,
        maps: &mut MapsGpu,
    ) -> bool {
        let size = world
            .get_resource::<WearSettings>()
            .filter(|s| s.enabled)
            .map(|s| s.window.clamp(64, 4096).next_multiple_of(TILE as u32));
        let (Some(size), Some(terrains)) = (size, world.get_resource::<Terrains>()) else {
            return false;
        };
        let Some((entity, t)) = terrains.nearest(view.origin) else {
            return false;
        };
        let (position, rotation) = (t.position, t.rotation);
        let local = t.to_local(view.origin);
        let Some(mut wear) = world.get_resource_mut::<PathWear>() else {
            return false;
        };
        let cell = wear.cell_m;
        let Some((index, region)) = wear.region_near(entity, local) else {
            wear.dirty.clear();
            return false;
        };
        let (cu, cv) = region.cell_of(local, cell);
        let (anchor, axis_u, axis_v) = (region.anchor, region.axis_u, region.axis_v);
        // Window corners in fine cells, on whole tiles: the near one, and the far one (whose
        // cells are FAR fine cells across, so a tile fills TILE / FAR of them).
        const FAR: i32 = 4;
        let half = size as i32 / 2;
        let snap = |c: f64, span: i32| (c as i32 - span).div_euclid(TILE) * TILE;
        let corner = IVec2::new(snap(cu, half), snap(cv, half));
        let far_corner = IVec2::new(snap(cu, half * FAR), snap(cv, half * FAR));
        let gpu = self.gpu.as_mut().expect("gpu");
        let fresh = gpu.wear_tex.as_ref().is_none_or(|t| t.2 != size);
        if fresh {
            let tex = gpu_shared.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("terrain worn paths"),
                size: wgpu::Extent3d {
                    width: size,
                    height: size,
                    depth_or_array_layers: 2,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let v = tex.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            });
            gpu.wear_tex = Some((tex, v, size));
        }
        let key = (entity, index, corner, far_corner, wear.generation);
        let tex = &gpu.wear_tex.as_ref().expect("texture").0;
        let write = |layer: u32, x0: u32, y0: u32, w: u32, h: u32, data: &[u8]| {
            gpu_shared.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: x0,
                        y: y0,
                        z: layer,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w),
                    rows_per_image: Some(h),
                },
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
        };
        let near_bytes = |tile: Option<&[f32]>| -> Vec<u8> {
            match tile {
                Some(t) => t
                    .iter()
                    .map(|w| (w.clamp(0.0, 1.0) * 255.0).round() as u8)
                    .collect(),
                None => vec![0; (TILE * TILE) as usize],
            }
        };
        // A tile's share of bare path in each coarse cell (the shader's bare range of wear).
        let far_bytes = |tile: Option<&[f32]>| -> Vec<u8> {
            let n = TILE / FAR;
            let mut out = vec![0u8; (n * n) as usize];
            if let Some(t) = tile {
                for y in 0..n {
                    for x in 0..n {
                        let mut sum = 0.0;
                        for j in 0..FAR {
                            for i in 0..FAR {
                                let w = t[((y * FAR + j) * TILE + x * FAR + i) as usize];
                                let k = ((w - 0.45) / 0.4).clamp(0.0, 1.0);
                                sum += k * k * (3.0 - 2.0 * k);
                            }
                        }
                        out[(y * n + x) as usize] =
                            (sum / (FAR * FAR) as f32 * 255.0).round() as u8;
                    }
                }
            }
            out
        };
        // Where a tile lands in each layer, in texels, if it is inside the window.
        let n = TILE / FAR;
        let place = |k: IVec2| {
            let o = k * TILE - corner;
            let fo = (k * TILE - far_corner) / FAR;
            let inside = |o: IVec2, w: i32| {
                o.x >= 0 && o.y >= 0 && o.x + w <= size as i32 && o.y + w <= size as i32
            };
            (inside(o, TILE).then_some(o), inside(fo, n).then_some(fo))
        };
        if fresh || self.wear_window != Some(key) {
            // The whole window.
            let mut near = vec![0u8; (size * size) as usize];
            let mut far = vec![0u8; (size * size) as usize];
            let blit = |dst: &mut [u8], o: IVec2, w: i32, src: &[u8]| {
                for row in 0..w {
                    let at = ((o.y + row) * size as i32 + o.x) as usize;
                    dst[at..at + w as usize]
                        .copy_from_slice(&src[(row * w) as usize..((row + 1) * w) as usize]);
                }
            };
            for k in region.tile_keys() {
                let (o, fo) = place(k);
                if let Some(o) = o {
                    blit(&mut near, o, TILE, &near_bytes(region.tile(k)));
                }
                if let Some(fo) = fo {
                    blit(&mut far, fo, n, &far_bytes(region.tile(k)));
                }
            }
            write(0, 0, 0, size, size, &near);
            write(1, 0, 0, size, size, &far);
            self.wear_window = Some(key);
            self.wear_frame = self.frame;
            wear.dirty.clear();
        } else if self.frame >= self.wear_frame + 4 && !wear.dirty.is_empty() {
            // Tiles that changed (and empty ones that healed away).
            self.wear_frame = self.frame;
            let dirty: Vec<_> = wear.dirty.drain().collect();
            let Some((_, region)) = wear.region_near(entity, local) else {
                return fresh;
            };
            for (e, i, k) in dirty {
                if e != entity || i != index {
                    continue;
                }
                let (o, fo) = place(k);
                if let Some(o) = o {
                    let t = TILE as u32;
                    write(0, o.x as u32, o.y as u32, t, t, &near_bytes(region.tile(k)));
                }
                if let Some(fo) = fo {
                    let t = n as u32;
                    write(
                        1,
                        fo.x as u32,
                        fo.y as u32,
                        t,
                        t,
                        &far_bytes(region.tile(k)),
                    );
                }
            }
        }
        let rel_of = |c: IVec2| {
            let l =
                anchor + axis_u * (c.x as f64 * cell as f64) + axis_v * (c.y as f64 * cell as f64);
            position + rotation * l - view.origin
        };
        let (rel, far_rel) = (rel_of(corner), rel_of(far_corner));
        let (u, v) = (rotation * axis_u, rotation * axis_v);
        maps.wear_origin = [rel.x as f32, rel.y as f32, rel.z as f32, cell];
        maps.wear_u = [u.x as f32, u.y as f32, u.z as f32, size as f32];
        maps.wear_v = [v.x as f32, v.y as f32, v.z as f32, 1.0];
        maps.wear_far = [
            far_rel.x as f32,
            far_rel.y as f32,
            far_rel.z as f32,
            cell * FAR as f32,
        ];
        fresh
    }

    /// Bake the hand-made ground's paint into a map when a terrain's overlay is painted (on
    /// worker threads), upload it when done, and place its window. True when the texture is
    /// new (the bind group must be made again).
    fn upload_paint_map(
        &mut self,
        world: &World,
        gpu_shared: &GpuShared,
        view: &ViewData,
        maps: &mut MapsGpu,
    ) -> bool {
        let gpu = self.gpu.as_mut().expect("gpu");
        let terrains = world.get_resource::<Terrains>();
        // The first terrain with a painted overlay on a sphere.
        let painted = terrains.and_then(|ts| {
            ts.entries.values().find_map(|t| {
                let o = t.config.shape.overlay.as_ref().filter(|o| !o.flat)?;
                Some((t, o, o.paint.clone()?))
            })
        });
        let Some((t, overlay, paint)) = painted else {
            return false;
        };
        let key = Arc::as_ptr(&paint) as *const () as usize;
        let mut fresh = false;
        if gpu.paint_key != Some(key) {
            match gpu.paint_bake.take() {
                Some(job) if job.is_finished() => {
                    if let Ok(map) = job.join() {
                        engine_core::log::info!(
                            "terrain: paint map of the hand-made ground, {}² texels of {} m",
                            map.size,
                            map.texel_m
                        );
                        gpu.paint_tex = paint_texture(gpu_shared, map.size);
                        gpu.paint_map = None;
                        gpu.track_map = None;
                        gpu.paint_key = Some(key);
                        gpu.paint_upload = Some((map, 0));
                        fresh = true;
                    }
                }
                Some(job) => gpu.paint_bake = Some(job),
                None => {
                    let (radius, blend) = (overlay.radius_m, overlay.blend_m);
                    gpu.paint_bake = Some(
                        std::thread::Builder::new()
                            .name("terrain-paint-map".into())
                            .spawn(move || {
                                PaintMap::bake_paint(
                                    &paint,
                                    radius,
                                    blend,
                                    PAINT_MAP_HALF_M,
                                    PAINT_MAP_TEXEL_M,
                                )
                            })
                            .expect("spawn the paint map bake"),
                    );
                }
            }
        }
        if let Some((map, row)) = gpu.paint_upload.take() {
            let next = (row + PAINT_ROWS_PER_FRAME).min(map.size);
            write_paint_rows(gpu_shared, &gpu.paint_tex.0, &map, row..next);
            if next < map.size {
                gpu.paint_upload = Some((map, next));
            } else {
                gpu.paint_map = Some((map.min, map.texel_m, map.size));
            }
        }
        let Some((min, texel, size)) = gpu.paint_map.filter(|_| gpu.paint_key == Some(key)) else {
            return fresh;
        };
        // The overlay's frame: planet-local = R⁻¹ (home − T); world = position + rotation ·
        // planet-local.
        let to_local = overlay.rotation.inverse();
        let world_of =
            |home: DVec3| t.position + t.rotation * (to_local * (home - overlay.translation));
        let axis = |d: DVec3| t.rotation * (to_local * d);
        let corner = world_of(DVec3::new(min[0], 0.0, min[1])) - view.origin;
        let (u, v, up) = (axis(DVec3::X), axis(DVec3::Z), axis(DVec3::Y));
        maps.paint_origin = [
            corner.x as f32,
            corner.y as f32,
            corner.z as f32,
            texel as f32,
        ];
        maps.paint_u = [u.x as f32, u.y as f32, u.z as f32, size as f32];
        maps.paint_v = [v.x as f32, v.y as f32, v.z as f32, 1.0];
        maps.paint_up = [up.x as f32, up.y as f32, up.z as f32, 0.0];

        // The roads' map: baked around the camera once the paint map is up (in its texture),
        // and again when the camera has gone a quarter of the window from its middle.
        let Some(tracks) = t.config.shape.overlay_tracks.clone() else {
            return fresh;
        };
        let track_key = Arc::as_ptr(&tracks.0) as *const () as usize;
        if gpu.track_key != Some(track_key) {
            gpu.track_map = None;
            gpu.track_key = Some(track_key);
        }
        // The camera in the overlay's frame.
        let home = overlay.translation
            + overlay.rotation * (t.rotation.inverse() * (view.origin - t.position));
        let eye = [home.x, home.z];
        let window = size as f64 * TRACK_TEXEL_M;
        if let Some(job) = gpu.track_bake.take() {
            if job.is_finished() {
                if let Ok(map) = job.join()
                    && map.size == size
                {
                    write_track_map(gpu_shared, &gpu.paint_tex.0, &map);
                    gpu.track_map = Some((map.min, map.texel_m, map.size));
                }
            } else {
                gpu.track_bake = Some(job);
            }
        }
        let off_center = gpu.track_map.is_none_or(|(min, texel, n)| {
            let half = (n as f64 - 1.0) * 0.5 * texel;
            (eye[0] - min[0] - half)
                .abs()
                .max((eye[1] - min[1] - half).abs())
                > window * 0.25
        });
        if off_center && gpu.track_bake.is_none() {
            gpu.track_bake = Some(
                std::thread::Builder::new()
                    .name("terrain-track-map".into())
                    .spawn(move || TrackMap::bake(&tracks, eye, size, TRACK_TEXEL_M))
                    .expect("spawn the track map bake"),
            );
        }
        if let Some((min, texel, n)) = gpu.track_map {
            let corner = world_of(DVec3::new(min[0], 0.0, min[1])) - view.origin;
            maps.track_origin = [
                corner.x as f32,
                corner.y as f32,
                corner.z as f32,
                texel as f32,
            ];
            maps.track_u = [u.x as f32, u.y as f32, u.z as f32, n as f32];
            maps.track_v = [v.x as f32, v.y as f32, v.z as f32, 1.0];
        }
        fresh
    }

    /// Upload changed parts of the footprint grid and the weather surface layers.
    /// The maps whose uploads change the world's resources (the footprints' and the worn
    /// paths' dirty tiles are taken as they are sent), in `prepare_serial`: the maps so far,
    /// and whether the bind group must be made again.
    fn upload_maps_serial(
        &mut self,
        world: &mut World,
        gpu_shared: &GpuShared,
        view: &ViewData,
        steps: &mut Steps,
    ) -> (MapsGpu, bool) {
        let mut maps = MapsGpu::default();
        let mut recreate = false;
        let gpu = self.gpu.as_mut().expect("gpu");
        // Footprints.
        if let Some(mut def) = world.get_resource_mut::<DeformationMap>() {
            let size = def.size;
            let fresh = gpu.deform_tex.as_ref().is_none_or(|t| t.2 != size)
                || self.deform_epoch != def.epoch;
            if fresh {
                self.deform_epoch = def.epoch;
                let tex = gpu_shared.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("terrain footprints"),
                    size: wgpu::Extent3d {
                        width: size,
                        height: size,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rg16Float,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                let view = tex.create_view(&Default::default());
                gpu.deform_tex = Some((tex, view, size));
                let ids = gpu_shared.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("terrain print ids"),
                    size: wgpu::Extent3d {
                        width: size,
                        height: size,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rg16Uint,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                let view = ids.create_view(&Default::default());
                gpu.print_ids = Some((ids, view));
                recreate = true;
                // A new texture starts at zero: only the tiles holding something are sent.
                def.mark_all_dirty();
            }
            // Print shapes are kept relative to the grid's corner: all of them again when it
            // moved, else the new ones.
            let slots = if fresh || def.generation != self.deform_generation {
                self.deform_generation = def.generation;
                def.slots_dirty = None;
                Some((0, def.slots.len()))
            } else {
                def.slots_dirty.take()
            };
            if let Some((a, b)) = slots.filter(|(a, b)| a < b) {
                let o = def.origin;
                let data: Vec<PrintGpu> = def.slots[a..b]
                    .iter()
                    .map(|p| PrintGpu {
                        at: [
                            (p.center.x - o.x) as f32,
                            (p.center.y - o.y) as f32,
                            p.forward.x,
                            p.forward.y,
                        ],
                        size: [p.half.x, p.half.y, p.depth, p.rim],
                        info: [
                            p.center_depth,
                            contact_code(p.contact),
                            p.kind as u8 as f32,
                            0.0,
                        ],
                    })
                    .collect();
                gpu_shared.queue.write_buffer(
                    &gpu.prints,
                    (a * std::mem::size_of::<PrintGpu>()) as u64,
                    bytemuck::cast_slice(&data),
                );
            }
            // Changed tiles, in storage cells (the grid wraps around; see `DeformationMap`).
            for [x0, y0, x1, y1] in def.take_dirty() {
                let (w, h) = (x1 - x0, y1 - y0);
                let mut data = Vec::with_capacity((w * h * 2) as usize);
                for y in y0..y1 {
                    for x in x0..x1 {
                        let i = (y * size + x) as usize;
                        data.push(f16_bits(def.depth[i]));
                        data.push(f16_bits(def.flatten[i]));
                    }
                }
                let ids: Vec<[u16; 2]> = (y0..y1)
                    .flat_map(|y| {
                        let row = (y * size) as usize;
                        def.prints[row + x0 as usize..row + x1 as usize]
                            .iter()
                            .copied()
                    })
                    .collect();
                gpu_shared.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &gpu.print_ids.as_ref().expect("texture").0,
                        mip_level: 0,
                        origin: wgpu::Origin3d { x: x0, y: y0, z: 0 },
                        aspect: wgpu::TextureAspect::All,
                    },
                    bytemuck::cast_slice(&ids),
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(w * 4),
                        rows_per_image: Some(h),
                    },
                    wgpu::Extent3d {
                        width: w,
                        height: h,
                        depth_or_array_layers: 1,
                    },
                );
                let tex = &gpu.deform_tex.as_ref().expect("texture").0;
                gpu_shared.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: tex,
                        mip_level: 0,
                        origin: wgpu::Origin3d { x: x0, y: y0, z: 0 },
                        aspect: wgpu::TextureAspect::All,
                    },
                    bytemuck::cast_slice(&data),
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(w * 4),
                        rows_per_image: Some(h),
                    },
                    wgpu::Extent3d {
                        width: w,
                        height: h,
                        depth_or_array_layers: 1,
                    },
                );
            }
            maps.deform = [
                (def.origin.x - view.origin.x) as f32,
                (def.origin.y - view.origin.z) as f32,
                def.cell,
                size as f32,
            ];
            maps.deform_base = [
                def.base[0] as f32 / size as f32,
                def.base[1] as f32 / size as f32,
                def.base[0] as f32,
                def.base[1] as f32,
            ];
            maps.flags[0] = 1.0;
        }
        steps.mark("maps: footprints");
        recreate |= self.upload_wear(world, gpu_shared, view, &mut maps);
        steps.mark("maps: worn paths");
        (maps, recreate)
    }

    /// The rest of the maps, reading the world shared (after [`Self::upload_maps_serial`],
    /// whose `maps` and `recreate` it finishes), and the bind group.
    fn upload_maps(
        &mut self,
        world: &World,
        gpu_shared: &GpuShared,
        view: &ViewData,
        steps: &mut Steps,
        mut maps: MapsGpu,
        mut recreate: bool,
    ) -> MapsGpu {
        let gpu = self.gpu.as_mut().expect("gpu");
        if let Some(m) =
            world.get_resource::<bevy_ecs::message::Messages<engine_world::WorldShift>>()
        {
            let shifts: Vec<engine_world::WorldShift> =
                self.surface.shifts.read(m).copied().collect();
            for s in &shifts {
                self.surface.follow(s);
            }
        }
        // Wetness, puddles, snow and scorch from the weather (every few frames).
        if let Some(layers) = world.get_resource::<SurfaceLayers>() {
            let g = &layers.grid;
            let fresh = gpu
                .surface_tex
                .as_ref()
                .is_none_or(|t| t.2 != g.width || t.3 != g.height);
            if fresh {
                let tex = gpu_shared.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("terrain surface layers"),
                    size: wgpu::Extent3d {
                        width: g.width,
                        height: g.height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba16Float,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                let view = tex.create_view(&Default::default());
                gpu.surface_tex = Some((tex, view, g.width, g.height));
                recreate = true;
            }
            let tex = &gpu.surface_tex.as_ref().expect("texture").0;
            self.surface.update(g, fresh, tex, &gpu_shared.queue);
            maps.surface = [
                (g.origin.x - view.origin.x) as f32,
                (g.origin.y - view.origin.z) as f32,
                g.cell,
                g.width as f32,
            ];
            maps.flags[1] = 1.0;
            maps.far = [self.surface.far[0], 0.0, self.surface.far[1], 0.0];
            maps.surface_base = [
                self.surface.base.x as f32 / g.width as f32,
                self.surface.base.y as f32 / g.height as f32,
                0.0,
                0.0,
            ];
        }
        steps.mark("maps: weather");
        recreate |= self.upload_paint_map(world, gpu_shared, view, &mut maps);
        steps.mark("maps: paint");
        let gpu = self.gpu.as_mut().expect("gpu");
        // Placeholders so the bind group is always complete.
        for (label, slot) in [("deform", 0usize), ("surface", 1usize), ("wear", 2usize)] {
            let missing = match slot {
                0 => gpu.deform_tex.is_none(),
                1 => gpu.surface_tex.is_none(),
                _ => gpu.wear_tex.is_none(),
            };
            if missing {
                let tex = gpu_shared.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: 1,
                        height: 1,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: match slot {
                        0 => wgpu::TextureFormat::Rg16Float,
                        1 => wgpu::TextureFormat::Rgba16Float,
                        _ => wgpu::TextureFormat::R8Unorm,
                    },
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                let v = tex.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(if slot == 2 {
                        wgpu::TextureViewDimension::D2Array
                    } else {
                        wgpu::TextureViewDimension::D2
                    }),
                    ..Default::default()
                });
                if slot == 0 {
                    let ids = gpu_shared.device.create_texture(&wgpu::TextureDescriptor {
                        label: Some("print ids"),
                        size: wgpu::Extent3d {
                            width: 1,
                            height: 1,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::Rg16Uint,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                        view_formats: &[],
                    });
                    let view = ids.create_view(&Default::default());
                    gpu.print_ids = Some((ids, view));
                }
                match slot {
                    0 => gpu.deform_tex = Some((tex, v, 0)),
                    1 => gpu.surface_tex = Some((tex, v, 0, 0)),
                    _ => gpu.wear_tex = Some((tex, v, 0)),
                }
                recreate = true;
            }
        }
        if recreate {
            self.rebuild_group(gpu_shared);
        }
        maps
    }
}

impl RenderFeature for TerrainFeature {
    fn name(&self) -> &str {
        "terrain"
    }

    fn order(&self) -> i32 {
        -10
    }

    fn init(&mut self, gpu: &GpuShared) {
        let device = &gpu.device;
        // (The frame's ray scene builds from the pages and the index list.)
        self.pool.blas = gpu.ray_queries();
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("terrain"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 8,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 9,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 10,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 11,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 12,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 13,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 14,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 15,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let buffers = [Some(TerrainVertex::layout()), Some(ChunkInstance::layout())];
        let shader = gpu.shader("terrain", SHADER, true);
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("terrain"),
            bind_group_layouts: &[Some(&gpu.frame_layout), Some(&layout)],
            immediate_size: 0,
        });
        // The scene pass shades only what the prepass drew: an equal depth test without depth
        // writes or `discard`, so every GPU tests depth before shading (`discard` with depth
        // writes forces the test after the shader on many) and nothing hidden is shaded.
        //
        // Measuring the ground's pixel cost: `TERRAIN_SHADER_OFF=<bits>` switches parts of
        // `fs_main` off (the `TERRAIN_OFF` bits in terrain.wgsl), `TERRAIN_DEPTH=greater` draws
        // the scene pass the old way (`GreaterEqual` with depth writes and the mirror's clip).
        let off: f64 = std::env::var("TERRAIN_SHADER_OFF")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(0) as f64;
        let greater = std::env::var("TERRAIN_DEPTH").is_ok_and(|v| v == "greater");
        let main_depth = if greater {
            gpu.depth_state(true)
        } else {
            wgpu::DepthStencilState {
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Equal),
                ..gpu.depth_state(false)
            }
        };
        let scene_pipeline = |label: &str, off: f64| {
            let constants = [
                ("TERRAIN_OFF", off),
                ("MIRROR_CLIP", if greater { 1.0 } else { 0.0 }),
            ];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &buffers,
                },
                primitive: wgpu::PrimitiveState {
                    cull_mode: Some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(main_depth.clone()),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &constants,
                        ..Default::default()
                    },
                    targets: &[Some(wgpu::ColorTargetState {
                        format: gpu.formats.hdr,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipeline = scene_pipeline("terrain", off);
        let extra_view_pipeline =
            scene_pipeline("terrain extra view", (off as u32 | EXTRA_VIEW_OFF) as f64);
        // Same vertices as the scene pass (the clip position is invariant), so its depth test
        // passes exactly where the prepass drew.
        let prepass_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("terrain prepass"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_prepass"),
                compilation_options: Default::default(),
                buffers: &buffers,
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(gpu.depth_state(true)),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_prepass"),
                compilation_options: Default::default(),
                targets: &gpu.prepass_targets(),
            }),
            multiview_mask: None,
            cache: None,
        });
        // The ground once a pixel (`trial_cut::GROUND_ONCE`): the patches' one pass in the main
        // view, over the prepass's targets and the ground's own (`fs_ground`).
        let ground_targets: Vec<_> = gpu
            .prepass_targets()
            .into_iter()
            .chain(ONCE_FORMATS.map(|format| {
                Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })
            }))
            .collect();
        // (Only the patches a cut-out reaches take `TERRAIN_CUT`'s `discard`: with depth writes
        // it moves the depth test after the shader.)
        let ground_pipeline = |label: &str, cut: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &buffers,
                },
                primitive: wgpu::PrimitiveState {
                    cull_mode: Some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(gpu.depth_state(true)),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_ground"),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &[("TERRAIN_CUT", if cut { 1.0 } else { 0.0 })],
                        ..Default::default()
                    },
                    targets: &ground_targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let ground_cut_pipeline = ground_pipeline("terrain ground cut", true);
        let ground_pipeline = ground_pipeline("terrain ground", false);
        let once_entries: Vec<_> = ONCE_FORMATS
            .iter()
            .enumerate()
            .map(|(i, format)| wgpu::BindGroupLayoutEntry {
                binding: 2 + i as u32,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: if *format == wgpu::TextureFormat::Rgba32Uint {
                        wgpu::TextureSampleType::Uint
                    } else {
                        wgpu::TextureSampleType::Float { filterable: false }
                    },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            })
            .collect();
        let once_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("terrain ground once"),
            entries: &once_entries,
        });
        let opl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("terrain ground once"),
            bind_group_layouts: &[Some(&gpu.frame_layout), Some(&layout), Some(&once_layout)],
            immediate_size: 0,
        });
        // In the scene pass: it writes the depth it moved a step nearer, which passes only
        // where the prepass's depth still stands (anything drawn in front since, such as hair
        // before the scene pass, keeps its pixels).
        let once_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("terrain ground once"),
            layout: Some(&opl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_once"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                ..gpu.depth_state(false)
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_once"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &[("TERRAIN_OFF", off)],
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format: gpu.formats.hdr,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        // The water's surface over the patches that hold a river or a lake: the same vertices
        // raised to the water, drawn over the scene. Its color adds the light the water
        // reflects and scatters back; the scene behind is dimmed by what the water lets
        // through (the alpha), so no copy of the scene is needed.
        let water_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("terrain water"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let wpl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("terrain water"),
            bind_group_layouts: &[Some(&gpu.frame_layout), Some(&layout), Some(&water_layout)],
            immediate_size: 0,
        });
        let water_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("terrain water"),
            layout: Some(&wpl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_water"),
                compilation_options: Default::default(),
                buffers: &buffers,
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(gpu.depth_state(false)),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_water"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: gpu.formats.hdr,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::SrcAlpha,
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
        let shadow_shader = gpu.shader("terrain shadow", SHADOW_SHADER, false);
        let spl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("terrain shadow"),
            bind_group_layouts: &[Some(&gpu.shadow_view_layout), Some(&layout)],
            immediate_size: 0,
        });
        let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("terrain shadow"),
            layout: Some(&spl),
            vertex: wgpu::VertexState {
                module: &shadow_shader,
                entry_point: Some("vs_shadow"),
                compilation_options: Default::default(),
                buffers: &buffers,
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                unclipped_depth: gpu.features.contains(wgpu::Features::DEPTH_CLIP_CONTROL),
                ..Default::default()
            },
            depth_stencil: Some(gpu.shadow_depth_state()),
            multisample: Default::default(),
            fragment: None,
            multiview_mask: None,
            cache: None,
        });
        let shadow_cut_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("terrain shadow cut"),
            layout: Some(&spl),
            vertex: wgpu::VertexState {
                module: &shadow_shader,
                entry_point: Some("vs_shadow_cut"),
                compilation_options: Default::default(),
                buffers: &buffers,
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                unclipped_depth: gpu.features.contains(wgpu::Features::DEPTH_CLIP_CONTROL),
                ..Default::default()
            },
            depth_stencil: Some(gpu.shadow_depth_state()),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shadow_shader,
                entry_point: Some("fs_shadow_cut"),
                compilation_options: Default::default(),
                targets: &[],
            }),
            multiview_mask: None,
            cache: None,
        });
        let cuts = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("terrain cut-outs"),
            size: std::mem::size_of::<CutsGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue
            .write_buffer(&cuts, 0, bytemuck::bytes_of(&CutsGpu::zeroed()));
        let mut indices = Vec::new();
        let index_lists = SKIP_LISTS.map(|(step_a, step_b)| {
            let list = chunk_indices_skipping(step_a, step_b);
            let first = indices.len() as u32;
            indices.extend_from_slice(&list);
            (first, list.len() as u32)
        });
        let index = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("terrain indices"),
            size: (indices.len() * 2).next_multiple_of(4) as u64,
            usage: wgpu::BufferUsages::INDEX
                | wgpu::BufferUsages::COPY_DST
                | if gpu.ray_queries() {
                    wgpu::BufferUsages::BLAS_INPUT
                } else {
                    wgpu::BufferUsages::empty()
                },
            mapped_at_creation: false,
        });
        let mut bytes: Vec<u8> = bytemuck::cast_slice(&indices).to_vec();
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        gpu.queue.write_buffer(&index, 0, &bytes);
        let maps = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("terrain maps"),
            size: std::mem::size_of::<MapsGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("terrain maps"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        // Ground materials: placeholders until the background bake finishes.
        let (mat_albedo, mat_normal) = material_arrays(gpu, None);
        let mat_info = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("terrain materials"),
            size: std::mem::size_of::<MaterialsGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(
            &mat_info,
            0,
            bytemuck::bytes_of(&MaterialsGpu::from_baked(None)),
        );
        let mat_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("terrain materials"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 16,
            ..Default::default()
        });
        self.gpu = Some(Gpu {
            pipeline,
            extra_view_pipeline,
            prepass_pipeline,
            shadow_pipeline,
            ground_pipeline,
            ground_cut_pipeline,
            shadow_cut_pipeline,
            cuts,
            once_pipeline,
            once_layout,
            once: None,
            water_pipeline,
            water_layout,
            water_groups: Vec::new(),
            water_group_now: 0,
            layout,
            index,
            index_lists,
            instances: GrowBuffer::new(
                device,
                "terrain instances",
                wgpu::BufferUsages::VERTEX,
                4096 * std::mem::size_of::<ChunkInstance>() as u64,
            ),
            draw_args: None,
            planets: GrowBuffer::new(
                device,
                "terrain planets",
                wgpu::BufferUsages::STORAGE,
                8 * std::mem::size_of::<PlanetGpu>() as u64,
            ),
            maps,
            sampler,
            deform_tex: None,
            print_ids: None,
            prints: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("terrain prints"),
                size: (SLOTS * std::mem::size_of::<PrintGpu>()) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            surface_tex: None,
            wear_tex: None,
            mat_albedo,
            mat_normal,
            mat_info,
            mat_sampler,
            mat_size: 0,
            mat_key: None,
            mat_scanned: 0,
            night: NightPages::new(device),
            far_looks: FarLookPages::new(device),
            paint_tex: paint_texture(gpu, 1),
            paint_map: None,
            paint_key: None,
            paint_bake: None,
            paint_upload: None,
            track_map: None,
            track_key: None,
            track_bake: None,
            group: None,
        });
    }

    fn prepares_shared(&self) -> bool {
        true
    }

    /// The short part that changes the world: the footprints' and worn paths' dirty tiles are
    /// taken as they are sent. Everything else prepares in [`Self::prepare_shared`], beside the
    /// other features.
    fn prepare_serial(
        &mut self,
        world: &mut World,
        gpu_shared: &GpuShared,
        view: &ViewData,
        _render_settings: &RenderSettings,
    ) {
        // An extra view (a lake mirror, a portal, a picture-in-picture) draws what is built from
        // its own camera but leaves the quadtree, the builds and the frame count to the main
        // view: a camera a few meters under the lake would split and merge patches against it
        // every frame, and one elsewhere would replace the main view's wanted patches with its
        // own each frame.
        self.extra_view = view.extra_view || engine_render::rendering_reflection(world).is_some();
        if !self.extra_view {
            self.frame += 1;
        }
        if self.lamps.is_none() {
            self.lamps = Some(world.query());
        }
        self.serial = None;
        if self.gpu.is_none() {
            return;
        }
        let mut steps = Steps::start();
        let (maps, recreate) = self.upload_maps_serial(world, gpu_shared, view, &mut steps);
        self.serial = Some((maps, recreate, steps));
    }

    fn prepare_shared(
        &mut self,
        world: &World,
        gpu_shared: &GpuShared,
        view: &ViewData,
        render_settings: &RenderSettings,
        out: &mut PrepareOut,
    ) {
        let mirror = self.extra_view;
        self.draws.clear();
        self.water_draws.clear();
        let lamp_handoff = self.lamps.as_mut().map_or(0.0, |lamps| {
            crate::lights::handoff_distance(world, lamps, view, render_settings.max_point_lights)
        });
        for s in &mut self.shadow_draws {
            s.clear();
        }
        self.far_shadow_draws.clear();
        self.shadow_tiles = Default::default();
        self.glow_draws.clear();
        // The ground once a pixel in the main view (`trial_cut::GROUND_ONCE`), where the GPU
        // takes the ground pass's targets.
        let limits = gpu_shared.device.limits();
        self.once_now = !mirror
            && render_settings.trial_cuts & engine_render::settings::trial_cut::GROUND_ONCE != 0
            && limits.max_color_attachment_bytes_per_sample >= ONCE_BYTES
            && limits.max_color_attachments >= ONCE_TARGETS;
        let Some((maps, recreate, mut steps)) = self.serial.take() else {
            return;
        };
        if self.gpu.is_none() {
            return;
        }
        let mut settings = world
            .get_resource::<TerrainSettings>()
            .cloned()
            .unwrap_or_default();
        // Low and Medium quality draw fewer, larger patches: the patch count goes with the
        // square of the split factor, so both scale it by `view_distance` (High and Ultra
        // keep the look the showcase is tuned for).
        let reach = world
            .get_resource::<engine_world::Scalability>()
            .map_or(1.0, |s| s.view_distance.clamp(0.25, 1.0) as f64);
        settings.split_factor *= reach.sqrt();
        settings.patch_budget = (settings.patch_budget as f64 * reach).round() as usize;
        // (The other features' serial parts ran since `prepare_serial`'s last step.)
        steps.resume();
        let maps = self.upload_maps(world, gpu_shared, view, &mut steps, maps, recreate);
        steps.mark("maps: bind group");
        let Some(terrains) = world.get_resource::<Terrains>() else {
            return;
        };
        if !terrains.entries.is_empty() {
            let scans = settings.scan_folder(world);
            self.upload_materials(gpu_shared, settings.material_resolution, scans);
        }
        steps.mark("materials");
        let (materials_ready, scanned) = self
            .gpu
            .as_ref()
            .map_or((false, 0), |g| (g.mat_size > 0, g.mat_scanned));
        out.set("terrain.materials_ready", materials_ready as u32 as f64);
        out.set("terrain.scanned_materials", scanned as f64);
        let Some(terrains) = world.get_resource::<Terrains>() else {
            return;
        };

        // Forget terrains that are gone.
        let gone: Vec<Entity> = self
            .planets
            .keys()
            .filter(|e| !terrains.entries.contains_key(e))
            .copied()
            .collect();
        for e in gone {
            if let Some(p) = self.planets.remove(&e) {
                for c in p.chunks.values() {
                    self.pool.release(c.slot);
                }
            }
        }

        let mut entities: Vec<Entity> = terrains.entries.keys().copied().collect();
        entities.sort();
        let atmosphere = world.get_resource::<engine_render::Atmosphere>().cloned();
        let fog = world.get_resource::<engine_render::FogSettings>().copied();
        let (atmosphere, fog) = (atmosphere.as_ref(), fog.as_ref());
        // The ground for the frame's ray scene, while it is on (the main view's walk).
        let ray_walk = !mirror && engine_render::ray_scene::wanted(render_settings, gpu_shared);
        let ray_frame = view.frame_index + 1;
        if !mirror {
            self.rays.patches.clear();
            self.rays.albedo = atmosphere.map_or_else(
                || engine_render::Atmosphere::default().ground_color,
                |a| a.ground_color,
            );
        }
        // The ground colour map's patches and the version over them (`GroundMapDraw`).
        let map_wanted =
            !mirror && engine_render::ray_scene::ground_map_wanted(render_settings, gpu_shared);
        if !mirror {
            self.ground_map.begin(world, terrains, map_wanted);
            self.ground_map.reach = render_settings.ray_caster_reach;
        }
        let mut map_hash = map_wanted.then(std::collections::hash_map::DefaultHasher::new);
        let city = world.get_resource::<CityLights>();

        // Looks from afar, uploaded to a layer of the map array as their planets are drawn.
        let far_looks: HashMap<Entity, FarLook> = entities
            .iter()
            .filter_map(|e| world.get::<FarLook>(*e).map(|l| (*e, l.clone())))
            .collect();
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.far_looks.begin_frame();
            gpu.night.begin_frame();
            gpu.night
                .retain_planets(|e| terrains.entries.contains_key(e));
        }
        steps.mark("far looks");
        let mut planet_gpu = Vec::with_capacity(entities.len());
        let mut instances: Vec<ChunkInstance> = Vec::new();
        let mut built_total = 0usize;
        // Patches the view lacks, and those on their way.
        let mut missing_total = 0usize;
        let mut building_total = 0usize;
        // Patches the rays' walk lacks (`GroundRays`).
        let mut ray_missing_total = 0usize;
        let mut latency_ms = 0.0f64;
        let mut max_boost = 1.0f64;
        let max_slots = settings.max_patches as u32;
        // Put the patches the workers finished into vertex slots, a few a frame.
        let workers = self.workers.get_or_insert_with(PatchWorkers::new);
        self.finished.extend(workers.take_done());
        if !self.finished.is_empty() && self.pool.used() + SLOTS_PER_PAGE > max_slots {
            for state in self.planets.values_mut() {
                free_stale(&mut self.pool, state);
            }
        }
        steps.mark("uploads: free stale");
        // A new vertex page before the uploads, if they may need one (timed on its own).
        if self.pool.free.len() < self.finished.len().min(MAX_UPLOADS_PER_FRAME) {
            self.pool.grow(&gpu_shared.device, max_slots);
        }
        steps.mark("uploads: new page");
        let mut uploads = 0;
        let mut waiting = Vec::new();
        let mut taken = Vec::new();
        let upload_started = std::time::Instant::now();
        for f in std::mem::take(&mut self.finished) {
            let Some(state) = self.planets.get_mut(&f.planet) else {
                taken.push((f.planet, f.mesh.key));
                continue;
            };
            if state.version != f.version {
                taken.push((f.planet, f.mesh.key));
                continue;
            }
            if uploads >= MAX_UPLOADS_PER_FRAME
                || (uploads >= MIN_UPLOADS_PER_FRAME
                    && upload_started.elapsed().as_secs_f64() * 1000.0 > UPLOAD_BUDGET_MS)
            {
                waiting.push(f);
                continue;
            }
            let key = f.mesh.key;
            taken.push((f.planet, key));
            upload(&mut self.pool, state, f.mesh, gpu_shared, max_slots);
            state.building.remove(&key);
            // How long patches take from being asked for to being drawn, for the look-ahead.
            if let Some(at) = state.asked.remove(&key) {
                let s = at.elapsed().as_secs_f64();
                state.latency_s += (s - state.latency_s) * 0.05;
            }
            uploads += 1;
        }
        self.finished = waiting;
        workers.taken(&taken);
        built_total += uploads;
        steps.mark("uploads");

        // The ground in the shadow maps' still images (`GroundStill`): off while a terrain
        // that casts into a map moves (the terrains' places).
        if !mirror {
            let poses = entities.iter().map(|e| {
                use std::hash::{Hash, Hasher};
                let t = &terrains.entries[e];
                let mut h = std::collections::hash_map::DefaultHasher::new();
                t.version.hash(&mut h);
                let place = t
                    .position
                    .to_array()
                    .into_iter()
                    .chain(t.rotation.to_array());
                place.for_each(|v| v.to_bits().hash(&mut h));
                (*e, h.finish())
            });
            let poses: HashMap<Entity, u64> = poses.collect();
            let on = render_settings.trial_cuts_more
                & engine_render::settings::trial_cut_more::GROUND_STILL
                != 0
                && view.sun_shadows;
            let now = std::time::Instant::now();
            for (i, still) in self.stills.iter_mut().enumerate() {
                let (used, redraw) = if i == FAR_STILL {
                    (view.far_shadow.enabled, view.far_shadow.static_redraw)
                } else {
                    (
                        i < view.cascades.count as usize,
                        view.cascades.static_redraw[i],
                    )
                };
                still.begin(on && used, &poses, redraw, now);
            }
        }
        // (The cascades whose images hold the ground, for the walk of their squares.)
        let cascades = (view.cascades.count as usize).min(FAR_STILL);
        let still_wanted: [bool; FAR_STILL] =
            std::array::from_fn(|i| !mirror && i < cascades && self.stills[i].wanted);
        // The cut-outs near the camera, for the shaders that cut ([`CutsGpu`]).
        let mut drawn_cuts = Vec::new();
        for (pi, e) in entities.iter().enumerate() {
            let t = &terrains.entries[e];
            let src = t.source.clone();
            let state = self
                .planets
                .entry(*e)
                .or_insert_with(|| PlanetState::new(t, &src));
            if state.version != t.version {
                for c in state.chunks.values() {
                    self.pool.release(c.slot);
                }
                *state = PlanetState::new(t, &src);
            }
            // Edited areas: rebuild the patches that cover them, keeping the old ones drawn.
            if state.edits_seen < t.edit_log.len() {
                for &(c, r) in &t.edit_log[state.edits_seen..] {
                    for k in state.lod.touching(c, r) {
                        if !state.rebuild.contains(&k) {
                            state.rebuild.push(k);
                        }
                    }
                }
                state.edits_seen = t.edit_log.len();
            }

            let rot: DQuat = t.rotation;
            let pos = t.position;
            let motion = state
                .last_position
                .map_or(Vec3::ZERO, |last| (pos - last).as_vec3());
            if !mirror {
                state.last_position = Some(pos);
            }
            let cam_local = rot.inverse() * (view.origin - pos);
            drawn_cuts.extend(
                t.source
                    .cuts
                    .iter()
                    .map(|c| (pos + rot * c.center - view.origin, rot * c.rotation, c.half)),
            );
            let frustum = view.frustum;
            let origin = view.origin;
            let visible = move |c: DVec3, r: f64| {
                let rel = (pos + rot * c - origin).as_vec3();
                frustum.intersects_sphere(rel, r as f32)
            };
            let split = settings.split_factor * t.config.detail.max(0.05) as f64 * state.boost;
            // Land deep in the air's haze splits later (`TerrainSettings::haze_detail`).
            let haze = (settings.haze_detail > 0.0 && src.map.is_sphere())
                .then(|| Haze::new(atmosphere, fog, pos, src.map.radius))
                .flatten();
            let radius = src.map.radius;
            let cam_alt = cam_local.length() - radius;
            let haze_fn = haze.map(|h| {
                let h = h.seen_from(cam_alt);
                move |dist: f64, center: DVec3| {
                    h.detail(center.length() - radius, dist, settings.haze_detail)
                }
            });
            let haze_detail = haze_fn.as_ref().map(|f| f as &dyn Fn(f64, DVec3) -> f64);

            // Select, and ask the workers for what the view lacks, nearest first. Until the
            // patches are built their parents are drawn. After a jump (many patches missing),
            // everything missing is queued at once.
            let mut sel = if mirror {
                // `walk` without a merge factor leaves the split state alone.
                state.lod.walk(&SelectInput {
                    camera: cam_local,
                    split_factor: split,
                    merge_factor: None,
                    visible: &visible,
                    min_size: 0.0,
                    detail: haze_detail,
                })
            } else {
                state.lod.select(&SelectInput {
                    camera: cam_local,
                    split_factor: split,
                    merge_factor: Some(split * MERGE_HYSTERESIS),
                    visible: &visible,
                    min_size: 0.0,
                    detail: haze_detail,
                })
            };
            steps.mark("patches: select");
            if mirror {
                sel.missing.clear();
            }
            // What the workers should build, most urgent first: the view's missing patches by
            // distance in patch sizes (coarse before fine at the same distance, the way the
            // screen-space error ranks them), then those the camera will need where it is
            // heading, then the far shadow map's (below). Re-asked every frame, so what the
            // view no longer needs is dropped before it is built.
            let mut wants: Vec<Want> = Vec::new();
            let urgency = |dist: f64, k: NodeKey| dist / src.map.node_size(k.level);
            for &(dist, k) in &sel.missing {
                wants.push((urgency(dist, k), k, false));
            }
            missing_total += sel.missing.len();
            // Where the camera will be by the time a patch asked for now is built and drawn
            // (the measured wait, with room to spare), up to a few kilometers ahead.
            if !mirror {
                let now = std::time::Instant::now();
                if let Some((last, at)) = state.last_camera {
                    let dt = now.duration_since(at).as_secs_f64();
                    if dt > 1e-4 {
                        let v = (cam_local - last) / dt;
                        state.camera_velocity = if v.length() > JUMP_SPEED {
                            DVec3::ZERO
                        } else {
                            state.camera_velocity.lerp(v, (dt * 4.0).min(1.0))
                        };
                    }
                }
                state.last_camera = Some((cam_local, now));
                let lead_s = (state.latency_s * 2.0).clamp(LOOK_AHEAD_MIN_S, LOOK_AHEAD_S);
                let ahead = (state.camera_velocity * lead_s).clamp_length_max(LOOK_AHEAD_MAX_M);
                if ahead.length() > 10.0 {
                    let soon = state.lod.walk(&SelectInput {
                        camera: cam_local + ahead,
                        split_factor: split,
                        merge_factor: None,
                        visible: &visible,
                        min_size: 0.0,
                        detail: haze_detail,
                    });
                    for &(dist, k) in &soon.missing {
                        wants.push((urgency(dist, k) + 1.0, k, false));
                    }
                }
            }
            steps.mark("patches: look-ahead");
            // Edited patches, kept drawn meanwhile, queued until built (one being built waits
            // for that build before the next: the edit may have come after it started).
            let mut i = 0;
            while !mirror && i < state.rebuild.len() {
                let k = state.rebuild[i];
                if state.building.contains(&k) {
                    i += 1;
                    continue;
                }
                state.rebuild.remove(i);
                let dist =
                    (cam_local - state.chunks.get(&k).map_or(cam_local, |c| c.center)).length();
                wants.push((urgency(dist, k), k, true));
            }
            // Few patches for the planet's share of the view (seen from orbit): split finer,
            // easing toward the detail that fills the budget. The patch count grows with the
            // square of the split factor.
            if settings.patch_budget > 0 && !mirror {
                let dist = cam_local.length().max(1.0);
                let angle = (src.map.radius / dist).min(1.0).asin();
                let share = if view.fov_y > 0.0 {
                    (angle / (0.5 * view.fov_y as f64)).min(1.0).powi(2)
                } else {
                    1.0
                };
                let budget = settings.patch_budget as f64 * share;
                let needed = (sel.clear_count + sel.missing.len() as f64).max(1.0);
                let base = needed / (state.boost * state.boost);
                // No finer than the screen shows (`TerrainSettings::min_quad_px`): a patch's
                // quads span 1 / (QUADS × split) radians at its split distance.
                let cap = if settings.min_quad_px > 0.0 && view.fov_y > 0.0 {
                    let px_per_rad = view.height as f64 / view.fov_y as f64;
                    let unboosted = split / state.boost;
                    px_per_rad / (QUADS as f64 * unboosted * settings.min_quad_px)
                } else {
                    MAX_BOOST
                };
                let want = (budget / base).sqrt().clamp(1.0, cap.clamp(1.0, MAX_BOOST));
                // While much of the view is still streaming in (after a jump), its count falls
                // short of what it needs: then the detail only eases down.
                if want < state.boost || sel.missing.len() * 10 <= sel.draw.len() {
                    state.boost += (want - state.boost) * 0.2;
                }
                max_boost = max_boost.max(state.boost);
            }

            // The far shadow map: the same walk from the camera over the ground the map covers,
            // so ridges outside the view shade the valley kilometers away. Shadows fall away from
            // the sun, so on that side only what lies within the map's reach counts. One level
            // coarser than the view (the map's texels are meters across, and its bias covers the
            // difference), stopping at patches with vertices about half a texel apart; it builds
            // what it lacks a few patches a frame after the view's own, drawing parents meanwhile.
            let far = view.far_shadow;
            let sun = view.sun_dir;
            let far_sel = (!mirror && t.config.cast_shadows && view.sun_shadows && far.enabled)
                .then(|| {
                    let far_visible = move |c: DVec3, r: f64| {
                        let rel = (pos + rot * c - origin).as_vec3();
                        let r = r as f32;
                        far.casts(rel, r)
                            && (rel.dot(sun) + r >= 0.0 || rel.length() <= far.half_extent + r)
                    };
                    let input = SelectInput {
                        camera: cam_local,
                        split_factor: split * FAR_SHADOW_DETAIL,
                        merge_factor: None,
                        visible: &far_visible,
                        min_size: far.texel() as f64 * 0.5 * crate::chunk::QUADS as f64,
                        detail: None,
                    };
                    state.lod.walk(&input)
                });
            steps.mark("patches: far shadow");
            // (Its patches after the view's: the shadows of ridges far off can wait a little.)
            if let Some(far_sel) = &far_sel {
                for &(dist, k) in &far_sel.missing {
                    wants.push((urgency(dist, k) + 2.0, k, false));
                }
                if !far_sel.missing.is_empty() {
                    self.stills[FAR_STILL].lacks();
                }
            }
            // The cascades' still images: the view's walk again over their whole squares,
            // whatever the camera looks at. That takes in the ground toward the sun as far as
            // it can cast into a square, mountains kilometers off included: the old way drew
            // those into a cascade only while they were in view, so a valley late in the day
            // fell into their shade when the camera turned toward the sun and out of it again
            // when it turned away. Now it lies in their shade whichever way the camera looks. Its patches go into a cascade's image on the
            // frames that is drawn; every frame it asks the workers for what it lacks (after
            // the view's own), so the ground behind the camera is built by then.
            let square_sel = (t.config.cast_shadows
                && view.sun_shadows
                && still_wanted.contains(&true))
            .then(|| {
                let in_squares = |c: DVec3, r: f64| {
                    let rel = (pos + rot * c - origin).as_vec3();
                    (0..cascades).any(|i| {
                        still_wanted[i] && view.cascades.sphere_in_square(i, rel, r as f32)
                    })
                };
                state.lod.walk(&SelectInput {
                    camera: cam_local,
                    split_factor: split,
                    merge_factor: None,
                    visible: &in_squares,
                    min_size: 0.0,
                    detail: haze_detail,
                })
            });
            steps.mark("patches: cascade squares");
            if let Some(square_sel) = &square_sel {
                for &(dist, k) in &square_sel.missing {
                    wants.push((urgency(dist, k) + 1.5, k, false));
                }
                if !square_sel.missing.is_empty() {
                    for still in &mut self.stills[..cascades] {
                        still.lacks();
                    }
                }
            }
            // The ground for the frame's rays (`GroundRays`): the view's walk again without the
            // frustum, within the rays' far reach, coarser past `RAY_FINE_REACH_M`
            // (`RAY_FAR_SPLIT`), its missing patches asked for last.
            if ray_walk && t.config.cast_shadows {
                let reach = render_settings.ray_far_reach as f64;
                let near = |c: DVec3, r: f64| (pos + rot * c - origin).length() - r <= reach;
                let far_detail = (RAY_FAR_SPLIT / split).min(1.0);
                let ray_detail = |dist: f64, center: DVec3| {
                    let d = haze_detail.map_or(1.0, |h| h(dist, center));
                    if dist > RAY_FINE_REACH_M {
                        d.min(far_detail)
                    } else {
                        d
                    }
                };
                let ray_sel = state.lod.walk(&SelectInput {
                    camera: cam_local,
                    split_factor: split,
                    merge_factor: None,
                    visible: &near,
                    min_size: 0.0,
                    detail: Some(&ray_detail),
                });
                for &(dist, k) in &ray_sel.missing {
                    wants.push((urgency(dist, k) + 2.5, k, false));
                }
                ray_missing_total += ray_sel.missing.len();
                let moved = self.rays.moved(*e, pos, rot, ray_frame);
                for k in &ray_sel.draw {
                    let Some(c) = state.chunks.get(k) else {
                        continue;
                    };
                    let center = pos + rot * c.center;
                    self.rays.patches.push(RayPatch {
                        key: ray_key(*e, *k),
                        version: ray_version(state.version, c.stamp),
                        slot: c.slot,
                        index: c.ray_index.clone(),
                        to_world: DAffine3::from_rotation_translation(rot, pos + rot * c.origin),
                        sphere: RaySphere {
                            center,
                            radius: c.radius as f32,
                        },
                        distance: ((center - origin).length() - c.radius).max(0.0),
                        moved,
                    });
                }
            }
            steps.mark("patches: rays");
            // The ground colour map's: what is resident over the square it may cover, and the
            // version over it for a terrain with a patch there (`GroundMapDraw`).
            let mut in_map = false;
            if let Some(h) = map_hash.as_mut()
                && t.config.cast_shadows
            {
                use std::hash::Hash;
                let reach = GroundAlbedoView::REACH_FROM_EYE_M as f64;
                let depth = GroundAlbedoView::HALF_DEPTH_M as f64;
                let inside = |c: DVec3, r: f64| {
                    let rel = pos + rot * c - origin;
                    rel.x.abs() <= reach + r && rel.z.abs() <= reach + r && rel.y.abs() <= depth + r
                };
                let walked = ground_map_walk(&state.lod, &state.chunks, cam_local, &inside);
                in_map = !walked.is_empty();
                if in_map {
                    (e, state.version, self.ground_map.moves(*e)).hash(h);
                }
                for k in walked {
                    let c = &state.chunks[&k];
                    (k, c.stamp).hash(h);
                    self.ground_map.patches.push(MapPatch {
                        origin: pos + rot * c.origin,
                        center: pos + rot * c.center,
                        radius: c.radius as f32,
                        planet: pi as u32,
                        slot: c.slot,
                        spacing: c.spacing as f32,
                        level: k.level,
                    });
                }
            }
            steps.mark("patches: ground map");
            if !mirror {
                // Each patch once, at its most urgent; at most a few hundred (after a jump the
                // nearest go first and the rest are asked for again as those land).
                wants.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut seen = HashSet::new();
                wants.retain(|w| seen.insert(w.1));
                wants.truncate(MAX_QUEUED.max(workers.threads() * 4));
                // (None: a worker panicked holding the queue.)
                if let Some(dropped) = workers.request(*e, state.version, &src, &wants) {
                    for k in dropped {
                        state.building.remove(&k);
                        state.asked.remove(&k);
                    }
                    for &(_, k, _) in &wants {
                        if state.building.insert(k) {
                            state.asked.insert(k, std::time::Instant::now());
                        }
                    }
                }
            }

            steps.mark("patches: ask workers");
            building_total += state.building.len();
            latency_ms = latency_ms.max(state.latency_s * 1000.0);

            // Recycle patches nobody has looked at for a while.
            if !mirror && self.frame.is_multiple_of(60) {
                for k in state.lod.stale(STALE_FRAMES) {
                    if let Some(c) = state.chunks.remove(&k) {
                        self.pool.release(c.slot);
                    }
                    state.lod.unbuild(k);
                }
            }

            steps.mark("patches: recycle");
            // Draw lists.
            let lamps = city
                .and_then(|c| c.planets.get(e))
                .filter(|l| !l.is_empty() && src.map.is_sphere());
            let rot_f = Mat3::from_quat(rot.as_quat());
            let casts = t.config.cast_shadows && view.sun_shadows;
            // The parent takes over at `split` parent sizes; be fully morphed by then.
            let morph = |level: u8| {
                if settings.geomorph && level > 0 {
                    let merge = (split * state.lod.map.node_size(level - 1)) as f32;
                    (merge * 0.75, merge * 0.98)
                } else {
                    (0.0, 0.0)
                }
            };
            // Fewer grid lines where the ground is seen edge on (`trial_cut::GROUND_LINES`).
            use engine_render::settings::trial_cut::{GROUND_LINES, GROUND_LINES_WIDE};
            let lines = render_settings.trial_cuts & (GROUND_LINES | GROUND_LINES_WIDE);
            let (skip_px, px_per_rad) = if view.fov_y > 0.0 && lines != 0 {
                (
                    settings.skip_lines_px,
                    view.height as f64 / view.fov_y as f64,
                )
            } else {
                (0.0, 0.0)
            };
            let skip_aspect = if lines & GROUND_LINES_WIDE != 0 {
                1.5
            } else {
                1.0
            };
            for key in &sel.draw {
                let Some(c) = state.chunks.get(key) else {
                    continue;
                };
                let morph = morph(key.level);
                let rel = (pos + rot * c.origin - view.origin).as_vec3();
                let instance = instances.len() as u32;
                let night = match (lamps, self.gpu.as_mut()) {
                    (Some(lamps), Some(gpu)) => {
                        gpu.night
                            .lookup(&gpu_shared.queue, *e, lamps, &state.lod.map, *key)
                    }
                    _ => NO_PAGE,
                };
                instances.push(ChunkInstance {
                    origin: rel.to_array(),
                    planet: pi as u32,
                    lod: [c.spacing as f32, key.level as f32, morph.0, morph.1],
                    night,
                });
                // (The cascades draw the same list as the view: a surface under its own
                // shadow's other shape would shade itself.)
                let list = if skip_px > 0.0 {
                    c.skip.list(
                        c.center,
                        c.radius,
                        cam_local,
                        px_per_rad,
                        skip_px,
                        skip_aspect,
                    ) as u8
                } else {
                    0
                };
                self.draws.push(Draw {
                    slot: c.slot,
                    instance,
                    list,
                    cut: c.cut,
                });
                if night[3] >= 0.0 {
                    self.glow_draws.push(Draw {
                        slot: c.slot,
                        instance,
                        list,
                        cut: c.cut,
                    });
                }
                if c.water && !mirror {
                    self.water_draws.push(Draw {
                        slot: c.slot,
                        instance,
                        list: 0,
                        cut: c.cut,
                    });
                }
                if casts {
                    let center = (pos + rot * c.center - view.origin).as_vec3();
                    for i in 0..cascades {
                        // (`GroundStill`: on the frames a cascade's still image is drawn, the
                        // ground of its square goes into it, below; on the others the view's
                        // patches the image doesn't hold are drawn on top.)
                        if !mirror && self.stills[i].into_image {
                            continue;
                        }
                        if view.cascades.sphere_in_cascade(i, center, c.radius as f32)
                            && (mirror || self.stills[i].patch((*e, *key), c.stamp))
                        {
                            self.shadow_tiles[i].add_sphere(view, i, center, c.radius as f32);
                            self.shadow_draws[i].push(Draw {
                                slot: c.slot,
                                instance,
                                list,
                                cut: c.cut,
                            });
                        }
                    }
                }
            }
            // (Only on the frames a cascade's image is drawn.)
            let into_image = (0..cascades).any(|i| self.stills[i].into_image);
            for key in square_sel
                .iter()
                .filter(|_| into_image)
                .flat_map(|s| &s.draw)
            {
                let Some(c) = state.chunks.get(key) else {
                    continue;
                };
                let center = (pos + rot * c.center - view.origin).as_vec3();
                let mut instance = None;
                for i in 0..cascades {
                    if !self.stills[i].into_image
                        || !view.cascades.sphere_in_square(i, center, c.radius as f32)
                    {
                        continue;
                    }
                    self.stills[i].patch((*e, *key), c.stamp);
                    let instance = *instance.get_or_insert_with(|| {
                        let morph = morph(key.level);
                        let rel = (pos + rot * c.origin - view.origin).as_vec3();
                        instances.push(ChunkInstance {
                            origin: rel.to_array(),
                            planet: pi as u32,
                            lod: [c.spacing as f32, key.level as f32, morph.0, morph.1],
                            night: NO_PAGE,
                        });
                        instances.len() as u32 - 1
                    });
                    self.shadow_draws[i].push(Draw {
                        slot: c.slot,
                        instance,
                        list: 0,
                        cut: c.cut,
                    });
                }
            }
            for key in far_sel.iter().flat_map(|s| &s.draw) {
                let Some(c) = state.chunks.get(key) else {
                    continue;
                };
                if !self.stills[FAR_STILL].patch((*e, *key), c.stamp) {
                    continue;
                }
                let center = (pos + rot * c.center - view.origin).as_vec3();
                self.shadow_tiles[FAR_STILL].add_sphere(
                    view,
                    FAR_SHADOW_MAP,
                    center,
                    c.radius as f32,
                );
                let morph = morph(key.level);
                let rel = (pos + rot * c.origin - view.origin).as_vec3();
                let instance = instances.len() as u32;
                instances.push(ChunkInstance {
                    origin: rel.to_array(),
                    planet: pi as u32,
                    lod: [c.spacing as f32, key.level as f32, morph.0, morph.1],
                    night: NO_PAGE,
                });
                self.far_shadow_draws.push(Draw {
                    slot: c.slot,
                    instance,
                    list: 0,
                    cut: c.cut,
                });
            }

            steps.mark("patches: draw lists");
            let p = &t.config.palette;
            let col = |c: [f32; 3]| [c[0], c[1], c[2], 0.0];
            let center_rel = (pos - view.origin).as_vec3();
            let (far, far_mean) = far_looks
                .get(e)
                .and_then(|look| {
                    let gpu = self.gpu.as_mut()?;
                    let (layer, mean) = gpu.far_looks.layer(&gpu_shared.queue, *e, look)?;
                    Some((
                        [layer as f32, look.near_tint],
                        [mean[0], mean[1], mean[2], 0.0],
                    ))
                })
                .unwrap_or(([-1.0, 0.0], [0.0; 4]));
            let locked = if t.config.shape.climate.substellar {
                1.0
            } else {
                0.0
            };
            let far = [far[0], far[1], locked, t.config.palette.shore_mats];
            let far_mean = [far_mean[0], far_mean[1], far_mean[2], p.farmland];
            planet_gpu.push(PlanetGpu {
                rot: [
                    rot_f.x_axis.extend(0.0).to_array(),
                    rot_f.y_axis.extend(0.0).to_array(),
                    rot_f.z_axis.extend(0.0).to_array(),
                ],
                center: [
                    center_rel.x,
                    center_rel.y,
                    center_rel.z,
                    t.source.map.radius as f32,
                ],
                colors: [
                    col(p.lush),
                    col(p.dry),
                    col(p.soil),
                    col(p.rock),
                    col(p.sand),
                    col(p.snow),
                    col(p.dark),
                    col(p.ocean),
                    col(p.mud),
                    col([0.33, 0.32, 0.30]),
                ],
                params: [
                    p.snow_below_c,
                    p.rock_slope,
                    if p.vegetation { 1.0 } else { 0.0 },
                    if t.config.ocean_surface && t.config.shape.ocean {
                        1.0
                    } else {
                        0.0
                    },
                ],
                params2: [
                    if t.source.map.is_sphere() { 1.0 } else { 0.0 },
                    t.config.shape.crater_density as f32,
                    t.config.shape.crater_max_radius_m as f32,
                    t.config.shape.crater_seed() as f32,
                ],
                motion: motion.extend(0.0).to_array(),
                params3: [
                    p.regolith,
                    state.rayed as f32,
                    state.young_count as f32,
                    t.config.shape.crater_min_radius_m as f32,
                ],
                rays: state.rays,
                young: state.young,
                params4: [
                    p.night_lights,
                    lamp_handoff,
                    p.lava_glow,
                    melt_latitude(&t.config.shape.climate),
                ],
                far,
                far_mean,
            });
            // (The map's version: the terrain's data but its place relative to the camera, its
            // motion and the camera's distance at which the lamps hand over.)
            if let Some(h) = map_hash.as_mut()
                && in_map
                && let Some(p) = planet_gpu.last()
            {
                use std::hash::Hasher;
                let mut p = *p;
                p.center = [0.0, 0.0, 0.0, p.center[3]];
                p.motion = [0.0; 4];
                p.params4[1] = 0.0;
                h.write(bytemuck::bytes_of(&p));
            }
        }
        self.built_last_frame = built_total;
        if let Some(h) = map_hash {
            self.ground_map_version(gpu_shared, render_settings, &maps, h);
            out.set(
                "terrain.ground_map_patches",
                self.ground_map.patches.len() as f64,
            );
        }
        steps.mark("patches: planet data");

        // Group draws by vertex page (one multi-draw a page), the scene's and the water's
        // nearest first within it, so the prepass's early depth test rejects most of what is
        // behind (the scene pass then shades only what the prepass left: an equal test).
        let page = |d: &Draw| d.slot / SLOTS_PER_PAGE;
        // (Each instance's once, not at every comparison.)
        let nears: Vec<f32> = instances
            .iter()
            .map(|i| Vec3::from_array(i.origin).length_squared())
            .collect();
        let near = |d: &Draw| nears[d.instance as usize];
        // (The patches a cut-out reaches first, [`split_cut`].)
        let front_to_back = |a: &Draw, b: &Draw| {
            b.cut
                .cmp(&a.cut)
                .then(page(a).cmp(&page(b)))
                .then(near(a).total_cmp(&near(b)))
        };
        let by_page = |d: &Draw| (!d.cut, page(d));
        self.draws.sort_by(front_to_back);
        self.glow_draws.sort_by(front_to_back);
        self.water_draws.sort_by(front_to_back);
        for s in &mut self.shadow_draws {
            s.sort_by_key(by_page);
        }
        self.far_shadow_draws.sort_by_key(by_page);
        self.write_draw_args(gpu_shared, render_settings);

        let mut maps = maps;
        maps.flags[2] = if settings.wireframe_lod { 1.0 } else { 0.0 };
        let gpu = self.gpu.as_mut().expect("gpu");
        let mut regroup = false;
        if !planet_gpu.is_empty() {
            regroup |= gpu.planets.write(
                &gpu_shared.device,
                &gpu_shared.queue,
                bytemuck::cast_slice(&planet_gpu),
            );
        }
        if !instances.is_empty() {
            gpu.instances.write(
                &gpu_shared.device,
                &gpu_shared.queue,
                bytemuck::cast_slice(&instances),
            );
        }
        gpu_shared
            .queue
            .write_buffer(&gpu.maps, 0, bytemuck::bytes_of(&maps));
        gpu_shared
            .queue
            .write_buffer(&gpu.cuts, 0, bytemuck::bytes_of(&CutsGpu::new(drawn_cuts)));
        if regroup || gpu.group.is_none() {
            self.rebuild_group(gpu_shared);
        }

        if !mirror {
            let now = std::time::Instant::now();
            for still in &mut self.stills {
                still.end(now);
            }
        }
        let index_lists = self.gpu.as_ref().map(|g| g.index_lists).unwrap_or_default();
        let triangles = |d: &Draw| (index_lists[d.list as usize].1 / 3) as u64;
        self.stats = FeatureStats {
            draw_calls: (self.draws.len()
                + self.shadow_draws.iter().map(Vec::len).sum::<usize>()
                + self.far_shadow_draws.len()) as u32,
            instances: self.draws.len() as u32,
            triangles: self.draws.iter().map(triangles).sum(),
            culled: 0,
        };
        out.set("terrain.patches_drawn", self.draws.len() as f64);
        out.set(
            "terrain.far_shadow_patches",
            self.far_shadow_draws.len() as f64,
        );
        out.set("terrain.patches_resident", self.pool.used() as f64);
        out.set("terrain.patches_built", built_total as f64);
        out.set("terrain.patches_missing", missing_total as f64);
        out.set("terrain.patches_building", building_total as f64);
        out.set("terrain.patch_latency_ms", latency_ms);
        out.set("terrain.detail_boost", max_boost);
        if !mirror {
            // Nearest first, for the scene's cap on the ground (`RayView::ground_patches`).
            self.rays
                .patches
                .sort_by(|a, b| a.distance.total_cmp(&b.distance));
            out.set("terrain.ray_patches", self.rays.patches.len() as f64);
            out.set("terrain.ray_patches_missing", ray_missing_total as f64);
        }
        if let Some(gpu) = &self.gpu {
            // The hand-made ground's paint map is still baking: until it lands, that ground
            // is painted from its patches' vertices only (a loading screen waits for it).
            // (And so is the roads' map around the camera, the first time: its ruts would
            // appear under the eye.)
            let tracks_pending = gpu.track_key.is_some() && gpu.track_map.is_none();
            out.set(
                "terrain.paint_map_baking",
                (gpu.paint_bake.is_some() || gpu.paint_upload.is_some() || tracks_pending) as u32
                    as f64,
            );
            out.set("terrain.track_map_baking", tracks_pending as u32 as f64);
            out.set("terrain.night_pages", gpu.night.resident() as f64);
        }
        steps.mark("buffers");
        steps.publish(out);
    }

    fn draw(&self, phase: RenderPhase, pass: &mut wgpu::RenderPass<'_>, ctx: &FrameContext) {
        let (pipeline, list, draws, indices) = match phase {
            RenderPhase::Opaque => (
                self.gpu.as_ref().map(|g| {
                    if ctx.view.extra_view {
                        &g.extra_view_pipeline
                    } else {
                        &g.pipeline
                    }
                }),
                DrawList::Scene,
                &self.draws,
                None,
            ),
            // The water over the grid only (a skirt would hang a curtain of it).
            RenderPhase::Transparent => (
                self.gpu.as_ref().map(|g| &g.water_pipeline),
                DrawList::Water,
                &self.water_draws,
                Some((QUADS * QUADS * 6) as u32),
            ),
            RenderPhase::Sky => return,
        };
        if draws.is_empty() {
            return;
        }
        let (Some(gpu), Some(pipeline)) = (&self.gpu, pipeline) else {
            return;
        };
        let Some(group) = &gpu.group else {
            return;
        };
        // The ground once a pixel, where `prepass_own` stored what its vertices carry: one
        // triangle colors every ground pixel, then the patches a night glow page lies on are
        // drawn for the pixels that glow (the triangle left those alone).
        if phase == RenderPhase::Opaque && self.once_now {
            let Some(once) = gpu
                .once
                .as_ref()
                .filter(|o| o.size == (ctx.view.width, ctx.view.height))
            else {
                return;
            };
            pass.set_pipeline(&gpu.once_pipeline);
            pass.set_bind_group(1, group, &[]);
            pass.set_bind_group(2, &once.group, &[]);
            pass.draw(0..3, 0..1);
            if !self.glow_draws.is_empty() {
                pass.set_pipeline(pipeline);
                self.draw_list(pass, gpu, DrawList::Glow, &self.glow_draws);
            }
            return;
        }
        pass.set_pipeline(pipeline);
        pass.set_bind_group(1, group, &[]);
        if phase == RenderPhase::Transparent {
            let Some((_, water)) = gpu.water_groups.get(gpu.water_group_now) else {
                return;
            };
            pass.set_bind_group(2, water, &[]);
        }
        self.draw_indices(pass, gpu, list, draws, 0, indices);
    }

    fn has_prepass_own(&self) -> bool {
        self.once_now
    }

    /// The ground once a pixel (`trial_cut::GROUND_ONCE`): the main view's patches drawn once,
    /// into the prepass's targets and what their vertices carry at each pixel (`fs_ground`),
    /// for `fs_once` in the scene pass.
    fn prepass_own(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &engine_render::features::PrepassTargets,
        late: bool,
        ctx: &FrameContext,
    ) {
        if late {
            return;
        }
        let Some(gpu) = self.gpu.as_mut() else {
            return;
        };
        if !self.once_now {
            // Another view (a mirror, a portal) draws its ground the old way and leaves the
            // main view's targets alone: dropped here, the main view made six screen-sized
            // images anew every frame such a view was drawn (195 MiB at 2560x1440, and the
            // dropped ones live on until the GPU is past them).
            if !self.extra_view {
                gpu.once = None;
            }
            return;
        }
        if gpu.once.as_ref().is_none_or(|o| o.size != targets.size) {
            gpu.once = Some(OnceTargets::new(
                &ctx.gpu.device,
                &gpu.once_layout,
                targets.size,
            ));
        }
        let (Some(gpu), false) = (self.gpu.as_ref(), self.draws.is_empty()) else {
            return;
        };
        let (Some(once), Some(group)) = (&gpu.once, &gpu.group) else {
            return;
        };
        // (Nothing reads the ground's own targets where the ground is not: no clear.)
        let keep = wgpu::Operations {
            load: wgpu::LoadOp::Load,
            store: wgpu::StoreOp::Store,
        };
        let attachments: Vec<_> = [targets.normal, targets.motion]
            .into_iter()
            .chain(&once.views)
            .map(|view| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: keep,
                })
            })
            .collect();
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("terrain ground"),
            color_attachments: &attachments,
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: targets.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, targets.group, &[]);
        pass.set_bind_group(1, group, &[]);
        self.draw_cut_first(
            &mut pass,
            gpu,
            DrawList::Scene,
            &self.draws,
            [&gpu.ground_cut_pipeline, &gpu.ground_pipeline],
        );
    }

    fn needs_scene_copy(&self) -> bool {
        !self.water_draws.is_empty()
    }

    /// The water pass's bind group for this view's scene copies (made anew only when they
    /// are: on a resize, or for another view).
    fn compute(&mut self, _encoder: &mut wgpu::CommandEncoder, ctx: &FrameContext) {
        if self.water_draws.is_empty() {
            return;
        }
        let Some(gpu) = &mut self.gpu else {
            return;
        };
        let key = [ctx.scene_color_copy.clone(), ctx.scene_depth_copy.clone()];
        if let Some(i) = gpu.water_groups.iter().position(|(k, _)| *k == key) {
            gpu.water_group_now = i;
            return;
        }
        let group = ctx
            .gpu
            .device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("terrain water"),
                layout: &gpu.water_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(ctx.scene_color_copy),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(ctx.scene_depth_copy),
                    },
                ],
            });
        // A few views at most (the main view, a mirror); old sizes go.
        if gpu.water_groups.len() >= 4 {
            gpu.water_groups.remove(0);
        }
        gpu.water_groups.push((key, group));
        gpu.water_group_now = gpu.water_groups.len() - 1;
    }

    fn draw_prepass(&self, pass: &mut wgpu::RenderPass<'_>, _ctx: &FrameContext) {
        // (With `once_now` the patches are drawn in `prepass_own`.)
        if self.draws.is_empty() || self.once_now {
            return;
        }
        let Some(gpu) = &self.gpu else {
            return;
        };
        let Some(group) = &gpu.group else {
            return;
        };
        pass.set_pipeline(&gpu.prepass_pipeline);
        pass.set_bind_group(1, group, &[]);
        self.draw_list(pass, gpu, DrawList::Scene, &self.draws);
    }

    // The patches drawn on top of a map's still image, where they are.
    fn shadow_moving(&self, map: usize, _ctx: &FrameContext) -> ShadowTiles {
        match still_of(map) {
            Some(i) if !self.stills[i].into_image => self.shadow_tiles[i],
            _ => ShadowTiles::NONE,
        }
    }

    // (`GroundStill`: on the frames a map's still image is drawn, the ground is in it.)
    fn draw_shadow(&self, pass: &mut wgpu::RenderPass<'_>, cascade: usize, _ctx: &FrameContext) {
        if cascade < FAR_STILL && !self.stills[cascade].into_image {
            self.draw_shadow_ground(pass, cascade);
        }
    }

    fn draw_far_shadow(&self, pass: &mut wgpu::RenderPass<'_>, _ctx: &FrameContext) {
        if !self.stills[FAR_STILL].into_image {
            self.draw_shadow_ground(pass, FAR_STILL);
        }
    }

    fn draw_shadow_static(&self, pass: &mut wgpu::RenderPass<'_>, map: usize, _ctx: &FrameContext) {
        if let Some(i) = still_of(map).filter(|&i| self.stills[i].into_image) {
            self.draw_shadow_ground(pass, i);
        }
    }

    fn shadow_static_changed(&self, map: usize) -> bool {
        still_of(map).is_some_and(|i| self.stills[i].ask)
    }

    /// The ground's patches this frame's walk found ([`GroundRays`]), the nearest
    /// `view.ground_patches`: each built from its slot as it is now (a patch built again is a
    /// new version), placed as `Ground`, and taken out once it leaves. Everything is placed
    /// every frame (a patch as it stands costs a lookup), so a new epoch needs nothing more.
    fn ray_scene(&mut self, _gpu: &GpuShared, view: &RayView, out: &mut RaySceneOut<'_>) {
        let Some(gpu) = self.gpu.as_ref() else {
            return;
        };
        // The whole grid and its skirts: a ray can't slip between two patches of different
        // levels where the skirts hang.
        let (first_index, index_count) = gpu.index_lists[0];
        let look = RayLook {
            albedo: self.rays.albedo,
            roughness: 0.9,
            double_sided: false,
            ..Default::default()
        };
        let mut placed = HashSet::with_capacity(self.rays.placed.len());
        for p in self.rays.patches.iter().take(view.ground_patches as usize) {
            let Some(page) = self.pool.pages.get((p.slot / SLOTS_PER_PAGE) as usize) else {
                continue;
            };
            // (A patch a cut-out reaches without its triangles in the boxes.)
            let (index, first_index, index_count) = match &p.index {
                Some((buffer, count)) => (&**buffer, 0, *count),
                None => (&gpu.index, first_index, index_count),
            };
            let source = RaySource::Buffers {
                vertex: page,
                first_vertex: (p.slot % SLOTS_PER_PAGE) * VERTS_PER_CHUNK as u32,
                vertex_count: VERTS_PER_CHUNK as u32,
                vertex_stride: std::mem::size_of::<TerrainVertex>() as u32,
                index,
                index_format: wgpu::IndexFormat::Uint16,
                first_index,
                index_count,
            };
            match out.geometry(p.key, p.version, RayClass::Ground.opaque(), source) {
                RayGeometryState::Ready | RayGeometryState::Older => {
                    let still_from = ray_still_from(p.moved, view.shifted, out.has(p.key));
                    out.place(
                        p.key,
                        p.key,
                        &p.to_world,
                        p.sphere,
                        RayClass::Ground,
                        still_from,
                        &look,
                    );
                    placed.insert(p.key);
                }
                // (What the scene holds of it stays meanwhile.)
                RayGeometryState::Building | RayGeometryState::Refused => {
                    if out.has(p.key) {
                        placed.insert(p.key);
                    }
                }
            }
        }
        for gone in self.rays.placed.difference(&placed) {
            out.remove(*gone);
        }
        self.rays.placed = placed;
    }

    fn ground_albedo_version(&self) -> Option<u64> {
        self.ground_map.version
    }

    /// The patches over the map's square ([`GroundMapDraw`]), relative to the map's camera with
    /// the morph off, each with its grid alone (from straight above a skirt has no area): the
    /// map's own instances and view, written here.
    fn draw_ground_albedo(
        &mut self,
        pass: &mut wgpu::RenderPass<'_>,
        view: &GroundAlbedoView,
        ctx: &FrameContext,
    ) {
        let (Some(gpu), Some(map)) = (&self.gpu, &mut self.ground_map.gpu) else {
            return;
        };
        let Some(group) = &gpu.group else {
            return;
        };
        let mut draws = Vec::new();
        let mut instances = Vec::new();
        for p in &self.ground_map.patches {
            if !view.contains_sphere((p.center - view.origin).as_vec3(), p.radius) {
                continue;
            }
            draws.push(Draw {
                slot: p.slot,
                instance: instances.len() as u32,
                list: 0,
                cut: false,
            });
            instances.push(ChunkInstance {
                origin: (p.origin - view.origin).as_vec3().to_array(),
                planet: p.planet,
                lod: [p.spacing, p.level as f32, 0.0, 0.0],
                night: NO_PAGE,
            });
        }
        if draws.is_empty() {
            return;
        }
        draws.sort_by_key(|d| d.slot / SLOTS_PER_PAGE);
        let queue = &ctx.gpu.queue;
        map.instances
            .write(&ctx.gpu.device, queue, bytemuck::cast_slice(&instances));
        let center = view.center - DVec2::new(view.origin.x, view.origin.z);
        let uniform = GroundMapGpu {
            view_proj: view.view_proj.to_cols_array_2d(),
            center: [center.x as f32, center.y as f32, self.ground_map.reach, 0.0],
        };
        queue.write_buffer(&map.uniform, 0, bytemuck::bytes_of(&uniform));
        pass.set_pipeline(&map.pipeline);
        pass.set_bind_group(1, group, &[]);
        pass.set_bind_group(2, &map.group, &[]);
        pass.set_index_buffer(gpu.index.slice(..), wgpu::IndexFormat::Uint16);
        pass.set_vertex_buffer(1, map.instances.buffer.slice(..));
        let grid = (QUADS * QUADS * 6) as u32;
        let mut page = None;
        for d in &draws {
            let p = d.slot / SLOTS_PER_PAGE;
            if page != Some(p) {
                let Some(buffer) = self.pool.pages.get(p as usize) else {
                    continue;
                };
                pass.set_vertex_buffer(0, buffer.slice(..));
                page = Some(p);
            }
            let base = ((d.slot % SLOTS_PER_PAGE) as usize * VERTS_PER_CHUNK) as i32;
            pass.draw_indexed(0..grid, base, d.instance..d.instance + 1);
        }
    }

    fn stats(&self) -> FeatureStats {
        self.stats
    }

    fn describe(&self) -> serde_json::Value {
        serde_json::json!({
            "terrains": self.planets.len(),
            "patches_drawn": self.draws.len(),
            // By list of grid lines (`SKIP_LISTS`: whole, a every 2nd, 4th, b every 2nd, 4th).
            "patches_by_lines": (0..SKIP_LISTS.len())
                .map(|l| self.draws.iter().filter(|d| d.list as usize == l).count())
                .collect::<Vec<_>>(),
            "far_shadow_patches": self.far_shadow_draws.len(),
            // What each shadow map's still image holds of the ground (the cascades', then the
            // far map's), and the patches drawn on top of each this frame.
            "shadow_patches_still": self.stills.iter()
                .map(|s| s.image.as_ref().map_or(0, |i| i.0.len()))
                .collect::<Vec<_>>(),
            "shadow_patches_on_top": self.shadow_draws.iter()
                .chain([&self.far_shadow_draws])
                .zip(&self.stills)
                .map(|(d, s)| if s.into_image { 0 } else { d.len() })
                .collect::<Vec<_>>(),
            // How often each image was drawn with the ground in it so far, and the images
            // drawn while their ground was still loading (drawn again once a second).
            "shadow_images_drawn": self.stills.iter().map(|s| s.drawn).collect::<Vec<_>>(),
            "shadow_images_loading": self.stills.iter().map(|s| s.provisional).collect::<Vec<_>>(),
            "far_shadow_patches_still": self.stills[FAR_STILL].image.as_ref().map_or(0, |i| i.0.len()),
            "patches_resident": self.pool.used(),
            "patches_built_last_frame": self.built_last_frame,
            "patches_building": self.planets.values().map(|p| p.building.len()).sum::<usize>(),
            "gpu_pages": self.pool.pages.len(),
        })
    }
}

impl TerrainFeature {
    /// The ground colour map's version this frame ([`GroundMapDraw`]): `h` holds the patches
    /// walked and the terrains' data, and to it go everything else its picture takes. `None`
    /// until the map's pass and the ground's bind group are there and a patch is to be drawn.
    /// Makes the pass the first time.
    fn ground_map_version(
        &mut self,
        gpu_shared: &GpuShared,
        settings: &RenderSettings,
        maps: &MapsGpu,
        mut h: std::collections::hash_map::DefaultHasher,
    ) {
        use std::hash::{Hash, Hasher};
        if self.ground_map.gpu.is_none() {
            self.ground_map.gpu = self
                .gpu
                .as_ref()
                .map(|g| ground_map_pass(gpu_shared, &g.layout));
        }
        let Some(gpu) = &self.gpu else {
            return;
        };
        if gpu.group.is_none()
            || self.ground_map.gpu.is_none()
            || self.ground_map.patches.is_empty()
        {
            return;
        }
        // The ground maps' uploads: the weather's layers; the worn paths' window (its place
        // and its regions coming or going: the main view's, which every frame it sends last),
        // but not each send of their tiles, as the paths heal every 2 s and grow a little
        // with every step, which the map takes with its next draw; the paint map (the shader
        // takes it once all of it is up); the materials. Not the footprints, which the map
        // leaves out.
        (self.surface.writes, self.surface.far.map(f32::to_bits)).hash(&mut h);
        // (And whether the shader draws the paths this frame: they go with their switch, or
        // when no region is near, under the same window.)
        (self.wear_window, maps.wear_v[3].to_bits()).hash(&mut h);
        let paint = gpu
            .paint_map
            .map(|(min, texel, size)| (min.map(f64::to_bits), texel.to_bits(), size));
        (gpu.paint_key, paint).hash(&mut h);
        (&gpu.mat_key, gpu.mat_size, gpu.mat_scanned).hash(&mut h);
        h.write(bytemuck::cast_slice(&[maps.flags, maps.far]));
        // The switches `ground_color` reads, and where the map's canopy starts.
        let reach = settings.ray_caster_reach.to_bits();
        (
            settings.trial_cuts,
            settings.trial_cuts_more,
            settings.debug_skip,
            reach,
        )
            .hash(&mut h);
        self.ground_map.version = Some(h.finish());
    }

    /// A shadow map's patches (`still`: a cascade, or [`FAR_STILL`]), into the map or its
    /// still image.
    fn draw_shadow_ground(&self, pass: &mut wgpu::RenderPass<'_>, still: usize) {
        let (list, draws) = if still == FAR_STILL {
            (DrawList::FarShadow, &self.far_shadow_draws)
        } else {
            (DrawList::Shadow(still), &self.shadow_draws[still])
        };
        if draws.is_empty() {
            return;
        }
        let Some(gpu) = &self.gpu else {
            return;
        };
        let Some(group) = &gpu.group else {
            return;
        };
        pass.set_bind_group(1, group, &[]);
        self.draw_cut_first(
            pass,
            gpu,
            list,
            draws,
            [&gpu.shadow_cut_pipeline, &gpu.shadow_pipeline],
        );
    }

    fn draw_list(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        gpu: &Gpu,
        list: DrawList,
        draws: &[Draw],
    ) {
        self.draw_indices(pass, gpu, list, draws, 0, None);
    }

    /// A list's patches a cut-out reaches with `pipelines[0]` (it discards the pixels in the
    /// boxes), then the rest with `pipelines[1]`.
    fn draw_cut_first(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        gpu: &Gpu,
        list: DrawList,
        draws: &[Draw],
        pipelines: [&wgpu::RenderPipeline; 2],
    ) {
        let split = split_cut(draws);
        if split > 0 {
            pass.set_pipeline(pipelines[0]);
            self.draw_indices(pass, gpu, list, &draws[..split], 0, None);
        }
        if split < draws.len() {
            pass.set_pipeline(pipelines[1]);
            self.draw_indices(pass, gpu, list, &draws[split..], split, None);
        }
    }

    /// Draw the patches, each with its list of indices (the grid, then the skirts), or with
    /// the first `count` of the whole grid's. `draws` start `offset` patches into the list.
    fn draw_indices(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        gpu: &Gpu,
        list: DrawList,
        draws: &[Draw],
        offset: usize,
        count: Option<u32>,
    ) {
        pass.set_index_buffer(gpu.index.slice(..), wgpu::IndexFormat::Uint16);
        pass.set_vertex_buffer(1, gpu.instances.buffer.slice(..));
        let indirect = gpu.draw_args.as_ref().filter(|_| self.multi_draw);
        let first_arg = (self.list_args[list.index()] as usize + offset) as u64;
        let mut i = 0;
        while i < draws.len() {
            let p = draws[i].slot / SLOTS_PER_PAGE;
            let run = draws[i..]
                .iter()
                .take_while(|d| d.slot / SLOTS_PER_PAGE == p)
                .count();
            pass.set_vertex_buffer(0, self.pool.pages[p as usize].slice(..));
            match indirect {
                Some(args) => pass.multi_draw_indexed_indirect(
                    &args.buffer,
                    (first_arg + i as u64) * std::mem::size_of::<DrawArgs>() as u64,
                    run as u32,
                ),
                None => {
                    for d in &draws[i..i + run] {
                        let base = ((d.slot % SLOTS_PER_PAGE) as usize * VERTS_PER_CHUNK) as i32;
                        let (first, n) = match count {
                            Some(count) => (0, count),
                            None => gpu.index_lists[d.list as usize],
                        };
                        pass.draw_indexed(first..first + n, base, d.instance..d.instance + 1);
                    }
                }
            }
            i += run;
        }
    }

    /// The indirect arguments of every draw list (multi-draw only), in [`DrawList`] order.
    fn write_draw_args(&mut self, gpu_shared: &GpuShared, settings: &RenderSettings) {
        self.multi_draw = settings.multi_draw_indirect
            && gpu_shared
                .device
                .features()
                .contains(wgpu::Features::INDIRECT_FIRST_INSTANCE);
        self.args.clear();
        let Some(gpu) = self.gpu.as_mut() else {
            return;
        };
        if !self.multi_draw {
            return;
        }
        let water = (QUADS * QUADS * 6) as u32;
        let lists = [
            (DrawList::Scene, &self.draws, None),
            (DrawList::Water, &self.water_draws, Some(water)),
        ]
        .into_iter()
        .chain((0..4).map(|i| (DrawList::Shadow(i), &self.shadow_draws[i], None)))
        .chain([
            (DrawList::FarShadow, &self.far_shadow_draws, None),
            (DrawList::Glow, &self.glow_draws, None),
        ]);
        let index_lists = gpu.index_lists;
        for (list, draws, count) in lists {
            self.list_args[list.index()] = self.args.len() as u32;
            self.args.extend(draws.iter().map(|d| {
                let (first_index, index_count) = match count {
                    Some(count) => (0, count),
                    None => index_lists[d.list as usize],
                };
                DrawArgs {
                    index_count,
                    instance_count: 1,
                    first_index,
                    base_vertex: ((d.slot % SLOTS_PER_PAGE) as usize * VERTS_PER_CHUNK) as i32,
                    first_instance: d.instance,
                }
            }));
        }
        if self.args.is_empty() {
            return;
        }
        gpu.draw_args
            .get_or_insert_with(|| {
                GrowBuffer::new(
                    &gpu_shared.device,
                    "terrain draw arguments",
                    wgpu::BufferUsages::INDIRECT,
                    8192 * std::mem::size_of::<DrawArgs>() as u64,
                )
            })
            .write(
                &gpu_shared.device,
                &gpu_shared.queue,
                bytemuck::cast_slice(&self.args),
            );
    }
}

/// The ground colour map's pass ([`GroundMapPass`]): `vs_ground_map` puts the patches in the
/// map's view, `fs_ground_map` writes their albedo; the back culled, depth tested and written
/// as in the scene pass (`ground_layout`: the ground's own group, 1).
fn ground_map_pass(gpu: &GpuShared, ground_layout: &wgpu::BindGroupLayout) -> GroundMapPass {
    let device = &gpu.device;
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("terrain ground map"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 8,
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let uniform = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("terrain ground map"),
        size: std::mem::size_of::<GroundMapGpu>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("terrain ground map"),
        layout: &layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 8,
            resource: uniform.as_entire_binding(),
        }],
    });
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("terrain ground map"),
        bind_group_layouts: &[Some(&gpu.frame_layout), Some(ground_layout), Some(&layout)],
        immediate_size: 0,
    });
    let shader = gpu.shader("terrain", SHADER, true);
    let buffers = [Some(TerrainVertex::layout()), Some(ChunkInstance::layout())];
    let constants = [("TERRAIN_OFF", GROUND_MAP_OFF as f64)];
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("terrain ground map"),
        layout: Some(&pl),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_ground_map"),
            compilation_options: Default::default(),
            buffers: &buffers,
        },
        primitive: wgpu::PrimitiveState {
            cull_mode: Some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(gpu.depth_state(true)),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_ground_map"),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &constants,
                ..Default::default()
            },
            targets: &[Some(wgpu::ColorTargetState {
                format: GroundAlbedoView::FORMAT,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });
    GroundMapPass {
        pipeline,
        uniform,
        group,
        instances: GrowBuffer::new(
            device,
            "terrain ground map instances",
            wgpu::BufferUsages::VERTEX,
            1024 * std::mem::size_of::<ChunkInstance>() as u64,
        ),
    }
}

/// Paint map rows written a frame (2 MB of each layer at 2048 texels a row).
const PAINT_ROWS_PER_FRAME: u32 = 256;

/// Write rows `rows` of a paint map into both layers of its texture.
fn write_paint_rows(
    gpu: &GpuShared,
    tex: &wgpu::Texture,
    map: &PaintMap,
    rows: std::ops::Range<u32>,
) {
    let size = map.size;
    let span = (rows.start * size) as usize..(rows.end * size) as usize;
    for (z, texels) in [&map.paint, &map.tint].into_iter().enumerate() {
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: tex,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: rows.start,
                    z: z as u32,
                },
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(&texels[span.clone()]),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size * 4),
                rows_per_image: Some(rows.len() as u32),
            },
            wgpu::Extent3d {
                width: size,
                height: rows.len() as u32,
                depth_or_array_layers: 1,
            },
        );
    }
}

/// Write a roads' map into the paint map texture's third layer (4 bytes a texel, 16 MB for a
/// 2048² map: once per bake, every hundred meters or so the camera goes).
fn write_track_map(gpu: &GpuShared, tex: &wgpu::Texture, map: &TrackMap) {
    gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: tex,
            mip_level: 0,
            origin: wgpu::Origin3d { x: 0, y: 0, z: 2 },
            aspect: wgpu::TextureAspect::All,
        },
        bytemuck::cast_slice(&map.texels),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(map.size * 4),
            rows_per_image: Some(map.size),
        },
        wgpu::Extent3d {
            width: map.size,
            height: map.size,
            depth_or_array_layers: 1,
        },
    );
}

/// How the air hides land at a distance, for the quadtree walk (`SelectInput::detail`): its
/// gas, its haze and the weather's height fog, each thinning exponentially with height above
/// the planet's sea level, integrated along the straight path from the camera's height to the
/// patch's (the renderer's own aerial perspective and `height_fog_optical_depth` in
/// lib_frame.wgsl fade the land the same way).
#[derive(Clone, Copy, Debug)]
struct Haze {
    /// Layers: extinction per meter at `base` (green), scale height (m), base height (m).
    layers: [(f64, f64, f64); 3],
    /// The fog never hides more than `FogSettings::max_opacity`.
    fog_floor: f64,
}

impl Haze {
    /// The haze around the planet at `position` (radius `radius`): the sky's air only if it is
    /// this planet's, and the fog with it. None without either.
    fn new(
        atmosphere: Option<&engine_render::Atmosphere>,
        fog: Option<&engine_render::FogSettings>,
        position: DVec3,
        radius: f64,
    ) -> Option<Self> {
        let a = atmosphere.filter(|a| {
            a.enabled
                && a.density_scale > 0.0
                && (a.planet_center - position).length() < radius * 0.01 + 1000.0
        })?;
        let ds = a.density_scale as f64;
        let gas = (
            a.rayleigh_scattering[1] as f64 * ds,
            a.rayleigh_scale_height as f64,
            0.0,
        );
        let dust = (
            (a.mie_scattering[1] + a.mie_absorption[1]) as f64 * ds,
            a.mie_scale_height as f64,
            0.0,
        );
        let mist = fog.map_or((0.0, 1.0, 0.0), |f| {
            (
                f.density.max(0.0) as f64,
                1.0 / f.height_falloff.max(1e-5) as f64,
                f.base_height as f64,
            )
        });
        Some(Self {
            layers: [gas, dust, mist],
            fog_floor: fog.map_or(0.0, |f| 1.0 - f.max_opacity.clamp(0.0, 1.0) as f64),
        })
    }

    /// Layer `i`'s density at height `h` against its density at its base.
    fn density(&self, i: usize, h: f64) -> f64 {
        let (_, scale, base) = self.layers[i];
        (-((h - base).max(-100.0)) / scale).exp()
    }

    /// Optical depth of layer `i` along `len` meters from height `h0` to `h1`, with its
    /// density at `h0` (`e0`).
    fn depth(&self, i: usize, e0: f64, h0: f64, h1: f64, len: f64) -> f64 {
        let (beta, scale, _) = self.layers[i];
        if beta <= 0.0 {
            return 0.0;
        }
        let dh = h1 - h0;
        let mean = if dh.abs() > 0.01 {
            scale * (e0 - self.density(i, h1)) / dh
        } else {
            e0
        };
        beta * len * mean
    }

    /// The haze seen from height `h0`, each layer's density there worked out once (for a
    /// walk's many patches, all seen from the camera's height).
    fn seen_from(self, h0: f64) -> HazeFrom {
        HazeFrom {
            haze: self,
            h0,
            e0: [0, 1, 2].map(|i| self.density(i, h0)),
        }
    }

    /// The air's transmittance from the camera at height `h0` to land at `h1`, `len` away.
    #[cfg(test)]
    fn transmittance(&self, h0: f64, h1: f64, len: f64) -> f64 {
        self.seen_from(h0).transmittance(h1, len)
    }

    /// The share of the split distance that holds there: 1 in clear air, 1 / (1 + k) where
    /// the haze hides everything (see [`HazeFrom::detail`]).
    #[cfg(test)]
    fn detail(&self, h0: f64, h1: f64, len: f64, k: f64) -> f64 {
        self.seen_from(h0).detail(h1, len, k)
    }
}

/// [`Haze`] from one height, `h0`, with each layer's density there (`e0`).
#[derive(Clone, Copy, Debug)]
struct HazeFrom {
    haze: Haze,
    h0: f64,
    e0: [f64; 3],
}

impl HazeFrom {
    /// The air's transmittance to land at `h1`, `len` away.
    fn transmittance(&self, h1: f64, len: f64) -> f64 {
        let (h, h0, e0) = (&self.haze, self.h0, self.e0);
        let air = (-(h.depth(0, e0[0], h0, h1, len) + h.depth(1, e0[1], h0, h1, len))).exp();
        let fog = (-h.depth(2, e0[2], h0, h1, len)).exp().max(h.fog_floor);
        air * fog
    }

    /// The share of the split distance that holds at land at `h1`, `len` away: 1 in clear
    /// air, 1 / (1 + k) where the haze hides everything. The haze's share is squared, as
    /// Cesium's fog factor `1 - exp(-(d ρ)²)` is, so land the air only veils keeps its detail.
    fn detail(&self, h1: f64, len: f64, k: f64) -> f64 {
        let hidden = 1.0 - self.transmittance(h1, len);
        1.0 / (1.0 + k * hidden * hidden)
    }
}

/// The parts of [`TerrainFeature`]'s prepare, timed for the hitch lists (`render.cpu.terrain:
/// <part>` in `Diagnostics`, under the renderer's own `prepare terrain`).
struct Steps {
    at: std::time::Instant,
    done: Vec<(&'static str, f64)>,
}

impl Steps {
    fn start() -> Self {
        Self {
            at: std::time::Instant::now(),
            done: Vec::new(),
        }
    }

    /// The part since the last mark is done.
    fn mark(&mut self, name: &'static str) {
        let now = std::time::Instant::now();
        let ms = now.duration_since(self.at).as_secs_f64() * 1000.0;
        self.at = now;
        // (A part done once a planet adds up over the planets.)
        match self.done.iter_mut().find(|(n, _)| *n == name) {
            Some(part) => part.1 += ms,
            None => self.done.push((name, ms)),
        }
    }

    /// Start the next part now (time spent outside the prepare is nobody's part).
    fn resume(&mut self) {
        self.at = std::time::Instant::now();
    }

    fn publish(self, out: &mut PrepareOut) {
        for (name, ms) in self.done {
            out.set(format!("render.cpu.terrain: {name}"), ms);
        }
    }
}

/// A patch built on a worker, for a terrain at a version (patches of an older version, or of
/// a terrain that is gone, are dropped).
struct FinishedPatch {
    planet: Entity,
    version: u64,
    mesh: crate::chunk::ChunkMesh,
}

/// Threads that build terrain patches, so neither the frame nor the render step ever waits
/// for one. The render step hands them the patches it wants each frame, most urgent first
/// ([`PatchWorkers::request`]); a patch nobody asks for any more is dropped before it starts,
/// so after a fast turn or climb the threads build what the view needs now, not what it
/// needed a second ago (Cesium's request culling while moving, Unreal's streaming priority).
/// Finished patches come back through a channel; the render step uploads them a few a frame.
struct PatchWorkers {
    queue: Arc<(Mutex<PatchQueue>, Condvar)>,
    done: Mutex<Receiver<FinishedPatch>>,
    threads: usize,
}

#[derive(Default)]
struct PatchQueue {
    /// Patches asked for and not started: priority (lower first), the planet's version and
    /// shape, and whether it stays queued until built (an edited patch).
    waiting: HashMap<(Entity, NodeKey), (f64, u64, ChunkSource, bool)>,
    /// Patches a thread is building.
    started: HashSet<(Entity, NodeKey)>,
    /// Patches built and not yet taken up by the render step ([`PatchWorkers::taken`]): asked
    /// for again meanwhile (they are still missing from the view), they are not built again.
    built: HashSet<(Entity, NodeKey)>,
}

/// A patch wanted this frame: priority (lower first), the patch, whether it stays queued
/// until built.
type Want = (f64, NodeKey, bool);

impl PatchWorkers {
    /// Half the cores (the frame's own systems and the GPU driver keep the rest).
    fn new() -> Self {
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
        Self::with_threads((cores / 2).clamp(2, 12))
    }

    fn with_threads(threads: usize) -> Self {
        let (done_tx, done) = channel();
        let queue = Arc::new((Mutex::new(PatchQueue::default()), Condvar::new()));
        for i in 0..threads {
            let queue = queue.clone();
            let done_tx = done_tx.clone();
            std::thread::Builder::new()
                .name(format!("terrain-patches-{i}"))
                .spawn(move || {
                    loop {
                        // The most urgent patch (the lock is held only while taking it).
                        let (planet, key, version, src) = {
                            let (lock, ready) = &*queue;
                            let Ok(mut q) = lock.lock() else {
                                return;
                            };
                            while q.waiting.is_empty() {
                                q = match ready.wait(q) {
                                    Ok(q) => q,
                                    Err(_) => return,
                                };
                            }
                            let (&id, _) = q
                                .waiting
                                .iter()
                                .min_by(|a, b| a.1.0.total_cmp(&b.1.0))
                                .expect("not empty");
                            let (_, version, src, _) = q.waiting.remove(&id).expect("queued");
                            q.started.insert(id);
                            (id.0, id.1, version, src)
                        };
                        let mesh = build_chunk(&src, key);
                        if let Ok(mut q) = queue.0.lock() {
                            q.started.remove(&(planet, key));
                            q.built.insert((planet, key));
                        }
                        let done = FinishedPatch {
                            planet,
                            version,
                            mesh,
                        };
                        if done_tx.send(done).is_err() {
                            return;
                        }
                    }
                })
                .expect("spawn a terrain patch thread");
        }
        Self {
            queue,
            done: Mutex::new(done),
            threads,
        }
    }

    fn threads(&self) -> usize {
        self.threads
    }

    /// The patches `planet` wants now, in place of what it asked for before: new ones are
    /// queued, queued ones take their new priority, and queued ones it no longer wants are
    /// dropped (returned) unless they stay until built. Patches being built carry on.
    fn request(
        &self,
        planet: Entity,
        version: u64,
        src: &ChunkSource,
        wants: &[Want],
    ) -> Option<Vec<NodeKey>> {
        let (lock, ready) = &*self.queue;
        let mut q = lock.lock().ok()?;
        let wanted: HashSet<NodeKey> = wants.iter().map(|w| w.1).collect();
        let mut dropped = Vec::new();
        q.waiting.retain(|(p, k), job| {
            let keep = *p != planet || job.3 || (wanted.contains(k) && job.1 == version);
            if !keep {
                dropped.push(*k);
            }
            keep
        });
        for &(priority, key, stays) in wants {
            let id = (planet, key);
            if q.started.contains(&id) || q.built.contains(&id) {
                continue;
            }
            match q.waiting.get_mut(&id) {
                Some(job) => {
                    job.0 = priority;
                    job.2 = src.clone();
                    job.3 |= stays;
                }
                None => {
                    q.waiting
                        .insert(id, (priority, version, src.clone(), stays));
                }
            }
        }
        ready.notify_all();
        Some(dropped)
    }

    /// The render step is done with these finished patches (uploaded or thrown away): they may
    /// be built again when asked for.
    fn taken(&self, patches: &[(Entity, NodeKey)]) {
        if patches.is_empty() {
            return;
        }
        if let Ok(mut q) = self.queue.0.lock() {
            for id in patches {
                q.built.remove(id);
            }
        }
    }

    /// Patches finished since the last call.
    fn take_done(&self) -> Vec<FinishedPatch> {
        self.done
            .lock()
            .map(|rx| rx.try_iter().collect())
            .unwrap_or_default()
    }
}

/// Free the vertex slots of a planet's patches unused for a while (once a frame while the pool
/// is filling up: the scan walks every node the planet knows).
fn free_stale(pool: &mut SlotPool, state: &mut PlanetState) {
    for k in state.lod.stale(30) {
        if let Some(c) = state.chunks.remove(&k) {
            pool.release(c.slot);
        }
        state.lod.unbuild(k);
    }
}

/// Upload a finished patch into a vertex slot. False when there is no room.
fn upload(
    pool: &mut SlotPool,
    state: &mut PlanetState,
    m: crate::chunk::ChunkMesh,
    gpu_shared: &GpuShared,
    max_slots: u32,
) -> bool {
    let slot = match state.chunks.get(&m.key) {
        Some(c) => Some(c.slot),
        None => pool.alloc(&gpu_shared.device, max_slots),
    };
    let Some(slot) = slot else {
        return false;
    };
    pool.write(&gpu_shared.queue, slot, &m.vertices);
    state
        .lod
        .set_built(m.key, m.min_height, m.max_height, m.center, m.radius);
    state.uploads = state.uploads.wrapping_add(1);
    state.chunks.insert(
        m.key,
        ChunkGpu {
            slot,
            stamp: state.uploads,
            origin: m.origin,
            center: m.center,
            radius: m.radius,
            spacing: m.spacing,
            water: m.water,
            skip: m.skip,
            cut: m.cut,
            ray_index: m
                .ray_indices
                .as_deref()
                .filter(|_| pool.blas)
                .map(|list| ray_index_buffer(&gpu_shared.device, list)),
        },
    );
    true
}

/// An index buffer the ray-traced scene builds a patch from (a cut patch's own list).
fn ray_index_buffer(device: &wgpu::Device, list: &[u16]) -> (Arc<wgpu::Buffer>, u32) {
    use wgpu::util::DeviceExt;
    let mut bytes: Vec<u8> = bytemuck::cast_slice(list).to_vec();
    bytes.resize(bytes.len().next_multiple_of(4).max(4), 0);
    let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("terrain cut patch rays"),
        contents: &bytes,
        usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::BLAS_INPUT,
    });
    (Arc::new(buffer), list.len() as u32)
}

/// Latitude (radians) up to which rock is hot enough to melt (about 1000 °C at the surface,
/// by the climate's equator-to-pole profile); negative when it is nowhere. The vertices'
/// temperatures stop at 60 °C, so the shader finds the melt from this instead.
fn melt_latitude(c: &crate::shape::Climate) -> f32 {
    const MELT_C: f32 = 1000.0;
    if c.equator_c <= MELT_C {
        return -1.0;
    }
    if c.pole_c >= MELT_C {
        return 2.0;
    }
    // t = pole + (equator − pole) cos^1.6(lat), as `PlanetShape::sample` has it.
    let k = (MELT_C - c.pole_c) / (c.equator_c - c.pole_c);
    k.powf(1.0 / 1.6).acos()
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_render::features::{compose_shader, validate_wgsl};

    /// The ray scene names each patch apart (its terrain, level, face and place), takes a patch
    /// built again for a new version also when a terrain's stamps start again, and keeps a
    /// terrain that never moved, or moved only with a world shift, in the still structure.
    #[test]
    fn each_patch_of_ground_is_a_geometry_of_its_own_in_the_rays() {
        let e = |i| Entity::from_raw_u32(i).expect("an entity");
        let node = |face, level, x, y| NodeKey { face, level, x, y };
        let keys = [
            ray_key(e(1), node(0, 3, 1, 2)),
            ray_key(e(1), node(0, 3, 2, 1)),
            ray_key(e(1), node(1, 3, 1, 2)),
            ray_key(e(1), node(0, 4, 1, 2)),
            ray_key(e(2), node(0, 3, 1, 2)),
            ray_key(e(1), node(0, 20, 1 << 20, (1 << 20) - 1)),
        ];
        let unique: HashSet<RayKey> = keys.iter().copied().collect();
        assert_eq!(unique.len(), keys.len());
        assert_ne!(ray_version(1, 5), ray_version(1, 6));
        assert_ne!(ray_version(1, 5), ray_version(2, 5));
        // Where a terrain moved.
        let mut rays = GroundRays::default();
        let (p, q) = (DVec3::new(1.0, 2.0, 3.0), DQuat::IDENTITY);
        assert_eq!(rays.moved(e(1), p, q, 10), 0);
        assert_eq!(rays.moved(e(1), p, q, 11), 0);
        assert_eq!(rays.moved(e(1), p + DVec3::X, q, 12), 12);
        assert_eq!(rays.moved(e(1), p + DVec3::X, q, 13), 12);
        assert_eq!(ray_still_from(0, 0, true), 0);
        assert_eq!(ray_still_from(12, 0, true), 12 + RAY_STILL_FRAMES);
        // Moved with the world: still, unless the scene has it already.
        assert_eq!(ray_still_from(12, 12, false), 0);
        assert_eq!(ray_still_from(12, 12, true), 12 + RAY_STILL_FRAMES);
    }

    #[test]
    fn an_image_drawn_while_the_ground_loads_is_drawn_again_when_it_is_there() {
        let t0 = std::time::Instant::now();
        let key = (
            Entity::from_raw_u32(1).expect("an entity"),
            NodeKey {
                face: 0,
                level: 3,
                x: 0,
                y: 0,
            },
        );
        let poses = HashMap::from([(key.0, 7u64)]);
        let mut f = GroundStill::default();
        // Drawn while patches are lacking: a parent stands in.
        f.begin(true, &poses, true, t0);
        f.lacks();
        assert!(f.into_image && f.patch(key, 1));
        f.end(t0);
        assert!(!f.ask);
        // Still loading: held, then drawn again after a while.
        f.begin(true, &poses, false, t0);
        f.lacks();
        assert!(!f.patch(key, 1));
        f.end(t0 + STILL_HOLD);
        assert!(!f.ask);
        f.begin(true, &poses, false, t0);
        f.lacks();
        f.end(t0 + STILL_LOADING);
        assert!(f.ask);
        // The ground is there: drawn again as soon as the image has been held.
        f.begin(true, &poses, false, t0);
        f.end(t0 + STILL_HOLD);
        assert!(f.ask);
        f.begin(true, &poses, true, t0 + STILL_HOLD);
        assert!(f.patch(key, 1));
        f.end(t0 + STILL_HOLD);
        // Whole: nothing more to ask, however long it is held.
        f.begin(true, &poses, false, t0);
        assert!(!f.patch(key, 1));
        f.end(t0 + STILL_LOADING * 10);
        assert!(!f.ask);
    }

    #[test]
    fn far_ground_stays_in_the_image_and_only_new_patches_are_drawn_on_top() {
        let t0 = std::time::Instant::now();
        let later = t0 + STILL_HOLD;
        let key = |x: u32| {
            (
                Entity::from_raw_u32(1).expect("an entity"),
                NodeKey {
                    face: 0,
                    level: 3,
                    x,
                    y: 0,
                },
            )
        };
        // The patches' terrain at a place, and a moon that moves every frame and casts nothing.
        let mut frame = 0u64;
        let mut at = |place: u64| {
            frame += 1;
            let moon = Entity::from_raw_u32(2).expect("an entity");
            HashMap::from([(key(0).0, place), (moon, frame)])
        };
        let mut f = GroundStill::default();
        // Off: every patch drawn on top, nothing asked.
        f.begin(false, &at(7), true, t0);
        assert!(f.patch(key(0), 1) && !f.into_image);
        f.end(t0);
        assert!(!f.ask);
        // On: asks for the image, all on top until the image holds the ground.
        f.begin(true, &at(7), false, t0);
        assert!(f.patch(key(0), 1) && !f.into_image);
        f.end(t0);
        assert!(f.ask);
        f.begin(true, &at(7), true, t0);
        assert!(f.into_image && f.patch(key(0), 1) && f.patch(key(1), 1) && f.patch(key(2), 1));
        f.end(t0);
        assert!(!f.ask);
        // The next frames draw what the image holds no more, and a new patch on top.
        f.begin(true, &at(7), false, later);
        assert!(!f.into_image && !f.patch(key(0), 1) && !f.patch(key(1), 1) && f.patch(key(3), 1));
        f.end(later);
        assert!(!f.ask && f.top == 1);
        // An edited patch is drawn on top and the image asked for, once the hold is over.
        f.begin(true, &at(7), false, t0);
        assert!(f.patch(key(0), 2) && !f.patch(key(1), 1) && !f.patch(key(2), 1));
        f.end(t0);
        assert!(!f.ask);
        f.end(later);
        assert!(f.ask);
        // A top layer of more than half the patches asks too.
        f.begin(true, &at(7), false, later);
        assert!(!f.patch(key(0), 1) && f.patch(key(4), 1) && f.patch(key(5), 1));
        f.end(later);
        assert!(f.ask);
        // A terrain moved: all on top at once, and the ground asked out of the image.
        f.begin(true, &at(8), false, later);
        assert!(f.patch(key(0), 1) && f.patch(key(1), 1));
        f.end(later);
        assert!(f.ask && !f.wanted);
        f.begin(true, &at(9), true, later);
        assert!(f.image.is_none() && f.patch(key(0), 1));
        f.end(later);
        assert!(!f.ask);
    }

    #[test]
    fn weather_texture_follows_the_grid_as_it_moves() {
        use engine_core::math::DVec2;
        let cell = |x: f64, z: f64| SurfaceCell {
            wetness: ((x * 0.37 + z * 0.11).sin() * 0.5 + 0.5) as f32,
            puddle_m: 0.0,
            snow_m: (x.rem_euclid(7.0) * 0.1) as f32,
            scorch: (z.rem_euclid(5.0) * 0.2) as f32,
        };
        // A 16 x 12 grid of 2 m cells whose values belong to the world spot.
        let mut g = Grid2::new(
            DVec2::new(-16.0, -12.0),
            2.0,
            16,
            12,
            SurfaceCell::default(),
        );
        let fill = |g: &mut Grid2<SurfaceCell>| {
            for y in 0..g.height {
                for x in 0..g.width {
                    let p = g.origin + DVec2::new(x as f64, y as f64) * g.cell as f64;
                    g.data[(y * g.width + x) as usize] = cell(p.x, p.y);
                }
            }
        };
        let mut up = SurfaceUpload::default();
        let mut tex = vec![0u16; 16 * 12 * 4];
        let step = |up: &mut SurfaceUpload, g: &Grid2<SurfaceCell>, tex: &mut Vec<u16>| {
            let rects = up.refresh(g, false);
            for [x, y, w, h] in rects {
                for ty in y..y + h {
                    for tx in x..x + w {
                        let at = ((ty * 16 + tx) * 4) as usize;
                        tex[at..at + 4].copy_from_slice(&up.sent[at..at + 4]);
                    }
                }
            }
        };
        let check = |up: &SurfaceUpload, g: &Grid2<SurfaceCell>, tex: &[u16]| {
            for y in 0..g.height {
                for x in 0..g.width {
                    let c = g.data[(y * g.width + x) as usize];
                    let (tx, ty) = ((x + up.base.x) % 16, (y + up.base.y) % 12);
                    let at = ((ty * 16 + tx) * 4) as usize;
                    assert_eq!(tex[at], f16_bits(c.wetness), "cell {x},{y}");
                    assert_eq!(tex[at + 2], f16_bits(c.snow_m), "cell {x},{y}");
                    assert_eq!(tex[at + 3], f16_bits(c.scorch), "cell {x},{y}");
                }
            }
        };
        fill(&mut g);
        step(&mut up, &g, &mut tex);
        check(&up, &g, &tex);
        // Moves of a few cells each way (only the new strips and a band are sent), a change
        // the bands catch within `SURFACE_UPLOAD_FRAMES` frames, and a jump past the grid.
        for (dx, dy) in [(3, 0), (0, -2), (-5, 4), (1, 1), (0, 0), (-16, 0), (40, 7)] {
            g.origin += DVec2::new(dx as f64, dy as f64) * g.cell as f64;
            fill(&mut g);
            // World-fixed values: right from the first frame after the move.
            step(&mut up, &g, &mut tex);
            check(&up, &g, &tex);
        }
        // A change anywhere arrives within the bands' round.
        g.data[(7 * 16 + 9) as usize].snow_m = 2.5;
        for _ in 0..SURFACE_UPLOAD_FRAMES {
            step(&mut up, &g, &mut tex);
        }
        check(&up, &g, &tex);
        // Without a change, a moved grid re-sends only what came in.
        g.origin += DVec2::new(2.0 * g.cell as f64, 0.0);
        fill(&mut g);
        let sent: u32 = up.refresh(&g, false).iter().map(|r| r[2] * r[3]).sum();
        assert!(sent <= 2 * 12 + 16 * 2, "{sent}");
        // A world shift that only moves carries the grid with its cells as they are (not a
        // whole number of cells): nothing is sent again, for a round of bands, and the ground
        // colour map, whose version counts the sends, stays as drawn. One that turns has the
        // grid sampled again, sent as it comes.
        tex.copy_from_slice(&up.sent);
        for _ in 0..SURFACE_UPLOAD_FRAMES {
            step(&mut up, &g, &mut tex);
        }
        check(&up, &g, &tex);
        let shift = engine_world::WorldShift::translate(DVec3::new(-1234.3, 5.0, 877.9));
        up.follow(&shift);
        g.origin += DVec2::new(shift.translation.x, shift.translation.z);
        for _ in 0..SURFACE_UPLOAD_FRAMES {
            assert!(up.refresh(&g, false).is_empty());
        }
        check(&up, &g, &tex);
        let origin = up.origin;
        up.follow(&engine_world::WorldShift {
            rotation: DQuat::from_rotation_y(0.3),
            ..shift
        });
        assert_eq!(up.origin, origin);
    }

    /// The weather band as it was before cells with unchanged bits were skipped: every
    /// texel of a rectangle converted, a modulo a texel. The lockstep test below runs it
    /// beside [`SurfaceUpload`].
    #[derive(Default)]
    struct OldSurfaceUpload {
        origin: Option<DVec2>,
        base: UVec2,
        sent: Vec<u16>,
        row: u32,
        far: [f32; 2],
    }

    impl OldSurfaceUpload {
        fn refresh(&mut self, g: &Grid2<SurfaceCell>, fresh: bool) -> Vec<[u32; 4]> {
            let (w, h) = (g.width, g.height);
            if w == 0 || h == 0 {
                return Vec::new();
            }
            let shift = self.origin.and_then(|o| {
                let s = (g.origin - o) / g.cell as f64;
                let r = s.round();
                ((s - r).abs().max_element() < 1e-3 && r.x.abs() < w as f64 && r.y.abs() < h as f64)
                    .then(|| IVec2::new(r.x as i32, r.y as i32))
            });
            let n = (w * h) as usize * 4;
            let mut rects: Vec<[u32; 4]> = Vec::new();
            match shift {
                Some(d) if !fresh && self.sent.len() == n => {
                    if d != IVec2::ZERO {
                        self.base = UVec2::new(
                            (self.base.x as i32 + d.x).rem_euclid(w as i32) as u32,
                            (self.base.y as i32 + d.y).rem_euclid(h as i32) as u32,
                        );
                        self.origin = Some(g.origin);
                        let span = |d: i32, size: u32, base: u32| -> Option<(u32, u32)> {
                            let (from, len) = if d > 0 {
                                (size - d as u32, d as u32)
                            } else if d < 0 {
                                (0, (-d) as u32)
                            } else {
                                return None;
                            };
                            Some(((from + base) % size, len))
                        };
                        if let Some((x0, len)) = span(d.x, w, self.base.x) {
                            self.convert(g, [x0, 0, len, h]);
                            split_wrap(x0, len, w, |x, cw| rects.push([x, 0, cw, h]));
                        }
                        if let Some((y0, len)) = span(d.y, h, self.base.y) {
                            self.convert(g, [0, y0, w, len]);
                            split_wrap(y0, len, h, |y, ch| rects.push([0, y, w, ch]));
                        }
                    }
                    let band = h.div_ceil(SURFACE_UPLOAD_FRAMES);
                    let (y0, y1) = (self.row, (self.row + band).min(h));
                    self.row = if y1 >= h { 0 } else { y1 };
                    if self.convert(g, [0, y0, w, y1 - y0]) {
                        rects.push([0, y0, w, y1 - y0]);
                    }
                    if self.row == 0 {
                        self.far = beyond_grid(g);
                    }
                }
                _ => {
                    self.origin = Some(g.origin);
                    self.base = UVec2::ZERO;
                    self.row = 0;
                    self.sent.clear();
                    self.sent.resize(n, 0);
                    self.convert(g, [0, 0, w, h]);
                    rects.push([0, 0, w, h]);
                    self.far = beyond_grid(g);
                }
            }
            rects
        }

        fn convert(&mut self, g: &Grid2<SurfaceCell>, [x0, y0, cw, ch]: [u32; 4]) -> bool {
            let (w, h) = (g.width, g.height);
            let mut changed = false;
            for ty in (y0..y0 + ch).map(|y| y % h) {
                let gy = (ty + h - self.base.y) % h;
                let row = &g.data[(gy * w) as usize..((gy + 1) * w) as usize];
                for tx in (x0..x0 + cw).map(|x| x % w) {
                    let c = &row[((tx + w - self.base.x) % w) as usize];
                    let half = [
                        f16_bits(c.wetness),
                        f16_bits(c.puddle_m),
                        f16_bits(c.snow_m),
                        f16_bits(c.scorch),
                    ];
                    let at = ((ty * w + tx) * 4) as usize;
                    if self.sent[at..at + 4] != half {
                        self.sent[at..at + 4].copy_from_slice(&half);
                        changed = true;
                    }
                }
            }
            changed
        }
    }

    /// Skipping the cells whose bits are unchanged sends exactly what converting every cell
    /// sent: the same halves, rectangles, base, band row and far values, frame by frame,
    /// through changes too small for a half, -0/+0 and NaN flips, subnormals, moves of whole
    /// cells both ways (wrapping), moves of part of a cell and past the grid, fresh textures
    /// and world shifts that only move. And every texel's halves are its source bits'.
    #[test]
    fn the_weather_band_skips_unchanged_cells_and_sends_what_it_sent() {
        use engine_core::math::DVec2;
        let (w, h) = (24u32, 18u32);
        let mut g = Grid2::new(DVec2::new(-24.0, -18.0), 2.0, w, h, SurfaceCell::default());
        let mut new = SurfaceUpload::default();
        let mut old = OldSurfaceUpload::default();
        let mut seed = 0x2545_f491_u32;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        let specials = [
            0.0,
            -0.0,
            f32::NAN,
            f32::INFINITY,
            1e-40,
            -1e-40,
            6.1e-5,
            0.5,
            0.5 + 1e-6,
            70000.0,
        ];
        let mut sends = 0;
        for frame in 0..3000 {
            // Some cells change: by a random value, a special one, or less than a half's step.
            for _ in 0..(next() % 40) {
                let i = (next() % (w * h)) as usize;
                let c = &mut g.data[i];
                let v = match next() % 4 {
                    0 => specials[(next() % specials.len() as u32) as usize],
                    1 => f32::from_bits(next()),
                    2 => f32::from_bits(c.wetness.to_bits() ^ 1),
                    _ => (next() % 1000) as f32 / 999.0,
                };
                match next() % 4 {
                    0 => c.wetness = v,
                    1 => c.puddle_m = v,
                    2 => c.snow_m = v,
                    _ => c.scorch = v,
                }
            }
            // Now and then the grid moves: whole cells either way, part of a cell, past it.
            let fresh = next() % 97 == 0;
            match next() % 23 {
                0 => {
                    let d = DVec2::new((next() % 9) as f64 - 4.0, (next() % 7) as f64 - 3.0);
                    g.origin += d * g.cell as f64;
                }
                1 => g.origin += DVec2::new(0.37, -0.11),
                2 => g.origin += DVec2::new(w as f64 * 3.0, 0.0),
                3 => {
                    let shift = engine_world::WorldShift::translate(DVec3::new(-64.0, 3.0, 22.0));
                    new.follow(&shift);
                    let o = old.origin.as_mut();
                    if let Some(o) = o {
                        *o += DVec2::new(shift.translation.x, shift.translation.z);
                    }
                    g.origin += DVec2::new(shift.translation.x, shift.translation.z);
                }
                _ => {}
            }
            let a = new.refresh(&g, fresh);
            let b = old.refresh(&g, fresh);
            assert_eq!(a, b, "frame {frame}: rectangles");
            sends += a.len();
            assert_eq!(new.sent, old.sent, "frame {frame}: halves");
            assert_eq!((new.base, new.row), (old.base, old.row), "frame {frame}");
            assert_eq!(new.origin, old.origin, "frame {frame}");
            assert_eq!(
                new.far.map(f32::to_bits),
                old.far.map(f32::to_bits),
                "frame {frame}"
            );
            for (t, bits) in new.src.iter().enumerate() {
                let halves = bits.map(|b| f16_bits(f32::from_bits(b)));
                assert_eq!(
                    new.sent[t * 4..t * 4 + 4],
                    halves,
                    "frame {frame}: texel {t}"
                );
            }
        }
        // (The run sent every kind of rectangle many times.)
        assert!(sends > 2000, "{sends}");
    }

    #[test]
    fn haze_coarsens_only_land_the_air_hides() {
        let radius = 6.36e6;
        let mut air = engine_render::Atmosphere::earth();
        air.planet_center = DVec3::ZERO;
        air.planet_radius = radius;
        // The terrain's position is its planet's center.
        let at = DVec3::ZERO;
        let clear = engine_render::FogSettings {
            density: 0.0,
            ..Default::default()
        };
        // Someone else's air, or none: no haze.
        assert!(Haze::new(None, Some(&clear), at, radius).is_none());
        let far = DVec3::new(0.0, 3.0 * radius, 0.0);
        assert!(Haze::new(Some(&air), Some(&clear), far, radius).is_none());
        let h = Haze::new(Some(&air), Some(&clear), at, radius).unwrap();
        // Close land keeps its detail; detail falls with distance, never below 1 / (1 + k).
        let d = |len: f64| h.detail(2.0, 0.0, len, 3.0);
        assert!(d(50.0) > 0.99, "{}", d(50.0));
        assert!(d(1000.0) > 0.99, "{}", d(1000.0));
        assert!(d(20_000.0) < d(5_000.0));
        assert!(d(1e7) >= 0.25 - 1e-9);
        // Looking down from high up crosses less air than along the ground.
        assert!(h.detail(30_000.0, 0.0, 30_000.0, 3.0) > d(30_000.0));
        // Fog thickens the haze, but never hides more than its `max_opacity`.
        let fog = engine_render::FogSettings {
            density: 0.002,
            max_opacity: 0.8,
            ..Default::default()
        };
        let foggy = Haze::new(Some(&air), Some(&fog), at, radius).unwrap();
        assert!(foggy.transmittance(2.0, 0.0, 2000.0) < h.transmittance(2.0, 0.0, 2000.0));
        let (deep, air_only) = (
            foggy.transmittance(2.0, 0.0, 1e5),
            h.transmittance(2.0, 0.0, 1e5),
        );
        assert!(deep >= air_only * 0.2 * (1.0 - 1e-6), "{deep} {air_only}");
    }

    /// The haze's detail with each layer's density at the camera's height worked out once
    /// is the detail as it was worked out before (27 Nov 2026), bit for bit: clear air, fog,
    /// fog under the camera and above it, nearly level and steep, near and far.
    #[test]
    fn the_haze_seen_from_one_height_is_the_haze_as_before() {
        fn depth(h: &Haze, i: usize, h0: f64, h1: f64, len: f64) -> f64 {
            let (beta, scale, base) = h.layers[i];
            if beta <= 0.0 {
                return 0.0;
            }
            let e = |h: f64| (-((h - base).max(-100.0)) / scale).exp();
            let dh = h1 - h0;
            let mean = if dh.abs() > 0.01 {
                scale * (e(h0) - e(h1)) / dh
            } else {
                e(h0)
            };
            beta * len * mean
        }
        fn detail(h: &Haze, h0: f64, h1: f64, len: f64, k: f64) -> f64 {
            let air = (-(depth(h, 0, h0, h1, len) + depth(h, 1, h0, h1, len))).exp();
            let fog = (-depth(h, 2, h0, h1, len)).exp().max(h.fog_floor);
            let hidden = 1.0 - air * fog;
            1.0 / (1.0 + k * hidden * hidden)
        }
        let radius = 6.36e6;
        let mut air = engine_render::Atmosphere::earth();
        air.planet_center = DVec3::ZERO;
        air.planet_radius = radius;
        let fogs = [
            engine_render::FogSettings {
                density: 0.0,
                ..Default::default()
            },
            engine_render::FogSettings {
                density: 0.002,
                max_opacity: 0.8,
                ..Default::default()
            },
            engine_render::FogSettings {
                density: 0.01,
                base_height: 120.0,
                height_falloff: 0.02,
                max_opacity: 1.0,
                ..Default::default()
            },
        ];
        let mut n = 0;
        for fog in &fogs {
            let h = Haze::new(Some(&air), Some(fog), DVec3::ZERO, radius).unwrap();
            for h0 in [-300.0, -0.004, 0.0, 2.0, 2.005, 119.99, 1500.0, 3e4, 4e5] {
                let from = h.seen_from(h0);
                for h1 in [
                    -5075.0, -80.0, 0.0, 1.995, 2.0, 2.009, 2.011, 121.0, 900.0, 8848.0,
                ] {
                    for len in [0.0, 0.5, 40.0, 3000.0, 2.5e4, 3e5, 4e6] {
                        for k in [0.0, 1.0, 3.0] {
                            let (a, b) = (from.detail(h1, len, k), detail(&h, h0, h1, len, k));
                            assert_eq!(a.to_bits(), b.to_bits(), "{h0} {h1} {len} {k}: {a} {b}");
                            n += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(n, 3 * 9 * 10 * 7 * 3);
    }

    /// The ground colour map's walk on a planet the size of the Earth, its lowest point 5 km
    /// down (as the home planet's), the ground 0 to 10 m high, the eye 2 m up at the middle of a
    /// level-3 patch (1,250 km across). The patch's three siblings lie behind the horizon, so the
    /// view's walk never builds them. The map's walk reaches the patch under the eye, about a
    /// texel between vertices, and covers the square once, holding back where only coarser
    /// patches are resident. Patches behind the horizon never hold it back, even where the
    /// square would take them in (it used to stop at their parent, 2,500 km across, when the
    /// LOD culled patches in view, the eye's own among them).
    #[test]
    fn the_ground_maps_walk_reaches_the_eyes_patch_on_a_planet() {
        use crate::cube::{SurfaceMap, TerrainDomain};
        let map = SurfaceMap::new(TerrainDomain::Sphere, 6.371e6);
        let mut lod = Lod::new(map, (-5075.0, 3000.0), 0.5);
        let eye = map.position(2, 0.375, 0.375, 2.0);
        // The view's walks until they want nothing more, each patch built at 0 to 10 m.
        let all = |_: DVec3, _: f64| true;
        let mut chunks = HashMap::new();
        for _ in 0..64 {
            let sel = lod.select(&SelectInput {
                camera: eye,
                split_factor: 3.0,
                merge_factor: Some(3.0),
                visible: &all,
                min_size: 0.0,
                detail: None,
            });
            if sel.missing.is_empty() {
                break;
            }
            for (_, k) in sel.missing {
                let b = lod.estimate(k, 0.0, 10.0);
                lod.set_built(k, 0.0, 10.0, b.center, b.radius);
                let c = ChunkGpu {
                    slot: 0,
                    stamp: 1,
                    origin: b.center,
                    center: b.center,
                    radius: b.radius,
                    spacing: map.node_size(k.level) / QUADS as f64,
                    water: false,
                    skip: SkipCost::default(),
                    cut: false,
                    ray_index: None,
                };
                chunks.insert(k, c);
            }
        }
        // The square around the eye, in the eye's frame (up along +y), as the map takes it.
        let frame = DQuat::from_rotation_arc(eye.normalize(), DVec3::Y);
        let reach = GroundAlbedoView::REACH_FROM_EYE_M as f64;
        let depth = GroundAlbedoView::HALF_DEPTH_M as f64;
        let inside = |c: DVec3, r: f64| {
            let rel = frame * (c - eye);
            rel.x.abs() <= reach + r && rel.z.abs() <= reach + r && rel.y.abs() <= depth + r
        };
        let under = |level| map.node_at(eye, level).expect("on the planet");
        // What the walk has to pass over.
        let missing: Vec<NodeKey> = (under(2).children().into_iter())
            .filter(|k| !chunks.contains_key(k))
            .collect();
        assert_eq!(missing.len(), 3);
        assert!(
            missing
                .iter()
                .all(|k| lod.behind_horizon_from(*k, &lod.nodes[k], eye))
        );
        // Even a square that takes in every patch reaches the eye's.
        let everything = |_: DVec3, _: f64| true;
        assert!(ground_map_walk(&lod, &chunks, eye, &everything).contains(&under(18)));
        let walked = ground_map_walk(&lod, &chunks, eye, &inside);
        let coarsest = walked.iter().map(|k| k.level).min().expect("patches");
        assert!(coarsest >= 15, "a patch of level {coarsest}");
        assert!(walked.contains(&under(18)));
        assert!(chunks[&under(18)].spacing < 2.0 * GroundAlbedoView::TEXEL_M as f64);
        // Every point of the square in exactly one patch walked.
        let n = 33;
        for i in 0..n {
            for j in 0..n {
                let s = |k: usize| (k as f64 / (n - 1) as f64 * 2.0 - 1.0) * reach;
                let p = eye + frame.inverse() * DVec3::new(s(i), 0.0, s(j));
                let (face, a, b) = map.face_coords(p).expect("on the planet");
                let holding = walked.iter().filter(|k| {
                    let (lo, size) = k.face_rect();
                    k.face == face
                        && (lo.x..lo.x + size).contains(&a)
                        && (lo.y..lo.y + size).contains(&b)
                });
                assert_eq!(holding.count(), 1, "the point {i}, {j} of the square");
            }
        }
    }

    #[test]
    fn shaders_validate() {
        validate_wgsl("terrain", &compose_shader(SHADER, true)).unwrap();
        validate_wgsl("terrain shadow", &compose_shader(SHADOW_SHADER, false)).unwrap();
    }

    #[test]
    fn half_floats() {
        assert_eq!(f16_bits(0.0), 0);
        assert_eq!(f16_bits(1.0), 0x3c00);
        assert_eq!(f16_bits(-2.0), 0xc000);
        assert_eq!(f16_bits(0.5), 0x3800);
        assert_eq!(f16_bits(65504.0), 0x7bff);
        assert_eq!(f16_bits(1e9), 0x7c00);
    }

    #[test]
    fn ground_beyond_the_grid_is_like_its_open_rim() {
        use engine_core::math::DVec2;
        let snowy = SurfaceCell {
            wetness: 0.4,
            snow_m: 0.2,
            ..Default::default()
        };
        let mut g = Grid2::new(DVec2::ZERO, 1.0, 64, 48, snowy);
        // A move just uncovered a strip on one side, and a fire melted a corner.
        for y in 0..48 {
            for x in 0..64 {
                if x < 8 || (x > 56 && y > 40) {
                    g.data[(y * 64 + x) as usize] = SurfaceCell::default();
                }
            }
        }
        let [wet, snow] = beyond_grid(&g);
        assert_eq!((wet, snow), (0.4, 0.2));
        // An empty grid says nothing.
        let empty = Grid2::new(DVec2::ZERO, 1.0, 1, 1, SurfaceCell::default());
        assert_eq!(beyond_grid(&empty), [0.0, 0.0]);
    }

    #[test]
    fn shader_structs_match_the_buffers() {
        use wgpu::naga;
        for (label, code, maps) in [
            ("terrain", compose_shader(SHADER, true), true),
            (
                "terrain shadow",
                compose_shader(SHADOW_SHADER, false),
                false,
            ),
        ] {
            let module = naga::front::wgsl::parse_str(&code).unwrap();
            let size = |name: &str| {
                module
                    .types
                    .iter()
                    .find(|(_, t)| t.name.as_deref() == Some(name))
                    .map(|(_, t)| t.inner.size(module.to_ctx()) as usize)
            };
            let planet = size("PlanetGpu");
            assert_eq!(planet, Some(std::mem::size_of::<PlanetGpu>()), "{label}");
            if maps {
                assert_eq!(
                    size("Maps"),
                    Some(std::mem::size_of::<MapsGpu>()),
                    "{label}"
                );
                assert_eq!(
                    size("Print"),
                    Some(std::mem::size_of::<PrintGpu>()),
                    "{label}"
                );
                assert_eq!(
                    size("GroundMapView"),
                    Some(std::mem::size_of::<GroundMapGpu>()),
                    "{label}"
                );
            }
        }
    }

    #[test]
    fn workers_build_the_most_urgent_first_and_drop_what_is_no_longer_wanted() {
        use crate::cube::{SurfaceMap, TerrainDomain};
        use crate::edits::EditLayer;
        use crate::shape::PlanetShape;
        let shape = PlanetShape::moon(1);
        let src = ChunkSource {
            map: SurfaceMap::new(TerrainDomain::Sphere, shape.radius_m),
            shape: Arc::new(shape),
            edits: Arc::new(EditLayer::default()),
            ocean_surface: false,
            cuts: Default::default(),
        };
        let planet = Entity::from_raw_u32(7).expect("an entity");
        let key = |x: u32| NodeKey {
            face: 2,
            level: 8,
            x,
            y: 3,
        };
        let wait_for = |w: &PatchWorkers, n: usize| {
            let mut got = Vec::new();
            let start = std::time::Instant::now();
            while got.len() < n && start.elapsed().as_secs() < 60 {
                got.extend(w.take_done().into_iter().map(|f| f.mesh.key.x));
                std::thread::yield_now();
            }
            got
        };
        let ask = |w: &PatchWorkers, p: Entity, v: u64, src: &ChunkSource, wants: &[Want]| {
            w.request(p, v, src, wants).expect("the queue")
        };
        // One thread: the order is the priority's, whatever the order asked in.
        let w = PatchWorkers::with_threads(1);
        ask(
            &w,
            planet,
            1,
            &src,
            &[
                (3.0, key(1), false),
                (0.0, key(0), false),
                (1.0, key(2), false),
                (2.0, key(3), false),
            ],
        );
        assert_eq!(wait_for(&w, 4), [0, 2, 3, 1]);

        // Asked for 40, then only for two of them: the rest are dropped before they start
        // (the thread may have started the first already), except a patch kept until built
        // (an edit).
        let w = PatchWorkers::with_threads(1);
        let many: Vec<Want> = (0..40).map(|i| (i as f64, key(i), i == 30)).collect();
        ask(&w, planet, 1, &src, &many);
        let dropped = ask(
            &w,
            planet,
            1,
            &src,
            &[(0.5, key(5), false), (0.6, key(6), false)],
        );
        assert!(dropped.len() >= 35, "{dropped:?}");
        assert!(!dropped.contains(&key(5)) && !dropped.contains(&key(30)));
        let mut expected: Vec<u32> = (0..40).filter(|&i| !dropped.contains(&key(i))).collect();
        let mut built = wait_for(&w, expected.len());
        built.sort();
        expected.sort();
        assert_eq!(built, expected);
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(w.take_done().is_empty());

        // A patch built but not yet uploaded is still missing from the view, so it is asked
        // for again every frame: it is not built again until the render step has taken it
        // (rebuilding it every frame grew memory without bound at a slow stop).
        let w = PatchWorkers::with_threads(2);
        ask(&w, planet, 1, &src, &[(0.0, key(7), false)]);
        let first = wait_for(&w, 1);
        assert_eq!(first, [7]);
        for _ in 0..20 {
            ask(&w, planet, 1, &src, &[(0.0, key(7), false)]);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(w.take_done().is_empty(), "built again before it was taken");
        w.taken(&[(planet, key(7))]);
        ask(&w, planet, 1, &src, &[(0.0, key(7), false)]);
        assert_eq!(wait_for(&w, 1), [7]);
    }

    #[test]
    fn gpu_structs_match_shader_sizes() {
        assert_eq!(
            std::mem::size_of::<PlanetGpu>(),
            16 * (3 + 1 + 10 + 7 + MAX_RAYED + MAX_YOUNG)
        );
        assert_eq!(std::mem::size_of::<MapsGpu>(), 16 * 17);
        assert_eq!(
            std::mem::size_of::<CutsGpu>(),
            16 * (1 + 3 * MAX_DRAWN_CUTS)
        );
        assert_eq!(std::mem::size_of::<TerrainVertex>(), 56);
    }
}
