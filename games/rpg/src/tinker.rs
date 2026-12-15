//! Tinkering in the game (`engine_rpg::tinkering`): the tinker's table in the farm's shed,
//! what a set device looks like on the ground and how it changes when it springs, taking one
//! back (E), struggling out of a trap that holds you (jump), the powder charge's fuse and
//! blast, the clockwork decoy walking off, and toasts and cards for what they do.
//!
//! * A **snare** is a stake and a wire noose on the ground, the noose drawn tight once it
//!   has caught; a **spring trap** an iron plate with its jaws laid open, standing shut on
//!   what it bit; a **cage** a box of iron bars with its door up, down on what it holds; a
//!   **tripwire bell** two stakes, a wire across the path and a bell that swings when it
//!   rings; a **smoke mine** a clay jar under a plate; a **noisemaker** a brass box that
//!   shakes as it rattles; a **powder charge** a keg with a burning fuse; a **clockwork
//!   decoy** a brass walker on its wheels with its key turning.
//! * Bodies a trap holds stay where it holds them (the movement module's motion stopped for
//!   the hero).

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::render::PointLight;
use engine::world::interact::{Interact, Interactable};
use engine::world::magic::SpellCue;
use engine::world::physics::{PhysicsQueries, QueryFilter};
use engine::world::{SmokeEmission, StoryEvent};
use engine_movement::mover::Mover;
use engine_rpg::craft::Tier;
use engine_rpg::tinkering::{self, Decoy, Device, Held, TinkerMoment};
use engine_rpg::{RpgRecords, Station};
use engine_ui::screens::ScreenRegistry;
use engine_ui::toast::{self, ToastKind};
use serde_json::{Value, json};

use crate::beyond::{Card, card};
use crate::flow::hero;
use crate::stage;

/// The table's name and where it stands in the farm's frame: in the shed's open east end,
/// its worktop facing the yard.
pub const TABLE_NAME: &str = "yard.tinkers_table";
pub const TABLE_AT: [f64; 3] = [11.0, 0.0, -7.2];
/// Where you stand to work at it (farm frame), facing east.
pub const WORK_AT: [f64; 3] = [10.0, 0.0, -7.2];
/// Seconds between tries at breaking free.
pub const STRUGGLE_S: f32 = 0.6;

/// The table.
#[derive(Component, Debug, Clone, Copy)]
pub struct TinkerTable;

/// One piece of a device's look, placed in the device's frame.
#[derive(Component, Debug, Clone, Copy)]
pub struct DevicePart {
    pub of: Entity,
    pub local: Transform,
    /// A bell, that swings while it rings.
    pub bell: bool,
}

/// What a device's look was built for (rebuilt when it springs).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Dressed {
    pub sprung: bool,
}

/// A short flash of light (a blast).
#[derive(Component, Debug, Clone, Copy)]
pub struct Flash {
    pub left: f32,
    pub total: f32,
    pub lm: f32,
}

/// The spark on a burning fuse.
#[derive(Component, Debug, Clone, Copy)]
struct FuseSpark {
    of: Entity,
}

/// A body the tour walks somewhere (a rabbit to a snare, a wolf over a trap).
#[derive(Component, Debug, Clone, Copy)]
pub struct WalkTo {
    pub to: DVec3,
    pub speed: f32,
}

fn note(world: &mut World, kind: ToastKind, title: &str, text: &str) {
    if world.contains_resource::<ScreenRegistry>() {
        toast::notify(world, kind, "hammer", title, text, 4.0);
    }
}

fn call(world: &mut World, name: &str, args: Value) -> Value {
    engine::core::registry::call_api(world, name, args).unwrap_or_else(|e| json!({"why": e}))
}

fn item_name(world: &World, id: &str) -> String {
    world
        .resource::<RpgRecords>()
        .items
        .get(id)
        .map_or(id.replace('_', " "), |d| d.name.clone())
}

/// The ground under `p`: what physics has there (a floor, a bridge), else the land.
fn ground_at(world: &World, p: DVec3) -> Option<f64> {
    let land = world
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.0.height(p + DVec3::Y * 1.0));
    let hit = world.get_resource::<PhysicsQueries>().and_then(|q| {
        q.0.raycast(
            p + DVec3::Y * 1.2,
            Vec3::NEG_Y,
            3.5,
            &QueryFilter::default(),
        )
        .filter(|h| h.normal.y > 0.55)
        .map(|h| h.point.y)
    });
    match (land, hit) {
        (Some(l), Some(h)) => Some(l.max(h)),
        (l, h) => l.or(h),
    }
}

// ---------------------------------------------------------------- the table

/// Builds the table once the farm's frame is known (`Update`).
fn place_table(
    mut commands: Commands,
    site: Option<Res<stage::Site>>,
    have: Query<(), With<TinkerTable>>,
) {
    let Some(site) = site else { return };
    if !have.is_empty() {
        return;
    }
    let o = site.at(DVec3::from_array(TABLE_AT));
    let mut b = crate::builder::Builder::at(&mut commands, o);
    // A long worktop on legs, along the shed's side, its tools and parts laid out.
    let top = b.furniture(
        "tinkers table",
        [-0.4, 0.0, -0.85],
        [0.4, 0.9, 0.85],
        35.0,
        true,
    );
    b.c.entity(top).insert(TinkerTable);
    let iron = iron();
    let brass = brass();
    // A vice at the near end, a box of springs and gears, coils of wire, a half-built trap.
    b.deco("tinkers vice", [-0.3, 0.9, 0.55], [-0.08, 1.02, 0.72], iron);
    b.deco(
        "tinkers parts box",
        [-0.05, 0.9, -0.7],
        [0.3, 0.98, -0.4],
        StandardMaterial::color(0.36, 0.25, 0.15).with_roughness(0.85),
    );
    for (k, z) in [-0.62, -0.5].into_iter().enumerate() {
        let p = b.p(0.12, 0.985, z);
        b.c.spawn((
            Name::new("tinkers gears"),
            Transform::from_translation(p).with_rotation(Quat::from_rotation_z(0.2 * k as f32)),
            MeshRenderer::new(
                Shape::Torus {
                    radius: 0.045,
                    tube: 0.012,
                    segments: 14,
                },
                brass,
            ),
        ));
    }
    for z in [-0.15, 0.05] {
        let p = b.p(-0.15, 0.92, z);
        b.c.spawn((
            Name::new("tinkers wire"),
            Transform::from_translation(p),
            MeshRenderer::new(
                Shape::Torus {
                    radius: 0.07,
                    tube: 0.008,
                    segments: 16,
                },
                wire(),
            ),
        ));
    }
    let plate = b.p(0.1, 0.915, 0.2);
    b.c.spawn((
        Name::new("tinkers half-built trap"),
        Transform::from_translation(plate),
        MeshRenderer::new(
            Shape::Cylinder {
                radius: 0.15,
                height: 0.02,
                segments: 18,
            },
            iron,
        ),
    ));
    let jaw = b.p(0.1, 0.93, 0.2);
    b.c.spawn((
        Name::new("tinkers half-built jaws"),
        Transform::from_translation(jaw),
        MeshRenderer::new(
            Shape::Torus {
                radius: 0.15,
                tube: 0.01,
                segments: 20,
            },
            iron,
        ),
    ));
    let lamp = b.p(0.0, 1.6, 0.0);
    b.c.spawn((
        Name::new("tinkers table lantern"),
        Transform::from_translation(lamp),
        PointLight {
            color: [1.0, 0.82, 0.55],
            intensity_lm: 420.0,
            range: 4.0,
            radius: 0.05,
        },
    ));
    let at = b.p(0.0, 1.1, 0.0);
    b.c.spawn((
        Name::new(TABLE_NAME),
        Transform::from_translation(at),
        GlobalTransform::from(Transform::from_translation(at)),
        Station::new("The tinker's table", Tier::Public, &["tinker"]),
        Interactable::new("Tinker").reach(2.4),
        TinkerTable,
    ));
}

// ---------------------------------------------------------------- looks

fn iron() -> StandardMaterial {
    StandardMaterial::color(0.2, 0.2, 0.22)
        .with_metallic(0.85)
        .with_roughness(0.45)
}

fn brass() -> StandardMaterial {
    StandardMaterial::color(0.78, 0.58, 0.26)
        .with_metallic(0.9)
        .with_roughness(0.3)
}

fn wire() -> StandardMaterial {
    StandardMaterial::color(0.62, 0.62, 0.6)
        .with_metallic(0.8)
        .with_roughness(0.35)
}

fn wood() -> StandardMaterial {
    StandardMaterial::color(0.42, 0.29, 0.17).with_roughness(0.85)
}

/// One piece: a shape of a material at `at` in the device's frame (x right, y up, -z ahead),
/// turned `turn`.
struct Piece {
    name: &'static str,
    shape: Shape,
    mat: StandardMaterial,
    at: [f32; 3],
    turn: Quat,
}

fn piece(name: &'static str, shape: Shape, mat: StandardMaterial, at: [f32; 3]) -> Piece {
    Piece {
        name,
        shape,
        mat,
        at,
        turn: Quat::IDENTITY,
    }
}

fn bx(x: f32, y: f32, z: f32) -> Shape {
    Shape::Cuboid { size: [x, y, z] }
}

fn rod(r: f32, h: f32) -> Shape {
    Shape::Cylinder {
        radius: r,
        height: h,
        segments: 8,
    }
}

fn ring(r: f32, t: f32) -> Shape {
    Shape::Torus {
        radius: r,
        tube: t,
        segments: 18,
    }
}

/// What a device of `kind` looks like, open or `sprung`.
fn pieces(kind: &str, sprung: bool) -> Vec<Piece> {
    let mut v = Vec::new();
    match kind {
        "snare" => {
            v.push(piece(
                "snare stake",
                rod(0.014, 0.32),
                wood(),
                [0.2, 0.12, 0.0],
            ));
            if sprung {
                let mut p = piece("snare noose", ring(0.05, 0.005), wire(), [0.1, 0.1, 0.0]);
                p.turn = Quat::from_rotation_z(1.2);
                v.push(p);
            } else {
                v.push(piece(
                    "snare noose",
                    ring(0.13, 0.005),
                    wire(),
                    [0.0, 0.03, 0.0],
                ));
                let mut tie = piece(
                    "snare tie",
                    bx(0.12, 0.006, 0.006),
                    wire(),
                    [0.13, 0.05, 0.0],
                );
                tie.turn = Quat::from_rotation_z(0.35);
                v.push(tie);
            }
        }
        "spring_trap" => {
            v.push(piece(
                "trap plate",
                Shape::Cylinder {
                    radius: 0.09,
                    height: 0.03,
                    segments: 14,
                },
                iron(),
                [0.0, 0.015, 0.0],
            ));
            v.push(piece(
                "trap chain",
                bx(0.012, 0.012, 0.45),
                iron(),
                [0.0, 0.01, 0.3],
            ));
            v.push(piece(
                "trap stake",
                rod(0.018, 0.2),
                iron(),
                [0.0, 0.05, 0.52],
            ));
            if sprung {
                // The jaws stand shut over the plate.
                for (k, x) in [-0.012f32, 0.012].into_iter().enumerate() {
                    let mut p = piece("trap jaw", ring(0.16, 0.011), iron(), [x, 0.16, 0.0]);
                    p.turn = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)
                        * Quat::from_rotation_x(0.08 * if k == 0 { 1.0 } else { -1.0 });
                    v.push(p);
                }
            } else {
                v.push(piece(
                    "trap jaws",
                    ring(0.18, 0.011),
                    iron(),
                    [0.0, 0.03, 0.0],
                ));
                v.push(piece(
                    "trap spring",
                    bx(0.5, 0.02, 0.04),
                    iron(),
                    [0.0, 0.02, 0.0],
                ));
            }
        }
        "cage" => {
            let (hx, h, hz) = (0.45f32, 0.8f32, 0.6f32);
            for (x, z) in [(-hx, -hz), (hx, -hz), (-hx, hz), (hx, hz)] {
                v.push(piece(
                    "cage post",
                    bx(0.035, h, 0.035),
                    iron(),
                    [x, h * 0.5, z],
                ));
            }
            for z in [-hz, hz] {
                v.push(piece(
                    "cage rail",
                    bx(hx * 2.0, 0.03, 0.03),
                    iron(),
                    [0.0, h, z],
                ));
            }
            for x in [-hx, hx] {
                v.push(piece(
                    "cage rail",
                    bx(0.03, 0.03, hz * 2.0),
                    iron(),
                    [x, h, 0.0],
                ));
                for k in 1..6 {
                    let z = -hz + 2.0 * hz * k as f32 / 6.0;
                    v.push(piece("cage bar", rod(0.008, h), iron(), [x, h * 0.5, z]));
                }
            }
            for k in 1..5 {
                let x = -hx + 2.0 * hx * k as f32 / 5.0;
                v.push(piece("cage bar", rod(0.008, h), iron(), [x, h * 0.5, hz]));
                v.push(piece(
                    "cage roof bar",
                    bx(0.012, 0.012, hz * 2.0),
                    iron(),
                    [x, h, 0.0],
                ));
            }
            // The door at the open end: up, or down on what came in.
            let y = if sprung { h * 0.5 } else { h + 0.45 };
            v.push(piece(
                "cage door",
                bx(hx * 2.0, h, 0.02),
                iron(),
                [0.0, y, -hz],
            ));
            v.push(piece(
                "cage trip plate",
                bx(0.3, 0.015, 0.3),
                wood(),
                [0.0, 0.01, 0.0],
            ));
        }
        "bell" => {
            for x in [-0.7f32, 0.7] {
                v.push(piece("bell stake", rod(0.016, 0.45), wood(), [x, 0.2, 0.0]));
            }
            v.push(piece(
                "bell wire",
                bx(1.4, 0.004, 0.004),
                wire(),
                [0.0, 0.16, 0.0],
            ));
            let mut b = piece(
                "bell",
                Shape::Cone {
                    radius: 0.045,
                    height: 0.07,
                    segments: 12,
                },
                brass(),
                [0.7, 0.45, 0.0],
            );
            if sprung {
                b.turn = Quat::from_rotation_z(0.5);
            }
            v.push(b);
        }
        "smoke_mine" => {
            v.push(piece(
                "smoke mine jar",
                Shape::Cylinder {
                    radius: 0.1,
                    height: 0.12,
                    segments: 14,
                },
                StandardMaterial::color(0.55, 0.36, 0.24).with_roughness(0.9),
                [0.0, 0.05, 0.0],
            ));
            if !sprung {
                v.push(piece(
                    "smoke mine plate",
                    bx(0.3, 0.015, 0.3),
                    wood(),
                    [0.0, 0.12, 0.0],
                ));
            }
        }
        "noisemaker" => {
            v.push(piece(
                "noisemaker box",
                bx(0.18, 0.12, 0.12),
                brass(),
                [0.0, 0.06, 0.0],
            ));
            let mut c = piece(
                "noisemaker crank",
                rod(0.008, 0.08),
                iron(),
                [0.11, 0.08, 0.0],
            );
            c.turn = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
            v.push(c);
        }
        "charge" => {
            v.push(piece(
                "powder keg",
                Shape::Cylinder {
                    radius: 0.15,
                    height: 0.3,
                    segments: 16,
                },
                wood(),
                [0.0, 0.15, 0.0],
            ));
            for y in [0.05f32, 0.25] {
                v.push(piece("keg hoop", ring(0.152, 0.008), iron(), [0.0, y, 0.0]));
            }
            let mut f = piece(
                "keg fuse",
                rod(0.006, 0.22),
                StandardMaterial::color(0.25, 0.2, 0.14).with_roughness(0.9),
                [0.06, 0.36, 0.0],
            );
            f.turn = Quat::from_rotation_z(-0.5);
            v.push(f);
        }
        "decoy" => {
            // A brass walker on two wheels, its key in its back.
            let mut body = piece(
                "decoy body",
                Shape::Cylinder {
                    radius: 0.11,
                    height: 0.28,
                    segments: 14,
                },
                brass(),
                [0.0, 0.26, 0.0],
            );
            body.turn = Quat::from_rotation_x(0.12);
            v.push(body);
            v.push(piece(
                "decoy head",
                Shape::Sphere {
                    radius: 0.08,
                    segments: 12,
                },
                brass(),
                [0.0, 0.46, -0.02],
            ));
            for x in [-0.12f32, 0.12] {
                let mut w = piece("decoy wheel", ring(0.07, 0.015), iron(), [x, 0.075, 0.0]);
                w.turn = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
                v.push(w);
            }
            let mut key = piece("decoy key", ring(0.04, 0.008), iron(), [0.0, 0.32, 0.14]);
            key.turn = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
            v.push(key);
            v.push(piece(
                "decoy lamp eye",
                bx(0.05, 0.02, 0.01),
                StandardMaterial::color(0.9, 0.7, 0.3).with_emissive([1.0, 0.75, 0.35], 4.0),
                [0.0, 0.47, -0.085],
            ));
        }
        _ => {
            v.push(piece("device", bx(0.2, 0.1, 0.2), iron(), [0.0, 0.05, 0.0]));
        }
    }
    v
}

fn spawn_pieces(world: &mut World, of: Entity, kind: &str, sprung: bool) {
    let place = world.get::<Transform>(of).copied().unwrap_or_default();
    for p in pieces(kind, sprung) {
        let local =
            Transform::from_translation(Vec3::from_array(p.at).as_dvec3()).with_rotation(p.turn);
        let t = place.mul_transform(&local);
        world.spawn((
            Name::new(p.name),
            t,
            MeshRenderer::new(p.shape, p.mat),
            DevicePart {
                of,
                local,
                bell: p.name == "bell",
            },
        ));
    }
}

fn clear_pieces(world: &mut World, of: Entity) {
    let mine: Vec<Entity> = world
        .query::<(Entity, &DevicePart)>()
        .iter(world)
        .filter(|(_, p)| p.of == of)
        .map(|(e, _)| e)
        .collect();
    for e in mine {
        world.despawn(e);
    }
}

/// New devices settle on the ground and get their look and their E; a sprung one changes
/// its look; pieces of a device that is gone go with it; a decoy's follow it (`Update`).
fn dress(world: &mut World) {
    let fresh: Vec<(Entity, Device)> = world
        .query_filtered::<(Entity, &Device), Without<Dressed>>()
        .iter(world)
        .map(|(e, d)| (e, d.clone()))
        .collect();
    for (e, d) in fresh {
        if let Some(t) = world.get::<Transform>(e).copied() {
            let p = t.translation;
            // Set by the hero, a device comes at their middle; it settles on what is under it.
            let y = ground_at(world, p).unwrap_or(p.y);
            let yaw = t.rotation * Vec3::NEG_Z;
            let flat = Quat::from_rotation_y((-yaw.x).atan2(-yaw.z));
            let tr = Transform::from_translation(DVec3::new(p.x, y, p.z)).with_rotation(flat);
            world.entity_mut(e).insert((tr, GlobalTransform::from(tr)));
        }
        let verb = if d.mine { "Take back" } else { "Disarm" };
        world.entity_mut(e).insert((
            Interactable::new(verb).reach(1.8),
            Dressed { sprung: d.sprung },
        ));
        spawn_pieces(world, e, &d.kind, d.sprung);
    }
    let changed: Vec<(Entity, String, bool)> = world
        .query::<(Entity, &Device, &Dressed)>()
        .iter(world)
        .filter(|(_, d, s)| d.sprung != s.sprung)
        .map(|(e, d, _)| (e, d.kind.clone(), d.sprung))
        .collect();
    for (e, kind, sprung) in changed {
        clear_pieces(world, e);
        spawn_pieces(world, e, &kind, sprung);
        world.entity_mut(e).insert(Dressed { sprung });
    }
    // Decoys let go: the walker's look on the walking body.
    let walkers: Vec<Entity> = world
        .query_filtered::<Entity, (With<Decoy>, Without<Dressed>)>()
        .iter(world)
        .collect();
    for e in walkers {
        if let Some(t) = world.get::<Transform>(e).copied() {
            let p = t.translation;
            let y = ground_at(world, p).unwrap_or(p.y);
            let tr = Transform::from_translation(DVec3::new(p.x, y, p.z)).with_rotation(t.rotation);
            world.entity_mut(e).insert((tr, GlobalTransform::from(tr)));
        }
        world.entity_mut(e).insert(Dressed { sprung: false });
        spawn_pieces(world, e, "decoy", false);
    }
    // Pieces follow their device (a decoy walks; a noisemaker shakes while it rattles).
    let t = world.resource::<Time>().elapsed_secs();
    let parts: Vec<(Entity, DevicePart)> = world
        .query::<(Entity, &DevicePart)>()
        .iter(world)
        .map(|(e, p)| (e, *p))
        .collect();
    for (e, p) in parts {
        let Some(base) = world.get::<Transform>(p.of).copied() else {
            world.despawn(e);
            continue;
        };
        let mut base = base;
        let shaking = world
            .get::<Device>(p.of)
            .is_some_and(|d| d.kind == "noisemaker" && d.run_s > 0.0);
        if shaking {
            base.translation += DVec3::new(
                f64::from((t * 61.0).sin()) * 0.012,
                f64::from((t * 47.0).sin().abs()) * 0.02,
                f64::from((t * 53.0).cos()) * 0.012,
            );
        }
        if let Some(d) = world.get::<Decoy>(p.of) {
            // It bobs as it walks; the ground under it.
            let bob = (t * 9.0).sin().abs() * 0.015;
            base.translation.y += f64::from(bob);
            let _ = d;
        }
        let mut local = p.local;
        let ringing = p.bell
            && world
                .get::<Device>(p.of)
                .is_some_and(|d| d.run_s > tinkering::BELL_REST_S - 2.5);
        if ringing {
            local.rotation = Quat::from_rotation_z((t * 14.0).sin() * 0.6) * local.rotation;
        }
        if let Some(mut tr) = world.get_mut::<Transform>(e) {
            *tr = base.mul_transform(&local);
        }
    }
}

/// A walking decoy keeps to the ground (`Update`, after the rules move it).
fn decoys_on_ground(world: &mut World) {
    let list: Vec<(Entity, DVec3)> = world
        .query_filtered::<(Entity, &Transform), With<Decoy>>()
        .iter(world)
        .map(|(e, t)| (e, t.translation))
        .collect();
    for (e, p) in list {
        if let Some(y) = ground_at(world, p)
            && let Some(mut t) = world.get_mut::<Transform>(e)
        {
            t.translation.y = y;
        }
    }
}

// ---------------------------------------------------------------- using them

/// E on a device takes it back (yours) or tries to disarm it (anyone else's) (`Update`).
fn use_devices(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let presses: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).cloned().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    for p in presses {
        if p.actor != h || world.get::<Device>(p.target).is_none() {
            continue;
        }
        let item = world
            .get::<Device>(p.target)
            .map(|d| d.item.clone())
            .unwrap_or_default();
        let r = call(
            world,
            "rpg.take_device",
            json!({"device": p.target.to_bits()}),
        );
        let name = item_name(world, &item);
        if r["ok"] == true {
            let how = if r["how"] == "disarmed" {
                "Disarmed"
            } else {
                "Taken back"
            };
            note(world, ToastKind::Good, how, &name);
        } else if r["sprung"] == true {
            note(
                world,
                ToastKind::Bad,
                "It springs",
                "It springs as you work at it.",
            );
        } else if let Some(why) = r["why"].as_str() {
            let why = why.to_string();
            note(world, ToastKind::Bad, &name, &why);
        }
    }
}

/// Jump while a trap holds the hero: a try at breaking free (`Update`).
fn struggle(world: &mut World, mut wait: Local<f32>) {
    let dt = world.resource::<Time>().real_delta_secs();
    *wait = (*wait - dt).max(0.0);
    let Some(h) = hero(world) else { return };
    if world.get::<Held>(h).is_none() {
        return;
    }
    let jump = world
        .get_resource::<engine::input::ActionState>()
        .is_some_and(|a| a.just_pressed("jump"));
    if !jump || *wait > 0.0 {
        return;
    }
    *wait = STRUGGLE_S;
    let r = call(world, "rpg.free", json!({}));
    if r["free"] == true {
        note(world, ToastKind::Good, "Free", "You wrench yourself loose.");
    } else if r["ok"] == true {
        note(
            world,
            ToastKind::Warn,
            "Held fast",
            "It holds. Again (jump).",
        );
    } else if let Some(why) = r["why"].as_str() {
        let why = why.to_string();
        note(world, ToastKind::Bad, "Held fast", &why);
    }
}

/// Bodies a trap holds stay where it holds them; the hero's motion is stopped (`PostUpdate`).
fn hold_still(world: &mut World) {
    let held: Vec<(Entity, DVec3)> = world
        .query::<(Entity, &Held)>()
        .iter(world)
        .map(|(e, h)| (e, h.at))
        .collect();
    for (e, at) in held {
        world.entity_mut(e).remove::<WalkTo>();
        if let Some(mut t) = world.get_mut::<Transform>(e) {
            t.translation.x = at.x;
            t.translation.z = at.z;
        }
        if let Some(mut m) = world.get_mut::<Mover>(e) {
            m.reset_motion();
        }
    }
}

/// The tour's walkers go where they are sent (`PostUpdate`).
fn walk(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let list: Vec<(Entity, WalkTo)> = world
        .query::<(Entity, &WalkTo)>()
        .iter(world)
        .map(|(e, w)| (e, *w))
        .collect();
    for (e, w) in list {
        let Some(t) = world.get::<Transform>(e).copied() else {
            continue;
        };
        let to = DVec3::new(w.to.x, t.translation.y, w.to.z);
        let gap = to - t.translation;
        let step = f64::from(w.speed * dt);
        let mut tr = t;
        if gap.length() <= step {
            tr.translation = to;
            world.entity_mut(e).remove::<WalkTo>();
        } else {
            let d = gap.normalize();
            tr.translation += d * step;
            tr.rotation = Quat::from_rotation_y((-d.x as f32).atan2(-d.z as f32));
        }
        world.entity_mut(e).insert(tr);
    }
}

// ---------------------------------------------------------------- what they do

/// Fuses spark and smoke; a blast's flash fades (`Update`).
fn fuses(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    let t = world.resource::<Time>().elapsed_secs();
    let burning: Vec<(Entity, DVec3, Quat)> = world
        .query::<(Entity, &Device, &Transform)>()
        .iter(world)
        .filter(|(_, d, _)| d.kind == "charge" && d.armed && d.fuse_s >= 0.0)
        .map(|(e, _, t)| (e, t.translation, t.rotation))
        .collect();
    let have: Vec<(Entity, Entity)> = world
        .query::<(Entity, &FuseSpark)>()
        .iter(world)
        .map(|(e, s)| (e, s.of))
        .collect();
    for (e, at, turn) in &burning {
        let tip = *at + (*turn * Vec3::new(0.11, 0.46, 0.0)).as_dvec3();
        let lm = 60.0 + 40.0 * (t * 37.0).sin().abs();
        match have.iter().find(|(_, of)| of == e) {
            Some((s, _)) => {
                if let Some(mut tr) = world.get_mut::<Transform>(*s) {
                    tr.translation = tip;
                }
                if let Some(mut l) = world.get_mut::<PointLight>(*s) {
                    l.intensity_lm = lm;
                }
            }
            None => {
                world.spawn((
                    Name::new("fuse spark"),
                    Transform::from_translation(tip),
                    PointLight {
                        color: [1.0, 0.6, 0.25],
                        intensity_lm: lm,
                        range: 2.5,
                        radius: 0.01,
                    },
                    MeshRenderer::new(
                        Shape::Sphere {
                            radius: 0.012,
                            segments: 6,
                        },
                        StandardMaterial::color(1.0, 0.7, 0.3)
                            .with_emissive([1.0, 0.65, 0.25], 12.0),
                    ),
                    FuseSpark { of: *e },
                ));
            }
        }
        world.write_message(SmokeEmission {
            position: tip,
            velocity: Vec3::new(0.0, 0.4, 0.0),
            radius: 0.04,
            mass_kg: 0.002 * dt,
            temperature_c: 200.0,
            darkness: 0.3,
        });
    }
    for (s, of) in have {
        if !burning.iter().any(|(e, _, _)| *e == of) {
            world.despawn(s);
        }
    }
    let flashes: Vec<(Entity, Flash)> = world
        .query::<(Entity, &Flash)>()
        .iter(world)
        .map(|(e, f)| (e, *f))
        .collect();
    for (e, mut f) in flashes {
        f.left -= dt;
        if f.left <= 0.0 {
            world.despawn(e);
            continue;
        }
        let k = (f.left / f.total).clamp(0.0, 1.0);
        if let Some(mut l) = world.get_mut::<PointLight>(e) {
            l.intensity_lm = f.lm * k * k;
        }
        world.entity_mut(e).insert(f);
    }
}

/// A blast: fire and smoke, a flash, a scorch on the ground.
fn blast_looks(world: &mut World, at: DVec3) {
    world.write_message(SpellCue::Impact {
        at,
        normal: Vec3::Y,
        look: "fire".into(),
        scale: 2.6,
        color: [1.0, 0.55, 0.2],
    });
    world.write_message(SpellCue::Impact {
        at: at + DVec3::Y * 0.4,
        normal: Vec3::Y,
        look: "smoke".into(),
        scale: 3.0,
        color: [0.35, 0.33, 0.3],
    });
    world.write_message(SmokeEmission {
        position: at + DVec3::Y * 0.5,
        velocity: Vec3::new(0.0, 3.0, 0.0),
        radius: 1.6,
        mass_kg: 1.2,
        temperature_c: 600.0,
        darkness: 0.7,
    });
    world.spawn((
        Name::new("blast flash"),
        Transform::from_translation(at + DVec3::Y * 0.8),
        PointLight {
            color: [1.0, 0.7, 0.4],
            intensity_lm: 60_000.0,
            range: 24.0,
            radius: 0.5,
        },
        Flash {
            left: 0.7,
            total: 0.7,
            lm: 60_000.0,
        },
    ));
    let _ = call(
        world,
        "vfx.mark",
        json!({"kind": "scorch", "position": [at.x, at.y + 0.02, at.z], "normal": [0, 1, 0],
               "radius": 1.8, "life": 900, "glow": 4}),
    );
}

/// Toasts and cards for what the devices do (`Update`).
fn moments(
    world: &mut World,
    mut seen: Local<MessageCursor<TinkerMoment>>,
    mut told: Local<MessageCursor<StoryEvent>>,
) {
    let ms: Vec<TinkerMoment> = match world.get_resource::<Messages<TinkerMoment>>() {
        Some(m) => seen.read(m).cloned().collect(),
        None => return,
    };
    let story: Vec<StoryEvent> = match world.get_resource::<Messages<StoryEvent>>() {
        Some(m) => told.read(m).cloned().collect(),
        None => Vec::new(),
    };
    let h = hero(world);
    for m in ms {
        let name = item_name(world, &m.item);
        let on_me = m.target.is_some() && m.target == h;
        match m.what.as_str() {
            "set" => {
                let what = if world
                    .get::<Device>(m.device)
                    .is_some_and(|d| d.fuse_s >= 0.0)
                {
                    let s = world.get::<Device>(m.device).map_or(0.0, |d| d.fuse_s);
                    format!("Set to go in {s:.0} seconds. Stand clear.")
                } else {
                    "Armed in a moment. E takes it back.".to_string()
                };
                note(world, ToastKind::Info, &format!("Set: {name}"), &what);
            }
            "caught" => note(
                world,
                ToastKind::Good,
                &format!("Your {} caught {}", name.to_lowercase(), m.text),
                "Go and take it.",
            ),
            "held" if on_me => card(
                world,
                Card {
                    kicker: "Caught".into(),
                    title: name.clone(),
                    struck: None,
                    lines: vec![
                        "It has you by the leg.".into(),
                        "Jump to wrench at it; every try costs breath.".into(),
                    ],
                    colour: [0.75, 0.72, 0.66],
                },
            ),
            "held" => note(
                world,
                ToastKind::Good,
                &format!("Your {} holds {}", name.to_lowercase(), m.text),
                "",
            ),
            "broke" => note(
                world,
                ToastKind::Warn,
                &format!(
                    "{} tore through your {}",
                    capital(&m.text),
                    name.to_lowercase()
                ),
                "Too big for it.",
            ),
            "rang" => note(
                world,
                ToastKind::Warn,
                "The bell rings",
                &format!("{} crossed your wire.", capital(&m.text)),
            ),
            "freed" if !on_me => note(
                world,
                ToastKind::Info,
                &format!("{} is free", capital(&m.text)),
                &format!("Your {} let go.", name.to_lowercase()),
            ),
            "blast" => {
                blast_looks(world, m.at);
                note(world, ToastKind::Warn, "The charge goes up", &m.text);
            }
            "walked" => note(
                world,
                ToastKind::Info,
                "The decoy walks off",
                "Coughing and scuffing like a careless thief.",
            ),
            "wound_down" => note(
                world,
                ToastKind::Info,
                "The decoy winds down",
                "Pick it up to wind it again.",
            ),
            "smashed" => note(
                world,
                ToastKind::Warn,
                "The decoy is smashed",
                "Only its gears are left.",
            ),
            "fitted" => card(
                world,
                Card {
                    kicker: "Lock fitted".into(),
                    title: name.clone(),
                    struck: None,
                    lines: vec![
                        format!("A lock of {} on Lockcraft: as good as your hands.", m.text),
                        "Your keys open it; anyone else picks it or breaks it.".into(),
                    ],
                    colour: [0.78, 0.6, 0.3],
                },
            ),
            _ => {}
        }
    }
    for s in story {
        if s.kind == "pattern_learned" && s.actor.is_some() && s.actor == h {
            let name = world
                .resource::<RpgRecords>()
                .recipes
                .get(&s.item)
                .map_or(s.item.replace('_', " "), |r| r.name.clone());
            card(
                world,
                Card {
                    kicker: "Pattern learned".into(),
                    title: name,
                    struck: None,
                    lines: vec!["You can build it at a tinker's table now.".into()],
                    colour: [0.78, 0.6, 0.3],
                },
            );
        }
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

// ---------------------------------------------------------------- for the tour

/// Sets `item` down `ahead` m in front of the hero (on the ground), with `extra` args.
pub fn set_ahead(
    world: &mut World,
    item: &str,
    ahead: f64,
    side: f64,
    extra: Value,
) -> Option<Entity> {
    let h = hero(world)?;
    let t = *world.get::<Transform>(h)?;
    let f = t.rotation * Vec3::NEG_Z;
    let fwd = Vec3::new(f.x, 0.0, f.z).normalize_or_zero().as_dvec3();
    let right = DVec3::new(-fwd.z, 0.0, fwd.x);
    let at = t.translation - DVec3::Y * 0.95 + fwd * ahead + right * side;
    let _ = call(world, "rpg.give", json!({"item": item, "count": 1}));
    let mut args = json!({"item": item, "at": [at.x, at.y, at.z]});
    if let (Some(a), Some(b)) = (args.as_object_mut(), extra.as_object()) {
        a.extend(b.clone());
    }
    let r = call(world, "rpg.set_device", args);
    r["device"].as_u64().map(Entity::from_bits)
}

/// The device of `kind` nearest the hero, and where it lies.
pub fn nearest_device(world: &mut World, kind: &str) -> Option<(Entity, DVec3)> {
    let h = hero(world)?;
    let me = world.get::<Transform>(h)?.translation;
    let mut list: Vec<(Entity, DVec3)> = world
        .query::<(Entity, &Device, &Transform)>()
        .iter(world)
        .filter(|(_, d, _)| d.kind == kind)
        .map(|(e, _, t)| (e, t.translation))
        .collect();
    list.sort_by(|a, b| a.1.distance(me).total_cmp(&b.1.distance(me)));
    list.into_iter().next()
}

/// Sends `who` walking at `speed` straight over the nearest device of `kind`, on to a spot
/// `past` m beyond it.
pub fn walk_over(world: &mut World, who: Entity, kind: &str, speed: f32, past: f64) {
    let Some((_, at)) = nearest_device(world, kind) else {
        return;
    };
    let Some(from) = world.get::<Transform>(who).map(|t| t.translation) else {
        return;
    };
    let dir = DVec3::new(at.x - from.x, 0.0, at.z - from.z).normalize_or_zero();
    world.entity_mut(who).insert(WalkTo {
        to: at + dir * past,
        speed,
    });
}

/// An animal of `species` on the bestiary's `kind`, `ahead` m in front of the hero and `side`
/// m to their right, called `name`.
pub fn animal_ahead(
    world: &mut World,
    species: &str,
    kind: &str,
    name: &str,
    ahead: f64,
    side: f64,
) -> Option<Entity> {
    let h = hero(world)?;
    let t = *world.get::<Transform>(h)?;
    let f = t.rotation * Vec3::NEG_Z;
    let fwd = Vec3::new(f.x, 0.0, f.z).normalize_or_zero().as_dvec3();
    let right = DVec3::new(-fwd.z, 0.0, fwd.x);
    let at = t.translation - DVec3::Y * 0.95 + fwd * ahead + right * side;
    let v = call(
        world,
        "npc.spawn_animal",
        json!({"species": species, "position": [at.x, at.y, at.z], "name": name}),
    );
    let e = engine::core::registry::resolve_entity(world, &v["id"]).ok()?;
    let stats = call(
        world,
        "rpg.make_foe",
        json!({"of": e.to_bits(), "kind": kind}),
    );
    if let Some(mut nv) = world.get_mut::<engine_npc::NpcVitals>(e) {
        let hp = stats["health"].as_f64().unwrap_or(10.0) as f32;
        nv.max_health = hp;
        nv.health = hp;
    }
    Some(e)
}

/// A strongbox of the hero's own `ahead` m in front of them (an iron-bound box), for a lock
/// to go on or a charge to blow open (`locked`: a lock of 60 on it already).
pub fn strongbox_ahead(
    world: &mut World,
    name: &str,
    ahead: f64,
    side: f64,
    locked: bool,
) -> Option<Entity> {
    let h = hero(world)?;
    let t = *world.get::<Transform>(h)?;
    let f = t.rotation * Vec3::NEG_Z;
    let fwd = Vec3::new(f.x, 0.0, f.z).normalize_or_zero().as_dvec3();
    let right = DVec3::new(-fwd.z, 0.0, fwd.x);
    let feet = t.translation - DVec3::Y * 0.95 + fwd * ahead + right * side;
    let y = ground_at(world, feet).unwrap_or(feet.y);
    let at = DVec3::new(feet.x, y + 0.2, feet.z);
    let turn = Quat::from_rotation_y((-fwd.x as f32).atan2(-fwd.z as f32));
    let tr = Transform::from_translation(at).with_rotation(turn);
    let mut e = world.spawn((
        Name::new(name.to_string()),
        tr,
        GlobalTransform::from(tr),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [0.6, 0.4, 0.4],
            },
            StandardMaterial::color(0.34, 0.22, 0.13).with_roughness(0.8),
        ),
        engine_rpg::ItemContainer {
            label: "Strongbox".into(),
            lock: if locked { 60 } else { 0 },
            ..Default::default()
        },
    ));
    if locked {
        e.insert(engine_rpg::thievery::Lock::new(60));
    }
    let id = e.id();
    for x in [-0.2f32, 0.2] {
        let band = tr.mul_transform(&Transform::from_translation(DVec3::new(
            f64::from(x),
            0.0,
            0.0,
        )));
        world.spawn((
            Name::new("strongbox band"),
            band,
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [0.04, 0.42, 0.42],
                },
                iron(),
            ),
        ));
    }
    Some(id)
}

/// The tinker's table's station, if it is built.
pub fn table(world: &mut World) -> Option<Entity> {
    world
        .query_filtered::<Entity, (With<TinkerTable>, With<Station>)>()
        .iter(world)
        .next()
}

pub fn register(app: &mut App) {
    app.add_systems(
        Update,
        (
            place_table,
            use_devices,
            struggle,
            fuses,
            moments,
            dress,
            decoys_on_ground,
        )
            .chain(),
    );
    app.add_systems(PostUpdate, (walk, hold_still).chain());
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::registry::call_api;
    use engine::core::time::TimeSource;

    fn app() -> (App, Entity) {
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
        app.world
            .insert_resource(engine::world::GameClock::at(1, 12.0));
        crate::beyond::register(&mut app);
        register(&mut app);
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                Transform::from_translation(DVec3::new(0.0, 0.95, 0.0)),
            ))
            .id();
        call_api(
            &mut app.world,
            "rpg.new_character",
            json!({"name": "Wren", "origin": "valley_hand", "points": ["agility", "perception"],
                   "keepsake": "nothing"}),
        )
        .unwrap();
        app.update();
        (app, h)
    }

    fn parts(app: &mut App, of: Entity) -> Vec<String> {
        let mut q = app.world.query::<(&DevicePart, &Name)>();
        q.iter(&app.world)
            .filter(|(p, _)| p.of == of)
            .map(|(_, n)| n.as_str().to_string())
            .collect()
    }

    /// A spring trap set ahead lies open on the ground; a wolf walked over it is held with
    /// the jaws shut on it, and the toast says so; E takes the trap back.
    #[test]
    fn a_spring_trap_lies_open_shuts_on_a_wolf_and_comes_back() {
        let (mut app, h) = app();
        let trap = set_ahead(&mut app.world, "spring_trap", 2.0, 0.0, json!({})).unwrap();
        app.update_n(2);
        let at = app.world.get::<Transform>(trap).unwrap().translation;
        assert!(
            at.y.abs() < 0.2,
            "on the ground, not at the hero's middle: {at}"
        );
        assert!(parts(&mut app, trap).contains(&"trap jaws".to_string()));
        assert_eq!(
            app.world.get::<Interactable>(trap).unwrap().verb,
            "Take back"
        );
        let wolf = app
            .world
            .spawn((
                Name::new("a wolf"),
                Transform::from_translation(DVec3::new(0.0, 0.0, -6.0)),
            ))
            .id();
        call_api(
            &mut app.world,
            "rpg.make_foe",
            json!({"of": wolf.to_bits(), "kind": "wolf"}),
        )
        .unwrap();
        app.update_n(50);
        app.world
            .entity_mut(wolf)
            .insert(WalkTo { to: at, speed: 3.0 });
        app.update_n(60);
        assert!(app.world.get::<Held>(wolf).is_some(), "held");
        let shut = parts(&mut app, trap);
        assert!(
            shut.iter().filter(|n| *n == "trap jaw").count() == 2,
            "{shut:?}"
        );
        // It stays held where the jaws are, whatever else moves it.
        app.world.get_mut::<Transform>(wolf).unwrap().translation.x += 2.0;
        app.update();
        let w = app.world.get::<Transform>(wolf).unwrap().translation;
        assert!((w.x - at.x).abs() < 0.6, "{w}");
        // Back to the hero and taken back.
        app.world.get_mut::<Transform>(h).unwrap().translation = DVec3::new(at.x, 0.95, at.z + 1.0);
        app.world.write_message(Interact {
            actor: h,
            target: trap,
            from: DVec3::new(at.x, 0.95, at.z + 1.0),
        });
        app.update_n(2);
        assert!(app.world.get_entity(trap).is_err());
        assert!(parts(&mut app, trap).is_empty());
        assert!(app.world.get::<Held>(wolf).is_none());
    }

    /// A powder charge's fuse sparks, then it goes up in a flash; a lock fitted brings its
    /// card.
    #[test]
    fn a_charge_sparks_then_flashes_and_a_fitted_lock_has_its_card() {
        let (mut app, _) = app();
        let c = set_ahead(
            &mut app.world,
            "powder_charge",
            4.0,
            0.0,
            json!({"delay_s": 2.0}),
        )
        .unwrap();
        app.update_n(4);
        let sparks = app.world.query::<&FuseSpark>().iter(&app.world).count();
        assert_eq!(sparks, 1);
        app.update_n(40);
        assert!(app.world.get_entity(c).is_err(), "gone up");
        let flashes = app.world.query::<&Flash>().iter(&app.world).count();
        assert_eq!(flashes, 1);
        let sparks = app.world.query::<&FuseSpark>().iter(&app.world).count();
        assert_eq!(sparks, 0);
        app.update_n(30);
        let flashes = app.world.query::<&Flash>().iter(&app.world).count();
        assert_eq!(flashes, 0, "and fades");

        let chest = app
            .world
            .spawn((
                Name::new("Your strongbox"),
                engine_rpg::ItemContainer {
                    label: "Strongbox".into(),
                    ..Default::default()
                },
                Transform::from_translation(DVec3::new(0.0, 0.0, -1.0)),
            ))
            .id();
        call_api(
            &mut app.world,
            "rpg.give",
            json!({"item": "padlock", "count": 1}),
        )
        .unwrap();
        let r = call_api(
            &mut app.world,
            "rpg.fit_lock",
            json!({"item": "padlock", "target": chest.to_bits()}),
        )
        .unwrap();
        assert_eq!(r["ok"], true, "{r}");
        app.update_n(2);
        let cards = app.world.resource::<crate::beyond::Cards>();
        let kickers: Vec<&str> = cards
            .showing
            .iter()
            .map(|(c, _)| c)
            .chain(cards.queue.iter())
            .map(|c| c.kicker.as_str())
            .collect();
        assert!(kickers.contains(&"Lock fitted"), "{kickers:?}");
    }
}
