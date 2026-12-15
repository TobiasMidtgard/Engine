//! Crafts out of doors. On a fair working day the town's craftspeople take their work out
//! before the workshop door, where the light is good and the street can see it: the cooper
//! hoops a cask with the finished ones stacked by the wall, the tanner scrapes a hide over the
//! fleshing beam with more drying on a frame, the net maker mends a net hung between poles,
//! the potter throws at a wheel with pots drying on a plank, the spinner sits at the door with
//! distaff and spindle, the boatwright planes a hull on trestles, and the ropemaker walks
//! backward down the street from the wheel paying out the yarn, then comes back and coils the
//! rope. Passers-by stop to watch a while (children most of all), and say so; at the end of
//! the day, or when it rains, the work and what was made go back in.
//!
//! * **The crafts.** Anyone whose trade is one of the [`Craft`]s (group `craft.<name>`, from
//!   its role: [`Craft::of_role`]) and whose workshop has a way out to the street with room
//!   before it ([`Pitch`], on whichever side of the door has room, clear of a woodpile and of
//!   what stands at the door). One worker of a workshop goes out.
//! * **Out.** From its hour ([`OUT_H`]) on working days out of the rain while the worker is at
//!   work (and on most such days, [`OUT_IN_100`]): it carries its work out in [`SET_GOES`] goes
//!   (trigger `set_out`, [`SET_S`] apart; story word `craft_out`).
//! * **At work.** It works there facing the street (param by craft, [`Craft::action`]:
//!   `hammer`, `scrape`, `mend`, `throw_pot`, `spin`, `plane`, `saw`; the seated crafts with
//!   `sit`), and every [`MAKE_S`] one more piece is done and set by the wall (trigger
//!   `set_aside`, or `set_aside_left` when the wall's pieces are on its left; story word
//!   `craft_made`), up to [`Craft::most`]: the craft's param drops for [`SET_ASIDE_S`] and
//!   the piece shows by the wall at [`SET_DOWN_S`], as the hand puts it down. Away at its dinner, the work
//!   stays out and it comes back to it.
//! * **The ropewalk.** The ropemaker's yarn is fixed at the wheel by the door and it walks
//!   backward along the street paying it out ([`ROPE_WALK_MPS`], param `twist_rope`) as far as
//!   the street is clear ([`ROPE_LEN_M`]), then walks back and lays the rope up into a coil
//!   ([`LAY_UP_S`]).
//! * **Watchers.** One passing within [`WATCH_M`] in its free hours may stop ([`WATCH_IN_100`],
//!   a child [`CHILD_WATCH_IN_100`]) and watch the work a while ([`WATCH_S`]) at a little
//!   distance, and one in two says so ([`BarkLine::FineWork`]; the worker answers,
//!   [`BarkLine::ItllDo`]; story word `watch`).
//! * **In.** At its hour ([`IN_H`]), or at once when it rains, the worker carries it all back
//!   in (trigger `pack_in`; story word `craft_in`). Left out when the worker is gone, it is
//!   taken in unseen [`LATE_H`] after.
//!
//! The medieval craftsman worked in the street-front room of his house with its shutters open
//! to the light, and much work spilled out of doors: coopers trussing and hooping casks before
//! the shop, tanners' hides on frames, nets mended on poles along the shore, pots dried in the
//! sun before firing, women spinning with distaff and spindle at the door, and ropes made on
//! the ropewalk, a long straight lane down which the spinner walked backward from the wheel
//! (Salzman, *English Industries of the Middle Ages*, 1923; Swanson, *Medieval Artisans*, 1989;
//! the Luttrell Psalter and the Hausbuch der Mendelschen Zwölfbrüderstiftung for the
//! pictures). In games: the working craftsfolk of Kingdom Come: Deliverance's towns and the
//! street trades of the Assassin's Creed cities.

use std::collections::HashMap;

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::days::{Activity, Around, Want};

/// The work's place this far along the wall from the door's middle (m): clear of the doorstep
/// sack the town sets by a workshop door.
pub const PITCH_ALONG_M: f64 = 2.6;
/// The worker stands (or sits) this far out from the wall, the work before it (m).
pub const WORKER_OUT_M: f64 = 0.9;
pub const WORK_OUT_M: f64 = 1.65;
/// What is made stands along the wall from here (m along, m out).
pub const GOODS_ALONG_M: f64 = 3.4;
pub const GOODS_OUT_M: f64 = 0.45;
/// Watchers stand this far out (m), [`WATCH_SLOTS`] of them along it.
pub const WATCH_OUT_M: f64 = 3.1;
pub const WATCH_SLOTS: usize = 3;
/// Out between these hours (by room and day), in between these.
pub const OUT_H: [f64; 2] = [7.6, 8.5];
pub const IN_H: [f64; 2] = [16.4, 17.1];
/// On a fair working day, a workshop works out of doors on this many in a hundred.
pub const OUT_IN_100: u64 = 85;
/// Carried out (and in) in this many goes, this far apart (s).
pub const SET_GOES: u8 = 2;
pub const SET_S: f64 = 2.5;
/// Setting a finished piece aside by the wall takes this long (s), the craft's pose off.
pub const SET_ASIDE_S: f64 = 3.0;
/// The piece is down by the wall this far into setting it aside (s).
pub const SET_DOWN_S: f64 = 1.9;
/// One more piece done every so often (s).
pub const MAKE_S: [f64; 2] = [70.0, 140.0];
/// The ropewalk: the yarn's line this far out from the wall (m), the walk at most this long
/// (m) and at least this (else it works at a bench), paid out at this pace backward (m/s);
/// the rope laid up at the wheel for this long (s).
pub const ROPE_OUT_M: f64 = 1.6;
pub const ROPE_LEN_M: f64 = 16.0;
pub const ROPE_LEAST_M: f64 = 6.0;
pub const ROPE_WALK_MPS: f64 = 0.35;
pub const LAY_UP_S: f64 = 6.0;
/// Watchers.
pub const WATCH_M: f64 = 12.0;
pub const WATCH_IN_100: u64 = 22;
pub const CHILD_WATCH_IN_100: u64 = 60;
pub const WATCH_S: [f64; 2] = [8.0, 18.0];
pub const REMARK_IN_100: u64 = 50;
/// Close enough (m); given up going after (s).
pub const THERE_M: f64 = 0.6;
/// Within this of its place at work, it is held exactly on it (m).
pub const HOLD_M: f64 = 1.5;
pub const GOING_MOST_S: f64 = 60.0;
/// Left out with nobody to take it in, it goes in unseen this long after its hour (h).
pub const LATE_H: f64 = 1.5;

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn between(h: u64, [lo, hi]: [f64; 2]) -> f64 {
    lo + (hi - lo) * ((h >> 11) as f64 / (1u64 << 53) as f64)
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// A craft that can be worked before the door.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Craft {
    Cooper,
    Tanner,
    NetMaker,
    Ropemaker,
    Potter,
    Spinner,
    Boatwright,
    /// A carpenter, a joiner, any other at a bench.
    #[default]
    Joiner,
}

/// Every param a craft sets (cleared when it is let go).
const PARAMS: [&str; 9] = [
    "hammer",
    "scrape",
    "mend",
    "throw_pot",
    "spin",
    "plane",
    "saw",
    "sit",
    "twist_rope",
];

impl Craft {
    pub const ALL: [Craft; 8] = [
        Craft::Cooper,
        Craft::Tanner,
        Craft::NetMaker,
        Craft::Ropemaker,
        Craft::Potter,
        Craft::Spinner,
        Craft::Boatwright,
        Craft::Joiner,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Craft::Cooper => "cooper",
            Craft::Tanner => "tanner",
            Craft::NetMaker => "net_maker",
            Craft::Ropemaker => "ropemaker",
            Craft::Potter => "potter",
            Craft::Spinner => "spinner",
            Craft::Boatwright => "boatwright",
            Craft::Joiner => "joiner",
        }
    }

    pub fn from_name(s: &str) -> Option<Craft> {
        Craft::ALL.into_iter().find(|c| c.name() == s)
    }

    /// The craft a role works, if it is one worked out of doors.
    pub fn of_role(role: &str) -> Option<Craft> {
        let r = role.to_lowercase();
        let any = |w: &[&str]| w.iter().any(|x| r.contains(x));
        Some(if any(&["cooper", "hooper"]) {
            Craft::Cooper
        } else if any(&["tanner", "currier", "skinner"]) {
            Craft::Tanner
        } else if any(&["net maker", "netmaker", "net-maker", "netter"]) {
            Craft::NetMaker
        } else if any(&["ropemaker", "rope maker", "roper", "cordwainer of rope"]) {
            Craft::Ropemaker
        } else if any(&["potter"]) {
            Craft::Potter
        } else if any(&["spinner", "weaver", "spinster"]) {
            Craft::Spinner
        } else if any(&["boatwright", "shipwright", "boatbuilder", "boat builder"]) {
            Craft::Boatwright
        } else if any(&[
            "carpenter",
            "joiner",
            "wright",
            "turner",
            "bowyer",
            "fletcher",
        ]) {
            Craft::Joiner
        } else {
            return None;
        })
    }

    /// The work loop the animation module plays.
    pub fn action(self) -> &'static str {
        match self {
            Craft::Cooper => "hammer",
            Craft::Tanner => "scrape",
            Craft::NetMaker => "mend",
            Craft::Potter => "throw_pot",
            Craft::Spinner => "spin",
            Craft::Boatwright => "plane",
            Craft::Joiner | Craft::Ropemaker => "saw",
        }
    }

    /// Worked sitting (on a stool drawn under it).
    pub fn seated(self) -> bool {
        matches!(self, Craft::Potter | Craft::Spinner)
    }

    /// The most pieces set by the wall in a day.
    pub fn most(self) -> u8 {
        match self {
            Craft::Cooper => 5,
            Craft::Tanner => 4,
            Craft::NetMaker => 3,
            Craft::Ropemaker => 4,
            Craft::Potter => 8,
            Craft::Spinner => 6,
            Craft::Boatwright => 0,
            Craft::Joiner => 5,
        }
    }
}

/// The place before a workshop's door where its work is set out.
#[derive(Debug, Clone, PartialEq)]
pub struct Pitch {
    pub room: String,
    /// The door's ground point (out from the wall) and the way out.
    pub door: DVec3,
    pub out: DVec3,
    /// Which side of the door (+1 the door's right as one comes out).
    pub side: f64,
    pub craft: Craft,
    /// The ropewalk's clear length (m); 0 for the other crafts.
    pub walk: f64,
}

impl Pitch {
    /// On the ground, `along` the wall from the door's middle (toward the pitch's side) and
    /// `from_wall` out from it.
    pub fn at(door: DVec3, out: DVec3, side: f64, along: f64, from_wall: f64) -> DVec3 {
        crate::shops::Front::at(door, out, side, along, from_wall)
    }

    fn here(&self, along: f64, from_wall: f64) -> DVec3 {
        Self::at(self.door, self.out, self.side, along, from_wall)
    }

    /// The ropemaker's wheel post, by the door.
    pub fn wheel(&self) -> DVec3 {
        self.here(PITCH_ALONG_M - 0.6, ROPE_OUT_M - 0.35)
    }

    /// Back up the ropewalk toward the wheel (the way the ropemaker faces walking out).
    pub fn toward_wheel(&self) -> DVec3 {
        (self.work(0.0) - self.work(1.0))
            .with_y(0.0)
            .normalize_or_zero()
    }

    /// Where the worker stands or sits; on the ropewalk, `walked` out from the wheel.
    pub fn work(&self, walked: f64) -> DVec3 {
        if self.craft == Craft::Ropemaker && self.walk > 0.0 {
            return self.here(PITCH_ALONG_M + walked, ROPE_OUT_M);
        }
        let back = if self.craft.seated() { 0.15 } else { 0.0 };
        self.here(PITCH_ALONG_M, WORKER_OUT_M - back)
    }

    /// The trigger that sets a finished piece down by the wall: the pieces stand along the
    /// wall toward the pitch's side, on the worker's right when it faces the street on side
    /// +1; the ropemaker back at its wheel faces along the wall, its coils on its other hand.
    pub fn aside_trigger(&self) -> &'static str {
        let rope = self.craft == Craft::Ropemaker && self.walk > 0.0;
        if (self.side > 0.0) != rope {
            "set_aside"
        } else {
            "set_aside_left"
        }
    }

    /// The work before it (what it looks at).
    pub fn piece(&self) -> DVec3 {
        self.here(PITCH_ALONG_M, WORK_OUT_M) + DVec3::Y * 0.85
    }

    /// The `k`th watcher's place.
    pub fn watch(&self, k: usize) -> DVec3 {
        let along = PITCH_ALONG_M + (k as f64 - 1.0) * 0.9;
        let out = WATCH_OUT_M
            + if self.craft == Craft::Ropemaker {
                0.6
            } else {
                0.0
            };
        self.here(along, out)
    }

    /// The points that must be clear for a pitch on `side` (the worker's place, the work's,
    /// what is made, the watchers'); the ropewalk's are [`Pitch::walk_points`].
    pub fn needs(door: DVec3, out: DVec3, side: f64) -> [DVec3; 7] {
        let at = |a: f64, o: f64| Self::at(door, out, side, a, o);
        [
            at(PITCH_ALONG_M, WORKER_OUT_M),
            at(PITCH_ALONG_M, WORK_OUT_M),
            at(PITCH_ALONG_M - 0.9, WORK_OUT_M),
            at(PITCH_ALONG_M + 0.9, WORK_OUT_M),
            at(GOODS_ALONG_M, GOODS_OUT_M),
            at(GOODS_ALONG_M + 1.2, GOODS_OUT_M),
            at(PITCH_ALONG_M, WATCH_OUT_M),
        ]
    }

    /// The ropewalk's line, a meter apart, out to [`ROPE_LEN_M`].
    pub fn walk_points(door: DVec3, out: DVec3, side: f64) -> impl Iterator<Item = (f64, DVec3)> {
        (1..=ROPE_LEN_M as usize).map(move |d| {
            let d = d as f64;
            (d, Self::at(door, out, side, PITCH_ALONG_M + d, ROPE_OUT_M))
        })
    }
}

/// One who works a craft, this step (from the planner).
#[derive(Debug, Clone)]
pub struct Worker {
    pub who: Entity,
    pub id: String,
    /// Its workshop.
    pub room: String,
    pub craft: Craft,
    pub pos: DVec3,
    /// In its working hours at its workshop.
    pub at_work: bool,
    /// Not taken up by anything else.
    pub calm: bool,
}

/// One about the town who might stop and watch.
#[derive(Debug, Clone)]
pub struct Passer {
    pub who: Entity,
    pub id: String,
    pub pos: DVec3,
    /// Out of doors in its free hours.
    pub passing: bool,
    pub free: bool,
    pub child: bool,
}

/// A workshop's worker this step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stage {
    /// Indoors (not held).
    Inside,
    /// On its way out to the pitch.
    Going { since: f64 },
    /// Carrying the work out (since, goes carried).
    Setting { since: f64, goes: u8 },
    /// At work before the door.
    Working,
    /// Carrying it all back in (since, goes carried).
    Packing { since: f64, goes: u8 },
}

/// The ropewalk this step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Rope {
    /// Walking out backward paying the yarn out, since (it is [`ROPE_WALK_MPS`] times as far
    /// from the wheel as it has been walking).
    Out(f64),
    /// Walking back to the wheel.
    Back,
    /// Laying the rope up at the wheel, since.
    LayUp(f64),
}

/// A workshop working before its door.
#[derive(Debug, Clone, PartialEq)]
pub struct Work {
    pub room: String,
    pub worker: Entity,
    pub craft: Craft,
    /// The work set out before the door.
    pub laid: bool,
    /// Pieces done today, set by the wall.
    pub made: u8,
    pub stage: Stage,
    pub rope: Rope,
    /// When it last began setting a piece aside.
    pub aside: Option<f64>,
    next_make: f64,
    /// The day it last went out.
    went: Option<u64>,
}

/// One stopped to watch.
#[derive(Debug, Clone, PartialEq)]
pub struct Watcher {
    pub who: Entity,
    pub room: String,
    pub slot: usize,
    /// Arrived, and watches until; `None` on its way.
    pub until: Option<f64>,
    since: f64,
    remarks: bool,
}

/// The town's crafts out of doors.
#[derive(Resource, Debug, Default)]
pub struct Crafts {
    /// Nobody works out of doors.
    pub quiet: bool,
    /// Instead of [`OUT_IN_100`] and [`WATCH_IN_100`] (a child's too).
    pub out_in_100: Option<u64>,
    pub watch_in_100: Option<u64>,
    /// The workshops' pitches by room (`None`: no way out, or no room before the door).
    pub pitches: HashMap<String, Option<Pitch>>,
    pub works: Vec<Work>,
    pub watchers: Vec<Watcher>,
    pub said: Vec<(Entity, DVec3, BarkLine)>,
    pub triggers: Vec<(Entity, &'static str)>,
    left: Vec<Entity>,
    /// Stopped to watch today: (who, room).
    done: Vec<(String, String)>,
    day: u64,
    /// Drawn: each pitch's root and what it shows.
    drawn: HashMap<String, Option<(Entity, u64)>>,
    /// The time of the last step.
    now: f64,
}

impl Crafts {
    pub fn worker(&self, who: Entity) -> Option<&Work> {
        self.works
            .iter()
            .find(|w| w.worker == who && w.stage != Stage::Inside)
    }

    pub fn watcher(&self, who: Entity) -> Option<&Watcher> {
        self.watchers.iter().find(|w| w.who == who)
    }

    pub fn busy(&self, who: Entity) -> bool {
        self.worker(who).is_some() || self.watcher(who).is_some()
    }

    pub fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    /// The rooms whose pitches are not known yet.
    pub fn unknown<'a>(&'a self, rooms: &'a [String]) -> impl Iterator<Item = &'a str> + 'a {
        rooms
            .iter()
            .filter(|r| !self.pitches.contains_key(r.as_str()))
            .map(String::as_str)
    }

    pub fn out_hour(room: &str, day: u64) -> f64 {
        between(mix((room, day, "craft out")), OUT_H)
    }

    pub fn in_hour(room: &str, day: u64) -> f64 {
        between(mix((room, day, "craft in")), IN_H)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn tend(
        &mut self,
        workers: &[Worker],
        folk: &[Passer],
        day: u64,
        hour: f64,
        working_day: bool,
        fair: bool,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        if self.day != day {
            self.day = day;
            self.done.clear();
        }
        self.now = now;
        let said =
            |kind: &str, who: Entity, target: Option<Entity>, item: &str, place: &str| StoryEvent {
                kind: kind.into(),
                actor: Some(who),
                target,
                item: item.into(),
                place: place.into(),
                ..Default::default()
            };
        // One work to each workshop with a pitch: its first worker.
        for w in workers {
            let Some(Some(p)) = self.pitches.get(&w.room) else {
                continue;
            };
            if !self.works.iter().any(|x| x.room == w.room) {
                self.works.push(Work {
                    room: w.room.clone(),
                    worker: w.who,
                    craft: p.craft,
                    laid: false,
                    made: 0,
                    stage: Stage::Inside,
                    rope: Rope::LayUp(f64::NEG_INFINITY),
                    aside: None,
                    next_make: 0.0,
                    went: None,
                });
            }
        }
        let worker_of = |who: Entity| workers.iter().find(|w| w.who == who);
        let out_odds = self.out_in_100.unwrap_or(OUT_IN_100);
        for k in 0..self.works.len() {
            let room = self.works[k].room.clone();
            let Some(Some(p)) = self.pitches.get(&room).cloned() else {
                continue;
            };
            let w = &mut self.works[k];
            let me = worker_of(w.worker);
            let (out_h, in_h) = (Self::out_hour(&room, day), Self::in_hour(&room, day));
            let today = mix((&room, day, "craft today")) % 100 < out_odds;
            let hours = hour >= out_h && hour < in_h;
            let wanted = !self.quiet && fair && working_day && today && hours;
            let ready = me.is_some_and(|m| m.at_work && m.calm);
            let here = me.is_some_and(|m| flat(m.pos, p.work(0.0)) < THERE_M + 0.6);
            match w.stage {
                Stage::Inside => {
                    if ready && wanted && (w.laid || w.went != Some(day)) {
                        w.stage = Stage::Going { since: now };
                    } else if w.laid && ready && !wanted {
                        // Its hour, or the rain: out to take it in.
                        w.stage = Stage::Going { since: now };
                    } else if w.laid
                        && !wanted
                        && (hour >= in_h + LATE_H
                            || hour < out_h
                            || !fair && me.is_none_or(|m| !m.at_work))
                    {
                        // Nobody came: taken in unseen.
                        w.laid = false;
                        w.made = 0;
                        events.push(said("craft_in", w.worker, None, p.craft.name(), &room));
                    }
                }
                Stage::Going { since } => {
                    if !ready {
                        w.stage = Stage::Inside;
                        self.left.push(w.worker);
                    } else if here {
                        w.stage = if w.laid && !wanted {
                            Stage::Packing {
                                since: now,
                                goes: 0,
                            }
                        } else if w.laid {
                            Stage::Working
                        } else {
                            Stage::Setting {
                                since: now,
                                goes: 0,
                            }
                        };
                    } else if now - since > GOING_MOST_S {
                        w.stage = Stage::Inside;
                        self.left.push(w.worker);
                    }
                }
                Stage::Setting { since, goes } => {
                    if !ready {
                        w.stage = Stage::Inside;
                        self.left.push(w.worker);
                    } else if now - since >= SET_S * f64::from(goes) {
                        if goes >= SET_GOES {
                            w.laid = true;
                            w.went = Some(day);
                            w.stage = Stage::Working;
                            w.rope = Rope::LayUp(now);
                            w.next_make = now + between(mix((&room, day, "first")), MAKE_S);
                            events.push(said("craft_out", w.worker, None, p.craft.name(), &room));
                        } else {
                            self.triggers.push((w.worker, "set_out"));
                            w.stage = Stage::Setting {
                                since,
                                goes: goes + 1,
                            };
                        }
                    }
                }
                Stage::Working => {
                    if !ready {
                        w.stage = Stage::Inside;
                        self.left.push(w.worker);
                        continue;
                    }
                    if !wanted {
                        w.stage = Stage::Packing {
                            since: now,
                            goes: 0,
                        };
                        continue;
                    }
                    let pos = me.map_or(p.work(0.0), |m| m.pos);
                    if p.craft == Craft::Ropemaker && p.walk > 0.0 {
                        // Out paying the yarn out, back, lay up; a coil each time.
                        w.rope = match w.rope {
                            Rope::LayUp(t) if now - t >= LAY_UP_S => Rope::Out(now),
                            Rope::Out(t) if ROPE_WALK_MPS * (now - t) >= p.walk => Rope::Back,
                            Rope::Back if flat(pos, p.work(0.0)) < THERE_M + 0.3 => {
                                if w.made < p.craft.most() {
                                    w.made += 1;
                                    w.aside = Some(now);
                                    self.triggers.push((w.worker, p.aside_trigger()));
                                    events.push(said(
                                        "craft_made",
                                        w.worker,
                                        None,
                                        p.craft.name(),
                                        &room,
                                    ));
                                }
                                Rope::LayUp(now)
                            }
                            r => r,
                        };
                    } else if now >= w.next_make {
                        w.next_make = now + between(mix((&room, day, w.made, "make")), MAKE_S);
                        if w.made < p.craft.most() {
                            w.made += 1;
                            w.aside = Some(now);
                            self.triggers.push((w.worker, p.aside_trigger()));
                            events.push(said("craft_made", w.worker, None, p.craft.name(), &room));
                        }
                    }
                }
                Stage::Packing { since, goes } => {
                    if !ready && me.is_none() {
                        w.stage = Stage::Inside;
                        self.left.push(w.worker);
                    } else if now - since >= SET_S * f64::from(goes) {
                        if goes >= SET_GOES {
                            w.laid = false;
                            w.made = 0;
                            w.stage = Stage::Inside;
                            self.left.push(w.worker);
                            events.push(said("craft_in", w.worker, None, p.craft.name(), &room));
                        } else {
                            self.triggers.push((w.worker, "pack_in"));
                            w.stage = Stage::Packing {
                                since,
                                goes: goes + 1,
                            };
                        }
                    }
                }
            }
        }
        // Watchers: those passing stop at a working pitch.
        let working: Vec<(String, Pitch, Entity)> = self
            .works
            .iter()
            .filter(|w| w.laid && w.stage == Stage::Working)
            .filter_map(|w| {
                Some((
                    w.room.clone(),
                    self.pitches.get(&w.room)?.clone()?,
                    w.worker,
                ))
            })
            .collect();
        let odds = self.watch_in_100;
        for (room, p, worker) in &working {
            let used =
                |v: &Vec<Watcher>, k: usize| v.iter().any(|x| &x.room == room && x.slot == k);
            for f in folk {
                if !f.passing
                    || !f.free
                    || f.who == *worker
                    || flat(f.pos, p.piece()) > WATCH_M
                    || self.busy(f.who)
                {
                    continue;
                }
                let key = (f.id.clone(), room.clone());
                if self.done.contains(&key) {
                    continue;
                }
                self.done.push(key);
                let chance = odds.unwrap_or(if f.child {
                    CHILD_WATCH_IN_100
                } else {
                    WATCH_IN_100
                });
                if mix((&f.id, room, day, "watch")) % 100 >= chance {
                    continue;
                }
                let Some(slot) = (0..WATCH_SLOTS).find(|&k| !used(&self.watchers, k)) else {
                    continue;
                };
                self.watchers.push(Watcher {
                    who: f.who,
                    room: room.clone(),
                    slot,
                    until: None,
                    since: now,
                    remarks: mix((&f.id, room, day, "says")) % 100 < REMARK_IN_100,
                });
                events.push(said("watch", f.who, Some(*worker), p.craft.name(), room));
            }
        }
        let mut gone = Vec::new();
        for (k, v) in self.watchers.iter_mut().enumerate() {
            let Some((_, p, worker)) = working.iter().find(|x| x.0 == v.room) else {
                gone.push(k);
                continue;
            };
            let Some(f) = folk.iter().find(|f| f.who == v.who) else {
                gone.push(k);
                continue;
            };
            if !f.free {
                gone.push(k);
                continue;
            }
            match v.until {
                None => {
                    if flat(f.pos, p.watch(v.slot)) < THERE_M + 0.3 {
                        let stay = between(mix((&f.id, &v.room, day, "stay")), WATCH_S);
                        v.until = Some(now + stay);
                        if v.remarks {
                            self.said.push((v.who, f.pos, BarkLine::FineWork));
                            let at = worker_of(*worker).map_or(p.work(0.0), |m| m.pos);
                            self.said.push((*worker, at, BarkLine::ItllDo));
                        }
                    } else if now - v.since > GOING_MOST_S {
                        gone.push(k);
                    }
                }
                Some(t) if now >= t => gone.push(k),
                Some(_) => {}
            }
        }
        for k in gone.into_iter().rev() {
            let v = self.watchers.remove(k);
            self.left.push(v.who);
        }
    }

    /// Where `who` goes and how, if it is at a craft (working one, or watching).
    pub fn goal_of(&self, who: Entity) -> Option<Goal> {
        if let Some(w) = self.worker(who) {
            let p = self.pitches.get(&w.room)?.as_ref()?;
            let working = w.stage == Stage::Working;
            if p.craft == Craft::Ropemaker && p.walk > 0.0 && working {
                let wheel = p.wheel() + DVec3::Y * 1.0;
                return Some(match w.rope {
                    // Backward from the wheel, facing it, the yarn paying out.
                    Rope::Out(t) => Goal {
                        at: p.work(self.walked(t, p)),
                        face: Some(p.toward_wheel()),
                        look: Some(wheel),
                        params: ["twist_rope", ""],
                    },
                    Rope::Back => Goal {
                        at: p.work(0.0),
                        face: None,
                        look: None,
                        params: ["", ""],
                    },
                    Rope::LayUp(_) => Goal {
                        at: p.work(0.0),
                        face: Some(p.toward_wheel()),
                        look: Some(wheel),
                        params: ["twist_rope", ""],
                    },
                });
            }
            let sit = if p.craft.seated() { "sit" } else { "" };
            let setting = w.aside.is_some_and(|t| self.now - t < SET_ASIDE_S);
            let params = if working && setting {
                ["", sit]
            } else if working {
                [p.craft.action(), sit]
            } else {
                ["", ""]
            };
            return Some(Goal {
                at: p.work(0.0),
                face: Some(p.out),
                look: Some(p.piece()),
                params,
            });
        }
        let v = self.watcher(who)?;
        let p = self.pitches.get(&v.room)?.as_ref()?;
        let at = p.watch(v.slot);
        let work = self
            .works
            .iter()
            .find(|w| w.room == v.room)
            .map(|w| match w.rope {
                Rope::Out(t) if p.craft == Craft::Ropemaker => p.work(self.walked(t, p)),
                _ => p.work(0.0),
            })
            .unwrap_or_else(|| p.work(0.0));
        Some(Goal {
            at,
            face: Some((work - at).with_y(0.0).normalize_or_zero()),
            look: Some(work + DVec3::Y * 1.0),
            params: ["", ""],
        })
    }

    /// How far down the ropewalk one walking out since `t` is.
    fn walked(&self, t: f64, p: &Pitch) -> f64 {
        (ROPE_WALK_MPS * (self.now - t)).clamp(0.0, p.walk)
    }

    /// Held at its work (where, facing, stepping): on its place before the door (or the stool
    /// under it) once it is there, and on its way down the ropewalk backward from the wheel.
    pub fn held(&self, who: Entity, pos: DVec3) -> Option<(DVec3, DVec3, bool)> {
        let w = self.worker(who)?;
        let p = self.pitches.get(&w.room)?.as_ref()?;
        let rope = p.craft == Craft::Ropemaker && p.walk > 0.0;
        let near = flat(pos, p.work(0.0)) < HOLD_M;
        match (w.stage, w.rope) {
            (Stage::Working, Rope::Out(t)) if rope => {
                Some((p.work(self.walked(t, p)), p.toward_wheel(), true))
            }
            (Stage::Working, Rope::LayUp(_)) if rope && near => {
                Some((p.work(0.0), p.toward_wheel(), false))
            }
            (Stage::Working, _) if !rope && near => Some((p.work(0.0), p.out, false)),
            _ => None,
        }
    }

    /// The pieces by the wall to be seen: the one being set aside shows once the hand has put
    /// it down ([`SET_DOWN_S`]).
    pub fn shown(&self, w: &Work) -> u8 {
        if w.aside.is_some_and(|t| self.now - t < SET_DOWN_S) {
            w.made.saturating_sub(1)
        } else {
            w.made
        }
    }

    /// Draw each workshop's work set out before its door.
    pub(crate) fn show(&mut self, commands: &mut Commands) {
        let wanted: Vec<(String, Pitch, bool, u8, f64)> = self
            .works
            .iter()
            .filter_map(|w| {
                let p = self.pitches.get(&w.room)?.clone()?;
                let d = match w.rope {
                    Rope::Out(t) if w.stage == Stage::Working => {
                        (self.walked(t, &p) * 2.0).floor() / 2.0
                    }
                    _ => 0.0,
                };
                Some((w.room.clone(), p, w.laid && !self.quiet, self.shown(w), d))
            })
            .collect();
        for (room, p, laid, made, d) in wanted {
            let key = if laid {
                1 + u64::from(made) * 1000 + (d * 2.0) as u64
            } else {
                0
            };
            match self.drawn.get(&room) {
                Some(Some((_, k))) if *k == key => continue,
                Some(None) if key == 0 => continue,
                Some(Some((e, _))) => {
                    if let Ok(mut ec) = commands.get_entity(*e) {
                        ec.despawn();
                    }
                }
                _ => {}
            }
            let drawn = laid.then(|| (draw_pitch(commands, &p, made, d), key));
            self.drawn.insert(room, drawn);
        }
    }
}

/// Where one at a craft goes and how.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Goal {
    pub at: DVec3,
    pub face: Option<DVec3>,
    pub look: Option<DVec3>,
    /// The params it plays there (empty: none).
    pub params: [&'static str; 2],
}

/// The pitch's root (at the wall's foot below the work's middle, local +Z out of the wall,
/// local -X along toward the pitch's side times `side`) with the work and what was made.
fn draw_pitch(commands: &mut Commands, p: &Pitch, made: u8, walked: f64) -> Entity {
    let wood = StandardMaterial::hex(0x6b5036).with_roughness(0.85);
    let pale = StandardMaterial::hex(0x9c7f58).with_roughness(0.8);
    let dark = StandardMaterial::hex(0x2a2018).with_roughness(0.95);
    let iron = StandardMaterial::hex(0x3a3a3c).with_roughness(0.5);
    let hide = StandardMaterial::hex(0xb08a5c).with_roughness(0.9);
    let clay = StandardMaterial::hex(0xa8603c).with_roughness(0.9);
    let rope = StandardMaterial::hex(0xc8b088).with_roughness(0.95);
    let wool = StandardMaterial::hex(0xe6dcc4).with_roughness(1.0);
    let net = StandardMaterial::hex(0x3b4a40).with_roughness(1.0);
    let at = Pitch::at(p.door, p.out, p.side, PITCH_ALONG_M, 0.0);
    let yaw = p.out.x.atan2(p.out.z) as f32;
    let root = commands
        .spawn((
            Name::new("craft pitch"),
            Transform {
                translation: at,
                rotation: Quat::from_rotation_y(yaw),
                ..Default::default()
            },
        ))
        .id();
    // Local: along the wall (toward the pitch's side and past it), up, out from the wall.
    let s = p.side;
    let l = move |along: f64, up: f64, out: f64| DVec3::new(-s * along, up, out);
    let part = |commands: &mut Commands, shape: Shape, mat: &StandardMaterial, t: Transform| {
        commands.spawn((t, MeshRenderer::new(shape, *mat), ChildOf(root)));
    };
    let cuboid = |commands: &mut Commands, size: [f32; 3], mat: &StandardMaterial, c: DVec3| {
        part(
            commands,
            Shape::Cuboid { size },
            mat,
            Transform::from_translation(c),
        );
    };
    let w = WORK_OUT_M;
    let goods = GOODS_ALONG_M - PITCH_ALONG_M;
    // A point in the worker's own frame (m right, up, back; Animation's character frame,
    // -Z ahead) from its place before the door, where it faces out from the wall.
    let spot = WORKER_OUT_M - if p.craft.seated() { 0.15 } else { 0.0 };
    let body = |right: f64, up: f64, back: f64| DVec3::new(-right, up, spot - back);
    let stool = |commands: &mut Commands, c: DVec3| {
        part(
            commands,
            Shape::Cylinder {
                radius: 0.17,
                height: 0.04,
                segments: 16,
            },
            &wood,
            Transform::from_translation(c + DVec3::Y * 0.43),
        );
        for (dx, dz) in [(-0.1, -0.1), (0.1, -0.1), (0.0, 0.12)] {
            cuboid(
                commands,
                [0.035, 0.43, 0.035],
                &wood,
                c + DVec3::new(dx, 0.215, dz),
            );
        }
    };
    match p.craft {
        Craft::Cooper => {
            // The cask on end being hooped, its hoops dark; the finished ones by the wall.
            let cask = |commands: &mut Commands, c: DVec3, standing: bool| {
                let rot = if standing {
                    Quat::IDENTITY
                } else {
                    Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)
                };
                part(
                    commands,
                    Shape::Cylinder {
                        radius: 0.3,
                        height: 0.78,
                        segments: 16,
                    },
                    &pale,
                    Transform {
                        translation: c,
                        rotation: rot,
                        ..Default::default()
                    },
                );
                for y in [-0.27, 0.27] {
                    part(
                        commands,
                        Shape::Cylinder {
                            radius: 0.312,
                            height: 0.05,
                            segments: 16,
                        },
                        &iron,
                        Transform {
                            translation: c + rot.as_dquat() * DVec3::new(0.0, y, 0.0),
                            rotation: rot,
                            ..Default::default()
                        },
                    );
                }
            };
            cask(commands, l(0.0, 0.39, w), true);
            for i in 0..made {
                let (row, col) = (i / 3, i % 3);
                let c = l(
                    goods + 0.65 * f64::from(col) + 0.32 * f64::from(row),
                    0.3 + 0.56 * f64::from(row),
                    GOODS_OUT_M,
                );
                cask(commands, c, false);
            }
        }
        Craft::Tanner => {
            // The fleshing beam: a log sloping down away from the worker on two pairs of
            // legs, its top under Animation's hide line (`HIDE_AT`, 0.92 m up 0.44 m ahead to
            // 0.84 m 0.72 m ahead), a hide over it hanging down its sides.
            let (near, far): ((f64, f64), (f64, f64)) = ((0.44, 0.92), (0.72, 0.84));
            let slope = (near.1 - far.1) / (far.0 - near.0);
            let tilt = Quat::from_rotation_x(slope.atan() as f32);
            let up = tilt.as_dquat() * DVec3::Y;
            let top = |ahead: f64| near.1 - 0.03 - slope * (ahead - near.0);
            let on = |ahead: f64, below: f64| body(0.0, top(ahead), -ahead) - up * below;
            part(
                commands,
                Shape::Cuboid {
                    size: [0.22, 0.16, 1.5],
                },
                &wood,
                Transform {
                    translation: on(1.1, 0.08),
                    rotation: tilt,
                    ..Default::default()
                },
            );
            for ahead in [0.6, 1.7] {
                let tall = top(ahead) - 0.14;
                for right in [-0.12, 0.12] {
                    cuboid(
                        commands,
                        [0.06, tall as f32, 0.06],
                        &wood,
                        body(right, tall * 0.5, -ahead),
                    );
                }
            }
            part(
                commands,
                Shape::Cuboid {
                    size: [0.5, 0.03, 1.0],
                },
                &hide,
                Transform {
                    translation: on(0.95, -0.015),
                    rotation: tilt,
                    ..Default::default()
                },
            );
            for right in [-0.25, 0.25] {
                part(
                    commands,
                    Shape::Cuboid {
                        size: [0.02, 0.28, 0.9],
                    },
                    &hide,
                    Transform {
                        translation: on(0.95, 0.12) + DVec3::new(-right, 0.0, 0.0),
                        rotation: tilt,
                        ..Default::default()
                    },
                );
            }
            // The drying frame against the wall, a hide for each done.
            let fx = goods + 0.7;
            for a in [-0.75, 0.75] {
                cuboid(
                    commands,
                    [0.06, 1.9, 0.06],
                    &wood,
                    l(fx + a, 0.95, GOODS_OUT_M),
                );
            }
            cuboid(commands, [1.6, 0.06, 0.06], &wood, l(fx, 1.85, GOODS_OUT_M));
            for i in 0..made {
                cuboid(
                    commands,
                    [0.34, 1.05, 0.02],
                    &hide,
                    l(fx - 0.55 + 0.37 * f64::from(i), 1.28, GOODS_OUT_M + 0.03),
                );
            }
        }
        Craft::NetMaker => {
            // Two poles, a net hung between them (a mesh of cords), its face where
            // Animation's needle works (`NET_AT`, 0.68 m ahead).
            let w = spot + 0.68;
            for a in [-0.95, 0.95] {
                cuboid(commands, [0.06, 2.0, 0.06], &wood, l(a, 1.0, w));
            }
            cuboid(commands, [1.95, 0.03, 0.03], &rope, l(0.0, 1.9, w));
            for i in 0..9 {
                let a = -0.8 + 0.2 * f64::from(i);
                cuboid(commands, [0.012, 1.5, 0.012], &net, l(a, 1.13, w));
            }
            for j in 0..8 {
                let y = 0.42 + 0.2 * f64::from(j);
                cuboid(commands, [1.62, 0.012, 0.012], &net, l(0.0, y, w));
            }
            // Mended nets folded in a heap by the wall.
            for i in 0..made {
                cuboid(
                    commands,
                    [0.7, 0.12, 0.5],
                    &net,
                    l(goods + 0.4, 0.06 + 0.12 * f64::from(i), GOODS_OUT_M),
                );
            }
        }
        Craft::Ropemaker => {
            // The wheel on its post by the door, the yarn from its hooks to the walker.
            let wheel = l(-0.6, 0.0, ROPE_OUT_M - 0.35);
            cuboid(commands, [0.12, 1.2, 0.12], &wood, wheel + DVec3::Y * 0.6);
            part(
                commands,
                Shape::Cylinder {
                    radius: 0.42,
                    height: 0.05,
                    segments: 16,
                },
                &wood,
                Transform {
                    translation: wheel + DVec3::new(0.0, 1.05, 0.12),
                    rotation: Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                    ..Default::default()
                },
            );
            if walked > 0.2 {
                let len = walked + 0.6;
                part(
                    commands,
                    Shape::Cuboid {
                        size: [len as f32, 0.018, 0.018],
                    },
                    &rope,
                    Transform::from_translation(l(-0.6 + len * 0.5, 1.02, ROPE_OUT_M)),
                );
            }
            // Coils of rope at the post's foot.
            for i in 0..made {
                part(
                    commands,
                    Shape::Torus {
                        radius: 0.26,
                        tube: 0.06,
                        segments: 16,
                    },
                    &rope,
                    Transform::from_translation(l(
                        -1.1 - 0.05 * f64::from(i),
                        0.06 + 0.12 * f64::from(i),
                        ROPE_OUT_M - 0.9,
                    )),
                );
            }
        }
        Craft::Potter => {
            // The kick wheel between the knees: Animation's pot (`POT_AT`, 0.6 m up 0.2 m
            // ahead, `POT_TALL` 0.2) on the wheel head under it, the shaft down to the
            // flywheel at the feet; the stool `SEAT_BACK` behind the place.
            let pot = body(0.0, 0.6, -0.2);
            let foot = body(0.0, 0.0, -0.2);
            part(
                commands,
                Shape::Cylinder {
                    radius: 0.24,
                    height: 0.06,
                    segments: 20,
                },
                &wood,
                Transform::from_translation(foot + DVec3::Y * 0.07),
            );
            part(
                commands,
                Shape::Cylinder {
                    radius: 0.025,
                    height: 0.4,
                    segments: 8,
                },
                &iron,
                Transform::from_translation(foot + DVec3::Y * 0.28),
            );
            part(
                commands,
                Shape::Cylinder {
                    radius: 0.17,
                    height: 0.04,
                    segments: 20,
                },
                &wood,
                Transform::from_translation(foot + DVec3::Y * 0.48),
            );
            part(
                commands,
                Shape::Cylinder {
                    radius: 0.09,
                    height: 0.2,
                    segments: 16,
                },
                &clay,
                Transform::from_translation(pot),
            );
            stool(commands, body(0.0, 0.0, 0.38));
            // The drying plank on trestles, the pots along it.
            cuboid(
                commands,
                [2.0, 0.05, 0.36],
                &wood,
                l(goods + 0.7, 0.62, GOODS_OUT_M),
            );
            for a in [-0.15, 1.55] {
                cuboid(
                    commands,
                    [0.06, 0.6, 0.3],
                    &wood,
                    l(goods + a, 0.3, GOODS_OUT_M),
                );
            }
            for i in 0..made {
                let r = if i % 2 == 0 { 0.11 } else { 0.08 };
                part(
                    commands,
                    Shape::Cylinder {
                        radius: r,
                        height: 0.24,
                        segments: 16,
                    },
                    &clay,
                    Transform::from_translation(l(
                        goods - 0.1 + 0.24 * f64::from(i),
                        0.77,
                        GOODS_OUT_M,
                    )),
                );
            }
        }
        Craft::Spinner => {
            // The stool at the door; the distaff stood at the left hand, its wool just above
            // where Animation's hand draws the fibre (`DISTAFF_AT`, 1.0 m up 0.2 m left);
            // skeins in a basket.
            stool(commands, body(0.0, 0.0, 0.38));
            cuboid(commands, [0.03, 1.1, 0.03], &wood, body(-0.22, 0.55, 0.1));
            part(
                commands,
                Shape::Sphere {
                    radius: 0.09,
                    segments: 12,
                },
                &wool,
                Transform::from_translation(body(-0.22, 1.1, 0.1)),
            );
            part(
                commands,
                Shape::Cylinder {
                    radius: 0.26,
                    height: 0.28,
                    segments: 16,
                },
                &wood,
                Transform::from_translation(l(0.85, 0.14, GOODS_OUT_M + 0.2)),
            );
            for i in 0..made {
                let a = f64::from(i) * 1.1;
                part(
                    commands,
                    Shape::Sphere {
                        radius: 0.08,
                        segments: 10,
                    },
                    &wool,
                    Transform::from_translation(l(
                        0.85 + 0.12 * a.cos(),
                        0.3 + 0.03 * f64::from(i / 3),
                        GOODS_OUT_M + 0.2 + 0.12 * a.sin(),
                    )),
                );
            }
        }
        Craft::Boatwright => {
            // A small boat's hull upturned on trestles along the wall, its near top edge
            // where Animation's plane runs (`HULL_AT`, 0.88 m up about 0.48 m ahead).
            let w = spot + 0.48 + 0.45;
            for a in [-0.9, 0.9] {
                cuboid(commands, [0.08, 0.58, 0.6], &wood, l(a, 0.29, w));
            }
            cuboid(commands, [3.0, 0.3, 0.9], &pale, l(0.0, 0.73, w));
            cuboid(commands, [2.4, 0.12, 0.5], &pale, l(0.0, 0.94, w));
            cuboid(commands, [3.1, 0.06, 0.06], &dark, l(0.0, 1.03, w));
        }
        Craft::Joiner => {
            // Trestles and a plank being sawn; the boards done stacked by the wall.
            for a in [-0.7, 0.7] {
                cuboid(commands, [0.08, 0.6, 0.55], &wood, l(a, 0.3, w));
            }
            cuboid(commands, [1.9, 0.06, 0.3], &pale, l(0.1, 0.63, w));
            for i in 0..made {
                cuboid(
                    commands,
                    [1.6, 0.04, 0.26],
                    &pale,
                    l(goods + 0.6, 0.02 + 0.045 * f64::from(i), GOODS_OUT_M),
                );
            }
        }
    }
    root
}

fn poses(anim: Option<&mut AnimationParams>, on: &[&str]) {
    if let Some(an) = anim {
        for n in PARAMS {
            let v = if on.contains(&n) { 1.0 } else { 0.0 };
            if an.values.get(n).copied().unwrap_or(0.0) != v {
                an.set(n, v);
            }
        }
    }
}

/// Off with the craft's poses.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    poses(anim, &[]);
}

/// What one at a craft wants this step.
pub(crate) fn craft_want(
    c: &Crafts,
    a: &Around,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let g = c.goal_of(a.me)?;
    let there = flat(a.pos, g.at) < THERE_M + 0.3;
    let on: Vec<&str> = g
        .params
        .iter()
        .copied()
        .filter(|n| !n.is_empty() && (there || *n == "twist_rope"))
        .collect();
    poses(anim, &on);
    Some(Want {
        activity: Activity::Craft,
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

    fn pitch(craft: Craft) -> Pitch {
        Pitch {
            room: "town.shop".into(),
            door: DVec3::new(0.0, 0.0, 1.2),
            out: DVec3::Z,
            side: 1.0,
            craft,
            walk: if craft == Craft::Ropemaker { 10.0 } else { 0.0 },
        }
    }

    #[test]
    fn the_work_stands_beside_the_door_and_the_watchers_further_out() {
        let p = pitch(Craft::Cooper);
        let w = p.work(0.0);
        assert!(w.x.abs() > 1.5, "beside the door, not before it: {w}");
        assert!((w.z - WORKER_OUT_M).abs() < 1e-9, "{w}");
        assert!(
            p.piece().z > w.z,
            "the work before it, out toward the street"
        );
        assert!(
            p.watch(1).z > p.piece().z + 1.0,
            "watchers out beyond the work"
        );
        let r = pitch(Craft::Ropemaker);
        assert!(
            flat(r.work(8.0), r.work(0.0)) > 7.9,
            "the ropewalk runs along the street"
        );
        assert_eq!(Craft::of_role("cooper"), Some(Craft::Cooper));
        assert_eq!(Craft::of_role("net maker"), Some(Craft::NetMaker));
        assert_eq!(Craft::of_role("ropemaker"), Some(Craft::Ropemaker));
        assert_eq!(Craft::of_role("innkeeper"), None);
        for c in Craft::ALL {
            assert_eq!(Craft::from_name(c.name()), Some(c));
        }
    }

    fn day(craft: Craft, steps: &mut dyn FnMut(&mut Crafts, &mut Worker, f64, f64)) -> Crafts {
        let mut c = Crafts {
            out_in_100: Some(100),
            ..Default::default()
        };
        c.pitches.insert("town.shop".into(), Some(pitch(craft)));
        let mut worker = Worker {
            who: e(1),
            id: "npc.ada".into(),
            room: "town.shop".into(),
            craft,
            pos: DVec3::new(0.0, 0.0, -2.0),
            at_work: true,
            calm: true,
        };
        let out_h = Crafts::out_hour("town.shop", 1);
        let in_h = Crafts::in_hour("town.shop", 1);
        let dt = 1.0 / 30.0;
        let mut now = 0.0;
        // From before its hour to past its hour in, an hour in 600 s.
        let mut hour = out_h - 0.05;
        while hour < in_h + 0.1 {
            steps(&mut c, &mut worker, hour, now);
            now += dt;
            hour += dt / 600.0
                * if hour > out_h + 0.5 && hour < in_h - 0.2 {
                    40.0
                } else {
                    1.0
                };
        }
        c
    }

    #[test]
    fn the_cooper_sets_out_hoops_casks_by_the_wall_and_takes_it_in_at_evening() {
        let mut ev = Vec::new();
        let (mut out, mut most, mut went_in) = (false, 0u8, false);
        let c = day(Craft::Cooper, &mut |c, w, hour, now| {
            c.tend(
                std::slice::from_ref(w),
                &[],
                1,
                hour,
                true,
                true,
                now,
                &mut ev,
            );
            // It walks to where it is sent.
            if let Some(g) = c.goal_of(w.who) {
                let d = g.at - w.pos;
                let step = 1.4 / 30.0;
                w.pos += if d.length() > step {
                    d.normalize() * step
                } else {
                    d
                };
            }
            let k = &c.works[0];
            out |= k.laid;
            most = most.max(k.made);
            went_in |= out && !k.laid;
        });
        assert!(out, "the work set out");
        assert!(most >= 2, "casks hooped: {most}");
        assert!(went_in, "taken in at evening");
        assert!(!c.busy(e(1)), "back to its day");
        let kinds: Vec<&str> = ev.iter().map(|e| e.kind.as_str()).collect();
        for k in ["craft_out", "craft_made", "craft_in"] {
            assert!(kinds.contains(&k), "{k}: {kinds:?}");
        }
    }

    #[test]
    fn a_piece_is_set_aside_with_the_craft_pose_off_and_shows_when_put_down() {
        let mut ev = Vec::new();
        let mut seen: Vec<(f64, [&str; 2], u8)> = Vec::new();
        let mut trig = Vec::new();
        day(Craft::Potter, &mut |c, w, hour, now| {
            c.tend(
                std::slice::from_ref(w),
                &[],
                1,
                hour,
                true,
                true,
                now,
                &mut ev,
            );
            trig.extend(c.triggers.drain(..).map(|(_, t)| t));
            if let Some(g) = c.goal_of(w.who) {
                w.pos = g.at;
            }
            // Follow the second piece from the moment it is begun to be set aside.
            let k = c.works[0].clone();
            if let (Some(t), Some(g), 2) = (k.aside, c.goal_of(w.who), k.made)
                && now - t < SET_ASIDE_S + 0.5
            {
                seen.push((now - t, g.params, c.shown(&k)));
            }
        });
        assert!(
            seen.iter().any(|s| s.0 > SET_ASIDE_S),
            "the potter set a second piece aside"
        );
        assert!(
            trig.contains(&"set_out") && trig.contains(&"pack_in"),
            "{trig:?}"
        );
        assert!(
            trig.contains(&"set_aside"),
            "on side +1 the pieces are on its right"
        );
        assert!(!trig.iter().any(|t| *t == "lay_out" || *t == "take_in"));
        let made = 2;
        for (since, params, shown) in &seen {
            if *since < SET_ASIDE_S - 0.05 {
                assert_eq!(*params, ["", "sit"], "pose off, still seated at {since}");
            } else if *since > SET_ASIDE_S + 0.05 {
                assert_eq!(
                    *params,
                    ["throw_pot", "sit"],
                    "back at the wheel at {since}"
                );
            }
            if *since < SET_DOWN_S - 0.05 {
                assert_eq!(*shown, made - 1, "not yet down at {since}");
            } else if *since > SET_DOWN_S + 0.05 {
                assert_eq!(*shown, made, "down by the wall at {since}");
            }
        }
        let mut left = pitch(Craft::Potter);
        left.side = -1.0;
        assert_eq!(left.aside_trigger(), "set_aside_left");
        let rope = pitch(Craft::Ropemaker);
        assert_eq!(
            rope.aside_trigger(),
            "set_aside_left",
            "coils on the wall side"
        );
    }

    #[test]
    fn the_ropemaker_walks_out_backward_from_the_wheel_and_coils_the_rope() {
        let mut ev = Vec::new();
        let (mut furthest, mut faced_wheel) = (0.0f64, false);
        let c = day(Craft::Ropemaker, &mut |c, w, hour, now| {
            c.tend(
                std::slice::from_ref(w),
                &[],
                1,
                hour,
                true,
                true,
                now,
                &mut ev,
            );
            if let Some(g) = c.goal_of(w.who) {
                if let (Rope::Out(_), Some(f)) = (c.works[0].rope, g.face) {
                    let p = pitch(Craft::Ropemaker);
                    furthest = furthest.max(flat(w.pos, p.work(0.0)));
                    let away = (g.at - p.work(0.0)).normalize_or_zero();
                    faced_wheel |= f.dot(away) < -0.9;
                }
                let d = g.at - w.pos;
                let step = 1.4 / 30.0;
                w.pos += if d.length() > step {
                    d.normalize() * step
                } else {
                    d
                };
            }
        });
        assert!(furthest > 8.0, "down the ropewalk: {furthest:.1}");
        assert!(faced_wheel, "walking backward, facing the wheel");
        let coils = ev.iter().filter(|e| e.kind == "craft_made").count();
        assert!(coils >= 2, "ropes coiled: {coils}");
        assert!(!c.works[0].laid);
    }

    #[test]
    fn a_child_passing_stops_to_watch_and_goes_on() {
        let mut c = Crafts {
            out_in_100: Some(100),
            watch_in_100: Some(100),
            ..Default::default()
        };
        let p = pitch(Craft::NetMaker);
        c.pitches.insert("town.shop".into(), Some(p.clone()));
        let w = Worker {
            who: e(1),
            id: "npc.ada".into(),
            room: "town.shop".into(),
            craft: Craft::NetMaker,
            pos: p.work(0.0),
            at_work: true,
            calm: true,
        };
        let mut kid = Passer {
            who: e(2),
            id: "npc.tom".into(),
            pos: p.watch(1) + DVec3::X * 4.0,
            passing: true,
            free: true,
            child: true,
        };
        let mut ev = Vec::new();
        let hour = Crafts::out_hour("town.shop", 1) + 0.5;
        let (mut watched, mut now) = (false, 0.0);
        for _ in 0..(30 * 60) {
            c.tend(
                std::slice::from_ref(&w),
                std::slice::from_ref(&kid),
                1,
                hour,
                true,
                true,
                now,
                &mut ev,
            );
            if let Some(g) = c.goal_of(kid.who) {
                let d = g.at - kid.pos;
                let step = 1.4 / 30.0;
                kid.pos += if d.length() > step {
                    d.normalize() * step
                } else {
                    d
                };
                watched |= c.watcher(kid.who).is_some_and(|v| v.until.is_some());
            }
            now += 1.0 / 30.0;
        }
        assert!(watched, "stopped to watch");
        assert!(c.watcher(kid.who).is_none(), "and went on");
        assert!(ev.iter().any(|e| e.kind == "watch"));
    }
}
