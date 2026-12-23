//! Waymarks for games' roads and villages: a fingerpost on its footing of stones with pointed,
//! lettered boards, and a village notice board of planks under a shingled pent roof, sheets
//! pinned on it.
//!
//! Pieces go into an [`outbuilding::Kit`](crate::outbuilding::Kit) like the yard pieces, each in
//! its own frame; the game keeps its colliders. Their wood is meant for the grey weathered
//! timber stain ([`WEATHERED`] in a `CottageLook`), the fingers for white limewash.

use std::f32::consts::TAU;

use engine::core::math::Rng;
use engine::prelude::*;

use crate::outbuilding::Kit;
use crate::village::{Mb, Part};

/// The village timber stain that has gone grey in the weather, for a `CottageLook`.
pub const WEATHERED: usize = 2;
/// Weathered oak for posts (over the grey stain).
const POST: Vec3 = Vec3::new(0.66, 0.6, 0.52);
/// Limewashed, weathered board for the fingers (dark letters read on it from the road).
const FINGER: Vec3 = Vec3::new(0.78, 0.74, 0.65);
/// Lamp-black lettering and ink.
const INK: Vec3 = Vec3::new(0.07, 0.06, 0.05);
/// Forged iron.
const IRON: Vec3 = Vec3::new(0.2, 0.19, 0.18);
/// Grey, weathered shingles (over the grey stain).
const SHINGLE: Vec3 = Vec3::new(0.6, 0.58, 0.55);
/// Field stone.
const FIELD_STONE: Vec3 = Vec3::new(0.56, 0.54, 0.5);
/// Notice paper: parchment, a whiter sheet, one gone yellow.
const PAPERS: [Vec3; 3] = [
    Vec3::new(0.86, 0.8, 0.66),
    Vec3::new(0.9, 0.88, 0.82),
    Vec3::new(0.8, 0.7, 0.5),
];

/// One pointing board of a [`signpost`]: its middle `y` up the post, pointing along `heading`
/// (radians about +Y, 0 along +X, as a yaw turns +X), `len` from the post to its point.
#[derive(Clone, Copy, Debug)]
pub struct Arm {
    pub y: f32,
    pub heading: f32,
    pub len: f32,
}

/// The horizontal direction of a heading (a yaw's turn of +X).
fn toward(heading: f32) -> Vec3 {
    Vec3::new(heading.cos(), 0.0, -heading.sin())
}

/// A flat slab of thickness `t` from a convex outline (in the plane of `u` and `v` round
/// `origin`), its faces toward ±`n`; grain along `u`.
#[allow(clippy::too_many_arguments)]
fn slab(m: &mut Mb, origin: Vec3, u: Vec3, v: Vec3, n: Vec3, outline: &[Vec2], t: f32, col: Vec3) {
    let at = |p: Vec2, s: f32| origin + u * p.x + v * p.y + n * (s * t * 0.5);
    let front: Vec<Vec3> = outline.iter().map(|p| at(*p, 1.0)).collect();
    let back: Vec<Vec3> = outline.iter().rev().map(|p| at(*p, -1.0)).collect();
    m.face(&front, n, u, v, col);
    m.face(&back, -n, u, v, col * 0.92);
    for i in 0..outline.len() {
        let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
        let e = (b - a).normalize_or(Vec2::X);
        let out = u * e.y - v * e.x;
        m.face(
            &[at(a, -1.0), at(b, -1.0), at(b, 1.0), at(a, 1.0)],
            out,
            u,
            v,
            col * 0.85,
        );
    }
}

/// A painted stroke on a surface: a strip from `a` to `b` (in the surface's `u`, `v` plane
/// round `origin`, lifted along `n`), `w` wide.
#[allow(clippy::too_many_arguments)]
fn stroke(
    m: &mut Mb,
    origin: Vec3,
    u: Vec3,
    v: Vec3,
    n: Vec3,
    a: Vec2,
    b: Vec2,
    w: f32,
    col: Vec3,
) {
    let d = (b - a).normalize_or(Vec2::X);
    let side = Vec2::new(-d.y, d.x) * (w * 0.5);
    let a = a - d * (w * 0.3);
    let b = b + d * (w * 0.3);
    let p = |q: Vec2| origin + u * q.x + v * q.y;
    m.face(
        &[p(a - side), p(b - side), p(b + side), p(a + side)],
        n,
        u,
        v,
        col,
    );
}

/// A line of carved or written words between `u0` and `u1` along a surface at height `v`,
/// letters `size` high: each letter a few strokes of the ones a letter is made of, words
/// split by spaces. Returns nothing when the line has no room.
#[allow(clippy::too_many_arguments)]
fn words(
    m: &mut Mb,
    rng: &mut Rng,
    origin: Vec3,
    u: Vec3,
    v: Vec3,
    n: Vec3,
    (u0, u1): (f32, f32),
    vmid: f32,
    size: f32,
    col: Vec3,
) {
    let cell = size * 0.78;
    let w = size * 0.14;
    let mut x = u0;
    let mut left_in_word = rng.range_i32(3, 8);
    while x + cell * 0.6 < u1 {
        if left_in_word == 0 {
            left_in_word = rng.range_i32(2, 8);
            x += cell * 0.7;
            continue;
        }
        left_in_word -= 1;
        let (l, r) = (x, x + cell * 0.62);
        let (bot, top) = (vmid - size * 0.5, vmid + size * 0.5);
        let mid = vmid + rng.range(-0.08, 0.08) * size;
        let pt = |a: f32, b: f32| Vec2::new(a, b);
        // The strokes letters are built of, a few of them per letter.
        let parts = [
            (pt(l, bot), pt(l, top)),
            (pt(r, bot), pt(r, top)),
            (pt((l + r) * 0.5, bot), pt((l + r) * 0.5, top)),
            (pt(l, top), pt(r, top)),
            (pt(l, mid), pt(r, mid)),
            (pt(l, bot), pt(r, bot)),
            (pt(l, top), pt(r, bot)),
            (pt(l, bot), pt((l + r) * 0.5, top)),
            (pt((l + r) * 0.5, top), pt(r, bot)),
        ];
        // Mostly a stem, then one to three more.
        let mut picks = vec![if rng.chance(0.7) { 0 } else { 2 }];
        for _ in 0..rng.range_i32(1, 4) {
            picks.push(rng.range_i32(1, parts.len() as i32) as usize);
        }
        picks.sort_unstable();
        picks.dedup();
        for i in picks {
            let (a, b) = parts[i];
            stroke(m, origin, u, v, n, a, b, w, col);
        }
        x += cell;
    }
}

/// A fingerpost standing on y = 0: a heap of field stones round its foot, a chamfered oak
/// post `h` high under a little pyramid cap, and a pointed board for each of `arms`, its
/// tail bolted to the post, black letters on both faces.
pub fn signpost(k: &mut Kit, h: f32, arms: &[Arm], seed: u64) {
    let mut rng = Rng::new(seed ^ 0x5197_0000);
    post(k, h, &mut rng, seed);
    fingers(k, arms, &mut rng, seed);
}

/// A sign by a plot of land on y = 0, the board facing +Z: a fingerpost's footing, post and
/// cap, `h` high, and a limewashed board `w` wide of two planks nailed across its front from
/// 1.1 m to 1.6 m, a border and two lines of lettering on it.
pub fn plot_sign(k: &mut Kit, h: f32, w: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x5197_0000);
    post(k, h, &mut rng, seed);
    let t = 0.03;
    let origin = Vec3::new(0.0, 1.35, 0.07 + t * 0.5 + 0.003);
    let hw = w * 0.5;
    for (j, (lo, hi)) in [(-0.25f32, -0.003f32), (0.003, 0.25)]
        .into_iter()
        .enumerate()
    {
        let outline = [
            Vec2::new(-hw, lo),
            Vec2::new(hw, lo),
            Vec2::new(hw, hi),
            Vec2::new(-hw, hi),
        ];
        slab(
            k.get(Part::Plaster),
            origin + Vec3::Y * rng.range(-0.004, 0.004) + Vec3::X * (j as f32 * 0.006),
            Vec3::X,
            Vec3::Y,
            Vec3::Z,
            &outline,
            t,
            FINGER * rng.range(0.86, 1.0),
        );
    }
    let face = origin + Vec3::Z * (t * 0.5 + 0.0015);
    let m = k.get(Part::Plaster);
    let inset = 0.03;
    let ring = [
        Vec2::new(-hw + inset, -0.25 + inset),
        Vec2::new(hw - inset, -0.25 + inset),
        Vec2::new(hw - inset, 0.25 - inset),
        Vec2::new(-hw + inset, 0.25 - inset),
    ];
    for j in 0..4 {
        stroke(
            m,
            face,
            Vec3::X,
            Vec3::Y,
            Vec3::Z,
            ring[j],
            ring[(j + 1) % 4],
            0.009,
            INK * 1.6,
        );
    }
    let mut r = Rng::new(seed ^ 0x51c1);
    words(
        m,
        &mut r,
        face,
        Vec3::X,
        Vec3::Y,
        Vec3::Z,
        (-hw + 0.09, hw - 0.08),
        0.09,
        0.11,
        INK,
    );
    words(
        m,
        &mut r,
        face,
        Vec3::X,
        Vec3::Y,
        Vec3::Z,
        (-hw + 0.16, hw - 0.18),
        -0.09,
        0.07,
        INK,
    );
    // Nails at the planks' ends, into the post behind.
    for (x, y) in [
        (-0.03f32, 0.12f32),
        (0.03, 0.12),
        (-0.03, -0.12),
        (0.03, -0.12),
    ] {
        k.get(Part::Iron).cbox(
            origin + Vec3::new(x, y, t * 0.5 + 0.003),
            [Vec3::X, Vec3::Y, Vec3::Z],
            Vec3::new(0.008, 0.008, 0.004),
            0.002,
            IRON,
            0,
        );
    }
}

/// A waymark's footing of field stones, its post `h` high and the post's cap.
fn post(k: &mut Kit, h: f32, rng: &mut Rng, seed: u64) {
    // The footing: field stones heaped round the post.
    for i in 0..7 {
        let a = i as f32 / 7.0 * TAU + rng.range(-0.25, 0.25);
        let r = rng.range(0.17, 0.24);
        let s = Vec3::new(
            rng.range(0.07, 0.11),
            rng.range(0.05, 0.09),
            rng.range(0.07, 0.1),
        );
        let c = Vec3::new(a.cos() * r, s.y * 0.7, a.sin() * r);
        let yaw = rng.range(0.0, TAU);
        let x = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
        k.get(Part::Stone).cbox_rough(
            c,
            [x, Vec3::Y, x.cross(Vec3::Y)],
            s,
            0.02,
            FIELD_STONE * rng.range(0.75, 1.1),
            0,
            0.02,
            seed ^ (i as u64 + 1),
        );
    }
    // The post, sunk in the heap.
    let tm = k.get(Part::Timber);
    tm.cbox_rough(
        Vec3::new(0.0, h * 0.5 - 0.15, 0.0),
        [Vec3::Y, Vec3::X, Vec3::Z],
        Vec3::new(h * 0.5 + 0.15, 0.07, 0.07),
        0.018,
        POST * rng.range(0.9, 1.05),
        0,
        0.003,
        seed,
    );
    // Its cap: a board and a little pyramid over it to shed the rain.
    tm.cbox(
        Vec3::new(0.0, h + 0.012, 0.0),
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(0.105, 0.012, 0.105),
        0.004,
        POST * 0.85,
        0,
    );
    let apex = Vec3::new(0.0, h + 0.13, 0.0);
    let corners = [
        Vec3::new(-0.1, h + 0.024, -0.1),
        Vec3::new(0.1, h + 0.024, -0.1),
        Vec3::new(0.1, h + 0.024, 0.1),
        Vec3::new(-0.1, h + 0.024, 0.1),
    ];
    for i in 0..4 {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        let out = ((a + b) * 0.5 - Vec3::new(0.0, h, 0.0)) * Vec3::new(1.0, 0.0, 1.0);
        tm.face(
            &[a, b, apex],
            out + Vec3::Y * 0.1,
            Vec3::Y,
            Vec3::X,
            POST * 0.8,
        );
    }
}

/// A fingerpost's pointing boards.
fn fingers(k: &mut Kit, arms: &[Arm], rng: &mut Rng, seed: u64) {
    for (i, arm) in arms.iter().enumerate() {
        let d = toward(arm.heading);
        let side = d.cross(Vec3::Y).normalize_or(Vec3::Z);
        let t = 0.032;
        // Beside the post, its tail just past it.
        let origin = Vec3::new(0.0, arm.y, 0.0) + side * (0.07 + t * 0.5 + 0.004);
        let half = 0.1;
        let tip = 0.13;
        let tail = -0.12;
        let outline = [
            Vec2::new(tail, -half),
            Vec2::new(arm.len - tip, -half),
            Vec2::new(arm.len, 0.0),
            Vec2::new(arm.len - tip, half),
            Vec2::new(tail, half),
        ];
        let col = FINGER * rng.range(0.88, 1.04);
        slab(
            k.get(Part::Plaster),
            origin,
            d,
            Vec3::Y,
            side,
            &outline,
            t,
            col,
        );
        // A raised border line round the face and the letters, both faces.
        for s in [1.0f32, -1.0] {
            let n = side * s;
            let face = origin + n * (t * 0.5 + 0.0015);
            let m = k.get(Part::Plaster);
            let border = |a: Vec2, b: Vec2, m: &mut Mb| {
                stroke(m, face, d, Vec3::Y, n, a, b, 0.008, INK * 1.6);
            };
            let inset = 0.022;
            let ring = [
                Vec2::new(tail + inset + 0.05, -half + inset),
                Vec2::new(arm.len - tip - 0.01, -half + inset),
                Vec2::new(arm.len - inset * 1.6, 0.0),
                Vec2::new(arm.len - tip - 0.01, half - inset),
                Vec2::new(tail + inset + 0.05, half - inset),
            ];
            for j in 0..ring.len() {
                border(ring[j], ring[(j + 1) % ring.len()], m);
            }
            let mut r = Rng::new(seed ^ (i as u64 * 7 + 3));
            words(
                m,
                &mut r,
                face,
                d,
                Vec3::Y,
                n,
                (0.1, arm.len - tip - 0.02),
                0.0,
                0.085,
                INK,
            );
        }
        // Two bolts through the tail into the post.
        for v in [-0.05f32, 0.05] {
            for s in [1.0f32, -1.0] {
                k.get(Part::Iron).cbox(
                    origin + d * 0.0 + Vec3::Y * v + side * s * (t * 0.5 + 0.004),
                    [d, Vec3::Y, side],
                    Vec3::new(0.013, 0.013, 0.005),
                    0.003,
                    IRON,
                    0,
                );
            }
        }
    }
}

/// A village notice board facing +Z on y = 0, `w` between its posts: two chamfered posts, a
/// board of upright planks from 0.95 m to `h` - 0.3 m in a frame with a ledge under it, a pent
/// roof of grey shingles on brackets over it, and sheets pinned on it (writing, a wanted
/// poster with its face and band, a sealed proclamation, scraps), one corner curling here and
/// there.
pub fn notice_board(k: &mut Kit, w: f32, h: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x0071_ce00);
    let hw = w * 0.5;
    let (y0, y1) = (0.95f32, h - 0.3);
    let tm = k.get(Part::Timber);
    for s in [-1.0f32, 1.0] {
        tm.cbox_rough(
            Vec3::new(s * (hw + 0.065), (h - 0.3) * 0.5, -0.01),
            [Vec3::Y, Vec3::X, Vec3::Z],
            Vec3::new((h + 0.3) * 0.5, 0.065, 0.065),
            0.016,
            POST * rng.range(0.9, 1.05),
            0,
            0.003,
            seed ^ (s as i64 + 5) as u64,
        );
    }
    // The planks, upright, a hair apart, each its own shade.
    let n = (w / 0.17).round().max(3.0) as usize;
    let pw = w / n as f32;
    for i in 0..n {
        let x = -hw + pw * (i as f32 + 0.5);
        tm.cbox_rough(
            Vec3::new(x, (y0 + y1) * 0.5, 0.0),
            [Vec3::Y, Vec3::X, Vec3::Z],
            Vec3::new((y1 - y0) * 0.5, pw * 0.5 - 0.003, 0.0125),
            0.004,
            POST * rng.range(0.85, 1.08),
            0,
            0.0015,
            seed ^ (i as u64 + 20),
        );
    }
    // The frame round it and the ledge below.
    let frame = POST * 0.92;
    for (c, half) in [
        (
            Vec3::new(0.0, y1 + 0.03, 0.02),
            Vec3::new(hw + 0.02, 0.035, 0.022),
        ),
        (
            Vec3::new(0.0, y0 - 0.03, 0.02),
            Vec3::new(hw + 0.02, 0.035, 0.022),
        ),
    ] {
        tm.cbox(c, [Vec3::X, Vec3::Y, Vec3::Z], half, 0.008, frame, 0);
    }
    for s in [-1.0f32, 1.0] {
        tm.cbox(
            Vec3::new(s * (hw - 0.015), (y0 + y1) * 0.5, 0.02),
            [Vec3::Y, Vec3::X, Vec3::Z],
            Vec3::new((y1 - y0) * 0.5, 0.035, 0.022),
            0.008,
            frame,
            0,
        );
    }
    tm.cbox(
        Vec3::new(0.0, y0 - 0.075, 0.06),
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(hw + 0.04, 0.014, 0.07),
        0.005,
        frame * 1.05,
        0,
    );
    // The pent roof: brackets from the posts, a deck, courses of shingles.
    let back = Vec3::new(0.0, h + 0.2, -0.14);
    let front = Vec3::new(0.0, h - 0.02, 0.46);
    let ds = (front - back).normalize();
    let up = ds.cross(Vec3::X).normalize();
    let len = back.distance(front);
    for s in [-1.0f32, 1.0] {
        let x = s * (hw + 0.065);
        let a = Vec3::new(x, h - 0.32, 0.03);
        let b = Vec3::new(x, h - 0.02, 0.4);
        let mid = (a + b) * 0.5;
        let along = (b - a).normalize();
        tm.cbox(
            mid,
            [along, Vec3::X, along.cross(Vec3::X)],
            Vec3::new(a.distance(b) * 0.5, 0.03, 0.035),
            0.008,
            POST,
            0,
        );
        // The rafter the deck lies on.
        tm.cbox(
            (back + front) * 0.5 + Vec3::X * x - up * 0.05,
            [ds, Vec3::X, up],
            Vec3::new(len * 0.5 + 0.04, 0.035, 0.04),
            0.008,
            POST,
            0,
        );
    }
    let rw = hw + 0.3;
    tm.cbox(
        (back + front) * 0.5 - up * 0.005,
        [Vec3::X, ds, up],
        Vec3::new(rw, len * 0.5 + 0.02, 0.01),
        0.0,
        POST * 0.7,
        0,
    );
    let courses = (len / 0.1).ceil() as usize + 1;
    for c in 0..courses {
        let s = (c as f32 * 0.1).min(len - 0.08);
        // Higher courses lie over the ones below them.
        let lift = 0.012 + 0.004 * (courses - c) as f32;
        let mut x = -rw + rng.range(0.0, 0.06);
        let mut j = 0u64;
        while x < rw {
            let sw = rng.range(0.09, 0.15).min(rw - x + 0.02);
            k.get(Part::Timber).cbox_rough(
                back + ds * (s + 0.09) + up * lift + Vec3::X * (x + sw * 0.5),
                [ds, Vec3::X, up],
                Vec3::new(0.1, sw * 0.5 - 0.004, 0.006),
                0.002,
                SHINGLE * rng.range(0.75, 1.12),
                0,
                0.004,
                seed ^ (c as u64 * 131 + j),
            );
            x += sw;
            j += 1;
        }
    }
    // A ridge board along the top.
    k.get(Part::Timber).cbox(
        back + up * 0.04 + ds * 0.02,
        [Vec3::X, ds, up],
        Vec3::new(rw + 0.02, 0.05, 0.015),
        0.004,
        SHINGLE * 0.7,
        0,
    );
    // The sheets, from back to front (later ones over earlier ones).
    #[derive(Clone, Copy)]
    enum Sheet {
        Writing,
        Wanted,
        Proclamation,
        Scrap,
    }
    let span = y1 - y0;
    let at = |fx: f32, fy: f32| Vec2::new(-hw + w * fx, y0 + span * fy);
    let sheets = [
        (at(0.2, 0.62), Vec2::new(0.3, 0.4), Sheet::Proclamation),
        (at(0.47, 0.6), Vec2::new(0.3, 0.42), Sheet::Wanted),
        (at(0.74, 0.55), Vec2::new(0.32, 0.36), Sheet::Writing),
        (at(0.3, 0.25), Vec2::new(0.26, 0.24), Sheet::Writing),
        (at(0.62, 0.22), Vec2::new(0.22, 0.18), Sheet::Scrap),
        (at(0.88, 0.82), Vec2::new(0.16, 0.22), Sheet::Scrap),
        (at(0.86, 0.24), Vec2::new(0.18, 0.26), Sheet::Writing),
    ];
    for (i, (c, size, kind)) in sheets.into_iter().enumerate() {
        let z = 0.016 + 0.003 * i as f32;
        let turn = rng.range(-0.07, 0.07);
        let (cu, su) = (turn.cos(), turn.sin());
        let u = Vec3::new(cu, su, 0.0);
        let v = Vec3::new(-su, cu, 0.0);
        let origin = Vec3::new(c.x, c.y, z);
        let (hx, hy) = (size.x * 0.5, size.y * 0.5);
        let paper = PAPERS[rng.range_i32(0, 3) as usize] * rng.range(0.92, 1.05);
        let pm = k.get(Part::Plaster);
        // The sheet, its lower right corner curling off the board.
        let curl = rng.chance(0.6);
        let cut = if curl { hx.min(hy) * 0.35 } else { 0.0 };
        let p = |x: f32, y: f32| origin + u * x + v * y;
        let mut outline = vec![p(-hx, -hy), p(hx - cut, -hy)];
        if curl {
            outline.push(p(hx, -hy + cut));
        }
        outline.extend([p(hx, hy), p(-hx, hy)]);
        pm.face(&outline, Vec3::Z, u, v, paper);
        if curl {
            let fold = Vec3::Z * cut * 0.8;
            pm.face(
                &[
                    p(hx - cut, -hy),
                    p(hx, -hy + cut),
                    p(hx - cut * 0.4, -hy + cut * 0.4) + fold,
                ],
                Vec3::Z,
                u,
                v,
                paper * 0.8,
            );
        }
        let ink = origin + Vec3::Z * 0.0015;
        let mut r = Rng::new(seed ^ (i as u64 * 977 + 11));
        let lines = |pm: &mut Mb, r: &mut Rng, top: f32, bottom: f32, size: f32| {
            let mut y = top;
            while y > bottom {
                let end = hx - 0.03 - r.range(0.0, hx * 0.5);
                words(
                    pm,
                    r,
                    ink,
                    u,
                    v,
                    Vec3::Z,
                    (-hx + 0.03, end),
                    y,
                    size,
                    INK * 1.4,
                );
                y -= size * 1.9;
            }
        };
        match kind {
            Sheet::Writing => lines(pm, &mut r, hy - 0.04, -hy + 0.04 + cut, 0.018),
            Sheet::Scrap => lines(pm, &mut r, hy - 0.03, -hy + 0.03 + cut, 0.016),
            Sheet::Proclamation => {
                words(
                    pm,
                    &mut r,
                    ink,
                    u,
                    v,
                    Vec3::Z,
                    (-hx + 0.05, hx - 0.05),
                    hy - 0.05,
                    0.035,
                    INK,
                );
                lines(pm, &mut r, hy - 0.11, -hy + 0.1, 0.016);
                // The red wax seal at its foot.
                let seal: Vec<Vec3> = (0..10)
                    .map(|j| {
                        let a = j as f32 / 10.0 * TAU;
                        p(a.cos() * 0.025, -hy + 0.055 + a.sin() * 0.025) + Vec3::Z * 0.003
                    })
                    .collect();
                pm.face(&seal, Vec3::Z, u, v, Vec3::new(0.45, 0.05, 0.04));
            }
            Sheet::Wanted => {
                // The heading in heavy letters, the face drawn in charcoal, a band, the reward.
                words(
                    pm,
                    &mut r,
                    ink,
                    u,
                    v,
                    Vec3::Z,
                    (-hx + 0.05, hx - 0.04),
                    hy - 0.05,
                    0.045,
                    INK,
                );
                let face: Vec<Vec3> = (0..14)
                    .map(|j| {
                        let a = j as f32 / 14.0 * TAU;
                        ink + u * (a.cos() * hx * 0.3) + v * (0.04 + a.sin() * hy * 0.24)
                    })
                    .collect();
                pm.face(&face, Vec3::Z, u, v, Vec3::new(0.3, 0.27, 0.23));
                let hair: Vec<Vec3> = (0..8)
                    .map(|j| {
                        let a = j as f32 / 7.0 * std::f32::consts::PI;
                        ink + Vec3::Z * 0.0008
                            + u * (a.cos() * hx * 0.32)
                            + v * (0.07 + a.sin() * hy * 0.24)
                    })
                    .collect();
                pm.face(&hair, Vec3::Z, u, v, INK * 1.6);
                // The shoulders under the face.
                let sh = |x: f32, y: f32| ink + Vec3::Z * 0.0004 + u * x + v * y;
                pm.face(
                    &[
                        sh(-hx * 0.62, -hy * 0.36),
                        sh(hx * 0.62, -hy * 0.36),
                        sh(hx * 0.3, -hy * 0.06),
                        sh(-hx * 0.3, -hy * 0.06),
                    ],
                    Vec3::Z,
                    u,
                    v,
                    Vec3::new(0.24, 0.21, 0.18),
                );
                stroke(
                    pm,
                    ink,
                    u,
                    v,
                    Vec3::Z,
                    Vec2::new(-hx + 0.02, -hy * 0.5),
                    Vec2::new(hx - 0.02, -hy * 0.5),
                    0.03,
                    Vec3::new(0.4, 0.09, 0.06),
                );
                lines(pm, &mut r, -hy * 0.5 - 0.05, -hy + 0.03, 0.02);
            }
        }
        // The nail at its top (and one at a corner now and then).
        let mut nails = vec![p(0.0, hy - 0.02)];
        if rng.chance(0.4) {
            nails.push(p(-hx + 0.02, -hy + 0.02));
        }
        for q in nails {
            k.get(Part::Iron).cbox(
                q + Vec3::Z * 0.004,
                [Vec3::X, Vec3::Y, Vec3::Z],
                Vec3::new(0.007, 0.007, 0.004),
                0.002,
                IRON,
                0,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waymarks_stay_in_their_boxes() {
        let mut k = Kit::new();
        let arms = [
            Arm {
                y: 2.12,
                heading: 0.0,
                len: 1.0,
            },
            Arm {
                y: 1.82,
                heading: std::f32::consts::PI,
                len: 1.0,
            },
            Arm {
                y: 1.52,
                heading: -std::f32::consts::FRAC_PI_2,
                len: 0.9,
            },
        ];
        signpost(&mut k, 2.45, &arms, 1);
        notice_board(&mut k, 1.76, 2.35, 2);
        let parts = k.finish();
        assert!(parts.iter().any(|(p, _)| *p == Part::Plaster));
        for (_, mesh) in parts {
            assert!(!mesh.indices.is_empty());
            for v in &mesh.vertices {
                let p = Vec3::from(v.position);
                assert!(p.is_finite(), "{p:?}");
                assert!(p.y > -0.5 && p.y < 2.7, "{p:?}");
                assert!(p.x.abs() < 1.3 && p.z.abs() < 1.1, "{p:?}");
                let n = Vec3::from(v.normal);
                assert!((n.length() - 1.0).abs() < 1e-3, "{n:?}");
            }
        }
    }

    #[test]
    fn the_plot_sign_stays_by_its_post() {
        let mut k = Kit::new();
        plot_sign(&mut k, 1.75, 0.96, 3);
        for (_, mesh) in k.finish() {
            for v in &mesh.vertices {
                let p = Vec3::from(v.position);
                assert!(p.is_finite(), "{p:?}");
                assert!(p.y > -0.5 && p.y < 2.0, "{p:?}");
                assert!(p.x.abs() < 0.5 && p.z.abs() < 0.4, "{p:?}");
            }
        }
    }
}
