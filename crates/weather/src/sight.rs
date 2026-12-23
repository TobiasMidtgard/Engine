//! What the weather hides, for the modules that ask without knowing the weather:
//! `engine_world`'s [`Obscurance`] gets a layer for the sea of fog (`"fog_sea"`) and one for
//! a sandstorm's dust (`"sandstorm"`), so an NPC loses sight of the player in either, and the
//! sound of a place can follow how thick the air is at the listener.
//!
//! Both are the weather as it is drawn, without the noise on it: a level sea, a wall with a
//! plain face. They are registered again whenever they change, in world coordinates.

use std::sync::Arc;

use engine_core::prelude::*;
use engine_world::{FocusPoints, Ground, Obscurance, ObscuranceQuery};

use crate::presets::{DUST_SCALE_HEIGHT_M, dust_extinction};
use crate::sea::{FogSea, column, profile};
use crate::sim::{DUST_HEAD_M, DustField, WeatherSim};

/// The layers' names in [`Obscurance`].
pub const FOG_SEA: &str = "fog_sea";
pub const SANDSTORM: &str = "sandstorm";

/// How far round the focus a dust front counts, m.
const DUST_REACH_M: f32 = 60_000.0;
/// Above this over the ground there is no dust, and a wall stands this high behind its face
/// (`DUST_CEILING_M` and `DUST_TOP_M` in dust.wgsl).
const DUST_CEILING_M: f32 = 1800.0;
const DUST_TOP_M: f32 = 1300.0;

/// The sea of fog as it lies: level, with the fog's own profile down through it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeaLayer {
    /// World height of its top, m.
    pub top_m: f32,
    /// Its depth under the top, m.
    pub depth_m: f32,
    /// What its thickest part hides, 1/m.
    pub extinction: f32,
}

impl SeaLayer {
    /// Depth under the top at world height `y`, in sea depths.
    fn under(&self, y: f64) -> f32 {
        (self.top_m as f64 - y) as f32 / self.depth_m
    }
}

impl ObscuranceQuery for SeaLayer {
    fn transmittance(&self, from: DVec3, to: DVec3) -> f32 {
        let length = from.distance(to) as f32;
        let (u0, u1) = (self.under(from.y), self.under(to.y));
        // Level: the same fog all the way. Else the profile summed between the two heights,
        // stretched along the slant.
        let fall = (u1 - u0).abs() * self.depth_m;
        let depth = if fall < 1e-3 {
            self.extinction * profile(0.5 * (u0 + u1)) * length
        } else {
            self.extinction * self.depth_m * (column(u1) - column(u0)).abs() * length / fall
        };
        (-depth).exp()
    }

    fn extinction(&self, p: DVec3) -> f32 {
        self.extinction * profile(self.under(p.y))
    }
}

/// A sandstorm's dust round a spot: the field the clouds are drawn from, and the ground it
/// lies on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DustLayer {
    /// The field as seen from here (world x, z), over ground at this world height.
    pub at: DVec2,
    pub ground_m: f64,
    pub field: DustField,
}

impl ObscuranceQuery for DustLayer {
    fn transmittance(&self, from: DVec3, to: DVec3) -> f32 {
        // No closed form across a wall's face: the dust summed at the middles of even steps,
        // a step no longer than the face is deep.
        let length = from.distance(to);
        let steps = ((length / 30.0).ceil() as usize).clamp(4, 96);
        let depth: f64 = (0..steps)
            .map(|i| {
                let t = (i as f64 + 0.5) / steps as f64;
                self.extinction(from.lerp(to, t)) as f64
            })
            .sum::<f64>()
            * length
            / steps as f64;
        (-depth).exp() as f32
    }

    fn extinction(&self, p: DVec3) -> f32 {
        let h = (p.y - self.ground_m).max(0.0) as f32;
        if h > DUST_CEILING_M {
            return 0.0;
        }
        let f = &self.field;
        let body = (-h / DUST_SCALE_HEIGHT_M).exp();
        let offset = DVec2::new(p.x, p.z) - self.at;
        let behind =
            -((offset.x * f.toward.x as f64 + offset.y * f.toward.y as f64) as f32 + f.ahead_m);
        let (before, after) = (dust_extinction(f.before), dust_extinction(f.behind));
        let arrived = smoothstep(0.0, f.rise_m.max(1.0), behind);
        if f.head <= 1.0 {
            // No wall: the dust comes or goes gently, or lies the same all round.
            return (before + (after - before) * arrived) * body;
        }
        let ahead = before * body;
        if behind <= 0.0 {
            return ahead;
        }
        // The wall climbs steeply from its foot and slopes back to its full height; its
        // dense head thins into the brown air behind.
        let head = 1.0 - smoothstep(0.4 * DUST_HEAD_M, DUST_HEAD_M, behind);
        let top = DUST_TOP_M * ((behind + 40.0) / 1500.0).clamp(0.0, 1.0).sqrt();
        let filled = (1.0 - smoothstep(top - 140.0, top, h)) * (0.45 + 0.55 * (-h / 500.0).exp());
        let through = body + (filled - body) * head;
        let wall = after * (1.0 + (f.head - 1.0) * head) * through;
        ahead + (wall - ahead) * arrived
    }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Update: keep the two layers as the weather has them (and take them away with it).
pub(crate) fn sight_system(
    sea: Res<FogSea>,
    sim: Res<WeatherSim>,
    focus: Res<FocusPoints>,
    ground: Option<Res<Ground>>,
    obscurance: Option<ResMut<Obscurance>>,
    mut was: Local<(Option<SeaLayer>, Option<DustLayer>)>,
) {
    let Some(mut obscurance) = obscurance else {
        return;
    };
    let sea_now = (sea.depth_m > 0.0 && sea.extinction > 0.0).then(|| SeaLayer {
        top_m: sea.top_m,
        depth_m: sea.depth_m,
        extinction: sea.extinction,
    });
    if sea_now != was.0 {
        // (Bypassing change detection when nothing changed: most frames have no fog.)
        match sea_now {
            Some(layer) => obscurance.set(FOG_SEA, Arc::new(layer)),
            None => {
                obscurance.remove(FOG_SEA);
            }
        }
        was.0 = sea_now;
    }

    let at = focus.primary();
    let here = DVec2::new(at.x, at.z);
    let dust_now = sim
        .dust_field(here, DUST_REACH_M)
        .filter(|f| f.before.max(f.behind) > 0.0)
        .map(|field| DustLayer {
            at: here,
            ground_m: ground
                .as_deref()
                .and_then(|g| g.height(at))
                .unwrap_or(at.y - 1.7),
            field,
        });
    if dust_now != was.1 {
        match dust_now {
            Some(layer) => obscurance.set(SANDSTORM, Arc::new(layer)),
            None => {
                obscurance.remove(SANDSTORM);
            }
        }
        was.1 = dust_now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_world::check_obscurance;

    #[test]
    fn the_sea_hides_what_is_in_it_and_nothing_above() {
        let sea = SeaLayer {
            top_m: 50.0,
            depth_m: 50.0,
            extinction: 3.912 / 120.0,
        };
        // Above the top: clear air.
        assert_eq!(sea.extinction(DVec3::new(0.0, 60.0, 0.0)), 0.0);
        let over = sea.transmittance(DVec3::new(0.0, 60.0, 0.0), DVec3::new(500.0, 80.0, 0.0));
        assert!((over - 1.0).abs() < 1e-6, "{over}");
        // In it, level: about two in a hundred left at the visibility.
        let level = sea.transmittance(DVec3::new(0.0, 35.0, 0.0), DVec3::new(120.0, 35.0, 0.0));
        assert!((level - 0.02).abs() < 0.005, "{level}");
        // From the rim down to the floor: most of it hidden, and the same both ways.
        let (rim, floor) = (DVec3::new(0.0, 80.0, 0.0), DVec3::new(90.0, 1.0, 40.0));
        let down = sea.transmittance(rim, floor);
        assert!(down < 0.2 && down > 0.0, "{down}");
        for (a, b) in [
            (rim, floor),
            (DVec3::new(0.0, 20.0, 0.0), DVec3::new(40.0, 20.0, 9.0)),
            (DVec3::new(0.0, -20.0, 0.0), DVec3::new(15.0, 70.0, 0.0)),
            (DVec3::new(3.0, 49.0, 0.0), DVec3::new(3.0, 41.0, 2.0)),
        ] {
            check_obscurance(&sea, a, b).unwrap();
        }
    }

    #[test]
    fn a_dust_wall_hides_most_behind_its_face() {
        let dust = DustLayer {
            at: DVec2::ZERO,
            ground_m: 10.0,
            // The face 400 m off toward -X, coming this way (+X).
            field: DustField {
                toward: Vec2::new(1.0, 0.0),
                ahead_m: 400.0,
                rise_m: 80.0,
                before: 0.0,
                behind: 1.0,
                head: 3.0,
            },
        };
        let eye = DVec3::new(0.0, 12.0, 0.0);
        // Clear where the player stands; thick in the head; thinner far behind it; none
        // high above.
        assert_eq!(dust.extinction(eye), 0.0);
        let head = dust.extinction(DVec3::new(-900.0, 12.0, 0.0));
        let tail = dust.extinction(DVec3::new(-6000.0, 12.0, 0.0));
        assert!(head > 2.0 * tail && tail > 0.0, "{head} {tail}");
        assert_eq!(dust.extinction(DVec3::new(-900.0, 2500.0, 0.0)), 0.0);
        // Up to the face nothing is hidden; a little way in, nearly all.
        let to_face = dust.transmittance(eye, DVec3::new(-390.0, 12.0, 0.0));
        assert!(to_face > 0.999, "{to_face}");
        let inside = dust.transmittance(eye, DVec3::new(-800.0, 12.0, 0.0));
        assert!(inside < 0.05, "{inside}");
        for (a, b) in [
            (eye, DVec3::new(-460.0, 30.0, 50.0)),
            (
                DVec3::new(-700.0, 12.0, 0.0),
                DVec3::new(-720.0, 40.0, 10.0),
            ),
        ] {
            check_obscurance(&dust, a, b).unwrap();
        }
    }
}
