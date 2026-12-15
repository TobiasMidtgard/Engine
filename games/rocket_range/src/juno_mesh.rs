//! Juno's looks ([`rocket_range::juno::juno_parts`]): the hexagonal bus under black
//! blankets with its gold-wrapped underside and the Leros-1b's nozzle, the titanium radiation
//! vault on its deck, the 2.5 m high-gain antenna on top, and three solar wings, 2.65 m wide
//! and nearly 9 m long, folded against the bus for launch and unfolded after separation
//! (the first wing ends in the magnetometer boom instead of a fourth panel). Pieces hang
//! under each part's entity.

use engine::prelude::*;
use engine::render::{MaterialRef, MeshRef};
use engine_space::SpaceClock;
use engine_vehicles::craft::mesh::materials::{self, Mat};
use engine_vehicles::craft::mesh::shapes::{orient, rbox, revolve, rod};
use engine_vehicles::models::aircraft::toolkit::merged;
use engine_vehicles::rocket::{Rocket, RocketPart};
use rocket_range::juno::{JunoTrip, juno_parts, part, spacecraft, wing_angle};

/// A part already given its pieces.
#[derive(Component)]
pub struct JunoDressed;

/// A solar wing panel (wing, panel from the root; the boom wing's last is the boom).
#[derive(Component, Clone, Copy)]
pub struct JunoPanel {
    pub wing: usize,
    pub panel: usize,
}

const BLANKET: u32 = 0x18191b;
const WHITE: u32 = 0xe6e4de;
/// One panel's length along the wing, m, and the gap at each hinge.
const PANEL_L: f32 = 2.15;
const GAP: f32 = 0.06;

/// A body of revolution about +Y with `seg` sides, faces out.
fn shell(profile: &[(f32, f32)], seg: usize, crease: f32) -> Mesh {
    let mut m = revolve(profile, seg, 0.0, crease);
    orient(&mut m, |p| Vec3::new(p.x, p.y, p.z));
    m
}

fn bus() -> Vec<(Mat, Mesh)> {
    let h = 0.5 * spacecraft::BUS_HEIGHT_M;
    let r = 0.5 * spacecraft::BUS_ACROSS_M;
    // Hexagonal: six sides, corners at 0°, 60°, … (faces at 30°, 90°, …).
    let sides = shell(&[(-h, 0.0), (-h, r), (h, r), (h, 0.0)], 6, 20.0);
    let mut out = vec![(Mat::Satin(BLANKET), sides)];
    // The underside under gold blankets, a little proud, and the deck's edge frame.
    out.push((
        Mat::Gold,
        shell(
            &[(-h - 0.06, 0.0), (-h - 0.06, r * 0.97), (-h, r * 0.97)],
            6,
            20.0,
        ),
    ));
    let mut frame = Vec::new();
    for k in 0..6 {
        let a = (60.0 * k as f32).to_radians();
        let c = Vec3::new(r * a.cos(), 0.0, r * a.sin());
        frame.push(rod(c - Vec3::Y * h, c + Vec3::Y * h, 0.035, 8));
    }
    out.push((Mat::Aluminium, merged(frame)));
    // Radiator louvres on the faces between the wings.
    let mut louvres = Vec::new();
    for k in 0..3 {
        let a = (30.0 + 120.0 * k as f32).to_radians();
        let n = Vec3::new(a.cos(), 0.0, a.sin());
        let t = Vec3::new(-a.sin(), 0.0, a.cos());
        let ap = r * 30f32.to_radians().cos();
        for j in 0..6 {
            let y = -0.55 + 0.22 * j as f32;
            let c = n * (ap + 0.012) + Vec3::Y * y;
            let half = t * 0.55 + Vec3::Y * 0.08 + n * 0.01;
            louvres.push(rbox(c, half.abs(), 0.01));
        }
    }
    out.push((Mat::Chrome, merged(louvres)));
    out
}

fn vault() -> Vec<(Mat, Mesh)> {
    vec![
        (
            Mat::Alloy,
            rbox(Vec3::ZERO, Vec3::new(0.62, 0.38, 0.62), 0.03),
        ),
        // The deck under it, and the antenna's mast.
        (
            Mat::Satin(0x7d7f82),
            shell(
                &[(-0.4, 0.0), (-0.4, 1.5), (-0.36, 1.5), (-0.36, 0.0)],
                6,
                20.0,
            ),
        ),
        (
            Mat::Aluminium,
            rod(Vec3::Y * 0.38, Vec3::Y * 0.65, 0.12, 12),
        ),
    ]
}

fn hga() -> Vec<(Mat, Mesh)> {
    // A 2.5 m paraboloid facing +Y, its rim 0.35 m above its vertex.
    let n = 12;
    let prof: Vec<(f32, f32)> = (0..=n)
        .map(|k| {
            let r = 1.25 * k as f32 / n as f32;
            (-0.2 + 0.35 * (r / 1.25).powi(2), r)
        })
        .collect();
    let mut back = prof.clone();
    back.reverse();
    let back: Vec<(f32, f32)> = back.iter().map(|&(y, r)| (y - 0.03, r)).collect();
    let mut dish = shell(&prof, 64, 40.0);
    orient(&mut dish, |_| Vec3::Y);
    let mut under = shell(&back, 64, 40.0);
    orient(&mut under, |_| -Vec3::Y);
    let mut struts = Vec::new();
    for k in 0..3 {
        let a = (90.0 + 120.0 * k as f32).to_radians();
        let foot = Vec3::new(1.0 * a.cos(), 0.04, 1.0 * a.sin());
        struts.push(rod(foot, Vec3::Y * 0.95, 0.02, 6));
    }
    vec![
        (Mat::Gloss(WHITE), dish),
        (Mat::Satin(0xbdbab2), under),
        (Mat::Aluminium, merged(struts)),
        (
            Mat::Gold,
            shell(
                &[(0.85, 0.0), (0.85, 0.11), (1.05, 0.08), (1.05, 0.0)],
                16,
                30.0,
            ),
        ),
    ]
}

fn leros() -> Vec<(Mat, Mesh)> {
    let prof: Vec<(f32, f32)> = (0..=8)
        .map(|k| {
            let t = k as f32 / 8.0;
            (0.12 - 0.34 * t, 0.035 + 0.075 * t.powf(0.6))
        })
        .collect();
    vec![
        (Mat::Niobium, shell(&prof, 32, 50.0)),
        (
            Mat::Gold,
            shell(
                &[(0.12, 0.0), (0.12, 0.2), (0.2, 0.2), (0.2, 0.0)],
                16,
                30.0,
            ),
        ),
    ]
}

/// One panel in its own frame: from its root hinge at the origin out along +X, the cells on
/// +Y, 2.65 m across along Z.
fn panel() -> Vec<(Mat, Mesh)> {
    let w = 0.5 * spacecraft::WING_WIDTH_M;
    let c = Vec3::new(0.5 * PANEL_L, 0.0, 0.0);
    let mut frame = Vec::new();
    for z in [-w, w] {
        frame.push(rod(
            Vec3::new(0.0, 0.0, z),
            Vec3::new(PANEL_L, 0.0, z),
            0.02,
            6,
        ));
    }
    for x in [0.0, PANEL_L] {
        frame.push(rod(Vec3::new(x, 0.0, -w), Vec3::new(x, 0.0, w), 0.02, 6));
    }
    vec![
        (
            Mat::Solar,
            rbox(
                c + Vec3::Y * 0.012,
                Vec3::new(0.5 * PANEL_L - 0.03, 0.008, w - 0.03),
                0.004,
            ),
        ),
        (
            Mat::Satin(0xd9d6cc),
            rbox(
                c - Vec3::Y * 0.008,
                Vec3::new(0.5 * PANEL_L, 0.012, w),
                0.006,
            ),
        ),
        (Mat::Aluminium, merged(frame)),
    ]
}

/// The magnetometer boom: a truss with the two sensor benches (cubes) along it.
fn boom() -> Vec<(Mat, Mesh)> {
    let w = 0.45f32;
    let len = 1.9f32;
    let mut truss = Vec::new();
    for z in [-w, w] {
        for y in [-0.12, 0.12] {
            truss.push(rod(
                Vec3::new(0.0, y, z),
                Vec3::new(len, y, z * 0.5),
                0.018,
                6,
            ));
        }
    }
    for k in 0..5 {
        let x = len * k as f32 / 4.0;
        let zz = w * (1.0 - 0.5 * k as f32 / 4.0);
        truss.push(rod(
            Vec3::new(x, -0.12, -zz),
            Vec3::new(x, 0.12, zz),
            0.012,
            6,
        ));
    }
    vec![
        (Mat::Carbon, merged(truss)),
        (
            Mat::Satin(BLANKET),
            merged([
                rbox(Vec3::new(1.1, 0.0, 0.0), Vec3::splat(0.17), 0.02),
                rbox(Vec3::new(1.85, 0.0, 0.0), Vec3::splat(0.2), 0.02),
            ]),
        ),
        (
            Mat::Gold,
            rbox(
                Vec3::new(1.85, 0.21, 0.0),
                Vec3::new(0.12, 0.02, 0.12),
                0.01,
            ),
        ),
    ]
}

fn pieces(name: &str) -> Vec<(Mat, Mesh)> {
    match name {
        "bus" => bus(),
        "vault" => vault(),
        "hga" => hga(),
        "leros" => leros(),
        "sep" => vec![(
            Mat::Aluminium,
            shell(
                &[(-0.05, 0.78), (0.05, 0.78), (0.05, 0.7), (-0.05, 0.7)],
                48,
                60.0,
            ),
        )],
        _ => Vec::new(),
    }
}

/// Where wing `k`'s root hinge sits from the wing part's own place, in the wing's frame
/// (X out from the bus, Y up, Z across).
fn hinge_from_part(k: usize) -> Vec3 {
    let parts = juno_parts();
    let bus = parts
        .iter()
        .find(|p| p.part == part::BUS)
        .map(|p| p.position);
    let wing = parts
        .iter()
        .find(|p| p.part == part::WINGS[k])
        .map(|p| p.position);
    let (Some(bus), Some(wing)) = (bus, wing) else {
        return Vec3::ZERO;
    };
    let a = wing_angle(k);
    let out = Vec3::new(a.cos(), 0.0, a.sin());
    let apothem = 0.5 * spacecraft::BUS_ACROSS_M * 30f32.to_radians().cos();
    let hinge = bus + out * (apothem + 0.05) + Vec3::Y * (0.1 - 0.5 * spacecraft::BUS_HEIGHT_M);
    let d = hinge - wing;
    Vec3::new(d.dot(out), d.y, 0.0)
}

/// Gives every Juno part its pieces, once.
pub fn dress_juno(world: &mut World) {
    let mut todo: Vec<(Entity, String, u32)> = Vec::new();
    {
        let mut q = world.query_filtered::<(Entity, &RocketPart, &ChildOf), Without<JunoDressed>>();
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
            if let Some(name) = spec.catalog.strip_prefix("juno:") {
                todo.push((e, name.to_string(), index));
            }
        }
    }
    if todo.is_empty()
        || !world.contains_resource::<Assets<Mesh>>()
        || !world.contains_resource::<Assets<StandardMaterial>>()
    {
        return;
    }
    for (e, name, index) in todo {
        let spawn = |world: &mut World, key: String, mat: Mat, mesh: Mesh| -> Entity {
            if world.resource::<Assets<Mesh>>().by_key(&key).is_none() {
                world
                    .resource_mut::<Assets<Mesh>>()
                    .insert_keyed(&key, mesh);
            }
            let mat = materials::ensure(world, mat);
            let r = MeshRenderer::new(MeshRef::Asset(key), MaterialRef::Asset(mat));
            world.spawn((Transform::default(), r, ChildOf(e))).id()
        };
        if name == "wing" {
            let k = part::WINGS.iter().position(|&w| w == index).unwrap_or(0);
            let n = 4;
            for i in 0..n {
                let looks = if k == 0 && i == n - 1 {
                    boom()
                } else {
                    panel()
                };
                let kind = if k == 0 && i == n - 1 {
                    "boom"
                } else {
                    "panel"
                };
                for (j, (mat, mesh)) in looks.into_iter().enumerate() {
                    let child = spawn(world, format!("juno/{kind}/{j}"), mat, mesh);
                    world
                        .entity_mut(child)
                        .insert(JunoPanel { wing: k, panel: i });
                }
            }
        } else {
            for (i, (mat, mesh)) in pieces(&name).into_iter().enumerate() {
                spawn(world, format!("juno/{name}/{i}"), mat, mesh);
            }
        }
        world.entity_mut(e).insert(JunoDressed);
    }
}

/// How far the wings are out (0 folded, 1 flat): with a trip, from its "solar arrays out"
/// over a minute and a half; flown by hand, out once off the Centaur.
fn unfolded(rocket: &Rocket, trip: Option<&JunoTrip>, t: f64) -> f32 {
    // The design keeps every part after a split; the parts still on this rocket are listed
    // in `parts`.
    let on_centaur = rocket
        .design
        .slot(rocket_range::mars_trip::part::CENTAUR)
        .is_some_and(|i| rocket.parts.contains(&i));
    if on_centaur {
        return 0.0;
    }
    match trip {
        Some(m) => m
            .since("solar arrays out", t)
            .map_or(0.0, |s| (s / 90.0).clamp(0.0, 1.0) as f32),
        None => 1.0,
    }
}

/// Unfolds the wings: the root swings out from standing up along the bus's side, then the
/// panels open out of their zig-zag.
pub fn juno_motion(
    clock: Res<SpaceClock>,
    rockets: Query<(&Rocket, Option<&JunoTrip>)>,
    parts: Query<&ChildOf, With<RocketPart>>,
    mut panels: Query<(&ChildOf, &JunoPanel, &mut Transform)>,
) {
    for (part_of, p, mut tf) in &mut panels {
        let Some((rocket, trip)) = parts
            .get(part_of.parent())
            .ok()
            .and_then(|b| rockets.get(b.parent()).ok())
        else {
            continue;
        };
        let u = unfolded(rocket, trip, clock.seconds);
        let ease = |x: f32| {
            let x = x.clamp(0.0, 1.0);
            x * x * (3.0 - 2.0 * x)
        };
        let root = ease(u / 0.35);
        let open = ease((u - 0.35) / 0.65);
        // In the wing's frame: X out, Y up; angles about Z (up from out).
        let alpha = std::f32::consts::FRAC_PI_2 * (1.0 - root);
        let fold = std::f32::consts::PI * (1.0 - open);
        let mut at = hinge_from_part(p.wing);
        let mut dir = alpha;
        for i in 0..p.panel {
            let d = if i % 2 == 0 { alpha } else { alpha + fold };
            at += Vec3::new(d.cos(), d.sin(), 0.0) * (PANEL_L + GAP);
            dir = if (i + 1) % 2 == 0 {
                alpha
            } else {
                alpha + fold
            };
        }
        // Folded panels stack a few centimetres apart.
        let stack = Vec3::new(-dir.sin(), dir.cos(), 0.0) * (0.05 * p.panel as f32 * (1.0 - open));
        let a = wing_angle(p.wing);
        // The wing's frame in the part's: X along the wing's direction round the bus.
        let turn = Quat::from_rotation_y(-a);
        let local = Quat::from_rotation_z(dir);
        let new = Transform {
            translation: (turn * (at + stack)).as_dvec3(),
            rotation: turn * local,
            ..Default::default()
        };
        if *tf != new {
            *tf = new;
        }
    }
}
