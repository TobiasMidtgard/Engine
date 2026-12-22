//! The last blow (round 20; wiki play/combat.md, Attacking and defending: "Finishers and kill
//! cams: ... the last blow of a fight can play out in slow motion").
//!
//! When the hero's blow, arrow or ball kills the last foe still fighting them, the world drops
//! into slow motion for a breath ([`SLOW`] for [`HOLD_S`] real seconds) and the view swings out
//! to the side of the blow, square to the line between the hero and the one who fell, a little
//! nearer for a blow in reach and drawn in over the shoulder for a shot from afar; then it eases
//! back to where the player had it. Not in first person, not while another foe still fights,
//! not for a beast that was only grazing, and not twice within [`AGAIN_S`].
//!
//! Story event `last_blow` (actor the hero, target who fell, item how).

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::{DamageKind, Died, StoryEvent};
use engine_movement::camera::PilotCamera;
use engine_npc::{AlertLevel, Animal, AnimalMind, AnimalState, NpcBrain, Species};

use crate::flow::hero;

/// How slow the world runs through the last blow (a share of real time).
pub const SLOW: f32 = 0.2;
/// How long it holds, real seconds, before easing back.
pub const HOLD_S: f32 = 1.1;
/// The view swings out over this long, and back over this long, real s.
const SWING_S: f32 = 0.25;
const BACK_S: f32 = 0.6;
/// No other foe fighting within this of the hero, m, makes it the last blow.
const FIGHT_M: f64 = 35.0;
/// A blow from nearer than this is seen from the side; further, a shot seen over the shoulder.
const NEAR_M: f64 = 6.0;
/// Not again within this, real s.
const AGAIN_S: f64 = 8.0;
/// The side view stands this far round from the line of the blow, rad (short of square, so
/// both the hero and the one who fell stay in the frame).
const SIDE_RAD: f32 = 1.15;

/// The kill cam: on or off (tours turn it off but for their own shots), and the swing under
/// way.
#[derive(Resource, Debug, Clone)]
pub struct KillCam {
    pub enabled: bool,
    /// The last time it played (real s).
    last: Option<f64>,
    /// Under way: real seconds since it began, the view to swing to, the view it came from.
    playing: Option<Swing>,
}

impl Default for KillCam {
    fn default() -> Self {
        Self {
            enabled: true,
            last: None,
            playing: None,
        }
    }
}

impl KillCam {
    /// Off (a tour turns it on only for its own shot of it).
    pub fn off() -> Self {
        Self {
            enabled: false,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Swing {
    t: f32,
    to: View,
    from: View,
}

/// A view of the pilot camera: yaw, pitch, boom.
#[derive(Debug, Clone, Copy, PartialEq)]
struct View {
    yaw: f32,
    pitch: f32,
    distance: f32,
}

impl View {
    fn lerp(self, o: View, k: f32) -> View {
        let d = wrap(o.yaw - self.yaw);
        View {
            yaw: self.yaw + d * k,
            pitch: self.pitch + (o.pitch - self.pitch) * k,
            distance: self.distance + (o.distance - self.distance) * k,
        }
    }
}

fn wrap(a: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    (a + std::f32::consts::PI).rem_euclid(tau) - std::f32::consts::PI
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Whether `e` still fights the hero `h` (or someone at their side): a person in a fight with
/// them, a beast stalking, chasing or charging them.
fn fights(world: &World, e: Entity, h: Entity) -> bool {
    if crate::bodies::body(world, e).is_some() {
        return false;
    }
    if let Some(b) = world.get::<NpcBrain>(e)
        && b.alert == AlertLevel::Combat
        && b.target == Some(h)
    {
        return true;
    }
    world.get::<AnimalMind>(e).is_some_and(|m| {
        m.prey == Some(h)
            && matches!(
                m.state,
                AnimalState::Stalk | AnimalState::Chase | AnimalState::Charge
            )
    })
}

/// Whether `fallen` was a fight worth the last blow: a beast that fights (a wolf, a boar, a
/// bear), or a person who was on guard or fighting (not a sleeper, not a passer-by).
fn was_a_fight(world: &World, fallen: Entity) -> bool {
    if let Some(a) = world.get::<Animal>(fallen) {
        return matches!(a.species, Species::Wolf | Species::Boar | Species::Bear);
    }
    world
        .get::<NpcBrain>(fallen)
        .is_some_and(|b| b.alert != AlertLevel::Relaxed)
}

/// Whether anyone still fights `h` within [`FIGHT_M`], `fallen` aside.
pub fn still_fought(world: &mut World, h: Entity, fallen: Entity) -> bool {
    let Some(at) = world.get::<Transform>(h).map(|t| t.translation) else {
        return false;
    };
    let near: Vec<Entity> = world
        .query::<(Entity, &GlobalTransform)>()
        .iter(world)
        .filter(|(e, g)| *e != fallen && *e != h && g.translation().distance(at) < FIGHT_M)
        .map(|(e, _)| e)
        .collect();
    near.into_iter().any(|e| fights(world, e, h))
}

/// The view square to the blow: from the side of the line from the hero to `fallen` (the side
/// the camera is already nearer), a little down on it; over the shoulder for a shot from afar.
fn view_for(cam: &PilotCamera, hero_at: DVec3, fallen_at: DVec3) -> View {
    let d = (fallen_at - hero_at).with_y(0.0);
    let far = d.length();
    let line = d.normalize_or(DVec3::NEG_Z);
    // The pilot camera's yaw looks along -Z turned by yaw about up.
    let line_yaw = (-line.x).atan2(-line.z) as f32;
    if far > NEAR_M {
        return View {
            yaw: line_yaw,
            pitch: -0.08,
            distance: (cam.distance * 0.7).max(1.6),
        };
    }
    let left = wrap(line_yaw + SIDE_RAD);
    let right = wrap(line_yaw - SIDE_RAD);
    let yaw = if wrap(left - cam.yaw).abs() <= wrap(right - cam.yaw).abs() {
        left
    } else {
        right
    };
    View {
        yaw,
        pitch: -0.18,
        distance: (cam.distance * 1.15).clamp(3.0, 4.4),
    }
}

/// Watches deaths at the hero's hand; plays the last blow (`Update`).
fn last_blow(world: &mut World, mut seen: Local<MessageCursor<Died>>) {
    let deaths: Vec<Died> = match world.get_resource::<Messages<Died>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    let now = world.resource::<Time>().real_elapsed_secs_f64();
    let dt = world.resource::<Time>().real_delta_secs();
    let mut cam = world.resource::<KillCam>().clone();
    if cam.enabled
        && cam.playing.is_none()
        && cam.last.is_none_or(|t| now - t > AGAIN_S)
        && !world
            .get_resource::<crate::view::View>()
            .is_some_and(|v| v.first)
        && let Some(d) = deaths
            .iter()
            .find(|d| d.killer == Some(h) && was_a_fight(world, d.entity))
        && !still_fought(world, h, d.entity)
    {
        let hero_at = world.get::<Transform>(h).map_or(d.point, |t| t.translation);
        let fallen_at = world
            .get::<GlobalTransform>(d.entity)
            .map_or(d.point, |g| g.translation());
        let mut q = world.query::<&PilotCamera>();
        if let Some(c) = q.iter(world).next().cloned() {
            let from = View {
                yaw: c.yaw,
                pitch: c.pitch,
                distance: c.distance,
            };
            cam.playing = Some(Swing {
                t: 0.0,
                to: view_for(&c, hero_at, fallen_at),
                from,
            });
            cam.last = Some(now);
            if let Some(mut slow) = world.get_resource_mut::<TimeDilation>() {
                slow.pulse("last_blow", SLOW, HOLD_S);
            }
            let how = match d.cause {
                DamageKind::Pierce => "pierce",
                DamageKind::Fire => "fire",
                DamageKind::Blunt => "crush",
                DamageKind::Ballistic => "shot",
                _ => "cut",
            };
            world.write_message(StoryEvent {
                kind: "last_blow".into(),
                actor: Some(h),
                target: Some(d.entity),
                item: how.into(),
                amount: hero_at.distance(fallen_at),
                ..Default::default()
            });
        }
    }
    if let Some(mut s) = cam.playing {
        s.t += dt;
        let total = SWING_S + HOLD_S + BACK_S;
        let v = if s.t < SWING_S {
            s.from.lerp(s.to, smooth(s.t / SWING_S))
        } else if s.t < SWING_S + HOLD_S {
            s.to
        } else {
            s.to.lerp(s.from, smooth((s.t - SWING_S - HOLD_S) / BACK_S))
        };
        let mut q = world.query::<&mut PilotCamera>();
        for mut c in q.iter_mut(world) {
            c.yaw = v.yaw;
            c.pitch = v.pitch.clamp(c.min_pitch, c.max_pitch);
            c.distance = v.distance;
        }
        cam.playing = (s.t < total).then_some(s);
    }
    *world.resource_mut::<KillCam>() = cam;
}

pub fn register(app: &mut App) {
    app.init_resource::<KillCam>()
        .add_message::<Died>()
        .add_systems(Update, last_blow);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cam(yaw: f32) -> PilotCamera {
        let mut c = PilotCamera::default();
        c.yaw = yaw;
        c.distance = 3.0;
        c
    }

    #[test]
    fn a_blow_in_reach_is_seen_from_the_nearer_side_and_a_far_shot_over_the_shoulder() {
        let hero = DVec3::ZERO;
        // A foe straight ahead (-Z), the camera behind: the side view is most of a quarter
        // turn off.
        let v = view_for(&cam(0.0), hero, DVec3::new(0.0, 0.0, -2.0));
        assert!((v.yaw.abs() - SIDE_RAD).abs() < 1e-3, "{v:?}");
        assert!(v.pitch < 0.0);
        // The camera already a little to the right: it swings to the right side.
        let right = view_for(&cam(-0.4), hero, DVec3::new(0.0, 0.0, -2.0));
        assert!((right.yaw + SIDE_RAD).abs() < 1e-3, "{right:?}");
        // Twenty metres off: over the shoulder, along the line.
        let far = view_for(&cam(1.0), hero, DVec3::new(0.0, 0.0, -20.0));
        assert!(far.yaw.abs() < 1e-3, "{far:?}");
        assert!(far.distance < 3.0);
    }

    #[test]
    fn a_view_eases_the_short_way_round() {
        let a = View {
            yaw: 3.0,
            pitch: 0.0,
            distance: 3.0,
        };
        let b = View { yaw: -3.0, ..a };
        let mid = a.lerp(b, 0.5);
        // The short way from 3 to -3 rad passes through pi, not 0.
        assert!(wrap(mid.yaw - std::f32::consts::PI).abs() < 0.05, "{mid:?}");
    }
}
