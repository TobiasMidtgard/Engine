//! Weapons in hand and the bow (round 18; wiki play/combat.md, "Loadouts": "Bow: draw, hold
//! and loose; aim sway falls with Perception and Bows skill", and "Weapons").
//!
//! * **In hand.** The hero's weapons come out when they fight (the attack or the guard
//!   pressed) and go away with ` (backquote), or by themselves after a quiet half minute with
//!   no foe about: the animation module's props held in the hands (sword, great sword, shield,
//!   bow, with its string and the arrow on it), and the carry layer that holds them while
//!   walking. The movement module still swings the blade.
//! * **The bow.** With a bow in hand, the attack held draws (the humanoid's draw, paced to the
//!   bow's own draw time), held at full draw the aim is steady for a while and then trembles
//!   ([`archery::sway_deg`], Perception and the Bows skill calming it), and letting go looses
//!   ([`archery::loose`]); let go before [`archery::MIN_DRAW`], the string is let down. The
//!   guard held aims: the view draws in over the shoulder, the wheel picks the arrow, and Eagle
//!   eye slows time. The movement module's swing and guard are kept from a bow.
//! * **Arrows** fly under gravity (an Ascended archer's feels less than half), traced for
//!   smoke and foliage ([`ProjectileTrace`]), and strike the first thing they meet: a body takes
//!   the shot as the combat module judges it (twice as hard unseen, two and a half with Hunter)
//!   and the arrow stays in it; wood, earth and straw take the arrow and it can be taken back;
//!   stone breaks it or sheds it (with Ricochet, a glancing arrow bounces on). Striking home is
//!   heard, and whoever hears it goes to look; the loose is heard close by (not a Hunter's).
//!   Out to a third of the bow's reach the shot falls where the mark is; beyond, it drops.
//! * **The thief's arrows**: a water arrow bursts and puts out the flames where it strikes (and
//!   a lamp it passes close to), a fire arrow lights what it strikes (straw, a lamp) and burns
//!   a while, a whistling arrow shrieks where it lands and draws people to it from far off.
//! * A straw butt on a stand in the farm's yard to shoot at ([`build`]); it burns.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::core::registry::call_api;
use engine::input::ActionState;
use engine::prelude::*;
use engine::render::{Camera, PointLight};
use engine::world::animation::{AnimationParams, AnimationTrigger};
use engine::world::combat::{ItemClass, Loadout, MeleeContact, MeleeJudge};
use engine::world::interact::{Interact, Interactable};
use engine::world::physics::{
    CharacterController, Collider, PhysicsQueries, QueryFilter, RigidBody,
};
use engine::world::{
    Combustible, DamageEvent, DamageKind, Douse, Ground, IgniteRequest, MoveIntent, NoiseEvent,
    ProjectileTrace, StoryEvent, SurfaceMaterials,
};
use engine_fire::lamps::{Lamp, LampKind};
use engine_movement::MovementSet;
use engine_movement::camera::PilotCamera;
use engine_movement::combat::Fighter;
use engine_movement::mover::Mover;
use engine_npc::companion::Companion;
use engine_npc::{AlertLevel, Animal, NpcBrain};
use engine_rpg::archery::{self, Archer, ArrowKind, Loosed};
use engine_rpg::{Belongings, RpgRecords, SkillUse};
use engine_ui::color::Color;
use engine_ui::el::El;
use engine_ui::node::{Node, Screen, Text};
use engine_ui::screens::{self, ScreenRegistry};
use engine_ui::style::{Align, Justify, Pick, Position, Val};
use engine_ui::text::BOOK_FONT;
use engine_ui::toast::{self, ToastKind};
use serde_json::{Value, json};

use crate::flow::hero;
use crate::people::Person;

/// Puts the weapons away, or takes them out.
const ARMS_KEY: KeyCode = KeyCode::Backquote;
/// Seconds of quiet (no blow, no aim, no foe about) before the weapons go away by themselves.
const ARMS_REST_S: f32 = 30.0;
/// A foe within this of the hero keeps the weapons out, m.
const FOE_NEAR_M: f64 = 25.0;
/// Aiming: the boom and shoulder the view draws in to, and how fast, 1/s.
const AIM_BOOM: f32 = 1.55;
const AIM_SHOULDER: f32 = 0.62;
const AIM_RATE: f32 = 8.0;
/// Eagle eye: time while aiming at full draw.
const EAGLE_TIME: f32 = 0.45;
/// Seconds after a loose before the string can be drawn again.
const LOOSE_REST_S: f32 = 0.35;
/// The shot falls where the mark is out to this share of the bow's reach; beyond, it drops.
const POINT_BLANK_K: f64 = 0.33;
/// The most arrows left lying about, and how long they lie (in a body, a shorter while).
const STUCK_MAX: usize = 48;
const STUCK_S: f32 = 600.0;
const BODY_STUCK_S: f32 = 120.0;
/// How long a fire arrow burns where it strikes, s.
const FIRE_BURNS_S: f32 = 25.0;
/// An arrow passing this close to a flame strikes it, m.
const FLAME_NEAR_M: f64 = 0.2;
/// A water arrow puts out the flames this close to where it bursts, m; a fire arrow lights
/// the lamps this close.
const SPLASH_M: f64 = 0.75;
const FIRE_LIGHTS_M: f64 = 0.8;
/// An arrow's length, its shaft's radius, m.
const ARROW_M: f64 = 0.78;
const SHAFT_R: f32 = 0.0045;
/// An arrow still flying after this long is lost, s.
const FLIGHT_MAX_S: f32 = 8.0;
/// The faint streak behind a flying arrow, m at full length.
const STREAK_M: f32 = 2.4;
/// How far the reticle moves for a degree of wander, logical px.
const AIM_PX_PER_DEG: f32 = 14.0;
/// The reticle's ring across with the string slack and at full draw, logical px.
const RING_SLACK_PX: f32 = 58.0;
const RING_FULL_PX: f32 = 22.0;
/// The reticle's box, room for the widest ring, its ticks and the loading track.
const AIM_BOX_PX: f32 = 120.0;
/// A body's radius and height when no controller says, m.
const BODY_R: f32 = 0.33;
const BODY_H: f32 = 1.75;
const BEAST_H: f32 = 0.9;
/// The straw butt's boss: radius and thickness, m; its face's middle above the ground.
const BUTT_R: f32 = 0.62;
const BUTT_THICK: f32 = 0.32;
pub const BUTT_MID_Y: f64 = 1.15;
/// Where the butt stands in the farm's frame, and the way its face looks.
pub const BUTT_AT: DVec3 = DVec3::new(-13.5, 0.0, 6.5);
pub const BUTT_FACING: Vec3 = Vec3::new(0.887, 0.0, -0.462);
pub const AIM_SCREEN: &str = "rpg_aim";

/// The hero's weapons: in hand or put away, and the props that show them.
#[derive(Resource, Debug, Clone, Default)]
pub struct Arms {
    pub out: bool,
    made_for: Option<Loadout>,
    props: Vec<Entity>,
    /// Seconds since the weapons last did anything.
    quiet_s: f32,
}

impl Arms {
    /// What the hero holds out in hand, if anything (the props are made for it).
    pub(crate) fn held(&self) -> Option<Loadout> {
        self.made_for.filter(|_| self.out)
    }
}

/// The bowstring: drawing, held, the arrow on it, the aim.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct Draw {
    /// Seconds since the draw began (`None`: the string is slack).
    pub held_s: Option<f32>,
    /// Seconds held at full draw.
    pub full_s: f32,
    /// The guard held with a bow out: aiming.
    pub aiming: bool,
    /// The arrow nocked.
    pub kind: ArrowKind,
    /// The aim's wander now, degrees (yaw, pitch).
    pub wander: (f32, f32),
    rest_s: f32,
    t: f32,
    /// How far the view has drawn in for the aim, 0..1, and the boom and shoulder it left.
    zoom: f32,
    left_view: Option<(f32, f32)>,
    told_empty: bool,
}

/// Where scripts and the tour hold the aim instead of the view (`rpg.aim`).
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct AimAt(pub Option<DVec3>);

/// The view left where a scene (the tour) put it, aimed or not: the aim doesn't draw it in.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct KeepView(pub bool);

/// An arrow in flight.
#[derive(Component, Debug, Clone, Copy)]
pub struct InFlight {
    pub vel: DVec3,
    /// Its fall, m/s².
    pub gravity: f64,
    pub shot: Loosed,
    pub shooter: Entity,
    /// Where it was loosed.
    pub from: DVec3,
    pub t: f32,
    pub bounces: u8,
    /// The lamp it last passed through (struck once).
    passed: Option<Entity>,
}

/// An arrow come to rest: in a body (following it), in the ground, a post, the butt.
#[derive(Component, Debug, Clone, Copy)]
pub struct StuckArrow {
    pub kind: ArrowKind,
    pub t: f32,
    pub body: Option<Entity>,
    /// Where in the body's frame, and turned how.
    local: (Vec3, Quat),
    pub takeable: bool,
    /// A fire arrow still burning.
    pub burning: bool,
}

/// The streak behind a flying arrow.
#[derive(Component, Debug, Clone, Copy)]
struct Streak;

/// A fire arrow's flame and its light.
#[derive(Component, Debug, Clone, Copy)]
struct ArrowFlame;

/// A drop of a burst water arrow.
#[derive(Component, Debug, Clone, Copy)]
struct Drop {
    vel: Vec3,
    t: f32,
}

/// The straw butt.
#[derive(Component, Debug, Clone, Copy)]
pub struct Butt;

// ---------------------------------------------------------------- in hand

pub(crate) fn playing(world: &mut World) -> bool {
    world
        .get_resource::<crate::Phase>()
        .is_some_and(|p| *p == crate::Phase::Play)
        && !crate::flow::menu_open(world)
        && !crate::down::hero_down(world)
        && !crate::travel::on_the_road(world)
}

fn loadout(world: &World, h: Entity) -> Option<Loadout> {
    world
        .get::<Loadout>(h)
        .copied()
        .filter(|l| l.main != ItemClass::None || l.off != ItemClass::None)
}

fn holds_bow(l: &Loadout) -> bool {
    l.main == ItemClass::Bow || l.off == ItemClass::Bow
}

/// A foe in a fight within [`FOE_NEAR_M`] of `at`.
fn foe_near(world: &mut World, at: DVec3) -> bool {
    let mut q = world.query::<(&NpcBrain, &Transform)>();
    q.iter(world)
        .any(|(b, t)| b.alert == AlertLevel::Combat && t.translation.distance(at) < FOE_NEAR_M)
}

/// The weapons out on a blow or the guard, away on ` or after a quiet spell (`Update`).
fn arms_keys(world: &mut World, mut was: Local<(bool, bool)>) {
    let dt = world.resource::<Time>().delta_secs();
    let Some(h) = hero(world) else { return };
    let (attack, block) = world
        .get_resource::<ActionState>()
        .map_or((false, false), |a| {
            (a.pressed("attack"), a.pressed("block"))
        });
    let rose = (attack && !was.0) || (block && !was.1);
    *was = (attack, block);
    if !playing(world) {
        return;
    }
    let key = world
        .get_resource::<ButtonInput<KeyCode>>()
        .is_some_and(|k| k.just_pressed(ARMS_KEY));
    let armed = loadout(world, h).is_some();
    let drawing = world.resource::<Draw>().held_s.is_some();
    let at = world.get::<Transform>(h).map(|t| t.translation);
    let near = at.is_some_and(|p| foe_near(world, p));
    // Both hands on someone: an arm round a neck, a fist (a knife's takedown keeps its blade),
    // a body over the shoulder or by the armpits.
    let hands_on = world
        .get_resource::<crate::takedown::TakingDown>()
        .is_some_and(|t| t.out.how != engine_rpg::takedowns::How::Lethal)
        || crate::bodies::carrying(world).is_some()
        || crate::drag::dragging(world).is_some()
        || crate::escort::escorting(world).is_some()
        || crate::tend::tending(world).is_some()
        || crate::threaten::menacing(world).is_some()
        || crate::escort::cutting(world).is_some()
        || crate::strip::stripping(world).is_some();
    let mut a = world.resource_mut::<Arms>();
    if hands_on {
        a.out = false;
        return;
    }
    if key {
        a.out = !a.out && armed;
        a.quiet_s = 0.0;
    } else if rose && armed && !a.out {
        a.out = true;
        a.quiet_s = 0.0;
    }
    if !armed {
        a.out = false;
    }
    if a.out {
        if attack || block || drawing || near {
            a.quiet_s = 0.0;
        } else {
            a.quiet_s += dt;
            if a.quiet_s > ARMS_REST_S {
                a.out = false;
            }
        }
    }
}

/// The props in the hero's hands kept to the weapons out (`Update`).
fn show_arms(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let arms = world.resource::<Arms>().clone();
    let want = if arms.out { loadout(world, h) } else { None };
    let whole = arms.props.iter().all(|p| world.get_entity(*p).is_ok());
    if want == arms.made_for && whole {
        return;
    }
    for p in &arms.props {
        if let Ok(e) = world.get_entity_mut(*p) {
            e.despawn();
        }
    }
    world.entity_mut(h).remove::<(
        engine_anim::grip::HeldItems,
        engine_anim::combat::Shield,
        engine_anim::ik::ReachIk,
    )>();
    let mut props = Vec::new();
    let mut carry: Option<&str> = None;
    if let Some(l) = want {
        let a = engine_anim::fighter::Arms::of(&l);
        // A blade is the movement module's own sword in the rig's right hand
        // (`mirror::weapon_look` shows it), so none is made here.
        if a.sword {
            carry = Some("sword_carry");
        }
        if a.shield {
            props.extend(engine_anim::props::spawn_shield(world, h));
        }
        if a.greatsword {
            carry = Some("greatsword_carry");
        }
        if a.bow {
            props.extend(engine_anim::props::spawn_bow(world, h));
            carry = Some("bow_carry");
        }
        if a.rifle {
            props.extend(crate::guns::spawn_gun(world, h));
            carry = Some("rifle_carry");
        }
    }
    let mut params = world.get::<AnimationParams>(h).cloned().unwrap_or_default();
    for layer in [
        "sword_carry",
        "greatsword_carry",
        "bow_carry",
        "rifle_carry",
    ] {
        params.set(layer, if Some(layer) == carry { 1.0 } else { 0.0 });
    }
    world.entity_mut(h).insert(params);
    let mut a = world.resource_mut::<Arms>();
    a.made_for = want;
    a.props = props;
}

/// A bow or a gun in the hero's hands neither swings nor guards as a blade (`FixedUpdate`,
/// between the movement module's intent and its acting on it).
fn bow_not_blade(mut q: Query<(&Loadout, &mut MoveIntent), With<crate::Hero>>) {
    for (l, mut i) in &mut q {
        if holds_bow(l) || crate::guns::gun_in(l) {
            if i.attack.is_some() {
                i.attack = None;
            }
            if i.block {
                i.block = false;
            }
        }
    }
}

// ---------------------------------------------------------------- the aim

/// The active camera: where it is and the way it looks.
pub(crate) fn camera(world: &mut World) -> Option<(DVec3, Vec3)> {
    world
        .query::<(&Camera, &GlobalTransform)>()
        .iter(world)
        .filter(|(c, _)| c.active)
        .max_by_key(|(c, _)| c.order)
        .map(|(_, g)| (g.translation(), g.forward()))
}

/// Where an arrow leaves the hero's bow, and the way the hero faces.
pub(crate) fn bow_hand(world: &World, h: Entity) -> Option<(DVec3, Vec3)> {
    let mid = world.get::<Transform>(h)?.translation;
    let fwd = crate::flow::facing(world, h);
    // The nock, while the bow is raised in the hands (`hands`).
    if let Some(nock) = crate::hands::nock(world) {
        return Some((nock, fwd));
    }
    let right = fwd.cross(Vec3::Y).normalize_or(Vec3::X);
    Some((
        mid + DVec3::Y * 0.5 + (fwd * 0.45 - right * 0.05).as_dvec3(),
        fwd,
    ))
}

/// What the hero aims at: the held aim, else what the view's middle falls on.
pub(crate) fn mark(world: &mut World, h: Entity, from: DVec3, fwd: Vec3) -> DVec3 {
    if let Some(p) = world.resource::<AimAt>().0 {
        return p;
    }
    let ahead = from + fwd.as_dvec3() * 30.0;
    let Some((o, dir)) = camera(world) else {
        return ahead;
    };
    let filter = QueryFilter {
        exclude: vec![h],
        ..Default::default()
    };
    let p = world
        .get_resource::<PhysicsQueries>()
        .and_then(|q| q.0.raycast(o, dir, 400.0, &filter))
        .map_or(o + dir.as_dvec3() * 150.0, |hit| hit.point);
    // Something behind the bow, or right on it: straight on instead.
    if (p - from).dot(fwd.as_dvec3()) < 1.0 {
        ahead
    } else {
        p
    }
}

/// How high above `mark` to send an arrow at `speed` falling at `gravity` so it comes down on
/// it: all of its fall out to `point_blank_m`, no more beyond.
pub fn lift_m(from: DVec3, mark: DVec3, speed: f64, gravity: f64, point_blank_m: f64) -> f64 {
    let d = (mark - from).with_y(0.0).length().min(point_blank_m);
    let t = d / speed.max(1.0);
    0.5 * gravity * t * t
}

/// The aim's wander at time `t`, degrees (yaw, pitch), for a sway of `sway_deg`.
pub fn wander(t: f32, sway_deg: f32) -> (f32, f32) {
    let yaw = ((t * 1.3).sin() + 0.5 * (t * 2.9 + 1.0).sin()) / 1.5;
    let pitch = ((t * 1.7 + 2.0).sin() + 0.5 * (t * 3.3).sin()) / 1.5 * 0.8;
    (yaw * sway_deg, pitch * sway_deg)
}

/// `dir` turned `yaw` degrees about up and `pitch` degrees up.
pub(crate) fn turned(dir: Vec3, yaw: f32, pitch: f32) -> Vec3 {
    let right = dir.cross(Vec3::Y).normalize_or(Vec3::X);
    let q = Quat::from_axis_angle(Vec3::Y, -yaw.to_radians())
        * Quat::from_axis_angle(right, pitch.to_radians());
    (q * dir).normalize_or(dir)
}

/// The kinds of arrow the hero carries, the nocked one kept if there are any of it, else the
/// first there is; `step` moves along the quiver.
fn choose(quiver: &[(ArrowKind, u32)], now: ArrowKind, step: i32) -> Option<ArrowKind> {
    if quiver.is_empty() {
        return None;
    }
    let i = quiver.iter().position(|(k, _)| *k == now);
    let n = quiver.len() as i32;
    Some(match i {
        Some(i) => quiver[(i as i32 + step).rem_euclid(n) as usize].0,
        None => quiver[0].0,
    })
}

/// Draw, hold, aim and loose (`Update`).
fn bow(world: &mut World, mut was: Local<bool>) {
    let dt = world.resource::<Time>().delta_secs();
    let Some(h) = hero(world) else { return };
    let (attack, block, wheel) = world
        .get_resource::<ActionState>()
        .map_or((false, false, 0.0), |a| {
            (a.pressed("attack"), a.pressed("block"), a.value("zoom"))
        });
    let rose = attack && !*was;
    *was = attack;
    let mut d = *world.resource::<Draw>();
    d.t += dt;
    d.rest_s = (d.rest_s - dt).max(0.0);
    let out = world.resource::<Arms>().out;
    let archer = archery::archer_of(world, h).filter(|_| out);
    let ready = archer.is_some() && playing(world);
    if !ready {
        if d.held_s.is_some() {
            trigger(world, h, "lower");
            d.held_s = None;
        }
        // The view stays drawn in while a gun is aimed (`guns`).
        d.aiming = crate::guns::aiming(world);
        zoom(world, &mut d, dt);
        *world.resource_mut::<Draw>() = d;
        return;
    }
    let Some(archer) = archer else { return };
    d.aiming = block;
    let quiver = archery::quiver(world, h);
    let step = if d.aiming && wheel.abs() > 0.01 {
        -wheel.signum() as i32
    } else {
        0
    };
    if let Some(k) = choose(&quiver, d.kind, step) {
        d.kind = k;
    }
    let count = quiver
        .iter()
        .find(|(k, _)| *k == d.kind)
        .map_or(0, |(_, n)| *n);
    if d.held_s.is_none() && rose && d.rest_s <= 0.0 {
        if count > 0 {
            let speed = 0.78 / archer.draw_s.max(0.2);
            let mut params = world.get::<AnimationParams>(h).cloned().unwrap_or_default();
            params.set("draw_speed", speed);
            params.set("bow_carry", 1.0);
            world.entity_mut(h).insert(params);
            trigger(world, h, "draw");
            d.held_s = Some(0.0);
            d.full_s = 0.0;
            d.told_empty = false;
        } else if !d.told_empty {
            d.told_empty = true;
            note(
                world,
                ToastKind::Bad,
                "Out of arrows",
                "The quiver is empty.",
            );
        }
    }
    let held_full = d.full_s;
    let sway = archery::sway_deg(
        archer.perception,
        archer.bows,
        held_full,
        archer.steady_aim,
        archer.eagle_eye && d.aiming,
    );
    d.wander = wander(d.t, sway);
    if let Some(held) = d.held_s {
        if attack {
            let held = held + dt;
            d.held_s = Some(held);
            if archery::draw_frac(held, archer.draw_s) >= 1.0 {
                d.full_s += dt;
            }
            if let Some((from, fwd)) = bow_hand(world, h) {
                let to = mark(world, h, from, fwd);
                crate::flow::face(world, h, (to - from).as_vec3());
            }
            if archer.eagle_eye
                && d.aiming
                && let Some(mut td) = world.get_resource_mut::<TimeDilation>()
            {
                td.pulse("eagle_eye", EAGLE_TIME, 0.15);
            }
        } else {
            let frac = archery::draw_frac(held, archer.draw_s);
            if frac >= archery::MIN_DRAW {
                trigger(world, h, "loose");
                loose_now(
                    world, h, &archer, d.kind, frac, d.full_s, d.aiming, d.wander,
                );
            } else {
                trigger(world, h, "lower");
            }
            d.held_s = None;
            d.full_s = 0.0;
            d.rest_s = LOOSE_REST_S;
        }
    }
    zoom(world, &mut d, dt);
    *world.resource_mut::<Draw>() = d;
}

pub(crate) fn trigger(world: &mut World, e: Entity, name: &str) {
    world.write_message(AnimationTrigger {
        entity: e,
        name: name.into(),
    });
}

fn note(world: &mut World, kind: ToastKind, title: &str, text: &str) {
    if world.contains_resource::<ScreenRegistry>() {
        toast::notify(world, kind, "bow", title, text, 3.0);
    }
}

/// The view drawn in over the shoulder while aiming, and back out after.
fn zoom(world: &mut World, d: &mut Draw, dt: f32) {
    if world.get_resource::<KeepView>().is_some_and(|k| k.0) {
        return;
    }
    let first = world
        .get_resource::<crate::view::View>()
        .is_some_and(|v| v.first);
    let want = if d.aiming && !first { 1.0 } else { 0.0 };
    if d.zoom == 0.0 && want == 0.0 {
        return;
    }
    let mut q = world.query::<&mut PilotCamera>();
    let Some(mut cam) = q.iter_mut(world).next() else {
        return;
    };
    if d.left_view.is_none() {
        d.left_view = Some((cam.distance, cam.shoulder));
    }
    let (boom, shoulder) = d.left_view.unwrap_or((cam.distance, cam.shoulder));
    let k = 1.0 - (-AIM_RATE * dt.max(0.0)).exp();
    d.zoom += (want - d.zoom) * k;
    if want == 0.0 && d.zoom < 0.01 {
        d.zoom = 0.0;
        cam.distance = boom;
        cam.shoulder = shoulder;
        d.left_view = None;
        return;
    }
    let s = d.zoom * d.zoom * (3.0 - 2.0 * d.zoom);
    cam.distance = boom + (AIM_BOOM - boom) * s;
    cam.shoulder = shoulder + (AIM_SHOULDER - shoulder) * s;
}

/// The view put back where aiming found it, at once (a scene, a tour step).
pub fn reset_view(world: &mut World) {
    let mut d = *world.resource::<Draw>();
    d.aiming = false;
    if let Some((boom, shoulder)) = d.left_view.take() {
        let mut q = world.query::<&mut PilotCamera>();
        for mut cam in q.iter_mut(world) {
            cam.distance = boom;
            cam.shoulder = shoulder;
        }
    }
    d.zoom = 0.0;
    *world.resource_mut::<Draw>() = d;
}

/// Whether the wheel picks arrows now (aiming with a bow out), not the view's boom.
pub fn takes_wheel(world: &World) -> bool {
    world.get_resource::<Draw>().is_some_and(|d| d.aiming)
}

// ---------------------------------------------------------------- loosing

/// Looses `kind` from `archer` (the hero `h`), drawn to `frac` and held `full_s` at full
/// draw, with the aim wandering `wander` degrees: the arrows leave the bow for the mark.
#[allow(clippy::too_many_arguments)]
fn loose_now(
    world: &mut World,
    h: Entity,
    archer: &Archer,
    kind: ArrowKind,
    frac: f32,
    full_s: f32,
    aiming: bool,
    wander: (f32, f32),
) -> Value {
    let shot = archery::loose(archer, kind, frac, full_s, aiming);
    let have = world
        .get::<Belongings>(h)
        .map_or(0, |b| b.count(kind.item())) as usize;
    let n = shot.arrows.min(have);
    if n == 0 {
        return json!({"ok": false, "why": "no arrows"});
    }
    if let Some(mut bag) = world.get_mut::<Belongings>(h) {
        let _ = bag.remove(kind.item(), n as u32);
    }
    let Some((from, fwd)) = bow_hand(world, h) else {
        return json!({"ok": false, "why": "no bow hand"});
    };
    let to = mark(world, h, from, fwd);
    let gravity = 9.81 * f64::from(shot.gravity_k);
    let speed = f64::from(shot.speed_mps);
    let point_blank = f64::from(archer.range_m) * POINT_BLANK_K;
    let lifted = to + DVec3::Y * lift_m(from, to, speed, gravity, point_blank);
    let mut dir = (lifted - from).as_vec3().normalize_or(fwd);
    if !shot.exact {
        dir = turned(dir, wander.0, wander.1);
    }
    crate::flow::face(world, h, dir);
    let mut arrows = Vec::new();
    for i in 0..n {
        let fan = (i as f32 - (n as f32 - 1.0) * 0.5) * archery::VOLLEY_SPREAD_DEG;
        let d = turned(dir, fan, 0.0);
        let tip = from + d.as_dvec3() * ARROW_M;
        let e = spawn_arrow(world, kind, tip, d);
        world.entity_mut(e).insert(InFlight {
            vel: d.as_dvec3() * speed,
            gravity,
            shot,
            shooter: h,
            from,
            t: 0.0,
            bounces: 0,
            passed: None,
        });
        arrows.push(e.to_bits());
    }
    if shot.loose_heard_m > 0.0 {
        world.write_message(NoiseEvent {
            position: from,
            radius: shot.loose_heard_m,
            source: Some(h),
        });
    }
    json!({
        "ok": true,
        "arrows": arrows,
        "kind": kind.item(),
        "from": [from.x, from.y, from.z],
        "at": [to.x, to.y, to.z],
        "shot": shot,
    })
}

/// How an arrow of `kind` looks: shaft, head and fletching colours.
fn colours(kind: ArrowKind) -> (u32, u32, u32) {
    match kind {
        ArrowKind::Plain => (0xa98456, 0x9a9ea5, 0xe6e0d0),
        ArrowKind::Bodkin => (0x8a6a45, 0x55585e, 0x3c3c3c),
        ArrowKind::Broadhead => (0x9c7a4e, 0xb4b8bf, 0xa8322a),
        ArrowKind::Water => (0x7d6a55, 0x7fb6e0, 0x4f86b8),
        ArrowKind::Fire => (0x5a4632, 0x3b2a1c, 0x262626),
        ArrowKind::Whistling => (0xb99a6a, 0xd9cfb5, 0xe2b83a),
    }
}

/// An arrow of `kind`, its point at `tip`, flying along `dir`: shaft, head, nock, three vanes
/// and a streak behind (the parts children of the arrow, its local +Y along the flight).
pub fn spawn_arrow(world: &mut World, kind: ArrowKind, tip: DVec3, dir: Vec3) -> Entity {
    let rot = Quat::from_rotation_arc(Vec3::Y, dir.normalize_or(Vec3::NEG_Z));
    let t = Transform::from_translation(tip).with_rotation(rot);
    let root = world
        .spawn((
            Name::new(format!("{} arrow", kind.label())),
            t,
            GlobalTransform::from(t),
        ))
        .id();
    let (shaft, head, vane) = colours(kind);
    let part = |world: &mut World, shape: Shape, mat: StandardMaterial, at: Vec3, r: Quat| {
        let lt = Transform::from_translation(at.as_dvec3()).with_rotation(r);
        world
            .spawn((
                lt,
                GlobalTransform::default(),
                MeshRenderer::new(shape, mat),
                ChildOf(root),
            ))
            .id()
    };
    let wood = StandardMaterial::hex(shaft).with_roughness(0.65);
    part(
        world,
        Shape::Cylinder {
            radius: SHAFT_R,
            height: 0.71,
            segments: 6,
        },
        wood,
        Vec3::new(0.0, -0.045 - 0.355, 0.0),
        Quat::IDENTITY,
    );
    let steel = |c: u32| {
        StandardMaterial::hex(c)
            .with_metallic(0.9)
            .with_roughness(0.35)
    };
    match kind {
        ArrowKind::Plain => {
            part(
                world,
                Shape::Cone {
                    radius: 0.0075,
                    height: 0.05,
                    segments: 8,
                },
                steel(head),
                Vec3::new(0.0, -0.025, 0.0),
                Quat::IDENTITY,
            );
        }
        ArrowKind::Bodkin => {
            part(
                world,
                Shape::Cone {
                    radius: 0.0058,
                    height: 0.075,
                    segments: 6,
                },
                steel(head),
                Vec3::new(0.0, -0.0375, 0.0),
                Quat::IDENTITY,
            );
        }
        ArrowKind::Broadhead => {
            let e = part(
                world,
                Shape::Cone {
                    radius: 0.017,
                    height: 0.065,
                    segments: 4,
                },
                steel(head),
                Vec3::new(0.0, -0.0325, 0.0),
                Quat::IDENTITY,
            );
            if let Some(mut lt) = world.get_mut::<Transform>(e) {
                lt.scale = Vec3::new(1.0, 1.0, 0.18);
            }
        }
        ArrowKind::Water => {
            part(
                world,
                Shape::Sphere {
                    radius: 0.021,
                    segments: 12,
                },
                StandardMaterial::hex(head)
                    .with_roughness(0.05)
                    .with_alpha(0.6),
                Vec3::new(0.0, -0.02, 0.0),
                Quat::IDENTITY,
            );
        }
        ArrowKind::Fire => {
            part(
                world,
                Shape::Cylinder {
                    radius: 0.012,
                    height: 0.06,
                    segments: 8,
                },
                StandardMaterial::hex(head).with_roughness(0.95),
                Vec3::new(0.0, -0.04, 0.0),
                Quat::IDENTITY,
            );
            let mut flame = StandardMaterial::hex(0xffa040).with_alpha(0.85);
            flame.emissive = [1.0, 0.55, 0.18];
            flame.emissive_strength = 9.0;
            let f = part(
                world,
                Shape::Cone {
                    radius: 0.016,
                    height: 0.09,
                    segments: 8,
                },
                flame,
                // Blown back along the shaft.
                Vec3::new(0.0, -0.05, 0.0),
                Quat::from_rotation_x(std::f32::consts::PI),
            );
            world.entity_mut(f).insert((
                ArrowFlame,
                PointLight {
                    color: [1.0, 0.62, 0.3],
                    intensity_lm: 260.0,
                    range: 7.0,
                    radius: 0.05,
                },
            ));
        }
        ArrowKind::Whistling => {
            part(
                world,
                Shape::Cylinder {
                    radius: 0.011,
                    height: 0.05,
                    segments: 10,
                },
                StandardMaterial::hex(head).with_roughness(0.5),
                Vec3::new(0.0, -0.035, 0.0),
                Quat::IDENTITY,
            );
            part(
                world,
                Shape::Cone {
                    radius: 0.006,
                    height: 0.02,
                    segments: 6,
                },
                steel(0x9a9ea5),
                Vec3::ZERO,
                Quat::IDENTITY,
            );
        }
    }
    part(
        world,
        Shape::Cylinder {
            radius: 0.0055,
            height: 0.014,
            segments: 6,
        },
        StandardMaterial::hex(0x2a2420).with_roughness(0.6),
        Vec3::new(0.0, -(ARROW_M as f32) + 0.007, 0.0),
        Quat::IDENTITY,
    );
    for i in 0..3 {
        let a = i as f32 * std::f32::consts::TAU / 3.0;
        let q = Quat::from_rotation_y(a);
        // The cock feather of a plain arrow is red.
        let c = if kind == ArrowKind::Plain && i == 0 {
            0xb5402f
        } else {
            vane
        };
        part(
            world,
            Shape::Cuboid {
                size: [0.02, 0.11, 0.0012],
            },
            StandardMaterial::hex(c).with_roughness(0.9),
            q * Vec3::new(SHAFT_R + 0.01, -0.665, 0.0),
            q,
        );
    }
    let streak = StandardMaterial::hex(0xf4efe4).with_alpha(0.16);
    world.spawn((
        Transform::from_translation(DVec3::new(0.0, -ARROW_M, 0.0))
            .with_scale(Vec3::new(1.0, 0.01, 1.0)),
        GlobalTransform::default(),
        MeshRenderer::new(
            Shape::Cylinder {
                radius: 0.004,
                height: 1.0,
                segments: 5,
            },
            streak,
        )
        .without_shadows(),
        ChildOf(root),
        Streak,
    ));
    root
}

// ---------------------------------------------------------------- flight

/// What an arrow met.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Met {
    Body(Entity),
    Lamp(Entity),
    Thing {
        entity: Option<Entity>,
        normal: Vec3,
        hard: bool,
        sink_m: f64,
    },
}

/// The nearest the path from `a0` to `a1` comes to the segment from `b0` to `b1`: how near,
/// and the share of the way along the path where it does.
pub fn nearest(a0: DVec3, a1: DVec3, b0: DVec3, b1: DVec3) -> (f64, f64) {
    let d1 = a1 - a0;
    let d2 = b1 - b0;
    let r = a0 - b0;
    let a = d1.dot(d1);
    let e = d2.dot(d2);
    let f = d2.dot(r);
    let (s, t) = if a <= 1e-12 && e <= 1e-12 {
        (0.0, 0.0)
    } else if a <= 1e-12 {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = d1.dot(r);
        if e <= 1e-12 {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut s = if denom > 1e-12 {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut t = (b * s + f) / e;
            if t < 0.0 {
                t = 0.0;
                s = (-c / a).clamp(0.0, 1.0);
            } else if t > 1.0 {
                t = 1.0;
                s = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s, t)
        }
    };
    ((a0 + d1 * s).distance(b0 + d2 * t), s)
}

/// How near the path from `a0` to `a1` comes to `p`, and where along it.
fn near_point(a0: DVec3, a1: DVec3, p: DVec3) -> (f64, f64) {
    nearest(a0, a1, p, p)
}

/// What a surface named `name` is to an arrow: hard (it breaks or glances), and how deep the
/// point goes in otherwise, m.
pub fn surface_take(name: &str) -> (bool, f64) {
    let n = name.to_ascii_lowercase();
    let hard = [
        "stone", "rock", "metal", "iron", "steel", "brick", "cobble", "slate", "concrete",
        "marble", "granite", "glass", "tile",
    ]
    .iter()
    .any(|w| n.contains(w));
    let sink = if n.contains("straw") || n.contains("hay") {
        0.2
    } else if n.contains("wood") || n.contains("bark") || n.contains("plank") || n.contains("board")
    {
        0.06
    } else if n.contains("snow") || n.contains("mud") || n.contains("sand") {
        0.2
    } else {
        0.12
    };
    (hard, sink)
}

/// The bodies an arrow might strike: upright segment from foot to crown, and radius.
fn bodies(world: &mut World, shooter: Entity) -> Vec<(Entity, DVec3, DVec3, f64)> {
    let mut q = world.query::<(
        Entity,
        &Transform,
        Option<&CharacterController>,
        Has<Person>,
        Has<NpcBrain>,
        Has<Animal>,
        Has<Fighter>,
        Has<Mover>,
    )>();
    let raw: Vec<(Entity, DVec3, f32, f32, bool, bool)> = q
        .iter(world)
        .filter(|(e, _, _, p, b, a, f, _)| *e != shooter && (*p || *b || *a || *f))
        .map(|(e, t, c, _, _, a, _, m)| {
            let h = c.map_or(if a { BEAST_H } else { BODY_H }, |c| c.height);
            let r = c.map_or(BODY_R, |c| c.radius);
            (e, t.translation, h, r, m, a)
        })
        .collect();
    raw.into_iter()
        .filter(|(e, ..)| world.get::<Companion>(*e).is_none() && !crate::bodies::hidden(world, *e))
        .map(|(e, p, h, r, middle, _)| {
            let feet = if middle {
                p - DVec3::Y * f64::from(h) * 0.5
            } else {
                p
            };
            (
                e,
                feet + DVec3::Y * 0.08,
                feet + DVec3::Y * f64::from(h - r * 0.5),
                f64::from(r),
            )
        })
        .collect()
}

/// What flies: an arrow of a kind, or a gun's ball.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Missile {
    Arrow(ArrowKind),
    Ball,
}

/// What the arrow flying from `p0` to `p1` meets first, and where.
fn strike(world: &mut World, f: &InFlight, p0: DVec3, p1: DVec3) -> Option<(DVec3, Met)> {
    strike_path(
        world,
        f.shooter,
        Missile::Arrow(f.shot.kind),
        f.passed,
        p0,
        p1,
    )
}

/// What `what` from `shooter` flying from `p0` to `p1` meets first, and where (`passed`: the
/// lamp it last went through, met once): a body, a thing, the ground, a lamp's flame (a water
/// arrow a lit one, a fire arrow an unlit one, any arrow a candle's, a ball any lamp).
pub(crate) fn strike_path(
    world: &mut World,
    shooter: Entity,
    what: Missile,
    passed: Option<Entity>,
    p0: DVec3,
    p1: DVec3,
) -> Option<(DVec3, Met)> {
    let path = p1 - p0;
    let len = path.length();
    if len < 1e-9 {
        return None;
    }
    let dir = (path / len).as_vec3();
    let mut best: Option<(f64, DVec3, Met)> = None;
    fn keep(best: &mut Option<(f64, DVec3, Met)>, s: f64, p: DVec3, m: Met) {
        if best.is_none_or(|b| s < b.0) {
            *best = Some((s, p, m));
        }
    }
    // Not the shooter, nor what the missile already went through.
    let filter = QueryFilter {
        exclude: std::iter::once(shooter).chain(passed).collect(),
        ..Default::default()
    };
    let hit = world
        .get_resource::<PhysicsQueries>()
        .and_then(|q| q.0.raycast(p0, dir, len as f32, &filter));
    if let Some(hit) = hit {
        let s = f64::from(hit.distance) / len;
        let body = world.get::<Person>(hit.entity).is_some()
            || world.get::<NpcBrain>(hit.entity).is_some()
            || world.get::<Animal>(hit.entity).is_some();
        if body && hit.entity != shooter {
            keep(&mut best, s, hit.point, Met::Body(hit.entity));
        } else {
            let name = world
                .get_resource::<SurfaceMaterials>()
                .map(|m| m.get(hit.surface).name.clone())
                .unwrap_or_default();
            let (hard, sink) = surface_take(&name);
            let straw = world.get::<Butt>(hit.entity).is_some();
            keep(
                &mut best,
                s,
                hit.point,
                Met::Thing {
                    entity: Some(hit.entity),
                    normal: hit.normal,
                    hard: hard && !straw,
                    sink_m: if straw { 0.2 } else { sink },
                },
            );
        }
    }
    for (e, a, b, r) in bodies(world, shooter)
        .into_iter()
        .filter(|(e, ..)| Some(*e) != passed)
    {
        let (d, s) = nearest(p0, p1, a, b);
        if d < r {
            // Where the path first comes within the body's radius, near enough.
            let back = ((r * r - d * d).max(0.0).sqrt() / len).min(s);
            let s = s - back;
            keep(&mut best, s, p0 + path * s, Met::Body(e));
        }
    }
    let lamps_too = match what {
        Missile::Arrow(k) => matches!(k, ArrowKind::Water | ArrowKind::Fire) || passed.is_none(),
        Missile::Ball => true,
    };
    if lamps_too {
        let mut q = world.query::<(Entity, &Lamp, Option<&crate::torch::HandTorch>)>();
        let lamps: Vec<Entity> = q
            .iter(world)
            .filter(|(e, l, held)| {
                Some(*e) != passed && !l.broken && held.is_none_or(|t| t.by != shooter)
            })
            .filter(|(_, l, _)| match what {
                Missile::Arrow(ArrowKind::Water) => l.lit,
                Missile::Arrow(ArrowKind::Fire) => !l.lit,
                // Any arrow through a candle's flame snuffs it.
                Missile::Arrow(_) => l.lit && l.kind == LampKind::Candle,
                // A ball shatters a lantern and snuffs any flame.
                Missile::Ball => l.lit || l.kind == LampKind::Lantern,
            })
            .map(|(e, _, _)| e)
            .collect();
        for l in lamps {
            if let Some(p) = crate::lamps::flame_at(world, l) {
                let (d, s) = near_point(p0, p1, p);
                if d < FLAME_NEAR_M {
                    keep(&mut best, s, p0 + path * s, Met::Lamp(l));
                }
            }
        }
    }
    if best.is_none() {
        let ground = world.get_resource::<Ground>().and_then(|g| g.0.sample(p1));
        if let Some(g) = ground
            && p1.y < g.height
        {
            let name = world
                .get_resource::<SurfaceMaterials>()
                .map(|m| m.get(g.surface).name.clone())
                .unwrap_or_default();
            let (hard, sink) = surface_take(&name);
            // Where the path crosses the ground, near enough.
            let above = (p0.y - g.height).max(0.0);
            let s = (above / (p0.y - p1.y).max(1e-6)).clamp(0.0, 1.0);
            keep(
                &mut best,
                s,
                p0 + path * s,
                Met::Thing {
                    entity: None,
                    normal: g.normal,
                    hard,
                    sink_m: sink,
                },
            );
        }
    }
    best.map(|(_, p, m)| (p, m))
}

/// Arrows fly (`Update`).
fn fly(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    fly_by(world, dt);
}

/// Arrows fly `dt` seconds on.
pub fn fly_by(world: &mut World, dt: f32) {
    if dt <= 0.0 {
        return;
    }
    let arrows: Vec<(Entity, InFlight, Transform)> = world
        .query::<(Entity, &InFlight, &Transform)>()
        .iter(world)
        .map(|(e, f, t)| (e, *f, *t))
        .collect();
    let dt64 = f64::from(dt);
    for (e, mut f, mut t) in arrows {
        f.t += dt;
        let p0 = t.translation;
        let g = DVec3::Y * -f.gravity;
        let p1 = p0 + f.vel * dt64 + g * (0.5 * dt64 * dt64);
        let v1 = f.vel + g * dt64;
        world.write_message(ProjectileTrace {
            from: p0,
            to: p1,
            radius: 0.05,
            speed: v1.length() as f32,
            shooter: Some(f.shooter),
        });
        match strike(world, &f, p0, p1) {
            Some((at, met)) => {
                if let Some(next) = met_at(world, e, f, at, met) {
                    f = next;
                    world.entity_mut(e).insert(f);
                }
            }
            None => {
                t.translation = p1;
                t.rotation = Quat::from_rotation_arc(Vec3::Y, v1.as_vec3().normalize_or(Vec3::Y));
                f.vel = v1;
                if let Some(mut tr) = world.get_mut::<Transform>(e) {
                    *tr = t;
                }
                if f.t > FLIGHT_MAX_S {
                    world.entity_mut(e).despawn();
                } else {
                    world.entity_mut(e).insert(f);
                }
            }
        }
    }
    streaks(world);
}

/// The streaks drawn out behind flying arrows as they go.
fn streaks(world: &mut World) {
    let parts: Vec<(Entity, Entity)> = world
        .query_filtered::<(Entity, &ChildOf), With<Streak>>()
        .iter(world)
        .map(|(e, c)| (e, c.parent()))
        .collect();
    for (s, arrow) in parts {
        let Some(f) = world.get::<InFlight>(arrow).copied() else {
            world.entity_mut(s).despawn();
            continue;
        };
        let len = STREAK_M * (f.t * 8.0).min(1.0) * (f.vel.length() as f32 / 55.0).clamp(0.3, 1.5);
        if let Some(mut t) = world.get_mut::<Transform>(s) {
            t.scale = Vec3::new(1.0, len.max(0.01), 1.0);
            t.translation = DVec3::new(0.0, -ARROW_M - f64::from(len) * 0.5, 0.0);
        }
    }
}

/// The arrow `e` met `met` at `at`: what it does there. Returns the flight going on (a lamp
/// passed through, a glance off stone), or `None` when it has stopped.
fn met_at(world: &mut World, e: Entity, f: InFlight, at: DVec3, met: Met) -> Option<InFlight> {
    let dir = f.vel.as_vec3().normalize_or(Vec3::NEG_Z);
    let kind = f.shot.kind;
    match met {
        Met::Lamp(l) => {
            match kind {
                ArrowKind::Water => {
                    crate::lamps::douse(world, l, Some(f.shooter));
                    burst(world, at, dir, f.shooter);
                    world.entity_mut(e).despawn();
                    return None;
                }
                ArrowKind::Fire => crate::lamps::relight(world, l, Some(f.shooter)),
                _ => crate::lamps::douse(world, l, Some(f.shooter)),
            }
            let mut next = f;
            next.passed = Some(l);
            // Through the flame and on.
            if let Some(mut t) = world.get_mut::<Transform>(e) {
                t.translation = at + dir.as_dvec3() * 0.02;
            }
            Some(next)
        }
        Met::Body(b) => {
            hit_body(world, e, &f, b, at, dir);
            None
        }
        Met::Thing {
            entity,
            normal,
            hard,
            sink_m,
        } => {
            let n = normal.normalize_or(Vec3::Y);
            let glance = dir.dot(n).abs().min(1.0).asin().to_degrees();
            if archery::ricochets(f.shot.ricochet, hard, glance) && f.bounces < 2 {
                let v = f.vel.as_vec3();
                let off = (v - 2.0 * v.dot(n) * n) * 0.6;
                let mut next = f;
                next.vel = off.as_dvec3();
                next.bounces += 1;
                if let Some(mut t) = world.get_mut::<Transform>(e) {
                    t.translation = at + n.as_dvec3() * 0.03;
                    t.rotation = Quat::from_rotation_arc(Vec3::Y, off.normalize_or(Vec3::Y));
                }
                heard(world, at, f.shot.heard_m * 1.4, kind);
                chip(world, at, n, 0.05);
                return Some(next);
            }
            hit_thing(world, e, &f, entity, at, dir, n, hard, sink_m);
            None
        }
    }
}

/// Heard where it struck: a noise for the fighters' ears, and the villagers who hear it come
/// to look.
fn heard(world: &mut World, at: DVec3, radius: f32, kind: ArrowKind) {
    world.write_message(NoiseEvent {
        position: at,
        radius,
        source: None,
    });
    let what = if kind == ArrowKind::Whistling {
        "whistle"
    } else {
        "arrow"
    };
    crate::hearing::send_to_look(world, at, radius, what);
}

/// A mark left on the world (`vfx.mark`), where the effects module is about.
pub(crate) fn vfx(world: &mut World, args: Value) {
    if world.contains_resource::<engine::core::registry::ApiRegistry>() {
        let _ = call_api(world, "vfx.mark", args);
    }
}

pub(crate) fn chip(world: &mut World, at: DVec3, n: Vec3, radius: f32) {
    vfx(
        world,
        json!({"kind": "chip", "position": [at.x, at.y, at.z], "normal": [n.x, n.y, n.z],
               "radius": radius, "life": 120.0}),
    );
}

/// A water arrow's bulb bursts at `at`: the flames round it go out, a splash and a wet mark.
fn burst(world: &mut World, at: DVec3, dir: Vec3, shooter: Entity) {
    world.write_message(Douse {
        at,
        radius: SPLASH_M as f32,
        water_kg: 0.35,
        velocity: dir * 3.0,
        source: Some(shooter),
    });
    let lamps: Vec<Entity> = world
        .query::<(Entity, &Lamp)>()
        .iter(world)
        .filter(|(_, l)| l.lit)
        .map(|(e, _)| e)
        .collect();
    for l in lamps {
        if crate::lamps::flame_at(world, l).is_some_and(|p| p.distance(at) < SPLASH_M) {
            crate::lamps::douse(world, l, Some(shooter));
        }
    }
    vfx(
        world,
        json!({"kind": "wet", "position": [at.x, at.y, at.z], "normal": [-dir.x, -dir.y, -dir.z],
               "radius": 0.35, "life": 150.0}),
    );
    let water = StandardMaterial::hex(0xa9cbe6)
        .with_roughness(0.05)
        .with_alpha(0.55);
    let back = -dir;
    for i in 0..10u32 {
        let a = i as f32 * 2.399;
        let side = back.cross(Vec3::Y).normalize_or(Vec3::X);
        let up = side.cross(back).normalize_or(Vec3::Y);
        let spray = (back * 1.2 + side * a.cos() * 0.9 + up * (a.sin() * 0.9 + 0.5)).normalize();
        let speed = 1.8 + (i % 4) as f32 * 0.6;
        let t = Transform::from_translation(at + back.as_dvec3() * 0.03);
        world.spawn((
            Name::new("splash"),
            t,
            GlobalTransform::from(t),
            MeshRenderer::new(
                Shape::Sphere {
                    radius: 0.012 + (i % 3) as f32 * 0.004,
                    segments: 6,
                },
                water,
            )
            .without_shadows(),
            Drop {
                vel: spray * speed,
                t: 0.0,
            },
        ));
    }
}

/// Whether `target` doesn't see `shooter` coming: not in a fight or hunting, and the shooter
/// not in their sight (by the light on them).
pub(crate) fn unseen(world: &World, target: Entity, shooter: Entity) -> bool {
    if world
        .get::<NpcBrain>(target)
        .is_some_and(|b| matches!(b.alert, AlertLevel::Combat | AlertLevel::Searching))
    {
        return false;
    }
    if engine_rpg::takedowns::senseless(world, target) {
        return true;
    }
    let Some(p) = world.get::<Transform>(shooter).map(|t| t.translation) else {
        return false;
    };
    let vis = crate::sneak::light_on(world, shooter);
    !crate::bodies::sees(world, target, shooter, p, vis, 2.0)
}

/// Whether `e` wears armour.
pub(crate) fn armoured(world: &World, e: Entity) -> bool {
    let (Some(bag), Some(records)) = (
        world.get::<Belongings>(e),
        world.get_resource::<RpgRecords>(),
    ) else {
        return false;
    };
    bag.worn(records).any(|(_, d)| d.armour.is_some())
}

/// The arrow `e` strikes the body `b` at `at`: the blow, judged where a module judges blows,
/// and the arrow stays in the body.
fn hit_body(world: &mut World, e: Entity, f: &InFlight, b: Entity, at: DVec3, dir: Vec3) {
    let shot = f.shot;
    let dead = crate::bodies::body(world, b) == Some("dead");
    if !dead {
        let unseen = unseen(world, b, f.shooter);
        let mut amount = if unseen {
            shot.damage_unseen
        } else {
            shot.damage
        };
        if shot.armour_ignored > 0.0 && armoured(world, b) {
            amount *= 1.0 + shot.armour_ignored;
        }
        let kind = if shot.bleeds {
            DamageKind::Slash
        } else {
            DamageKind::Pierce
        };
        let blow = DamageEvent {
            target: b,
            amount,
            kind,
            point: at,
            impulse: dir * (1.0 + shot.speed_mps * 0.02),
            source: Some(f.shooter),
        };
        if world.contains_resource::<MeleeJudge>() {
            world.write_message(MeleeContact {
                blow,
                item: ItemClass::Bow,
                off_hand: false,
                entry: Some(at),
                edge_dir: Some(dir),
                bone: None,
            });
        } else {
            world.write_message(blow);
        }
        match shot.kind {
            ArrowKind::Fire => {
                world.write_message(DamageEvent {
                    target: b,
                    amount: 4.0,
                    kind: DamageKind::Fire,
                    point: at,
                    impulse: Vec3::ZERO,
                    source: Some(f.shooter),
                });
            }
            ArrowKind::Water => {
                world.write_message(Douse {
                    at,
                    radius: 0.6,
                    water_kg: 0.35,
                    velocity: dir * 3.0,
                    source: Some(f.shooter),
                });
            }
            _ => {}
        }
        if world.get::<engine_rpg::Skills>(f.shooter).is_some() {
            let far = at.distance(f.from) as f32;
            let xp = (1.0 + far / 15.0) * if unseen { 2.0 } else { 1.0 };
            let name = world
                .get::<Name>(b)
                .map_or("someone".to_string(), |n| n.as_str().to_string());
            world.write_message(SkillUse::new(f.shooter, "bows", xp).on(name));
        }
        world.write_message(StoryEvent {
            kind: "arrow_struck".into(),
            actor: Some(f.shooter),
            target: Some(b),
            item: shot.kind.item().into(),
            amount: f64::from(amount),
            ..Default::default()
        });
    }
    let quiet = if shot.kind == ArrowKind::Whistling {
        shot.heard_m
    } else {
        shot.heard_m * 0.5
    };
    world.write_message(NoiseEvent {
        position: at,
        radius: quiet,
        source: None,
    });
    if shot.kind == ArrowKind::Water {
        burst(world, at, dir, f.shooter);
        world.entity_mut(e).despawn();
        return;
    }
    // In it, and following it.
    let tip = at + dir.as_dvec3() * 0.12;
    let (bp, br) = world
        .get::<Transform>(b)
        .map_or((at, Quat::IDENTITY), |t| (t.translation, t.rotation));
    let rot = Quat::from_rotation_arc(Vec3::Y, dir);
    let local = (br.inverse() * (tip - bp).as_vec3(), br.inverse() * rot);
    stick(world, e, f, Some(b), tip, rot, local, true);
}

/// The arrow `e` strikes a thing (or the ground) at `at`.
#[allow(clippy::too_many_arguments)]
fn hit_thing(
    world: &mut World,
    e: Entity,
    f: &InFlight,
    thing: Option<Entity>,
    at: DVec3,
    dir: Vec3,
    n: Vec3,
    hard: bool,
    sink_m: f64,
) {
    let shot = f.shot;
    let kind = shot.kind;
    heard(world, at, shot.heard_m * if hard { 1.6 } else { 1.0 }, kind);
    match kind {
        ArrowKind::Water => {
            burst(world, at, dir, f.shooter);
            world.entity_mut(e).despawn();
            return;
        }
        ArrowKind::Fire => {
            world.write_message(IgniteRequest {
                position: at,
                radius: 0.45,
                temperature_c: 750.0,
                source: Some(f.shooter),
            });
            let lamps: Vec<Entity> = world
                .query::<(Entity, &Lamp)>()
                .iter(world)
                .filter(|(_, l)| !l.lit && !l.broken)
                .map(|(e, _)| e)
                .collect();
            for l in lamps {
                if crate::lamps::flame_at(world, l).is_some_and(|p| p.distance(at) < FIRE_LIGHTS_M)
                {
                    crate::lamps::relight(world, l, Some(f.shooter));
                }
            }
            vfx(
                world,
                json!({"kind": "scorch", "position": [at.x, at.y, at.z],
                       "normal": [n.x, n.y, n.z], "radius": 0.14, "life": 240.0}),
            );
        }
        _ => {}
    }
    if thing.is_some_and(|t| world.get::<Butt>(t).is_some()) {
        world.write_message(StoryEvent {
            kind: "butt_struck".into(),
            actor: Some(f.shooter),
            target: thing,
            item: kind.item().into(),
            ..Default::default()
        });
    }
    if hard {
        chip(world, at, n, 0.04);
        // Half break on stone; the rest glance off and lie where they fall.
        let breaks = (e.to_bits() ^ (f.t.to_bits() as u64))
            .count_ones()
            .is_multiple_of(2);
        if breaks && kind != ArrowKind::Fire {
            world.entity_mut(e).despawn();
            return;
        }
        let along = dir.with_y(0.0).normalize_or(Vec3::X);
        let rot = Quat::from_rotation_arc(Vec3::Y, along);
        let tip = at + n.as_dvec3() * 0.012 + along.as_dvec3() * 0.3;
        stick(
            world,
            e,
            f,
            None,
            tip,
            rot,
            (Vec3::ZERO, Quat::IDENTITY),
            true,
        );
        return;
    }
    let tip = at + dir.as_dvec3() * sink_m;
    let rot = Quat::from_rotation_arc(Vec3::Y, dir);
    stick(
        world,
        e,
        f,
        None,
        tip,
        rot,
        (Vec3::ZERO, Quat::IDENTITY),
        true,
    );
}

/// The arrow comes to rest at `tip`, turned `rot` (in `body` if any, at `local` in its frame).
#[allow(clippy::too_many_arguments)]
fn stick(
    world: &mut World,
    e: Entity,
    f: &InFlight,
    body: Option<Entity>,
    tip: DVec3,
    rot: Quat,
    local: (Vec3, Quat),
    takeable: bool,
) {
    let kind = f.shot.kind;
    let burning = kind == ArrowKind::Fire;
    let mut ew = world.entity_mut(e);
    ew.remove::<InFlight>();
    ew.insert(StuckArrow {
        kind,
        t: 0.0,
        body,
        local,
        takeable,
        burning,
    });
    ew.insert(Interactable {
        // The use point halfway down the shaft.
        offset: Vec3::new(0.0, -0.4, 0.0),
        enabled: takeable && !burning,
        ..Interactable::new("Take the arrow").reach(1.8)
    });
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.translation = tip;
        t.rotation = rot;
    }
    let streak: Vec<Entity> = world
        .query_filtered::<(Entity, &ChildOf), With<Streak>>()
        .iter(world)
        .filter(|(_, c)| c.parent() == e)
        .map(|(s, _)| s)
        .collect();
    for s in streak {
        world.entity_mut(s).despawn();
    }
}

/// Arrows at rest follow the bodies they are in, burn out, and go in time; drops fall
/// (`Update`).
fn lie(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    if dt <= 0.0 {
        return;
    }
    let stuck: Vec<(Entity, StuckArrow)> = world
        .query::<(Entity, &StuckArrow)>()
        .iter(world)
        .map(|(e, s)| (e, *s))
        .collect();
    let mut by_age: Vec<(Entity, f32)> = Vec::new();
    for (e, mut s) in stuck {
        s.t += dt;
        let life = if s.body.is_some() {
            BODY_STUCK_S
        } else {
            STUCK_S
        };
        if s.t > life {
            world.entity_mut(e).despawn();
            continue;
        }
        if let Some(b) = s.body {
            match world
                .get::<Transform>(b)
                .map(|t| (t.translation, t.rotation))
            {
                Some((bp, br)) => {
                    if let Some(mut t) = world.get_mut::<Transform>(e) {
                        t.translation = bp + (br * s.local.0).as_dvec3();
                        t.rotation = br * s.local.1;
                    }
                }
                None => {
                    world.entity_mut(e).despawn();
                    continue;
                }
            }
        }
        if s.burning && s.t > FIRE_BURNS_S {
            s.burning = false;
            // Burnt through: nothing left to take back.
            s.takeable = false;
            let flames: Vec<Entity> = world
                .query_filtered::<(Entity, &ChildOf), With<ArrowFlame>>()
                .iter(world)
                .filter(|(_, c)| c.parent() == e)
                .map(|(f, _)| f)
                .collect();
            for f in flames {
                world.entity_mut(f).despawn();
            }
            if let Some(mut i) = world.get_mut::<Interactable>(e) {
                i.enabled = false;
            }
        }
        world.entity_mut(e).insert(s);
        by_age.push((e, s.t));
    }
    if by_age.len() > STUCK_MAX {
        by_age.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (e, _) in by_age.iter().take(by_age.len() - STUCK_MAX) {
            world.entity_mut(*e).despawn();
        }
    }
    let drops: Vec<(Entity, Drop)> = world
        .query::<(Entity, &Drop)>()
        .iter(world)
        .map(|(e, d)| (e, *d))
        .collect();
    for (e, mut d) in drops {
        d.t += dt;
        if d.t > 0.7 {
            world.entity_mut(e).despawn();
            continue;
        }
        d.vel.y -= 9.81 * dt;
        if let Some(mut t) = world.get_mut::<Transform>(e) {
            t.translation += (d.vel * dt).as_dvec3();
        }
        world.entity_mut(e).insert(d);
    }
}

/// Taking arrows back: the one used and any others beside it (`Update`).
fn take_back(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let uses: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    for u in uses {
        let Some(s) = world.get::<StuckArrow>(u.target).copied() else {
            continue;
        };
        if !s.takeable || s.burning {
            continue;
        }
        let Some(at) = world.get::<Transform>(u.target).map(|t| t.translation) else {
            continue;
        };
        let cluster: Vec<(Entity, ArrowKind)> = world
            .query::<(Entity, &StuckArrow, &Transform)>()
            .iter(world)
            .filter(|(_, o, t)| {
                o.takeable && !o.burning && o.body == s.body && t.translation.distance(at) < 0.8
            })
            .map(|(e, o, _)| (e, o.kind))
            .collect();
        let n = cluster.len();
        world.resource_scope(|world, records: Mut<RpgRecords>| {
            if let Some(mut bag) = world.get_mut::<Belongings>(u.actor) {
                for (_, k) in &cluster {
                    let _ = bag.add(&records, k.item(), 1, None);
                }
            }
        });
        for (e, _) in cluster {
            world.entity_mut(e).despawn();
        }
        let text = if n == 1 {
            "Back in the quiver.".to_string()
        } else {
            format!("{n} back in the quiver.")
        };
        note(world, ToastKind::Good, "Arrows taken", &text);
    }
}

// ---------------------------------------------------------------- the reticle

pub fn build_aim(world: &mut World, _args: &Value) -> Result<Entity, String> {
    let ring = El::new()
        .id("rpg_aim_ring")
        .paint("gilt_reticle")
        .attach(
            "GiltReticle",
            &engine_ui::gilt::GiltReticle {
                spread: RING_SLACK_PX,
                tone: 0,
                fill: -1.0,
            },
        )
        .with_style(|s| s.size(AIM_BOX_PX, AIM_BOX_PX).pick(Pick::Ignore))
        .pick_ignore();
    let aim = El::new()
        .id("rpg_aim")
        .class("col")
        .with_style(|s| {
            s.align_items(Align::Center)
                .gap(0.0)
                .opacity(0.0)
                .transition(0.15)
        })
        .child(
            El::new()
                .with_style(|s| {
                    s.size(AIM_BOX_PX, AIM_BOX_PX)
                        .row()
                        .align_items(Align::Center)
                        .justify(Justify::Center)
                })
                .child(ring)
                .pick_ignore(),
        )
        .child(
            El::text("")
                .id("rpg_aim_words")
                .text_style(|t| t.nowrap().caps(0.16).shadow())
                .with_style(|s| {
                    s.font_size(13.0)
                        .font_family(BOOK_FONT)
                        .color(Color::hexa(0xdcc48ee8))
                })
                .pick_ignore(),
        )
        .pick_ignore();
    // The ring's middle on the view's middle.
    let layer = El::new()
        .with_style(|s| {
            s.position(Position::Absolute)
                .left(0.0)
                .right(0.0)
                .top(Val::Percent(50.0))
                .row()
                .justify(Justify::Center)
                .translate([0.0, -AIM_BOX_PX * 0.5])
                .pick(Pick::Ignore)
        })
        .child(aim);
    let sp = screens::spawn_screen(
        world,
        Screen {
            key: AIM_SCREEN.into(),
            modal: false,
            layer: 4,
            closable: false,
            ..Default::default()
        },
        &El::new()
            .with_style(|s| s.fill_parent().pick(Pick::Ignore))
            .child(layer),
    )?;
    sp.root.ok_or_else(|| "the aim is empty".into())
}

/// The reticle while the bow is drawn or aimed, or the gun aimed or loading, the view behind
/// the hero (`Update`).
fn reticle(world: &mut World) {
    if !world.contains_resource::<ScreenRegistry>() {
        return;
    }
    let Some(h) = hero(world) else { return };
    let d = *world.resource::<Draw>();
    let behind = match (camera(world), bow_hand(world, h)) {
        (Some((_, cf)), Some((_, hf))) => cf.with_y(0.0).normalize_or_zero().dot(hf) > 0.5,
        _ => false,
    };
    let archer = archery::archer_of(world, h);
    let gun = crate::guns::sight(world, h);
    let bow_shown =
        world.resource::<Arms>().out && archer.is_some() && (d.held_s.is_some() || d.aiming);
    let shown = (bow_shown || gun.is_some()) && behind && playing(world);
    let root = match screens::find_screen(world, AIM_SCREEN) {
        Some(r) => r,
        None if !shown => return,
        None => match screens::show(world, AIM_SCREEN, &json!({})) {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("aim: {e}");
                return;
            }
        },
    };
    let find = |world: &World, id: &str| screens::find_in(world, root, id);
    if let Some(e) = find(world, "rpg_aim")
        && let Some(mut n) = world.get_mut::<Node>(e)
    {
        let want = if shown { 1.0 } else { 0.0 };
        if n.style.opacity != Some(want) {
            n.style.opacity = Some(want);
        }
    }
    if !shown {
        return;
    }
    let (size, tone, fill, (wy, wp), words) = if let Some((px, hex, wander, words)) = gun {
        // The gun's sight: loading fills a gold arc round the ring.
        let g = world.get_resource::<crate::guns::Gun>();
        let fill = g
            .and_then(|g| g.loading.map(|left| 1.0 - left / g.load_s.max(0.1)))
            .map_or(-1.0, |f| f.clamp(0.0, 1.0));
        let tone = if fill >= 0.0 {
            3
        } else if hex == 0xf2d27ae8 {
            1
        } else {
            0
        };
        (px, tone, fill, wander, words)
    } else {
        let Some(archer) = archer else {
            return;
        };
        let frac = d
            .held_s
            .map_or(0.0, |s| archery::draw_frac(s, archer.draw_s));
        let shaking = d.full_s > archery::steady_s(archer.steady_aim);
        let size = RING_SLACK_PX + (RING_FULL_PX - RING_SLACK_PX) * frac;
        let tone = if shaking {
            2
        } else if frac >= 1.0 {
            1
        } else {
            0
        };
        // Called shot: the arrow goes where the mark is, so the ring doesn't wander.
        let wander = if archer.called_shot {
            (0.0, 0.0)
        } else {
            d.wander
        };
        let count = archery::quiver(world, h)
            .iter()
            .find(|(k, _)| *k == d.kind)
            .map_or(0, |(_, n)| *n);
        (
            size,
            tone,
            -1.0,
            wander,
            format!("{}  {}", d.kind.label(), count),
        )
    };
    if let Some(e) = find(world, "rpg_aim_ring") {
        let want = engine_ui::gilt::GiltReticle {
            spread: size,
            tone,
            fill,
        };
        if let Some(mut g) = world.get_mut::<engine_ui::gilt::GiltReticle>(e)
            && *g != want
        {
            *g = want;
        }
        if let Some(mut n) = world.get_mut::<Node>(e) {
            let shift = Some([wy * AIM_PX_PER_DEG, -wp * AIM_PX_PER_DEG]);
            if n.style.translate != shift {
                n.style.translate = shift;
            }
        }
    }
    if let Some(e) = find(world, "rpg_aim_words")
        && let Some(mut t) = world.get_mut::<Text>(e)
        && t.text != words
    {
        t.text = words;
    }
}

// ---------------------------------------------------------------- the butt

/// The straw butt on its stand in the farm's yard (world frame, after the farm is moved to
/// its site).
pub fn build(world: &mut World) {
    let site = world
        .get_resource::<crate::stage::Site>()
        .copied()
        .unwrap_or_default();
    butt(world, site.at(BUTT_AT), BUTT_FACING);
}

/// A straw butt with its feet at `feet`, its face looking along `facing`: a round boss of
/// bound straw with a painted face, leaning back on a stand of three legs.
pub fn butt(world: &mut World, feet: DVec3, facing: Vec3) -> Entity {
    let flat = facing.with_y(0.0).normalize_or(Vec3::Z);
    let lean = 12f32.to_radians();
    let normal = (flat * lean.cos() + Vec3::Y * lean.sin()).normalize();
    let mid = feet + DVec3::Y * BUTT_MID_Y;
    let rot = Quat::from_rotation_arc(Vec3::Y, normal);
    let t = Transform::from_translation(mid).with_rotation(rot);
    let straw = StandardMaterial::hex(0xc9ad6a).with_roughness(1.0);
    let boss = world
        .spawn((
            Name::new("Archery butt"),
            t,
            GlobalTransform::from(t),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: BUTT_R,
                    height: BUTT_THICK,
                    segments: 32,
                },
                straw,
            ),
            RigidBody::fixed(),
            Collider::cuboid(Vec3::new(BUTT_R * 0.9, BUTT_THICK * 0.5, BUTT_R * 0.9)),
            Combustible {
                fuel_kg: 9.0,
                moisture: 0.08,
                ignition_c: 260.0,
                ..Default::default()
            },
            Butt,
        ))
        .id();
    // The painted face: white, black, blue, red and gold rings, each a little proud of the
    // last; and the cords that bind the straw round the rim.
    let rings = [
        (0.58, 0xe8e4d8),
        (0.47, 0x2a2a2a),
        (0.36, 0x3f6fb0),
        (0.25, 0xb8352c),
        (0.13, 0xe1b93a),
    ];
    for (i, (r, c)) in rings.into_iter().enumerate() {
        let lt = Transform::from_translation(DVec3::new(
            0.0,
            f64::from(BUTT_THICK) * 0.5 + 0.002 + i as f64 * 0.0015,
            0.0,
        ));
        world.spawn((
            lt,
            GlobalTransform::default(),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: r,
                    height: 0.003,
                    segments: 40,
                },
                StandardMaterial::hex(c).with_roughness(0.85),
            ),
            ChildOf(boss),
        ));
    }
    for y in [-0.09f64, 0.09] {
        let lt = Transform::from_translation(DVec3::new(0.0, y, 0.0));
        world.spawn((
            lt,
            GlobalTransform::default(),
            MeshRenderer::new(
                Shape::Torus {
                    radius: BUTT_R,
                    tube: 0.012,
                    segments: 40,
                },
                StandardMaterial::hex(0x6b5534).with_roughness(0.9),
            ),
            ChildOf(boss),
        ));
    }
    // The stand: two front legs either side, one behind propping it back.
    let wood = StandardMaterial::hex(0x6e5236).with_roughness(0.8);
    let side = flat.cross(Vec3::Y).normalize_or(Vec3::X);
    let leg = |world: &mut World, a: DVec3, b: DVec3| {
        let d = (b - a).as_vec3();
        let t = Transform::from_translation((a + b) * 0.5)
            .with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize_or(Vec3::Y)));
        world.spawn((
            Name::new("butt stand"),
            t,
            GlobalTransform::from(t),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: 0.035,
                    height: d.length(),
                    segments: 8,
                },
                wood,
            ),
        ));
    };
    let behind = -flat.as_dvec3();
    for s in [-1.0f64, 1.0] {
        let top = mid + (side.as_dvec3() * 0.42 * s) + behind * 0.2 + DVec3::Y * 0.25;
        let foot = feet + side.as_dvec3() * 0.55 * s + flat.as_dvec3() * 0.25;
        leg(world, foot, top);
    }
    let top = mid + behind * 0.22 + DVec3::Y * 0.35;
    let foot = feet + behind * 1.05;
    leg(world, foot, top);
    boss
}

// ---------------------------------------------------------------- the API

fn point(v: &Value) -> Option<DVec3> {
    let a = v.as_array()?;
    Some(DVec3::new(
        a.first()?.as_f64()?,
        a.get(1)?.as_f64()?,
        a.get(2)?.as_f64()?,
    ))
}

/// Looses an arrow now (`rpg.shoot`): out comes the bow if it was away.
fn shoot(world: &mut World, args: &Value) -> Result<Value, String> {
    let h = hero(world).ok_or("no hero")?;
    let archer = archery::archer_of(world, h).ok_or("no bow in hand")?;
    world.resource_mut::<Arms>().out = true;
    let kind = match args.get("kind").and_then(Value::as_str) {
        Some(k) => ArrowKind::of(k).ok_or_else(|| format!("no arrow '{k}'"))?,
        None => world.resource::<Draw>().kind,
    };
    let frac = args.get("draw").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    let held = args
        .get("held_full_s")
        .and_then(Value::as_f64)
        .unwrap_or(0.0) as f32;
    let before = world.resource::<AimAt>().0;
    if let Some(p) = args.get("at").and_then(point) {
        world.resource_mut::<AimAt>().0 = Some(p);
    }
    let wander = if args.get("steady").and_then(Value::as_bool).unwrap_or(true) {
        (0.0, 0.0)
    } else {
        world.resource::<Draw>().wander
    };
    if world.resource::<Draw>().held_s.is_some() {
        trigger(world, h, "loose");
        let mut d = world.resource_mut::<Draw>();
        d.held_s = None;
        d.full_s = 0.0;
        d.rest_s = LOOSE_REST_S;
    }
    let out = loose_now(world, h, &archer, kind, frac, held, false, wander);
    world.resource_mut::<AimAt>().0 = before;
    world.resource_mut::<Draw>().kind = kind;
    Ok(out)
}

pub fn register(app: &mut App) {
    app.init_resource::<Arms>()
        .init_resource::<Draw>()
        .init_resource::<AimAt>()
        .init_resource::<KeepView>()
        .add_message::<ProjectileTrace>()
        .add_message::<Douse>()
        .add_message::<IgniteRequest>()
        .add_message::<MeleeContact>()
        .add_message::<DamageEvent>()
        .add_message::<NoiseEvent>()
        .add_message::<StoryEvent>()
        .add_message::<AnimationTrigger>()
        .add_systems(
            Update,
            (
                arms_keys,
                show_arms,
                crate::guns::gun,
                bow,
                fly,
                lie,
                take_back,
                reticle,
            )
                .chain(),
        )
        .add_systems(
            FixedUpdate,
            bow_not_blade
                .after(MovementSet::Intent)
                .before(MovementSet::Act),
        );
    if let Some(mut reg) = app.world.get_resource_mut::<ScreenRegistry>() {
        reg.add(
            AIM_SCREEN,
            "The bow's reticle: the ring closing as the string comes back, the arrow nocked.",
            "{}",
            build_aim,
        );
    }
    app.register_api(
        "rpg.arms",
        "The hero's weapons in hand or put away: {out?: bool} -> {out, props, loadout}.",
        r#"{"out": true}"#,
        |world, args: Value| {
            if let Some(o) = args.get("out").and_then(Value::as_bool) {
                world.resource_mut::<Arms>().out = o;
                show_arms(world);
            }
            let a = world.resource::<Arms>().clone();
            Ok(json!({"out": a.out, "props": a.props.len(),
                      "loadout": a.made_for.map(|l| format!("{:?}/{:?}", l.main, l.off))}))
        },
    );
    app.register_api(
        "rpg.aim",
        "Holds the bow's aim on a point instead of the view's middle: {at: [x, y, z] | null}.",
        r#"{"at": [110.0, 1.2, -30.0]}"#,
        |world, args: Value| {
            let at = args.get("at").and_then(point);
            world.resource_mut::<AimAt>().0 = at;
            Ok(json!({"at": at.map(|p| [p.x, p.y, p.z])}))
        },
    );
    app.register_api(
        "rpg.shoot",
        "Looses an arrow from the bow in the hero's hand now (wiki combat.md): {kind? (arrow | \
         bodkin_arrow | broadhead_arrow | water_arrow | fire_arrow | whistling_arrow), draw? \
         (0..1, default 1), at? [x, y, z] (else the held aim or the view's middle), steady? \
         (default true: no wander)} -> {ok, arrows, kind, from, at, shot}.",
        r#"{"kind": "arrow", "at": [110.0, 1.2, -30.0]}"#,
        |world, args: Value| shoot(world, &args),
    );
    app.register_api(
        "rpg.arrows",
        "The arrows flying and lying about: [{kind, at, flying, in?, takeable, burning}].",
        "{}",
        |world, _args: Value| {
            let mut out = Vec::new();
            let mut q =
                world.query::<(Entity, &Transform, Option<&InFlight>, Option<&StuckArrow>)>();
            for (_, t, f, s) in q.iter(world) {
                let p = t.translation;
                if let Some(f) = f {
                    out.push(json!({"kind": f.shot.kind.item(), "at": [p.x, p.y, p.z],
                                    "flying": true}));
                } else if let Some(s) = s {
                    out.push(json!({"kind": s.kind.item(), "at": [p.x, p.y, p.z],
                                    "flying": false, "in": s.body.map(|b| b.to_bits()),
                                    "takeable": s.takeable, "burning": s.burning}));
                }
            }
            Ok(json!(out))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> World {
        let mut w = World::new();
        w.init_resource::<Messages<ProjectileTrace>>();
        w.init_resource::<Messages<DamageEvent>>();
        w.init_resource::<Messages<NoiseEvent>>();
        w.init_resource::<Messages<StoryEvent>>();
        w.init_resource::<Messages<Douse>>();
        w.init_resource::<Messages<IgniteRequest>>();
        w.init_resource::<Messages<MeleeContact>>();
        w.init_resource::<Messages<SkillUse>>();
        w
    }

    fn shot(kind: ArrowKind) -> Loosed {
        let archer = Archer {
            bow_damage: 24.0,
            range_m: 80.0,
            draw_s: 0.8,
            perception: 5,
            bows: 20,
            ..Default::default()
        };
        archery::loose(&archer, kind, 1.0, 0.0, false)
    }

    fn loose_at(w: &mut World, kind: ArrowKind, from: DVec3, dir: Vec3) -> Entity {
        let shooter = w.spawn(Transform::from_translation(from)).id();
        let s = shot(kind);
        let e = spawn_arrow(w, kind, from, dir);
        w.entity_mut(e).insert(InFlight {
            vel: dir.as_dvec3() * f64::from(s.speed_mps),
            gravity: 0.0,
            shot: s,
            shooter,
            from,
            t: 0.0,
            bounces: 0,
            passed: None,
        });
        e
    }

    #[test]
    fn paths_and_bodies_meet_where_they_come_nearest() {
        let (d, s) = nearest(
            DVec3::new(0.0, 1.0, 0.0),
            DVec3::new(0.0, 1.0, -10.0),
            DVec3::new(0.2, 0.0, -5.0),
            DVec3::new(0.2, 1.8, -5.0),
        );
        assert!((d - 0.2).abs() < 1e-9 && (s - 0.5).abs() < 1e-9, "{d} {s}");
        // Out to point blank the arrow is lifted to fall on the mark; no further beyond it.
        let near = lift_m(DVec3::ZERO, DVec3::new(0.0, 0.0, -20.0), 55.0, 9.81, 26.0);
        let far = lift_m(DVec3::ZERO, DVec3::new(0.0, 0.0, -60.0), 55.0, 9.81, 26.0);
        assert!((near - 0.5 * 9.81 * (20.0f64 / 55.0).powi(2)).abs() < 1e-9);
        assert!((far - 0.5 * 9.81 * (26.0f64 / 55.0).powi(2)).abs() < 1e-9);
        assert!(surface_take("Stone").0);
        assert!(surface_take("straw").1 > surface_take("wood").1);
        let q = [
            (ArrowKind::Plain, 3),
            (ArrowKind::Water, 2),
            (ArrowKind::Fire, 1),
        ];
        assert_eq!(choose(&q, ArrowKind::Water, 1), Some(ArrowKind::Fire));
        assert_eq!(choose(&q, ArrowKind::Plain, -1), Some(ArrowKind::Fire));
        assert_eq!(choose(&q, ArrowKind::Bodkin, 0), Some(ArrowKind::Plain));
        assert_eq!(choose(&[], ArrowKind::Plain, 0), None);
        let (a, b) = wander(1.0, 2.0);
        assert!(a.abs() <= 2.0 && b.abs() <= 2.0);
    }

    #[test]
    fn an_arrow_strikes_the_body_in_its_way_and_stays_in_it() {
        let mut w = world();
        let body = w
            .spawn((
                Person {
                    id: "target".into(),
                },
                Transform::from_xyz(0.1, 0.0, -12.0),
            ))
            .id();
        let a = loose_at(
            &mut w,
            ArrowKind::Bodkin,
            DVec3::new(0.0, 1.3, 0.0),
            Vec3::NEG_Z,
        );
        for _ in 0..30 {
            fly_by(&mut w, 1.0 / 30.0);
        }
        let s = w.get::<StuckArrow>(a).copied().expect("the arrow stopped");
        assert_eq!(s.body, Some(body));
        assert!(w.get::<InFlight>(a).is_none());
        let hits: Vec<DamageEvent> = w.resource_mut::<Messages<DamageEvent>>().drain().collect();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].target, body);
        assert_eq!(hits[0].kind, DamageKind::Pierce);
        assert!(hits[0].amount >= 24.0, "{}", hits[0].amount);
        // It follows the body.
        w.entity_mut(body)
            .insert(Transform::from_xyz(3.1, 0.0, -12.0));
        lie_by(&mut w);
        let p = w.get::<Transform>(a).unwrap().translation;
        assert!((p.x - 3.0).abs() < 0.2, "{p}");
    }

    #[test]
    fn a_water_arrow_puts_out_the_lamp_it_passes_and_a_fire_arrow_lights_it() {
        let mut w = world();
        let lamp = w
            .spawn((
                Lamp {
                    lit: true,
                    flame: Vec3::ZERO,
                    ..Lamp::lantern()
                },
                Transform::from_xyz(0.0, 2.0, -6.0),
                GlobalTransform::from(Transform::from_xyz(0.0, 2.0, -6.0)),
            ))
            .id();
        let a = loose_at(
            &mut w,
            ArrowKind::Water,
            DVec3::new(0.05, 2.0, 0.0),
            Vec3::NEG_Z,
        );
        for _ in 0..20 {
            fly_by(&mut w, 1.0 / 30.0);
        }
        assert!(!w.get::<Lamp>(lamp).unwrap().lit, "doused");
        assert!(w.get_entity(a).is_err(), "the bulb burst");
        let f = loose_at(
            &mut w,
            ArrowKind::Fire,
            DVec3::new(-0.05, 2.0, 0.0),
            Vec3::NEG_Z,
        );
        for _ in 0..20 {
            fly_by(&mut w, 1.0 / 30.0);
        }
        assert!(w.get::<Lamp>(lamp).unwrap().lit, "lit again");
        // Through the flame and on: still flying or come down beyond.
        assert!(w.get_entity(f).is_ok());
    }

    #[test]
    fn an_arrow_comes_to_rest_in_the_ground_and_can_be_taken_back() {
        let mut w = world();
        w.insert_resource(Ground::default());
        let a = loose_at(
            &mut w,
            ArrowKind::Plain,
            DVec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, -0.3, -1.0).normalize(),
        );
        for _ in 0..30 {
            fly_by(&mut w, 1.0 / 30.0);
        }
        let s = w.get::<StuckArrow>(a).copied().expect("in the ground");
        assert!(s.takeable && s.body.is_none());
        let p = w.get::<Transform>(a).unwrap().translation;
        assert!(p.y < 0.0 && p.y > -0.2, "the point in the earth: {p}");
        assert!(w.get::<Interactable>(a).is_some_and(|i| i.enabled));
    }

    /// The arrows at rest a frame on.
    fn lie_by(w: &mut World) {
        let stuck: Vec<(Entity, StuckArrow)> = w
            .query::<(Entity, &StuckArrow)>()
            .iter(w)
            .map(|(e, s)| (e, *s))
            .collect();
        for (e, s) in stuck {
            if let Some(b) = s.body
                && let Some((bp, br)) = w.get::<Transform>(b).map(|t| (t.translation, t.rotation))
                && let Some(mut t) = w.get_mut::<Transform>(e)
            {
                t.translation = bp + (br * s.local.0).as_dvec3();
                t.rotation = br * s.local.1;
            }
        }
    }
}
