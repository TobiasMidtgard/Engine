//! A wolf pack's life between hunts: it lies up by day and travels by night in single file,
//! along forest roads where it can; its breeding pair scent-mark as they go; the pack howls
//! together in the evening and answers another pack now and then; one cut off from the others
//! howls alone till it finds them, and greets the leader when it does.
//!
//! - Wolves are active some 45% of the day, most at dawn and dusk, in bouts of about 0.76 h
//!   between rests of about 1 h, least in the middle of the day (Theuerkauf et al. 2003,
//!   J. Mammal. 84; Białowieża). A pack travels 14 to 27 km a night (Ciucci et al. 1997,
//!   J. Zool. 243; Schmidt et al. 2008, J. Ethol. 26), trotting about 8.7 km/h (Mech 1994,
//!   J. Mammal. 75). In Scandinavia they travel gravel roads 3.5 times (by day) to 5.2 times (by
//!   night) as readily as off them, and faster on them (Zimmermann et al. 2014, Behav. Ecol.
//!   25). The breeding pair lead most of the time (Peterson et al. 2002, Can. J. Zool. 80).
//! - Only the breeders mark (Peterson et al. 2002): the female squats, the male sniffs and
//!   lifts his leg on the same spot, and scratches the ground after (Peters & Mech 1975, Am.
//!   Sci. 63). Raised-leg marks come about 3.4 a km on roads and trails and 1.7 a km in the bush
//!   (Peters & Mech 1975, Minnesota); about twice as often near the territory's edge (2.7
//!   against 1.3 a km there; 3.6 against 2.7 a km in Białowieża: Zub et al. 2003, Behaviour
//!   140).
//! - Spontaneous howling peaks from July to October and from 18:00 to midnight, and is rare
//!   from January to March; 43% of howls call separated pack mates, 18% follow a reunion.
//!   Packs answered 39% of howls played to them; a chorus lasts 34 to 40 s for one or two
//!   wolves and 67 to 95 s for five to seven (Nowak et al. 2007, J. Ethol. 25). They answer
//!   30 to 40 s after the call, and almost never go toward it (Harrington & Mech 1979,
//!   Behaviour 68).
//! - Meeting again, a wolf comes low to the leader, wagging, and licks up at its mouth (Mech
//!   1999, Can. J. Zool. 77; Schenkel 1967, Am. Zool. 7).

use engine_core::prelude::{DVec3, Entity, Vec3};

/// Its pace trotting (a share of its run; its walk is about 0.21).
pub const TROT: f32 = 0.34;
/// Bouts out at night: travelling, then resting (s, from .. to).
pub const TRAVEL_S: (f64, f64) = (1200.0, 3600.0);
pub const REST_S: (f64, f64) = (1500.0, 4500.0);
/// It makes for a road this near (m: it knows its territory's roads); heads on along one this
/// far (m) at a time.
pub const ROAD_REACH_M: f64 = 400.0;
pub const ROAD_LEG_M: f64 = 30.0;
/// Off roads, legs this long (m), within this far (m) of where it lives.
pub const LEG_M: f64 = 70.0;
pub const TERRITORY_M: f64 = 1200.0;
/// Single file: each this far (m) behind the one ahead.
pub const FILE_M: f64 = 4.0;

/// How far (m) between raised-leg marks, on a road or off it; near the territory's edge
/// (beyond this share of its reach) twice as often.
pub const MARK_ROAD_M: f64 = 1000.0 / 3.4;
pub const MARK_BUSH_M: f64 = 1000.0 / 1.7;
pub const EDGE_SHARE: f64 = 0.7;
/// The marking: a sniff, the raised leg (her squat), a scratch (s).
pub const SNIFF_S: f64 = 2.5;
pub const LEG_S: f64 = 3.0;
pub const SCRATCH_S: f64 = 2.5;
/// The female squats when the male stops to mark within this far (m).
pub const PAIR_M: f64 = 14.0;

/// The evening chorus: the chance a pack howls on an evening, by month (July to October,
/// January to March, otherwise); the evening's hours.
pub fn chorus_chance(day_of_year: f32) -> f32 {
    let d = day_of_year.rem_euclid(365.0);
    if (182.0..304.0).contains(&d) {
        0.85
    } else if d < 90.0 {
        0.2
    } else {
        0.5
    }
}
pub const EVENING_H: (f32, f32) = (18.0, 24.0);
/// How long (s) a chorus lasts for a pack of `n`.
pub fn chorus_s(n: usize) -> f64 {
    25.0 + 10.0 * n.clamp(1, 7) as f64
}
/// Between one wolf's howls in a chorus (s, from .. to).
pub const HOWL_EVERY_S: (f64, f64) = (4.0, 7.5);
/// It hears another pack howl this far off (m), and answers this often (more with a kill or
/// in a big pack), this long after (s).
pub const HEAR_M: f64 = 2500.0;
pub const ANSWERS: f32 = 0.3;
pub const ANSWER_AFTER_S: (f64, f64) = (30.0, 40.0);
/// Its own pack joins a chorus within this far (m).
pub const JOIN_M: f64 = 450.0;

/// Cut off from the leader this far (m) this long (s), it howls alone every so often (s) as
/// it goes to find them; back within this far (m), it greets the leader for a while (s).
pub const APART_M: f64 = 200.0;
pub const APART_S: f64 = 45.0;
pub const LONE_HOWL_S: (f64, f64) = (15.0, 35.0);
pub const BACK_M: f64 = 10.0;
pub const GREET_S: (f64, f64) = (4.0, 9.0);
/// It comes up low to the leader's muzzle, this far (m) from its middle.
pub const MUZZLE_M: f64 = 1.1;
/// Of reunions, this many end in a chorus.
pub const REUNION_CHORUS: f32 = 0.18;

/// What the pack is about out at night.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bout {
    Travel,
    Rest,
}

/// Where a breeding wolf is with scent-marking a spot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkAct {
    /// Nose to the ground.
    Sniff,
    /// The male's raised leg (or the female's squat).
    Leg,
    Squat,
    /// Scratching the ground after.
    Scratch,
}

/// A wolf's own life in its pack, between hunts.
#[derive(Debug, Clone, Copy, Default)]
pub struct PackLife {
    /// A leader's bout, until when.
    pub bout: Option<(Bout, f64)>,
    /// A leader's heading on its travels.
    pub heading: Vec3,
    /// How far it has come since its last mark, and where it was last.
    pub since_mark: f64,
    pub last: Option<DVec3>,
    /// Marking: what, until when; and how many marks it has made.
    pub mark: Option<(MarkAct, f64)>,
    pub marks: u32,
    /// Howling in a chorus (until when), and its next howl; to howl this think, and when it
    /// last did (0: never); the evening it last thought about a chorus, and the hour it
    /// starts it that evening;
    /// an answer due to another pack (when), and until when it heard them.
    pub chorus: Option<f64>,
    pub next_howl: f64,
    pub howl_now: bool,
    pub howled: f64,
    pub evening: Option<i64>,
    pub chorus_h: Option<f32>,
    pub answer_at: Option<f64>,
    pub heard_until: f64,
    /// Cut off from the leader since; howling alone; greeting the leader (until when).
    pub apart_since: Option<f64>,
    pub lone: bool,
    pub greet: Option<(Entity, f64)>,
    /// When it set off to greet the leader (it gives up if it cannot get there).
    pub greet_from: f64,
    /// Lying up (to greet when it gets up).
    pub was_down: bool,
    /// A leader travelling: where it was, and when, to tell it is getting somewhere.
    pub progress: Option<(DVec3, f64)>,
}

impl PackLife {
    /// Low to the ground: greeting the leader, or squatting to mark.
    pub fn low(&self) -> bool {
        self.greet.is_some() || self.mark.is_some_and(|m| m.0 == MarkAct::Squat)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_howl_most_in_late_summer_and_longer_in_a_big_pack() {
        assert!(chorus_chance(220.0) > chorus_chance(40.0) * 3.0);
        assert!(chorus_s(2) >= 34.0 && chorus_s(2) <= 50.0);
        assert!(chorus_s(6) >= 67.0 && chorus_s(6) <= 95.0);
        const { assert!(MARK_ROAD_M < MARK_BUSH_M) };
    }
}
