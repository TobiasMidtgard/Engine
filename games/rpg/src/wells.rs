//! Water from the well: the wells are where the villages draw their water, and where a
//! bucket line fills its buckets when something is burning. The hero draws a bucket up hand
//! over hand, carries it, and throws it on a fire or tips it into Halfbell's horse trough.
//!
//! * **The wells.** The farm's, the West End's and Halfbell's each get a spot of NPC AI's
//!   `well` kind at their middle ([`find`]): until now none had one, so no household fetched
//!   its water morning and evening, nobody washed at a well, and when a house burned nobody
//!   ran for buckets (NPC AI's fire roles hand buckets only where there is a well). Each gets
//!   a bucket standing on its rim, on its rope from the windlass ([`Well`], drawn here).
//! * **Drawing.** "Draw water" at a well ([`draw`]): the hero is stood at its lip (between
//!   the windlass posts where it has a windlass), facing it, held there, and the bucket goes
//!   over the rim and down ([`LOWER_S`]) and is hauled up hand over hand (the animation's
//!   `draw_water`, [`HAUL_S`], the rope from the axle down through the fists to a coil on the
//!   ground), coming up out of the water a pull at a time, dripping; then it is swung off the
//!   rope into the right hand ([`LAND_S`]) and carried (the animation's `carry`), the keys
//!   given back. The move keys give it up.
//! * **Throwing.** With a full bucket near something burning (not a kept fire in a hearth),
//!   "Throw the water" ([`throw`]): the hero turns to it and heaves the water at it (the
//!   animation's `throw`); it flies in a stream from the bucket's mouth and lands on the
//!   flames' edge ([`errands::bucket`], as the villagers' buckets do), where the fire module
//!   cools and wets what burns ([`Douse`]): steam, the ground wet. A companion near cheers it
//!   on, and likes a job of work.
//! * **The trough.** "Water the horses" at Halfbell's trough tips a bucket into it: the water
//!   rises, and the house pays a chit a bucket, [`TROUGH_FILLS`] a day.
//!
//! Every village before piped water drew it at the well by the bucketful, and fought its fires
//! with the same buckets from the same well, passed hand to hand (*Kingdom Come:
//! Deliverance*'s and *Red Dead Redemption 2*'s villages have their wells; few let you haul a
//! bucket and throw it on a fire).

use std::f32::consts::TAU;

use engine::core::registry::call_api;
use engine::core::schedule::UpdateSet;
use engine::prelude::*;
use engine::world::animation::{AnimationParams, AnimationTrigger, SkeletonPose};
use engine::world::interact::{Interact, Interactable};
use engine::world::physics::CharacterController;
use engine::world::{
    BurnState, Combustible, Douse, GameClock, HeatField, MoveIntent, SpokenLine, UseSpot,
    WorldShiftSet,
};
use engine_anim::build::humanoid as clip;
use engine_fire::lamps::Lamp;
use engine_fire::{Burning, ContainedFire, FlameShape};
use engine_movement::mover::Mover;
use engine_movement::player::PlayerControlled;
use engine_npc::errands;
use engine_rpg::Party;
use engine_ui::toast::{self, ToastKind};
use serde_json::json;

use crate::flow::hero;

/// The hero stands this far out from the rim's outer face to draw (m).
const STAND_GAP: f32 = 0.42;
/// The bucket over the rim and down, hauled up, and swung off the rope into the hand (s).
pub const LOWER_S: f32 = 0.9;
pub const HAUL_S: f32 = 4.2;
pub const LAND_S: f32 = 0.6;
/// The bucket comes up in this many pulls.
const PULLS: f32 = 5.0;
/// The bucket goes down this far under the water's face, and comes up this far over the rim
/// (its bottom, m).
const DEEP_M: f32 = 0.45;
const CLEAR_M: f32 = 0.3;
/// Dripping as it comes up: a drop this often (s).
const DRIP_S: f32 = 0.09;
/// The water leaves the bucket this long after the throw's trigger (the clip's release, after
/// its blend in), and the throw is over this long after it (s).
pub const RELEASE_S: f32 = clip::THROW_RELEASE + 0.1;
pub const THROW_S: f32 = 1.6;
/// A fire this near can be thrown at (m: from the hero to its flames' foot).
const THROW_REACH: f32 = errands::THROW_M as f32;
/// Fires looked for this far off (m).
const AIM_M: f64 = 9.0;
/// Flames this strong are a fire to throw at.
const AFLAME: f32 = 0.05;
/// The drops of a throw, and of the splash where it lands.
const DROPS: u32 = 44;
const SPLASH_DROPS: u32 = 14;
const GRAVITY: f32 = 9.81;
/// A drop is gone after this long whatever (s).
const DROP_LIFE: f32 = 2.5;
/// The move keys give up drawing only after this long at the well (not the keys still down
/// from walking up to it).
const SETTLE_S: f32 = 0.6;
/// Further than this from its well (m), the bucket goes back to it.
const CARRY_FAR_M: f64 = 80.0;
/// The trough takes this many buckets a day, the water rising this much with each (m), and
/// the house pays this a bucket.
pub const TROUGH_FILLS: u32 = 4;
const TROUGH_RISE: f64 = 0.045;
const CHITS_A_BUCKET: u32 = 1;
/// How near one of the party is to have a word (m).
const WORD_M: f64 = 10.0;
/// The bucket (the animation module's): from where it hangs (the bail's top, in the fist) to
/// its rim, its radius and its depth (m).
const RIM: f32 = engine_anim::props::BUCKET_RIM;
const RADIUS: f32 = engine_anim::props::BUCKET_RADIUS;
const DEPTH: f32 = engine_anim::props::BUCKET_DEPTH;
/// From a hand bone to where its fist closes (the animation module's grip).
const FIST: Vec3 = Vec3::new(0.0, -0.085, 0.0);
/// The well rope's radius (m).
const ROPE_R: f32 = 0.011;
/// The prompts.
const DRAW: &str = "Draw water";
const THROW: &str = "Throw the water";
const WATER_HORSES: &str = "Water the horses";
/// The animation's trigger for the throw.
const THROW_TRIGGER: &str = "throw";
/// What one of the party calls out as the water lands on a fire.
const FIRE_WORDS: [&str; 3] = [
    "Keep them coming!",
    "That's knocked it back!",
    "Another! Quick!",
];
/// Halfbell's horse trough and the water in it (halfbell.rs).
pub const TROUGH: &str = "halfbell trough";
const TROUGH_WATER: &str = "halfbell trough water";

/// A well to draw from, on the spot NPC AI's villagers use (its transform: the middle, on the
/// ground, turned as the well is).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Well {
    /// From the middle to the rim's outer face (m).
    pub half: f32,
    /// The rim's top over the ground (m).
    pub rim: f32,
    /// The water's face in the shaft over the ground (m).
    pub water: f32,
    /// The windlass's axle over the ground (over the middle, along the well's X), if it has
    /// one (m).
    pub windlass: Option<f32>,
}

/// The wells the game builds, by the name of their stone (its transform the middle of the
/// stone, which stands on the ground up to the rim): the farm's, the West End's, Halfbell's.
const WELLS: [(&str, Well); 3] = [
    (
        "well",
        Well {
            half: 0.85,
            rim: 0.8,
            water: 0.45,
            windlass: None,
        },
    ),
    (
        "westend well",
        Well {
            half: 0.8,
            rim: 0.8,
            water: 0.63,
            windlass: Some(1.85),
        },
    ),
    (
        "halfbell well",
        Well {
            half: 0.8,
            rim: 0.85,
            water: 0.61,
            windlass: Some(1.85),
        },
    ),
];

/// A well's bucket and rope.
#[derive(Component, Debug, Clone)]
struct Gear {
    /// The bucket's own frame (the top of its bail) and its parts, its water among them.
    bucket: Entity,
    parts: Vec<Entity>,
    water: Entity,
    /// The rope: from the axle (or the rim) to the bucket, on to the upper fist, between the
    /// fists, and down to the coil on the ground; and the coil.
    ropes: [Entity; 4],
    coil: Entity,
}

/// Where the hero is in a draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// The bucket over the rim and down into the water.
    Lowering,
    /// Hauled up hand over hand.
    Hauling,
    /// Swung off the rope into the right hand.
    Landing,
}

/// The hero drawing water at a well.
#[derive(Resource, Debug)]
pub struct Drawing {
    pub well: Entity,
    pub stage: Stage,
    /// Seconds in this stage, and at the well.
    pub t: f32,
    held: f32,
    /// Out from the middle toward where the hero stands (level).
    out: Vec3,
    /// Since the last drip.
    drip: f32,
    splashed: bool,
    controller: Option<CharacterController>,
}

/// A bucket in the hero's right hand: whose well's, full or not, and a throw under way.
#[derive(Resource, Debug)]
pub struct Pail {
    pub well: Entity,
    pub full: bool,
    throw: Option<Throw>,
    /// Where its mouth is now (drawn in `PostUpdate`).
    mouth: DVec3,
}

#[derive(Debug, Clone, Copy)]
struct Throw {
    t: f32,
    /// Thrown at: a fire's flames' foot, or the trough.
    at: DVec3,
    trough: Option<Entity>,
    released: bool,
}

/// The use point that stands on the nearest fire while the hero has water to throw.
#[derive(Component, Debug, Clone, Copy, Default)]
struct Aim {
    fire: Option<DVec3>,
}

/// A horse trough: buckets tipped into it today, the water in it (and its height when empty).
#[derive(Component, Debug, Clone, Copy)]
pub struct Trough {
    pub fills: u32,
    day: u64,
    water: Option<(Entity, f64)>,
}

/// A drop of water in the air.
#[derive(Component, Debug, Clone, Copy)]
struct Drop {
    vel: Vec3,
    floor: f64,
    t: f32,
}

/// Water in the air, landing: what it does where it lands, when.
#[derive(Debug, Clone, Copy)]
struct Landing {
    t: f32,
    at: DVec3,
    douse: Option<Douse>,
    trough: Option<Entity>,
}

/// Thrown water on its way, and what has landed.
#[derive(Resource, Debug, Default)]
pub struct Splashes {
    pending: Vec<Landing>,
    /// Buckets landed on fires, and in troughs.
    pub on_fires: u32,
    pub in_troughs: u32,
    /// The day the party last liked a fire fought.
    liked_day: Option<u64>,
}

/// The wells have been found (once, after the world is built).
#[derive(Resource)]
struct Found;

fn param(world: &mut World, e: Entity, name: &str, v: f32) {
    let mut p = world.get::<AnimationParams>(e).cloned().unwrap_or_default();
    if p.get(name) != v {
        p.set(name, v);
        world.entity_mut(e).insert(p);
    }
}

fn despawn(world: &mut World, e: Entity) {
    if let Ok(ent) = world.get_entity_mut(e) {
        ent.despawn();
    }
}

fn note(world: &mut World, kind: ToastKind, icon: &str, title: &str, text: &str) {
    if world.contains_resource::<engine_ui::Theme>() {
        toast::notify(world, kind, icon, title, text, 4.0);
    }
}

fn members(world: &World, h: Entity) -> Vec<Entity> {
    world
        .get::<Party>(h)
        .map(|p| p.members.iter().filter_map(|m| m.who).collect())
        .unwrap_or_default()
}

/// One of the party near the hero has a word.
fn word(world: &mut World, h: Entity, line: &str) {
    let Some(me) = world.get::<Transform>(h).map(|t| t.translation) else {
        return;
    };
    let near = members(world, h).into_iter().find(|m| {
        world
            .get::<Transform>(*m)
            .is_some_and(|t| t.translation.distance(me) < WORD_M)
    });
    let Some(m) = near else { return };
    let speaker = world
        .get::<Name>(m)
        .map_or("Someone".to_string(), |n| n.as_str().to_string());
    world.write_message(SpokenLine {
        to: Some(h),
        ..SpokenLine::new(m, speaker, line)
    });
}

/// The party likes a job of work.
fn liked(world: &mut World, h: Entity) {
    for m in members(world, h) {
        engine_rpg::party::approve(world, h, m, "job", None);
    }
}

/// A number in [-1, 1] from two others, the same each time.
fn jitter(a: u32, b: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B9) ^ b.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x % 2001) as f32 / 1000.0 - 1.0
}

fn smooth(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

fn place(world: &mut World, e: Entity, t: Transform) {
    if let Ok(mut ent) = world.get_entity_mut(e) {
        ent.insert((t, GlobalTransform::from(t)));
    }
}

fn show(world: &mut World, e: Entity, on: bool) {
    if let Some(mut r) = world.get_mut::<MeshRenderer>(e)
        && r.visible != on
    {
        r.visible = on;
    }
}

/// A length of rope from `a` to `b` (hidden when there is none).
fn rope(world: &mut World, e: Entity, a: DVec3, b: DVec3) {
    let d = (b - a).as_vec3();
    let len = d.length();
    show(world, e, len > 0.01);
    if len <= 0.01 {
        return;
    }
    place(
        world,
        e,
        Transform {
            translation: (a + b) * 0.5,
            rotation: Quat::from_rotation_arc(Vec3::Y, d / len),
            scale: Vec3::new(1.0, len, 1.0),
        },
    );
}

fn wood() -> StandardMaterial {
    StandardMaterial::hex(0x7a5534).with_roughness(0.75)
}

fn iron() -> StandardMaterial {
    StandardMaterial::hex(0x3c3a38)
        .with_metallic(0.8)
        .with_roughness(0.55)
}

fn hemp() -> StandardMaterial {
    StandardMaterial::hex(0x9c8559).with_roughness(0.95)
}

fn drop_water() -> StandardMaterial {
    StandardMaterial::hex(0xbcd3dc).with_roughness(0.08)
}

/// A bucket hanging from its own frame (the top of its bail, along -Y down to its bottom):
/// the root, its parts, its water.
fn spawn_bucket(world: &mut World, t: Transform) -> (Entity, Vec<Entity>, Entity) {
    let root = world
        .spawn((Name::new("well bucket"), t, GlobalTransform::from(t)))
        .id();
    let ring = |radius: f32, tube: f32| Shape::Torus {
        radius,
        tube,
        segments: 28,
    };
    let wall = DEPTH - 0.035;
    let parts: [(Shape, StandardMaterial, f32, Quat); 6] = [
        // The bail, an arc up from the rim to the fist (its lower half inside the staves).
        (
            ring(RADIUS + 0.004, 0.006),
            iron(),
            RIM,
            Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
        ),
        (
            Shape::Cylinder {
                radius: RADIUS,
                height: wall,
                segments: 22,
            },
            wood(),
            RIM + 0.035 + wall * 0.5,
            Quat::IDENTITY,
        ),
        (
            ring(RADIUS - 0.004, 0.01),
            wood(),
            RIM + 0.012,
            Quat::IDENTITY,
        ),
        (
            ring(RADIUS + 0.003, 0.006),
            iron(),
            RIM + 0.07,
            Quat::IDENTITY,
        ),
        (
            ring(RADIUS + 0.003, 0.006),
            iron(),
            RIM + DEPTH - 0.03,
            Quat::IDENTITY,
        ),
        // The water just under the rim.
        (
            Shape::Cylinder {
                radius: RADIUS - 0.008,
                height: 0.004,
                segments: 22,
            },
            StandardMaterial::hex(0x1c2a30).with_roughness(0.06),
            RIM + 0.04,
            Quat::IDENTITY,
        ),
    ];
    let mut ids = Vec::new();
    for (shape, material, below, turn) in parts {
        let local = Transform {
            translation: Vec3::NEG_Y.as_dvec3() * f64::from(below),
            rotation: turn,
            ..Default::default()
        };
        ids.push(
            world
                .spawn((
                    Name::new("well bucket part"),
                    local,
                    GlobalTransform::from(t),
                    MeshRenderer::new(shape, material),
                    ChildOf(root),
                ))
                .id(),
        );
    }
    let water = ids[5];
    (root, ids, water)
}

/// A well's spot (NPC AI's `well`, the hero's use point) at `at` (its middle on the ground),
/// turned `turn`.
pub fn spawn_well(world: &mut World, name: &str, at: DVec3, turn: Quat, well: Well) -> Entity {
    let t = Transform::from_translation(at).with_rotation(turn);
    world
        .spawn((
            Name::new(format!("{name} spot")),
            t,
            GlobalTransform::from(t),
            UseSpot {
                action: "draw".into(),
                ..UseSpot::new(errands::well_kind())
            },
            well,
            Interactable {
                enabled: false,
                ..Interactable::new(DRAW).reach(2.0).at(Vec3::Y * well.rim)
            },
        ))
        .id()
}

/// The wells the game built, found by their stones, get their spots; Halfbell's trough its
/// use (`Update`, once).
fn find(world: &mut World) {
    if world.contains_resource::<Found>() {
        return;
    }
    world.insert_resource(Found);
    let stones: Vec<(Well, String, Transform)> = world
        .query::<(&Name, &Transform)>()
        .iter(world)
        .filter_map(|(n, t)| {
            WELLS
                .iter()
                .find(|(w, _)| *w == n.as_str())
                .map(|(w, well)| (*well, w.to_string(), *t))
        })
        .collect();
    for (well, name, t) in stones {
        let at = t.translation - DVec3::Y * f64::from(well.rim * 0.5);
        spawn_well(world, &name, at, t.rotation, well);
    }
    let water = world
        .query::<(Entity, &Name, &Transform)>()
        .iter(world)
        .find(|(_, n, _)| n.as_str() == TROUGH_WATER)
        .map(|(e, _, t)| (e, t.translation.y));
    let trough = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, n)| n.as_str() == TROUGH)
        .map(|(e, _)| e);
    if let Some(e) = trough {
        world.entity_mut(e).insert((
            Trough {
                fills: 0,
                day: 0,
                water,
            },
            Interactable {
                enabled: false,
                ..Interactable::new(WATER_HORSES).reach(2.2)
            },
        ));
    }
}

/// Where a well's bucket stands on its rim, the top of its bail (the well's frame).
fn on_rim(well: &Well) -> Vec3 {
    Vec3::new(well.half - RADIUS, well.rim + RIM + DEPTH, 0.3)
}

/// Where a well's rope comes down from: the axle's middle, or (without one) the rim toward
/// `out`.
fn anchor(well: &Well, out: Vec3) -> Vec3 {
    match well.windlass {
        Some(y) => Vec3::Y * y,
        None => out * (well.half - 0.12) + Vec3::Y * well.rim,
    }
}

/// New wells get their bucket and rope (`Update`).
fn dress(world: &mut World) {
    let wells: Vec<(Entity, Well, Transform)> = world
        .query_filtered::<(Entity, &Well, &Transform), Without<Gear>>()
        .iter(world)
        .map(|(e, w, t)| (e, *w, *t))
        .collect();
    for (e, well, t) in wells {
        let at = t.translation + (t.rotation * on_rim(&well)).as_dvec3();
        let (bucket, parts, water) = spawn_bucket(
            world,
            Transform::from_translation(at).with_rotation(t.rotation),
        );
        let piece = |world: &mut World, shape: Shape, m: StandardMaterial| {
            world
                .spawn((
                    Name::new("well rope"),
                    Transform::from_translation(t.translation),
                    GlobalTransform::from(t),
                    MeshRenderer::new(shape, m).without_shadows(),
                ))
                .id()
        };
        let line = || Shape::Cylinder {
            radius: ROPE_R,
            height: 1.0,
            segments: 6,
        };
        let ropes = [
            piece(world, line(), hemp()),
            piece(world, line(), hemp()),
            piece(world, line(), hemp()),
            piece(world, line(), hemp()),
        ];
        let coil = piece(
            world,
            Shape::Torus {
                radius: 0.15,
                tube: 0.025,
                segments: 18,
            },
            hemp(),
        );
        world.entity_mut(e).insert(Gear {
            bucket,
            parts,
            water,
            ropes,
            coil,
        });
        rest(world, e);
    }
}

/// A well's bucket back on its rim, full, its rope from the axle to its bail.
fn rest(world: &mut World, well_e: Entity) {
    let (Some(well), Some(t), Some(g)) = (
        world.get::<Well>(well_e).copied(),
        world.get::<Transform>(well_e).copied(),
        world.get::<Gear>(well_e).cloned(),
    ) else {
        return;
    };
    let at = t.translation + (t.rotation * on_rim(&well)).as_dvec3();
    place(
        world,
        g.bucket,
        Transform::from_translation(at).with_rotation(t.rotation),
    );
    for p in &g.parts {
        show(world, *p, true);
    }
    show(world, g.water, false);
    match well.windlass {
        Some(y) => {
            let top = t.translation + DVec3::Y * f64::from(y);
            rope(world, g.ropes[0], top, at);
        }
        None => show(world, g.ropes[0], false),
    }
    for r in &g.ropes[1..] {
        show(world, *r, false);
    }
    show(world, g.coil, false);
}

/// A well's bucket away (in the hero's hand): its rope hangs from the axle.
fn away(world: &mut World, well_e: Entity) {
    let (Some(well), Some(t), Some(g)) = (
        world.get::<Well>(well_e).copied(),
        world.get::<Transform>(well_e).copied(),
        world.get::<Gear>(well_e).cloned(),
    ) else {
        return;
    };
    match well.windlass {
        Some(y) => {
            let top = t.translation + DVec3::Y * f64::from(y);
            rope(world, g.ropes[0], top, top - DVec3::Y * 0.7);
        }
        None => show(world, g.ropes[0], false),
    }
    for r in &g.ropes[1..] {
        show(world, *r, false);
    }
    show(world, g.coil, false);
}

fn busy(world: &World, h: Entity) -> bool {
    crate::dining::seated(world, h)
        || crate::beds::abed(world, h)
        || crate::woodcut::at_it(world)
        || crate::bodies::carrying(world).is_some()
        || crate::drag::dragging(world).is_some()
        || crate::escort::escorting(world).is_some()
        || crate::tend::tending(world).is_some()
        || crate::threaten::menacing(world).is_some()
        || crate::reactions::holding(world)
        || crate::rest::fight_on(world)
        || world.get::<crate::riding::Mounted>(h).is_some()
}

/// Whether the hero is drawing water or has a bucket in hand.
pub fn at_it(world: &World) -> bool {
    world.contains_resource::<Drawing>() || world.contains_resource::<Pail>()
}

/// Whether the hero is in a throw.
fn throwing(world: &World) -> bool {
    world
        .get_resource::<Pail>()
        .is_some_and(|p| p.throw.is_some())
}

fn hold_still(world: &mut World, h: Entity, take: bool) -> Option<CharacterController> {
    if world
        .get_resource::<crate::archery::Arms>()
        .is_some_and(|a| a.out)
    {
        let _ = call_api(world, "rpg.arms", json!({"out": false}));
    }
    let mut ent = world.entity_mut(h);
    let controller = if take {
        ent.take::<CharacterController>()
    } else {
        None
    };
    ent.remove::<PlayerControlled>();
    if let Some(mut m) = ent.get_mut::<Mover>() {
        m.disabled = true;
        m.reset_motion();
    }
    if let Some(mut i) = ent.get_mut::<MoveIntent>() {
        *i = MoveIntent::default();
    }
    controller
}

fn let_go(world: &mut World, h: Entity, controller: Option<CharacterController>) {
    let mut ent = world.entity_mut(h);
    if let Some(c) = controller {
        ent.insert(c);
    }
    ent.insert(PlayerControlled::default());
    if let Some(mut m) = ent.get_mut::<Mover>() {
        m.disabled = false;
        m.reset_motion();
    }
}

/// The hero draws water at `well_e`: stood at its lip facing it (on the side it stands, between
/// the posts where there is a windlass), held there, the bucket over the rim and down. False
/// if busy, in a throw, already carrying water, or it is no well.
pub fn draw(world: &mut World, h: Entity, well_e: Entity) -> bool {
    if world.contains_resource::<Drawing>()
        || throwing(world)
        || world.get_resource::<Pail>().is_some_and(|p| p.full)
        || busy(world, h)
    {
        return false;
    }
    let (Some(well), Some(t), Some(me)) = (
        world.get::<Well>(well_e).copied(),
        world.get::<Transform>(well_e).copied(),
        world.get::<Transform>(h).map(|t| t.translation),
    ) else {
        return false;
    };
    // An empty bucket from another well goes back to it (this well's own comes up).
    if let Some(p) = world.remove_resource::<Pail>() {
        param(world, h, clip::CARRY, 0.0);
        rest(world, p.well);
    }
    let local = t.rotation.inverse() * (me - t.translation).as_vec3();
    let side = if well.windlass.is_some() || local.z.abs() >= local.x.abs() {
        Vec3::Z * local.z.signum()
    } else {
        Vec3::X * local.x.signum()
    };
    let out = (t.rotation * side).with_y(0.0).normalize_or(Vec3::Z);
    let feet = t.translation + (out * (well.half + STAND_GAP)).as_dvec3();
    let controller = hold_still(world, h, true);
    crate::flow::place_hero(world, h, feet, -out);
    crate::view::third_person(world);
    param(world, h, clip::DRAW_WATER, 1.0);
    world.insert_resource(Drawing {
        well: well_e,
        stage: Stage::Lowering,
        t: 0.0,
        held: 0.0,
        out,
        drip: 0.0,
        splashed: false,
        controller,
    });
    true
}

/// Give up drawing: the bucket back on the rim, the keys back.
pub fn give_up(world: &mut World) {
    let Some(d) = world.remove_resource::<Drawing>() else {
        return;
    };
    if let Some(h) = hero(world) {
        param(world, h, clip::DRAW_WATER, 0.0);
        let_go(world, h, d.controller);
    }
    rest(world, d.well);
}

/// A bucket in the hero's hand straight away (the tour's), full or not: `well_e`'s.
pub fn give(world: &mut World, h: Entity, well_e: Entity, full: bool) {
    if let Some(p) = world.remove_resource::<Pail>() {
        rest(world, p.well);
    }
    param(world, h, clip::CARRY, 1.0);
    let mouth = world
        .get::<Transform>(h)
        .map_or(DVec3::ZERO, |t| t.translation);
    world.insert_resource(Pail {
        well: well_e,
        full,
        throw: None,
        mouth,
    });
    away(world, well_e);
}

fn moved(world: &World, held: f32) -> bool {
    held > SETTLE_S
        && world
            .get_resource::<ActionState>()
            .is_some_and(|a| a.axis("move").length() > 0.5)
}

/// A drop of water at `at` flying `vel`, gone at `floor`.
fn spawn_drop(world: &mut World, at: DVec3, vel: Vec3, radius: f32, floor: f64) {
    let stretch = 1.0 + (vel.length() * 0.35).min(1.6);
    let t = Transform {
        translation: at,
        rotation: Quat::from_rotation_arc(Vec3::Z, vel.normalize_or(Vec3::NEG_Y)),
        scale: Vec3::new(1.0, 1.0, stretch),
    };
    world.spawn((
        Name::new("water drop"),
        t,
        GlobalTransform::from(t),
        MeshRenderer::new(
            Shape::Sphere {
                radius,
                segments: 6,
            },
            drop_water(),
        )
        .without_shadows(),
        Drop { vel, floor, t: 0.0 },
    ));
}

/// Water splashing up off a face at `at`.
fn splash(world: &mut World, at: DVec3, n: u32, speed: f32) {
    for k in 0..n {
        let a = k as f32 * 2.399;
        let up = 0.6 + 0.4 * jitter(k, 7).abs();
        let vel = Vec3::new(a.cos() * 0.6, up, a.sin() * 0.6).normalize()
            * speed
            * (0.6 + 0.4 * jitter(k, 11).abs());
        spawn_drop(world, at, vel, 0.012 + 0.006 * (k % 3) as f32, at.y - 0.02);
    }
}

/// The draw (`Update`).
fn drawing(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let Some(mut d) = world.remove_resource::<Drawing>() else {
        return;
    };
    let Some(h) = hero(world) else {
        world.insert_resource(d);
        give_up(world);
        return;
    };
    let (Some(well), Some(t)) = (
        world.get::<Well>(d.well).copied(),
        world.get::<Transform>(d.well).copied(),
    ) else {
        world.insert_resource(d);
        give_up(world);
        return;
    };
    d.t += dt;
    d.held += dt;
    if d.stage != Stage::Landing && moved(world, d.held) {
        world.insert_resource(d);
        give_up(world);
        return;
    }
    let ground = t.translation.y;
    match d.stage {
        Stage::Lowering => {
            if d.t >= LOWER_S {
                if !d.splashed {
                    d.splashed = true;
                    let at = DVec3::new(
                        t.translation.x,
                        ground + f64::from(well.water) + 0.01,
                        t.translation.z,
                    );
                    splash(world, at, 8, 1.6);
                }
                d.stage = Stage::Hauling;
                d.t = 0.0;
            }
        }
        Stage::Hauling => {
            let bottom = haul_bottom(&well, d.t / HAUL_S);
            if bottom > well.water + 0.02 {
                d.drip += dt;
                if d.drip >= DRIP_S {
                    d.drip = 0.0;
                    let k = (d.t * 100.0) as u32;
                    let off = Vec3::new(jitter(k, 1), 0.0, jitter(k, 2)) * (RADIUS * 0.7);
                    let at = t.translation
                        + DVec3::Y * f64::from(bottom)
                        + (t.rotation * off).as_dvec3();
                    spawn_drop(
                        world,
                        at,
                        Vec3::NEG_Y * 0.4,
                        0.009,
                        ground + f64::from(well.water),
                    );
                }
            }
            if d.t >= HAUL_S {
                d.stage = Stage::Landing;
                d.t = 0.0;
                param(world, h, clip::DRAW_WATER, 0.0);
                param(world, h, clip::CARRY, 1.0);
            }
        }
        Stage::Landing => {
            if d.t >= LAND_S {
                let_go(world, h, d.controller.take());
                let mouth = world
                    .get::<Transform>(h)
                    .map_or(DVec3::ZERO, |t| t.translation);
                world.insert_resource(Pail {
                    well: d.well,
                    full: true,
                    throw: None,
                    mouth,
                });
                away(world, d.well);
                return;
            }
        }
    }
    world.insert_resource(d);
}

/// The bucket's bottom over the ground, `u` (0..1) through the haul: up out of the water a
/// pull at a time.
fn haul_bottom(well: &Well, u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    let n = TAU * PULLS;
    let s = u - (n * u).sin() / n;
    let deep = well.water - DEEP_M;
    deep + (well.rim + CLEAR_M - deep) * s
}

/// The bucket's bottom over the ground, `u` (0..1) through the lowering: over the rim and down.
fn lower_bottom(well: &Well, u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    let top = well.rim + 0.05;
    top + (well.water - DEEP_M - top) * u * u
}

/// The nearest fire to `me` within reach: its flames' foot (not kept fires, not lamps).
fn nearest_fire(world: &mut World, me: DVec3) -> Option<DVec3> {
    let mut q = world.query_filtered::<(
        &GlobalTransform,
        &Combustible,
        &Burning,
        Option<&FlameShape>,
    ), (Without<ContainedFire>, Without<Lamp>)>();
    q.iter(world)
        .filter(|(_, c, b, _)| c.state == BurnState::Burning && b.intensity > AFLAME)
        .map(|(g, _, _, f)| {
            let off = f.map_or(Vec3::ZERO, |f| Vec3::from_array(f.offset));
            g.translation() + (g.rotation() * off).as_dvec3()
        })
        .filter(|p| p.distance(me) < AIM_M)
        .min_by(|a, b| a.distance(me).total_cmp(&b.distance(me)))
}

/// The prompts by what the hero is doing; the use point on the nearest fire (`Update`).
fn prompts(world: &mut World) {
    let h = hero(world);
    let free = h.is_some_and(|h| !busy(world, h))
        && !world.contains_resource::<Drawing>()
        && !throwing(world);
    let full = world.get_resource::<Pail>().is_some_and(|p| p.full);
    let mut q = world.query_filtered::<&mut Interactable, With<Well>>();
    for mut i in q.iter_mut(world) {
        let on = free && !full;
        if i.enabled != on {
            i.enabled = on;
        }
    }
    let mut q = world.query::<(&mut Interactable, &Trough)>();
    for (mut i, tr) in q.iter_mut(world) {
        let on = free && full && tr.fills < TROUGH_FILLS;
        if i.enabled != on {
            i.enabled = on;
        }
    }
    let me = h.and_then(|h| world.get::<Transform>(h).map(|t| t.translation));
    let fire = match me {
        Some(me) if free && full => nearest_fire(world, me),
        _ => None,
    };
    let aim = world
        .query_filtered::<Entity, With<Aim>>()
        .iter(world)
        .next();
    let aim = match (aim, fire) {
        (Some(a), _) => a,
        (None, Some(_)) => world
            .spawn((
                Name::new("the fire to throw at"),
                Transform::IDENTITY,
                GlobalTransform::IDENTITY,
                Aim::default(),
                Interactable {
                    enabled: false,
                    ..Interactable::new(THROW).reach(THROW_REACH)
                },
            ))
            .id(),
        (None, None) => return,
    };
    if let Some(p) = fire {
        place(world, aim, Transform::from_translation(p));
    }
    if let Some(mut a) = world.get_mut::<Aim>(aim) {
        a.fire = fire;
    }
    if let Some(mut i) = world.get_mut::<Interactable>(aim)
        && i.enabled != fire.is_some()
    {
        i.enabled = fire.is_some();
    }
}

/// The use key on a well (to draw), on the fire (to throw) and on the trough (`Update`).
fn use_water(
    mut commands: Commands,
    mut used: MessageReader<Interact>,
    wells: Query<(), With<Well>>,
    aims: Query<&Aim>,
    troughs: Query<(), With<Trough>>,
) {
    for u in used.read() {
        let (actor, target) = (u.actor, u.target);
        if wells.get(target).is_ok() {
            commands.queue(move |world: &mut World| {
                if hero(world) == Some(actor) {
                    draw(world, actor, target);
                }
            });
        } else if let Ok(a) = aims.get(target) {
            let Some(at) = a.fire else { continue };
            commands.queue(move |world: &mut World| {
                if hero(world) == Some(actor) {
                    throw(world, actor, at, None);
                }
            });
        } else if troughs.get(target).is_ok() {
            commands.queue(move |world: &mut World| {
                if hero(world) == Some(actor) {
                    pour(world, actor, target);
                }
            });
        }
    }
}

/// The hero throws the bucket's water at `at` (a fire's flames' foot; or `trough`'s water):
/// turned to it and held through the throw. False without a full bucket, or in a throw.
pub fn throw(world: &mut World, h: Entity, at: DVec3, trough: Option<Entity>) -> bool {
    if world.contains_resource::<Drawing>()
        || throwing(world)
        || world.get_resource::<Pail>().is_none_or(|p| !p.full)
    {
        return false;
    }
    let Some(me) = world.get::<Transform>(h).map(|t| t.translation) else {
        return false;
    };
    let dir = (at - me).as_vec3().with_y(0.0).normalize_or(Vec3::Z);
    hold_still(world, h, false);
    crate::flow::face(world, h, dir);
    world.write_message(AnimationTrigger {
        entity: h,
        name: THROW_TRIGGER.into(),
    });
    if let Some(mut p) = world.get_resource_mut::<Pail>() {
        p.throw = Some(Throw {
            t: 0.0,
            at,
            trough,
            released: false,
        });
    }
    true
}

/// The hero tips the bucket into `trough_e`. False if it is full for today, or no trough.
pub fn pour(world: &mut World, h: Entity, trough_e: Entity) -> bool {
    let day = world.get_resource::<GameClock>().map_or(0, |c| c.day());
    let (Some(tr), Some(t)) = (
        world.get::<Trough>(trough_e).copied(),
        world.get::<Transform>(trough_e).copied(),
    ) else {
        return false;
    };
    let fills = if tr.day == day { tr.fills } else { 0 };
    if fills >= TROUGH_FILLS {
        return false;
    }
    let at = t.translation + DVec3::Y * 0.25;
    throw(world, h, at, Some(trough_e))
}

/// The throw: the water away at its moment, in a stream from the bucket's mouth, landing on
/// the flames' edge (or in the trough); the keys back after (`Update`).
fn throws(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let Some(h) = hero(world) else { return };
    let Some((mut th, mouth)) = world
        .get_resource::<Pail>()
        .and_then(|p| p.throw.map(|t| (t, p.mouth)))
    else {
        return;
    };
    th.t += dt;
    if !th.released && th.t >= RELEASE_S {
        th.released = true;
        let me = world
            .get::<Transform>(h)
            .map_or(mouth, |t| t.translation - DVec3::Y * 0.95);
        let (land, douse) = match th.trough {
            Some(_) => (th.at, None),
            None => {
                let d = errands::bucket(me, th.at, h, world.get_resource::<HeatField>());
                (d.at, Some(d))
            }
        };
        let flat = DVec3::new(land.x - mouth.x, 0.0, land.z - mouth.z);
        let secs = (flat.length() as f32 / 4.5).clamp(0.3, 0.75);
        let vel = Vec3::new(
            (flat.x / f64::from(secs)) as f32,
            ((land.y - mouth.y) as f32 + 0.5 * GRAVITY * secs * secs) / secs,
            (flat.z / f64::from(secs)) as f32,
        );
        let side = vel.cross(Vec3::Y).normalize_or(Vec3::X);
        for k in 0..DROPS {
            let fast = 0.84 + 0.2 * (jitter(k, 3) * 0.5 + 0.5);
            let v = vel * fast + side * (jitter(k, 4) * 0.45) + Vec3::Y * (jitter(k, 5) * 0.3);
            let off = Vec3::new(jitter(k, 6), jitter(k, 8), jitter(k, 9)) * 0.05;
            let r = 0.016 + 0.009 * (k % 3) as f32;
            spawn_drop(world, mouth + off.as_dvec3(), v, r, land.y - 0.02);
        }
        world.resource_mut::<Splashes>().pending.push(Landing {
            t: secs,
            at: land,
            douse,
            trough: th.trough,
        });
        if let Some(mut p) = world.get_resource_mut::<Pail>() {
            p.full = false;
        }
    }
    if th.t >= THROW_S {
        if let Some(mut p) = world.get_resource_mut::<Pail>() {
            p.throw = None;
        }
        let_go(world, h, None);
        return;
    }
    if let Some(mut p) = world.get_resource_mut::<Pail>() {
        p.throw = Some(th);
    }
}

/// Thrown water landing: the fire doused, the ground wet, a splash; or the trough filled and
/// paid for (`Update`).
fn landings(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let mut due = Vec::new();
    {
        let mut s = world.resource_mut::<Splashes>();
        for l in &mut s.pending {
            l.t -= dt;
        }
        let (now, later): (Vec<Landing>, Vec<Landing>) =
            s.pending.drain(..).partition(|l| l.t <= 0.0);
        s.pending = later;
        due.extend(now);
    }
    for l in due {
        splash(world, l.at + DVec3::Y * 0.03, SPLASH_DROPS, 2.6);
        if let Some(d) = l.douse {
            world.write_message(d);
            if world.contains_resource::<engine::core::registry::ApiRegistry>() {
                let _ = call_api(
                    world,
                    "vfx.mark",
                    json!({"kind": "wet", "position": [l.at.x, l.at.y - 0.2, l.at.z],
                           "radius": 1.1, "life": 240.0}),
                );
            }
            let n = {
                let mut s = world.resource_mut::<Splashes>();
                s.on_fires += 1;
                s.on_fires
            };
            if let Some(h) = hero(world) {
                word(world, h, FIRE_WORDS[(n as usize - 1) % FIRE_WORDS.len()]);
                let day = world.get_resource::<GameClock>().map_or(0, |c| c.day());
                if world.resource::<Splashes>().liked_day != Some(day) {
                    world.resource_mut::<Splashes>().liked_day = Some(day);
                    liked(world, h);
                }
            }
        }
        if let Some(e) = l.trough {
            filled(world, e);
        }
    }
}

/// A bucket in `trough_e`: the water up, a chit for it.
fn filled(world: &mut World, trough_e: Entity) {
    let day = world.get_resource::<GameClock>().map_or(0, |c| c.day());
    let Some(mut tr) = world.get::<Trough>(trough_e).copied() else {
        return;
    };
    if tr.day != day {
        tr.day = day;
        tr.fills = 0;
    }
    tr.fills = (tr.fills + 1).min(TROUGH_FILLS);
    world.entity_mut(trough_e).insert(tr);
    world.resource_mut::<Splashes>().in_troughs += 1;
    if let Some((w, base)) = tr.water
        && let Some(mut t) = world.get::<Transform>(w).copied()
    {
        t.translation.y = base + TROUGH_RISE * f64::from(tr.fills);
        place(world, w, t);
    }
    if world.contains_resource::<engine::core::registry::ApiRegistry>() {
        let _ = call_api(
            world,
            "rpg.give",
            json!({"item": "chit", "count": CHITS_A_BUCKET}),
        );
    }
    let text = if tr.fills >= TROUGH_FILLS {
        "The trough is full. Halfbell pays a chit a bucket.".to_string()
    } else {
        format!(
            "Halfbell pays a chit a bucket ({} of {TROUGH_FILLS}).",
            tr.fills
        )
    };
    note(
        world,
        ToastKind::Good,
        "coin",
        "Water for the horses",
        &text,
    );
    if tr.fills >= TROUGH_FILLS
        && let Some(h) = hero(world)
    {
        liked(world, h);
    }
}

/// The drops in the air (`Update`).
fn drops(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let mut gone = Vec::new();
    let mut q = world.query::<(Entity, &mut Drop, &mut Transform)>();
    for (e, mut d, mut t) in q.iter_mut(world) {
        d.t += dt;
        d.vel.y -= GRAVITY * dt;
        t.translation += (d.vel * dt).as_dvec3();
        t.rotation = Quat::from_rotation_arc(Vec3::Z, d.vel.normalize_or(Vec3::NEG_Y));
        if (t.translation.y < d.floor && d.vel.y < 0.0) || d.t > DROP_LIFE {
            gone.push(e);
        }
    }
    for e in gone {
        despawn(world, e);
    }
}

/// The bucket goes back to its well when the hero goes off with it, takes up arms or is
/// busy with something else (`Update`).
fn keep_pail(world: &mut World) {
    let Some(well) = world
        .get_resource::<Pail>()
        .filter(|p| p.throw.is_none())
        .map(|p| p.well)
    else {
        return;
    };
    let Some(h) = hero(world) else { return };
    let me = world.get::<Transform>(h).map(|t| t.translation);
    let far = match (me, world.get::<Transform>(well)) {
        (Some(me), Some(w)) => me.distance(w.translation) > CARRY_FAR_M,
        _ => true,
    };
    let arms = world
        .get_resource::<crate::archery::Arms>()
        .is_some_and(|a| a.out);
    if !(far || arms || busy(world, h)) {
        return;
    }
    world.remove_resource::<Pail>();
    param(world, h, clip::CARRY, 0.0);
    rest(world, well);
    if !far {
        note(
            world,
            ToastKind::Info,
            "scroll",
            "Bucket",
            "You set the bucket down.",
        );
    }
}

/// How far the bucket is tipped from hanging plumb `t` into a throw (radians about the hero's
/// right: forward is the bottom swinging back toward the hero, the mouth turning out): swung
/// back low, then up and out with the mouth at the fire, and down again.
fn tip(t: f32) -> f32 {
    const KEYS: [(f32, f32); 6] = [
        (0.0, 0.0),
        (0.15, 0.0),
        (0.45, -0.6),
        (RELEASE_S, 1.35),
        (1.1, 1.6),
        (THROW_S, 0.0),
    ];
    for w in KEYS.windows(2) {
        let ((t0, a0), (t1, a1)) = (w[0], w[1]);
        if t <= t1 {
            return a0 + (a1 - a0) * smooth((t - t0) / (t1 - t0));
        }
    }
    0.0
}

/// The hero's fists (world) and its turn about Y.
fn fists(world: &World, h: Entity) -> Option<(DVec3, DVec3, Quat)> {
    let g = world.get::<GlobalTransform>(h)?;
    let pose = world.get::<SkeletonPose>(h)?;
    let fist = |bone: &str| -> Option<DVec3> {
        let (p, r) = pose.bone_world(g, pose.index_of(bone)?)?;
        Some(p + (r * FIST).as_dvec3())
    };
    let f = (g.rotation() * Vec3::NEG_Z)
        .with_y(0.0)
        .normalize_or(Vec3::NEG_Z);
    let yaw = Quat::from_rotation_y((-f.x).atan2(-f.z));
    Some((fist("hand_l")?, fist("hand_r")?, yaw))
}

/// The bucket and the rope where the draw has them; the bucket in the hand (`PostUpdate`,
/// after the hands).
fn draw_gear(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let me = world.get::<GlobalTransform>(h).map(|g| g.translation());
    let hands = fists(world, h);
    let drawing = world
        .get_resource::<Drawing>()
        .map(|d| (d.well, d.stage, d.t, d.out));
    if let Some((well_e, stage, t, out)) = drawing {
        let (Some(well), Some(wt), Some(g)) = (
            world.get::<Well>(well_e).copied(),
            world.get::<Transform>(well_e).copied(),
            world.get::<Gear>(well_e).cloned(),
        ) else {
            return;
        };
        let mid = wt.translation;
        let top = mid + anchor(&well, out).as_dvec3();
        let hang = |bottom: f32| mid + DVec3::Y * f64::from(bottom + RIM + DEPTH);
        let at = match stage {
            Stage::Lowering => hang(lower_bottom(&well, t / LOWER_S)),
            Stage::Hauling => hang(haul_bottom(&well, t / HAUL_S)),
            Stage::Landing => {
                let from = hang(well.rim + CLEAR_M);
                let to = hands.map_or(from, |(_, r, _)| r);
                from.lerp(to, f64::from(smooth(t / (LAND_S * 0.8))))
            }
        };
        let yaw = hands.map_or(wt.rotation, |(_, _, y)| y);
        place(
            world,
            g.bucket,
            Transform::from_translation(at).with_rotation(yaw),
        );
        show(world, g.water, stage != Stage::Lowering);
        if stage == Stage::Landing && t > LAND_S * 0.5 {
            away(world, well_e);
        } else {
            rope(world, g.ropes[0], top, at);
        }
        match (stage, hands, me) {
            (Stage::Lowering | Stage::Hauling, Some((l, r, yaw)), Some(me)) => {
                let (hi, lo) = if l.y >= r.y { (l, r) } else { (r, l) };
                let back = (yaw * Vec3::Z).as_dvec3();
                let left = (yaw * Vec3::NEG_X).as_dvec3();
                let feet = me - DVec3::Y * 0.95;
                let coil = feet + back * 0.3 + left * 0.3 + DVec3::Y * 0.03;
                rope(world, g.ropes[1], top, hi);
                rope(world, g.ropes[2], hi, lo);
                rope(world, g.ropes[3], lo, coil);
                show(world, g.coil, true);
                place(world, g.coil, Transform::from_translation(coil));
            }
            _ => {
                for r in &g.ropes[1..] {
                    show(world, *r, false);
                }
                show(world, g.coil, false);
            }
        }
        return;
    }
    let Some((well_e, full, th)) = world
        .get_resource::<Pail>()
        .map(|p| (p.well, p.full, p.throw))
    else {
        return;
    };
    let (Some(g), Some((_, r, yaw))) = (world.get::<Gear>(well_e).cloned(), hands) else {
        return;
    };
    let right = yaw * Vec3::X;
    let turn = th.map_or(Quat::IDENTITY, |th| {
        Quat::from_axis_angle(right, -tip(th.t))
    });
    let rot = turn * yaw;
    place(
        world,
        g.bucket,
        Transform::from_translation(r).with_rotation(rot),
    );
    show(world, g.water, full);
    let mouth = r + (rot * Vec3::NEG_Y * RIM).as_dvec3();
    if let Some(mut p) = world.get_resource_mut::<Pail>() {
        p.mouth = mouth;
    }
}

/// What the hero is doing with water, for the tour's log.
pub fn summary(world: &mut World) -> String {
    let d = world
        .get_resource::<Drawing>()
        .map(|d| format!("{:?} {:.2}s", d.stage, d.t));
    let p = world.get_resource::<Pail>().map(|p| {
        format!(
            "full {} throw {:?}",
            p.full,
            p.throw.map(|t| (t.t, t.released))
        )
    });
    let s = world
        .get_resource::<Splashes>()
        .map(|s| (s.pending.len(), s.on_fires, s.in_troughs));
    let wells = world.query::<&Well>().iter(world).count();
    let troughs: Vec<u32> = world
        .query::<&Trough>()
        .iter(world)
        .map(|t| t.fills)
        .collect();
    let flying = world.query::<&Drop>().iter(world).count();
    let fires: Vec<(f32, f32)> = world
        .query_filtered::<(&Burning, &Combustible), (Without<ContainedFire>, Without<Lamp>)>()
        .iter(world)
        .filter(|(b, c)| c.state == BurnState::Burning && b.intensity > AFLAME)
        .map(|(b, c)| (b.intensity, c.fuel_kg))
        .take(8)
        .collect();
    let fetching = world
        .get_resource::<engine_npc::fetch::Wells>()
        .map(|w| w.fetches.len());
    let h = hero(world);
    let params = h
        .and_then(|h| world.get::<AnimationParams>(h))
        .map(|p| (p.get(clip::DRAW_WATER), p.get(clip::CARRY)));
    let busy = at_it(world);
    format!(
        "at it {busy}; drawing {d:?}; pail {p:?}; splashes (pending, fires, troughs) {s:?}; wells {wells}; \
         troughs {troughs:?}; drops {flying}; fires (intensity, kg) {fires:?}; fetching \
         {fetching:?}; draw_water, carry {params:?}"
    )
}

/// The wells' systems.
pub fn register(app: &mut App) {
    app.init_resource::<Splashes>().add_message::<Douse>();
    app.add_systems(
        Update,
        (
            find, dress, prompts, use_water, drawing, throws, landings, drops, keep_pail,
        )
            .chain(),
    );
    app.add_systems(
        PostUpdate,
        draw_gear
            .after(crate::hands::hold)
            .before(WorldShiftSet::Write)
            .before(UpdateSet::Propagate),
    );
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
        app.add_plugins((engine::input::InputPlugin, engine::world::WorldPlugin));
        register(&mut app);
        app
    }

    /// Halfbell's well at the origin (its stone), the trough and its water off to the north,
    /// the hero south of the well.
    fn yard(app: &mut App) -> (Entity, Entity) {
        app.world.spawn((
            Name::new("halfbell well"),
            Transform::from_translation(DVec3::Y * 0.425),
        ));
        app.world.spawn((
            Name::new(TROUGH),
            Transform::from_translation(DVec3::new(-3.0, 0.3, 0.0)),
        ));
        let water = app
            .world
            .spawn((
                Name::new(TROUGH_WATER),
                Transform::from_translation(DVec3::new(-3.0, 0.33, 0.0)),
            ))
            .id();
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                crate::Hero,
                PlayerControlled::default(),
                Mover::default(),
                Transform::from_translation(DVec3::new(0.3, 0.95, -1.8)),
            ))
            .id();
        (h, water)
    }

    fn run(app: &mut App, secs: f32) {
        for _ in 0..(secs * 20.0).round() as usize {
            app.update();
        }
    }

    fn p(app: &App, e: Entity, name: &str) -> f32 {
        app.world
            .get::<AnimationParams>(e)
            .map_or(0.0, |p| p.get(name))
    }

    fn the_well(app: &mut App) -> Entity {
        let mut q = app.world.query_filtered::<Entity, With<Well>>();
        q.iter(&app.world).next().expect("a well spot")
    }

    /// A well gets its spot (NPC AI's) and its bucket; drawn at, the bucket goes down and comes
    /// up and into the hand; thrown on a fire, the water flies and lands, dousing it.
    #[test]
    fn drawn_up_carried_and_thrown_on_a_fire() {
        let mut app = app();
        let (h, _) = yard(&mut app);
        app.update();
        let w = the_well(&mut app);
        assert_eq!(
            app.world.get::<UseSpot>(w).unwrap().kind,
            errands::well_kind(),
            "a spot the villagers draw at"
        );
        let at = app.world.get::<Transform>(w).unwrap().translation;
        assert!(at.length() < 1e-6, "on the ground at its middle: {at}");
        assert!(app.world.get::<Gear>(w).is_some(), "its bucket on the rim");
        app.update();
        assert!(app.world.get::<Interactable>(w).unwrap().enabled);
        assert!(draw(&mut app.world, h, w));
        assert!(!draw(&mut app.world, h, w), "once");
        // Between the windlass posts, on the hero's side (south): facing it.
        let me = app.world.get::<Transform>(h).unwrap().translation;
        let want = DVec3::new(0.0, 0.95, -f64::from(0.8 + STAND_GAP));
        assert!((me - want).length() < 1e-4, "at the lip: {me}");
        assert!(app.world.get::<PlayerControlled>(h).is_none());
        assert_eq!(p(&app, h, clip::DRAW_WATER), 1.0);
        run(&mut app, LOWER_S + 0.1);
        assert_eq!(app.world.resource::<Drawing>().stage, Stage::Hauling);
        run(&mut app, HAUL_S);
        assert_eq!(app.world.resource::<Drawing>().stage, Stage::Landing);
        assert_eq!(p(&app, h, clip::DRAW_WATER), 0.0);
        assert_eq!(p(&app, h, clip::CARRY), 1.0);
        run(&mut app, LAND_S);
        assert!(!app.world.contains_resource::<Drawing>());
        assert!(app.world.resource::<Pail>().full, "a full bucket in hand");
        assert!(
            app.world.get::<PlayerControlled>(h).is_some(),
            "the keys back"
        );
        // A fire ahead: the use point on it, and the water thrown at it.
        let t = Transform::from_translation(DVec3::new(0.0, 0.5, 3.0));
        app.world.spawn((
            Name::new("burning crate"),
            t,
            GlobalTransform::from(t),
            Combustible {
                fuel_kg: 10.0,
                state: BurnState::Burning,
                ..Default::default()
            },
            Burning {
                intensity: 0.8,
                ..Default::default()
            },
        ));
        app.update();
        let mut q = app.world.query::<(&Aim, &Interactable)>();
        let (aim, i) = q.iter(&app.world).next().expect("a use point on the fire");
        assert!(i.enabled && i.verb == THROW);
        let fire = aim.fire.expect("the fire");
        assert!((fire - DVec3::new(0.0, 0.5, 3.0)).length() < 1e-4);
        assert!(app.world.get::<Interactable>(w).is_some_and(|i| !i.enabled));
        assert!(throw(&mut app.world, h, fire, None));
        assert!(!throw(&mut app.world, h, fire, None), "once");
        assert!(app.world.get::<PlayerControlled>(h).is_none(), "held");
        run(&mut app, RELEASE_S + 0.1);
        assert!(!app.world.resource::<Pail>().full, "the water away");
        let flying = app.world.query::<&Drop>().iter(&app.world).count();
        assert!(flying as u32 >= DROPS / 2, "in the air: {flying}");
        run(&mut app, 0.8);
        assert_eq!(app.world.resource::<Splashes>().on_fires, 1, "landed");
        run(&mut app, THROW_S);
        assert!(app.world.resource::<Pail>().throw.is_none());
        assert!(app.world.get::<PlayerControlled>(h).is_some());
        // Empty, it can be drawn again; the drops have all come down.
        app.update();
        assert!(app.world.get::<Interactable>(w).unwrap().enabled);
        assert_eq!(app.world.query::<&Drop>().iter(&app.world).count(), 0);
    }

    /// Halfbell's trough takes a bucket at a time, the water rising, four a day.
    #[test]
    fn the_trough_takes_four_buckets_a_day() {
        let mut app = app();
        let (h, water) = yard(&mut app);
        app.update();
        let w = the_well(&mut app);
        let mut q = app.world.query_filtered::<Entity, With<Trough>>();
        let trough = q.iter(&app.world).next().expect("the trough");
        app.update();
        assert!(
            !app.world.get::<Interactable>(trough).unwrap().enabled,
            "nothing to pour"
        );
        for n in 1..=TROUGH_FILLS {
            give(&mut app.world, h, w, true);
            app.update();
            assert!(app.world.get::<Interactable>(trough).unwrap().enabled);
            assert!(pour(&mut app.world, h, trough), "bucket {n}");
            run(&mut app, THROW_S + 0.1);
            assert_eq!(app.world.get::<Trough>(trough).unwrap().fills, n);
            let y = app.world.get::<Transform>(water).unwrap().translation.y;
            assert!(
                (y - (0.33 + TROUGH_RISE * f64::from(n))).abs() < 1e-6,
                "the water up: {y}"
            );
        }
        give(&mut app.world, h, w, true);
        app.update();
        assert!(
            !app.world.get::<Interactable>(trough).unwrap().enabled,
            "full"
        );
        assert!(!pour(&mut app.world, h, trough));
    }
}
