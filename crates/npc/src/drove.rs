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
use engine_world::MoveIntent;

use crate::agent::NpcMotor;
use crate::faction::Faction;
use crate::perception::Perceivables;
use crate::raid::Order;
use crate::roads::NavRoads;
use crate::wildlife::{AnimalMind, AnimalState};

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
/// The point it drives toward, this far ahead of the flock on the road (m).
pub const GOAL_AHEAD_M: f64 = 30.0;
/// Looking for the road this far round the flock (m).
const ROAD_NEAR_M: f64 = 60.0;
/// The shepherd keeps this far behind the flock's tail (m), at this pace at most (m/s).
pub const SHEPHERD_BEHIND_M: f32 = 12.0;
pub const SHEPHERD_PACE: f32 = 1.35;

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
/// middle, the way they go.
type DogView = (DVec3, DriveMode, Option<(DVec2, DVec2)>, DVec3, DVec2);

/// Steers every drove: the dog by the flock, the flock by the dog, the shepherd behind (see
/// the module docs). In the Decide chain, before the animals act on it.
pub(crate) fn steer_droves(
    time: Res<Time>,
    roads: Option<Res<NavRoads>>,
    seen: Res<Perceivables>,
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
        let dead = mind.state == AnimalState::Dead;
        let flock = flocks.get(&e);
        let pos = t.translation;
        if !dead && d.mode != DriveMode::Done {
            match flock {
                Some(f) if !f.sheep.is_empty() => {
                    drive(&mut d, pos, f, roads.as_deref());
                }
                _ => d.mode = DriveMode::Done,
            }
        }
        if dead {
            d.mode = DriveMode::Done;
        }
        views.insert(e, (pos, d.mode, d.lane, d.middle, d.heading));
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
        let Some(&(dog, mode, lane, _, way)) = views.get(&d.dog) else {
            d.done = true;
            d.speed = 0.0;
            continue;
        };
        if mode == DriveMode::Done {
            d.done = true;
            d.speed = 0.0;
            continue;
        }
        let Some(f) = flocks.get(&d.dog) else {
            continue;
        };
        let pos = t.translation;
        let near = wide(pos);
        let (heading, speed) = sheep_step(&mut d, e, pos, &f.sheep, (dog, way), lane, &near, dt);
        d.heading = heading;
        d.speed = speed;
    }
    // The shepherds.
    for (t, s, motor, mut intent) in &mut shepherds {
        let Some(&(_, mode, lane, middle, heading)) = views.get(&s.dog) else {
            continue;
        };
        let Some(f) = flocks.get(&s.dog) else {
            continue;
        };
        let pos = t.translation;
        // Behind the tail, on its side of the lane.
        let tail = f
            .sheep
            .iter()
            .map(|s| (xz(s.1) - xz(middle)).dot(heading))
            .fold(0.0f64, f64::min);
        let across = DVec2::new(-heading.y, heading.x) * s.side as f64;
        let mut at = xz(middle) + heading * (tail - SHEPHERD_BEHIND_M as f64);
        if let Some((q, dir)) = lane {
            // On the lane's edge.
            let off = (at - q).dot(DVec2::new(-dir.y, dir.x));
            at -= DVec2::new(-dir.y, dir.x) * off;
            at += across * (LANE_M as f64 - 0.8);
        } else {
            at += across * 2.0;
        }
        let to = Vec3::new((at.x - pos.x) as f32, 0.0, (at.y - pos.z) as f32);
        let d = to.length();
        let run = motor.run_speed.max(0.1);
        if mode != DriveMode::Done && d > 0.8 {
            let pace = (d * 0.6).clamp(0.4, SHEPHERD_PACE * 1.6);
            intent.direction = to / d * pace / run;
        } else {
            intent.direction = Vec3::ZERO;
        }
        intent.look = flat(middle - pos).try_normalize();
    }
}

/// The dog's move this tick: collect or drive, flank round, or hold.
fn drive(d: &mut Drove, pos: DVec3, f: &Flock, roads: Option<&NavRoads>) {
    let n = f.sheep.len() as f32;
    let middle = f.sheep.iter().map(|s| s.1).sum::<DVec3>() / n as f64;
    // How far it has come, along its way (a shift of the world's origin moves the middle far
    // in one tick: not counted).
    if d.middle != DVec3::ZERO {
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
    // Where to: on along the road from the flock.
    d.lane = None;
    let mut goal = xz(middle) + d.heading * GOAL_AHEAD_M;
    if let Some(r) = roads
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
    let (far, far_d) = f
        .sheep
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
    if turn.abs() > 0.9 && me.length() > 0.5 {
        mode = DriveMode::Flank;
        if mode != d.mode {
            d.side = turn.signum();
        }
        let r = me.length().max(radius);
        let a = angle + d.side * 0.6;
        to = middle + DVec3::new((a.cos() * r) as f64, 0.0, (a.sin() * r) as f64);
    }
    // Too near a sheep to go on (unless running round, wide of them).
    let nearest = f
        .sheep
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
    (dog, way): (DVec3, DVec2),
    lane: Option<(DVec2, DVec2)>,
    people: &[DVec3],
    dt: f32,
) -> (Vec3, f32) {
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
    for p in people {
        let off = flat(pos - *p);
        let l = off.length();
        if l > 1e-3 && l < MAKE_WAY_M {
            let back = off.dot(ahead).min(0.0);
            let mut side = off - ahead * back;
            if side.length() < 0.3 {
                // Square in front of them: round on its own side of the lane.
                side = Vec3::new(-ahead.z, 0.0, ahead.x) * if d.rng & 2 == 0 { 0.5 } else { -0.5 };
            }
            let push = 2.5 * (1.0 - l / MAKE_WAY_M);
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
    let speed = if making_way {
        walk.max(SHEEP_TROT * away.length().min(1.0))
    } else {
        walk
    };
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
    want += away * 2.0 + lane_pull;
    // The way it was going, eased by the step (Strömbom's h per step of about 0.25 s).
    let keep = INERTIA.powf(dt / 0.25);
    let heading = (d.heading * keep * 2.0 + want.normalize_or_zero() * (1.0 - keep) * 2.0)
        .normalize_or(d.heading);
    (heading, speed)
}

/// The dog's order this tick ([`crate::wildlife`] moves it by it).
pub fn dog_order(d: &Drove, pos: DVec3, motor: &NpcMotor) -> Order {
    let run = motor.run_speed.max(0.1);
    let mut o = Order {
        look: Some(d.middle),
        ..Default::default()
    };
    match d.mode {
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
            settle: Some(pos),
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
