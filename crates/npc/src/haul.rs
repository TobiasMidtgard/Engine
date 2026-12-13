//! Goods on the move: the barge comes in to the quay, the dockers carry its cargo up to the
//! warehouse's pile, and porters take what the shops, stalls, workshops and the inn run short
//! of from the pile to their doorsteps, where it goes down as the day's trade uses it.
//!
//! * **The places.** A town lays out three kinds of [`UseSpot`] (as [`crate::populace`]
//!   does): a *landing* (`Other("landing")`, where a docker stands at the quay's edge, facing
//!   the water), a warehouse's *store* (`Other("store")`, the pile, facing the way in to it)
//!   and a *doorstep* (`Other("doorstep")`, beside a shop's door or a stall, facing the lane;
//!   its `action` names what it takes: "crate", "sack" or "barrel"). A landing and a store
//!   belong to a warehouse's crew by their `owner` ("faction.<room>"). Each doorstep is served
//!   from the nearest store within [`SERVE_M`].
//! * **The barge.** At [`ARRIVE_H`] on a working day a laden barge ties up alongside each
//!   landing ([`barge_cargo`] pieces, the kinds the stores' doorsteps take) and stays till it is
//!   empty ([`CAST_OFF_S`] after) or the evening ([`LEAVE_H`]). A docker shouts it in.
//! * **The hands.** Any of a crew in its working hours and free takes the next load: first a
//!   doorstep with nothing left, then the barge, then any doorstep short of [`DOORSTEP_MOST`].
//!   It walks to the pick-up, lifts (trigger `lift_load`, [`LIFT_S`]; the piece leaves the pile
//!   as the hands close on it, [`GRIPPED_S`]), carries it to the store or the doorstep, sets it
//!   down (trigger `set_down_load`, [`SET_DOWN_S`]; on the pile as the hands let go,
//!   [`RELEASED_S`]) and pauses a moment before the next. From the lift to the end of the
//!   set-down the params `carry_load` and `carry_crate` / `carry_sack` / `carry_barrel` are up;
//!   the animation module draws the piece in the hands. Hauls cross the town
//!   on foot, over the bridges.
//! * **The doorsteps.** Each loses a piece every [`USE_H`] of the trading day (its own time
//!   in the hour), so the porters keep going all day. Every pile is shown as stacked pieces.
//!
//! Story events: `barge_in` (place the landing's owner, amount its cargo), `unload_goods` as
//! each piece reaches the store and `deliver_goods` at a doorstep (actor; item the kind).
//! Barks: `barge_in` (shouted), `heave` lifting off the barge, `delivered` at a doorstep.
//!
//! As on any working waterfront before cranes: the lighter or barge alongside, the cargo carried
//! up on backs and shoulders (sacks on the shoulder, crates before the chest, kegs hugged), the
//! warehouse's stacks, and porters taking goods on to the shops in the lanes.
//!
//! [`UseSpot`]: engine_world::UseSpot

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::days::{Activity, Around, Want};

/// When barges come in (hours): one at first light, one after noon.
pub const ARRIVE_H: [f64; 2] = [5.5, 12.5];
/// A barge not yet in this long after its hour waits for the next day (hours).
pub const ARRIVE_LATE_H: f64 = 3.0;
/// Barges cast off by this hour, with whatever is still aboard.
pub const LEAVE_H: f64 = 19.5;
/// An emptied barge casts off this long after (s).
pub const CAST_OFF_S: f64 = 25.0;
/// Most pieces a barge carries, a store holds, a doorstep wants.
pub const BARGE_MOST: usize = 18;
pub const STORE_MOST: usize = 12;
pub const DOORSTEP_MOST: usize = 3;
/// A doorstep this far (flat meters) from every store is served by none.
pub const SERVE_M: f64 = 160.0;
/// The trading day, when doorsteps use up their goods (hours), and how often each does.
pub const TRADE_H: [f64; 2] = [8.0, 19.0];
pub const USE_H: f64 = 1.4;
/// Lifting and setting down (s).
pub const LIFT_S: f64 = 1.6;
pub const SET_DOWN_S: f64 = 1.3;
/// When the hands close on the piece after the lift begins, and let go of it after the set-down
/// begins (s): the animation module's `LOAD_GRIPPED` and `LOAD_RELEASED`, which draw the piece
/// in the hands between.
pub const GRIPPED_S: f64 = 0.55;
pub const RELEASED_S: f64 = 0.85;
/// Between loads (s): this, and up to [`PAUSE_SPREAD_S`] more of the hand's own.
pub const PAUSE_S: f64 = 3.0;
pub const PAUSE_SPREAD_S: f64 = 6.0;
/// Close enough to a pick-up or a drop (flat meters).
pub const THERE_M: f64 = 0.7;
/// A load not done in this long is given up (s).
pub const MOST_S: f64 = 300.0;
/// A hand lifts from a pile or sets down on it this far from its front pieces' middles (m):
/// the lift reaches 0.5 m ahead of the feet.
pub const STAND_M: f64 = 0.76;
/// Where a barge lies off its landing: its middle this far out (m), its deck this far down.
pub const BARGE_OUT_M: f64 = 2.3;
pub const BARGE_DOWN_M: f64 = 0.55;
/// A shout carries this far to the dockers (m).
const SHOUT_M: f64 = 45.0;

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn unit(seed: u64) -> f64 {
    (seed >> 11) as f64 / (1u64 << 53) as f64
}

/// A piece of cargo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Goods {
    #[default]
    Crate,
    Sack,
    Barrel,
}

impl Goods {
    pub const ALL: [Goods; 3] = [Goods::Crate, Goods::Sack, Goods::Barrel];

    pub fn name(self) -> &'static str {
        match self {
            Goods::Crate => "crate",
            Goods::Sack => "sack",
            Goods::Barrel => "barrel",
        }
    }

    pub fn from_name(s: &str) -> Goods {
        match s {
            "sack" => Goods::Sack,
            "barrel" => Goods::Barrel,
            _ => Goods::Crate,
        }
    }

    /// Its animation param while carried.
    pub fn param(self) -> &'static str {
        match self {
            Goods::Crate => "carry_crate",
            Goods::Sack => "carry_sack",
            Goods::Barrel => "carry_barrel",
        }
    }

    /// How tall it stands in a stack (m).
    pub fn height(self) -> f64 {
        match self {
            Goods::Crate => 0.5,
            Goods::Sack => 0.3,
            Goods::Barrel => 0.68,
        }
    }
}

/// What a spot is to the hauling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SiteKind {
    Landing,
    Store,
    Doorstep,
}

impl SiteKind {
    pub fn of(kind: &engine_world::SpotKind) -> Option<SiteKind> {
        match kind {
            engine_world::SpotKind::Other(s) => match s.as_str() {
                "landing" => Some(SiteKind::Landing),
                "store" => Some(SiteKind::Store),
                "doorstep" => Some(SiteKind::Doorstep),
                _ => None,
            },
            _ => None,
        }
    }
}

/// A landing, a store or a doorstep this step (from the planner's spots).
#[derive(Debug, Clone, PartialEq)]
pub struct Site {
    pub spot: Entity,
    pub kind: SiteKind,
    pub owner: String,
    pub at: DVec3,
    /// Flat: out over the water at a landing, the way in to a pile.
    pub facing: DVec3,
    /// What a doorstep takes.
    pub goods: Goods,
}

/// One who may haul this step (from the planner).
#[derive(Debug, Clone)]
pub struct Hand {
    pub who: Entity,
    pub pos: DVec3,
    /// Its record id and groups (whose landings and stores it works).
    pub id: String,
    pub groups: Vec<String>,
    /// In its working hours.
    pub at_work: bool,
    /// Calm (not taken up by something else).
    pub calm: bool,
}

impl Hand {
    fn of(&self, owner: &str) -> bool {
        !owner.is_empty() && (self.id == owner || self.groups.iter().any(|g| g == owner))
    }
}

/// A pile shown in the town: a barge's cargo (by its landing), a store or a doorstep.
#[derive(Debug, Clone, PartialEq)]
pub struct Pile {
    pub spot: Entity,
    pub kind: SiteKind,
    pub owner: String,
    pub at: DVec3,
    pub facing: DVec3,
    pub goods: Goods,
    pub items: Vec<Goods>,
    /// A barge alongside (landings only), and since when it has been empty.
    pub moored: bool,
    empty_since: Option<f64>,
    /// The last trading tick a doorstep used a piece in: (day, tick).
    used: (u64, i64),
    /// What is shown, and its entities.
    shown_items: Option<Vec<Goods>>,
    shown: Vec<Entity>,
    hull: Option<Entity>,
}

impl Pile {
    /// Where a hand stands to lift from it or set down on it, and the way it faces then.
    pub fn stand(&self) -> (DVec3, DVec3) {
        match self.kind {
            SiteKind::Landing => (self.at, self.facing),
            SiteKind::Store => (self.at + self.facing * STAND_M, -self.facing),
            SiteKind::Doorstep => (self.at + self.facing * STAND_M, -self.facing),
        }
    }

    /// The middle of the barge alongside a landing, at its deck.
    pub fn barge(&self) -> DVec3 {
        self.at + self.facing * BARGE_OUT_M - DVec3::Y * BARGE_DOWN_M
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stage {
    Going,
    Lifting { since: f64 },
    Carrying,
    Setting { since: f64 },
}

/// One load being carried.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub who: Entity,
    /// From a barge (by its landing) or a store, to a store or a doorstep (by spot).
    pub from: Entity,
    pub to: Entity,
    pub goods: Goods,
    pub stage: Stage,
    pub since: f64,
    /// Where it stands now, facing, looking at.
    pub place: DVec3,
    pub face: DVec3,
    pub look: DVec3,
    /// The piece is in its hands (off the pile, not yet set down).
    has: bool,
}

impl Job {
    /// It has the piece (taken off one pile, not yet on the other).
    pub fn carrying(&self) -> bool {
        self.has
    }

    /// Lifting, carrying or setting down: its arms are on the load.
    pub fn holding(&self) -> bool {
        !matches!(self.stage, Stage::Going)
    }
}

/// The town's hauling.
#[derive(Resource, Debug, Default, Clone)]
pub struct Haul {
    /// No barges and no hauling (a test or a scene that needs the quay still).
    pub quiet: bool,
    pub piles: Vec<Pile>,
    pub jobs: Vec<Job>,
    /// Barges come: (landing, day, which of the day's).
    arrived: Vec<(Entity, u64, usize)>,
    /// When each hand last set a load down, and how many it has carried.
    rested: Vec<(Entity, f64, u32)>,
    pub(crate) said: Vec<(Entity, DVec3, BarkLine)>,
    pub(crate) triggers: Vec<(Entity, &'static str)>,
    left: Vec<Entity>,
    gone: Vec<Entity>,
}

/// How many pieces the `k`th barge of `day` at `landing` brings.
pub fn barge_cargo(landing: Entity, day: u64, k: usize) -> usize {
    let s = mix((landing.index_u32(), day, k, "barge"));
    (9 + (s % 7) as usize).min(BARGE_MOST)
}

impl Haul {
    pub fn of(&self, who: Entity) -> Option<&Job> {
        self.jobs.iter().find(|j| j.who == who)
    }

    pub fn busy(&self, who: Entity) -> bool {
        self.of(who).is_some()
    }

    pub fn pile(&self, spot: Entity) -> Option<&Pile> {
        self.piles.iter().find(|p| p.spot == spot)
    }

    /// Pieces of `goods` in pile `spot` not yet spoken for.
    fn free(&self, spot: Entity, goods: Goods) -> usize {
        let have = self
            .pile(spot)
            .map_or(0, |p| p.items.iter().filter(|g| **g == goods).count());
        let taken = self
            .jobs
            .iter()
            .filter(|j| {
                j.from == spot
                    && j.goods == goods
                    && matches!(j.stage, Stage::Going | Stage::Lifting { .. })
            })
            .count();
        have.saturating_sub(taken)
    }

    /// Pieces on their way to pile `spot`.
    fn coming(&self, spot: Entity) -> usize {
        self.jobs.iter().filter(|j| j.to == spot).count()
    }

    /// The store serving each doorstep: (doorstep, store).
    fn served(&self) -> Vec<(Entity, Entity)> {
        self.piles
            .iter()
            .filter(|d| d.kind == SiteKind::Doorstep)
            .filter_map(|d| {
                self.piles
                    .iter()
                    .filter(|s| s.kind == SiteKind::Store && flat(s.at, d.at) < SERVE_M)
                    .min_by(|a, b| flat(a.at, d.at).total_cmp(&flat(b.at, d.at)))
                    .map(|s| (d.spot, s.spot))
            })
            .collect()
    }

    /// Kinds the doorsteps a store serves take, weighted (each kind at least once).
    fn wanted_kinds(&self, store: Option<Entity>, served: &[(Entity, Entity)]) -> Vec<Goods> {
        let mut kinds: Vec<Goods> = served
            .iter()
            .filter(|(_, s)| store.is_none_or(|st| st == *s))
            .filter_map(|(d, _)| self.pile(*d).map(|p| p.goods))
            .collect();
        if kinds.is_empty() {
            kinds = Goods::ALL.to_vec();
        }
        kinds
    }

    /// Keeps the piles in step with the town's spots (new ones stocked; gone ones put away).
    pub(crate) fn sites(&mut self, sites: &[Site]) {
        let mut gone: Vec<usize> = Vec::new();
        for (k, p) in self.piles.iter().enumerate() {
            if !sites.iter().any(|s| s.spot == p.spot) {
                gone.push(k);
            }
        }
        for k in gone.into_iter().rev() {
            let p = self.piles.remove(k);
            self.gone.extend(p.shown);
            self.gone.extend(p.hull);
        }
        let new: Vec<&Site> = sites
            .iter()
            .filter(|s| !self.piles.iter().any(|p| p.spot == s.spot))
            .collect();
        for s in &new {
            self.piles.push(Pile {
                spot: s.spot,
                kind: s.kind,
                owner: s.owner.clone(),
                at: s.at,
                facing: s.facing,
                goods: s.goods,
                items: Vec::new(),
                moored: false,
                empty_since: None,
                used: (u64::MAX, 0),
                shown_items: None,
                shown: Vec::new(),
                hull: None,
            });
        }
        for p in &mut self.piles {
            if let Some(s) = sites.iter().find(|s| s.spot == p.spot) {
                p.at = s.at;
                p.facing = s.facing;
                p.owner.clone_from(&s.owner);
                p.goods = s.goods;
            }
        }
        // New stores and doorsteps start part stocked (the town was trading before we came).
        if new.iter().any(|s| s.kind != SiteKind::Landing) {
            let served = self.served();
            for s in new {
                let seed = mix((s.spot.index_u32(), "stock"));
                let items: Vec<Goods> = match s.kind {
                    SiteKind::Landing => continue,
                    SiteKind::Doorstep => vec![s.goods; (seed % 2) as usize],
                    SiteKind::Store => {
                        let kinds = self.wanted_kinds(Some(s.spot), &served);
                        (0..5 + (seed % 4) as usize)
                            .map(|n| kinds[(mix((seed, n)) % kinds.len() as u64) as usize])
                            .collect()
                    }
                };
                if let Some(p) = self.piles.iter_mut().find(|p| p.spot == s.spot) {
                    p.items = items;
                }
            }
        }
    }

    /// One step: barges in and out, doorsteps trading, loads taken, carried and set down.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tend(
        &mut self,
        hands: &[Hand],
        day: u64,
        hour: f64,
        working_day: bool,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        self.said.clear();
        self.triggers.clear();
        let served = self.served();
        // Barges in.
        if !self.quiet && working_day {
            for (k, &due) in ARRIVE_H.iter().enumerate() {
                if !(due..due + ARRIVE_LATE_H).contains(&hour) || hour >= LEAVE_H {
                    continue;
                }
                let landings: Vec<Entity> = self
                    .piles
                    .iter()
                    .filter(|p| p.kind == SiteKind::Landing && !p.moored)
                    .map(|p| p.spot)
                    .collect();
                for l in landings {
                    if self
                        .arrived
                        .iter()
                        .any(|a| a.0 == l && a.1 == day && a.2 == k)
                    {
                        continue;
                    }
                    self.arrived.push((l, day, k));
                    let n = barge_cargo(l, day, k);
                    let store = self
                        .piles
                        .iter()
                        .filter(|s| s.kind == SiteKind::Store)
                        .min_by(|a, b| {
                            let at = self.pile(l).map_or(DVec3::ZERO, |p| p.at);
                            flat(a.at, at).total_cmp(&flat(b.at, at))
                        })
                        .map(|s| s.spot);
                    let kinds = self.wanted_kinds(store, &served);
                    let seed = mix((l.index_u32(), day, k, "cargo"));
                    let items: Vec<Goods> = (0..n)
                        .map(|i| kinds[(mix((seed, i)) % kinds.len() as u64) as usize])
                        .collect();
                    let Some(p) = self.piles.iter_mut().find(|p| p.spot == l) else {
                        continue;
                    };
                    p.items = items;
                    p.moored = true;
                    p.empty_since = None;
                    let (at, owner) = (p.at, p.owner.clone());
                    events.push(StoryEvent {
                        kind: "barge_in".into(),
                        place: owner.clone(),
                        amount: n as f64,
                        ..Default::default()
                    });
                    // The nearest of its crew at work shouts it in.
                    if let Some(h) = hands
                        .iter()
                        .filter(|h| {
                            h.at_work && h.calm && h.of(&owner) && flat(h.pos, at) < SHOUT_M
                        })
                        .min_by(|a, b| flat(a.pos, at).total_cmp(&flat(b.pos, at)))
                    {
                        self.said.push((h.who, h.pos, BarkLine::BargeIn));
                    }
                }
            }
        }
        self.arrived.retain(|a| a.1 + 1 >= day);
        // Barges out: emptied a while, or the evening.
        for p in self
            .piles
            .iter_mut()
            .filter(|p| p.kind == SiteKind::Landing && p.moored)
        {
            let unloading = self.jobs.iter().any(|j| j.from == p.spot && !j.carrying());
            if p.items.is_empty() && !unloading {
                let since = *p.empty_since.get_or_insert(now);
                if now - since >= CAST_OFF_S {
                    p.moored = false;
                }
            } else {
                p.empty_since = None;
            }
            if hour >= LEAVE_H || hour < ARRIVE_H[0] {
                p.moored = false;
            }
            if !p.moored {
                p.items.clear();
                p.empty_since = None;
            }
        }
        // The doorsteps' trade.
        if (TRADE_H[0]..TRADE_H[1]).contains(&hour) {
            for p in self
                .piles
                .iter_mut()
                .filter(|p| p.kind == SiteKind::Doorstep)
            {
                let phase = unit(mix((p.spot.index_u32(), "trade")));
                let tick = ((hour - TRADE_H[0]) / USE_H + phase).floor() as i64;
                if p.used.0 != day {
                    p.used = (day, tick);
                } else if p.used.1 != tick {
                    p.used.1 = tick;
                    p.items.pop();
                }
            }
        }
        let pos = |e: Entity| hands.iter().find(|h| h.who == e).map(|h| h.pos);
        // Gone, taken up by something else, off work, or too long: put the load back.
        let mut ended: Vec<usize> = Vec::new();
        for (k, j) in self.jobs.iter().enumerate() {
            let h = hands.iter().find(|h| h.who == j.who);
            let off = h.is_none_or(|h| !h.calm || (!h.at_work && !j.carrying()));
            if off || now - j.since > MOST_S || self.quiet {
                ended.push(k);
            }
        }
        for k in ended.into_iter().rev() {
            let j = self.jobs.remove(k);
            if j.carrying()
                && let Some(p) = self.piles.iter_mut().find(|p| p.spot == j.from)
                && (p.kind != SiteKind::Landing || p.moored)
            {
                p.items.push(j.goods);
            }
            self.left.push(j.who);
        }
        // Stages.
        for k in 0..self.jobs.len() {
            let j = self.jobs[k].clone();
            let Some(p) = pos(j.who) else {
                continue;
            };
            match j.stage {
                Stage::Going if flat(p, j.place) < THERE_M => {
                    self.jobs[k].stage = Stage::Lifting { since: now };
                    self.triggers.push((j.who, "lift_load"));
                    let from_barge = self
                        .pile(j.from)
                        .is_some_and(|f| f.kind == SiteKind::Landing);
                    let n = self.rested.iter().find(|r| r.0 == j.who).map_or(0, |r| r.2);
                    if from_barge && mix((j.who.index_u32(), n, "heave")) % 3 == 0 {
                        self.said.push((j.who, p, BarkLine::Heave));
                    }
                }
                Stage::Lifting { since } if !j.has && now - since >= GRIPPED_S => {
                    // The hands close on it: off the pile.
                    let Some(from) = self.piles.iter_mut().find(|f| f.spot == j.from) else {
                        continue;
                    };
                    match from.items.iter().rposition(|g| *g == j.goods) {
                        Some(i) => {
                            from.items.remove(i);
                            self.jobs[k].has = true;
                        }
                        // Gone from under it: give up.
                        None => self.jobs[k].since = f64::NEG_INFINITY,
                    }
                }
                Stage::Lifting { since } if j.has && now - since >= LIFT_S => {
                    let Some((at, face)) = self.pile(j.to).map(|t| t.stand()) else {
                        continue;
                    };
                    let jk = &mut self.jobs[k];
                    jk.stage = Stage::Carrying;
                    jk.place = at;
                    jk.face = face;
                    jk.look = at + face * 1.5 + DVec3::Y * 0.6;
                }
                Stage::Carrying if flat(p, j.place) < THERE_M => {
                    self.jobs[k].stage = Stage::Setting { since: now };
                    self.triggers.push((j.who, "set_down_load"));
                }
                Stage::Setting { since } if j.has && now - since >= RELEASED_S => {
                    // The hands let go: on the pile.
                    self.jobs[k].has = false;
                    let n = self.rested.iter().find(|r| r.0 == j.who).map_or(0, |r| r.2) + 1;
                    let Some(to) = self.piles.iter_mut().find(|p| p.spot == j.to) else {
                        continue;
                    };
                    to.items.push(j.goods);
                    let doorstep = to.kind == SiteKind::Doorstep;
                    events.push(StoryEvent {
                        kind: if doorstep {
                            "deliver_goods"
                        } else {
                            "unload_goods"
                        }
                        .into(),
                        actor: Some(j.who),
                        item: j.goods.name().into(),
                        place: to.owner.clone(),
                        amount: 1.0,
                        ..Default::default()
                    });
                    if doorstep && mix((j.who.index_u32(), n, "delivered")) % 2 == 0 {
                        self.said
                            .push((j.who, j.place + DVec3::Y * 1.6, BarkLine::Delivered));
                    }
                }
                _ => {}
            }
        }
        // Set down and straightened: a pause before the next.
        let done: Vec<usize> = self
            .jobs
            .iter()
            .enumerate()
            .filter(|(_, j)| {
                !j.has && matches!(j.stage, Stage::Setting { since } if now - since >= SET_DOWN_S)
            })
            .map(|(k, _)| k)
            .collect();
        for k in done.into_iter().rev() {
            let j = self.jobs.remove(k);
            match self.rested.iter_mut().find(|r| r.0 == j.who) {
                Some(r) => {
                    r.1 = now;
                    r.2 += 1;
                }
                None => self.rested.push((j.who, now, 1)),
            }
            self.left.push(j.who);
        }
        self.rested.retain(|r| hands.iter().any(|h| h.who == r.0));
        // New loads for free hands.
        if self.quiet {
            return;
        }
        for h in hands {
            if !h.at_work || !h.calm || self.busy(h.who) {
                continue;
            }
            let (last, n) = self
                .rested
                .iter()
                .find(|r| r.0 == h.who)
                .map_or((f64::NEG_INFINITY, 0), |r| (r.1, r.2));
            let pause = PAUSE_S + unit(mix((h.who.index_u32(), n, "pause"))) * PAUSE_SPREAD_S;
            if now - last < pause {
                continue;
            }
            if let Some((from, to, goods)) = self.next_load(h, &served) {
                let Some((at, face)) = self.pile(from).map(|f| f.stand()) else {
                    continue;
                };
                let look = match self.pile(from) {
                    Some(f) if f.kind == SiteKind::Landing => f.barge() + DVec3::Y * 0.4,
                    Some(f) => f.at + DVec3::Y * 0.4,
                    None => at,
                };
                self.jobs.push(Job {
                    who: h.who,
                    from,
                    to,
                    goods,
                    stage: Stage::Going,
                    since: now,
                    place: at,
                    face,
                    look,
                    has: false,
                });
            }
        }
    }

    /// The next load for `h`: (from, to, what). A doorstep run dry first, then the barge, then
    /// a doorstep running short; the nearest of each.
    fn next_load(&self, h: &Hand, served: &[(Entity, Entity)]) -> Option<(Entity, Entity, Goods)> {
        let ours = |p: &Pile| h.of(&p.owner);
        // Doorsteps served from our stores, wanting what the store has.
        let mut deliveries: Vec<(usize, f64, Entity, Entity, Goods)> = Vec::new();
        for (d, s) in served {
            let (Some(dp), Some(sp)) = (self.pile(*d), self.pile(*s)) else {
                continue;
            };
            if !ours(sp) {
                continue;
            }
            let have = dp.items.len() + self.coming(*d);
            if have >= DOORSTEP_MOST || self.free(*s, dp.goods) == 0 {
                continue;
            }
            let dist = flat(h.pos, sp.at) + flat(sp.at, dp.at);
            deliveries.push((have, dist, *s, *d, dp.goods));
        }
        deliveries.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let dry = deliveries
            .first()
            .filter(|d| d.0 == 0)
            .map(|d| (d.2, d.3, d.4));
        if dry.is_some() {
            return dry;
        }
        // The barge: the topmost piece still free, to our nearest store with room.
        let unload = self
            .piles
            .iter()
            .filter(|b| b.kind == SiteKind::Landing && b.moored && ours(b))
            .filter_map(|b| {
                let goods = b
                    .items
                    .iter()
                    .rev()
                    .find(|g| self.free(b.spot, **g) > 0)
                    .copied()?;
                let store = self
                    .piles
                    .iter()
                    .filter(|s| {
                        s.kind == SiteKind::Store
                            && ours(s)
                            && s.items.len() + self.coming(s.spot) < STORE_MOST
                    })
                    .min_by(|x, y| flat(x.at, b.at).total_cmp(&flat(y.at, b.at)))?;
                Some((flat(h.pos, b.at), b.spot, store.spot, goods))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|u| (u.1, u.2, u.3));
        unload.or_else(|| deliveries.first().map(|d| (d.2, d.3, d.4)))
    }

    /// Those done hauling (their poses put away).
    pub(crate) fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    /// The barges, the piles and the loads in arms shown as they are.
    pub(crate) fn show(&mut self, commands: &mut Commands) {
        for e in self.gone.drain(..) {
            if let Ok(mut ec) = commands.get_entity(e) {
                ec.despawn();
            }
        }
        for p in &mut self.piles {
            // The barge's hull while it lies alongside.
            if p.kind == SiteKind::Landing {
                match (p.moored, p.hull) {
                    (true, None) => {
                        let yaw = yaw_of(p.facing);
                        let hull = commands
                            .spawn((
                                Name::new("barge"),
                                Transform {
                                    translation: p.barge() - DVec3::Y * 0.3,
                                    rotation: Quat::from_rotation_y(yaw),
                                    ..Default::default()
                                },
                                MeshRenderer::new(
                                    Shape::Cuboid {
                                        size: [7.6, 0.6, 2.5],
                                    },
                                    StandardMaterial::hex(0x4a3626).with_roughness(0.85),
                                ),
                            ))
                            .id();
                        // The gunwale, a lighter rail round the deck.
                        for (x, z, sx, sz) in [
                            (0.0, 1.2, 7.6, 0.1),
                            (0.0, -1.2, 7.6, 0.1),
                            (3.75, 0.0, 0.1, 2.5),
                            (-3.75, 0.0, 0.1, 2.5),
                        ] {
                            commands.spawn((
                                Transform::from_translation(DVec3::new(x, 0.38, z)),
                                MeshRenderer::new(
                                    Shape::Cuboid {
                                        size: [sx, 0.16, sz],
                                    },
                                    StandardMaterial::hex(0x6e5236).with_roughness(0.8),
                                ),
                                ChildOf(hull),
                            ));
                        }
                        p.hull = Some(hull);
                    }
                    (false, Some(h)) => {
                        if let Ok(mut ec) = commands.get_entity(h) {
                            ec.despawn();
                        }
                        p.hull = None;
                    }
                    _ => {}
                }
            }
            if p.shown_items.as_ref() == Some(&p.items) {
                continue;
            }
            for e in p.shown.drain(..) {
                if let Ok(mut ec) = commands.get_entity(e) {
                    ec.despawn();
                }
            }
            let yaw = yaw_of(p.facing);
            let slots = slots(p);
            for (g, at) in p.items.iter().zip(slots) {
                let jitter =
                    (unit(mix((p.spot.index_u32(), at.x.to_bits(), at.z.to_bits()))) - 0.5) * 0.3;
                let r = Quat::from_rotation_y(yaw + jitter as f32);
                p.shown.push(spawn_piece(commands, *g, at, r));
            }
            p.shown_items = Some(p.items.clone());
        }
    }
}

/// The yaw that turns local -Z to `facing`.
fn yaw_of(facing: DVec3) -> f32 {
    (-facing.x).atan2(-facing.z) as f32
}

/// Where each piece of a pile sits (its base), in order.
fn slots(p: &Pile) -> Vec<DVec3> {
    let f = p.facing.with_y(0.0).normalize_or(DVec3::Z);
    let right = DVec3::Y.cross(f).normalize_or(DVec3::X);
    let mut out = Vec::new();
    match p.kind {
        SiteKind::Landing => {
            // On the barge's deck: two rows along it, then a second layer.
            let mid = p.barge();
            for layer in 0..2 {
                for k in 0..12 {
                    let (row, col) = (k / 6, k % 6);
                    let along = -2.75 + 1.1 * col as f64;
                    let across = if row == 0 { -0.5 } else { 0.5 };
                    let up = layer as f64 * 0.55;
                    out.push(mid + DVec3::Y * up + right * along + f * across);
                }
            }
        }
        SiteKind::Store => {
            // Three across and two deep, two high (the upper on what is below it).
            for k in 0..STORE_MOST {
                let (layer, rem) = (k / 6, k % 6);
                let (col, row) = (rem % 3, rem / 3);
                let base = if layer == 0 {
                    p.at
                } else {
                    let below = p.items.get(rem).copied().unwrap_or_default();
                    p.at + DVec3::Y * below.height()
                };
                out.push(base + right * (-0.68 + 0.68 * col as f64) - f * (0.68 * row as f64));
            }
        }
        SiteKind::Doorstep => {
            for k in 0..DOORSTEP_MOST {
                out.push(p.at + right * (-0.6 + 0.6 * k as f64));
            }
        }
    }
    out
}

/// One piece on a pile, its base at `at`.
fn spawn_piece(commands: &mut Commands, g: Goods, at: DVec3, r: Quat) -> Entity {
    let (shape, mat, lift, scale) = match g {
        Goods::Crate => (
            Shape::Cuboid {
                size: [0.52, 0.5, 0.52],
            },
            StandardMaterial::hex(0x8f6d43).with_roughness(0.8),
            0.25,
            Vec3::ONE,
        ),
        Goods::Sack => (
            Shape::Capsule {
                radius: 0.2,
                height: 0.62,
                segments: 10,
            },
            StandardMaterial::hex(0x857049).with_roughness(0.95),
            0.145,
            Vec3::new(0.72, 1.0, 0.95),
        ),
        Goods::Barrel => (
            Shape::Cylinder {
                radius: 0.26,
                height: 0.68,
                segments: 14,
            },
            StandardMaterial::hex(0x6d4a2b).with_roughness(0.75),
            0.34,
            Vec3::ONE,
        ),
    };
    // A sack lies on its side (the capsule's long axis along x), squashed flat.
    let r = if g == Goods::Sack {
        r * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)
    } else {
        r
    };
    let e = commands
        .spawn((
            Name::new(g.name()),
            Transform {
                translation: at + DVec3::Y * lift,
                rotation: r,
                scale,
            },
            MeshRenderer::new(shape, mat),
        ))
        .id();
    if g == Goods::Barrel {
        for y in [-0.22, 0.22] {
            commands.spawn((
                Transform::from_translation(DVec3::Y * y),
                MeshRenderer::new(
                    Shape::Cylinder {
                        radius: 0.272,
                        height: 0.05,
                        segments: 14,
                    },
                    StandardMaterial::hex(0x3a3a38).with_roughness(0.5),
                ),
                ChildOf(e),
            ));
        }
    }
    e
}

fn poses(anim: Option<&mut AnimationParams>, poses: &[(&str, bool)]) {
    if let Some(an) = anim {
        for &(n, on) in poses {
            let v = if on { 1.0 } else { 0.0 };
            if an.values.get(n).copied().unwrap_or(0.0) != v {
                an.set(n, v);
            }
        }
    }
}

/// Off with the hauling poses.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    poses(
        anim,
        &[
            ("carry_load", false),
            ("carry_crate", false),
            ("carry_sack", false),
            ("carry_barrel", false),
        ],
    );
}

/// One hauling: to the pick-up, lifting, carrying, setting down.
pub(crate) fn haul_want(h: &Haul, a: &Around, anim: Option<&mut AnimationParams>) -> Option<Want> {
    let j = h.of(a.me)?;
    let held = j.holding();
    poses(
        anim,
        &[
            ("carry_load", held),
            ("carry_crate", held && j.goods == Goods::Crate),
            ("carry_sack", held && j.goods == Goods::Sack),
            ("carry_barrel", held && j.goods == Goods::Barrel),
        ],
    );
    Some(Want {
        activity: Activity::Haul,
        at: Some(j.place),
        facing: Some(j.face.as_vec3()),
        look: Some(j.look),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(n: u32) -> Entity {
        Entity::from_raw_u32(n).unwrap()
    }

    fn site(n: u32, kind: SiteKind, x: f64, goods: Goods) -> Site {
        Site {
            spot: e(n),
            kind,
            owner: if kind == SiteKind::Doorstep {
                String::new()
            } else {
                "faction.dock".into()
            },
            at: DVec3::new(x, 0.0, 0.0),
            facing: DVec3::Z,
            goods,
        }
    }

    fn hand(n: u32, x: f64) -> Hand {
        Hand {
            who: e(n),
            pos: DVec3::new(x, 0.0, 1.0),
            id: format!("npc.{n}"),
            groups: vec!["faction.dock".into()],
            at_work: true,
            calm: true,
        }
    }

    /// Walks every hand straight to where its load wants it.
    fn walk(h: &Haul, hands: &mut [Hand]) {
        for hd in hands.iter_mut() {
            if let Some(j) = h.of(hd.who) {
                hd.pos = j.place;
            }
        }
    }

    #[test]
    fn the_barge_comes_in_its_cargo_goes_to_the_store_and_on_to_the_doorsteps() {
        let sites = vec![
            site(1, SiteKind::Landing, 0.0, Goods::Crate),
            site(2, SiteKind::Store, 6.0, Goods::Crate),
            site(3, SiteKind::Doorstep, 30.0, Goods::Sack),
            site(4, SiteKind::Doorstep, 40.0, Goods::Barrel),
        ];
        let mut h = Haul::default();
        h.sites(&sites);
        let stocked = h.pile(e(2)).unwrap().items.len();
        assert!(
            (5..9).contains(&stocked),
            "the store part stocked: {stocked}"
        );
        let mut hands = vec![hand(10, 2.0), hand(11, 4.0)];
        let mut ev = Vec::new();
        // Not on the rest day.
        h.tend(&hands, 2, 5.6, false, 0.0, &mut ev);
        assert!(!h.pile(e(1)).unwrap().moored);
        let mut now = 0.0;
        let mut unloaded = 0;
        let mut delivered = 0;
        for step in 0..4000 {
            now += 0.25;
            let hour = 5.6 + step as f64 * 0.001;
            h.tend(&hands, 3, hour, true, now, &mut ev);
            walk(&h, &mut hands);
            for x in ev.drain(..) {
                match x.kind.as_str() {
                    "unload_goods" => unloaded += 1,
                    "deliver_goods" => delivered += 1,
                    _ => {}
                }
            }
        }
        assert!(unloaded >= 4, "the barge unloaded: {unloaded}");
        assert!(delivered >= 2, "the doorsteps served: {delivered}");
        let store = h.pile(e(2)).unwrap().items.len();
        assert!(store <= STORE_MOST);
        for d in [3, 4] {
            let p = h.pile(e(d)).unwrap();
            assert!(p.items.iter().all(|g| *g == p.goods), "only what it takes");
            assert!(p.items.len() <= DOORSTEP_MOST);
        }
        assert!(h.jobs.len() <= 2);
    }

    #[test]
    fn a_load_given_up_goes_back_on_its_pile() {
        let sites = vec![
            site(1, SiteKind::Landing, 0.0, Goods::Crate),
            site(2, SiteKind::Store, 6.0, Goods::Crate),
            site(3, SiteKind::Doorstep, 30.0, Goods::Crate),
        ];
        let mut h = Haul::default();
        h.sites(&sites);
        let mut hands = vec![hand(10, 6.0)];
        let mut ev = Vec::new();
        let total = |h: &Haul| -> usize {
            h.piles.iter().map(|p| p.items.len()).sum::<usize>()
                + h.jobs.iter().filter(|j| j.carrying()).count()
        };
        let mut now = 0.0;
        // At noon (no barge): a delivery under way.
        while !h.jobs.first().is_some_and(|j| j.carrying()) {
            now += 0.25;
            h.tend(&hands, 3, 9.0, true, now, &mut ev);
            walk(&h, &mut hands);
            assert!(now < 60.0, "a load taken up");
        }
        let before = total(&h);
        hands[0].calm = false;
        h.tend(&hands, 3, 9.0, true, now + 0.25, &mut ev);
        assert!(h.jobs.is_empty());
        assert_eq!(total(&h), before, "put back");
        assert_eq!(h.let_go(), vec![e(10)]);
    }
}
