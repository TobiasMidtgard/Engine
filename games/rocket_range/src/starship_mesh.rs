//! Starship's looks ([`rocket_range::starship::starship_design`]): Super Heavy's bare
//! stainless barrel with its weld rings, chines and four waffle grid fins, the vented
//! hot-staging ring and the 33 Raptor bells under their shield; the ship's stainless body
//! with black heat tiles over its windward half, the two forward and two aft flaps, its
//! three sea-level Raptors and three big Raptor Vacuum bells. And the launch mount with the
//! tower beside it, whose two arms close on the booster as it comes down between them.

use engine::prelude::*;
use engine::render::{MaterialRef, MeshRef};
use engine_vehicles::craft::mesh::materials::{self, Mat};
use engine_vehicles::craft::mesh::shapes::{
    annulus, orient, rbox, rbox_rot, revolve, revolve_arc, rod,
};
use engine_vehicles::models::aircraft::toolkit::{merged, transformed};
use engine_vehicles::rocket::{LandingGuidance, Rocket, RocketPart};
use rocket_range::starship::{Caught, site, vehicle};

/// A part already given its pieces.
#[derive(Component)]
pub struct StarshipDressed;

const SEG: usize = 96;
const TILE: u32 = 0x1b1c1f;
const R: f32 = vehicle::RADIUS_M;

/// A body of revolution about +Y, faces out.
fn shell(profile: &[(f32, f32)], crease: f32) -> Mesh {
    let mut m = revolve(profile, SEG, 0.0, crease);
    orient(&mut m, |p| Vec3::new(p.x, 0.0, p.z));
    m
}

/// The windward half of a body of revolution (the −Z side, where the tiles are).
fn windward(profile: &[(f32, f32)]) -> Mesh {
    let mut m = revolve_arc(
        profile,
        SEG / 2,
        0.0,
        60.0,
        0.0,
        std::f32::consts::PI,
        false,
    );
    orient(&mut m, |p| Vec3::new(p.x, 0.0, p.z));
    m
}

fn band(r: f32, y: f32, h: f32) -> Mesh {
    shell(&[(y - 0.5 * h, r), (y + 0.5 * h, r)], 60.0)
}

/// A Raptor bell from its throat at `top` to its exit at `bottom`, at `at` (x, z).
fn bell(at: Vec2, throat: f32, exit: f32, top: f32, bottom: f32) -> Mesh {
    let n = 10;
    let prof: Vec<(f32, f32)> = (0..=n)
        .map(|k| {
            let t = k as f32 / n as f32;
            (
                top + (bottom - top) * t,
                throat + (exit - throat) * t.powf(0.6),
            )
        })
        .collect();
    let mut m = revolve(&prof, 40, 0.0, 50.0);
    orient(&mut m, |p| Vec3::new(p.x, 0.0, p.z));
    transformed(m, Mat4::from_translation(Vec3::new(at.x, 0.0, at.y)))
}

/// Super Heavy's barrel (part frame, centred, `len` long).
fn booster(len: f32) -> Vec<(Mat, Mesh)> {
    let (lo, hi) = (-0.5 * len, 0.5 * len);
    let mut rings = Vec::new();
    // Weld rings every 1.8 m (the steel's ring height).
    let mut y = lo + 1.8;
    while y < hi - 0.5 {
        rings.push(band(R + 0.012, y, 0.06));
        y += 1.8;
    }
    // The chines and the raceway down the sides, and the methane downcomer's bulge.
    let mut kit = Vec::new();
    for a in [0.0f32, std::f32::consts::PI] {
        let d = Vec3::new(a.cos(), 0.0, -a.sin());
        kit.push(rbox(
            d * (R + 0.15),
            Vec3::new(0.18, 0.5 * len - 2.0, 0.18) * Vec3::new(1.0, 1.0, 1.0),
            0.05,
        ));
    }
    kit.push(rbox(
        Vec3::new(0.0, 0.0, R + 0.2),
        Vec3::new(0.35, 0.5 * len - 3.0, 0.2),
        0.06,
    ));
    vec![
        (Mat::Stainless, shell(&[(lo, R), (hi, R)], 60.0)),
        (Mat::Stainless, merged(rings)),
        (Mat::Gunmetal, merged(kit)),
    ]
}

/// The 33 Raptors under their heat shield, and the aft skirt (part frame −1.6 .. 1.6).
fn booster_raptors() -> Vec<(Mat, Mesh)> {
    let mut bells = Vec::new();
    let mut shrouds = Vec::new();
    let ring = |n: usize, r: f32, from: f32| -> Vec<Vec2> {
        (0..n)
            .map(|k| {
                let a = (from + 360.0 * k as f32 / n as f32).to_radians();
                Vec2::new(r * a.cos(), r * a.sin())
            })
            .collect()
    };
    let mut at = ring(3, 0.85, 90.0);
    at.extend(ring(10, 2.45, 0.0));
    let outer = ring(20, 3.85, 9.0);
    for p in at.iter().chain(outer.iter()) {
        bells.push(bell(*p, 0.25, 0.63, 0.2, -1.6));
    }
    // The outer 20 sit in shrouds that close round their tops.
    for p in &outer {
        shrouds.push(transformed(
            shell(&[(0.0, 0.62), (1.4, 0.62)], 40.0),
            Mat4::from_translation(Vec3::new(p.x, 0.0, p.y)),
        ));
    }
    let skirt = shell(&[(-0.2, R + 0.02), (1.6, R)], 60.0);
    let shield = annulus(0.2, 0.0, R, SEG, true);
    vec![
        (Mat::Copper, merged(bells)),
        (Mat::Soot, shield),
        (Mat::Gunmetal, merged(shrouds)),
        (Mat::Stainless, skirt),
    ]
}

/// Four grid fins near the top (part frame, centred).
fn grid_fins() -> Vec<(Mat, Mesh)> {
    let mut frame = Vec::new();
    let mut lattice = Vec::new();
    for k in 0..4 {
        let a = (45.0 + 90.0 * k as f32).to_radians();
        let out = Vec3::new(a.cos(), 0.0, -a.sin());
        let along = Vec3::new(-out.z, 0.0, out.x);
        let q = Quat::from_mat3(&Mat3::from_cols(along, Vec3::Y, -out));
        let c = out * (R + 2.2);
        let (w, h, t) = (2.0, 1.75, 0.35);
        // The fin's frame and a waffle of cells.
        frame.push(rbox_rot(c, Vec3::new(w, h, t), 0.05, q));
        for i in -4..=4 {
            let x = i as f32 * w / 4.5;
            lattice.push(rbox_rot(
                c + q * Vec3::new(x, 0.0, 0.0),
                Vec3::new(0.025, h * 0.98, t * 1.05),
                0.0,
                q * Quat::from_rotation_y(0.0),
            ));
            let yy = i as f32 * h / 4.5;
            lattice.push(rbox_rot(
                c + q * Vec3::new(0.0, yy, 0.0),
                Vec3::new(w * 0.98, 0.025, t * 1.05),
                0.0,
                q,
            ));
        }
        // The hinge housing on the barrel.
        lattice.push(rbox_rot(c - out * 2.0, Vec3::new(0.6, 0.9, 0.3), 0.1, q));
    }
    vec![
        (Mat::Gunmetal, merged(frame)),
        (Mat::Stainless, merged(lattice)),
    ]
}

/// The vented hot-staging ring (part frame, centred).
fn hot_stage(len: f32) -> Vec<(Mat, Mesh)> {
    let (lo, hi) = (-0.5 * len, 0.5 * len);
    let mut vents = Vec::new();
    for k in 0..24 {
        let a = (360.0 * k as f32 / 24.0).to_radians();
        let d = Vec3::new(a.cos(), 0.0, -a.sin());
        let along = Vec3::new(-d.z, 0.0, d.x);
        let q = Quat::from_mat3(&Mat3::from_cols(along, Vec3::Y, -d));
        vents.push(rbox_rot(
            d * (R + 0.02),
            Vec3::new(0.38, 0.5 * len - 0.2, 0.05),
            0.02,
            q,
        ));
    }
    vec![
        (Mat::Stainless, shell(&[(lo, R), (hi, R)], 60.0)),
        (Mat::Soot, merged(vents)),
    ]
}

/// The ship's barrel: stainless, black tiles over the windward half.
fn ship(len: f32) -> Vec<(Mat, Mesh)> {
    let (lo, hi) = (-0.5 * len, 0.5 * len);
    let mut rings = Vec::new();
    let mut y = lo + 1.8;
    while y < hi - 0.5 {
        rings.push(band(R + 0.008, y, 0.05));
        y += 1.8;
    }
    // Tile rows: the shield's edge zig-zags a little; seams every row.
    let tiles = windward(&[(lo - 3.6, R + 0.06), (hi, R + 0.06)]);
    let mut seams = Vec::new();
    let mut y = lo - 3.4;
    while y < hi {
        seams.push(revolve_arc(
            &[(y, R + 0.068), (y + 0.02, R + 0.068)],
            SEG / 2,
            0.0,
            60.0,
            0.0,
            std::f32::consts::PI,
            false,
        ));
        y += 0.36;
    }
    vec![
        (Mat::Stainless, shell(&[(lo - 3.6, R), (hi, R)], 60.0)),
        (Mat::Stainless, merged(rings)),
        (Mat::Satin(TILE), tiles),
        (Mat::Satin(0x2a2b2f), merged(seams)),
    ]
}

/// The ogive nose (part frame, centred), tiled on its windward side.
fn nose(len: f32) -> Vec<(Mat, Mesh)> {
    let lo = -0.5 * len;
    let n = 14;
    let prof: Vec<(f32, f32)> = (0..=n)
        .map(|k| {
            let t = k as f32 / n as f32;
            let r = R * (1.0 - t * t).sqrt().max(0.0) * (1.0 - 0.15 * t);
            (lo + len * t, r.max(0.05))
        })
        .collect();
    let tiled: Vec<(f32, f32)> = prof.iter().map(|&(y, r)| (y, r + 0.06)).collect();
    vec![
        (Mat::Stainless, shell(&prof, 40.0)),
        (Mat::Satin(TILE), windward(&tiled[..n - 1])),
    ]
}

/// A pair of flaps on the sides, a little to windward (part frame, centred): `len` along
/// the body, `span` out from it, tapered toward the top for the forward ones.
fn flaps(len: f32, span: f32, taper: f32) -> Vec<(Mat, Mesh)> {
    let mut steel = Vec::new();
    let mut tiles = Vec::new();
    for s in [1.0f32, -1.0] {
        // Root on the barrel 20° to windward of the side.
        let a = 20f32.to_radians();
        let root = Vec3::new(s * R * a.cos(), 0.0, -R * a.sin());
        let out = Vec3::new(s, 0.0, 0.0);
        // A trapezoid: full span at the bottom, `taper` of it at the top.
        let k = 6;
        for i in 0..k {
            let y0 = -0.5 * len + len * i as f32 / k as f32;
            let y1 = y0 + len / k as f32;
            let t = (i as f32 + 0.5) / k as f32;
            let w = span * (1.0 - (1.0 - taper) * t);
            let c = root + out * (0.5 * w) + Vec3::Y * (0.5 * (y0 + y1));
            steel.push(rbox(c, Vec3::new(0.5 * w, 0.5 * (y1 - y0), 0.12), 0.03));
            tiles.push(rbox(
                c - Vec3::Z * 0.13,
                Vec3::new(0.5 * w - 0.03, 0.5 * (y1 - y0) - 0.02, 0.03),
                0.01,
            ));
        }
        // The hinge fairing.
        steel.push(rod(
            root + Vec3::Y * (-0.5 * len),
            root + Vec3::Y * (0.5 * len),
            0.3,
            14,
        ));
    }
    vec![
        (Mat::Stainless, merged(steel)),
        (Mat::Satin(TILE), merged(tiles)),
    ]
}

/// The three sea-level Raptors and their skirt (part frame −1.6 .. 1.6).
fn ship_rsl() -> Vec<(Mat, Mesh)> {
    let mut bells = Vec::new();
    for k in 0..3 {
        let a = (90.0 + 120.0 * k as f32).to_radians();
        bells.push(bell(
            Vec2::new(1.15 * a.cos(), 1.15 * a.sin()),
            0.25,
            0.63,
            0.3,
            -1.6,
        ));
    }
    vec![
        (Mat::Copper, merged(bells)),
        (Mat::Soot, annulus(0.3, 0.0, 2.0, 48, true)),
    ]
}

/// The three Raptor Vacuums and the aft skirt round them (part frame −2 .. 2).
fn ship_rvac() -> Vec<(Mat, Mesh)> {
    let mut bells = Vec::new();
    let mut ext = Vec::new();
    for k in 0..3 {
        let a = (30.0 + 120.0 * k as f32).to_radians();
        let at = Vec2::new(3.1 * a.cos(), 3.1 * a.sin());
        bells.push(bell(at, 0.3, 0.8, 1.6, 0.2));
        ext.push(bell(at, 0.8, 1.15, 0.2, -2.0));
    }
    vec![
        (Mat::Copper, merged(bells)),
        (Mat::HotSteel, merged(ext)),
        (Mat::Soot, annulus(1.6, 0.0, R, SEG, true)),
        (Mat::Stainless, shell(&[(-0.6, R), (2.0, R)], 60.0)),
        (
            Mat::Satin(TILE),
            windward(&[(-0.6, R + 0.06), (2.0, R + 0.06)]),
        ),
    ]
}

fn pieces(name: &str, len: f32) -> Vec<(Mat, Mesh)> {
    match name {
        "booster" => booster(len),
        "raptors" => booster_raptors(),
        "gridfins" => grid_fins(),
        "hsr" => hot_stage(len),
        "ship" => ship(len),
        "nose" => nose(len),
        "fwdflap" => flaps(len, 3.4, 0.55),
        "aftflap" => flaps(len, 4.2, 0.8),
        "rsl" => ship_rsl(),
        "rvac" => ship_rvac(),
        _ => Vec::new(),
    }
}

fn spawn_piece(world: &mut World, key: String, mesh: Mesh, mat: Mat, parent: Entity) -> Entity {
    if world.resource::<Assets<Mesh>>().by_key(&key).is_none() {
        world
            .resource_mut::<Assets<Mesh>>()
            .insert_keyed(&key, mesh);
    }
    let m = materials::ensure(world, mat);
    let r = MeshRenderer::new(MeshRef::Asset(key), MaterialRef::Asset(m));
    world.spawn((Transform::default(), r, ChildOf(parent))).id()
}

/// Give every Starship part its pieces, once.
pub fn dress_starship(world: &mut World) {
    let mut todo: Vec<(Entity, String, u32, f32)> = Vec::new();
    {
        let mut q =
            world.query_filtered::<(Entity, &RocketPart, &ChildOf), Without<StarshipDressed>>();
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
            if let Some(name) = spec.catalog.strip_prefix("starship:") {
                todo.push((e, name.to_string(), index, spec.length_m));
            }
        }
    }
    if todo.is_empty()
        || !world.contains_resource::<Assets<Mesh>>()
        || !world.contains_resource::<Assets<StandardMaterial>>()
    {
        return;
    }
    for (e, name, index, len) in todo {
        for (i, (mat, mesh)) in pieces(&name, len).into_iter().enumerate() {
            spawn_piece(world, format!("starship/{name}/{index}/{i}"), mesh, mat, e);
        }
        world.entity_mut(e).insert(StarshipDressed);
    }
}

/// The tower's arms, swung by [`arms_motion`]: +1 the one on the east, −1 the west.
#[derive(Component, Debug, Clone, Copy)]
pub struct Chopstick(pub f32);

/// The launch mount and the tower with its arms, drawn (the bodies are
/// [`rocket_range::starship::spawn_tower`]'s).
pub fn spawn_tower_looks(world: &mut World) {
    if !world.contains_resource::<Assets<Mesh>>() {
        return;
    }
    let root = world
        .spawn((
            Transform::default(),
            Name::new("Starship tower"),
            rocket_range::starship::StarshipSite,
        ))
        .id();
    // The mount: six legs and the table ring with its clamps.
    let top = site::MOUNT_TOP_M as f32;
    let mut legs = Vec::new();
    for k in 0..6 {
        let a = (30.0 + 60.0 * k as f32).to_radians();
        let d = Vec3::new(a.cos(), 0.0, -a.sin());
        legs.push(rbox(
            d * 9.0 + Vec3::Y * (0.5 * top - 1.5),
            Vec3::new(1.2, 0.5 * top - 1.5, 1.2),
            0.1,
        ));
    }
    let table = merged([
        annulus(top, 4.6, 10.5, 72, false),
        annulus(top - 3.0, 4.6, 10.5, 72, true),
        {
            let mut m = revolve(&[(top - 3.0, 10.5), (top, 10.5)], 72, 0.0, 60.0);
            orient(&mut m, |p| Vec3::new(p.x, 0.0, p.z));
            m
        },
        {
            let mut m = revolve(&[(top - 3.0, 4.6), (top, 4.6)], 72, 0.0, 60.0);
            orient(&mut m, |p| -Vec3::new(p.x, 0.0, p.z));
            m
        },
    ]);
    spawn_piece(
        world,
        "starship/mount/legs".into(),
        merged(legs),
        Mat::Satin(0x9a9a96),
        root,
    );
    spawn_piece(
        world,
        "starship/mount/table".into(),
        table,
        Mat::Stainless,
        root,
    );
    // The tower: four corner columns, horizontal and diagonal bracing, every 6 m.
    let t = site::TOWER_AT.as_vec3();
    let h = site::TOWER_HEIGHT_M as f32;
    let s = site::TOWER_HALF_M - 0.4;
    let corners = [
        Vec3::new(-s, 0.0, -s),
        Vec3::new(s, 0.0, -s),
        Vec3::new(s, 0.0, s),
        Vec3::new(-s, 0.0, s),
    ];
    let mut steel = Vec::new();
    for c in corners {
        steel.push(rod(t + c, t + c + Vec3::Y * h, 0.55, 8));
    }
    let bay = 6.0;
    let mut y = 0.0;
    while y < h - 0.1 {
        for k in 0..4 {
            let (a, b) = (corners[k], corners[(k + 1) % 4]);
            steel.push(rod(t + a + Vec3::Y * y, t + b + Vec3::Y * y, 0.22, 6));
            let (lo, hi) = if (y / bay) as i32 % 2 == 0 {
                (a, b)
            } else {
                (b, a)
            };
            steel.push(rod(
                t + lo + Vec3::Y * y,
                t + hi + Vec3::Y * (y + bay).min(h),
                0.16,
                6,
            ));
        }
        y += bay;
    }
    steel.push(rbox(
        t + Vec3::Y * (h + 1.0),
        Vec3::new(s + 0.6, 1.0, s + 0.6),
        0.2,
    ));
    spawn_piece(
        world,
        "starship/tower/steel".into(),
        merged(steel),
        Mat::Satin(0x55575b),
        root,
    );
    // The arms' carriage at the catch height, and the two arms.
    let arms_y = site::ARMS_TOP_M as f32 - 1.2;
    let carriage = rbox(
        t + Vec3::new(0.0, arms_y, s + 1.6),
        Vec3::new(s + 1.0, 2.6, 1.4),
        0.2,
    );
    spawn_piece(
        world,
        "starship/tower/carriage".into(),
        carriage,
        Mat::Satin(0x3d3f43),
        root,
    );
    for side in [1.0f32, -1.0] {
        let pivot = t + Vec3::new(side * (s - 0.5), arms_y, s + 2.8);
        let arm = world
            .spawn((
                Transform::from_translation(pivot.as_dvec3()),
                Chopstick(side),
                ChildOf(root),
            ))
            .id();
        // Along +Z from the pivot, 36 m long, a box truss with a rail on top.
        let len = 36.0;
        let beam = merged([
            rbox(
                Vec3::new(0.0, 0.0, 0.5 * len),
                Vec3::new(0.8, 1.2, 0.5 * len),
                0.1,
            ),
            rbox(
                Vec3::new(-side * 0.9, 1.0, 0.5 * len),
                Vec3::new(0.25, 0.25, 0.5 * len - 1.0),
                0.05,
            ),
        ]);
        spawn_piece(
            world,
            format!("starship/tower/arm{side}"),
            beam,
            Mat::Satin(0x4a4c50),
            arm,
        );
    }
}

/// How far the arms stand open: they close as the booster's hardpoints come down to them,
/// and stay shut on it.
pub fn arms_motion(
    time: Res<Time>,
    boosters: Query<(&LandingGuidance, Has<Caught>)>,
    mut arms: Query<(&Chopstick, &mut Transform)>,
    mut open: Local<Option<f32>>,
) {
    let target = boosters
        .iter()
        .filter(|(l, _)| l.catch_pins_y.is_some())
        .map(|(l, caught)| {
            if caught {
                0.0
            } else {
                let h = l.track.last().map_or(1e9, |s| s.height_m);
                ((h - 5.0) / 60.0).clamp(0.0, 1.0) as f32
            }
        })
        .fold(1.0f32, f32::min);
    let now = open.get_or_insert(1.0);
    let step = time.delta_secs() * 0.25;
    *now += (target - *now).clamp(-step, step);
    // Closed: the arms parallel either side of the booster; open: swung 22° out.
    let angle = 22f32.to_radians() * *now;
    for (c, mut tf) in &mut arms {
        let q = Quat::from_rotation_y(c.0 * angle);
        if tf.rotation != q {
            tf.rotation = q;
        }
    }
}
