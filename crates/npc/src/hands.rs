//! Hand in hand: a grown-up and a small child of one household walking to the same place go
//! together, the child at the grown-up's right, hand in hand (param `hold_hands` on both), at
//! the child's pace. Through a ford the grown-up waits on the child, who wades deeper.
//!
//! * **Who.** A small child ([`crate::play::child`], its body under [`SMALL_M`] tall: not a
//!   youth as tall as its mother) and a grown-up of its household (a group
//!   `household.*` they share), both walking ([`crate::days::Phase::Going`], not running) to
//!   places within [`GOAL_M`] of each other, within [`JOIN_M`] of each other, and free (no fire,
//!   fright or hue and cry). Of several grown-ups the nearest takes its hand.
//! * **Walking.** The grown-up walks its own way at no more than [`LEAD_MPS`], and slows to
//!   wait when the child falls behind its place ([`LAG_M`]); the child keeps to its place at
//!   the grown-up's right ([`SIDE_M`] out, a little behind), at the grown-up's pace, facing the
//!   way they go. Within [`HOLD_M`] their hands are joined.
//! * **Letting go.** Either arriving (no longer walking), the places parting, one called away
//!   or the two drawn more than [`PART_M`] apart lets go.

use engine_core::prelude::*;

/// A child is small enough to be led by the hand under this height (m).
pub const SMALL_M: f32 = 1.5;
/// A pair forms within this (m), of places no more than this apart (m).
pub const JOIN_M: f64 = 4.0;
pub const GOAL_M: f64 = 6.0;
/// The grown-up walks no faster than this (m/s): a child's walk.
pub const LEAD_MPS: f32 = 1.0;
/// The child's place: this far out to the grown-up's right (m), this far behind (m).
pub const SIDE_M: f64 = 0.6;
pub const BEHIND_M: f64 = 0.1;
/// The child this far from its place: the grown-up waits (slows to a crawl).
pub const LAG_M: f64 = 0.9;
/// Hands joined within this of each other (m); let go drawn further apart than this (m).
pub const HOLD_M: f64 = 1.1;
pub const PART_M: f64 = 3.0;

/// One walking to a place, as the town sees it this step.
#[derive(Debug, Clone)]
pub struct Walker {
    pub who: Entity,
    pub id: String,
    pub pos: DVec3,
    /// Where it is walking to.
    pub goal: DVec3,
    /// Its `household.*` groups.
    pub households: Vec<String>,
    pub child: bool,
    /// Under [`SMALL_M`] tall.
    pub small: bool,
}

/// A grown-up leading a child.
#[derive(Debug, Clone, PartialEq)]
pub struct Pair {
    pub grown: Entity,
    pub child: Entity,
    pub since: f64,
    /// Where each was last step, and the grown-up's way and pace then.
    pub grown_at: DVec3,
    pub child_at: DVec3,
    pub velocity: Vec3,
}

impl Pair {
    /// The way they walk (flat, unit), if the grown-up is moving.
    pub fn way(&self) -> Option<Vec3> {
        let v = self.velocity.with_y(0.0);
        (v.length() > 0.15).then(|| v.normalize())
    }

    /// The child's place beside the grown-up.
    pub fn place(&self) -> Option<DVec3> {
        let w = self.way()?.as_dvec3();
        let right = DVec3::new(-w.z, 0.0, w.x);
        Some(self.grown_at + right * SIDE_M - w * BEHIND_M)
    }

    /// Their hands are joined.
    pub fn joined(&self) -> bool {
        flat(self.grown_at, self.child_at) <= HOLD_M
    }
}

#[derive(Resource, Debug, Default)]
pub struct Hands {
    /// Nobody takes anyone's hand (tests, films of before).
    pub quiet: bool,
    pub pairs: Vec<Pair>,
    /// Let go since asked last ([`Self::let_go`]).
    left: Vec<Entity>,
    last: f64,
}

impl Hands {
    pub fn busy(&self, e: Entity) -> bool {
        self.pairs.iter().any(|p| p.grown == e || p.child == e)
    }

    /// The pair it leads (the grown-up's).
    pub fn leading(&self, e: Entity) -> Option<&Pair> {
        self.pairs.iter().find(|p| p.grown == e)
    }

    /// The pair it is led in (the child's).
    pub fn led(&self, e: Entity) -> Option<&Pair> {
        self.pairs.iter().find(|p| p.child == e)
    }

    /// Its hand is held this step.
    pub fn held(&self, e: Entity) -> bool {
        self.pairs
            .iter()
            .any(|p| (p.grown == e || p.child == e) && p.joined())
    }

    /// Those who let go since last asked.
    pub fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    /// This step: pairs kept or let go, new ones formed. `walkers`: those walking to a place
    /// and free this step.
    pub fn tend(&mut self, walkers: &[Walker], now: f64) {
        let dt = (now - self.last).max(1e-3);
        self.last = now;
        if self.quiet {
            let gone: Vec<Entity> = self
                .pairs
                .drain(..)
                .flat_map(|p| [p.grown, p.child])
                .collect();
            self.left.extend(gone);
            return;
        }
        let of = |e: Entity| walkers.iter().find(|w| w.who == e);
        let mut left = Vec::new();
        self.pairs.retain_mut(|p| {
            let (Some(g), Some(c)) = (of(p.grown), of(p.child)) else {
                left.extend([p.grown, p.child]);
                return false;
            };
            if flat(g.pos, c.pos) > PART_M || flat(g.goal, c.goal) > GOAL_M {
                left.extend([p.grown, p.child]);
                return false;
            }
            let v = ((g.pos - p.grown_at) / dt).as_vec3().with_y(0.0);
            // Eased, so a step's jitter doesn't turn the child's place about.
            p.velocity = p.velocity.lerp(v, 0.25);
            p.grown_at = g.pos;
            p.child_at = c.pos;
            true
        });
        self.left.extend(left);
        let mut kids: Vec<&Walker> = walkers
            .iter()
            .filter(|w| w.child && w.small && !self.busy(w.who))
            .collect();
        kids.sort_by(|a, b| a.id.cmp(&b.id));
        for c in kids {
            let grown = walkers
                .iter()
                .filter(|g| {
                    !g.child
                        && !self.busy(g.who)
                        && g.households.iter().any(|h| c.households.contains(h))
                        && flat(g.pos, c.pos) <= JOIN_M
                        && flat(g.goal, c.goal) <= GOAL_M
                })
                .min_by(|a, b| {
                    flat(a.pos, c.pos)
                        .total_cmp(&flat(b.pos, c.pos))
                        .then_with(|| a.id.cmp(&b.id))
                });
            if let Some(g) = grown {
                self.pairs.push(Pair {
                    grown: g.who,
                    child: c.who,
                    since: now,
                    grown_at: g.pos,
                    child_at: c.pos,
                    velocity: (g.goal - g.pos).with_y(0.0).normalize_or_zero().as_vec3() * 0.5,
                });
            }
        }
    }

    /// The grown-up's walk this step: `v` (m/s) held to the child's pace, and slowed to wait
    /// for a child behind its place.
    pub fn lead_velocity(&self, me: Entity, v: Vec3) -> Vec3 {
        let Some(p) = self.leading(me) else {
            return v;
        };
        let mut v = v.clamp_length_max(LEAD_MPS);
        if let Some(place) = p.place()
            && flat(place, p.child_at) > LAG_M
        {
            v *= 0.25;
        }
        v
    }

    /// The child's walk this step, if led: toward its place at the grown-up's pace, and
    /// which way to face. `top`: the most it walks (m/s).
    pub fn follow_velocity(
        &self,
        me: Entity,
        pos: DVec3,
        top: f32,
    ) -> Option<(Vec3, Option<Vec3>)> {
        let p = self.led(me)?;
        let Some(place) = p.place() else {
            // The grown-up stands: the child stands by it.
            return Some((Vec3::ZERO, None));
        };
        let to = (place - pos).with_y(0.0).as_vec3();
        let v = (p.velocity.with_y(0.0) + to * 1.6).clamp_length_max(top);
        Some((v, p.way()))
    }
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walker(i: u32, id: &str, x: f64, child: bool, house: &str) -> Walker {
        Walker {
            who: Entity::from_raw_u32(i).unwrap(),
            id: id.into(),
            pos: DVec3::new(x, 0.0, 0.0),
            goal: DVec3::new(x, 0.0, 30.0),
            households: vec![format!("household.{house}")],
            child,
            small: child,
        }
    }

    #[test]
    fn a_child_takes_the_nearest_of_its_households_grown_ups_hand_and_lets_go_apart() {
        let mut h = Hands::default();
        let w = vec![
            walker(1, "a", 0.0, false, "reed"),
            walker(2, "b", 2.0, false, "reed"),
            walker(3, "c", 1.5, true, "reed"),
            walker(4, "d", 1.0, false, "moss"),
        ];
        h.tend(&w, 0.0);
        assert_eq!(h.pairs.len(), 1);
        let p = &h.pairs[0];
        assert_eq!(
            (p.grown, p.child),
            (w[1].who, w[2].who),
            "the nearest of its own"
        );
        assert!(h.held(w[2].who) && h.held(w[1].who) && !h.held(w[3].who));
        // The child's place is on the grown-up's right as it walks (toward +z: right is -x).
        let place = p.place().unwrap();
        assert!(place.x < 2.0 && (place.x - 1.4).abs() < 0.05, "{place}");
        // The grown-up is held to a child's pace and waits for one behind.
        let fast = Vec3::new(0.0, 0.0, 1.6);
        assert!(h.lead_velocity(w[1].who, fast).length() <= LEAD_MPS + 1e-4);
        // Drawn apart: they let go.
        let mut far = w.clone();
        far[2].pos.x = 7.0;
        h.tend(&far, 0.5);
        assert!(h.pairs.is_empty());
        let gone = h.let_go();
        assert!(gone.len() == 2 && gone.contains(&w[1].who) && gone.contains(&w[2].who));
    }
}
