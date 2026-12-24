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
//! **Bathing.** On a warm, dry day ([`BATHE_C`]; or [`Waterside::warm`]) a free one whose edge
//! has deep, open water before it ([`SWIM_DEPTH_M`]) may go in instead, the children most
//! ([`BATHE_CHILD_IN_100`], the grown [`BATHE_GROWN_IN_100`]), choosing an edge near others
//! already bathing. It jumps in off the edge (trigger `parkour.jump`, a dash out over the water,
//! the fall), swims from place to place in the open water before the edge (the movement
//! module floats it and says `Swim`, so the body treads water when it stops and swims
//! breaststroke between: [`SWIM_PACE`]), now and then calling to the rest to come in
//! ([`BarkLine::ComeOnIn`](crate::bark::BarkLine::ComeOnIn)), and after a while
//! ([`BATHE_S`]) swims back and climbs out up a ladder at the edge (param `climb`,
//! [`CLIMB_S`]), then sits on the edge to dry ([`DRY_S`]) before going. Rain, the end of its
//! free time or a fright bring it out first, never leave it in the water. Each splash in and
//! each stroke disturbs the water for the water module ([`Waterside::splashes`]).
//!
//! **A drink on the way.** In the heat of a warm day ([`DRINK_C`], [`DRINK_H`]; or
//! [`Waterside::warm`]) one walking on its business past a low bank ([`DRINK_SEEK_M`]), where
//! the water lies a hand's depth below the ground ([`BANK_DROP_M`]), may turn aside to it, the
//! children most ([`DRINK_CHILD_IN_100`], the grown [`DRINK_GROWN_IN_100`]), once a day. It
//! stands [`BANK_BACK_M`] back from the water facing it, kneels (param `kneel_water`), drinks
//! from its cupped hands (trigger `drink_from_hands`), drinks again or splashes its face
//! (`splash_face`), each scoop a ripple, gets up and goes on its way. A bank is worked out with
//! the edges: walkable and dry, the water's edge a little ahead and its surface just below.
//!
//! Angling from the bank, stone skipping and sitting by the water are the riverside pastimes
//! of Bruegel's and Avercamp's village scenes and of Izaak Walton's Compleat Angler (1653),
//! where a day's fishing is mostly waiting with now and then a bite. Bathing off the quay or
//! the bank was every town child's summer (Bruegel's *Children's Games*, 1560, has them
//! swimming in the river; Seurat's *Bathers at Asnières*, 1884): breaststroke was how anyone
//! swam until the crawl came in after 1900 (Nicholas Orme, *Early British Swimming*, 1983).
//! A drink from the hands at a stream was every traveller's and field hand's on a hot day
//! (Bruegel's *The Harvesters*, 1565, has its reapers at their noon rest; Judges 7:5-6 sets
//! those who knelt to drink against those who lapped from their hands).

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use engine_core::prelude::*;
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
/// Bathing: warm enough (felt, °C) ...
pub const BATHE_C: f32 = 20.0;
/// ... and water this deep (m) where it swims, and how many in a hundred go in.
pub const SWIM_DEPTH_M: f64 = 1.4;
pub const BATHE_CHILD_IN_100: u64 = 70;
pub const BATHE_GROWN_IN_100: u64 = 25;
/// The places it swims to: this far out from the edge (m) and along it either way, clear of
/// any deck by this much.
pub const SWIM_OUT_M: [f64; 2] = [2.6, 7.5];
pub const SWIM_ALONG_M: f64 = 5.5;
pub const SWIM_CLEAR_M: f64 = 1.3;
/// An edge this near another bather's is as good as one this much nearer (m): they bathe
/// together.
pub const TOGETHER_M: f64 = 12.0;
/// It jumps out this far (m), and is given up on if not in the water after this (s).
pub const JUMP_M: f64 = 1.7;
pub const JUMP_MOST_S: f64 = 4.0;
/// In this long (s, by lot), stopping to tread water this long (s) at each place.
pub const BATHE_S: [f64; 2] = [150.0, 360.0];
pub const TREAD_S: [f64; 2] = [3.0, 9.0];
/// Its pace in the water (of the movement module's swimming top speed): breaststroke.
pub const SWIM_PACE: [f32; 2] = [0.45, 0.8];
/// The ladder's foot out from the edge (m), the climb (s), and the sit to dry after (s).
pub const LADDER_OUT_M: f64 = 1.05;
pub const CLIMB_S: f64 = 2.4;
pub const DRY_S: [f64; 2] = [50.0, 140.0];
/// A stroke disturbs the water this often (s).
pub const STROKE_S: f64 = 0.9;

/// Warm enough to stop for a drink on the way (felt, °C).
pub const DRINK_C: f32 = 19.0;
/// The heat of the day, when walkers stop to drink (hours).
pub const DRINK_H: [f64; 2] = [9.5, 17.5];
/// One on its way within this of a low bank may stop at it (m).
pub const DRINK_SEEK_M: f64 = 9.0;
/// One in a hundred who stop to drink on a warm day, child or grown.
pub const DRINK_CHILD_IN_100: u64 = 55;
pub const DRINK_GROWN_IN_100: u64 = 35;
/// Two drinking keep this far apart along the bank (m).
pub const DRINK_APART_M: f64 = 1.4;
/// The water begins this far before one kneeling at a bank, so the cupped hands dip in about
/// half a meter ahead (m).
pub const BANK_BACK_M: f64 = 0.3;
/// The water's surface at most this far below a bank, for hands to reach it kneeling (m).
pub const BANK_DROP_M: f64 = 0.25;
/// Kneeling down, a drink, a splash, getting up (s), as the clips play them.
pub const KNEEL_DOWN_S: f64 = 1.9;
pub const DRINK_S: f64 = 4.6;
pub const SPLASH_S: f64 = 4.2;
pub const KNEEL_UP_S: f64 = 1.8;
/// The hands go into the water this long after a drink or splash begins (s).
pub const SCOOP_AT_S: f64 = 0.95;

/// What one does at the water.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pastime {
    Fish,
    Sit,
    Skip,
    Bathe,
    /// Knelt at a bank for a drink, on the way somewhere.
    Drink,
}

impl Pastime {
    /// The animation param held while at it.
    pub fn param(self) -> &'static str {
        match self {
            Pastime::Fish => "fish",
            Pastime::Sit => "sit_edge",
            Pastime::Skip => "skip",
            Pastime::Bathe => "sit_edge",
            Pastime::Drink => "kneel_water",
        }
    }
}

/// Where a bather is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Going to the edge.
    ToEdge,
    /// Jumped in, in the air.
    Jump,
    /// In the water.
    Swim,
    /// Swimming back to the ladder.
    Back,
    /// Up the ladder.
    Climb,
    /// Sat on the edge to dry.
    Dry,
}

/// A bather's time in the water.
#[derive(Debug, Clone, PartialEq)]
pub struct Bath {
    pub stage: Stage,
    /// The places it swims to, on the surface, and which it is making for.
    pub ways: Vec<DVec3>,
    pub way: usize,
    pub pace: f32,
    /// Treading water until then; out of the water from then; dry then.
    pub tread_until: f64,
    pub out_at: f64,
    pub dry_until: f64,
    /// Into this stage when.
    pub since: f64,
    /// Seconds in the water it was given (by lot).
    pub stay_s: f64,
    last_stroke: f64,
    called: u32,
}

impl Bath {
    pub fn in_water(&self) -> bool {
        matches!(
            self.stage,
            Stage::Jump | Stage::Swim | Stage::Back | Stage::Climb
        )
    }
}

/// How the mover moves a bather this step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum SwimCtl {
    /// Off the edge toward here.
    Dash(DVec3),
    /// Swim this way (unit or zero), at this pace, facing this way.
    Swim { dir: Vec3, pace: f32, face: Vec3 },
    /// Placed: up the ladder.
    Hold { at: DVec3, yaw: f32, climb: bool },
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
    /// Bathing: its time in the water.
    pub bath: Option<Bath>,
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
    /// Low banks to drink at per tile (worked out with the edges): where one kneels, the way
    /// to the water.
    banks: HashMap<(i32, i32), Vec<Edge>>,
    /// Who has had today's drink: (who, day).
    drank: Vec<(Entity, u64)>,
    /// Stop to drink (when warm, in the day's heat, by a bank) this many in a hundred; `None`:
    /// by [`DRINK_CHILD_IN_100`] / [`DRINK_GROWN_IN_100`].
    pub drink_in_100: Option<u64>,
    /// Who has had today's spell: (who, day).
    had: Vec<(Entity, u64)>,
    /// Whose params to clear (left the water this step).
    left: Vec<Entity>,
    /// Bites and throws this step, for animation triggers: (who, trigger).
    pub(crate) triggers: Vec<(Entity, &'static str)>,
    /// Warm enough to bathe whatever the weather says (`Some(true)`), never (`Some(false)`);
    /// `None`: by [`BATHE_C`].
    pub warm: Option<bool>,
    /// Bathe (when warm, at a deep edge) this many in a hundred, child or grown; `None`: by
    /// [`BATHE_CHILD_IN_100`] / [`BATHE_GROWN_IN_100`].
    pub bathe_in_100: Option<u64>,
    /// Seconds each bather stays in; `None`: by [`BATHE_S`].
    pub bathe_s: Option<f64>,
    /// The water disturbed this step (where, velocity, radius m, mass kg): splashes in, strokes.
    pub splashes: Vec<(DVec3, Vec3, f32, f32)>,
    /// Bathers' calls this step.
    pub said: Vec<(Entity, DVec3, crate::bark::BarkLine)>,
    /// The ladders drawn at the bathing edges (edge, ladder).
    ladders: Vec<(DVec3, Entity)>,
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
    reach_within(p, SEEK_M)
}

/// The tiles within `m` of `p`, with how far their middles are.
fn reach_within(p: DVec3, m: f64) -> impl Iterator<Item = ((i32, i32), f64)> {
    let r = (m / TILE_M).ceil() as i32;
    let (tx, tz) = tile_of(p);
    (-r..=r)
        .flat_map(move |dx| (-r..=r).map(move |dz| (tx + dx, tz + dz)))
        .filter_map(move |t| {
            let d = DVec2::new(
                (t.0 as f64 + 0.5) * TILE_M - p.x,
                (t.1 as f64 + 0.5) * TILE_M - p.z,
            )
            .length();
            (d <= m + TILE_M * 0.71).then_some((t, d))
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

    /// The low banks to drink at worked out so far (every tile's).
    pub fn banks(&self) -> impl Iterator<Item = &Edge> {
        self.banks.values().flatten()
    }

    /// Where one knelt at a bank to drink is held, once there (where, facing the water).
    pub(crate) fn kneel_at(&self, who: Entity, pos: DVec3) -> Option<(DVec3, DVec3)> {
        let s = self.of(who)?;
        (s.pastime == Pastime::Drink
            && s.there
            && DVec2::new(s.edge.at.x - pos.x, s.edge.at.z - pos.z).length() < THERE_M + 0.3)
            .then_some((s.edge.at, s.edge.out.as_dvec3()))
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
    ) -> (Vec<Edge>, Vec<Edge>) {
        let mut out = Vec::new();
        let mut banks = Vec::new();
        let wet = |p: DVec3| deep(p).is_some_and(|(d, _)| d >= 0.02);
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
                if let Some(b) = Self::bank(here, walkable, deep, &wet)
                    && banks
                        .iter()
                        .all(|o: &Edge| DVec2::new(o.at.x - b.at.x, o.at.z - b.at.z).length() > 0.5)
                {
                    banks.push(b);
                }
            }
        }
        (out, banks)
    }

    /// A low bank near `here` (walkable, dry): water a little ahead, its surface a little below
    /// the ground, deep enough to scoop; the place to kneel [`BANK_BACK_M`] back from where the
    /// water begins, found by walking out from `here` toward it.
    fn bank(
        here: DVec3,
        walkable: &mut impl FnMut(DVec3) -> Option<f64>,
        deep: &impl Fn(DVec3) -> Option<(f64, f64)>,
        wet: &impl Fn(DVec3) -> bool,
    ) -> Option<Edge> {
        if wet(here) {
            return None;
        }
        // Toward the water nearest (straight at it, not slantwise at a corner).
        let (d, begins) = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)]
            .into_iter()
            .filter_map(|(dx, dz)| {
                let d = DVec3::new(dx, 0.0, dz);
                (1..=15)
                    .map(|k| k as f64 * 0.1)
                    .find(|&t| wet(here + d * t))
                    .map(|t| (d, t))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        let at = here + d * (begins - BANK_BACK_M);
        // On the ground itself (the walkable lip may be the water's surface over a wet bed).
        let g = walkable(at)?;
        let g = deep(at).map_or(g, |(depth, surface)| g.max(surface - depth));
        let at = DVec3::new(at.x, g, at.z);
        let low = deep(at + d * 0.55)
            .is_some_and(|(depth, s)| depth >= 0.08 && s <= g + 0.02 && s >= g - BANK_DROP_M);
        (!wet(at) && low).then_some(Edge {
            at,
            out: d.as_vec3(),
        })
    }

    /// The step: work out a few tiles near the free, start spells, end them, bites and throws.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tend(
        &mut self,
        free: &[Free],
        passing: &[Free],
        now: f64,
        hour_total: f64,
        day: u64,
        dry: bool,
        warm: bool,
        walkable: &mut impl FnMut(DVec3) -> Option<f64>,
        deep: &impl Fn(DVec3) -> Option<(f64, f64)>,
        events: &mut Vec<StoryEvent>,
    ) {
        let warm = self.warm.unwrap_or(warm);
        // Spells end: out of free time, rain, or time up. One in the water comes out first.
        let mut left = Vec::new();
        let quiet = self.quiet;
        self.spells.retain_mut(|s| {
            let mut keep = !quiet
                && dry
                && hour_total < s.until_h
                && (free.iter().any(|f| f.who == s.who)
                    || s.pastime == Pastime::Drink && passing.iter().any(|f| f.who == s.who));
            if let Some(b) = &mut s.bath {
                if b.in_water() {
                    if !keep {
                        b.out_at = b.out_at.min(now);
                    }
                    keep = true;
                } else if b.stage == Stage::Dry && now >= b.dry_until {
                    keep = false;
                }
            }
            if !keep {
                left.push(s.who);
            }
            keep
        });
        self.left.extend(left);
        self.had.retain(|h| h.1 == day);
        self.drank.retain(|h| h.1 == day);
        if self.quiet || !dry || free.is_empty() && passing.is_empty() {
            return;
        }
        let hour = hour_total.rem_euclid(24.0);
        let thirsty = |w: &Self, f: &Free| {
            warm && (DRINK_H[0]..DRINK_H[1]).contains(&hour)
                && w.of(f.who).is_none()
                && !w.drank.iter().any(|h| h.0 == f.who)
                && mix((&f.id, day, "drink")) % 100
                    < w.drink_in_100.unwrap_or(if f.child {
                        DRINK_CHILD_IN_100
                    } else {
                        DRINK_GROWN_IN_100
                    })
        };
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
        for f in passing.iter().filter(|f| thirsty(self, f)) {
            want.extend(
                reach_within(f.pos, DRINK_SEEK_M).filter(|(t, _)| !self.tiles.contains_key(t)),
            );
        }
        want.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        want.dedup_by_key(|w| w.0);
        for (t, _) in want.into_iter().take(TILES_PER_STEP) {
            let (edges, banks) = Self::work_out(t, walkable, deep);
            self.tiles.insert(t, edges);
            self.banks.insert(t, banks);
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
            // Warm: in for a swim, at an edge with open water (near others in already).
            let odds = self.bathe_in_100.unwrap_or(if f.child {
                BATHE_CHILD_IN_100
            } else {
                BATHE_GROWN_IN_100
            });
            if warm
                && mix((&f.id, day, "bathe")) % 100 < odds
                && let Some((edge, ways)) = self.bathing_edge(f, &taken, &mut *walkable, deep, day)
            {
                let lot = mix((&f.id, day, "bath"));
                let stay_s = self.bathe_s.unwrap_or_else(|| between(lot, BATHE_S));
                self.spells.push(Spell {
                    who: f.who,
                    pastime: Pastime::Bathe,
                    edge,
                    until_h: f64::INFINITY,
                    next: f64::INFINITY,
                    count: 0,
                    there: false,
                    bath: Some(Bath {
                        stage: Stage::ToEdge,
                        ways,
                        way: 0,
                        pace: SWIM_PACE[0]
                            + (SWIM_PACE[1] - SWIM_PACE[0]) * ((lot >> 20) % 100) as f32 / 100.0,
                        tread_until: 0.0,
                        out_at: f64::INFINITY,
                        dry_until: f64::INFINITY,
                        since: now,
                        stay_s,
                        last_stroke: f64::NEG_INFINITY,
                        called: 0,
                    }),
                });
                events.push(StoryEvent {
                    kind: "waterside".into(),
                    actor: Some(f.who),
                    item: "bathe".into(),
                    ..Default::default()
                });
                continue;
            }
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
                bath: None,
            });
            events.push(StoryEvent {
                kind: "waterside".into(),
                actor: Some(f.who),
                item: match pastime {
                    Pastime::Fish => "fish",
                    Pastime::Sit => "sit",
                    Pastime::Skip => "skip",
                    Pastime::Bathe => "bathe",
                    Pastime::Drink => "drink",
                }
                .into(),
                ..Default::default()
            });
        }
        // A drink for the thirsty going by a bank: the nearest, clear of others drinking.
        for f in passing {
            if !thirsty(self, f)
                || !reach_within(f.pos, DRINK_SEEK_M).all(|(t, _)| self.tiles.contains_key(&t))
            {
                continue;
            }
            let flat = |a: DVec3, b: DVec3| DVec2::new(a.x - b.x, a.z - b.z).length();
            let taken: Vec<DVec3> = self.spells.iter().map(|s| s.edge.at).collect();
            let best = reach_within(f.pos, DRINK_SEEK_M)
                .filter_map(|(t, _)| self.banks.get(&t))
                .flatten()
                .filter(|b| {
                    flat(b.at, f.pos) <= DRINK_SEEK_M
                        && (b.at.y - f.pos.y).abs() < 1.5
                        && taken.iter().all(|t| flat(*t, b.at) >= DRINK_APART_M)
                })
                .min_by(|a, b| {
                    flat(a.at, f.pos)
                        .total_cmp(&flat(b.at, f.pos))
                        .then(a.at.x.total_cmp(&b.at.x))
                        .then(a.at.z.total_cmp(&b.at.z))
                })
                .copied();
            let Some(bank) = best else {
                continue;
            };
            self.drank.push((f.who, day));
            self.spells.push(Spell {
                who: f.who,
                pastime: Pastime::Drink,
                edge: bank,
                until_h: f64::INFINITY,
                next: f64::INFINITY,
                count: 0,
                there: false,
                bath: None,
            });
            events.push(StoryEvent {
                kind: "waterside".into(),
                actor: Some(f.who),
                item: "drink".into(),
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
                Pastime::Drink => {
                    // Down, then a drink, its scoop, a drink or a splash, its scoop, up, gone.
                    let hands = s.edge.at + s.edge.out.as_dvec3() * 0.55;
                    let surface = deep(hands).map_or(s.edge.at.y - 0.05, |(_, y)| y);
                    let ripple = DVec3::new(hands.x, surface, hands.z);
                    let splash =
                        mix((s.edge.at.x.to_bits(), s.edge.at.z.to_bits(), day, "splash")) % 2 == 0;
                    match s.count {
                        0 => {
                            self.triggers.push((s.who, "drink_from_hands"));
                            s.next = now + SCOOP_AT_S;
                        }
                        1 => {
                            self.splashes
                                .push((ripple, Vec3::new(0.0, 0.3, 0.0), 0.25, 0.4));
                            s.next = now + DRINK_S - SCOOP_AT_S;
                        }
                        2 => {
                            let name = if splash {
                                "splash_face"
                            } else {
                                "drink_from_hands"
                            };
                            self.triggers.push((s.who, name));
                            s.next = now + SCOOP_AT_S;
                        }
                        3 => {
                            self.splashes
                                .push((ripple, Vec3::new(0.0, 0.3, 0.0), 0.25, 0.4));
                            s.next = now + if splash { SPLASH_S } else { DRINK_S } - SCOOP_AT_S;
                        }
                        4 => s.next = now + KNEEL_UP_S,
                        _ => {
                            s.until_h = f64::NEG_INFINITY;
                            s.next = f64::INFINITY;
                        }
                    }
                }
                Pastime::Sit | Pastime::Bathe => s.next = f64::INFINITY,
            }
            s.count += 1;
        }
    }
}

impl Waterside {
    /// Is `who` in the water (or jumping in, or climbing out)?
    pub fn bathing(&self, who: Entity) -> bool {
        self.of(who)
            .and_then(|s| s.bath.as_ref())
            .is_some_and(Bath::in_water)
    }

    /// An edge for `f` to bathe from and the places it swims to there: open water deep enough
    /// before it, clear of the decks; the nearest, those near others bathing counted nearer.
    fn bathing_edge(
        &self,
        f: &Free,
        taken: &[DVec3],
        walkable: &mut impl FnMut(DVec3) -> Option<f64>,
        deep: &impl Fn(DVec3) -> Option<(f64, f64)>,
        day: u64,
    ) -> Option<(Edge, Vec<DVec3>)> {
        let bathers: Vec<DVec3> = self
            .spells
            .iter()
            .filter(|s| s.bath.is_some())
            .map(|s| s.edge.at)
            .collect();
        let flat = |a: DVec3, b: DVec3| DVec2::new(a.x - b.x, a.z - b.z).length();
        let mut edges: Vec<(f64, Edge)> = self
            .edges()
            .filter(|e| flat(e.at, f.pos) <= SEEK_M)
            .filter(|e| taken.iter().all(|t| flat(*t, e.at) >= APART_M))
            .map(|e| {
                let near = bathers.iter().any(|b| flat(*b, e.at) < 10.0);
                let jitter =
                    (mix((&f.id, e.at.x.to_bits(), e.at.z.to_bits())) % 300) as f64 / 100.0;
                (
                    flat(e.at, f.pos) + jitter - if near { TOGETHER_M } else { 0.0 },
                    *e,
                )
            })
            .collect();
        edges.sort_by(|a, b| a.0.total_cmp(&b.0));
        let open = |p: DVec3, walkable: &mut dyn FnMut(DVec3) -> Option<f64>| {
            deep(p).is_some_and(|(d, _)| d >= SWIM_DEPTH_M)
                && [(0.0, 0.0), (1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)]
                    .iter()
                    .all(|&(dx, dz)| walkable(p + DVec3::new(dx, 0.0, dz) * SWIM_CLEAR_M).is_none())
        };
        for (_, e) in edges.into_iter().take(12) {
            let out = e.out.as_dvec3();
            let side = DVec3::new(-out.z, 0.0, out.x);
            let foot = e.at + out * LADDER_OUT_M;
            if !open(e.at + out * SWIM_OUT_M[0], walkable)
                || deep(foot).is_none_or(|(d, _)| d < SWIM_DEPTH_M)
            {
                continue;
            }
            let surface = deep(foot).map_or(e.at.y, |(_, s)| s);
            let mut ways = Vec::new();
            for k in 0..10u64 {
                if ways.len() >= 4 {
                    break;
                }
                let u = mix((&f.id, day, k, "way"));
                let r =
                    SWIM_OUT_M[0] + (SWIM_OUT_M[1] - SWIM_OUT_M[0]) * (u % 1000) as f64 / 1000.0;
                let a = SWIM_ALONG_M * ((u / 1000 % 2000) as f64 / 1000.0 - 1.0);
                let p = e.at + out * r + side * a;
                if open(p, walkable) {
                    ways.push(DVec3::new(p.x, surface, p.z));
                }
            }
            if ways.len() >= 2 {
                return Some((e, ways));
            }
        }
        None
    }

    /// How the mover moves bather `who` at `pos` this step (`surface`: the water's height
    /// there), moving it on through its bath; `None` when it walks (to the edge, or sat
    /// drying).
    pub(crate) fn swim_ctl(
        &mut self,
        who: Entity,
        pos: DVec3,
        now: f64,
        surface: Option<f64>,
        child: bool,
    ) -> Option<SwimCtl> {
        let s = self.spells.iter_mut().find(|s| s.who == who)?;
        let edge = s.edge;
        let b = s.bath.as_mut()?;
        let out = edge.out.as_dvec3();
        let flat = |a: DVec3, c: DVec3| DVec2::new(a.x - c.x, a.z - c.z).length();
        let surface = surface.unwrap_or(edge.at.y - 0.6);
        let in_water = pos.y < surface - 0.4;
        let foot = edge.at + out * LADDER_OUT_M;
        let to = |p: DVec3| (p - pos).with_y(0.0).normalize_or_zero().as_vec3();
        let splash = |s: &mut Vec<(DVec3, Vec3, f32, f32)>, v: Vec3, r: f32, kg: f32| {
            s.push((DVec3::new(pos.x, surface, pos.z), v, r, kg));
        };
        match b.stage {
            Stage::ToEdge => {
                if flat(pos, edge.at) >= THERE_M {
                    return None;
                }
                b.stage = Stage::Jump;
                b.since = now;
                self.triggers.push((who, "parkour.jump"));
                if child || b.called == 0 {
                    b.called += 1;
                    self.said.push((who, pos, crate::bark::BarkLine::ComeOnIn));
                }
                Some(SwimCtl::Dash(pos + out * JUMP_M))
            }
            Stage::Jump => {
                if in_water {
                    b.stage = Stage::Swim;
                    b.since = now;
                    b.out_at = now + b.stay_s;
                    b.tread_until = now + 2.0;
                    splash(&mut self.splashes, Vec3::new(0.0, -4.0, 0.0), 0.9, 60.0);
                    return Some(SwimCtl::Swim {
                        dir: Vec3::ZERO,
                        pace: 0.0,
                        face: -edge.out,
                    });
                }
                if now - b.since > JUMP_MOST_S {
                    // Never got in: sits on the edge instead.
                    b.stage = Stage::Dry;
                    b.dry_until = now + DRY_S[0];
                    return None;
                }
                Some(if now - b.since < 0.1 {
                    SwimCtl::Dash(edge.at + out * JUMP_M)
                } else {
                    SwimCtl::Swim {
                        dir: Vec3::ZERO,
                        pace: 0.0,
                        face: edge.out,
                    }
                })
            }
            Stage::Swim | Stage::Back => {
                if b.stage == Stage::Swim && now >= b.out_at {
                    b.stage = Stage::Back;
                    b.since = now;
                }
                let goal = if b.stage == Stage::Back {
                    foot
                } else {
                    b.ways[b.way % b.ways.len()]
                };
                if b.stage == Stage::Back && flat(pos, foot) < 0.7 {
                    b.stage = Stage::Climb;
                    b.since = now;
                    return Some(SwimCtl::Hold {
                        at: DVec3::new(pos.x, pos.y, pos.z),
                        yaw: yaw_of(-edge.out),
                        climb: true,
                    });
                }
                if b.stage == Stage::Swim && now < b.tread_until {
                    // Treading water, looking about: back at the edge.
                    return Some(SwimCtl::Swim {
                        dir: Vec3::ZERO,
                        pace: 0.0,
                        face: to(edge.at),
                    });
                }
                if b.stage == Stage::Swim && flat(pos, goal) < 0.9 {
                    let u = mix((who.to_bits(), b.way, "tread"));
                    b.tread_until = now + between(u, TREAD_S);
                    b.way += 1;
                    if child && u % 3 == 0 {
                        self.said.push((who, pos, crate::bark::BarkLine::ComeOnIn));
                    }
                }
                let dir = to(goal);
                if now - b.last_stroke >= STROKE_S {
                    b.last_stroke = now;
                    splash(&mut self.splashes, dir * 0.9, 0.5, 6.0);
                }
                Some(SwimCtl::Swim {
                    dir,
                    pace: if b.stage == Stage::Back { 0.55 } else { b.pace },
                    face: dir,
                })
            }
            Stage::Climb => {
                let k = ((now - b.since) / CLIMB_S).min(1.0);
                let bottom = DVec3::new(
                    foot.x,
                    surface - crate::locomotion::SWIM_ROOT_BELOW_M,
                    foot.z,
                );
                let top_at_lip = DVec3::new(foot.x, edge.at.y, foot.z);
                // Up the ladder, then the step in onto the edge.
                let at = if k < 0.8 {
                    bottom.lerp(top_at_lip, k / 0.8)
                } else {
                    top_at_lip.lerp(edge.at, (k - 0.8) / 0.2)
                };
                if k >= 1.0 {
                    b.stage = Stage::Dry;
                    b.since = now;
                    b.dry_until = now + between(mix((who.to_bits(), "dry")), DRY_S);
                    s.there = false;
                    return None;
                }
                Some(SwimCtl::Hold {
                    at,
                    yaw: yaw_of(-edge.out),
                    climb: k < 0.8,
                })
            }
            Stage::Dry => None,
        }
    }

    /// Draw a ladder at each edge bathed from (once), down the edge into the water.
    pub(crate) fn show(&mut self, commands: &mut Commands, surface_of: impl Fn(DVec3) -> f64) {
        for s in &self.spells {
            if s.bath.is_none() {
                continue;
            }
            let e = s.edge;
            if self
                .ladders
                .iter()
                .any(|(at, _)| DVec2::new(at.x - e.at.x, at.z - e.at.z).length() < 1.5)
            {
                continue;
            }
            let ladder = draw_ladder(
                commands,
                e,
                surface_of(e.at + e.out.as_dvec3() * LADDER_OUT_M),
            );
            self.ladders.push((e.at, ladder));
        }
    }
}

fn yaw_of(f: Vec3) -> f32 {
    (-f.x).atan2(-f.z)
}

/// A wooden ladder hung on the edge at `e`, its foot in the water (`surface`), its rungs
/// toward the land.
fn draw_ladder(commands: &mut Commands, e: Edge, surface: f64) -> Entity {
    use engine_render::{MeshRenderer, Shape, StandardMaterial};
    let out = e.out.as_dvec3();
    // On the lip, just out from where the climber steps in.
    let at = DVec3::new(e.at.x, surface, e.at.z) + out * (LADDER_OUT_M - 0.25);
    let top = e.at.y + 0.9;
    let bottom = surface - 1.4;
    let tall = (top - bottom) as f32;
    let root = commands
        .spawn((
            Name::new("bathing ladder"),
            Transform {
                translation: DVec3::new(at.x, bottom, at.z),
                rotation: Quat::from_rotation_y(yaw_of(-e.out)),
                ..Default::default()
            },
        ))
        .id();
    let wood = StandardMaterial::hex(0x6b5034).with_roughness(0.9);
    for x in [-0.24f64, 0.24] {
        commands.spawn((
            Transform::from_translation(DVec3::new(x, tall as f64 / 2.0, 0.0)),
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [0.06, tall, 0.07],
                },
                wood,
            ),
            ChildOf(root),
        ));
    }
    let mut y = 0.25;
    while y < tall as f64 - 0.1 {
        commands
            .spawn((
                Transform::from_translation(DVec3::new(0.0, y, 0.0)),
                MeshRenderer::new(
                    Shape::Cylinder {
                        radius: 0.022,
                        height: 0.5,
                        segments: 8,
                    },
                    wood,
                ),
                ChildOf(root),
            ))
            .insert(Transform {
                translation: DVec3::new(0.0, y, 0.0),
                rotation: Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
                ..Default::default()
            });
        y += 0.3;
    }
    root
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
                Pastime::Drink => KNEEL_DOWN_S,
                Pastime::Sit | Pastime::Bathe => f64::INFINITY,
            };
    }
    if let Some(an) = anim {
        // A bather sits on the edge only to dry, after; off the ladder.
        let v = match &s.bath {
            Some(b) => {
                if b.stage != Stage::Climb && an.values.get("climb").copied().unwrap_or(0.0) != 0.0
                {
                    an.set("climb", 0.0);
                }
                if b.stage == Stage::Dry && near {
                    1.0
                } else {
                    0.0
                }
            }
            // Knelt from there until getting up.
            None if s.pastime == Pastime::Drink => {
                if s.there && s.count < 5 {
                    1.0
                } else {
                    0.0
                }
            }
            None if s.there => 1.0,
            None => 0.0,
        };
        let p = s.pastime.param();
        if an.values.get(p).copied().unwrap_or(0.0) != v {
            an.set(p, v);
        }
    }
    let look = if s.pastime == Pastime::Drink {
        s.edge.at + s.edge.out.as_dvec3() * 1.5
    } else {
        s.edge.at + s.edge.out.as_dvec3() * 6.0 + DVec3::Y * 0.6
    };
    Some(Want {
        activity: Activity::Waterside,
        at: Some(s.edge.at),
        facing: Some(s.edge.out),
        look: Some(look),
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
        let (edges, banks) = Waterside::work_out((0, 0), &mut walkable, &deep);
        assert!(!edges.is_empty());
        // The water 0.1 m below the bank: low enough to drink from, kneeling 0.3 m back.
        assert_eq!(banks.len(), 16, "{banks:?}");
        for b in &banks {
            assert!((b.at.x - 9.7).abs() < 0.01 && b.out.x > 0.99, "{b:?}");
        }
        for e in &edges {
            assert!(e.at.x > 8.9 && e.at.x < 10.0, "{e:?}");
            assert!(e.out.x > 0.99, "{e:?}");
        }
        assert_eq!(edges.len(), 16, "one a meter along the bank");
    }

    #[test]
    fn a_high_quay_is_no_bank_to_drink_from_but_a_shelving_shore_is() {
        // A quay 0.6 m above the water: an edge, but no bank.
        let mut walkable = |p: DVec3| (p.x < 10.0).then_some(0.0);
        let deep = |p: DVec3| (p.x >= 10.0).then_some((1.2, -0.6));
        let (edges, banks) = Waterside::work_out((0, 0), &mut walkable, &deep);
        assert!(!edges.is_empty() && banks.is_empty(), "{banks:?}");
        // A shore shelving into a stream (surface 0, the ground falling 0.2 a meter from
        // x 10): walkable into the shallows; one kneels where it is still dry.
        let ground = |p: DVec3| -0.2 * (p.x - 10.0).max(0.0);
        let mut walkable = |p: DVec3| (ground(p) > -0.5).then_some(ground(p).max(0.0));
        let deep = |p: DVec3| (p.x > 10.0).then_some((-ground(p), 0.0));
        let (_, banks) = Waterside::work_out((0, 0), &mut walkable, &deep);
        assert!(!banks.is_empty());
        for b in &banks {
            assert!(b.at.x < 10.0 && b.at.x > 9.0 && b.out.x > 0.99, "{b:?}");
        }
    }
}
