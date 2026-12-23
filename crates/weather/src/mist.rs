//! Mist that lies where it would: on canals, ponds and lake shores, and in the hollows of the
//! land, in still, damp air, at night and at dawn and after rain. The weather's ground fog
//! ([`WeatherState::fog`]) hazes the whole air evenly; this adds the banks one sees from a
//! bridge or a rise, a metre or two deep on the water and in the dips of a meadow, thinning as
//! the wind rises or the sun climbs.
//!
//! The banks are plain [`FogVolume`]s the renderer's volumetric fog lights like any other mist:
//! lanterns glow in them and the low sun shafts through. Each one is fitted to the water under
//! it (a canal gets a long narrow bank along it, open water a broad one), stays over its spot
//! and fades in and out, so walking does not drag the mist along.

use engine_core::prelude::*;
use engine_render::{DirectionalLight, FogVolume};
use engine_world::{FocusPoints, Ground, SurfaceLayers, Water, WeatherState};
use std::collections::HashMap;

/// Wind (m/s at 10 m) under which mist lies undisturbed, and the wind that has blown it away.
const STILL_M_S: f32 = 1.5;
const BLOWN_M_S: f32 = 6.5;
/// Relative humidity where mist starts to form over water, and where it is at its thickest.
const DAMP_RH: f32 = 0.5;
const SOAKED_RH: f32 = 0.85;
/// Height of the sun (sine of its elevation) from which it starts to burn mist off, and the
/// height that has cleared it under an open sky.
const SUN_LOW: f32 = 0.08;
const SUN_HIGH: f32 = 0.5;
/// Light of the sun (lux at the ground) too weak to burn mist off, and the light that does at
/// full strength: a red sun on the horizon or one behind a storm leaves the mist be.
const SUN_WEAK_LUX: f32 = 1500.0;
const SUN_STRONG_LUX: f32 = 30_000.0;
/// Share of the mist a fully overcast sky keeps from the sun.
const CLOUD_KEEPS: f32 = 0.85;
/// How much mist wet ground and wet roofs give off once the rain has stopped (0..1).
const AFTER_RAIN: f32 = 0.7;
/// Rain (mm/h) that starts to wash mist out of the air, and the rain that has cleared it.
const RAIN_THINS_MM_H: f32 = 3.0;
const RAIN_CLEARS_MM_H: f32 = 25.0;
/// How far a bank reaches past the water's edge onto quays and banks, metres.
const SPILL_M: f32 = 2.5;
/// Seconds for a bank to thicken or thin to what the weather asks.
const SETTLE_S: f32 = 25.0;
/// Step and reach of the feelers that find the water's edge round a site, metres.
const FEEL_STEP_M: f32 = 3.0;
const FEEL_STEPS: usize = 9;
/// Water shallower than this is a puddle, not a place for a bank, metres.
const MIN_DEPTH_M: f32 = 0.15;
/// Cells whose water is looked for in one frame.
const NEW_CELLS_A_FRAME: usize = 12;
/// Frames after which a cell is looked at again: water comes late (a level still loading, a
/// lake's bed being read) and goes (a drained lock, a flood).
const LOOK_AGAIN_FRAMES: u64 = 900;
/// Rings round a spot on land that tell a hollow: the ground a field away, and the valley's
/// sides farther off (which count for this share: a broad valley floor holds less than a dip).
const HOLLOW_NEAR_M: f64 = 45.0;
const HOLLOW_FAR_M: f64 = 140.0;
const VALLEY_SHARE: f32 = 0.4;
/// How far the ground round a spot stands over it, metres, for mist to start pooling there,
/// and for a hollow that holds as much as it can.
const HOLLOW_FROM_M: f32 = 0.7;
const HOLLOW_FULL_M: f32 = 3.5;
/// Slope of the ground (rise over run) where pooled mist starts to drain away downhill, and
/// the slope that holds none.
const HOLLOW_LEVEL: f32 = 0.05;
const HOLLOW_STEEP: f32 = 0.16;
/// Mist in a hollow against mist on open water (which feeds its own), and how much deeper it
/// lies than on water.
const LAND_SHARE: f32 = 0.8;
const LAND_DEPTH: f32 = 1.5;
/// Height of the eye over the water from which the banks thin, and the height where they are
/// gone: seen from far above, the fog grid's cells show in a thin layer.
const SEEN_FROM_M: f32 = 45.0;
const GONE_FROM_M: f32 = 90.0;

/// Mist banks on water: switch and sizes.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct MistSettings {
    pub enabled: bool,
    /// Most banks kept at once, nearest the focus first.
    pub max_banks: usize,
    /// Banks form within this distance of the focus, metres (the volumetric fog's own range
    /// is `RenderSettings::volumetric_fog_range`).
    pub reach_m: f32,
    /// One bank per cell of this size, metres.
    pub cell_m: f32,
    /// Multiplies the banks' density (1 = as the weather has it).
    pub strength: f32,
    /// Extinction (1/m) of a bank at full strength, for an eye looking down into it: 0.05 is
    /// a veil on the water, 0.15 hides it. Drifting holes thin it by half on average.
    pub density: f32,
    /// Depth of a bank, metres (each bank's own is 0.7 to 1.3 of it): low enough to look
    /// over from a quay or a boat. A layer the eye stands in (2 m and more) washes the whole
    /// view out and hides the water.
    pub depth_m: f32,
    /// Size of the wisps and holes in a bank, metres (each bank's own is 0.75 to 1.25 of it).
    /// Small wisps tear the top of the layer; big ones leave whole reaches clear.
    pub wisp_m: f32,
    /// What the mist scatters of the light on it (red, green, blue).
    pub albedo: [f32; 3],
    /// Mist also pools in the hollows of the land (dips in a meadow, a stream's cut, the foot
    /// of a slope), not only on water.
    pub on_land: bool,
}

impl Default for MistSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            max_banks: 28,
            reach_m: 170.0,
            cell_m: 26.0,
            strength: 1.0,
            density: 0.09,
            depth_m: 1.3,
            wisp_m: 9.0,
            // A little warm: lit by a blue dawn sky alone, white mist reads as blue smoke.
            albedo: [0.95, 0.92, 0.87],
            on_land: true,
        }
    }
}

/// One bank of mist the weather keeps over a patch of water.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct MistBank {
    /// Its cell (world X/Z over `MistSettings::cell_m`).
    pub cell: IVec2,
    /// 0..1 how thick it is now; eases toward what the weather asks.
    pub strength: f32,
    /// The water it was fitted to.
    pub site: MistSite,
}

/// Where a bank would lie in a cell: fitted to the water there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MistSite {
    /// Middle of the bank on the water's surface.
    pub at: DVec3,
    /// Unit X/Z direction of its long side.
    pub along: Vec2,
    /// Half its length and half its width, metres.
    pub half: Vec2,
    /// 0..1 how much of the weather's mist this place holds: open water all of it, a hollow
    /// by how deep and level it is.
    pub share: f32,
    /// A hollow of the land, not water.
    pub land: bool,
}

/// What the banks know between steps.
#[derive(Resource, Debug, Default)]
pub struct MistField {
    /// Cells looked at so far: the site found there (none for dry ones) and the frame it was
    /// looked at.
    sites: HashMap<IVec2, (Option<MistSite>, u64)>,
    /// Frames counted, for looking again.
    frame: u64,
    /// Size of the cells `sites` was found with, and the depth the banks were laid with.
    cell_m: f32,
    depth_m: f32,
    /// Whether `sites` was found with the land's hollows looked at too.
    on_land: bool,
    /// Strength the weather asked for at the last step, 0..1.
    pub strength: f32,
    /// Set by `weather.advance`: the next step takes the banks straight to their strength.
    pub settle_now: bool,
}

impl MistField {
    /// Forget where the water was found: every cell is looked at afresh.
    pub fn look_again(&mut self) {
        self.sites.clear();
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 0..1 how much mist lies on the water in this weather, with the ground around `wetness`
/// (0..1) wet. Still, damp air at night and at dawn gives the most; wind blows it off, the
/// climbing sun burns it off unless clouds hide it, hard rain washes it out, and the hour after
/// rain brings it back as the wet town steams.
pub fn mist_strength(state: &WeatherState, wetness: f32) -> f32 {
    mist_under(state, wetness, state.sun_direction.y, SUN_STRONG_LUX)
}

/// [`mist_strength`] under a sun that stands `sun_height` high (the sine of its elevation)
/// and lights the ground with `sun_lux`: the scene's own brightest light, where a game or an
/// editor lights the scene itself and the weather's clock is not the sun.
pub fn mist_under(state: &WeatherState, wetness: f32, sun_height: f32, sun_lux: f32) -> f32 {
    let wind = Vec2::new(state.wind.x, state.wind.z).length();
    let still = 1.0 - smooth(STILL_M_S, BLOWN_M_S, wind);
    let damp = smooth(DAMP_RH, SOAKED_RH, state.humidity);
    let sun = smooth(SUN_LOW, SUN_HIGH, sun_height)
        * smooth(SUN_WEAK_LUX, SUN_STRONG_LUX, sun_lux)
        * (1.0 - CLOUD_KEEPS * state.cloud_cover.clamp(0.0, 1.0));
    let raining = smooth(0.2, 2.0, state.precipitation_mm_h);
    let steaming = AFTER_RAIN * wetness.clamp(0.0, 1.0) * (1.0 - raining) * (0.4 + 0.6 * damp);
    let washed = 1.0 - smooth(RAIN_THINS_MM_H, RAIN_CLEARS_MM_H, state.precipitation_mm_h);
    let formed = (damp * (1.0 - sun)).max(steaming * (1.0 - 0.6 * sun));
    // Ground fog and mist on the water are the same air: fog always brings the banks.
    (still * washed * formed).max(state.fog.clamp(0.0, 1.0) * washed * 0.9)
}

/// 0..1 how well the air pools into fog on low ground: still, damp, cooling under an open sky
/// with the sun down or low, and no rain washing it out. The sea of fog ([`crate::sea`])
/// fills by this.
pub(crate) fn pooling_air(state: &WeatherState, sun_height: f32, sun_lux: f32) -> f32 {
    let wind = Vec2::new(state.wind.x, state.wind.z).length();
    let still = 1.0 - smooth(STILL_M_S, BLOWN_M_S, wind);
    let damp = smooth(0.55, 0.8, state.humidity);
    let open_sky = 1.0 - 0.5 * state.cloud_cover.clamp(0.0, 1.0);
    let sun = smooth(SUN_LOW, SUN_HIGH, sun_height) * smooth(SUN_WEAK_LUX, SUN_STRONG_LUX, sun_lux);
    let washed = 1.0
        - smooth(
            RAIN_THINS_MM_H * 0.3,
            RAIN_CLEARS_MM_H * 0.3,
            state.precipitation_mm_h,
        );
    still * damp * open_sky * (1.0 - sun) * washed
}

/// A stable 0..1 number for a cell, for placing its site off the grid's lines.
fn cell_noise(cell: IVec2, salt: u32) -> f32 {
    let mut h = (cell.x as u32).wrapping_mul(0x9E37_79B1)
        ^ (cell.y as u32).wrapping_mul(0x85EB_CA77)
        ^ salt.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// Finds the water in a cell and fits a bank to it: feelers go out from the wettest of a few
/// spots in eight directions until they meet the bank; the longest pair gives the bank's long
/// side and the pair across it its width. None where the cell has no water to speak of.
pub fn site_in_cell(water: &Water, cell: IVec2, cell_m: f32, height_hint: f64) -> Option<MistSite> {
    let open = |x: f64, z: f64| {
        water
            .sample(DVec3::new(x, height_hint, z))
            .filter(|w| w.depth >= MIN_DEPTH_M)
    };
    // The jittered middle first, then the cell's quarters: a canal can cross a corner.
    let c = cell_m as f64;
    let (x0, z0) = (cell.x as f64 * c, cell.y as f64 * c);
    let jitter = (cell_noise(cell, 1) as f64, cell_noise(cell, 2) as f64);
    let spots = [
        (0.3 + 0.4 * jitter.0, 0.3 + 0.4 * jitter.1),
        (0.25, 0.25),
        (0.75, 0.25),
        (0.25, 0.75),
        (0.75, 0.75),
    ];
    let (x, z, surface) = spots.iter().find_map(|(u, v)| {
        let (x, z) = (x0 + u * c, z0 + v * c);
        open(x, z).map(|w| (x, z, w.surface_height))
    })?;

    // How far the water runs each way.
    let mut runs = [0.0f32; 8];
    for (k, run) in runs.iter_mut().enumerate() {
        let a = k as f32 * std::f32::consts::FRAC_PI_4;
        let (dx, dz) = (a.cos() as f64, a.sin() as f64);
        for step in 1..=FEEL_STEPS {
            let d = step as f32 * FEEL_STEP_M;
            if open(x + dx * d as f64, z + dz * d as f64).is_none() {
                break;
            }
            *run = d;
        }
    }
    // Long side: the direction pair with the most water; width: the pair across it.
    let (k, _) = (0..4)
        .map(|k| (k, runs[k] + runs[k + 4]))
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    let across = (k + 2) % 4;
    let a = k as f32 * std::f32::consts::FRAC_PI_4;
    let along = Vec2::new(a.cos(), a.sin());
    let side = Vec2::new(-along.y, along.x);
    // Centre the bank between the banks it found, so it does not hang over one quay.
    let (fore, back) = (runs[k], runs[k + 4]);
    let (left, right) = (runs[across], runs[across + 4]);
    let shift = along * ((fore - back) * 0.5) + side * ((left - right) * 0.5);
    let half = Vec2::new(
        ((fore + back) * 0.5 + SPILL_M).min(cell_m * 0.8),
        ((left + right) * 0.5 + SPILL_M).min(cell_m * 0.8),
    );
    Some(MistSite {
        at: DVec3::new(x + shift.x as f64, surface, z + shift.y as f64),
        along,
        half,
        share: 1.0,
        land: false,
    })
}

/// Finds whether a cell of dry land is a hollow that holds mist: cold damp air runs downhill
/// and pools where the ground round a spot stands over it, in a dip a field across or on the
/// floor of a valley. The bank lies along the hollow (the way the ground stays low). None on
/// level ground, on slopes and on rises.
pub fn hollow_in_cell(ground: &Ground, cell: IVec2, cell_m: f32) -> Option<MistSite> {
    let c = cell_m as f64;
    let x = (cell.x as f64 + 0.3 + 0.4 * cell_noise(cell, 1) as f64) * c;
    let z = (cell.y as f64 + 0.3 + 0.4 * cell_noise(cell, 2) as f64) * c;
    // From far above, so the open ground answers and not a cave under it.
    let height = |x: f64, z: f64| ground.height(DVec3::new(x, 1.0e5, z));
    let here = height(x, z)?;
    let ring = |r: f64| -> Option<[f32; 8]> {
        let mut over = [0.0f32; 8];
        for (k, over) in over.iter_mut().enumerate() {
            let a = k as f64 * std::f64::consts::FRAC_PI_4;
            *over = (height(x + a.cos() * r, z + a.sin() * r)? - here) as f32;
        }
        Some(over)
    };
    let near = ring(HOLLOW_NEAR_M)?;
    let far = ring(HOLLOW_FAR_M)?;
    let mean = |ring: &[f32; 8]| ring.iter().sum::<f32>() / 8.0;
    let sunk = mean(&near).max(VALLEY_SHARE * mean(&far));
    let slope =
        Vec2::new(near[0] - near[4], near[2] - near[6]).length() / (2.0 * HOLLOW_NEAR_M as f32);
    let share = smooth(HOLLOW_FROM_M, HOLLOW_FULL_M, sunk)
        * (1.0 - smooth(HOLLOW_LEVEL, HOLLOW_STEEP, slope));
    if share < 0.05 {
        return None;
    }
    // Along the hollow: the pair of opposite directions where the ground stays lowest.
    let (k, _) = (0..4)
        .map(|k| (k, near[k] + near[k + 4]))
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    let a = k as f32 * std::f32::consts::FRAC_PI_4;
    Some(MistSite {
        at: DVec3::new(x, here, z),
        along: Vec2::new(a.cos(), a.sin()),
        // Wider than its cell: neighbours run into each other and no bank shows its box.
        half: Vec2::new(cell_m * 0.8, cell_m * 0.65),
        share: share * LAND_SHARE,
        land: true,
    })
}

/// Where a bank's middle floats and how deep it is, metres: banks differ, some hollows hold
/// more.
fn bank_depth(settings: &MistSettings, site: &MistSite, cell: IVec2) -> f32 {
    let land = if site.land { LAND_DEPTH } else { 1.0 };
    settings.depth_m.max(0.2) * land * (0.7 + 0.6 * cell_noise(cell, 3))
}

/// The fog a bank draws at `strength` (0..1) over a site. The box stays as it is while the
/// mist in it thickens and thins: thin mist keeps to the box's middle, low on the water.
pub fn bank_fog(settings: &MistSettings, site: &MistSite, strength: f32, cell: IVec2) -> FogVolume {
    let s = strength.clamp(0.0, 1.0);
    let depth = bank_depth(settings, site, cell);
    FogVolume::new([site.half.x, depth * 0.5, site.half.y])
        .with_density(settings.density.max(0.0) * s * (0.6 + 0.8 * cell_noise(cell, 5)))
        .with_albedo(settings.albedo)
        // Soft sides and top: a bank has no edge to see. Thin mist fades in over more of the
        // box, so it lies shallower.
        .with_edge_falloff(depth * (0.5 - 0.2 * s))
        // Patches and holes a few strides across, drifting with the air.
        .with_noise(
            1.0,
            settings.wisp_m.max(0.5) * (0.75 + 0.5 * cell_noise(cell, 4)),
        )
        .with_anisotropy(0.55)
}

/// Where a bank's box sits: on the water, a hand's breadth of it below the surface to hide
/// the seam, turned along the water.
fn bank_transform(settings: &MistSettings, site: &MistSite, cell: IVec2) -> Transform {
    Transform {
        translation: site.at + DVec3::Y * (bank_depth(settings, site, cell) * 0.5 - 0.15) as f64,
        rotation: Quat::from_rotation_y(-site.along.y.atan2(site.along.x)),
        scale: Vec3::ONE,
    }
}

/// Each frame: banks rise on the water near the focus when the air allows, and thin when not.
/// While the world's time stands still (an editor, a paused game) they are simply where the
/// weather would have them, so a still picture has its mist.
#[allow(clippy::too_many_arguments)]
pub(crate) fn mist_system(
    mut commands: Commands,
    time: Res<Time>,
    settings: Res<MistSettings>,
    state: Res<WeatherState>,
    focus: Res<FocusPoints>,
    surface: Res<SurfaceLayers>,
    water: Option<Res<Water>>,
    ground: Option<Res<Ground>>,
    mut field: ResMut<MistField>,
    mut banks: Query<(Entity, &mut MistBank, &mut FogVolume)>,
    lights: Query<(&GlobalTransform, &DirectionalLight)>,
) {
    // The sun as the scene has it: its brightest directional light (light runs along −Z).
    let sun = lights
        .iter()
        .max_by(|a, b| a.1.illuminance.total_cmp(&b.1.illuminance))
        .map(|(at, light)| ((at.rotation() * Vec3::Z).y, light.illuminance));
    lay(
        &mut commands,
        time.delta_secs(),
        sun,
        &settings,
        &state,
        &focus,
        &surface,
        water.as_deref(),
        ground.as_deref(),
        &mut field,
        &mut banks,
    );
}

/// One frame of `dt` world seconds (none: the banks settle at once).
#[allow(clippy::too_many_arguments)]
fn lay(
    commands: &mut Commands,
    dt: f32,
    sun: Option<(f32, f32)>,
    settings: &MistSettings,
    state: &WeatherState,
    focus: &FocusPoints,
    surface: &SurfaceLayers,
    water: Option<&Water>,
    ground: Option<&Ground>,
    field: &mut MistField,
    banks: &mut Query<(Entity, &mut MistBank, &mut FogVolume)>,
) {
    let eye = focus.primary();
    let wetness = surface.sample(eye).wetness;
    let ground = ground.filter(|_| settings.on_land);
    let asked = if settings.enabled && (water.is_some() || ground.is_some()) {
        let (height, lux) = sun.unwrap_or((state.sun_direction.y, SUN_STRONG_LUX));
        mist_under(state, wetness, height, lux) * settings.strength
    } else {
        0.0
    };
    field.strength = asked;
    let settle = std::mem::take(&mut field.settle_now) || dt <= 0.0;
    let ease = if settle {
        1.0
    } else {
        1.0 - (-dt / SETTLE_S).exp()
    };
    if field.cell_m != settings.cell_m || field.on_land != ground.is_some() {
        field.sites.clear();
        field.cell_m = settings.cell_m;
        field.on_land = ground.is_some();
    }
    // Banks sit by their depth: a new depth lays them anew.
    let relay = field.depth_m != settings.depth_m;
    field.depth_m = settings.depth_m;
    let cell_m = settings.cell_m.max(4.0);
    let cell_of = |p: DVec3| {
        IVec2::new(
            (p.x / cell_m as f64).floor() as i32,
            (p.z / cell_m as f64).floor() as i32,
        )
    };

    // The cells that should hold a bank: the nearest wet ones within reach.
    let mut wanted: Vec<(f32, IVec2, MistSite)> = Vec::new();
    if asked > 0.01 {
        let reach = settings.reach_m.max(cell_m);
        let span = (reach / cell_m).ceil() as i32;
        let home = cell_of(eye);
        // New ground is looked at a few cells a frame, so walking on never costs a hitch.
        let mut to_look = if settle {
            usize::MAX
        } else {
            NEW_CELLS_A_FRAME
        };
        field.frame += 1;
        let now = field.frame;
        for dz in -span..=span {
            for dx in -span..=span {
                let cell = home + IVec2::new(dx, dz);
                let known = field.sites.get(&cell).copied();
                let stale = known.is_none_or(|(_, looked)| now - looked > LOOK_AGAIN_FRAMES);
                let site = if stale && to_look > 0 {
                    to_look -= 1;
                    let site = water
                        .and_then(|water| site_in_cell(water, cell, cell_m, eye.y))
                        .or_else(|| {
                            // A hollow under water is a pond's bed, not a meadow's dip.
                            let site = hollow_in_cell(ground?, cell, cell_m)?;
                            let wet = water.is_some_and(|w| w.sample(site.at).is_some());
                            (!wet).then_some(site)
                        });
                    field.sites.insert(cell, (site, now));
                    site
                } else if let Some((site, _)) = known {
                    site
                } else {
                    continue;
                };
                let Some(site) = site else { continue };
                let d = Vec2::new((site.at.x - eye.x) as f32, (site.at.z - eye.z) as f32).length();
                if d <= reach {
                    wanted.push((d, cell, site));
                }
            }
        }
        wanted.sort_by(|a, b| a.0.total_cmp(&b.0));
        wanted.truncate(settings.max_banks);
        // Far from here the cells looked at are of no more use.
        if field.sites.len() > 4096 {
            field
                .sites
                .retain(|cell, _| (*cell - home).abs().max_element() <= span * 2);
        }
    }

    // Banks there already ease toward what the weather asks; those no longer wanted thin away.
    let seen_from =
        |site: &MistSite| 1.0 - smooth(SEEN_FROM_M, GONE_FROM_M, (eye.y - site.at.y) as f32);
    let mut held: Vec<IVec2> = Vec::new();
    let mut carried: Vec<(IVec2, f32)> = Vec::new();
    for (entity, mut bank, mut fog) in banks.iter_mut() {
        let want = wanted.iter().find(|(_, cell, _)| *cell == bank.cell);
        // A bank whose water has moved or gone is laid anew where it is now, as thick as
        // it was.
        if let Some((_, _, site)) = want
            && (*site != bank.site || relay)
        {
            carried.push((bank.cell, bank.strength));
            commands.entity(entity).despawn();
            continue;
        }
        let site = bank.site;
        let target = if want.is_some() {
            asked * site.share * seen_from(&site)
        } else {
            0.0
        };
        bank.strength += (target - bank.strength) * ease;
        if want.is_none() && bank.strength < 0.004 {
            commands.entity(entity).despawn();
            continue;
        }
        *fog = bank_fog(settings, &site, bank.strength, bank.cell);
        held.push(bank.cell);
    }
    for (_, cell, site) in &wanted {
        if held.contains(cell) {
            continue;
        }
        let strength = if settle {
            asked * site.share * seen_from(site)
        } else {
            carried
                .iter()
                .find(|(c, _)| c == cell)
                .map_or(0.0, |(_, strength)| *strength)
        };
        commands.spawn((
            bank_transform(settings, site, *cell),
            bank_fog(settings, site, strength, *cell),
            MistBank {
                cell: *cell,
                strength,
                site: *site,
            },
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_world::{WaterQuery, WaterSample};

    /// A canal 8 m wide along X at z = 40..48, and a lake west of x = -100.
    struct Town;
    impl WaterQuery for Town {
        fn sample(&self, p: DVec3) -> Option<WaterSample> {
            let canal = (40.0..=48.0).contains(&p.z) && p.x > -60.0;
            let lake = p.x < -100.0;
            (canal || lake).then_some(WaterSample {
                surface_height: 2.0,
                depth: 1.5,
                velocity: Vec3::ZERO,
                normal: Vec3::Y,
            })
        }
    }

    fn dawn() -> WeatherState {
        WeatherState {
            humidity: 0.95,
            wind: Vec3::new(0.6, 0.0, 0.2),
            sun_direction: Vec3::new(-0.99, 0.03, 0.1).normalize(),
            cloud_cover: 0.2,
            precipitation_mm_h: 0.0,
            fog: 0.0,
            ..Default::default()
        }
    }

    #[test]
    fn mist_wants_still_damp_air_and_a_low_sun() {
        let calm = mist_strength(&dawn(), 0.0);
        assert!(calm > 0.8, "a still damp dawn: {calm}");
        let windy = WeatherState {
            wind: Vec3::new(9.0, 0.0, 0.0),
            ..dawn()
        };
        assert!(mist_strength(&windy, 0.0) < 0.02, "wind blows it away");
        let noon = WeatherState {
            sun_direction: Vec3::new(0.0, 0.9, -0.4).normalize(),
            ..dawn()
        };
        assert!(mist_strength(&noon, 0.0) < 0.2, "the sun burns it off");
        let grey_noon = WeatherState {
            cloud_cover: 1.0,
            ..noon
        };
        assert!(
            mist_strength(&grey_noon, 0.0) > 0.6,
            "under an overcast it stays"
        );
        // A red sun on the horizon is too weak to clear it, however the clock stands.
        assert!(mist_under(&noon, 0.0, 0.9, 800.0) > 0.8);
        let dry = WeatherState {
            humidity: 0.4,
            ..dawn()
        };
        assert!(mist_strength(&dry, 0.0) < 0.01, "dry air holds none");
        // After rain the wet town steams, even in air too dry for mist by itself.
        assert!(mist_strength(&dry, 1.0) > 0.2);
        let downpour = WeatherState {
            precipitation_mm_h: 40.0,
            ..dawn()
        };
        assert!(
            mist_strength(&downpour, 1.0) < 0.02,
            "hard rain washes it out"
        );
        let fog = WeatherState {
            fog: 0.8,
            wind: Vec3::new(5.0, 0.0, 0.0),
            ..dry
        };
        assert!(mist_strength(&fog, 0.0) > 0.6, "fog brings the banks");
    }

    #[test]
    fn a_bank_is_fitted_to_the_canal_under_it() {
        let water = Water(std::sync::Arc::new(Town));
        // Cell (0, 1) of 26 m spans z = 26..52: the canal crosses it.
        let site = site_in_cell(&water, IVec2::new(0, 1), 26.0, 3.0).expect("the canal's cell");
        assert!(site.along.x.abs() > 0.99, "lies along the canal: {site:?}");
        assert!((site.at.z - 44.0).abs() < 1.6, "in mid-canal: {site:?}");
        assert!(
            site.half.y > 4.0 && site.half.y < 8.0,
            "the canal's width and a little quay: {site:?}"
        );
        assert!(site.half.x > 15.0, "long: {site:?}");
        assert_eq!(site.at.y, 2.0);
        // Dry ground has none; open water gets a broad one.
        assert!(site_in_cell(&water, IVec2::new(0, -3), 26.0, 3.0).is_none());
        let lake = site_in_cell(&water, IVec2::new(-8, 0), 26.0, 3.0).expect("the lake");
        assert!(lake.half.x > 15.0 && lake.half.y > 15.0, "{lake:?}");
    }

    /// World seconds the test's frames take (none: time stands still).
    #[derive(Resource)]
    struct Frame(f32);

    #[allow(clippy::too_many_arguments)]
    fn frame(
        mut commands: Commands,
        dt: Res<Frame>,
        settings: Res<MistSettings>,
        state: Res<WeatherState>,
        focus: Res<FocusPoints>,
        surface: Res<SurfaceLayers>,
        water: Res<Water>,
        ground: Option<Res<Ground>>,
        mut field: ResMut<MistField>,
        mut banks: Query<(Entity, &mut MistBank, &mut FogVolume)>,
    ) {
        lay(
            &mut commands,
            dt.0,
            None,
            &settings,
            &state,
            &focus,
            &surface,
            Some(&water),
            ground.as_deref(),
            &mut field,
            &mut banks,
        );
    }

    fn world_at(state: WeatherState) -> (World, bevy_ecs::system::SystemId) {
        let mut world = World::new();
        world.insert_resource(Frame(0.0));
        world.insert_resource(MistSettings::default());
        world.insert_resource(MistField::default());
        world.insert_resource(state);
        world.insert_resource(FocusPoints {
            points: vec![DVec3::new(0.0, 3.0, 30.0)],
        });
        world.insert_resource(SurfaceLayers::default());
        world.insert_resource(Water(std::sync::Arc::new(Town)));
        let id = world.register_system(frame);
        (world, id)
    }

    fn banks(world: &mut World) -> Vec<(MistBank, FogVolume, Transform)> {
        world
            .query::<(&MistBank, &FogVolume, &Transform)>()
            .iter(world)
            .map(|(b, f, t)| (*b, *f, *t))
            .collect()
    }

    #[test]
    fn banks_rise_on_the_water_at_dawn_and_go_with_the_wind() {
        let (mut world, step) = world_at(dawn());
        world.resource_mut::<MistField>().settle_now = true;
        world.run_system(step).unwrap();
        let risen = banks(&mut world);
        assert!(!risen.is_empty(), "no banks at dawn");
        assert!(risen.len() <= MistSettings::default().max_banks);
        for (_, fog, transform) in &risen {
            assert!(fog.density > 0.02 && fog.density < 0.13, "{fog:?}");
            // On the water (surface 2 m), not in the sky or under the bed.
            assert!(
                transform.translation.y > 2.0 && transform.translation.y < 4.5,
                "{transform:?}"
            );
            let on_canal = (38.0..=50.0).contains(&transform.translation.z);
            let on_lake = transform.translation.x < -95.0;
            assert!(on_canal || on_lake, "a bank on dry ground: {transform:?}");
        }
        // The same cells next step: nothing is spawned twice.
        world.run_system(step).unwrap();
        assert_eq!(banks(&mut world).len(), risen.len());

        // A gale: with the banks told to settle at once, all are gone.
        world.resource_mut::<WeatherState>().wind = Vec3::new(12.0, 0.0, 0.0);
        world.resource_mut::<MistField>().settle_now = true;
        world.run_system(step).unwrap();
        world.run_system(step).unwrap();
        assert!(banks(&mut world).is_empty(), "mist in a gale");
    }

    /// A dell 8 m deep and some 140 m across in a plain, far from the town's water, and a
    /// long even slope east of x = 2000.
    struct Dell;
    const DELL: DVec3 = DVec3::new(600.0, 0.0, -600.0);
    impl engine_world::GroundQuery for Dell {
        fn sample(&self, p: DVec3) -> Option<engine_world::GroundSample> {
            let r2 = (p.x - DELL.x).powi(2) + (p.z - DELL.z).powi(2);
            let slope = (p.x - 2000.0).max(0.0) * 0.25;
            Some(engine_world::GroundSample {
                height: (r2 / 600.0).min(8.0) + slope,
                normal: Vec3::Y,
                surface: engine_world::SurfaceId(3),
            })
        }
    }

    #[test]
    fn a_hollow_of_the_land_holds_mist_and_a_plain_or_a_slope_none() {
        let ground = Ground(std::sync::Arc::new(Dell));
        let cell_at =
            |x: f64, z: f64| IVec2::new((x / 26.0).floor() as i32, (z / 26.0).floor() as i32);
        let dell = hollow_in_cell(&ground, cell_at(DELL.x, DELL.z), 26.0).expect("the dell");
        assert!(dell.land && dell.share > 0.4, "{dell:?}");
        assert!(dell.at.y < 1.5, "on the dell's floor: {dell:?}");
        // The plain round it, the dell's rim (ground falls away on one side only) and the
        // slope hold none.
        assert!(hollow_in_cell(&ground, cell_at(0.0, 0.0), 26.0).is_none());
        assert!(hollow_in_cell(&ground, cell_at(DELL.x + 90.0, DELL.z), 26.0).is_none());
        assert!(hollow_in_cell(&ground, cell_at(2600.0, 0.0), 26.0).is_none());
    }

    #[test]
    fn mist_pools_in_the_dell_at_dawn_unless_told_to_keep_to_water() {
        let (mut world, step) = world_at(dawn());
        world.insert_resource(Ground(std::sync::Arc::new(Dell)));
        world.resource_mut::<FocusPoints>().points = vec![DELL + DVec3::new(30.0, 3.0, 0.0)];
        world.resource_mut::<MistField>().settle_now = true;
        world.run_system(step).unwrap();
        let risen = banks(&mut world);
        assert!(risen.len() >= 4, "no mist in the dell: {risen:?}");
        for (bank, fog, transform) in &risen {
            assert!(bank.site.land, "{bank:?}");
            let from_dell = transform.translation.distance(DELL);
            assert!(from_dell < 75.0, "mist on the plain: {transform:?}");
            assert!(fog.density > 0.0 && fog.density < 0.13, "{fog:?}");
            // Thinner than on water, and thickest where the dell is deepest.
            assert!(bank.strength <= LAND_SHARE + 1e-4, "{bank:?}");
        }
        world.resource_mut::<MistSettings>().on_land = false;
        world.resource_mut::<MistField>().settle_now = true;
        world.run_system(step).unwrap();
        world.run_system(step).unwrap();
        assert!(
            banks(&mut world).is_empty(),
            "mist on land though switched off"
        );
    }

    #[test]
    fn water_that_comes_late_still_gets_its_mist() {
        /// No water until it is switched on (a level still loading).
        struct Late(std::sync::Arc<std::sync::atomic::AtomicBool>);
        impl WaterQuery for Late {
            fn sample(&self, p: DVec3) -> Option<WaterSample> {
                self.0
                    .load(std::sync::atomic::Ordering::Relaxed)
                    .then(|| Town.sample(p))
                    .flatten()
            }
        }
        let (mut world, step) = world_at(dawn());
        let there = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        world.insert_resource(Water(std::sync::Arc::new(Late(there.clone()))));
        world.resource_mut::<Frame>().0 = 1.0 / 60.0;
        for _ in 0..120 {
            world.run_system(step).unwrap();
        }
        assert!(banks(&mut world).is_empty());
        there.store(true, std::sync::atomic::Ordering::Relaxed);
        for _ in 0..LOOK_AGAIN_FRAMES + 120 {
            world.run_system(step).unwrap();
        }
        assert!(!banks(&mut world).is_empty(), "the late water has no mist");
    }

    #[test]
    fn banks_thicken_over_half_a_minute_and_thin_as_slowly() {
        let (mut world, step) = world_at(dawn());
        world.resource_mut::<Frame>().0 = 1.0 / 60.0;
        // The first frames only find the water; then the banks start from nothing.
        for _ in 0..30 {
            world.run_system(step).unwrap();
        }
        let early = banks(&mut world);
        assert!(!early.is_empty());
        assert!(early.iter().all(|(b, ..)| b.strength < 0.05), "{early:?}");
        for _ in 0..60 * 90 {
            world.run_system(step).unwrap();
        }
        let risen = banks(&mut world);
        assert!(risen.iter().all(|(b, ..)| b.strength > 0.8), "{risen:?}");
        // The wind gets up: a few seconds on they are thinner but still there.
        world.resource_mut::<WeatherState>().wind = Vec3::new(12.0, 0.0, 0.0);
        for _ in 0..60 * 5 {
            world.run_system(step).unwrap();
        }
        let thinning = banks(&mut world);
        assert!(!thinning.is_empty());
        assert!(
            thinning
                .iter()
                .all(|(b, ..)| b.strength > 0.3 && b.strength < 0.9),
            "{thinning:?}"
        );
        for _ in 0..60 * 240 {
            world.run_system(step).unwrap();
        }
        assert!(banks(&mut world).is_empty(), "gone after minutes of wind");
    }
}
