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
use engine::world::{Combustible, SpotKind, UseSpot};
use engine_fire::rooms::{FireRoom, Lining};
use engine_fire::{BurnTime, Charring, FlameShape};

use showcase::cottage::{self, Cottage, CottageLook, Face, FixedOpening, HouseSpec};

use crate::builder::{Builder, FurnitureLook, MATTRESS, boards, flags, stone, timber};
use crate::lamps::{GATE_LANTERN_LM, HALL_LANTERN_LM, Hook, LitHours, ROOM_LANTERN_LM, lantern};
use crate::stage::{Site, mat, prop};
use showcase::furniture::Kind;

/// The yard's middle on the ground, in the farm's frame (world 48, 0, -250).
pub const HALFBELL: DVec3 = DVec3::new(-77.0, 0.0, -215.0);
/// Its outer half size (x, z), the gate's piers and the hitching rail outside included.
pub const HALFBELL_HALF: [f64; 2] = [16.5, 12.0];
pub const HALFBELL_NAME: &str = "halfbell";
pub const COMMON: &str = "halfbell.common";
pub const STABLE: &str = "halfbell.stable";
/// The hands' bunkhouse against the common house's south end, and the yard (outdoor spots).
pub const BUNKS: &str = "halfbell.bunks";
pub const YARD: &str = "halfbell.yard";
/// Bunks in the bunkhouse: Imke and her hands who sleep at night (the guards sleep by day).
pub const BUNK_COUNT: usize = 8;
/// The board outside the gate (the quests use it by this name).
pub const NOTICE_BOARD: &str = "Halfbell notice board";
/// Imke's household: the counter and the hearth.
pub const HOUSEHOLD: &str = "household.dunmore";
/// A bed for the night, chits.
pub const BED_RENT: u32 = 8;
/// The lockup against the yard's south wall: the guard's room behind its door, and the cell
/// behind the bars (where the story keeps a prisoner).
pub const LOCKUP: &str = "halfbell.lockup";
pub const CELL: &str = "halfbell.lockup.cell";
/// The cell's barred door, by which the story locks it (`game.door`).
pub const CELL_DOOR: &str = "halfbell cell door";
/// The lockup's door onto the yard.
pub const LOCKUP_DOOR: &str = "halfbell lockup door";
/// The cell door's lock: Adept, four pins.
pub const CELL_LOCK: u32 = 55;
/// Its key (an item), and whose the lock and the key are.
pub const CELL_KEY: &str = "halfbell_cell_key";
pub const WATCH: &str = "the Halfbell watch";
/// The lockup's keeper (a person record), who sleeps on the cot in the guard's room.
pub const KEEPER: &str = "npc.corran";

/// Halfbell's woodpile (the middle of its foot, against the north wall behind the farrier's
/// corner) and its chopping block (its foot), in the yard's frame (woodcut.rs).
pub const WOODPILE_AT: [f64; 3] = [10.7, 0.0, 10.61];
pub const CHOPPING_BLOCK: [f64; 3] = [10.7, 0.0, 9.4];
/// Who pays for the wood split at Halfbell.
const WOOD_PAYER: &str = "Imke Dunmore";

/// Where the hay wain stands in the yard (x, z, the yard's frame), and a bale on it (across the
/// bed, high, along it, m).
pub const HAY_WAIN: [f64; 2] = [-8.6, 3.0];
const BALE: [f32; 3] = [1.15, 0.42, 0.78];

/// The yard wall: inside half sizes, height, thickness.
const YX: f64 = 14.0;
const YZ: f64 = 11.0;
const WALL_H: f64 = 2.6;
const WALL_T: f64 = 0.6;
/// The common house against the east wall: its walls' middles in x and z (0.5 m thick).
const HOUSE_X: (f64, f64) = (5.0, YX - 0.25);
const HOUSE_Z: (f64, f64) = (-7.0, 5.0);
const HOUSE_H: f64 = 3.4;
/// The common house's walls' thickness.
const HOUSE_T: f64 = 0.5;
/// Its door and windows in the west wall, along z (and up): onto the yard.
const HOUSE_DOOR: [f64; 4] = [-1.65, -0.35, 0.0, 2.15];
const HOUSE_WINDOWS: [[f64; 4]; 2] = [[-4.9, -3.9, 1.0, 2.1], [2.3, 3.3, 1.0, 2.1]];
/// Where its chimney stands (x, z), over the hearth in the back wall.
const FLUE_XZ: [f64; 2] = [HOUSE_X.1 - 0.5, -1.0];

/// The common house's middle (x, z).
fn house_mid() -> DVec2 {
    DVec2::new((HOUSE_X.0 + HOUSE_X.1) * 0.5, (HOUSE_Z.0 + HOUSE_Z.1) * 0.5)
}

/// The common house's outside: one of the village's houses fitted round its walls, its door
/// and windows where the room has them, the chimney over the hearth. The shell's front (+Z)
/// faces the yard (-x), so it stands turned a quarter round: its x is z here, its z is -x
/// (from the house's middle).
pub fn shell() -> HouseSpec {
    let mid = house_mid();
    let inner = Vec2::new(
        (HOUSE_Z.1 - HOUSE_Z.0 - HOUSE_T) as f32,
        (HOUSE_X.1 - HOUSE_X.0 - HOUSE_T) as f32,
    );
    let mut s = cottage::plan(0x4a1f_be11, inner, HOUSE_T as f32, HOUSE_H as f32, false);
    s.door_leaf = false;
    s.glass = false;
    s.pitch_deg = 42.0;
    s.shutters = true;
    s.chimney_xz = Some(Vec2::new(
        (FLUE_XZ[1] - mid.y) as f32,
        -(FLUE_XZ[0] - mid.x) as f32,
    ));
    let o = |[a, b, y0, y1]: [f64; 4], door: bool| FixedOpening {
        face: Face::Front,
        along: ((a - mid.y) as f32, (b - mid.y) as f32),
        y: (y0 as f32, y1 as f32),
        door,
        bare: false,
    };
    s.fixed = vec![o(HOUSE_DOOR, true)];
    s.fixed.extend(HOUSE_WINDOWS.map(|w| o(w, false)));
    s
}
/// The lockup inside: x from..to (between the wash copper and the bunkhouse door), its front
/// wall's inner face (z), and the bars between the guard's room and the cell (x).
const LOCKUP_X: (f64, f64) = (-0.8, 3.0);
const LOCKUP_FRONT: f64 = -8.3;
const BARS_X: f64 = 0.9;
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
        let flue = house(&mut b);
        common_room(&mut b, flue);
        stable(&mut b);
        bunkhouse(&mut b);
        lockup(&mut b);
        work(&mut b);
        walls_and_roofs(&mut b);
        b.c.spawn((
            Name::new(HALFBELL_NAME),
            Transform::from_translation(site.at(HALFBELL)),
        ));
    }
    queue.apply(world);
}

/// The yard's floor as the Valley lays it into the ground: packed earth from wall to wall,
/// in strips along the yard (each strip's rounded ends reach the walls, no further), with the
/// track out through the gate. Points relative to the site's origin, and widths.
pub fn yard_ways() -> Vec<(Vec<[f64; 2]>, f64)> {
    let at = |x: f64, z: f64| [HALFBELL.x + x, HALFBELL.z + z];
    let w = 4.4;
    let mut out: Vec<(Vec<[f64; 2]>, f64)> = Vec::new();
    let mut z = -YZ + w * 0.5;
    while z < YZ {
        let z_here = z.min(YZ - w * 0.5);
        out.push((vec![at(-YX + w * 0.5, z_here), at(YX - w * 0.5, z_here)], w));
        z += w * 0.8;
    }
    // Out through the gate to the lane.
    out.push((vec![at(-YX + 1.0, 0.0), at(-YX - 6.0, 0.0)], 4.0));
    out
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
    // The yard's floor: packed earth with setts down the middle from the gate.
    b.deco(
        "halfbell setts",
        [-YX, 0.0, -1.8],
        [HOUSE_X.0, 0.03, 1.8],
        flags(),
    );
    // The well: its solids here, drawn as a round stone head under a little ridged roof on
    // two posts with its windlass (`well_head`).
    let well = b.bx(
        "halfbell well",
        [-5.0, 0.0, -5.6],
        [-3.4, 0.85, -4.0],
        stone(),
    );
    b.c.entity(well).remove::<MeshRenderer>();
    b.deco(
        "halfbell well water",
        [-4.6, 0.6, -5.2],
        [-3.8, 0.62, -4.4],
        StandardMaterial::hex(0x14232a).with_roughness(0.05),
    );
    for x in [-4.92, -3.48] {
        let post = b.bx(
            "halfbell well post",
            [x - 0.07, 0.85, -4.87],
            [x + 0.07, 2.4, -4.73],
            timber(),
        );
        b.c.entity(post).remove::<MeshRenderer>();
    }
    well_head(b, Vec3::new(-4.2, 0.0, -4.8));
    // Two carts waiting to be loaded, crates and sacks by them.
    for (x, z, yaw) in [(-8.5, -6.5, 12.0_f32), (-1.0, 5.2, -80.0)] {
        cart(b, x, z, yaw);
    }
    // A wain of hay in from the fields by the stable, its bales to go up into the loft.
    hay_wain(b, HAY_WAIN[0], HAY_WAIN[1]);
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
    // Lanterns on iron arms, lit from dusk to dawn: one on each pier of the gate (the road's
    // side for whoever comes late, the yard's side), one by the house door.
    let gx = -YX - WALL_T * 0.5;
    for (side, z) in [(1.0, 2.65), (-1.0, -2.65)] {
        b.hung_lantern(
            "halfbell gate lantern",
            [gx + side * 1.05, 3.0, z],
            Hook::Arm([gx + side * 0.55, 3.0, z]),
            lantern(GATE_LANTERN_LM),
            1.3,
            LitHours::between(17.0, 7.0),
        );
    }
    b.hung_lantern(
        "halfbell door lantern",
        [HOUSE_X.0 - 0.7, 2.6, 0.2],
        Hook::Arm([HOUSE_X.0 - 0.25, 2.6, 0.2]),
        lantern(GATE_LANTERN_LM),
        1.15,
        LitHours::between(17.0, 7.0),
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
                room: YARD.into(),
                hours: [6.0, 22.0],
            },
        );
    }
}

/// Halfbell's well head at `c`: a round coped stone head, two posts, the beam and the
/// windlass under a little ridged tiled roof, the bucket on the coping.
fn well_head(b: &mut Builder, c: Vec3) {
    use showcase::outbuilding::{self as ob, Kit, LeanRoof, RoofTop, RoundWall};
    let mut k = Kit::new();
    k.place(ob::at(c, 0.0), |k| {
        ob::round_wall(
            k,
            &RoundWall {
                r: 0.8,
                t: 0.26,
                bottom: -0.2,
                top: 0.85,
                coping: true,
                seed: 0x4a1f_0500,
            },
        );
        for x in [-0.72f32, 0.72] {
            ob::log_post(
                k,
                Vec3::new(x, 0.0, 0.0),
                2.4,
                0.07,
                0x4a1f_0501 + (x > 0.0) as u64,
            );
        }
        ob::rail(
            k,
            Vec3::new(-0.8, 2.38, 0.0),
            Vec3::new(0.8, 2.38, 0.0),
            0.1,
            0.12,
            0x4a1f_0503,
        );
        ob::rail(
            k,
            Vec3::new(-0.68, 1.6, 0.0),
            Vec3::new(0.68, 1.6, 0.0),
            0.14,
            0.14,
            0x4a1f_0504,
        );
        for (yaw, top_edge) in [(0.0, RoofTop::Ridge), (std::f32::consts::PI, RoofTop::Open)] {
            k.place(ob::at(Vec3::ZERO, yaw), |k| {
                ob::lean_roof(
                    k,
                    &LeanRoof {
                        x: (-1.05, 1.05),
                        eaves: Vec2::new(0.85, 2.3),
                        top: Vec2::new(0.0, 2.8),
                        rafters: true,
                        top_edge,
                        seed: 0x4a1f_0505,
                    },
                );
            });
        }
        k.place(ob::at(Vec3::new(0.6, 0.85, 0.3), 0.6), |k| {
            showcase::roomkit::bucket(k, 0.15, 0.3, 0x4a1f_0506);
        });
    });
    b.c.spawn((
        Name::new("halfbell well head"),
        Transform::from_translation(b.p(0.0, 0.0, 0.0)).with_rotation(b.turn()),
        Cottage {
            parts: k.finish(),
            look: CottageLook {
                plaster: 0,
                timber: 0,
                roof: 5,
                slate: false,
            },
        },
    ));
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

/// A wain loaded with hay bales, its shafts down toward the gate. The bales burn as dry hay
/// does, fast and high (the fire module; a torch swung at them lights them, and the yard's
/// buckets come from the well: wells.rs).
fn hay_wain(b: &mut Builder, x: f64, z: f64) {
    cart(b, x, z, 90.0);
    let o = b.p(x, 0.0, z);
    let turn = b.turn() * Quat::from_rotation_y(90f32.to_radians());
    let at = |v: Vec3| o + (turn * v).as_dvec3();
    // The cart's bed top.
    let bed = 0.85 + 0.175;
    for (along, layer, twist) in [
        (-0.82_f32, 0.0_f32, 2.0_f32),
        (0.0, 0.0, -3.0),
        (0.82, 0.0, 1.5),
        (-0.4, 1.0, -4.0),
        (0.42, 1.0, 3.0),
    ] {
        let y = bed + BALE[1] * (0.5 + layer);
        let t = Transform::from_translation(at(Vec3::new(0.0, y, along)))
            .with_rotation(turn * Quat::from_rotation_y(twist.to_radians()));
        let e = prop(
            b.c,
            "halfbell hay bale",
            t,
            Shape::RoundedCuboid {
                size: BALE,
                radius: 0.06,
                segments: 2,
            },
            straw(),
        );
        b.c.entity(e).insert((
            Combustible {
                fuel_kg: 14.0,
                moisture: 0.1,
                ignition_c: 260.0,
                ..Default::default()
            },
            BurnTime(75.0),
            FlameShape {
                radius: 0.62,
                height: 1.9,
                offset: [0.0, -BALE[1] * 0.5, 0.0],
            },
            Charring {
                shrink: 0.35,
                char_secs: 30.0,
                ..Default::default()
            },
        ));
    }
}

/// The gate: two piers under a beam and a little roof, the half bell hung from it, the leaves
/// (swung back against the wall by day, shut and barred at night: [`crate::gates`]), the
/// hitching rail and a milestone outside.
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
    // The leaves, hung just inside the piers: by day swung back against the inside of the
    // wall, at night shut and barred.
    crate::gates::build(b, x + 0.62);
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
    // The solids keep their colliders (the board carries the notices); what is seen is the
    // village kit's board under its shingled roof, sheets pinned on it, facing the road (-X).
    for z in [z0 + 0.06, z1 - 0.06] {
        let post = b.bx(
            "halfbell notice post",
            [x - 0.06, 0.0, z - 0.06],
            [x + 0.06, 2.35, z + 0.06],
            timber(),
        );
        b.c.entity(post).remove::<MeshRenderer>();
    }
    let board = b.bx(
        NOTICE_BOARD,
        [x - 0.03, 0.95, z0 + 0.12],
        [x + 0.05, 2.05, z1 - 0.12],
        boards(),
    );
    b.c.entity(board)
        .insert(crate::notices::NoticeBoard(HALFBELL_NAME.into()))
        .remove::<MeshRenderer>();
    let mut k = showcase::outbuilding::Kit::new();
    showcase::waykit::notice_board(&mut k, (z1 - z0 - 0.26) as f32, 2.35, 0x0b0a);
    let turn = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
    b.c.spawn((
        Name::new("halfbell notice board kit"),
        Transform::from_translation(b.p(x + 0.01, 0.0, (z0 + z1) * 0.5))
            .with_rotation(b.turn() * turn),
        Cottage {
            parts: k.finish(),
            look: CottageLook {
                timber: showcase::waykit::WEATHERED,
                ..Default::default()
            },
        },
    ));
}

/// The common house: stone walls with a door and windows, the village shell round them; the
/// flue's top.
fn house(b: &mut Builder) -> DVec3 {
    let (x0, x1) = HOUSE_X;
    let (z0, z1) = HOUSE_Z;
    let t = HOUSE_T;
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
        &[HOUSE_WINDOWS[0], HOUSE_DOOR, HOUSE_WINDOWS[1]],
        stone(),
        None,
    );
    for (z, room) in HOUSE_WINDOWS.map(|w| ((w[0] + w[1]) * 0.5, COMMON)) {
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
        [x0, 1.075, (HOUSE_DOOR[0] + HOUSE_DOOR[1]) * 0.5],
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
    // The shell: plinth, frame, plaster, windows, the tiled roof and the chimney, in the
    // village's materials; the chimney's stack a solid from the ceiling to the pots' tops.
    let shell = cottage::house(&shell(), false);
    let mid = house_mid();
    let turn = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
    b.c.spawn((
        Name::new("halfbell shell"),
        Transform::from_translation(b.p(mid.x, 0.0, mid.y)).with_rotation(b.turn() * turn),
        Cottage {
            parts: shell.parts,
            look: CottageLook {
                plaster: 3,
                timber: 1,
                roof: 5,
                slate: false,
            },
        },
    ));
    let flue = DVec3::new(mid.x, 0.0, mid.y) + (turn * shell.chimney_top).as_dvec3();
    let stack = b.bx(
        "halfbell chimney",
        [flue.x - 0.27, HOUSE_H, flue.z - 0.33],
        [flue.x + 0.27, flue.y, flue.z + 0.33],
        stone(),
    );
    b.c.entity(stack).remove::<MeshRenderer>();
    // A sign over the door: the bell.
    b.deco(
        "halfbell sign",
        [x0 - 0.9, 2.5, -1.9],
        [x0 - 0.86, 3.1, -1.1],
        timber(),
    );
    flue
}

/// Inside the common house: the hearth, the long table and benches, the counter, beds by the
/// north end to rent, a lamp or two.
fn common_room(b: &mut Builder, flue: DVec3) {
    let (x0, x1) = HOUSE_X;
    let (_, z1) = HOUSE_Z;
    let back = x1 - 0.25;
    // The hearth in the back wall: an open fireplace with a kept fire, its smoke up the
    // chimney.
    b.fireplace(
        "halfbell hearth",
        [back - 0.325, 0.0, -1.0],
        Vec3::NEG_X,
        [1.2, 0.95, 0.65],
        0.5,
        HOUSE_H,
        flue.to_array(),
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
            hours: [4.0, 23.0],
        },
    );
    // The long table down the middle and its benches; a seat at each place.
    let (tx, tz0, tz1) = (9.0, -5.6, 0.8);
    // A dice tray at its north end, played from the east bench.
    crate::dice::board(b, COMMON, [tx - 0.05, 0.78, 0.45], 90.0, 1.5, 0.78);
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
            owner: "npc.imke_dunmore".into(),
            action: String::new(),
            room: COMMON.into(),
            hours: [6.0, 23.0],
        },
    );
    // The slate on the wall behind it, the night's word for the gate chalked on it.
    crate::gates::slate(b, [x0 + 2.2, 1.5, z1 - 0.25 - 0.013]);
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
        b.c.entity(bed).insert(crate::beds::Bed {
            rent: BED_RENT,
            inn: "halfbell",
        });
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
    // Lanterns on chains from the ceiling, kept lit for whoever comes in off the road.
    for (x, z) in [(9.0, -2.5), (11.0, 3.0)] {
        b.hung_lantern(
            "halfbell lantern",
            [x, 2.75, z],
            Hook::Chain(HOUSE_H),
            lantern(HALL_LANTERN_LM),
            1.1,
            LitHours::always(),
        );
    }
    common_dressing(b);
}

/// The common room's lining and things: limewash over the walls (the hearth's stone breast
/// left bare), board wainscot round the room, a straw tick, bolster and blanket on each
/// rented bed, travellers' boots at their feet, a peg rail by the door with cloaks and a hat,
/// split logs stacked by the hearth with a bucket, bowls and tankards down the long table.
fn common_dressing(b: &mut Builder) {
    use showcase::outbuilding::{self as ob, Kit};
    use showcase::roomkit::{self as rk, WOOLS};
    use std::f32::consts::{FRAC_PI_2, PI};
    let t = HOUSE_T as f32 * 0.5;
    let (x0, x1) = (HOUSE_X.0 as f32 + t, HOUSE_X.1 as f32 - t);
    let (z0, z1) = (HOUSE_Z.0 as f32 + t, HOUSE_Z.1 as f32 - t);
    let h = HOUSE_H as f32 - 0.05;
    let (inset, wain) = (0.015, 0.95);
    let mut k = Kit::new();
    // The west wall, from the north end south: the windows and the door.
    let west = |z: f32| z1 - z;
    let hole = |o: [f64; 4]| {
        let (a, b2) = (west(o[0] as f32), west(o[1] as f32));
        [a.min(b2), a.max(b2), o[2] as f32, o[3] as f32]
    };
    let west_holes = [
        hole(HOUSE_DOOR),
        hole(HOUSE_WINDOWS[0]),
        hole(HOUSE_WINDOWS[1]),
    ];
    let door = west_holes[0];
    k.place(ob::at(Vec3::new(x0 + inset, 0.0, z1), FRAC_PI_2), |k| {
        rk::limewash(k, z1 - z0, h, &west_holes, 0xc0aa_0001);
    });
    for (a, b2) in [(0.0, door[0]), (door[1], z1 - z0)] {
        k.place(
            ob::at(Vec3::new(x0 + inset + 0.005, 0.0, z1 - a), FRAC_PI_2),
            |k| {
                rk::wainscot(k, b2 - a, wain, 0xc0aa_0002 ^ a.to_bits() as u64);
            },
        );
    }
    // The pegs between the door and the north window.
    let rail = (hole(HOUSE_WINDOWS[1])[1] + 0.25, door[0] - 0.25);
    k.place(
        ob::at(Vec3::new(x0 + inset + 0.002, 0.0, z1 - rail.0), FRAC_PI_2),
        |k| {
            let pegs = rk::peg_rail(k, rail.1 - rail.0, 1.62, 0.42);
            for (i, &px) in pegs.iter().enumerate() {
                let at = Vec3::new(px, 1.62, 0.12);
                match i % 3 {
                    0 => k.place(ob::at(at, 0.0), |k| {
                        rk::cloak(
                            k,
                            0.95,
                            0.45,
                            WOOLS[(i + 1) % WOOLS.len()] * 0.85,
                            0xc0aa_0010 + i as u64,
                        );
                    }),
                    1 => k.place(ob::at(at + Vec3::Z * -0.02, 0.0), |k| {
                        rk::hat(k, 0.18, WOOLS[1] * 0.6);
                    }),
                    _ => {}
                }
            }
        },
    );
    // The back wall, from the south end north: the hearth's breast left in stone.
    let breast = (FLUE_XZ[1] as f32 - 1.12, FLUE_XZ[1] as f32 + 1.12);
    let back = [breast.0 - z0, breast.1 - z0];
    k.place(ob::at(Vec3::new(x1 - inset, 0.0, z0), -FRAC_PI_2), |k| {
        rk::limewash(
            k,
            z1 - z0,
            h,
            &[[back[0], back[1], 0.0, h + 1.0]],
            0xc0aa_0003,
        );
    });
    for (a, b2) in [(0.0, back[0]), (back[1], z1 - z0)] {
        k.place(
            ob::at(Vec3::new(x1 - inset - 0.005, 0.0, z0 + a), -FRAC_PI_2),
            |k| {
                rk::wainscot(k, b2 - a, wain, 0xc0aa_0004 ^ a.to_bits() as u64);
            },
        );
    }
    // Logs stacked north of the hearth, a bucket by them.
    k.place(
        ob::at(Vec3::new(x1 - 0.03, 0.0, breast.1 + 0.15), -FRAC_PI_2),
        |k| rk::log_pile(k, 1.1, 0.85, 0.42, 0xc0aa_0005),
    );
    k.place(
        ob::at(Vec3::new(x1 - 0.75, 0.0, breast.1 + 0.4), 0.7),
        |k| {
            rk::bucket(k, 0.15, 0.3, 0xc0aa_0006);
        },
    );
    // The ends.
    k.place(ob::at(Vec3::new(x0, 0.0, z0 + inset), 0.0), |k| {
        rk::limewash(k, x1 - x0, h, &[], 0xc0aa_0007);
    });
    k.place(ob::at(Vec3::new(x0, 0.0, z0 + inset + 0.005), 0.0), |k| {
        rk::wainscot(k, x1 - x0, wain, 0xc0aa_0008);
    });
    k.place(ob::at(Vec3::new(x1, 0.0, z1 - inset), PI), |k| {
        rk::limewash(k, x1 - x0, h, &[], 0xc0aa_0009);
    });
    k.place(ob::at(Vec3::new(x1, 0.0, z1 - inset - 0.005), PI), |k| {
        rk::wainscot(k, x1 - x0, wain, 0xc0aa_000a);
    });
    // The rented beds, heads to the north wall.
    let top = MATTRESS as f32;
    for (i, x) in [9.6f32, 11.0, 12.4].into_iter().enumerate() {
        let seed = 0xc0aa_0100 + i as u64 * 16;
        let head = z1;
        k.place(ob::at(Vec3::new(x, 0.3, head - 0.04), PI), |k| {
            rk::straw_tick(k, 0.84, 1.92, top - 0.3, seed);
        });
        k.place(ob::at(Vec3::new(x, top - 0.03, head - 0.2), PI), |k| {
            rk::bolster(k, 0.74, 0.07);
        });
        k.place(ob::at(Vec3::new(x, top + 0.03, head - 0.4), PI), |k| {
            rk::blanket(k, 0.88, 1.56, 0.24, WOOLS[[3, 4, 2][i]], seed);
        });
        if i != 1 {
            k.place(
                ob::at(
                    Vec3::new(x + 0.1, 0.0, head - 2.2),
                    PI + 0.3 * i as f32 - 0.3,
                ),
                |k| {
                    rk::boots(k, i == 2, seed);
                },
            );
        }
    }
    // Down the long table: a bowl and a tankard at each place.
    let (tx, ty) = (9.0f32, 0.78f32);
    for side in [-1.0f32, 1.0] {
        for j in 0..4 {
            let z = -5.6 + 0.9 + 1.5 * j as f32 + 0.1 * side;
            if (side > 0.0 && j == 1) || (side < 0.0 && j == 3) {
                continue;
            }
            k.place(ob::at(Vec3::new(tx + side * 0.24, ty, z), 0.0), |k| {
                rk::bowl(k, 0.08)
            });
            k.place(
                ob::at(
                    Vec3::new(tx + side * 0.2, ty, z + 0.22),
                    side * 1.2 + j as f32,
                ),
                rk::tankard,
            );
        }
    }
    b.c.spawn((
        Name::new("halfbell common dressing"),
        Transform::from_translation(b.p(0.0, 0.0, 0.0)).with_rotation(b.turn()),
        Cottage {
            parts: k.finish(),
            look: CottageLook {
                plaster: 0,
                timber: 0,
                roof: 0,
                slate: false,
            },
        },
    ));
}

/// Stall `k` of the stable's six (from the west end): its middle on the floor, in Halfbell's
/// frame (x, z): where a horse is tied.
pub fn stall(k: u32) -> (f64, f64) {
    let (x0, x1) = STABLE_X;
    let k = f64::from(k.min(5));
    (
        x0 + (x1 - x0) * (k + 0.5) / 6.0,
        (STABLE_FRONT + YZ) * 0.5 - 0.05,
    )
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
        // Drawn by the yard's timber (`walls_and_roofs`); the box stays as the solid.
        let post = b.bx(
            "halfbell stable post",
            [x - 0.1, 0.0, front - 0.1],
            [x + 0.1, 3.0, front + 0.1],
            timber(),
        );
        b.c.entity(post).remove::<MeshRenderer>();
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
    }
    // A hay heap at the west end, big enough to burrow into (hide.rs), and a trough along the
    // front.
    let hay = prop(
        b.c,
        "halfbell hay",
        Transform::from_translation(b.p(x0 + 1.35, 0.45, back - 1.6))
            .with_scale(Vec3::new(1.25, 0.8, 1.25)),
        Shape::Sphere {
            radius: 1.0,
            segments: 0,
        },
        straw(),
    );
    b.c.entity(hay)
        .insert(crate::hide::Hay)
        .remove::<MeshRenderer>();
    let trough = b.bx(
        "halfbell trough",
        [x1 - 6.0, 0.0, front - 0.9],
        [x1 - 3.6, 0.6, front - 0.4],
        timber(),
    );
    b.c.entity(trough).remove::<MeshRenderer>();
    stable_dressing(b);
    b.deco(
        "halfbell trough water",
        [x1 - 5.9, 0.32, front - 0.82],
        [x1 - 3.7, 0.34, front - 0.48],
        StandardMaterial::hex(0x18282e).with_roughness(0.05),
    );
}

/// What a working stable has in it, drawn in the village's materials: straw litter in every
/// stall, a hay rack over each manger with hay in it, the haycock (the "halfbell hay" solid's
/// look, at its size), buckets by the partitions, a hay fork against the west end, and the
/// plank trough along the front (its box stays as the solid).
fn stable_dressing(b: &mut Builder) {
    use showcase::outbuilding::{self as ob, Kit};
    use showcase::roomkit as rk;
    use showcase::tradekit as tk;
    use std::f32::consts::{FRAC_PI_2, PI};
    let (x0, x1) = (STABLE_X.0 as f32, STABLE_X.1 as f32);
    let (front, back) = (STABLE_FRONT as f32, YZ as f32);
    let n = 6;
    let w = (x1 - x0) / n as f32;
    let mut k = Kit::new();
    for i in 0..n {
        let x = x0 + w * (i as f32 + 0.5);
        let seed = 0x4a1f_0100 + i as u64;
        k.place(
            ob::at(Vec3::new(x, 0.0, (front + back) * 0.5 + 0.3), 0.0),
            |k| rk::straw_litter(k, w - 0.25, back - front - 0.9, 420, seed),
        );
        k.place(ob::at(Vec3::new(x, 0.0, back - 0.04), PI), |k| {
            tk::hay_rack(k, w - 0.5, 1.95, seed)
        });
        if i % 2 == 0 {
            k.place(
                ob::at(Vec3::new(x - w * 0.5 + 0.28, 0.0, front + 1.15), 0.0),
                |k| rk::bucket(k, 0.15, 0.3, seed),
            );
        }
    }
    k.place(ob::at(Vec3::new(x0 + 1.35, 0.0, back - 1.6), 0.4), |k| {
        tk::haycock(k, 1.25, 1.25, 0x4a1f_0110)
    });
    k.place(
        ob::at(Vec3::new(x0 + 0.1, 0.0, front + 0.9), FRAC_PI_2),
        |k| tk::pitchfork(k, 1.75, 0x4a1f_0111),
    );
    k.place(ob::at(Vec3::new(x1 - 4.8, 0.0, front - 0.65), 0.0), |k| {
        ob::trough(k, 2.4, 0.5, 0.6, 0x4a1f_0112)
    });
    b.c.spawn((
        Name::new("halfbell stable dressing"),
        Transform::from_translation(b.p(0.0, 0.0, 0.0)).with_rotation(b.turn()),
        Cottage {
            parts: k.finish(),
            look: CottageLook::default(),
        },
    ));
}

/// The hands' bunkhouse against the common house's south end: a lean-to of the yard's stone
/// with a door and a window onto the yard, a row of bunks, a chest, pegs, a lamp.
fn bunkhouse(b: &mut Builder) {
    let (x0, x1) = (HOUSE_X.0, YX);
    let (z0, z1) = (-YZ, HOUSE_Z.0 - 0.25);
    let t = 0.5;
    let h = 2.5;
    b.room(
        BUNKS,
        &[([x0 + t * 0.5, 0.0, z0], [x1, h, z1])],
        FireRoom {
            lining: Lining::Timber,
            lining_kg_m2: 6.0,
            pace: 3.0,
        },
        -1.0,
    );
    // The west wall onto the yard: the door and a window.
    b.wall(
        "halfbell bunkhouse wall",
        0,
        x0,
        (z0, z1 + t * 0.5),
        (0.0, 2.75),
        t,
        &[[-10.4, -9.4, 1.0, 1.9], [-8.6, -7.5, 0.0, 2.1]],
        stone(),
        None,
    );
    b.deco(
        "halfbell bunkhouse wall",
        [x0 - t * 0.5, 2.75, -9.2],
        [x0 + t * 0.5, 3.25, z1 + t * 0.5],
        stone(),
    );
    b.window(
        "halfbell bunkhouse window",
        [x0, 1.45, -9.9],
        -90.0,
        [0.5, 0.45],
        ("", BUNKS),
    );
    b.door(
        "halfbell bunkhouse door",
        [x0, 1.05, -8.05],
        -90.0,
        [0.55, 1.05],
        100.0,
        false,
        ("", BUNKS),
    );
    b.bx(
        "halfbell bunkhouse floor",
        [x0 + t * 0.5, -0.05, z0],
        [x1, 0.06, z1],
        boards(),
    );
    b.deco(
        "halfbell bunkhouse ceiling",
        [x0 + t * 0.5, h - 0.04, z0],
        [x1, h, z1],
        boards(),
    );
    // The bunks, heads to the south wall; a peg rail over them.
    for k in 0..BUNK_COUNT {
        let x = x0 + 0.85 + 1.05 * k as f64;
        let bed = b.furniture(
            "halfbell bunk",
            [x - 0.45, 0.0, z0],
            [x + 0.45, 0.3, z0 + 2.0],
            18.0,
            true,
        );
        let _ = bed;
        b.spot(
            &format!("halfbell bunk {}", k + 1),
            [x, 0.0, z0 + 1.0],
            Vec3::Z,
            UseSpot {
                kind: SpotKind::Bed,
                owner: HOUSEHOLD.into(),
                action: "sleep".into(),
                room: BUNKS.into(),
                hours: [0.0, 0.0],
            },
        );
    }
    b.deco(
        "halfbell peg rail",
        [x0 + 0.4, 1.6, z0 + 0.02],
        [x1 - 0.2, 1.68, z0 + 0.1],
        timber(),
    );
    let chest = b.bx(
        "halfbell bunkhouse chest",
        [x1 - 1.0, 0.0, z1 - 0.6],
        [x1 - 0.1, 0.5, z1 - 0.05],
        timber(),
    );
    b.c.entity(chest).insert((
        FurnitureLook {
            kind: Kind::Chest,
            size: Vec3::new(0.9, 0.5, 0.55),
            seed: 1,
        },
        engine_rpg::ItemContainer::with_loot("Chest", "valley_farm_chest"),
        crate::stage::stage_id("halfbell bunkhouse chest"),
        engine::world::Saved,
    ));
    b.hung_lantern(
        "halfbell bunkhouse lantern",
        [(x0 + x1) * 0.5, 2.3, (z0 + z1) * 0.5 + 0.5],
        Hook::Chain(h),
        lantern(ROOM_LANTERN_LM),
        1.0,
        LitHours::household(),
    );
    bunkhouse_dressing(
        b,
        [(x0 + t * 0.5) as f32, x1 as f32],
        [z0 as f32, z1 as f32],
        h as f32,
    );
}

/// The bunk room's lining and the hands' things: limewash over the walls, board wainscot
/// behind the bunks, hewn joists under the ceiling, a straw tick, bolster and wool blanket
/// on each bunk (one folded at the foot), cloaks and hats on the peg rail, boots kicked off
/// at the bunks' feet, a bucket by the door. `xs`/`zs` the room's inside faces.
fn bunkhouse_dressing(b: &mut Builder, xs: [f32; 2], zs: [f32; 2], h: f32) {
    use showcase::outbuilding::{self as ob, Kit};
    use showcase::roomkit::{self as rk, WOOLS};
    use std::f32::consts::FRAC_PI_2;
    let ([x0, x1], [z0, z1]) = (xs, zs);
    let (len, span) = (x1 - x0, z1 - z0);
    // In front of the yard walls' stones, which stand proud of the solid walls.
    let inset = 0.06;
    let mut k = Kit::new();
    // The west wall, from the house end toward the yard wall: its door and window open.
    let along = |z: f32| z1 - z;
    k.place(ob::at(Vec3::new(x0 + inset, 0.0, z1), FRAC_PI_2), |k| {
        rk::limewash(
            k,
            span,
            h,
            &[
                [along(-8.6), along(-7.5), 0.0, 2.1],
                [along(-9.4), along(-10.4), 1.0, 1.9],
            ]
            .map(|[a, b2, c, d]| [a.min(b2), a.max(b2), c, d]),
            0xb0a7_0001,
        );
    });
    // The yard wall behind the bunks, boarded to shoulder height.
    k.place(ob::at(Vec3::new(x0, 0.0, z0 + inset), 0.0), |k| {
        rk::limewash(k, len, h, &[], 0xb0a7_0002);
    });
    k.place(ob::at(Vec3::new(x0, 0.0, z0 + inset + 0.005), 0.0), |k| {
        rk::wainscot(k, len, 1.2, 0xb0a7_0003);
    });
    k.place(ob::at(Vec3::new(x1 - inset, 0.0, z0), -FRAC_PI_2), |k| {
        rk::limewash(k, span, h, &[], 0xb0a7_0004);
    });
    k.place(ob::at(Vec3::new(x0, h - 0.04, z0), 0.0), |k| {
        rk::joists(k, len, span, 0.62, 0.15, 0xb0a7_0005);
    });
    // Bunk by bunk.
    let mut pegs = Vec::new();
    for i in 0..BUNK_COUNT {
        let x = (HOUSE_X.0 + 0.85 + 1.05 * i as f64) as f32;
        let seed = 0xb0a7_0100 + i as u64 * 16;
        let wool = WOOLS[(i * 5 + 1) % WOOLS.len()];
        let top = MATTRESS as f32;
        k.place(ob::at(Vec3::new(x, 0.3, z0 + 0.04), 0.0), |k| {
            rk::straw_tick(k, 0.84, 1.92, top - 0.3, seed);
        });
        k.place(ob::at(Vec3::new(x, top - 0.03, z0 + 0.22), 0.0), |k| {
            rk::bolster(k, 0.74, 0.07);
        });
        if i == 2 {
            // Made up and empty: the blanket folded at the foot.
            k.place(ob::at(Vec3::new(x, top - 0.01, z0 + 1.62), 0.04), |k| {
                rk::blanket(k, 0.62, 0.3, 0.05, wool, seed);
            });
        } else {
            k.place(ob::at(Vec3::new(x, top + 0.03, z0 + 0.42), 0.0), |k| {
                rk::blanket(k, 0.88, 1.56, 0.24, wool, seed);
            });
        }
        if i != 2 && i != 4 {
            k.place(
                ob::at(
                    Vec3::new(x + 0.05 * (i as f32 - 3.5), 0.0, z0 + 2.2),
                    0.3 * ((i * 7 % 5) as f32 - 2.0),
                ),
                |k| rk::boots(k, i % 3 == 1, seed),
            );
        }
        pegs.extend([x - x0 - 0.27, x - x0 + 0.27]);
        let rail = Vec3::new(x0, 1.64, z0 + 0.1);
        let peg = |dx: f32| rail + Vec3::new(dx, 0.0, 0.05);
        if i != 2 {
            let cloak = WOOLS[(i * 3 + 2) % WOOLS.len()] * 0.9;
            k.place(ob::at(peg(x - x0 - 0.27), 0.0), |k| {
                rk::cloak(k, 0.78 + 0.05 * (i % 3) as f32, 0.42, cloak, seed ^ 3);
            });
        }
        if i % 3 == 0 {
            k.place(ob::at(peg(x - x0 + 0.27), 0.0), |k| {
                rk::hat(k, 0.17, WOOLS[(i + 1) % WOOLS.len()] * 0.7);
            });
        }
    }
    k.place(ob::at(Vec3::new(x0, 1.64, z0 + 0.1), 0.0), |k| {
        rk::pegs(k, &pegs, 0.0);
    });
    k.place(ob::at(Vec3::new(x0 + 0.32, 0.06, -8.82), 0.4), |k| {
        rk::bucket(k, 0.15, 0.3, 0xb0a7_0006);
    });
    b.c.spawn((
        Name::new("halfbell bunkhouse dressing"),
        Transform::from_translation(b.p(0.0, 0.0, 0.0)).with_rotation(b.turn()),
        Cottage {
            parts: k.finish(),
            look: CottageLook {
                plaster: 0,
                timber: 0,
                roof: 0,
                slate: false,
            },
        },
    ));
}

/// The lockup against the yard's south wall, a stone lean-to like the bunkhouse: a plank door
/// onto the yard, the guard's room with his stool, a lantern and the keys on a peg, and behind
/// iron bars the cell with a plank cot and a bucket. The cell's door is barred too, so the
/// guard sees the prisoner and the prisoner the guard.
fn lockup(b: &mut Builder) {
    let (x0, x1) = LOCKUP_X;
    let (z0, z1) = (-YZ, LOCKUP_FRONT);
    let t = 0.45;
    let h = 2.4;
    let stone_room = || FireRoom {
        lining: Lining::Stone,
        lining_kg_m2: 0.0,
        pace: 3.0,
    };
    b.room(
        LOCKUP,
        &[([x0, 0.0, z0], [BARS_X, h, z1])],
        stone_room(),
        -1.0,
    );
    b.room(
        CELL,
        &[([BARS_X, 0.0, z0], [x1, h, z1])],
        stone_room(),
        -1.5,
    );
    // Its own walls on three sides (the yard wall is its back), the door in the front.
    for x in [x0 - t * 0.5, x1 + t * 0.5] {
        b.wall(
            "halfbell lockup wall",
            0,
            x,
            (z0, z1 + t),
            (0.0, 2.75),
            t,
            &[],
            stone(),
            None,
        );
    }
    let door_x = (x0 + BARS_X) * 0.5;
    b.wall(
        "halfbell lockup wall",
        2,
        z1 + t * 0.5,
        (x0, x1),
        (0.0, 2.75),
        t,
        &[[door_x - 0.5, door_x + 0.5, 0.0, 2.0]],
        stone(),
        None,
    );
    b.door(
        LOCKUP_DOOR,
        [door_x, 1.0, z1 + t * 0.5],
        0.0,
        [0.5, 1.0],
        100.0,
        false,
        ("", LOCKUP),
    );
    b.bx(
        "halfbell lockup floor",
        [x0, -0.05, z0],
        [x1, 0.06, z1],
        flags(),
    );
    b.deco(
        "halfbell lockup ceiling",
        [x0, h - 0.04, z0],
        [x1, h, z1],
        boards(),
    );
    // The bars from wall to wall, with the cell's barred door among them.
    let iron = || {
        StandardMaterial::hex(0x2a2a2d)
            .with_metallic(0.85)
            .with_roughness(0.55)
    };
    // Hinged at its south end, it swings out into the guard's room and lies along the stool.
    let (dz0, dz1) = (z1 - 1.5, z1 - 0.5);
    for (lo, hi) in [
        ([BARS_X - 0.03, 0.0, z0], [BARS_X + 0.03, 0.06, z1]),
        ([BARS_X - 0.03, 2.02, z0], [BARS_X + 0.03, 2.1, z1]),
    ] {
        b.bx("halfbell cell bars", lo, hi, iron());
    }
    let gap = f64::from(crate::doors::BAR_GAP);
    let mut z = z0 + gap * 0.5;
    while z < z1 {
        if !(dz0 - 0.03..=dz1 + 0.03).contains(&z) {
            b.bx(
                "halfbell cell bars",
                [BARS_X - 0.012, 0.06, z - 0.012],
                [BARS_X + 0.012, 2.02, z + 0.012],
                iron(),
            );
        }
        z += gap;
    }
    // Light and sight pass the bars either side of the door as through a window.
    for (lo, hi) in [(z0, dz0 - 0.03), (dz1 + 0.03, z1)] {
        b.bars(
            "halfbell cell bars",
            [BARS_X, 1.04, (lo + hi) * 0.5],
            -90.0,
            [((hi - lo) * 0.5) as f32, 0.98],
            (LOCKUP, CELL),
        );
    }
    // The bars over the door, up to the ceiling.
    b.bx(
        "halfbell cell bars",
        [BARS_X - 0.03, 2.1, z0],
        [BARS_X + 0.03, h, z1],
        iron(),
    );
    let cell_door = b.barred_door(
        CELL_DOOR,
        [BARS_X, 1.01, (dz0 + dz1) * 0.5],
        -90.0,
        [((dz1 - dz0) * 0.5) as f32, 0.98],
        95.0,
        true,
        (LOCKUP, CELL),
    );
    // An Adept lock (four pins), the watch's: its key hangs on the guard's peg and rides in his
    // pocket. Open while nobody is held; the story locks it (`game.door`).
    b.c.entity(cell_door).insert(engine_rpg::Lock {
        level: CELL_LOCK,
        key: Some(CELL_KEY.into()),
        owner: Some(WATCH.into()),
        locked: false,
    });
    // The cell: a plank cot along the east wall, a blanket, a bucket.
    b.furniture(
        "halfbell cell cot",
        [x1 - 0.75, 0.0, z0 + 0.05],
        [x1 - 0.02, 0.4, z0 + 1.95],
        12.0,
        true,
    );
    // Drawn as a straw tick and a rucked blanket (`lockup_dressing`).
    let blanket = b.deco(
        "halfbell cell blanket",
        [x1 - 0.72, 0.4, z0 + 0.6],
        [x1 - 0.05, 0.45, z0 + 1.9],
        StandardMaterial::hex(0x4a4234).with_roughness(0.97),
    );
    b.c.entity(blanket).remove::<MeshRenderer>();
    b.spot(
        "halfbell cell cot",
        [x1 - 0.4, 0.0, z0 + 1.0],
        Vec3::NEG_X,
        UseSpot {
            kind: SpotKind::Bed,
            // Nobody's: no villager takes the cell for a bed.
            owner: "prisoner".into(),
            action: "sleep".into(),
            room: CELL.into(),
            hours: [0.0, 0.0],
        },
    );
    // Drawn as a staved bucket (`lockup_dressing`).
    let bucket = prop(
        b.c,
        "halfbell cell bucket",
        Transform::from_translation(b.p(BARS_X + 0.35, 0.17, z0 + 0.35)),
        Shape::Cylinder {
            radius: 0.15,
            height: 0.34,
            segments: 0,
        },
        timber(),
    );
    b.c.entity(bucket).remove::<MeshRenderer>();
    // The guard's room: his stool by the cell door, the keys on a peg, a lantern.
    let (sx, sz) = (BARS_X - 0.55, dz0 - 0.45);
    b.furniture(
        "halfbell guard stool",
        [sx - 0.18, 0.0, sz - 0.18],
        [sx + 0.18, 0.45, sz + 0.18],
        3.0,
        true,
    );
    b.spot(
        "halfbell lockup stool",
        [sx, 0.0, sz],
        Vec3::X,
        UseSpot {
            kind: SpotKind::Post,
            owner: HOUSEHOLD.into(),
            action: "watch".into(),
            room: LOCKUP.into(),
            hours: [0.0, 0.0],
        },
    );
    // The keeper's cot along the west wall, under the key peg: he lives at his post.
    let (cx, cz) = (x0 + 0.42, z0 + 1.05);
    b.furniture(
        "halfbell keeper's cot",
        [cx - 0.36, 0.0, cz - 0.95],
        [cx + 0.36, 0.3, cz + 0.95],
        14.0,
        true,
    );
    // Both drawn soft (`lockup_dressing`).
    let blanket = b.deco(
        "halfbell keeper's blanket",
        [cx - 0.34, 0.3, cz - 0.6],
        [cx + 0.34, MATTRESS, cz + 0.93],
        StandardMaterial::hex(0x4a5a4a).with_roughness(0.95),
    );
    let bolster = b.deco(
        "halfbell keeper's bolster",
        [cx - 0.3, 0.3, cz - 0.92],
        [cx + 0.3, MATTRESS + 0.08, cz - 0.62],
        StandardMaterial::hex(0xd8d0bc).with_roughness(0.95),
    );
    for e in [blanket, bolster] {
        b.c.entity(e).remove::<MeshRenderer>();
    }
    // On the cot, head to the south wall, as the bunks (low enough to step onto).
    b.spot(
        "halfbell keeper's cot",
        [cx, 0.0, cz],
        Vec3::Z,
        UseSpot {
            kind: SpotKind::Bed,
            owner: KEEPER.into(),
            action: "sleep".into(),
            room: LOCKUP.into(),
            hours: [0.0, 0.0],
        },
    );
    b.deco(
        "halfbell lockup key peg",
        [x0 + 0.02, 1.5, z0 + 1.1],
        [x0 + 0.1, 1.54, z0 + 1.2],
        timber(),
    );
    // The spare key on the peg: the watch's, so taking it is stealing.
    let keys = b.deco(
        "halfbell lockup keys",
        [x0 + 0.04, 1.32, z0 + 1.08],
        [x0 + 0.08, 1.5, z0 + 1.22],
        iron(),
    );
    b.c.entity(keys).insert((
        engine_rpg::WorldItem {
            item: CELL_KEY.into(),
            count: 1,
            owner: Some(WATCH.into()),
            ..Default::default()
        },
        crate::stage::stage_id("halfbell lockup keys"),
        engine::world::Saved,
    ));
    b.hung_lantern(
        "halfbell lockup lantern",
        [(x0 + BARS_X) * 0.5, 2.1, z0 + 0.6],
        Hook::Chain(h),
        lantern(ROOM_LANTERN_LM),
        1.0,
        LitHours::household(),
    );
    lockup_dressing(b);
}

/// The lockup's lining and things: limewash over the guard's room's stone and joists under
/// the boards; in the cell straw trodden over the flags, a flattened tick and a grey blanket on the
/// plank cot, shackles chained to the walls, a slop bucket, a bowl and a jug pushed in by the
/// bars and someone's tally of days scratched over the cot; in the guard's room the keeper's
/// tick, bolster and blanket, a cloak and hat on pegs by the door, and over his stool a shelf
/// with the watch's ledger open, a candle, bread and a tankard.
fn lockup_dressing(b: &mut Builder) {
    use showcase::outbuilding::{self as ob, Kit};
    use showcase::roomkit::{self as rk, WOOLS};
    use std::f32::consts::{FRAC_PI_2, PI};
    let (x0, x1) = (LOCKUP_X.0 as f32, LOCKUP_X.1 as f32);
    let (z0, z1) = (-YZ as f32, LOCKUP_FRONT as f32);
    let bars = BARS_X as f32;
    // Under the ceiling boards; the yard wall's stones stand proud of its face.
    let (h, inset, proud) = (2.36f32, 0.015f32, 0.06f32);
    let door_x = (x0 + bars) * 0.5;
    let mut k = Kit::new();
    // The guard's room limewashed; the cell left in bare stone.
    k.place(ob::at(Vec3::new(x0 + inset, 0.0, z1), FRAC_PI_2), |k| {
        rk::limewash(k, z1 - z0, h, &[], 0x10c4_0001);
    });
    k.place(ob::at(Vec3::new(bars, 0.0, z1 - inset), PI), |k| {
        let door = [bars - door_x - 0.5, bars - door_x + 0.5, 0.0, 2.0];
        rk::limewash(k, bars - x0, h, &[door], 0x10c4_0002);
    });
    k.place(ob::at(Vec3::new(x0, 0.0, z0 + proud), 0.0), |k| {
        rk::limewash(k, bars - x0, h, &[], 0x10c4_0004);
    });
    // Joists across the short way, each side of the bars.
    for (a, c, seed) in [(x0, bars, 0x10c4_0005u64), (bars, x1, 0x10c4_0006)] {
        k.place(ob::at(Vec3::new(a, h, z0), 0.0), |k| {
            rk::joists(k, c - a, z1 - z0, 0.75, 0.14, seed);
        });
    }

    // The cell.
    let cot = (x1 - 0.39, z0 + 0.08);
    k.place(ob::at(Vec3::new(cot.0, 0.4, cot.1), 0.0), |k| {
        rk::straw_tick(k, 0.62, 1.82, 0.06, 0x10c4_0010);
    });
    k.place(ob::at(Vec3::new(cot.0, 0.47, cot.1 + 0.75), 0.06), |k| {
        rk::blanket(k, 0.62, 1.05, 0.26, WOOLS[5] * 0.78, 0x10c4_0011);
    });
    let mid = Vec3::new((bars + x1) * 0.5, 0.0, (z0 + z1) * 0.5);
    k.place(ob::at(mid, 0.0), |k| {
        rk::straw_litter(k, x1 - bars - 0.1, z1 - z0 - 0.1, 3200, 0x10c4_0012);
    });
    k.place(ob::at(Vec3::new(bars + 0.35, 0.0, z0 + 0.35), 0.4), |k| {
        rk::bucket(k, 0.15, 0.34, 0x10c4_0013)
    });
    k.place(
        ob::at(Vec3::new(x1 - 0.003, 0.0, z1 - 0.38), -FRAC_PI_2),
        |k| rk::shackles(k, 1.25, 0.6, 0x10c4_0014),
    );
    k.place(
        ob::at(Vec3::new(bars + 0.85, 0.0, z0 + proud * 0.5), 0.0),
        |k| rk::shackles(k, 1.3, 0.45, 0x10c4_0015),
    );
    k.place(
        ob::at(Vec3::new(x1 - 0.001, 1.6, z0 + 0.45), -FRAC_PI_2),
        |k| rk::tally(k, 53, Vec3::new(0.66, 0.62, 0.54), 0x10c4_0016),
    );
    // Supper pushed in by the bars at the front.
    k.place(ob::at(Vec3::new(bars + 0.2, 0.0, z1 - 0.3), 0.0), |k| {
        rk::bowl(k, 0.08)
    });
    k.place(ob::at(Vec3::new(bars + 0.22, 0.0, z1 - 0.55), 0.0), |k| {
        rk::crock(k, 0.065, 0.2, Vec3::new(0.55, 0.42, 0.3))
    });

    // The guard's room: the keeper's bed, head to the yard wall.
    let (cx, top) = (x0 + 0.42, MATTRESS as f32);
    k.place(ob::at(Vec3::new(cx, 0.3, z0 + 0.12), 0.0), |k| {
        rk::straw_tick(k, 0.66, 1.84, top - 0.3, 0x10c4_0020);
    });
    k.place(ob::at(Vec3::new(cx, top - 0.03, z0 + 0.32), 0.0), |k| {
        rk::bolster(k, 0.6, 0.07);
    });
    k.place(ob::at(Vec3::new(cx, top + 0.03, z0 + 0.52), 0.0), |k| {
        rk::blanket(k, 0.68, 1.42, 0.2, WOOLS[4], 0x10c4_0021);
    });
    // Pegs on the west wall by the door, his cloak and hat on them.
    k.place(
        ob::at(Vec3::new(x0 + inset + 0.002, 0.0, z1 - 0.1), FRAC_PI_2),
        |k| {
            let pegs = rk::peg_rail(k, 0.6, 1.62, 0.28);
            for (i, &px) in pegs.iter().enumerate() {
                let at = Vec3::new(px, 1.62, 0.12);
                match i {
                    0 => k.place(ob::at(at, 0.0), |k| {
                        rk::cloak(k, 0.95, 0.45, WOOLS[2] * 0.8, 0x10c4_0022);
                    }),
                    1 => k.place(ob::at(at + Vec3::Z * -0.02, 0.0), |k| {
                        rk::hat(k, 0.18, WOOLS[1] * 0.6);
                    }),
                    _ => {}
                }
            }
        },
    );
    // The shelf over the stool: the ledger open, a candle, his bread and ale.
    let shelf_y = 1.22;
    k.place(ob::at(Vec3::new(x0 + 0.85, 0.0, z0 + proud), 0.0), |k| {
        rk::shelf(k, bars - x0 - 0.9, 0.26, shelf_y);
        k.place(ob::at(Vec3::new(0.08, shelf_y, 0.12), 0.0), |k| {
            rk::candlestick(k, 0x10c4_0023)
        });
        k.place(ob::at(Vec3::new(0.38, shelf_y, 0.13), 0.12), |k| {
            rk::ledger(k, 0x10c4_0024)
        });
        k.place(ob::at(Vec3::new(0.66, shelf_y, 0.1), 0.0), |k| {
            rk::bread_board(k, 0x10c4_0025)
        });
        k.place(ob::at(Vec3::new(0.76, shelf_y, 0.18), 0.9), rk::tankard);
    });
    b.c.spawn((
        Name::new("halfbell lockup dressing"),
        Transform::from_translation(b.p(0.0, 0.0, 0.0)).with_rotation(b.turn()),
        Cottage {
            parts: k.finish(),
            look: CottageLook {
                plaster: 0,
                timber: 0,
                roof: 0,
                slate: false,
            },
        },
    ));
}

/// The hands' places: a second place to serve in the common room, the farrier's anvil in the
/// yard's north-east corner, mucking out in the stable, the carter's cart, the wash copper,
/// the guards' posts inside the gate.
fn work(b: &mut Builder) {
    let spot = |b: &mut Builder,
                name: &str,
                at: [f64; 3],
                f: Vec3,
                kind: SpotKind,
                owner: &str,
                action: &str,
                room: &str| {
        b.spot(
            name,
            at,
            f,
            UseSpot {
                kind,
                owner: owner.into(),
                action: action.into(),
                room: room.into(),
                hours: [0.0, 0.0],
            },
        );
    };
    // Serving at the long table's end.
    spot(
        b,
        "halfbell serving spot",
        [9.0, 0.0, 1.6],
        Vec3::NEG_Z,
        SpotKind::Counter,
        HOUSEHOLD,
        "serve",
        COMMON,
    );
    // The farrier's corner: an anvil on its stump, shoes on the wall.
    let (ax, az) = (7.0, 8.6);
    prop(
        b.c,
        "halfbell anvil stump",
        Transform::from_translation(b.p(ax, 0.25, az)),
        Shape::Cylinder {
            radius: 0.3,
            height: 0.5,
            segments: 0,
        },
        mat(MaterialPreset::Bark, [0.7, 0.6, 0.5]),
    );
    b.bx(
        "halfbell anvil",
        [ax - 0.3, 0.5, az - 0.13],
        [ax + 0.25, 0.8, az + 0.13],
        StandardMaterial::hex(0x2c2c2e)
            .with_metallic(0.85)
            .with_roughness(0.45),
    );
    for k in 0..5 {
        let x = 5.5 + 0.5 * f64::from(k);
        b.deco(
            "halfbell horseshoe",
            [x - 0.08, 1.6, YZ - 0.06],
            [x + 0.08, 1.75, YZ],
            StandardMaterial::hex(0x3a3a3c).with_metallic(0.8),
        );
    }
    spot(
        b,
        "halfbell anvil spot",
        [ax, 0.0, az - 0.8],
        Vec3::Z,
        SpotKind::Anvil,
        "npc.bertil",
        "hammer",
        YARD,
    );
    // Mucking out three of the stalls.
    let (x0, x1) = STABLE_X;
    for k in [0, 2, 4] {
        let x = x0 + (x1 - x0) * (f64::from(k) + 0.5) / 6.0;
        spot(
            b,
            &format!("halfbell mucking {}", k / 2 + 1),
            [x, 0.0, 8.6],
            Vec3::Z,
            SpotKind::Field,
            HOUSEHOLD,
            "hoe",
            STABLE,
        );
    }
    // The carter at his cart's wheel.
    spot(
        b,
        "halfbell cart spot",
        [-7.2, 0.0, -6.9],
        Vec3::NEG_X,
        SpotKind::Workbench,
        HOUSEHOLD,
        "hammer",
        YARD,
    );
    // The wash copper on its fire.
    let (wx, wz) = (-2.8, -9.3);
    b.bx(
        "halfbell copper hearth",
        [wx - 0.55, 0.0, wz - 0.55],
        [wx + 0.55, 0.45, wz + 0.55],
        stone(),
    );
    prop(
        b.c,
        "halfbell wash copper",
        Transform::from_translation(b.p(wx, 0.72, wz)),
        Shape::Cylinder {
            radius: 0.45,
            height: 0.55,
            segments: 0,
        },
        StandardMaterial::hex(0xc07a52)
            .with_metallic(0.9)
            .with_roughness(0.35),
    );
    b.deco(
        "halfbell copper fire",
        [wx - 0.3, 0.2, wz + 0.5],
        [wx + 0.3, 0.42, wz + 0.56],
        StandardMaterial::hex(0x2a1a10).with_emissive([1.0, 0.42, 0.12], 2.5),
    );
    spot(
        b,
        "halfbell copper spot",
        [wx, 0.0, wz + 0.9],
        Vec3::NEG_Z,
        SpotKind::Hearth,
        HOUSEHOLD,
        "cook",
        YARD,
    );
    // Firewood: split wood stacked against the north wall, its ends out, the chopping block
    // before it with the axe in its top ("Split firewood", woodcut.rs).
    crate::woodcut::woodpile(
        b,
        "halfbell woodpile",
        WOODPILE_AT,
        Vec3::new(3.4, 1.25, 0.62),
        Vec3::NEG_Z,
    );
    crate::woodcut::block(
        b,
        "halfbell chopping block",
        CHOPPING_BLOCK,
        Vec3::Z,
        WOOD_PAYER,
    );
    // The guards' posts inside the gate, looking out at the road.
    for (k, z) in [-3.0, 3.0].into_iter().enumerate() {
        spot(
            b,
            &format!("halfbell gate post {}", k + 1),
            [-YX + 1.0, 0.0, z],
            Vec3::NEG_X,
            SpotKind::Post,
            HOUSEHOLD,
            "watch",
            YARD,
        );
    }
}

/// The yard's stonework and roofs, drawn in the village's materials round the solids the
/// builders above put down: coursed rubble faces and coping on the yard walls, the gate's
/// piers, the bunkhouse and the lockup; tiled lean-to roofs on the stable (open beneath, on
/// its rafters), the bunkhouse and the lockup, a little ridged roof over the gate; the
/// stable's posts, braces and plate, its boarded ends and the boards over the wall behind it.
fn walls_and_roofs(b: &mut Builder) {
    use showcase::outbuilding::{
        self as ob, BoardWall, Kit, LeanRoof, PostRow, RoofTop, RubbleWall,
    };
    use std::f32::consts::FRAC_PI_2;
    let mut k = Kit::new();
    // Each shell stands 2.5 cm outside the solid wall it dresses.
    let shell = |t: f64| t as f32 + 0.05;
    let (yx, yz, wt, wh) = (YX as f32, YZ as f32, WALL_T as f32, WALL_H as f32);
    let along_x = |k: &mut Kit, x: f32, z: f32, w: &RubbleWall| {
        k.place(ob::at(Vec3::new(x, 0.0, z), 0.0), |k| ob::rubble_wall(k, w));
    };
    // Turned so the wall runs toward +Z: its +Z face looks toward -X.
    let along_z = |k: &mut Kit, x: f32, z: f32, w: &RubbleWall| {
        k.place(ob::at(Vec3::new(x, 0.0, z), -FRAC_PI_2), |k| {
            ob::rubble_wall(k, w);
        });
    };
    // Where the lean-to roofs' rafters run: (eaves z, y) to (top z, y), and their height at z.
    let line =
        |e: (f32, f32), t: (f32, f32)| move |z: f32| e.1 + (z - e.0) * (t.1 - e.1) / (t.0 - e.0);
    let stable_roof = ((6.0, 3.15), (11.72, 4.27));
    let bunk_roof = ((-yz - wt - 0.35, 2.72), (HOUSE_Z.0 as f32 - 0.27, 3.3));
    let lockup_roof = ((-yz - wt - 0.35, 2.72), (-7.6, 3.15));
    let sline = line(stable_roof.0, stable_roof.1);
    let bline = line(bunk_roof.0, bunk_roof.1);
    let lline = line(lockup_roof.0, lockup_roof.1);
    let house_z = (
        HOUSE_Z.0 as f32 - HOUSE_T as f32 * 0.5,
        HOUSE_Z.1 as f32 + HOUSE_T as f32 * 0.5,
    );

    // The yard walls: the long south and north walls run through the corners, their ends
    // dressed; the east and west walls stand between them.
    let t = shell(WALL_T);
    for (z, seed) in [(-yz - wt * 0.5, 1), (yz + wt * 0.5, 2)] {
        let mut w = RubbleWall::new(2.0 * (yx + wt) + 0.05, t, wh, 0x4a1f_0000 + seed);
        w.ends = [true, true];
        w.coping = true;
        along_x(&mut k, 0.0, z, &w);
    }
    let xw = -yx - wt * 0.5;
    for (z0, z1, seed) in [(-yz, -3.1, 3), (3.1, yz, 4)] {
        let mut w = RubbleWall::new(z1 - z0, t, wh, 0x4a1f_0000 + seed);
        w.coping = true;
        along_z(&mut k, xw, (z0 + z1) * 0.5, &w);
    }
    let xe = yx + wt * 0.5;
    // East: under the bunkhouse's roof it rises with it; along the common house only its
    // outer face shows.
    let (b0, b1) = (-yz, house_z.0);
    let mut w = RubbleWall::new(b1 - b0, t, wh, 0x4a1f_0005);
    w.top = (bline(b0), bline(b1));
    along_z(&mut k, xe, (b0 + b1) * 0.5, &w);
    let mut w = RubbleWall::new(house_z.1 - house_z.0, t, wh, 0x4a1f_0006);
    w.faces = [false, true];
    w.coping = true;
    along_z(&mut k, xe, (house_z.0 + house_z.1) * 0.5, &w);
    let mut w = RubbleWall::new(yz - house_z.1, t, wh, 0x4a1f_0007);
    w.coping = true;
    along_z(&mut k, xe, (house_z.1 + yz) * 0.5, &w);

    // The gate: its piers, and a ridged roof over the beam.
    for (z, seed) in [(-2.65, 8), (2.65, 9)] {
        let mut w = RubbleWall::new(0.95, 1.15, 4.0, 0x4a1f_0000 + seed);
        w.ends = [true, true];
        w.coping = true;
        along_z(&mut k, xw, z, &w);
    }
    for (yaw, top_edge) in [(-FRAC_PI_2, RoofTop::Ridge), (FRAC_PI_2, RoofTop::Open)] {
        k.place(ob::at(Vec3::new(xw, 0.0, 0.0), yaw), |k| {
            ob::lean_roof(
                k,
                &LeanRoof {
                    x: (-3.45, 3.45),
                    eaves: Vec2::new(0.85, 4.14),
                    top: Vec2::new(0.0, 4.62),
                    rafters: true,
                    top_edge,
                    seed: 0x4a1f_0010,
                },
            );
        });
    }

    // The stable: posts on pads under a braced plate, boarded ends up to the roof, boards
    // over the wall behind, the roof open on its rafters beneath.
    let (sx0, sx1) = (STABLE_X.0 as f32, STABLE_X.1 as f32);
    let front = STABLE_FRONT as f32;
    k.place(ob::at(Vec3::new(0.0, 0.0, front), 0.0), |k| {
        ob::post_row(
            k,
            &PostRow {
                xs: (0..=6)
                    .map(|i| sx0 + (sx1 - sx0) * i as f32 / 6.0)
                    .collect(),
                y_top: sline(front),
                post: 0.22,
                plate: Vec2::new(0.22, 0.26),
                braces: true,
                seed: 0x4a1f_0011,
            },
        );
    });
    ob::lean_roof(
        &mut k,
        &LeanRoof {
            x: (sx0 - 0.3, sx1 + 0.3),
            eaves: Vec2::from(stable_roof.0),
            top: Vec2::from(stable_roof.1),
            rafters: true,
            top_edge: RoofTop::Board,
            seed: 0x4a1f_0012,
        },
    );
    let back = yz;
    for (x, yaw, seed) in [(sx0, -FRAC_PI_2, 13), (sx1, FRAC_PI_2, 14)] {
        // Turned a quarter either way, so each end's battens face out; the slope follows.
        let flip = yaw > 0.0;
        for (z0, z1, bottom) in [(front, back, 0.0), (back, back + wt, wh + 0.12)] {
            let (ta, tb) = (sline(z0), sline(z1));
            k.place(ob::at(Vec3::new(x, 0.0, (z0 + z1) * 0.5), yaw), |k| {
                ob::board_wall(
                    k,
                    &BoardWall {
                        len: z1 - z0,
                        t: 0.13,
                        bottom,
                        top: if flip { (tb, ta) } else { (ta, tb) },
                        faces: [true, true],
                        seed: 0x4a1f_0000 + seed,
                    },
                );
            });
        }
    }
    for (faces, z_face) in [
        ([false, true], back - 0.04),
        ([true, false], back + wt + 0.04),
    ] {
        let top = sline(z_face);
        k.place(
            ob::at(Vec3::new((sx0 + sx1) * 0.5, 0.0, back + wt * 0.5), 0.0),
            |k| {
                ob::board_wall(
                    k,
                    &BoardWall {
                        len: sx1 - sx0,
                        t,
                        bottom: wh + 0.1,
                        top: (top, top),
                        faces,
                        seed: 0x4a1f_0015,
                    },
                );
            },
        );
    }

    // The bunkhouse: its front onto the yard with the door and the window, its roof from
    // the common house's end down over the yard wall.
    let x0 = HOUSE_X.0 as f32;
    let (z0, z1) = (-yz, house_z.0);
    let mid = (z0 + z1) * 0.5;
    let mut w = RubbleWall::new(z1 - z0, 0.55, 2.75, 0x4a1f_0016);
    w.faces = [true, false];
    w.top = (bline(z0), bline(z1));
    w.holes = vec![
        [-10.4 - mid, -9.4 - mid, 1.0, 1.9],
        [-8.6 - mid, -7.5 - mid, 0.0, 2.1],
    ];
    along_z(&mut k, x0, mid, &w);
    ob::lean_roof(
        &mut k,
        &LeanRoof {
            x: (x0 - 0.45, yx + wt + 0.3),
            eaves: Vec2::from(bunk_roof.0),
            top: Vec2::from(bunk_roof.1),
            rafters: false,
            top_edge: RoofTop::Wall,
            seed: 0x4a1f_0017,
        },
    );

    // The lockup: three walls (the yard wall its back), the door in the front, its roof
    // falling over the yard wall to the road.
    let (lx0, lx1) = (LOCKUP_X.0 as f32, LOCKUP_X.1 as f32);
    let lt = 0.45;
    let zf = LOCKUP_FRONT as f32 + lt * 0.5;
    let door_x = (lx0 + BARS_X as f32) * 0.5;
    let cx = (lx0 + lx1) * 0.5;
    let mut w = RubbleWall::new(
        lx1 - lx0 + 2.0 * lt + 0.05,
        lt + 0.05,
        lline(zf + lt * 0.5) - 0.01,
        0x4a1f_0018,
    );
    w.faces = [true, false];
    w.ends = [true, true];
    w.holes = vec![[door_x - 0.5 - cx, door_x + 0.5 - cx, 0.0, 2.0]];
    along_x(&mut k, cx, zf, &w);
    let (s0, s1) = (-yz, LOCKUP_FRONT as f32 + lt);
    for (x, faces, seed) in [
        (lx0 - lt * 0.5, [true, false], 0x4a1f_0019),
        (lx1 + lt * 0.5, [false, true], 0x4a1f_001a),
    ] {
        let mut w = RubbleWall::new(s1 - s0, lt + 0.05, 2.75, seed);
        w.faces = faces;
        w.top = (lline(s0), lline(s1));
        along_z(&mut k, x, (s0 + s1) * 0.5, &w);
    }
    ob::lean_roof(
        &mut k,
        &LeanRoof {
            x: (lx0 - lt - 0.3, lx1 + lt + 0.3),
            eaves: Vec2::from(lockup_roof.0),
            top: Vec2::from(lockup_roof.1),
            rafters: false,
            top_edge: RoofTop::Board,
            seed: 0x4a1f_001b,
        },
    );

    b.c.spawn((
        Name::new("halfbell stonework"),
        Transform::from_translation(b.p(0.0, 0.0, 0.0)).with_rotation(b.turn()),
        Cottage {
            parts: k.finish(),
            look: CottageLook {
                plaster: 0,
                timber: 0,
                roof: 5,
                slate: false,
            },
        },
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_yard_floor_stays_inside_the_walls_and_covers_the_yard() {
        let ways = yard_ways();
        let (gate, strips) = ways.split_last().unwrap();
        for (pts, w) in strips {
            for p in pts {
                let (x, z) = (p[0] - HALFBELL.x, p[1] - HALFBELL.z);
                assert!(x.abs() + w * 0.5 <= YX + 1e-9, "{x} {w}");
                assert!(z.abs() + w * 0.5 <= YZ + 1e-9, "{z} {w}");
            }
        }
        // Every row of the yard is under a strip.
        for i in 0..=44 {
            let z = -YZ + i as f64 * 0.5;
            assert!(
                strips
                    .iter()
                    .any(|(pts, w)| (pts[0][1] - HALFBELL.z - z).abs() <= w * 0.5 + 1e-9),
                "{z}"
            );
        }
        assert!(
            gate.0[1][0] - HALFBELL.x < -YX,
            "the track goes out through the gate"
        );
    }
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

    #[test]
    fn the_lockup_keeps_a_cell_behind_bars_that_the_story_can_lock() {
        let mut app = app();
        let at = |x: f64, z: f64| Site::VALLEY.at(HALFBELL + DVec3::new(x, 1.0, z));
        let indoors = app.world.resource::<Indoors>();
        for (p, room) in [
            (at(0.0, -10.0), Some(LOCKUP)),
            (at(2.2, -10.0), Some(CELL)),
            (at(0.0, -7.2), None),
            // The way to the bunkhouse door stays open beside it.
            (at(4.1, -8.0), None),
            (at(6.0, -8.0), Some(BUNKS)),
        ] {
            assert_eq!(indoors.room_at(p).map(|r| r.name.as_str()), room, "{p:?}");
        }
        let door = |app: &mut App| {
            let mut q = app.world.query::<(
                &Name,
                &engine::world::interior::Portal,
                &crate::doors::Hinged,
            )>();
            q.iter(&app.world)
                .find(|(n, ..)| n.as_str() == CELL_DOOR)
                .map(|(_, p, h)| (p.clone(), *h))
                .expect("the cell door")
        };
        let (p, h) = door(&mut app);
        assert_eq!((p.front.as_str(), p.back.as_str()), (LOCKUP, CELL));
        assert!(p.open > 0.5 && !h.locked, "open while nobody is held");
        let lock = {
            let mut q = app.world.query::<(&Name, &engine_rpg::Lock)>();
            q.iter(&app.world)
                .find(|(n, _)| n.as_str() == CELL_DOOR)
                .map(|(_, l)| l.clone())
                .expect("the cell door's lock")
        };
        assert_eq!(
            (lock.level, lock.key.as_deref()),
            (CELL_LOCK, Some(CELL_KEY))
        );
        assert!(!lock.locked);
        let r = engine::core::registry::call_api(
            &mut app.world,
            "game.door",
            serde_json::json!({"name": CELL_DOOR, "open": false, "locked": true}),
        )
        .unwrap();
        assert_eq!(r, serde_json::json!({"open": false, "locked": true}));
        app.update_n(90);
        let (p, h) = door(&mut app);
        assert!(
            p.open < 0.5 && h.locked && h.angle < 0.01,
            "shut and locked"
        );
        let locked = {
            let mut q = app.world.query::<(&Name, &engine_rpg::Lock)>();
            q.iter(&app.world)
                .any(|(n, l)| n.as_str() == CELL_DOOR && l.locked)
        };
        assert!(locked, "the story's lock is the lock's");
        // Shut, the bars still let light and sight through, the door and the bars either side.
        assert!(p.light() > 0.99, "light through shut bars: {}", p.light());
        let indoors = app.world.resource::<Indoors>();
        let between: Vec<f32> = indoors
            .portals
            .iter()
            .filter(|e| (e.portal.front.as_str(), e.portal.back.as_str()) == (LOCKUP, CELL))
            .map(|e| e.portal.light())
            .collect();
        assert_eq!(between.len(), 3, "the door and two stretches of bars");
        assert!(between.iter().all(|l| *l > 0.99), "{between:?}");
        let mut names = app.world.query::<&Name>();
        let names: Vec<&str> = names.iter(&app.world).map(|n| n.as_str()).collect();
        for n in [LOCKUP_DOOR, "halfbell guard stool", "halfbell cell cot"] {
            assert!(names.contains(&n), "{n}");
        }
    }
}
