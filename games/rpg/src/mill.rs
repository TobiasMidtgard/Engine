//! The Burnt Mill: a watermill on the stream above the falls, burnt out years ago and now Old
//! Sorrel's camp. A stone undercroft (the "cellar", where she sleeps behind a barricade of flour
//! sacks with her strongbox), the grinding floor over it under a half-fallen roof (the
//! millstones, the hopper), the wheelhouse on the stream side with the pit wheel and a loose
//! beam, and the undershot wheel still turning in the race. The yard on the land side holds the
//! gang's tents, their fire and the old horse trough.
//!
//! Using the "Wheel beam" jams the wheel: it stops, and stays stopped in saves (the quest's
//! flooded cellar is a stand-in line until the water can rise).
//!
//! STAND-IN SITE: the real Burnt Mill is in the Bell foothills on the continent; until the road
//! is walked it stands by the Valley's stream above the falls, in the southern woods. The
//! ground there is not flat: the mill is built level on stone footings and seated on the
//! ground the first frame the Valley's ground can be asked ([`seat`]). The outdoor places the
//! quests name are also entities of that name (`burnt_mill`, `mill.yard`, `mill.trough`), and
//! the rooms are rooms, so their spawns land where the mill really stands.

use engine::prelude::*;
use engine::render::MaterialPreset;
use engine::world::interact::{Interact, Interactable};
use engine::world::{Saved, SpotKind, UseSpot};
use engine_fire::rooms::{FireRoom, Flour, Lining};
use serde::{Deserialize, Serialize};
use showcase::furniture::Kind;

use crate::builder::{Builder, FurnitureLook, flags, stone, timber};
use crate::lamps::{CELLAR_LANTERN_LM, LitHours, candle, lantern};
use crate::stage::{Site, mat, prop, stage_id};

/// The mill's middle on the ground, in the farm's frame (world 226.2, -, -288.1: below the
/// falls, between the plunge pool and the lake, where the Bell Road ends; its height comes
/// from the ground). Its +X faces the stream, its wheel in the stream's fall to the lake.
pub const MILL: DVec3 = DVec3::new(101.2, 0.0, -253.1);
/// The frame's turn about Y, degrees: its +Z runs with the stream (downstream, to the lake).
pub const MILL_YAW: f32 = -7.7;
/// Its half size (x, z) with the yard, for the grass and trees.
pub const MILL_HALF: [f64; 2] = [17.0, 11.0];
pub const MILL_NAME: &str = "burnt_mill";
pub const CELLAR: &str = "mill.cellar";
pub const FLOOR: &str = "mill.floor";
pub const WHEELHOUSE: &str = "mill.wheelhouse";
pub const WHEEL_BEAM: &str = "Wheel beam";

/// The stone storey: outer half sizes, heights.
const MX: f64 = 4.5;
const MZ: f64 = 3.5;
/// The cellar room reaches the floor above, so no band between them reads as open sky.
const CELLAR_TOP: f64 = FLOOR_Y;
const FLOOR_Y: f64 = 2.85;
const FLOOR_TOP: f64 = 5.6;
/// Footings go this far below the frame's ground, so the mill stands on a slope.
const FOOTING: f64 = 3.0;
/// The wheel: its axle's x, height and radius.
const WHEEL_X: f64 = 7.0;
const WHEEL_Y: f64 = 1.0;
const WHEEL_R: f32 = 2.4;
const WHEEL_RPM: f32 = 5.0;

fn char_wood() -> StandardMaterial {
    mat(MaterialPreset::WoodPlanks, [0.12, 0.1, 0.09]).with_roughness(0.95)
}

fn sacking() -> StandardMaterial {
    mat(MaterialPreset::Plaster, [0.74, 0.66, 0.52])
}

/// Everything the mill built: moved together when it is seated on the ground.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MillPart;

/// The mill has been seated on the ground (at this height, m).
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct MillSeat(pub f64);

/// The turning wheel: the audio module's `Waterwheel` reads its turn from the rotation.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Wheel {
    pub rpm: f32,
    /// The rotation it was built with (the axle along the frame's X).
    pub base: Quat,
    pub angle: f32,
}

/// The beam in the wheelhouse; `jammed` once it is in the spokes. Saved.
#[derive(Component, Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WheelBeam {
    pub jammed: bool,
}

/// The Burnt Mill in the world, level at the site's ground (seated later by [`seat`]).
pub fn build(world: &mut World) {
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let before: std::collections::HashSet<Entity> = world.query::<Entity>().iter(world).collect();
    let mut queue = bevy_ecs::world::CommandQueue::default();
    {
        let mut commands = Commands::new(&mut queue, world);
        let mut b = Builder::at(&mut commands, site.at(MILL));
        b.yaw = MILL_YAW;
        rooms(&mut b);
        storey(&mut b);
        grinding_floor(&mut b);
        wheelhouse(&mut b);
        wheel(&mut b);
        cellar(&mut b);
        camp(&mut b);
        // The outdoor places the quests name, as entities they find by name (the rooms they
        // find as rooms).
        for (name, at) in [
            (MILL_NAME, [-6.5, 0.0, 0.0]),
            ("mill.yard", [-10.0, 0.0, 0.0]),
            ("mill.trough", [-16.0, 0.0, 8.5]),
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
    // The stone and timber [`dress`] draws stand round these boxes: they keep their
    // colliders only.
    const DRESSED: [&str; 10] = [
        "mill flour sack",
        "mill barricade",
        "mill blanket",
        "mill footing",
        "mill wall",
        "mill gable",
        "mill stair",
        "mill stair landing",
        "mill wheelhouse wall",
        "mill trough",
    ];
    for e in built {
        let dressed = world
            .get::<Name>(e)
            .is_some_and(|n| DRESSED.contains(&n.as_str()) || n.as_str() == "mill rack");
        let mut em = world.entity_mut(e);
        em.insert(MillPart);
        if dressed {
            em.remove::<MeshRenderer>();
        }
    }
}

/// Seats the mill on the ground once: lifts it to the highest ground under its walls (the
/// footings reach down the slope), and its yard with it.
pub fn seat(world: &mut World) {
    if world.contains_resource::<MillSeat>() {
        return;
    }
    let site = world.get_resource::<Site>().copied().unwrap_or_default();
    let o = site.at(MILL);
    let turn = Quat::from_rotation_y(MILL_YAW.to_radians());
    let ground = world.get_resource::<engine::world::Ground>().cloned();
    let h = ground
        .and_then(|g| {
            [
                (-MX, -MZ),
                (MX, -MZ),
                (-MX, MZ),
                (MX, MZ),
                (0.0, 0.0),
                (-10.0, 0.0),
            ]
            .into_iter()
            .filter_map(|(x, z)| {
                let p = o + (turn * Vec3::new(x as f32, 0.0, z as f32)).as_dvec3();
                g.0.height(DVec3::new(p.x, 1000.0, p.z))
            })
            .reduce(f64::max)
        })
        .unwrap_or(o.y);
    let dy = h - o.y;
    if dy.abs() > 1e-6 {
        // Children move with their parents (the wheel's paddles with its hub).
        let mut q = world.query_filtered::<&mut Transform, (With<MillPart>, Without<ChildOf>)>();
        for mut t in q.iter_mut(world) {
            t.translation.y += dy;
        }
    }
    world.insert_resource(MillSeat(h));
    // The yard's ground under the frame's level floor, so the camp sits on it.
    let ground = world.get_resource::<engine::world::Ground>().cloned();
    let below = |x: f64, z: f64| -> f64 {
        let p = o + (turn * Vec3::new(x as f32, 0.0, z as f32)).as_dvec3();
        ground
            .as_ref()
            .and_then(|g| g.0.height(DVec3::new(p.x, 1000.0, p.z)))
            .map_or(0.0, |g| (g - h).min(0.0))
    };
    // The trough and the rack stand on it too, their colliders with them.
    let mut q = world.query::<(&Name, &mut Transform)>();
    for (name, mut t) in q.iter_mut(world) {
        if matches!(
            name.as_str(),
            "mill trough" | "mill trough water" | "mill rack"
        ) {
            let local = turn.inverse() * (t.translation - o).as_vec3();
            t.translation.y += below(f64::from(local.x), f64::from(local.z));
        }
    }
    for (name, look, parts) in dress(&|x, z| below(f64::from(x), f64::from(z)) as f32) {
        world.spawn((
            Name::new(name),
            Transform::from_translation(o + DVec3::Y * dy).with_rotation(turn),
            showcase::cottage::Cottage { parts, look },
            MillPart,
        ));
    }
}

/// One set of the mill's drawn pieces: its name, its look, one mesh per material.
type Dressing = (
    &'static str,
    showcase::cottage::CottageLook,
    Vec<(showcase::cottage::Part, Mesh)>,
);

/// The mill as it is drawn, in its own frame: coursed rubble burnt black over every opening,
/// the east gable broken off, the west pitch's tiles still on its rafters and a patch of the
/// east one, the rest bare charred rafters; the wheelhouse's planks half burnt through; the
/// outside stair's stone and treads; the gang's ridge tents, the trough, the rack. Each set is
/// one mesh per material, with the look it is drawn in.
fn dress(ground: &dyn Fn(f32, f32) -> f32) -> Vec<Dressing> {
    use engine::core::math::smoothstep;
    use showcase::cottage::CottageLook;
    use showcase::outbuilding::{self as ob, Kit, LeanRoof, RoofTop, RubbleWall};
    use std::f32::consts::FRAC_PI_2;
    let (mx, mz) = (MX as f32, MZ as f32);
    let (floor_y, floor_top, footing) = (FLOOR_Y as f32, FLOOR_TOP as f32, FOOTING as f32);
    let rise = 2.4f32;
    let half = mx + 0.4;
    // The roof deck's underside over x.
    let roof_y = |x: f32| floor_top + rise * (1.0 - x.abs() / half);
    let look = |timber: usize, roof: usize| CottageLook {
        plaster: 0,
        timber,
        roof,
        slate: false,
    };
    let noise = |p: Vec3, f: f32, salt: u64| {
        engine::core::math::hash01(
            (p.x * f).floor() as i64,
            (p.y * f).floor() as i64,
            (p.z * f).floor() as i64,
            salt,
        )
    };

    // The stonework. Each shell stands 2.5 cm outside the solid wall it dresses.
    let mut k = Kit::new();
    let t = 0.55;
    let along_z = |k: &mut Kit, x: f32, z: f32, w: &RubbleWall| {
        k.place(ob::at(Vec3::new(x, 0.0, z), -FRAC_PI_2), |k| {
            ob::rubble_wall(k, w)
        });
    };
    let along_x = |k: &mut Kit, x: f32, z: f32, w: &RubbleWall| {
        k.place(ob::at(Vec3::new(x, 0.0, z), 0.0), |k| ob::rubble_wall(k, w));
    };
    // West (the cellar door, two slits) and east (the doorway to the wheelhouse, the axle),
    // between the long walls.
    let inner = 2.0 * mz - 1.0;
    for (x, holes, seed) in [
        (
            -mx + 0.25,
            vec![
                [-0.6, 0.6, 0.0, 2.1],
                [1.8, 2.2, 3.6, 4.6],
                [-2.2, -1.8, 3.6, 4.6],
            ],
            1,
        ),
        (
            mx - 0.25,
            vec![[-1.9, -0.9, 0.0, 2.0], [-0.25, 0.25, 0.75, 1.25]],
            2,
        ),
    ] {
        let mut w = RubbleWall::new(inner, t, floor_top, 0x6d11_0000 + seed);
        w.bottom = -footing;
        w.holes = holes;
        along_z(&mut k, x, 0.0, &w);
    }
    // North (the floor door off the stair) and south (two windows), each in two halves up to
    // the gables; the east halves broken off.
    let hl = mx + 0.025;
    for (z, holes, seed) in [
        (
            mz - 0.25,
            vec![[-2.6f32, -1.6, floor_y, floor_y + 2.1]],
            3u64,
        ),
        (
            -mz + 0.25,
            vec![[-1.5, -0.5, 3.6, 4.7], [1.2, 2.2, 3.6, 4.7]],
            5,
        ),
    ] {
        for (side, s) in [(0u64, -1.0f32), (1, 1.0)] {
            let c = s * hl * 0.5;
            let mut w = RubbleWall::new(hl, t, floor_top, 0x6d11_0000 + seed + side);
            w.bottom = -footing;
            let (ya, yb) = (roof_y(c - hl * 0.5) - 0.04, roof_y(c + hl * 0.5) - 0.04);
            w.top = (ya, yb);
            w.ends = [s < 0.0, s > 0.0];
            if s > 0.0 {
                w.ragged = 1.5;
            }
            w.holes = holes
                .iter()
                .filter(|h| (h[0] + h[1]) * 0.5 * s > 0.0)
                .map(|h| [h[0] - c, h[1] - c, h[2], h[3]])
                .collect();
            along_x(&mut k, c, z, &w);
        }
    }
    // The wheelhouse: two side walls and the outer wall the axle comes through, their tops
    // broken.
    let wl = 2.1;
    for (z, seed) in [(2.6f32, 7u64), (-2.6, 8)] {
        let mut w = RubbleWall::new(wl, 0.4, 3.2, 0x6d11_0000 + seed);
        w.bottom = -1.5;
        w.ends = [false, true];
        w.ragged = 0.55;
        along_x(&mut k, mx + 0.025 + wl * 0.5, z, &w);
    }
    let mut w = RubbleWall::new(4.8, 0.35, 3.2, 0x6d11_0009);
    w.bottom = -1.5;
    w.ragged = 0.45;
    w.holes = vec![[-0.3, 0.3, WHEEL_Y as f32 - 0.3, WHEEL_Y as f32 + 0.3]];
    along_z(&mut k, mx + 1.95, 0.0, &w);
    // The outside stair: its face along the north wall, a stone under each tread.
    let steps = 11;
    let top_of = |i: usize| floor_y * (i + 1) as f32 / (steps + 1) as f32;
    let flight = {
        let mut w = RubbleWall::new(3.96, 1.1, 0.0, 0x6d11_000a);
        w.bottom = -footing * 0.5;
        w.top = (floor_y - 0.26, top_of(0) - 0.26);
        w.faces = [true, false];
        w.ends = [false, true];
        w
    };
    along_x(&mut k, 0.02, mz + 0.55, &flight);
    let mut landing = RubbleWall::new(1.24, 1.1, floor_y - 0.26, 0x6d11_000b);
    landing.bottom = -footing * 0.5;
    landing.faces = [true, false];
    landing.ends = [true, false];
    along_x(&mut k, -2.58, mz + 0.55, &landing);
    let mut camp = Kit::new();
    // Treads of boards across the stair, a little proud of its face.
    let treads = |x0: f32, x1: f32, top: f32, camp: &mut Kit, seed: u64| {
        let n = ((x1 - x0) / 0.3).ceil().max(1.0) as usize;
        for i in 0..n {
            let a = x0 + (x1 - x0) * i as f32 / n as f32;
            let b = x0 + (x1 - x0) * (i + 1) as f32 / n as f32;
            let x = (a + b) * 0.5;
            ob::rail(
                camp,
                Vec3::new(x, top - 0.025, mz),
                Vec3::new(x, top - 0.025, mz + 1.13),
                b - a - 0.012,
                0.05,
                seed + i as u64,
            );
        }
    };
    for i in 0..steps {
        let x = 2.0 - 0.36 * i as f32;
        let top = top_of(i);
        ob::stone_block(
            &mut k,
            Vec3::new(x - 0.18, top - 0.155, mz + 0.55),
            Vec3::new(0.18, 0.105, 0.56),
            0x6d11_0200 + i as u64,
        );
        treads(
            x - 0.38,
            x + 0.02,
            top,
            &mut camp,
            0x6d11_0100 + 8 * i as u64,
        );
    }
    ob::stone_block(
        &mut k,
        Vec3::new(-2.58, floor_y - 0.155, mz + 0.55),
        Vec3::new(0.62, 0.105, 0.56),
        0x6d11_0300,
    );
    treads(-3.2, -1.96, floor_y, &mut camp, 0x6d11_0180);
    // Soot over every opening the fire came out of, the inside black above the floor, the
    // crown darker, all of it patchy.
    let plumes: [(usize, f32, f32, f32, f32); 5] = [
        (0, -mx, 0.0, 0.6, 2.1),
        (0, -mx, 2.0, 0.2, 4.6),
        (0, -mx, -2.0, 0.2, 4.6),
        (2, -mz, -1.0, 0.5, 4.7),
        (2, -mz, 1.7, 0.5, 4.7),
    ];
    let plumes = [plumes.as_slice(), &[(2, mz, -2.1, 0.5, floor_y + 2.1)]].concat();
    k.shade(|p| {
        let mut m = 1.0f32;
        for &(axis, at, c, hw, top) in &plumes {
            let (depth, along) = if axis == 0 { (p.x, p.z) } else { (p.z, p.x) };
            if (depth - at).abs() > 0.5 {
                continue;
            }
            let dy = p.y - top;
            let width = hw * (1.2 + 0.7 * dy.max(0.0)) + 0.25;
            let side = 1.0 - smoothstep(width * 0.45, width, (along - c).abs());
            let up = smoothstep(-0.4, 0.05, dy) * (1.0 - smoothstep(0.6, 3.6, dy));
            m *= 1.0 - 0.93 * side * up * (0.85 + 0.3 * noise(p, 3.0, 3));
        }
        let inside = p.x.abs() < mx - 0.35 && p.z.abs() < mz - 0.35;
        if inside {
            m *= if p.y > floor_y { 0.3 } else { 0.7 };
        }
        // Weathered and smoke-stained all over, the crown blackest where the roof burnt.
        m *= 1.0 - 0.55 * smoothstep(4.2, 7.8, p.y);
        m * 0.72 * (0.85 + 0.3 * noise(p, 1.5, 9))
    });
    let mut out = vec![("mill stonework", look(1, 5), k.finish())];

    // The roof: the west pitch on its rafters to the ridge, a patch of the east one at the
    // south gable, sooty, the broken edge black.
    let mut roof = Kit::new();
    roof.place(ob::at(Vec3::ZERO, FRAC_PI_2), |k| {
        ob::lean_roof(
            k,
            &LeanRoof {
                x: (-mz - 0.4, mz + 0.4),
                eaves: Vec2::new(-half, floor_top),
                top: Vec2::new(0.0, floor_top + rise),
                rafters: true,
                top_edge: RoofTop::Ridge,
                seed: 0x6d11_0400,
            },
        );
        ob::lean_roof(
            k,
            &LeanRoof {
                x: (mz - 1.5, mz + 0.4),
                eaves: Vec2::new(half, floor_top),
                top: Vec2::new(0.0, floor_top + rise),
                rafters: false,
                top_edge: RoofTop::Open,
                seed: 0x6d11_0401,
            },
        );
    });
    roof.shade(|p| {
        let edge = if p.x > 0.0 {
            0.35 + 0.65 * smoothstep(0.1, 0.9, (-mz + 1.5) - p.z)
        } else {
            1.0
        };
        (0.5 + 0.35 * noise(p, 1.2, 21)) * edge
    });
    out.push(("mill roof", look(1, 5), roof.finish()));

    // Charred timber: the east rafters bare, a few battens left on them, one rafter fallen
    // across the floor, the wheelhouse's planks.
    let mut char_k = Kit::new();
    for i in 0..7 {
        let z = -mz + 0.2 + i as f32 * (mz * 2.0 - 0.4) / 6.0;
        ob::rail(
            &mut char_k,
            Vec3::new(0.05, roof_y(0.05) - 0.08, z),
            Vec3::new(half, roof_y(half) - 0.08, z),
            0.12,
            0.16,
            0x6d11_0500 + i,
        );
    }
    for (x, z0, z1, seed) in [
        (1.1f32, -mz - 0.3, 0.9, 1u64),
        (1.9, -mz - 0.3, -0.4, 2),
        (2.7, -1.2, 1.6, 3),
        (3.6, -mz - 0.3, 0.2, 4),
    ] {
        ob::rail(
            &mut char_k,
            Vec3::new(x, roof_y(x) + 0.01, z0),
            Vec3::new(x, roof_y(x) + 0.01, z1),
            0.05,
            0.03,
            0x6d11_0510 + seed,
        );
    }
    let fallen = Quat::from_rotation_y(0.4) * Quat::from_rotation_z(0.35);
    let c = Vec3::new(2.6, floor_y + 0.7, 1.6);
    let d = fallen * Vec3::X * 1.8;
    ob::rail(&mut char_k, c - d, c + d, 0.12, 0.16, 0x6d11_0520);
    for (band, burnt) in [
        (0, false),
        (1, true),
        (2, false),
        (3, false),
        (4, true),
        (5, false),
    ] {
        let z0 = -2.6 + 0.9 * band as f32;
        for b in 0..4 {
            let z = z0 + 0.11 + b as f32 * 0.22;
            let (x0, mut x1) = (mx - 0.1, mx + 2.5);
            if burnt || (band + b) % 3 == 0 {
                // Burnt through partway, or gone.
                x1 = mx + 0.3 + 2.0 * noise(Vec3::new(z, 0.0, band as f32), 1.0, 31);
                if x1 < mx + 0.6 {
                    continue;
                }
            }
            ob::rail(
                &mut char_k,
                Vec3::new(x0, 3.25, z),
                Vec3::new(x1, 3.25, z),
                0.2,
                0.05,
                0x6d11_0600 + (band * 4 + b) as u64,
            );
        }
    }
    char_k.shade(|p| 0.22 + 0.16 * noise(p, 2.5, 41));
    out.push(("mill charred timbers", look(1, 5), char_k.finish()));

    // The camp: three ridge tents, the trough by the track in, the rack by the wall.
    for (i, (x, z)) in [(-11.0f32, -6.0f32), (-15.0, -1.5), (-12.5, 4.0)]
        .into_iter()
        .enumerate()
    {
        let yaw = (20.0 + 50.0 * i as f32).to_radians();
        // On the lowest ground under it, the hems a little into the slope.
        let y = [
            (-1.3f32, -1.1f32),
            (1.3, -1.1),
            (-1.3, 1.1),
            (1.3, 1.1),
            (0.0, 0.0),
        ]
        .into_iter()
        .map(|(a, b)| {
            let d = Quat::from_rotation_y(yaw) * Vec3::new(a, 0.0, b);
            ground(x + d.x, z + d.z)
        })
        .fold(f32::MAX, f32::min);
        camp.place(ob::at(Vec3::new(x, y, z), yaw), |k| {
            ob::ridge_tent(k, 2.6, 2.2, 1.55, 0x6d11_0700 + i as u64);
        });
    }
    camp.place(
        ob::at(Vec3::new(-16.0, ground(-16.0, 8.5), 8.5), 0.0),
        |k| {
            ob::trough(k, 2.0, 1.0, 0.6, 0x6d11_0710);
        },
    );
    camp.place(
        ob::at(Vec3::new(-6.55, ground(-6.55, -3.5), -3.5), -FRAC_PI_2),
        |k| {
            ob::rack(k, 1.8, 1.15, 0x6d11_0720);
        },
    );
    out.push(("mill camp", look(4, 0), camp.finish()));
    out.push(("mill cellar dressing", look(0, 0), cellar_dressing()));
    out
}

/// The rooms: the cellar (the undercroft), the grinding floor over it, the wheelhouse.
fn rooms(b: &mut Builder) {
    let stone_room = FireRoom {
        lining: Lining::Stone,
        lining_kg_m2: 0.0,
        pace: 3.0,
    };
    let timber_room = FireRoom {
        lining: Lining::Timber,
        lining_kg_m2: 4.0,
        pace: 3.0,
    };
    let (ix, iz) = (MX - 0.5, MZ - 0.5);
    b.room(
        CELLAR,
        &[([-ix, 0.0, -iz], [ix, CELLAR_TOP, iz])],
        stone_room,
        -2.0,
    );
    b.room(
        FLOOR,
        &[([-ix, FLOOR_Y, -iz], [ix, FLOOR_TOP, iz])],
        timber_room,
        -0.6,
    );
    b.room(
        WHEELHOUSE,
        &[([MX, 0.0, -2.6], [MX + 1.8, 3.2, 2.6])],
        stone_room,
        -0.8,
    );
}

/// The stone storey on its footings: walls with the cellar door, the floor door up the outside
/// stair, slit windows, soot over every opening.
fn storey(b: &mut Builder) {
    let t = 0.5;
    // Footings: a solid stone plinth from below the slope to the floor.
    b.bx(
        "mill footing",
        [-MX - 0.2, -FOOTING, -MZ - 0.2],
        [MX + 0.2, 0.05, MZ + 0.2],
        stone(),
    );
    b.deco(
        "mill cellar floor",
        [-MX, 0.05, -MZ],
        [MX, 0.07, MZ],
        flags(),
    );
    // West wall (onto the yard): the cellar door. The rest plain but for slits.
    b.wall(
        "mill wall",
        0,
        -MX + t * 0.5,
        (-MZ, MZ),
        (0.0, FLOOR_TOP),
        t,
        &[
            [-0.6, 0.6, 0.0, 2.1],
            [1.8, 2.2, 3.6, 4.6],
            [-2.2, -1.8, 3.6, 4.6],
        ],
        stone(),
        None,
    );
    b.door(
        "mill cellar door",
        [-MX + t * 0.5, 1.05, 0.0],
        -90.0,
        [0.6, 1.05],
        -100.0,
        true,
        (CELLAR, ""),
    );
    // East wall (onto the wheelhouse): the axle's hole and a doorway into it.
    b.wall(
        "mill wall",
        0,
        MX - t * 0.5,
        (-MZ, MZ),
        (0.0, FLOOR_TOP),
        t,
        &[[-1.9, -0.9, 0.0, 2.0], [-0.25, 0.25, 0.75, 1.25]],
        stone(),
        None,
    );
    b.portal(
        "mill wheelhouse doorway",
        [MX - t * 0.5, 1.0, -1.4],
        90.0,
        false,
        [0.5, 1.0],
        engine::world::interior::PortalKind::Opening,
        1.0,
        ("", ""),
    );
    // North wall: the door up the outside stair onto the grinding floor. South: windows.
    b.wall(
        "mill wall",
        2,
        MZ - t * 0.5,
        (-MX + t, MX - t),
        (0.0, FLOOR_TOP),
        t,
        &[[-2.6, -1.6, FLOOR_Y, FLOOR_Y + 2.1]],
        stone(),
        None,
    );
    b.door(
        "mill floor door",
        [-2.1, FLOOR_Y + 1.05, MZ - t * 0.5],
        180.0,
        [0.5, 1.05],
        90.0,
        true,
        (FLOOR, ""),
    );
    b.wall(
        "mill wall",
        2,
        -MZ + t * 0.5,
        (-MX + t, MX - t),
        (0.0, FLOOR_TOP),
        t,
        &[[-1.5, -0.5, 3.6, 4.7], [1.2, 2.2, 3.6, 4.7]],
        stone(),
        None,
    );
    // The soot licking up over the openings the fire came out of is in the stonework
    // ([`dress`]).
    // The outside stair up the north wall, timber treads on stone blocks.
    let n = 11;
    for k in 0..n {
        let x = 2.0 - 0.36 * f64::from(k);
        let top = FLOOR_Y * f64::from(k + 1) / f64::from(n + 1);
        b.bx(
            "mill stair",
            [x - 0.36, -FOOTING * 0.5, MZ],
            [x, top, MZ + 1.1],
            stone(),
        );
    }
    b.bx(
        "mill stair landing",
        [-3.2, -FOOTING * 0.5, MZ],
        [-1.96, FLOOR_Y, MZ + 1.1],
        stone(),
    );
}

/// The grinding floor: charred boards, the two millstones and the hopper over them, half the
/// roof fallen in (bare rafters against the sky), a stair hole down to the cellar.
fn grinding_floor(b: &mut Builder) {
    let (ix, iz) = (MX - 0.5, MZ - 0.5);
    // The floor, with the stair hole in its south-west corner.
    b.bx(
        "mill floor",
        [-ix + 1.3, FLOOR_Y - 0.12, -iz],
        [ix, FLOOR_Y, iz],
        char_wood(),
    );
    b.bx(
        "mill floor",
        [-ix, FLOOR_Y - 0.12, -iz + 2.6],
        [-ix + 1.3, FLOOR_Y, iz],
        char_wood(),
    );
    b.portal(
        "mill stair hole",
        [-ix + 0.65, FLOOR_Y - 0.06, -iz + 1.3],
        0.0,
        true,
        [0.65, 1.3],
        engine::world::interior::PortalKind::Opening,
        1.0,
        (FLOOR, CELLAR),
    );
    // A ladder-stair down through the hole.
    let n = 9;
    for k in 0..n {
        let z = -iz + 0.2 + 0.26 * f64::from(k);
        let top = FLOOR_Y * f64::from(n - k) / f64::from(n + 1);
        b.bx(
            "mill cellar stair",
            [-ix, top - 0.06, z],
            [-ix + 1.2, top, z + 0.26],
            timber(),
        );
    }
    // Beams under the floor, charred.
    for x in [-2.0, 0.0, 2.0] {
        b.deco(
            "mill joist",
            [x - 0.12, FLOOR_Y - 0.4, -iz],
            [x + 0.12, FLOOR_Y - 0.12, iz],
            char_wood(),
        );
    }
    // The millstones on their timber stage, the hopper over them, the shaft up from below.
    let (sx, sz) = (1.4, 0.0);
    b.furniture(
        "mill stone stage",
        [sx - 1.1, FLOOR_Y, sz - 1.1],
        [sx + 1.1, FLOOR_Y + 0.6, sz + 1.1],
        30.0,
        true,
    );
    for (k, y) in [FLOOR_Y + 0.6, FLOOR_Y + 0.95].into_iter().enumerate() {
        prop(
            b.c,
            "mill stone",
            Transform::from_translation(b.p(sx, y + 0.17, sz)).with_rotation(b.turn()),
            Shape::Cylinder {
                radius: 0.75 - k as f32 * 0.02,
                height: 0.34,
                segments: 0,
            },
            mat(MaterialPreset::Cobblestone, [0.7, 0.68, 0.64]),
        );
    }
    prop(
        b.c,
        "mill hopper",
        Transform::from_translation(b.p(sx, FLOOR_Y + 1.9, sz))
            .with_rotation(b.turn() * Quat::from_rotation_x(std::f32::consts::PI)),
        Shape::Cone {
            radius: 0.55,
            height: 0.8,
            segments: 4,
        },
        char_wood(),
    );
    // Sacks the gang keeps up here, and a lookout's place at the south window.
    for (x, z) in [(-2.4, -1.8), (-2.0, -2.3), (-2.7, -2.4)] {
        prop(
            b.c,
            "mill sack",
            Transform::from_translation(b.p(x, FLOOR_Y + 0.3, z))
                .with_scale(Vec3::new(0.9, 0.62, 0.7)),
            Shape::Sphere {
                radius: 0.4,
                segments: 0,
            },
            sacking(),
        );
    }
    b.spot(
        "mill lookout",
        [1.7, FLOOR_Y, -iz + 0.5],
        Vec3::new(0.0, 0.0, -1.0),
        UseSpot {
            kind: SpotKind::Post,
            owner: String::new(),
            action: String::new(),
            room: FLOOR.into(),
            hours: [0.0, 24.0],
        },
    );
    // The roof (the west pitch still on, charred; the east one bare rafters) is drawn by
    // [`dress`].
    let rise = 2.4;
    let half = MX + 0.4;
    // The gables: stone up to the ridge.
    for z in [-MZ + 0.25, MZ - 0.25] {
        for k in 0..5 {
            let f = f64::from(k) / 5.0;
            let w = (half - 0.4) * (1.0 - f);
            let y = FLOOR_TOP + rise * f;
            b.bx(
                "mill gable",
                [-w, y, z - 0.25],
                [w, y + rise / 5.0, z + 0.25],
                stone(),
            );
        }
    }
}

/// The wheelhouse on the stream side: low stone walls, a broken roof, the pit wheel on the
/// axle, and the loose beam leaning by the wall.
fn wheelhouse(b: &mut Builder) {
    let (x0, x1) = (MX, MX + 1.8);
    for z in [-2.6, 2.6] {
        b.wall(
            "mill wheelhouse wall",
            2,
            z,
            (x0, x1 + 0.3),
            (-1.5, 3.2),
            0.35,
            &[],
            stone(),
            None,
        );
    }
    b.bx(
        "mill wheelhouse floor",
        [x0, -1.5, -2.6],
        [x1, 0.05, 2.6],
        flags(),
    );
    // The outer wall: the axle comes through it to the wheel.
    b.wall(
        "mill wheelhouse wall",
        0,
        x1 + 0.15,
        (-2.6, 2.6),
        (0.0, 3.2),
        0.3,
        &[[-0.3, 0.3, WHEEL_Y - 0.3, WHEEL_Y + 0.3]],
        stone(),
        None,
    );
    // Its roof planks, half of them burnt through, are drawn by [`dress`].
    // The axle from the wheel through the wall, and the pit wheel on it.
    prop(
        b.c,
        "mill axle",
        Transform::from_translation(b.p((MX + WHEEL_X) * 0.5 - 0.5, WHEEL_Y, 0.0))
            .with_rotation(b.turn() * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
        Shape::Cylinder {
            radius: 0.16,
            height: (WHEEL_X - MX + 1.0) as f32,
            segments: 0,
        },
        timber(),
    );
    prop(
        b.c,
        "mill pit wheel",
        Transform::from_translation(b.p(MX + 0.9, WHEEL_Y, 0.0))
            .with_rotation(b.turn() * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
        Shape::Cylinder {
            radius: 1.1,
            height: 0.18,
            segments: 0,
        },
        timber(),
    );
    // The beam: leaning against the north wall, the thing that stops the wheel.
    let beam = prop(
        b.c,
        WHEEL_BEAM,
        beam_pose(b.o, false),
        Shape::Cuboid {
            size: [0.2, 3.0, 0.2],
        },
        timber(),
    );
    b.c.entity(beam).insert((
        WheelBeam::default(),
        Interactable::new("Jam the wheel").reach(2.5),
        stage_id(WHEEL_BEAM),
        Saved,
    ));
    b.light(
        "mill wheelhouse light",
        [MX + 0.9, 2.4, -1.6],
        200.0,
        5.0,
        [0.85, 0.9, 1.0],
    );
}

/// Where the beam is, for the mill's frame at `o`: leaning by the wall, or through the spokes
/// of the wheel.
fn beam_pose(o: DVec3, jammed: bool) -> Transform {
    let turn = Quat::from_rotation_y(MILL_YAW.to_radians());
    let p =
        |x: f64, y: f64, z: f64| o + (turn * Vec3::new(x as f32, y as f32, z as f32)).as_dvec3();
    if jammed {
        Transform::from_translation(p(WHEEL_X - 0.2, WHEEL_Y + 1.0, 0.3))
            .with_rotation(turn * Quat::from_rotation_x(1.2))
    } else {
        Transform::from_translation(p(MX + 1.2, 1.45, 2.2))
            .with_rotation(turn * Quat::from_rotation_z(-0.25))
    }
}

/// The undershot wheel in the stream: hub, two rims, spokes, paddles, turning about its axle.
fn wheel(b: &mut Builder) {
    let base = b.turn();
    let hub =
        b.c.spawn((
            Name::new("mill waterwheel"),
            Transform::from_translation(b.p(WHEEL_X, WHEEL_Y, 0.0)).with_rotation(base),
            Wheel {
                rpm: WHEEL_RPM,
                base,
                angle: 0.0,
            },
            engine_audio::Waterwheel {
                radius_m: WHEEL_R,
                paddles: 16,
                rpm: None,
                axis: Vec3::X,
                wet: 0.6,
                gain_db: 0.0,
            },
        ))
        .id();
    let part = |b: &mut Builder, name: &str, t: Transform, shape: Shape| {
        let e = prop(b.c, name, t, shape, timber());
        b.c.entity(e).insert(ChildOf(hub));
    };
    let along_x = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    part(
        b,
        "mill wheel hub",
        Transform::from_rotation(along_x),
        Shape::Cylinder {
            radius: 0.3,
            height: 1.3,
            segments: 0,
        },
    );
    for x in [-0.55_f64, 0.55] {
        part(
            b,
            "mill wheel rim",
            Transform::from_xyz(x, 0.0, 0.0).with_rotation(along_x),
            Shape::Torus {
                radius: WHEEL_R - 0.15,
                tube: 0.07,
                segments: 0,
            },
        );
        for k in 0..8 {
            let a = k as f32 * std::f32::consts::TAU / 8.0;
            part(
                b,
                "mill wheel spoke",
                Transform::from_xyz(x, 0.0, 0.0).with_rotation(Quat::from_rotation_x(a)),
                Shape::Cuboid {
                    size: [0.1, (WHEEL_R - 0.2) * 2.0, 0.1],
                },
            );
        }
    }
    for k in 0..16 {
        let a = k as f32 * std::f32::consts::TAU / 16.0;
        let r = WHEEL_R - 0.25;
        part(
            b,
            "mill wheel paddle",
            Transform::from_xyz(0.0, f64::from(r * a.cos()), f64::from(r * a.sin()))
                .with_rotation(Quat::from_rotation_x(a)),
            Shape::Cuboid {
                size: [1.25, 0.5, 0.05],
            },
        );
    }
}

/// The cellar: Sorrel's corner behind a barricade of flour sacks, her bed and strongbox, the
/// gang's barrels and a lantern.
fn cellar(b: &mut Builder) {
    let (ix, iz) = (MX - 0.5, MZ - 0.5);
    // The barricade: a curved wall of sacks across the east end, waist high.
    for k in 0..9 {
        let z = -2.2 + 0.55 * f64::from(k);
        let x = 1.3 + 0.25 * ((z / 2.2) * (z / 2.2));
        for (row, y) in [0.22, 0.62].into_iter().enumerate() {
            if row == 1 && (k == 0 || k == 8) {
                continue;
            }
            let sack = prop(
                b.c,
                "mill flour sack",
                Transform::from_translation(b.p(x, y, z + if row == 1 { 0.27 } else { 0.0 }))
                    .with_scale(Vec3::new(0.7, 0.55, 0.95))
                    .with_rotation(b.turn()),
                Shape::Sphere {
                    radius: 0.4,
                    segments: 0,
                },
                sacking(),
            );
            // Real flour: a burst sack near a flame flashes (the fire module).
            b.c.entity(sack).insert(Flour {
                kg: 25.0,
                ..Default::default()
            });
        }
    }
    b.bx(
        "mill barricade",
        [1.0, 0.0, -2.4],
        [1.6, 0.85, 2.4],
        sacking(),
    );
    // Behind it: her bed, the strongbox under its foot, a lantern on a crate.
    b.furniture(
        "mill bed",
        [ix - 2.0, 0.05, iz - 0.9],
        [ix - 0.1, 0.4, iz - 0.05],
        15.0,
        true,
    );
    b.deco(
        "mill blanket",
        [ix - 1.9, 0.4, iz - 0.85],
        [ix - 0.4, 0.5, iz - 0.1],
        StandardMaterial::hex(0x4a2a24).with_roughness(0.95),
    );
    let strongbox = b.bx(
        "Sorrel's strongbox",
        [ix - 0.9, 0.05, iz - 1.6],
        [ix - 0.1, 0.5, iz - 1.0],
        StandardMaterial::hex(0x3a2a1a).with_roughness(0.7),
    );
    b.c.entity(strongbox).insert((
        FurnitureLook {
            kind: Kind::Chest,
            size: Vec3::new(0.8, 0.45, 0.6),
            seed: 1,
        },
        stage_id("Sorrel's strongbox"),
        Saved,
        engine_rpg::ItemContainer::with_loot("Sorrel's strongbox", "bandit_body"),
    ));
    b.furniture(
        "mill crate",
        [ix - 2.6, 0.05, -iz + 0.1],
        [ix - 2.0, 0.6, -iz + 0.7],
        8.0,
        true,
    );
    b.lamp(
        "mill cellar lantern",
        lantern(CELLAR_LANTERN_LM),
        [ix - 2.3, 0.6, -iz + 0.4],
        1.0,
        LitHours::always(),
    );
    b.spot(
        "mill sorrel's place",
        [ix - 1.0, 0.05, 0.0],
        Vec3::new(-1.0, 0.0, 0.0),
        UseSpot {
            kind: SpotKind::Post,
            owner: "npc.old_sorrel".into(),
            action: String::new(),
            room: CELLAR.into(),
            hours: [0.0, 24.0],
        },
    );
    // The gang's barrels and a table on the yard side of the cellar.
    for (x, z) in [
        (-ix + 0.5, -iz + 0.5),
        (-ix + 1.2, -iz + 0.45),
        (-ix + 0.5, iz - 0.5),
    ] {
        let barrel = b.bx(
            "mill barrel",
            [x - 0.32, 0.05, z - 0.32],
            [x + 0.32, 0.9, z + 0.32],
            timber(),
        );
        b.c.entity(barrel).insert(FurnitureLook {
            kind: Kind::Barrel,
            size: Vec3::new(0.64, 0.85, 0.64),
            seed: (x * 10.0).abs() as u64 % 4,
        });
    }
    b.furniture(
        "mill table",
        [-1.6, 0.05, 0.9],
        [-0.4, 0.8, 2.0],
        15.0,
        true,
    );
    // Candles on the gang's table, burnt down unevenly.
    for (x, z, scale) in [(-1.0, 1.4, 0.9), (-0.8, 1.6, 0.55)] {
        b.lamp(
            "mill cellar candle",
            candle(13.0),
            [x, 0.8, z],
            scale,
            LitHours::always(),
        );
    }
}

/// The cellar as it is drawn, in the mill's frame: the barricade a curved wall of flour sacks
/// laid in staggered courses, Sorrel's bed made up on a straw tick in loose straw, sacks by
/// the crate, a bucket by the gang's table.
fn cellar_dressing() -> Vec<(showcase::cottage::Part, Mesh)> {
    use showcase::outbuilding::{self as ob, Kit};
    use showcase::roomkit::{self as rk, WOOLS};
    use std::f32::consts::{FRAC_PI_2, PI};
    let (ix, iz) = ((MX - 0.5) as f32, (MZ - 0.5) as f32);
    let floor = 0.07f32;
    let mut k = Kit::new();
    let mut n = 0u64;
    let jitter =
        |n: u64, salt: u64| engine::core::math::hash01(n as i64, salt as i64, 0, 0x5ac1) - 0.5;
    // The barricade across the east end (the same curve its sacks' bodies follow).
    let (len, w, h) = (0.78f32, 0.46f32, 0.28f32);
    for course in 0..3 {
        let mut z = -2.4 + len * 0.5 + if course % 2 == 1 { len * 0.5 } else { 0.0 };
        while z <= 2.4 - len * 0.5 + 0.01 {
            let top = course == 2 && z.abs() > 1.6;
            if !top {
                let x = 1.3 + 0.25 * (z / 2.2) * (z / 2.2) + 0.03 * jitter(n, 1);
                let slope = 0.5 * z / (2.2 * 2.2);
                let d = Vec2::new(slope, 1.0).normalize();
                let flip = if n.is_multiple_of(2) { 0.0 } else { PI };
                let yaw = (-d.y).atan2(d.x) + flip + 0.1 * jitter(n, 2);
                let y = floor + course as f32 * (h - 0.015);
                k.place(ob::at(Vec3::new(x, y, z), yaw), |k| {
                    rk::sack_lying(k, len, w, h, 0x5ac0 + n);
                });
            }
            n += 1;
            z += len;
        }
    }
    // Sorrel's bed (its frame along X, the head toward the room), made up on a tick.
    let (bx, bz, frame) = (ix - 1.98, iz - 0.475, 0.4f32);
    let top = frame + 0.11;
    k.place(ob::at(Vec3::new(bx, frame, bz), FRAC_PI_2), |k| {
        rk::straw_tick(k, 0.8, 1.86, 0.11, 0x5011);
    });
    k.place(
        ob::at(Vec3::new(bx + 0.18, top - 0.02, bz), FRAC_PI_2),
        |k| {
            rk::bolster(k, 0.7, 0.07);
        },
    );
    k.place(
        ob::at(Vec3::new(bx + 0.38, top + 0.03, bz), FRAC_PI_2),
        |k| {
            rk::blanket(k, 0.82, 1.42, 0.22, WOOLS[3] * 0.7, 0x5012);
        },
    );
    // Loose straw over the floor behind the barricade.
    k.place(ob::at(Vec3::new(ix - 1.2, floor, iz - 1.4), 0.0), |k| {
        rk::straw_litter(k, 2.2, 2.4, 1800, 0x5013);
    });
    // Sacks standing by the crate and the lantern, a bucket by the gang's table.
    for (i, (x, z, hh)) in [
        (ix - 1.62, -iz + 0.38, 0.72f32),
        (ix - 1.12, -iz + 0.32, 0.6),
    ]
    .into_iter()
    .enumerate()
    {
        k.place(ob::at(Vec3::new(x, floor, z), i as f32), |k| {
            rk::sack(k, 0.46, hh, 0x5020 + i as u64)
        });
    }
    k.place(ob::at(Vec3::new(-2.05, floor, 2.35), 0.7), |k| {
        rk::bucket(k, 0.15, 0.3, 0x5030)
    });
    k.finish()
}

/// The yard: the gang's tents and fire, the old trough, a rack of sticks, a sack heap.
fn camp(b: &mut Builder) {
    // The gang's tents, the trough's planks and the rack are drawn by [`dress`].
    // The fire, its stones, its glow; seats round it.
    for k in 0..8 {
        let a = f64::from(k) * std::f64::consts::TAU / 8.0;
        prop(
            b.c,
            "mill fire stone",
            Transform::from_translation(b.p(-9.0 + 0.6 * a.cos(), 0.08, 0.5 + 0.6 * a.sin())),
            Shape::Rock {
                size: [0.25, 0.18, 0.22],
                seed: 70 + k,
                detail: 0,
            },
            stone(),
        );
    }
    // A bed of ash in the ring and the gang's fire on it, kept going, its smoke going up where
    // it burns.
    b.deco(
        "mill campfire ash",
        [-9.4, 0.0, 0.1],
        [-8.6, 0.03, 0.9],
        StandardMaterial::hex(0x3a3633).with_roughness(1.0),
    );
    let fire =
        b.c.spawn((
            engine_fire::hearth(0.7, Vec3::Y * 3.0),
            Transform::from_translation(b.p(-9.0, 0.03, 0.5)).with_rotation(b.turn()),
        ))
        .insert(Name::new("mill campfire"))
        .id();
    b.c.entity(fire).remove::<engine_fire::Flue>();
    for (k, (x, z)) in [(-10.6, 0.5), (-9.0, 2.1), (-7.4, 0.5)]
        .into_iter()
        .enumerate()
    {
        b.furniture(
            "mill log seat",
            [x - 0.3, 0.0, z - 0.3],
            [x + 0.3, 0.4, z + 0.3],
            10.0,
            true,
        );
        b.spot(
            &format!("mill fire seat {}", k + 1),
            [x, 0.0, z],
            Vec3::new((-9.0 - x) as f32, 0.0, (0.5 - z) as f32).normalize_or_zero(),
            UseSpot {
                kind: SpotKind::Chair,
                owner: String::new(),
                action: "sit".into(),
                room: String::new(),
                hours: [0.0, 24.0],
            },
        );
    }
    // The old horse trough by the track in, outside the yard (the wardens who catch up
    // with you there are led into the yard, or not).
    b.bx(
        "mill trough",
        [-17.0, 0.0, 8.0],
        [-15.0, 0.6, 9.0],
        timber(),
    );
    b.deco(
        "mill trough water",
        [-16.9, 0.5, 8.1],
        [-15.1, 0.52, 8.9],
        StandardMaterial::hex(0x18282e).with_roughness(0.05),
    );
    // A weapon rack and a heap of stolen sacks.
    b.bx("mill rack", [-6.6, 0.0, -4.4], [-6.5, 1.4, -2.6], timber());
    for (x, z) in [(-6.0, 3.8), (-6.5, 4.2), (-5.7, 4.4)] {
        prop(
            b.c,
            "mill stolen sack",
            Transform::from_translation(b.p(x, 0.3, z)).with_scale(Vec3::new(0.9, 0.62, 0.7)),
            Shape::Sphere {
                radius: 0.4,
                segments: 0,
            },
            sacking(),
        );
    }
}

/// A point of the mill's frame in the world, on its seated ground.
pub fn point(site: &Site, seat: Option<f64>, local: [f64; 3]) -> DVec3 {
    let mut o = site.at(MILL);
    if let Some(h) = seat {
        o.y = h;
    }
    let turn = Quat::from_rotation_y(MILL_YAW.to_radians());
    o + (turn * Vec3::new(local[0] as f32, local[1] as f32, local[2] as f32)).as_dvec3()
}

/// People just named who have no camp post yet.
type NewlyNamed = (Changed<Name>, Without<engine_npc::camp::Bandit>);

/// The gang the quests bring to the mill ("Bandit 1".., "Bandit archer", "Old Sorrel") take
/// their posts in it, as the NPC module's camp plays them: the first bandit watches the trough,
/// the others hide in the tents until you are in the yard, the archer holds the grinding
/// floor's south window, and Sorrel holds her barricade and speaks for them all.
pub fn enlist_gang(
    mut commands: Commands,
    site: Option<Res<Site>>,
    seat: Option<Res<MillSeat>>,
    named: Query<(Entity, &Name, &Transform), NewlyNamed>,
) {
    use engine_npc::camp::{Bandit, Post};
    let site = site.map(|s| *s).unwrap_or_default();
    let seat = seat.map(|s| s.0);
    let at = |l: [f64; 3]| point(&site, seat, l);
    let middle = at([-4.0, 0.0, 0.0]);
    for (e, name, t) in &named {
        // Only at the mill (a "Bandit 1" on another road is someone else's).
        if t.translation.distance(middle) > 40.0 {
            continue;
        }
        let bandit = match name.as_str() {
            "Bandit 1" => Bandit::new(
                MILL_NAME,
                Post::Lookout {
                    at: at([-11.5, 0.0, 5.0]),
                    watch: at([-16.0, 0.0, 8.5]),
                    radius: 4.0,
                },
            ),
            "Bandit 2" | "Bandit 3" => {
                let tent = if name.as_str() == "Bandit 2" {
                    [-11.0, 0.0, -6.0]
                } else {
                    [-15.0, 0.0, -1.5]
                };
                Bandit::new(
                    MILL_NAME,
                    Post::Ambush {
                        at: at(tent),
                        zone: at([-9.0, 0.0, 0.5]),
                        radius: 9.0,
                    },
                )
            }
            "Bandit archer" => Bandit::new(
                MILL_NAME,
                Post::Window {
                    at: at([1.7, FLOOR_Y, -MZ + 1.0]),
                    fall_back: at([2.2, FLOOR_Y, MZ - 1.3]),
                },
            ),
            "Old Sorrel" => Bandit::new(
                MILL_NAME,
                Post::Barricade {
                    at: at([MX - 1.5, 0.05, 0.0]),
                },
            )
            .leader(),
            n if n.starts_with("Bandit ") => Bandit::new(MILL_NAME, Post::Free),
            _ => continue,
        };
        commands.entity(e).insert(bandit);
    }
}

/// The wheel turns (unless the beam is in it); a used beam goes into the spokes.
pub fn turn_wheel(
    time: Res<Time>,
    mut wheels: Query<(&mut Transform, &mut Wheel)>,
    beams: Query<&WheelBeam>,
) {
    let jammed = beams.iter().any(|b| b.jammed);
    let dt = time.delta_secs().max(0.0);
    for (mut t, mut w) in &mut wheels {
        if jammed {
            continue;
        }
        w.angle = (w.angle + w.rpm / 60.0 * std::f32::consts::TAU * dt) % std::f32::consts::TAU;
        t.rotation = w.base * Quat::from_rotation_x(-w.angle);
    }
}

/// The use key on the beam jams the wheel.
pub fn use_beam(
    mut used: MessageReader<Interact>,
    mut beams: Query<(&mut WheelBeam, &mut Interactable)>,
) {
    for u in used.read() {
        if let Ok((mut beam, mut use_it)) = beams.get_mut(u.target)
            && !beam.jammed
        {
            beam.jammed = true;
            use_it.enabled = false;
        }
    }
}

/// A jammed beam stands in the spokes (after the use key, and after a load).
pub fn place_beam(
    site: Option<Res<Site>>,
    seat: Option<Res<MillSeat>>,
    mut beams: Query<(&WheelBeam, &mut Transform, &mut Interactable), Changed<WheelBeam>>,
) {
    let site = site.map(|s| *s).unwrap_or_default();
    let mut o = site.at(MILL);
    if let Some(s) = seat {
        o.y = s.0;
    }
    for (beam, mut t, mut use_it) in &mut beams {
        *t = beam_pose(o, beam.jammed);
        use_it.enabled = !beam.jammed;
    }
}

/// Once the wheel is jammed the race floods the cellar: Old Sorrel, driven up to the grinding
/// floor (the quest moves her), gives up there.
pub fn flood_out_sorrel(
    mut commands: Commands,
    beams: Query<&WheelBeam>,
    indoors: Option<Res<engine::world::interior::Indoors>>,
    sorrel: Query<(Entity, &Name, &GlobalTransform), Without<crate::arena::Yielded>>,
) {
    let (true, Some(indoors)) = (beams.iter().any(|b| b.jammed), indoors) else {
        return;
    };
    for (e, name, t) in &sorrel {
        if name.as_str() == crate::arena::SORREL
            && indoors
                .room_at(t.translation())
                .is_some_and(|r| r.name == FLOOR)
        {
            commands.entity(e).insert(crate::arena::YieldNow);
        }
    }
}

/// The mill's systems: seating, the wheel, the beam.
pub fn register(app: &mut App) {
    app.add_systems(
        Update,
        (
            seat,
            (
                use_beam,
                place_beam,
                turn_wheel,
                enlist_gang,
                flood_out_sorrel,
            )
                .chain(),
        )
            .chain(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;
    use engine::world::interior::Indoors;
    use engine::world::{Ground, GroundQuery, GroundSample, SurfaceId};

    /// Ground that rises 0.1 m a meter to +X, 3 m up at the mill.
    struct Slope;
    impl GroundQuery for Slope {
        fn sample(&self, p: DVec3) -> Option<GroundSample> {
            Some(GroundSample {
                height: 3.0 + (p.x - 226.2) * 0.1,
                normal: Vec3::Y,
                surface: SurfaceId(3),
            })
        }
    }

    fn app(ground: bool) -> App {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins(engine::world::WorldPlugin);
        app.insert_resource(Site::VALLEY);
        if ground {
            app.insert_resource(Ground(std::sync::Arc::new(Slope)));
        }
        crate::doors::register(&mut app);
        register(&mut app);
        app.add_systems(Startup, build);
        app.update_n(3);
        app
    }

    fn named(world: &mut World, name: &str) -> Entity {
        let mut q = world.query::<(Entity, &Name)>();
        q.iter(world)
            .find(|(_, n)| n.as_str() == name)
            .map(|(e, _)| e)
            .unwrap_or_else(|| panic!("{name}"))
    }

    #[test]
    fn the_mill_sits_on_the_highest_ground_under_it_with_its_rooms() {
        let mut app = app(true);
        let seat = app.world.resource::<MillSeat>().0;
        // The +X corners' ground: 4.9 m up the slope from the middle.
        assert!(seat > 3.4 && seat < 3.6, "the +X corners' ground: {seat}");
        let o = Site::VALLEY.at(MILL);
        assert!(
            (o.x - 226.2).abs() < 1e-9 && (o.z + 288.1).abs() < 1e-9,
            "{o}"
        );
        let turn = Quat::from_rotation_y(MILL_YAW.to_radians());
        let at = |x: f32, y: f64, z: f32| {
            DVec3::new(o.x, seat + y, o.z) + (turn * Vec3::new(x, 0.0, z)).as_dvec3()
        };
        let indoors = app.world.resource::<Indoors>();
        for (p, room) in [
            (at(-1.0, 1.0, 0.0), Some(CELLAR)),
            (at(0.0, 4.0, 0.0), Some(FLOOR)),
            (at(5.4, 1.0, 1.5), Some(WHEELHOUSE)),
            (at(-10.0, 1.0, 0.0), None),
        ] {
            assert_eq!(indoors.room_at(p).map(|r| r.name.as_str()), room, "{p:?}");
        }
        // The quests' places stand where the mill does.
        let yard = named(&mut app.world, "mill.yard");
        let y = app.world.get::<Transform>(yard).unwrap().translation;
        assert!((y - at(-10.0, 0.0, 0.0)).length() < 1e-3, "{y:?}");
        // The wardens who catch up at the trough (a 1.6 m ring round it) stand outside the
        // yard (7 m in the places file) until they are led in.
        let trough = named(&mut app.world, "mill.trough");
        let t = app.world.get::<Transform>(trough).unwrap().translation;
        assert!((t - y).length() > 7.0 + 1.6 + 1.0, "{t:?} {y:?}");
    }

    #[test]
    fn the_beam_stops_the_wheel_and_it_stays_stopped() {
        let mut app = app(false);
        assert_eq!(
            app.world.resource::<MillSeat>().0,
            0.0,
            "flat ground: no lift"
        );
        let wheel = named(&mut app.world, "mill waterwheel");
        let r0 = app.world.get::<Transform>(wheel).unwrap().rotation;
        app.update_n(30);
        let r1 = app.world.get::<Transform>(wheel).unwrap().rotation;
        assert!(r0.angle_between(r1) > 0.2, "it turns");
        let beam = named(&mut app.world, WHEEL_BEAM);
        let leaning = app.world.get::<Transform>(beam).unwrap().translation;
        // Sorrel up on the grinding floor, where the quest moves her once the cellar floods.
        let o = Site::VALLEY.at(MILL);
        let sorrel = app
            .world
            .spawn((
                Name::new(crate::arena::SORREL),
                Transform::from_translation(o + DVec3::new(0.0, FLOOR_Y + 1.0, 0.0)),
            ))
            .id();
        app.update_n(2);
        assert!(
            app.world.get::<crate::arena::YieldNow>(sorrel).is_none(),
            "the wheel still turns"
        );
        let someone = app.world.spawn(Transform::default()).id();
        app.world.write_message(Interact {
            actor: someone,
            target: beam,
            from: DVec3::ZERO,
        });
        app.update_n(2);
        assert!(app.world.get::<WheelBeam>(beam).unwrap().jammed);
        let jammed = app.world.get::<Transform>(beam).unwrap().translation;
        assert!((jammed - leaning).length() > 1.0, "in the spokes");
        let r2 = app.world.get::<Transform>(wheel).unwrap().rotation;
        app.update_n(30);
        let r3 = app.world.get::<Transform>(wheel).unwrap().rotation;
        assert_eq!(r2, r3, "stopped");
        assert!(!app.world.get::<Interactable>(beam).unwrap().enabled);
        assert!(
            app.world.get::<crate::arena::YieldNow>(sorrel).is_some(),
            "flooded out, she gives up"
        );
    }
}
