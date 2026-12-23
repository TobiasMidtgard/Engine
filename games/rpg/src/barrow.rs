//! The Barrows of Ruthven (engine-design/rpg-gap-plan/dungeons-rpg.md; the wiki's
//! world/dungeons/barrows-of-ruthven.md): the Valley's second dungeon, levels 5 to 15, and the
//! first built to be explored, cleared and come back to (`engine_rpg::dungeons`).
//!
//! A long barrow on the lake flats south of the farm: a grassed mound 45 m long, its forecourt
//! of standing stones facing the farm (north), the stone door standing open. Inside:
//!
//! 1. **The Hall of Shields** ([`HALL`]): a stone passage hung with round shields, six alcoves
//!    of bones and a pressure plate that fires darts ([`engine_rpg::dungeons::Trap`]). Past the
//!    plate the hall's six soldiers rise from their bones.
//! 2. **The Kings' Rest** ([`REST`]): twelve stone beds, eleven shrouded kings and one empty
//!    bed, the families' grave goods, a cold blue light.
//! 3. **The Crown Room** ([`CROWN`]): round, the king's seat on a dais, the empty crown stand,
//!    the boss chest, and the Barrow King.
//! 4. **The back way** ([`BACK`]): a stone door in the Crown Room's west wall that opens only
//!    from inside, out through a stone-lined cutting to the mound's west side, by the robbed
//!    barrows.
//!
//! Outside stand three robbed barrows and the grave robbers' camp; the robbers come by night.
//!
//! **The Barrow King** (the wiki's boss page): he cannot be killed while he believes he is a
//! king: beaten down to [`KNEEL_AT`] he kneels, then rises with a third of his health. Told,
//! while he kneels, that his son sold the crown (Persuasion [`TRUTH_SKILL`]), his health halves
//! and he can die. Any crown set on his stand (a paper one will do) puts him and his soldiers
//! to sleep and clears the barrow. He calls up soldiers at three quarters, half and a quarter of
//! his health. He drops the Iron Circlet (or leaves it on the stand if he sleeps); while it is
//! worn, the dead of Ruthven don't attack.
//!
//! **Filling again** (`engine_rpg::dungeons::due_reset`): ten days away (thirty once cleared),
//! and on the way in the soldiers lie in their alcoves again, the urns and the robbers' pack are
//! full, the plate is armed and the back door is shut; the king does not come back.
//!
//! STAND-IN SITE: the real Barrows are in the Tollands; until that road is walked they stand
//! on the lake flats south of the farm. The bodies are the NPC module's stand-ins; the king's
//! words are the dungeon record's STAND-IN lines.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::core::math::{hash01, smoothstep};
use engine::prelude::*;
use engine::render::{MaterialPreset, Vertex};
use engine::world::animation::AnimationParams;
use engine::world::interact::{Interact, Interactable};
use engine::world::interior::{Indoors, Portal, PortalKind};
use engine::world::physics::{Collider, ColliderShape, RigidBody};
use engine::world::{DamageEvent, DamageKind, Died, MindEffect, MindKind, MoveIntent, Saved};
use engine_fire::rooms::{FireRoom, Lining};
use engine_npc::{NpcVitals, Spellbound};
use engine_rpg::dungeons::{self, Trap};
use engine_rpg::{Belongings, ItemContainer, RpgRecords, WorldItem};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use showcase::furniture::Kind;

use crate::builder::{Builder, FurnitureLook, flags};
use crate::flow::hero;
use crate::foes::FoeAs;
use crate::lamps::{CELLAR_LANTERN_LM, LitHours, lantern};
use crate::stage::{Site, block, mat, prop, stage_id};

/// The dungeon's record.
pub const ID: &str = "barrows_of_ruthven";
/// The mound's middle on the ground, in the farm's frame (world 128, -, -162: the lake flats
/// south of the farm, east of the river road). Its +Z faces the farm (north): the forecourt
/// and the door are at that end.
pub const BARROW: DVec3 = DVec3::new(3.0, 0.0, -127.0);
/// Its half size (x, z) with the forecourt, for the grass and trees.
pub const BARROW_HALF: [f64; 2] = [10.5, 27.0];
/// The half size (x, z) whose foes are the barrow's (with the robbed barrows and the camp),
/// before the foes' zone reach.
pub const BARROW_ZONE_HALF: [f64; 2] = [15.0, 22.0];
/// The outdoor place the quests name (the forecourt).
pub const BARROW_NAME: &str = "barrows_of_ruthven";
pub const ENTRY: &str = "barrow.entry";
pub const HALL: &str = "barrow.hall";
pub const REST: &str = "barrow.rest";
pub const CROWN: &str = "barrow.crown";
pub const BACK: &str = "barrow.back";
pub const BACK_DOOR: &str = "Barrow back door";
pub const CROWN_STAND: &str = "Ruthven crown stand";
pub const PLATE: &str = "Barrow pressure plate";
pub const KING: &str = "The Barrow King";
/// The king kneels at this share of his health while he believes.
pub const KNEEL_AT: f32 = 0.12;
/// How long he kneels, s.
const KNEEL_S: f64 = 7.0;
/// The Persuasion that tells him the truth (the wiki's Adept).
pub const TRUTH_SKILL: u32 = 50;
/// He calls up his soldiers at these shares of his health.
const SUMMON_AT: [f32; 3] = [0.75, 0.5, 0.25];
/// He wakes when someone comes this near, m.
const WAKE_M: f64 = 6.0;
/// The hall's soldiers rise when the player is past this z, the frame's (the plate's).
const RISE_Z: f64 = 10.6;
/// The grave robbers come to their camp by night when the player is this near, m.
const ROBBERS_M: f64 = 45.0;

/// The mound: its north edge (the facade's face), its south end, its half width, m.
const FACADE_Z: f32 = 19.0;
const MOUND_S: f32 = -26.0;
const MOUND_B: f32 = 9.5;
/// The rooms, in the frame: the hall's long sides and its far end, the rest's, the Crown
/// Room's middle (z) and radius, their heights.
const HALL_X: f64 = 1.6;
const HALL_N: f64 = 15.8;
const HALL_S: f64 = 2.4;
const HALL_H: f64 = 2.8;
const REST_X: f64 = 4.5;
const REST_N: f64 = 2.0;
const REST_S: f64 = -8.0;
const REST_H: f64 = 3.4;
const CROWN_Z: f64 = -14.5;
const CROWN_R: f64 = 4.2;
const CROWN_H: f64 = 3.4;
/// Where the back way comes out of the mound.
const BACK_X: f64 = -8.3;
/// The hall's alcoves (z), on both sides.
const ALCOVES: [f64; 3] = [13.0, 9.0, 5.0];
/// The camp and the robbed barrows (frame x, z; radius and height).
const CAMP: [f64; 2] = [-15.0, 12.0];
const ROBBED: [([f64; 2], f32, f32); 3] = [
    ([-18.0, -13.0], 4.5, 1.4),
    ([-20.0, 2.5], 3.8, 1.1),
    ([-15.5, -29.0], 4.2, 1.3),
];

fn drystone() -> StandardMaterial {
    mat(MaterialPreset::Rock, [0.56, 0.54, 0.5])
}

fn slab() -> StandardMaterial {
    mat(MaterialPreset::Rock, [0.44, 0.43, 0.41])
}

fn sarsen() -> StandardMaterial {
    mat(MaterialPreset::Rock, [0.66, 0.64, 0.58])
}

fn bone() -> StandardMaterial {
    StandardMaterial::hex(0xcfc4a8).with_roughness(0.85)
}

fn turf() -> StandardMaterial {
    mat(MaterialPreset::Grass, [0.62, 0.74, 0.46]).with_roughness(0.95)
}

fn cold_light() -> [f32; 3] {
    [0.45, 0.62, 1.0]
}

/// Everything the barrow built: moved together when it is seated on the ground.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarrowPart;

/// The barrow has been seated on the ground (at this height, m).
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct BarrowSeat(pub f64);

/// What has happened in the barrow since it last filled, and to its king. Saved, on the
/// barrow's own entity.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Barrow {
    /// The hall's soldiers have risen.
    pub risen: bool,
    /// The grave robbers came to their camp.
    pub robbers: bool,
    /// The king: "" on his seat, "awake", "kneeling", "told" (he no longer believes),
    /// "asleep" (crowned) or "dead".
    pub king: String,
    pub kneels: u32,
    /// How many times he has called up his soldiers (of [`SUMMON_AT`]).
    pub summons: u32,
    /// The crown set on his stand, if one was (an item id).
    pub crown: String,
    /// The Iron Circlet has come out (dropped, or left on the stand).
    pub circlet: bool,
    /// The back door has been opened from inside (it stays open to both sides).
    pub back_open: bool,
}

impl Barrow {
    /// He still believes he is a king (beaten down, he kneels instead of dying).
    pub fn believes(&self) -> bool {
        matches!(self.king.as_str(), "" | "awake" | "kneeling")
    }
}

/// One of the barrow's dead (the hall's soldiers, the ones the king calls up, the king).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct BarrowDead;

/// The Barrow King's body: when he gets up off his knee, and whether his health has been
/// halved since he was spawned (told the truth).
#[derive(Component, Debug, Clone, Copy, PartialEq, Default)]
pub struct BarrowKing {
    pub kneel_until: f64,
    pub halved: bool,
}

/// A grave robber at the camp.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraveRobber;

/// Calmed by the Iron Circlet.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pacified;

/// A container the barrow fills again (the urns, the robbers' pack).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refill;

/// An alcove's bones (hidden while its soldier is up).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bones;

/// The crown on the stand once one is set there.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CrownShown;

/// The barrow in the world, level at the site's ground (seated later by [`seat`]).
pub fn build(world: &mut World) {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let before: std::collections::HashSet<Entity> = world.query::<Entity>().iter(world).collect();
    let mut queue = bevy_ecs::world::CommandQueue::default();
    {
        let mut commands = Commands::new(&mut queue, world);
        let mut b = Builder::at(&mut commands, site.at(BARROW));
        rooms(&mut b);
        shell(&mut b);
        hall(&mut b);
        kings_rest(&mut b);
        crown_room(&mut b);
        back_way(&mut b);
        forecourt(&mut b);
        camp(&mut b);
        b.c.spawn((
            Name::new("barrow state"),
            Transform::from_translation(b.p(0.0, 0.0, 0.0)),
            Barrow::default(),
            stage_id("barrow state"),
            Saved,
        ));
        for (name, at) in [
            (BARROW_NAME, [0.0, 0.0, 23.0]),
            ("barrow.camp", [CAMP[0], 0.0, CAMP[1]]),
            ("barrow.robbed", [ROBBED[0].0[0] + 3.0, 0.0, ROBBED[0].0[1]]),
            ("barrow.back_way", [BACK_X - 2.0, 0.0, CROWN_Z]),
        ] {
            b.c.spawn((
                Name::new(name),
                Transform::from_translation(b.p(at[0], at[1], at[2])),
            ));
        }
    }
    queue.apply(world);
    let built: Vec<Entity> = world
        .query::<Entity>()
        .iter(world)
        .filter(|e| !before.contains(e))
        .collect();
    for e in built {
        world.entity_mut(e).insert(BarrowPart);
    }
}

/// The ground's height under a frame point (or the frame's own height without ground).
fn ground_at(world: &World, o: DVec3, x: f64, z: f64) -> Option<f64> {
    world
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.0.height(DVec3::new(o.x + x, 1000.0, o.z + z)))
}

/// Seats the barrow once: lifts it to the highest ground under its rooms (the floor slab goes
/// down into the ground), then raises the mound over them and the robbed barrows round it.
pub fn seat(world: &mut World) {
    if world.contains_resource::<BarrowSeat>() {
        return;
    }
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let o = site.at(BARROW);
    let mut h = f64::NEG_INFINITY;
    for x in [-5.0, -2.5, 0.0, 2.5, 5.0, BACK_X] {
        for z in [-19.0, -14.0, -9.0, -4.0, 1.0, 6.0, 11.0, 16.0, 19.0] {
            if let Some(g) = ground_at(world, o, x, z) {
                h = h.max(g);
            }
        }
    }
    let h = if h.is_finite() { h + 0.02 } else { o.y };
    let dy = h - o.y;
    if dy.abs() > 1e-6 {
        let mut q = world.query_filtered::<&mut Transform, (With<BarrowPart>, Without<ChildOf>)>();
        for mut t in q.iter_mut(world) {
            t.translation.y += dy;
        }
    }
    world.insert_resource(BarrowSeat(h));
    // The carved pieces go down at the seated height.
    let kits: Vec<(Entity, showcase::outbuilding::Kit)> = world
        .query_filtered::<(Entity, &mut crate::cave::DenKit), With<BarrowPart>>()
        .iter_mut(world)
        .filter_map(|(e, mut k)| k.0.take().map(|k| (e, k)))
        .collect();
    for (e, k) in kits {
        world
            .entity_mut(e)
            .remove::<crate::cave::DenKit>()
            .insert(showcase::cottage::Cottage {
                parts: k.finish(),
                look: showcase::cottage::CottageLook {
                    plaster: 0,
                    timber: 0,
                    roof: 0,
                    slate: false,
                },
            });
    }
    let at = DVec3::new(o.x, h, o.z);
    let (mesh, mut points, mut tris) = mound();
    // Land to NPC AI, not a block (the dead in its rooms would be thrown out of it), and its
    // turf in the world's ground for their feet outside.
    crate::cave::land_to_npcs(&mut points, &mut tris);
    spawn_surface(world, "barrow mound", at, mesh, points, tris, turf());
    let mut hills: Vec<crate::cave::Hill> = world
        .get_resource::<crate::cave::GroundHills>()
        .map(|g| g.0.iter().filter(|h| h.id != ID).cloned().collect())
        .unwrap_or_default();
    hills.push(crate::cave::Hill {
        id: ID,
        at,
        reach: f64::from(-MOUND_S) + 2.0,
        height: turf_over,
    });
    world.insert_resource(crate::cave::GroundHills(std::sync::Arc::new(hills)));
    spawn_drawn(world, "barrow facade", at, facade(), drystone());
    let mut grounds = Vec::new();
    for (i, (c, r, height)) in ROBBED.into_iter().enumerate() {
        // Each on its own ground (the lowest under it, its skirt reaching down).
        let g = [
            (0.0, 0.0),
            (r * 0.7, 0.0),
            (-r * 0.7, 0.0),
            (0.0, r * 0.7),
            (0.0, -r * 0.7),
        ]
        .into_iter()
        .filter_map(|(dx, dz)| ground_at(world, o, c[0] + f64::from(dx), c[1] + f64::from(dz)))
        .reduce(f64::min)
        .unwrap_or(h);
        grounds.push(g);
        let (mesh, points, tris) = robbed_mound(r, height, 0x4255_0000 + i as u64);
        spawn_surface(
            world,
            "barrow robbed mound",
            DVec3::new(o.x + c[0], g, o.z + c[1]),
            mesh,
            points,
            tris,
            turf(),
        );
        // Its fallen-in roof stones in the hollow.
        for k in 0..3u32 {
            let a = f64::from(k) * 2.1 + i as f64;
            let p = DVec3::new(
                o.x + c[0] + 0.7 * a.cos(),
                g + f64::from(height) * 0.3,
                o.z + c[1] + 0.7 * a.sin(),
            );
            world.spawn((
                Name::new("barrow fallen roof stone"),
                Transform::from_translation(p).with_rotation(Quat::from_rotation_y(a as f32)),
                MeshRenderer::new(
                    Shape::Rock {
                        size: [1.1, 0.35, 0.7],
                        seed: 4200 + k + 10 * i as u32,
                        detail: 3,
                    },
                    slab(),
                ),
                BarrowPart,
            ));
        }
    }
    world.insert_resource(RobbedGrounds(grounds));
}

/// The ground each robbed barrow stands on (world y, in [`ROBBED`]'s order), once seated.
#[derive(Resource, Clone, Debug, Default)]
struct RobbedGrounds(Vec<f64>);

/// Once the meadow's grass is on the mounds.
#[derive(Resource)]
struct Grassed;

/// The robbed barrow's turf over its own ground at (`dx`, `dz`) from its middle (as
/// [`robbed_mound`] lays it, without the roughness); none in the fallen-in hollow, where the
/// earth is bare, nor off its edge.
fn robbed_height(radius: f32, height: f32, seed: u64, dx: f32, dz: f32) -> Option<f32> {
    let a = dz.atan2(dx).rem_euclid(std::f32::consts::TAU);
    let wobble = 1.0 + 0.08 * (a * 3.0 + seed as f32).sin();
    let t = dx.hypot(dz) / (radius * wobble);
    if !(0.45..1.0).contains(&t) {
        return None;
    }
    let dome = height * (1.0 - t * t).max(0.0).powf(0.8);
    let hollow = height * 0.75 * (-(t / 0.38) * (t / 0.38)).exp();
    let y = dome - hollow;
    (y > 0.04).then_some(y)
}

/// Grows the Valley's meadow grass over the long mound and the robbed barrows once they are
/// seated (the meadow was laid on the land, under them), so their turf is grass like the
/// meadow round them, not bare green. Leaves the cutting of the back way bare.
fn grow_turf(world: &mut World) {
    if world.contains_resource::<Grassed>() {
        return;
    }
    let Some(grounds) = world.get_resource::<RobbedGrounds>().cloned() else {
        return;
    };
    let o = origin(world);
    let mut q = world.query_filtered::<&mut GrassField, With<showcase::Meadow>>();
    let Some(mut field) = q.iter_mut(world).next() else {
        return;
    };
    let long = |x: f64, z: f64| {
        let (lx, lz) = (x - o.x, z - o.z);
        let cutting = lx < -CROWN_R && (lz - CROWN_Z).abs() < 2.6;
        let h = mound_height(lx as f32, lz as f32);
        (h > 0.04 && !cutting).then(|| o.y + f64::from(h))
    };
    let pad = DVec2::splat(1.5);
    showcase::grass_over(
        &mut field,
        DVec2::new(o.x - f64::from(MOUND_B), o.z + f64::from(MOUND_S)) - pad,
        DVec2::new(o.x + f64::from(MOUND_B), o.z + f64::from(FACADE_Z)) + pad,
        long,
        0.85,
    );
    for (i, ((c, r, height), g)) in ROBBED.into_iter().zip(grounds.0).enumerate() {
        let mid = DVec2::new(o.x + c[0], o.z + c[1]);
        let seed = 0x4255_0000 + i as u64;
        let top = |x: f64, z: f64| {
            robbed_height(r, height, seed, (x - mid.x) as f32, (z - mid.y) as f32)
                .map(|y| g + f64::from(y))
        };
        let reach = DVec2::splat(f64::from(r) * 1.1);
        showcase::grass_over(&mut field, mid - reach, mid + reach, top, 0.8);
    }
    // The meadow grows back round the barrow, grazed short: its footprint cleared it to bare
    // ground with the other places'. The passage mouth, the back way's cutting and the
    // robbers' spoil stay bare.
    let [nx, nz] = field.resolution.map(|r| r as usize);
    if nx >= 2 && nz >= 2 && field.density.len() == nx * nz {
        let [sx, sz] = field.size.map(f64::from);
        let index =
            |w: f64, size: f64, n: usize| ((w / size + 0.5) * (n - 1) as f64).round() as i64;
        let [hx, hz] = BARROW_HALF;
        let spoil = [(2.9, 22.4, 1.5), (-4.0, 23.2, 1.2), (0.9, 24.6, 0.8)];
        let facade = f64::from(FACADE_Z);
        for j in index(o.z - hz, sz, nz).max(0)..=index(o.z + hz, sz, nz).min(nz as i64 - 1) {
            for i in index(o.x - hx, sx, nx).max(0)..=index(o.x + hx, sx, nx).min(nx as i64 - 1) {
                let x = (i as f64 / (nx - 1) as f64 - 0.5) * sx - o.x;
                let z = (j as f64 / (nz - 1) as f64 - 0.5) * sz - o.z;
                let mouth = x.abs() < 1.8 && z > facade - 1.0 && z < facade + 2.2;
                let cutting = x < -CROWN_R && (z - CROWN_Z).abs() < 2.8;
                let dug = spoil.iter().any(|(sx, sz, r)| (x - sx).hypot(z - sz) < *r);
                if mouth || cutting || dug || mound_height(x as f32, z as f32) > 0.04 {
                    continue;
                }
                let k = j * nx as i64 + i;
                field.density[k as usize] = field.density[k as usize].max(0.55);
            }
        }
    }
    world.insert_resource(Grassed);
}

/// A drawn surface with its collider (static triangles).
fn spawn_surface(
    world: &mut World,
    name: &str,
    at: DVec3,
    mesh: Mesh,
    points: Vec<Vec3>,
    tris: Vec<[u32; 3]>,
    material: StandardMaterial,
) {
    let e = spawn_drawn(world, name, at, mesh, material);
    world.entity_mut(e).insert((
        RigidBody::fixed(),
        Collider {
            shape: ColliderShape::TriMesh {
                vertices: points.into(),
                indices: tris.into(),
            },
            ..Default::default()
        },
    ));
}

/// A drawn mesh at `at` (without the renderer's assets, as in tests, only the entity).
fn spawn_drawn(
    world: &mut World,
    name: &str,
    at: DVec3,
    mesh: Mesh,
    material: StandardMaterial,
) -> Entity {
    let r = world
        .get_resource_mut::<Assets<Mesh>>()
        .map(|mut a| MeshRenderer::new(a.add(mesh), material));
    let mut e = world.spawn((
        Name::new(name.to_string()),
        Transform::from_translation(at),
        BarrowPart,
    ));
    if let Some(r) = r {
        e.insert(r);
    }
    e.id()
}

/// The mound's crest height and half width at `z` (the frame's): low at the facade, highest
/// just behind it, falling a little to the south, where it ends round.
fn ridge(z: f32) -> (f32, f32) {
    let body = if z > 15.0 {
        5.6 + (3.6 - 5.6) * smoothstep(15.0, FACADE_Z, z)
    } else {
        5.6 - (15.0 - z) * 0.012
    };
    if z < -18.0 {
        let t = ((z + 18.0) / (MOUND_S + 18.0)).clamp(0.0, 1.0);
        let r = (1.0 - t * t).max(0.0).sqrt();
        (body * r.sqrt(), MOUND_B * r)
    } else {
        (body, MOUND_B)
    }
}

/// The mound's height over the frame's ground at (`x`, `z`); below it (a skirt into the
/// ground) off its edge.
pub fn mound_height(x: f32, z: f32) -> f32 {
    if !(MOUND_S..=FACADE_Z).contains(&z) {
        return -0.5;
    }
    let (h, b) = ridge(z);
    if b < 1e-3 {
        return -0.5;
    }
    let u = (x / b).abs();
    if u >= 1.0 {
        -0.5
    } else {
        h * (1.0 - u * u).powf(0.75)
    }
}

/// The mound's turf for the world's ground (frame): none off it, nor over its rooms and
/// their walls, where a body stands on their stone (and NPC AI's paths find their floors).
fn turf_over(x: f32, z: f32) -> Option<f32> {
    let h = mound_height(x, z);
    (h > 0.0 && !over_rooms(f64::from(x), f64::from(z))).then_some(h)
}

/// Whether a frame point (x, z) is over the rooms in the mound, their walls and a margin.
fn over_rooms(x: f64, z: f64) -> bool {
    let m = 1.2;
    (x.abs() < HALL_X + 0.9 + m && (HALL_S - m..f64::from(FACADE_Z) + 0.5).contains(&z))
        || (x.abs() < REST_X + m && (REST_S - m..REST_N + m).contains(&z))
        || x.hypot(z - CROWN_Z) < CROWN_R + m
        || ((BACK_X - m..-CROWN_R + 0.5).contains(&x) && (z - CROWN_Z).abs() < 1.2 + m)
}

/// A surface from a grid of points (`rows` by `cols`, row after row), the cells whose middle
/// `keep` refuses left out, each point colored by `color`; every triangle faces up. Returns the
/// mesh and the collider's points and triangles.
fn grid_surface(
    pts: &[Vec3],
    rows: usize,
    cols: usize,
    keep: &dyn Fn(Vec3) -> bool,
    color: &dyn Fn(Vec3) -> [f32; 4],
) -> (Mesh, Vec<Vec3>, Vec<[u32; 3]>) {
    let mut tris: Vec<[u32; 3]> = Vec::new();
    let mut normals = vec![Vec3::ZERO; pts.len()];
    for r in 0..rows - 1 {
        for c in 0..cols - 1 {
            let i00 = (r * cols + c) as u32;
            let i01 = i00 + 1;
            let i10 = i00 + cols as u32;
            let i11 = i10 + 1;
            let mid = (pts[i00 as usize] + pts[i11 as usize]) * 0.5;
            if !keep(mid) {
                continue;
            }
            for [a, b, c] in [[i00, i10, i01], [i01, i10, i11]] {
                let (pa, pb, pc) = (pts[a as usize], pts[b as usize], pts[c as usize]);
                let mut n = (pb - pa).cross(pc - pa);
                if n.length_squared() < 1e-10 {
                    continue;
                }
                let t = if n.y < 0.0 {
                    n = -n;
                    [a, c, b]
                } else {
                    [a, b, c]
                };
                for i in t {
                    normals[i as usize] += n;
                }
                tris.push(t);
            }
        }
    }
    let vertices = pts
        .iter()
        .zip(&normals)
        .map(|(p, n)| Vertex {
            position: p.to_array(),
            normal: n.try_normalize().unwrap_or(Vec3::Y).to_array(),
            uv: [p.x * 0.25, p.z * 0.25],
            color: color(*p),
        })
        .collect();
    let indices = tris.iter().flatten().copied().collect();
    (Mesh::new(vertices, indices), pts.to_vec(), tris)
}

/// Turf colour: patchy, a little greener in the hollows and browner on the crest.
fn turf_color(p: Vec3, salt: u64) -> [f32; 4] {
    let n = hash01(
        (p.x * 0.8).floor() as i64,
        0,
        (p.z * 0.8).floor() as i64,
        salt,
    );
    let fine = hash01(
        (p.x * 3.0).floor() as i64,
        1,
        (p.z * 3.0).floor() as i64,
        salt,
    );
    let dry = smoothstep(3.0, 5.4, p.y) * 0.25;
    let v = 0.8 + 0.25 * n + 0.08 * fine;
    [
        v * (1.0 + dry * 0.6),
        v * (1.0 - dry * 0.15),
        v * (1.0 - dry),
        1.0,
    ]
}

/// The long mound over the rooms, in the frame: a grid along it (z) and across it (its share
/// of the half width), a skirt into the ground at its foot, the cutting of the back way left
/// open.
fn mound() -> (Mesh, Vec<Vec3>, Vec<[u32; 3]>) {
    let rows = 91;
    let across = 48;
    // Across: the skirt, the surface, the skirt.
    let us: Vec<f32> = std::iter::once(-1.06)
        .chain((0..=across).map(|i| -1.0 + 2.0 * i as f32 / across as f32))
        .chain(std::iter::once(1.06))
        .collect();
    let cols = us.len();
    let mut pts = Vec::with_capacity(rows * cols);
    for r in 0..rows {
        let z = MOUND_S + (FACADE_Z - MOUND_S) * r as f32 / (rows - 1) as f32;
        let (_, b) = ridge(z);
        for &u in &us {
            let x = u * b;
            let y = if u.abs() > 1.0 {
                -0.5
            } else {
                mound_height(x, z).max(0.0)
            };
            pts.push(Vec3::new(x, y, z));
        }
    }
    let keep = |m: Vec3| !(f64::from(m.x) < -7.1 && (f64::from(m.z) - CROWN_Z).abs() < 0.95 + 0.25);
    grid_surface(&pts, rows, cols, &keep, &|p| turf_color(p, 0x4255))
}

/// The mound's end behind the forecourt's stones: dry-stone walling from the ground to the
/// turf, the doorway left open. Faces +Z.
fn facade() -> Mesh {
    let (half_door, door_top) = (0.9f32, 2.3f32);
    let mut xs: Vec<f32> = Vec::new();
    let n = 20;
    for i in 0..=n {
        xs.push(-MOUND_B + (MOUND_B - half_door) * i as f32 / n as f32);
    }
    for i in 0..=n {
        xs.push(half_door + (MOUND_B - half_door) * i as f32 / n as f32);
    }
    let z = FACADE_Z;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut quad = |x0: f32, x1: f32, y0: [f32; 2], y1: [f32; 2]| {
        let base = vertices.len() as u32;
        for (x, y) in [(x0, y0[0]), (x1, y0[1]), (x1, y1[1]), (x0, y1[0])] {
            let shade = 0.82
                + 0.3
                    * hash01(
                        (x * 2.0).floor() as i64,
                        (y * 3.0).floor() as i64,
                        7,
                        0x4256,
                    );
            vertices.push(Vertex {
                position: [x, y, z],
                normal: [0.0, 0.0, 1.0],
                uv: [x * 0.5, y * 0.5],
                color: [shade, shade, shade, 1.0],
            });
        }
        indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    };
    let top = |x: f32| mound_height(x, z).max(0.0) + 0.04;
    for w in xs.windows(2) {
        let (x0, x1) = (w[0], w[1]);
        quad(x0, x1, [-0.4, -0.4], [top(x0), top(x1)]);
    }
    // Over the doorway.
    quad(
        -half_door,
        half_door,
        [door_top, door_top],
        [top(-half_door), top(half_door)],
    );
    Mesh::new(vertices, indices)
}

/// A robbed barrow: a low round mound, its roof fallen into a hollow in its middle, in its
/// own frame (its middle on its ground).
fn robbed_mound(radius: f32, height: f32, seed: u64) -> (Mesh, Vec<Vec3>, Vec<[u32; 3]>) {
    let rings = 14;
    let segs = 32;
    let mut pts = Vec::new();
    for i in 0..=rings + 1 {
        let skirt = i == rings + 1;
        let t = if skirt { 1.06 } else { i as f32 / rings as f32 };
        for j in 0..=segs {
            let a = j as f32 / segs as f32 * std::f32::consts::TAU;
            let wobble = 1.0 + 0.08 * (a * 3.0 + seed as f32).sin();
            let r = radius * t * wobble;
            let y = if skirt {
                -0.4
            } else {
                let dome = height * (1.0 - t * t).max(0.0).powf(0.8);
                let hollow = height * 0.75 * (-(t / 0.38) * (t / 0.38)).exp();
                let rough = 0.12 * hash01((a * 5.0) as i64, i as i64, 3, seed);
                (dome - hollow + rough * (1.0 - t)).max(-0.2)
            };
            pts.push(Vec3::new(r * a.cos(), y, r * a.sin()));
        }
    }
    let raw = |p: Vec3| {
        let mut c = turf_color(p, seed);
        // Bare earth where the roof fell in.
        let bare = 1.0 - smoothstep(0.25 * radius, 0.45 * radius, p.x.hypot(p.z));
        for (v, soil) in c.iter_mut().zip([0.55, 0.42, 0.3]) {
            *v = *v * (1.0 - bare) + soil * bare;
        }
        c
    };
    grid_surface(&pts, rings + 2, segs + 1, &|_| true, &raw)
}

fn stone_room() -> FireRoom {
    FireRoom {
        lining: Lining::Stone,
        lining_kg_m2: 0.0,
        pace: 3.0,
    }
}

/// The rooms (the Indoors module's), their openings to each other and to the outside.
fn rooms(b: &mut Builder) {
    let ev = -2.4;
    // How long each rings (the Audio module's reverb): the long hall and the round crown
    // room most.
    b.room_ringing(
        ENTRY,
        &[([-0.9, 0.0, HALL_N], [0.9, 2.3, FACADE_Z as f64])],
        stone_room(),
        -1.6,
        1.4,
    );
    let mut hall = vec![([-HALL_X, 0.0, HALL_S], [HALL_X, HALL_H, HALL_N])];
    for z in ALCOVES {
        for s in [-1.0, 1.0] {
            let (a, c) = (s * HALL_X, s * 2.5);
            hall.push(([a.min(c), 0.0, z - 0.7], [a.max(c), 2.0, z + 0.7]));
        }
    }
    b.room_ringing(HALL, &hall, stone_room(), ev, 2.4);
    b.room_ringing(
        REST,
        &[([-REST_X, 0.0, REST_S], [REST_X, REST_H, REST_N])],
        stone_room(),
        ev,
        1.8,
    );
    b.room_ringing(
        CROWN,
        &[
            (
                [-CROWN_R, 0.0, CROWN_Z - CROWN_R],
                [CROWN_R, CROWN_H, CROWN_Z + CROWN_R],
            ),
            ([-0.8, 0.0, CROWN_Z + CROWN_R], [0.8, 2.2, REST_S]),
        ],
        stone_room(),
        ev,
        2.6,
    );
    b.room_ringing(
        BACK,
        &[(
            [BACK_X, 0.0, CROWN_Z - 0.55],
            [-CROWN_R - 0.25, 2.0, CROWN_Z + 0.55],
        )],
        stone_room(),
        ev,
        1.2,
    );
    let opening = PortalKind::Opening;
    b.portal(
        "barrow doorway",
        [0.0, 1.15, FACADE_Z as f64],
        0.0,
        false,
        [0.9, 1.15],
        opening,
        1.0,
        ("", ENTRY),
    );
    b.portal(
        "barrow hall door",
        [0.0, 1.15, 16.0],
        0.0,
        false,
        [0.9, 1.15],
        opening,
        1.0,
        (ENTRY, HALL),
    );
    b.portal(
        "barrow hall arch",
        [0.0, 1.4, 2.2],
        0.0,
        false,
        [HALL_X as f32, 1.4],
        opening,
        1.0,
        (HALL, REST),
    );
    b.portal(
        "barrow crown passage",
        [0.0, 1.1, REST_S - 0.2],
        0.0,
        false,
        [0.8, 1.1],
        opening,
        1.0,
        (REST, CROWN),
    );
    b.portal(
        "barrow back way out",
        [BACK_X, 1.0, CROWN_Z],
        -90.0,
        false,
        [0.55, 1.0],
        opening,
        1.0,
        ("", BACK),
    );
    // The back door: a stone leaf, hinged, that only opens from inside ([`back_door`]).
    let (e, t) = b.portal(
        BACK_DOOR,
        [-CROWN_R - 0.25, 1.0, CROWN_Z],
        -90.0,
        false,
        [0.55, 1.0],
        PortalKind::Door,
        0.0,
        (BACK, CROWN),
    );
    b.c.entity(e).insert((stage_id(BACK_DOOR), Saved));
    crate::doors::hang(b.c, e, &t, Vec2::new(0.55, 1.0), 95.0, slab(), false);
}

/// The stone of the passages and chambers: floor, walls, roof slabs.
fn shell(b: &mut Builder) {
    // One floor of flags under it all, deep into the ground (the barrow is seated on the
    // highest ground under it).
    b.bx(
        "barrow floor",
        [-5.0, -0.8, -19.2],
        [5.0, 0.06, FACADE_Z as f64],
        flags(),
    );
    // The entry passage through the facade.
    for s in [-1.0f64, 1.0] {
        let (a, c) = (s * 0.9, s * 1.3);
        b.bx(
            "barrow entry wall",
            [a.min(c), 0.0, HALL_N],
            [a.max(c), 2.3, FACADE_Z as f64],
            drystone(),
        );
    }
    b.bx(
        "barrow entry lintel",
        [-1.3, 2.3, HALL_N],
        [1.3, 2.7, FACADE_Z as f64],
        slab(),
    );
    // The hall: its end walls, long walls (the alcoves cut in), roof.
    b.wall(
        "barrow hall end",
        2,
        HALL_N + 0.2,
        (-2.0, 2.0),
        (0.0, HALL_H),
        0.4,
        &[[-0.9, 0.9, 0.0, 2.3]],
        drystone(),
        None,
    );
    for s in [-1.0, 1.0] {
        let holes: Vec<[f64; 4]> = ALCOVES
            .iter()
            .map(|z| [z - 0.7, z + 0.7, 0.0, 2.0])
            .collect();
        b.wall(
            "barrow hall wall",
            0,
            s * (HALL_X + 0.2),
            (HALL_S, HALL_N + 0.4),
            (0.0, HALL_H),
            0.4,
            &holes,
            drystone(),
            None,
        );
        for z in ALCOVES {
            let (a, c) = (s * 2.5, s * 2.9);
            b.bx(
                "barrow alcove back",
                [a.min(c), 0.0, z - 0.9],
                [a.max(c), 2.4, z + 0.9],
                drystone(),
            );
            for (z0, z1) in [(z - 0.9, z - 0.7), (z + 0.7, z + 0.9)] {
                let (a, c) = (s * 2.0, s * 2.5);
                b.bx(
                    "barrow alcove side",
                    [a.min(c), 0.0, z0],
                    [a.max(c), 2.4, z1],
                    drystone(),
                );
            }
            let (a, c) = (s * 2.0, s * 2.9);
            b.bx(
                "barrow alcove roof",
                [a.min(c), 2.0, z - 0.9],
                [a.max(c), 2.4, z + 0.9],
                slab(),
            );
        }
    }
    b.bx(
        "barrow hall roof",
        [-2.0, HALL_H, HALL_S],
        [2.0, HALL_H + 0.4, HALL_N + 0.4],
        slab(),
    );
    // The Kings' Rest: its four walls (the hall's arch in the north, the passage on in the
    // south), its roof.
    b.wall(
        "barrow rest wall",
        2,
        REST_N + 0.2,
        (-REST_X - 0.4, REST_X + 0.4),
        (0.0, REST_H),
        0.4,
        &[[-HALL_X, HALL_X, 0.0, HALL_H]],
        drystone(),
        None,
    );
    b.wall(
        "barrow rest wall",
        2,
        REST_S - 0.2,
        (-REST_X - 0.4, REST_X + 0.4),
        (0.0, REST_H),
        0.4,
        &[[-0.8, 0.8, 0.0, 2.2]],
        drystone(),
        None,
    );
    for s in [-1.0, 1.0] {
        let (a, c) = (s * REST_X, s * (REST_X + 0.4));
        b.bx(
            "barrow rest wall",
            [a.min(c), 0.0, REST_S - 0.4],
            [a.max(c), REST_H, REST_N + 0.4],
            drystone(),
        );
    }
    b.bx(
        "barrow rest roof",
        [-REST_X - 0.4, REST_H, REST_S - 0.4],
        [REST_X + 0.4, REST_H + 0.4, REST_N + 0.4],
        slab(),
    );
    // The passage on to the Crown Room.
    let pass = (CROWN_Z + CROWN_R - 0.1, REST_S - 0.4);
    for s in [-1.0f64, 1.0] {
        let (a, c) = (s * 0.8, s * 1.2);
        b.bx(
            "barrow passage wall",
            [a.min(c), 0.0, pass.0],
            [a.max(c), 2.2, pass.1],
            drystone(),
        );
    }
    b.bx(
        "barrow passage roof",
        [-1.2, 2.2, pass.0],
        [1.2, 2.6, pass.1],
        slab(),
    );
}

/// A rough standing stone `size` across (x, up, z), its foot at `at`, turned and leant, solid.
#[allow(clippy::too_many_arguments)]
fn standing_stone(
    b: &mut Builder,
    name: &str,
    at: [f64; 3],
    size: [f32; 3],
    yaw_deg: f32,
    lean_deg: f32,
    seed: u32,
    m: StandardMaterial,
) -> Entity {
    let rot = b.turn()
        * Quat::from_rotation_y(yaw_deg.to_radians())
        * Quat::from_rotation_x(lean_deg.to_radians());
    let foot = b.p(at[0], at[1], at[2]);
    let centre = foot + (rot * Vec3::Y * (size[1] * 0.5)).as_dvec3();
    let detail = if size[1] > 1.5 { 4 } else { 3 };
    let e = prop(
        b.c,
        name,
        Transform::from_translation(centre).with_rotation(rot),
        Shape::Rock { size, seed, detail },
        m,
    );
    b.c.entity(e).insert((
        RigidBody::fixed(),
        Collider::cuboid(Vec3::new(size[0] * 0.4, size[1] * 0.48, size[2] * 0.4)),
    ));
    e
}

/// The Hall of Shields: shields on the walls, the alcoves' bones, the robbers' lanterns, the
/// plate and its dart holes.
fn hall(b: &mut Builder) {
    let paints = [0x6e2a22, 0x2c3e5a, 0x7a5a26, 0x3c4a2e];
    for (k, z) in [15.0, 11.0, 7.0, 3.2].into_iter().enumerate() {
        for (j, s) in [-1.0f64, 1.0].into_iter().enumerate() {
            let x = s * (HALL_X - 0.04);
            let paint = StandardMaterial::hex(paints[(k + 2 * j) % 4]).with_roughness(0.9);
            prop(
                b.c,
                "barrow shield",
                Transform::from_translation(b.p(x, 1.62, z))
                    .with_rotation(b.turn() * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                Shape::Cylinder {
                    radius: 0.36,
                    height: 0.05,
                    segments: 24,
                },
                paint,
            );
            prop(
                b.c,
                "barrow shield boss",
                Transform::from_translation(b.p(x - s * 0.04, 1.62, z)),
                Shape::Sphere {
                    radius: 0.08,
                    segments: 10,
                },
                crate::lamps::iron(),
            );
        }
    }
    // Bones in every alcove, a skull on each heap (hidden while their soldier is up).
    for (i, z) in ALCOVES.into_iter().enumerate() {
        for s in [-1.0f64, 1.0] {
            let x = s * 2.2;
            for k in 0..4u32 {
                let a = f64::from(k) * 1.7 + i as f64;
                let e = prop(
                    b.c,
                    "barrow bones",
                    Transform::from_translation(b.p(x + 0.18 * a.cos(), 0.1, z + 0.35 * a.sin()))
                        .with_rotation(Quat::from_rotation_y(a as f32)),
                    Shape::Capsule {
                        radius: 0.035,
                        height: 0.5,
                        segments: 6,
                    },
                    bone(),
                );
                b.c.entity(e).insert(Bones);
            }
            let skull = prop(
                b.c,
                "barrow skull",
                Transform::from_translation(b.p(x, 0.18, z)),
                Shape::Sphere {
                    radius: 0.11,
                    segments: 12,
                },
                bone(),
            );
            b.c.entity(skull).insert(Bones);
        }
    }
    // The robbers' lanterns on iron hooks driven into the walls, and one they left on the floor.
    for (x, z) in [(-1.0, 14.0), (1.0, 8.0), (-1.0, 4.0)] {
        let wall = x * (HALL_X - 0.02);
        let out = x * (HALL_X - 0.16);
        b.deco(
            "barrow lantern hook",
            [wall.min(out), 1.66, z - 0.015],
            [wall.max(out), 1.69, z + 0.015],
            crate::lamps::iron(),
        );
        b.lamp(
            "barrow hall lantern",
            lantern(CELLAR_LANTERN_LM),
            [x * (HALL_X - 0.15), 1.38, z],
            1.0,
            LitHours::always(),
        );
    }
    b.lamp(
        "barrow robbers' lantern",
        lantern(CELLAR_LANTERN_LM),
        [0.9, 0.06, 2.9],
        1.0,
        LitHours::always(),
    );
    // The plate: a flag a finger proud of the rest, and the holes its darts come from.
    let plate_z = RISE_Z - 0.1;
    b.deco(
        "barrow plate stone",
        [-0.42, 0.06, plate_z - 0.42],
        [0.42, 0.075, plate_z + 0.42],
        mat(MaterialPreset::Cobblestone, [0.46, 0.45, 0.43]),
    );
    for s in [-1.0, 1.0] {
        for dz in [-0.25, 0.0, 0.25] {
            let x = s * (HALL_X - 0.005);
            b.deco(
                "barrow dart hole",
                [x - 0.01, 1.17, plate_z + dz - 0.03],
                [x + 0.01, 1.23, plate_z + dz + 0.03],
                StandardMaterial::hex(0x0d0c0b),
            );
        }
    }
    b.c.spawn((
        Name::new(PLATE),
        Transform::from_translation(b.p(0.0, 0.08, plate_z)),
        Trap {
            dungeon: ID.into(),
            ..Default::default()
        },
        Interactable {
            enabled: false,
            ..Interactable::new("Disarm the pressure plate").reach(1.8)
        },
        stage_id(PLATE),
        Saved,
    ));
}

/// A container the barrow fills again: an urn, a pack.
fn urn(b: &mut Builder, name: &str, label: &str, list: &str, at: [f64; 3], owner: Option<&str>) {
    let e = prop(
        b.c,
        name,
        Transform::from_translation(b.p(at[0], at[1] + 0.3, at[2])),
        Shape::Sphere {
            radius: 0.3,
            segments: 16,
        },
        mat(MaterialPreset::Plaster, [0.48, 0.36, 0.26]).with_roughness(0.8),
    );
    let mut c = ItemContainer::with_loot(label, list);
    c.owner = owner.map(str::to_string);
    b.c.entity(e).insert((
        c,
        stage_id(name),
        Saved,
        Refill,
        RigidBody::fixed(),
        Collider::cuboid(Vec3::splat(0.27)),
    ));
}

/// The Kings' Rest: twelve stone beds, eleven shrouded kings and the empty bed, the grave
/// goods, the cold light.
fn kings_rest(b: &mut Builder) {
    use showcase::outbuilding as ob;
    use showcase::tombkit;
    let zs = [1.0, -0.5, -2.0, -3.5, -5.0, -6.5];
    // The kings, 1.8 m under their shrouds, the head toward the wall on the bier's middle.
    let len = 1.8f32;
    let mut k = ob::Kit::new();
    // Where a point of a king's shroud is in the room (`lx` across, `lz` toward the head).
    let on_king = |s: f64, z: f64, lx: f64, lz: f64| (s * 3.2 + s * lz, z - s * lx);
    for s in [-1.0f64, 1.0] {
        for (i, z) in zs.into_iter().enumerate() {
            let (a, c) = (s * 2.0, s * 4.4);
            // The bier's collider; it is drawn carved, below.
            let bier = b.bx(
                "barrow stone bier",
                [a.min(c), 0.0, z - 0.45],
                [a.max(c), 0.62, z + 0.45],
                slab(),
            );
            b.c.entity(bier).remove::<MeshRenderer>();
            let seed = i as u64 * 31 + u64::from(s > 0.0) * 7;
            let yaw = s as f32 * std::f32::consts::FRAC_PI_2;
            let (cx, cz) = ((s * 3.2) as f32, z as f32);
            k.place(ob::at(Vec3::new(cx, 0.0, cz), yaw), |k| {
                tombkit::bier(k, 2.4, 0.9, 0.62, seed)
            });
            let top = ob::at(Vec3::new(cx, 0.62, cz), yaw);
            // The king's own bed is the empty one: only the stone pillow where his head lay.
            if s > 0.0 && i == 3 {
                k.place(top, |k| tombkit::bier_pillow(k, len));
                continue;
            }
            // The oldest kings lie nearest the door, their linen the yellowest; every other
            // one has his sword laid on him.
            let age = 0.15 + 0.13 * i as f32;
            k.place(top, |k| {
                tombkit::shroud(k, len, age, seed);
                if (i + usize::from(s > 0.0)) % 2 == 0 {
                    tombkit::laid_sword(k, len);
                }
            });
        }
    }
    b.c.spawn((
        Name::new("barrow kings' rest"),
        Transform::from_translation(b.p(0.0, 0.0, 0.0)).with_rotation(b.turn()),
        crate::cave::DenKit(Some(k)),
    ));
    // Ruthven silver on three of the kings, laid on the shroud beside the hand; an urn of grave
    // goods in each north corner.
    for (n, (s, z)) in [(-1.0, -0.5), (1.0, 1.0), (-1.0, -5.0)]
        .into_iter()
        .enumerate()
    {
        let (lx, lz) = (0.3, 0.15);
        let (x, z) = on_king(s, z, lx, lz);
        let y = 0.62 + f64::from(tombkit::shroud_height(len, lx as f32, lz as f32));
        b.item(
            &format!("barrow silver {}", n + 1),
            "ruthven_silver",
            3,
            [x, y, z],
            25.0 * n as f32,
        );
    }
    let owner = Some("the families of Ruthven");
    urn(
        b,
        "barrow grave urn 1",
        "Grave urn",
        "grave_goods",
        [-REST_X + 0.45, 0.06, REST_N - 0.45],
        owner,
    );
    urn(
        b,
        "barrow grave urn 2",
        "Grave urn",
        "grave_goods",
        [REST_X - 0.45, 0.06, REST_N - 0.45],
        owner,
    );
    urn(
        b,
        "barrow grave urn 3",
        "Grave urn",
        "grave_goods",
        [-REST_X + 0.45, 0.06, REST_S + 0.45],
        owner,
    );
    b.light(
        "barrow grave light",
        [0.0, 3.0, -3.0],
        260.0,
        10.0,
        cold_light(),
    );
    b.light(
        "barrow grave light",
        [0.0, 2.2, 1.2],
        90.0,
        6.0,
        cold_light(),
    );
}

/// The Crown Room: a ring of stone, the dais with the king's seat, the empty crown stand, the
/// boss chest, the cold light.
fn crown_room(b: &mut Builder) {
    let segs = 16;
    let r = CROWN_R + 0.25;
    let len = (2.0 * r * (std::f64::consts::PI / segs as f64).tan() + 0.12) as f32;
    for k in 0..segs {
        // North: the passage; west: the back door.
        if k == 0 || k == 12 {
            continue;
        }
        let a = k as f64 * std::f64::consts::TAU / segs as f64;
        let c = b.p(r * a.sin(), CROWN_H * 0.5, CROWN_Z + r * a.cos());
        block(
            b.c,
            "barrow crown wall",
            c,
            [len, CROWN_H as f32, 0.5],
            b.yaw + a.to_degrees() as f32,
            drystone(),
        );
    }
    // The back door's frame in the west gap.
    let gap = len as f64 * 0.5;
    for (z0, z1) in [
        (CROWN_Z - gap, CROWN_Z - 0.55),
        (CROWN_Z + 0.55, CROWN_Z + gap),
    ] {
        b.bx(
            "barrow crown wall",
            [-CROWN_R - 0.5, 0.0, z0],
            [-CROWN_R, CROWN_H, z1],
            drystone(),
        );
    }
    b.bx(
        "barrow crown wall",
        [-CROWN_R - 0.5, 2.0, CROWN_Z - 0.55],
        [-CROWN_R, CROWN_H, CROWN_Z + 0.55],
        drystone(),
    );
    // Over the passage's mouth, up to the roof.
    b.bx(
        "barrow crown lintel",
        [-1.1, 2.2, CROWN_Z + CROWN_R - 0.2],
        [1.1, CROWN_H, CROWN_Z + CROWN_R + 0.35],
        drystone(),
    );
    b.bx(
        "barrow crown roof",
        [-CROWN_R - 0.6, CROWN_H, CROWN_Z - CROWN_R - 0.6],
        [CROWN_R + 0.6, CROWN_H + 0.4, CROWN_Z + CROWN_R + 0.2],
        slab(),
    );
    // The dais and the seat.
    let back = CROWN_Z - CROWN_R;
    b.bx(
        "barrow dais",
        [-2.2, 0.0, back + 0.2],
        [2.2, 0.41, back + 1.9],
        slab(),
    );
    b.bx(
        "barrow dais step",
        [-1.4, 0.0, back + 1.9],
        [1.4, 0.24, back + 2.3],
        slab(),
    );
    b.bx(
        "barrow king's seat",
        [-0.55, 0.41, back + 0.5],
        [0.55, 0.88, back + 1.1],
        drystone(),
    );
    b.bx(
        "barrow king's seat back",
        [-0.6, 0.41, back + 0.3],
        [0.6, 2.1, back + 0.55],
        drystone(),
    );
    // The crown stand: a stone post by the seat, its top hollowed for a crown.
    let stand_at = [1.55, 0.41, back + 1.2];
    let stand = prop(
        b.c,
        CROWN_STAND,
        Transform::from_translation(b.p(stand_at[0], stand_at[1] + 0.42, stand_at[2])),
        Shape::Cylinder {
            radius: 0.17,
            height: 0.84,
            segments: 16,
        },
        drystone(),
    );
    b.c.entity(stand).insert((
        RigidBody::fixed(),
        Collider::cuboid(Vec3::new(0.17, 0.42, 0.17)),
        Interactable {
            enabled: false,
            ..Interactable::new("Set a crown on the stand").reach(2.2)
        },
    ));
    let crown = prop(
        b.c,
        "barrow crown on the stand",
        Transform::from_translation(b.p(stand_at[0], stand_at[1] + 0.9, stand_at[2])),
        Shape::Torus {
            radius: 0.11,
            tube: 0.025,
            segments: 18,
        },
        StandardMaterial::hex(0xc9a24a)
            .with_metallic(0.8)
            .with_roughness(0.35),
    );
    b.c.entity(crown).insert(CrownShown);
    // The boss chest at the dais's foot.
    let chest = b.bx(
        "barrow king's chest",
        [-2.1, 0.06, back + 2.0],
        [-1.2, 0.62, back + 2.6],
        StandardMaterial::hex(0x2e2620).with_roughness(0.75),
    );
    b.c.entity(chest).insert((
        FurnitureLook {
            kind: Kind::Chest,
            size: Vec3::new(0.9, 0.56, 0.6),
            seed: 2,
        },
        ItemContainer::with_loot("The Barrow King's chest", "barrow_king_chest"),
        stage_id("barrow king's chest"),
        Saved,
    ));
    // The dead king's cold light, and its glints floating over the dais.
    b.light(
        "barrow cold light",
        [0.0, 2.9, CROWN_Z - 1.0],
        300.0,
        10.0,
        cold_light(),
    );
    b.light(
        "barrow cold light",
        [0.0, 1.6, back + 1.6],
        120.0,
        5.0,
        cold_light(),
    );
    let glint = StandardMaterial::hex(0x9fb8ff).with_emissive([0.5, 0.68, 1.0], 6.0);
    for k in 0..7u32 {
        let a = f64::from(k) * 0.9;
        prop(
            b.c,
            "barrow grave glint",
            Transform::from_translation(b.p(
                2.4 * a.sin(),
                1.4 + 0.5 * (f64::from(k) * 1.3).sin(),
                CROWN_Z - 0.5 + 2.2 * a.cos(),
            )),
            Shape::Sphere {
                radius: 0.025,
                segments: 6,
            },
            glint,
        );
    }
}

/// The back way: a low passage out through the mound's side, its cutting lined with stone
/// down to the turf, two stones and a lintel at its mouth.
fn back_way(b: &mut Builder) {
    let x0 = -CROWN_R - 0.5;
    for s in [-1.0, 1.0] {
        let (a, c) = (CROWN_Z + s * 0.55, CROWN_Z + s * 0.95);
        b.bx(
            "barrow back wall",
            [BACK_X, 0.0, a.min(c)],
            [x0, 2.0, a.max(c)],
            drystone(),
        );
        // The cutting's revetment, stepping down with the mound.
        for (xa, xb, h) in [
            (BACK_X - 0.4, BACK_X, 1.8),
            (BACK_X - 0.8, BACK_X - 0.4, 1.2),
            (BACK_X - 1.3, BACK_X - 0.8, 0.6),
        ] {
            b.bx(
                "barrow cutting wall",
                [xa, 0.0, a.min(c)],
                [xb, h, a.max(c)],
                drystone(),
            );
        }
    }
    b.bx(
        "barrow back roof",
        [BACK_X, 2.0, CROWN_Z - 0.95],
        [x0, 2.4, CROWN_Z + 0.95],
        slab(),
    );
    b.bx(
        "barrow back floor",
        [BACK_X - 1.3, -0.8, CROWN_Z - 0.95],
        [-5.0, 0.06, CROWN_Z + 0.95],
        flags(),
    );
    for (n, s) in [-1.0f64, 1.0].into_iter().enumerate() {
        standing_stone(
            b,
            "barrow back stone",
            [BACK_X - 0.2, 0.0, CROWN_Z + s * 1.2],
            [0.55, 2.3, 0.5],
            0.0,
            0.0,
            4300 + n as u32,
            sarsen(),
        );
    }
    let lintel = prop(
        b.c,
        "barrow back lintel",
        Transform::from_translation(b.p(BACK_X - 0.15, 2.5, CROWN_Z)),
        Shape::Rock {
            size: [0.8, 0.45, 3.2],
            seed: 4310,
            detail: 3,
        },
        sarsen(),
    );
    b.c.entity(lintel).insert((
        RigidBody::fixed(),
        Collider::cuboid(Vec3::new(0.35, 0.2, 1.5)),
    ));
}

/// The forecourt: a shallow arc of standing stones before the facade, the tallest pair at the
/// door with a lintel over, the stone door lying open, the robbers' heaped earth.
fn forecourt(b: &mut Builder) {
    let stones: [(f64, f32, f32); 6] = [
        (1.38, 3.4, 0.8),
        (2.95, 3.0, 1.0),
        (4.55, 2.5, 1.1),
        (6.1, 2.0, 1.0),
        (7.55, 1.5, 0.9),
        (8.85, 1.0, 0.8),
    ];
    for (i, (x, h, w)) in stones.into_iter().enumerate() {
        for (j, s) in [-1.0f64, 1.0].into_iter().enumerate() {
            let x = s * x;
            let z = f64::from(FACADE_Z) + 0.45 + 0.025 * x * x;
            let yaw = (0.05 * x).atan().to_degrees() as f32;
            standing_stone(
                b,
                "barrow forecourt stone",
                [x, -0.2, z],
                [w, h + 0.2, 0.7],
                -yaw,
                if i > 3 { s as f32 * 3.0 } else { 0.0 },
                4400 + (2 * i + j) as u32,
                sarsen(),
            );
        }
    }
    let lintel = prop(
        b.c,
        "barrow door lintel",
        Transform::from_translation(b.p(0.0, 3.5, f64::from(FACADE_Z) + 0.5)),
        Shape::Rock {
            size: [3.8, 0.6, 0.85],
            seed: 4420,
            detail: 4,
        },
        sarsen(),
    );
    b.c.entity(lintel).insert((
        RigidBody::fixed(),
        Collider::cuboid(Vec3::new(1.8, 0.28, 0.4)),
    ));
    // The door the robbers dragged out: a slab leaning on the west stones, scored.
    standing_stone(
        b,
        "barrow stone door",
        [-2.3, 0.0, f64::from(FACADE_Z) + 1.5],
        [1.5, 2.3, 0.3],
        14.0,
        -14.0,
        4421,
        slab(),
    );
    // What the robbers dug out of the passage, and a spade left in it.
    let mut k = showcase::outbuilding::Kit::new();
    for (x, z, w, h, yaw, seed) in [
        (2.9f32, 22.4f32, 2.4f32, 0.75f32, 0.3f32, 4430u64),
        (-4.0, 23.2, 1.9, 0.6, 1.2, 4431),
        (0.9, 24.6, 1.2, 0.35, 2.0, 4432),
    ] {
        k.place(showcase::outbuilding::at(Vec3::new(x, 0.0, z), yaw), |k| {
            showcase::campkit::spoil_heap(k, w, h, seed)
        });
    }
    k.place(
        showcase::outbuilding::at(Vec3::new(3.4, 0.25, 22.0), -std::f32::consts::FRAC_PI_2),
        |k| showcase::campkit::spade(k, 0.35, 4433),
    );
    b.c.spawn((
        Name::new("barrow robbers' spoil"),
        Transform::from_translation(b.p(0.0, 0.0, 0.0)).with_rotation(b.turn()),
        crate::cave::DenKit(Some(k)),
    ));
}

/// The grave robbers' camp west of the forecourt: a cold fire ring, their tent, their pack;
/// spades by the robbed barrows.
fn camp(b: &mut Builder) {
    use showcase::{campkit, outbuilding as ob, roomkit};
    let [cx, cz] = CAMP;
    let at = |x: f64, z: f64, yaw: f32| ob::at(Vec3::new(x as f32, 0.0, z as f32), yaw);
    let mut k = ob::Kit::new();
    // The fire pit, cold ash and charred ends, a pot hung over it from a pole tripod.
    k.place(at(cx, cz, 0.0), |k| {
        campkit::fire_pit(k, 0.6, 0x4500);
        campkit::tripod_pot(k, 1.35, 0.15, 0.8, 0x4501);
    });
    // A ridge tent of canvas, their bedrolls by the fire, the loot sacked by the tent.
    let (tx, tz) = (cx - 2.5, cz + 2.6);
    k.place(at(tx, tz, std::f32::consts::FRAC_PI_2), |k| {
        ob::ridge_tent(k, 2.3, 2.0, 1.45, 0x4502)
    });
    for (n, (x, z, yaw)) in [(-1.6, 0.9, 1.3f32), (1.9, -0.1, 0.2)]
        .into_iter()
        .enumerate()
    {
        let col = [Vec3::new(0.42, 0.33, 0.26), Vec3::new(0.34, 0.36, 0.3)][n];
        k.place(at(cx + x, cz + z, yaw), |k| {
            campkit::bedroll(k, 0.8, 0.13, col, 0x4510 + n as u64)
        });
    }
    for (n, (x, z, yaw)) in [(-1.2, 3.0, 0.4f32), (-0.8, 3.4, 1.9), (-1.5, 3.6, 2.8)]
        .into_iter()
        .enumerate()
    {
        k.place(at(cx + x, cz + z, yaw), |k| {
            roomkit::sack(k, 0.42, 0.55 - 0.08 * n as f32, 0x4520 + n as u64)
        });
    }
    k.place(at(cx + 2.1, cz + 1.9, 2.3), |k| campkit::pick(k, 0x4530));
    // At the robbed barrows, their spades stuck in the spoil they threw out.
    for (n, (x, z, yaw, lean)) in [(-14.2, -12.0, 0.6f32, 0.3f32), (-17.0, 5.6, -0.9, 0.5)]
        .into_iter()
        .enumerate()
    {
        k.place(at(x + 0.7, z + 0.3, yaw), |k| {
            campkit::spoil_heap(k, 1.4, 0.45, 0x4540 + n as u64)
        });
        k.place(at(x, z, yaw), |k| {
            campkit::spade(k, lean, 0x4550 + n as u64)
        });
    }
    b.c.spawn((
        Name::new("barrow robbers' camp"),
        Transform::from_translation(b.p(0.0, 0.0, 0.0)).with_rotation(b.turn()),
        crate::cave::DenKit(Some(k)),
    ));
    urn(
        b,
        "barrow robbers' pack",
        "Grave robbers' pack",
        "grave_robbers_pack",
        [cx + 1.2, 0.0, cz + 1.4],
        None,
    );
}

/// The barrow's frame origin in the world, on its seated ground.
pub fn origin(world: &World) -> DVec3 {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let mut o = site.at(BARROW);
    if let Some(s) = world.get_resource::<BarrowSeat>() {
        o.y = s.0;
    }
    o
}

/// A point of the barrow's frame in the world (on its seated ground).
pub fn point(world: &World, local: [f64; 3]) -> DVec3 {
    origin(world) + DVec3::new(local[0], local[1], local[2])
}

/// The barrow room a world point is in, if any.
fn room_of(world: &World, p: DVec3) -> Option<String> {
    world
        .get_resource::<Indoors>()
        .and_then(|i| i.room_at(p).map(|r| r.name.clone()))
        .filter(|n| n.starts_with("barrow."))
}

fn call(world: &mut World, api: &str, args: Value) -> Option<Value> {
    match engine::core::registry::call_api(world, api, args) {
        Ok(v) => Some(v),
        Err(e) => {
            tracing::debug!("barrow: {api}: {e}");
            None
        }
    }
}

fn say(world: &mut World, moment: &str) {
    let text = dungeons::line(world, ID, moment);
    // (No UI in a headless world: the toasts need its theme.)
    if !text.is_empty() && world.contains_resource::<engine_ui::Theme>() {
        engine_ui::toast::notify(
            world,
            engine_ui::toast::ToastKind::Info,
            "gilt_character",
            KING,
            &text,
            6.0,
        );
    }
}

/// Spawns one of the dead at a frame point, facing `face`: a skeleton warrior on the
/// bestiary's numbers (or the king), bone-pale.
fn raise(world: &mut World, name: &str, at: [f64; 3], face: [f64; 3], foe: &str) -> Option<Entity> {
    let p = point(world, [at[0], at[1] + 0.95, at[2]]);
    let f = point(world, face);
    let king = foe == "barrow_king";
    let v = call(
        world,
        "npc.spawn",
        json!({"position": [p.x, p.y, p.z],
               "skills": if king { "veteran" } else { "soldier" },
               "weapon": if king { "sword" } else { "sword_and_shield" },
               "faction": "enemy", "squad": 72, "name": name, "patrol_radius": 5.0,
               "face": [f.x, f.y, f.z]}),
    )?;
    let e = engine::core::registry::resolve_entity(world, &v["id"]).ok()?;
    world.entity_mut(e).insert((
        FoeAs(foe.to_string()),
        BarrowDead,
        engine_npc::visuals::StandIn {
            color: Some(if king { 0x5a6272 } else { 0xd8cfb8 }),
            plain: true,
        },
    ));
    Some(e)
}

fn attack(world: &mut World, ids: &[Entity], h: Entity) {
    if ids.is_empty() {
        return;
    }
    let ids: Vec<u64> = ids.iter().map(|e| e.to_bits()).collect();
    call(
        world,
        "npc.order",
        json!({"ids": ids, "order": {"attack": h.to_bits()}}),
    );
}

fn calm(world: &mut World, e: Entity, secs: f32) {
    world.write_message(MindEffect {
        target: e,
        kind: MindKind::Calm,
        secs,
        source: None,
    });
}

/// Ends a calm at once (the minds module keeps it in `Spellbound`).
fn wake(world: &mut World, e: Entity) {
    if let Some(mut s) = world.get_mut::<Spellbound>(e) {
        s.calm_until = 0.0;
    }
}

fn kneel_param(world: &mut World, e: Entity, on: bool) {
    let v = if on { 1.0 } else { 0.0 };
    match world.get_mut::<AnimationParams>(e) {
        Some(mut p) => p.set("surrender", v),
        None => {
            let mut p = AnimationParams::default();
            p.set("surrender", v);
            world.entity_mut(e).insert(p);
        }
    }
}

fn wears_circlet(world: &World, h: Entity) -> bool {
    world.get::<Belongings>(h).is_some_and(|b| {
        b.stacks
            .iter()
            .any(|s| s.item == "iron_circlet" && s.worn.is_some())
    })
}

fn state(world: &mut World) -> Option<(Entity, Barrow)> {
    let mut q = world.query::<(Entity, &Barrow)>();
    q.iter(world).next().map(|(e, b)| (e, b.clone()))
}

fn named(world: &mut World, name: &str) -> Option<Entity> {
    let mut q = world.query::<(Entity, &Name)>();
    q.iter(world)
        .find(|(_, n)| n.as_str() == name)
        .map(|(e, _)| e)
}

fn the_king(world: &mut World) -> Option<Entity> {
    let mut q = world.query_filtered::<Entity, With<BarrowKing>>();
    q.iter(world).next()
}

fn living(world: &World, e: Entity) -> bool {
    world.get::<NpcVitals>(e).is_some_and(|v| !v.downed)
}

fn now(world: &World) -> f64 {
    world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.elapsed_secs_f64())
}

/// The barrow fills again (ten days away; thirty cleared): the soldiers back in their
/// alcoves, the robbers gone, the urns and the pack full, the plate armed, the back door shut.
pub fn fill_again(world: &mut World, b: &mut Barrow) {
    b.risen = false;
    b.robbers = false;
    b.back_open = false;
    let gone: Vec<Entity> = {
        let mut q = world.query_filtered::<Entity, (
            Or<(With<BarrowDead>, With<GraveRobber>)>,
            Without<BarrowKing>,
        )>();
        q.iter(world).collect()
    };
    for e in gone {
        world.despawn(e);
    }
    let resets = {
        let h = hero(world);
        h.and_then(|h| world.get::<dungeons::Dungeons>(h).cloned())
            .and_then(|d| d.visits.get(ID).map(|v| v.resets))
            .unwrap_or(0)
    };
    let mut q = world.query_filtered::<(&mut ItemContainer, &Name), With<Refill>>();
    for (mut c, name) in q.iter_mut(world) {
        c.stacks.clear();
        c.chits = 0;
        c.rolled = false;
        c.seed = engine_rpg::loot::hash(name.as_str()) ^ u64::from(resets + 1).rotate_left(23);
    }
    let mut q = world.query::<&mut Trap>();
    for mut t in q.iter_mut(world) {
        if t.dungeon == ID {
            t.armed = true;
            t.found = false;
        }
    }
    if let Some(door) = named(world, BACK_DOOR)
        && let Some(mut p) = world.get_mut::<Portal>(door)
    {
        p.open = 0.0;
    }
    let mut q = world.query_filtered::<&mut MeshRenderer, With<Bones>>();
    for mut r in q.iter_mut(world) {
        r.visible = true;
    }
}

/// The barrow's going-on each frame (`Update`, exclusive): the player going in and out (and
/// the barrow filling again), the soldiers rising, the robbers coming, the plate, the king,
/// the crown, the circlet's peace and the back door.
pub fn run(
    world: &mut World,
    mut uses: Local<MessageCursor<Interact>>,
    mut deaths: Local<MessageCursor<Died>>,
) {
    let used: Vec<(Entity, Entity)> = world
        .get_resource::<Messages<Interact>>()
        .map(|m| uses.read(m).map(|u| (u.actor, u.target)).collect())
        .unwrap_or_default();
    let died: Vec<(Entity, DVec3)> = world
        .get_resource::<Messages<Died>>()
        .map(|m| deaths.read(m).map(|d| (d.entity, d.point)).collect())
        .unwrap_or_default();
    let (Some(h), Some((se, mut b))) = (hero(world), state(world)) else {
        return;
    };
    if !world.contains_resource::<BarrowSeat>() {
        return;
    }
    let before = b.clone();
    // The hero's transform is their body's middle, a little under a meter over their feet.
    let at = world
        .get::<Transform>(h)
        .map_or(DVec3::ZERO, |t| t.translation);
    let feet = at - DVec3::Y * 0.95;
    let room = room_of(world, at);
    let local = feet - origin(world);
    visit(world, h, room.is_some(), &mut b);
    rise(world, h, room.as_deref(), local, &mut b);
    robbers(world, at, &mut b);
    traps(world, h, feet, &used);
    king(world, h, at, &used, &died, &mut b);
    peace(world, h, &b);
    back_door(world, room.as_deref(), &mut b);
    if b != before
        && let Some(mut s) = world.get_mut::<Barrow>(se)
    {
        *s = b;
    }
}

/// In and out: the book's visit, the barrow filling again on the way in when it is due, the
/// king on his seat whenever the player is inside.
fn visit(world: &mut World, h: Entity, inside: bool, b: &mut Barrow) {
    let was = dungeons::inside(world, h, ID);
    if inside && !was {
        if dungeons::due_reset(world, h, ID) {
            fill_again(world, b);
            dungeons::mark_reset(world, h, ID);
        }
        if let Err(e) = dungeons::enter(world, h, ID) {
            tracing::warn!("barrow: {e}");
        }
    } else if !inside && was {
        dungeons::leave(world, h, ID);
    }
    if inside && b.king != "dead" && the_king(world).is_none() {
        spawn_king(world, h, b);
    }
}

fn spawn_king(world: &mut World, h: Entity, b: &mut Barrow) {
    let back = CROWN_Z - CROWN_R;
    let Some(k) = raise(
        world,
        KING,
        [0.0, 0.06, back + 2.6],
        [0.0, 1.0, CROWN_Z + 6.0],
        "barrow_king",
    ) else {
        return;
    };
    world.entity_mut(k).insert((
        BarrowKing::default(),
        Interactable {
            enabled: false,
            ..Interactable::new("Tell him his son sold the crown").reach(2.6)
        },
    ));
    match b.king.as_str() {
        "" | "asleep" => calm(world, k, 1.0e7),
        _ => {
            // Back after a load mid-fight: up and fighting (a kneel is over).
            if b.king == "kneeling" {
                b.king = "awake".into();
            }
            attack(world, &[k], h);
        }
    }
}

/// Past the plate, the hall's six soldiers rise from their bones (unless the player wears
/// the Iron Circlet, or the king sleeps).
fn rise(world: &mut World, h: Entity, room: Option<&str>, local: DVec3, b: &mut Barrow) {
    if b.risen || b.king == "asleep" || room != Some(HALL) || local.z > RISE_Z {
        return;
    }
    if wears_circlet(world, h) {
        return;
    }
    b.risen = true;
    let mut up = Vec::new();
    let mut n = 0;
    for z in ALCOVES {
        for s in [-1.0, 1.0] {
            n += 1;
            if let Some(e) = raise(
                world,
                &format!("Barrow soldier {n}"),
                [s * 2.15, 0.06, z],
                [0.0, 1.0, z],
                "skeleton_warrior",
            ) {
                up.push(e);
            }
        }
    }
    let mut q = world.query_filtered::<&mut MeshRenderer, With<Bones>>();
    for mut r in q.iter_mut(world) {
        r.visible = false;
    }
    attack(world, &up, h);
}

/// By night, near enough, the grave robbers are at their camp with a lantern.
fn robbers(world: &mut World, at: DVec3, b: &mut Barrow) {
    if b.robbers {
        return;
    }
    let hour = world
        .get_resource::<engine::world::GameClock>()
        .map_or(12.0, |c| c.hour());
    let night = !(6.0..20.5).contains(&hour);
    let camp = point(world, [CAMP[0], 0.0, CAMP[1]]);
    if !night || at.distance(camp) > ROBBERS_M {
        return;
    }
    b.robbers = true;
    for (i, (dx, dz)) in [(-1.2, -0.8), (1.0, -1.1)].into_iter().enumerate() {
        let p = point(world, [CAMP[0] + dx, 0.95, CAMP[1] + dz]);
        let v = call(
            world,
            "npc.spawn",
            json!({"position": [p.x, p.y, p.z], "skills": "rookie", "weapon": "sword",
                   "faction": "enemy", "squad": 73, "name": format!("Grave robber {}", i + 1),
                   "patrol_radius": 6.0, "face": [camp.x, camp.y, camp.z]}),
        );
        if let Some(v) = v
            && let Ok(e) = engine::core::registry::resolve_entity(world, &v["id"])
        {
            world.entity_mut(e).insert((
                FoeAs("grave_robber".into()),
                GraveRobber,
                engine_rpg::Opinion {
                    outlook: "bandits".into(),
                    faction: "bandit".into(),
                    place: ID.into(),
                    ..Default::default()
                },
            ));
        }
    }
    // Their hedge-witch, a robber who casts (the magic module's hexer), keeps back by the tent
    // and throws bolts while the two with swords close.
    let p = point(world, [CAMP[0] + 0.2, 0.95, CAMP[1] + 2.1]);
    if let Ok(e) =
        crate::magic::foes::spawn_hexer(world, p, camp, None, "Grave robbers' hexer", None)
    {
        world.entity_mut(e).insert((
            GraveRobber,
            engine_rpg::Opinion {
                outlook: "bandits".into(),
                faction: "bandit".into(),
                place: ID.into(),
                ..Default::default()
            },
        ));
    }
    let lamp_at = point(world, [CAMP[0] + 0.9, 0.0, CAMP[1] - 0.2]);
    world.spawn((
        Name::new("barrow robbers' camp lantern"),
        Transform::from_translation(lamp_at),
        lantern(220.0),
        crate::lamps::LampBody,
        LitHours::always(),
        GraveRobber,
    ));
}

/// The plate: seen by crouching near it, set off by stepping on it, disarmed by the use key
/// (a failed try sets it off).
fn traps(world: &mut World, h: Entity, feet: DVec3, used: &[(Entity, Entity)]) {
    let Some(plate) = named(world, PLATE) else {
        return;
    };
    let Some(trap) = world.get::<Trap>(plate).cloned() else {
        return;
    };
    let p = world
        .get::<Transform>(plate)
        .map_or(DVec3::ZERO, |t| t.translation);
    let mut armed = trap.armed;
    if armed {
        let crouched = world.get::<MoveIntent>(h).is_some_and(|m| m.crouch);
        if crouched && !trap.found && feet.distance(p) <= dungeons::TRAP_SEEN_M {
            dungeons::notice(world, h, plate);
        }
        let on = (feet.x - p.x).abs() < 0.42
            && (feet.z - p.z).abs() < 0.42
            && (feet.y - p.y).abs() < 0.4;
        let pressed = used.iter().any(|&(a, t)| a == h && t == plate);
        let set_off = if pressed {
            match dungeons::try_disarm(world, h, plate) {
                Ok(true) => false,
                Ok(false) => true,
                Err(_) => false,
            }
        } else {
            on
        };
        if set_off {
            spring(world, h, plate, feet);
        }
        armed = world.get::<Trap>(plate).is_some_and(|t| t.armed);
    }
    let found = world.get::<Trap>(plate).is_some_and(|t| t.found);
    if let Some(mut i) = world.get_mut::<Interactable>(plate) {
        let want = armed && found;
        if i.enabled != want {
            i.enabled = want;
        }
    }
}

/// The plate goes off on the player: darts from the walls, the dungeon's level in damage, and
/// three spent darts on the floor to pick up.
fn spring(world: &mut World, h: Entity, plate: Entity, feet: DVec3) {
    let level = engine_rpg::foes::zone_level(world, Some(h), ID);
    let damage = dungeons::dart_damage(level);
    world.write_message(DamageEvent {
        target: h,
        amount: damage,
        kind: DamageKind::Pierce,
        point: feet + DVec3::Y * 1.2,
        impulse: Vec3::ZERO,
        source: None,
    });
    dungeons::sprung(world, h, plate, damage);
    let p = world
        .get::<Transform>(plate)
        .map_or(feet, |t| t.translation);
    for k in 0..3 {
        let a = f64::from(k) * 2.2;
        world.spawn((
            Name::new("barrow spent dart"),
            Transform::from_translation(p + DVec3::new(0.5 * a.cos(), 0.0, 0.5 * a.sin())),
            WorldItem::new("barrow_dart", 1),
        ));
    }
}

/// The Barrow King: on his seat until someone comes near or strikes him; kneels while he
/// believes, rises again; told the truth or crowned; calls up his soldiers; dies.
fn king(
    world: &mut World,
    h: Entity,
    at: DVec3,
    used: &[(Entity, Entity)],
    died: &[(Entity, DVec3)],
    b: &mut Barrow,
) {
    let k = the_king(world);
    // The crown stand: a crown set on it puts him and his dead to sleep.
    if let Some(stand) = named(world, CROWN_STAND) {
        let open = |b: &Barrow| !matches!(b.king.as_str(), "dead" | "asleep");
        if used.iter().any(|&(a, t)| a == h && t == stand)
            && open(b)
            && let Some(item) = dungeons::a_crown(world, h)
        {
            crown_him(world, h, k, &item, b);
        }
        let crown = dungeons::a_crown(world, h);
        let verb = crown
            .as_ref()
            .and_then(|c| {
                world
                    .get_resource::<RpgRecords>()
                    .and_then(|r| r.items.get(c).map(|d| d.name.clone()))
            })
            .map(|n| format!("Set the {n} on the stand"));
        let enabled = crown.is_some() && open(b);
        if let Some(mut i) = world.get_mut::<Interactable>(stand) {
            if i.enabled != enabled {
                i.enabled = enabled;
            }
            if let Some(v) = verb
                && i.verb != v
            {
                i.verb = v;
            }
        }
    }
    let shown = !b.crown.is_empty();
    let mut q = world.query_filtered::<&mut MeshRenderer, With<CrownShown>>();
    for mut r in q.iter_mut(world) {
        if r.visible != shown {
            r.visible = shown;
        }
    }
    let Some(k) = k else {
        return;
    };
    // Dead: cleared (talked down first, or not), the circlet where he fell.
    if let Some(&(_, point)) = died.iter().find(|(e, _)| *e == k) {
        let how = if b.believes() { "killed" } else { "talked" };
        b.king = "dead".into();
        say(world, "slain");
        dungeons::clear(world, h, ID, how);
        if !b.circlet {
            b.circlet = true;
            world.spawn((
                Name::new("The Iron Circlet"),
                Transform::from_translation(point + DVec3::Y * 0.1),
                WorldItem::new("iron_circlet", 1),
            ));
        }
        world.entity_mut(k).remove::<BarrowKing>();
        return;
    }
    let (health, max, downed) = world
        .get::<NpcVitals>(k)
        .map_or((1.0, 1.0, false), |v| (v.health, v.max_health, v.downed));
    if downed || b.king == "asleep" {
        return;
    }
    let t = now(world);
    let kat = world.get::<Transform>(k).map_or(at, |t| t.translation);
    // Told the truth before a load: his health halves once his record's is on him.
    if b.king == "told"
        && world.get::<engine_rpg::foes::FoeLevel>(k).is_some()
        && world.get::<BarrowKing>(k).is_some_and(|s| !s.halved)
    {
        halve(world, k, 1.0);
    }
    match b.king.as_str() {
        "" => {
            // Struck (a blow also breaks his calm), or someone at his dais.
            let struck = health < max * 0.999;
            if struck || at.distance(kat) <= WAKE_M {
                b.king = "awake".into();
                wake(world, k);
                say(world, "wake");
                attack(world, &[k], h);
            }
        }
        "kneeling" => {
            let until = world.get::<BarrowKing>(k).map_or(0.0, |s| s.kneel_until);
            let told = used.iter().any(|&(a, e)| a == h && e == k);
            if told {
                if dungeons::persuade(world, h, TRUTH_SKILL, "the Barrow King") {
                    b.king = "told".into();
                    say(world, "truth_yes");
                    halve(world, k, 1.0 / 3.0);
                } else {
                    b.king = "awake".into();
                    say(world, "truth_no");
                    set_health(world, k, 1.0 / 3.0);
                }
                get_up(world, k, h);
            } else if t >= until || health < max * KNEEL_AT - 1.0 {
                b.king = "awake".into();
                b.kneels += 1;
                say(world, "rise");
                set_health(world, k, 1.0 / 3.0);
                get_up(world, k, h);
            }
        }
        _ => {
            // Awake, believing or not: he calls up his soldiers as he weakens.
            let share = if max > 0.0 { health / max } else { 1.0 };
            // (One call for every mark passed at once: a great blow brings one wave, not three.)
            let was = b.summons;
            while (b.summons as usize) < SUMMON_AT.len() && share <= SUMMON_AT[b.summons as usize] {
                b.summons += 1;
            }
            if b.summons > was {
                say(world, "summon");
                let mut up = Vec::new();
                for s in [-1.0, 1.0] {
                    let n = 6 + 2 * b.summons as usize + if s > 0.0 { 1 } else { 0 };
                    if let Some(e) = raise(
                        world,
                        &format!("Barrow soldier {n}"),
                        [s * 3.0, 0.06, CROWN_Z + 2.0],
                        [0.0, 1.0, CROWN_Z],
                        "skeleton_warrior",
                    ) {
                        up.push(e);
                    }
                }
                attack(world, &up, h);
            }
            if b.king == "awake" && share <= KNEEL_AT {
                b.king = "kneeling".into();
                say(world, "kneel");
                set_health(world, k, KNEEL_AT);
                if let Some(mut s) = world.get_mut::<BarrowKing>(k) {
                    s.kneel_until = t + KNEEL_S;
                }
                kneel_param(world, k, true);
                calm(world, k, KNEEL_S as f32 + 1.0);
                call(
                    world,
                    "npc.order",
                    json!({"ids": k.to_bits(), "order": "clear"}),
                );
            }
        }
    }
    let kneeling = b.king == "kneeling";
    if let Some(mut i) = world.get_mut::<Interactable>(k)
        && i.enabled != kneeling
    {
        i.enabled = kneeling;
    }
}

fn set_health(world: &mut World, k: Entity, share: f32) {
    if let Some(mut v) = world.get_mut::<NpcVitals>(k) {
        v.health = (v.max_health * share).max(1.0);
    }
}

/// His health halves (he no longer believes); he goes on with `share` of what is left.
fn halve(world: &mut World, k: Entity, share: f32) {
    if let Some(mut v) = world.get_mut::<NpcVitals>(k) {
        v.max_health *= 0.5;
        v.health = (v.max_health * share).max(1.0);
    }
    if let Some(mut s) = world.get_mut::<BarrowKing>(k) {
        s.halved = true;
    }
}

fn get_up(world: &mut World, k: Entity, h: Entity) {
    kneel_param(world, k, false);
    wake(world, k);
    attack(world, &[k], h);
}

/// A crown on the stand: he takes it and goes back to his seat, his dead with him, asleep;
/// the barrow is cleared, and the Iron Circlet he wore is left on the stand.
fn crown_him(world: &mut World, h: Entity, k: Option<Entity>, item: &str, b: &mut Barrow) {
    let taken = world
        .get_mut::<Belongings>(h)
        .map(|mut bag| bag.remove(item, 1).is_ok())
        .unwrap_or(false);
    if !taken {
        return;
    }
    b.crown = item.to_string();
    b.king = "asleep".into();
    say(world, "crown");
    let back = CROWN_Z - CROWN_R;
    let seat = point(world, [0.0, 0.41, back + 1.4]);
    let dead: Vec<Entity> = {
        let mut q = world.query_filtered::<Entity, With<BarrowDead>>();
        q.iter(world).collect()
    };
    for e in dead {
        if !living(world, e) {
            continue;
        }
        kneel_param(world, e, false);
        calm(world, e, 1.0e7);
        let hold = if Some(e) == k {
            seat
        } else {
            world.get::<Transform>(e).map_or(seat, |t| t.translation)
        };
        call(
            world,
            "npc.order",
            json!({"ids": e.to_bits(), "order": {"hold": [hold.x, hold.y, hold.z]}}),
        );
    }
    dungeons::clear(world, h, ID, "asleep");
    if !b.circlet {
        b.circlet = true;
        let p = point(world, [1.0, 0.41, back + 1.35]);
        world.spawn((
            Name::new("The Iron Circlet"),
            Transform::from_translation(p),
            WorldItem::new("iron_circlet", 1),
        ));
    }
}

/// While the player wears the Iron Circlet, the dead of Ruthven leave them be.
fn peace(world: &mut World, h: Entity, b: &Barrow) {
    let worn = wears_circlet(world, h);
    let dead: Vec<(Entity, bool)> = {
        let mut q = world.query_filtered::<(Entity, Has<Pacified>), With<BarrowDead>>();
        q.iter(world).collect()
    };
    for (e, calmed) in dead {
        if !living(world, e) {
            continue;
        }
        if worn && !calmed {
            calm(world, e, 3600.0);
            call(
                world,
                "npc.order",
                json!({"ids": e.to_bits(), "order": "clear"}),
            );
            world.entity_mut(e).insert(Pacified);
        } else if !worn && calmed {
            world.entity_mut(e).remove::<Pacified>();
            if b.king != "asleep" {
                wake(world, e);
                attack(world, &[e], h);
            }
        }
    }
}

/// The back door opens only from inside (from the Crown Room); once opened it stays usable
/// from both sides.
fn back_door(world: &mut World, room: Option<&str>, b: &mut Barrow) {
    let Some(door) = named(world, BACK_DOOR) else {
        return;
    };
    if world.get::<Portal>(door).is_some_and(|p| p.open > 0.5) {
        b.back_open = true;
    }
    let locked = !(b.back_open || room == Some(CROWN));
    if let Some(mut hinge) = world.get_mut::<crate::doors::Hinged>(door)
        && hinge.locked != locked
    {
        hinge.locked = locked;
    }
}

/// The barrow's systems and its saved state.
pub fn register(app: &mut App) {
    use engine::world::SaveAppExt;
    app.register_component::<Barrow>(
        "The Barrows of Ruthven: soldiers risen, robbers come, the king's state, the crown set \
         on his stand, the circlet out, the back door opened.",
    )
    .save_component::<Barrow>();
    app.add_systems(Update, (seat, grow_turf, run).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;

    fn app() -> App {
        app_with(false)
    }

    fn app_with(npcs: bool) -> App {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins((
            engine::world::WorldPlugin,
            engine_rpg::RpgPlugin {
                records: Some(RpgRecords::base()),
            },
        ));
        if npcs {
            app.add_plugins(engine_npc::NpcPlugin);
        }
        app.insert_resource(Site::VALLEY);
        crate::doors::register(&mut app);
        register(&mut app);
        app.add_systems(Startup, build);
        app.world.spawn((
            Name::new("Wren"),
            engine::world::Interactor,
            crate::Hero,
            Transform::from_translation(Site::VALLEY.at(BARROW) + DVec3::new(0.0, 0.0, 40.0)),
        ));
        engine::core::registry::call_api(
            &mut app.world,
            "rpg.new_character",
            json!({"name": "Wren", "origin": "valley_hand",
                   "points": ["agility", "endurance"], "keepsake": "nothing"}),
        )
        .unwrap();
        app.update_n(3);
        app
    }

    fn hero_to(app: &mut App, local: [f64; 3]) {
        let h = hero(&mut app.world).unwrap();
        let p = point(&app.world, local) + DVec3::Y * 0.95;
        app.world.get_mut::<Transform>(h).unwrap().translation = p;
    }

    #[test]
    fn the_mound_covers_its_rooms_and_opens_at_both_ends() {
        let app = app();
        let indoors = app.world.resource::<Indoors>();
        let o = Site::VALLEY.at(BARROW);
        for (local, room) in [
            ([0.0, 1.0, 17.5], Some(ENTRY)),
            ([0.0, 1.0, 9.0], Some(HALL)),
            ([2.2, 1.0, 5.0], Some(HALL)),
            ([3.0, 1.0, -3.0], Some(REST)),
            ([0.0, 1.0, -14.5], Some(CROWN)),
            ([-6.0, 1.0, -14.5], Some(BACK)),
            ([0.0, 1.0, 23.0], None),
            ([-12.0, 1.0, -14.5], None),
        ] {
            let p = o + DVec3::new(local[0], local[1], local[2]);
            assert_eq!(
                indoors.room_at(p).map(|r| r.name.as_str()),
                room,
                "{local:?}"
            );
        }
        // Every room's roof is under the turf, with stone to spare.
        for (x, z, roof) in [
            (2.0, 16.4, HALL_H + 0.4),
            (2.9, 9.0, 2.4),
            (REST_X + 0.4, REST_N + 0.4, REST_H + 0.4),
            (REST_X + 0.4, REST_S - 0.4, REST_H + 0.4),
            (CROWN_R + 0.6, CROWN_Z - CROWN_R - 0.6, CROWN_H + 0.4),
            (-CROWN_R - 0.6, CROWN_Z + CROWN_R + 0.2, CROWN_H + 0.4),
            (1.3, 18.9, 2.7),
        ] {
            let turf = mound_height(x as f32, z as f32);
            assert!(
                f64::from(turf) > roof + 0.1,
                "({x}, {z}): turf {turf} over {roof}"
            );
        }
        // The forecourt and the place the quests name stand at the north end.
        assert!(mound_height(0.0, 21.0) < 0.0 && mound_height(0.0, 10.0) > 5.0);
    }

    #[test]
    fn the_dead_stay_in_their_rooms_and_the_mound_is_land_to_npc_ai() {
        let mut app = app_with(true);
        // The mound's mesh is tall enough to be left to the ground (NPC AI boxes smaller ones).
        let mut q = app.world.query::<(&Name, &Collider)>();
        let (_, mound) = q
            .iter(&app.world)
            .find(|(n, _)| n.as_str() == "barrow mound")
            .expect("seated");
        let ColliderShape::TriMesh { vertices, .. } = &mound.shape else {
            panic!("a mesh");
        };
        let (lo, hi) = vertices.iter().fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(lo, hi), v| (lo.min(*v), hi.max(*v)),
        );
        assert!(((hi - lo) * 0.5).max_element() > 26.0, "{lo} {hi}");
        // Its turf is in the ground over its flanks, not over its rooms.
        let hills = app.world.resource::<crate::cave::GroundHills>().0.clone();
        let hill = hills.iter().find(|h| h.id == ID).expect("the mound");
        let o = origin(&app.world);
        let flank = hill.under(o + DVec3::new(-7.0, 50.0, 8.0)).expect("turf");
        assert!((flank - o.y - f64::from(mound_height(-7.0, 8.0))).abs() < 0.01);
        assert_eq!(hill.under(o + DVec3::new(0.0, 50.0, 9.0)), None, "the hall");
        assert_eq!(hill.under(o + DVec3::new(-7.0, 1.0, 8.0)), None, "under it");
        // Woken, the hall's soldiers and the king stay inside.
        hero_to(&mut app, [0.0, 0.06, 17.5]);
        app.update_n(4);
        hero_to(&mut app, [0.0, 0.06, 9.0]);
        app.update_n(4);
        assert!(state(&mut app.world).unwrap().1.risen, "risen");
        app.update_n(60);
        let mut q = app
            .world
            .query_filtered::<(&Name, &Transform), With<BarrowDead>>();
        let dead: Vec<(String, DVec3)> = q
            .iter(&app.world)
            .map(|(n, t)| (n.as_str().to_string(), t.translation - o))
            .collect();
        assert!(dead.len() >= 7, "{dead:?}");
        for (name, l) in &dead {
            assert!(
                l.x.abs() < 6.0 && (-20.0..19.5).contains(&l.z) && l.y.abs() < 3.0,
                "{name} at {l:?}"
            );
        }
    }

    #[test]
    fn a_crown_on_the_stand_clears_the_barrow_and_leaves_the_circlet() {
        let mut app = app();
        let h = hero(&mut app.world).unwrap();
        hero_to(&mut app, [0.0, 0.06, 9.0]);
        app.update_n(2);
        assert!(dungeons::inside(&app.world, h, ID), "in the hall");
        let records = app.world.resource::<RpgRecords>().clone();
        app.world
            .get_mut::<Belongings>(h)
            .unwrap()
            .add(&records, "paper_crown", 1, None)
            .unwrap();
        hero_to(&mut app, [1.2, 0.41, CROWN_Z - CROWN_R + 2.6]);
        app.update_n(2);
        let stand = named(&mut app.world, CROWN_STAND).unwrap();
        let i = app.world.get::<Interactable>(stand).unwrap().clone();
        assert!(i.enabled, "a crown to give");
        assert_eq!(i.verb, "Set the Paper crown on the stand");
        app.world.write_message(Interact {
            actor: h,
            target: stand,
            from: DVec3::ZERO,
        });
        app.update_n(2);
        let (_, b) = state(&mut app.world).unwrap();
        assert_eq!(
            (b.king.as_str(), b.crown.as_str()),
            ("asleep", "paper_crown")
        );
        assert!(dungeons::is_cleared(&app.world, h, ID));
        assert_eq!(
            app.world.get::<Belongings>(h).unwrap().count("paper_crown"),
            0
        );
        let mut q = app.world.query::<&WorldItem>();
        assert!(
            q.iter(&app.world).any(|w| w.item == "iron_circlet"),
            "on the stand"
        );
        assert!(!app.world.get::<Interactable>(stand).unwrap().enabled);
        // Out and away thirty days: it fills again, the king sleeps on.
        hero_to(&mut app, [0.0, 0.0, 40.0]);
        app.update_n(2);
        assert!(!dungeons::inside(&app.world, h, ID));
    }

    #[test]
    fn the_plate_fires_on_a_step_and_its_darts_lie_there() {
        let mut app = app();
        let h = hero(&mut app.world).unwrap();
        hero_to(&mut app, [0.0, 0.06, 14.0]);
        app.update_n(2);
        let plate = named(&mut app.world, PLATE).unwrap();
        assert!(app.world.get::<Trap>(plate).unwrap().armed);
        assert!(
            !app.world.get::<Interactable>(plate).unwrap().enabled,
            "not seen"
        );
        hero_to(&mut app, [0.0, 0.08, RISE_Z - 0.1]);
        app.update_n(2);
        assert!(!app.world.get::<Trap>(plate).unwrap().armed, "spent");
        let mut q = app.world.query::<&WorldItem>();
        assert_eq!(
            q.iter(&app.world)
                .filter(|w| w.item == "barrow_dart")
                .count(),
            3
        );
        let (_, b) = state(&mut app.world).unwrap();
        assert!(b.risen, "past the plate, the soldiers rise");
        let _ = h;
    }

    #[test]
    fn the_back_door_opens_only_from_inside() {
        let mut app = app();
        let door = named(&mut app.world, BACK_DOOR).unwrap();
        hero_to(&mut app, [-6.5, 0.06, CROWN_Z]);
        app.update_n(2);
        assert!(
            app.world.get::<crate::doors::Hinged>(door).unwrap().locked,
            "from the passage"
        );
        hero_to(&mut app, [-2.0, 0.06, CROWN_Z]);
        app.update_n(2);
        assert!(
            !app.world.get::<crate::doors::Hinged>(door).unwrap().locked,
            "from inside"
        );
        app.world.get_mut::<Portal>(door).unwrap().open = 1.0;
        hero_to(&mut app, [-12.0, 0.0, CROWN_Z]);
        app.update_n(2);
        assert!(
            !app.world.get::<crate::doors::Hinged>(door).unwrap().locked,
            "opened, it stays"
        );
    }

    #[test]
    fn the_king_kneels_instead_of_dying_until_he_is_told() {
        let mut app = app_with(true);
        let h = hero(&mut app.world).unwrap();
        app.world
            .get_mut::<engine_rpg::Skills>(h)
            .unwrap()
            .skills
            .entry("persuasion".into())
            .or_default()
            .level = TRUTH_SKILL;
        hero_to(&mut app, [0.0, 0.06, 17.5]);
        app.update_n(4);
        let k = the_king(&mut app.world).expect("on his seat");
        assert_eq!(state(&mut app.world).unwrap().1.king, "");
        // At his dais, he wakes.
        hero_to(&mut app, [1.2, 0.06, CROWN_Z - CROWN_R + 2.6 + 3.0]);
        app.update_n(2);
        assert_eq!(state(&mut app.world).unwrap().1.king, "awake");
        let max = app.world.get::<NpcVitals>(k).unwrap().max_health;
        // Beaten down at a blow, he kneels (one wave of soldiers for the three marks passed).
        app.world.get_mut::<NpcVitals>(k).unwrap().health = max * 0.1;
        app.update_n(2);
        let (_, b) = state(&mut app.world).unwrap();
        assert_eq!((b.king.as_str(), b.summons), ("kneeling", 3));
        assert!(
            !app.world.get::<NpcVitals>(k).unwrap().downed,
            "kneeling, not dying"
        );
        assert!(
            app.world.get::<Interactable>(k).unwrap().enabled,
            "the truth to tell"
        );
        // Told (an adept's persuasion), his health halves and he goes on, mortal.
        app.world.write_message(Interact {
            actor: h,
            target: k,
            from: DVec3::ZERO,
        });
        app.update_n(2);
        assert_eq!(state(&mut app.world).unwrap().1.king, "told");
        let v = app.world.get::<NpcVitals>(k).unwrap();
        assert!(
            (v.max_health - max * 0.5).abs() < 1.0,
            "{} of {max}",
            v.max_health
        );
        assert!(!app.world.get::<Interactable>(k).unwrap().enabled);
        // Now he can die: the barrow is cleared, talked down, and the circlet lies there.
        app.world.write_message(DamageEvent {
            target: k,
            amount: 10_000.0,
            kind: DamageKind::Slash,
            point: DVec3::ZERO,
            impulse: Vec3::ZERO,
            source: Some(h),
        });
        app.update_n(4);
        assert_eq!(state(&mut app.world).unwrap().1.king, "dead");
        assert!(dungeons::is_cleared(&app.world, h, ID));
        let mut q = app.world.query::<&WorldItem>();
        assert!(
            q.iter(&app.world).any(|w| w.item == "iron_circlet"),
            "where he fell"
        );
    }
}
