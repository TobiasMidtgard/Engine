//! James Webb's looks ([`rocket_range::webb::webb_parts`]) and its unfolding. The whole
//! observatory hangs under the bus part, in Webb's own axes (+Y from the separation ring
//! through the bus on the Sun side to the telescope; the sunshield's long axis along Z,
//! the telescope looking along +Z):
//!
//! - the bus under dark blankets with its white radiators, the separation ring and the
//!   course-correction thrusters; the solar array (five panels, cells on the Sun side) and
//!   the high-gain antenna on its boom under the bus;
//! - the sunshield: the forward and aft pallets carrying the folded membranes under white
//!   covers, the two mid-booms, and the five kite-shaped layers, 21.2 × 14.2 m, purple on
//!   the Sun side and silver above, spreading wider toward their edges; the momentum flap at
//!   the aft end;
//! - the telescope on its tower: the 6.5 m primary of 18 gold hexagons (1.32 m flat to flat)
//!   on the black backplane, its two three-segment wings, the secondary mirror on its three
//!   struts, the aft optics in the middle, and the instrument module behind with its
//!   radiator.
//!
//! On the launcher it is all folded: the pallets stand up fore and aft of the telescope,
//! the wings are folded back, the secondary's struts are folded up and the tower is down.
//! After separation each deployment Webb made unfolds in its turn, from the trip's marks
//! ([`rocket_range::webb::flight::DEPLOY`]).

use std::collections::HashMap;

use engine::prelude::*;
use engine::render::{MaterialRef, MeshRef, Vertex};
use engine_space::SpaceClock;
use engine_vehicles::craft::mesh::materials::{self, Mat};
use engine_vehicles::craft::mesh::shapes::{moved, orient, placed, rbox, revolve, rod};
use engine_vehicles::models::aircraft::toolkit::{merged, transformed};
use engine_vehicles::rocket::{Rocket, RocketPart};
use rocket_range::webb::{WebbTrip, apart, spacecraft};

/// A part already given its pieces.
#[derive(Component)]
pub struct WebbDressed;

/// A moving piece of Webb (a group of meshes turned or stretched as it unfolds).
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub enum WebbMove {
    /// Solar array panel `i` from the bus.
    ArrayPanel(usize),
    Antenna,
    Pallet {
        fore: bool,
    },
    /// The folded membranes on a pallet (they thin out as the booms draw them out).
    Bundle,
    Cover,
    Flap,
    Boom {
        side: i8,
    },
    /// All five layers: narrow until the booms are out, close together until tensioned.
    Shield,
    /// The layers' slack or tight look.
    Membrane {
        slack: bool,
    },
    /// Everything the tower lifts.
    Telescope,
    Wing {
        port: bool,
    },
    Secondary,
    UpperStrut,
    Radiator,
}

/// How each paint looks: the craft materials, plus the mirror's polished gold and the
/// sunshield's aluminised and silicon-coated Kapton.
#[derive(Clone, Copy)]
enum Paint {
    M(Mat),
    Mirror,
    Silver,
    SunSide,
}

// ------------------------------------------------------------------ dimensions (Webb frame)

const BUS_MID: f32 = spacecraft::BUS_BOTTOM_M + 0.5 * spacecraft::BUS_HEIGHT_M;
const BUS_TOP: f32 = spacecraft::BUS_BOTTOM_M + spacecraft::BUS_HEIGHT_M;
/// The sunshield's core (the pallets' hinges), m up.
const CORE_Y: f32 = 1.9;
const PALLET_Z: f32 = 1.75;
const PALLET_L: f32 = 8.85;
const PALLET_HALF_W: f32 = 1.55;
/// The membranes' base, a little over the core.
const SHIELD_Y: f32 = 1.95;
const SHIELD_HALF_L: f32 = 0.5 * spacecraft::SUNSHIELD_LONG_M;
const SHIELD_HALF_W: f32 = 0.5 * spacecraft::SUNSHIELD_WIDE_M;
/// The short straight ends at the pallets' spreader bars, half width.
const END_HALF_W: f32 = 2.2;
/// Where along Z the mid-booms reach out.
const TIP_Z: f32 = 0.4;
/// The tower's lift (1.22 m) and the primary's centre and vertex, folded.
const TOWER_RISE: f32 = 1.22;
const MIRROR_C: f32 = 5.3;
const MIRROR_Z: f32 = 0.2;
/// The primary's focal length, m.
const FOCAL: f32 = 7.8;
const SEG_FLAT: f32 = spacecraft::SEGMENT_FLAT_M;
/// Column spacing (flat-topped hexagons in columns) and corner radius.
const COL: f32 = SEG_FLAT * 0.866_025_4;
const HEX_R: f32 = SEG_FLAT * 0.577_350_3;
/// The wings' hinge lines, between the centre section and the outer columns.
const WING_X: f32 = 1.5 * COL;
/// The secondary's struts: their lower hinges and the arm out to the mirror (unfolded).
const SECONDARY_HINGE: Vec3 = Vec3::new(0.0, MIRROR_C - 2.2, MIRROR_Z + 0.5);
const SECONDARY_ARM: Vec3 = Vec3::new(0.0, 2.2, 6.9);
/// The upper strut's foot, over the primary's top.
const UPPER_FOOT: Vec3 = Vec3::new(0.0, MIRROR_C + 3.42, MIRROR_Z + 0.3);
const ARRAY_PANELS: usize = 5;
const ARRAY_L: f32 = 1.15;
const ARRAY_HINGE: Vec3 = Vec3::new(0.0, 0.32, -1.53);

const BLANKET: u32 = 0x232427;

// ------------------------------------------------------------------ materials

fn paint_key(world: &mut World, p: Paint) -> String {
    let (key, m) = match p {
        Paint::M(m) => return materials::ensure(world, m),
        Paint::Mirror => (
            "webb/mirror",
            StandardMaterial {
                base_color: [1.0, 0.766, 0.336, 1.0],
                metallic: 1.0,
                // Polished, but the Sun's glint off a mirror-smooth lobe would be millions of
                // times the lit surfaces and wash the whole picture out with bloom.
                perceptual_roughness: 0.28,
                ..Default::default()
            },
        ),
        Paint::Silver => (
            "webb/silver",
            StandardMaterial {
                base_color: [0.9, 0.9, 0.93, 1.0],
                metallic: 1.0,
                // Aluminised Kapton is crinkled: 21 m of it near-specular glares the frame white.
                perceptual_roughness: 0.4,
                ..Default::default()
            },
        ),
        Paint::SunSide => (
            "webb/sunside",
            StandardMaterial {
                base_color: [0.82, 0.55, 0.86, 1.0],
                metallic: 1.0,
                perceptual_roughness: 0.44,
                ..Default::default()
            },
        ),
    };
    world
        .resource_mut::<Assets<StandardMaterial>>()
        .get_or_insert_keyed(key, || m);
    key.to_string()
}

// ------------------------------------------------------------------ shapes

/// A body of revolution about +Y with `seg` sides, faces out.
fn shell(profile: &[(f32, f32)], seg: usize, crease: f32) -> Mesh {
    let mut m = revolve(profile, seg, 0.0, crease);
    orient(&mut m, |p| Vec3::new(p.x, 0.0, p.z));
    m
}

/// A flat disc of `seg` sides at height `y` facing +Y (or −Y).
fn disc(r: f32, y: f32, seg: usize, up: bool) -> Mesh {
    let mut m = revolve(&[(y, r), (y, 0.0)], seg, 0.0, 89.0);
    orient(&mut m, |_| if up { Vec3::Y } else { -Vec3::Y });
    m
}

/// A hexagonal mirror segment facing +Z, corners along ±X: (face, sides and back).
fn hexagon(r: f32, depth: f32) -> (Mesh, Mesh) {
    let face = disc(r, 0.0, 6, true);
    let sides = shell(&[(-depth, r), (0.0, r)], 6, 10.0);
    let back = disc(r * 0.98, -depth, 6, false);
    let turn = Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
    (
        transformed(face, turn),
        transformed(merged([sides, back]), turn),
    )
}

/// A primary segment at `(dx, dy)` from the mirror's centre, on the paraboloid, moved by
/// `shift`: its gold face and its beryllium sides and back.
fn segment(dx: f32, dy: f32, shift: Vec3) -> (Mesh, Mesh) {
    let (face, rest) = hexagon(HEX_R - 0.014, 0.09);
    let n = Vec3::new(-dx / (2.0 * FOCAL), -dy / (2.0 * FOCAL), 1.0).normalize();
    let q = Quat::from_rotation_arc(Vec3::Z, n);
    let at = Vec3::new(dx, dy, (dx * dx + dy * dy) / (4.0 * FOCAL)) + shift;
    (placed(face, q, at), placed(rest, q, at))
}

/// The segments' places from the mirror's centre, by column (−2 ..= 2; the wings are ±2).
fn segments(col: i32) -> Vec<(f32, f32)> {
    let rows: &[f32] = match col.abs() {
        0 => &[-2.0, -1.0, 1.0, 2.0],
        1 => &[-1.5, -0.5, 0.5, 1.5],
        _ => &[-1.0, 0.0, 1.0],
    };
    rows.iter()
        .map(|&r| (col as f32 * COL, r * SEG_FLAT))
        .collect()
}

/// The sunshield's half width at `z` along its length (full size): a stretched hexagon from
/// the short ends at the pallets' tips to the mid-booms' points.
fn half_width(z: f32) -> f32 {
    if z >= TIP_Z {
        SHIELD_HALF_W + (END_HALF_W - SHIELD_HALF_W) * (z - TIP_Z) / (SHIELD_HALF_L - TIP_Z)
    } else {
        SHIELD_HALF_W + (END_HALF_W - SHIELD_HALF_W) * (TIP_Z - z) / (SHIELD_HALF_L + TIP_Z)
    }
}

/// Sunshield layer `k` (0 on the Sun side … 4), one face (`top` or the underside), tight or
/// slack: the layers spread apart toward the edges, a few centimetres in the middle and some
/// 30 cm at the rim, rippled lightly when tight and in long pleats from their folds when slack.
fn layer(k: usize, slack: bool, top: bool) -> Mesh {
    let s = 1.0 - 0.012 * k as f32;
    let (nz, nx) = (84usize, 56usize);
    let kf = k as f32;
    let at = |i: usize, j: usize| -> Vec3 {
        let z = SHIELD_HALF_L * s * (2.0 * j as f32 / nz as f32 - 1.0);
        let w = half_width(z / s) * s;
        let x = w * (2.0 * i as f32 / nx as f32 - 1.0);
        let rho = ((x / (SHIELD_HALF_W * s)).powi(2) + (z / (SHIELD_HALF_L * s)).powi(2))
            .sqrt()
            .min(1.0);
        let edge = (1.0 - (x.abs() / w.max(0.1))).min(1.0 - (z.abs() / (SHIELD_HALF_L * s)));
        let calm = (edge * 6.0).clamp(0.15, 1.0);
        let ripple = if slack {
            0.09 * (x * std::f32::consts::PI / 0.55 + kf).sin()
                * (0.55 + 0.45 * (0.45 * z + kf).sin())
                + 0.03 * (1.7 * z + x + kf).sin()
        } else {
            0.011 * (1.9 * x + 0.6 * z + kf).sin() * (1.1 * z - 0.5 * x + 2.0 * kf).sin()
                + 0.005 * (4.3 * x - 2.9 * z + kf).sin() * (0.3 + rho)
        };
        let y = kf * (0.05 + 0.24 * rho * rho) + ripple * calm;
        Vec3::new(x, y, z)
    };
    let mut pos = Vec::with_capacity((nz + 1) * (nx + 1));
    for j in 0..=nz {
        for i in 0..=nx {
            pos.push(at(i, j));
        }
    }
    let idx = |i: usize, j: usize| j * (nx + 1) + i;
    let mut verts = Vec::with_capacity(pos.len());
    for j in 0..=nz {
        for i in 0..=nx {
            let dx = pos[idx(i.min(nx - 1) + 1, j)] - pos[idx(i.saturating_sub(1), j)];
            let dz = pos[idx(i, j.min(nz - 1) + 1)] - pos[idx(i, j.saturating_sub(1))];
            let mut n = dz.cross(dx).normalize_or(Vec3::Y);
            if !top {
                n = -n;
            }
            let p = pos[idx(i, j)];
            verts.push(Vertex::new(p, n, Vec2::new(p.x * 0.5, p.z * 0.5)));
        }
    }
    let mut tris = Vec::with_capacity(nx * nz * 6);
    for j in 0..nz {
        for i in 0..nx {
            let a = idx(i, j) as u32;
            let b = idx(i + 1, j) as u32;
            let c = idx(i + 1, j + 1) as u32;
            let d = idx(i, j + 1) as u32;
            if top {
                tris.extend_from_slice(&[a, d, c, a, c, b]);
            } else {
                tris.extend_from_slice(&[a, c, d, a, b, c]);
            }
        }
    }
    Mesh::new(verts, tris)
}

// ------------------------------------------------------------------ pieces

fn bus() -> Vec<(Paint, Mesh)> {
    let h = 0.5 * spacecraft::BUS_HEIGHT_M;
    let w = 0.5 * spacecraft::BUS_ACROSS_M;
    let c = Vec3::Y * BUS_MID;
    let mut frame = Vec::new();
    for (x, z) in [(-w, -w), (-w, w), (w, -w), (w, w)] {
        frame.push(rod(
            c + Vec3::new(x, -h, z),
            c + Vec3::new(x, h, z),
            0.035,
            8,
        ));
    }
    let mut radiators = Vec::new();
    for s in [-1.0f32, 1.0] {
        for k in 0..3 {
            let z = -0.9 + 0.9 * k as f32;
            radiators.push(rbox(
                c + Vec3::new(s * (w + 0.012), 0.05, z),
                Vec3::new(0.01, 0.52, 0.4),
                0.01,
            ));
        }
    }
    // The star trackers' baffles, the thrusters' bells (pushing +Y, so pointing down) and the
    // separation ring under the bus.
    let mut trackers = Vec::new();
    for s in [-1.0f32, 1.0] {
        trackers.push(rod(
            Vec3::new(s * 0.7, BUS_TOP, -w + 0.3),
            Vec3::new(s * 0.85, BUS_TOP + 0.28, -w + 0.1),
            0.09,
            16,
        ));
    }
    let mut bells = Vec::new();
    for (x, z) in [(0.6f32, 0.6f32), (-0.6, -0.6), (0.6, -0.6), (-0.6, 0.6)] {
        bells.push(moved(
            shell(&[(0.0, 0.03), (-0.12, 0.06), (-0.2, 0.08)], 16, 40.0),
            Vec3::new(x, spacecraft::BUS_BOTTOM_M, z),
        ));
    }
    vec![
        (
            Paint::M(Mat::Satin(BLANKET)),
            rbox(c, Vec3::new(w, h, w), 0.03),
        ),
        (Paint::M(Mat::Aluminium), merged(frame)),
        (Paint::M(Mat::Satin(0xdcdbd6)), merged(radiators)),
        (Paint::M(Mat::Satin(0x111214)), merged(trackers)),
        (Paint::M(Mat::Niobium), merged(bells)),
        (
            Paint::M(Mat::Aluminium),
            merged([
                shell(
                    &[(0.0, 0.82), (0.1, 0.82), (spacecraft::BUS_BOTTOM_M, 0.7)],
                    48,
                    40.0,
                ),
                // The sunshield's core deck over the bus, and the tower's lower tube.
                rod(
                    Vec3::Y * (BUS_TOP - 0.05),
                    Vec3::Y * (CORE_Y + 0.05),
                    0.3,
                    20,
                ),
            ]),
        ),
        (
            Paint::M(Mat::Satin(0x77797d)),
            rbox(
                Vec3::Y * (CORE_Y - 0.12),
                Vec3::new(PALLET_HALF_W + 0.1, 0.1, PALLET_Z),
                0.03,
            ),
        ),
    ]
}

/// One solar array panel from its hinge out along −Z, cells on the Sun side (−Y).
fn array_panel() -> Vec<(Paint, Mesh)> {
    let c = Vec3::new(0.0, 0.0, -0.5 * ARRAY_L);
    vec![
        (
            Paint::M(Mat::Solar),
            rbox(
                c - Vec3::Y * 0.014,
                Vec3::new(0.72, 0.005, 0.5 * ARRAY_L - 0.03),
                0.003,
            ),
        ),
        (
            Paint::M(Mat::Satin(0xd9d6cc)),
            rbox(c, Vec3::new(0.75, 0.01, 0.5 * ARRAY_L), 0.005),
        ),
        (
            Paint::M(Mat::Aluminium),
            merged([
                rod(
                    Vec3::new(-0.75, 0.0, 0.0),
                    Vec3::new(0.75, 0.0, 0.0),
                    0.018,
                    6,
                ),
                rod(
                    Vec3::new(-0.75, 0.0, -ARRAY_L),
                    Vec3::new(0.75, 0.0, -ARRAY_L),
                    0.018,
                    6,
                ),
            ]),
        ),
    ]
}

/// The high-gain antenna: its boom down from the hinge and the 0.6 m dish facing −Y.
fn antenna() -> Vec<(Paint, Mesh)> {
    let n = 10;
    let prof: Vec<(f32, f32)> = (0..=n)
        .map(|k| {
            let r = 0.3 * k as f32 / n as f32;
            (-1.0 - 0.09 * (r / 0.3).powi(2), r)
        })
        .collect();
    let mut dish = shell(&prof, 40, 40.0);
    orient(&mut dish, |_| -Vec3::Y);
    let back: Vec<(f32, f32)> = prof.iter().rev().map(|&(y, r)| (y + 0.02, r)).collect();
    let mut under = shell(&back, 40, 40.0);
    orient(&mut under, |_| Vec3::Y);
    vec![
        (
            Paint::M(Mat::Carbon),
            rod(Vec3::ZERO, Vec3::new(0.0, -0.92, 0.0), 0.04, 10),
        ),
        (
            Paint::M(Mat::Gunmetal),
            rbox(
                Vec3::new(0.0, -0.94, 0.0),
                Vec3::new(0.08, 0.06, 0.08),
                0.02,
            ),
        ),
        (Paint::M(Mat::Gloss(0xf2f1ec)), dish),
        (Paint::M(Mat::Satin(0xbdbab2)), under),
    ]
}

/// A pallet's frame from its hinge out along `sz` Z (±1), the membranes resting on +Y.
fn pallet(sz: f32) -> Vec<(Paint, Mesh)> {
    let w = PALLET_HALF_W;
    let mut truss = Vec::new();
    for x in [-w, w] {
        truss.push(rod(
            Vec3::new(x, 0.03, sz * 0.05),
            Vec3::new(x, 0.03, sz * PALLET_L),
            0.06,
            10,
        ));
    }
    let n = 6;
    for k in 0..=n {
        let z = sz * PALLET_L * k as f32 / n as f32;
        truss.push(rod(Vec3::new(-w, 0.0, z), Vec3::new(w, 0.0, z), 0.035, 8));
        if k < n {
            let z1 = sz * PALLET_L * (k + 1) as f32 / n as f32;
            let (a, b) = if k % 2 == 0 { (-w, w) } else { (w, -w) };
            truss.push(rod(
                Vec3::new(a, -0.02, z),
                Vec3::new(b, -0.02, z1),
                0.025,
                6,
            ));
        }
    }
    // The spreader bar across the tip, its pulleys, and the hinge fittings.
    let tip = sz * PALLET_L;
    let mut metal = vec![rod(
        Vec3::new(-END_HALF_W, 0.06, tip),
        Vec3::new(END_HALF_W, 0.06, tip),
        0.05,
        10,
    )];
    for x in [-END_HALF_W, END_HALF_W] {
        metal.push(rbox(Vec3::new(x, 0.06, tip), Vec3::splat(0.09), 0.02));
    }
    for x in [-w, w] {
        metal.push(rbox(
            Vec3::new(x, 0.0, 0.0),
            Vec3::new(0.12, 0.1, 0.12),
            0.03,
        ));
    }
    vec![
        (Paint::M(Mat::Carbon), merged(truss)),
        (Paint::M(Mat::Aluminium), merged(metal)),
    ]
}

/// The membranes folded on a pallet (`sz` ±1).
fn bundle(sz: f32) -> Vec<(Paint, Mesh)> {
    let half = 0.5 * PALLET_L - 0.3;
    let mut folds = Vec::new();
    for k in 0..5 {
        folds.push(rbox(
            Vec3::new(0.0, 0.1 + 0.055 * k as f32, sz * (half + 0.25)),
            Vec3::new(1.42 - 0.03 * k as f32, 0.024, half - 0.04 * k as f32),
            0.02,
        ));
    }
    vec![
        (Paint::SunSide, folds.remove(0)),
        (Paint::Silver, merged(folds)),
    ]
}

/// The white cover over a pallet's membranes.
fn cover(sz: f32) -> Vec<(Paint, Mesh)> {
    let half = 0.5 * PALLET_L - 0.2;
    vec![(
        Paint::M(Mat::Fabric(0xefeee8)),
        rbox(
            Vec3::new(0.0, 0.24, sz * (half + 0.2)),
            Vec3::new(1.5, 0.18, half),
            0.08,
        ),
    )]
}

/// The momentum flap from its hinge out along −Z: a trapezoid of Kapton on a frame.
fn flap() -> Vec<(Paint, Mesh)> {
    let (l, w0, w1) = (1.6, 1.3, 0.8);
    let corners = [
        Vec3::new(-w0, 0.0, 0.0),
        Vec3::new(w0, 0.0, 0.0),
        Vec3::new(w1, 0.0, -l),
        Vec3::new(-w1, 0.0, -l),
    ];
    let mut frame = Vec::new();
    for i in 0..4 {
        frame.push(rod(corners[i], corners[(i + 1) % 4], 0.025, 6));
    }
    let face = |up: bool| {
        let n = if up { Vec3::Y } else { -Vec3::Y };
        let v: Vec<Vertex> = corners
            .iter()
            .map(|&p| Vertex::new(p, n, Vec2::new(p.x, p.z)))
            .collect();
        let idx = if up {
            vec![0, 3, 2, 0, 2, 1]
        } else {
            vec![0, 2, 3, 0, 1, 2]
        };
        Mesh::new(v, idx)
    };
    vec![
        (Paint::M(Mat::Carbon), merged(frame)),
        (Paint::Silver, face(true)),
        (Paint::SunSide, face(false)),
    ]
}

/// A mid-boom out along `side` X: three telescoping tubes and the tip fitting.
fn boom(side: f32) -> Vec<(Paint, Mesh)> {
    let len = SHIELD_HALF_W - 1.0;
    let x = |f: f32| Vec3::new(side * len * f, 0.0, 0.0);
    vec![
        (
            Paint::M(Mat::Carbon),
            merged([
                rod(x(0.0), x(0.4), 0.075, 12),
                rod(x(0.38), x(0.72), 0.06, 12),
                rod(x(0.7), x(1.0), 0.045, 12),
            ]),
        ),
        (
            Paint::M(Mat::Aluminium),
            rbox(x(1.0), Vec3::new(0.08, 0.08, 0.12), 0.02),
        ),
    ]
}

/// The telescope's fixed parts in the tower's frame: the centre section's twelve segments,
/// the backplane, the aft optics, the instrument module and the tower's upper tube.
fn telescope() -> Vec<(Paint, Mesh)> {
    let shift = Vec3::new(0.0, MIRROR_C, MIRROR_Z);
    let (mut faces, mut backs) = (Vec::new(), Vec::new());
    for col in -1..=1 {
        for (dx, dy) in segments(col) {
            let (f, b) = segment(dx, dy, shift);
            faces.push(f);
            backs.push(b);
        }
    }
    let c = Vec3::new(0.0, MIRROR_C, MIRROR_Z - 0.32);
    let mut truss = vec![rbox(c, Vec3::new(1.95, 3.1, 0.1), 0.03)];
    // The backplane's struts down to the tower's head, and its frame behind the plate.
    let base = Vec3::new(0.0, MIRROR_C - 3.45, -0.45);
    for (x, z) in [(-0.9f32, -1.2f32), (0.9, -1.2), (-0.9, 0.2), (0.9, 0.2)] {
        truss.push(rod(
            Vec3::new(x, base.y, z),
            Vec3::new(x * 1.6, MIRROR_C - 2.6, MIRROR_Z - 0.4),
            0.05,
            8,
        ));
    }
    for k in 0..4 {
        let y = MIRROR_C - 2.4 + 1.6 * k as f32;
        truss.push(rod(
            Vec3::new(-1.8, y, MIRROR_Z - 0.45),
            Vec3::new(1.8, y, MIRROR_Z - 0.45),
            0.04,
            8,
        ));
    }
    truss.push(rbox(base, Vec3::new(1.0, 0.08, 0.95), 0.03));
    let isim = Vec3::new(0.0, MIRROR_C - 1.3, -0.75);
    vec![
        (Paint::Mirror, merged(faces)),
        (Paint::M(Mat::Satin(0x56585b)), merged(backs)),
        (Paint::M(Mat::Carbon), merged(truss)),
        // The aft optics' black box through the central hole.
        (
            Paint::M(Mat::Satin(0x0f1012)),
            merged([
                rbox(
                    Vec3::new(0.0, MIRROR_C, MIRROR_Z + 0.4),
                    Vec3::new(0.26, 0.36, 0.45),
                    0.03,
                ),
                rbox(isim, Vec3::new(0.85, 1.05, 0.45), 0.03),
            ]),
        ),
        // The instrument module's radiators on top, silver.
        (
            Paint::Silver,
            merged([
                rbox(
                    isim + Vec3::new(0.0, 1.08, 0.0),
                    Vec3::new(0.8, 0.02, 0.42),
                    0.01,
                ),
                rbox(
                    isim + Vec3::new(0.87, 0.2, 0.0),
                    Vec3::new(0.02, 0.6, 0.38),
                    0.01,
                ),
                rbox(
                    isim + Vec3::new(-0.87, 0.2, 0.0),
                    Vec3::new(0.02, 0.6, 0.38),
                    0.01,
                ),
            ]),
        ),
        (
            Paint::M(Mat::Aluminium),
            rod(Vec3::Y * (base.y - 1.3), Vec3::Y * base.y, 0.2, 20),
        ),
    ]
}

/// A mirror wing in its hinge's frame (unfolded): three segments and their backplane.
fn wing(port: bool) -> Vec<(Paint, Mesh)> {
    let s = if port { -1.0 } else { 1.0 };
    let hinge = Vec3::new(s * WING_X, MIRROR_C, MIRROR_Z - 0.05);
    let shift = Vec3::new(0.0, MIRROR_C, MIRROR_Z) - hinge;
    let (mut faces, mut backs) = (Vec::new(), Vec::new());
    for (dx, dy) in segments(if port { -2 } else { 2 }) {
        let (f, b) = segment(dx, dy, shift);
        faces.push(f);
        backs.push(b);
    }
    let plate = Vec3::new(s * 2.0 * COL, MIRROR_C, MIRROR_Z - 0.32) - hinge;
    vec![
        (Paint::Mirror, merged(faces)),
        (Paint::M(Mat::Satin(0x56585b)), merged(backs)),
        (
            Paint::M(Mat::Carbon),
            merged([
                rbox(plate, Vec3::new(0.6, 1.95, 0.1), 0.03),
                rod(
                    Vec3::new(0.0, -1.9, -0.3),
                    Vec3::new(0.0, 1.9, -0.3),
                    0.06,
                    10,
                ),
            ]),
        ),
    ]
}

/// The secondary mirror on its two lower struts, in the hinges' frame (unfolded).
fn secondary() -> Vec<(Paint, Mesh)> {
    let s = SECONDARY_ARM;
    let (face, rest) = hexagon(0.5 * spacecraft::SECONDARY_M, 0.08);
    // Facing back at the primary (−Z).
    let back = Quat::from_rotation_y(std::f32::consts::PI);
    let mut struts = Vec::new();
    for x in [-1.9f32, 1.9] {
        struts.push(rod(Vec3::new(x, 0.0, 0.0), s + Vec3::Z * 0.2, 0.05, 10));
    }
    vec![
        (Paint::Mirror, placed(face, back, s)),
        (
            Paint::M(Mat::Satin(0x111214)),
            merged([
                placed(rest, back, s),
                rod(s + Vec3::Z * 0.05, s + Vec3::Z * 0.35, 0.3, 6),
            ]),
        ),
        (Paint::M(Mat::Carbon), merged(struts)),
        (
            Paint::M(Mat::Aluminium),
            merged([
                rbox(Vec3::new(-1.9, 0.0, 0.0), Vec3::splat(0.1), 0.02),
                rbox(Vec3::new(1.9, 0.0, 0.0), Vec3::splat(0.1), 0.02),
            ]),
        ),
    ]
}

/// The upper strut: a unit length up +Y, stretched between its foot and the secondary.
fn upper_strut() -> Vec<(Paint, Mesh)> {
    vec![(Paint::M(Mat::Carbon), rod(Vec3::ZERO, Vec3::Y, 0.045, 10))]
}

/// The instrument module's deployable radiator, hanging from its hinge (folded flat).
fn radiator() -> Vec<(Paint, Mesh)> {
    vec![
        (
            Paint::M(Mat::Satin(0xe3e2de)),
            rbox(Vec3::new(0.0, -0.5, 0.0), Vec3::new(0.6, 0.5, 0.02), 0.01),
        ),
        (
            Paint::M(Mat::Aluminium),
            rod(Vec3::new(-0.6, 0.0, 0.0), Vec3::new(0.6, 0.0, 0.0), 0.02, 6),
        ),
    ]
}

// ------------------------------------------------------------------ dressing

fn draw(world: &mut World, parent: Entity, name: &str, pieces: Vec<(Paint, Mesh)>) {
    for (i, (paint, mesh)) in pieces.into_iter().enumerate() {
        let key = format!("webb/{name}/{i}");
        if world.resource::<Assets<Mesh>>().by_key(&key).is_none() {
            world
                .resource_mut::<Assets<Mesh>>()
                .insert_keyed(&key, mesh);
        }
        let m = paint_key(world, paint);
        let r = MeshRenderer::new(MeshRef::Asset(key), MaterialRef::Asset(m));
        world.spawn((Transform::default(), r, ChildOf(parent)));
    }
}

fn group(world: &mut World, parent: Entity, at: Vec3, mv: Option<WebbMove>) -> Entity {
    let mut e = world.spawn((
        Transform {
            translation: at.as_dvec3(),
            ..Default::default()
        },
        ChildOf(parent),
    ));
    if let Some(m) = mv {
        e.insert(m);
    }
    e.id()
}

/// Builds the whole observatory under the bus part `bus`.
fn build(world: &mut World, bus: Entity) {
    let root = group(world, bus, Vec3::new(0.0, -BUS_MID, 0.0), None);
    draw(world, root, "bus", self::bus());
    for i in 0..ARRAY_PANELS {
        let g = group(world, root, ARRAY_HINGE, Some(WebbMove::ArrayPanel(i)));
        draw(world, g, "array", array_panel());
    }
    let g = group(
        world,
        root,
        Vec3::new(1.05, spacecraft::BUS_BOTTOM_M - 0.05, 0.3),
        Some(WebbMove::Antenna),
    );
    draw(world, g, "antenna", antenna());
    for fore in [true, false] {
        let sz = if fore { 1.0 } else { -1.0 };
        let tag = if fore { "fore" } else { "aft" };
        let p = group(
            world,
            root,
            Vec3::new(0.0, CORE_Y, sz * PALLET_Z),
            Some(WebbMove::Pallet { fore }),
        );
        draw(world, p, &format!("pallet/{tag}"), pallet(sz));
        let b = group(world, p, Vec3::ZERO, Some(WebbMove::Bundle));
        draw(world, b, &format!("bundle/{tag}"), bundle(sz));
        let c = group(world, p, Vec3::ZERO, Some(WebbMove::Cover));
        draw(world, c, &format!("cover/{tag}"), cover(sz));
        if !fore {
            let f = group(
                world,
                p,
                Vec3::new(0.0, 0.48, -PALLET_L),
                Some(WebbMove::Flap),
            );
            draw(world, f, "flap", flap());
        }
    }
    for side in [-1i8, 1] {
        let g = group(
            world,
            root,
            Vec3::new(side as f32 * 1.0, SHIELD_Y + 0.05, TIP_Z),
            Some(WebbMove::Boom { side }),
        );
        draw(world, g, &format!("boom/{side}"), boom(side as f32));
    }
    let shield = group(
        world,
        root,
        Vec3::new(0.0, SHIELD_Y, 0.0),
        Some(WebbMove::Shield),
    );
    for slack in [false, true] {
        let g = group(
            world,
            shield,
            Vec3::ZERO,
            Some(WebbMove::Membrane { slack }),
        );
        let tag = if slack { "slack" } else { "tight" };
        let mut pieces = Vec::new();
        for k in 0..5 {
            pieces.push((Paint::Silver, layer(k, slack, true)));
            let under = if k < 2 { Paint::SunSide } else { Paint::Silver };
            pieces.push((under, layer(k, slack, false)));
        }
        draw(world, g, &format!("layers/{tag}"), pieces);
    }
    let ote = group(world, root, Vec3::ZERO, Some(WebbMove::Telescope));
    draw(world, ote, "telescope", telescope());
    for port in [true, false] {
        let s = if port { -1.0 } else { 1.0 };
        let g = group(
            world,
            ote,
            Vec3::new(s * WING_X, MIRROR_C, MIRROR_Z - 0.05),
            Some(WebbMove::Wing { port }),
        );
        draw(
            world,
            g,
            if port { "wing/port" } else { "wing/starboard" },
            wing(port),
        );
    }
    let g = group(world, ote, SECONDARY_HINGE, Some(WebbMove::Secondary));
    draw(world, g, "secondary", secondary());
    let g = group(world, ote, UPPER_FOOT, Some(WebbMove::UpperStrut));
    draw(world, g, "upper", upper_strut());
    let g = group(
        world,
        ote,
        Vec3::new(0.0, MIRROR_C - 0.3, -1.22),
        Some(WebbMove::Radiator),
    );
    draw(world, g, "radiator", radiator());
}

/// Gives Webb its looks, once (all of it under the bus part; the other parts draw nothing).
pub fn dress_webb(world: &mut World) {
    let mut todo: Vec<Entity> = Vec::new();
    {
        let mut q = world.query_filtered::<(Entity, &RocketPart, &ChildOf), Without<WebbDressed>>();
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
            if spec.catalog == "webb:bus" {
                todo.push(e);
            } else if spec.catalog.starts_with("webb:") {
                // Nothing of its own: mark it so it isn't looked at again.
                world.entity_mut(e).insert(WebbDressed);
            }
        }
    }
    if todo.is_empty()
        || !world.contains_resource::<Assets<Mesh>>()
        || !world.contains_resource::<Assets<StandardMaterial>>()
    {
        return;
    }
    for e in todo {
        build(world, e);
        world.entity_mut(e).insert(WebbDressed);
    }
}

// ------------------------------------------------------------------ unfolding

/// How far each deployment is along (0 folded, 1 done).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Unfold {
    pub array: f32,
    pub antenna: f32,
    pub pallets: f32,
    pub tower: f32,
    pub flap: f32,
    pub covers: f32,
    pub booms: f32,
    pub tension: f32,
    pub secondary: f32,
    pub radiator: f32,
    pub port: f32,
    pub starboard: f32,
}

impl Unfold {
    const DONE: Unfold = Unfold {
        array: 1.0,
        antenna: 1.0,
        pallets: 1.0,
        tower: 1.0,
        flap: 1.0,
        covers: 1.0,
        booms: 1.0,
        tension: 1.0,
        secondary: 1.0,
        radiator: 1.0,
        port: 1.0,
        starboard: 1.0,
    };
}

/// Webb's unfolding at space clock `t`: folded while on the launcher; with a trip, each
/// deployment plays out over its own span from its mark (the pallets and the tower in six
/// hours, the booms in eight, the tensioning in twelve, a wing in four); flown by hand,
/// unfolded once off the launcher.
pub fn unfold(rocket: &Rocket, trip: Option<&WebbTrip>, t: f64) -> Unfold {
    let on_launcher = rocket
        .design
        .slot(apart::VEB)
        .is_some_and(|i| rocket.parts.contains(&i));
    if on_launcher {
        return Unfold::default();
    }
    let Some(m) = trip else {
        return Unfold::DONE;
    };
    let h = 3_600.0;
    let k = |what: &str, span: f64| {
        m.since(what, t)
            .map_or(0.0, |s| (s / span).clamp(0.0, 1.0) as f32)
    };
    Unfold {
        array: k("solar array out", 150.0),
        antenna: k("high-gain antenna out", h),
        pallets: k("sunshield pallets down", 6.0 * h),
        tower: k("tower extended", 6.0 * h),
        flap: k("momentum flap out", h),
        covers: k("sunshield covers off", h),
        booms: k("sunshield booms out", 8.0 * h),
        tension: k("sunshield tensioned", 12.0 * h),
        secondary: k("secondary mirror out", 4.0 * h),
        radiator: k("instrument radiator out", h),
        port: k("port mirror wing in place", 4.0 * h),
        starboard: k("starboard mirror wing in place", 4.0 * h),
    }
}

fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Where the secondary mirror sits (tower frame) at fold `u`, and its struts' turn.
fn secondary_turn(u: f32) -> Quat {
    Quat::from_rotation_x(-75f32.to_radians() * (1.0 - ease(u)))
}

/// Lays out solar array panel `i` (place and turn in Webb's frame) at fold `u`: the root
/// swings out from standing up against the bus's aft face, then the panels open out of
/// their zig-zag into one flat array leaning 20° down.
fn array_panel_at(i: usize, u: f32) -> (Vec3, Quat) {
    let root = ease(u / 0.35);
    let open = ease((u - 0.35) / 0.65);
    let dir = |phi: f32| Vec3::new(0.0, phi.sin(), -phi.cos());
    let mut phi = 90f32.to_radians() + (-20f32 - 90.0).to_radians() * root;
    let mut at = ARRAY_HINGE;
    for k in 0..i {
        at += dir(phi) * ARRAY_L;
        let sign = if k % 2 == 0 { -1.0 } else { 1.0 };
        phi += sign * std::f32::consts::PI * (1.0 - open);
    }
    at += Vec3::new(0.0, 0.0, -0.03 * i as f32 * (1.0 - open));
    (at, Quat::from_rotation_x(phi))
}

/// Moves Webb's pieces to how far each deployment has got.
#[allow(clippy::type_complexity)]
pub fn webb_motion(
    clock: Res<SpaceClock>,
    rockets: Query<(&Rocket, Option<&WebbTrip>)>,
    trips: Query<&WebbTrip>,
    up: Query<&ChildOf>,
    mut moving: Query<(Entity, &WebbMove, &mut Transform)>,
) {
    if moving.is_empty() {
        return;
    }
    let any_trip = trips.iter().next();
    let mut seen: HashMap<Entity, Unfold> = HashMap::new();
    let tiny = 1e-3;
    for (e, mv, mut tf) in &mut moving {
        // Up to the rocket: group(s), root, bus part, rocket.
        let mut at = e;
        let mut rocket = None;
        for _ in 0..8 {
            let Ok(c) = up.get(at) else {
                break;
            };
            at = c.parent();
            if rockets.contains(at) {
                rocket = Some(at);
                break;
            }
        }
        let Some(r) = rocket else {
            continue;
        };
        let u = *seen.entry(r).or_insert_with(|| {
            let (rk, trip) = rockets.get(r).expect("checked");
            unfold(rk, trip.or(any_trip), clock.seconds)
        });
        match *mv {
            WebbMove::ArrayPanel(i) => {
                let (p, q) = array_panel_at(i, u.array);
                tf.translation = p.as_dvec3();
                tf.rotation = q;
            }
            WebbMove::Antenna => {
                tf.rotation = Quat::from_rotation_x(-90f32.to_radians() * (1.0 - ease(u.antenna)));
            }
            WebbMove::Pallet { fore } => {
                let s = if fore { -1.0 } else { 1.0 };
                tf.rotation =
                    Quat::from_rotation_x(s * 90f32.to_radians() * (1.0 - ease(u.pallets)));
            }
            WebbMove::Bundle => {
                tf.scale = Vec3::new(1.0, 1.0 - 0.8 * ease(u.booms), 1.0);
            }
            WebbMove::Cover => {
                let k = (1.0 - ease(u.covers)).max(tiny);
                tf.scale = if k <= tiny {
                    Vec3::splat(tiny)
                } else {
                    Vec3::new(1.0, 1.0, k)
                };
            }
            WebbMove::Flap => {
                let a = 178f32 + (25.0 - 178.0) * ease(u.flap);
                tf.rotation = Quat::from_rotation_x(a.to_radians());
            }
            WebbMove::Boom { .. } => {
                tf.scale = Vec3::new(ease(u.booms).max(0.02), 1.0, 1.0);
            }
            WebbMove::Shield => {
                tf.scale = if u.booms <= 0.0 {
                    Vec3::splat(tiny)
                } else {
                    Vec3::new(
                        0.24 + 0.76 * ease(u.booms),
                        0.15 + 0.85 * ease(u.tension),
                        1.0,
                    )
                };
            }
            WebbMove::Membrane { slack } => {
                let show = if slack {
                    u.tension < 0.5
                } else {
                    u.tension >= 0.5
                };
                tf.scale = if show { Vec3::ONE } else { Vec3::splat(tiny) };
            }
            WebbMove::Telescope => {
                tf.translation = DVec3::new(0.0, (TOWER_RISE * ease(u.tower)) as f64, 0.0);
            }
            WebbMove::Wing { port } => {
                let (s, k) = if port {
                    (-1.0, u.port)
                } else {
                    (1.0, u.starboard)
                };
                tf.rotation = Quat::from_rotation_y(s * 90f32.to_radians() * (1.0 - ease(k)));
            }
            WebbMove::Secondary => {
                tf.rotation = secondary_turn(u.secondary);
            }
            WebbMove::UpperStrut => {
                let to =
                    SECONDARY_HINGE + secondary_turn(u.secondary) * (SECONDARY_ARM + Vec3::Z * 0.3);
                let d = to - UPPER_FOOT;
                tf.rotation = Quat::from_rotation_arc(Vec3::Y, d.normalize_or(Vec3::Y));
                tf.scale = Vec3::new(1.0, d.length().max(0.01), 1.0);
            }
            WebbMove::Radiator => {
                tf.rotation = Quat::from_rotation_x(90f32.to_radians() * ease(u.radiator));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eighteen_segments_six_on_the_wings() {
        let all: usize = (-2..=2).map(|c| segments(c).len()).sum();
        assert_eq!(all, 18);
        assert_eq!(segments(-2).len() + segments(2).len(), 6);
    }

    #[test]
    fn the_sunshield_is_21_by_14_metres() {
        assert!((half_width(TIP_Z) - SHIELD_HALF_W).abs() < 1e-4);
        assert!((half_width(SHIELD_HALF_L) - END_HALF_W).abs() < 1e-4);
        let m = layer(0, false, true);
        let (mut lo, mut hi) = (Vec3::splat(1e9), Vec3::splat(-1e9));
        for v in &m.vertices {
            let p = Vec3::from(v.position);
            lo = lo.min(p);
            hi = hi.max(p);
        }
        let size = hi - lo;
        assert!(
            (size.z - spacecraft::SUNSHIELD_LONG_M).abs() < 0.05,
            "{size}"
        );
        assert!(
            (size.x - spacecraft::SUNSHIELD_WIDE_M).abs() < 0.2,
            "{size}"
        );
    }

    #[test]
    fn folded_it_fits_the_fairing() {
        // The pallets' outer corners and the secondary, folded, inside the fairing's 2.6 m.
        let corner = Vec3::new(PALLET_HALF_W + 0.1, 0.0, PALLET_Z).length();
        assert!(corner < 2.5, "{corner}");
        let s = SECONDARY_HINGE + secondary_turn(0.0) * SECONDARY_ARM;
        assert!(s.y < spacecraft::STOWED_HEIGHT_M + 0.1, "{s}");
        assert!(s.z.abs() < 1.0, "{s}");
        // Unfolded, 7.2 m or so in front of the primary, level with its centre.
        let s = SECONDARY_HINGE + secondary_turn(1.0) * SECONDARY_ARM;
        assert!((s.y - MIRROR_C).abs() < 0.01 && (s.z - MIRROR_Z - 7.4).abs() < 0.01);
    }

    #[test]
    fn the_array_unfolds_flat() {
        let (p0, _) = array_panel_at(0, 1.0);
        let (p4, q4) = array_panel_at(4, 1.0);
        let d = (p4 - p0).normalize();
        assert!((d.y - (-20f32).to_radians().sin()).abs() < 1e-3, "{d}");
        let n = q4 * -Vec3::Y;
        assert!(n.y < -0.9, "cells face the Sun: {n}");
        // Folded, the stack stands against the bus's aft face.
        let (p4, _) = array_panel_at(4, 0.0);
        assert!(
            p4.y < BUS_TOP + 0.01 && (p4.z - ARRAY_HINGE.z).abs() < 0.2,
            "{p4}"
        );
    }
}
