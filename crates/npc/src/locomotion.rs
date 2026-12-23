//! The fallback mover: turns `MoveIntent` into motion for NPCs and animals that no movement
//! module drives. Once a movement module has claimed `LocomotionBackend`, it leaves every body
//! with a `CharacterController` to that module (a game opts an NPC into the movement module's
//! wall-running and sliding by giving it that module's character components) and keeps
//! moving the rest. Switch it off entirely with `NpcSettings::builtin_locomotion`.
//!
//! It accelerates toward the wished velocity, dashes, follows the ground and walkable tops of crates and
//! platforms, slides along walls, swims in deep water, turns toward where it looks, writes
//! `LocomotionState` and `AnimationParams`, and sends a `GroundContact` per footstep so
//! terrain, grass and audio react to NPCs and animals the same way they react to the player,
//! with a `footstep_left` or `footstep_right` `AnimationEvent` (on the humanoid skeleton's
//! `foot_l` or `foot_r` for people), except for a body the animation module poses from intent
//! (`intent_body.rs`), whose feet it plants itself. Such a body also takes the strike's own
//! step (`AttackWindow::warp_delta`, once for each frame the animation module publishes) and
//! a blow's push (`Knockback`).
//!
//! Through shallow water it wades ([`wade_of`]): slower the deeper it is, carried a little by
//! the current, the depth in the animation's `wade`, and a `WaterDisturbance` with each step.

use engine_core::prelude::*;
use engine_world::animation::{AnimationEvent, AnimationParams, BodyRequest, SkeletonPose};
use engine_world::combat::{AttackWindow, BodyInjuries, Knockback};
use engine_world::locomotion::{LocomotionBackend, LocomotionMode, LocomotionState, MoveIntent};
use engine_world::physics::CharacterController;
use engine_world::{ContactKind, Ground, GroundContact, Water, WorldShift};

use crate::agent::{NpcClock, NpcCombat, NpcMotor, NpcSettings, NpcVitals};
use crate::skills::NpcSkills;
use crate::world_model::TacticalWorld;

/// What touches the ground when this body walks (footprints and footstep sounds).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FootKind {
    #[default]
    Foot,
    Paw,
    Hoof,
    /// No footsteps (birds in the air, floating things).
    None,
}

/// A walker never steps off a drop deeper than this (meters): it keeps to the edge.
pub const LEDGE_M: f64 = 1.2;
/// A swimmer floats its root this far under the surface for a 1.8 m body (the animation
/// module's `WATERLINE`: the shoulders at the surface), scaled by its height.
pub const SWIM_ROOT_BELOW_M: f64 = 0.9 + 0.12 * 1.8;

/// Footstep settings for the fallback mover.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Footfall {
    pub kind: FootKind,
    /// Body mass, kg (split over the feet on the ground).
    pub mass_kg: f32,
    /// Footprint size (width, length), meters.
    pub size: [f32; 2],
    /// Distance between footfalls at walking speed, meters.
    pub stride: f32,
}

impl Default for Footfall {
    fn default() -> Self {
        Self {
            kind: FootKind::Foot,
            mass_kg: 80.0,
            size: [0.11, 0.28],
            stride: 0.75,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Dash {
    from: DVec3,
    to: DVec3,
    t: f32,
    secs: f32,
}

/// The fallback mover's per-body state.
#[derive(Component, Debug, Clone, Default)]
pub struct MoverState {
    dash: Option<Dash>,
    vertical: f32,
    stride: f32,
    left: bool,
    /// Gait phase in radians (stand-in bodies swing their legs with it).
    pub phase: f32,
}

impl MoverState {
    /// Move a dash in progress into a new reference frame.
    pub(crate) fn shift(&mut self, s: &WorldShift) {
        if let Some(d) = &mut self.dash {
            d.from = s.point(d.from);
            d.to = s.point(d.to);
        }
    }
}

/// Bodies that move themselves (flying birds) and must be left alone by the fallback mover.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct SelfPropelled;

type MoverItem<'a> = (
    Entity,
    &'a MoveIntent,
    &'a NpcMotor,
    &'a mut Transform,
    &'a mut LocomotionState,
    &'a mut MoverState,
    Option<&'a mut AnimationParams>,
    Option<&'a NpcClock>,
    Option<&'a LocalTimeScale>,
    Option<&'a NpcCombat>,
    Option<&'a NpcVitals>,
    Option<&'a NpcSkills>,
    Option<&'a Footfall>,
    Has<CharacterController>,
    (
        Option<Ref<'a, AttackWindow>>,
        Option<&'a Knockback>,
        Option<&'a BodyInjuries>,
        Option<&'a crate::days::ResidentState>,
        Has<crate::rest::Resting>,
        Has<SkeletonPose>,
        Has<BodyRequest>,
        Option<&'a crate::intent_body::IntentBody>,
    ),
);

/// Who the fallback mover moves: not the self-propelled, and not resting bodies, except a
/// resident its day puts somewhere.
type MoverFilter = (
    Without<SelfPropelled>,
    Or<(
        Without<crate::rest::Resting>,
        With<crate::days::ResidentState>,
    )>,
);

/// What a step left behind: a footfall, or a wader's push through the water.
enum Left {
    Foot(GroundContact, AnimationEvent),
    Wade(engine_world::WaterDisturbance),
}

/// One thread's footsteps from [`fallback_move`], handed over when the thread is done.
struct Gathered<'a> {
    local: Vec<(Entity, Left)>,
    into: &'a std::sync::Mutex<Vec<(Entity, Left)>>,
}

/// Wading: water at the feet over the body's height (0 dry, about 0.5 at the waist), the
/// animation's `wade`. The legs push through slower the deeper it is (down to
/// [`WADE_SLOWEST`] of their pace), no faster than [`WADE_TOP_SPEED`] once past the knees,
/// and the current carries a wader along a little ([`WADE_CARRIED`] of it, at the waist).
pub const WADE_SLOWEST: f32 = 0.35;
pub const WADE_TOP_SPEED: f32 = 1.3;
pub const WADE_CARRIED: f32 = 0.5;

/// How deep a wader stands, over its height (0 out of the water or afloat).
pub fn wade_of(water: &Water, at: DVec3, height: f32) -> f32 {
    water.sample(at).map_or(0.0, |w| {
        let d = (w.surface_height - at.y) as f32;
        if d <= 0.05 {
            0.0
        } else {
            (d / height.max(0.5)).min(0.7)
        }
    })
}

impl Drop for Gathered<'_> {
    fn drop(&mut self) {
        if !self.local.is_empty() {
            let mut all = self.into.lock().unwrap_or_else(|e| e.into_inner());
            all.append(&mut self.local);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn fallback_move(
    settings: Res<NpcSettings>,
    backend: Option<Res<LocomotionBackend>>,
    time: Res<Time>,
    world: Res<TacticalWorld>,
    ground: Res<Ground>,
    water: Res<Water>,
    mut q: Query<MoverItem, MoverFilter>,
    mut contacts: MessageWriter<GroundContact>,
    mut events: MessageWriter<AnimationEvent>,
    ferries: Res<crate::ferry::Ferries>,
    boats: Res<crate::boats::Boats>,
    mut rafts: crate::ferry::Rafts,
    splashes: Option<ResMut<Messages<engine_world::WaterDisturbance>>>,
) {
    // The ferries' punts and the fishing boats, with those aboard held on them below.
    crate::ferry::place_rafts(&ferries, &boats, &mut rafts);
    if !settings.builtin_locomotion {
        return;
    }
    let backend = backend.is_some();
    // Each NPC moves on its own: side by side, with the footsteps they make written after in
    // entity order (the same messages in the same order whatever the threads did).
    let found = std::sync::Mutex::new(Vec::new());
    q.par_iter_mut().for_each_init(
        || Gathered {
            local: Vec::new(),
            into: &found,
        },
        |out,
         (
            e,
            intent,
            motor,
            mut t,
            mut state,
            mut mover,
            anim,
            clock,
            local,
            combat,
            vitals,
            skills,
            foot,
            controlled,
            (window, knockback, injuries, resident, resting, posed, requested, intent_body),
        )| {
            if backend && controlled {
                return;
            }
            // A resident placed, at its spot or on a ladder: its day says where it is.
            if let Some(h) = resident.and_then(|r| r.hold) {
                let was = t.translation;
                h.apply(&mut t);
                let dt = clock.map(|c| c.dt).unwrap_or_else(|| time.delta_for(local));
                // Through a doorway it walks (the animation sees the pace); else it stands.
                if h.walk && dt > 0.0 {
                    state.velocity = ((t.translation - was) / dt as f64).as_vec3();
                    state.mode = LocomotionMode::Walk;
                } else {
                    state.velocity = Vec3::ZERO;
                    state.mode = LocomotionMode::Idle;
                }
                mover.dash = None;
                return;
            }
            if resting {
                return;
            }
            let dt = clock.map(|c| c.dt).unwrap_or_else(|| time.delta_for(local));
            if dt <= 0.0 {
                return;
            }
            if vitals.is_some_and(|v| v.downed) {
                mover.dash = None;
                state.velocity = Vec3::ZERO;
                state.mode = LocomotionMode::Idle;
                state.blocking = false;
                state.attacking = false;
                return;
            }
            let pos = t.translation;
            let agility = skills.map(|s| s.agility).unwrap_or(1.0);
            // What its legs still carry (`wounds`): no dash on a leg it can't stand on.
            let legs = crate::wounds::Wounds::of(injuries, None, &crate::NpcWeapon::fists());
            // ---------------------------------------------------------------- dash
            if mover.dash.is_none()
                && !legs.lame()
                && let Some(to) = intent.dash_to
            {
                let to = DVec3::new(to.x, pos.y, to.z);
                mover.dash = Some(Dash {
                    from: pos,
                    to,
                    t: 0.0,
                    secs: motor.dash_secs.max(0.05),
                });
            }
            let mut new_pos;
            let dashing;
            if let Some(mut d) = mover.dash {
                d.t = (d.t + dt / d.secs).min(1.0);
                let ease = 1.0 - (1.0 - d.t).powi(2);
                new_pos = d.from.lerp(d.to, ease as f64);
                new_pos.y = pos.y;
                dashing = true;
                // At its end it may be off an edge (a leap into the water): it falls from
                // there rather than being caught by the careful walker's edge below.
                if d.t >= 1.0 {
                    mover.vertical = -0.01;
                }
                mover.dash = if d.t >= 1.0 { None } else { Some(d) };
            } else {
                dashing = false;
                let mut wish = intent.direction.clamp_length_max(1.0);
                wish.y = 0.0;
                let mut speed = motor.run_speed * agility;
                if intent.sprint && wish.length() > 0.5 && !legs.lame() && !legs.limping {
                    speed = motor.sprint_speed * agility;
                }
                speed = legs.top_speed(speed);
                if intent.crouch {
                    speed *= 0.45;
                }
                if intent.block || intent.attack.is_some() {
                    speed *= 0.5;
                }
                let swimming = water.submersion(pos + DVec3::Y * (motor.height as f64 * 0.6)) > 0.0;
                if swimming {
                    speed *= 0.35;
                }
                // Wading: slower by the depth, and no running once past the knees.
                let wade = if state.grounded && !swimming {
                    wade_of(&water, pos, motor.height)
                } else {
                    0.0
                };
                if wade > 0.0 {
                    speed *= (1.0 - 1.3 * wade).max(WADE_SLOWEST);
                    if wade > 0.25 {
                        speed = speed.min(WADE_TOP_SPEED);
                    }
                }
                let desired = wish * speed;
                let mut v = Vec3::new(state.velocity.x, 0.0, state.velocity.z);
                // The current's share (in the velocity it reports) taken out before steering.
                let current = if wade > 0.0 {
                    water.sample(pos).map_or(Vec3::ZERO, |w| {
                        Vec3::new(w.velocity.x, 0.0, w.velocity.z)
                            * (wade * 2.0).min(1.0)
                            * WADE_CARRIED
                    })
                } else {
                    Vec3::ZERO
                };
                if current != Vec3::ZERO {
                    v -= current;
                }
                let dv = desired - v;
                let max = motor.acceleration * agility * dt;
                v += dv.clamp_length_max(max);
                new_pos = pos + ((v + current) * dt).as_dvec3();
            }
            // The animation module's strike step (published once a frame: taken when it
            // changes) and a blow's push, on a body it poses from intent.
            let mut shove = Vec3::ZERO;
            if combat.is_some_and(|c| c.anim_strikes) {
                if let Some(w) = &window
                    && w.is_changed()
                {
                    shove += w.warp_delta;
                }
                if let Some(k) = knockback {
                    shove += k.velocity * dt;
                }
                shove.y = 0.0;
                if !shove.is_finite() {
                    shove = Vec3::ZERO;
                }
                new_pos += shove.as_dvec3();
            }
            // ---------------------------------------------------------------- collide and stand
            let wished = new_pos;
            new_pos =
                world.resolve_overlap(pos, new_pos, motor.radius, motor.height, motor.step_height);
            let mut surface = world.surface_height(new_pos, pos.y, motor.step_height, &ground);
            // Not off the edge into deep water, nor off a drop deeper than a ledge, by walking:
            // at a deck's, a bridge's or a quay's lip it slides along the edge (or stops), as a
            // careful walker does. (A blow or a dash may still put it over; one already
            // swimming swims.)
            if surface < pos.y - motor.step_height as f64
                && !dashing
                && shove == Vec3::ZERO
                && mover.vertical == 0.0
            {
                let deep = |p: DVec3, s: f64| {
                    water
                        .sample(DVec3::new(p.x, s, p.z))
                        .is_some_and(|w| w.surface_height - s > motor.height as f64 * 0.5)
                };
                let swimming = water.submersion(pos + DVec3::Y * (motor.height as f64 * 0.6)) > 0.0;
                let over = |p: DVec3, s: f64| deep(p, s) || pos.y - s > LEDGE_M;
                if !swimming && over(new_pos, surface) {
                    let floor = |p: DVec3| {
                        let s = world.surface_height(p, pos.y, motor.step_height, &ground);
                        (s >= pos.y - motor.step_height as f64 || !over(p, s)).then_some(s)
                    };
                    let along_x = DVec3::new(new_pos.x, pos.y, pos.z);
                    let along_z = DVec3::new(pos.x, pos.y, new_pos.z);
                    (new_pos, surface) = match (floor(along_x), floor(along_z)) {
                        (Some(s), _) if (new_pos.x - pos.x).abs() > 1e-6 => (along_x, s),
                        (_, Some(s)) if (new_pos.z - pos.z).abs() > 1e-6 => (along_z, s),
                        _ => (pos, pos.y),
                    };
                }
            }
            let mut grounded = true;
            // Down a stair or a ramp it stays on its feet: a drop no deeper than a step, taken
            // from the ground, snaps down (a character controller's step-down), not a fall.
            let stepping_down =
                mover.vertical == 0.0 && surface >= pos.y - motor.step_height as f64;
            if surface >= pos.y - 0.06 || stepping_down {
                new_pos.y = surface;
                mover.vertical = 0.0;
            } else {
                mover.vertical -= 9.81 * dt;
                new_pos.y = (pos.y + (mover.vertical * dt) as f64).max(surface);
                grounded = new_pos.y <= surface + 1e-3;
                if grounded {
                    mover.vertical = 0.0;
                }
            }
            // Float in deep water, the shoulders at the surface.
            let float = SWIM_ROOT_BELOW_M * motor.height as f64 / 1.8;
            if let Some(w) = water.sample(new_pos)
                && w.surface_height - new_pos.y > float
            {
                new_pos.y = w.surface_height - float;
                grounded = false;
                mover.vertical = 0.0;
            }
            // Its own way of moving carries on; the step and the push don't (they are the
            // animation module's, frame by frame).
            let mut moved = new_pos - pos - shove.as_dvec3();
            // Put out of an obstacle it stood in, it is no faster than its legs took it: a wall
            // turns its step, a push out (spawned inside a box) never becomes its speed.
            let legs = (wished - pos - shove.as_dvec3()).with_y(0.0).length();
            let flat_moved = moved.with_y(0.0);
            if flat_moved.length() > legs + 1e-6 {
                let capped = flat_moved.normalize_or_zero() * legs;
                moved = DVec3::new(capped.x, moved.y, capped.z);
            }
            let vel = (moved / dt as f64).as_vec3();
            t.translation = new_pos;
            // ---------------------------------------------------------------- turn
            let face = intent.look.or_else(|| {
                let flat = Vec3::new(vel.x, 0.0, vel.z);
                (flat.length() > 0.3).then(|| flat.normalize())
            });
            if let Some(f) = face {
                let f = Vec3::new(f.x, 0.0, f.z);
                if f.length_squared() > 1e-6 {
                    let target_yaw = (-f.x).atan2(-f.z);
                    let (yaw, _, _) = t.rotation.to_euler(EulerRot::YXZ);
                    let mut diff = target_yaw - yaw;
                    while diff > PI {
                        diff -= TAU;
                    }
                    while diff < -PI {
                        diff += TAU;
                    }
                    let step = motor.turn_rate * agility * dt * if dashing { 2.0 } else { 1.0 };
                    let new_yaw = yaw + diff.clamp(-step, step);
                    t.rotation = Quat::from_rotation_y(new_yaw);
                }
            }
            // ---------------------------------------------------------------- report
            let horiz = Vec3::new(vel.x, 0.0, vel.z).length();
            let now = clock.map(|c| c.now).unwrap_or(0.0);
            state.velocity = vel;
            state.grounded = grounded;
            state.blocking = intent.block;
            state.attacking = intent.attack.is_some();
            state.vulnerable = combat.is_some_and(|c| c.is_vulnerable(now));
            state.stamina = 1.0;
            state.mode = if dashing {
                LocomotionMode::Dash
            } else if !grounded && water.submersion(new_pos + DVec3::Y * 1.0) > 0.0 {
                LocomotionMode::Swim
            } else if !grounded {
                LocomotionMode::Air
            } else if intent.crouch {
                LocomotionMode::Crouch
            } else if horiz < 0.2 {
                LocomotionMode::Idle
            } else if horiz < motor.walk_speed * 1.4 {
                LocomotionMode::Walk
            } else if horiz < motor.run_speed * 1.1 {
                LocomotionMode::Run
            } else {
                LocomotionMode::Sprint
            };
            let facing = t.forward();
            let wade = if grounded {
                wade_of(&water, new_pos, motor.height)
            } else {
                0.0
            };
            if let Some(mut a) = anim {
                if a.get("wade") != wade {
                    a.set("wade", wade);
                }
                a.set("speed", horiz);
                a.set("crouch", if intent.crouch { 1.0 } else { 0.0 });
                let dir = if horiz > 0.1 {
                    let f = Vec3::new(facing.x, 0.0, facing.z).normalize_or_zero();
                    let v = Vec3::new(vel.x, 0.0, vel.z) / horiz;
                    f.cross(v).y.atan2(f.dot(v))
                } else {
                    0.0
                };
                a.set("direction", dir);
            }
            // ---------------------------------------------------------------- footsteps
            let foot = foot.copied().unwrap_or_default();
            let was = mover.phase;
            mover.phase = (mover.phase + horiz * dt / foot.stride.max(0.1) * PI) % TAU;
            // Each step through the water pushes it (whoever plants the feet).
            let stepped = (was < PI) != (mover.phase < PI);
            if wade > 0.0
                && stepped
                && horiz > 0.15
                && let Some(w) = water.sample(new_pos)
            {
                let right = Vec3::new(-facing.z, 0.0, facing.x).normalize_or_zero();
                let side = if mover.phase < PI { -0.12 } else { 0.12 };
                let at = new_pos + (right * side + vel.with_y(0.0) * 0.15).as_dvec3();
                out.local.push((
                    e,
                    Left::Wade(engine_world::WaterDisturbance {
                        position: DVec3::new(at.x, w.surface_height, at.z),
                        velocity: Vec3::new(vel.x, -0.4 - horiz * 0.2, vel.z),
                        radius: 0.18 + wade * 0.5,
                        mass_kg: foot.mass_kg * (0.15 + wade),
                        source: Some(e),
                    }),
                ));
            }
            // The animation module plants an intent body's feet, and a posed body's (a
            // `BodyRequest` answered with a `SkeletonPose`), and writes their contacts and
            // footsteps in step with the legs: none from the stride counter too.
            // (As `visuals::character::write_bodies` decides whose pose it is: a body this
            // crate asked for is the animation module's once it has armed it.)
            let ours_unanswered = intent_body.is_some_and(|b| b.asked) && window.is_none();
            let posed_elsewhere =
                (posed && requested && !ours_unanswered) || combat.is_some_and(|c| c.anim_strikes);
            if foot.kind == FootKind::None || !grounded || posed_elsewhere {
                return;
            }
            mover.stride += horiz * dt;
            let stride = foot.stride * (1.0 + horiz / 6.0);
            if mover.stride >= stride {
                mover.stride = 0.0;
                mover.left = !mover.left;
                let right = Vec3::new(-facing.z, 0.0, facing.x).normalize_or_zero();
                let side = if mover.left { -0.12 } else { 0.12 };
                let contact = GroundContact {
                    position: new_pos + (right * side).as_dvec3(),
                    normal: Vec3::Y,
                    size: foot.size,
                    yaw: (-facing.x).atan2(-facing.z),
                    load_kg: foot.mass_kg
                        * if horiz > motor.run_speed * 0.8 {
                            1.6
                        } else {
                            1.0
                        },
                    speed: horiz,
                    kind: match foot.kind {
                        FootKind::Foot | FootKind::None => ContactKind::Foot,
                        FootKind::Paw => ContactKind::Paw,
                        FootKind::Hoof => ContactKind::Hoof,
                    },
                    surface: None,
                    entity: Some(e),
                };
                // A person's foot is the humanoid skeleton's (see `visuals::character`).
                let (name, bone) = if mover.left {
                    ("footstep_left", "foot_l")
                } else {
                    ("footstep_right", "foot_r")
                };
                let event = AnimationEvent {
                    entity: e,
                    name: name.to_string(),
                    bone: (foot.kind == FootKind::Foot).then(|| bone.to_string()),
                };
                out.local.push((e, Left::Foot(contact, event)));
            }
        },
    );
    let mut steps = found.into_inner().unwrap_or_else(|e| e.into_inner());
    steps.sort_unstable_by_key(|s| s.0);
    let mut splashes = splashes;
    for (_, left) in steps {
        match left {
            Left::Foot(contact, event) => {
                contacts.write(contact);
                events.write(event);
            }
            Left::Wade(d) => {
                if let Some(m) = splashes.as_deref_mut() {
                    m.write(d);
                }
            }
        }
    }
}
