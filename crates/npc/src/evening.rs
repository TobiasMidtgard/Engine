//! Fine evenings out of doors: those at home after supper bring a stool out and sit by the
//! door, a neighbour comes over with theirs to sit and talk, the children play in the street
//! before the houses, and before their bedtime they are called in from the door.
//!
//! * **Sitting out.** On a dry, mild evening most households ([`OUT_IN_100`], each at its own time
//!   in [`OUT_H`]) send whoever is at home with nothing to do (their day's free hours at
//!   home: the one who keeps house, the old) out to sit by the door: a stool set down against
//!   the wall on the side away from the woodpile ([`SEAT_SIDE_M`], action `sit`, the stool
//!   drawn while they sit). A house with its own bench by the door ([`crate::street`]) sits
//!   on that instead, side by side (no stool), and brings stools out only for more than it
//!   seats. They sit until their free hours end or [`IN_H`], or the rain.
//! * **Over the way.** One sitting out with a neighbour out too within [`VISIT_M`], neither
//!   visited today, may take its stool over (param `carry_stool`) and sit beside them: they
//!   talk by turns ([`TURN_S`], param `talk_gesture`; the others look at whoever talks), the
//!   news first ([`BarkLine::Gossip`]), and it goes home again after [`VISIT_S`].
//! * **Out to play.** The children of the house, free before bed, go out into the street
//!   before their door ([`PLAY_OUT_M`]); those near each other play ([`crate::play`]).
//! * **Called in.** At its hour ([`CALL_H`], before the children's bed) someone of the house
//!   comes to the door (one sitting out gets up) and calls them in ([`BarkLine::CallIn`],
//!   trigger `call_out`, again every [`CALL_AGAIN_S`]): each child leaves its game and runs
//!   home to the door, and when they are in, the caller sits back down or goes in. With
//!   nobody grown at home they come in by themselves at the hour.
//!
//! In the long evenings of the old town street life went on out of doors after the day's work:
//! the women sat on stools and benches at their doors with their spinning or mending and their
//! neighbours (the "gossips" of the doorstep), the old sat in the last of the sun, and the
//! children played in the street until they were called in at dusk (Iona and Peter Opie,
//! *Children's Games in Street and Playground*, 1969, on games played "till the lamps were
//! lit" and children "called in"; Bruegel's and the Dutch painters' street scenes of women
//! sitting out at their doors). In the games: Kingdom Come: Deliverance's villagers sitting on
//! the benches by their houses in the evening.

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::chores::Yard;
use crate::days::{Activity, Around, Want};

/// Households sit out from an hour in this span (a hash of the house and the day), most of
/// them on a fine evening ...
pub const OUT_H: [f64; 2] = [18.55, 19.1];
pub const OUT_IN_100: u64 = 70;
/// ... and go in by this hour (give or take a quarter of an hour).
pub const IN_H: f64 = 20.7;
/// The seats: against the wall on the side of the door away from the woodpile, this far from
/// the door's middle and this far apart (m); the stool's seat this high (m).
pub const SEAT_SIDE_M: f64 = 1.15;
pub const SEAT_APART_M: f64 = 0.8;
pub const SEAT_OUT_M: f64 = -0.45;
pub const STOOL_H: f64 = 0.45;
/// It sits this long after the stool is set down (s): the carry eased off first.
pub const SIT_AFTER_S: f64 = 0.35;
/// The stool's middle this far behind where the sitter stands to sit (m): the animation's
/// seat (`SEAT_HEIGHT`, `SEAT_BACK`).
pub const STOOL_BACK_M: f64 = 0.38;
/// Of those whose evening is at the inn, this many stay at home on a fine evening (each
/// evening its own) and sit out with the rest.
pub const STAY_IN_100: u64 = 45;
/// A neighbour this near may come over (m), and stays this long (s, between).
pub const VISIT_M: f64 = 16.0;
pub const VISIT_S: [f64; 2] = [150.0, 300.0];
pub const VISIT_IN_100: u64 = 60;
/// Talking by turns: a turn this long (s, between).
pub const TURN_S: [f64; 2] = [3.0, 6.5];
/// Children play this far out before their door (m).
pub const PLAY_OUT_M: f64 = 3.0;
/// The children are called in at an hour in this span (before their bed at 20) ...
pub const CALL_H: [f64; 2] = [19.5, 19.8];
/// ... called again this often (s), and the caller gives up after this (s).
pub const CALL_AGAIN_S: f64 = 7.0;
pub const CALL_MOST_S: f64 = 50.0;
/// At its place within this (m), or gives up getting there after this (s).
pub const THERE_M: f64 = 0.6;
pub const GOING_MOST_S: f64 = 45.0;
/// Out of a game, a child waits where it is this long (s) before going back before its door.
pub const WAIT_S: f64 = 20.0;
/// A called child is home this near the door (m).
pub const HOME_M: f64 = 1.0;

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn between(h: u64, [lo, hi]: [f64; 2]) -> f64 {
    lo + (hi - lo) * (h % 10_000) as f64 / 10_000.0
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// A resident as the evening sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Homefolk {
    pub who: Entity,
    pub pos: DVec3,
    pub home: String,
    pub child: bool,
    /// In its day's free hours at home (not asleep, not eating, not at work), and not caught
    /// up in anything else.
    pub idle: bool,
    /// Not alarmed, frightened, mourning or the like.
    pub calm: bool,
    /// A child in a game ([`crate::play`]).
    pub playing: bool,
}

/// One sitting out.
#[derive(Debug, Clone, PartialEq)]
pub struct Sitter {
    pub who: Entity,
    pub home: String,
    /// The house it sits at (its own, or a neighbour's it visits), its seat there and the way
    /// it faces.
    pub at: String,
    pub seat: DVec3,
    pub face: DVec3,
    /// Sat down (since when).
    pub sat: Option<f64>,
    pub since: f64,
    /// Visiting until then.
    pub visit_until: Option<f64>,
    /// Gone to the door to call the children in.
    pub calling: bool,
    /// Its seat is on the house's bench (no stool).
    pub bench: bool,
}

/// A child out to play before its door.
#[derive(Debug, Clone, PartialEq)]
pub struct Player {
    pub who: Entity,
    pub home: String,
    /// Where it plays, and its door.
    pub out: DVec3,
    pub door: DVec3,
    /// Called in (when).
    pub called: Option<f64>,
    /// Last in a game (when): out of one, it waits where the game left it a while, for the
    /// next.
    pub played: f64,
}

/// One at the door calling the children in.
#[derive(Debug, Clone, PartialEq)]
pub struct Caller {
    pub who: Entity,
    pub home: String,
    /// Where it stands to call: just outside its door.
    pub door: DVec3,
    pub since: f64,
    /// At the door, calling (since when; the last call).
    pub at_door: Option<f64>,
    pub last: f64,
}

/// Where one out goes and what it does there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Goal {
    pub at: DVec3,
    pub look: Option<DVec3>,
    pub face: Option<DVec3>,
    pub run: bool,
    pub action: &'static str,
}

/// The town's evenings.
#[derive(Resource, Debug, Default, Clone)]
pub struct Evenings {
    /// No evenings out (a test or a scene that needs the street left alone).
    pub quiet: bool,
    /// Every household out every fine evening (`Some(100)`), none (`Some(0)`); `None`: by
    /// [`OUT_IN_100`].
    pub in_100: Option<u64>,
    /// Neighbours go over to each other always (`Some(100)`), never (`Some(0)`); `None`: by
    /// [`VISIT_IN_100`].
    pub visits_in_100: Option<u64>,
    /// Of those bound for the inn, all stay home (`Some(100)`), none (`Some(0)`); `None`: by
    /// [`STAY_IN_100`].
    pub stay_in_100: Option<u64>,
    pub sitters: Vec<Sitter>,
    pub players: Vec<Player>,
    pub callers: Vec<Caller>,
    /// Today: (home, what) done ("visit", "call").
    done: Vec<(String, &'static str)>,
    /// Today: those who have been out to sit (once an evening).
    sat_out: Vec<Entity>,
    /// Today: the children called in and home (in for the night: no more games).
    came_in: Vec<Entity>,
    day: u64,
    /// Talk at each house with two or more sat: (house, who talks, until).
    turns: Vec<(String, Entity, f64, u8)>,
    pub said: Vec<(Entity, DVec3, BarkLine)>,
    pub triggers: Vec<(Entity, &'static str)>,
    left: Vec<Entity>,
    stools: Vec<(Entity, Entity)>,
    /// Each household's bench seats ([`crate::street::Street::bench_seats`]) and the street's
    /// version they are from.
    pub benches: std::collections::HashMap<String, Vec<(DVec3, DVec3)>>,
    pub benches_from: u64,
    /// Where those out are, as of the last step, and its time.
    at: std::collections::HashMap<Entity, DVec3>,
    now: f64,
}

impl Evenings {
    pub fn sitter(&self, who: Entity) -> Option<&Sitter> {
        self.sitters.iter().find(|s| s.who == who)
    }

    pub fn player(&self, who: Entity) -> Option<&Player> {
        self.players.iter().find(|p| p.who == who)
    }

    pub fn caller(&self, who: Entity) -> Option<&Caller> {
        self.callers.iter().find(|c| c.who == who)
    }

    /// Is `who` out for the evening (sitting, playing before the door, calling)?
    pub fn busy(&self, who: Entity) -> bool {
        self.sitter(who).is_some() || self.player(who).is_some() || self.caller(who).is_some()
    }

    /// Is `who` held by the evening, so not free to play: sitting or calling, or a child
    /// called in.
    pub fn holds(&self, who: Entity) -> bool {
        self.sitter(who).is_some()
            || self.caller(who).is_some()
            || self.player(who).is_some_and(|p| p.called.is_some())
            || self.came_in.contains(&who)
    }

    fn pos_of(&self, who: Entity) -> Option<DVec3> {
        self.at.get(&who).copied()
    }

    /// Who talks at `house` now.
    pub fn talker(&self, house: &str) -> Option<Entity> {
        self.turns.iter().find(|t| t.0 == house).map(|t| t.1)
    }

    /// The talking hands of who talks at `house` now (a gesture of [`crate::chat::hands`]).
    pub fn gesture(&self, house: &str) -> u8 {
        self.turns.iter().find(|t| t.0 == house).map_or(0, |t| t.3)
    }

    /// Those let go this step (back to their day): calm their poses.
    pub fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    /// The hour `home` sits out on `day`, if it does.
    pub fn out_hour(&self, home: &str, day: u64) -> Option<f64> {
        let odds = self.in_100.unwrap_or(OUT_IN_100);
        (mix((home, day, "evening")) % 100 < odds)
            .then(|| between(mix((home, day, "evening", "hour")), OUT_H))
    }

    /// Does the resident `id`, whose evening is at the inn, stay at home on `day` instead?
    pub fn stays_home(&self, id: &str, day: u64) -> bool {
        !self.quiet && mix((id, day, "stay")) % 100 < self.stay_in_100.unwrap_or(STAY_IN_100)
    }

    /// The hour `home` calls its children in on `day`.
    pub fn call_hour(home: &str, day: u64) -> f64 {
        between(mix((home, day, "call")), CALL_H)
    }

    /// The `k`th seat by `yard`'s door, and the way it faces.
    pub fn seat(yard: &Yard, k: usize) -> (DVec3, DVec3) {
        let side = -yard.pile.unwrap_or(-1.0);
        let right = DVec3::new(-yard.out.z, 0.0, yard.out.x);
        let along = SEAT_SIDE_M + SEAT_APART_M * k as f64;
        // Sat against the wall, turned a little toward the door and the street.
        let face = (yard.out * 0.9 - right * (side * 0.35)).normalize();
        (
            yard.door + yard.out * SEAT_OUT_M + right * (side * along),
            face,
        )
    }

    /// The `k`th place to sit out at `home`: on its bench while there is room on it (then
    /// `true`), else a stool by the door (on the bench's other side when it has one).
    pub fn place(
        benches: &std::collections::HashMap<String, Vec<(DVec3, DVec3)>>,
        home: &str,
        yard: &Yard,
        k: usize,
    ) -> (DVec3, DVec3, bool) {
        match benches.get(home) {
            Some(seats) if k < seats.len() => (seats[k].0, seats[k].1, true),
            Some(seats) => {
                let other = Yard {
                    pile: Some(-yard.pile.unwrap_or(-1.0)),
                    ..*yard
                };
                let (at, face) = Self::seat(&other, k - seats.len());
                (at, face, false)
            }
            None => {
                let (at, face) = Self::seat(yard, k);
                (at, face, false)
            }
        }
    }

    /// Held on its seat on a bench once near it (where, facing).
    pub fn held(&self, who: Entity, pos: DVec3) -> Option<(DVec3, DVec3)> {
        let s = self.sitter(who)?;
        (s.bench && !s.calling && flat(pos, s.seat) < 1.5).then_some((s.seat, s.face))
    }

    /// One step. `yards` the households' ways out ([`crate::chores::Chores::yards`]).
    #[allow(clippy::too_many_arguments)]
    pub fn tend(
        &mut self,
        folk: &[Homefolk],
        yards: &std::collections::HashMap<String, Option<Yard>>,
        day: u64,
        hour: f64,
        fair: bool,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        if day != self.day {
            self.day = day;
            self.done.clear();
            self.sat_out.clear();
            self.came_in.clear();
        }
        self.at = folk.iter().map(|f| (f.who, f.pos)).collect();
        let find = |who: Entity| folk.iter().find(|f| f.who == who);
        let yard_of = |home: &str| yards.get(home).copied().flatten();
        let said = |kind: &str, who: Entity, target: Option<Entity>, item: &str| StoryEvent {
            kind: kind.into(),
            actor: Some(who),
            target,
            item: item.into(),
            ..Default::default()
        };
        let evening = fair && !self.quiet && (OUT_H[0]..IN_H + 0.3).contains(&hour);
        // Callers: to the door, calling until the children are in.
        let mut gone_callers = Vec::new();
        for (k, c) in self.callers.iter_mut().enumerate() {
            let Some(f) = find(c.who) else {
                gone_callers.push(k);
                continue;
            };
            let door = c.door;
            let kids_out = self.players.iter().filter(|p| p.home == c.home).count();
            match c.at_door {
                None if flat(f.pos, door) <= THERE_M => {
                    c.at_door = Some(now);
                    c.last = now;
                    self.said.push((c.who, f.pos, BarkLine::CallIn));
                    self.triggers.push((c.who, "call_out"));
                    events.push(said("call_in", c.who, None, &c.home));
                    for p in self.players.iter_mut().filter(|p| p.home == c.home) {
                        p.called.get_or_insert(now);
                    }
                }
                None if now - c.since > GOING_MOST_S || !f.calm => gone_callers.push(k),
                None => {}
                Some(at) => {
                    if kids_out == 0 || now - at > CALL_MOST_S || !f.calm {
                        gone_callers.push(k);
                    } else if now - c.last >= CALL_AGAIN_S {
                        c.last = now;
                        self.said.push((c.who, f.pos, BarkLine::CallIn));
                        self.triggers.push((c.who, "call_out"));
                    }
                }
            }
        }
        for &k in gone_callers.iter().rev() {
            let c = self.callers.remove(k);
            // A sitter goes back to its stool; anyone else back to its day.
            if let Some(s) = self.sitters.iter_mut().find(|s| s.who == c.who) {
                s.calling = false;
            } else {
                self.left.push(c.who);
            }
            // Children left out when the caller gives up come in by themselves.
            for p in self.players.iter_mut().filter(|p| p.home == c.home) {
                p.called.get_or_insert(now);
            }
        }
        // Children: out before the door; called, home to it.
        self.now = now;
        let mut gone = Vec::new();
        for (k, p) in self.players.iter_mut().enumerate() {
            let Some(f) = find(p.who) else {
                gone.push(k);
                continue;
            };
            if f.playing {
                p.played = now;
            }
            let home = p.called.is_some() && flat(f.pos, p.door) <= HOME_M;
            if !f.idle || !f.calm || !fair || home {
                gone.push(k);
            }
        }
        for &k in gone.iter().rev() {
            let p = self.players.remove(k);
            if p.called.is_some() && find(p.who).is_some_and(|f| flat(f.pos, p.door) <= HOME_M) {
                self.came_in.push(p.who);
                events.push(said("came_in", p.who, None, &p.home));
            }
            self.left.push(p.who);
        }
        // Sitters: sit, visit, go in.
        let mut gone = Vec::new();
        for (k, s) in self.sitters.iter_mut().enumerate() {
            let Some(f) = find(s.who) else {
                gone.push(k);
                continue;
            };
            let end = IN_H + (mix((&s.home, day, "in")) % 30) as f64 / 120.0 - 0.125;
            let visiting_over = s.visit_until.is_some_and(|t| now >= t);
            if !f.idle || !f.calm || !fair || hour >= end {
                gone.push(k);
                continue;
            }
            if visiting_over && let Some(y) = yard_of(&s.home) {
                // Home with the stool, and down again at its own door.
                let (seat, face, bench) = Self::place(&self.benches, &s.home, &y, 0);
                s.at = s.home.clone();
                s.seat = seat;
                s.face = face;
                s.bench = bench;
                s.sat = None;
                s.since = now;
                s.visit_until = None;
            }
            if s.calling {
                continue;
            }
            if s.sat.is_none() {
                if flat(f.pos, s.seat) <= THERE_M {
                    // Sat where it stopped (it turns there); on a bench, on its seat.
                    if !s.bench {
                        s.seat = f.pos;
                    }
                    s.sat = Some(now);
                } else if now - s.since > GOING_MOST_S {
                    gone.push(k);
                }
            }
        }
        for &k in gone.iter().rev() {
            let s = self.sitters.remove(k);
            self.left.push(s.who);
            self.callers.retain(|c| c.who != s.who);
        }
        // Talk by turns where two or more sit.
        let mut houses: Vec<String> = self
            .sitters
            .iter()
            .filter(|s| s.sat.is_some())
            .map(|s| s.at.clone())
            .collect();
        houses.sort();
        houses.dedup();
        self.turns.retain(|t| houses.contains(&t.0));
        for h in &houses {
            let sat: Vec<Entity> = self
                .sitters
                .iter()
                .filter(|s| &s.at == h && s.sat.is_some() && !s.calling)
                .map(|s| s.who)
                .collect();
            if sat.len() < 2 {
                self.turns.retain(|t| &t.0 != h);
                continue;
            }
            let due = self
                .turns
                .iter()
                .find(|t| &t.0 == h)
                .is_none_or(|t| now >= t.2 || !sat.contains(&t.1));
            if due {
                let n = mix((h, day, (now * 4.0) as u64));
                let last = self.turns.iter().find(|t| &t.0 == h).map(|t| t.1);
                let next = sat
                    .iter()
                    .copied()
                    .filter(|e| Some(*e) != last)
                    .nth((n % (sat.len() as u64 - 1).max(1)) as usize)
                    .unwrap_or(sat[0]);
                let until = now + between(n >> 16, TURN_S);
                self.turns.retain(|t| &t.0 != h);
                self.turns
                    .push((h.clone(), next, until, ((n >> 40) % 5) as u8));
            }
        }
        if !evening {
            if !fair || self.quiet {
                for s in self.sitters.drain(..) {
                    self.left.push(s.who);
                }
                for p in self.players.drain(..) {
                    self.left.push(p.who);
                }
                for c in self.callers.drain(..) {
                    self.left.push(c.who);
                }
            }
            return;
        }
        // Households coming out at their hour.
        let mut homes: Vec<&str> = folk
            .iter()
            .filter(|f| !f.home.is_empty())
            .map(|f| f.home.as_str())
            .collect();
        homes.sort();
        homes.dedup();
        for home in &homes {
            let Some(yard) = yard_of(home) else {
                continue;
            };
            let ours: Vec<&Homefolk> = folk
                .iter()
                .filter(|f| f.home == *home && f.idle && f.calm)
                .collect();
            // The children out before bed (each household, whether its grown ones sit out).
            let called = self.done.iter().any(|d| d.0 == *home && d.1 == "call");
            if !called {
                for (n, f) in ours.iter().filter(|f| f.child).enumerate() {
                    if self.busy(f.who) {
                        continue;
                    }
                    // Spread along before the door (by its place among the house's children).
                    let k = (mix((home, day, "play")) + n as u64 * 2) % 5;
                    let right = DVec3::new(-yard.out.z, 0.0, yard.out.x);
                    let out = yard.door + yard.out * PLAY_OUT_M + right * ((k as f64 - 2.0) * 0.8);
                    self.players.push(Player {
                        who: f.who,
                        home: home.to_string(),
                        out,
                        door: yard.door - yard.out * 0.2,
                        called: None,
                        played: f64::NEG_INFINITY,
                    });
                    events.push(said("out_to_play", f.who, None, home));
                }
            }
            // Sitting out: from the house's hour, whoever of it is free (two at most; one
            // free later, the old after their supper, comes out to join them).
            if let Some(h) = self.out_hour(home, day)
                && hour >= h
                && hour < IN_H - 0.25
            {
                for f in ours.iter().filter(|f| !f.child) {
                    let mine = self.sitters.iter().filter(|s| &s.home == home).count();
                    if mine >= 2 || self.busy(f.who) || self.sat_out.contains(&f.who) {
                        continue;
                    }
                    let k = self.sitters.iter().filter(|s| &s.at == home).count();
                    let (seat, face, bench) = Self::place(&self.benches, home, &yard, k);
                    self.sitters.push(Sitter {
                        who: f.who,
                        home: home.to_string(),
                        at: home.to_string(),
                        seat,
                        face,
                        sat: None,
                        since: now,
                        visit_until: None,
                        calling: false,
                        bench,
                    });
                    self.sat_out.push(f.who);
                    events.push(said("sit_out", f.who, None, home));
                }
            }
            // The children called in at the hour.
            let kids_out = self.players.iter().any(|p| &p.home == home);
            if !called && kids_out && hour >= Self::call_hour(home, day) {
                self.done.push((home.to_string(), "call"));
                let caller = self
                    .sitters
                    .iter()
                    .find(|s| &s.home == home)
                    .map(|s| s.who)
                    .or_else(|| {
                        ours.iter()
                            .find(|f| !f.child && !self.busy(f.who))
                            .map(|f| f.who)
                    });
                match caller {
                    Some(who) => {
                        if let Some(s) = self.sitters.iter_mut().find(|s| s.who == who) {
                            s.calling = true;
                        }
                        self.callers.push(Caller {
                            who,
                            home: home.to_string(),
                            // Out on the step, where the street sees it.
                            door: yard.door + yard.out * 0.4,
                            since: now,
                            at_door: None,
                            last: now,
                        });
                    }
                    None => {
                        for p in self.players.iter_mut().filter(|p| &p.home == home) {
                            p.called.get_or_insert(now);
                        }
                    }
                }
            }
        }
        // Over the way: one sat at home goes to sit with a neighbour sat at theirs.
        let sat_home: Vec<(usize, String, DVec3)> = self
            .sitters
            .iter()
            .enumerate()
            .filter(|(_, s)| s.sat.is_some() && s.at == s.home && !s.calling)
            .map(|(k, s)| (k, s.home.clone(), s.seat))
            .collect();
        for (k, home, seat) in &sat_home {
            if self.done.iter().any(|d| d.1 == "visit" && (&d.0 == home)) {
                continue;
            }
            if mix((home, day, "visit")) % 100 >= self.visits_in_100.unwrap_or(VISIT_IN_100) {
                continue;
            }
            // Its household has another at home to keep the door? Not needed: it goes.
            let host = sat_home
                .iter()
                .filter(|(_, h, s)| h != home && flat(*s, *seat) <= VISIT_M)
                .filter(|(_, h, _)| !self.done.iter().any(|d| d.1 == "visit" && &d.0 == h))
                .min_by(|a, b| flat(a.2, *seat).total_cmp(&flat(b.2, *seat)));
            let Some((_, host, _)) = host else {
                continue;
            };
            // The one from the later house goes over.
            if home < host {
                continue;
            }
            let Some(y) = yard_of(host) else {
                continue;
            };
            let taken = self.sitters.iter().filter(|s| &s.at == host).count();
            let (seat, face, bench) = Self::place(&self.benches, host, &y, taken);
            let s = &mut self.sitters[*k];
            s.at = host.clone();
            s.seat = seat;
            s.face = face;
            s.bench = bench;
            s.sat = None;
            s.since = now;
            s.visit_until = Some(now + between(mix((home, host, day)), VISIT_S));
            let who = s.who;
            self.done.push((home.clone(), "visit"));
            self.done.push((host.clone(), "visit"));
            events.push(said("visit", who, None, host));
            if let Some(f) = find(who) {
                self.said.push((who, f.pos, BarkLine::Gossip));
            }
        }
    }

    /// Where `who` goes, what it looks at, the way it faces, whether it runs, and its action.
    pub fn goal_of(&self, who: Entity) -> Option<Goal> {
        if let Some(c) = self.caller(who) {
            return self.caller_goal(c);
        }
        if let Some(s) = self.sitter(who) {
            let talker = self.talker(&s.at).filter(|t| *t != who);
            let look = talker
                .and_then(|t| self.pos_of(t))
                .map(|p| p + DVec3::Y * 1.1)
                .or(Some(s.seat + s.face * 6.0 + DVec3::Y * 1.0));
            let face = (s.sat.is_some()).then_some(s.face);
            return Some(Goal {
                at: s.seat,
                look,
                face,
                run: false,
                action: if s.sat.is_some() { "sit" } else { "" },
            });
        }
        let p = self.player(who)?;
        Some(Goal {
            at: match p.called {
                Some(_) => p.door,
                // Just out of a game: where it is, for the next.
                None if self.now - p.played < WAIT_S => self.pos_of(who).unwrap_or(p.out),
                None => p.out,
            },
            look: None,
            face: None,
            run: p.called.is_some(),
            action: "",
        })
    }

    fn caller_goal(&self, c: &Caller) -> Option<Goal> {
        // At its door, looking at where its children are.
        let kids: Vec<DVec3> = self
            .players
            .iter()
            .filter(|k| k.home == c.home)
            .filter_map(|k| self.pos_of(k.who))
            .collect();
        let mid =
            (!kids.is_empty()).then(|| kids.iter().copied().sum::<DVec3>() / kids.len() as f64);
        Some(Goal {
            at: c.door,
            look: mid.map(|m| m + DVec3::Y * 1.0),
            face: None,
            run: false,
            action: "",
        })
    }

    /// The stools under those sat.
    pub(crate) fn show(&mut self, commands: &mut Commands) {
        let wood = StandardMaterial::hex(0x6a4c30).with_roughness(0.8);
        let want: Vec<(Entity, DVec3, DVec3)> = self
            .sitters
            .iter()
            .filter(|s| s.sat.is_some() && !s.calling && !s.bench)
            .map(|s| (s.who, s.seat, s.face))
            .collect();
        self.stools.retain(|(who, e)| {
            let keep = want.iter().any(|w| w.0 == *who);
            if !keep && let Ok(mut ec) = commands.get_entity(*e) {
                ec.despawn();
            }
            keep
        });
        for (who, seat, face) in want {
            if self.stools.iter().any(|s| s.0 == who) {
                continue;
            }
            // Three legs and a round seat, under its hips (behind its feet).
            let at = seat - face * STOOL_BACK_M;
            let root = commands
                .spawn((
                    Name::new("stool"),
                    Transform::from_translation(at + DVec3::Y * (STOOL_H - 0.025)),
                    MeshRenderer::new(
                        Shape::Cylinder {
                            radius: 0.17,
                            height: 0.05,
                            segments: 14,
                        },
                        wood,
                    ),
                ))
                .id();
            for k in 0..3 {
                let a = k as f32 * std::f32::consts::TAU / 3.0;
                let (s, c) = a.sin_cos();
                commands.spawn((
                    Transform {
                        translation: DVec3::new(
                            f64::from(c) * 0.11,
                            -(STOOL_H - 0.05) * 0.5,
                            f64::from(s) * 0.11,
                        ),
                        rotation: Quat::from_rotation_arc(
                            Vec3::Y,
                            Vec3::new(-c * 0.18, 1.0, -s * 0.18).normalize(),
                        ),
                        ..Default::default()
                    },
                    MeshRenderer::new(
                        Shape::Cylinder {
                            radius: 0.022,
                            height: (STOOL_H - 0.04) as f32,
                            segments: 6,
                        },
                        wood,
                    ),
                    ChildOf(root),
                ));
            }
            self.stools.push((who, root));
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

/// Off with the evening's poses (the stool carried, the talking hands).
pub(crate) fn calm(mut anim: Option<&mut AnimationParams>) {
    poses(
        anim.as_deref_mut(),
        &[("carry_stool", false), ("sit", false)],
    );
    crate::chat::hands(anim, 0.0, 0);
}

/// What one out for the evening wants this step.
pub(crate) fn evening_want(
    e: &Evenings,
    a: &Around,
    mut anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    // (A child at a game is the game's: [`crate::play`] comes first.)
    let Goal {
        at,
        look,
        face,
        run,
        action,
    } = e.goal_of(a.me)?;
    let sitter = e.sitter(a.me);
    // The stool under its arm on the way to the seat (out of the house, over the way, home).
    let carrying = sitter.is_some_and(|s| s.sat.is_none() && !s.calling && !s.bench);
    // Sat on its stool (no spot: the pose is held here, as at the water's edge), a moment
    // after the stool is down from under its arm (the animation eases the carry out first).
    let sat =
        action == "sit" && sitter.is_none_or(|s| s.sat.is_none_or(|t| e.now - t >= SIT_AFTER_S));
    poses(
        anim.as_deref_mut(),
        &[("carry_stool", carrying), ("sit", sat)],
    );
    // Its hands while it talks.
    let talking = sitter.is_some_and(|s| s.sat.is_some() && !s.calling)
        && sitter.and_then(|s| e.talker(&s.at)) == Some(a.me);
    let kind = sitter.map_or(0, |s| e.gesture(&s.at));
    crate::chat::hands(anim, if talking { 0.8 } else { 0.0 }, kind);
    Some(Want {
        activity: Activity::Evening,
        at: Some(at),
        facing: face.map(|f| f.as_vec3()),
        look,
        run,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(n: u32) -> Entity {
        Entity::from_raw_u32(n).unwrap()
    }

    /// Two houses facing +Z, 9 m apart, their doors 1.2 m out, woodpiles on the right.
    fn yards() -> std::collections::HashMap<String, Option<Yard>> {
        ["a", "b"]
            .iter()
            .enumerate()
            .map(|(k, h)| {
                (
                    h.to_string(),
                    Some(Yard {
                        door: DVec3::new(k as f64 * 9.0, 0.0, 1.2),
                        out: DVec3::Z,
                        pile: Some(1.0),
                    }),
                )
            })
            .collect()
    }

    fn folk() -> Vec<Homefolk> {
        let one = |n: u32, home: &str, child: bool| Homefolk {
            who: e(n),
            pos: DVec3::new(if home == "a" { 0.0 } else { 9.0 }, 0.0, -2.0),
            home: home.into(),
            child,
            idle: true,
            calm: true,
            playing: false,
        };
        vec![
            one(1, "a", false),
            one(2, "a", true),
            one(3, "b", false),
            one(4, "b", true),
            one(5, "b", true),
        ]
    }

    /// Steps the evening from `from_h` to `to_h`, walking (running) those out to their
    /// places; the rest stay indoors. The children's bed is at 20.
    fn run(
        ev: &mut Evenings,
        folk: &mut [Homefolk],
        from_h: f64,
        to_h: f64,
        fair: impl Fn(f64) -> bool,
        events: &mut Vec<StoryEvent>,
        mut each: impl FnMut(&Evenings, &[Homefolk], f64),
    ) {
        let y = yards();
        let mut now = 0.0;
        loop {
            let hour = from_h + now / 3600.0;
            if hour >= to_h {
                break;
            }
            for f in folk.iter_mut() {
                f.idle = !(f.child && hour >= 20.0);
            }
            ev.tend(folk, &y, 3, hour, fair(hour), now, events);
            for f in folk.iter_mut() {
                match ev.goal_of(f.who) {
                    Some(g) => {
                        let d = (g.at - f.pos).with_y(0.0);
                        let v = if g.run { 3.5 } else { 1.3 };
                        f.pos += d.normalize_or_zero() * d.length().min(v * 0.25);
                    }
                    None => {
                        let k = if f.home == "a" { 0.0 } else { 9.0 };
                        f.pos = DVec3::new(k, 0.0, -2.0);
                    }
                }
            }
            each(ev, folk, hour);
            ev.triggers.clear();
            ev.said.clear();
            now += 0.25;
        }
    }

    #[test]
    fn a_fine_evening_the_street_sits_out_visits_and_calls_the_children_in() {
        let mut ev = Evenings {
            in_100: Some(100),
            visits_in_100: Some(100),
            ..Default::default()
        };
        let mut folk = folk();
        let mut events = Vec::new();
        let (mut sat, mut over, mut talkers) = (Vec::new(), 0, Vec::new());
        let mut kids_out = 0;
        let mut seats_ok = true;
        run(
            &mut ev,
            &mut folk,
            18.5,
            20.9,
            |_| true,
            &mut events,
            |ev, folk, _| {
                for s in &ev.sitters {
                    if s.sat.is_some() {
                        if !sat.contains(&s.who) {
                            sat.push(s.who);
                        }
                        // Against the wall, on the side away from the woodpile (the pile on
                        // the door's right as one comes out, -X; the seats +X).
                        let y = yards()[&s.at].unwrap();
                        let off = s.seat - y.door;
                        seats_ok &= off.z < 0.0 && off.x > 0.5;
                        if s.at != s.home {
                            over += 1;
                        }
                    }
                }
                if let Some(t) = ev.talker("a")
                    && !talkers.contains(&t)
                {
                    talkers.push(t);
                }
                kids_out = kids_out.max(
                    ev.players
                        .iter()
                        .filter(|p| {
                            folk.iter()
                                .find(|f| f.who == p.who)
                                .is_some_and(|f| flat(f.pos, p.out) < 0.5)
                        })
                        .count(),
                );
            },
        );
        assert_eq!(sat.len(), 2, "both houses sat out: {sat:?}");
        assert!(seats_ok, "seats by the wall, away from the pile");
        assert!(over > 400, "b went over to sit with a a while: {over}");
        assert_eq!(talkers.len(), 2, "they talked by turns: {talkers:?}");
        assert_eq!(kids_out, 3, "the children out before their doors");
        let told = |k: &str| events.iter().filter(|x| x.kind == k).count();
        assert_eq!(told("call_in"), 2, "each house called its children in");
        assert!(told("visit") >= 1);
        assert!(ev.players.is_empty() && ev.callers.is_empty());
        assert!(ev.sitters.is_empty(), "in by the end of the evening");
    }

    #[test]
    fn the_rain_sends_them_all_in_and_a_house_with_nobody_out_calls_nobody() {
        let mut ev = Evenings {
            in_100: Some(100),
            ..Default::default()
        };
        let mut folk = folk();
        let mut events = Vec::new();
        let mut out_then = 0;
        run(
            &mut ev,
            &mut folk,
            18.5,
            19.4,
            |h| h < 19.2,
            &mut events,
            |ev, _, h| {
                if (19.15..19.2).contains(&h) {
                    out_then = out_then.max(ev.sitters.len() + ev.players.len());
                }
                if h >= 19.21 {
                    assert!(!ev.busy(e(1)) && !ev.busy(e(2)), "in out of the rain");
                }
            },
        );
        assert!(out_then >= 4, "out before the rain: {out_then}");
        assert!(ev.sitters.is_empty() && ev.players.is_empty());
        let left = ev.let_go();
        assert!(
            (1..=5).all(|n| left.contains(&e(n))),
            "each let go to its day as it went in: {left:?}"
        );
    }
}
