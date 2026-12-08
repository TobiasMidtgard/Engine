//! Wild boar by day and by night.
//!
//! - Boar are out from about dusk until the morning, and lie up through the day: the inactive
//!   phase is some 58% of the time, one bout from the last hours of night through the day, and
//!   it ends within half an hour of sunset in 44% of cases (Fradin & Chamaillé-Jammes 2023,
//!   Ecol. Evol. 13; active 17:00 to 09:00: Erdtmann & Keuling 2020, PeerJ 8).
//! - They lie up in dense cover, and come back to the same resting place: half the sites were
//!   used more than once, and a sounder moves its bed on a quiet day only about one time in
//!   twelve (Fradin & Chamaillé-Jammes 2023).
//! - Through the night foraging alternates with comfort: around 20:00, and again from 23:00 to
//!   02:00, they wallow (only at ponds), and a wallow is mostly followed by rubbing on a tree
//!   (Erdtmann & Keuling 2020). Boar cannot sweat: the mud cools them and keeps off the flies
//!   (Meynhardt 1982; Briedermann 2009), so they wallow more when it is hot. After wallowing
//!   they scrape the mud off on trees, posts and poles (Texas A&M NRI 2021).

use engine_core::prelude::{DVec2, DVec3};

use crate::wildlife::DayPart;
use crate::world_model::{ObstacleShape, TacticalWorld};

/// Lying up: through the morning, the middle of the day and the afternoon.
pub fn lies_up(day: Option<DayPart>) -> bool {
    matches!(
        day,
        Some(DayPart::Morning | DayPart::Midday | DayPart::Afternoon)
    )
}

/// How far (m) from where it lives a sounder looks for its bed, on rings this far out.
/// It lies up deep in a wood: the canopy it counts is the thinnest within this far (m).
pub const DEEP_M: f64 = 35.0;
pub const LAIR_RINGS_M: [f64; 8] = [0.0, 25.0, 50.0, 75.0, 100.0, 125.0, 150.0, 175.0];
/// Spots looked at on each ring; then round the best of them, this far (m) out, closer each
/// time.
pub const LAIR_LOOKS: usize = 12;
pub const LAIR_REFINE_M: [f64; 4] = [16.0, 10.0, 6.0, 3.0];
/// The chance, each day, that it beds somewhere new rather than where it lay before.
pub const LAIR_MOVES: f32 = 0.08;
/// How snug a spot is (0 open .. 1 thick): the canopy over it, the trunks round it and the
/// tall growth it lies in, whichever is most.
pub fn snug(canopy: f32, trunks: f32, growth: f32) -> f32 {
    canopy.max(trunks).max(growth)
}
/// A spot this much snugger is worth going further for (per 100 m).
pub const SNUG_PER_100M: f32 = 0.08;

/// The night a time falls in (a day-of-year number: the evening's).
pub fn night_of(day_of_year: f32, hour: f32) -> i64 {
    day_of_year.floor() as i64 - i64::from(hour < 12.0)
}
/// The hours of a night's wallow.
pub fn wallow_hours(hour: f32) -> bool {
    !(2.0..20.0).contains(&hour)
}
/// The chance a sounder goes to wallow on a night, from how warm it is (°C) and how hot the
/// day's sun was on them (0..1, [`crate::shelter::heat`]).
pub fn wallow_chance(temperature_c: f32, heat: f32) -> f32 {
    (0.3 + 0.035 * (temperature_c - 8.0).clamp(0.0, 20.0) + 0.3 * heat).min(0.95)
}
/// How long (s, from .. to) it lies in the mud, and then rubs on a tree; a stroke along the
/// bark takes this long (s); it looks for a tree this far (m) round.
pub const WALLOW_S: (f64, f64) = (90.0, 300.0);
pub const RUB_S: (f64, f64) = (20.0, 55.0);
pub const STROKE_S: f64 = 0.9;
pub const RUB_REACH_M: f64 = 25.0;
/// The boar's flank this far (m) out from the bark.
pub const RUB_OFF_M: f64 = 0.42;
/// The sounder lies in the wallow this far (m) round the leader's spot.
pub const WALLOW_SPREAD_M: f64 = 2.2;

/// How thick a stand of trees `p` is in (0 open .. 1 deep in a wood: [`STAND_FULL`] trunks
/// within [`STAND_M`]).
pub fn stand_at(world: &TacticalWorld, p: DVec3, scratch: &mut Vec<u32>) -> f32 {
    world.obstacles_near(
        DVec2::new(p.x - STAND_M, p.z - STAND_M),
        DVec2::new(p.x + STAND_M, p.z + STAND_M),
        scratch,
    );
    let n = scratch
        .iter()
        .filter(|&&i| {
            let o = &world.obstacles[i as usize];
            trunk_radius(o).is_some()
                && DVec2::new(o.center.x - p.x, o.center.z - p.z).length() < STAND_M
        })
        .count();
    (n as f32 / STAND_FULL).min(1.0)
}
pub const STAND_M: f64 = 7.0;
pub const STAND_FULL: f32 = 14.0;

/// A tree trunk's radius (m), if the obstacle is one.
fn trunk_radius(o: &crate::world_model::Obstacle) -> Option<f64> {
    match o.shape {
        ObstacleShape::Cylinder {
            radius,
            half_height,
        } if radius < 1.0 && half_height > 1.5 => Some(radius as f64),
        ObstacleShape::Box { half } if half.x.max(half.z) < 0.8 && half.y > 1.5 && o.upright() => {
            Some(half.x.max(half.z) as f64)
        }
        _ => None,
    }
}

/// The nearest tree trunk to `p` within `reach` (m): its middle and its radius.
pub fn nearest_trunk(
    world: &TacticalWorld,
    p: DVec3,
    reach: f64,
    scratch: &mut Vec<u32>,
) -> Option<(DVec3, f64)> {
    world.obstacles_near(
        DVec2::new(p.x - reach, p.z - reach),
        DVec2::new(p.x + reach, p.z + reach),
        scratch,
    );
    scratch
        .iter()
        .filter_map(|&i| {
            let o = &world.obstacles[i as usize];
            let radius = trunk_radius(o)?;
            let d = DVec2::new(o.center.x - p.x, o.center.z - p.z).length();
            (d < reach).then_some((o.center, radius, d))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(c, r, _)| (c, r))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn out_by_night_and_lying_up_by_day() {
        assert!(lies_up(Some(DayPart::Morning)));
        assert!(lies_up(Some(DayPart::Afternoon)));
        assert!(!lies_up(Some(DayPart::Dusk)));
        assert!(!lies_up(Some(DayPart::Night)));
        assert!(!lies_up(None));
    }

    #[test]
    fn they_wallow_late_and_more_when_hot() {
        assert!(wallow_hours(21.0) && wallow_hours(1.0) && !wallow_hours(12.0));
        assert!(wallow_chance(26.0, 0.8) > wallow_chance(8.0, 0.0) + 0.4);
        assert_eq!(night_of(200.4, 23.0), night_of(201.1, 1.0));
    }
}
