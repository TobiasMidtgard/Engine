//! Keeping out of sight on a live run (scripting-research.md §39).
//!
//! A stage can watch for the player (`{"watch": "Grey coat*", "range": 12}`: the story hears
//! `spotted` the first time one of them sees the player) and leave by another exit when they
//! get away unseen ("Get away before they see you"). The planner takes that exit by setting its
//! condition; a live run has to walk there unseen, as a player would: round behind the
//! watchers' backs, beyond their range or behind walls, waiting when the next stretch is in
//! view until they look away.
//!
//! It keeps out of sight on the move *into* a stage that will watch, too, when being seen
//! there takes another exit than the way's next move: slipping out the back while they wait at
//! the door, walking there in front of them would have them see you the moment they began to
//! watch.
//!
//! The way round is a grid search over the ground between the player and the target (A* on
//! cells a metre square, eight neighbours): a cell any watcher sees costs as much as
//! [`SEEN_COST`] metres, a step through a wall can't be taken, then the path is pulled straight
//! where the straight line stays unseen and clear (Tremblay et al.'s stealth paths search the
//! space the guards' view cones leave free; here the view is the story's own sight rule, so
//! the way round is unseen by the very test that says `spotted`). It is planned again every
//! [`REPLAN_S`] as the watchers move and turn.

use bevy_ecs::prelude::*;
use engine_core::math::{DVec3, Quat, Vec3};
use serde_json::Value as Json;

use crate::quest_sight::{AHEAD_DOT, EYE_M, PICKS, SENSE_M, WATCH_M, clear};
use crate::quest_world::{StoryWorld, player, pos_of};
use crate::story::{ExitDef, QuestBook, StageDef, named};

/// A cell seen by a watcher costs as much as this many metres of walking unseen.
pub const SEEN_COST: f64 = 40.0;
/// The way round is planned again this often (s of the run's clock).
pub const REPLAN_S: f64 = 0.5;
/// The next stretch in view and the player out of it: wait at most this long (s) for the
/// watchers to look away, then go on regardless.
pub const HOLD_S: f64 = 6.0;
/// Cells are this wide (m), unless the ground between is wider than [`MAX_CELLS`] of them.
const CELL_M: f64 = 1.0;
const MAX_CELLS: usize = 96;
/// Ground round the player and the target searched besides the line between them (m).
const MARGIN_M: f64 = 14.0;
/// Height of the ray that tells whether a step passes a wall (m over the feet).
const KNEE_M: f64 = 0.5;
/// The way round keeps this far outside what a watcher sees (m): the plan is by cells, the walk
/// by the straight lines between their centres.
const PAD_M: f64 = 0.8;

/// Someone on a watch for the player.
#[derive(Clone, Debug)]
pub struct Watcher {
    pub e: Entity,
    pub name: String,
    /// Where they stand (their position).
    pub at: DVec3,
    /// The flat direction they face.
    pub facing: DVec3,
    pub range: f64,
}

/// The people on the watches of quest `quest`'s stages now (named and in the world).
pub fn watchers(world: &mut World, quest: &str) -> Vec<Watcher> {
    let list: Vec<crate::quest_do::Standing> = {
        let book = world.get_resource::<QuestBook>();
        let sw = world.get_resource::<StoryWorld>();
        sw.map(|w| {
            w.watches
                .iter()
                .filter(|st| st.quest == quest && crate::quest_errands::wanted(book, sw, st))
                .cloned()
                .collect()
        })
        .unwrap_or_default()
    };
    let mut out = Vec::new();
    for st in list {
        let range = st
            .action
            .get("range")
            .and_then(Json::as_f64)
            .unwrap_or(WATCH_M);
        if let Some(e) = named(world, &st.name) {
            out.extend(watcher(world, e, &st.name, range));
        }
    }
    out
}

/// The people stages `to` of quest `quest` will set watching once they begin (their `watch`
/// steps), as they stand now, for a move into them: only for a stage that being seen leaves
/// by another exit than the way's next move (to `then`).
pub fn watchers_ahead(
    world: &mut World,
    quest: &str,
    to: &[String],
    then: &[String],
) -> Vec<Watcher> {
    let mut want: Vec<(String, f64)> = Vec::new();
    if let Some(def) = world.resource::<QuestBook>().def(quest) {
        for stage in def.stages.iter().filter(|s| to.contains(&s.id)) {
            let caught = caught_by(stage);
            if caught.is_empty() || caught.iter().any(|x| x.to.iter().any(|t| then.contains(t))) {
                continue;
            }
            for a in &stage.actions {
                if let Some(who) = a.get("watch").and_then(Json::as_str) {
                    let range = a.get("range").and_then(Json::as_f64).unwrap_or(WATCH_M);
                    want.push((who.to_string(), range));
                }
            }
        }
    }
    let mut out: Vec<Watcher> = Vec::new();
    for (who, range) in want {
        for (e, name) in crate::quest_errands::people(world, quest, &who) {
            if !out.iter().any(|w| w.e == e) {
                out.extend(watcher(world, e, &name, range));
            }
        }
    }
    out
}

/// Someone where they stand and facing as they face now.
fn watcher(world: &mut World, e: Entity, name: &str, range: f64) -> Option<Watcher> {
    let at = pos_of(world, e)?;
    let rot = crate::cutscene::world_pose(world, e).map_or(Quat::IDENTITY, |t| t.rotation);
    Some(Watcher {
        e,
        name: name.to_string(),
        at,
        facing: (rot * -Vec3::Z).as_dvec3().with_y(0.0).normalize_or_zero(),
        range,
    })
}

/// A stage's exits that being seen takes (`happened("spotted", …)`).
fn caught_by(stage: &StageDef) -> Vec<&ExitDef> {
    stage
        .next
        .iter()
        .filter(|x| x.when.as_deref().is_some_and(|w| w.contains("\"spotted\"")))
        .collect()
}

/// Whether `w` would see the player standing at `p` (the player's position): the story's own
/// rule ([`crate::quest_sight::sees_player`]): within range, ahead or within 2 m, one pick
/// clear from their eyes.
pub fn sees(world: &World, w: &Watcher, p: DVec3, me: Option<Entity>) -> bool {
    sees_within(world, w, p, me, 0.0)
}

/// [`sees`], with what they see grown by `pad` metres all round (its range, the edges of what
/// is ahead and the 2 m round them).
fn sees_within(world: &World, w: &Watcher, p: DVec3, me: Option<Entity>, pad: f64) -> bool {
    let eye = w.at + DVec3::Y * EYE_M;
    let mut ignore = vec![w.e];
    ignore.extend(me);
    let half = AHEAD_DOT.acos();
    PICKS.iter().any(|h| {
        let to = p + DVec3::Y * *h - eye;
        let d = to.length();
        if d > w.range + pad {
            return false;
        }
        let side = to.with_y(0.0);
        let off = side
            .normalize_or_zero()
            .dot(w.facing)
            .clamp(-1.0, 1.0)
            .acos()
            - half;
        let ahead =
            off < 0.0 || (off < std::f64::consts::FRAC_PI_2 && side.length() * off.sin() < pad);
        (ahead || d <= SENSE_M + pad) && clear(world, eye, p + DVec3::Y * *h, &ignore)
    })
}

/// Who of `ws` would see the player at `p`.
pub fn seen_by(world: &World, ws: &[Watcher], p: DVec3, me: Option<Entity>) -> Vec<String> {
    ws.iter()
        .filter(|w| sees(world, w, p, me))
        .map(|w| w.name.clone())
        .collect()
}

/// A way to somewhere out of the watchers' sight.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Route {
    /// The corners to walk to, in order; the last is the target.
    pub points: Vec<DVec3>,
    /// Its length (m), and how much of it is in someone's sight (m).
    pub length: f64,
    pub seen_m: f64,
}

/// The way from `from` to within `near` of `to` that keeps out of `ws`'s sight where it can (see
/// the module docs): it ends at `to`, or where within `near` of it is out of their sight. With
/// nobody watching, the straight line to `to`.
pub fn route(
    world: &World,
    from: DVec3,
    to: DVec3,
    near: f64,
    ws: &[Watcher],
    me: Option<Entity>,
) -> Route {
    let straight = Route {
        points: vec![to],
        length: flat(from, to),
        seen_m: 0.0,
    };
    if ws.is_empty() {
        return straight;
    }
    // The grid: the box round both ends and every watcher near the line, with a margin.
    let mut lo = from.min(to);
    let mut hi = from.max(to);
    for w in ws {
        if dist_to_segment(w.at, from, to) < w.range + MARGIN_M {
            lo = lo.min(w.at);
            hi = hi.max(w.at);
        }
    }
    lo -= DVec3::splat(MARGIN_M);
    hi += DVec3::splat(MARGIN_M);
    let cell = CELL_M.max((hi.x - lo.x).max(hi.z - lo.z) / MAX_CELLS as f64);
    let nx = (((hi.x - lo.x) / cell).ceil() as usize).max(1);
    let nz = (((hi.z - lo.z) / cell).ceil() as usize).max(1);
    let y_at = |x: f64, z: f64| {
        // The ground between the ends, as a slope from one to the other.
        let d = to - from;
        let len2 = d.x * d.x + d.z * d.z;
        let t = if len2 < 1e-9 {
            0.0
        } else {
            (((x - from.x) * d.x + (z - from.z) * d.z) / len2).clamp(0.0, 1.0)
        };
        from.y + (to.y - from.y) * t
    };
    let centre = |i: usize| {
        let (ix, iz) = (i % nx, i / nx);
        let x = lo.x + (ix as f64 + 0.5) * cell;
        let z = lo.z + (iz as f64 + 0.5) * cell;
        DVec3::new(x, y_at(x, z), z)
    };
    let index = |p: DVec3| {
        let ix = (((p.x - lo.x) / cell).floor().max(0.0) as usize).min(nx - 1);
        let iz = (((p.z - lo.z) / cell).floor().max(0.0) as usize).min(nz - 1);
        iz * nx + ix
    };
    let n = nx * nz;
    let mut seen: Vec<Option<bool>> = vec![None; n];
    let mut seen_at = |i: usize| -> bool {
        *seen[i].get_or_insert_with(|| {
            ws.iter()
                .any(|w| sees_within(world, w, centre(i), me, PAD_M))
        })
    };
    let (start, target) = (index(from), index(to));
    // Ends: the target's cell, or one within `near` of it (a little inside).
    let inside = (near - 0.3).max(0.0);
    let is_end = |i: usize| i == target || flat(centre(i), to) <= inside;
    let left = |p: DVec3| (flat(p, to) - inside).max(0.0);
    // A* (costs in metres; a seen cell adds SEEN_COST): the first end taken is the cheapest.
    let mut cost = vec![f64::INFINITY; n];
    let mut came = vec![usize::MAX; n];
    let mut open = std::collections::BinaryHeap::new();
    cost[start] = 0.0;
    open.push(Open(left(from), start));
    let mut goal = None;
    while let Some(Open(_, i)) = open.pop() {
        if is_end(i) {
            goal = Some(i);
            break;
        }
        let here = centre(i);
        let (ix, iz) = ((i % nx) as i64, (i / nx) as i64);
        for (dx, dz) in [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
        ] {
            let (jx, jz) = (ix + dx, iz + dz);
            if jx < 0 || jz < 0 || jx >= nx as i64 || jz >= nz as i64 {
                continue;
            }
            let j = jz as usize * nx + jx as usize;
            let there = centre(j);
            let step = flat(here, there);
            let extra = if seen_at(j) { SEEN_COST * cell } else { 0.0 };
            let c = cost[i] + step + extra;
            if c >= cost[j] {
                continue;
            }
            if !clear(
                world,
                here + DVec3::Y * KNEE_M,
                there + DVec3::Y * KNEE_M,
                &me.into_iter().collect::<Vec<_>>(),
            ) {
                continue;
            }
            cost[j] = c;
            came[j] = i;
            open.push(Open(c + left(there), j));
        }
    }
    let Some(goal) = goal else {
        return straight;
    };
    let mut cells = vec![goal];
    while let Some(&last) = cells.last() {
        if last == start {
            break;
        }
        cells.push(came[last]);
    }
    cells.reverse();
    // The path's corners: from the player through the cells' centres to the target (or the
    // end cell's centre, near it).
    let mut path: Vec<DVec3> = vec![from];
    path.extend(cells.iter().skip(1).map(|&i| centre(i)));
    if goal == target
        && let Some(last) = path.last_mut()
    {
        *last = to;
    }
    if path.len() == 1 {
        path.push(to);
    }
    // Pulled straight where the straight line stays out of sight and clear of walls.
    let ok = |a: DVec3, b: DVec3, seen: &mut dyn FnMut(usize) -> bool| {
        let len = flat(a, b);
        let samples = (len / (cell * 0.5)).ceil().max(1.0) as usize;
        let a_seen = seen(index(a));
        (1..samples).all(|k| {
            let p = a.lerp(b, k as f64 / samples as f64);
            a_seen || !seen(index(p))
        }) && clear(
            world,
            a + DVec3::Y * KNEE_M,
            b + DVec3::Y * KNEE_M,
            &me.into_iter().collect::<Vec<_>>(),
        )
    };
    let mut points = Vec::new();
    let mut i = 0;
    while i + 1 < path.len() {
        let mut j = path.len() - 1;
        while j > i + 1 && !ok(path[i], path[j], &mut seen_at) {
            j -= 1;
        }
        points.push(path[j]);
        i = j;
    }
    let mut length = 0.0;
    let mut seen_m = 0.0;
    let mut prev = from;
    for &p in &points {
        let len = flat(prev, p);
        length += len;
        let samples = (len / (cell * 0.5)).ceil().max(1.0) as usize;
        for k in 1..=samples {
            let q = prev.lerp(p, k as f64 / samples as f64);
            if ws.iter().any(|w| sees(world, w, q, me)) {
                seen_m += len / samples as f64;
            }
        }
        prev = p;
    }
    Route {
        points,
        length,
        seen_m,
    }
}

/// Whether a live run making a move of quest `quest` from stage `from` to `to` should keep out
/// of sight: someone watches for the player, the stage has an exit being seen takes, and the
/// move's exit isn't that one (a way where they find you walks straight up to them).
pub fn wanted(world: &mut World, quest: &str, from: &str, to: &[String]) -> bool {
    if watchers(world, quest).is_empty() {
        return false;
    }
    let Some(def) = world.resource::<QuestBook>().def(quest) else {
        return false;
    };
    let Some(stage) = def.stages.iter().find(|s| s.id == from) else {
        return false;
    };
    let caught = caught_by(stage);
    !caught.is_empty() && !caught.iter().any(|x| x.to.iter().any(|t| to.contains(t)))
}

/// The player's entity, for rays that mustn't stop on them.
pub fn me(world: &mut World) -> Option<Entity> {
    player(world)
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    (b - a).with_y(0.0).length()
}

fn dist_to_segment(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let ab = (b - a).with_y(0.0);
    let ap = (p - a).with_y(0.0);
    let t = if ab.length_squared() < 1e-9 {
        0.0
    } else {
        (ap.dot(ab) / ab.length_squared()).clamp(0.0, 1.0)
    };
    (ap - ab * t).length()
}

/// An open cell for A*: the least estimate first.
#[derive(PartialEq)]
struct Open(f64, usize);

impl Eq for Open {}

impl Ord for Open {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        other.0.total_cmp(&self.0).then(other.1.cmp(&self.1))
    }
}

impl PartialOrd for Open {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
