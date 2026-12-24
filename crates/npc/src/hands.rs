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
//! * **On the shoulders.** Water ahead too deep for the child ([`RIDE_DEPTH`] of its height,
//!   within [`AHEAD_M`]): the grown-up stops at the edge, the child steps round before it
//!   ([`LIFT_FROM`]), and the grown-up lifts it up onto its shoulders (triggers `lift_child` and
//!   `lifted_onto_shoulders`, [`LIFT_S`]; params `child_on_shoulders` and `on_shoulders`), the
//!   child's body carried along the lift and then sat astride the neck ([`ride_root`]). They
//!   go on at the grown-up's own pace, through the water. Out on dry ground again
//!   ([`DRY_S`]), or arriving, it stops and sets the child down (`set_down_child` and
//!   `set_down_from_shoulders`), and they go on hand in hand. A father carrying his child
//!   over a stream on his shoulders is St Christopher's picture, and every family's at a
//!   ford before there were bridges.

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
/// Water this deep for the child's height (a share) ahead: up on the shoulders.
pub const RIDE_DEPTH: f32 = 0.3;
/// No ford is deeper than this (m): deeper is open water, swum or gone round.
pub const FORD_MOST_M: f32 = 1.3;
/// How far ahead the water is looked at (m), and the edge that close ahead (m).
pub const AHEAD_M: f64 = 4.8;
pub const EDGE_M: f64 = 1.2;
/// The child steps round before the grown-up for at most this long (s) before it is lifted.
pub const READY_S: f64 = 4.0;
/// The lift up and the set-down take this long (s); dry ground this long (s) before it.
pub const LIFT_S: f64 = 2.4;
pub const DRY_S: f64 = 1.2;
/// Where the child stands to be lifted (and is set down), ahead of the grown-up (its frame,
/// a 1.8 m body; scaled by its height). The animation module's `CHILD_LIFT_FROM`.
pub const LIFT_FROM: Vec3 = Vec3::new(0.0, 0.0, -0.34);
/// Where the rider's hips sit on a 1.8 m carrier (its frame), and the rider's hips in its own
/// riding clip (a 1.8 m body): the animation module's shoulder seat.
const SEAT: Vec3 = Vec3::new(0.0, 1.56, 0.05);
const RIDER_HIPS: Vec3 = Vec3::new(0.0, 0.9, 0.0);

/// The rider's root while it rides, in the carrier's frame (m): its hips on the carrier's
/// shoulders (the animation module's `ride_root`).
pub fn ride_root(carrier_height: f32, rider_height: f32) -> Vec3 {
    SEAT * (carrier_height / 1.8) - RIDER_HIPS * (rider_height / 1.8)
}

/// The child's root through the lift (`phase` 0..1 of [`LIFT_S`]), the carrier's frame (m):
/// standing at [`LIFT_FROM`], up in the hands, over the head, down onto the shoulders (the
/// animation module's `lift_root`). The set-down is the same backwards.
pub fn lift_root(phase: f32, carrier_height: f32, rider_height: f32) -> Vec3 {
    let a = carrier_height / 1.8;
    let (start, end) = (LIFT_FROM * a, ride_root(carrier_height, rider_height));
    let keys = [
        (0.0, start),
        (0.25, start),
        (0.55, Vec3::new(0.0, end.y * 0.55, -0.24 * a)),
        (0.78, Vec3::new(0.0, end.y + 0.12 * a, -0.05 * a)),
        (0.92, end + Vec3::new(0.0, 0.02 * a, 0.0)),
        (1.0, end),
    ];
    for w in keys.windows(2) {
        let (k0, k1) = (w[0], w[1]);
        if phase <= k1.0 {
            let u = ((phase - k0.0) / (k1.0 - k0.0).max(1e-6)).clamp(0.0, 1.0);
            return k0.1.lerp(k1.1, u * u * (3.0 - 2.0 * u));
        }
    }
    end
}

/// Where a pair is with the shoulder ride.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Ride {
    /// Hand in hand.
    #[default]
    Walk,
    /// Stopped at the water, the child stepping round before the grown-up.
    Ready,
    /// Being lifted up.
    Lift,
    /// Riding.
    Up,
    /// Being set down.
    Down,
}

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
    /// Its standing height (m) and the way it faces (flat).
    pub height: f32,
    pub facing: Vec3,
    /// The next few points of its way (its path), from where it is.
    pub ahead: Vec<DVec3>,
}

/// The point `d` along a way (from its first point, through the rest), if it is that long.
fn along(way: &[DVec3], d: f64) -> Option<DVec3> {
    let mut left = d;
    for w in way.windows(2) {
        let len = flat(w[0], w[1]);
        if left <= len {
            return Some(w[0].lerp(w[1], if len > 1e-6 { left / len } else { 0.0 }));
        }
        left -= len;
    }
    None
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
    /// The shoulder ride: where they are with it, since when, dry ground since when.
    pub ride: Ride,
    pub ride_since: f64,
    dry_since: Option<f64>,
    /// Their heights (m), and the way the grown-up faced last.
    pub heights: (f32, f32),
    pub facing: Vec3,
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

    /// Their hands are joined (not while the child is up on the shoulders).
    pub fn joined(&self) -> bool {
        matches!(self.ride, Ride::Walk | Ride::Ready)
            && flat(self.grown_at, self.child_at) <= HOLD_M
    }

    /// The child is up on the grown-up's shoulders, or being lifted or set down.
    pub fn riding(&self) -> bool {
        matches!(self.ride, Ride::Lift | Ride::Up | Ride::Down)
    }

    /// Where the child stands to be lifted: before the grown-up.
    pub fn lift_spot(&self) -> DVec3 {
        let f = self.facing.with_y(0.0).normalize_or(Vec3::NEG_Z).as_dvec3();
        self.grown_at + f * (-LIFT_FROM.z * self.heights.0 / 1.8) as f64
    }

    fn set_ride(&mut self, ride: Ride, now: f64) {
        self.ride = ride;
        self.ride_since = now;
        self.dry_since = None;
    }
}

#[derive(Resource, Debug, Default)]
pub struct Hands {
    /// Nobody takes anyone's hand (tests, films of before).
    pub quiet: bool,
    /// No child is lifted onto the shoulders: led through the water by the hand (films of
    /// before).
    pub stay_down: bool,
    pub pairs: Vec<Pair>,
    /// Let go since asked last ([`Self::let_go`]).
    left: Vec<Entity>,
    last: f64,
    /// Lifts and set-downs this step, for animation triggers: (who, trigger).
    pub triggers: Vec<(Entity, &'static str)>,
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

    /// This step: pairs kept or let go, new ones formed, children lifted onto the shoulders
    /// at deep water and set down past it. `walkers`: those walking to a place and free this
    /// step; `depth(p)`: how deep the water stands at `p` (m, 0 dry).
    pub fn tend(&mut self, walkers: &[Walker], now: f64, depth: &impl Fn(DVec3) -> f32) {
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
        let mut triggers = Vec::new();
        let stay_down = self.stay_down;
        self.pairs.retain_mut(|p| {
            let (g, c) = (of(p.grown), of(p.child));
            let parting = match (g, c) {
                (Some(g), Some(c)) => flat(g.pos, c.pos) > PART_M || flat(g.goal, c.goal) > GOAL_M,
                _ => true,
            };
            if let Some(g) = g {
                let v = ((g.pos - p.grown_at) / dt).as_vec3().with_y(0.0);
                // Eased, so a step's jitter doesn't turn the child's place about.
                p.velocity = p.velocity.lerp(v, 0.25);
                p.grown_at = g.pos;
                p.facing = g.facing;
            }
            if let Some(c) = c {
                p.child_at = c.pos;
            }
            // Parting with the child up: it is set down first.
            let up = |p: &mut Pair, now: f64, t: &mut Vec<(Entity, &'static str)>| {
                p.set_ride(Ride::Down, now);
                t.push((p.grown, "set_down_child"));
                t.push((p.child, "set_down_from_shoulders"));
            };
            let elapsed = now - p.ride_since;
            match p.ride {
                Ride::Walk | Ride::Ready if parting => {
                    left.extend([p.grown, p.child]);
                    return false;
                }
                Ride::Walk => {
                    // Its way goes into deep water just ahead, and the grown-up is not in it
                    // yet: up she goes. (Along its path, at the path's height, so a bridge
                    // or a deck over the water is no water.)
                    let way: Vec<DVec3> = g.map(|g| g.ahead.clone()).unwrap_or_default();
                    let at = |d: f64| along(&way, d).map_or(0.0, depth);
                    // (In at the edge and on in it: not a corner of water cut on the way.)
                    let edge = (at(EDGE_M) >= 0.05 || at(EDGE_M * 0.5) >= 0.05)
                        && at(EDGE_M + 0.8) >= 0.05
                        && at(EDGE_M + 1.6) >= 0.05;
                    // (Water to wade through, not a corner of it cut on the way.)
                    let depths: Vec<f32> =
                        (1..=12).map(|k| at(AHEAD_M * k as f64 / 12.0)).collect();
                    let wet = depths.iter().filter(|d| **d >= 0.05).count();
                    // (Nor deeper than anyone wades: a way planned straight over open water
                    // is not walked.)
                    let deepest = if wet >= 3 && depths.iter().all(|d| *d <= FORD_MOST_M) {
                        depths.iter().copied().fold(0.0f32, f32::max)
                    } else {
                        0.0
                    };
                    let toward = along(&way, 0.8)
                        .map(|q| (q - p.grown_at).with_y(0.0).normalize_or_zero().as_vec3());
                    if !stay_down
                        && edge
                        && depth(p.grown_at) < 0.15
                        && deepest >= RIDE_DEPTH * p.heights.1
                        && let Some(f) = toward.filter(|f| *f != Vec3::ZERO)
                    {
                        p.facing = f;
                        p.set_ride(Ride::Ready, now);
                    }
                }
                Ride::Ready => {
                    if flat(p.child_at, p.lift_spot()) < 0.2 || elapsed > READY_S {
                        p.set_ride(Ride::Lift, now);
                        triggers.push((p.grown, "lift_child"));
                        triggers.push((p.child, "lifted_onto_shoulders"));
                    }
                }
                Ride::Lift => {
                    if elapsed >= LIFT_S {
                        p.set_ride(Ride::Up, now);
                    }
                }
                Ride::Up => {
                    let way: Vec<DVec3> = g.map(|g| g.ahead.clone()).unwrap_or_default();
                    let dry = depth(p.grown_at) < 0.03
                        && along(&way, 1.0).is_none_or(|q| depth(q) < 0.03);
                    if parting {
                        up(p, now, &mut triggers);
                    } else if dry {
                        let since = *p.dry_since.get_or_insert(now);
                        if now - since >= DRY_S {
                            up(p, now, &mut triggers);
                        }
                    } else {
                        p.dry_since = None;
                    }
                }
                Ride::Down => {
                    if elapsed >= LIFT_S {
                        p.set_ride(Ride::Walk, now);
                        if parting {
                            left.extend([p.grown, p.child]);
                            return false;
                        }
                    }
                }
            }
            true
        });
        self.left.extend(left);
        self.triggers.extend(triggers);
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
                    ride: Ride::Walk,
                    ride_since: now,
                    dry_since: None,
                    heights: (g.height, c.height),
                    facing: g.facing,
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
        match p.ride {
            // Stopped for the lift or the set-down; its own pace with the child up.
            Ride::Ready | Ride::Lift | Ride::Down => return Vec3::ZERO,
            Ride::Up => return v,
            Ride::Walk => {}
        }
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
        match p.ride {
            // Round before the grown-up, facing the way it faces, to be lifted.
            Ride::Ready => {
                let to = (p.lift_spot() - pos).with_y(0.0).as_vec3();
                let v = (to * 2.0).clamp_length_max(top.min(1.0));
                let v = if to.length() < 0.06 { Vec3::ZERO } else { v };
                return Some((v, Some(p.facing.with_y(0.0).normalize_or(Vec3::NEG_Z))));
            }
            Ride::Lift | Ride::Up | Ride::Down => return Some((Vec3::ZERO, None)),
            Ride::Walk => {}
        }
        let Some(place) = p.place() else {
            // The grown-up stands: the child stands by it.
            return Some((Vec3::ZERO, None));
        };
        let to = (place - pos).with_y(0.0).as_vec3();
        let v = (p.velocity.with_y(0.0) + to * 1.6).clamp_length_max(top);
        Some((v, p.way()))
    }
}

impl Hands {
    /// Where the child's body goes this step while it is lifted, rides or is set down: on
    /// its grown-up's shoulders as the grown-up stands now (`pose`: where an entity is and how
    /// it is turned), and the yaw it faces.
    pub fn rider_hold(
        &self,
        me: Entity,
        now: f64,
        pose: &impl Fn(Entity) -> Option<(DVec3, Quat)>,
    ) -> Option<(DVec3, f32)> {
        let p = self.led(me).filter(|p| p.riding())?;
        let (at, turn) = pose(p.grown)?;
        let phase = ((now - p.ride_since) / LIFT_S).clamp(0.0, 1.0) as f32;
        let (gh, ch) = p.heights;
        let local = match p.ride {
            Ride::Lift => lift_root(phase, gh, ch),
            Ride::Down => lift_root(1.0 - phase, gh, ch),
            _ => ride_root(gh, ch),
        };
        let f = (turn * Vec3::NEG_Z).with_y(0.0).normalize_or(Vec3::NEG_Z);
        let yaw = (-f.x).atan2(-f.z);
        Some((at + (Quat::from_rotation_y(yaw) * local).as_dvec3(), yaw))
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
            height: if child { 1.3 } else { 1.8 },
            facing: Vec3::Z,
            ahead: vec![DVec3::new(x, 0.0, 0.0), DVec3::new(x, 0.0, 30.0)],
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
        h.tend(&w, 0.0, &|_| 0.0);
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
        h.tend(&far, 0.5, &|_| 0.0);
        assert!(h.pairs.is_empty());
        let gone = h.let_go();
        assert!(gone.len() == 2 && gone.contains(&w[1].who) && gone.contains(&w[2].who));
    }
}
