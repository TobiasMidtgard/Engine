//! Passing in the street: townsfolk on their way step round each other and give way on
//! narrow ways.
//!
//! Research: the time-to-collision power law of Karamouzas, Skinner and Guy (2014) for who to
//! step round and how hard; Moussaïd et al. (2009) and the pedestrian counter-flow studies for
//! passing oncoming people on the right; and the old rule of the road for a bridge, a plank or
//! a doorway too narrow for two: whoever is on it has the way, whoever is nearer goes first, and
//! the other stands aside at the end and waits ("After you"), with a word of thanks in passing.
//! The crowd module ([`crate::crowd`]) already walks its market crowds this way; this brings
//! the same manners to the residents' days ([`crate::days`]).
//!
//! * **Stepping round**: each walker looks [`HORIZON_S`] ahead and steps out of the way of any
//!   resident or player it would walk into, the sooner the harder, a little to the right of
//!   anyone coming the other way. Someone already sitting or standing at their place is only
//!   walked round, and not at all in the last two metres to one's own place.
//! * **Narrow ways**: a walker looks along its path for where the footing
//!   across is narrower than [`NARROW_BAND_M`] past an agent's clearance (a footbridge, a plank, a gap between walls, a doorway).
//!   On it, it only slows behind whoever is ahead, never sidesteps (off a bridge). Before it,
//!   if someone is on it coming the other way, or will be at the far end first, it stands aside
//!   [`ASIDE_M`] to its right, [`WAIT_BACK_M`] short of the end, faces the way and waits; it
//!   says "After you" as the other comes up, and the other thanks it in passing. A tie goes to
//!   the one whose id hashes lower, so the two never both wait. Nobody waits longer than
//!   [`WAIT_MOST_S`].

use std::hash::{Hash, Hasher};

use bevy_platform::collections::HashMap;
use engine_core::prelude::*;

use crate::nav::NavCtx;

/// How far ahead (s) a walker looks for anyone it would walk into.
pub const HORIZON_S: f32 = 4.0;
/// Others this near (m) are looked at.
pub const LOOK_M: f64 = 6.0;
/// A person's radius for stepping round (m).
pub const BODY_R: f32 = 0.3;
/// A way is narrow where the walkable band across it is no wider than this (m): the grid's band
/// is already an agent's radius in from each edge, so a way under about 2 m wide, too tight for
/// two to pass in comfort. Marched across in steps of [`ACROSS_STEP_M`].
pub const NARROW_BAND_M: f64 = 0.75;
pub const ACROSS_STEP_M: f64 = 0.25;
/// How far along its path (m) a walker looks for a narrow way, and how often (s).
pub const SCAN_M: f64 = 18.0;
pub const SCAN_STEP_M: f64 = 0.5;
pub const RESCAN_S: f64 = 0.5;
/// It decides whether to wait this far (m) before the narrow way at most.
pub const DECIDE_M: f64 = 7.0;
/// Where it waits: this far (m) short of the end of the way, and this far to its right.
pub const WAIT_BACK_M: f64 = 1.4;
pub const ASIDE_M: f64 = 1.2;
/// Each further one waiting at the same end stands this much further back (m).
pub const QUEUE_M: f64 = 0.9;
/// On the way, someone coming the other way this near ahead (m) is met head on.
pub const HEAD_ON_M: f64 = 3.5;
/// Nobody waits longer than this (s): someone standing about on the bridge is squeezed past.
pub const WAIT_MOST_S: f64 = 20.0;
/// "After you" when whoever it waits for comes this near (m); thanks in passing this near.
pub const SAY_M: f64 = 3.5;
const CELL_M: f64 = 4.0;

/// A walker this step: where, how fast, and whether it is on its way or settled at its place.
#[derive(Debug, Clone, Copy)]
pub struct Walker {
    pub who: Entity,
    pub at: DVec3,
    pub vel: Vec3,
    /// Going somewhere (else sitting or standing at its place, talking, working).
    pub going: bool,
    pub player: bool,
    /// A hash of its id: who goes first at a tie.
    pub rank: u64,
}

/// A narrow stretch of a walker's path: from where it starts to where it ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Way {
    pub entry: DVec3,
    pub exit: DVec3,
    /// How far along the path (m) its start was when found.
    pub ahead: f64,
}

impl Way {
    fn along(&self) -> (DVec3, f64) {
        let d = DVec3::new(self.exit.x - self.entry.x, 0.0, self.exit.z - self.entry.z);
        let len = d.length();
        (d / len.max(1e-6), len)
    }

    /// How far along the way `p` is, and how far off its line (m).
    pub fn place(&self, p: DVec3) -> (f64, f64) {
        let (u, _) = self.along();
        let r = DVec3::new(p.x - self.entry.x, 0.0, p.z - self.entry.z);
        let t = r.dot(u);
        (t, (r - u * t).length())
    }

    pub fn len(&self) -> f64 {
        self.along().1
    }
}

/// Someone standing aside for another at a narrow way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wait {
    /// Who it gives way to.
    pub to: Entity,
    pub since: f64,
    /// Where it stands aside, and the way it faces.
    pub at: DVec3,
    pub face: Vec3,
    pub said: bool,
    pub thanked: bool,
    /// The end of the way it waits at, and its rank (who stood there first queues first).
    pub entry: DVec3,
    pub rank: u64,
}

/// The street this step and who is giving way to whom.
#[derive(Resource, Debug, Default)]
pub struct Passing {
    /// Turns stepping round off ([`crate::days`] walks straight, as before).
    pub quiet: bool,
    last: HashMap<Entity, (DVec3, f64, Vec3)>,
    walkers: Vec<Walker>,
    cells: HashMap<(i32, i32), Vec<u32>>,
    ways: HashMap<Entity, (f64, Option<Way>)>,
    waits: HashMap<Entity, Wait>,
    /// Everyone who gave way since the start (who, to whom), for the story and the tests.
    pub gave_way: Vec<(Entity, Entity)>,
}

fn cell(p: DVec3) -> (i32, i32) {
    ((p.x / CELL_M).floor() as i32, (p.z / CELL_M).floor() as i32)
}

/// The rank of an id: who goes first at a tie.
pub fn rank(id: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (id, "passing").hash(&mut h);
    h.finish()
}

impl Passing {
    /// Whom `who` is standing aside for, if anyone.
    pub fn waiting(&self, who: Entity) -> Option<&Wait> {
        self.waits.get(&who)
    }

    /// The narrow way `who` last saw ahead.
    pub fn way_of(&self, who: Entity) -> Option<Way> {
        self.ways.get(&who).and_then(|w| w.1)
    }

    /// This step's walkers: residents (`id` rank, going or settled) and players. Velocities come
    /// from how far each moved since the last step.
    pub(crate) fn observe(
        &mut self,
        now: f64,
        residents: impl Iterator<Item = (Entity, DVec3, bool, u64)>,
        players: impl Iterator<Item = (Entity, DVec3, Vec3)>,
    ) {
        self.walkers.clear();
        for v in self.cells.values_mut() {
            v.clear();
        }
        for (e, at, going, rank) in residents {
            let vel = match self.last.get(&e) {
                Some(&(p, t, v)) if now > t => {
                    let dt = now - t;
                    let raw = ((at - p) / dt).as_vec3().with_y(0.0);
                    if raw.length() > 8.0 {
                        Vec3::ZERO
                    } else {
                        // Smoothed a little: a held step through a doorway is uneven.
                        v.lerp(raw, 0.5)
                    }
                }
                Some(&(_, _, v)) => v,
                None => Vec3::ZERO,
            };
            self.last.insert(e, (at, now, vel));
            self.walkers.push(Walker {
                who: e,
                at,
                vel,
                going,
                player: false,
                rank,
            });
        }
        for (e, at, vel) in players {
            self.walkers.push(Walker {
                who: e,
                at,
                vel: vel.with_y(0.0),
                going: vel.length() > 0.2,
                player: true,
                rank: 0,
            });
        }
        // Forget the gone now and then.
        if self.last.len() > self.walkers.len() * 2 + 16 {
            let here: Vec<Entity> = self.walkers.iter().map(|w| w.who).collect();
            self.last.retain(|e, _| here.contains(e));
            self.ways.retain(|e, _| here.contains(e));
            self.waits.retain(|e, _| here.contains(e));
        }
        for (i, w) in self.walkers.iter().enumerate() {
            self.cells.entry(cell(w.at)).or_default().push(i as u32);
        }
    }

    fn near(&self, at: DVec3, r: f64, mut f: impl FnMut(&Walker)) {
        let c = cell(at);
        let n = (r / CELL_M).ceil() as i32;
        for dx in -n..=n {
            for dz in -n..=n {
                if let Some(v) = self.cells.get(&(c.0 + dx, c.1 + dz)) {
                    for &i in v {
                        let w = &self.walkers[i as usize];
                        if w.at.distance(at) <= r {
                            f(w);
                        }
                    }
                }
            }
        }
    }

    /// Whether `who` should look along its path again for a narrow way ([`RESCAN_S`]).
    pub(crate) fn needs_scan(&self, who: Entity, now: f64) -> bool {
        self.ways
            .get(&who)
            .is_none_or(|&(at, _)| now - at >= RESCAN_S)
    }

    /// Look along `path` from `pos` for the narrow way ahead of `who` now.
    pub(crate) fn scan_for(
        &mut self,
        who: Entity,
        now: f64,
        pos: DVec3,
        path: &[DVec3],
        ctx: &mut NavCtx,
    ) -> Option<Way> {
        // Already on the way it found: keep it (a fresh look from the middle would take the
        // middle for its start).
        if let Some(&(_, Some(old))) = self.ways.get(&who) {
            let (t, off) = old.place(pos);
            if off < 1.0 && t > -0.1 && t < old.len() {
                self.ways.insert(who, (now, Some(old)));
                return Some(Way { ahead: 0.0, ..old });
            }
        }
        let way = scan(ctx, pos, path);
        self.ways.insert(who, (now, way));
        way
    }

    /// The narrow way `who` last found, with how far it now is from `pos`.
    pub(crate) fn way_from(&self, who: Entity, pos: DVec3) -> Option<Way> {
        self.ways.get(&who).and_then(|&(_, way)| {
            way.map(|w| {
                let (t, _) = w.place(pos);
                Way {
                    ahead: (-t).max(0.0),
                    ..w
                }
            })
        })
    }

    /// Whom `who` must stand aside for before the narrow `way` it is `ahead` m short of, if
    /// anyone: whoever is on it coming the other way (or standing on it), or will be at the far
    /// end first.
    fn blocker(&self, who: Entity, rank: u64, way: &Way) -> Option<Entity> {
        let (u, len) = way.along();
        let mine = way.ahead;
        let mut found: Option<(f64, Entity)> = None;
        let mid = way.entry.lerp(way.exit, 0.5);
        let reach = len * 0.5 + 8.0;
        self.near(mid, reach, |w| {
            if w.who == who {
                return;
            }
            // Someone already standing aside for me is no bar.
            if self.waits.get(&w.who).is_some_and(|x| x.to == who) {
                return;
            }
            let (t, off) = way.place(w.at);
            let along = w.vel.as_dvec3().dot(u);
            let on = off < 0.9 && t > -0.3 && t < len + 0.3;
            let against = self.against(w, way, along);
            // Someone settled at a place there is walked round, not waited for.
            let bars = if !w.going && !w.player {
                false
            } else if on {
                // On it, crossing the other way (coming, or held up there).
                against
            } else if off < 4.0 && t >= len + 0.3 && t < len + DECIDE_M {
                // Coming to the far end: first there, or a tie it wins.
                let theirs = t - len;
                against
                    && along < 0.3
                    && (theirs + 0.3 < mine || ((theirs - mine).abs() <= 0.3 && w.rank < rank))
            } else {
                false
            };
            if bars {
                let d = w.at.distance(way.entry);
                if found.is_none_or(|f| d < f.0) {
                    found = Some((d, w.who));
                }
            }
        });
        found.map(|f| f.1)
    }

    /// Whether `w` crosses `way` the other way: by the narrow way it found itself (the same
    /// one from its far end), else (a player) by how it moves along it (`along`, m/s).
    fn against(&self, w: &Walker, way: &Way, along: f64) -> bool {
        match self.ways.get(&w.who).and_then(|x| x.1) {
            Some(theirs) if !w.player => {
                let flat = |a: DVec3, b: DVec3| DVec2::new(a.x - b.x, a.z - b.z).length();
                flat(theirs.entry, way.exit) < 2.0 || flat(theirs.exit, way.entry) < 2.0
            }
            _ => along < -0.15 || (w.player && along < 0.1),
        }
    }

    /// What `who` (at `pos`, wanting to walk `want` m/s, its id `rank`) does about the narrow
    /// `way` ahead: `None` to go on (and the wait it was in is over), or where to stand aside
    /// and whom for. `say` is set once, when the other comes up.
    pub(crate) fn give_way(
        &mut self,
        who: Entity,
        rank: u64,
        pos: DVec3,
        way: Option<Way>,
        now: f64,
    ) -> Option<(Wait, bool)> {
        let Some(way) = way.filter(|w| w.ahead < DECIDE_M) else {
            self.waits.remove(&who);
            return None;
        };
        if let Some(w) = self.waits.get(&who)
            && now - w.since > WAIT_MOST_S
        {
            // Waited long enough: squeeze past.
            if now - w.since > WAIT_MOST_S + 10.0 {
                self.waits.remove(&who);
            }
            return None;
        }
        // Short of the way: whoever has it or gets there first. On it: someone coming the
        // other way who is further over than it is, and it turns back.
        let other = if way.ahead > 0.25 {
            self.blocker(who, rank, &way)
        } else {
            self.head_on(who, rank, pos, &way)
        };
        let Some(other) = other else {
            self.waits.remove(&who);
            return None;
        };
        let (u, _) = way.along();
        let face = u.as_vec3();
        let right = DVec3::new(-u.z, 0.0, u.x);
        let since = self.waits.get(&who).map_or(now, |w| w.since);
        // In a queue at this end: behind whoever stood there first.
        let ahead_of_me = self
            .waits
            .iter()
            .filter(|(e, w)| {
                **e != who
                    && w.entry.distance(way.entry) < 1.0
                    && (w.since < since || (w.since == since && w.rank < rank))
            })
            .count();
        let back = WAIT_BACK_M + QUEUE_M * ahead_of_me as f64;
        // (The queue bends off the path a little, out of the way of those coming off.)
        let at = way.entry - u * back + right * (ASIDE_M + 0.25 * ahead_of_me as f64);
        let at = DVec3::new(at.x, pos.y, at.z);
        let other_at = self
            .walkers
            .iter()
            .find(|w| w.who == other)
            .map_or(way.exit, |w| w.at);
        let entry = self.waits.entry(who).or_insert_with(|| Wait {
            to: other,
            since: now,
            at,
            face,
            said: false,
            thanked: false,
            entry: way.entry,
            rank,
        });
        if entry.to != other {
            entry.to = other;
            entry.said = false;
            entry.thanked = false;
        }
        entry.at = at;
        entry.face = face;
        entry.entry = way.entry;
        let mut say = false;
        if !entry.said && other_at.distance(pos) < SAY_M {
            entry.said = true;
            say = true;
        }
        let wait = *entry;
        if !self.gave_way.contains(&(who, other)) {
            self.gave_way.push((who, other));
        }
        Some((wait, say))
    }

    /// On the narrow `way` at `pos`: someone coming the other way close ahead on it who is
    /// further over than `who` (a tie to the lower rank), so `who` turns back to let them by.
    fn head_on(&self, who: Entity, rank: u64, pos: DVec3, way: &Way) -> Option<Entity> {
        let (u, len) = way.along();
        let (mine, _) = way.place(pos);
        let mut found: Option<(f64, Entity)> = None;
        self.near(pos, HEAD_ON_M + 1.0, |w| {
            if w.who == who || !w.going || self.waits.get(&w.who).is_some_and(|x| x.to == who) {
                return;
            }
            let (t, off) = way.place(w.at);
            let along = w.vel.as_dvec3().dot(u);
            if off > 0.9 || t <= mine || t > mine + HEAD_ON_M || !self.against(w, way, along) {
                return;
            }
            let theirs = len - t;
            let yields = mine + 0.2 < theirs || ((mine - theirs).abs() <= 0.2 && rank > w.rank);
            if yields && found.is_none_or(|f| t - mine < f.0) {
                found = Some((t - mine, w.who));
            }
        });
        found.map(|f| f.1)
    }

    /// Whoever is standing aside for `who` that it is passing now and has not thanked yet:
    /// marked thanked.
    pub(crate) fn thank(&mut self, who: Entity, pos: DVec3) -> Option<Entity> {
        let near: Vec<Entity> = self
            .waits
            .iter()
            .filter(|(_, w)| w.to == who && !w.thanked)
            .map(|(e, _)| *e)
            .collect();
        for e in near {
            let at = self.walkers.iter().find(|w| w.who == e).map(|w| w.at);
            if at.is_some_and(|a| a.distance(pos) < SAY_M * 0.7)
                && let Some(w) = self.waits.get_mut(&e)
            {
                w.thanked = true;
                return Some(e);
            }
        }
        None
    }

    /// Step round others: the velocity (m/s) `who` at `pos` walks instead of `want`. On a
    /// narrow `way` it only slows. `goal_m`: how far its own place still is.
    pub(crate) fn steer(
        &self,
        who: Entity,
        pos: DVec3,
        want: Vec3,
        on_narrow: bool,
        goal_m: f64,
    ) -> Vec3 {
        let speed = want.length();
        if speed < 0.05 {
            return want;
        }
        let dir = want / speed;
        let mut push = Vec3::ZERO;
        let mut settled = Vec3::ZERO;
        self.near(pos, LOOK_M, |w| {
            if w.who == who {
                return;
            }
            // Near its own place it walks right up beside whoever is standing there (someone
            // settled by it, or the very one it was sent to find).
            if (!w.going || w.vel.length() < 0.15) && goal_m < 2.0 {
                return;
            }
            let r = BODY_R * 2.0 + if w.player { 0.35 } else { 0.25 };
            let x = (pos - w.at).as_vec3().with_y(0.0);
            let v = want - w.vel;
            let a2 = v.length_squared();
            let b = x.dot(v);
            let c = x.length_squared() - r * r;
            let into = if w.going || w.player {
                &mut push
            } else {
                &mut settled
            };
            if c < 0.0 {
                // Already too close: apart (a settled one is only stepped away from).
                *into += x.normalize_or(Vec3::X) * if w.going { 1.2 } else { 0.6 };
                return;
            }
            let disc = b * b - a2 * c;
            if a2 < 1e-6 || b >= 0.0 || disc <= 0.0 {
                return;
            }
            let tau = (-b - disc.sqrt()) / a2;
            if tau <= 0.0 || tau > HORIZON_S {
                return;
            }
            let n = (x + v * tau).normalize_or_zero();
            let k = 3.0 * (HORIZON_S - tau) / (tau * tau + 0.5) / HORIZON_S;
            let k = if w.going { k } else { k * 0.6 };
            *into += n * k;
            let right = Vec3::new(-dir.z, 0.0, dir.x);
            // Oncoming: to the right (about seven in ten pass that way); and someone dead ahead,
            // walking or standing, is passed on the right rather than stopped short of.
            if w.vel.normalize_or_zero().dot(dir) < -0.5 || n.dot(right).abs() < 0.3 {
                *into += right * 0.8 * k;
            }
        });
        if on_narrow {
            // On a bridge or a plank: never off the side for others on their way, only slower
            // behind whoever is ahead (someone standing about is still stepped round).
            let back = push.dot(dir).min(0.0);
            let v = dir * (speed + back).clamp(0.0, speed) + settled.clamp_length_max(0.5);
            return v.clamp_length_max(speed);
        }
        let push = (push + settled).clamp_length_max(speed.max(0.6) * 1.2);
        // Held back at most to a slow walk: it steps round, it doesn't stand stuck.
        let back = push.dot(dir);
        let push = if back < -0.7 * speed {
            push - dir * (back + 0.7 * speed)
        } else {
            push
        };
        let top = speed.max(0.6) * 1.15;
        (want + push).clamp_length_max(top)
    }
}

/// The first narrow stretch along `pos` then `path`, within [`SCAN_M`].
pub(crate) fn scan(ctx: &mut NavCtx, pos: DVec3, path: &[DVec3]) -> Option<Way> {
    let mut walked = 0.0;
    let mut from = pos;
    let mut entry: Option<(DVec3, f64)> = None;
    let mut exit = pos;
    let mut gap = 0;
    for &to in path {
        let seg = DVec3::new(to.x - from.x, 0.0, to.z - from.z);
        let len = seg.length();
        if len < 1e-3 {
            continue;
        }
        let u = seg / len;
        let right = DVec3::new(-u.z, 0.0, u.x);
        let mut s = 0.0;
        while s < len {
            let p = from + (to - from) * (s / len);
            let narrow = narrow_at(ctx, p, right);
            match (narrow, entry) {
                (true, None) => {
                    entry = Some((p, walked + s));
                    exit = p;
                    gap = 0;
                }
                (true, Some(_)) => {
                    exit = p;
                    gap = 0;
                }
                (false, Some((e, ahead))) => {
                    gap += 1;
                    if gap >= 2 {
                        return Some(Way {
                            entry: e,
                            exit,
                            ahead,
                        });
                    }
                }
                (false, None) => {}
            }
            s += SCAN_STEP_M;
            if walked + s > SCAN_M {
                return entry.map(|(e, ahead)| Way {
                    entry: e,
                    exit,
                    ahead,
                });
            }
        }
        walked += len;
        from = to;
    }
    entry.map(|(e, ahead)| Way {
        entry: e,
        exit,
        ahead,
    })
}

/// Too little footing across the way at `p` (`right` across it) for two to pass: the walkable
/// band, marched out [`ACROSS_STEP_M`] at a time to either side, is under [`NARROW_BAND_M`].
fn narrow_at(ctx: &mut NavCtx, p: DVec3, right: DVec3) -> bool {
    let probe = DVec3::new(p.x, p.y + 0.5, p.z);
    let (h0, w0) = ctx.sample(probe);
    if !w0 {
        return false;
    }
    let mut band = 0.0;
    for side in [1.0, -1.0] {
        let mut k = 1;
        while f64::from(k) * ACROSS_STEP_M <= NARROW_BAND_M {
            let q = probe + right * (side * f64::from(k) * ACROSS_STEP_M);
            let (h, w) = ctx.sample(q);
            if !w || (h - h0).abs() > 0.45 {
                break;
            }
            band += ACROSS_STEP_M;
            k += 1;
        }
        if band > NARROW_BAND_M {
            return false;
        }
    }
    band <= NARROW_BAND_M
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_coming_at_each_other_step_round_to_the_right() {
        let mut p = Passing::default();
        let (a, b) = (
            Entity::from_raw_u32(1).unwrap(),
            Entity::from_raw_u32(2).unwrap(),
        );
        p.observe(
            0.0,
            [
                (a, DVec3::ZERO, true, 1),
                (b, DVec3::new(0.0, 0.0, -4.0), true, 2),
            ]
            .into_iter(),
            std::iter::empty(),
        );
        p.observe(
            0.1,
            [
                (a, DVec3::new(0.0, 0.0, -0.13), true, 1),
                (b, DVec3::new(0.0, 0.0, -3.87), true, 2),
            ]
            .into_iter(),
            std::iter::empty(),
        );
        // a walks north (-Z); right of north is +X... (-dir.z, 0, dir.x) = (1, 0, 0).
        let v = p.steer(
            a,
            DVec3::new(0.0, 0.0, -0.13),
            Vec3::new(0.0, 0.0, -1.3),
            false,
            10.0,
        );
        assert!(v.x > 0.05, "steps to its right: {v:?}");
        assert!(v.z < -0.5, "keeps going: {v:?}");
        let n = p.steer(
            a,
            DVec3::new(0.0, 0.0, -0.13),
            Vec3::new(0.0, 0.0, -1.3),
            true,
            10.0,
        );
        assert!(
            n.x.abs() < 1e-4 && n.z > -1.3,
            "on a plank only slows: {n:?}"
        );
    }
}
