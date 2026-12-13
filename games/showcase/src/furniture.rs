//! Furniture for other games' rooms: tables, benches, bed frames, counters, chests, barrels,
//! stools and crates as joined timber, each built to fill the box a game gives it (its
//! collider), in the village's carpentry ([`crate::village`]'s chamfered timbers and staves).
//!
//! [`mesh`] builds one piece as one mesh centered on the box's middle, for the game's own wood
//! material: the vertex colors tint each board a little differently and darken the ironwork.
//! The longer of the box's two ground sides is the piece's length; a bed's head is at the
//! low end of it, a chest's front faces +Z (or -X when it stands long along Z).

use std::f32::consts::{PI, TAU};

use engine::core::math::Rng;
use engine::prelude::*;

use crate::village::Mb;

/// What a piece of furniture is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Four legs, aprons, a stretcher and a top of planks.
    Table,
    /// A plank seat on two slab trestles with a stretcher.
    Bench,
    /// A bed frame: corner posts, rails and slats, the head board at the low end; the box's
    /// top is where the mattress lies.
    Bed,
    /// A serving counter: framed board panels, a kick board, a top.
    Counter,
    /// A boarded chest with a lid, iron bands and corners.
    Chest,
    /// A staved barrel, standing; lying on a cradle when the box is longer than tall.
    Barrel,
    /// A round seat on three splayed legs.
    Stool,
    /// A slatted crate with corner battens.
    Crate,
}

impl Kind {
    /// The kind a game's name for a piece says (`"tavern ale barrel"`, `"halfbell bunk"`), if
    /// any.
    pub fn from_name(name: &str) -> Option<Kind> {
        let n = name.to_lowercase();
        let has = |w: &str| n.split(|c: char| !c.is_alphanumeric()).any(|x| x == w);
        Some(if has("barrel") || has("cask") {
            Kind::Barrel
        } else if has("bed") || has("cot") || has("bunk") {
            Kind::Bed
        } else if has("bar") || has("counter") {
            Kind::Counter
        } else if has("chest") || has("strongbox") {
            Kind::Chest
        } else if has("stool") {
            Kind::Stool
        } else if has("crate") {
            Kind::Crate
        } else if has("bench") && !has("work") {
            Kind::Bench
        } else if has("table") || has("desk") || has("workbench") {
            Kind::Table
        } else {
            return None;
        })
    }
}

/// One piece of `kind` filling a box of `size` (x, y, z) centered on the origin.
pub fn mesh(kind: Kind, size: Vec3, seed: u64) -> Mesh {
    let mut rng = Rng::new(seed ^ 0x0f0e_7a11);
    let mut m = Mb::new(false);
    // Built with its length along X; turned a quarter round when the box is long along Z.
    let along_z = size.z > size.x * 1.05;
    let s = if along_z {
        Vec3::new(size.z, size.y, size.x)
    } else {
        size
    };
    let h = s * 0.5;
    match kind {
        Kind::Table => table(&mut m, h, &mut rng),
        Kind::Bench => bench(&mut m, h, &mut rng),
        Kind::Bed => bed(&mut m, h, &mut rng),
        Kind::Counter => counter(&mut m, h, &mut rng),
        Kind::Chest => chest(&mut m, h, &mut rng),
        Kind::Barrel => barrel(&mut m, h, &mut rng),
        Kind::Stool => stool(&mut m, h, &mut rng),
        Kind::Crate => crate_box(&mut m, h, &mut rng),
    }
    let mut mesh = m.mesh;
    if along_z {
        // X to Z, so the low end of the length stays the low end.
        let q = Quat::from_rotation_y(-PI * 0.5);
        for v in &mut mesh.vertices {
            v.position = (q * Vec3::from(v.position)).to_array();
            v.normal = (q * Vec3::from(v.normal)).to_array();
        }
    }
    mesh
}

/// A board's tint: oak with a little difference board to board.
fn wood(rng: &mut Rng) -> Vec3 {
    Vec3::new(1.0, 0.97, 0.93) * rng.range(0.78, 1.08)
}

/// Iron, dark under the wood material.
fn iron() -> Vec3 {
    Vec3::new(0.13, 0.12, 0.12)
}

const CH: f32 = 0.006;

/// Planks side by side along Z making a slab from `y0` to `y1` over x `-hx..hx`, z `-hz..hz`.
fn planks(m: &mut Mb, hx: f32, hz: f32, y0: f32, y1: f32, n: usize, rng: &mut Rng) {
    let w = 2.0 * hz / n as f32;
    for k in 0..n {
        let z0 = -hz + k as f32 * w;
        let c = wood(rng);
        m.abox(
            Vec3::new(-hx, y0, z0 + 0.002),
            Vec3::new(hx, y1 + rng.range(-0.002, 0.002), z0 + w - 0.002),
            CH,
            0,
            c,
        );
    }
}

fn table(m: &mut Mb, h: Vec3, rng: &mut Rng) {
    let top_t = 0.05;
    let (y0, y1) = (-h.y, h.y);
    let n = ((2.0 * h.z / 0.2).round() as usize).clamp(2, 6);
    planks(m, h.x, h.z, y1 - top_t, y1, n, rng);
    let leg = 0.075;
    let (lx, lz) = (h.x - 0.1, h.z - 0.07);
    // Battens under the top, across it at the ends.
    for x in [-lx, lx] {
        let c = wood(rng);
        m.abox(
            Vec3::new(x - 0.03, y1 - top_t - 0.03, -h.z + 0.04),
            Vec3::new(x + 0.03, y1 - top_t, h.z - 0.04),
            CH,
            2,
            c,
        );
    }
    for x in [-lx, lx] {
        for z in [-lz, lz] {
            let c = wood(rng);
            m.abox(
                Vec3::new(x - leg * 0.5, y0, z - leg * 0.5),
                Vec3::new(x + leg * 0.5, y1 - top_t, z + leg * 0.5),
                CH,
                1,
                c,
            );
        }
        // Aprons along the ends.
        let c = wood(rng);
        m.abox(
            Vec3::new(x - 0.02, y1 - top_t - 0.11, -lz),
            Vec3::new(x + 0.02, y1 - top_t - 0.03, lz),
            CH,
            2,
            c,
        );
    }
    // Aprons along the sides and a stretcher low down the middle.
    for z in [-lz, lz] {
        let c = wood(rng);
        m.abox(
            Vec3::new(-lx, y1 - top_t - 0.11, z - 0.02),
            Vec3::new(lx, y1 - top_t - 0.03, z + 0.02),
            CH,
            0,
            c,
        );
    }
    let c = wood(rng);
    m.abox(
        Vec3::new(-lx, y0 + 0.14, -0.03),
        Vec3::new(lx, y0 + 0.2, 0.03),
        CH,
        0,
        c,
    );
    for x in [-lx, lx] {
        let c = wood(rng);
        m.abox(
            Vec3::new(x - 0.025, y0 + 0.14, -lz),
            Vec3::new(x + 0.025, y0 + 0.2, lz),
            CH,
            2,
            c,
        );
    }
}

fn bench(m: &mut Mb, h: Vec3, rng: &mut Rng) {
    let seat_t = 0.045;
    let (y0, y1) = (-h.y, h.y);
    let n = ((2.0 * h.z / 0.14).round() as usize).clamp(1, 3);
    planks(m, h.x, h.z, y1 - seat_t, y1, n, rng);
    let ex = h.x - 0.14;
    for x in [-ex, ex] {
        // A slab trestle, a notch cut from its foot, a cleat under the seat.
        let c = wood(rng);
        let foot = (h.z - 0.01).min(0.2);
        for sz in [-1.0, 1.0] {
            m.abox(
                Vec3::new(x - 0.025, y0, sz * foot - if sz < 0.0 { 0.0 } else { 0.06 }),
                Vec3::new(
                    x + 0.025,
                    y1 - seat_t,
                    sz * foot + if sz < 0.0 { 0.06 } else { 0.0 },
                ),
                CH,
                1,
                c,
            );
        }
        m.abox(
            Vec3::new(x - 0.025, y0 + 0.12, -foot),
            Vec3::new(x + 0.025, y1 - seat_t, foot),
            CH,
            1,
            c,
        );
        let c = wood(rng);
        m.abox(
            Vec3::new(x - 0.035, y1 - seat_t - 0.035, -h.z + 0.02),
            Vec3::new(x + 0.035, y1 - seat_t, h.z - 0.02),
            CH,
            2,
            c,
        );
    }
    let c = wood(rng);
    m.abox(
        Vec3::new(-ex, y0 + 0.16, -0.025),
        Vec3::new(ex, y0 + 0.22, 0.025),
        CH,
        0,
        c,
    );
}

fn bed(m: &mut Mb, h: Vec3, rng: &mut Rng) {
    let (y0, y1) = (-h.y, h.y);
    let post = 0.09;
    let rail = (2.0 * h.y * 0.45).clamp(0.08, 0.16);
    // Posts: the head's rise to a head board, the foot's a little over the frame.
    for (x, top) in [(-h.x, y1 + 0.55), (h.x, y1 + 0.12)] {
        for z in [-h.z, h.z] {
            let c = wood(rng);
            let (ax, az) = (x - x.signum() * post * 0.5, z - z.signum() * post * 0.5);
            m.abox(
                Vec3::new(ax - post * 0.5, y0, az - post * 0.5),
                Vec3::new(ax + post * 0.5, top, az + post * 0.5),
                CH * 1.5,
                1,
                c,
            );
        }
    }
    // The head board: three boards between the head posts.
    for k in 0..3 {
        let c = wood(rng);
        let y = y1 + 0.04 + k as f32 * 0.15;
        m.abox(
            Vec3::new(-h.x + 0.015, y, -h.z + post),
            Vec3::new(-h.x + 0.055, y + 0.135, h.z - post),
            CH,
            2,
            c,
        );
    }
    // Rails round the frame and slats across it.
    for z in [-h.z + 0.02, h.z - 0.02] {
        let c = wood(rng);
        m.abox(
            Vec3::new(-h.x + post, y1 - rail, z - 0.02),
            Vec3::new(h.x - post, y1, z + 0.02),
            CH,
            0,
            c,
        );
    }
    for x in [-h.x + 0.02 + post * 0.5, h.x - 0.02 - post * 0.5] {
        let c = wood(rng);
        m.abox(
            Vec3::new(x - 0.02, y1 - rail, -h.z + post),
            Vec3::new(x + 0.02, y1, h.z - post),
            CH,
            2,
            c,
        );
    }
    let slats = ((2.0 * h.x / 0.22) as usize).max(4);
    for k in 0..slats {
        let x = -h.x + post + (k as f32 + 0.5) * (2.0 * (h.x - post)) / slats as f32;
        let c = wood(rng) * 0.9;
        m.abox(
            Vec3::new(x - 0.045, y1 - 0.035, -h.z + 0.04),
            Vec3::new(x + 0.045, y1 - 0.01, h.z - 0.04),
            CH,
            2,
            c,
        );
    }
}

fn counter(m: &mut Mb, h: Vec3, rng: &mut Rng) {
    let (y0, y1) = (-h.y, h.y);
    // The body, a little inside the box: the panels and frame stand on it.
    let c = wood(rng) * 0.7;
    m.abox(
        Vec3::new(-h.x + 0.04, y0, -h.z + 0.04),
        Vec3::new(h.x - 0.04, y1 - 0.04, h.z - 0.04),
        0.0,
        1,
        c,
    );
    planks(m, h.x, h.z, y1 - 0.045, y1, 2, rng);
    // On each long side: a kick board, a rail under the top, posts, and boards in between.
    for sz in [-1.0f32, 1.0] {
        let z = sz * (h.z - 0.03);
        let kick = wood(rng) * 0.6;
        m.abox(
            Vec3::new(-h.x + 0.02, y0, z - 0.012),
            Vec3::new(h.x - 0.02, y0 + 0.12, z + 0.012),
            CH,
            0,
            kick,
        );
        let c = wood(rng);
        m.abox(
            Vec3::new(-h.x + 0.02, y1 - 0.15, z - 0.015),
            Vec3::new(h.x - 0.02, y1 - 0.045, z + 0.015),
            CH,
            0,
            c,
        );
        let bays = ((2.0 * h.x / 0.75).round() as usize).max(1);
        let bw = 2.0 * (h.x - 0.02) / bays as f32;
        for k in 0..=bays {
            let x = -h.x + 0.02 + k as f32 * bw;
            let c = wood(rng);
            m.abox(
                Vec3::new(x - 0.035, y0 + 0.12, z - 0.016),
                Vec3::new(x + 0.035, y1 - 0.15, z + 0.016),
                CH,
                1,
                c,
            );
        }
        for k in 0..bays {
            let x0 = -h.x + 0.02 + k as f32 * bw + 0.035;
            let boards = ((bw - 0.07) / 0.11).round().max(2.0) as usize;
            let w = (bw - 0.07) / boards as f32;
            for j in 0..boards {
                let c = wood(rng) * 0.92;
                m.abox(
                    Vec3::new(x0 + j as f32 * w + 0.002, y0 + 0.12, z - 0.008),
                    Vec3::new(x0 + (j + 1) as f32 * w - 0.002, y1 - 0.15, z + 0.008),
                    0.003,
                    1,
                    c,
                );
            }
        }
    }
    // The ends: a post at each corner, boards between.
    for sx in [-1.0f32, 1.0] {
        let x = sx * (h.x - 0.03);
        let c = wood(rng);
        m.abox(
            Vec3::new(x - 0.016, y0 + 0.12, -h.z + 0.03),
            Vec3::new(x + 0.016, y1 - 0.045, h.z - 0.03),
            CH,
            2,
            c,
        );
    }
}

fn chest(m: &mut Mb, h: Vec3, rng: &mut Rng) {
    let (y0, y1) = (-h.y, h.y);
    let lid = (2.0 * h.y * 0.25).clamp(0.08, 0.16);
    // Body boards, front and back running along the length; the lid a little proud.
    let rows = ((2.0 * h.y - lid) / 0.12).round().max(2.0) as usize;
    let bh = (2.0 * h.y - lid) / rows as f32;
    for k in 0..rows {
        let (a, b) = (y0 + k as f32 * bh, y0 + (k + 1) as f32 * bh);
        let c = wood(rng);
        m.abox(
            Vec3::new(-h.x + 0.02, a + 0.002, -h.z + 0.02),
            Vec3::new(h.x - 0.02, b - 0.002, h.z - 0.02),
            CH,
            0,
            c,
        );
    }
    let c = wood(rng);
    m.abox(
        Vec3::new(-h.x, y1 - lid, -h.z),
        Vec3::new(h.x, y1, h.z),
        CH * 2.0,
        0,
        c,
    );
    // Iron: bands over the lid and down the front and back, corner angles, a hasp.
    for x in [-h.x * 0.55, h.x * 0.55] {
        m.abox(
            Vec3::new(x - 0.025, y0 + 0.02, -h.z - 0.006),
            Vec3::new(x + 0.025, y1 + 0.006, h.z + 0.006),
            0.002,
            1,
            iron(),
        );
    }
    for x in [-h.x - 0.004, h.x - 0.026] {
        for z in [-h.z - 0.004, h.z - 0.026] {
            m.abox(
                Vec3::new(x, y0 + 0.01, z),
                Vec3::new(x + 0.03, y1 - lid, z + 0.03),
                0.002,
                1,
                iron(),
            );
        }
    }
    m.abox(
        Vec3::new(-0.035, y1 - lid - 0.09, h.z),
        Vec3::new(0.035, y1 - lid * 0.3, h.z + 0.012),
        0.002,
        1,
        iron(),
    );
}

/// The barrel's staves, lid and hoops: `len` long along `axis` from `base`, radius `r`.
fn staves(m: &mut Mb, base: Vec3, axis: Vec3, len: f32, r: f32, rng: &mut Rng) {
    let n = 18;
    let bulge = |t: f32| r * (0.86 + 0.14 * (PI * t).sin());
    let side = if axis.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
    let u = axis.cross(side).normalize();
    let v = axis.cross(u);
    let rows = 6;
    for s in 0..n {
        let (a0, a1) = (
            s as f32 / n as f32 * TAU,
            (s as f32 + 0.96) / n as f32 * TAU,
        );
        let c = wood(rng);
        for k in 0..rows {
            let (t0, t1) = (k as f32 / rows as f32, (k + 1) as f32 / rows as f32);
            let q =
                |a: f32, t: f32| base + axis * (t * len) + (u * a.cos() + v * a.sin()) * bulge(t);
            let mid = (a0 + a1) * 0.5;
            m.face(
                &[q(a0, t0), q(a1, t0), q(a1, t1), q(a0, t1)],
                u * mid.cos() + v * mid.sin(),
                axis,
                u,
                c,
            );
        }
    }
    for end in [0.0f32, 1.0] {
        let lid_r = bulge(end) * 0.93;
        let flip = if end > 0.5 { axis } else { -axis };
        m.lathe_axis(
            base + axis * (end * len),
            flip,
            &[
                Vec2::new(bulge(end), 0.0),
                Vec2::new(lid_r, 0.0),
                Vec2::new(lid_r, -0.025),
                Vec2::new(0.0, -0.025),
            ],
            n,
            wood(rng) * 0.85,
            0.0,
        );
    }
    for t in [0.08, 0.28, 0.72, 0.92] {
        let rr = bulge(t) + 0.004;
        m.lathe_axis(
            base + axis * (t * len),
            axis,
            &[
                Vec2::new(rr, -0.022),
                Vec2::new(rr + 0.004, -0.018),
                Vec2::new(rr + 0.004, 0.018),
                Vec2::new(rr, 0.022),
            ],
            n * 2,
            iron(),
            0.0,
        );
    }
}

fn barrel(m: &mut Mb, h: Vec3, rng: &mut Rng) {
    if h.y >= h.x * 0.9 {
        let r = h.x.min(h.z);
        staves(m, Vec3::new(0.0, -h.y, 0.0), Vec3::Y, 2.0 * h.y, r, rng);
        return;
    }
    // Lying along X on a cradle of two chocks.
    let r = (h.z.min(h.y) - 0.02).max(0.1);
    let cy = h.y - r;
    staves(m, Vec3::new(-h.x, cy, 0.0), Vec3::X, 2.0 * h.x, r, rng);
    for x in [-h.x * 0.6, h.x * 0.6] {
        let c = wood(rng) * 0.8;
        m.abox(
            Vec3::new(x - 0.05, -h.y, -h.z),
            Vec3::new(x + 0.05, (cy - r * 0.6).max(-h.y + 0.06), h.z),
            CH,
            2,
            c,
        );
    }
}

fn stool(m: &mut Mb, h: Vec3, rng: &mut Rng) {
    let r = h.x.min(h.z);
    let seat_t = 0.04;
    let c = wood(rng);
    m.lathe(
        Vec3::new(0.0, h.y - seat_t, 0.0),
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(r * 0.95, 0.0),
            Vec2::new(r, seat_t * 0.5),
            Vec2::new(r * 0.97, seat_t),
            Vec2::new(0.0, seat_t),
        ],
        16,
        c,
        0.0,
    );
    for k in 0..3 {
        let a = k as f32 / 3.0 * TAU + 0.3;
        let top = Vec3::new(a.cos() * r * 0.5, h.y - seat_t, a.sin() * r * 0.5);
        let foot = Vec3::new(a.cos() * r * 0.95, -h.y, a.sin() * r * 0.95);
        let d = (top - foot).normalize();
        let c = wood(rng);
        m.lathe_axis(
            foot,
            d,
            &[
                Vec2::new(0.0, 0.0),
                Vec2::new(0.02, 0.0),
                Vec2::new(0.024, (top - foot).length() * 0.6),
                Vec2::new(0.02, (top - foot).length()),
                Vec2::new(0.0, (top - foot).length()),
            ],
            8,
            c,
            0.0,
        );
    }
}

fn crate_box(m: &mut Mb, h: Vec3, rng: &mut Rng) {
    // Slats round the four sides and the top, a gap between each, battens at the corners.
    let slat = 0.11;
    let rows = ((2.0 * h.y / slat).round() as usize).max(2);
    let sh = 2.0 * h.y / rows as f32;
    for k in 0..rows {
        let (a, b) = (
            -h.y + k as f32 * sh + 0.006,
            -h.y + (k + 1) as f32 * sh - 0.006,
        );
        let c = wood(rng) * 0.95;
        m.abox(
            Vec3::new(-h.x + 0.02, a, -h.z + 0.02),
            Vec3::new(h.x - 0.02, b, h.z - 0.02),
            0.003,
            0,
            c,
        );
    }
    planks(m, h.x - 0.02, h.z - 0.02, h.y - 0.02, h.y, 3, rng);
    for x in [-h.x, h.x - 0.045] {
        for z in [-h.z, h.z - 0.045] {
            let c = wood(rng) * 0.8;
            m.abox(
                Vec3::new(x, -h.y, z),
                Vec3::new(x + 0.045, h.y, z + 0.045),
                CH,
                1,
                c,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_say_the_kind() {
        assert_eq!(Kind::from_name("tavern ale barrel"), Some(Kind::Barrel));
        assert_eq!(Kind::from_name("halfbell bunk"), Some(Kind::Bed));
        assert_eq!(Kind::from_name("halfbell keeper's cot"), Some(Kind::Bed));
        assert_eq!(Kind::from_name("tavern bar"), Some(Kind::Counter));
        assert_eq!(Kind::from_name("tavern kitchen table"), Some(Kind::Table));
        assert_eq!(Kind::from_name("westend smithy bench"), Some(Kind::Bench));
        assert_eq!(Kind::from_name("halfbell guard stool"), Some(Kind::Stool));
        assert_eq!(Kind::from_name("mill stone stage"), None);
        assert_eq!(Kind::from_name("tavern bar top"), Some(Kind::Counter));
    }

    /// Every kind builds a sound mesh that stays near its box (posts and head boards may rise
    /// over a bed's).
    #[test]
    fn every_piece_fits_its_box() {
        let boxes = [
            Vec3::new(1.6, 0.76, 0.84),
            Vec3::new(0.3, 0.45, 1.5),
            Vec3::new(1.0, 0.3, 2.0),
            Vec3::new(0.5, 1.05, 3.6),
            Vec3::new(0.7, 0.5, 0.5),
            Vec3::new(0.4, 0.8, 0.6),
            Vec3::new(1.2, 0.6, 0.6),
            Vec3::new(0.36, 0.45, 0.36),
        ];
        let kinds = [
            Kind::Table,
            Kind::Bench,
            Kind::Bed,
            Kind::Counter,
            Kind::Chest,
            Kind::Barrel,
            Kind::Barrel,
            Kind::Stool,
        ];
        for (kind, size) in kinds.into_iter().zip(boxes) {
            let m = mesh(kind, size, 3);
            assert!(m.indices.len() >= 36, "{kind:?}");
            assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
            let slack = Vec3::new(0.03, if kind == Kind::Bed { 0.6 } else { 0.03 }, 0.03);
            for v in &m.vertices {
                let p = Vec3::from(v.position);
                let n = Vec3::from(v.normal);
                assert!(p.is_finite() && (n.length() - 1.0).abs() < 1e-3, "{kind:?}");
                assert!(
                    (p.abs() - size * 0.5 - slack).max_element() <= 0.0,
                    "{kind:?} {size} reaches {p}"
                );
            }
        }
    }
}
