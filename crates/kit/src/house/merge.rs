//! Makes one mesh of a house's parts: each stretched into its place, cut where the roof cuts
//! it, tinted, worn toward the ground, and the whole bent a little out of true.

use std::collections::HashMap;

use engine_core::math::{Vec2, Vec3, Vec4};
use engine_render::{Mesh, Vertex};

use super::look::Look;
use super::plan::{Placed, Plan};

/// The meshes of one house.
#[derive(Debug, Clone, Default)]
pub struct Merged {
    /// All of it but the parts with a lamp behind them.
    pub body: Mesh,
    /// Those, by which of the house's lamps it is.
    pub lamps: [Mesh; 2],
}

/// Merges the parts of `plan` as `look` has them.
pub fn merge(plan: &Plan, look: &Look) -> Merged {
    let mut out = Merged::default();
    for p in &plan.parts {
        let Some(mesh) = look.part(p.part, p.skin, p.variant) else {
            continue;
        };
        let to = match p.lamp {
            0 => &mut out.body,
            k => &mut out.lamps[(k as usize - 1).min(1)],
        };
        let mut p = p.clone();
        p.axes.x_axis *= look.stretch(p.part);
        lay(mesh, &p, plan, to);
    }
    out
}

/// Every part is larger than its place by this share, so that no two of them have a corner in
/// common. Where they had, the renderer's simpler levels for a distance took a wall of panels
/// for one surface and drew a whole panel as one triangle, whose picture then ran on past its
/// own part of the atlas (bare plaster in the middle of the slates).
const LARGER: f32 = 2e-4;

/// Adds one part to `out`.
pub fn lay(mesh: &Mesh, p: &Placed, plan: &Plan, out: &mut Mesh) {
    let turned = p.axes.determinant() < 0.0;
    let normals = p.axes.inverse().transpose();
    let larger = |v: Vec3| v + Vec3::new(v.x, v.y - 0.5, 0.0) * LARGER;
    let place = |v: &Vertex| Vertex {
        position: (p.axes * larger(v.position.into()) + p.at).to_array(),
        normal: (normals * Vec3::from(v.normal))
            .normalize_or(Vec3::Y)
            .to_array(),
        uv: v.uv,
        color: v.color,
    };
    let first = out.vertices.len();
    let base = first as u32;
    if p.cuts.is_empty() {
        out.vertices.extend(mesh.vertices.iter().map(place));
        for t in mesh.indices.as_chunks::<3>().0 {
            let t = if turned { [t[0], t[2], t[1]] } else { *t };
            out.indices.extend(t.map(|i| base + i));
        }
    } else {
        let all: Vec<Vertex> = mesh.vertices.iter().map(place).collect();
        // (What the cut leaves whole keeps sharing its corners, and so do two triangles cut
        // along one edge.)
        let mut there: HashMap<[u32; 8], u32> = HashMap::new();
        for t in mesh.indices.as_chunks::<3>().0 {
            let t = if turned { [t[0], t[2], t[1]] } else { *t };
            let cut = cut(t.map(|i| all[i as usize]), &p.cuts);
            let at: Vec<u32> = cut
                .iter()
                .map(|v| {
                    let [x, y, z] = v.position.map(f32::to_bits);
                    let [a, b, c] = v.normal.map(f32::to_bits);
                    let [u, w] = v.uv.map(f32::to_bits);
                    *there.entry([x, y, z, a, b, c, u, w]).or_insert_with(|| {
                        out.vertices.push(*v);
                        out.vertices.len() as u32 - 1
                    })
                })
                .collect();
            for k in 2..at.len() {
                out.indices.extend([at[0], at[k - 1], at[k]]);
            }
        }
    }
    for v in &mut out.vertices[first..] {
        wear(v, p, plan);
        v.position = bend(v.position.into(), plan).to_array();
    }
}

/// What is left of a triangle on the near side of every plane, corner after corner.
fn cut(t: [Vertex; 3], planes: &[Vec4]) -> Vec<Vertex> {
    let mut poly = t.to_vec();
    for plane in planes {
        let far = |v: &Vertex| plane.truncate().dot(Vec3::from(v.position)) - plane.w;
        if poly.iter().all(|v| far(v) <= 0.0) {
            continue;
        }
        let mut kept = Vec::with_capacity(poly.len() + 1);
        for (i, a) in poly.iter().enumerate() {
            let b = &poly[(i + 1) % poly.len()];
            let (da, db) = (far(a), far(b));
            if da <= 0.0 {
                kept.push(*a);
            }
            if (da < 0.0 && db > 0.0) || (da > 0.0 && db < 0.0) {
                kept.push(between(a, b, da / (da - db)));
            }
        }
        poly = kept;
        if poly.len() < 3 {
            return Vec::new();
        }
    }
    poly
}

fn between(a: &Vertex, b: &Vertex, t: f32) -> Vertex {
    let mix = |a: [f32; 3], b: [f32; 3]| Vec3::from(a).lerp(Vec3::from(b), t).to_array();
    Vertex {
        position: mix(a.position, b.position),
        normal: mix(a.normal, b.normal),
        uv: Vec2::from(a.uv).lerp(Vec2::from(b.uv), t).to_array(),
        color: Vec4::from(a.color).lerp(Vec4::from(b.color), t).to_array(),
    }
}

/// A few slow waves, -1 to 1.
pub(crate) fn waves(p: Vec3) -> f32 {
    ((p.x * 1.3 + p.z * 0.7).sin() + (p.z * 1.9 - p.x * 0.5 + p.y * 0.8).sin()) * 0.5
}

/// What age does to a point of the roof: moss along the eaves and in patches further up, soot
/// about the chimneys, slates bleached in streaks, and here and there a row that was new when
/// the others were old.
fn age(at: Vec3, p: &Placed, plan: &Plan) -> Vec3 {
    // (A house of its own has patches of its own.)
    let off = Vec3::new(plan.lean[0], plan.sag, plan.lean[1]) * 90.0;
    let patches = waves(at * 1.1 + off) * 0.6 + waves(at * 2.7 - off) * 0.4;
    let up = ((at.y - plan.eaves) / (plan.ridge - plan.eaves).max(0.5)).clamp(0.0, 1.0);
    let moss = ((patches + 0.5 - up * 0.9) * 2.4).clamp(0.0, 1.0) * plan.aged.moss;
    let streaks = 1.0 + 0.1 * waves(Vec3::new(at.x * 3.4, 0.0, at.z * 3.4) + off);
    let soot = plan
        .flues
        .iter()
        .map(|f| 1.0 - ((f.x - at.x).hypot(f.z - at.z) - 0.4).clamp(0.0, 1.5) / 1.5)
        .fold(0.0, f32::max);
    let mended = match (p.variant >> 9) % 100 {
        0..5 => Vec3::new(1.2, 1.1, 0.95),
        5..10 => Vec3::splat(0.82),
        _ => Vec3::ONE,
    };
    let green = Vec3::new(0.92, 0.98, 0.42);
    plan.aged.tint * mended * streaks * (1.0 - 0.4 * soot) * Vec3::ONE.lerp(green, moss)
}

/// Tints a point of a part and lays the street's dirt on it: dark and a little green along the
/// ground, streaked, gone at the height of a man.
fn wear(v: &mut Vertex, p: &Placed, plan: &Plan) {
    let at = Vec3::from(v.position);
    let up = ((at.y + waves(at * 1.7) * 0.22) / 1.5).clamp(0.0, 1.0);
    let clean = up * up * (3.0 - 2.0 * up);
    let mud = Vec3::new(0.52, 0.55, 0.47);
    // (And a wall is paler under its eaves, where no rain falls.)
    let dry = ((at.y - plan.eaves + 1.0) / 1.0).clamp(0.0, 1.0);
    let dry = if at.y < plan.eaves { dry * 0.06 } else { 0.0 };
    let mut tint = p.tint * mud.lerp(Vec3::ONE, clean) * (1.0 + dry + waves(at * 0.6) * 0.04);
    // (A dormer is one part, walls and roof: its roof is what slopes.)
    let slopes = (0.25..0.97).contains(&v.normal[1]);
    if matches!(p.part, "roof" | "ridge") || (p.part == "dormer" && slopes) {
        tint *= age(at, p, plan);
    }
    for (c, t) in v.color.iter_mut().zip(tint.to_array()) {
        *c *= t;
    }
}

/// Bends a point with the house: it leans the more the higher it is, its ridge sags in the
/// middle, its walls are out of line by a finger or two. The ground it stands on stays put.
pub fn bend(mut p: Vec3, plan: &Plan) -> Vec3 {
    let up = (p.y / plan.eaves.max(1.0)).max(0.0);
    let stood = up.min(1.0);
    p.x += plan.lean[0] * up;
    p.z += plan.lean[1] * up;
    let over = ((p.y - plan.eaves) / (plan.ridge - plan.eaves).max(0.5)).clamp(0.0, 1.0);
    let (u, w) = (p.x / plan.half[0].max(1.0), p.z / plan.half[1].max(1.0));
    let mid = (1.0 - u * u).max(0.0) * (1.0 - w * w * 0.6).max(0.0);
    p.y -= plan.sag * mid * over;
    let swell = plan.lean[0].abs().min(0.1) * 0.35 * stood;
    p.x += waves(p * 0.55) * swell;
    p.z += waves(Vec3::new(p.z, p.y, p.x) * 0.5) * swell;
    p
}
