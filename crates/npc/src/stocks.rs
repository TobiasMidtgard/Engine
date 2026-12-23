//! The stocks: a petty culprit the court sentences sits a few hours in the stocks on the
//! square, and the town comes to look.
//!
//! The game's court tells of a sentence with a `punished` story event (actor the punished, item
//! the crime; the scripting module's reeve sends it at noon). For a petty crime (anything but
//! murder, assault and trespass, which hang, flog and fine) the punished is walked to the town's
//! stocks (a [`UseSpot`] of kind `Other("stocks")`) with a guard at their elbow, who locks them
//! in (trigger `lock`, bark "In you go", story event `stocks`, amount the hours). They stay
//! [`STOCKS_H`] game hours, head and hands through the boards (the spot's action, `stocks` by
//! default), then are let out (trigger `unlock`, story event `freed`) and go back to their day.
//!
//! The town: whoever is at leisure within [`SEE_M`] and one in [`PASSERS_IN`] of those passing
//! by come to stand round in a ragged half ring in front, jeer ("Shame on you!") and pelt them
//! with what the market threw away: a rotten egg, a cabbage, mud ([`PRODUCE`]); trigger
//! `throw` on the thrower, `flinch` on the punished when it hits, story event `pelt` (amount 1
//! a hit, 0 a miss), and now and then "Mercy!" from the stocks. Children throw more and hit
//! less; the punished's own household never jeers, and one of them comes with water a while in
//! (trigger `give`, `drink`, bark "Drink this", story event `water`). An elder or a priest who
//! comes by says "Enough!" and the throwing stops for a while ([`ENOUGH_S`]). Nobody gathers in
//! the rain or after dark, and each comes once a sentence.
//!
//! The pelts in the air are [`Stocks::pelts`], for a game or a renderer to draw.
//!
//! Anyone with a body can be sentenced, not only townsfolk: a `punished` event about the hero
//! (or [`Stocks::sentence`]) sends the nearest guard to fetch them, the crowd gathers and the
//! pelts fly at them as at anyone. The town can't walk them, so the game moves them on
//! [`Stocks::heading`] (to wait where they are for the guard, then to the stocks; or sets them
//! there), seats them and plays the `stocks` pose itself. [`Stocks::release`] lets anyone out
//! early (a fine paid): story event `freed`, place `early`.
//!
//! The stocks stood in every English town by the Statute of Labourers (1351) for petty theft,
//! drunkenness, vagrancy and the like, set in the market place so the most would see: the
//! punishment was the shame, and the crowd's eggs, mud and refuse were part of it, while kin
//! and friends brought food and water and might stand by to keep stones from being thrown.
//!
//! [`UseSpot`]: engine_world::UseSpot

use bevy_ecs::prelude::*;
use engine_core::math::{DVec2, DVec3, Quat, Vec3};
use engine_world::StoryEvent;

use crate::bark::BarkLine;
use crate::days::{Activity, Around, Want};

/// The [`UseSpot`](engine_world::UseSpot) kind of a town's stocks (`SpotKind::Other`).
pub const STOCKS_KIND: &str = "stocks";
/// Game hours in the stocks.
pub const STOCKS_H: f64 = 3.0;
/// Locked in once at the stocks within this (meters).
pub const LOCK_M: f64 = 0.7;
/// A guard this near (meters) walks the punished there and locks them in...
pub const ESCORT_M: f64 = 150.0;
/// ...walking this far to their right and this far behind (meters)...
pub const ESCORT_SIDE_M: f64 = 0.85;
pub const ESCORT_BACK_M: f64 = 0.35;
/// ...and locks them in from within this (meters). With no guard up this long after they get
/// there (s), they are locked in anyway (the court's man did it).
pub const ESCORT_REACH_M: f64 = 2.2;
pub const LOCK_WAIT_S: f64 = 12.0;
/// They wait where they are for the guard to fetch them at most this long (s).
pub const FETCH_MOST_S: f64 = 30.0;
/// Townsfolk this near (meters) see them and may come.
pub const SEE_M: f64 = 30.0;
/// At most this many stand round at once.
pub const CROWD_MOST: usize = 8;
/// One in this many of those passing by stops (by who and the sentence).
pub const PASSERS_IN: u64 = 3;
/// The half ring: this far out in front (meters, the inner and outer rows)...
pub const RING_M: [f64; 2] = [3.4, 4.6];
/// ...at these bearings off straight ahead (radians), filled in this order.
pub const RING_RAD: [f32; 8] = [0.0, -0.55, 0.55, -1.05, 1.05, -0.3, 0.3, -0.8];
/// At its place within this (meters).
pub const THERE_M: f64 = 0.8;
/// Gives up getting there after this (s).
pub const GOING_MOST_S: f64 = 45.0;
/// How long one at leisure stays, and one passing by (s).
pub const STAY_S: [f64; 2] = [30.0, 75.0];
pub const PASS_STAY_S: [f64; 2] = [10.0, 20.0];
/// Between one throw or jeer and the next (s): grown folk, children.
pub const THROW_S: [f64; 2] = [6.0, 14.0];
pub const CHILD_THROW_S: [f64; 2] = [3.5, 8.0];
/// Percent of turns that are a throw (the rest a jeer): grown folk, children.
pub const THROW_PERCENT: u64 = 60;
pub const CHILD_THROW_PERCENT: u64 = 85;
/// Percent of throws that hit: grown folk, children.
pub const HIT_PERCENT: u64 = 55;
pub const CHILD_HIT_PERCENT: u64 = 40;
/// How fast a pelt flies (m/s), and how far a miss goes wide (meters).
pub const THROW_MPS: f64 = 9.0;
pub const MISS_M: f64 = 0.7;
/// The head through the boards, this high over the spot (meters), and the hand that throws.
pub const HEAD_Y: f64 = 1.0;
pub const HAND_Y: f64 = 1.6;
/// One hit in this many draws "Mercy!".
pub const MERCY_IN: u64 = 3;
/// Kin come with water this long into the sentence (s), from within this (meters), and stand
/// this long by them (s).
pub const WATER_AFTER_S: f64 = 40.0;
pub const KIN_M: f64 = 80.0;
pub const WATER_S: f64 = 8.0;
/// Where the kin stand: this far in front (meters).
pub const KIN_M_FRONT: f64 = 0.8;
/// An elder watches this long (s), then calls "Enough!": no throwing for [`ENOUGH_S`].
pub const ELDER_WATCH_S: f64 = 15.0;
pub const ENOUGH_S: f64 = 40.0;
/// Pelts are kept this long after they land (s).
pub const KEEP_PELTS_S: f64 = 4.0;
/// What is thrown.
pub const PRODUCE: [&str; 5] = ["rotten_egg", "cabbage", "turnip", "mud", "fish_head"];

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn between(h: u64, [lo, hi]: [f64; 2]) -> f64 {
    lo + (hi - lo) * (h % 10_000) as f64 / 10_000.0
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// Does the court's sentence for `crime` put them in the stocks? (The scripting module's
/// reeve hangs for murder, flogs for assault, fines for trespass.)
pub fn to_the_stocks(crime: &str) -> bool {
    !matches!(crime, "murder" | "assault" | "trespass")
}

/// A town's stocks this step.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub spot: Entity,
    /// Where the one in them sits, and the way they face (out over the square).
    pub at: DVec3,
    pub facing: Vec3,
    /// The animation they play there.
    pub action: String,
    pub taken_by: Option<Entity>,
}

/// A resident as the stocks see it.
#[derive(Debug, Clone, PartialEq)]
pub struct Townsfolk {
    pub who: Entity,
    pub pos: DVec3,
    pub id: String,
    /// Its household ("household.miller", else its home).
    pub house: String,
    pub child: bool,
    /// An elder or a priest: says "Enough!".
    pub elder: bool,
    pub guard: bool,
    /// Not caught up in anything (a fire, a hue, a game, a chat): may walk a culprit there.
    pub calm: bool,
    /// Free to come: at leisure, or walking somewhere.
    pub at_leisure: bool,
    pub passing: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Stage {
    /// Fetched (the guard came up to them, or none is coming) and walking there.
    Going {
        since: f64,
        fetched: bool,
        arrived: Option<f64>,
    },
    Held {
        since: f64,
        until_h: f64,
    },
}

/// One in the stocks (or on the way there).
#[derive(Debug, Clone, PartialEq)]
pub struct Sentence {
    pub who: Entity,
    pub id: String,
    pub crime: String,
    pub hours: f64,
    pub frame: Entity,
    pub at: DVec3,
    pub facing: Vec3,
    pub action: String,
    pub escort: Option<Entity>,
    house: String,
    stage: Stage,
    /// Where they are now, and where they wait to be fetched.
    pos: DVec3,
    waits: DVec3,
    kin: Option<Kin>,
    watered: bool,
    calm_until: f64,
    /// Throws at them so far, and hits.
    pub throws: u32,
    pub hits: u32,
}

impl Sentence {
    /// The head through the boards.
    pub fn head(&self) -> DVec3 {
        self.at + DVec3::Y * HEAD_Y
    }

    /// Waiting for the guard to fetch them.
    pub fn waiting(&self) -> bool {
        matches!(self.stage, Stage::Going { fetched: false, .. })
    }

    /// Locked in now.
    pub fn held(&self) -> bool {
        matches!(self.stage, Stage::Held { .. })
    }

    /// Place `k` of the half ring in front.
    pub fn ring(&self, k: usize) -> DVec3 {
        let a = RING_RAD[k % RING_RAD.len()];
        let r = RING_M[(k / RING_RAD.len()) % 2] + if k % 2 == 1 { 0.5 } else { 0.0 };
        let dir = Quat::from_rotation_y(a) * self.facing;
        self.at + dir.as_dvec3() * r
    }

    fn front(&self) -> DVec3 {
        self.at + self.facing.as_dvec3() * KIN_M_FRONT
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Kin {
    who: Entity,
    since: f64,
    there: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
struct Onlooker {
    who: Entity,
    id: String,
    /// Whom it came to see.
    at: Entity,
    slot: usize,
    child: bool,
    elder: bool,
    passing: bool,
    since: f64,
    /// Got there: stays until, next turn at.
    there: Option<(f64, f64)>,
    turns: u64,
}

/// Something thrown at one in the stocks.
#[derive(Debug, Clone, PartialEq)]
pub struct Pelt {
    pub by: Entity,
    pub at: Entity,
    pub from: DVec3,
    /// Where it comes down (the head, or wide of it).
    pub to: DVec3,
    pub thrown: f64,
    pub flight: f64,
    pub item: &'static str,
    pub hit: bool,
    pub landed: bool,
}

impl Pelt {
    /// Where it is at `t` (world clock): a low arc.
    pub fn position(&self, t: f64) -> DVec3 {
        let s = ((t - self.thrown) / self.flight).clamp(0.0, 1.0);
        let up = 4.0 * s * (1.0 - s) * (0.25 + 0.08 * self.from.distance(self.to));
        self.from.lerp(self.to, s) + DVec3::Y * up
    }
}

/// The town's stocks and who is in them.
#[derive(Resource, Debug, Default)]
pub struct Stocks {
    /// Nobody is put in the stocks (tests and films that want the court without it).
    pub quiet: bool,
    /// Sentences heard this step: (who, crime).
    pub(crate) heard: Vec<(Entity, String)>,
    /// Let out early, at the next step.
    released: Vec<Entity>,
    sentences: Vec<Sentence>,
    onlookers: Vec<Onlooker>,
    /// (who, sentenced) pairs that have come once.
    seen: Vec<(Entity, Entity)>,
    pelts: Vec<Pelt>,
    /// Lines this step: (speaker, at, line).
    pub(crate) said: Vec<(Entity, DVec3, BarkLine)>,
    /// Animation triggers this step: (who, trigger).
    pub(crate) triggers: Vec<(Entity, &'static str)>,
}

impl Stocks {
    /// The sentences being served (or walked to).
    pub fn sentences(&self) -> &[Sentence] {
        &self.sentences
    }

    /// `who`'s sentence, if it has one.
    pub fn sentence_of(&self, who: Entity) -> Option<&Sentence> {
        self.sentences.iter().find(|s| s.who == who)
    }

    /// Locked in the stocks now.
    pub fn held(&self, who: Entity) -> bool {
        self.sentence_of(who).is_some_and(Sentence::held)
    }

    /// Standing round one in the stocks (or on its way there).
    pub fn looking_on(&self, who: Entity) -> bool {
        self.onlookers.iter().any(|o| o.who == who)
    }

    /// How many stand round `at` now (got there).
    pub fn crowd(&self, at: Entity) -> usize {
        self.onlookers
            .iter()
            .filter(|o| o.at == at && o.there.is_some())
            .count()
    }

    /// Walking a culprit to the stocks.
    pub fn escorting(&self, who: Entity) -> bool {
        self.sentences.iter().any(|s| s.escort == Some(who))
    }

    /// Bringing them water.
    pub fn bringing_water(&self, who: Entity) -> bool {
        self.sentences
            .iter()
            .any(|s| s.kin.is_some_and(|k| k.who == who))
    }

    /// In the stocks, on the way, walking someone there, standing round or bringing water.
    pub fn busy(&self, who: Entity) -> bool {
        self.sentence_of(who).is_some()
            || self.looking_on(who)
            || self.escorting(who)
            || self.bringing_water(who)
    }

    /// What is in the air, and what came down in the last few seconds.
    pub fn pelts(&self) -> &[Pelt] {
        &self.pelts
    }

    /// Sentence `who` to the stocks for `crime`, as a `punished` story event does (townsfolk or
    /// not: a hero, a stranger; anything with a body).
    pub fn sentence(&mut self, who: Entity, crime: &str) {
        self.heard.push((who, crime.to_string()));
    }

    /// Let `who` out early (a fine paid), or call off the walk there.
    pub fn release(&mut self, who: Entity) {
        self.released.push(who);
    }

    /// Where `who` should be on their sentence: where they wait for the guard to fetch them,
    /// then the stocks (where they sit once locked in, facing [`Sentence::facing`]). For a game
    /// moving one the town can't walk.
    pub fn heading(&self, who: Entity) -> Option<DVec3> {
        let s = self.sentence_of(who)?;
        Some(match s.stage {
            Stage::Going { fetched: false, .. } => s.waits,
            _ => s.at,
        })
    }

    /// Those sentenced, or about to be, for the town to find bodies for.
    pub(crate) fn culprits(&self) -> impl Iterator<Item = Entity> + '_ {
        self.heard
            .iter()
            .map(|h| h.0)
            .chain(self.sentences.iter().map(|s| s.who))
    }

    /// The step.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tend(
        &mut self,
        frames: &[Frame],
        folk: &[Townsfolk],
        now: f64,
        hours: f64,
        fair: bool,
        events: &mut Vec<StoryEvent>,
    ) {
        self.said.clear();
        self.triggers.clear();
        let heard = std::mem::take(&mut self.heard);
        // Let out early.
        for who in std::mem::take(&mut self.released) {
            let Some(k) = self.sentences.iter().position(|s| s.who == who) else {
                continue;
            };
            let s = self.sentences.remove(k);
            if s.held() {
                self.triggers.push((s.who, "unlock"));
                events.push(StoryEvent {
                    kind: "freed".into(),
                    actor: Some(s.who),
                    target: None,
                    item: s.crime.clone(),
                    place: "early".into(),
                    amount: s.throws as f64,
                });
            }
            self.onlookers.retain(|o| o.at != s.who);
            self.pelts.retain(|p| p.at != s.who);
        }
        if self.quiet {
            self.sentences.clear();
            self.onlookers.clear();
            self.pelts.clear();
            return;
        }
        let of = |who: Entity| folk.iter().find(|f| f.who == who);
        // Sentenced: to the nearest stocks nobody is in, with the nearest guard free.
        for (who, crime) in heard {
            if !to_the_stocks(&crime) || self.sentence_of(who).is_some() {
                continue;
            }
            let Some(me) = of(who) else { continue };
            let frame = frames
                .iter()
                .filter(|f| f.taken_by.is_none_or(|t| t == who))
                .filter(|f| !self.sentences.iter().any(|s| s.frame == f.spot))
                .min_by(|a, b| flat(a.at, me.pos).total_cmp(&flat(b.at, me.pos)));
            let Some(frame) = frame else { continue };
            let escort = folk
                .iter()
                .filter(|f| f.guard && f.calm && f.who != who && !self.busy(f.who))
                .filter(|f| flat(f.pos, me.pos) < ESCORT_M)
                .min_by(|a, b| flat(a.pos, me.pos).total_cmp(&flat(b.pos, me.pos)))
                .map(|f| f.who);
            // Off any round they were on.
            self.onlookers.retain(|o| o.who != who);
            self.sentences.push(Sentence {
                who,
                id: me.id.clone(),
                crime,
                hours: STOCKS_H,
                frame: frame.spot,
                at: frame.at,
                facing: frame.facing,
                action: if frame.action.is_empty() {
                    "stocks".into()
                } else {
                    frame.action.clone()
                },
                escort,
                house: me.house.clone(),
                stage: Stage::Going {
                    since: now,
                    fetched: escort.is_none(),
                    arrived: None,
                },
                pos: me.pos,
                waits: me.pos,
                kin: None,
                watered: false,
                calm_until: 0.0,
                throws: 0,
                hits: 0,
            });
        }
        // Each sentence: locked in, served, let out.
        let mut i = 0;
        while i < self.sentences.len() {
            let Some(me) = of(self.sentences[i].who) else {
                // Gone (dead, unloaded): over.
                let s = self.sentences.remove(i);
                self.onlookers.retain(|o| o.at != s.who);
                continue;
            };
            let s = &mut self.sentences[i];
            s.pos = me.pos;
            match s.stage {
                Stage::Going {
                    since,
                    fetched: false,
                    ..
                } => {
                    let guard = s.escort.and_then(of);
                    if guard.is_none_or(|g| flat(g.pos, me.pos) < ESCORT_REACH_M)
                        || now - since > FETCH_MOST_S
                    {
                        s.stage = Stage::Going {
                            since,
                            fetched: true,
                            arrived: None,
                        };
                    }
                }
                Stage::Going { since, arrived, .. } => {
                    if flat(me.pos, s.at) < LOCK_M {
                        let arrived = arrived.unwrap_or(now);
                        let guard = s.escort.and_then(of);
                        let near = guard.is_some_and(|g| flat(g.pos, s.at) < ESCORT_REACH_M);
                        if s.escort.is_none() || near || now - arrived >= LOCK_WAIT_S {
                            let locker = if near {
                                s.escort.unwrap_or(s.who)
                            } else {
                                s.who
                            };
                            self.triggers.push((locker, "lock"));
                            if let Some(g) = guard.filter(|_| near) {
                                self.said.push((g.who, g.pos, BarkLine::InYouGo));
                            }
                            events.push(StoryEvent {
                                kind: "stocks".into(),
                                actor: Some(s.who),
                                target: s.escort.filter(|_| near),
                                item: s.crime.clone(),
                                place: String::new(),
                                amount: s.hours,
                            });
                            s.stage = Stage::Held {
                                since: now,
                                until_h: hours + s.hours,
                            };
                            s.escort = None;
                        } else {
                            s.stage = Stage::Going {
                                since,
                                fetched: true,
                                arrived: Some(arrived),
                            };
                        }
                    }
                }
                Stage::Held { until_h, .. } => {
                    if hours >= until_h {
                        let s = self.sentences.remove(i);
                        self.triggers.push((s.who, "unlock"));
                        events.push(StoryEvent {
                            kind: "freed".into(),
                            actor: Some(s.who),
                            target: None,
                            item: s.crime.clone(),
                            place: String::new(),
                            amount: s.throws as f64,
                        });
                        self.onlookers.retain(|o| o.at != s.who);
                        continue;
                    }
                }
            }
            i += 1;
        }
        // Who comes to look, and kin with water.
        for k in 0..self.sentences.len() {
            let s = self.sentences[k].clone();
            let Stage::Held { since, .. } = s.stage else {
                continue;
            };
            if !fair {
                continue;
            }
            for f in folk {
                if self.onlookers.iter().filter(|o| o.at == s.who).count() >= CROWD_MOST {
                    break;
                }
                let kin = !s.house.is_empty() && f.house == s.house;
                if f.who == s.who
                    || kin
                    || f.guard
                    || !(f.at_leisure || f.passing)
                    || self.busy(f.who)
                    || self.seen.contains(&(f.who, s.who))
                    || flat(f.pos, s.at) > SEE_M
                {
                    continue;
                }
                let stops = f.at_leisure || mix((&f.id, &s.id, "passing")) % PASSERS_IN == 0;
                self.seen.push((f.who, s.who));
                if !stops {
                    continue;
                }
                let taken: Vec<usize> = self
                    .onlookers
                    .iter()
                    .filter(|o| o.at == s.who)
                    .map(|o| o.slot)
                    .collect();
                let slot = (0..).find(|n| !taken.contains(n)).unwrap_or(0);
                self.onlookers.push(Onlooker {
                    who: f.who,
                    id: f.id.clone(),
                    at: s.who,
                    slot,
                    child: f.child,
                    elder: f.elder,
                    passing: !f.at_leisure,
                    since: now,
                    there: None,
                    turns: 0,
                });
            }
            if !s.watered && s.kin.is_none() && now - since >= WATER_AFTER_S {
                let kin = folk
                    .iter()
                    .filter(|f| f.who != s.who && !s.house.is_empty() && f.house == s.house)
                    .filter(|f| (f.at_leisure || f.passing) && !self.busy(f.who))
                    .filter(|f| flat(f.pos, s.at) < KIN_M)
                    .min_by(|a, b| flat(a.pos, s.at).total_cmp(&flat(b.pos, s.at)));
                if let Some(f) = kin {
                    self.sentences[k].kin = Some(Kin {
                        who: f.who,
                        since: now,
                        there: None,
                    });
                }
            }
        }
        // The kin with water.
        for s in &mut self.sentences {
            let Some(mut kin) = s.kin else { continue };
            let Some(f) = of(kin.who) else {
                s.kin = None;
                continue;
            };
            match kin.there {
                None if flat(f.pos, s.front()) < THERE_M => {
                    kin.there = Some(now);
                    self.triggers.push((kin.who, "give"));
                    self.triggers.push((s.who, "drink"));
                    self.said.push((kin.who, f.pos, BarkLine::Drink));
                    events.push(StoryEvent {
                        kind: "water".into(),
                        actor: Some(kin.who),
                        target: Some(s.who),
                        item: "water".into(),
                        place: String::new(),
                        amount: 0.0,
                    });
                }
                None if now - kin.since > GOING_MOST_S => {
                    s.kin = None;
                    s.watered = true;
                    continue;
                }
                Some(t) if now - t >= WATER_S => {
                    s.kin = None;
                    s.watered = true;
                    continue;
                }
                _ => {}
            }
            s.kin = Some(kin);
        }
        // Those standing round: jeer, throw, "Enough!".
        let mut gone = Vec::new();
        for o in &mut self.onlookers {
            let (Some(s), Some(f)) = (
                self.sentences.iter_mut().find(|s| s.who == o.at),
                folk.iter().find(|f| f.who == o.who),
            ) else {
                gone.push(o.who);
                continue;
            };
            if !fair {
                gone.push(o.who);
                continue;
            }
            match o.there {
                None => {
                    if flat(f.pos, s.ring(o.slot)) < THERE_M {
                        let stay = if o.passing { PASS_STAY_S } else { STAY_S };
                        let h = mix((&o.id, &s.id, "stay"));
                        let first = between(mix((&o.id, &s.id, "first")), [1.0, 4.0]);
                        let first = if o.elder { ELDER_WATCH_S } else { first };
                        o.there = Some((now + between(h, stay).max(first + 5.0), now + first));
                    } else if now - o.since > GOING_MOST_S {
                        gone.push(o.who);
                    }
                }
                Some((until, next)) => {
                    if now >= until {
                        gone.push(o.who);
                        continue;
                    }
                    if now < next {
                        continue;
                    }
                    o.turns += 1;
                    if o.elder {
                        // Watches a while, then calls a halt, once.
                        o.there = Some((until, f64::INFINITY));
                        self.said.push((o.who, f.pos, BarkLine::Enough));
                        s.calm_until = now + ENOUGH_S;
                        continue;
                    }
                    let h = mix((&o.id, &s.id, o.turns));
                    let gap = if o.child { CHILD_THROW_S } else { THROW_S };
                    o.there = Some((until, now + between(h / 7, gap)));
                    let throws = if o.child {
                        CHILD_THROW_PERCENT
                    } else {
                        THROW_PERCENT
                    };
                    if now < s.calm_until || h % 100 >= throws {
                        // A jeer (quieter once told "Enough!").
                        if now >= s.calm_until {
                            self.said.push((o.who, f.pos, BarkLine::Jeer));
                        }
                        continue;
                    }
                    let hits = if o.child {
                        CHILD_HIT_PERCENT
                    } else {
                        HIT_PERCENT
                    };
                    let hit = (h / 100) % 100 < hits;
                    let head = s.head();
                    let to = if hit {
                        head
                    } else {
                        // Wide, to one side or the other, and down onto the boards or the
                        // ground behind.
                        let side = s.facing.cross(Vec3::Y).as_dvec3();
                        let way = if (h / 10_000) % 2 == 0 { 1.0 } else { -1.0 };
                        head + side * way * MISS_M - s.facing.as_dvec3() * 0.6 - DVec3::Y * 0.5
                    };
                    let from = f.pos + DVec3::Y * HAND_Y;
                    let item = PRODUCE[((h / 1_000_000) % PRODUCE.len() as u64) as usize];
                    self.triggers.push((o.who, "throw"));
                    self.pelts.push(Pelt {
                        by: o.who,
                        at: s.who,
                        from,
                        to,
                        thrown: now,
                        flight: from.distance(to) / THROW_MPS + 0.15,
                        item,
                        hit,
                        landed: false,
                    });
                    s.throws += 1;
                }
            }
        }
        self.onlookers.retain(|o| !gone.contains(&o.who));
        // Pelts coming down.
        for p in &mut self.pelts {
            if p.landed || now < p.thrown + p.flight {
                continue;
            }
            p.landed = true;
            events.push(StoryEvent {
                kind: "pelt".into(),
                actor: Some(p.by),
                target: Some(p.at),
                item: p.item.into(),
                place: String::new(),
                amount: if p.hit { 1.0 } else { 0.0 },
            });
            if p.hit {
                self.triggers.push((p.at, "flinch"));
                if let Some(s) = self.sentences.iter_mut().find(|s| s.who == p.at) {
                    s.hits += 1;
                    if mix((&s.id, s.hits, "mercy")) % MERCY_IN == 0 {
                        self.said.push((s.who, s.pos, BarkLine::Mercy));
                    }
                }
            }
        }
        self.pelts
            .retain(|p| !p.landed || now < p.thrown + p.flight + KEEP_PELTS_S);
        // The seen list only for those still being served.
        self.seen
            .retain(|(_, at)| self.sentences.iter().any(|s| s.who == *at));
    }
}

/// The one sentenced: to the stocks, and in them.
pub(crate) fn held_want(st: &Stocks, a: &Around) -> Option<Want> {
    let s = st.sentence_of(a.me)?;
    if s.waiting() {
        // Stands where the court left them until the guard comes for them.
        return Some(Want {
            activity: Activity::Stocks,
            at: Some(s.waits),
            look: s.escort.map(|_| s.at + DVec3::Y * 1.0),
            ..Default::default()
        });
    }
    Some(Want {
        activity: Activity::Stocks,
        spot: Some(s.frame),
        at: Some(s.at),
        facing: Some(s.facing),
        action: s.action.clone(),
        look: s
            .held()
            .then(|| s.at + s.facing.as_dvec3() * 5.0 + DVec3::Y * 0.4),
        ..Default::default()
    })
}

/// The guard walking them there, those standing round, the kin with water.
pub(crate) fn town_want(st: &Stocks, a: &Around) -> Option<Want> {
    if let Some(s) = st.sentences.iter().find(|s| s.escort == Some(a.me)) {
        // At their elbow: to their right and a little behind, the way they go.
        let way = DVec3::new(s.at.x - s.pos.x, 0.0, s.at.z - s.pos.z);
        let way = if way.length() > 0.5 {
            way.normalize()
        } else {
            s.facing.as_dvec3()
        };
        let right = DVec3::new(-way.z, 0.0, way.x);
        let at = s.pos + right * ESCORT_SIDE_M - way * ESCORT_BACK_M;
        return Some(Want {
            activity: Activity::Guard,
            at: Some(at),
            facing: Some(way.as_vec3()),
            look: Some(s.pos + DVec3::Y * 1.5),
            ..Default::default()
        });
    }
    if let Some(s) = st
        .sentences
        .iter()
        .find(|s| s.kin.is_some_and(|k| k.who == a.me))
    {
        let at = s.front();
        return Some(Want {
            activity: Activity::Errand,
            at: Some(at),
            facing: Some((-s.facing).normalize_or_zero()),
            look: Some(s.head()),
            ..Default::default()
        });
    }
    let o = st.onlookers.iter().find(|o| o.who == a.me)?;
    let s = st.sentence_of(o.at)?;
    let at = s.ring(o.slot);
    let face = DVec3::new(s.at.x - at.x, 0.0, s.at.z - at.z).normalize_or_zero();
    Some(Want {
        activity: Activity::Jeer,
        at: Some(at),
        facing: Some(face.as_vec3()),
        look: Some(s.head()),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_petty_crimes_go_to_the_stocks() {
        assert!(to_the_stocks("theft"));
        assert!(to_the_stocks("impersonation"));
        assert!(!to_the_stocks("murder"));
        assert!(!to_the_stocks("assault"));
        assert!(!to_the_stocks("trespass"));
    }

    #[test]
    fn a_pelt_arcs_from_the_hand_to_the_head() {
        let p = Pelt {
            by: Entity::PLACEHOLDER,
            at: Entity::PLACEHOLDER,
            from: DVec3::new(0.0, 1.6, 4.0),
            to: DVec3::new(0.0, 1.0, 0.0),
            thrown: 10.0,
            flight: 0.6,
            item: "cabbage",
            hit: true,
            landed: false,
        };
        assert!(p.position(10.0).distance(p.from) < 1e-9);
        assert!(p.position(10.6).distance(p.to) < 1e-9);
        assert!(p.position(10.3).y > 1.5, "{:?}", p.position(10.3));
    }
}
