//! Parts of a launcher that comes home and of what it carries: a booster's folding landing
//! legs on their telescoping struts, grid fins, the two halves of a payload fairing, and
//! flat satellites that stack by the dozen.

use std::f32::consts::{FRAC_PI_2, PI};

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::Mesh;

use super::materials::Mat;
use super::parts::{Drawn, Mover, Paint, Piece};
use super::shapes::*;
use crate::craft::Params;
use crate::craft::geometry::{
    booster_leg_hinge, booster_leg_pad, booster_leg_thickness, nose_profile,
};
use crate::models::aircraft::toolkit::{self, merged};
use crate::rocket::deploy::Deployable;

fn piece(mat: Mat, mesh: Mesh) -> Piece {
    Piece { mat, mesh }
}

/// A box from its centre and three half-edge vectors (square to each other).
fn slab(c: Vec3, ex: Vec3, ey: Vec3, ez: Vec3) -> Mesh {
    let (lx, ly, lz) = (ex.length(), ey.length(), ez.length());
    merged([
        quad(c + ex, ex, ey, Vec2::new(ly, lz)),
        quad(c - ex, -ex, ey, Vec2::new(ly, lz)),
        quad(c + ey, ey, ez, Vec2::new(lz, lx)),
        quad(c - ey, -ey, ez, Vec2::new(lz, lx)),
        quad(c + ez, ez, ex, Vec2::new(lx, ly)),
        quad(c - ez, -ez, ex, Vec2::new(lx, ly)),
    ])
}

/// A folding booster leg, drawn folded: a tapering carbon shell up the stage's side from its
/// hinge, a foot pad at its tip, and the telescoping strut that pushes it out.
pub fn booster_leg(d: &mut Drawn, p: &Params, paint: Paint) {
    let (l, w) = (p.get("length"), p.get("width"));
    let swing = p.get("swing_deg").to_radians();
    let t = booster_leg_thickness(l);
    let hinge = booster_leg_hinge(p);
    // Shell: flat oval sections, wide and deep at the hinge, slim at the tip.
    let n_ring = 14;
    let n_side = 20;
    let rings: Vec<Vec<Vec3>> = (0..=n_ring)
        .map(|i| {
            let s = i as f32 / n_ring as f32;
            // Broad and blunt at the hinge, rounded off at the tip.
            let end = (1.0 - s.powi(10)).max(0.02).sqrt() * (0.8 + 0.2 * (s / 0.05).min(1.0));
            let half_w = 0.5 * w * (1.0 - 0.62 * s) * end;
            let half_t = 0.5 * t * (1.0 - 0.45 * s) * end;
            (0..n_side)
                .map(|j| {
                    let a = j as f32 / n_side as f32 * 2.0 * PI;
                    let sq = toolkit::superellipse(a, 3.0);
                    Vec3::new(hinge.x + sq.y * half_t, s * l, sq.x * half_w)
                })
                .collect()
        })
        .collect();
    let mut shell = loft(&rings, |i, j| {
        Vec2::new(
            j as f32 / n_side as f32 * w * 2.0,
            i as f32 / n_ring as f32 * l,
        )
    });
    for (ring, out) in [(&rings[0], Vec3::NEG_Y), (&rings[n_ring], Vec3::Y)] {
        shell.merge(&toolkit::fan(ring, out, |q| Vec2::new(q.x, q.z)));
    }
    // Foot pad: level once the leg is down, so tipped back by the swing while folded.
    let pad = booster_leg_pad(l);
    let tip = hinge + Vec3::Y * l;
    let level = Quat::from_rotation_z(swing);
    let foot = placed(
        revolve(
            &[
                (-pad * 0.2, 0.0),
                (-pad * 0.2, pad * 0.92),
                (-pad * 0.08, pad),
                (pad * 0.1, pad * 0.55),
                (pad * 0.1, 0.0),
            ],
            28,
            0.0,
            40.0,
        ),
        level,
        tip,
    );
    // A painted band near the tip, as legs carry.
    let band_at = 0.82;
    let band = slab(
        Vec3::new(hinge.x + t * 0.3, l * band_at, 0.0),
        Vec3::X * (t * 0.012),
        Vec3::Y * (l * 0.03),
        Vec3::Z * (0.5 * w * (1.0 - 0.62 * band_at) * 0.8),
    );
    d.movers.push(Mover::Swing {
        what: Deployable::Legs,
        pivot: hinge,
        axis: Vec3::Z,
        angle: -swing,
        pieces: vec![
            piece(Mat::Carbon, shell),
            piece(Mat::Gunmetal, foot),
            piece(Mat::Satin(paint.own), band),
        ],
    });
    // The strut: from a bracket on the stage to the leg's inner face.
    let anchor = Vec3::new(0.1, l * 0.62, 0.0);
    let r = 0.035 + 0.011 * l;
    d.movers.push(Mover::Strut {
        what: Deployable::Legs,
        anchor,
        pivot: hinge,
        axis: Vec3::Z,
        angle: -swing,
        tip: Vec3::new(hinge.x, l * 0.8, 0.0),
        pieces: vec![piece(Mat::Aluminium, rod(Vec3::ZERO, Vec3::Y, r, 18))],
    });
    // Hinge lugs and the strut's bracket stay on the stage.
    for s in [-1.0f32, 1.0] {
        d.fixed.push(piece(
            Mat::Gunmetal,
            rbox(
                Vec3::new(hinge.x * 0.5, 0.0, s * w * 0.36),
                Vec3::new(hinge.x * 0.6, t * 0.32, w * 0.07),
                t * 0.08,
            ),
        ));
    }
    d.fixed.push(piece(
        Mat::Gunmetal,
        rbox(anchor, Vec3::new(0.1, r * 1.6, r * 1.6), r * 0.3),
    ));
}

/// A grid fin, drawn folded down the stage's side: a frame, a diagonal lattice and its
/// hinge yoke.
pub fn grid_fin(d: &mut Drawn, p: &Params, _paint: Paint) {
    let (s, w, c) = (p.get("size"), p.get("width"), p.get("chord"));
    let cells = p.get("cells").round().max(2.0);
    let x0 = 0.06;
    let xc = x0 + c * 0.5;
    let frame = 0.025 + 0.012 * s;
    let wall = 0.008 + 0.004 * s;
    let ex = Vec3::X * (c * 0.5);
    let mut m = Mesh::default();
    // Frame: two sides, the root bar and the outer edge.
    for z in [-1.0f32, 1.0] {
        m.merge(&slab(
            Vec3::new(xc, -s * 0.5, z * (w * 0.5 - frame * 0.5)),
            ex,
            Vec3::Y * (s * 0.5),
            Vec3::Z * (frame * 0.5),
        ));
    }
    for y in [-frame * 0.5, -s + frame * 0.5] {
        m.merge(&slab(
            Vec3::new(xc, y, 0.0),
            ex,
            Vec3::Y * (frame * 0.5),
            Vec3::Z * (w * 0.5),
        ));
    }
    // Lattice: walls on both diagonals, each clipped to the frame's inside.
    let (y_lo, y_hi) = (-s + frame, -frame);
    let (z_lo, z_hi) = (-w * 0.5 + frame, w * 0.5 - frame);
    let step = (z_hi - z_lo) / cells;
    for dir in [1.0f32, -1.0] {
        // Lines z = z0 + dir (y − y_hi), one per step of z0.
        let reach = y_hi - y_lo;
        let first = (-(reach / step).ceil()) as i32 - 1;
        let last = cells as i32 + (reach / step).ceil() as i32 + 1;
        for k in first..=last {
            let z0 = z_lo + k as f32 * step;
            // Parameter u = y_hi − y, from 0 to reach; z = z0 − dir·u.
            let (mut u0, mut u1) = (0.0f32, reach);
            // z_lo ≤ z0 − dir u ≤ z_hi.
            let (a, b) = ((z0 - z_hi) * dir, (z0 - z_lo) * dir);
            u0 = u0.max(a.min(b));
            u1 = u1.min(a.max(b));
            if u1 - u0 < step * 0.15 {
                continue;
            }
            let pa = Vec3::new(xc, y_hi - u0, z0 - dir * u0);
            let pb = Vec3::new(xc, y_hi - u1, z0 - dir * u1);
            let along = (pb - pa) * 0.5;
            let across = Vec3::X.cross(along).normalize_or(Vec3::Z) * (wall * 0.5);
            m.merge(&slab((pa + pb) * 0.5, ex, along, across));
        }
    }
    let pivot = Vec3::new(x0, 0.0, 0.0);
    d.movers.push(Mover::Swing {
        what: Deployable::Fins,
        pivot,
        axis: Vec3::Z,
        angle: FRAC_PI_2,
        pieces: vec![piece(Mat::Aluminium, m)],
    });
    // The yoke and actuator housing on the stage.
    d.fixed.push(piece(
        Mat::Gunmetal,
        rbox(
            Vec3::new(x0 * 0.6, frame, 0.0),
            Vec3::new(x0 * 0.9, frame * 2.2, w * 0.2),
            frame * 0.5,
        ),
    ));
    d.fixed.push(piece(
        Mat::Gunmetal,
        rod(
            Vec3::new(x0, 0.0, -w * 0.24),
            Vec3::new(x0, 0.0, w * 0.24),
            frame * 0.9,
            14,
        ),
    ));
}

/// The (y, radius) outline of a fairing: a straight barrel, then a von Kármán nose.
pub fn fairing_profile(p: &Params) -> Vec<(f32, f32)> {
    let (r, l) = (p.get("radius"), p.get("length"));
    let nose = p.get("nose").clamp(0.05, 0.95) * l;
    let barrel = l - nose;
    let mut out = vec![(0.0, r), (barrel, r)];
    let n = 28;
    for k in 1..=n {
        let t = k as f32 / n as f32;
        let rr = r * nose_profile(3, t, nose / r.max(1e-3));
        out.push((barrel + t * nose, if k == n { 0.0 } else { rr.max(0.004) }));
    }
    out
}

/// One half of a clamshell fairing: the outer skin in the craft's paint, a dark lining, and
/// rims along the split. The shell's axis runs `radius` behind the part's mount.
pub fn fairing(d: &mut Drawn, p: &Params, paint: Paint) {
    let r = p.get("radius");
    let profile = fairing_profile(p);
    let seg = (24.0 + r * 6.0) as usize;
    let back = Vec3::new(-r, 0.0, 0.0);
    let skin = match p.choice("finish") {
        1 => Mat::Stainless,
        2 => Mat::Foam,
        3 => Mat::Aluminium,
        4 => Mat::Carbon,
        _ => Mat::Panels(paint.own),
    };
    let wall = (0.02 + 0.012 * r).min(0.12);
    d.fixed.push(piece(
        skin,
        moved(
            revolve_arc(&profile, seg, 0.0, 40.0, -FRAC_PI_2, FRAC_PI_2, false),
            back,
        ),
    ));
    let inner: Vec<(f32, f32)> = profile
        .iter()
        .map(|&(y, rr)| (y, (rr - wall).max(0.002)))
        .collect();
    d.fixed.push(piece(
        Mat::Trim,
        moved(
            revolve_arc(&inner, seg, 0.0, 40.0, -FRAC_PI_2, FRAC_PI_2, true),
            back,
        ),
    ));
    // Rims: the split edges (z = ±radius side) and the base ring's half.
    let mut rim = Mesh::default();
    for side in [-1.0f32, 1.0] {
        let rows: Vec<Vec<Vec3>> = profile
            .iter()
            .zip(&inner)
            .map(|(&(y, ro), &(_, ri))| {
                vec![Vec3::new(-r, y, side * ro), Vec3::new(-r, y, side * ri)]
            })
            .collect();
        let mut m = toolkit::grid(&rows, false, false, |i, j| {
            Vec2::new(j as f32 * wall, rows[i][0].y)
        });
        orient(&mut m, |_| Vec3::NEG_X);
        rim.merge(&m);
    }
    let base_rows: Vec<Vec<Vec3>> = (0..=seg)
        .map(|j| {
            let a = -FRAC_PI_2 + PI * j as f32 / seg as f32;
            vec![
                Vec3::new(-r + a.cos() * r, 0.0, -a.sin() * r),
                Vec3::new(-r + a.cos() * (r - wall), 0.0, -a.sin() * (r - wall)),
            ]
        })
        .collect();
    let mut base = toolkit::grid(&base_rows, false, false, |i, j| {
        Vec2::new(i as f32 * 0.2, j as f32 * wall)
    });
    orient(&mut base, |_| Vec3::NEG_Y);
    rim.merge(&base);
    d.fixed.push(piece(Mat::Aluminium, rim));
}

/// A flat satellite: a bus with a phased-array face, a folded solar wing along one edge,
/// gold-foiled avionics along the other and a hold-down post at each corner. Everything
/// stays within its thickness, so they stack.
pub fn satellite(d: &mut Drawn, p: &Params, _paint: Paint) {
    let (w, dp, t) = (p.get("width"), p.get("depth"), p.get("thickness"));
    let (hw, hd) = (w * 0.5, dp * 0.5);
    let post = (t * 0.45).min(0.09);
    // Bus: the lower two thirds.
    let bus_h = t * 0.66;
    d.fixed.push(piece(
        Mat::Aluminium,
        rbox(
            Vec3::new(0.0, bus_h * 0.5, 0.0),
            Vec3::new(hw - post, bus_h * 0.5, hd - post * 0.4),
            t * 0.06,
        ),
    ));
    // Phased-array tiles on top.
    let tiles = 4;
    let tile_w = (w * 0.56) / tiles as f32;
    for k in 0..tiles {
        let x = -w * 0.28 + (k as f32 + 0.5) * tile_w - w * 0.12;
        d.fixed.push(piece(
            Mat::Satin(0xdadcd6),
            rbox(
                Vec3::new(x, bus_h + t * 0.07, -dp * 0.04),
                Vec3::new(tile_w * 0.46, t * 0.07, dp * 0.3),
                t * 0.03,
            ),
        ));
    }
    // Folded solar wing along the +X edge, on a hinge.
    d.fixed.push(piece(
        Mat::Solar,
        rbox(
            Vec3::new(hw - post - w * 0.1, bus_h + t * 0.14, 0.0),
            Vec3::new(w * 0.09, t * 0.14, hd - post * 1.2),
            t * 0.02,
        ),
    ));
    d.fixed.push(piece(
        Mat::Gunmetal,
        rod(
            Vec3::new(hw - post - w * 0.2, bus_h + t * 0.05, -hd * 0.8),
            Vec3::new(hw - post - w * 0.2, bus_h + t * 0.05, hd * 0.8),
            t * 0.05,
            10,
        ),
    ));
    // Gold-foiled avionics and tank bay along the back edge.
    d.fixed.push(piece(
        Mat::Gold,
        rbox(
            Vec3::new(-w * 0.1, bus_h + t * 0.1, hd - post - dp * 0.07),
            Vec3::new(w * 0.3, t * 0.1, dp * 0.06),
            t * 0.04,
        ),
    ));
    // Thruster on the back face.
    d.fixed.push(piece(
        Mat::Gunmetal,
        placed(
            revolve(
                &[(0.0, t * 0.08), (t * 0.3, t * 0.2), (t * 0.3, 0.0)],
                16,
                0.0,
                40.0,
            ),
            Quat::from_rotation_x(FRAC_PI_2),
            Vec3::new(-w * 0.3, bus_h * 0.5, hd - post * 0.4),
        ),
    ));
    // Hold-down posts through the stack.
    for (sx, sz) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        d.fixed.push(piece(
            Mat::Gunmetal,
            rod(
                Vec3::new(sx * (hw - post), 0.0, sz * (hd - post)),
                Vec3::new(sx * (hw - post), t, sz * (hd - post)),
                post,
                12,
            ),
        ));
    }
}
