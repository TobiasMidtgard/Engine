//! Limewashing the house front: on a fair day now and then a household whitewashes the wall
//! beside its door. One of them brings out a bucket of lime and a long brush, sets the bucket
//! down by the wall and works along it, dipping the brush every so often; the fresh band
//! grows white across the wall behind it (wet and greyer at first, drying bright), and stays
//! white afterwards. A neighbour going by may say something about it.
//!
//! * **When.** Each home its own fair days ([`WASH_IN_100`] a day), starting at its own hour
//!   ([`WASH_H`], home from the day's work) while one of the household is at home and free, until its wall is done
//!   (a whole wall takes [`WASH_S`] of brushing, over one day or more). Rain or the worker
//!   called away stops it; what is done stays done.
//! * **Where.** The stretch of wall on the door's other side from the woodpile (and not where
//!   a shop's board stands), from [`WASH_FROM_M`] along it for [`WASH_W_M`], [`WASH_LOW_M`] to
//!   [`WASH_HIGH_M`] high, with room to stand before it (from the planner).
//! * **Animation.** Triggers `set_down_bucket` (out with the bucket, set down at the right
//!   foot, shown on the ground from [`BUCKET_DOWN_S`]), `dip_brush` or `dip_brush_left` (stooping
//!   to the bucket on that hand: it stays behind as the worker steps along), `take_up_bucket`
//!   (done; off the ground at [`BUCKET_UP_S`]); param `limewash` (the long brush worked up and
//!   down the wall, held on through the dips), `carry_bucket` (on the way out, and in once the
//!   bucket is up).
//! * **Talk.** A neighbour passing near may say [`BarkLine::Brightens`].
//!
//! Limewash (slaked lime and water, sometimes tallow or pigment) was put on the walls of
//! timber-framed and cob houses inside and out, renewed every year or two, often in spring;
//! it was brushed on in thin coats and dries from grey to white (Historic England, *Practical
//! Building Conservation: Mortars, Renders and Plasters*, 2011; Weald & Downland museum
//! notes). In the games: the painted walls of Kingdom Come: Deliverance's villages.

use std::collections::HashMap;

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::bark::BarkLine;
use crate::chores::Homebody;
use crate::days::{Activity, Around, Want};

/// The washed stretch starts this far along the wall from the door's middle (m), runs at most
/// this long (m, short of the house's corner) and at least this long, from this high to this
/// high (m).
pub const WASH_FROM_M: f64 = 0.8;
pub const WASH_W_M: f64 = 2.6;
pub const WASH_LEAST_M: f64 = 1.2;
/// A house's room lies this far inside its outer wall (m).
pub const WALL_THICK_M: f64 = 0.4;
pub const WASH_LOW_M: f64 = 0.12;
pub const WASH_HIGH_M: f64 = 2.3;
/// The worker stands this far out from the wall (m), this far ahead of the fresh edge (m);
/// the bucket this far back along and out.
pub const STAND_OUT_M: f64 = 0.62;
pub const STAND_AHEAD_M: f64 = 0.3;
pub const BUCKET_BACK_M: f64 = 0.55;
pub const BUCKET_OUT_M: f64 = 0.3;
/// A home limewashes on this many fair days in a hundred, starting between these hours (h,
/// home from the day's work, before the evening out of doors) and not after this long past
/// its start (h).
pub const WASH_IN_100: u64 = 8;
pub const WASH_H: [f64; 2] = [17.55, 18.1];
pub const LATE_H: f64 = 0.4;
/// A whole wall's brushing (s); a dip every this often (s, between), taking this long (s);
/// setting the bucket down or taking it up (s).
pub const WASH_S: f64 = 480.0;
pub const DIP_S: [f64; 2] = [11.0, 17.0];
pub const DIP_TAKES_S: f64 = 2.2;
pub const SET_S: f64 = 2.0;
/// The bucket is on the ground this far into setting it down, and off it this far into taking
/// it up (s): the animation's `BUCKET_DOWN_AT`, `BUCKET_UP_AT`.
pub const BUCKET_DOWN_S: f64 = 0.8;
pub const BUCKET_UP_S: f64 = 1.05;
/// Setting the bucket down or taking it up, it stands at the right foot: this far to the right
/// and ahead of the worker (m, the animation's `BUCKET_AT`).
pub const BUCKET_AT_M: [f64; 2] = [0.3, 0.1];
/// Fresh lime is grey until it dries (s).
pub const DRY_S: f64 = 900.0;
/// A neighbour passing this near (m) remarks on it, this many in a hundred.
pub const REMARK_M: f64 = 7.0;
pub const REMARK_IN_100: u64 = 35;
/// At its place within this (m); held there within this (m); gives up going after this (s).
pub const THERE_M: f64 = 0.6;
pub const HOLD_M: f64 = 1.5;
pub const GOING_MOST_S: f64 = 60.0;

const PARAMS: [&str; 2] = ["limewash", "carry_bucket"];

fn mix(parts: impl std::hash::Hash) -> u64 {
    crate::errands::mix(parts)
}

fn between(h: u64, [lo, hi]: [f64; 2]) -> f64 {
    lo + (hi - lo) * (h % 10_000) as f64 / 10_000.0
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    (a - b).with_y(0.0).length()
}

/// A home's wall to wash: the door's ground point and the way out, the side of the door.
#[derive(Debug, Clone, PartialEq)]
pub struct Wall {
    pub home: String,
    pub door: DVec3,
    pub out: DVec3,
    pub side: f64,
    /// How long the stretch runs (m, up to [`WASH_W_M`]: the wall may end sooner).
    pub len: f64,
}

impl Wall {
    /// On the ground at the wall's foot `along` it from the door's middle, `from_wall` out.
    pub fn at(door: DVec3, out: DVec3, side: f64, along: f64, from_wall: f64) -> DVec3 {
        crate::shops::Front::at(door, out, side, along, from_wall)
    }

    fn here(&self, along: f64, from_wall: f64) -> DVec3 {
        Self::at(self.door, self.out, self.side, along, from_wall)
    }

    /// Along the wall to the fresh edge, `done` of the way.
    pub fn edge(&self, done: f64) -> f64 {
        WASH_FROM_M + self.len * done.clamp(0.0, 1.0)
    }

    fn stand_along(&self, done: f64) -> f64 {
        (self.edge(done) + STAND_AHEAD_M).min(WASH_FROM_M + self.len - 0.2)
    }

    fn bucket_along(&self, done: f64) -> f64 {
        (self.stand_along(done) - BUCKET_BACK_M).max(WASH_FROM_M)
    }

    /// Where the worker stands with `done` of the wall washed.
    pub fn stand(&self, done: f64) -> DVec3 {
        self.here(self.stand_along(done), STAND_OUT_M)
    }

    /// The bucket by the worker's feet.
    pub fn bucket(&self, done: f64) -> DVec3 {
        self.here(self.bucket_along(done), BUCKET_OUT_M)
    }

    /// The wall before it (what it faces).
    pub fn face(&self) -> DVec3 {
        -self.out
    }

    /// The worker's right as it faces the wall.
    fn right(&self) -> DVec3 {
        self.face().cross(DVec3::Y)
    }

    /// The dip toward the bucket, on the hand it is on: the bucket stands back along the wall
    /// toward the door, the worker's right when the stretch runs on its left (`side` +1).
    pub fn dip(&self) -> &'static str {
        if self.side > 0.0 {
            "dip_brush"
        } else {
            "dip_brush_left"
        }
    }

    /// Where the worker stands to set the bucket down or take it up (the bucket at its right
    /// foot, [`BUCKET_AT_M`]).
    pub fn by_bucket(&self, done: f64) -> DVec3 {
        let [right, ahead] = BUCKET_AT_M;
        self.bucket(done) - self.right() * right - self.face() * ahead
    }

    /// The points that must be clear to stand along a stretch `len` long.
    pub fn needs(door: DVec3, out: DVec3, side: f64, len: f64) -> [DVec3; 4] {
        let at = |a: f64| Self::at(door, out, side, a, STAND_OUT_M);
        [
            at(WASH_FROM_M + 0.2),
            at(WASH_FROM_M + len * 0.5),
            at(WASH_FROM_M + len - 0.2),
            Self::at(door, out, side, WASH_FROM_M + 0.3, BUCKET_OUT_M),
        ]
    }

    /// The points along the wall's foot, inside it past the wall's thickness, a fifth of a
    /// meter apart from the stretch's start (the wall goes on while they are in the house).
    pub fn wall_points(door: DVec3, out: DVec3, side: f64) -> impl Iterator<Item = (f64, DVec3)> {
        (1..=(WASH_W_M * 5.0).round() as usize).map(move |k| {
            let a = k as f64 * 0.2;
            (a, Self::at(door, out, side, WASH_FROM_M + a, -0.8))
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stage {
    /// Out with the bucket to the wall.
    Going { since: f64 },
    /// Setting the bucket down.
    Setting { since: f64 },
    /// Brushing along the wall; dipping until (s), the next dip at (s).
    Washing { dip_until: f64, next_dip: f64 },
    /// Taking the bucket up to go in.
    Packing { since: f64 },
}

/// A wall being washed.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub home: String,
    pub worker: Entity,
    pub stage: Stage,
}

/// The town's limewashing.
#[derive(Resource, Debug, Default)]
pub struct Limewash {
    /// Nobody limewashes.
    pub quiet: bool,
    /// Instead of [`WASH_IN_100`], and of each home's own starting hour.
    pub wash_in_100: Option<u64>,
    pub start_h: Option<f64>,
    /// The homes' walls (`None`: no way out, or no room before the wall).
    pub walls: HashMap<String, Option<Wall>>,
    /// How much of each home's wall is washed (0 to 1) and when it was last brushed (s).
    pub washed: HashMap<String, (f64, f64)>,
    pub jobs: Vec<Job>,
    pub said: Vec<(Entity, DVec3, BarkLine)>,
    pub triggers: Vec<(Entity, &'static str)>,
    left: Vec<Entity>,
    /// Begun today (home), remarked on today (who, home).
    begun: Vec<String>,
    remarked: Vec<(Entity, String)>,
    day: u64,
    drawn: HashMap<String, (Entity, u64)>,
    now: f64,
}

impl Limewash {
    pub fn of(&self, who: Entity) -> Option<&Job> {
        self.jobs.iter().find(|j| j.worker == who)
    }

    pub fn busy(&self, who: Entity) -> bool {
        self.of(who).is_some()
    }

    pub fn let_go(&mut self) -> Vec<Entity> {
        std::mem::take(&mut self.left)
    }

    /// The homes whose walls are not known yet.
    pub fn unknown<'a>(&'a self, folk: &'a [Homebody]) -> impl Iterator<Item = &'a str> + 'a {
        folk.iter()
            .map(|f| f.home.as_str())
            .filter(|h| !self.walls.contains_key(*h))
    }

    /// How much of `home`'s wall is washed.
    pub fn done(&self, home: &str) -> f64 {
        self.washed.get(home).map_or(0.0, |w| w.0)
    }

    pub fn start_hour(home: &str, day: u64) -> f64 {
        between(mix((home, day, "limewash at")), WASH_H)
    }

    /// One step: begin, go on with and end each home's washing.
    pub fn tend(
        &mut self,
        folk: &[Homebody],
        day: u64,
        hour: f64,
        fair: bool,
        now: f64,
        events: &mut Vec<StoryEvent>,
    ) {
        let dt = if self.now > 0.0 {
            (now - self.now).clamp(0.0, 0.5)
        } else {
            0.0
        };
        self.now = now;
        if self.day != day {
            self.day = day;
            self.begun.clear();
            self.remarked.clear();
        }
        let said = |kind: &str, who: Entity, home: &str| StoryEvent {
            kind: kind.into(),
            actor: Some(who),
            item: "limewash".into(),
            place: home.into(),
            ..Default::default()
        };
        let body = |who: Entity| folk.iter().find(|f| f.who == who);
        // New jobs: the homes whose day it is, from their hour, one of them free at home.
        let odds = self.wash_in_100.unwrap_or(WASH_IN_100);
        if !self.quiet && fair {
            let homes: Vec<(String, Wall)> = self
                .walls
                .iter()
                .filter_map(|(h, w)| Some((h.clone(), w.clone()?)))
                .collect();
            for (home, _) in homes {
                let start = self.start_h.unwrap_or_else(|| Self::start_hour(&home, day));
                if self.done(&home) >= 1.0
                    || self.begun.contains(&home)
                    || hour < start
                    || hour > start + LATE_H
                    || mix((&home, day, "limewash")) % 100 >= odds
                {
                    continue;
                }
                let mut free: Vec<&Homebody> = folk
                    .iter()
                    .filter(|f| f.home == home && f.free && f.calm && !f.child)
                    .collect();
                free.sort_by_key(|f| (!f.homemaker, mix((&f.id, &home))));
                let Some(w) = free.first() else {
                    continue;
                };
                self.begun.push(home.clone());
                self.jobs.push(Job {
                    home: home.clone(),
                    worker: w.who,
                    stage: Stage::Going { since: now },
                });
                events.push(said("limewash_begun", w.who, &home));
            }
        }
        let mut gone = Vec::new();
        for (k, j) in self.jobs.iter_mut().enumerate() {
            let Some(Some(wall)) = self.walls.get(&j.home) else {
                gone.push(k);
                continue;
            };
            let me = body(j.worker);
            let calm = me.is_some_and(|m| m.calm);
            let entry = self.washed.entry(j.home.clone()).or_insert((0.0, 0.0));
            let done = entry.0;
            match j.stage {
                Stage::Going { since } => {
                    let there = me.is_some_and(|m| flat(m.pos, wall.stand(done)) < THERE_M + 0.6);
                    if !calm || !fair || self.quiet {
                        gone.push(k);
                    } else if there {
                        j.stage = Stage::Setting { since: now };
                        self.triggers.push((j.worker, "set_down_bucket"));
                    } else if now - since > GOING_MOST_S {
                        gone.push(k);
                    }
                }
                Stage::Setting { since } => {
                    if !calm {
                        gone.push(k);
                    } else if now - since >= SET_S {
                        let next = now + between(mix((&j.home, day, "dip", 0u32)), DIP_S);
                        j.stage = Stage::Washing {
                            dip_until: 0.0,
                            next_dip: next,
                        };
                    }
                }
                Stage::Washing {
                    dip_until,
                    next_dip,
                } => {
                    if !calm {
                        gone.push(k);
                        continue;
                    }
                    if now >= dip_until {
                        entry.0 = (entry.0 + dt / WASH_S).min(1.0);
                        entry.1 = now;
                    }
                    if entry.0 >= 1.0 || !fair || self.quiet {
                        if entry.0 >= 1.0 {
                            events.push(said("limewash_done", j.worker, &j.home));
                        }
                        j.stage = Stage::Packing { since: now };
                        self.triggers.push((j.worker, "take_up_bucket"));
                    } else if now >= next_dip {
                        self.triggers.push((j.worker, wall.dip()));
                        let n = (now * 10.0) as u64;
                        j.stage = Stage::Washing {
                            dip_until: now + DIP_TAKES_S,
                            next_dip: now + between(mix((&j.home, day, "dip", n)), DIP_S),
                        };
                    }
                }
                Stage::Packing { since } => {
                    if now - since >= SET_S || !calm {
                        gone.push(k);
                    }
                }
            }
        }
        for k in gone.into_iter().rev() {
            let j = self.jobs.remove(k);
            self.left.push(j.worker);
        }
        // Neighbours going by say something about it.
        let working: Vec<(String, DVec3, Entity)> = self
            .jobs
            .iter()
            .filter(|j| matches!(j.stage, Stage::Washing { .. }))
            .filter_map(|j| {
                let w = self.walls.get(&j.home)?.as_ref()?;
                Some((j.home.clone(), w.stand(self.done(&j.home)), j.worker))
            })
            .collect();
        for (home, at, worker) in working {
            for f in folk {
                if f.home == home
                    || f.who == worker
                    || !f.calm
                    || f.child
                    || flat(f.pos, at) > REMARK_M
                    || self.remarked.iter().any(|r| r.0 == f.who && r.1 == home)
                {
                    continue;
                }
                self.remarked.push((f.who, home.clone()));
                if mix((&f.id, &home, day, "remark")) % 100 < REMARK_IN_100 {
                    self.said.push((f.who, f.pos, BarkLine::Brightens));
                }
            }
        }
    }

    /// Where `who` goes (its place, the way it faces) and whether it carries the bucket.
    pub fn goal_of(&self, who: Entity) -> Option<(DVec3, Option<DVec3>, bool)> {
        let j = self.of(who)?;
        let w = self.walls.get(&j.home)?.as_ref()?;
        let done = self.done(&j.home);
        let at = w.stand(done);
        Some(match j.stage {
            Stage::Going { .. } => (at, None, true),
            Stage::Setting { .. } => (w.by_bucket(done), Some(w.face()), false),
            Stage::Packing { since } => (
                w.by_bucket(done),
                Some(w.face()),
                self.now - since >= BUCKET_UP_S,
            ),
            Stage::Washing { .. } => (at, Some(w.face()), false),
        })
    }

    /// Held on its place before the wall once there (where, facing).
    pub fn held(&self, who: Entity, pos: DVec3) -> Option<(DVec3, DVec3)> {
        let j = self.of(who)?;
        if matches!(j.stage, Stage::Going { .. }) {
            return None;
        }
        let (at, face, _) = self.goal_of(who)?;
        (flat(pos, at) < HOLD_M).then_some((at, face?))
    }

    /// Draw each wall's fresh lime, and the bucket while one works.
    pub(crate) fn show(&mut self, commands: &mut Commands) {
        let wanted: Vec<(String, Wall, f64, bool, bool)> = self
            .walls
            .iter()
            .filter_map(|(h, w)| {
                let w = w.clone()?;
                let (done, brushed) = self.washed.get(h).copied().unwrap_or((0.0, 0.0));
                let bucket = self.jobs.iter().any(|j| {
                    &j.home == h
                        && match j.stage {
                            Stage::Going { .. } => false,
                            Stage::Setting { since } => self.now - since >= BUCKET_DOWN_S,
                            Stage::Washing { .. } => true,
                            Stage::Packing { since } => self.now - since < BUCKET_UP_S,
                        }
                });
                (done > 0.0 || bucket).then(|| {
                    let wet = self.now - brushed < DRY_S;
                    (h.clone(), w, done, wet, bucket)
                })
            })
            .collect();
        for (home, wall, done, wet, bucket) in wanted {
            let key =
                ((done * 200.0).round() as u64) << 2 | u64::from(wet) << 1 | u64::from(bucket);
            if let Some(&(e, k)) = self.drawn.get(&home) {
                if k == key {
                    continue;
                }
                if let Ok(mut ec) = commands.get_entity(e) {
                    ec.despawn();
                }
            }
            let root = draw_wall(commands, &wall, done, wet, bucket);
            self.drawn.insert(home, (root, key));
        }
    }
}

/// The fresh lime on the wall (from the door's end to the edge) and the bucket by it.
fn draw_wall(commands: &mut Commands, w: &Wall, done: f64, wet: bool, bucket: bool) -> Entity {
    let yaw = w.out.x.atan2(w.out.z) as f32;
    let root = commands
        .spawn((
            Name::new("limewash"),
            Transform {
                translation: w.here(0.0, 0.0),
                rotation: Quat::from_rotation_y(yaw),
                ..Default::default()
            },
        ))
        .id();
    // The root's local +X is the door's left (as one comes out): along the wall on `side`
    // is local -X * side.
    let local = |along: f64, up: f64, out: f64| DVec3::new(-w.side * along, up, out);
    // Wet lime is a grey wash (it lights up about two and a half times in the sun); it dries
    // to white.
    let lime = if wet {
        StandardMaterial::hex(0x8e8c84).with_roughness(0.5)
    } else {
        StandardMaterial::hex(0xf4f1e8).with_roughness(0.95)
    };
    let len = w.len * done.clamp(0.0, 1.0);
    if len > 0.01 {
        let high = WASH_HIGH_M - WASH_LOW_M;
        commands.spawn((
            Transform::from_translation(local(
                WASH_FROM_M + len * 0.5,
                WASH_LOW_M + high * 0.5,
                0.012,
            )),
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [len as f32, high as f32, 0.01],
                },
                lime,
            ),
            ChildOf(root),
        ));
        // A ragged drip-edge at the fresh end: a few short strokes (none once it is done).
        for i in (0..4).filter(|_| done < 1.0) {
            let y = WASH_LOW_M + 0.3 + 0.5 * f64::from(i);
            let reach = 0.04 + 0.05 * f64::from((i * 7 + 3) % 4);
            commands.spawn((
                Transform::from_translation(local(WASH_FROM_M + len + reach * 0.5, y, 0.012)),
                MeshRenderer::new(
                    Shape::Cuboid {
                        size: [reach as f32, 0.32, 0.01],
                    },
                    lime,
                ),
                ChildOf(root),
            ));
        }
    }
    if bucket {
        let c = local(w.bucket_along(done), 0.0, BUCKET_OUT_M);
        let wood = StandardMaterial::hex(0x6b5036).with_roughness(0.85);
        commands.spawn((
            Transform::from_translation(c + DVec3::Y * 0.17),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: 0.15,
                    height: 0.34,
                    segments: 16,
                },
                wood,
            ),
            ChildOf(root),
        ));
        commands.spawn((
            Transform::from_translation(c + DVec3::Y * 0.33),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: 0.13,
                    height: 0.01,
                    segments: 16,
                },
                StandardMaterial::hex(0xe8e5da).with_roughness(0.4),
            ),
            ChildOf(root),
        ));
    }
    root
}

fn poses(anim: Option<&mut AnimationParams>, on: &[(&str, bool)]) {
    let Some(an) = anim else {
        return;
    };
    for &(n, v) in on {
        let v = if v { 1.0 } else { 0.0 };
        if an.get(n) != v {
            an.set(n, v);
        }
    }
}

/// Off with the limewasher's poses.
pub(crate) fn calm(anim: Option<&mut AnimationParams>) {
    let off: Vec<(&str, bool)> = PARAMS.iter().map(|&p| (p, false)).collect();
    poses(anim, &off);
}

/// What one limewashing wants this step.
pub(crate) fn limewash_want(
    l: &Limewash,
    a: &Around,
    anim: Option<&mut AnimationParams>,
) -> Option<Want> {
    let j = l.of(a.me)?;
    let (at, face, carry) = l.goal_of(a.me)?;
    // The brush held on through the dips (the dip layers over it).
    let brushing = matches!(j.stage, Stage::Washing { .. });
    poses(anim, &[("limewash", brushing), ("carry_bucket", carry)]);
    Some(Want {
        activity: Activity::Chore,
        at: Some(at),
        facing: face.map(|f| f.as_vec3()),
        look: face.map(|_| at + DVec3::Y * 1.4 - a_bit_out(j, l)),
        ..Default::default()
    })
}

/// From the place toward the wall (what it looks at).
fn a_bit_out(j: &Job, l: &Limewash) -> DVec3 {
    l.walls
        .get(&j.home)
        .and_then(|w| w.as_ref())
        .map_or(DVec3::ZERO, |w| w.out * (STAND_OUT_M - 0.05))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(n: u32) -> Entity {
        Entity::from_raw_u32(n).unwrap()
    }

    fn body(n: u32, home: &str, pos: DVec3) -> Homebody {
        Homebody {
            who: e(n),
            id: format!("p{n}"),
            pos,
            home: home.into(),
            homemaker: true,
            child: false,
            free: true,
            calm: true,
        }
    }

    fn wall() -> Wall {
        Wall {
            home: "town.h1".into(),
            door: DVec3::new(0.0, 0.0, 1.2),
            out: DVec3::Z,
            side: 1.0,
            len: WASH_W_M,
        }
    }

    #[test]
    fn the_stretch_lies_beside_the_door_and_the_worker_before_it() {
        let w = wall();
        let s = w.stand(0.0);
        let right = DVec3::new(-1.0, 0.0, 0.0);
        let along = (s - w.door).dot(right);
        assert!(along > WASH_FROM_M && along < WASH_FROM_M + 0.6, "{along}");
        assert!((s.z - (1.2 - crate::chores::DOOR_OUT_M + STAND_OUT_M)).abs() < 1e-9);
        let later = (w.stand(0.8) - w.door).dot(right);
        assert!(
            later > along + 1.5,
            "it moves along with the fresh edge: {later}"
        );
        assert!(flat(w.bucket(0.5), w.stand(0.5)) < 0.8);
    }

    /// A day at one wall: the worker steps along as the tend says, each step `dt` s.
    fn run(l: &mut Limewash, who: &mut Homebody, from_h: f64, secs: f64, fair: bool) -> f64 {
        let mut ev = Vec::new();
        let mut t = l.now.max(1.0);
        let end = t + secs;
        while t < end {
            let hour = from_h + (t - 1.0) / 3600.0;
            l.tend(std::slice::from_ref(who), 3, hour, fair, t, &mut ev);
            if let Some((at, _, _)) = l.goal_of(who.who) {
                let d = at - who.pos;
                let step = d.length().min(1.4 * 0.25);
                if d.length() > 1e-6 {
                    who.pos += d.normalize() * step;
                }
            }
            t += 0.25;
        }
        t
    }

    #[test]
    fn a_household_washes_its_wall_white_dipping_the_brush_and_takes_the_bucket_in() {
        let mut l = Limewash {
            wash_in_100: Some(100),
            ..Default::default()
        };
        l.walls.insert("town.h1".into(), Some(wall()));
        let start = Limewash::start_hour("town.h1", 3);
        let mut who = body(1, "town.h1", DVec3::new(0.0, 0.0, 0.0));
        run(&mut l, &mut who, start + 0.01, 30.0, true);
        let j = l.of(e(1)).expect("out to wash");
        assert!(matches!(j.stage, Stage::Washing { .. }), "{:?}", j.stage);
        assert!(l.triggers.iter().any(|t| t.1 == "set_down_bucket"));
        run(&mut l, &mut who, start + 0.02, 120.0, true);
        let half = l.done("town.h1");
        assert!(half > 0.15 && half < 0.35, "{half}");
        assert!(l.triggers.iter().filter(|t| t.1 == "dip_brush").count() >= 5);
        // It stands at the fresh edge.
        assert!(flat(who.pos, wall().stand(half)) < 0.5);
        run(&mut l, &mut who, start + 0.06, WASH_S, true);
        assert_eq!(l.done("town.h1"), 1.0);
        assert!(l.triggers.iter().any(|t| t.1 == "take_up_bucket"));
        assert!(l.of(e(1)).is_none(), "in again");
        assert!(l.let_go().contains(&e(1)));
    }

    #[test]
    fn the_bucket_stands_at_the_right_foot_and_each_dip_reaches_the_hand_it_is_on() {
        let w = wall();
        // Facing the wall (-Z), the right is +X; the stretch runs on along -X for side +1,
        // so the bucket left behind toward the door is on the right.
        let right = w.face().cross(DVec3::Y);
        assert!((right.x - 1.0).abs() < 1e-9, "{right}");
        assert_eq!(w.dip(), "dip_brush");
        let b = w.bucket(0.3);
        let at = w.by_bucket(0.3);
        let off = b - at;
        assert!((off.dot(right) - BUCKET_AT_M[0]).abs() < 1e-9);
        assert!((off.dot(w.face()) - BUCKET_AT_M[1]).abs() < 1e-9);
        let s = w.stand(0.3) - b;
        assert!(
            s.dot(right) < -0.4,
            "stepped on along past it: bucket on the right"
        );
        let other = Wall {
            side: -1.0,
            ..wall()
        };
        assert_eq!(other.dip(), "dip_brush_left");
    }

    #[test]
    fn rain_stops_it_and_what_is_done_stays_done() {
        let mut l = Limewash {
            wash_in_100: Some(100),
            ..Default::default()
        };
        l.walls.insert("town.h1".into(), Some(wall()));
        let start = Limewash::start_hour("town.h1", 3);
        let mut who = body(1, "town.h1", DVec3::ZERO);
        run(&mut l, &mut who, start + 0.01, 90.0, true);
        let done = l.done("town.h1");
        assert!(done > 0.05);
        run(&mut l, &mut who, start + 0.04, 10.0, false);
        assert!(l.of(e(1)).is_none());
        assert_eq!(l.done("town.h1"), done);
        // Not begun again the same day.
        run(&mut l, &mut who, start + 0.05, 10.0, true);
        assert!(l.of(e(1)).is_none());
    }

    #[test]
    fn a_neighbour_going_by_may_remark_on_it_once() {
        let mut l = Limewash {
            wash_in_100: Some(100),
            ..Default::default()
        };
        l.walls.insert("town.h1".into(), Some(wall()));
        let start = Limewash::start_hour("town.h1", 3);
        let mut who = body(1, "town.h1", DVec3::ZERO);
        run(&mut l, &mut who, start + 0.01, 30.0, true);
        let mut ev = Vec::new();
        let near = wall().stand(l.done("town.h1")) + DVec3::Z * 3.0;
        let mut folk = vec![who.clone()];
        for n in 2..30 {
            folk.push(body(n, &format!("town.h{n}"), near));
        }
        for _ in 0..8 {
            let t = l.now + 0.25;
            folk[0].pos = wall().stand(l.done("town.h1"));
            l.tend(&folk, 3, start + 0.02, true, t, &mut ev);
        }
        let n = l.said.iter().filter(|s| s.2 == BarkLine::Brightens).count();
        assert!(n > 0 && n < 28, "some of them, once each: {n}");
    }
}
