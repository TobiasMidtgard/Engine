//! Raising a timber frame: on a fair working morning the neighbours come to a household's
//! building plot and put up the frame of its new house in a day. Teams of four shoulder the
//! timbers from the stack to where each bent is laid out flat on the sills, two hew a log on
//! trestles by the stack, each bent is heaved upright on the master's call (pike poles pushing
//! from below, two on ropes pulling from the far side) and pegged, the wall plates and the
//! ridge go up, a green bough is fixed at the gable and everyone cheers, and they stand about
//! the new frame with a cup before going back to their day. The frame stays.
//!
//! * **The plot.** A spot of kind [`PLOT_KIND`] (its owner the household's home room, facing
//!   along the frame's length toward its front). The sills on their stone pads and the stack
//!   of timbers stand there from the start; the frame is [`WIDTH_M`] wide, [`BENTS`] bents
//!   [`BAY_M`] apart. It wants open ground about [`ROOM_M`].
//! * **The day.** The first working day that is not wet ([`Raising::tend`]'s `fair`), from
//!   [`RAISE_H`]: the household and its nearest neighbours' grown-ups (up to [`CREW_MOST`]),
//!   and a joiner, carpenter, boatwright, wheelwright or cooper if the town has one to lead
//!   ([`Hand::master`]); the children and those at leisure near it come to watch. A raising cut
//!   short (too few left, the day over) goes on where it stopped the next fair day.
//! * **Carrying.** A team of four (two when few) walks to its timber in the stack, lifts it
//!   onto their shoulders together (trigger `lift`, param `carry_coffin`) and carries it at
//!   [`PACE_MPS`] to where it lies, then sets it down (trigger `set_down`). Posts, the tie
//!   beam and the rafters for each bent, then the two wall plates and the ridge, which are
//!   set up onto the frame. [`BarkLine::Lift`].
//! * **Hewing.** Up to two of those not carrying hew the log on the trestles (param `axe`,
//!   trigger `chop` every [`CHOP_S`]).
//! * **Heaving up.** The bent laid, the master calls [`BarkLine::Heave`] every [`HEAVE_S`]:
//!   those under it hold pike poles to its tie beam (param `pike_push`, the pole's slope
//!   `pike_angle` set so its spike meets the beam: [`pike_tip`]) and shove on each call (trigger
//!   `heave`), walking in once it has risen, two on
//!   ropes from the far side haul (param `haul`), and it comes up [`HEAVES`] heaves to
//!   upright. Two peg its feet and braces (param `hammer`, [`PEG_S`]). Story words `heave`
//!   (amount = the bent) and `raised`.
//! * **Topping out.** The ridge on, a green bough at the front gable, all cheer (trigger
//!   `cheer`), the master raises a cup (trigger `toast`; [`BarkLine::Topped`]); story word
//!   `topping_out`. Then they stand about it in knots for [`ALE_S`] ([`BarkLine::Timbers`]).
//!
//! Frame raisings were neighbourhood work across northern Europe and North America (the
//! *Richtfest* and topping-out bough are still kept): a framer laid out and cut the joints
//! beforehand, and on the day the neighbours raised the bents with pike poles and ropes in a
//! few hours, then ate and drank at the new frame.
//!
//! Story words: `raising` (place = the owner, amount = 0 begun, 1 done), `heave`, `raised`,
//! `topping_out`.

use std::collections::HashMap;

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::days::{Activity, Around, Want};

/// The spot kind of a building plot.
pub const PLOT_KIND: &str = "plot";
/// The frame (meters): post to post across, the bents apart along it, the posts' height,
/// the ridge above the tie beams' tops, the sills' tops above the ground.
pub const WIDTH_M: f64 = 4.0;
pub const BAY_M: f64 = 2.4;
pub const BENTS: usize = 3;
pub const POST_H_M: f64 = 2.4;
pub const RISE_M: f64 = 1.8;
pub const SILL_Y_M: f64 = 0.34;
/// The open ground a raising wants about the plot (frame-local, meters): across from, to;
/// along from, to.
pub const ROOM_M: [f64; 4] = [-5.2, 5.0, -6.2, 8.0];
/// A raising begins between these (game hours) and gives up at the last.
pub const RAISE_H: [f64; 3] = [8.0, 12.0, 17.5];
/// The crew: at most this many besides the master, at least this many to go on.
pub const CREW_MOST: usize = 10;
pub const CREW_LEAST: usize = 2;
/// Watchers: at most this many, from within this of the plot (meters).
pub const WATCHERS: usize = 8;
pub const WATCH_FROM_M: f64 = 35.0;
/// Carrying: the pace (m/s), lifting and setting down (s), the most a team waits for
/// itself at the stack (s).
pub const PACE_MPS: f64 = 0.8;
pub const LIFT_S: f64 = 1.3;
pub const SET_S: f64 = 1.5;
pub const FETCH_MOST_S: f64 = 40.0;
/// Shoulder height of a carried timber, the bearers this far either side of it (meters).
pub const SHOULDER_Y_M: f64 = 1.5;
pub const BEAR_SIDE_M: f64 = 0.3;
/// The gathering before the work (seconds, at most).
pub const GATHER_MOST_S: f64 = 60.0;
/// Hewing: a stroke every this long (seconds).
pub const CHOP_S: f64 = 1.9;
/// Heaving: a heave every this long (s), this many to stand a bent up, its turn at most
/// this fast (degrees a second), the most it waits for its crew to be in place (s).
pub const HEAVE_S: f64 = 2.4;
pub const HEAVES: u32 = 9;
/// Into a heave: the bent rises from (the spikes driving home), and the pushers keep their
/// feet till (then walk in under it), s.
pub const LIFT_FROM_S: f64 = 0.3;
pub const FEET_TILL_S: f64 = 1.1;
pub const TURN_DEG_S: f64 = 16.0;
pub const READY_MOST_S: f64 = 30.0;
/// Pegging a raised bent (seconds).
pub const PEG_S: f64 = 9.0;
/// The topping out, the cup after (seconds).
pub const TOP_S: f64 = 14.0;
pub const ALE_S: f64 = 100.0;
/// Talking in a knot after: a speaker for between these (seconds).
pub const SPEAK_S: [f64; 2] = [3.5, 7.0];

/// The anim parameters this module raises.
const PARAMS: [&str; 4] = ["carry_coffin", "axe", "hammer", "haul"];

/// A building plot.
#[derive(Debug, Clone, PartialEq)]
pub struct Plot {
    /// The middle of the frame, on the ground.
    pub at: DVec3,
    /// Along the frame toward its front.
    pub fwd: DVec3,
    /// The household it is for (its home room).
    pub owner: String,
}

impl Plot {
    pub fn side(&self) -> DVec3 {
        DVec3::Y.cross(self.fwd)
    }

    /// A frame-local point (across, up, along) in the world.
    pub fn world(&self, l: DVec3) -> DVec3 {
        self.at + self.side() * l.x + DVec3::Y * l.y + self.fwd * l.z
    }

    fn yaw(&self) -> Quat {
        Quat::from_rotation_y(self.fwd.x.atan2(self.fwd.z) as f32)
    }
}

/// A resident as the raising sees it.
#[derive(Debug, Clone)]
pub struct Hand {
    pub who: Entity,
    pub pos: DVec3,
    pub home: String,
    pub child: bool,
    /// A woodworker by trade, to lead the raising.
    pub master: bool,
    /// Its day has it asleep, or on watch, or at church: not to be called away.
    pub kept: bool,
    /// At its own time (to come and watch).
    pub free: bool,
    pub calm: bool,
    /// Far from anyone looking (its day kept by the clock).
    pub far: bool,
}

/// A timber.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece {
    /// A bent's post, either side (-1, 1).
    Post(usize, i8),
    /// A bent's tie beam.
    Beam(usize),
    /// A bent's pair of rafters and their collar.
    Rafters(usize),
    /// A wall plate, either side.
    Plate(i8),
    Ridge,
}

impl Piece {
    /// Its length (meters).
    pub fn len(self) -> f64 {
        match self {
            Piece::Post(..) => POST_H_M,
            Piece::Beam(_) => WIDTH_M + 0.5,
            Piece::Rafters(_) => rafter().1,
            Piece::Plate(_) | Piece::Ridge => (BENTS - 1) as f64 * BAY_M + 0.6,
        }
    }
}

/// One job of the day, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    Load(Piece),
    Raise(usize),
    Top,
    Ale,
}

/// The day's work, in order.
pub fn tasks() -> Vec<Task> {
    let mut t = Vec::new();
    for k in 0..BENTS {
        t.extend([
            Task::Load(Piece::Post(k, -1)),
            Task::Load(Piece::Post(k, 1)),
            Task::Load(Piece::Beam(k)),
            Task::Load(Piece::Rafters(k)),
            Task::Raise(k),
        ]);
    }
    t.extend([
        Task::Load(Piece::Plate(-1)),
        Task::Load(Piece::Plate(1)),
        Task::Load(Piece::Ridge),
        Task::Top,
        Task::Ale,
    ]);
    t
}

/// A rafter: its foot across (either side), its length, its pitch (radians).
fn rafter() -> (f64, f64, f64) {
    let foot = WIDTH_M * 0.5 + 0.25;
    (foot, foot.hypot(RISE_M), RISE_M.atan2(foot))
}

/// A bent's line along the frame.
fn bent_z(k: usize) -> f64 {
    (k as f64 - (BENTS - 1) as f64 * 0.5) * BAY_M
}

/// The pike pole (Animation's `pike_push`, a 1.8 m body): its slope's range (degrees), its
/// length and where the left hand holds it from the butt (m).
pub const PIKE_ANGLES: [f64; 2] = [10.0, 70.0];
const PIKE_LONG_M: f64 = 3.4;
const PIKE_LEFT_AT_M: f64 = 1.1;

/// Where a pike pole's spike is at rest at `angle` degrees above level: (up, ahead) of the
/// feet (m), as the anim crate holds it (the left hand higher as it steepens).
pub fn pike_tip(angle: f64) -> (f64, f64) {
    let a = angle.clamp(PIKE_ANGLES[0], PIKE_ANGLES[1]);
    let steep = (a - 25.0) / 40.0;
    let on = PIKE_LONG_M - PIKE_LEFT_AT_M;
    let r = a.to_radians();
    (
        1.15 + 0.35 * steep + on * r.sin(),
        0.36 + 0.06 * steep + on * r.cos(),
    )
}

/// The slope that puts the spike `up` m high (clamped to the range).
pub fn pike_angle_to(up: f64) -> f64 {
    let (mut lo, mut hi) = (PIKE_ANGLES[0], PIKE_ANGLES[1]);
    for _ in 0..30 {
        let mid = (lo + hi) * 0.5;
        if pike_tip(mid).0 < up {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo + hi) * 0.5
}

/// A pusher's pike to a bent leaning `lean` degrees (90 flat): the slope (degrees) and how far
/// from the bent's foot it stands (m) for the spike to meet the tie beam (or, while it lies
/// too flat for that, the rafters as high as the pole reaches). `back` takes it further up
/// the bent (a second rank).
fn pike_to_bent(lean: f64, back: f64) -> (f32, f64) {
    let l = lean.to_radians();
    let lowest = pike_tip(PIKE_ANGLES[0]).0;
    let tie = POST_H_M + 0.12 - back;
    let s = if SILL_Y_M + tie * l.cos() >= lowest {
        tie
    } else {
        ((lowest - SILL_Y_M) / l.cos().max(1e-3)).min(POST_H_M + RISE_M * 0.85)
    };
    let angle = pike_angle_to(SILL_Y_M + s * l.cos());
    let d = s * l.sin() + pike_tip(angle).1;
    (angle as f32, d.max(0.9))
}

/// A frame's state, kept from day to day.
#[derive(Debug, Clone)]
pub struct Frame {
    pub plot: Plot,
    /// Each task of [`tasks`] done.
    pub done: Vec<bool>,
    /// Each bent's lean from upright (degrees; 90 lying flat).
    pub lean: [f64; BENTS],
    /// The day it was finished.
    pub finished: Option<u64>,
    /// The topping-out bough is up.
    pub bough: bool,
    drawn: Drawn,
}

impl Frame {
    fn new(plot: Plot) -> Self {
        Frame {
            plot,
            done: vec![false; tasks().len()],
            lean: [90.0; BENTS],
            finished: None,
            bough: false,
            drawn: Drawn::default(),
        }
    }

    /// The first task not done.
    pub fn next(&self) -> Option<usize> {
        self.done.iter().position(|d| !d)
    }

    /// The bent's pieces laid, and whether it is braced.
    fn bent_key(&self, k: usize) -> (u8, bool) {
        let ts = tasks();
        let mut laid = 0u8;
        let mut braced = false;
        for (i, t) in ts.iter().enumerate() {
            match t {
                Task::Load(Piece::Post(b, s)) if *b == k && self.done[i] => {
                    laid |= if *s < 0 { 1 } else { 2 }
                }
                Task::Load(Piece::Beam(b)) if *b == k && self.done[i] => laid |= 4,
                Task::Load(Piece::Rafters(b)) if *b == k && self.done[i] => laid |= 8,
                Task::Raise(b) if *b == k && self.done[i] => braced = true,
                _ => {}
            }
        }
        (laid, braced)
    }

    /// The plates and ridge up (bits), and the bough.
    fn top_key(&self) -> (u8, bool) {
        let ts = tasks();
        let mut up = 0u8;
        let bough = self.bough;
        for (i, t) in ts.iter().enumerate() {
            if !self.done[i] {
                continue;
            }
            match t {
                Task::Load(Piece::Plate(s)) => up |= if *s < 0 { 1 } else { 2 },
                Task::Load(Piece::Ridge) => up |= 4,
                _ => {}
            }
        }
        (up, bough)
    }

    /// The timbers still in the stack (in the order they are taken), and its slot each.
    fn stacked(&self, carried: &[usize]) -> Vec<(usize, Piece)> {
        tasks()
            .iter()
            .enumerate()
            .filter_map(|(i, t)| match t {
                Task::Load(p) if !self.done[i] && !carried.contains(&i) => Some((i, *p)),
                _ => None,
            })
            .collect()
    }
}

/// What is drawn of a frame.
#[derive(Debug, Clone, Default)]
struct Drawn {
    base: Option<Entity>,
    bents: [Option<(Entity, (u8, bool))>; BENTS],
    /// The lean each bent was last drawn at.
    leans: [f64; BENTS],
    top: Option<(Entity, (u8, bool))>,
    stack: Option<(Entity, Vec<usize>)>,
}

/// A timber on its way from the stack.
#[derive(Debug, Clone)]
pub struct Carry {
    pub task: usize,
    pub piece: Piece,
    pub team: Vec<Entity>,
    pub step: CarryStep,
    since: f64,
    /// At the stack (middle, along it, height), the way to (middle on the ground), and where
    /// it ends (middle, along it).
    from: (DVec3, DVec3, f64),
    to: DVec3,
    lay: (DVec3, DVec3),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarryStep {
    Fetch,
    Lift,
    Walk,
    Set,
}

impl Carry {
    fn travel(&self) -> DVec3 {
        let d = (self.to - self.from.0).with_y(0.0);
        if d.length() < 0.3 {
            self.lay.1
        } else {
            d.normalize()
        }
    }

    fn walk_s(&self) -> f64 {
        flat(self.from.0, self.to) / PACE_MPS
    }

    /// Where the timber is now (middle) and along which way.
    pub fn pose(&self, now: f64, ground: f64) -> (DVec3, DVec3) {
        let t = now - self.since;
        let shoulder = ground + SHOULDER_Y_M;
        let mix_dir = |a: DVec3, b: DVec3, k: f64| {
            let b = if a.dot(b) < 0.0 { -b } else { b };
            a.lerp(b, k.clamp(0.0, 1.0)).normalize_or(b)
        };
        match self.step {
            CarryStep::Fetch => (self.from.0.with_y(self.from.2), self.from.1),
            CarryStep::Lift => {
                let k = (t / LIFT_S).clamp(0.0, 1.0);
                (
                    self.from
                        .0
                        .with_y(self.from.2 + (shoulder - self.from.2) * k),
                    mix_dir(self.from.1, self.travel(), k),
                )
            }
            CarryStep::Walk => {
                let k = (t / self.walk_s().max(0.1)).clamp(0.0, 1.0);
                (self.from.0.lerp(self.to, k).with_y(shoulder), self.travel())
            }
            CarryStep::Set => {
                let k = (t / SET_S).clamp(0.0, 1.0);
                let k = k * k * (3.0 - 2.0 * k);
                let p = self.to.with_y(shoulder).lerp(self.lay.0, k);
                (p, mix_dir(self.travel(), self.lay.1, k))
            }
        }
    }

    /// Where bearer `i` stands under it.
    fn slot(&self, i: usize, now: f64, ground: f64) -> (DVec3, DVec3) {
        let (mid, dir) = match self.step {
            // Set up high: they stay where they carried it to.
            CarryStep::Set if matches!(self.piece, Piece::Plate(_) | Piece::Ridge) => {
                (self.to, self.travel())
            }
            _ => self.pose(now, ground),
        };
        let dir = dir.with_y(0.0).normalize_or(DVec3::Z);
        let across = DVec3::new(-dir.z, 0.0, dir.x);
        let along = (self.piece.len() * 0.32).min(1.1);
        let (a, s) = match (self.team.len(), i) {
            (n, i) if n <= 2 => (if i == 0 { along } else { -along }, BEAR_SIDE_M),
            (_, 0) => (along, BEAR_SIDE_M),
            (_, 1) => (along, -BEAR_SIDE_M),
            (_, 2) => (-along, BEAR_SIDE_M),
            _ => (-along, -BEAR_SIDE_M),
        };
        let p = mid + dir * a + across * s;
        let face = if self.step == CarryStep::Walk {
            self.travel()
        } else {
            dir
        };
        (DVec3::new(p.x, ground, p.z), face)
    }
}

/// The steps of a raising day as the clock sees them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Gather,
    /// Carrying (and hewing) toward the next task.
    Work,
    /// Bent `k` with its crew going to their places.
    Ready(usize),
    Heave(usize),
    Peg(usize),
    Top,
    Ale,
}

/// A knot standing about the frame after.
#[derive(Debug, Clone)]
pub struct Knot {
    pub members: Vec<Entity>,
    pub centre: DVec3,
    pub speaker: usize,
    pub until: f64,
}

/// Today's raising at one frame.
#[derive(Debug, Clone)]
pub struct Run {
    pub frame: usize,
    pub day: u64,
    pub master: Entity,
    pub crew: Vec<Entity>,
    pub watchers: Vec<Entity>,
    pub phase: Phase,
    since: f64,
    pub carries: Vec<Carry>,
    pub heaves: u32,
    next_heave: f64,
    /// The bent's lean at the last heave (the pushers keep their feet till it is over).
    lean_at_heave: f64,
    /// On the ropes and pushing for the bent being raised.
    pub ropes: Vec<Entity>,
    pub pushers: Vec<Entity>,
    pub knots: Vec<Knot>,
    chops: HashMap<Entity, f64>,
    cheered: bool,
    toasted: bool,
}

/// The town's building plots and their raisings.
#[derive(Resource, Debug, Default)]
pub struct Raising {
    /// Raise nothing (films' before).
    pub quiet: bool,
    pub frames: Vec<Frame>,
    pub runs: Vec<Run>,
    pub(crate) said: Vec<(Entity, DVec3, BarkLine)>,
    pub(crate) triggers: Vec<(Entity, &'static str)>,
    left: Vec<Entity>,
    at: HashMap<Entity, DVec3>,
    /// Ropes and carried timbers drawn this step.
    flying: Vec<Entity>,
    now: f64,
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

/// The stack beside the frame: its middle (frame-local) and along it.
fn stack_at() -> DVec3 {
    DVec3::new(WIDTH_M * 0.5 + 2.2, 0.0, 0.4)
}

/// A timber's slot in the stack (frame-local middle, its height): the first taken on top.
fn stack_slot(n: usize, of: usize) -> (DVec3, f64) {
    let j = of.saturating_sub(1).saturating_sub(n);
    let layer = j / 4;
    let col = j % 4;
    let s = stack_at();
    (
        DVec3::new(s.x + (col as f64 - 1.5) * 0.3, 0.0, s.z),
        0.22 + layer as f64 * 0.2,
    )
}

/// The hewing log on its trestles (frame-local middle) and the hewers' places either side.
fn log_at() -> DVec3 {
    DVec3::new(WIDTH_M * 0.5 + 2.2, 0.0, ROOM_M[2] + 2.2)
}

/// Where a piece ends (frame-local middle, along it) and where it is carried to (frame-local,
/// on the ground).
fn lay_of(p: Piece) -> (DVec3, DVec3, DVec3) {
    let x = DVec3::X;
    let z = DVec3::Z;
    let top = SILL_Y_M + POST_H_M + 0.24;
    match p {
        Piece::Post(k, s) => {
            let m = DVec3::new(
                s as f64 * WIDTH_M * 0.5,
                SILL_Y_M,
                bent_z(k) + POST_H_M * 0.5,
            );
            (m, z, m.with_y(0.0))
        }
        Piece::Beam(k) => {
            let m = DVec3::new(0.0, SILL_Y_M, bent_z(k) + POST_H_M + 0.12);
            (m, x, m.with_y(0.0))
        }
        Piece::Rafters(k) => {
            let m = DVec3::new(0.0, SILL_Y_M, bent_z(k) + POST_H_M + 0.24 + RISE_M * 0.5);
            (m, x, m.with_y(0.0))
        }
        Piece::Plate(s) => {
            let m = DVec3::new(s as f64 * WIDTH_M * 0.5, top + 0.1, 0.0);
            (m, z, DVec3::new(s as f64 * (WIDTH_M * 0.5 + 1.0), 0.0, 0.0))
        }
        Piece::Ridge => {
            let m = DVec3::new(0.0, top + RISE_M - 0.05, 0.0);
            (m, z, DVec3::new(WIDTH_M * 0.5 + 1.0, 0.0, 0.0))
        }
    }
}

impl Raising {
    pub fn busy(&self, who: Entity) -> bool {
        self.runs
            .iter()
            .any(|r| r.master == who || r.crew.contains(&who) || r.watchers.contains(&who))
    }

    /// On a rope hauling a bent up.
    pub fn hauling(&self, who: Entity) -> bool {
        self.runs
            .iter()
            .any(|r| matches!(r.phase, Phase::Heave(_)) && r.ropes.contains(&who))
    }

    pub(crate) fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    /// The plots this step: a new one gets its frame (bare), one gone takes its frame away.
    pub(crate) fn know(&mut self, plots: &[Plot], commands: &mut Commands) {
        let mut gone = Vec::new();
        for (i, f) in self.frames.iter().enumerate() {
            if !plots
                .iter()
                .any(|p| flat(p.at, f.plot.at) < 0.3 && p.fwd.dot(f.plot.fwd) > 0.99)
            {
                gone.push(i);
            }
        }
        for i in gone.into_iter().rev() {
            if self.runs.iter().any(|r| r.frame == i) {
                continue;
            }
            let f = self.frames.remove(i);
            undraw(commands, &f.drawn);
            for r in &mut self.runs {
                if r.frame > i {
                    r.frame -= 1;
                }
            }
        }
        for p in plots {
            if !self
                .frames
                .iter()
                .any(|f| flat(p.at, f.plot.at) < 0.3 && p.fwd.dot(f.plot.fwd) > 0.99)
            {
                self.frames.push(Frame::new(p.clone()));
            }
        }
    }

    /// One step: a raising begun on a fair working morning, and each going on.
    #[allow(clippy::too_many_arguments)]
    pub fn tend(
        &mut self,
        hands: &[Hand],
        homes: &HashMap<String, DVec3>,
        working: bool,
        fair: bool,
        day: u64,
        hour: f64,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        let dt = (now - self.now).clamp(0.0, 0.5);
        self.now = now;
        self.triggers.clear();
        self.at.clear();
        for h in hands {
            self.at.insert(h.who, h.pos);
        }
        if self.quiet {
            for r in std::mem::take(&mut self.runs) {
                self.release(&r);
            }
            return;
        }
        if working
            && fair
            && (RAISE_H[0]..RAISE_H[1]).contains(&hour)
            && self.runs.is_empty()
            && let Some(fi) = self
                .frames
                .iter()
                .position(|f| f.finished.is_none() && f.next().is_some())
        {
            self.begin(fi, hands, homes, day, now, events);
        }
        let mut runs = std::mem::take(&mut self.runs);
        runs.retain_mut(|r| self.step_run(r, hands, day, hour, now, dt, events));
        self.runs = runs;
    }

    fn begin(
        &mut self,
        fi: usize,
        hands: &[Hand],
        homes: &HashMap<String, DVec3>,
        day: u64,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        let plot = self.frames[fi].plot.clone();
        let able = |h: &&Hand| h.calm && !h.kept && !h.child;
        // The nearest households first, the plot's own before all.
        let far = |home: &str| {
            if home == plot.owner {
                -1.0
            } else {
                homes.get(home).map_or(f64::INFINITY, |d| flat(*d, plot.at))
            }
        };
        let mut grown: Vec<&Hand> = hands.iter().filter(able).collect();
        grown.sort_by(|a, b| {
            far(&a.home)
                .total_cmp(&far(&b.home))
                .then_with(|| a.home.cmp(&b.home))
        });
        grown.retain(|h| far(&h.home).is_finite() || h.master);
        let master = hands
            .iter()
            .filter(able)
            .filter(|h| h.master)
            .min_by(|a, b| flat(a.pos, plot.at).total_cmp(&flat(b.pos, plot.at)))
            .or_else(|| grown.first().copied());
        let Some(master) = master.map(|m| m.who) else {
            return;
        };
        let crew: Vec<Entity> = grown
            .iter()
            .map(|h| h.who)
            .filter(|&e| e != master)
            .take(CREW_MOST)
            .collect();
        if crew.len() < CREW_LEAST {
            return;
        }
        let away = |e: &Entity| hands.iter().any(|h| h.who == *e && h.far);
        if std::iter::once(&master)
            .chain(crew.iter())
            .filter(|e| away(e))
            .count()
            * 2
            > crew.len() + 1
        {
            self.finish_unseen(fi, day, events);
            return;
        }
        let households: Vec<&str> = grown
            .iter()
            .filter(|h| crew.contains(&h.who))
            .map(|h| h.home.as_str())
            .collect();
        let mut watchers: Vec<&Hand> = hands
            .iter()
            .filter(|h| h.calm && !h.kept && h.who != master && !crew.contains(&h.who))
            .filter(|h| {
                (h.child && households.contains(&h.home.as_str()))
                    || (h.free && flat(h.pos, plot.at) < WATCH_FROM_M)
            })
            .collect();
        watchers.sort_by(|a, b| flat(a.pos, plot.at).total_cmp(&flat(b.pos, plot.at)));
        let watchers: Vec<Entity> = watchers.iter().take(WATCHERS).map(|h| h.who).collect();
        events.push(StoryEvent {
            kind: "raising".into(),
            actor: Some(master),
            place: plot.owner.clone(),
            ..Default::default()
        });
        self.said
            .push((master, plot.world(stack_at()), BarkLine::LetsRaise));
        self.runs.push(Run {
            frame: fi,
            day,
            master,
            crew,
            watchers,
            phase: Phase::Gather,
            since: now,
            carries: Vec::new(),
            heaves: 0,
            next_heave: now,
            lean_at_heave: 90.0,
            ropes: Vec::new(),
            pushers: Vec::new(),
            knots: Vec::new(),
            chops: HashMap::new(),
            cheered: false,
            toasted: false,
        });
    }

    /// A frame raised with nobody near to see it: all of it done at once.
    fn finish_unseen(&mut self, fi: usize, day: u64, events: &mut Vec<StoryEvent>) {
        let f = &mut self.frames[fi];
        f.done.iter_mut().for_each(|d| *d = true);
        f.lean = [0.0; BENTS];
        f.bough = true;
        f.finished = Some(day);
        events.push(StoryEvent {
            kind: "raising".into(),
            place: f.plot.owner.clone(),
            amount: 1.0,
            ..Default::default()
        });
    }

    fn release(&mut self, r: &Run) {
        // A bent left half up is let down again (it is raised again from the deck).
        if let Some(f) = self.frames.get_mut(r.frame) {
            for (i, t) in tasks().iter().enumerate() {
                if let Task::Raise(k) = t
                    && !f.done[i]
                {
                    f.lean[*k] = 90.0;
                }
            }
        }
        self.left.push(r.master);
        self.left.extend(r.crew.iter().copied());
        self.left.extend(r.watchers.iter().copied());
    }

    fn set(&mut self, r: &mut Run, p: Phase, now: f64) {
        r.phase = p;
        r.since = now;
    }

    #[allow(clippy::too_many_arguments)]
    fn step_run(
        &mut self,
        r: &mut Run,
        hands: &[Hand],
        day: u64,
        hour: f64,
        now: f64,
        dt: f64,
        events: &mut Vec<StoryEvent>,
    ) -> bool {
        let of = |who: Entity| hands.iter().find(|h| h.who == who);
        let ok = |who: Entity| of(who).is_some_and(|h| h.calm);
        // Nobody about to see it: the frame goes up by the clock.
        let far = std::iter::once(r.master)
            .chain(r.crew.iter().copied())
            .filter(|&e| of(e).is_some_and(|h| h.far))
            .count();
        if far * 2 > r.crew.len() + 1 && day == r.day {
            self.finish_unseen(r.frame, day, events);
            self.release(r);
            return false;
        }
        // The master called away: the next of the crew leads.
        if !ok(r.master) && !r.crew.is_empty() {
            self.left.push(r.master);
            r.master = r.crew.remove(0);
            r.ropes.retain(|e| *e != r.master);
            r.pushers.retain(|e| *e != r.master);
            r.carries.retain(|c| !c.team.contains(&r.master));
            for k in &mut r.knots {
                k.members.retain(|e| *e != r.master);
                k.speaker = 0;
            }
            if !r.knots.iter().any(|k| k.members.contains(&r.master))
                && let Some(k) = r.knots.first_mut()
            {
                k.members.push(r.master);
            }
        }
        // The troubled and the gone drop out; with too few, or the day over, it stops where
        // it is (the frame keeps what was done).
        let lost: Vec<Entity> = r
            .crew
            .iter()
            .chain(r.watchers.iter())
            .copied()
            .filter(|&e| !ok(e))
            .collect();
        if !lost.is_empty() {
            r.crew.retain(|e| !lost.contains(e));
            r.watchers.retain(|e| !lost.contains(e));
            r.ropes.retain(|e| !lost.contains(e));
            r.pushers.retain(|e| !lost.contains(e));
            for k in &mut r.knots {
                k.members.retain(|e| !lost.contains(e));
                k.speaker = 0;
            }
            // A carry that lost a bearer: put down where it was, picked up again later.
            r.carries
                .retain(|c| !c.team.iter().any(|e| lost.contains(e)));
            self.left.extend(lost);
        }
        if day != r.day || hour >= RAISE_H[2] || !ok(r.master) || r.crew.len() < CREW_LEAST {
            self.release(r);
            return false;
        }
        let f = &self.frames[r.frame];
        let plot = f.plot.clone();
        let ground = plot.at.y;
        let ts = tasks();
        let t = now - r.since;
        match r.phase {
            Phase::Gather => {
                let near = r
                    .crew
                    .iter()
                    .filter(|e| {
                        self.at
                            .get(e)
                            .is_some_and(|p| flat(*p, plot.world(stack_at())) < 6.0)
                    })
                    .count();
                if near * 3 >= r.crew.len() * 2 || t > GATHER_MOST_S {
                    self.set(r, Phase::Work, now);
                }
            }
            Phase::Work => {
                let next = f.next();
                match next.map(|i| (i, ts[i])) {
                    None => {
                        self.release(r);
                        return false;
                    }
                    Some((_, Task::Raise(k))) if r.carries.is_empty() => {
                        self.ready(r, k, now);
                    }
                    Some((_, Task::Top)) if r.carries.is_empty() => {
                        self.set(r, Phase::Top, now);
                        self.frames[r.frame].bough = true;
                        events.push(StoryEvent {
                            kind: "topping_out".into(),
                            actor: Some(r.master),
                            place: plot.owner.clone(),
                            ..Default::default()
                        });
                    }
                    Some((_, Task::Ale)) => {
                        self.ale(r, now);
                    }
                    _ => {}
                }
                if r.phase == Phase::Work {
                    self.dispatch(r, now);
                }
            }
            Phase::Ready(k) => {
                let placed = r
                    .pushers
                    .iter()
                    .chain(r.ropes.iter())
                    .filter(|e| {
                        let goal = self.goal_of(**e).map(|g| g.at);
                        goal.zip(self.at.get(e))
                            .is_some_and(|(g, p)| flat(g, *p) < 1.0)
                    })
                    .count();
                if placed * 4 >= (r.pushers.len() + r.ropes.len()) * 3 || t > READY_MOST_S {
                    r.heaves = 0;
                    r.next_heave = now + 1.0;
                    self.set(r, Phase::Heave(k), now);
                }
            }
            Phase::Heave(k) => {
                if now >= r.next_heave && r.heaves < HEAVES {
                    r.heaves += 1;
                    r.next_heave = now + HEAVE_S;
                    r.lean_at_heave = self.frames[r.frame].lean[k];
                    if r.heaves % 2 == 1 {
                        self.said
                            .push((r.master, self.at[&r.master], BarkLine::Heave));
                    }
                    for p in r.pushers.clone() {
                        self.triggers.push((p, "heave"));
                    }
                    events.push(StoryEvent {
                        kind: "heave".into(),
                        actor: Some(r.master),
                        place: plot.owner.clone(),
                        amount: k as f64,
                        ..Default::default()
                    });
                }
                // Up a little with each heave, as the spikes are driven home (from
                // [`LIFT_FROM_S`] into it), at most so fast.
                let into = now - (r.next_heave - HEAVE_S);
                let heaves = if into >= LIFT_FROM_S {
                    r.heaves
                } else {
                    r.heaves.saturating_sub(1)
                };
                let goal = 90.0 * (1.0 - heaves as f64 / HEAVES as f64);
                let f = &mut self.frames[r.frame];
                f.lean[k] = (f.lean[k] - TURN_DEG_S * dt).max(goal).min(f.lean[k]);
                if r.heaves >= HEAVES && f.lean[k] <= 0.01 {
                    f.lean[k] = 0.0;
                    events.push(StoryEvent {
                        kind: "raised".into(),
                        actor: Some(r.master),
                        place: plot.owner.clone(),
                        amount: k as f64,
                        ..Default::default()
                    });
                    self.set(r, Phase::Peg(k), now);
                }
            }
            Phase::Peg(k) => {
                if t >= PEG_S {
                    let i = ts.iter().position(|x| *x == Task::Raise(k)).unwrap();
                    self.frames[r.frame].done[i] = true;
                    r.ropes.clear();
                    r.pushers.clear();
                    self.set(r, Phase::Work, now);
                }
            }
            Phase::Top => {
                if !r.cheered && t > 1.5 {
                    r.cheered = true;
                    for e in r.crew.iter().chain(r.watchers.iter()) {
                        self.triggers.push((*e, "cheer"));
                    }
                }
                if !r.toasted && t > 5.0 {
                    r.toasted = true;
                    self.triggers.push((r.master, "toast"));
                    self.said
                        .push((r.master, self.at[&r.master], BarkLine::Topped));
                }
                if t >= TOP_S {
                    let i = ts.iter().position(|x| *x == Task::Top).unwrap();
                    self.frames[r.frame].done[i] = true;
                    self.left.append(&mut r.watchers);
                    self.ale(r, now);
                }
            }
            Phase::Ale => {
                for (ki, k) in r.knots.iter_mut().enumerate() {
                    if now >= k.until && !k.members.is_empty() {
                        let h = mix((r.day, ki, (now * 2.0) as u64));
                        let next = (k.speaker + 1 + (h % 2) as usize) % k.members.len();
                        k.speaker = next;
                        k.until = now + between(h >> 6, SPEAK_S);
                        if h % 3 == 0 {
                            let who = k.members[next];
                            let at = self.at.get(&who).copied().unwrap_or(k.centre);
                            self.said.push((who, at, BarkLine::Timbers));
                        }
                    }
                }
                if t >= ALE_S {
                    let i = ts.iter().position(|x| *x == Task::Ale).unwrap();
                    let f = &mut self.frames[r.frame];
                    f.done[i] = true;
                    f.finished = Some(day);
                    events.push(StoryEvent {
                        kind: "raising".into(),
                        actor: Some(r.master),
                        place: plot.owner.clone(),
                        amount: 1.0,
                        ..Default::default()
                    });
                    self.release(r);
                    return false;
                }
            }
        }
        // The carries.
        let mut finished = Vec::new();
        for c in &mut r.carries {
            let t = now - c.since;
            match c.step {
                CarryStep::Fetch => {
                    let placed = c.team.iter().enumerate().all(|(i, e)| {
                        let (s, _) = c.slot(i, now, ground);
                        self.at.get(e).is_some_and(|p| flat(*p, s) < 0.7)
                    });
                    if placed || t > FETCH_MOST_S {
                        c.step = CarryStep::Lift;
                        c.since = now;
                        for e in &c.team {
                            self.triggers.push((*e, "lift"));
                        }
                        self.said.push((c.team[0], c.from.0, BarkLine::Lift));
                    }
                }
                CarryStep::Lift if t >= LIFT_S => {
                    c.step = CarryStep::Walk;
                    c.since = now;
                }
                CarryStep::Walk if t >= c.walk_s() => {
                    c.step = CarryStep::Set;
                    c.since = now;
                    for e in &c.team {
                        self.triggers.push((*e, "set_down"));
                    }
                }
                CarryStep::Set if t >= SET_S => finished.push(c.task),
                _ => {}
            }
        }
        if !finished.is_empty() {
            r.carries.retain(|c| !finished.contains(&c.task));
            for i in finished {
                self.frames[r.frame].done[i] = true;
            }
        }
        // Hewing at the log.
        if matches!(r.phase, Phase::Work | Phase::Gather) {
            for e in self.hewers(r) {
                let due = r.chops.entry(e).or_insert(now + 0.5);
                if now >= *due {
                    *due = now + CHOP_S;
                    self.triggers.push((e, "chop"));
                }
            }
        }
        true
    }

    /// Crew free of the carrying, the master aside.
    fn spare(r: &Run) -> Vec<Entity> {
        r.crew
            .iter()
            .copied()
            .filter(|e| !r.carries.iter().any(|c| c.team.contains(e)))
            .collect()
    }

    /// The two at the log: the first two spare.
    fn hewers(&self, r: &Run) -> Vec<Entity> {
        if !matches!(r.phase, Phase::Work | Phase::Gather) {
            return Vec::new();
        }
        Self::spare(r).into_iter().take(2).collect()
    }

    fn team_size(r: &Run) -> usize {
        if r.crew.len() >= 4 { 4 } else { 2 }
    }

    /// Teams sent to the stack for the next timbers.
    fn dispatch(&mut self, r: &mut Run, now: f64) {
        let ts = tasks();
        let f = &self.frames[r.frame];
        let Some(first) = f.next() else { return };
        let size = Self::team_size(r);
        let carried: Vec<usize> = r.carries.iter().map(|c| c.task).collect();
        let stacked = f.stacked(&carried);
        let total = ts.iter().filter(|t| matches!(t, Task::Load(_))).count();
        let ordinal = |task: usize| {
            ts[..task]
                .iter()
                .filter(|t| matches!(t, Task::Load(_)))
                .count()
        };
        // The loads before the next raise (or the top), not yet carried.
        let stop = ts[first..]
            .iter()
            .position(|t| !matches!(t, Task::Load(_)))
            .map_or(ts.len(), |p| p + first);
        for (task, piece) in stacked {
            if task < first || task >= stop {
                continue;
            }
            // At most two teams at once; the spare make a team.
            if r.carries.len() >= 2 {
                break;
            }
            let spare = Self::spare(r);
            if spare.len() < size {
                break;
            }
            // The two at the log keep hewing while another team can be made.
            let team: Vec<Entity> = if spare.len() >= size + 2 {
                spare[2..2 + size].to_vec()
            } else {
                spare[..size].to_vec()
            };
            let (slot, h) = stack_slot(ordinal(task), total);
            let (lay, dir, to) = lay_of(piece);
            let plot = &f.plot;
            let w = |l: DVec3| plot.world(l);
            let wdir = |l: DVec3| (plot.side() * l.x + plot.fwd * l.z).normalize_or(plot.fwd);
            r.carries.push(Carry {
                task,
                piece,
                team,
                step: CarryStep::Fetch,
                since: now,
                from: (w(slot), plot.fwd, plot.at.y + h),
                to: w(to),
                lay: (w(lay), wdir(dir)),
            });
        }
    }

    /// Bent `k` to be raised: who pushes, who hauls.
    fn ready(&mut self, r: &mut Run, k: usize, now: f64) {
        let mut crew = r.crew.clone();
        r.ropes.clear();
        if crew.len() >= 6 {
            r.ropes = crew.drain(..2).collect();
        }
        r.pushers = crew.into_iter().take(6).collect();
        self.set(r, Phase::Ready(k), now);
    }

    /// After: knots of the crew before the frame.
    fn ale(&mut self, r: &mut Run, now: f64) {
        let plot = self.frames[r.frame].plot.clone();
        let mut all: Vec<Entity> = vec![r.master];
        all.extend(r.crew.iter().copied());
        let n = all.len().div_ceil(4).max(1);
        let front = bent_z(BENTS - 1) + 4.0;
        r.knots = (0..n)
            .map(|i| {
                let x = (i as f64 - (n - 1) as f64 * 0.5) * 3.4;
                Knot {
                    members: all.iter().skip(i).step_by(n).copied().collect(),
                    centre: plot.world(DVec3::new(x, 0.0, front + (i % 2) as f64 * 1.2)),
                    speaker: 0,
                    until: now,
                }
            })
            .filter(|k| !k.members.is_empty())
            .collect();
        self.set(r, Phase::Ale, now);
    }

    /// What one at a raising wants: where to be, which way to face, its params.
    pub fn goal_of(&self, who: Entity) -> Option<RaiseGoal> {
        let r = self
            .runs
            .iter()
            .find(|r| r.master == who || r.crew.contains(&who) || r.watchers.contains(&who))?;
        let f = &self.frames[r.frame];
        let plot = &f.plot;
        let ground = plot.at.y;
        let now = self.now;
        let w = |l: DVec3| plot.world(l);
        let toward = |from: DVec3, to: DVec3| (to - from).with_y(0.0).normalize_or(plot.fwd);
        let stand = |at: DVec3, face: DVec3| RaiseGoal {
            at,
            face,
            params: [false; 4],
            hands: (0.0, 0),
            look: None,
            follow: false,
            walk: false,
            pike: 0.0,
        };
        // The bent at work now, and the middle of the frame's work.
        let work_k = match r.phase {
            Phase::Ready(k) | Phase::Heave(k) | Phase::Peg(k) => Some(k),
            _ => None,
        };
        let busy_at = r
            .carries
            .first()
            .map(|c| c.pose(now, ground).0)
            .unwrap_or_else(|| w(DVec3::new(0.0, 1.0, 0.0)));
        // Watchers: in a row along the far side, the children in front.
        if let Some(i) = r.watchers.iter().position(|e| *e == who) {
            let z = (i as f64 - (r.watchers.len() - 1) as f64 * 0.5) * 1.1 + 0.6;
            let at = w(DVec3::new(ROOM_M[0] + 0.6, 0.0, z));
            let look = work_k.map_or(busy_at, |k| w(DVec3::new(0.0, 2.0, bent_z(k))));
            let mut g = stand(at, toward(at, w(DVec3::new(0.0, 0.0, z))));
            g.look = Some(look);
            return Some(g);
        }
        // After: in its knot.
        if let Some(k) = r.knots.iter().find(|k| k.members.contains(&who)) {
            let i = k.members.iter().position(|m| *m == who).unwrap();
            let n = k.members.len().max(2) as f64;
            let rr = 0.62 + 0.1 * n;
            let a = i as f64 / n * std::f64::consts::TAU + 0.4;
            let at = k.centre + DVec3::new(a.cos(), 0.0, a.sin()) * rr;
            let speaking = k.speaker == i;
            let speaker = self
                .at
                .get(&k.members[k.speaker])
                .copied()
                .unwrap_or(k.centre);
            let kind = (mix((r.day, i, k.centre.x.to_bits(), (now / 3.0) as u64)) % 4) as u8;
            return Some(RaiseGoal {
                at,
                face: toward(at, k.centre),
                params: [false; 4],
                hands: if speaking { (1.0, kind) } else { (0.0, 0) },
                look: Some(if speaking { k.centre } else { speaker } + DVec3::Y * 1.5),
                follow: false,
                walk: false,
                pike: 0.0,
            });
        }
        // Topping out: before the front gable, the master nearest.
        if r.phase == Phase::Top {
            let all: Vec<Entity> = r.crew.clone();
            let front = bent_z(BENTS - 1) + 3.2;
            let bough = w(DVec3::new(
                0.0,
                SILL_Y_M + POST_H_M + RISE_M,
                bent_z(BENTS - 1),
            ));
            let at = if r.master == who {
                w(DVec3::new(0.0, 0.0, front - 1.0))
            } else {
                let i = all.iter().position(|e| *e == who).unwrap_or(0);
                let n = all.len().max(1) as f64;
                let a = (i as f64 + 0.5) / n - 0.5;
                w(DVec3::new(a * 6.0, 0.0, front + 0.6 + a.abs() * 1.4))
            };
            let mut g = stand(at, toward(at, bough));
            g.look = Some(bough);
            return Some(g);
        }
        // The master: directing the carrying, calling the heaves.
        if r.master == who {
            let at = match work_k {
                Some(k) => w(DVec3::new(WIDTH_M * 0.5 + 1.8, 0.0, bent_z(k) + 1.4)),
                None => w(DVec3::new(-WIDTH_M * 0.5 - 1.4, 0.0, 0.8)),
            };
            let look = work_k.map_or(busy_at, |k| {
                let lean = f.lean[k].to_radians();
                let top = SILL_Y_M + POST_H_M + 0.24 + RISE_M;
                w(DVec3::new(
                    0.0,
                    SILL_Y_M + top * lean.cos(),
                    bent_z(k) + top * lean.sin(),
                ))
            });
            let calling = matches!(r.phase, Phase::Heave(_) | Phase::Gather);
            let kind = (mix((r.day, (now / 2.5) as u64)) % 3) as u8;
            return Some(RaiseGoal {
                at,
                face: toward(at, look),
                params: [false; 4],
                hands: if calling { (1.0, kind) } else { (0.0, 0) },
                look: Some(look),
                follow: false,
                walk: false,
                pike: 0.0,
            });
        }
        // Under a timber.
        if let Some(c) = r.carries.iter().find(|c| c.team.contains(&who)) {
            let i = c.team.iter().position(|e| *e == who).unwrap();
            let (at, face) = c.slot(i, now, ground);
            let on = matches!(c.step, CarryStep::Lift | CarryStep::Walk);
            return Some(RaiseGoal {
                at,
                face,
                params: [on, false, false, false],
                hands: (0.0, 0),
                look: None,
                follow: c.step != CarryStep::Fetch,
                walk: c.step == CarryStep::Walk,
                pike: 0.0,
            });
        }
        // Raising a bent: on a rope, or under it with a pike.
        if let Some(k) = work_k {
            let z = bent_z(k);
            let top = SILL_Y_M + POST_H_M + 0.24 + RISE_M;
            if let Some(i) = r.ropes.iter().position(|e| *e == who) {
                let x = if i == 0 { -0.9 } else { 0.9 };
                let at = w(DVec3::new(x, 0.0, z - 4.2));
                let haul = matches!(r.phase, Phase::Heave(_));
                return Some(RaiseGoal {
                    at,
                    face: plot.fwd,
                    params: [false, false, false, haul],
                    hands: (0.0, 0),
                    look: Some(w(DVec3::new(0.0, top * 0.6, z))),
                    follow: false,
                    walk: false,
                    pike: 0.0,
                });
            }
            if let Some(i) = r.pushers.iter().position(|e| *e == who) {
                let n = r.pushers.len().max(1);
                if r.phase == Phase::Peg(k) && i < 2 {
                    // Pegging the feet and braces: at the post, facing it.
                    let s = if i == 0 { -1.0 } else { 1.0 };
                    let post = w(DVec3::new(s * WIDTH_M * 0.5, 0.0, z));
                    let at = w(DVec3::new(s * (WIDTH_M * 0.5 - 0.15), 0.0, z + 0.62));
                    return Some(RaiseGoal {
                        at,
                        face: toward(at, post),
                        params: [false, false, true, false],
                        hands: (0.0, 0),
                        look: None,
                        follow: false,
                        walk: false,
                        pike: 0.0,
                    });
                }
                // Under the bent with a pike pole to its tie beam, the pole sloped so its spike
                // meets the beam; feet kept through a shove, then in under it as it rises.
                let up = matches!(r.phase, Phase::Heave(_));
                let into = now - (r.next_heave - HEAVE_S);
                let feet_lean = if up && r.heaves > 0 && into < FEET_TILL_S {
                    r.lean_at_heave
                } else {
                    f.lean[k]
                };
                let stagger = if i % 2 == 0 { 0.0 } else { 0.3 };
                let (angle, _) = pike_to_bent(f.lean[k], stagger);
                let (_, d) = pike_to_bent(feet_lean, stagger);
                let x = (i as f64 - (n - 1) as f64 * 0.5) * (WIDTH_M * 0.85 / n.max(2) as f64);
                let at = w(DVec3::new(x, 0.0, z + d));
                return Some(RaiseGoal {
                    at,
                    face: -plot.fwd,
                    params: [false; 4],
                    hands: (0.0, 0),
                    look: None,
                    follow: up,
                    walk: up,
                    pike: angle,
                });
            }
            // Spare: stood by the stack watching.
            let i = r.crew.iter().position(|e| *e == who).unwrap_or(0);
            let at = w(stack_at() + DVec3::new(0.9, 0.0, -1.5 + i as f64 * 0.7));
            let mut g = stand(at, toward(at, w(DVec3::new(0.0, 0.0, z))));
            g.look = Some(w(DVec3::new(0.0, 2.0, z)));
            return Some(g);
        }
        // Hewing at the log.
        let hewers = self.hewers(r);
        if let Some(i) = hewers.iter().position(|e| *e == who) {
            let log = log_at();
            let s = if i == 0 { -1.0 } else { 1.0 };
            let at = w(log + DVec3::new(s * 0.62, 0.0, (i as f64 - 0.5) * 0.9));
            return Some(RaiseGoal {
                at,
                face: toward(at, w(log)),
                params: [false, r.phase == Phase::Work, false, false],
                hands: (0.0, 0),
                look: None,
                follow: false,
                walk: false,
                pike: 0.0,
            });
        }
        // Waiting a turn by the stack (or gathered there at first).
        let i = r.crew.iter().position(|e| *e == who).unwrap_or(0);
        let s = stack_at();
        let at = w(DVec3::new(s.x - 1.3, 0.0, s.z - 2.2 + i as f64 * 0.75));
        let mut g = stand(at, toward(at, busy_at));
        g.look = Some(busy_at);
        Some(g)
    }

    /// Held on its place once near it (or where it walks under a timber or a bent).
    pub fn held(&self, who: Entity, pos: DVec3) -> Option<(DVec3, DVec3, bool)> {
        let g = self.goal_of(who)?;
        (g.follow || flat(pos, g.at) < 0.8).then_some((g.at, g.face, g.walk))
    }

    /// The frames, the stack, the carried timbers and the ropes.
    pub(crate) fn show(&mut self, commands: &mut Commands) {
        for e in self.flying.drain(..) {
            if let Ok(mut ec) = commands.get_entity(e) {
                ec.despawn();
            }
        }
        let now = self.now;
        let carried: Vec<Vec<usize>> = (0..self.frames.len())
            .map(|fi| {
                self.runs
                    .iter()
                    .filter(|r| r.frame == fi)
                    .flat_map(|r| r.carries.iter().map(|c| c.task))
                    .collect()
            })
            .collect();
        for (fi, f) in self.frames.iter_mut().enumerate() {
            let plot = f.plot.clone();
            if f.drawn.base.is_none() {
                f.drawn.base = Some(draw_base(commands, &plot));
            }
            let stack: Vec<usize> = f.stacked(&carried[fi]).iter().map(|s| s.0).collect();
            if f.drawn.stack.as_ref().is_none_or(|s| s.1 != stack) {
                if let Some((e, _)) = f.drawn.stack.take()
                    && let Ok(mut ec) = commands.get_entity(e)
                {
                    ec.despawn();
                }
                let root = draw_stack(commands, &plot, &stack);
                f.drawn.stack = Some((root, stack));
            }
            for k in 0..BENTS {
                let key = f.bent_key(k);
                if key.0 == 0 {
                    continue;
                }
                let lean = f.lean[k];
                if f.drawn.bents[k].is_none_or(|b| b.1 != key) {
                    if let Some((e, _)) = f.drawn.bents[k].take()
                        && let Ok(mut ec) = commands.get_entity(e)
                    {
                        ec.despawn();
                    }
                    let root = draw_bent(commands, &plot, k, key, lean);
                    f.drawn.bents[k] = Some((root, key));
                    f.drawn.leans[k] = lean;
                } else if (f.drawn.leans[k] - lean).abs() > 0.05
                    && let Some((e, _)) = f.drawn.bents[k]
                    && let Ok(mut ec) = commands.get_entity(e)
                {
                    ec.insert(bent_transform(&plot, k, lean));
                    f.drawn.leans[k] = lean;
                }
            }
            let key = f.top_key();
            if (key.0 != 0 || key.1) && f.drawn.top.is_none_or(|t| t.1 != key) {
                if let Some((e, _)) = f.drawn.top.take()
                    && let Ok(mut ec) = commands.get_entity(e)
                {
                    ec.despawn();
                }
                f.drawn.top = Some((draw_top(commands, &plot, key), key));
            }
        }
        // The timbers on shoulders and the ropes to a rising bent.
        let wood = StandardMaterial::hex(0xa77b4f).with_roughness(0.85);
        let hemp = StandardMaterial::hex(0xb59a6a).with_roughness(0.95);
        for r in &self.runs {
            let f = &self.frames[r.frame];
            let ground = f.plot.at.y;
            for c in &r.carries {
                for (mid, dir) in timber_poses(c, now, ground) {
                    let rot = Quat::from_rotation_arc(Vec3::X, dir.as_vec3().normalize_or(Vec3::X));
                    let (w, h) = section(c.piece);
                    let e = commands
                        .spawn((
                            Name::new("carried timber"),
                            Transform {
                                translation: mid,
                                rotation: rot,
                                ..Default::default()
                            },
                            MeshRenderer::new(
                                Shape::Cuboid {
                                    size: [c.piece.len() as f32, h, w],
                                },
                                wood,
                            ),
                        ))
                        .id();
                    self.flying.push(e);
                }
            }
            if let Phase::Ready(k) | Phase::Heave(k) = r.phase {
                let lean = f.lean[k].to_radians();
                let top = SILL_Y_M + POST_H_M + 0.24 + RISE_M * 0.6;
                let tie = f.plot.world(DVec3::new(
                    0.0,
                    SILL_Y_M + top * lean.cos(),
                    bent_z(k) + top * lean.sin(),
                ));
                for e in &r.ropes {
                    let Some(p) = self.at.get(e) else { continue };
                    let hand = *p + f.plot.fwd * 0.45 + DVec3::Y * 1.15;
                    let d = tie - hand;
                    let len = d.length();
                    if len < 0.2 {
                        continue;
                    }
                    let rope = commands
                        .spawn((
                            Name::new("raising rope"),
                            Transform {
                                translation: hand + d * 0.5,
                                rotation: Quat::from_rotation_arc(Vec3::Y, (d / len).as_vec3()),
                                ..Default::default()
                            },
                            MeshRenderer::new(
                                Shape::Cylinder {
                                    radius: 0.018,
                                    height: len as f32,
                                    segments: 6,
                                },
                                hemp,
                            ),
                        ))
                        .id();
                    self.flying.push(rope);
                }
            }
        }
    }
}

/// What one at a raising wants this step.
#[derive(Debug, Clone)]
pub struct RaiseGoal {
    pub at: DVec3,
    pub face: DVec3,
    /// `carry_coffin`, `axe`, `hammer`, `haul`.
    pub params: [bool; 4],
    pub hands: (f32, u8),
    pub look: Option<DVec3>,
    /// Held on its place wherever it is (it walks under a moving timber or a rising bent).
    pub follow: bool,
    /// Walking while held.
    pub walk: bool,
    /// A pike pole held at this slope (degrees above level; 0 none).
    pub pike: f32,
}

/// A timber's section (width, height).
fn section(p: Piece) -> (f32, f32) {
    match p {
        Piece::Post(..) => (0.2, 0.2),
        Piece::Beam(_) => (0.22, 0.24),
        Piece::Rafters(_) => (0.16, 0.16),
        Piece::Plate(_) => (0.2, 0.2),
        Piece::Ridge => (0.16, 0.2),
    }
}

/// The timbers carried (two rafters side by side).
fn timber_poses(c: &Carry, now: f64, ground: f64) -> Vec<(DVec3, DVec3)> {
    let (mid, dir) = c.pose(now, ground);
    if matches!(c.piece, Piece::Rafters(_)) {
        let across = DVec3::new(-dir.z, 0.0, dir.x).normalize_or(DVec3::X);
        vec![(mid + across * 0.1, dir), (mid - across * 0.1, dir)]
    } else {
        vec![(mid, dir)]
    }
}

fn undraw(commands: &mut Commands, d: &Drawn) {
    let roots = d
        .base
        .into_iter()
        .chain(d.bents.iter().flatten().map(|b| b.0))
        .chain(d.top.iter().map(|t| t.0))
        .chain(d.stack.iter().map(|s| s.0));
    for e in roots {
        if let Ok(mut ec) = commands.get_entity(e) {
            ec.despawn();
        }
    }
}

fn timber() -> StandardMaterial {
    StandardMaterial::hex(0xa77b4f).with_roughness(0.85)
}

/// A piece in a root's own space: a beam of `size` (its length along X) at `at`, turned
/// `roll` about Z (in the bent's plane) or `yaw` about Y.
fn beam(
    commands: &mut Commands,
    root: Entity,
    mat: StandardMaterial,
    size: [f32; 3],
    at: DVec3,
    rotation: Quat,
) {
    commands.spawn((
        Transform {
            translation: at,
            rotation,
            ..Default::default()
        },
        MeshRenderer::new(Shape::Cuboid { size }, mat),
        ChildOf(root),
    ));
}

/// The sills on their stone pads.
fn draw_base(commands: &mut Commands, plot: &Plot) -> Entity {
    let root = commands
        .spawn((
            Name::new(format!("building plot of {}", plot.owner)),
            Transform {
                translation: plot.at,
                rotation: plot.yaw(),
                ..Default::default()
            },
        ))
        .id();
    let stone = StandardMaterial::hex(0x8d8a83).with_roughness(0.95);
    let sill = StandardMaterial::hex(0x8a6440).with_roughness(0.9);
    let len = (BENTS - 1) as f64 * BAY_M;
    let y = SILL_Y_M - 0.11;
    for s in [-1.0, 1.0] {
        for k in 0..BENTS {
            beam(
                commands,
                root,
                stone,
                [0.5, 0.14, 0.5],
                DVec3::new(s * WIDTH_M * 0.5, 0.07, bent_z(k)),
                Quat::IDENTITY,
            );
        }
        beam(
            commands,
            root,
            sill,
            [0.24, 0.22, (len + 0.5) as f32],
            DVec3::new(s * WIDTH_M * 0.5, y, 0.0),
            Quat::IDENTITY,
        );
    }
    for k in 0..BENTS {
        beam(
            commands,
            root,
            sill,
            [WIDTH_M as f32 - 0.24, 0.2, 0.22],
            DVec3::new(0.0, y - 0.01, bent_z(k)),
            Quat::IDENTITY,
        );
    }
    // The hewing log on two trestles.
    let log = log_at();
    for s in [-1.0, 1.0] {
        let p = log + DVec3::new(0.0, 0.0, s * 1.0);
        beam(
            commands,
            root,
            sill,
            [0.7, 0.08, 0.1],
            p + DVec3::Y * 0.56,
            Quat::IDENTITY,
        );
        for l in [-1.0, 1.0] {
            beam(
                commands,
                root,
                sill,
                [0.07, 0.6, 0.07],
                p + DVec3::new(l * 0.26, 0.28, 0.0),
                Quat::from_rotation_z(l as f32 * 0.25),
            );
        }
    }
    commands.spawn((
        Transform {
            translation: log + DVec3::Y * 0.78,
            rotation: Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
            ..Default::default()
        },
        MeshRenderer::new(
            Shape::Cylinder {
                radius: 0.17,
                height: 3.0,
                segments: 12,
            },
            StandardMaterial::hex(0x7a5a3a).with_roughness(0.95),
        ),
        ChildOf(root),
    ));
    // The stack's two bearers.
    let s = stack_at();
    for z in [-1.8, 0.0, 1.8] {
        beam(
            commands,
            root,
            sill,
            [1.5, 0.12, 0.14],
            DVec3::new(s.x, 0.06, s.z + z),
            Quat::IDENTITY,
        );
    }
    root
}

/// The timbers still stacked.
fn draw_stack(commands: &mut Commands, plot: &Plot, stack: &[usize]) -> Entity {
    let root = commands
        .spawn((
            Name::new("timber stack"),
            Transform {
                translation: plot.at,
                rotation: plot.yaw(),
                ..Default::default()
            },
        ))
        .id();
    let ts = tasks();
    let total = ts.iter().filter(|t| matches!(t, Task::Load(_))).count();
    for &task in stack {
        let Task::Load(p) = ts[task] else { continue };
        let ordinal = ts[..task]
            .iter()
            .filter(|t| matches!(t, Task::Load(_)))
            .count();
        let (slot, h) = stack_slot(ordinal, total);
        let (w, hh) = section(p);
        beam(
            commands,
            root,
            timber(),
            [w, hh, p.len() as f32],
            slot.with_y(h),
            Quat::IDENTITY,
        );
    }
    root
}

/// A bent's root: at its line on the sills, leaning `lean` degrees from upright toward the
/// frame's front.
fn bent_transform(plot: &Plot, k: usize, lean: f64) -> Transform {
    Transform {
        translation: plot.world(DVec3::new(0.0, SILL_Y_M, bent_z(k))),
        rotation: plot.yaw() * Quat::from_rotation_x(lean.to_radians() as f32),
        ..Default::default()
    }
}

/// A bent: posts, tie beam, rafters and collar as laid, the braces once pegged.
fn draw_bent(
    commands: &mut Commands,
    plot: &Plot,
    k: usize,
    (laid, braced): (u8, bool),
    lean: f64,
) -> Entity {
    let root = commands
        .spawn((
            Name::new(format!("bent {k}")),
            bent_transform(plot, k, lean),
        ))
        .id();
    let mat = timber();
    let w = WIDTH_M * 0.5;
    for (bit, s) in [(1u8, -1.0), (2, 1.0)] {
        if laid & bit != 0 {
            beam(
                commands,
                root,
                mat,
                [0.2, POST_H_M as f32, 0.2],
                DVec3::new(s * w, POST_H_M * 0.5, 0.0),
                Quat::IDENTITY,
            );
        }
    }
    if laid & 4 != 0 {
        beam(
            commands,
            root,
            mat,
            [(WIDTH_M + 0.5) as f32, 0.24, 0.22],
            DVec3::new(0.0, POST_H_M + 0.12, 0.0),
            Quat::IDENTITY,
        );
    }
    if laid & 8 != 0 {
        let (foot, len, pitch) = rafter();
        let base = POST_H_M + 0.24;
        for s in [-1.0f64, 1.0] {
            let mid = DVec3::new(s * foot * 0.5, base + RISE_M * 0.5, 0.0);
            beam(
                commands,
                root,
                mat,
                [len as f32 + 0.1, 0.16, 0.16],
                mid,
                Quat::from_rotation_z((-s * pitch) as f32),
            );
        }
        let up = 0.55;
        beam(
            commands,
            root,
            mat,
            [(2.0 * foot * (1.0 - up)) as f32 + 0.1, 0.14, 0.12],
            DVec3::new(0.0, base + RISE_M * up, 0.0),
            Quat::IDENTITY,
        );
    }
    if braced && laid & 7 == 7 {
        let d = 0.75f64;
        for s in [-1.0f64, 1.0] {
            let a = DVec3::new(s * w, POST_H_M - d, 0.0);
            let b = DVec3::new(s * (w - d), POST_H_M, 0.0);
            let m = (a + b) * 0.5;
            let ang = (b.y - a.y).atan2(b.x - a.x);
            beam(
                commands,
                root,
                mat,
                [(d * std::f64::consts::SQRT_2) as f32 + 0.06, 0.12, 0.12],
                m,
                Quat::from_rotation_z(ang as f32),
            );
        }
    }
    root
}

/// The wall plates and ridge up, and the topping-out bough at the front gable.
fn draw_top(commands: &mut Commands, plot: &Plot, (up, bough): (u8, bool)) -> Entity {
    let root = commands
        .spawn((
            Name::new("frame plates and ridge"),
            Transform {
                translation: plot.at,
                rotation: plot.yaw(),
                ..Default::default()
            },
        ))
        .id();
    let mat = timber();
    let len = Piece::Ridge.len() as f32;
    for (bit, s) in [(1u8, -1.0), (2, 1.0)] {
        if up & bit != 0 {
            let (m, _, _) = lay_of(Piece::Plate(s as i8));
            beam(commands, root, mat, [0.2, 0.2, len], m, Quat::IDENTITY);
        }
    }
    if up & 4 != 0 {
        let (m, _, _) = lay_of(Piece::Ridge);
        beam(commands, root, mat, [0.16, 0.2, len], m, Quat::IDENTITY);
    }
    if bough {
        let peak = DVec3::new(
            0.0,
            SILL_Y_M + POST_H_M + 0.24 + RISE_M + 0.05,
            bent_z(BENTS - 1) + 0.15,
        );
        let green = StandardMaterial::hex(0x2f5a2a).with_roughness(0.9);
        let ribbon = StandardMaterial::hex(0xb8322a).with_roughness(0.7);
        beam(
            commands,
            root,
            StandardMaterial::hex(0x5a4028).with_roughness(0.9),
            [0.06, 0.9, 0.06],
            peak + DVec3::Y * 0.45,
            Quat::IDENTITY,
        );
        for (i, (r, h)) in [(0.42f32, 0.7f32), (0.32, 0.6), (0.22, 0.5)]
            .into_iter()
            .enumerate()
        {
            commands.spawn((
                Transform::from_translation(peak + DVec3::Y * (0.55 + i as f64 * 0.3)),
                MeshRenderer::new(
                    Shape::Cone {
                        radius: r,
                        height: h,
                        segments: 12,
                    },
                    green,
                ),
                ChildOf(root),
            ));
        }
        for s in [-1.0, 1.0] {
            beam(
                commands,
                root,
                ribbon,
                [0.04, 0.6, 0.01],
                peak + DVec3::new(s * 0.18, 0.5, 0.05),
                Quat::from_rotation_z(s as f32 * 0.3),
            );
        }
    }
    root
}

/// The anim parameters back to none.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    if let Some(an) = anim {
        for p in PARAMS
            .into_iter()
            .chain(["talk_gesture", "pike_push", "pike_angle"])
        {
            if an.values.get(p).copied().unwrap_or(0.0) != 0.0 {
                an.set(p, 0.0);
            }
        }
    }
}

/// What one at a raising wants this step.
pub(crate) fn raising_want(
    s: &Raising,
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
        let (push, angle) = if g.pike > 0.0 {
            (1.0, g.pike)
        } else {
            (0.0, 0.0)
        };
        for (p, v) in [("pike_push", push), ("pike_angle", angle)] {
            if (an.values.get(p).copied().unwrap_or(0.0) - v).abs() > 0.05 {
                an.set(p, v);
            }
        }
        crate::chat::hands(Some(an), g.hands.0, g.hands.1);
    }
    Some(Want {
        activity: Activity::Raising,
        at: Some(g.at),
        facing: Some(g.face.as_vec3()),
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

    fn plot() -> Plot {
        Plot {
            at: DVec3::ZERO,
            fwd: DVec3::Z,
            owner: "town.h1".into(),
        }
    }

    fn hands(n: u32) -> Vec<Hand> {
        (1..=n)
            .map(|i| Hand {
                who: e(i),
                pos: DVec3::new(i as f64, 0.0, -10.0),
                home: format!("town.h{}", i.div_ceil(2)),
                child: false,
                master: i == 3,
                kept: false,
                free: false,
                calm: true,
                far: false,
            })
            .collect()
    }

    fn homes() -> HashMap<String, DVec3> {
        (1..=6)
            .map(|i| (format!("town.h{i}"), DVec3::new(i as f64 * 8.0, 0.0, -10.0)))
            .collect()
    }

    /// Steps the raising, the hands walking straight to their goals.
    fn run(r: &mut Raising, hs: &mut [Hand], secs: f64, t0: f64) -> Vec<StoryEvent> {
        let mut events = Vec::new();
        let mut t = t0;
        while t < t0 + secs {
            r.tend(hs, &homes(), true, true, 3, 9.0, t, &mut events);
            for h in hs.iter_mut() {
                if let Some(g) = r.goal_of(h.who) {
                    let d = g.at - h.pos;
                    let step = 3.0 * 0.25;
                    h.pos = if d.length() < step || g.follow {
                        g.at
                    } else {
                        h.pos + d.normalize() * step
                    };
                }
            }
            t += 0.25;
        }
        events
    }

    #[test]
    fn the_pike_poles_spike_meets_the_tie_beam_as_the_bent_rises() {
        // Animation's figures: 2.9 up and 2.0 ahead at 45 degrees, 1.42 / 2.61 at 10.
        let (u, a) = pike_tip(45.0);
        assert!((u - 2.95).abs() < 0.1 && (a - 2.0).abs() < 0.1, "{u} {a}");
        let (u, a) = pike_tip(10.0);
        assert!((u - 1.42).abs() < 0.1 && (a - 2.61).abs() < 0.1, "{u} {a}");
        for lean in [50.0, 35.0, 20.0, 5.0] {
            let (angle, d) = pike_to_bent(lean, 0.0);
            let (up, ahead) = pike_tip(angle as f64);
            // The spike is on the bent's line at the tie beam.
            let l = lean.to_radians();
            let s = POST_H_M + 0.12;
            let beam = (SILL_Y_M + s * l.cos(), s * l.sin());
            assert!((up - beam.0).abs() < 0.05, "{lean}: up {up} beam {beam:?}");
            assert!(
                (d - ahead - beam.1).abs() < 0.05,
                "{lean}: {d} {ahead} {beam:?}"
            );
        }
        // Steeper and nearer as it comes up.
        assert!(pike_to_bent(10.0, 0.0).0 > pike_to_bent(45.0, 0.0).0);
        assert!(pike_to_bent(10.0, 0.0).1 < pike_to_bent(45.0, 0.0).1);
    }

    #[test]
    fn the_neighbours_carry_the_timbers_heave_the_bents_up_and_top_it_out() {
        let mut r = Raising::default();
        r.frames.push(Frame::new(plot()));
        let mut hs = hands(10);
        let events = run(&mut r, &mut hs, 900.0, 0.0);
        let f = &r.frames[0];
        assert_eq!(f.finished, Some(3), "the frame finished: {:?}", f.next());
        assert!(f.lean.iter().all(|l| *l == 0.0), "the bents stand");
        let kinds = |k: &str| events.iter().filter(|e| e.kind == k).count();
        assert_eq!(kinds("raised"), BENTS);
        assert!(kinds("heave") >= BENTS * HEAVES as usize);
        assert_eq!(kinds("topping_out"), 1);
        assert!(r.runs.is_empty(), "all gone back to their day");
        // The woodworker led it.
        assert!(
            events
                .iter()
                .any(|e| e.kind == "raising" && e.actor == Some(e3()))
        );
    }

    fn e3() -> Entity {
        e(3)
    }

    #[test]
    fn a_team_of_four_shoulders_a_timber_and_walks_it_to_its_bent() {
        let mut r = Raising::default();
        r.frames.push(Frame::new(plot()));
        let mut hs = hands(8);
        let mut shouldered = 0;
        let mut walked = 0.0f64;
        let mut t = 0.0;
        while t < 120.0 {
            run(&mut r, &mut hs, 0.25, t);
            t += 0.25;
            if let Some(run) = r.runs.first()
                && let Some(c) = run.carries.iter().find(|c| c.step == CarryStep::Walk)
            {
                shouldered = shouldered.max(c.team.len());
                let (mid, _) = c.pose(t, 0.0);
                walked = walked.max(flat(mid, c.from.0));
                for e in &c.team {
                    let g = r.goal_of(*e).unwrap();
                    assert!(g.params[0], "on the shoulder");
                    assert!(flat(g.at, mid) < 1.5, "under it");
                }
            }
        }
        assert_eq!(shouldered, 4);
        assert!(walked > 2.0, "carried along: {walked}");
        assert!(r.frames[0].done[0] && r.frames[0].done[1], "the posts laid");
    }

    #[test]
    fn a_raising_cut_short_goes_on_from_where_it_stopped() {
        let mut r = Raising::default();
        r.frames.push(Frame::new(plot()));
        let mut hs = hands(6);
        run(&mut r, &mut hs, 60.0, 0.0);
        let done = r.frames[0].done.iter().filter(|d| **d).count();
        // Everyone called away.
        for h in hs.iter_mut() {
            h.calm = false;
        }
        run(&mut r, &mut hs, 1.0, 60.0);
        assert!(r.runs.is_empty());
        assert_eq!(r.let_go().len(), 6);
        for h in hs.iter_mut() {
            h.calm = true;
        }
        run(&mut r, &mut hs, 2.0, 70.0);
        assert!(!r.runs.is_empty(), "begun again");
        assert_eq!(r.frames[0].done.iter().filter(|d| **d).count(), done);
    }

    #[test]
    fn the_master_called_away_hands_the_lead_on_and_far_off_the_frame_goes_up_by_the_clock() {
        let mut r = Raising::default();
        r.frames.push(Frame::new(plot()));
        let mut hs = hands(8);
        run(&mut r, &mut hs, 30.0, 0.0);
        assert_eq!(r.runs[0].master, e(3));
        hs[2].calm = false;
        run(&mut r, &mut hs, 1.0, 30.0);
        assert!(!r.runs.is_empty(), "it goes on");
        assert_ne!(r.runs[0].master, e(3), "another leads");
        // Everyone far from anyone looking: done at once.
        for h in hs.iter_mut() {
            h.far = true;
        }
        run(&mut r, &mut hs, 1.0, 31.0);
        assert!(r.runs.is_empty());
        assert_eq!(r.frames[0].finished, Some(3));
        assert!(r.frames[0].bough && r.frames[0].lean == [0.0; BENTS]);
    }
}
