//! Halfbell: the caravanserai on the Bell Road, a day south of the village. A walled yard with
//! a gate onto the road under the cracked half of a bell that gave the place its name; the
//! common house on the far side (a long table, the hearth, the counter and beds to rent by
//! the night); the stable along the north wall, open to the yard; a well, carts waiting to be
//! loaded. Imke Dunmore runs it (the story brings her in).
//!
//! STAND-IN SITE: the real Halfbell is far down the Bell Road on the continent; until the road
//! is walked, it stands on the empty pad by the Valley's south road (the showcase's weaving
//! hall pad). Its rooms are `halfbell.common` and `halfbell.stable`, as the quests call them.

use engine::prelude::*;
use engine::render::MaterialPreset;
use engine::world::{SpotKind, UseSpot};
use engine_fire::rooms::{FireRoom, Lining};

use crate::builder::{Builder, boards, flags, plaster, roof_tiles, stone, timber};
use crate::stage::{Site, mat, prop};

/// The yard's middle on the ground, in the farm's frame (world 48, 0, -250).
pub const HALFBELL: DVec3 = DVec3::new(-77.0, 0.0, -215.0);
/// Its outer half size (x, z), the gate's piers and the hitching rail outside included.
pub const HALFBELL_HALF: [f64; 2] = [16.5, 12.0];
pub const HALFBELL_NAME: &str = "halfbell";
pub const COMMON: &str = "halfbell.common";
pub const STABLE: &str = "halfbell.stable";
/// The board outside the gate (the quests use it by this name).
pub const NOTICE_BOARD: &str = "Halfbell notice board";
/// Imke's household: the counter and the hearth.
pub const HOUSEHOLD: &str = "household.dunmore";
/// A bed for the night, chits.
pub const BED_RENT: u32 = 8;

/// The yard wall: inside half sizes, height, thickness.
const YX: f64 = 14.0;
const YZ: f64 = 11.0;
const WALL_H: f64 = 2.6;
const WALL_T: f64 = 0.6;
/// The common house against the east wall: its walls' middles in x and z (0.5 m thick).
const HOUSE_X: (f64, f64) = (5.0, YX - 0.25);
const HOUSE_Z: (f64, f64) = (-7.0, 5.0);
const HOUSE_H: f64 = 3.4;
/// The stable along the north wall: x from..to, its open front's z.
const STABLE_X: (f64, f64) = (-12.5, 3.5);
const STABLE_FRONT: f64 = 6.8;

fn bronze() -> StandardMaterial {
    StandardMaterial::hex(0x7a5a32)
        .with_metallic(0.9)
        .with_roughness(0.38)
}

fn straw() -> StandardMaterial {
    mat(MaterialPreset::Plaster, [0.78, 0.66, 0.36]).with_roughness(0.95)
}

/// Halfbell in the world (after the farm has moved to its [`Site`]).
pub fn build(world: &mut World) {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let mut queue = bevy_ecs::world::CommandQueue::default();
    {
        let mut commands = Commands::new(&mut queue, world);
        let mut b = Builder::at(&mut commands, site.at(HALFBELL));
        yard(&mut b);
        gate(&mut b);
        house(&mut b);
        common_room(&mut b);
        stable(&mut b);
        b.c.spawn((
            Name::new(HALFBELL_NAME),
            Transform::from_translation(site.at(HALFBELL)),
        ));
    }
    queue.apply(world);
}

/// The yard's walls (the gate's gap in the west one, toward the road), its well, carts.
fn yard(b: &mut Builder) {
    let t = WALL_T;
    for z in [-YZ - t * 0.5, YZ + t * 0.5] {
        b.wall(
            "halfbell yard wall",
            2,
            z,
            (-YX - t, YX + t),
            (0.0, WALL_H),
            t,
            &[],
            stone(),
            None,
        );
    }
    b.wall(
        "halfbell yard wall",
        0,
        YX + t * 0.5,
        (-YZ, YZ),
        (0.0, WALL_H),
        t,
        &[],
        stone(),
        None,
    );
    b.wall(
        "halfbell yard wall",
        0,
        -YX - t * 0.5,
        (-YZ, YZ),
        (0.0, WALL_H),
        t,
        &[[-2.2, 2.2, 0.0, WALL_H + 1.0]],
        stone(),
        None,
    );
    // Coping stones along the wall tops.
    for (lo, hi) in [
        (
            [-YX - t - 0.05, WALL_H, -YZ - t - 0.05],
            [YX + t + 0.05, WALL_H + 0.12, -YZ + 0.05],
        ),
        (
            [-YX - t - 0.05, WALL_H, YZ - 0.05],
            [YX + t + 0.05, WALL_H + 0.12, YZ + t + 0.05],
        ),
        ([YX - 0.05, WALL_H, -YZ], [YX + t + 0.05, WALL_H + 0.12, YZ]),
    ] {
        b.deco("halfbell coping", lo, hi, flags());
    }
    // The yard's floor: packed earth with setts down the middle from the gate.
    b.deco(
        "halfbell setts",
        [-YX, 0.0, -1.8],
        [HOUSE_X.0, 0.03, 1.8],
        flags(),
    );
    // The well, its roof on two posts, a bucket.
    b.bx(
        "halfbell well",
        [-5.0, 0.0, -5.6],
        [-3.4, 0.85, -4.0],
        stone(),
    );
    b.deco(
        "halfbell well water",
        [-4.75, 0.6, -5.35],
        [-3.65, 0.62, -4.25],
        StandardMaterial::hex(0x14232a).with_roughness(0.05),
    );
    for x in [-5.05, -3.35] {
        b.bx(
            "halfbell well post",
            [x - 0.07, 0.85, -4.87],
            [x + 0.07, 2.4, -4.73],
            timber(),
        );
    }
    b.deco(
        "halfbell well roof",
        [-5.4, 2.4, -5.9],
        [-3.0, 2.5, -3.7],
        roof_tiles(),
    );
    b.deco(
        "halfbell well windlass",
        [-5.0, 1.8, -4.84],
        [-3.4, 1.9, -4.76],
        timber(),
    );
    // Two carts waiting to be loaded, crates and sacks by them.
    for (x, z, yaw) in [(-8.5, -6.5, 12.0_f32), (-1.0, 5.2, -80.0)] {
        cart(b, x, z, yaw);
    }
    for (k, (x, z)) in [(-10.6, -8.6), (-9.8, -9.2), (-10.2, -8.0), (1.0, 3.6)]
        .into_iter()
        .enumerate()
    {
        let s = if k % 2 == 0 { 0.6 } else { 0.5 };
        b.furniture(
            "halfbell crate",
            [x - s * 0.5, 0.0, z - s * 0.5],
            [x + s * 0.5, s, z + s * 0.5],
            8.0,
            true,
        );
    }
    for (x, z) in [(-7.2, -9.6), (-6.6, -9.8), (-6.9, -9.2)] {
        prop(
            b.c,
            "halfbell grain sack",
            Transform::from_translation(b.p(x, 0.3, z)).with_scale(Vec3::new(0.9, 0.62, 0.7)),
            Shape::Sphere {
                radius: 0.4,
                segments: 0,
            },
            mat(MaterialPreset::Plaster, [0.72, 0.64, 0.5]),
        );
    }
    // Lanterns: on the gate's inner pier and by the house door.
    b.light(
        "halfbell gate lantern",
        [-YX + 0.4, 3.0, 2.6],
        900.0,
        10.0,
        [1.0, 0.62, 0.3],
    );
    b.light(
        "halfbell door lantern",
        [HOUSE_X.0 - 0.3, 2.6, 0.2],
        700.0,
        8.0,
        [1.0, 0.62, 0.3],
    );
    // People waiting in the yard lean on the well or stand by the carts.
    for (name, at, f) in [
        (
            "halfbell well lean",
            [-4.2, 0.0, -3.5],
            Vec3::new(0.0, 0.0, -1.0),
        ),
        (
            "halfbell cart lean",
            [-8.0, 0.0, -4.9],
            Vec3::new(0.0, 0.0, -1.0),
        ),
    ] {
        b.spot(
            name,
            at,
            f,
            UseSpot {
                kind: SpotKind::Lean,
                owner: String::new(),
                action: "lean".into(),
                room: String::new(),
                hours: [6.0, 22.0],
            },
        );
    }
}

/// A two-wheeled cart: its bed, wheels, shafts resting on the ground.
fn cart(b: &mut Builder, x: f64, z: f64, yaw: f32) {
    let o = b.p(x, 0.0, z);
    let turn = b.turn() * Quat::from_rotation_y(yaw.to_radians());
    let at = |v: Vec3| o + (turn * v).as_dvec3();
    crate::stage::block(
        b.c,
        "halfbell cart",
        at(Vec3::new(0.0, 0.85, 0.0)),
        [1.5, 0.35, 2.6],
        b.yaw + yaw,
        boards(),
    );
    for sx in [-0.85_f32, 0.85] {
        prop(
            b.c,
            "halfbell cart wheel",
            Transform::from_translation(at(Vec3::new(sx, 0.62, 0.2)))
                .with_rotation(turn * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
            Shape::Cylinder {
                radius: 0.62,
                height: 0.09,
                segments: 0,
            },
            timber(),
        );
        prop(
            b.c,
            "halfbell cart shaft",
            Transform::from_translation(at(Vec3::new(sx * 0.6, 0.45, -2.2)))
                .with_rotation(turn * Quat::from_rotation_x(0.28)),
            Shape::Cuboid {
                size: [0.08, 0.08, 2.2],
            },
            timber(),
        );
    }
}

/// The gate: two piers under a beam and a little roof, the half bell hung from it, the leaves
/// standing open against the wall, the hitching rail and a milestone outside.
fn gate(b: &mut Builder) {
    let x = -YX - WALL_T * 0.5;
    for (z0, z1) in [(-3.1, -2.2), (2.2, 3.1)] {
        b.bx(
            "halfbell gate pier",
            [x - 0.55, 0.0, z0],
            [x + 0.55, 4.0, z1],
            stone(),
        );
    }
    b.bx(
        "halfbell gate beam",
        [x - 0.4, 3.55, -3.1],
        [x + 0.4, 4.0, 3.1],
        timber(),
    );
    // A small tiled roof over the beam, both pitches.
    for s in [-1.0_f32, 1.0] {
        prop(
            b.c,
            "halfbell gate roof",
            Transform::from_translation(b.p(x + f64::from(s) * 0.45, 4.35, 0.0))
                .with_rotation(b.turn() * Quat::from_rotation_z(-s * 0.6)),
            Shape::Cuboid {
                size: [1.2, 0.08, 7.0],
            },
            roof_tiles(),
        );
    }
    // The half bell: a bronze bell on a bracket over the road side of the gate, its other half
    // long gone (a dark, broken face), and its rope.
    let bell = b.p(x - 0.9, 3.0, -1.4);
    prop(
        b.c,
        "Halfbell bell",
        Transform::from_translation(bell).with_rotation(b.turn()),
        Shape::Cone {
            radius: 0.42,
            height: 0.6,
            segments: 0,
        },
        bronze(),
    );
    prop(
        b.c,
        "Halfbell bell crown",
        Transform::from_translation(bell + DVec3::Y * 0.32),
        Shape::Sphere {
            radius: 0.17,
            segments: 0,
        },
        bronze(),
    );
    b.deco(
        "Halfbell bell break",
        [-YX - WALL_T * 0.5 - 0.9 - 0.02, 2.72, -1.84],
        [-YX - WALL_T * 0.5 - 0.9 + 0.44, 3.28, -0.96],
        StandardMaterial::hex(0x2a2018).with_roughness(0.8),
    );
    b.deco(
        "halfbell bell bracket",
        [x - 1.0, 3.5, -1.46],
        [x - 0.2, 3.58, -1.34],
        StandardMaterial::hex(0x222222)
            .with_metallic(0.8)
            .with_roughness(0.5),
    );
    b.deco(
        "halfbell bell rope",
        [x - 0.92, 1.4, -1.42],
        [x - 0.88, 2.7, -1.38],
        straw(),
    );
    // The leaves, open back against the inside of the wall.
    for (z0, z1) in [(-4.4, -2.2), (2.2, 4.4)] {
        b.bx(
            "halfbell gate leaf",
            [x + 0.35, 0.05, z0],
            [x + 0.45, 3.2, z1],
            timber(),
        );
    }
    // Outside: a hitching rail and the milestone.
    for z in [-6.0, -3.6] {
        b.bx(
            "halfbell rail post",
            [x - 2.3, 0.0, z - 0.07],
            [x - 2.16, 1.1, z + 0.07],
            timber(),
        );
    }
    b.bx(
        "halfbell hitching rail",
        [x - 2.3, 0.98, -6.1],
        [x - 2.16, 1.08, -3.5],
        timber(),
    );
    prop(
        b.c,
        "Halfbell milestone",
        Transform::from_translation(b.p(x - 2.0, 0.0, 4.2)),
        Shape::Rock {
            size: [0.5, 1.1, 0.35],
            seed: 41,
            detail: 0,
        },
        stone(),
    );
    notice_board(b);
}

/// The notice board outside the gate, north of it against the yard wall, facing the road:
/// two posts, a board of planks under a little tiled roof, sheets pinned on it.
fn notice_board(b: &mut Builder) {
    let x = -YX - WALL_T - 0.45;
    let (z0, z1) = (5.0, 7.0);
    for z in [z0 + 0.06, z1 - 0.06] {
        b.bx(
            "halfbell notice post",
            [x - 0.06, 0.0, z - 0.06],
            [x + 0.06, 2.35, z + 0.06],
            timber(),
        );
    }
    let board = b.bx(
        NOTICE_BOARD,
        [x - 0.03, 0.95, z0 + 0.12],
        [x + 0.05, 2.05, z1 - 0.12],
        boards(),
    );
    b.c.entity(board)
        .insert(crate::notices::NoticeBoard(HALFBELL_NAME.into()));
    b.deco(
        "halfbell notice roof",
        [x - 0.32, 2.35, z0 - 0.15],
        [x + 0.22, 2.42, z1 + 0.15],
        roof_tiles(),
    );
    // The sheets: parchment, one wanted poster with its dark band, a scrap or two.
    let paper = || mat(MaterialPreset::Plaster, [0.86, 0.8, 0.66]).with_roughness(0.9);
    for (z, y, w, h) in [
        (5.35, 1.55, 0.36, 0.44),
        (5.85, 1.62, 0.32, 0.46),
        (6.35, 1.5, 0.38, 0.36),
        (5.6, 1.12, 0.3, 0.26),
        (6.4, 1.08, 0.24, 0.2),
        (6.75, 1.7, 0.2, 0.28),
    ] {
        b.deco(
            "halfbell notice",
            [x - 0.045, y - h * 0.5, z - w * 0.5],
            [x - 0.035, y + h * 0.5, z + w * 0.5],
            paper(),
        );
    }
    b.deco(
        "halfbell notice band",
        [x - 0.05, 1.74, 5.7],
        [x - 0.044, 1.8, 6.0],
        StandardMaterial::hex(0x5a1810).with_roughness(0.9),
    );
}

/// The common house's shell: stone walls with a door and windows, the roof.
fn house(b: &mut Builder) {
    let (x0, x1) = HOUSE_X;
    let (z0, z1) = HOUSE_Z;
    let t = 0.5;
    b.room(
        COMMON,
        &[(
            [x0 + t * 0.5, 0.0, z0 + t * 0.5],
            [x1 - t * 0.5, HOUSE_H, z1 - t * 0.5],
        )],
        FireRoom {
            lining: Lining::Timber,
            lining_kg_m2: 6.0,
            pace: 3.0,
        },
        -1.0,
    );
    // West wall (onto the yard): the door, two windows.
    b.wall(
        "halfbell house wall",
        0,
        x0,
        (z0 - t * 0.5, z1 + t * 0.5),
        (0.0, HOUSE_H),
        t,
        &[
            [-4.9, -3.9, 1.0, 2.1],
            [-1.65, -0.35, 0.0, 2.15],
            [2.3, 3.3, 1.0, 2.1],
        ],
        stone(),
        None,
    );
    for (z, room) in [(-4.4, COMMON), (2.8, COMMON)] {
        b.window(
            "halfbell window",
            [x0, 1.55, z],
            -90.0,
            [0.5, 0.55],
            (room, ""),
        );
    }
    b.door(
        "halfbell door",
        [x0, 1.075, -1.0],
        -90.0,
        [0.65, 1.075],
        100.0,
        true,
        (COMMON, ""),
    );
    // The ends; the back is the yard's east wall.
    for z in [z0, z1] {
        b.wall(
            "halfbell house wall",
            2,
            z,
            (x0 - t * 0.5, x1 + t * 0.5),
            (0.0, HOUSE_H),
            t,
            &[],
            stone(),
            None,
        );
    }
    b.wall(
        "halfbell house wall",
        0,
        x1,
        (z0 + t * 0.5, z1 - t * 0.5),
        (0.0, HOUSE_H),
        t,
        &[],
        stone(),
        None,
    );
    // Floor boards, a timber ceiling under the roof.
    b.bx(
        "halfbell house floor",
        [x0, -0.05, z0],
        [x1, 0.06, z1],
        boards(),
    );
    b.deco(
        "halfbell house ceiling",
        [x0, HOUSE_H - 0.05, z0],
        [x1, HOUSE_H, z1],
        boards(),
    );
    for z in [-4.5, -1.5, 1.5, 4.0] {
        b.deco(
            "halfbell beam",
            [x0, HOUSE_H - 0.3, z - 0.12],
            [x1, HOUSE_H - 0.05, z + 0.12],
            timber(),
        );
    }
    // The roof: two pitches with the ridge along z, gable ends of plaster and timber.
    let cx = (x0 + x1) * 0.5;
    let half = (x1 - x0) * 0.5 + 0.5;
    let rise = 2.6;
    let a = (rise / half).atan() as f32;
    let len = (half * half + rise * rise).sqrt() as f32;
    for s in [-1.0_f32, 1.0] {
        prop(
            b.c,
            "halfbell roof",
            Transform::from_translation(b.p(
                cx + f64::from(s) * half * 0.5,
                HOUSE_H + rise * 0.5,
                (z0 + z1) * 0.5,
            ))
            .with_rotation(b.turn() * Quat::from_rotation_z(-s * a)),
            Shape::Cuboid {
                size: [len + 0.2, 0.14, (z1 - z0) as f32 + 1.0],
            },
            roof_tiles(),
        );
    }
    for z in [z0, z1] {
        // The gable: a stack of boxes narrowing to the ridge.
        for k in 0..6 {
            let f = f64::from(k) / 6.0;
            let w = (half - 0.5) * (1.0 - f);
            let y = HOUSE_H + rise * f;
            b.deco(
                "halfbell gable",
                [cx - w, y, z - 0.2],
                [cx + w, y + rise / 6.0, z + 0.2],
                plaster(),
            );
        }
    }
    // A chimney up the back from the hearth.
    b.bx(
        "halfbell chimney",
        [x1 - 0.9, HOUSE_H, -1.6],
        [x1 - 0.1, HOUSE_H + rise + 1.0, -0.4],
        stone(),
    );
    // A sign over the door: the bell.
    b.deco(
        "halfbell sign",
        [x0 - 0.9, 2.5, -1.9],
        [x0 - 0.86, 3.1, -1.1],
        timber(),
    );
}

/// Inside the common house: the hearth, the long table and benches, the counter, beds by the
/// north end to rent, a lamp or two.
fn common_room(b: &mut Builder) {
    let (x0, x1) = HOUSE_X;
    let (_, z1) = HOUSE_Z;
    let back = x1 - 0.25;
    // The hearth in the back wall, its fire and glow.
    b.bx(
        "halfbell hearth",
        [back - 0.7, 0.0, -2.1],
        [back, 1.4, 0.1],
        stone(),
    );
    b.deco(
        "halfbell hearth fire",
        [back - 0.75, 0.06, -1.6],
        [back - 0.6, 0.45, -0.4],
        StandardMaterial::hex(0x2a1a10).with_emissive([1.0, 0.42, 0.12], 2.5),
    );
    b.light(
        "halfbell hearth glow",
        [back - 1.1, 0.6, -1.0],
        1500.0,
        8.0,
        [1.0, 0.5, 0.22],
    );
    b.spot(
        "halfbell hearth spot",
        [back - 1.3, 0.0, -1.0],
        Vec3::X,
        UseSpot {
            kind: SpotKind::Hearth,
            owner: HOUSEHOLD.into(),
            action: String::new(),
            room: COMMON.into(),
            hours: [6.0, 23.0],
        },
    );
    // The long table down the middle and its benches; a seat at each place.
    let (tx, tz0, tz1) = (9.0, -5.6, 0.8);
    b.furniture(
        "halfbell table",
        [tx - 0.45, 0.0, tz0],
        [tx + 0.45, 0.78, tz1],
        40.0,
        true,
    );
    for side in [-1.0, 1.0] {
        let bx = tx + side * 0.95;
        b.furniture(
            "halfbell bench",
            [bx - 0.18, 0.0, tz0 + 0.2],
            [bx + 0.18, 0.45, tz1 - 0.2],
            12.0,
            true,
        );
        for k in 0..4 {
            let z = tz0 + 0.9 + 1.5 * f64::from(k);
            b.spot(
                &format!("halfbell seat {}", k + 1),
                [bx, 0.0, z],
                Vec3::new(-side as f32, 0.0, 0.0),
                UseSpot {
                    kind: SpotKind::Chair,
                    owner: String::new(),
                    action: "sit".into(),
                    room: COMMON.into(),
                    hours: [6.0, 23.0],
                },
            );
        }
    }
    for (name, at) in [
        ("halfbell jug", [tx, 0.78, -3.0]),
        ("halfbell bread", [tx + 0.1, 0.78, -1.2]),
    ] {
        b.item(
            name,
            if name.ends_with("bread") {
                "ration"
            } else {
                "ale"
            },
            1,
            at,
            20.0,
        );
    }
    // The counter by the door, Imke's place behind it.
    b.furniture(
        "halfbell counter",
        [x0 + 0.4, 0.0, 2.9],
        [x0 + 2.6, 1.05, 3.5],
        30.0,
        true,
    );
    b.spot(
        "halfbell counter spot",
        [x0 + 1.5, 0.0, 4.1],
        Vec3::new(0.0, 0.0, -1.0),
        UseSpot {
            kind: SpotKind::Counter,
            owner: HOUSEHOLD.into(),
            action: String::new(),
            room: COMMON.into(),
            hours: [6.0, 23.0],
        },
    );
    // Three beds along the north end, rented by the night.
    for (k, x) in [9.6, 11.0, 12.4].into_iter().enumerate() {
        let (z0, z1) = (z1 - 0.25 - 2.0, z1 - 0.25);
        let bed = b.furniture(
            "halfbell bed",
            [x - 0.45, 0.0, z0],
            [x + 0.45, 0.3, z1],
            20.0,
            true,
        );
        b.c.entity(bed).insert(crate::beds::Bed { rent: BED_RENT });
        b.deco(
            "halfbell blanket",
            [x - 0.43, 0.3, z0],
            [x + 0.43, 0.46, z1 - 0.35],
            StandardMaterial::hex(if k == 1 { 0x3e5a4a } else { 0x6a4a2a }).with_roughness(0.95),
        );
        b.deco(
            "halfbell bolster",
            [x - 0.4, 0.3, z1 - 0.35],
            [x + 0.4, 0.52, z1 - 0.05],
            StandardMaterial::hex(0xd8d0bc).with_roughness(0.95),
        );
        b.spot(
            &format!("halfbell bed {}", k + 1),
            [x, 0.0, (z0 + z1) * 0.5],
            Vec3::new(0.0, 0.0, -1.0),
            UseSpot {
                kind: SpotKind::Bed,
                owner: String::new(),
                action: "sleep".into(),
                room: COMMON.into(),
                hours: [21.0, 6.0],
            },
        );
    }
    b.light(
        "halfbell lamp",
        [9.0, 2.6, -2.5],
        500.0,
        7.0,
        [1.0, 0.66, 0.34],
    );
    b.light(
        "halfbell lamp",
        [11.0, 2.6, 3.0],
        350.0,
        6.0,
        [1.0, 0.66, 0.34],
    );
}

/// The stable along the north wall: open to the yard behind a row of posts, a lean-to roof,
/// stalls with mangers, straw, a trough.
fn stable(b: &mut Builder) {
    let (x0, x1) = STABLE_X;
    let back = YZ;
    let front = STABLE_FRONT;
    b.room(
        STABLE,
        &[([x0, 0.0, front], [x1, 3.0, back])],
        FireRoom {
            lining: Lining::Timber,
            lining_kg_m2: 14.0,
            pace: 3.0,
        },
        -0.6,
    );
    // Posts along the open front, the ends boarded.
    let n = 6;
    for k in 0..=n {
        let x = x0 + (x1 - x0) * f64::from(k) / f64::from(n);
        b.bx(
            "halfbell stable post",
            [x - 0.1, 0.0, front - 0.1],
            [x + 0.1, 3.0, front + 0.1],
            timber(),
        );
    }
    for x in [x0, x1] {
        b.wall(
            "halfbell stable end",
            0,
            x,
            (front, back),
            (0.0, 3.0),
            0.12,
            &[],
            boards(),
            Some(STABLE),
        );
    }
    b.deco(
        "halfbell stable plate",
        [x0, 2.9, front - 0.12],
        [x1, 3.1, front + 0.12],
        timber(),
    );
    // The lean-to roof from the wall top down over the posts.
    let (h_back, h_front) = (WALL_H + 1.3, 3.1);
    let run = back + WALL_T - front + 0.8;
    let a = ((h_back - h_front) / run).atan() as f32;
    prop(
        b.c,
        "halfbell stable roof",
        Transform::from_translation(b.p(
            (x0 + x1) * 0.5,
            (h_back + h_front) * 0.5 + 0.1,
            front - 0.8 + run * 0.5,
        ))
        .with_rotation(b.turn() * Quat::from_rotation_x(a)),
        Shape::Cuboid {
            size: [(x1 - x0) as f32 + 0.6, 0.12, run as f32 / a.cos() + 0.2],
        },
        roof_tiles(),
    );
    b.deco(
        "halfbell stable back",
        [x0, WALL_H, back],
        [x1, h_back, back + WALL_T],
        boards(),
    );
    // Stalls: low board partitions, a manger at the back of each, straw on the floor.
    for k in 1..n {
        let x = x0 + (x1 - x0) * f64::from(k) / f64::from(n);
        b.lined(
            "halfbell stall",
            [x - 0.04, 0.0, front + 0.9],
            [x + 0.04, 1.35, back],
            boards(),
            STABLE,
        );
    }
    for k in 0..n {
        let x = x0 + (x1 - x0) * (f64::from(k) + 0.5) / f64::from(n);
        b.furniture(
            "halfbell manger",
            [x - 0.7, 0.7, back - 0.55],
            [x + 0.7, 1.1, back - 0.05],
            8.0,
            true,
        );
        prop(
            b.c,
            "halfbell straw",
            Transform::from_translation(b.p(x, 0.04, (front + back) * 0.5 + 0.4))
                .with_scale(Vec3::new(1.0, 0.08, 1.2)),
            Shape::Sphere {
                radius: 1.0,
                segments: 0,
            },
            straw(),
        );
    }
    // A hay heap at the west end and a trough along the front.
    prop(
        b.c,
        "halfbell hay",
        Transform::from_translation(b.p(x0 + 1.2, 0.5, back - 1.4))
            .with_scale(Vec3::new(1.2, 0.7, 1.1)),
        Shape::Sphere {
            radius: 1.0,
            segments: 0,
        },
        straw(),
    );
    b.bx(
        "halfbell trough",
        [x1 - 6.0, 0.0, front - 0.9],
        [x1 - 3.6, 0.6, front - 0.4],
        timber(),
    );
    b.deco(
        "halfbell trough water",
        [x1 - 5.9, 0.5, front - 0.82],
        [x1 - 3.7, 0.52, front - 0.48],
        StandardMaterial::hex(0x18282e).with_roughness(0.05),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine::world::interior::Indoors;

    fn app() -> App {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins(engine::world::WorldPlugin);
        app.insert_resource(Site::VALLEY);
        crate::beds::register(&mut app);
        crate::doors::register(&mut app);
        app.add_systems(Startup, build);
        app.update_n(3);
        app
    }

    #[test]
    fn the_caravanserai_has_its_rooms_beds_to_rent_and_its_bell() {
        let mut app = app();
        let at = |x: f64, z: f64| Site::VALLEY.at(HALFBELL + DVec3::new(x, 1.0, z));
        assert_eq!(
            Site::VALLEY.at(HALFBELL),
            DVec3::new(48.0, 0.0, -250.0),
            "on the empty pad by the south road"
        );
        let indoors = app.world.resource::<Indoors>();
        for (p, room) in [
            (at(9.0, -1.0), Some(COMMON)),
            (at(-4.0, 9.0), Some(STABLE)),
            (at(-4.0, 0.0), None),
        ] {
            assert_eq!(indoors.room_at(p).map(|r| r.name.as_str()), room, "{p:?}");
        }
        let mut q = app
            .world
            .query::<(&crate::beds::Bed, &engine::world::Interactable)>();
        let beds: Vec<_> = q.iter(&app.world).collect();
        assert_eq!(beds.len(), 3, "three beds by the night");
        assert!(
            beds.iter()
                .all(|(b, i)| b.rent == BED_RENT && i.verb.contains("Rent"))
        );
        let mut names = app.world.query::<&Name>();
        let names: Vec<String> = names
            .iter(&app.world)
            .map(|n| n.as_str().to_string())
            .collect();
        for n in [
            "Halfbell bell",
            "halfbell door",
            HALFBELL_NAME,
            NOTICE_BOARD,
        ] {
            assert!(names.iter().any(|x| x == n), "{n}");
        }
        // The board outside the gate, on the road side of the wall, with its notices.
        let mut q = app
            .world
            .query::<(&Name, &crate::notices::NoticeBoard, &Transform)>();
        let (_, board, t) = q.iter(&app.world).next().expect("a notice board");
        assert_eq!(board.0, HALFBELL_NAME);
        let local = t.translation - Site::VALLEY.at(HALFBELL);
        assert!(local.x < -YX - WALL_T, "outside the wall: {local:?}");
        assert!(!crate::notices::on_board(&app.world, &board.0).is_empty());
    }
}
