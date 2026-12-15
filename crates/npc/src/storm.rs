//! Battening down: when a storm blows up (the weather's thunder rising, or a gale), the town
//! makes ready before it breaks. Each household with a woodpile sends someone to sheet it
//! over, mothers stand in their doorways calling the children in and the children run home,
//! the stallholders throw a cloth over their goods and weigh it down, and a few at their
//! doors stand looking up at the sky the way the weather comes. The washing comes in at a
//! run and the market packs up as for rain ([`Storm::brewing`] counts as wet weather in the
//! day planner). When it has blown over the sheets come off and those at their doors say
//! what a blow that was.
//!
//! * **Brewing.** [`Storm::watch`]: thunder at or over [`BREW_STORM`] or wind at or over
//!   [`GALE_MPS`]; over once both fall under [`CALM_STORM`] and [`CALM_WIND`].
//! * **The jobs** are handed out as it brews (by day and by night; those asleep or kept
//!   elsewhere are left be). [`Job::Cover`]: one grown-up of the household walks quickly to the
//!   woodpile, packs at it for [`COVER_S`] (trigger `pack_in`) and the sheet is on.
//!   [`Job::Call`]: one of the house (the homemaker first) stands outside the door calling
//!   (trigger `call_out` every [`CALL_EVERY_S`], [`BarkLine::InsideNow`]) while its children
//!   are out; [`Job::Home`]: each child out more than [`OUT_M`] from its door runs home.
//!   [`Job::Tarp`]: each stallholder at its stall sheets its goods ([`TARP_S`]).
//!   [`Job::Sky`]: up to [`SKY_MOST`] others at home stand outside their doors looking up
//!   upwind (param `lookout`, [`BarkLine::StormComing`]) for a while.
//! * **After.** [`CLEAR_S`] after it is over, by day and dry: one of each house with a sheet
//!   on its pile takes it off, and a few at their doors look out ([`BarkLine::SomeBlow`]). A
//!   stall's sheet comes off when its keeper is back at it (trigger `pack_in`). Sheets left on
//!   are taken in the next morning.
//!
//! Story words: `storm_coming` (amount = the households making ready), `storm_over`.

use std::collections::HashMap;

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::chores::Yard;
use crate::days::{Activity, Around, Want};

/// Thunder (`WeatherState::storm`) at which a storm is brewing, and under which it is over.
pub const BREW_STORM: f32 = 0.3;
pub const CALM_STORM: f32 = 0.12;
/// Wind (m/s) that is a gale, and under which it has dropped.
pub const GALE_MPS: f32 = 12.0;
pub const CALM_WIND: f32 = 8.0;
/// After it is over this long (s), the sheets come off.
pub const CLEAR_S: f64 = 90.0;
/// Sheeting a woodpile, a stall's goods (s).
pub const COVER_S: f64 = 4.5;
pub const TARP_S: f64 = 4.0;
/// Calling the children in: every so often (s), and at most this long (s).
pub const CALL_EVERY_S: f64 = 3.5;
pub const CALL_MOST_S: f64 = 45.0;
/// The caller stays at the door at least this long (s), the children in or not.
pub const CALL_LEAST_S: f64 = 8.0;
/// A child further than this from its door (m) is out.
pub const OUT_M: f64 = 6.0;
/// Grown-ups further than this from home (m) are not sent to it.
pub const NEAR_HOME_M: f64 = 40.0;
/// Watching the sky: at most this many, for this long (s).
pub const SKY_MOST: usize = 3;
pub const SKY_S: [f64; 2] = [8.0, 13.0];
/// Gives up getting to a job after this (s).
pub const GOING_MOST_S: f64 = 50.0;
/// The hours of day (for the after).
pub const DAY_H: [f64; 2] = [6.5, 20.5];

/// The params the storm drives.
const PARAMS: [&str; 1] = ["lookout"];

/// A resident as the storm sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Folk {
    pub who: Entity,
    pub pos: DVec3,
    /// Its home room (the household).
    pub home: String,
    pub homemaker: bool,
    pub child: bool,
    /// Out of doors.
    pub out: bool,
    /// Asleep, on watch, at prayer or caught up in something else.
    pub kept: bool,
    /// Not alarmed, frightened, mourning or the like.
    pub calm: bool,
    /// Far from the players (nobody to see it).
    pub far: bool,
}

/// A stall with its keeper at it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stall {
    pub keeper: Entity,
    pub at: DVec3,
    /// The keeper's facing (toward the customers).
    pub facing: DVec3,
}

impl Stall {
    /// Where its goods lie, under the sheet: on the counter at the keeper's back.
    fn goods(&self) -> DVec3 {
        self.at - self.facing * 0.9
    }
}

/// A job as the storm brews or after.
#[derive(Debug, Clone, PartialEq)]
pub enum Job {
    /// Sheeting the household's woodpile.
    Cover { home: String },
    /// Taking the sheet off after.
    Uncover { home: String },
    /// At the door calling the children in.
    Call { home: String, next: f64 },
    /// A child running home to its door.
    Home { home: String },
    /// Sheeting a stall's goods.
    Tarp { stall: Stall },
    /// Outside the door looking at the sky, until then; `after`: it has blown over.
    Sky { until: f64, after: bool },
}

/// One at a job.
#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    pub who: Entity,
    pub job: Job,
    /// Where it stands for it, and the way it faces there.
    pub at: DVec3,
    pub face: DVec3,
    pub since: f64,
    /// Got there and at it since.
    pub began: Option<f64>,
}

/// The town's storm.
#[derive(Resource, Debug, Default)]
pub struct Storm {
    /// Make nothing ready (films' before, a scene that keeps its own weather).
    pub quiet: bool,
    /// A storm is brewing or blowing now.
    pub brewing: bool,
    /// When it brewed up, and when it was over.
    pub since: f64,
    pub over_at: Option<f64>,
    /// The after has been seen to; the jobs are to be handed out; it is to be told over.
    after: bool,
    jobs_due: bool,
    over_due: bool,
    /// The way the wind blows (flat, unit).
    pub wind: DVec3,
    pub tasks: Vec<Task>,
    /// Sheets on: woodpiles (home, entity), stalls (goods, entity).
    pub piles: Vec<(String, Entity)>,
    pub stalls: Vec<(DVec3, Entity)>,
    pub(crate) said: Vec<(Entity, DVec3, BarkLine)>,
    pub(crate) triggers: Vec<(Entity, &'static str)>,
    left: Vec<Entity>,
    now: f64,
    /// The pile sheets to draw (home, pile middle, the way out of the wall), and the stall
    /// sheets (goods, facing); entities to take away.
    draw_piles: Vec<(String, DVec3, DVec3)>,
    draw_stalls: Vec<(DVec3, DVec3)>,
    undraw: Vec<Entity>,
}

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

fn right(out: DVec3) -> DVec3 {
    DVec3::new(-out.z, 0.0, out.x)
}

impl Storm {
    pub fn busy(&self, who: Entity) -> bool {
        self.tasks.iter().any(|t| t.who == who)
    }

    pub fn of(&self, who: Entity) -> Option<&Task> {
        self.tasks.iter().find(|t| t.who == who)
    }

    pub(crate) fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    /// The weather this step: whether a storm is brewing (with some give either way).
    pub fn watch(&mut self, storm: f32, wind: Vec3, now: f64) {
        let speed = wind.length();
        let flat_wind = wind.as_dvec3().with_y(0.0);
        if flat_wind.length() > 0.5 {
            self.wind = flat_wind.normalize();
        }
        if self.quiet {
            self.brewing = false;
            return;
        }
        if !self.brewing && (storm >= BREW_STORM || speed >= GALE_MPS) {
            self.brewing = true;
            self.since = now;
            self.over_at = None;
            self.after = false;
            self.jobs_due = true;
        } else if self.brewing && storm < CALM_STORM && speed < CALM_WIND {
            self.brewing = false;
            self.over_at = Some(now);
            self.over_due = true;
        }
    }
}

impl Storm {
    /// One step: the jobs handed out as it brews and after it has blown over, and each one
    /// seen to. `piles_out`: the town keeps woodpiles by its doors; `dry`: not raining.
    #[allow(clippy::too_many_arguments)]
    pub fn tend(
        &mut self,
        folk: &[Folk],
        yards: &HashMap<String, Option<Yard>>,
        piles_out: bool,
        stalls: &[Stall],
        dry: bool,
        hour: f64,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        self.now = now;
        self.triggers.clear();
        if self.quiet {
            for t in std::mem::take(&mut self.tasks) {
                self.left.push(t.who);
            }
            self.jobs_due = false;
            self.over_due = false;
            return;
        }
        if self.jobs_due {
            self.jobs_due = false;
            // Whatever was going on after the last one gives way to this.
            for t in std::mem::take(&mut self.tasks) {
                self.left.push(t.who);
            }
            let n = self.hand_out(folk, yards, piles_out, stalls, now);
            events.push(StoryEvent {
                kind: "storm_coming".into(),
                amount: n as f64,
                ..Default::default()
            });
        }
        if self.over_due {
            self.over_due = false;
            // Those still making ready go in; the sheets stay on till it has cleared.
            let keep: Vec<Task> = std::mem::take(&mut self.tasks)
                .into_iter()
                .filter(|t| {
                    let stay =
                        matches!(t.job, Job::Cover { .. } | Job::Tarp { .. }) && t.began.is_some();
                    if !stay {
                        self.left.push(t.who);
                    }
                    stay
                })
                .collect();
            self.tasks = keep;
            events.push(StoryEvent {
                kind: "storm_over".into(),
                ..Default::default()
            });
        }
        let day = (DAY_H[0]..DAY_H[1]).contains(&hour);
        if !self.brewing
            && !self.after
            && dry
            && day
            && self.over_at.is_some_and(|t| now - t >= CLEAR_S)
        {
            self.after = true;
            self.after_jobs(folk, yards, now);
        }
        // Sheets off the stalls whose keepers are back at them, once it has cleared.
        if !self.brewing && self.over_at.is_some_and(|t| now - t >= CLEAR_S) {
            let mut off = Vec::new();
            for (i, (goods, _)) in self.stalls.iter().enumerate() {
                if let Some(s) = stalls.iter().find(|s| {
                    flat(s.goods(), *goods) < 0.4 && flat(s.at, folk_pos(folk, s.keeper)) < 1.5
                }) {
                    self.triggers.push((s.keeper, "pack_in"));
                    off.push(i);
                }
            }
            for i in off.into_iter().rev() {
                let (_, e) = self.stalls.remove(i);
                self.undraw.push(e);
            }
        }
        // Any left on are taken in first thing.
        if !self.brewing && (DAY_H[0]..DAY_H[0] + 0.5).contains(&hour) && self.tasks.is_empty() {
            let piles = self.piles.drain(..).map(|p| p.1);
            let stalls = self.stalls.drain(..).map(|s| s.1);
            self.undraw.extend(piles.chain(stalls).collect::<Vec<_>>());
        }
        self.step(folk, now);
    }

    /// The jobs as it brews; the households making ready.
    fn hand_out(
        &mut self,
        folk: &[Folk],
        yards: &HashMap<String, Option<Yard>>,
        piles_out: bool,
        stalls: &[Stall],
        now: f64,
    ) -> usize {
        let free = |f: &Folk| !f.kept && f.calm && !f.far;
        let mut taken: Vec<Entity> = Vec::new();
        // The stallholders at their stalls.
        for s in stalls {
            let Some(f) = folk.iter().find(|f| f.who == s.keeper) else {
                continue;
            };
            if !f.calm || f.far || flat(f.pos, s.at) > 2.0 {
                continue;
            }
            if self.stalls.iter().any(|(g, _)| flat(*g, s.goods()) < 0.4) {
                continue;
            }
            taken.push(s.keeper);
            self.tasks.push(Task {
                who: s.keeper,
                job: Job::Tarp { stall: *s },
                at: s.at,
                face: -s.facing,
                since: now,
                began: None,
            });
        }
        let mut homes: Vec<(&String, &Yard)> = yards
            .iter()
            .filter_map(|(h, y)| y.as_ref().map(|y| (h, y)))
            .collect();
        homes.sort_by(|a, b| a.0.cmp(b.0));
        let mut ready = 0;
        for (home, yard) in &homes {
            let mut busy = false;
            // The children out.
            let kids: Vec<&Folk> = folk
                .iter()
                .filter(|f| &&f.home == home && f.child && f.out && free(f))
                .filter(|f| flat(f.pos, yard.door) > OUT_M)
                .filter(|f| !taken.contains(&f.who))
                .collect();
            let mut adults: Vec<&Folk> = folk
                .iter()
                .filter(|f| &&f.home == home && !f.child && free(f))
                .filter(|f| flat(f.pos, yard.door) < NEAR_HOME_M)
                .filter(|f| !taken.contains(&f.who))
                .collect();
            adults.sort_by(|a, b| {
                flat(a.pos, yard.door)
                    .total_cmp(&flat(b.pos, yard.door))
                    .then(a.who.cmp(&b.who))
            });
            if !kids.is_empty() {
                let caller = adults
                    .iter()
                    .position(|a| a.homemaker)
                    .or((!adults.is_empty()).then_some(0));
                if let Some(c) = caller {
                    let a = adults.remove(c);
                    taken.push(a.who);
                    self.tasks.push(Task {
                        who: a.who,
                        job: Job::Call {
                            home: (*home).clone(),
                            next: 0.0,
                        },
                        at: yard.door + yard.out * 0.6,
                        face: yard.out,
                        since: now,
                        began: None,
                    });
                }
                for k in kids {
                    taken.push(k.who);
                    self.tasks.push(Task {
                        who: k.who,
                        job: Job::Home {
                            home: (*home).clone(),
                        },
                        at: yard.door,
                        face: -yard.out,
                        since: now,
                        began: None,
                    });
                }
                busy = true;
            }
            if piles_out
                && let Some(s) = yard.pile
                && !self.piles.iter().any(|p| &p.0 == *home)
                && !adults.is_empty()
            {
                let a = adults.remove(0);
                let [pile, _, stand] = Yard::wood(yard.door, yard.out, s);
                // At the pile's front, between it and the block.
                let at = pile.lerp(stand, 0.55);
                taken.push(a.who);
                self.tasks.push(Task {
                    who: a.who,
                    job: Job::Cover {
                        home: (*home).clone(),
                    },
                    at,
                    face: toward(at, pile),
                    since: now,
                    began: None,
                });
                busy = true;
            }
            if busy {
                ready += 1;
            }
        }
        self.sky(folk, &homes, &taken, false, now);
        ready
    }

    /// A few at their doors looking out at the weather (`after`: it has blown over).
    fn sky(
        &mut self,
        folk: &[Folk],
        homes: &[(&String, &Yard)],
        taken: &[Entity],
        after: bool,
        now: f64,
    ) {
        let mut lookers: Vec<(u64, &Folk, &Yard)> = folk
            .iter()
            .filter(|f| !f.child && !f.kept && f.calm && !f.far && !taken.contains(&f.who))
            .filter(|f| !self.busy(f.who))
            .filter_map(|f| {
                let (_, y) = homes.iter().find(|(h, _)| **h == f.home)?;
                (flat(f.pos, y.door) < 14.0).then_some((
                    mix(("sky", self.since.to_bits(), f.home.as_str(), after)),
                    f,
                    *y,
                ))
            })
            .collect();
        lookers.sort_by_key(|l| (l.0, l.1.who));
        let mut homes_seen: Vec<&str> = Vec::new();
        for (h, f, y) in lookers {
            if homes_seen.len() >= SKY_MOST {
                break;
            }
            if homes_seen.contains(&f.home.as_str()) {
                continue;
            }
            homes_seen.push(&f.home);
            let side = if h % 2 == 0 { 0.5 } else { -0.5 };
            let at = y.door + y.out * 1.4 + right(y.out) * side;
            // Facing the way the weather comes from, as far as the door lets it.
            let up = -self.wind;
            let face = if up.dot(y.out) > -0.2 {
                up.normalize_or(y.out)
            } else {
                (y.out + up * 0.4).normalize_or(y.out)
            };
            self.tasks.push(Task {
                who: f.who,
                job: Job::Sky {
                    until: f64::INFINITY,
                    after,
                },
                at,
                face,
                since: now,
                began: None,
            });
        }
    }

    /// After it has blown over: the sheets off the piles, a few looking out.
    fn after_jobs(&mut self, folk: &[Folk], yards: &HashMap<String, Option<Yard>>, now: f64) {
        let mut homes: Vec<(&String, &Yard)> = yards
            .iter()
            .filter_map(|(h, y)| y.as_ref().map(|y| (h, y)))
            .collect();
        homes.sort_by(|a, b| a.0.cmp(b.0));
        let mut taken: Vec<Entity> = Vec::new();
        for (home, _) in self.piles.clone() {
            let Some((_, y)) = homes.iter().find(|(h, _)| **h == home) else {
                continue;
            };
            let Some(s) = y.pile else {
                continue;
            };
            let Some(a) = folk
                .iter()
                .filter(|f| f.home == home && !f.child && !f.kept && f.calm && !f.far)
                .filter(|f| flat(f.pos, y.door) < NEAR_HOME_M)
                .min_by(|a, b| {
                    flat(a.pos, y.door)
                        .total_cmp(&flat(b.pos, y.door))
                        .then(a.who.cmp(&b.who))
                })
            else {
                continue;
            };
            let [pile, _, stand] = Yard::wood(y.door, y.out, s);
            let at = pile.lerp(stand, 0.55);
            taken.push(a.who);
            self.tasks.push(Task {
                who: a.who,
                job: Job::Uncover { home },
                at,
                face: toward(at, pile),
                since: now,
                began: None,
            });
        }
        self.sky(folk, &homes, &taken, true, now);
    }

    /// Each at its job.
    fn step(&mut self, folk: &[Folk], now: f64) {
        let mut tasks = std::mem::take(&mut self.tasks);
        let homes_out: Vec<String> = tasks
            .iter()
            .filter_map(|t| match &t.job {
                Job::Home { home } => Some(home.clone()),
                _ => None,
            })
            .collect();
        let mut spoke_sky = false;
        tasks.retain_mut(|t| {
            let Some(f) = folk.iter().find(|f| f.who == t.who) else {
                return false;
            };
            if !f.calm || f.kept {
                self.left.push(t.who);
                return false;
            }
            let there = flat(f.pos, t.at)
                < if matches!(t.job, Job::Home { .. }) {
                    1.4
                } else {
                    0.9
                };
            if t.began.is_none() {
                if !there {
                    if now - t.since > GOING_MOST_S {
                        self.left.push(t.who);
                        return false;
                    }
                    return true;
                }
                t.began = Some(now);
                match &mut t.job {
                    Job::Cover { .. } | Job::Uncover { .. } | Job::Tarp { .. } => {
                        self.triggers.push((t.who, "pack_in"));
                    }
                    Job::Call { next, .. } => {
                        *next = now;
                        self.said.push((t.who, f.pos, BarkLine::InsideNow));
                    }
                    Job::Home { .. } => {
                        self.left.push(t.who);
                        return false;
                    }
                    Job::Sky { until, after } => {
                        *until = now + between(mix(("sky_s", t.who.to_bits())), SKY_S);
                        if !spoke_sky && !self.said.iter().any(|s| s.0 == t.who) {
                            spoke_sky = true;
                            let line = if *after {
                                BarkLine::SomeBlow
                            } else {
                                BarkLine::StormComing
                            };
                            self.said.push((t.who, f.pos, line));
                        }
                    }
                }
            }
            let began = t.began.unwrap_or(now);
            let done = match &mut t.job {
                Job::Cover { home } => {
                    let done = now - began >= COVER_S;
                    if done && !self.piles.iter().any(|p| &p.0 == home) {
                        self.draw_piles.push((home.clone(), t.at, t.face));
                    }
                    done
                }
                Job::Uncover { home } => {
                    let done = now - began >= COVER_S;
                    if done && let Some(i) = self.piles.iter().position(|p| &p.0 == home) {
                        let (_, e) = self.piles.remove(i);
                        self.undraw.push(e);
                    }
                    done
                }
                Job::Tarp { stall } => {
                    let done = now - began >= TARP_S;
                    if done {
                        self.draw_stalls.push((stall.goods(), stall.facing));
                    }
                    done
                }
                Job::Call { home, next } => {
                    let waiting = homes_out.contains(home);
                    if waiting && now >= *next {
                        self.triggers.push((t.who, "call_out"));
                        *next = now + CALL_EVERY_S;
                    }
                    (!waiting && now - began > CALL_LEAST_S) || now - began > CALL_MOST_S
                }
                Job::Home { .. } => true,
                Job::Sky { until, .. } => now >= *until,
            };
            if done {
                self.left.push(t.who);
            }
            !done
        });
        self.tasks = tasks;
    }

    /// Where one at a job goes and how it stands.
    pub fn goal_of(&self, who: Entity) -> Option<StormGoal> {
        let t = self.of(who)?;
        let up = self.wind * -30.0 + DVec3::Y * 18.0;
        let (run, lookout, look) = match &t.job {
            Job::Cover { .. } | Job::Tarp { .. } | Job::Call { .. } | Job::Home { .. } => {
                (true, false, None)
            }
            Job::Uncover { .. } => (false, false, None),
            Job::Sky { .. } => (false, t.began.is_some(), Some(t.at + up)),
        };
        Some(StormGoal {
            at: t.at,
            face: t.face,
            run,
            lookout,
            look,
        })
    }

    /// Held on its place once there (a child running home is not).
    pub fn held(&self, who: Entity, pos: DVec3) -> Option<(DVec3, DVec3)> {
        let t = self.of(who)?;
        (!matches!(t.job, Job::Home { .. }) && flat(pos, t.at) < 0.8).then_some((t.at, t.face))
    }

    /// The sheets put on and taken off this step.
    pub(crate) fn show(&mut self, commands: &mut Commands) {
        for e in self.undraw.drain(..) {
            if let Ok(mut ec) = commands.get_entity(e) {
                ec.despawn();
            }
        }
        for (home, at, face) in std::mem::take(&mut self.draw_piles) {
            // The pile's middle is where the job's place looks to.
            let e = draw_pile_sheet(commands, at, face, &home);
            self.piles.push((home, e));
        }
        for (goods, facing) in std::mem::take(&mut self.draw_stalls) {
            let e = draw_stall_sheet(commands, goods, facing);
            self.stalls.push((goods, e));
        }
    }
}

fn folk_pos(folk: &[Folk], who: Entity) -> DVec3 {
    folk.iter()
        .find(|f| f.who == who)
        .map_or(DVec3::splat(f64::INFINITY), |f| f.pos)
}

/// What one at a storm job wants this step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StormGoal {
    pub at: DVec3,
    pub face: DVec3,
    pub run: bool,
    /// The hand up shading the eyes, looking at the sky.
    pub lookout: bool,
    pub look: Option<DVec3>,
}

fn canvas() -> StandardMaterial {
    // Tarred sailcloth, dark and dull with wet.
    StandardMaterial::hex(0x4a4436).with_roughness(0.7)
}

fn sheet(commands: &mut Commands, root: Entity, size: [f32; 3], at: DVec3, rot: Quat) {
    commands.spawn((
        Transform {
            translation: at,
            rotation: rot,
            ..Default::default()
        },
        MeshRenderer::new(Shape::Cuboid { size }, canvas()),
        ChildOf(root),
    ));
}

fn stone(commands: &mut Commands, root: Entity, at: DVec3, r: f32) {
    commands.spawn((
        Transform::from_translation(at),
        MeshRenderer::new(
            Shape::Sphere {
                radius: r,
                segments: 8,
            },
            StandardMaterial::hex(0x7d7a72).with_roughness(0.95),
        ),
        ChildOf(root),
    ));
}

/// The sheet over a woodpile: over the top and down the front and ends, weighted with
/// stones, a rope over it. `stand` is where the coverer stood, `face` toward the pile.
fn draw_pile_sheet(commands: &mut Commands, stand: DVec3, face: DVec3, home: &str) -> Entity {
    // The pile's middle (see `Yard::wood`): the coverer stood 0.55 of the way from it to the
    // chopper's stand, 1.0 m (0.55 * (BLOCK_OUT + STAND_OUT - PILE_DEEP/2 - 0.05)) out.
    let reach = 0.55
        * (crate::chores::BLOCK_OUT_M + crate::chores::STAND_OUT_M
            - crate::chores::PILE_DEEP_M * 0.5
            - 0.05);
    let mid = stand + face * reach;
    // Local: Z out of the wall (toward the coverer), X along it.
    let out = -face;
    let rot = Quat::from_rotation_arc(Vec3::Z, out.as_vec3().with_y(0.0).normalize_or(Vec3::Z));
    let root = commands
        .spawn((
            Name::new(format!("sheet over the woodpile of {home}")),
            Transform {
                translation: DVec3::new(mid.x, stand.y, mid.z),
                rotation: rot,
                ..Default::default()
            },
        ))
        .id();
    let top = 0.84;
    let (w, d) = (1.42_f32, 0.64_f32);
    // The top, sagging a little to the front, and the front skirt hung slanting out.
    sheet(
        commands,
        root,
        [w, 0.025, d],
        DVec3::new(0.0, top, 0.0),
        Quat::from_rotation_x(0.06),
    );
    sheet(
        commands,
        root,
        [w, 0.62, 0.025],
        DVec3::new(0.0, top - 0.31, d as f64 * 0.5 + 0.05),
        Quat::from_rotation_x(-0.16),
    );
    // The ends, down to the ground.
    for s in [-1.0, 1.0] {
        sheet(
            commands,
            root,
            [0.025, 0.7, d],
            DVec3::new(s * (w as f64 * 0.5 + 0.01), top - 0.36, 0.02),
            Quat::from_rotation_z(s as f32 * 0.05),
        );
    }
    // Stones on the top and at the skirt's foot, a rope over the middle.
    let h = mix(("pile_sheet", home));
    for (i, x) in [-0.5, 0.0, 0.5].into_iter().enumerate() {
        let r = 0.07 + ((h >> (i * 4)) % 4) as f32 * 0.012;
        stone(commands, root, DVec3::new(x, top + 0.06, -0.05), r);
        stone(
            commands,
            root,
            DVec3::new(x * 1.1, 0.07, d as f64 * 0.5 + 0.22),
            r + 0.02,
        );
    }
    commands.spawn((
        Transform::from_translation(DVec3::new(0.0, top + 0.02, 0.05)),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [0.025, 0.02, d + 0.1],
            },
            StandardMaterial::hex(0xb59b6a).with_roughness(0.9),
        ),
        ChildOf(root),
    ));
    root
}

/// The sheet thrown over a stall's counter and goods: a humped cloth to the ground, weighted
/// at the corners.
fn draw_stall_sheet(commands: &mut Commands, goods: DVec3, facing: DVec3) -> Entity {
    let rot = Quat::from_rotation_arc(Vec3::Z, facing.as_vec3().with_y(0.0).normalize_or(Vec3::Z));
    let root = commands
        .spawn((
            Name::new("sheet over a stall's goods"),
            Transform {
                translation: goods,
                rotation: rot,
                ..Default::default()
            },
        ))
        .id();
    let (w, d, hgt) = (2.3_f32, 1.0_f32, 0.98);
    // The goods under it, as a hump: the top, a ridge along it, the sides down.
    sheet(
        commands,
        root,
        [w, 0.03, d * 0.8],
        DVec3::new(0.0, hgt, 0.0),
        Quat::IDENTITY,
    );
    sheet(
        commands,
        root,
        [w * 0.8, 0.06, 0.22],
        DVec3::new(0.0, hgt + 0.06, 0.0),
        Quat::IDENTITY,
    );
    for s in [-1.0, 1.0] {
        sheet(
            commands,
            root,
            [w, hgt as f32 + 0.02, 0.03],
            DVec3::new(0.0, hgt * 0.5, s * d as f64 * 0.47),
            Quat::from_rotation_x(-(s as f32) * 0.12),
        );
        sheet(
            commands,
            root,
            [0.03, hgt as f32 + 0.02, d * 0.95],
            DVec3::new(s * w as f64 * 0.5, hgt * 0.5, 0.0),
            Quat::from_rotation_z(s as f32 * 0.08),
        );
    }
    for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        stone(
            commands,
            root,
            DVec3::new(
                x * (w as f64 * 0.5 + 0.12),
                0.08,
                z * (d as f64 * 0.5 + 0.1),
            ),
            0.09,
        );
    }
    root
}

/// The anim parameters back to none.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    if let Some(an) = anim {
        for p in PARAMS {
            if an.values.get(p).copied().unwrap_or(0.0) != 0.0 {
                an.set(p, 0.0);
            }
        }
    }
}

/// What one making ready for a storm wants this step.
pub(crate) fn storm_want(
    s: &Storm,
    a: &Around,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let g = s.goal_of(a.me)?;
    if let Some(an) = anim {
        let v = if g.lookout { 1.0 } else { 0.0 };
        if an.values.get("lookout").copied().unwrap_or(0.0) != v {
            an.set("lookout", v);
        }
    }
    Some(Want {
        activity: Activity::Storm,
        at: Some(g.at),
        facing: Some(g.face.as_vec3()),
        look: g.look,
        run: g.run,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(n: u32) -> Entity {
        Entity::from_raw_u32(n).unwrap()
    }

    fn yards() -> HashMap<String, Option<Yard>> {
        (0..3)
            .map(|k| {
                (
                    format!("house{k}"),
                    Some(Yard {
                        door: DVec3::new(k as f64 * 8.0, 0.0, 0.0),
                        out: DVec3::Z,
                        pile: Some(1.0),
                    }),
                )
            })
            .collect()
    }

    fn folk() -> Vec<Folk> {
        let mut v = Vec::new();
        for k in 0..3u32 {
            let x = k as f64 * 8.0;
            v.push(Folk {
                who: e(10 + k),
                pos: DVec3::new(x + 1.0, 0.0, 2.0),
                home: format!("house{k}"),
                homemaker: true,
                child: false,
                out: true,
                kept: false,
                calm: true,
                far: false,
            });
            v.push(Folk {
                who: e(20 + k),
                pos: DVec3::new(x - 1.0, 0.0, 3.0),
                home: format!("house{k}"),
                homemaker: false,
                child: false,
                out: true,
                kept: false,
                calm: true,
                far: false,
            });
        }
        // A child of house1 playing up the street.
        v.push(Folk {
            who: e(31),
            pos: DVec3::new(8.0, 0.0, 20.0),
            home: "house1".into(),
            homemaker: false,
            child: true,
            out: true,
            kept: false,
            calm: true,
            far: false,
        });
        v
    }

    /// Walks each one with a job straight to it.
    fn walk(s: &Storm, folk: &mut [Folk], dt: f64) {
        for f in folk.iter_mut() {
            if let Some(g) = s.goal_of(f.who) {
                let d = (g.at - f.pos).with_y(0.0);
                let step = if g.run { 4.0 } else { 1.4 } * dt;
                f.pos += d.clamp_length_max(step);
            }
        }
    }

    #[test]
    fn as_a_storm_brews_the_piles_are_sheeted_the_children_called_in_and_the_stalls_covered() {
        let mut s = Storm::default();
        let ys = yards();
        let mut fk = folk();
        let keeper = Folk {
            who: e(40),
            pos: DVec3::new(30.0, 0.0, 10.0),
            home: "elsewhere".into(),
            homemaker: false,
            child: false,
            out: true,
            kept: false,
            calm: true,
            far: false,
        };
        fk.push(keeper);
        let stalls = [Stall {
            keeper: e(40),
            at: DVec3::new(30.0, 0.0, 10.0),
            facing: DVec3::X,
        }];
        let mut ev = Vec::new();
        s.watch(0.05, Vec3::new(3.0, 0.0, 0.0), 0.0);
        s.tend(&fk, &ys, true, &stalls, true, 14.0, 0.0, &mut ev);
        assert!(!s.brewing && s.tasks.is_empty());
        s.watch(0.6, Vec3::new(14.0, 0.0, 0.0), 1.0);
        assert!(s.brewing);
        s.tend(&fk, &ys, true, &stalls, false, 14.0, 1.0, &mut ev);
        assert!(
            ev.iter()
                .any(|e| e.kind == "storm_coming" && e.amount == 3.0)
        );
        let covers = s
            .tasks
            .iter()
            .filter(|t| matches!(t.job, Job::Cover { .. }))
            .count();
        assert_eq!(covers, 3);
        assert!(
            s.tasks
                .iter()
                .any(|t| t.who == e(10 + 1) && matches!(t.job, Job::Call { .. }))
        );
        assert!(
            s.tasks
                .iter()
                .any(|t| t.who == e(31) && matches!(t.job, Job::Home { .. }))
        );
        assert!(
            s.tasks
                .iter()
                .any(|t| t.who == e(40) && matches!(t.job, Job::Tarp { .. }))
        );
        let mut calls = 0;
        for k in 0..400 {
            let now = 1.0 + k as f64 * 0.1;
            walk(&s, &mut fk, 0.1);
            s.watch(0.6, Vec3::new(14.0, 0.0, 0.0), now);
            s.tend(&fk, &ys, true, &stalls, false, 14.0, now, &mut ev);
            calls += s.triggers.iter().filter(|t| t.1 == "call_out").count();
            let mut cmds = std::mem::take(&mut s.draw_piles);
            s.piles.extend(cmds.drain(..).map(|(h, _, _)| (h, e(900))));
            let mut st = std::mem::take(&mut s.draw_stalls);
            s.stalls.extend(st.drain(..).map(|(g, _)| (g, e(901))));
        }
        assert_eq!(s.piles.len(), 3, "every woodpile sheeted");
        assert_eq!(s.stalls.len(), 1, "the stall's goods sheeted");
        assert!(calls >= 1, "the child was called in");
        assert!(
            flat(fk[6].pos, DVec3::new(8.0, 0.0, 0.0)) < 1.5,
            "the child ran home"
        );
        assert!(s.tasks.is_empty(), "all done and gone in: {:?}", s.tasks);
        // It blows over; once clear the sheets come off.
        s.watch(0.0, Vec3::new(2.0, 0.0, 0.0), 50.0);
        assert!(!s.brewing);
        s.tend(&fk, &ys, true, &stalls, true, 14.0, 50.0, &mut ev);
        assert!(ev.iter().any(|e| e.kind == "storm_over"));
        for k in 0..1500 {
            let now = 50.0 + k as f64 * 0.1;
            walk(&s, &mut fk, 0.1);
            s.watch(0.0, Vec3::new(2.0, 0.0, 0.0), now);
            s.tend(&fk, &ys, true, &stalls, true, 14.0, now, &mut ev);
            s.undraw.clear();
        }
        assert!(s.piles.is_empty(), "the sheets came off the piles");
        assert!(s.stalls.is_empty(), "the keeper took the stall's sheet off");
    }

    #[test]
    fn those_asleep_or_far_are_left_be_and_a_quiet_storm_makes_nothing_ready() {
        let mut s = Storm::default();
        let ys = yards();
        let mut fk = folk();
        for f in &mut fk {
            f.kept = true;
        }
        let mut ev = Vec::new();
        s.watch(0.8, Vec3::ZERO, 0.0);
        s.tend(&fk, &ys, true, &[], false, 2.0, 0.0, &mut ev);
        assert!(s.tasks.is_empty());
        let mut q = Storm {
            quiet: true,
            ..Default::default()
        };
        q.watch(0.8, Vec3::ZERO, 0.0);
        assert!(!q.brewing);
    }
}
