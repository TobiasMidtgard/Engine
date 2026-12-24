//! Castle pieces: curtain walls, round towers, a gatehouse and battlements, all of dressed
//! ashlar laid block by block (courses of half a meter, blocks of uneven lengths in a broken
//! bond), with battered plinths, string courses, corbelled parapets, arrow slits, a wall-walk
//! of flagstones and merlons with copings.
//!
//! A curtain wall's origin is the middle of its run on the ground (x along it, outside +z);
//! a tower's and a gatehouse's is their middle on the ground (a gatehouse's passage runs
//! along z, its outside face at +z).

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine_core::math::{Quat, Vec2, Vec3};
use engine_render::mesh::{cylinder, torus};

use super::doorway::kind_of;
use super::hung::climb;
use super::stonework::{arrow_loop, buttress, hoard, privy, putlog, putlogs, stone, weather};
use super::walls::{Opening, masonry};
use crate::build::{Builder, Kind};
use crate::mats::Mat;
use crate::{KitPiece, Style};

/// A tower's switch: a slate spire instead of battlements.
pub const SPIRE: u32 = 1;

/// The height of a parapet's crenel sill over the walk, and its merlons' tops.
const SILL: f32 = 0.95;
const MERLON: f32 = 1.95;

/// A run of battlements along x from `x0` to `x1` standing on `y`, `t` thick, its middle at
/// z: a parapet up to the crenel sills, merlons with copings and arrow slits on the outside
/// (+z) face.
#[allow(clippy::too_many_arguments)]
pub(crate) fn battlements(
    b: &mut Builder,
    x0: f32,
    x1: f32,
    y: f32,
    z: f32,
    t: f32,
    sill: f32,
    top: f32,
) {
    let len = x1 - x0;
    if len < 0.3 {
        return;
    }
    // Parapet courses.
    let mut yy = y;
    let mut row = 0;
    while yy < y + sill - 0.01 {
        let ch = (0.48f32).min(y + sill - yy);
        let mut x = x0 - if row % 2 == 1 { 0.4 } else { 0.0 };
        while x < x1 - 0.01 {
            let w = b.rng.range(0.7, 1.1);
            let (a, c) = (x.max(x0), (x + w).min(x1));
            x += w;
            if c - a < 0.06 {
                continue;
            }
            stone(b);
            b.bevel(
                Mat::Ashlar,
                Vec3::new(c - a - 0.015, ch - 0.015, t),
                Vec3::new((a + c) * 0.5, yy + ch * 0.5, z),
                Quat::IDENTITY,
            );
        }
        yy += ch;
        row += 1;
    }
    b.plain();
    b.solid(
        Mat::Ashlar,
        Vec3::new(len, top - 0.0, t),
        Vec3::new((x0 + x1) * 0.5, y + top * 0.5, z),
        Quat::IDENTITY,
    );
    // Merlons and crenels, the run divided evenly.
    let unit = 1.9;
    let n = ((len / unit).round() as usize).max(1);
    let step = len / n as f32;
    let mw = step * 0.58;
    for i in 0..n {
        let cx = x0 + step * (i as f32 + 0.5);
        let mh = top - sill;
        // Two blocks a merlon. Here and there the upper one has fallen, or been thrown.
        let lost = b.rng.f() < 0.07;
        for k in 0..if lost { 1 } else { 2 } {
            let bh = mh * 0.5;
            stone(b);
            b.bevel(
                Mat::Ashlar,
                Vec3::new(mw - 0.015, bh - 0.015, t),
                Vec3::new(cx, y + sill + bh * (k as f32 + 0.5), z),
                Quat::IDENTITY,
            );
        }
        if !lost {
            b.vary(0.04);
            b.bevel(
                Mat::Ashlar,
                Vec3::new(mw + 0.06, 0.12, t + 0.08),
                Vec3::new(cx, y + top + 0.06, z),
                Quat::IDENTITY,
            );
            // An arrow slit: dark, with a little round oillet at its foot.
            b.plain();
            b.cube(
                Mat::Iron,
                Vec3::new(0.08, mh * 0.6, 0.03),
                Vec3::new(cx, y + sill + mh * 0.5, z + t * 0.5 + 0.004),
            );
            b.add(
                Mat::Iron,
                &cylinder(0.07, 0.07, 0.03, 10),
                Vec3::new(cx, y + sill + mh * 0.2, z + t * 0.5 + 0.004),
                Quat::from_rotation_x(FRAC_PI_2),
            );
        }
        // The crenel's sill coping, between this merlon and the next.
        if i + 1 < n {
            b.vary(0.04);
            b.bevel(
                Mat::Ashlar,
                Vec3::new(step - mw, 0.1, t + 0.06),
                Vec3::new(cx + step * 0.5, y + sill + 0.05, z),
                Quat::IDENTITY,
            );
        }
    }
    b.plain();
}

/// The battlements piece: on a wall top along a cell edge.
pub fn battlement(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let half = s.x * 0.5;
    let sill = s.y * 0.5;
    battlements(b, -half, half, 0.0, 0.0, s.z, sill, s.y);
}

/// Corbels under a projecting parapet: stepped stones every `step` along x at `y`, the face
/// at `z`, with dark machicolation gaps between.
fn corbels(b: &mut Builder, x0: f32, x1: f32, y: f32, z: f32, out: f32) {
    let n = (((x1 - x0) / 1.0).round() as usize).max(1);
    let step = (x1 - x0) / n as f32;
    for i in 0..=n {
        let x = x0 + step * i as f32;
        for k in 0..3 {
            let d = out * (k as f32 + 1.0) / 3.0;
            b.vary(0.06);
            b.bevel(
                Mat::Ashlar,
                Vec3::new(0.34, 0.22, d),
                Vec3::new(x, y - 0.6 + k as f32 * 0.22, z + d * 0.5),
                Quat::IDENTITY,
            );
        }
    }
    b.plain();
    // Shadowed openings between the corbels.
    b.cube(
        Mat::Iron,
        Vec3::new(x1 - x0, 0.06, out),
        Vec3::new((x0 + x1) * 0.5, y - 0.03, z + out * 0.5),
    );
}

/// Flagstones over a rectangle at `y`.
pub(crate) fn flags(b: &mut Builder, x0: f32, x1: f32, z0: f32, z1: f32, y: f32) {
    let mut z = z0;
    while z < z1 - 0.02 {
        let d = b.rng.range(0.5, 0.8).min(z1 - z);
        let mut x = x0 - b.rng.range(0.0, 0.4);
        while x < x1 - 0.02 {
            let w = b.rng.range(0.5, 1.0);
            let (a, c) = (x.max(x0), (x + w).min(x1));
            x += w;
            if c - a > 0.05 {
                b.vary(0.08);
                b.cube(
                    Mat::Footing,
                    Vec3::new(c - a - 0.015, 0.08, d - 0.015),
                    Vec3::new((a + c) * 0.5, y + 0.04, z + d * 0.5),
                );
            }
        }
        z += d;
    }
    b.plain();
    b.solid(
        Mat::Footing,
        Vec3::new(x1 - x0, 0.1, z1 - z0),
        Vec3::new((x0 + x1) * 0.5, y + 0.05, (z0 + z1) * 0.5),
        Quat::IDENTITY,
    );
}

/// A curtain wall run (`p.size` = [length, walk height, thickness]).
pub fn curtain(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (len, h, t) = (s.x, s.y, s.z);
    let half = len * 0.5;
    let mut q = p.clone();
    q.level = 1; // no plinth course from the wall builder; it gets a batter instead
    masonry(&q, b, len, h, t, None, true);
    // A foundation running down into the ground, so a wall on a slope has no gap under it.
    b.plain();
    b.cube(
        Mat::Ashlar,
        Vec3::new(len, 2.5, t + 1.0),
        Vec3::new(0.0, -1.25, 0.2),
    );
    // A battered plinth: three stepped courses out from the foot of the outside face; and a
    // string course two thirds up.
    let mut course = |long: f32, high: f32, y: f32, from: f32, to: f32| {
        let n = (len / long).round().max(1.0) as usize;
        let each = len / n as f32;
        let mut x = -half;
        for i in 0..n {
            // (Its joints are not quite even; the last stone ends where the run does.)
            let end = if i + 1 == n {
                half
            } else {
                -half + each * (i as f32 + 1.0 + b.rng.s() * 0.2)
            };
            stone(b);
            b.bevel(
                Mat::Ashlar,
                Vec3::new(end - x - 0.012, high, to - from + b.rng.f() * 0.02),
                Vec3::new((x + end) * 0.5, y, (from + to) * 0.5),
                Quat::IDENTITY,
            );
            x = end;
        }
    };
    let face = t * 0.5;
    for k in 0..3 {
        let out = 0.6 - k as f32 * 0.2;
        let long = [1.25, 1.1, 1.4][k];
        course(long, 0.488, 0.25 + k as f32 * 0.5, face - 0.1, face + out);
    }
    course(1.7, 0.16, h * 0.62, face - 0.04, face + 0.14);
    // Corbels carrying a parapet that stands out over the face.
    let out = 0.35;
    corbels(b, -half + 0.3, half - 0.3, h, t * 0.5, out);
    let pt = 0.55;
    let pz = t * 0.5 + out - pt * 0.5;
    battlements(b, -half, half, h, pz, pt, SILL, MERLON);
    // The wall-walk and a low step on the inside edge.
    flags(b, -half, half, -t * 0.5, pz - pt * 0.5, h);
    b.vary(0.05);
    b.bevel(
        Mat::Ashlar,
        Vec3::new(len, 0.3, 0.3),
        Vec3::new(0.0, h + 0.15, -t * 0.5 + 0.15),
        Quat::IDENTITY,
    );
    b.plain();
    let stains = lived_in(p, b, h);
    weather(b, p.seed, &[h - 0.05, h * 0.62], &stains);
}

/// What the garrison and the years have added to the outer face of a wall run: the holes the
/// scaffold left, loops low down, a buttress or two, a privy, a timber gallery over the
/// battlements, ivy. No two runs have the same. Returns where something runs down the wall.
fn lived_in(p: &KitPiece, b: &mut Builder, h: f32) -> Vec<Vec3> {
    let s = p.size();
    let (half, face) = (s.x * 0.5, s.z * 0.5);
    let rows = [h * 0.27, h * 0.5, h * 0.76];
    putlogs(b, -half + 0.4, half - 0.4, &rows, face + 0.012);
    let mut stains = Vec::new();
    if half < 2.4 {
        return stains;
    }
    // Where the run has room for something, one thing to a place.
    let n = ((s.x - 1.6) / 2.6).floor().clamp(1.0, 9.0) as usize;
    let place = |i: usize| (i as f32 - (n - 1) as f32 * 0.5) * (s.x - 1.6) / n as f32;
    let roll = b.rng.pick(n.max(2));
    let kind = kind_of(p.seed, 6);
    let mut free: Vec<usize> = (0..n).collect();
    // Buttresses, evenly.
    if matches!(kind, 0 | 2 | 4) && n > 1 {
        for i in (roll % 2..n).step_by(3) {
            buttress(b, place(i), face, 1.1, h * 0.33, h * 0.52);
            free.retain(|&f| f != i);
        }
    }
    if matches!(kind, 1 | 4) && !free.is_empty() {
        let x = place(free.remove(roll % free.len()));
        privy(b, x, face, h - 0.62);
        stains.push(Vec3::new(x, h - 2.9, 1.0));
    }
    if matches!(kind, 0 | 3) && !free.is_empty() {
        let x = place(free.remove((roll * 7 + 1) % free.len()));
        let (wide, high) = (b.rng.range(0.9, 1.5), h * b.rng.range(0.42, 0.7));
        // (Off the foot of the wall, which stands out, up to its face.)
        let lean = (0.56 / high).atan();
        b.at(
            Vec3::new(x, 0.0, face + 0.58),
            Quat::from_rotation_x(-lean),
            |b| climb(b, wide, high, x * 2.3, 110),
        );
    }
    for &i in free.iter().step_by(2) {
        let at = Vec3::new(place(i), h * 0.4, face + 0.02);
        arrow_loop(b, at, Quat::IDENTITY);
    }
    if matches!(kind, 2 | 5) && s.x > 5.0 {
        let long = (s.x - 1.2).min(9.5);
        let x = (s.x - 1.2 - long) * 0.5 * b.rng.s();
        let (front, back) = (face + 0.35, face + 0.35 - 0.95);
        hoard(b, x - long * 0.5, x + long * 0.5, h, front, face, back);
    }
    stains
}

/// A round tower of radius `r`, `h` to its walk, its middle at the origin; `spire` gives it a
/// cone roof instead of battlements; `door` cuts a doorway facing +z at ground level (a dark
/// door in a dressed arch).
fn round(b: &mut Builder, p: &KitPiece, r: f32, h: f32, spire: bool, door: bool) {
    let skin = 0.32;
    // The core and its collider (a ring of boxes, the top walkable).
    b.plain().next_is(Kind::Drum).add(
        Mat::Mortar,
        &cylinder(r - skin + 0.02, r - skin + 0.02, h, 24),
        Vec3::new(0.0, h * 0.5, 0.0),
        Quat::IDENTITY,
    );
    for i in 0..12 {
        let a = TAU * i as f32 / 12.0;
        let w = 2.0 * r * (PI / 12.0).tan();
        b.solid(
            Mat::Ashlar,
            Vec3::new(w, h, 0.9),
            Vec3::new(a.cos() * (r - 0.45), h * 0.5, -a.sin() * (r - 0.45)),
            Quat::from_rotation_y(a + FRAC_PI_2),
        );
    }
    b.solid(
        Mat::Footing,
        Vec3::new(r * 1.6, 0.3, r * 1.6),
        Vec3::new(0.0, h - 0.15, 0.0),
        Quat::IDENTITY,
    );
    // A foundation down into the ground, and a stepped batter at the foot.
    b.add(
        Mat::Ashlar,
        &cylinder(r + 0.55, r + 0.55, 2.5, 24),
        Vec3::new(0.0, -1.25, 0.0),
        Quat::IDENTITY,
    );
    // How far round from the doorway something at angle `a` is (+z is 270 degrees here:
    // x = cos a, z = −sin a).
    let beside = |a: f32| (a - 0.5 * PI).rem_euclid(TAU) - PI;
    // What the door's porch leaves of a stone `w` wide at angle `a`, `out` from the middle.
    let porch = DOORWAY[0].min(r * 0.8) - 0.2;
    let clear = |a: f32, w: f32, out: f32| {
        let off = beside(a) * out;
        let (near, far) = (off.abs() - w * 0.5, off.abs() + w * 0.5);
        if !door || near >= porch {
            return Some((a, w));
        }
        let mid = 1.5 * PI + off.signum() * (porch + far) * 0.5 / out;
        (far - porch > 0.1).then_some((mid, far - porch))
    };
    for k in 0..3 {
        let rr = r + 0.45 - k as f32 * 0.15;
        let n = ((TAU * rr / 1.0).ceil() as usize).max(8);
        let (mid, step) = (rr - 0.25, TAU / n as f32);
        let w = (2.0 * mid + 0.5) * (step * 0.5).tan() - 0.02;
        for i in 0..n {
            let a = k as f32 * 0.3 + step * i as f32;
            let Some((a, w)) = clear(a, w, mid) else {
                continue;
            };
            stone(b);
            b.cube_r(
                Mat::Ashlar,
                Vec3::new(w, 0.48, 0.5),
                Vec3::new(a.cos() * mid, 0.25 + k as f32 * 0.5, -a.sin() * mid),
                Quat::from_rotation_y(a + FRAC_PI_2),
            );
        }
        b.plain();
    }
    // Courses in a broken bond: each course's joints sit between the ones below.
    let n = ((TAU * r / 0.95).ceil() as usize).max(8);
    let ch = 0.5;
    let courses = (h / ch).floor() as usize;
    for k in 0..courses {
        let y = k as f32 * ch + ch * 0.5;
        let a0 = if k % 2 == 0 { 0.0 } else { PI / n as f32 };
        let step = TAU / n as f32;
        let w = 2.0 * (r - skin * 0.5) * (step * 0.5).tan() + skin * (step * 0.5).tan() - 0.02;
        for i in 0..n {
            let a = a0 + step * i as f32;
            // Leave the doorway (facing +z is angle −90° here: x = cos a, z = −sin a).
            let rr = r - skin * 0.5;
            let Some((a, w)) = (if y < DOORWAY[1] {
                clear(a, w, rr)
            } else {
                Some((a, w))
            }) else {
                continue;
            };
            let rr = rr + b.rng.range(-0.01, 0.015);
            let at = Vec3::new(a.cos() * rr, y, -a.sin() * rr);
            stone(b);
            b.bevel(
                Mat::Ashlar,
                Vec3::new(w, ch - 0.018, skin),
                at,
                Quat::from_rotation_y(a + FRAC_PI_2),
            );
        }
    }
    b.plain();
    // The holes the scaffold stood in, winding up round it as the ramp did.
    let (mut y, mut a) = (2.1, b.rng.range(0.0, TAU));
    while y < h - 1.0 {
        let out = Vec3::new(a.cos(), 0.0, -a.sin()) * (r + 0.012);
        // (Half of them were filled again.)
        let open = b.rng.f() < 0.5;
        if open && (!door || y > DOORWAY[1] + 1.0 || beside(a).abs() * r > DOORWAY[0] + 0.3) {
            let turn = Quat::from_rotation_y(a + FRAC_PI_2);
            putlog(b, out + Vec3::Y * y, turn);
        }
        a += 1.9 / r;
        y += 0.24;
    }
    // Arrow slits round the shaft, staggered up it.
    let mut y = 2.8;
    let mut turn = 0.4;
    while y < h - 1.6 {
        for i in 0..3 {
            let a = turn + TAU * i as f32 / 3.0;
            if door && y < DOORWAY[1] + 1.7 && beside(a).abs() * r < DOORWAY[0] + 0.4 {
                continue;
            }
            let rot = Quat::from_rotation_y(a + FRAC_PI_2);
            let at = Vec3::new(a.cos() * (r + 0.004), y, -a.sin() * (r + 0.004));
            b.cube_r(Mat::Iron, Vec3::new(0.09, 1.1, 0.04), at, rot);
            for s in [-1.0f32, 1.0] {
                let side = Vec3::new(-a.sin(), 0.0, -a.cos()) * (s * 0.14);
                b.vary(0.04);
                b.cube_r(Mat::Ashlar, Vec3::new(0.18, 1.3, 0.08), at + side, rot);
            }
            b.plain();
        }
        y += 3.4;
        turn += 0.9;
    }
    if door {
        doorway(b, r);
    }
    // The top: corbels, a projecting parapet with merlons (or a spire), the roof deck.
    let out = 0.35;
    let nm = ((TAU * r / 1.0).round() as usize).max(8);
    for i in 0..nm {
        let a = TAU * i as f32 / nm as f32;
        let rot = Quat::from_rotation_y(a + FRAC_PI_2);
        for k in 0..3 {
            let d = out * (k as f32 + 1.0) / 3.0;
            let rr = r + d * 0.5;
            b.vary(0.06);
            b.bevel(
                Mat::Ashlar,
                Vec3::new(0.3, 0.22, d + 0.1),
                Vec3::new(
                    a.cos() * (rr - 0.05),
                    h - 0.6 + k as f32 * 0.22,
                    -a.sin() * (rr - 0.05),
                ),
                rot,
            );
        }
    }
    b.plain();
    let pr = r + out;
    if spire {
        // A ring course to carry the roof.
        let n = ((TAU * pr / 0.9).ceil() as usize).max(8);
        b.ring(Mat::Ashlar, pr - 0.25, n, 0.5, 0.5, h + 0.25, 0.0, 0.02);
        let mut c = KitPiece::new("cone", p.style).cover(p.cover).seed(p.seed);
        c.size = [pr * 2.0, (pr * 2.0 * 1.25).max(4.0), 0.0];
        b.at(Vec3::new(0.0, h + 0.5, 0.0), Quat::IDENTITY, |b| {
            super::roofs::cone(&c, b)
        });
        return;
    }
    // Parapet: two courses all round, then merlons on every other segment.
    let n = ((TAU * pr / 0.95).ceil() as usize).max(8);
    let n = n + n % 2;
    for k in 0..2 {
        let a0 = if k == 0 { 0.0 } else { PI / n as f32 };
        b.ring(
            Mat::Ashlar,
            pr - 0.27,
            n,
            0.47,
            0.54,
            h + 0.24 + k as f32 * 0.48,
            a0,
            0.02,
        );
    }
    let step = TAU / n as f32;
    let w = 2.0 * (pr - 0.27) * (step * 0.5).tan();
    for i in (0..n).step_by(2) {
        let a = step * i as f32;
        let rot = Quat::from_rotation_y(a + FRAC_PI_2);
        let rr = pr - 0.27;
        for k in 0..2 {
            stone(b);
            b.bevel(
                Mat::Ashlar,
                Vec3::new(w * 1.25, 0.48, 0.54),
                Vec3::new(a.cos() * rr, h + 1.2 + k as f32 * 0.48, -a.sin() * rr),
                rot,
            );
        }
        b.vary(0.04);
        b.bevel(
            Mat::Ashlar,
            Vec3::new(w * 1.3 + 0.06, 0.12, 0.62),
            Vec3::new(a.cos() * rr, h + 1.98, -a.sin() * rr),
            rot,
        );
        b.plain();
        let at = Vec3::new(a.cos() * (pr + 0.005), h + 1.45, -a.sin() * (pr + 0.005));
        b.cube_r(Mat::Iron, Vec3::new(0.08, 0.6, 0.03), at, rot);
    }
    b.solid(
        Mat::Ashlar,
        Vec3::new(pr * 2.0, 1.0, 0.5),
        Vec3::new(0.0, h + 0.5, pr - 0.25),
        Quat::IDENTITY,
    );
    // The roof deck and a banner on a pole.
    b.plain();
    b.add(
        Mat::Footing,
        &cylinder(pr - 0.5, pr - 0.5, 0.12, 24),
        Vec3::new(0.0, h + 0.06, 0.0),
        Quat::IDENTITY,
    );
    b.post(Mat::Beam, 0.06, 0.05, 4.2, Vec3::new(0.0, h, 0.0), 8);
    b.ball(Mat::Gold, 0.1, Vec3::new(0.0, h + 4.25, 0.0), 8);
    banner(b, Vec3::new(0.0, h + 4.0, 0.0), 1.6, 1.0, p.seed);
}

/// How far the porch of a round tower's door reaches to a side, and how high its walls are.
const DOORWAY: [f32; 2] = [1.5, 3.0];

/// The way into a round tower of radius `r`, on +z: a small gabled porch of dressed stone
/// with a round arch, and an oak door with iron straps set back in it.
fn doorway(b: &mut Builder, r: f32) {
    let [half, high] = [DOORWAY[0].min(r * 0.8), DOORWAY[1]];
    // The opening: half its width, and where its arch springs.
    let (open, spring) = (0.64, 2.0);
    let face = r + 0.22;
    // Back into the wall, which bends away from it.
    let back = (r * r - half * half).max(0.0).sqrt() - 0.25;
    let (deep, mid) = (face - back, (face + back) * 0.5);
    for k in 0..6 {
        let y = 0.25 + 0.5 * k as f32;
        // Long and short stones by turns, two to a course; the arch covers their ends.
        let within = match k {
            0..=3 => open,
            4 => open + 0.04,
            _ => 0.5,
        };
        for s in [-1.0f32, 1.0] {
            let long = (k as f32 * 0.5 + s * 0.25).fract().abs() > 0.4;
            let joint = within + (half - within) * if long { 0.62 } else { 0.4 };
            for (x0, x1) in [(within, joint), (joint, half)] {
                stone(b);
                b.bevel(
                    Mat::Ashlar,
                    Vec3::new(x1 - x0 - 0.014, 0.486, deep + b.rng.f() * 0.02),
                    Vec3::new(s * (x0 + x1) * 0.5, y, mid),
                    Quat::IDENTITY,
                );
            }
        }
    }
    // What is over the arch, and the gable.
    for (w, h, y) in [(0.98, 0.24, high - 0.12), (half * 2.0, 0.2, high + 0.1)] {
        stone(b);
        b.bevel(
            Mat::Ashlar,
            Vec3::new(w, h - 0.012, deep),
            Vec3::new(0.0, y, mid),
            Quat::IDENTITY,
        );
    }
    let rise = half * 0.72;
    stone(b);
    b.prism(
        Mat::Ashlar,
        &[
            Vec2::new(-half, 0.0),
            Vec2::new(half, 0.0),
            Vec2::new(0.0, rise),
        ],
        deep - 0.02,
        Vec3::new(0.0, high + 0.2, mid - 0.01),
        Quat::IDENTITY,
    );
    let lean = rise.atan2(half);
    let slope = half.hypot(rise) + 0.22;
    for s in [-1.0f32, 1.0] {
        for (i, z) in [face - deep * 0.25 + 0.08, back + deep * 0.25]
            .into_iter()
            .enumerate()
        {
            stone(b);
            b.bevel(
                Mat::Ashlar,
                Vec3::new(slope, 0.13, deep * 0.5 - 0.01 + 0.08 * (1 - i) as f32),
                Vec3::new(
                    s * (half * 0.5 + 0.06),
                    high + 0.2 + rise * 0.5 + 0.02,
                    z - 0.04 * (1 - i) as f32,
                ),
                Quat::from_rotation_z(-s * lean),
            );
        }
    }
    // The arch, a finger proud of the face, and the stones it springs from.
    for i in 0..7 {
        let a = PI * (i as f32 + 0.5) / 7.0;
        let key = i == 3;
        stone(b);
        b.bevel(
            Mat::Ashlar,
            Vec3::new(0.375, if key { 0.46 } else { 0.38 }, 0.42),
            Vec3::new(
                a.cos() * (open + 0.19),
                spring + a.sin() * (open + if key { 0.22 } else { 0.18 }),
                face - 0.16,
            ),
            Quat::from_rotation_z(a - FRAC_PI_2),
        );
    }
    // The door: upright boards under the arch, two straps with their studs, a ring.
    let leaf = face - 0.4;
    b.tinted(Vec3::splat(0.1));
    b.cube(
        Mat::Boards,
        Vec3::new(open * 2.0, spring + open, 0.02),
        Vec3::new(0.0, (spring + open) * 0.5, leaf - 0.05),
    );
    // (Square at the top: the arch stands before that.)
    for i in 0..6 {
        let w = open * 2.0 / 6.0;
        super::aloft::oak(b);
        b.cube(
            Mat::Beam,
            Vec3::new(w - 0.012, spring + open - 0.13, 0.06),
            Vec3::new(
                -open + w * (i as f32 + 0.5),
                (spring + open + 0.13) * 0.5,
                leaf + b.rng.s() * 0.004,
            ),
        );
    }
    b.plain();
    for y in [0.55f32, 1.3, 2.05] {
        b.cube(
            Mat::Iron,
            Vec3::new(open * 1.7, 0.075, 0.014),
            Vec3::new(-open * 0.15, y, leaf + 0.04),
        );
        for i in 0..4 {
            let x = open * (-0.85 + 0.45 * i as f32);
            b.ball(Mat::Iron, 0.02, Vec3::new(x, y, leaf + 0.05), 5);
        }
    }
    b.add(
        Mat::Iron,
        &torus(0.085, 0.012, 12),
        Vec3::new(open * 0.62, 1.05, leaf + 0.055),
        Quat::from_rotation_x(FRAC_PI_2),
    );
    // Two steps up to it, worn.
    for (w, h, z) in [(1.24, 0.13, face - 0.2), (1.9, 0.07, face + 0.28)] {
        stone(b);
        b.bevel(
            Mat::Ashlar,
            Vec3::new(w, h * 2.0, 0.62),
            Vec3::new(0.0, 0.0, z),
            Quat::IDENTITY,
        );
    }
    b.plain();
    b.solid(
        Mat::Ashlar,
        Vec3::new(half * 2.0, high, deep),
        Vec3::new(0.0, high * 0.5, mid),
        Quat::IDENTITY,
    );
}

/// A swallow-tailed banner flying from a pole at `top`, `len` long and `h` high.
fn banner(b: &mut Builder, top: Vec3, len: f32, h: f32, seed: u32) {
    let n = 6;
    for i in 0..n {
        let x0 = len * i as f32 / n as f32;
        let x1 = len * (i + 1) as f32 / n as f32;
        // A gentle wave.
        let wave = |x: f32| (x * 2.6 + seed as f32).sin() * 0.12 * x / len;
        let hh = if i == n - 1 { h * 0.6 } else { h };
        let at = top + Vec3::new((x0 + x1) * 0.5, -hh * 0.5, wave((x0 + x1) * 0.5));
        let d = wave(x1) - wave(x0);
        let rot = Quat::from_rotation_y(-(d / (x1 - x0)).atan());
        b.cube_r(Mat::Banner, Vec3::new(x1 - x0 + 0.01, hh, 0.02), at, rot);
        if i == 0 || i == n - 1 {
            continue;
        }
        // A gold stripe.
        b.cube_r(
            Mat::Gold,
            Vec3::new(x1 - x0 + 0.01, 0.08, 0.025),
            at + Vec3::Y * (h * 0.15),
            rot,
        );
    }
}

/// A round tower (`p.size` = [diameter, walk height]; flag [`SPIRE`]).
pub fn tower(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (r, h) = (s.x * 0.5, s.y);
    round(b, p, r, h, p.flags & SPIRE != 0, true);
    // Ivy up some of them, not round the door.
    if kind_of(p.seed, 3) == 1 && r > 2.0 {
        let a = b.rng.range(-0.35, PI + 0.35);
        let out = Vec3::new(a.cos(), 0.0, -a.sin()) * (r + 0.42);
        let high = h * b.rng.range(0.35, 0.6);
        let turn = Quat::from_rotation_y(a + FRAC_PI_2);
        let lean = Quat::from_rotation_x(-(0.44 / high).atan());
        b.at(out, turn * lean, |b| climb(b, 0.95, high, a * 3.0, 90));
    }
    weather(b, p.seed, &[h - 0.05], &[]);
}

/// A gatehouse (`p.size` = [width, walk height, depth]): a passage along z under round arches
/// with a portcullis half raised at the front and oak doors open at the back, two round
/// turrets flanking the front, banners and a carved arms stone over the arch, battlements all
/// round.
pub fn gatehouse(p: &KitPiece, b: &mut Builder) {
    let s = p.size();
    let (w, h, d) = (s.x, s.y, s.z);
    let t = 1.5;
    let pw = 3.6; // passage width
    let ph = 5.0; // to the crown of its arch
    let spring = ph - pw * 0.5;
    let gate = Opening {
        x: 0.0,
        w: pw,
        low: 0.0,
        high: ph,
        arched: true,
    };
    let mut q = p.clone();
    q.style = Style::Castle;
    q.level = 1;
    q.flags |= super::walls::OUTER_ONLY;
    // Front and back faces with the arch; side walls.
    for e in [-1.0f32, 1.0] {
        let rot = if e > 0.0 {
            Quat::IDENTITY
        } else {
            Quat::from_rotation_y(PI)
        };
        b.at(Vec3::new(0.0, 0.0, e * (d * 0.5 - t * 0.5)), rot, |b| {
            masonry(&q, b, w, h, t, Some(gate), true);
        });
        let rot = Quat::from_rotation_y(e * FRAC_PI_2);
        b.at(Vec3::new(e * (w * 0.5 - t * 0.5), 0.0, 0.0), rot, |b| {
            masonry(&q, b, d - t * 2.0, h, t, None, true);
        });
    }
    // The passage: faced side walls up to the springing, a barrel vault of voussoirs, the
    // fill above it (hidden, solid).
    let inner = d - t * 2.0;
    for e in [-1.0f32, 1.0] {
        let rot = Quat::from_rotation_y(-e * FRAC_PI_2);
        b.at(Vec3::new(e * (pw * 0.5 + 0.3), 0.0, 0.0), rot, |b| {
            masonry(&q, b, inner, spring, 0.6, None, true);
        });
        let fx0 = pw * 0.5 + 0.6;
        let fx1 = w * 0.5 - t;
        b.plain();
        b.solid(
            Mat::Mortar,
            Vec3::new(fx1 - fx0, h, inner),
            Vec3::new(e * (fx0 + fx1) * 0.5, h * 0.5, 0.0),
            Quat::IDENTITY,
        );
    }
    let n = 11;
    let r = pw * 0.5;
    for i in 0..n {
        let a = PI * (i as f32 + 0.5) / n as f32;
        let at = Vec3::new(a.cos() * (r + 0.2), spring + a.sin() * (r + 0.2), 0.0);
        let wv = PI * (r + 0.2) / n as f32 - 0.02;
        b.vary(0.06);
        b.bevel(
            Mat::Ashlar,
            Vec3::new(wv, 0.4, inner + 0.02),
            at,
            Quat::from_rotation_z(a - FRAC_PI_2),
        );
    }
    b.plain();
    b.solid(
        Mat::Mortar,
        Vec3::new(pw + 1.2, h - ph, inner),
        Vec3::new(0.0, ph + (h - ph) * 0.5, 0.0),
        Quat::IDENTITY,
    );
    // Cobbles down the passage.
    b.cube(
        Mat::Cobbles,
        Vec3::new(pw, 0.06, d + 1.0),
        Vec3::new(0.0, 0.03, 0.0),
    );
    // The roof: flagstones, battlements round all four sides, a stair hatch.
    flags(b, -w * 0.5, w * 0.5, -d * 0.5, d * 0.5, h);
    let pt = 0.55;
    for e in [-1.0f32, 1.0] {
        let rot = if e > 0.0 {
            Quat::IDENTITY
        } else {
            Quat::from_rotation_y(PI)
        };
        b.at(Vec3::new(0.0, 0.0, e * (d * 0.5 - pt * 0.5)), rot, |b| {
            battlements(b, -w * 0.5, w * 0.5, h, 0.0, pt, SILL, MERLON);
        });
        let rot = Quat::from_rotation_y(e * FRAC_PI_2);
        b.at(Vec3::new(e * (w * 0.5 - pt * 0.5), 0.0, 0.0), rot, |b| {
            battlements(b, -d * 0.5 + pt, d * 0.5 - pt, h, 0.0, pt, SILL, MERLON);
        });
    }
    b.cube(
        Mat::Planks,
        Vec3::new(1.0, 0.06, 1.0),
        Vec3::new(w * 0.25, h + 0.11, -d * 0.2),
    );
    // A machicolation box over the arch: corbels carrying a projecting parapet.
    let mz = d * 0.5;
    corbels(b, -pw * 0.5 - 0.6, pw * 0.5 + 0.6, h - 1.4, mz, 0.6);
    let (wide, n) = (pw + 1.6, ((pw + 1.6) / 0.85).round().max(2.0) as usize);
    for k in 0..3 {
        // (Every other course starts with half a stone.)
        let each = wide / n as f32;
        let shift = if k % 2 == 0 { 0.0 } else { each * 0.5 };
        for i in 0..=n {
            let x0 = (i as f32 * each - shift).max(0.0);
            let x1 = ((i + 1) as f32 * each - shift).min(wide);
            if x1 - x0 < 0.1 {
                continue;
            }
            stone(b);
            b.bevel(
                Mat::Ashlar,
                Vec3::new(x1 - x0 - 0.016, 0.452, 0.5 + b.rng.f() * 0.015),
                Vec3::new(
                    (x0 + x1 - wide) * 0.5,
                    h - 1.167 + 0.467 * k as f32,
                    mz + 0.35,
                ),
                Quat::IDENTITY,
            );
        }
    }
    b.plain();
    // A carved arms stone: a shield in gold and blue on a dressed panel.
    let sy = ph + 1.2;
    b.bevel(
        Mat::Ashlar,
        Vec3::new(1.3, 1.5, 0.16),
        Vec3::new(0.0, sy + 0.4, d * 0.5 + 0.06),
        Quat::IDENTITY,
    );
    b.cube(
        Mat::Banner,
        Vec3::new(0.8, 0.7, 0.06),
        Vec3::new(0.0, sy + 0.55, d * 0.5 + 0.16),
    );
    b.prism(
        Mat::Banner,
        &[
            engine_core::math::Vec2::new(-0.4, 0.0),
            engine_core::math::Vec2::new(0.0, -0.45),
            engine_core::math::Vec2::new(0.4, 0.0),
        ],
        0.06,
        Vec3::new(0.0, sy + 0.2, d * 0.5 + 0.16),
        Quat::IDENTITY,
    );
    b.add(
        Mat::Gold,
        &torus(0.18, 0.035, 16),
        Vec3::new(0.0, sy + 0.42, d * 0.5 + 0.2),
        Quat::from_rotation_x(FRAC_PI_2),
    );
    // Hanging banners either side of the arch.
    for e in [-1.0f32, 1.0] {
        let x = e * (pw * 0.5 + 1.3);
        b.rod(
            Mat::Iron,
            Vec3::new(x - 0.55, h - 2.0, d * 0.5 + 0.2),
            Vec3::new(x + 0.55, h - 2.0, d * 0.5 + 0.2),
            0.03,
            6,
        );
        b.cube(
            Mat::Banner,
            Vec3::new(1.0, 3.2, 0.03),
            Vec3::new(x, h - 3.65, d * 0.5 + 0.12),
        );
        b.cube(
            Mat::Gold,
            Vec3::new(0.12, 3.0, 0.035),
            Vec3::new(x, h - 3.6, d * 0.5 + 0.13),
        );
        b.prism(
            Mat::Banner,
            &[
                engine_core::math::Vec2::new(-0.5, 0.0),
                engine_core::math::Vec2::new(0.0, -0.5),
                engine_core::math::Vec2::new(0.5, 0.0),
            ],
            0.03,
            Vec3::new(x, h - 5.25, d * 0.5 + 0.12),
            Quat::IDENTITY,
        );
    }
    // The portcullis, half raised in its groove just inside the front arch.
    let pz = d * 0.5 - t - 0.25;
    let bottom = 2.6;
    let bars = 11;
    for i in 0..bars {
        let x = -pw * 0.5 + 0.15 + (pw - 0.3) * i as f32 / (bars - 1) as f32;
        b.cube(
            Mat::Iron,
            Vec3::new(0.08, ph - bottom + 0.6, 0.08),
            Vec3::new(x, bottom + (ph - bottom + 0.6) * 0.5, pz),
        );
        b.post(
            Mat::Iron,
            0.05,
            0.0,
            0.22,
            Vec3::new(x, bottom - 0.22, pz),
            6,
        );
    }
    let mut y = bottom + 0.15;
    while y < ph + 0.4 {
        b.cube(
            Mat::Iron,
            Vec3::new(pw - 0.2, 0.07, 0.1),
            Vec3::new(0.0, y, pz),
        );
        y += 0.45;
    }
    // The back doors, open against the passage walls.
    let bz = -d * 0.5 + t + 0.1;
    for e in [-1.0f32, 1.0] {
        let lw = pw * 0.5 - 0.05;
        let lh = spring + 0.4;
        let x = e * (pw * 0.5 - 0.1);
        b.at(
            Vec3::new(x, 0.0, bz),
            Quat::from_rotation_y(e * -1.4),
            |b| {
                let mut x0 = 0.0;
                while x0 < lw - 0.01 {
                    let bw = 0.22f32.min(lw - x0);
                    b.vary(0.1);
                    b.cube(
                        Mat::Planks,
                        Vec3::new(bw - 0.01, lh, 0.1),
                        Vec3::new(-e * (x0 + bw * 0.5), lh * 0.5, 0.0),
                    );
                    x0 += bw;
                }
                b.plain();
                for y in [0.5f32, lh * 0.5, lh - 0.4] {
                    b.cube(
                        Mat::Iron,
                        Vec3::new(lw * 0.85, 0.09, 0.03),
                        Vec3::new(-e * lw * 0.45, y, 0.065),
                    );
                }
            },
        );
    }
    // Two turrets flanking the front.
    let tr = 2.1;
    for e in [-1.0f32, 1.0] {
        b.at(
            Vec3::new(e * (w * 0.5 - 0.3), 0.0, d * 0.5 - 0.6),
            Quat::IDENTITY,
            |b| {
                round(b, p, tr, h + 2.5, p.flags & SPIRE != 0, false);
            },
        );
    }
    weather(b, p.seed, &[h - 0.05, h + 2.45], &[]);
}
