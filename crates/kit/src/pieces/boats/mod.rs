//! Boats put together from parts: a hull of lapped strakes, a deck, and on it a cabin with lit
//! windows, a mast with its sail furled, nets, cargo, awnings and lamps. The seed rolls which
//! of them, their colours and what lies about, so that no two moored side by side are alike.
//!
//! A boat lies along x with its bow at +x, its middle over the origin and y = 0 the water.
//! `size` = [length, how high the quay is it is tied to, breadth].

mod fit;
mod hull;

use std::f32::consts::{FRAC_PI_2, TAU};

use engine_core::math::{Quat, Vec3};
use engine_render::mesh::{cylinder, torus};

use self::fit::{Cabin, Hole, Look};
use self::hull::{Coat, Lines, swept};
use super::hung::line_of_washing;
use super::landmarks::cloth;
use super::props::{bucket, sack};
use super::square;
use super::water::{lantern_body, storm_lantern};
use crate::build::Builder;
use crate::mats::{Mat, Wood};
use crate::pattern::Art;
use crate::{KitPiece, Style};

/// Its mast is down and lies along the boat: for channels under bridges and low lines.
pub const MAST_DOWN: u32 = 1;
/// Two ropes go from it to the quay on its left (-z), or on its right.
pub const TIED_LEFT: u32 = 2;
pub const TIED_RIGHT: u32 = 4;
/// No lantern on it.
pub const DARK: u32 = 8;

/// How far from a boat's side the quay is its ropes go to, meters.
pub const OFF_QUAY: f32 = 0.45;

/// How high the tallest thing on a boat stands over the water, meters.
pub fn tall(p: &KitPiece) -> f32 {
    let s = p.size();
    let low = p.flags & MAST_DOWN != 0;
    match p.piece.as_str() {
        "fishing_boat" if !low => 1.2 + s.x * 0.68,
        "barge" if !low => 1.0 + s.x * 0.52,
        "houseboat" => 4.3,
        "market_boat" => 2.9,
        "rowing_boat" => 1.1,
        _ => 3.7,
    }
}

/// The tint that gives boards the colour (linear) `r`, `g`, `b`. (Their own is a brown so dark
/// that a tint of 2 on it is still a brown: paint has to be named by what it is to look like.)
const fn coloured(r: f32, g: f32, b: f32) -> Vec3 {
    Vec3::new(r / 0.053, g / 0.024, b / 0.0105)
}

/// Wood that has been in the sun and the wet for years.
pub(super) const GREY: Vec3 = coloured(0.15, 0.124, 0.094);
/// Oiled, and not so old.
const OAK: Vec3 = coloured(0.115, 0.068, 0.036);
/// Tarred.
const TAR: Vec3 = coloured(0.02, 0.018, 0.017);

/// What people here paint their boats with: red lead, sea green, ochre, green, white, blue and
/// rust.
const PAINTS: [Vec3; 7] = [
    coloured(0.3, 0.045, 0.03),
    coloured(0.04, 0.16, 0.18),
    coloured(0.42, 0.24, 0.05),
    coloured(0.05, 0.15, 0.07),
    coloured(0.52, 0.48, 0.4),
    coloured(0.055, 0.1, 0.2),
    coloured(0.3, 0.115, 0.04),
];

/// Sails: tanned with bark, ochre, or left as they were.
const SAILS: [Vec3; 4] = [
    Vec3::new(0.34, 0.1, 0.06),
    Vec3::new(0.46, 0.27, 0.1),
    Vec3::new(0.62, 0.55, 0.42),
    Vec3::new(0.2, 0.14, 0.12),
];

fn roll(p: &KitPiece, k: u32) -> usize {
    let mut h = p.seed.wrapping_mul(0x9e37_79b9) ^ k.wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 15)).wrapping_mul(0xc2b2_ae35);
    ((h ^ (h >> 13)) >> 4) as usize
}

fn coat(p: &KitPiece) -> Coat {
    let paint = roll(p, 2);
    let wood = match roll(p, 1) % 7 {
        0 | 1 => TAR,
        2 => OAK,
        3 => GREY * 0.8,
        4 => PAINTS[4] * 0.8,
        // (Painted all over, the top strake in another colour.)
        _ => PAINTS[(paint + 1 + roll(p, 3) % 3) % PAINTS.len()] * 0.75,
    };
    Coat {
        wood,
        paint: PAINTS[paint % PAINTS.len()],
    }
}

fn look(p: &KitPiece, coat: Coat) -> Look {
    let paint = PAINTS[(roll(p, 2) + 1 + roll(p, 3) % 5) % PAINTS.len()];
    let wood = match roll(p, 4) % 4 {
        // (Paint on a whole cabin has had more sun than a strake's.)
        0 => coat.paint.lerp(GREY, 0.22) * 0.72,
        1 => GREY * 0.62,
        2 => OAK * 0.9,
        _ => GREY * 0.9,
    };
    Look {
        wood,
        paint: paint * 0.85,
        lit: p.style == Style::Lacquer,
        shutters: false,
        flowers: false,
    }
}

/// The boxes one stands on and bumps into: the hull up to its deck, narrower at its ends.
fn body(b: &mut Builder, l: &Lines, deck: f32) {
    let deep = 0.7;
    for (from, to) in [(-1.0f32, -0.62f32), (-0.62, 0.55), (0.55, 0.9)] {
        let z = l.room(from * l.half, deck).min(l.room(to * l.half, deck));
        let z = z.max(0.25) + 0.06;
        b.solid(
            Mat::Boards,
            Vec3::new((to - from) * l.half, deep, z * 2.0),
            Vec3::new((from + to) * 0.5 * l.half, deck - deep * 0.5, 0.0),
            Quat::IDENTITY,
        );
    }
}

/// Ropes to the quay, each round a cleat on the rail.
fn tied(p: &KitPiece, b: &mut Builder, l: &Lines) {
    for (flag, side) in [(TIED_LEFT, -1.0f32), (TIED_RIGHT, 1.0)] {
        if p.flags & flag == 0 {
            continue;
        }
        for t in [-0.8f32, 0.74] {
            let at = l.skin(t, 1.0);
            let cleat = Vec3::new(at.x, at.y + 0.07, at.z * side * 0.97);
            let quay = Vec3::new(
                at.x + t.signum() * 0.5,
                p.size().y,
                side * (l.wide + OFF_QUAY),
            );
            b.tinted(Vec3::splat(0.8));
            b.rope(Mat::Rope, cleat, quay, 0.1, 0.016);
            b.add(
                Mat::Rope,
                &torus(0.05, 0.018, 8),
                cleat,
                Quat::from_rotation_z(FRAC_PI_2),
            );
        }
    }
    b.plain();
}

/// Rope fenders over the sides.
fn fenders(b: &mut Builder, l: &Lines, n: usize) {
    for side in [-1.0f32, 1.0] {
        for i in 0..n {
            let t = (i as f32 + 0.5) / n as f32 * 1.3 - 0.65 + b.rng.s() * 0.05;
            let top = l.skin(t, 1.0) * Vec3::new(1.0, 1.0, side);
            let low = l.skin(t, 0.72);
            let at = Vec3::new(low.x, low.y - 0.05, (low.z + 0.11) * side);
            b.tinted(Vec3::new(0.62, 0.55, 0.45) * b.rng.range(0.7, 1.0));
            b.add(
                Mat::Rope,
                &cylinder(0.055, 0.075, 0.34, 8),
                at,
                Quat::IDENTITY,
            );
            b.rod(
                Mat::Rope,
                at + Vec3::Y * 0.16,
                top + Vec3::Y * 0.03,
                0.01,
                4,
            );
        }
    }
    b.plain();
}

/// A lantern of the kind this boat has, hung from `at`.
fn light(p: &KitPiece, b: &mut Builder, at: Vec3) {
    if p.flags & DARK != 0 {
        return;
    }
    b.plain();
    if roll(p, 9) % 5 < 3 {
        storm_lantern(b, at);
    } else {
        lantern_body(b, at - Vec3::Y * 0.42);
        b.rod(Mat::Rope, at, at - Vec3::Y * 0.16, 0.006, 4);
    }
    b.plain();
}

/// A pole and an oar or two laid along at `at`.
fn poles(b: &mut Builder, at: Vec3, long: f32) {
    for i in 0..3 {
        let z = at.z + i as f32 * 0.09;
        let skew = b.rng.s() * 0.05;
        b.tinted(GREY * b.rng.range(0.7, 1.0));
        let (a, c) = (
            Vec3::new(at.x - long * 0.5, at.y, z - skew),
            Vec3::new(at.x + long * 0.5 - i as f32 * 0.3, at.y + 0.03, z + skew),
        );
        b.rod(Mat::Boards, a, c, 0.024, 6);
        if i > 0 {
            b.beam(
                Mat::Boards,
                a - Vec3::X * 0.3,
                a + Vec3::X * 0.25,
                0.025,
                0.13,
            );
        }
    }
    b.plain();
}

/// A cask standing at `at`, or lying along x.
fn cask(b: &mut Builder, at: Vec3, r: f32, h: f32, lying: bool) {
    let turn = Quat::from_rotation_y(b.rng.range(0.0, TAU));
    if lying {
        let over = Quat::from_rotation_z(-FRAC_PI_2);
        b.at(at + Vec3::new(-h * 0.5, r, 0.0), over * turn, |b| {
            fit::cask(b, r, h, true)
        });
    } else {
        b.at(at, turn, |b| fit::cask(b, r, h, false));
    }
}

/// A box of boards standing at `at`.
fn chest(b: &mut Builder, at: Vec3, size: Vec3, turn: f32) {
    b.at(at, Quat::from_rotation_y(turn), |b| {
        let rows = (size.y / 0.15).round().max(2.0) as usize;
        b.tinted(Vec3::splat(0.3));
        b.cube(
            Mat::Boards,
            size - Vec3::new(0.05, 0.03, 0.05),
            Vec3::Y * size.y * 0.5,
        );
        for r in 0..rows {
            for s in [-1.0f32, 1.0] {
                let y = (r as f32 + 0.5) * size.y / rows as f32;
                let h = size.y / rows as f32 - 0.014;
                b.tinted(GREY * b.rng.range(0.62, 1.1));
                b.cube(
                    Mat::Boards,
                    Vec3::new(size.x, h, 0.022),
                    Vec3::new(0.0, y, s * size.z * 0.5),
                );
                b.tinted(GREY * b.rng.range(0.62, 1.1));
                b.cube(
                    Mat::Boards,
                    Vec3::new(0.022, h, size.z),
                    Vec3::new(s * size.x * 0.5, y, 0.0),
                );
            }
        }
        let n = (size.z / 0.16).round().max(2.0) as usize;
        for i in 0..n {
            let z = ((i as f32 + 0.5) / n as f32 - 0.5) * size.z;
            b.tinted(GREY * b.rng.range(0.62, 1.1));
            b.cube(
                Mat::Boards,
                Vec3::new(size.x, 0.025, size.z / n as f32 - 0.01),
                Vec3::new(0.0, size.y, z),
            );
        }
        for x in [-0.42f32, 0.42] {
            for s in [-1.0f32, 1.0] {
                b.tinted(GREY * 0.7);
                b.cube(
                    Mat::Boards,
                    Vec3::new(0.06, size.y, 0.02),
                    Vec3::new(x * size.x, size.y * 0.5, s * (size.z * 0.5 + 0.018)),
                );
            }
        }
    });
    b.plain();
}

/// The silver of a catch.
const FISH: (Mat, Vec3) = (Mat::Ceramic, Vec3::new(0.42, 0.47, 0.5));

// -------------------------------------------------------------------------- fishing boat

/// A fishing boat: a wheelhouse aft, a mast with a tanned sail furled on its boom, a net
/// drying over that, baskets and casks along the rail.
pub fn fishing_boat(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (half, wide) = (s.x.max(5.0) * 0.5, s.z.max(1.6) * 0.5);
    let l = Lines {
        half,
        wide,
        deep: 0.6,
        free: 0.78,
        bow: 0.62,
        stern: 0.26,
        fore: 2.5,
        aft: 4.2,
        nose: 0.0,
        transom: 0.62,
        round: 0.62,
        rake: [0.75, 0.25],
    };
    let (coat, floor) = (coat(p), 0.42);
    hull::planking(b, &l, coat, 6);
    hull::lining(b, &l, floor, coat.wood.max(GREY * 0.5), false);
    hull::rail(b, &l, coat, 0.055);
    let wood = GREY * 0.62;
    hull::deck(b, &l, floor, [-half * 0.98, half * 0.86], wood, 0.15);
    body(b, &l, floor);
    fenders(b, &l, 2);
    tied(p, b, &l);

    let mut look = look(p, coat);
    look.shutters = roll(p, 5).is_multiple_of(3);
    // The wheelhouse.
    let c = Cabin {
        x: [-half * 0.76, -half * 0.76 + (half * 0.42).clamp(1.3, 2.2)],
        y: floor,
        wide: (wide * 1.12)
            .min(l.room(-half * 0.6, floor) * 2.0 - 0.75)
            .max(1.0),
        high: 1.82,
        crown: 0.13,
        eaves: 0.16,
        cloth: !roll(p, 6).is_multiple_of(4),
    };
    let pane = |x: f32, wide: f32| Hole {
        x,
        wide,
        low: 0.98,
        high: 1.5,
        door: false,
    };
    let step = c.long() / 2.0;
    let side = [
        pane(-step * 0.5, step - 0.28),
        pane(step * 0.5, step - 0.28),
    ];
    let ahead = [
        pane(-c.wide * 0.24, c.wide * 0.34),
        pane(c.wide * 0.24, c.wide * 0.34),
    ];
    let door = [Hole {
        x: 0.0,
        wide: 0.62,
        low: 0.03,
        high: 1.7,
        door: true,
    }];
    fit::cabin(b, &c, &look, [&side, &side], [&door, &ahead]);
    let pipe = Vec3::new(c.x[0] + 0.35, c.top(0.3), -c.wide * 0.25);
    fit::stovepipe(b, pipe, 0.62);
    poles(
        b,
        Vec3::new(c.mid() + 0.2, c.top(0.3) + 0.04, c.wide * 0.18),
        c.long() + 0.9,
    );
    light(
        p,
        b,
        Vec3::new(c.x[1] + c.eaves + 0.03, c.top(0.0) - 0.02, 0.0),
    );

    // The mast before it, and the boom with its sail out over the deck and the roof.
    let foot = Vec3::new(half * 0.24, floor, 0.0);
    let sail = SAILS[roll(p, 7) % SAILS.len()];
    if p.flags & MAST_DOWN == 0 {
        let up = tall(p) - floor;
        let to = |t: f32, side: f32| {
            let q = l.skin(t, 1.0);
            Vec3::new(q.x, q.y, q.z * side)
        };
        let stays = [
            to(0.12, 1.0),
            to(0.12, -1.0),
            to(0.36, 1.0),
            to(0.36, -1.0),
            to(1.0, 0.0) + Vec3::Y * 0.12,
        ];
        fit::mast(b, foot, up, &stays, wood * 1.2);
        let heel = foot + Vec3::new(-0.12, 2.0 + floor * 0.3, 0.0);
        let end = Vec3::new(c.x[0] - 0.2, c.top(0.0) + 0.75, 0.0);
        b.tinted(wood * 1.3);
        b.rod(Mat::Boards, heel, end, 0.05, 8);
        // (The topping lift that holds its end up.)
        b.tinted(Vec3::new(0.32, 0.27, 0.22));
        let head = foot + Vec3::Y * (up - 0.35);
        b.rod(Mat::Rope, head, end, 0.01, 4);
        fit::furled(b, heel.lerp(end, 0.03), heel.lerp(end, 0.9), 0.17, sail);
        // Every other one dries a net on the forestay's side of the mast.
        if roll(p, 8).is_multiple_of(2) {
            let from = foot + Vec3::new(0.12, 2.75, 0.0);
            let at = Vec3::new(half * 0.86, l.sheer(0.86) + 1.25, 0.0);
            b.tinted(Vec3::new(0.32, 0.27, 0.22));
            b.rod(Mat::Rope, from, at, 0.012, 4);
            b.tinted(wood);
            b.post(
                Mat::Boards,
                0.035,
                0.03,
                at.y - floor + 0.1,
                Vec3::new(at.x, floor, 0.0),
                6,
            );
            fit::net_over(b, from.lerp(at, 0.06), from.lerp(at, 0.95), 1.15);
        } else {
            pennant(b, foot + Vec3::Y * (up - 0.02), coat.paint);
        }
    } else {
        // Down along the boat, on a crutch before the wheelhouse.
        let rest = c.top(0.0) + 0.16;
        let (a, z) = (Vec3::new(half * 0.74, l.sheer(0.74) + 0.5, 0.0), 0.0);
        let back = Vec3::new(c.x[0] - 0.7, rest + 0.12, z);
        b.tinted(wood * 1.3);
        b.rod(Mat::Boards, a, back, 0.065, 9);
        fit::furled(b, a.lerp(back, 0.12), a.lerp(back, 0.86), 0.15, sail);
        for x in [-0.14f32, 0.14] {
            b.tinted(wood);
            b.beam(
                Mat::Boards,
                Vec3::new(a.x - 0.2, floor, x * 2.2),
                Vec3::new(a.x - 0.2, a.y + 0.12, -x * 0.7),
                0.05,
                0.07,
            );
        }
    }

    // What lies about on the deck: between the wheelhouse and the bow, along the sides.
    let edge = |x: f32, r: f32| (l.room(x, floor) - r - 0.04).max(0.0);
    let free = [c.x[1] + 0.35, half * 0.72];
    fit::net_heap(
        b,
        Vec3::new(free[0] + 0.55, floor, edge(free[0] + 0.55, 0.42) * 0.62),
        b_range(b, 0.36, 0.5),
    );
    let mut x = free[0] + 0.1;
    let mut n = 0;
    while x < free[1] {
        let r = b.rng.range(0.19, 0.27);
        let z = -edge(x, r);
        match (roll(p, 11) + n) % 5 {
            0 | 3 => fit::basket(b, Vec3::new(x, floor, z), r, r * 1.25, Some(FISH)),
            1 => cask(b, Vec3::new(x, floor, z), r, r * 2.7, false),
            2 => bucket(b, Vec3::new(x, floor, z), 0.16, 0.28),
            _ => fit::basket(b, Vec3::new(x, floor, z), r, r * 1.25, None),
        }
        x += r + b.rng.range(0.3, 0.62);
        n += 1;
    }
    fit::coil(
        b,
        Vec3::new(half * 0.7, floor + 0.01, edge(half * 0.7, 0.2) * 0.5),
        0.17,
    );
    let x = free[1] - 0.75;
    let at = Vec3::new(x, floor, edge(x + 0.31, 0.24));
    chest(b, at, Vec3::new(0.62, 0.34, 0.42), 0.12);
    // The rudder and its tiller behind the stern.
    rudder(b, &l, coat, c.x[0]);
}

fn b_range(b: &Builder, lo: f32, hi: f32) -> f32 {
    b.rng.range(lo, hi)
}

fn rudder(b: &mut Builder, l: &Lines, coat: Coat, inner: f32) {
    let top = l.skin(-1.0, 1.0);
    b.tinted(coat.wood * 0.85);
    b.cube(
        Mat::Boards,
        Vec3::new(0.34, top.y + 0.6, 0.06),
        Vec3::new(top.x - 0.24, (top.y + 0.18 - 0.42) * 0.5, 0.0),
    );
    let head = Vec3::new(top.x - 0.2, top.y + 0.2, 0.0);
    b.tinted(GREY * 0.8);
    let hand = Vec3::new((top.x + 0.9).min(inner - 0.2), top.y + 0.36, 0.1);
    b.beam(Mat::Boards, head, hand, 0.06, 0.05);
    b.plain();
}

/// A strip of cloth that stirs at a masthead.
fn pennant(b: &mut Builder, at: Vec3, dye: Vec3) {
    let k = b.rng.range(0.0, TAU);
    let fly = |u: f32, v: f32| {
        at + Vec3::new(
            -0.05 - 0.75 * u,
            -0.02 - 0.17 * v * (1.0 - 0.7 * u) - 0.09 * u - 0.05 * u * u,
            0.07 * (u * 7.0 + k).sin() * u,
        )
    };
    let shade = |u: f32, _: f32| Vec3::splat(1.0 - 0.25 * (0.5 + 0.5 * (u * 7.0 + k).sin()));
    b.tinted(dye * 0.3);
    b.add(
        Mat::Canvas,
        &cloth(8, 2, &fly, &shade),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    b.plain();
}

// --------------------------------------------------------------------------------- barge

/// A cargo barge: broad and low, a hold full of something, a low cabin aft, a long sweep to
/// steer her with.
pub fn barge(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (half, wide) = (s.x.max(7.0) * 0.5, s.z.max(2.4) * 0.5);
    let l = Lines {
        half,
        wide,
        deep: 0.5,
        free: 0.66,
        bow: 0.34,
        stern: 0.2,
        fore: 4.5,
        aft: 7.0,
        nose: 0.45,
        transom: 0.74,
        round: 0.26,
        rake: [0.8, 0.5],
    };
    let (coat, floor) = (coat(p), 0.44);
    hull::planking(b, &l, coat, 5);
    hull::lining(b, &l, floor, GREY * 0.5, false);
    hull::rail(b, &l, coat, 0.07);
    let wood = GREY * 0.55;
    hull::deck(b, &l, floor, [-half * 0.98, half * 0.97], wood, 0.19);
    body(b, &l, floor);
    fenders(b, &l, 3);
    tied(p, b, &l);

    let mut look = look(p, coat);
    look.shutters = true;
    let c = Cabin {
        x: [-half * 0.82, -half * 0.82 + (half * 0.46).clamp(1.7, 2.8)],
        y: floor,
        wide: wide * 1.36,
        high: 1.42,
        crown: 0.2,
        eaves: 0.14,
        cloth: roll(p, 6).is_multiple_of(3),
    };
    let pane = |x: f32| Hole {
        x,
        wide: 0.42,
        low: 0.62,
        high: 1.1,
        door: false,
    };
    let sides = [pane(-c.long() * 0.26), pane(c.long() * 0.26)];
    let ahead = [Hole {
        x: 0.35,
        wide: 0.6,
        low: 0.02,
        high: 1.34,
        door: true,
    }];
    fit::cabin(b, &c, &look, [&sides, &sides], [&[], &ahead]);
    fit::stovepipe(
        b,
        Vec3::new(c.x[0] + 0.5, c.top(c.wide * 0.26), c.wide * 0.26),
        0.7,
    );
    if roll(p, 10).is_multiple_of(2) {
        fit::pots(b, Vec3::new(c.mid(), c.top(0.35), -0.38), 3);
    } else {
        cask(
            b,
            Vec3::new(c.mid() + 0.2, c.top(0.3), -0.3),
            0.2,
            0.5,
            true,
        );
    }
    poles(
        b,
        Vec3::new(c.mid() - 0.1, c.top(0.25) + 0.03, 0.1),
        c.long() + 1.6,
    );

    // The hold: a coaming round it and the cargo in it.
    let hold = [c.x[1] + 0.55, half * 0.74];
    let (mid, long) = ((hold[0] + hold[1]) * 0.5, hold[1] - hold[0]);
    let across = wide * 1.4;
    b.tinted(wood * 1.1);
    for side in [-1.0f32, 1.0] {
        b.bevel(
            Mat::Boards,
            Vec3::new(long, 0.3, 0.07),
            Vec3::new(mid, floor + 0.15, side * across * 0.5),
            Quat::IDENTITY,
        );
        b.bevel(
            Mat::Boards,
            Vec3::new(0.07, 0.3, across + 0.07),
            Vec3::new(mid + side * long * 0.5, floor + 0.15, 0.0),
            Quat::IDENTITY,
        );
    }
    let at = Vec3::new(mid, floor, 0.0);
    let load = Vec3::new(long - 0.2, 0.0, across - 0.2);
    cargo(b, roll(p, 12), at, load);
    b.solid(
        Mat::Boards,
        Vec3::new(long, 0.85, across),
        at + Vec3::Y * 0.42,
        Quat::IDENTITY,
    );

    // A stump mast to lift cargo with, or her lamp on a staff.
    let bow = Vec3::new(hold[1] + 0.32, floor, 0.0);
    if p.flags & MAST_DOWN == 0 && roll(p, 13) % 5 < 3 {
        let up = tall(p) - floor;
        let to = |t: f32, side: f32| {
            let q = l.skin(t, 1.0);
            Vec3::new(q.x, q.y, q.z * side)
        };
        let stays = [to(0.94, 1.0), to(0.94, -1.0), to(0.62, 1.0), to(0.62, -1.0)];
        fit::mast(b, bow, up, &stays, wood * 1.4);
        let heel = bow + Vec3::new(-0.1, 1.5, 0.0);
        let tip = Vec3::new(mid - long * 0.1, floor + up * 0.82, 0.0);
        b.tinted(wood * 1.5);
        b.rod(Mat::Boards, heel, tip, 0.055, 8);
        b.tinted(Vec3::new(0.32, 0.27, 0.22));
        b.rod(Mat::Rope, bow + Vec3::Y * (up - 0.35), tip, 0.012, 4);
        let hook = tip - Vec3::Y * (up * 0.3);
        b.rod(Mat::Rope, tip, hook, 0.012, 4);
        b.add(
            Mat::Iron,
            &torus(0.07, 0.014, 10),
            hook - Vec3::Y * 0.06,
            Quat::from_rotation_x(FRAC_PI_2),
        );
        light(p, b, bow + Vec3::new(0.32, 2.2, 0.0));
        b.tinted(wood);
        b.beam(
            Mat::Boards,
            bow + Vec3::new(0.0, 2.24, 0.0),
            bow + Vec3::new(0.36, 2.24, 0.0),
            0.04,
            0.04,
        );
    } else {
        b.tinted(wood * 1.3);
        b.post(Mat::Boards, 0.045, 0.035, 2.3, bow, 7);
        b.beam(
            Mat::Boards,
            bow + Vec3::Y * 2.2,
            bow + Vec3::new(0.4, 2.26, 0.0),
            0.04,
            0.05,
        );
        light(p, b, bow + Vec3::new(0.35, 2.22, 0.0));
    }
    // Bitts at the bow with her line on them, and the sweep.
    for side in [-1.0f32, 1.0] {
        b.tinted(wood * 0.9);
        b.bevel(
            Mat::Boards,
            Vec3::new(0.13, 0.46, 0.13),
            Vec3::new(half * 0.87, floor + 0.23, side * 0.26),
            Quat::IDENTITY,
        );
    }
    b.tinted(wood * 0.9);
    b.bevel(
        Mat::Boards,
        Vec3::new(0.1, 0.1, 0.86),
        Vec3::new(half * 0.87, floor + 0.34, 0.0),
        Quat::IDENTITY,
    );
    fit::coil(b, Vec3::new(half * 0.87, floor + 0.39, 0.0), 0.15);
    let pivot = l.skin(-1.0, 1.0).with_z(0.0) + Vec3::Y * 0.22;
    let hand = Vec3::new(c.x[0] + 0.5, c.top(0.0) + 0.36, 0.0);
    let far = pivot + (pivot - hand).normalize_or(Vec3::NEG_X) * 2.1;
    b.tinted(GREY * 0.85);
    b.rod(Mat::Boards, hand, far, 0.045, 7);
    b.beam(
        Mat::Boards,
        far.lerp(pivot, 0.36),
        far + (far - pivot) * 0.12,
        0.32,
        0.04,
    );
    b.bevel(
        Mat::Boards,
        Vec3::new(0.12, 0.34, 0.2),
        pivot - Vec3::Y * 0.18,
        Quat::IDENTITY,
    );
    b.plain();
}

/// What a barge carries, `size` = along and across, its middle on the floor at `at`.
fn cargo(b: &mut Builder, what: usize, at: Vec3, size: Vec3) {
    let (long, wide) = (size.x, size.z);
    match what % 6 {
        // Casks, standing in rows, some lying on top.
        0 => {
            let (nx, nz) = ((long / 0.72) as usize, (wide / 0.66) as usize);
            for i in 0..nx {
                for j in 0..nz {
                    let q = Vec3::new(
                        (i as f32 - (nx - 1) as f32 * 0.5) * 0.72 + b.rng.s() * 0.03,
                        0.0,
                        (j as f32 - (nz - 1) as f32 * 0.5) * 0.66 + b.rng.s() * 0.03,
                    );
                    if (i * 3 + j) % 7 == 5 {
                        continue;
                    }
                    cask(b, at + q, 0.29, 0.74, false);
                    if (i * 5 + j * 2) % 8 == 1 {
                        cask(b, at + q + Vec3::Y * 0.74, 0.22, 0.58, true);
                    }
                }
            }
        }
        // Logs in a pyramid, chained down.
        1 => {
            let r = 0.15f32;
            let rows = ((wide - 0.1) / (r * 2.0)) as usize;
            for h in 0..4usize.min(rows) {
                for i in 0..rows - h {
                    let z = (i as f32 - (rows - h - 1) as f32 * 0.5) * r * 2.0;
                    let y = r + h as f32 * r * 1.74;
                    let off = b.rng.s() * 0.18;
                    let half = long * 0.46;
                    b.tinted(Vec3::new(0.9, 0.86, 0.8) * b.rng.range(0.6, 1.0));
                    b.rod(
                        Mat::Bark,
                        at + Vec3::new(off - half, y, z),
                        at + Vec3::new(off + half, y, z),
                        r * b.rng.range(0.86, 1.0),
                        8,
                    );
                    for e in [-1.0f32, 1.0] {
                        b.tinted(Vec3::new(1.5, 1.25, 0.95) * b.rng.range(0.8, 1.1));
                        b.add(
                            Mat::Boards,
                            &cylinder(r * 0.8, r * 0.8, 0.01, 8),
                            at + Vec3::new(off + e * (half + 0.004), y, z),
                            Quat::from_rotation_z(FRAC_PI_2),
                        );
                    }
                }
            }
        }
        // Sacks of grain and rice, heaped, the last few still standing.
        2 => {
            let heap = long * 0.8;
            fit::sacks(
                b,
                at + Vec3::X * (long - heap) * 0.5,
                Vec3::new(heap, b.rng.range(0.8, 1.0), wide),
            );
            for j in 0..3 {
                let q = Vec3::new(
                    -long * 0.5 + 0.3 + b.rng.s() * 0.06,
                    0.0,
                    (j as f32 - 1.0) * wide * 0.3,
                );
                let turn = Quat::from_rotation_y(b.rng.range(0.0, TAU));
                sack(b, at + q, turn, None);
            }
        }
        // Reed and hay for the roofs, high over the coaming.
        3 => fit::hay(b, at + Vec3::Y * 0.2, Vec3::new(long, 1.15, wide)),
        // Chests, and a tarpaulin over the rest.
        4 => {
            let dye = [
                Vec3::new(0.3, 0.33, 0.24),
                Vec3::new(0.42, 0.34, 0.24),
                Vec3::new(0.2, 0.27, 0.34),
            ][b.rng.pick(3)];
            let far = long * 0.62;
            fit::tarpaulin(
                b,
                at + Vec3::new((long - far) * 0.5, 0.02, 0.0),
                Vec3::new(far, b.rng.range(0.85, 1.15), wide + 0.1),
                dye,
            );
            let x = -long * 0.5 + (long - far) * 0.45;
            chest(
                b,
                at + Vec3::new(x, 0.0, -wide * 0.22),
                Vec3::new(0.8, 0.62, 0.62),
                0.1,
            );
            chest(
                b,
                at + Vec3::new(x + 0.05, 0.0, wide * 0.25),
                Vec3::new(0.66, 0.5, 0.6),
                -0.14,
            );
            chest(
                b,
                at + Vec3::new(x, 0.64, -wide * 0.2),
                Vec3::new(0.56, 0.4, 0.46),
                0.32,
            );
        }
        // A bit of everything.
        _ => {
            let n = (long / 0.74) as usize;
            for i in 0..n {
                let x = (i as f32 - (n - 1) as f32 * 0.5) * 0.74;
                for z in [-wide * 0.3, 0.0, wide * 0.3] {
                    let q = at + Vec3::new(x + b.rng.s() * 0.05, 0.0, z + b.rng.s() * 0.05);
                    match b.rng.pick(6) {
                        0 | 1 => {
                            let turn = Quat::from_rotation_y(b.rng.range(0.0, TAU));
                            sack(b, q, turn, None);
                        }
                        2 => cask(b, q, 0.24, 0.66, false),
                        3 => fit::basket(
                            b,
                            q,
                            0.26,
                            0.4,
                            Some((Mat::Apple, Vec3::new(0.8, 0.9, 0.7))),
                        ),
                        4 => {
                            let turn = b.rng.s() * 0.3;
                            chest(b, q, Vec3::new(0.54, 0.46, 0.5), turn);
                        }
                        _ => fit::basket(b, q, 0.24, 0.36, Some(FISH)),
                    }
                }
            }
        }
    }
    b.plain();
}

// ----------------------------------------------------------------------------- houseboat

/// A houseboat: somebody's home on a flat hull, with shutters and flower boxes, a stove, and
/// on its roof a garden, firewood and the washing.
pub fn houseboat(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (half, wide) = (s.x.max(7.0) * 0.5, s.z.max(2.8) * 0.5);
    let l = Lines {
        half,
        wide,
        deep: 0.45,
        free: 0.5,
        bow: 0.3,
        stern: 0.16,
        fore: 5.5,
        aft: 7.0,
        nose: 0.55,
        transom: 0.78,
        round: 0.24,
        rake: [0.7, 0.5],
    };
    let (coat, floor) = (coat(p), 0.4);
    hull::planking(b, &l, coat, 4);
    hull::lining(b, &l, floor, GREY * 0.5, false);
    hull::rail(b, &l, coat, 0.065);
    let wood = GREY * 0.6;
    hull::deck(b, &l, floor, [-half * 0.98, half * 0.97], wood, 0.18);
    body(b, &l, floor);
    fenders(b, &l, 3);
    tied(p, b, &l);

    let mut look = look(p, coat);
    look.shutters = !roll(p, 5).is_multiple_of(4);
    look.flowers = true;
    let c = Cabin {
        x: [-half * 0.7, half * 0.52],
        y: floor,
        wide: wide * 2.0 - 0.95,
        high: 2.06,
        crown: 0.36,
        eaves: 0.24,
        cloth: roll(p, 6).is_multiple_of(4),
    };
    // A window about every meter and a half, a door among them on one side.
    let n = (c.long() / 1.45).round().max(2.0) as usize;
    let bay = c.long() / n as f32;
    let at = |i: usize| (i as f32 + 0.5) * bay - c.long() * 0.5;
    let pane = |x: f32| Hole {
        x,
        wide: 0.6,
        low: 0.92,
        high: 1.66,
        door: false,
    };
    let door = |x: f32| Hole {
        x,
        wide: 0.72,
        low: 0.03,
        high: 1.86,
        door: true,
    };
    let way_in = roll(p, 14) % n;
    let left: Vec<Hole> = (0..n)
        .map(|i| {
            if i == way_in {
                door(at(i))
            } else {
                pane(at(i))
            }
        })
        .collect();
    let right: Vec<Hole> = (0..n).map(|i| pane(at(i))).collect();
    let ends = [pane(0.0)];
    let ahead = [door(-c.wide * 0.2), pane(c.wide * 0.24)];
    fit::cabin(b, &c, &look, [&left, &right], [&ends, &ahead]);

    // Its roof: a stove, and what there is no room for below.
    let on = |x: f32, z: f32| Vec3::new(c.x[0] + c.long() * x, c.top(z) + 0.015, z);
    fit::stovepipe(b, on(0.2, c.wide * 0.22), 0.8);
    let kept = roll(p, 15) % 4;
    let deep = 0.5;
    if kept != 1 {
        let z = -c.wide * 0.24;
        let size = Vec3::new(c.long() * 0.34, 0.24, deep);
        fit::planter(b, on(0.7, z.abs() + deep * 0.5).with_z(z), size, wood * 1.1);
    }
    if kept != 2 {
        // The washing, on a line between two poles down the middle.
        let (a, d) = (on(0.36, 0.0), on(0.94, 0.0));
        for q in [a, d] {
            b.tinted(wood * 1.3);
            b.post(Mat::Boards, 0.035, 0.03, 1.55, q, 6);
        }
        let mid = (a + d) * 0.5;
        line_of_washing(b, mid + Vec3::Y * 1.45, (d.x - a.x) * 0.5);
    }
    if kept != 3 {
        // Firewood under the pipe, split and stacked.
        let q = on(0.32, c.wide * 0.3);
        for h in 0..3 {
            for i in 0..6 - h {
                let x = (i as f32 - (5 - h) as f32 * 0.5) * 0.15;
                b.tinted(Vec3::new(1.3, 1.1, 0.9) * b.rng.range(0.6, 1.0));
                b.rod(
                    Mat::Bark,
                    q + Vec3::new(x, 0.09 + h as f32 * 0.125, -0.2),
                    q + Vec3::new(x, 0.09 + h as f32 * 0.125, 0.22),
                    b.rng.range(0.055, 0.075),
                    6,
                );
            }
        }
    }
    if kept == 1 || kept == 2 {
        poles(b, on(0.55, c.wide * 0.4), c.long() * 0.7);
        let q = on(0.62, c.wide * 0.3);
        fit::basket(b, q, 0.24, 0.3, None);
    }
    // The porch before the door: a roof of cloth on two posts, a bench, pots, a lamp.
    let porch = [c.x[1], half * 0.86];
    let (y, reach) = (c.y + c.high - 0.16, c.wide * 0.46);
    for side in [-1.0f32, 1.0] {
        b.tinted(wood * 1.1);
        b.bevel(
            Mat::Boards,
            Vec3::new(0.08, y - floor, 0.08),
            Vec3::new(porch[1], (y + floor) * 0.5, side * reach),
            Quat::IDENTITY,
        );
    }
    b.tinted(wood * 1.1);
    b.bevel(
        Mat::Boards,
        Vec3::new(0.08, 0.09, reach * 2.0 + 0.2),
        Vec3::new(porch[1], y, 0.0),
        Quat::IDENTITY,
    );
    let k = b.rng.range(0.0, TAU);
    let shade_of = |u: f32, v: f32| {
        let x = porch[0] - 0.1 + (porch[1] + 0.25 - porch[0]) * v;
        let sag = 0.07 * (v * std::f32::consts::PI).sin();
        let z = (u * 2.0 - 1.0) * (reach + 0.1);
        let edge = 0.1 * ((v - 0.86) / 0.14).max(0.0).powi(2);
        Vec3::new(
            x,
            c.y + c.high + 0.03 - 0.14 * v - sag - edge + 0.012 * (z * 9.0 + k).sin() * v,
            z,
        )
    };
    b.plain();
    b.add(
        Mat::Drawn(Art::Awning((roll(p, 16) % 6) as u8)),
        &cloth(12, 6, &shade_of, &|_, _| Vec3::splat(0.92)),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    light(p, b, Vec3::new(porch[1] + 0.02, y - 0.05, -reach + 0.3));
    let seat = Vec3::new((porch[0] + porch[1]) * 0.5, floor, reach - 0.14);
    b.tinted(wood * 1.2);
    b.bevel(
        Mat::Boards,
        Vec3::new((porch[1] - porch[0]) * 0.8, 0.045, 0.32),
        seat + Vec3::Y * 0.44,
        Quat::IDENTITY,
    );
    for x in [-0.32f32, 0.32] {
        b.tinted(wood);
        b.cube(
            Mat::Boards,
            Vec3::new(0.045, 0.43, 0.28),
            seat + Vec3::new(x * (porch[1] - porch[0]), 0.21, 0.0),
        );
    }
    fit::pots(b, Vec3::new(porch[1] - 0.45, floor, -reach + 0.1), 2);
    // Aft: a rain butt, a bucket and her line.
    let back = (c.x[0] - half) * 0.5 - half * 0.02;
    cask(b, Vec3::new(back, floor, wide * 0.42), 0.29, 0.8, false);
    bucket(b, Vec3::new(back - 0.05, floor, -wide * 0.1), 0.16, 0.28);
    fit::coil(b, Vec3::new(back, floor + 0.01, -wide * 0.5), 0.17);
    b.plain();
}

// ----------------------------------------------------------------------------- market boat

/// A market boat: a slim open hull with a striped cloth on hoops over the trader's goods.
pub fn market_boat(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (half, wide) = (s.x.max(4.0) * 0.5, s.z.max(1.2) * 0.5);
    let l = Lines {
        half,
        wide,
        deep: 0.3,
        free: 0.42,
        bow: 0.42,
        stern: 0.36,
        fore: 2.4,
        aft: 2.6,
        nose: 0.0,
        transom: 0.0,
        round: 0.42,
        rake: [0.55, 0.4],
    };
    let (coat, floor) = (coat(p), 0.08);
    hull::planking(b, &l, coat, 4);
    hull::lining(b, &l, floor, coat.wood.max(GREY * 0.55), true);
    hull::rail(b, &l, coat, 0.045);
    let wood = GREY * 0.66;
    hull::deck(b, &l, floor, [-half * 0.85, half * 0.85], wood, 0.14);
    // Decked over at both ends.
    for e in [-1.0f32, 1.0] {
        let y = l.sheer(0.7) - 0.12;
        let ends = [e * half * 0.62, e * half * 0.9];
        let ends = [ends[0].min(ends[1]), ends[0].max(ends[1])];
        hull::deck(b, &l, y, ends, wood * 1.1, 0.14);
    }
    body(b, &l, floor + 0.04);
    tied(p, b, &l);

    // Goods on boards laid across her, under the cloth: two counters back to back.
    let stand = l.free - 0.02;
    let (from, to) = (-half * 0.3, half * 0.52);
    let (mid, long) = ((from + to) * 0.5, to - from);
    let deep = (wide * 2.0 - 0.16).min(1.3);
    for i in 0..(deep / 0.18) as usize {
        let n = (deep / 0.18) as usize;
        let z = (i as f32 - (n - 1) as f32 * 0.5) * 0.18;
        b.tinted(wood * b.rng.range(0.8, 1.2));
        b.cube(
            Mat::Boards,
            Vec3::new(long, 0.03, 0.17),
            Vec3::new(mid, stand, z),
        );
    }
    // (One counter looks out over each side, one ahead of the other: she trades both ways.)
    for (k, turn) in [(0u32, 0.0f32), (1, std::f32::consts::PI)] {
        let half_way = long * 0.5 - 0.06;
        let goods = KitPiece::new("wares", p.style)
            .sized([half_way, 0.4, deep * 0.5])
            .seed(p.seed.wrapping_mul(7).wrapping_add(k * 3));
        let side = if k == 0 { 1.0 } else { -1.0 };
        b.at(
            Vec3::new(mid + side * long * 0.25, stand + 0.015, side * deep * 0.25),
            Quat::from_rotation_y(turn),
            |b| square::wares(&goods, b),
        );
        b.plain();
        // Baskets behind it, where the other one looks away.
        for i in 0..2 {
            let x = mid - side * long * (0.14 + 0.2 * i as f32);
            let what = [
                (Mat::Apple, Vec3::new(0.85, 0.95, 0.7)),
                (Mat::Leaves, Vec3::splat(0.9)),
                (Mat::Linen, Vec3::new(0.5, 0.4, 0.24)),
                FISH,
            ][(roll(p, 20 + k) + i) % 4];
            fit::basket(
                b,
                Vec3::new(x, stand + 0.015, side * deep * 0.27),
                0.17,
                0.2,
                Some(what),
            );
        }
    }
    // The cloth over them on four hoops.
    let (rise, reach) = (1.56f32, wide + 0.12);
    let hoop = |u: f32| {
        // From one gunwale over to the other.
        let a = (1.0 - u) * std::f32::consts::PI;
        let y = l.free - 0.02 + (rise * a.sin().max(0.0).powf(0.72));
        Vec3::new(0.0, y, a.cos() * wide * 0.98)
    };
    let (x0, x1) = (from - 0.1, to + 0.1);
    for i in 0..4 {
        let x = x0 + (x1 - x0) * i as f32 / 3.0;
        let line: Vec<Vec3> = (0..=12)
            .map(|j| hoop(j as f32 / 12.0) + Vec3::X * x)
            .collect();
        b.tinted(GREY * 0.8);
        swept(b, Mat::Sawn(Wood::Boards), &line, 0.032, 0.026);
    }
    let k = b.rng.range(0.0, TAU);
    // It covers the top of the hoops: the sides are rolled up while she trades.
    let over = |u: f32, v: f32| {
        let q = 0.2 + 0.6 * v;
        let p = hoop(q);
        let x = x0 - 0.12 + (x1 - x0 + 0.24) * u;
        let bays = (u * 3.0 * std::f32::consts::PI).sin().abs();
        let slack = 0.035 * bays * (1.0 - (v * 2.0 - 1.0).abs() * 0.6);
        let hem = ((v - 0.5).abs() * 2.0 - 0.88).max(0.0) * 0.6;
        Vec3::new(
            x,
            p.y + 0.03 - slack - hem + 0.008 * (u * 17.0 + v * 9.0 + k).sin(),
            p.z * (1.0 + 0.06 * reach),
        )
    };
    b.plain();
    b.add(
        Mat::Drawn(Art::Awning((roll(p, 16) % 6) as u8)),
        &cloth(12, 12, &over, &|_, _| Vec3::splat(0.95)),
        Vec3::ZERO,
        Quat::IDENTITY,
    );
    light(p, b, Vec3::new(x1 + 0.02, l.free + rise - 0.06, 0.0));
    // The trader's end: a stool to sit on, a basket, the pole.
    fit::basket(b, Vec3::new(-half * 0.5, floor, 0.16), 0.2, 0.28, None);
    b.at(Vec3::new(-half * 0.42, floor, -0.18), Quat::IDENTITY, |b| {
        b.tinted(wood * 1.3);
        b.cube(Mat::Boards, Vec3::new(0.3, 0.035, 0.28), Vec3::Y * 0.34);
        for (x, z) in [(-0.11, -0.1), (0.11, -0.1), (-0.11, 0.1), (0.11, 0.1)] {
            b.rod(
                Mat::Boards,
                Vec3::new(x * 1.2, 0.0, z * 1.2),
                Vec3::new(x, 0.33, z),
                0.018,
                5,
            );
        }
    });
    poles(
        b,
        Vec3::new(-half * 0.1, l.free + 0.08, wide * 0.86),
        half * 1.5,
    );
    b.plain();
}

// --------------------------------------------------------------------------- rowing boat

/// A rowing boat: open from end to end, thwarts to sit on, her oars laid along them, and what
/// whoever rows her has left in her.
pub fn rowing_boat(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (half, wide) = (s.x.max(3.4) * 0.5, s.z.max(1.1) * 0.5);
    let l = Lines {
        half,
        wide,
        deep: 0.2,
        free: 0.42,
        bow: 0.3,
        stern: 0.15,
        fore: 2.2,
        aft: 3.2,
        nose: 0.0,
        transom: 0.5,
        round: 0.5,
        rake: [0.42, 0.14],
    };
    let (coat, floor) = (coat(p), 0.07);
    hull::planking(b, &l, coat, 4);
    hull::lining(b, &l, floor, coat.wood.max(GREY * 0.6), true);
    hull::rail(b, &l, coat, 0.04);
    let wood = GREY * 0.72;
    hull::deck(b, &l, floor, [-half * 0.94, half * 0.8], wood, 0.13);
    body(b, &l, floor + 0.04);
    tied(p, b, &l);

    // The seat in her stern, and two to row from, each on a post.
    let seat = l.free - 0.1;
    for (at, boards) in [(-0.74f32, 3), (-0.12, 1), (0.4, 1)] {
        for i in 0..boards {
            let broad = 0.2;
            let x = at * half + (i as f32 - (boards - 1) as f32 * 0.5) * (broad + 0.012);
            let z = l.room(x - broad * 0.5, seat);
            let z = z.min(l.room(x + broad * 0.5, seat)) + 0.02;
            b.tinted(wood * b.rng.range(0.95, 1.3));
            b.cube(
                Mat::Boards,
                Vec3::new(broad, 0.032, z * 2.0),
                Vec3::new(x, seat, 0.0),
            );
        }
        b.tinted(wood * 0.8);
        b.cube(
            Mat::Boards,
            Vec3::new(0.07, seat - floor, 0.07),
            Vec3::new(at * half, (seat + floor) * 0.5, 0.0),
        );
    }
    // Where the oars turn: a block on the rail with two pins in it.
    for side in [-1.0f32, 1.0] {
        let at = l.skin(0.12, 1.0) + Vec3::Y * 0.05;
        let at = Vec3::new(at.x, at.y, at.z * side);
        b.tinted(wood * 0.75);
        b.cube(Mat::Boards, Vec3::new(0.26, 0.05, 0.06), at);
        for x in [-0.05f32, 0.05] {
            let foot = at + Vec3::X * x;
            b.rod(Mat::Boards, foot, foot + Vec3::Y * 0.12, 0.011, 6);
        }
    }
    // The oars, their blades aft.
    for side in [-1.0f32, 1.0] {
        let skew = 0.05 * b.rng.s();
        let y = seat + 0.045;
        let hand = Vec3::new(half * 0.62, y + 0.012, side * 0.13 + skew);
        let neck = Vec3::new(-half * 0.52, y, side * 0.2 - skew);
        let tip = neck + (neck - hand).normalize() * 0.52;
        b.tinted(GREY * b.rng.range(0.95, 1.2));
        b.rod(Mat::Boards, hand, neck, 0.021, 7);
        b.beam(Mat::Boards, neck + (hand - neck) * 0.02, tip, 0.12, 0.018);
        b.tinted(coat.paint * 0.8);
        b.beam(
            Mat::Boards,
            tip + (neck - tip) * 0.22,
            tip + (tip - neck) * 0.01,
            0.124,
            0.022,
        );
    }
    b.plain();

    // What she carries.
    let aft = -half * 0.42;
    match roll(p, 30) % 5 {
        0 => fit::net_heap(b, Vec3::new(aft, floor, 0.0), wide * 0.5),
        1 => {
            fit::basket(b, Vec3::new(aft, floor, -0.2), 0.19, 0.24, Some(FISH));
            fit::basket(b, Vec3::new(aft + 0.12, floor, 0.24), 0.17, 0.26, None);
        }
        2 => cask(b, Vec3::new(aft, floor, 0.0), 0.17, 0.44, false),
        3 => chest(
            b,
            Vec3::new(aft, floor, 0.0),
            Vec3::new(0.36, 0.26, 0.5),
            0.15,
        ),
        _ => {}
    }
    fit::coil(b, Vec3::new(half * 0.62, floor, 0.0), 0.17);
    let bail = Vec3::new(half * 0.16, floor, wide * 0.42);
    bucket(b, bail, 0.1, 0.17);
    b.plain();
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEYS: [&str; 5] = [
        "fishing_boat",
        "barge",
        "houseboat",
        "market_boat",
        "rowing_boat",
    ];

    fn built(key: &str, seed: u32, flags: u32) -> Builder {
        let p = KitPiece::new(key, Style::Lacquer).seed(seed).flags(flags);
        let mut b = Builder::new(seed);
        super::super::build(&p, &mut b);
        b
    }

    /// A boat is light enough to have dozens of in a harbour.
    #[test]
    fn a_boat_is_light() {
        for key in KEYS {
            for seed in 0..12 {
                let n = built(key, seed, TIED_LEFT).triangles();
                assert!((2_000..16_000).contains(&n), "{key} {seed}: {n} triangles");
            }
        }
    }

    /// It keeps to the size it was given: nothing of it sticks out farther than an oar would,
    /// nor stands higher than [`tall`] says.
    #[test]
    fn a_boat_keeps_to_its_size() {
        for key in KEYS {
            for seed in 0..12 {
                for flags in [0, MAST_DOWN] {
                    let p = KitPiece::new(key, Style::Timber).seed(seed).flags(flags);
                    let (s, up) = (p.size(), tall(&p));
                    let b = built(key, seed, flags);
                    let mut hi = Vec3::ZERO;
                    for (mat, _, m) in &b.meshes {
                        for v in &m.vertices {
                            let q = Vec3::from(v.position);
                            assert!(q.is_finite(), "{key} {seed}: {mat:?}");
                            hi = hi.max(q.abs().with_y(q.y));
                        }
                    }
                    assert!(hi.y <= up + 0.15, "{key} {seed}: {} over {up}", hi.y);
                    assert!(hi.z <= s.z * 0.5 + 0.3, "{key} {seed}: {} wide", hi.z);
                    assert!(hi.x <= s.x * 0.5 + 2.4, "{key} {seed}: {} long", hi.x);
                }
            }
        }
    }

    /// One can stand on its deck, and the roof of its cabin.
    #[test]
    fn a_boat_has_a_deck_to_stand_on() {
        for key in KEYS {
            let b = built(key, 3, 0);
            let deck = b
                .solids
                .iter()
                .find(|s| s.center.x.abs() < 1.0 && s.half.x > 1.0 && s.center.y < 0.5)
                .unwrap_or_else(|| panic!("{key} has no deck"));
            let top = deck.center.y + deck.half.y;
            assert!((0.05..0.6).contains(&top), "{key}: deck at {top}");
        }
    }
}
