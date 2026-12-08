//! Mothers and young. Each young animal keeps to its own mother, not just its herd:
//!
//! - Hiders: a fawn lies out alone, pressed flat in the grass some tens of meters from where
//!   its mother grazes (a median 53 m, Baur et al. 2024, Mov. Ecol. 12, on GPS-collared roe
//!   deer does and fawns; about 40 m, Espmark 1969), and keeps still however close something
//!   comes, until it is all but trodden on (the hiding reflex of its first weeks: Linnell et
//!   al. 1995, Wildl. Biol. 1). Its mother comes back to it, most at dawn and dusk (Baur et
//!   al. 2024) and now and then through the day, keeping away from it between times; it gets
//!   up to meet her, suckles at her side and follows her a while, then lies out again
//!   somewhere new.
//! - Followers: a lamb, a foal or a piglet keeps at its mother's side. Left behind it calls,
//!   its mother calls back and goes to it, and they find each other, in sheep by voice
//!   (Alexander 1977, Appl. Anim. Ethol. 3; Nowak 1990, Dev. Psychobiol. 23).
//! - Lambs play: toward evening the lambs of a flock race off together and back to their
//!   mothers (lamb play; Sachs & Harris 1978, Anim. Behav. 26).

use engine_core::prelude::DVec3;

use crate::wildlife::{DayPart, Species};

/// Do its young keep to their own mother? (Wolves and the rest keep with the pack.)
pub fn bonds(species: Species) -> bool {
    matches!(
        species,
        Species::Deer | Species::Sheep | Species::Horse | Species::Boar
    )
}

/// Do its young lie out hidden between their mother's visits (rather than follow her)?
pub fn hides(species: Species) -> bool {
    species == Species::Deer
}

/// How close (m) a follower keeps to its mother.
pub fn follow_m(species: Species) -> f32 {
    match species {
        Species::Horse => 6.0,
        Species::Boar => 4.0,
        _ => 4.5,
    }
}

/// Further than this (m) behind, it trots to catch up; further still, it calls.
pub const TROT_M: f32 = 10.0;
pub const CALL_M: f32 = 14.0;
/// It calls again every this-to-that seconds while lost; a mother hears it this far (m).
pub const CALL_EVERY_S: (f64, f64) = (2.5, 5.0);
pub const HEAR_M: f32 = 90.0;
/// A fawn lies out this far (m) from its mother.
pub const BED_M: (f64, f64) = (40.0, 75.0);
/// Between her visits its mother keeps this far (m) from where it lies.
pub const KEEP_OFF_M: f32 = 30.0;
/// Its mother comes to it every this long (s), and stays with it this long; it gets up when
/// she is this close (m).
pub const VISIT_EVERY_S: f64 = 300.0;
pub const VISIT_S: f64 = 80.0;
pub const MEET_M: f32 = 9.0;
/// A fawn lying out bolts only when something is this close (m).
pub const FLUSH_M: f32 = 1.8;
/// Lambs race this far (m) out from their mothers, this often (s, each), this fast (a share
/// of a run), for at most this long (s); a lamb this close (m) to one setting off goes too.
pub const RACE_M: (f64, f64) = (14.0, 24.0);
pub const RACE_EVERY_S: f32 = 120.0;
pub const RACE_PACE: f32 = 1.0;
pub const RACE_S: f64 = 16.0;
pub const RACE_JOIN_M: f64 = 12.0;

/// A hider's time with its mother: dawn and dusk, and its mother's visits through the day
/// (`phase` staggers them from one fawn to the next).
pub fn contact(day: Option<DayPart>, now: f64, phase: f64) -> bool {
    matches!(day, Some(DayPart::Dawn | DayPart::Dusk))
        || (now + phase).rem_euclid(VISIT_EVERY_S) < VISIT_S
}

/// The young's own call.
pub fn call(species: Species) -> &'static str {
    match species {
        Species::Horse => "whinny",
        Species::Boar => "squeal",
        _ => "bleat",
    }
}

/// Lambs race in the evening.
pub fn races(species: Species, day: Option<DayPart>) -> bool {
    species == Species::Sheep && matches!(day, Some(DayPart::Afternoon | DayPart::Dusk))
}

/// A point `r` out from `at` the way `a` (radians) points.
pub fn out(at: DVec3, a: f64, r: f64) -> DVec3 {
    at + DVec3::new(a.cos() * r, 0.0, a.sin() * r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fawn_is_with_its_mother_at_dawn_and_dusk_and_on_her_visits() {
        assert!(contact(Some(DayPart::Dusk), 100.0, 0.0));
        assert!(contact(Some(DayPart::Midday), 10.0, 0.0));
        assert!(!contact(Some(DayPart::Midday), 150.0, 0.0));
        assert!(contact(Some(DayPart::Midday), 150.0, 200.0));
    }
}
