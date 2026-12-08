//! The rut and band life: how grown animals of one kind deal with each other.
//!
//! - The red deer rut (mid-September to mid-November, at its height in early October): a stag
//!   holds his hinds together, going out round any that stray to turn her back, and hardly
//!   eats. He roars, in bouts, most from dusk through the night to dawn, faster when a rival
//!   roars back. A challenger comes up and the two roar at each other; if neither gives way
//!   they walk side by side a few meters apart, up and down, sizing each other up; if neither
//!   gives way then, they turn, lock antlers and shove, until one breaks off and is chased off.
//!   Most contests end before a fight (Clutton-Brock & Albon 1979, Behaviour 69; Clutton-Brock
//!   et al. 1979, Anim. Behav. 27: on Rum, a stag fights about five times in a rut).
//! - The wild boar rut (October into January, most conceptions December to March: Brogi et
//!   al. 2021, Animals 11; October to January: Maistrelli et al. 2022): grown males, alone the
//!   rest of the year, roam to find the sounders and join them, and the sows give way to the
//!   male that joins. He courts a sow nosing her head, flank and shoulders with a rhythmic
//!   grunting song. Two males with the same sounder strut shoulder to shoulder champing their
//!   jaws, then face each other and fight, shoving and slashing, until one gives way and
//!   leaves (MSD Veterinary Manual, Behavior of Swine, 2025). The rut costs a male a sixth of
//!   his weight (Brogi et al. 2021). How many boar contests end before a fight is not known;
//!   here they end as often as a stag's.
//! - A horse band: mares groom each other in pairs, standing shoulder to shoulder, each
//!   nibbling the other's withers, for a minute or two (a mean 85 s, 3 to 314 s, only ever two
//!   at once: Shimada & Suzuki 2020, Animals 10, 1564), each mostly with one preferred partner
//!   (Wolter et al. 2018, Animals 8, 191). When another band comes near, the stallion drives his
//!   own away from it, head low behind them ("snaking": Feh 2005, in The Domestic Horse).

use engine_core::prelude::{DVec3, Vec3};

use crate::wildlife::{DayPart, Species};

/// The rut's days of the year: from, its height, to (mid-September .. early October ..
/// mid-November).
pub const RUT_DAYS: (f32, f32, f32) = (255.0, 280.0, 320.0);

/// How hard the rut is on (0 out of season .. 1 at its height), for a red deer stag (not the
/// chamois or ibex, which rut in the winter, nor hinds or calves).
pub fn rut(species: Species, breed: Option<&str>, male: bool, young: bool, doy: f32) -> f32 {
    if !male || young {
        return 0.0;
    }
    let ((from, peak, to), d) = match species {
        Species::Deer if breed.is_none() => (RUT_DAYS, doy.rem_euclid(365.0)),
        // (The boar rut runs over the turn of the year: its days count on past 365.)
        Species::Boar => {
            let d = doy.rem_euclid(365.0);
            (BOAR_RUT_DAYS, if d < 100.0 { d + 365.0 } else { d })
        }
        _ => return 0.0,
    };
    if d <= from || d >= to {
        0.0
    } else if d < peak {
        (d - from) / (peak - from)
    } else {
        1.0 - 0.7 * (d - peak) / (to - peak)
    }
}

/// The boar rut's days: from (late October), its height (mid-December), to (early February,
/// counted on past the year's end).
pub const BOAR_RUT_DAYS: (f32, f32, f32) = (300.0, 345.0, 400.0);

/// How many times a minute a rutting stag roars, at the rut's height: most from dusk through
/// the night to dawn, less by day; faster still answering a rival (up to three a minute and
/// more, in bouts that can run an hour).
pub fn roars_per_min(rut: f32, day: Option<DayPart>, contest: bool) -> f32 {
    if rut <= 0.0 {
        return 0.0;
    }
    if contest {
        return 3.0;
    }
    let by_day = match day {
        Some(DayPart::Dusk | DayPart::Night | DayPart::Dawn) => 1.6,
        Some(DayPart::Morning | DayPart::Afternoon) => 0.5,
        _ => 0.3,
    };
    by_day * rut
}

/// A hind further than this (m) from the middle of the others, her stag goes out to turn her
/// back; he comes round this far (m) beyond her, and she gives way to him this close (m).
pub const HAREM_M: f64 = 16.0;
pub const HERD_BEYOND_M: f64 = 3.0;
pub const GIVE_WAY_M: f32 = 8.0;
/// A rival stag this close (m), not held by another contest, is taken on.
pub const RIVAL_M: f64 = 140.0;
/// The challenger comes up to this far (m) to roar at the other.
pub const ROAR_AT_M: f64 = 45.0;
/// How long (s) each stage lasts: roaring at each other, walking side by side (and how far
/// apart, m, how long each leg, m), and the fight.
pub const ROAR_S: (f64, f64) = (25.0, 60.0);
pub const WALK_S: (f64, f64) = (30.0, 90.0);
pub const WALK_GAP_M: f64 = 2.6;
pub const WALK_LEG_M: f64 = 16.0;
pub const CLASH_S: (f64, f64) = (12.0, 40.0);
/// Antler to antler, their middles this far (m) apart.
pub const CLASH_M: f64 = 2.2;
/// After roaring, the weaker breaks off if the other is this much the stronger (as
/// [`vigour`] weighs them); after walking, this much.
pub const YIELD_ROAR: f32 = 0.28;
pub const YIELD_WALK: f32 = 0.12;
/// The loser runs this far (m) off; the winner chases this long (s); a beaten stag keeps out
/// of contests this long (s).
pub const BEATEN_M: f64 = 70.0;
pub const CHASE_S: f64 = 6.0;
pub const BEATEN_S: f64 = 600.0;
/// A contest is given up after this long (s), whatever stage it reached.
pub const CONTEST_MAX_S: f64 = 300.0;

/// How a kind of animal goes about a contest: how far apart (m) they stand off (roaring, or
/// champing their jaws), for how long (s); how far apart (m) they walk or strut side by side,
/// how long each leg (m), for how long (s); how far apart their middles (m) when they fight,
/// for how long (s); how far (m) the loser runs; and its call while it stands off (or courts).
#[derive(Debug, Clone, Copy)]
pub struct RutWays {
    pub stand_off_m: f64,
    pub stand_off_s: (f64, f64),
    pub walk_gap_m: f64,
    pub walk_leg_m: f64,
    pub walk_s: (f64, f64),
    pub clash_m: f64,
    pub clash_s: (f64, f64),
    pub beaten_m: f64,
    /// A rival this near (m) is taken on.
    pub rival_m: f64,
}

/// A red deer stag's ways in a contest, or a boar's: two boar stand off close, strut
/// shoulder to shoulder, and fight head to head and shoulder to shoulder.
pub fn ways(species: Species) -> RutWays {
    match species {
        Species::Boar => RutWays {
            stand_off_m: 10.0,
            stand_off_s: (10.0, 30.0),
            walk_gap_m: 1.0,
            walk_leg_m: 8.0,
            walk_s: (20.0, 60.0),
            clash_m: 1.45,
            clash_s: (10.0, 40.0),
            beaten_m: 90.0,
            rival_m: 45.0,
        },
        _ => RutWays {
            stand_off_m: ROAR_AT_M,
            stand_off_s: ROAR_S,
            walk_gap_m: WALK_GAP_M,
            walk_leg_m: WALK_LEG_M,
            walk_s: WALK_S,
            clash_m: CLASH_M,
            clash_s: CLASH_S,
            beaten_m: BEATEN_M,
            rival_m: RIVAL_M,
        },
    }
}

/// A boar in the rut looks for a sounder this far (m) round, and grunts its courting song
/// every so often (s, from .. to) as it noses a sow; champing at a rival, every so often (s).
pub const SOUNDER_SEEK_M: f64 = 400.0;
pub const GRUNT_S: (f64, f64) = (1.5, 4.0);
pub const CHAMP_S: (f64, f64) = (1.0, 2.5);
/// It keeps this far (m) to one side of the sow it courts, its snout at her flank.
pub const NOSE_SIDE_M: f64 = 0.75;
/// He keeps to one sow this long (s, from .. to) before he goes on to another.
pub const COURT_S: (f64, f64) = (40.0, 140.0);

/// A stag's strength in a contest (0.4 .. 1.3): his own die `u`, his size.
pub fn vigour(u: f32, scale: f32) -> f32 {
    0.4 + 0.6 * u + 0.6 * (scale - 1.0)
}

/// A stage of two stags' contest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stage {
    /// The challenger coming up to roaring distance.
    #[default]
    Approach,
    /// Roaring at each other.
    Roar,
    /// Coming together to walk.
    Close,
    /// Walking side by side.
    Walk,
    /// Antlers locked, shoving.
    Clash,
    /// Over: the loser runs, the winner chases him off.
    Over,
}

/// Where each stag of a walk heads on leg `leg`: up and down a line `axis` through `mid`, the
/// challenger on one side and the other on the other.
pub fn walk_spot(mid: DVec3, axis: Vec3, leg: u32, lead: bool) -> DVec3 {
    walk_spot_by(&ways(Species::Deer), mid, axis, leg, lead)
}

/// [`walk_spot`], for a kind's own [`RutWays`].
pub fn walk_spot_by(w: &RutWays, mid: DVec3, axis: Vec3, leg: u32, lead: bool) -> DVec3 {
    let a = axis.as_dvec3();
    let n = DVec3::new(-a.z, 0.0, a.x);
    let end = if leg.is_multiple_of(2) { 0.5 } else { -0.5 } * w.walk_leg_m;
    let side = if lead { 0.5 } else { -0.5 } * w.walk_gap_m;
    mid + a * end + n * side
}

/// How long (s) one leg of a walk takes at a walk (`speed`, m/s).
pub fn leg_s(speed: f32) -> f64 {
    WALK_LEG_M / f64::from(speed.max(0.3))
}

/// Horses: how often (s, each) a mare goes to groom with her partner, at grass by day.
pub const GROOM_EVERY_S: f64 = 600.0;
/// A grooming bout: from .. to (s), most short (a mean of about 85 s).
pub const GROOM_S: (f64, f64) = (20.0, 220.0);
/// She goes to her partner when this close (m); they stand this far apart (m) side to side,
/// one a little ahead of the other.
pub const GROOM_REACH_M: f64 = 30.0;
pub const GROOM_SIDE_M: f64 = 1.05;
pub const GROOM_AHEAD_M: f64 = 0.35;
/// How far (rad) each turns its head and neck in to the other.
pub const GROOM_TURN: f32 = 0.45;

/// A bout's length (s), `u` in 0..1: most short, a few long.
pub fn groom_s(u: f32) -> f64 {
    GROOM_S.0 + (GROOM_S.1 - GROOM_S.0) * f64::from(u).powf(1.8)
}

/// Does this kind groom in pairs, and drive its band from another's stallion?
pub fn bands(species: Species) -> bool {
    species == Species::Horse
}

/// Another band's stallion this close (m) to his mares, a stallion drives them off from him,
/// from this far (m) behind them, at this pace (a share of a run); they move off from him
/// this close (m).
pub const RIVAL_BAND_M: f64 = 55.0;
pub const DRIVE_BEHIND_M: f64 = 4.0;
pub const DRIVE_PACE: f32 = 0.55;
pub const DRIVEN_M: f32 = 9.0;
/// The mares go this far (m) on from him each time.
pub const DRIVE_ON_M: f64 = 12.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rut_is_in_the_autumn_and_only_for_red_deer_stags() {
        assert_eq!(rut(Species::Deer, None, true, false, 172.0), 0.0);
        assert!(rut(Species::Deer, None, true, false, 280.0) > 0.99);
        assert!(rut(Species::Deer, None, true, false, 300.0) > 0.4);
        assert_eq!(rut(Species::Deer, None, false, false, 280.0), 0.0);
        assert_eq!(rut(Species::Deer, Some("ibex"), true, false, 280.0), 0.0);
        assert!(
            roars_per_min(1.0, Some(DayPart::Dusk), false)
                > roars_per_min(1.0, Some(DayPart::Midday), false) * 3.0
        );
    }

    #[test]
    fn the_boar_rut_runs_over_the_turn_of_the_year() {
        assert_eq!(rut(Species::Boar, None, true, false, 200.0), 0.0);
        assert!(rut(Species::Boar, None, true, false, 345.0) > 0.99);
        assert!(rut(Species::Boar, None, true, false, 10.0) > 0.3);
        assert_eq!(rut(Species::Boar, None, false, false, 345.0), 0.0);
        assert_eq!(rut(Species::Horse, None, true, false, 345.0), 0.0);
    }

    #[test]
    fn they_walk_on_either_side_of_the_line() {
        let a = walk_spot(DVec3::ZERO, Vec3::X, 0, true);
        let b = walk_spot(DVec3::ZERO, Vec3::X, 0, false);
        assert!((a.distance(b) - WALK_GAP_M).abs() < 1e-6);
        assert!(walk_spot(DVec3::ZERO, Vec3::X, 1, true).x < 0.0);
    }
}
