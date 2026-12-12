//! A timber tavern on fire, room by room, rendered into PNGs without a window: the common room
//! catches at the bar, its smoke climbs the stairwell and fills the rooms upstairs first, the
//! glass breaks, flames come out of the windows, the ceiling joists give way, flour flashes
//! in the kitchen, and the cellar under its trap door stays clear.
//!
//! ```text
//! cargo run -p showcase --example house_fire --release -- [out_dir] [stages] [views] [size]
//! ```
//!
//! `stages` is a comma-separated list of seconds after the fire starts to take pictures at
//! (default 40,90,150,240); `views` a comma-separated subset of: street, common, upstairs,
//! cellar, back, ruin, rollover (default all); `size` the pictures' size, WxH (default 1280x720).
//! `FIRE_FILM=150:90` films 90 frames (3 s at 30 a second) at 150 s from the first view asked
//! for (the street if all), as
//! `film0000.png` on, in place of the stills. `FIRE_PACE=2` runs the building's fire twice as
//! fast as a real one (the story's pace; default 2). What happens is printed with its time.

use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_fire::rooms::{FireRoom, Flour, Lining, RoomFires, RoomLining, Timber};
use engine_fire::{BurnTime, Burning, Charring, FirePlugin, FlameShape};
use engine_render::prelude::*;
use engine_render::{RenderDisabled, capture_now};
use engine_smoke::SmokePlugin;
use engine_world::{Combustible, Portal, PortalKind, Room, RoomBox, WorldPlugin};

/// Seconds between status lines.
const STATUS_EVERY: f32 = 5.0;

const COMMON: &str = "tavern.common";
const KITCHEN: &str = "tavern.kitchen";
const UPSTAIRS: &str = "tavern.upstairs";
const CELLAR: &str = "tavern.cellar";

/// (key, eye, target).
const VIEWS: &[(&str, [f64; 3], [f64; 3])] = &[
    ("street", [-9.0, 2.0, -15.0], [0.5, 3.2, 0.0]),
    ("common", [1.4, 1.5, -2.5], [-5.0, 1.9, 2.2]),
    ("upstairs", [5.3, 4.5, -2.4], [-4.0, 4.4, 2.0]),
    ("cellar", [5.4, -1.2, -2.4], [3.4, -1.4, 2.4]),
    ("back", [8.0, 3.0, 12.0], [0.0, 3.5, 0.0]),
    ("ruin", [-10.5, 2.6, 6.5], [-1.5, 0.8, 0.0]),
    // Low in the common room looking up at its ceiling (flames rolling under it).
    ("rollover", [1.2, 0.9, -2.5], [-4.5, 2.7, 1.5]),
];

/// A glass pane or a shutter in a portal: gone once the fire has opened it.
#[derive(Component)]
struct Covers(Entity);

fn timber() -> StandardMaterial {
    StandardMaterial::hex(0x6b4a2e).with_roughness(0.85)
}

fn dark_timber() -> StandardMaterial {
    StandardMaterial::hex(0x3e2a1a).with_roughness(0.8)
}

fn plaster() -> StandardMaterial {
    StandardMaterial::hex(0xc9bca3).with_roughness(0.9)
}

fn stone() -> StandardMaterial {
    StandardMaterial::hex(0x6e6a62).with_roughness(0.95)
}

/// A box from its min and max corners.
fn block(world: &mut World, lo: [f64; 3], hi: [f64; 3], mat: StandardMaterial) -> Entity {
    let c = [
        (lo[0] + hi[0]) * 0.5,
        (lo[1] + hi[1]) * 0.5,
        (lo[2] + hi[2]) * 0.5,
    ];
    let size = [
        (hi[0] - lo[0]) as f32,
        (hi[1] - lo[1]) as f32,
        (hi[2] - lo[2]) as f32,
    ];
    world
        .spawn((
            Transform::from_xyz(c[0], c[1], c[2]),
            MeshRenderer::new(Shape::Cuboid { size }, mat),
        ))
        .id()
}

/// A box that lines `room`: it chars and glows as the room's walls burn.
fn lining(world: &mut World, lo: [f64; 3], hi: [f64; 3], mat: StandardMaterial, room: &str) {
    let e = block(world, lo, hi, mat);
    world.entity_mut(e).insert((
        RoomLining { room: room.into() },
        Charring {
            shrink: 0.0,
            char_secs: 60.0,
            ..Default::default()
        },
        Burning::default(),
    ));
}

/// A wall in the plane `axis` = `at` (0: x, 2: z), from `from` to `to` along the other
/// horizontal axis and `y0` to `y1` up, with rectangular holes (along_lo, along_hi, y_lo,
/// y_hi), as boxes around the holes.
#[allow(clippy::too_many_arguments)]
fn wall(
    world: &mut World,
    axis: usize,
    at: f64,
    from: f64,
    to: f64,
    (y0, y1): (f64, f64),
    holes: &[[f64; 4]],
    mat: StandardMaterial,
    room: &str,
) {
    let t = 0.1;
    let mut piece = |a0: f64, a1: f64, b0: f64, b1: f64| {
        if a1 - a0 < 1e-3 || b1 - b0 < 1e-3 {
            return;
        }
        let (lo, hi) = if axis == 0 {
            ([at - t, b0, a0], [at + t, b1, a1])
        } else {
            ([a0, b0, at - t], [a1, b1, at + t])
        };
        lining(world, lo, hi, mat, room);
    };
    let mut holes: Vec<[f64; 4]> = holes.to_vec();
    holes.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut x = from;
    for h in &holes {
        piece(x, h[0], y0, y1);
        piece(h[0], h[1], y0, h[2]);
        piece(h[0], h[1], h[3], y1);
        x = h[1];
    }
    piece(x, to, y0, y1);
}

/// A portal and, unless it stands open, the glass or shutter in it.
#[allow(clippy::too_many_arguments)]
fn portal(
    world: &mut World,
    center: [f64; 3],
    rotation: Quat,
    half: [f32; 2],
    kind: PortalKind,
    (open, glass): (f32, f32),
    (front, back): (&str, &str),
) {
    let p = world
        .spawn((
            Name::new(format!("{front}|{back} {kind:?}")),
            Transform::from_xyz(center[0], center[1], center[2]).with_rotation(rotation),
            Portal {
                kind,
                half_size: Vec2::new(half[0], half[1]),
                open,
                glass,
                front: front.into(),
                back: back.into(),
            },
        ))
        .id();
    if open < 0.5 && kind == PortalKind::Window {
        let mat = if glass > 0.0 {
            StandardMaterial::hex(0x20303a)
                .with_roughness(0.05)
                .with_metallic(0.6)
        } else {
            dark_timber()
        };
        world.spawn((
            Transform::from_xyz(center[0], center[1], center[2]).with_rotation(rotation),
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [half[0] * 2.0, half[1] * 2.0, 0.04],
                },
                mat,
            ),
            Covers(p),
        ));
    }
}

fn room(world: &mut World, name: &str, lo: [f64; 3], hi: [f64; 3], fire: FireRoom) {
    let c = DVec3::new(
        (lo[0] + hi[0]) * 0.5,
        (lo[1] + hi[1]) * 0.5,
        (lo[2] + hi[2]) * 0.5,
    );
    let half = Vec3::new(
        ((hi[0] - lo[0]) * 0.5) as f32,
        ((hi[1] - lo[1]) * 0.5) as f32,
        ((hi[2] - lo[2]) * 0.5) as f32,
    );
    world.spawn((
        Name::new(name.to_string()),
        Transform::from_translation(c),
        Room {
            name: name.into(),
            boxes: vec![RoomBox {
                center: Vec3::ZERO,
                half_extents: half,
            }],
            indoor: true,
            reverb_s: 0.6,
            exposure_ev: -1.0,
            priority: 0,
        },
        fire,
    ));
}

/// Furniture that burns: a box of wood, `kg` of it.
fn furniture(
    world: &mut World,
    lo: [f64; 3],
    hi: [f64; 3],
    kg: f32,
    mat: StandardMaterial,
) -> Entity {
    let e = block(world, lo, hi, mat);
    let r = (((hi[0] - lo[0]).max(hi[2] - lo[2])) * 0.5) as f32;
    let (x, y, z) = (hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]);
    let faces = (2.0 * (x * y + y * z + x * z)) as f32;
    world.entity_mut(e).insert((
        Combustible {
            fuel_kg: kg,
            moisture: 0.08,
            ignition_c: 300.0,
            ..Default::default()
        },
        BurnTime::wood(kg, faces),
        FlameShape {
            radius: r.max(0.3),
            height: (1.2 + kg / 40.0).min(2.6),
            offset: [0.0, (lo[1] - hi[1]) as f32 * 0.5, 0.0],
        },
        Charring {
            shrink: 0.15,
            char_secs: 40.0,
            ..Default::default()
        },
    ));
    e
}

fn spawn_tavern(world: &mut World, pace: f32) {
    let timber_room = FireRoom {
        lining: Lining::Timber,
        lining_kg_m2: 10.0,
        pace,
    };
    room(
        world,
        COMMON,
        [-6.0, 0.0, -3.0],
        [1.9, 2.8, 3.0],
        timber_room,
    );
    room(
        world,
        KITCHEN,
        [2.1, 0.0, -3.0],
        [6.0, 2.8, 3.0],
        timber_room,
    );
    room(
        world,
        UPSTAIRS,
        [-6.0, 3.0, -3.0],
        [6.0, 5.4, 3.0],
        timber_room,
    );
    room(
        world,
        CELLAR,
        [2.4, -2.6, -2.8],
        [5.8, -0.2, 2.8],
        FireRoom {
            lining: Lining::Stone,
            lining_kg_m2: 0.0,
            pace,
        },
    );

    // Outer walls: plank walls downstairs, plaster upstairs, over a stone footing; holes for
    // the doors and windows. Each lines the room behind it.
    let door = [-4.05, -2.95, 0.0, 2.1];
    let common_window = [-0.5, 0.5, 0.9, 2.0];
    let kitchen_window = [3.5, 4.5, 0.9, 2.0];
    wall(
        world,
        2,
        -3.1,
        -6.2,
        2.0,
        (0.0, 2.9),
        &[door, common_window],
        timber(),
        COMMON,
    );
    wall(
        world,
        2,
        -3.1,
        2.0,
        6.2,
        (0.0, 2.9),
        &[kitchen_window],
        timber(),
        KITCHEN,
    );
    let upper = [[-3.5, -2.5, 3.9, 5.0], [2.5, 3.5, 3.9, 5.0]];
    wall(
        world,
        2,
        -3.1,
        -6.2,
        6.2,
        (2.9, 5.6),
        &upper,
        plaster(),
        UPSTAIRS,
    );
    wall(
        world,
        2,
        3.1,
        -6.2,
        2.0,
        (0.0, 2.9),
        &[[-4.5, -3.5, 0.9, 2.0]],
        timber(),
        COMMON,
    );
    wall(world, 2, 3.1, 2.0, 6.2, (0.0, 2.9), &[], timber(), KITCHEN);
    wall(
        world,
        2,
        3.1,
        -6.2,
        6.2,
        (2.9, 5.6),
        &[[-0.5, 0.5, 3.9, 5.0]],
        plaster(),
        UPSTAIRS,
    );
    wall(world, 0, -6.1, -3.0, 3.0, (0.0, 2.9), &[], timber(), COMMON);
    wall(world, 0, 6.1, -3.0, 3.0, (0.0, 2.9), &[], timber(), KITCHEN);
    for x in [-6.1, 6.1] {
        wall(world, 0, x, -3.0, 3.0, (2.9, 5.6), &[], plaster(), UPSTAIRS);
        // The gable over it.
        for k in 0..6 {
            let half = 3.3 * (1.0 - (k as f64 + 0.5) / 6.0);
            let y = 5.6 + k as f64 * 0.38;
            lining(
                world,
                [x - 0.1, y, -half],
                [x + 0.1, y + 0.38, half],
                plaster(),
                UPSTAIRS,
            );
        }
    }
    // The frame: corner posts and a beam between the floors.
    for (x, z) in [(-6.2, -3.2), (6.2, -3.2), (-6.2, 3.2), (6.2, 3.2)] {
        block(
            world,
            [x - 0.14, 0.0, z - 0.14],
            [x + 0.14, 5.6, z + 0.14],
            dark_timber(),
        );
    }
    for z in [-3.22, 3.22] {
        block(
            world,
            [-6.3, 2.82, z - 0.06],
            [6.3, 3.0, z + 0.06],
            dark_timber(),
        );
    }
    // Between the common room and the kitchen, with its door.
    wall(
        world,
        0,
        2.0,
        -3.0,
        3.0,
        (0.0, 2.8),
        &[[-2.0, -1.0, 0.0, 2.1]],
        plaster(),
        KITCHEN,
    );
    // The kitchen's chimney, a stone stack against the gable: what stands when the rest is gone.
    block(world, [6.25, -0.3, -0.65], [7.05, 8.4, 0.65], stone());
    block(world, [6.18, 8.4, -0.72], [7.12, 8.55, 0.72], stone());
    // The footing and the cellar's walls.
    block(world, [-6.3, -0.3, -3.3], [6.3, 0.0, -3.0], stone());
    block(world, [-6.3, -0.3, 3.0], [6.3, 0.0, 3.3], stone());
    block(world, [2.2, -2.8, -3.0], [6.0, -2.6, 3.0], stone());
    block(world, [2.2, -2.8, -3.0], [2.4, -0.2, 3.0], stone());
    block(world, [5.8, -2.8, -3.0], [6.0, -0.2, 3.0], stone());
    block(world, [2.2, -2.8, -3.0], [6.0, -0.2, -2.8], stone());
    block(world, [2.2, -2.8, 2.8], [6.0, -0.2, 3.0], stone());

    // Floors: planks on the ground, the kitchen's over the cellar with its trap door; the
    // floor upstairs with the stairwell.
    lining(world, [-6.0, -0.2, -3.0], [1.9, 0.0, 3.0], timber(), COMMON);
    lining(world, [1.9, -0.2, -3.0], [2.1, 0.0, 3.0], timber(), KITCHEN);
    lining(world, [2.1, -0.2, -3.0], [6.0, 0.0, 1.1], timber(), KITCHEN);
    lining(world, [2.1, -0.2, 1.9], [6.0, 0.0, 3.0], timber(), KITCHEN);
    lining(world, [2.1, -0.2, 1.1], [4.1, 0.0, 1.9], timber(), KITCHEN);
    lining(world, [4.9, -0.2, 1.1], [6.0, 0.0, 1.9], timber(), KITCHEN);
    lining(world, [-6.0, 2.8, -3.0], [6.0, 3.0, 1.0], timber(), COMMON);
    lining(world, [-4.4, 2.8, 1.0], [6.0, 3.0, 3.0], timber(), COMMON);
    lining(world, [-6.0, 2.8, 1.0], [-5.6, 3.0, 3.0], timber(), COMMON);
    // Ceiling upstairs and a gable roof of thatch-dark boards.
    lining(
        world,
        [-6.2, 5.4, -3.2],
        [6.2, 5.6, 3.2],
        timber(),
        UPSTAIRS,
    );
    for side in [-1.0f64, 1.0] {
        let pitch = 36f32.to_radians() * side as f32;
        world.spawn((
            Transform::from_xyz(0.0, 6.65, side * 1.75).with_rotation(Quat::from_rotation_x(pitch)),
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [13.0, 0.18, 4.4],
                },
                dark_timber(),
            ),
            RoomLining {
                room: UPSTAIRS.into(),
            },
            Charring {
                shrink: 0.0,
                char_secs: 60.0,
                ..Default::default()
            },
            Burning::default(),
        ));
    }

    // The stairs, up the back of the common room into the stairwell.
    for k in 0..12 {
        let y = (k + 1) as f64 * 2.9 / 12.0;
        let z = -1.4 + k as f64 * 0.37;
        furniture(
            world,
            [-5.6, y - 0.06, z],
            [-4.4, y, z + 0.37],
            4.0,
            timber(),
        );
    }
    // Ceiling joists over the common room, ends in the walls: they swing down about one end.
    // (No two quite alike: they give way one after another.)
    for (k, x) in [-5.0f64, -3.6, -2.2, -0.8, 0.6].into_iter().enumerate() {
        let holds = [0.55, 0.48, 0.6, 0.45, 0.52][k];
        let depth = [0.18, 0.2, 0.17, 0.19, 0.21][k];
        // (Its length along its own X, turned to run front to back.)
        world.spawn((
            Transform::from_xyz(x, 2.71, 0.0)
                .with_rotation(Quat::from_rotation_y(90f32.to_radians())),
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [6.0, 0.18, 0.12],
                },
                dark_timber(),
            ),
            Timber {
                length_m: 6.0,
                section_m: [[0.12, 0.13, 0.11, 0.12, 0.14][k], depth],
                holds,
                hinge: if x < -2.0 { 1.0 } else { -1.0 },
                ..Default::default()
            },
            Charring {
                shrink: 0.1,
                char_secs: 50.0,
                ..Default::default()
            },
            Burning::default(),
        ));
    }

    // Openings.
    let front = Quat::IDENTITY;
    let side = Quat::from_rotation_y(90f32.to_radians());
    let up = Quat::from_rotation_x(-90f32.to_radians());
    portal(
        world,
        [-3.5, 1.05, -3.1],
        front,
        [0.55, 1.05],
        PortalKind::Door,
        (1.0, 0.0),
        (COMMON, ""),
    );
    portal(
        world,
        [0.0, 1.45, -3.1],
        front,
        [0.5, 0.55],
        PortalKind::Window,
        (0.0, 0.8),
        (COMMON, ""),
    );
    portal(
        world,
        [4.0, 1.45, -3.1],
        front,
        [0.5, 0.55],
        PortalKind::Window,
        (0.0, 0.8),
        (KITCHEN, ""),
    );
    portal(
        world,
        [-4.0, 1.45, 3.1],
        front,
        [0.5, 0.55],
        PortalKind::Window,
        (0.0, 0.0),
        ("", COMMON),
    );
    portal(
        world,
        [2.0, 1.05, -1.5],
        side,
        [0.5, 1.05],
        PortalKind::Door,
        (1.0, 0.0),
        (KITCHEN, COMMON),
    );
    portal(
        world,
        [-3.0, 4.45, -3.1],
        front,
        [0.5, 0.55],
        PortalKind::Window,
        (0.0, 0.8),
        (UPSTAIRS, ""),
    );
    portal(
        world,
        [3.0, 4.45, -3.1],
        front,
        [0.5, 0.55],
        PortalKind::Window,
        (0.0, 0.8),
        (UPSTAIRS, ""),
    );
    portal(
        world,
        [0.0, 4.45, 3.1],
        front,
        [0.5, 0.55],
        PortalKind::Window,
        (1.0, 0.0),
        ("", UPSTAIRS),
    );
    portal(
        world,
        [-5.0, 2.9, 2.0],
        up,
        [0.6, 1.0],
        PortalKind::Opening,
        (1.0, 0.0),
        (UPSTAIRS, COMMON),
    );
    portal(
        world,
        [4.5, -0.1, 1.5],
        up,
        [0.4, 0.4],
        PortalKind::Door,
        (1.0, 0.0),
        (KITCHEN, CELLAR),
    );

    // The common room: the bar, tables and benches.
    furniture(
        world,
        [-1.2, 0.0, 1.8],
        [1.6, 1.1, 2.5],
        60.0,
        dark_timber(),
    );
    for (x, z) in [(-4.5, -1.5), (-1.8, -1.6), (-2.2, 0.6), (0.4, -0.2)] {
        furniture(
            world,
            [x - 0.6, 0.0, z - 0.45],
            [x + 0.6, 0.78, z + 0.45],
            22.0,
            timber(),
        );
        furniture(
            world,
            [x - 0.6, 0.0, z - 0.95],
            [x + 0.6, 0.45, z - 0.7],
            8.0,
            timber(),
        );
        furniture(
            world,
            [x - 0.6, 0.0, z + 0.7],
            [x + 0.6, 0.45, z + 0.95],
            8.0,
            timber(),
        );
    }
    // The kitchen: a table, firewood, and sacks of flour by the wall.
    furniture(world, [2.6, 0.0, -2.6], [3.8, 0.85, -1.6], 25.0, timber());
    furniture(
        world,
        [5.2, 0.0, -2.8],
        [5.9, 0.7, -1.6],
        40.0,
        dark_timber(),
    );
    for (k, z) in [-0.6f64, -0.05, 0.5].into_iter().enumerate() {
        let e = furniture(
            world,
            [5.35, 0.0, z - 0.25],
            [5.85, 0.8 - k as f64 * 0.1, z + 0.25],
            40.0,
            StandardMaterial::hex(0xd8cdb4).with_roughness(1.0),
        );
        world.entity_mut(e).insert(Flour {
            kg: 40.0,
            flashed: false,
        });
    }
    // Upstairs: straw beds and chests.
    for x in [-1.5f64, 1.5, 4.5] {
        furniture(
            world,
            [x - 0.5, 3.0, 1.0],
            [x + 0.5, 3.5, 2.9],
            18.0,
            StandardMaterial::hex(0xb89a5c),
        );
        furniture(
            world,
            [x - 0.4, 3.0, -2.9],
            [x + 0.4, 3.5, -2.4],
            15.0,
            dark_timber(),
        );
    }
    // The cellar: barrels on the stone floor.
    for z in [-2.0f64, -1.2, -0.4] {
        block(
            world,
            [5.0, -2.6, z - 0.35],
            [5.6, -1.7, z + 0.35],
            dark_timber(),
        );
    }
    // A lamp in the cellar, for seeing how clear it stays.
    world.spawn((
        Transform::from_xyz(4.0, -0.6, -2.4),
        PointLight {
            color: [1.0, 0.7, 0.4],
            intensity_lm: 300.0,
            range: 5.0,
            radius: 0.05,
        },
    ));
    // The street: a ground of packed earth.
    world.spawn((
        Transform::from_xyz(0.0, -0.01, 0.0),
        MeshRenderer::new(
            Shape::Plane {
                size: [400.0, 400.0],
                subdivisions: 1,
            },
            StandardMaterial::hex(0x3d352b).with_roughness(0.95),
        ),
    ));
}

/// Glass and shutters the fire opened: gone.
fn open_covers(mut commands: Commands, covers: Query<(Entity, &Covers)>, portals: Query<&Portal>) {
    for (e, c) in &covers {
        if portals.get(c.0).is_ok_and(|p| p.open >= 0.99) {
            commands.entity(e).despawn();
        }
    }
}

/// Print what happened since the last call.
fn report(world: &mut World, t: f32, seen: &mut Vec<String>) {
    let mut lines = Vec::new();
    if let Some(rooms) = world.get_resource::<RoomFires>() {
        for r in &rooms.rooms {
            let key = format!("flashover {}", r.name);
            if r.flashed_over && !seen.contains(&key) {
                lines.push(key);
            }
            let key = format!("lining burns {}", r.name);
            if r.lining_burning > 0.05 && !seen.contains(&key) {
                lines.push(key);
            }
        }
        for (k, p) in rooms.portal_of.iter().enumerate() {
            let key = format!("opened {k}");
            if rooms.opened.contains_key(p) && !seen.contains(&key) {
                lines.push(key);
            }
        }
    }
    let mut q = world.query::<(&Timber, &GlobalTransform)>();
    for (timber, gt) in q.iter(world) {
        let key = format!("joist falls at x {:.1}", gt.translation().x);
        if timber.fallen && !seen.contains(&key) {
            lines.push(key);
        }
    }
    let mut q = world.query::<&Flour>();
    let flashed = q.iter(world).filter(|f| f.flashed).count();
    let key = format!("flour flashed {flashed}");
    if flashed > 0 && !seen.contains(&key) {
        lines.push(key);
    }
    for l in lines {
        eprintln!("{t:>6.1} s  {l}");
        seen.push(l);
    }
}

fn status(world: &mut World, t: f32) {
    let mut q = world.query::<&Burning>();
    let (n, w) = q
        .iter(world)
        .filter(|b| b.hrr_w > 0.0)
        .fold((0, 0.0f32), |(n, w), b| (n + 1, w + b.hrr_w));
    let Some(rooms) = world.get_resource::<RoomFires>() else {
        return;
    };
    let mut s = format!("{t:>6.1} s  {n} things burning, {:.0} kW ", w / 1000.0);
    for r in &rooms.rooms {
        s += &format!(
            " | {} {:.0} °C {:.1} m {:.0} kW",
            r.name.trim_start_matches("tavern."),
            r.layer_c(15.0),
            r.layer_depth(),
            r.hrr_w / 1000.0
        );
    }
    s += &format!(" | {} window flames", rooms.flames.len());
    eprintln!("{s}");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = args
        .get(1)
        .cloned()
        .unwrap_or_else(|| "screenshots/house_fire".into());
    let stages: Vec<f32> = args
        .get(2)
        .filter(|s| !s.is_empty() && *s != "default")
        .map(|s| s.split(',').filter_map(|n| n.parse().ok()).collect())
        .unwrap_or_else(|| vec![40.0, 90.0, 150.0, 240.0]);
    let only: Option<Vec<String>> = args
        .get(3)
        .filter(|s| !s.is_empty() && *s != "all")
        .map(|s| s.split(',').map(str::to_string).collect());
    let size: Vec<u32> = args
        .get(4)
        .map(|s| s.split('x').filter_map(|n| n.parse().ok()).collect())
        .filter(|s: &Vec<u32>| s.len() == 2)
        .unwrap_or_else(|| vec![1280, 720]);
    let pace: f32 = std::env::var("FIRE_PACE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(2.0);
    let film: Option<(f32, usize)> = std::env::var("FIRE_FILM").ok().and_then(|s| {
        let (a, b) = s.split_once(':')?;
        Some((a.parse().ok()?, b.parse().ok()?))
    });
    std::fs::create_dir_all(&out).expect("output directory");
    let wanted = |key: &str| only.as_ref().is_none_or(|o| o.iter().any(|k| k == key));

    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    {
        let mut w = app.world.resource_mut::<Window>();
        w.width = size[0];
        w.height = size[1];
    }
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 30.0,
        });
    app.add_plugins((RenderPlugin, WorldPlugin, FirePlugin, SmokePlugin));
    app.add_systems(Update, open_covers);
    {
        let mut weather = app.world.resource_mut::<engine_world::WeatherState>();
        weather.temperature_c = 12.0;
        // A light breeze from the street, so the smoke leans back over the roof.
        weather.wind = Vec3::new(0.8, 0.0, 2.0);
    }
    spawn_tavern(&mut app.world, pace);
    // Late dusk under a bright moon: enough light to see the smoke against the sky.
    let to_moon = Vec3::new(0.4, 0.5, -0.6).normalize();
    app.world.spawn((
        DirectionalLight {
            color: [0.7, 0.8, 1.0],
            illuminance: 1.5,
            ..Default::default()
        },
        Transform::default().looking_at(-to_moon.as_dvec3(), Vec3::Y),
    ));
    let camera = app
        .world
        .spawn((Camera::default(), Transform::from_xyz(0.0, 2.0, -12.0)))
        .id();
    app.update_n(2);
    // A lamp knocked over behind the bar.
    let _ = engine_core::registry::call_api(
        &mut app.world,
        "fire.ignite",
        serde_json::json!({"at": [0.2, 1.1, 2.15], "radius": 0.8, "temperature_c": 900.0}),
    );

    // Simulate without drawing between the pictures (far faster on a software GPU).
    let render = app
        .world
        .resource_mut::<Schedules>()
        .remove(Render)
        .expect("render schedule");
    app.world
        .resource_mut::<Schedules>()
        .insert(Schedule::new(Render));
    let mut render = Some(render);
    let mut t = 0.0f32;
    let mut seen = Vec::new();
    let run_to = |app: &mut App, until: f32, t: &mut f32, seen: &mut Vec<String>| {
        let started = std::time::Instant::now();
        let mut next_status = (*t / STATUS_EVERY).floor() * STATUS_EVERY + STATUS_EVERY;
        while *t + 1e-3 < until {
            app.update();
            *t += 1.0 / 30.0;
            report(&mut app.world, *t, seen);
            if *t >= next_status {
                status(&mut app.world, *t);
                next_status += STATUS_EVERY;
            }
        }
        eprintln!(
            "simulated to {until} s in {:.0} s",
            started.elapsed().as_secs_f32()
        );
    };
    let shoot = |app: &mut App,
                 render: &mut Option<Schedule>,
                 key: String,
                 eye: [f64; 3],
                 target: [f64; 3],
                 settle: usize| {
        if let Some(r) = render.take() {
            app.world.resource_mut::<Schedules>().insert(r);
        }
        *app.world.get_mut::<Transform>(camera).expect("camera") =
            Transform::from_translation(DVec3::from_array(eye))
                .looking_at(DVec3::from_array(target), Vec3::Y);
        let started = std::time::Instant::now();
        app.update_n(settle);
        if let Some(d) = app.world.get_resource::<RenderDisabled>() {
            eprintln!("no GPU: {}", d.0);
            std::process::exit(1);
        }
        let path = format!("{out}/{key}.png");
        match capture_now(&mut app.world, &path) {
            Ok(_) => eprintln!("{path} ({:.1} s)", started.elapsed().as_secs_f32()),
            Err(e) => eprintln!("{path}: {e}"),
        }
        // Back to simulating only.
        let r = app
            .world
            .resource_mut::<Schedules>()
            .remove(Render)
            .expect("render schedule");
        app.world
            .resource_mut::<Schedules>()
            .insert(Schedule::new(Render));
        *render = Some(r);
    };
    if let Some((at, frames)) = film {
        run_to(&mut app, at, &mut t, &mut seen);
        let (_, eye, target) = *VIEWS.iter().find(|v| wanted(v.0)).unwrap_or(&VIEWS[0]);
        if let Some(r) = render.take() {
            app.world.resource_mut::<Schedules>().insert(r);
        }
        *app.world.get_mut::<Transform>(camera).expect("camera") =
            Transform::from_translation(DVec3::from_array(eye))
                .looking_at(DVec3::from_array(target), Vec3::Y);
        app.update_n(20);
        for i in 0..frames {
            app.update();
            t += 1.0 / 30.0;
            report(&mut app.world, t, &mut seen);
            let path = format!("{out}/film{i:04}.png");
            if let Err(e) = capture_now(&mut app.world, &path) {
                eprintln!("{path}: {e}");
            }
        }
        eprintln!("filmed {frames} frames to {:.1} s", t);
        return;
    }
    for at in stages {
        run_to(&mut app, at, &mut t, &mut seen);
        status(&mut app.world, t);
        for (key, eye, target) in VIEWS {
            if wanted(key) {
                shoot(
                    &mut app,
                    &mut render,
                    format!("{:03}s_{key}", at as u32),
                    *eye,
                    *target,
                    12,
                );
            }
        }
    }
}
