//! The rest day's dance behind the shrine: a ring worn into the turf, the West End's free folk
//! dancing the branle round the piper of an afternoon, the old on the bench clapping, and the
//! hero joining in with a clap or a tune.
//!
//! * **The ground.** NPC AI's ring dance wants a `dance` spot (else an open yard named for a
//!   green, else the market), and the West End had none: on the rest day nobody ever danced.
//!   [`build`] lays the dancing ground on the grass behind the shrine, between the reeve's
//!   and the Saddlers' kitchen gardens: the spot in its middle, the ring the dancers tread worn
//!   bare in the turf, a bench for the old on its west side and a cask on a stand on its east.
//! * **The dance.** From two in the afternoon of the rest day until five, dry, whoever of the
//!   West End has nothing to do comes to it: the ring hand in hand round the piper (one of the
//!   old, else whoever the day picks), double left, single right, in and out; the old and the
//!   shy stand round and clap; the tired stand out and step in again (NPC AI's `merry`).
//! * **The hero.** Near the ring, "Clap along" ([`start`] with [`Doing::Clap`]: where they
//!   stand, facing in, the onlookers' clap). With a shepherd's pipe in the pack, "Play along
//!   on the pipe" ([`Doing::Pipe`]: just outside the ring on their side of it, facing in, the
//!   pipe at the lips and the piper's fingering). The move keys, or E on "Stop", stop it
//!   ([`stop`]); when the dance breaks up it stops by itself. Piped a while, someone of the
//!   ring presses a chit or two on the hero ([`COIN_EVERY_S`]), and Hob Garrow, who likes a
//!   merry afternoon, approves. "Join the dance" ([`Doing::Dance`]) takes the hero into the
//!   ring as NPC AI's guest, on a place by where they stood, hand in hand with the
//!   neighbours and stepping round with the rest (round 60).
//!
//! The holy-day dances of the English village green: the carole and the branle in a ring hand
//! in hand, a piper or a fiddler in the middle, the churchwardens' ale nearby (Hutton, *The
//! Rise and Fall of Merry England*, 1994).

use engine::core::registry::call_api;
use engine::prelude::*;
use engine::render::MaterialPreset;
use engine::world::animation::AnimationParams;
use engine::world::interact::{Interact, Interactable};
use engine::world::{LineKind, MoveIntent, SpokenLine, SpotKind, StoryEvent, UseSpot};
use engine_anim::build::humanoid as clip;
use engine_movement::mover::Mover;
use engine_movement::player::PlayerControlled;
use engine_npc::merry::{
    DANCE, Dances, MOST, ON_RING_M, PIPE_OUT_M, PIPER_IN_R, Part, WATCH_GAP_M,
};
use engine_rpg::{Belongings, Party};
use serde_json::json;

use crate::builder::{Builder, boards, timber};
use crate::flow::hero;
use crate::stage::{Site, mat};
use crate::village::{GREEN, LANE_YAW, lane};

/// The dancing ground's middle (the lane's frame: x along the lane toward the road, z across
/// it, out past the shrine). Its own frame is the lane's turned the same way.
pub const GROUND_AT: [f64; 2] = [0.8, 18.6];
pub const GROUND_NAME: &str = "westend dancing ground";
/// The ring trodden bare: the middle of the worn band from the ground's middle, the patches it
/// is worn in (each this wide), and the piper's patch in the middle (m).
const WORN_R: f64 = 1.65;
const WORN_PATCH: f32 = 1.1;
const WORN_PATCHES: usize = 24;
const PIPER_PATCH: f32 = 1.0;
/// The shepherd's pipe (items.json).
pub const PIPE: &str = "shepherds_pipe";
/// The hero claps or plays from within this of the onlookers' ring (m).
const NEAR_M: f64 = 3.0;
/// The move keys stop it once this long has gone (s): not on the keys still down from
/// walking up.
const SETTLE_S: f32 = 0.6;
/// A chit pressed on the hero for every this long piped (s), at most [`COINS_MOST`]; the
/// party judges it once a dance, piped this long at least ([`PLAYED_S`]).
pub const COIN_EVERY_S: f32 = 40.0;
const COINS_MOST: u32 = 4;
const PLAYED_S: f32 = 20.0;
/// The party's deed for a tune at the dance (engine_rpg's `party::DEEDS`).
pub const DEED: &str = "merry";
const CLAP_PROMPT: &str = "Clap along";
const PIPE_PROMPT: &str = "Play along on the pipe";
const STOP_CLAP: &str = "Stop clapping";
const STOP_PIPE: &str = "Stop playing";
const DANCE_PROMPT: &str = "Join the dance";
const STOP_DANCE: &str = "Leave the ring";
/// Over to a place in the ring that moved (m/s): faster than the ring steps round.
const STEP_IN_MPS: f64 = 1.6;
const WELL_PIPED: [&str; 3] = [
    "Well piped! Here, for your trouble.",
    "That's a tune to dance to! Take this.",
    "You'll pipe for us again, I hope. Here.",
];

/// What the hero does at the dance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    Clap,
    Pipe,
    /// In the ring, NPC AI's guest.
    Dance,
}

/// A dance going on, as the hero sees it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ring {
    pub key: u64,
    /// Its middle (feet).
    pub at: DVec3,
    pub radius: f64,
    pub dancers: usize,
    /// Where its piper stands now, if it has one.
    pub piper_at: Option<DVec3>,
}

/// The hero at the dance (held still while it lasts).
#[derive(Resource, Debug, Clone, Copy)]
pub struct AtDance {
    pub doing: Doing,
    pub key: u64,
    pub t: f32,
}

/// The hero's afternoons at the dance, for the log and the party.
#[derive(Resource, Debug, Default, Clone)]
pub struct Merry {
    pub piped_s: f32,
    pub coins: u32,
    pub claps: u32,
    /// In the ring as NPC AI's guest (s).
    pub danced_s: f32,
    /// The dances the party has judged the hero's piping or dancing at.
    judged: Vec<u64>,
}

/// What E does at the dance.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Pick {
    Start(Doing),
    Stop,
}

/// The hero's use points at the dance: the clap or the pipe (or stopping), and joining the
/// ring.
#[derive(Component, Debug, Clone, Copy, Default)]
struct Aim {
    slot: u8,
    pick: Option<Pick>,
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

fn says(world: &mut World, who: Entity, to: Entity, line: &str) {
    let name = name_of(world, who);
    world.write_message(SpokenLine {
        kind: LineKind::Bark,
        to: Some(to),
        ..SpokenLine::new(who, name, line)
    });
}

fn param(world: &mut World, e: Entity, name: &str, v: f32) {
    let mut p = world.get::<AnimationParams>(e).cloned().unwrap_or_default();
    if p.get(name) != v {
        p.set(name, v);
        world.entity_mut(e).insert(p);
    }
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

fn now(world: &World) -> f64 {
    world.resource::<Time>().elapsed_secs_f64()
}

/// A point of the dancing ground's frame (its middle at the origin, +Z out away from the
/// lane), world.
pub fn point(site: &Site, x: f64, y: f64, z: f64) -> DVec3 {
    let o = site.at(lane(GROUND_AT[0], GROUND_AT[1]));
    o + (Quat::from_rotation_y(LANE_YAW.to_radians()) * Vec3::new(x as f32, y as f32, z as f32))
        .as_dvec3()
}

/// A spot facing `facing` (its −Z, as NPC AI reads spots).
fn spot_turn(facing: Vec3) -> Quat {
    Quat::from_rotation_y((-facing.x).atan2(-facing.z))
}

/// The dancing ground behind the shrine: NPC AI's `dance` spot in the middle, the worn ring,
/// the bench and the cask (world frame, after the West End).
pub fn build(world: &mut World) {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let mut queue = bevy_ecs::world::CommandQueue::default();
    {
        let mut commands = Commands::new(&mut queue, world);
        let mut b = Builder {
            c: &mut commands,
            o: point(&site, 0.0, 0.0, 0.0),
            yaw: LANE_YAW,
        };
        ground(&mut b);
    }
    queue.apply(world);
}

/// The ground in its own frame.
fn ground(b: &mut Builder) {
    // The turf worn to earth where the ring treads and where the piper stands.
    let worn = || mat(MaterialPreset::ForestSoil, [0.6, 0.5, 0.4]);
    let patch = |r: f32| Shape::Cylinder {
        radius: r * 0.5,
        height: 0.02,
        segments: 14,
    };
    for k in 0..WORN_PATCHES {
        let a = std::f64::consts::TAU * k as f64 / WORN_PATCHES as f64;
        let at = b.p(WORN_R * a.cos(), 0.012, WORN_R * a.sin());
        b.c.spawn((
            Name::new(format!("{GROUND_NAME} worn {}", k + 1)),
            Transform::from_translation(at),
            MeshRenderer::new(patch(WORN_PATCH), worn()).without_shadows(),
        ));
    }
    b.c.spawn((
        Name::new(format!("{GROUND_NAME} worn middle")),
        Transform::from_translation(b.p(0.0, 0.012, 0.0)),
        MeshRenderer::new(patch(PIPER_PATCH), worn()).without_shadows(),
    ));
    // A bench for the old on the west side, facing in.
    b.deco(
        &format!("{GROUND_NAME} bench"),
        [-5.05, 0.42, -0.95],
        [-4.65, 0.47, 0.95],
        boards(),
    );
    for z in [-0.8, 0.8] {
        b.deco(
            &format!("{GROUND_NAME} bench leg"),
            [-4.95, 0.0, z - 0.04],
            [-4.75, 0.42, z + 0.04],
            timber(),
        );
    }
    // The ale cask on its stand on the east side, two iron hoops, a tankard on the stand.
    b.bx(
        &format!("{GROUND_NAME} cask stand"),
        [4.35, 0.0, -0.4],
        [5.15, 0.32, 0.4],
        timber(),
    );
    let cask = b.p(4.75, 0.32 + 0.36, 0.0);
    b.c.spawn((
        Name::new(format!("{GROUND_NAME} cask")),
        Transform::from_translation(cask),
        MeshRenderer::new(
            Shape::Cylinder {
                radius: 0.3,
                height: 0.72,
                segments: 18,
            },
            StandardMaterial::hex(0x7a5634).with_roughness(0.8),
        ),
    ));
    for y in [0.14, 0.58] {
        b.c.spawn((
            Name::new(format!("{GROUND_NAME} cask hoop")),
            Transform::from_translation(b.p(4.75, 0.32 + y, 0.0)),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: 0.307,
                    height: 0.04,
                    segments: 18,
                },
                StandardMaterial::hex(0x34322f)
                    .with_roughness(0.5)
                    .with_metallic(0.7),
            ),
        ));
    }
    b.c.spawn((
        Name::new(format!("{GROUND_NAME} tankard")),
        Transform::from_translation(b.p(4.5, 0.32 + 0.07, 0.3)),
        MeshRenderer::new(
            Shape::Cylinder {
                radius: 0.045,
                height: 0.14,
                segments: 12,
            },
            StandardMaterial::hex(0x8d8a84)
                .with_roughness(0.35)
                .with_metallic(0.8),
        ),
    ));
    let facing = b.dir(Vec3::NEG_Z);
    b.c.spawn((
        Name::new(format!("{GROUND_NAME} spot")),
        Transform::from_translation(b.p(0.0, 0.0, 0.0)).with_rotation(spot_turn(facing)),
        UseSpot {
            kind: SpotKind::Other(DANCE.into()),
            owner: String::new(),
            hours: [0.0, 0.0],
            action: String::new(),
            room: GREEN.into(),
        },
    ));
}

/// The dances going on now.
pub fn rings(world: &World) -> Vec<Ring> {
    let t = now(world);
    world
        .get_resource::<Dances>()
        .map(|d| {
            d.dances
                .iter()
                .map(|x| Ring {
                    key: x.key,
                    at: x.at,
                    radius: x.radius(),
                    dancers: x.dancers().count(),
                    piper_at: x
                        .members
                        .iter()
                        .find(|m| m.part == Part::Piper)
                        .and_then(|m| x.place_of(m.who, t))
                        .map(|p| p.0),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn busy(world: &World, h: Entity) -> bool {
    crate::dining::seated(world, h)
        || crate::beds::abed(world, h)
        || crate::woodcut::at_it(world)
        || crate::wells::at_it(world)
        || crate::stocks::at_it(world)
        || crate::street::at_it(world)
        || crate::chapel::at_it(world)
        || crate::wedding::at_it(world)
        || crate::firepit::at_it(world)
        || crate::bodies::carrying(world).is_some()
        || crate::drag::dragging(world).is_some()
        || crate::escort::escorting(world).is_some()
        || crate::tend::tending(world).is_some()
        || crate::threaten::menacing(world).is_some()
        || crate::reactions::holding(world)
        || crate::rest::fight_on(world)
        || world.get::<crate::riding::Mounted>(h).is_some()
}

/// Whether the hero is clapping or piping at the dance.
pub fn at_it(world: &World) -> bool {
    world.contains_resource::<AtDance>()
}

fn has_pipe(world: &World, h: Entity) -> bool {
    world
        .get::<Belongings>(h)
        .is_some_and(|b| b.count(PIPE) > 0)
}

fn feet(world: &World, h: Entity) -> Option<DVec3> {
    world
        .get::<Transform>(h)
        .map(|t| t.translation - DVec3::Y * 0.95)
}

fn hold_still(world: &mut World, h: Entity) {
    if world
        .get_resource::<crate::archery::Arms>()
        .is_some_and(|a| a.out)
    {
        let _ = call_api(world, "rpg.arms", json!({"out": false}));
    }
    let mut ent = world.entity_mut(h);
    ent.remove::<PlayerControlled>();
    if let Some(mut m) = ent.get_mut::<Mover>() {
        m.disabled = true;
        m.reset_motion();
    }
    if let Some(mut i) = ent.get_mut::<MoveIntent>() {
        *i = MoveIntent::default();
    }
}

fn let_go(world: &mut World, h: Entity) {
    let mut ent = world.entity_mut(h);
    ent.insert(PlayerControlled::default());
    if let Some(mut m) = ent.get_mut::<Mover>() {
        m.disabled = false;
        m.reset_motion();
    }
}

/// The nearest dance whose onlookers' ring the hero is within reach of.
fn ring_near(world: &World, me: DVec3) -> Option<Ring> {
    rings(world)
        .into_iter()
        .filter(|r| flat(me, r.at) < r.radius + WATCH_GAP_M + NEAR_M)
        .min_by(|a, b| flat(me, a.at).total_cmp(&flat(me, b.at)))
}

/// The way out from the ring's middle toward `me` (flat, unit).
fn out_toward(r: &Ring, me: DVec3) -> DVec3 {
    DVec3::new(me.x - r.at.x, 0.0, me.z - r.at.z).normalize_or(DVec3::X)
}

/// Where the hero plays from: just outside the ring on their side of it, a little round from
/// a piper standing out there (a small ring's), facing in.
pub fn piping_place(r: &Ring, me: DVec3) -> (DVec3, DVec3) {
    let mut out = out_toward(r, me);
    if let Some(p) = r.piper_at
        && r.radius < PIPER_IN_R
    {
        let theirs = DVec3::new(p.x - r.at.x, 0.0, p.z - r.at.z).normalize_or(DVec3::X);
        if out.dot(theirs) > 0.75 {
            let turn = DQuat::from_rotation_y(0.9);
            out = turn * out;
        }
    }
    let at = r.at + out * (r.radius + PIPE_OUT_M);
    (DVec3::new(at.x, r.at.y, at.z), -out)
}

/// The hero claps along where they stand, steps to the ring's edge and pipes, or joins the
/// ring (NPC AI's guest: it gives them a place in the ring by where they stand, and
/// `in_the_ring` keeps them on it). False if busy, at it, no dance near, (to pipe) without a
/// pipe, or (to dance) the ring full.
pub fn start(world: &mut World, h: Entity, doing: Doing) -> bool {
    if at_it(world) || busy(world, h) {
        return false;
    }
    if doing == Doing::Pipe && !has_pipe(world, h) {
        return false;
    }
    let Some(me) = feet(world, h) else {
        return false;
    };
    let Some(r) = ring_near(world, me) else {
        return false;
    };
    if doing == Doing::Dance && r.dancers >= MOST {
        return false;
    }
    hold_still(world, h);
    match doing {
        Doing::Clap => {
            crate::flow::place_hero(world, h, me, (-out_toward(&r, me)).as_vec3());
            param(world, h, clip::CLAP, 1.0);
        }
        Doing::Pipe => {
            let (at, facing) = piping_place(&r, me);
            crate::flow::place_hero(world, h, at, facing.as_vec3());
            param(world, h, clip::PIPE, 1.0);
        }
        Doing::Dance => {
            if let Some(mut d) = world.get_resource_mut::<Dances>() {
                d.guest(h, me);
            }
        }
    }
    world.insert_resource(AtDance {
        doing,
        key: r.key,
        t: 0.0,
    });
    if doing == Doing::Clap {
        world.get_resource_or_insert_with(Merry::default).claps += 1;
    }
    world.write_message(StoryEvent {
        kind: match doing {
            Doing::Clap => "clap_along",
            Doing::Pipe => "pipe_along",
            Doing::Dance => "join_dance",
        }
        .into(),
        actor: Some(h),
        target: None,
        item: GREEN.into(),
        place: GREEN.into(),
        amount: 0.0,
    });
    true
}

/// The hero where `feet` is, facing `face`, leaving the movement module's own state be (its
/// placing would have them falling for a step, every step).
fn set_at(world: &mut World, h: Entity, feet: DVec3, face: Vec3) {
    if let Some(mut t) = world.get_mut::<Transform>(h) {
        t.translation = feet + DVec3::Y * 0.95;
    }
    crate::flow::face(world, h, face);
    let Some(t) = world.get::<Transform>(h).copied() else {
        return;
    };
    if let Some(mut g) = world.get_mut::<GlobalTransform>(h) {
        *g = GlobalTransform::from(t);
    }
}

/// The hero in the ring as NPC AI's guest: told where they are each frame, put on their place
/// once it is given and kept on it as the ring steps round, hand in hand with the neighbours
/// (the animation's `dance`); over to a place that moved when someone came in or stood out;
/// in a full ring, clapping with the onlookers.
fn in_the_ring(world: &mut World, h: Entity, dt: f32) {
    let Some(me) = feet(world, h) else {
        return;
    };
    let t = now(world);
    let spot = {
        let Some(mut d) = world.get_resource_mut::<Dances>() else {
            return;
        };
        d.guest(h, me);
        d.of(h).and_then(|x| {
            let part = x.members.iter().find(|m| m.who == h)?.part;
            Some((x.place_of(h, t)?, part))
        })
    };
    let Some(((place, face), part)) = spot else {
        return;
    };
    let gap = flat(me, place);
    let step = STEP_IN_MPS * f64::from(dt);
    let at = if gap <= step || gap > ON_RING_M {
        place
    } else {
        me + (place - me).with_y(0.0) / gap * step
    };
    set_at(world, h, DVec3::new(at.x, place.y, at.z), face);
    let dancing = if part == Part::Dancer { 1.0 } else { 0.0 };
    param(world, h, clip::DANCE, dancing);
    param(world, h, clip::CLAP, 1.0 - dancing);
}

/// Out of the ring: the time danced counted, and the party's say once a dance.
fn danced(world: &mut World, h: Entity, a: AtDance) {
    let judge = {
        let mut m = world.get_resource_or_insert_with(Merry::default);
        m.danced_s += a.t;
        let judge = a.t >= PLAYED_S && !m.judged.contains(&a.key);
        if judge {
            m.judged.push(a.key);
        }
        judge
    };
    world.write_message(StoryEvent {
        kind: "danced".into(),
        actor: Some(h),
        target: None,
        item: GREEN.into(),
        place: GREEN.into(),
        amount: f64::from(a.t),
    });
    if judge {
        let members: Vec<Entity> = world
            .get::<Party>(h)
            .map(|p| p.members.iter().filter_map(|m| m.who).collect())
            .unwrap_or_default();
        for m in members {
            engine_rpg::party::approve(world, h, m, DEED, None);
        }
    }
}

/// Someone of the dance `key` near `me` to thank the hero: an onlooker, else a dancer.
fn thanker(world: &World, key: u64, me: DVec3) -> Option<Entity> {
    let d = world.get_resource::<Dances>()?;
    let dance = d.dances.iter().find(|x| x.key == key)?;
    let dist = |e: Entity| {
        world
            .get::<Transform>(e)
            .map_or(f64::MAX, |t| flat(t.translation, me))
    };
    let pick = |part: Part| {
        dance
            .members
            .iter()
            .filter(|m| m.part == part)
            .map(|m| m.who)
            .min_by(|a, b| dist(*a).total_cmp(&dist(*b)))
    };
    pick(Part::Onlooker).or_else(|| pick(Part::Dancer))
}

/// The hero stops: the clap or the pipe put away, the keys back. Piped a while, a chit or two
/// pressed on them by one of the ring, and the party's say once a dance.
pub fn stop(world: &mut World, h: Entity) {
    let Some(a) = world.get_resource::<AtDance>().copied() else {
        return;
    };
    world.remove_resource::<AtDance>();
    param(world, h, clip::CLAP, 0.0);
    param(world, h, clip::PIPE, 0.0);
    param(world, h, clip::DANCE, 0.0);
    if let Some(mut d) = world.get_resource_mut::<Dances>() {
        d.unguest(h);
    }
    let_go(world, h);
    if a.doing == Doing::Dance {
        danced(world, h, a);
        return;
    }
    if a.doing != Doing::Pipe {
        return;
    }
    let coins = ((a.t / COIN_EVERY_S).floor() as u32).min(COINS_MOST);
    let me = feet(world, h).unwrap_or_default();
    let by = thanker(world, a.key, me);
    let judged_before = world
        .get_resource::<Merry>()
        .is_some_and(|m| m.judged.contains(&a.key));
    let judge = a.t >= PLAYED_S && !judged_before;
    let n = {
        let mut m = world.get_resource_or_insert_with(Merry::default);
        m.piped_s += a.t;
        if judge {
            m.judged.push(a.key);
        }
        if coins > 0 && by.is_some() {
            m.coins += coins;
        }
        m.coins
    };
    world.write_message(StoryEvent {
        kind: "piped".into(),
        actor: Some(h),
        target: by,
        item: PIPE.into(),
        place: GREEN.into(),
        amount: f64::from(a.t),
    });
    if let (Some(by), true) = (by, coins > 0) {
        let _ = call_api(
            world,
            "rpg.give",
            json!({"who": h.to_bits(), "item": "chit", "count": coins}),
        );
        says(world, by, h, WELL_PIPED[n as usize % WELL_PIPED.len()]);
    }
    if judge {
        let members: Vec<Entity> = world
            .get::<Party>(h)
            .map(|p| p.members.iter().filter_map(|m| m.who).collect())
            .unwrap_or_default();
        for m in members {
            engine_rpg::party::approve(world, h, m, DEED, None);
        }
    }
}

/// The hero at the dance: the time counted, stopped by the move keys or when the dance breaks
/// up (`Update`).
fn acting(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let Some(mut a) = world.get_resource::<AtDance>().copied() else {
        return;
    };
    let Some(h) = hero(world) else {
        world.remove_resource::<AtDance>();
        return;
    };
    a.t += dt;
    world.insert_resource(a);
    if a.doing == Doing::Dance {
        in_the_ring(world, h, dt);
    }
    let moving = world
        .get_resource::<engine::input::ActionState>()
        .is_some_and(|s| s.axis("move").length() > 0.5);
    let over = !rings(world).iter().any(|r| r.key == a.key);
    if over || (moving && a.t > SETTLE_S) {
        stop(world, h);
    }
}

/// One of the hero's use points at the dance: spawned the first time it is wanted, moved to
/// `point` and shown with `verb` while `pick` is some.
fn aim(world: &mut World, slot: u8, pick: Option<Pick>, point: Option<DVec3>, verb: &str) {
    let found = world
        .query::<(Entity, &Aim)>()
        .iter(world)
        .find(|(_, a)| a.slot == slot)
        .map(|(e, _)| e);
    let e = match (found, pick) {
        (Some(e), _) => e,
        (None, Some(_)) => world
            .spawn((
                Name::new("at the dance"),
                Transform::IDENTITY,
                GlobalTransform::IDENTITY,
                Aim { slot, pick: None },
                Interactable {
                    enabled: false,
                    ..Interactable::new(CLAP_PROMPT).reach((WATCH_GAP_M + NEAR_M + 1.0) as f32)
                },
            ))
            .id(),
        (None, None) => return,
    };
    if let Some(p) = point {
        let t = Transform::from_translation(p);
        world.entity_mut(e).insert((t, GlobalTransform::from(t)));
    }
    if let Some(mut a) = world.get_mut::<Aim>(e) {
        a.pick = pick;
    }
    if let Some(mut i) = world.get_mut::<Interactable>(e) {
        if i.enabled != pick.is_some() {
            i.enabled = pick.is_some();
        }
        if i.verb != verb {
            i.verb = verb.to_string();
        }
    }
}

/// The use points: "Stop" at the hero while at it; else, by a dance within reach, "Clap along"
/// (or "Play along on the pipe") on the ring's near edge and, while the ring has room, "Join
/// the dance" a little round from it (`Update`).
fn prompts(world: &mut World) {
    let h = hero(world);
    let me = h.and_then(|h| feet(world, h));
    let doing = world.get_resource::<AtDance>().map(|a| a.doing);
    let free = h.is_some_and(|h| !busy(world, h));
    let piper = h.is_some_and(|h| has_pipe(world, h));
    let key = world.get_resource::<AtDance>().map(|a| a.key);
    let mut music = (None, None, CLAP_PROMPT);
    let mut ring = (None, None, DANCE_PROMPT);
    match (me, doing) {
        (Some(me), Some(d)) => {
            // A little in from the hero toward the ring's middle.
            let inward = rings(world)
                .iter()
                .find(|r| Some(r.key) == key)
                .map_or(DVec3::ZERO, |r| -out_toward(r, me));
            let verb = match d {
                Doing::Clap => STOP_CLAP,
                Doing::Pipe => STOP_PIPE,
                Doing::Dance => STOP_DANCE,
            };
            music = (
                Some(Pick::Stop),
                Some(me + inward * 0.6 + DVec3::Y * 1.1),
                verb,
            );
        }
        (Some(me), None) if free => {
            if let Some(r) = ring_near(world, me) {
                let out = out_toward(&r, me);
                let edge = r.at + out * (r.radius + 0.6) + DVec3::Y * 1.0;
                let side = DVec3::new(-out.z, 0.0, out.x) * 0.7;
                let (what, verb) = if piper {
                    (Doing::Pipe, PIPE_PROMPT)
                } else {
                    (Doing::Clap, CLAP_PROMPT)
                };
                music = (Some(Pick::Start(what)), Some(edge + side), verb);
                if r.dancers < MOST {
                    ring = (
                        Some(Pick::Start(Doing::Dance)),
                        Some(edge - side),
                        DANCE_PROMPT,
                    );
                }
            }
        }
        _ => {}
    }
    aim(world, 0, music.0, music.1, music.2);
    aim(world, 1, ring.0, ring.1, ring.2);
}

/// The use key at the dance (`Update`).
fn use_dance(mut commands: Commands, mut used: MessageReader<Interact>, aims: Query<&Aim>) {
    for u in used.read() {
        let Ok(a) = aims.get(u.target) else { continue };
        let Some(pick) = a.pick else { continue };
        let actor = u.actor;
        commands.queue(move |world: &mut World| {
            if hero(world) != Some(actor) {
                return;
            }
            match pick {
                Pick::Start(d) => {
                    start(world, actor, d);
                }
                Pick::Stop => stop(world, actor),
            }
        });
    }
}

/// One dance for the log: how many dance and how many of those are on their places in the
/// ring, the onlookers, the piper.
fn dance_line(world: &World, x: &engine_npc::merry::Dance, t: f64) -> String {
    let piper = x
        .members
        .iter()
        .find(|m| m.part == Part::Piper)
        .map(|m| name_of(world, m.who));
    let on_ring = |m: &&engine_npc::merry::Member| {
        m.part == Part::Dancer
            && x.place_of(m.who, t).is_some_and(|(p, _)| {
                world
                    .get::<Transform>(m.who)
                    .is_some_and(|tr| flat(tr.translation, p) < 1.2)
            })
    };
    format!(
        "{} dancers {} (on the ring {}) onlookers {} piper {piper:?} r {:.2} for {:.0} s \
         figures {}",
        x.place,
        x.dancers().count(),
        x.members.iter().filter(on_ring).count(),
        x.members
            .iter()
            .filter(|m| m.part == Part::Onlooker)
            .count(),
        x.radius(),
        t - x.since,
        x.figures
    )
}

/// The dances, who is in them, and the hero, for the tour's log.
pub fn summary(world: &mut World) -> String {
    let t = now(world);
    let dances: Vec<String> = world
        .get_resource::<Dances>()
        .map(|d| d.dances.iter().map(|x| dance_line(world, x, t)).collect())
        .unwrap_or_default();
    let merry = world.get_resource::<Merry>().cloned().unwrap_or_default();
    let act = world.get_resource::<AtDance>().map(|a| (a.doing, a.t));
    let mut prompt: Vec<(u8, bool, String)> = world
        .query::<(&Aim, &Interactable)>()
        .iter(world)
        .map(|(a, i)| (a.slot, i.enabled, i.verb.clone()))
        .collect();
    prompt.sort_by_key(|p| p.0);
    let guests = world.get_resource::<Dances>().map_or(0, |d| d.guests.len());
    let spots = world
        .query::<&UseSpot>()
        .iter(world)
        .filter(|s| matches!(&s.kind, SpotKind::Other(k) if k == DANCE))
        .count();
    format!(
        "dances {dances:?}; hero {act:?} piped {:.0} s coins {} claps {} danced {:.0} s, \
         guests {guests}; prompts {prompt:?}; dance spots {spots}",
        merry.piped_s, merry.coins, merry.claps, merry.danced_s
    )
}

/// The dance's systems.
pub fn register(app: &mut App) {
    app.init_resource::<Merry>();
    app.add_systems(Update, (prompts, use_dance, acting).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine_npc::merry::{Dance, Member};
    use engine_rpg::RpgRecords;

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
                records: Some(RpgRecords::base()),
            },
        ));
        app.add_message::<SpokenLine>().add_message::<StoryEvent>();
        app.init_resource::<Dances>();
        register(&mut app);
        app
    }

    fn run(app: &mut App, secs: f32) {
        for _ in 0..(secs * 20.0).round() as usize {
            app.update();
        }
    }

    fn the_hero(app: &mut App, feet: DVec3, pipe: bool) -> Entity {
        let t = Transform::from_translation(feet + DVec3::Y * 0.95);
        let mut bag = Belongings::default();
        if pipe {
            bag.add(&RpgRecords::base(), PIPE, 1, None).unwrap();
        }
        app.world
            .spawn((
                Name::new("Wren"),
                crate::Hero,
                PlayerControlled::default(),
                Mover::default(),
                bag,
                t,
                GlobalTransform::from(t),
            ))
            .id()
    }

    /// A ring of eight round the middle with a piper in it and two looking on.
    fn a_dance(app: &mut App) -> u64 {
        let mut members = Vec::new();
        for (k, part) in std::iter::repeat_n(Part::Dancer, 8)
            .chain([Part::Piper, Part::Onlooker, Part::Onlooker])
            .enumerate()
        {
            let at = DVec3::new(-3.0 + k as f64 * 0.5, 0.0, -4.0);
            let who = app
                .world
                .spawn((
                    Name::new(format!("Dancer {k}")),
                    Transform::from_translation(at),
                ))
                .id();
            members.push(Member {
                who,
                part,
                since: 0.0,
                stamina: 150.0,
                goal: None,
            });
        }
        app.world.resource_mut::<Dances>().dances.push(Dance {
            key: 7,
            at: DVec3::ZERO,
            place: "dance".into(),
            since: 0.0,
            turn: 0.0,
            members,
            figures: 0,
        });
        7
    }

    fn p(app: &App, h: Entity, name: &str) -> f32 {
        app.world
            .get::<AnimationParams>(h)
            .map_or(0.0, |p| p.get(name))
    }

    /// The ground behind the shrine: NPC AI's dance spot in its middle and the ring worn round
    /// it.
    #[test]
    fn the_ground_gets_its_dance_spot_and_its_worn_ring() {
        let mut app = app();
        app.world.insert_resource(Site::default());
        build(&mut app.world);
        let site = Site::default();
        let mut q = app.world.query::<(&UseSpot, &Transform)>();
        let spots: Vec<(UseSpot, Transform)> = q
            .iter(&app.world)
            .filter(|(s, _)| s.kind == SpotKind::Other(DANCE.into()))
            .map(|(s, t)| (s.clone(), *t))
            .collect();
        assert_eq!(spots.len(), 1);
        assert!((spots[0].1.translation - point(&site, 0.0, 0.0, 0.0)).length() < 1e-6);
        let mut names = app.world.query::<&Name>();
        let worn = names
            .iter(&app.world)
            .filter(|n| n.as_str().starts_with(&format!("{GROUND_NAME} worn")))
            .count();
        assert_eq!(worn, WORN_PATCHES + 1);
    }

    /// Piping along: at the ring's edge on the hero's side facing in, the pipe up; stopped
    /// after a while, two chits pressed on them by an onlooker and the keys back. Clapping
    /// along where they stand; the clap stops when the dance breaks up. No pipe, no piping.
    #[test]
    fn the_hero_pipes_along_and_is_paid_and_claps_till_the_dance_ends() {
        let mut app = app();
        let key = a_dance(&mut app);
        // On the side away from the small ring's piper (out at 0.72 rad, by the key).
        let h = the_hero(&mut app, DVec3::new(-4.5, 0.0, 0.0), true);
        app.update();
        let r = rings(&app.world)[0];
        assert_eq!(r.key, key);
        assert_eq!(r.dancers, 8);
        assert!(start(&mut app.world, h, Doing::Pipe));
        assert!(!start(&mut app.world, h, Doing::Clap), "once at a time");
        let at = feet(&app.world, h).unwrap();
        let want = DVec3::new(-(r.radius + PIPE_OUT_M), 0.0, 0.0);
        assert!((at - want).length() < 1e-4, "at the ring's edge: {at}");
        assert_eq!(p(&app, h, clip::PIPE), 1.0);
        assert!(app.world.get::<PlayerControlled>(h).is_none());
        run(&mut app, 2.0 * COIN_EVERY_S + 5.0);
        assert!(at_it(&app.world), "still piping");
        stop(&mut app.world, h);
        assert_eq!(app.world.get::<Belongings>(h).unwrap().chits, 2);
        assert_eq!(p(&app, h, clip::PIPE), 0.0);
        assert!(
            app.world.get::<PlayerControlled>(h).is_some(),
            "the keys back"
        );
        let m = app.world.resource::<Merry>().clone();
        assert_eq!(m.coins, 2);
        assert!(m.piped_s > 2.0 * COIN_EVERY_S);

        // Clapping where they stand.
        let here = feet(&app.world, h).unwrap();
        assert!(start(&mut app.world, h, Doing::Clap));
        assert!((feet(&app.world, h).unwrap() - here).length() < 1e-4);
        assert_eq!(p(&app, h, clip::CLAP), 1.0);
        app.world.resource_mut::<Dances>().dances.clear();
        run(&mut app, 0.2);
        assert!(!at_it(&app.world), "the dance broke up");
        assert_eq!(p(&app, h, clip::CLAP), 0.0);
        assert_eq!(app.world.get::<Belongings>(h).unwrap().chits, 2);

        // Without a pipe, only a clap.
        a_dance(&mut app);
        let other = the_hero(&mut app, DVec3::new(0.0, 0.0, 4.5), false);
        assert!(!start(&mut app.world, other, Doing::Pipe));
    }

    /// Joining the dance: NPC AI's guest (put in the ring here by hand), set on their place
    /// and kept on it as the ring steps round, hands joined; out again with the time counted
    /// and the town told.
    #[test]
    fn the_hero_joins_the_ring_and_keeps_their_place() {
        let mut app = app();
        let key = a_dance(&mut app);
        let h = the_hero(&mut app, DVec3::new(-4.5, 0.0, 0.0), false);
        app.update();
        assert!(start(&mut app.world, h, Doing::Dance));
        assert!(!start(&mut app.world, h, Doing::Clap), "once at a time");
        let guests = |app: &App| app.world.resource::<Dances>().guests.len();
        assert_eq!(guests(&app), 1);
        {
            let mut d = app.world.resource_mut::<Dances>();
            let x = d.dances.iter_mut().find(|x| x.key == key).unwrap();
            x.members.insert(
                0,
                Member {
                    who: h,
                    part: Part::Dancer,
                    since: 0.0,
                    stamina: f64::INFINITY,
                    goal: None,
                },
            );
        }
        run(&mut app, 3.0);
        let t = now(&app.world);
        let (want, _) = app
            .world
            .resource::<Dances>()
            .of(h)
            .and_then(|x| x.place_of(h, t))
            .expect("a place in the ring");
        let at = feet(&app.world, h).unwrap();
        assert!(flat(at, want) < 0.2, "on their place: {at} {want}");
        assert_eq!(p(&app, h, clip::DANCE), 1.0);
        assert_eq!(p(&app, h, clip::CLAP), 0.0);
        run(&mut app, PLAYED_S);
        stop(&mut app.world, h);
        assert_eq!(p(&app, h, clip::DANCE), 0.0);
        assert_eq!(guests(&app), 0, "out of the ring");
        assert!(app.world.resource::<Merry>().danced_s > PLAYED_S);
        assert!(
            app.world.get::<PlayerControlled>(h).is_some(),
            "the keys back"
        );
    }

    /// A small ring's piper stands outside it: the hero plays from a little round from them.
    #[test]
    fn the_hero_keeps_clear_of_a_small_rings_piper() {
        let r = Ring {
            key: 1,
            at: DVec3::ZERO,
            radius: 1.1,
            dancers: 6,
            piper_at: Some(DVec3::new(2.3, 0.0, 0.0)),
        };
        let (at, facing) = piping_place(&r, DVec3::new(5.0, 0.0, 0.2));
        assert!((flat(at, DVec3::ZERO) - (1.1 + PIPE_OUT_M)).abs() < 1e-6);
        assert!(flat(at, DVec3::new(2.3, 0.0, 0.0)) > 1.0, "{at}");
        assert!(facing.dot(-at.normalize()) > 0.999);
    }
}
