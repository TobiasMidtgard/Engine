//! Bodies and evidence (the wiki's Stealth, "Bodies and evidence"): a body left where people
//! pass is found, and hiding it is the clean job.
//!
//! * **Found.** Someone awake who sees a body (in front of them, nothing solid between, within
//!   [`FIND_M`] in good light and less in the dark, the light at the body measured as the
//!   sneak eye measures it) finds it once: a fighter finds a dead or senseless body, a
//!   villager a senseless one (the dead of the village are the NPC module's, `npc::dead`).
//!   The finder cries out (a [`NoiseEvent`] heard [`CRY_M`] round, so its mates come), the
//!   fighters near go to look (`npc.alert`), and the place is roused ([`Roused`]): for
//!   [`ROUSED_HOURS`] everyone within [`ROUSED_M`] of it is watchful, harder to come up behind
//!   (thief.rs adds [`ROUSED_AWARE`] to their alertness). Story event `found_body` (actor the
//!   body, target the finder, item `dead` or `out_cold`). Over the dead or blood the finder
//!   turns, points and shouts, and one armed blows a horn ([`crate::alarm`]); a villager at
//!   night wakes their household first ([`crate::searches::rouse_house`]). The watchful
//!   ([`crate::watch`]) see a body further and further round.
//! * **Shaken awake.** A finder who finds someone out cold runs to them (`npc.errand`), kneels
//!   with a hand on them (the animation's `mourn`), and after [`WAKE_S`] beside them they come
//!   to (`potions::rouse`; takedown.rs gets them up).
//! * **Blood.** Someone killed by a blade bleeds where they lie: a dark pool spreading over
//!   [`BLOOD_GROW_S`] ([`Blood`]), found like a body (a little less far), and left behind
//!   when the body is hidden.
//! * **Hidden.** A body by a chest or a crate big enough to hold one ([`fits`]) can be hidden
//!   in it: E on the body ("Hide Hob in the chest"), the hero opens it and the body is gone inside
//!   ([`HiddenIn`]): drawn nowhere, held there, found by nobody who doesn't look in the box (a
//!   searcher does, [`crate::searches`]: hauled out, [`haul_out`]). Someone out cold who comes
//!   to in a chest climbs out, and goes looking for whoever put them there. Story event
//!   `hid_body` (actor the hero, target the body, item `dead` or `out_cold`).

use bevy_ecs::message::{MessageCursor, Messages};
use engine::core::registry::call_api;
use engine::prelude::*;
use engine::render::StrandInstance;
use engine::world::animation::{AnimationParams, AnimationTrigger, Ragdoll};
use engine::world::interact::{Interact, Interactable};
use engine::world::physics::{CharacterController, PhysicsQueries, QueryFilter};
use engine::world::{DamageKind, Died, NoiseEvent, StoryEvent};
use engine_anim::SkinnedMeshRenderer;
// The animation module's body carry: paired clips on one clock, the body's root on the
// carrier's while it is lifted, carried, put down or dumped.
use engine_anim::build::humanoid as carry_clip;
use engine_npc::{Animal, NpcBrain, NpcOrder, NpcVitals};
use engine_rpg::ItemContainer;
use engine_ui::screens::ScreenRegistry;
use engine_ui::toast::{self, ToastKind};
use serde_json::json;

use crate::builder::FurnitureLook;
use crate::flow::hero;
use crate::lids::Lidded;
use crate::people::{Fallen, Person};
use showcase::furniture::Kind;

/// A body is seen this far in good light (m; in front, nothing solid between).
pub const FIND_M: f64 = 16.0;
/// The share of [`FIND_M`] left in the dark.
pub const FIND_DARK: f64 = 0.3;
/// How far round the side a finder sees: the cosine of the half angle (about 70°).
pub const FIND_CONE: f32 = 0.35;
/// The finder's cry carries this far (m).
pub const CRY_M: f32 = 30.0;
/// Fighters this far from a found body go to look (m).
pub const LOOK_M: f64 = 30.0;
/// Kneeling beside someone out cold this long brings them round (s).
pub const WAKE_S: f32 = 3.0;
/// A finder gives up getting to the body after this long (s).
pub const WAKE_GIVE_UP_S: f32 = 40.0;
/// The finder kneels this far from the body (m; the NPC module's `mourn` kneel).
pub const KNEEL_M: f64 = 0.55;
/// A found body rouses its place for this long (game hours), this far round (m), adding this
/// to the alertness of everyone in it.
pub const ROUSED_HOURS: f64 = 8.0;
pub const ROUSED_M: f64 = 45.0;
pub const ROUSED_AWARE: f32 = 0.35;
/// The hero hides a body this near them (m) in a chest this near the body (m).
pub const HIDE_REACH_M: f64 = 1.8;
pub const CHEST_REACH_M: f64 = 3.5;
/// The body goes in this long after the lid starts up (s).
pub const HIDE_AT: f32 = 0.9;
/// How often the finders look round (s).
const LOOK_EVERY_S: f32 = 0.4;
/// Blood spreads from a body killed with a blade over this long (s), to this radius (m), and
/// is seen this share of as far as a body.
pub const BLOOD_GROW_S: f32 = 24.0;
pub const BLOOD_R: f32 = 0.55;
pub const BLOOD_FIND: f64 = 0.6;
/// At most this many pools lie about (the oldest dry up).
const BLOOD_MAX: usize = 64;

/// A body found: by whom.
#[derive(Component, Debug, Clone, Copy)]
pub struct Found {
    pub by: Entity,
}

/// A finder getting someone out cold up: the body, seconds beside it, seconds at it.
#[derive(Component, Debug, Clone, Copy)]
pub struct Waking {
    pub body: Entity,
    pub beside_s: f32,
    pub t: f32,
    /// Sent on an errand (else ordered to walk there).
    pub errand: bool,
}

/// A body hidden in a chest: where, and what was put by to hide it (given back when it climbs
/// out).
#[derive(Component, Debug, Clone)]
pub struct HiddenIn {
    pub chest: Entity,
    pub controller: Option<CharacterController>,
    pub active: Option<bool>,
    /// The parts it drew, hidden (and only those shown again).
    pub drawn: Vec<Entity>,
}

/// A pool of blood where someone died by a blade: seconds since, its own shape.
#[derive(Component, Debug, Clone, Copy)]
pub struct Blood {
    pub t: f32,
    pub stretch: f32,
}

/// Places a found body roused: where, and until when (game hours).
#[derive(Resource, Debug, Clone, Default)]
pub struct Roused {
    pub areas: Vec<(DVec3, f64)>,
}

/// What E at a body does.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Act {
    #[default]
    Hide,
    Carry,
    PutDown,
    Dump,
}

/// The body prompt (hide, carry, put down), at the body.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
struct HideReach {
    body: Option<Entity>,
    chest: Option<Entity>,
    act: Act,
}

/// Walking with a body on the shoulder: no faster than this, no running, no jumping (m/s).
pub const CARRY_SPEED: f32 = 1.6;

/// Whether the animation has the carry clips (carrying is offered once it has).
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct CarryClips(pub bool);

/// Where a carry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarryPhase {
    Lifting,
    Holding,
    PuttingDown,
    Dumping(Entity),
}

/// A body on the hero's shoulder, and what was put by while it is.
#[derive(Resource, Debug, Clone)]
pub struct Carrying {
    pub body: Entity,
    pub phase: CarryPhase,
    pub t: f32,
    profile: Option<engine_movement::profile::MovementProfile>,
    controller: Option<CharacterController>,
    active: Option<bool>,
}

/// Whether the hero has a body on their shoulder (or is lifting or setting one down).
pub fn carrying(world: &World) -> Option<Entity> {
    world.get_resource::<Carrying>().map(|c| c.body)
}

/// Whether a body is going into a chest now.
pub fn putting_away(world: &World) -> bool {
    world.contains_resource::<Hiding>()
}

/// A body going into a chest.
#[derive(Resource, Debug, Clone, Copy)]
struct Hiding {
    body: Entity,
    chest: Entity,
    t: f32,
}

fn hours(world: &World) -> f64 {
    engine_rpg::reputation::game_hours(world)
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

fn note(world: &mut World, kind: ToastKind, title: &str, text: &str) {
    if world.contains_resource::<ScreenRegistry>() {
        let icon = if kind == ToastKind::Good {
            "dagger"
        } else {
            "ui_search"
        };
        toast::notify(world, kind, icon, title, text, 5.0);
    }
}

fn at(world: &World, e: Entity) -> Option<DVec3> {
    world.get::<Transform>(e).map(|t| t.translation)
}

/// Whether `e` is a person (not an animal, not the hero).
fn person(world: &World, e: Entity) -> bool {
    (world.get::<Person>(e).is_some() || world.get::<NpcBrain>(e).is_some())
        && world.get::<Animal>(e).is_none()
        && world.get::<crate::Hero>(e).is_none()
}

/// What kind of body `e` is: `dead`, `out_cold`, or none.
pub fn body(world: &World, e: Entity) -> Option<&'static str> {
    if world.get::<Fallen>(e).is_some()
        || world.get::<NpcVitals>(e).is_some_and(|v| v.downed)
        || world
            .get::<engine_rpg::Vitals>(e)
            .is_some_and(|v| v.health <= 0.0)
    {
        Some("dead")
    } else if engine_rpg::potions::has(world, e, "out_cold")
        || world.get::<crate::takedown::TakenDown>(e).is_some()
    {
        Some("out_cold")
    } else {
        None
    }
}

/// Whether `e` is hidden away.
pub fn hidden(world: &World, e: Entity) -> bool {
    world.get::<HiddenIn>(e).is_some()
}

/// How roused the place `p` is: [`ROUSED_AWARE`] within a found body's rousing, else 0.
pub fn roused_at(world: &World, p: DVec3) -> f32 {
    let now = hours(world);
    let on = world.get_resource::<Roused>().is_some_and(|r| {
        r.areas
            .iter()
            .any(|(c, until)| now < *until && c.distance(p) <= ROUSED_M)
    });
    if on { ROUSED_AWARE } else { 0.0 }
}

/// A chest's or a crate's size (one that holds things), else none.
pub fn box_size(world: &World, c: Entity) -> Option<Vec3> {
    world.get::<ItemContainer>(c)?;
    world.get::<Lidded>(c).map(|l| l.size).or_else(|| {
        world
            .get::<FurnitureLook>(c)
            .filter(|f| matches!(f.kind, Kind::Chest | Kind::Crate))
            .map(|f| f.size)
    })
}

/// "crate" or "chest".
fn box_word(world: &World, c: Entity) -> &'static str {
    match world.get::<FurnitureLook>(c).map(|f| f.kind) {
        Some(Kind::Crate) => "crate",
        _ => "chest",
    }
}

/// Whether a chest or a crate can take a body: a body's length inside, open (not locked), and
/// none in it already.
pub fn fits(world: &World, chest: Entity) -> bool {
    let Some(size) = box_size(world, chest) else {
        return false;
    };
    let locked = world
        .get::<engine_rpg::thievery::Lock>(chest)
        .is_some_and(|l| l.locked);
    let full = world
        .iter_entities()
        .any(|e| e.get::<HiddenIn>().is_some_and(|h| h.chest == chest))
        || crate::hide::place(world) == Some(chest);
    size.x.max(size.z) >= 0.75 && size.y >= 0.4 && !locked && !full
}

// ---------------------------------------------------------------- found

/// Whether `finder` sees the body at `p` (lying; its light `vis` 0..1): less through smoke, in
/// tall cover from the side, and the hero by what they wear ([`crate::seen`]).
pub(crate) fn sees(
    world: &World,
    finder: Entity,
    body: Entity,
    p: DVec3,
    vis: f32,
    scale: f64,
) -> bool {
    let Some(t) = world.get::<Transform>(finder) else {
        return false;
    };
    // The hero hidden in a chest or the hay is seen by nobody.
    if crate::hide::unseen(world, body) {
        return false;
    }
    let eye = t.translation + DVec3::Y * 1.6;
    let to = p - eye;
    let flat = to.with_y(0.0);
    // Smoke, fog and dust between, the ground's cover from the side, and the hero's clothes
    // (seen.rs).
    let haze = crate::seen::haze(world, eye, p);
    if haze < crate::seen::HAZE_BLIND {
        return false;
    }
    let vis = (vis + crate::seen::clothes_lift(world, body)).clamp(0.0, 1.0);
    let hidden = crate::seen::hidden_from(world, body, eye);
    // The watchful (watch.rs) see further and further round.
    let (keen, cone) = crate::watch::find_reach(world, finder).unwrap_or((1.0, FIND_CONE));
    let reach = keen
        * scale
        * FIND_M
        * (FIND_DARK + (1.0 - FIND_DARK) * f64::from(vis))
        * f64::from(1.0 - crate::seen::COVER_HIDES * hidden)
        * f64::from(haze);
    if flat.length() > reach {
        return false;
    }
    let facing = (t.rotation * Vec3::NEG_Z)
        .with_y(0.0)
        .normalize_or(Vec3::NEG_Z);
    if flat.length() > 0.8 && facing.dot(flat.as_vec3().normalize_or_zero()) < cone {
        return false;
    }
    let d = to.length() as f32;
    let dir = (to / f64::from(d.max(1e-3))).as_vec3();
    let filter = QueryFilter {
        exclude: vec![finder, body],
        ..Default::default()
    };
    !world
        .get_resource::<PhysicsQueries>()
        .is_some_and(|q| q.0.raycast(eye, dir, (d - 0.4).max(0.0), &filter).is_some())
}

/// Who finds which body this look (`Update`, every [`LOOK_EVERY_S`]).
fn look_round(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = LOOK_EVERY_S;
    let people: Vec<(Entity, DVec3)> = {
        let mut q =
            world.query_filtered::<(Entity, &Transform), Or<(With<Person>, With<NpcBrain>)>>();
        q.iter(world).map(|(e, t)| (e, t.translation)).collect()
    };
    let mut bodies: Vec<(Entity, DVec3, &'static str)> = people
        .iter()
        .filter(|(e, _)| {
            person(world, *e)
                && world.get::<Found>(*e).is_none()
                && !hidden(world, *e)
                && !crate::bearers::borne(world, *e)
        })
        .filter_map(|(e, p)| body(world, *e).map(|k| (*e, *p, k)))
        .collect();
    // Blood on the floor, not found yet.
    let blood: Vec<(Entity, DVec3, &'static str)> = {
        let mut q = world.query_filtered::<(Entity, &Transform), (With<Blood>, Without<Found>)>();
        q.iter(world)
            .map(|(e, t)| (e, t.translation, "blood"))
            .collect()
    };
    bodies.extend(blood);
    if bodies.is_empty() {
        return;
    }
    let finders: Vec<(Entity, DVec3, bool)> = people
        .iter()
        .filter(|(e, _)| {
            person(world, *e)
                && body(world, *e).is_none()
                && !hidden(world, *e)
                && !engine_rpg::takedowns::senseless(world, *e)
                && world.get::<engine_npc::companion::Companion>(*e).is_none()
                && world.get::<Waking>(*e).is_none()
        })
        .map(|(e, p)| (*e, *p, world.get::<NpcBrain>(*e).is_some()))
        .collect();
    for (b, bp, kind) in bodies {
        let (point, scale) = if kind == "blood" {
            (bp + DVec3::Y * 0.02, BLOOD_FIND)
        } else {
            (bp + DVec3::Y * 0.3, 1.0)
        };
        let near: Vec<(Entity, bool)> = finders
            .iter()
            // A villager leaves the village's dead to the village (npc::dead).
            .filter(|(f, fp, fighter)| {
                *f != b
                    && (*fighter || kind != "dead")
                    && fp.distance(bp) <= FIND_M * crate::watch::FIND_SCALE + 1.0
            })
            .map(|(f, _, fighter)| (*f, *fighter))
            .collect();
        if near.is_empty() {
            continue;
        }
        let vis = crate::sneak::visibility({
            let (d, s, l) = crate::sneak::lux_at(world, point, b);
            d + s + l
        });
        if let Some((f, _)) = near
            .into_iter()
            .find(|(f, _)| sees(world, *f, b, point, vis, scale))
        {
            found(world, f, b, kind);
        }
    }
}

/// `finder` has found `body`: the cry, the look, the place roused, and someone out cold seen
/// to.
pub fn found(world: &mut World, finder: Entity, body: Entity, kind: &'static str) {
    let (Some(fp), Some(bp)) = (at(world, finder), at(world, body)) else {
        return;
    };
    world.entity_mut(body).insert(Found { by: finder });
    world.write_message(StoryEvent {
        kind: "found_body".into(),
        actor: Some(body),
        target: Some(finder),
        item: kind.into(),
        ..Default::default()
    });
    world.write_message(NoiseEvent {
        position: fp + DVec3::Y * 1.6,
        radius: CRY_M,
        source: Some(finder),
    });
    if world.get::<NpcBrain>(finder).is_some() {
        let _ = call_api(
            world,
            "npc.alert",
            json!({"position": [bp.x, bp.y + 0.5, bp.z], "radius": LOOK_M}),
        );
    }
    let until = hours(world) + ROUSED_HOURS;
    world
        .get_resource_or_insert_with(Roused::default)
        .areas
        .push((bp, until));
    let who = name_of(world, finder);
    let whom = if kind == "blood" {
        "blood".to_string()
    } else {
        name_of(world, body)
    };
    let me = hero(world).and_then(|h| at(world, h));
    if me.is_some_and(|m| m.distance(bp) <= 60.0) {
        let text = match kind {
            "dead" => "Dead. They are raising the alarm.",
            "blood" => "On the floor. They are searching.",
            _ => "Out cold. They are trying to wake them.",
        };
        note(world, ToastKind::Bad, &format!("{who} found {whom}"), text);
    }
    if kind == "out_cold" {
        go_to(world, finder, body, fp, bp);
    } else if crate::searches::rouse_house(world, finder, body, bp, kind == "dead") {
        // At night their own household first, woken in their beds; the alarm after
        // (searches.rs).
    } else if world.get::<NpcBrain>(finder).is_some() {
        // The dead (or blood): pointed at and shouted over, and a horn blown if they carry
        // arms (alarm.rs).
        crate::alarm::raise(world, finder, body, bp, kind == "dead");
    }
}

/// Sends `finder` to kneel by `body`.
fn go_to(world: &mut World, finder: Entity, body: Entity, fp: DVec3, bp: DVec3) {
    let from = (fp - bp).with_y(0.0).normalize_or(DVec3::Z);
    let kneel = bp + from * KNEEL_M;
    let errand = call_api(
        world,
        "npc.errand",
        json!({"who": finder.to_bits(), "task": "go_to", "at": [kneel.x, kneel.y, kneel.z],
               "facing": [bp.x, bp.y, bp.z], "run": true,
               "name": "rpg.wake_body"}),
    )
    .is_ok();
    if !errand && let Some(mut b) = world.get_mut::<NpcBrain>(finder) {
        b.order = Some(NpcOrder::MoveTo { at: kneel });
    }
    world.entity_mut(finder).insert(Waking {
        body,
        beside_s: 0.0,
        t: 0.0,
        errand,
    });
}

/// The finder down on one knee with a hand on the body (the animation's `mourn`), or up.
fn kneel(world: &mut World, finder: Entity, on: bool) {
    let v = if on { 1.0 } else { 0.0 };
    let mut p = world
        .get::<AnimationParams>(finder)
        .cloned()
        .unwrap_or_default();
    if p.get("mourn") != v {
        p.set("mourn", v);
        world.entity_mut(finder).insert(p);
    }
}

/// Lets a finder go about its business again.
fn stop_waking(world: &mut World, finder: Entity, w: Waking) {
    world.entity_mut(finder).remove::<Waking>();
    kneel(world, finder, false);
    if w.errand {
        let _ = call_api(
            world,
            "npc.errand",
            json!({"who": finder.to_bits(), "off": true}),
        );
    } else if let Some(mut b) = world.get_mut::<NpcBrain>(finder)
        && matches!(b.order, Some(NpcOrder::MoveTo { .. }))
    {
        b.order = None;
    }
}

/// Finders kneel by the senseless they found until they come round (`Update`).
fn wake_them(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let waking: Vec<(Entity, Waking)> = world
        .query::<(Entity, &Waking)>()
        .iter(world)
        .map(|(e, w)| (e, *w))
        .collect();
    for (f, mut w) in waking {
        let gone = world.get_entity(w.body).is_err()
            || hidden(world, w.body)
            || body(world, w.body) != Some("out_cold")
            || body(world, f).is_some()
            || engine_rpg::takedowns::senseless(world, f);
        w.t += dt;
        if gone || w.t > WAKE_GIVE_UP_S {
            stop_waking(world, f, w);
            continue;
        }
        let (Some(fp), Some(bp)) = (at(world, f), at(world, w.body)) else {
            stop_waking(world, f, w);
            continue;
        };
        if (fp - bp).with_y(0.0).length() < 1.2 {
            if w.beside_s == 0.0 {
                kneel(world, f, true);
            }
            w.beside_s += dt;
        }
        if w.beside_s >= WAKE_S && crate::bound::bound(world, w.body) {
            // Tied (bound.rs): untied and shaken awake, or left so by one not of their kind.
            stop_waking(world, f, w);
            crate::bound::found_tied(world, f, w.body);
            continue;
        }
        if w.beside_s >= WAKE_S {
            engine_rpg::potions::rouse(world, w.body, "out_cold");
            engine_rpg::potions::rouse(world, w.body, "asleep");
            let me = hero(world).and_then(|h| at(world, h));
            if me.is_some_and(|m| m.distance(bp) <= 60.0) {
                let (who, whom) = (name_of(world, f), name_of(world, w.body));
                note(
                    world,
                    ToastKind::Bad,
                    &format!("{who} shook {whom} awake"),
                    "Now there are two of them looking for you.",
                );
            }
            stop_waking(world, f, w);
            // Dazed: they sit down again and are helped up (helped.rs).
            crate::helped::begin(world, f, w.body);
            continue;
        }
        world.entity_mut(f).insert(w);
    }
}

// ---------------------------------------------------------------- blood

/// Wet blood: dark, glossy.
fn blood_look() -> StandardMaterial {
    StandardMaterial::hex(0x3c0505).with_roughness(0.12)
}

/// A pool of blood starting at `p` (on the floor under a body).
pub fn spill(world: &mut World, p: DVec3, seed: u64) -> Entity {
    let stretch = 0.65 + (seed % 7) as f32 * 0.05;
    let yaw = (seed % 13) as f32 * 0.48;
    let e = world
        .spawn((
            Name::new("blood"),
            Blood { t: 0.0, stretch },
            Transform::from_translation(p + DVec3::Y * 0.006)
                .with_rotation(Quat::from_rotation_y(yaw))
                .with_scale(Vec3::new(0.05, 1.0, 0.05 * stretch)),
            MeshRenderer {
                cast_shadows: false,
                ..MeshRenderer::new(
                    Shape::Cylinder {
                        radius: 1.0,
                        height: 0.004,
                        segments: 28,
                    },
                    blood_look(),
                )
            },
        ))
        .id();
    // The oldest dry up.
    let mut pools: Vec<(Entity, f32)> = world
        .query::<(Entity, &Blood)>()
        .iter(world)
        .map(|(e, b)| (e, b.t))
        .collect();
    if pools.len() > BLOOD_MAX {
        pools.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (old, _) in pools.into_iter().take(1) {
            world.despawn(old);
        }
    }
    e
}

/// A smear of blood where a body was dragged over the ground at `p`, drawn out `along` its
/// way: a short streak, dried as it is (it doesn't spread), found as a pool is.
pub fn smear(world: &mut World, p: DVec3, along: Vec3, seed: u64) -> Entity {
    let e = spill(world, p, seed);
    let dir = along.with_y(0.0).normalize_or(Vec3::Z);
    let yaw = dir.x.atan2(dir.z);
    let len = 0.3 + (seed % 5) as f32 * 0.03;
    let wide = 0.1 + (seed % 3) as f32 * 0.02;
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.rotation = Quat::from_rotation_y(yaw);
        t.scale = Vec3::new(wide, 1.0, len);
    }
    if let Some(mut b) = world.get_mut::<Blood>(e) {
        b.t = BLOOD_GROW_S;
    }
    e
}

/// Someone killed by a blade bleeds where they lie (`Update`).
fn bleed(world: &mut World, mut seen: Local<MessageCursor<Died>>) {
    let died: Vec<Died> = world
        .get_resource::<Messages<Died>>()
        .map(|m| seen.read(m).cloned().collect())
        .unwrap_or_default();
    for d in died {
        if !matches!(d.cause, DamageKind::Slash | DamageKind::Pierce) || !person(world, d.entity) {
            continue;
        }
        let Some(t) = world.get::<Transform>(d.entity).copied() else {
            continue;
        };
        // Under the chest of a body lying down from where it stood.
        let p = t.translation + (t.rotation * Vec3::new(0.15, 0.0, -0.35)).as_dvec3();
        spill(world, p, d.entity.to_bits());
        let at_h = hours(world);
        world
            .entity_mut(d.entity)
            .insert(crate::drag::Bled { at_h });
    }
}

/// Pools spread as they bleed (`Update`).
fn spread(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let mut q = world.query::<(&mut Blood, &mut Transform)>();
    for (mut b, mut t) in q.iter_mut(world) {
        if b.t >= BLOOD_GROW_S {
            continue;
        }
        b.t = (b.t + dt).min(BLOOD_GROW_S);
        let k = 1.0 - (1.0 - b.t / BLOOD_GROW_S).powi(2);
        let r = (BLOOD_R * k).max(0.05);
        t.scale = Vec3::new(r, 1.0, r * b.stretch);
    }
}

// ---------------------------------------------------------------- hidden

/// Everything `e` draws, itself and down its children.
/// The parts of `e` drawn now (it and its children, down), into `out`.
pub(crate) fn drawn_parts(world: &World, e: Entity, out: &mut Vec<Entity>) {
    let shown = world.get::<MeshRenderer>(e).is_some_and(|r| r.visible)
        || world
            .get::<SkinnedMeshRenderer>(e)
            .is_some_and(|r| r.visible)
        || world.get::<StrandInstance>(e).is_some_and(|r| r.visible);
    if shown {
        out.push(e);
    }
    if let Some(kids) = world.get::<Children>(e) {
        for k in kids.iter() {
            drawn_parts(world, k, out);
        }
    }
}

/// Draws `e` (a mesh, a skinned mesh, strands) or not.
pub(crate) fn show(world: &mut World, e: Entity, on: bool) {
    if let Some(mut r) = world.get_mut::<MeshRenderer>(e)
        && r.visible != on
    {
        r.visible = on;
    }
    if let Some(mut r) = world.get_mut::<SkinnedMeshRenderer>(e)
        && r.visible != on
    {
        r.visible = on;
    }
    if let Some(mut r) = world.get_mut::<StrandInstance>(e)
        && r.visible != on
    {
        r.visible = on;
    }
}

/// Hides `body` in `chest`: drawn nowhere, held there, its walking put by.
pub fn hide(world: &mut World, body: Entity, chest: Entity) {
    let Some(ct) = world.get::<Transform>(chest).copied() else {
        return;
    };
    // Out of the finder's sight: whoever was on their way to shake them gives it up.
    if let Some(by) = world.get::<Found>(body).map(|f| f.by)
        && let Some(w) = world.get::<Waking>(by).copied()
        && w.body == body
    {
        stop_waking(world, by, w);
    }
    let mut drawn = Vec::new();
    drawn_parts(world, body, &mut drawn);
    let floor =
        ct.translation - DVec3::Y * box_size(world, chest).map_or(0.3, |s| f64::from(s.y * 0.5));
    let mut e = world.entity_mut(body);
    let controller = e.take::<CharacterController>();
    let active = e.get_mut::<engine_npc::Npc>().map(|mut n| {
        let was = n.active;
        n.active = false;
        was
    });
    if let Some(mut b) = e.get_mut::<NpcBrain>() {
        b.order = Some(NpcOrder::Hold { at: floor });
    }
    if let Some(mut r) = e.get_mut::<Ragdoll>() {
        r.weight = 0.0;
    }
    if let Some(mut t) = e.get_mut::<Transform>() {
        t.translation = floor;
    }
    e.insert(HiddenIn {
        chest,
        controller,
        active,
        drawn,
    });
}

/// Keeps the hidden drawn nowhere, whatever else shows them (`PostUpdate`).
fn keep_hidden(world: &mut World) {
    let parts: Vec<Entity> = world
        .query::<&HiddenIn>()
        .iter(world)
        .flat_map(|h| h.drawn.clone())
        .collect();
    for p in parts {
        show(world, p, false);
    }
}

/// A body hidden in a chest found by a searcher (`by`, kneeling at its rim): hauled out and
/// laid on the floor beside the box, drawn again. Where it lies, if it was hidden.
pub fn haul_out(world: &mut World, body: Entity, by: Entity) -> Option<DVec3> {
    let h = world.get::<HiddenIn>(body)?.clone();
    let ct = *world.get::<Transform>(h.chest)?;
    let size = box_size(world, h.chest).unwrap_or(Vec3::splat(0.6));
    let floor = ct.translation.y - f64::from(size.y * 0.5);
    // Beside the box on the side away from the searcher's right hand, lying along its front.
    let me = at(world, by).unwrap_or(ct.translation);
    let to_me = (me - ct.translation)
        .as_vec3()
        .with_y(0.0)
        .normalize_or(Vec3::Z);
    let along = (ct.rotation * Vec3::X).with_y(0.0).normalize_or(Vec3::X);
    let side = if along.dot(to_me.cross(Vec3::Y)) >= 0.0 {
        along
    } else {
        -along
    };
    let reach = size.x.max(size.z) * 0.5 + 0.55;
    let p = ct.translation + (side * reach + to_me * 0.35).as_dvec3();
    let p = DVec3::new(p.x, floor, p.z);
    let mut ent = world.entity_mut(body);
    ent.remove::<HiddenIn>();
    if let Some(c) = h.controller {
        ent.insert(c);
    }
    if let (Some(a), Some(mut n)) = (h.active, ent.get_mut::<engine_npc::Npc>()) {
        n.active = a;
    }
    if let Some(mut b) = ent.get_mut::<NpcBrain>() {
        b.order = Some(NpcOrder::Hold { at: p });
    }
    if let Some(mut t) = ent.get_mut::<Transform>() {
        t.translation = p;
        t.rotation = Quat::from_rotation_arc(Vec3::NEG_Z, side);
    }
    for part in &h.drawn {
        show(world, *part, true);
    }
    Some(p)
}

/// Someone out cold who comes to in a chest climbs out, and goes looking (`Update`).
pub(crate) fn climb_out(world: &mut World) {
    let woke: Vec<(Entity, HiddenIn)> = world
        .query::<(Entity, &HiddenIn)>()
        .iter(world)
        .map(|(e, h)| (e, h.clone()))
        .collect();
    for (e, h) in woke {
        if body(world, e).is_some() {
            continue;
        }
        let out = world.get::<Transform>(h.chest).map(|t| {
            let front = (t.rotation * Vec3::Z).with_y(0.0).normalize_or(Vec3::Z);
            let size = box_size(world, h.chest).unwrap_or(Vec3::splat(0.6));
            let floor = t.translation.y - f64::from(size.y * 0.5);
            let p = t.translation + (front * (size.z * 0.5 + 0.7)).as_dvec3();
            (DVec3::new(p.x, floor, p.z), front)
        });
        let mut ent = world.entity_mut(e);
        ent.remove::<HiddenIn>();
        if let Some(c) = h.controller {
            ent.insert(c);
        }
        if let (Some(a), Some(mut n)) = (h.active, ent.get_mut::<engine_npc::Npc>()) {
            n.active = a;
        }
        if let Some((p, front)) = out
            && let Some(mut t) = ent.get_mut::<Transform>()
        {
            t.translation = p;
            t.rotation = Quat::from_rotation_arc(Vec3::NEG_Z, front);
        }
        for part in &h.drawn {
            show(world, *part, true);
        }
        if let Some((p, _)) = out {
            let _ = call_api(
                world,
                "npc.alert",
                json!({"position": [p.x, p.y + 0.5, p.z], "radius": 12.0}),
            );
            let me = hero(world).and_then(|m| at(world, m));
            if me.is_some_and(|m| m.distance(p) <= 40.0) {
                let who = name_of(world, e);
                let word = box_word(world, h.chest);
                note(
                    world,
                    ToastKind::Bad,
                    &format!("{who} climbed out of the {word}"),
                    "And they are looking for whoever put them there.",
                );
            }
        }
    }
}

// ---------------------------------------------------------------- hiding

/// The nearest body the hero can hide, and the chest it would go in.
fn hideable(world: &mut World, h: Entity) -> Option<(Entity, Entity)> {
    let me = at(world, h)? - DVec3::Y * 0.95;
    let near: Vec<(Entity, DVec3)> = {
        let mut q =
            world.query_filtered::<(Entity, &Transform), Or<(With<Person>, With<NpcBrain>)>>();
        q.iter(world)
            .map(|(e, t)| (e, t.translation))
            .filter(|(_, p)| {
                let d = *p - me;
                DVec2::new(d.x, d.z).length() <= HIDE_REACH_M && d.y.abs() < 1.2
            })
            .collect()
    };
    let mut best: Option<(f64, Entity, Entity)> = None;
    let chests: Vec<(Entity, DVec3)> = {
        let mut q = world.query_filtered::<(Entity, &Transform), With<ItemContainer>>();
        q.iter(world)
            .map(|(e, t)| (e, t.translation))
            .collect::<Vec<_>>()
            .into_iter()
            .filter(|(e, _)| box_size(world, *e).is_some())
            .collect()
    };
    for (b, bp) in near {
        if !person(world, b) || body(world, b).is_none() || hidden(world, b) {
            continue;
        }
        for (c, cp) in &chests {
            let d = cp.distance(bp);
            if d <= CHEST_REACH_M && fits(world, *c) && best.is_none_or(|x| d < x.0) {
                best = Some((d, b, *c));
            }
        }
    }
    best.map(|(_, b, c)| (b, c))
}

/// The nearest body the hero could lift.
fn liftable(world: &mut World, h: Entity) -> Option<Entity> {
    let me = at(world, h)? - DVec3::Y * 0.95;
    let mut q = world.query_filtered::<(Entity, &Transform), Or<(With<Person>, With<NpcBrain>)>>();
    let near: Vec<(Entity, DVec3)> = q.iter(world).map(|(e, t)| (e, t.translation)).collect();
    near.into_iter()
        .filter(|(e, p)| {
            let d = *p - me;
            DVec2::new(d.x, d.z).length() <= HIDE_REACH_M
                && d.y.abs() < 1.2
                && person(world, *e)
                && (body(world, *e).is_some() || crate::bound::lying_tied(world, *e))
                && !hidden(world, *e)
        })
        .min_by(|a, b| a.1.distance(me).total_cmp(&b.1.distance(me)))
        .map(|(e, _)| e)
}

/// The nearest chest or crate by the hero that takes a body.
fn chest_by(world: &mut World, h: Entity) -> Option<Entity> {
    let me = at(world, h)?;
    let mut q = world.query_filtered::<(Entity, &Transform), With<ItemContainer>>();
    let near: Vec<(Entity, DVec3)> = q.iter(world).map(|(e, t)| (e, t.translation)).collect();
    near.into_iter()
        .filter(|(c, p)| p.distance(me) <= CHEST_REACH_M && fits(world, *c))
        .min_by(|a, b| a.1.distance(me).total_cmp(&b.1.distance(me)))
        .map(|(e, _)| e)
}

/// The nearest chest or crate by the hero that takes a body (for [`crate::drag`]).
pub(crate) fn chest_near(world: &mut World, h: Entity) -> Option<Entity> {
    chest_by(world, h)
}

/// "Hide Hob in the chest".
pub(crate) fn hide_verb(world: &World, body: Entity, chest: Entity) -> String {
    format!(
        "Hide {} in {}",
        name_of(world, body),
        the(&box_label(world, chest))
    )
}

/// A container's label as written ("Smugglers' crate", "Hask's strongbox"), else "chest".
fn box_label(world: &World, c: Entity) -> String {
    world
        .get::<ItemContainer>(c)
        .map(|c| c.label.clone())
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| box_word(world, c).into())
}

/// Offers what can be done with a body near: hide it in a chest or crate beside it, carry it
/// (once the animation can), and with one on the shoulder put it down or tip it into a chest
/// (`Update`).
fn offer_hide(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let reach = {
        let mut q = world.query::<(Entity, &HideReach)>();
        q.iter(world).next().map(|(e, r)| (e, *r))
    };
    let busy = world.contains_resource::<Hiding>()
        || crate::takedown::busy(world)
        || crate::turn_over::rolling(world)
        || crate::drag::dragging(world).is_some()
        || crate::escort::escorting(world).is_some()
        || crate::tend::tending(world).is_some()
        || crate::threaten::menacing(world).is_some()
        || crate::escort::cutting(world).is_some()
        || crate::strip::stripping(world).is_some();
    let carried = world.get_resource::<Carrying>().map(|c| (c.body, c.phase));
    let now = match carried {
        Some((b, CarryPhase::Holding)) => match chest_by(world, h) {
            Some(c) => HideReach {
                body: Some(b),
                chest: Some(c),
                act: Act::Dump,
            },
            None => HideReach {
                body: Some(b),
                chest: None,
                act: Act::PutDown,
            },
        },
        Some(_) => HideReach::default(),
        None if busy => HideReach::default(),
        None => match hideable(world, h) {
            Some((b, c)) => HideReach {
                body: Some(b),
                chest: Some(c),
                act: Act::Hide,
            },
            None if world.get_resource::<CarryClips>().is_some_and(|c| c.0) => HideReach {
                body: liftable(world, h),
                chest: None,
                act: Act::Carry,
            },
            None => HideReach::default(),
        },
    };
    let (re, was) = match reach {
        Some(r) => r,
        None => {
            let e = world
                .spawn((
                    Name::new("hide body"),
                    HideReach::default(),
                    Transform::default(),
                    GlobalTransform::default(),
                    Interactable {
                        verb: "Hide the body".into(),
                        reach_m: 2.2,
                        enabled: false,
                        ..Default::default()
                    },
                ))
                .id();
            (e, HideReach::default())
        }
    };
    if now != was {
        let verb = now.body.map(|b| {
            let name = name_of(world, b);
            match (now.act, now.chest) {
                (Act::Hide | Act::Dump, Some(c)) => {
                    format!("Hide {name} in {}", the(&box_label(world, c)))
                }
                (Act::PutDown, _) => format!("Put {name} down"),
                _ => format!("Carry {name}"),
            }
        });
        if let Some(mut i) = world.get_mut::<Interactable>(re) {
            i.enabled = verb.is_some();
            if let Some(v) = verb {
                i.verb = v;
            }
        }
        world.entity_mut(re).insert(now);
    }
    let spot = match now.act {
        Act::PutDown | Act::Dump => at(world, h),
        _ => now.body.and_then(|b| at(world, b)),
    };
    if now.body.is_some()
        && let Some(p) = spot
    {
        let t = Transform::from_translation(p + DVec3::Y * 0.4);
        world.entity_mut(re).insert((t, GlobalTransform::from(t)));
    }
}

/// "the smugglers' crate", "the chest"; one that is someone's ("Hask's strongbox") as it is.
fn the(label: &str) -> String {
    if label.contains("'s ") {
        label.to_string()
    } else {
        format!("the {}", label.to_lowercase())
    }
}

/// Starts hiding `body` in `chest`: the hero at the chest, the lid going up.
pub fn start_hiding(world: &mut World, body: Entity, chest: Entity) {
    if world.contains_resource::<Hiding>() {
        return;
    }
    crate::delve::open_chest(world, chest);
    world.insert_resource(Hiding {
        body,
        chest,
        t: 0.0,
    });
}

// ---------------------------------------------------------------- carrying

fn trigger(world: &mut World, e: Entity, name: &str) {
    world.write_message(AnimationTrigger {
        entity: e,
        name: name.into(),
    });
}

fn param(world: &mut World, e: Entity, name: &str, v: f32) {
    let mut p = world.get::<AnimationParams>(e).cloned().unwrap_or_default();
    if p.get(name) != v {
        p.set(name, v);
        world.entity_mut(e).insert(p);
    }
}

/// The hero's feet and the way they face.
fn feet_of(world: &World, h: Entity) -> Option<(DVec3, Vec3)> {
    let t = world.get::<Transform>(h)?;
    Some((
        t.translation - DVec3::Y * 0.95,
        crate::flow::facing(world, h),
    ))
}

/// How `body` lies, as the carry's [`carry_clip::LIES`] counts: on its side (out cold, a
/// choke's or a sleeper's), face down (a knockout's), or dead on its side.
fn lies_as(world: &World, body: Entity) -> usize {
    // Tied on its face (bound.rs), awake or not.
    if crate::bound::lies_on_face(world, body) {
        return 1;
    }
    // On its face (a knockout's, a kill from above, one rolled over or let go after a drag):
    // lifted as one out cold on its face is, dead or not (the animation's round 80).
    if crate::drag::face_down(world, body) {
        return 1;
    }
    if self::body(world, body) == Some("dead") {
        return 2;
    }
    match world.get::<crate::takedown::TakenDown>(body) {
        Some(t) if t.how == engine_rpg::takedowns::How::Knockout => 1,
        _ => 0,
    }
}

/// Put down out cold, they lie on their side and get up from it as a choked body does.
fn on_their_side(world: &mut World, body: Entity) {
    if let Some(mut t) = world.get_mut::<crate::takedown::TakenDown>(body) {
        t.how = engine_rpg::takedowns::How::Choke;
    }
}

/// A point in a frame (+X right, -Z ahead).
fn in_frame(feet: DVec3, f: Vec3, local: Vec3) -> DVec3 {
    let right = f.cross(Vec3::Y);
    feet + (right * local.x + Vec3::Y * local.y - f * local.z).as_dvec3()
}

/// Lifts `body` onto the hero's shoulder: the hero stood where the clip lifts from, both clips
/// on one frame, the body's own walking put by.
pub fn lift(world: &mut World, body: Entity) {
    let Some(h) = hero(world) else { return };
    if world.contains_resource::<Carrying>() || hidden(world, body) {
        return;
    }
    let Some(bt) = world.get::<Transform>(body).copied() else {
        return;
    };
    let k = crate::takedown::scale(world, h);
    let bf = (bt.rotation * Vec3::NEG_Z)
        .with_y(0.0)
        .normalize_or(Vec3::NEG_Z);
    // Stood at the clip's spot for how they lie, turned as it says (+ to the body's left).
    let lies = lies_as(world, body);
    let feet = in_frame(bt.translation, bf, carry_clip::lift_from(lies) * k);
    let face = Quat::from_rotation_y(carry_clip::lift_turn(lies).to_radians()) * bf;
    crate::flow::place_hero(world, h, feet, face);
    let dead = self::body(world, body) == Some("dead");
    param(world, body, carry_clip::DEAD, if dead { 1.0 } else { 0.0 });
    for e in [h, body] {
        param(world, e, carry_clip::LIFT_FROM, lies as f32);
    }
    trigger(world, h, carry_clip::LIFT_BODY);
    trigger(world, body, carry_clip::LIFTED);
    // Put down again, it lies on its side.
    world
        .entity_mut(body)
        .remove::<crate::turn_over::FaceDown>();
    // The body's root on the carrier's from the first frame (its clip begins where it lay).
    if let Some(mut t) = world.get_mut::<Transform>(body) {
        t.translation = feet;
        t.rotation = Quat::from_rotation_arc(Vec3::NEG_Z, face);
    }
    param(world, h, carry_clip::CARRYING_BODY, 1.0);
    let mut e = world.entity_mut(body);
    let controller = e.take::<CharacterController>();
    let active = e.get_mut::<engine_npc::Npc>().map(|mut n| {
        let was = n.active;
        n.active = false;
        was
    });
    if let Some(mut r) = e.get_mut::<Ragdoll>() {
        r.weight = 0.0;
    }
    // Slowed to a walk: no running, no jumping, with a body on the shoulder.
    let profile = world
        .get::<engine_movement::profile::MovementProfile>(h)
        .copied();
    if let Some(mut p) = world.get_mut::<engine_movement::profile::MovementProfile>(h) {
        p.run_speed = p.run_speed.min(CARRY_SPEED);
        p.sprint_speed = p.sprint_speed.min(CARRY_SPEED);
        p.jump_height = 0.0;
        p.air_jumps = 0;
    }
    world.insert_resource(Carrying {
        body,
        phase: CarryPhase::Lifting,
        t: 0.0,
        profile,
        controller,
        active,
    });
}

/// Sets the body down where the hero stands, or (`into` a chest) tips it in.
pub fn put_down(world: &mut World, into: Option<Entity>) {
    let Some(h) = hero(world) else { return };
    let Some(mut c) = world.get_resource::<Carrying>().cloned() else {
        return;
    };
    if c.phase != CarryPhase::Holding {
        return;
    }
    c.t = 0.0;
    match into {
        Some(chest) => {
            crate::delve::open_chest(world, chest);
            // Squared up to it, the clip's reach off, to shrug the body in.
            if let (Some((feet, f)), Some(ct)) =
                (feet_of(world, h), world.get::<Transform>(chest).copied())
            {
                let k = crate::takedown::scale(world, h);
                let to = (ct.translation - feet)
                    .as_vec3()
                    .with_y(0.0)
                    .normalize_or(f);
                let stand = ct.translation - (to * carry_clip::DUMP_AHEAD * k).as_dvec3();
                crate::flow::place_hero(world, h, DVec3::new(stand.x, feet.y, stand.z), to);
            }
            trigger(world, h, carry_clip::DUMP_BODY);
            trigger(world, c.body, carry_clip::DUMPED);
            c.phase = CarryPhase::Dumping(chest);
        }
        None => {
            trigger(world, h, carry_clip::PUT_DOWN_BODY);
            trigger(world, c.body, carry_clip::PUT_DOWN);
            c.phase = CarryPhase::PuttingDown;
        }
    }
    param(world, h, carry_clip::CARRYING_BODY, 0.0);
    world.insert_resource(c);
}

/// Done carrying: the hero's stride given back; the body's walking given back unless it went
/// into a chest (hidden keeps it).
fn let_go(world: &mut World, h: Entity, c: &Carrying, hid: bool) {
    world.remove_resource::<Carrying>();
    param(world, h, carry_clip::CARRYING_BODY, 0.0);
    if let Some(p) = c.profile {
        world.entity_mut(h).insert(p);
    }
    if hid {
        if let Some(mut hd) = world.get_mut::<HiddenIn>(c.body) {
            hd.controller = c.controller;
            hd.active = c.active;
        }
        return;
    }
    let mut e = world.entity_mut(c.body);
    if let Some(ctl) = c.controller {
        e.insert(ctl);
    }
    if let (Some(a), Some(mut n)) = (c.active, e.get_mut::<engine_npc::Npc>()) {
        n.active = a;
    }
}

/// The body on the shoulder rides with the hero; lifting, setting down and tipping it in play
/// out; a blow to the hero or the body coming to drops it (`Update`).
fn carry(world: &mut World) {
    let Some(mut c) = world.get_resource::<Carrying>().cloned() else {
        return;
    };
    let Some(h) = hero(world) else {
        world.remove_resource::<Carrying>();
        return;
    };
    if world.get_entity(c.body).is_err() {
        let_go(world, h, &c, false);
        return;
    }
    c.t += world.resource::<Time>().delta_secs();
    let k = crate::takedown::scale(world, h);
    let Some((feet, f)) = feet_of(world, h) else {
        return;
    };
    let ride = |world: &mut World, local: Vec3| {
        let p = in_frame(feet, f, local * k);
        if let Some(mut t) = world.get_mut::<Transform>(c.body) {
            t.translation = p;
            t.rotation = Quat::from_rotation_arc(Vec3::NEG_Z, f);
        }
        if let Some(mut b) = world.get_mut::<NpcBrain>(c.body) {
            b.order = Some(NpcOrder::Hold { at: p });
        }
    };
    // Awake again on the shoulder: they wriggle free (not with their wrists tied, bound.rs).
    let awake = body(world, c.body).is_none() && !crate::bound::bound(world, c.body);
    let dead = body(world, c.body) == Some("dead");
    match c.phase {
        CarryPhase::Lifting => {
            ride(world, carry_clip::CARRIED_AT);
            if c.t >= carry_clip::LIFT_BODY_SECS {
                c.phase = CarryPhase::Holding;
                c.t = 0.0;
            }
        }
        CarryPhase::Holding => {
            if awake {
                // They twist off the shoulder and find their feet (takedown.rs gets them up).
                ride(world, carry_clip::put_down_root(false));
                param(world, h, carry_clip::CARRYING_BODY, 0.0);
                on_their_side(world, c.body);
                let_go(world, h, &c, false);
                return;
            }
            ride(world, carry_clip::CARRIED_AT);
        }
        CarryPhase::PuttingDown => {
            if c.t < carry_clip::PUT_DOWN_SECS {
                ride(world, carry_clip::CARRIED_AT);
            } else {
                // Laid on their side, their root where that lying puts it.
                ride(world, carry_clip::put_down_root(dead));
                on_their_side(world, c.body);
                crate::bound::laid_on_side(world, c.body);
                let held = world.get::<crate::takedown::TakenDown>(c.body).is_some();
                if !held
                    && let Some(mut b) = world.get_mut::<NpcBrain>(c.body)
                    && matches!(b.order, Some(NpcOrder::Hold { .. }))
                {
                    b.order = None;
                }
                let_go(world, h, &c, false);
                return;
            }
        }
        CarryPhase::Dumping(chest) => {
            // Shrugged off into it (the clip slides them to DUMPED_HIPS), hidden once it ends.
            ride(world, carry_clip::CARRIED_AT);
            if c.t >= carry_clip::DUMP_SECS {
                let kind = body(world, c.body).unwrap_or("out_cold");
                if fits(world, chest) {
                    hide(world, c.body, chest);
                    said_hidden(world, c.body, chest, kind);
                    let_go(world, h, &c, true);
                } else {
                    let_go(world, h, &c, false);
                }
                return;
            }
        }
    }
    world.insert_resource(c);
}

/// Whether the animation has the carry clips yet (`Update`, now and then).
fn see_carry_clips(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = 2.0;
    let has = world
        .get_resource::<engine_anim::AnimationLibrary>()
        .is_some_and(|l| l.clip(carry_clip::LIFT_BODY_CLIPS[0]).is_some());
    if has && !world.get_resource::<CarryClips>().is_some_and(|c| c.0) {
        world.insert_resource(CarryClips(true));
    }
}

/// E at the body (`Update`).
fn use_hide(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let uses: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    for u in uses {
        let Some(r) = world.get::<HideReach>(u.target).copied() else {
            continue;
        };
        match (r.act, r.body, r.chest) {
            (Act::Hide, Some(b), Some(c)) => start_hiding(world, b, c),
            (Act::Carry, Some(b), _) => lift(world, b),
            (Act::PutDown, Some(_), _) => put_down(world, None),
            (Act::Dump, Some(_), Some(c)) => put_down(world, Some(c)),
            _ => {}
        }
    }
}

/// The body goes in as the lid comes up (`Update`).
fn hiding(world: &mut World) {
    let Some(mut hd) = world.get_resource::<Hiding>().copied() else {
        return;
    };
    hd.t += world.resource::<Time>().delta_secs();
    if hd.t < HIDE_AT {
        world.insert_resource(hd);
        return;
    }
    world.remove_resource::<Hiding>();
    let Some(kind) = body(world, hd.body) else {
        return;
    };
    if hidden(world, hd.body) || !fits(world, hd.chest) {
        return;
    }
    hide(world, hd.body, hd.chest);
    said_hidden(world, hd.body, hd.chest, kind);
}

/// The word that `body` is hidden in `chest`: the story's and the hero's.
fn said_hidden(world: &mut World, body: Entity, chest: Entity, kind: &'static str) {
    let actor = hero(world);
    world.write_message(StoryEvent {
        kind: "hid_body".into(),
        actor,
        target: Some(body),
        item: kind.into(),
        ..Default::default()
    });
    let whom = name_of(world, body);
    let text = if kind == "dead" {
        "Nobody will find them there."
    } else {
        "Out of sight, until they come to."
    };
    note(
        world,
        ToastKind::Good,
        &format!("{whom} hidden in {}", the(&box_label(world, chest))),
        text,
    );
}

pub fn register(app: &mut App) {
    app.init_resource::<Roused>();
    app.init_resource::<CarryClips>();
    app.add_systems(
        Update,
        (
            bleed,
            spread,
            look_round,
            wake_them,
            see_carry_clips,
            offer_hide,
            use_hide,
            hiding,
            carry,
            climb_out.before(crate::takedown::come_to),
        )
            .chain(),
    );
    app.add_systems(PostUpdate, keep_hidden);
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;

    fn app() -> App {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 20.0,
            });
        app.add_plugins((
            engine::input::InputPlugin,
            engine::world::WorldPlugin,
            engine_rpg::RpgPlugin {
                records: Some(engine_rpg::RpgRecords::base()),
            },
        ));
        crate::lids::register(&mut app);
        crate::takedown::register(&mut app);
        register(&mut app);
        app
    }

    /// Someone standing at `p`, facing `facing` (a fighter: a brain of their own).
    fn fighter(app: &mut App, name: &str, p: DVec3, facing: Vec3) -> Entity {
        app.world
            .spawn((
                Name::new(name.to_string()),
                Transform::from_translation(p)
                    .with_rotation(Quat::from_rotation_arc(Vec3::NEG_Z, facing)),
                engine_rpg::Vitals::default(),
                NpcBrain::default(),
            ))
            .id()
    }

    fn knock_out(app: &mut App, e: Entity) {
        let b = engine_rpg::takedowns::brew("takedown.knockout").unwrap();
        engine_rpg::potions::give(
            &mut app.world,
            e,
            &b,
            engine_rpg::Quality::Common,
            None,
            0.0,
        );
        app.update_n(3);
        assert!(engine_rpg::potions::has(&app.world, e, "out_cold"));
    }

    /// A mate who sees someone out cold in front of them finds them, cries out, rouses the
    /// place and goes to kneel by them; beside them long enough, they come round. One out cold
    /// behind another's back stays unfound.
    #[test]
    fn a_mate_finds_one_out_cold_in_front_and_shakes_them_awake() {
        let mut app = app();
        let down = fighter(&mut app, "Smuggler 1", DVec3::ZERO, Vec3::NEG_Z);
        // In the dark a body is seen only close: 3 m in front, looking at it.
        let mate = fighter(
            &mut app,
            "Smuggler 2",
            DVec3::new(0.0, 0.0, 3.0),
            Vec3::NEG_Z,
        );
        // Another out cold behind the mate's back.
        let behind = fighter(
            &mut app,
            "Smuggler 3",
            DVec3::new(0.0, 0.0, 5.0),
            Vec3::NEG_Z,
        );
        knock_out(&mut app, down);
        knock_out(&mut app, behind);
        app.update_n(12);
        assert_eq!(app.world.get::<Found>(down).map(|f| f.by), Some(mate));
        assert!(app.world.get::<Found>(behind).is_none());
        assert!(roused_at(&app.world, DVec3::new(10.0, 0.0, 0.0)) > 0.0);
        assert_eq!(roused_at(&app.world, DVec3::new(200.0, 0.0, 0.0)), 0.0);
        let w = *app.world.get::<Waking>(mate).expect("going to them");
        assert_eq!(w.body, down);
        // No NPC module here: ordered to walk there.
        assert!(matches!(
            app.world.get::<NpcBrain>(mate).unwrap().order,
            Some(NpcOrder::MoveTo { .. })
        ));
        // Kneeling beside them.
        app.world.get_mut::<Transform>(mate).unwrap().translation = DVec3::new(0.0, 0.0, 0.55);
        app.update_n((WAKE_S / 0.05) as usize + 6);
        assert!(!engine_rpg::potions::has(&app.world, down, "out_cold"));
        assert!(app.world.get::<Waking>(mate).is_none());
        // Dazed, they are to be helped up by the one who woke them (helped.rs).
        assert!(crate::helped::helping(&app.world, mate));
        assert!(crate::helped::helping(&app.world, down));
    }

    /// A body by a chest is hidden in it: the hero opens the lid, the body goes in and is held
    /// there, found by nobody; out cold, it climbs out when it comes to.
    #[test]
    fn a_body_hidden_in_a_chest_is_found_by_nobody_and_climbs_out_when_it_comes_to() {
        let mut app = app();
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                Transform::from_translation(DVec3::new(1.0, 0.95, 1.0)),
            ))
            .id();
        let size = Vec3::new(1.0, 0.6, 0.6);
        let chest = app
            .world
            .spawn((
                Name::new("chest"),
                Transform::from_translation(DVec3::new(2.5, 0.3, 0.0)),
                MeshRenderer::new(
                    Shape::Cuboid {
                        size: size.to_array(),
                    },
                    StandardMaterial::default(),
                ),
                FurnitureLook {
                    kind: Kind::Chest,
                    size,
                    seed: 1,
                },
                ItemContainer::default(),
            ))
            .id();
        let down = fighter(&mut app, "Smuggler 1", DVec3::ZERO, Vec3::NEG_Z);
        app.world.entity_mut(down).insert(MeshRenderer::new(
            Shape::Sphere {
                radius: 0.3,
                segments: 8,
            },
            StandardMaterial::default(),
        ));
        knock_out(&mut app, down);
        assert!(fits(&app.world, chest));
        assert_eq!(hideable(&mut app.world, h), Some((down, chest)));
        start_hiding(&mut app.world, down, chest);
        app.update_n((HIDE_AT / 0.05) as usize + 2);
        assert!(hidden(&app.world, down));
        assert!(!fits(&app.world, chest), "one body to a chest");
        assert!(!app.world.get::<MeshRenderer>(down).unwrap().visible);
        let p = app.world.get::<Transform>(down).unwrap().translation;
        assert!((p - DVec3::new(2.5, 0.0, 0.0)).length() < 0.01, "{p}");
        // Someone looking straight at the chest finds nothing.
        let mate = fighter(
            &mut app,
            "Smuggler 2",
            DVec3::new(2.5, 0.0, 2.0),
            Vec3::NEG_Z,
        );
        app.update_n(12);
        assert!(app.world.get::<Found>(down).is_none());
        assert!(app.world.get::<Waking>(mate).is_none());
        // Comes to: out of the chest, at its front, drawn again.
        engine_rpg::potions::rouse(&mut app.world, down, "out_cold");
        app.update_n(4);
        assert!(!hidden(&app.world, down));
        assert!(app.world.get::<MeshRenderer>(down).unwrap().visible);
        let p = app.world.get::<Transform>(down).unwrap().translation;
        assert!(p.distance(DVec3::new(2.5, 0.0, 0.0)) > 0.8, "{p}");
    }

    /// Someone killed with a blade bleeds: a pool spreading under them, which a mate in front
    /// finds (rousing the place) though there is no body to find.
    #[test]
    fn blood_spreads_under_the_knifed_and_is_found() {
        let mut app = app();
        let dead = fighter(&mut app, "Smuggler", DVec3::ZERO, Vec3::NEG_Z);
        app.world
            .get_mut::<engine_rpg::Vitals>(dead)
            .unwrap()
            .health = 0.0;
        app.world.write_message(Died {
            entity: dead,
            killer: None,
            cause: DamageKind::Pierce,
            point: DVec3::ZERO,
        });
        app.update_n(2);
        let pool = {
            let mut q = app.world.query_filtered::<Entity, With<Blood>>();
            q.iter(&app.world).next().expect("a pool")
        };
        let small = app.world.get::<Transform>(pool).unwrap().scale.x;
        app.update_n((BLOOD_GROW_S / 0.05) as usize);
        let big = app.world.get::<Transform>(pool).unwrap().scale.x;
        assert!(small < 0.1 && (big - BLOOD_R).abs() < 0.01, "{small} {big}");
        let mate = fighter(
            &mut app,
            "Smuggler 2",
            DVec3::new(0.0, 0.0, 2.0),
            Vec3::NEG_Z,
        );
        app.update_n(12);
        assert_eq!(app.world.get::<Found>(pool).map(|f| f.by), Some(mate));
        assert!(roused_at(&app.world, DVec3::ZERO) > 0.0);
        // Nobody to wake.
        assert!(app.world.get::<Waking>(mate).is_none());
    }

    /// With the animation's carry clips, a body is lifted onto the shoulder (the hero slowed to
    /// a walk), rides along, is set down where the hero stands, and lifted again is tipped into
    /// a chest and hidden; the hero's stride comes back.
    #[test]
    fn a_body_carried_on_the_shoulder_is_set_down_or_tipped_into_a_chest() {
        let mut app = app();
        app.insert_resource(CarryClips(true));
        let profile = engine_movement::profile::MovementProfile::default();
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                profile,
                Transform::from_translation(DVec3::new(1.0, 0.95, 0.0)),
            ))
            .id();
        let down = fighter(&mut app, "Smuggler 1", DVec3::ZERO, Vec3::NEG_Z);
        knock_out(&mut app, down);
        assert_eq!(liftable(&mut app.world, h), Some(down));
        lift(&mut app.world, down);
        let p = *app
            .world
            .get::<engine_movement::profile::MovementProfile>(h)
            .unwrap();
        assert!(p.sprint_speed <= CARRY_SPEED && p.jump_height == 0.0);
        // Stood behind their back (the clip's spot for one on their side), the body's root on
        // the hero's.
        let me = app.world.get::<Transform>(h).unwrap().translation;
        let want = carry_clip::lift_from(0).as_dvec3() + DVec3::Y * 0.95;
        assert!(me.distance(want) < 0.01, "{me} not {want}");
        let b = app.world.get::<Transform>(down).unwrap().translation;
        assert!(b.distance(me - DVec3::Y * 0.95) < 0.01, "{b}");
        assert_eq!(
            app.world
                .get::<AnimationParams>(h)
                .unwrap()
                .get(carry_clip::CARRYING_BODY),
            1.0
        );
        app.update_n((carry_clip::LIFT_BODY_SECS / 0.05) as usize + 2);
        assert_eq!(app.world.resource::<Carrying>().phase, CarryPhase::Holding);
        // Walked off: the body rides along.
        app.world.get_mut::<Transform>(h).unwrap().translation = DVec3::new(6.0, 0.95, 0.0);
        app.update();
        let b = app.world.get::<Transform>(down).unwrap().translation;
        assert!(b.distance(DVec3::new(6.0, 0.0, 0.0)) < 1.0, "{b}");
        put_down(&mut app.world, None);
        app.update_n((carry_clip::PUT_DOWN_SECS / 0.05) as usize + 2);
        assert!(carrying(&app.world).is_none());
        // Laid down ahead, their root where lying on their side puts it.
        let b = app.world.get::<Transform>(down).unwrap().translation;
        let want = DVec3::new(6.0, 0.0, 0.0) + carry_clip::put_down_root(false).as_dvec3();
        assert!(b.distance(want) < 0.01, "{b} not {want}");
        let p = *app
            .world
            .get::<engine_movement::profile::MovementProfile>(h)
            .unwrap();
        assert_eq!(p, profile);
        assert!(engine_rpg::potions::has(&app.world, down, "out_cold"));
        // Again, into a chest.
        let size = Vec3::new(1.0, 0.6, 0.6);
        let chest = app
            .world
            .spawn((
                Name::new("chest"),
                Transform::from_translation(DVec3::new(7.5, 0.3, 0.0)),
                MeshRenderer::new(
                    Shape::Cuboid {
                        size: size.to_array(),
                    },
                    StandardMaterial::default(),
                ),
                FurnitureLook {
                    kind: Kind::Chest,
                    size,
                    seed: 1,
                },
                ItemContainer::default(),
            ))
            .id();
        app.update();
        lift(&mut app.world, down);
        app.update_n((carry_clip::LIFT_BODY_SECS / 0.05) as usize + 2);
        assert_eq!(chest_by(&mut app.world, h), Some(chest));
        put_down(&mut app.world, Some(chest));
        // Squared up to the chest, the clip's reach off.
        let me = app.world.get::<Transform>(h).unwrap().translation;
        let off = DVec3::new(me.x - 7.5, 0.0, me.z).length();
        assert!(
            (off - f64::from(carry_clip::DUMP_AHEAD)).abs() < 0.01,
            "{off}"
        );
        app.update_n((carry_clip::DUMP_SECS / 0.05) as usize + 2);
        assert!(hidden(&app.world, down));
        assert!(carrying(&app.world).is_none());
        assert!(app.world.get::<HiddenIn>(down).unwrap().chest == chest);
    }
}
