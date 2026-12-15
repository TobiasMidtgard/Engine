//! A snow day: snow lying in the streets ([`SurfaceLayers`]' `snow_m`) is trodden into paths
//! where people walk, each household clears the way before its door with the broom, and the
//! children roll a snowman and have a snowball fight.
//!
//! * **Trodden.** Each time someone out of doors steps into a new metre of snow it is packed
//!   down ([`TROD_KEEP`], never below [`TROD_FLOOR_M`]), so the ways people use show dark
//!   through the white and the untrodden middle of a square stays deep.
//! * **Clearing the front.** Snow [`CLEAR_FROM_M`] deep at a door, in the day ([`CLEAR_H`]) and
//!   not in a heavy fall ([`HARD_MM_H`]): one of the household (the one who keeps house first,
//!   then a grown one, then a child) comes out with the broom (params `broom`, `sweep`) and
//!   sweeps a way from the door out toward the street ([`PATH_M`]) and along the front either
//!   side of it ([`FRONT_M`]), a few strokes at each place ([`SWEEP_S`]). What is swept is
//!   heaped to the side in a bank ([`BANK_SIDE_M`]). Once a day, again after fresh snow. Story
//!   word `snow_cleared`. Householders were bound to clear the way before their door (London's
//!   orders of 1666 on, the German towns' *Räumpflicht*), and the street's talk went with it.
//! * **The snowman.** Snow [`PLAY_FROM_M`] deep and children free about it ([`KIDS`]) by day
//!   ([`PLAY_H`]): they meet at an open patch near them and roll the base round a loop, the ball
//!   growing as it goes and leaving the ground bare behind it (param `roll_snow`, `ball_r`),
//!   then the middle, lift it on (trigger `lift_load`), pack the head on (param `pack_snow`,
//!   `pack_h`), and give him coal eyes and buttons, a carrot nose and stick arms, and stand back
//!   and cheer (trigger `cheer`; story word `snowman`). He stays while the snow lies.
//! * **Snowballs.** Then they split into two sides [`SIDES_M`] apart and pelt each other for
//!   [`FIGHT_S`]: each scoops a ball and throws it at one of the other side (trigger
//!   `snowball`), the ball flies ([`FLY_S`]) and bursts on whoever it hits ([`HIT_IN_100`];
//!   trigger `flinch`) or in the snow beside them, and they call out
//!   ([`BarkLine::Snowball`]). Story word `snowball` (actor the thrower, target who was hit).
//!
//! `Snow::quiet` leaves the snow alone (films' before).

use std::collections::HashMap;

use engine_core::math::IVec2;
use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::animation::AnimationParams;
use engine_world::{StoryEvent, SurfaceLayers};

use crate::bark::BarkLine;
use crate::chores::{Homebody, Yard};
use crate::days::{Activity, Around, Want};

/// Snow lying at least this deep counts (meters).
pub const LYING_M: f32 = 0.03;
/// Packed down to this share each time it is stepped into, and never below this (meters).
pub const TROD_KEEP: f32 = 0.8;
pub const TROD_FLOOR_M: f32 = 0.012;
/// A household clears its front once the snow at its door is this deep (meters).
pub const CLEAR_FROM_M: f32 = 0.04;
/// The hours it does (game hours).
pub const CLEAR_H: [f64; 2] = [7.5, 15.5];
/// Nobody goes out to clear or play in a fall heavier than this (mm/h of water).
pub const HARD_MM_H: f32 = 1.5;
/// The way swept out from the door, its places this far apart, and the front swept either
/// side of the door (meters).
pub const PATH_M: f64 = 4.4;
pub const STEP_M: f64 = 0.8;
pub const FRONT_M: f64 = 1.6;
/// Strokes at each place (seconds, between).
pub const SWEEP_S: [f64; 2] = [3.0, 4.5];
/// The share of the snow left on a swept place.
pub const SWEPT_KEEP: f32 = 0.06;
/// Swept snow is heaped this far to the side (meters).
pub const BANK_SIDE_M: f64 = 1.0;
/// Children play once the snow is this deep in the open (meters), in these hours.
pub const PLAY_FROM_M: f32 = 0.06;
pub const PLAY_H: [f64; 2] = [9.5, 16.0];
/// Children free within this of each other play together, this many at most (two at least).
pub const KIDS_M: f64 = 40.0;
pub const KIDS: usize = 5;
/// The snowman's balls (radii, meters): the base, the middle, the head.
pub const BALL_R: [f64; 3] = [0.4, 0.28, 0.19];
/// A ball starts this big when rolled (meters).
pub const BALL_START_R: f64 = 0.1;
/// Rolling the base and the middle round a loop this wide (meters), this long (seconds).
pub const ROLL_LOOP_M: [f64; 2] = [1.6, 1.1];
pub const ROLL_S: [f64; 2] = [30.0, 22.0];
/// The roller stands this far behind its ball (meters past the ball's radius).
pub const ROLL_BEHIND_M: f64 = 0.35;
/// The middle lifted on, the head packed, the snowman dressed, admired (seconds).
pub const LIFT_S: f64 = 3.0;
pub const PACK_S: f64 = 10.0;
pub const DRESS_S: f64 = 7.0;
pub const ADMIRE_S: f64 = 5.0;
/// The two sides of the snowball fight, this far apart (meters), for this long (seconds).
pub const SIDES_M: f64 = 7.0;
pub const FIGHT_S: f64 = 90.0;
/// Between one child's throws, the ball's flight, and the share that hit (seconds, in 100).
pub const THROW_EVERY_S: [f64; 2] = [3.5, 6.5];
pub const RELEASE_S: f64 = 1.25;
pub const FLY_S: f64 = 0.7;
pub const HIT_IN_100: u64 = 55;
/// A snowball's radius, and how long its burst shows (meters, seconds).
pub const SNOWBALL_R: f32 = 0.06;
pub const BURST_S: f64 = 0.55;
/// A child gives up going to play after this long (seconds).
pub const GOING_MOST_S: f64 = 90.0;
/// The params this module raises.
pub const PARAMS: [&str; 5] = ["broom", "sweep", "roll_snow", "pack_snow", "jeer"];

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn between(h: u64, [lo, hi]: [f64; 2]) -> f64 {
    lo + (hi - lo) * (h % 10_000) as f64 / 10_000.0
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    (a - b).with_y(0.0).length()
}

fn toward(from: DVec3, to: DVec3) -> DVec3 {
    (to - from).with_y(0.0).normalize_or(DVec3::Z)
}

/// Snow at `p` on the ground (meters), from the nearest cell.
pub fn snow_at(layers: &SurfaceLayers, p: DVec3) -> f32 {
    layers.grid.sample_nearest(p).snow_m
}

/// Snow swept or rolled up at `p`: the cell keeps `keep` of it, and `heap` (if any) gets
/// the rest.
fn take(layers: &mut SurfaceLayers, p: DVec3, keep: f32, heap: Option<DVec3>) {
    let had = snow_at(layers, p);
    if had <= 0.001 {
        return;
    }
    let left = had * keep;
    layers.modify(p, |c| c.snow_m = left);
    if let Some(h) = heap {
        layers.modify(h, |c| c.snow_m += (had - left) * 0.8);
    }
}

/// One clearing the front of its house.
#[derive(Debug, Clone, PartialEq)]
pub struct Clearing {
    pub who: Entity,
    pub home: String,
    /// The places swept, in order: (where, the way the strokes go, the heap's side).
    pub places: Vec<(DVec3, DVec3, DVec3)>,
    pub at: usize,
    /// Sweeping the place since (none: going to it).
    pub since: Option<f64>,
    pub came: f64,
}

/// What the children are at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlayStep {
    /// Meeting at the spot.
    Gathering,
    /// Rolling ball 0 (the base) or 1 (the middle).
    Rolling { ball: usize },
    /// Lifting the middle on.
    Lifting,
    /// Packing the head on.
    Packing,
    /// Eyes, buttons, nose and arms.
    Dressing,
    /// Stood back, cheering.
    Admiring,
    /// The snowball fight.
    Fight,
}

/// A snowman.
#[derive(Debug, Clone, PartialEq)]
pub struct Snowman {
    /// Where he stands.
    pub at: DVec3,
    /// His balls: where each is and how big (the middle beside him until lifted on).
    pub balls: [(DVec3, f64); 3],
    /// Dressed (0..1: eyes, buttons, nose, arms in turn).
    pub dressed: f64,
    /// The way he faces.
    pub face: DVec3,
}

/// A ball in the air, or burst.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ball {
    pub from: DVec3,
    pub to: DVec3,
    pub thrown: f64,
    /// Who threw it and who it is for (and whether it hits).
    pub by: Entity,
    pub at: Entity,
    pub hits: bool,
    /// When it came down.
    pub landed: Option<f64>,
}

/// The children at play.
#[derive(Debug, Clone, PartialEq)]
pub struct Play {
    pub kids: Vec<Entity>,
    pub spot: DVec3,
    /// The way the snowman faces (toward the street, the children's homes).
    pub face: DVec3,
    pub step: PlayStep,
    pub since: f64,
    /// The snowman they are making.
    pub man: usize,
    /// When each throws next (by kid).
    pub next: Vec<f64>,
}

/// The snow day.
#[derive(Resource, Debug, Default)]
pub struct Snow {
    /// Leave the snow alone.
    pub quiet: bool,
    /// Snow lies about the town (looked at now and then).
    pub lying: bool,
    /// Deep enough about the doors for a snowman.
    pub deep: bool,
    /// Children out and about on their own time this step: free to play, though not at home
    /// to sweep.
    pub(crate) out_kids: Vec<Entity>,
    looked: f64,
    pub clearing: Vec<Clearing>,
    /// The day each household last cleared its front, and the snow at its door then.
    cleared: HashMap<String, (u64, f32)>,
    pub play: Option<Play>,
    /// The day the children last played.
    played: Option<u64>,
    pub snowmen: Vec<Snowman>,
    pub balls: Vec<Ball>,
    /// Snowballs thrown and hit.
    pub thrown: u32,
    pub hit: u32,
    /// Where each walker last trod.
    trod: HashMap<Entity, IVec2>,
    /// Where each of those at it is, as of the last step.
    at: HashMap<Entity, DVec3>,
    pub(crate) said: Vec<(Entity, DVec3, BarkLine)>,
    pub(crate) triggers: Vec<(Entity, &'static str)>,
    left: Vec<Entity>,
    /// Drawn: snowmen (index, root, what was drawn), balls in the air.
    men: Vec<(usize, Entity, u64)>,
    flying: Vec<Entity>,
    now: f64,
}

impl Snow {
    /// Out clearing the front or at play in the snow.
    /// Anything to tend: snow lying, or someone still at it, or a snowman standing.
    pub fn at_work(&self) -> bool {
        self.lying
            || !self.clearing.is_empty()
            || self.play.is_some()
            || !self.snowmen.is_empty()
            || !self.balls.is_empty()
    }

    pub fn busy(&self, who: Entity) -> bool {
        self.clearing.iter().any(|c| c.who == who)
            || self.play.as_ref().is_some_and(|p| p.kids.contains(&who))
    }

    /// Snow enough for a snowman, in the children's hours: no tag or hide and seek, they are
    /// out in the snow instead.
    pub fn games_off(&self, hour: f64) -> bool {
        !self.quiet && self.deep && (PLAY_H[0]..PLAY_H[1]).contains(&hour)
    }

    pub(crate) fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    /// Someone out of doors at `p` this step: snow it steps into is packed down.
    pub(crate) fn tread(&mut self, layers: &mut SurfaceLayers, who: Entity, p: DVec3) {
        let cell = layers.grid.cell_at(p);
        if self.trod.insert(who, cell) == Some(cell) {
            return;
        }
        let had = snow_at(layers, p);
        if had > TROD_FLOOR_M {
            layers.modify(p, |c| c.snow_m = (had * TROD_KEEP).max(TROD_FLOOR_M));
        }
    }

    /// Forget walkers not seen (gone indoors, gone).
    pub(crate) fn keep_treading(&mut self, out: &[Entity]) {
        self.trod.retain(|e, _| out.contains(e));
    }

    /// Whether snow lies about the yards (looked at every few seconds).
    pub(crate) fn look(&mut self, layers: &SurfaceLayers, yards: &[Yard], now: f64) -> bool {
        if now - self.looked >= 5.0 || now < self.looked {
            self.looked = now;
            // Out before each door and off to either side, beyond what its household sweeps.
            let most = yards
                .iter()
                .flat_map(|y| {
                    let right = DVec3::new(-y.out.z, 0.0, y.out.x);
                    [0.0, 3.0, -3.0].map(|s| y.door + y.out * 3.0 + right * s)
                })
                .map(|p| snow_at(layers, p))
                .fold(0.0f32, f32::max);
            self.lying = most >= LYING_M;
            self.deep = most >= PLAY_FROM_M;
        }
        self.lying
    }

    /// One step: fronts cleared, the children at play, the balls in the air.
    #[allow(clippy::too_many_arguments)]
    pub fn tend(
        &mut self,
        folk: &[Homebody],
        yards: &HashMap<String, Option<Yard>>,
        layers: &mut SurfaceLayers,
        falling_mm_h: f32,
        mut open: impl FnMut(DVec3) -> bool,
        day: u64,
        hour: f64,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        self.now = now;
        self.triggers.clear();
        self.at.clear();
        for f in folk {
            if self.busy(f.who) {
                self.at.insert(f.who, f.pos);
            }
        }
        if self.quiet {
            for c in std::mem::take(&mut self.clearing) {
                self.left.push(c.who);
            }
            if let Some(p) = self.play.take() {
                self.left.extend(p.kids);
            }
            return;
        }
        let gone = |who: Entity| !folk.iter().any(|f| f.who == who && f.calm);
        // Those out clearing: place by place, the snow heaped to the side.
        let mut done = Vec::new();
        for (k, c) in self.clearing.iter_mut().enumerate() {
            if gone(c.who) || (c.since.is_none() && now - c.came > GOING_MOST_S) {
                done.push(k);
                continue;
            }
            let Some(&(place, _, heap)) = c.places.get(c.at) else {
                done.push(k);
                continue;
            };
            let pos = self.at.get(&c.who).copied().unwrap_or(place);
            match c.since {
                None if flat(pos, place) < 0.5 => {
                    c.since = Some(now);
                    c.came = now;
                }
                None => {}
                Some(t0) => {
                    let h = mix((&c.home, day, c.at, "sweep"));
                    if now - t0 >= between(h, SWEEP_S) {
                        take(layers, place, SWEPT_KEEP, Some(heap));
                        // Its neighbours across the way as well (a broom is wider than a cell).
                        take(
                            layers,
                            place + (heap - place).normalize_or_zero() * -0.5,
                            0.3,
                            Some(heap),
                        );
                        c.at += 1;
                        c.since = None;
                        c.came = now;
                    }
                }
            }
        }
        for k in done.into_iter().rev() {
            let c = self.clearing.remove(k);
            if c.at >= c.places.len() {
                events.push(StoryEvent {
                    kind: "snow_cleared".into(),
                    actor: Some(c.who),
                    place: c.home.clone(),
                    ..Default::default()
                });
            }
            self.left.push(c.who);
        }
        let day_ok = falling_mm_h < HARD_MM_H;
        // A household with snow at its door clears its front.
        if day_ok && (CLEAR_H[0]..CLEAR_H[1]).contains(&hour) {
            let mut homes: Vec<&String> = yards.keys().collect();
            homes.sort();
            for home in homes {
                let Some(Some(y)) = yards.get(home) else {
                    continue;
                };
                let deep = snow_at(layers, y.door + y.out * 0.8);
                if deep < CLEAR_FROM_M
                    || self.clearing.iter().any(|c| &c.home == home)
                    || self
                        .cleared
                        .get(home)
                        .is_some_and(|&(d, was)| d == day && deep < was + 0.03)
                {
                    continue;
                }
                // Staggered over the morning: each house its own hour.
                let start = CLEAR_H[0] + between(mix((home, day, "clear")), [0.0, 1.5]);
                if hour < start {
                    continue;
                }
                let pick = |f: &&Homebody| &f.home == home && f.free && f.calm;
                let who = folk
                    .iter()
                    .filter(pick)
                    .filter(|f| f.homemaker)
                    .chain(folk.iter().filter(pick).filter(|f| !f.child))
                    .chain(folk.iter().filter(pick))
                    .find(|f| !self.busy(f.who));
                let Some(who) = who else { continue };
                self.cleared.insert(home.clone(), (day, deep));
                let right = DVec3::new(-y.out.z, 0.0, y.out.x);
                let mut places = Vec::new();
                // Before the door, then out to the street, the heap on alternate sides.
                let n = (PATH_M / STEP_M).round() as usize;
                for i in 0..=n {
                    let p = y.door + y.out * (0.2 + i as f64 * STEP_M);
                    let s = if i % 2 == 0 { 1.0 } else { -1.0 };
                    if open(p) {
                        places.push((p, y.out, p + right * s * BANK_SIDE_M));
                    }
                }
                // Along the front either side, the heap out toward the street.
                for s in [1.0, -1.0] {
                    let mut d = STEP_M;
                    while d <= FRONT_M + 1e-6 {
                        let p = y.door + y.out * 0.3 + right * s * d;
                        if open(p) {
                            places.push((p, right * s, p + y.out * BANK_SIDE_M));
                        }
                        d += STEP_M;
                    }
                }
                if places.is_empty() {
                    continue;
                }
                self.said.push((who.who, who.pos, BarkLine::SnowDay));
                self.clearing.push(Clearing {
                    who: who.who,
                    home: home.clone(),
                    places,
                    at: 0,
                    since: None,
                    came: now,
                });
            }
        }
        self.play(folk, layers, day_ok, &mut open, day, hour, now, events);
        // Balls in the air: down on whoever they hit, or in the snow; burst, gone.
        let mut hit = Vec::new();
        for b in self.balls.iter_mut() {
            if b.landed.is_none() && now >= b.thrown + FLY_S {
                b.landed = Some(now);
                if b.hits {
                    hit.push((b.by, b.at));
                }
            }
        }
        self.balls
            .retain(|b| b.landed.is_none_or(|l| now - l < BURST_S));
        for (by, at) in hit {
            self.hit += 1;
            self.triggers.push((at, "flinch"));
            let pos = self.at.get(&by).copied().unwrap_or_default();
            self.said.push((by, pos, BarkLine::Snowball));
            events.push(StoryEvent {
                kind: "snowball".into(),
                actor: Some(by),
                target: Some(at),
                ..Default::default()
            });
        }
        // The snowmen melt with the snow: the snow about them, beyond what was rolled up.
        let lying = self.lying;
        self.snowmen.retain(|m| {
            lying
                || (0..8).any(|j| {
                    let b = j as f64 / 8.0 * std::f64::consts::TAU;
                    let q = m.at + DVec3::new(b.cos(), 0.0, b.sin()) * 4.5;
                    snow_at(layers, q) > TROD_FLOOR_M * 0.5
                })
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn play(
        &mut self,
        folk: &[Homebody],
        layers: &mut SurfaceLayers,
        day_ok: bool,
        open: &mut impl FnMut(DVec3) -> bool,
        day: u64,
        hour: f64,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        let in_hours = (PLAY_H[0]..PLAY_H[1]).contains(&hour);
        if let Some(p) = &self.play {
            let lost = p
                .kids
                .iter()
                .filter(|k| !folk.iter().any(|f| f.who == **k && f.calm))
                .count();
            if !in_hours || !day_ok || p.kids.len() - lost < 2 {
                let p = self.play.take().unwrap();
                self.left.extend(p.kids);
            }
        }
        if self.play.is_none() && in_hours && day_ok && self.played != Some(day) {
            // Free children near each other, the snow deep where they are.
            let kids: Vec<&Homebody> = folk
                .iter()
                .filter(|f| {
                    f.child
                        && (f.free || self.out_kids.contains(&f.who))
                        && f.calm
                        && !self.busy(f.who)
                })
                .collect();
            let group = kids.iter().find_map(|a| {
                let g: Vec<&Homebody> = kids
                    .iter()
                    .filter(|b| flat(a.pos, b.pos) < KIDS_M)
                    .take(KIDS)
                    .copied()
                    .collect();
                (g.len() >= 2).then_some(g)
            });
            if let Some(g) = group {
                let mid = g.iter().map(|f| f.pos).sum::<DVec3>() / g.len() as f64;
                // An open patch of deep snow near them with room for the loops and the fight.
                let spot = [0.0, 3.0, 5.0, 7.0, 9.0, 12.0].into_iter().find_map(|r| {
                    (0..12).find_map(|k| {
                        let a = k as f64 / 12.0 * std::f64::consts::TAU;
                        let p = mid + DVec3::new(a.cos(), 0.0, a.sin()) * r;
                        let room = [0.0, 1.6, 2.6]
                            .into_iter()
                            .flat_map(|d| {
                                (0..8).map(move |j| {
                                    let b = j as f64 / 8.0 * std::f64::consts::TAU;
                                    p + DVec3::new(b.cos(), 0.0, b.sin()) * d
                                })
                            })
                            .all(|q| open(q) && snow_at(layers, q) >= PLAY_FROM_M * 0.7);
                        room.then_some(p)
                    })
                });
                if let Some(spot) = spot {
                    self.played = Some(day);
                    let face = toward(spot, mid);
                    self.snowmen.push(Snowman {
                        at: spot,
                        balls: [(spot, 0.0), (spot, 0.0), (spot, 0.0)],
                        dressed: 0.0,
                        face,
                    });
                    let kids: Vec<Entity> = g.iter().map(|f| f.who).collect();
                    for k in &kids {
                        if let Some(f) = g.iter().find(|f| f.who == *k) {
                            self.at.insert(*k, f.pos);
                        }
                    }
                    self.said.push((kids[0], g[0].pos, BarkLine::SnowDay));
                    self.play = Some(Play {
                        next: vec![0.0; kids.len()],
                        kids,
                        spot,
                        face,
                        step: PlayStep::Gathering,
                        since: now,
                        man: self.snowmen.len() - 1,
                    });
                }
            }
        }
        let Some(p) = self.play.as_mut() else { return };
        let Some(man) = self.snowmen.get_mut(p.man) else {
            let p = self.play.take().unwrap();
            self.left.extend(p.kids);
            return;
        };
        let e = now - p.since;
        let side = DVec3::new(-p.face.z, 0.0, p.face.x);
        match p.step {
            PlayStep::Gathering => {
                let near = p
                    .kids
                    .iter()
                    .filter(|k| self.at.get(k).is_some_and(|q| flat(*q, p.spot) < 4.0))
                    .count();
                if near == p.kids.len() || (near >= 2 && e > GOING_MOST_S * 0.5) {
                    p.kids
                        .retain(|k| self.at.get(k).is_some_and(|q| flat(*q, p.spot) < 4.0));
                    p.step = PlayStep::Rolling { ball: 0 };
                    p.since = now;
                } else if e > GOING_MOST_S {
                    let p = self.play.take().unwrap();
                    self.left.extend(p.kids);
                    self.snowmen.pop();
                }
            }
            PlayStep::Rolling { ball } => {
                let (k, at) = roll(p, ball, now);
                let r = BALL_START_R + (BALL_R[ball] - BALL_START_R) * k.sqrt();
                // The ball takes up the snow it rolls over.
                take(layers, at, 0.15, None);
                man.balls[ball] = (at.with_y(p.spot.y + r), r);
                if k >= 1.0 {
                    if ball == 0 {
                        p.step = PlayStep::Rolling { ball: 1 };
                    } else {
                        p.step = PlayStep::Lifting;
                        for kid in p.kids.iter().take(2) {
                            self.triggers.push((*kid, "lift_load"));
                        }
                    }
                    p.since = now;
                }
            }
            PlayStep::Lifting => {
                let k = (e / LIFT_S).clamp(0.0, 1.0);
                let base = man.balls[0];
                let on = p.spot.with_y(p.spot.y + base.1 * 1.85 + man.balls[1].1);
                let r1 = man.balls[1].1;
                let from = loop_at(p, 1, 1.0).with_y(p.spot.y + r1);
                let up = from.lerp(on, k) + DVec3::Y * (k * (1.0 - k) * 1.2);
                if k >= 1.0 {
                    man.balls[1].0 = on;
                    for kid in p.kids.iter().take(2) {
                        self.triggers.push((*kid, "set_down_load"));
                    }
                    p.step = PlayStep::Packing;
                    p.since = now;
                } else {
                    man.balls[1].0 = up;
                }
            }
            PlayStep::Packing => {
                let k = (e / PACK_S).clamp(0.0, 1.0);
                let r = BALL_R[2] * (0.35 + 0.65 * k);
                let top = man.balls[1].0.y + man.balls[1].1 * 0.85 + r;
                man.balls[2] = (p.spot.with_y(top), r);
                if k >= 1.0 {
                    p.step = PlayStep::Dressing;
                    p.since = now;
                }
            }
            PlayStep::Dressing => {
                man.dressed = (e / DRESS_S).clamp(0.0, 1.0);
                if man.dressed >= 1.0 {
                    p.step = PlayStep::Admiring;
                    p.since = now;
                    for kid in &p.kids {
                        self.triggers.push((*kid, "cheer"));
                    }
                    if let Some(k) = p.kids.first() {
                        let at = self.at.get(k).copied().unwrap_or(p.spot);
                        self.said.push((*k, at, BarkLine::Snowman));
                    }
                    events.push(StoryEvent {
                        kind: "snowman".into(),
                        actor: p.kids.first().copied(),
                        amount: p.kids.len() as f64,
                        ..Default::default()
                    });
                }
            }
            PlayStep::Admiring => {
                if e >= ADMIRE_S {
                    p.step = PlayStep::Fight;
                    p.since = now;
                    for (i, k) in p.kids.iter().enumerate() {
                        p.next[i] = now + 1.0 + between(mix((k.index(), day, "first")), [0.0, 2.5]);
                    }
                }
            }
            PlayStep::Fight => {
                if e >= FIGHT_S {
                    let p = self.play.take().unwrap();
                    self.left.extend(p.kids);
                    return;
                }
                for i in 0..p.kids.len() {
                    if now < p.next[i] {
                        continue;
                    }
                    let me = p.kids[i];
                    let foes: Vec<usize> = (0..p.kids.len()).filter(|j| j % 2 != i % 2).collect();
                    let n = self.thrown as u64;
                    let Some(&j) =
                        foes.get((mix((me.index(), n, "at")) % foes.len().max(1) as u64) as usize)
                    else {
                        continue;
                    };
                    let them = p.kids[j];
                    let from = place_of(p, i, side) + DVec3::Y * 1.75;
                    let hits = mix((me.index(), n, day, "hit")) % 100 < HIT_IN_100;
                    let target = place_of(p, j, side) + DVec3::Y * 1.15;
                    let to = if hits {
                        target
                    } else {
                        let off = if mix((n, "miss")).is_multiple_of(2) {
                            1.0
                        } else {
                            -1.0
                        };
                        (target + side * off * 1.1 + toward(from, target) * 0.6).with_y(p.spot.y)
                    };
                    self.triggers.push((me, "snowball"));
                    self.balls.push(Ball {
                        from,
                        to,
                        thrown: now + RELEASE_S,
                        by: me,
                        at: them,
                        hits,
                        landed: None,
                    });
                    self.thrown += 1;
                    // Scooped up at its feet.
                    take(
                        layers,
                        place_of(p, i, side) + toward(place_of(p, i, side), target) * 0.5,
                        0.6,
                        None,
                    );
                    p.next[i] = now + between(mix((me.index(), n, "next")), THROW_EVERY_S);
                }
            }
        }
    }

    /// Where `who` goes and what it does there: (place, facing, params, look, ball radius or
    /// pack height).
    pub fn goal_of(&self, who: Entity) -> Option<SnowGoal> {
        if let Some(c) = self.clearing.iter().find(|c| c.who == who) {
            let &(at, way, _) = c.places.get(c.at)?;
            return Some(SnowGoal {
                at,
                face: Some(way),
                params: if c.since.is_some() {
                    ["broom", "sweep"]
                } else {
                    ["broom", ""]
                },
                look: None,
                amount: 0.0,
            });
        }
        let p = self.play.as_ref()?;
        let i = p.kids.iter().position(|k| *k == who)?;
        let man = self.snowmen.get(p.man)?;
        let side = DVec3::new(-p.face.z, 0.0, p.face.x);
        let around = |k: usize| {
            let a = std::f64::consts::PI * (0.35 + 0.3 * k as f64);
            p.spot + (p.face * a.sin() + side * a.cos()) * 1.4
        };
        // The top of the snowman so far.
        let look = man
            .balls
            .iter()
            .filter(|b| b.1 > 0.01)
            .map(|b| b.0)
            .max_by(|a, b| a.y.total_cmp(&b.y));
        Some(match p.step {
            PlayStep::Gathering => SnowGoal {
                at: around(i),
                face: None,
                params: ["", ""],
                look: None,
                amount: 0.0,
            },
            PlayStep::Rolling { ball } if i == ball.min(p.kids.len() - 1) => {
                let (ball_at, r) = man.balls[ball];
                let way = tangent(p, ball, self.now);
                SnowGoal {
                    at: ball_at.with_y(p.spot.y) - way * (r + ROLL_BEHIND_M),
                    face: Some(way),
                    params: ["roll_snow", ""],
                    look: None,
                    amount: r,
                }
            }
            PlayStep::Packing | PlayStep::Dressing if i == 0 => SnowGoal {
                at: p.spot + p.face * 0.75,
                face: Some(-p.face),
                params: ["pack_snow", ""],
                look,
                amount: man.balls[2].0.y - p.spot.y,
            },
            PlayStep::Fight => SnowGoal {
                at: place_of(p, i, side),
                face: Some(if i % 2 == 0 { side } else { -side }),
                params: ["", ""],
                look: None,
                amount: 0.0,
            },
            _ => SnowGoal {
                at: around(i),
                face: Some(toward(around(i), p.spot)),
                params: ["", ""],
                look,
                amount: 0.0,
            },
        })
    }

    /// Held on its place once near it.
    pub fn held(&self, who: Entity, pos: DVec3) -> Option<(DVec3, DVec3)> {
        let g = self.goal_of(who)?;
        (flat(pos, g.at) < 0.9).then_some((g.at, g.face?))
    }

    /// The snowmen and the balls in the air.
    pub(crate) fn show(&mut self, commands: &mut Commands) {
        let now = self.now;
        // Snowmen, redrawn when they change.
        let keys: Vec<u64> = self.snowmen.iter().map(look_of).collect();
        self.men.retain(|(k, root, key)| {
            let keep = keys.get(*k) == Some(key);
            if !keep && let Ok(mut ec) = commands.get_entity(*root) {
                ec.despawn();
            }
            keep
        });
        for (k, m) in self.snowmen.iter().enumerate() {
            if self.men.iter().any(|x| x.0 == k) {
                continue;
            }
            let root = draw_snowman(commands, m);
            self.men.push((k, root, keys[k]));
        }
        // Balls: a fresh set each step (few, and short-lived).
        for e in self.flying.drain(..) {
            if let Ok(mut ec) = commands.get_entity(e) {
                ec.despawn();
            }
        }
        let white = StandardMaterial::hex(0xf4f6f8).with_roughness(0.9);
        for b in &self.balls {
            if b.landed.is_none() {
                let t = (now - b.thrown) / FLY_S;
                if !(0.0..1.0).contains(&t) {
                    continue;
                }
                let p = b.from.lerp(b.to, t) + DVec3::Y * (4.0 * t * (1.0 - t) * 0.9);
                self.flying.push(
                    commands
                        .spawn((
                            Name::new("snowball"),
                            Transform::from_translation(p),
                            MeshRenderer::new(
                                Shape::Sphere {
                                    radius: SNOWBALL_R,
                                    segments: 10,
                                },
                                white,
                            ),
                        ))
                        .id(),
                );
            } else {
                // Bursting where it landed.
                let t = ((now - b.landed.unwrap_or(now)) / BURST_S).clamp(0.0, 1.0);
                for k in 0..7 {
                    let a = k as f64 * 0.9 + (mix(b.by) % 7) as f64;
                    let d = DVec3::new(a.cos(), 0.6 + 0.25 * (k % 3) as f64, a.sin());
                    let p = b.to + d * (0.08 + 0.4 * t) - DVec3::Y * (1.2 * t * t);
                    let r = (SNOWBALL_R * 0.7 * (1.0 - t as f32)).max(0.005);
                    self.flying.push(
                        commands
                            .spawn((
                                Name::new("snow burst"),
                                Transform::from_translation(p),
                                MeshRenderer::new(
                                    Shape::Sphere {
                                        radius: r,
                                        segments: 6,
                                    },
                                    white,
                                ),
                            ))
                            .id(),
                    );
                }
            }
        }
    }
}

/// Where a goal sends one at the snow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnowGoal {
    pub at: DVec3,
    pub face: Option<DVec3>,
    pub params: [&'static str; 2],
    pub look: Option<DVec3>,
    /// `ball_r` while rolling, `pack_h` while packing.
    pub amount: f64,
}

/// The loop ball `ball` is rolled round: its middle, how far round it has come (0..1), and the
/// ball's place now. The loop ends at the snowman's spot (the base) or beside it (the middle).
fn roll(p: &Play, ball: usize, now: f64) -> (f64, DVec3) {
    let k = ((now - p.since) / ROLL_S[ball]).clamp(0.0, 1.0);
    (k, loop_at(p, ball, k))
}

fn loop_at(p: &Play, ball: usize, k: f64) -> DVec3 {
    let side = DVec3::new(-p.face.z, 0.0, p.face.x);
    let end = if ball == 0 {
        p.spot
    } else {
        p.spot + side * (BALL_R[0] + BALL_R[1] + 0.1)
    };
    let r = ROLL_LOOP_M[ball];
    let s = if ball == 0 { 1.0 } else { -1.0 };
    // The loop's middle out to the side of where it ends; round it once, a little short.
    let mid = end + side * s * r;
    let a0 = std::f64::consts::PI;
    let a = a0 + s * k * std::f64::consts::TAU * 0.9 - s * std::f64::consts::TAU * 0.9;
    mid + (side * s * a.cos() + p.face * a.sin()) * r
}

/// The way the ball goes at the roll's point now.
fn tangent(p: &Play, ball: usize, now: f64) -> DVec3 {
    let k = ((now - p.since) / ROLL_S[ball]).clamp(0.0, 1.0);
    let a = loop_at(p, ball, (k - 0.02).max(0.0));
    let b = loop_at(p, ball, (k + 0.02).min(1.0));
    toward(a, b)
}

/// A child's place in the snowball fight: the even ones on one side, the odd on the other.
fn place_of(p: &Play, i: usize, side: DVec3) -> DVec3 {
    let s = if i.is_multiple_of(2) { -1.0 } else { 1.0 };
    let rank = (i / 2) as f64;
    p.spot + p.face * 2.2 + side * s * (SIDES_M * 0.5 + 0.4 * rank) + p.face * (rank * 1.3 - 0.6)
}

fn look_of(m: &Snowman) -> u64 {
    let q = |v: f64| (v * 40.0).round() as i64;
    mix((
        m.balls.map(|(p, r)| (q(p.x), q(p.y), q(p.z), q(r))),
        (m.dressed * 8.0) as u64,
    ))
}

fn draw_snowman(commands: &mut Commands, m: &Snowman) -> Entity {
    let snow = StandardMaterial::hex(0xeef1f4).with_roughness(0.92);
    let coal = StandardMaterial::hex(0x141414).with_roughness(0.6);
    let carrot = StandardMaterial::hex(0xe0701c).with_roughness(0.7);
    let stick = StandardMaterial::hex(0x4a3422).with_roughness(0.95);
    let root = commands
        .spawn((Name::new("snowman"), Transform::from_translation(m.at)))
        .id();
    let part = |commands: &mut Commands, shape: Shape, mat: StandardMaterial, t: Transform| {
        commands.spawn((t, MeshRenderer::new(shape, mat), ChildOf(root)));
    };
    for (p, r) in m.balls {
        if r <= 0.01 {
            continue;
        }
        part(
            commands,
            Shape::Sphere {
                radius: r as f32,
                segments: 20,
            },
            snow,
            Transform {
                translation: p - m.at,
                // A rolled ball sits a little flat.
                scale: Vec3::new(1.0, 0.92, 1.0),
                ..Default::default()
            },
        );
    }
    let d = m.dressed;
    if d > 0.0 {
        let (mid, mr) = m.balls[1];
        let (head, hr) = m.balls[2];
        let f = m.face;
        let side = DVec3::new(-f.z, 0.0, f.x);
        let rel = |p: DVec3| p - m.at;
        // Coal eyes.
        for s in [-1.0, 1.0] {
            let p = head + (f * 0.92 + side * s * 0.33 + DVec3::Y * 0.22).normalize() * hr;
            part(
                commands,
                Shape::Sphere {
                    radius: 0.022,
                    segments: 8,
                },
                coal,
                Transform::from_translation(rel(p)),
            );
        }
        // Buttons down the middle.
        if d > 0.3 {
            for k in 0..3 {
                let up = 0.45 - 0.35 * k as f64;
                let p = mid + (f + DVec3::Y * up).normalize() * mr;
                part(
                    commands,
                    Shape::Sphere {
                        radius: 0.026,
                        segments: 8,
                    },
                    coal,
                    Transform::from_translation(rel(p)),
                );
            }
        }
        // A carrot nose.
        if d > 0.55 {
            let p = head + f * (hr + 0.06);
            part(
                commands,
                Shape::Cone {
                    radius: 0.028,
                    height: 0.16,
                    segments: 10,
                },
                carrot,
                Transform {
                    translation: rel(p),
                    rotation: Quat::from_rotation_arc(Vec3::Y, f.as_vec3()),
                    ..Default::default()
                },
            );
        }
        // Stick arms.
        if d > 0.8 {
            for s in [-1.0, 1.0] {
                let dir = (side * s + DVec3::Y * 0.45).normalize();
                let p = mid + dir * (mr + 0.18);
                part(
                    commands,
                    Shape::Cylinder {
                        radius: 0.014,
                        height: 0.5,
                        segments: 6,
                    },
                    stick,
                    Transform {
                        translation: rel(p),
                        rotation: Quat::from_rotation_arc(Vec3::Y, dir.as_vec3()),
                        ..Default::default()
                    },
                );
            }
        }
    }
    root
}

/// Off with the snow's poses.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    if let Some(an) = anim {
        for p in PARAMS.into_iter().chain(["ball_r", "pack_h"]) {
            if an.values.get(p).copied().unwrap_or(0.0) != 0.0 {
                an.set(p, 0.0);
            }
        }
    }
}

/// What one out in the snow wants this step.
pub(crate) fn snow_want(s: &Snow, a: &Around, anim: Option<&mut AnimationParams>) -> Option<Want> {
    let g = s.goal_of(a.me)?;
    if let Some(an) = anim {
        for p in PARAMS {
            let v = if g.params.contains(&p) { 1.0 } else { 0.0 };
            if an.values.get(p).copied().unwrap_or(0.0) != v {
                an.set(p, v);
            }
        }
        let (r, h) = match g.params[0] {
            "roll_snow" => (g.amount as f32, 0.0),
            "pack_snow" => (0.0, g.amount as f32),
            _ => (0.0, 0.0),
        };
        for (p, v) in [("ball_r", r), ("pack_h", h)] {
            if an.values.get(p).copied().unwrap_or(0.0) != v {
                an.set(p, v);
            }
        }
    }
    Some(Want {
        activity: Activity::Snow,
        at: Some(g.at),
        facing: g.face.map(|f| f.as_vec3()),
        look: g.look,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(n: u32) -> Entity {
        Entity::from_raw_u32(n).unwrap()
    }

    fn snowed(m: f32) -> SurfaceLayers {
        let mut l = SurfaceLayers::default();
        for c in l.grid.data.iter_mut() {
            c.snow_m = m;
        }
        l
    }

    fn body(n: u32, home: &str, pos: DVec3, child: bool) -> Homebody {
        Homebody {
            who: e(n),
            id: format!("f{n}"),
            pos,
            home: home.into(),
            homemaker: n == 1,
            child,
            free: true,
            calm: true,
        }
    }

    /// Walks everyone toward their goal.
    fn walk(s: &Snow, town: &mut [Homebody], dt: f64) {
        for f in town.iter_mut() {
            if let Some(g) = s.goal_of(f.who) {
                let d = (g.at - f.pos).with_y(0.0);
                f.pos += d.normalize_or_zero() * d.length().min(1.4 * dt);
            }
        }
    }

    #[test]
    fn snow_stepped_into_is_packed_down_into_a_path() {
        let mut l = snowed(0.2);
        let mut s = Snow::default();
        let p = DVec3::new(3.5, 0.0, 3.5);
        s.tread(&mut l, e(1), p);
        assert!((snow_at(&l, p) - 0.16).abs() < 1e-4, "packed once");
        // Standing still packs no more.
        s.tread(&mut l, e(1), p + DVec3::X * 0.1);
        assert!((snow_at(&l, p) - 0.16).abs() < 1e-4);
        for k in 0..40 {
            let q = if k % 2 == 0 { p + DVec3::X } else { p };
            s.tread(&mut l, e(1), q);
        }
        assert!((snow_at(&l, p) - TROD_FLOOR_M).abs() < 1e-4, "trodden down");
        assert!(snow_at(&l, p + DVec3::Z * 3.0) == 0.2, "untrodden");
    }

    #[test]
    fn a_household_sweeps_a_way_from_its_door_and_heaps_the_snow_aside() {
        let mut l = snowed(0.15);
        let mut s = Snow::default();
        let door = DVec3::new(0.5, 0.0, 0.5);
        let mut yards = HashMap::new();
        yards.insert(
            "h.1".to_string(),
            Some(Yard {
                door,
                out: DVec3::Z,
                pile: None,
            }),
        );
        let mut town = vec![body(1, "h.1", door - DVec3::Z, false)];
        let mut events = Vec::new();
        let mut now = 0.0;
        let mut swept = false;
        while now < 200.0 {
            s.tend(
                &town,
                &yards,
                &mut l,
                0.0,
                |_| true,
                3,
                10.0,
                now,
                &mut events,
            );
            swept |= s
                .goal_of(e(1))
                .is_some_and(|g| g.params == ["broom", "sweep"]);
            walk(&s, &mut town, 0.25);
            now += 0.25;
        }
        assert!(swept, "swept with the broom");
        assert!(s.clearing.is_empty(), "done");
        assert!(events.iter().any(|e| e.kind == "snow_cleared"));
        for d in [0.5, 1.5, 2.5, 3.5] {
            let p = door + DVec3::Z * d;
            assert!(snow_at(&l, p) < 0.03, "cleared at {d}: {}", snow_at(&l, p));
        }
        let bank = (0..5)
            .map(|k| snow_at(&l, door + DVec3::Z * k as f64 + DVec3::X))
            .fold(0.0, f32::max)
            .max(
                (0..5)
                    .map(|k| snow_at(&l, door + DVec3::Z * k as f64 - DVec3::X))
                    .fold(0.0, f32::max),
            );
        assert!(bank > 0.2, "heaped beside the way: {bank}");
        assert!(
            snow_at(&l, door + DVec3::Z * 8.0) == 0.15,
            "the street beyond left"
        );
        // Once a day.
        s.tend(
            &town,
            &yards,
            &mut l,
            0.0,
            |_| true,
            3,
            11.0,
            now,
            &mut events,
        );
        assert!(s.clearing.is_empty());
    }

    #[test]
    fn the_children_roll_a_snowman_then_pelt_each_other_with_snowballs() {
        let mut l = snowed(0.15);
        let mut s = Snow::default();
        let mut town: Vec<Homebody> = (0..4)
            .map(|n| {
                body(
                    10 + n,
                    &format!("h.{n}"),
                    DVec3::new(n as f64 * 3.0, 0.0, -6.0),
                    true,
                )
            })
            .collect();
        let yards = HashMap::new();
        let mut events = Vec::new();
        let mut now = 0.0;
        let (mut rolled, mut packed, mut thrown_by) = (false, false, Vec::new());
        let mut flinched = 0;
        while now < 400.0 {
            s.tend(
                &town,
                &yards,
                &mut l,
                0.0,
                |_| true,
                3,
                11.0,
                now,
                &mut events,
            );
            for t in s.triggers.drain(..) {
                if t.1 == "snowball" && !thrown_by.contains(&t.0) {
                    thrown_by.push(t.0);
                }
                flinched += usize::from(t.1 == "flinch");
            }
            for f in &town {
                if let Some(g) = s.goal_of(f.who) {
                    rolled |= g.params[0] == "roll_snow" && g.amount > 0.2;
                    packed |= g.params[0] == "pack_snow";
                }
            }
            walk(&s, &mut town, 0.25);
            now += 0.25;
        }
        assert!(rolled && packed, "rolled and packed");
        let m = &s.snowmen[0];
        for (k, (ball, r)) in m.balls.iter().zip(BALL_R).enumerate() {
            assert!((ball.1 - r).abs() < 0.02, "ball {k}: {:?}", ball);
        }
        assert!(
            m.balls[0].0.y < m.balls[1].0.y && m.balls[1].0.y < m.balls[2].0.y,
            "stacked"
        );
        assert!(flat(m.balls[1].0, m.at) < 0.05 && flat(m.balls[2].0, m.at) < 0.05);
        assert_eq!(m.dressed, 1.0);
        assert!(events.iter().any(|e| e.kind == "snowman"));
        // The rolled loop left bare ground behind it.
        let bare = (0..40)
            .map(|k| {
                loop_at(
                    &Play {
                        kids: vec![],
                        spot: m.at,
                        face: m.face,
                        step: PlayStep::Fight,
                        since: 0.0,
                        man: 0,
                        next: vec![],
                    },
                    0,
                    k as f64 / 40.0,
                )
            })
            .filter(|p| snow_at(&l, *p) < 0.03)
            .count();
        assert!(bare >= 30, "a bare track where the base was rolled: {bare}");
        assert!(thrown_by.len() == 4, "all four threw: {thrown_by:?}");
        assert!(
            s.thrown >= 20 && s.hit >= 6,
            "{} thrown, {} hit",
            s.thrown,
            s.hit
        );
        assert_eq!(flinched as u32, s.hit);
        assert!(s.play.is_none(), "home again");
        assert!(events.iter().filter(|e| e.kind == "snowball").count() as u32 == s.hit);
        // Once a day.
        s.tend(
            &town,
            &yards,
            &mut l,
            0.0,
            |_| true,
            3,
            12.0,
            now,
            &mut events,
        );
        assert!(s.play.is_none());
    }
}
