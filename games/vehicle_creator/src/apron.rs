//! The apron's concrete as it is really laid: square slabs poured in lanes, each a shade off
//! its neighbours, a few patched with newer, paler concrete, sealed joints between them,
//! hairline cracks, dirt gathered along the joints, tyre rubber down the lead-in to the runway
//! and oil dripped where craft stand. The tones ride in the vertex colours over the concrete
//! material's own texture; the joints and cracks are thin dark strips laid just above it.

use crate::country::{fbm, hash, noise, smoothstep};
use engine::prelude::*;
use engine::render::{Mesh, Vertex};

/// Slab side, m (airfield slabs run 5 to 7.5 m).
pub const PANEL_M: f32 = 6.25;
/// Sealed joint width, m.
const JOINT_W: f32 = 0.04;
/// Hairline crack width, m.
const CRACK_W: f32 = 0.014;
/// Where vertices fall across a slab (share of its side): close by the joints, so the dirt
/// in them stays a thin band.
const STEPS: [f32; 9] = [0.0, 0.025, 0.08, 0.3, 0.5, 0.7, 0.92, 0.975, 1.0];

/// A paved area laid in slabs: centre, half size, height and a seed for its tones.
#[derive(Clone, Copy, Debug)]
pub struct Paving {
    pub center: Vec2,
    pub half: Vec2,
    pub y: f32,
    pub seed: u32,
}

/// The tone of slab (`ix`, `iz`): RGB multipliers. Lanes (poured along Z) differ a little;
/// one slab in fifteen is a patch of newer, paler, cooler concrete, one in twenty stained.
pub fn slab_tone(ix: i32, iz: i32, seed: u32) -> Vec3 {
    let lane = 0.05 * (hash(ix, 0, seed + 3) - 0.5);
    let own = 0.1 * (hash(ix, iz, seed) - 0.5);
    let t = 0.97 + lane + own;
    if hash(ix, iz, seed + 1) < 0.065 {
        Vec3::new(1.07, 1.075, 1.09)
    } else if hash(ix, iz, seed + 2) < 0.05 {
        Vec3::new(0.86, 0.84, 0.81)
    } else {
        // Warm and cool by a hair.
        let warm = 0.015 * (hash(ix, iz, seed + 4) - 0.5);
        Vec3::new(t + warm, t, t - warm)
    }
}

/// Dirt and wear at a point (a multiplier, about 0.6..1.05): large soft mottling, dirt
/// along the joints (`edge_m` from the nearest one), tyre rubber down the lead-in to the
/// runway and the road to the pad (x near 0), and oil where craft stand round the origin.
pub fn grime(x: f32, z: f32, edge_m: f32, seed: u32) -> f32 {
    let mut m = 0.95 + 0.1 * fbm(x / 18.0, z / 18.0, 3, seed);
    m *= 1.0 - 0.13 * (1.0 - smoothstep(0.0, 0.3, edge_m));
    // Rubber: the nose wheel on the line, main gears either side (a light jet's 3 m track
    // and an airliner's 7 m), patchy along the way.
    if (-102.0..=30.0).contains(&z) || z >= 98.0 {
        let patchy = 0.55 + 0.45 * noise(x / 2.0, z / 9.0, seed + 11);
        let mut r = 0.0f32;
        for (track, k) in [(0.0, 0.28), (1.6, 0.2), (3.6, 0.17)] {
            let d = (x.abs() - track) / 0.7;
            r = r.max(k * (-d * d).exp());
        }
        m *= 1.0 - r * patchy;
    }
    // Oil: dark blots on the stand, thinning out with distance.
    let near = 1.0 - smoothstep(9.0, 26.0, Vec2::new(x, z).length());
    let blots = smoothstep(0.6, 0.78, fbm(x / 2.2 + 31.0, z / 2.2, 3, seed + 7));
    m *= 1.0 - 0.32 * blots * near;
    m
}

/// The slabs of `p` as one mesh (vertex colours carry the tones) and its joints and cracks
/// as another, drawn in a dark sealant just above.
pub fn build(p: Paving) -> (Mesh, Mesh) {
    let (mut v, mut i) = (Vec::new(), Vec::new());
    let (mut jv, mut ji) = (Vec::new(), Vec::new());
    let min = p.center - p.half;
    let nx = ((p.half.x * 2.0) / PANEL_M).round().max(1.0) as i32;
    let nz = ((p.half.y * 2.0) / PANEL_M).round().max(1.0) as i32;
    let size = Vec2::new(p.half.x * 2.0 / nx as f32, p.half.y * 2.0 / nz as f32);
    let n = STEPS.len() as u32;
    for iz in 0..nz {
        for ix in 0..nx {
            let corner = min + Vec2::new(ix as f32, iz as f32) * size;
            let tone = slab_tone(ix, iz, p.seed);
            let base = v.len() as u32;
            for sz in STEPS {
                for sx in STEPS {
                    let q = corner + Vec2::new(sx, sz) * size;
                    let edge = (sx.min(1.0 - sx) * size.x).min(sz.min(1.0 - sz) * size.y);
                    let g = grime(q.x, q.y, edge, p.seed);
                    let c = tone * g;
                    v.push(
                        Vertex::new(Vec3::new(q.x, p.y, q.y), Vec3::Y, q)
                            .with_color(Vec4::new(c.x, c.y, c.z, 1.0)),
                    );
                }
            }
            for a in 0..n - 1 {
                for b in 0..n - 1 {
                    let k = base + a * n + b;
                    up_quad(&mut i, k, k + 1, k + n, k + n + 1);
                }
            }
            // One slab in ten has cracked: a jagged line from one edge across it.
            if hash(ix, iz, p.seed + 5) < 0.1 {
                let h = |s: u32| hash(ix, iz, p.seed + s);
                let from = corner + Vec2::new(h(6), 0.0) * size;
                let to = corner + Vec2::new(h(8), 1.0) * size;
                let mut pts = vec![from];
                for k in 1..6 {
                    let t = k as f32 / 6.0;
                    let jag = (h(20 + k) - 0.5) * 0.5;
                    pts.push(from.lerp(to, t) + Vec2::new(jag, 0.0));
                }
                pts.push(to);
                if h(9) < 0.5 {
                    // Some run across the other way.
                    let c = corner + size * 0.5;
                    for q in &mut pts {
                        let d = *q - c;
                        *q = c + Vec2::new(d.y * size.x / size.y, d.x * size.y / size.x);
                    }
                }
                for w in pts.windows(2) {
                    strip(&mut jv, &mut ji, w[0], w[1], CRACK_W, p.y + 0.0006);
                }
            }
        }
    }
    // Joints: every slab edge across the whole area.
    let y = p.y + 0.0008;
    for ix in 0..=nx {
        let x = min.x + ix as f32 * size.x;
        strip(
            &mut jv,
            &mut ji,
            Vec2::new(x, min.y),
            Vec2::new(x, min.y + p.half.y * 2.0),
            JOINT_W,
            y,
        );
    }
    for iz in 0..=nz {
        let z = min.y + iz as f32 * size.y;
        strip(
            &mut jv,
            &mut ji,
            Vec2::new(min.x, z),
            Vec2::new(min.x + p.half.x * 2.0, z),
            JOINT_W,
            y,
        );
    }
    (Mesh::new(v, i), Mesh::new(jv, ji))
}

/// Two triangles over a grid cell, facing up: `a` and `b` along +X, `c` and `d` the next
/// row along +Z.
fn up_quad(i: &mut Vec<u32>, a: u32, b: u32, c: u32, d: u32) {
    i.extend([a, c, b, b, c, d]);
}

/// A flat strip `w` wide from `a` to `b` at height `y`, facing up.
fn strip(v: &mut Vec<Vertex>, i: &mut Vec<u32>, a: Vec2, b: Vec2, w: f32, y: f32) {
    let d = (b - a).normalize_or(Vec2::X);
    let side = Vec2::new(-d.y, d.x) * (w * 0.5);
    let base = v.len() as u32;
    for q in [a - side, a + side, b - side, b + side] {
        v.push(Vertex::new(Vec3::new(q.x, y, q.y), Vec3::Y, q));
    }
    // Wind it to face up whichever way it runs.
    let p = |k: u32| Vec3::from(v[k as usize].position);
    let n = (p(base + 1) - p(base)).cross(p(base + 2) - p(base));
    if n.y >= 0.0 {
        i.extend([base, base + 1, base + 2, base + 1, base + 3, base + 2]);
    } else {
        i.extend([base, base + 2, base + 1, base + 1, base + 2, base + 3]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slabs_and_joints_face_up_and_tones_stay_sane() {
        let (slabs, joints) = build(Paving {
            center: Vec2::ZERO,
            half: Vec2::splat(25.0),
            y: 0.004,
            seed: 1,
        });
        for mesh in [&slabs, &joints] {
            let v = &mesh.vertices;
            for t in mesh.indices.chunks(3) {
                let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(v[t[k] as usize].position));
                let n = (b - a).cross(c - a);
                assert!(n.y > 0.0, "a triangle faces down: {a} {b} {c}");
            }
        }
        for x in [-90.0f32, -3.0, 0.0, 1.6, 12.0] {
            for z in [-60.0f32, -1.0, 0.0, 40.0] {
                let g = grime(x, z, 2.0, 1);
                assert!((0.45..=1.1).contains(&g), "grime {g} at {x},{z}");
            }
        }
        // Rubber darkens the nose wheel's line on the lead-in, not the open slabs beside it.
        let on = (0..20)
            .map(|k| grime(0.0, -40.0 - k as f32, 3.0, 1))
            .sum::<f32>();
        let off = (0..20)
            .map(|k| grime(11.0, -40.0 - k as f32, 3.0, 1))
            .sum::<f32>();
        assert!(on < off, "rubber {on} vs open {off}");
    }
}
