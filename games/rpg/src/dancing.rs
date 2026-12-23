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
//!   merry afternoon, approves.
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
use engine_npc::merry::{DANCE, Dances, PIPE_OUT_M, PIPER_IN_R, Part, WATCH_GAP_M};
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
    /// The dances the party has judged the hero's piping at.
    judged: Vec<u64>,
}

/// What E does at the dance.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Pick {
    Start(Doing),
    Stop,
}

/// The hero's use point at the dance.
#[derive(Component, Debug, Clone, Copy, Default)]
struct Aim {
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

/// The hero claps along where they stand, or steps to the ring's edge and pipes. False if
/// busy, at it, no dance near, or (to pipe) without a pipe.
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
    hold_still(world, h);
    let (at, facing, name) = match doing {
        Doing::Clap => (me, -out_toward(&r, me), clip::CLAP),
        Doing::Pipe => {
            let (at, facing) = piping_place(&r, me);
            (at, facing, clip::PIPE)
        }
    };
    crate::flow::place_hero(world, h, at, facing.as_vec3());
    param(world, h, name, 1.0);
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
    let_go(world, h);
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
    let moving = world
        .get_resource::<engine::input::ActionState>()
        .is_some_and(|s| s.axis("move").length() > 0.5);
    let over = !rings(world).iter().any(|r| r.key == a.key);
    if over || (moving && a.t > SETTLE_S) {
        stop(world, h);
    }
}

/// The use point: "Stop" at the hero while at it, else on the near edge of a dance within
/// reach (`Update`).
fn prompts(world: &mut World) {
    let h = hero(world);
    let me = h.and_then(|h| feet(world, h));
    let doing = world.get_resource::<AtDance>().map(|a| a.doing);
    let free = h.is_some_and(|h| !busy(world, h));
    let piper = h.is_some_and(|h| has_pipe(world, h));
    let key = world.get_resource::<AtDance>().map(|a| a.key);
    let (pick, point) = match (me, doing) {
        (Some(me), Some(_)) => {
            // A little in from the hero toward the ring's middle.
            let inward = rings(world)
                .iter()
                .find(|r| Some(r.key) == key)
                .map_or(DVec3::ZERO, |r| -out_toward(r, me));
            (Some(Pick::Stop), Some(me + inward * 0.6 + DVec3::Y * 1.1))
        }
        (Some(me), None) if free => match ring_near(world, me) {
            Some(r) => {
                let edge = r.at + out_toward(&r, me) * (r.radius + 0.6) + DVec3::Y * 1.0;
                let what = if piper { Doing::Pipe } else { Doing::Clap };
                (Some(Pick::Start(what)), Some(edge))
            }
            None => (None, None),
        },
        _ => (None, None),
    };
    let aim = world
        .query_filtered::<Entity, With<Aim>>()
        .iter(world)
        .next();
    let aim = match (aim, pick) {
        (Some(a), _) => a,
        (None, Some(_)) => world
            .spawn((
                Name::new("at the dance"),
                Transform::IDENTITY,
                GlobalTransform::IDENTITY,
                Aim::default(),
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
        world.entity_mut(aim).insert((t, GlobalTransform::from(t)));
    }
    let verb = match (pick, doing) {
        (Some(Pick::Stop), Some(Doing::Pipe)) => STOP_PIPE,
        (Some(Pick::Stop), _) => STOP_CLAP,
        (Some(Pick::Start(Doing::Pipe)), _) => PIPE_PROMPT,
        _ => CLAP_PROMPT,
    };
    if let Some(mut a) = world.get_mut::<Aim>(aim) {
        a.pick = pick;
    }
    if let Some(mut i) = world.get_mut::<Interactable>(aim) {
        if i.enabled != pick.is_some() {
            i.enabled = pick.is_some();
        }
        if i.verb != verb {
            i.verb = verb.to_string();
        }
    }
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
    let prompt = world
        .query::<(&Aim, &Interactable)>()
        .iter(world)
        .next()
        .map(|(_, i)| (i.enabled, i.verb.clone()));
    let spots = world
        .query::<&UseSpot>()
        .iter(world)
        .filter(|s| matches!(&s.kind, SpotKind::Other(k) if k == DANCE))
        .count();
    format!(
        "dances {dances:?}; hero {act:?} piped {:.0} s coins {} claps {}; prompt {prompt:?}; \
         dance spots {spots}",
        merry.piped_s, merry.coins, merry.claps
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
