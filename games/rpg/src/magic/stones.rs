//! Weaving stones (magic round 23, engine-design/magic/round-23-plan.md): where the player
//! weaves spells of their own.
//!
//! A ring of old standing stones in the open country, a table stone in its middle with a
//! bronze ring let into it and a crystal that hangs over the ring, turning. "Weave a spell"
//! (E) at the table opens the Spellcrafter ([`super::weave`]). While someone weaves, a straw
//! man stands on a round hearth of flags six metres off and the crystal throws the design at
//! it every few seconds (`engine_magic::crafter`: the table is its [`Altar`]); the crystal,
//! its light and the ring glow in the colour of what is being woven.
//!
//! The first ring stands on the rise east of Ostrow farm, past the fold. No quest opens it:
//! what the hero has learnt is the gate (Oblivion's seven quests before its first altar is
//! the mistake every reader of its guides names). `game.weaving_stones {at, yaw_deg}` raises
//! another.
//!
//! The straw man stands on flags because a spell lights grass only where it strikes open
//! ground, and a design with fire in it is thrown at it for minutes on end.

use engine::prelude::*;
use engine::render::{MaterialPreset, MeshRenderer, PointLight, Shape, StandardMaterial};
use engine::world::interact::Interactable;
use engine::world::physics::{Collider, RigidBody};
use engine_magic::crafter::{Altar, AltarGlow, IDLE_GLOW, crystal_caster};
use engine_magic::demo::art::{HallTarget, spawn_dummy};
use serde_json::{Value, json};

use crate::stage::{Site, mat};

/// The first ring's table stone, in the farm's frame: on the rise east of the fold, clear of
/// the flock's pasture and of the wolves' way from the woods.
pub const FIRST: DVec3 = DVec3::new(52.0, 0.0, 6.0);
/// The ring's radius, m.
pub const RING_M: f64 = 7.4;
/// Where the straw man stands, in the ring's frame: the weaver stands on the table's +Z side
/// and looks toward -Z.
pub const STRAW_MAN: DVec3 = DVec3::new(0.0, 0.0, -6.0);
/// The crystal, over the table, in the table's frame.
pub const CRYSTAL: Vec3 = Vec3::new(0.0, 1.62, 0.0);
/// The crystal's light at rest, lm: a glimmer to find the ring by at night.
pub const CRYSTAL_LM: f32 = 900.0;
/// The hearth of flags the straw man stands on: its radius, m.
const HEARTH_M: f32 = 2.5;
/// Frames the ring waits for the ground to answer under it before it stands on the site's own
/// height (the Valley's landscape comes a moment after the game).
const SEAT_WAIT: u32 = 600;
/// The crystal turns this fast, rad/s, and bobs this far, m.
const TURN: f32 = 0.5;
const BOB_M: f32 = 0.035;

/// The standing stones: the angle round the ring from the entrance (degrees; the entrance is
/// at 0, on the weaver's side), width, height, thickness (m) and a lean (degrees). The two at
/// the back carry a lintel.
const RING: [(f64, f32, f32, f32, f32); 9] = [
    (42.0, 1.05, 2.5, 0.6, 3.0),
    (80.0, 0.9, 3.1, 0.55, -2.0),
    (118.0, 1.2, 2.7, 0.7, 4.0),
    (167.0, 1.1, 3.5, 0.75, 0.0),
    (193.0, 1.15, 3.5, 0.7, 0.0),
    (236.0, 1.0, 2.9, 0.6, -4.0),
    (278.0, 1.25, 2.4, 0.65, 2.0),
    (318.0, 0.95, 3.0, 0.55, -3.0),
    // One has fallen, long ago: it lies outside the ring by the entrance.
    (16.0, 1.0, 2.8, 0.6, 90.0),
];

/// A ring of weaving stones: on its table stone (the crafter's altar).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct WeavingStones {
    /// The table's foot on the ground, in the world.
    pub at: DVec3,
    /// The ring's turn about +Y, radians (0: the weaver looks toward -Z).
    pub yaw: f32,
}

/// The crystal's pieces: where they hang (the table's frame) and how far round they started.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Crystal {
    base: Vec3,
    flip: bool,
}

/// The first ring: asked for, and built once the ground answers.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct FirstRing {
    waited: u32,
    built: bool,
}

fn rock(tint: [f32; 3]) -> StandardMaterial {
    mat(MaterialPreset::Rock, tint).with_roughness(0.92)
}

/// The ground's height at world (x, z), where there is ground to ask.
fn ground_at(world: &World, x: f64, z: f64) -> Option<f64> {
    world
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.0.height(DVec3::new(x, 1000.0, z)))
}

/// A point of the ring's frame in the world, on the ground there (or on the ring's own height
/// where no ground answers).
fn place(world: &World, at: DVec3, yaw: f32, local: DVec3) -> DVec3 {
    let p = at + (Quat::from_rotation_y(yaw) * local.as_vec3()).as_dvec3();
    DVec3::new(p.x, ground_at(world, p.x, p.z).unwrap_or(at.y), p.z)
}

/// Raises a ring with its table stone's foot at `at` (world; its height is the ground's),
/// turned `yaw` radians. Returns the table: the crafter's altar.
pub fn raise(world: &mut World, at: DVec3, yaw: f32) -> Entity {
    let at = DVec3::new(at.x, ground_at(world, at.x, at.z).unwrap_or(at.y), at.z);
    let turn = Quat::from_rotation_y(yaw);
    // Everything's place on the ground, before the commands borrow the world.
    let ring: Vec<(DVec3, f64, [f32; 3], f32)> = RING
        .iter()
        .map(|&(deg, w, h, t, lean)| {
            let a = deg.to_radians();
            let fallen = lean.abs() > 45.0;
            // The fallen one lies a little outside the ring.
            let r = if fallen { RING_M + 1.6 } else { RING_M };
            let p = place(world, at, yaw, DVec3::new(a.sin() * r, 0.0, a.cos() * r));
            (p, a, [w, h, t], lean)
        })
        .collect();
    let straw_at = place(world, at, yaw, STRAW_MAN);
    let mut queue = bevy_ecs::world::CommandQueue::default();
    let table = {
        let mut commands = Commands::new(&mut queue, world);
        let c = &mut commands;
        let grey = rock([0.6, 0.59, 0.56]);
        let dark = rock([0.42, 0.41, 0.4]);
        // The straw man waits under the ground until someone weaves.
        let dummy = spawn_dummy(c, straw_at - DVec3::Y * 40.0, 0, false, false);
        c.entity(dummy)
            .insert(Name::new("Weaving stones' straw man"))
            .remove::<HallTarget>();
        let table = c
            .spawn((
                Name::new("Weaving stones' table"),
                Transform::from_translation(at).with_rotation(turn),
                WeavingStones { at, yaw },
                Altar {
                    dummy: Some(dummy),
                    stand: straw_at,
                },
                crystal_caster(CRYSTAL),
                Interactable::new("Weave a spell")
                    .reach(2.4)
                    .at(Vec3::new(0.0, 1.0, 0.75)),
                RigidBody::fixed(),
                Collider::cuboid(Vec3::new(0.95, 0.52, 0.52)),
            ))
            .id();
        let piece =
            |c: &mut Commands, name: &str, t: Transform, shape: Shape, m: StandardMaterial| {
                c.spawn((
                    Name::new(name.to_string()),
                    t,
                    MeshRenderer::new(shape, m),
                    ChildOf(table),
                ))
                .id()
            };
        // Two foot stones and the slab across them.
        for x in [-0.62f32, 0.62] {
            piece(
                c,
                "Weaving stones' table foot",
                Transform::from_xyz(f64::from(x), 0.3, 0.0),
                Shape::Rock {
                    size: [0.5, 0.78, 0.85],
                    seed: if x < 0.0 { 311 } else { 312 },
                    detail: 0,
                },
                dark,
            );
        }
        piece(
            c,
            "Weaving stones' table slab",
            Transform::from_xyz(0.0, 0.84, 0.0),
            Shape::Rock {
                size: [2.0, 0.42, 1.1],
                seed: 313,
                detail: 0,
            },
            grey,
        );
        // The bronze ring let into the slab, and a second inside it that glows with the weave.
        let bronze = StandardMaterial::default()
            .with_tint(0.5, 0.36, 0.18)
            .with_metallic(1.0)
            .with_roughness(0.42);
        piece(
            c,
            "Weaving stones' bronze ring",
            Transform::from_xyz(0.0, 1.045, 0.0),
            Shape::Torus {
                radius: 0.3,
                tube: 0.022,
                segments: 48,
            },
            bronze,
        );
        let lit = |strength: f32| {
            StandardMaterial::default()
                .with_tint(IDLE_GLOW[0] * 0.3, IDLE_GLOW[1] * 0.3, IDLE_GLOW[2] * 0.3)
                .with_roughness(0.15)
                .with_emissive(IDLE_GLOW, strength)
        };
        let inner = piece(
            c,
            "Weaving stones' lit ring",
            Transform::from_xyz(0.0, 1.04, 0.0),
            Shape::Torus {
                radius: 0.22,
                tube: 0.008,
                segments: 48,
            },
            lit(3.0),
        );
        c.entity(inner).insert(AltarGlow {
            altar: table,
            strength: 3.0,
        });
        // The crystal: two six-sided cones, point up and point down.
        for (flip, h) in [(false, 0.38f32), (true, 0.22)] {
            let base = CRYSTAL + Vec3::Y * if flip { -h * 0.5 } else { h * 0.5 };
            let rot = if flip {
                Quat::from_rotation_x(std::f32::consts::PI)
            } else {
                Quat::IDENTITY
            };
            let e = piece(
                c,
                "Weaving stones' crystal",
                Transform::from_translation(base.as_dvec3()).with_rotation(rot),
                Shape::Cone {
                    radius: 0.13,
                    height: h,
                    segments: 6,
                },
                lit(6.0),
            );
            c.entity(e).insert((
                Crystal { base, flip },
                AltarGlow {
                    altar: table,
                    strength: 6.0,
                },
            ));
        }
        c.spawn((
            Name::new("Weaving stones' light"),
            Transform::from_translation((CRYSTAL + Vec3::Y * 0.1).as_dvec3()),
            PointLight {
                color: IDLE_GLOW,
                intensity_lm: CRYSTAL_LM,
                range: 12.0,
                radius: 0.1,
            },
            AltarGlow {
                altar: table,
                strength: CRYSTAL_LM,
            },
            ChildOf(table),
        ));
        // The ring. Each stone stands a hand deep in the ground, its broad face to the middle.
        for (k, &(p, a, [w, h, t], lean)) in ring.iter().enumerate() {
            let fallen = lean.abs() > 45.0;
            let face = turn * Quat::from_rotation_y(a as f32);
            let (center, rot, half) = if fallen {
                (
                    p + DVec3::Y * f64::from(t * 0.5 - 0.12),
                    face * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                    Vec3::new(w, t, h) * 0.5,
                )
            } else {
                (
                    p + DVec3::Y * f64::from(h * 0.5 - 0.25),
                    face * Quat::from_rotation_x(lean.to_radians()),
                    Vec3::new(w, h, t) * 0.5,
                )
            };
            c.spawn((
                Name::new(format!("Weaving stone {}", k + 1)),
                Transform::from_translation(center).with_rotation(rot),
                MeshRenderer::new(
                    Shape::Rock {
                        size: [w, h, t],
                        seed: 320 + k as u32,
                        detail: 0,
                    },
                    if k % 3 == 1 { dark } else { grey },
                ),
                RigidBody::fixed(),
                // (A fallen stone's box is the standing one's turned with it.)
                Collider::cuboid(if fallen {
                    Vec3::new(w, h, t) * 0.5
                } else {
                    half * Vec3::new(0.86, 1.0, 0.86)
                }),
            ));
        }
        // The lintel across the two at the back.
        let (a, b) = (ring[3], ring[4]);
        let mid = (a.0 + b.0) * 0.5;
        let top = f64::from(a.2[1].min(b.2[1])) - 0.25 + 0.24;
        let span = a.0.distance(b.0) as f32 + 1.0;
        let along = b.0 - a.0;
        let lintel_yaw = (-along.z).atan2(along.x) as f32;
        c.spawn((
            Name::new("Weaving stones' lintel"),
            Transform::from_translation(DVec3::new(mid.x, a.0.y.max(b.0.y) + top, mid.z))
                .with_rotation(Quat::from_rotation_y(lintel_yaw)),
            MeshRenderer::new(
                Shape::Rock {
                    size: [span, 0.55, 0.8],
                    seed: 331,
                    detail: 0,
                },
                grey,
            ),
            RigidBody::fixed(),
            Collider::cuboid(Vec3::new(span, 0.5, 0.74) * 0.5),
        ));
        // The hearth of flags the straw man stands on.
        c.spawn((
            Name::new("Weaving stones' hearth"),
            Transform::from_translation(straw_at + DVec3::Y * 0.03),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: HEARTH_M,
                    height: 0.14,
                    segments: 40,
                },
                mat(MaterialPreset::Cobblestone, [0.5, 0.48, 0.45]),
            ),
            RigidBody::fixed(),
            Collider::cuboid(Vec3::new(HEARTH_M * 0.9, 0.07, HEARTH_M * 0.9)),
        ));
        table
    };
    queue.apply(world);
    table
}

/// `Update`: raises the first ring once the game's site is known and the ground answers
/// under it (at once off the Valley).
pub fn raise_first(world: &mut World) {
    let state = world
        .get_resource::<FirstRing>()
        .copied()
        .unwrap_or_default();
    if state.built {
        return;
    }
    let Some(site) = world.get_resource::<Site>().copied() else {
        return;
    };
    let at = site.at(FIRST);
    let answered = ground_at(world, at.x, at.z).is_some();
    if !answered && site.valley && state.waited < SEAT_WAIT {
        world.insert_resource(FirstRing {
            waited: state.waited + 1,
            built: false,
        });
        return;
    }
    raise(world, at, 0.0);
    world.insert_resource(FirstRing {
        waited: state.waited,
        built: true,
    });
}

/// `Update`: the crystals turn and bob.
pub fn turn_crystals(time: Res<Time>, mut q: Query<(&Crystal, &mut Transform)>) {
    let t = time.elapsed_secs();
    for (c, mut tf) in &mut q {
        let spin = Quat::from_rotation_y(t * TURN);
        tf.rotation = if c.flip {
            spin * Quat::from_rotation_x(std::f32::consts::PI)
        } else {
            spin
        };
        tf.translation = (c.base + Vec3::Y * (t * 0.9).sin() * BOB_M).as_dvec3();
    }
}

/// The nearest ring's table to `p` (world), and how far it is, m.
pub fn nearest(world: &mut World, p: DVec3) -> Option<(Entity, WeavingStones, f64)> {
    let mut q = world.query::<(Entity, &WeavingStones)>();
    q.iter(world)
        .map(|(e, s)| (e, *s, s.at.distance(p)))
        .min_by(|a, b| a.2.total_cmp(&b.2))
}

/// The game as it was before the stones (the `--spells-plain` film): the first ring is not
/// raised.
pub fn leave_out(app: &mut App) {
    app.insert_resource(FirstRing {
        waited: 0,
        built: true,
    });
}

pub fn register(app: &mut App) {
    app.init_resource::<FirstRing>()
        .add_systems(Update, (raise_first, turn_crystals));
    app.register_api(
        "game.weaving_stones",
        "Weaving stones, where the player weaves spells of their own. With `at` [x, z] (the \
         farm's frame) raises a ring there, turned `yaw_deg`; without, lists the rings (the \
         table's id, where it stands, how far from the player).",
        r#"{"at": [52.0, 6.0], "yaw_deg": 0}"#,
        |world, args| {
            if let Some(a) = args.get("at").and_then(Value::as_array) {
                let (Some(x), Some(z)) = (
                    a.first().and_then(Value::as_f64),
                    a.get(1).and_then(Value::as_f64),
                ) else {
                    return Err("\"at\" is [x, z] in the farm's frame".into());
                };
                let site = world.get_resource::<Site>().copied().unwrap_or_default();
                let yaw = args.get("yaw_deg").and_then(Value::as_f64).unwrap_or(0.0) as f32;
                let table = raise(world, site.at(DVec3::new(x, 0.0, z)), yaw.to_radians());
                return Ok(json!({"ok": true, "table": table.to_bits()}));
            }
            let here = crate::flow::hero(world)
                .and_then(|h| world.get::<GlobalTransform>(h).map(|t| t.translation()));
            let mut q = world.query::<(Entity, &WeavingStones)>();
            let rings: Vec<Value> = q
                .iter(world)
                .map(|(e, s)| {
                    json!({
                        "table": e.to_bits(),
                        "at": [s.at.x, s.at.y, s.at.z],
                        "yaw_deg": s.yaw.to_degrees(),
                        "m": here.map(|h| (h.distance(s.at) * 10.0).round() / 10.0),
                    })
                })
                .collect();
            Ok(json!({"rings": rings}))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ring_leaves_the_way_in_and_the_line_of_fire_open() {
        // No stone within 30 degrees of the entrance but the fallen one outside the ring, and
        // none between the table and the straw man.
        for &(deg, w, _, _, lean) in &RING {
            let fallen = lean.abs() > 45.0;
            if !fallen {
                assert!(
                    (35.0..=325.0).contains(&deg),
                    "a stone in the way in at {deg}"
                );
            }
            let a = deg.to_radians();
            let (x, z) = (a.sin() * RING_M, a.cos() * RING_M);
            // The line of fire runs from the table to the straw man along -Z.
            let near_line = x.abs() < f64::from(w) && (STRAW_MAN.z - 1.0..0.0).contains(&z);
            assert!(!near_line, "a stone in the line of fire at {deg}");
        }
        assert!(
            STRAW_MAN.length() < RING_M - 1.0,
            "the straw man stands inside the ring"
        );
    }

    #[test]
    fn the_first_ring_keeps_off_the_fold_and_the_pasture() {
        use crate::sheepfold::{FOLD, FOLD_HALF, PASTURE};
        let far = |c: DVec3, r: f64| FIRST.distance(c) > r + RING_M + 2.0;
        assert!(far(FOLD, FOLD_HALF[0].max(FOLD_HALF[1])));
        let pasture = FOLD + DVec3::new(f64::from(PASTURE[0]), 0.0, f64::from(PASTURE[1]));
        assert!(far(pasture, 13.0), "the flock grazes there");
    }
}
