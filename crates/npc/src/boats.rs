//! Fishing boats: a fisher rows out in the morning, fishes over deep water and rows home with
//! the catch.
//!
//! A game puts a [`FishingBoat`] on the boat's entity: whose it is (a resident's id), the
//! landing on the bank where its fisher steps aboard, and where it lies moored. Its fisher is a
//! resident whose work spot is by the landing (a bench where the nets are mended): once at
//! work there on a dry day with at least [`MIN_TRIP_H`] of the working day left, the fisher
//! steps aboard and rows out, sitting facing the stern as rowers do (animation param `row`).
//!
//! The fishing ground is picked once per trip: open water [`GROUND_DEPTH_M`] deep or more, all
//! round it clear of the shore, reached over water the whole way from the mooring in a
//! straight line, and well apart from where the other boats are fishing. There the fisher
//! turns to the side and fishes (param `fish`): now and then a bite is reeled in (trigger
//! `reel`), one in [`LANDS_ONE_IN`] landed. After one and a half to three hours, before the
//! working day ends, at rain or towards dusk, the fisher rows back, moors, and steps ashore
//! with the catch (story event "boat", place "in", amount the fish): it sells the catch off a
//! board at the landing and hangs its net on a rack ([`crate::catch`]), then goes back to the
//! bench. Once a day.
//!
//! The boat's place is worked out here, on the residents' step, and put on its transform by
//! the fallback mover with the ferries' punts ([`crate::ferry::place_rafts`]).

use bevy_ecs::prelude::*;
use engine_core::math::{DVec2, DVec3, Vec3};
use engine_world::StoryEvent;
use serde::{Deserialize, Serialize};

use crate::ferry::FerryAct;

/// Working day left for a trip to start, game hours.
pub const MIN_TRIP_H: f64 = 1.5;
/// How long a trip fishes, game hours (picked by who and the day).
pub const FISH_H: [f64; 2] = [1.5, 3.0];
/// Back at the mooring this long before the working day ends, game hours.
pub const HOME_BEFORE_H: f64 = 0.5;
/// Depth wanted under a fishing ground, meters.
pub const GROUND_DEPTH_M: f64 = 1.5;
/// Water all round a ground this far out (clear of the shore), meters.
pub const GROUND_CLEAR_M: f64 = 6.0;
/// Depth wanted under the way out, meters (the boat draws little).
pub const WAY_DEPTH_M: f64 = 0.4;
/// One boat's way out at least this far from another's, meters (they don't cross).
pub const WAYS_APART_M: f64 = 4.0;
/// Two boats' grounds at least this far apart, meters.
pub const APART_M: f64 = 15.0;
/// How far out a fisher likes to fish, meters (grounds nearer this are picked first).
pub const LIKES_M: f64 = 60.0;
/// What turning off straight out from the landing counts as, meters per radian (boats fan out
/// ahead rather than cross each other's way).
pub const TURN_M_PER_RAD: f64 = 30.0;
/// The rings of grounds looked at, meters out from the mooring.
pub const RINGS_M: [f64; 7] = [30.0, 45.0, 60.0, 80.0, 100.0, 120.0, 140.0];
/// Directions looked along on each ring.
pub const BEARINGS: usize = 24;
/// The fisher's work spot within this of the landing makes them the boat's, meters.
pub const REACH_M: f64 = 6.0;
/// Stepping aboard or ashore, seconds.
pub const STEP_S: f64 = 1.6;
/// Seconds between bites (picked by who and the bite).
pub const BITE_S: [f64; 2] = [15.0, 45.0];
/// One bite in this many is landed.
pub const LANDS_ONE_IN: u64 = 2;
/// The hours a boat may go out in (dawn to dusk).
pub const OUT_HOURS: [f64; 2] = [4.0, 19.5];
/// Where the fisher sits, meters above the boat's waterline.
pub const SEAT_Y: f64 = 0.25;

/// A fishing boat (on its entity, with a `Transform`).
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FishingBoat {
    /// Whose it is: a resident's id.
    pub owner: String,
    /// On the bank, where the fisher steps aboard and ashore.
    pub landing: DVec3,
    /// On the water, where it lies tied up (its waterline).
    pub mooring: DVec3,
    /// Its heading when moored, radians (bow along -Z turned by this).
    pub moored_yaw: f32,
    /// Rowing speed, m/s.
    pub speed: f32,
    /// Furthest out it goes from the mooring, meters.
    pub reach_m: f64,
}

impl Default for FishingBoat {
    fn default() -> Self {
        Self {
            owner: String::new(),
            landing: DVec3::ZERO,
            mooring: DVec3::ZERO,
            moored_yaw: 0.0,
            speed: 1.5,
            reach_m: 140.0,
        }
    }
}

impl FishingBoat {
    /// `owner`'s boat moored at `mooring`, bow out from the `landing`.
    pub fn at(owner: impl Into<String>, landing: DVec3, mooring: DVec3) -> Self {
        Self {
            owner: owner.into(),
            landing,
            mooring,
            moored_yaw: yaw_to(landing, mooring).unwrap_or(0.0),
            ..Default::default()
        }
    }
}

fn yaw_to(a: DVec3, b: DVec3) -> Option<f32> {
    let d = DVec3::new(b.x - a.x, 0.0, b.z - a.z);
    (d.length() > 0.05).then(|| (-d.x as f32).atan2(-d.z as f32))
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// Whether the way a..b comes within `m` of the way c..d (on the water, flat), leaving out
/// their first few meters off the moorings.
fn ways_meet(a: DVec3, b: DVec3, c: DVec3, d: DVec3, m: f64) -> bool {
    let n = (flat(a, b) / 1.0).ceil().max(1.0) as usize;
    (0..=n).any(|i| {
        let p = a.lerp(b, i as f64 / n as f64);
        if flat(p, a) < 3.0 {
            return false;
        }
        let (cd, cp) = (
            DVec2::new(d.x - c.x, d.z - c.z),
            DVec2::new(p.x - c.x, p.z - c.z),
        );
        let k = (cp.dot(cd) / cd.length_squared().max(1e-9)).clamp(0.0, 1.0);
        let q = c.lerp(d, k);
        flat(q, c) >= 3.0 && flat(p, q) < m
    })
}

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn between(h: u64, [lo, hi]: [f64; 2]) -> f64 {
    lo + (hi - lo) * (h % 10_000) as f64 / 10_000.0
}

/// Where a boat is in its day.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stage {
    Moored,
    Boarding { t0: f64 },
    Out,
    Fishing,
    In,
    Alighting { t0: f64 },
}

impl Stage {
    pub fn name(self) -> &'static str {
        match self {
            Stage::Moored => "moored",
            Stage::Boarding { .. } => "boarding",
            Stage::Out => "out",
            Stage::Fishing => "fishing",
            Stage::In => "in",
            Stage::Alighting { .. } => "alighting",
        }
    }
}

#[derive(Debug, Clone)]
struct Run {
    boat: Entity,
    cfg: FishingBoat,
    fisher: Option<Entity>,
    pos: DVec3,
    yaw: f32,
    stage: Stage,
    /// The day of its last trip.
    day_out: Option<u64>,
    ground: Option<DVec3>,
    until_h: f64,
    next_bite: f64,
    bites: u64,
    catch: u32,
    /// Where the fisher stood when stepping aboard.
    from: Option<DVec3>,
}

impl Run {
    fn seat(&self) -> DVec3 {
        self.pos + DVec3::Y * SEAT_Y
    }
    fn aboard(&self) -> bool {
        !matches!(self.stage, Stage::Moored)
    }
}

/// Who the fisher of a boat is right now ([`Boats::tend`]'s `fisher_of`).
#[derive(Debug, Clone, Copy)]
pub struct Fisher {
    pub who: Entity,
    /// Where its day sends it (its spot).
    pub spot: Option<DVec3>,
    pub pos: DVec3,
    /// Game hours of its working day left (0 when not at work).
    pub work_left_h: f64,
}

/// Every fishing boat's day.
#[derive(Resource, Debug, Default)]
pub struct Boats {
    /// No boat goes out (tests and films that want the water without them).
    pub quiet: bool,
    runs: Vec<Run>,
    /// Ashore this step.
    landed: Vec<Entity>,
    /// Bites this step, for animation triggers: (who, trigger).
    pub(crate) triggers: Vec<(Entity, &'static str)>,
}

impl Boats {
    pub(crate) fn sync<'a>(&mut self, boats: impl Iterator<Item = (Entity, &'a FishingBoat)>) {
        let mut seen = Vec::new();
        for (e, cfg) in boats {
            seen.push(e);
            if let Some(r) = self.runs.iter_mut().find(|r| r.boat == e) {
                r.cfg = cfg.clone();
            } else {
                self.runs.push(Run {
                    boat: e,
                    cfg: cfg.clone(),
                    fisher: None,
                    pos: cfg.mooring,
                    yaw: cfg.moored_yaw,
                    stage: Stage::Moored,
                    day_out: None,
                    ground: None,
                    until_h: 0.0,
                    next_bite: 0.0,
                    bites: 0,
                    catch: 0,
                    from: None,
                });
            }
        }
        self.runs.retain(|r| seen.contains(&r.boat));
    }

    /// Where a boat is and its heading.
    pub fn boat(&self, boat: Entity) -> Option<(DVec3, f32)> {
        self.runs
            .iter()
            .find(|r| r.boat == boat)
            .map(|r| (r.pos, r.yaw))
    }

    /// Where a boat is in its day.
    pub fn stage(&self, boat: Entity) -> Option<Stage> {
        self.runs.iter().find(|r| r.boat == boat).map(|r| r.stage)
    }

    /// Where it is fishing (or went to fish) today.
    pub fn ground(&self, boat: Entity) -> Option<DVec3> {
        self.runs.iter().find(|r| r.boat == boat)?.ground
    }

    /// Where a boat's fisher steps ashore, and where the boat lies moored.
    pub fn berth(&self, boat: Entity) -> Option<(DVec3, DVec3)> {
        self.runs
            .iter()
            .find(|r| r.boat == boat)
            .map(|r| (r.cfg.landing, r.cfg.mooring))
    }

    /// The fish caught this trip (or the last).
    pub fn catch(&self, boat: Entity) -> u32 {
        self.runs
            .iter()
            .find(|r| r.boat == boat)
            .map_or(0, |r| r.catch)
    }

    /// Whether the resident `id` has a boat.
    pub fn owns(&self, id: &str) -> bool {
        self.runs.iter().any(|r| r.cfg.owner == id)
    }

    /// Aboard a boat (or stepping on or off).
    pub fn busy(&self, who: Entity) -> bool {
        self.runs
            .iter()
            .any(|r| r.aboard() && r.fisher == Some(who))
    }

    pub(crate) fn landed(&self, who: Entity) -> bool {
        self.landed.contains(&who)
    }

    /// Picks a fishing ground for `r` (see the module doc), or none.
    fn ground_for(
        r: &Run,
        taken: &[(DVec3, DVec3)],
        day: u64,
        deep: &impl Fn(DVec3) -> Option<(f64, f64)>,
    ) -> Option<DVec3> {
        let depth = |p: DVec3| deep(p).map_or(0.0, |d| d.0);
        let start = r.cfg.mooring;
        let mut best: Option<(f64, DVec3)> = None;
        for ring in RINGS_M.iter().copied().filter(|&m| m <= r.cfg.reach_m) {
            for k in 0..BEARINGS {
                let a = k as f64 / BEARINGS as f64 * std::f64::consts::TAU;
                let p = start + DVec3::new(a.cos(), 0.0, a.sin()) * ring;
                if depth(p) < GROUND_DEPTH_M
                    || taken.iter().any(|t| flat(t.1, p) < APART_M)
                    || taken
                        .iter()
                        .any(|t| ways_meet(start, p, t.0, t.1, WAYS_APART_M))
                    || (0..8).any(|j| {
                        let b = j as f64 / 8.0 * std::f64::consts::TAU;
                        depth(p + DVec3::new(b.cos(), 0.0, b.sin()) * GROUND_CLEAR_M)
                            < WAY_DEPTH_M * 2.0
                    })
                {
                    continue;
                }
                let steps = (ring / 2.0).ceil() as usize;
                // Past the first few meters (the mooring's own shallows), water all the way.
                if (2..=steps).any(|s| depth(start.lerp(p, s as f64 / steps as f64)) < WAY_DEPTH_M)
                {
                    continue;
                }
                let jitter = (mix((&r.cfg.owner, day, k, ring.to_bits())) % 3000) as f64 / 100.0;
                let ahead = heading(r.cfg.moored_yaw).as_dvec3();
                let off = DVec3::new(a.cos(), 0.0, a.sin())
                    .dot(ahead)
                    .clamp(-1.0, 1.0)
                    .acos();
                let score = (ring - LIKES_M).abs() + off * TURN_M_PER_RAD + jitter;
                if best.is_none_or(|b| score < b.0) {
                    best = Some((score, p));
                }
            }
        }
        best.map(|(_, p)| {
            let y = deep(p).map_or(start.y, |d| d.1);
            DVec3::new(p.x, y, p.z)
        })
    }

    /// The boats' step: who goes out, where each boat is, bites, coming home.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tend(
        &mut self,
        now: f64,
        dt: f64,
        hour: f64,
        hour_total: f64,
        day: u64,
        dry: bool,
        fisher_of: impl Fn(&str) -> Option<Fisher>,
        deep: &impl Fn(DVec3) -> Option<(f64, f64)>,
        events: &mut Vec<StoryEvent>,
    ) {
        self.landed.clear();
        self.triggers.clear();
        let daylight = (OUT_HOURS[0]..OUT_HOURS[1]).contains(&hour);
        let mut grounds: Vec<(Entity, DVec3, DVec3)> = self
            .runs
            .iter()
            .filter(|r| r.aboard())
            .filter_map(|r| Some((r.boat, r.cfg.mooring, r.ground?)))
            .collect();
        for i in 0..self.runs.len() {
            let fisher = fisher_of(&self.runs[i].cfg.owner);
            let r = &mut self.runs[i];
            match r.stage {
                Stage::Moored => {
                    let Some(f) = fisher else {
                        continue;
                    };
                    let land = r.cfg.landing;
                    let at_work = f.spot.is_some_and(|s| flat(s, land) < REACH_M)
                        && flat(f.pos, land) < REACH_M;
                    if self.quiet
                        || !dry
                        || !daylight
                        || !at_work
                        || r.day_out == Some(day)
                        || f.work_left_h < MIN_TRIP_H
                    {
                        continue;
                    }
                    r.day_out = Some(day);
                    let taken: Vec<(DVec3, DVec3)> = grounds
                        .iter()
                        .filter(|g| g.0 != r.boat)
                        .map(|g| (g.1, g.2))
                        .collect();
                    let Some(ground) = Self::ground_for(r, &taken, day, deep) else {
                        continue;
                    };
                    r.ground = Some(ground);
                    grounds.push((r.boat, r.cfg.mooring, ground));
                    r.fisher = Some(f.who);
                    r.catch = 0;
                    r.bites = 0;
                    r.from = Some(f.pos);
                    let h = mix((&r.cfg.owner, day, "trip"));
                    r.until_h = (hour_total + between(h, FISH_H))
                        .min(hour_total + f.work_left_h - HOME_BEFORE_H - 0.25);
                    r.stage = Stage::Boarding { t0: now };
                    events.push(StoryEvent {
                        kind: "boat".into(),
                        actor: Some(f.who),
                        target: Some(r.boat),
                        place: "out".into(),
                        ..Default::default()
                    });
                }
                Stage::Boarding { t0 } => {
                    if now - t0 >= STEP_S {
                        r.stage = Stage::Out;
                    }
                }
                Stage::Out | Stage::In => {
                    let out = r.stage == Stage::Out;
                    let to = if out {
                        r.ground.unwrap_or(r.cfg.mooring)
                    } else {
                        r.cfg.mooring
                    };
                    // Called home on the way out.
                    if out && (!dry || !daylight || fisher.is_none() || hour_total >= r.until_h) {
                        r.stage = Stage::In;
                        continue;
                    }
                    let d = DVec3::new(to.x - r.pos.x, 0.0, to.z - r.pos.z);
                    let step = r.cfg.speed as f64 * dt;
                    if let Some(y) = yaw_to(r.pos, to) {
                        r.yaw = y;
                    }
                    if d.length() <= step.max(0.05) {
                        r.pos = to;
                        if out {
                            r.stage = Stage::Fishing;
                            r.next_bite = now + between(mix((&r.cfg.owner, day, 0u64)), BITE_S);
                        } else {
                            r.yaw = r.cfg.moored_yaw;
                            r.stage = Stage::Alighting { t0: now };
                        }
                    } else {
                        let p = r.pos + d / d.length() * step;
                        let y = deep(p).map_or(r.pos.y, |w| w.1);
                        r.pos = DVec3::new(p.x, y, p.z);
                    }
                }
                Stage::Fishing => {
                    // The boat swings a little on its anchor.
                    let base = r
                        .ground
                        .and_then(|g| yaw_to(r.cfg.mooring, g))
                        .unwrap_or(r.yaw);
                    r.yaw = base + 0.25 * (now * 0.08).sin() as f32;
                    if !dry || !daylight || fisher.is_none() || hour_total >= r.until_h {
                        r.stage = Stage::In;
                        continue;
                    }
                    if now >= r.next_bite
                        && let Some(who) = r.fisher
                    {
                        r.bites += 1;
                        self.triggers.push((who, "reel"));
                        if mix((&r.cfg.owner, day, r.bites, "lands")).is_multiple_of(LANDS_ONE_IN) {
                            r.catch += 1;
                            events.push(StoryEvent {
                                kind: "catch".into(),
                                actor: Some(who),
                                target: Some(r.boat),
                                item: "fish".into(),
                                place: "boat".into(),
                                amount: 1.0,
                            });
                        }
                        r.next_bite = now + between(mix((&r.cfg.owner, day, r.bites + 1)), BITE_S);
                    }
                }
                Stage::Alighting { t0 } => {
                    if now - t0 >= STEP_S {
                        r.stage = Stage::Moored;
                        if let Some(who) = r.fisher.take() {
                            self.landed.push(who);
                            events.push(StoryEvent {
                                kind: "boat".into(),
                                actor: Some(who),
                                target: Some(r.boat),
                                place: "in".into(),
                                item: "fish".into(),
                                amount: r.catch as f64,
                            });
                        }
                    }
                }
            }
        }
    }

    /// What `who` does about its boat this step, if anything, and the animation param it holds
    /// (`row`, `fish`, or none).
    pub(crate) fn act(&mut self, who: Entity, now: f64) -> Option<(FerryAct, &'static str)> {
        let r = self.runs.iter().find(|r| r.fisher == Some(who))?;
        let seat = r.seat();
        let land = r.cfg.landing;
        Some(match r.stage {
            Stage::Moored => return None,
            Stage::Boarding { t0 } => {
                let from = r.from.unwrap_or(land);
                let k = ((now - t0) / STEP_S).clamp(0.0, 1.0);
                (
                    FerryAct::Held {
                        at: from.lerp(seat, k),
                        yaw: yaw_to(from, seat).unwrap_or(r.yaw),
                        walk: k < 1.0,
                        haul: false,
                    },
                    "",
                )
            }
            // Rowing: facing the stern.
            Stage::Out | Stage::In => (
                FerryAct::Held {
                    at: seat,
                    yaw: r.yaw + std::f32::consts::PI,
                    walk: false,
                    haul: false,
                },
                "row",
            ),
            // Fishing over the side, away from home.
            Stage::Fishing => (
                FerryAct::Held {
                    at: seat,
                    yaw: r.yaw - std::f32::consts::FRAC_PI_2,
                    walk: false,
                    haul: false,
                },
                "fish",
            ),
            Stage::Alighting { t0 } => {
                let k = ((now - t0) / STEP_S).clamp(0.0, 1.0);
                (
                    FerryAct::Held {
                        at: seat.lerp(land, k),
                        yaw: yaw_to(seat, land).unwrap_or(r.yaw),
                        walk: true,
                        haul: false,
                    },
                    "",
                )
            }
        })
    }
}

/// Facing for a heading (bow along -Z turned by `yaw`).
pub fn heading(yaw: f32) -> Vec3 {
    Vec3::new(-yaw.sin(), 0.0, -yaw.cos())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ground_is_deep_water_clear_of_the_shore_and_reached_over_water() {
        // Sea beyond z 5, shelving to 3 m deep by z 20.
        let deep = |p: DVec3| (p.z > 5.0).then(|| (((p.z - 5.0) / 5.0).min(3.0), 0.0));
        let cfg = FishingBoat::at(
            "npc.f",
            DVec3::new(0.0, 0.0, 3.0),
            DVec3::new(0.0, 0.0, 6.5),
        );
        let r = Run {
            boat: Entity::PLACEHOLDER,
            cfg,
            fisher: None,
            pos: DVec3::ZERO,
            yaw: 0.0,
            stage: Stage::Moored,
            day_out: None,
            ground: None,
            until_h: 0.0,
            next_bite: 0.0,
            bites: 0,
            catch: 0,
            from: None,
        };
        let g = Boats::ground_for(&r, &[], 1, &deep).expect("a ground");
        assert!(g.z > 5.0 + GROUND_CLEAR_M, "clear of the shore: {g:.1}");
        assert!(deep(g).unwrap().0 >= GROUND_DEPTH_M);
        let d = flat(g, DVec3::new(0.0, 0.0, 6.5));
        assert!((30.0..=140.0).contains(&d));
        // Another boat's ground is left to it.
        // Another boat moored 9 m along, fishing just ahead of this one: its ground and its
        // way out are left to it.
        let (m, o) = (DVec3::new(9.0, 0.0, 6.5), DVec3::new(0.0, 0.0, 6.5));
        let theirs = (m, DVec3::new(-2.0, 0.0, 66.0));
        let h = Boats::ground_for(&r, &[theirs], 1, &deep).unwrap();
        assert!(flat(theirs.1, h) >= APART_M);
        assert!(!ways_meet(o, h, theirs.0, theirs.1, WAYS_APART_M));
        assert!(ways_meet(
            o,
            DVec3::new(10.0, 0.0, 66.0),
            theirs.0,
            theirs.1,
            WAYS_APART_M
        ));
        // No water: no trip.
        assert!(Boats::ground_for(&r, &[], 1, &|_| None).is_none());
    }
}
