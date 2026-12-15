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
//! **At the quay.** A moored boat lies with its rope made fast to a bollard on the quay edge
//! (the game's [`FishingBoat::bollard`], or one put beside the landing and drawn here). Going
//! out, the fisher casts the rope off and coils it (param `coil_rope`) before stepping aboard.
//! Coming home, the boat turns within [`TURN_IN_M`] of its mooring to back in stern first and
//! carries its way over the last [`COAST_M`]. Nearing home, a free neighbour within [`HELP_M`]
//! of the landing comes down to the quay edge and coils a line ready; the boat lies off
//! [`LIE_OFF_M`] out, the hand calls and throws it the line (trigger `throw_line`, param
//! `throw_reach`), the fisher stands and hauls the boat in along it (param `haul`), and the
//! hand fends her off the stones with the hook (trigger `fend_off`, the boat pushed
//! [`PUSH_M`] out) and makes the rope fast at the bollard (trigger `make_fast`). The fisher
//! thanks it and steps ashore. With nobody about, the fisher backs in, steps ashore and makes
//! fast itself. `Boats::plain` leaves all this out (films' before).
//!
//! The boat's place is worked out here, on the residents' step, and put on its transform by
//! the fallback mover with the ferries' punts ([`crate::ferry::place_rafts`]).

use bevy_ecs::prelude::*;
use engine_core::math::{DVec2, DVec3, Vec3};
use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;
use serde::{Deserialize, Serialize};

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
/// Coming home, the boat carries its way over the last this far and slows, meters.
pub const COAST_M: f64 = 5.0;
/// Within this of the mooring, it turns to back in stern first (its moored heading), meters.
pub const TURN_IN_M: f64 = 10.0;
/// How fast it turns, radians a second.
pub const TURN_RAD_S: f64 = 0.7;
/// Within this of the mooring, the fisher looks for a hand ashore, meters.
pub const HAIL_M: f64 = 45.0;
/// A free neighbour this near the landing comes down to take the boat in, meters.
pub const HELP_M: f64 = 30.0;
/// Looked for again this often, seconds.
pub const HAIL_EVERY_S: f64 = 5.0;
/// Where the boat lies off for the line, meters out beyond its mooring.
pub const LIE_OFF_M: f64 = 3.0;
/// The hand ashore stands this far in from the quay edge to throw and fend off, meters.
pub const EDGE_IN_M: f64 = 0.45;
/// The bollard (when the game puts none): in from the edge and along it, meters.
pub const BOLLARD_IN_M: f64 = 0.35;
pub const BOLLARD_SIDE_M: f64 = 0.9;
/// One making fast stands this far before the bollard (Animation's), meters.
pub const BOLLARD_AHEAD_M: f64 = 0.5;
/// The hand coils the line ready at least this long before throwing, seconds.
pub const COIL_S: f64 = 3.0;
/// From the throw until the line is aboard (let go at 1.35 s, 0.8 s in the air), seconds.
pub const LINE_ABOARD_S: f64 = 2.15;
/// Hauling the boat in along the line, seconds.
pub const HAUL_S: f64 = 5.0;
/// Fending off: the whole move, and while the hook's push moves the boat, seconds
/// (Animation's).
pub const FEND_S: f64 = 2.8;
pub const PUSH_S: [f64; 2] = [0.95, 1.35];
/// How far the push moves the boat out, meters.
pub const PUSH_M: f64 = 0.2;
/// Making fast: the whole move, and when the rope is fast, seconds (Animation's).
pub const MAKE_FAST_S: f64 = 4.4;
pub const MADE_FAST_S: f64 = 3.45;
/// Walking from where the fisher steps ashore to the bollard, seconds.
pub const TO_BOLLARD_S: f64 = 1.2;
/// Casting off: the rope off the bollard and coiled, seconds.
pub const CAST_OFF_S: f64 = 3.5;
/// A hand still not at the quay edge after this long goes back, seconds.
pub const HAND_MOST_S: f64 = 90.0;
/// The boat lies off this long at most for the line, then rows in alone, seconds.
pub const LIE_MOST_S: f64 = 40.0;
/// The pushed-off boat settles back against the quay at this, meters a second.
pub const SETTLE_M_S: f64 = 0.05;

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
    /// The bollard on the quay its rope is made fast to; none: one is put on the quay edge
    /// beside the landing ([`BOLLARD_IN_M`], [`BOLLARD_SIDE_M`]) and drawn here.
    pub bollard: Option<DVec3>,
    /// From the boat's middle to its stern, where the rope is made fast, meters.
    pub stern_m: f32,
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
            bollard: None,
            stern_m: 2.0,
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
    /// The fisher at the bollard, the rope off it and coiled.
    CastOff {
        t0: f64,
    },
    Boarding {
        t0: f64,
    },
    Out,
    Fishing,
    In,
    /// Lying off the quay for the hand ashore to throw a line.
    LyingOff {
        t0: f64,
    },
    /// Hauled in along the line from `from`.
    HauledIn {
        t0: f64,
        from: DVec3,
    },
    /// Alongside: the hand fends it off with the hook and makes the rope fast.
    Alongside {
        t0: f64,
    },
    Alighting {
        t0: f64,
    },
    /// No hand ashore: the fisher makes the rope fast itself.
    MakingFast {
        t0: f64,
    },
}

impl Stage {
    pub fn name(self) -> &'static str {
        match self {
            Stage::Moored => "moored",
            Stage::CastOff { .. } => "casting_off",
            Stage::Boarding { .. } => "boarding",
            Stage::Out => "out",
            Stage::Fishing => "fishing",
            Stage::In => "in",
            Stage::LyingOff { .. } => "lying_off",
            Stage::HauledIn { .. } => "hauled_in",
            Stage::Alongside { .. } => "alongside",
            Stage::Alighting { .. } => "alighting",
            Stage::MakingFast { .. } => "making_fast",
        }
    }
}

/// What a hand ashore taking a boat in is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandStep {
    /// Down to the quay edge.
    Going,
    /// At the edge, coiling the line ready.
    Ready,
    /// The line thrown and held while the fisher hauls in.
    Throwing,
    /// Fending the boat off the stones with the hook.
    Fending,
    /// Making the rope fast at the bollard.
    Tying,
}

#[derive(Debug, Clone, Copy)]
struct Hand {
    who: Entity,
    step: HandStep,
    since: f64,
    pos: DVec3,
    /// When it came down.
    came: f64,
}

/// The quay at a boat's landing.
#[derive(Debug, Clone, Copy)]
struct Quay {
    /// The quay edge straight in from the mooring.
    edge: DVec3,
    /// Out over the water, flat.
    out: DVec3,
    bollard: DVec3,
    /// The game's own bollard (not drawn here).
    given: bool,
}

impl Quay {
    fn of(cfg: &FishingBoat, deep: &impl Fn(DVec3) -> Option<(f64, f64)>) -> Self {
        let (l, m) = (cfg.landing, cfg.mooring);
        let out = DVec3::new(m.x - l.x, 0.0, m.z - l.z)
            .try_normalize()
            .unwrap_or(DVec3::Z);
        let n = (flat(l, m) / 0.1).ceil().max(1.0) as usize;
        let edge = (0..=n)
            .map(|i| l.lerp(m, i as f64 / n as f64))
            .find(|p| deep(*p).is_some())
            .unwrap_or(l.lerp(m, 0.5));
        let edge = DVec3::new(edge.x, l.y, edge.z);
        let side = DVec3::new(-out.z, 0.0, out.x);
        Self {
            edge,
            out,
            bollard: cfg
                .bollard
                .unwrap_or(edge - out * BOLLARD_IN_M + side * BOLLARD_SIDE_M),
            given: cfg.bollard.is_some(),
        }
    }
    /// Where the hand throws and fends off from.
    fn edge_stand(&self) -> DVec3 {
        self.edge - self.out * EDGE_IN_M
    }
    /// Where one making fast stands, coming from `from`.
    fn bollard_stand(&self, from: DVec3) -> DVec3 {
        let d = DVec3::new(from.x - self.bollard.x, 0.0, from.z - self.bollard.z)
            .try_normalize()
            .unwrap_or(-self.out);
        self.bollard + d * BOLLARD_AHEAD_M
    }
}

fn smooth(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// `yaw` turned toward `to` by at most `most` radians.
/// How far apart two headings are, radians (0..pi).
fn yaw_gap(a: f32, b: f32) -> f32 {
    ((b - a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI).abs()
}

fn turn_toward(yaw: f32, to: f32, most: f64) -> f32 {
    let tau = std::f32::consts::TAU;
    let d = (to - yaw + std::f32::consts::PI).rem_euclid(tau) - std::f32::consts::PI;
    yaw + d.clamp(-most as f32, most as f32)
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
    /// Where the fisher stood when it started for the boat.
    from: Option<DVec3>,
    quay: Option<Quay>,
    /// The mooring rope made fast to the bollard.
    fast: bool,
    hand: Option<Hand>,
    /// Looks for a hand ashore again then.
    hail_at: f64,
    /// Comes in alone this trip (no hand, or the hand gave up).
    alone: bool,
    /// Pushed off the quay by the hook, meters.
    nudge: f64,
    /// The make-fast cued.
    cued: bool,
}

impl Run {
    fn new(boat: Entity, cfg: &FishingBoat) -> Self {
        Self {
            boat,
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
            quay: None,
            fast: true,
            hand: None,
            hail_at: 0.0,
            alone: false,
            nudge: 0.0,
            cued: false,
        }
    }
    fn seat(&self) -> DVec3 {
        self.pos + DVec3::Y * SEAT_Y
    }
    fn aboard(&self) -> bool {
        !matches!(self.stage, Stage::Moored)
    }
    /// Where its rope is made fast aboard: the stern's middle, a little up.
    fn stern(&self) -> DVec3 {
        self.pos - heading(self.yaw).as_dvec3() * self.cfg.stern_m as f64 + DVec3::Y * 0.35
    }
    /// Where it lies off for the line.
    fn lie_off(&self) -> DVec3 {
        let out = self.quay.map_or(DVec3::Z, |q| q.out);
        self.cfg.mooring + out * LIE_OFF_M
    }
    /// Its mooring, and pushed off that by the hook.
    fn moored_at(&self) -> DVec3 {
        self.cfg.mooring + self.quay.map_or(DVec3::ZERO, |q| q.out) * self.nudge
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

/// Where the fisher is held about its boat ([`Boats::act`]).
#[derive(Debug, Clone, Copy)]
pub(crate) struct BoatAct {
    pub at: DVec3,
    pub yaw: f32,
    pub walk: bool,
    /// Sitting in the boat.
    pub seated: bool,
    /// Hauling the boat in along the line.
    pub haul: bool,
    /// The animation param it holds (`row`, `fish`, `coil_rope`), or none.
    pub param: &'static str,
}

/// Where a hand ashore taking a boat in goes ([`Boats::hand_goal`]).
#[derive(Debug, Clone, Copy)]
pub struct HandGoal {
    pub at: DVec3,
    pub face: DVec3,
    pub look: DVec3,
    pub step: HandStep,
    /// How far ahead the line is to land when thrown, meters.
    pub reach: f64,
}

/// Every fishing boat's day.
#[derive(Resource, Debug, Default)]
pub struct Boats {
    /// No boat goes out (tests and films that want the water without them).
    pub quiet: bool,
    /// Nobody comes down to take a boat in, and no rope is drawn: the boats come and go
    /// as they did before the quay work (films' before).
    pub plain: bool,
    runs: Vec<Run>,
    /// Ashore this step.
    landed: Vec<Entity>,
    /// Bites this step, for animation triggers: (who, trigger).
    pub(crate) triggers: Vec<(Entity, &'static str)>,
    /// Barks this step: (who, where, line).
    pub(crate) said: Vec<(Entity, DVec3, crate::bark::BarkLine)>,
    /// Hands done or given up this step.
    left: Vec<Entity>,
    /// Drawn: bollards (boat, root) and ropes (boat, root, ends).
    bollards: Vec<(Entity, Entity)>,
    ropes: Vec<(Entity, Entity, [DVec3; 2])>,
}

impl Boats {
    pub(crate) fn sync<'a>(&mut self, boats: impl Iterator<Item = (Entity, &'a FishingBoat)>) {
        let mut seen = Vec::new();
        for (e, cfg) in boats {
            seen.push(e);
            if let Some(r) = self.runs.iter_mut().find(|r| r.boat == e) {
                r.cfg = cfg.clone();
            } else {
                self.runs.push(Run::new(e, cfg));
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

    /// The bollard its rope is made fast to (once the boats have had a step).
    pub fn bollard(&self, boat: Entity) -> Option<DVec3> {
        Some(self.runs.iter().find(|r| r.boat == boat)?.quay?.bollard)
    }

    /// Whether its rope is fast on the bollard.
    pub fn fast(&self, boat: Entity) -> bool {
        self.runs.iter().any(|r| r.boat == boat && r.fast)
    }

    /// Who is taking the boat in from the quay, and at what.
    pub fn hand(&self, boat: Entity) -> Option<(Entity, HandStep)> {
        let h = self.runs.iter().find(|r| r.boat == boat)?.hand?;
        Some((h.who, h.step))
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

    /// Aboard a boat, stepping on or off, at its rope, or taking one in from the quay.
    pub fn busy(&self, who: Entity) -> bool {
        self.runs
            .iter()
            .any(|r| (r.aboard() && r.fisher == Some(who)) || r.hand.is_some_and(|h| h.who == who))
    }

    /// A boat is coming home or being taken in (the town's free folk are wanted this step).
    pub(crate) fn wants_hands(&self) -> bool {
        self.runs.iter().any(|r| {
            r.hand.is_some()
                || matches!(
                    r.stage,
                    Stage::In
                        | Stage::LyingOff { .. }
                        | Stage::Alongside { .. }
                        | Stage::Alighting { .. }
                        | Stage::MakingFast { .. }
                )
        })
    }

    pub(crate) fn landed(&self, who: Entity) -> bool {
        self.landed.contains(&who)
    }

    /// Hauling a boat in along the line.
    pub(crate) fn hauling(&self, who: Entity) -> bool {
        self.runs
            .iter()
            .any(|r| r.fisher == Some(who) && matches!(r.stage, Stage::HauledIn { .. }))
    }

    /// Hands done with a boat (or giving up) this step.
    pub(crate) fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    /// Where a hand ashore goes and what it does there.
    pub fn hand_goal(&self, who: Entity) -> Option<HandGoal> {
        let r = self
            .runs
            .iter()
            .find(|r| r.hand.is_some_and(|h| h.who == who))?;
        let (h, q) = (r.hand?, r.quay?);
        let edge = q.edge_stand();
        let stern = r.stern();
        let reach = flat(
            edge,
            r.lie_off() - heading(r.cfg.moored_yaw).as_dvec3() * r.cfg.stern_m as f64,
        );
        Some(match h.step {
            HandStep::Tying => {
                let at = q.bollard_stand(edge);
                HandGoal {
                    at,
                    face: (q.bollard - at).with_y(0.0).normalize_or_zero(),
                    look: q.bollard + DVec3::Y * 0.3,
                    step: h.step,
                    reach,
                }
            }
            _ => HandGoal {
                at: edge,
                face: q.out,
                look: if matches!(r.stage, Stage::In) {
                    r.pos + DVec3::Y * 0.8
                } else {
                    stern
                },
                step: h.step,
                reach,
            },
        })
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

    /// The boats' step: who goes out, where each boat is, bites, coming home, and the hands
    /// ashore (`folk`: the townsfolk about, free or not) taking the boats in.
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
        folk: &[crate::catch::Folk],
        deep: &impl Fn(DVec3) -> Option<(f64, f64)>,
        events: &mut Vec<StoryEvent>,
    ) {
        use crate::bark::BarkLine;
        self.landed.clear();
        self.triggers.clear();
        let daylight = (OUT_HOURS[0]..OUT_HOURS[1]).contains(&hour);
        let plain = self.plain;
        let mut grounds: Vec<(Entity, DVec3, DVec3)> = self
            .runs
            .iter()
            .filter(|r| r.aboard())
            .filter_map(|r| Some((r.boat, r.cfg.mooring, r.ground?)))
            .collect();
        let mut helping: Vec<Entity> = self.runs.iter().filter_map(|r| Some(r.hand?.who)).collect();
        for i in 0..self.runs.len() {
            let fisher = fisher_of(&self.runs[i].cfg.owner);
            let r = &mut self.runs[i];
            if r.quay.is_none() {
                r.quay = Some(Quay::of(&r.cfg, deep));
            }
            let Some(q) = r.quay else { continue };
            // The hand ashore: where it is, and going back when it is gone or too long about it.
            if let Some(h) = r.hand.as_mut() {
                match folk.iter().find(|f| f.who == h.who) {
                    Some(f) if f.calm => h.pos = f.pos,
                    _ => {
                        self.left.push(h.who);
                        r.hand = None;
                    }
                }
            }
            if let Some(h) = r.hand
                && h.step == HandStep::Going
                && now - h.came > HAND_MOST_S
            {
                self.left.push(h.who);
                r.hand = None;
            }
            if let Some(h) = r.hand.as_mut()
                && h.step == HandStep::Going
                && flat(h.pos, q.edge_stand()) < 0.7
            {
                h.step = HandStep::Ready;
                h.since = now;
            }
            match r.stage {
                Stage::Moored => {
                    // Pushed off by the hook, it settles back against the quay.
                    if r.nudge > 0.0 {
                        r.nudge = (r.nudge - SETTLE_M_S * dt).max(0.0);
                        r.pos = r.moored_at();
                    }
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
                    r.alone = false;
                    r.hail_at = 0.0;
                    let h = mix((&r.cfg.owner, day, "trip"));
                    r.until_h = (hour_total + between(h, FISH_H))
                        .min(hour_total + f.work_left_h - HOME_BEFORE_H - 0.25);
                    r.stage = if plain || !r.fast {
                        Stage::Boarding { t0: now }
                    } else {
                        Stage::CastOff { t0: now }
                    };
                    events.push(StoryEvent {
                        kind: "boat".into(),
                        actor: Some(f.who),
                        target: Some(r.boat),
                        place: "out".into(),
                        ..Default::default()
                    });
                }
                Stage::CastOff { t0 } => {
                    let from = r.from.unwrap_or(r.cfg.landing);
                    let walk = to_bollard_s(from, q.bollard_stand(from));
                    if now - t0 >= walk + 0.6 {
                        r.fast = false;
                    }
                    if now - t0 >= walk + CAST_OFF_S {
                        r.from = Some(q.bollard_stand(from));
                        r.stage = Stage::Boarding { t0: now };
                    }
                }
                Stage::Boarding { t0 } => {
                    r.fast = false;
                    if now - t0 >= STEP_S {
                        r.stage = Stage::Out;
                    }
                }
                Stage::Out | Stage::In => {
                    let out = r.stage == Stage::Out;
                    // Called home on the way out.
                    if out && (!dry || !daylight || fisher.is_none() || hour_total >= r.until_h) {
                        r.stage = Stage::In;
                        continue;
                    }
                    let home = flat(r.pos, r.cfg.mooring);
                    // Nearing home: a free neighbour by the landing comes down to take it in.
                    if !out
                        && !plain
                        && !r.alone
                        && r.hand.is_none()
                        && home < HAIL_M
                        && home > LIE_OFF_M + 1.0
                        && now >= r.hail_at
                    {
                        r.hail_at = now + HAIL_EVERY_S;
                        let land = r.cfg.landing;
                        let near = folk
                            .iter()
                            .filter(|f| f.free && f.calm && !f.child)
                            .filter(|f| Some(f.who) != r.fisher && !helping.contains(&f.who))
                            .filter(|f| flat(f.pos, land) < HELP_M)
                            .min_by(|a, b| flat(a.pos, land).total_cmp(&flat(b.pos, land)));
                        if let Some(f) = near {
                            helping.push(f.who);
                            r.hand = Some(Hand {
                                who: f.who,
                                step: HandStep::Going,
                                since: now,
                                pos: f.pos,
                                came: now,
                            });
                        }
                    }
                    let lie = !out && r.hand.is_some() && !r.alone;
                    let to = if out {
                        r.ground.unwrap_or(r.cfg.mooring)
                    } else if lie {
                        r.lie_off()
                    } else {
                        r.cfg.mooring
                    };
                    let d = DVec3::new(to.x - r.pos.x, 0.0, to.z - r.pos.z);
                    // Carrying its way in over the last few meters.
                    let slow = if out {
                        1.0
                    } else {
                        (d.length() / COAST_M).clamp(0.3, 1.0)
                    };
                    let step = r.cfg.speed as f64 * dt * slow;
                    if !out && flat(r.pos, to) < TURN_IN_M && !plain {
                        // Turned to back in stern first, the fisher (facing aft) seeing the quay.
                        r.yaw = turn_toward(r.yaw, r.cfg.moored_yaw, TURN_RAD_S * dt);
                    } else if let Some(y) = yaw_to(r.pos, to) {
                        r.yaw = y;
                    }
                    if d.length() <= step.max(0.05) {
                        r.pos = to;
                        if out {
                            r.stage = Stage::Fishing;
                            r.next_bite = now + between(mix((&r.cfg.owner, day, 0u64)), BITE_S);
                        } else if lie {
                            r.stage = Stage::LyingOff { t0: now };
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
                Stage::LyingOff { t0 } => {
                    r.yaw = turn_toward(r.yaw, r.cfg.moored_yaw, TURN_RAD_S * dt);
                    let Some(h) = r.hand else {
                        r.alone = true;
                        r.stage = Stage::In;
                        continue;
                    };
                    match h.step {
                        // Thrown once she lies stern on to the quay.
                        HandStep::Ready
                            if now - h.since >= COIL_S
                                && yaw_gap(r.yaw, r.cfg.moored_yaw) < 0.08 =>
                        {
                            // "Line coming!": the coil heaved out to the stern.
                            self.triggers.push((h.who, "throw_line"));
                            self.said.push((h.who, h.pos, BarkLine::Line));
                            r.hand = Some(Hand {
                                step: HandStep::Throwing,
                                since: now,
                                ..h
                            });
                        }
                        HandStep::Throwing if now - h.since >= LINE_ABOARD_S => {
                            r.stage = Stage::HauledIn {
                                t0: now,
                                from: r.pos,
                            };
                        }
                        HandStep::Going | HandStep::Ready if now - t0 > LIE_MOST_S => {
                            self.left.push(h.who);
                            r.hand = None;
                            r.alone = true;
                            r.stage = Stage::In;
                        }
                        _ => {}
                    }
                }
                Stage::HauledIn { t0, from } => {
                    r.yaw = turn_toward(r.yaw, r.cfg.moored_yaw, TURN_RAD_S * dt);
                    let k = smooth((now - t0) / HAUL_S);
                    let p = from.lerp(r.cfg.mooring, k);
                    r.pos = DVec3::new(p.x, deep(p).map_or(p.y, |w| w.1), p.z);
                    if k >= 1.0 {
                        r.pos = r.cfg.mooring;
                        r.yaw = r.cfg.moored_yaw;
                        r.stage = Stage::Alongside { t0: now };
                        if let Some(h) = r.hand.as_mut() {
                            h.step = HandStep::Fending;
                            h.since = now;
                            self.triggers.push((h.who, "fend_off"));
                        }
                    }
                }
                Stage::Alongside { t0 } => {
                    // The hook's push: the boat moved out off the stones.
                    let e = now - t0;
                    r.nudge = r
                        .nudge
                        .max(PUSH_M * smooth((e - PUSH_S[0]) / (PUSH_S[1] - PUSH_S[0])));
                    r.pos = r.moored_at();
                    let Some(h) = r.hand else {
                        r.stage = Stage::Alighting { t0: now };
                        continue;
                    };
                    match h.step {
                        HandStep::Fending if now - h.since >= FEND_S => {
                            self.triggers.push((h.who, "make_fast"));
                            r.hand = Some(Hand {
                                step: HandStep::Tying,
                                since: now,
                                ..h
                            });
                        }
                        HandStep::Tying => {
                            if now - h.since >= MADE_FAST_S {
                                r.fast = true;
                            }
                            if now - h.since >= MAKE_FAST_S {
                                self.left.push(h.who);
                                r.hand = None;
                                r.stage = Stage::Alighting { t0: now };
                                if let Some(who) = r.fisher {
                                    self.said.push((who, r.seat(), BarkLine::ThankYou));
                                }
                            }
                        }
                        _ => {}
                    }
                }
                Stage::Alighting { t0 } => {
                    if now - t0 >= STEP_S {
                        if r.fast || plain {
                            r.stage = Stage::Moored;
                            self.home(i, events);
                        } else {
                            r.cued = false;
                            r.stage = Stage::MakingFast { t0: now };
                        }
                    }
                }
                Stage::MakingFast { t0 } => {
                    let e = now - t0;
                    if e >= TO_BOLLARD_S && !r.cued {
                        r.cued = true;
                        if let Some(who) = r.fisher {
                            self.triggers.push((who, "make_fast"));
                        }
                    }
                    if e >= TO_BOLLARD_S + MADE_FAST_S {
                        r.fast = true;
                    }
                    if e >= TO_BOLLARD_S + MAKE_FAST_S {
                        r.stage = Stage::Moored;
                        self.home(i, events);
                    }
                }
            }
        }
    }

    /// The boat `i` in and tied up: its fisher ashore with the catch.
    fn home(&mut self, i: usize, events: &mut Vec<StoryEvent>) {
        let r = &mut self.runs[i];
        r.alone = false;
        if let Some(h) = r.hand.take() {
            self.left.push(h.who);
        }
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

    /// Where `who` is held about its boat this step, if anything.
    pub(crate) fn act(&self, who: Entity, now: f64) -> Option<BoatAct> {
        let r = self.runs.iter().find(|r| r.fisher == Some(who))?;
        let seat = r.seat();
        let land = r.cfg.landing;
        let aft = r.yaw + std::f32::consts::PI;
        let held = |at: DVec3, yaw: f32, walk: bool, seated: bool, param: &'static str| BoatAct {
            at,
            yaw,
            walk,
            seated,
            haul: false,
            param,
        };
        let quay = r.quay?;
        Some(match r.stage {
            Stage::Moored => return None,
            Stage::CastOff { t0 } => {
                let from = r.from.unwrap_or(land);
                let to = quay.bollard_stand(from);
                let walk = to_bollard_s(from, to);
                let k = ((now - t0) / walk).clamp(0.0, 1.0);
                let face = yaw_to(to, quay.bollard).unwrap_or(r.yaw);
                if k < 1.0 {
                    held(
                        from.lerp(to, k),
                        yaw_to(from, to).unwrap_or(face),
                        true,
                        false,
                        "",
                    )
                } else {
                    held(to, face, false, false, "coil_rope")
                }
            }
            Stage::Boarding { t0 } => {
                let from = r.from.unwrap_or(land);
                let k = ((now - t0) / STEP_S).clamp(0.0, 1.0);
                held(
                    from.lerp(seat, k),
                    yaw_to(from, seat).unwrap_or(r.yaw),
                    k < 1.0,
                    k >= 1.0,
                    "",
                )
            }
            // Rowing: facing the stern.
            Stage::Out | Stage::In => held(seat, aft, false, true, "row"),
            // Fishing over the side, away from home.
            Stage::Fishing => held(
                seat,
                r.yaw - std::f32::consts::FRAC_PI_2,
                false,
                true,
                "fish",
            ),
            // Oars in, waiting for the line, facing the quay over the stern.
            Stage::LyingOff { .. } => held(seat, aft, false, true, ""),
            // Up on its feet hauling in along the line, then holding her off.
            Stage::HauledIn { .. } => BoatAct {
                haul: true,
                ..held(seat, aft, false, false, "")
            },
            Stage::Alongside { .. } => held(seat, aft, false, false, ""),
            Stage::Alighting { t0 } => {
                let k = ((now - t0) / STEP_S).clamp(0.0, 1.0);
                held(
                    seat.lerp(land, k),
                    yaw_to(seat, land).unwrap_or(r.yaw),
                    true,
                    false,
                    "",
                )
            }
            Stage::MakingFast { t0 } => {
                let to = quay.bollard_stand(land);
                let k = ((now - t0) / TO_BOLLARD_S).clamp(0.0, 1.0);
                let face = yaw_to(to, quay.bollard).unwrap_or(r.yaw);
                if k < 1.0 {
                    held(
                        land.lerp(to, k),
                        yaw_to(land, to).unwrap_or(face),
                        true,
                        false,
                        "",
                    )
                } else {
                    held(to, face, false, false, "")
                }
            }
        })
    }

    /// The bollards put on the quay here, and the mooring ropes made fast to them.
    pub(crate) fn show(&mut self, commands: &mut Commands) {
        if self.plain {
            return;
        }
        let want: Vec<(Entity, DVec3)> = self
            .runs
            .iter()
            .filter_map(|r| r.quay.filter(|q| !q.given).map(|q| (r.boat, q.bollard)))
            .collect();
        self.bollards.retain(|(boat, root)| {
            let keep = want.iter().any(|w| w.0 == *boat);
            if !keep && let Ok(mut ec) = commands.get_entity(*root) {
                ec.despawn();
            }
            keep
        });
        for (boat, at) in want {
            if !self.bollards.iter().any(|b| b.0 == boat) {
                let root = draw_bollard(commands, at);
                self.bollards.push((boat, root));
            }
        }
        let ropes: Vec<(Entity, [DVec3; 2])> = self
            .runs
            .iter()
            .filter(|r| r.fast)
            .filter_map(|r| Some((r.boat, [r.quay?.bollard, r.stern()])))
            .collect();
        self.ropes.retain(|(boat, root, ends)| {
            let keep = ropes
                .iter()
                .any(|w| w.0 == *boat && w.1[1].distance(ends[1]) < 0.03);
            if !keep && let Ok(mut ec) = commands.get_entity(*root) {
                ec.despawn();
            }
            keep
        });
        for (boat, ends) in ropes {
            if !self.ropes.iter().any(|b| b.0 == boat) {
                let root = draw_rope(commands, ends[0], ends[1]);
                self.ropes.push((boat, root, ends));
            }
        }
    }
}

fn to_bollard_s(from: DVec3, to: DVec3) -> f64 {
    (flat(from, to) / 1.2).clamp(0.4, 4.0)
}

/// A squat iron bollard on the quay, its head swelled.
fn draw_bollard(commands: &mut Commands, at: DVec3) -> Entity {
    let iron = StandardMaterial::hex(0x2e2d2b)
        .with_roughness(0.55)
        .with_metallic(0.6);
    let root = commands
        .spawn((Name::new("bollard"), Transform::from_translation(at)))
        .id();
    for (r, h, y) in [(0.11, 0.44, 0.22), (0.145, 0.07, 0.47), (0.15, 0.04, 0.02)] {
        commands.spawn((
            Transform::from_translation(DVec3::new(0.0, y, 0.0)),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: r,
                    height: h,
                    segments: 16,
                },
                iron,
            ),
            ChildOf(root),
        ));
    }
    root
}

/// The mooring rope: turns round the bollard at `bollard` and a sagging run to the stern at
/// `stern`.
fn draw_rope(commands: &mut Commands, bollard: DVec3, stern: DVec3) -> Entity {
    let hemp = StandardMaterial::hex(0x9a8560).with_roughness(0.95);
    let root = commands
        .spawn((
            Name::new("mooring rope"),
            Transform::from_translation(bollard),
        ))
        .id();
    // Two turns round the post under its head.
    for (k, y) in [0.3, 0.36].into_iter().enumerate() {
        commands.spawn((
            Transform {
                translation: DVec3::new(0.0, y, 0.0),
                rotation: Quat::from_rotation_x(0.08 * if k == 0 { 1.0 } else { -1.0 }),
                ..Default::default()
            },
            MeshRenderer::new(
                Shape::Torus {
                    radius: 0.125,
                    tube: 0.014,
                    segments: 20,
                },
                hemp,
            ),
            ChildOf(root),
        ));
    }
    let a = DVec3::Y * 0.33;
    let b = stern - bollard;
    let sag = (0.06 * a.distance(b)).clamp(0.05, 0.35);
    let n = 12;
    let p = |s: f64| a.lerp(b, s) - DVec3::Y * sag * 4.0 * s * (1.0 - s);
    for i in 0..n {
        let (p0, p1) = (p(i as f64 / n as f64), p((i + 1) as f64 / n as f64));
        let d = (p1 - p0).as_vec3();
        commands.spawn((
            Transform {
                translation: (p0 + p1) * 0.5,
                rotation: Quat::from_rotation_arc(Vec3::Z, d.normalize_or_zero()),
                ..Default::default()
            },
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [0.026, 0.026, d.length() + 0.01],
                },
                hemp,
            ),
            ChildOf(root),
        ));
    }
    root
}

/// The fisher's params about its boat.
pub(crate) const PARAMS: [&str; 3] = ["row", "fish", "coil_rope"];
/// A hand ashore's: coiling the line ready, how far it is thrown.
const HAND_PARAMS: [&str; 2] = ["coil_rope", "throw_reach"];

/// Off with a hand's quay poses.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    if let Some(an) = anim {
        for p in HAND_PARAMS {
            if an.values.get(p).copied().unwrap_or(0.0) != 0.0 {
                an.set(p, 0.0);
            }
        }
    }
}

/// What a hand ashore taking a boat in wants this step.
pub(crate) fn moor_want(
    b: &Boats,
    a: &crate::days::Around,
    anim: Option<&mut AnimationParams>,
) -> Option<crate::days::Want> {
    let g = b.hand_goal(a.me)?;
    if let Some(an) = anim {
        let coil = if g.step == HandStep::Ready { 1.0 } else { 0.0 };
        let reach = g.reach as f32;
        for (p, v) in [("coil_rope", coil), ("throw_reach", reach)] {
            if an.values.get(p).copied().unwrap_or(0.0) != v {
                an.set(p, v);
            }
        }
    }
    Some(crate::days::Want {
        activity: crate::days::Activity::Moor,
        at: Some(g.at),
        facing: Some(g.face.as_vec3()),
        look: Some(g.look),
        ..Default::default()
    })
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
        let r = Run::new(Entity::PLACEHOLDER, &cfg);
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
