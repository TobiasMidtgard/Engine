//! Ferries that run.
//!
//! While a town is edited a ferry is one piece: a post on each landing, a rope between them
//! and a punt that lies somewhere along it. Once the game's time runs, [`launch`] takes the
//! punt out of the piece ([`crate::pieces::crossings::FERRY_POSTS`]) and puts it on the water
//! as a body of its own, a [`Punt`], which [`haul`] moves:
//!
//! - It lies at a landing until somebody steps aboard. A moment later it sets off and carries
//!   them over.
//! - Somebody who stands at the other landing for a moment has called it: it comes over
//!   empty.
//! - Whoever stays aboard at the far side is taken back after a while.
//!
//! [`lay_ropes`] draws the rope from post to post through the punt's two forks, slack behind
//! and before it.

use engine_assets::{Assets, Handle};
use engine_core::math::{DQuat, DVec3, Quat, Vec3};
use engine_core::prelude::*;
use engine_core::time::FixedTime;
use engine_core::transform::TransformInterpolation;
use engine_render::{MaterialRef, Mesh, MeshRef, MeshRenderer};
use engine_world::physics::{CharacterController, Collider, ColliderShape, RigidBody, Velocity};

use crate::mats::{Mat, material};
use crate::pieces::crossings::{self, FERRY_POSTS, PUNT_DECK, PUNT_LONG};
use crate::{KitCache, KitGhost, KitPart, KitPiece, built};

/// The pace it is hauled at, m/s, and how fast it takes up that pace, m/s².
const PACE: f64 = 1.9;
const PULL: f64 = 0.55;
/// Seconds somebody stands aboard, or at the other landing, before it sets off.
const ABOARD_S: f64 = 1.2;
const CALLED_S: f64 = 1.5;
/// Seconds before it takes back somebody who came over with it and stayed aboard.
const STAYED_S: f64 = 9.0;
/// How far back from its edge a landing is one to be called from, meters.
const LANDING: f64 = 2.6;
/// Pieces of rope from a post to the punt, and how thick it is.
const SLACK_PIECES: usize = 8;
const ROPE: f32 = 0.026;

/// A ferry's punt under way or moored, on the entity that is its body.
#[derive(Component, Debug, Clone)]
pub struct Punt {
    /// The ferry it runs for.
    pub ferry: Entity,
    /// The middle of the ferry's crossing, level with its landings, and the way over.
    mid: DVec3,
    turn: DQuat,
    /// How long the crossing is from landing to landing, and how wide the punt.
    span: f64,
    wide: f64,
    pub run: Run,
    /// The rope's pieces, from the first post to the second.
    rope: Vec<Entity>,
}

/// Where a punt is and what it is about to do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Run {
    /// How far from its first mooring to its second, meters, and how far along it is.
    pub way: f64,
    pub at: f64,
    /// Speed along the way, m/s.
    pub speed: f64,
    /// The mooring it is on its way to.
    pub bound: Option<usize>,
    /// Seconds somebody has been aboard, or calling, since it moored.
    pub waited: f64,
    /// Somebody who came over with it is still aboard.
    pub rode: bool,
}

impl Run {
    /// A punt made fast at the end of its way nearer to `at` (meters along it).
    pub fn new(way: f64, at: f64) -> Self {
        Self {
            way,
            at: if at > way * 0.5 { way } else { 0.0 },
            speed: 0.0,
            bound: None,
            waited: 0.0,
            rode: false,
        }
    }

    /// The mooring it lies at, or is nearest to.
    pub fn side(&self) -> usize {
        usize::from(self.at > self.way * 0.5)
    }

    /// `dt` seconds on: with somebody `aboard`, and somebody standing at each landing.
    pub fn step(&mut self, dt: f64, aboard: bool, calls: [bool; 2]) {
        if let Some(to) = self.bound {
            let goal = if to == 0 { 0.0 } else { self.way };
            let left = goal - self.at;
            // As fast as it can still come to rest from.
            let most = PACE.min((2.0 * PULL * left.abs()).sqrt()).max(0.06);
            let want = left.signum() * most;
            self.speed += (want - self.speed).clamp(-1.5 * PULL * dt, 1.5 * PULL * dt);
            if left.abs() <= (self.speed * dt).abs().max(0.004) {
                self.at = goal;
                self.speed = 0.0;
                self.bound = None;
                self.waited = 0.0;
                self.rode = aboard;
            } else {
                self.at += self.speed * dt;
            }
            return;
        }
        let here = self.side();
        self.rode &= aboard;
        let after = if aboard && self.rode {
            STAYED_S
        } else if aboard {
            ABOARD_S
        } else if calls[1 - here] && !calls[here] {
            CALLED_S
        } else {
            self.waited = 0.0;
            return;
        };
        self.waited += dt;
        if self.waited >= after {
            self.bound = Some(1 - here);
        }
    }
}

impl Punt {
    /// Its deck's middle, level with the landings, for a place along its way.
    fn place(&self, at: f64) -> DVec3 {
        self.mid + self.turn * DVec3::X * (at - self.run.way * 0.5)
    }

    /// Whether feet at `p` stand on its deck.
    fn aboard(&self, p: DVec3) -> bool {
        let own = self.turn.inverse() * (p - self.place(self.run.at));
        own.x.abs() < PUNT_LONG as f64 * 0.5 + 0.1
            && own.z.abs() < self.wide * 0.5
            && (own.y - PUNT_DECK as f64).abs() < 0.45
    }

    /// The landing feet at `p` stand on, near the punt's mooring.
    fn landing(&self, p: DVec3) -> Option<usize> {
        let own = self.turn.inverse() * (p - self.mid);
        let back = own.x.abs() - self.span * 0.5;
        ((-0.2..LANDING).contains(&back) && own.z.abs() < 1.6 && own.y.abs() < 0.6)
            .then_some(usize::from(own.x > 0.0))
    }
}

type Moored<'a> = (Entity, &'a mut KitPiece, &'a GlobalTransform);

/// Puts the punt of every ferry on the water, the first step after the ferry was built.
pub(crate) fn launch(
    mut commands: Commands,
    mut ferries: Query<Moored, Without<KitGhost>>,
    mut cache: ResMut<KitCache>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    for (e, mut piece, at) in &mut ferries {
        if piece.piece != "ferry" || piece.flags & FERRY_POSTS != 0 {
            continue;
        }
        let size = piece.size();
        let (span, wide) = (size.x.max(7.0), size.z.max(1.6));
        let punt = KitPiece {
            piece: "punt".into(),
            size: [0.0, 0.0, wide],
            ..piece.clone()
        };
        let made = built(&mut cache, &mut meshes, &punt);
        let to = at.to_transform();
        let way = crossings::ferry_way(span) as f64;
        let run = Run::new(
            way,
            crossings::ferry_at(span, piece.seed) as f64 + way * 0.5,
        );
        let shapes = made
            .solids
            .iter()
            .map(|s| {
                let half_extents = s.half;
                (s.center, s.rot, ColliderShape::Cuboid { half_extents })
            })
            .collect();
        let mut punt = Punt {
            ferry: e,
            mid: to.translation,
            turn: to.rotation.as_dquat(),
            span: span as f64,
            wide: wide as f64,
            run,
            rope: Vec::new(),
        };
        let start = punt.place(run.at);
        let part = |mat: Mat, mesh: Handle<Mesh>| {
            let mut r =
                MeshRenderer::new(MeshRef::Handle(mesh), MaterialRef::Inline(material(mat)));
            r.cast_shadows = mat.casts_shadow();
            r
        };
        let rope = meshes.get_or_insert_keyed("kit/ferry_rope", || {
            engine_render::mesh::cylinder(1.0, 1.0, 1.0, 6)
        });
        punt.rope = (0..SLACK_PIECES * 2 + 1)
            .map(|_| {
                commands
                    .spawn((
                        KitPart,
                        Transform::from_translation(start),
                        part(Mat::Rope, rope),
                    ))
                    .id()
            })
            .collect();
        let hull = commands
            .spawn((
                Name::new("Ferry punt"),
                Transform::from_translation(start).with_rotation(to.rotation),
                TransformInterpolation::default(),
                RigidBody::kinematic(),
                Velocity::default(),
                Collider {
                    shape: ColliderShape::Compound(shapes),
                    ..Default::default()
                },
                punt,
            ))
            .id();
        for (mat, _, mesh) in &made.meshes {
            commands.spawn((
                KitPart,
                Transform::IDENTITY,
                part(*mat, *mesh),
                ChildOf(hull),
            ));
        }
        piece.flags |= FERRY_POSTS;
    }
}

/// Hauls the punts over (`FixedUpdate`, before the physics: it moves them by their
/// velocity, and carries whoever stands on them).
pub(crate) fn haul(
    mut commands: Commands,
    time: Res<Time>,
    people: Query<(&Transform, &CharacterController), Without<Punt>>,
    mut punts: Query<(Entity, &mut Punt, &mut Transform, &mut Velocity)>,
    ferries: Query<(), With<KitPiece>>,
    bodies: Option<Res<engine_world::physics::PhysicsBackend>>,
) {
    let dt = time.delta_secs_f64();
    if dt <= 0.0 {
        return;
    }
    for (e, mut punt, mut at, mut velocity) in &mut punts {
        if ferries.get(punt.ferry).is_err() {
            for &r in &punt.rope {
                commands.entity(r).despawn();
            }
            commands.entity(e).despawn();
            continue;
        }
        let (mut aboard, mut calls) = (false, [false; 2]);
        for (who, body) in &people {
            // (Upright: what lies or climbs is not waiting for a boat.)
            let feet = who.translation - DVec3::Y * body.height as f64 * 0.5;
            if feet.distance_squared(punt.mid) > (punt.span * 0.5 + 6.0).powi(2) {
                continue;
            }
            if punt.aboard(feet) {
                aboard = true;
            } else if let Some(k) = punt.landing(feet) {
                calls[k] = true;
            }
        }
        let mut run = punt.run;
        run.step(dt, aboard, calls);
        punt.run = run;
        let to = punt.place(run.at);
        let v = ((to - at.translation) / dt).as_vec3();
        if velocity.linear != v {
            velocity.linear = v;
        }
        if bodies.is_none() && at.translation != to {
            at.translation = to;
        }
    }
}

/// Lays every ferry's rope along its posts and its punt as it is drawn (`Update`).
pub(crate) fn lay_ropes(
    fixed: Res<FixedTime>,
    punts: Query<(&Punt, &Transform, Option<&TransformInterpolation>)>,
    mut pieces: Query<&mut Transform, Without<Punt>>,
) {
    for (punt, at, between) in &punts {
        let seen = between
            .and_then(|b| b.previous)
            .map_or(*at, |p| p.lerp(at, fixed.alpha()));
        let to_world = |p: Vec3| punt.mid + punt.turn * p.as_dvec3();
        let x = (punt.turn.inverse() * (seen.translation - punt.mid)).x as f32;
        let line = crossings::ferry_rope(punt.span as f32, punt.wide as f32, x);
        let mut points = Vec::with_capacity(punt.rope.len() + 1);
        for (k, (a, b, sag)) in line.into_iter().enumerate() {
            let n = if k == 1 { 1 } else { SLACK_PIECES };
            for i in 0..n {
                let t = i as f32 / n as f32;
                points.push(a.lerp(b, t) - Vec3::Y * (sag * 4.0 * t * (1.0 - t)));
            }
            if k == 2 {
                points.push(b);
            }
        }
        for (w, &e) in points.windows(2).zip(&punt.rope) {
            let (a, b) = (to_world(w[0]), to_world(w[1]));
            let d = (b - a).as_vec3();
            let long = d.length().max(1e-4);
            if let Ok(mut t) = pieces.get_mut(e) {
                t.set_if_neq(Transform {
                    translation: a + (b - a) * 0.5,
                    rotation: Quat::from_rotation_arc(Vec3::Y, d / long),
                    scale: Vec3::new(ROPE, long, ROPE),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 1.0 / 60.0;

    fn moored(way: f64, side: usize) -> Run {
        let run = Run::new(way, way * (0.2 + 0.6 * side as f64));
        assert_eq!((run.bound, run.side()), (None, side));
        run
    }

    /// Steps until `done`, at most `secs`; returns how long it took.
    fn until(run: &mut Run, secs: f64, now: [bool; 3], done: impl Fn(&Run) -> bool) -> Option<f64> {
        let mut t = 0.0;
        while t < secs {
            run.step(DT, now[0], [now[1], now[2]]);
            t += DT;
            if done(run) {
                return Some(t);
            }
        }
        None
    }

    #[test]
    fn it_carries_over_whoever_steps_aboard_and_waits_for_them_to_step_off() {
        let mut run = moored(18.0, 0);
        // Nobody there: it stays.
        assert!(until(&mut run, 30.0, [false; 3], |r| r.bound.is_some()).is_none());
        let off = until(&mut run, 5.0, [true, false, false], |r| r.bound == Some(1)).unwrap();
        assert!(off < 2.0, "sets off after {off} s");
        let over = until(&mut run, 60.0, [true, false, false], |r| r.bound.is_none()).unwrap();
        assert!((9.0..20.0).contains(&over), "over in {over} s");
        assert_eq!((run.side(), run.at), (1, 18.0));
        // Still aboard: there is time to step off before it goes back.
        assert!(until(&mut run, 8.0, [true, false, false], |r| r.bound.is_some()).is_none());
        // Off, and on again: over it goes.
        run.step(DT, false, [false, true]);
        assert!(until(&mut run, 2.0, [true, false, false], |r| r.bound == Some(0)).is_some());
    }

    #[test]
    fn it_comes_when_somebody_stands_at_the_other_landing() {
        let mut run = moored(12.0, 1);
        assert!(until(&mut run, 3.0, [false, true, false], |r| r.bound == Some(0)).is_some());
        assert!(until(&mut run, 40.0, [false, true, false], |r| r.bound.is_none()).is_some());
        assert_eq!(run.side(), 0);
        // Somebody on each side: it stays where it is, for the one beside it to step aboard.
        assert!(until(&mut run, 10.0, [false, true, true], |r| r.bound.is_some()).is_none());
    }

    /// No jolt anywhere on the way: whoever stands on it keeps their feet.
    #[test]
    fn it_takes_up_its_pace_and_comes_to_rest_gently() {
        let mut run = moored(20.0, 0);
        until(&mut run, 5.0, [true, false, false], |r| r.bound.is_some()).unwrap();
        let (mut last, mut top) = (run.speed, 0.0f64);
        while run.bound.is_some() {
            run.step(DT, true, [false; 2]);
            let jerk = (run.speed - last).abs();
            assert!(jerk < 0.08, "{last} to {} m/s at {} m", run.speed, run.at);
            last = run.speed;
            top = top.max(run.speed);
        }
        assert!(top > 1.7 && top <= PACE + 1e-9, "{top} m/s");
    }
}
