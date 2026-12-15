//! Chores about the house, done out of doors where the street sees them: the step swept in the
//! morning, the cloth shaken out after dinner, the firewood split at the block beside the house
//! in the afternoon and carried in. Neighbours out at the same time call across to each other.
//!
//! * **The yard.** Each household's way out ([`Yard`]): before its door, the way out of it, and,
//!   on whichever side of the door there is room, a woodpile against the wall and a chopping
//!   block before it ([`PILE_SIDE_M`], [`BLOCK_OUT_M`]), the axe left in the block. The pile and
//!   the block stand there all day ([`Chores::show`]).
//! * **Sweeping the step.** Most mornings ([`SWEEP_IN_100`], the street about the same time in
//!   [`SWEEP_H`], each household within [`STAGGER_H`] of it, dry), the one who keeps house (else a child, else a grown one at home) comes
//!   out with the broom (param `broom`) and sweeps the step and the way before it out into the
//!   street, a few strokes at each of [`SWEEP_AT`] (param `sweep`, story word `sweep`).
//! * **Over the way.** Two of them out at once within [`GREET_M`] of each other, not yet spoken
//!   today, stop, turn to each other and lean on their brooms (param `lean`): one calls a good
//!   morning, the other answers ([`BarkLine::Greet`]), and now and then they have the news
//!   ([`BarkLine::Gossip`]) before going back to it ([`CHAT_S`], story word `greet`).
//! * **Shaking the cloth.** After dinner ([`SHAKE_H`], [`SHAKE_IN_100`]) the cloth is shaken out
//!   at the door (param `cloth`, trigger `shake_cloth` twice, story word `shake`).
//! * **Firewood.** On working days, dry, home from work before supper ([`WOOD_H`],
//!   [`WOOD_IN_100`]): a grown one at home who does not keep house, else the one who does, else
//!   a child for the kindling, goes to the block, takes the
//!   axe from it (param `axe`; the one drawn in the block goes) and splits logs, a stroke every
//!   [`CHOP_S`] (trigger `chop`), the split pieces falling and gathering round the block. Then
//!   it gathers them up (trigger `gather_logs`), lays the axe back in the block and carries the
//!   armful in (param `carry_logs`; story words `chop`, `firewood` with the pieces).
//! * **Rain.** Nothing starts in the rain; a sweeper or a shaker goes in, a chopper gathers what
//!   it has split and goes in with it.
//!
//! The housework of the early modern household was mostly the mistress's and the maid's, and
//! the work most often met with in the records is fetching water, fetching and splitting fuel,
//! sweeping and cleaning (Whittle et al., *The Experience of Work in Early Modern England*,
//! 2022, "Housework and Carework"): the step was swept out into the street, the cloth shaken at
//! the door, and the wood split by the men and the boys at the block by the woodpile. Doorstep
//! talk across the lane was where the street's news went round. In the games: Kingdom Come:
//! Deliverance's villagers at their chores in the yard, and the camps of Red Dead Redemption 2
//! where someone is always splitting wood.

use std::collections::HashMap;

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::days::{Activity, Around, Want};

/// Sweeping: the hours the street starts in (a hash of the day; each household up to
/// [`STAGGER_H`] after), and the mornings in a hundred a household sweeps.
pub const SWEEP_H: [f64; 2] = [7.0, 8.4];
pub const STAGGER_H: f64 = 0.06;
pub const SWEEP_IN_100: u64 = 75;
/// The places swept, before the door (meters: out from the door, to its side), and how long at
/// each (s, between).
pub const SWEEP_AT: [[f64; 2]; 5] = [
    [-0.55, 0.0],
    [-0.15, 0.75],
    [-0.15, -0.75],
    [0.5, 0.0],
    [1.15, 0.0],
];
pub const SWEEP_EACH_S: [f64; 2] = [13.0, 22.0];
/// Shaking the cloth after dinner: the hours (as sweeping's), the days in a hundred, and how
/// long (s); the second shake this far in.
pub const SHAKE_H: [f64; 2] = [12.9, 13.3];
pub const SHAKE_IN_100: u64 = 45;
pub const SHAKE_S: f64 = 7.0;
pub const SHAKE_AGAIN_S: f64 = 3.4;
/// Firewood when the day's work is done, before supper: the hours (each household its own), the
/// days in a hundred; strokes (between), a stroke
/// every (s, between); gathering up takes this long (s).
pub const WOOD_H: [f64; 2] = [17.85, 18.35];
pub const WOOD_IN_100: u64 = 60;
pub const CHOPS: [u64; 2] = [8, 14];
pub const CHOP_S: [f64; 2] = [1.7, 2.4];
pub const GATHER_S: f64 = 2.8;
/// ... the split pieces in its arms this far into it (s; the animation's `GATHERED`): they go
/// from round the block then.
pub const GATHERED_S: f64 = 1.15;
/// A chore not begun this long after its hour (nobody free) is let go for the day (hours).
pub const LATE_H: f64 = 0.6;
/// Getting there: at its place within this (meters), or gives up after this (s).
pub const THERE_M: f64 = 0.6;
pub const GOING_MOST_S: f64 = 40.0;
/// The woodpile: against the wall this far to the side of the door (its middle), this long
/// along the wall and this deep; the block this far out from the wall, at the pile's middle;
/// the chopper stands this far out from the block, facing the wall.
pub const PILE_SIDE_M: f64 = 2.3;
pub const PILE_LEN_M: f64 = 1.5;
pub const PILE_DEEP_M: f64 = 0.5;
pub const BLOCK_OUT_M: f64 = 1.35;
pub const STAND_OUT_M: f64 = 0.72;
/// Two out at once this near call across to each other (meters); they talk this long (s,
/// between), the answer this far in, the news this far in, one time in this many.
pub const GREET_M: f64 = 16.0;
pub const CHAT_S: [f64; 2] = [7.0, 12.0];
pub const ANSWER_S: f64 = 1.6;
pub const NEWS_S: f64 = 4.2;
pub const NEWS_IN_100: u64 = 55;

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn between(h: u64, [lo, hi]: [f64; 2]) -> f64 {
    lo + (hi - lo) * (h % 10_000) as f64 / 10_000.0
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn toward(from: DVec3, to: DVec3) -> DVec3 {
    (to - from).with_y(0.0).normalize_or(DVec3::Z)
}

/// A household's way out, as the town gives it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Yard {
    /// On the ground just outside the door, and the way out of it.
    pub door: DVec3,
    pub out: DVec3,
    /// The woodpile's side of the door (+1 the door's right as one comes out), where there is
    /// room for one.
    pub pile: Option<f64>,
}

impl Yard {
    /// The door's right, as one comes out of it.
    fn right(&self) -> DVec3 {
        DVec3::new(-self.out.z, 0.0, self.out.x)
    }

    /// Where a piece of the yard is: `out` from the door's ground point (toward the street),
    /// `side` to its right.
    fn at(&self, out: f64, side: f64) -> DVec3 {
        self.door + self.out * out + self.right() * side
    }

    /// The pile's middle against the wall, the block, and where the chopper stands (a pile on
    /// side `s`). The door point is [`DOOR_OUT_M`] out from the wall.
    pub fn wood(door: DVec3, out: DVec3, s: f64) -> [DVec3; 3] {
        let y = Yard {
            door,
            out,
            pile: Some(s),
        };
        let wall = -DOOR_OUT_M;
        [
            y.at(wall + PILE_DEEP_M * 0.5 + 0.05, s * PILE_SIDE_M),
            y.at(wall + BLOCK_OUT_M, s * PILE_SIDE_M),
            y.at(wall + BLOCK_OUT_M + STAND_OUT_M, s * PILE_SIDE_M),
        ]
    }
}

/// The door point is this far out from the wall (meters; as wash day's).
pub const DOOR_OUT_M: f64 = 1.2;
/// A town without door portals marks each house's way out with a spot of this kind
/// (`Other`), owned by the house's room, at its door point and facing in.
pub const DOOR_KIND: &str = "door";

/// A resident as the chores see it.
#[derive(Debug, Clone, PartialEq)]
pub struct Homebody {
    pub who: Entity,
    /// Its id (for what is drawn by lot).
    pub id: String,
    pub pos: DVec3,
    /// Its home room (the household).
    pub home: String,
    pub homemaker: bool,
    pub child: bool,
    /// At home by its day, awake, and not caught up in anything else.
    pub free: bool,
    /// Not alarmed, frightened, mourning or the like (a chore under way goes on).
    pub calm: bool,
}

/// The chores.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Chore {
    Sweep,
    Shake,
    Wood,
}

impl Chore {
    pub const ALL: [Chore; 3] = [Chore::Sweep, Chore::Shake, Chore::Wood];

    fn hours(self) -> [f64; 2] {
        match self {
            Chore::Sweep => SWEEP_H,
            Chore::Shake => SHAKE_H,
            Chore::Wood => WOOD_H,
        }
    }

    fn in_100(self) -> u64 {
        match self {
            Chore::Sweep => SWEEP_IN_100,
            Chore::Shake => SHAKE_IN_100,
            Chore::Wood => WOOD_IN_100,
        }
    }

    /// The street keeps the same hour for it (the morning's sweeping, the cloth after dinner),
    /// give or take [`STAGGER_H`].
    fn together(self) -> bool {
        self != Chore::Wood
    }

    fn word(self) -> &'static str {
        match self {
            Chore::Sweep => "sweep",
            Chore::Shake => "shake",
            Chore::Wood => "chop",
        }
    }
}

/// Where a chore is at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    /// On its way to its place (the first sweeping place, the door, the block).
    Going { since: f64 },
    /// Sweeping at place `at` of [`SWEEP_AT`] until `until`.
    Sweeping { at: usize, until: f64 },
    /// Shaking the cloth at the door; `again` the second shake given.
    Shaking { since: f64, again: bool },
    /// At the block: `chops` strokes done of `of`, the next at `next`.
    Chopping { chops: u64, of: u64, next: f64 },
    /// Gathering up the split wood.
    Gathering { since: f64 },
    /// Carrying it in to the door.
    Carrying { since: f64 },
}

/// A word over the way with a neighbour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Talk {
    pub with: Entity,
    pub since: f64,
    pub until: f64,
    /// It called first (the other answers).
    pub first: bool,
    pub news: bool,
    pub said: u8,
}

/// One at a chore.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub who: Entity,
    pub home: String,
    pub chore: Chore,
    pub step: Step,
    /// Where it stands now, and the way it faces there.
    pub place: DVec3,
    pub face: DVec3,
    pub talk: Option<Talk>,
    /// Spoken with a neighbour this chore.
    pub greeted: bool,
}

/// The households' chores.
#[derive(Resource, Debug, Default, Clone)]
pub struct Chores {
    /// No chores and no woodpiles out (a test or a scene that needs the streets left alone, a
    /// town that keeps its own yards).
    pub quiet: bool,
    /// Every chore every day (`Some(100)`), none (`Some(0)`); `None`: by each chore's odds.
    pub in_100: Option<u64>,
    /// The households' yards (by home room; `None`: no way out found).
    pub yards: HashMap<String, Option<Yard>>,
    pub jobs: Vec<Job>,
    /// Chores begun or let go today: (home, chore).
    done: Vec<(String, Chore)>,
    day: u64,
    /// Split pieces lying round each block (home, pieces).
    pub split: HashMap<String, u32>,
    /// Gathered up off the ground, in the arms (home, pieces).
    armful: HashMap<String, u32>,
    pub said: Vec<(Entity, DVec3, BarkLine)>,
    pub triggers: Vec<(Entity, &'static str)>,
    left: Vec<Entity>,
    /// Drawn: woodpiles (home, entity), axes in their blocks, the split pieces.
    piles: Vec<(String, Entity)>,
    axes: Vec<(String, Entity)>,
    pieces: Vec<(String, u32, Entity)>,
    /// Where those at chores are, as of the last step.
    at: Vec<(Entity, DVec3)>,
}

impl Chores {
    /// What `who` is at.
    pub fn of(&self, who: Entity) -> Option<&Job> {
        self.jobs.iter().find(|j| j.who == who)
    }

    /// Is `who` at a chore?
    pub fn busy(&self, who: Entity) -> bool {
        self.of(who).is_some()
    }

    /// Those let go this step (back to their day): calm their poses.
    pub fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    /// The households whose yards are not known yet.
    pub fn unknown<'a>(&'a self, folk: &'a [Homebody]) -> impl Iterator<Item = &'a str> + 'a {
        folk.iter()
            .map(|f| f.home.as_str())
            .filter(|h| !h.is_empty() && !self.yards.contains_key(*h))
    }

    /// The hour `chore` starts in `home` on `day`, if it is done that day.
    pub fn hour_of(&self, home: &str, chore: Chore, day: u64) -> Option<f64> {
        let odds = self.in_100.unwrap_or(chore.in_100());
        (mix((home, day, chore.word(), "odds")) % 100 < odds).then(|| {
            if chore.together() {
                between(mix((day, chore.word(), "street")), chore.hours())
                    + between(mix((home, day, chore.word(), "hour")), [0.0, STAGGER_H])
            } else {
                between(mix((home, day, chore.word(), "hour")), chore.hours())
            }
        })
    }

    /// One step: chores started at their hours, carried on, finished. `working` it is not the
    /// day of rest; `fair` it is not raining.
    #[allow(clippy::too_many_arguments)]
    pub fn tend(
        &mut self,
        folk: &[Homebody],
        day: u64,
        hour: f64,
        working: bool,
        fair: bool,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        if day != self.day {
            self.day = day;
            self.done.clear();
        }
        let said = |kind: &str, who: Entity, item: &str, amount: f64| StoryEvent {
            kind: kind.into(),
            actor: Some(who),
            target: None,
            item: item.into(),
            amount,
            ..Default::default()
        };
        let find = |who: Entity| folk.iter().find(|f| f.who == who);
        // Those at it: on, or let go.
        let mut gone = Vec::new();
        let mut started_talks: Vec<(Entity, Talk)> = Vec::new();
        for (k, j) in self.jobs.iter_mut().enumerate() {
            let Some(f) = find(j.who) else {
                gone.push(k);
                continue;
            };
            let Some(yard) = self.yards.get(&j.home).copied().flatten() else {
                gone.push(k);
                continue;
            };
            if !f.calm || self.quiet {
                gone.push(k);
                continue;
            }
            let there = flat(f.pos, j.place) <= THERE_M;
            match j.step {
                Step::Going { since } => {
                    if !fair {
                        gone.push(k);
                    } else if there {
                        // Where it stopped is its place (it turns there).
                        j.place = f.pos;
                        j.step = match j.chore {
                            Chore::Sweep => Step::Sweeping {
                                at: 0,
                                until: now + between(mix((&j.home, day, 0, "sweep")), SWEEP_EACH_S),
                            },
                            Chore::Shake => {
                                self.triggers.push((j.who, "shake_cloth"));
                                events.push(said("shake", j.who, &j.home, 0.0));
                                Step::Shaking {
                                    since: now,
                                    again: false,
                                }
                            }
                            Chore::Wood => {
                                let of = CHOPS[0]
                                    + mix((&j.home, day, "chops")) % (CHOPS[1] - CHOPS[0] + 1);
                                events.push(said("chop", j.who, &j.home, 0.0));
                                Step::Chopping {
                                    chops: 0,
                                    of,
                                    next: now + 0.8,
                                }
                            }
                        };
                    } else if now - since > GOING_MOST_S {
                        gone.push(k);
                    }
                }
                Step::Sweeping { at, until } => {
                    if !fair {
                        gone.push(k);
                        continue;
                    }
                    // Where it stopped is its place: the walk stops short, and it turns there.
                    if there {
                        j.place = f.pos;
                    }
                    if let Some(t) = j.talk {
                        // Back to it after the word, with the time it took added on.
                        if now >= t.until {
                            j.talk = None;
                            j.step = Step::Sweeping {
                                at,
                                until: until + (t.until - t.since),
                            };
                        }
                        continue;
                    }
                    if now >= until {
                        let next = at + 1;
                        if next >= SWEEP_AT.len() {
                            gone.push(k);
                            continue;
                        }
                        let [o, s] = SWEEP_AT[next];
                        j.place = yard.at(o, s);
                        j.face = yard.out;
                        j.step = Step::Sweeping {
                            at: next,
                            until: now + between(mix((&j.home, day, next, "sweep")), SWEEP_EACH_S),
                        };
                    }
                }
                Step::Shaking { since, again } => {
                    if let Some(t) = j.talk {
                        if now >= t.until {
                            j.talk = None;
                            gone.push(k);
                        }
                        continue;
                    }
                    let t = now - since;
                    if !again && t >= SHAKE_AGAIN_S {
                        self.triggers.push((j.who, "shake_cloth"));
                        j.step = Step::Shaking { since, again: true };
                    }
                    if t >= SHAKE_S {
                        gone.push(k);
                    }
                }
                Step::Chopping { chops, of, next } => {
                    if !fair || chops >= of {
                        if chops == 0 {
                            gone.push(k);
                            continue;
                        }
                        self.triggers.push((j.who, "gather_logs"));
                        j.step = Step::Gathering { since: now };
                        continue;
                    }
                    if now >= next {
                        self.triggers.push((j.who, "chop"));
                        *self.split.entry(j.home.clone()).or_default() += 1;
                        j.step = Step::Chopping {
                            chops: chops + 1,
                            of,
                            next: now + between(mix((&j.home, day, chops, "stroke")), CHOP_S),
                        };
                    }
                }
                Step::Gathering { since } => {
                    if now - since >= GATHERED_S
                        && let Some(n) = self.split.remove(&j.home)
                    {
                        self.armful.insert(j.home.clone(), n);
                    }
                    if now - since >= GATHER_S {
                        let pieces = self
                            .armful
                            .remove(&j.home)
                            .or_else(|| self.split.remove(&j.home))
                            .unwrap_or(0);
                        events.push(said("firewood", j.who, &j.home, f64::from(pieces)));
                        j.place = yard.door - yard.out * 0.4;
                        j.face = -yard.out;
                        j.step = Step::Carrying { since: now };
                    }
                }
                Step::Carrying { since } => {
                    if there || now - since > GOING_MOST_S {
                        gone.push(k);
                    }
                }
            }
        }
        for &k in gone.iter().rev() {
            let j = self.jobs.remove(k);
            self.armful.remove(&j.home);
            self.left.push(j.who);
            // One talking with it goes back to its own.
            for o in &mut self.jobs {
                if o.talk.is_some_and(|t| t.with == j.who) {
                    o.talk = None;
                }
            }
        }
        // Over the way: two out at once, near, not yet spoken.
        let out: Vec<(usize, DVec3)> = self
            .jobs
            .iter()
            .enumerate()
            .filter(|(_, j)| {
                j.talk.is_none()
                    && !j.greeted
                    && matches!(j.step, Step::Sweeping { .. } | Step::Shaking { .. })
            })
            .filter_map(|(k, j)| find(j.who).map(|f| (k, f.pos)))
            .collect();
        let mut paired: Vec<usize> = Vec::new();
        for (a, pa) in &out {
            if paired.contains(a) {
                continue;
            }
            let other = out
                .iter()
                .filter(|(b, pb)| {
                    b != a
                        && !paired.contains(b)
                        && self.jobs[*b].home != self.jobs[*a].home
                        && flat(*pa, *pb) <= GREET_M
                })
                .min_by(|x, y| flat(*pa, x.1).total_cmp(&flat(*pa, y.1)));
            if let Some(&(b, _)) = other {
                paired.extend([*a, b]);
                let (ja, jb) = (&self.jobs[*a], &self.jobs[b]);
                let key = (ja.home.as_str().min(jb.home.as_str()), day);
                let len = between(mix((key, "chat")), CHAT_S);
                let news = mix((key, "news")) % 100 < NEWS_IN_100;
                started_talks.push((
                    ja.who,
                    Talk {
                        with: jb.who,
                        since: now,
                        until: now + len,
                        first: true,
                        news,
                        said: 0,
                    },
                ));
                started_talks.push((
                    jb.who,
                    Talk {
                        with: ja.who,
                        since: now,
                        until: now + len,
                        first: false,
                        news,
                        said: 0,
                    },
                ));
            }
        }
        for (who, t) in started_talks {
            if let Some(j) = self.jobs.iter_mut().find(|j| j.who == who) {
                j.talk = Some(t);
                j.greeted = true;
                if t.first {
                    events.push(StoryEvent {
                        kind: "greet".into(),
                        actor: Some(who),
                        target: Some(t.with),
                        item: j.home.clone(),
                        ..Default::default()
                    });
                }
            }
        }
        // The words.
        for j in &mut self.jobs {
            let Some(t) = j.talk.as_mut() else {
                continue;
            };
            let Some(pos) = find(j.who).map(|f| f.pos) else {
                continue;
            };
            let at = now - t.since;
            if t.said == 0 && (t.first || at >= ANSWER_S) {
                t.said = 1;
                self.said.push((j.who, pos, BarkLine::Greet));
                self.triggers.push((j.who, "wave"));
            } else if t.said == 1 && t.first && t.news && at >= NEWS_S {
                t.said = 2;
                self.said.push((j.who, pos, BarkLine::Gossip));
            }
        }
        self.at = self
            .jobs
            .iter()
            .filter_map(|j| find(j.who).map(|f| (j.who, f.pos)))
            .collect();
        // New chores at their hours.
        if self.quiet {
            return;
        }
        let homes: Vec<String> = {
            let mut v: Vec<String> = folk
                .iter()
                .filter(|f| !f.home.is_empty())
                .map(|f| f.home.clone())
                .collect();
            v.sort();
            v.dedup();
            v
        };
        for home in homes {
            if self.jobs.iter().any(|j| j.home == home) {
                continue;
            }
            let Some(yard) = self.yards.get(&home).copied().flatten() else {
                continue;
            };
            for chore in Chore::ALL {
                if self.done.iter().any(|d| d.0 == home && d.1 == chore) {
                    continue;
                }
                let Some(start) = self.hour_of(&home, chore, day) else {
                    self.done.push((home.clone(), chore));
                    continue;
                };
                if hour < start {
                    continue;
                }
                let off = (chore == Chore::Wood && (!working || yard.pile.is_none())) || !fair;
                if hour > start + LATE_H || off {
                    if hour > start + LATE_H || chore == Chore::Wood {
                        self.done.push((home.clone(), chore));
                    }
                    continue;
                }
                let ours = folk.iter().filter(|f| f.home == home && f.free);
                let pick = match chore {
                    // The one who keeps house, else a child, else a grown one.
                    Chore::Sweep | Chore::Shake => {
                        ours.min_by_key(|f| (!f.homemaker, !f.child, f.who.index_u32()))
                    }
                    // A grown one who does not keep house, else the one who does, else a child.
                    Chore::Wood => ours.min_by_key(|f| (f.child, f.homemaker, f.who.index_u32())),
                };
                let Some(f) = pick else {
                    continue;
                };
                let (place, face) = match chore {
                    Chore::Sweep => {
                        let [o, s] = SWEEP_AT[0];
                        (yard.at(o, s), yard.out)
                    }
                    Chore::Shake => (yard.at(-0.3, 0.0), yard.out),
                    Chore::Wood => {
                        let [_, block, stand] =
                            Yard::wood(yard.door, yard.out, yard.pile.unwrap_or(1.0));
                        (stand, toward(stand, block))
                    }
                };
                self.done.push((home.clone(), chore));
                if chore == Chore::Sweep {
                    events.push(said("sweep", f.who, &home, 0.0));
                }
                self.jobs.push(Job {
                    who: f.who,
                    home: home.clone(),
                    chore,
                    step: Step::Going { since: now },
                    place,
                    face,
                    talk: None,
                    greeted: false,
                });
                break;
            }
        }
    }

    /// Where `who` goes, what it looks at, and the way it faces there.
    pub fn goal_of(&self, who: Entity) -> Option<(DVec3, Option<DVec3>, DVec3)> {
        let j = self.of(who)?;
        let face = j.face.with_y(0.0).normalize_or(DVec3::Z);
        if let Some(t) = j.talk
            && let Some(p) = self.at.iter().find(|o| o.0 == t.with).map(|o| o.1)
        {
            return Some((j.place, Some(p + DVec3::Y * 1.55), toward(j.place, p)));
        }
        let look = match j.step {
            Step::Sweeping { .. } => Some(j.place + face * 0.9),
            Step::Chopping { .. } | Step::Gathering { .. } => Some(j.place + face * STAND_OUT_M),
            _ => None,
        };
        Some((j.place, look, face))
    }

    /// The woodpiles, the axes in their blocks and the split wood, drawn as they are.
    pub(crate) fn show(&mut self, commands: &mut Commands) {
        let bark = StandardMaterial::hex(0x5b4632).with_roughness(0.9);
        let split = StandardMaterial::hex(0xb08a5a).with_roughness(0.85);
        let block = StandardMaterial::hex(0x6e5238).with_roughness(0.85);
        let haft = StandardMaterial::hex(0x8a6a44).with_roughness(0.7);
        let iron = StandardMaterial::hex(0x3a3a3e)
            .with_roughness(0.4)
            .with_metallic(0.85);
        // A quiet town keeps no woodpiles out (a scene, or a town with its own yards).
        if self.quiet {
            for (_, e) in self.piles.drain(..).chain(self.axes.drain(..)) {
                if let Ok(mut ec) = commands.get_entity(e) {
                    ec.despawn();
                }
            }
            for (_, _, e) in self.pieces.drain(..) {
                if let Ok(mut ec) = commands.get_entity(e) {
                    ec.despawn();
                }
            }
            return;
        }
        // The piles and blocks: once, as each yard is known.
        for (home, yard) in &self.yards {
            let Some(yard) = yard else {
                continue;
            };
            let Some(s) = yard.pile else {
                continue;
            };
            if self.piles.iter().any(|p| &p.0 == home) {
                continue;
            }
            let [pile, blk, _] = Yard::wood(yard.door, yard.out, s);
            let rot = Quat::from_rotation_arc(
                Vec3::Z,
                yard.out.as_vec3().with_y(0.0).normalize_or(Vec3::Z),
            );
            let root = commands
                .spawn((
                    Name::new("woodpile"),
                    Transform {
                        translation: pile,
                        rotation: rot,
                        ..Default::default()
                    },
                ))
                .id();
            // Logs lying end-out from the wall, in rows of 4, 3 and 2 (local Z out of the wall,
            // X along it): a dozen meshes a house, with the block and the axe.
            let lie = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
            for (row, n) in [4u32, 3, 2].into_iter().enumerate() {
                for i in 0..n {
                    let x = (i as f32 - (n as f32 - 1.0) * 0.5) * 0.3;
                    let jit = (mix((home, row, i)) % 100) as f32 / 100.0;
                    commands.spawn((
                        Transform {
                            translation: DVec3::new(
                                x as f64,
                                0.14 + row as f64 * 0.25,
                                (jit as f64 - 0.5) * 0.06,
                            ),
                            rotation: lie,
                            ..Default::default()
                        },
                        MeshRenderer::new(
                            Shape::Cylinder {
                                radius: 0.13 + jit * 0.02,
                                height: PILE_DEEP_M as f32,
                                segments: 9,
                            },
                            if (row as u32 + i).is_multiple_of(3) {
                                split
                            } else {
                                bark
                            },
                        ),
                        ChildOf(root),
                    ));
                }
            }
            // The chopping block, a round of an old trunk.
            let b = commands
                .spawn((
                    Name::new("chopping block"),
                    Transform {
                        translation: blk + DVec3::Y * 0.24,
                        rotation: rot,
                        ..Default::default()
                    },
                    MeshRenderer::new(
                        Shape::Cylinder {
                            radius: 0.25,
                            height: 0.48,
                            segments: 14,
                        },
                        block,
                    ),
                ))
                .id();
            self.piles.push((home.clone(), root));
            self.piles.push((home.clone(), b));
        }
        // The axes: in the block unless one has it in hand.
        for (home, yard) in &self.yards {
            let Some(Some(s)) = yard.map(|y| y.pile) else {
                continue;
            };
            let Some(yard) = yard else {
                continue;
            };
            let in_hand = self.jobs.iter().any(|j| {
                &j.home == home && j.chore == Chore::Wood && matches!(j.step, Step::Chopping { .. })
            });
            let drawn = self.axes.iter().position(|a| &a.0 == home);
            match (in_hand, drawn) {
                (true, Some(k)) => {
                    let (_, e) = self.axes.remove(k);
                    if let Ok(mut ec) = commands.get_entity(e) {
                        ec.despawn();
                    }
                }
                (false, None) => {
                    let [_, blk, _] = Yard::wood(yard.door, yard.out, s);
                    let rot = Quat::from_rotation_arc(
                        Vec3::Z,
                        yard.out.as_vec3().with_y(0.0).normalize_or(Vec3::Z),
                    );
                    // Its bit sunk in the top of the block, the haft up and out toward the
                    // street.
                    let axe = commands
                        .spawn((
                            Name::new("axe"),
                            Transform {
                                translation: blk + DVec3::Y * 0.5,
                                rotation: rot * Quat::from_rotation_x(0.75),
                                ..Default::default()
                            },
                            MeshRenderer::new(
                                Shape::Cuboid {
                                    size: [0.03, 0.09, 0.15],
                                },
                                iron,
                            ),
                        ))
                        .id();
                    commands.spawn((
                        Transform::from_translation(DVec3::new(0.0, 0.33, 0.0)),
                        MeshRenderer::new(
                            Shape::Cuboid {
                                size: [0.035, 0.66, 0.035],
                            },
                            haft,
                        ),
                        ChildOf(axe),
                    ));
                    self.axes.push((home.clone(), axe));
                }
                _ => {}
            }
        }
        // The split wood round the block.
        let mut want: Vec<(String, u32)> = self
            .split
            .iter()
            .flat_map(|(h, n)| (0..*n).map(move |i| (h.clone(), i)))
            .collect();
        want.sort();
        self.pieces.retain(|(h, i, e)| {
            let keep = want.iter().any(|w| &w.0 == h && w.1 == *i);
            if !keep && let Ok(mut ec) = commands.get_entity(*e) {
                ec.despawn();
            }
            keep
        });
        for (h, i) in want {
            if self.pieces.iter().any(|p| p.0 == h && p.1 == i) {
                continue;
            }
            let Some(Some(yard)) = self.yards.get(&h) else {
                continue;
            };
            let [_, blk, _] = Yard::wood(yard.door, yard.out, yard.pile.unwrap_or(1.0));
            // Fallen round the block, away from the chopper, in a heap.
            let m = mix((&h, i, "piece"));
            let a = (m % 360) as f64 / 360.0 * std::f64::consts::PI - std::f64::consts::FRAC_PI_2;
            let r = 0.42 + ((m >> 12) % 100) as f64 / 100.0 * 0.35;
            let dir = -yard.out * a.cos() + yard.right() * a.sin();
            let at = blk + dir * r + DVec3::Y * (0.05 + (i / 6) as f64 * 0.07);
            let yaw = ((m >> 20) % 628) as f32 / 100.0;
            let e = commands
                .spawn((
                    Transform {
                        translation: at,
                        rotation: Quat::from_rotation_y(yaw)
                            * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                        ..Default::default()
                    },
                    MeshRenderer::new(
                        Shape::Cuboid {
                            size: [0.09, 0.38, 0.06],
                        },
                        split,
                    ),
                ))
                .id();
            self.pieces.push((h, i, e));
        }
    }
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

/// Off with the chores' poses.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    poses(
        anim,
        &[
            ("broom", false),
            ("sweep", false),
            ("lean", false),
            ("cloth", false),
            ("axe", false),
            ("carry_logs", false),
        ],
    );
}

/// What one at a chore wants this step.
pub(crate) fn chores_want(
    c: &Chores,
    a: &Around,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let j = c.of(a.me)?;
    let (at, look, face) = c.goal_of(a.me)?;
    let talking = j.talk.is_some();
    let sweep = j.chore == Chore::Sweep;
    poses(
        anim,
        &[
            ("broom", sweep),
            (
                "sweep",
                sweep && !talking && matches!(j.step, Step::Sweeping { .. }),
            ),
            ("lean", sweep && talking),
            ("cloth", j.chore == Chore::Shake),
            ("axe", matches!(j.step, Step::Chopping { .. })),
            ("carry_logs", matches!(j.step, Step::Carrying { .. })),
        ],
    );
    Some(Want {
        activity: Activity::Chore,
        at: Some(at),
        facing: (!matches!(j.step, Step::Going { .. } | Step::Carrying { .. }))
            .then_some(face.as_vec3()),
        look,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(n: u32) -> Entity {
        Entity::from_raw_u32(n).unwrap()
    }

    fn body(n: u32, home: &str, homemaker: bool, child: bool) -> Homebody {
        Homebody {
            who: e(n),
            id: format!("p{n}"),
            pos: DVec3::ZERO,
            home: home.into(),
            homemaker,
            child,
            free: true,
            calm: true,
        }
    }

    /// Two houses facing +Z, 9 m apart; their doors 1.2 m out.
    fn yards(c: &mut Chores) {
        for (k, h) in ["a", "b"].iter().enumerate() {
            c.yards.insert(
                h.to_string(),
                Some(Yard {
                    door: DVec3::new(k as f64 * 9.0, 0.0, 1.2),
                    out: DVec3::Z,
                    pile: Some(1.0),
                }),
            );
        }
    }

    /// Steps the chores from `from_h` for `secs`, walking those at chores to their places
    /// (those not at one stay indoors at their house).
    #[allow(clippy::too_many_arguments)]
    fn run(
        c: &mut Chores,
        folk: &mut [Homebody],
        day: u64,
        from_h: f64,
        secs: f64,
        fair: bool,
        ev: &mut Vec<StoryEvent>,
        mut each: impl FnMut(&Chores, f64),
    ) {
        let mut now = 0.0;
        while now < secs {
            c.tend(folk, day, from_h + now / 3600.0, true, fair, now, ev);
            for f in folk.iter_mut() {
                match c.goal_of(f.who) {
                    Some((at, ..)) => {
                        let d = (at - f.pos).with_y(0.0);
                        f.pos += d.normalize_or_zero() * d.length().min(1.3 * 0.25);
                    }
                    None => {
                        let k = if f.home == "a" { 0.0 } else { 9.0 };
                        f.pos = DVec3::new(k, 0.0, -2.0);
                    }
                }
            }
            each(c, now);
            c.triggers.clear();
            now += 0.25;
        }
    }

    #[test]
    fn the_one_who_keeps_house_sweeps_the_step_out_into_the_street() {
        let mut c = Chores {
            in_100: Some(100),
            ..Default::default()
        };
        yards(&mut c);
        let mut folk = vec![
            body(1, "a", false, false),
            body(2, "a", true, false),
            body(3, "a", false, true),
        ];
        let start = c.hour_of("a", Chore::Sweep, 3).unwrap();
        assert!((SWEEP_H[0]..SWEEP_H[1] + STAGGER_H).contains(&start));
        let mut ev = Vec::new();
        let mut spots = Vec::new();
        run(
            &mut c,
            &mut folk,
            3,
            start - 0.01,
            300.0,
            true,
            &mut ev,
            |c, _| {
                if let Some(j) = c.jobs.iter().find(|j| j.chore == Chore::Sweep) {
                    assert_eq!(j.who, e(2), "the homemaker");
                    if let Step::Sweeping { at, .. } = j.step
                        && spots.last() != Some(&at)
                    {
                        spots.push(at);
                    }
                }
            },
        );
        assert_eq!(
            spots,
            vec![0, 1, 2, 3, 4],
            "every place before the door in turn"
        );
        assert!(
            ev.iter()
                .any(|x| x.kind == "sweep" && x.actor == Some(e(2)))
        );
        assert!(c.jobs.is_empty(), "back in");
        // Once a morning.
        run(
            &mut c,
            &mut folk,
            3,
            start + 0.1,
            30.0,
            true,
            &mut ev,
            |c, _| {
                assert!(c.jobs.iter().all(|j| j.chore != Chore::Sweep));
            },
        );
    }

    #[test]
    fn neighbours_out_at_once_call_across_and_go_back_to_it() {
        let mut c = Chores::default();
        yards(&mut c);
        let folk = vec![body(1, "a", true, false), body(2, "b", true, false)];
        for f in &folk {
            let y = c.yards[&f.home].unwrap();
            c.jobs.push(Job {
                who: f.who,
                home: f.home.clone(),
                chore: Chore::Sweep,
                step: Step::Sweeping { at: 1, until: 5.0 },
                place: y.at(0.0, 0.0),
                face: y.out,
                talk: None,
                greeted: false,
            });
        }
        let mut folk = folk;
        for f in folk.iter_mut() {
            f.pos = c.of(f.who).unwrap().place;
        }
        let mut ev = Vec::new();
        let mut now = 0.0;
        let mut talked = 0.0;
        while now < 30.0 {
            c.tend(&folk, 1, 8.0, true, true, now, &mut ev);
            if c.jobs.iter().all(|j| j.talk.is_some()) {
                talked += 0.25;
                // Facing each other.
                let (_, _, f1) = c.goal_of(e(1)).unwrap();
                assert!(f1.dot(DVec3::X) > 0.99, "{f1}");
                let (_, _, f2) = c.goal_of(e(2)).unwrap();
                assert!(f2.dot(-DVec3::X) > 0.99, "{f2}");
            }
            now += 0.25;
        }
        assert!(talked >= CHAT_S[0] - 0.5, "talked {talked} s");
        let greets: Vec<Entity> = c
            .said
            .iter()
            .filter(|s| s.2 == BarkLine::Greet)
            .map(|s| s.0)
            .collect();
        assert_eq!(greets, vec![e(1), e(2)], "one calls, the other answers");
        assert_eq!(ev.iter().filter(|x| x.kind == "greet").count(), 1);
        // Back to sweeping, the time lost added on; once a chore.
        assert!(c.jobs.iter().all(|j| j.talk.is_none() && j.greeted));
    }

    #[test]
    fn a_grown_one_splits_the_firewood_and_carries_the_armful_in() {
        let mut c = Chores {
            in_100: Some(100),
            ..Default::default()
        };
        yards(&mut c);
        let mut folk = vec![
            body(1, "a", true, false),
            body(2, "a", false, true),
            body(3, "a", false, false),
        ];
        let start = c.hour_of("a", Chore::Wood, 4).unwrap();
        let mut ev = Vec::new();
        let mut most = 0;
        let mut carried = false;
        let mut tr = Vec::new();
        run(
            &mut c,
            &mut folk,
            4,
            start - 0.002,
            120.0,
            true,
            &mut ev,
            |c, _| {
                if let Some(j) = c.jobs.iter().find(|j| j.chore == Chore::Wood) {
                    assert_eq!(j.who, e(3), "the grown one who does not keep house");
                    carried |= matches!(j.step, Step::Carrying { .. });
                }
                most = most.max(c.split.get("a").copied().unwrap_or(0));
                tr.extend(c.triggers.iter().map(|t| t.1));
            },
        );
        let chops = tr.iter().filter(|t| **t == "chop").count() as u32;
        assert!(
            (CHOPS[0] as u32..=CHOPS[1] as u32).contains(&chops),
            "{chops} strokes"
        );
        assert_eq!(most, chops, "a piece split each stroke, lying by the block");
        assert!(tr.contains(&"gather_logs") && carried);
        let fw = ev
            .iter()
            .find(|x| x.kind == "firewood")
            .expect("carried in");
        assert_eq!(fw.amount, f64::from(chops));
        assert!(c.split.is_empty() && c.jobs.is_empty());
    }

    #[test]
    fn nothing_starts_in_the_rain_and_a_chopper_takes_in_what_it_has_split() {
        let mut c = Chores {
            in_100: Some(100),
            ..Default::default()
        };
        yards(&mut c);
        let mut folk = vec![body(1, "a", true, false)];
        let start = c.hour_of("a", Chore::Sweep, 2).unwrap();
        let mut ev = Vec::new();
        run(&mut c, &mut folk, 2, start, 60.0, false, &mut ev, |c, _| {
            assert!(c.jobs.is_empty());
        });
        // Rain on a chopper at it: gathers up and goes in.
        let start = c.hour_of("a", Chore::Wood, 5).unwrap();
        let mut rained = false;
        let mut gathered = false;
        let mut now = 0.0;
        while now < 90.0 {
            let fair = !rained;
            c.tend(&folk, 5, start + now / 3600.0, true, fair, now, &mut ev);
            if let Some((at, ..)) = c.goal_of(e(1)) {
                folk[0].pos = at;
            }
            if let Some(j) = c.of(e(1))
                && let Step::Chopping { chops, .. } = j.step
                && chops >= 3
            {
                rained = true;
            }
            gathered |= c.triggers.contains(&(e(1), "gather_logs"));
            c.triggers.clear();
            now += 0.25;
        }
        assert!(rained && gathered);
        assert!(ev.iter().any(|x| x.kind == "firewood" && x.amount >= 3.0));
    }
}
