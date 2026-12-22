//! What turns: a windmill and its sails, a water wheel in its race, a lighthouse and its lamp.
//!
//! What turns is a piece of its own ([`turns`]), hung on the shaft of its building: its meshes
//! go round the axis through its origin ([`crate::KitTurn`]).

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::mesh::{cylinder, torus};
use engine_render::{Mesh, Vertex};

use super::landmarks::cloth;
use crate::build::Builder;
use crate::mats::Mat;
use crate::pattern::Art;
use crate::{KitPiece, Style};

/// Sails flag: their cloth is rolled up along the arms.
pub const FURLED: u32 = 1;
/// Race flag: open at both ends, to run on into a stream (without it: out of one stone arch
/// and into another).
pub const OPEN: u32 = 1;

/// What drives a piece that turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drive {
    /// The harder it blows, the faster; a breath leaves it standing.
    Wind,
    /// A wheel in a race: slow, and always the same.
    Water,
    /// A lamp's clockwork.
    Clock,
}

/// How far a windmill's shaft looks up, radians: the sails clear the foot of the tower.
const TILT: f32 = 0.13;

/// The axis a piece turns about and what drives it, for the pieces that turn.
pub fn turns(p: &KitPiece) -> Option<(Vec3, Drive)> {
    match p.piece.as_str() {
        "mill_sails" if p.flags & FURLED == 0 => {
            Some((Vec3::new(0.0, TILT.sin(), TILT.cos()), Drive::Wind))
        }
        "water_wheel" => Some((Vec3::Z, Drive::Water)),
        "beacon" => Some((Vec3::Y, Drive::Clock)),
        _ => None,
    }
}

/// The turn of what looks outward from a round wall at the angle `a` (0 is +x, a quarter
/// turn back is +z).
fn outward(a: f32) -> Quat {
    Quat::from_rotation_y(a + FRAC_PI_2)
}

/// A spot at the angle `a`, `r` from the middle and `y` up.
fn round(a: f32, r: f32, y: f32) -> Vec3 {
    Vec3::new(a.cos() * r, y, -a.sin() * r)
}

/// A gap in a round wall: its angle, half its width, its foot and its top.
type Gap = (f32, f32, f32, f32);

/// A round wall of stones from `y.0` to `y.1`, drawn in as `r` says; `long` is about how long
/// a stone is, `skin` how far the stones reach into the wall.
#[allow(clippy::too_many_arguments)]
fn courses(
    b: &mut Builder,
    mat: Mat,
    r: &dyn Fn(f32) -> f32,
    y: (f32, f32),
    high: f32,
    long: f32,
    skin: f32,
    gaps: &[Gap],
) {
    let n = (((y.1 - y.0) / high).round() as usize).max(1);
    let ch = (y.1 - y.0) / n as f32;
    let lean = ((r(y.0) - r(y.1)) / (y.1 - y.0).max(0.1)).atan();
    for k in 0..n {
        let mid = y.0 + ch * (k as f32 + 0.5);
        let rr = r(mid);
        let from = b.rng.f() * TAU;
        let mut a = 0.0f32;
        while a < TAU - 0.02 {
            let mut la = long * b.rng.range(0.66, 1.36) / rr;
            if TAU - a - la < long * 0.5 / rr {
                la = TAU - a;
            }
            let at = from + a + la * 0.5;
            a += la;
            let w = 2.0 * rr * (la * 0.5).tan() - 0.02;
            let shut = gaps.iter().any(|g| {
                let off = (at - g.0 + PI).rem_euclid(TAU) - PI;
                mid > g.2 && mid < g.3 && off.abs() * rr < g.1 + w * 0.32
            });
            if shut {
                continue;
            }
            let out = b.rng.range(-0.012, 0.02);
            b.vary(0.1);
            b.bevel(
                mat,
                Vec3::new(w, ch - 0.018, skin),
                round(at, rr - skin * 0.5 + out, mid),
                outward(at) * Quat::from_rotation_x(-lean),
            );
        }
    }
    b.plain();
}

/// A smooth round wall (render, or a metal roof) drawn over the profile `at(v)` = (radius,
/// height) for v from 0 to 1, `n` round and `m` up; `shade(a, v)` is its colour there.
fn lathe(n: usize, m: usize, at: &dyn Fn(f32) -> Vec2, shade: &dyn Fn(f32, f32) -> Vec3) -> Mesh {
    let mut mesh = Mesh::default();
    for j in 0..=m {
        let v = j as f32 / m as f32;
        let (lo, hi) = (at((v - 0.01).max(0.0)), at((v + 0.01).min(1.0)));
        let slope = (hi - lo).normalize_or(Vec2::Y);
        let p = at(v);
        for i in 0..=n {
            let a = TAU * i as f32 / n as f32;
            let out = Vec3::new(a.cos(), 0.0, -a.sin());
            let normal = (out * slope.y - Vec3::Y * slope.x).normalize_or(Vec3::Y);
            let mut q = Vertex::new(out * p.x + Vec3::Y * p.y, normal, Vec2::new(a * p.x, p.y));
            let c = shade(a, v);
            q.color = [c.x, c.y, c.z, 1.0];
            mesh.vertices.push(q);
        }
    }
    let row = n as u32 + 1;
    for j in 0..m as u32 {
        for i in 0..n as u32 {
            let a = j * row + i;
            let (b, c, d) = (a + 1, a + row, a + row + 1);
            mesh.indices.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
    mesh
}

/// What one bumps into on a round tower: rings of boxes, stepped in as it draws in.
fn ring_solids(b: &mut Builder, mat: Mat, r: &dyn Fn(f32) -> f32, h: f32, steps: usize) {
    for k in 0..steps {
        let ch = h / steps as f32;
        let mid = ch * (k as f32 + 0.5);
        let rr = r(mid);
        for i in 0..12 {
            let a = TAU * i as f32 / 12.0;
            let w = 2.0 * rr * (PI / 12.0).tan() + 0.02;
            b.solid(
                mat,
                Vec3::new(w, ch, 0.9),
                round(a, rr - 0.45, mid),
                outward(a),
            );
        }
    }
}

/// A plank door `w` wide and `h` high in a round wall whose face is at `at` looking along
/// `rot`'s z: its leaf set back, a stone or timber frame, a ring and two straps.
/// (`deep`: how far back in its frame the leaf stands; 0 on a wall that has no hole for it.)
fn doorway(b: &mut Builder, at: Vec3, rot: Quat, w: f32, h: f32, stone: Option<Mat>, deep: f32) {
    b.at(at, rot, |b| {
        b.plain();
        b.tinted(Vec3::splat(0.25));
        b.cube(
            Mat::Planks,
            Vec3::new(w + 0.1, h + 0.1, 0.05),
            Vec3::new(0.0, h * 0.5, -deep - 0.1),
        );
        let n = (w / 0.19).round().max(3.0) as usize;
        for i in 0..n {
            let bw = w / n as f32;
            b.vary(0.14);
            b.bevel(
                Mat::Boards,
                Vec3::new(bw - 0.008, h - 0.03, 0.05),
                Vec3::new(-w * 0.5 + bw * (i as f32 + 0.5), h * 0.5, -deep),
                Quat::IDENTITY,
            );
        }
        b.plain();
        for y in [h * 0.2, h * 0.8] {
            b.bevel(
                Mat::Iron,
                Vec3::new(w * 0.82, 0.055, 0.016),
                Vec3::new(-w * 0.07, y, 0.032 - deep),
                Quat::IDENTITY,
            );
        }
        b.add(
            Mat::Iron,
            &torus(0.06, 0.011, 12),
            Vec3::new(w * 0.34, h * 0.48, 0.038 - deep),
            Quat::from_rotation_x(FRAC_PI_2),
        );
        match stone {
            Some(mat) => {
                // Jambs of long and short stones and a flat arch over them.
                for e in [-1.0f32, 1.0] {
                    let mut y = 0.0;
                    let mut long = true;
                    while y < h - 0.02 {
                        let sh = b.rng.range(0.3, 0.44).min(h - y);
                        let sw = if long { 0.42 } else { 0.28 };
                        long = !long;
                        b.vary(0.08);
                        b.bevel(
                            mat,
                            Vec3::new(sw, sh - 0.014, 0.56),
                            Vec3::new(e * (w * 0.5 + sw * 0.5), y + sh * 0.5, -0.2),
                            Quat::IDENTITY,
                        );
                        y += sh;
                    }
                }
                for i in -2i32..=2 {
                    let sw = (w + 0.6) / 5.0;
                    let mid = i == 0;
                    b.vary(0.08);
                    b.bevel(
                        mat,
                        Vec3::new(sw - 0.012, if mid { 0.52 } else { 0.42 }, 0.6),
                        Vec3::new(i as f32 * sw, h + if mid { 0.25 } else { 0.2 }, -0.19),
                        Quat::from_rotation_z(-0.1 * i as f32),
                    );
                }
            }
            None => {
                for e in [-1.0f32, 1.0] {
                    b.vary(0.1);
                    b.bevel(
                        Mat::Beam,
                        Vec3::new(0.17, h + 0.1, 0.5),
                        Vec3::new(e * (w * 0.5 + 0.08), h * 0.5, -0.18),
                        Quat::IDENTITY,
                    );
                }
                b.vary(0.1);
                b.bevel(
                    Mat::Beam,
                    Vec3::new(w + 0.56, 0.2, 0.54),
                    Vec3::new(0.0, h + 0.14, -0.17),
                    Quat::IDENTITY,
                );
            }
        }
        b.plain();
    });
}

/// A small window in a round wall: a deep frame, four panes, a sill.
/// (`deep` as for [`doorway`].)
fn window(b: &mut Builder, at: Vec3, rot: Quat, w: f32, h: f32, stone: Option<Mat>, deep: f32) {
    b.at(at, rot, |b| {
        b.plain();
        b.tinted(Vec3::splat(0.12));
        b.cube(
            Mat::Planks,
            Vec3::new(w, h, 0.04),
            Vec3::new(0.0, h * 0.5, -deep - 0.02),
        );
        b.plain();
        b.cube(
            Mat::Glass,
            Vec3::new(w, h, 0.012),
            Vec3::new(0.0, h * 0.5, 0.05 - deep),
        );
        let mat = stone.unwrap_or(Mat::Beam);
        let d = 0.42;
        for e in [-1.0f32, 1.0] {
            b.vary(0.08);
            b.bevel(
                mat,
                Vec3::new(0.15, h, d),
                Vec3::new(e * (w * 0.5 + 0.07), h * 0.5, -0.13),
                Quat::IDENTITY,
            );
        }
        for (y, more, out) in [(-0.07f32, 0.42, 0.06), (h + 0.08, 0.36, 0.0)] {
            b.vary(0.08);
            b.bevel(
                mat,
                Vec3::new(w + more, 0.15, d + out),
                Vec3::new(0.0, y, -0.13 + out * 0.5),
                Quat::IDENTITY,
            );
        }
        b.vary(0.1);
        b.cube(
            Mat::Beam,
            Vec3::new(0.045, h, 0.05),
            Vec3::new(0.0, h * 0.5, 0.06 - deep),
        );
        b.cube(
            Mat::Beam,
            Vec3::new(w, 0.045, 0.05),
            Vec3::new(0.0, h * 0.55, 0.06 - deep),
        );
        b.plain();
    });
}

/// How high a windmill's stage lies.
const STAGE: f32 = 3.35;
/// How far the stage reaches out from the tower.
const REACH: f32 = 1.35;
/// Where on the stage its rail is left open for a ladder: back and to the side.
const OPENING: f32 = TAU * 5.0 / 12.0;

/// The ladder up to a windmill's stage: its foot, its turn about the upright and its height.
/// None for a mill too low to have a stage.
pub fn stage_ladder(p: &KitPiece) -> Option<(Vec3, f32, f32)> {
    let (r, h, _) = tower_radius(p);
    (h > STAGE + 3.0).then(|| {
        let at = round(OPENING, r(STAGE) + REACH + 0.13, 0.0);
        (at, OPENING + FRAC_PI_2, STAGE)
    })
}

/// The ladder up the back of a lighthouse to its gallery, told as [`stage_ladder`] does.
pub fn gallery_ladder(p: &KitPiece) -> (Vec3, f32, f32) {
    let r1 = p.size().x.max(3.4) * 0.5 * 0.62;
    let h = gallery(p) + 0.12;
    (round(FRAC_PI_2, r1 + 1.14, 0.0), PI, h)
}

/// The radius of a windmill's tower at the height `y`.
fn tower_radius(p: &KitPiece) -> (impl Fn(f32) -> f32 + use<>, f32, f32) {
    let s = p.size();
    let (r0, h) = (s.x.max(4.0) * 0.5, s.y.max(6.0));
    let r1 = r0 * 0.68;
    (
        move |y: f32| r0 + (r1 - r0) * (y / h).clamp(0.0, 1.0),
        h,
        r1,
    )
}

/// Where a windmill's shaft ends, in the mill's frame: the place for its sails.
pub fn hub(p: &KitPiece) -> Vec3 {
    let (_, h, r1) = tower_radius(p);
    Vec3::new(0.0, h + 1.35, r1 + 1.35)
}

/// A windmill's tower (`p.size` = [width at its foot, height to its cap]): stone all the way up,
/// or in timber a stone foot under a boarded smock with eight sides; a stage on struts round
/// its waist, a cap with the shaft for the sails ([`hub`]) and the tail pole that turns it to
/// the wind. Its two doors look sideways: nobody walks out into the sails.
pub fn windmill(p: &KitPiece, b: &mut Builder) {
    let (r, h, r1) = tower_radius(p);
    let r0 = r(0.0);
    let smock = matches!(p.style, Style::Timber | Style::Lacquer);
    let mat = match p.style {
        Style::Castle => Mat::Ashlar,
        _ => Mat::Stone,
    };
    let foot = if smock { STAGE - 0.35 } else { h };
    // Down into the ground, for a slope.
    b.plain();
    b.add(
        mat,
        &cylinder(r0 + 0.3, r0 + 0.3, 2.2, 28),
        Vec3::new(0.0, -1.1 + 0.08, 0.0),
        Quat::IDENTITY,
    );
    b.add(
        Mat::Mortar,
        &cylinder(r(0.0) - 0.1, r(foot) - 0.1, foot, 32),
        Vec3::new(0.0, foot * 0.5, 0.0),
        Quat::IDENTITY,
    );
    let doors = [(0.0f32, 0.0f32), (PI, 0.0), (FRAC_PI_2, STAGE + 0.04)];
    let mut gaps: Vec<Gap> = doors
        .iter()
        .map(|(a, y)| (*a, 0.72, *y - 0.1, y + 2.35))
        .collect();
    // Windows wind up the tower, clear of the doors.
    let mut lights: Vec<(f32, f32)> = Vec::new();
    let mut y = 1.5;
    let mut a = -FRAC_PI_2;
    while y < h - 1.5 {
        lights.push((a, y));
        lights.push((a + PI, y + 0.2));
        y += 2.6;
        a += if lights.len() % 4 == 2 { 0.55 } else { -0.4 };
    }
    gaps.extend(lights.iter().map(|(a, y)| (*a, 0.42, y - 0.12, y + 1.0)));
    let long = if p.style == Style::Castle { 0.8 } else { 0.62 };
    courses(b, mat, &r, (0.0, foot), 0.34, long, 0.3, &gaps);
    // A broad first course to stand on.
    b.ring(mat, r0 + 0.12, 22, 0.24, 0.4, 0.1, 0.2, 0.02);
    let lean = ((r0 - r1) / h).atan();
    if smock {
        smock_walls(b, p, &r, foot, h, lean);
    }
    let stone = (!smock).then_some(Mat::Ashlar);
    for (a, y) in doors {
        if y + 2.4 > h {
            continue;
        }
        let own = if y < foot - 0.5 {
            Some(Mat::Ashlar)
        } else {
            stone
        };
        let rot = outward(a) * Quat::from_rotation_x(-lean);
        let deep = if own.is_some() { 0.3 } else { 0.0 };
        doorway(
            b,
            round(a, r(y) + 0.06, y + 0.02),
            rot,
            1.05,
            2.0,
            own,
            deep,
        );
        if y < 0.5 {
            b.vary(0.08);
            b.bevel(
                Mat::Footing,
                Vec3::new(1.7, 0.2, 0.7),
                round(a, r(0.0) + 0.42, 0.06),
                outward(a),
            );
            b.plain();
        }
    }
    for (a, y) in lights {
        let own = if y < foot - 0.5 {
            Some(Mat::Ashlar)
        } else {
            stone
        };
        let rot = outward(a) * Quat::from_rotation_x(-lean);
        let deep = if own.is_some() { 0.2 } else { -0.01 };
        window(b, round(a, r(y) + 0.05, y), rot, 0.58, 0.78, own, deep);
    }
    ring_solids(b, mat, &r, h, 4);
    if h > STAGE + 3.0 {
        stage(b, &r);
    }
    cap(p, b, h, r1);
    // The tail pole, down from the back of the cap to a winch on the stage.
    let foot = if h > STAGE + 3.0 {
        Vec3::new(0.0, STAGE + 0.85, -(r(STAGE) + 0.82))
    } else {
        Vec3::new(0.0, 0.85, -(r0 + 1.9))
    };
    let top = Vec3::new(0.0, h + 0.75, -(r1 - 0.5));
    b.vary(0.1);
    b.beam(Mat::Beam, top, foot, 0.2, 0.2);
    for e in [-1.0f32, 1.0] {
        b.vary(0.1);
        b.beam(
            Mat::Beam,
            Vec3::new(e * (r1 + 0.02), h + 0.22, -0.3),
            top.lerp(foot, 0.62) + Vec3::X * (e * 0.09),
            0.12,
            0.12,
        );
    }
    b.plain();
    b.at(foot, Quat::from_rotation_z(0.3), |b| {
        b.add(
            Mat::Beam,
            &torus(0.52, 0.035, 20),
            Vec3::new(0.0, 0.0, -0.16),
            Quat::from_rotation_x(FRAC_PI_2),
        );
        for k in 0..3 {
            b.cube_r(
                Mat::Beam,
                Vec3::new(1.24, 0.05, 0.05),
                Vec3::new(0.0, 0.0, -0.16),
                Quat::from_rotation_z(PI * k as f32 / 3.0),
            );
        }
        b.rod(
            Mat::Iron,
            Vec3::new(0.0, 0.0, -0.26),
            Vec3::new(0.0, 0.0, 0.2),
            0.045,
            8,
        );
    });
}

/// The boarded upper part of a timber windmill: eight leaning sides of weatherboards between
/// corner posts, from `y0` up to `h`.
fn smock_walls(b: &mut Builder, p: &KitPiece, r: &dyn Fn(f32) -> f32, y0: f32, h: f32, lean: f32) {
    let board = if p.style == Style::Lacquer {
        Mat::Lacquer
    } else {
        Mat::Boards
    };
    // The flat of an eight-sided wall is nearer to the middle than its corners.
    let flat = (PI / 8.0).cos();
    let half = (PI / 8.0).sin();
    let grow = 1.05;
    b.plain();
    b.add(
        Mat::Mortar,
        &cylinder((r(y0) - 0.12) * flat, (r(h) - 0.12) * flat, h - y0, 16),
        Vec3::new(0.0, (y0 + h) * 0.5, 0.0),
        Quat::IDENTITY,
    );
    // A sill the smock stands on.
    for k in 0..8 {
        let a = TAU * (k as f32 + 0.5) / 8.0;
        let rr = r(y0) * grow;
        b.vary(0.1);
        b.bevel(
            Mat::Beam,
            Vec3::new(rr * half * 2.0 + 0.14, 0.26, 0.34),
            round(a, rr * flat - 0.08, y0 + 0.1),
            outward(a),
        );
        // Weatherboards, each over the one below.
        let n = ((h - y0 - 0.25) / 0.235).round() as usize;
        let ch = (h - y0 - 0.25) / n as f32;
        for j in 0..n {
            let y = y0 + 0.23 + ch * (j as f32 + 0.5);
            let rr = r(y) * grow;
            b.vary(0.13);
            b.bevel(
                board,
                Vec3::new(rr * half * 2.0 - 0.05, ch + 0.035, 0.035),
                round(a, rr * flat - 0.03 + b.rng.s() * 0.004, y),
                outward(a) * Quat::from_rotation_x(-lean - 0.1),
            );
        }
        // A post on each corner.
        let c = TAU * k as f32 / 8.0;
        let post = |y: f32| round(c, r(y) * grow - 0.05, y);
        b.vary(0.1);
        b.beam(Mat::Beam, post(y0 + 0.2), post(h + 0.05), 0.2, 0.2);
    }
    b.plain();
}

/// The stage round a windmill's waist: planks on joists and struts, and a rail.
fn stage(b: &mut Builder, r: &dyn Fn(f32) -> f32) {
    let (inner, outer) = (r(STAGE) - 0.04, r(STAGE) + REACH);
    let n = 48;
    let half = (PI / n as f32).tan();
    for i in 0..n {
        let a = TAU * i as f32 / n as f32;
        let end = outer + b.rng.range(-0.03, 0.05);
        // (A board as a wedge, drawn in the wall's own frame: y runs outward.)
        let poly = [
            Vec2::new(-half * inner + 0.008, inner),
            Vec2::new(half * inner - 0.008, inner),
            Vec2::new(half * end - 0.01, end),
            Vec2::new(-half * end + 0.01, end),
        ];
        b.vary(0.16);
        // The frame's x runs round the ring, its y outward, its z down.
        b.prism(
            Mat::Deck,
            &poly,
            0.05,
            Vec3::new(0.0, STAGE - 0.025 + b.rng.s() * 0.004, 0.0),
            outward(a) * Quat::from_rotation_x(FRAC_PI_2),
        );
    }
    let m = 12;
    for i in 0..m {
        let a = TAU * (i as f32 + 0.5) / m as f32;
        b.vary(0.12);
        b.beam(
            Mat::Beam,
            round(a, inner - 0.1, STAGE - 0.14),
            round(a, outer - 0.06, STAGE - 0.14),
            0.15,
            0.17,
        );
        b.vary(0.12);
        b.beam(
            Mat::Beam,
            round(a, r(1.75) - 0.05, 1.75),
            round(a, outer - 0.3, STAGE - 0.2),
            0.13,
            0.13,
        );
        // The rail: a post over every joist, two bars between them.
        b.vary(0.12);
        b.bevel(
            Mat::Beam,
            Vec3::new(0.1, 1.05, 0.1),
            round(a, outer - 0.1, STAGE + 0.52),
            outward(a),
        );
        let next = a + TAU / m as f32;
        let mid = a + PI / m as f32;
        let open = (mid - OPENING).abs() < 0.1;
        for (y, w) in [(1.0f32, 0.09), (0.55, 0.06)] {
            if open {
                break;
            }
            b.vary(0.12);
            b.beam(
                Mat::Beam,
                round(a, outer - 0.1, STAGE + y),
                round(next, outer - 0.1, STAGE + y),
                w,
                0.06,
            );
        }
        let w = 2.0 * outer * (PI / m as f32).tan();
        b.solid(
            Mat::Planks,
            Vec3::new(w, 0.12, outer - inner + 0.3),
            round(a, (inner + outer) * 0.5 - 0.1, STAGE - 0.06),
            outward(a),
        );
        if !open {
            b.solid(
                Mat::Planks,
                Vec3::new(w, 1.05, 0.08),
                round(mid, (outer - 0.1) * (PI / m as f32).cos(), STAGE + 0.52),
                outward(mid),
            );
        }
    }
    b.plain();
}

/// A windmill's cap: a curb it turns on, a pointed roof with a hood over the shaft.
fn cap(p: &KitPiece, b: &mut Builder, h: f32, r1: f32) {
    b.ring(Mat::Beam, r1 + 0.02, 22, 0.3, 0.34, h + 0.13, 0.0, 0.01);
    let high = r1 * 1.25 + 0.9;
    let mut c = KitPiece::new("cone", p.style).cover(p.cover).seed(p.seed);
    c.size = [(r1 + 0.06) * 2.0, high, 0.0];
    b.at(Vec3::new(0.0, h + 0.42, 0.0), Quat::IDENTITY, |b| {
        super::roofs::cone(&c, b);
    });
    let tip = h + 0.42 + high;
    b.plain();
    b.post(
        Mat::Lead,
        0.16,
        0.06,
        0.3,
        Vec3::new(0.0, tip - 0.18, 0.0),
        12,
    );
    b.rod(
        Mat::Iron,
        Vec3::new(0.0, tip, 0.0),
        Vec3::new(0.0, tip + 0.75, 0.0),
        0.022,
        6,
    );
    b.ball(Mat::Brass, 0.1, Vec3::new(0.0, tip + 0.3, 0.0), 12);
    // The shaft comes out under a hood of boards.
    let hub = hub(p);
    let dir = Vec3::new(0.0, TILT.sin(), TILT.cos());
    let back = hub - dir * (hub.z + r1 * 0.3);
    b.vary(0.08);
    b.rod(Mat::Beam, back, hub - dir * 0.12, 0.2, 12);
    b.plain();
    for d in [0.42f32, 0.62] {
        b.rod(Mat::Iron, hub - dir * (d + 0.05), hub - dir * d, 0.215, 12);
    }
    let mouth = hub.z - 0.62;
    let deep = mouth - r1 * 0.15;
    let (w, y0, y1) = (0.62, h + 0.46, hub.y + 0.42);
    for e in [-1.0f32, 1.0] {
        let n = ((y1 - y0) / 0.2).round() as usize;
        for j in 0..n {
            let ch = (y1 - y0) / n as f32;
            b.vary(0.13);
            b.bevel(
                Mat::Boards,
                Vec3::new(0.04, ch + 0.02, deep),
                Vec3::new(e * w, y0 + ch * (j as f32 + 0.5), mouth - deep * 0.5),
                Quat::from_rotation_z(e * 0.06),
            );
        }
        // The hood's two slopes of boards.
        for j in 0..4 {
            let u = (j as f32 + 0.5) / 4.0;
            let at = Vec3::new(
                e * u * (w + 0.2),
                y1 + 0.52 - u * 0.56,
                mouth - deep * 0.5 + 0.12,
            );
            b.vary(0.13);
            b.bevel(
                Mat::Shingle,
                Vec3::new(0.29, 0.045, deep + 0.3),
                at,
                Quat::from_rotation_z(-e * 0.6),
            );
        }
        b.vary(0.1);
        b.bevel(
            Mat::Beam,
            Vec3::new(0.13, y1 - y0 + 0.1, 0.15),
            Vec3::new(e * w, (y0 + y1) * 0.5, mouth - 0.05),
            Quat::IDENTITY,
        );
    }
    // The beam the shaft's neck lies on, and boards closing the gable over it.
    b.vary(0.1);
    b.bevel(
        Mat::Beam,
        Vec3::new(w * 2.0 + 0.5, 0.3, 0.32),
        Vec3::new(0.0, hub.y - 0.42, mouth - 0.05),
        Quat::IDENTITY,
    );
    b.tinted(Vec3::splat(0.4));
    b.cube(
        Mat::Boards,
        Vec3::new(w * 2.0, y1 - y0, 0.05),
        Vec3::new(0.0, (y0 + y1) * 0.5, mouth - 0.32),
    );
    b.vary(0.1);
    b.prism(
        Mat::Boards,
        &[
            Vec2::new(-w - 0.08, 0.0),
            Vec2::new(w + 0.08, 0.0),
            Vec2::new(0.0, 0.5),
        ],
        0.06,
        Vec3::new(0.0, y1, mouth - 0.04),
        Quat::IDENTITY,
    );
    b.plain();
}

/// A windmill's four sails (`p.size` = [the width of their circle]) on the end of its shaft,
/// looking along +z and a little up: arms, a lattice of bars and laths, and cloth spread over
/// it, more on one than on the next. With [`FURLED`] the cloth is rolled up along the arms.
pub fn mill_sails(p: &KitPiece, b: &mut Builder) {
    let big = p.size().x.clamp(5.0, 28.0) * 0.5;
    b.at(Vec3::ZERO, Quat::from_rotation_x(-TILT), |b| {
        b.plain();
        b.bevel(
            Mat::Iron,
            Vec3::new(0.52, 0.52, 0.62),
            Vec3::ZERO,
            Quat::IDENTITY,
        );
        b.rod(Mat::Iron, Vec3::Z * 0.28, Vec3::Z * 0.44, 0.13, 12);
        for k in 0..4 {
            let z = if k % 2 == 0 { 0.13 } else { -0.13 };
            b.at(
                Vec3::new(0.0, 0.0, z),
                Quat::from_rotation_z(FRAC_PI_2 * k as f32),
                |b| sail(b, big, k, p.flags & FURLED != 0),
            );
        }
    });
    b.plain();
}

/// One sail, its arm up along +y; it goes round toward -x, its lattice trails on +x.
fn sail(b: &mut Builder, big: f32, k: usize, furled: bool) {
    let wide = big * 0.25;
    let from = big * 0.17;
    // It is set steeper at its root than at its tip, like a screw.
    let pitch = |y: f32| 0.42 - 0.3 * ((y - from) / (big - from)).clamp(0.0, 1.0);
    let spot = |x: f32, y: f32, z: f32| {
        Vec3::Y * y + Quat::from_rotation_y(pitch(y)) * Vec3::new(x, 0.0, z)
    };
    // The arm: thick at the shaft, a lighter whip bolted on over most of it.
    b.vary(0.08);
    b.bevel(
        Mat::Beam,
        Vec3::new(0.26, big * 0.62, 0.22),
        Vec3::new(0.0, big * 0.31, 0.0),
        Quat::IDENTITY,
    );
    b.vary(0.08);
    b.bevel(
        Mat::Beam,
        Vec3::new(0.17, big - from, 0.13),
        Vec3::new(0.0, (big + from) * 0.5, 0.15),
        Quat::IDENTITY,
    );
    b.plain();
    for y in [from + 0.2, big * 0.4, big * 0.58] {
        b.cube(
            Mat::Iron,
            Vec3::new(0.3, 0.06, 0.4),
            Vec3::new(0.0, y, 0.05),
        );
    }
    let n = ((big - from) / 0.42).round() as usize;
    let at = |j: usize| from + (big - from - 0.06) * j as f32 / n as f32;
    for j in 0..=n {
        let y = at(j);
        b.vary(0.1);
        b.bevel(
            Mat::Beam,
            Vec3::new(wide + 0.42, 0.05, 0.04),
            spot((wide - 0.38) * 0.5, y, 0.2),
            Quat::from_rotation_y(pitch(y)),
        );
        if j == n {
            break;
        }
        // Laths along the lattice.
        for (x, w) in [
            (wide, 0.05f32),
            (wide * 0.62, 0.035),
            (wide * 0.3, 0.035),
            (-0.36, 0.05),
        ] {
            b.vary(0.1);
            b.beam(Mat::Beam, spot(x, y, 0.2), spot(x, at(j + 1), 0.2), w, 0.03);
        }
    }
    b.plain();
    if furled {
        // Rolled up tight along the arm and tied.
        let mut y = from + 0.3;
        while y < big - 0.3 {
            let end = (y + 0.7).min(big - 0.2);
            b.vary(0.06);
            b.rod(
                Mat::Sailcloth,
                spot(0.16, y, 0.3),
                spot(0.16 + b.rng.s() * 0.02, end, 0.3),
                0.085,
                8,
            );
            b.plain();
            b.rod(
                Mat::Rope,
                spot(0.16, end - 0.03, 0.3),
                spot(0.16, end + 0.02, 0.3),
                0.1,
                8,
            );
            y = end;
        }
        return;
    }
    // The cloth lies on the wind's side of the lattice and bellies between the bars. (The
    // miller has taken in some of it on every other sail.)
    let low = if k % 2 == 1 { big * 0.42 } else { from + 0.15 };
    let top = big - 0.12;
    let phase = k as f32 * 1.7 + b.rng.range(0.0, 3.0);
    let bars = (top - low) / 0.84;
    let face = |u: f32, v: f32| {
        let y = low + (top - low) * v;
        let x = 0.1 + (wide - 0.06) * u;
        // (Pressed onto the bars, and never behind their faces.)
        let bar = 0.5 + 0.5 * (v * bars * TAU).cos();
        let belly = 0.032 * (u * PI).sin() * (1.0 - bar);
        let sway = 0.008 * (u * 7.0 + v * 23.0 + phase).sin();
        spot(x, y, 0.276 - belly + sway + 0.03 * (1.0 - u))
    };
    let shade = |u: f32, v: f32| {
        // Sun-bleached, soiled along its hem and where it rubs on the bars.
        let bar = (0.5 + 0.5 * (v * bars * TAU).cos()).powi(6);
        let hem = (1.0 - (u * 12.0).min((1.0 - u) * 12.0).min(1.0)) * 0.16;
        let stain = 0.08 * (v * 9.0 + u * 4.0 + phase).sin() * (v * 3.1 + phase).cos();
        // A patch of newer cloth here and there.
        let patch = ((v * 5.0 + phase).floor() as i32 % 3 == 0 && (0.25..0.7).contains(&u)) as i32;
        let c = Vec3::new(0.86, 0.8, 0.67) * (1.0 - hem - 0.13 * bar + stain);
        if patch == 1 {
            c * Vec3::new(1.04, 1.0, 0.92)
        } else {
            c
        }
    };
    b.add(
        Mat::Sailcloth,
        &cloth(10, 40, &face, &shade),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    if k % 2 == 1 {
        // What is taken in hangs in a roll at the cloth's foot.
        b.vary(0.06);
        b.rod(
            Mat::Sailcloth,
            spot(0.08, low, 0.27),
            spot(wide + 0.02, low, 0.27),
            0.07,
            8,
        );
        b.plain();
    }
}

/// How deep the water stands in a mill's race, over the ground.
const RACE: f32 = 0.38;

/// How high over the ground a water wheel's axle lies when it hangs in its race.
pub fn axle(wheel: &KitPiece) -> f32 {
    wheel.size().x.max(2.0) * 0.5 + 0.26
}

/// A water wheel (`p.size` = [its width, -, how broad it is]) on its axle along z: two rims on
/// spokes, boards between them, dark with wet and green where it never dries.
pub fn water_wheel(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (r, w) = (s.x.max(2.0) * 0.5, s.z.clamp(0.5, 3.0));
    let wet = |b: &mut Builder| {
        let k = b.rng.range(0.42, 0.7);
        let green = b.rng.range(0.0, 0.22);
        b.tinted(Vec3::new(k * (1.0 - green), k, k * (0.92 - green)));
    };
    let n = 18;
    let step = TAU / n as f32;
    let tangent = |a: f32| Quat::from_rotation_z(a + FRAC_PI_2);
    for e in [-1.0f32, 1.0] {
        let z = e * (w * 0.5 + 0.02);
        for i in 0..n {
            let a = step * i as f32;
            let rr = r - 0.17;
            wet(b);
            b.bevel(
                Mat::Beam,
                Vec3::new(2.0 * (r - 0.03) * (step * 0.5).tan() - 0.012, 0.3, 0.085),
                Vec3::new(a.cos() * rr, a.sin() * rr, z),
                tangent(a),
            );
            // Iron over every joint.
            let c = a + step * 0.5;
            b.plain();
            b.cube_r(
                Mat::Iron,
                Vec3::new(0.24, 0.06, 0.1),
                Vec3::new(c.cos() * rr, c.sin() * rr, z),
                tangent(c),
            );
        }
        // Eight spokes in four pairs that clasp the axle.
        for i in 0..4 {
            let a = PI * i as f32 / 4.0 + 0.2;
            wet(b);
            b.bevel(
                Mat::Beam,
                Vec3::new((r - 0.2) * 2.0, 0.15, 0.09),
                Vec3::new(0.0, 0.0, z - e * (0.05 + 0.018 * i as f32)),
                Quat::from_rotation_z(a),
            );
        }
    }
    // The boards that close the ring from inside, and the paddles.
    let m = 28;
    for i in 0..m {
        let a = TAU * i as f32 / m as f32;
        let rr = r - 0.3;
        wet(b);
        b.cube_r(
            Mat::Boards,
            Vec3::new(2.0 * rr * (PI / m as f32).tan() - 0.008, 0.035, w),
            Vec3::new(a.cos() * rr, a.sin() * rr, 0.0),
            tangent(a),
        );
        wet(b);
        b.bevel(
            Mat::Boards,
            Vec3::new(0.5, 0.045, w - 0.02),
            Vec3::new(a.cos() * (r - 0.07), a.sin() * (r - 0.07), 0.0),
            Quat::from_rotation_z(a + 0.2),
        );
    }
    b.plain();
    b.rod(
        Mat::Beam,
        Vec3::new(0.0, 0.0, -w * 0.5 - 0.75),
        Vec3::new(0.0, 0.0, w * 0.5 + 0.5),
        0.2,
        12,
    );
    for z in [
        -w * 0.5 - 0.3,
        -w * 0.5 - 0.55,
        w * 0.5 + 0.3,
        w * 0.5 + 0.44,
    ] {
        b.rod(
            Mat::Iron,
            Vec3::new(0.0, 0.0, z - 0.03),
            Vec3::new(0.0, 0.0, z + 0.03),
            0.212,
            12,
        );
    }
    b.plain();
}

/// A mill's race (`p.size` = [how wide the water is, -, its length]) along z: water between two
/// low walls of stone, broken white where the wheel stands in it (at the origin), a beam on
/// a post for the axle's outer end. Without [`OPEN`] it comes out of one arch and goes into
/// another.
pub fn mill_race(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, len) = (s.x.clamp(0.8, 4.0), s.z.max(4.0));
    let half = len * 0.5;
    let thick = 0.42;
    let top = RACE + 0.24;
    // The walls: two courses of stone and a coping, in and out a little.
    for e in [-1.0f32, 1.0] {
        let x = e * (w * 0.5 + thick * 0.5);
        for (k, (y, ch)) in [(-0.45f32, 0.62f32), (0.17, top - 0.17 - 0.1)]
            .into_iter()
            .enumerate()
        {
            let mut z = -half - b.rng.range(0.0, 0.4);
            while z < half - 0.02 {
                let l = b.rng.range(0.42, 0.95);
                let (z0, z1) = (z.max(-half), (z + l).min(half));
                z += l;
                if z1 - z0 < 0.06 {
                    continue;
                }
                let damp = if k == 0 { 0.62 } else { 0.85 };
                let t = damp * b.rng.range(0.86, 1.12);
                b.tinted(Vec3::new(t * 0.96, t, t * 0.9));
                b.bevel(
                    Mat::Stone,
                    Vec3::new(thick + b.rng.s() * 0.03, ch - 0.014, z1 - z0 - 0.018),
                    Vec3::new(x, y + ch * 0.5, (z0 + z1) * 0.5),
                    Quat::IDENTITY,
                );
            }
        }
        let mut z = -half;
        while z < half - 0.02 {
            let l = b.rng.range(0.7, 1.2).min(half - z);
            b.vary(0.1);
            b.bevel(
                Mat::Footing,
                Vec3::new(thick + 0.1, 0.12, l - 0.016),
                Vec3::new(x, top - 0.05 + b.rng.s() * 0.008, z + l * 0.5),
                Quat::from_rotation_z(b.rng.s() * 0.012),
            );
            z += l;
        }
        b.plain();
        b.solid(
            Mat::Stone,
            Vec3::new(thick, top + 0.4, len),
            Vec3::new(x, (top - 0.4) * 0.5, 0.0),
            Quat::IDENTITY,
        );
    }
    // The bed and the water.
    b.tinted(Vec3::splat(0.5));
    b.cube(
        Mat::Gravel,
        Vec3::new(w, 0.04, len),
        Vec3::new(0.0, 0.03, 0.0),
    );
    b.plain();
    let ripple = |u: f32, v: f32| {
        let (x, z) = ((u - 0.5) * w, (0.5 - v) * len);
        let near = (-(z - 0.8).abs() * 0.55).exp();
        let y = 0.02 * (z * 2.3 + x * 1.9).sin() * (x * 3.1 - z * 0.7).cos()
            + 0.035 * near * (z * 7.0 + x * 5.0).sin();
        Vec3::new(x, RACE + y, z)
    };
    b.add(
        Mat::Water,
        &cloth(8, (len / 0.3) as usize, &ripple, &|_, _| Vec3::ONE),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    b.solid(
        Mat::Water,
        Vec3::new(w, 0.1, len),
        Vec3::new(0.0, 0.05, 0.0),
        Quat::IDENTITY,
    );
    // Foam: thick where the paddles strike, drawn out into streaks down the race (+z).
    for _ in 0..70 {
        let far = b.rng.f() * b.rng.f();
        let z = 0.2 + far * (half - 0.8);
        let (l, wide) = (
            b.rng.range(0.05, 0.16) * (1.0 + far * 1.8),
            b.rng.range(0.015, 0.06) * (1.0 - far * 0.6),
        );
        let x = b.rng.s() * (w * 0.5 - wide);
        let spots: Vec<Vec2> = (0..7)
            .map(|i| {
                let a = TAU * i as f32 / 7.0;
                let k = b.rng.range(0.7, 1.15);
                Vec2::new(a.cos() * wide * k, a.sin() * l * k)
            })
            .collect();
        let t = b.rng.range(0.4, 0.75);
        b.tinted(Vec3::new(t * 0.92, t, t * 0.97));
        b.prism(
            Mat::Foam,
            &spots,
            0.012,
            Vec3::new(x, RACE + 0.03, z),
            Quat::from_rotation_x(-FRAC_PI_2),
        );
    }
    b.plain();
    if p.flags & OPEN != 0 {
        return;
    }
    // The arches at its ends.
    for e in [-1.0f32, 1.0] {
        let z = e * (half - 0.05);
        let (wide, high) = (w + thick * 2.0 + 0.5, RACE + 1.35);
        b.tinted(Vec3::splat(0.05));
        b.cube(
            Mat::Mortar,
            Vec3::new(w, 0.95, 0.1),
            Vec3::new(0.0, RACE + 0.4, z + e * 0.1),
        );
        b.plain();
        let r = w * 0.5;
        let spring = RACE + 0.12;
        let rise = 0.62;
        let n = 9;
        for i in 0..n {
            let a = PI * (i as f32 + 0.5) / n as f32;
            let at = Vec3::new(a.cos() * (r + 0.13), spring + a.sin() * (rise + 0.13), z);
            b.vary(0.1);
            b.bevel(
                Mat::Stone,
                Vec3::new(PI * (r + rise + 0.3) * 0.5 / n as f32 - 0.012, 0.3, 0.72),
                at,
                Quat::from_rotation_z((a.sin() * rise).atan2(a.cos() * r).max(0.0) - FRAC_PI_2),
            );
        }
        for side in [-1.0f32, 1.0] {
            let mut y = -0.3;
            while y < high - 0.05 {
                let ch = b.rng.range(0.26, 0.4).min(high - y);
                // The arch leaves less of a course the lower it is.
                let up = ((y + ch * 0.5 - spring) / (rise + 0.28)).clamp(0.0, 1.0);
                let inner = (r + 0.28) * (1.0 - up * up).max(0.0).sqrt();
                let l = wide * 0.5 - inner;
                if l > 0.1 {
                    b.vary(0.1);
                    b.bevel(
                        Mat::Stone,
                        Vec3::new(l, ch - 0.014, 0.62),
                        Vec3::new(side * (inner + l * 0.5), y + ch * 0.5, z),
                        Quat::IDENTITY,
                    );
                }
                y += ch;
            }
        }
        b.vary(0.08);
        b.bevel(
            Mat::Footing,
            Vec3::new(wide + 0.16, 0.13, 0.82),
            Vec3::new(0.0, high + 0.04, z),
            Quat::IDENTITY,
        );
        b.plain();
        b.solid(
            Mat::Stone,
            Vec3::new(wide, high, 0.7),
            Vec3::new(0.0, high * 0.5, z),
            Quat::IDENTITY,
        );
    }
}

/// How high over a lighthouse's foot its gallery lies.
fn gallery(p: &KitPiece) -> f32 {
    p.size().y.max(7.0)
}

/// Where a lighthouse's lamp turns, in its frame: the place for its beacon.
pub fn lamp_room(p: &KitPiece) -> Vec3 {
    Vec3::new(0.0, gallery(p) + 1.35, 0.0)
}

/// A lighthouse (`p.size` = [width at its foot, height to its gallery]): a tower that draws in as it
/// goes up, white with a red band or two (`seed` says how many), a gallery with a rail on
/// corbels and a lamp room of glass under a copper cap.
pub fn lighthouse(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (r0, h) = (s.x.max(3.4) * 0.5, gallery(p));
    let r1 = r0 * 0.62;
    // It curves in: fast at the foot, hardly at all further up.
    let r = |y: f32| r1 + (r0 - r1) * (1.0 - (y / h).clamp(0.0, 1.0)).powf(1.5);
    let look = p.seed as usize % 25 % 4;
    b.plain();
    b.add(
        Mat::Stone,
        &cylinder(r0 + 0.35, r0 + 0.35, 2.4, 30),
        Vec3::new(0.0, -1.2 + 0.1, 0.0),
        Quat::IDENTITY,
    );
    b.ring(Mat::Ashlar, r0 + 0.16, 24, 0.34, 0.44, 0.15, 0.0, 0.02);
    courses(
        b,
        Mat::Ashlar,
        &|y| r(y) + 0.09,
        (0.3, 1.5),
        0.4,
        0.8,
        0.3,
        &[(-FRAC_PI_2, 0.7, 0.0, 2.3)],
    );
    // Its paint is a picture laid round it, so that it stays as crisp from far away, where the
    // wall is drawn with fewer triangles.
    let mut wall = lathe(64, 48, &|v| Vec2::new(r(h * v), h * v), &|_, _| Vec3::ONE);
    for (i, q) in wall.vertices.iter_mut().enumerate() {
        q.uv = [(i % 65) as f32 / 64.0, 1.0 - (i / 65) as f32 / 48.0];
    }
    b.add(
        Mat::Drawn(Art::Tower(look as u8)),
        &wall,
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    // The door and its steps, and windows that follow the stair round.
    doorway(
        b,
        Vec3::new(0.0, 0.32, r(1.0) + 0.16),
        Quat::from_rotation_x(-0.05),
        1.05,
        2.05,
        Some(Mat::Ashlar),
        0.06,
    );
    for (i, (d, w)) in [(0.55f32, 1.7f32), (0.9, 2.1)].into_iter().enumerate() {
        b.vary(0.08);
        b.bevel(
            Mat::Footing,
            Vec3::new(w, 0.17, 0.5),
            Vec3::new(0.0, 0.24 - i as f32 * 0.16, r0 + d - 0.05),
            Quat::IDENTITY,
        );
    }
    b.plain();
    b.solid(
        Mat::Footing,
        Vec3::new(1.8, 0.3, 0.8),
        Vec3::new(0.0, 0.15, r0 + 0.5),
        Quat::IDENTITY,
    );
    let mut y = 3.4;
    let mut a = -FRAC_PI_2;
    while y < h - 2.0 {
        let lean = ((r(y) - r(y + 0.8)) / 0.8).atan();
        window(
            b,
            round(a, r(y) + 0.07, y),
            outward(a) * Quat::from_rotation_x(-lean),
            0.52,
            0.86,
            Some(Mat::Ashlar),
            0.0,
        );
        y += 2.9;
        a += 1.15;
    }
    ring_solids(b, Mat::Plaster, &r, h, 4);
    // The gallery on its corbels.
    let out = r1 + 1.0;
    let n = 16;
    for i in 0..n {
        let a = TAU * i as f32 / n as f32;
        for k in 0..3 {
            let d = 0.26 * (k as f32 + 1.0);
            b.vary(0.07);
            b.bevel(
                Mat::Ashlar,
                Vec3::new(0.24, 0.2, d + 0.1),
                round(a, r1 + d * 0.5 - 0.05, h - 0.62 + k as f32 * 0.2),
                outward(a),
            );
        }
    }
    b.plain();
    b.add(
        Mat::Footing,
        &cylinder(out, out, 0.16, 36),
        Vec3::new(0.0, h + 0.04, 0.0),
        Quat::IDENTITY,
    );
    for i in 0..12 {
        let a = TAU * i as f32 / 12.0;
        let w = 2.0 * out * (PI / 12.0).tan();
        b.solid(
            Mat::Footing,
            Vec3::new(w, 0.16, out),
            round(a, out * 0.5, h + 0.04),
            outward(a),
        );
        // (The rail is open at the back, where the ladder comes up.)
        if i != 3 {
            b.solid(
                Mat::Iron,
                Vec3::new(w, 1.05, 0.06),
                round(a, out - 0.1, h + 0.64),
                outward(a),
            );
        }
    }
    let deck = h + 0.12;
    for i in 0..n {
        let a = TAU * i as f32 / n as f32;
        let at = |y: f32| round(a, out - 0.1, deck + y);
        if i == 4 {
            continue;
        }
        b.rod(Mat::Iron, at(0.0), at(1.05), 0.022, 6);
        b.ball(Mat::Iron, 0.04, at(1.08), 8);
        let next = a + TAU / n as f32;
        for y in [0.35f32, 0.7, 1.05] {
            if i == 3 {
                break;
            }
            b.rod(Mat::Iron, at(y), round(next, out - 0.1, deck + y), 0.016, 6);
        }
    }
    // The lamp room: a low wall, glass in iron bars, a cap of green copper.
    let lr = r1 * 0.78;
    let (sill, head) = (deck + 0.5, deck + 2.2);
    b.add(
        Mat::Plaster,
        &lathe(32, 2, &|v| Vec2::new(lr, deck + 0.5 * v), &|_, _| {
            Vec3::new(0.62, 0.1, 0.07)
        }),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    let m = 10;
    for i in 0..m {
        let a = TAU * i as f32 / m as f32;
        b.plain();
        b.rod(Mat::Iron, round(a, lr, sill), round(a, lr, head), 0.03, 6);
        let c = a + PI / m as f32;
        let w = 2.0 * lr * (PI / m as f32).sin();
        let flat = lr * (PI / m as f32).cos();
        b.cube_r(
            Mat::Glass,
            Vec3::new(w - 0.05, head - sill, 0.01),
            round(c, flat, (sill + head) * 0.5),
            outward(c),
        );
        for y in [sill, (sill + head) * 0.5, head] {
            b.cube_r(
                Mat::Iron,
                Vec3::new(w + 0.02, 0.05, 0.06),
                round(c, flat, y),
                outward(c),
            );
        }
    }
    b.solid(
        Mat::Glass,
        Vec3::new(lr * 1.7, head - deck, lr * 1.7),
        Vec3::new(0.0, (deck + head) * 0.5, 0.0),
        Quat::IDENTITY,
    );
    // Under the dome a ceiling black with soot.
    b.tinted(Vec3::splat(0.22));
    b.add(
        Mat::Planks,
        &cylinder(lr + 0.12, lr + 0.12, 0.03, 24),
        Vec3::new(0.0, head + 0.03, 0.0),
        Quat::IDENTITY,
    );
    b.plain();
    let rise = lr * 1.15;
    let dome = |v: f32| {
        // Out over the glass, then a bell up to its knob.
        let a = v * FRAC_PI_2;
        Vec2::new(
            (lr + 0.22) * a.cos().max(0.0).powf(0.85) + 0.05,
            head + 0.02 + rise * a.sin().powf(1.25),
        )
    };
    b.add(
        Mat::Copper,
        &lathe(32, 12, &dome, &|a, v| {
            let seam = (0.5 + 0.5 * (a * 16.0).cos()).powi(24);
            // Verdigris, chalky and grey-green, gone brown along its seams.
            Vec3::new(1.0, 0.82, 0.86) * (0.92 - 0.4 * seam - 0.16 * (1.0 - v))
        }),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    b.post(
        Mat::Copper,
        lr + 0.24,
        lr + 0.24,
        0.07,
        Vec3::new(0.0, head, 0.0),
        32,
    );
    let tip = head + rise;
    b.ball(Mat::Copper, 0.17, Vec3::new(0.0, tip + 0.12, 0.0), 14);
    b.rod(
        Mat::Iron,
        Vec3::new(0.0, tip + 0.2, 0.0),
        Vec3::new(0.0, tip + 1.3, 0.0),
        0.018,
        6,
    );
}

/// A lighthouse's lamp: a flame between two bull's-eye lenses of ringed glass in a brass cage,
/// on a table that turns.
pub fn beacon(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (r, h) = (s.x.max(0.5) * 0.5, s.y.max(0.6));
    b.plain();
    b.post(
        Mat::Brass,
        r * 0.7,
        r * 0.7,
        0.08,
        Vec3::new(0.0, -h * 0.5 - 0.1, 0.0),
        20,
    );
    b.rod(
        Mat::Iron,
        Vec3::new(0.0, -h * 0.5 - 0.75, 0.0),
        Vec3::new(0.0, -h * 0.5 - 0.1, 0.0),
        0.09,
        10,
    );
    b.add(
        Mat::Flame,
        &cylinder(r * 0.2, r * 0.12, h * 0.42, 12),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    for e in [-1.0f32, 1.0] {
        let z = e * r * 0.72;
        let face = Quat::from_rotation_x(FRAC_PI_2);
        // The bull's eye, lit through, and the rings of glass round it.
        b.add(
            Mat::Flame,
            &cylinder(r * 0.36, r * 0.36, 0.03, 20),
            Vec3::new(0.0, 0.0, z * 0.9),
            face,
        );
        for (k, ring) in [0.42f32, 0.58, 0.74, 0.9].into_iter().enumerate() {
            b.add(
                Mat::Glass,
                &torus(r * ring, 0.035, 24),
                Vec3::new(0.0, 0.0, z * (0.96 - 0.05 * k as f32)),
                face,
            );
        }
        b.add(
            Mat::Brass,
            &torus(r, 0.028, 28),
            Vec3::new(0.0, 0.0, z * 0.8),
            face,
        );
    }
    for i in 0..4 {
        let a = PI * 0.25 + FRAC_PI_2 * i as f32;
        b.rod(
            Mat::Brass,
            round(a, r * 0.8, -h * 0.5),
            round(a, r * 0.8, h * 0.5),
            0.02,
            6,
        );
    }
    b.add(
        Mat::Brass,
        &torus(r * 0.8, 0.024, 24),
        Vec3::new(0.0, h * 0.5, 0.0),
        Quat::IDENTITY,
    );
    let beam = beams(r, 95.0);
    b.add(Mat::Drawn(Art::Shaft), &beam, Vec3::ZERO, Quat::IDENTITY);
}

/// The two beams of a lamp, out along z and back: three sheets through the axis of each, so
/// that from every side one of them is seen broadside.
fn beams(r: f32, long: f32) -> Mesh {
    const STEPS: usize = 12;
    let mut mesh = Mesh::default();
    for e in [-1.0f32, 1.0] {
        for k in 0..3 {
            let a = PI * k as f32 / 3.0;
            let side = Vec3::new(a.cos(), a.sin(), 0.0);
            let normal = Vec3::new(-a.sin(), a.cos(), 0.0);
            let from = mesh.vertices.len() as u32;
            for j in 0..=STEPS {
                let v = j as f32 / STEPS as f32;
                let half = r * 0.9 + (2.6 - r * 0.9) * v;
                let mid = Vec3::Z * e * (r * 0.5 + long * v);
                for i in 0..=4 {
                    let u = i as f32 / 4.0;
                    let at = mid + side * half * (u * 2.0 - 1.0);
                    mesh.vertices
                        .push(Vertex::new(at, normal, Vec2::new(u, 0.002 + v * 0.996)));
                }
            }
            for j in 0..STEPS as u32 {
                for i in 0..4 {
                    let q = from + j * 5 + i;
                    mesh.indices
                        .extend_from_slice(&[q, q + 1, q + 5, q + 1, q + 6, q + 5]);
                }
            }
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lowest(b: &Builder) -> f32 {
        b.meshes
            .iter()
            .flat_map(|(_, _, m)| &m.vertices)
            .fold(f32::MAX, |y, v| y.min(v.position[1]))
    }

    /// Sails pass over the heads of the people on the stage's rail and miss the tower, however
    /// far round they are.
    #[test]
    fn sails_clear_the_ground_and_the_tower() {
        for style in Style::ALL {
            let tower = KitPiece::new("windmill", style);
            let sails = KitPiece::new("mill_sails", style);
            let (axis, by) = turns(&sails).expect("they turn");
            assert_eq!(by, Drive::Wind);
            let at = hub(&tower);
            let (r, h, _) = tower_radius(&tower);
            let b = sails.build();
            for k in 0..12 {
                let turn = Quat::from_axis_angle(axis, TAU * k as f32 / 48.0);
                for v in b.meshes.iter().flat_map(|(_, _, m)| &m.vertices) {
                    let q = at + turn * Vec3::from(v.position);
                    assert!(q.y > 2.4, "{style:?}: {q} over the ground");
                    let out = Vec2::new(q.x, q.z).length();
                    let wall = r(q.y) * 1.05 + 0.1;
                    assert!(q.y > h || out > wall, "{style:?}: {q} in the tower");
                }
            }
        }
        let furled = KitPiece::new("mill_sails", Style::Timber).flags(FURLED);
        assert!(turns(&furled).is_none());
    }

    /// A wheel hangs with its paddles in the water of its race and not on its bed.
    #[test]
    fn a_wheel_dips_into_its_race() {
        let wheel = KitPiece::new("water_wheel", Style::Timber);
        let low = axle(&wheel) + lowest(&wheel.build());
        assert!(low > 0.02 && low < RACE - 0.1, "{low}");
        let race = KitPiece::new("mill_race", Style::Stone);
        assert!(wheel.size().z + 0.3 < race.size().x);
    }
}
