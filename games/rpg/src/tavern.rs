//! The village tavern on the market street: a timber-framed house over a stone undercroft, the
//! way a first-floor hall was built. Outside stone steps climb to the door of the common room
//! (tables, benches, the hearth, the bar) with the kitchen through a door behind the bar; a
//! stair along the back wall climbs to three rooms off a passage upstairs (two to let, one the
//! innkeepers'); stone stairs under a trap door in the kitchen go down to the cellar (barrels,
//! the cheese, a lantern on its hook, the coal store with its own door out the back). The
//! cellar sits on the ground rather than in it, so it needs no cut in the terrain.
//!
//! Every room is a seamless interior (a `Room` with `Portal`s), named as the quests and the
//! fire module use them: `tavern.common`, `tavern.kitchen`, `tavern.rooms` (upstairs),
//! `tavern.cellar`, `tavern.coal_store`. The timber rooms are [`FireRoom`]s with their boards
//! as [`RoomLining`]s, so the story's fire burns the house room by room.

use engine::prelude::*;
use engine::render::MaterialPreset;
use engine::world::interior::PortalKind;
use engine::world::physics::{Collider, RigidBody};
use engine::world::{Saved, SpotKind, UseSpot};
use engine_fire::rooms::{FireRoom, Flour, Lining, Timber};
use engine_rpg::ItemContainer;

use showcase::cottage::{self, Cottage, CottageLook, Face, FixedOpening, HouseSpec};

use crate::builder::{Builder, boards, flags, plaster, stone, timber};
use crate::lamps::{
    CELLAR_LANTERN_LM, HALL_LANTERN_LM, Hook, LANTERN_RING_M, LampBody, LitHours, ROOM_LANTERN_LM,
    candle, lantern,
};
use crate::stage::{Site, mat, prop, stage_id};

/// The tavern's middle on the ground, in the farm's frame: on the Valley's market street
/// (75, 0, 70 in the world), a short walk west of the farm.
pub const TAVERN: DVec3 = DVec3::new(-50.0, 0.0, 105.0);
/// Its outer half size (x, z), and the steps and landing out front.
pub const TAVERN_HALF: [f64; 2] = [7.6, 5.6];
/// Its name: quests and places call it so.
pub const TAVERN_NAME: &str = "tavern";
pub const COMMON: &str = "tavern.common";
pub const KITCHEN: &str = "tavern.kitchen";
pub const UPSTAIRS: &str = "tavern.rooms";
pub const CELLAR: &str = "tavern.cellar";
pub const COAL_STORE: &str = "tavern.coal_store";
/// The doors and props the quests find by name (and put their scripts on).
pub const COAL_STORE_DOOR: &str = "Coal store door";
pub const BACK_DOOR: &str = "Coal store back door";
/// The common room's back window: a casement that opens (the use key, or `game.door`) to climb
/// out onto the lean-to behind the house, the "run" way past the grey coats at the door.
pub const BACK_WINDOW: &str = "Tavern back window";
pub const TRAP_DOOR: &str = "Cellar trap door";
pub const CHEESE_BARREL: &str = "Cheese barrel";
/// The innkeepers' household: their bed, the bar, the kitchen.
pub const HOUSEHOLD: &str = "household.tavern";
/// A night in a room upstairs, chits.
pub const ROOM_RENT: u32 = 10;
/// How much faster than real the house burns (the story's pace).
const FIRE_PACE: f32 = 3.0;

/// Floor levels: the cellar's on the ground, the common room's and the rooms upstairs'.
const CELLAR_Y: f64 = 0.0;
const HALL_Y: f64 = 2.5;
const UPPER_Y: f64 = 5.5;
/// Ceilings: under the hall's floor, under the upstairs floor, under the roof.
const CELLAR_TOP: f64 = 2.3;
const HALL_TOP: f64 = 5.3;
const UPPER_TOP: f64 = 7.9;
/// Outer half size of the house itself.
const HX: f64 = 7.0;
const HZ: f64 = 4.0;
/// Inside faces of the timber walls and of the stone ones.
const IX: f64 = 6.75;
const IZ: f64 = 3.75;
/// The common room's straw pallet (the market cutpurse's): its head end's middle (x, z),
/// along +X, this long; its top over the floor (m).
const PALLET: [f64; 2] = [-6.6, 2.25];
const PALLET_LEN: f64 = 1.9;
const PALLET_TOP: f64 = 0.14;
/// A lodger's bed in a room to let stands this far east of the room's own (m), past its
/// chest, by the partition.
const LODGER_DX: f64 = 2.6;
const SX: f64 = 6.6;
const SZ: f64 = 3.6;
/// The partition between the common room and the kitchen, x.
const PART_X: f64 = 2.0;
/// The common room's back window: its middle along the back wall, and its sill over the hall
/// floor, m.
const BACK_WINDOW_X: f64 = -1.0;
const BACK_WINDOW_SILL: f64 = 0.55;

/// The front door's sides, along x.
const DOOR_X: (f64, f64) = (-4.1, -2.9);
/// The middles of the hall's front windows (two in the common room, one in the kitchen), the
/// kitchen's back window, and its east window (along z).
const HALL_WINDOWS: [f64; 3] = [-5.7, -0.5, 4.5];
const KITCHEN_BACK_WINDOW: f64 = 4.0;
const KITCHEN_EAST_WINDOW: f64 = -2.0;
/// The upstairs windows' middles: three on the front, one at the back.
const UPPER_WINDOWS: [f64; 3] = [-4.0, 0.4, 4.6];
const UPPER_BACK_WINDOW: f64 = 3.0;
/// The undercroft's openings (along x, then height): its vents front and back, the coal
/// store's door out the back.
const FRONT_VENT: [f64; 4] = [2.5, 3.3, 1.7, 2.1];
const BACK_VENT: [f64; 4] = [1.0, 1.8, 1.7, 2.1];
const COAL_DOOR: [f64; 4] = [-5.6, -4.6, CELLAR_Y, 1.9];
/// A hall window's span (along) and height, from its middle.
fn hall_window(a: f64) -> [f64; 4] {
    [a - 0.5, a + 0.5, HALL_Y + 0.95, HALL_Y + 2.0]
}
fn upper_window(a: f64) -> [f64; 4] {
    [a - 0.45, a + 0.45, UPPER_Y + 0.9, UPPER_Y + 1.8]
}
fn back_window() -> [f64; 4] {
    [
        BACK_WINDOW_X - 0.5,
        BACK_WINDOW_X + 0.5,
        HALL_Y + BACK_WINDOW_SILL,
        HALL_Y + BACK_WINDOW_SILL + 1.6,
    ]
}

/// The tavern's outside: one of the village's houses fitted round its walls (a stone
/// undercroft, two oak-framed storeys in plaster, a tiled roof with the chimney over the
/// hearth), its doors, windows and vents exactly where the rooms have theirs. The shell's
/// front (+Z) is the tavern's (-Z), so it stands turned half round: its x and z are the
/// tavern's negated.
pub fn shell() -> HouseSpec {
    let wall = (HX - IX) as f32;
    let mut s = cottage::plan(
        0x007a_7e4e,
        Vec2::new((IX * 2.0) as f32, (IZ * 2.0) as f32),
        wall,
        0.0,
        false,
    );
    // The plinth is the undercroft, its top the hall's sill; the hall's walls rise to the
    // upstairs floor, the upstairs' to the ceiling under the roof.
    s.plinth = (CELLAR_TOP - 0.02) as f32;
    s.floors = 2;
    s.ground_h = Some((HALL_TOP - CELLAR_TOP + 0.02) as f32);
    s.upper_h = Some((UPPER_TOP + 0.2 - UPPER_Y) as f32);
    s.ground_door = false;
    s.door_leaf = false;
    s.glass = false;
    s.pitch_deg = 47.0;
    s.eaves = 0.45;
    s.verge = 0.35;
    s.crosses = true;
    s.shutters = true;
    s.flower_boxes = 0.5;
    let f = flue_xz();
    s.chimney_xz = Some(Vec2::new(-f.x as f32, -f.y as f32));
    let o = |face: Face, [a, b, y0, y1]: [f64; 4], door: bool, bare: bool| FixedOpening {
        face,
        along: (-b as f32, -a as f32),
        y: (y0 as f32, y1 as f32),
        door,
        bare,
    };
    // The tavern's front is the shell's front; its back the shell's; its east (+x) the
    // shell's left.
    s.fixed = vec![
        o(Face::Front, FRONT_VENT, false, true),
        o(Face::Back, BACK_VENT, false, true),
        o(Face::Back, COAL_DOOR, true, true),
        o(
            Face::Front,
            [DOOR_X.0, DOOR_X.1, HALL_Y, HALL_Y + 2.1],
            true,
            false,
        ),
        o(Face::Back, back_window(), false, true),
        o(Face::Back, hall_window(KITCHEN_BACK_WINDOW), false, false),
        o(Face::Back, upper_window(UPPER_BACK_WINDOW), false, false),
    ];
    for a in HALL_WINDOWS {
        s.fixed.push(o(Face::Front, hall_window(a), false, false));
    }
    for a in UPPER_WINDOWS {
        s.fixed.push(o(Face::Front, upper_window(a), false, false));
    }
    s.fixed.push(o(
        Face::Left,
        hall_window(KITCHEN_EAST_WINDOW),
        false,
        false,
    ));
    s
}

/// The kitchen chimney's middle (x, z) and its top: its hood leans west off the hearth so the
/// stack clears the upstairs back window.
const KITCHEN_FLUE: [f64; 2] = [2.32, 3.48];
const KITCHEN_FLUE_TOP: f64 = 10.2;

/// Where the chimney stands (x, z): over the common room's hearth on the west wall.
fn flue_xz() -> DVec2 {
    DVec2::new(-HX + 0.5, 0.0)
}

/// The tavern in the world (after the farm has moved to its [`Site`]).
pub fn build(world: &mut World) {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let mut queue = bevy_ecs::world::CommandQueue::default();
    {
        let mut commands = Commands::new(&mut queue, world);
        let mut b = Builder::at(&mut commands, site.at(TAVERN));
        rooms(&mut b);
        undercroft(&mut b);
        hall(&mut b);
        upstairs(&mut b);
        let flue = outside(&mut b);
        steps(&mut b);
        common_room(&mut b, flue);
        kitchen(&mut b);
        cellar(&mut b);
        bedrooms(&mut b);
        b.c.spawn((
            Name::new(TAVERN_NAME),
            Transform::from_translation(site.at(TAVERN)),
        ));
    }
    queue.apply(world);
    // The cellar stair is a narrow stone flight (a metre between its rail and the wall), too
    // narrow for the NPCs' walking grid with its clearance: a link they walk single file as
    // through a doorway, from the kitchen floor at its head to the cellar floor at its foot.
    if let Some(mut links) = world.get_resource_mut::<engine_npc::nav::NavLinks>() {
        let (head, foot) = cellar_stair_ends();
        links.add(engine_npc::nav::NavLink {
            a: site.at(TAVERN + head),
            b: site.at(TAVERN + foot),
            both_ways: true,
            kind: engine_npc::nav::NavLinkKind::Door,
            cost: 1.0,
        });
    }
}

/// Where the cellar stair starts on the kitchen floor and ends on the cellar's, the tavern's
/// frame: from before the trap door's hole, down the flight (x 5.6 .. 6.6), to the cellar
/// floor past its foot (a little in from the wall, where the walking grid has room).
pub fn cellar_stair_ends() -> (DVec3, DVec3) {
    (
        DVec3::new(6.1, HALL_Y, -1.0),
        DVec3::new(5.75, CELLAR_Y, 2.3),
    )
}

fn rooms(b: &mut Builder) {
    let timber_room = FireRoom {
        lining: Lining::Timber,
        lining_kg_m2: 10.0,
        pace: FIRE_PACE,
    };
    let stone_room = FireRoom {
        lining: Lining::Stone,
        lining_kg_m2: 0.0,
        pace: FIRE_PACE,
    };
    b.room(
        COMMON,
        &[([-IX, HALL_Y, -IZ], [PART_X - 0.1, HALL_TOP, IZ])],
        timber_room,
        -1.0,
    );
    b.room(
        KITCHEN,
        &[([PART_X + 0.1, HALL_Y, -IZ], [IX, HALL_TOP, IZ])],
        timber_room,
        -1.0,
    );
    b.room(
        UPSTAIRS,
        &[([-IX, UPPER_Y, -IZ], [IX, UPPER_TOP, IZ])],
        timber_room,
        -1.2,
    );
    // The cellar is the undercroft but for the coal store in its back west corner.
    b.room(
        CELLAR,
        &[
            ([-3.35, CELLAR_Y, -SZ], [SX, CELLAR_TOP, SZ]),
            ([-SX, CELLAR_Y, -SZ], [-3.35, CELLAR_TOP, 0.35]),
        ],
        stone_room,
        -2.0,
    );
    b.room(
        COAL_STORE,
        &[([-SX, CELLAR_Y, 0.65], [-3.65, CELLAR_TOP, SZ])],
        stone_room,
        -2.5,
    );
}

/// Under the common room's back window: a woodshed's lean-to roof on two posts, a step down
/// from the sill, with the woodpile under it and a water butt at its corner, so whoever climbs
/// out of the window gets down to the back yard (`tavern.back`) roof, butt, ground.
fn back_lean_to(b: &mut Builder) {
    let (x0, x1) = (BACK_WINDOW_X - 1.2, BACK_WINDOW_X + 1.2);
    let (z0, z1) = (HZ, HZ + 1.7);
    // The roof's top: just under the sill at the wall, lower at its outer edge.
    let (y_hi, y_lo) = (HALL_Y + BACK_WINDOW_SILL - 0.12, HALL_Y - 0.05);
    let a = ((y_hi - y_lo) / (z1 - z0)).atan() as f32;
    let thick = 0.1;
    let len = (z1 - z0).hypot(y_hi - y_lo) + 0.2;
    let size = Vec3::new((x1 - x0) as f32 + 0.2, thick as f32, len as f32);
    let roof = prop(
        b.c,
        "tavern lean-to roof",
        Transform::from_translation(b.p(
            (x0 + x1) * 0.5,
            (y_hi + y_lo) * 0.5 - thick * 0.5,
            (z0 + z1) * 0.5,
        ))
        .with_rotation(b.turn() * Quat::from_rotation_x(a)),
        Shape::Cuboid {
            size: size.to_array(),
        },
        boards(),
    );
    b.c.entity(roof)
        .insert((RigidBody::fixed(), Collider::cuboid(size * 0.5)));
    for x in [x0 + 0.1, x1 - 0.1] {
        b.bx(
            "tavern lean-to post",
            [x - 0.07, 0.0, z1 - 0.22],
            [x + 0.07, y_lo - 0.1, z1 - 0.08],
            timber(),
        );
    }
    // The woodpile under it, against the undercroft wall.
    b.bx(
        "tavern woodpile",
        [x0 + 0.25, 0.0, z0 + 0.02],
        [x1 - 0.6, 1.15, z0 + 0.85],
        mat(MaterialPreset::Bark, [0.62, 0.5, 0.38]),
    );
    // The water butt at the outer corner: off the roof's edge onto its lid, then the ground.
    let (bx, bz, r, h) = (x1 - 0.15, z1 + 0.35, 0.36, 0.95);
    let butt = prop(
        b.c,
        "tavern water butt",
        Transform::from_translation(b.p(bx, h * 0.5, bz)),
        Shape::Cylinder {
            radius: r as f32,
            height: h as f32,
            segments: 0,
        },
        mat(MaterialPreset::WoodPlanks, [0.5, 0.36, 0.24]),
    );
    b.c.entity(butt).insert((
        RigidBody::fixed(),
        Collider::cuboid(Vec3::new(r as f32 * 0.85, h as f32 * 0.5, r as f32 * 0.85)),
    ));
}

/// The stone undercroft: walls, flagged floor, the coal store's walls, vents.
fn undercroft(b: &mut Builder) {
    let t = HX - SX;
    // Front and back walls run the full width; the ends fit between them.
    b.wall(
        "tavern cellar wall",
        2,
        -HZ + t * 0.5,
        (-HX, HX),
        (CELLAR_Y, CELLAR_TOP),
        t,
        &[FRONT_VENT],
        stone(),
        None,
    );
    // The coal store's door out the back, and a vent.
    b.wall(
        "tavern cellar wall",
        2,
        HZ - t * 0.5,
        (-HX, HX),
        (CELLAR_Y, CELLAR_TOP),
        t,
        &[COAL_DOOR, BACK_VENT],
        stone(),
        None,
    );
    for x in [-HX + t * 0.5, HX - t * 0.5] {
        b.wall(
            "tavern cellar wall",
            0,
            x,
            (-SZ, SZ),
            (CELLAR_Y, CELLAR_TOP),
            t,
            &[],
            stone(),
            None,
        );
    }
    b.bx(
        "tavern cellar floor",
        [-SX, CELLAR_Y - 0.1, -SZ],
        [SX, CELLAR_Y + 0.04, SZ],
        flags(),
    );
    // The coal store: a stone wall along z 0.5 and one along x -3.5 with a doorway.
    b.wall(
        "tavern coal store wall",
        2,
        0.5,
        (-SX, -3.35),
        (CELLAR_Y, CELLAR_TOP),
        0.3,
        &[],
        stone(),
        None,
    );
    b.wall(
        "tavern coal store wall",
        0,
        -3.5,
        (0.35, SZ),
        (CELLAR_Y, CELLAR_TOP),
        0.3,
        &[[1.2, 2.1, CELLAR_Y, 1.9]],
        stone(),
        None,
    );
    // Vents: open slits, light and air in.
    b.portal(
        "tavern cellar vent",
        [2.9, 1.9, -HZ + t * 0.5],
        0.0,
        false,
        [0.4, 0.2],
        PortalKind::Opening,
        1.0,
        (CELLAR, ""),
    );
    b.portal(
        "tavern cellar back vent",
        [1.4, 1.9, HZ - t * 0.5],
        0.0,
        false,
        [0.4, 0.2],
        PortalKind::Opening,
        1.0,
        ("", CELLAR),
    );
    // Doors: into the coal store (open; the quest shuts the rat in with it), and from it out
    // the back (shut: the way out when the house burns).
    b.door(
        COAL_STORE_DOOR,
        [-3.5, CELLAR_Y + 0.95, 1.65],
        90.0,
        [0.45, 0.95],
        -90.0,
        true,
        (CELLAR, COAL_STORE),
    );
    b.door(
        BACK_DOOR,
        [-5.1, CELLAR_Y + 0.95, HZ - t * 0.5],
        0.0,
        [0.5, 0.95],
        95.0,
        false,
        ("", COAL_STORE),
    );
    // The arches' piers down the middle hold the hall floor.
    for x in [-1.2, 2.0] {
        b.bx(
            "tavern cellar pier",
            [x - 0.25, CELLAR_Y, -0.25],
            [x + 0.25, CELLAR_TOP, 0.25],
            stone(),
        );
    }
}

/// The common room's and kitchen's floor (over the cellar), walls and partition.
fn hall(b: &mut Builder) {
    let y0 = CELLAR_TOP;
    // Floor boards with the hole for the cellar stair (x 5.6 .. IX, z -0.5 .. 1.9).
    b.lined(
        "tavern hall floor",
        [-IX, y0, -IZ],
        [PART_X, HALL_Y, IZ],
        boards(),
        COMMON,
    );
    for (lo, hi) in [
        ([PART_X, y0, -IZ], [5.6, HALL_Y, IZ]),
        ([5.6, y0, -IZ], [IX, HALL_Y, -0.5]),
        ([5.6, y0, 1.9], [IX, HALL_Y, IZ]),
    ] {
        b.lined("tavern kitchen floor", lo, hi, boards(), KITCHEN);
    }
    let t = HX - IX;
    let wy = (y0, HALL_TOP);
    // Front: the door, two windows in the common room, one in the kitchen.
    let door = [DOOR_X.0, DOOR_X.1, HALL_Y, HALL_Y + 2.1];
    let win = hall_window;
    b.wall(
        "tavern front wall",
        2,
        -HZ + t * 0.5,
        (-HX, PART_X),
        wy,
        t,
        &[door, win(HALL_WINDOWS[0]), win(HALL_WINDOWS[1])],
        plaster(),
        Some(COMMON),
    );
    b.wall(
        "tavern front wall",
        2,
        -HZ + t * 0.5,
        (PART_X, HX),
        wy,
        t,
        &[win(HALL_WINDOWS[2])],
        plaster(),
        Some(KITCHEN),
    );
    b.wall(
        "tavern back wall",
        2,
        HZ - t * 0.5,
        (-HX, PART_X),
        wy,
        t,
        &[back_window()],
        plaster(),
        Some(COMMON),
    );
    b.wall(
        "tavern back wall",
        2,
        HZ - t * 0.5,
        (PART_X, HX),
        wy,
        t,
        &[win(KITCHEN_BACK_WINDOW)],
        plaster(),
        Some(KITCHEN),
    );
    b.wall(
        "tavern west wall",
        0,
        -HX + t * 0.5,
        (-IZ, IZ),
        wy,
        t,
        &[],
        plaster(),
        Some(COMMON),
    );
    b.wall(
        "tavern east wall",
        0,
        HX - t * 0.5,
        (-IZ, IZ),
        wy,
        t,
        &[win(KITCHEN_EAST_WINDOW)],
        plaster(),
        Some(KITCHEN),
    );
    // The partition, with the kitchen door behind the bar's end.
    b.wall(
        "tavern partition",
        0,
        PART_X,
        (-IZ, IZ),
        (HALL_Y, HALL_TOP),
        0.2,
        &[[-2.6, -1.6, HALL_Y, HALL_Y + 2.1]],
        boards(),
        Some(KITCHEN),
    );
    // Windows (glazed) and doors.
    for (x, room) in [
        (HALL_WINDOWS[0], COMMON),
        (HALL_WINDOWS[1], COMMON),
        (HALL_WINDOWS[2], KITCHEN),
    ] {
        b.window(
            "tavern front window",
            [x, HALL_Y + 1.475, -HZ + t * 0.5],
            0.0,
            [0.5, 0.525],
            (room, ""),
        );
    }
    b.window(
        "tavern kitchen back window",
        [KITCHEN_BACK_WINDOW, HALL_Y + 1.475, HZ - t * 0.5],
        0.0,
        [0.5, 0.525],
        ("", KITCHEN),
    );
    // The common room's back window opens outward, low and tall enough to climb out of.
    b.casement(
        BACK_WINDOW,
        [BACK_WINDOW_X, HALL_Y + BACK_WINDOW_SILL + 0.8, HZ - t * 0.5],
        0.0,
        [0.5, 0.8],
        100.0,
        ("", COMMON),
    );
    back_lean_to(b);
    b.window(
        "tavern kitchen east window",
        [HX - t * 0.5, HALL_Y + 1.475, KITCHEN_EAST_WINDOW],
        90.0,
        [0.5, 0.525],
        ("", KITCHEN),
    );
    b.door(
        "tavern front door",
        [(DOOR_X.0 + DOOR_X.1) * 0.5, HALL_Y + 1.05, -HZ + t * 0.5],
        0.0,
        [0.6, 1.05],
        100.0,
        true,
        (COMMON, ""),
    );
    b.door(
        "tavern kitchen door",
        [PART_X, HALL_Y + 1.05, -2.1],
        90.0,
        [0.5, 1.05],
        95.0,
        true,
        (KITCHEN, COMMON),
    );
    let dark = timber();
    // Ceiling joists in the common room: load-bearing timbers that char in a fire and fall
    // when too little of them is left (each a little different: where it gives first, which
    // end hangs on).
    for k in 0..6 {
        let x = -6.2 + f64::from(k) * 1.6;
        let length = (IZ * 2.0) as f32;
        let e = prop(
            b.c,
            "tavern joist",
            Transform::from_translation(b.p(x, HALL_TOP - 0.09, 0.0))
                .with_rotation(b.turn() * Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
            Shape::Cuboid {
                size: [length, 0.18, 0.18],
            },
            dark,
        );
        b.c.entity(e).insert(Timber {
            length_m: length,
            section_m: [0.18, 0.18],
            holds: [0.38, 0.31, 0.44, 0.35, 0.42, 0.33][k as usize],
            hinge: [1.0, -1.0, 0.0, 1.0, -1.0, 1.0][k as usize],
            ..Default::default()
        });
    }
}

/// The upstairs floor (with the stairwell), walls, passage and partitions.
fn upstairs(b: &mut Builder) {
    // Floor with the stairwell over the stair (x -IX .. -3.5, z 2.75 .. IZ).
    b.lined(
        "tavern upstairs floor",
        [-IX, HALL_TOP, -IZ],
        [IX, UPPER_Y, 2.75],
        boards(),
        UPSTAIRS,
    );
    b.lined(
        "tavern upstairs floor",
        [-3.5, HALL_TOP, 2.75],
        [IX, UPPER_Y, IZ],
        boards(),
        UPSTAIRS,
    );
    let t = HX - IX;
    let wy = (HALL_TOP, UPPER_TOP);
    let win = upper_window;
    b.wall(
        "tavern upstairs wall",
        2,
        -HZ + t * 0.5,
        (-HX, HX),
        wy,
        t,
        &UPPER_WINDOWS.map(win),
        plaster(),
        Some(UPSTAIRS),
    );
    b.wall(
        "tavern upstairs wall",
        2,
        HZ - t * 0.5,
        (-HX, HX),
        wy,
        t,
        &[win(UPPER_BACK_WINDOW)],
        plaster(),
        Some(UPSTAIRS),
    );
    for x in [-HX + t * 0.5, HX - t * 0.5] {
        b.wall(
            "tavern upstairs wall",
            0,
            x,
            (-IZ, IZ),
            wy,
            t,
            &[],
            plaster(),
            Some(UPSTAIRS),
        );
    }
    for x in UPPER_WINDOWS {
        b.window(
            "tavern upstairs window",
            [x, UPPER_Y + 1.35, -HZ + t * 0.5],
            0.0,
            [0.45, 0.45],
            (UPSTAIRS, ""),
        );
    }
    b.window(
        "tavern upstairs back window",
        [UPPER_BACK_WINDOW, UPPER_Y + 1.35, HZ - t * 0.5],
        0.0,
        [0.45, 0.45],
        ("", UPSTAIRS),
    );
    // The passage wall with three doorways, and the partitions between the rooms.
    let doorway = |a: f64| [a - 0.45, a + 0.45, UPPER_Y, UPPER_Y + 2.0];
    b.wall(
        "tavern passage wall",
        2,
        1.5,
        (-IX, IX),
        (UPPER_Y, UPPER_TOP),
        0.12,
        &[doorway(-3.2), doorway(1.3), doorway(5.6)],
        boards(),
        Some(UPSTAIRS),
    );
    for x in [-2.2, 2.2] {
        b.wall(
            "tavern room partition",
            0,
            x,
            (-IZ, 1.44),
            (UPPER_Y, UPPER_TOP),
            0.12,
            &[],
            boards(),
            Some(UPSTAIRS),
        );
    }
    // Rails round the stairwell.
    b.bx(
        "tavern stairwell rail",
        [-5.9, UPPER_Y, 2.68],
        [-3.5, UPPER_Y + 1.0, 2.76],
        timber(),
    );
    b.bx(
        "tavern stairwell rail",
        [-3.58, UPPER_Y, 2.68],
        [-3.5, UPPER_Y + 1.0, IZ],
        timber(),
    );
    // The ceiling under the roof.
    b.lined(
        "tavern ceiling",
        [-HX, UPPER_TOP, -HZ],
        [HX, UPPER_TOP + 0.2, HZ],
        boards(),
        UPSTAIRS,
    );
    // The stairwell's opening between the common room and the passage.
    b.portal(
        "tavern stairwell",
        [-5.1, HALL_TOP + 0.1, 3.25],
        0.0,
        true,
        [1.55, 0.5],
        PortalKind::Opening,
        1.0,
        (UPSTAIRS, COMMON),
    );
}

/// The shell: undercroft, frame, plaster, windows, the tiled roof and the chimney, in the
/// village's materials; and the chimney's stack as a solid from the ceiling to the pots' tops
/// (the shell draws it). The flue's top, the tavern's frame.
fn outside(b: &mut Builder) -> DVec3 {
    let shell = cottage::house(&shell(), false);
    let turn = Quat::from_rotation_y(std::f32::consts::PI);
    b.c.spawn((
        Name::new("tavern shell"),
        Transform::from_translation(b.p(0.0, 0.0, 0.0)).with_rotation(b.turn() * turn),
        Cottage {
            parts: shell.parts,
            look: CottageLook {
                plaster: 1,
                timber: 2,
                roof: 3,
                slate: false,
            },
        },
    ));
    let flue = (turn * shell.chimney_top).as_dvec3();
    let stack = b.bx(
        "tavern chimney",
        [flue.x - 0.27, UPPER_TOP + 0.2, flue.z - 0.33],
        [flue.x + 0.27, flue.y, flue.z + 0.33],
        stone(),
    );
    b.c.entity(stack).remove::<MeshRenderer>();
    flue
}

/// Stone steps up the front to a landing at the door.
fn steps(b: &mut Builder) {
    let (z0, z1) = (-HZ - 1.3, -HZ);
    // A landing wide enough for a few to stand at the door (the grey coats come in pairs),
    // and the flight down toward the east from its end.
    let top_x = -1.7;
    b.bx(
        "tavern landing",
        [-5.3, 0.0, z0],
        [top_x, HALL_Y, z1],
        stone(),
    );
    let n = 11;
    let rise = HALL_Y / f64::from(n + 1);
    for k in 0..n {
        let top = HALL_Y - rise * f64::from(k + 1);
        let x = top_x + 0.3 * f64::from(k);
        b.bx("tavern step", [x, 0.0, z0], [x + 0.3, top, z1], stone());
    }
    // A rail along the open side.
    let len = 0.3 * f64::from(n);
    let a = (HALL_Y / len).atan();
    prop(
        b.c,
        "tavern step rail",
        Transform::from_translation(b.p(top_x + len * 0.5, HALL_Y * 0.5 + 0.95, z0 + 0.05))
            .with_rotation(Quat::from_rotation_z(-a as f32)),
        Shape::Cuboid {
            size: [(len / a.cos()) as f32, 0.07, 0.07],
        },
        timber(),
    );
    for k in [0, 5, 10] {
        let x = top_x + 0.3 * f64::from(k) + 0.15;
        let top = HALL_Y - rise * f64::from(k + 1);
        b.deco(
            "tavern step post",
            [x - 0.04, top, z0 + 0.01],
            [x + 0.04, top + 0.95 + 0.1, z0 + 0.09],
            timber(),
        );
    }
    // The sign over the door.
    b.deco(
        "tavern sign",
        [-3.9, HALL_TOP - 0.55, -HZ - 0.5],
        [-3.1, HALL_TOP - 0.05, -HZ - 0.45],
        mat(MaterialPreset::WoodPlanks, [0.55, 0.36, 0.2]),
    );
    b.deco(
        "tavern sign bracket",
        [-3.52, HALL_TOP - 0.05, -HZ - 0.55],
        [-3.48, HALL_TOP, -HZ],
        timber(),
    );
}

/// Tables and benches, the hearth, the bar, the stair up.
fn common_room(b: &mut Builder, flue: DVec3) {
    let y = HALL_Y;
    // The hearth on the west wall: an open fireplace with a kept fire, its smoke up the
    // chimney at the west end.
    b.fireplace(
        "tavern hearth",
        [-IX + 0.325, y, 0.0],
        Vec3::X,
        [1.2, 0.95, 0.65],
        0.4,
        HALL_TOP - y,
        flue.to_array(),
    );
    // Three tables with benches either side; a chair spot at each bench place. A lantern
    // hangs over each from the ceiling on its chain, a candle burns on it. The tables are the
    // animation module's for a meal (`TABLE_HEIGHT` high, their edges `TABLE_NEAR` ahead of
    // the places, a bowl and a tankard at each, dining.rs): 0.6 m across, the two places
    // facing over it 0.75 m apart.
    for (k, (tx, tz)) in [(-4.2, -2.2), (-1.4, -2.2), (-1.8, 1.0)]
        .into_iter()
        .enumerate()
    {
        b.hung_lantern(
            "tavern lantern",
            [tx, y + 2.3, tz],
            Hook::Chain(HALL_TOP),
            lantern(HALL_LANTERN_LM),
            1.15,
            LitHours::always(),
        );
        // Between the places, clear of the bowls, the tankards and the dice tray.
        let (cx, cz) = [(0.0, -0.05), (-0.2, 0.0), (0.0, 0.0)][k];
        b.lamp(
            "tavern table candle",
            candle(13.0),
            [tx + cx, y + 0.74, tz + cz],
            0.85,
            LitHours::always(),
        );
        b.furniture(
            "tavern table",
            [tx - 0.8, y, tz - 0.3],
            [tx + 0.8, y + 0.74, tz + 0.3],
            30.0,
            true,
        );
        for side in [-1.0f64, 1.0] {
            let bz = tz + side * 0.755;
            b.furniture(
                "tavern bench",
                [tx - 0.75, y, bz - 0.15],
                [tx + 0.75, y + 0.45, bz + 0.15],
                12.0,
                false,
            );
            for along in [-0.4, 0.4] {
                // Seated facing the table: the spot 0.38 m in front of the seat's middle.
                let at = [tx + along, y, bz - side * 0.38];
                b.spot(
                    &format!(
                        "tavern seat {}",
                        k * 4 + (side > 0.0) as usize * 2 + (along > 0.0) as usize
                    ),
                    at,
                    Vec3::new(0.0, 0.0, -side as f32),
                    UseSpot {
                        kind: SpotKind::Chair,
                        action: "sit".into(),
                        room: COMMON.into(),
                        ..Default::default()
                    },
                );
            }
        }
    }
    // A dice tray on the hearth table, east of its candle: Bones with whoever's in.
    crate::dice::board(b, COMMON, [-3.82, y + 0.74, -2.2], 0.0, 1.25, 0.74);
    // The bar along the partition: the counter, barrels behind it, the innkeeper's place.
    b.furniture(
        "tavern bar",
        [0.6, y, -1.0],
        [1.1, y + 1.05, 2.6],
        40.0,
        true,
    );
    b.deco(
        "tavern bar top",
        [0.55, y + 1.05, -1.05],
        [1.15, y + 1.1, 2.65],
        timber(),
    );
    for z in [0.2, 1.0, 1.8] {
        b.furniture(
            "tavern ale barrel",
            [1.45, y, z - 0.3],
            [1.85, y + 0.8, z + 0.3],
            15.0,
            true,
        );
    }
    b.spot(
        "tavern bar spot",
        [1.35, y, -0.6],
        Vec3::NEG_X,
        UseSpot {
            kind: SpotKind::Counter,
            owner: HOUSEHOLD.into(),
            room: COMMON.into(),
            hours: [7.0, 23.5],
            ..Default::default()
        },
    );
    // Somewhere to lean at the bar's front, and by the hearth.
    for (name, at, face) in [
        ("tavern bar lean", [0.2, y, 1.6], Vec3::X),
        ("tavern hearth lean", [-5.6, y, -1.6], Vec3::Z),
    ] {
        b.spot(
            name,
            at,
            face,
            UseSpot {
                kind: SpotKind::Lean,
                action: "lean".into(),
                room: COMMON.into(),
                ..Default::default()
            },
        );
    }
    // A straw pallet on the floor at the west end, before the stair's high end: the
    // market's "tinker" sleeps on it once the house shuts (cutpurse.rs). Its spot is the
    // sleeper's middle, the animation's mattress over it.
    b.spot(
        "tavern pallet",
        [
            PALLET[0] + PALLET_LEN * 0.5,
            y + PALLET_TOP - crate::builder::MATTRESS,
            PALLET[1],
        ],
        Vec3::X,
        UseSpot {
            kind: SpotKind::Bed,
            owner: format!("npc.{}", crate::cutpurse::THIEF),
            action: "sleep".into(),
            room: COMMON.into(),
            hours: [23.5, 8.0],
        },
    );
    // The stair to the rooms: up along the back wall, toward the west.
    let n = 15;
    let rise = (UPPER_Y - HALL_Y) / f64::from(n);
    for k in 0..n {
        let x1 = -2.5 - 0.27 * f64::from(k);
        let top = HALL_Y + rise * f64::from(k + 1);
        b.lined(
            "tavern stair",
            [x1 - 0.27, top - 0.2, 2.75],
            [x1, top, IZ],
            timber(),
            COMMON,
        );
    }
    // A string under the steps, so the stair reads as one piece.
    let len = 0.27 * f64::from(n);
    let a = ((UPPER_Y - HALL_Y) / len).atan();
    prop(
        b.c,
        "tavern stair string",
        Transform::from_translation(b.p(-2.5 - len * 0.5, (HALL_Y + UPPER_Y) * 0.5 - 0.2, 2.72))
            .with_rotation(Quat::from_rotation_z(a as f32)),
        Shape::Cuboid {
            size: [(len / a.cos()) as f32, 0.3, 0.06],
        },
        timber(),
    );
    // On the tables: a jug, bread.
    b.item("tavern table jug", "ale", 1, [-1.2, y + 0.76, -2.1], 0.0);
    // A tale someone left on the back table.
    b.item(
        "tavern table book",
        "the_crownless_king_and_the_well",
        1,
        [-2.3, y + 0.765, 0.85],
        25.0,
    );
    b.item(
        "tavern table bread",
        "festival_bread",
        1,
        [-1.45, y + 0.78, 1.12],
        0.0,
    );
    common_dressing(b);
}

/// The common room as it is lived in: limewash over board wainscot, hops hung along the
/// joists, a mantel shelf of pewter, candlesticks and tankards over the hearth with logs
/// beside it, shelves of tankards and crocks behind the bar and more on its top, a handrail
/// up the stair, cloaks on pegs by the door, and drink and bowls on the tables.
fn common_dressing(b: &mut Builder) {
    use showcase::outbuilding::{self as ob, Kit};
    use showcase::roomkit::{self as rk, WOOLS};
    use std::f32::consts::{FRAC_PI_2, PI};
    let (ix, iz, px) = (IX as f32, IZ as f32, PART_X as f32 - 0.1);
    let y = HALL_Y as f32;
    let h = (HALL_TOP - HALL_Y) as f32;
    let inset = 0.015;
    let len = px + ix;
    let wain = 0.9;
    let rel = |w: [f64; 4], x0: f32, sign: f32| {
        let (a, b) = (sign * (w[0] as f32 - x0), sign * (w[1] as f32 - x0));
        [a.min(b), a.max(b), w[2] as f32 - y, w[3] as f32 - y]
    };
    let mut k = Kit::new();
    // The front wall: its door and two windows; wainscot either side of the door.
    let door = [DOOR_X.0, DOOR_X.1, HALL_Y, HALL_Y + 2.1];
    let front = [
        rel(door, -ix, 1.0),
        rel(hall_window(HALL_WINDOWS[0]), -ix, 1.0),
        rel(hall_window(HALL_WINDOWS[1]), -ix, 1.0),
    ];
    k.place(ob::at(Vec3::new(-ix, y, -iz + inset), 0.0), |k| {
        rk::limewash(k, len, h, &front, 0xc033_0001);
    });
    for (a, e) in [(-ix, DOOR_X.0 as f32), (DOOR_X.1 as f32, px)] {
        k.place(ob::at(Vec3::new(a, y, -iz + inset + 0.004), 0.0), |k| {
            rk::wainscot(k, e - a, wain, 0xc033_0002 ^ a.to_bits() as u64);
        });
    }
    // The back wall: the casement out onto the lean-to; wainscot from the stair's foot.
    let back = [rel(back_window(), px, -1.0)];
    k.place(ob::at(Vec3::new(px, y, iz - inset), PI), |k| {
        rk::limewash(k, len, h, &back, 0xc033_0003);
    });
    let bw = back_window();
    for (a, e) in [(-2.5f32, bw[0] as f32), (bw[1] as f32, px)] {
        k.place(ob::at(Vec3::new(e, y, iz - inset - 0.004), PI), |k| {
            rk::wainscot(k, e - a, wain, 0xc033_0004 ^ a.to_bits() as u64);
        });
    }
    // The west wall either side of the fireplace's breast.
    let breast = 1.12f32;
    k.place(ob::at(Vec3::new(-ix + inset, y, iz), FRAC_PI_2), |k| {
        rk::limewash(
            k,
            2.0 * iz,
            h,
            &[[iz - breast, iz + breast, 0.0, h]],
            0xc033_0005,
        );
    });
    for (a, e) in [(-iz, -breast), (breast, 2.75f32)] {
        k.place(
            ob::at(Vec3::new(-ix + inset + 0.004, y, e), FRAC_PI_2),
            |k| {
                rk::wainscot(k, e - a, wain, 0xc033_0006 ^ a.to_bits() as u64);
            },
        );
    }
    // Logs stacked by the hearth and a bucket for the ash.
    k.place(
        ob::at(Vec3::new(-ix + 0.06, y, -breast - 0.05), FRAC_PI_2),
        |k| {
            rk::log_pile(k, 0.95, 0.55, 0.36, 0xc033_0007);
        },
    );
    k.place(ob::at(Vec3::new(-5.9, y, 1.45), 0.7), |k| {
        rk::bucket(k, 0.15, 0.32, 0xc033_0008);
    });
    // The mantel shelf over the fireplace's opening: plates, candlesticks, tankards, a crock.
    let mantel = -IX as f32 + 0.325 + 0.375;
    let (top, shelf) = ((crate::builder::HEARTHSTONE_M + 0.95) as f32 + 0.27, 2.1f32);
    k.place(ob::at(Vec3::new(mantel, y, shelf * 0.5), FRAC_PI_2), |k| {
        rk::shelf(k, shelf, 0.22, top);
        for (i, x) in [0.22f32, 0.5, 0.78, 1.05, 1.32, 1.6, 1.88]
            .into_iter()
            .enumerate()
        {
            let at = Vec3::new(x, top, 0.1);
            k.place(Mat4::from_translation(at), |k| match i {
                0 | 6 => rk::candlestick(k, 0xc033_0010 + i as u64),
                2 | 4 => {
                    k.place(Mat4::from_translation(Vec3::new(0.0, 0.0, -0.08)), |k| {
                        rk::plate(k, 0.13)
                    });
                }
                3 => rk::crock(k, 0.07, 0.2, Vec3::new(0.45, 0.25, 0.12)),
                _ => rk::tankard(k),
            });
        }
    });
    // Behind the bar: two shelves of tankards and crocks on the partition over the barrels.
    k.place(ob::at(Vec3::new(px - 0.002, y, -0.4), -FRAC_PI_2), |k| {
        for (row, sy) in [1.55f32, 1.95].into_iter().enumerate() {
            rk::shelf(k, 2.8, 0.24, sy);
            let mut x = 0.2 + 0.08 * row as f32;
            let mut i = row;
            while x < 2.65 {
                let at = Vec3::new(x, sy, 0.12);
                if i % 4 == 3 {
                    let col = [Vec3::new(0.32, 0.36, 0.2), Vec3::new(0.6, 0.45, 0.25)][row];
                    k.place(Mat4::from_translation(at), |k| {
                        rk::crock(k, 0.07, 0.22, col)
                    });
                    x += 0.22;
                } else {
                    k.place(ob::at(at, 1.2 + i as f32 * 0.7), rk::tankard);
                    x += 0.17;
                }
                i += 1;
            }
        }
    });
    // On the bar: tankards, a bowl, a crock of ale.
    let bar = y + 1.1;
    for (i, z) in [0.3f32, 1.35, 1.6].into_iter().enumerate() {
        k.place(
            ob::at(Vec3::new(0.82 + 0.1 * i as f32, bar, z), i as f32),
            rk::tankard,
        );
    }
    k.place(ob::at(Vec3::new(0.85, bar, -0.55), 0.0), |k| {
        rk::bowl(k, 0.09)
    });
    k.place(ob::at(Vec3::new(0.9, bar, 2.3), 0.0), |k| {
        rk::crock(k, 0.09, 0.28, Vec3::new(0.45, 0.25, 0.12));
    });
    // Hops along three joists, clear of the lanterns' chains and the stair.
    for (i, x) in [-4.6f32, -3.0, 0.2].into_iter().enumerate() {
        k.place(
            ob::at(Vec3::new(x, HALL_TOP as f32 - 0.18, -3.4), -FRAC_PI_2),
            |k| {
                rk::hops(k, 5.9, 1.18, 0.22, 0xc033_0020 + i as u64);
            },
        );
    }
    // A handrail up the stair's open side.
    k.place(ob::at(Vec3::new(-2.5, y, 2.78), PI), |k| {
        rk::stair_rail(
            k,
            15,
            0.27,
            ((UPPER_Y - HALL_Y) / 15.0) as f32,
            0.9,
            0xc033_0030,
        );
    });
    // The pallet: a straw tick on the boards, a bolster and a worn blanket, his pack at
    // its foot.
    let (px0, pz) = (PALLET[0] as f32, PALLET[1] as f32);
    let (plen, ptop) = (PALLET_LEN as f32, PALLET_TOP as f32);
    k.place(ob::at(Vec3::new(px0, y, pz), FRAC_PI_2), |k| {
        rk::straw_tick(k, 0.78, plen, ptop, 0xc033_0050);
    });
    k.place(
        ob::at(Vec3::new(px0 + 0.17, y + ptop - 0.02, pz), FRAC_PI_2),
        |k| {
            rk::bolster(k, 0.62, 0.065);
        },
    );
    k.place(
        ob::at(Vec3::new(px0 + 0.4, y + ptop + 0.02, pz), FRAC_PI_2),
        |k| {
            rk::blanket(k, 0.8, plen - 0.55, 0.11, WOOLS[2] * 0.62, 0xc033_0051);
        },
    );
    k.place(
        ob::at(Vec3::new(px0 + plen + 0.3, y, pz + 0.15), 0.4),
        |k| {
            rk::sack_lying(k, 0.52, 0.34, 0.26, 0xc033_0052);
        },
    );
    // Cloaks and a hat on pegs by the door.
    k.place(ob::at(Vec3::new(-2.7, y, -iz + inset + 0.004), 0.0), |k| {
        let pegs = rk::peg_rail(k, 1.5, 1.65, 0.5);
        for (i, &px) in pegs.iter().enumerate() {
            k.place(ob::at(Vec3::new(px, 1.65, 0.1), 0.0), |k| {
                if i == 1 {
                    rk::hat(k, 0.17, WOOLS[5] * 0.6);
                } else {
                    rk::cloak(k, 0.95, 0.45, WOOLS[i] * 0.85, 0xc033_0040 + i as u64);
                }
            });
        }
    });
    // On the tables: tankards and bowls, left where nobody sits to eat (the places' own are
    // set down when they do, dining.rs).
    let table = y + 0.74;
    for (x, z, bowl) in [
        (-4.93f32, -2.2f32, false),
        (-1.85, -2.2, false),
        (-2.05, -2.2, true),
        (-1.35, 0.9, false),
        (-2.2, 1.15, true),
    ] {
        k.place(ob::at(Vec3::new(x, table, z), x * 3.0), |k| {
            if bowl {
                rk::bowl(k, 0.08);
            } else {
                rk::tankard(k);
            }
        });
    }
    b.c.spawn((
        Name::new("tavern common room dressing"),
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

/// The kitchen: the oven and hearth, the work table, flour, the trap door and the stair down.
fn kitchen(b: &mut Builder) {
    let y = HALL_Y;
    // The hearth's block keeps you out of the fire; the dressing draws the fireplace.
    let hearth = b.bx(
        "tavern kitchen hearth",
        [2.3, y, 2.9],
        [3.7, y + 1.4, IZ],
        stone(),
    );
    b.c.entity(hearth).remove::<MeshRenderer>();
    // A kept fire on the hearth inside it (its own logs, coals, flames and light), its smoke
    // up the hood into the kitchen's own chimney: a narrow stack beside the upstairs back
    // window, through the roof near the eaves (the dressing draws it).
    let stack = b.bx(
        "tavern kitchen chimney",
        [KITCHEN_FLUE[0] - 0.2, HALL_TOP, KITCHEN_FLUE[1] - 0.24],
        [
            KITCHEN_FLUE[0] + 0.2,
            KITCHEN_FLUE_TOP,
            KITCHEN_FLUE[1] + 0.24,
        ],
        stone(),
    );
    b.c.entity(stack).remove::<MeshRenderer>();
    let fire = [3.0, y + 0.12, 3.3];
    b.c.spawn((
        engine_fire::hearth(
            0.75,
            Vec3::new(
                (KITCHEN_FLUE[0] - fire[0]) as f32,
                (KITCHEN_FLUE_TOP - fire[1]) as f32,
                (KITCHEN_FLUE[1] - fire[2]) as f32,
            ),
        ),
        Transform::from_translation(b.p(fire[0], fire[1], fire[2])).with_rotation(b.turn()),
    ))
    .insert(Name::new("tavern kitchen fire"));
    b.hung_lantern(
        "tavern kitchen lantern",
        [4.2, y + 2.3, -1.0],
        Hook::Chain(HALL_TOP),
        lantern(HALL_LANTERN_LM),
        1.0,
        LitHours::always(),
    );
    b.furniture(
        "tavern kitchen table",
        [3.5, y, -1.6],
        [5.0, y + 0.85, -0.6],
        25.0,
        true,
    );
    b.spot(
        "tavern kitchen table spot",
        [4.25, y, -0.2],
        Vec3::NEG_Z,
        UseSpot {
            kind: SpotKind::Workbench,
            owner: HOUSEHOLD.into(),
            room: KITCHEN.into(),
            hours: [5.0, 22.0],
            ..Default::default()
        },
    );
    b.spot(
        "tavern kitchen hearth spot",
        [3.0, y, 2.2],
        Vec3::Z,
        UseSpot {
            kind: SpotKind::Hearth,
            owner: HOUSEHOLD.into(),
            room: KITCHEN.into(),
            ..Default::default()
        },
    );
    // Flour sacks by the back wall (they flash in a fire).
    for (k, x) in [4.4, 5.0].into_iter().enumerate() {
        let e = b.deco(
            "tavern flour sack",
            [x - 0.25, y, 3.2],
            [x + 0.25, y + 0.7, 3.65],
            mat(MaterialPreset::Plaster, [0.86, 0.8, 0.68]),
        );
        b.c.entity(e)
            .insert(Flour {
                kg: 40.0 - k as f32 * 10.0,
                ..Default::default()
            })
            .remove::<MeshRenderer>();
    }
    // The trap door over the stair down: flush with the floor while shut (you can stand on
    // it), hinged along the east wall, and lifted up against it when open.
    b.hatch(
        TRAP_DOOR,
        [6.175, HALL_Y - 0.03, 0.7],
        180.0,
        [0.575, 1.2],
        86.0,
        false,
        (KITCHEN, CELLAR),
    );
    let n = 9;
    let rise = (HALL_Y - CELLAR_Y) / f64::from(n + 1);
    for k in 0..n {
        let z = -0.5 + 0.26 * f64::from(k);
        let top = HALL_Y - rise * f64::from(k + 1);
        b.bx(
            "tavern cellar stair",
            [5.6, CELLAR_Y, z],
            [SX, top, z + 0.26],
            stone(),
        );
    }
    // A rail along the hole's open side.
    b.bx(
        "tavern trap rail",
        [5.52, HALL_Y, -0.2],
        [5.6, HALL_Y + 0.95, 1.9],
        timber(),
    );
    kitchen_dressing(b);
}

/// The kitchen as it is lived in: limewashed walls under smoked joists; an open fireplace
/// at the back (stone cheeks, a brick hood up to the ceiling, a kept fire, a pot on a
/// crane over it); the flour sacks, shelves of crocks, pans and herbs on pegs by the
/// hearth, a drying rack of herbs and hams, bread and bowls on the table.
fn kitchen_dressing(b: &mut Builder) {
    use showcase::outbuilding::{self as ob, Kit};
    use showcase::roomkit as rk;
    use showcase::workshop as ws;
    use std::f32::consts::{FRAC_PI_2, PI};
    let (ix, iz, px) = (IX as f32, IZ as f32, PART_X as f32 + 0.1);
    let y = HALL_Y as f32;
    let h = (HALL_TOP - HALL_Y) as f32;
    let inset = 0.015;
    let len = ix - px;
    let mut k = Kit::new();
    // The walls: front with its window, back with its window and the fireplace, the east
    // end with its window (the partition stays bare boards).
    let fw = hall_window(HALL_WINDOWS[2]);
    let front = [[
        fw[0] as f32 - px,
        fw[1] as f32 - px,
        fw[2] as f32 - y,
        fw[3] as f32 - y,
    ]];
    k.place(ob::at(Vec3::new(px, y, -iz + inset), 0.0), |k| {
        rk::limewash(k, len, h, &front, 0x6c17_0001);
    });
    let bw = hall_window(KITCHEN_BACK_WINDOW);
    let back = [
        [
            ix - bw[1] as f32,
            ix - bw[0] as f32,
            bw[2] as f32 - y,
            bw[3] as f32 - y,
        ],
        [ix - 3.78, ix - 2.22, 0.0, 1.4],
    ];
    k.place(ob::at(Vec3::new(ix, y, iz - inset), PI), |k| {
        rk::limewash(k, len, h, &back, 0x6c17_0002);
    });
    let ew = hall_window(KITCHEN_EAST_WINDOW);
    let east = [[
        ew[0] as f32 + iz,
        ew[1] as f32 + iz,
        ew[2] as f32 - y,
        ew[3] as f32 - y,
    ]];
    k.place(ob::at(Vec3::new(ix - inset, y, -iz), -FRAC_PI_2), |k| {
        rk::limewash(k, 2.0 * iz, h, &east, 0x6c17_0003);
    });
    k.place(ob::at(Vec3::new(px, y + h, -iz), 0.0), |k| {
        rk::joists(k, len, 2.0 * iz, 0.8, 0.14, 0x6c17_0004);
    });
    // The fireplace: a stone hearth a hand high, cheeks either side, the burnt back, the
    // hood on its oak frame up to the ceiling.
    let (fx, fz) = (3.0f32, 3.28f32);
    k.place(ob::at(Vec3::new(fx, y, fz), 0.0), |k| {
        ob::stone_block(
            k,
            Vec3::new(0.0, 0.06, -0.01),
            Vec3::new(0.78, 0.06, 0.45),
            0x6c17_0010,
        );
        for (i, x) in [-0.575f32, 0.575].into_iter().enumerate() {
            k.place(ob::at(Vec3::new(x, 0.12, 0.0), 0.0), |k| {
                rk::hearth_cheek(k, 0.25, 1.14, 0.88, -x.signum(), 0x6c17_0011 + i as u64);
            });
        }
        k.place(ob::at(Vec3::new(0.0, 0.12, 0.43), PI), |k| {
            rk::fireback(k, 0.92, 1.14, 0x6c17_0013);
        });
        ws::hood(
            k,
            1.4,
            Vec2::new(0.75, 0.44),
            h,
            Vec2::new(0.2, 0.24),
            Vec2::new(KITCHEN_FLUE[0] as f32 - fx, KITCHEN_FLUE[1] as f32 - fz),
        );
        // The pot crane on its post by the west cheek, the cauldron over the logs.
        k.place(ob::at(Vec3::new(-0.37, 0.12, 0.3), 0.485), |k| {
            let hook = rk::crane(k, 1.1, 0.42);
            k.place(ob::at(hook, 0.0), |k| rk::cauldron(k, 0.17, 0.4));
        });
    });
    // The stack up from the hood through the upstairs passage and the roof.
    ws::chimney(
        &mut k,
        Vec2::new(KITCHEN_FLUE[0] as f32, KITCHEN_FLUE[1] as f32),
        Vec2::new(0.2, 0.24),
        HALL_TOP as f32,
        KITCHEN_FLUE_TOP as f32,
        0x6c17_0015,
    );
    // A bucket by the hearth; logs stacked against the partition under the pans.
    k.place(ob::at(Vec3::new(3.98, y, 2.62), 0.4), |k| {
        rk::bucket(k, 0.14, 0.3, 0x6c17_0020);
    });
    let pf = px + 0.002;
    k.place(ob::at(Vec3::new(pf, y, 2.7), FRAC_PI_2), |k| {
        rk::log_pile(k, 1.0, 0.62, 0.38, 0x6c17_0021);
    });
    k.place(ob::at(Vec3::new(pf, y, 2.7), FRAC_PI_2), |k| {
        let pegs = rk::peg_rail(k, 1.6, 1.72, 0.4);
        for (i, &x) in pegs.iter().enumerate() {
            k.place(ob::at(Vec3::new(x, 1.7, 0.05), 0.0), |k| match i {
                1 => rk::herbs(k, 0x6c17_0022),
                3 => rk::pan(k, 0.1),
                _ => rk::pan(k, 0.13 + 0.02 * i as f32),
            });
        }
    });
    // Sacks under the back window (the flour ones the fire knows of, and a half-empty one).
    for (i, (x, w, sh)) in [
        (4.4f32, 0.5f32, 0.72f32),
        (5.0, 0.5, 0.68),
        (5.52, 0.42, 0.5),
    ]
    .into_iter()
    .enumerate()
    {
        k.place(ob::at(Vec3::new(x, y, 3.43), i as f32 * 0.9), |k| {
            rk::sack(k, w, sh, 0x6c17_0030 + i as u64);
        });
    }
    // Two shelves of crocks and bowls on the back wall, east of the window.
    let glaze = [
        Vec3::new(0.45, 0.25, 0.12),
        Vec3::new(0.32, 0.36, 0.2),
        Vec3::new(0.6, 0.45, 0.25),
        Vec3::new(0.25, 0.2, 0.15),
        Vec3::new(0.55, 0.3, 0.16),
    ];
    k.place(ob::at(Vec3::new(6.62, y, iz - inset), PI), |k| {
        for (row, sy) in [1.5f32, 1.95].into_iter().enumerate() {
            rk::shelf(k, 1.85, 0.26, sy);
            let mut x = 0.18 + row as f32 * 0.07;
            let mut i = row * 2;
            while x < 1.7 {
                let at = Vec3::new(x, sy, 0.13);
                if i % 3 == 2 {
                    k.place(Mat4::from_translation(at), |k| rk::bowl(k, 0.075));
                    x += 0.2;
                } else {
                    let r = 0.05 + 0.025 * ((i * 7) % 3) as f32;
                    let ch = 0.14 + 0.05 * ((i * 5) % 3) as f32;
                    k.place(Mat4::from_translation(at), |k| {
                        rk::crock(k, r, ch, glaze[i % glaze.len()]);
                    });
                    x += 2.0 * r + 0.07;
                }
                i += 1;
            }
        }
    });
    // A drying rack across the room by the fire: herbs, and the hams at its ends.
    k.place(ob::at(Vec3::new(2.6, y + h, 1.0), 0.0), |k| {
        let hooks = rk::rack(k, 2.1, 0.3);
        let last = hooks.len() - 1;
        for (i, hook) in hooks.into_iter().enumerate() {
            k.place(ob::at(hook, i as f32 * 1.3), |k| {
                if i == 0 || i == last {
                    rk::ham(k);
                } else {
                    rk::herbs(k, 0x6c17_0040 + i as u64);
                }
            });
        }
    });
    // The table: bread on its board, bowls, a crock and a tankard.
    let top = y + 0.85;
    k.place(ob::at(Vec3::new(4.05, top, -1.1), 0.25), |k| {
        rk::bread_board(k, 0x6c17_0050);
    });
    for (x, z) in [(4.6f32, -0.85f32), (4.75, -1.3)] {
        k.place(ob::at(Vec3::new(x, top, z), 0.0), |k| rk::bowl(k, 0.08));
    }
    k.place(ob::at(Vec3::new(3.7, top, -0.8), 0.0), |k| {
        rk::crock(k, 0.07, 0.2, glaze[1]);
    });
    k.place(ob::at(Vec3::new(4.4, top, -1.4), 1.0), rk::tankard);
    b.c.spawn((
        Name::new("tavern kitchen dressing"),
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

/// The cellar: barrels, the cheese, the lantern on its hook, coal in the coal store.
fn cellar(b: &mut Builder) {
    let y = CELLAR_Y + 0.04;
    let barrel = mat(MaterialPreset::WoodPlanks, [0.48, 0.34, 0.22]);
    // Racks of barrels along the front wall, on their sides.
    for k in 0..5 {
        let x = -5.8 + f64::from(k) * 1.0;
        for (row, h) in [(0, 0.0), (1, 0.72)] {
            if row == 1 && k % 2 == 1 {
                continue;
            }
            commands_barrel(
                b,
                "tavern cellar barrel",
                [x, y + 0.36 + h, -SZ + 0.55],
                &barrel,
            );
        }
    }
    // Standing barrels in the middle, a gap to jump between two stacks.
    for (x, z) in [
        (-1.8, -0.6),
        (-1.0, -0.6),
        (0.6, 1.4),
        (0.6, 2.2),
        (3.8, 2.6),
    ] {
        let e = b.bx(
            "tavern cellar barrel",
            [x - 0.32, y, z - 0.32],
            [x + 0.32, y + 0.85, z + 0.32],
            barrel,
        );
        b.c.entity(e).insert(crate::builder::FurnitureLook {
            kind: showcase::furniture::Kind::Barrel,
            size: Vec3::new(0.64, 0.85, 0.64),
            seed: (x * 10.0 + z * 3.0).abs() as u64 % 4,
        });
    }
    // The cheese barrel, the rat's.
    let cheese = b.bx(CHEESE_BARREL, [2.6, y, -2.9], [3.3, y + 0.9, -2.2], barrel);
    b.c.entity(cheese).insert((
        crate::builder::FurnitureLook {
            kind: showcase::furniture::Kind::Barrel,
            size: Vec3::new(0.7, 0.9, 0.7),
            seed: 2,
        },
        stage_id(CHEESE_BARREL),
        Saved,
        ItemContainer::with_loot(CHEESE_BARREL, "cellar_crate"),
    ));
    b.item(
        "cellar cheese",
        "cheese_wedge",
        1,
        [2.95, y + 0.95, -2.55],
        30.0,
    );
    // Shelving to crawl under along the back.
    b.bx(
        "tavern cellar shelf",
        [1.9, y + 0.75, 2.9],
        [4.9, y + 0.8, SZ],
        barrel,
    );
    for x in [1.95, 4.85] {
        b.bx(
            "tavern cellar shelf leg",
            [x - 0.04, y, 2.92],
            [x + 0.04, y + 1.6, 2.98],
            barrel,
        );
    }
    b.bx(
        "tavern cellar shelf",
        [1.9, y + 1.5, 2.9],
        [4.9, y + 1.55, SZ],
        barrel,
    );
    // The lantern on its hook by the stair's foot, lit; a dim glow from the vents.
    b.deco(
        "Cellar lantern hook",
        [5.5, 1.95, 2.3],
        [5.55, 2.25, 2.35],
        timber(),
    );
    // Hanging by its ring from the peg's foot; taken, it goes with whoever took it.
    let lantern_on_hook = b.item(
        "Cellar lantern",
        "lantern",
        1,
        [5.525, 1.95 - LANTERN_RING_M, 2.325],
        0.0,
    );
    b.c.entity(lantern_on_hook)
        .insert((lantern(CELLAR_LANTERN_LM), LampBody, LitHours::always()));
    // The coal store: a heap, a chute's mouth under the back door's lintel.
    let heap = prop(
        b.c,
        "tavern coal heap",
        Transform::from_translation(b.p(-5.6, y + 0.2, 2.8)).with_scale(Vec3::new(1.4, 0.5, 1.0)),
        Shape::Sphere {
            radius: 0.8,
            segments: 0,
        },
        StandardMaterial::hex(0x111214).with_roughness(0.7),
    );
    b.c.entity(heap).remove::<MeshRenderer>();
    cellar_dressing(b);
}

/// The cellar as it is kept: the hall floor's joists overhead with hams and cheeses hung from
/// them, cheese wheels, crocks and sacks on the shelves (the way under them kept clear), sacks
/// against the walls, and the coal heaped in its store.
fn cellar_dressing(b: &mut Builder) {
    use showcase::outbuilding::{self as ob, Kit};
    use showcase::roomkit as rk;
    let y = (CELLAR_Y + 0.04) as f32;
    let top = CELLAR_TOP as f32;
    let (sx, sz) = (SX as f32, SZ as f32);
    let mut k = Kit::new();
    // Joists under the hall floor, short of the stair's hole at the east end.
    k.place(ob::at(Vec3::new(-sx, top, -sz), 0.0), |k| {
        rk::joists(k, 5.5 + sx, 2.0 * sz, 0.9, 0.2, 0x5e11_0001);
    });
    // Hams hung from the joists over the racked casks, out of the way of heads.
    for (i, (x, z)) in [(-4.8f32, -3.0f32), (-2.8, -3.0), (-1.25, -3.1)]
        .into_iter()
        .enumerate()
    {
        k.place(ob::at(Vec3::new(x, top - 0.2, z), i as f32), rk::ham);
    }
    // The shelves: cheese wheels and crocks on the lower, crocks and sacks on the upper.
    let (lower, upper) = (y + 0.8, y + 1.55);
    for (i, x) in [2.2f32, 2.65, 3.2, 3.75, 4.3].into_iter().enumerate() {
        let z = 3.25;
        k.place(ob::at(Vec3::new(x, lower, z), i as f32 * 0.8), |k| {
            if i % 2 == 0 {
                rk::cheese(k, 0.19, 0.12, i == 2);
                if i != 2 {
                    k.place(Mat4::from_translation(Vec3::Y * 0.12), |k| {
                        rk::cheese(k, 0.17, 0.11, false);
                    });
                }
            } else {
                rk::crock(k, 0.1, 0.3, Vec3::new(0.45, 0.28, 0.14));
            }
        });
    }
    for (i, x) in [2.15f32, 2.6, 3.3, 3.95, 4.55].into_iter().enumerate() {
        k.place(ob::at(Vec3::new(x, upper, 3.25), i as f32), |k| {
            if i == 2 || i == 4 {
                rk::sack(k, 0.4, 0.45, 0x5e11_0010 + i as u64);
            } else {
                rk::crock(k, 0.08, 0.22, Vec3::new(0.32, 0.36, 0.2));
            }
        });
    }
    // Sacks against the front wall's east end and by the stair's foot.
    for (i, (x, z, w, h)) in [
        (1.0f32, -3.15f32, 0.5f32, 0.7f32),
        (1.55, -3.2, 0.45, 0.62),
        (1.25, -2.75, 0.45, 0.5),
        (5.0, -2.9, 0.5, 0.72),
    ]
    .into_iter()
    .enumerate()
    {
        k.place(ob::at(Vec3::new(x, y, z), i as f32 * 1.1), |k| {
            rk::sack(k, w, h, 0x5e11_0020 + i as u64);
        });
    }
    // The coal store's heap under the chute.
    k.place(ob::at(Vec3::new(-5.6, y, 2.8), 0.0), |k| {
        rk::coal_heap(k, 2.2, 1.5, 0.6, 0x5e11_0030);
    });
    b.c.spawn((
        Name::new("tavern cellar dressing"),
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

/// A barrel on its side along Z.
fn commands_barrel(b: &mut Builder, name: &str, at: [f64; 3], m: &StandardMaterial) {
    let e = prop(
        b.c,
        name,
        Transform::from_translation(b.p(at[0], at[1], at[2]))
            .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
        Shape::Cylinder {
            radius: 0.36,
            height: 0.95,
            segments: 0,
        },
        *m,
    );
    b.c.entity(e)
        .insert((
            RigidBody::fixed(),
            Collider::cuboid(Vec3::new(0.36, 0.475, 0.36)),
        ))
        .remove::<MeshRenderer>();
    // Drawn as a staved cask on its chocks (the cylinder stays its collider).
    let look = b.deco(
        &format!("{name} look"),
        [at[0] - 0.36, at[1] - 0.36, at[2] - 0.475],
        [at[0] + 0.36, at[1] + 0.36, at[2] + 0.475],
        *m,
    );
    b.c.entity(look).insert(crate::builder::FurnitureLook {
        kind: showcase::furniture::Kind::Barrel,
        size: Vec3::new(0.72, 0.72, 0.95),
        seed: (at[0] * 10.0 + at[1] * 7.0).abs() as u64 % 4,
    });
}

/// Three rooms upstairs: two to let, the east one the innkeepers'.
fn bedrooms(b: &mut Builder) {
    let y = UPPER_Y;
    for (k, x) in [-5.6, -1.0, 3.4].into_iter().enumerate() {
        let owner = if k == 2 { HOUSEHOLD } else { "" };
        // A bed against the front wall, drawn half a meter high but solid only to 0.3 m.
        let (z0, z1) = (-IZ, -IZ + 2.0);
        let bed = b.furniture(
            "tavern bed",
            [x - 0.5, y, z0],
            [x + 0.5, y + 0.3, z1],
            25.0,
            true,
        );
        // The two rooms to let are the player's for a night's rent.
        if k < 2 {
            b.c.entity(bed).insert(crate::beds::Bed {
                rent: ROOM_RENT,
                inn: "tavern",
            });
        }
        b.spot(
            &format!("tavern bed {}", k + 1),
            [x, y, (z0 + z1) * 0.5],
            Vec3::Z,
            UseSpot {
                kind: SpotKind::Bed,
                owner: owner.into(),
                action: "sleep".into(),
                room: UPSTAIRS.into(),
                hours: [21.0, 7.0],
            },
        );
        // The innkeepers' room has a second bed, the cook's, by the east wall.
        if k == 2 {
            let x2 = x + 2.4;
            b.furniture(
                "tavern cook's bed",
                [x2 - 0.5, y, z0],
                [x2 + 0.5, y + 0.3, z1],
                25.0,
                true,
            );
            b.spot(
                "tavern bed 4",
                [x2, y, (z0 + z1) * 0.5],
                Vec3::Z,
                UseSpot {
                    kind: SpotKind::Bed,
                    owner: owner.into(),
                    action: "sleep".into(),
                    room: UPSTAIRS.into(),
                    hours: [21.0, 7.0],
                },
            );
        }
        // The rooms to let have a second bed by the partition, a lodger's: the market's
        // street players lodge here (busking.rs).
        if k < 2 {
            let x2 = x + LODGER_DX;
            b.furniture(
                "tavern lodger's bed",
                [x2 - 0.5, y, z0],
                [x2 + 0.5, y + 0.3, z1],
                25.0,
                true,
            );
            b.spot(
                &format!("tavern lodger's bed {}", k + 1),
                [x2, y, (z0 + z1) * 0.5],
                Vec3::Z,
                UseSpot {
                    kind: SpotKind::Bed,
                    owner: crate::busking::LODGERS.into(),
                    action: "sleep".into(),
                    room: UPSTAIRS.into(),
                    hours: [21.0, 7.0],
                },
            );
        }
        // A chest at the foot, a candle.
        b.furniture(
            "tavern room chest",
            [x + 0.7, y, -IZ + 0.05],
            [x + 1.4, y + 0.5, -IZ + 0.55],
            10.0,
            true,
        );
        // A lantern on the chest, lit in the evening.
        b.lamp(
            "tavern room lantern",
            lantern(ROOM_LANTERN_LM),
            [x + 1.2, y + 0.5, -IZ + 0.3],
            1.0,
            LitHours::household(),
        );
    }
    b.hung_lantern(
        "tavern passage lantern",
        [0.0, y + 2.05, 2.6],
        Hook::Chain(UPPER_TOP),
        lantern(HALL_LANTERN_LM),
        1.0,
        LitHours::always(),
    );
    bedrooms_dressing(b);
}

/// The rooms upstairs' lining and things: limewash over the outer walls, hewn joists under
/// the ceiling, a straw tick, bolster and wool blanket on each bed, a rag rug beside it, a
/// peg rail by each room's door with a cloak and a hat, boots by the first room's bed.
fn bedrooms_dressing(b: &mut Builder) {
    use showcase::outbuilding::{self as ob, Kit};
    use showcase::roomkit::{self as rk, WOOLS};
    use std::f32::consts::{FRAC_PI_2, PI};
    let (ix, iz, y) = (IX as f32, IZ as f32, UPPER_Y as f32);
    let h = (UPPER_TOP - UPPER_Y) as f32;
    let inset = 0.015;
    let mut k = Kit::new();
    // The front wall, its three windows; the back, its one; the ends.
    let front: Vec<[f32; 4]> = UPPER_WINDOWS
        .iter()
        .map(|&a| {
            let w = upper_window(a);
            [
                w[0] as f32 + ix,
                w[1] as f32 + ix,
                w[2] as f32 - y,
                w[3] as f32 - y,
            ]
        })
        .collect();
    k.place(ob::at(Vec3::new(-ix, y, -iz + inset), 0.0), |k| {
        rk::limewash(k, 2.0 * ix, h, &front, 0x7a3e_0001);
    });
    let w = upper_window(UPPER_BACK_WINDOW);
    let back = [[
        ix - w[1] as f32,
        ix - w[0] as f32,
        w[2] as f32 - y,
        w[3] as f32 - y,
    ]];
    k.place(ob::at(Vec3::new(ix, y, iz - inset), PI), |k| {
        rk::limewash(k, 2.0 * ix, h, &back, 0x7a3e_0002);
    });
    k.place(ob::at(Vec3::new(-ix + inset, y, iz), FRAC_PI_2), |k| {
        rk::limewash(k, 2.0 * iz, h, &[], 0x7a3e_0003);
    });
    k.place(ob::at(Vec3::new(ix - inset, y, -iz), -FRAC_PI_2), |k| {
        rk::limewash(k, 2.0 * iz, h, &[], 0x7a3e_0004);
    });
    // Joists across the house, over the partitions.
    k.place(
        ob::at(Vec3::new(-ix, UPPER_TOP as f32, iz), FRAC_PI_2),
        |k| {
            rk::joists(k, 2.0 * iz, 2.0 * ix, 0.7, 0.14, 0x7a3e_0005);
        },
    );
    // The beds, heads to the front wall; a rug beside each but the cook's and the lodgers',
    // past the chest.
    let top = y + 0.5;
    let lodger = LODGER_DX as f32;
    let beds = [
        (-5.6f32, 3usize),
        (-1.0, 2),
        (3.4, 1),
        (5.8, 4),
        (-5.6 + lodger, 5),
        (-1.0 + lodger, 0),
    ];
    for (i, &(x, wool)) in beds.iter().enumerate() {
        let seed = 0x7a3e_0100 + i as u64 * 16;
        k.place(ob::at(Vec3::new(x, y + 0.3, -iz + 0.04), 0.0), |k| {
            rk::straw_tick(k, 0.94, 1.92, 0.2, seed);
        });
        k.place(ob::at(Vec3::new(x, top - 0.03, -iz + 0.22), 0.0), |k| {
            rk::bolster(k, 0.84, 0.075);
        });
        k.place(ob::at(Vec3::new(x, top + 0.03, -iz + 0.42), 0.0), |k| {
            rk::blanket(k, 0.98, 1.56, 0.24, WOOLS[wool], seed);
        });
        if i < 3 {
            k.place(ob::at(Vec3::new(x + 0.95, y, -iz + 1.5), 0.0), |k| {
                rk::rug(k, 0.7, 1.3, seed);
            });
        }
    }
    k.place(ob::at(Vec3::new(-5.3, y, -iz + 2.35), 2.6), |k| {
        rk::boots(k, true, 0x7a3e_0006);
    });
    // Peg rails on the passage wall inside each room, by its door.
    let face = 1.5 - 0.06 - 0.002;
    let rails = [(-6.3f32, -3.9f32), (-1.9, 0.6), (2.6, 4.9)];
    for (i, (a, e)) in rails.into_iter().enumerate() {
        let cloak = WOOLS[(i * 2 + 1) % WOOLS.len()] * 0.85;
        let felt = WOOLS[(i + 4) % WOOLS.len()] * 0.6;
        k.place(ob::at(Vec3::new(e, y, face), PI), |k| {
            let pegs = rk::peg_rail(k, e - a, 1.62, 0.45);
            if let Some(&px) = pegs.first() {
                k.place(ob::at(Vec3::new(px, 1.62, 0.12), 0.0), |k| {
                    rk::cloak(k, 0.9, 0.45, cloak, 0x7a3e_0010 + i as u64);
                });
            }
            if let Some(&px) = pegs.last() {
                k.place(ob::at(Vec3::new(px, 1.62, 0.1), 0.0), |k| {
                    rk::hat(k, 0.17, felt);
                });
            }
        });
    }
    b.c.spawn((
        Name::new("tavern rooms dressing"),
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

/// Whether a point (the farm's frame) is inside the tavern's walls.
#[cfg(test)]
pub fn in_tavern(p: DVec3) -> bool {
    let l = p - TAVERN;
    l.x.abs() < HX && l.z.abs() < HZ && l.y < UPPER_TOP
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine::world::Interact;
    use engine::world::interior::{Indoors, Portal};

    fn app() -> App {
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
                records: Some(engine_rpg::RpgRecords::base()),
            },
        ));
        app.insert_resource(Site::VALLEY);
        crate::people::register(&mut app);
        crate::doors::register(&mut app);
        app.add_systems(Startup, (build, crate::people::spawn_all).chain());
        app.update_n(3);
        app
    }

    fn named(world: &mut World, name: &str) -> Option<Entity> {
        let mut q = world.query::<(Entity, &Name)>();
        q.iter(world)
            .find(|(_, n)| n.as_str() == name)
            .map(|(e, _)| e)
    }

    /// `--at <place>` (the editor's Play from here): a room's floor, or a place's middle.
    #[test]
    fn play_from_a_place_starts_on_its_floor() {
        let mut app = app();
        app.insert_resource(engine_script::ScriptSettings {
            folder: "rpg/scripts".into(),
            ..Default::default()
        });
        app.world.resource_mut::<EngineConfig>().asset_root =
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets").into();
        for (id, room) in [
            ("tavern.cellar", Some(CELLAR)),
            ("tavern.common", Some(COMMON)),
        ] {
            let feet = crate::flow::story_place(&mut app.world, id).unwrap();
            let indoors = app.world.resource::<Indoors>();
            assert_eq!(
                indoors
                    .room_at(feet + DVec3::Y * 0.5)
                    .map(|r| r.name.as_str()),
                room,
                "{id}: {feet:?}"
            );
        }
        let village = crate::flow::story_place(&mut app.world, "village").unwrap();
        assert!(village.length() < 1.0, "the market square: {village:?}");
        assert!(crate::flow::story_place(&mut app.world, "nowhere").is_err());
    }

    #[test]
    fn every_room_is_where_the_quests_and_the_fire_look_for_it() {
        let app = app();
        let site = Site::VALLEY;
        let at = |x: f64, y: f64, z: f64| site.at(TAVERN + DVec3::new(x, y, z));
        let indoors = app.world.resource::<Indoors>();
        for (p, room) in [
            (at(-3.0, HALL_Y + 1.0, 0.0), COMMON),
            (at(4.5, HALL_Y + 1.0, 0.0), KITCHEN),
            (at(0.0, UPPER_Y + 1.0, -2.0), UPSTAIRS),
            (at(0.0, 1.0, -1.0), CELLAR),
            (at(-5.0, 1.0, 2.0), COAL_STORE),
            // The foot of the cellar stair, and the top of the hall's.
            (at(6.1, 0.6, 1.7), CELLAR),
            (at(-6.0, UPPER_Y + 0.5, 2.2), UPSTAIRS),
        ] {
            assert_eq!(
                indoors.room_at(p).map(|r| r.name.as_str()),
                Some(room),
                "{p:?}"
            );
        }
        assert!(indoors.room_at(at(0.0, 1.0, -6.0)).is_none(), "outside");
        // Every portal joins rooms that exist (or the outside).
        let names: Vec<&str> = indoors.rooms.iter().map(|r| r.name.as_str()).collect();
        for p in &indoors.portals {
            for side in [&p.portal.front, &p.portal.back] {
                assert!(side.is_empty() || names.contains(&side.as_str()), "{side}");
            }
        }
    }

    #[test]
    fn the_coal_store_door_opens_with_the_use_key_and_lets_you_out() {
        let mut app = app();
        let door = named(&mut app.world, BACK_DOOR).unwrap();
        assert_eq!(app.world.get::<Portal>(door).unwrap().open, 0.0, "shut");
        let h = *app.world.get::<crate::doors::Hinged>(door).unwrap();
        assert!(app.world.get::<Collider>(h.blocker).is_some(), "barred");
        let shut_leaf = app.world.get::<Transform>(h.leaf).unwrap().rotation;
        let someone = app.world.spawn(Transform::default()).id();
        app.world.write_message(Interact {
            actor: someone,
            target: door,
            from: DVec3::ZERO,
        });
        app.update_n(90);
        assert_eq!(app.world.get::<Portal>(door).unwrap().open, 1.0);
        assert!(
            app.world.get::<Collider>(h.blocker).is_none(),
            "the way is clear"
        );
        let open_leaf = app.world.get::<Transform>(h.leaf).unwrap().rotation;
        assert!(shut_leaf.angle_between(open_leaf) > 1.5, "swung about 95°");
        assert_eq!(
            app.world
                .get::<engine::world::Interactable>(door)
                .unwrap()
                .verb,
            "Shut"
        );
    }

    #[test]
    fn the_props_the_quests_script_are_there_by_name() {
        let mut app = app();
        for name in [COAL_STORE_DOOR, BACK_DOOR, TRAP_DOOR, CHEESE_BARREL] {
            let e = named(&mut app.world, name).expect(name);
            assert!(
                app.world.get::<engine::world::Interactable>(e).is_some(),
                "{name} can be used"
            );
        }
        // The trap door lies shut in the kitchen floor, and you can stand on it.
        let trap = named(&mut app.world, TRAP_DOOR).unwrap();
        let p = app.world.get::<Portal>(trap).unwrap().clone();
        assert_eq!(
            (p.open, p.front.as_str(), p.back.as_str()),
            (0.0, KITCHEN, CELLAR)
        );
        let h = *app.world.get::<crate::doors::Hinged>(trap).unwrap();
        assert!(app.world.get::<Collider>(h.blocker).is_some(), "a floor");
        let floor = Site::VALLEY.at(TAVERN).y + HALL_Y;
        let shut = app.world.get::<Transform>(h.leaf).unwrap().translation;
        assert!((shut.y - floor).abs() < 0.06, "flush: {shut:?}");
        let someone = app.world.spawn(Transform::default()).id();
        app.world.write_message(Interact {
            actor: someone,
            target: trap,
            from: DVec3::ZERO,
        });
        app.update_n(90);
        let open = app.world.get::<Transform>(h.leaf).unwrap().translation;
        assert!(open.y > floor + 0.5, "lifted: {open:?}");
        let east = Site::VALLEY.at(TAVERN).x + IX;
        assert!(
            (open.x - east).abs() < 0.12,
            "against the east wall: {open:?}"
        );
        assert!(
            app.world.get::<Collider>(h.blocker).is_none(),
            "the way down"
        );
    }

    #[test]
    fn the_story_opens_and_locks_doors_by_name() {
        let mut app = app();
        let call = |app: &mut App, args| {
            engine::core::registry::call_api(&mut app.world, "game.door", args).unwrap()
        };
        let r = call(
            &mut app,
            serde_json::json!({"name": "coal store back door", "locked": true}),
        );
        assert_eq!(r, serde_json::json!({"open": false, "locked": true}));
        let door = named(&mut app.world, BACK_DOOR).unwrap();
        let someone = app.world.spawn(Transform::default()).id();
        app.world.write_message(Interact {
            actor: someone,
            target: door,
            from: DVec3::ZERO,
        });
        app.update_n(5);
        assert_eq!(app.world.get::<Portal>(door).unwrap().open, 0.0, "locked");
        assert!(
            !app.world
                .get::<engine::world::Interactable>(door)
                .unwrap()
                .enabled
        );
        let r = call(
            &mut app,
            serde_json::json!({"name": BACK_DOOR, "open": true}),
        );
        assert_eq!(r["open"], true, "the story can still open it");
        assert!(
            engine::core::registry::call_api(
                &mut app.world,
                "game.door",
                serde_json::json!({"name": "no such door"})
            )
            .is_err()
        );
    }

    /// The common room's back window opens by name like a door, outward, and once open the
    /// board that stands in it while shut is gone, so it can be climbed through; under it the
    /// lean-to's roof is a step down from the sill, the water butt below its edge.
    #[test]
    fn the_back_window_opens_onto_the_lean_to() {
        let mut app = app();
        let window = named(&mut app.world, BACK_WINDOW).unwrap();
        let p = app.world.get::<Portal>(window).unwrap();
        assert_eq!(
            p.kind,
            PortalKind::Window,
            "a window, not a doorway for people's paths"
        );
        assert_eq!((p.front.as_str(), p.back.as_str()), ("", COMMON));
        let board = app
            .world
            .get::<crate::doors::Hinged>(window)
            .unwrap()
            .blocker;
        assert!(
            app.world.get::<Collider>(board).is_some(),
            "shut: in the way"
        );
        let r = engine::core::registry::call_api(
            &mut app.world,
            "game.door",
            serde_json::json!({"name": "tavern back window", "open": true}),
        )
        .unwrap();
        assert_eq!(r["open"], true);
        app.update_n(90);
        assert!(app.world.get::<Collider>(board).is_none(), "open: clear");
        // The roof's top at the wall just under the sill, outside.
        let site = Site::VALLEY;
        let sill = site.at(TAVERN).y + HALL_Y + BACK_WINDOW_SILL;
        let roof = named(&mut app.world, "tavern lean-to roof").unwrap();
        let t = *app.world.get::<Transform>(roof).unwrap();
        assert!(app.world.get::<Collider>(roof).is_some(), "stood on");
        let wall_end = t.translation + (t.rotation * Vec3::new(0.0, 0.05, -0.95)).as_dvec3();
        assert!(
            (sill - 0.3..sill).contains(&wall_end.y),
            "roof {:.2} under the sill {sill:.2}",
            wall_end.y
        );
        assert!(named(&mut app.world, "tavern water butt").is_some());
    }

    #[test]
    fn the_story_brings_people_in_by_name_and_kills_them() {
        use engine::world::Died;
        use engine::world::animation::{AnimationParams, Ragdoll};
        use engine_npc::days::Resident;
        use engine_script::quest_world::Talk;
        let mut app = app();
        let door = Site::VALLEY.at(TAVERN + DVec3::new(-3.5, HALL_Y, -HZ - 1.0));
        let call = |app: &mut App, api: &str, args: serde_json::Value| {
            engine::core::registry::call_api(&mut app.world, api, args).unwrap()
        };
        let one = call(
            &mut app,
            "rpg.spawn_person",
            serde_json::json!({"person": "seal_warden", "name": "Grey coat 1", "at": door.to_array()}),
        );
        let two = call(
            &mut app,
            "rpg.spawn_person",
            serde_json::json!({"person": "seal_warden", "name": "Grey coat 2", "at": door.to_array()}),
        );
        let again = call(
            &mut app,
            "rpg.spawn_person",
            serde_json::json!({"person": "seal_warden", "name": "Grey coat 1"}),
        );
        assert_ne!(one["entity"], two["entity"], "two bodies of one record");
        assert_eq!(one["entity"], again["entity"], "asked twice, one body");
        assert_eq!(two["save_id"], "npc.seal_warden:Grey coat 2");
        let warden = Entity::from_bits(two["entity"].as_u64().unwrap());
        assert_eq!(
            app.world.get::<Name>(warden).unwrap().as_str(),
            "Grey coat 2"
        );
        assert_eq!(app.world.get::<Talk>(warden).unwrap().tags, vec!["warden"]);
        let kit = call(
            &mut app,
            "rpg.spawn_person",
            serde_json::json!({"person": "kit_fenn", "name": "Kit Fenn", "at": door.to_array()}),
        );
        assert_eq!(
            kit["save_id"], "npc.kit_fenn",
            "under his own name, his own id"
        );
        let kit = Entity::from_bits(kit["entity"].as_u64().unwrap());
        assert_eq!(
            app.world.get::<AnimationParams>(kit).unwrap().get("clutch"),
            1.0,
            "he comes in holding the bolt in his side"
        );
        let r = call(
            &mut app,
            "rpg.kill",
            serde_json::json!({"who": "Kit Fenn", "cause": "bolt"}),
        );
        assert_eq!(r["already"], false);
        let died = app.world.resource::<Messages<Died>>();
        assert!(
            died.get_cursor().read(died).any(|d| d.entity == kit),
            "the quests hear of it"
        );
        app.update_n(2);
        let dying = |app: &App| {
            app.world
                .get::<AnimationParams>(kit)
                .map_or(0.0, |p| p.get("dying"))
        };
        assert_eq!(
            dying(&app),
            1.0,
            "a bolt: he sits down and breathes his last"
        );
        assert!(app.world.get::<Ragdoll>(kit).is_none(), "not limp");
        assert!(app.world.get::<Talk>(kit).is_none(), "says nothing");
        assert_eq!(
            app.world.get::<crate::people::Fallen>(kit).unwrap().cause,
            "bolt"
        );
        // What a load does: his record stands him up with a day again; he stays down.
        let def = crate::people::records(&mut app.world).0["innkeeper"].clone();
        if let Some(day) = def.day {
            app.world
                .entity_mut(kit)
                .insert(Resident::new("npc.kit_fenn", day));
        }
        app.world.entity_mut(kit).insert(AnimationParams::default());
        app.update_n(2);
        assert!(app.world.get::<Resident>(kit).is_none());
        assert_eq!(dying(&app), 1.0, "still dead");
        // A death by the sword leaves the body limp.
        call(
            &mut app,
            "rpg.kill",
            serde_json::json!({"who": "Grey coat 2", "cause": "sword"}),
        );
        app.update_n(2);
        assert_eq!(
            app.world.get::<Ragdoll>(warden).unwrap().weight,
            1.0,
            "limp"
        );
        let r = call(
            &mut app,
            "rpg.kill",
            serde_json::json!({"who": "npc.kit_fenn"}),
        );
        assert_eq!(r["already"], true, "once");
    }

    #[test]
    fn the_innkeepers_are_at_work_inside() {
        let mut app = app();
        let site = Site::VALLEY;
        for id in ["innkeeper", "cook"] {
            let e = crate::people::body(&mut app.world, id).expect(id);
            let p = app.world.get::<Transform>(e).unwrap().translation;
            assert!(in_tavern(site.local(p)), "{id} at {p:?}");
        }
        assert!(
            crate::people::body(&mut app.world, "kit_fenn").is_none(),
            "not yet"
        );
        let r = engine::core::registry::call_api(
            &mut app.world,
            "game.people",
            serde_json::json!({"spawn": "kit_fenn"}),
        )
        .unwrap();
        let kit = Entity::from_bits(r["id"].as_u64().unwrap());
        let bag = app.world.get::<engine_rpg::Belongings>(kit).unwrap();
        assert!(bag.count("kits_case") == 1, "he carries the case");
    }
}
