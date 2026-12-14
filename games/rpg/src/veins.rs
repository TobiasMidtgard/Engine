//! Ore veins: seams of ore in the rock that a pick mines. Each is the rules' gatherable
//! ([`engine_rpg::Gatherable::vein`]: "Mine an iron seam", a pick needed, Smithing trained,
//! back after its days) drawn as an outcrop of darker rock across the wall with the ore in it:
//! rust-red streaks and lumps for iron, bright metal glinting in grey for silver. Mined, the
//! lumps are gone into the pack, chips of rock fly and settle on the floor, and the story hears
//! `ore_struck` (item: the ore, place: where); the lumps show again once it has grown back.
//!
//! The caves put theirs where their records say ([`engine_rpg::dungeons::DungeonVein`]).

use engine::core::math::hash01;
use engine::prelude::*;
use engine::render::MaterialPreset;
use engine::world::Saved;
use engine::world::interact::Interactable;
use engine::world::physics::{Collider, RigidBody, Velocity};
use engine_rpg::Gatherable;

use crate::stage::{mat, prop, stage_id};

/// A seam of ore: what it gives, where it is (for the story), and what the screen shows of it.
#[derive(Component, Debug, Clone, PartialEq, Default)]
pub struct OreVein {
    pub ore: String,
    /// The place the story hears it mined at (a dungeon's id).
    pub place: String,
    /// The gatherable's last mining as this has seen it (`None` until it first looks).
    pub seen: Option<Option<f64>>,
    /// Whether its lumps of ore show.
    pub shown: bool,
}

/// One lump of ore in a seam (sunk into the rock while the seam is mined out).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Nugget {
    /// How far out of the rock it stands when it shows, m.
    pub out: f32,
}

/// A chip of rock off a mining, gone after a while.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Chip {
    /// Seconds left.
    pub left: f32,
}

/// How long the chips lie, s.
const CHIP_S: f32 = 45.0;
/// How deep the lumps sink when the seam is mined out, m.
const SUNK_M: f32 = 0.35;

/// A number in 0..1 from `key` and two counters, the same every run.
fn h01(key: &str, i: u32, k: u32) -> f32 {
    let seed = key.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    hash01(i64::from(i), i64::from(k), 17, seed)
}

/// How a seam of `ore` looks: the rock it is in, its streaks, its lumps.
fn looks(ore: &str) -> (StandardMaterial, StandardMaterial) {
    match ore {
        "silver_ore" => (
            mat(MaterialPreset::Rock, [0.4, 0.41, 0.43]),
            mat(MaterialPreset::Rock, [0.86, 0.87, 0.9])
                .with_metallic(0.85)
                .with_roughness(0.28),
        ),
        "hushstone" => (
            mat(MaterialPreset::Rock, [0.34, 0.35, 0.38]),
            mat(MaterialPreset::Rock, [0.62, 0.7, 0.78]).with_roughness(0.4),
        ),
        // Iron: red-brown rust in a dark rock.
        _ => (
            mat(MaterialPreset::Rock, [0.33, 0.29, 0.26]),
            mat(MaterialPreset::Rock, [0.56, 0.25, 0.13])
                .with_metallic(0.25)
                .with_roughness(0.7),
        ),
    }
}

/// A seam named `name` of `ore` at `transform` (its middle on the wall's face, +Z out of the
/// rock, +Y up), giving `min..=max` and back in `days`, for the story at `place`. Returns the
/// seam (it carries the gatherable, saved under `key`).
#[allow(clippy::too_many_arguments)]
pub fn spawn(
    c: &mut Commands,
    key: &str,
    name: &str,
    ore: &str,
    (min, max, days): (u32, u32, f32),
    transform: Transform,
    place: &str,
) -> Entity {
    let (rock, metal) = looks(ore);
    let seam = c
        .spawn((
            Name::new(format!("ore seam {name}")),
            transform,
            OreVein {
                ore: ore.into(),
                place: place.into(),
                seen: None,
                shown: true,
            },
            Gatherable::vein(name, ore, min, max, days),
            Interactable::new(format!("Mine {name}")).reach(2.2),
            stage_id(key),
            Saved,
        ))
        .id();
    let h = |i: u32, k: u32| h01(key, i, k);
    // The outcrop: a bulge of darker rock half sunk into the wall.
    let bulge = prop(
        c,
        "ore seam rock",
        Transform::from_xyz(0.0, 0.0, -0.22),
        Shape::Rock {
            size: [1.35, 1.05, 0.7],
            seed: (h(0, 1) * 9.0) as u32,
            detail: 4,
        },
        rock,
    );
    c.entity(bulge).insert(ChildOf(seam));
    // Streaks of ore across it, slanting the way the bed runs.
    let slant = (h(0, 2) - 0.5) * 0.7;
    for k in 0..3 {
        let y = -0.3 + 0.3 * k as f32 + (h(k, 3) - 0.5) * 0.1;
        let len = 0.7 + 0.4 * h(k, 4);
        let e = prop(
            c,
            "ore seam streak",
            Transform::from_xyz(f64::from((h(k, 5) - 0.5) * 0.2), f64::from(y), 0.08)
                .with_rotation(Quat::from_rotation_z(slant + (h(k, 6) - 0.5) * 0.25)),
            Shape::Rock {
                size: [len, 0.07 + 0.04 * h(k, 7), 0.12],
                seed: k + 2,
                detail: 2,
            },
            metal,
        );
        c.entity(e).insert(ChildOf(seam));
    }
    // The lumps worth taking, along the streaks.
    for k in 0..8 {
        let along = (h(k, 8) - 0.5) * 0.9;
        let row = (k % 3) as f32;
        let y = -0.3 + 0.3 * row + along * slant.tan() + (h(k, 9) - 0.5) * 0.08;
        let size = 0.09 + 0.1 * h(k, 10);
        let out = 0.14 + size * 0.3;
        let e = prop(
            c,
            "ore lump",
            Transform::from_xyz(f64::from(along), f64::from(y), f64::from(out))
                .with_rotation(Quat::from_rotation_y(h(k, 11) * 6.0)),
            Shape::Rock {
                size: [size * 1.2, size, size * 0.9],
                seed: k,
                detail: 2,
            },
            metal,
        );
        c.entity(e).insert((ChildOf(seam), Nugget { out }));
    }
    seam
}

/// Seams kept in step with their gatherables (`Update`): a fresh mining throws chips and tells
/// the story; the lumps sink while it is mined out and come back when it has grown again.
pub fn run(world: &mut World) {
    let dt = world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.delta_secs().max(0.0));
    let now = engine_rpg::reputation::game_hours(world);
    let seams: Vec<(Entity, OreVein, Gatherable, Transform)> = {
        let mut q = world.query::<(Entity, &OreVein, &Gatherable, &Transform)>();
        q.iter(world)
            .map(|(e, v, g, t)| (e, v.clone(), g.clone(), *t))
            .collect()
    };
    for (e, v, g, t) in seams {
        let ready = g.ready(now);
        let mut nv = v.clone();
        match v.seen {
            None => nv.seen = Some(g.taken_h),
            Some(seen) if seen != g.taken_h => {
                nv.seen = Some(g.taken_h);
                chips(world, e, &t);
                let hero = crate::flow::hero(world);
                world.write_message(engine::world::StoryEvent {
                    kind: "ore_struck".into(),
                    actor: hero,
                    target: Some(e),
                    item: v.ore.clone(),
                    place: v.place.clone(),
                    amount: 1.0,
                });
            }
            _ => {}
        }
        if ready != v.shown {
            nv.shown = ready;
            let lumps: Vec<(Entity, Nugget)> = {
                let mut q = world.query::<(Entity, &Nugget, &ChildOf)>();
                q.iter(world)
                    .filter(|(_, _, c)| c.parent() == e)
                    .map(|(n, k, _)| (n, *k))
                    .collect()
            };
            for (n, k) in lumps {
                if let Some(mut lt) = world.get_mut::<Transform>(n) {
                    lt.translation.z = f64::from(if ready { k.out } else { k.out - SUNK_M });
                }
            }
        }
        if nv != v
            && let Some(mut c) = world.get_mut::<OreVein>(e)
        {
            *c = nv;
        }
        if let Some(mut i) = world.get_mut::<Interactable>(e)
            && i.enabled != ready
        {
            i.enabled = ready;
        }
    }
    // Chips lie a while, then go.
    let gone: Vec<Entity> = {
        let mut q = world.query::<(Entity, &mut Chip)>();
        q.iter_mut(world)
            .filter_map(|(e, mut c)| {
                c.left -= dt;
                (c.left <= 0.0).then_some(e)
            })
            .collect()
    };
    for e in gone {
        world.despawn(e);
    }
}

/// Chips of rock off seam `e` (at `t`), thrown out from its face to fall to the floor.
fn chips(world: &mut World, e: Entity, t: &Transform) {
    let (rock, _) = world
        .get::<OreVein>(e)
        .map(|v| looks(&v.ore))
        .unwrap_or_else(|| looks(""));
    let out = t.rotation * Vec3::Z;
    let side = t.rotation * Vec3::X;
    let seed = e.to_bits();
    let mut queue = bevy_ecs::world::CommandQueue::default();
    {
        let mut c = Commands::new(&mut queue, world);
        for k in 0..7u32 {
            let r = |n: u32| h01("chip", k.wrapping_add(seed as u32), n);
            let size = 0.05 + 0.07 * r(1);
            let at = t.translation
                + (out * (0.35 + 0.1 * r(2)) + side * ((r(3) - 0.5) * 0.8)).as_dvec3()
                + DVec3::Y * f64::from((r(4) - 0.5) * 0.5);
            let v = out * (1.2 + 1.6 * r(5)) + side * ((r(6) - 0.5) * 1.6) + Vec3::Y * (0.6 * r(7));
            let chip = prop(
                &mut c,
                "ore chip",
                Transform::from_translation(at)
                    .with_rotation(Quat::from_rotation_y(r(8) * 6.0) * Quat::from_rotation_x(r(9))),
                Shape::Rock {
                    size: [size * 1.3, size, size],
                    seed: k,
                    detail: 1,
                },
                rock,
            );
            c.entity(chip).insert((
                RigidBody::dynamic().with_mass(0.4),
                Collider::sphere(size * 0.5),
                Velocity {
                    linear: v,
                    angular: Vec3::new(r(10) - 0.5, r(11) - 0.5, r(12) - 0.5) * 8.0,
                },
                Chip { left: CHIP_S },
            ));
        }
    }
    queue.apply(world);
}

pub fn register(app: &mut App) {
    app.add_systems(Update, run);
}
