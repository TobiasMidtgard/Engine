//! Church on the day of rest: the bell rings the town in, households take their pews
//! together, the priest leads the service from the altar (a hymn standing, prayers on their
//! knees, the sermon sat in the pews, a last hymn, the blessing), the rows file out from the
//! back, and the congregation stands about before the church door talking in knots until the
//! morning is over.
//!
//! * **The pews.** A church (a room [`crate::law::sanctuary`] names, with an altar spot) gets
//!   rows of benches facing the altar, an aisle down the middle, unless its chairs are already
//!   laid (then those are the seats). They are drawn by this module and stay.
//! * **The bell.** For [`BELL_H`] before the service it tolls (story word `church_bell`,
//!   place = the church, amount = the toll, every [`TOLL_S`]); the priest waits outside the
//!   door and greets those coming in ([`BarkLine::ComeIn`]).
//! * **The pews filled.** Those whose day has them at worship ([`Attendee::worship`]) take a
//!   seat, a household together: the free seat nearest one of theirs already sat, else the
//!   frontmost free one.
//! * **The service.** From [`LATE_H`] after the hour, timed on the game clock: [`HYMN_H`]
//!   standing, [`PRAYER_H`] knelt (`pray`), [`SERMON_H`] sat (`sit`) while the priest preaches
//!   with his hands (`talk_gesture`; [`BarkLine::Sermon`]), [`HYMN_H`] standing again,
//!   [`BLESSING_H`] for the blessing ([`BarkLine::GoInPeace`]). Story words `service` (amount
//!   = the step) as each begins.
//! * **Out.** Row by row from the back ([`ROW_OUT_H`] apart) they go out, the priest to the
//!   door; outside they stand in knots of a few households, one talking at a time
//!   ([`BarkLine::AfterChurch`]), until their worship is over.
//!
//! Story words: `church_bell`, `service` (place = the church), `sermon` (actor = the priest).

use std::collections::HashMap;

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::animation::AnimationParams;
use engine_world::{Indoors, StoryEvent};

use crate::bark::BarkLine;
use crate::days::{Activity, Around, Want};

/// The bell tolls this long before the service (game hours), a toll every this long
/// (seconds).
pub const BELL_H: f64 = 0.25;
pub const TOLL_S: f64 = 2.4;
/// The service starts this long after the hour, for the late (game hours).
pub const LATE_H: f64 = 0.1;
/// The steps (game hours).
pub const HYMN_H: f64 = 0.2;
pub const PRAYER_H: f64 = 0.15;
pub const SERMON_H: f64 = 0.45;
pub const BLESSING_H: f64 = 0.06;
/// The rows go out this far apart, the back row first (game hours).
pub const ROW_OUT_H: f64 = 0.02;
/// The first row this far back from the altar, the rows this far apart, seats this far
/// apart along a row, the aisle this wide (meters).
pub const FIRST_ROW_M: f64 = 2.4;
pub const ROW_M: f64 = 1.05;
pub const SEAT_M: f64 = 0.62;
pub const AISLE_M: f64 = 1.1;
/// At most this many rows, and seats a side.
pub const ROWS: usize = 9;
pub const SIDE_SEATS: usize = 5;
/// A pew's seat: its middle this far behind the place (the body's seat offset), this high
/// and deep (meters).
pub const SEAT_BACK_M: f64 = 0.38;
pub const SEAT_H_M: f64 = 0.45;
pub const SEAT_D_M: f64 = 0.36;
/// The altar table this far beyond the priest's place, toward the end wall (meters).
pub const ALTAR_AHEAD_M: f64 = 0.5;
/// Talking in a knot: a speaker for between these (seconds); the knots this far out from
/// the door.
pub const SPEAK_S: [f64; 2] = [3.5, 7.0];
pub const KNOT_OUT_M: f64 = 4.5;
/// The priest preaches a gesture for between these (seconds), a line every this long.
pub const GESTURE_S: [f64; 2] = [2.5, 4.5];
pub const PREACH_LINE_S: f64 = 11.0;

/// The anim parameters this module raises.
const PARAMS: [&str; 2] = ["sit", "pray"];

/// A church's altar as the town has it.
#[derive(Debug, Clone)]
pub struct Altar {
    pub room: String,
    pub at: DVec3,
    pub facing: Vec3,
    /// Chairs already laid in it (place, facing).
    pub chairs: Vec<(DVec3, Vec3)>,
    /// Its way out, as the town knows it: just outside the door, and the way out.
    pub door: Option<(DVec3, DVec3)>,
}

/// A resident as the service sees it.
#[derive(Debug, Clone)]
pub struct Attendee {
    pub who: Entity,
    pub pos: DVec3,
    pub home: String,
    pub priest: bool,
    /// Its worship today (from, to, game hours), when it is in it or the bell is ringing
    /// for it.
    pub worship: Option<(f64, f64)>,
    pub calm: bool,
}

/// Where the pews are and the way in.
#[derive(Debug, Clone)]
pub struct Church {
    pub room: String,
    pub altar: DVec3,
    /// Toward the altar, along the nave.
    pub ahead: DVec3,
    /// Before the door outside, and the way out.
    pub door: Option<(DVec3, DVec3)>,
    /// The seats (place, row), front first.
    pub seats: Vec<(DVec3, usize)>,
    /// Pews drawn: (middle of the seat, length).
    pub pews: Vec<(DVec3, f64)>,
    /// The seats are its own chairs.
    pub chairs: bool,
}

/// The steps of a service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Bell,
    Gathering,
    Hymn,
    Prayer,
    Sermon,
    LastHymn,
    Blessing,
    Out,
}

impl Step {
    fn number(self) -> f64 {
        self as u8 as f64
    }
}

/// A knot of the congregation outside.
#[derive(Debug, Clone)]
pub struct Knot {
    pub members: Vec<Entity>,
    pub centre: DVec3,
    pub speaker: usize,
    pub until: f64,
}

/// Today's service in one church.
#[derive(Debug, Clone)]
pub struct Run {
    pub church: usize,
    pub day: u64,
    pub start_h: f64,
    pub priest: Option<Entity>,
    /// Who sits where (seat index), and their households.
    pub seated: Vec<(Entity, usize, String)>,
    pub step: Step,
    pub tolls: u32,
    next_toll: f64,
    pub knots: Vec<Knot>,
    /// The priest's gesture and until when; the next sermon line.
    gesture: (u8, f64),
    next_line: f64,
    welcomed: Vec<Entity>,
}

/// The town's churches and their services.
#[derive(Resource, Debug, Default)]
pub struct Service {
    /// Keep no services.
    pub quiet: bool,
    pub churches: Vec<Church>,
    pub runs: Vec<Run>,
    /// The day each church last had its service.
    held: HashMap<String, u64>,
    /// Pews drawn: (church room, root).
    drawn: Vec<(String, Entity)>,
    pub(crate) said: Vec<(Entity, DVec3, BarkLine)>,
    pub(crate) triggers: Vec<(Entity, &'static str)>,
    left: Vec<Entity>,
    /// Where each one in it stands this step.
    at: HashMap<Entity, DVec3>,
    now: f64,
    hour: f64,
}

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn between(h: u64, r: [f64; 2]) -> f64 {
    r[0] + (h % 10_000) as f64 / 10_000.0 * (r[1] - r[0])
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// The pews of a church: rows either side of an aisle down the middle, facing the altar, in
/// the room and on open floor.
pub fn lay_out(
    altar: &Altar,
    indoors: &Indoors,
    mut open: impl FnMut(DVec3) -> bool,
) -> Option<Church> {
    let room = indoors.room(&altar.room)?;
    let b = room.boxes.first()?;
    let centre = room
        .to_local
        .inverse()
        .transform_point3(b.center.as_dvec3());
    let mut ahead = (altar.at - centre).with_y(0.0);
    if ahead.length() < 0.5 {
        ahead = -altar.facing.as_dvec3().with_y(0.0);
    }
    let ahead = ahead.normalize_or(DVec3::NEG_Z);
    let side = DVec3::new(-ahead.z, 0.0, ahead.x);
    // The way out: its door to the outside.
    // (A door to nowhere, else one to a room out of doors.)
    let other = |p: &engine_world::interior::PortalEntry| {
        if p.portal.front == altar.room {
            p.portal.back.clone()
        } else {
            p.portal.front.clone()
        }
    };
    let door = altar.door.map(|(d, out)| (d + out * 1.0, out)).or_else(|| {
        indoors
            .portals_of(&altar.room)
            .find(|p| other(p).is_empty())
            .or_else(|| {
                indoors
                    .portals_of(&altar.room)
                    .find(|p| indoors.room(&other(p)).is_none_or(|r| !r.indoor))
            })
            .map(|p| {
                let c = DVec3::new(p.center.x, altar.at.y, p.center.z);
                let out = (c - centre).with_y(0.0).normalize_or(-ahead);
                (c + out * 1.6, out)
            })
    });
    let inside = |p: DVec3| room.contains(p + DVec3::Y * 1.0);
    let mut church = Church {
        room: altar.room.clone(),
        altar: altar.at,
        ahead,
        door,
        seats: Vec::new(),
        pews: Vec::new(),
        chairs: false,
    };
    if altar.chairs.len() >= 4 {
        let mut c: Vec<(DVec3, Vec3)> = altar.chairs.clone();
        c.sort_by(|a, b| flat(a.0, altar.at).total_cmp(&flat(b.0, altar.at)));
        church.seats = c
            .iter()
            .map(|(p, _)| (*p, (flat(*p, altar.at) / ROW_M) as usize))
            .collect();
        church.chairs = true;
        return Some(church);
    }
    let door_in = door.map(|(d, out)| d - out * 2.6);
    for row in 0..ROWS {
        let back = altar.at - ahead * (FIRST_ROW_M + row as f64 * ROW_M);
        let mut any = false;
        for s in [-1.0, 1.0] {
            let mut run: Vec<DVec3> = Vec::new();
            for j in 0..SIDE_SEATS {
                let p = back + side * s * (AISLE_M * 0.5 + 0.3 + j as f64 * SEAT_M);
                let bench = p - ahead * SEAT_BACK_M;
                let ok = [
                    p,
                    bench - ahead * 0.35,
                    p + side * s * 0.35,
                    bench + side * s * 0.35,
                ]
                .into_iter()
                .all(&inside)
                    && open(p)
                    && door_in.is_none_or(|d| flat(p, d) > 1.3);
                if !ok {
                    break;
                }
                run.push(p);
            }
            if run.len() >= 2 {
                any = true;
                let mid = run.iter().sum::<DVec3>() / run.len() as f64 - ahead * SEAT_BACK_M;
                church.pews.push((mid, run.len() as f64 * SEAT_M + 0.12));
                // Aisle end first: they file in from the aisle.
                church.seats.extend(run.into_iter().map(|p| (p, row)));
            }
        }
        if !any && row > 1 {
            break;
        }
    }
    (church.seats.len() >= 4).then_some(church)
}

impl Service {
    pub fn busy(&self, who: Entity) -> bool {
        self.runs.iter().any(|r| {
            r.priest == Some(who)
                || r.seated.iter().any(|s| s.0 == who)
                || r.knots.iter().any(|k| k.members.contains(&who))
        })
    }

    pub(crate) fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    /// The churches known (their altars this step); a church whose altar moved is laid out
    /// again.
    pub(crate) fn know(
        &mut self,
        altars: &[Altar],
        indoors: &Indoors,
        mut open: impl FnMut(DVec3) -> bool,
    ) {
        for a in altars {
            let known = self
                .churches
                .iter()
                .position(|c| c.room == a.room && flat(c.altar, a.at) < 0.3);
            if known.is_some()
                || self
                    .runs
                    .iter()
                    .any(|r| self.churches[r.church].room == a.room)
            {
                continue;
            }
            self.churches.retain(|c| c.room != a.room);
            if let Some(c) = lay_out(a, indoors, &mut open) {
                self.churches.push(c);
            }
        }
    }

    /// One step: the bell, the pews filled, the service, out to the door.
    #[allow(clippy::too_many_arguments)]
    pub fn tend(
        &mut self,
        folk: &[Attendee],
        mut open: impl FnMut(DVec3) -> bool,
        rest_day: bool,
        day: u64,
        hour: f64,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        self.now = now;
        self.hour = hour;
        self.triggers.clear();
        self.at.clear();
        for f in folk {
            self.at.insert(f.who, f.pos);
        }
        if self.quiet {
            for r in std::mem::take(&mut self.runs) {
                self.release_all(&r);
            }
            return;
        }
        // A service due: the bell rings for those whose worship is about to begin.
        if rest_day {
            for (ci, c) in self.churches.iter().enumerate() {
                if self.held.get(&c.room) == Some(&day) || self.runs.iter().any(|r| r.church == ci)
                {
                    continue;
                }
                let start = folk
                    .iter()
                    .filter(|f| !f.priest && f.calm)
                    .filter_map(|f| f.worship.map(|w| w.0))
                    .fold(f64::INFINITY, f64::min);
                if !start.is_finite() || hour < start - BELL_H || hour > start + LATE_H + HYMN_H {
                    continue;
                }
                // The priest nearest the altar.
                let priest = folk
                    .iter()
                    .filter(|f| f.priest && f.calm)
                    .min_by(|a, b| flat(a.pos, c.altar).total_cmp(&flat(b.pos, c.altar)))
                    .map(|f| f.who);
                let Some(priest) = priest else { continue };
                self.held.insert(c.room.clone(), day);
                self.runs.push(Run {
                    church: ci,
                    day,
                    start_h: start,
                    priest: Some(priest),
                    seated: Vec::new(),
                    step: Step::Bell,
                    tolls: 0,
                    next_toll: now,
                    knots: Vec::new(),
                    gesture: (0, now),
                    next_line: now,
                    welcomed: Vec::new(),
                });
                events.push(StoryEvent {
                    kind: "service".into(),
                    actor: Some(priest),
                    place: c.room.clone(),
                    amount: Step::Bell.number(),
                    ..Default::default()
                });
                break;
            }
        }
        let mut runs = std::mem::take(&mut self.runs);
        runs.retain_mut(|r| self.step_run(r, folk, &mut open, day, hour, now, events));
        self.runs = runs;
    }

    fn release_all(&mut self, r: &Run) {
        self.left.extend(r.priest);
        self.left.extend(r.seated.iter().map(|s| s.0));
        for k in &r.knots {
            self.left.extend(k.members.iter().copied());
        }
    }

    /// The step a service is at by the clock.
    fn step_at(r: &Run, hour: f64) -> Step {
        let t = hour - r.start_h;
        let marks = [
            (0.0, Step::Gathering),
            (LATE_H, Step::Hymn),
            (LATE_H + HYMN_H, Step::Prayer),
            (LATE_H + HYMN_H + PRAYER_H, Step::Sermon),
            (LATE_H + HYMN_H + PRAYER_H + SERMON_H, Step::LastHymn),
            (LATE_H + 2.0 * HYMN_H + PRAYER_H + SERMON_H, Step::Blessing),
            (
                LATE_H + 2.0 * HYMN_H + PRAYER_H + SERMON_H + BLESSING_H,
                Step::Out,
            ),
        ];
        marks
            .iter()
            .rev()
            .find(|(m, _)| t >= *m)
            .map_or(Step::Bell, |m| m.1)
    }

    /// When `Out` began (game hour).
    fn out_h(r: &Run) -> f64 {
        r.start_h + LATE_H + 2.0 * HYMN_H + PRAYER_H + SERMON_H + BLESSING_H
    }

    #[allow(clippy::too_many_arguments)]
    fn step_run(
        &mut self,
        r: &mut Run,
        folk: &[Attendee],
        open: &mut impl FnMut(DVec3) -> bool,
        day: u64,
        hour: f64,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) -> bool {
        let c = self.churches[r.church].clone();
        let of = |who: Entity| folk.iter().find(|f| f.who == who);
        // The priest gone or troubled: the service is over.
        if day != r.day || r.priest.and_then(of).is_none_or(|p| !p.calm) {
            self.release_all(r);
            return false;
        }
        let step = Self::step_at(r, hour);
        if step != r.step {
            r.step = step;
            events.push(StoryEvent {
                kind: "service".into(),
                actor: r.priest,
                place: c.room.clone(),
                amount: step.number(),
                ..Default::default()
            });
            let priest = r.priest.unwrap();
            let line = match step {
                Step::Hymn => Some(BarkLine::LetUsSing),
                Step::Prayer => Some(BarkLine::LetUsPray),
                Step::Blessing => Some(BarkLine::GoInPeace),
                _ => None,
            };
            if let Some(l) = line {
                self.said.push((priest, c.altar, l));
            }
            if step == Step::Out {
                r.knots = knots(r, &c, open);
            }
        }
        // The bell.
        if step == Step::Bell && now >= r.next_toll {
            r.tolls += 1;
            r.next_toll = now + TOLL_S;
            events.push(StoryEvent {
                kind: "church_bell".into(),
                place: c.room.clone(),
                amount: r.tolls as f64,
                ..Default::default()
            });
        }
        // Those gone from it, or whose worship is over: away.
        let gone: Vec<Entity> = r
            .seated
            .iter()
            .map(|s| s.0)
            .chain(r.knots.iter().flat_map(|k| k.members.iter().copied()))
            .filter(|&e| {
                of(e).is_none_or(|f| {
                    !f.calm || f.worship.is_none_or(|w| hour >= w.1 || hour < w.0 - BELL_H)
                })
            })
            .collect();
        for e in &gone {
            r.seated.retain(|s| s.0 != *e);
            for k in &mut r.knots {
                if let Some(i) = k.members.iter().position(|m| m == e) {
                    k.members.remove(i);
                    if k.speaker >= k.members.len() {
                        k.speaker = 0;
                    }
                }
            }
            self.left.push(*e);
        }
        // A knot of one goes home.
        for k in &mut r.knots {
            if k.members.len() == 1 {
                self.left.push(k.members.pop().unwrap());
            }
        }
        r.knots.retain(|k| !k.members.is_empty());
        // The pews filled: newcomers until the blessing, a household together.
        if step != Step::Out && step != Step::Blessing {
            let mut come: Vec<&Attendee> = folk
                .iter()
                .filter(|f| {
                    !f.priest
                        && f.calm
                        && f.worship
                            .is_some_and(|w| hour >= w.0 - BELL_H && hour < w.1)
                        && !r.seated.iter().any(|s| s.0 == f.who)
                })
                .collect();
            come.sort_by(|a, b| a.home.cmp(&b.home));
            for f in come {
                if self
                    .runs
                    .iter()
                    .any(|o| o.seated.iter().any(|s| s.0 == f.who))
                {
                    continue;
                }
                let taken: Vec<usize> = r.seated.iter().map(|s| s.1).collect();
                let free = |i: &usize| !taken.contains(i);
                let kin: Vec<DVec3> = r
                    .seated
                    .iter()
                    .filter(|s| s.2 == f.home)
                    .map(|s| c.seats[s.1].0)
                    .collect();
                let seat = if kin.is_empty() {
                    // The frontmost row with room for a household beside the aisle.
                    (0..c.seats.len()).find(|i| free(i))
                } else {
                    (0..c.seats.len()).filter(free).min_by(|a, b| {
                        let d = |i: usize| {
                            kin.iter()
                                .map(|k| flat(*k, c.seats[i].0))
                                .fold(f64::INFINITY, f64::min)
                        };
                        d(*a).total_cmp(&d(*b))
                    })
                };
                let Some(seat) = seat else { break };
                r.seated.push((f.who, seat, f.home.clone()));
            }
        }
        // The priest at the door greets those coming in.
        if step == Step::Bell
            && let Some(p) = r.priest
            && let Some((d, _)) = c.door
            && self.at.get(&p).is_some_and(|q| flat(*q, d) < 1.5)
        {
            for s in &r.seated {
                if r.welcomed.contains(&s.0) {
                    continue;
                }
                if self.at.get(&s.0).is_some_and(|q| flat(*q, d) < 3.0) {
                    r.welcomed.push(s.0);
                    if r.welcomed.len() % 3 == 1 {
                        self.said.push((p, d, BarkLine::ComeIn));
                    }
                }
            }
        }
        // The sermon: the priest's hands, a line now and then.
        if step == Step::Sermon {
            if now >= r.gesture.1 {
                let h = mix((r.day, &c.room, (now * 4.0) as u64));
                let kinds = [0u8, 1, 2, 5, 0, 4];
                r.gesture = (
                    kinds[(h % kinds.len() as u64) as usize],
                    now + between(h >> 8, GESTURE_S),
                );
            }
            if now >= r.next_line {
                r.next_line = now + PREACH_LINE_S;
                self.said
                    .push((r.priest.unwrap(), c.altar, BarkLine::Sermon));
                events.push(StoryEvent {
                    kind: "sermon".into(),
                    actor: r.priest,
                    place: c.room.clone(),
                    ..Default::default()
                });
            }
        }
        // Outside: one talks at a time in each knot.
        if step == Step::Out {
            for (ki, k) in r.knots.iter_mut().enumerate() {
                if now >= k.until && !k.members.is_empty() {
                    let h = mix((r.day, ki, (now * 2.0) as u64));
                    let next = (k.speaker + 1 + (h % 2) as usize) % k.members.len();
                    k.speaker = next;
                    k.until = now + between(h >> 6, SPEAK_S);
                    if h % 3 == 0 {
                        let who = k.members[next];
                        let at = self.at.get(&who).copied().unwrap_or(k.centre);
                        self.said.push((who, at, BarkLine::AfterChurch));
                    }
                }
            }
            // All away: the priest too.
            if r.knots.is_empty() && hour > Self::out_h(r) + 0.15 {
                self.release_all(r);
                return false;
            }
        }
        // Past the morning: over.
        if hour > r.start_h + 2.5 {
            self.release_all(r);
            return false;
        }
        true
    }

    /// What one in a service wants: where to be and how.
    pub fn goal_of(&self, who: Entity) -> Option<ServiceGoal> {
        let r = self.runs.iter().find(|r| {
            r.priest == Some(who)
                || r.seated.iter().any(|s| s.0 == who)
                || r.knots.iter().any(|k| k.members.contains(&who))
        })?;
        let c = &self.churches[r.church];
        let now = self.now;
        let hour = self.hour;
        let face_altar = c.ahead;
        if r.priest == Some(who) {
            let (at, face, hands) = match r.step {
                Step::Bell => match c.door {
                    Some((d, out)) => (d, out, (0.0, 0)),
                    None => (c.altar, -face_altar, (0.0, 0)),
                },
                Step::Gathering => (c.altar, -face_altar, (0.0, 0)),
                Step::Hymn | Step::LastHymn => (c.altar, -face_altar, (1.0, 4)),
                Step::Prayer => (c.altar, -face_altar, (1.0, 4)),
                Step::Sermon => (c.altar, -face_altar, (1.0, r.gesture.0)),
                Step::Blessing => (c.altar, -face_altar, (1.0, 0)),
                Step::Out => match c.door {
                    Some((d, out)) => (d + out * 0.6, -out, (0.0, 0)),
                    None => (c.altar, -face_altar, (0.0, 0)),
                },
            };
            return Some(ServiceGoal {
                at,
                face: Some(face),
                params: [false, false],
                hands,
                look: None,
            });
        }
        // Going out row by row, the back first: till its row goes, it stands at its seat.
        let seat_of = r.seated.iter().find(|s| s.0 == who).map(|s| c.seats[s.1]);
        if r.step == Step::Out
            && let Some((seat, row)) = seat_of
        {
            let rows = c.seats.iter().map(|s| s.1).max().unwrap_or(0);
            let go = Self::out_h(r) + (rows - row) as f64 * ROW_OUT_H;
            if hour < go {
                return Some(ServiceGoal {
                    at: seat,
                    face: Some(face_altar),
                    params: [false, false],
                    hands: (0.0, 0),
                    look: None,
                });
            }
        }
        if let Some(k) = r.knots.iter().find(|k| k.members.contains(&who)) {
            let i = k.members.iter().position(|m| *m == who).unwrap();
            let at = knot_place(k, i);
            let speaking = k.speaker == i;
            let speaker = self
                .at
                .get(&k.members[k.speaker])
                .copied()
                .unwrap_or(k.centre);
            let look = if speaking { k.centre } else { speaker };
            let kind = (mix((r.day, i, k.centre.x.to_bits(), (now / 3.0) as u64)) % 4) as u8;
            return Some(ServiceGoal {
                at,
                face: Some((k.centre - at).with_y(0.0).normalize_or(DVec3::Z)),
                params: [false, false],
                hands: if speaking { (1.0, kind) } else { (0.0, 0) },
                look: Some(look + DVec3::Y * 1.5),
            });
        }
        let (seat, _) = seat_of?;
        let (sit, pray) = match r.step {
            Step::Sermon => (true, false),
            Step::Prayer => (false, true),
            _ => (false, false),
        };
        let near = self.at.get(&who).is_some_and(|q| flat(*q, seat) < 0.6);
        Some(ServiceGoal {
            at: seat,
            face: Some(face_altar),
            params: [sit && near, pray && near],
            hands: (0.0, 0),
            look: None,
        })
    }

    pub fn held(&self, who: Entity, pos: DVec3) -> Option<(DVec3, DVec3)> {
        let g = self.goal_of(who)?;
        (flat(pos, g.at) < 0.6).then_some((g.at, g.face?))
    }

    /// The pews, drawn once for each church laid out with them.
    pub(crate) fn show(&mut self, commands: &mut Commands) {
        let rooms: Vec<String> = self
            .churches
            .iter()
            .filter(|c| !c.chairs)
            .map(|c| c.room.clone())
            .collect();
        self.drawn.retain(|(room, root)| {
            let keep = rooms.contains(room);
            if !keep && let Ok(mut ec) = commands.get_entity(*root) {
                ec.despawn();
            }
            keep
        });
        for c in self.churches.iter().filter(|c| !c.chairs) {
            if self.drawn.iter().any(|d| d.0 == c.room) {
                continue;
            }
            let root = draw_pews(commands, c);
            self.drawn.push((c.room.clone(), root));
        }
    }
}

/// What one in a service wants this step.
#[derive(Debug, Clone, Copy)]
pub struct ServiceGoal {
    pub at: DVec3,
    pub face: Option<DVec3>,
    /// `sit`, `pray`.
    pub params: [bool; 2],
    /// The talking hands: lift and gesture.
    pub hands: (f32, u8),
    pub look: Option<DVec3>,
}

/// Knots of a few households each outside the door, out from it to either side.
fn knots(r: &Run, c: &Church, open: &mut impl FnMut(DVec3) -> bool) -> Vec<Knot> {
    let Some((door, out)) = c.door else {
        return Vec::new();
    };
    let side = DVec3::new(-out.z, 0.0, out.x);
    // Households in the order they leave (the back rows first).
    let mut homes: Vec<(String, usize)> = Vec::new();
    for s in &r.seated {
        let row = c.seats[s.1].1;
        match homes.iter_mut().find(|h| h.0 == s.2) {
            Some(h) => h.1 = h.1.max(row),
            None => homes.push((s.2.clone(), row)),
        }
    }
    homes.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut groups: Vec<Vec<Entity>> = Vec::new();
    let mut cur: Vec<Entity> = Vec::new();
    for (home, _) in &homes {
        let kin: Vec<Entity> = r
            .seated
            .iter()
            .filter(|s| &s.2 == home)
            .map(|s| s.0)
            .collect();
        if cur.len() + kin.len() > 5 && cur.len() >= 2 {
            groups.push(std::mem::take(&mut cur));
        }
        cur.extend(kin);
    }
    if !cur.is_empty() {
        groups.push(cur);
    }
    let spots = [
        (KNOT_OUT_M, 0.0),
        (KNOT_OUT_M - 0.5, -4.2),
        (KNOT_OUT_M - 0.5, 4.2),
        (KNOT_OUT_M + 3.2, -2.4),
        (KNOT_OUT_M + 3.2, 2.4),
        (KNOT_OUT_M + 3.0, -6.6),
        (KNOT_OUT_M + 3.0, 6.6),
        (KNOT_OUT_M + 6.2, 0.0),
    ];
    let mut used: Vec<DVec3> = Vec::new();
    let mut out_knots = Vec::new();
    for (gi, members) in groups.into_iter().enumerate() {
        let centre = spots
            .iter()
            .map(|(o, s)| door + out * *o + side * *s)
            .filter(|p| !used.iter().any(|u| flat(*u, *p) < 2.5))
            .find(|p| {
                let k = Knot {
                    members: members.clone(),
                    centre: *p,
                    speaker: 0,
                    until: 0.0,
                };
                (0..members.len()).all(|i| open(knot_place(&k, i)))
            })
            .unwrap_or(door + out * (KNOT_OUT_M + gi as f64 * 2.6));
        used.push(centre);
        out_knots.push(Knot {
            members,
            centre,
            speaker: 0,
            until: 0.0,
        });
    }
    out_knots
}

/// A member's place round its knot.
fn knot_place(k: &Knot, i: usize) -> DVec3 {
    let n = k.members.len().max(2) as f64;
    let r = 0.62 + 0.1 * n;
    let a = i as f64 / n * std::f64::consts::TAU + 0.4;
    k.centre + DVec3::new(a.cos(), 0.0, a.sin()) * r
}

fn draw_pews(commands: &mut Commands, c: &Church) -> Entity {
    let wood = StandardMaterial::hex(0x5b3b22).with_roughness(0.7);
    let dark = StandardMaterial::hex(0x3e2716).with_roughness(0.75);
    let root = commands
        .spawn((
            Name::new(format!("pews of {}", c.room)),
            Transform::default(),
        ))
        .id();
    let yaw = Quat::from_rotation_arc(Vec3::NEG_Z, c.ahead.as_vec3());
    let side = DVec3::new(-c.ahead.z, 0.0, c.ahead.x);
    let mut part = |shape: Shape, mat: StandardMaterial, at: DVec3| {
        commands.spawn((
            Transform {
                translation: at,
                rotation: yaw,
                ..Default::default()
            },
            MeshRenderer::new(shape, mat),
            ChildOf(root),
        ));
    };
    // The altar: a stone table with a white cloth and two candles, before the priest's place
    // toward the end wall.
    let stone = StandardMaterial::hex(0xb9b2a4).with_roughness(0.9);
    let cloth = StandardMaterial::hex(0xece6d8).with_roughness(0.95);
    let wax = StandardMaterial::hex(0xf2ead2).with_roughness(0.6);
    let table = c.altar + c.ahead * ALTAR_AHEAD_M;
    part(
        Shape::Cuboid {
            size: [1.5, 0.95, 0.5],
        },
        stone,
        table + DVec3::Y * 0.475,
    );
    part(
        Shape::Cuboid {
            size: [1.56, 0.02, 0.56],
        },
        cloth,
        table + DVec3::Y * 0.96,
    );
    for s in [-1.0, 1.0] {
        part(
            Shape::Cylinder {
                radius: 0.035,
                height: 0.32,
                segments: 10,
            },
            wax,
            table + side * s * 0.55 + DVec3::Y * 1.13,
        );
    }
    for &(mid, len) in &c.pews {
        let floor = DVec3::new(mid.x, c.altar.y, mid.z);
        // The seat board, the back behind it, a board at each end down to the floor.
        part(
            Shape::Cuboid {
                size: [len as f32, 0.05, SEAT_D_M as f32],
            },
            wood,
            floor + DVec3::Y * (SEAT_H_M - 0.025),
        );
        part(
            Shape::Cuboid {
                size: [len as f32, 0.48, 0.04],
            },
            wood,
            floor - c.ahead * (SEAT_D_M * 0.5 + 0.02) + DVec3::Y * (SEAT_H_M + 0.22),
        );
        for s in [-1.0, 1.0] {
            part(
                Shape::Cuboid {
                    size: [0.05, 0.8, SEAT_D_M as f32 + 0.06],
                },
                dark,
                floor + side * s * (len * 0.5 - 0.025) + DVec3::Y * 0.4,
            );
        }
    }
    root
}

/// The anim parameters back to none.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    if let Some(an) = anim {
        for p in PARAMS.into_iter().chain(["talk_gesture"]) {
            if an.values.get(p).copied().unwrap_or(0.0) != 0.0 {
                an.set(p, 0.0);
            }
        }
    }
}

/// What one at church wants this step.
pub(crate) fn service_want(
    s: &Service,
    a: &Around,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let g = s.goal_of(a.me)?;
    if let Some(an) = anim {
        for (p, on) in PARAMS.into_iter().zip(g.params) {
            let v = if on { 1.0 } else { 0.0 };
            if an.values.get(p).copied().unwrap_or(0.0) != v {
                an.set(p, v);
            }
        }
        crate::chat::hands(Some(an), g.hands.0, g.hands.1);
    }
    Some(Want {
        activity: Activity::Service,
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

    fn church() -> Church {
        let mut seats = Vec::new();
        for row in 0..4 {
            for s in [-1.0, 1.0] {
                for j in 0..3 {
                    seats.push((
                        DVec3::new(s * (0.85 + j as f64 * SEAT_M), 0.0, 2.4 + row as f64),
                        row,
                    ));
                }
            }
        }
        Church {
            room: "town.church".into(),
            altar: DVec3::ZERO,
            ahead: DVec3::NEG_Z,
            door: Some((DVec3::new(0.0, 0.0, 9.0), DVec3::Z)),
            seats,
            pews: Vec::new(),
            chairs: false,
        }
    }

    fn folk() -> Vec<Attendee> {
        let mut f = vec![Attendee {
            who: e(1),
            pos: DVec3::new(0.0, 0.0, 8.0),
            home: String::new(),
            priest: true,
            worship: None,
            calm: true,
        }];
        for n in 0..9u32 {
            f.push(Attendee {
                who: e(10 + n),
                pos: DVec3::new(n as f64, 0.0, 30.0),
                home: format!("h{}", n / 3),
                priest: false,
                worship: Some((9.0, 11.0)),
                calm: true,
            });
        }
        f
    }

    /// Walks everyone to their goal.
    fn walk(s: &Service, f: &mut [Attendee], dt: f64) {
        for a in f.iter_mut() {
            if let Some(g) = s.goal_of(a.who) {
                let d = (g.at - a.pos).with_y(0.0);
                let step = (1.4 * dt).min(d.length());
                a.pos += d.normalize_or_zero() * step;
            }
        }
    }

    #[test]
    fn the_bell_rings_the_town_in_and_households_sit_together_through_the_service() {
        let mut s = Service {
            churches: vec![church()],
            ..Default::default()
        };
        let mut f = folk();
        let mut events = Vec::new();
        let (mut sat, mut knelt, mut preached) = (0usize, 0usize, false);
        let mut hour = 8.7;
        let mut now = 0.0;
        let dt = 0.25;
        // Timescale 30: a quarter second is 7.5 game seconds.
        while hour < 11.2 {
            s.tend(&f, |_| true, true, 6, hour, now, &mut events);
            walk(&s, &mut f, dt);
            let goals: Vec<ServiceGoal> = f.iter().filter_map(|a| s.goal_of(a.who)).collect();
            sat = sat.max(goals.iter().filter(|g| g.params[0]).count());
            knelt = knelt.max(goals.iter().filter(|g| g.params[1]).count());
            preached |= s.goal_of(e(1)).is_some_and(|g| g.hands.0 > 0.0);
            for a in f.iter_mut() {
                if hour >= 11.0 {
                    a.worship = None;
                }
            }
            now += dt;
            hour += dt * 30.0 / 3600.0;
        }
        let bells = events.iter().filter(|e| e.kind == "church_bell").count();
        assert!(bells >= 10, "the bell tolled {bells} times");
        assert_eq!(sat, 9, "all sat for the sermon");
        assert_eq!(knelt, 9, "all knelt to pray");
        assert!(preached);
        assert!(events.iter().any(|e| e.kind == "sermon"));
        let steps: Vec<f64> = events
            .iter()
            .filter(|e| e.kind == "service")
            .map(|e| e.amount)
            .collect();
        assert_eq!(steps, (0..8).map(|k| k as f64).collect::<Vec<_>>());
        assert!(s.runs.is_empty(), "over by noon");
        let mut gone = s.let_go();
        gone.sort();
        gone.dedup();
        assert_eq!(gone.len(), 10, "everyone let go, the priest too");
        // Once a day.
        s.tend(&folk(), |_| true, true, 6, 9.0, now, &mut events);
        assert!(s.runs.is_empty());
    }

    #[test]
    fn a_household_takes_seats_side_by_side_and_they_talk_outside_after() {
        let mut s = Service {
            churches: vec![church()],
            ..Default::default()
        };
        let mut f = folk();
        let mut events = Vec::new();
        let mut now = 0.0;
        let mut hour = 8.8;
        let mut out_knots = Vec::new();
        while hour < 10.6 {
            s.tend(&f, |_| true, true, 6, hour, now, &mut events);
            walk(&s, &mut f, 0.25);
            if let Some(r) = s.runs.first() {
                if r.step == Step::Sermon {
                    let c = &s.churches[0];
                    for h in ["h0", "h1", "h2"] {
                        let seats: Vec<DVec3> = r
                            .seated
                            .iter()
                            .filter(|x| x.2 == h)
                            .map(|x| c.seats[x.1].0)
                            .collect();
                        assert_eq!(seats.len(), 3);
                        for a in &seats {
                            for b in &seats {
                                assert!(flat(*a, *b) < 1.3, "{h} apart: {seats:?}");
                            }
                        }
                    }
                }
                if r.step == Step::Out && !r.knots.is_empty() {
                    out_knots = r.knots.clone();
                }
            }
            now += 0.25;
            hour += 0.25 * 30.0 / 3600.0;
        }
        assert!(!out_knots.is_empty(), "they stood about outside");
        let n: usize = out_knots.iter().map(|k| k.members.len()).sum();
        assert_eq!(n, 9);
        for k in &out_knots {
            assert!(k.centre.z > 9.0, "outside the door");
        }
    }
}
