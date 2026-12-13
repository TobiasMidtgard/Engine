//! Rope ferries: a punt hauled along a rope across water too wide to bridge.
//!
//! A game puts a [`Ferry`] on the punt's entity: its two landings (where riders wait and step
//! ashore), where the punt lies moored at each, how big its deck is and how many it carries.
//! While the ferry runs, every landing pair is a [`NavLinkKind::Ferry`] link, so a resident's
//! path takes the ferry where walking round is longer (the link costs [`LINK_COST_M`] for the
//! wait).
//!
//! Riders come to the landing and queue up along the bank beside it. When the punt lies at
//! their side they step aboard, one to a place on the deck, and stand facing the far bank.
//! The punt sets off once nobody more is coming or it is full, and is hauled over hand over
//! hand on its rope; on the far side they step ashore and go on their way. With the punt over
//! on the other side, the first in the queue calls for it ("Ferry!") and it comes over.
//!
//! A ferry with a ferryman ([`Ferry::ferryman`], a resident whose work spot is at a landing)
//! runs while he is at work: he steps aboard and hauls it (animation param `haul`), answers a
//! call ("Coming!"), and at the end of his day brings it back to his own side and goes home.
//! Out of his hours the ferry lies still and its link is gone, so people walk round or stay
//! put. A ferry without a ferryman is hauled by whoever is aboard: the first rider takes the
//! rope.
//!
//! The punt's place is worked out here, on the residents' step, and put on its transform by
//! the fallback mover with the riders standing on it ([`place_rafts`]).

use bevy_ecs::prelude::*;
use engine_core::math::{DVec2, DVec3, Quat, Vec2, Vec3};
use engine_core::transform::Transform;
use serde::{Deserialize, Serialize};

use crate::nav::{NavLink, NavLinkKind};

/// What the ferry link costs over the crossing's length, meters of walking: the wait.
pub const LINK_COST_M: f32 = 25.0;
/// How long stepping aboard or ashore takes at least, seconds.
pub const STEP_S: f64 = 1.1;
/// The pace one steps aboard or along the bank to the queue, m/s.
pub const STEP_MPS: f64 = 1.2;
/// A punt lies at least this long at a landing before it sets off again, seconds.
pub const MOORED_MIN_S: f64 = 2.5;
/// And waits at most this long for more to come once someone is aboard, seconds.
pub const MOORED_MOST_S: f64 = 12.0;
/// How far back from the water's edge the queue stands, and how far apart, meters.
pub const QUEUE_BACK_M: f64 = 0.9;
pub const QUEUE_GAP_M: f64 = 0.8;
/// The first of the queue stands this far aside of the landing, leaving it clear, meters.
pub const QUEUE_ASIDE_M: f64 = 1.0;
/// A queue gives up after this long without the punt coming, seconds.
pub const WAIT_MOST_S: f64 = 150.0;
/// Room each rider takes on the deck, meters.
pub const PLACE_M: f32 = 0.75;
/// How far in from the deck's rope edge the hauler stands, meters.
pub const HAULER_IN_M: f32 = 0.35;
/// The ferryman steps aboard from his spot within this of a landing, meters.
pub const FERRYMAN_REACH_M: f64 = 4.0;
/// How long after a call the punt sets off to fetch the caller, seconds.
pub const ANSWER_S: f64 = 1.5;

/// A rope ferry, on the punt's entity. Positions are world space; a landing's punt lies at
/// its `docks` entry. The deck's long side runs along the crossing; the rope along its right
/// edge (seen from landing 0 looking over).
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ferry {
    /// Where riders wait and step ashore, one each bank (on the ground).
    pub landings: [DVec3; 2],
    /// Where the punt lies moored at each landing (its deck's middle, on the deck).
    pub docks: [DVec3; 2],
    /// Half the deck: across and along the crossing, meters.
    pub deck: Vec2,
    /// Riders it carries, not counting the ferryman.
    pub seats: usize,
    /// Hauling pace, m/s.
    pub speed: f32,
    /// The resident who works it, if any: then it runs only while he is aboard at work. His
    /// work spot (one his work block takes, such as a workbench) is within
    /// [`FERRYMAN_REACH_M`] of landing 0, the bank the punt goes back to at the end of his day;
    /// he is at work while his day sends him to it.
    pub ferryman: Option<Entity>,
}

impl Default for Ferry {
    fn default() -> Self {
        Self {
            landings: [DVec3::ZERO, DVec3::Z * 10.0],
            docks: [DVec3::Z * 2.0, DVec3::Z * 8.0],
            deck: Vec2::new(1.2, 2.0),
            seats: 6,
            speed: 0.8,
            ferryman: None,
        }
    }
}

impl Ferry {
    /// A ferry between two landings, its punt moored `out` meters out from each.
    pub fn between(a: DVec3, b: DVec3, out: f64) -> Self {
        let d = DVec3::new(b.x - a.x, 0.0, b.z - a.z).normalize_or_zero();
        Self {
            landings: [a, b],
            docks: [a + d * out, b - d * out],
            ..Default::default()
        }
    }

    /// The link a path takes over it.
    pub fn link(&self) -> NavLink {
        NavLink {
            a: self.landings[0],
            b: self.landings[1],
            both_ways: true,
            kind: NavLinkKind::Ferry,
            cost: LINK_COST_M,
        }
    }

    /// Places on the deck (across, along) from its middle, the hauler's first.
    fn places(&self) -> Vec<Vec2> {
        let mut out = vec![Vec2::new(self.deck.x - HAULER_IN_M, 0.0)];
        let cols = ((self.deck.x * 2.0 / PLACE_M).floor() as i32).max(1);
        let rows = ((self.deck.y * 2.0 / PLACE_M).floor() as i32).max(1);
        // Middle rows first, from the rope side inwards.
        let mut cells: Vec<Vec2> = Vec::new();
        for r in 0..rows {
            for c in 0..cols {
                let x = -self.deck.x
                    + PLACE_M * (c as f32 + 0.5)
                    + (self.deck.x * 2.0 - PLACE_M * cols as f32) * 0.5;
                let y = -self.deck.y
                    + PLACE_M * (r as f32 + 0.5)
                    + (self.deck.y * 2.0 - PLACE_M * rows as f32) * 0.5;
                cells.push(Vec2::new(x, y));
            }
        }
        cells.retain(|p| p.distance(out[0]) > PLACE_M * 0.9);
        cells.sort_by(|a, b| a.y.abs().total_cmp(&b.y.abs()).then(b.x.total_cmp(&a.x)));
        out.extend(cells);
        out
    }
}

/// How far along a rider is in getting on or off.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Stage {
    /// Stepping aboard from `from` since `t0`, taking `secs`.
    Boarding {
        from: DVec3,
        t0: f64,
        secs: f64,
    },
    Aboard,
    /// Stepping ashore at `bank` since `t0`.
    Alighting {
        t0: f64,
        bank: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Rider {
    who: Entity,
    /// The bank it boarded at; it gets off at the other.
    from: usize,
    /// Its place on the deck (index into [`Ferry::places`]).
    place: usize,
    stage: Stage,
    /// It hauls (no ferryman): stands at the rope.
    hauls: bool,
}

#[derive(Debug, Clone, PartialEq)]
struct Waiter {
    who: Entity,
    since: f64,
    /// Where its path led when it joined.
    goal: Option<DVec3>,
}

/// One ferry's state.
#[derive(Debug, Clone)]
struct Run {
    ferry: Entity,
    cfg: Ferry,
    places: Vec<Vec2>,
    /// 0 at landing 0's dock, 1 at landing 1's.
    at: f64,
    /// The bank it lies at, and since when; None while crossing.
    moored: Option<(usize, f64)>,
    /// The bank it is hauled to while crossing.
    to: usize,
    riders: Vec<Rider>,
    queues: [Vec<Waiter>; 2],
    /// The ferryman aboard (at the rope), and whether he is still at work.
    ferryman_aboard: bool,
    on_duty: bool,
    /// When the ferryman, his day done, stepped ashore at his bank.
    ferryman_off: Option<f64>,
    /// When each bank last called for it.
    called: [f64; 2],
    /// Where the punt is and which way it faces (yaw), this step.
    pos: DVec3,
    yaw: f32,
    /// Hauling this step.
    hauling: bool,
    /// Whether it runs (the link is there).
    running: bool,
    /// Crossings made.
    crossings: u32,
}

impl Run {
    fn new(ferry: Entity, cfg: Ferry) -> Self {
        let places = cfg.places();
        let mut r = Self {
            ferry,
            places,
            at: 0.0,
            moored: Some((0, f64::NEG_INFINITY)),
            to: 0,
            riders: Vec::new(),
            queues: [Vec::new(), Vec::new()],
            ferryman_aboard: false,
            on_duty: false,
            ferryman_off: None,
            called: [f64::NEG_INFINITY; 2],
            pos: cfg.docks[0],
            yaw: 0.0,
            hauling: false,
            running: cfg.ferryman.is_none(),
            crossings: 0,
            cfg,
        };
        r.place(0.0);
        r
    }

    fn forward(&self) -> DVec3 {
        let d = self.cfg.docks[1] - self.cfg.docks[0];
        DVec3::new(d.x, 0.0, d.z).normalize_or_zero()
    }

    fn place(&mut self, now: f64) {
        let s = self.at.clamp(0.0, 1.0);
        let e = s * s * (3.0 - 2.0 * s);
        let bob = if self.moored.is_none() {
            0.012 * (now * 2.7).sin()
        } else {
            0.0
        };
        self.pos = self.cfg.docks[0].lerp(self.cfg.docks[1], e) + DVec3::Y * bob;
        let f = self.forward();
        self.yaw = (-f.x as f32).atan2(-f.z as f32);
    }

    /// A deck place in the world, and the yaw facing the way to `bank`.
    fn spot(&self, place: usize, bank: usize) -> (DVec3, f32) {
        let f = self.forward();
        let right = DVec3::new(-f.z, 0.0, f.x);
        let p = self.places[place.min(self.places.len() - 1)];
        let at = self.pos + right * p.x as f64 + f * p.y as f64;
        let face = if bank == 1 { f } else { -f };
        (at, (-face.x as f32).atan2(-face.z as f32))
    }

    /// Where the `k`th of a bank's queue stands, facing the water.
    fn queue_spot(&self, bank: usize, k: usize) -> (DVec3, Vec3) {
        let land = self.cfg.landings[bank];
        let dock = self.cfg.docks[bank];
        let out = DVec3::new(dock.x - land.x, 0.0, dock.z - land.z).normalize_or_zero();
        let aside = DVec3::new(-out.z, 0.0, out.x);
        let at = land - out * QUEUE_BACK_M + aside * (QUEUE_ASIDE_M + QUEUE_GAP_M * k as f64);
        (at, out.as_vec3())
    }

    fn aboard(&self) -> usize {
        self.riders.len()
    }

    fn free_place(&self) -> Option<usize> {
        let ferryman = self.cfg.ferryman.is_some();
        // With a ferryman the rope's place is his.
        let first = usize::from(ferryman);
        (first..self.places.len())
            .find(|p| !self.riders.iter().any(|r| r.place == *p))
            .filter(|_| self.aboard() < self.cfg.seats)
    }

    fn stepping(&self) -> bool {
        self.riders.iter().any(|r| r.stage != Stage::Aboard)
    }
}

/// Every ferry's state, kept on the residents' step.
#[derive(Resource, Debug, Default, Clone)]
pub struct Ferries {
    runs: Vec<Run>,
    /// Who stepped ashore this step (their path goes on from the landing).
    landed: Vec<Entity>,
    /// Calls for the punt and answers this step, for barks: (who, at, line).
    pub(crate) said: Vec<(Entity, DVec3, crate::bark::BarkLine)>,
    /// Crossings this step: (ferry, riders, to bank), for story events.
    pub(crate) crossed: Vec<(Entity, usize, usize)>,
}

impl Ferries {
    /// Keep the runs to the ferries there are (in their order).
    pub(crate) fn sync<'a>(&mut self, ferries: impl Iterator<Item = (Entity, &'a Ferry)>) {
        let mut runs = Vec::new();
        for (e, f) in ferries {
            let run = match self.runs.iter().position(|r| r.ferry == e) {
                Some(i) => {
                    let mut r = self.runs.swap_remove(i);
                    if r.cfg != *f {
                        r.places = f.places();
                        r.cfg = f.clone();
                    }
                    r
                }
                None => Run::new(e, f.clone()),
            };
            runs.push(run);
        }
        self.runs = runs;
    }

    /// The links of the ferries that run.
    pub fn links(&self) -> Vec<NavLink> {
        self.runs
            .iter()
            .filter(|r| r.running)
            .map(|r| r.cfg.link())
            .collect()
    }

    /// Where a ferry's punt is and its yaw.
    pub fn raft(&self, ferry: Entity) -> Option<(DVec3, f32)> {
        self.runs
            .iter()
            .find(|r| r.ferry == ferry)
            .map(|r| (r.pos, r.yaw))
    }

    /// Who is aboard a ferry (riders, not the ferryman).
    pub fn riders(&self, ferry: Entity) -> Vec<Entity> {
        self.runs
            .iter()
            .find(|r| r.ferry == ferry)
            .map(|r| r.riders.iter().map(|r| r.who).collect())
            .unwrap_or_default()
    }

    /// Who queues at a ferry's bank.
    pub fn queue(&self, ferry: Entity, bank: usize) -> Vec<Entity> {
        self.runs
            .iter()
            .find(|r| r.ferry == ferry)
            .map(|r| r.queues[bank.min(1)].iter().map(|w| w.who).collect())
            .unwrap_or_default()
    }

    /// Crossings a ferry has made.
    pub fn crossings(&self, ferry: Entity) -> u32 {
        self.runs
            .iter()
            .find(|r| r.ferry == ferry)
            .map_or(0, |r| r.crossings)
    }

    /// Whether a ferry runs.
    pub fn running(&self, ferry: Entity) -> bool {
        self.runs.iter().any(|r| r.ferry == ferry && r.running)
    }

    /// Whether `who` waits for, rides or works a ferry.
    pub fn busy(&self, who: Entity) -> bool {
        self.runs.iter().any(|r| {
            r.riders.iter().any(|x| x.who == who)
                || r.queues.iter().any(|q| q.iter().any(|w| w.who == who))
                || (r.cfg.ferryman == Some(who) && r.ferryman_aboard)
        })
    }

    /// Whether `who` stepped ashore this step.
    pub(crate) fn landed(&self, who: Entity) -> bool {
        self.landed.contains(&who)
    }

    /// `who`'s path reaches a ferry link from `a` to `b`: it joins the queue at that bank.
    /// False if no running ferry has those landings.
    pub(crate) fn join(
        &mut self,
        who: Entity,
        a: DVec3,
        b: DVec3,
        goal: Option<DVec3>,
        now: f64,
    ) -> bool {
        let near = |p: DVec3, q: DVec3| DVec2::new(p.x - q.x, p.z - q.z).length() < 0.6;
        for r in &mut self.runs {
            if !r.running {
                continue;
            }
            let bank = if near(r.cfg.landings[0], a) && near(r.cfg.landings[1], b) {
                0
            } else if near(r.cfg.landings[1], a) && near(r.cfg.landings[0], b) {
                1
            } else {
                continue;
            };
            if !r.queues[bank].iter().any(|w| w.who == who) {
                r.queues[bank].push(Waiter {
                    who,
                    since: now,
                    goal,
                });
            }
            return true;
        }
        false
    }

    /// The ferries' step: who boards and alights, when each punt sets off, where it is.
    /// `ferryman_on` says, for a ferryman, where the spot his day sends him to is and where
    /// he is.
    pub(crate) fn tend(
        &mut self,
        now: f64,
        dt: f64,
        ferryman_on: impl Fn(Entity) -> Option<(Option<DVec3>, DVec3)>,
    ) {
        self.landed.clear();
        self.said.clear();
        self.crossed.clear();
        for r in &mut self.runs {
            // The ferryman: aboard while at work once at a landing the punt lies at.
            if let Some(fm) = r.cfg.ferryman {
                match ferryman_on(fm) {
                    Some((spot, at)) => {
                        // At work while the spot his day sends him to is by landing 0.
                        let land = r.cfg.landings[0];
                        let duty = spot.is_some_and(|s| {
                            DVec2::new(s.x - land.x, s.z - land.z).length() < FERRYMAN_REACH_M
                        });
                        r.on_duty = duty;
                        if duty
                            && !r.ferryman_aboard
                            && r.ferryman_off.is_none()
                            && let Some((bank, _)) = r.moored
                        {
                            let land = r.cfg.landings[bank];
                            if DVec2::new(at.x - land.x, at.z - land.z).length() < FERRYMAN_REACH_M
                            {
                                r.ferryman_aboard = true;
                            }
                        }
                    }
                    None => {
                        r.on_duty = false;
                        r.ferryman_aboard = false;
                    }
                }
            }
            let manned = r.cfg.ferryman.is_none() || r.ferryman_aboard;
            r.running = r.cfg.ferryman.is_none() || (r.on_duty && r.ferryman_aboard);
            // A queue gives up when the punt isn't coming.
            for q in &mut r.queues {
                q.retain(|w| now - w.since < WAIT_MOST_S);
            }
            if !r.running {
                for q in &mut r.queues {
                    q.clear();
                }
            }
            r.hauling = false;
            match r.moored {
                Some((bank, since)) => {
                    // Stepping on and off.
                    let mut gone = Vec::new();
                    for x in &mut r.riders {
                        match x.stage {
                            Stage::Boarding { t0, secs, .. } if now - t0 >= secs => {
                                x.stage = Stage::Aboard;
                            }
                            // Over, or the ferry has stopped: ashore.
                            Stage::Aboard if x.from != bank || !r.running => {
                                x.stage = Stage::Alighting { t0: now, bank };
                            }
                            Stage::Alighting { t0, .. } if now - t0 >= STEP_S => gone.push(x.who),
                            _ => {}
                        }
                    }
                    r.riders.retain(|x| !gone.contains(&x.who));
                    self.landed.extend(gone);
                    // The queue steps aboard while there is room, once the last are off.
                    let alighting = r
                        .riders
                        .iter()
                        .any(|x| matches!(x.stage, Stage::Alighting { .. }));
                    if r.running && !alighting {
                        while !r.queues[bank].is_empty() {
                            let Some(place) = r.free_place() else {
                                break;
                            };
                            let w = r.queues[bank].remove(0);
                            let (from, _) = r.queue_spot(bank, 0);
                            let hauls =
                                r.cfg.ferryman.is_none() && !r.riders.iter().any(|x| x.hauls);
                            let place = if hauls { 0 } else { place };
                            let (to, _) = r.spot(place, 1 - bank);
                            let secs = (from.distance(to) / STEP_MPS).max(STEP_S)
                                + 0.35 * r.riders.len() as f64;
                            r.riders.push(Rider {
                                who: w.who,
                                from: bank,
                                place,
                                stage: Stage::Boarding {
                                    from: DVec3::NAN,
                                    t0: now,
                                    secs,
                                },
                                hauls,
                            });
                        }
                    }
                    let other = 1 - bank;
                    let waited = now - since;
                    let full = r.free_place().is_none();
                    let off_duty_home = r.cfg.ferryman.is_some() && r.ferryman_aboard && !r.on_duty;
                    let go = if !manned || r.stepping() || waited < MOORED_MIN_S {
                        false
                    } else if off_duty_home {
                        // The ferryman's day is done: back to his own bank (where he
                        // stepped aboard: landing 0 is his), then ashore.
                        bank != 0
                    } else if !r.running {
                        false
                    } else if r.aboard() > 0 {
                        full || r.queues[bank].is_empty() || waited >= MOORED_MOST_S
                    } else if let Some(w) = r.queues[other].first() {
                        // Empty, with someone over the water: they call, then it comes.
                        if r.called[other] < w.since {
                            r.called[other] = now;
                            let (at, _) = r.queue_spot(other, 0);
                            self.said.push((w.who, at, crate::bark::BarkLine::Ferry));
                            false
                        } else {
                            now - r.called[other] >= ANSWER_S
                        }
                    } else {
                        false
                    };
                    if off_duty_home && bank == 0 && r.riders.is_empty() && waited >= MOORED_MIN_S {
                        r.ferryman_aboard = false;
                        r.ferryman_off = Some(now);
                    }
                    if go {
                        if r.aboard() == 0 {
                            if let Some(fm) = r.cfg.ferryman {
                                self.said.push((fm, r.pos, crate::bark::BarkLine::Coming));
                            }
                        } else {
                            self.crossed.push((r.ferry, r.aboard(), other));
                        }
                        r.moored = None;
                        r.to = other;
                    }
                }
                None => {
                    let len = r.cfg.docks[0].distance(r.cfg.docks[1]).max(0.5);
                    let step = r.cfg.speed as f64 * dt / len;
                    r.hauling = true;
                    if r.to == 1 {
                        r.at = (r.at + step).min(1.0);
                        if r.at >= 1.0 {
                            r.moored = Some((1, now));
                            r.crossings += 1;
                        }
                    } else {
                        r.at = (r.at - step).max(0.0);
                        if r.at <= 0.0 {
                            r.moored = Some((0, now));
                            r.crossings += 1;
                        }
                    }
                }
            }
            r.place(now);
        }
    }

    /// What `who` does about a ferry this step, if anything: walk along the bank to its
    /// place in the queue (`Walk`), or be held (stepping on or off, aboard, at the rope).
    /// `goal` is where its path leads now and `going` whether it is on its way: a queuer
    /// whose way has changed leaves the queue.
    pub(crate) fn act(
        &mut self,
        who: Entity,
        pos: DVec3,
        goal: Option<DVec3>,
        going: bool,
        now: f64,
    ) -> Option<FerryAct> {
        for r in &mut self.runs {
            if r.cfg.ferryman == Some(who)
                && let Some(t0) = r.ferryman_off
            {
                // Off duty at his own bank: stepping ashore.
                let k = (now - t0) / STEP_S;
                if k < 1.0 {
                    let (deck, _) = r.spot(0, 0);
                    let land = r.cfg.landings[0];
                    return Some(FerryAct::Held {
                        at: deck.lerp(land, k.clamp(0.0, 1.0)),
                        yaw: walk_yaw(deck, land).unwrap_or(r.yaw),
                        walk: true,
                        haul: false,
                    });
                }
                r.ferryman_off = None;
            }
            if r.cfg.ferryman == Some(who) && r.ferryman_aboard {
                let to = r.moored.map_or(r.to, |(b, _)| 1 - b);
                let (at, yaw) = r.spot(0, to);
                return Some(FerryAct::Held {
                    at,
                    yaw,
                    walk: false,
                    haul: r.hauling,
                });
            }
            if let Some(i) = r.riders.iter().position(|x| x.who == who) {
                let x = r.riders[i];
                let to = 1 - x.from;
                let (deck, yaw) = r.spot(x.place, to);
                return Some(match x.stage {
                    Stage::Boarding { from, t0, secs } => {
                        let from = if from.is_nan() {
                            r.riders[i].stage = Stage::Boarding {
                                from: pos,
                                t0,
                                secs,
                            };
                            pos
                        } else {
                            from
                        };
                        let k = ((now - t0) / secs).clamp(0.0, 1.0);
                        FerryAct::Held {
                            at: from.lerp(deck, k),
                            yaw: walk_yaw(from, deck).unwrap_or(yaw),
                            walk: k < 1.0,
                            haul: false,
                        }
                    }
                    Stage::Aboard => FerryAct::Held {
                        at: deck,
                        yaw,
                        walk: false,
                        haul: x.hauls && r.hauling,
                    },
                    Stage::Alighting { t0, bank } => {
                        let land = r.cfg.landings[bank];
                        let k = ((now - t0) / STEP_S).clamp(0.0, 1.0);
                        FerryAct::Held {
                            at: deck.lerp(land, k),
                            yaw: walk_yaw(deck, land).unwrap_or(yaw),
                            walk: true,
                            haul: false,
                        }
                    }
                });
            }
            for bank in 0..2 {
                if let Some(k) = r.queues[bank].iter().position(|w| w.who == who) {
                    if !going
                        || r.queues[bank][k]
                            .goal
                            .is_some_and(|g| goal.is_none_or(|n| n.distance(g) > 1.0))
                    {
                        // It wants to go elsewhere now.
                        r.queues[bank].remove(k);
                        return None;
                    }
                    let (at, face) = r.queue_spot(bank, k);
                    return Some(FerryAct::Walk { to: at, face });
                }
            }
        }
        None
    }
}

fn walk_yaw(a: DVec3, b: DVec3) -> Option<f32> {
    let d = DVec3::new(b.x - a.x, 0.0, b.z - a.z);
    (d.length() > 0.05).then(|| (-d.x as f32).atan2(-d.z as f32))
}

/// What a resident does about a ferry this step ([`Ferries::act`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum FerryAct {
    /// Walk along the bank to its place in the queue, then stand facing the water.
    Walk { to: DVec3, face: Vec3 },
    /// Held on the deck or stepping on or off; `haul` while hauling the rope.
    Held {
        at: DVec3,
        yaw: f32,
        walk: bool,
        haul: bool,
    },
}

/// The punts and boats the fallback mover places: a [`Ferry`]'s or a
/// [`crate::boats::FishingBoat`]'s entity, never something walking.
pub(crate) type Rafts<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static mut Transform),
    (
        Or<(With<Ferry>, With<crate::boats::FishingBoat>)>,
        Without<engine_world::MoveIntent>,
    ),
>;

/// Put each punt and boat where its run says (FixedUpdate, in the fallback mover's step).
pub(crate) fn place_rafts(ferries: &Ferries, boats: &crate::boats::Boats, rafts: &mut Rafts) {
    for (e, mut t) in rafts.iter_mut() {
        if let Some((at, yaw)) = ferries.raft(e).or_else(|| boats.boat(e)) {
            let q = Quat::from_rotation_y(yaw);
            if t.translation != at || t.rotation != q {
                t.translation = at;
                t.rotation = q;
            }
        }
    }
}
