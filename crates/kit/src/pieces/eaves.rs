//! The Second City: a lawful city of boulevards, and a second city on its roofs.
//!
//! The upper city (the Eaves) is one long street five floors up. An [`eaves_deck`] is a
//! stretch of it: a deck of dark boards on black iron arches and stone piers, railed along
//! both edges, wide enough to carry houses. An [`eaves_bridge`] crosses a street from deck to
//! deck on an iron arch, with a glazed cabin on its middle if asked. A [`glass_arcade`] is a
//! shopping street's roof of iron ribs and glass, a [`night_sail`] the canvas the riggers
//! spread over the roof street at dawn (two old ships' masts and the sail between them, spread
//! or furled), an [`eaves_pier`] a pier for a deck with none of its own, a [`chimney_stack`] a stack of sooty brick with its pots, and
//! [`cobbled_ground`] the paving under all of it.
//!
//! A deck, an arcade and a sail run along X with their origin in the middle, on the ground
//! (the sail's on the deck it stands on). A bridge's origin is the middle of its walking
//! surface.

use std::f32::consts::PI;

use engine_core::math::{Quat, Vec2, Vec3};

use crate::KitPiece;
use crate::build::Builder;
use crate::mats::Mat;

/// [`eaves_deck`], [`eaves_bridge`]: no railing along the +Z edge.
pub const NO_RAIL_FRONT: u32 = 0x1000;
/// [`eaves_deck`], [`eaves_bridge`]: no railing along the -Z edge.
pub const NO_RAIL_BACK: u32 = 0x2000;
/// [`eaves_deck`]: no piers or arches under it (it rests on something else).
pub const NO_PIERS: u32 = 0x4000;
/// [`eaves_deck`]: the piers stand in a lane under its middle, and iron brackets carry the
/// deck out over the roofs either side.
pub const LANE: u32 = 0x8000;
/// [`eaves_deck`]: a roof of lead sheets instead of boards (the open roofs of the Moon Runs).
pub const LEADS: u32 = 0x1_0000;
/// [`eaves_deck`], [`eaves_bridge`]: a lantern on the railing at every pier.
pub const LANTERNS: u32 = 0x2_0000;
/// [`eaves_deck`]: a deep lattice girder under each edge, for a long stretch with nothing
/// under it but an [`eaves_pier`] at each end.
pub const TRUSS: u32 = 0x4_0000;
/// [`eaves_bridge`]: a glazed cabin on the middle of the span, the way through it open.
pub const CABIN: u32 = 1;
/// [`glass_arcade`]: its panes painted black from above.
pub const BLACK: u32 = 1;
/// [`glass_arcade`]: a walk of boards along its ridge (the Hollow Market's Glass Floor).
pub const BOARDS: u32 = 2;
/// [`night_sail`]: furled for the night, a roll of canvas slung between the masts.
pub const FURLED: u32 = 1;
/// [`cobbled_ground`]: pale flagstones instead of cobbles.
pub const FLAGS: u32 = 1;
/// [`cobbled_ground`]: the dark wet stone of a quay.
pub const QUAY: u32 = 2;

/// How far a lane's piers stand from the deck's middle.
const LANE_HALF: f32 = 4.5;
/// The tints of the upper city's wet boards, of its piers' sooty stone and of sooty brick.
const BOARDS_TINT: Vec3 = Vec3::new(0.5, 0.5, 0.53);
const PIER_TINT: Vec3 = Vec3::new(0.6, 0.6, 0.62);
const SOOT: Vec3 = Vec3::new(0.48, 0.44, 0.44);

/// An iron railing from `x0` to `x1` along the edge at `z`, standing on `y`.
fn railing(b: &mut Builder, x0: f32, x1: f32, y: f32, z: f32) {
    let l = x1 - x0;
    if l < 0.3 {
        return;
    }
    let mid = (x0 + x1) * 0.5;
    b.plain();
    b.cube(
        Mat::Iron,
        Vec3::new(l, 0.07, 0.1),
        Vec3::new(mid, y + 1.12, z),
    );
    b.solid(
        Mat::Iron,
        Vec3::new(l, 1.155, 0.1),
        Vec3::new(mid, y + 0.5775, z),
        Quat::IDENTITY,
    );
    b.cube(
        Mat::Iron,
        Vec3::new(l, 0.05, 0.06),
        Vec3::new(mid, y + 0.16, z),
    );
    let posts = (l / 2.2).round().max(1.0) as usize;
    for i in 0..=posts {
        let x = x0 + l * i as f32 / posts as f32;
        b.cube(
            Mat::Iron,
            Vec3::new(0.1, 1.2, 0.1),
            Vec3::new(x, y + 0.6, z),
        );
        b.ball(Mat::Iron, 0.09, Vec3::new(x, y + 1.26, z), 6);
    }
    let pickets = (l / 0.46).round().max(1.0) as usize;
    for i in 0..pickets {
        let x = x0 + l * (i as f32 + 0.5) / pickets as f32;
        b.cube(
            Mat::Iron,
            Vec3::new(0.035, 0.94, 0.035),
            Vec3::new(x, y + 0.64, z),
        );
    }
}

/// A lantern on an iron standard, its foot at `at`.
fn standard(b: &mut Builder, at: Vec3) {
    b.plain();
    b.post(Mat::Iron, 0.07, 0.05, 2.7, at, 6);
    b.solid(
        Mat::Iron,
        Vec3::new(0.12, 3.1, 0.12),
        at + Vec3::Y * 1.55,
        Quat::IDENTITY,
    );
    let head = at + Vec3::Y * 2.9;
    b.cube(Mat::Iron, Vec3::new(0.36, 0.05, 0.36), at + Vec3::Y * 2.7);
    b.cube(Mat::Glass, Vec3::new(0.3, 0.38, 0.3), head);
    b.ball(Mat::HushLantern, 0.09, head, 6);
    b.cube(Mat::Iron, Vec3::new(0.42, 0.06, 0.42), at + Vec3::Y * 3.12);
    b.post(Mat::Iron, 0.16, 0.0, 0.22, at + Vec3::Y * 3.15, 4);
}

/// An iron arch in the plane `z` from (`x0`, `y0`) to (`x1`, `y0`), rising `rise` at its crown:
/// the part of it from `t0` to `t1` of the way across.
#[allow(clippy::too_many_arguments)]
fn arch_x(b: &mut Builder, x0: f32, x1: f32, y0: f32, rise: f32, z: f32, t0: f32, t1: f32) {
    let steps = 10;
    let at = |t: f32| {
        Vec3::new(
            x0 + (x1 - x0) * t,
            y0 + rise * (PI * t).sin().max(0.0).sqrt(),
            z,
        )
    };
    let mut prev = at(t0);
    for i in 1..=steps {
        let t = t0 + (t1 - t0) * i as f32 / steps as f32;
        let next = at(t);
        b.beam(Mat::Iron, prev, next, 0.3, 0.22);
        prev = next;
    }
}

/// A stretch of the rooftop street (`p.size` = [length, height of the walk over the ground,
/// width]): dark boards on iron girders, an iron arch from pier to pier under each side, stone
/// piers down to the ground and an iron railing along both edges. [`LANE`] stands the piers
/// in a lane under the middle with brackets out to the edges; [`NO_PIERS`] leaves everything
/// under the deck off; [`LEADS`] makes it an open roof of lead; [`LANTERNS`] lights it.
pub fn eaves_deck(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (l, h, w) = (s.x.max(2.0), s.y.max(3.0), s.z.max(2.0));
    let leads = p.flags & LEADS != 0;
    // The walk.
    if leads {
        b.vary(0.05);
        b.cube(
            Mat::Lead,
            Vec3::new(l, 0.26, w),
            Vec3::new(0.0, h - 0.13, 0.0),
        );
        // The rolls between the sheets, and a kerb of slate round the roof.
        let rolls = (l / 2.4).round().max(1.0) as usize;
        for i in 1..rolls {
            let x = -l * 0.5 + l * i as f32 / rolls as f32;
            b.cube(
                Mat::Lead,
                Vec3::new(0.14, 0.09, w - 0.5),
                Vec3::new(x, h + 0.04, 0.0),
            );
        }
        for side in [-1.0, 1.0] {
            b.cube(
                Mat::Slate,
                Vec3::new(l, 0.34, 0.4),
                Vec3::new(0.0, h + 0.1, side * (w * 0.5 - 0.2)),
            );
        }
    } else {
        b.tinted(BOARDS_TINT);
        b.cube(
            Mat::Deck,
            Vec3::new(l, 0.26, w),
            Vec3::new(0.0, h - 0.13, 0.0),
        );
    }
    b.plain();
    // (The walk is stood on, and so is everything under it that is big enough to be.)
    b.solid(
        if leads { Mat::Lead } else { Mat::Deck },
        Vec3::new(l, 0.26, w),
        Vec3::new(0.0, h - 0.13, 0.0),
        Quat::IDENTITY,
    );
    if leads {
        for side in [-1.0, 1.0] {
            b.solid(
                Mat::Slate,
                Vec3::new(l, 0.34, 0.4),
                Vec3::new(0.0, h + 0.1, side * (w * 0.5 - 0.2)),
                Quat::IDENTITY,
            );
        }
    }
    let under = h - 0.26;
    // The girders along both edges.
    for side in [-1.0, 1.0] {
        b.wall(
            Mat::Iron,
            Vec3::new(l, 0.6, 0.24),
            Vec3::new(0.0, under - 0.3, side * (w * 0.5 - 0.14)),
        );
    }
    if p.flags & TRUSS != 0 {
        // A lattice girder under each edge: a bottom chord, posts and crossed diagonals.
        let deep = 2.2;
        let panels = (l / 2.6).round().max(1.0) as usize;
        let panel = l / panels as f32;
        for side in [-1.0, 1.0] {
            let z = side * (w * 0.5 - 0.14);
            b.wall(
                Mat::Iron,
                Vec3::new(l, 0.26, 0.24),
                Vec3::new(0.0, under - deep, z),
            );
            for i in 0..=panels {
                let x = -l * 0.5 + panel * i as f32;
                b.cube(
                    Mat::Iron,
                    Vec3::new(0.12, deep - 0.6, 0.12),
                    Vec3::new(x, under - 0.6 - (deep - 0.6) * 0.5, z),
                );
                if i < panels {
                    let (top, foot) = (under - 0.6, under - deep + 0.1);
                    b.beam(
                        Mat::Iron,
                        Vec3::new(x, top, z),
                        Vec3::new(x + panel, foot, z),
                        0.1,
                        0.08,
                    );
                    b.beam(
                        Mat::Iron,
                        Vec3::new(x, foot, z),
                        Vec3::new(x + panel, top, z),
                        0.1,
                        0.08,
                    );
                }
            }
        }
    }
    if p.flags & NO_PIERS == 0 {
        let lane = p.flags & LANE != 0 && w * 0.5 - 0.9 > LANE_HALF;
        let zp = if lane { LANE_HALF } else { w * 0.5 - 0.9 };
        let bays = (l / 11.0).round().max(1.0) as usize;
        let bay = l / bays as f32;
        let rise = (bay * 0.3).min(4.4).min(h * 0.35);
        let spring = under - 0.5 - rise;
        for side in [-1.0, 1.0] {
            let z = side * zp;
            if lane {
                b.cube(
                    Mat::Iron,
                    Vec3::new(l, 0.5, 0.22),
                    Vec3::new(0.0, under - 0.25, z),
                );
            }
            for i in 0..bays {
                let x = -l * 0.5 + bay * (i as f32 + 0.5);
                // The pier: a plinth, a shaft of sooty stone and a cap the arches spring from.
                b.tinted(PIER_TINT);
                b.wall(Mat::Ashlar, Vec3::new(1.7, 0.7, 1.7), Vec3::new(x, 0.35, z));
                b.wall(
                    Mat::Ashlar,
                    Vec3::new(1.25, spring - 0.7, 1.25),
                    Vec3::new(x, 0.7 + (spring - 0.7) * 0.5, z),
                );
                b.wall(
                    Mat::Ashlar,
                    Vec3::new(1.6, 0.34, 1.6),
                    Vec3::new(x, spring + 0.17, z),
                );
                b.plain();
                // An iron column on the cap, up to the girder.
                b.wall(
                    Mat::Iron,
                    Vec3::new(0.34, under - spring - 0.3, 0.34),
                    Vec3::new(x, (under + spring + 0.3) * 0.5, z),
                );
                // The arch to the next pier, or half an arch to the end of the piece, where
                // the next piece's half meets it.
                if i + 1 < bays {
                    arch_x(b, x, x + bay, spring + 0.34, rise, z, 0.0, 1.0);
                    for t in [0.2f32, 0.8] {
                        let ax = x + bay * t;
                        let ay = spring + 0.34 + rise * (PI * t).sin().sqrt();
                        b.cube(
                            Mat::Iron,
                            Vec3::new(0.12, (under - 0.5 - ay).max(0.05), 0.12),
                            Vec3::new(ax, (under - 0.5 + ay) * 0.5, z),
                        );
                    }
                }
                if i == 0 {
                    arch_x(b, x - bay, x, spring + 0.34, rise, z, 0.5, 1.0);
                }
                if i + 1 == bays {
                    arch_x(b, x, x + bay, spring + 0.34, rise, z, 0.0, 0.5);
                }
                // Out to the deck's edge on a bracket.
                if lane {
                    let edge = side * (w * 0.5 - 0.3);
                    b.beam(
                        Mat::Iron,
                        Vec3::new(x, spring + 0.6, z),
                        Vec3::new(x, under - 0.55, edge),
                        0.24,
                        0.2,
                    );
                    b.beam(
                        Mat::Iron,
                        Vec3::new(x, spring + 2.6, z + side * 0.2),
                        Vec3::new(x, under - 0.6, z + (edge - z) * 0.55),
                        0.16,
                        0.14,
                    );
                }
            }
        }
        // The girders across, at every pier and between.
        for i in 0..bays * 2 {
            let x = -l * 0.5 + bay * 0.5 * (i as f32 + 0.5);
            let deep = if i % 2 == 0 { 0.34 } else { 0.5 };
            b.cube(
                Mat::Iron,
                Vec3::new(0.22, deep, w - 0.4),
                Vec3::new(x, under - deep * 0.5, 0.0),
            );
        }
        // A shallow arch across from pier to pier of each pair.
        if zp > 3.0 {
            let cross = (zp * 0.45).min(rise);
            for i in 0..bays {
                let x = -l * 0.5 + bay * (i as f32 + 0.5);
                let steps = 8;
                let at = |t: f32| {
                    Vec3::new(
                        x,
                        under - 0.5 - cross + cross * (PI * t).sin().max(0.0).sqrt(),
                        -zp + 2.0 * zp * t,
                    )
                };
                let mut prev = at(0.0);
                for k in 1..=steps {
                    let next = at(k as f32 / steps as f32);
                    b.beam(Mat::Iron, prev, next, 0.24, 0.18);
                    prev = next;
                }
            }
        }
    }
    if leads {
        return;
    }
    for (side, off) in [(1.0, NO_RAIL_FRONT), (-1.0, NO_RAIL_BACK)] {
        if p.flags & off != 0 {
            continue;
        }
        let z = side * (w * 0.5 - 0.1);
        railing(b, -l * 0.5, l * 0.5, h, z);
        if p.flags & LANTERNS != 0 {
            let bays = (l / 11.0).round().max(1.0) as usize;
            for i in (0..bays).step_by(2) {
                let x = -l * 0.5 + l / bays as f32 * (i as f32 + 0.5);
                standard(b, Vec3::new(x, h, z - side * 0.2));
            }
        }
    }
}

/// A pier for a deck that has none of its own (`p.size` = [width, height to the deck's
/// underside, depth]): a plinth and shaft of sooty stone, an iron column on its cap and four
/// curved brackets spreading under the girders.
pub fn eaves_pier(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, h, d) = (s.x.max(0.6), s.y.max(3.0), s.z.max(0.6));
    let spring = h - (h * 0.2).clamp(2.0, 4.5);
    b.tinted(PIER_TINT);
    b.wall(
        Mat::Ashlar,
        Vec3::new(w + 0.5, 0.7, d + 0.5),
        Vec3::new(0.0, 0.35, 0.0),
    );
    b.wall(
        Mat::Ashlar,
        Vec3::new(w, spring - 0.7, d),
        Vec3::new(0.0, 0.7 + (spring - 0.7) * 0.5, 0.0),
    );
    b.wall(
        Mat::Ashlar,
        Vec3::new(w + 0.36, 0.34, d + 0.36),
        Vec3::new(0.0, spring + 0.17, 0.0),
    );
    b.plain();
    b.wall(
        Mat::Iron,
        Vec3::new(0.36, h - spring - 0.34, 0.36),
        Vec3::new(0.0, (h + spring + 0.34) * 0.5, 0.0),
    );
    b.cube(
        Mat::Iron,
        Vec3::new(1.1, 0.16, 1.1),
        Vec3::new(0.0, h - 0.08, 0.0),
    );
    let reach = (h - spring) * 0.9;
    for (dx, dz) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        let out = Vec3::new(dx, 0.0, dz);
        let steps = 5;
        let at = |t: f32| {
            out * (0.2 + reach * (1.0 - (1.0 - t) * (1.0 - t)))
                + Vec3::Y * (spring + 0.4 + (h - spring - 0.6) * t)
        };
        let mut prev = at(0.0);
        for k in 1..=steps {
            let next = at(k as f32 / steps as f32);
            b.beam(Mat::Iron, prev, next, 0.2, 0.16);
            prev = next;
        }
    }
}

/// A bridge from one deck of the rooftop street to another (`p.size` = [span, how far its
/// arch drops at the ends, width]): boards on two iron arches, railed. [`CABIN`] stands a
/// glazed cabin on its middle, the way through it open.
pub fn eaves_bridge(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (l, drop, w) = (s.x.max(3.0), s.y.max(1.0), s.z.max(1.5));
    b.tinted(BOARDS_TINT);
    b.wall(Mat::Deck, Vec3::new(l, 0.24, w), Vec3::new(0.0, -0.12, 0.0));
    b.plain();
    for side in [-1.0, 1.0] {
        let z = side * (w * 0.5 - 0.16);
        b.wall(Mat::Iron, Vec3::new(l, 0.5, 0.24), Vec3::new(0.0, -0.49, z));
        // The arch rib under the girder, and the posts that stand on it.
        let rib = |x: f32| {
            let u = 2.0 * x / l;
            -0.8 - (drop - 0.8).max(0.2) * u * u
        };
        let steps = 14;
        let mut prev = Vec3::new(-l * 0.5, rib(-l * 0.5), z);
        for i in 1..=steps {
            let x = -l * 0.5 + l * i as f32 / steps as f32;
            let next = Vec3::new(x, rib(x), z);
            b.beam(Mat::Iron, prev, next, 0.34, 0.26);
            if i < steps {
                b.cube(
                    Mat::Iron,
                    Vec3::new(0.12, (-0.74 - rib(x)).max(0.05), 0.12),
                    Vec3::new(x, (-0.74 + rib(x)) * 0.5, z),
                );
            }
            prev = next;
        }
    }
    let ties = (l / 3.0).round().max(2.0) as usize;
    for i in 0..=ties {
        let x = -l * 0.5 + l * i as f32 / ties as f32;
        b.cube(
            Mat::Iron,
            Vec3::new(0.18, 0.3, w - 0.4),
            Vec3::new(x, -0.4, 0.0),
        );
    }
    let cabin = p.flags & CABIN != 0;
    let half = if cabin {
        (l * 0.14).clamp(1.8, 3.4)
    } else {
        0.0
    };
    for (side, off) in [(1.0, NO_RAIL_FRONT), (-1.0, NO_RAIL_BACK)] {
        if p.flags & off != 0 {
            continue;
        }
        let z = side * (w * 0.5 - 0.1);
        if cabin {
            railing(b, -l * 0.5, -half - 0.1, 0.0, z);
            railing(b, half + 0.1, l * 0.5, 0.0, z);
        } else {
            railing(b, -l * 0.5, l * 0.5, 0.0, z);
        }
        if p.flags & LANTERNS != 0 {
            for x in [-l * 0.32, l * 0.32] {
                standard(b, Vec3::new(x, 0.0, z - side * 0.2));
            }
        }
    }
    if !cabin {
        return;
    }
    // The cabin: a frame of black timber a little wider than the bridge, lit windows up and
    // down the street, an open doorway at each end and a slate roof.
    let (cw, ch) = (w + 0.9, 3.1);
    let dark = Vec3::new(0.34, 0.31, 0.3);
    b.tinted(dark);
    for sx in [-1.0, 1.0] {
        for sz in [-1.0, 1.0] {
            b.cube(
                Mat::Beam,
                Vec3::new(0.24, ch, 0.24),
                Vec3::new(sx * half, ch * 0.5, sz * cw * 0.5),
            );
        }
        // The end walls, either side of the doorway and over it.
        let door = (w * 0.5 - 0.5).clamp(0.6, 1.1);
        for sz in [-1.0, 1.0] {
            let wide = cw * 0.5 - door;
            b.wall(
                Mat::Boards,
                Vec3::new(0.14, ch, wide),
                Vec3::new(sx * half, ch * 0.5, sz * (door + wide * 0.5)),
            );
        }
        b.wall(
            Mat::Boards,
            Vec3::new(0.14, ch - 2.3, door * 2.0),
            Vec3::new(sx * half, 2.3 + (ch - 2.3) * 0.5, 0.0),
        );
    }
    for sz in [-1.0, 1.0] {
        let z = sz * cw * 0.5;
        // A sill wall, a band over the windows and the windows between.
        b.tinted(dark);
        b.cube(
            Mat::Boards,
            Vec3::new(half * 2.0, 1.0, 0.14),
            Vec3::new(0.0, 0.5, z),
        );
        // (The whole side, its windows too.)
        b.solid(
            Mat::Boards,
            Vec3::new(half * 2.0, ch, 0.14),
            Vec3::new(0.0, ch * 0.5, z),
            Quat::IDENTITY,
        );
        b.cube(
            Mat::Boards,
            Vec3::new(half * 2.0, 0.5, 0.14),
            Vec3::new(0.0, ch - 0.25, z),
        );
        b.cube(
            Mat::Boards,
            Vec3::new(half * 2.0 + 0.3, 0.3, 0.5),
            Vec3::new(0.0, -0.2, z),
        );
        b.plain();
        b.cube(
            Mat::LitWindow,
            Vec3::new(half * 2.0 - 0.2, ch - 1.5, 0.06),
            Vec3::new(0.0, 1.0 + (ch - 1.5) * 0.5, z),
        );
        b.tinted(dark);
        let bars = ((half * 2.0) / 0.8).round().max(2.0) as usize;
        for i in 1..bars {
            let x = -half + half * 2.0 * i as f32 / bars as f32;
            b.cube(
                Mat::Beam,
                Vec3::new(0.08, ch - 1.5, 0.1),
                Vec3::new(x, 1.0 + (ch - 1.5) * 0.5, z),
            );
        }
        b.cube(
            Mat::Beam,
            Vec3::new(half * 2.0, 0.07, 0.1),
            Vec3::new(0.0, 1.0 + (ch - 1.5) * 0.55, z),
        );
    }
    b.tinted(Vec3::new(0.5, 0.52, 0.58));
    let eave = half + 0.5;
    let gable = [
        Vec2::new(-eave, ch),
        Vec2::new(eave, ch),
        Vec2::new(0.0, ch + half * 0.62),
    ];
    b.prism(Mat::Slate, &gable, cw + 0.9, Vec3::ZERO, Quat::IDENTITY);
    // (Its two slopes, to be run over.)
    let pitch = (half * 0.62).atan2(eave);
    for sx in [-1.0, 1.0] {
        b.solid(
            Mat::Slate,
            Vec3::new(eave.hypot(half * 0.62), 0.14, cw + 0.9),
            Vec3::new(sx * eave * 0.5, ch + half * 0.31 - 0.07, 0.0),
            Quat::from_rotation_z(-sx * pitch),
        );
    }
    b.plain();
    b.cube(
        Mat::Iron,
        Vec3::new(0.12, 0.12, cw + 1.1),
        Vec3::new(0.0, ch + half * 0.62 + 0.04, 0.0),
    );
    for sx in [-1.0, 1.0] {
        let at = Vec3::new(sx * (half + 0.35), 2.45, cw * 0.5 - 0.5);
        b.cube(Mat::Glass, Vec3::new(0.24, 0.3, 0.24), at);
        b.ball(Mat::HushLantern, 0.08, at, 6);
        b.cube(Mat::Iron, Vec3::new(0.3, 0.05, 0.3), at + Vec3::Y * 0.18);
    }
}

/// The roof of a covered shopping street (`p.size` = [length, height of its ridge, width]):
/// iron columns along both sides, arched iron ribs across and glass between them, with gas
/// lamps hung under the ridge. [`BLACK`] paints the glass over; [`BOARDS`] lays a walk of
/// boards along the ridge.
pub fn glass_arcade(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (l, h, w) = (s.x.max(4.0), s.y.max(4.0), s.z.max(3.0));
    let rise = (w * 0.34).min(h * 0.5);
    let eave = h - rise;
    b.plain();
    let bays = (l / 5.0).round().max(1.0) as usize;
    let bay = l / bays as f32;
    let curve = |t: f32| {
        (
            eave + rise * (PI * t).sin().max(0.0).powf(0.75),
            -w * 0.5 + w * t,
        )
    };
    let steps = 8;
    for i in 0..=bays {
        let x = -l * 0.5 + bay * i as f32;
        for side in [-1.0, 1.0] {
            b.post(
                Mat::Iron,
                0.16,
                0.12,
                eave,
                Vec3::new(x, 0.0, side * w * 0.5),
                8,
            );
            b.cube(
                Mat::Iron,
                Vec3::new(0.5, 0.3, 0.5),
                Vec3::new(x, 0.15, side * w * 0.5),
            );
            b.solid(
                Mat::Iron,
                Vec3::new(0.3, eave, 0.3),
                Vec3::new(x, eave * 0.5, side * w * 0.5),
                Quat::IDENTITY,
            );
        }
        let mut prev = curve(0.0);
        for k in 1..=steps {
            let next = curve(k as f32 / steps as f32);
            b.beam(
                Mat::Iron,
                Vec3::new(x, prev.0, prev.1),
                Vec3::new(x, next.0, next.1),
                0.2,
                0.14,
            );
            prev = next;
        }
        // A tie across at the eaves with a ring over it, as such roofs have.
        if i % 2 == 0 {
            b.cube(
                Mat::Iron,
                Vec3::new(0.08, 0.08, w),
                Vec3::new(x, eave + 0.04, 0.0),
            );
        }
    }
    for side in [-1.0, 1.0] {
        b.wall(
            Mat::Iron,
            Vec3::new(l, 0.34, 0.22),
            Vec3::new(0.0, eave - 0.1, side * w * 0.5),
        );
    }
    // The glass, a strip to each step of the curve, and a purlin along each joint.
    let pane = if p.flags & BLACK != 0 {
        Mat::Lead
    } else {
        Mat::Glass
    };
    let mut prev = curve(0.0);
    for k in 1..=steps {
        let next = curve(k as f32 / steps as f32);
        let (dy, dz) = (next.0 - prev.0, next.1 - prev.1);
        let long = dy.hypot(dz);
        let rot = Quat::from_rotation_x(-dy.atan2(dz));
        b.cube_r(
            pane,
            Vec3::new(l, 0.04, long + 0.02),
            Vec3::new(0.0, (prev.0 + next.0) * 0.5 + 0.09, (prev.1 + next.1) * 0.5),
            rot,
        );
        // (Glass in iron: it bears a runner.)
        b.solid(
            pane,
            Vec3::new(l, 0.12, long + 0.02),
            Vec3::new(0.0, (prev.0 + next.0) * 0.5 + 0.05, (prev.1 + next.1) * 0.5),
            rot,
        );
        if k < steps {
            b.cube(
                Mat::Iron,
                Vec3::new(l, 0.1, 0.1),
                Vec3::new(0.0, next.0 + 0.04, next.1),
            );
        }
        prev = next;
    }
    b.wall(
        Mat::Iron,
        Vec3::new(l, 0.2, 0.6),
        Vec3::new(0.0, h + 0.14, 0.0),
    );
    // Gas lamps under the ridge.
    for i in 0..bays {
        if i % 2 == 1 {
            continue;
        }
        let x = -l * 0.5 + bay * (i as f32 + 0.5);
        let at = Vec3::new(x, h - 1.5, 0.0);
        b.cube(Mat::Iron, Vec3::new(0.05, 1.3, 0.05), at + Vec3::Y * 0.8);
        b.cube(Mat::Glass, Vec3::new(0.4, 0.46, 0.4), at);
        b.ball(Mat::HushLantern, 0.12, at, 6);
        b.cube(Mat::Iron, Vec3::new(0.5, 0.06, 0.5), at + Vec3::Y * 0.26);
    }
    if p.flags & BOARDS != 0 {
        let top = h + 0.75;
        b.tinted(BOARDS_TINT);
        b.wall(
            Mat::Deck,
            Vec3::new(l, 0.16, 4.4),
            Vec3::new(0.0, top - 0.08, 0.0),
        );
        b.plain();
        for i in 0..=bays {
            let x = -l * 0.5 + bay * i as f32;
            for side in [-1.0, 1.0] {
                let z = side * 1.9;
                let foot = curve(0.5 + side * 1.9 / w).0;
                b.cube(
                    Mat::Iron,
                    Vec3::new(0.12, (top - foot).max(0.1), 0.12),
                    Vec3::new(x, (top + foot) * 0.5, z),
                );
            }
        }
        for side in [-1.0, 1.0] {
            railing(b, -l * 0.5, l * 0.5, top, side * 2.1);
        }
    }
}

/// A night-sail (`p.size` = [from mast to mast, the masts' height, the sail's width]): two
/// old ships' masts stepped into the roof and the great canvas the riggers spread between
/// them at dawn, its hems stitched with ward-thread that shows cold blue. [`FURLED`] rolls it
/// up for the night.
pub fn night_sail(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (l, h, w) = (s.x.max(4.0), s.y.max(4.0), s.z.max(2.0));
    let yard = h * 0.8;
    for end in [-1.0, 1.0] {
        let x = end * l * 0.5;
        b.vary(0.08);
        b.post(Mat::Bark, 0.3, 0.15, h, Vec3::new(x, 0.0, 0.0), 8);
        b.solid(
            Mat::Bark,
            Vec3::new(0.4, h, 0.4),
            Vec3::new(x, h * 0.5, 0.0),
            Quat::IDENTITY,
        );
        b.plain();
        b.wall(Mat::Iron, Vec3::new(0.9, 0.5, 0.9), Vec3::new(x, 0.25, 0.0));
        for y in [h * 0.3, h * 0.55] {
            b.post(Mat::Iron, 0.29, 0.28, 0.12, Vec3::new(x, y, 0.0), 8);
        }
        // The crosstrees, the yard the sail is bent to, and the stays down to the deck.
        b.cube(
            Mat::Beam,
            Vec3::new(0.2, 0.14, 2.4),
            Vec3::new(x, h * 0.9, 0.0),
        );
        b.rod(
            Mat::Beam,
            Vec3::new(x, yard, -w * 0.5),
            Vec3::new(x, yard, w * 0.5),
            0.11,
            6,
        );
        for side in [-1.0, 1.0] {
            b.rod(
                Mat::Rope,
                Vec3::new(x, h * 0.97, 0.0),
                Vec3::new(x, 0.1, side * w * 0.5),
                0.03,
                4,
            );
            b.rod(
                Mat::Rope,
                Vec3::new(x, h * 0.97, 0.0),
                Vec3::new(x, yard, side * w * 0.5),
                0.025,
                4,
            );
        }
        b.ball(Mat::Iron, 0.2, Vec3::new(x, h, 0.0), 6);
    }
    let steps = 12;
    if p.flags & FURLED != 0 {
        // A long roll of canvas slung between the yards, lashed every few feet.
        let sag = l * 0.035;
        let at = |t: f32| {
            Vec3::new(
                -l * 0.5 + l * t,
                yard - 0.4 - sag * 4.0 * t * (1.0 - t),
                0.0,
            )
        };
        let mut prev = at(0.0);
        for i in 1..=steps {
            let next = at(i as f32 / steps as f32);
            b.plain();
            b.rod(Mat::NightCanvas, prev, next, 0.36, 8);
            // Only a glint of the thread shows where a fold lies open.
            if i % 3 == 1 {
                let along = (next - prev).normalize_or_zero();
                let mid = (prev + next) * 0.5 - Vec3::Y * 0.37;
                b.rod(
                    Mat::WardCyan,
                    mid - along * 0.3,
                    mid + along * 0.3,
                    0.018,
                    4,
                );
            }
            b.post(
                Mat::Rope,
                0.38,
                0.38,
                0.1,
                (prev + next) * 0.5 - Vec3::Y * 0.05,
                8,
            );
            prev = next;
        }
        return;
    }
    // Spread: the canvas hangs in a shallow curve from yard to yard.
    let sag = l * 0.07;
    let at = |t: f32| (-l * 0.5 + l * t, yard - sag * 4.0 * t * (1.0 - t));
    let mut prev = at(0.0);
    for i in 1..=steps {
        let next = at(i as f32 / steps as f32);
        let (dx, dy) = (next.0 - prev.0, next.1 - prev.1);
        let long = dx.hypot(dy);
        let rot = Quat::from_rotation_z(dy.atan2(dx));
        let mid = Vec3::new((prev.0 + next.0) * 0.5, (prev.1 + next.1) * 0.5, 0.0);
        b.vary(0.06);
        b.cube_r(
            Mat::NightCanvas,
            Vec3::new(long + 0.03, 0.035, w * 0.96),
            mid,
            rot,
        );
        b.plain();
        for side in [-1.0, 1.0] {
            b.cube_r(
                Mat::WardCyan,
                Vec3::new(long + 0.03, 0.05, 0.07),
                mid + Vec3::new(0.0, -0.03, side * w * 0.48),
                rot,
            );
        }
        // A sheet from the hem down to the deck, here and there.
        if i % 4 == 2 {
            for side in [-1.0, 1.0] {
                b.rod(
                    Mat::Rope,
                    mid + Vec3::Z * side * w * 0.48,
                    Vec3::new(mid.x, 0.1, side * w * 0.5),
                    0.025,
                    4,
                );
            }
        }
        prev = next;
    }
}

/// A chimney stack (`p.size` = [width, height, depth]): sooty brick with a corbelled cap and
/// a row of clay pots.
pub fn chimney_stack(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, h, d) = (s.x.max(0.4), s.y.max(0.6), s.z.max(0.4));
    b.tinted(SOOT);
    b.wall(Mat::Brick, Vec3::new(w, h, d), Vec3::new(0.0, h * 0.5, 0.0));
    b.cube(
        Mat::Brick,
        Vec3::new(w + 0.16, 0.22, d + 0.16),
        Vec3::new(0.0, h - 0.36, 0.0),
    );
    b.wall(
        Mat::Brick,
        Vec3::new(w + 0.3, 0.2, d + 0.3),
        Vec3::new(0.0, h - 0.1, 0.0),
    );
    let pots = ((w / 0.5).floor() as usize).clamp(1, 6);
    for i in 0..pots {
        let x = -w * 0.5 + w * (i as f32 + 0.5) / pots as f32;
        b.vary(0.2);
        let tall = b.rng.range(0.45, 0.95);
        b.post(
            Mat::ClayTile,
            0.15,
            0.11,
            tall,
            Vec3::new(x, h, b.rng.range(-0.1, 0.1) * d),
            7,
        );
    }
    b.plain();
}

/// Paving (`p.size` = [length, thickness, width]; the origin is the middle of its top):
/// cobbles, or with [`FLAGS`] pale flagstones, or with [`QUAY`] the dark wet stone of a quay.
pub fn cobbled_ground(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (l, t, w) = (s.x.max(0.5), s.y.max(0.05), s.z.max(0.5));
    b.plain();
    let mat = if p.flags & QUAY != 0 {
        Mat::DamWet
    } else if p.flags & FLAGS != 0 {
        Mat::Limestone
    } else {
        Mat::Cobbles
    };
    if p.flags & FLAGS != 0 && p.flags & QUAY == 0 {
        // Worn, sooted flagstones: pale limestone glares under gas light.
        b.tinted(Vec3::new(0.62, 0.59, 0.55));
    }
    b.wall(mat, Vec3::new(l, t, w), Vec3::new(0.0, -t * 0.5, 0.0));
    b.plain();
}
