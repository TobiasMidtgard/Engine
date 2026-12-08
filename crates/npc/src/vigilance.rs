//! Vigilance: an animal at grass, at water or feeding on the ground keeps its head down to eat
//! and lifts it now and then to look round, a second or three at a time. How often depends on
//! who is round it and where it stands:
//!
//! - Many eyes: each one looks up less often the bigger its group (Pulliam 1973, J. Theor.
//!   Biol. 38; Elgar 1989, Biol. Rev. 64; in red deer, Jayakody et al. 2008, Wildl. Biol. 14),
//!   though the group as a whole, with more heads up between them, sees a threat sooner.
//! - The edge: those on the outside of a herd or flock look up more than those in the middle
//!   (Hamilton 1971; in sheep and deer, Blanchard et al. 2008, Behav. Ecol. Sociobiol. 62).
//! - Close cover, where something could come on it unseen, and water, where predators wait,
//!   make it warier (Valeix et al. 2009, Ecology 90, at African waterholes); so does a fright
//!   in the last minute or so, and a fawn or lamb at its side.
//! - A rabbit out from its holes looks up more the further out it is (Dekker 2007, in rabbits
//!   foraging 2 to 20 m from their refuge).
//! - Heads go up together: one looking up makes its neighbours more likely to (imitation;
//!   Pays et al. 2007, Anim. Behav. 73, in eastern grey kangaroos; Pays et al. 2011, PLoS ONE 6,
//!   e18631), so a herd at grass shows waves of heads rather than one at a time.
//!
//! With its head down it sees less: its sight reaches [`HEAD_DOWN_SIGHT`] as far, though
//! something running at it it still hears.

use engine_core::prelude::DVec3;

use crate::wildlife::Species;

/// Does this kind of animal keep watch at grass this way? (Wolves, foxes, bears, dogs and rats
/// don't.)
pub fn watches(species: Species) -> bool {
    matches!(
        species,
        Species::Deer
            | Species::Rabbit
            | Species::Sheep
            | Species::Horse
            | Species::Boar
            | Species::Bird
    )
}

/// How far it sees with its head down, eating, as a share of its sight with its head up.
pub const HEAD_DOWN_SIGHT: f32 = 0.45;
/// Something coming this hard (its loudness as the senses weigh it: a run is 1.35) it hears
/// with its head down, and sees no less for it.
pub const HEARD_RUNNING: f32 = 1.3;
/// Mates within this (m) count as its group, and whether it stands at the edge of them.
pub const GROUP_M: f64 = 30.0;
/// How far out on its group's edge it stands (0 in the middle .. 1 right on it), from how much
/// its mates lie to one side of it (the length of the mean of the ways to them): from this ..
pub const EDGE_FROM: f32 = 0.45;
/// .. to this.
pub const EDGE_TO: f32 = 0.85;
/// How much more often it looks up right on the edge than in the middle.
pub const EDGE_MORE: f32 = 1.2;
/// It follows a neighbour this close (m) that has just looked up, within this long (s).
pub const IMITATE_M: f64 = 18.0;
pub const IMITATE_S: f64 = 1.5;
/// How strongly it follows them, per second, shared out among its neighbours.
pub const IMITATE: f32 = 0.5;
/// How much more often a rabbit looks up well out from its holes than at them.
pub const FAR_MORE: f32 = 2.0;
/// It stays warier this long (s) after a fright.
pub const WARY_S: f64 = 90.0;
/// How far (m) it looks round for cover that could hide something, and how often (s) it
/// looks again.
pub const COVER_M: f64 = 16.0;
pub const COVER_EVERY_S: f64 = 10.0;

/// Who is round it and where it stands, for [`rate`].
#[derive(Debug, Clone, Copy, Default)]
pub struct Watch {
    /// Its group, counting itself.
    pub group: usize,
    /// 0 in the middle of its group .. 1 right on its edge.
    pub edge: f32,
    /// 0..1: how much of its view round it is shut in by cover close by.
    pub cover: f32,
    pub scared: bool,
    /// A young one of its own kind at its side.
    pub young_by: bool,
    pub drinking: bool,
    /// Neighbours within [`IMITATE_M`], and how many of them have just looked up.
    pub near: usize,
    pub looked_up: usize,
    /// A rabbit: how far out from its holes (0 at a hole .. 1 well out:
    /// [`crate::warren::far`]).
    pub far: f32,
}

/// How often (per second) it lifts its head to look round, head down.
pub fn rate(species: Species, w: &Watch) -> f32 {
    let base = match species {
        Species::Deer => 0.24,
        Species::Rabbit => 0.26,
        // Kept stock are less watchful than wild.
        Species::Sheep => 0.22,
        Species::Horse => 0.08,
        Species::Boar => 0.09,
        Species::Bird => 0.32,
        _ => 0.0,
    };
    let mut r = base * (w.group.max(1) as f32).powf(-0.7);
    r *= 1.0 + EDGE_MORE * w.edge.clamp(0.0, 1.0);
    r *= 1.0 + 1.2 * w.cover.clamp(0.0, 1.0);
    if w.scared {
        r *= 2.5;
    }
    if w.young_by {
        r *= 1.3;
    }
    if w.drinking {
        r *= 1.8;
    }
    // Far out from its holes, a rabbit looks up far more (Dekker 2007).
    r *= 1.0 + FAR_MORE * w.far.clamp(0.0, 1.0);
    if w.near > 0 {
        r += IMITATE * w.looked_up as f32 / w.near as f32;
    }
    r
}

/// How long (s) one look round lasts, `u` in 0..1.
pub fn bout(species: Species, u: f32) -> f64 {
    let (lo, hi) = match species {
        Species::Bird => (0.5, 1.3),
        Species::Sheep => (1.2, 2.8),
        Species::Horse | Species::Boar => (1.5, 3.0),
        _ => (1.5, 3.5),
    };
    lo + (hi - lo) * u as f64
}

/// A die (0..1) from where it stands and when: its own, apart from the animal's other choices.
pub fn roll(pos: DVec3, now: f64, k: u64) -> f32 {
    let mut h = pos.x.to_bits() ^ pos.z.to_bits().rotate_left(21) ^ now.to_bits().rotate_left(42);
    h = h.wrapping_add(k.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^= h >> 31;
    (h >> 40) as f32 / (1u64 << 24) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_eyes_and_the_edge() {
        let alone = Watch {
            group: 1,
            ..Default::default()
        };
        let herd = Watch {
            group: 12,
            ..Default::default()
        };
        let edge = Watch { edge: 1.0, ..herd };
        assert!(rate(Species::Deer, &herd) < rate(Species::Deer, &alone) * 0.3);
        assert!(rate(Species::Deer, &edge) > rate(Species::Deer, &herd) * 1.5);
        assert_eq!(rate(Species::Wolf, &alone), 0.0);
    }
}
