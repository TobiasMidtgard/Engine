//! Rabbits at the warren, and the fox that hunts them.
//!
//! - A warren: a handful of holes round where the rabbits live (a mean of four to twelve
//!   entrances: Palomares 2003, J. Zool. 259). They lie up below by day and come up to feed
//!   toward dusk, through the night and into the morning (above ground one to five hours a day,
//!   most at night: Wallage-Drees 1989, Z. Säugetierk. 54); a few come up by day.
//! - They feed close to the holes, and keep closer still alone; the further out, the more they
//!   look up (Villafuerte & Moreno 1997, Acta Theriol. 42; Dekker 2007, at 2 to 20 m out).
//! - One that sees danger thumps the ground with its hind feet and bolts for a hole, its white
//!   scut flashing (Black & Vanderwolf 1969; most run straight into a hole or a bush: Huang,
//!   Sparke & Caro 2025, Ecol. Evol. 15); those near it go down too. They stay below a while,
//!   then come up again, sitting up at the hole to look round before they feed.
//! - A fox stalks them belly-low, freezing whenever the one it is after lifts its head, and
//!   rushes the last few meters; most often the rabbit makes its hole.

use engine_core::prelude::DVec3;

use crate::wildlife::DayPart;

/// How many holes a warren has, and how far (m) from its middle they lie.
pub const HOLES: usize = 5;
pub const HOLES_M: (f64, f64) = (1.5, 5.0);

/// The holes of the warren round `home`.
pub fn holes(home: DVec3) -> [DVec3; HOLES] {
    let die = |k: u64| crate::vigilance::roll(home, 0.0, 70 + k) as f64;
    let a0 = die(0) * std::f64::consts::TAU;
    std::array::from_fn(|k| {
        let a = a0 + k as f64 * std::f64::consts::TAU / HOLES as f64 + (die(1 + k as u64) - 0.5);
        let r = HOLES_M.0 + (HOLES_M.1 - HOLES_M.0) * die(10 + k as u64);
        home + DVec3::new(a.cos() * r, 0.0, a.sin() * r)
    })
}

/// The hole nearest `at`, and how far (m, on the flat) it is.
pub fn nearest_hole(home: DVec3, at: DVec3) -> (DVec3, f64) {
    holes(home)
        .into_iter()
        .map(|h| (h, ((h.x - at.x).powi(2) + (h.z - at.z).powi(2)).sqrt()))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or((home, 0.0))
}

/// Is a rabbit up and about? Toward dusk, through the night and at dawn they all are; by day
/// only one now and then (`u`, its own die for the hour: about one in five).
pub fn out(day: Option<DayPart>, u: f32) -> bool {
    match day {
        Some(DayPart::Dusk | DayPart::Night | DayPart::Dawn) | None => true,
        Some(DayPart::Morning | DayPart::Afternoon) => u < 0.22,
        Some(DayPart::Midday) => u < 0.08,
    }
}

/// This close (m) to a hole, it can go down it.
pub const AT_HOLE_M: f64 = 1.0;
/// How far (m) from the nearest hole a rabbit feeds: in a group, and alone.
pub const FEED_M: f64 = 14.0;
pub const FEED_ALONE_M: f64 = 7.0;
/// It feeds a while in one spot, then hops on this far (m) to the next.
pub const HOP_M: (f64, f64) = (0.8, 2.5);
/// Rabbits this close (m) hear one thump and go down too.
pub const THUMP_M: f64 = 30.0;
/// Once down after a fright, it stays below this long (s, from .. to), then sits up at the hole
/// this long (s) before it feeds.
pub const BELOW_S: (f64, f64) = (50.0, 150.0);
pub const SIT_UP_S: (f64, f64) = (5.0, 14.0);
/// Down for the day: it looks out again this often (s).
pub const LIE_UP_S: (f64, f64) = (90.0, 240.0);
/// Its body down the hole is drawn this small.
pub const BELOW_SCALE: f32 = 0.01;

/// How much more often a rabbit looks up far out from its hole (0 at the hole .. 1 at
/// [`FAR_M`] and beyond).
pub const FAR_FROM_M: f64 = 2.0;
pub const FAR_M: f64 = 18.0;
pub fn far(d: f64) -> f32 {
    ((d - FAR_FROM_M) / (FAR_M - FAR_FROM_M)).clamp(0.0, 1.0) as f32
}

/// The fox: it goes after a rabbit it sees this close (m); creeps at this share of its walk;
/// rushes from this close (m), or this close if the rabbit bolts first; gives up a rush after
/// this long (s), or when the rabbit is this far (m) ahead; feeds this long (s) on what it caught.
pub const FOX_SEES_M: f64 = 55.0;
pub const CREEP: f32 = 0.45;
pub const RUSH_M: f64 = 9.0;
pub const RUSH_BOLTED_M: f64 = 16.0;
pub const RUSH_S: f64 = 6.0;
pub const LOST_M: f64 = 24.0;
pub const FOX_FEEDS_S: (f64, f64) = (60.0, 120.0);
/// It catches the rabbit this close (m).
pub const CATCH_M: f64 = 0.9;
/// It creeps no closer than this (m): nearer, even a rabbit with its head down would see it.
/// There it lies waiting for the rabbit to hop further out, at most this long (s).
pub const CLOSE_M: f64 = 5.0;
pub const WAIT_S: f64 = 40.0;
/// Belly-low and still or creeping, a fox is this much harder for a rabbit to make out.
pub const STALKING_SEEN: f32 = 0.4;
/// How it reckons the race: its own rush (m/s, and a moment to get going), against a rabbit's
/// start (s) and bolt (m/s) to its hole.
pub const FOX_RUSH_MS: f64 = 11.0;
pub const FOX_START_S: f64 = 0.35;
pub const RABBIT_START_S: f64 = 0.3;
pub const RABBIT_BOLT_MS: f64 = 8.0;
/// Having missed, it leaves that warren alone this long (s).
pub const MISSED_S: f64 = 120.0;

/// Can a fox at `fox` cut off a rabbit at `rabbit` somewhere on its dash to `hole`? Then it
/// rushes from where it is; otherwise it creeps closer, or waits for the rabbit to hop out.
pub fn worth_a_rush(fox: DVec3, rabbit: DVec3, hole: DVec3) -> bool {
    let flat = |a: DVec3, b: DVec3| ((a.x - b.x).powi(2) + (a.z - b.z).powi(2)).sqrt();
    let run = flat(rabbit, hole);
    (0..=4).any(|k| {
        let p = rabbit.lerp(hole, k as f64 / 4.0);
        let fox_t = (flat(fox, p) - CATCH_M).max(0.0) / FOX_RUSH_MS + FOX_START_S;
        let rabbit_t = RABBIT_START_S + run * k as f64 / 4.0 / RABBIT_BOLT_MS;
        fox_t < rabbit_t
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_warren_has_its_holes_round_it() {
        let home = DVec3::new(10.0, 0.0, -4.0);
        let h = holes(home);
        assert!(h.iter().all(|p| {
            let d = p.distance(home);
            (HOLES_M.0 - 1e-6..=HOLES_M.1 + 1e-6).contains(&d)
        }));
        assert_eq!(h, holes(home));
        assert!(nearest_hole(home, h[2]).1 < 1e-9);
    }

    #[test]
    fn they_are_out_at_night_and_few_by_day() {
        assert!(out(Some(DayPart::Night), 0.9));
        assert!(!out(Some(DayPart::Midday), 0.5));
        assert!(out(Some(DayPart::Morning), 0.1));
    }

    #[test]
    fn a_fox_rushes_from_further_at_a_rabbit_further_out() {
        let (fox, hole) = (DVec3::new(-RUSH_M, 0.0, 0.0), DVec3::new(1.5, 0.0, 0.0));
        assert!(!worth_a_rush(fox, DVec3::ZERO, hole));
        // Out beyond its hole, or with the fox between it and the hole.
        assert!(worth_a_rush(fox, DVec3::new(-RUSH_M + 4.0, 0.0, 6.0), hole));
        assert!(worth_a_rush(-fox, DVec3::new(-RUSH_M, 0.0, 0.0), hole));
    }
}
