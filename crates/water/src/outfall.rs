//! Drains pouring waste into the water: a stain that spreads from where each one lands and
//! drifts off downwind, the water boiling where it pours in.
//!
//! Put a [`WaterOutfall`] on the entity of a drain pipe, culvert or gutter spout: it pours
//! along the entity's +Z and lands [`WaterOutfall::reach_m`] out from it on the water below.
//! [`outfall_system`] gathers the nearest ones round the camera into [`Outfalls`] each frame
//! for the renderer, which colours the water toward what each lets out ([`Waste`]).
//!
//! The plume is a turbulent wake in still water: it widens about a sixth of a meter for
//! every meter it runs (a jet's spread, Fischer et al. 1979, "Mixing in Inland and Coastal
//! Waters"), thins as it widens, wanders, and breaks into patches that drift on with it;
//! in wind the surface water carries it off downwind.

use engine_core::math::{DVec3, Vec2, Vec3};
use engine_core::prelude::*;
use serde::{Deserialize, Serialize};

use crate::body::WaterOptics;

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
    /// Where it lands (world, at the drain's height: the renderer finds the water below).
    pub at: DVec3,
    /// The way it pours, flat, unit length.
    pub out: Vec2,
    pub outfall: WaterOutfall,
}

/// The drains nearest the camera this frame, nearest first, at most [`MAX_OUTFALLS`].
#[derive(Resource, Debug, Clone, Default)]
pub struct Outfalls {
    pub near: Vec<NearOutfall>,
}

/// Gathers the nearest drains round the camera into [`Outfalls`].
pub fn outfall_system(
    cameras: Query<
        &GlobalTransform,
        (
            With<engine_render::Camera>,
            Without<engine_render::ExtraView>,
        ),
    >,
    drains: Query<(&WaterOutfall, &GlobalTransform)>,
    mut outfalls: ResMut<Outfalls>,
) {
    outfalls.near.clear();
    // `ENGINE_WATER_NO_OUTFALLS=1`: no stains (for before-and-after pictures).
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *OFF.get_or_init(|| std::env::var("ENGINE_WATER_NO_OUTFALLS").is_ok_and(|v| v == "1")) {
        return;
    }
    if let Some(eye) = cameras.iter().next().map(|g| g.translation()) {
        outfalls.near = nearest(eye, drains.iter());
    }
}

/// The drains nearest `eye` (on the flat), nearest first, at most [`MAX_OUTFALLS`].
pub fn nearest<'a>(
    eye: DVec3,
    drains: impl Iterator<Item = (&'a WaterOutfall, &'a GlobalTransform)>,
) -> Vec<NearOutfall> {
    let mut near: Vec<(f64, NearOutfall)> = drains
        .filter(|(o, _)| o.flow_l_s > 0.0)
        .filter_map(|(o, g)| {
            let dir = g.rotation() * Vec3::Z;
            let out = Vec2::new(dir.x, dir.z).try_normalize().unwrap_or(Vec2::X);
            let at =
                g.translation() + DVec3::new(out.x as f64, 0.0, out.y as f64) * o.reach_m as f64;
            let d = (at.x - eye.x).hypot(at.z - eye.z);
            (d < OUTFALL_REACH_M + o.plume_m() as f64).then_some((
                d,
                NearOutfall {
                    at,
                    out,
                    outfall: *o,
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
            drains.iter().map(|(o, g)| (o, g)),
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
        assert!(nearest(DVec3::ZERO, std::iter::once((&far.0, &far.1))).is_empty());
    }
}
