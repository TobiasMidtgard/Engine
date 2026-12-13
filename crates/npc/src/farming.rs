//! The farming year: the townsfolk who work a field (a schedule block of `Work` at `Field`
//! spots in it) work the whole field the way the season wants, instead of standing at one
//! spot hoeing.
//!
//! * **The field.** An outdoor room whose name says it is one ("field", "acre", "furlong",
//!   "strip": `town.fields`, "the north acre"), its first box the ground, worked along its
//!   long side, [`MARGIN_M`] in from the edge. Gardens, yards and stables keep the spot work.
//! * **Sowing** ([`SOW_DOY`]: spring, the end of March into May, and the winter corn in
//!   October). Each sower takes a land [`SOW_LANE_M`] wide and walks it end to end at
//!   [`SOW_MPS`], casting the seed from the basket on each stride (param `sow`), then the next
//!   free land, from the end they are at.
//! * **Weeding** ([`WEED_DOY`]: June and July). Lands [`WEED_LANE_M`] apart, worked a few hoe
//!   strokes at a time (param `hoe`) and a short step on ([`WEED_STEP_M`] each
//!   [`WEED_CYCLE_S`]).
//! * **Harvest** ([`REAP_DOY`]: August into mid September). The hands go into the field as a
//!   band: reapers abreast [`REAP_SLOT_M`] apart cutting a swath across it (param `reap`, a
//!   step on each [`REAP_CYCLE_S`]), and one in three of them binding the sheaves a couple of
//!   meters behind (param `bind`, trigger `bind` at each sheaf). Every [`STOOK_SHEAVES`]
//!   sheaves a stook is set up behind the band, and stays standing to dry until the harvest
//!   season is over. At the end of the field the band turns and takes the next swath back.
//!   When the last is cut the field is done ("harvest_home").
//! * Progress is kept from day to day: a land half sown in the morning is finished after
//!   dinner; a field done is done for the season, and its hands go back to their spots. No
//!   field work in the rain.
//!
//! Story events: `field_work` once a field and day as work starts (item the task: "sow",
//! "weed", "reap"; place the room), `stook` at each stook (amount the stooks in the field),
//! `sown` / `weeded` / `harvest_home` when the field is done (place the room).
//!
//! As the open fields of the English village: broadcast sowing from the seed-lip in strips
//! walked end to end, weeding the corn with the hoe and weed-hook in early summer, and the
//! harvest by a band of reapers with sickles, binders behind them tying the sheaves, and the
//! sheaves set up in stooks to dry in the field before they are carted.

use engine_core::math::DAffine3;
use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;
use engine_world::interior::RoomEntry;

use crate::days::{Activity, Around, Want};

/// Words in a room's name that make it a field.
pub const FIELD_WORDS: [&str; 4] = ["field", "acre", "furlong", "strip"];
/// Worked this far in from the field's edge (meters), and a field at least this wide.
pub const MARGIN_M: f64 = 1.0;
pub const FIELD_MIN_M: f64 = 4.0;
/// Days of the year for each task ([`engine_world::GameClock::day_of_year`]: 80 is the
/// spring equinox).
pub const SOW_DOY: [[f64; 2]; 2] = [[75.0, 125.0], [268.0, 300.0]];
pub const WEED_DOY: [f64; 2] = [150.0, 200.0];
pub const REAP_DOY: [f64; 2] = [213.0, 258.0];
/// Sowing: a land this wide each, walked at this pace (meters a second).
pub const SOW_LANE_M: f64 = 3.0;
pub const SOW_MPS: f64 = 0.55;
/// Weeding: lands this far apart, a step this long each cycle, the last part of it stepping.
pub const WEED_LANE_M: f64 = 1.5;
pub const WEED_STEP_M: f64 = 0.45;
pub const WEED_CYCLE_S: f64 = 3.5;
/// Reaping: reapers this far apart, a step this long each cycle.
pub const REAP_SLOT_M: f64 = 1.8;
pub const REAP_STEP_M: f64 = 0.4;
pub const REAP_CYCLE_S: f64 = 6.0;
/// The step at the end of a cycle takes this long (s).
pub const STEP_S: f64 = 0.8;
/// Binders this far behind the reapers; stooks set up this far behind.
pub const BIND_BEHIND_M: f64 = 2.2;
pub const STOOK_BEHIND_M: f64 = 4.0;
/// A sheaf for each this much of one reaper's cut (meters), a stook every so many sheaves.
pub const SHEAF_M: f64 = 1.2;
pub const STOOK_SHEAVES: u32 = 8;
/// Most stooks kept standing in one field.
pub const STOOKS_MOST: usize = 160;
/// In place this near its point (meters); a hand that was in place keeps it while this near.
pub const IN_PLACE_M: f64 = 0.9;
pub const KEEP_M: f64 = 2.0;

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn within(doy: f64, [lo, hi]: [f64; 2]) -> bool {
    (lo..hi).contains(&doy)
}

/// The field work of the season.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    Sow,
    Weed,
    Reap,
}

impl Task {
    pub fn name(self) -> &'static str {
        match self {
            Task::Sow => "sow",
            Task::Weed => "weed",
            Task::Reap => "reap",
        }
    }

    fn done_word(self) -> &'static str {
        match self {
            Task::Sow => "sown",
            Task::Weed => "weeded",
            Task::Reap => "harvest_home",
        }
    }
}

/// The task the fields want on day of the year `doy`, if any.
pub fn task_on(doy: f64) -> Option<Task> {
    if SOW_DOY.iter().any(|&w| within(doy, w)) {
        Some(Task::Sow)
    } else if within(doy, WEED_DOY) {
        Some(Task::Weed)
    } else if within(doy, REAP_DOY) {
        Some(Task::Reap)
    } else {
        None
    }
}

/// A field's ground: `origin` its corner (inside the margin), worked along `u` for `len_u`
/// and across `v` for `len_v`.
#[derive(Debug, Clone, PartialEq)]
pub struct Plot {
    pub room: String,
    pub origin: DVec3,
    pub u: DVec3,
    pub v: DVec3,
    pub len_u: f64,
    pub len_v: f64,
}

impl Plot {
    /// The point `along` the field and `across` it.
    pub fn at(&self, along: f64, across: f64) -> DVec3 {
        self.origin + self.u * along + self.v * across
    }

    /// Is the name a field's?
    pub fn is_field(name: &str) -> bool {
        let n = name.to_lowercase();
        FIELD_WORDS.iter().any(|w| n.contains(w))
    }

    /// The field a room is, if it is an outdoor one named as a field.
    pub fn of(room: &RoomEntry) -> Option<Plot> {
        if room.indoor || !Self::is_field(&room.name) {
            return None;
        }
        Self::from_box(&room.name, room.to_local, room.boxes.first()?)
    }

    /// From a room's box (`to_local`: world to the room's frame).
    pub fn from_box(
        name: &str,
        to_local: DAffine3,
        b: &engine_world::interior::RoomBox,
    ) -> Option<Plot> {
        let to_world = to_local.inverse();
        let c = b.center.as_dvec3();
        let h = b.half_extents.as_dvec3();
        let floor = to_world.transform_point3(c - DVec3::Y * h.y);
        let flat_axis = |a: DVec3| {
            let w = to_world.transform_vector3(a);
            DVec3::new(w.x, 0.0, w.z)
        };
        let (ax, az) = (flat_axis(DVec3::X), flat_axis(DVec3::Z));
        let (hx, hz) = (h.x * ax.length(), h.z * az.length());
        let (u, v, hu, hv) = if hx >= hz {
            (ax.normalize_or_zero(), az.normalize_or_zero(), hx, hz)
        } else {
            (az.normalize_or_zero(), ax.normalize_or_zero(), hz, hx)
        };
        let (len_u, len_v) = (2.0 * (hu - MARGIN_M), 2.0 * (hv - MARGIN_M));
        if len_u < FIELD_MIN_M || len_v < FIELD_MIN_M - 2.0 * MARGIN_M || u == DVec3::ZERO {
            return None;
        }
        Some(Plot {
            room: name.to_string(),
            origin: floor - u * len_u * 0.5 - v * len_v * 0.5,
            u,
            v,
            len_u,
            len_v,
        })
    }
}

/// One at work in a field this step (from the day planner): calm, at a `Work` block at
/// `Field` spots in the field `room`.
#[derive(Debug, Clone)]
pub struct Farmhand {
    pub who: Entity,
    pub pos: DVec3,
    pub room: String,
}

/// A land (a strip worked end to end) and how far along it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Land {
    /// Across the field (meters from the plot's `v` origin).
    pub across: f64,
    /// Done this far (meters), from the end it was started at.
    pub done: f64,
    /// +1 started from along 0, -1 from the far end; 0 not started.
    pub dir: f64,
    pub taken_by: Option<Entity>,
}

impl Land {
    fn along(&self, len: f64) -> f64 {
        if self.dir < 0.0 {
            len - self.done
        } else {
            self.done
        }
    }
}

/// What a hand is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    /// Working land `k`.
    Land(usize),
    /// Reaping in slot `k` of the band.
    Reaper(usize),
    /// Binding behind the band, at place `k` across the swath.
    Binder(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hand {
    pub who: Entity,
    pub part: Part,
    /// In place (at its point) and working.
    pub engaged: bool,
    /// Its own cycle (weeding), seconds.
    pub t: f64,
    /// Where it should be, facing, stepping (walking) or working there.
    pub point: DVec3,
    pub face: DVec3,
    pub stepping: bool,
}

/// The reaping band on a swath.
#[derive(Debug, Clone, PartialEq)]
pub struct Band {
    /// The swath: across from `v0`, `width` wide, cut along `dir` (+1 from along 0).
    pub v0: f64,
    pub width: f64,
    pub dir: f64,
    /// How far the cut has gone (meters from the end it started at).
    pub front: f64,
    pub t: f64,
    pub reapers: usize,
}

/// One field's work this season.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldWork {
    pub plot: Plot,
    pub task: Task,
    pub year: u64,
    pub lands: Vec<Land>,
    pub band: Option<Band>,
    /// The cut so far: swaths (across from, to; along from, to), the band's own as it goes.
    pub cut: Vec<[f64; 4]>,
    /// Across this far is all cut.
    pub cut_across: f64,
    pub hands: Vec<Hand>,
    pub done: bool,
    sheaf_m: f64,
    sheaves: u32,
    pub stooks: Vec<(DVec3, f32)>,
    stook_props: Vec<Entity>,
    told_day: Option<u64>,
}

impl FieldWork {
    fn new(plot: Plot, task: Task, year: u64) -> Self {
        let lane = match task {
            Task::Sow => SOW_LANE_M,
            _ => WEED_LANE_M,
        };
        let n = ((plot.len_v / lane).floor() as usize).max(1);
        let w = plot.len_v / n as f64;
        let lands = if task == Task::Reap {
            Vec::new()
        } else {
            (0..n)
                .map(|k| Land {
                    across: (k as f64 + 0.5) * w,
                    done: 0.0,
                    dir: 0.0,
                    taken_by: None,
                })
                .collect()
        };
        Self {
            plot,
            task,
            year,
            lands,
            band: None,
            cut: Vec::new(),
            cut_across: 0.0,
            hands: Vec::new(),
            done: false,
            sheaf_m: 0.0,
            sheaves: 0,
            stooks: Vec::new(),
            stook_props: Vec::new(),
            told_day: None,
        }
    }

    pub fn room(&self) -> &str {
        &self.plot.room
    }

    /// The share of the field done, 0..1.
    pub fn progress(&self) -> f64 {
        if self.done {
            return 1.0;
        }
        match self.task {
            Task::Reap => {
                let band = self.band.as_ref().map_or(0.0, |b| b.front * b.width);
                ((self.cut_across * self.plot.len_u + band) / (self.plot.len_u * self.plot.len_v))
                    .clamp(0.0, 1.0)
            }
            _ => {
                let total = self.lands.len() as f64 * self.plot.len_u;
                (self.lands.iter().map(|l| l.done).sum::<f64>() / total.max(1e-9)).clamp(0.0, 1.0)
            }
        }
    }

    /// Is the point (on the field) still standing corn (harvest)? Not cut by a finished swath
    /// or the band's own.
    pub fn standing(&self, p: DVec3) -> bool {
        let d = p - self.plot.origin;
        let (along, across) = (d.dot(self.plot.u), d.dot(self.plot.v));
        if self.task != Task::Reap {
            return false;
        }
        if self.done || across < self.cut_across {
            return false;
        }
        if let Some(b) = &self.band
            && (b.v0..b.v0 + b.width).contains(&across)
        {
            let a = if b.dir < 0.0 {
                self.plot.len_u - along
            } else {
                along
            };
            return a > b.front;
        }
        true
    }
}

/// The fields at work.
#[derive(Resource, Debug, Default, Clone)]
pub struct Farming {
    /// No field work (a test or a scene that needs the fields still).
    pub quiet: bool,
    pub fields: Vec<FieldWork>,
    pub triggers: Vec<(Entity, &'static str)>,
    last: Option<f64>,
    left: Vec<Entity>,
    gone: Vec<Entity>,
}

impl Farming {
    pub fn field(&self, room: &str) -> Option<&FieldWork> {
        self.fields.iter().find(|f| f.plot.room == room)
    }

    pub fn hand(&self, who: Entity) -> Option<(&FieldWork, &Hand)> {
        self.fields
            .iter()
            .find_map(|f| f.hands.iter().find(|h| h.who == who).map(|h| (f, h)))
    }

    pub fn busy(&self, who: Entity) -> bool {
        self.hand(who).is_some()
    }

    /// One step of the fields' work: `plots` the fields there are, `hands` those at work in
    /// them, `task` the season's.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tend(
        &mut self,
        plots: &[Plot],
        hands: &[Farmhand],
        task: Option<Task>,
        year: u64,
        day: u64,
        now: f64,
        dry: bool,
        events: &mut Vec<StoryEvent>,
    ) {
        self.triggers.clear();
        let dt = self.last.map_or(0.0, |l| (now - l).clamp(0.0, 0.5));
        self.last = Some(now);
        // A new season (or year) starts the fields over; the stooks stand through the harvest.
        let mut keep = Vec::new();
        for f in std::mem::take(&mut self.fields) {
            if Some(f.task) == task && f.year == year {
                keep.push(f);
            } else {
                self.left.extend(f.hands.iter().map(|h| h.who));
                self.gone.extend(f.stook_props.iter().copied());
            }
        }
        self.fields = keep;
        let Some(task) = task.filter(|_| !self.quiet) else {
            for f in &mut self.fields {
                self.left.extend(f.hands.drain(..).map(|h| h.who));
            }
            return;
        };
        for p in plots {
            if !self.fields.iter().any(|f| f.plot.room == p.room)
                && hands.iter().any(|h| h.room == p.room)
            {
                self.fields.push(FieldWork::new(p.clone(), task, year));
            }
        }
        for f in &mut self.fields {
            // Who is at it: those here this step, while there is work and it is dry.
            let here: Vec<&Farmhand> = if f.done || !dry {
                Vec::new()
            } else {
                hands.iter().filter(|h| h.room == f.plot.room).collect()
            };
            let gone: Vec<Entity> = f
                .hands
                .iter()
                .filter(|h| !here.iter().any(|x| x.who == h.who))
                .map(|h| h.who)
                .collect();
            for g in &gone {
                for l in &mut f.lands {
                    if l.taken_by == Some(*g) {
                        l.taken_by = None;
                    }
                }
            }
            f.hands.retain(|h| !gone.contains(&h.who));
            self.left.extend(gone);
            if here.is_empty() {
                continue;
            }
            if f.told_day != Some(day) {
                f.told_day = Some(day);
                events.push(StoryEvent {
                    kind: "field_work".into(),
                    item: task.name().into(),
                    place: f.plot.room.clone(),
                    amount: here.len() as f64,
                    ..Default::default()
                });
            }
            match task {
                Task::Sow | Task::Weed => Self::lands(f, &here, dt, events),
                Task::Reap => Self::reap(f, &here, dt, &mut self.triggers, events),
            }
            if f.done {
                self.left.extend(f.hands.drain(..).map(|h| h.who));
            }
        }
    }

    /// Sowing and weeding: each hand on its land, end to end, then the next.
    fn lands(f: &mut FieldWork, here: &[&Farmhand], dt: f64, events: &mut Vec<StoryEvent>) {
        let len = f.plot.len_u;
        let sow = f.task == Task::Sow;
        for h in here {
            let k = f.hands.iter().position(|x| x.who == h.who);
            let k = match k {
                Some(k) => k,
                None => {
                    f.hands.push(Hand {
                        who: h.who,
                        part: Part::Land(usize::MAX),
                        engaged: false,
                        t: 0.0,
                        point: h.pos,
                        face: f.plot.u,
                        stepping: false,
                    });
                    f.hands.len() - 1
                }
            };
            // A land to work: its own, else the nearest free one not done (from the end
            // nearest).
            let own = match f.hands[k].part {
                Part::Land(l) if l < f.lands.len() && f.lands[l].done < len => Some(l),
                _ => None,
            };
            let land = own.or_else(|| {
                let pick = (0..f.lands.len())
                    .filter(|&l| f.lands[l].taken_by.is_none() && f.lands[l].done < len)
                    .min_by(|&a, &b| {
                        let d = |l: usize| {
                            let land = &f.lands[l];
                            let along = if land.dir == 0.0 {
                                let (a0, a1) =
                                    (f.plot.at(0.0, land.across), f.plot.at(len, land.across));
                                return flat(h.pos, a0).min(flat(h.pos, a1));
                            } else {
                                land.along(len)
                            };
                            flat(h.pos, f.plot.at(along, land.across))
                        };
                        d(a).total_cmp(&d(b))
                    })?;
                let land = &mut f.lands[pick];
                if land.dir == 0.0 {
                    let near0 = flat(h.pos, f.plot.at(0.0, land.across))
                        <= flat(h.pos, f.plot.at(len, land.across));
                    land.dir = if near0 { 1.0 } else { -1.0 };
                }
                land.taken_by = Some(h.who);
                Some(pick)
            });
            let hand = &mut f.hands[k];
            let Some(l) = land else {
                // Nothing left free: stands where it is, out of the way.
                hand.part = Part::Land(usize::MAX);
                hand.point = h.pos;
                hand.engaged = false;
                hand.stepping = false;
                continue;
            };
            hand.part = Part::Land(l);
            let land = &mut f.lands[l];
            let face = f.plot.u * land.dir;
            let point = f.plot.at(land.along(len), land.across);
            let d = flat(h.pos, point);
            hand.engaged = d < IN_PLACE_M || (hand.engaged && d < KEEP_M);
            hand.face = face;
            if hand.engaged {
                if sow {
                    land.done = (land.done + SOW_MPS * dt).min(len);
                    hand.stepping = true;
                } else {
                    hand.t += dt;
                    let into = hand.t.rem_euclid(WEED_CYCLE_S);
                    hand.stepping = into > WEED_CYCLE_S - STEP_S;
                    if hand.t >= WEED_CYCLE_S {
                        hand.t -= WEED_CYCLE_S;
                        land.done = (land.done + WEED_STEP_M).min(len);
                    }
                }
            }
            let mut along = land.along(len);
            if !sow && hand.stepping {
                let s = ((hand.t.rem_euclid(WEED_CYCLE_S) - (WEED_CYCLE_S - STEP_S)) / STEP_S)
                    .clamp(0.0, 1.0);
                along += land.dir * WEED_STEP_M * s;
            }
            hand.point = f.plot.at(along.clamp(0.0, len), land.across);
            if land.done >= len {
                land.taken_by = None;
                hand.part = Part::Land(usize::MAX);
                hand.engaged = false;
            }
        }
        if f.lands.iter().all(|l| l.done >= len) {
            f.done = true;
            events.push(StoryEvent {
                kind: f.task.done_word().into(),
                place: f.plot.room.clone(),
                ..Default::default()
            });
        }
    }

    /// The harvest: the band of reapers on its swath, the binders behind, the stooks.
    fn reap(
        f: &mut FieldWork,
        here: &[&Farmhand],
        dt: f64,
        triggers: &mut Vec<(Entity, &'static str)>,
        events: &mut Vec<StoryEvent>,
    ) {
        let (len, wide) = (f.plot.len_u, f.plot.len_v);
        // A new swath: roles from who is here, one in three binding.
        if f.band.is_none() {
            let n = here.len();
            let binders = n / 3;
            let reapers = (n - binders).max(1);
            let width = (reapers as f64 * REAP_SLOT_M)
                .min(wide - f.cut_across)
                .max(0.1);
            // From the end the hands are nearer (the end the last swath finished at).
            let mid = here.iter().map(|h| h.pos).sum::<DVec3>() / n as f64;
            let near0 =
                flat(mid, f.plot.at(0.0, f.cut_across)) <= flat(mid, f.plot.at(len, f.cut_across));
            f.band = Some(Band {
                v0: f.cut_across,
                width,
                dir: if near0 { 1.0 } else { -1.0 },
                front: 0.0,
                t: 0.0,
                reapers: ((width / REAP_SLOT_M).ceil() as usize).max(1),
            });
            f.hands.clear();
            let mut order: Vec<&&Farmhand> = here.iter().collect();
            order.sort_by(|a, b| {
                let across = |p: DVec3| (p - f.plot.origin).dot(f.plot.v);
                across(a.pos).total_cmp(&across(b.pos))
            });
            let slots = f.band.as_ref().map_or(1, |b| b.reapers);
            for (k, h) in order.iter().enumerate() {
                let part = if k < slots {
                    Part::Reaper(k)
                } else {
                    Part::Binder(k - slots)
                };
                f.hands.push(Hand {
                    who: h.who,
                    part,
                    engaged: false,
                    t: 0.0,
                    point: h.pos,
                    face: f.plot.u,
                    stepping: false,
                });
            }
        }
        let Some(band) = f.band.as_mut() else {
            return;
        };
        // Newcomers: a free reaping slot, else binding.
        for h in here {
            if f.hands.iter().any(|x| x.who == h.who) {
                continue;
            }
            let free =
                (0..band.reapers).find(|&s| !f.hands.iter().any(|x| x.part == Part::Reaper(s)));
            let part = match free {
                Some(s) => Part::Reaper(s),
                None => Part::Binder(
                    f.hands
                        .iter()
                        .filter(|x| matches!(x.part, Part::Binder(_)))
                        .count(),
                ),
            };
            f.hands.push(Hand {
                who: h.who,
                part,
                engaged: false,
                t: 0.0,
                point: h.pos,
                face: f.plot.u,
                stepping: false,
            });
        }
        // The band steps on only with every reaper in place.
        let pos = |e: Entity| here.iter().find(|h| h.who == e).map(|h| h.pos);
        let binders = f
            .hands
            .iter()
            .filter(|x| matches!(x.part, Part::Binder(_)))
            .count();
        let along_of = |front: f64| {
            if band.dir < 0.0 { len - front } else { front }
        };
        let into = band.t.rem_euclid(REAP_CYCLE_S);
        let stepping = into > REAP_CYCLE_S - STEP_S;
        let s = if stepping {
            (into - (REAP_CYCLE_S - STEP_S)) / STEP_S
        } else {
            0.0
        };
        let front = (band.front + REAP_STEP_M * s).min(len);
        let face = f.plot.u * band.dir;
        let mut all_in = true;
        let mut reapers_in = 0;
        for hand in &mut f.hands {
            let (along, across) = match hand.part {
                Part::Reaper(k) => (
                    along_of(front),
                    band.v0 + ((k as f64 + 0.5) * REAP_SLOT_M).min(band.width),
                ),
                Part::Binder(k) => (
                    along_of((front - BIND_BEHIND_M).max(0.0)),
                    band.v0 + band.width * (k as f64 + 0.5) / binders.max(1) as f64,
                ),
                Part::Land(_) => continue,
            };
            hand.point = f.plot.at(along, across.min(wide));
            hand.face = face;
            hand.stepping = stepping;
            let d = pos(hand.who).map_or(f64::MAX, |p| flat(p, hand.point));
            hand.engaged = d < IN_PLACE_M || (hand.engaged && d < KEEP_M);
            if matches!(hand.part, Part::Reaper(_)) {
                if hand.engaged {
                    reapers_in += 1;
                } else {
                    all_in = false;
                }
            }
        }
        if !all_in || reapers_in == 0 {
            return;
        }
        band.t += dt;
        if band.t < REAP_CYCLE_S {
            return;
        }
        band.t -= REAP_CYCLE_S;
        band.front = (band.front + REAP_STEP_M).min(len);
        // Sheaves, bound behind the band; a stook every so many.
        f.sheaf_m += REAP_STEP_M * reapers_in as f64;
        while f.sheaf_m >= SHEAF_M {
            f.sheaf_m -= SHEAF_M;
            f.sheaves += 1;
            let tying: Vec<Entity> = f
                .hands
                .iter()
                .filter(|x| matches!(x.part, Part::Binder(_)))
                .map(|x| x.who)
                .collect();
            if let Some(&b) = tying.get(f.sheaves as usize % tying.len().max(1)) {
                triggers.push((b, "bind"));
            }
            if f.sheaves.is_multiple_of(STOOK_SHEAVES) && f.stooks.len() < STOOKS_MOST {
                let n = f.stooks.len();
                let across = band.v0 + band.width * if n.is_multiple_of(2) { 0.32 } else { 0.68 };
                let along = along_of((band.front - STOOK_BEHIND_M).max(0.3));
                let at = f.plot.at(along, across);
                let yaw = (-f.plot.u.x as f32).atan2(-f.plot.u.z as f32);
                f.stooks.push((at, yaw));
                events.push(StoryEvent {
                    kind: "stook".into(),
                    place: f.plot.room.clone(),
                    amount: f.stooks.len() as f64,
                    ..Default::default()
                });
            }
        }
        // The end of the swath: it is cut; the next, back the other way.
        if band.front >= len {
            let (v0, w) = (band.v0, band.width);
            f.cut.push([v0, v0 + w, 0.0, len]);
            f.cut_across = (v0 + w).min(wide);
            f.band = None;
            if f.cut_across >= wide - 0.05 {
                f.done = true;
                events.push(StoryEvent {
                    kind: Task::Reap.done_word().into(),
                    place: f.plot.room.clone(),
                    amount: f.stooks.len() as f64,
                    ..Default::default()
                });
            }
        }
    }

    /// Where a hand at work is held this step (in place: walking its land, stepping on with
    /// the band, or standing to its work): the point, the way it faces, whether it walks.
    pub(crate) fn held(&self, who: Entity, pos: DVec3) -> Option<(DVec3, Vec3, bool)> {
        let (_, h) = self.hand(who)?;
        (h.engaged && flat(h.point, pos) < KEEP_M).then(|| (h.point, h.face.as_vec3(), h.stepping))
    }

    /// The stooks: set up as they are made, cleared when the season is over.
    pub(crate) fn show(&mut self, commands: &mut Commands) {
        for e in self.gone.drain(..) {
            if let Ok(mut ec) = commands.get_entity(e) {
                ec.despawn();
            }
        }
        let straw = StandardMaterial::hex(0xd2b061).with_roughness(0.9);
        let ears = StandardMaterial::hex(0xc09a48).with_roughness(0.9);
        for f in &mut self.fields {
            while f.stook_props.len() < f.stooks.len() {
                let (at, yaw) = f.stooks[f.stook_props.len()];
                let stook = commands
                    .spawn(Transform {
                        translation: at,
                        rotation: Quat::from_rotation_y(yaw),
                        ..Default::default()
                    })
                    .id();
                // Two rows of sheaves leaning together along the ridge, the ears up.
                for k in 0..8 {
                    let row = if k < 4 { -1.0 } else { 1.0 };
                    let x = -0.39 + 0.26 * (k % 4) as f64;
                    let lean = Quat::from_rotation_x(row as f32 * 0.24);
                    commands.spawn((
                        Transform {
                            translation: DVec3::new(x, 0.5, row * 0.15),
                            rotation: lean,
                            ..Default::default()
                        },
                        MeshRenderer::new(
                            Shape::Cylinder {
                                radius: 0.12,
                                height: 1.0,
                                segments: 8,
                            },
                            straw,
                        ),
                        ChildOf(stook),
                    ));
                    commands.spawn((
                        Transform {
                            translation: DVec3::new(x, 1.02, row * 0.03),
                            rotation: lean,
                            ..Default::default()
                        },
                        MeshRenderer::new(
                            Shape::Cone {
                                radius: 0.15,
                                height: 0.22,
                                segments: 8,
                            },
                            ears,
                        ),
                        ChildOf(stook),
                    ));
                }
                f.stook_props.push(stook);
            }
        }
    }

    /// Those done with field work this step (their poses put away).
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

/// Off with the field work's poses.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    poses(
        anim,
        &[
            ("sow", false),
            ("hoe", false),
            ("reap", false),
            ("bind", false),
        ],
    );
}

/// A hand at work in a field: to its point, at the season's work.
pub(crate) fn farming_want(
    f: &Farming,
    a: &Around,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let (field, h) = f.hand(a.me)?;
    if matches!(h.part, Part::Land(usize::MAX)) {
        return None;
    }
    let working = h.engaged;
    let (sow, hoe, reap, bind) = match (field.task, h.part) {
        (Task::Sow, _) => (working, false, false, false),
        (Task::Weed, _) => (false, working && !h.stepping, false, false),
        (Task::Reap, Part::Reaper(_)) => (false, false, working && !h.stepping, false),
        (Task::Reap, _) => (false, false, false, working && !h.stepping),
    };
    poses(
        anim,
        &[("sow", sow), ("hoe", hoe), ("reap", reap), ("bind", bind)],
    );
    Some(Want {
        activity: Activity::Work,
        at: Some(h.point),
        facing: Some(h.face.as_vec3()),
        look: Some(h.point + h.face * 3.0 + DVec3::Y * 0.4),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_world::interior::RoomBox;

    fn plot() -> Plot {
        Plot::from_box(
            "town.fields",
            DAffine3::from_translation(-DVec3::new(48.0, 1.5, 0.0)),
            &RoomBox {
                center: Vec3::ZERO,
                half_extents: Vec3::new(10.0, 1.5, 6.0),
            },
        )
        .unwrap()
    }

    #[test]
    fn the_season_says_the_work_and_a_field_is_worked_along_its_long_side() {
        assert_eq!(task_on(80.0), Some(Task::Sow));
        assert_eq!(task_on(280.0), Some(Task::Sow));
        assert_eq!(task_on(170.0), Some(Task::Weed));
        assert_eq!(task_on(230.0), Some(Task::Reap));
        assert_eq!(task_on(20.0), None);
        assert_eq!(task_on(350.0), None);
        let p = plot();
        assert!((p.len_u - 18.0).abs() < 1e-9 && (p.len_v - 10.0).abs() < 1e-9);
        assert!(p.u.x.abs() > 0.99, "along x, the long side: {:?}", p.u);
        assert!(p.at(0.0, 0.0).distance(DVec3::new(39.0, 0.0, -5.0)) < 1e-9);
        assert!(Plot::is_field("The North Acre") && !Plot::is_field("westend gardens"));
    }

    #[test]
    fn sowers_walk_their_lands_end_to_end_and_the_field_is_sown() {
        let mut f = Farming::default();
        let p = plot();
        let a = Entity::from_raw_u32(1).unwrap();
        let b = Entity::from_raw_u32(2).unwrap();
        let mut at = [p.at(0.0, 1.0), p.at(0.0, 9.0)];
        let mut events = Vec::new();
        let mut now = 0.0;
        let mut lands_seen = std::collections::HashSet::new();
        for _ in 0..20_000 {
            let hands = [a, b]
                .iter()
                .zip(at)
                .map(|(&who, pos)| Farmhand {
                    who,
                    pos,
                    room: p.room.clone(),
                })
                .collect::<Vec<_>>();
            f.tend(
                std::slice::from_ref(&p),
                &hands,
                Some(Task::Sow),
                0,
                0,
                now,
                true,
                &mut events,
            );
            if f.field(&p.room).is_some_and(|w| w.done) {
                break;
            }
            // The bodies go where they are held (or walk to their point).
            for (k, who) in [a, b].iter().enumerate() {
                if let Some((_, h)) = f.hand(*who) {
                    lands_seen.insert(h.part);
                    let to = h.point - at[k];
                    let step = to.length().min(1.3 / 30.0 * 4.0);
                    at[k] += to.normalize_or_zero() * step;
                }
            }
            now += 1.0 / 30.0;
        }
        let w = f.field(&p.room).unwrap();
        assert!(w.done, "sown: {:.2}", w.progress());
        assert_eq!(w.lands.len(), 3);
        assert!(lands_seen.len() >= 3, "{lands_seen:?}");
        assert!(events.iter().any(|e| e.kind == "sown"));
        assert_eq!(events.iter().filter(|e| e.kind == "field_work").count(), 1);
        assert!(f.hand(a).is_none(), "back to their spots");
        // Done for the season: no more work there.
        f.tend(
            std::slice::from_ref(&p),
            &[Farmhand {
                who: a,
                pos: at[0],
                room: p.room.clone(),
            }],
            Some(Task::Sow),
            0,
            1,
            now + 1.0,
            true,
            &mut events,
        );
        assert!(f.hand(a).is_none());
    }
}
