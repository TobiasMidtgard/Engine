//! Drains pouring waste into the water: a stain that spreads from where each one lands and
//! drifts off downwind, the water boiling where it pours in.
//!
//! Put a [`WaterOutfall`] on the entity of a drain pipe, culvert or gutter spout: it pours
//! along the entity's +Z and lands [`WaterOutfall::reach_m`] out from it on the water below.
//! [`outfall_system`] gathers the nearest ones round the camera into [`Outfalls`] each frame
//! for the renderer, which colours the water toward what each lets out ([`Waste`]). One
//! with an [`OutfallMouth`] over the water is seen pouring: a rope of its waste water arcs
//! out of the pipe and falls in, drawn with the falls ([`Outfalls::falls`]).
//!
//! The plume is a turbulent wake in still water: it widens about a sixth of a meter for
//! every meter it runs (a jet's spread, Fischer et al. 1979, "Mixing in Inland and Coastal
//! Waters"), thins as it widens, wanders, and breaks into patches that drift on with it;
//! in wind the surface water carries it off downwind.

use engine_core::math::{DVec3, Vec2, Vec3};
use engine_core::prelude::*;
use serde::{Deserialize, Serialize};

use std::sync::Arc;

use crate::body::{WaterBody, WaterOptics};
use crate::flow::{FALL_POINTS, FallPoint, Falls, Lip};

/// Drains drawn at once (the nearest ones).
pub const MAX_OUTFALLS: usize = 16;
/// Drains further than this from the camera leave no stain, meters.
pub const OUTFALL_REACH_M: f64 = 400.0;

/// What a drain lets out, and so the colour it gives the water.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Waste {
    /// A town's drain: grey-brown and cloudy.
    #[default]
    Sewage,
    /// A tannery's spent bark liquor: tannins, a dark rusty brown.
    Tannery,
    /// A dye works' indigo vat rinse: inky blue.
    Indigo,
    /// A dye works' madder: a dull red.
    Madder,
    /// Lime wash, soap or a fuller's clay: milky.
    Lime,
}

impl Waste {
    /// Every kind, in the renderer's order ([`Waste::index`]).
    pub const ALL: [Waste; 5] = [
        Waste::Sewage,
        Waste::Tannery,
        Waste::Indigo,
        Waste::Madder,
        Waste::Lime,
    ];

    /// Its place in [`Waste::ALL`] (and the renderer's table).
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|w| *w == self).unwrap_or(0)
    }

    /// The water as the waste leaves it, before it mixes in.
    pub fn optics(self) -> WaterOptics {
        let base = WaterOptics {
            roughness: 0.06,
            foam: 0.6,
            caustics: 0.1,
            refraction: 0.3,
            ..WaterOptics::default()
        };
        match self {
            // Fine organic matter and soap scatter a lot and greyly; humic matter browns it.
            Waste::Sewage => WaterOptics {
                absorption: [1.5, 1.4, 1.65],
                scattering: 12.0,
                scatter_color: [0.5, 0.46, 0.37],
                backscatter: 0.025,
                ..base
            },
            // Tannins absorb blue and green hard (a strong tea), little scatters.
            Waste::Tannery => WaterOptics {
                absorption: [1.0, 2.0, 3.2],
                scattering: 6.0,
                scatter_color: [0.6, 0.36, 0.18],
                backscatter: 0.02,
                ..base
            },
            // Indigo takes the red and the green.
            // (Dulled by the sump's own browns: a vat rinse is dilute, not paint.)
            Waste::Indigo => WaterOptics {
                absorption: [2.8, 1.7, 0.9],
                scattering: 4.0,
                scatter_color: [0.16, 0.21, 0.4],
                backscatter: 0.02,
                ..base
            },
            // Madder (alizarin) takes the green and the blue.
            Waste::Madder => WaterOptics {
                absorption: [0.9, 2.4, 2.2],
                scattering: 4.0,
                scatter_color: [0.5, 0.2, 0.13],
                backscatter: 0.02,
                ..base
            },
            // Chalky particles: very turbid, bright, near white.
            Waste::Lime => WaterOptics {
                absorption: [0.6, 0.5, 0.55],
                scattering: 20.0,
                scatter_color: [0.8, 0.82, 0.76],
                backscatter: 0.03,
                ..base
            },
        }
    }
}

/// A drain pouring into the water: it pours along the entity's +Z and lands `reach_m` out
/// from the entity, on the water below it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WaterOutfall {
    /// What it lets out.
    pub waste: Waste,
    /// How much, liters a second: a house's drain 0.5-2, a street's culvert 5-20, a works' 30+.
    pub flow_l_s: f32,
    /// How far out from the entity it lands, meters (a pipe's mouth and the arc of its pour).
    pub reach_m: f32,
}

/// Where a [`WaterOutfall`]'s water leaves its pipe, in the entity's own frame (meters): the
/// bottom of the bore at its open end. With one, the drain is seen pouring: a stream of its
/// waste arcs out along +Z and falls to the water below ([`pour_of`]), boiling where it
/// lands. Without one (a drain under the water) it only stains the water.
#[derive(Component, Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct OutfallMouth(pub Vec3);

impl Default for WaterOutfall {
    fn default() -> Self {
        Self {
            waste: Waste::Sewage,
            flow_l_s: 2.0,
            reach_m: 0.6,
        }
    }
}

impl WaterOutfall {
    /// A drain letting out `waste` at `flow_l_s` liters a second.
    pub fn new(waste: Waste, flow_l_s: f32) -> Self {
        Self {
            waste,
            flow_l_s,
            ..Self::default()
        }
    }

    /// How far its stain runs before it has mixed away, meters: the stain's area goes with
    /// what comes in, so its length with the square root (14 m from 2 l/s, 44 m from 20).
    pub fn plume_m(&self) -> f32 {
        (14.0 * (self.flow_l_s.max(0.0) / 2.0).sqrt()).clamp(3.0, 80.0)
    }

    /// The radius of the patch it boils up where it lands, meters.
    pub fn boil_m(&self) -> f32 {
        0.3 + 0.2 * self.flow_l_s.max(0.0).sqrt().min(6.0)
    }
}

/// One drain as the renderer takes it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NearOutfall {
    /// The drain's entity.
    pub entity: Entity,
    /// Where it lands (world, at the drain's height: the renderer finds the water below).
    pub at: DVec3,
    /// The way it pours, flat, unit length.
    pub out: Vec2,
    pub outfall: WaterOutfall,
    /// Its mouth (world, [`OutfallMouth`]), where it pours from.
    pub mouth: Option<DVec3>,
}

/// The drains nearest the camera this frame, nearest first, at most [`MAX_OUTFALLS`].
#[derive(Resource, Debug, Clone, Default)]
pub struct Outfalls {
    pub near: Vec<NearOutfall>,
    /// The streams pouring from those with a mouth over the water, as falls for the renderer
    /// to draw with the rest ([`Falls::waste`]): a new `Arc` only when they change.
    pub falls: Arc<Falls>,
}

/// Turbulence of the water leaving a drain's mouth (see [`Lip::turbulence`]): a rough,
/// half-full pipe, not a smooth brink; it frays and whitens within a hand's fall.
const POUR_TURBULENCE: f32 = 0.12;
/// Angle below level a drain pours at, radians (its pipe runs down to the mouth).
const POUR_LAUNCH: f32 = 0.12;
/// Least water drawn over a stream's width, m²/s: a small house drain's few liters a second
/// over its few centimeters fall as a rope of water, not a see-through thread.
const POUR_LEAST_Q: f32 = 0.08;

/// The stream pouring out of `o` from `mouth` (world) along `out` down to the water at
/// height `level`: its lip and its path down ([`FALL_POINTS`] stretches). None when the
/// mouth is under the water or only a few centimeters over it (it wells up, not pours).
pub fn pour_of(
    o: &WaterOutfall,
    mouth: DVec3,
    out: Vec2,
    level: f64,
) -> Option<(Lip, Vec<FallPoint>)> {
    let drop = (mouth.y - level) as f32;
    if drop < 0.04 || o.flow_l_s <= 0.0 {
        return None;
    }
    let flow = o.flow_l_s * 1e-3;
    // Out of a pipe running part full: about a meter a second, a little more for more water
    // (Manning's velocity goes with the depth to the 2/3); as wide as the stream in its bore.
    let speed = (0.7 * (o.flow_l_s / 2.0).powf(0.3)).clamp(0.5, 2.0);
    let width = (0.05 + 0.025 * o.flow_l_s.sqrt()).clamp(0.06, 0.25);
    let lip = Lip {
        top: mouth,
        dir: out,
        speed,
        q: (flow / width).max(POUR_LEAST_Q),
        drop,
        width,
        launch: POUR_LAUNCH,
        turbulence: POUR_TURBULENCE,
    };
    // Free fall from the mouth to the water.
    const G: f32 = 9.81;
    let v0 = lip.launch_velocity();
    let t_end = (v0.y + (v0.y * v0.y + 2.0 * G * drop).sqrt()) / G;
    let path = (0..=FALL_POINTS)
        .map(|k| {
            let t = t_end * k as f32 / FALL_POINTS as f32;
            let p = Vec3::new(v0.x * t, v0.y * t - 0.5 * G * t * t, v0.z * t);
            let mut pos = mouth + p.as_dvec3();
            if k == FALL_POINTS {
                pos.y = level;
            }
            FallPoint {
                pos,
                vel: Vec3::new(v0.x, v0.y - G * t, v0.z),
                t,
                rock: Vec3::ZERO,
            }
        })
        .collect();
    Some((lip, path))
}

/// The surface height of the water under `p` (world): the highest visible body whose extent
/// holds it and whose surface is below `under`.
fn water_under<'a>(
    p: DVec3,
    under: f64,
    bodies: impl Iterator<Item = (&'a WaterBody, &'a GlobalTransform)>,
) -> Option<f64> {
    bodies
        .filter(|(b, _)| b.visible)
        .filter_map(|(b, g)| {
            let c = g.translation();
            let l = g.rotation().inverse() * (p - c).as_vec3();
            let local = Vec2::new(l.x, l.z);
            (b.extent.contains_local(local) && c.y < under).then_some(c.y)
        })
        .max_by(f64::total_cmp)
}

/// How many times its dry-weather flow a drain lets out in `rain_mm_h` of rain: a town's drains
/// carry what its roofs and streets shed (an old town's sewers are combined: in a downpour they
/// run brim full and overflow into the nearest water). Up to [`RAIN_SWELL_MAX`] times by
/// [`RAIN_SWELL_FULL_MM_H`], in quarter steps (a pour is built again when it changes).
pub fn rain_swell(rain_mm_h: f32) -> f32 {
    let k = (rain_mm_h.max(0.0) / RAIN_SWELL_FULL_MM_H).min(1.0);
    let swell = 1.0 + (RAIN_SWELL_MAX - 1.0) * k.sqrt();
    (swell * 4.0).round() / 4.0
}

/// How often a pouring drain is told to audio, s (`engine_world::WaterPour`).
const POUR_HEARD_S: f32 = 0.4;

/// Rain at which a drain runs [`RAIN_SWELL_MAX`] times its dry flow, mm/h (heavy rain).
pub const RAIN_SWELL_FULL_MM_H: f32 = 10.0;
/// The most a drain swells in rain, times its dry flow.
pub const RAIN_SWELL_MAX: f32 = 3.0;

/// Gathers the nearest drains round the camera into [`Outfalls`].
#[allow(clippy::too_many_arguments)]
pub fn outfall_system(
    cameras: Query<
        &GlobalTransform,
        (
            With<engine_render::Camera>,
            Without<engine_render::ExtraView>,
        ),
    >,
    drains: Query<(
        Entity,
        &WaterOutfall,
        &GlobalTransform,
        Option<&OutfallMouth>,
    )>,
    bodies: Query<(&WaterBody, &GlobalTransform)>,
    weather: Option<Res<engine_world::WeatherState>>,
    time: Res<Time>,
    mut pours: MessageWriter<engine_world::WaterPour>,
    mut since_heard: Local<f32>,
    mut outfalls: ResMut<Outfalls>,
) {
    outfalls.near.clear();
    // `ENGINE_WATER_NO_OUTFALLS=1`: no stains (for before-and-after pictures);
    // `ENGINE_WATER_NO_POURS=1`: stains, but no streams pouring.
    static OFF: std::sync::OnceLock<(bool, bool)> = std::sync::OnceLock::new();
    let (off, no_pours) = *OFF.get_or_init(|| {
        let on = |k: &str| std::env::var(k).is_ok_and(|v| v == "1");
        (on("ENGINE_WATER_NO_OUTFALLS"), on("ENGINE_WATER_NO_POURS"))
    });
    if !off && let Some(eye) = cameras.iter().next().map(|g| g.translation()) {
        outfalls.near = nearest(eye, drains.iter());
    }
    // In rain the town's drains carry its roofs' and streets' water too.
    let rain = weather
        .filter(|w| w.is_raining())
        .map_or(0.0, |w| w.precipitation_mm_h);
    // (`ENGINE_WATER_DRY_DRAINS=1`: as they run in dry weather, for before pictures.)
    static DRY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let dry = *DRY.get_or_init(|| std::env::var("ENGINE_WATER_DRY_DRAINS").is_ok_and(|v| v == "1"));
    let swell = if dry { 1.0 } else { rain_swell(rain) };
    for n in &mut outfalls.near {
        n.outfall.flow_l_s *= swell;
    }
    // What each pour sounds like is audio's (`engine_world::WaterPour`, one held sound per
    // drain): told a few times a second while it pours.
    *since_heard += time.delta_secs();
    let heard = *since_heard >= POUR_HEARD_S;
    if heard {
        *since_heard = 0.0;
    }
    let mut falls = Falls::default();
    for n in outfalls.near.iter().filter(|_| !no_pours) {
        let Some(mouth) = n.mouth else { continue };
        let Some(level) = water_under(n.at, mouth.y, bodies.iter()) else {
            continue;
        };
        let Some((lip, path)) = pour_of(&n.outfall, mouth, n.out, level) else {
            continue;
        };
        let waste = 1.0 + n.outfall.waste.index() as f32;
        if heard && let Some(foot) = path.last() {
            pours.write(engine_world::WaterPour {
                position: foot.pos,
                flow_l_s: n.outfall.flow_l_s,
                drop_m: lip.drop,
                source: Some(n.entity),
            });
        }
        falls.lips.push(lip);
        falls.paths.push(path);
        falls.sides.push([false, false]);
        falls.waste.push(waste);
    }
    // The renderer builds its strips again whenever this changes (it keys on the `Arc`).
    if falls.lips != outfalls.falls.lips || falls.waste != outfalls.falls.waste {
        for (lip, waste) in falls.lips.iter().zip(&falls.waste) {
            tracing::debug!(
                "drain pouring at {:.1} {:.2} {:.1} toward {:.2} {:.2}: waste {waste}, \
                 falls {:.2} m",
                lip.top.x,
                lip.top.y,
                lip.top.z,
                lip.dir.x,
                lip.dir.y,
                lip.drop
            );
        }
        outfalls.falls = Arc::new(falls);
    }
}

/// The drains nearest `eye` (on the flat), nearest first, at most [`MAX_OUTFALLS`].
pub fn nearest<'a>(
    eye: DVec3,
    drains: impl Iterator<
        Item = (
            Entity,
            &'a WaterOutfall,
            &'a GlobalTransform,
            Option<&'a OutfallMouth>,
        ),
    >,
) -> Vec<NearOutfall> {
    let mut near: Vec<(f64, NearOutfall)> = drains
        .filter(|(_, o, ..)| o.flow_l_s > 0.0)
        .filter_map(|(entity, o, g, mouth)| {
            let dir = g.rotation() * Vec3::Z;
            let out = Vec2::new(dir.x, dir.z).try_normalize().unwrap_or(Vec2::X);
            let at =
                g.translation() + DVec3::new(out.x as f64, 0.0, out.y as f64) * o.reach_m as f64;
            let d = (at.x - eye.x).hypot(at.z - eye.z);
            (d < OUTFALL_REACH_M + o.plume_m() as f64).then_some((
                d,
                NearOutfall {
                    entity,
                    at,
                    out,
                    outfall: *o,
                    mouth: mouth.map(|m| g.translation() + (g.rotation() * m.0).as_dvec3()),
                },
            ))
        })
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.into_iter()
        .take(MAX_OUTFALLS)
        .map(|(_, n)| n)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::math::Quat;

    #[test]
    fn a_drain_over_the_water_pours_down_to_it() {
        let mouth = DVec3::new(10.0, 1.3, -4.0);
        let small = WaterOutfall::new(Waste::Sewage, 2.0);
        let big = WaterOutfall::new(Waste::Tannery, 14.0);
        let (lip, path) = pour_of(&small, mouth, Vec2::X, 1.0).expect("pours");
        assert_eq!(path.len(), FALL_POINTS + 1);
        assert_eq!(path[0].pos, mouth);
        let foot = path.last().unwrap();
        // Down to the water, out the way it faces, a hand's breadth or so.
        assert!((foot.pos.y - 1.0).abs() < 1e-9);
        let out = foot.pos.x - mouth.x;
        assert!(out > 0.05 && out < 0.5, "lands {out} m out");
        assert!(foot.pos.z == mouth.z);
        assert!(path.windows(2).all(|w| w[1].pos.y <= w[0].pos.y));
        assert!((lip.drop - 0.3).abs() < 1e-4);
        // More water: a wider, faster stream.
        let (big_lip, _) = pour_of(&big, mouth, Vec2::X, 1.0).unwrap();
        assert!(big_lip.width > lip.width && big_lip.speed > lip.speed);
        // Under the water, or only just over it, it wells up: no stream.
        assert!(pour_of(&small, mouth, Vec2::X, 1.29).is_none());
        assert!(pour_of(&small, mouth, Vec2::X, 1.5).is_none());
    }

    #[test]
    fn drains_run_fuller_in_rain() {
        assert_eq!(rain_swell(0.0), 1.0);
        assert!(rain_swell(2.0) > 1.5 && rain_swell(2.0) < rain_swell(5.0));
        assert_eq!(rain_swell(50.0), RAIN_SWELL_MAX);
    }

    #[test]
    fn a_bigger_drain_stains_further() {
        let small = WaterOutfall::new(Waste::Sewage, 1.0);
        let big = WaterOutfall::new(Waste::Sewage, 20.0);
        assert!(big.plume_m() > small.plume_m() * 3.0);
        assert!(big.boil_m() > small.boil_m());
        assert!((WaterOutfall::new(Waste::Sewage, 2.0).plume_m() - 14.0).abs() < 1e-4);
    }

    #[test]
    fn each_waste_has_its_own_colour() {
        // What the water sends back per band, roughly: scattered colour over absorption.
        let tint = |w: Waste| {
            let o = w.optics();
            [0, 1, 2].map(|i| o.scatter_color[i] * o.scattering / (o.absorption[i] + o.scattering))
        };
        let [r, g, b] = tint(Waste::Indigo);
        assert!(b > r && b > g, "indigo is blue");
        let [r, g, b] = tint(Waste::Madder);
        assert!(r > g * 2.0 && r > b * 2.0, "madder is red");
        let [r, g, b] = tint(Waste::Tannery);
        assert!(r > g && g > b, "tannery is rusty brown");
        let lime = tint(Waste::Lime);
        let sewage = tint(Waste::Sewage);
        assert!(lime[1] > sewage[1], "lime is paler than sewage");
        for (i, w) in Waste::ALL.iter().enumerate() {
            assert_eq!(w.index(), i);
        }
    }

    #[test]
    fn the_nearest_drains_are_taken_pouring_the_way_they_face() {
        let drains: Vec<(WaterOutfall, GlobalTransform)> = (0..MAX_OUTFALLS + 4)
            .rev()
            .map(|i| {
                // Each turned a quarter about y: its +Z then points along +X.
                let t = Transform::from_translation(DVec3::new(i as f64 * 10.0, 1.0, 0.0))
                    .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
                (
                    WaterOutfall::new(Waste::Tannery, 3.0),
                    GlobalTransform::from(t),
                )
            })
            .collect();
        let near = nearest(
            DVec3::new(0.0, 30.0, 0.0),
            drains
                .iter()
                .map(|(o, g)| (Entity::PLACEHOLDER, o, g, None)),
        );
        assert_eq!(near.len(), MAX_OUTFALLS);
        assert!(near[0].at.x < near[1].at.x, "nearest first");
        assert!(
            (near[0].out.x - 1.0).abs() < 1e-4,
            "pours along its +Z: {:?}",
            near[0].out
        );
        assert!(
            (near[0].at.x - 0.6).abs() < 1e-4,
            "lands reach_m out: {}",
            near[0].at
        );
        let far = (
            WaterOutfall::default(),
            GlobalTransform::from(Transform::from_translation(DVec3::new(5000.0, 0.0, 0.0))),
        );
        assert!(
            nearest(
                DVec3::ZERO,
                std::iter::once((Entity::PLACEHOLDER, &far.0, &far.1, None))
            )
            .is_empty()
        );
    }
}
