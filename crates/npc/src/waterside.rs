//! Life at the water's edge: townsfolk with time on their hands go down to the water.
//!
//! On a dry, mild day someone with free time (a wander block) and water within [`SEEK_M`] goes down
//! to the edge for a spell, about half of them on a given day (a hash of who and the day, not
//! the mind's dice). The grown folk fish, a line over the water (animation param `fish`; now
//! and then a bite, trigger `reel`, and some bites land a fish, story word `catch`), or sit at
//! the edge looking out over it (`sit_edge`). Children skip stones (trigger `throw` every few
//! seconds, story word `skip` with how many times it bounced). Each keeps [`APART_M`] from the
//! next along the edge, facing out over the water. A spell lasts a while of game time, then
//! they go back to their wandering; rain, the end of their free time or anything more pressing
//! ends it at once.
//!
//! The edge is found from the ground and the water: a walkable place with water at least
//! [`MIN_DEPTH_M`] deep [`OUT_M`] out from it, below the place, so a bank, a quay or the end
//! of a pier. It is worked out once per [`TILE_M`] tile on a meter lattice, a few tiles a
//! step ([`TILES_PER_STEP`]), and kept.
//!
//! Angling from the bank, stone skipping and sitting by the water are the riverside pastimes
//! of Bruegel's and Avercamp's village scenes and of Izaak Walton's Compleat Angler (1653),
//! where a day's fishing is mostly waiting with now and then a bite.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use engine_core::math::{DVec2, DVec3, Vec3};
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::days::{Activity, Around, Want};

/// How far a free one goes to the water, meters.
pub const SEEK_M: f64 = 45.0;
/// Two at the edge keep at least this far apart, meters.
pub const APART_M: f64 = 2.4;
/// Water this far out from the place one stands, meters.
pub const OUT_M: f64 = 0.9;
/// How deep it must be there, meters.
pub const MIN_DEPTH_M: f64 = 0.25;
/// The edge is worked out on tiles this wide, meters (a 1 m lattice).
pub const TILE_M: f64 = 16.0;
/// Tiles worked out a step at most.
pub const TILES_PER_STEP: usize = 2;
/// One in a hundred who go to the water on a given day.
pub const GO_PERCENT: u64 = 50;
/// A spell at the water, game hours.
pub const SPELL_H: [f64; 2] = [0.4, 1.2];
/// Between bites, seconds; one in this many bites lands a fish.
pub const BITE_S: [f64; 2] = [25.0, 70.0];
pub const LANDS_ONE_IN: u64 = 3;
/// Between throws, seconds.
pub const THROW_S: [f64; 2] = [3.5, 7.0];
/// At the edge within this, meters (then the pastime starts).
pub const THERE_M: f64 = 0.7;

/// What one does at the water.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pastime {
    Fish,
    Sit,
    Skip,
}

impl Pastime {
    /// The animation param held while at it.
    pub fn param(self) -> &'static str {
        match self {
            Pastime::Fish => "fish",
            Pastime::Sit => "sit_edge",
            Pastime::Skip => "skip",
        }
    }
}

/// A place at the edge: where one stands and the way out over the water.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edge {
    pub at: DVec3,
    pub out: Vec3,
}

/// One at the water.
#[derive(Debug, Clone, PartialEq)]
pub struct Spell {
    pub who: Entity,
    pub pastime: Pastime,
    pub edge: Edge,
    /// Game hour (total) it ends.
    pub until_h: f64,
    /// World time of the next bite or throw.
    next: f64,
    /// Bites or throws so far.
    count: u64,
    /// At the edge (the pastime has started).
    there: bool,
}

/// One with free time out of doors, as the residents' step sees them.
pub(crate) struct Free {
    pub who: Entity,
    pub pos: DVec3,
    pub id: String,
    pub child: bool,
}

/// Everyone at the water and the edges worked out so far.
#[derive(Resource, Debug, Default)]
pub struct Waterside {
    /// Nobody goes down to the water (tests and films that want the meadow without it).
    pub quiet: bool,
    pub spells: Vec<Spell>,
    /// Edges per tile (worked out), by tile.
    tiles: HashMap<(i32, i32), Vec<Edge>>,
    /// Who has had today's spell: (who, day).
    had: Vec<(Entity, u64)>,
    /// Whose params to clear (left the water this step).
    left: Vec<Entity>,
    /// Bites and throws this step, for animation triggers: (who, trigger).
    pub(crate) triggers: Vec<(Entity, &'static str)>,
}

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn between(h: u64, [lo, hi]: [f64; 2]) -> f64 {
    lo + (hi - lo) * (h % 10_000) as f64 / 10_000.0
}

fn tile_of(p: DVec3) -> (i32, i32) {
    ((p.x / TILE_M).floor() as i32, (p.z / TILE_M).floor() as i32)
}

/// The tiles whose edges someone at `p` could walk to, with how far their middles are.
fn reach(p: DVec3) -> impl Iterator<Item = ((i32, i32), f64)> {
    let r = (SEEK_M / TILE_M).ceil() as i32;
    let (tx, tz) = tile_of(p);
    (-r..=r)
        .flat_map(move |dx| (-r..=r).map(move |dz| (tx + dx, tz + dz)))
        .filter_map(move |t| {
            let d = DVec2::new(
                (t.0 as f64 + 0.5) * TILE_M - p.x,
                (t.1 as f64 + 0.5) * TILE_M - p.z,
            )
            .length();
            (d <= SEEK_M + TILE_M * 0.71).then_some((t, d))
        })
}

impl Waterside {
    /// Who is at (or on the way to) the water.
    pub fn of(&self, who: Entity) -> Option<&Spell> {
        self.spells.iter().find(|s| s.who == who)
    }

    /// The edges worked out so far (every tile's).
    pub fn edges(&self) -> impl Iterator<Item = &Edge> {
        self.tiles.values().flatten()
    }

    /// Those who left the water this step (their params go back to rest).
    pub(crate) fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    /// Work out the edge of one tile: `walkable(p)` gives the ground and whether one can
    /// stand there, `deep(p)` how deep the water is at `p` and its surface height.
    fn work_out(
        tile: (i32, i32),
        walkable: &mut impl FnMut(DVec3) -> Option<f64>,
        deep: &impl Fn(DVec3) -> Option<(f64, f64)>,
    ) -> Vec<Edge> {
        let mut out = Vec::new();
        let n = TILE_M as i32;
        let dirs = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)];
        for i in 0..n {
            for j in 0..n {
                let x = tile.0 as f64 * TILE_M + i as f64 + 0.5;
                let z = tile.1 as f64 * TILE_M + j as f64 + 0.5;
                let Some(h) = walkable(DVec3::new(x, 0.0, z)) else {
                    continue;
                };
                let here = DVec3::new(x, h, z);
                // Water close out from here, below it: the edge. The way out is the mean of
                // the wet sides.
                let mut sum = DVec2::ZERO;
                for (dx, dz) in dirs {
                    let q = here + DVec3::new(dx, 0.0, dz) * OUT_M;
                    if let Some((depth, surface)) = deep(q)
                        && depth >= MIN_DEPTH_M
                        && surface < h + 0.3
                        && walkable(q).is_none_or(|g| g < h - 0.5)
                    {
                        sum += DVec2::new(dx, dz);
                    }
                }
                if sum.length() > 0.5 {
                    let d = sum.normalize();
                    out.push(Edge {
                        at: here,
                        out: Vec3::new(d.x as f32, 0.0, d.y as f32),
                    });
                }
            }
        }
        out
    }

    /// The step: work out a few tiles near the free, start spells, end them, bites and throws.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tend(
        &mut self,
        free: &[Free],
        now: f64,
        hour_total: f64,
        day: u64,
        dry: bool,
        walkable: &mut impl FnMut(DVec3) -> Option<f64>,
        deep: &impl Fn(DVec3) -> Option<(f64, f64)>,
        events: &mut Vec<StoryEvent>,
    ) {
        self.triggers.clear();
        // Spells end: out of free time, rain, or time up.
        let mut left = Vec::new();
        self.spells.retain(|s| {
            let keep =
                !self.quiet && dry && hour_total < s.until_h && free.iter().any(|f| f.who == s.who);
            if !keep {
                left.push(s.who);
            }
            keep
        });
        self.left.extend(left);
        self.had.retain(|h| h.1 == day);
        if self.quiet || !dry || free.is_empty() {
            return;
        }
        // The tiles the free could reach, nearest first, a few a step.
        let mut want: Vec<((i32, i32), f64)> = Vec::new();
        for f in free {
            if self.had.iter().any(|h| h.0 == f.who)
                || mix((&f.id, day, "water")) % 100 >= GO_PERCENT
            {
                continue;
            }
            want.extend(reach(f.pos).filter(|(t, _)| !self.tiles.contains_key(t)));
        }
        want.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        want.dedup_by_key(|w| w.0);
        for (t, _) in want.into_iter().take(TILES_PER_STEP) {
            let edges = Self::work_out(t, walkable, deep);
            self.tiles.insert(t, edges);
        }
        // Start spells for those whose tiles are all worked out.
        for f in free {
            if self.of(f.who).is_some()
                || self.had.iter().any(|h| h.0 == f.who)
                || mix((&f.id, day, "water")) % 100 >= GO_PERCENT
            {
                continue;
            }
            if !reach(f.pos).all(|(t, _)| self.tiles.contains_key(&t)) {
                continue;
            }
            self.had.push((f.who, day));
            let taken: Vec<DVec3> = self.spells.iter().map(|s| s.edge.at).collect();
            let best = self
                .edges()
                .filter(|e| {
                    DVec2::new(e.at.x - f.pos.x, e.at.z - f.pos.z).length() <= SEEK_M
                        && taken
                            .iter()
                            .all(|t| DVec2::new(t.x - e.at.x, t.z - e.at.z).length() >= APART_M)
                })
                .min_by(|a, b| {
                    let da = DVec2::new(a.at.x - f.pos.x, a.at.z - f.pos.z).length();
                    let db = DVec2::new(b.at.x - f.pos.x, b.at.z - f.pos.z).length();
                    // A little spread by who it is, so a crowd doesn't all want one spot.
                    let ja =
                        (mix((&f.id, a.at.x.to_bits(), a.at.z.to_bits())) % 400) as f64 / 100.0;
                    let jb =
                        (mix((&f.id, b.at.x.to_bits(), b.at.z.to_bits())) % 400) as f64 / 100.0;
                    (da + ja).total_cmp(&(db + jb))
                })
                .copied();
            let Some(edge) = best else {
                continue;
            };
            let h = mix((&f.id, day, "pastime"));
            let pastime = if f.child {
                Pastime::Skip
            } else if h % 100 < 60 {
                Pastime::Fish
            } else {
                Pastime::Sit
            };
            self.spells.push(Spell {
                who: f.who,
                pastime,
                edge,
                until_h: hour_total + between(h >> 8, SPELL_H),
                next: f64::INFINITY,
                count: 0,
                there: false,
            });
            events.push(StoryEvent {
                kind: "waterside".into(),
                actor: Some(f.who),
                item: match pastime {
                    Pastime::Fish => "fish",
                    Pastime::Sit => "sit",
                    Pastime::Skip => "skip",
                }
                .into(),
                ..Default::default()
            });
        }
        // Bites and throws.
        for s in &mut self.spells {
            if !s.there || now < s.next {
                continue;
            }
            let h = mix((s.edge.at.x.to_bits(), s.edge.at.z.to_bits(), s.count, day));
            match s.pastime {
                Pastime::Fish => {
                    self.triggers.push((s.who, "reel"));
                    if h % LANDS_ONE_IN == 0 {
                        events.push(StoryEvent {
                            kind: "catch".into(),
                            actor: Some(s.who),
                            item: "fish".into(),
                            amount: 1.0,
                            ..Default::default()
                        });
                    }
                    s.next = now + between(h >> 8, BITE_S);
                }
                Pastime::Skip => {
                    self.triggers.push((s.who, "throw"));
                    events.push(StoryEvent {
                        kind: "skip".into(),
                        actor: Some(s.who),
                        amount: (1 + (h >> 4) % 7) as f64,
                        ..Default::default()
                    });
                    s.next = now + between(h >> 8, THROW_S);
                }
                Pastime::Sit => s.next = f64::INFINITY,
            }
            s.count += 1;
        }
    }
}

/// What one at the water wants this step: to stand at its place on the edge facing out, at
/// its pastime once there.
pub(crate) fn waterside_want(
    w: &mut Waterside,
    a: &Around,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let s = w.spells.iter_mut().find(|s| s.who == a.me)?;
    let near = DVec2::new(s.edge.at.x - a.pos.x, s.edge.at.z - a.pos.z).length() < THERE_M;
    if near && !s.there {
        s.there = true;
        // The first bite or throw a little after settling.
        s.next = a.now
            + match s.pastime {
                Pastime::Fish => 8.0,
                Pastime::Skip => 1.5,
                Pastime::Sit => f64::INFINITY,
            };
    }
    if let Some(an) = anim {
        let v = if s.there { 1.0 } else { 0.0 };
        let p = s.pastime.param();
        if an.values.get(p).copied().unwrap_or(0.0) != v {
            an.set(p, v);
        }
    }
    Some(Want {
        activity: Activity::Waterside,
        at: Some(s.edge.at),
        facing: Some(s.edge.out),
        look: Some(s.edge.at + s.edge.out.as_dvec3() * 6.0 + DVec3::Y * 0.6),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bank_along_a_pond_is_an_edge_facing_out_over_it() {
        // Ground to x 10, a pond beyond, 1.2 m deep.
        let mut walkable = |p: DVec3| (p.x < 10.0).then_some(0.0);
        let deep = |p: DVec3| (p.x >= 10.0).then_some((1.2, -0.1));
        let edges = Waterside::work_out((0, 0), &mut walkable, &deep);
        assert!(!edges.is_empty());
        for e in &edges {
            assert!(e.at.x > 8.9 && e.at.x < 10.0, "{e:?}");
            assert!(e.out.x > 0.99, "{e:?}");
        }
        assert_eq!(edges.len(), 16, "one a meter along the bank");
    }
}
