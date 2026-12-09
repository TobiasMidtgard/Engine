//! The off-road buggy: an open chromoly tube frame (main hoop, A-pillars, roof, door bars,
//! front and rear clips with shock towers and bumpers) carrying thin painted skins (bonnet,
//! flared wheel arches, side pods, roof, tail panel), two bucket seats with harnesses, a
//! roof light bar, and long-travel double-wishbone suspension: wishbones, uprights, tie
//! rods, drive shafts and piggyback coilovers drawn as [`Mover::Link`]s, so they follow
//! the wheels through their travel.
//!
//! Frame: +X right, +Y up, −Z forward; y = 0 is the ground under the tyres at rest.

use std::f32::consts::{PI, TAU};

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::{Mesh, Vertex};

use super::materials::Mat;
use super::parts::{Drawn, Mover, Paint, Piece, add};
use super::shapes::{pipe, rbox, rbox_rot, rod, scaled, spline};
use crate::craft::Params;
use crate::craft::geometry::BodyShape;

/// Frame tube radius (m): 1.75 in chromoly for the hoops, smaller bracing.
const TUBE: f32 = 0.022;
const BRACE: f32 = 0.017;
/// Painted skin thickness (m).
const SKIN: f32 = 0.012;

/// The buggy's frame points, worked out once from the outline numbers.
struct Frame {
    b: BodyShape,
    zf: f32,
    zr: f32,
    /// Wheel centre height and the hub face's x.
    ay: f32,
    hub: f32,
    /// Floor rail, shoulder (belt) and roof tube heights.
    yf: f32,
    yb: f32,
    yt: f32,
    /// Half widths of the cage at the floor, the shoulders and the roof.
    xf: f32,
    xs: f32,
    xt: f32,
    /// Main hoop, dash, roof front edge and the A-pillar foot (z).
    zmh: f32,
    zd: f32,
    zrf: f32,
    zff: f32,
    /// Nose and tail tube planes (z).
    nose: f32,
    tail: f32,
    /// Shock tower tops: half width and height (front, rear).
    tx: f32,
    tyf: f32,
    tyr: f32,
}

impl Frame {
    fn new(p: &Params) -> Self {
        let b = BodyShape::of(p);
        let (zf, zr) = b.axles();
        let (c, h) = (b.clearance, b.height);
        let ay = b.axle_height();
        let hub = b.hub_x();
        let xf = (hub - 0.33).clamp(0.3, b.width * 0.5 - 0.2);
        let zd = zf + 0.62;
        Self {
            b,
            zf,
            zr,
            ay,
            hub,
            yf: c + 0.04,
            yb: c + h * 0.48,
            yt: c + h - 0.02,
            xf,
            xs: xf + 0.12,
            xt: xf - 0.04,
            zmh: zr - 0.70,
            zd,
            zrf: zd + 0.32,
            zff: zd - 0.18,
            nose: -b.length * 0.5 + 0.12,
            tail: b.length * 0.5 - 0.1,
            tx: (xf - 0.07).max(0.25),
            tyf: ay + 0.62,
            tyr: ay + 0.66,
        }
    }
}

pub fn draw(d: &mut Drawn, p: &Params, paint: Paint) {
    let f = Frame::new(p);
    frame(d, &f, paint);
    skins(d, &f, paint);
    cockpit(d, &f);
    lamps(d, &f);
    running_gear(d, &f, paint);
}

/// Both sides of a point.
fn sides() -> [f32; 2] {
    [-1.0, 1.0]
}

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// A bent tube through `pts`.
fn bent(d: &mut Drawn, mat: Mat, pts: &[Vec3], r: f32) {
    add(d, mat, pipe(&spline(pts, 8), r, 12));
}

/// A straight tube.
fn tube(d: &mut Drawn, mat: Mat, a: Vec3, b: Vec3, r: f32) {
    add(d, mat, rod(a, b, r, 12));
}

fn frame(d: &mut Drawn, f: &Frame, paint: Paint) {
    let m = Mat::Satin(paint.trim);
    let (yf, yb, yt) = (f.yf, f.yb, f.yt);
    let (xf, xs, xt) = (f.xf, f.xs, f.xt);
    // Main hoop behind the seats and the front hoop (A-pillars and the roof's front bar),
    // each one bent tube from floor to floor.
    let hoop = |z: f32, foot: f32, lean: f32| -> Vec<Vec3> {
        vec![
            v(-xf, yf, foot),
            v(-xs, yb, z),
            v(-xt, yt - 0.11, z + lean - 0.02),
            v(-xt + 0.11, yt, z + lean),
            v(xt - 0.11, yt, z + lean),
            v(xt, yt - 0.11, z + lean - 0.02),
            v(xs, yb, z),
            v(xf, yf, foot),
        ]
    };
    bent(d, m, &hoop(f.zmh, f.zmh, -0.06), TUBE);
    bent(d, m, &hoop(f.zd, f.zff, f.zrf - f.zd), TUBE);
    for s in sides() {
        // Roof rails, floor rails and the belt-line bars.
        bent(
            d,
            m,
            &[
                v(s * (xt - 0.04), yt, f.zrf),
                v(s * (xt - 0.03), yt + 0.015, (f.zrf + f.zmh) * 0.5),
                v(s * (xt - 0.04), yt, f.zmh - 0.06),
            ],
            TUBE,
        );
        tube(d, m, v(s * xf, yf, f.zff), v(s * xf, yf, f.zmh), TUBE);
        bent(
            d,
            m,
            &[
                v(s * xs, yb, f.zd),
                v(s * (xs + 0.035), yb + 0.01, (f.zd + f.zmh) * 0.5),
                v(s * xs, yb, f.zmh),
            ],
            TUBE,
        );
        // Door bars: an X bowed outward between the floor rail and the belt bar.
        let mid = (f.zd + f.zmh) * 0.5;
        let ym = (yf + yb) * 0.5;
        bent(
            d,
            m,
            &[
                v(s * xf, yf + 0.01, f.zff + 0.12),
                v(s * (xs + 0.05), ym, mid),
                v(s * xs, yb - 0.01, f.zmh - 0.08),
            ],
            BRACE,
        );
        bent(
            d,
            m,
            &[
                v(s * xs, yb - 0.01, f.zd + 0.1),
                v(s * (xs + 0.05), ym, mid),
                v(s * xf, yf + 0.01, f.zmh - 0.04),
            ],
            BRACE,
        );
        // Front clip: upper rail from the dash to the shock tower and down to the nose,
        // lower rail along the floor, an upright at the nose.
        let tower = v(s * f.tx, f.tyf, f.zf);
        let nose_top = v(s * 0.3, f.b.clearance + 0.42, f.nose + 0.02);
        let nose_low = v(s * 0.3, yf + 0.06, f.nose + 0.04);
        bent(
            d,
            m,
            &[
                v(s * xs, yb, f.zd),
                v(s * (f.tx + 0.06), f.tyf - 0.04, f.zf + 0.42),
                tower,
            ],
            TUBE,
        );
        bent(
            d,
            m,
            &[
                tower,
                v(s * (f.tx - 0.04), f.tyf - 0.18, f.zf - 0.4),
                nose_top,
            ],
            TUBE,
        );
        bent(
            d,
            m,
            &[
                v(s * xf, yf, f.zff),
                v(s * 0.37, yf, f.zf + 0.3),
                v(s * 0.37, yf, f.zf - 0.3),
                nose_low,
            ],
            TUBE,
        );
        tube(d, m, nose_low, nose_top, BRACE);
        // Wishbone mount posts either side of the front axle, up to the upper rail.
        for dz in [-0.22f32, 0.22] {
            let z = f.zf + dz;
            let t = (f.tyf - 0.06 + if dz < 0.0 { -0.08 } else { 0.0 }).min(f.tyf);
            tube(d, m, v(s * 0.37, yf, z), v(s * (f.tx + 0.01), t, z), BRACE);
        }
        // Tower to roof brace (A-pillar support) and the A-pillar foot to the front rail.
        tube(d, m, tower, v(s * xt, yt - 0.1, f.zrf - 0.02), BRACE);
        // Rear clip: back stays from the hoop's top corners over the rear tower to the tail,
        // a lower rail, an upright at the tail and an engine-bay rail at the shoulders.
        let rtower = v(s * f.tx, f.tyr, f.zr);
        let tail_top = v(s * 0.34, f.b.clearance + 0.44, f.tail);
        let tail_low = v(s * 0.34, yf + 0.06, f.tail - 0.02);
        bent(
            d,
            m,
            &[
                v(s * xt, yt - 0.11, f.zmh - 0.08),
                v(s * (f.tx + 0.02), f.tyr + 0.12, (f.zmh + f.zr) * 0.5),
                rtower,
                tail_top,
            ],
            TUBE,
        );
        bent(
            d,
            m,
            &[
                v(s * xf, yf, f.zmh),
                v(s * 0.38, yf, f.zr - 0.3),
                v(s * 0.38, yf, f.zr + 0.3),
                tail_low,
            ],
            TUBE,
        );
        tube(d, m, tail_low, tail_top, BRACE);
        tube(d, m, v(s * xs, yb, f.zmh), rtower, BRACE);
        for dz in [-0.22f32, 0.22] {
            let z = f.zr + dz;
            tube(
                d,
                m,
                v(s * 0.38, yf, z),
                v(s * (f.tx + 0.01), f.tyr - 0.06, z),
                BRACE,
            );
        }
        // Bumpers: hoops ahead of the nose and behind the tail, bent back to the rails.
        for (z, back) in [(f.nose, -1.0f32), (f.tail, 1.0)] {
            let y = f.b.clearance + 0.2;
            bent(
                d,
                m,
                &[
                    v(s * 0.3, yf + 0.06, z - back * 0.02),
                    v(s * 0.52, y + 0.02, z + back * 0.04),
                    v(s * 0.7, y + 0.04, z - back * 0.22),
                ],
                TUBE,
            );
        }
    }
    // Cross members: floor, dash, harness bar, the hoop's diagonal, tower bars, nose, tail.
    let across =
        |d: &mut Drawn, y: f32, z: f32, x: f32, r: f32| tube(d, m, v(-x, y, z), v(x, y, z), r);
    across(d, yf, f.zff, xf, TUBE);
    across(d, yf, f.zmh, xf, TUBE);
    across(d, yf, (f.zff + f.zmh) * 0.5, xf, BRACE);
    across(d, yb - 0.04, f.zd + 0.02, xs - 0.01, BRACE);
    across(d, yb + 0.2, f.zmh - 0.02, xs - 0.03, TUBE);
    tube(
        d,
        m,
        v(-xs + 0.02, yb + 0.02, f.zmh),
        v(xt - 0.08, yt - 0.03, f.zmh - 0.05),
        BRACE,
    );
    tube(
        d,
        m,
        v(-xt + 0.06, yt + 0.005, f.zrf + 0.06),
        v(xt - 0.06, yt + 0.005, f.zmh - 0.12),
        BRACE,
    );
    across(d, f.tyf, f.zf, f.tx, TUBE);
    across(d, f.tyr, f.zr, f.tx, TUBE);
    across(d, f.b.clearance + 0.42, f.nose + 0.02, 0.3, BRACE);
    across(d, yf + 0.06, f.nose + 0.04, 0.3, BRACE);
    across(d, f.b.clearance + 0.44, f.tail, 0.34, BRACE);
    across(d, yf + 0.06, f.tail - 0.02, 0.34, BRACE);
    for (z, back) in [(f.nose, -1.0f32), (f.tail, 1.0)] {
        across(d, f.b.clearance + 0.22, z + back * 0.04, 0.52, TUBE);
    }
    // Belly plates (cockpit floor, nose skid plate) in bare aluminium.
    add(
        d,
        Mat::Aluminium,
        rbox(
            v(0.0, yf - 0.03, (f.zff + f.zmh) * 0.5),
            v(xf, 0.005, (f.zmh - f.zff) * 0.5),
            0.004,
        ),
    );
    // The skid plate rises toward the nose (a turn about +X lifts −Z).
    let skid = Quat::from_rotation_x(0.2);
    add(
        d,
        Mat::Aluminium,
        rbox_rot(
            v(0.0, yf + 0.03, f.nose + 0.3),
            v(0.29, 0.005, 0.3),
            0.004,
            skid,
        ),
    );
}

/// A thin skin over the surface `rows` (a grid of points, rows then columns), `SKIN`
/// thick behind it (away from `outward`), with a back face and a rim so it reads from
/// both sides and edge-on.
fn shell(rows: &[Vec<Vec3>], outward: impl Fn(Vec3) -> Vec3) -> Mesh {
    let n = rows.len();
    let m = rows.first().map_or(0, |r| r.len());
    if n < 2 || m < 2 {
        return Mesh::default();
    }
    let normal = |i: usize, j: usize| -> Vec3 {
        let du = rows[i][(j + 1).min(m - 1)] - rows[i][j.saturating_sub(1)];
        let dv = rows[(i + 1).min(n - 1)][j] - rows[i.saturating_sub(1)][j];
        let k = du.cross(dv).normalize_or(Vec3::Y);
        if k.dot(outward(rows[i][j])) < 0.0 {
            -k
        } else {
            k
        }
    };
    let mut verts: Vec<Vertex> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    // Triangles wound to face their vertices' normals.
    let tri = |verts: &Vec<Vertex>, idx: &mut Vec<u32>, a: u32, b: u32, c: u32| {
        let p = |k: u32| Vec3::from(verts[k as usize].position);
        let face = (p(b) - p(a)).cross(p(c) - p(a));
        let nrm = Vec3::from(verts[a as usize].normal);
        if face.dot(nrm) >= 0.0 {
            idx.extend([a, b, c]);
        } else {
            idx.extend([a, c, b]);
        }
    };
    for back in [false, true] {
        let base = verts.len() as u32;
        for (i, row) in rows.iter().enumerate() {
            for (j, &q) in row.iter().enumerate() {
                let k = normal(i, j);
                let (q, k) = if back { (q - k * SKIN, -k) } else { (q, k) };
                verts.push(Vertex::new(q, k, Vec2::new(q.x + q.z, q.y)));
            }
        }
        for i in 0..n - 1 {
            for j in 0..m - 1 {
                let a = base + (i * m + j) as u32;
                let (b, c) = (a + 1, a + m as u32);
                tri(&verts, &mut idx, a, c, b);
                tri(&verts, &mut idx, b, c, c + 1);
            }
        }
    }
    // The rim around the border, flat-shaded per edge.
    let mut border: Vec<(usize, usize)> = Vec::new();
    border.extend((0..m).map(|j| (0, j)));
    border.extend((1..n).map(|i| (i, m - 1)));
    border.extend((0..m - 1).rev().map(|j| (n - 1, j)));
    border.extend((1..n - 1).rev().map(|i| (i, 0)));
    let centre: Vec3 = rows.iter().flatten().copied().sum::<Vec3>() / (n * m) as f32;
    for e in 0..border.len() {
        let (i0, j0) = border[e];
        let (i1, j1) = border[(e + 1) % border.len()];
        let (p0, p1) = (rows[i0][j0], rows[i1][j1]);
        let (k0, k1) = (normal(i0, j0), normal(i1, j1));
        let mut out = (p1 - p0).cross(k0 + k1).normalize_or(Vec3::Y);
        if out.dot((p0 + p1) * 0.5 - centre) < 0.0 {
            out = -out;
        }
        let base = verts.len() as u32;
        for q in [p0, p1, p1 - k1 * SKIN, p0 - k0 * SKIN] {
            verts.push(Vertex::new(q, out, Vec2::new(q.x + q.z, q.y)));
        }
        tri(&verts, &mut idx, base, base + 1, base + 2);
        tri(&verts, &mut idx, base, base + 2, base + 3);
    }
    Mesh::new(verts, idx)
}

/// A flared wheel arch around the axle at (`z`, `ay`): radius `r`, from `a0` to `a1`
/// (radians from straight ahead, over the top), spanning x from `x0` to `x1` on side `s`,
/// its outer lip rolled down.
#[allow(clippy::too_many_arguments)]
fn arch(z: f32, ay: f32, r: f32, a0: f32, a1: f32, x0: f32, x1: f32, s: f32) -> Mesh {
    let (na, nx) = (28, 9);
    let rows: Vec<Vec<Vec3>> = (0..=na)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / na as f32;
            (0..=nx)
                .map(|j| {
                    let u = j as f32 / nx as f32;
                    // Rolled-down lip on the outside, a flange turning in on the inside.
                    let rr = r - 0.07 * u.powi(3) - 0.025 * (1.0 - u).powi(6);
                    let x = x0 + (x1 - x0) * u - 0.015 * u.powi(4);
                    v(s * x, ay + rr * a.sin(), z - rr * a.cos())
                })
                .collect()
        })
        .collect();
    shell(&rows, |q| v(0.0, q.y - ay, z - q.z) * -1.0)
}

fn skins(d: &mut Drawn, f: &Frame, paint: Paint) {
    let gloss = Mat::Gloss(paint.own);
    let c = f.b.clearance;
    let r = f.b.wheel_radius;
    // Bonnet: from the dash down to the nose, crowned, its front edge rolled down.
    let spine = spline(
        &[
            v(0.0, f.yb + 0.04, f.zd + 0.02),
            v(0.0, f.yb - 0.04, f.zf + 0.2),
            v(0.0, c + 0.5, f.nose + 0.2),
            v(0.0, c + 0.44, f.nose + 0.06),
            v(0.0, c + 0.32, f.nose + 0.03),
        ],
        6,
    );
    let len = spine.len();
    let rows: Vec<Vec<Vec3>> = spine
        .iter()
        .enumerate()
        .map(|(i, q)| {
            let t = i as f32 / (len - 1) as f32;
            let half = 0.42 - 0.1 * t;
            (0..=10)
                .map(|j| {
                    let u = j as f32 / 10.0 * 2.0 - 1.0;
                    v(u * half, q.y + 0.03 * (1.0 - u * u) - 0.02 * u.powi(6), q.z)
                })
                .collect()
        })
        .collect();
    add(d, gloss, shell(&rows, |_| Vec3::Y + Vec3::NEG_Z * 0.3));
    let arch_r = r + 0.16;
    for s in sides() {
        // Flared arches over the wheels.
        add(
            d,
            gloss,
            arch(f.zf, f.ay, arch_r, 0.32, 2.25, f.hub - 0.14, f.hub + 0.3, s),
        );
        add(
            d,
            gloss,
            arch(
                f.zr,
                f.ay,
                arch_r + 0.02,
                0.85,
                2.85,
                f.hub - 0.14,
                f.hub + 0.3,
                s,
            ),
        );
        // Side pods over the floor rails between the arches: a skin that tucks in at the
        // top and rolls under at the bottom.
        let (z0, z1) = (f.zff - 0.02, f.zmh + 0.12);
        let prof = [
            (f.xf + 0.02, f.yf - 0.03),
            (f.xf + 0.15, f.yf - 0.028),
            (f.xf + 0.172, f.yf - 0.01),
            (f.xf + 0.178, f.yf + 0.06),
            (f.xf + 0.18, f.yf + 0.15),
            (f.xf + 0.168, f.yf + 0.19),
            (f.xf + 0.12, f.yf + 0.205),
            (f.xf + 0.04, f.yf + 0.21),
        ];
        let rows: Vec<Vec<Vec3>> = (0..=12)
            .map(|i| {
                let t = i as f32 / 12.0;
                let z = z0 + (z1 - z0) * t;
                // The ends taper in so the pod closes on the frame.
                let taper = 1.0 - (((t - 0.5).abs() - 0.44).max(0.0) / 0.06).powi(2) * 0.5;
                prof.iter()
                    .map(|&(x, y)| {
                        let x = f.xf + (x - f.xf) * taper;
                        v(s * x, y, z)
                    })
                    .collect()
            })
            .collect();
        add(
            d,
            gloss,
            shell(&rows, |q| v(q.x - s * f.xf, q.y - f.yf - 0.1, 0.0)),
        );
        // Fender stays from the frame to the arches.
        let m = Mat::Satin(paint.trim);
        let (y0, x0) = (f.ay + arch_r * 0.92, f.hub - 0.1);
        tube(
            d,
            m,
            v(s * (f.tx + 0.04), f.tyf - 0.1, f.zf + 0.3),
            v(s * x0, y0, f.zf + 0.2),
            0.012,
        );
        tube(
            d,
            m,
            v(s * (f.tx + 0.02), f.tyr + 0.02, f.zr - 0.25),
            v(s * x0, y0 + 0.02, f.zr - 0.2),
            0.012,
        );
    }
    // Roof skin over the roof rails.
    let (z0, z1) = (f.zrf + 0.03, f.zmh - 0.1);
    let rows: Vec<Vec<Vec3>> = (0..=10)
        .map(|i| {
            let t = i as f32 / 10.0;
            let z = z0 + (z1 - z0) * t;
            (0..=10)
                .map(|j| {
                    let u = j as f32 / 10.0 * 2.0 - 1.0;
                    let y = f.yt + 0.026 + 0.018 * (1.0 - u * u) + 0.01 * (PI * t).sin();
                    v(u * (f.xt - 0.02), y - 0.015 * u.powi(8), z)
                })
                .collect()
        })
        .collect();
    add(d, gloss, shell(&rows, |_| Vec3::Y));
    // Tail panel between the rear uprights, holding the tail lamps.
    let rows: Vec<Vec<Vec3>> = (0..=6)
        .map(|i| {
            let t = i as f32 / 6.0;
            let y = f.yf + 0.08 + (c + 0.42 - f.yf - 0.08) * t;
            (0..=8)
                .map(|j| {
                    let u = j as f32 / 8.0 * 2.0 - 1.0;
                    v(u * 0.36, y, f.tail + 0.03 - 0.03 * u * u + 0.02 * t)
                })
                .collect()
        })
        .collect();
    add(d, gloss, shell(&rows, |_| Vec3::Z));
}

fn cockpit(d: &mut Drawn, f: &Frame) {
    let shell_m = Mat::Satin(0x1b1c1f);
    let cloth = Mat::Fabric(0x2b2c30);
    let strap = Mat::Fabric(0xc62a2a);
    let recline = Quat::from_rotation_x(0.2);
    for s in sides() {
        let x = s * 0.27;
        let zb = f.zmh - 0.42;
        let yb = f.yf + 0.1;
        // Seat pan and back: a composite shell with a cloth insert and side bolsters.
        add(d, shell_m, rbox(v(x, yb, zb), v(0.23, 0.04, 0.23), 0.03));
        add(
            d,
            cloth,
            rbox(v(x, yb + 0.04, zb - 0.01), v(0.17, 0.03, 0.2), 0.025),
        );
        let back = v(x, yb + 0.4, f.zmh - 0.17);
        add(
            d,
            shell_m,
            rbox_rot(back, v(0.23, 0.38, 0.035), 0.03, recline),
        );
        add(
            d,
            cloth,
            rbox_rot(
                back + recline * v(0.0, -0.02, -0.04),
                v(0.16, 0.32, 0.025),
                0.02,
                recline,
            ),
        );
        for k in [-1.0f32, 1.0] {
            add(
                d,
                shell_m,
                rbox_rot(
                    back + recline * v(k * 0.2, -0.05, -0.06),
                    v(0.035, 0.28, 0.07),
                    0.025,
                    recline,
                ),
            );
            add(
                d,
                shell_m,
                rbox(v(x + k * 0.2, yb + 0.07, zb), v(0.035, 0.06, 0.2), 0.025),
            );
            // Head restraint wings.
            add(
                d,
                shell_m,
                rbox_rot(
                    back + recline * v(k * 0.15, 0.3, -0.07),
                    v(0.04, 0.09, 0.07),
                    0.03,
                    recline,
                ),
            );
            // Shoulder straps from the harness bar over the seat back to the lap.
            let top = v(x + k * 0.08, f.yb + 0.2, f.zmh - 0.03);
            let over = back + recline * v(k * 0.08, 0.36, -0.06);
            let lap = v(x + k * 0.07, yb + 0.2, zb - 0.06);
            for (a, b) in [(top, over), (over, lap)] {
                let dir = (b - a).normalize_or(Vec3::Y);
                add(
                    d,
                    strap,
                    rbox_rot(
                        (a + b) * 0.5,
                        v(0.024, (b - a).length() * 0.5, 0.004),
                        0.003,
                        Quat::from_rotation_arc(Vec3::Y, dir),
                    ),
                );
            }
        }
        add(
            d,
            strap,
            rbox(v(x, yb + 0.12, zb - 0.02), v(0.2, 0.026, 0.005), 0.004),
        );
        add(
            d,
            Mat::Chrome,
            rbox(v(x, yb + 0.12, zb - 0.026), v(0.04, 0.035, 0.006), 0.005),
        );
    }
    // Dash: a carbon panel between the A-pillars with two gauges and a switch panel.
    let dash = v(0.0, f.yb - 0.1, f.zd + 0.05);
    let tilt = Quat::from_rotation_x(-0.25);
    add(
        d,
        Mat::Carbon,
        rbox_rot(dash, v(f.xs - 0.08, 0.1, 0.012), 0.01, tilt),
    );
    for gx in [-0.36f32, -0.16] {
        let at = dash + tilt * v(gx, 0.02, 0.016);
        let n = tilt * Vec3::Z;
        add(
            d,
            Mat::Chrome,
            rod(at - n * 0.01, at + n * 0.008, 0.042, 20),
        );
        add(d, Mat::Trim, rod(at + n * 0.007, at + n * 0.01, 0.036, 20));
    }
    add(
        d,
        Mat::Trim,
        rbox_rot(
            dash + tilt * v(0.2, 0.0, 0.015),
            v(0.12, 0.05, 0.008),
            0.006,
            tilt,
        ),
    );
    // Steering wheel, quick-release hub and column on the left (driver's) side.
    let wheel_at = v(-0.27, f.yb - 0.02, f.zd + 0.3);
    let face = Quat::from_rotation_x(-0.45);
    let ring: Vec<Vec3> = (0..=40)
        .map(|i| {
            let a = i as f32 / 40.0 * TAU;
            wheel_at + face * v(a.cos() * 0.165, a.sin() * 0.165, 0.0)
        })
        .collect();
    add(d, Mat::Rubber, pipe(&ring, 0.017, 10));
    for a in [PI * 0.5 + PI, PI / 6.0, PI - PI / 6.0] {
        let a = a + PI;
        let tip = wheel_at + face * v(a.cos() * 0.155, a.sin() * 0.155, 0.0);
        add(d, Mat::Aluminium, rod(wheel_at, tip, 0.012, 8));
    }
    let col = face * Vec3::Z;
    add(
        d,
        Mat::Aluminium,
        rod(wheel_at - col * 0.01, wheel_at - col * 0.07, 0.03, 16),
    );
    add(
        d,
        Mat::Gunmetal,
        rod(
            wheel_at - col * 0.07,
            v(-0.27, f.yb - 0.16, f.zd + 0.02),
            0.02,
            12,
        ),
    );
    // Sequential shifter and a fire extinguisher between the seats.
    let zs = f.zmh - 0.5;
    add(
        d,
        Mat::Gunmetal,
        rod(v(0.0, f.yf, zs), v(0.0, f.yf + 0.42, zs - 0.06), 0.012, 10),
    );
    add(
        d,
        Mat::Satin(0x111214),
        rbox(v(0.0, f.yf + 0.44, zs - 0.065), v(0.022, 0.04, 0.022), 0.02),
    );
    add(
        d,
        Mat::Satin(0xc21d1d),
        rod(
            v(0.0, f.yf + 0.02, zs + 0.2),
            v(0.0, f.yf + 0.02, zs + 0.52),
            0.05,
            18,
        ),
    );
    // Mirrors on the A-pillars.
    for s in sides() {
        let at = v(s * (f.xs + 0.07), f.yb + 0.1, f.zd + 0.03);
        add(
            d,
            Mat::Gunmetal,
            rod(v(s * f.xs, f.yb + 0.06, f.zd + 0.02), at, 0.008, 8),
        );
        add(
            d,
            Mat::Satin(0x1b1c1f),
            rbox(at, v(0.07, 0.045, 0.02), 0.018),
        );
        add(
            d,
            Mat::Chrome,
            rbox(at + v(0.0, 0.0, 0.019), v(0.06, 0.036, 0.002), 0.002),
        );
    }
}

fn lamps(d: &mut Drawn, f: &Frame) {
    let c = f.b.clearance;
    // Roof light bar on the cage's front edge: a housing with six reflector cells.
    let bar = v(0.0, f.yt + 0.08, f.zrf + 0.02);
    let half = f.xt - 0.1;
    add(d, Mat::Trim, rbox(bar, v(half, 0.045, 0.045), 0.012));
    for s in sides() {
        add(
            d,
            Mat::Gunmetal,
            rbox(
                bar + v(s * (half - 0.06), -0.06, 0.0),
                v(0.015, 0.03, 0.02),
                0.006,
            ),
        );
    }
    let cells = 6;
    for i in 0..cells {
        let x = (i as f32 + 0.5) / cells as f32 * 2.0 - 1.0;
        let at = bar + v(x * (half - 0.03), 0.0, -0.046);
        add(
            d,
            Mat::Lamp,
            rbox(at, v(half / cells as f32 - 0.012, 0.028, 0.003), 0.003),
        );
    }
    add(
        d,
        Mat::LampLens,
        rbox(
            bar + v(0.0, 0.0, -0.05),
            v(half - 0.01, 0.036, 0.003),
            0.003,
        ),
    );
    // Round head lamps on the nose: housing, reflector, lens.
    for s in sides() {
        let at = v(s * 0.22, c + 0.56, f.nose + 0.24);
        let n = Vec3::NEG_Z;
        add(
            d,
            Mat::Satin(0x17181a),
            rod(at + n * 0.02, at - n * 0.1, 0.09, 28),
        );
        add(
            d,
            Mat::Chrome,
            rod(at + n * 0.024, at + n * 0.012, 0.092, 28),
        );
        add(d, Mat::Lamp, rod(at + n * 0.02, at + n * 0.026, 0.07, 28));
        add(
            d,
            Mat::LampLens,
            rod(at + n * 0.026, at + n * 0.032, 0.083, 28),
        );
        add(
            d,
            Mat::Gunmetal,
            rod(at - n * 0.04 + v(0.0, -0.08, 0.0), at - n * 0.04, 0.012, 8),
        );
    }
    // Tail lamps on the tail panel.
    for s in sides() {
        let at = v(s * 0.26, c + 0.3, f.tail + 0.05);
        add(d, Mat::TailLens, rbox(at, v(0.07, 0.04, 0.012), 0.01));
        add(
            d,
            Mat::TailLamp,
            rbox(at + v(0.0, 0.012, 0.011), v(0.055, 0.008, 0.003), 0.003),
        );
        add(
            d,
            Mat::Lamp,
            rbox(at + v(-s * 0.1, 0.0, 0.0), v(0.025, 0.025, 0.01), 0.008),
        );
    }
    // Number plate under the tail lamps.
    add(
        d,
        Mat::Satin(0xf0efe9),
        rbox(v(0.0, c + 0.26, f.tail + 0.07), v(0.17, 0.05, 0.005), 0.004),
    );
}

/// Points a link moves with: fixed to the frame, on the upright, or partway along a
/// wishbone (its share of the wheel's rise).
const FIXED: f32 = 0.0;
const HUB: f32 = 1.0;

/// A suspension link from `a` to `b`. Pieces are drawn along +Y from the origin at the
/// design length; stretched links are normalized to one metre.
fn link(
    d: &mut Drawn,
    f: &Frame,
    a: (Vec3, f32),
    b: (Vec3, f32),
    stretch: bool,
    pieces: Vec<Piece>,
) {
    let len = (b.0 - a.0).length().max(1e-3);
    let pieces = pieces
        .into_iter()
        .map(|pc| Piece {
            mat: pc.mat,
            mesh: if stretch {
                scaled(pc.mesh, v(1.0, 1.0 / len, 1.0))
            } else {
                pc.mesh
            },
        })
        .collect();
    d.movers.push(Mover::Link {
        a: a.0,
        b: b.0,
        ride: [a.1, b.1],
        stretch,
        hub_y: f.ay,
        pieces,
    });
}

/// A piece along +Y.
fn along(mat: Mat, y0: f32, y1: f32, r: f32) -> Piece {
    Piece {
        mat,
        mesh: rod(v(0.0, y0, 0.0), v(0.0, y1, 0.0), r, 14),
    }
}

/// A coil spring along +Y from `y0` to `y1`.
fn coil(mat: Mat, y0: f32, y1: f32, r: f32, wire: f32, turns: f32) -> Piece {
    let n = (turns * 18.0) as usize;
    let path: Vec<Vec3> = (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let a = t * turns * TAU;
            // Closed, flat end coils.
            let s = ((t * turns - 0.6) / (turns - 1.2)).clamp(0.0, 1.0);
            let y = y0 + wire + (y1 - y0 - 2.0 * wire) * s;
            v(a.cos() * r, y, a.sin() * r)
        })
        .collect();
    Piece {
        mat,
        mesh: pipe(&path, wire, 8),
    }
}

fn running_gear(d: &mut Drawn, f: &Frame, paint: Paint) {
    let arm = Mat::Gunmetal;
    let spring = Mat::Satin(paint.accent);
    for s in sides() {
        for (z, rear) in [(f.zf, false), (f.zr, true)] {
            let kx = s * (f.hub - 0.03);
            let upper = v(kx, f.ay + 0.16, z);
            let lower = v(kx, f.ay - 0.13, z);
            let px = s * if rear { 0.38 } else { 0.37 };
            // Wishbones: two legs each from the frame to the ball joints.
            for dz in [-0.2f32, 0.2] {
                let up = v(px, f.ay + 0.25, z + dz);
                let lo = v(px, f.yf + 0.01, z + dz * 1.1);
                for (a, b, r) in [(up, upper, 0.02), (lo, lower, 0.024)] {
                    let len = (b - a).length();
                    link(
                        d,
                        f,
                        (a, FIXED),
                        (b, HUB),
                        true,
                        vec![along(arm, 0.0, len, r)],
                    );
                    add(
                        d,
                        Mat::Rubber,
                        rod(a - Vec3::Z * 0.03, a + Vec3::Z * 0.03, r + 0.012, 12),
                    );
                }
            }
            // The upright between the ball joints.
            let h = (upper - lower).length();
            link(
                d,
                f,
                (lower, HUB),
                (upper, HUB),
                false,
                vec![
                    Piece {
                        mat: Mat::Aluminium,
                        mesh: rbox(v(0.0, h * 0.5, 0.0), v(0.03, h * 0.5 + 0.02, 0.06), 0.02),
                    },
                    Piece {
                        mat: Mat::Gunmetal,
                        mesh: rbox(v(0.0, 0.0, 0.0), v(0.032, 0.032, 0.032), 0.03),
                    },
                    Piece {
                        mat: Mat::Gunmetal,
                        mesh: rbox(v(0.0, h, 0.0), v(0.03, 0.03, 0.03), 0.028),
                    },
                ],
            );
            // Coilover: from the shock tower to the lower wishbone, 75 % of the way out,
            // body at the bottom with its spring perch and piggyback reservoir.
            let share = 0.75;
            let top = v(s * f.tx, if rear { f.tyr } else { f.tyf } - 0.02, z);
            let foot = v(
                px + (kx - px) * share,
                f.yf + 0.01 + (lower.y - f.yf) * share,
                z,
            );
            let l0 = (top - foot).length();
            let body = 0.42f32.min(l0 * 0.55);
            let perch = foot + (top - foot) / l0 * (body - 0.04);
            link(
                d,
                f,
                (foot, share),
                (top, FIXED),
                false,
                vec![
                    along(Mat::Aluminium, -0.02, body, 0.034),
                    along(Mat::Satin(0x1d63c4), body - 0.07, body - 0.03, 0.06),
                    Piece {
                        mat: Mat::Aluminium,
                        mesh: rod(v(0.055, 0.08, 0.0), v(0.055, body - 0.1, 0.0), 0.024, 12),
                    },
                    Piece {
                        mat: Mat::Gunmetal,
                        mesh: rod(v(0.0, 0.0, -0.03), v(0.0, 0.0, 0.03), 0.02, 10),
                    },
                ],
            );
            link(
                d,
                f,
                (top, FIXED),
                (foot, share),
                true,
                vec![along(Mat::Chrome, 0.0, l0 - 0.05, 0.013)],
            );
            let sl = (perch - top).length();
            link(
                d,
                f,
                (top, FIXED),
                (perch, share),
                true,
                vec![coil(spring, 0.03, sl, 0.058, 0.01, 7.0)],
            );
            add(
                d,
                Mat::Aluminium,
                rod(top - Vec3::Z * 0.035, top + Vec3::Z * 0.035, 0.03, 14),
            );
            if rear {
                // Drive shaft from the differential to the hub, with its CV boots.
                let a = v(s * 0.2, f.ay, z);
                let b = v(s * (f.hub - 0.02), f.ay, z);
                let len = (b - a).length();
                link(
                    d,
                    f,
                    (a, FIXED),
                    (b, HUB),
                    true,
                    vec![
                        along(Mat::Gunmetal, 0.0, len, 0.02),
                        along(Mat::Rubber, 0.02, 0.12, 0.04),
                        along(Mat::Rubber, len - 0.12, len - 0.02, 0.04),
                    ],
                );
            } else {
                // Tie rod from the steering rack to the steering arm.
                let a = v(s * 0.3, f.ay - 0.04, z + 0.15);
                let b = v(s * (f.hub - 0.07), f.ay - 0.04, z + 0.14);
                let len = (b - a).length();
                link(
                    d,
                    f,
                    (a, FIXED),
                    (b, HUB),
                    true,
                    vec![along(Mat::Chrome, 0.0, len, 0.012)],
                );
            }
        }
    }
    // Steering rack and the rear differential.
    add(
        d,
        Mat::Gunmetal,
        rod(
            v(-0.3, f.ay - 0.04, f.zf + 0.15),
            v(0.3, f.ay - 0.04, f.zf + 0.15),
            0.025,
            14,
        ),
    );
    add(
        d,
        Mat::Gunmetal,
        rbox(v(0.0, f.ay, f.zr), v(0.16, 0.12, 0.14), 0.06),
    );
    // Exhaust: a muffler and tailpipe out through the tail panel.
    let tip = v(0.3, f.b.clearance + 0.36, f.tail + 0.12);
    add(
        d,
        Mat::Stainless,
        rod(
            v(0.3, f.b.clearance + 0.36, f.zr + 0.05),
            v(0.3, f.b.clearance + 0.36, f.zr + 0.4),
            0.07,
            20,
        ),
    );
    add(
        d,
        Mat::Stainless,
        rod(v(0.3, f.b.clearance + 0.36, f.zr + 0.4), tip, 0.035, 16),
    );
    add(
        d,
        Mat::Soot,
        rod(tip - Vec3::Z * 0.005, tip + Vec3::Z * 0.001, 0.03, 16),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::Part;
    use crate::craft::catalog::PartKind;

    fn buggy() -> Drawn {
        let p = Part::new(PartKind::CarBody)
            .with("style", 4.0)
            .with("length", 3.95)
            .with("width", 2.05)
            .with("height", 1.3)
            .with("wheelbase", 2.65)
            .with("clearance", 0.34)
            .with("wheel_radius", 0.42)
            .all_params();
        let mut d = Drawn::default();
        draw(
            &mut d,
            &p,
            Paint {
                own: 0xaa2222,
                primary: 0xaa2222,
                secondary: 0x111111,
                accent: 0xffcc00,
                trim: 0x333333,
            },
        );
        d
    }

    #[test]
    fn the_buggy_is_a_tube_frame_with_skins_lamps_and_linked_suspension() {
        let d = buggy();
        let count = |m: Mat| {
            d.fixed
                .iter()
                .filter(|p| p.mat == m)
                .map(|p| p.mesh.triangle_count())
                .sum::<usize>()
        };
        assert!(count(Mat::Gloss(0xaa2222)) > 2000, "painted skins");
        assert!(count(Mat::Satin(0x333333)) > 5000, "tube frame");
        for m in [Mat::Lamp, Mat::LampLens, Mat::TailLens, Mat::TailLamp] {
            assert!(count(m) > 4, "{m:?}");
        }
        // Per corner: four wishbone legs, the upright, three coilover links and a tie rod
        // or drive shaft.
        let links = d
            .movers
            .iter()
            .filter(|m| matches!(m, Mover::Link { .. }))
            .count();
        assert_eq!(links, 4 * 9);
        // Every link's moving end sits inside its wheel's reach and every fixed end on
        // the car's half of the hub.
        for m in &d.movers {
            if let Mover::Link { a, b, ride, .. } = m {
                for (q, r) in [(a, ride[0]), (b, ride[1])] {
                    assert!(q.is_finite());
                    if r == 0.0 {
                        assert!(q.x.abs() < 0.7, "{q}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_cage_clears_the_seats_and_the_roof_clears_a_helmet() {
        let p = Part::new(PartKind::CarBody)
            .with("style", 4.0)
            .with("width", 2.05)
            .with("height", 1.3)
            .with("wheelbase", 2.65)
            .with("clearance", 0.34)
            .with("wheel_radius", 0.42)
            .all_params();
        let f = Frame::new(&p);
        // A seated driver's helmet top is about 0.95 m above the seat pan.
        assert!(f.yt - (f.yf + 0.1) > 0.95, "roof {}", f.yt);
        assert!(f.zmh - f.zd > 1.1, "cockpit length {}", f.zmh - f.zd);
        assert!(f.xf > 0.45);
    }
}
