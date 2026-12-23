//! What a beast's den is strewn with, for games' caves and lairs: long bones with their knuckled
//! ends, ribs, back bones, a sheep's skull with its curled horns and its jaw lying apart, a
//! picked ribcage on its spine, a dragged-in fleece, and the trodden straw beds where the
//! pack lies up.
//!
//! Pieces go into an [`outbuilding::Kit`](crate::outbuilding::Kit) like the room and yard
//! pieces, each in its own frame lying on the floor at y = 0 (front toward +Z unless said);
//! the game keeps its colliders.

use std::f32::consts::{PI, TAU};

use engine::core::math::Rng;
use engine::prelude::*;
use engine::render::Vertex;

use crate::outbuilding::Kit;
use crate::village::{Mb, Part};

/// Bone a season old: sun-and-damp yellowed white.
const BONE: Vec3 = Vec3::new(0.76, 0.71, 0.58);
/// Bone long in the dirt.
const OLD_BONE: Vec3 = Vec3::new(0.5, 0.45, 0.35);
/// Horn: grey-brown, darker toward the tip.
const HORN: Vec3 = Vec3::new(0.44, 0.38, 0.3);
/// Shadow in the hollows (eye sockets, nose, the marrow of a split bone).
const HOLLOW: Vec3 = Vec3::new(0.07, 0.06, 0.05);
/// A dirty fleece: greasy cream with grey matted locks.
const WOOL: Vec3 = Vec3::new(0.74, 0.69, 0.58);
const MATTED: Vec3 = Vec3::new(0.46, 0.43, 0.37);
/// Straw and dead bracken dragged in for bedding, trodden flat and dark.
const BEDDING: Vec3 = Vec3::new(0.58, 0.47, 0.3);
const BEDDING_OLD: Vec3 = Vec3::new(0.33, 0.28, 0.2);
/// Grey wolf hair shed on the bed.
const SHED_HAIR: Vec3 = Vec3::new(0.42, 0.4, 0.37);

/// A bone colour somewhere between fresh and long in the dirt.
fn bone_col(rng: &mut Rng) -> Vec3 {
    BONE.lerp(OLD_BONE, rng.range(0.0, 1.0f32).powf(1.6)) * rng.range(0.9, 1.06)
}

/// Orthonormal axes with the first along `t`.
fn axes(t: Vec3) -> [Vec3; 3] {
    let t = t.normalize_or(Vec3::X);
    let side = if t.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
    let n = t.cross(side).normalize();
    [t, n, t.cross(n)]
}

/// An ellipsoid with half extents `r` along `ax`, smooth normals, its skin pushed in and out
/// by up to `lumps` of its size.
#[allow(clippy::too_many_arguments)]
fn ellipsoid(m: &mut Mb, c: Vec3, ax: [Vec3; 3], r: Vec3, col: Vec3, lumps: f32, seed: u64) {
    let fine = !m.far && r.max_element() > 0.05;
    let (verts, idx) = crate::meshgen::icosphere(if fine { 2 } else { 1 });
    let b = m.mesh.vertices.len() as u32;
    let mut rng = Rng::new(seed ^ 0x0e11_0000);
    let (o1, o2) = (rng.range(0.0, TAU), rng.range(0.0, TAU));
    for d in &verts {
        let k = 1.0
            + lumps * ((d.x * 5.0 + o1).sin() * (d.z * 4.0 + o2).cos() + 0.5 * (d.y * 7.0).sin());
        let l = *d * r * k;
        let p = c + ax[0] * l.x + ax[1] * l.y + ax[2] * l.z;
        let nl = (*d / r).normalize_or(*d);
        let n = (ax[0] * nl.x + ax[1] * nl.y + ax[2] * nl.z).normalize_or(Vec3::Y);
        m.mesh
            .vertices
            .push(Vertex::new(p, n, Vec2::new(l.x + l.y, l.z)).with_color(col.extend(1.0)));
    }
    m.mesh.indices.extend(idx.iter().map(|i| i + b));
}

/// A limb bone from `a` to `b`, `r` thick in its shaft: a shaft bowed a little and flaring to
/// knuckled ends, a ball at one end and twin knuckles at the other. `split` leaves it broken
/// off part way, its marrow showing.
pub fn long_bone(m: &mut Mb, a: Vec3, b: Vec3, r: f32, col: Vec3, split: bool, seed: u64) {
    let mut rng = Rng::new(seed ^ 0xb0e5_0000);
    let [t, n, s] = axes(b - a);
    let len = a.distance(b);
    let bow = len * rng.range(0.02, 0.05);
    let bowdir = (n * rng.range(-1.0, 1.0) + s * rng.range(-1.0, 1.0)).normalize_or(n);
    let end = if split { rng.range(0.55, 0.8) } else { 1.0 };
    let steps = 14;
    let path: Vec<Vec3> = (0..=steps)
        .map(|i| {
            let u = i as f32 / steps as f32 * end;
            a + t * (len * u) + bowdir * (bow * (u * PI).sin())
        })
        .collect();
    let flare = move |u: f32| {
        let u = u * end;
        let e = (1.0 - (u * 2.0 - 1.0).abs()).min(1.0);
        // Thick ends falling to the shaft over the first and last fifth.
        let k = (1.0 - (e / 0.22).min(1.0)).powi(2);
        r * (1.0 + 0.95 * k)
    };
    m.sweep(&path, &flare, 9, col, true);
    // The ball of the hip end and the twin knuckles of the knee end.
    m.ball(a - t * (r * 0.6) + n * (r * 0.5), r * 1.35, 10, col * 1.03);
    if split {
        // The broken end: a jagged lip round the dark marrow.
        let tip = path[steps];
        let lip = flare(1.0);
        m.blob(tip + t * (r * 0.05), Vec3::splat(lip * 0.62), HOLLOW, seed);
        for k in 0..3 {
            let ang = k as f32 / 3.0 * TAU + rng.range(0.0, 1.0);
            let off = (n * ang.cos() + s * ang.sin()) * lip * 0.75;
            m.cbox(
                tip + off + t * (r * 0.9),
                axes(t),
                Vec3::new(r * rng.range(0.7, 1.4), r * 0.18, r * 0.35),
                0.0,
                col,
                0,
            );
        }
    } else {
        for side in [-1.0f32, 1.0] {
            m.ball(b + t * (r * 0.4) + s * (side * r * 0.75), r * 1.05, 8, col);
        }
    }
}

/// A rib from `root` curving away along `out` (the way it leaves the spine) and bending down
/// toward `down` over `len`: thin, flattened toward its tip.
pub fn rib(m: &mut Mb, root: Vec3, out: Vec3, down: Vec3, len: f32, r: f32, col: Vec3) {
    let out = out.normalize_or(Vec3::X);
    let down = (down - out * down.dot(out)).normalize_or(Vec3::NEG_Y);
    let steps = 10;
    let path: Vec<Vec3> = (0..=steps)
        .map(|i| {
            let u = i as f32 / steps as f32;
            let ang = u * 1.9;
            let rad = len / 1.9;
            let p = root + out * (ang.sin() * rad) + down * ((1.0 - ang.cos()) * rad);
            // Where it reaches the floor it lies along it.
            Vec3::new(p.x, p.y.max(r), p.z)
        })
        .collect();
    m.sweep(&path, &|u: f32| r * (1.15 - 0.55 * u), 6, col, true);
}

/// A back bone along `along` at `c`, `r` across its body: a short drum with the spine plate
/// standing up over it and a wing out to each side.
pub fn vertebra(m: &mut Mb, c: Vec3, along: Vec3, up: Vec3, r: f32, col: Vec3) {
    let along = along.normalize_or(Vec3::X);
    let up = (up - along * up.dot(along)).normalize_or(Vec3::Y);
    let side = along.cross(up);
    m.sweep(
        &[c - along * (r * 0.55), c + along * (r * 0.55)],
        &|_| r,
        8,
        col,
        true,
    );
    m.cbox(
        c + up * (r * 1.6),
        [up, along, side],
        Vec3::new(r * 0.9, r * 0.4, r * 0.18),
        r * 0.06,
        col * 0.96,
        0,
    );
    for k in [-1.0f32, 1.0] {
        m.cbox(
            c + side * (k * r * 1.4) + up * (r * 0.3),
            [side, along, up],
            Vec3::new(r * 0.75, r * 0.3, r * 0.15),
            r * 0.05,
            col * 0.97,
            0,
        );
    }
}

/// A sheep's skull at the frame origin lying on the floor, nose toward +Z, `s` long: the
/// rounded braincase, the long tapering face with its nose hollow, deep sockets, the horns
/// curling round past the cheeks (`horns`), the jaw lying beside it.
pub fn sheep_skull(k: &mut Kit, s: f32, horns: bool, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x5c01_0000);
    let col = bone_col(&mut rng);
    let m = k.get(Part::Plaster);
    // Braincase, then the face reaching forward and down to the nose.
    let brain = Vec3::new(0.0, s * 0.24, -s * 0.22);
    ellipsoid(
        m,
        brain,
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(s * 0.27, s * 0.23, s * 0.3),
        col,
        0.04,
        seed,
    );
    let face_dir = Vec3::new(0.0, -0.32, 1.0).normalize();
    let path: Vec<Vec3> = (0..=8)
        .map(|i| brain + face_dir * (s * 0.72 * i as f32 / 8.0) + Vec3::Y * (s * 0.04))
        .collect();
    m.sweep(&path, &|u: f32| s * (0.22 - 0.13 * u), 10, col, true);
    // Cheek bones flaring under the sockets.
    for side in [-1.0f32, 1.0] {
        ellipsoid(
            m,
            brain + Vec3::new(side * s * 0.2, -s * 0.06, s * 0.2),
            axes(Vec3::new(side * 0.25, -0.1, 1.0)),
            Vec3::new(s * 0.16, s * 0.07, s * 0.06),
            col * 0.97,
            0.05,
            seed + side as u64,
        );
    }
    // The hollows: sockets, the nose opening, the hole under the braincase.
    for side in [-1.0f32, 1.0] {
        ellipsoid(
            m,
            brain + Vec3::new(side * s * 0.215, s * 0.03, s * 0.17),
            axes(Vec3::new(side * 0.5, 0.15, 1.0)),
            Vec3::new(s * 0.075, s * 0.07, s * 0.04),
            HOLLOW,
            0.0,
            seed,
        );
    }
    let nose = brain + face_dir * (s * 0.72) + Vec3::Y * (s * 0.06);
    ellipsoid(
        m,
        nose + Vec3::new(0.0, s * 0.035, -s * 0.06),
        axes(face_dir),
        Vec3::new(s * 0.12, s * 0.045, s * 0.06),
        HOLLOW,
        0.0,
        seed,
    );
    // Teeth: a row of worn molars along each side of the upper jaw.
    for side in [-1.0f32, 1.0] {
        for i in 0..5 {
            let u = 0.25 + 0.09 * i as f32;
            let p = brain
                + face_dir * (s * 0.72 * u)
                + Vec3::new(side * s * 0.12, -s * 0.13 + s * 0.05 * u, 0.0);
            m.cbox(
                p,
                axes(face_dir),
                Vec3::new(s * 0.035, s * 0.03, s * 0.025),
                s * 0.008,
                col * 0.85,
                0,
            );
        }
    }
    // The jaw, fallen off and lying on its side beside it.
    let jaw_at = Vec3::new(s * rng.range(0.45, 0.6), 0.0, s * rng.range(0.0, 0.25));
    let jaw_yaw = rng.range(-0.5, 0.5);
    let jt = Vec3::new(jaw_yaw.sin(), 0.0, jaw_yaw.cos());
    let jn = Vec3::Y.cross(jt);
    let jaw: Vec<Vec3> = (0..=7)
        .map(|i| {
            let u = i as f32 / 7.0;
            jaw_at + jt * (s * 0.75 * u) + Vec3::Y * (s * 0.03) + jn * (s * 0.05 * (u * PI).sin())
        })
        .collect();
    m.sweep(&jaw, &|u: f32| s * (0.05 - 0.02 * u), 6, col * 0.98, true);
    // Its back branch rising to the hinge.
    m.cbox(
        jaw_at - jt * (s * 0.02) + Vec3::Y * (s * 0.04),
        [jt, jn, Vec3::Y],
        Vec3::new(s * 0.09, s * 0.025, s * 0.06),
        s * 0.01,
        col * 0.98,
        0,
    );
    if horns {
        // Curling back, out and down past each cheek: a spiral tapering to its tip.
        let hm = k.get(Part::Stone);
        for side in [-1.0f32, 1.0] {
            let root = brain + Vec3::new(side * s * 0.18, s * 0.2, s * 0.02);
            let turns = rng.range(0.85, 1.05);
            let path: Vec<Vec3> = (0..=22)
                .map(|i| {
                    let u = i as f32 / 22.0;
                    let ang = u * turns * TAU;
                    let rad = s * (0.24 - 0.1 * u);
                    // The coil's axis runs out sideways; it starts going up and back.
                    let c = Vec3::new(side * s * (0.06 + 0.22 * u), 0.0, 0.0);
                    root + c + Vec3::new(0.0, ang.sin() * rad, -(1.0 - ang.cos()) * rad * 0.9)
                })
                .collect();
            hm.sweep(
                &path,
                &|u: f32| s * (0.09 - 0.075 * u),
                9,
                HORN * rng.range(0.85, 1.0),
                true,
            );
        }
    }
}

/// A picked carcass: the spine lying along x, `len` long, with ribs curling up and over from
/// it (some snapped short, some fallen away), the hip bones at one end, a shoulder blade
/// dropped by it.
pub fn ribcage(k: &mut Kit, len: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x41b5_0000);
    let col = bone_col(&mut rng);
    let m = k.get(Part::Plaster);
    let r = len * 0.035;
    // Lying on its side a little, so the ribs of one side arch up and the other's lie flat.
    let roll = rng.range(0.25, 0.6);
    let up = Vec3::new(0.0, roll.cos(), roll.sin());
    let side = Vec3::X.cross(up);
    let n = (len / (r * 2.3)) as usize;
    for i in 0..n {
        let x = -len * 0.5 + (i as f32 + 0.5) * len / n as f32;
        let c = Vec3::new(x, r * 1.1 + 0.002, 0.0) + Vec3::Y * (0.004 * (i as f32 * 1.7).sin());
        vertebra(m, c, Vec3::X, up, r, col * rng.range(0.95, 1.04));
    }
    // Ribs over the front two thirds, longest in the middle.
    let ribs = (n * 2 / 3).max(4);
    for i in 0..ribs {
        let x = -len * 0.45 + i as f32 * len * 0.62 / ribs as f32;
        let u = i as f32 / ribs as f32;
        let full = len * (0.38 + 0.25 * (u * PI).sin());
        for k in [-1.0f32, 1.0] {
            let snap = rng.range(0.0, 1.0f32);
            if snap < 0.12 {
                continue;
            }
            let l = if snap < 0.35 {
                full * rng.range(0.3, 0.6)
            } else {
                full
            };
            let root = Vec3::new(x, r * 1.8, 0.0) + up * (r * 0.6) + side * (k * r * 1.2);
            // Up and out, then over and down toward the floor.
            let out = (up * 0.8 + side * k * 0.7 + Vec3::X * rng.range(-0.08, 0.08)).normalize();
            rib(
                m,
                root,
                out,
                -up + side * (k * 0.25),
                l,
                r * 0.42,
                col * rng.range(0.92, 1.03),
            );
        }
    }
    // Hip bones: a broad wing out each side at the back end.
    let hip = Vec3::new(len * 0.42, r * 1.6, 0.0);
    for k in [-1.0f32, 1.0] {
        ellipsoid(
            m,
            hip + side * (k * r * 2.2) + up * (r * 0.5),
            axes(Vec3::new(0.6, 0.0, 0.0) + side * k * 0.8),
            Vec3::new(len * 0.09, r * 0.45, len * 0.06),
            col * 0.96,
            0.12,
            seed + k as u64 + 7,
        );
    }
    // A shoulder blade dropped beside it.
    let blade = Vec3::new(
        -len * rng.range(0.15, 0.35),
        0.012,
        len * rng.range(0.32, 0.42),
    );
    let yaw = rng.range(0.0, TAU);
    ellipsoid(
        m,
        blade,
        [
            Vec3::new(yaw.cos(), 0.0, -yaw.sin()),
            Vec3::Y,
            Vec3::new(yaw.sin(), 0.0, yaw.cos()),
        ],
        Vec3::new(len * 0.13, 0.008, len * 0.07),
        col,
        0.1,
        seed + 31,
    );
}

/// A scatter of bones over a `w` by `d` floor (more toward its middle): long bones, some
/// split for their marrow, loose ribs, back bones, and splinters gnawed off them.
pub fn bone_scatter(k: &mut Kit, w: f32, d: f32, count: usize, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x5ca7_0000);
    let m = k.get(Part::Plaster);
    for i in 0..count {
        let a = rng.range(0.0, TAU);
        let u = rng.range(0.0, 1.0f32).powf(0.8);
        let c = Vec3::new(a.cos() * u * w * 0.5, 0.0, a.sin() * u * d * 0.5);
        let yaw = rng.range(0.0, TAU);
        let t = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
        let col = bone_col(&mut rng);
        match i % 7 {
            0 | 3 => {
                let len = rng.range(0.18, 0.4);
                let r = len * rng.range(0.06, 0.08);
                let lift = r * 1.9;
                long_bone(
                    m,
                    c - t * (len * 0.5) + Vec3::Y * lift,
                    c + t * (len * 0.5) + Vec3::Y * (lift * rng.range(0.6, 1.4)),
                    r,
                    col,
                    rng.range(0.0, 1.0f32) < 0.4,
                    seed.wrapping_add(i as u64 * 31),
                );
            }
            1 | 4 => {
                let len = rng.range(0.16, 0.34);
                let side = Vec3::Y.cross(t);
                rib(
                    m,
                    c - t * (len * 0.45) + Vec3::Y * 0.012,
                    t,
                    side * if i % 2 == 0 { 1.0 } else { -1.0 },
                    len,
                    0.008,
                    col,
                );
            }
            2 => {
                let r = rng.range(0.018, 0.03);
                let up = (Vec3::Y + t * rng.range(-0.9, 0.9)).normalize();
                vertebra(m, c + Vec3::Y * r, t, up, r, col);
            }
            _ => {
                // Splinters.
                for _ in 0..3 {
                    let off = Vec3::new(rng.range(-0.08, 0.08), 0.0, rng.range(-0.08, 0.08));
                    let y2 = rng.range(0.0, TAU);
                    let l = rng.range(0.03, 0.08);
                    m.cbox(
                        c + off + Vec3::Y * 0.006,
                        axes(Vec3::new(y2.cos(), rng.range(-0.1, 0.1), -y2.sin())),
                        Vec3::new(l * 0.5, 0.006, 0.004),
                        0.0,
                        col * 0.95,
                        0,
                    );
                }
            }
        }
    }
}

/// A fleece dragged in and torn at: an uneven pelt `w` by `d` lying rumpled, its locks matted
/// grey, a torn edge, tufts pulled from it lying round.
pub fn fleece(k: &mut Kit, w: f32, d: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0xf1ee_0000);
    let m = k.get(Part::Plaster);
    // The pelt: a grid draped over the floor in folds, its outline ragged.
    let (nx, nz) = (14usize, 11usize);
    let o = [
        rng.range(0.0, TAU),
        rng.range(0.0, TAU),
        rng.range(0.0, TAU),
    ];
    let edge =
        |a: f32| 1.0 - 0.18 * ((a * 3.0 + o[0]).sin() * 0.6 + (a * 7.0 + o[1]).sin() * 0.4).abs();
    let pos = |i: usize, j: usize| {
        let (u, v) = (
            i as f32 / nx as f32 * 2.0 - 1.0,
            j as f32 / nz as f32 * 2.0 - 1.0,
        );
        let a = v.atan2(u);
        let s = (u.abs().max(v.abs())) * edge(a);
        let dir = Vec2::new(a.cos(), a.sin());
        let x = dir.x * s * w * 0.5;
        let z = dir.y * s * d * 0.5;
        let fold =
            0.035 * ((x * 9.0 + o[2]).sin() * (z * 7.0).cos()).max(-0.2) + 0.03 * (1.0 - s * s);
        Vec3::new(x, 0.012 + fold.max(0.0), z)
    };
    let b = m.mesh.vertices.len() as u32;
    for j in 0..=nz {
        for i in 0..=nx {
            let p = pos(i, j);
            let grime =
                ((p.x * 13.0 + o[0]).sin() * (p.z * 11.0 + o[1]).cos() * 0.5 + 0.5).powf(2.0);
            let col = WOOL.lerp(MATTED, grime * 0.8) * rng.range(0.92, 1.04);
            m.mesh.vertices.push(
                Vertex::new(p, Vec3::Y, Vec2::new(p.x * 3.0, p.z * 3.0))
                    .with_color(col.extend(1.0)),
            );
        }
    }
    let row = nx as u32 + 1;
    for j in 0..nz as u32 {
        for i in 0..nx as u32 {
            let a = b + j * row + i;
            m.mesh
                .indices
                .extend_from_slice(&[a, a + row, a + 1, a + 1, a + row, a + row + 1]);
        }
    }
    // Normals from the draped surface.
    for j in 0..=nz {
        for i in 0..=nx {
            let px = pos((i + 1).min(nx), j) - pos(i.saturating_sub(1), j);
            let pz = pos(i, (j + 1).min(nz)) - pos(i, j.saturating_sub(1));
            let n = pz.cross(px).normalize_or(Vec3::Y);
            let n = if n.y < 0.0 { -n } else { n };
            m.mesh.vertices[(b as usize) + j * (nx + 1) + i].normal = n.to_array();
        }
    }
    // Locks: clumps of wool over it, denser in the middle, grey where they are matted.
    let locks = (w * d * 260.0) as usize;
    for i in 0..locks {
        let a = rng.range(0.0, TAU);
        let u = rng.range(0.0, 1.0f32).sqrt() * 0.88;
        let p = pos(
            ((a.cos() * u * 0.5 + 0.5) * nx as f32).round() as usize,
            ((a.sin() * u * 0.5 + 0.5) * nz as f32).round() as usize,
        );
        let r = rng.range(0.025, 0.05);
        let col = WOOL.lerp(MATTED, rng.range(0.0, 1.0f32).powi(2)) * rng.range(0.88, 1.05);
        m.blob(
            p + Vec3::Y * (r * 0.3),
            Vec3::new(r, r * 0.55, r * 0.9),
            col,
            seed.wrapping_add(i as u64),
        );
    }
    // Tufts torn off and blown about.
    for i in 0..(w * 18.0) as usize {
        let a = rng.range(0.0, TAU);
        let dist = rng.range(0.6, 1.3);
        let p = Vec3::new(a.cos() * w * 0.5 * dist, 0.0, a.sin() * d * 0.5 * dist);
        let r = rng.range(0.02, 0.045);
        m.blob(
            p + Vec3::Y * (r * 0.4),
            Vec3::new(r, r * 0.6, r * 0.85),
            WOOL * rng.range(0.85, 1.0),
            seed.wrapping_add(900 + i as u64),
        );
    }
}

/// A bed where a wolf lies up: straw and bracken dragged into a ring `r` across, trodden into
/// a hollow in the middle, banked round its rim, grey hair shed on it.
pub fn den_bed(k: &mut Kit, r: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0xbed0_0000);
    let m = k.get(Part::Thatch);
    let squash = rng.range(0.75, 0.95);
    // The bank: a low ring under the straw so it reads as heaped, not painted on.
    let prof: Vec<Vec2> = [
        (0.0, 0.015),
        (0.45, 0.02),
        (0.72, 0.07),
        (0.86, 0.09),
        (1.0, 0.05),
        (1.12, 0.0),
    ]
    .iter()
    .map(|&(x, y)| Vec2::new(x * r * 0.5, y * r))
    .collect();
    let base = m.mesh.vertices.len();
    m.lathe(Vec3::ZERO, &prof, 20, BEDDING_OLD, 0.0);
    for v in &mut m.mesh.vertices[base..] {
        v.position[2] *= squash;
    }
    // Stalks over it, lying round the hollow as the beast turned before lying down.
    let count = (r * r * 1400.0) as usize;
    for _ in 0..count {
        let a = rng.range(0.0, TAU);
        let u = rng.range(0.0, 1.0f32).powf(0.6) * 1.08;
        let rad = u * r * 0.5;
        let h = if u < 0.45 {
            0.02
        } else if u < 1.0 {
            0.02 + 0.07 * ((u - 0.45) / 0.41).min(1.0) * r
        } else {
            0.05 * r * (1.12 - u).max(0.0) / 0.12
        };
        let p = Vec3::new(a.cos() * rad, h.max(0.006), a.sin() * rad * squash);
        // Mostly round the ring, some across it.
        let turn = rng.range(-0.7, 0.7);
        let tang = Vec3::new(-a.sin(), 0.0, a.cos() * squash).normalize_or(Vec3::X);
        let radial = Vec3::new(a.cos(), 0.0, a.sin());
        let dir = (tang * turn.cos() + radial * turn.sin()).normalize();
        let pitch = rng.range(-0.15, 0.15);
        let dir = (dir + Vec3::Y * pitch).normalize();
        let l = rng.range(0.1, 0.3);
        let fresh = rng.range(0.0, 1.0f32);
        let col = BEDDING_OLD.lerp(BEDDING, fresh * fresh) * rng.range(0.8, 1.12);
        let side = Vec3::Y.cross(dir).normalize_or(Vec3::X);
        m.cbox(
            p + Vec3::Y * 0.004,
            [dir, side, dir.cross(side)],
            Vec3::new(l * 0.5, 0.0028, 0.0014),
            0.0,
            col,
            0,
        );
    }
    // Bracken fronds: a stem with leaflets, brown and broken, a few through it.
    for _ in 0..(r * 5.0) as usize {
        let a = rng.range(0.0, TAU);
        let rad = rng.range(0.25, 0.55) * r;
        let c = Vec3::new(a.cos() * rad, 0.03 * r + 0.01, a.sin() * rad * squash);
        let yaw = rng.range(0.0, TAU);
        let t = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
        let side = Vec3::Y.cross(t);
        let l = rng.range(0.25, 0.45);
        let col = Vec3::new(0.42, 0.26, 0.14) * rng.range(0.8, 1.1);
        m.cbox(
            c,
            [t, side, Vec3::Y],
            Vec3::new(l * 0.5, 0.004, 0.003),
            0.0,
            col,
            0,
        );
        let n = 9;
        for i in 0..n {
            let u = (i as f32 + 0.5) / n as f32 - 0.5;
            let ll = l * 0.22 * (1.0 - (u * 2.0).abs() * 0.7);
            for s in [-1.0f32, 1.0] {
                let d = (side * s + t * 0.45).normalize();
                m.cbox(
                    c + t * (u * l) + d * (ll * 0.5) + Vec3::Y * 0.003,
                    [d, d.cross(Vec3::Y), Vec3::Y],
                    Vec3::new(ll * 0.5, 0.012, 0.0015),
                    0.0,
                    col * 0.92,
                    0,
                );
            }
        }
    }
    // Shed hair in the hollow.
    let hm = k.get(Part::Plaster);
    for i in 0..(r * 14.0) as usize {
        let a = rng.range(0.0, TAU);
        let u = rng.range(0.0, 0.5f32);
        let p = Vec3::new(a.cos() * u * r * 0.5, 0.028, a.sin() * u * r * 0.5 * squash);
        let s = rng.range(0.025, 0.05);
        hm.blob(
            p,
            Vec3::new(s, s * 0.35, s * 0.8),
            SHED_HAIR * rng.range(0.85, 1.15),
            seed.wrapping_add(i as u64 * 5),
        );
    }
}

/// Where the pack has brought its kills: a picked ribcage, a sheep's skull and its jaw, the
/// fleece, bones and splinters over a `w` by `d` floor.
pub fn bone_pit(k: &mut Kit, w: f32, d: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x9171_0000);
    let rot = |yaw: f32, p: Vec3| crate::outbuilding::at(p, yaw);
    let cage = Vec3::new(-w * 0.12, 0.0, d * 0.08);
    let cy = rng.range(0.0, TAU);
    k.place(rot(cy, cage), |k| ribcage(k, 0.9, seed));
    let skull_at = cage + Vec3::new(w * 0.22, 0.0, -d * 0.12);
    let sy = rng.range(0.0, TAU);
    k.place(rot(sy, skull_at), |k| sheep_skull(k, 0.26, true, seed + 1));
    let fl = Vec3::new(w * 0.24, 0.0, d * 0.2);
    let fy = rng.range(0.0, TAU);
    k.place(rot(fy, fl), |k| fleece(k, 0.9, 0.7, seed + 2));
    bone_scatter(k, w, d, (w * d * 4.5) as usize + 10, seed + 3);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(k: Kit) -> (Vec3, Vec3) {
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for (_, mesh) in k.finish() {
            for v in &mesh.vertices {
                let p = Vec3::from(v.position);
                assert!(
                    p.is_finite() && Vec3::from(v.normal).is_finite(),
                    "a vertex at {p}"
                );
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
        (lo, hi)
    }

    #[test]
    fn den_pieces_lie_on_the_floor_inside_their_room() {
        let mut k = Kit::new();
        bone_pit(&mut k, 3.0, 2.6, 7);
        let (lo, hi) = bounds(k);
        assert!(lo.y > -0.03, "something sinks through the floor: {lo}");
        assert!(hi.y < 0.6, "the pit stands too tall: {hi}");
        assert!(
            lo.x > -2.2 && hi.x < 2.2 && lo.z > -2.2 && hi.z < 2.2,
            "{lo} {hi}"
        );
        let mut k = Kit::new();
        den_bed(&mut k, 1.3, 3);
        let (lo, hi) = bounds(k);
        assert!(lo.y > -0.01 && hi.y < 0.2, "{lo} {hi}");
        assert!(hi.x < 0.8 && lo.x > -0.8, "{lo} {hi}");
    }

    #[test]
    fn a_skull_has_its_horns_and_lies_near_its_jaw() {
        let mut k = Kit::new();
        sheep_skull(&mut k, 0.26, true, 2);
        let parts = k.finish();
        assert!(
            parts
                .iter()
                .any(|(p, m)| *p == Part::Stone && !m.vertices.is_empty())
        );
        let mut k = Kit::new();
        sheep_skull(&mut k, 0.26, false, 2);
        let (lo, hi) = bounds(k);
        assert!(lo.y > -0.03 && hi.y < 0.2, "{lo} {hi}");
        assert!(hi.x - lo.x < 0.5, "{lo} {hi}");
    }
}
