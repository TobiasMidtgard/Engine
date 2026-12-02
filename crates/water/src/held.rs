//! Water held in the air: a ball of it drawn up out of the shallows, carried, and let go.
//!
//! [`HeldWater`] on an entity is that much water at the entity's place. While it gathers, the
//! water comes out of the swash under it (the level there dips and the sea runs in); whoever
//! holds it moves the entity (a spell, a script: `water.ball_move`); let go, it falls, and
//! where it lands its whole volume is poured back with the speed it came down with
//! ([`crate::swash::Pour`]). The swash does the rest: the water spreads as a wave that
//! breaks, runs up the sand, meets other waves and carries what floats. Out over deep water
//! the landing is a splash on the open surface instead (`WaterDisturbance`).
//!
//! The ball is drawn by the water renderer ([`Ball`], with the falls' cards) as clear water:
//! it bends what is behind it, mirrors the sky and wobbles as it is moved.

use std::sync::Arc;

use engine_core::prelude::*;
use engine_world::WaterDisturbance;

use crate::state::SharedWater;
use crate::swash::Pour;

/// A ball's radius for its volume, meters.
pub fn radius_of(volume_m3: f32) -> f32 {
    (volume_m3.max(0.0) * 3.0 / (4.0 * std::f32::consts::PI)).cbrt()
}

/// How wide the water it is drawn from, and lands over, is for a ball of `radius`: the
/// Gaussian radius of the pour.
fn spread_of(radius: f32) -> f32 {
    (radius * 1.25).max(0.3)
}

/// What a held body of water is doing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HeldPhase {
    /// Being drawn up out of the water at `from` (world): to `full_m3` over `secs`.
    Gathering {
        from: DVec3,
        full_m3: f32,
        secs: f32,
    },
    /// Held where its entity is.
    Held,
    /// Let go: falling.
    Falling,
    /// Going into the water or onto the ground: `left_m3` still to pour, over `secs` more.
    Landing { left_m3: f32, secs: f32 },
}

/// Water held in the air at the entity's place (see the module).
#[derive(Component, Debug, Clone)]
pub struct HeldWater {
    /// Water in it, m³.
    pub volume_m3: f32,
    pub phase: HeldPhase,
    /// Its velocity, m/s: measured from how its entity is moved while held, its own once it
    /// falls.
    pub velocity: Vec3,
    /// Tells balls apart in how they wobble.
    pub seed: f32,
    /// How unsettled its surface is, 0 still .. 1 thrown about (from how it is moved).
    pub wobble: f32,
    last: Option<DVec3>,
}

impl HeldWater {
    /// `volume_m3` of water, held.
    pub fn new(volume_m3: f32) -> Self {
        Self {
            volume_m3,
            phase: HeldPhase::Held,
            velocity: Vec3::ZERO,
            seed: 0.0,
            wobble: 0.3,
            last: None,
        }
    }

    /// Drawn up out of the water at `from` over `secs`, to `volume_m3`.
    pub fn gathered(from: DVec3, volume_m3: f32, secs: f32) -> Self {
        Self {
            volume_m3: 0.0,
            phase: HeldPhase::Gathering {
                from,
                full_m3: volume_m3,
                secs: secs.max(0.05),
            },
            ..Self::new(0.0)
        }
    }

    pub fn with_seed(mut self, seed: f32) -> Self {
        self.seed = seed;
        self
    }

    /// Let it go, with `push` m/s added to how it was moving.
    pub fn drop_with(&mut self, push: Vec3) {
        if matches!(self.phase, HeldPhase::Held | HeldPhase::Gathering { .. }) {
            self.phase = HeldPhase::Falling;
            self.velocity += push;
        }
    }
}

/// Moves a held ball to `to` over `secs`, easing in and out (who holds it could as well set
/// its transform each step).
#[derive(Component, Debug, Clone, Copy)]
pub struct HeldMove {
    pub from: DVec3,
    pub to: DVec3,
    pub secs: f32,
    pub age: f32,
}

/// A ball of held water as the renderer draws it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ball {
    pub at: DVec3,
    pub radius: f32,
    pub velocity: Vec3,
    pub wobble: f32,
    pub seed: f32,
    /// Hidden below this height (world): the water or ground it is going into.
    pub floor: f64,
}

/// Spray thrown where held water lands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Burst {
    /// Where, on the water or the ground (world).
    pub at: DVec3,
    /// The velocity the water came down with.
    pub velocity: Vec3,
    /// How much landed, m³.
    pub volume_m3: f32,
}

/// What the held water hands the renderer: the balls to draw, and the spray to throw.
#[derive(Debug, Default)]
pub struct HeldLink {
    balls: parking_lot::Mutex<Arc<Vec<Ball>>>,
    bursts: parking_lot::Mutex<Vec<Burst>>,
}

impl HeldLink {
    pub fn set_balls(&self, balls: Vec<Ball>) {
        *self.balls.lock() = Arc::new(balls);
    }

    pub fn balls(&self) -> Arc<Vec<Ball>> {
        self.balls.lock().clone()
    }

    pub fn add_burst(&self, burst: Burst) {
        let mut b = self.bursts.lock();
        if b.len() < 16 {
            b.push(burst);
        }
    }

    pub fn take_bursts(&self) -> Vec<Burst> {
        std::mem::take(&mut *self.bursts.lock())
    }
}

/// Beads of the rope of water a gathering ball is drawn up on, most.
const ROPE_BEADS: usize = 9;
/// A falling ball lands when this much of its radius is under the surface.
const LAND_DEPTH: f32 = 0.5;
/// A ball coming down faster than this over the ground (m/s) starts to land as a front
/// across its way and not a round heap, and from this fast fully.
const THROWN_MS: (f32, f32) = (3.8, 5.0);
/// Half the width of that front, in the ball's radii.
const FRONT_RADII: f32 = 1.7;

/// `pour_m3` of a ball of radius `r` coming down at `at` with `velocity`, as the swash takes
/// it. Let fall, it lands as a round heap; hurled, it is flung out flat across its way as
/// it hits and lands as a front, which runs on as a wave.
fn landing(at: DVec3, velocity: Vec3, r: f32, pour_m3: f32) -> Pour {
    let flat = Vec2::new(velocity.x, velocity.z);
    let hurled = ((flat.length() - THROWN_MS.0) / (THROWN_MS.1 - THROWN_MS.0)).clamp(0.0, 1.0);
    let across = flat.perp().normalize_or_zero() * (r * FRONT_RADII * hurled);
    let spread = spread_of(r) * (1.0 - 0.3 * hurled);
    let mut pour = Pour::front(DVec2::new(at.x, at.z), spread, across, pour_m3);
    pour.vel = flat * 0.6;
    pour.foam = 0.3;
    pour
}

/// What a ball and the rope it is drawn up on look like `done` (0..1) of the way through its
/// gathering: the ball itself, then beads from the water's surface up to it, swaying.
fn rope(ball: &Ball, from: DVec3, done: f32, time: f32, out: &mut Vec<Ball>) {
    let span = (ball.at - from).as_vec3();
    let height = span.length();
    if height < 0.2 {
        return;
    }
    // Thick while the water is coming, thinning to a thread as the last of it leaves.
    let thick = (0.16 + 0.2 * ball.radius) * (1.0 - done * done).max(0.0).sqrt();
    if thick < 0.03 {
        return;
    }
    let side = Vec3::new(-span.z, 0.0, span.x).normalize_or(Vec3::X);
    for k in 0..ROPE_BEADS {
        let t = (k as f32 + 0.5) / ROPE_BEADS as f32;
        // Running up it: each bead climbs and is replaced from below.
        let t = (t + time * 0.9).fract();
        let sway = (t * 5.0 + time * 2.4 + ball.seed).sin() * 0.12 * (1.0 - t) * t * 4.0;
        let bulge = 1.0 + 0.35 * (t * 9.0 - time * 5.0 + ball.seed * 3.0).sin();
        out.push(Ball {
            at: from + (span * t + side * sway).as_dvec3(),
            // Wide at the foot where it leaves the sea, and where it meets the ball.
            radius: thick * bulge * (0.75 + 0.5 * (2.0 * t - 1.0).abs()),
            velocity: span / height * 2.0,
            wobble: 0.9,
            seed: ball.seed + k as f32 * 3.1,
            floor: from.y - 0.05,
        });
    }
}

/// Gather, carry, drop and land the held water, and tell the renderer what to draw.
pub fn held_water_system(
    mut commands: Commands,
    time: Res<Time>,
    shared: Res<SharedWater>,
    mut held: Query<(Entity, &Transform, &mut HeldWater, Option<&mut HeldMove>)>,
    mut pushes: MessageWriter<WaterDisturbance>,
    mut clock: Local<f32>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    *clock += dt;
    let state = shared.0.read();
    let link = state.held.clone();
    if held.is_empty() {
        if !link.balls().is_empty() {
            link.set_balls(Vec::new());
        }
        return;
    }
    let swash = state.ripples.swash_link.clone();
    // The water's surface, or the ground where there is none, under `p`.
    let floor_at = |p: DVec3| -> Option<f64> {
        let ground = crate::swash::beach_height(&state.beaches, p.x, p.z)
            .into_iter()
            .chain(state.bed_height(p))
            .reduce(f64::max);
        let high = DVec3::new(p.x, p.y.max(ground.unwrap_or(p.y)) + 50.0, p.z);
        state
            .sample(high)
            .map(|w| w.surface_height)
            .into_iter()
            .chain(ground)
            .reduce(f64::max)
    };
    let mut balls = Vec::new();
    for (entity, transform, mut h, mover) in &mut held {
        // Where it is goes back to its transform through a command, so this system holds no
        // write on `Transform` and runs beside the others that move things in the fixed step.
        let mut at = transform.translation;
        let mut gone = false;
        // Carried by its own mover, if it has one.
        if let Some(mut m) = mover {
            m.age += dt;
            let t = (m.age / m.secs.max(1e-3)).clamp(0.0, 1.0);
            let ease = t * t * (3.0 - 2.0 * t);
            if matches!(h.phase, HeldPhase::Held | HeldPhase::Gathering { .. }) {
                at = m.from.lerp(m.to, ease as f64);
            }
            if t >= 1.0 {
                commands.entity(entity).remove::<HeldMove>();
            }
        }
        let mut floor = f64::NEG_INFINITY;
        match h.phase {
            HeldPhase::Gathering {
                from,
                full_m3,
                secs,
            } => {
                let took = (full_m3 / secs * dt).min(full_m3 - h.volume_m3).max(0.0);
                h.volume_m3 += took;
                // Out of the swash under it, and a dip with foam round it on open water.
                let r = spread_of(radius_of(full_m3)) * 0.8;
                let xz = DVec2::new(from.x, from.z);
                let mut pour = Pour::of(xz, r, -took);
                // (A little froth where it leaves the surface: a ring of lace, not a white
                // disc under the ball.)
                pour.foam = 0.2;
                swash.add_pour(pour);
                pushes.write(WaterDisturbance {
                    position: from,
                    velocity: Vec3::new(0.0, 1.5, 0.0),
                    radius: r,
                    mass_kg: took * 1000.0,
                    source: Some(entity),
                });
                if h.volume_m3 >= full_m3 - 1e-6 {
                    h.phase = HeldPhase::Held;
                }
            }
            HeldPhase::Held => {}
            HeldPhase::Falling => {
                h.velocity.y -= 9.81 * dt;
                at += (h.velocity * dt).as_dvec3();
                let r = radius_of(h.volume_m3);
                match floor_at(at) {
                    Some(y) if at.y - (r * (1.0 - LAND_DEPTH)) as f64 <= y => {
                        let speed = h.velocity.length().max(1.0);
                        h.phase = HeldPhase::Landing {
                            left_m3: h.volume_m3,
                            secs: (2.0 * r / speed).clamp(0.1, 0.4),
                        };
                        let on = DVec3::new(at.x, y, at.z);
                        pushes.write(WaterDisturbance {
                            position: on,
                            velocity: h.velocity,
                            radius: r,
                            mass_kg: h.volume_m3 * 1000.0,
                            source: Some(entity),
                        });
                        link.add_burst(Burst {
                            at: on,
                            velocity: h.velocity,
                            volume_m3: h.volume_m3,
                        });
                    }
                    // Fallen out of the world.
                    None if at.y < -2000.0 => {
                        commands.entity(entity).despawn();
                        gone = true;
                    }
                    _ => {}
                }
            }
            HeldPhase::Landing { left_m3, secs } => {
                let pour_m3 = if secs <= dt {
                    left_m3
                } else {
                    left_m3 * dt / secs
                };
                let r = radius_of(h.volume_m3);
                swash.add_pour(landing(at, h.velocity, r, pour_m3));
                let left = left_m3 - pour_m3;
                if left <= 1e-6 {
                    commands.entity(entity).despawn();
                    continue;
                }
                h.phase = HeldPhase::Landing {
                    left_m3: left,
                    secs: secs - dt,
                };
                // Still coming down through the surface, what is left of it above.
                h.velocity.y -= 9.81 * dt;
                at += (h.velocity * dt).as_dvec3();
                floor = floor_at(at).unwrap_or(f64::NEG_INFINITY);
            }
        }
        if !gone && at != transform.translation {
            commands.entity(entity).insert(Transform {
                translation: at,
                ..*transform
            });
        }
        // How it was moved this step, and how that unsettles it.
        if !matches!(h.phase, HeldPhase::Falling | HeldPhase::Landing { .. }) {
            let v = h
                .last
                .map_or(Vec3::ZERO, |l| ((at - l) / dt as f64).as_vec3());
            let jolt = (v - h.velocity).length() / dt.max(1e-3);
            h.velocity = v;
            h.wobble = (h.wobble + jolt * 0.004).min(1.0);
        } else {
            h.wobble = (h.wobble + dt * 2.0).min(1.0);
        }
        h.wobble = 0.25 + (h.wobble - 0.25) * (-0.8 * dt).exp();
        h.last = Some(at);
        let ball = Ball {
            at,
            radius: radius_of(h.volume_m3),
            velocity: h.velocity,
            wobble: h.wobble,
            seed: h.seed,
            floor,
        };
        if let HeldPhase::Gathering {
            from,
            full_m3,
            secs: _,
        } = h.phase
        {
            let from = floor_at(from).map_or(from, |y| DVec3::new(from.x, y, from.z));
            rope(
                &ball,
                from,
                h.volume_m3 / full_m3.max(1e-6),
                *clock,
                &mut balls,
            );
        }
        if ball.radius > 0.02 {
            balls.push(ball);
        }
    }
    link.set_balls(balls);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ball_holds_its_volume() {
        for v in [0.1f32, 1.0, 4.2] {
            let r = radius_of(v);
            let back = 4.0 / 3.0 * std::f32::consts::PI * r * r * r;
            assert!((back - v).abs() < 1e-4 * v.max(1.0), "{v} m3 -> {r} m");
        }
        assert_eq!(radius_of(-1.0), 0.0);
    }

    #[test]
    fn a_ball_let_fall_lands_round_and_a_hurled_one_as_a_front_across_its_way() {
        let r = radius_of(14.0);
        let at = DVec3::new(3.0, 0.0, 5.0);
        let let_fall = landing(at, Vec3::new(1.0, -6.0, 2.0), r, 2.0);
        assert_eq!(let_fall.across, Vec2::ZERO);
        let hurled = landing(at, Vec3::new(0.0, -6.0, 5.5), r, 2.0);
        // Along z it flew: its front lies along x, wider than the ball, and it lands
        // going the way it flew.
        assert!(hurled.across.y.abs() < 1e-5 && hurled.across.x.abs() > 1.5 * r);
        assert!(hurled.vel.y > 3.0 && hurled.vel.x == 0.0);
        // Either way all of it lands: a front is shallower than a heap of the same water.
        assert!(hurled.depth_m < let_fall.depth_m && hurled.depth_m > 0.0);
        assert_eq!(hurled.pos, DVec2::new(3.0, 5.0));
    }

    #[test]
    fn a_rope_runs_from_the_sea_to_the_ball_and_thins_away() {
        let ball = Ball {
            at: DVec3::new(0.0, 3.0, 0.0),
            radius: 0.8,
            velocity: Vec3::ZERO,
            wobble: 0.3,
            seed: 1.0,
            floor: f64::NEG_INFINITY,
        };
        let mut beads = Vec::new();
        rope(&ball, DVec3::ZERO, 0.3, 1.7, &mut beads);
        assert_eq!(beads.len(), ROPE_BEADS);
        assert!(beads.iter().all(|b| b.at.y > 0.0 && b.at.y < 3.0));
        assert!(beads.iter().all(|b| b.radius > 0.05 && b.radius < 0.8));
        // The last of the water has left the sea: no rope.
        beads.clear();
        rope(&ball, DVec3::ZERO, 1.0, 1.7, &mut beads);
        assert!(beads.is_empty());
    }
}
