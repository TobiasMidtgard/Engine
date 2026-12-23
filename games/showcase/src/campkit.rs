//! What a camp in the open is made of, for games' bandits, robbers and travellers: a fire pit
//! ringed with stones over its ash and charred ends, a pole tripod with a pot hung over it,
//! rolled bedrolls, and the diggers' tools (a spade stuck in the earth, a pick lying by).
//!
//! Pieces go into an [`outbuilding::Kit`](crate::outbuilding::Kit) like the room and yard
//! pieces, each in its own frame on the ground at y = 0. The game keeps any colliders.

use std::f32::consts::TAU;

use engine::core::math::Rng;
use engine::prelude::*;

use crate::outbuilding::Kit;
use crate::village::Part;

/// Field stones: grey, some buff, sooted on the inside of a fire ring.
const STONE: Vec3 = Vec3::new(0.56, 0.54, 0.5);
/// Wood ash, grey-white, and the black of charcoal.
const ASH: Vec3 = Vec3::new(0.42, 0.4, 0.38);
const CHAR: Vec3 = Vec3::new(0.09, 0.08, 0.07);
/// Cut poles, bark on, and a tool's worn ash haft.
const POLE: Vec3 = Vec3::new(0.36, 0.28, 0.2);
const HAFT: Vec3 = Vec3::new(0.58, 0.46, 0.32);
/// Old iron on a tool.
const IRON: Vec3 = Vec3::new(0.5, 0.48, 0.45);
/// Cut turf, grass side up.
const TURF: Vec3 = Vec3::new(0.16, 0.24, 0.08);
/// Hemp cord.
const CORD: Vec3 = Vec3::new(0.55, 0.47, 0.33);

/// A fire pit `r` round on y = 0: a ring of field stones sooted inside, a low bed of ash and
/// charcoal, half-burnt sticks fallen in toward the middle.
pub fn fire_pit(k: &mut Kit, r: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0xf19e_0000);
    let stones = ((TAU * r) / 0.24) as usize;
    {
        let m = k.get(Part::Stone);
        for i in 0..stones {
            let a = (i as f32 + rng.range(-0.2, 0.2)) / stones as f32 * TAU;
            let s = rng.range(0.1, 0.15);
            let c = Vec3::new(a.cos() * r, s * 0.45, a.sin() * r);
            let tint = STONE * rng.range(0.78, 1.08);
            m.blob(
                c,
                Vec3::new(s * rng.range(0.9, 1.3), s * 0.75, s),
                tint,
                seed.wrapping_add(i as u64 * 7),
            );
        }
        // The ash bed, mounded low in the middle.
        m.lathe(
            Vec3::ZERO,
            &[
                Vec2::new(0.0, 0.0),
                Vec2::new(r * 0.95, 0.0),
                Vec2::new(r * 0.8, 0.025),
                Vec2::new(r * 0.4, 0.05),
                Vec2::new(0.0, 0.055),
            ],
            18,
            ASH * 0.7,
            0.0,
        );
    }
    // Charred sticks fallen in, black where they burnt.
    let wood = k.get(Part::Timber);
    for i in 0..6 {
        let a = i as f32 / 6.0 * TAU + rng.range(-0.3, 0.3);
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let a0 = out * r * rng.range(0.85, 1.1) + Vec3::Y * 0.1;
        let a1 = out * r * rng.range(0.05, 0.25) + Vec3::Y * 0.05;
        let rr = rng.range(0.022, 0.035);
        wood.sweep(
            &[a0, (a0 + a1) * 0.5, a1],
            &|t| rr * (1.0 - 0.4 * t),
            7,
            CHAR * 1.4,
            true,
        );
    }
}

/// A tripod of three cut poles `h` high over y = 0, lashed at the top, a chain down to an iron
/// pot `r` round hanging `drop` below the lashing.
pub fn tripod_pot(k: &mut Kit, h: f32, r: f32, drop: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x7219_0000);
    let apex = Vec3::new(0.0, h, 0.0);
    let spread = h * 0.5;
    {
        let wood = k.get(Part::Timber);
        for i in 0..3 {
            let a = i as f32 / 3.0 * TAU + rng.range(-0.15, 0.15);
            let foot = Vec3::new(a.cos() * spread, 0.0, a.sin() * spread);
            // Each pole runs a little past the lashing.
            let dir = (apex - foot).normalize();
            let top = apex + dir * 0.18;
            let rr = rng.range(0.028, 0.034);
            wood.sweep(
                &[foot - Vec3::Y * 0.05, (foot + top) * 0.5, top],
                &|t| rr * (1.0 - 0.3 * t),
                7,
                POLE * rng.range(0.9, 1.08),
                true,
            );
        }
        // The lashing: a few turns of cord.
        for n in 0..3 {
            let y = h - 0.03 + n as f32 * 0.025;
            let ring: Vec<Vec3> = (0..=10)
                .map(|i| {
                    let a = i as f32 / 10.0 * TAU;
                    Vec3::new(a.cos() * 0.05, y, a.sin() * 0.05)
                })
                .collect();
            wood.sweep(&ring, &|_| 0.008, 5, CORD, false);
        }
    }
    // The chain: links down to the pot's hook.
    let iron = k.get(Part::Iron);
    let links = ((drop - r * 1.2) / 0.045).max(1.0) as usize;
    for i in 0..links {
        let c = apex - Vec3::Y * (0.03 + i as f32 * 0.045);
        let turn = if i % 2 == 0 { Vec3::X } else { Vec3::Z };
        let ring: Vec<Vec3> = (0..=8)
            .map(|j| {
                let a = j as f32 / 8.0 * TAU;
                c + turn * a.cos() * 0.012 + Vec3::Y * a.sin() * 0.024
            })
            .collect();
        iron.sweep(&ring, &|_| 0.004, 4, IRON * 0.6, false);
    }
    let hook = apex - Vec3::Y * (0.03 + links as f32 * 0.045);
    k.place(crate::outbuilding::at(hook, 0.0), |k| {
        crate::roomkit::cauldron(k, r, (hook.y - (apex.y - drop)).max(r * 1.2))
    });
}

/// A bedroll lying along X on y = 0, `len` long and `r` round: a blanket rolled up, its
/// layers showing at the ends, tied round with two cords.
pub fn bedroll(k: &mut Kit, len: f32, r: f32, col: Vec3, seed: u64) {
    let mut rng = Rng::new(seed ^ 0xbed0_0000);
    let wool = col * rng.range(0.9, 1.05);
    let m = k.get(Part::Plaster);
    let base = Vec3::new(-len * 0.5, r * 0.92, 0.0);
    let start = m.mesh.vertices.len();
    // Squashed a little where it lies.
    m.lathe_axis(
        base,
        Vec3::X,
        &[
            Vec2::new(0.0, 0.0),
            Vec2::new(r * 0.35, 0.0),
            Vec2::new(r * 0.4, 0.004),
            Vec2::new(r * 0.65, 0.002),
            Vec2::new(r * 0.7, 0.006),
            Vec2::new(r * 0.95, 0.004),
            Vec2::new(r, 0.03),
            Vec2::new(r * 1.02, len * 0.5),
            Vec2::new(r, len - 0.03),
            Vec2::new(r * 0.95, len - 0.004),
            Vec2::new(r * 0.7, len - 0.006),
            Vec2::new(r * 0.65, len - 0.002),
            Vec2::new(r * 0.4, len - 0.004),
            Vec2::new(r * 0.35, len),
            Vec2::new(0.0, len),
        ],
        14,
        wool,
        rng.range(0.0, TAU),
    );
    for v in &mut m.mesh.vertices[start..] {
        if v.position[1] < r * 0.5 {
            v.position[1] = v.position[1] * 0.7 + r * 0.15;
        }
    }
    // The ties.
    let cord = k.get(Part::Timber);
    for x in [-len * 0.28, len * 0.28] {
        let ring: Vec<Vec3> = (0..=14)
            .map(|i| {
                let a = i as f32 / 14.0 * TAU;
                Vec3::new(x, r * 0.92 + a.sin() * r * 1.03, a.cos() * r * 1.03)
            })
            .collect();
        cord.sweep(&ring, &|_| 0.007, 5, CORD * 0.8, false);
    }
}

/// A spade stuck in the earth at the origin, leaning `lean` radians toward +Z: an iron blade
/// half in the ground, a long ash shaft and a D handle at the top.
pub fn spade(k: &mut Kit, lean: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x5bad_0000);
    let up = Vec3::new(0.0, lean.cos(), lean.sin());
    let side = Vec3::X;
    let face = up.cross(side).normalize();
    {
        let iron = k.get(Part::Iron);
        // The blade, its lower half in the earth, and the socket up the shaft.
        iron.cbox(
            up * 0.02,
            [side, up, face],
            Vec3::new(0.09, 0.14, 0.004),
            0.003,
            IRON * rng.range(0.85, 1.05),
            0,
        );
        iron.cbox(
            up * 0.17,
            [side, up, face],
            Vec3::new(0.1, 0.012, 0.012),
            0.004,
            IRON * 0.8,
            0,
        );
        iron.sweep(
            &[up * 0.16, up * 0.3],
            &|t| 0.024 - 0.006 * t,
            8,
            IRON * 0.75,
            true,
        );
    }
    let wood = k.get(Part::Timber);
    let top = up * 1.0;
    wood.sweep(&[up * 0.28, top], &|_| 0.017, 8, HAFT, true);
    // The D handle: two cheeks and a grip across.
    let (l, r) = (top + side * 0.06 + up * 0.13, top - side * 0.06 + up * 0.13);
    wood.sweep(
        &[top, top + side * 0.05 + up * 0.08, l],
        &|_| 0.012,
        6,
        HAFT,
        true,
    );
    wood.sweep(
        &[top, top - side * 0.05 + up * 0.08, r],
        &|_| 0.012,
        6,
        HAFT,
        true,
    );
    wood.sweep(&[l, r], &|_| 0.016, 8, HAFT * 0.9, true);
}

/// A pick lying on y = 0: its haft along X from the origin, the iron head across it at +X.
pub fn pick(k: &mut Kit, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x91c4_0000);
    let len = rng.range(0.8, 0.9);
    let wood = k.get(Part::Timber);
    wood.sweep(
        &[Vec3::new(0.0, 0.02, 0.0), Vec3::new(len, 0.03, 0.0)],
        &|t| 0.018 + 0.006 * t,
        8,
        HAFT * rng.range(0.9, 1.05),
        true,
    );
    // The head lies on its side: one point down in the grass, the other up.
    let iron = k.get(Part::Iron);
    let c = Vec3::new(len - 0.03, 0.035, 0.0);
    let path: Vec<Vec3> = (0..=10)
        .map(|i| {
            let t = i as f32 / 10.0 * 2.0 - 1.0;
            c + Vec3::new(-0.06 * t * t, 0.012 * (1.0 - t * t), t * 0.26)
        })
        .collect();
    iron.sweep(
        &path,
        &|t| 0.024 * (1.0 - (t * 2.0 - 1.0).abs()).sqrt().max(0.12),
        7,
        IRON,
        true,
    );
    iron.cbox(
        c,
        [Vec3::X, Vec3::Y, Vec3::Z],
        Vec3::new(0.03, 0.03, 0.035),
        0.006,
        IRON * 0.85,
        0,
    );
}

/// A heap of dug earth on y = 0, `w` across and `h` high, lumpy, sods of turf thrown on it.
pub fn spoil_heap(k: &mut Kit, w: f32, h: f32, seed: u64) {
    let mut rng = Rng::new(seed ^ 0x5011_0000);
    let earth = Vec3::new(0.2, 0.15, 0.1);
    let m = k.get(Part::Plaster);
    let start = m.mesh.vertices.len();
    let lumps = 7;
    for i in 0..lumps {
        let a = rng.range(0.0, TAU);
        let d = rng.range(0.0, w * 0.3);
        let s = rng.range(0.6, 0.85);
        let hy = h * (0.75 + 0.25 * s) * (1.0 - d / w);
        let c = Vec3::new(a.cos() * d, -hy * 0.3, a.sin() * d);
        m.blob(
            c,
            Vec3::new(w * 0.35 * s, hy, w * 0.3 * s),
            earth * rng.range(0.85, 1.1),
            seed.wrapping_add(i * 13),
        );
    }
    // Sods of turf cut off the top, thrown on grass side up or down.
    for i in 0..4u64 {
        let a = rng.range(0.0, TAU);
        let d = rng.range(0.1, w * 0.35);
        let c = Vec3::new(a.cos() * d, h * 0.55 * (1.0 - d / w), a.sin() * d);
        let col = if i % 2 == 0 { TURF } else { earth * 0.8 };
        m.blob(
            c,
            Vec3::new(0.16, 0.05, 0.12) * rng.range(0.8, 1.2),
            col * rng.range(0.9, 1.05),
            seed.wrapping_add(50 + i),
        );
    }
    // Flat underneath, where it sits on the ground.
    for v in &mut m.mesh.vertices[start..] {
        if v.position[1] < 0.0 {
            v.position[1] *= 0.1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Piece = Box<dyn FnOnce(&mut Kit)>;

    fn bounds(f: impl FnOnce(&mut Kit)) -> (Vec3, Vec3) {
        let mut k = Kit::new();
        f(&mut k);
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for (_, mesh) in k.finish() {
            for v in &mesh.vertices {
                let p = Vec3::from(v.position);
                assert!(p.is_finite() && Vec3::from(v.normal).is_finite());
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
        (lo, hi)
    }

    #[test]
    fn camp_pieces_stand_on_the_ground_where_they_were_put() {
        let pieces: [(&str, Piece); 5] = [
            ("fire pit", Box::new(|k| fire_pit(k, 0.6, 1))),
            ("tripod", Box::new(|k| tripod_pot(k, 1.3, 0.16, 0.75, 2))),
            (
                "bedroll",
                Box::new(|k| bedroll(k, 0.75, 0.13, Vec3::new(0.4, 0.3, 0.25), 3)),
            ),
            ("pick", Box::new(|k| pick(k, 4))),
            ("spoil heap", Box::new(|k| spoil_heap(k, 1.2, 0.4, 5))),
        ];
        for (name, f) in pieces {
            let (lo, hi) = bounds(f);
            // Poles go a little into the earth, nothing far under it or out of the camp.
            assert!(lo.y > -0.12, "{name}: {lo}");
            assert!(hi.y < 1.6, "{name}: {hi}");
            assert!(
                lo.x > -1.0 && hi.x < 1.0 && lo.z > -1.0 && hi.z < 1.0,
                "{name}: {lo} {hi}"
            );
        }
    }

    #[test]
    fn a_spade_stands_half_in_the_earth_with_its_handle_up() {
        let (lo, hi) = bounds(|k| spade(k, 0.25, 9));
        assert!(
            lo.y < -0.05 && lo.y > -0.2,
            "the blade is in the earth: {lo}"
        );
        assert!(hi.y > 1.0 && hi.y < 1.2, "{hi}");
        assert!(hi.z > 0.2, "it leans toward +Z: {hi}");
    }
}
