//! Street hawkers: the milk-woman in the morning and the pie-man at dinner and supper go their
//! rounds of the town's streets, crying their wares at each corner, and a household that wants
//! some sends someone out to its door to buy.
//!
//! * **Who.** A resident in the group `trade.hawker` and `hawker.milk` or `hawker.pies` (given
//!   by [`crate::days::Resident::living`] to a role naming a milkmaid, a milkman, a pieman or a
//!   pie-woman; a hawker, pedlar or costermonger sells one or the other by its own lot).
//! * **Where.** Its round is the town's hawking stops: spots of kind `Other("hawk")` out in
//!   the street before the houses, facing the doors (as [`crate::populace`] lays them out). It
//!   goes to the nearest first and on to the nearest next.
//! * **When.** On working days, out of the rain: the milk in the early morning
//!   ([`Ware::rounds`]: before the town has gone to work), the hot pies at dinner and at
//!   supper. A round left unfinished when its hours are over is given up at the next stop.
//! * **A stop.** It stands there facing the doors and cries its wares ([`BarkLine::MilkBelow`],
//!   [`BarkLine::HotPies`]; trigger `cry_wares`) [`CRIES`] times, [`CRY_EVERY_S`] apart, and
//!   waits [`STOP_S`] (longer while there are buyers, up to [`STOP_MOST_S`]). The milk-woman sets
//!   her pails down there (trigger `set_down_pails`; param `carry_water` is up only while she
//!   walks); the pie-man keeps his tray on his arm (params `carry_load` and `carry_crate`,
//!   taken up with trigger `lift_load` and put down at the end with `set_down_load`).
//! * **Buyers.** At the first cry, each household with someone at home within [`HEAR_M`] (in
//!   or out of doors, awake and at leisure) wants some with a chance of
//!   [`Ware::buy_in_100`] (once a round): the one of them nearest comes out (the first calling
//!   [`BarkLine::OverHere`]; a child is sent if no grown one is free) and stands before the hawker, the later ones beside and behind in
//!   a little queue. One at a time they are served ([`SERVE_S`]; triggers `pay` on the buyer and
//!   `serve_wares` on the hawker, [`BarkLine::ThereYouAre`]) and walk back in. A milk buyer
//!   brings its jug-pail out and home (param `carry`).
//!
//! Story events: `hawk` (actor the hawker, item the ware, at each stop's first cry) and `buy`
//! (actor the buyer, target the hawker, item the ware).
//!
//! As the street cries of the old towns ("Milk below, maids!", "Hot pies, hot!"): the
//! milk-woman with her yoke of pails came round from first light and the servants came down to
//! the area door with a jug; the pie-man walked his round at the dinner and supper hours with a
//! tray or a can of hot pies, and stopped for whoever called him.

use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::days::{Activity, Around, Want};

/// The group of a hawker, and its ware's group prefix.
pub const GROUP: &str = "trade.hawker";
/// The kind of a hawking stop's spot.
pub const STOP_KIND: &str = "hawk";
/// At its place within this (flat m).
pub const THERE_M: f64 = 0.7;
/// A stop not reached in this long is passed over (s).
pub const GOING_MOST_S: f64 = 90.0;
/// At each stop: cries, this far apart (s); stays at least this long, at most this long (s).
pub const CRIES: u8 = 2;
pub const CRY_EVERY_S: f64 = 9.0;
pub const STOP_S: f64 = 20.0;
pub const STOP_MOST_S: f64 = 75.0;
/// Heard by households this near the stop (m).
pub const HEAR_M: f64 = 22.0;
/// A buyer is served in this long (s), the ware handed over this far in.
pub const SERVE_S: f64 = 4.5;
pub const HANDED_AT: f64 = 0.6;
/// A buyer not at the hawker in this long gives up; one walking back is let go after this (s).
pub const COME_MOST_S: f64 = 40.0;
pub const BACK_MOST_S: f64 = 30.0;
/// The queue: the first this far before the hawker, the rest beside and behind (m).
pub const QUEUE_M: f64 = 1.05;
pub const QUEUE_SIDE_M: f64 = 0.75;
pub const QUEUE_BACK_M: f64 = 0.7;
/// Rounds start up to this late in their hours, each hawker its own amount each day (h).
pub const STAGGER_H: f64 = 0.25;

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn unit(seed: u64) -> f64 {
    (seed >> 11) as f64 / (1u64 << 53) as f64
}

/// What a hawker sells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ware {
    Milk,
    Pies,
}

impl Ware {
    pub const ALL: [Ware; 2] = [Ware::Milk, Ware::Pies];

    pub fn name(self) -> &'static str {
        match self {
            Ware::Milk => "milk",
            Ware::Pies => "pies",
        }
    }

    pub fn from_name(name: &str) -> Option<Ware> {
        Ware::ALL.into_iter().find(|w| w.name() == name)
    }

    /// What a role sells, if it hawks: its own word, else (a hawker, a pedlar) by its lot.
    pub fn of(role: &str, id: &str) -> Option<Ware> {
        let r = role.to_lowercase();
        if r.contains("milk") || r.contains("dairymaid") {
            Some(Ware::Milk)
        } else if r.contains("pie") {
            Some(Ware::Pies)
        } else if ["hawker", "pedlar", "peddler", "costermonger"]
            .iter()
            .any(|w| r.contains(w))
        {
            Some(Ware::ALL[(mix((id, "hawks")) % 2) as usize])
        } else {
            None
        }
    }

    /// Its rounds' hours (from, to).
    pub fn rounds(self) -> &'static [(f64, f64)] {
        match self {
            Ware::Milk => &[(6.3, 8.4)],
            Ware::Pies => &[(11.3, 12.8), (17.2, 18.7)],
        }
    }

    /// In a hundred, the households that buy when they hear it.
    pub fn buy_in_100(self) -> u64 {
        match self {
            Ware::Milk => 50,
            Ware::Pies => 35,
        }
    }

    pub fn cry(self) -> BarkLine {
        match self {
            Ware::Milk => BarkLine::MilkBelow,
            Ware::Pies => BarkLine::HotPies,
        }
    }
}

/// Does `role` hawk wares in the street?
pub fn hawks(role: &str) -> bool {
    Ware::of(role, "").is_some()
}

/// A hawking stop this step (from the planner's spots).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stop {
    pub spot: Entity,
    pub at: DVec3,
    /// The way the hawker faces there (toward the doors).
    pub facing: DVec3,
}

/// A hawker this step (from the planner).
#[derive(Debug, Clone)]
pub struct Hawker {
    pub who: Entity,
    pub pos: DVec3,
    pub id: String,
    pub ware: Ware,
    /// Free to go round (awake, not taken up by something else).
    pub calm: bool,
}

/// Someone who might come out to buy (from the planner).
#[derive(Debug, Clone)]
pub struct Customer {
    pub who: Entity,
    pub pos: DVec3,
    /// Its household (its home room).
    pub house: String,
    /// Awake, at home or at leisure, not taken up by something else.
    pub free: bool,
    pub child: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stage {
    Going { since: f64 },
    Crying { since: f64, cries: u8 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BuyStage {
    Coming { since: f64 },
    Waiting,
    Served { since: f64, handed: bool },
    Back { since: f64 },
}

/// One come out to buy.
#[derive(Debug, Clone, PartialEq)]
pub struct Buyer {
    pub who: Entity,
    /// The hawker.
    pub of: Entity,
    pub ware: Ware,
    /// Its place in the queue, where it stands, the way it faces, the hawker's head.
    pub slot: usize,
    pub place: DVec3,
    pub face: DVec3,
    pub look: DVec3,
    /// Where it came from (it walks back there).
    pub from: DVec3,
    pub stage: BuyStage,
}

impl Buyer {
    pub fn served(&self) -> bool {
        matches!(
            self.stage,
            BuyStage::Back { .. } | BuyStage::Served { handed: true, .. }
        )
    }
}

/// A hawker's round.
#[derive(Debug, Clone, PartialEq)]
pub struct Round {
    pub who: Entity,
    pub ware: Ware,
    /// Which of the ware's rounds (its hours) this is.
    pub window: usize,
    /// The stops still to cry at, next first.
    pub stops: Vec<Entity>,
    pub stage: Stage,
    pub place: DVec3,
    pub face: DVec3,
    /// How many it has sold on this round.
    pub sold: u32,
}

impl Round {
    pub fn crying(&self) -> bool {
        matches!(self.stage, Stage::Crying { .. })
    }
}

/// The town's hawkers on their rounds, and those come out to them.
#[derive(Resource, Debug, Default, Clone)]
pub struct Hawkers {
    /// Nobody goes round (tests about other things).
    pub quiet: bool,
    /// In a hundred, the households that buy (else the ware's own).
    pub buy_in_100: Option<u64>,
    pub stops: Vec<Stop>,
    pub rounds: Vec<Round>,
    pub buyers: Vec<Buyer>,
    /// Rounds gone: (hawker, day, window).
    done: Vec<(Entity, u64, Ware, usize)>,
    /// Households that have bought (or not) this round: (house, day, ware, window).
    asked: Vec<(String, u64, Ware, usize)>,
    /// All sold, ever.
    pub sold: u32,
    pub(crate) said: Vec<(Entity, DVec3, BarkLine)>,
    pub(crate) triggers: Vec<(Entity, &'static str)>,
    left: Vec<Entity>,
}

impl Hawkers {
    pub fn of(&self, who: Entity) -> Option<&Round> {
        self.rounds.iter().find(|r| r.who == who)
    }

    pub fn buyer(&self, who: Entity) -> Option<&Buyer> {
        self.buyers.iter().find(|b| b.who == who)
    }

    pub fn busy(&self, who: Entity) -> bool {
        self.of(who).is_some() || self.buyer(who).is_some()
    }

    fn stop(&self, spot: Entity) -> Option<&Stop> {
        self.stops.iter().find(|s| s.spot == spot)
    }

    /// Hot food carried about and stopped: the pie-men crying at a stop (for the town's dog).
    pub fn food(&self) -> impl Iterator<Item = (Entity, DVec3, DVec3, &'static str)> + '_ {
        self.rounds
            .iter()
            .filter(|r| r.ware == Ware::Pies && r.crying())
            .map(|r| (r.who, r.place, r.face, r.ware.name()))
    }

    /// One step: rounds begun, walked and cried; buyers out, served and back in.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tend(
        &mut self,
        hawkers: &[Hawker],
        customers: &[Customer],
        stops: &[Stop],
        day: u64,
        hour: f64,
        working_day: bool,
        fair: bool,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        self.stops = stops.to_vec();
        self.done.retain(|d| d.1 + 1 >= day);
        self.asked.retain(|d| d.1 + 1 >= day);
        // Gone, or taken up by something else: the round ends where it is.
        let mut ended = Vec::new();
        for (k, r) in self.rounds.iter().enumerate() {
            let calm = hawkers.iter().any(|h| h.who == r.who && h.calm);
            if !calm || self.quiet {
                ended.push(k);
            }
        }
        for k in ended.into_iter().rev() {
            self.end(k, now);
        }
        // Buyers taken up by something else, or gone.
        let free = |e: Entity| customers.iter().any(|c| c.who == e && c.free);
        let mut gone = Vec::new();
        for (k, b) in self.buyers.iter().enumerate() {
            if !free(b.who) && !matches!(b.stage, BuyStage::Back { .. }) {
                gone.push(k);
            }
        }
        for k in gone.into_iter().rev() {
            let b = self.buyers.remove(k);
            self.left.push(b.who);
        }
        if self.quiet {
            return;
        }
        // New rounds, at their hours.
        if working_day && fair && !self.stops.is_empty() {
            for h in hawkers.iter().filter(|h| h.calm) {
                if self.busy(h.who) {
                    continue;
                }
                for (w, &(from, to)) in h.ware.rounds().iter().enumerate() {
                    let start = from + unit(mix((&h.id, day, w, "round"))) * STAGGER_H;
                    if !(start..to - 0.3).contains(&hour)
                        || self.done.contains(&(h.who, day, h.ware, w))
                    {
                        continue;
                    }
                    self.done.push((h.who, day, h.ware, w));
                    // The nearest next, from where it is.
                    let mut order = Vec::new();
                    let mut left: Vec<&Stop> = self.stops.iter().collect();
                    let mut at = h.pos;
                    while !left.is_empty() {
                        let (k, _) = left
                            .iter()
                            .enumerate()
                            .min_by(|a, b| flat(a.1.at, at).total_cmp(&flat(b.1.at, at)))
                            .unwrap();
                        let s = left.remove(k);
                        at = s.at;
                        order.push(s.spot);
                    }
                    let mut r = Round {
                        who: h.who,
                        ware: h.ware,
                        window: w,
                        stops: order,
                        stage: Stage::Going { since: now },
                        place: h.pos,
                        face: DVec3::Z,
                        sold: 0,
                    };
                    self.aim(&mut r);
                    if r.ware == Ware::Pies {
                        // The tray of pies taken up at the door.
                        self.triggers.push((r.who, "lift_load"));
                    }
                    self.rounds.push(r);
                    break;
                }
            }
        }
        // The rounds.
        let pos = |e: Entity| hawkers.iter().find(|h| h.who == e).map(|h| h.pos);
        let mut next = Vec::new();
        for k in 0..self.rounds.len() {
            let Some(p) = pos(self.rounds[k].who) else {
                continue;
            };
            if self.rounds[k].stops.is_empty() {
                next.push(k);
                continue;
            }
            match self.rounds[k].stage {
                Stage::Going { since } => {
                    let r = &mut self.rounds[k];
                    if flat(p, r.place) < THERE_M {
                        // It stands where it stopped (its buyers line up before it there).
                        r.place = p;
                        r.stage = Stage::Crying {
                            since: now,
                            cries: 0,
                        };
                        if r.ware == Ware::Milk {
                            self.triggers.push((r.who, "set_down_pails"));
                        }
                    } else if now - since > GOING_MOST_S {
                        next.push(k);
                    }
                }
                Stage::Crying { since, cries } => {
                    if cries < CRIES && now - since >= cries as f64 * CRY_EVERY_S {
                        let r = &mut self.rounds[k];
                        r.stage = Stage::Crying {
                            since,
                            cries: cries + 1,
                        };
                        self.triggers.push((r.who, "cry_wares"));
                        self.said.push((r.who, r.place, r.ware.cry()));
                        if cries == 0 {
                            let r = self.rounds[k].clone();
                            events.push(StoryEvent {
                                kind: "hawk".into(),
                                actor: Some(r.who),
                                item: r.ware.name().into(),
                                amount: r.stops.len() as f64,
                                ..Default::default()
                            });
                            self.call_out(&r, customers, hawkers, day, now);
                        }
                    }
                    let r = &self.rounds[k];
                    let waiting = self.buyers.iter().any(|b| {
                        b.of == r.who
                            && matches!(
                                b.stage,
                                BuyStage::Coming { .. }
                                    | BuyStage::Waiting
                                    | BuyStage::Served { .. }
                            )
                    });
                    let stayed = now - since;
                    if (stayed >= STOP_S && !waiting && cries >= CRIES) || stayed >= STOP_MOST_S {
                        next.push(k);
                    }
                }
            }
        }
        for k in next.into_iter().rev() {
            self.next(k, hour, now);
        }
        // The buyers.
        let at = |e: Entity| {
            customers
                .iter()
                .find(|c| c.who == e)
                .map(|c| c.pos)
                .or_else(|| pos(e))
        };
        let serving: Vec<Entity> = self
            .buyers
            .iter()
            .filter(|b| matches!(b.stage, BuyStage::Served { .. }))
            .map(|b| b.of)
            .collect();
        let mut first_up: Vec<(Entity, usize)> = Vec::new();
        for b in &self.buyers {
            if b.stage == BuyStage::Waiting && !serving.contains(&b.of) {
                match first_up.iter_mut().find(|f| f.0 == b.of) {
                    Some(f) if f.1 <= b.slot => {}
                    Some(f) => f.1 = b.slot,
                    None => first_up.push((b.of, b.slot)),
                }
            }
        }
        let mut home = Vec::new();
        for (k, b) in self.buyers.iter_mut().enumerate() {
            let Some(p) = at(b.who) else {
                home.push(k);
                continue;
            };
            match b.stage {
                BuyStage::Coming { since } => {
                    if flat(p, b.place) < THERE_M {
                        b.place = p;
                        b.stage = BuyStage::Waiting;
                    } else if now - since > COME_MOST_S {
                        b.stage = BuyStage::Back { since: now };
                    }
                }
                BuyStage::Waiting => {
                    if first_up.contains(&(b.of, b.slot)) {
                        b.stage = BuyStage::Served {
                            since: now,
                            handed: false,
                        };
                        self.triggers.push((b.who, "pay"));
                        self.triggers.push((b.of, "serve_wares"));
                    }
                }
                BuyStage::Served { since, handed } => {
                    if !handed && now - since >= SERVE_S * HANDED_AT {
                        b.stage = BuyStage::Served {
                            since,
                            handed: true,
                        };
                        let hawker_at = pos(b.of).unwrap_or(b.look);
                        self.said.push((b.of, hawker_at, BarkLine::ThereYouAre));
                        events.push(StoryEvent {
                            kind: "buy".into(),
                            actor: Some(b.who),
                            target: Some(b.of),
                            item: b.ware.name().into(),
                            amount: 1.0,
                            ..Default::default()
                        });
                        self.sold += 1;
                        if let Some(r) = self.rounds.iter_mut().find(|r| r.who == b.of) {
                            r.sold += 1;
                        }
                    }
                    if now - since >= SERVE_S {
                        b.stage = BuyStage::Back { since: now };
                    }
                }
                BuyStage::Back { since } => {
                    if flat(p, b.from) < 1.0 || now - since > BACK_MOST_S {
                        home.push(k);
                    }
                }
            }
        }
        for k in home.into_iter().rev() {
            let b = self.buyers.remove(k);
            self.left.push(b.who);
        }
    }

    /// Who hears the first cry at a stop and comes out.
    fn call_out(
        &mut self,
        r: &Round,
        customers: &[Customer],
        hawkers: &[Hawker],
        day: u64,
        now: f64,
    ) {
        let buy_in = self.buy_in_100.unwrap_or(r.ware.buy_in_100());
        let mut houses: Vec<&str> = Vec::new();
        for c in customers {
            if c.free
                && !c.house.is_empty()
                && flat(c.pos, r.place) < HEAR_M
                && !houses.contains(&c.house.as_str())
            {
                houses.push(&c.house);
            }
        }
        houses.sort_unstable();
        // Places in the queue still taken (by those not yet walking back).
        let mut taken: Vec<usize> = self
            .buyers
            .iter()
            .filter(|b| b.of == r.who && !matches!(b.stage, BuyStage::Back { .. }))
            .map(|b| b.slot)
            .collect();
        let mut first = true;
        for house in houses {
            let key = (house.to_string(), day, r.ware, r.window);
            if self.asked.contains(&key) {
                continue;
            }
            self.asked.push(key);
            if mix((house, day, r.ware.name(), r.window, "buy")) % 100 >= buy_in {
                continue;
            }
            // The grown one of the household nearest the stop comes out, else a child is sent.
            let Some(c) = customers
                .iter()
                .filter(|c| {
                    c.house == house
                        && c.free
                        && !self.busy(c.who)
                        && !hawkers.iter().any(|h| h.who == c.who)
                })
                .min_by(|a, b| {
                    (a.child, flat(a.pos, r.place))
                        .partial_cmp(&(b.child, flat(b.pos, r.place)))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
            else {
                continue;
            };
            let slot = (0..).find(|k| !taken.contains(k)).unwrap_or(0);
            taken.push(slot);
            let side = DVec3::new(-r.face.z, 0.0, r.face.x);
            let (row, col) = (slot / 3, slot % 3);
            let across: f64 = match col {
                0 => 0.0,
                1 => 1.0,
                _ => -1.0,
            };
            let place = r.place
                + r.face * (QUEUE_M + row as f64 * QUEUE_BACK_M + 0.25 * across.abs())
                + side * (across * QUEUE_SIDE_M);
            if first {
                first = false;
                self.said.push((c.who, c.pos, BarkLine::OverHere));
            }
            self.buyers.push(Buyer {
                who: c.who,
                of: r.who,
                ware: r.ware,
                slot,
                place,
                face: (r.place - place).with_y(0.0).normalize_or(-r.face),
                look: r.place + DVec3::Y * 1.5,
                from: c.pos,
                stage: BuyStage::Coming { since: now },
            });
        }
    }

    /// On to the round's next stop, or home when its hours are over.
    fn next(&mut self, k: usize, hour: f64, now: f64) {
        let mut r = self.rounds[k].clone();
        if !r.stops.is_empty() {
            r.stops.remove(0);
        }
        let to = r.ware.rounds().get(r.window).map_or(0.0, |w| w.1);
        if r.stops.is_empty() || hour >= to {
            self.end(k, now);
            return;
        }
        r.stage = Stage::Going { since: now };
        self.aim(&mut r);
        self.rounds[k] = r;
    }

    /// Points the round at its next stop.
    fn aim(&self, r: &mut Round) {
        if let Some(s) = r.stops.first().and_then(|s| self.stop(*s)) {
            r.place = s.at;
            r.face = s.facing;
        }
    }

    fn end(&mut self, k: usize, now: f64) {
        let r = self.rounds.remove(k);
        self.left.push(r.who);
        if r.ware == Ware::Pies {
            self.triggers.push((r.who, "set_down_load"));
        }
        // Those still coming or waiting go back in.
        for b in self.buyers.iter_mut().filter(|b| b.of == r.who) {
            if !matches!(b.stage, BuyStage::Back { .. }) {
                b.stage = BuyStage::Back { since: now };
            }
        }
    }

    /// Those done (their poses put away).
    pub(crate) fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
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

/// Off with the hawkers' and the buyers' poses.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    poses(
        anim,
        &[
            ("carry_water", false),
            ("carry_load", false),
            ("carry_crate", false),
            ("carry", false),
        ],
    );
}

/// A hawker on its round, or one come out to buy from it.
pub(crate) fn hawker_want(
    h: &Hawkers,
    a: &Around,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    if let Some(r) = h.of(a.me) {
        let milk = r.ware == Ware::Milk;
        poses(
            anim,
            &[
                ("carry_water", milk && !r.crying()),
                ("carry_load", !milk),
                ("carry_crate", !milk),
            ],
        );
        return Some(Want {
            activity: Activity::Hawk,
            at: Some(r.place),
            facing: r.crying().then_some(r.face.as_vec3()),
            look: r
                .crying()
                .then_some(r.place + r.face * 5.0 + DVec3::Y * 1.5),
            ..Default::default()
        });
    }
    let b = h.buyer(a.me)?;
    poses(anim, &[("carry", b.ware == Ware::Milk)]);
    Some(match b.stage {
        BuyStage::Back { .. } => Want {
            activity: Activity::Hawk,
            at: Some(b.from),
            ..Default::default()
        },
        _ => Want {
            activity: Activity::Hawk,
            at: Some(b.place),
            facing: Some(b.face.as_vec3()),
            look: Some(b.look),
            ..Default::default()
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(n: u32) -> Entity {
        Entity::from_raw_u32(n).unwrap()
    }

    fn stops() -> Vec<Stop> {
        (0..4)
            .map(|k| Stop {
                spot: e(1 + k),
                at: DVec3::new(k as f64 * 30.0, 0.0, 0.0),
                facing: DVec3::Z,
            })
            .collect()
    }

    /// Two households by each stop, 6 m off toward the doors.
    fn town() -> Vec<Customer> {
        (0..8u32)
            .map(|k| Customer {
                who: e(100 + k),
                pos: DVec3::new((k / 2) as f64 * 30.0 + (k % 2) as f64 * 4.0, 0.0, 6.0),
                house: format!("house{}", k),
                free: true,
                child: false,
            })
            .collect()
    }

    fn walk(h: &Hawkers, who: &mut [Hawker], folk: &mut [Customer]) {
        for w in who.iter_mut() {
            if let Some(r) = h.of(w.who) {
                w.pos = r.place;
            }
        }
        for c in folk.iter_mut() {
            if let Some(b) = h.buyer(c.who) {
                c.pos = match b.stage {
                    BuyStage::Back { .. } => b.from,
                    _ => b.place,
                };
            }
        }
    }

    #[test]
    fn roles_hawk_their_wares() {
        assert_eq!(Ware::of("milkmaid", "a"), Some(Ware::Milk));
        assert_eq!(Ware::of("Pieman", "a"), Some(Ware::Pies));
        assert!(Ware::of("hawker", "a").is_some());
        assert_eq!(Ware::of("baker", "a"), None);
        assert!(hawks("milkman") && !hawks("smith"));
    }

    #[test]
    fn the_milk_woman_cries_at_each_stop_and_the_households_come_out_to_buy() {
        let mut h = Hawkers {
            buy_in_100: Some(100),
            ..Default::default()
        };
        let mut who = vec![Hawker {
            who: e(50),
            pos: DVec3::new(-10.0, 0.0, 0.0),
            id: "npc.milk".into(),
            ware: Ware::Milk,
            calm: true,
        }];
        let mut folk = town();
        let mut ev = Vec::new();
        h.tend(&who, &folk, &stops(), 3, 5.5, true, true, 0.0, &mut ev);
        assert!(h.rounds.is_empty(), "not before its hours");
        h.tend(&who, &folk, &stops(), 3, 7.0, true, false, 0.1, &mut ev);
        assert!(h.rounds.is_empty(), "not in the rain");
        let mut now = 0.0;
        let mut order = Vec::new();
        let mut most_out = 0;
        for _ in 0..6000 {
            now += 0.1;
            h.tend(&who, &folk, &stops(), 3, 7.0, true, true, now, &mut ev);
            walk(&h, &mut who, &mut folk);
            if let Some(r) = h.of(e(50))
                && r.crying()
                && order.last() != r.stops.first()
            {
                order.push(r.stops[0]);
            }
            most_out = most_out.max(h.buyers.len());
        }
        assert_eq!(order, (1..5).map(e).collect::<Vec<_>>(), "nearest next");
        assert!(h.rounds.is_empty(), "the round done");
        assert_eq!(ev.iter().filter(|x| x.kind == "hawk").count(), 4);
        let bought: Vec<_> = ev.iter().filter(|x| x.kind == "buy").collect();
        assert_eq!(bought.len(), 8, "every household bought");
        assert!(
            bought
                .iter()
                .all(|b| b.target == Some(e(50)) && b.item == "milk")
        );
        assert_eq!(
            most_out, 2,
            "two at a time, from the two houses by each stop"
        );
        assert!(h.buyers.is_empty(), "all back in");
        assert!(h.said.iter().filter(|s| s.2 == BarkLine::MilkBelow).count() >= 8);
        // Once a round: no second round the same morning.
        for _ in 0..100 {
            now += 0.1;
            h.tend(&who, &folk, &stops(), 3, 7.5, true, true, now, &mut ev);
        }
        assert!(h.rounds.is_empty());
    }

    #[test]
    fn buyers_queue_and_are_served_one_at_a_time() {
        let mut h = Hawkers {
            buy_in_100: Some(100),
            ..Default::default()
        };
        let one = vec![Stop {
            spot: e(1),
            at: DVec3::ZERO,
            facing: DVec3::Z,
        }];
        let mut who = vec![Hawker {
            who: e(50),
            pos: DVec3::new(0.0, 0.0, -0.2),
            id: "npc.pies".into(),
            ware: Ware::Pies,
            calm: true,
        }];
        let mut folk: Vec<Customer> = (0..4u32)
            .map(|k| Customer {
                who: e(100 + k),
                pos: DVec3::new(k as f64 * 3.0 - 4.5, 0.0, 8.0),
                house: format!("h{k}"),
                free: true,
                child: false,
            })
            .collect();
        let mut ev = Vec::new();
        let mut now = 0.0;
        let mut served_at_once = 0;
        let mut places = Vec::new();
        for _ in 0..1200 {
            now += 0.1;
            h.tend(&who, &folk, &one, 2, 12.0, true, true, now, &mut ev);
            walk(&h, &mut who, &mut folk);
            served_at_once = served_at_once.max(
                h.buyers
                    .iter()
                    .filter(|b| matches!(b.stage, BuyStage::Served { .. }))
                    .count(),
            );
            for b in &h.buyers {
                if !places.iter().any(|p: &DVec3| p.distance(b.place) < 0.01) {
                    places.push(b.place);
                }
            }
        }
        assert_eq!(served_at_once, 1);
        assert_eq!(ev.iter().filter(|x| x.kind == "buy").count(), 4);
        // Nobody stands on anybody, all in front of the hawker.
        for (i, a) in places.iter().enumerate() {
            assert!(a.z > 0.8, "{a}");
            for b in &places[i + 1..] {
                assert!(flat(*a, *b) > 0.6, "{a} {b}");
            }
        }
        assert!(h.food().next().is_none(), "gone home");
    }

    #[test]
    fn only_households_in_earshot_and_at_leisure_come_out() {
        let mut h = Hawkers {
            buy_in_100: Some(100),
            ..Default::default()
        };
        let one = vec![Stop {
            spot: e(1),
            at: DVec3::ZERO,
            facing: DVec3::Z,
        }];
        let who = vec![Hawker {
            who: e(50),
            pos: DVec3::ZERO,
            id: "npc.pies".into(),
            ware: Ware::Pies,
            calm: true,
        }];
        let folk = vec![
            Customer {
                who: e(100),
                pos: DVec3::new(0.0, 0.0, 60.0),
                house: "far".into(),
                free: true,
                child: false,
            },
            Customer {
                who: e(101),
                pos: DVec3::new(0.0, 0.0, 5.0),
                house: "busy".into(),
                free: false,
                child: false,
            },
        ];
        let mut ev = Vec::new();
        h.tend(&who, &folk, &one, 2, 12.0, true, true, 0.0, &mut ev);
        h.tend(&who, &folk, &one, 2, 12.0, true, true, 0.1, &mut ev);
        assert!(h.of(e(50)).is_some_and(|r| r.crying()));
        assert!(h.buyers.is_empty());
        assert_eq!(h.food().count(), 1, "the dog smells the pies");
    }

    #[test]
    fn a_grown_one_comes_out_if_one_is_free_else_a_child_is_sent() {
        let one = vec![Stop {
            spot: e(1),
            at: DVec3::ZERO,
            facing: DVec3::Z,
        }];
        let who = vec![Hawker {
            who: e(50),
            pos: DVec3::ZERO,
            id: "npc.pies".into(),
            ware: Ware::Pies,
            calm: true,
        }];
        let kid = |n: u32, house: &str, child: bool, free: bool| Customer {
            who: e(n),
            pos: DVec3::new(0.0, 0.0, 4.0 + n as f64 * 0.1),
            house: house.into(),
            free,
            child,
        };
        let folk = vec![
            kid(100, "a", true, true),
            kid(101, "a", false, true),
            kid(102, "b", true, true),
            kid(103, "b", false, false),
        ];
        let mut h = Hawkers {
            buy_in_100: Some(100),
            ..Default::default()
        };
        let mut ev = Vec::new();
        h.tend(&who, &folk, &one, 2, 12.0, true, true, 0.0, &mut ev);
        h.tend(&who, &folk, &one, 2, 12.0, true, true, 0.1, &mut ev);
        let mut out: Vec<Entity> = h.buyers.iter().map(|b| b.who).collect();
        out.sort_by_key(|e| e.index_u32());
        assert_eq!(out, vec![e(101), e(102)]);
    }
}
