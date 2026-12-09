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

use engine_core::math::{Vec2, Vec3};

#[cfg(test)]
use super::bind;
use super::{Solid, bind_dense, bind_finish, bounds};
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
    /// Each leg's depth (front to back) at the top of its centre line.
    pub leg_depth: [f32; 4],
    /// The top of the back just behind the front legs and just in front of the hind legs.
    pub withers: Vec3,
    pub croup: Vec3,
    /// Tip of the nose; the hindmost point (tail or rump).
    pub nose: Vec3,
    pub rear: Vec3,
    /// Where the tail leaves the rump (the rump's hind end when there is no tail).
    pub tail_root: Vec3,
    /// Each hind leg's hock, on the leg's centre (left, right): the height where the leg's
    /// front edge lies furthest back, between the cannon sloping one way below it and the
    /// gaskin sloping the other above.
    pub hocks: [Option<Vec3>; 2],
    /// Down the body's middle line, from the nose back: (z, top, bottom) of the uppermost
    /// solid stretch (the neck's or the head's at the front, the trunk's behind; ears and
    /// antlers stand off the middle line).
    pub spine: Vec<(f32, f32, f32)>,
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

    /// The top and bottom of the [`Self::spine`] at `z` (the nearest end's beyond it).
    fn spine_at(&self, z: f32) -> Option<(f32, f32)> {
        let t = &self.spine;
        let (first, last) = (t.first()?, t.last()?);
        if z <= first.0 {
            return Some((first.1, first.2));
        }
        if z >= last.0 {
            return Some((last.1, last.2));
        }
        let k = t.iter().position(|p| p.0 >= z)?;
        let (a, b) = (t[k - 1], t[k]);
        let f = (z - a.0) / (b.0 - a.0).max(1e-6);
        Some((a.1 + (b.1 - a.1) * f, a.2 + (b.2 - a.2) * f))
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
    // Each leg's front edge (z) at each of its points after the foot.
    let mut fronts: [Vec<f32>; 4] = std::array::from_fn(|_| vec![f32::NAN]);
    let mut leg_depth = [0.0f32; 4];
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
            fronts[i].push(p.lo.z);
            leg_depth[i] = d;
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
    // The tail's root: going back from the hind legs, where the body above the legs has
    // thinned to under a third of the trunk's thickest slice (the rump has ended; a bushy
    // tail may thicken again further back); the rump's end when it never does.
    // A slice's cell count and its point: centred across, halfway between the slice's
    // middle and its top (a tail leaves the upper rump, not its middle).
    let slice = |z: f32| -> (usize, Vec3) {
        let mut n = 0;
        let mut sum = Vec3::ZERO;
        let mut top = f32::MIN;
        for c in &cells {
            if (c.z - z).abs() <= 0.5 * s.h && c.y > above {
                n += 1;
                sum += *c;
                top = top.max(c.y);
            }
        }
        if n == 0 {
            return (0, Vec3::ZERO);
        }
        let mean = sum / n as f32;
        (n, Vec3::new(mean.x, 0.5 * (mean.y + top), mean.z))
    };
    let thickest = {
        let mut best = 0;
        let mut z = front_z;
        while z <= hind_z {
            best = best.max(slice(z).0);
            z += s.h;
        }
        best
    };
    let tail_root = {
        let mut z = hind_z;
        let mut last = slice(z);
        let thin = loop {
            let next = slice(z + s.h);
            if next.0 == 0 {
                break None;
            }
            if next.0 * 3 < thickest {
                break Some(next.1);
            }
            last = next;
            z += s.h;
        };
        thin.unwrap_or(last.1)
    };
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
    // The hocks: the front edge furthest back (smoothed over three rows) between 15% and
    // half of the withers' height.
    let tall = withers.y - ground;
    let hocks: [Option<Vec3>; 2] = std::array::from_fn(|side| {
        let (track, front) = (&legs[2 + side], &fronts[2 + side]);
        (1..track.len().saturating_sub(1))
            .filter(|&k| {
                let y = track[k].y - ground;
                y >= 0.15 * tall && y <= 0.5 * tall
            })
            .map(|k| (k, (front[k - 1] + front[k] + front[k + 1]) / 3.0))
            .filter(|(_, z)| z.is_finite())
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(k, _)| track[k])
    });
    // The spine: down the middle line (three cells wide), the uppermost solid stretch.
    let mut spine: Vec<(f32, f32, f32)> = Vec::new();
    if let Some(mid) = s.index_at(Vec3::new(centre, ground + 0.5 * s.h, lo.z)) {
        let cx = s.coords(mid)[0];
        let xs = cx.saturating_sub(1)..=(cx + 1).min(s.n[0] - 1);
        for z in 0..s.n[2] {
            let full = |y: usize| xs.clone().any(|x| s.solid(s.index([x, y, z])));
            let Some(top) = (0..s.n[1]).rev().find(|&y| full(y)) else {
                continue;
            };
            let mut bottom = top;
            while bottom > 0 && full(bottom - 1) {
                bottom -= 1;
            }
            let at = |y: usize| s.center(s.index([cx, y, z]));
            spine.push((at(top).z, at(top).y + 0.5 * s.h, at(bottom).y - 0.5 * s.h));
        }
    }
    Ok(Landmarks {
        ground,
        feet: feet.map(|f| Vec3::new(f.x, ground, f.z)),
        legs,
        leg_depth,
        withers,
        croup,
        nose,
        rear,
        tail_root,
        hocks,
        spine,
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
    // The tail starts at the model's tail root and reaches its rear (a stub on a model
    // without a tail), its bones keeping the template's lie.
    if let Some(first) = template.index_of("tail_1") {
        // The template's tail sits where its own body thins, give or take what the
        // finder misses on it; the model's gets the same, wherever its rump ends.
        let root = out[first];
        let to = m.tail_root + (root - warp(t.tail_root));
        // Stretched to the model's rear only when its tail reaches clearly further or less
        // far back than the warped template's (the warp already scales a tail of like
        // build). Measured along the body: a hanging tail's tip may sit below the cut
        // the rear is found above.
        let span = (warp(t.rear).z - root.z).max(1e-4);
        let k = (m.rear.z - to.z).max(0.02 * span) / span;
        let k = if (0.75..=1.33).contains(&k) { 1.0 } else { k };
        for (b, name) in template.names.iter().enumerate() {
            if name.starts_with("tail") {
                out[b] = to + (out[b] - root) * k;
            }
        }
    }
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
    neck_to_model(template, t, m, &mut out);
    hocks_to_model(template, t, m, &warp, &mut out);
    out
}

/// The neck's bones and the head on the model's neck. The head goes as far back from the
/// model's nose (along the neck's middle) as the template's is from its own, scaled with the body
/// (its height and length): a head held out level, as a grazing or trotting horse's, keeps its
/// length where the warp alone would set the poll back on the neck. The neck's bones keep
/// their share of the way from the neck's base to the head, and each sits as far up the
/// model's neck (or head) as the template's in its own, measured down the middle line
/// ([`Landmarks::spine`]). Whatever hangs from them (jaw, ears) moves with them.
fn neck_to_model(template: &Skeleton, t: &Landmarks, m: &Landmarks, out: &mut [Vec3]) {
    let chain: Vec<usize> = (0..template.len())
        .filter(|&b| {
            let n = template.names[b].as_str();
            n.starts_with("neck") || n == "head"
        })
        .collect();
    let (Some(&base), Some(&head)) = (chain.first(), chain.last()) else {
        return;
    };
    let ky = (m.withers.y - m.ground) / (t.withers.y - t.ground).max(1e-4);
    let tall = m.withers.y - m.ground;
    let rest = |b: usize| template.rest_model[b].t;
    let middle = |l: &Landmarks, z: f32| l.spine_at(z).map(|(top, bottom)| 0.5 * (top + bottom));
    // The head's place along the model: its length back from the nose, scaled with the
    // body's size (its height and its length between the feet).
    let kz = (m.hind_z() - m.front_z()) / (t.hind_z() - t.front_z()).max(1e-4);
    let length = Vec2::new(rest(head).y - t.nose.y, rest(head).z - t.nose.z).length()
        * (ky * kz.max(0.0)).sqrt();
    let nose = Vec2::new(m.nose.y, m.nose.z);
    let step = 0.005 * tall;
    let mut head_z = None;
    let mut z = m.nose.z;
    while z < out[base].z {
        if let Some(y) = middle(m, z)
            && (Vec2::new(y, z) - nose).length() >= length
        {
            head_z = Some(z);
            break;
        }
        z += step;
    }
    let before = out.to_vec();
    let (tz0, tz1) = (rest(base).z, rest(head).z);
    for &b in &chain {
        if let Some(hz) = head_z
            && b != base
            && (tz1 - tz0).abs() > 1e-4
        {
            let k = (rest(b).z - tz0) / (tz1 - tz0);
            out[b].z = out[base].z + k * (hz - out[base].z);
        }
        let tp = rest(b);
        if let (Some((tt, tb)), Some((mt, mb))) = (t.spine_at(tp.z), m.spine_at(out[b].z)) {
            let f = ((tp.y - tb) / (tt - tb).max(1e-4)).clamp(0.0, 1.0);
            out[b].y = mb + f * (mt - mb);
        }
    }
    // Jaw and ears: as the bone they hang from moved.
    let mut delta: Vec<Option<Vec3>> = vec![None; out.len()];
    for b in 0..template.len() {
        if chain.contains(&b) {
            delta[b] = Some(out[b] - before[b]);
        } else if let Some(d) = template.parents[b].and_then(|p| delta[p as usize]) {
            delta[b] = Some(d);
            out[b] += d;
        }
    }
}

/// A template hip joint higher than this share of the withers' height is taken down to
/// [`HIP_HEIGHT`] on a model (a horse's hip joint sits about there, below the point of hip).
const HIGH_HIP: f32 = 0.84;
const HIP_HEIGHT: f32 = 0.68;

/// A hip set high in the template (our deer's sits at the top of the rump, which suits the
/// deer's own body) comes down to where a hip joint sits on a model, so its croup stays with
/// the loin when the thigh swings far at the canter and gallop instead of tearing with it.
/// The stifle and hock keep their places.
fn lower_high_hips(template: &Skeleton, m: &Landmarks, out: &mut [Vec3]) {
    let tall = m.withers.y - m.ground;
    for side in ["l", "r"] {
        let Some(hip) = template.index_of(&format!("hind_upper_{side}")) else {
            continue;
        };
        if out[hip].y - m.ground > HIGH_HIP * tall {
            out[hip].y = m.ground + HIP_HEIGHT * tall;
        }
    }
}

/// Moves each hind hock to the model's own (a horse's sits lower on the leg than a deer's):
/// the hock goes where the model's leg shows it, give or take what the finder misses on the
/// template, and the stifle keeps its place in the hip, stifle and hock triangle. Kinds
/// whose own hock the finder misses (a bear's heel on the ground) keep the plain fit.
fn hocks_to_model(
    template: &Skeleton,
    t: &Landmarks,
    m: &Landmarks,
    warp: &dyn Fn(Vec3) -> Vec3,
    out: &mut [Vec3],
) {
    let ky = (m.withers.y - m.ground) / (t.withers.y - t.ground).max(1e-4);
    let w = (t.withers.y - t.ground).max(1e-4);
    for (side, sfx) in ["l", "r"].into_iter().enumerate() {
        let bone = |part: &str| template.index_of(&format!("hind_{part}_{sfx}"));
        let (Some(hip), Some(stifle), Some(hock)) = (bone("upper"), bone("lower"), bone("cannon"))
        else {
            continue;
        };
        let (Some(found_t), Some(found_m)) = (t.hocks[side], m.hocks[side]) else {
            continue;
        };
        let rest = |b: usize| template.rest_model[b].t;
        let miss = rest(hock).y - found_t.y;
        if miss.abs() > 0.12 * w {
            continue;
        }
        let y = found_m.y + miss * ky;
        let (Some(c), Some(tc)) = (m.leg_at(2 + side, y), t.leg_at(2 + side, rest(hock).y)) else {
            continue;
        };
        // As far off the leg's centre as the template's hock is off its own (a heel).
        let off = warp(rest(hock)) - warp(tc);
        let to = Vec3::new(c.x + off.x, y, c.z + off.z);
        // The stifle: the template's hip-to-stifle offset in the frame of hip-to-hock (as
        // warped, before the leg's centre line moved them: up by the trunk the centre line
        // is the thigh's, which would put the stifle under the hip), side on (x is kept),
        // turned and scaled to the new hip-to-hock.
        let (h, s0) = (out[hip], out[stifle]);
        let side_on = |v: Vec3| Vec2::new(v.z, v.y);
        let (a, b) = (side_on(warp(rest(hock)) - warp(rest(hip))), side_on(to - h));
        let s0w = warp(rest(stifle)) - warp(rest(hip));
        if a.length() < 1e-4 || b.length() < 1e-4 {
            continue;
        }
        let rot = Vec2::from_angle(b.to_angle() - a.to_angle()) * (b.length() / a.length());
        let st = rot.rotate(side_on(s0w));
        out[stifle] = Vec3::new(s0.x, h.y + st.y, h.z + st.x);
        out[hock] = to;
    }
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
                // To the loin, or (a rig with one trunk bone, as the horse's) the tail's
                // root, so the croup stays with the trunk.
                let to = find("loin").or_else(|| find("tail_1")).map_or(head, at);
                out.push((b, from, to));
                continue;
            }
            // The loin weighs the croup back to the tail's root: else the rump goes to the
            // tail (and swings with it) and to the thighs.
            "loin" => find("tail_1").map_or(head, at),
            "head" => m.nose,
            "jaw" => head.lerp(m.nose, 0.7),
            _ if ["foot_l", "foot_r", "hoof_l", "hoof_r"]
                .iter()
                .any(|f| name.ends_with(f)) =>
            {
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
    let mut at = fit(template, &t, &m);
    lower_high_hips(template, &m, &mut at);
    let skeleton = skeleton_at(template, name, &at)?;
    let bones = segments(&skeleton, &m);
    let size = (m.rear.z - m.nose.z).max(m.withers.y - m.ground);
    let mut dense = bind_dense(&solid, &model.mesh, &bones, size);
    let own = follow_file_weights(
        &model.mesh,
        &model.skeleton,
        &m,
        &skeleton,
        &bones,
        &mut dense,
    );
    keep_legs_off_belly(&model.mesh, &m, &skeleton, &bones, !own, &mut dense);
    let weights = bind_finish(&model.mesh, &bones, size, dense);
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

/// The parts of an animal rig a model's own bones are matched to: the four legs (gait
/// order), the trunk, the neck with the head, and the tail.
const PARTS: usize = 7;

fn part_of(name: &str) -> usize {
    if let Some(leg) = leg_of(name) {
        leg
    } else if name.starts_with("neck") || name == "head" || name == "jaw" || name.starts_with("ear")
    {
        5
    } else if name.starts_with("tail") {
        6
    } else {
        4
    }
}

/// Which part of the body each of a rigged model's own bones moves (indices into
/// `mesh.joints`), found from its rig: each foot's bone is the one nearest the foot, the leg
/// is that bone and its ancestors up to where they join another leg's (and anything below),
/// and the rest are trunk, neck or tail by where most of their skin lies (`mass`: each file
/// bone's skin summed over the voxels' reading of each part). A leg's bone that starts on
/// the body's middle line (a pelvis, a shoulder blade) moves the trunk too. None when the rig
/// doesn't show four legs.
fn file_parts(
    mesh: &crate::skin::SkinnedMesh,
    file: &Skeleton,
    m: &Landmarks,
    mass: &[[f32; PARTS]],
) -> Option<Vec<[bool; PARTS]>> {
    let nf = mesh.joints.len();
    // The file's joints in the file skeleton, and where they stand in the bind pose.
    let node: Vec<Option<usize>> = mesh.joints.iter().map(|n| file.index_of(n)).collect();
    let at: Vec<Vec3> = mesh
        .inverse_bind
        .iter()
        .map(|ib| ib.inverse().w_axis.truncate())
        .collect();
    if at.len() != nf {
        return None;
    }
    let ancestors = |n: usize| {
        let mut out = Vec::new();
        let mut x = file.parents[n].map(usize::from);
        while let Some(p) = x {
            out.push(p);
            x = file.parents[p].map(usize::from);
        }
        out
    };
    let mut foot = [0usize; 4];
    for (leg, f) in m.feet.iter().enumerate() {
        foot[leg] = (0..nf)
            .filter(|&j| node[j].is_some())
            .min_by(|&a, &b| at[a].distance(*f).total_cmp(&at[b].distance(*f)))?;
    }
    for a in 0..4 {
        for b in a + 1..4 {
            if foot[a] == foot[b] {
                return None;
            }
        }
    }
    // Each leg: the foot's node and its ancestors below the first one another leg shares.
    let mut leg_nodes: Vec<Vec<usize>> = Vec::new();
    let mut middle: Vec<usize> = Vec::new();
    for leg in 0..4 {
        let start = node[foot[leg]]?;
        let others: Vec<Vec<usize>> = (0..4)
            .filter(|&o| o != leg)
            .map(|o| {
                let n = node[foot[o]].expect("checked");
                let mut v = ancestors(n);
                v.push(n);
                v
            })
            .collect();
        // A bone starting on the body's middle line (a pelvis, or a shoulder blade from the
        // spine) moves the trunk's skin as well as the leg's.
        let side_of = |n: usize| {
            mesh.joints
                .iter()
                .position(|j| *j == file.names[n])
                .is_none_or(|j| (at[j].x - m.centre).abs() >= 0.35 * m.flank)
        };
        let mut chain = vec![start];
        for p in ancestors(start) {
            if others.iter().any(|o| o.contains(&p)) {
                break;
            }
            if !side_of(p) {
                middle.push(p);
            }
            chain.push(p);
        }
        leg_nodes.push(chain);
    }
    let leg_of_node = |n: usize| {
        let mut x = Some(n);
        while let Some(y) = x {
            if let Some(leg) = leg_nodes.iter().position(|c| c.contains(&y)) {
                return Some(leg);
            }
            x = file.parents[y].map(usize::from);
        }
        None
    };
    Some(
        (0..nf)
            .map(|j| {
                let mut a = [false; PARTS];
                if let Some(leg) = node[j].and_then(leg_of_node) {
                    a[leg] = true;
                    a[4] = node[j].is_some_and(|n| middle.contains(&n));
                    return a;
                }
                let rest = &mass[j][4..];
                let best = (0..3)
                    .max_by(|&x, &y| rest[x].total_cmp(&rest[y]))
                    .unwrap_or(0);
                a[4 + best] = true;
                a
            })
            .collect(),
    )
}

/// Takes the legs' hold off the trunk between them: skin further in than a leg's inner
/// edge (behind a foreleg, in front of a hind leg), above the leg's lower part, goes over
/// to the trunk within a tenth of the withers' height. Without it the belly follows the
/// upper legs, and folds into a hard ridge at the canter and gallop as they swing far.
/// Likewise the croup over each hip joint (the pelvis, part of the trunk) goes over to the
/// trunk from a little below the hip to a sixth of the withers' height higher, and the
/// buttock behind it half over: else the rump humps and creases as the thigh swings. With
/// `croup` false (a model whose own weights already drew the haunch's border), only the
/// belly.
fn keep_legs_off_belly(
    mesh: &crate::skin::SkinnedMesh,
    m: &Landmarks,
    skeleton: &Skeleton,
    bones: &[(usize, Vec3, Vec3)],
    croup: bool,
    w: &mut [f32],
) {
    let nb = bones.len();
    if nb == 0 {
        return;
    }
    let tall = (m.withers.y - m.ground).max(1e-4);
    let part: Vec<usize> = bones
        .iter()
        .map(|b| part_of(&skeleton.names[b.0]))
        .collect();
    let trunk: Vec<usize> = (0..nb).filter(|&b| part[b] == 4).collect();
    if trunk.is_empty() {
        return;
    }
    let tops: [Option<Vec3>; 4] = std::array::from_fn(|l| m.legs[l].last().copied());
    // Each hind leg's hip joint: the head of its highest bone.
    let hips: [Option<Vec3>; 4] = std::array::from_fn(|l| {
        (croup && l >= 2)
            .then(|| {
                bones
                    .iter()
                    .zip(&part)
                    .filter(|(_, p)| **p == l)
                    .map(|(b, _)| b.1)
                    .max_by(|a, b| a.y.total_cmp(&b.y))
            })
            .flatten()
    });
    let smooth = |t: f32| {
        let t = t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    for (i, v) in mesh.vertices.iter().enumerate() {
        let p = v.position;
        let row = &mut w[i * nb..(i + 1) * nb];
        let mut freed = 0.0;
        for (leg, top) in tops.iter().enumerate() {
            let Some(top) = top else { continue };
            // Over the hip: the trunk's from a little below the joint. Behind it, down to
            // the gaskin: half the trunk's (the hamstrings run from the pelvis), so the
            // buttock doesn't swing round with the thigh as one block.
            let croup = hips[leg].map_or(1.0, |hip| {
                let over = 1.0 - smooth((p.y - hip.y + 0.04 * tall) / (0.16 * tall));
                let behind = if p.y > hip.y - 0.3 * tall {
                    let fade = smooth((p.y - (hip.y - 0.3 * tall)) / (0.1 * tall));
                    1.0 - 0.5 * fade * smooth((p.z - hip.z) / (0.15 * tall))
                } else {
                    1.0
                };
                over.min(behind)
            });
            let r = 0.5 * m.leg_depth[leg];
            let into = if leg < 2 {
                p.z - (top.z + r)
            } else {
                (top.z - r) - p.z
            };
            let belly = if p.y < top.y - 0.15 * tall || into <= 0.0 {
                1.0
            } else {
                1.0 - smooth(into / (0.1 * tall))
            };
            let keep = belly * croup;
            if keep >= 1.0 {
                continue;
            }
            for b in (0..nb).filter(|&b| part[b] == leg) {
                freed += row[b] * (1.0 - keep);
                row[b] *= keep;
            }
        }
        if freed <= 0.0 {
            continue;
        }
        let held: f32 = trunk.iter().map(|&b| row[b]).sum();
        if held > 1e-6 {
            for &b in &trunk {
                row[b] += freed * row[b] / held;
            }
        } else {
            // The nearest trunk bone takes it all.
            let near = trunk
                .iter()
                .copied()
                .min_by(|&a, &b| {
                    let d = |k: usize| {
                        let (_, h, e) = bones[k];
                        let ab = e - h;
                        let t = ((p - h).dot(ab) / ab.length_squared().max(1e-8)).clamp(0.0, 1.0);
                        (h + ab * t).distance(p)
                    };
                    d(a).total_cmp(&d(b))
                })
                .expect("trunk bone");
            row[near] += freed;
        }
    }
}

/// Where a rigged model's own skin weights say which part of the body each vertex belongs
/// to, keep it there: the voxels place the rig's bones well but blur the parts together (a
/// thigh bone reaching into the belly, a shoulder into the chest), while a generator's or an
/// artist's weights draw those borders with the body's shape. `w` is [`bind_dense`]'s,
/// changed in place; nothing changes for a model without bones of its own (or whose rig
/// doesn't show four legs). Each vertex shares its weight among its file bones' parts
/// ([`file_parts`]), and within each part the voxels choose the bones.
fn follow_file_weights(
    mesh: &crate::skin::SkinnedMesh,
    file: &Skeleton,
    m: &Landmarks,
    skeleton: &Skeleton,
    bones: &[(usize, Vec3, Vec3)],
    w: &mut [f32],
) -> bool {
    let nf = mesh.joints.len();
    let nb = bones.len();
    if nf < 4 || nb == 0 {
        return false;
    }
    let part: Vec<usize> = bones
        .iter()
        .map(|b| part_of(&skeleton.names[b.0]))
        .collect();
    let reading = |w: &[f32], i: usize| {
        let mut r = [0.0f32; PARTS];
        for b in 0..nb {
            r[part[b]] += w[i * nb + b];
        }
        r
    };
    let skin = |i: usize| {
        let v = &mesh.vertices[i];
        (0..4)
            .map(move |k| (v.joints[k] as usize, v.weights[k]))
            .filter(move |&(j, x)| x > 0.0 && j < nf)
    };
    let mut mass = vec![[0.0f32; PARTS]; nf];
    for i in 0..mesh.vertices.len() {
        let r = reading(w, i);
        for (j, x) in skin(i) {
            for p in 0..PARTS {
                mass[j][p] += x * r[p];
            }
        }
    }
    let Some(allowed) = file_parts(mesh, file, m, &mass) else {
        return false;
    };
    for i in 0..mesh.vertices.len() {
        let r = reading(w, i);
        let mut share = [0.0f32; PARTS];
        for (j, x) in skin(i) {
            let a = &allowed[j];
            let here: f32 = (0..PARTS).filter(|&p| a[p]).map(|p| r[p]).sum();
            let there: f32 = (0..PARTS).filter(|&p| a[p]).map(|p| mass[j][p]).sum();
            for p in (0..PARTS).filter(|&p| a[p]) {
                share[p] += x * if here > 1e-6 {
                    r[p] / here
                } else {
                    mass[j][p] / there.max(1e-12)
                };
            }
        }
        let total: f32 = share.iter().sum();
        if total <= 0.0 {
            continue;
        }
        for b in 0..nb {
            let p = part[b];
            w[i * nb + b] = if r[p] > 1e-12 {
                w[i * nb + b] / r[p] * share[p] / total
            } else {
                0.0
            };
        }
    }
    true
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
    fn a_rigged_animal_keeps_its_own_legs_trunk_and_tail_apart() {
        // A deer's own body and skin weights as a generator's rigged model would bring them:
        // its bones renamed to say nothing (j0, j1...), fitted onto the deer's rig.
        let kind = Wild::Deer;
        let (s, p, idx) = body_of(kind);
        let look = wild::Look::of(kind, kind.name(), 1.0, 7);
        let mesh = wild::mesh(kind, 1.0, look);
        let opaque: Vec<String> = (0..s.len()).map(|b| format!("j{b}")).collect();
        let file = Skeleton::from_parts(
            "file",
            opaque.clone(),
            s.parents.to_vec(),
            s.rest.to_vec(),
            None,
        );
        let file_part: Vec<usize> = mesh.joints.iter().map(|n| part_of(n)).collect();
        let mut renamed = mesh.clone();
        renamed.joints = mesh
            .joints
            .iter()
            .map(|n| opaque[s.index_of(n).expect("joint")].clone())
            .collect();
        renamed.inverse_bind = mesh
            .joints
            .iter()
            .map(|n| {
                s.rest_model[s.index_of(n).expect("joint")]
                    .inverse()
                    .to_mat4()
            })
            .collect();
        let mut model = ImportedModel {
            skeleton: file,
            mesh: renamed,
            materials: Vec::new(),
            images: Vec::new(),
            clips: Vec::new(),
            clip_info: Vec::new(),
            unit_scale: 1.0,
        };
        rig(&mut model, &s, (&p, &idx), "deer_file").expect("rigged");
        // Skin that was wholly one leg's, or wholly the trunk's, stays in that part.
        let mut wrong = 0;
        let mut whole = 0;
        for (before, after) in mesh.vertices.iter().zip(&model.mesh.vertices) {
            let parts: Vec<usize> = (0..4)
                .filter(|&k| before.weights[k] > 0.0)
                .map(|k| file_part[before.joints[k] as usize])
                .collect();
            let Some(&part) = parts.first() else { continue };
            if parts.iter().any(|&x| x != part) || part > 4 {
                continue;
            }
            whole += 1;
            let away: f32 = (0..4)
                .filter(|&k| part_of(&model.skeleton.names[after.joints[k] as usize]) != part)
                .map(|k| after.weights[k])
                .sum();
            if away > 0.05 {
                wrong += 1;
            }
        }
        assert!(whole > 1000, "{whole} vertices wholly in one part");
        assert!(
            wrong * 100 < whole,
            "{wrong} of {whole} vertices left their leg or the trunk"
        );
    }

    #[test]
    fn a_hock_lower_on_the_leg_is_found_there() {
        // The deer with its hind legs' lower part squashed: the hock comes down to 75% of
        // its height (a horse's sits lower than a deer's), the leg above stretched to meet
        // the thigh, which stays.
        let kind = Wild::Deer;
        let (s, p, idx) = body_of(kind);
        let t = landmarks(&p, &idx).expect("template landmarks");
        let w = t.withers.y - t.ground;
        let hock = s.rest_model[s.index_of("hind_cannon_l").expect("hock")].t;
        let h = hock.y - t.ground;
        let k = 0.75;
        let mid = 0.5 * (t.front_z() + t.hind_z());
        let q: Vec<Vec3> = p
            .iter()
            .map(|v| {
                let y = v.y - t.ground;
                if v.z < mid || y >= 2.0 * h {
                    return *v;
                }
                let y2 = if y < h {
                    y * k
                } else {
                    y - (1.0 - k) * h * (2.0 * h - y) / h
                };
                Vec3::new(v.x, t.ground + y2, v.z)
            })
            .collect();
        let m = landmarks(&q, &idx).expect("model landmarks");
        let fitted = fit(&s, &t, &m);
        for side in ["l", "r"] {
            let b = s.index_of(&format!("hind_cannon_{side}")).expect("hock");
            let got = fitted[b].y - m.ground;
            let want = k * h;
            assert!(
                (got - want).abs() < 0.05 * w,
                "{side} hock fitted {got:.3} above the ground, the squashed leg's at {want:.3} (was {h:.3})"
            );
            // The stifle stays ahead of the hip and the hock (the leg bends forward there).
            let st = fitted[s.index_of(&format!("hind_lower_{side}")).expect("stifle")];
            let hip = fitted[s.index_of(&format!("hind_upper_{side}")).expect("hip")];
            assert!(
                st.z < hip.z && st.z < fitted[b].z,
                "{side} stifle {st:.3?} not forward"
            );
        }
    }

    #[test]
    fn the_belly_between_the_legs_stays_with_the_trunk() {
        // The deer's body with no bones of its own, rigged: skin under the trunk between the
        // fore and hind legs moves with the trunk, not with the legs.
        let kind = Wild::Deer;
        let (s, p, idx) = body_of(kind);
        let look = wild::Look::of(kind, kind.name(), 1.0, 7);
        let mut mesh = wild::mesh(kind, 1.0, look);
        mesh.joints.clear();
        mesh.inverse_bind.clear();
        let mut model = ImportedModel {
            skeleton: Skeleton::from_parts("file", Vec::new(), Vec::new(), Vec::new(), None),
            mesh,
            materials: Vec::new(),
            images: Vec::new(),
            clips: Vec::new(),
            clip_info: Vec::new(),
            unit_scale: 1.0,
        };
        let m = rig(&mut model, &s, (&p, &idx), "deer_bare").expect("rigged");
        // From a tenth of the withers' height behind the forelegs' back edges to as far in
        // front of the hind legs' front edges, up to just above where the legs join.
        let w = m.withers.y - m.ground;
        let edge = |l: usize, sign: f32| {
            let top = m.legs[l].last().expect("leg top");
            top.z + sign * 0.5 * m.leg_depth[l]
        };
        let front = edge(0, 1.0).max(edge(1, 1.0)) + 0.1 * w;
        let hind = edge(2, -1.0).min(edge(3, -1.0)) - 0.1 * w;
        let tops: Vec<f32> = m
            .legs
            .iter()
            .filter_map(|l| l.last().map(|p| p.y))
            .collect();
        let top = tops.iter().copied().fold(f32::MIN, f32::max);
        let mut n = 0;
        let mut worst = 0.0f32;
        for v in &model.mesh.vertices {
            let p = v.position;
            if p.z < front || p.z > hind || p.y > top + 0.08 * w {
                continue;
            }
            let legs: f32 = (0..4)
                .filter(|&k| v.weights[k] > 0.0)
                .filter(|&k| leg_of(&model.skeleton.names[v.joints[k] as usize]).is_some())
                .map(|k| v.weights[k])
                .sum();
            n += 1;
            worst = worst.max(legs);
        }
        assert!(n > 50, "{n} belly vertices");
        assert!(
            worst < 0.1,
            "a belly vertex is {:.0}% on a leg",
            worst * 100.0
        );
    }

    #[test]
    fn a_tail_starts_where_the_rump_ends() {
        for kind in [Wild::Deer, Wild::Wolf, Wild::Fox] {
            let (s, p, idx) = body_of(kind);
            let m = landmarks(&p, &idx).expect("landmarks");
            let root = s.rest_model[s.index_of("tail_1").expect("tail")].t;
            let off = m.tail_root.distance(root) / (m.withers.y - m.ground);
            assert!(
                off < 0.15,
                "{}: tail root found at {:.3?}, the rig's at {root:.3?}",
                kind.name(),
                m.tail_root
            );
        }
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
