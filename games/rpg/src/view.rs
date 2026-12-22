//! How the player sees the world: over the shoulder at a boom the mouse wheel draws in and
//! out, or through the hero's own eyes.
//!
//! - The wheel steps the boom between [`BOOM_MIN`] and [`BOOM_MAX`]; one more step in from the
//!   nearest goes into first person, a step out of first person comes back to the nearest boom.
//! - V turns first person on and off.
//! - First person is the animation module's ([`engine_anim::first_person::FirstPersonView`]
//!   on the camera, naming the hero): the camera at the eyes, the look spread down the spine,
//!   the head shrunk away so it doesn't fill the view. Here the boom and shoulder go to
//!   nothing and the hero's body turns with the view, as the mover would.
//! - Not while a menu is open (the map and the pack read the wheel themselves), nor while the
//!   hero is down or on the road.

use engine::prelude::*;
use engine_anim::first_person::FirstPersonView;
use engine_movement::camera::PilotCamera;

use crate::flow::hero;

/// The nearest the boom comes before the view goes into the eyes, m.
pub const BOOM_MIN: f32 = 1.3;
/// The furthest out the boom goes, m.
pub const BOOM_MAX: f32 = 7.0;
/// One wheel notch in multiplies the boom by this (out divides by it).
pub const NOTCH: f32 = 0.84;
/// The shoulder offset over the shoulder, m (as the movement module's camera has it).
pub const SHOULDER: f32 = 0.5;
/// How quickly the boom eases to the wheel's, 1/s.
const EASE: f32 = 9.0;

/// How the player sees now.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct View {
    /// Through the hero's eyes.
    pub first: bool,
    /// The boom the wheel asks for, m (kept while in first person, for coming out).
    pub boom: f32,
    /// The boom being eased to it, `None` once there (the camera is left alone then, so
    /// whatever else sets the boom, a tour or a scene, keeps it).
    easing: Option<f32>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            first: false,
            boom: PilotCamera::default().distance,
            easing: None,
        }
    }
}

/// The wheel and V (`Update`, before the camera turns).
pub fn controls(world: &mut World) {
    if *world.resource::<crate::Phase>() != crate::Phase::Play
        || crate::flow::menu_open(world)
        || crate::down::hero_down(world)
        || crate::travel::on_the_road(world)
    {
        return;
    }
    let toggle = world
        .get_resource::<ButtonInput<KeyCode>>()
        .is_some_and(|k| k.just_pressed(KeyCode::V));
    let wheel = world
        .get_resource::<engine::input::ActionState>()
        .map_or(0.0, |a| a.value("zoom"));
    let view = *world.resource::<View>();
    if toggle {
        set_first(world, !view.first);
        return;
    }
    // Aiming a bow, the wheel picks the arrow instead (`archery`).
    if wheel.abs() < 0.01 || crate::archery::takes_wheel(world) {
        return;
    }
    // Wheel up (positive) draws in.
    let notches = wheel.signum() * wheel.abs().max(1.0).round();
    if view.first {
        if notches < 0.0 {
            set_first(world, false);
            let mut v = world.resource_mut::<View>();
            v.boom = BOOM_MIN;
            v.easing = Some(BOOM_MIN);
        }
        return;
    }
    let boom = view.boom * NOTCH.powf(notches);
    if boom < BOOM_MIN * 0.97 {
        if view.boom <= BOOM_MIN * 1.01 {
            set_first(world, true);
        } else {
            let mut v = world.resource_mut::<View>();
            v.boom = BOOM_MIN;
            v.easing = Some(BOOM_MIN);
        }
        return;
    }
    let mut v = world.resource_mut::<View>();
    v.boom = boom.min(BOOM_MAX);
    v.easing = Some(v.boom);
}

/// Into the hero's eyes or out again to the boom.
pub fn set_first(world: &mut World, on: bool) {
    let Some(h) = hero(world) else { return };
    let boom = {
        let mut v = world.resource_mut::<View>();
        v.first = on;
        v.easing = None;
        v.boom
    };
    let cams: Vec<Entity> = {
        let mut q = world.query_filtered::<Entity, With<PilotCamera>>();
        q.iter(world).collect()
    };
    for c in cams {
        if on {
            match world.get_mut::<FirstPersonView>(c) {
                Some(mut fp) => {
                    fp.body = h;
                    fp.on = true;
                }
                None => {
                    world.entity_mut(c).insert(FirstPersonView::new(h));
                }
            }
        } else if let Some(mut fp) = world.get_mut::<FirstPersonView>(c) {
            fp.on = false;
        }
        if let Some(mut p) = world.get_mut::<PilotCamera>(c) {
            if on {
                p.distance = 0.0;
                p.shoulder = 0.0;
            } else {
                p.distance = boom;
                p.shoulder = SHOULDER;
            }
        }
    }
}

/// The boom eased out (or in) to `boom` m, as the wheel would (getting up on a horse, and down).
pub fn ease_to(world: &mut World, boom: f32) {
    let boom = boom.clamp(BOOM_MIN, BOOM_MAX);
    let mut v = world.resource_mut::<View>();
    if v.first {
        return;
    }
    v.boom = boom;
    v.easing = Some(boom);
}

/// Back over the shoulder if the view was in the eyes (a scene, a tour step, a load).
pub fn third_person(world: &mut World) {
    if world.get_resource::<View>().is_some_and(|v| v.first) {
        set_first(world, false);
    }
}

/// The boom eased to the wheel's; in first person the body turned with the view (`Update`).
pub fn follow(world: &mut World) {
    let dt = world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.delta_secs().max(0.0));
    let view = *world.resource::<View>();
    if let Some(want) = view.easing {
        let mut q = world.query::<&mut PilotCamera>();
        let mut there = true;
        for mut p in q.iter_mut(world) {
            let k = 1.0 - (-EASE * dt).exp();
            p.distance += (want - p.distance) * k;
            if (p.distance - want).abs() > 0.01 {
                there = false;
            } else {
                p.distance = want;
            }
        }
        if there {
            world.resource_mut::<View>().easing = None;
        }
    }
    if !view.first {
        return;
    }
    let Some(h) = hero(world) else { return };
    let yaw = {
        let mut q = world.query::<&PilotCamera>();
        q.iter(world).next().map(|p| p.yaw)
    };
    let Some(yaw) = yaw else { return };
    // The way the camera looks, flat, as the hero's facing (beyond what the spine can turn).
    let ahead = Vec3::new(-yaw.sin(), 0.0, -yaw.cos());
    crate::flow::face(world, h, ahead);
}

pub fn register(app: &mut App) {
    app.init_resource::<View>();
    app.add_systems(Update, (controls, follow).chain().before(UpdateSet::Camera));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheel_steps_the_boom_and_one_step_past_the_nearest_goes_into_the_eyes() {
        let v = View::default();
        assert!(v.boom > BOOM_MIN && v.boom < BOOM_MAX);
        // Steps in from the default reach the nearest boom in a few notches, never below it.
        let mut boom = v.boom;
        let mut steps = 0;
        while boom * NOTCH >= BOOM_MIN * 0.97 {
            boom *= NOTCH;
            steps += 1;
        }
        assert!((3..=8).contains(&steps), "{steps} notches in");
        // Out from the nearest to the furthest in a handful.
        let mut out = BOOM_MIN;
        let mut n = 0;
        while out < BOOM_MAX {
            out /= NOTCH;
            n += 1;
        }
        assert!((5..=14).contains(&n), "{n} notches out");
    }
}
