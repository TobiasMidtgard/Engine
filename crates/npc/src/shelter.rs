//! Animals in the weather: grazing animals turn their rumps to a strong wind and driving rain,
//! and when it is rough the herd goes to the lee of a wall, a building or a wood and bunches
//! there (sheep lie down in it); in summer heat at midday they go into the shade and lie up.
//! Birds on the ground sit facing into the wind, and sit hunched in the rain.
//!
//! Following field studies: hill sheep seek the lee of walls and banks as wind and rain rise
//! together, more than for either alone (Alexander et al., Anim. Prod.; Pritchard et al. 2021,
//! Animal 15, on lambing ewes and microclimate); horses at pasture turn their hindquarters to
//! the wind and rain and use shelter most in wind with rain and cold (Snoeks et al. 2015, Acta
//! Vet. Scand. 57), and seek shade in summer heat (Holcomb et al. 2014, Appl. Anim. Behav. Sci.);
//! gulls and other birds sit facing into the wind, so it keeps their feathers flat.

use engine_core::prelude::*;
use engine_world::WeatherState;

use crate::world_model::TacticalWorld;

/// How rough the weather is for an animal out in it (0 calm .. 1 a storm): wind and rain,
/// worst together, and cold.
pub fn rough(w: &WeatherState) -> f32 {
    let wind = ((flat_len(w.wind) - 4.0) / 10.0).clamp(0.0, 1.0);
    let rain = (w.precipitation_mm_h / 6.0).clamp(0.0, 1.0);
    let cold = ((4.0 - w.temperature_c) / 12.0).clamp(0.0, 1.0);
    (wind * 0.6 + rain * 0.5 + cold * 0.3 + wind * rain * 0.6).min(1.0)
}

/// How hot it is for an animal in the sun (0 .. 1): a hot, sunny day, the sun well up.
pub fn heat(w: &WeatherState) -> f32 {
    let hot = ((w.temperature_c - 24.0) / 8.0).clamp(0.0, 1.0);
    let sun = ((w.sun_direction.y - 0.25) / 0.3).clamp(0.0, 1.0);
    let clear = ((0.8 - w.cloud_cover) / 0.4).clamp(0.0, 1.0);
    hot * sun * clear
}

/// Rough enough (0..1) that a herd goes to shelter; hot enough that it goes into the shade.
pub const SEEK_SHELTER: f32 = 0.5;
pub const SEEK_SHADE: f32 = 0.4;
/// Rough enough that sheep lie down in their shelter.
pub const LIE_IN_SHELTER: f32 = 0.7;
/// Wind (m/s) at which grazing animals stand with their rumps to it (less with rain).
pub const RUMP_TO_WIND: f32 = 6.0;
/// Wind (m/s) at which birds on the ground sit facing into it.
pub const FACE_WIND: f32 = 3.0;
/// Rain (mm/h) in which birds on the ground sit hunched.
pub const HUNCH_RAIN: f32 = 2.0;
/// A herd looks this far (m) for shelter or shade, and keeps a spot it found this long (s).
pub const SEEK_M: f32 = 90.0;
pub const KEEP_S: f64 = 40.0;
/// A herd in its shelter keeps within this of the spot (m).
pub const BUNCH_M: f32 = 3.5;

/// Which way the wind blows, flat (unit; zero when still).
pub fn downwind(w: &WeatherState) -> Vec3 {
    Vec3::new(w.wind.x, 0.0, w.wind.z).normalize_or_zero()
}

/// Does the wind and rain make an animal turn its rump to it?
pub fn turns_tail(w: &WeatherState) -> bool {
    let wind = flat_len(w.wind);
    wind >= RUMP_TO_WIND || (w.precipitation_mm_h >= 1.0 && wind >= RUMP_TO_WIND * 0.4)
}

fn flat_len(v: Vec3) -> f32 {
    Vec2::new(v.x, v.z).length()
}

/// In the lee at `p`: something solid stands between it and the wind, close by.
pub fn in_lee(world: &TacticalWorld, p: DVec3, downwind: Vec3) -> bool {
    let up = -downwind.as_dvec3();
    [0.6, 1.1].iter().all(|&h| {
        let from = p + DVec3::Y * h;
        world.raycast(from, from + up * 7.0).is_some()
    })
}

/// In the shade at `p`, and all round it for a herd to lie in.
pub fn in_shade(world: &TacticalWorld, p: DVec3, sun: Vec3) -> bool {
    let to_sun = sun.normalize_or_zero().as_dvec3() * 40.0;
    [(0.0, 0.0), (1.2, 0.0), (-1.2, 0.0), (0.0, 1.2), (0.0, -1.2)]
        .iter()
        .all(|&(dx, dz)| {
            let from = p + DVec3::new(dx, 1.0, dz);
            // (Against the wall that throws it, the patch runs into the wall: shade too.)
            world.blocked_at(from - DVec3::Y * 0.5, 0.05, 0.5, None)
                || world.raycast(from, from + to_sun).is_some()
        })
}

/// The nearest spot to `from` (within [`SEEK_M`]) where `ok` holds, behind something solid:
/// it looks out all round for walls, buildings and trees, and then along `away` (downwind for
/// a lee, away from the sun for shade) past each, standing a little clear of it.
pub fn find_spot(
    world: &TacticalWorld,
    from: DVec3,
    away: Vec3,
    ground_at: impl Fn(DVec3) -> f64,
    ok: impl Fn(DVec3) -> bool,
) -> Option<DVec3> {
    if ok(from) {
        return Some(from);
    }
    let away = Vec3::new(away.x, 0.0, away.z)
        .normalize_or_zero()
        .as_dvec3();
    let eye = from + DVec3::Y * 0.8;
    let mut best: Option<(f64, DVec3)> = None;
    for k in 0..LOOKS {
        let a = k as f64 / LOOKS as f64 * std::f64::consts::TAU;
        let dir = DVec3::new(a.cos(), 0.0, a.sin());
        let Some((d, _)) = world.raycast(eye, eye + dir * SEEK_M as f64) else {
            continue;
        };
        let hit = from + dir * d as f64;
        for step in BEHIND_M {
            let mut p = hit + away * step;
            p.y = ground_at(p);
            if world.blocked_at(p + DVec3::Y * 0.1, 0.6, 1.2, None) {
                continue;
            }
            if ok(p) {
                let cost = DVec2::new(p.x - from.x, p.z - from.z).length();
                if best.is_none_or(|b| cost < b.0) {
                    best = Some((cost, p));
                }
                break;
            }
        }
    }
    best.map(|b| b.1)
}

/// Directions it looks out in for something to shelter behind, and how far past what it
/// sees it tries for the spot (m).
const LOOKS: usize = 32;
const BEHIND_M: [f64; 7] = [2.0, 3.5, 5.5, 8.0, 11.0, 15.0, 20.0];
