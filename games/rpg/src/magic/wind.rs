//! Magic's wind on the game's movers (magic round 29, engine-design/magic/round-29-plan.md).
//!
//! `engine_magic::wind` makes the air move, and moves what it can itself. A body with the
//! movement module's [`Mover`] is not magic's to move: it carries [`WindRider`], and this
//! module does what magic asks of it:
//!
//! * [`Lofted`]: a launch (a Wind leap). The body leaves the ground with that velocity.
//! * [`Windborne`]: while in the air it falls no faster than the wind lets it, rises with
//!   the air under it, and a windrider is carried along their look. A body standing in a
//!   rising column is taken off its feet.
//!
//! The movement module keeps whatever speed a body is given in the air (its air control was
//! written for dashes and grapples), so nothing here fights it: this system only writes
//! `Mover.velocity`, once a step.
//!
//! An NPC's body walks by the NPC module's own mover, which stands it on the ground under it
//! every step: a bandit a cyclone had taken stayed on the meadow and slid round in circles.
//! While magic carries such a body (the wind's [`Aloft`], a grip, a throw) it is handed over
//! ([`hand_over`]): marked as moving itself, which that mover leaves alone, and given back
//! when magic lets go.
//!
//! Held fast ([`hold_fast`], magic round 30): roots, pact chains, a stone grip and a cage of
//! ribs said that they hold a body (`Statuses::rooted`), and nothing kept it from walking
//! off: a magus the hero had entangled strolled out of the roots. Whoever is held loses its
//! wish to move before the movers read it, the hero and every NPC alike, and no wind takes
//! it up. Casting, striking and a Blink are still theirs.

use engine::core::math::Vec3;
use engine::core::prelude::*;
use engine::world::locomotion::{LocomotionMode, LocomotionState, MoveIntent};
use engine_magic::kinesis::{Gripped, Hurled};
use engine_magic::player::ScriptedInput;
use engine_magic::status::Afflictions;
use engine_magic::wind::{Aloft, Lofted, WindRider, Windborne};
use engine_movement::Mover;
use engine_movement::camera::PilotCamera;
use engine_movement::player::PlayerControlled;
use engine_npc::{NpcVitals, SelfPropelled};

/// A rising column takes a standing body off its feet once it rises this fast, m/s.
const TAKE_OFF: f32 = 1.5;
/// ...and the body leaves the ground at this speed, m/s. The movement module holds a body on
/// its feet with a little speed downward and counts it as leaving the ground only above
/// 1 m/s upward: a smaller push was swallowed, and the hero ran through a column on foot.
const KICK: f32 = 2.4;
/// The air under a body brings it to its own speed at this rate, m/s².
const LIFT_ACCEL: f32 = 42.0;
/// A windrider comes to the wind's pace along their look at this rate, m/s².
const DRIVE_ACCEL: f32 = 14.0;
/// A fall is caught to the wind's sink at this rate, m/s² (a canopy opening, not a wall).
const CATCH_ACCEL: f32 = 60.0;
/// Rising air holds what it lifts: a body going up a column, and not riding the wind along its
/// look, loses its run at this rate, m/s². It goes up, and not out of the far side.
const COLUMN_HOLD: f32 = 12.0;
/// ...and a windrider a column has caught (magic takes their drive away while it holds them)
/// is stopped sooner, m/s²: at a rider's pace the column is behind them in half a second.
const RIDER_HOLD: f32 = 30.0;

/// May magic's wind take this body up from what it is doing? Not off a wall, a ledge, a
/// rope or out of the water: those hold it.
fn free(m: &Mover) -> bool {
    matches!(
        m.mode,
        LocomotionMode::Idle
            | LocomotionMode::Walk
            | LocomotionMode::Run
            | LocomotionMode::Sprint
            | LocomotionMode::Crouch
            | LocomotionMode::Slide
            | LocomotionMode::Air
    )
}

/// A standing body's velocity as rising air takes it off its feet: whatever held it down is
/// gone, and it goes up at [`KICK`] at the least. Pure, for the tests.
pub fn kicked(v: Vec3, up: Vec3) -> Vec3 {
    let vv = v.dot(up);
    v + up * (KICK.max(vv) - vv)
}

fn take_off(m: &mut Mover) {
    if m.mode != LocomotionMode::Air {
        m.mode = LocomotionMode::Air;
        m.mode_secs = 0.0;
    }
    m.grounded = false;
}

/// Every body the movement module moves listens to magic's wind.
pub fn mark_riders(
    movers: Query<Entity, (With<Mover>, Without<WindRider>)>,
    mut commands: Commands,
) {
    for e in &movers {
        commands.entity(e).insert(WindRider);
    }
}

/// On an NPC's body this file took from the NPC module's mover while magic carries it.
#[derive(Component, Debug, Clone, Copy)]
pub struct HandedOver;

/// NPC bodies magic carries are taken from their own mover, and given back when it lets go
/// (`FixedUpdate`). A body that moves itself anyway (a bird) is never touched.
#[allow(clippy::type_complexity)]
pub fn hand_over(
    taken: Query<
        Entity,
        (
            Or<(With<Aloft>, With<Gripped>, With<Hurled>)>,
            With<NpcVitals>,
            Without<HandedOver>,
            Without<SelfPropelled>,
        ),
    >,
    mut held: Query<
        (
            Entity,
            Option<&mut LocomotionState>,
            Has<Aloft>,
            Has<Gripped>,
            Has<Hurled>,
        ),
        With<HandedOver>,
    >,
    mut commands: Commands,
) {
    for e in &taken {
        commands.entity(e).try_insert((SelfPropelled, HandedOver));
    }
    for (e, state, aloft, gripped, hurled) in &mut held {
        if aloft || gripped || hurled {
            // What its animation is told: in the air, and not walking.
            if let Some(mut s) = state {
                s.velocity = Vec3::ZERO;
                s.mode = LocomotionMode::Air;
                s.grounded = false;
            }
        } else {
            commands
                .entity(e)
                .try_remove::<(SelfPropelled, HandedOver)>();
        }
    }
}

/// What a mover's velocity becomes in magic's air this step. `look`: the level way the body
/// is carried (a windrider's look). Pure, for the tests.
pub fn borne_velocity(v: Vec3, up: Vec3, look: Vec3, b: &Windborne, dt: f32) -> Vec3 {
    let mut vv = v.dot(up);
    let mut vh = v - up * vv;
    // Rising air carries the body up to its own speed.
    if b.lift_m_s > 0.0 && vv < b.lift_m_s {
        vv = (vv + LIFT_ACCEL * dt).min(b.lift_m_s);
    }
    // Held air: the fall is caught down to the wind's sink.
    if b.sink_m_s.is_finite() && vv < -b.sink_m_s {
        vv = (vv + CATCH_ACCEL * dt).min(-b.sink_m_s);
    }
    // A rider is carried along their look.
    if b.drive_m_s > 0.0 {
        let want = (look - up * look.dot(up)).normalize_or_zero() * b.drive_m_s;
        vh += (want - vh).clamp_length_max(DRIVE_ACCEL * dt);
    } else if b.lift_m_s > 0.0 {
        let hold = if b.ride_s > 0.0 {
            RIDER_HOLD
        } else {
            COLUMN_HOLD
        };
        vh -= vh.clamp_length_max(hold * dt);
    }
    vh + up * vv
}

/// Launches and the wind under the game's movers (`FixedUpdate`).
#[allow(clippy::type_complexity)]
pub fn ride_the_wind(
    time: Res<Time>,
    mut lofted: MessageReader<Lofted>,
    mut movers: Query<(
        Entity,
        &mut Mover,
        Option<&Windborne>,
        Has<ScriptedInput>,
        Has<PlayerControlled>,
    )>,
    held: Query<&Afflictions>,
    views: Query<&PilotCamera>,
) {
    let dt = time.delta_secs();
    for l in lofted.read() {
        let Ok((_, mut m, ..)) = movers.get_mut(l.who) else {
            continue;
        };
        // (What holds it holds it against a throw and its own leap too.)
        if !free(&m) || held.get(l.who).is_ok_and(Afflictions::held_fast) {
            continue;
        }
        // A leap replaces a fall: what the body was falling at is not taken off the launch.
        let up = m.up;
        let vv = m.velocity.dot(up);
        if vv < 0.0 {
            m.velocity -= up * vv;
        }
        m.velocity += l.velocity;
        take_off(&mut m);
    }
    if dt <= 0.0 {
        return;
    }
    for (e, mut m, borne, scripted, player) in &mut movers {
        let Some(b) = borne else { continue };
        if !free(&m) {
            continue;
        }
        if m.grounded || m.mode != LocomotionMode::Air {
            // On its feet: only a rising column moves it.
            if b.lift_m_s >= TAKE_OFF {
                m.velocity = kicked(m.velocity, m.up);
                take_off(&mut m);
            }
            continue;
        }
        // The look: the player's camera, unless a film drives the body (then its facing).
        let look = views
            .iter()
            .find(|c| c.target.map_or(player, |t| t == e))
            .filter(|_| !scripted)
            .map(|c| Vec3::new(-c.yaw.sin(), 0.0, -c.yaw.cos()))
            .unwrap_or(m.facing);
        let (v, up) = (m.velocity, m.up);
        m.velocity = borne_velocity(v, up, look, b, dt);
    }
}

/// Whoever is held fast does not walk off (`FixedUpdate`, before the movers act): its wish
/// to move, run, jump or dash is taken away for the step, and a mover on the ground loses
/// the run it had.
pub fn hold_fast(mut bodies: Query<(&Afflictions, &mut MoveIntent, Option<&mut Mover>)>) {
    for (a, mut intent, mover) in &mut bodies {
        if !a.held_fast() {
            continue;
        }
        if intent.direction != Vec3::ZERO
            || intent.jump
            || intent.sprint
            || intent.dash_to.is_some()
        {
            intent.direction = Vec3::ZERO;
            intent.jump = false;
            intent.sprint = false;
            intent.dash_to = None;
        }
        if let Some(mut m) = mover
            && m.grounded
            && free(&m)
        {
            let up = m.up;
            let rise = m.velocity.dot(up);
            if (m.velocity - up * rise).length_squared() > 1.0e-4 {
                m.velocity = up * rise;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn riding() -> Windborne {
        Windborne {
            sink_m_s: 1.4,
            drive_m_s: 9.5,
            ride_s: 10.0,
            left_s: 10.0,
            ..Default::default()
        }
    }

    #[test]
    fn the_particle_module_takes_winds_looks() {
        let looks = engine_magic::wind_art::wind_looks();
        let text = serde_json::Value::Array(looks.clone()).to_string();
        let parsed = engine_vfx::library::parse_effects(&text).unwrap();
        assert_eq!(parsed.len(), looks.len());
        // A fire whirl's fire is whole fires standing on its axis, never thinned out.
        let whirl = parsed
            .iter()
            .find(|e| e.name == "spell.whirl_fire.field")
            .unwrap();
        let fires: Vec<_> = whirl
            .emitters
            .iter()
            .filter(|e| e.sprite == engine_vfx::Sprite::Blaze)
            .collect();
        assert_eq!(fires.len(), 2);
        assert!(fires.iter().all(|e| e.steady && e.local_space));
        // A wall's air is driven up by the world, whichever way its piece lies.
        let wall = parsed
            .iter()
            .find(|e| e.name == "spell.windwall.wall")
            .unwrap();
        assert!(wall.emitters.iter().all(|e| e.acceleration[1] > 0.0));
    }

    #[test]
    fn whoever_is_held_fast_loses_its_wish_to_walk_off() {
        use engine::core::math::DVec3;
        let mut app = App::new();
        app.add_systems(Update, hold_fast);
        let wish = MoveIntent {
            direction: Vec3::X,
            jump: true,
            sprint: true,
            dash_to: Some(DVec3::X),
            ..Default::default()
        };
        let with = |app: &mut App, set: fn(&mut Afflictions)| {
            let mut a = Afflictions::default();
            set(&mut a);
            app.world.spawn((a, wish)).id()
        };
        let rooted = with(&mut app, |a| a.tangled = 2.0);
        let caged = with(&mut app, |a| a.caged = 3.0);
        // A body magic carries is magic's to move, and its wish is left alone; so is a free one.
        let carried = with(&mut app, |a| a.rooted = engine_magic::status::CARRIED_SECS);
        let free = with(&mut app, |_| ());
        app.update();
        for e in [rooted, caged] {
            let i = app.world.get::<MoveIntent>(e).unwrap();
            assert_eq!(i.direction, Vec3::ZERO);
            assert!(!i.jump && !i.sprint && i.dash_to.is_none());
        }
        for e in [carried, free] {
            let i = app.world.get::<MoveIntent>(e).unwrap();
            assert_eq!(i.direction, Vec3::X);
            assert!(i.jump && i.dash_to.is_some());
        }
    }

    #[test]
    fn a_body_held_to_the_ground_still_leaves_it() {
        // On its feet the mover keeps half a metre a second downward; it counts a body as
        // leaving the ground only above one metre a second upward.
        let v = kicked(Vec3::new(4.0, -0.5, -3.0), Vec3::Y);
        assert!(v.y > 2.0, "{v}");
        assert_eq!((v.x, v.z), (4.0, -3.0), "its run is kept");
        // A body already going up faster is not slowed.
        assert_eq!(kicked(Vec3::new(0.0, 6.0, 0.0), Vec3::Y).y, 6.0);
    }

    #[test]
    fn a_column_holds_what_it_lifts() {
        // Run into a column at 5 m/s: half a second later the run is gone and the body
        // goes up at the air's speed.
        let column = Windborne {
            lift_m_s: 6.0,
            left_s: 8.0,
            ..Default::default()
        };
        let mut v = Vec3::new(5.0, 2.4, 0.0);
        for _ in 0..30 {
            v = borne_velocity(v, Vec3::Y, Vec3::X, &column, 1.0 / 60.0);
            v.y -= 25.0 / 60.0;
        }
        assert!(v.x.abs() < 0.01, "{v}");
        assert!(v.y > 5.0, "{v}");
        // A rider over a fire (the world's rising air) keeps their way and climbs.
        let rider = Windborne {
            lift_m_s: 3.0,
            ..riding()
        };
        let mut v = Vec3::new(9.5, 0.0, 0.0);
        for _ in 0..30 {
            v = borne_velocity(v, Vec3::Y, Vec3::X, &rider, 1.0 / 60.0);
        }
        assert!(v.x > 9.0 && v.y > 2.9, "{v}");
        // One a column has caught (their drive is taken) is stopped within two metres.
        let caught = Windborne {
            lift_m_s: 6.0,
            drive_m_s: 0.0,
            ..riding()
        };
        let (mut v, mut gone) = (Vec3::new(9.5, 0.0, 0.0), 0.0);
        for _ in 0..30 {
            v = borne_velocity(v, Vec3::Y, Vec3::X, &caught, 1.0 / 60.0);
            gone += v.x / 60.0;
        }
        assert!(v.x.abs() < 0.01 && gone < 2.0, "{v} after {gone} m");
    }

    #[test]
    fn a_windrider_falls_no_faster_than_the_wind_lets_them() {
        let mut v = Vec3::new(0.0, -12.0, -3.0);
        for _ in 0..60 {
            v = borne_velocity(v, Vec3::Y, Vec3::NEG_Z, &riding(), 1.0 / 60.0);
            // (The mover's own gravity, as it would add it.)
            v.y -= 25.0 / 60.0;
        }
        assert!(v.y > -2.0, "{v}");
        assert!(v.z < -9.0, "carried along the look: {v}");
    }

    #[test]
    fn rising_air_lifts_and_a_leap_alone_is_only_a_soft_fall() {
        let column = Windborne {
            lift_m_s: 7.0,
            ..riding()
        };
        let mut v = Vec3::ZERO;
        for _ in 0..30 {
            v = borne_velocity(v, Vec3::Y, Vec3::NEG_Z, &column, 1.0 / 60.0);
            v.y -= 25.0 / 60.0;
        }
        assert!(v.y > 6.0, "{v}");
        // After a leap with no windride the fall is the body's own.
        let leapt = Windborne::default();
        let v = borne_velocity(
            Vec3::new(0.0, -15.0, 0.0),
            Vec3::Y,
            Vec3::NEG_Z,
            &leapt,
            0.1,
        );
        assert_eq!(v, Vec3::new(0.0, -15.0, 0.0));
    }
}
