//! The root plate of a tree the wind threw over roots and all: the disc of soil its roots held,
//! tipped up on edge at the butt of the fallen trunk, raw earth and torn roots on the side away
//! from the trunk, the old forest floor (humus, moss) on the side the trunk grows from.
//!
//! Real plates of temperate trees are shallow and wide: 0.5-1 m deep and 2-5 m across, several
//! times the trunk's diameter, their rims ragged where roots tore out of the ground (Schaetzl et
//! al. 1989, "Tree uprooting: review of impacts on forest ecology", Vegetatio 79; Nicoll & Ray
//! 1996, "Adaptive growth of tree root systems in response to wind action and site
//! conditions").
//!
//! The mesh is a plate of radius about 1 m (scale it to the tree): its axis is +Y, the trunk's
//! direction, so a log's own frame places it. The forest-floor face is at +Y, the raw earth
//! bulges out toward −Y, roots stick out of the earth face and the rim.

use engine_core::math::{Rng, Vec2, Vec3};
use engine_render::Mesh;

use super::{MeshBuilder, rgb};

/// Points around the rim.
const AROUND: usize = 64;
/// Rings from the center out (relative radius).
const RINGS: [f32; 12] = [
    0.0, 0.1, 0.2, 0.32, 0.45, 0.58, 0.7, 0.8, 0.88, 0.94, 0.98, 1.0,
];

/// Forest floor on the plate's top: dark humus under old leaves, mossy in patches.
const HUMUS: [f32; 3] = [0.045, 0.031, 0.02];
const LEAVES: [f32; 3] = [0.065, 0.045, 0.026];
const MOSS: [f32; 3] = [0.04, 0.055, 0.022];
/// Raw earth on the torn side: brown mineral soil, darker in clods, paler where sandy.
const EARTH: [f32; 3] = [0.1, 0.068, 0.042];
const CLOD: [f32; 3] = [0.055, 0.04, 0.028];
const CLAY: [f32; 3] = [0.17, 0.12, 0.07];
const STONE: [f32; 3] = [0.2, 0.19, 0.17];
/// Torn roots: pale wood where the bark scraped off, grey-brown where it stayed, both caked
/// with soil.
const ROOT: [f32; 3] = [0.13, 0.095, 0.065];
const ROOT_BARK: [f32; 3] = [0.06, 0.045, 0.034];

/// Turn a plate's vertex colors (albedo) into tints over the renderer's forest soil maps
/// (`MaterialPreset::ForestSoil`), so the earth, litter and moss keep their colors and take the
/// maps' crumbs, pebbles and leaves.
pub fn over_soil(m: &mut Mesh) {
    let soil = engine_render::MaterialPreset::ForestSoil.mean_albedo();
    for v in &mut m.vertices {
        for (c, s) in v.color.iter_mut().zip(soil) {
            *c /= s;
        }
    }
}

/// Smooth normals over `range` of `b`'s vertices from the triangles from `tris` on (area
/// weighted, blended with each vertex's own), so a lumpy face shades as one surface.
fn smooth_normals(b: &mut MeshBuilder, range: std::ops::Range<usize>, tris: usize) {
    let mut acc = vec![Vec3::ZERO; range.len()];
    for t in b.indices[tris..].as_chunks::<3>().0 {
        let [i, j, k] = t.map(|i| i as usize);
        if !(range.contains(&i) && range.contains(&j) && range.contains(&k)) {
            continue;
        }
        let p = |i: usize| Vec3::from(b.vertices[i].position);
        let n = (p(j) - p(i)).cross(p(k) - p(i));
        for v in [i, j, k] {
            acc[v - range.start] += n;
        }
    }
    // Halfway to the face's own broad normal: the lumps shade, a fold cannot flip it.
    for (v, n) in range.clone().zip(acc) {
        if n.length_squared() > 1e-12 {
            let broad = Vec3::from(b.vertices[v].normal);
            b.vertices[v].normal = (n.normalize() + broad).normalize_or(broad).into();
        }
    }
}

/// A root plate about 1 m in radius, different for every `seed`.
pub fn root_plate(seed: u64) -> Mesh {
    let mut rng = Rng::new(seed ^ 0x700f_91a7);
    let mut b = MeshBuilder::new();
    // Ragged rim: broad lobes where big roots tore out further, and a crumbling edge.
    let phase: [f32; 3] = std::array::from_fn(|_| rng.range(0.0, std::f32::consts::TAU));
    let raw: Vec<f32> = (0..AROUND).map(|_| rng.range(-0.09, 0.09)).collect();
    let jag: Vec<f32> = (0..AROUND)
        .map(|k| 0.5 * raw[k] + 0.25 * (raw[(k + 1) % AROUND] + raw[(k + AROUND - 1) % AROUND]))
        .collect();
    let rim = |a: f32| {
        let k = ((a / std::f32::consts::TAU * AROUND as f32).round() as usize) % AROUND;
        1.0 + 0.08 * (2.0 * a + phase[0]).sin()
            + 0.07 * (4.0 * a + phase[1]).sin()
            + 0.05 * (9.0 * a + phase[2]).sin()
            + jag[k]
    };
    let bump = |x: f32, z: f32, salt: f32| {
        (x * 7.1 + salt).sin() * (z * 6.3 - salt * 0.7).cos() * 0.5
            + (x * 13.0 - z * 11.0 + salt * 2.0).sin() * 0.25
    };
    let angle = |k: usize| k as f32 / AROUND as f32 * std::f32::consts::TAU;
    // The forest floor face (+Y): lumpy with old litter, its edge rolled over where the soil
    // crumbled away, so the rim reads round, not cut out of a sheet.
    let top_y = |rho: f32, x: f32, z: f32| {
        0.13 - 0.06 * rho * rho - 0.14 * rho.powi(6)
            + 0.04 * bump(x * 1.7, z * 1.7, 1.0)
            + 0.018 * bump(x * 4.6, z * 4.6, 8.0)
    };
    // The raw earth face (−Y): bulging out in the middle where the roots were densest, in clods.
    // Always some way under the top, even at the rolled rim.
    let bottom_y = |rho: f32, x: f32, z: f32| {
        let raw = -0.12 - 0.26 * (1.0 - rho * rho)
            + 0.13 * bump(x, z, 4.0)
            + 0.06 * bump(x * 3.1, z * 3.1, 6.0);
        raw.min(top_y(rho, x, z) - 0.07)
    };
    let face = |b: &mut MeshBuilder, top: bool, rng: &mut Rng| {
        let first = b.vertices.len() as u32;
        let tris = b.indices.len();
        for (ri, &rho) in RINGS.iter().enumerate() {
            let count = if ri == 0 { 1 } else { AROUND };
            for k in 0..count {
                let a = angle(k);
                let r = rho * rim(a);
                let (x, z) = (r * a.cos(), r * a.sin());
                // (Only where the rings are far enough apart for lumps not to fold over.)
                let clump = if top || !(3..=7).contains(&ri) {
                    0.0
                } else {
                    rng.range(-0.04, 0.04)
                };
                let y = if top {
                    top_y(rho, x, z)
                } else {
                    bottom_y(rho, x, z) + clump
                };
                let color = if top {
                    // Old leaves over humus, moss in patches a hand to a foot across, each
                    // point its own shade; toward the rim the soil shows where it crumbled.
                    let leaves = (0.5 + bump(x * 2.6, z * 2.6, 3.0)).clamp(0.0, 1.0);
                    let moss = (bump(x * 1.5, z * 1.5, 7.0) - 0.15).clamp(0.0, 0.4) * 2.5;
                    let edge = (rho - 0.82).clamp(0.0, 0.18) / 0.18;
                    rgb(HUMUS, rng.range(0.8, 1.15))
                        .lerp(rgb(LEAVES, rng.range(0.85, 1.1)), leaves * 0.7)
                        .lerp(rgb(MOSS, rng.range(0.9, 1.2)), moss * 0.7)
                        .lerp(rgb(EARTH, 0.9), edge * 0.6)
                } else {
                    let c = (0.5 + bump(x * 1.4, z * 1.4, 2.0)).clamp(0.0, 1.0);
                    let earth = rgb(EARTH, rng.range(0.85, 1.12)).lerp(rgb(CLOD, 1.0), c * 0.7);
                    // Paler subsoil clay and stones the roots lifted out with it.
                    let clay = (bump(x * 2.3, z * 2.1, 5.0) - 0.25).clamp(0.0, 0.5) * 2.0;
                    if rng.chance(0.06) {
                        rgb(STONE, rng.range(0.8, 1.2))
                    } else {
                        earth.lerp(rgb(CLAY, 1.0), clay * 0.8)
                    }
                };
                // The face's broad normal, tilted outward toward the rim so its edge rounds
                // off in the light.
                let ny = if top { 1.0 } else { -1.0 };
                let n = Vec3::new(x * 0.35 * rho, ny, z * 0.35 * rho).normalize();
                b.vertex(Vec3::new(x, y, z), n, Vec2::new(x, z), color);
            }
        }
        // Fan to the first ring, then quads between rings. Seen from +Y, angles run
        // counter-clockwise from +X toward +Z, which is clockwise: wind each triangle so its
        // normal points out of its face.
        let ring = |ri: usize, k: usize| -> u32 {
            if ri == 0 {
                first
            } else {
                first + 1 + ((ri - 1) * AROUND + k % AROUND) as u32
            }
        };
        let tri = |b: &mut MeshBuilder, p: u32, q: u32, r: u32| {
            if top {
                b.tri(p, r, q);
            } else {
                b.tri(p, q, r);
            }
        };
        for k in 0..AROUND {
            tri(b, ring(0, 0), ring(1, k), ring(1, k + 1));
        }
        for ri in 1..RINGS.len() - 1 {
            for k in 0..AROUND {
                let (p, q) = (ring(ri, k), ring(ri, k + 1));
                let (r, s) = (ring(ri + 1, k), ring(ri + 1, k + 1));
                tri(b, p, r, s);
                tri(b, p, s, q);
            }
        }
        let end = b.vertices.len();
        smooth_normals(b, first as usize..end, tris);
    };
    face(&mut b, true, &mut rng);
    face(&mut b, false, &mut rng);
    // The edge between them: earth, bulging out a little at mid-depth.
    let first = b.vertices.len() as u32;
    for k in 0..=AROUND {
        let a = angle(k);
        let r = rim(a);
        let (c, s) = (a.cos(), a.sin());
        for (y_of, out, t) in [
            (top_y(1.0, r * c, r * s), 1.0, 0.0),
            (
                0.5 * (top_y(1.0, r * c, r * s) + bottom_y(1.0, r * c, r * s)),
                1.06 + rng.range(-0.03, 0.03),
                0.5,
            ),
            (bottom_y(1.0, r * c, r * s), 1.0, 1.0),
        ] {
            let p = Vec3::new(r * out * c, y_of, r * out * s);
            let color = rgb(HUMUS, 1.0).lerp(rgb(EARTH, rng.range(0.8, 1.05)), t);
            b.vertex(p, Vec3::new(c, 0.0, s), Vec2::new(a, y_of), color);
        }
    }
    for k in 0..AROUND as u32 {
        for j in 0..2u32 {
            let p = first + k * 3 + j;
            let (q, r, s) = (p + 1, p + 3, p + 4);
            b.tri(p, r, s);
            b.tri(p, s, q);
        }
    }
    // The trunk's flare roots on the forest-floor face: thick where the trunk grew, diving
    // into the soil within a third of the plate or so (not veins running to the rim).
    let flare = rng.range(6.0, 9.0) as usize;
    let turn = rng.range(0.0, std::f32::consts::TAU);
    for i in 0..flare {
        let a = turn + i as f32 / flare as f32 * std::f32::consts::TAU + rng.range(-0.25, 0.25);
        let reach = rng.range(0.22, 0.45);
        let r0 = rng.range(0.035, 0.06);
        let sway = rng.range(-0.3, 0.3);
        let path: Vec<Vec3> = (0..6)
            .map(|j| {
                let t = j as f32 / 5.0;
                let rho = 0.05 + (reach - 0.05) * t;
                let a = a + sway * t * t;
                let (x, z) = (rho * a.cos(), rho * a.sin());
                Vec3::new(x, top_y(rho, x, z) + r0 * (0.45 - 1.4 * t), z)
            })
            .collect();
        let radius: Vec<f32> = (0..6).map(|j| r0 * (1.0 - 0.55 * j as f32 / 5.0)).collect();
        let bark = |_: usize, _: f32| rgb(ROOT_BARK, 1.1);
        b.tube(&path, &radius, 6, 1.0, &bark, None, None);
    }
    // Torn roots: out of the earth face, curving down and out, and out through the rim, each
    // crooked as roots are (a random walk, not a smooth arc).
    let root_color = |_: usize, around: f32| {
        let bark = (around * 3.0).fract() < 0.6;
        rgb(if bark { ROOT_BARK } else { ROOT }, 1.0)
    };
    let tip_color = |_: f32| rgb(ROOT, 1.1);
    for i in 0..140 {
        let a = rng.range(0.0, std::f32::consts::TAU);
        let (c, s) = (a.cos(), a.sin());
        let (start, mut dir, reach, r0) = if i < 45 {
            // Out of the earth face: where a sinker or a big lateral snapped off.
            let rho = rng.range(0.12, 0.85);
            let start = Vec3::new(rho * c, bottom_y(rho, rho * c, rho * s) + 0.04, rho * s);
            let dir = Vec3::new(c * rng.range(0.1, 0.7), -1.0, s * rng.range(0.1, 0.7));
            (start, dir, rng.range(0.06, 0.32), rng.range(0.006, 0.02))
        } else {
            // Out through the rim: the long laterals, torn off a way out, drooping; mostly
            // short torn stubs and fine roots.
            let r = rim(a);
            let y = rng.range(-0.28, 0.05);
            let start = Vec3::new(c * r * 0.85, y, s * r * 0.85);
            let long = rng.chance(0.15);
            let (reach, r0) = if long {
                (rng.range(0.3, 0.6), rng.range(0.015, 0.03))
            } else {
                (rng.range(0.05, 0.25), rng.range(0.005, 0.016))
            };
            let dir = Vec3::new(c, rng.range(-0.3, 0.15), s);
            (start, dir, reach, r0)
        };
        let n = 6;
        let step = reach / (n - 1) as f32;
        let mut p = start;
        let mut path = vec![p];
        for _ in 1..n {
            // Each step turns at most some 30 degrees from the last (a tube bent harder than
            // its own girth turns inside out), sagging a little more each time.
            dir = (dir.normalize_or(Vec3::NEG_Y) * 1.6
                + Vec3::new(
                    rng.range(-0.45, 0.45),
                    rng.range(-0.4, 0.25) - 0.15,
                    rng.range(-0.45, 0.45),
                ))
            .normalize_or(Vec3::NEG_Y);
            p += dir * step;
            path.push(p);
        }
        let radius: Vec<f32> = (0..n)
            .map(|j| r0 * (1.0 - 0.5 * j as f32 / (n - 1) as f32))
            .collect();
        b.tube(&path, &radius, 5, 1.0, &root_color, None, Some(&tip_color));
    }
    b.finish()
}

/// The plate's radius and depth for a trunk of `trunk_radius_m`: about five and a half trunk
/// radii, so a 40 cm trunk stands on a plate some 2.2 m across (plates run 2-5 m across under
/// trunks of 0.3-0.8 m, Schaetzl et al. 1989; nine radii looked like a wall behind the log),
/// shallow (meters).
pub fn plate_size(trunk_radius_m: f32) -> (f32, f32) {
    let radius = (5.5 * trunk_radius_m).clamp(0.6, 2.4);
    (radius, radius * 0.3)
}

/// Vertex color as linear RGB with alpha 1 (for tests).
#[cfg(test)]
fn mean_color(m: &Mesh) -> engine_core::math::Vec4 {
    use engine_core::math::Vec4;
    let n = m.vertices.len().max(1) as f32;
    m.vertices
        .iter()
        .map(|v| Vec4::from(v.color))
        .fold(Vec4::ZERO, |a, c| a + c / n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_root_plate_is_a_wide_shallow_disc_with_roots_and_faces_outward() {
        let m = root_plate(3);
        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for v in &m.vertices {
            let p = Vec3::from(v.position);
            lo = lo.min(p);
            hi = hi.max(p);
        }
        let across = (hi.x - lo.x).max(hi.z - lo.z);
        // The roots reach past the earth (−Y): deeper than the plate itself.
        assert!((1.8..4.6).contains(&across), "{across} m across");
        assert!(hi.y < 0.3 && lo.y < -0.45, "{lo} .. {hi}");
        assert!(m.vertices.len() > 300, "{} vertices", m.vertices.len());
        // Front faces wind counter-clockwise (as the renderer culls): normals out.
        let mut inward = 0;
        for tri in m.indices.as_chunks::<3>().0 {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| m.vertices[i as usize]);
            let pa = Vec3::from(a.position);
            let geo = (Vec3::from(b.position) - pa).cross(Vec3::from(c.position) - pa);
            if geo.length() < 1e-8 {
                continue;
            }
            let n = Vec3::from(a.normal) + Vec3::from(b.normal) + Vec3::from(c.normal);
            if geo.dot(n) <= 0.0 {
                inward += 1;
            }
        }
        assert_eq!(inward, 0, "inward-facing triangles");
        // Earth brown, not black or bright.
        let c = mean_color(&m);
        assert!(c.x > c.z && c.x < 0.3, "{c}");
        assert_ne!(root_plate(3).vertices.len(), 0);
        assert_ne!(
            root_plate(3).vertices[5].position,
            root_plate(4).vertices[5].position
        );
    }

    #[test]
    fn every_plate_shape_faces_outward() {
        for seed in 0..8 {
            let m = root_plate(seed);
            for tri in m.indices.as_chunks::<3>().0 {
                let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| m.vertices[i as usize]);
                let pa = Vec3::from(a.position);
                let geo = (Vec3::from(b.position) - pa).cross(Vec3::from(c.position) - pa);
                let n = Vec3::from(a.normal) + Vec3::from(b.normal) + Vec3::from(c.normal);
                assert!(geo.length() < 1e-8 || geo.dot(n) > 0.0, "seed {seed}: {pa}");
            }
        }
    }

    #[test]
    fn a_plate_is_several_trunks_wide() {
        let (r, depth) = plate_size(0.25);
        assert!((1.2..1.6).contains(&r) && depth < r * 0.5);
        assert_eq!(plate_size(0.01).0, 0.6);
    }
}
