//! Cut-outs: boxes of open space in the ground, so a cellar stair, a cave mouth or a mill
//! race leads down under the height field with no loading.
//!
//! A height field holds one surface over every point, so anything under it (a cellar, a
//! tunnel) is sealed in. Unity cuts holes per heightmap quad (`TerrainData.SetHoles`) and
//! Unreal per landscape vertex (the Visibility tool with a hole material); both leave the
//! hole's edge on the grid, ragged against a stone stair's straight wall, and leave covering
//! it to the meshes around. Here a hole is a [`TerrainCutout`]: an oriented box on an entity,
//! placed like anything else and streamed with it. Where the terrain's surface lies inside a
//! box it is gone, to the pixel and to the triangle:
//!
//! - drawing: the patches a box touches are drawn with a pipeline that discards the pixels
//!   inside it (the prepass, the ground's own pass, the shadow maps and the water), and the
//!   rest without, so the ground's early depth test is untouched everywhere else;
//! - the ray-traced scene: those patches' triangles inside a box are left out;
//! - colliders: a collider tile a box touches is a triangle mesh with the ground inside the
//!   box clipped away exactly, instead of a height field;
//! - the ground query ([`engine_world::GroundQuery`]): no answer where the surface lies inside
//!   a box, nor for a point in a box under the surface (in a cellar room the terrain's surface
//!   overhead is not the ground: the cellar's own floor is);
//! - rocks: none in a box.
//!
//! A box that pokes up through the ground opens a hole; one wholly underground (a cellar
//! room, a tunnel) cuts nothing that is drawn but tells the ground query that this is open
//! space. The game's own meshes (walls, steps, a tunnel's rock) line the hole and cover its
//! edge, as in Unity and Unreal.

use std::sync::Arc;

use engine_core::math::{DQuat, DVec3};
use engine_core::prelude::*;
use engine_world::SurfaceMaterials;
use serde::{Deserialize, Serialize};

use crate::{TerrainRuntime, Terrains};

/// A box of open space in the terrain: its surface is cut away inside it (see the module
/// docs). The box is centered on the entity's transform, turned with it and scaled by it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TerrainCutout {
    /// Half the box's size along the entity's own x, y and z, meters.
    pub half_extents: Vec3,
}

impl Default for TerrainCutout {
    fn default() -> Self {
        Self {
            half_extents: Vec3::splat(1.0),
        }
    }
}

impl TerrainCutout {
    pub fn new(half_extents: Vec3) -> Self {
        Self { half_extents }
    }
}

/// One cut-out in its terrain's own frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cut {
    pub center: DVec3,
    pub rotation: DQuat,
    pub half: DVec3,
}

impl Cut {
    /// A point in the box's own frame (axis-aligned, centered).
    pub fn local(&self, p: DVec3) -> DVec3 {
        self.rotation.inverse() * (p - self.center)
    }

    pub fn contains(&self, p: DVec3) -> bool {
        let l = self.local(p).abs();
        l.x < self.half.x && l.y < self.half.y && l.z < self.half.z
    }

    /// Radius of the sphere around the box.
    pub fn radius(&self) -> f64 {
        self.half.length()
    }

    /// Does the sphere at `center` reach into the box?
    pub fn touches_sphere(&self, center: DVec3, radius: f64) -> bool {
        let l = self.local(center);
        let nearest = l.clamp(-self.half, self.half);
        (l - nearest).length_squared() <= radius * radius
    }

    /// The box's six faces as planes (outward normal, offset): a point is inside when
    /// `n · p < d` for all six.
    pub fn planes(&self) -> [(DVec3, f64); 6] {
        let axes = [
            self.rotation * DVec3::X,
            self.rotation * DVec3::Y,
            self.rotation * DVec3::Z,
        ];
        let half = [self.half.x, self.half.y, self.half.z];
        std::array::from_fn(|i| {
            let n = axes[i / 2] * if i % 2 == 0 { 1.0 } else { -1.0 };
            (n, n.dot(self.center) + half[i / 2])
        })
    }

    /// This cut moved into another frame: `p' = rotation * (p - origin)`.
    pub fn into_frame(&self, origin: DVec3, rotation: DQuat) -> Cut {
        Cut {
            center: rotation * (self.center - origin),
            rotation: rotation * self.rotation,
            half: self.half,
        }
    }

    /// The same box to within `eps` meters at its corners (a world shift moves both a terrain
    /// and its cut-outs, with rotations in single precision, and must not rebuild the ground
    /// there).
    fn same(&self, other: &Cut, eps: f64) -> bool {
        if (self.half - other.half).abs().max_element() > eps
            || self.center.distance(other.center) > eps
        {
            return false;
        }
        let r = self.radius().max(1.0);
        self.rotation.dot(other.rotation).abs() > 1.0 - (eps / r).powi(2) / 8.0
    }
}

/// The cut-outs of one terrain (shared by its patch builders, colliders and ground query).
pub type Cuts = Arc<Vec<Cut>>;

/// Is `p` (terrain-local) inside any of `cuts`?
pub fn inside_any(cuts: &[Cut], p: DVec3) -> bool {
    cuts.iter().any(|c| c.contains(p))
}

/// The cuts that reach into the sphere at `center` (terrain-local).
pub fn touching(cuts: &[Cut], center: DVec3, radius: f64) -> impl Iterator<Item = &Cut> {
    cuts.iter()
        .filter(move |c| c.touches_sphere(center, radius))
}

/// The pieces of triangle `tri` outside every one of `cuts`, as triangles with the same
/// winding: the triangle is split by each face of a box in turn, the part outside that face
/// kept, the part inside going on to the next face, and what is inside all six (inside the
/// box) dropped.
pub fn clip_outside(tri: [DVec3; 3], cuts: &[&Cut], out: &mut Vec<[DVec3; 3]>) {
    let mut pieces: Vec<Vec<DVec3>> = vec![tri.to_vec()];
    for cut in cuts {
        let mut next = Vec::new();
        let planes = cut.planes();
        for poly in pieces {
            // Wholly outside one face: the box takes nothing of it.
            if planes
                .iter()
                .any(|&(n, d)| poly.iter().all(|p| n.dot(*p) >= d))
            {
                next.push(poly);
                continue;
            }
            let mut rest = poly;
            for (n, d) in planes {
                if rest.len() < 3 {
                    break;
                }
                let (outside, inside) = split(&rest, n, d);
                if outside.len() >= 3 {
                    next.push(outside);
                }
                rest = inside;
            }
            // (`rest` is inside the box.)
        }
        pieces = next;
    }
    for poly in pieces {
        for i in 1..poly.len() - 1 {
            let t = [poly[0], poly[i], poly[i + 1]];
            // (Slivers a split leaves at a corner carry no area.)
            if (t[1] - t[0]).cross(t[2] - t[0]).length_squared() > 1e-12 {
                out.push(t);
            }
        }
    }
}

/// A convex polygon split by the plane `n · p = d`: (the part with `n · p >= d`, the rest).
fn split(poly: &[DVec3], n: DVec3, d: f64) -> (Vec<DVec3>, Vec<DVec3>) {
    let (mut outside, mut inside) = (Vec::new(), Vec::new());
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        let (da, db) = (n.dot(a) - d, n.dot(b) - d);
        if da >= 0.0 {
            outside.push(a);
        } else {
            inside.push(a);
        }
        if (da >= 0.0) != (db >= 0.0) {
            let t = da / (da - db);
            let p = a + (b - a) * t;
            outside.push(p);
            inside.push(p);
        }
    }
    (outside, inside)
}

/// Gathers every [`TerrainCutout`] into its terrain's cuts (the nearest terrain's, in its own
/// frame) and, where they changed, rebuilds the patches and collider tiles there (through
/// the edit log) and the ground query.
pub(crate) fn gather_cutouts(
    q: Query<(&TerrainCutout, &GlobalTransform)>,
    mut terrains: ResMut<Terrains>,
    materials: Res<SurfaceMaterials>,
    mut ground: ResMut<engine_world::Ground>,
    mut forest: ResMut<engine_world::ForestCover>,
) {
    if q.is_empty() && terrains.entries.values().all(|t| t.source.cuts.is_empty()) {
        return;
    }
    let mut wanted: Vec<(Entity, Vec<Cut>)> =
        terrains.entries.keys().map(|e| (*e, Vec::new())).collect();
    for (cutout, gt) in &q {
        let (scale, rotation, at) = gt.0.to_scale_rotation_translation();
        let Some((e, t)) = terrains.nearest(at) else {
            break;
        };
        let inv = t.rotation.inverse();
        let cut = Cut {
            center: inv * (at - t.position),
            rotation: (inv * rotation).normalize(),
            half: cutout.half_extents.as_dvec3() * scale.abs(),
        };
        if let Some((_, list)) = wanted.iter_mut().find(|(k, _)| *k == e) {
            list.push(cut);
        }
    }
    let mut any = false;
    for (e, mut list) in wanted {
        let t = terrains.entries.get_mut(&e).expect("terrain");
        // A stable order (queries come in archetype order), so an unchanged set compares equal.
        list.sort_by(|a, b| {
            a.center
                .x
                .total_cmp(&b.center.x)
                .then(a.center.z.total_cmp(&b.center.z))
                .then(a.center.y.total_cmp(&b.center.y))
        });
        any |= set_cuts(t, list);
    }
    if any {
        let list: Vec<_> = terrains
            .entries
            .values()
            .filter(|t| t.config.ground)
            .map(TerrainRuntime::ground_terrain)
            .collect();
        if !list.is_empty() {
            let provider = crate::ground::provider(list, &materials);
            *forest = engine_world::ForestCover(provider.clone());
            *ground = engine_world::Ground(provider);
        }
    }
}

/// Puts `list` in as `t`'s cuts if it differs from them: what changed goes into the edit log
/// (so the patches and collider tiles there are built again). Whether it changed.
pub fn set_cuts(t: &mut TerrainRuntime, list: Vec<Cut>) -> bool {
    const EPS: f64 = 0.005;
    let old = &t.source.cuts;
    let unchanged = old.len() == list.len() && old.iter().zip(&list).all(|(a, b)| a.same(b, EPS));
    if unchanged {
        return false;
    }
    let gone = old.iter().filter(|a| !list.iter().any(|b| a.same(b, EPS)));
    let came = list.iter().filter(|b| !old.iter().any(|a| a.same(b, EPS)));
    let log: Vec<_> = gone
        .chain(came)
        .map(|c| (c.center, c.radius() + 2.0))
        .collect();
    t.edit_log.extend(log);
    t.source.cuts = Arc::new(list);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cellar() -> Cut {
        Cut {
            center: DVec3::new(0.0, 0.0, 0.0),
            rotation: DQuat::from_rotation_y(0.4),
            half: DVec3::new(1.0, 2.0, 3.0),
        }
    }

    fn area(t: &[DVec3; 3]) -> f64 {
        (t[1] - t[0]).cross(t[2] - t[0]).length() * 0.5
    }

    #[test]
    fn a_box_holds_its_own_points_and_not_others() {
        let c = cellar();
        assert!(c.contains(DVec3::new(0.2, 1.5, 0.3)));
        assert!(!c.contains(DVec3::new(0.0, 2.5, 0.0)));
        let corner = c.rotation * DVec3::new(0.99, 1.99, 2.99);
        assert!(c.contains(corner));
        assert!(!c.contains(c.rotation * DVec3::new(1.01, 0.0, 0.0)));
        for (n, d) in c.planes() {
            assert!(n.dot(c.center) < d);
        }
        assert!(c.touches_sphere(c.rotation * DVec3::new(1.5, 0.0, 0.0), 0.6));
        assert!(!c.touches_sphere(c.rotation * DVec3::new(1.5, 0.0, 0.0), 0.4));
    }

    #[test]
    fn clipping_keeps_the_ground_outside_and_drops_the_hole() {
        let c = cellar();
        // A big flat triangle through the middle of the box, wound to face up.
        let tri = [
            DVec3::new(-10.0, 0.0, -10.0),
            DVec3::new(0.0, 0.0, 10.0),
            DVec3::new(10.0, 0.0, -10.0),
        ];
        let n0 = (tri[1] - tri[0]).cross(tri[2] - tri[0]);
        let mut out = Vec::new();
        clip_outside(tri, &[&c], &mut out);
        let kept: f64 = out.iter().map(area).sum();
        // The hole is the box's 2 x 6 m footprint.
        assert!((area(&tri) - kept - 12.0).abs() < 1e-6, "kept {kept}");
        for t in &out {
            let center = (t[0] + t[1] + t[2]) / 3.0;
            assert!(!c.contains(center));
            let n = (t[1] - t[0]).cross(t[2] - t[0]);
            assert!(n.dot(n0) > 0.0, "winding kept");
        }
        // A triangle wholly outside is kept whole, one wholly inside dropped.
        let mut out = Vec::new();
        let far = tri.map(|p| p + DVec3::Y * 5.0);
        clip_outside(far, &[&c], &mut out);
        assert_eq!(out.len(), 1);
        let mut out = Vec::new();
        let small = tri.map(|p| p * 0.02);
        clip_outside(small, &[&c], &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn a_shift_in_single_precision_is_the_same_box() {
        let c = cellar();
        let mut d = c;
        d.center += DVec3::splat(0.001);
        d.rotation = (d.rotation * DQuat::from_rotation_x(1e-5)).normalize();
        assert!(c.same(&d, 0.005));
        d.center += DVec3::X * 0.1;
        assert!(!c.same(&d, 0.005));
    }
}
