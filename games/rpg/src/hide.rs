//! Hiding places for the hero (wiki play/stealth.md, "Awareness": out of sight is out of mind,
//! until someone looks where you are).
//!
//! * **In a box.** Crouched by a chest or a crate with nothing in it and room for a body (as
//!   one takes a body, [`crate::bodies::fits`]), the prompt says "Hide in the chest": the lid
//!   goes up with the hands (the animation's `open_chest`, the lid on its hinges, lids.rs), the
//!   hero steps over the rim and ducks down inside, and the lid drops shut over them.
//! * **In the hay.** Crouched by a hay heap ([`Hay`]: Halfbell's stable has one): "Burrow into
//!   the hay": down on hands and knees, flat (the animation's prone), and crawling in head first
//!   until the hay closes over them.
//! * **Unseen.** Hidden, nobody's eyes make the hero out: the NPC module's notice looks for the
//!   bodies that carry the world's focus mark, which the hero carries for it ([`HERO_FOCUS`])
//!   but not while hidden; the game's own eyes (a guard who knows the hero's face, a body found
//!   beside them) pass over them; their footsteps carry nowhere and the torch is put out and
//!   away. A dog's nose and a horse's still find them (dogs.rs, uneasy.rs).
//! * **Seen going in.** Whoever had the hero in plain view as they went in, or nearly made them
//!   out ([`SAW_LEVEL`], within [`SAW_M`] and [`SAW_S`]), comes straight to that place and
//!   looks in it ("Into the chest, were you?").
//! * **Found.** A searcher going round the hiding places (searches.rs: one whose search came to
//!   nothing, one sent to look) finds the hero when the lid comes up or the fork goes into the
//!   hay: the hero is out beside it at once, the searcher knows them ("Got you!"), and stays
//!   watchful.
//! * **Out.** E again ("Climb out", "Crawl out"): the lid lifted from inside and out over the
//!   rim, or crawling back out of the hay and up.
//! * No saving while hidden (the save says why); a load takes the hero out first.
//!
//! Story events `hid` (actor the hero, target the place, item `chest`, `crate` or `hay`),
//! `came_out` (the same), and `found_hiding` (actor the finder, target the hero, item the same).

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::animation::AnimationParams;
use engine::world::interact::{Interact, Interactable};
use engine::world::locomotion::{LocomotionMode, LocomotionState};
use engine::world::physics::CharacterController;
use engine::world::{MoveIntent, SimulationFocus, StoryEvent};
use engine_anim::attach::BoneAttachment;
use engine_anim::build::humanoid::{LID_LET_GO, LID_LIFT_FROM, PRONE_SECS, PRONED};
use engine_movement::mover::Mover;
use engine_movement::player::PlayerControlled;
use engine_npc::notice::{Notices, Stage, Suspect};
use engine_rpg::ItemContainer;
use engine_ui::screens::ScreenRegistry;
use engine_ui::toast::{self, ToastKind};

use crate::builder::FurnitureLook;
use crate::flow::hero;

/// The hero's focus mark, below the camera's (10), so the world's grids keep to the camera.
pub const HERO_FOCUS: i32 = 1;
/// Crouched this near a box's side or the hay's edge, it is offered, m (flat).
pub const REACH_M: f64 = 1.0;
/// Climbing in starts once the lid has fallen back open, s into the hands' heave.
const CLIMB_FROM: f32 = LID_LET_GO + 0.3;
/// Over the rim, s; ducking down inside, s.
const OVER_S: f32 = 0.55;
const DUCK_S: f32 = 0.7;
/// The feet this far under the rim once down inside (the crouched head under it), m.
const DUCK_M: f64 = 1.25;
/// Lifted from inside: the lid starts this far into its heave (it is up [`LID_UP_S`] later).
const LID_FROM_INSIDE: f32 = LID_LIFT_FROM - 0.05;
const LID_UP_S: f32 = LID_LET_GO + 0.3 - LID_FROM_INSIDE;
/// Hidden, the camera's pivot is kept this far over the place's top, m, and moves there at this
/// rate, 1/s.
const OVER_M: f64 = 0.6;
const CAMERA_RATE: f32 = 5.0;
/// Crawling into the hay and back out, m/s (the prone crawl's clip is 0.45).
const CRAWL: f32 = 0.6;
const BACK: f32 = 0.5;
/// Lying, the head is this far ahead of the feet spot and the feet this far behind (the
/// animation's prone pose), m.
const HEAD_AHEAD: f64 = 0.6;
const FEET_BEHIND: f64 = 1.35;
/// The body lies this high in the hay (its back), m over the floor.
const BODY_Y: f64 = 0.2;
/// Ones who had the hero in view this near as they went in come to look there, m; if they saw
/// them this lately (s) and made them out this far (a notice's level, 1 = known).
pub const SAW_M: f64 = 25.0;
pub const SAW_S: f64 = 3.0;
pub const SAW_LEVEL: f32 = 0.5;

/// A hay heap someone can burrow into: an ellipsoid, its radii the transform's scale (a unit
/// sphere scaled).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Hay;

/// What kind of hiding place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HideKind {
    /// A chest or a crate.
    Box,
    /// A hay heap.
    Hay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HidePhase {
    /// Going in.
    In,
    /// In, out of sight.
    Inside,
    /// Coming out.
    Out,
}

/// The hero in a hiding place: where, how far in, and what was put by to get there.
#[derive(Resource, Debug, Clone)]
pub struct Hiding {
    pub place: Entity,
    pub kind: HideKind,
    pub phase: HidePhase,
    /// Seconds into the phase.
    pub t: f32,
    /// Out of sight: the focus mark put by, the body drawn nowhere.
    pub unseen: bool,
    controller: Option<CharacterController>,
    drawn: Vec<Entity>,
    /// Where the hero was before going in and comes back out (feet), where inside (feet), and
    /// the way they face inside.
    outside: DVec3,
    inside: DVec3,
    face: Vec3,
    /// The box's rim (world y), and the floor under the place.
    rim: f64,
    floor: f64,
    /// The top of the place, its lid or the heap's crown (world y): the camera looks over it.
    top: f64,
    /// Climbing in from here (feet), once the lid is up.
    from: Option<DVec3>,
}

/// The prompt for hiding and coming out, kept at the place (or the hero inside it).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
struct HideSpot {
    offer: Option<(Entity, bool)>,
}

/// The place whose own prompt is put by while it is offered or hidden in, and whether it was on.
#[derive(Resource, Debug, Clone, Copy, Default)]
struct Muted(Option<(Entity, bool)>);

/// Whether the hero is in (or going into, or coming out of) a hiding place.
pub fn hiding(world: &World) -> bool {
    world.contains_resource::<Hiding>()
}

/// Whether `e` is the hero, out of sight in a hiding place.
pub fn unseen(world: &World, e: Entity) -> bool {
    world.get::<crate::Hero>(e).is_some()
        && world.get_resource::<Hiding>().is_some_and(|h| h.unseen)
}

/// The place the hero hides in now (going in or out too).
pub fn place(world: &World) -> Option<Entity> {
    world.get_resource::<Hiding>().map(|h| h.place)
}

/// The word for a hiding place: "chest", "crate" or "hay".
fn word(world: &World, place: Entity, kind: HideKind) -> &'static str {
    match kind {
        HideKind::Hay => "hay",
        HideKind::Box => match world.get::<FurnitureLook>(place).map(|f| f.kind) {
            Some(showcase::furniture::Kind::Crate) => "crate",
            _ => "chest",
        },
    }
}

fn feet_of(world: &World, h: Entity) -> Option<DVec3> {
    world
        .get::<Transform>(h)
        .map(|t| t.translation - DVec3::Y * 0.95)
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

fn note(world: &mut World, kind: ToastKind, title: &str, text: &str) {
    if world.contains_resource::<ScreenRegistry>() {
        let icon = if kind == ToastKind::Bad {
            "ui_search"
        } else {
            "ui_info"
        };
        toast::notify(world, kind, icon, title, text, 4.0);
    }
}

fn flat(v: DVec3) -> DVec3 {
    DVec3::new(v.x, 0.0, v.z)
}

/// A box the hero could hide in: it holds things (a chest or a crate), has room for a body,
/// opens (not locked) and is empty.
pub fn roomy(world: &World, e: Entity) -> bool {
    let Some(c) = world.get::<ItemContainer>(e) else {
        return false;
    };
    let empty = c.stacks.is_empty() && c.chits == 0 && (c.rolled || c.loot.is_none());
    let locked = c.lock > 0
        || world
            .get::<engine_rpg::thievery::Lock>(e)
            .is_some_and(|l| l.locked);
    empty && !locked && crate::bodies::fits(world, e)
}

/// A box's middle, rotation and size.
fn box_of(world: &World, e: Entity) -> Option<(DVec3, Quat, Vec3)> {
    let t = world.get::<Transform>(e)?;
    let size = crate::bodies::box_size(world, e)?;
    Some((t.translation, t.rotation, size))
}

/// The hay's middle, rotation and radii.
fn hay_of(world: &World, e: Entity) -> Option<(DVec3, Quat, Vec3)> {
    world.get::<Hay>(e)?;
    let t = world.get::<Transform>(e)?;
    Some((t.translation, t.rotation, t.scale.abs()))
}

/// The hay's radius (flat) along `dir` at height `y`, m.
fn hay_reach(c: DVec3, rot: Quat, r: Vec3, dir: DVec3, y: f64) -> f64 {
    let up = (y - c.y) / f64::from(r.y.max(0.05));
    let k = (1.0 - up * up).max(0.0).sqrt();
    let d = rot.inverse() * dir.as_vec3();
    let (rx, rz) = (
        (f64::from(r.x) * k).max(1e-3),
        (f64::from(r.z) * k).max(1e-3),
    );
    let s = (f64::from(d.x) / rx).powi(2) + (f64::from(d.z) / rz).powi(2);
    if s <= 1e-9 { 0.0 } else { 1.0 / s.sqrt() }
}

/// A hay heap's radius (flat) along `dir` at height `y` (its transform: a unit sphere scaled),
/// m.
pub fn hay_edge(t: &Transform, dir: DVec3, y: f64) -> f64 {
    hay_reach(t.translation, t.rotation, t.scale.abs(), dir, y)
}

/// How far `p` is outside a box's footprint (flat), m (0 inside).
fn box_gap(c: DVec3, rot: Quat, size: Vec3, p: DVec3) -> f64 {
    let local = rot.inverse() * (p - c).as_vec3();
    let dx = (local.x.abs() - size.x * 0.5).max(0.0);
    let dz = (local.z.abs() - size.z * 0.5).max(0.0);
    f64::from((dx * dx + dz * dz).sqrt())
}

/// The nearest hiding place the hero can get into from where they are.
fn choose(world: &mut World, h: Entity) -> Option<(Entity, HideKind)> {
    let me = feet_of(world, h)?;
    let mut best: Option<(f64, Entity, HideKind)> = None;
    let near: Vec<Entity> = {
        let mut q =
            world.query_filtered::<(Entity, &Transform), Or<(With<ItemContainer>, With<Hay>)>>();
        q.iter(world)
            .filter(|(_, t)| flat(t.translation - me).length() < 6.0)
            .map(|(e, _)| e)
            .collect()
    };
    for e in near {
        let gap = if let Some((c, rot, size)) = box_of(world, e) {
            if !roomy(world, e) || (c.y - f64::from(size.y * 0.5) - me.y).abs() > 0.6 {
                continue;
            }
            (box_gap(c, rot, size, me), HideKind::Box)
        } else if let Some((c, rot, r)) = hay_of(world, e) {
            let to = flat(c - me);
            let d = to.length();
            let dir = to.normalize_or(DVec3::X);
            let edge = hay_reach(c, rot, r, dir, me.y + BODY_Y);
            if edge <= 0.9 {
                continue;
            }
            ((d - edge).max(0.0), HideKind::Hay)
        } else {
            continue;
        };
        if gap.0 <= REACH_M && best.is_none_or(|b| gap.0 < b.0) {
            best = Some((gap.0, e, gap.1));
        }
    }
    best.map(|(_, e, k)| (e, k))
}

/// Whether the hero is free to hide now: crouched, and not busy with a body, a takedown, a
/// horse or a lock.
fn free(world: &World, h: Entity) -> bool {
    world.get::<MoveIntent>(h).is_some_and(|m| m.crouch)
        && world.get::<crate::riding::Mounted>(h).is_none()
        && crate::bodies::carrying(world).is_none()
        && !crate::bodies::putting_away(world)
        && !crate::takedown::busy(world)
        && !crate::turn_over::rolling(world)
        && crate::drag::dragging(world).is_none()
        && crate::strip::stripping(world).is_none()
        && !world.contains_resource::<crate::thief::Picking>()
        && !world
            .get::<engine_rpg::Vitals>(h)
            .is_some_and(|v| v.down || v.health <= 0.0)
}

// ---------------------------------------------------------------- the prompt

fn verb_in(world: &World, place: Entity, kind: HideKind) -> String {
    match kind {
        HideKind::Hay => "Burrow into the hay".into(),
        HideKind::Box => format!("Hide in the {}", word(world, place, kind)),
    }
}

/// The place's own prompt put by while it is offered or hidden in (`want`), and given back
/// after.
fn mute(world: &mut World, want: Option<Entity>) {
    let now = world.get_resource::<Muted>().copied().unwrap_or_default().0;
    if let Some((e, was)) = now
        && Some(e) != want
    {
        if let Some(mut i) = world.get_mut::<Interactable>(e) {
            i.enabled = was;
        }
        world.insert_resource(Muted(None));
    }
    let Some(w) = want else { return };
    let was = match world.get_resource::<Muted>().and_then(|m| m.0) {
        Some((e, was)) if e == w => was,
        _ => world.get::<Interactable>(w).is_none_or(|i| i.enabled),
    };
    if let Some(mut i) = world.get_mut::<Interactable>(w)
        && i.enabled
    {
        i.enabled = false;
    }
    world.insert_resource(Muted(Some((w, was))));
}

/// Offers the hiding place by the crouched hero, or the way out to the hero inside one
/// (`Update`).
fn offer(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let spot = {
        let mut q = world.query_filtered::<Entity, With<HideSpot>>();
        q.iter(world).next()
    };
    let spot = spot.unwrap_or_else(|| {
        world
            .spawn((
                Name::new("hiding place"),
                HideSpot::default(),
                Transform::default(),
                GlobalTransform::default(),
                Interactable {
                    verb: "Hide".into(),
                    reach_m: 2.4,
                    enabled: false,
                    ..Default::default()
                },
            ))
            .id()
    });
    let hd = world.get_resource::<Hiding>().cloned();
    let (offer, verb, at) = match &hd {
        Some(hd) => {
            mute(world, Some(hd.place));
            if hd.phase == HidePhase::Inside {
                let out = match hd.kind {
                    HideKind::Box => "Climb out",
                    HideKind::Hay => "Crawl out",
                };
                let at = world
                    .get::<Transform>(h)
                    .map(|t| t.translation + (t.rotation * Vec3::NEG_Z * 0.3).as_dvec3());
                (Some((hd.place, true)), Some(out.to_string()), at)
            } else {
                (None, None, None)
            }
        }
        None if free(world, h) => match choose(world, h) {
            Some((p, k)) => {
                mute(world, Some(p));
                let at = world
                    .get::<Transform>(p)
                    .map(|t| t.translation + DVec3::Y * 0.3);
                (Some((p, false)), Some(verb_in(world, p, k)), at)
            }
            None => {
                mute(world, None);
                (None, None, None)
            }
        },
        None => {
            mute(world, None);
            (None, None, None)
        }
    };
    let now = HideSpot { offer };
    if world.get::<HideSpot>(spot) != Some(&now) {
        world.entity_mut(spot).insert(now);
    }
    if let Some(mut i) = world.get_mut::<Interactable>(spot) {
        let on = verb.is_some();
        if i.enabled != on {
            i.enabled = on;
        }
        if let Some(v) = verb
            && i.verb != v
        {
            i.verb = v;
        }
    }
    if let Some(p) = at {
        let t = Transform::from_translation(p);
        world.entity_mut(spot).insert((t, GlobalTransform::from(t)));
    }
}

/// E at the prompt (`Update`).
fn use_spot(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let uses: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    for u in uses {
        let Some(s) = world.get::<HideSpot>(u.target).copied() else {
            continue;
        };
        match s.offer {
            Some((_, true)) => come_out(world),
            Some((p, false)) => {
                let kind = if world.get::<Hay>(p).is_some() {
                    HideKind::Hay
                } else {
                    HideKind::Box
                };
                begin(world, p, kind);
            }
            None => {}
        }
    }
}

// ---------------------------------------------------------------- in and out

/// The hero held where the game puts it (as on horseback): the capsule and the keys put by.
fn freeze(world: &mut World, h: Entity) -> Option<CharacterController> {
    let controller = world.get::<CharacterController>(h).copied();
    let mut e = world.entity_mut(h);
    e.remove::<CharacterController>();
    e.remove::<PlayerControlled>();
    if let Some(mut m) = e.get_mut::<Mover>() {
        m.disabled = true;
        m.reset_motion();
    }
    if let Some(mut i) = e.get_mut::<MoveIntent>() {
        *i = MoveIntent::default();
    }
    if let Some(mut l) = e.get_mut::<LocomotionState>() {
        l.mode = LocomotionMode::Crouch;
        l.velocity = Vec3::ZERO;
        l.grounded = true;
    }
    controller
}

/// The capsule and the keys back, the hero stood at `feet` facing `face`.
fn unfreeze(
    world: &mut World,
    h: Entity,
    controller: Option<CharacterController>,
    feet: DVec3,
    face: Vec3,
) {
    let mut e = world.entity_mut(h);
    if let Some(c) = controller {
        e.insert(c);
    }
    e.insert(PlayerControlled::default());
    if let Some(mut m) = e.get_mut::<Mover>() {
        m.disabled = false;
    }
    if let Some(mut l) = e.get_mut::<LocomotionState>() {
        l.velocity = Vec3::ZERO;
    }
    set_lying(world, h, 0.0, 0.0);
    crate::flow::place_hero(world, h, feet, face);
}

/// The hero's body lying (`proned` 0..1, the animation's prone) and which way it crawls
/// (`heading`: 0 ahead, π back).
fn set_lying(world: &mut World, h: Entity, proned: f32, heading: f32) {
    if proned > 0.0 && world.get::<AnimationParams>(h).is_none() {
        world.entity_mut(h).insert(AnimationParams::default());
    }
    if let Some(mut p) = world.get_mut::<AnimationParams>(h) {
        if p.get(PRONED) != proned {
            p.set(PRONED, proned);
        }
        if p.get(crate::acts::HEADING) != heading {
            p.set(crate::acts::HEADING, heading);
        }
    }
}

/// The hero's feet at `feet`, facing `face` (held: nothing else moves them).
fn put(world: &mut World, h: Entity, feet: DVec3, face: Vec3) {
    if let Some(mut t) = world.get_mut::<Transform>(h) {
        t.translation = feet + DVec3::Y * 0.95;
    }
    crate::flow::face(world, h, face);
}

fn crawl_speed(world: &mut World, h: Entity, v: Vec3) {
    if let Some(mut l) = world.get_mut::<LocomotionState>(h)
        && l.velocity != v
    {
        l.velocity = v;
    }
}

/// Starts the hero into `place`: the lid up, or down onto the hay's edge. Whether it began.
pub fn begin(world: &mut World, place: Entity, kind: HideKind) -> bool {
    if world.contains_resource::<Hiding>() {
        return false;
    }
    let Some(h) = hero(world) else { return false };
    let Some(me) = feet_of(world, h) else {
        return false;
    };
    let facing = crate::flow::facing(world, h).as_dvec3();
    let plan = match kind {
        HideKind::Box => {
            if !roomy(world, place) {
                return false;
            }
            let Some((c, rot, size)) = box_of(world, place) else {
                return false;
            };
            // Crouched in it along its length (the side nearer the way the hero faces).
            let long = if size.x >= size.z { Vec3::X } else { Vec3::Z };
            let along = flat((rot * long).as_dvec3()).normalize_or(DVec3::X);
            let along = if along.dot(facing) >= 0.0 {
                along
            } else {
                -along
            };
            let floor = c.y - f64::from(size.y * 0.5);
            let rim = floor + f64::from(size.y);
            (
                me,
                DVec3::new(c.x, rim - DUCK_M, c.z),
                along,
                rim,
                floor,
                rim,
            )
        }
        HideKind::Hay => {
            let Some((c, rot, r)) = hay_of(world, place) else {
                return false;
            };
            let dir = flat(c - me).normalize_or(facing);
            let edge = hay_reach(c, rot, r, dir, me.y + BODY_Y);
            let mid = DVec3::new(c.x, me.y, c.z);
            // Lying down with the head at the edge, then in till the body is in the middle.
            let outside = mid - dir * (edge + HEAD_AHEAD - 0.1);
            let inside = mid + dir * ((FEET_BEHIND - HEAD_AHEAD) * 0.5);
            (outside, inside, dir, me.y, me.y, c.y + f64::from(r.y))
        }
    };
    let (outside, inside, face, rim, floor, top) = plan;
    let controller = freeze(world, h);
    let outside = match kind {
        HideKind::Box => {
            // Knelt at its rim, the lid heaved up (the hasp turned to the hero).
            crate::delve::open_chest(world, place);
            feet_of(world, h).unwrap_or(outside)
        }
        HideKind::Hay => {
            crate::flow::place_hero(world, h, outside, face.as_vec3());
            outside
        }
    };
    world.insert_resource(Hiding {
        place,
        kind,
        phase: HidePhase::In,
        t: 0.0,
        unseen: false,
        controller,
        drawn: Vec::new(),
        outside,
        inside,
        face: face.as_vec3(),
        rim,
        floor,
        top,
        from: None,
    });
    true
}

/// The hero comes out of where they hide (E inside): the lid lifted from inside, or crawling
/// back out of the hay.
pub fn come_out(world: &mut World) {
    let Some(mut hd) = world.get_resource::<Hiding>().cloned() else {
        return;
    };
    if hd.phase != HidePhase::Inside {
        return;
    }
    let Some(h) = hero(world) else { return };
    hd.phase = HidePhase::Out;
    hd.t = 0.0;
    match hd.kind {
        HideKind::Box => crate::lids::lift(world, hd.place, h, LID_FROM_INSIDE),
        HideKind::Hay => reappear(world, h, &mut hd),
    }
    world.insert_resource(hd);
}

/// Every part of the hero that is drawn: the body and what hangs on it (its hair, what is
/// worn), and what its hands hold.
fn hero_parts(world: &mut World, h: Entity) -> Vec<Entity> {
    let mut out = Vec::new();
    crate::bodies::drawn_parts(world, h, &mut out);
    let held: Vec<Entity> = {
        let mut q = world.query::<(Entity, &BoneAttachment)>();
        q.iter(world)
            .filter(|(_, a)| a.target == Some(h))
            .map(|(e, _)| e)
            .collect()
    };
    for e in held {
        crate::bodies::drawn_parts(world, e, &mut out);
    }
    out
}

/// Out of sight: the focus mark put by and the body drawn nowhere.
fn vanish(world: &mut World, h: Entity, hd: &mut Hiding) {
    hd.unseen = true;
    world.entity_mut(h).remove::<SimulationFocus>();
    for p in hero_parts(world, h) {
        if !hd.drawn.contains(&p) {
            hd.drawn.push(p);
        }
        crate::bodies::show(world, p, false);
    }
}

/// In sight again: drawn, and the focus mark back ([`keep_focus`]).
fn reappear(world: &mut World, h: Entity, hd: &mut Hiding) {
    hd.unseen = false;
    for p in std::mem::take(&mut hd.drawn) {
        if world.get_entity(p).is_ok() {
            crate::bodies::show(world, p, true);
        }
    }
    if world.get::<SimulationFocus>(h).is_none() {
        world.entity_mut(h).insert(SimulationFocus {
            priority: HERO_FOCUS,
        });
    }
}

fn said(world: &mut World, kind: &str, actor: Option<Entity>, target: Entity, item: &str) {
    world.write_message(StoryEvent {
        kind: kind.into(),
        actor,
        target: Some(target),
        item: item.into(),
        amount: 1.0,
        ..Default::default()
    });
}

/// In: whoever saw the hero go in comes to look; the word to the story and the player.
fn settled(world: &mut World, h: Entity, hd: &Hiding) {
    let w = word(world, hd.place, hd.kind);
    said(world, "hid", Some(h), hd.place, w);
    let (title, text) = match hd.kind {
        HideKind::Box => (
            format!("Hidden in the {w}"),
            "Nobody sees you in there. E to climb out.",
        ),
        HideKind::Hay => (
            "Hidden in the hay".to_string(),
            "Nobody sees you in there. E to crawl out.",
        ),
    };
    note(world, ToastKind::Info, &title, text);
    seen_going_in(world, h, hd);
}

/// Whoever had the hero in view (or nearly) as they went in comes to look in that place.
fn seen_going_in(world: &mut World, h: Entity, hd: &Hiding) {
    let now = world.resource::<Time>().elapsed_secs_f64();
    let Some(p) = world.get::<Transform>(hd.place).map(|t| t.translation) else {
        return;
    };
    let saw: Vec<Entity> = world
        .get_resource::<Notices>()
        .map(|n| {
            n.of.iter()
                .filter(|(_, s)| {
                    s.who == Some(h)
                        && (s.stage == Stage::Noticed || s.level >= SAW_LEVEL)
                        && s.seen.is_some_and(|t| now - t <= SAW_S)
                })
                .map(|(e, _)| *e)
                .collect()
        })
        .unwrap_or_default();
    for e in saw {
        let near = world
            .get::<Transform>(e)
            .is_some_and(|t| t.translation.distance(p) <= SAW_M);
        if near && crate::searches::begin(world, e, p, 1, None, hd.kind == HideKind::Hay) {
            let line = match hd.kind {
                HideKind::Box => "Into the chest, were you?",
                HideKind::Hay => "In the hay, is it?",
            };
            crate::searches::say(world, e, Some(h), line);
        }
    }
}

/// Going in, staying, coming out (`Update`).
fn step(world: &mut World) {
    let Some(mut hd) = world.get_resource::<Hiding>().cloned() else {
        return;
    };
    let Some(h) = hero(world) else {
        world.remove_resource::<Hiding>();
        return;
    };
    if world.get::<Transform>(hd.place).is_none() {
        // The place gone (burned, broken): out where they went in.
        out_at_once(world);
        return;
    }
    let dt = world.resource::<Time>().delta_secs();
    hd.t += dt;
    let top = DVec3::new(hd.inside.x, hd.rim, hd.inside.z);
    match (hd.kind, hd.phase) {
        (HideKind::Box, HidePhase::In) => {
            if hd.t >= CLIMB_FROM {
                let from = *hd.from.get_or_insert_with(|| {
                    // The heave let go: up over the rim (the hands' clip dropped).
                    crate::acts::cut(world);
                    feet_of(world, h).unwrap_or(hd.outside)
                });
                let u = (hd.t - CLIMB_FROM) / OVER_S;
                if u < 1.0 {
                    let k = f64::from(smooth(u));
                    let arc = DVec3::Y * 0.15 * (std::f64::consts::PI * k).sin();
                    put(world, h, from.lerp(top, k) + arc, hd.face);
                } else {
                    let v = ((hd.t - CLIMB_FROM - OVER_S) / DUCK_S).min(1.0);
                    put(world, h, top.lerp(hd.inside, f64::from(smooth(v))), hd.face);
                    if v >= 1.0 {
                        vanish(world, h, &mut hd);
                        crate::lids::shut(world, hd.place);
                        hd.phase = HidePhase::Inside;
                        hd.t = 0.0;
                        settled(world, h, &hd);
                    }
                }
            }
        }
        (HideKind::Hay, HidePhase::In) => {
            let lie = (hd.t / PRONE_SECS).min(1.0);
            set_lying(world, h, lie, 0.0);
            let far = hd.outside.distance(hd.inside);
            let gone = f64::from((hd.t - PRONE_SECS).max(0.0) * CRAWL);
            if lie >= 1.0 {
                let k = (gone / far.max(1e-3)).min(1.0);
                put(world, h, hd.outside.lerp(hd.inside, k), hd.face);
                let v = if k < 1.0 { hd.face * CRAWL } else { Vec3::ZERO };
                crawl_speed(world, h, v);
                if k >= 1.0 {
                    vanish(world, h, &mut hd);
                    hd.phase = HidePhase::Inside;
                    hd.t = 0.0;
                    settled(world, h, &hd);
                }
            }
        }
        (_, HidePhase::Inside) => {
            put(world, h, hd.inside, hd.face);
            if hd.kind == HideKind::Hay {
                set_lying(world, h, 1.0, 0.0);
            }
        }
        (HideKind::Box, HidePhase::Out) => {
            if hd.t >= LID_UP_S {
                if hd.unseen {
                    reappear(world, h, &mut hd);
                }
                let u = (hd.t - LID_UP_S) / DUCK_S;
                if u < 1.0 {
                    put(world, h, hd.inside.lerp(top, f64::from(smooth(u))), hd.face);
                } else {
                    let v = ((hd.t - LID_UP_S - DUCK_S) / OVER_S).min(1.0);
                    let k = f64::from(smooth(v));
                    let arc = DVec3::Y * 0.15 * (std::f64::consts::PI * k).sin();
                    let out = flat(hd.outside - top).normalize_or(hd.face.as_dvec3());
                    put(world, h, top.lerp(hd.outside, k) + arc, out.as_vec3());
                    if v >= 1.0 {
                        finish(world, h, hd, out.as_vec3());
                        return;
                    }
                }
            }
        }
        (HideKind::Hay, HidePhase::Out) => {
            let far = hd.outside.distance(hd.inside);
            let back_s = (far / f64::from(BACK)) as f32;
            if hd.t < back_s {
                let k = f64::from(hd.t * BACK) / far.max(1e-3);
                put(world, h, hd.inside.lerp(hd.outside, k), hd.face);
                crawl_speed(world, h, -hd.face * BACK);
                set_lying(world, h, 1.0, std::f32::consts::PI);
            } else {
                crawl_speed(world, h, Vec3::ZERO);
                put(world, h, hd.outside, hd.face);
                let up = ((hd.t - back_s) / PRONE_SECS).min(1.0);
                set_lying(world, h, 1.0 - up, 0.0);
                if up >= 1.0 {
                    let face = hd.face;
                    finish(world, h, hd, face);
                    return;
                }
            }
        }
    }
    world.insert_resource(hd);
}

fn smooth(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// Out and free: the keys back, standing where they came out.
fn finish(world: &mut World, h: Entity, hd: Hiding, face: Vec3) {
    world.remove_resource::<Hiding>();
    let w = word(world, hd.place, hd.kind);
    let mut hd = hd;
    if hd.unseen {
        reappear(world, h, &mut hd);
    }
    unfreeze(world, h, hd.controller, hd.outside, face);
    said(world, "came_out", Some(h), hd.place, w);
}

/// Out at once where they went in (a load, the place gone, the tour's cut).
pub fn out_at_once(world: &mut World) {
    let Some(mut hd) = world.remove_resource::<Hiding>() else {
        return;
    };
    let Some(h) = hero(world) else { return };
    reappear(world, h, &mut hd);
    crate::acts::cut(world);
    unfreeze(world, h, hd.controller, hd.outside, hd.face);
}

/// `finder` found the hero where they hide (the lid up, the hay prodded): out beside it at
/// once, known.
pub fn found(world: &mut World, finder: Entity) {
    let Some(mut hd) = world.remove_resource::<Hiding>() else {
        return;
    };
    let Some(h) = hero(world) else { return };
    let fp = world
        .get::<Transform>(finder)
        .map_or(hd.outside, |t| t.translation);
    let (c, r) = match hd.kind {
        HideKind::Box => box_of(world, hd.place).map_or((hd.inside, 0.5), |(c, _, s)| {
            (c, f64::from(s.x.max(s.z)) * 0.5)
        }),
        HideKind::Hay => hay_of(world, hd.place)
            .map_or((hd.inside, 1.0), |(c, _, s)| (c, f64::from(s.x.max(s.z)))),
    };
    // Beside the box to the finder's left, or out of the hay at the finder's side, facing them.
    let to_finder = flat(fp - c).normalize_or(-hd.face.as_dvec3());
    let left = DVec3::new(to_finder.z, 0.0, -to_finder.x);
    let p = match hd.kind {
        HideKind::Box => c + left * (r + 0.45) + to_finder * 0.3,
        HideKind::Hay => c + to_finder * (r + 0.15) + left * 0.7,
    };
    let feet = DVec3::new(p.x, hd.floor, p.z);
    let face = flat(fp - feet).normalize_or(to_finder).as_vec3();
    reappear(world, h, &mut hd);
    crate::acts::cut(world);
    unfreeze(world, h, hd.controller, feet, face);
    // They know who it is now.
    let now = world.resource::<Time>().elapsed_secs_f64();
    if let Some(mut n) = world.get_resource_mut::<Notices>() {
        let k = match n.of.iter().position(|s| s.0 == finder) {
            Some(k) => k,
            None => {
                n.of.push((finder, fresh(now)));
                n.of.len() - 1
            }
        };
        let s = &mut n.of[k].1;
        s.who = Some(h);
        s.level = 1.0;
        s.stage = Stage::Noticed;
        s.cue = feet;
        s.cue_at = now;
        s.seen = Some(now);
        s.since = now;
        s.by_noise = false;
    }
    let w = word(world, hd.place, hd.kind);
    let line = match hd.kind {
        HideKind::Box => "Got you!",
        HideKind::Hay => "Out of there!",
    };
    crate::searches::say(world, finder, Some(h), line);
    said(world, "found_hiding", Some(finder), h, w);
    let who = name_of(world, finder);
    let text = match hd.kind {
        HideKind::Box => format!("{who} lifted the lid on you."),
        HideKind::Hay => format!("{who} put a hand into the hay and found you."),
    };
    note(world, ToastKind::Bad, "Found", &text);
    crate::watch::watchful(world, finder, "found");
}

/// A villager's notice of nothing yet.
fn fresh(now: f64) -> Suspect {
    Suspect {
        who: None,
        level: 0.0,
        stage: Stage::Unaware,
        cue: DVec3::ZERO,
        cue_at: now,
        seen: None,
        since: now,
        there: None,
        turn: 0,
        calm_until: 0.0,
        by_noise: false,
    }
}

/// The hero carries the world's focus mark (the NPC module's notice looks for it), except
/// while out of sight (`Update`).
fn keep_focus(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let unseen = world.get_resource::<Hiding>().is_some_and(|x| x.unseen);
    let has = world.get::<SimulationFocus>(h).is_some();
    if !unseen && !has {
        world.entity_mut(h).insert(SimulationFocus {
            priority: HERO_FOCUS,
        });
    } else if unseen && has {
        world.entity_mut(h).remove::<SimulationFocus>();
    }
}

/// Keeps the hidden hero drawn nowhere, whatever else shows them (`PostUpdate`).
fn keep_unseen(world: &mut World) {
    let Some(mut hd) = world.get_resource::<Hiding>().cloned() else {
        return;
    };
    if !hd.unseen {
        return;
    }
    let Some(h) = hero(world) else { return };
    for p in hero_parts(world, h) {
        if !hd.drawn.contains(&p) {
            hd.drawn.push(p);
        }
        crate::bodies::show(world, p, false);
    }
    world.insert_resource(hd);
}

/// While the hero hides, the camera's pivot rises over the place ([`OVER_M`] above its lid or
/// the heap's crown), so it looks down on it from outside rather than from among the straw or
/// against the lid's underside; out again, it settles back.
fn lift_camera(world: &mut World, mut base: Local<Option<f32>>) {
    let k = (world.resource::<Time>().delta_secs() * CAMERA_RATE).min(1.0);
    let top = world.get_resource::<Hiding>().map(|hd| hd.top);
    let h = hero(world);
    let lift = top
        .zip(h.and_then(|h| world.get::<Transform>(h)))
        .map(|(top, t)| (top + OVER_M - t.translation.y) as f32);
    if lift.is_none() && base.is_none() {
        return;
    }
    let mut q = world.query::<&mut engine_movement::camera::PilotCamera>();
    for mut c in q.iter_mut(world) {
        let b = *base.get_or_insert(c.height);
        let to = lift.map_or(b, |l| b.max(l));
        c.height += (to - c.height) * k;
        if lift.is_none() && (c.height - b).abs() < 0.01 {
            c.height = b;
            *base = None;
        }
    }
}

pub fn register(app: &mut App) {
    app.init_resource::<Muted>();
    app.add_systems(
        Update,
        (keep_focus, offer, use_spot, step, lift_camera).chain(),
    );
    app.add_systems(PostUpdate, keep_unseen);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lids::{Lid, Lidded};
    use engine::core::time::TimeSource;
    use showcase::furniture::Kind;

    fn app() -> (App, Entity) {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 20.0,
            });
        app.add_plugins((engine::input::InputPlugin, engine::world::WorldPlugin));
        crate::lids::register(&mut app);
        crate::searches::register(&mut app);
        register(&mut app);
        let h = app
            .world
            .spawn((
                Name::new("hero"),
                crate::Hero,
                Transform::from_translation(DVec3::new(0.0, 0.95, -1.0)),
                GlobalTransform::default(),
                MoveIntent::default(),
                LocomotionState::default(),
                CharacterController::default(),
                PlayerControlled::default(),
            ))
            .id();
        (app, h)
    }

    fn chest(app: &mut App, at: DVec3, loot: Option<&str>) -> Entity {
        let mut c = ItemContainer {
            label: "Chest".into(),
            ..Default::default()
        };
        if let Some(l) = loot {
            c.loot = Some(l.into());
        }
        app.world
            .spawn((
                Name::new("chest"),
                Transform::from_translation(at),
                GlobalTransform::default(),
                MeshRenderer::new(
                    Shape::Cuboid {
                        size: [0.9, 0.55, 0.55],
                    },
                    StandardMaterial::default(),
                ),
                FurnitureLook {
                    kind: Kind::Chest,
                    size: Vec3::new(0.9, 0.55, 0.55),
                    seed: 1,
                },
                c,
                Interactable::new("Search"),
            ))
            .id()
    }

    fn spot(app: &mut App) -> (Entity, HideSpot, Interactable) {
        let mut q = app.world.query::<(Entity, &HideSpot, &Interactable)>();
        let (e, s, i) = q.iter(&app.world).next().expect("the prompt");
        (e, *s, i.clone())
    }

    fn press(app: &mut App, h: Entity, target: Entity) {
        app.world.write_message(Interact {
            actor: h,
            target,
            from: DVec3::ZERO,
        });
    }

    /// Crouched by an empty chest the hero is offered it (not one with things in it, and not
    /// standing), its own prompt put by; E takes them in over the rim, out of sight, the lid
    /// down; E again brings them out and gives everything back.
    #[test]
    fn crouched_by_an_empty_chest_the_hero_hides_in_it_and_climbs_out() {
        let (mut app, h) = app();
        let full = chest(&mut app, DVec3::new(-3.0, 0.275, 0.0), Some("watch_box"));
        let c = chest(&mut app, DVec3::new(0.0, 0.275, 0.0), None);
        app.update_n(2);
        assert!(
            app.world.get::<Lidded>(c).is_some(),
            "the chest got its lid"
        );
        let (_, s, i) = spot(&mut app);
        assert!(!i.enabled && s.offer.is_none(), "standing: nothing offered");
        app.world.get_mut::<MoveIntent>(h).unwrap().crouch = true;
        app.update();
        let (e, s, i) = spot(&mut app);
        assert_eq!(s.offer, Some((c, false)));
        assert!(i.enabled && i.verb == "Hide in the chest", "{}", i.verb);
        assert!(
            !app.world.get::<Interactable>(c).unwrap().enabled,
            "its own put by"
        );
        assert!(app.world.get::<Interactable>(full).unwrap().enabled);
        // Not the one with things in it, even close.
        app.world.get_mut::<Transform>(h).unwrap().translation = DVec3::new(-3.0, 0.95, -1.0);
        app.update();
        assert!(
            spot(&mut app).1.offer.is_none(),
            "a full chest is no hiding place"
        );
        assert!(
            app.world.get::<Interactable>(c).unwrap().enabled,
            "given back"
        );
        app.world.get_mut::<Transform>(h).unwrap().translation = DVec3::new(0.0, 0.95, -1.0);
        app.update();
        press(&mut app, h, e);
        app.update();
        assert!(hiding(&app.world));
        assert!(app.world.get::<CharacterController>(h).is_none(), "held");
        assert!(
            app.world.get::<SimulationFocus>(h).is_some(),
            "seen going in"
        );
        let secs = CLIMB_FROM + OVER_S + DUCK_S;
        app.update_n((secs / 0.05) as usize + 3);
        let hd = app.world.resource::<Hiding>().clone();
        assert_eq!(hd.phase, HidePhase::Inside);
        assert!(unseen(&app.world, h));
        assert!(
            app.world.get::<SimulationFocus>(h).is_none(),
            "no focus inside"
        );
        let me = app.world.get::<Transform>(h).unwrap().translation;
        assert!(me.x.abs() < 0.01 && me.z.abs() < 0.01, "{me}");
        assert!(me.y - 0.95 < 0.55 - 1.0, "the feet under the rim: {me}");
        app.update_n(12);
        let l = app.world.get::<Lidded>(c).unwrap().hinge;
        assert_eq!(app.world.get::<Lid>(l).unwrap().angle, 0.0, "the lid down");
        assert!(!crate::bodies::fits(&app.world, c), "taken");
        let (e, s, i) = spot(&mut app);
        assert_eq!(s.offer, Some((c, true)));
        assert_eq!(i.verb, "Climb out");
        press(&mut app, h, e);
        app.update_n(((LID_UP_S + DUCK_S + OVER_S) / 0.05) as usize + 3);
        assert!(!hiding(&app.world));
        assert!(app.world.get::<CharacterController>(h).is_some());
        assert!(app.world.get::<PlayerControlled>(h).is_some());
        assert!(app.world.get::<SimulationFocus>(h).is_some());
        let me = app.world.get::<Transform>(h).unwrap().translation;
        assert!(
            me.z < -0.6 && (me.y - 0.95).abs() < 0.05,
            "out at its front: {me}"
        );
    }

    /// A searcher who lifts the lid finds the hero there: out beside the chest, known.
    #[test]
    fn a_searcher_lifting_the_lid_finds_the_hero() {
        let (mut app, h) = app();
        let c = chest(&mut app, DVec3::new(0.0, 0.275, 0.0), None);
        app.update_n(2);
        app.world.get_mut::<MoveIntent>(h).unwrap().crouch = true;
        app.update();
        assert!(begin(&mut app.world, c, HideKind::Box));
        app.update_n(((CLIMB_FROM + OVER_S + DUCK_S) / 0.05) as usize + 3);
        assert!(unseen(&app.world, h));
        app.world.init_resource::<Notices>();
        let finder = app
            .world
            .spawn((
                Name::new("Brannoc Hale"),
                Transform::from_translation(DVec3::new(2.0, 0.0, 2.0)),
                GlobalTransform::default(),
                engine_npc::NpcBrain::default(),
            ))
            .id();
        assert!(crate::searches::begin(
            &mut app.world,
            finder,
            DVec3::ZERO,
            1,
            None,
            false
        ));
        // He walks there (the test puts him there), kneels and heaves the lid.
        for _ in 0..200 {
            let stand = app
                .world
                .get::<crate::searches::Searching>(finder)
                .and_then(|s| s.places.first().map(|p| p.stand));
            if let Some(p) = stand {
                app.world.get_mut::<Transform>(finder).unwrap().translation = p;
            }
            app.update();
            if !hiding(&app.world) {
                break;
            }
        }
        assert!(!hiding(&app.world), "found");
        assert!(app.world.get::<CharacterController>(h).is_some());
        let n = app.world.resource::<Notices>();
        let s = n.of.iter().find(|s| s.0 == finder).map(|s| s.1);
        assert!(
            s.is_some_and(|s| s.who == Some(h) && s.stage == Stage::Noticed),
            "he knows who it is"
        );
        let me = app.world.get::<Transform>(h).unwrap().translation;
        assert!(
            me.distance(DVec3::new(0.0, 0.95, 0.0)) < 1.6,
            "beside it: {me}"
        );
    }

    /// One who had the hero plainly in view as they went in comes straight to look there.
    #[test]
    fn one_who_saw_the_hero_go_in_comes_to_look() {
        let (mut app, h) = app();
        let c = chest(&mut app, DVec3::new(0.0, 0.275, 0.0), None);
        app.update_n(2);
        let watcher = app
            .world
            .spawn((
                Name::new("Pim Hale"),
                Transform::from_translation(DVec3::new(8.0, 0.0, 0.0)),
                GlobalTransform::default(),
                engine_npc::NpcBrain::default(),
            ))
            .id();
        let far = app
            .world
            .spawn((
                Name::new("Corran"),
                Transform::from_translation(DVec3::new(60.0, 0.0, 0.0)),
                GlobalTransform::default(),
                engine_npc::NpcBrain::default(),
            ))
            .id();
        app.world.init_resource::<Notices>();
        let now = app.world.resource::<Time>().elapsed_secs_f64();
        {
            let mut n = app.world.resource_mut::<Notices>();
            for e in [watcher, far] {
                let mut s = fresh(now);
                s.who = Some(h);
                s.level = 1.0;
                s.stage = Stage::Noticed;
                s.seen = Some(now);
                n.of.push((e, s));
            }
        }
        app.world.get_mut::<MoveIntent>(h).unwrap().crouch = true;
        assert!(begin(&mut app.world, c, HideKind::Box));
        // Seen as they climb (kept fresh, as the NPC module's eyes would).
        for _ in 0..((CLIMB_FROM + OVER_S + DUCK_S) / 0.05) as usize + 3 {
            let now = app.world.resource::<Time>().elapsed_secs_f64();
            if !unseen(&app.world, h) {
                for s in app.world.resource_mut::<Notices>().of.iter_mut() {
                    s.1.seen = Some(now);
                }
            }
            app.update();
        }
        assert!(unseen(&app.world, h));
        let s = app.world.get::<crate::searches::Searching>(watcher);
        assert!(s.is_some_and(|s| s.places.first().is_some_and(|p| p.e == c)));
        assert!(app.world.get::<crate::searches::Searching>(far).is_none());
    }

    /// Halfbell's hay: crouched at its edge the hero burrows in, lying and crawling, unseen in
    /// the middle; a searcher's fork finds them.
    #[test]
    fn the_hero_burrows_into_the_hay_and_a_searcher_finds_them() {
        let (mut app, h) = app();
        let hay = app
            .world
            .spawn((
                Name::new("halfbell hay"),
                Transform::from_translation(DVec3::new(0.0, 0.45, 0.0))
                    .with_scale(Vec3::new(1.4, 0.8, 1.25)),
                GlobalTransform::default(),
                Hay,
            ))
            .id();
        app.world.get_mut::<Transform>(h).unwrap().translation = DVec3::new(0.0, 0.95, -1.9);
        app.world.get_mut::<MoveIntent>(h).unwrap().crouch = true;
        let camera = app
            .world
            .spawn(engine_movement::camera::PilotCamera::default())
            .id();
        let height = |app: &App| {
            app.world
                .get::<engine_movement::camera::PilotCamera>(camera)
                .unwrap()
                .height
        };
        let base = height(&app);
        app.update();
        let (e, s, i) = spot(&mut app);
        assert_eq!(s.offer, Some((hay, false)));
        assert_eq!(i.verb, "Burrow into the hay");
        press(&mut app, h, e);
        app.update();
        let hd = app.world.resource::<Hiding>().clone();
        let far = hd.outside.distance(hd.inside);
        app.update_n(((PRONE_SECS + far as f32 / CRAWL) / 0.05) as usize + 3);
        assert!(unseen(&app.world, h));
        assert_eq!(
            app.world.get::<AnimationParams>(h).unwrap().get(PRONED),
            1.0,
            "lying"
        );
        let me = app.world.get::<Transform>(h).unwrap().translation;
        assert!(me.z > -0.2 && me.z < 0.8, "in the middle: {me}");
        // The camera looks down on the heap from over its crown, not from among the straw.
        let pivot = me.y + f64::from(height(&app));
        assert!(pivot > 0.45 + 0.8 + 0.4, "pivot {pivot}");
        let finder = app
            .world
            .spawn((
                Name::new("Hob"),
                Transform::from_translation(DVec3::new(3.0, 0.0, 0.0)),
                GlobalTransform::default(),
                engine_npc::NpcBrain::default(),
            ))
            .id();
        app.world.init_resource::<Notices>();
        assert!(crate::searches::begin(
            &mut app.world,
            finder,
            DVec3::ZERO,
            1,
            None,
            true
        ));
        for _ in 0..200 {
            let stand = app
                .world
                .get::<crate::searches::Searching>(finder)
                .and_then(|s| s.places.first().map(|p| p.stand));
            if let Some(p) = stand {
                app.world.get_mut::<Transform>(finder).unwrap().translation = p;
            }
            app.update();
            if !hiding(&app.world) {
                break;
            }
        }
        assert!(!hiding(&app.world), "the fork found them");
        app.update_n(40);
        assert!(
            (height(&app) - base).abs() < 0.02,
            "the camera settles back"
        );
        assert_eq!(
            app.world.get::<AnimationParams>(h).unwrap().get(PRONED),
            0.0,
            "up"
        );
    }
}
