//! Rigging four-legged animals from 3D generators onto the engine's animal rigs.
//!
//! The engine's own animal (a deer, a wolf...) is the template: its skeleton, gait and
//! actions are kept, and only where its bones stand changes. The same landmarks are found on
//! the template's body and on the model's, from their shapes:
//! - the four feet where they meet the ground, and each leg's centre line followed up from
//!   the foot to where it joins the trunk;
//! - the top of the back over the front legs (the withers) and over the hind legs (the croup),
//!   and the trunk's width;
//! - the tip of the nose and the hindmost point (the tail or the rump).
//!
//! Every template bone is carried from the template's landmarks to the model's ([`fit`]):
//! heights scale with the withers, lengths are stretched piece by piece between nose, front
//! feet, hind feet and rear, the neck and head bend to reach the model's nose, and the leg
//! bones move onto the model's legs. The mesh is then bound to the fitted bones by geodesic
//! voxel binding, like a person's ([`super::humanoid`]).
//!
//! [`facing`] turns the model to face −Z first: generators export animals facing +X or +Z.

use engine_core::math::Vec3;

use super::{Solid, bind, bounds};
use crate::import::ImportedModel;
use crate::skeleton::{BoneDef, Skeleton};
use crate::xform::Xf;

/// Where a four-legged body's landmarks are (see the module docs). Legs in the gait's order:
/// front left, front right, hind left, hind right.
#[derive(Debug, Clone)]
pub struct Landmarks {
    pub ground: f32,
    /// Where each foot stands, at the sole.
    pub feet: [Vec3; 4],
    /// Each leg's centre, from the foot up to where it joins the trunk.
    pub legs: [Vec<Vec3>; 4],
    /// The top of the back just behind the front legs and just in front of the hind legs.
    pub withers: Vec3,
    pub croup: Vec3,
    /// Tip of the nose; the hindmost point (tail or rump).
    pub nose: Vec3,
    pub rear: Vec3,
    /// Half the trunk's width midway between the legs.
    pub flank: f32,
    /// The body's centre line (x).
    pub centre: f32,
}

impl Landmarks {
    fn front_z(&self) -> f32 {
        0.5 * (self.feet[0].z + self.feet[1].z)
    }

    fn hind_z(&self) -> f32 {
        0.5 * (self.feet[2].z + self.feet[3].z)
    }

    /// The leg's centre at height `y`, when the leg reaches it.
    fn leg_at(&self, leg: usize, y: f32) -> Option<Vec3> {
        let l = &self.legs[leg];
        let top = l.last()?;
        if y > top.y + 1e-4 {
            return None;
        }
        let k = l.iter().position(|p| p.y >= y).unwrap_or(l.len() - 1);
        if k == 0 {
            return Some(l[0]);
        }
        let (a, b) = (l[k - 1], l[k]);
        let t = ((y - a.y) / (b.y - a.y).max(1e-6)).clamp(0.0, 1.0);
        Some(a.lerp(b, t))
    }
}

/// Voxel size for a body: about 160 cells along its longest side.
fn cell_size(positions: &[Vec3]) -> f32 {
    let (lo, hi) = bounds(positions);
    (hi - lo).max_element() / 160.0
}

/// The landmarks of a four-legged body standing on all fours, facing −Z.
pub fn landmarks(positions: &[Vec3], indices: &[u32]) -> Result<Landmarks, String> {
    let solid = Solid::new(positions, indices, cell_size(positions));
    landmarks_in(&solid, positions)
}

fn landmarks_in(s: &Solid, positions: &[Vec3]) -> Result<Landmarks, String> {
    let (lo, hi) = bounds(positions);
    let height = hi.y - lo.y;
    let ground = lo.y;
    let cells: Vec<Vec3> = (0..s.cells.len())
        .filter(|&k| s.solid(k))
        .map(|k| s.center(k))
        .collect();
    if cells.is_empty() {
        return Err("the body has no inside".into());
    }
    let centre = 0.5 * (lo.x + hi.x);
    // The feet: the pieces of a slice just above the ground, or its quarters.
    let foot_y = ground + (0.025 * height).max(1.5 * s.h);
    let row = s.row(foot_y);
    let mut pieces = s.layer(row);
    pieces.sort_by_key(|p| std::cmp::Reverse(p.count));
    let mut feet: Vec<Vec3> = if pieces.len() >= 4 {
        pieces[..4].iter().map(|p| p.centroid()).collect()
    } else {
        // Feet that touch: split the slice into quarters about its middle.
        let all: Vec<Vec3> = pieces
            .iter()
            .flat_map(|p| [p.centroid()].into_iter().chain([p.lo, p.hi]))
            .collect();
        if all.is_empty() {
            return Err("nothing stands on the ground".into());
        }
        let (a, b) = bounds(&all);
        let (mx, mz) = (0.5 * (a.x + b.x), 0.5 * (a.z + b.z));
        let mut sums = [(Vec3::ZERO, 0usize); 4];
        for x in 0..s.n[0] {
            for z in 0..s.n[2] {
                let k = s.index([x, row, z]);
                if s.solid(k) {
                    let c = s.center(k);
                    let q = usize::from(c.z > mz) * 2 + usize::from(c.x > mx);
                    sums[q].0 += c;
                    sums[q].1 += 1;
                }
            }
        }
        if sums.iter().any(|q| q.1 == 0) {
            return Err("can't find four feet".into());
        }
        sums.iter().map(|(p, n)| *p / *n as f32).collect()
    };
    // Front first (−Z), then left (−X) before right.
    feet.sort_by(|a, b| a.z.total_cmp(&b.z));
    let (front, hind) = feet.split_at_mut(2);
    front.sort_by(|a, b| a.x.total_cmp(&b.x));
    hind.sort_by(|a, b| a.x.total_cmp(&b.x));
    let feet: [Vec3; 4] = [feet[0], feet[1], feet[2], feet[3]];
    // Each leg followed up until it joins another or the trunk.
    let mut legs: [Vec<Vec3>; 4] = std::array::from_fn(|i| vec![feet[i]]);
    let mut open = [true; 4];
    let start_depth: [f32; 4] = std::array::from_fn(|_| 0.0);
    let mut depth = start_depth;
    let top_row = s.row(ground + 0.9 * height);
    for r in row..=top_row {
        if !open.iter().any(|&o| o) {
            break;
        }
        let pieces = s.layer(r);
        let y = s.center(s.index([0, r, 0])).y;
        let found: [Option<usize>; 4] = std::array::from_fn(|i| {
            if !open[i] {
                return None;
            }
            let prev = *legs[i].last().expect("leg");
            pieces
                .iter()
                .enumerate()
                .filter(|(_, p)| p.holds(prev, 2.0 * s.h))
                .min_by(|a, b| {
                    a.1.centroid()
                        .distance(prev)
                        .total_cmp(&b.1.centroid().distance(prev))
                })
                .map(|(k, _)| k)
        });
        for i in 0..4 {
            if !open[i] {
                continue;
            }
            let Some(k) = found[i] else {
                open[i] = false;
                continue;
            };
            let shared = (0..4).any(|j| j != i && found[j] == Some(k));
            let p = &pieces[k];
            let d = p.hi.z - p.lo.z;
            if r == row {
                depth[i] = d;
            }
            // Joined another leg, or widened into the trunk.
            if shared || d > 2.5 * depth[i] + 0.04 * height {
                open[i] = false;
                continue;
            }
            let c = p.centroid();
            legs[i].push(Vec3::new(c.x, y, c.z));
        }
    }
    let front_z = 0.5 * (feet[0].z + feet[1].z);
    let hind_z = 0.5 * (feet[2].z + feet[3].z);
    let length = hind_z - front_z;
    if length <= 0.0 {
        return Err("the front and hind feet are in the same place".into());
    }
    // The back's top over a point of the body's length.
    let back_top = |z: f32| -> Vec3 {
        let mut best = Vec3::new(centre, ground, z);
        for c in &cells {
            if (c.z - z).abs() <= s.h && (c.x - centre).abs() <= 2.0 * s.h && c.y > best.y {
                best = *c;
            }
        }
        best
    };
    let withers = back_top(front_z + 0.2 * length);
    let croup = back_top(hind_z - 0.15 * length);
    let above = ground + 0.25 * height;
    let nose = cells
        .iter()
        .filter(|c| c.y > above)
        .min_by(|a, b| a.z.total_cmp(&b.z))
        .copied()
        .ok_or("no head")?;
    let rear = cells
        .iter()
        .filter(|c| c.y > above)
        .max_by(|a, b| a.z.total_cmp(&b.z))
        .copied()
        .ok_or("no rump")?;
    // The trunk's width midway, above the legs.
    let mid = 0.5 * (front_z + hind_z);
    let belly = legs
        .iter()
        .map(|l| l.last().expect("leg").y)
        .fold(f32::MAX, f32::min);
    let (mut xl, mut xh) = (f32::MAX, f32::MIN);
    for c in &cells {
        if (c.z - mid).abs() <= s.h && c.y > belly {
            xl = xl.min(c.x);
            xh = xh.max(c.x);
        }
    }
    let flank = if xh > xl {
        0.5 * (xh - xl)
    } else {
        0.1 * length
    };
    Ok(Landmarks {
        ground,
        feet: feet.map(|f| Vec3::new(f.x, ground, f.z)),
        legs,
        withers,
        croup,
        nose,
        rear,
        flank,
        centre,
    })
}

/// Piecewise-linear map through `(from, to)` points sorted by `from`, extended at the ends.
fn stretch(points: &[(f32, f32)], x: f32) -> f32 {
    let n = points.len();
    let seg = |i: usize| {
        let (a, b) = (points[i], points[i + 1]);
        let t = (x - a.0) / (b.0 - a.0).abs().max(1e-6) * (b.0 - a.0).signum();
        a.1 + (b.1 - a.1) * t
    };
    if x <= points[0].0 {
        return seg(0);
    }
    for i in 0..n - 1 {
        if x <= points[i + 1].0 {
            return seg(i);
        }
    }
    seg(n - 2)
}

/// Which leg (gait order) a bone named `{front|hind}_{part}_{l|r}` belongs to.
fn leg_of(name: &str) -> Option<usize> {
    let front = name.starts_with("front_");
    if !front && !name.starts_with("hind_") {
        return None;
    }
    let side = if name.ends_with("_l") {
        0
    } else if name.ends_with("_r") {
        1
    } else {
        return None;
    };
    Some(usize::from(!front) * 2 + side)
}

/// Where each of the template's bones goes on the model (model space, in the template's bone
/// order); see the module docs.
pub fn fit(template: &Skeleton, t: &Landmarks, m: &Landmarks) -> Vec<Vec3> {
    let ky = (m.withers.y - m.ground) / (t.withers.y - t.ground).max(1e-4);
    let kx = m.flank / t.flank.max(1e-4);
    let mut along = vec![
        (t.nose.z, m.nose.z),
        (t.front_z(), m.front_z()),
        (t.hind_z(), m.hind_z()),
        (t.rear.z, m.rear.z),
    ];
    along.sort_by(|a, b| a.0.total_cmp(&b.0));
    along.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-4);
    let warp = |p: Vec3| -> Vec3 {
        let y = m.ground + (p.y - t.ground) * ky;
        // The neck and head bend up or down to the model's nose.
        let nose_y = m.ground + (t.nose.y - t.ground) * ky;
        let w = ((t.front_z() - p.z) / (t.front_z() - t.nose.z).max(1e-4)).clamp(0.0, 1.0);
        Vec3::new(
            m.centre + (p.x - t.centre) * kx,
            y + (m.nose.y - nose_y) * w,
            stretch(&along, p.z),
        )
    };
    let mut out: Vec<Vec3> = template.rest_model.iter().map(|x| warp(x.t)).collect();
    for (b, name) in template.names.iter().enumerate() {
        let Some(leg) = leg_of(name) else { continue };
        let p = out[b];
        let tp = template.rest_model[b].t;
        match (m.leg_at(leg, p.y), t.leg_at(leg, tp.y)) {
            // Where the leg's centre line moved at this height (a joint off the centre, as a
            // bear's heel, keeps its place on the leg).
            (Some(mc), Some(tc)) => {
                let moved = mc - warp(tc);
                out[b] += Vec3::new(moved.x, 0.0, moved.z);
            }
            // Above where the leg joins the trunk: moved as the leg's top moved.
            _ => {
                let (Some(mt), Some(tt)) = (m.legs[leg].last(), t.legs[leg].last()) else {
                    continue;
                };
                let moved = *mt - warp(*tt);
                let k = if name.contains("scapula") { 0.5 } else { 1.0 };
                out[b] += Vec3::new(moved.x, 0.0, moved.z) * k;
            }
        }
    }
    out
}

/// A skeleton like `template` (bones, names, identity rotations) with its bones at `at`.
pub fn skeleton_at(template: &Skeleton, name: &str, at: &[Vec3]) -> Result<Skeleton, String> {
    let bones = (0..template.len())
        .map(|b| {
            let parent = template.parents[b].map(usize::from);
            BoneDef {
                name: template.names[b].clone(),
                parent: parent.map(|p| template.names[p].clone()),
                rest: Xf {
                    t: at[b] - parent.map_or(Vec3::ZERO, |p| at[p]),
                    ..Xf::IDENTITY
                },
            }
        })
        .collect();
    Skeleton::new(name, bones)
}

/// The stretch of body each bone of an animal rig weighs: from its joint to where the next
/// bone starts (the trunk from the neck's base to the loin, the head to the nose, the last
/// tail bone to the rear, a foot a little forward along the ground).
fn segments(s: &Skeleton, m: &Landmarks) -> Vec<(usize, Vec3, Vec3)> {
    let at = |b: usize| s.rest_model[b].t;
    let find = |n: &str| s.index_of(n);
    let mut out = Vec::new();
    for b in 0..s.len() {
        let name = s.names[b].as_str();
        let Some(parent) = s.parents[b].map(usize::from) else {
            continue;
        };
        let head = at(b);
        let children: Vec<usize> = s.children(b).iter().map(|&c| c as usize).collect();
        let end = match name {
            "body" => {
                let from = find("neck_1").map_or(head, at);
                let to = find("loin").map_or(head, at);
                out.push((b, from, to));
                continue;
            }
            "head" => m.nose,
            "jaw" => head.lerp(m.nose, 0.7),
            _ if name.ends_with("foot_l") || name.ends_with("foot_r") => {
                let up = head - at(parent);
                Vec3::new(
                    head.x,
                    m.ground,
                    head.z - 0.5 * up.length().min(head.y - m.ground),
                )
            }
            _ if children.len() == 1 => at(children[0]),
            _ if name.starts_with("tail") => {
                if children.is_empty() {
                    head + (head - at(parent)).normalize_or_zero()
                        * (m.rear.z - head.z).abs().max(0.02)
                } else {
                    at(children[0])
                }
            }
            _ if !children.is_empty() => {
                children.iter().map(|&c| at(c)).sum::<Vec3>() / children.len() as f32
            }
            // An ear, or another end: as long again as from its parent, halved.
            _ => head + (head - at(parent)) * 0.5,
        };
        out.push((b, head, end));
    }
    out
}

/// Rig an unrigged (or any) four-legged model standing facing −Z onto the animal rig
/// `template`, whose own body is `template_body` (its positions and triangles): the template's
/// bones fitted to the model ([`fit`]), the model's mesh bound to them. The model's skeleton
/// becomes the fitted one, named `name`. Returns the model's landmarks.
pub fn rig(
    model: &mut ImportedModel,
    template: &Skeleton,
    template_body: (&[Vec3], &[u32]),
    name: &str,
) -> Result<Landmarks, String> {
    let positions: Vec<Vec3> = model.mesh.vertices.iter().map(|v| v.position).collect();
    if positions.len() < 100 {
        return Err("too few vertices to rig".into());
    }
    let t = landmarks(template_body.0, template_body.1)?;
    let solid = Solid::new(&positions, &model.mesh.indices, cell_size(&positions));
    let m = landmarks_in(&solid, &positions)?;
    let at = fit(template, &t, &m);
    let skeleton = skeleton_at(template, name, &at)?;
    let bones = segments(&skeleton, &m);
    let size = (m.rear.z - m.nose.z).max(m.withers.y - m.ground);
    let weights = bind(&solid, &model.mesh, &bones, size);
    let mut mesh = std::mem::take(&mut model.mesh);
    mesh.joints = skeleton.names.iter().cloned().collect();
    mesh.inverse_bind = skeleton
        .rest_model
        .iter()
        .map(|x| x.inverse().to_mat4())
        .collect();
    for (v, w) in mesh.vertices.iter_mut().zip(weights) {
        v.joints = w.0;
        v.weights = w.1;
    }
    model.mesh = mesh;
    model.skeleton = skeleton;
    model.clips.clear();
    model.clip_info.clear();
    Ok(m)
}

/// The turn about +Y (degrees) that makes a four-legged animal face −Z: its long axis is the
/// body's, and the head is at the end that stands higher.
pub fn facing(positions: &[Vec3]) -> f32 {
    if positions.is_empty() {
        return 0.0;
    }
    let (lo, hi) = bounds(positions);
    let h = (hi.y - lo.y).max(1e-6);
    let pts: Vec<&Vec3> = positions.iter().filter(|p| p.y > lo.y + 0.3 * h).collect();
    let c = pts.iter().copied().copied().sum::<Vec3>() / pts.len().max(1) as f32;
    let (mut xx, mut xz, mut zz) = (0.0, 0.0, 0.0);
    for p in &pts {
        let d = **p - c;
        xx += d.x * d.x;
        xz += d.x * d.z;
        zz += d.z * d.z;
    }
    let angle = 0.5 * (2.0 * xz).atan2(xx - zz);
    let axis = Vec3::new(angle.cos(), 0.0, angle.sin());
    // The higher end: the top of each outer quarter along the axis.
    let along: Vec<f32> = pts.iter().map(|p| (**p - c).dot(axis)).collect();
    let (amin, amax) = along
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), &x| (a.min(x), b.max(x)));
    let span = amax - amin;
    let top = |hi_end: bool| {
        pts.iter()
            .zip(&along)
            .filter(|(_, a)| {
                if hi_end {
                    **a > amax - 0.25 * span
                } else {
                    **a < amin + 0.25 * span
                }
            })
            .map(|(p, _)| p.y)
            .fold(f32::MIN, f32::max)
    };
    let forward = if top(true) >= top(false) { axis } else { -axis };
    let yaw = (-forward.x).atan2(-forward.z);
    -yaw.to_degrees()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::wild::{self, Wild};

    fn body_of(kind: Wild) -> (Skeleton, Vec<Vec3>, Vec<u32>) {
        let look = wild::Look::of(kind, kind.name(), 1.0, 7);
        let mesh = wild::mesh(kind, 1.0, look);
        let p = mesh.vertices.iter().map(|v| v.position).collect();
        (wild::skeleton(kind, 1.0), p, mesh.indices)
    }

    /// Worst distance from a fitted bone to the truth, as a share of withers height.
    fn worst(s: &Skeleton, fitted: &[Vec3], truth: &dyn Fn(&str) -> Option<Vec3>, w: f32) -> f32 {
        let mut worst = (0.0f32, String::new());
        for (b, name) in s.names.iter().enumerate() {
            if name.starts_with("ear") || name == "root" {
                continue;
            }
            let Some(t) = truth(name) else { continue };
            let e = fitted[b].distance(t) / w;
            if e > 0.06 {
                println!(
                    "    {name}: fitted {:.3?} true {t:.3?} ({:.1}%)",
                    fitted[b],
                    e * 100.0
                );
            }
            if e > worst.0 {
                worst = (e, name.clone());
            }
        }
        println!("  worst {}: {:.1}%", worst.1, worst.0 * 100.0);
        worst.0
    }

    #[test]
    fn a_stretched_animal_gets_its_bones_stretched_with_it() {
        for kind in [Wild::Deer, Wild::Wolf, Wild::Boar, Wild::Bear] {
            let (s, p, idx) = body_of(kind);
            let t = landmarks(&p, &idx).expect("template landmarks");
            // Longer, lower and broader than the template.
            let warp = |v: Vec3| Vec3::new(v.x * 1.1, v.y * 0.9, v.z * 1.2);
            let q: Vec<Vec3> = p.iter().map(|v| warp(*v)).collect();
            let m = landmarks(&q, &idx).expect("model landmarks");
            let fitted = fit(&s, &t, &m);
            let truth = |n: &str| s.index_of(n).map(|b| warp(s.rest_model[b].t));
            println!("{}:", kind.name());
            let e = worst(&s, &fitted, &truth, m.withers.y - m.ground);
            assert!(
                e < 0.08,
                "{}: a bone is {:.1}% of withers off",
                kind.name(),
                e * 100.0
            );
        }
    }

    #[test]
    fn a_wolf_rig_fits_a_fox() {
        let (wolf, wp, wi) = body_of(Wild::Wolf);
        let (fox, fp, fi) = body_of(Wild::Fox);
        let t = landmarks(&wp, &wi).expect("wolf");
        let m = landmarks(&fp, &fi).expect("fox");
        let fitted = fit(&wolf, &t, &m);
        // The tails differ in shape (a fox's is longer and bushier): its bones lie along it,
        // spaced differently.
        let truth = |n: &str| {
            (!n.starts_with("tail"))
                .then(|| fox.index_of(n).map(|b| fox.rest_model[b].t))
                .flatten()
        };
        println!("wolf on fox:");
        let e = worst(&wolf, &fitted, &truth, m.withers.y - m.ground);
        assert!(e < 0.12, "a bone is {:.1}% of withers off", e * 100.0);
    }

    #[test]
    fn a_flat_shaded_animal_holds_together_at_its_seams() {
        // Every triangle with its own three vertices (a low-poly model's hard edges, or a
        // generator's UV seams): the copies of one corner must move as one.
        let kind = Wild::Fox;
        let (s, p, idx) = body_of(kind);
        let look = wild::Look::of(kind, kind.name(), 1.0, 7);
        let mut mesh = wild::mesh(kind, 1.0, look);
        let corners: Vec<u32> = mesh.indices.clone();
        mesh.vertices = corners.iter().map(|&i| mesh.vertices[i as usize]).collect();
        mesh.indices = (0..corners.len() as u32).collect();
        let positions: Vec<Vec3> = mesh.vertices.iter().map(|v| v.position).collect();
        let t = landmarks(&p, &idx).expect("template");
        let solid = Solid::new(&positions, &mesh.indices, cell_size(&positions));
        let m = landmarks_in(&solid, &positions).expect("flat-shaded");
        let skeleton = skeleton_at(&s, "fox_flat", &fit(&s, &t, &m)).expect("skeleton");
        let weights = bind(
            &solid,
            &mesh,
            &segments(&skeleton, &m),
            m.withers.y - m.ground,
        );
        let mut first = std::collections::HashMap::new();
        let mut torn = 0;
        for (k, &corner) in corners.iter().enumerate() {
            let w = first.entry(corner).or_insert(weights[k]);
            if *w != weights[k] {
                torn += 1;
            }
        }
        assert_eq!(
            torn,
            0,
            "{torn} of {} corners part from their copies",
            corners.len()
        );
    }

    #[test]
    fn animals_turned_any_way_are_turned_to_face_forward() {
        let (_, p, _) = body_of(Wild::Deer);
        for deg in [0.0f32, 90.0, -90.0, 180.0, 35.0] {
            let q = engine_core::math::Quat::from_rotation_y(deg.to_radians());
            let turned: Vec<Vec3> = p.iter().map(|v| q * *v).collect();
            let yaw = facing(&turned);
            let back = engine_core::math::Quat::from_rotation_y(yaw.to_radians());
            let nose = back * (q * Vec3::new(0.0, 1.4, -1.0));
            assert!(
                nose.z < -0.9 && nose.x.abs() < 0.15,
                "{deg}: turned {yaw}, nose at {nose}"
            );
        }
    }
}
