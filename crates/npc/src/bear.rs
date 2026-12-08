//! A brown bear's day out of its den: where it lies up, how it feeds, how it marks its trees,
//! and how it slips away from people.
//!
//! - Through the summer a bear rests by day, from about 08:30 to 17:30, and for a while in
//!   the middle of the night, from about 00:30 to 03:00; it is out at dusk, in the night and in
//!   the early morning (Moe et al. 2007, Can. J. Zool. 85; Sweden). It lies up by day in
//!   thicker cover than at night, in tall conifers and forested bog (Ordiz et al. 2011,
//!   Oecologia 166).
//! - Feeding, it moves slowly and on and on, 25 to 300 m in half an hour (Hertel et al. 2016,
//!   Oecologia 182). In spring and summer it tears open ant hills and breaks up stumps and logs
//!   for the ants in them; from August it feeds on berries (Stenset et al. 2016, Wildl. Biol.
//!   22; Swenson et al. 1999, Can. J. Zool. 77).
//! - Grown males mark trees, most in the mating season (mid-May to mid-July, the height in
//!   June). He comes up to the tree with a stiff gait, stepping in the hollows of old footprints
//!   (Sergiel et al. 2017, Sci. Rep. 7; Revilla et al. 2021, PeerJ 9), sniffs the tree (a mean
//!   9 s, 1 to 40 s), then stands up on his hind legs and rubs his back on the trunk (back only
//!   in 97 of 115 rubs; a mean 12 s, 1 to 150 s). Females hardly rub (Tattoni et al. 2021,
//!   Ursus 32).
//! - A person walking toward a bear is mostly never seen: four in five bears leave first, a
//!   resting one when the person is 69 ± 47 m off, an active one at 115 ± 94 m, and goes some
//!   way off to new thick cover, staying up for about 24 minutes (Moen et al. 2012, PLoS ONE 7:
//!   169 approaches, no aggression).

use engine_core::prelude::DVec3;

/// Lying up: through the day, and a while in the middle of the night.
pub fn lies_up(hour: f32) -> bool {
    let h = hour.rem_euclid(24.0);
    (8.5..17.5).contains(&h) || (0.5..3.0).contains(&h)
}

/// How near (m) a person may come before it leaves, resting or up: a mean and a spread.
pub const LEAVE_RESTING_M: (f32, f32) = (69.0, 47.0);
pub const LEAVE_ACTIVE_M: (f32, f32) = (115.0, 94.0);
/// The share of bears that leave rather than let the person by.
pub const LEAVES: f32 = 0.8;
/// How far (m) it goes off, and how long (s) it stays up after.
pub const LEAVE_GO_M: f64 = 320.0;
pub const UP_AFTER_S: f64 = 24.0 * 60.0;

/// How near (m) a person may come before this bear leaves, from its own dice (`u` three
/// draws 0..1): the studies' mean and spread, held to a sensible range.
pub fn leave_m(resting: bool, u: [f32; 3]) -> f32 {
    let (mean, sd) = if resting {
        LEAVE_RESTING_M
    } else {
        LEAVE_ACTIVE_M
    };
    // Near enough a normal draw: three dice summed.
    let z = (u[0] + u[1] + u[2] - 1.5) * 2.0;
    (mean + sd * z).clamp(18.0, 300.0)
}

/// What it feeds on in a month: ants and the like (spring, summer), berries (late summer,
/// autumn).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Food {
    Ants,
    Berries,
}
pub fn food(day_of_year: f32) -> Food {
    if (213.0..300.0).contains(&day_of_year.rem_euclid(365.0)) {
        Food::Berries
    } else {
        Food::Ants
    }
}
/// Feeding: the next spot this far (m) on, it stays there this long (s); at ants, a stump or
/// log this near (m) is torn open.
pub fn forage_step(food: Food) -> ((f64, f64), (f64, f64)) {
    match food {
        Food::Ants => ((10.0, 32.0), (60.0, 220.0)),
        Food::Berries => ((5.0, 16.0), (40.0, 140.0)),
    }
}
pub const STUMP_M: f64 = 8.0;

/// The mating season's days (mid-May to mid-July), when grown males mark most.
pub const MATING_DAYS: (f32, f32) = (135.0, 196.0);
/// The chance a bear goes to mark its tree on a night (a grown male in the mating season, at
/// other times; a female).
pub const MARK_MATING: f32 = 0.85;
pub const MARK_OTHER: f32 = 0.3;
pub const MARK_FEMALE: f32 = 0.04;
pub fn mark_chance(male: bool, day_of_year: f32) -> f32 {
    let d = day_of_year.rem_euclid(365.0);
    if !male {
        MARK_FEMALE
    } else if (MATING_DAYS.0..MATING_DAYS.1).contains(&d) {
        MARK_MATING
    } else {
        MARK_OTHER
    }
}
/// It picks its marking tree this far (m) round where it lives; steps stiffly the last stretch
/// (m) up to it; stands with its back this far (m) from the trunk's middle (beyond the bark).
pub const TREE_REACH_M: f64 = 80.0;
pub const STEP_M: f64 = 7.0;
pub const RUB_BACK_M: f64 = 0.7;
/// A stiff, stepping walk: a share of its walk.
pub const STEP_PACE: f32 = 0.45;

/// How long (s) it sniffs the tree, and rubs, from a die `u` each pair: the studies' means
/// (9 s, 12 s), long-tailed (1..40 s, 1..150 s).
pub fn sniff_s(u: [f32; 3]) -> f64 {
    long_tail(9.0, 0.8, (1.0, 40.0), u)
}
pub fn rub_s(u: [f32; 3]) -> f64 {
    long_tail(12.0, 1.0, (1.0, 150.0), u)
}
fn long_tail(mean: f64, s: f64, (lo, hi): (f64, f64), u: [f32; 3]) -> f64 {
    let z = ((u[0] + u[1] + u[2]) as f64 - 1.5) * 2.0;
    let mu = mean.ln() - s * s / 2.0;
    (mu + s * z).exp().clamp(lo, hi)
}

/// Where a bear is with marking its tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkStage {
    /// On its way to the start of the stepping trail.
    Going,
    /// Stepping stiffly up the trail to the tree.
    Step,
    /// Its nose to the bark.
    Sniff,
    /// Up on its hind legs, its back to the trunk.
    Rub,
}

/// A bear's own life out of the den.
#[derive(Debug, Clone, Copy, Default)]
pub struct BearLife {
    /// Its marking tree (middle, radius), and the night it last went to it.
    pub tree: Option<(DVec3, f64)>,
    pub went: Option<i64>,
    /// Marking: its stage, until when, and where the stepping trail starts.
    pub mark: Option<(MarkStage, f64, DVec3)>,
    /// Where it is feeding, until when; whether a stump there.
    pub feed: Option<(DVec3, f64, Option<DVec3>)>,
    /// Left from a person: where it is going, and until when it stays up.
    pub left: Option<(DVec3, f64)>,
    /// The person it left from (so it doesn't leave twice from the same walker).
    pub from: Option<engine_core::ecs::entity::Entity>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn out_at_dusk_and_by_night_and_lying_up_by_day() {
        assert!(lies_up(12.0) && lies_up(1.5));
        assert!(!lies_up(5.0) && !lies_up(20.0) && !lies_up(23.0));
    }

    #[test]
    fn it_leaves_from_further_when_up() {
        let mid = [0.5, 0.5, 0.5];
        assert_eq!(leave_m(true, mid), 69.0);
        assert_eq!(leave_m(false, mid), 115.0);
        assert!(leave_m(true, [0.0; 3]) >= 18.0);
        assert!(rub_s([0.5; 3]) < 12.0 && rub_s([1.0; 3]) > 60.0);
        assert!(mark_chance(true, 160.0) > mark_chance(true, 250.0));
        assert!(mark_chance(false, 160.0) < 0.1);
    }
}
