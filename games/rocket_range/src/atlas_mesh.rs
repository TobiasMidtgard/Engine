//! The Atlas V 541's looks ([`rocket_range::mars_trip::atlas_msl_design`]): the common core
//! booster under its orange-brown spray-on foam with the cable raceway down one side and the
//! RD-180's two bells under its boat-tail; four white solid motors with their nose cones and
//! canted nozzles; the 5.4 m fairing's two halves (boat-tail, barrel, ogive nose); and inside
//! it the stainless Centaur with its RL10 and forward adapter. Pieces hang under each part's
//! entity, so they go with it when it is dropped.

use engine::prelude::*;
use engine::render::{MaterialRef, MeshRef};
use engine_vehicles::craft::mesh::materials::{self, Mat};
use engine_vehicles::craft::mesh::shapes::{orient, placed, rbox, revolve, revolve_arc, rod};
use engine_vehicles::models::aircraft::toolkit::{merged, transformed};
use engine_vehicles::rocket::{Rocket, RocketPart};

/// A part already given its pieces.
#[derive(Component)]
pub struct AtlasDressed;

const SEG: usize = 72;
const WHITE: u32 = 0xeceae4;
const GREY: u32 = 0x8d8f92;

/// A body of revolution about +Y, faces out.
fn shell(profile: &[(f32, f32)], crease: f32) -> Mesh {
    let mut m = revolve(profile, SEG, 0.0, crease);
    orient(&mut m, |p| Vec3::new(p.x, 0.0, p.z));
    m
}

/// A thin ring band at height `y`, radius `r`, `h` tall.
fn band(r: f32, y: f32, h: f32) -> Mesh {
    shell(&[(y - 0.5 * h, r), (y + 0.5 * h, r)], 60.0)
}

/// A rocket bell from its throat at `top` down to its exit at `bottom` (part frame).
fn bell(throat: f32, exit: f32, top: f32, bottom: f32) -> Mesh {
    let n = 10;
    let prof: Vec<(f32, f32)> = (0..=n)
        .map(|k| {
            let t = k as f32 / n as f32;
            (
                top + (bottom - top) * t,
                throat + (exit - throat) * t.powf(0.62),
            )
        })
        .collect();
    let mut m = revolve(&prof, 48, 0.0, 50.0);
    orient(&mut m, |p| Vec3::new(p.x, 0.0, p.z));
    m
}

fn ccb(len: f32) -> Vec<(Mat, Mesh)> {
    let (lo, hi) = (-0.5 * len, 0.5 * len);
    let r = 1.905;
    let mut out = vec![(Mat::Foam, shell(&[(lo + 0.6, r), (hi - 0.4, r)], 60.0))];
    // The forward and aft skirts, bare aluminium; weld lines in the foam.
    let mut metal = vec![
        shell(&[(hi - 0.4, r), (hi, r * 0.995)], 60.0),
        shell(&[(lo, r * 1.01), (lo + 0.6, r * 1.005)], 60.0),
    ];
    for k in 1..6 {
        metal.push(band(r * 1.003, lo + len * k as f32 / 6.0, 0.05));
    }
    out.push((Mat::Aluminium, merged(metal)));
    // The cable raceway down one side, and the feed line over the fuel tank.
    let side = Vec3::new(0.0, 0.0, -1.0);
    out.push((
        Mat::Foam,
        merged([
            rbox(
                side * (r + 0.08),
                Vec3::new(0.16, 0.5 * len - 0.8, 0.09),
                0.04,
            ),
            rod(
                Vec3::new(r + 0.05, lo + 1.0, 0.4),
                Vec3::new(r + 0.05, lo + 0.45 * len, 0.4),
                0.12,
                12,
            ),
        ]),
    ));
    out
}

fn rd180() -> Vec<(Mat, Mesh)> {
    // Part frame: −1.8 .. 1.8, the bells' exits at the bottom.
    let mut bells = Vec::new();
    let mut heads = Vec::new();
    for s in [-1.0f32, 1.0] {
        let c = Vec3::new(0.78 * s, 0.0, 0.0);
        bells.push(transformed(
            bell(0.2, 0.71, 0.5, -1.8),
            Mat4::from_translation(c),
        ));
        heads.push(transformed(
            shell(&[(0.5, 0.26), (0.9, 0.3), (1.05, 0.22)], 40.0),
            Mat4::from_translation(c),
        ));
    }
    heads.push(rbox(Vec3::Y * 1.3, Vec3::new(0.9, 0.35, 0.55), 0.08));
    heads.push(rod(
        Vec3::new(0.0, 1.1, 0.0),
        Vec3::new(0.0, 1.8, 0.0),
        0.35,
        16,
    ));
    // The boat-tail: the booster's aft heat shield closing round the engine's top.
    let tail = shell(&[(0.6, 1.25), (1.2, 1.7), (1.8, 1.905)], 25.0);
    vec![
        (Mat::HotSteel, merged(bells)),
        (Mat::Gunmetal, merged(heads)),
        (Mat::Satin(GREY), tail),
    ]
}

fn srb() -> Vec<(Mat, Mesh)> {
    // Part frame: 19 m long, centre at 0; nozzle at the bottom, nose cone on top.
    let r = 0.79;
    let (lo, hi) = (-9.5, 9.5);
    let mut body = vec![(lo + 0.9, r), (hi - 2.4, r)];
    for k in 1..=8 {
        let t = k as f32 / 8.0;
        let y = hi - 2.4 + 2.4 * t;
        body.push((y, r * (1.0 - t * t).max(0.0).sqrt().max(0.06)));
    }
    let mut pieces = vec![(Mat::Satin(WHITE), shell(&body, 25.0))];
    pieces.push((
        Mat::Aluminium,
        merged([
            band(r * 1.004, lo + 5.0, 0.12),
            band(r * 1.004, lo + 10.5, 0.12),
            shell(&[(lo + 0.6, r * 0.92), (lo + 0.9, r)], 40.0),
        ]),
    ));
    // The nozzle, canted 3° out from the core.
    let q = Quat::from_rotation_z(3f32.to_radians());
    pieces.push((
        Mat::Soot,
        placed(
            bell(0.28, 0.6, 0.0, -1.0),
            q,
            Vec3::new(0.0, lo + 0.65, 0.0),
        ),
    ));
    pieces
}

/// One fairing half (`side` ±1 along X), drawn round the rocket's axis: the part's own
/// position is `side × 1.35` off it.
fn fairing(side: f32, len: f32) -> Vec<(Mat, Mesh)> {
    let (lo, hi) = (-0.5 * len, 0.5 * len);
    let r = 2.7;
    let barrel_top = hi - 7.5;
    let mut prof = vec![(lo, 1.95), (lo + 3.2, r), (barrel_top, r)];
    // Ogive nose to a small round tip.
    for k in 1..=10 {
        let t = k as f32 / 10.0;
        let y = barrel_top + 7.2 * t;
        prof.push((y, r * (1.0 - t.powf(1.6)).max(0.0).sqrt().max(0.25)));
    }
    prof.push((hi, 0.0));
    let (a0, a1) = if side > 0.0 {
        (-std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2)
    } else {
        (std::f32::consts::FRAC_PI_2, 1.5 * std::f32::consts::PI)
    };
    let back = Mat4::from_translation(Vec3::new(-1.35 * side, 0.0, 0.0));
    let mut outer = revolve_arc(&prof, SEG, 0.0, 25.0, a0, a1, false);
    orient(&mut outer, |p| Vec3::new(p.x, 0.0, p.z));
    let inside: Vec<(f32, f32)> = prof
        .iter()
        .map(|&(y, r)| (y, (r - 0.05).max(0.0)))
        .collect();
    let mut inner = revolve_arc(&inside, SEG, 0.0, 25.0, a0, a1, true);
    orient(&mut inner, |p| -Vec3::new(p.x, 0.0, p.z));
    // The split line's rails along the edges and a seam where the boat-tail meets the barrel.
    let mut rails = Vec::new();
    for a in [a0, a1] {
        let d = Vec3::new(a.cos(), 0.0, -a.sin());
        rails.push(rod(
            d * 2.66 + Vec3::Y * (lo + 3.2),
            d * 2.66 + Vec3::Y * barrel_top,
            0.05,
            6,
        ));
    }
    rails.push(transformed(
        revolve_arc(
            &[(lo + 3.15, r + 0.01), (lo + 3.3, r + 0.01)],
            SEG,
            0.0,
            60.0,
            a0,
            a1,
            false,
        ),
        Mat4::IDENTITY,
    ));
    vec![
        (Mat::Satin(WHITE), transformed(outer, back)),
        (Mat::Gold, transformed(inner, back)),
        (Mat::Satin(0xbdbab2), transformed(merged(rails), back)),
    ]
}

fn centaur(len: f32) -> Vec<(Mat, Mesh)> {
    let (lo, hi) = (-0.5 * len, 0.5 * len);
    let r = 1.525;
    let mut tank = vec![
        (lo + 0.4, r * 0.7),
        (lo + 0.8, r),
        (hi - 0.5, r),
        (hi, r * 0.85),
    ];
    tank.dedup();
    let mut rings = Vec::new();
    for k in 1..5 {
        rings.push(band(r * 1.003, lo + len * k as f32 / 5.0, 0.04));
    }
    // The aft bulkhead's dome and the RL10's feed lines, in the open under the tank.
    let dome = shell(
        &[(lo - 0.6, 0.0), (lo - 0.45, 0.7), (lo + 0.4, r * 0.7)],
        30.0,
    );
    vec![
        (Mat::Stainless, shell(&tank, 30.0)),
        (Mat::Aluminium, merged(rings)),
        (Mat::Satin(WHITE), dome),
    ]
}

fn forward() -> Vec<(Mat, Mesh)> {
    let mut boxes = Vec::new();
    for k in 0..6 {
        let a = k as f32 / 6.0 * std::f32::consts::TAU;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        boxes.push(rbox(
            d * 1.3 + Vec3::Y * 0.1,
            Vec3::new(0.18, 0.12, 0.14),
            0.02,
        ));
    }
    vec![
        (
            Mat::Aluminium,
            shell(&[(-0.4, 1.525), (0.3, 1.1), (0.4, 0.9)], 30.0),
        ),
        (Mat::Gunmetal, merged(boxes)),
    ]
}

fn rl10() -> Vec<(Mat, Mesh)> {
    vec![
        (Mat::Copper, bell(0.12, 0.585, 0.6, -1.15)),
        (
            Mat::Gunmetal,
            merged([
                shell(&[(0.6, 0.16), (0.95, 0.22), (1.15, 0.15)], 40.0),
                rbox(Vec3::new(0.25, 0.9, 0.0), Vec3::new(0.12, 0.2, 0.1), 0.02),
            ]),
        ),
    ]
}

fn isa(len: f32) -> Vec<(Mat, Mesh)> {
    let (lo, hi) = (-0.5 * len, 0.5 * len);
    vec![(Mat::Satin(WHITE), shell(&[(lo, 1.905), (hi, 1.525)], 40.0))]
}

fn srb_attach() -> Vec<(Mat, Mesh)> {
    vec![(
        Mat::Gunmetal,
        rod(
            Vec3::new(-0.25, 0.0, 0.0),
            Vec3::new(0.25, 0.0, 0.0),
            0.1,
            8,
        ),
    )]
}

/// A part's pieces by its catalogue name (and its own length).
fn pieces(name: &str, len: f32, x: f32) -> Vec<(Mat, Mesh)> {
    match name {
        "ccb" => ccb(len),
        "rd180" => rd180(),
        "srb" => srb(),
        "fairing" => fairing(x.signum(), len),
        "centaur" => centaur(len),
        "forward" => forward(),
        "rl10" => rl10(),
        "isa" => isa(len),
        "srbsep" => srb_attach(),
        _ => Vec::new(),
    }
}

/// Give every Atlas part its pieces, once.
pub fn dress_atlas(world: &mut World) {
    let mut todo: Vec<(Entity, String, u32, f32, Vec3)> = Vec::new();
    {
        let mut q =
            world.query_filtered::<(Entity, &RocketPart, &ChildOf), Without<AtlasDressed>>();
        let found: Vec<(Entity, u32, Entity)> = q
            .iter(world)
            .map(|(e, p, c)| (e, p.index, c.parent()))
            .collect();
        for (e, index, body) in found {
            let Some(rocket) = world.get::<Rocket>(body) else {
                continue;
            };
            let Some(spec) = rocket.design.parts.iter().find(|p| p.part == index) else {
                continue;
            };
            if let Some(name) = spec.catalog.strip_prefix("atlas:") {
                todo.push((e, name.to_string(), index, spec.length_m, spec.position));
            }
        }
    }
    if todo.is_empty()
        || !world.contains_resource::<Assets<Mesh>>()
        || !world.contains_resource::<Assets<StandardMaterial>>()
    {
        return;
    }
    for (e, name, index, len, pos) in todo {
        // The solid motors and fairing halves turn their pieces to where they sit.
        let turn = if name == "srb" || name == "srbsep" {
            Quat::from_rotation_y(-pos.z.atan2(pos.x))
        } else {
            Quat::IDENTITY
        };
        for (i, (mat, mesh)) in pieces(&name, len, pos.x).into_iter().enumerate() {
            let key = format!("atlas/{name}/{index}/{i}");
            if world.resource::<Assets<Mesh>>().by_key(&key).is_none() {
                world
                    .resource_mut::<Assets<Mesh>>()
                    .insert_keyed(&key, mesh);
            }
            let m = materials::ensure(world, mat);
            let r = MeshRenderer::new(MeshRef::Asset(key), MaterialRef::Asset(m));
            world.spawn((
                Transform {
                    rotation: turn,
                    ..Default::default()
                },
                r,
                ChildOf(e),
            ));
        }
        world.entity_mut(e).insert(AtlasDressed);
    }
}
