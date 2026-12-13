//! Per-frame view data: the camera, sun, exposure and the GPU `Frame` uniform.
//!
//! Large worlds: the camera's f64 world position is the rendering origin. Everything sent to
//! the GPU is relative to it, so precision is the same next to the player whether they stand
//! at the spawn point or on a moon 400 000 km away.

use bytemuck::{Pod, Zeroable};
use engine_core::math::Frustum;
use engine_core::prelude::*;
use engine_world::{SurfaceLayers, WeatherState, WindField};

use crate::cloud_shadows::GpuCloudShadow;
use crate::components::{
    AmbientLight, Camera, DirectionalLight, Exposure, PointLight, Projection, SkyLightVolume,
};
use crate::settings::{Atmosphere, DebugView, FogSettings, RenderSettings};
use crate::shadows::{Cascades, FarShadowView, SkyOcclusionView};

/// GPU layout of `struct Frame` in `lib_types.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct FrameUniform {
    pub view: [[f32; 4]; 4],
    pub proj: [[f32; 4]; 4],
    pub view_proj: [[f32; 4]; 4],
    pub inv_view: [[f32; 4]; 4],
    pub inv_proj: [[f32; 4]; 4],
    pub inv_view_proj: [[f32; 4]; 4],
    pub prev_view_proj: [[f32; 4]; 4],
    pub camera_world: [f32; 4],
    pub camera_world_frac: [f32; 4],
    pub viewport: [f32; 4],
    pub time: [f32; 4],
    pub sun_dir: [f32; 4],
    pub sun_color: [f32; 4],
    pub sun_camera: [f32; 4],
    pub ambient: [f32; 4],
    pub fog: [f32; 4],
    pub fog_color: [f32; 4],
    pub wind: [f32; 4],
    pub weather: [f32; 4],
    pub planet: [f32; 4],
    pub atmosphere: [f32; 4],
    pub exposure: [f32; 4],
    pub shadow_cascades: [[[f32; 4]; 4]; 4],
    pub shadow_splits: [f32; 4],
    pub shadow_params: [f32; 4],
    pub counts: [u32; 4],
    pub ground: [f32; 4],
    pub sky_occlusion: [[f32; 4]; 4],
    pub sky_occlusion_params: [f32; 4],
    pub sky_volumes: [GpuSkyVolume; MAX_SKY_VOLUMES],
    /// `view_proj` without the TAA sub-pixel jitter (motion vectors use it).
    pub unjittered_view_proj: [[f32; 4]; 4],
    /// TAA jitter: NDC x, NDC y, pixels x, pixels y.
    pub jitter: [f32; 4],
    /// Camera origin minus the previous frame's origin (m), w = 1 when the previous frame is
    /// a valid history (no camera cut).
    pub camera_delta: [f32; 4],
    /// Ambient occlusion intensity (0 = off), contact shadow length (m, 0 = off), sun
    /// penumbra scale, ambient occlusion radius (m).
    pub effects: [f32; 4],
    /// Screen-space reflections this frame (1/0), the previous frame's pre-exposure (set by the
    /// renderer; 0 = no previous image), maximum perceptual roughness, screen-space global
    /// illumination strength (0 = off this frame).
    pub reflections: [f32; 4],
    /// Volumetric fog: range (m, 0 = off), 1 / depth scale (1/m), 1 / log2(1 + range / depth
    /// scale), depth slices (see `volumetrics::frame_params`).
    pub volumetrics: [f32; 4],
    /// Camera-relative → far shadow map clip space (see [`FarShadowView`]).
    pub far_shadow: [[f32; 4]; 4],
    /// Far shadow map: reach (m, 0 = off), texel size (m), clip depth per meter, array layer.
    pub far_shadow_params: [f32; 4],
    /// Sky: the flat cloud layer on (1/0, `RenderSettings::sky_cloud_layer`), night (0 day ..
    /// 1 night: stars and the night sky's floor; see [`sky_night`]), the stand-in moon's glow
    /// opposite a sun below the horizon (0..1); w: the texture mip bias (log2 levels, set by
    /// the renderer, see [`texture_mip_bias`]).
    pub sky: [f32; 4],
    /// The ground's weather map (`surface_weather`, set by the renderer): its minimum corner
    /// relative to the camera (x, z, m) and its size along x and z (m; 0 = no map).
    pub surface_map: [f32; 4],
    /// The open ground's weather in the map's encoding (wetness, standing water / 0.04 m, snow /
    /// 0.3 m, scorch): beyond the map, and for roofs over ground they keep dry.
    pub surface_open: [f32; 4],
    /// The cloud shadow map (see [`crate::cloud_shadows`]); all zero (off) until a feature asks
    /// for it, which the renderer fills in after `prepare`.
    pub cloud_shadow: GpuCloudShadow,
    /// The air ([`Atmosphere`], times its `density_scale`): Rayleigh scattering at the surface
    /// (1/m) RGB, w unused.
    pub air_rayleigh: [f32; 4],
    /// Mie scattering at the surface (1/m) RGB, less the forward peak that passes as
    /// unscattered light ([`Atmosphere::mie_forward_peak`]), w unused.
    pub air_mie: [f32; 4],
    /// Mie extinction (scattering + absorption) at the surface (1/m) RGB, less the forward
    /// peak, w unused.
    pub air_mie_extinction: [f32; 4],
    /// Ozone absorption at the layer's densest (1/m) RGB, w unused.
    pub air_ozone: [f32; 4],
    /// Mie anisotropy per channel RGB (of the whole lobe), w [`Atmosphere::mie_forward_peak`].
    pub air_mie_g: [f32; 4],
    /// The scene's place in the output image ([`crate::Viewport`]): its rectangle's top-left
    /// corner and size (x, y, width, height; pixels). The scene renders at `viewport.xy`
    /// pixels, smaller than the rectangle at a render scale under 1; an overlay over the scene
    /// finds the scene pixel under a fragment as `(position.xy - window.xy) * viewport.xy /
    /// window.zw`.
    pub window: [f32; 4],
    /// Probe GI (probe_gi/mod.rs): the grid's first probe relative to the camera, spacing (m).
    pub gi_volume: [f32; 4],
    /// Probes along x, y and z; indirect light's share where probes cover (0 = off).
    pub gi_size: [f32; 4],
    /// Storage slot of the grid's first probe along x, y and z (it scrolls); the probes' epoch
    /// (0 = off: probes written in another epoch are ignored).
    pub gi_grid: [f32; 4],
    /// A mirror's view ([`crate::PlanarReflection`]): the camera-relative plane (n, d) whose
    /// side `dot(n, rel) + d < 0` is cut away; zero for every other view.
    pub clip_plane: [f32; 4],
    /// The aerial perspective table (`aerial::frame_params`): its reach (m, 0 = off: every
    /// pixel marches), 1 / depth scale (1/m), 1 / log2(1 + reach / depth scale), depth slices.
    pub aerial: [f32; 4],
    /// Shading knobs: sun-shadow filter taps (`RenderSettings::shadow_filter_taps`), the
    /// [`crate::GrassBender`]s in `benders`, `RenderSettings::debug_skip`, `RenderSettings::trial_cuts`.
    pub shading: [f32; 4],
    /// The [`crate::GrassBender`]s nearest the camera ([`ViewData::benders`]): camera-relative
    /// center xyz, radius (m); `shading.y` of them are set. Swaying meshes bend away from them.
    pub benders: [[f32; 4]; MAX_BENDERS],
    /// The wind plants sway in ([`PlantWind`]): the prevailing wind smoothed over seconds
    /// (xyz, m/s; w its speed), not the wind at the camera, so plants don't all pulse as a
    /// gust passes the camera.
    pub plant_wind: [f32; 4],
    /// The same, last frame (motion vectors).
    pub plant_wind_prev: [f32; 4],
    /// The gust fronts ([`engine_world::GustWaves::to_gpu`]) this frame and last.
    pub gusts: [[f32; 4]; 4],
    pub gusts_prev: [[f32; 4]; 4],
    /// Gust coordinates of the camera (meters from `WindField::gust_origin`, world x and z):
    /// this frame (xy) and last frame's camera last frame (zw). A camera-relative point's are
    /// `rel.xz + gust_offset.xy`.
    pub gust_offset: [f32; 4],
    /// The canopy map ([`crate::canopy`]): its center relative to the camera (x, z; m), its
    /// reference height relative to the camera (m), half its width (m; 0 = off). Filled by the
    /// renderer once the meshes have set its crowns.
    pub canopy: [f32; 4],
    /// Leaf area scale (`RenderSettings::canopy_strength`), mip levels, texel (m), unused.
    pub canopy_params: [f32; 4],
    /// Screen-space sun shadows past the cascades (`distant_shadow` in lib_frame.wgsl): march
    /// length scale (`RenderSettings::distant_shadows`, 0 = off); the number of people with
    /// capsules (capsules.rs, after the point lights in their buffer); the number of inset
    /// shadow maps (`ViewData::shadow_insets`); their size (texels).
    pub distant_shadows: [f32; 4],
    /// Each inset shadow map's camera-relative to clip-space matrix (`shadow_insets` layers).
    pub shadow_insets: [[[f32; 4]; 4]; crate::shadows::MAX_SHADOW_INSETS],
    /// Each inset's body: camera-relative center, radius (m).
    pub shadow_inset_spheres: [[f32; 4]; crate::shadows::MAX_SHADOW_INSETS],
    /// The indoor volumes' openings ([`ViewData::sky_openings`]).
    pub sky_openings: [[f32; 4]; MAX_SKY_OPENINGS],
    /// Lamp shadows (`crate::lamp_shadows`): x 1 while their maps are bound and drawn, y the
    /// texels across a face, z the texels across a far lamp's face; w unused.
    pub lamp_shadows: [f32; 4],
    /// Each lamp shadow slot's maps: the camera-relative place they were drawn from and their
    /// range (a lamp that strayed within its slack is shaded from where it is, its shadows
    /// looked up from there).
    pub lamp_shadow_at: [[f32; 4]; crate::lamp_shadows::MAX_LAMP_SHADOWS],
    /// The far lamps' alike (slot `MAX_LAMP_SHADOWS + i`).
    pub lamp_far_at: [[f32; 4]; crate::lamp_shadows::FAR_LAMP_SHADOWS],
    /// The ground the view sees ([`ViewData::ground_seen`]).
    pub ground_seen: [f32; 4],
    /// Ambient occlusion's reach ([`ao_reach`]): view depths (m) its fade starts and ends at,
    /// the least radius in pixels it keeps far away, and the most radius (m) that may grow to.
    pub ao_reach: [f32; 4],
    /// The waterline stains' grid (`crate::waterline::WaterLineFrame::params`) …
    pub water_line: [f32; 4],
    /// … and the water's height in each of its cells.
    pub water_levels: [[f32; 4]; crate::waterline::CELL_VEC4S],
}

/// Most [`crate::GrassBender`]s that push grass and swaying plants aside (nearest the camera).
pub const MAX_BENDERS: usize = 16;

/// Most [`SkyLightVolume`]s shaded per frame (nearest the camera first).
pub const MAX_SKY_VOLUMES: usize = 16;
/// Most openings ([`crate::SkyOpening`], and the open faces' rectangles) over those volumes.
pub const MAX_SKY_OPENINGS: usize = 64;

/// GPU layout of `struct SkyVolume` in `lib_types.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
pub struct GpuSkyVolume {
    /// Rows of the camera-relative → box-local affine transform (no scale).
    pub to_local: [[f32; 4]; 3],
    /// Half extents xyz (m), fade distance (m).
    pub half_fade: [f32; 4],
    /// Sky light left inside, the mask of faces with an opening (as a float), its openings in
    /// `FrameUniform::sky_openings`: the first and their count (`first | count << 16`, bits),
    /// and the `engine_world` room it is a box of (bits; 0 for a volume of its own).
    pub params: [f32; 4],
}

/// A point of a face's plane (meters) as two 16-bit centimeter counts offset by 327.68 m,
/// packed into an `f32`'s bits (`sky_volume_opening` in lib_frame.wgsl unpacks it).
fn pack_opening_corner(p: [f32; 2]) -> f32 {
    let q = |x: f32| ((x * 100.0).round() + 32768.0).clamp(0.0, 65535.0) as u32;
    f32::from_bits(q(p[0]) | q(p[1]) << 16)
}

impl GpuSkyVolume {
    /// The volume, a box of `engine_world` room `group` (or 0), its openings appended to
    /// `openings` (as many as fit in [`MAX_SKY_OPENINGS`]): each the packed lowest and highest
    /// corner, the face (+x 0, -x 1, +y 2, -y 3, +z 4, -z 5) with the light it lets through
    /// (`face | light * 255 << 3 | inner << 11`, as a float) and how far open
    /// (`sky_volume_openings` in lib_frame.wgsl).
    fn new(
        volume: &SkyLightVolume,
        rel_center: Vec3,
        rotation: Quat,
        group: u32,
        openings: &mut Vec<[f32; 4]>,
    ) -> Self {
        let inv = Mat3::from_quat(rotation.inverse());
        let row = |i: usize| {
            let r = inv.row(i);
            [r.x, r.y, r.z, -r.dot(rel_center)]
        };
        let [hx, hy, hz] = volume.half_extents.map(|h| h.max(0.0));
        let first = openings.len();
        let whole = volume.opening.unwrap_or([[-400.0; 2], [400.0; 2]]);
        let faces = volume
            .open_faces
            .iter()
            .map(|&face| (face, whole[0], whole[1], 1.0, 1.0, false))
            .chain(volume.openings.iter().map(|o| {
                let open = o.open.clamp(0.0, 1.0);
                (o.face, o.min, o.max, open, o.light.clamp(0.0, 1.0), o.inner)
            }));
        let mut mask = 0;
        for (face, min, max, open, light, inner) in faces {
            if openings.len() >= MAX_SKY_OPENINGS {
                break;
            }
            let light = (light * 255.0).round() as u32;
            if open <= 0.0 || light == 0 {
                continue;
            }
            mask |= face.bit();
            openings.push([
                pack_opening_corner(min),
                pack_opening_corner(max),
                (face as u32 | light << 3 | u32::from(inner) << 11) as f32,
                open,
            ]);
        }
        let count = (openings.len() - first) as u32;
        Self {
            to_local: [row(0), row(1), row(2)],
            half_fade: [hx, hy, hz, volume.fade.max(0.01)],
            params: [
                volume.sky_light.clamp(0.0, 1.0),
                mask as f32,
                f32::from_bits(first as u32 | count << 16),
                f32::from_bits(group),
            ],
        }
    }

    /// Whether camera-relative `rel` lies in the box grown by `margin` meters on each side.
    fn holds(&self, rel: Vec3, margin: f32) -> bool {
        (0..3).all(|i| {
            let r = self.to_local[i];
            (r[0] * rel.x + r[1] * rel.y + r[2] * rel.z + r[3]).abs() < self.half_fade[i] + margin
        })
    }
}

/// A lamp's room in the low bits of its radius (`GpuPointLight::color_radius.w`): 0 outside
/// every indoor volume, else the volume's index in `FrameUniform::sky_volumes` plus one
/// (`lamp_room` in lib_frame.wgsl). The radius changes by a few millionths, so every shader
/// that reads it as a radius still may.
pub fn lamp_radius_with_room(radius: f32, room: u32) -> f32 {
    f32::from_bits((radius.to_bits() & !LAMP_ROOM_BITS) | (room & LAMP_ROOM_BITS))
}

/// Bits of a lamp's radius that hold its room (see [`lamp_radius_with_room`]).
const LAMP_ROOM_BITS: u32 = 0x1f;

/// A lamp's shadow map slot plus one (0: none) in bits 5-11 of its radius
/// (`GpuPointLight::color_radius.w`, beside its room: `lamp_shadow_slot` in lib_frame.wgsl);
/// near slots first, then the far ones (`crate::lamp_shadows::is_far`).
pub fn lamp_radius_with_shadow(radius: f32, slot: Option<usize>) -> f32 {
    let bits = slot.map_or(0, |s| (s as u32 + 1) & 0x7f) << 5;
    f32::from_bits((radius.to_bits() & !LAMP_SHADOW_BITS) | bits)
}

/// The sky occlusion map's view: the square of `RenderSettings::sky_occlusion_extent` round the
/// camera, or for a camera `lift` meters from what it sees (`crate::shadows::view_lift`), over
/// `ground` (its height under the camera), a square up to 16 times as wide (in octaves, so its
/// texels keep their size between steps) round where the view meets the ground, its depth
/// range from above the rooftops to under the ground. From the air, the town below lay outside
/// the 256 m round the camera: its streets saw as much sky as open fields.
fn sky_occlusion_view(
    settings: &RenderSettings,
    origin: DVec3,
    rotation: Quat,
    ground: Option<f64>,
    lift: f32,
) -> SkyOcclusionView {
    const DEPTH_RANGE_M: f32 = 800.0;
    let size = settings.sky_occlusion_size.clamp(64, 4096);
    let extent = settings.sky_occlusion_extent.max(8.0);
    let Some(ground) = ground.filter(|_| lift > 0.0) else {
        return SkyOcclusionView::new(origin, size, extent, DEPTH_RANGE_M, settings.sky_occlusion);
    };
    let wanted = (lift * crate::shadows::LIFT_REACH).max(extent);
    let extent = extent * 2f32.powf((wanted / extent).log2().ceil().min(4.0));
    // Where the view's middle meets the ground, at most the map's half width out (looking at
    // the horizon, the map stays ahead of the camera).
    let forward = (rotation * Vec3::NEG_Z).as_dvec3();
    let height = origin.y - ground;
    let reach = if forward.y < -1e-3 {
        (height / -forward.y).min(extent as f64 * 0.5)
    } else {
        extent as f64 * 0.5
    };
    let flat = DVec3::new(forward.x, 0.0, forward.z).normalize_or_zero();
    let along = (forward * reach).dot(flat).max(0.0);
    let center = DVec3::new(
        origin.x + flat.x * along,
        ground + DEPTH_RANGE_M as f64 * 0.25,
        origin.z + flat.z * along,
    );
    SkyOcclusionView::new_at(
        center,
        origin,
        size,
        extent,
        DEPTH_RANGE_M,
        settings.sky_occlusion,
    )
}

/// The nearest lamps whose sight past smoke is checked for their glare (`ViewData::lamp_seen`).
const LAMP_SEEN_COUNT: usize = 64;

/// Bits of a lamp's radius that hold its shadow slot (see [`lamp_radius_with_shadow`]).
const LAMP_SHADOW_BITS: u32 = 0xfe0;

/// The lamps that get shadow maps this frame, most light on the view first, at most
/// `RenderSettings::lamp_shadows`: their slots set in `lights`' radius bits. None in extra views.
fn pick_lamp_shadows(
    world: &mut World,
    lights: &mut [(f32, GpuPointLight, Entity, DVec3)],
    origin: DVec3,
    settings: &RenderSettings,
    extra_view: bool,
) -> Vec<crate::lamp_shadows::LampShadow> {
    use crate::lamp_shadows::{
        FAR_LAMP_SHADOW_REACH_M, FAR_LAMP_SHADOWS, LAMP_SHADOW_REACH_M, LAMP_SHADOW_SLACK,
        LampShadow, LampShadowSlots,
    };
    if extra_view {
        return Vec::new();
    }
    let count = (settings.lamp_shadows as usize).min(crate::lamp_shadows::MAX_LAMP_SHADOWS);
    // Light reaching the camera's surroundings: brightness over the squared distance, past a
    // meter (a lamp beside the camera is not a thousand times one across the room).
    let mut candidates: Vec<(f32, usize)> = lights
        .iter()
        .enumerate()
        .filter(|(_, (d2, l, _, _))| {
            let range = l.position_range[3];
            count > 0 && range > 0.1 && d2.sqrt() - range < LAMP_SHADOW_REACH_M
        })
        .map(|(i, (d2, l, _, _))| {
            let c = l.color_radius;
            let bright = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            (bright / d2.max(1.0), i)
        })
        .filter(|(score, _)| *score > 0.0)
        .collect();
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
    candidates.truncate(count);
    // Each may stray by half its radius (at most half a meter) before its faces are drawn
    // again: its penumbra hides the map drawn from a little aside.
    let picked: Vec<(Entity, DVec3, f32, f32)> = candidates
        .iter()
        .map(|&(_, i)| {
            let l = &lights[i].1;
            let slack = (l.color_radius[3].abs() * LAMP_SHADOW_SLACK).min(0.5);
            (lights[i].2, lights[i].3, l.position_range[3], slack)
        })
        .collect();
    // The far lamps: the next brightest lighting the view, out to their own reach, each with
    // a small map (`crate::lamp_shadows::FAR_LAMP_SHADOWS`).
    let far_count = if count > 0 {
        (settings.far_lamp_shadows as usize).min(FAR_LAMP_SHADOWS)
    } else {
        0
    };
    let mut far: Vec<(f32, usize)> = lights
        .iter()
        .enumerate()
        .filter(|(i, (d2, l, _, _))| {
            let range = l.position_range[3];
            far_count > 0
                && range > 0.1
                && d2.sqrt() - range < FAR_LAMP_SHADOW_REACH_M
                && !candidates.iter().any(|&(_, c)| c == *i)
        })
        .map(|(i, (d2, l, _, _))| {
            let c = l.color_radius;
            let bright = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            (bright / d2.max(1.0), i)
        })
        .filter(|(score, _)| *score > 0.0)
        .collect();
    far.sort_by(|a, b| b.0.total_cmp(&a.0));
    far.truncate(far_count);
    let far_picked: Vec<(Entity, DVec3, f32, f32)> = far
        .iter()
        .map(|&(_, i)| {
            let l = &lights[i].1;
            let slack = (l.color_radius[3].abs() * LAMP_SHADOW_SLACK).min(0.5);
            (lights[i].2, lights[i].3, l.position_range[3], slack)
        })
        .collect();
    let mut slots_res = world.get_resource_or_insert_with(LampShadowSlots::default);
    let mut slots = slots_res.assign(&picked, count);
    slots.extend(slots_res.assign_far(&far_picked, far_count));
    let drawn: Vec<Option<(DVec3, f32)>> = slots
        .iter()
        .map(|&(slot, _)| slots_res.drawn_from(slot))
        .collect();
    candidates
        .iter()
        .chain(&far)
        .zip(&slots)
        .zip(&drawn)
        .map(|((&(_, i), &(slot, still)), drawn)| {
            let l = &mut lights[i].1;
            let light_radius = l.color_radius[3].abs();
            l.color_radius[3] = lamp_radius_with_shadow(l.color_radius[3], Some(slot));
            // A still lamp's faces stay as drawn from where it stood then.
            let (at, range) = drawn.unwrap_or((lights[i].3, l.position_range[3]));
            LampShadow::new(slot, at, origin, range, light_radius, still)
        })
        .collect()
}

/// How far outside an indoor volume's box a lamp still belongs to the room, meters: a torch
/// on the wall, a lamp hanging in the doorway.
const LAMP_ROOM_MARGIN_M: f32 = 0.5;

/// GPU layout of `struct PointLight` in `lib_types.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GpuPointLight {
    pub position_range: [f32; 4],
    pub color_radius: [f32; 4],
}

/// What the renderer remembers about the previous frame, for motion vectors and temporal
/// anti-aliasing.
#[derive(Debug, Clone, Copy)]
pub struct PreviousView {
    /// Unjittered view-projection of the previous frame (relative to its camera).
    pub view_proj: Mat4,
    /// The previous camera's world position.
    pub origin: DVec3,
    /// The previous camera's rotation.
    pub rotation: Quat,
}

impl PreviousView {
    /// The previous frame's view in the frame the world moved to (a floating-origin move, or a
    /// jump that re-anchors it). A camera carried along by a plain rebase then stands where it
    /// stood (no cut: its histories hold), and one a trip put back at the same coordinates is
    /// as far from it as the trip went (a cut: the old place's fog, lighting and image
    /// histories are dropped instead of showing over the new place).
    pub fn follow(&mut self, s: &engine_world::WorldShift) {
        self.origin = s.point(self.origin);
        if !s.is_translation_only() {
            self.rotation = s.orientation(self.rotation);
            // Camera-relative, world-aligned: old offsets are the new ones turned back.
            self.view_proj *= Mat4::from_quat(s.rotation.inverse().as_quat());
        }
    }
}

/// Everything about the current view, in camera-relative coordinates.
#[derive(Debug, Clone)]
pub struct ViewData {
    pub camera: Option<Entity>,
    /// This is an [`crate::ExtraView`], not the main view. Features that keep history around
    /// the camera (temporal accumulation, streaming) key it by `camera`, or leave it as the
    /// main view left it.
    pub extra_view: bool,
    /// How much finer than its own pixels the view's detail is wanted: 1, but on a traced lake
    /// mirror's far view (`trial_cut_more::RAY_MIRROR_FAR`), whose pixels stand in for the
    /// picture's far sky and far shores: the picture's size over its own (4 by default). The
    /// weather's cloud march scales by it, up to the view's own pixels, so at the defaults the
    /// far view's clouds are marched as finely as a drawn mirror view's (a quarter of the
    /// picture each way). Nothing else reads it yet: the far view's froxel fog, its culling of
    /// small things and its levels of detail keep to its own pixels.
    pub detail: f32,
    /// Camera world position: the rendering origin.
    pub origin: DVec3,
    pub rotation: Quat,
    /// Camera-relative view (rotation only).
    pub view: Mat4,
    /// Projection including the TAA sub-pixel jitter.
    pub proj: Mat4,
    /// `proj * view`: what geometry is rasterized with (jittered when TAA is on).
    pub view_proj: Mat4,
    /// `proj` without the jitter.
    pub unjittered_proj: Mat4,
    /// `view_proj` without the jitter (stable; culling and motion vectors use it).
    pub unjittered_view_proj: Mat4,
    /// Previous frame's unjittered view-projection (relative to the previous camera).
    pub prev_view_proj: Mat4,
    /// Previous frame's camera position (equals `origin` on the first frame).
    pub prev_origin: DVec3,
    /// TAA sub-pixel jitter this frame, pixels (zero without TAA).
    pub jitter: Vec2,
    /// Whether last frame's image can be reused (false on the first frame and after a camera
    /// cut).
    pub history_valid: bool,
    pub frustum: Frustum,
    /// Room boxes of `engine_world` the main view can't see into through their portals
    /// ([`crate::interiors::room_sight`]): what lies wholly inside one isn't drawn (it still
    /// casts shadows).
    pub hidden_rooms: Vec<crate::interiors::HiddenBox>,
    pub near: f32,
    /// Vertical field of view in radians (0 for orthographic).
    pub fov_y: f32,
    pub orthographic: bool,
    /// The scene's size in pixels: its camera's [`crate::Viewport`] (or the whole window)
    /// times `RenderSettings::render_scale`.
    pub width: u32,
    pub height: u32,
    /// The output image's size in pixels (the window), which overlays such as the UI cover.
    pub window: UVec2,
    /// Where the scene sits in the window: its top-left corner, pixels.
    pub viewport_origin: UVec2,
    /// The scene's rectangle in the window, pixels (the scene's size before the render scale).
    pub viewport_size: UVec2,
    /// Direction toward the sun (unit), if there is a sun.
    pub sun_dir: Vec3,
    /// Sun color × illuminance (lux).
    pub sun_color: Vec3,
    pub sun_shadows: bool,
    pub cascades: Cascades,
    /// The coarse sun shadow map beyond the cascades (big casters only).
    pub far_shadow: FarShadowView,
    /// Top-down sky occlusion map around the camera.
    pub sky_occlusion: SkyOcclusionView,
    /// Where the water stands over the sky occlusion map's square
    /// (`crate::waterline::WaterLines`), for the waterline stains.
    pub water_line: Box<crate::waterline::WaterLineFrame>,
    /// Multiply radiance by this before writing HDR (1 / max luminance).
    pub exposure: f32,
    pub ev100: f32,
    pub wind: Vec3,
    /// World seconds (wrapped for shader precision).
    pub time: f32,
    pub real_time: f32,
    pub delta: f32,
    pub frame_index: u64,
    pub point_lights: Vec<GpuPointLight>,
    /// How much of each of the first `point_lights` the eye sees past what obscures sight
    /// (`engine_world::Obscurance`, smoke above all), 0..1; lamps past its end are seen whole.
    pub lamp_seen: Vec<f32>,
    /// The ground light (`ExposureState::ground`): what the view sees facing up, rgb radiance
    /// (cd/m²), and w its weight over `Atmosphere::ground_color` (`ground_radiance` in
    /// lib_frame.wgsl).
    pub ground_seen: [f32; 4],
    /// How far the camera is from anything it sees, meters (`crate::shadows::view_lift`), as
    /// ambient occlusion reaches for it ([`ao_reach`]): 0 near the ground or with
    /// `RenderSettings::ao_from_above` off, about its height less the rooftops' over a town
    /// from the air.
    pub ao_lift: f32,
    /// The lamps with a cube shadow map this frame (`crate::lamp_shadows`): their slots are in
    /// their lights' radius bits (`lamp_radius_with_shadow`).
    pub lamp_shadows: Vec<crate::lamp_shadows::LampShadow>,
    /// Texels across each face of their maps …
    pub lamp_shadow_size: u32,
    /// … and of the far lamps' (`crate::lamp_shadows::is_far`).
    pub far_lamp_shadow_size: u32,
    /// People's capsules (capsules.rs), in the lights' buffer after `point_lights`: how many
    /// people, then their headers and capsules.
    pub capsule_people: u32,
    pub capsules: Vec<GpuPointLight>,
    /// The people nearest the camera with an inset shadow map of their own
    /// (`RenderSettings::shadow_insets`; features draw them with
    /// [`crate::RenderFeature::draw_inset_shadow`]). Empty without sun shadows.
    pub shadow_insets: Vec<crate::shadows::ShadowInset>,
    /// Indoor volumes near the camera (at most [`MAX_SKY_VOLUMES`]).
    pub sky_volumes: Vec<GpuSkyVolume>,
    /// Their openings (at most [`MAX_SKY_OPENINGS`]; see [`GpuSkyVolume::params`]).
    pub sky_openings: Vec<[f32; 4]>,
    pub debug_view: DebugView,
    /// Angular radius of the sun disc, radians.
    pub sun_angular_radius: f32,
    /// The [`crate::GrassBender`]s nearest the camera (at most [`MAX_BENDERS`], nearest
    /// first): camera-relative center xyz, radius (m).
    pub benders: Vec<[f32; 4]>,
    /// The wind plants sway in, this frame and last ([`PlantWind`]).
    pub plant_wind: PlantWind,
}

/// The wind swaying plants read, the same for every view of a frame: the prevailing wind
/// smoothed over seconds (its speed over about 2 s, its direction over about 6 s, as trees
/// answer the mean wind, not each eddy at the camera), and the gust fronts that carry the
/// local gusts across the land ([`engine_world::GustWaves`]), now and last frame.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlantWind {
    /// Smoothed prevailing wind (m/s) and its speed, this frame and last.
    pub wind: Vec4,
    pub wind_prev: Vec4,
    pub gusts: [[f32; 4]; 4],
    pub gusts_prev: [[f32; 4]; 4],
    /// `WindField::gust_origin` this frame and last (it moves with world shifts).
    pub gust_origin: DVec3,
    pub gust_origin_prev: DVec3,
    /// World seconds this frame and last, unwrapped: plants' sway phases
    /// ([`crate::plant_wind`]) are taken from them in `f64`.
    pub seconds: f64,
    pub seconds_prev: f64,
}

/// [`PlantWind`] carried between frames (advanced once a frame, whatever the views).
#[derive(Resource, Debug, Clone, Copy, Default)]
pub(crate) struct PlantWindState {
    frame: Option<u64>,
    speed: f32,
    dir: Vec3,
    wind: PlantWind,
}

/// Seconds over which plants' wind follows the prevailing wind's speed and its direction.
pub const PLANT_WIND_SPEED_SECS: f32 = 2.0;
pub const PLANT_WIND_DIRECTION_SECS: f32 = 6.0;

impl PlantWindState {
    /// Move on to frame `frame` (`dt` seconds later, at world time `seconds`) with the
    /// prevailing wind `prevailing` and the fronts `gusts`; a frame already advanced keeps its
    /// values.
    fn advance(
        &mut self,
        frame: u64,
        dt: f32,
        seconds: f64,
        prevailing: Vec3,
        gusts: [[f32; 4]; 4],
        gust_origin: DVec3,
    ) -> PlantWind {
        if self.frame == Some(frame) {
            return self.wind;
        }
        let speed = prevailing.length();
        let dir = if speed > 1e-3 {
            prevailing / speed
        } else {
            self.dir
        };
        let first = self.frame.is_none();
        let follow = |secs: f32| 1.0 - (-dt.max(0.0) / secs).exp();
        if first {
            self.speed = speed;
            self.dir = if dir.length_squared() > 0.5 {
                dir
            } else {
                Vec3::X
            };
        } else {
            self.speed += (speed - self.speed) * follow(PLANT_WIND_SPEED_SECS);
            let d = self.dir + (dir - self.dir) * follow(PLANT_WIND_DIRECTION_SECS);
            self.dir = d.try_normalize().unwrap_or(self.dir);
        }
        let wind = (self.dir * self.speed).extend(self.speed);
        let last = self.wind;
        self.wind = PlantWind {
            wind,
            wind_prev: if first { wind } else { last.wind },
            gusts,
            gusts_prev: if first { gusts } else { last.gusts },
            gust_origin,
            gust_origin_prev: if first { gust_origin } else { last.gust_origin },
            seconds,
            seconds_prev: if first {
                seconds - f64::from(dt)
            } else {
                last.seconds
            },
        };
        self.frame = Some(frame);
        self.wind
    }
}

impl ViewData {
    /// Camera-relative position of a world point.
    pub fn relative(&self, world: DVec3) -> Vec3 {
        (world - self.origin).as_vec3()
    }

    /// Distance from the camera along its view direction.
    pub fn view_depth(&self, rel: Vec3) -> f32 {
        -(self.view.transform_point3(rel)).z
    }

    /// [`FrameUniform::gust_offset`]: the camera's gust coordinates now and last frame's.
    pub fn gust_offset(&self) -> [f32; 4] {
        let now = self.origin - self.plant_wind.gust_origin;
        let prev = self.prev_origin - self.plant_wind.gust_origin_prev;
        [now.x as f32, now.z as f32, prev.x as f32, prev.z as f32]
    }

    /// Camera movement since the previous frame (current origin − previous origin), meters.
    pub fn camera_delta(&self) -> Vec3 {
        (self.origin - self.prev_origin).as_vec3()
    }

    /// Camera forward (−Z) direction.
    pub fn forward(&self) -> Vec3 {
        self.rotation * Vec3::NEG_Z
    }

    /// Draw into the scene's rectangle of the output image: for overlays that draw over the
    /// scene (lines, markers) in its projection. Their fragments' positions are then window
    /// pixels: `(position.xy - frame.window.xy) * frame.viewport.xy / frame.window.zw` is the
    /// scene pixel, for reading scene-sized targets such as depth.
    pub fn set_scene_viewport(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_viewport(
            self.viewport_origin.x as f32,
            self.viewport_origin.y as f32,
            self.viewport_size.x as f32,
            self.viewport_size.y as f32,
            0.0,
            1.0,
        );
    }

    /// Screen-space size heuristic: projected radius in pixels of a sphere at distance `dist`.
    pub fn projected_radius_px(&self, radius: f32, dist: f32) -> f32 {
        if self.orthographic {
            radius * self.proj.y_axis.y * self.height as f32 * 0.5
        } else {
            radius / (dist.max(1e-3) * (self.fov_y * 0.5).tan()) * self.height as f32 * 0.5
        }
    }
}

/// Reverse-Z infinite perspective projection for wgpu (depth 1 at `near`, 0 at infinity).
pub fn perspective_infinite_reverse(fov_y: f32, aspect: f32, near: f32) -> Mat4 {
    let f = 1.0 / (fov_y * 0.5).tan();
    Mat4::from_cols(
        Vec4::new(f / aspect, 0.0, 0.0, 0.0),
        Vec4::new(0.0, f, 0.0, 0.0),
        Vec4::new(0.0, 0.0, 0.0, -1.0),
        Vec4::new(0.0, 0.0, near, 0.0),
    )
}

/// Reverse-Z infinite off-axis perspective projection through a window (Kooima's generalized
/// perspective projection): `tangents` = left, right, bottom, top edges as tangents of the view
/// direction (x / -z, y / -z), depth 1 at `near`, 0 at infinity.
pub fn off_axis_infinite_reverse(tangents: Vec4, near: f32) -> Mat4 {
    let (l, r, b, t) = (tangents.x, tangents.y, tangents.z, tangents.w);
    let (w, h) = ((r - l).max(1e-6), (t - b).max(1e-6));
    Mat4::from_cols(
        Vec4::new(2.0 / w, 0.0, 0.0, 0.0),
        Vec4::new(0.0, 2.0 / h, 0.0, 0.0),
        Vec4::new((r + l) / w, (t + b) / h, 0.0, -1.0),
        Vec4::new(0.0, 0.0, near.max(1e-4), 0.0),
    )
}

/// Reverse-Z orthographic projection (depth 1 at `near`, 0 at `far`).
pub fn orthographic_reverse(width: f32, height: f32, near: f32, far: f32) -> Mat4 {
    let d = far - near;
    Mat4::from_cols(
        Vec4::new(2.0 / width, 0.0, 0.0, 0.0),
        Vec4::new(0.0, 2.0 / height, 0.0, 0.0),
        Vec4::new(0.0, 0.0, 1.0 / d, 0.0),
        Vec4::new(0.0, 0.0, far / d, 1.0),
    )
}

/// Standard-Z orthographic projection centered on the view axis (depth 0 at `near`).
pub fn orthographic_standard(half_extent: f32, near: f32, far: f32) -> Mat4 {
    let d = far - near;
    Mat4::from_cols(
        Vec4::new(1.0 / half_extent, 0.0, 0.0, 0.0),
        Vec4::new(0.0, 1.0 / half_extent, 0.0, 0.0),
        Vec4::new(0.0, 0.0, -1.0 / d, 0.0),
        Vec4::new(0.0, 0.0, -near / d, 1.0),
    )
}

/// Exposure value (ISO 100) to the pre-exposure multiplier (1 / max luminance).
pub fn ev100_to_exposure(ev100: f32) -> f32 {
    1.0 / (1.2 * 2f32.powf(ev100))
}

/// Auto-exposure state carried between frames.
#[derive(Debug, Clone, Copy)]
pub struct ExposureState {
    pub ev100: f32,
    pub initialized: bool,
    /// EV100 measured from a recent frame's luminance histogram (GPU metering). `None` until the
    /// first reading arrives; the scene-luminance estimate is used meanwhile.
    pub measured_ev100: Option<f32>,
    /// The same reading's highlights (`exposure::highlights_ev100_from_histogram`).
    pub measured_highlights_ev100: Option<f32>,
    /// The same reading's ground: what faces up in the view, as lit
    /// (`exposure::ExposureMeter::measured_ground`).
    pub measured_ground: Option<crate::exposure::GroundSeen>,
    /// The ground light the shading uses (`ViewData::ground_seen`): the measured ground eased
    /// in over half a second, rgb radiance (cd/m²), w its weight over `Atmosphere::ground_color`.
    pub ground: [f32; 4],
    /// Set on a camera cut: hold the exposure until the meter has measured the new view, then
    /// jump straight to it instead of adapting from the old view's exposure.
    pub snap: bool,
}

impl Default for ExposureState {
    fn default() -> Self {
        Self {
            ev100: 14.0,
            initialized: false,
            measured_ev100: None,
            measured_highlights_ev100: None,
            measured_ground: None,
            ground: [0.0; 4],
            snap: false,
        }
    }
}

/// How far above the light's gray (`estimate_scene_luminance`) the meter may read before auto
/// exposure takes a scene for a bright one (`RenderSettings::bright_scene_exposure`), in EV: a
/// view of sunlit grass and sky reads about 0.15 EV above it, a snowfield 2.4.
const BRIGHT_SCENE_START_EV: f32 = 0.4;

/// How far below the light's gray (`estimate_scene_luminance`) the meter starts and ends
/// fading in `RenderSettings::interior_exposure_bias`, in EV: shade under trees reads 1 to 2 EV
/// below it, the breach house at noon about 3.2 (lit by world GI) and the mushroom cave 7.9.
const INTERIOR_START_EV: f32 = 2.0;
const INTERIOR_FULL_EV: f32 = 4.5;

/// How many EV darker (positive) or brighter (negative) than average gray auto exposure shows
/// a scene, from its meter reading and the light's gray (`incident`, both EV100), how much it is
/// day (`day`, 0..1: a sun above the horizon, [`sun_daylight`]), how much the camera faces it (0..1) and the `engine_world` room it stands
/// in: the room's `exposure_ev` and how far in the camera is (0 at the door .. 1, see
/// [`crate::interiors::camera_room`]). In a room its own grade takes over from the guess made
/// from the meter: the eye settles `exposure_ev` brighter than average gray (darker when
/// negative), by day and by night (and no brighter than the night bias keeps dark scenes).
fn exposure_grade(
    settings: &RenderSettings,
    metered: f32,
    incident: f32,
    day: f32,
    facing_sun: f32,
    room: Option<(f32, f32)>,
) -> f32 {
    let outside = exposure_grade_outside(settings, metered, incident, day, facing_sun);
    let Some((exposure_ev, inside)) = room else {
        return outside;
    };
    // Indoors the room's own lamps are its light: how dark it looks follows the meter.
    let night = smoothstep(5.0, -2.0, metered) * settings.night_exposure_bias;
    let dark = -exposure_ev;
    let room = if dark >= 0.0 { dark.max(night) } else { dark };
    outside + (room - outside) * inside.clamp(0.0, 1.0)
}

/// [`exposure_grade`] outside every room.
fn exposure_grade_outside(
    settings: &RenderSettings,
    metered: f32,
    incident: f32,
    day: f32,
    facing_sun: f32,
) -> f32 {
    // Dark scenes stay darker than average gray, like the eye sees them. Outdoors that goes by
    // the sky's light as well as the meter: a burning meadow or a lamplit street at night lifts
    // the meter by several EV, but the night round it is no lighter, so it still grades as
    // night (fire and lamps bright, the ground they light a dim glow) instead of as day.
    let night = smoothstep(5.0, -2.0, metered.min(incident)) * settings.night_exposure_bias;
    // Caves and interiors by day stay darker than the valley outside, the way games grade
    // them: by how far the meter reads below gray things in the daylight here.
    let interior = smoothstep(INTERIOR_START_EV, INTERIOR_FULL_EV, incident - metered)
        * settings.interior_exposure_bias.max(0.0)
        * day;
    // Bright scenes by day (snow, cloud tops) show brighter than average gray: by how far the
    // meter reads above gray things in the light here, past what an ordinary view of sky and
    // land reads above it. Not at night, when lamps outshine the light the estimate knows of.
    let bright = (metered - incident - BRIGHT_SCENE_START_EV)
        .clamp(0.0, settings.bright_scene_exposure.max(0.0))
        * (1.0 - facing_sun)
        * day;
    night.max(interior) - bright
}

/// Estimate the scene's average luminance from the light setup (cd/m²).
///
/// A physically motivated heuristic: 18% gray lit by direct sun (mix of horizontal and
/// vertical surfaces) and sky light. A GPU luminance histogram can replace it later without
/// changing anything else.
pub fn estimate_scene_luminance(sun_dir: Vec3, sun_camera: Vec3, ambient: f32) -> f32 {
    scene_gray_luminance(sun_dir, sun_camera, 1.0, ambient)
}

/// How much the main light is a sun rather than a moon (0..1), from its illuminance before the
/// air (`DirectionalLight` color times illuminance): a full moon gives 0.3 lux, a sun under a
/// storm deck still 10 ([`MOON_LUX`], [`SUN_LUX`]).
fn sun_likeness(sun_color: Vec3) -> f32 {
    smoothstep(MOON_LUX, SUN_LUX, luminance(sun_color))
}

/// How much it is day for auto exposure (0..1): a sun, not a moon, at least a little above the
/// horizon. A high full moon is night.
fn sun_daylight(sun_dir: Vec3, sun_color: Vec3) -> f32 {
    smoothstep(0.0, 0.1, sun_dir.y) * sun_likeness(sun_color)
}

/// [`estimate_scene_luminance`], with how much the main light is a sun (`sun`, 0..1,
/// [`sun_likeness`]): the twilight sky's glow round a sun just under the horizon is no part
/// of a moon's light.
fn scene_gray_luminance(sun_dir: Vec3, sun_camera: Vec3, sun: f32, ambient: f32) -> f32 {
    let sun_lux = luminance(sun_camera);
    let elevation = sun_dir.y;
    let direct = sun_lux * (0.5 * elevation.max(0.0) + 0.15 * smoothstep(-0.05, 0.1, elevation));
    let sky = sun_lux.max(1.0) * 0.15 * smoothstep(-0.2, 0.3, elevation)
        + 110_000.0 * 0.004 * smoothstep(-0.25, 0.0, elevation) * sun;
    0.18 * (direct + sky) / std::f32::consts::PI + ambient * 0.18
}

fn luminance(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

/// Texture mip bias under temporal anti-aliasing at native resolution (log2 levels): Unreal's
/// automatic view mip bias offset (`r.ViewTextureMipBias.Offset`, -0.3).
pub const TAA_MIP_BIAS: f32 = -0.3;

/// The frame's texture mip bias (log2 levels; negative reads finer levels), `FrameUniform::sky`
/// w, which material textures sample with (`slot_sample` in mesh.wgsl). Temporal
/// anti-aliasing's jittered frames resolve detail finer than one frame's pixel footprint, so
/// with it textures read [`TAA_MIP_BIAS`] sharper, and a scene rendered smaller than its output
/// (`render_scale` under 1, upscaled) reads at the output's density: log2 of the scale more,
/// down to -2 (Unreal's `MaterialTextureMipBias`, NVIDIA's and AMD's upscaler guides). Without
/// it a single frame's samples would alias, so the bias is 0.
pub fn texture_mip_bias(taa: bool, render_scale: f32) -> f32 {
    if !taa {
        return 0.0;
    }
    (TAA_MIP_BIAS + render_scale.clamp(0.25, 2.0).log2().min(0.0)).max(-2.0)
}

/// How much it is night for the sky (stars and the night sky's floor): 0 by day .. 1 at night,
/// and how much of the stand-in moon (a glow opposite the sun) shows.
///
/// Night is decided by the main light (the brightest directional light): `sun_dir` toward it,
/// `up` the local vertical, `sun_color` its color times illuminance (lux) and `sun_camera` what
/// reaches the camera through the air. A light brings day when it is up (night falls as it sinks
/// from 10° above the horizon to 4° below) and brighter than a moon: more than 0.5 to 2 lux after
/// the air. So a sun is day however dim (one under a storm deck at noon gives about 10 lux), a
/// moon (0.3 lux at most) that is the brightest light still shows the stars, and a sun at full
/// illuminance below the horizon gives night even without an atmosphere to dim it.
///
/// The stand-in moon belongs to a sun: it shows at night when the light is brighter than a moon.
/// When the light is moon-dim it is the moon itself (above the horizon, drawn as the light's
/// disc) or a scene that drives a real moon (one that has set, or a sun dimmed below it), so no
/// second, stand-in moon is drawn.
pub fn sky_night(sun_dir: Vec3, up: Vec3, sun_color: Vec3, sun_camera: Vec3) -> (f32, f32) {
    let above = (sun_dir.dot(up) * 4.0 + 0.3).clamp(0.0, 1.0);
    let daylight = above * smoothstep(MOON_LUX, SUN_LUX, luminance(sun_camera));
    let night = 1.0 - daylight;
    let stand_in_moon = night * smoothstep(MOON_LUX, SUN_LUX, luminance(sun_color));
    (night, stand_in_moon)
}

/// Ambient occlusion's fade, near the ground: it starts at this view depth (m) …
pub const AO_FADE_FROM_M: f32 = 150.0;
/// … and is gone here: past it the effect would be sub-pixel and noisy.
pub const AO_FADE_TO_M: f32 = 300.0;
/// Seen from high up, ambient occlusion's radius keeps at least this many pixels on screen …
pub const AO_FAR_PIXELS: f32 = 10.0;
/// … growing up to this radius (m): about a street's width, so a street between houses and the
/// foot of a wall darken as they do seen from the street.
pub const AO_FAR_RADIUS_M: f32 = 8.0;

/// Ambient occlusion's reach (`FrameUniform::ao_reach`, gtao.wgsl) for a camera `lift` meters
/// from anything it sees (`crate::shadows::view_lift`): the view depths its fade starts and ends
/// at, the least radius it keeps far away (pixels) and the most that may grow to (m). Near the
/// ground it fades out from 150 to 300 m with a fixed radius. From a city's sky everything is
/// farther than that, so the occlusion that grounds houses in their streets was gone; there it
/// reaches as far out as the lifted shadow cascades and its radius grows with distance.
pub fn ao_reach(lift: f32) -> [f32; 4] {
    if lift.is_nan() || lift <= 0.0 {
        return [AO_FADE_FROM_M, AO_FADE_TO_M, 0.0, 0.0];
    }
    let reach = lift * crate::shadows::LIFT_REACH;
    [
        AO_FADE_FROM_M + reach,
        AO_FADE_TO_M + 2.0 * reach,
        AO_FAR_PIXELS,
        AO_FAR_RADIUS_M,
    ]
}

/// The ground light eased toward a new reading of the ground the view sees (`ExposureState::
/// ground`). The radiance follows the reading by its share of the picture, over half a second;
/// the weight rises as fast toward how much ground there is to go by (none below 2% of the
/// picture, all from 20%) but falls slowly (8 s), so looking up at the sky a moment keeps the
/// light from the ground just seen. `dt` < 0 turns it off (weight 0); `snap` jumps to the
/// reading.
pub fn ease_ground(
    was: [f32; 4],
    reading: Option<crate::exposure::GroundSeen>,
    dt: f32,
    snap: bool,
) -> [f32; 4] {
    if dt < 0.0 {
        return [was[0], was[1], was[2], 0.0];
    }
    let Some(g) = reading.filter(|g| g.radiance.iter().all(|c| c.is_finite())) else {
        return [was[0], was[1], was[2], was[3] * (-dt / 8.0).exp()];
    };
    let share = smoothstep(0.02, 0.2, g.coverage);
    let quick = if snap || was[3] <= 0.0 {
        1.0
    } else {
        1.0 - (-dt / 0.5).exp()
    };
    let follow = if was[3] <= 0.0 { 1.0 } else { quick * share };
    let mut out = was;
    for i in 0..3 {
        out[i] += (g.radiance[i] - was[i]) * follow;
    }
    out[3] = if share >= was[3] {
        was[3] + (share - was[3]) * quick
    } else {
        was[3] + (share - was[3]) * (1.0 - (-dt / 8.0).exp())
    };
    out
}

/// Main light illuminance (lux) up to which it is taken for a moon (a full moon gives 0.3) …
const MOON_LUX: f32 = 0.5;
/// … and from which on for a sun, however dim (a sun under a storm deck gives about 10).
const SUN_LUX: f32 = 2.0;

/// The extra view being rendered (see [`crate::ExtraView`]): [`active_camera`] returns its
/// camera meanwhile, so everything that asks for the camera sees this view's.
#[derive(Resource, Debug, Clone, Copy)]
pub(crate) struct RenderingExtraView(pub Entity);

/// The camera that renders: the active [`Camera`] with the highest `order` that is no
/// [`crate::ExtraView`] (while an extra view renders, its camera).
pub fn active_camera(world: &mut World) -> Option<(Entity, Camera, GlobalTransform)> {
    if let Some(RenderingExtraView(e)) = world.get_resource::<RenderingExtraView>().copied() {
        let mut q = world.query::<(&Camera, &GlobalTransform)>();
        return q.get(world, e).ok().map(|(cam, gt)| (e, *cam, *gt));
    }
    let mut best: Option<(Entity, Camera, GlobalTransform)> = None;
    let mut q = world.query::<(Entity, &Camera, &GlobalTransform, Has<crate::ExtraView>)>();
    for (e, cam, gt, extra) in q.iter(world) {
        if !cam.active || extra {
            continue;
        }
        if best.as_ref().is_none_or(|(_, b, _)| cam.order > b.order) {
            best = Some((e, *cam, *gt));
        }
    }
    best
}

/// Where the active camera draws in a window of `window` pixels (top-left corner, size): its
/// [`crate::Viewport`], or the whole window.
pub fn camera_viewport(world: &mut World, window: UVec2) -> (UVec2, UVec2) {
    let viewport = active_camera(world)
        .and_then(|(e, _, _)| world.get::<crate::components::Viewport>(e).copied())
        .unwrap_or_default();
    viewport.within(window)
}

/// Whether the camera that renders is a pixel-perfect one ([`crate::PixelPerfect`] on an
/// orthographic camera): it renders without temporal anti-aliasing.
pub fn active_camera_is_pixel_perfect(world: &mut World) -> bool {
    active_camera(world)
        .is_some_and(|(e, _, _)| crate::sprites::camera_pixel_grid(world, e, 1).is_some())
}

/// Build the view for the active camera (a default camera at the origin when there is none).
///
/// `jitter_px` shifts the projection by a fraction of a pixel (temporal anti-aliasing; ignored
/// for a pixel-perfect camera); `previous` is the previous frame's view, for motion vectors.
pub fn build_view(
    world: &mut World,
    width: u32,
    height: u32,
    previous: Option<PreviousView>,
    jitter_px: Vec2,
    exposure_state: &mut ExposureState,
    frame_index: u64,
) -> ViewData {
    let settings = crate::settings::effective(world);

    let (camera_entity, camera, gt) = match active_camera(world) {
        Some((e, c, g)) => (Some(e), c, g),
        None => (None, Camera::default(), GlobalTransform::default()),
    };
    let rotation = gt.rotation();
    // A pixel-perfect camera (`PixelPerfect`): a whole number of pixels per art texel, the view
    // moved to whole texels (or pixels) in its plane, and no sub-pixel jitter.
    let pixel_grid =
        camera_entity.and_then(|e| crate::sprites::camera_pixel_grid(world, e, height));
    let origin = match &pixel_grid {
        Some(grid) => grid.snap_camera(gt.translation(), rotation, width, height),
        None => gt.translation(),
    };
    let jitter_px = if pixel_grid.is_some() {
        Vec2::ZERO
    } else {
        jitter_px
    };
    let aspect = width.max(1) as f32 / height.max(1) as f32;
    let view = Mat4::from_quat(rotation.inverse());
    let (proj, near, fov_y, orthographic) = match camera.projection {
        Projection::Perspective { fov_y_deg, near } => {
            let fov = fov_y_deg.clamp(1.0, 170.0).to_radians();
            (
                perspective_infinite_reverse(fov, aspect, near.max(1e-4)),
                near,
                fov,
                false,
            )
        }
        Projection::Orthographic {
            height: h,
            near,
            far,
        } => {
            let h = pixel_grid.map_or(h, |g| g.height);
            (
                orthographic_reverse(h * aspect, h, near, far),
                near,
                0.0,
                true,
            )
        }
    };
    // A portal's view looks through the portal's rectangle: an off-axis frustum through its
    // corners whose near plane lies in the exit's plane (portal.rs). Shadow cascades fit a
    // symmetric frustum around it.
    // A mirror's view does the same around the part of the screen the mirror covers, with its
    // near plane where the mirror's plane begins (planar_reflection.rs).
    let off_axis = camera_entity.and_then(|e| {
        world
            .get::<crate::portal::PortalCamera>(e)
            .map(|p| (p.tangents, p.near))
            .or_else(|| {
                world
                    .get::<crate::planar_reflection::MirrorCamera>(e)
                    .map(|m| (m.tangents, m.near))
            })
    });
    let (proj, near, fov_y, cascade_fov_aspect) = match off_axis {
        Some((tangents, off_near)) => {
            let t = tangents;
            let half = Vec2::new(t.x.abs().max(t.y.abs()), t.z.abs().max(t.w.abs()))
                .max(Vec2::splat(1e-4));
            (
                off_axis_infinite_reverse(t, off_near),
                off_near,
                2.0 * ((t.w - t.z) * 0.5).atan(),
                (2.0 * half.y.atan(), half.x / half.y),
            )
        }
        None => (proj, near, fov_y, (fov_y, aspect)),
    };
    let unjittered_proj = proj;
    let unjittered_view_proj = proj * view;
    // Sub-pixel jitter in NDC (pixel y points down, NDC y up).
    let jitter_ndc = Vec2::new(
        2.0 * jitter_px.x / width.max(1) as f32,
        -2.0 * jitter_px.y / height.max(1) as f32,
    );
    let proj = Mat4::from_translation(jitter_ndc.extend(0.0)) * proj;
    let view_proj = proj * view;

    // Sun: the brightest directional light.
    let mut sun: Option<(Vec3, Vec3, bool, f32)> = None;
    let mut q = world.query::<(&DirectionalLight, &GlobalTransform)>();
    for (light, gt) in q.iter(world) {
        let color = Vec3::from(light.color) * light.illuminance;
        if sun
            .as_ref()
            .is_none_or(|(_, c, _, _)| luminance(color) > luminance(*c))
        {
            let dir = -(gt.rotation() * Vec3::NEG_Z);
            sun = Some((
                dir.normalize_or(Vec3::Y),
                color,
                light.cast_shadows,
                (light.angular_size_deg * 0.5).to_radians(),
            ));
        }
    }
    let (sun_dir, sun_color, sun_shadows, sun_angular_radius) =
        sun.unwrap_or((Vec3::Y, Vec3::ZERO, false, 0.0046));

    let atmosphere = *world.resource::<Atmosphere>();
    let center_rel = atmosphere.planet_center - origin;
    let sun_camera = sun_color * atmosphere.sun_transmittance(DVec3::ZERO, center_rel, sun_dir);

    // Exposure.
    let ambient = world.resource::<AmbientLight>();
    let ambient_lum = luminance(Vec3::from(ambient.color)) * ambient.brightness;
    let time = world.resource::<Time>();
    let real_dt = time.real_delta_secs();
    let elapsed = time.elapsed_secs_f64();
    let real_elapsed = time.real_elapsed_secs_f64();
    let delta = time.delta_secs();
    let ev100 = match camera.exposure {
        Exposure::Manual { ev100 } => {
            exposure_state.snap = false;
            ev100
        }
        Exposure::Auto { .. } if exposure_state.snap && exposure_state.measured_ev100.is_none() => {
            exposure_state.ev100
        }
        Exposure::Auto {
            min_ev100,
            max_ev100,
            speed,
            compensation,
        } => {
            let sun = sun_likeness(sun_color);
            let incident = (scene_gray_luminance(sun_dir, sun_camera, sun, ambient_lum).max(1e-4)
                * 100.0
                / 12.5)
                .log2();
            let metered = exposure_state.measured_ev100.unwrap_or(incident);
            let facing_sun = smoothstep(0.3, 0.8, (rotation * Vec3::NEG_Z).dot(sun_dir));
            let room = world
                .get_resource::<engine_world::Indoors>()
                .and_then(|indoors| crate::interiors::camera_room(indoors, origin));
            let day = sun_daylight(sun_dir, sun_color);
            let grade = exposure_grade(&settings, metered, incident, day, facing_sun, room);
            let target = metered + grade - compensation - crate::exposure::METER_BIAS_EV;
            // Highlights kept from blowing out: a bright part of the view (a lamplit white
            // wall in a dim courtyard) darkens the exposure until it shows at about twice
            // white, as a camera's highlight-weighted metering does.
            let target = match exposure_state.measured_highlights_ev100 {
                Some(high) => {
                    target.max(high - compensation - crate::exposure::HIGHLIGHT_HEADROOM_EV)
                }
                None => target,
            };
            // A frame whose camera or light isn't finite yet (a route's first frame) would
            // set a NaN exposure and blow the picture out: meter it plainly instead.
            let target = if target.is_finite() {
                target
            } else if metered.is_finite() {
                metered - compensation - crate::exposure::METER_BIAS_EV
            } else {
                exposure_state.ev100
            }
            .clamp(min_ev100, max_ev100);
            if !exposure_state.initialized || exposure_state.snap {
                exposure_state.ev100 = target;
                exposure_state.snap = false;
            } else {
                let k = 1.0 - (-speed.max(0.0) * real_dt).exp();
                exposure_state.ev100 += (target - exposure_state.ev100) * k;
            }
            exposure_state.ev100
        }
    };
    // Never keep a NaN: the next frames ease from it and would stay blown out.
    let ev100 = if ev100.is_finite() { ev100 } else { 14.0 };
    let snapped = !exposure_state.initialized;
    exposure_state.initialized = true;
    exposure_state.ev100 = ev100;
    exposure_state.ground = ease_ground(
        exposure_state.ground,
        exposure_state.measured_ground,
        if settings.ground_from_view {
            real_dt
        } else {
            -1.0
        },
        snapped,
    );

    let wind = world
        .get_resource::<WindField>()
        .map(|w| w.sample(origin))
        .or_else(|| world.get_resource::<WeatherState>().map(|w| w.wind))
        .unwrap_or(Vec3::ZERO);
    let (prevailing, gusts, gust_origin) = match world.get_resource::<WindField>() {
        Some(w) => (w.prevailing, w.waves.to_gpu(), w.gust_origin),
        None => (wind, [[0.0; 4]; 4], DVec3::ZERO),
    };
    let plant_wind = world
        .get_resource_or_insert_with(PlantWindState::default)
        .advance(frame_index, delta, elapsed, prevailing, gusts, gust_origin);

    // Grass benders: nearest first.
    let mut benders: Vec<[f32; 4]> = world
        .query::<(&crate::GrassBender, &GlobalTransform)>()
        .iter(world)
        .filter(|(b, _)| b.radius > 0.0)
        .map(|(b, gt)| {
            (gt.translation() - origin)
                .as_vec3()
                .extend(b.radius)
                .to_array()
        })
        .collect();
    benders.sort_by(|a, b| {
        let d = |s: &[f32; 4]| s[0] * s[0] + s[1] * s[1] + s[2] * s[2];
        d(a).total_cmp(&d(b))
    });
    benders.truncate(MAX_BENDERS);

    // Indoor volumes, the `SkyLightVolume`s and the boxes of the `engine_world` rooms
    // (`crate::interiors`): nearest first (by distance from the camera to the box's bounding
    // sphere), their openings after them.
    enum NearVolume {
        Component(Entity),
        RoomBox(usize, usize),
    }
    let mut near_volumes: Vec<(f32, NearVolume)> = Vec::new();
    let mut q = world.query::<(Entity, &SkyLightVolume, &GlobalTransform)>();
    for (e, volume, gt) in q.iter(world) {
        let rel = (gt.translation() - origin).as_vec3();
        let radius = Vec3::from(volume.half_extents).length();
        near_volumes.push(((rel.length() - radius).max(0.0), NearVolume::Component(e)));
    }
    let indoors = world.get_resource::<engine_world::Indoors>();
    if let Some(indoors) = indoors {
        near_volumes.extend(
            crate::interiors::room_boxes(indoors, origin)
                .into_iter()
                .map(|(d, ri, bi)| (d, NearVolume::RoomBox(ri, bi))),
        );
    }
    near_volumes.sort_by(|a, b| a.0.total_cmp(&b.0));
    near_volumes.truncate(MAX_SKY_VOLUMES);
    let mut sky_openings: Vec<[f32; 4]> = Vec::new();
    let volumes: Vec<GpuSkyVolume> = near_volumes
        .iter()
        .filter_map(|(_, near)| match *near {
            NearVolume::Component(e) => {
                let (_, volume, gt) = q.get(world, e).ok()?;
                let rel = (gt.translation() - origin).as_vec3();
                Some(GpuSkyVolume::new(
                    volume,
                    rel,
                    gt.rotation(),
                    0,
                    &mut sky_openings,
                ))
            }
            NearVolume::RoomBox(ri, bi) => {
                let b = crate::interiors::room_box(indoors?, ri, bi);
                Some(GpuSkyVolume::new(
                    &b.volume,
                    (b.center - origin).as_vec3(),
                    b.rotation,
                    b.group,
                    &mut sky_openings,
                ))
            }
        })
        .collect();

    // Point lights: nearest first.
    let mut lights: Vec<(f32, GpuPointLight, Entity, DVec3)> = Vec::new();
    let mut q = world.query::<(
        Entity,
        &PointLight,
        &GlobalTransform,
        Option<&crate::components::LampFlicker>,
    )>();
    // Flames waver on the clock the scene runs on (`LampFlicker`), wrapped so the noise keeps
    // its precision.
    let flicker_time = (elapsed % 4096.0) as f32;
    let mut frustum = Frustum::from_view_proj(&unjittered_view_proj);
    // A mirror's view cuts away what lies under its plane (`clip_plane`), so what lies wholly
    // under it (a lakebed, the underwater half of a pier) is culled too, by everything that
    // culls against the view's frustum: the plane takes the slot of the infinite far plane,
    // which is degenerate and skipped.
    if let Some(m) =
        camera_entity.and_then(|e| world.get::<crate::planar_reflection::MirrorCamera>(e))
        && frustum.planes[4].normal.length_squared() < 0.5
    {
        frustum.planes[4] = engine_core::math::Plane::from_vec4(Vec4::from(m.clip_plane(origin)));
    }
    // What the main view sees of the `engine_world` rooms, through their portals: lamps that
    // can't light anything in view are left out, and so is what lies wholly inside a room the
    // camera can't see into (`ViewData::hidden_rooms`). Extra views (a mirror, a portal) see
    // everything.
    let extra_view = world.contains_resource::<RenderingExtraView>();
    let indoors = world.get_resource::<engine_world::Indoors>();
    let room_sight = indoors
        .filter(|i| !extra_view && !i.rooms.is_empty())
        .map(|i| crate::interiors::room_sight(i, origin, &unjittered_view_proj, &frustum));
    for (entity, light, gt, flicker) in q.iter(world) {
        let (waver, wander) = flicker.map_or((1.0, Vec3::ZERO), |f| f.at(flicker_time));
        let at = gt.translation() + wander.as_dvec3();
        let rel = (at - origin).as_vec3();
        if !frustum.intersects_sphere(rel, light.range) {
            continue;
        }
        if let (Some(sight), Some(indoors)) = (&room_sight, indoors)
            && !sight.lamp_matters(indoors, gt.translation())
        {
            continue;
        }
        let intensity_cd = light.intensity_lm * waver / (4.0 * std::f32::consts::PI);
        let color = Vec3::from(light.color) * intensity_cd;
        // Its room: the first indoor volume it stands in (or by), so its light stays inside
        // but for the openings (`lamp_reach` in lib_frame.wgsl).
        let room = volumes
            .iter()
            .position(|v| v.holds(rel, LAMP_ROOM_MARGIN_M))
            .map_or(0, |i| i as u32 + 1);
        lights.push((
            rel.length_squared(),
            GpuPointLight {
                position_range: [rel.x, rel.y, rel.z, light.range],
                color_radius: [
                    color.x,
                    color.y,
                    color.z,
                    // No shadow map until `pick_lamp_shadows` gives it one: the radius's own
                    // bits there read as a slot (a 0.3 m flame's as the fourth lamp's maps).
                    lamp_radius_with_shadow(
                        lamp_radius_with_room(light.radius.max(0.01), room),
                        None,
                    ),
                ],
            },
            entity,
            at,
        ));
    }
    lights.sort_by(|a, b| a.0.total_cmp(&b.0));
    lights.truncate(settings.max_point_lights as usize);
    // How much of each of the nearest lamps the eye sees past smoke and the like
    // (`engine_world::Obscurance`): its glare dims with it (lamp_glare.rs), since a halo is the
    // eye scattering light that reached it. A fire's light sits in its own smoke, and through
    // it showed as a pale ball floating in the black.
    let lamp_seen: Vec<f32> = match world.get_resource::<engine_world::Obscurance>() {
        Some(o) if !extra_view && o.names().next().is_some() => lights
            .iter()
            .take(LAMP_SEEN_COUNT)
            .map(|(_, _, _, at)| o.transmittance(origin, *at))
            .collect(),
        _ => Vec::new(),
    };
    // Shadows for the lamps that light the view most (`crate::lamp_shadows`): bright and near,
    // within reach of the camera; the main view's alone.
    let lamp_shadows = pick_lamp_shadows(world, &mut lights, origin, &settings, extra_view);
    let people = crate::capsules::gather(world, origin, &frustum, lights.len() as u32);
    // Inset shadows for the nearest people, while the sun casts shadows.
    let shadow_insets: Vec<crate::shadows::ShadowInset> = if sun_shadows {
        people
            .bodies
            .iter()
            .filter(|(center, radius)| center.length() - radius < crate::shadows::INSET_DISTANCE_M)
            .take((settings.shadow_insets as usize).min(crate::shadows::MAX_SHADOW_INSETS))
            .map(|&(center, radius)| crate::shadows::ShadowInset::new(center, radius, sun_dir))
            .collect()
    } else {
        Vec::new()
    };

    // A camera high over the ground (a city from the air, a map's camera, a tower top) sees
    // nothing within its height of it: its cascades start there and its sky occlusion map
    // covers what it looks at (`crate::shadows::view_lift`).
    let ground = world
        .get_resource::<engine_world::Ground>()
        .and_then(|g| g.0.height(origin));
    let lift = ground.map_or(0.0, |g| crate::shadows::view_lift(origin.y - g));
    let cascades = if sun_shadows && luminance(sun_color) > 0.0 {
        crate::shadows::compute_cascades_lifted(
            &settings,
            lift,
            origin,
            rotation,
            near,
            cascade_fov_aspect.0,
            cascade_fov_aspect.1,
            orthographic,
            sun_dir,
            &unjittered_proj,
        )
    } else {
        Cascades::default()
    };
    let far_shadow = if cascades.count > 0 {
        FarShadowView::new(
            origin,
            sun_dir,
            cascades.map_size,
            settings.far_shadow_distance,
            cascades.splits[cascades.count as usize - 1],
        )
    } else {
        FarShadowView::default()
    };
    let detail = camera_entity
        .and_then(|e| world.get::<crate::planar_reflection::MirrorCamera>(e))
        .filter(|m| m.far && m.size.x > 0)
        .map_or(1.0, |m| (m.picture.x as f32 / m.size.x as f32).max(1.0));
    let sky_occlusion = sky_occlusion_view(&settings, origin, rotation, ground, lift);
    // Where the water stands over the same square, for the waterline stains.
    let water_line = if settings.waterline_stains {
        let water = world.get_resource::<engine_world::Water>().cloned();
        world
            .get_resource_or_insert_with(crate::waterline::WaterLines::default)
            .frame(
                water.as_ref(),
                sky_occlusion.center,
                sky_occlusion.extent,
                origin,
                real_dt,
            )
    } else {
        crate::waterline::WaterLineFrame::default()
    };

    ViewData {
        camera: camera_entity,
        extra_view,
        hidden_rooms: room_sight.map(|s| s.hidden).unwrap_or_default(),
        detail,
        origin,
        rotation,
        view,
        proj,
        view_proj,
        unjittered_proj,
        unjittered_view_proj,
        prev_view_proj: previous.map_or(unjittered_view_proj, |p| p.view_proj),
        prev_origin: previous.map_or(origin, |p| p.origin),
        jitter: jitter_px,
        history_valid: previous.is_some(),
        frustum,
        near,
        fov_y,
        orthographic,
        width,
        height,
        window: UVec2::new(width, height),
        viewport_origin: UVec2::ZERO,
        viewport_size: UVec2::new(width, height),
        sun_dir,
        sun_color,
        sun_shadows: sun_shadows && cascades.count > 0,
        cascades,
        far_shadow,
        sky_occlusion,
        water_line: Box::new(water_line),
        exposure: ev100_to_exposure(ev100),
        ev100,
        wind,
        time: (elapsed % 8192.0) as f32,
        real_time: (real_elapsed % 8192.0) as f32,
        delta,
        frame_index,
        point_lights: lights.into_iter().map(|(_, l, _, _)| l).collect(),
        lamp_seen,
        ground_seen: exposure_state.ground,
        ao_lift: if settings.ao_from_above { lift } else { 0.0 },
        lamp_shadows,
        lamp_shadow_size: settings.lamp_shadow_size,
        far_lamp_shadow_size: settings.far_lamp_shadow_size,
        capsule_people: people.count,
        capsules: people.entries,
        shadow_insets,
        sky_volumes: volumes,
        sky_openings,
        debug_view: settings.debug_view,
        sun_angular_radius,
        benders,
        plant_wind,
    }
}

fn mat(m: Mat4) -> [[f32; 4]; 4] {
    m.to_cols_array_2d()
}

/// Fill the GPU frame uniform.
pub fn frame_uniform(world: &World, v: &ViewData) -> FrameUniform {
    let settings = &crate::settings::effective(world);
    let atmosphere = world.resource::<Atmosphere>();
    let fog = world.resource::<FogSettings>();
    let ambient = world.resource::<AmbientLight>();

    let weather = world.get_resource::<WeatherState>();
    let surface = world
        .get_resource::<SurfaceLayers>()
        .map(|s| s.sample(v.origin));
    let wetness = surface.map(|s| s.wetness).unwrap_or(0.0);
    let snow = surface.map(|s| s.snow_m).unwrap_or(0.0);
    let cloud_cover = weather.map(|w| w.cloud_cover).unwrap_or(0.25);
    let precipitation = weather.map(|w| w.precipitation_mm_h).unwrap_or(0.0);
    let fog_density = fog.density + weather.map(|w| w.fog * 0.02).unwrap_or(0.0);

    let center_rel = atmosphere.planet_center - v.origin;
    let altitude = (-center_rel).length() - atmosphere.planet_radius;
    let sun_camera = v.sun_color * atmosphere.sun_transmittance(DVec3::ZERO, center_rel, v.sun_dir);
    let up = if atmosphere.enabled {
        (-center_rel).normalize_or(DVec3::Y).as_vec3()
    } else {
        Vec3::Y
    };
    let (night, stand_in_moon) = sky_night(v.sun_dir, up, v.sun_color, sun_camera);
    let frac = DVec3::new(
        v.origin.x.rem_euclid(4096.0),
        v.origin.y.rem_euclid(4096.0),
        v.origin.z.rem_euclid(4096.0),
    );
    let ambient_rgb = Vec3::from(ambient.color) * ambient.brightness;
    let air = atmosphere.optics();
    let rgb0 = |v: Vec3| [v.x, v.y, v.z, 0.0];
    let mut cascades = [[[0.0; 4]; 4]; 4];
    for (i, c) in v.cascades.view_proj.iter().enumerate() {
        cascades[i] = mat(*c);
    }

    FrameUniform {
        view: mat(v.view),
        proj: mat(v.proj),
        view_proj: mat(v.view_proj),
        inv_view: mat(v.view.inverse()),
        inv_proj: mat(v.proj.inverse()),
        inv_view_proj: mat(v.view_proj.inverse()),
        prev_view_proj: mat(v.prev_view_proj),
        camera_world: [
            v.origin.x as f32,
            v.origin.y as f32,
            v.origin.z as f32,
            altitude as f32,
        ],
        camera_world_frac: [frac.x as f32, frac.y as f32, frac.z as f32, 0.0],
        viewport: [
            v.width as f32,
            v.height as f32,
            1.0 / v.width.max(1) as f32,
            1.0 / v.height.max(1) as f32,
        ],
        time: [v.time, v.real_time, v.delta, (v.frame_index % 65536) as f32],
        sun_dir: [v.sun_dir.x, v.sun_dir.y, v.sun_dir.z, v.sun_angular_radius],
        sun_color: [
            v.sun_color.x,
            v.sun_color.y,
            v.sun_color.z,
            if v.sun_shadows { 1.0 } else { 0.0 },
        ],
        sun_camera: [
            sun_camera.x,
            sun_camera.y,
            sun_camera.z,
            // (24 bits: exact in an f32.)
            (settings.trial_cuts_more & 0x00ff_ffff) as f32,
        ],
        ambient: [
            ambient_rgb.x,
            ambient_rgb.y,
            ambient_rgb.z,
            luminance(Vec3::from(atmosphere.ground_color)),
        ],
        fog: [
            fog_density,
            fog.height_falloff,
            fog.base_height,
            fog.max_opacity,
        ],
        fog_color: [
            fog.color[0].max(0.0),
            fog.color[1].max(0.0),
            fog.color[2].max(0.0),
            fog.sun_scattering.clamp(-0.95, 0.95),
        ],
        wind: [v.wind.x, v.wind.y, v.wind.z, 0.0],
        weather: [
            wetness.clamp(0.0, 1.0),
            snow.max(0.0),
            cloud_cover,
            precipitation,
        ],
        planet: if atmosphere.enabled {
            [
                center_rel.x as f32,
                center_rel.y as f32,
                center_rel.z as f32,
                atmosphere.planet_radius as f32,
            ]
        } else {
            [0.0; 4]
        },
        atmosphere: [
            atmosphere.thickness,
            atmosphere.rayleigh_scale_height,
            atmosphere.mie_scale_height,
            atmosphere.mie_g,
        ],
        exposure: [
            v.exposure,
            v.ev100,
            v.near,
            if v.orthographic { 1.0 } else { 0.0 },
        ],
        shadow_cascades: cascades,
        shadow_splits: v.cascades.splits,
        shadow_params: [
            settings.shadow_depth_bias,
            settings.shadow_normal_bias,
            settings.shadow_softness,
            v.cascades.map_size as f32,
        ],
        counts: [
            v.point_lights.len() as u32,
            v.cascades.count,
            match v.debug_view {
                DebugView::None => 0,
                DebugView::Normals => 1,
                DebugView::Cascades => 2,
                DebugView::SkyVisibility => 3,
                DebugView::AmbientOcclusion => 4,
                DebugView::Reflections => 5,
                DebugView::IndirectLight => 6,
                DebugView::Clusters => 7,
                DebugView::ClusterLevels => 8,
                DebugView::VirtualTextures => 9,
                DebugView::LightingOnly => 10,
                DebugView::Roughness => 11,
            },
            v.sky_volumes.len() as u32,
        ],
        ground: [
            atmosphere.ground_color[0],
            atmosphere.ground_color[1],
            atmosphere.ground_color[2],
            // Light bounced off the ground fades out between 20 and 200 km up.
            1.0 - smoothstep(20_000.0, 200_000.0, altitude as f32),
        ],
        sky_occlusion: mat(v.sky_occlusion.view_proj),
        sky_occlusion_params: v.sky_occlusion.params(),
        sky_volumes: std::array::from_fn(|i| v.sky_volumes.get(i).copied().unwrap_or_default()),
        unjittered_view_proj: mat(v.unjittered_view_proj),
        jitter: [
            2.0 * v.jitter.x / v.width.max(1) as f32,
            -2.0 * v.jitter.y / v.height.max(1) as f32,
            v.jitter.x,
            v.jitter.y,
        ],
        camera_delta: {
            let d = v.camera_delta();
            [d.x, d.y, d.z, if v.history_valid { 1.0 } else { 0.0 }]
        },
        effects: [
            if settings.ambient_occlusion {
                settings.ao_intensity.clamp(0.0, 2.0)
            } else {
                0.0
            },
            settings.contact_shadow_length.max(0.0),
            settings.sun_penumbra_scale.max(0.0),
            settings.ao_radius.max(0.05),
        ],
        reflections: [
            if settings.screen_space_reflections {
                1.0
            } else {
                0.0
            },
            0.0,
            settings.ssr_max_roughness.clamp(0.0, 1.0),
            if settings.screen_space_gi {
                settings.gi_intensity.max(0.0)
            } else {
                0.0
            },
        ],
        volumetrics: crate::volumetrics::frame_params(settings, v),
        far_shadow: mat(v.far_shadow.view_proj),
        far_shadow_params: v.far_shadow.params(),
        sky: [
            if settings.sky_cloud_layer { 1.0 } else { 0.0 },
            night,
            stand_in_moon,
            0.0,
        ],
        surface_map: [0.0; 4],
        surface_open: [0.0; 4],
        cloud_shadow: GpuCloudShadow::default(),
        air_rayleigh: rgb0(air.rayleigh),
        air_mie: rgb0(air.mie_scattering),
        air_mie_extinction: rgb0(air.mie_extinction),
        air_ozone: rgb0(air.ozone),
        air_mie_g: [air.mie_g.x, air.mie_g.y, air.mie_g.z, air.mie_forward_peak],
        window: [
            v.viewport_origin.x as f32,
            v.viewport_origin.y as f32,
            v.viewport_size.x as f32,
            v.viewport_size.y as f32,
        ],
        // Filled by the renderer's probe GI when it is on.
        gi_volume: [0.0, 0.0, 0.0, 1.0],
        gi_size: [1.0, 1.0, 1.0, 0.0],
        gi_grid: [0.0; 4],
        clip_plane: v
            .camera
            .and_then(|c| world.get::<crate::planar_reflection::MirrorCamera>(c))
            .map_or([0.0; 4], |m| m.clip_plane(v.origin)),
        aerial: crate::aerial::frame_params(settings, v),
        shading: [
            settings.shadow_filter_taps.clamp(1, 64) as f32,
            v.benders.len().min(MAX_BENDERS) as f32,
            // (24 bits: exact in an f32.)
            (settings.debug_skip & 0x00ff_ffff) as f32,
            (settings.trial_cuts & 0x00ff_ffff) as f32,
        ],
        benders: gpu_benders(&v.benders),
        plant_wind: v.plant_wind.wind.to_array(),
        plant_wind_prev: v.plant_wind.wind_prev.to_array(),
        gusts: v.plant_wind.gusts,
        gusts_prev: v.plant_wind.gusts_prev,
        gust_offset: v.gust_offset(),
        canopy: [0.0; 4],
        canopy_params: [0.0; 4],
        distant_shadows: [
            settings.distant_shadows.max(0.0),
            v.capsule_people as f32,
            v.shadow_insets.len() as f32,
            settings.shadow_inset_size.clamp(256, 4096) as f32,
        ],
        shadow_insets: std::array::from_fn(|i| {
            v.shadow_insets
                .get(i)
                .map_or([[0.0; 4]; 4], |s| s.view_proj.to_cols_array_2d())
        }),
        shadow_inset_spheres: std::array::from_fn(|i| {
            v.shadow_insets
                .get(i)
                .map_or([0.0; 4], |s| s.center.extend(s.radius).to_array())
        }),
        sky_openings: std::array::from_fn(|i| v.sky_openings.get(i).copied().unwrap_or_default()),
        lamp_shadows: [
            if v.lamp_shadows.is_empty() { 0.0 } else { 1.0 },
            v.lamp_shadow_size as f32,
            v.far_lamp_shadow_size as f32,
            0.0,
        ],
        lamp_shadow_at: {
            let mut at = [[0.0; 4]; crate::lamp_shadows::MAX_LAMP_SHADOWS];
            for l in &v.lamp_shadows {
                if let Some(a) = at.get_mut(l.slot) {
                    *a = l.center.extend(l.range).to_array();
                }
            }
            at
        },
        ground_seen: v.ground_seen,
        ao_reach: ao_reach(v.ao_lift),
        water_line: v.water_line.params,
        water_levels: v.water_line.levels,
        lamp_far_at: {
            let mut at = [[0.0; 4]; crate::lamp_shadows::FAR_LAMP_SHADOWS];
            for l in v
                .lamp_shadows
                .iter()
                .filter(|l| crate::lamp_shadows::is_far(l.slot))
            {
                if let Some(a) = at.get_mut(l.slot - crate::lamp_shadows::MAX_LAMP_SHADOWS) {
                    *a = l.center.extend(l.range).to_array();
                }
            }
            at
        },
    }
}

/// [`ViewData::benders`] as the uniforms carry them (unset ones zero).
pub fn gpu_benders(benders: &[[f32; 4]]) -> [[f32; 4]; MAX_BENDERS] {
    let mut out = [[0.0; 4]; MAX_BENDERS];
    let n = benders.len().min(MAX_BENDERS);
    out[..n].copy_from_slice(&benders[..n]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textures_sample_sharper_only_under_temporal_anti_aliasing() {
        assert_eq!(texture_mip_bias(false, 1.0), 0.0);
        assert_eq!(texture_mip_bias(false, 0.5), 0.0);
        assert!((texture_mip_bias(true, 1.0) - TAA_MIP_BIAS).abs() < 1e-6);
        // Supersampled: no extra bias. Upscaled from half: one level more. Never past -2.
        assert!((texture_mip_bias(true, 2.0) - TAA_MIP_BIAS).abs() < 1e-6);
        assert!((texture_mip_bias(true, 0.5) - (TAA_MIP_BIAS - 1.0)).abs() < 1e-6);
        assert_eq!(texture_mip_bias(true, 0.25), -2.0);
    }

    #[test]
    fn an_opening_packs_to_the_centimeter() {
        let unpack = |f: f32| {
            let b = f.to_bits();
            [(b & 0xffff) as f32, (b >> 16) as f32].map(|c| c * 0.01 - 327.68)
        };
        for p in [[-5.0, 0.0], [5.0, 6.5], [-327.68, 327.67], [0.004, -0.004]] {
            let q = unpack(pack_opening_corner(p));
            assert!(
                (q[0] - p[0]).abs() < 0.006 && (q[1] - p[1]).abs() < 0.006,
                "{p:?} -> {q:?}"
            );
        }
        // Beyond the range: clamped to its ends.
        let q = unpack(pack_opening_corner([-400.0, 400.0]));
        assert!(
            (q[0] + 327.68).abs() < 1e-3 && (q[1] - 327.67).abs() < 1e-3,
            "{q:?}"
        );
    }

    #[test]
    fn caves_and_interiors_by_day_show_darker_than_the_valley() {
        let settings = RenderSettings::default();
        let noon = 15.2;
        let sun = Vec3::splat(110_000.0);
        let grade = |metered: f32, sun_y: f32| {
            let day = sun_daylight(Vec3::new(0.0, sun_y, -1.0).normalize(), sun);
            exposure_grade(&settings, metered, noon, day, 0.0, None)
        };
        // The valley in the sun, and shade under trees: as metered.
        assert_eq!(grade(15.3, 0.9), 0.0);
        assert_eq!(grade(13.5, 0.9), 0.0);
        // The breach house and the mushroom cave at noon.
        let house = grade(12.0, 0.9);
        assert!(house > 0.4 && house < 1.0, "{house}");
        assert_eq!(grade(7.4, 0.9), settings.interior_exposure_bias);
        // Not by night, and never on top of the night bias.
        assert_eq!(grade(7.4, -0.3), 0.0);
        assert_eq!(grade(-2.5, 0.9), settings.night_exposure_bias);
        let off = RenderSettings {
            interior_exposure_bias: 0.0,
            ..RenderSettings::default()
        };
        assert_eq!(exposure_grade(&off, 7.4, noon, 1.0, 0.0, None), 0.0);
    }

    #[test]
    fn a_fire_lit_night_still_grades_as_night() {
        let settings = RenderSettings::default();
        // The meadow fire at night: a full moon 54° up (0.3 lux) and the fire's light, which
        // lifts the meter to EV100 4.4.
        let moon_dir = Vec3::new(0.0, 0.81, -0.59).normalize();
        let moon = Vec3::splat(0.3);
        let gray = scene_gray_luminance(moon_dir, moon, sun_likeness(moon), 0.068);
        let incident = (gray * 100.0 / 12.5).log2();
        // The moon is no sun: its sky gives no twilight glow, and it is not day.
        assert!(incident < -1.0, "moonlit gray at EV100 {incident}");
        assert_eq!(sun_daylight(moon_dir, moon), 0.0);
        // The old estimate took the moon for a sun just over the horizon: EV100 7.7.
        let as_sun = (estimate_scene_luminance(moon_dir, moon, 0.068) * 8.0).log2();
        assert!(as_sun > 7.0, "{as_sun}");
        // So the fire-lit night gets the whole night bias, not the 0.3 EV the meter alone gave.
        let fire_lit = exposure_grade(&settings, 4.4, incident, 0.0, 0.0, None);
        assert_eq!(fire_lit, settings.night_exposure_bias);
        let meter_alone = smoothstep(5.0, -2.0, 4.4) * settings.night_exposure_bias;
        assert!(meter_alone < 0.3, "{meter_alone}");
        // Indoors the lamps are the room's light: a well lit room at night is graded by the
        // meter and its own exposure, as before.
        let room = exposure_grade(&settings, 4.4, incident, 0.0, 0.0, Some((0.0, 1.0)));
        assert!((room - meter_alone).abs() < 1e-6, "{room}");
        // By day nothing changes: a sunlit view and a dark cave keep their grades.
        assert_eq!(exposure_grade(&settings, 15.3, 15.2, 1.0, 0.0, None), 0.0);
        assert_eq!(
            exposure_grade(&settings, 7.4, 15.2, 1.0, 0.0, None),
            settings.interior_exposure_bias
        );
    }

    #[test]
    fn a_room_sets_its_own_exposure_as_you_walk_in() {
        let settings = RenderSettings::default();
        let noon = 15.2;
        let grade = |metered: f32, room| exposure_grade(&settings, metered, noon, 1.0, 0.0, room);
        // A dim room lit through its windows: the guess from the meter, then the room's own
        // -1 EV once well inside, half way at the door's depth of half the blend.
        assert_eq!(grade(10.0, Some((-1.0, 1.0))), 1.0);
        let door = grade(10.0, Some((-1.0, 0.0)));
        assert_eq!(door, grade(10.0, None));
        let half = grade(10.0, Some((-1.0, 0.5)));
        assert!((half - 0.5 * (1.0 + door)).abs() < 1e-5, "{half}");
        // A bright hall shows brighter than gray; a candle-lit room at night keeps the night's
        // darkness.
        assert_eq!(grade(10.0, Some((0.5, 1.0))), -0.5);
        assert_eq!(grade(-2.5, Some((-1.0, 1.0))), settings.night_exposure_bias);
    }

    #[test]
    fn plants_follow_the_prevailing_wind_over_seconds_once_a_frame() {
        let mut state = PlantWindState::default();
        let gusts = [[0.0; 4]; 4];
        let first = state.advance(
            0,
            1.0 / 60.0,
            0.0,
            Vec3::new(4.0, 0.0, 0.0),
            gusts,
            DVec3::ZERO,
        );
        assert_eq!(first.wind, Vec4::new(4.0, 0.0, 0.0, 4.0));
        assert_eq!(first.wind_prev, first.wind);
        // A gust at the camera doubles the wind: plants take it up over seconds, not at once.
        let next = state.advance(
            1,
            1.0 / 60.0,
            0.0,
            Vec3::new(8.0, 0.0, 0.0),
            gusts,
            DVec3::ZERO,
        );
        assert!(next.wind.w > 4.0 && next.wind.w < 4.1, "{:?}", next.wind);
        assert_eq!(next.wind_prev, first.wind);
        // Another view of the same frame sees the same wind.
        let again = state.advance(
            1,
            1.0 / 60.0,
            0.0,
            Vec3::new(20.0, 0.0, 0.0),
            gusts,
            DVec3::ZERO,
        );
        assert_eq!(again, next);
        // After a few seconds it has mostly followed; a turn of the wind follows slower.
        let mut w = next;
        for f in 2..360 {
            w = state.advance(
                f,
                1.0 / 60.0,
                0.0,
                Vec3::new(0.0, 0.0, 8.0),
                gusts,
                DVec3::ZERO,
            );
        }
        assert!((w.wind.w - 8.0).abs() < 0.3, "{:?}", w.wind);
        assert!(w.wind.z > w.wind.x && w.wind.x > 0.5, "{:?}", w.wind);
    }

    #[test]
    fn frame_uniform_matches_wgsl_size() {
        // 7 mat4 + 15 vec4 + 4 mat4 + 3 vec4 + ground, sky occlusion, volumes, then the
        // screen-space block (mat4 + 4 vec4), volumetric fog (vec4), far shadow (mat4 + vec4),
        // sky (vec4), surface weather (2 vec4), cloud shadows (mat4 + 2 vec4), the air (5 vec4),
        // the window (vec4), probe GI (3 vec4), the clip plane (vec4), the aerial table (vec4),
        // shading knobs (vec4), benders, plant wind (2 vec4, 2 gust waves, vec4), the canopy (2
        // vec4), distant shadows (vec4), the inset shadows (4 mat4 + 4 vec4), the indoor openings, the
        // lamp shadows (vec4) and where each slot's maps were drawn from (vec4 each).
        assert_eq!(
            std::mem::size_of::<FrameUniform>(),
            7 * 64
                + 15 * 16
                + 4 * 64
                + 3 * 16
                + 16
                + 64
                + 16
                + MAX_SKY_VOLUMES * 80
                + 64
                + 5 * 16
                + 64
                + 16
                + 16
                + 2 * 16
                + 64
                + 2 * 16
                + 5 * 16
                + 16
                + 3 * 16
                + 16
                + 16
                + 16
                + MAX_BENDERS * 16
                + 2 * 16
                + 2 * 64
                + 16
                + 2 * 16
                + 16
                + 4 * 64
                + 4 * 16
                + MAX_SKY_OPENINGS * 16
                + 16
                + crate::lamp_shadows::MAX_LAMP_SHADOWS * 16
                + crate::lamp_shadows::FAR_LAMP_SHADOWS * 16
                + 16
                + 16
                + 16
                + crate::waterline::CELL_VEC4S * 16
        );
        assert_eq!(std::mem::size_of::<GpuSkyVolume>(), 80);
        assert_eq!(std::mem::size_of::<GpuPointLight>(), 32);
    }

    /// The ground light jumps to its first reading, then follows readings by how much ground
    /// they saw; looking up at the sky a moment keeps it, and it is off when asked.
    #[test]
    fn ambient_occlusion_reaches_the_ground_seen_from_high_up() {
        // Near the ground: the usual fade and radius.
        assert_eq!(ao_reach(0.0), [150.0, 300.0, 0.0, 0.0]);
        assert_eq!(ao_reach(f32::NAN), [150.0, 300.0, 0.0, 0.0]);
        // A camera 400 m over a town sees its streets 700 m away and more: they keep their
        // occlusion, with a radius that stays some pixels wide.
        let lift = crate::shadows::view_lift(400.0);
        let [from, to, pixels, most] = ao_reach(lift);
        assert!(from > 700.0 && to > 1500.0, "{from} {to}");
        assert!(pixels >= 4.0 && most >= 4.0);
    }

    #[test]
    fn the_ground_light_eases_toward_the_ground_seen() {
        use crate::exposure::GroundSeen;
        let red = GroundSeen {
            radiance: [3.0, 0.5, 0.4],
            coverage: 0.5,
        };
        let g = ease_ground([0.0; 4], Some(red), 1.0 / 60.0, true);
        assert_eq!(g, [3.0, 0.5, 0.4, 1.0]);
        // A green ground after it: a frame moves a little of the way.
        let green = GroundSeen {
            radiance: [0.5, 3.0, 0.4],
            coverage: 0.5,
        };
        let g2 = ease_ground(g, Some(green), 1.0 / 60.0, false);
        assert!(g2[0] < 3.0 && g2[0] > 2.8 && g2[1] > 0.5, "{g2:?}");
        // The sky alone in view for a second: the light and most of its weight stay.
        let sky = GroundSeen {
            radiance: [9.0, 9.0, 9.0],
            coverage: 0.0,
        };
        let mut g3 = g;
        for _ in 0..60 {
            g3 = ease_ground(g3, Some(sky), 1.0 / 60.0, false);
        }
        assert_eq!(&g3[..3], &g[..3]);
        assert!(g3[3] > 0.85 && g3[3] < 1.0, "{g3:?}");
        // Off.
        assert_eq!(ease_ground(g, Some(red), -1.0, false)[3], 0.0);
    }

    #[test]
    fn night_follows_the_main_lights_illuminance() {
        let up = Vec3::Y;
        let high = Vec3::new(0.0, 0.8, -0.6);
        let low = Vec3::new(0.0, -0.3, -0.95).normalize();
        let sun = Vec3::splat(110_000.0);
        let moon = Vec3::splat(0.3);
        // A sun up: day, no stand-in moon.
        assert_eq!(sky_night(high, up, sun, sun * 0.8), (0.0, 0.0));
        // A moon up and the brightest light: night, and its own disc is the moon.
        assert_eq!(sky_night(high, up, moon, moon * 0.8), (1.0, 0.0));
        // A sun dimmed to 12 lux by a storm deck at noon, 60° up: still day.
        let up60 = Vec3::new(0.0, 0.866, -0.5);
        let storm = Vec3::splat(12.0);
        assert_eq!(sky_night(up60, up, storm, storm * 0.85), (0.0, 0.0));
        // A sun at full illuminance below the horizon: night with the stand-in moon, whether
        // the air dims it to nothing or there is no atmosphere at all.
        assert_eq!(sky_night(low, up, sun, Vec3::ZERO), (1.0, 1.0));
        assert_eq!(sky_night(low, up, sun, sun), (1.0, 1.0));
        // A moon below the horizon: still night, no stand-in.
        assert_eq!(sky_night(low, up, moon, moon), (1.0, 0.0));
        // On a planet, up is away from its center, not world y.
        let side = Vec3::X;
        assert_eq!(sky_night(Vec3::X, side, sun, sun), (0.0, 0.0));
        assert_eq!(sky_night(Vec3::NEG_X, side, sun, sun).0, 1.0);
        // Dusk: a sun on the horizon is half way.
        let horizon = sky_night(Vec3::new(0.0, 0.0, -1.0), up, sun, sun * 0.01);
        assert!((0.6..0.8).contains(&horizon.0), "{horizon:?}");
    }

    #[test]
    fn reverse_z_perspective() {
        let p = perspective_infinite_reverse(1.0, 1.0, 0.1);
        let near = p * Vec4::new(0.0, 0.0, -0.1, 1.0);
        assert!((near.z / near.w - 1.0).abs() < 1e-5);
        let far = p * Vec4::new(0.0, 0.0, -1.0e9, 1.0);
        assert!(far.z / far.w < 1e-6);
    }

    #[test]
    fn reverse_z_orthographic() {
        let p = orthographic_reverse(10.0, 10.0, 0.0, 100.0);
        let near = p * Vec4::new(0.0, 0.0, 0.0, 1.0);
        let far = p * Vec4::new(0.0, 0.0, -100.0, 1.0);
        assert!((near.z - 1.0).abs() < 1e-5);
        assert!(far.z.abs() < 1e-5);
    }

    #[test]
    fn daylight_exposure_is_sunny_sixteen() {
        let sun = Vec3::new(0.3, 0.9, 0.2).normalize();
        let lum = estimate_scene_luminance(sun, Vec3::splat(100_000.0), 0.0);
        let ev = (lum * 100.0 / 12.5).log2();
        assert!((14.0..16.5).contains(&ev), "ev {ev}");
        let night =
            estimate_scene_luminance(Vec3::new(0.0, -0.5, 0.8).normalize(), Vec3::ZERO, 0.05);
        let ev_night = (night * 100.0 / 12.5).log2();
        assert!(ev_night < 0.0, "ev {ev_night}");
    }
}
