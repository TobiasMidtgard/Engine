//! Alarm bells, and sleepers woken (the stealth page: a body found "raises the alarm").
//!
//! * **Bells.** An alarm bell hangs in a timber frame in the farm's yard ([`FARM_BELL`]), its
//!   rope down to hand height ([`AlarmBell`]). The audio module rings it ([`RingBell`]).
//! * **Rung over the dead.** One of the village's (not an outlaw, who blows a horn for his
//!   own instead) who finds the dead with a bell within [`NEAR_M`] shouts over the body
//!   (`alarm.rs`), then runs to the rope and hauls on it (the animation's `ring_alarm`: three
//!   strokes, [`BELL_PULLS`]). Each stroke swings the bell and rings it, a noise heard
//!   [`BELL_M`] round: sleepers near get up and come to their doors with a light (the NPC
//!   module's watch), anyone who fights comes to look. Story event `alarm_raised` (actor the
//!   ringer, target the body, item `bell`) at the first stroke.
//! * **The hero rings it** (E on the rope, "Ring the bell"): the same strokes, the noise drawing
//!   everyone in earshot to the bell, and away from wherever the hero means to be next. Story
//!   event `bell_rung` (actor the hero).
//! * **Woken.** Standing (not crouched) by someone asleep in their own bed, E wakes them
//!   ("Wake Ostrow"): the hero steps to the bedside, bends over and shakes their shoulder
//!   (`wake_sleeper`); they jolt awake and get out of bed (`woke_in_bed`), stand looking at the
//!   hero a while (the NPC module's roused sleeper, "Who's there?"), and go back to bed. Story
//!   event `woke` (actor the hero, target them). In someone's house at night, that is being
//!   seen there.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::core::registry::call_api;
use engine::prelude::*;
use engine::render::{MeshRenderer, Shape, StandardMaterial};
use engine::world::animation::{AnimationParams, AnimationTrigger};
use engine::world::interact::{Interact, Interactable};
use engine::world::physics::{Collider, RigidBody};
use engine::world::{MoveIntent, NoiseEvent, Saved, StoryEvent};
use engine_anim::build::humanoid::{
    BELL_PULLS, BELL_ROPE_AT, BELL_ROPE_TOP, RING_ALARM_CLIP, RING_ALARM_SECS, SLEEP, WAKE_SLEEPER,
    WOKE_IN_BED,
};
use engine_audio::bells::{Bell, BellKind, RingBell, Ringing as Peal};
use engine_npc::watch::{Night, Roused};
use engine_npc::{NpcBrain, NpcOrder};
use engine_ui::screens::ScreenRegistry;
use engine_ui::toast::{self, ToastKind};
use serde_json::json;

use crate::flow::hero;
use crate::stage::{Site, stage_id};

/// The farm's bell frame, in the farm's frame (the ground under the middle of its beam): in
/// the yard between the house and the shed, behind the well.
pub const FARM_BELL: DVec3 = DVec3::new(0.5, 0.0, -6.5);
/// Each stroke is heard this far, m.
pub const BELL_M: f32 = 150.0;
/// One who finds the dead runs to a bell this near, m.
pub const NEAR_M: f64 = 40.0;
/// Close enough to the rope's spot to take hold, m; and how long one runs for it before
/// giving up, s.
const THERE_M: f64 = 0.45;
const RUN_FOR_S: f32 = 25.0;
/// The rope is reached this far off, m (from the hero's middle to the rope's).
const ROPE_REACH: f32 = 2.2;
/// The hero hears of a bell rung this near, m.
const TOLD_M: f64 = 160.0;
/// The bell's mass (the audio's note), kg.
const BELL_KG: f32 = 90.0;
/// A stroke swings the bell this far (degrees) and back, a swing this long (s), dying away
/// over so long (s).
const SWING_DEG: f32 = 34.0;
const SWING_S: f32 = 1.15;
const SWING_FADE_S: f32 = 1.6;
/// Someone asleep this near (feet to their spot, flat) can be woken, m.
const WAKE_REACH: f64 = 2.0;
/// The frame's beam height and where the rope hangs from it (the frame's x), m.
const BEAM_Y: f32 = 4.4;
const ROPE_X: f32 = 0.42;
/// The bell's pivot under the beam, m.
const PIVOT_Y: f32 = 4.2;

/// An alarm bell: where its rope hangs, what swings, who rings it.
#[derive(Component, Debug, Clone)]
pub struct AlarmBell {
    /// The ground under the rope (world).
    pub rope_at: DVec3,
    /// The way one ringing it faces (flat).
    pub face: Vec3,
    /// The rope (hidden while someone with the animation's own rope in hand rings it).
    pub rope: Option<Entity>,
    /// What swings: (entity, offset from the pivot, turn), at rest.
    pub swings: Vec<(Entity, Vec3, Quat)>,
    pub pivot: DVec3,
    /// The swing's axis (the beam's, world).
    pub axis: Vec3,
    /// The swing now: how far (degrees, dying away) and how long since the stroke, s.
    pub amp: f32,
    pub t: f32,
    /// Who rings it now.
    pub by: Option<Entity>,
}

impl AlarmBell {
    /// Where one ringing it stands (feet): the rope at the animation's [`BELL_ROPE_AT`] in
    /// their frame.
    pub fn spot(&self) -> DVec3 {
        let turn = Quat::from_rotation_arc(Vec3::NEG_Z, self.face);
        self.rope_at - (turn * BELL_ROPE_AT).with_y(0.0).as_dvec3()
    }
}

/// Someone ringing a bell: running to it, then hauling on its rope.
#[derive(Component, Debug, Clone, Copy)]
pub struct Ringing {
    pub bell: Entity,
    /// The body they found (the story's target), if over one.
    pub body: Option<Entity>,
    pub t: f32,
    /// Still on the way to the rope.
    pub going: bool,
    /// Strokes rung.
    pub struck: usize,
    errand: bool,
    /// The order they had before.
    order: Option<NpcOrder>,
}

/// The prompt over whoever the hero could wake.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct WakeReach {
    pub sleeper: Option<Entity>,
    /// Whose own use (talk) steps aside meanwhile.
    hushed: Option<Entity>,
}

fn timber() -> StandardMaterial {
    StandardMaterial::hex(0x4a3828).with_roughness(0.85)
}

fn bronze() -> StandardMaterial {
    StandardMaterial::hex(0x8c6b3c)
        .with_metallic(1.0)
        .with_roughness(0.32)
}

fn iron() -> StandardMaterial {
    StandardMaterial::hex(0x2c2c2e)
        .with_metallic(0.9)
        .with_roughness(0.55)
}

fn hemp() -> StandardMaterial {
    StandardMaterial::hex(0x9a8358).with_roughness(0.92)
}

fn shingle() -> StandardMaterial {
    StandardMaterial::hex(0x5b4a3a).with_roughness(0.9)
}

fn cyl(radius: f32, height: f32) -> Shape {
    Shape::Cylinder {
        radius,
        height,
        segments: 20,
    }
}

fn cuboid(size: [f32; 3]) -> Shape {
    Shape::RoundedCuboid {
        size,
        radius: 0.015,
        segments: 0,
    }
}

/// Puts up a bell frame with its ground at `at`, its beam turned `yaw` (radians) from the x
/// axis: two posts braced at the feet, the beam under a little roof, the bell on its yoke and
/// the rope from the beam's end; the posts solid.
pub fn put_up(world: &mut World, name: &str, at: DVec3, yaw: f32) -> Entity {
    let turn = Quat::from_rotation_y(yaw);
    let place = |local: Vec3| at + (turn * local).as_dvec3();
    let piece = |world: &mut World,
                 what: &str,
                 shape: Shape,
                 mat: StandardMaterial,
                 local: Vec3,
                 r: Quat,
                 solid: Option<Vec3>| {
        let mut e = world.spawn((
            Name::new(what.to_string()),
            Transform::from_translation(place(local)).with_rotation(turn * r),
            GlobalTransform::default(),
            MeshRenderer::new(shape, mat),
        ));
        if let Some(half) = solid {
            e.insert((RigidBody::fixed(), Collider::cuboid(half)));
        }
        e.id()
    };
    for x in [-0.85, 0.85] {
        piece(
            world,
            "alarm post",
            cuboid([0.18, BEAM_Y + 0.1, 0.18]),
            timber(),
            Vec3::new(x, (BEAM_Y + 0.1) * 0.5, 0.0),
            Quat::IDENTITY,
            Some(Vec3::new(0.09, (BEAM_Y + 0.1) * 0.5, 0.09)),
        );
        for side in [-1.0f32, 1.0] {
            piece(
                world,
                "alarm brace",
                cuboid([0.1, 1.25, 0.1]),
                timber(),
                Vec3::new(x, 0.5, side * 0.36),
                Quat::from_rotation_x(side * 0.62),
                None,
            );
        }
    }
    piece(
        world,
        "alarm beam",
        cuboid([2.1, 0.2, 0.22]),
        timber(),
        Vec3::new(0.0, BEAM_Y, 0.0),
        Quat::IDENTITY,
        None,
    );
    for side in [-1.0f32, 1.0] {
        piece(
            world,
            "alarm roof",
            cuboid([2.4, 0.05, 0.62]),
            shingle(),
            Vec3::new(0.0, BEAM_Y + 0.33, side * 0.25),
            Quat::from_rotation_x(side * 0.56),
            None,
        );
    }
    // The pulley block the rope runs from, and the rope.
    piece(
        world,
        "alarm pulley",
        cuboid([0.12, 0.16, 0.12]),
        iron(),
        Vec3::new(ROPE_X, BEAM_Y - 0.17, 0.0),
        Quat::IDENTITY,
        None,
    );
    let low = 0.75;
    let top = BELL_ROPE_TOP.min(BEAM_Y - 0.2);
    let rope = piece(
        world,
        "bell rope",
        cyl(0.017, top - low),
        hemp(),
        Vec3::new(ROPE_X, (top + low) * 0.5, 0.0),
        Quat::IDENTITY,
        None,
    );
    world.entity_mut(rope).insert(Interactable {
        verb: "Ring the bell".into(),
        reach_m: ROPE_REACH,
        ..Default::default()
    });
    // What swings, from the pivot under the beam: the yoke, the bell's waist, crown and lip.
    let pivot = place(Vec3::new(0.0, PIVOT_Y, 0.0));
    let swings_local: [(&str, Shape, StandardMaterial, Vec3, Vec3); 4] = [
        (
            "alarm yoke",
            cuboid([0.62, 0.13, 0.15]),
            timber(),
            Vec3::new(0.0, 0.02, 0.0),
            Vec3::ONE,
        ),
        (
            "alarm bell crown",
            Shape::Sphere {
                radius: 0.22,
                segments: 18,
            },
            bronze(),
            Vec3::new(0.0, -0.16, 0.0),
            Vec3::new(1.0, 0.6, 1.0),
        ),
        (
            name,
            cyl(0.235, 0.34),
            bronze(),
            Vec3::new(0.0, -0.34, 0.0),
            Vec3::ONE,
        ),
        (
            "alarm bell lip",
            Shape::Cone {
                radius: 0.32,
                height: 0.16,
                segments: 20,
            },
            bronze(),
            Vec3::new(0.0, -0.55, 0.0),
            Vec3::ONE,
        ),
    ];
    let mut swings = Vec::new();
    let mut body = None;
    for (what, shape, mat, off, scale) in swings_local {
        let e = world
            .spawn((
                Name::new(what.to_string()),
                Transform::from_translation(pivot + (turn * off).as_dvec3())
                    .with_rotation(turn)
                    .with_scale(scale),
                GlobalTransform::default(),
                MeshRenderer::new(shape, mat),
            ))
            .id();
        if what == name {
            body = Some(e);
        }
        swings.push((e, turn * off, turn));
    }
    let bell = body.unwrap_or(rope);
    let face = (turn * Vec3::NEG_Z).with_y(0.0).normalize_or(Vec3::NEG_Z);
    world.entity_mut(bell).insert((
        Bell {
            kind: BellKind::Tower,
            mass_kg: BELL_KG,
            hours: false,
        },
        AlarmBell {
            rope_at: place(Vec3::new(ROPE_X, 0.0, 0.0)),
            face,
            rope: Some(rope),
            swings,
            pivot,
            axis: turn * Vec3::X,
            amp: 0.0,
            t: 0.0,
            by: None,
        },
    ));
    bell
}

/// The farm's bell (`Startup`).
fn farm_bell(world: &mut World) {
    if world.query::<&AlarmBell>().iter(world).next().is_some() {
        return;
    }
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    // Turned so one ringing it looks out over the yard.
    put_up(
        world,
        "Farm alarm bell",
        site.at(FARM_BELL),
        std::f32::consts::PI,
    );
    watch_chest(world, site.at(FARM_BELL), std::f32::consts::PI);
}

/// The watch's chest at the foot of a bell frame (`at`, `yaw` as the frame's): a lantern, a
/// horn and the like, and big enough to hide a body in (bodies.rs), so the watch looks in it
/// when one of theirs goes missing (watch.rs).
pub fn watch_chest(world: &mut World, at: DVec3, yaw: f32) -> Entity {
    watch_chest_named(world, "watch chest", at, yaw)
}

/// The West End's watch chest, by its post at the lane's mouth (`Update`, until it is there).
fn post_chest(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = 2.0;
    const NAME: &str = "westend watch chest";
    let mut post = None;
    for (n, t) in world.query::<(&Name, &Transform)>().iter(world) {
        match n.as_str() {
            NAME => return,
            "westend watch post" => post = Some(t.translation),
            _ => {}
        }
    }
    let Some(at) = post else { return };
    // The post looks down the lane's +X to the road; the chest to its left, against the
    // smithy's side, out of the way.
    let f = (crate::village::lane(1.0, 0.0) - crate::village::lane(0.0, 0.0))
        .as_vec3()
        .normalize_or(Vec3::X);
    let yaw = (-f.x).atan2(-f.z);
    watch_chest_named(world, NAME, at, yaw);
}

/// [`watch_chest`] named `name` (its saved id too).
pub fn watch_chest_named(world: &mut World, name: &str, at: DVec3, yaw: f32) -> Entity {
    let turn = Quat::from_rotation_y(yaw);
    let size = Vec3::new(1.0, 0.55, 0.55);
    let p = at + (turn * Vec3::new(-1.6, size.y * 0.5, 0.35)).as_dvec3();
    world
        .spawn((
            Name::new(name.to_string()),
            Transform::from_translation(p).with_rotation(turn),
            GlobalTransform::default(),
            MeshRenderer::new(cuboid(size.to_array()), timber()),
            crate::builder::FurnitureLook {
                kind: showcase::furniture::Kind::Chest,
                size,
                seed: 7,
            },
            engine_rpg::ItemContainer {
                owner: Some(crate::village::WATCH.into()),
                ..engine_rpg::ItemContainer::with_loot("Watch chest", "watch_box")
            },
            RigidBody::fixed(),
            Collider::cuboid(size * 0.5),
            stage_id(name),
            Saved,
        ))
        .id()
}

/// The nearest bell within `within` m of `p` that nobody rings.
pub fn nearest(world: &mut World, p: DVec3, within: f64) -> Option<Entity> {
    world
        .query::<(Entity, &AlarmBell)>()
        .iter(world)
        .filter(|(_, b)| b.by.is_none())
        .map(|(e, b)| (e, b.rope_at.distance(p)))
        .filter(|&(_, d)| d <= within)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _)| e)
}

/// Whether `e` is an outlaw (a bandit blows his horn for his own, and rings no village's bell).
pub fn outlaw(world: &World, e: Entity) -> bool {
    world
        .get::<engine_rpg::Opinion>(e)
        .is_some_and(|o| o.faction == "bandit" || o.outlook == "bandits")
}

fn trigger(world: &mut World, e: Entity, name: &str) {
    world.write_message(AnimationTrigger {
        entity: e,
        name: name.into(),
    });
}

fn feet_of(world: &World, e: Entity) -> Option<DVec3> {
    let t = world.get::<Transform>(e)?;
    Some(if world.get::<crate::Hero>(e).is_some() {
        t.translation - DVec3::Y * 0.95
    } else {
        t.translation
    })
}

fn set_rope(world: &mut World, bell: Entity, shown: bool) {
    let rope = world.get::<AlarmBell>(bell).and_then(|b| b.rope);
    if let Some(r) = rope
        && let Some(mut m) = world.get_mut::<MeshRenderer>(r)
        && m.visible != shown
    {
        m.visible = shown;
    }
}

fn hold(world: &mut World, e: Entity, at: DVec3) {
    if let Some(mut b) = world.get_mut::<NpcBrain>(e) {
        b.order = Some(NpcOrder::Hold { at });
    }
}

fn let_go(world: &mut World, e: Entity, order: Option<NpcOrder>) {
    if let Some(mut b) = world.get_mut::<NpcBrain>(e)
        && matches!(
            b.order,
            Some(NpcOrder::Hold { .. } | NpcOrder::MoveTo { .. })
        )
    {
        b.order = order;
    }
}

/// Sends `ringer` running to `bell` to ring it (over `body`, if over one); `order` is the one
/// it goes back to after.
pub fn send(
    world: &mut World,
    ringer: Entity,
    bell: Entity,
    body: Option<Entity>,
    order: Option<NpcOrder>,
) {
    let Some(b) = world.get::<AlarmBell>(bell).cloned() else {
        let_go(world, ringer, order);
        return;
    };
    let spot = b.spot();
    let look = b.rope_at + DVec3::Y * 1.2;
    let errand = call_api(
        world,
        "npc.errand",
        json!({"who": ringer.to_bits(), "task": "go_to", "at": [spot.x, spot.y, spot.z],
               "facing": [look.x, look.y, look.z], "run": true, "name": "rpg.ring_bell"}),
    )
    .is_ok();
    if !errand && let Some(mut br) = world.get_mut::<NpcBrain>(ringer) {
        br.order = Some(NpcOrder::MoveTo { at: spot });
    }
    if let Some(mut ab) = world.get_mut::<AlarmBell>(bell) {
        ab.by = Some(ringer);
    }
    world.entity_mut(ringer).insert(Ringing {
        bell,
        body,
        t: 0.0,
        going: true,
        struck: 0,
        errand,
        order,
    });
}

/// The hero takes hold of `bell`'s rope and rings it.
pub fn hero_rings(world: &mut World, h: Entity, bell: Entity) {
    if world.get::<Ringing>(h).is_some() || busy_elsewhere(world) {
        return;
    }
    let Some(b) = world.get::<AlarmBell>(bell).cloned() else {
        return;
    };
    if b.by.is_some() {
        return;
    }
    crate::flow::place_hero(world, h, b.spot(), b.face);
    trigger(world, h, RING_ALARM_CLIP);
    if let Some(mut ab) = world.get_mut::<AlarmBell>(bell) {
        ab.by = Some(h);
    }
    world.insert_resource(HeroRinging);
    world.entity_mut(h).insert(Ringing {
        bell,
        body: None,
        t: 0.0,
        going: false,
        struck: 0,
        errand: false,
        order: None,
    });
}

fn busy_elsewhere(world: &World) -> bool {
    crate::delve::busy(world)
}

/// The hero has hold of a bell's rope.
#[derive(Resource, Debug, Clone, Copy)]
struct HeroRinging;

/// Whether the hero is ringing a bell (the hands busy).
pub fn busy(world: &World) -> bool {
    world.contains_resource::<HeroRinging>()
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

/// One stroke: the bell swings and rings, heard far; the first is the alarm's word.
fn strike(world: &mut World, ringer: Entity, r: &Ringing) {
    let Some(mut b) = world.get_mut::<AlarmBell>(r.bell) else {
        return;
    };
    b.amp = SWING_DEG;
    b.t = 0.0;
    let at = b.pivot;
    world.write_message(RingBell {
        bell: Some(r.bell),
        position: at,
        kind: None,
        ringing: Peal::Once,
    });
    world.write_message(NoiseEvent {
        position: at,
        radius: BELL_M,
        source: Some(ringer),
    });
    if r.struck > 0 {
        return;
    }
    let is_hero = world.get::<crate::Hero>(ringer).is_some();
    let kind = if is_hero { "bell_rung" } else { "alarm_raised" };
    world.write_message(StoryEvent {
        kind: kind.into(),
        actor: Some(ringer),
        target: r.body,
        item: "bell".into(),
        ..Default::default()
    });
    if !is_hero {
        // The watch comes to the bell.
        let _ = call_api(
            world,
            "npc.alert",
            json!({"position": [at.x, at.y - 3.0, at.z], "radius": BELL_M}),
        );
    }
    let near = hero(world)
        .and_then(|h| world.get::<Transform>(h))
        .is_some_and(|t| t.translation.distance(at) <= TOLD_M);
    if near && world.contains_resource::<ScreenRegistry>() {
        let (title, text) = if is_hero {
            (
                "The bell rings out".to_string(),
                "Everyone within earshot will come to look.".to_string(),
            )
        } else {
            (
                format!("{} rings the alarm bell", name_of(world, ringer)),
                "The whole place is waking. They will be looking for you.".to_string(),
            )
        };
        toast::notify(world, ToastKind::Bad, "ui_search", &title, &text, 5.0);
    }
}

/// Ringers on their way and at the rope (`Update`).
fn ring(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let all: Vec<(Entity, Ringing)> = world
        .query::<(Entity, &Ringing)>()
        .iter(world)
        .map(|(e, r)| (e, *r))
        .collect();
    for (e, mut r) in all {
        let down = world
            .get::<engine_rpg::Vitals>(e)
            .is_some_and(|v| v.down || v.health <= 0.0)
            || engine_rpg::takedowns::senseless(world, e);
        let bell = world.get::<AlarmBell>(r.bell).cloned();
        r.t += dt;
        let Some(b) = bell else {
            finish(world, e, r);
            continue;
        };
        if down || (r.going && r.t > RUN_FOR_S) || (!r.going && r.t >= RING_ALARM_SECS) {
            finish(world, e, r);
            continue;
        }
        if r.going {
            let spot = b.spot();
            let near = feet_of(world, e).is_some_and(|f| (f - spot).with_y(0.0).length() < THERE_M);
            if !near {
                world.entity_mut(e).insert(r);
                continue;
            }
            // Hold of the rope: put just so, held there, and the hauls begin.
            if r.errand {
                let _ = call_api(
                    world,
                    "npc.errand",
                    json!({"who": e.to_bits(), "off": true}),
                );
                r.errand = false;
            }
            if let Some(mut t) = world.get_mut::<Transform>(e) {
                t.translation = DVec3::new(spot.x, t.translation.y, spot.z);
                if let Some(q) = crate::alarm::facing_turn(b.face) {
                    t.rotation = q;
                }
            }
            hold(world, e, spot);
            trigger(world, e, RING_ALARM_CLIP);
            set_rope(world, r.bell, false);
            r.going = false;
            r.t = 0.0;
        }
        while r.struck < BELL_PULLS.len() && r.t >= BELL_PULLS[r.struck] {
            strike(world, e, &r);
            r.struck += 1;
        }
        world.entity_mut(e).insert(r);
    }
}

/// Done ringing (or never got there): the rope back, the bell free, their order back.
fn finish(world: &mut World, e: Entity, r: Ringing) {
    world.entity_mut(e).remove::<Ringing>();
    if world.get::<crate::Hero>(e).is_some() {
        world.remove_resource::<HeroRinging>();
    }
    set_rope(world, r.bell, true);
    if let Some(mut b) = world.get_mut::<AlarmBell>(r.bell)
        && b.by == Some(e)
    {
        b.by = None;
    }
    if r.errand {
        let _ = call_api(
            world,
            "npc.errand",
            json!({"who": e.to_bits(), "off": true}),
        );
    }
    let_go(world, e, r.order);
}

/// The bells swing after a stroke, dying away (`Update`).
fn swing(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let mut q = world.query::<&mut AlarmBell>();
    let mut moves: Vec<(Entity, DVec3, Quat)> = Vec::new();
    for mut b in q.iter_mut(world) {
        if b.amp <= 0.0 {
            continue;
        }
        b.t += dt;
        b.amp *= (-dt / SWING_FADE_S).exp();
        if b.amp < 0.3 {
            b.amp = 0.0;
        }
        // Back at rest once it has died away.
        let angle = b.amp * (std::f32::consts::TAU * b.t / SWING_S).sin();
        let r = Quat::from_axis_angle(b.axis, angle.to_radians());
        for &(e, off, turn) in &b.swings {
            moves.push((e, b.pivot + (r * off).as_dvec3(), r * turn));
        }
    }
    for (e, at, rot) in moves {
        if let Some(mut t) = world.get_mut::<Transform>(e) {
            t.translation = at;
            t.rotation = rot;
        }
    }
}

/// Whether `e` sleeps in their own bed.
fn asleep(world: &World, e: Entity) -> bool {
    crate::takedown::asleep_in_bed(world, e)
}

/// Whoever the hero could wake now: asleep in their own bed, within reach, the hero standing.
pub fn sleeper_near(world: &mut World, h: Entity) -> Option<Entity> {
    if world.get::<MoveIntent>(h).is_some_and(|m| m.crouch)
        || busy_elsewhere(world)
        || world.get::<Ringing>(h).is_some()
    {
        return None;
    }
    let me = feet_of(world, h)?;
    let mut q =
        world.query_filtered::<(Entity, &Transform), With<engine_npc::days::ResidentState>>();
    let near: Vec<(Entity, f64)> = q
        .iter(world)
        .map(|(e, t)| (e, (t.translation - me).with_y(0.0).length()))
        .filter(|&(_, d)| d <= WAKE_REACH)
        .collect();
    near.into_iter()
        .filter(|&(e, _)| e != h && asleep(world, e))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _)| e)
}

/// `h` (the hero, or a villager waking their house, searches.rs) wakes `sleeper`: at the
/// bedside (if there is room), the shake, and they get up.
pub fn wake(world: &mut World, h: Entity, sleeper: Entity) {
    let Some(vt) = world.get::<Transform>(sleeper).copied() else {
        return;
    };
    let (spot, face) = crate::takedown::bedside(world, h, &vt);
    let room = crate::takedown::room_at(world, spot, [h, sleeper]);
    if world.get::<crate::Hero>(h).is_some() {
        if room {
            crate::flow::place_hero(world, h, spot, face);
        } else if let Some(me) = feet_of(world, h) {
            let to = (vt.translation - me).as_vec3().with_y(0.0);
            crate::flow::face(world, h, to.normalize_or(face));
        }
    } else if let Some(mut t) = world.get_mut::<Transform>(h) {
        if room {
            t.translation = DVec3::new(spot.x, t.translation.y, spot.z);
        }
        let to = (vt.translation - t.translation).as_vec3().with_y(0.0);
        if let Some(q) = crate::alarm::facing_turn(if room { face } else { to }) {
            t.rotation = q;
        }
    }
    trigger(world, h, WAKE_SLEEPER);
    trigger(world, sleeper, WOKE_IN_BED);
    let mut p = world
        .get::<AnimationParams>(sleeper)
        .cloned()
        .unwrap_or_default();
    p.set(SLEEP, 0.0);
    world.entity_mut(sleeper).insert(p);
    // Up and looking at whoever woke them, where they lay; then back to bed (the NPC
    // module's roused sleeper).
    let noise = world
        .get::<Transform>(h)
        .map_or(vt.translation, |t| t.translation);
    let now = world.resource::<Time>().elapsed_secs_f64();
    if let Some(mut n) = world.get_resource_mut::<Night>() {
        n.roused.retain(|r| r.0 != sleeper);
        n.roused.push((
            sleeper,
            Roused {
                noise,
                door: vt.translation,
                since: now,
                said: false,
            },
        ));
    }
    world.write_message(StoryEvent {
        kind: "woke".into(),
        actor: Some(h),
        target: Some(sleeper),
        item: "shaken".into(),
        ..Default::default()
    });
}

/// The prompts: the rope's (enabled while nobody rings it) and the one over a sleeper; E on
/// either (`Update`).
fn offer(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let uses: Vec<Interact> = world
        .get_resource::<Messages<Interact>>()
        .map(|m| seen.read(m).copied().collect())
        .unwrap_or_default();
    let Some(h) = hero(world) else { return };
    // The ropes.
    let ropes: Vec<(Entity, Entity, bool)> = world
        .query::<(Entity, &AlarmBell)>()
        .iter(world)
        .filter_map(|(e, b)| b.rope.map(|r| (e, r, b.by.is_none())))
        .collect();
    for &(bell, rope, free) in &ropes {
        if let Some(mut i) = world.get_mut::<Interactable>(rope)
            && i.enabled != free
        {
            i.enabled = free;
        }
        if free && uses.iter().any(|u| u.target == rope) {
            hero_rings(world, h, bell);
        }
    }
    // The sleeper's prompt.
    let mut q = world.query::<(Entity, &WakeReach)>();
    let reach = q.iter(world).next().map(|(e, r)| (e, *r));
    let (pe, was) = match reach {
        Some(r) => r,
        None => {
            let e = world
                .spawn((
                    Name::new("wake a sleeper"),
                    WakeReach::default(),
                    Transform::default(),
                    GlobalTransform::default(),
                    Interactable {
                        verb: "Wake them".into(),
                        reach_m: 2.6,
                        enabled: false,
                        ..Default::default()
                    },
                ))
                .id();
            (e, WakeReach::default())
        }
    };
    if uses.iter().any(|u| u.target == pe)
        && let Some(s) = was.sleeper
        && asleep(world, s)
    {
        wake(world, h, s);
    }
    let sleeper = sleeper_near(world, h);
    // Their own use (talk) steps aside while the wake is offered.
    let mut hushed = was.hushed;
    if let Some(old) = was.hushed
        && sleeper != Some(old)
    {
        if let Some(mut i) = world.get_mut::<Interactable>(old) {
            i.enabled = true;
        }
        hushed = None;
    }
    if let Some(s) = sleeper
        && let Some(mut i) = world.get_mut::<Interactable>(s)
        && i.enabled
    {
        i.enabled = false;
        hushed = Some(s);
    }
    let head = sleeper.and_then(|s| {
        world
            .get::<Transform>(s)
            .map(|t| t.translation + DVec3::Y * 0.7)
    });
    if let (Some(at), Some(mut t)) = (head, world.get_mut::<Transform>(pe)) {
        t.translation = at;
    }
    let verb = sleeper.map_or_else(
        || "Wake them".to_string(),
        |s| format!("Wake {}", name_of(world, s)),
    );
    if let Some(mut i) = world.get_mut::<Interactable>(pe) {
        let on = sleeper.is_some();
        if i.enabled != on || (on && i.verb != verb) {
            i.enabled = on;
            i.verb = verb;
        }
    }
    if let Some(mut r) = world.get_mut::<WakeReach>(pe)
        && (r.sleeper != sleeper || r.hushed != hushed)
    {
        r.sleeper = sleeper;
        r.hushed = hushed;
    }
}

/// The tour's ringing: whoever `ringer` is (the hero, or anyone sent to it), at the nearest
/// bell.
pub fn tour_ring(world: &mut World, ringer: Entity) {
    let Some(p) = feet_of(world, ringer) else {
        return;
    };
    let Some(bell) = nearest(world, p, 500.0) else {
        tracing::warn!("tour: no bell");
        return;
    };
    if world.get::<crate::Hero>(ringer).is_some() {
        hero_rings(world, ringer, bell);
    } else {
        let order = world.get::<NpcBrain>(ringer).and_then(|b| b.order);
        send(world, ringer, bell, None, order);
    }
}

pub fn register(app: &mut App) {
    app.add_systems(Startup, farm_bell)
        .add_systems(Update, (offer, ring, swing).chain())
        .add_systems(Update, post_chest);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::message::Message;
    use engine::core::time::TimeSource;

    fn app() -> App {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 20.0,
            });
        app.add_plugins(engine::world::WorldPlugin);
        app.add_message::<RingBell>();
        app.world.init_resource::<Night>();
        app.add_systems(Update, (ring, swing).chain());
        app
    }

    fn sent<M: Message + Clone>(app: &App) -> Vec<M> {
        let m = app.world.resource::<Messages<M>>();
        m.get_cursor().read(m).cloned().collect()
    }

    /// The frame stands where it is put; the ringer's spot has the rope at the animation's
    /// place in their frame, facing the frame.
    #[test]
    fn the_ringer_stands_with_the_rope_where_the_clip_has_it() {
        let mut app = app();
        let at = DVec3::new(10.0, 0.0, -5.0);
        let bell = put_up(&mut app.world, "Test alarm bell", at, 0.7);
        let b = app.world.get::<AlarmBell>(bell).unwrap().clone();
        assert!(app.world.get::<Bell>(bell).is_some_and(|b| !b.hours));
        let spot = b.spot();
        let turn = Quat::from_rotation_arc(Vec3::NEG_Z, b.face);
        let rope_in_frame = turn.inverse() * (b.rope_at - spot).as_vec3();
        assert!(
            (rope_in_frame - BELL_ROPE_AT).length() < 1e-4,
            "{rope_in_frame}"
        );
        assert!((b.rope_at - at).with_y(0.0).length() < 0.5);
        assert!(b.pivot.y > 4.0 && b.swings.len() == 4);
        let rope = b.rope.unwrap();
        assert_eq!(
            app.world.get::<Interactable>(rope).unwrap().verb,
            "Ring the bell"
        );
    }

    /// One sent to the bell runs to it, hauls three strokes (each heard far, the bell
    /// swinging, the rope hidden meanwhile), then goes back to its order.
    #[test]
    fn a_ringer_runs_to_the_rope_and_rings_three_strokes() {
        let mut app = app();
        let bell = put_up(&mut app.world, "Test alarm bell", DVec3::ZERO, 0.0);
        let rope = app.world.get::<AlarmBell>(bell).unwrap().rope.unwrap();
        let watch = app
            .world
            .spawn((Transform::from_xyz(6.0, 0.0, 4.0), NpcBrain::default()))
            .id();
        send(&mut app.world, watch, bell, None, None);
        assert!(app.world.get::<Ringing>(watch).unwrap().going);
        assert_eq!(app.world.get::<AlarmBell>(bell).unwrap().by, Some(watch));
        app.update();
        assert!(
            app.world.get::<Ringing>(watch).unwrap().going,
            "not there yet"
        );
        // Arrived (the errand walks it; here it is put there).
        let spot = app.world.get::<AlarmBell>(bell).unwrap().spot();
        app.world.get_mut::<Transform>(watch).unwrap().translation = spot;
        app.update();
        let r = *app.world.get::<Ringing>(watch).unwrap();
        assert!(!r.going);
        let t: Vec<AnimationTrigger> = sent(&app);
        assert!(
            t.iter()
                .any(|t| t.entity == watch && t.name == RING_ALARM_CLIP)
        );
        assert!(!app.world.get::<MeshRenderer>(rope).unwrap().visible);
        let mut rings = app.world.resource::<Messages<RingBell>>().get_cursor();
        let mut noises = app.world.resource::<Messages<NoiseEvent>>().get_cursor();
        let mut strokes = 0;
        let mut loud = 0;
        let mut swung = 0.0f32;
        for _ in 0..((RING_ALARM_SECS / 0.05) as usize + 4) {
            app.update();
            strokes += rings
                .read(app.world.resource::<Messages<RingBell>>())
                .count();
            loud += noises
                .read(app.world.resource::<Messages<NoiseEvent>>())
                .filter(|n| n.source == Some(watch) && n.radius >= BELL_M)
                .count();
            swung = swung.max(app.world.get::<AlarmBell>(bell).unwrap().amp);
        }
        assert_eq!(strokes, BELL_PULLS.len());
        assert_eq!(loud, BELL_PULLS.len());
        assert!(swung > 20.0, "{swung}");
        assert!(app.world.get::<Ringing>(watch).is_none());
        assert!(app.world.get::<MeshRenderer>(rope).unwrap().visible);
        assert_eq!(app.world.get::<AlarmBell>(bell).unwrap().by, None);
        assert!(app.world.get::<NpcBrain>(watch).unwrap().order.is_none());
    }

    /// The bell swings out and back after a stroke and comes to rest.
    #[test]
    fn a_struck_bell_swings_and_comes_to_rest() {
        let mut app = app();
        let bell = put_up(&mut app.world, "Test alarm bell", DVec3::ZERO, 0.0);
        let rest = *app.world.get::<Transform>(bell).unwrap();
        app.world.get_mut::<AlarmBell>(bell).unwrap().amp = SWING_DEG;
        app.update_n(5);
        let out = *app.world.get::<Transform>(bell).unwrap();
        assert!(out.rotation.angle_between(rest.rotation).to_degrees() > 10.0);
        app.update_n(200);
        assert_eq!(app.world.get::<AlarmBell>(bell).unwrap().amp, 0.0);
        let after = *app.world.get::<Transform>(bell).unwrap();
        assert!(after.rotation.angle_between(rest.rotation) < 1e-4);
        assert!((after.translation - rest.translation).length() < 1e-6);
    }
}
