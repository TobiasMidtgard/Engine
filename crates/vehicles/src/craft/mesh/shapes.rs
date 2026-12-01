//! Mesh building blocks for the parts: bodies of revolution about +Y with sharp creases and
//! metre UVs, lofts between rings, airfoil panels split at their hinge line, rounded boxes
//! and tubes placed in a part's frame.

use std::f32::consts::{PI, TAU};

use engine_core::math::{Mat4, Quat, Vec2, Vec3};
use engine_render::{Mesh, Vertex};

use crate::craft::geometry::square_radius;
use crate::models::aircraft::toolkit::{self, flip_faces, grid, naca_at};

/// Flip `mesh` if most of its normals point against `outward(p)`.
pub fn orient(mesh: &mut Mesh, outward: impl Fn(Vec3) -> Vec3) {
    let mut score = 0.0;
    for v in &mesh.vertices {
        let n = Vec3::from(v.normal);
        if n.is_finite() {
            score += n.dot(outward(Vec3::from(v.position)));
        }
    }
    if score < 0.0 {
        flip_faces(mesh);
    }
}

/// A body of revolution about +Y: `profile` is (y, radius) from one end to the other, the
/// surface facing away from the axis (or toward it with `inward`). Normals split where the
/// profile turns by more than `crease_deg`. `square` (0..1) squares the section off with
/// rounded corners. U runs around in metres at the profile's widest radius, V along the
/// profile in metres.
pub fn revolve(profile: &[(f32, f32)], seg: usize, square: f32, crease_deg: f32) -> Mesh {
    revolve_arc(profile, seg, square, crease_deg, 0.0, TAU, false)
}

/// [`revolve`] facing the axis (nozzle and intake interiors).
pub fn revolve_in(profile: &[(f32, f32)], seg: usize, crease_deg: f32) -> Mesh {
    revolve_arc(profile, seg, 0.0, crease_deg, 0.0, TAU, true)
}

/// [`revolve`] over the angles `a0..a1` (radians from +X toward −Z).
pub fn revolve_arc(
    profile: &[(f32, f32)],
    seg: usize,
    square: f32,
    crease_deg: f32,
    a0: f32,
    a1: f32,
    inward: bool,
) -> Mesh {
    let n = profile.len();
    if n < 2 {
        return Mesh::default();
    }
    let full = (a1 - a0 - TAU).abs() < 1e-4;
    let r_ref = profile.iter().map(|p| p.1).fold(0.0f32, f32::max).max(1e-3);
    let mut len = vec![0.0f32; n];
    for i in 1..n {
        let d = Vec2::new(
            profile[i].0 - profile[i - 1].0,
            profile[i].1 - profile[i - 1].1,
        );
        len[i] = len[i - 1] + d.length();
    }
    // Split into smooth runs at creases.
    let cos_c = crease_deg.to_radians().cos();
    let mut runs = vec![0usize];
    for i in 1..n - 1 {
        let a = Vec2::new(
            profile[i].1 - profile[i - 1].1,
            profile[i].0 - profile[i - 1].0,
        );
        let b = Vec2::new(
            profile[i + 1].1 - profile[i].1,
            profile[i + 1].0 - profile[i].0,
        );
        if a.length() > 1e-6 && b.length() > 1e-6 && a.normalize().dot(b.normalize()) < cos_c {
            runs.push(i);
        }
    }
    runs.push(n - 1);
    let cols = if full { seg } else { seg + 1 };
    let angle = |j: usize| {
        if full {
            a0 + j as f32 / seg as f32 * TAU
        } else {
            a0 + (a1 - a0) * j as f32 / seg as f32
        }
    };
    let mut out = Mesh::default();
    for w in runs.windows(2) {
        let (i0, i1) = (w[0], w[1]);
        let rows: Vec<Vec<Vec3>> = (i0..=i1)
            .map(|i| {
                let (y, r) = profile[i];
                (0..cols)
                    .map(|j| {
                        let a = angle(j);
                        let rr = r * square_radius(a, square);
                        Vec3::new(a.cos() * rr, y, -a.sin() * rr)
                    })
                    .collect()
            })
            .collect();
        let mut m = grid(&rows, full, false, |i, j| {
            Vec2::new(angle(j) * r_ref, len[i0 + i])
        });
        // Outward from the profile's tangent: (dy, −dr) in (r, y) for a profile running
        // with the surface on its right.
        let (ya, ra) = profile[i0];
        let (yb, rb) = profile[i1];
        let t = Vec2::new(rb - ra, yb - ya);
        let expect = Vec2::new(t.y, -t.x);
        orient(&mut m, |p| {
            let radial = Vec3::new(p.x, 0.0, p.z).normalize_or(Vec3::X);
            let o = radial * expect.x + Vec3::Y * expect.y;
            if inward { -o } else { o }
        });
        // Rings that collapse onto the axis have no normal from the grid: use the axis.
        for v in &mut m.vertices {
            let nn = Vec3::from(v.normal);
            if !nn.is_finite() || nn.length_squared() < 0.5 {
                let s = if inward { -1.0 } else { 1.0 };
                v.normal = (Vec3::Y * expect.y.signum() * s).to_array();
            }
        }
        out.merge(&m);
    }
    out
}

/// A disc facing +Y (or −Y with `down`) at height `y`, radius `r0..r1`.
pub fn annulus(y: f32, r0: f32, r1: f32, seg: usize, down: bool) -> Mesh {
    let prof = if down {
        vec![(y, r0), (y, r1)]
    } else {
        vec![(y, r1), (y, r0)]
    };
    revolve(&prof, seg, 0.0, 89.0)
}

/// A closed ring loft: `rings[i]` are closed loops, faces pointing away from `center(i)`.
pub fn loft(rings: &[Vec<Vec3>], uv: impl Fn(usize, usize) -> Vec2) -> Mesh {
    let mut m = grid(rings, true, false, uv);
    // Orientation from the rings' centroids.
    let centers: Vec<Vec3> = rings
        .iter()
        .map(|r| r.iter().copied().sum::<Vec3>() / r.len().max(1) as f32)
        .collect();
    let mut score = 0.0;
    let mut k = 0usize;
    for (i, ring) in rings.iter().enumerate() {
        for _ in ring.iter() {
            if let Some(v) = m.vertices.get(k) {
                score += Vec3::from(v.normal).dot(Vec3::from(v.position) - centers[i]);
            }
            k += 1;
        }
        k += 1; // the grid duplicates the seam column
    }
    if score < 0.0 {
        flip_faces(&mut m);
    }
    m
}

/// A rounded box centred at `c` with half extents `h`.
pub fn rbox(c: Vec3, h: Vec3, r: f32) -> Mesh {
    toolkit::transformed(
        toolkit::rounded_box(h.max(Vec3::splat(1e-3)), r, 4),
        Mat4::from_translation(c),
    )
}

/// A rounded box turned by `q` about its centre `c`.
pub fn rbox_rot(c: Vec3, h: Vec3, r: f32, q: Quat) -> Mesh {
    toolkit::transformed(
        toolkit::rounded_box(h.max(Vec3::splat(1e-3)), r, 4),
        Mat4::from_rotation_translation(q, c),
    )
}

/// A capped cylinder from `a` to `b`.
pub fn rod(a: Vec3, b: Vec3, r: f32, sides: usize) -> Mesh {
    toolkit::tube(&[a, b], |_| r, sides, true)
}

/// A tube along a polyline with a constant radius.
pub fn pipe(path: &[Vec3], r: f32, sides: usize) -> Mesh {
    toolkit::tube(path, |_| r, sides, true)
}

/// A smooth path through `pts` (Catmull-Rom), `per` samples per span.
pub fn spline(pts: &[Vec3], per: usize) -> Vec<Vec3> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut out = Vec::new();
    for i in 0..pts.len() - 1 {
        let p0 = pts[i.saturating_sub(1)];
        let p1 = pts[i];
        let p2 = pts[i + 1];
        let p3 = pts[(i + 2).min(pts.len() - 1)];
        for k in 0..per {
            let t = k as f32 / per as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            out.push(
                0.5 * ((2.0 * p1)
                    + (-p0 + p2) * t
                    + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
                    + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3),
            );
        }
    }
    out.push(*pts.last().unwrap());
    out
}

/// Move a mesh.
pub fn moved(m: Mesh, at: Vec3) -> Mesh {
    toolkit::transformed(m, Mat4::from_translation(at))
}

/// Turn and move a mesh.
pub fn placed(m: Mesh, q: Quat, at: Vec3) -> Mesh {
    toolkit::transformed(m, Mat4::from_rotation_translation(q, at))
}

/// Scale a mesh about the origin.
pub fn scaled(m: Mesh, s: Vec3) -> Mesh {
    toolkit::transformed(m, Mat4::from_scale(s))
}

/// An airfoil panel between two chord lines: `le(t)` / `te(t)` are the leading and trailing
/// edge at span fraction `t`, `up` the thickness direction. The section is a NACA 4-digit
/// airfoil of `thickness` and `camber`, drawn only over the chord range `x0..x1` (0 = leading
/// edge) and span range `t0..t1`; open ends get flat caps. UVs: u along the span, v along
/// the chord, metres.
#[allow(clippy::too_many_arguments)]
pub fn airfoil(
    le: impl Fn(f32) -> Vec3,
    te: impl Fn(f32) -> Vec3,
    up: Vec3,
    thickness: f32,
    camber: f32,
    (x0, x1): (f32, f32),
    (t0, t1): (f32, f32),
    stations: usize,
    chord_pts: usize,
) -> Mesh {
    // Section loop: upper surface from x1 to x0, then lower from x0 back to x1 (cosine
    // spaced, dense at both ends of the range).
    let xs: Vec<f32> = (0..=chord_pts)
        .map(|k| {
            let s = k as f32 / chord_pts as f32;
            x0 + (x1 - x0) * 0.5 * (1.0 - (s * PI).cos())
        })
        .collect();
    let section = |t: f32| -> Vec<Vec3> {
        let (a, b) = (le(t), te(t));
        let chord = (b - a).length().max(1e-4);
        let dir = (b - a) / chord;
        let mut loop_pts = Vec::with_capacity(xs.len() * 2);
        let pt = |x: f32, upper: bool| {
            let (_, yu, yl) = naca_at(x.clamp(0.0, 1.0), thickness, camber, 0.4, 0.004);
            let y = if upper { yu } else { yl };
            a + dir * (x * chord) + up * (y * chord)
        };
        for &x in xs.iter().rev() {
            loop_pts.push(pt(x, true));
        }
        for &x in xs.iter().skip(1).take(xs.len().saturating_sub(2)) {
            loop_pts.push(pt(x, false));
        }
        loop_pts
    };
    let rings: Vec<Vec<Vec3>> = (0..=stations)
        .map(|i| section(t0 + (t1 - t0) * i as f32 / stations as f32))
        .collect();
    let span_len = (le(t1) - le(t0)).length();
    let m_ring = rings[0].len();
    let mut skin = grid(&rings, true, false, |i, j| {
        let s = i as f32 / stations as f32 * span_len;
        // Chord position of loop column j (upper first, then lower).
        let k = j % m_ring;
        let x = if k < xs.len() {
            xs[xs.len() - 1 - k]
        } else {
            xs[k - xs.len() + 1]
        };
        let t = t0 + (t1 - t0) * i as f32 / stations as f32;
        Vec2::new(s, x * (te(t) - le(t)).length())
    });
    // Faces away from the chord line.
    let mid = |t: f32| (le(t) + te(t)) * 0.5;
    let span = (le(t1) - le(t0)).normalize_or(Vec3::X);
    {
        let mut score = 0.0;
        for v in &skin.vertices {
            let p = Vec3::from(v.position);
            let t = ((p - le(t0)).dot(span) / span_len.max(1e-4)).clamp(0.0, 1.0);
            let c = mid(t0 + (t1 - t0) * t);
            score += Vec3::from(v.normal).dot(p - c);
        }
        if score < 0.0 {
            flip_faces(&mut skin);
        }
    }
    // Caps at both span ends (sections are convex enough for a fan).
    for (ring, outward) in [(&rings[0], -span), (&rings[rings.len() - 1], span)] {
        skin.merge(&toolkit::fan(ring, outward, |p| Vec2::new(p.x, p.z)));
    }
    skin
}

/// A flat quad facing `n` (centre `c`, half sizes along `u` and `n × u`).
pub fn quad(c: Vec3, n: Vec3, u: Vec3, half: Vec2) -> Mesh {
    let n = n.normalize_or(Vec3::Y);
    let u = (u - n * u.dot(n)).normalize_or(n.any_orthonormal_vector());
    let v = n.cross(u);
    let p = |a: f32, b: f32| c + u * (a * half.x) + v * (b * half.y);
    let verts = vec![
        Vertex::new(p(-1.0, -1.0), n, Vec2::new(0.0, 1.0)),
        Vertex::new(p(1.0, -1.0), n, Vec2::new(1.0, 1.0)),
        Vertex::new(p(1.0, 1.0), n, Vec2::new(1.0, 0.0)),
        Vertex::new(p(-1.0, 1.0), n, Vec2::new(0.0, 0.0)),
    ];
    Mesh::new(verts, vec![0, 1, 2, 0, 2, 3])
}

/// A rounded rectangle "decal" plate lying on a cylinder of radius `r` about +Y: centred at
/// angle `a` (from +X toward −Z) and height `y`, `w` wide (arc) and `h` tall, raised `lift`.
pub fn cyl_plate(r: f32, a: f32, y: f32, w: f32, h: f32, corner: f32, lift: f32) -> Mesh {
    lathe_plate(|_| r, a, y, w, h, corner, lift)
}

/// [`cyl_plate`] on a surface of revolution whose radius at height y is `radius(y)`, so the
/// plate follows a tapering nose.
pub fn lathe_plate(
    radius: impl Fn(f32) -> f32,
    a: f32,
    y: f32,
    w: f32,
    h: f32,
    corner: f32,
    lift: f32,
) -> Mesh {
    let nu = 10;
    let nv = 8;
    let r_mid = radius(y) + lift;
    let mut rows = Vec::new();
    for i in 0..=nv {
        let tv = i as f32 / nv as f32 * 2.0 - 1.0;
        let mut row = Vec::new();
        for j in 0..=nu {
            let tu = j as f32 / nu as f32 * 2.0 - 1.0;
            // Round the corners: pull the corner columns in.
            let edge = (tu.abs() - (1.0 - corner)).max(0.0) / corner.max(1e-3);
            let pv = tv * (1.0 - 0.3 * edge * edge * tv.abs().powi(4));
            let yy = y + pv * h * 0.5;
            let rr = radius(yy) + lift;
            let ang = a + tu * w * 0.5 / r_mid.max(1e-3);
            row.push(Vec3::new(ang.cos() * rr, yy, -ang.sin() * rr));
        }
        rows.push(row);
    }
    let mut m = grid(&rows, false, false, |i, j| {
        Vec2::new(j as f32 / nu as f32, i as f32 / nv as f32)
    });
    orient(&mut m, |p| Vec3::new(p.x, 0.0, p.z));
    m
}
