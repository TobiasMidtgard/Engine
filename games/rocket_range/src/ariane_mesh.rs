//! The Ariane 5 ECA's looks ([`rocket_range::webb::ariane_webb_design`]): the white
//! cryogenic core stage (EPC) with its cable tunnels and the Vulcain 2's long bell and
//! turbine exhaust under the aft skirt; the two P241 solid boosters with their segment
//! joints, nose cones, attach struts and big dark nozzles; the interstage skirt round the
//! ESC-A upper stage (its hydrogen tank, oxygen tank and HM7B); the equipment bay and the
//! payload adapter Webb sits on; and the long fairing's two halves. Pieces hang under each
//! part's entity, so they go with it when it is dropped.

use engine::prelude::*;
use engine::render::{MaterialRef, MeshRef};
use engine_vehicles::craft::mesh::materials::{self, Mat};
use engine_vehicles::craft::mesh::shapes::{
    annulus, moved, orient, rbox, revolve, revolve_arc, rod,
};
use engine_vehicles::models::aircraft::toolkit::{merged, transformed};
use engine_vehicles::rocket::{Rocket, RocketPart};
use rocket_range::webb::ariane;

/// A part already given its pieces.
#[derive(Component)]
pub struct ArianeDressed;

const SEG: usize = 80;
const WHITE: u32 = 0xeeece6;
/// The off-white of the core stage's insulation.
const CREAM: u32 = 0xe9e4d6;
const GREY: u32 = 0x8d8f92;
const DARK: u32 = 0x2a2b2e;
const R: f32 = ariane::RADIUS_M;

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

/// A rocket bell from its throat at `top` down to its exit at `bottom` (part frame), with
/// both its outside and its inside.
fn bell(throat: f32, exit: f32, top: f32, bottom: f32, seg: usize) -> (Mesh, Mesh) {
    let n = 14;
    let prof: Vec<(f32, f32)> = (0..=n)
        .map(|k| {
            let t = k as f32 / n as f32;
            (
                top + (bottom - top) * t,
                throat + (exit - throat) * t.powf(0.58),
            )
        })
        .collect();
    let mut out = revolve(&prof, seg, 0.0, 50.0);
    orient(&mut out, |p| Vec3::new(p.x, 0.0, p.z));
    let inner: Vec<(f32, f32)> = prof.iter().map(|&(y, r)| (y, r - 0.015)).collect();
    let mut inside = revolve(&inner, seg, 0.0, 50.0);
    orient(&mut inside, |p| -Vec3::new(p.x, 0.0, p.z));
    (out, inside)
}

/// The core stage's tanks (the part spans the tank, 3 m to 28.5 m up) and its aft skirt.
fn epc(len: f32) -> Vec<(Mat, Mesh)> {
    let (lo, hi) = (-0.5 * len, 0.5 * len);
    let skirt_lo = lo - 3.0;
    let mut out = vec![(Mat::Satin(CREAM), shell(&[(lo, R), (hi, R)], 60.0))];
    // The aft skirt round the engine bay, white, and its foot ring.
    out.push((
        Mat::Satin(WHITE),
        shell(&[(skirt_lo + 0.25, R * 1.004), (lo, R * 1.004)], 60.0),
    ));
    out.push((
        Mat::Aluminium,
        merged([
            shell(&[(skirt_lo, R * 1.01), (skirt_lo + 0.25, R * 1.01)], 60.0),
            band(R * 1.006, lo, 0.12),
            band(R * 1.006, hi - 0.06, 0.12),
        ]),
    ));
    // The weld lines of the tank barrels, and the common bulkhead's ring (oxygen below,
    // hydrogen above).
    let mut welds = Vec::new();
    for k in 1..9 {
        welds.push(band(R * 1.002, lo + len * k as f32 / 9.0, 0.035));
    }
    welds.push(band(R * 1.003, lo + 0.27 * len, 0.18));
    out.push((Mat::Satin(0xcfcabd), merged(welds)));
    // Two cable tunnels down the sides between the boosters, and the oxygen feed line's
    // fairing over the lower tank.
    let mut tunnels = Vec::new();
    for s in [-1.0f32, 1.0] {
        tunnels.push(rbox(
            Vec3::new(0.0, 0.0, s * (R + 0.07)),
            Vec3::new(0.2, 0.5 * len - 0.5, 0.08),
            0.05,
        ));
    }
    let a = 35f32.to_radians();
    let d = Vec3::new(a.cos(), 0.0, a.sin());
    tunnels.push(rod(
        d * (R + 0.1) + Vec3::Y * (skirt_lo + 0.4),
        d * (R + 0.1) + Vec3::Y * (lo + 0.27 * len),
        0.16,
        16,
    ));
    out.push((Mat::Satin(WHITE), merged(tunnels)));
    // The heat shield across the skirt's foot, round the nozzle.
    out.push((
        Mat::Satin(DARK),
        annulus(skirt_lo + 0.05, 1.25, R, SEG, true),
    ));
    // The lower booster attach points: a strong beam each side under the skirt's top.
    let mut beams = Vec::new();
    for s in [-1.0f32, 1.0] {
        beams.push(rbox(
            Vec3::new(s * (R + 0.08), skirt_lo + 2.2, 0.0),
            Vec3::new(0.12, 0.35, 0.6),
            0.04,
        ));
    }
    out.push((Mat::Gunmetal, merged(beams)));
    out
}

/// The Vulcain 2 (part frame −1.5 .. 1.5, the stage's foot at −1.5): its 2.1 m bell, regen
/// tubes on top and the dump-cooled skirt below, the turbopumps, and the turbine exhaust
/// pipe beside the bell.
fn vulcain() -> Vec<(Mat, Mesh)> {
    let (top, bottom) = (1.0, -2.4);
    let split = 0.15;
    let (up_out, up_in) = bell(0.27, 0.62, top, split, 64);
    let (lo_out, lo_in) = {
        let n = 12;
        let prof: Vec<(f32, f32)> = (0..=n)
            .map(|k| {
                let t = k as f32 / n as f32;
                (
                    split + (bottom - split) * t,
                    0.62 + (1.05 - 0.62) * t.powf(0.8),
                )
            })
            .collect();
        let mut o = revolve(&prof, 64, 0.0, 50.0);
        orient(&mut o, |p| Vec3::new(p.x, 0.0, p.z));
        let inner: Vec<(f32, f32)> = prof.iter().map(|&(y, r)| (y, r - 0.015)).collect();
        let mut i = revolve(&inner, 64, 0.0, 50.0);
        orient(&mut i, |p| -Vec3::new(p.x, 0.0, p.z));
        (o, i)
    };
    let mut pumps = vec![
        shell(&[(top, 0.3), (top + 0.3, 0.36), (top + 0.5, 0.28)], 40.0),
        rbox(
            Vec3::new(0.55, top + 0.25, 0.1),
            Vec3::new(0.22, 0.3, 0.22),
            0.06,
        ),
        rbox(
            Vec3::new(-0.5, top + 0.2, -0.15),
            Vec3::new(0.2, 0.28, 0.2),
            0.06,
        ),
        rod(Vec3::Y * (top + 0.4), Vec3::Y * 1.5, 0.22, 16),
    ];
    // Feed lines from the pumps to the chamber's manifold.
    pumps.push(rod(
        Vec3::new(0.55, top + 0.05, 0.1),
        Vec3::new(0.3, top - 0.05, 0.0),
        0.07,
        10,
    ));
    // The turbine exhaust: down the bell's side and out at an angle near its foot.
    let ex = [
        Vec3::new(0.55, top, 0.25),
        Vec3::new(0.75, split, 0.3),
        Vec3::new(1.12, -1.6, 0.34),
    ];
    let exhaust = merged([
        rod(ex[0], ex[1], 0.1, 14),
        rod(ex[1], ex[2], 0.12, 14),
        moved(
            shell(&[(-1.75, 0.0), (-1.75, 0.16), (-1.6, 0.13)], 40.0),
            Vec3::new(1.12, 0.0, 0.34),
        ),
    ]);
    vec![
        (Mat::Copper, up_out),
        (Mat::Soot, merged([up_in, lo_in])),
        (Mat::HotSteel, lo_out),
        (Mat::Gunmetal, merged(pumps)),
        (Mat::Niobium, exhaust),
        (
            Mat::Aluminium,
            merged([band(0.64, split, 0.08), band(1.06, bottom + 0.04, 0.08)]),
        ),
    ]
}

/// A solid booster (part frame: 31.6 m, centre at 0), drawn with +X away from the core.
fn eap() -> Vec<(Mat, Mesh)> {
    let r = ariane::EAP_RADIUS_M;
    let (lo, hi) = (-0.5 * ariane::EAP_HEIGHT_M, 0.5 * ariane::EAP_HEIGHT_M);
    let cone = 5.2;
    let mut prof = vec![(lo, 1.85), (lo + 0.5, 1.8), (lo + 3.4, r), (hi - cone, r)];
    for k in 1..=10 {
        let t = k as f32 / 10.0;
        prof.push((
            hi - cone + cone * t,
            r * (1.0 - t.powf(1.35)).max(0.0).powf(0.62).max(0.12),
        ));
    }
    prof.push((hi, 0.0));
    let body = shell(&prof, 25.0);
    // Segment joints (three motor segments; the front one small), and the skirt's ring.
    let mut joints = vec![
        band(r * 1.008, hi - cone - 3.4, 0.22),
        band(r * 1.008, hi - cone - 13.0, 0.22),
        band(r * 1.008, lo + 3.4, 0.18),
        band(1.86, lo + 0.25, 0.5),
    ];
    // The nose's black tip and the separation motors' housings round its foot.
    let tip = shell(
        &[(hi - 0.9, r * 0.2), (hi - 0.2, r * 0.07), (hi, 0.0)],
        30.0,
    );
    for k in 0..4 {
        let a = (45.0 + 90.0 * k as f32).to_radians();
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        joints.push(rbox(
            d * (r + 0.06) + Vec3::Y * (hi - cone + 0.8),
            Vec3::new(0.14, 0.6, 0.14),
            0.05,
        ));
        joints.push(rbox(
            d * (1.72) + Vec3::Y * (lo + 0.9),
            Vec3::new(0.14, 0.5, 0.14),
            0.05,
        ));
    }
    // The cable tunnel on the outboard side.
    let tunnel = rbox(
        Vec3::new(r + 0.07, 0.5 * (lo + 3.4 + hi - cone), 0.0),
        Vec3::new(0.08, 0.5 * (hi - cone - lo - 3.4) - 0.2, 0.18),
        0.04,
    );
    // The big flexible nozzle, mostly out under the skirt.
    let (noz_out, noz_in) = bell(0.45, 1.45, lo + 1.2, lo - 1.9, 64);
    // Lower attach struts to the core (in toward −X) and the forward attach's fitting.
    let gap = ariane::RADIUS_M + r + 0.35 - ariane::RADIUS_M - r;
    let mut struts = Vec::new();
    let y = 3.0 - 0.5 * ariane::EAP_HEIGHT_M;
    for z in [-0.55f32, 0.55] {
        struts.push(rod(
            Vec3::new(-r + 0.05, y, z),
            Vec3::new(-r - gap - 0.05, y + 0.25, 0.0),
            0.07,
            10,
        ));
    }
    struts.push(rbox(
        Vec3::new(-r - 0.05, 22.0 - 0.5 * ariane::EAP_HEIGHT_M, 0.0),
        Vec3::new(0.12, 0.4, 0.45),
        0.04,
    ));
    vec![
        (Mat::Satin(WHITE), body),
        (Mat::Satin(0xc9c6bf), merged(joints)),
        (Mat::Satin(DARK), tip),
        (Mat::Satin(WHITE), tunnel),
        (Mat::Ablator, noz_out),
        (Mat::Soot, noz_in),
        (Mat::Gunmetal, merged(struts)),
    ]
}

/// The forward attach beam between core and booster (the part sits 0.2 m out from the
/// core's skin; +X away from the core).
fn eap_attach() -> Vec<(Mat, Mesh)> {
    vec![(
        Mat::Gunmetal,
        merged([
            rbox(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.2, 0.22, 0.32), 0.04),
            rod(
                Vec3::new(-0.2, -0.6, 0.0),
                Vec3::new(0.15, 0.0, 0.0),
                0.06,
                10,
            ),
        ]),
    )]
}

/// The interstage skirt (part frame −1 .. 1; drawn up to 2.7 so it hides the upper stage's
/// oxygen tank and engine until the core stage goes).
fn interstage() -> Vec<(Mat, Mesh)> {
    let (lo, hi) = (-1.0, 2.7);
    let mut out = vec![(Mat::Satin(WHITE), shell(&[(lo, R), (hi, R)], 60.0))];
    out.push((
        Mat::Satin(GREY),
        merged([
            band(R * 1.004, hi - 0.08, 0.16),
            band(R * 1.004, lo + 0.06, 0.12),
        ]),
    ));
    // Stringers inside, and the core stage's forward dome under it.
    let mut inside = Vec::new();
    for k in 0..24 {
        let a = k as f32 / 24.0 * std::f32::consts::TAU;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        inside.push(rbox(
            d * (R - 0.06) + Vec3::Y * 0.85,
            Vec3::new(0.03, 1.8, 0.03),
            0.01,
        ));
    }
    let mut inner = revolve(&[(lo, R - 0.02), (hi, R - 0.02)], SEG, 0.0, 60.0);
    orient(&mut inner, |p| -Vec3::new(p.x, 0.0, p.z));
    out.push((Mat::Satin(0xb9b6ae), merged([merged(inside), inner])));
    out.push((
        Mat::Satin(CREAM),
        shell(
            &[(lo + 0.02, R - 0.05), (lo + 0.6, 2.2), (lo + 0.95, 0.0)],
            30.0,
        ),
    ));
    out
}

/// The ESC-A (part frame −2.35 .. 2.35): its hydrogen tank under insulation on top, the
/// oxygen tank under it on a strut cone.
fn esc() -> Vec<(Mat, Mesh)> {
    let (lo, hi) = (-2.35, 2.35);
    let tank_lo = lo + 1.8;
    let r = R - 0.04;
    let mut tank = vec![(tank_lo, r), (hi - 0.1, r), (hi, r * 0.97)];
    // The aft dome bulging down inside the oxygen tank's ring.
    let mut dome = Vec::new();
    for k in 0..=8 {
        let t = k as f32 / 8.0;
        let a = t * std::f32::consts::FRAC_PI_2;
        dome.push((tank_lo - 0.9 * a.sin(), r * a.cos().max(0.0)));
    }
    tank.dedup();
    let mut out = vec![(Mat::Satin(0xe6e1d3), shell(&tank, 40.0))];
    out.push((Mat::Satin(0xd8d2c2), shell(&dome, 40.0)));
    let mut rings = Vec::new();
    for k in 0..4 {
        rings.push(band(r * 1.004, tank_lo + 0.15 + 0.85 * k as f32, 0.05));
    }
    out.push((Mat::Aluminium, merged(rings)));
    // The oxygen tank: an ellipsoid under the hydrogen tank, held on a cone of struts.
    let (cy, rr, hh) = (lo + 0.95, 1.35, 0.6);
    let lox: Vec<(f32, f32)> = (0..=12)
        .map(|k| {
            let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * k as f32 / 12.0;
            (cy + hh * a.sin(), rr * a.cos().max(0.0))
        })
        .collect();
    out.push((Mat::Aluminium, shell(&lox, 40.0)));
    let mut struts = Vec::new();
    for k in 0..12 {
        let a = k as f32 / 12.0 * std::f32::consts::TAU;
        let b = a + std::f32::consts::TAU / 24.0;
        let foot = Vec3::new(rr * 0.9 * a.cos(), cy, rr * 0.9 * a.sin());
        let head = Vec3::new(r * 0.97 * b.cos(), tank_lo, r * 0.97 * b.sin());
        struts.push(rod(foot, head, 0.035, 6));
    }
    out.push((Mat::Gunmetal, merged(struts)));
    out
}

/// The HM7B (part frame −1 .. 1): chamber and pumps on top of a 1 m bell.
fn hm7b() -> Vec<(Mat, Mesh)> {
    let (o, i) = bell(0.09, 0.495, 0.6, -1.25, 48);
    vec![
        (Mat::Copper, o),
        (Mat::Soot, i),
        (
            Mat::Gunmetal,
            merged([
                shell(&[(0.6, 0.12), (0.75, 0.16), (0.95, 0.1)], 40.0),
                rbox(Vec3::new(0.25, 0.8, 0.0), Vec3::new(0.1, 0.16, 0.1), 0.03),
                rbox(
                    Vec3::new(-0.22, 0.78, 0.1),
                    Vec3::new(0.09, 0.14, 0.09),
                    0.03,
                ),
            ]),
        ),
    ]
}

/// The equipment bay (part frame −0.78 .. 0.78): a short ring with the guidance boxes
/// inside, and the cone up to Webb's 1.6 m separation ring.
fn veb() -> Vec<(Mat, Mesh)> {
    let (lo, hi) = (-0.78, 0.78);
    let ring_hi = lo + 0.42;
    let mut boxes = Vec::new();
    for k in 0..10 {
        let a = k as f32 / 10.0 * std::f32::consts::TAU;
        let d = Vec3::new(a.cos(), 0.0, a.sin());
        boxes.push(rbox(
            d * (R - 0.35) + Vec3::Y * (lo + 0.22),
            Vec3::new(0.18, 0.15, 0.22),
            0.03,
        ));
    }
    vec![
        (
            Mat::Satin(DARK),
            shell(&[(lo, R - 0.03), (ring_hi, R - 0.03)], 60.0),
        ),
        (Mat::Aluminium, annulus(ring_hi, 2.15, R - 0.03, SEG, false)),
        (Mat::Gunmetal, merged(boxes)),
        (
            Mat::Carbon,
            shell(&[(ring_hi, 2.15), (hi - 0.06, 0.84), (hi, 0.82)], 40.0),
        ),
        (Mat::Aluminium, band(0.83, hi - 0.03, 0.06)),
    ]
}

/// One fairing half (`side` ±1 along X), drawn round the rocket's axis: the part's own
/// position is `side × 1.35` off it.
fn fairing(side: f32, len: f32) -> Vec<(Mat, Mesh)> {
    let (lo, hi) = (-0.5 * len, 0.5 * len);
    let r = R;
    let nose = 6.4;
    let barrel_top = hi - nose;
    let mut prof = vec![(lo, r), (barrel_top, r)];
    for k in 1..=12 {
        let t = k as f32 / 12.0;
        let y = barrel_top + (nose - 0.25) * t;
        prof.push((y, r * (1.0 - t.powf(1.75)).max(0.0).sqrt().max(0.32)));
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
        .map(|&(y, r)| (y, (r - 0.06).max(0.0)))
        .collect();
    let mut inner = revolve_arc(&inside, SEG, 0.0, 25.0, a0, a1, true);
    orient(&mut inner, |p| -Vec3::new(p.x, 0.0, p.z));
    // The split line's rails, the ring joint low on the barrel, and the vents.
    let mut rails = Vec::new();
    for a in [a0, a1] {
        let d = Vec3::new(a.cos(), 0.0, -a.sin());
        rails.push(rod(
            d * (r - 0.03) + Vec3::Y * lo,
            d * (r - 0.03) + Vec3::Y * barrel_top,
            0.045,
            6,
        ));
    }
    rails.push(revolve_arc(
        &[(lo + 0.02, r + 0.008), (lo + 0.16, r + 0.008)],
        SEG,
        0.0,
        60.0,
        a0,
        a1,
        false,
    ));
    rails.push(revolve_arc(
        &[(lo + 5.0, r + 0.006), (lo + 5.08, r + 0.006)],
        SEG,
        0.0,
        60.0,
        a0,
        a1,
        false,
    ));
    vec![
        (Mat::Satin(WHITE), transformed(outer, back)),
        (Mat::Satin(0xd6d3cb), transformed(inner, back)),
        (Mat::Satin(0xb3b0a8), transformed(merged(rails), back)),
    ]
}

/// A part's pieces by its catalogue name (and its own length and place).
fn pieces(name: &str, len: f32, x: f32) -> Vec<(Mat, Mesh)> {
    match name {
        "epc" => epc(len),
        "vulcain" => vulcain(),
        "eap" => eap(),
        "eapsep" => eap_attach(),
        "isa" => interstage(),
        "esc" => esc(),
        "hm7b" => hm7b(),
        "veb" => veb(),
        "fairing" => fairing(x.signum(), len),
        _ => Vec::new(),
    }
}

/// Give every Ariane part its pieces, once.
pub fn dress_ariane(world: &mut World) {
    let mut todo: Vec<(Entity, String, u32, f32, Vec3)> = Vec::new();
    {
        let mut q =
            world.query_filtered::<(Entity, &RocketPart, &ChildOf), Without<ArianeDressed>>();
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
            if let Some(name) = spec.catalog.strip_prefix("ariane:") {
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
        // The boosters and their attach beams turn their pieces to where they sit (+X out).
        let turn = if name == "eap" || name == "eapsep" {
            Quat::from_rotation_y(-pos.z.atan2(pos.x))
        } else {
            Quat::IDENTITY
        };
        for (i, (mat, mesh)) in pieces(&name, len, pos.x).into_iter().enumerate() {
            let key = format!("ariane/{name}/{index}/{i}");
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
        world.entity_mut(e).insert(ArianeDressed);
    }
}
