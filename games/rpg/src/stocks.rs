//! The stocks on the West End green, and the market cross where the crier cries the news.
//!
//! * **The place.** NPC AI's court puts a petty culprit in the town's stocks for three game
//!   hours, walked there by the watch, and the town comes to jeer and pelt them with what the
//!   market threw away; its crier cries the news at the market cross at nine, noon and five.
//!   Both want a spot of their own kind (NPC AI's `stocks` and `cross`), and the West End had
//!   neither: a culprit the reeve's noon court sentenced (Corwen, if the word about his copper
//!   sticks; whoever took Ilse's cloth) went straight back to their day, and nobody cried the
//!   news (Fenwick Marsh, the crier, is given NPC AI's crier trade in people.json, as a record
//!   with its own day gets only the groups it names). [`build`] puts the stocks
//!   up on the green (an oak bench, two posts in a sill, the hinged boards and their hasp),
//!   turned to the lane, a basket of the market's refuse beside them, and a stone cross on three
//!   steps at the green's edge by the lane, the crier's place at its foot.
//! * **What is thrown.** The crowd's pelts are NPC AI's ([`Stocks::pelts`], for a game to
//!   draw): a rotten egg, a cabbage, a turnip, a clod of mud, a fish head, each drawn on its
//!   arc, tumbling ([`draw_pelts`]). One that hits smears the boards and drops in front of
//!   them; one that misses lands on the green; the mess lies round the stocks until the culprit
//!   is let out.
//! * **The hero.** While someone sits there, the hero can join in, "Throw rotten produce" from
//!   the basket ([`pelt`]: the animation's overarm pelt, the cabbage in hand until it goes; sure
//!   from close, one in three wide from further), or with a waterskin step up and "Give {them}
//!   water" ([`give_water`]: a cup held to their mouth while they drink, as their kin do). Each
//!   hit makes them flinch; now and then they beg. Vessa Thorn hasn't the stomach for pelting a
//!   man who can't move and likes mercy; Hob Garrow thinks it the best sport in the Valley.
//!
//! The stocks and the pillory stood in every English market place (the Statute of Labourers,
//! 1351): the punishment was the shame, the crowd's eggs and refuse part of it, kin bringing
//! water; the cross was where the market's news was cried (*Kingdom Come: Deliverance* sets
//! its pillory on Rattay's square).

use std::collections::HashMap;

use engine::core::registry::call_api;
use engine::prelude::*;
use engine::world::animation::{AnimationTrigger, SkeletonPose};
use engine::world::interact::{Interact, Interactable};
use engine::world::{LineKind, MoveIntent, SpokenLine, SpotKind, StoryEvent, UseSpot};
use engine_anim::build::humanoid as clip;
use engine_movement::mover::Mover;
use engine_movement::player::PlayerControlled;
use engine_npc::stocks::{STOCKS_KIND, Stocks};
use engine_rpg::{Belongings, Party};
use serde_json::json;

use crate::builder::{Builder, boards, stone, timber};
use crate::flow::hero;
use crate::stage::{Site, prop};
use crate::village::{GREEN, LANE_YAW, lane};

/// Where the stocks stand on the green (the lane's frame: x along the lane toward the road, z
/// across it toward the green), and how far their own frame (+Z out toward the crowd) is
/// turned from the lane's, degrees: toward the lane, a little toward the well.
pub const STOCKS_AT: [f64; 2] = [4.6, 7.6];
pub const STOCKS_YAW: f32 = 200.0;
/// The cross at the green's edge by the lane (its front, +Z, toward the lane), and the crier's
/// place at its foot (its own frame).
pub const CROSS_AT: [f64; 2] = [-1.2, 3.9];
const CRIER_AT: f64 = 1.25;
pub const STOCKS_NAME: &str = "westend stocks";
pub const CROSS_NAME: &str = "westend cross";
/// NPC AI's market cross kind (`SpotKind::Other`).
const CROSS_KIND: &str = engine_npc::crier::CROSS_KIND;
/// The head through the boards: this high over the spot and this far out (m).
const HEAD_Y: f64 = engine_npc::stocks::HEAD_Y;
const HEAD_OUT: f64 = 0.26;
/// Kin stand this far in front to hold the cup up (m, NPC AI's).
const KIN_FRONT: f64 = engine_npc::stocks::KIN_M_FRONT;
/// How fast a pelt flies (m/s, NPC AI's).
const THROW_MPS: f64 = engine_npc::stocks::THROW_MPS;
const PELT_PROMPT: &str = "Throw rotten produce";
/// The hero throws from within this of the head (m), and gives water from within this of
/// the place in front.
const PELT_M: f32 = 9.0;
const WATER_M: f64 = 2.4;
/// From within this (m) every throw hits; further, one in three goes wide.
const SURE_M: f64 = 4.0;
/// What the hero takes from the basket, in turn.
const PRODUCE: [&str; 3] = ["cabbage", "rotten_egg", "turnip"];
/// The water: what holds it.
pub const WATERSKIN: &str = "waterskin";
/// The one in the stocks says their thanks this long into the cup held up (s).
const THANKS_AT: f32 = 1.6;
/// The mess lies this long after they are let out (s), at most this many pieces.
const MESS_KEEP_S: f64 = 8.0;
const MESS_MOST: usize = 40;
/// A smear on the boards lasts this long (s).
const SMEAR_S: f64 = 900.0;
/// The hero's throws are kept this long after they land (s).
const KEEP_S: f64 = 0.5;
const HIT_LINES: [&str; 3] = ["Ow! Mercy!", "Have a heart!", "Leave off, I beg you!"];
const THANKS: [&str; 2] = ["Bless you.", "Thank you... thank you."];

/// The stocks' spot, the one put up on the green.
#[derive(Component, Debug, Clone, Copy)]
pub struct StocksFrame;

/// The hero's use point at the stocks, on the head of whoever sits in them.
#[derive(Component, Debug, Clone, Copy, Default)]
struct Aim {
    culprit: Option<Culprit>,
    water: bool,
}

/// One sitting in the stocks, as the hero sees them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Culprit {
    pub who: Entity,
    /// The spot (on the ground) and the way they face.
    pub at: DVec3,
    pub facing: Vec3,
}

impl Culprit {
    /// The head through the boards.
    pub fn head(&self) -> DVec3 {
        self.at + DVec3::Y * HEAD_Y + self.facing.as_dvec3() * HEAD_OUT
    }

    /// Where kin stand to hold the cup up.
    pub fn front(&self) -> DVec3 {
        self.at + self.facing.as_dvec3() * KIN_FRONT
    }
}

/// What the hero does at the stocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Pelt,
    Water,
}

/// The hero at it (held still while the act plays).
#[derive(Resource, Debug, Clone, Copy)]
pub struct AtStocks {
    pub act: Act,
    pub culprit: Culprit,
    pub t: f32,
    done: bool,
}

/// Something in the air at the stocks: one of the crowd's pelts, or the hero's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flight {
    pub by: Entity,
    pub at: Entity,
    pub from: DVec3,
    /// Where it comes down (the head, or wide of it).
    pub to: DVec3,
    pub thrown: f64,
    pub flight: f64,
    pub item: &'static str,
    pub hit: bool,
    /// The stocks' spot and the way the one in them faces: where a hit drops.
    pub spot: DVec3,
    pub facing: Vec3,
}

impl Flight {
    /// Where it is at `t` (world clock): NPC AI's low arc.
    pub fn position(&self, t: f64) -> DVec3 {
        let s = ((t - self.thrown) / self.flight).clamp(0.0, 1.0);
        let up = 4.0 * s * (1.0 - s) * (0.25 + 0.08 * self.from.distance(self.to));
        self.from.lerp(self.to, s) + DVec3::Y * up
    }

    fn key(&self) -> (Entity, u64) {
        (self.by, self.thrown.to_bits())
    }

    fn landed(&self, now: f64) -> bool {
        now >= self.thrown + self.flight
    }
}

/// The hero's throws and gifts, sentence by sentence.
#[derive(Resource, Debug, Default)]
pub struct Shame {
    /// The hero's throws in the air (and just down), and whether their landing was told.
    flights: Vec<(Flight, bool)>,
    pub thrown: u32,
    pub hits: u32,
    /// Those the party has seen the hero pelt, and given water (this sentence).
    pelted: Vec<Entity>,
    watered: Vec<Entity>,
}

/// What is drawn: pelts in the air (by key), those already down, and the mess on the ground
/// (the piece, whose sentence it is, when it fell).
#[derive(Resource, Debug, Default)]
pub struct Mess {
    flying: HashMap<(Entity, u64), Entity>,
    down: Vec<(Entity, u64)>,
    litter: Vec<(Entity, Entity, f64)>,
}

impl Mess {
    pub fn in_the_air(&self) -> usize {
        self.flying.len()
    }

    pub fn on_the_ground(&self) -> usize {
        self.litter.len()
    }
}

fn despawn(world: &mut World, e: Entity) {
    if let Ok(ent) = world.get_entity_mut(e) {
        ent.despawn();
    }
}

fn place(world: &mut World, e: Entity, t: Transform) {
    if let Ok(mut ent) = world.get_entity_mut(e) {
        ent.insert((t, GlobalTransform::from(t)));
    }
}

fn now(world: &World) -> f64 {
    world.resource::<Time>().elapsed_secs_f64()
}

fn members(world: &World, h: Entity) -> Vec<Entity> {
    world
        .get::<Party>(h)
        .map(|p| p.members.iter().filter_map(|m| m.who).collect())
        .unwrap_or_default()
}

fn judged(world: &mut World, h: Entity, deed: &str) {
    for m in members(world, h) {
        engine_rpg::party::approve(world, h, m, deed, None);
    }
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("Someone".to_string(), |n| n.as_str().to_string())
}

/// What they are called to their face: the first name.
fn first_name(world: &World, e: Entity) -> String {
    let n = name_of(world, e);
    n.split_whitespace().next().unwrap_or("them").to_string()
}

/// The one in the stocks says something to the hero.
fn says(world: &mut World, c: Entity, h: Entity, line: &str) {
    let name = name_of(world, c);
    world.write_message(SpokenLine {
        kind: LineKind::Bark,
        to: Some(h),
        ..SpokenLine::new(c, name, line)
    });
}

/// A number in [-1, 1] from two others, the same each time.
fn jitter(a: u64, b: u64) -> f64 {
    let mut x = a.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    x ^= x >> 31;
    x = x.wrapping_mul(0x2C1B_3C6D_9D4C_5A3B);
    x ^= x >> 29;
    (x % 2001) as f64 / 1000.0 - 1.0
}

/// The stocks' own frame (+Z out toward the crowd) in the world.
fn stocks_frame(site: &Site) -> (DVec3, f32) {
    (
        site.at(lane(STOCKS_AT[0], STOCKS_AT[1])),
        LANE_YAW + STOCKS_YAW,
    )
}

/// A point of the stocks' own frame (+Z out toward the crowd, the one in them at the
/// origin), world.
pub fn point(site: &Site, x: f64, y: f64, z: f64) -> DVec3 {
    let (o, yaw) = stocks_frame(site);
    o + (Quat::from_rotation_y(yaw.to_radians()) * Vec3::new(x as f32, y as f32, z as f32))
        .as_dvec3()
}

/// A direction of the stocks' own frame, world.
#[cfg(test)]
fn dir(x: f32, z: f32) -> Vec3 {
    Quat::from_rotation_y((LANE_YAW + STOCKS_YAW).to_radians()) * Vec3::new(x, 0.0, z)
}

/// A spot facing `facing` (its −Z, as NPC AI reads spots).
fn spot_turn(facing: Vec3) -> Quat {
    Quat::from_rotation_y((-facing.x).atan2(-facing.z))
}

/// The stocks, the refuse basket and the cross on the green, with NPC AI's spots (in the
/// world's frame, after the West End).
pub fn build(world: &mut World) {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let mut queue = bevy_ecs::world::CommandQueue::default();
    {
        let mut commands = Commands::new(&mut queue, world);
        let (o, yaw) = stocks_frame(&site);
        let mut b = Builder {
            c: &mut commands,
            o,
            yaw,
        };
        stocks(&mut b);
        let at = site.at(lane(CROSS_AT[0], CROSS_AT[1]));
        let mut b = Builder {
            c: &mut commands,
            o: at,
            yaw: LANE_YAW + 180.0,
        };
        cross(&mut b);
    }
    queue.apply(world);
}

/// The stocks in their own frame (+Z out toward the crowd, the one in them at the origin, as
/// NPC AI's town lays them out: the bench behind, the boards their head and hands go through
/// in front), the basket beside, the spot.
fn stocks(b: &mut Builder) {
    let iron = || {
        StandardMaterial::hex(0x2b2b2e)
            .with_roughness(0.45)
            .with_metallic(0.8)
    };
    // The bench behind, on its legs (not solid: they sit on it).
    b.deco(
        "westend stocks bench",
        [-0.55, 0.425, -0.44],
        [0.55, 0.495, -0.12],
        boards(),
    );
    for x in [-0.45, 0.45] {
        b.deco(
            "westend stocks bench leg",
            [x - 0.04, 0.0, -0.41],
            [x + 0.04, 0.425, -0.15],
            timber(),
        );
    }
    // The sill, the two posts (solid) and their caps, the boards, the hasp.
    b.deco(
        "westend stocks sill",
        [-0.85, 0.0, 0.11],
        [0.85, 0.1, 0.33],
        timber(),
    );
    for x in [-0.72, 0.72] {
        b.bx(
            "westend stocks post",
            [x - 0.065, 0.0, 0.155],
            [x + 0.065, 1.33, 0.285],
            timber(),
        );
        b.deco(
            "westend stocks post cap",
            [x - 0.085, 1.33, 0.135],
            [x + 0.085, 1.39, 0.305],
            timber(),
        );
    }
    b.deco(
        "westend stocks lower board",
        [-0.66, 0.815, 0.175],
        [0.66, 0.985, 0.265],
        boards(),
    );
    b.deco(
        "westend stocks upper board",
        [-0.66, 0.995, 0.175],
        [0.66, 1.165, 0.265],
        boards(),
    );
    b.deco(
        "westend stocks hasp",
        [0.555, 0.88, 0.265],
        [0.605, 1.1, 0.285],
        iron(),
    );
    // The market's refuse in a wicker basket beside them, a cabbage and turnips on top.
    let wicker = StandardMaterial::hex(0x8a6a3c).with_roughness(0.95);
    prop(
        b.c,
        "westend stocks basket",
        Transform::from_translation(b.p(-1.2, 0.2, 0.05)),
        Shape::Cylinder {
            radius: 0.27,
            height: 0.4,
            segments: 16,
        },
        wicker,
    );
    for (k, (x, z, r, hex)) in [
        (-1.25, 0.0, 0.085f32, 0x5f7a32u32),
        (-1.1, 0.12, 0.05, 0xc9a9c4),
        (-1.3, 0.14, 0.045, 0xd8cdb0),
        (-1.12, -0.08, 0.05, 0x4b3a28),
    ]
    .into_iter()
    .enumerate()
    {
        prop(
            b.c,
            &format!("westend stocks refuse {}", k + 1),
            Transform::from_translation(b.p(x, 0.4 + f64::from(r) * 0.6, z)),
            Shape::Sphere {
                radius: r,
                segments: 10,
            },
            StandardMaterial::hex(hex).with_roughness(0.9),
        );
    }
    let facing = b.dir(Vec3::Z);
    b.c.spawn((
        Name::new(format!("{STOCKS_NAME} spot")),
        Transform::from_translation(b.p(0.0, 0.0, 0.0)).with_rotation(spot_turn(facing)),
        UseSpot {
            kind: SpotKind::Other(STOCKS_KIND.into()),
            owner: String::new(),
            hours: [0.0, 0.0],
            action: clip::STOCKS.into(),
            room: GREEN.into(),
        },
        StocksFrame,
    ));
}

/// A market cross in its own frame (+Z, its front, toward the lane): three square steps, a
/// socket stone, the shaft and its head; the crier's spot at its foot, facing out.
fn cross(b: &mut Builder) {
    for (k, half) in [0.95, 0.7, 0.47].into_iter().enumerate() {
        let y = 0.22 * k as f64;
        b.bx(
            &format!("{CROSS_NAME} step"),
            [-half, y, -half],
            [half, y + 0.22, half],
            stone(),
        );
    }
    b.bx(
        &format!("{CROSS_NAME} socket"),
        [-0.27, 0.66, -0.27],
        [0.27, 1.0, 0.27],
        stone(),
    );
    b.deco(
        &format!("{CROSS_NAME} shaft"),
        [-0.12, 1.0, -0.12],
        [0.12, 3.05, 0.12],
        stone(),
    );
    b.deco(
        &format!("{CROSS_NAME} arms"),
        [-0.38, 2.5, -0.09],
        [0.38, 2.68, 0.09],
        stone(),
    );
    b.deco(
        &format!("{CROSS_NAME} cap"),
        [-0.15, 3.05, -0.15],
        [0.15, 3.13, 0.15],
        stone(),
    );
    let facing = b.dir(Vec3::Z);
    b.c.spawn((
        Name::new(format!("{CROSS_NAME} spot")),
        Transform::from_translation(b.p(0.0, 0.0, CRIER_AT)).with_rotation(spot_turn(facing)),
        UseSpot {
            kind: SpotKind::Other(CROSS_KIND.into()),
            owner: String::new(),
            hours: [0.0, 0.0],
            action: String::new(),
            room: GREEN.into(),
        },
    ));
}

/// Those sitting in the stocks now (locked in).
pub fn culprits(world: &World) -> Vec<Culprit> {
    world
        .get_resource::<Stocks>()
        .map(|s| {
            s.sentences()
                .iter()
                .filter(|s| s.held())
                .map(|s| Culprit {
                    who: s.who,
                    at: s.at,
                    facing: s.facing,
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
        || crate::street::at_it(world)
        || crate::dancing::at_it(world)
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

/// Whether the hero is pelting or holding a cup up at the stocks.
pub fn at_it(world: &World) -> bool {
    world.contains_resource::<AtStocks>()
}

fn has_water(world: &World, h: Entity) -> bool {
    world
        .get::<Belongings>(h)
        .is_some_and(|b| b.count(WATERSKIN) > 0)
}

fn watered(world: &World, who: Entity) -> bool {
    world
        .get_resource::<Shame>()
        .is_some_and(|s| s.watered.contains(&who))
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

/// The hero takes something rotten from the basket and throws it at `c`: turned to them and
/// held through the throw, it leaves the hand at the animation's release. False if busy, at
/// it already, or too far.
pub fn pelt(world: &mut World, h: Entity, c: Culprit) -> bool {
    if at_it(world) || busy(world, h) {
        return false;
    }
    let Some(me) = world.get::<Transform>(h).map(|t| t.translation) else {
        return false;
    };
    if me.distance(c.head()) > f64::from(PELT_M) + 1.0 {
        return false;
    }
    hold_still(world, h);
    crate::flow::face(world, h, (c.head() - me).as_vec3());
    world.write_message(AnimationTrigger {
        entity: h,
        name: "pelt".into(),
    });
    world.insert_resource(AtStocks {
        act: Act::Pelt,
        culprit: c,
        t: 0.0,
        done: false,
    });
    true
}

/// The hero steps up in front of `c` and holds a cup of water from the waterskin to their
/// mouth while they drink. False if busy, at it, without water, too far, or given already.
pub fn give_water(world: &mut World, h: Entity, c: Culprit) -> bool {
    if at_it(world) || busy(world, h) || !has_water(world, h) || watered(world, c.who) {
        return false;
    }
    let Some(me) = world.get::<Transform>(h).map(|t| t.translation) else {
        return false;
    };
    let front = c.front();
    if DVec2::new(me.x - front.x, me.z - front.z).length() > WATER_M + 0.6 {
        return false;
    }
    hold_still(world, h);
    crate::flow::place_hero(world, h, front, -c.facing);
    crate::flow::face(world, h, -c.facing);
    world.write_message(AnimationTrigger {
        entity: h,
        name: "give_water".into(),
    });
    world.write_message(AnimationTrigger {
        entity: c.who,
        name: "drink".into(),
    });
    world.write_message(StoryEvent {
        kind: "water".into(),
        actor: Some(h),
        target: Some(c.who),
        item: "water".into(),
        place: String::new(),
        amount: 0.0,
    });
    world
        .get_resource_or_insert_with(Shame::default)
        .watered
        .push(c.who);
    judged(world, h, "mercy");
    world.insert_resource(AtStocks {
        act: Act::Water,
        culprit: c,
        t: 0.0,
        done: false,
    });
    true
}

/// The hero's right fist (world), else about where it is.
fn right_fist(world: &World, h: Entity) -> Option<DVec3> {
    let g = world.get::<GlobalTransform>(h)?;
    let fallback = {
        let f = (g.rotation() * Vec3::NEG_Z)
            .with_y(0.0)
            .normalize_or(Vec3::NEG_Z);
        let right = f.cross(Vec3::Y);
        g.translation() + (Vec3::Y * 0.7 + right * 0.22 + f * 0.15).as_dvec3()
    };
    let fist = world.get::<SkeletonPose>(h).and_then(|pose| {
        let (p, r) = pose.bone_world(g, pose.index_of("hand_r")?)?;
        Some(p + (r * Vec3::new(0.0, -0.085, 0.0)).as_dvec3())
    });
    Some(fist.unwrap_or(fallback))
}

/// The hero lets go of the throw: off on its arc at the head, or wide of it.
fn release(world: &mut World, h: Entity, c: Culprit) {
    let Some(from) = right_fist(world, h) else {
        return;
    };
    let t = now(world);
    let mut shame = world.get_resource_or_insert_with(Shame::default);
    let n = shame.thrown;
    shame.thrown += 1;
    let head = c.head();
    let far = DVec2::new(from.x - head.x, from.z - head.z).length() > SURE_M;
    let hit = !far || n % 3 != 2;
    let to = if hit {
        head
    } else {
        let side = c.facing.cross(Vec3::Y).as_dvec3();
        let way = if n.is_multiple_of(2) { 1.0 } else { -1.0 };
        head + side * way * 0.7 - c.facing.as_dvec3() * 0.6 - DVec3::Y * 0.5
    };
    let f = Flight {
        by: h,
        at: c.who,
        from,
        to,
        thrown: t,
        flight: from.distance(to) / THROW_MPS + 0.15,
        item: PRODUCE[n as usize % PRODUCE.len()],
        hit,
        spot: c.at,
        facing: c.facing,
    };
    shame.flights.push((f, false));
}

/// The hero's act at the stocks: the throw let go at its release, the thanks said, the keys
/// given back at the end (`Update`).
fn acting(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let Some(mut a) = world.get_resource::<AtStocks>().copied() else {
        return;
    };
    let Some(h) = hero(world) else {
        world.remove_resource::<AtStocks>();
        return;
    };
    a.t += dt;
    let (at, end) = match a.act {
        Act::Pelt => (clip::PELT_RELEASE, clip::PELT_SECS),
        Act::Water => (THANKS_AT, clip::GIVE_SECS),
    };
    if !a.done && a.t >= at {
        a.done = true;
        match a.act {
            Act::Pelt => release(world, h, a.culprit),
            Act::Water => {
                let k = world.resource::<Shame>().watered.len() % THANKS.len();
                says(world, a.culprit.who, h, THANKS[k]);
            }
        }
    }
    if a.t >= end {
        world.remove_resource::<AtStocks>();
        let_go(world, h);
        return;
    }
    world.insert_resource(a);
}

/// The hero's throws coming down: a hit makes them flinch and now and then beg; the party
/// sees it once a sentence (`Update`).
fn hero_landings(world: &mut World) {
    let t = now(world);
    let Some(h) = hero(world) else { return };
    let due: Vec<Flight> = {
        let Some(mut s) = world.get_resource_mut::<Shame>() else {
            return;
        };
        let mut due = Vec::new();
        for (f, told) in &mut s.flights {
            if !*told && f.landed(t) {
                *told = true;
                due.push(*f);
            }
        }
        s.flights.retain(|(f, _)| t < f.thrown + f.flight + KEEP_S);
        due
    };
    for f in due {
        world.write_message(StoryEvent {
            kind: "pelt".into(),
            actor: Some(h),
            target: Some(f.at),
            item: f.item.into(),
            place: String::new(),
            amount: if f.hit { 1.0 } else { 0.0 },
        });
        if f.hit {
            world.write_message(AnimationTrigger {
                entity: f.at,
                name: "flinch".into(),
            });
            let hits = {
                let mut s = world.resource_mut::<Shame>();
                s.hits += 1;
                s.hits
            };
            if hits % 2 == 1 {
                let k = (hits as usize / 2) % HIT_LINES.len();
                says(world, f.at, h, HIT_LINES[k]);
            }
        }
        let first = !world.resource::<Shame>().pelted.contains(&f.at);
        if first {
            world.resource_mut::<Shame>().pelted.push(f.at);
            judged(world, h, "pelting");
        }
    }
    // Let out: a new sentence is new to the party, and can be watered again.
    let held: Vec<Entity> = culprits(world).iter().map(|c| c.who).collect();
    if let Some(mut s) = world.get_resource_mut::<Shame>() {
        s.pelted.retain(|e| held.contains(e));
        s.watered.retain(|e| held.contains(e));
    }
}

/// The use point on the head of whoever sits in the stocks nearest the hero: "Give {them}
/// water" close in front with a waterskin (once a sentence), else "Throw rotten produce"
/// (`Update`).
fn prompts(world: &mut World) {
    let h = hero(world);
    let me = h.and_then(|h| world.get::<Transform>(h).map(|t| t.translation));
    let free = h.is_some_and(|h| !busy(world, h)) && !at_it(world);
    let pick = match me {
        Some(me) if free => culprits(world)
            .into_iter()
            .filter(|c| me.distance(c.head()) < f64::from(PELT_M) + 1.0)
            .min_by(|a, b| me.distance(a.head()).total_cmp(&me.distance(b.head()))),
        _ => None,
    };
    let aim = world
        .query_filtered::<Entity, With<Aim>>()
        .iter(world)
        .next();
    let aim = match (aim, pick) {
        (Some(a), _) => a,
        (None, Some(_)) => world
            .spawn((
                Name::new("the one in the stocks"),
                Transform::IDENTITY,
                GlobalTransform::IDENTITY,
                Aim::default(),
                Interactable {
                    enabled: false,
                    ..Interactable::new(PELT_PROMPT).reach(PELT_M)
                },
            ))
            .id(),
        (None, None) => return,
    };
    let water = match (pick, me, h) {
        (Some(c), Some(me), Some(h)) => {
            let f = c.front();
            DVec2::new(me.x - f.x, me.z - f.z).length() < WATER_M
                && has_water(world, h)
                && !watered(world, c.who)
        }
        _ => false,
    };
    let verb = match pick {
        Some(c) if water => format!("Give {} water", first_name(world, c.who)),
        _ => PELT_PROMPT.to_string(),
    };
    if let Some(c) = pick {
        place(world, aim, Transform::from_translation(c.head()));
    }
    if let Some(mut a) = world.get_mut::<Aim>(aim) {
        a.culprit = pick;
        a.water = water;
    }
    if let Some(mut i) = world.get_mut::<Interactable>(aim) {
        if i.enabled != pick.is_some() {
            i.enabled = pick.is_some();
        }
        if i.verb != verb {
            i.verb = verb;
        }
    }
}

/// The use key on the one in the stocks (`Update`).
fn use_stocks(mut commands: Commands, mut used: MessageReader<Interact>, aims: Query<&Aim>) {
    for u in used.read() {
        let Ok(a) = aims.get(u.target) else { continue };
        let Some(c) = a.culprit else { continue };
        let (actor, water) = (u.actor, a.water);
        commands.queue(move |world: &mut World| {
            if hero(world) != Some(actor) {
                return;
            }
            if water {
                give_water(world, actor, c);
            } else {
                pelt(world, actor, c);
            }
        });
    }
}

/// How a thing thrown looks in the air: its shape, its scale, its colour.
fn look(item: &str) -> (Shape, Vec3, StandardMaterial) {
    let ball = |radius: f32| Shape::Sphere {
        radius,
        segments: 10,
    };
    let (shape, scale, hex, rough) = match item {
        "rotten_egg" => (ball(0.03), Vec3::new(0.8, 1.0, 0.8), 0xd8cdb0, 0.5),
        "cabbage" => (ball(0.075), Vec3::ONE, 0x5f7a32, 0.85),
        "turnip" => (ball(0.045), Vec3::new(1.0, 0.9, 1.0), 0xc9a9c4, 0.7),
        "mud" => (ball(0.05), Vec3::new(1.1, 0.75, 1.0), 0x4b3a28, 1.0),
        "fish_head" => (ball(0.04), Vec3::new(1.5, 0.8, 0.7), 0x9aa4a6, 0.35),
        _ => (ball(0.045), Vec3::ONE, 0x6b7a3a, 0.9),
    };
    (
        shape,
        scale,
        StandardMaterial::hex(hex).with_roughness(rough),
    )
}

/// How it lies once down: an egg or mud splattered flat, a cabbage burst, the rest as they
/// are. (Its shape, scale and colour, and how high its middle sits.)
fn fallen(item: &str) -> (Shape, Vec3, StandardMaterial, f64) {
    let disc = |radius: f32| Shape::Cylinder {
        radius,
        height: 0.012,
        segments: 12,
    };
    match item {
        "rotten_egg" => (
            disc(0.07),
            Vec3::new(1.0, 1.0, 0.7),
            StandardMaterial::hex(0xd9b84a).with_roughness(0.25),
            0.006,
        ),
        "mud" => (
            disc(0.1),
            Vec3::new(1.0, 1.0, 0.8),
            StandardMaterial::hex(0x3e2f20).with_roughness(1.0),
            0.006,
        ),
        "cabbage" => (
            Shape::Sphere {
                radius: 0.075,
                segments: 10,
            },
            Vec3::new(1.15, 0.6, 1.05),
            StandardMaterial::hex(0x6a8538).with_roughness(0.85),
            0.045,
        ),
        other => {
            let (shape, scale, m) = look(other);
            (shape, scale, m, 0.04)
        }
    }
}

/// A smear on what it hit (the boards, or the green): NPC AI's rot mark.
fn smear(world: &mut World, at: DVec3, normal: Vec3, radius: f32) {
    if world.contains_resource::<engine::core::registry::ApiRegistry>() {
        let _ = call_api(
            world,
            "vfx.mark",
            json!({"kind": "rot", "position": [at.x, at.y, at.z],
                   "normal": [normal.x, normal.y, normal.z], "radius": radius,
                   "life": SMEAR_S}),
        );
    }
}

/// `f` comes down: a hit smears the boards and drops in front of them, a miss lands on the
/// green; either lies there (the mess).
fn land(world: &mut World, f: &Flight, t: f64) {
    let (k0, k1) = (f.by.to_bits(), f.thrown.to_bits());
    let side = f.facing.cross(Vec3::Y).as_dvec3();
    let out = f.facing.as_dvec3();
    let ground = f.spot.y;
    let at = if f.hit {
        smear(world, f.to + out * 0.05, f.facing, 0.1);
        let p = f.spot + out * (0.55 + 0.25 * jitter(k0, k1)) + side * (0.35 * jitter(k1, k0));
        DVec3::new(p.x, ground, p.z)
    } else {
        let p = f.to + side * (0.15 * jitter(k0, k1)) + out * (0.15 * jitter(k1, k0));
        smear(world, DVec3::new(p.x, ground, p.z), Vec3::Y, 0.14);
        DVec3::new(p.x, ground, p.z)
    };
    let (shape, scale, m, rise) = fallen(f.item);
    let yaw = Quat::from_rotation_y((jitter(k1, 7) * std::f64::consts::PI) as f32);
    let piece = world
        .spawn((
            Name::new(format!("{} on the green", f.item.replace('_', " "))),
            Transform {
                translation: at + DVec3::Y * rise,
                rotation: yaw,
                scale,
            },
            GlobalTransform::IDENTITY,
            MeshRenderer::new(shape, m),
        ))
        .id();
    world.resource_mut::<Mess>().litter.push((piece, f.at, t));
}

/// The pelts in the air and down: the crowd's (NPC AI's) and the hero's, each drawn on its
/// arc tumbling, landed once, the mess cleared a while after the one in the stocks is let out
/// (`Update`).
fn draw_pelts(world: &mut World) {
    let t = now(world);
    let mut flights: Vec<Flight> = Vec::new();
    let mut held: Vec<Entity> = Vec::new();
    if let Some(st) = world.get_resource::<Stocks>() {
        held.extend(st.sentences().iter().filter(|s| s.held()).map(|s| s.who));
        for p in st.pelts() {
            let s = st.sentence_of(p.at);
            flights.push(Flight {
                by: p.by,
                at: p.at,
                from: p.from,
                to: p.to,
                thrown: p.thrown,
                flight: p.flight,
                item: p.item,
                hit: p.hit,
                spot: s.map_or(p.to - DVec3::Y * HEAD_Y, |s| s.at),
                facing: s.map_or(Vec3::Z, |s| s.facing),
            });
        }
    }
    if let Some(s) = world.get_resource::<Shame>() {
        flights.extend(s.flights.iter().map(|(f, _)| *f));
    }
    show_flights(world, &flights, &held, t);
}

/// Draws `flights` at `t`: those in the air on their arcs, those just down landed (once);
/// the mess of anyone not in `held` cleared [`MESS_KEEP_S`] after it fell.
pub fn show_flights(world: &mut World, flights: &[Flight], held: &[Entity], t: f64) {
    world.init_resource::<Mess>();
    for f in flights {
        let k = f.key();
        if world.resource::<Mess>().down.contains(&k) {
            continue;
        }
        let flyer = world.resource::<Mess>().flying.get(&k).copied();
        if f.landed(t) {
            if let Some(e) = flyer {
                despawn(world, e);
            }
            {
                let mut m = world.resource_mut::<Mess>();
                m.flying.remove(&k);
                m.down.push(k);
            }
            land(world, f, t);
            continue;
        }
        let (shape, scale, mat) = look(f.item);
        let e = match flyer {
            Some(e) => e,
            None => {
                let e = world
                    .spawn((
                        Name::new(format!("{} in the air", f.item.replace('_', " "))),
                        Transform::from_translation(f.from),
                        GlobalTransform::IDENTITY,
                        MeshRenderer::new(shape, mat).without_shadows(),
                    ))
                    .id();
                world.resource_mut::<Mess>().flying.insert(k, e);
                e
            }
        };
        let axis = Vec3::new(jitter(k.0.to_bits(), 1) as f32, 0.4, jitter(k.1, 2) as f32)
            .normalize_or(Vec3::X);
        let spin = ((t - f.thrown) * 11.0) as f32;
        place(
            world,
            e,
            Transform {
                translation: f.position(t),
                rotation: Quat::from_axis_angle(axis, spin),
                scale,
            },
        );
    }
    // Gone from the lists (NPC AI let them go): no longer drawn, no longer remembered.
    let keys: Vec<(Entity, u64)> = flights.iter().map(Flight::key).collect();
    let stale: Vec<Entity> = {
        let mut m = world.resource_mut::<Mess>();
        let stale = m
            .flying
            .iter()
            .filter(|(k, _)| !keys.contains(k))
            .map(|(_, e)| *e)
            .collect();
        m.flying.retain(|k, _| keys.contains(k));
        m.down.retain(|k| keys.contains(k));
        stale
    };
    for e in stale {
        despawn(world, e);
    }
    // The mess of one let out, a while after; and never more than so much.
    let gone: Vec<Entity> = {
        let mut m = world.resource_mut::<Mess>();
        let mut gone = Vec::new();
        m.litter.retain(|(e, of, since)| {
            let keep = held.contains(of) || t - since < MESS_KEEP_S;
            if !keep {
                gone.push(*e);
            }
            keep
        });
        while m.litter.len() > MESS_MOST {
            gone.push(m.litter.remove(0).0);
        }
        gone
    };
    for e in gone {
        despawn(world, e);
    }
}

/// What goes on at the stocks and the cross, for the tour's log.
pub fn summary(world: &mut World) -> String {
    let sentences: Vec<String> = world
        .get_resource::<Stocks>()
        .map(|s| {
            s.sentences()
                .iter()
                .map(|x| {
                    format!(
                        "{} ({}) held {} waiting {} throws {} hits {}",
                        x.id,
                        x.crime,
                        x.held(),
                        x.waiting(),
                        x.throws,
                        x.hits
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let crowd: Vec<usize> = world
        .get_resource::<Stocks>()
        .map(|s| s.sentences().iter().map(|x| s.crowd(x.who)).collect())
        .unwrap_or_default();
    let pelts = world.get_resource::<Stocks>().map(|s| s.pelts().len());
    let crier = world
        .get_resource::<engine_npc::crier::Criers>()
        .and_then(|c| c.crying().cloned())
        .map(|c| {
            (
                name_of(world, c.crier),
                format!("{:?}", c.stage),
                c.crowd.len(),
                c.items.len(),
            )
        });
    let (air, ground) = world
        .get_resource::<Mess>()
        .map_or((0, 0), |m| (m.in_the_air(), m.on_the_ground()));
    let hero_side = world
        .get_resource::<Shame>()
        .map(|s| (s.thrown, s.hits, s.watered.len()));
    let act = world.get_resource::<AtStocks>().map(|a| (a.act, a.t));
    let prompt = world
        .query::<(&Aim, &Interactable)>()
        .iter(world)
        .next()
        .map(|(a, i)| (i.enabled, i.verb.clone(), a.water));
    let spots = world
        .query::<&UseSpot>()
        .iter(world)
        .filter(|s| matches!(&s.kind, SpotKind::Other(k) if k == STOCKS_KIND || k == CROSS_KIND))
        .count();
    format!(
        "sentences {sentences:?} crowd {crowd:?}; pelts (npc) {pelts:?}; drawn in the air \
         {air}, on the ground {ground}; hero (thrown, hits, watered) {hero_side:?}; act \
         {act:?}; prompt {prompt:?}; crier {crier:?}; spots {spots}"
    )
}

/// The stocks' systems.
pub fn register(app: &mut App) {
    app.init_resource::<Shame>().init_resource::<Mess>();
    app.add_systems(
        Update,
        (prompts, use_stocks, acting, hero_landings, draw_pelts).chain(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::message::{MessageCursor, Messages};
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
        app.add_message::<AnimationTrigger>()
            .add_message::<SpokenLine>()
            .add_message::<StoryEvent>();
        register(&mut app);
        app
    }

    fn run(app: &mut App, secs: f32, cursor: &mut MessageCursor<AnimationTrigger>) -> Vec<String> {
        let mut out = Vec::new();
        for _ in 0..(secs * 20.0).round() as usize {
            app.update();
            let m = app.world.resource::<Messages<AnimationTrigger>>();
            out.extend(cursor.read(m).map(|t| t.name.clone()));
        }
        out
    }

    /// The green gets its stocks, turned to the lane, and its cross, each with NPC AI's spot.
    #[test]
    fn the_green_gets_its_stocks_and_cross() {
        let mut app = app();
        app.world.insert_resource(Site::default());
        build(&mut app.world);
        app.update();
        let w = &mut app.world;
        let site = Site::default();
        let mut q = w.query::<(&UseSpot, &Transform)>();
        let spots: Vec<(UseSpot, Transform)> = q.iter(w).map(|(s, t)| (s.clone(), *t)).collect();
        let stocks = spots
            .iter()
            .find(|(s, _)| s.kind == SpotKind::Other(STOCKS_KIND.into()))
            .expect("the stocks' spot");
        assert_eq!(stocks.0.action, clip::STOCKS);
        assert!((stocks.1.translation - point(&site, 0.0, 0.0, 0.0)).length() < 1e-6);
        // It faces out toward the crowd (a spot's −Z), toward the lane.
        let facing = stocks.1.rotation * Vec3::NEG_Z;
        assert!(facing.dot(dir(0.0, 1.0)) > 0.999, "{facing}");
        let to_lane = (site.at(lane(STOCKS_AT[0], 0.0)) - stocks.1.translation).as_vec3();
        assert!(facing.dot(to_lane.normalize()) > 0.9, "toward the lane");
        let cross = spots
            .iter()
            .find(|(s, _)| s.kind == SpotKind::Other(CROSS_KIND.into()))
            .expect("the cross's spot");
        let at = site.at(lane(CROSS_AT[0], CROSS_AT[1] - CRIER_AT));
        assert!((cross.1.translation - at).length() < 1e-4, "at its foot");
        assert_eq!(w.query::<&StocksFrame>().iter(w).count(), 1);
    }

    /// A cabbage thrown from close hits: in the air on its arc, then down in front of the
    /// boards, the one in them flinching; the party's deed told once; the mess cleared a while
    /// after they are let out. With a waterskin the hero holds a cup up to them, once.
    #[test]
    fn pelted_from_close_and_given_water() {
        let mut app = app();
        let site = Site::default();
        let c = app
            .world
            .spawn((
                Name::new("Edric Holm"),
                Transform::from_translation(point(&site, 0.0, 0.0, 0.0)),
            ))
            .id();
        let culprit = Culprit {
            who: c,
            at: point(&site, 0.0, 0.0, 0.0),
            facing: dir(0.0, 1.0),
        };
        let feet = point(&site, -0.4, 0.0, 2.6);
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                crate::Hero,
                PlayerControlled::default(),
                Mover::default(),
                Transform::from_translation(feet + DVec3::Y * 0.95),
                GlobalTransform::from(Transform::from_translation(feet + DVec3::Y * 0.95)),
            ))
            .id();
        let mut cursor = MessageCursor::<AnimationTrigger>::default();
        app.update();
        assert!(pelt(&mut app.world, h, culprit));
        assert!(!pelt(&mut app.world, h, culprit), "once at a time");
        assert!(app.world.get::<PlayerControlled>(h).is_none(), "held");
        let fired = run(&mut app, clip::PELT_RELEASE + 0.1, &mut cursor);
        assert!(fired.iter().any(|n| n == "pelt"), "{fired:?}");
        assert_eq!(app.world.resource::<Shame>().thrown, 1);
        assert_eq!(app.world.resource::<Mess>().in_the_air(), 1, "in the air");
        let fired = run(&mut app, 0.6, &mut cursor);
        assert!(fired.iter().any(|n| n == "flinch"), "a hit: {fired:?}");
        assert_eq!(app.world.resource::<Shame>().hits, 1);
        assert_eq!(app.world.resource::<Mess>().in_the_air(), 0);
        assert_eq!(app.world.resource::<Mess>().on_the_ground(), 1, "down");
        let mut q = app.world.query::<(&Name, &Transform)>();
        let lies = q
            .iter(&app.world)
            .find(|(n, _)| n.as_str() == "cabbage on the green")
            .map(|(_, t)| t.translation)
            .expect("the cabbage on the ground");
        let out = (lies - culprit.at).dot(culprit.facing.as_dvec3());
        assert!((0.25..0.85).contains(&out), "in front of the boards: {out}");
        run(&mut app, clip::PELT_SECS, &mut cursor);
        assert!(!at_it(&app.world));
        assert!(
            app.world.get::<PlayerControlled>(h).is_some(),
            "the keys back"
        );
        // Nobody is held (no court here): the mess goes a while after.
        run(&mut app, MESS_KEEP_S as f32 + 0.2, &mut cursor);
        assert_eq!(app.world.resource::<Mess>().on_the_ground(), 0);
        // Water: none without a waterskin; with one, a cup held up and drunk, once.
        assert!(!give_water(&mut app.world, h, culprit), "no waterskin");
        let mut b = Belongings::default();
        b.stacks.push(engine_rpg::Stack::new(WATERSKIN, 1));
        app.world.entity_mut(h).insert(b);
        assert!(give_water(&mut app.world, h, culprit));
        assert!(!give_water(&mut app.world, h, culprit), "at it");
        let me = app.world.get::<Transform>(h).unwrap().translation;
        let front = culprit.front() + DVec3::Y * 0.95;
        assert!((me - front).length() < 1e-4, "stood in front: {me}");
        let fired = run(&mut app, clip::GIVE_SECS + 0.1, &mut cursor);
        assert!(fired.iter().any(|n| n == "give_water"), "{fired:?}");
        assert!(fired.iter().any(|n| n == "drink"), "{fired:?}");
        assert!(app.world.get::<PlayerControlled>(h).is_some());
    }
}
