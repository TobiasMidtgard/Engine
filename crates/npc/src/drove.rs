//! Droves: a shepherd and a working dog walking a flock down the road, from one pasture to
//! another, as a walker on the Valley's farm roads meets them (Tobias 12-05: the roads should
//! not all look alike).
//!
//! The flock and the dog follow Strömbom et al.'s shepherding model (2014, "Solving the
//! shepherding problem: heuristics for herding autonomous, interacting agents", J. R. Soc.
//! Interface 11), fitted with real dogs' GPS tracks, scaled here to meters:
//!
//! * **A sheep** keeps a little of the way it was going ([`INERTIA`]), is drawn to the middle
//!   of its nearest neighbours ([`COHESION`]), steps away from any sheep closer than
//!   [`PERSONAL_M`] ([`APART`]), and walks away from the dog once it is within [`DOG_FELT_M`]
//!   ([`FROM_DOG`]), with a little noise. A sheep beside others that are walking walks on with
//!   them (a lane's flock moves as one, the back pushing the front), and one that strays off
//!   the lane is drawn back onto it (the hedges and verges of a drove road). Someone walking
//!   into the flock parts it: the sheep step out of their way and close up behind.
//! * **The dog** gathers and drives. With every sheep within `PERSONAL_M · N^⅔` of the
//!   flock's middle it drives: it goes to a point `PERSONAL_M · √N` behind the flock, away
//!   from where they are going, and creeps on behind them, low, with "eye" (the border collie's
//!   stare). With a sheep out beyond that, it collects: it goes round behind that sheep, on the
//!   far side from the flock, and brings it in. It never runs through the flock: to get to the
//!   far side it flanks round it in a wide arc, at a gallop, clockwise or the other way,
//!   whichever is shorter (the shepherd's "come bye" and "away to me"). Closer than
//!   [`DOG_STOP_M`] to a sheep, it stops (Strömbom's dog does not push into the flock).
//! * **Where to**: along the road. The dog drives toward a point [`GOAL_AHEAD_M`] ahead of the
//!   flock on the road graph ([`NavRoads`]), so the flock follows the road round its bends.
//! * **The shepherd** walks behind, at the flock's pace, on the side of the lane.
//!
//! After [`Drove::length`] meters the drove is done: the sheep graze where they are, the dog
//! lies down watching them and the shepherd stands by.
//!
//! [`crate::habitat`] sends droves down the farm roads of sheep country by day, spring to
//! autumn ([`crate::habitat::LIFE`]'s drove row), most of them toward the walker.

use bevy_platform::collections::HashMap;
use engine_core::math::hash_u64;
use engine_core::prelude::*;
use engine_world::{GameClock, MoveIntent};

use crate::agent::NpcMotor;
use crate::faction::Faction;
use crate::perception::Perceivables;
use crate::raid::{Fold, FoldInfo, Folded, Order};
use crate::roads::NavRoads;
use crate::wildlife::{Animal, AnimalMind, AnimalState, Herd};

/// Within this of another sheep, a sheep steps away from it (m; Strömbom's r_a).
pub const PERSONAL_M: f32 = 1.4;
/// A sheep walks away from the dog within this (m; r_s).
pub const DOG_FELT_M: f32 = 17.0;
/// Strömbom's weights: the way it was going, the pull of its neighbours, keeping apart, away
/// from the dog, noise.
pub const INERTIA: f32 = 0.5;
pub const COHESION: f32 = 1.05;
pub const APART: f32 = 2.0;
pub const FROM_DOG: f32 = 1.0;
pub const NOISE: f32 = 0.3;
/// How many nearest neighbours a sheep keeps to.
const NEIGHBOURS: usize = 8;
/// Half the drove road's width: past it a sheep is drawn back (m).
pub const LANE_M: f32 = 3.2;
/// A sheep's walk and its hurry (m/s): driven sheep walk on at a steady pace, faster the closer
/// the dog, and trot out of someone's way.
pub const SHEEP_WALK: f32 = 1.0;
pub const SHEEP_HURRY: f32 = 1.7;
pub const SHEEP_TROT: f32 = 2.6;
/// Someone this near a sheep (m) moves it out of their way.
pub const MAKE_WAY_M: f32 = 6.0;
/// The dog stops this near a sheep (m; Strömbom's 3 r_a).
pub const DOG_STOP_M: f32 = 3.0;
/// The dog's pace (m/s): creeping behind, walking up, galloping round.
pub const DOG_CREEP: f32 = 1.1;
pub const DOG_WALK: f32 = 2.4;
pub const DOG_GALLOP: f32 = 6.0;
/// A dog going round a fold keeps this clear of its walls (m), turning its corners this much
/// wider again.
pub const ROUND_CLEAR_M: f32 = 1.2;
pub const ROUND_WIDE_M: f32 = 1.0;
/// The point it drives toward, this far ahead of the flock on the road (m).
pub const GOAL_AHEAD_M: f64 = 30.0;
/// Looking for the road this far round the flock (m).
const ROAD_NEAR_M: f64 = 60.0;
/// The shepherd keeps this far behind the flock's tail (m), at this pace at most (m/s).
pub const SHEPHERD_BEHIND_M: f32 = 12.0;
pub const SHEPHERD_PACE: f32 = 1.35;
/// A fold's gate, when it does not say: in the middle of its -X wall, this wide (m).
pub const GATE_M: f32 = 2.6;
/// Within this of a fold's gate (m), a sheep being penned makes for the gap, not the wall.
pub const FUNNEL_M: f32 = 10.0;
/// At the gate, a sheep keeps only this far from someone standing by it (m).
const GATE_WARY_M: f32 = 2.0;
/// Penned, a sheep keeps this far inside the fold's walls (m).
const IN_WALLS_M: f32 = 0.7;
/// Let out, the flock is at its pasture once its middle is this near it (m).
const AT_PASTURE_M: f32 = 8.0;
/// Rounded up at dusk: sheep further than this from their fold (m) are left out.
pub const ROUND_UP_M: f64 = 220.0;

/// What the dog is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DriveMode {
    /// Behind the flock, pushing it on.
    #[default]
    Drive,
    /// Bringing a straggler back in.
    Collect,
    /// Running round the flock to get to the other side.
    Flank,
    /// Stopped: too near a sheep to go on without splitting the flock.
    Hold,
    /// Arrived: lying down by the flock.
    Done,
}

impl DriveMode {
    pub fn name(self) -> &'static str {
        match self {
            DriveMode::Drive => "drive",
            DriveMode::Collect => "collect",
            DriveMode::Flank => "flank",
            DriveMode::Hold => "hold",
            DriveMode::Done => "done",
        }
    }
}

/// A working dog driving a flock (the sheep with its [`crate::wildlife::Herd`] id, each
/// [`Droven`] by it).
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Drove {
    /// The flock's herd id.
    pub flock: u32,
    /// The way along the road the flock goes (unit, X/Z).
    pub heading: DVec2,
    /// How far it goes before it is done (m), and how far it has come.
    pub length: f64,
    pub walked: f64,
    pub mode: DriveMode,
    /// Where it is going this tick, how fast (m/s), low or not.
    pub to: DVec3,
    pub speed: f32,
    pub crouch: bool,
    /// The flock's middle, and the point on the road it drives toward.
    pub middle: DVec3,
    pub goal: DVec3,
    /// The road near the flock: a point on it and its way (X/Z), when there is one.
    pub lane: Option<(DVec2, DVec2)>,
    /// Round the flock clockwise (+1) or the other way (-1), while flanking.
    pub side: f32,
    /// Down the road, into its fold, or out of it to pasture.
    pub way: Way,
}

/// Where a drove goes.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Way {
    /// On along the road, [`Drove::length`] meters.
    #[default]
    Road,
    /// Through the gate into this fold (at dusk): done once every sheep is in.
    Into(Entity),
    /// Out of this fold through its gate and on to `to`, a point in the fold's own frame (X/Z,
    /// m): done once the flock is there.
    Out { fold: Entity, to: Vec2 },
}

impl Drove {
    pub fn new(flock: u32, heading: DVec2, length: f64) -> Self {
        Self {
            flock,
            heading: heading.normalize_or(DVec2::X),
            length,
            walked: 0.0,
            mode: DriveMode::Drive,
            to: DVec3::ZERO,
            speed: 0.0,
            crouch: false,
            middle: DVec3::ZERO,
            goal: DVec3::ZERO,
            lane: None,
            side: 1.0,
            way: Way::Road,
        }
    }

    /// A drove of the flock into `fold`, through its gate.
    pub fn into_fold(flock: u32, fold: Entity) -> Self {
        Self {
            way: Way::Into(fold),
            ..Self::new(flock, DVec2::X, f64::INFINITY)
        }
    }

    /// A drove of the flock out of `fold` to `to` (in the fold's own frame).
    pub fn out_of(flock: u32, fold: Entity, to: Vec2) -> Self {
        Self {
            way: Way::Out { fold, to },
            ..Self::new(flock, DVec2::X, f64::INFINITY)
        }
    }

    fn fold(&self) -> Option<Entity> {
        match self.way {
            Way::Road => None,
            Way::Into(f) | Way::Out { fold: f, .. } => Some(f),
        }
    }
}

/// A sheep in a drove: which dog drives it, and the way and pace it walks this tick.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Droven {
    pub dog: Entity,
    pub heading: Vec3,
    /// m/s; 0 standing (grazing).
    pub speed: f32,
    /// The drove is over: it grazes here as an ordinary sheep (once told where its home is
    /// now: `settled`).
    pub done: bool,
    pub settled: bool,
    /// Where its home is once the drove is over (`None`: where it stands then).
    pub home: Option<DVec3>,
    /// Its own noise (set from the placement hash, never an entity id).
    pub rng: u64,
}

impl Droven {
    pub fn new(dog: Entity, heading: Vec3, seed: u64) -> Self {
        Self {
            dog,
            heading,
            speed: 0.0,
            done: false,
            settled: false,
            home: None,
            rng: seed | 1,
        }
    }

    fn noise(&mut self) -> Vec3 {
        self.rng = hash_u64(self.rng);
        let a = (self.rng >> 11) as f32 / (1u64 << 53) as f32 * std::f32::consts::TAU;
        Vec3::new(a.cos(), 0.0, a.sin())
    }
}

/// The shepherd walking behind a drove (an inactive [`crate::agent::Npc`]: a body and legs,
/// no fighter's mind).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Shepherd {
    pub dog: Entity,
    /// Which side of the lane it keeps to (+1 left of the way, -1 right).
    pub side: f32,
}

/// A fold's gate: the middle of the gap in its wall, in the fold's own frame (X/Z, m), and
/// how wide the gap is. A fold without one has its gate in the middle of its -X wall,
/// [`GATE_M`] wide.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct FoldGate {
    pub at: Vec2,
    pub width: f32,
}

/// A farm's working dog: it takes its fold's flock out to pasture in the morning and pens it
/// again at dusk, through the fold's gate ([`FoldGate`]). The flock is the sheep
/// [`Folded`] to the fold when the dog first looks (by their [`Herd`]).
#[derive(Component, Debug, Clone, PartialEq)]
pub struct FoldDog {
    pub fold: Entity,
    /// The pasture, in the fold's own frame (X/Z, m).
    pub pasture: Vec2,
    /// How far the sheep roam at pasture (m).
    pub range: f32,
    /// Out from this hour, in from this one (game clock).
    pub out_hour: f64,
    pub in_hour: f64,
    /// The flock is out (or on its way out).
    pub out: bool,
    pub flock: Option<u32>,
}

impl FoldDog {
    pub fn new(fold: Entity, pasture: Vec2) -> Self {
        Self {
            fold,
            pasture,
            range: 18.0,
            out_hour: 7.0,
            in_hour: 19.5,
            out: false,
            flock: None,
        }
    }
}

/// A fold and its gate as a drove sees them.
#[derive(Debug, Clone, Copy)]
pub struct Pen {
    pub fold: FoldInfo,
    /// The gate's middle and the way out through it (both in the fold's frame), its width.
    pub gate: Vec2,
    pub out: Vec2,
    pub width: f32,
}

impl Pen {
    pub fn new(fold: FoldInfo, gate: Option<&FoldGate>) -> Self {
        let h = fold.half;
        let (at, width) = gate.map_or((Vec2::new(-h.x, 0.0), GATE_M), |g| (g.at, g.width));
        // On whichever wall it is nearest.
        let (gate, out) = if (at.x.abs() - h.x).abs() <= (at.y.abs() - h.y).abs() {
            let s = if at.x < 0.0 { -1.0 } else { 1.0 };
            (Vec2::new(s * h.x, at.y), Vec2::new(s, 0.0))
        } else {
            let s = if at.y < 0.0 { -1.0 } else { 1.0 };
            (Vec2::new(at.x, s * h.y), Vec2::new(0.0, s))
        };
        Self {
            fold,
            gate,
            out,
            width,
        }
    }

    /// Along the wall, past the gate.
    fn across(&self) -> Vec2 {
        Vec2::new(-self.out.y, self.out.x)
    }

    /// The point `along` out through the gate (in, below 0) and `side` along the wall.
    pub fn by_gate(&self, along: f32, side: f32) -> DVec3 {
        self.fold
            .at(self.gate + self.out * along + self.across() * side)
    }

    /// Where `p` is from the gate: out through it, and along the wall.
    pub fn from_gate(&self, p: DVec3) -> (f32, f32) {
        let rel = self.fold.local(p) - self.gate;
        (rel.dot(self.out), rel.dot(self.across()))
    }

    /// In the fold, `margin` inside its walls (or out past them, below 0).
    pub fn holds(&self, p: DVec3, margin: f32) -> bool {
        self.fold.inside(p, -margin)
    }

    /// `dir` (a way in the world), kept off the walls: nothing of it into a wall it is at, from
    /// either side. The gate is open only the way the flock goes (`inward` or out).
    pub fn guard(&self, p: DVec3, dir: Vec3, inward: bool) -> Vec3 {
        let l = self.fold.local(p);
        let back = Quat::from_rotation_y(-self.fold.yaw) * dir;
        let mut v = Vec2::new(back.x, back.z);
        let h = self.fold.half;
        let inside = l.x.abs() <= h.x && l.y.abs() <= h.y;
        let (_, side) = self.from_gate(p);
        let in_gap = side.abs() < self.width * 0.5 - 0.25 && inward != inside;
        for axis in 0..2 {
            let other = 1 - axis;
            let face = if l[axis] < 0.0 { -1.0 } else { 1.0 };
            let dist = l[axis].abs() - h[axis];
            if in_gap && self.out[axis] == face {
                continue;
            }
            if inside {
                if dist > -0.6 && v[axis] * face > 0.0 {
                    v[axis] = 0.0;
                }
            } else if (0.0..1.0).contains(&dist)
                && l[other].abs() <= h[other] + 0.3
                && v[axis] * face < 0.0
            {
                v[axis] = 0.0;
            }
        }
        self.world(v)
    }

    /// Does the straight way from `a` to `b` cut through the fold (its walls and `margin`
    /// round them)?
    pub fn crosses(&self, a: DVec3, b: DVec3, margin: f32) -> bool {
        let (la, lb) = (self.fold.local(a), self.fold.local(b));
        let h = self.fold.half + Vec2::splat(margin);
        let d = lb - la;
        let (mut t0, mut t1) = (0.0f32, 1.0f32);
        for axis in 0..2 {
            if d[axis].abs() < 1e-6 {
                if la[axis].abs() > h[axis] {
                    return false;
                }
                continue;
            }
            let (mut near, mut far) = (
                (-h[axis] - la[axis]) / d[axis],
                (h[axis] - la[axis]) / d[axis],
            );
            if near > far {
                std::mem::swap(&mut near, &mut far);
            }
            t0 = t0.max(near);
            t1 = t1.min(far);
            if t0 > t1 {
                return false;
            }
        }
        true
    }

    /// Where a dog at `from` runs next to get to `to` without going through the fold: straight
    /// there if the way is clear, else to the corner of the fold (a little out from it) that
    /// takes it round the shorter way; standing hard against a wall, out from it first.
    pub fn round(&self, from: DVec3, to: DVec3) -> DVec3 {
        if !self.crosses(from, to, ROUND_CLEAR_M) {
            return to;
        }
        if self.holds(from, 0.0) {
            // In the fold: out by the gate.
            let (along, _) = self.from_gate(from);
            return if along < -1.0 {
                self.by_gate(-0.5, 0.0)
            } else {
                self.by_gate(3.0, 0.0)
            };
        }
        let l = self.fold.local(from);
        let h = self.fold.half;
        let out = h + Vec2::splat(ROUND_CLEAR_M + ROUND_WIDE_M);
        if l.x.abs() < out.x - 0.3 && l.y.abs() < out.y - 0.3 {
            // Against a wall: straight out from the nearest one.
            let off = Vec2::new(l.x.abs() - h.x, l.y.abs() - h.y);
            let step = if off.x > off.y {
                Vec2::new(l.x.signum() * out.x, l.y)
            } else {
                Vec2::new(l.x, l.y.signum() * out.y)
            };
            return self.fold.at(step);
        }
        let mut best: Option<(f32, DVec3)> = None;
        for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let corner = self.fold.at(Vec2::new(sx * out.x, sy * out.y));
            if self.crosses(from, corner, ROUND_CLEAR_M) {
                continue;
            }
            let cost = (corner - from).length() as f32 + (to - corner).length() as f32;
            if best.is_none_or(|b| cost < b.0) {
                best = Some((cost, corner));
            }
        }
        best.map_or(to, |b| b.1)
    }

    /// A way in the fold's frame, in the world.
    fn world(&self, v: Vec2) -> Vec3 {
        Quat::from_rotation_y(self.fold.yaw) * Vec3::new(v.x, 0.0, v.y)
    }

    /// Where a sheep at `p` makes for next to go in through the gate (or out): never across
    /// a wall. From in front of the gate, in through the gap; from beside the fold or behind
    /// it, round the corner to the front first.
    pub fn funnel(&self, p: DVec3, inward: bool) -> DVec3 {
        let (along, side) = self.from_gate(p);
        let half_gap = self.width * 0.5;
        let inside = self.holds(p, 0.0);
        if !inward {
            return if inside && side.abs() > half_gap * 0.5 && along < -1.5 {
                self.by_gate(-1.0, 0.0)
            } else {
                self.by_gate(3.0, 0.0)
            };
        }
        if inside {
            return self.fold.center;
        }
        if along >= -0.2 {
            if side.abs() < half_gap * 0.6 && along < 3.0 {
                self.by_gate(-3.0, 0.0)
            } else {
                self.by_gate((along * 0.6).clamp(1.0, 4.0), 0.0)
            }
        } else {
            // Beside the fold, or behind it: out to the side, then round the corner.
            let s = if side < 0.0 { -1.0 } else { 1.0 };
            let wall = if self.out.x != 0.0 {
                self.fold.half.y
            } else {
                self.fold.half.x
            };
            let reach = wall - s * self.gate.dot(self.across()) + 2.5;
            if side.abs() < reach - 1.0 {
                self.by_gate(along, s * reach)
            } else {
                self.by_gate(2.5, s * reach)
            }
        }
    }
}

fn xz(p: DVec3) -> DVec2 {
    DVec2::new(p.x, p.z)
}

fn flat(v: DVec3) -> Vec3 {
    Vec3::new(v.x as f32, 0.0, v.z as f32)
}

/// What a dog sees of its flock this tick.
struct Flock {
    sheep: Vec<(Entity, DVec3, f32)>,
}

type SheepItem = (
    Entity,
    &'static Transform,
    &'static mut Droven,
    &'static AnimalMind,
);

type ShepherdItem = (
    &'static Transform,
    &'static Shepherd,
    &'static NpcMotor,
    &'static mut MoveIntent,
);

/// What the sheep see of their dog: where it is, what it is doing, the lane, the flock's
/// middle, the way they go, and the fold they go into (`true`) or out of.
#[derive(Clone, Copy)]
struct DogView {
    pos: DVec3,
    mode: DriveMode,
    lane: Option<(DVec2, DVec2)>,
    middle: DVec3,
    heading: DVec2,
    pen: Option<(Pen, bool)>,
}

/// Steers every drove: the dog by the flock, the flock by the dog, the shepherd behind (see
/// the module docs). In the Decide chain, before the animals act on it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn steer_droves(
    time: Res<Time>,
    roads: Option<Res<NavRoads>>,
    seen: Res<Perceivables>,
    folds: Query<(&Transform, &Fold, Option<&FoldGate>)>,
    mut dogs: Query<(Entity, &Transform, &mut Drove, &AnimalMind), Without<Droven>>,
    mut sheep: Query<SheepItem, Without<Drove>>,
    mut shepherds: Query<ShepherdItem, (Without<Drove>, Without<Droven>)>,
) {
    let dt = time.delta_secs().max(1e-4);
    if dogs.is_empty() {
        return;
    }
    // The flocks, by dog.
    let mut flocks: HashMap<Entity, Flock> = HashMap::default();
    for (e, t, d, mind) in &sheep {
        if mind.state == AnimalState::Dead || d.done {
            continue;
        }
        flocks
            .entry(d.dog)
            .or_insert_with(|| Flock { sheep: Vec::new() })
            .sheep
            .push((e, t.translation, d.speed));
    }
    for f in flocks.values_mut() {
        f.sheep.sort_by_key(|s| s.0);
    }
    // The dogs.
    let mut views: HashMap<Entity, DogView> = HashMap::default();
    for (e, t, mut d, mind) in &mut dogs {
        let mut dead = mind.state == AnimalState::Dead;
        let pen = d.fold().and_then(|f| {
            let (t, fold, gate) = folds.get(f).ok()?;
            let info = pen_info(t, fold);
            Some((Pen::new(info, gate), matches!(d.way, Way::Into(_))))
        });
        if d.fold().is_some() && pen.is_none() {
            // Its fold is gone.
            dead = true;
        }
        let flock = flocks.get(&e);
        let pos = t.translation;
        if !dead && d.mode != DriveMode::Done {
            match flock {
                Some(f) if !f.sheep.is_empty() => {
                    drive(&mut d, pos, f, roads.as_deref(), pen.map(|p| p.0).as_ref());
                }
                _ => d.mode = DriveMode::Done,
            }
        }
        if dead {
            d.mode = DriveMode::Done;
        }
        views.insert(
            e,
            DogView {
                pos,
                mode: d.mode,
                lane: d.lane,
                middle: d.middle,
                heading: d.heading,
                pen,
            },
        );
    }
    // The sheep.
    let people: Vec<DVec3> = seen
        .list
        .iter()
        .filter(|p| p.faction != Faction::PREY && p.faction != Faction::PREDATOR)
        .map(|p| p.position)
        .chain(shepherds.iter().map(|s| s.0.translation))
        .collect();
    let wide = |p: DVec3| {
        people
            .iter()
            .filter(|q| flat(**q - p).length() < MAKE_WAY_M)
            .copied()
            .collect::<Vec<_>>()
    };
    for (e, t, mut d, mind) in &mut sheep {
        if d.done || mind.state == AnimalState::Dead {
            continue;
        }
        let Some(view) = views.get(&d.dog) else {
            d.done = true;
            d.speed = 0.0;
            continue;
        };
        if view.mode == DriveMode::Done {
            d.done = true;
            d.speed = 0.0;
            // Penned: its home is the fold.
            if let Some((pen, true)) = view.pen {
                d.home = Some(pen.fold.center);
            }
            continue;
        }
        let Some(f) = flocks.get(&d.dog) else {
            continue;
        };
        let pos = t.translation;
        let near = wide(pos);
        let (heading, speed) = sheep_step(
            &mut d,
            e,
            pos,
            &f.sheep,
            (view.pos, view.heading),
            view.lane,
            view.pen.as_ref().map(|(p, inward)| (p, *inward)),
            &near,
            dt,
        );
        d.heading = heading;
        d.speed = speed;
    }
    // The shepherds.
    for (t, s, motor, mut intent) in &mut shepherds {
        let Some(view) = views.get(&s.dog) else {
            continue;
        };
        let Some(f) = flocks.get(&s.dog) else {
            continue;
        };
        let (middle, heading) = (view.middle, view.heading);
        let pos = t.translation;
        let at = if let Some((pen, _)) = view.pen {
            // By the gate, holding it.
            xz(pen.by_gate(2.0, s.side * (pen.width * 0.5 + 2.2)))
        } else {
            // Behind the tail, on its side of the lane.
            let tail = f
                .sheep
                .iter()
                .map(|s| (xz(s.1) - xz(middle)).dot(heading))
                .fold(0.0f64, f64::min);
            let across = DVec2::new(-heading.y, heading.x) * s.side as f64;
            let mut at = xz(middle) + heading * (tail - SHEPHERD_BEHIND_M as f64);
            if let Some((q, dir)) = view.lane {
                // On the lane's edge.
                let off = (at - q).dot(DVec2::new(-dir.y, dir.x));
                at -= DVec2::new(-dir.y, dir.x) * off;
                at += across * (LANE_M as f64 - 0.8);
            } else {
                at += across * 2.0;
            }
            at
        };
        let to = Vec3::new((at.x - pos.x) as f32, 0.0, (at.y - pos.z) as f32);
        let d = to.length();
        let run = motor.run_speed.max(0.1);
        if (view.mode != DriveMode::Done || view.pen.is_some()) && d > 0.8 {
            let pace = (d * 0.6).clamp(0.4, SHEPHERD_PACE * 1.6);
            intent.direction = to / d * pace / run;
        } else {
            intent.direction = Vec3::ZERO;
        }
        intent.look = flat(middle - pos).try_normalize();
    }
}

/// A fold as a raid or a drove sees it.
fn pen_info(t: &Transform, fold: &Fold) -> FoldInfo {
    let (yaw, _, _) = t.rotation.to_euler(EulerRot::YXZ);
    FoldInfo {
        center: t.translation,
        yaw,
        half: fold.half_extents,
    }
}

/// The middle of these sheep.
fn middle_of(sheep: &[(Entity, DVec3, f32)]) -> DVec3 {
    sheep.iter().map(|s| s.1).sum::<DVec3>() / sheep.len().max(1) as f64
}

/// The dog's move this tick: collect or drive, flank round, or hold.
fn drive(d: &mut Drove, pos: DVec3, f: &Flock, roads: Option<&NavRoads>, pen: Option<&Pen>) {
    let inward = matches!(d.way, Way::Into(_));
    // Into a fold, it drives the ones still out.
    let still_out: Vec<(Entity, DVec3, f32)>;
    let sheep: &[(Entity, DVec3, f32)] = match pen {
        Some(p) if inward => {
            still_out = f
                .sheep
                .iter()
                .filter(|s| !p.holds(s.1, 0.3))
                .copied()
                .collect();
            &still_out
        }
        _ => &f.sheep,
    };
    if let Some(p) = pen {
        let all = middle_of(&f.sheep);
        if inward && sheep.is_empty() {
            // All in: it lies down outside the gate.
            d.middle = all;
            d.mode = DriveMode::Done;
            d.to = p.by_gate(2.5, p.width * 0.5 + 1.5);
            d.speed = DOG_WALK;
            d.crouch = false;
            return;
        }
        if !inward {
            if f.sheep.iter().any(|s| p.holds(s.1, 0.0)) {
                // Letting them out: it waits to one side of the gate, out of their way, while
                // they come out.
                d.middle = all;
                d.lane = None;
                d.to = p.by_gate(5.0, d.side * (p.width * 0.5 + 3.5));
                let gap = flat(d.to - pos).length();
                d.mode = if gap < 0.8 {
                    DriveMode::Hold
                } else {
                    DriveMode::Drive
                };
                d.crouch = gap < 0.8;
                d.speed = (gap * 0.6).clamp(DOG_CREEP, DOG_WALK);
                return;
            }
            if let Way::Out { to, .. } = d.way
                && flat(p.fold.at(to) - all).length() < AT_PASTURE_M
            {
                d.middle = all;
                d.mode = DriveMode::Done;
                d.speed = 0.0;
                return;
            }
        }
    }
    let n = sheep.len() as f32;
    let middle = middle_of(sheep);
    // How far it has come, along its way (a shift of the world's origin moves the middle far
    // in one tick: not counted).
    if d.middle != DVec3::ZERO && d.way == Way::Road {
        let step = (xz(middle) - xz(d.middle)).dot(d.heading);
        if step.abs() < 2.0 {
            d.walked += step.max(0.0);
        }
    }
    d.middle = middle;
    if d.walked >= d.length {
        d.mode = DriveMode::Done;
        d.speed = 0.0;
        return;
    }
    // Where to: on along the road from the flock, or to the fold's gate, or to pasture.
    d.lane = None;
    let mut goal = xz(middle) + d.heading * GOAL_AHEAD_M;
    if let Some(p) = pen {
        let at = match d.way {
            Way::Out { to, .. } => p.fold.at(to),
            _ => p.funnel(middle, true),
        };
        goal = xz(at);
        d.heading = (goal - xz(middle)).try_normalize().unwrap_or(d.heading);
    } else if let Some(r) = roads
        && let Some((q, dir, _)) = r.closest(xz(middle), ROAD_NEAR_M)
    {
        let dir = if dir.dot(d.heading) < 0.0 { -dir } else { dir };
        d.lane = Some((q, dir));
        let ahead = q + dir * GOAL_AHEAD_M;
        goal = r.closest(ahead, ROAD_NEAR_M).map_or(ahead, |(p, _, _)| p);
        if let Some(way) = (goal - q).try_normalize() {
            // Round the bends, a little at a time.
            d.heading = (d.heading * 0.9 + way * 0.1).normalize_or(d.heading);
        }
    }
    d.goal = DVec3::new(goal.x, middle.y, goal.y);
    // Collect or drive (Strömbom: all within r_a N^⅔ of the middle, it drives).
    let (far, far_d) = sheep
        .iter()
        .map(|s| (s.1, flat(s.1 - middle).length()))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or((middle, 0.0));
    let gather = PERSONAL_M * n.powf(2.0 / 3.0);
    let to_goal = flat(d.goal - middle).normalize_or(Vec3::X);
    let (target, mut mode) = if far_d > gather {
        let out = flat(far - middle).normalize_or(-to_goal);
        (
            far + (out * PERSONAL_M * 1.5).as_dvec3(),
            DriveMode::Collect,
        )
    } else {
        let back = PERSONAL_M * n.sqrt() + 3.0;
        (middle - (to_goal * back).as_dvec3(), DriveMode::Drive)
    };
    // Round the flock, not through it: if the way to the target passes near the middle, run
    // round at a distance.
    let me = flat(pos - middle);
    let them = flat(target - middle);
    let radius = far_d.max(3.0) + 6.0;
    let angle = me.z.atan2(me.x);
    let want = them.z.atan2(them.x);
    let mut turn = want - angle;
    while turn > std::f32::consts::PI {
        turn -= std::f32::consts::TAU;
    }
    while turn < -std::f32::consts::PI {
        turn += std::f32::consts::TAU;
    }
    let mut to = target;
    if let Some(p) = pen
        && p.holds(to, -1.0)
    {
        // Never into the fold: it keeps the gate.
        let (_, side) = p.from_gate(to);
        to = p.by_gate(3.5, side.clamp(-p.width, p.width));
    }
    if turn.abs() > 0.9 && me.length() > 0.5 {
        mode = DriveMode::Flank;
        let r = me.length().max(radius);
        let arc = |a: f32| middle + DVec3::new((a.cos() * r) as f64, 0.0, (a.sin() * r) as f64);
        if mode != d.mode {
            d.side = turn.signum();
            // The short way round, unless the fold stands in it and the long way is clear.
            if let Some(p) = pen {
                let blocked = |side: f32, sweep: f32| {
                    let steps = (sweep / 0.4).ceil().max(1.0) as usize;
                    (0..steps).any(|k| {
                        let a0 = angle + side * sweep * k as f32 / steps as f32;
                        let a1 = angle + side * sweep * (k + 1) as f32 / steps as f32;
                        p.crosses(arc(a0), arc(a1), ROUND_CLEAR_M)
                    })
                };
                let short = turn.abs();
                if blocked(d.side, short) && !blocked(-d.side, std::f32::consts::TAU - short) {
                    d.side = -d.side;
                }
            }
        }
        to = arc(angle + d.side * 0.6);
    }
    // A dog running round the flock goes round the fold too, never into its walls.
    if let Some(p) = pen
        && matches!(mode, DriveMode::Flank | DriveMode::Collect)
    {
        to = p.round(pos, to);
    }
    // Too near a sheep to go on (unless running round, wide of them).
    let nearest = sheep
        .iter()
        .map(|s| flat(s.1 - pos).length())
        .fold(f32::INFINITY, f32::min);
    let gap = flat(to - pos).length();
    if mode != DriveMode::Flank && nearest < DOG_STOP_M {
        mode = DriveMode::Hold;
    }
    d.mode = mode;
    d.to = to;
    d.crouch = mode == DriveMode::Drive && nearest < 9.0 || mode == DriveMode::Hold;
    d.speed = match mode {
        DriveMode::Flank => DOG_GALLOP,
        DriveMode::Collect => DOG_WALK.max((gap * 0.5).min(DOG_GALLOP)),
        DriveMode::Drive if gap > 4.0 => (gap * 0.6).clamp(DOG_CREEP, DOG_WALK),
        DriveMode::Drive => DOG_CREEP * (gap / 4.0),
        DriveMode::Hold | DriveMode::Done => 0.0,
    };
}

/// A sheep's way and pace this tick (Strömbom's sheep, walking on with its neighbours, kept to
/// the lane, making way).
#[allow(clippy::too_many_arguments)]
fn sheep_step(
    d: &mut Droven,
    me: Entity,
    pos: DVec3,
    flock: &[(Entity, DVec3, f32)],
    dog: (DVec3, DVec2),
    lane: Option<(DVec2, DVec2)>,
    pen: Option<(&Pen, bool)>,
    people: &[DVec3],
    dt: f32,
) -> (Vec3, f32) {
    let (heading, speed) = sheep_way(d, me, pos, flock, dog, lane, pen, people, dt);
    let Some((pen, inward)) = pen else {
        return (heading, speed);
    };
    // Never over a wall of the fold.
    let kept = pen.guard(pos, heading, inward);
    let left = kept.length();
    if left < 1e-3 {
        return (d.heading, 0.0);
    }
    (kept / left, speed * left)
}

#[allow(clippy::too_many_arguments)]
fn sheep_way(
    d: &mut Droven,
    me: Entity,
    pos: DVec3,
    flock: &[(Entity, DVec3, f32)],
    (dog, way): (DVec3, DVec2),
    lane: Option<(DVec2, DVec2)>,
    pen: Option<(&Pen, bool)>,
    people: &[DVec3],
    dt: f32,
) -> (Vec3, f32) {
    let keep = INERTIA.powf(dt / 0.25);
    let ease = |d: &Droven, want: Vec3| {
        (d.heading * keep * 2.0 + want.normalize_or_zero() * (1.0 - keep) * 2.0)
            .normalize_or(d.heading)
    };
    let mut apart = Vec3::ZERO;
    let mut near: Vec<(f32, DVec3, f32)> = Vec::with_capacity(flock.len());
    for &(e, p, speed) in flock {
        if e == me {
            continue;
        }
        let off = flat(pos - p);
        let l = off.length();
        if l < PERSONAL_M && l > 1e-3 {
            apart += off / l;
        }
        near.push((l, p, speed));
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.truncate(NEIGHBOURS);
    // In a fold, or going in or out of one.
    let mut funnel = Vec3::ZERO;
    if let Some((pen, inward)) = pen {
        let inside = pen.holds(pos, 0.0);
        if inside {
            // Off the walls.
            let l = pen.fold.local(pos);
            let room = pen.fold.half - Vec2::splat(IN_WALLS_M);
            let walls = Vec2::new(
                if l.x.abs() > room.x {
                    -l.x.signum()
                } else {
                    0.0
                },
                if l.y.abs() > room.y {
                    -l.y.signum()
                } else {
                    0.0
                },
            );
            let walls = pen.world(walls);
            let (along, _) = pen.from_gate(pos);
            if inward {
                // In: on in, clear of the gate, then it stands with the others.
                let to_mid = flat(pen.fold.center - pos);
                let fill = (flock.len() as f32).sqrt() * 0.8;
                let crowded = apart.length_squared() > 0.0;
                let speed = if along > -3.0 || to_mid.length() > fill.max(2.0) {
                    SHEEP_WALK * 0.8
                } else if crowded || walls != Vec3::ZERO {
                    SHEEP_WALK * 0.5
                } else {
                    0.0
                };
                if speed == 0.0 {
                    return (d.heading, 0.0);
                }
                let want = to_mid.normalize_or_zero()
                    + apart.normalize_or_zero() * APART
                    + walls * 3.0
                    + d.noise() * 0.2;
                return (ease(d, want), speed);
            }
            // Out: through the gate, one after another.
            let at = flat(pen.funnel(pos, false) - pos).normalize_or_zero();
            let want = at * 2.5 + apart.normalize_or_zero() * APART * 0.6 + walls * 2.0;
            return (ease(d, want), SHEEP_WALK * 1.1);
        }
        let at_gate = flat(pen.by_gate(0.0, 0.0) - pos).length();
        if inward && at_gate < FUNNEL_M {
            funnel = flat(pen.funnel(pos, true) - pos).normalize_or_zero() * 2.5;
        } else if !inward && at_gate < 5.0 {
            // Just out: on, clear of the gate, for the ones behind.
            funnel = flat(pos - pen.by_gate(-1.0, 0.0)).normalize_or_zero() * 2.5;
        }
    }
    let lcm = if near.is_empty() {
        pos
    } else {
        near.iter().map(|n| n.1).sum::<DVec3>() / near.len() as f64
    };
    let cohesion = flat(lcm - pos).normalize_or_zero();
    let from_dog = flat(pos - dog);
    let dog_d = from_dog.length();
    let pressed = dog_d < DOG_FELT_M;
    // Walking on with the ones beside it.
    let with = near
        .iter()
        .filter(|n| n.0 < 3.0)
        .map(|n| n.2)
        .fold(0.0f32, f32::max);
    // Out of someone's way: to the side, not back into the flock (one still coming up on
    // them steps round them and walks on past).
    let ahead = Vec3::new(way.x as f32, 0.0, way.y as f32);
    let mut away = Vec3::ZERO;
    // At a fold's gate, the one holding it (the shepherd, a farmhand) helps it in: it keeps
    // out of their reach only.
    let wary = if funnel == Vec3::ZERO {
        MAKE_WAY_M
    } else {
        GATE_WARY_M
    };
    for p in people {
        let off = flat(pos - *p);
        let l = off.length();
        if l > 1e-3 && l < wary {
            let back = off.dot(ahead).min(0.0);
            let mut side = off - ahead * back;
            if side.length() < 0.3 {
                // Square in front of them: round on its own side of the lane.
                side = Vec3::new(-ahead.z, 0.0, ahead.x) * if d.rng & 2 == 0 { 0.5 } else { -0.5 };
            }
            let push = 2.5 * (1.0 - l / wary);
            away += side.normalize_or_zero() * push;
            if back < 0.0 {
                away += ahead * push * 0.5;
            }
        }
    }
    let making_way = away.length() > 0.05;
    // Back onto the lane.
    let mut lane_pull = Vec3::ZERO;
    if let Some((q, dir)) = lane {
        let across = DVec2::new(-dir.y, dir.x);
        let off = (xz(pos) - q).dot(across) as f32;
        let past = off.abs() - LANE_M;
        if past > 0.0 && !making_way {
            let a = Vec3::new(across.x as f32, 0.0, across.y as f32);
            lane_pull = -a * off.signum() * past.min(2.5);
        }
    }
    let walk = if pressed {
        SHEEP_WALK + (SHEEP_HURRY - SHEEP_WALK) * (1.0 - dog_d / DOG_FELT_M)
    } else if with > 0.3 {
        // The ones beside it walk on: so does it, a little slower (the pressure dies out
        // toward the front, so the flock strings out only a little).
        with * 0.85
    } else if flat(lcm - pos).length() > 4.0 {
        // Left behind by itself: back to the others.
        SHEEP_WALK * 0.7
    } else {
        0.0
    };
    // Out of someone's way at a trot, the nearer the quicker.
    let mut speed = if making_way {
        walk.max(SHEEP_TROT * away.length().min(1.0))
    } else {
        walk
    };
    if funnel != Vec3::ZERO {
        // At the gate, it goes on in after the ones in front.
        speed = speed.max(SHEEP_WALK * 0.9);
    }
    if speed < 0.15 {
        return (d.heading, 0.0);
    }
    let mut want = cohesion * COHESION + apart.normalize_or_zero() * APART + d.noise() * NOISE;
    if pressed {
        want += from_dog / dog_d.max(0.1) * FROM_DOG * 1.6;
    } else if d.heading.length_squared() > 0.1 {
        // Following: the way it was going, more.
        want += d.heading * 0.8;
    }
    want += away * 2.0 + lane_pull + funnel;
    // The way it was going, eased by the step (Strömbom's h per step of about 0.25 s).
    (ease(d, want), speed)
}

/// The dog's order this tick ([`crate::wildlife`] moves it by it).
pub fn dog_order(d: &Drove, pos: DVec3, motor: &NpcMotor) -> Order {
    let run = motor.run_speed.max(0.1);
    let mut o = Order {
        look: Some(d.middle),
        ..Default::default()
    };
    match d.mode {
        DriveMode::Done if d.speed > 0.0 && flat(d.to - pos).length() > 0.6 => {
            // To its place by the gate first.
            o.to = Some(d.to);
            o.direct = true;
            o.pace = d.speed / run;
            o.state = Some(AnimalState::Wander);
        }
        DriveMode::Done => {
            o.state = Some(AnimalState::Rest);
        }
        DriveMode::Hold => {
            o.state = Some(AnimalState::Alert);
            o.crouch = true;
        }
        _ => {
            o.to = Some(d.to);
            o.direct = true;
            o.pace = d.speed / run;
            o.crouch = d.crouch;
            o.state = Some(if d.crouch {
                AnimalState::Stalk
            } else {
                AnimalState::Wander
            });
            if flat(d.to - pos).length() < 0.3 {
                o.to = None;
            }
        }
    }
    o
}

/// A droven sheep's order this tick, or none once the drove is over (it is an ordinary sheep
/// again, at home where it stands).
pub fn sheep_order(d: &mut Droven, pos: DVec3, motor: &NpcMotor) -> Option<Order> {
    if d.done {
        let settled = std::mem::replace(&mut d.settled, true);
        return (!settled).then(|| Order {
            settle: Some(d.home.unwrap_or(pos)),
            state: Some(AnimalState::Graze),
            ..Default::default()
        });
    }
    let run = motor.run_speed.max(0.1);
    Some(if d.speed > 0.0 {
        Order {
            to: Some(pos + (d.heading * 2.0).as_dvec3()),
            direct: true,
            pace: d.speed / run,
            state: Some(AnimalState::Wander),
            ..Default::default()
        }
    } else {
        Order {
            state: Some(AnimalState::Graze),
            ..Default::default()
        }
    })
}

/// A penned sheep roams this share of the fold's narrower half (m).
const PENNED_RANGE: f32 = 0.6;

type PenSheep = (
    Entity,
    &'static Transform,
    &'static Herd,
    &'static mut Animal,
    &'static AnimalMind,
    Option<&'static Folded>,
    Option<&'static Droven>,
);

/// Each farm's dog ([`FoldDog`]) lets its flock out of the fold in the morning and takes it to
/// pasture, and brings it back and pens it at dusk; once a drove is over, the sheep are
/// [`Folded`] again (or free at pasture) and the dog is an ordinary dog. Off the fixed step:
/// it inserts and removes components.
pub(crate) fn pen_flocks(
    mut commands: Commands,
    clock: Option<Res<GameClock>>,
    mut dogs: Query<(Entity, &mut FoldDog, Option<&Drove>, &AnimalMind)>,
    mut sheep: Query<PenSheep, Without<FoldDog>>,
    folds: Query<(&Transform, &Fold, Option<&FoldGate>)>,
) {
    for (dog, mut keeper, drove, mind) in &mut dogs {
        if mind.state == AnimalState::Dead {
            continue;
        }
        let Ok((ft, fold, gate)) = folds.get(keeper.fold) else {
            continue;
        };
        let pen = Pen::new(pen_info(ft, fold), gate);
        if keeper.flock.is_none() {
            keeper.flock = sheep
                .iter()
                .filter(|s| s.5.is_some_and(|f| f.0 == keeper.fold))
                .map(|s| s.2.0)
                .min();
        }
        let Some(flock) = keeper.flock else {
            continue;
        };
        if let Some(d) = drove {
            if d.mode != DriveMode::Done {
                continue;
            }
            // Over: each sheep, once it has taken its new home, is an ordinary sheep again.
            let mut left = false;
            for (e, _, _, mut animal, sm, _, droven) in &mut sheep {
                let Some(droven) = droven.filter(|v| v.dog == dog) else {
                    continue;
                };
                if !droven.settled && sm.state != AnimalState::Dead {
                    left = true;
                    continue;
                }
                commands.entity(e).remove::<Droven>();
                match d.way {
                    Way::Into(f) => {
                        commands.entity(e).insert(Folded(f));
                        animal.range = pen.fold.half.min_element() * PENNED_RANGE;
                    }
                    _ => animal.range = keeper.range,
                }
            }
            if !left {
                commands.entity(dog).remove::<Drove>();
            }
            continue;
        }
        let Some(clock) = clock.as_deref() else {
            continue;
        };
        let day = clock.is_between(keeper.out_hour, keeper.in_hour);
        if day == keeper.out {
            continue;
        }
        let out_way = pen.world(pen.out);
        let mut any = false;
        for (e, t, herd, _, sm, folded, droven) in &sheep {
            if sm.state == AnimalState::Dead || droven.is_some() || herd.0 != flock {
                continue;
            }
            let p = t.translation;
            let ours = if day {
                folded.is_some_and(|f| f.0 == keeper.fold)
            } else {
                folded.is_none() && flat(p - pen.fold.center).length() < ROUND_UP_M as f32
            };
            if !ours {
                continue;
            }
            let l = pen.fold.local(p);
            let seed = hash_u64((l.x.to_bits() as u64) << 32 | l.y.to_bits() as u64);
            let heading = if day { out_way } else { -out_way };
            commands.entity(e).insert(Droven::new(dog, heading, seed));
            if day {
                commands.entity(e).remove::<Folded>();
            }
            any = true;
        }
        if any {
            commands.entity(dog).insert(if day {
                Drove::out_of(flock, keeper.fold, keeper.pasture)
            } else {
                Drove::into_fold(flock, keeper.fold)
            });
        }
        keeper.out = day;
    }
}
