//! Splitting firewood: at a chopping block by a woodpile (Halfbell's stands against the north
//! wall of its yard, behind the farrier's corner) the hero takes the axe out of the block,
//! stands a log on it and splits it, a stroke at a time, the halves jumping off either side and
//! lying where they fall; a knotty one takes two. Then the axe goes back in the block, the
//! split wood is gathered up into the arms and carried to the pile and stacked on it, and the
//! house pays for it.
//!
//! * **The block and the pile.** [`block`] and [`woodpile`] put them down (halfbell.rs): the
//!   block a round of an old trunk with the axe sunk in its top (drawn here, and gone while the
//!   axe is in the hero's hands), the pile split wood stacked against the wall with its ends
//!   out, drawn here as two meshes, the bark and the bare wood.
//! * **Splitting.** "Split firewood" at the block ([`start`]): the hero is stood
//!   [`clip::BLOCK_AHEAD`] back from it, facing it, and held there (its keys and its capsule
//!   taken, as on a seat), and takes the axe in both hands (`axe`: the animation's
//!   `holding_axe`, the axe in the fists by held.rs). A stroke every [`STROKE_S`] (`chop`): as
//!   the axe goes up a log is stood on the block, and as it bites ([`clip::CHOP_HIT`]) the log
//!   splits, its halves jumping off either side ([`TUMBLE_S`]) to lie split face up beside the
//!   block, where the animation's gathering reaches for them ([`clip::GATHER_FROM`]). Every
//!   [`KNOTTY_EVERY`]th log is knotty: the first stroke only bites (a companion near says so),
//!   the second splits it. Each log trains athletics a little.
//! * **Enough.** After [`LOGS_A_GO`] logs, or "Stop splitting" (the use key, or the move keys):
//!   the axe back in the block, then the hero crouches and gathers the split wood up
//!   (`gather_logs`); at [`clip::GATHERED`] it is in the arms (drawn across the forearms) and
//!   carried (`carry_logs`, worn over the walk), and the keys are given back.
//! * **Stacking.** "Stack the firewood" at the pile ([`stack`]): the armful laid on top (the
//!   pile a little higher) and the house pays [`CHITS_A_LOG`] a log; the party likes an honest
//!   job of work. Drawing a weapon, sitting down or going off with it, the split wood goes in
//!   the pack instead, as firewood.
//!
//! The camps and farms of *Red Dead Redemption 2* and *Kingdom Come: Deliverance* are always
//! splitting wood; so were the men and boys of an early modern household, at the block by the
//! pile (NPC AI's chores have the village at it).

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine::core::registry::call_api;
use engine::core::schedule::UpdateSet;
use engine::prelude::*;
use engine::render::{MaterialPreset, Vertex};
use engine::world::animation::{AnimationParams, AnimationTrigger, SkeletonPose};
use engine::world::interact::{Interact, Interactable};
use engine::world::physics::{CharacterController, Collider, RigidBody};
use engine::world::{MoveIntent, SpokenLine, WorldShiftSet};
use engine_anim::build::humanoid as clip;
use engine_movement::mover::Mover;
use engine_movement::player::PlayerControlled;
use engine_rpg::Party;
use engine_ui::toast::{self, ToastKind};
use serde_json::json;

use crate::builder::Builder;
use crate::flow::hero;
use crate::stage::mat;

/// Seconds from one stroke's start to the next.
pub const STROKE_S: f32 = 2.0;
/// Taking the axe out of the block before the first stroke, and laying it back after (s).
pub const TAKE_S: f32 = 0.7;
pub const LAY_S: f32 = 0.45;
/// The first stroke this long after the axe is in the hands (s).
const FIRST_S: f32 = 0.3;
/// How long the halves take to fall (s), and how high they jump (m).
pub const TUMBLE_S: f32 = 0.42;
const HOP_M: f32 = 0.14;
/// When the log is stood on the block, s into a stroke (the axe up off it), and how long it
/// takes to settle on it.
const LOG_SET_AT: f32 = 0.15;
const LOG_DROP_S: f32 = 0.12;
const LOG_DROP_M: f32 = 0.12;
/// Every this many logs one is knotty: it takes two strokes.
pub const KNOTTY_EVERY: u32 = 3;
/// Logs split at a go.
pub const LOGS_A_GO: u32 = 6;
/// What the house pays a log split and stacked.
pub const CHITS_A_LOG: u32 = 2;
/// The move keys stop splitting only after this long at the block (not the keys still down
/// from walking up to it).
const SETTLE_S: f32 = 0.6;
/// The block: its radius and height (m).
pub const BLOCK_R: f32 = 0.25;
pub const BLOCK_H: f32 = clip::BLOCK_TOP;
/// A log for splitting: its radius and length (m).
const LOG_R: f32 = 0.11;
const LOG_LEN: f32 = 0.36;
/// Carried further than this from the block (m), the split wood goes in the pack.
const CARRY_FAR_M: f64 = 40.0;
/// How near one of the party is to have a word about it (m).
const WORD_M: f64 = 8.0;
/// The most split logs drawn on top of a pile.
const ON_TOP_MAX: u32 = 24;
/// Sides round a log.
const SEGS: u32 = 10;
/// From a hand bone to where its fist closes (the animation module's grip).
const FIST: Vec3 = Vec3::new(0.0, -0.085, 0.0);
/// The split logs in the arms: (across from the fists' middle, up, back from them, radius,
/// length), m, the animation module's armful.
const ARMFUL: [[f32; 5]; 5] = [
    [0.0, 0.05, 0.04, 0.05, 0.42],
    [0.01, 0.05, 0.13, 0.055, 0.4],
    [-0.02, 0.06, -0.05, 0.045, 0.44],
    [0.02, 0.14, 0.0, 0.05, 0.38],
    [-0.01, 0.14, 0.09, 0.048, 0.41],
];
const ARMFUL_WOOD: [u32; 3] = [0x9b7b55, 0xa4865d, 0x8e6f4a];
/// The bark and the bare wood.
const BARK: u32 = 0x5b4636;
const BARE: u32 = 0xc9a77a;
/// The item the split wood is, in the pack.
pub const FIREWOOD: &str = "firewood";
/// The prompts.
const SPLIT: &str = "Split firewood";
const STOP: &str = "Stop splitting";
const STACK: &str = "Stack the firewood";
/// The animation's triggers for a stroke and for gathering the wood up.
const CHOP: &str = "chop";
const GATHER: &str = "gather_logs";
/// What one of the party says at a knotty log.
const KNOTTY_WORD: &str = "Knotty one. Again.";

/// A chopping block: the way one splitting on it faces (toward it), and who pays for split
/// wood stacked by it. Its transform is its middle.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Block {
    pub facing: Vec3,
    pub payer: &'static str,
}

/// Split wood stacked against a wall, its ends out. Its transform is its middle, turned with
/// its X along the wall and its Z out of it.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Woodpile {
    /// Along the wall, out from it, high (m).
    pub size: Vec3,
    /// Out of the wall (level).
    pub out: Vec3,
    /// Logs the hero has stacked on it.
    pub added: u32,
}

/// Drawn: the block's axe, the pile's wood.
#[derive(Component, Debug, Clone, Default)]
struct Dressed {
    parts: Vec<Entity>,
}

/// Where the hero is at the block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// The axe out of the block.
    Taking,
    /// Stroke after stroke.
    Chopping,
    /// The axe back in the block.
    Laying,
    /// Crouched, the split wood gathered up.
    Gathering,
}

/// The hero splitting wood at a block.
#[derive(Resource, Debug)]
pub struct Splitting {
    pub block: Entity,
    pub stage: Stage,
    /// Seconds in this stage, and at the block.
    pub t: f32,
    pub held: f32,
    /// Logs split; strokes into the one on the block.
    pub logs: u32,
    pub bites: u32,
    /// The stroke under way (s since its `chop`).
    stroke: Option<f32>,
    /// Seconds to the next stroke.
    next: f32,
    /// The log on the block, and how long since it was stood there.
    log: Option<Entity>,
    log_t: f32,
    /// The split halves round the block.
    pub pieces: Vec<Entity>,
    /// Stop after this stroke.
    pub stop: bool,
    controller: Option<CharacterController>,
    at: DVec3,
    facing: Vec3,
}

/// The split wood in the hero's arms.
#[derive(Resource, Debug)]
pub struct Armful {
    pub block: Entity,
    pub logs: u32,
    parts: Vec<Entity>,
}

/// A split half falling off the block.
#[derive(Component, Debug, Clone, Copy)]
struct Tumble {
    from: DVec3,
    to: DVec3,
    r0: Quat,
    r1: Quat,
    t: f32,
}

/// The meshes of a log and of a split half: bark, bare wood.
#[derive(Resource, Clone)]
struct WoodMeshes {
    log: [Handle<Mesh>; 2],
    half: [Handle<Mesh>; 2],
}

/// A piece of wood along its local Y: round, or split (half round, the split face toward +Z).
#[derive(Debug, Clone, Copy)]
struct Piece {
    at: Vec3,
    turn: Quat,
    radius: f32,
    length: f32,
    half: bool,
}

/// The bark (the round sides) and the bare wood (the ends, the split faces) of `pieces`.
fn wood_meshes(pieces: &[Piece]) -> (Mesh, Mesh) {
    let mut bark = Mesh::default();
    let mut bare = Mesh::default();
    for p in pieces {
        let hh = p.length * 0.5;
        let (round, segs) = if p.half { (PI, SEGS / 2) } else { (TAU, SEGS) };
        let put = |m: &mut Mesh, v: Vec3, n: Vec3, uv: Vec2| {
            m.vertices
                .push(Vertex::new(p.at + p.turn * v, p.turn * n, uv));
        };
        let base = bark.vertices.len() as u32;
        for s in 0..=segs {
            let u = s as f32 / segs as f32;
            let (sin, cos) = (u * round).sin_cos();
            let n = Vec3::new(cos, 0.0, -sin);
            let rim = Vec3::new(cos * p.radius, 0.0, -sin * p.radius);
            put(&mut bark, rim - Vec3::Y * hh, n, Vec2::new(u, 1.0));
            put(&mut bark, rim + Vec3::Y * hh, n, Vec2::new(u, 0.0));
        }
        for s in 0..segs {
            let i = base + s * 2;
            bark.indices
                .extend_from_slice(&[i, i + 2, i + 1, i + 1, i + 2, i + 3]);
        }
        for (y, n) in [(-hh, Vec3::NEG_Y), (hh, Vec3::Y)] {
            let c = bare.vertices.len() as u32;
            put(&mut bare, Vec3::new(0.0, y, 0.0), n, Vec2::splat(0.5));
            for s in 0..=segs {
                let (sin, cos) = (s as f32 / segs as f32 * round).sin_cos();
                put(
                    &mut bare,
                    Vec3::new(cos * p.radius, y, -sin * p.radius),
                    n,
                    Vec2::new(cos * 0.5 + 0.5, sin * 0.5 + 0.5),
                );
            }
            for s in 0..segs {
                let a = c + 1 + s;
                if n.y > 0.0 {
                    bare.indices.extend_from_slice(&[c, a, a + 1]);
                } else {
                    bare.indices.extend_from_slice(&[c, a + 1, a]);
                }
            }
        }
        if p.half {
            let c = bare.vertices.len() as u32;
            let r = p.radius;
            for (x, y, u, v) in [
                (-r, -hh, 0.0, 1.0),
                (r, -hh, 1.0, 1.0),
                (r, hh, 1.0, 0.0),
                (-r, hh, 0.0, 0.0),
            ] {
                put(&mut bare, Vec3::new(x, y, 0.0), Vec3::Z, Vec2::new(u, v));
            }
            bare.indices
                .extend_from_slice(&[c, c + 1, c + 2, c, c + 2, c + 3]);
        }
    }
    (bark, bare)
}

/// A number in 0..1 from two (the same every time).
fn jitter(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9e37_79b9) ^ b.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    (h % 1000) as f32 / 1000.0
}

/// The split wood of a pile, in its frame (X along the wall, Z out, its middle at 0): rows of
/// logs and halves with their ends out, the top row ragged.
fn stacked(size: Vec3) -> Vec<Piece> {
    let mut out = Vec::new();
    let step = 0.2;
    let per_row = ((size.x - 0.04) / step).floor().max(1.0) as u32;
    let rows = ((size.y - 0.04) / 0.17).floor().max(1.0) as u32;
    for row in 0..rows {
        let y = -size.y * 0.5 + 0.1 + row as f32 * 0.17;
        let shift = if row % 2 == 1 { step * 0.5 } else { 0.0 };
        for i in 0..per_row {
            let x = -size.x * 0.5 + step * 0.5 + i as f32 * step + shift;
            if x > size.x * 0.5 - step * 0.4 {
                continue;
            }
            let j = jitter(row * 131 + i, 7);
            if row + 1 == rows && j < 0.45 {
                continue;
            }
            let half = jitter(row * 131 + i, 11) < 0.4;
            let spin = jitter(row * 131 + i, 13) * TAU;
            out.push(Piece {
                at: Vec3::new(x, y, (jitter(row * 131 + i, 17) - 0.5) * 0.06),
                turn: Quat::from_rotation_x(FRAC_PI_2) * Quat::from_rotation_y(spin),
                radius: 0.082 + 0.024 * jitter(row * 131 + i, 19),
                length: size.z * (0.9 + 0.1 * j),
                half,
            });
        }
    }
    out
}

fn param(world: &mut World, e: Entity, name: &str, v: f32) {
    let mut p = world.get::<AnimationParams>(e).cloned().unwrap_or_default();
    if p.get(name) != v {
        p.set(name, v);
        world.entity_mut(e).insert(p);
    }
}

fn trigger(world: &mut World, e: Entity, name: &str) {
    world.write_message(AnimationTrigger {
        entity: e,
        name: name.into(),
    });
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

/// The meshes of a log and a split half (none without the renderer's assets).
fn meshes(world: &mut World) -> Option<WoodMeshes> {
    if let Some(m) = world.get_resource::<WoodMeshes>() {
        return Some(m.clone());
    }
    let whole = Piece {
        at: Vec3::ZERO,
        turn: Quat::IDENTITY,
        radius: LOG_R,
        length: LOG_LEN,
        half: false,
    };
    let (lb, lw) = wood_meshes(&[whole]);
    let (hb, hw) = wood_meshes(&[Piece {
        half: true,
        ..whole
    }]);
    let m = {
        let mut assets = world.get_resource_mut::<Assets<Mesh>>()?;
        WoodMeshes {
            log: [assets.add(lb), assets.add(lw)],
            half: [assets.add(hb), assets.add(hw)],
        }
    };
    world.insert_resource(m.clone());
    Some(m)
}

fn bark() -> StandardMaterial {
    StandardMaterial::hex(BARK).with_roughness(0.95)
}

fn bare() -> StandardMaterial {
    StandardMaterial::hex(BARE).with_roughness(0.85)
}

/// A log (or a split half) at `at` turned `turn`: its own frame, with the bark and the bare
/// wood drawn on it.
fn spawn_wood(world: &mut World, half: bool, at: DVec3, turn: Quat) -> Entity {
    let t = Transform {
        translation: at,
        rotation: turn,
        ..Default::default()
    };
    let name = if half { "split log" } else { "log" };
    let root = world
        .spawn((Name::new(name), t, GlobalTransform::from(t)))
        .id();
    if let Some(m) = meshes(world) {
        let [b, w] = if half { m.half } else { m.log };
        for (mesh, material) in [(b, bark()), (w, bare())] {
            world.spawn((
                Transform::IDENTITY,
                GlobalTransform::from(t),
                MeshRenderer::new(mesh, material),
                ChildOf(root),
            ));
        }
    }
    root
}

/// A chopping block with its foot at `at` (the builder's frame), one splitting on it facing
/// `facing` (the builder's frame); `payer` pays for the wood split there.
pub fn block(
    b: &mut Builder,
    name: &str,
    at: [f64; 3],
    facing: Vec3,
    payer: &'static str,
) -> Entity {
    let h = f64::from(BLOCK_H);
    let middle = b.p(at[0], at[1] + h * 0.5, at[2]);
    let top = b.p(at[0], at[1] + h + 0.002, at[2]);
    let facing = b.dir(facing).with_y(0.0).normalize_or(Vec3::Z);
    let e =
        b.c.spawn((
            Name::new(name.to_string()),
            Transform::from_translation(middle),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: BLOCK_R,
                    height: BLOCK_H,
                    segments: 18,
                },
                mat(MaterialPreset::Bark, [0.62, 0.52, 0.42]),
            ),
            RigidBody::fixed(),
            Collider::cuboid(Vec3::new(BLOCK_R * 0.85, BLOCK_H * 0.5, BLOCK_R * 0.85)),
            Block { facing, payer },
        ))
        .id();
    // Its top: bare wood, scored by the axe.
    b.c.spawn((
        Name::new(format!("{name} top")),
        Transform::from_translation(top),
        MeshRenderer::new(
            Shape::Cylinder {
                radius: BLOCK_R - 0.012,
                height: 0.004,
                segments: 18,
            },
            StandardMaterial::hex(0xa98a62).with_roughness(0.9),
        ),
    ));
    e
}

/// A woodpile against a wall: the middle of its foot at `at` (the builder's frame), `size`
/// (along the wall, out from it, high, m), the yard `out` of the wall (the builder's frame).
/// Solid; its wood is drawn on it here.
pub fn woodpile(b: &mut Builder, name: &str, at: [f64; 3], size: Vec3, out: Vec3) -> Entity {
    let out = b.dir(out).with_y(0.0).normalize_or(Vec3::NEG_Z);
    let along = Vec3::Y.cross(out);
    let t = Transform {
        translation: b.p(at[0], at[1] + f64::from(size.y) * 0.5, at[2]),
        rotation: Quat::from_mat3(&Mat3::from_cols(along, Vec3::Y, out)).normalize(),
        ..Default::default()
    };
    // Behind the wood, dark in the gaps between the rounds.
    b.c.spawn((
        Name::new(name.to_string()),
        t,
        MeshRenderer::new(
            Shape::Cuboid {
                size: [size.x - 0.12, size.y - 0.12, size.z - 0.14],
            },
            StandardMaterial::hex(0x2b2118).with_roughness(1.0),
        ),
        RigidBody::fixed(),
        Collider::cuboid(size * 0.5),
        Woodpile {
            size,
            out,
            added: 0,
        },
    ))
    .id()
}

/// The axe sunk in the block's top, its haft up and back toward where one stands.
fn axe_in_block(world: &mut World, b: &Block, middle: DVec3) -> Vec<Entity> {
    let back = -b.facing;
    let rot = Quat::from_rotation_y(back.x.atan2(back.z)) * Quat::from_rotation_x(0.75);
    let head = middle + DVec3::Y * f64::from(BLOCK_H * 0.5 + 0.02) + (back * 0.04).as_dvec3();
    let haft = head + (rot * Vec3::Y * 0.33).as_dvec3();
    let iron = StandardMaterial::hex(0x3a3a3c)
        .with_metallic(0.8)
        .with_roughness(0.45);
    let ash = StandardMaterial::hex(0x9c7a4e).with_roughness(0.7);
    [
        (head, [0.03, 0.09, 0.15], iron),
        (haft, [0.035, 0.66, 0.035], ash),
    ]
    .into_iter()
    .map(|(at, size, m)| {
        let t = Transform {
            translation: at,
            rotation: rot,
            ..Default::default()
        };
        world
            .spawn((
                Name::new("axe in the block"),
                t,
                GlobalTransform::from(t),
                MeshRenderer::new(Shape::Cuboid { size }, m),
            ))
            .id()
    })
    .collect()
}

fn show_axe(world: &mut World, block: Entity, on: bool) {
    let parts = world
        .get::<Dressed>(block)
        .map(|d| d.parts.clone())
        .unwrap_or_default();
    for p in parts {
        if let Some(mut r) = world.get_mut::<MeshRenderer>(p)
            && r.visible != on
        {
            r.visible = on;
        }
    }
}

/// New blocks get their axe and prompt, new piles their wood and theirs (`Update`).
fn dress(world: &mut World) {
    let blocks: Vec<(Entity, Block, DVec3)> = world
        .query_filtered::<(Entity, &Block, &Transform), Without<Dressed>>()
        .iter(world)
        .map(|(e, b, t)| (e, *b, t.translation))
        .collect();
    for (e, b, middle) in blocks {
        let parts = axe_in_block(world, &b, middle);
        world.entity_mut(e).insert((
            Dressed { parts },
            Interactable::new(SPLIT)
                .reach(2.0)
                .at(Vec3::Y * (BLOCK_H * 0.5)),
        ));
    }
    let piles: Vec<(Entity, Woodpile, Transform)> = world
        .query_filtered::<(Entity, &Woodpile, &Transform), Without<Dressed>>()
        .iter(world)
        .map(|(e, p, t)| (e, *p, *t))
        .collect();
    for (e, p, t) in piles {
        let mut parts = Vec::new();
        let (b, w) = wood_meshes(&stacked(p.size));
        let handles = world
            .get_resource_mut::<Assets<Mesh>>()
            .map(|mut a| [a.add(b), a.add(w)]);
        if let Some([hb, hw]) = handles {
            let bark = mat(MaterialPreset::Bark, [0.6, 0.5, 0.4]);
            for (h, m) in [(hb, bark), (hw, bare())] {
                parts.push(
                    world
                        .spawn((
                            Name::new("woodpile wood"),
                            t,
                            GlobalTransform::from(t),
                            MeshRenderer::new(h, m),
                        ))
                        .id(),
                );
            }
        }
        world.entity_mut(e).insert((
            Dressed { parts },
            Interactable {
                enabled: false,
                ..Interactable::new(STACK).reach(2.4)
            },
        ));
    }
}

/// The prompts by what the hero is doing (`Update`).
fn prompts(world: &mut World) {
    let splitting = world
        .get_resource::<Splitting>()
        .map(|s| (s.block, matches!(s.stage, Stage::Taking | Stage::Chopping)));
    let carrying = world.contains_resource::<Armful>();
    let mut q = world.query_filtered::<(Entity, &mut Interactable), With<Block>>();
    for (e, mut i) in q.iter_mut(world) {
        let (verb, on) = match splitting {
            Some((b, chopping)) if b == e => (STOP, chopping),
            Some(_) => (SPLIT, false),
            None => (SPLIT, !carrying),
        };
        if i.verb != verb {
            i.verb = verb.into();
        }
        if i.enabled != on {
            i.enabled = on;
        }
    }
    let mut q = world.query_filtered::<&mut Interactable, With<Woodpile>>();
    for mut i in q.iter_mut(world) {
        if i.enabled != carrying {
            i.enabled = carrying;
        }
    }
}

/// The use key on a block (to split, or to stop) and on a pile (to stack) (`Update`).
fn use_wood(
    mut commands: Commands,
    mut used: MessageReader<Interact>,
    blocks: Query<(), With<Block>>,
    piles: Query<(), With<Woodpile>>,
) {
    for u in used.read() {
        let (actor, target) = (u.actor, u.target);
        if blocks.get(target).is_ok() {
            commands.queue(move |world: &mut World| {
                if hero(world) != Some(actor) {
                    return;
                }
                if world.contains_resource::<Splitting>() {
                    stop(world);
                } else {
                    start(world, actor, target);
                }
            });
        } else if piles.get(target).is_ok() {
            commands.queue(move |world: &mut World| {
                if hero(world) == Some(actor) {
                    stack(world, actor, target);
                }
            });
        }
    }
}

fn busy(world: &World, h: Entity) -> bool {
    crate::dining::seated(world, h)
        || crate::beds::abed(world, h)
        || crate::wells::at_it(world)
        || crate::bodies::carrying(world).is_some()
        || crate::drag::dragging(world).is_some()
        || crate::escort::escorting(world).is_some()
        || crate::tend::tending(world).is_some()
        || crate::threaten::menacing(world).is_some()
        || crate::reactions::holding(world)
        || crate::rest::fight_on(world)
        || world.get::<crate::riding::Mounted>(h).is_some()
}

/// Whether the hero is at a block or has split wood in the arms.
pub fn at_it(world: &World) -> bool {
    world.contains_resource::<Splitting>() || world.contains_resource::<Armful>()
}

/// The hero splits firewood at `block_e`: stood at it facing it, held there, the axe out of the
/// block and into the hands. False if busy, or the block is no block.
pub fn start(world: &mut World, h: Entity, block_e: Entity) -> bool {
    if at_it(world) || busy(world, h) {
        return false;
    }
    let (Some(b), Some(t)) = (
        world.get::<Block>(block_e).copied(),
        world.get::<Transform>(block_e).copied(),
    ) else {
        return false;
    };
    let foot = t.translation - DVec3::Y * f64::from(BLOCK_H * 0.5);
    let at = foot - (b.facing * clip::BLOCK_AHEAD).as_dvec3();
    if world
        .get_resource::<crate::archery::Arms>()
        .is_some_and(|a| a.out)
    {
        let _ = call_api(world, "rpg.arms", json!({"out": false}));
    }
    let mut ent = world.entity_mut(h);
    let controller = ent.take::<CharacterController>();
    ent.remove::<PlayerControlled>();
    if let Some(mut m) = ent.get_mut::<Mover>() {
        m.disabled = true;
        m.reset_motion();
    }
    if let Some(mut i) = ent.get_mut::<MoveIntent>() {
        *i = MoveIntent::default();
    }
    crate::flow::place_hero(world, h, at, b.facing);
    crate::view::third_person(world);
    param(world, h, clip::AXE, 1.0);
    show_axe(world, block_e, false);
    world.insert_resource(Splitting {
        block: block_e,
        stage: Stage::Taking,
        t: 0.0,
        held: 0.0,
        logs: 0,
        bites: 0,
        stroke: None,
        next: 0.0,
        log: None,
        log_t: 0.0,
        pieces: Vec::new(),
        stop: false,
        controller,
        at,
        facing: b.facing,
    });
    true
}

/// Stop splitting after the stroke under way.
pub fn stop(world: &mut World) {
    if let Some(mut s) = world.get_resource_mut::<Splitting>() {
        s.stop = true;
    }
}

/// The next stroke now (the axe in the hands and none under way).
pub fn stroke_now(world: &mut World) {
    if let Some(mut s) = world.get_resource_mut::<Splitting>()
        && s.stroke.is_none()
    {
        if s.stage == Stage::Taking {
            s.stage = Stage::Chopping;
            s.t = 0.0;
        }
        if s.stage == Stage::Chopping {
            s.next = 0.0;
        }
    }
}

fn moved(world: &World, held: f32) -> bool {
    held > SETTLE_S
        && world
            .get_resource::<ActionState>()
            .is_some_and(|a| a.axis("move").length() > 0.5)
}

/// The block's top and the ground at its foot.
fn block_frame(world: &World, block: Entity) -> Option<(DVec3, DVec3)> {
    let m = world.get::<Transform>(block)?.translation;
    let half = DVec3::Y * f64::from(BLOCK_H * 0.5);
    Some((m + half, m - half))
}

/// A log stood on the block, dropping onto it.
fn stand_log(world: &mut World, s: &mut Splitting) {
    let Some((top, _)) = block_frame(world, s.block) else {
        return;
    };
    let at = top + DVec3::Y * f64::from(LOG_LEN * 0.5 + LOG_DROP_M);
    s.log = Some(spawn_wood(world, false, at, Quat::IDENTITY));
    s.log_t = 0.0;
}

fn settle_log(world: &mut World, s: &Splitting) {
    let (Some(l), Some((top, _))) = (s.log, block_frame(world, s.block)) else {
        return;
    };
    let k = (1.0 - s.log_t / LOG_DROP_S).max(0.0);
    let bitten = if s.bites > 0 { -0.012 } else { 0.0 };
    let y = f64::from(LOG_LEN * 0.5 + LOG_DROP_M * k * k + bitten);
    let Some(mut t) = world.get::<Transform>(l).copied() else {
        return;
    };
    t.translation = top + DVec3::Y * y;
    world.entity_mut(l).insert((t, GlobalTransform::from(t)));
}

/// The axe bites: the log on the block splits, its halves jumping off either side; a knotty
/// one only takes the bit the first time.
fn bite(world: &mut World, h: Entity, s: &mut Splitting) {
    let Some(log) = s.log else { return };
    s.bites += 1;
    let knotty = s.logs % KNOTTY_EVERY == KNOTTY_EVERY - 1;
    if knotty && s.bites < 2 {
        if let Some(mut t) = world.get_mut::<Transform>(log) {
            t.rotation = Quat::from_axis_angle(s.facing, 0.07);
        }
        word(world, h, KNOTTY_WORD);
        return;
    }
    despawn(world, log);
    s.log = None;
    s.bites = 0;
    let Some((top, foot)) = block_frame(world, s.block) else {
        return;
    };
    let right = s.facing.cross(Vec3::Y).normalize_or(Vec3::X);
    let n = s.logs;
    for side in [1.0_f32, -1.0] {
        // Where the gathering's hands reach: the right half to the right of the block, the
        // left to the left, a little heap growing.
        let reach = if side > 0.0 {
            clip::GATHER_FROM[2 + (n % 3) as usize]
        } else {
            clip::GATHER_FROM[(n % 2) as usize]
        };
        let (j0, j1, j2) = (
            jitter(n, side.to_bits()),
            jitter(n + 101, side.to_bits()),
            jitter(n + 211, side.to_bits()),
        );
        let lie = s.at
            + (right * (reach.x + (j0 - 0.5) * 0.08) - s.facing * (reach.z + (j1 - 0.5) * 0.08))
                .as_dvec3();
        let to = DVec3::new(
            lie.x,
            foot.y + f64::from(LOG_R) + f64::from(n / 3) * 0.05,
            lie.z,
        );
        let from = top + DVec3::Y * f64::from(LOG_LEN * 0.5) + (right * side * 0.006).as_dvec3();
        let face = -right * side;
        let r0 = Quat::from_rotation_y(face.x.atan2(face.z));
        let r1 = Quat::from_rotation_y((j2 - 0.5) * 0.9)
            * Quat::from_axis_angle(s.facing, side * FRAC_PI_2)
            * r0;
        let e = spawn_wood(world, true, from, r0);
        world.entity_mut(e).insert(Tumble {
            from,
            to,
            r0,
            r1,
            t: 0.0,
        });
        s.pieces.push(e);
    }
    s.logs += 1;
    let _ = call_api(
        world,
        "rpg.use_skill",
        json!({"skill": "athletics", "xp": 3, "difficulty": 15, "subject": "firewood"}),
    );
}

fn chopping(world: &mut World, h: Entity, s: &mut Splitting, dt: f32) {
    if moved(world, s.held) {
        s.stop = true;
    }
    if s.log.is_some() {
        s.log_t += dt;
        settle_log(world, s);
    }
    if let Some(was) = s.stroke {
        let now = was + dt;
        if was < LOG_SET_AT && now >= LOG_SET_AT && s.log.is_none() {
            stand_log(world, s);
        }
        if was < clip::CHOP_HIT && now >= clip::CHOP_HIT {
            bite(world, h, s);
        }
        if now >= clip::CHOP_SECS {
            s.stroke = None;
            s.next = STROKE_S - clip::CHOP_SECS;
        } else {
            s.stroke = Some(now);
        }
        return;
    }
    s.next -= dt;
    if s.next > 0.0 {
        return;
    }
    if s.stop || s.logs >= LOGS_A_GO {
        param(world, h, clip::AXE, 0.0);
        if let Some(l) = s.log.take() {
            despawn(world, l);
        }
        s.stage = Stage::Laying;
        s.t = 0.0;
    } else {
        trigger(world, h, CHOP);
        s.stroke = Some(0.0);
    }
}

/// The hero at the block, stage by stage (`Update`).
fn split(world: &mut World) {
    let Some(mut s) = world.remove_resource::<Splitting>() else {
        return;
    };
    let Some(h) = hero(world) else {
        return;
    };
    let dt = world.resource::<Time>().delta_secs();
    s.t += dt;
    s.held += dt;
    let keep = match s.stage {
        Stage::Taking => {
            if moved(world, s.held) {
                s.stop = true;
            }
            if s.t >= TAKE_S {
                s.stage = Stage::Chopping;
                s.t = 0.0;
                s.next = FIRST_S;
            }
            true
        }
        Stage::Chopping => {
            chopping(world, h, &mut s, dt);
            true
        }
        Stage::Laying => {
            if s.t < LAY_S {
                true
            } else {
                show_axe(world, s.block, true);
                if s.pieces.is_empty() {
                    false
                } else {
                    trigger(world, h, GATHER);
                    s.stage = Stage::Gathering;
                    s.t = 0.0;
                    true
                }
            }
        }
        Stage::Gathering => {
            if s.t >= clip::GATHERED && !s.pieces.is_empty() {
                for p in std::mem::take(&mut s.pieces) {
                    despawn(world, p);
                }
                let at = world
                    .get::<Transform>(h)
                    .map_or(DVec3::ZERO, |t| t.translation);
                let parts = spawn_armful(world, at);
                world.insert_resource(Armful {
                    block: s.block,
                    logs: s.logs,
                    parts,
                });
                param(world, h, clip::CARRY_LOGS, 1.0);
            }
            s.t < clip::GATHER_SECS
        }
    };
    if keep {
        world.insert_resource(s);
    } else {
        release(world, h, s);
    }
}

/// Done at the block: the keys back.
fn release(world: &mut World, h: Entity, s: Splitting) {
    param(world, h, clip::AXE, 0.0);
    show_axe(world, s.block, true);
    if let Some(l) = s.log {
        despawn(world, l);
    }
    for p in s.pieces {
        despawn(world, p);
    }
    let mut ent = world.entity_mut(h);
    if let Some(c) = s.controller {
        ent.insert(c);
    }
    ent.insert(PlayerControlled::default());
    if let Some(mut m) = ent.get_mut::<Mover>() {
        m.disabled = false;
        m.reset_motion();
    }
}

/// The halves falling (`Update`).
fn tumble(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let list: Vec<(Entity, Tumble)> = world
        .query::<(Entity, &Tumble)>()
        .iter(world)
        .map(|(e, t)| (e, *t))
        .collect();
    for (e, mut tb) in list {
        tb.t += dt;
        let k = (tb.t / TUMBLE_S).min(1.0);
        let hop = DVec3::Y * f64::from(HOP_M * 4.0 * k * (1.0 - k));
        let t = Transform {
            translation: tb.from.lerp(tb.to, f64::from(k)) + hop,
            rotation: tb.r0.slerp(tb.r1, k).normalize(),
            ..Default::default()
        };
        let mut ent = world.entity_mut(e);
        ent.insert((t, GlobalTransform::from(t)));
        if k >= 1.0 {
            ent.remove::<Tumble>();
        } else {
            ent.insert(tb);
        }
    }
}

fn spawn_armful(world: &mut World, at: DVec3) -> Vec<Entity> {
    ARMFUL
        .iter()
        .enumerate()
        .map(|(k, &[_, _, _, radius, length])| {
            let t = Transform::from_translation(at);
            world
                .spawn((
                    Name::new("Firewood in the arms"),
                    t,
                    GlobalTransform::from(t),
                    MeshRenderer::new(
                        Shape::Cylinder {
                            radius,
                            height: length,
                            segments: 7,
                        },
                        StandardMaterial::hex(ARMFUL_WOOD[k % 3]).with_roughness(0.95),
                    ),
                ))
                .id()
        })
        .collect()
}

fn drop_armful(world: &mut World, h: Entity) -> Option<Armful> {
    let a = world.remove_resource::<Armful>()?;
    param(world, h, clip::CARRY_LOGS, 0.0);
    for p in &a.parts {
        despawn(world, *p);
    }
    Some(a)
}

/// The split wood laid on the pile `pile_e`, paid for. False with nothing in the arms.
pub fn stack(world: &mut World, h: Entity, pile_e: Entity) -> bool {
    let (Some(mut pile), Some(t)) = (
        world.get::<Woodpile>(pile_e).copied(),
        world.get::<Transform>(pile_e).copied(),
    ) else {
        return false;
    };
    let Some(a) = drop_armful(world, h) else {
        return false;
    };
    // On top, split face up, ends out, row after row.
    let along = Vec3::Y.cross(pile.out);
    let per_row = ((pile.size.x - 0.3) / 0.24).floor().max(1.0) as u32;
    let lie = Quat::from_mat3(&Mat3::from_cols(pile.out.cross(Vec3::Y), pile.out, Vec3::Y));
    for i in pile.added..(pile.added + a.logs).min(ON_TOP_MAX) {
        let x = -pile.size.x * 0.5 + 0.16 + (i % per_row) as f32 * 0.24;
        let y = pile.size.y * 0.5 + LOG_R + (i / per_row) as f32 * 0.12;
        let z = (jitter(i, 23) - 0.5) * 0.08;
        let at = t.translation + (along * x + Vec3::Y * y + pile.out * z).as_dvec3();
        let yaw = Quat::from_rotation_y((jitter(i, 29) - 0.5) * 0.25);
        spawn_wood(world, true, at, (yaw * lie).normalize());
    }
    pile.added += a.logs;
    world.entity_mut(pile_e).insert(pile);
    let payer = world.get::<Block>(a.block).map_or("The house", |b| b.payer);
    let chits = a.logs * CHITS_A_LOG;
    if chits > 0 {
        let _ = call_api(world, "rpg.give", json!({"item": "chit", "count": chits}));
    }
    note(
        world,
        ToastKind::Good,
        "coin",
        "Firewood stacked",
        &format!("{} logs split. {payer} pays {chits} chits.", a.logs),
    );
    // An honest job of work.
    for m in members(world, h) {
        engine_rpg::party::approve(world, h, m, "job", None);
    }
    true
}

/// The split wood goes in the pack when the hero draws a weapon, sits, rides or goes off with
/// it (`Update`).
fn keep_armful(world: &mut World) {
    let Some(block) = world.get_resource::<Armful>().map(|a| a.block) else {
        return;
    };
    let Some(h) = hero(world) else { return };
    let me = world.get::<Transform>(h).map(|t| t.translation);
    let far = match (me, world.get::<Transform>(block)) {
        (Some(me), Some(b)) => me.distance(b.translation) > CARRY_FAR_M,
        _ => true,
    };
    let arms = world
        .get_resource::<crate::archery::Arms>()
        .is_some_and(|a| a.out);
    if !(far || arms || busy(world, h)) {
        return;
    }
    let Some(a) = drop_armful(world, h) else {
        return;
    };
    let _ = call_api(
        world,
        "rpg.give",
        json!({"item": FIREWOOD, "count": a.logs}),
    );
    note(
        world,
        ToastKind::Info,
        "scroll",
        "Firewood",
        &format!("{} split logs in your pack.", a.logs),
    );
}

/// The armful across the hero's forearms, between the fists (`PostUpdate`, after the hands).
fn draw_armful(world: &mut World) {
    let Some(parts) = world.get_resource::<Armful>().map(|a| a.parts.clone()) else {
        return;
    };
    let Some(h) = hero(world) else { return };
    let placed: Vec<(DVec3, Quat)> = {
        let (Some(g), Some(pose)) = (
            world.get::<GlobalTransform>(h),
            world.get::<SkeletonPose>(h),
        ) else {
            return;
        };
        let fist = |bone: &str| -> Option<DVec3> {
            let (p, r) = pose.bone_world(g, pose.index_of(bone)?)?;
            Some(p + (r * FIST).as_dvec3())
        };
        let (Some(l), Some(r)) = (fist("hand_l"), fist("hand_r")) else {
            return;
        };
        let right = (g.rotation() * Vec3::X).with_y(0.0).normalize_or(Vec3::X);
        let ahead = Vec3::Y.cross(right);
        ARMFUL
            .iter()
            .enumerate()
            .map(|(k, &[x, y, back, ..])| {
                let at = (l + r) * 0.5 + (right * x + Vec3::Y * y - ahead * back).as_dvec3();
                let tilt = Quat::from_axis_angle(ahead, 0.06 * (k as f32 - 2.0));
                (at, tilt * Quat::from_rotation_arc(Vec3::Y, right))
            })
            .collect()
    };
    for (e, (at, rot)) in parts.into_iter().zip(placed) {
        let t = Transform {
            translation: at,
            rotation: rot,
            ..Default::default()
        };
        if let Ok(mut ent) = world.get_entity_mut(e) {
            ent.insert((t, GlobalTransform::from(t)));
        }
    }
}

/// What the hero is doing with wood, for the tour's log.
pub fn summary(world: &mut World) -> String {
    let s = world.get_resource::<Splitting>().map(|s| {
        format!(
            "{:?} {:.2}s logs {} bites {} stroke {:?} log {} pieces {} stop {}",
            s.stage,
            s.t,
            s.logs,
            s.bites,
            s.stroke,
            s.log.is_some(),
            s.pieces.len(),
            s.stop
        )
    });
    let a = world.get_resource::<Armful>().map(|a| a.logs);
    let h = hero(world);
    let p = h
        .and_then(|h| world.get::<AnimationParams>(h))
        .map(|p| (p.get(clip::AXE), p.get(clip::CARRY_LOGS)));
    let piles: Vec<u32> = world
        .query::<&Woodpile>()
        .iter(world)
        .map(|p| p.added)
        .collect();
    let tumbling = world.query::<&Tumble>().iter(world).count();
    format!(
        "splitting {s:?}; armful {a:?}; axe, carry {p:?}; stacked {piles:?}; falling {tumbling}"
    )
}

/// The woodcutting systems.
pub fn register(app: &mut App) {
    app.add_systems(
        Update,
        (dress, prompts, use_wood, split, tumble, keep_armful).chain(),
    );
    app.add_systems(
        PostUpdate,
        draw_armful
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

    /// A block at the origin to split on facing +Z, a pile behind it; the hero by it.
    fn yard(app: &mut App) -> (Entity, Entity, Entity) {
        let b = app
            .world
            .spawn((
                Name::new("block"),
                Transform::from_translation(DVec3::Y * f64::from(BLOCK_H * 0.5)),
                Block {
                    facing: Vec3::Z,
                    payer: "Imke Dunmore",
                },
            ))
            .id();
        let p = app
            .world
            .spawn((
                Name::new("pile"),
                Transform::from_translation(DVec3::new(0.0, 0.6, 1.2))
                    .with_rotation(Quat::from_rotation_y(PI)),
                Woodpile {
                    size: Vec3::new(3.0, 1.2, 0.6),
                    out: Vec3::NEG_Z,
                    added: 0,
                },
            ))
            .id();
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                crate::Hero,
                PlayerControlled::default(),
                Mover::default(),
                Transform::from_translation(DVec3::new(0.0, 0.95, -1.5)),
            ))
            .id();
        (b, p, h)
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

    /// At the block: stood facing it with the axe out of it, a log split a stroke, its halves
    /// falling either side to lie beside the block; the third knotty, two strokes.
    #[test]
    fn a_stroke_splits_a_log_and_a_knotty_one_takes_two() {
        let mut app = app();
        let (b, _, h) = yard(&mut app);
        app.update();
        assert!(
            app.world.get::<Dressed>(b).is_some(),
            "the axe in the block"
        );
        assert!(start(&mut app.world, h, b));
        assert!(!start(&mut app.world, h, b), "once");
        let at = app.world.get::<Transform>(h).unwrap().translation;
        let want = DVec3::new(0.0, 0.95, -f64::from(clip::BLOCK_AHEAD));
        assert!((at - want).length() < 1e-4, "stood at the block: {at}");
        assert!(app.world.get::<PlayerControlled>(h).is_none());
        assert_eq!(p(&app, h, clip::AXE), 1.0);
        // The first stroke: the log stood up as the axe goes up, split as it bites.
        run(&mut app, TAKE_S + FIRST_S + LOG_SET_AT + 0.1);
        {
            let s = app.world.resource::<Splitting>();
            assert_eq!(s.stage, Stage::Chopping);
            assert!(s.log.is_some(), "a log on the block");
            assert_eq!(s.logs, 0);
        }
        run(&mut app, clip::CHOP_HIT - LOG_SET_AT + 0.1);
        let s = app.world.resource::<Splitting>();
        assert_eq!((s.logs, s.pieces.len()), (1, 2), "split in two");
        assert!(s.log.is_none());
        let halves = s.pieces.clone();
        run(&mut app, TUMBLE_S + 0.1);
        for (k, e) in halves.iter().enumerate() {
            assert!(app.world.get::<Tumble>(*e).is_none(), "fallen");
            let t = app.world.get::<Transform>(*e).unwrap().translation;
            assert!((t.y - f64::from(LOG_R)).abs() < 0.02, "on the ground: {t}");
            // The right of one facing +Z is -X: the first half to the right.
            let side = if k == 0 { -1.0 } else { 1.0 };
            assert!(t.x * side > 0.2, "beside the block: {t}");
            assert!(
                t.z > -0.72 && t.z < 0.0,
                "between the hero and the block: {t}"
            );
        }
        // The second log splits at a stroke; the third, knotty, is only bitten at the next and
        // splits at the one after.
        run(&mut app, STROKE_S * 2.0);
        let s = app.world.resource::<Splitting>();
        assert_eq!((s.logs, s.bites), (2, 1), "knotty: only bitten");
        assert!(s.log.is_some());
        run(&mut app, STROKE_S);
        assert_eq!(app.world.resource::<Splitting>().logs, 3);
    }

    /// Enough: the axe back, the split wood gathered into the arms and the keys back; stacked
    /// on the pile, it lies on top and is paid for (the pay can't be given here: no rules).
    #[test]
    fn gathered_up_carried_and_stacked() {
        let mut app = app();
        let (b, pile, h) = yard(&mut app);
        app.update();
        assert!(start(&mut app.world, h, b));
        run(&mut app, TAKE_S + FIRST_S + clip::CHOP_HIT + 0.2);
        assert_eq!(app.world.resource::<Splitting>().logs, 1);
        stop(&mut app.world);
        run(&mut app, STROKE_S - clip::CHOP_HIT);
        assert_eq!(app.world.resource::<Splitting>().stage, Stage::Laying);
        assert_eq!(p(&app, h, clip::AXE), 0.0);
        run(&mut app, LAY_S + 0.05);
        assert_eq!(app.world.resource::<Splitting>().stage, Stage::Gathering);
        run(&mut app, clip::GATHERED + 0.05);
        assert_eq!(app.world.resource::<Armful>().logs, 1);
        assert!(app.world.resource::<Splitting>().pieces.is_empty());
        assert_eq!(p(&app, h, clip::CARRY_LOGS), 1.0);
        run(&mut app, clip::GATHER_SECS - clip::GATHERED);
        assert!(!app.world.contains_resource::<Splitting>());
        assert!(
            app.world.get::<PlayerControlled>(h).is_some(),
            "the keys back"
        );
        app.update();
        assert!(app.world.get::<Interactable>(pile).unwrap().enabled);
        assert!(stack(&mut app.world, h, pile));
        assert!(!app.world.contains_resource::<Armful>());
        assert_eq!(app.world.get::<Woodpile>(pile).unwrap().added, 1);
        assert_eq!(p(&app, h, clip::CARRY_LOGS), 0.0);
        assert!(!stack(&mut app.world, h, pile), "nothing more to stack");
        app.update();
        assert!(!app.world.get::<Interactable>(pile).unwrap().enabled);
    }
}
