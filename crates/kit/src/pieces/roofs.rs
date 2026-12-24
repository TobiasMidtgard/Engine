//! Roofs laid the way roofers lay them: a board deck on rafters, then the covering course by
//! course from the eaves up (clay tiles, slates of uneven widths, split shingles, straw
//! bundles or copper sheets with standing seams), each course standing a little proud of the
//! one above so its lower edge throws a shadow line, every tile with its own tint. Ridges and
//! hips get their own cover (half-round ridge tiles, a lead roll, a straw roll), eaves show
//! rafter tails and a fascia, verges a bargeboard, and gable ends are closed in the style of
//! the walls below.
//!
//! A roof's origin is the middle of its footprint on top of the walls; x runs along the ridge,
//! z across it, and its size is the footprint the walls make (their middle lines), with the
//! eaves overhanging that.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine_core::math::{Mat3, Quat, Vec2, Vec3};
use engine_render::mesh::cylinder;

use crate::build::Builder;
use crate::house::waves;
use crate::mats::{Dye, Mat};
use crate::pattern::Art;
use crate::{Cover, KitPiece, Style};

/// Hipped: the ends slope too, no gables.
pub const HIP: u32 = 1;
/// Lean-to: one slope, high at −z where it leans on a wall.
pub const LEAN: u32 = 2;
/// No gable infill (the gable ends are built separately or open).
pub const OPEN: u32 = 4;
/// Flat: a flagstone roof with a fall to the edges and lead flashing (castles, behind
/// battlements).
pub const FLAT: u32 = 8;

/// How far eaves stand out past the walls' middle lines, meters.
pub const EAVE: f32 = 0.45;
/// How far a gabled roof runs past its gable walls.
const VERGE: f32 = 0.3;
/// The board deck's thickness.
const DECK: f32 = 0.04;

/// The pitch a covering is laid at by default, radians (40° for tiles and slates: rain and
/// snow run off and the gables read from the street; 48° for thatch, which needs it; 35°
/// for copper).
pub fn pitch(cover: Cover) -> f32 {
    match cover {
        Cover::Thatch => 0.84,
        Cover::Copper => 0.62,
        _ => 0.70,
    }
}

/// How high the ridge of a roof `span` across stands over the wall tops.
pub fn rise(span: f32, cover: Cover) -> f32 {
    span * 0.5 * pitch(cover).tan()
}

/// One covering's course: how deep each course shows, how wide a tile, how thick.
struct Course {
    mat: Mat,
    /// Exposed depth of a course up the slope.
    c: f32,
    /// Tile width range.
    w: (f32, f32),
    th: f32,
    gap: f32,
    /// Lower edge lift (radians) so a course's edge stands proud.
    tilt: f32,
    vary: f32,
    /// Every other course shifted by half a tile.
    bond: bool,
}

fn course(cover: Cover) -> Course {
    match cover {
        Cover::Clay => Course {
            mat: Mat::ClayTile,
            c: 0.3,
            w: (0.27, 0.27),
            th: 0.045,
            gap: 0.014,
            tilt: 0.09,
            vary: 0.13,
            bond: true,
        },
        Cover::Slate => Course {
            mat: Mat::Slate,
            c: 0.23,
            w: (0.2, 0.42),
            th: 0.026,
            gap: 0.007,
            tilt: 0.07,
            vary: 0.11,
            bond: true,
        },
        Cover::Shingle => Course {
            mat: Mat::Shingle,
            c: 0.2,
            w: (0.1, 0.28),
            th: 0.03,
            gap: 0.01,
            tilt: 0.1,
            vary: 0.2,
            bond: true,
        },
        Cover::Thatch => Course {
            mat: Mat::Thatch,
            c: 0.42,
            w: (0.45, 0.95),
            th: 0.3,
            gap: -0.08,
            tilt: 0.16,
            vary: 0.1,
            bond: true,
        },
        Cover::Copper => Course {
            mat: Mat::Copper,
            c: 1.9,
            w: (0.56, 0.56),
            th: 0.02,
            gap: 0.0,
            tilt: 0.0,
            vary: 0.12,
            bond: false,
        },
    }
}

/// Lay a slope's covering in its own frame: x along the eave, y out of the roof, −z up the
/// slope from the eave (z = 0) to `top`; `ext(v)` gives the slope's x extent `v` up it.
pub(super) fn lay(b: &mut Builder, cover: Cover, top: f32, ext: &dyn Fn(f32) -> (f32, f32)) {
    let k = course(cover);
    let n = (top / k.c).ceil().max(1.0) as usize;
    for i in 0..n {
        let v0 = i as f32 * k.c;
        let v1 = (v0 + k.c).min(top + 0.02);
        if v1 - v0 < 0.03 {
            continue;
        }
        let len = v1 - v0 + if cover == Cover::Copper { 0.0 } else { 0.04 };
        let (x0, x1) = ext((v0 + v1) * 0.5);
        if x1 - x0 < 0.05 {
            continue;
        }
        let shift = if k.bond && i % 2 == 1 {
            k.w.0 * 0.5
        } else {
            0.0
        };
        // The eave course of thatch is thicker and a straw roll at the bottom.
        let th = if cover == Cover::Thatch && i == 0 {
            k.th * 1.25
        } else {
            k.th
        };
        let lift = th * 0.5 + DECK + (len * 0.5) * k.tilt.sin();
        let mut x = x0 - shift;
        while x < x1 {
            let w = b.rng.range(k.w.0, k.w.1);
            let a = x.max(x0);
            let e = (x + w).min(x1);
            x += w;
            if e - a < 0.04 {
                continue;
            }
            b.vary(k.vary);
            if b.rng.f() < 0.08 {
                // A replaced or weathered one.
                let t = b.tint * if cover == Cover::Clay { 0.78 } else { 1.12 };
                b.tinted(t);
            }
            let size = Vec3::new(e - a - k.gap.max(0.0), th, len);
            let at = Vec3::new((a + e) * 0.5, lift, -(v0 + len * 0.5));
            let rot = Quat::from_rotation_x(-k.tilt);
            if cover == Cover::Thatch {
                b.bevel(k.mat, size + Vec3::new(-k.gap, 0.0, 0.0), at, rot);
            } else {
                b.cube_r(k.mat, size, at, rot);
            }
            if cover == Cover::Copper {
                // A standing seam on the sheet's left edge, and a cross seam on its foot.
                b.plain();
                b.cube(
                    Mat::Copper,
                    Vec3::new(0.025, 0.05, len),
                    Vec3::new(a, DECK + 0.035, -(v0 + len * 0.5)),
                );
                b.cube(
                    Mat::Copper,
                    Vec3::new(e - a, 0.012, 0.03),
                    Vec3::new((a + e) * 0.5, DECK + th + 0.006, -v0),
                );
            }
        }
    }
    b.plain();
}

/// A slope's frame: where its eave line's middle is, which way it faces (a turn about Y)
/// and its pitch.
pub(super) fn slope_frame(at: Vec3, yaw: f32, pitch: f32) -> (Vec3, Quat) {
    (
        at,
        Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch),
    )
}

/// The deck under a slope (a board prism between `ext(0)` and `ext(top)`), its rafter tails
/// along the eave and a fascia, in the slope's frame.
pub(super) fn deck(
    b: &mut Builder,
    top: f32,
    ext: &dyn Fn(f32) -> (f32, f32),
    tails: bool,
    red: bool,
) {
    let (a0, a1) = ext(0.0);
    let (b0, b1) = ext(top);
    let poly = [
        Vec2::new(a0, 0.0),
        Vec2::new(a1, 0.0),
        Vec2::new(b1.max(b0 + 0.001), top),
        Vec2::new(b0, top),
    ];
    b.plain();
    b.prism(
        Mat::Boards,
        &poly,
        DECK,
        Vec3::new(0.0, DECK * 0.5, 0.0),
        Quat::from_rotation_x(-FRAC_PI_2),
    );
    // A collider slab over the middle of the slope.
    let (m0, m1) = ext(top * 0.5);
    b.solid(
        Mat::Boards,
        Vec3::new((m1 - m0).max(0.2), 0.16, top),
        Vec3::new((m0 + m1) * 0.5, -0.04, -top * 0.5),
        Quat::IDENTITY,
    );
    let trim = if red { Mat::LacquerRed } else { Mat::Beam };
    // Fascia board on the rafter ends.
    b.cube(
        trim,
        Vec3::new(a1 - a0, 0.2, 0.04),
        Vec3::new((a0 + a1) * 0.5, -0.06, 0.02),
    );
    if tails {
        let n = ((a1 - a0) / 0.6).floor() as i32;
        for i in 0..=n {
            let x = a0 + 0.15 + i as f32 * 0.6;
            if x > a1 - 0.1 {
                break;
            }
            b.vary(0.08);
            b.bevel(
                Mat::Beam,
                Vec3::new(0.08, 0.14, 0.9),
                Vec3::new(x, -0.07, -0.47),
                Quat::IDENTITY,
            );
        }
        b.plain();
    }
}

/// A ridge or hip cover from `a` to `b` (on top of the covering).
fn ridge(b: &mut Builder, cover: Cover, a: Vec3, e: Vec3) {
    let d = e - a;
    let len = d.length();
    if len < 0.05 {
        return;
    }
    let dir = d / len;
    match cover {
        Cover::Clay => {
            // Half-round ridge tiles, each lapping the next.
            let n = (len / 0.4).ceil().max(1.0) as usize;
            let step = len / n as f32;
            let rot = Quat::from_rotation_arc(Vec3::Y, dir);
            for i in 0..n {
                b.vary(0.1);
                let at = a + dir * (step * (i as f32 + 0.5));
                b.add(
                    Mat::ClayTile,
                    &cylinder(0.15, 0.13, step + 0.04, 10),
                    at,
                    rot,
                );
            }
            b.plain();
        }
        Cover::Slate => {
            b.plain();
            b.rod(Mat::Lead, a, e, 0.07, 8);
            b.beam(Mat::Lead, a - Vec3::Y * 0.05, e - Vec3::Y * 0.05, 0.05, 0.3);
        }
        Cover::Shingle => {
            b.plain();
            b.rod(Mat::Shingle, a, e, 0.08, 6);
            b.beam(
                Mat::Shingle,
                a - Vec3::Y * 0.04,
                e - Vec3::Y * 0.04,
                0.04,
                0.42,
            );
        }
        Cover::Thatch => {
            b.plain();
            b.rod(
                Mat::Thatch,
                a + Vec3::Y * 0.05,
                e + Vec3::Y * 0.05,
                0.36,
                12,
            );
            // Liggers: hazel rods pinned along the ridge roll, with crossed spars between.
            for s in [-1.0f32, 1.0] {
                let side = dir.cross(Vec3::Y).normalize_or(Vec3::Z) * (s * 0.3);
                b.rod(
                    Mat::Beam,
                    a + side + Vec3::Y * 0.2,
                    e + side + Vec3::Y * 0.2,
                    0.02,
                    4,
                );
            }
            let n = (len / 0.35) as usize;
            for i in 0..n {
                let m = a + dir * (0.18 + i as f32 * 0.35) + Vec3::Y * 0.27;
                let side = dir.cross(Vec3::Y).normalize_or(Vec3::Z) * 0.3;
                let off = dir * 0.17 * if i % 2 == 0 { 1.0 } else { -1.0 };
                b.rod(Mat::Beam, m - side - off, m + side + off, 0.015, 4);
            }
        }
        Cover::Copper => {
            b.plain();
            b.rod(Mat::Copper, a, e, 0.08, 10);
        }
    }
}

/// A finial at a gable's apex: crossed bargeboard ends (Vantress), a carved post (timber) or
/// nothing.
fn finial(b: &mut Builder, style: Style, at: Vec3, along_z: bool) {
    match style {
        Style::Lacquer => {
            for s in [-1.0f32, 1.0] {
                let d = if along_z {
                    Vec3::new(0.0, 0.8, s * 0.55)
                } else {
                    Vec3::new(s * 0.55, 0.8, 0.0)
                };
                b.beam(Mat::LacquerRed, at - d * 0.2, at + d, 0.12, 0.06);
            }
            b.ball(Mat::Gold, 0.09, at + Vec3::Y * 0.32, 10);
        }
        Style::Timber => {
            b.post(Mat::Beam, 0.07, 0.05, 0.55, at - Vec3::Y * 0.1, 8);
            b.ball(Mat::Beam, 0.08, at + Vec3::Y * 0.48, 8);
        }
        _ => {}
    }
}

/// Vantress's flat roof: a terrace of planks in random lengths inside a black rim beam with
/// a red band, its top 0.1 m over the wall tops.
fn terrace(s: Vec3, b: &mut Builder) {
    let (hx, hz) = (s.x * 0.5, s.z * 0.5);
    let pw = 0.24;
    let rows = (s.z / pw).floor() as usize;
    for i in 0..rows {
        let z = -hz + (s.z - rows as f32 * pw) * 0.5 + pw * (i as f32 + 0.5);
        let mut x = -hx - b.rng.range(0.0, 1.6);
        while x < hx {
            let l = b.rng.range(1.8, 3.6);
            let (a, c) = (x.max(-hx), (x + l).min(hx));
            x += l;
            if c - a < 0.1 {
                continue;
            }
            b.vary(0.12);
            b.cube(
                Mat::Deck,
                Vec3::new(c - a - 0.01, 0.05, pw - 0.012),
                Vec3::new((a + c) * 0.5, 0.075, z),
            );
        }
    }
    b.plain();
    for (size, at) in [
        (
            Vec3::new(s.x + 0.5, 0.26, 0.18),
            Vec3::new(0.0, -0.02, hz + 0.16),
        ),
        (
            Vec3::new(s.x + 0.5, 0.26, 0.18),
            Vec3::new(0.0, -0.02, -hz - 0.16),
        ),
        (
            Vec3::new(0.18, 0.26, s.z + 0.14),
            Vec3::new(hx + 0.16, -0.02, 0.0),
        ),
        (
            Vec3::new(0.18, 0.26, s.z + 0.14),
            Vec3::new(-hx - 0.16, -0.02, 0.0),
        ),
    ] {
        b.vary(0.05);
        b.bevel(Mat::Lacquer, size, at, Quat::IDENTITY);
        b.plain();
        b.cube(
            Mat::LacquerRed,
            size * Vec3::new(1.002, 0.2, 1.002),
            at + Vec3::Y * 0.03,
        );
    }
    b.cube(
        Mat::Lacquer,
        Vec3::new(s.x, 0.05, s.z),
        Vec3::new(0.0, 0.02, 0.0),
    );
    b.solid(
        Mat::Deck,
        Vec3::new(s.x, 0.2, s.z),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
}

/// A pitched roof (see the module docs); `p.size` is [length, rise (0 = the cover's pitch),
/// span].
pub fn roof(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    if p.flags & FLAT != 0 && p.style == Style::Lacquer {
        terrace(s, b);
        return;
    }
    if p.flags & FLAT != 0 {
        let (hx, hz) = (s.x * 0.5, s.z * 0.5);
        super::castle::flags(b, -hx, hx, -hz, hz, 0.0);
        b.plain();
        // Lead flashing where the roof meets the walls.
        for (size, at) in [
            (Vec3::new(s.x, 0.03, 0.3), Vec3::new(0.0, 0.1, hz - 0.15)),
            (Vec3::new(s.x, 0.03, 0.3), Vec3::new(0.0, 0.1, -hz + 0.15)),
            (Vec3::new(0.3, 0.03, s.z), Vec3::new(hx - 0.15, 0.1, 0.0)),
            (Vec3::new(0.3, 0.03, s.z), Vec3::new(-hx + 0.15, 0.1, 0.0)),
        ] {
            b.cube(Mat::Lead, size, at);
        }
        b.cube(
            Mat::Planks,
            Vec3::new(1.0, 0.06, 1.0),
            Vec3::new(hx * 0.4, 0.11, -hz * 0.3),
        );
        return;
    }
    let lean = p.flags & LEAN != 0;
    let hip = p.flags & HIP != 0 && !lean;
    if hip && s.x < s.z {
        // Keep the ridge along the long side.
        let mut q = p.clone();
        q.size = [s.z, p.size[1], s.x];
        b.at(Vec3::ZERO, Quat::from_rotation_y(FRAC_PI_2), |b| {
            roof(&q, b)
        });
        return;
    }
    let (len, span) = (s.x, s.z);
    let half = span * 0.5;
    let run = if lean { span } else { half };
    let theta = if p.size[1] > 0.0 {
        (p.size[1] / run).atan()
    } else {
        pitch(p.cover)
    };
    let tan = theta.tan();
    let cos = theta.cos();
    let rise = run * tan;
    let eave_y = -EAVE * tan;
    let red = p.style == Style::Lacquer;
    let tails = p.cover != Cover::Thatch;
    // The covering's thickness over the slope plane, measured straight up at the ridge.
    let k = course(p.cover);
    let over_top = (DECK + k.th * 1.1) / cos;

    // Main slopes.
    let sides: &[f32] = if lean { &[1.0] } else { &[-1.0, 1.0] };
    for &side in sides {
        let top = (run + EAVE) / cos;
        let ext = move |v: f32| -> (f32, f32) {
            if hip {
                let w = (len * 0.5 + EAVE - v * cos).max(0.0);
                (-w, w)
            } else {
                (-(len * 0.5 + VERGE), len * 0.5 + VERGE)
            }
        };
        let yaw = if side > 0.0 { 0.0 } else { PI };
        let (at, rot) = slope_frame(Vec3::new(0.0, eave_y, side * (half + EAVE)), yaw, theta);
        b.at(at, rot, |b| {
            deck(b, top, &ext, tails, red);
            lay(b, p.cover, top, &ext);
            if !hip {
                // Bargeboards up the verges.
                let trim = if red { Mat::LacquerRed } else { Mat::Beam };
                for e in [-1.0f32, 1.0] {
                    b.vary(0.05);
                    b.bevel(
                        trim,
                        Vec3::new(0.05, 0.3, top + 0.05),
                        Vec3::new(e * (len * 0.5 + VERGE + 0.03), -0.02, -top * 0.5),
                        Quat::IDENTITY,
                    );
                }
                b.plain();
            }
        });
    }
    // Hip ends.
    if hip {
        for e in [-1.0f32, 1.0] {
            let top = (half + EAVE) / cos;
            let ext = move |v: f32| -> (f32, f32) {
                let w = (half + EAVE - v * cos).max(0.0);
                (-w, w)
            };
            let yaw = if e > 0.0 { FRAC_PI_2 } else { -FRAC_PI_2 };
            let (at, rot) = slope_frame(Vec3::new(e * (len * 0.5 + EAVE), eave_y, 0.0), yaw, theta);
            b.at(at, rot, |b| {
                deck(b, top, &ext, tails, red);
                lay(b, p.cover, top, &ext);
            });
            // Hip lines from the eave corners to the ridge ends.
            let rx = e * ((len - span) * 0.5).max(0.0);
            for z in [-1.0f32, 1.0] {
                let corner =
                    Vec3::new(e * (len * 0.5 + EAVE), eave_y + over_top, z * (half + EAVE));
                ridge(b, p.cover, corner, Vec3::new(rx, rise + over_top, 0.0));
            }
        }
    }
    // Ridge.
    let ridge_y = rise + over_top;
    if lean {
        // A lean-to's top edge: a flashing board against the wall.
        b.plain();
        b.cube(
            Mat::Lead,
            Vec3::new(len + VERGE * 2.0, 0.25, 0.06),
            Vec3::new(0.0, rise + 0.1, -half + 0.03),
        );
    } else {
        let r = if hip {
            ((len - span) * 0.5).max(0.0)
        } else {
            len * 0.5 + VERGE + 0.05
        };
        if r > 0.01 {
            ridge(
                b,
                p.cover,
                Vec3::new(-r, ridge_y, 0.0),
                Vec3::new(r, ridge_y, 0.0),
            );
        }
        if !hip {
            for e in [-1.0f32, 1.0] {
                finial(
                    b,
                    p.style,
                    Vec3::new(e * (len * 0.5 + VERGE), ridge_y, 0.0),
                    false,
                );
            }
        }
    }
    // Gable ends.
    if !hip && p.flags & OPEN == 0 {
        let t = p.style.thickness();
        for e in [-1.0f32, 1.0] {
            let rot = Quat::from_rotation_y(e * FRAC_PI_2);
            b.at(Vec3::new(e * len * 0.5, 0.0, 0.0), rot, |b| {
                // In the gable's frame x runs along the wall top (world −z·e).
                let (z0, z1, apex) = if lean {
                    // Lean-to: high at world −z.
                    if e > 0.0 {
                        (-half, half, half)
                    } else {
                        (-half, half, -half)
                    }
                } else {
                    (-half, half, 0.0)
                };
                gable_fill(b, p, (z0, z1), apex, rise, t);
            });
        }
    }
}

/// The panes of a window high under a roof, `at` the middle of their front: dark by day, a
/// candle behind them of an evening. (In Vantress somebody is always up.)
fn loft_pane(p: &KitPiece, b: &mut Builder, size: Vec2, at: Vec3) {
    let back = |by: f32| at - Vec3::Z * by;
    if p.style == Style::Lacquer {
        b.cube(Mat::LitWindow, size.extend(0.04), back(0.02));
        return;
    }
    b.cube(Mat::Glass, size.extend(0.012), back(0.006));
    b.sheet(Art::Evening(0), back(0.02), size);
    b.tinted(Vec3::splat(0.1));
    b.cube(Mat::Boards, size.extend(0.02), back(0.036));
    b.plain();
}

/// Fill a gable triangle: base from `x0` to `x1` on the wall top (y = 0), apex at `apex`,
/// `rise` high, `t` thick (its middle on z = 0, outside towards +z), in a style.
pub fn gable_fill(
    b: &mut Builder,
    p: &KitPiece,
    (x0, x1): (f32, f32),
    apex: f32,
    rise: f32,
    t: f32,
) {
    let style = p.style;
    if rise < 0.05 || x1 - x0 < 0.1 {
        return;
    }
    let bounds = |y: f32| -> (f32, f32) {
        let f = (y / rise).clamp(0.0, 1.0);
        (x0 + (apex - x0) * f, x1 - (x1 - apex) * f)
    };
    let tri = [
        Vec2::new(x0, 0.0),
        Vec2::new(x1, 0.0),
        Vec2::new(apex, rise),
    ];
    // A collider box over the lower half of the gable.
    b.solid(
        Mat::Plaster,
        Vec3::new((x1 - x0) * 0.75, rise * 0.5, t),
        Vec3::new((x0 + x1) * 0.5 * 0.5 + apex * 0.5, rise * 0.25, 0.0),
        Quat::IDENTITY,
    );
    match style {
        Style::Timber => {
            b.dyed(Dye::Plaster, Vec3::ONE);
            b.prism(Mat::Plaster, &tri, t - 0.05, Vec3::ZERO, Quat::IDENTITY);
            b.plain();
            let z = t * 0.5 - 0.06;
            // Tie beam, king post, struts and a collar, proud of the plaster.
            b.vary(0.06);
            b.beam(
                Mat::Beam,
                Vec3::new(x0 - 0.1, 0.1, z),
                Vec3::new(x1 + 0.1, 0.1, z),
                0.22,
                0.16,
            );
            let top = Vec3::new(apex, rise - 0.05, z);
            b.vary(0.06);
            b.beam(Mat::Beam, Vec3::new(apex, 0.2, z), top, 0.18, 0.14);
            let (c0, c1) = bounds(rise * 0.55);
            b.vary(0.06);
            b.beam(
                Mat::Beam,
                Vec3::new(c0 + 0.05, rise * 0.55, z),
                Vec3::new(c1 - 0.05, rise * 0.55, z),
                0.16,
                0.13,
            );
            for s in [-1.0f32, 1.0] {
                b.vary(0.06);
                b.beam(
                    Mat::Beam,
                    Vec3::new(apex, rise * 0.25, z),
                    Vec3::new(apex + s * ((x1 - x0) * 0.25), 0.2, z),
                    0.14,
                    0.12,
                );
            }
            // Raking rafters on the verges.
            b.vary(0.05);
            b.beam(
                Mat::Beam,
                Vec3::new(x0, 0.05, z),
                Vec3::new(apex, rise, z),
                0.2,
                0.14,
            );
            b.vary(0.05);
            b.beam(
                Mat::Beam,
                Vec3::new(x1, 0.05, z),
                Vec3::new(apex, rise, z),
                0.2,
                0.14,
            );
            b.plain();
            // A small loft window high in the gable.
            if rise > 1.6 {
                let y = rise * 0.62;
                loft_pane(
                    p,
                    b,
                    Vec2::new(0.42, 0.5),
                    Vec3::new(apex, y, t * 0.5 - 0.08),
                );
                b.cube(
                    Mat::Beam,
                    Vec3::new(0.6, 0.08, 0.14),
                    Vec3::new(apex, y - 0.29, t * 0.5 - 0.04),
                );
                b.cube(
                    Mat::Beam,
                    Vec3::new(0.06, 0.5, 0.12),
                    Vec3::new(apex, y, t * 0.5 - 0.05),
                );
            }
        }
        Style::Stone | Style::Castle => {
            let castle = style == Style::Castle;
            let (ch, lmin, lmax) = if castle {
                (0.48, 0.6, 1.2)
            } else {
                (0.26, 0.28, 0.7)
            };
            b.plain();
            b.prism(Mat::Mortar, &tri, t - 0.06, Vec3::ZERO, Quat::IDENTITY);
            let mat = if castle { Mat::Ashlar } else { Mat::Stone };
            let mut y = 0.0;
            let mut row = 0;
            while y < rise - 0.05 {
                let h = if castle {
                    ch
                } else {
                    b.rng.range(ch * 0.8, ch * 1.3)
                };
                let (l0, l1) = bounds(y + h * 0.5);
                let mut x = l0 - if row % 2 == 1 { lmin * 0.5 } else { 0.0 };
                while x < l1 {
                    let w = b.rng.range(lmin, lmax);
                    let a = x.max(l0);
                    let e = (x + w).min(l1);
                    x += w;
                    if e - a < 0.08 {
                        continue;
                    }
                    b.vary(0.1);
                    b.bevel(
                        mat,
                        Vec3::new(e - a - 0.02, h - 0.02, t),
                        Vec3::new((a + e) * 0.5, y + h * 0.5, 0.0),
                        Quat::IDENTITY,
                    );
                }
                y += h;
                row += 1;
            }
            b.plain();
            // Coping stones up the verges.
            for x in [x0, x1] {
                b.beam(
                    Mat::Ashlar,
                    Vec3::new(x, 0.12, 0.0),
                    Vec3::new(apex, rise + 0.12, 0.0),
                    0.2,
                    t + 0.12,
                );
            }
            if !castle && rise > 1.4 {
                // An owl hole: a dark slot with a dressed surround.
                let y = rise * 0.55;
                b.cube(
                    Mat::Iron,
                    Vec3::new(0.22, 0.4, 0.04),
                    Vec3::new(apex, y, t * 0.5 + 0.005),
                );
                b.cube(
                    Mat::Ashlar,
                    Vec3::new(0.5, 0.1, t + 0.04),
                    Vec3::new(apex, y + 0.25, 0.0),
                );
            }
        }
        Style::Lacquer => {
            b.plain();
            b.prism(Mat::Deck, &tri, t - 0.06, Vec3::ZERO, Quat::IDENTITY);
            let mut y = 0.0;
            while y < rise - 0.05 {
                let h = 0.2;
                let (l0, l1) = bounds(y + h);
                if l1 - l0 > 0.06 {
                    b.vary(0.06);
                    b.cube_r(
                        Mat::Lacquer,
                        Vec3::new(l1 - l0, h + 0.02, 0.03),
                        Vec3::new((l0 + l1) * 0.5, y + h * 0.5, t * 0.5 - 0.03),
                        Quat::from_rotation_x(-0.06),
                    );
                }
                y += h;
            }
            b.plain();
            // A round moon window ringed in red.
            if rise > 1.2 {
                let r = (rise * 0.22).min(0.45);
                let y = rise * 0.42;
                let face = Quat::from_rotation_x(FRAC_PI_2);
                b.add(
                    Mat::LacquerRed,
                    &engine_render::mesh::torus(r, 0.05, 20),
                    Vec3::new(apex, y, t * 0.5),
                    face,
                );
                b.add(
                    Mat::LitWindow,
                    &cylinder(r, r, 0.03, 20),
                    Vec3::new(apex, y, t * 0.5 - 0.02),
                    face,
                );
                b.beam(
                    Mat::Lacquer,
                    Vec3::new(apex - r, y, t * 0.5 + 0.01),
                    Vec3::new(apex + r, y, t * 0.5 + 0.01),
                    0.04,
                    0.03,
                );
            }
            b.beam(
                Mat::LacquerRed,
                Vec3::new(x0 - 0.1, 0.06, t * 0.5),
                Vec3::new(x1 + 0.1, 0.06, t * 0.5),
                0.12,
                0.06,
            );
        }
    }
}

/// A gable piece standing on a wall: `p.size` = [base length, height].
pub fn gable(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let half = s.x * 0.5;
    gable_fill(b, p, (-half, half), 0.0, s.y, p.style.thickness());
}

/// A chimney stack `p.size.y` tall standing outside a wall (its face on the wall at z = 0
/// against the wall's outside): stone or brick courses, a corbelled cap and pots.
pub fn chimney(p: &KitPiece, b: &mut Builder) {
    let h = p.size().y;
    let z = 0.6;
    let brick = matches!(p.style, Style::Timber | Style::Lacquer);
    let mat = if brick { Mat::Brick } else { Mat::Stone };
    let w = 0.95;
    if brick {
        b.plain();
        b.wall(mat, Vec3::new(w, h, w), Vec3::new(0.0, h * 0.5, z));
        // A stone base up to the first floor.
        b.vary(0.06);
        b.wall(
            Mat::Footing,
            Vec3::new(w + 0.12, 0.9, w + 0.12),
            Vec3::new(0.0, 0.45, z),
        );
    } else {
        // Stone courses, each stone on its own.
        b.plain();
        b.solid(
            mat,
            Vec3::new(w, h, w),
            Vec3::new(0.0, h * 0.5, z),
            Quat::IDENTITY,
        );
        b.cube(
            Mat::Mortar,
            Vec3::new(w - 0.04, h, w - 0.04),
            Vec3::new(0.0, h * 0.5, z),
        );
        let mut y = 0.0;
        let mut row = 0;
        while y < h - 0.05 {
            let ch = b.rng.range(0.22, 0.32).min(h - y);
            for face in 0..4 {
                let rot = Quat::from_rotation_y(face as f32 * FRAC_PI_2);
                let n = if (row + face) % 2 == 0 { 2 } else { 3 };
                for i in 0..n {
                    let sw = w / n as f32;
                    let x = -w * 0.5 + sw * (i as f32 + 0.5);
                    b.vary(0.1);
                    b.at(Vec3::new(0.0, 0.0, z), rot, |b| {
                        b.cube(
                            mat,
                            Vec3::new(sw - 0.02, ch - 0.02, 0.1),
                            Vec3::new(x, y + ch * 0.5, w * 0.5 - 0.04),
                        );
                    });
                }
            }
            y += ch;
            row += 1;
        }
    }
    // Corbelled cap: two oversailing courses and a slab.
    b.plain();
    b.bevel(
        Mat::Ashlar,
        Vec3::new(w + 0.14, 0.12, w + 0.14),
        Vec3::new(0.0, h - 0.3, z),
        Quat::IDENTITY,
    );
    b.bevel(
        Mat::Ashlar,
        Vec3::new(w + 0.24, 0.1, w + 0.24),
        Vec3::new(0.0, h + 0.03, z),
        Quat::IDENTITY,
    );
    // Clay pots.
    for (i, x) in [-0.22f32, 0.22].into_iter().enumerate() {
        b.vary(0.08);
        let ph = 0.38 + i as f32 * 0.08;
        b.post(Mat::ClayTile, 0.13, 0.1, ph, Vec3::new(x, h + 0.08, z), 10);
        b.post(
            Mat::ClayTile,
            0.12,
            0.13,
            0.06,
            Vec3::new(x, h + 0.08 + ph, z),
            10,
        );
        b.plain();
        b.post(
            Mat::Iron,
            0.08,
            0.08,
            0.02,
            Vec3::new(x, h + 0.15 + ph, z),
            8,
        );
    }
    b.plain();
}

/// A dormer standing out of a roof slope: a window front, cheeks reaching back into the roof
/// and its own little gabled roof (`p.size` = [width, front height, depth]).
pub fn dormer(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, h, d) = (s.x, s.y, s.z);
    let t = 0.12;
    let (face, frame) = match p.style {
        Style::Lacquer => (Mat::Lacquer, Mat::LacquerRed),
        Style::Stone | Style::Castle => (Mat::Plaster, Mat::Ashlar),
        Style::Timber => (Mat::Plaster, Mat::Beam),
    };
    let sink = d * pitch(p.cover).tan() + 0.2;
    // Front, around the window.
    let ww = (w - 0.5).max(0.5);
    let (wy0, wy1) = (0.35, h - 0.2);
    // Plaster takes the building's colour.
    if face == Mat::Plaster {
        b.dyed(Dye::Plaster, Vec3::ONE);
    } else {
        b.plain();
    }
    for (x0, x1) in [(-w * 0.5, -ww * 0.5), (ww * 0.5, w * 0.5)] {
        b.wall(
            face,
            Vec3::new(x1 - x0, h + sink, t),
            Vec3::new((x0 + x1) * 0.5, (h - sink) * 0.5, -t * 0.5),
        );
    }
    b.wall(
        face,
        Vec3::new(ww, wy0 + sink, t),
        Vec3::new(0.0, (wy0 - sink) * 0.5, -t * 0.5),
    );
    // Cheeks.
    for e in [-1.0f32, 1.0] {
        b.wall(
            face,
            Vec3::new(t, h + sink, d),
            Vec3::new(e * (w * 0.5 - t * 0.5), (h - sink) * 0.5, -d * 0.5),
        );
    }
    b.plain();
    // Window: frame, glass, mullion, transom, sill.
    let gh = wy1 - wy0;
    loft_pane(
        p,
        b,
        Vec2::new(ww, gh),
        Vec3::new(0.0, (wy0 + wy1) * 0.5, -t * 0.6 + 0.015),
    );
    b.cube(
        frame,
        Vec3::new(ww + 0.1, 0.08, 0.1),
        Vec3::new(0.0, wy1, -0.03),
    );
    b.cube(
        frame,
        Vec3::new(ww + 0.16, 0.07, 0.16),
        Vec3::new(0.0, wy0, 0.0),
    );
    b.cube(
        frame,
        Vec3::new(0.05, gh, 0.06),
        Vec3::new(0.0, (wy0 + wy1) * 0.5, -0.03),
    );
    b.cube(
        frame,
        Vec3::new(ww, 0.04, 0.05),
        Vec3::new(0.0, wy0 + gh * 0.6, -0.03),
    );
    for e in [-1.0f32, 1.0] {
        b.cube(
            frame,
            Vec3::new(0.08, gh + 0.1, 0.1),
            Vec3::new(e * (ww * 0.5 + 0.02), (wy0 + wy1) * 0.5, -0.03),
        );
    }
    // Its roof, the ridge running back into the main roof.
    let mut r = KitPiece::new("roof", p.style).cover(p.cover).seed(p.seed);
    r.size = [d + 0.3, 0.0, w];
    b.at(
        Vec3::new(0.0, h, -d * 0.5 + 0.15),
        Quat::from_rotation_y(FRAC_PI_2),
        |b| roof(&r, b),
    );
}

/// A conical spire for a round tower (`p.size` = [diameter, height]): slates (or the cover)
/// in rings, an eave ring and a finial with a vane.
pub fn cone(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let big_r = s.x * 0.5 + 0.35;
    let base = -0.2;
    let h = s.y - base;
    let slant = (big_r * big_r + h * h).sqrt();
    // It spreads toward the eaves, as roofs do that throw the rain clear of the wall: how far
    // out it is at a height (a share of its own), and the slope there.
    const SPREAD: f32 = 1.22;
    let out = |t: f32| big_r * (1.0 - t).max(0.0).powf(SPREAD);
    let slope = |t: f32| {
        let run = big_r * SPREAD * (1.0 - t).max(0.0).powf(SPREAD - 1.0);
        let long = (run * run + h * h).sqrt();
        (h / long, run / long)
    };
    let off = Vec3::splat(p.seed as f32 * 1.9);
    let k = course(if p.cover == Cover::Thatch {
        Cover::Shingle
    } else {
        p.cover
    });
    // The deck: a cone just under the tiles.
    b.plain();
    let deck: Vec<[f32; 2]> = std::iter::once([0.0, base])
        .chain((0..=10).map(|i| {
            let t = i as f32 / 10.0;
            [(out(t) - 0.03).max(0.0), base + h * t - 0.02]
        }))
        .collect();
    b.add(
        Mat::Boards,
        &super::home::lathe(&deck, 32),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    b.solid(
        Mat::Boards,
        Vec3::new(big_r * 1.2, h * 0.5, big_r * 1.2),
        Vec3::new(0.0, base + h * 0.25, 0.0),
        Quat::IDENTITY,
    );
    let c = if p.cover == Cover::Copper { 0.6 } else { k.c };
    let n = (slant / c).ceil() as usize;
    for i in 0..n {
        let s0 = i as f32 * c;
        let s1 = (s0 + c + 0.03).min(slant);
        let sm = (s0 + s1) * 0.5;
        let r = out(sm / slant);
        if r < 0.22 {
            break;
        }
        let y = base + h * sm / slant;
        let (sin_p, cos_p) = slope(sm / slant);
        let tw = k.w.0.max(0.2);
        let m = ((TAU * r / tw).ceil() as usize).max(6);
        let a0 = if i % 2 == 1 {
            TAU / m as f32 * 0.5
        } else {
            0.0
        };
        let w = TAU * r / m as f32;
        for j in 0..m {
            let a = a0 + TAU * j as f32 / m as f32;
            let radial = Vec3::new(a.cos(), 0.0, -a.sin());
            let tangent = Vec3::new(-a.sin(), 0.0, -a.cos());
            let normal = radial * sin_p + Vec3::Y * cos_p;
            let down = radial * cos_p - Vec3::Y * sin_p;
            let rot = Quat::from_mat3(&Mat3::from_cols(tangent, normal, down))
                * Quat::from_rotation_x(-k.tilt * 0.6);
            let at = Vec3::new(0.0, y, 0.0) + radial * r + normal * (k.th * 0.5 + 0.01);
            b.vary(k.vary);
            // Moss along the eaves and in patches, and slates bleached in streaks.
            let patch = waves(at * 1.3 + off);
            let moss = ((patch + 0.55 - sm / slant * 1.6) * 1.8).clamp(0.0, 1.0);
            b.tint *= 1.0 + 0.16 * waves(radial * 5.0 + off);
            b.tint *= Vec3::ONE.lerp(Vec3::new(0.78, 0.86, 0.46), moss);
            b.cube_r(
                k.mat,
                Vec3::new(w + 0.01 - k.gap.max(0.0), k.th, s1 - s0),
                at,
                rot,
            );
        }
    }
    b.plain();
    // Little dormers to let the smoke and the damp out, on a wide one.
    if big_r > 2.4 && p.cover != Cover::Copper {
        let (n, first) = (2 + p.seed as usize % 2, b.rng.range(0.0, TAU));
        for i in 0..n {
            let a = first + TAU * i as f32 / n as f32;
            let t = 0.3;
            let turn = Quat::from_rotation_y(a + FRAC_PI_2);
            let at = Vec3::new(0.0, base + h * t, 0.0) + turn * Vec3::Z * (out(t) + 0.12);
            b.at(at, turn, |b| louvre(b, k.mat));
        }
    }
    // Eave ring and the finial: a lead cap, a rod, a ball and a vane.
    b.add(
        Mat::Beam,
        &engine_render::mesh::torus(big_r - 0.05, 0.08, 32),
        Vec3::new(0.0, base - 0.02, 0.0),
        Quat::IDENTITY,
    );
    let top = base + h;
    b.post(
        Mat::Lead,
        0.3,
        0.02,
        0.9,
        Vec3::new(0.0, top - 0.75, 0.0),
        12,
    );
    b.post(Mat::Iron, 0.025, 0.025, 1.4, Vec3::new(0.0, top, 0.0), 6);
    b.ball(Mat::Gold, 0.1, Vec3::new(0.0, top + 0.5, 0.0), 10);
    b.cube(
        Mat::Iron,
        Vec3::new(0.7, 0.3, 0.015),
        Vec3::new(0.3, top + 1.1, 0.0),
    );
    b.cube(
        Mat::Iron,
        Vec3::new(0.5, 0.02, 0.02),
        Vec3::new(0.0, top + 0.85, 0.0),
    );
}

/// A little gabled dormer with louvres, its foot's front edge at the origin, for a spire: its
/// roof is of `cover`.
fn louvre(b: &mut Builder, cover: Mat) {
    let (w, h, back) = (0.62, 0.62, 1.1);
    b.tinted(Vec3::splat(0.1));
    b.cube(
        Mat::Boards,
        Vec3::new(w - 0.06, h + 0.1, back),
        Vec3::new(0.0, h * 0.5, -back * 0.5 - 0.03),
    );
    for s in [-1.0f32, 1.0] {
        // Its cheek, of boards, and the post before it.
        super::aloft::planks(b);
        b.cube(
            Mat::Planks,
            Vec3::new(0.035, h + 0.14, back),
            Vec3::new(s * (w * 0.5 - 0.012), h * 0.5, -back * 0.5 - 0.02),
        );
        super::aloft::oak(b);
        b.cube(
            Mat::Beam,
            Vec3::new(0.08, h + 0.12, 0.1),
            Vec3::new(s * w * 0.5, h * 0.5, -0.04),
        );
    }
    for i in 0..4 {
        super::aloft::planks(b);
        b.cube_r(
            Mat::Planks,
            Vec3::new(w - 0.08, 0.025, 0.13),
            Vec3::new(0.0, 0.1 + 0.15 * i as f32, -0.02),
            Quat::from_rotation_x(0.7),
        );
    }
    // The gable's face and its two slopes.
    super::aloft::planks(b);
    b.prism(
        Mat::Planks,
        &[
            Vec2::new(-w * 0.5, 0.0),
            Vec2::new(w * 0.5, 0.0),
            Vec2::new(0.0, w * 0.6),
        ],
        0.05,
        Vec3::new(0.0, h, -0.05),
        Quat::IDENTITY,
    );
    let lean = 0.6f32.atan2(0.5);
    for s in [-1.0f32, 1.0] {
        for (row, z) in [(0, 0.0), (1, 0.0), (0, 1.0), (1, 1.0), (0, 2.0), (1, 2.0)] {
            b.vary(0.14);
            let across = 0.13 + 0.25 * row as f32;
            b.cube_r(
                cover,
                Vec3::new(0.29, 0.03, 0.43),
                Vec3::new(
                    s * (w * 0.5 + 0.1 - across * lean.cos()),
                    h - 0.1 + across * lean.sin() + 0.02,
                    0.02 - 0.42 * z,
                ),
                Quat::from_rotation_z(-s * lean),
            );
        }
    }
    b.plain();
}

/// A lean-to porch roof on two posts over a door (`p.size` = [width, height, depth]); its
/// back sits on the wall's outside face.
pub fn porch(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, h, d) = (s.x, s.y, s.z);
    let z0 = p.style.thickness() * 0.5;
    let (post_mat, red) = match p.style {
        Style::Lacquer => (Mat::Lacquer, true),
        _ => (Mat::Beam, false),
    };
    for e in [-1.0f32, 1.0] {
        let x = e * (w * 0.5 - 0.12);
        let z = z0 + d - 0.15;
        b.vary(0.06);
        b.bevel(
            post_mat,
            Vec3::new(0.16, h - 0.35, 0.16),
            Vec3::new(x, (h - 0.35) * 0.5 + 0.1, z),
            Quat::IDENTITY,
        );
        b.solid(
            Mat::Beam,
            Vec3::new(0.16, h, 0.16),
            Vec3::new(x, h * 0.5, z),
            Quat::IDENTITY,
        );
        b.plain();
        b.post(Mat::Footing, 0.14, 0.12, 0.12, Vec3::new(x, 0.0, z), 8);
        // A knee brace to the wall plate.
        b.beam(
            if red { Mat::LacquerRed } else { Mat::Beam },
            Vec3::new(x, h - 0.9, z),
            Vec3::new(x - e * 0.5, h - 0.38, z),
            0.1,
            0.1,
        );
    }
    b.bevel(
        if red { Mat::LacquerRed } else { Mat::Beam },
        Vec3::new(w, 0.2, 0.18),
        Vec3::new(0.0, h - 0.3, z0 + d - 0.15),
        Quat::IDENTITY,
    );
    let mut r = KitPiece::new("roof", p.style)
        .cover(p.cover)
        .seed(p.seed)
        .flags(LEAN | OPEN);
    r.size = [w - 0.3, 0.5, d - 0.25];
    b.at(
        Vec3::new(0.0, h - 0.2, z0 + (d - 0.25) * 0.5),
        Quat::IDENTITY,
        |b| roof(&r, b),
    );
}
