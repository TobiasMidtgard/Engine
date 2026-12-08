//! Fingers of a hand found on its surface: a generated or scanned hand often hangs curled,
//! its fingers touching, so neither slices across it nor the body's voxels show them apart.
//! The mesh's own surface does (each finger is skin of its own up to the web):
//!
//! - Distances over the surface from the wrist ([`Hand::find`]): each fingertip is a peak.
//! - Sweeping down from the farthest points, the surface grows in pieces round each peak, and
//!   two pieces join at a web (a join tree, persistence by the elder rule). The five pieces
//!   that stand out longest are the thumb (the one that joins nearest the wrist) and the four
//!   fingers, ordered index to little by their distance from the thumb.
//! - Each finger's centre line is the middle of its piece at each distance, web to tip; its
//!   knuckle is a third of that length behind the web; the joints split knuckle-to-tip
//!   45/30/25, so the bones bend where the skin does, curled or straight.
//! - [`Hand::weights`] gives each finger's skin to its own bones by where it lies along the
//!   finger (blended across each joint), and the palm to the hand: no finger drags its
//!   neighbour, and the palm doesn't fold with the fingers.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use engine_core::math::Vec3;

use super::HandFrame;

/// Rounds of averaging weights with neighbours over the hand's surface.
const SMOOTHING: usize = 3;

/// Phalanges' shares of a finger, knuckle to tip.
const PHALANGES: [f32; 3] = [0.45, 0.3, 0.25];

/// How far behind its web a finger's knuckle is, as a share of the web-to-tip length.
const KNUCKLE_BACK: f32 = 1.0 / 3.0;

/// A hand found on the surface.
#[derive(Clone, Debug)]
pub(super) struct Hand {
    /// Thumb then index to little: base or knuckle, two joints, tip.
    pub joints: [[Vec3; 4]; 5],
    /// The (welded) vertices of each digit's free part (beyond its web), same order.
    members: [Vec<u32>; 5],
    /// The vertices of the hand's region not on a digit (the palm and back of the hand).
    palm: Vec<u32>,
    /// The surface's edges among the hand's (welded) vertices.
    adj: std::collections::HashMap<u32, Vec<u32>>,
}

#[derive(PartialEq)]
struct Far(f32, u32);
impl Eq for Far {}
impl PartialOrd for Far {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Far {
    fn cmp(&self, other: &Self) -> Ordering {
        other.0.total_cmp(&self.0)
    }
}

fn find_root(parent: &mut [u32], mut x: u32) -> u32 {
    while parent[x as usize] != x {
        parent[x as usize] = parent[parent[x as usize] as usize];
        x = parent[x as usize];
    }
    x
}

/// One digit's piece in the sweep.
#[derive(Clone, Copy, Debug)]
struct Branch {
    tip: u32,
    tip_d: f32,
    /// Distance at which it joined an older piece (0: it never did).
    death: f32,
    /// The piece it joined.
    into: usize,
}

impl Hand {
    /// Find the hand round `frame` on the mesh (`rep`: each vertex's welded representative).
    pub(super) fn find(
        positions: &[Vec3],
        indices: &[u32],
        rep: &[u32],
        frame: &HandFrame,
    ) -> Option<Hand> {
        let l = frame.length;
        let n = positions.len();
        let along = |i: usize| (positions[i] - frame.wrist).dot(frame.along);
        let inside = |i: usize| {
            let x = positions[i] - frame.wrist;
            let a = x.dot(frame.along);
            a > -0.3 * l && a < 1.5 * l && (x - frame.along * a).length() < 0.8 * l
        };
        // The hand's surface as a graph on welded vertices.
        let mut adj: Vec<Vec<(u32, f32)>> = vec![Vec::new(); n];
        for t in indices.as_chunks::<3>().0 {
            for k in 0..3 {
                let (a, b) = (rep[t[k] as usize], rep[t[(k + 1) % 3] as usize]);
                if a == b || !inside(a as usize) || !inside(b as usize) {
                    continue;
                }
                let d = positions[a as usize].distance(positions[b as usize]);
                adj[a as usize].push((b, d));
                adj[b as usize].push((a, d));
            }
        }
        // Distances over the surface from behind the wrist.
        let mut dist = vec![f32::INFINITY; n];
        let mut heap = BinaryHeap::new();
        for i in 0..n {
            if rep[i] as usize == i && !adj[i].is_empty() && along(i) < -0.1 * l {
                dist[i] = 0.0;
                heap.push(Far(0.0, i as u32));
            }
        }
        while let Some(Far(d, i)) = heap.pop() {
            if d > dist[i as usize] {
                continue;
            }
            for &(j, len) in &adj[i as usize] {
                let nd = d + len;
                if nd < dist[j as usize] {
                    dist[j as usize] = nd;
                    heap.push(Far(nd, j));
                }
            }
        }
        let mut order: Vec<u32> = (0..n as u32)
            .filter(|&i| dist[i as usize].is_finite() && along(i as usize) > 0.2 * l)
            .collect();
        if order.len() < 50 {
            return None;
        }
        order.sort_by(|&a, &b| dist[b as usize].total_cmp(&dist[a as usize]));
        // The sweep: pieces grow down from the peaks; at a join the younger piece (lower
        // peak) ends there.
        let mut parent: Vec<u32> = (0..n as u32).collect();
        let mut added = vec![false; n];
        let mut branch_of_root: Vec<usize> = vec![usize::MAX; n];
        let mut branches: Vec<Branch> = Vec::new();
        let mut label = vec![usize::MAX; n];
        for &v in &order {
            let vi = v as usize;
            added[vi] = true;
            let mut roots: Vec<u32> = adj[vi]
                .iter()
                .filter(|(j, _)| added[*j as usize])
                .map(|(j, _)| find_root(&mut parent, *j))
                .collect();
            roots.sort_unstable();
            roots.dedup();
            if roots.is_empty() {
                branch_of_root[vi] = branches.len();
                branches.push(Branch {
                    tip: v,
                    tip_d: dist[vi],
                    death: 0.0,
                    into: usize::MAX,
                });
                label[vi] = branch_of_root[vi];
                continue;
            }
            // The oldest (highest peak) survives.
            roots.sort_by(|&a, &b| {
                let (ba, bb) = (branch_of_root[a as usize], branch_of_root[b as usize]);
                branches[bb].tip_d.total_cmp(&branches[ba].tip_d)
            });
            let elder = roots[0];
            for &r in &roots[1..] {
                let b = branch_of_root[r as usize];
                branches[b].death = dist[vi];
                branches[b].into = branch_of_root[elder as usize];
                parent[r as usize] = elder;
            }
            parent[vi] = elder;
            label[vi] = branch_of_root[elder as usize];
        }
        // The five digits: the pieces that stand out longest (at least a sixth of the hand).
        let mut digits: Vec<usize> = (0..branches.len())
            .filter(|&b| branches[b].tip_d - branches[b].death >= l / 6.0)
            .collect();
        digits.sort_by(|&a, &b| {
            let pa = branches[a].tip_d - branches[a].death;
            let pb = branches[b].tip_d - branches[b].death;
            pb.total_cmp(&pa)
        });
        if digits.len() < 5 {
            return None;
        }
        digits.truncate(5);
        // The oldest piece runs on into the palm: its free part ends where the first of the
        // others joins it.
        let elder = digits[0];
        let first_join = digits[1..]
            .iter()
            .map(|&b| branches[b].death)
            .fold(0.0, f32::max);
        let end = |b: usize| {
            if b == elder {
                first_join
            } else {
                branches[b].death
            }
        };
        // The thumb joins nearest the wrist.
        let thumb = *digits[1..]
            .iter()
            .min_by(|&&a, &&b| branches[a].death.total_cmp(&branches[b].death))?;
        // Small pieces (a nail's edge, a second bump on a fingertip) belong to the digit they
        // joined, if they joined it beyond its web.
        let digit_of = |mut b: usize| -> Option<usize> {
            let first = b;
            while !digits.contains(&b) {
                b = branches[b].into;
                if b == usize::MAX {
                    return None;
                }
            }
            (first == b || branches[first].death >= end(b)).then_some(b)
        };
        let owner: Vec<Option<usize>> = (0..branches.len()).map(digit_of).collect();
        // Each digit's free part and its centre line: the middle of its piece in bands of
        // distance, web to tip.
        let band = 0.03 * l;
        let mut free: Vec<(usize, Vec<u32>, Vec<Vec3>)> = Vec::new();
        for &b in &digits {
            let lo = end(b);
            let members: Vec<u32> = order
                .iter()
                .copied()
                .filter(|&v| {
                    let own = label[v as usize];
                    own != usize::MAX && owner[own] == Some(b) && dist[v as usize] >= lo
                })
                .collect();
            let bins = (((branches[b].tip_d - lo) / band).ceil() as usize).max(1);
            let mut sums = vec![(Vec3::ZERO, 0usize); bins];
            for &v in &members {
                let k = (((dist[v as usize] - lo) / band) as usize).min(bins - 1);
                sums[k].0 += positions[v as usize];
                sums[k].1 += 1;
            }
            let mut curve: Vec<Vec3> = sums
                .iter()
                .filter(|s| s.1 > 0)
                .map(|s| s.0 / s.1 as f32)
                .collect();
            let tip = positions[branches[b].tip as usize];
            curve.push(tip);
            if curve.len() < 3 {
                return None;
            }
            free.push((b, members, curve));
        }
        // Thumb first, then the fingers by their webs' distance from the thumb's.
        let thumb_web = free.iter().find(|f| f.0 == thumb)?.2[0];
        let mut fingers: Vec<&(usize, Vec<u32>, Vec<Vec3>)> =
            free.iter().filter(|f| f.0 != thumb).collect();
        fingers.sort_by(|a, b| {
            a.2[0]
                .distance(thumb_web)
                .total_cmp(&b.2[0].distance(thumb_web))
        });
        let thumb = free.iter().find(|f| f.0 == thumb)?;
        let mut joints = [[Vec3::ZERO; 4]; 5];
        let mut members: [Vec<u32>; 5] = std::array::from_fn(|_| Vec::new());
        for (k, f) in std::iter::once(thumb).chain(fingers).enumerate() {
            joints[k] = if k == 0 {
                thumb_joints(&f.2, frame.along)
            } else {
                finger_joints(&f.2, frame.along)
            };
            members[k] = f.1.clone();
        }
        let on_digit: std::collections::HashSet<u32> = members.iter().flatten().copied().collect();
        let palm = order
            .iter()
            .copied()
            .filter(|v| !on_digit.contains(v))
            .collect();
        let mut near: std::collections::HashMap<u32, Vec<u32>> = std::collections::HashMap::new();
        for &v in &order {
            near.insert(
                v,
                adj[v as usize]
                    .iter()
                    .map(|e| e.0)
                    .filter(|&j| along(j as usize) > 0.2 * l && dist[j as usize].is_finite())
                    .collect(),
            );
        }
        Some(Hand {
            joints,
            members,
            palm,
            adj: near,
        })
    }

    /// Weights for the hand's (welded) vertices: (vertex, [(bone slot, weight)]), where the
    /// bone slots are 0 the hand and 1 + 3 × digit + phalanx the digits' bones.
    pub(super) fn weights(&self, positions: &[Vec3]) -> Vec<(u32, Vec<(usize, f32)>)> {
        let mut out = Vec::new();
        for (d, members) in self.members.iter().enumerate() {
            let j = self.joints[d];
            for &v in members {
                let p = positions[v as usize];
                // The nearest bone, and across each joint a blend over a fifth of the
                // shorter bone either side.
                let (k, t) = (0..3)
                    .map(|k| (k, segment_t(p, j[k], j[k + 1])))
                    .min_by(|a, b| {
                        let da = p.distance(j[a.0].lerp(j[a.0 + 1], a.1));
                        let db = p.distance(j[b.0].lerp(j[b.0 + 1], b.1));
                        da.total_cmp(&db)
                    })
                    .expect("three bones");
                let slot = |k: usize| 1 + 3 * d + k;
                let mut w = vec![(slot(k), 1.0)];
                let blend = 0.2;
                if t < blend {
                    let x = 0.5 + 0.5 * t / blend;
                    let before = if k == 0 { 0 } else { slot(k - 1) };
                    w = vec![(slot(k), x), (before, 1.0 - x)];
                } else if t > 1.0 - blend && k < 2 {
                    let x = 0.5 + 0.5 * (1.0 - t) / blend;
                    w = vec![(slot(k), x), (slot(k + 1), 1.0 - x)];
                }
                out.push((v, w));
            }
        }
        for &v in &self.palm {
            out.push((v, vec![(0, 1.0)]));
        }
        // A few rounds of averaging with the neighbours over the surface soften each digit's
        // edge against the palm (fingers that touch share no edges, so stay apart).
        let at: std::collections::HashMap<u32, usize> =
            out.iter().enumerate().map(|(k, (v, _))| (*v, k)).collect();
        for _ in 0..SMOOTHING {
            let next: Vec<(u32, Vec<(usize, f32)>)> = out
                .iter()
                .map(|(v, w)| {
                    let mut sum: Vec<(usize, f32)> = w.iter().map(|&(s, x)| (s, x)).collect();
                    let around: Vec<usize> = self.adj[v]
                        .iter()
                        .filter_map(|j| at.get(j).copied())
                        .collect();
                    let share = 1.0 / around.len().max(1) as f32;
                    for &k in &around {
                        for &(s, x) in &out[k].1 {
                            match sum.iter_mut().find(|e| e.0 == s) {
                                Some(e) => e.1 += x * share,
                                None => sum.push((s, x * share)),
                            }
                        }
                    }
                    let total: f32 = sum.iter().map(|e| e.1).sum::<f32>().max(1e-6);
                    (*v, sum.into_iter().map(|(s, x)| (s, x / total)).collect())
                })
                .collect();
            out = next;
        }
        out
    }
}

/// Where along `a → b` the point nearest `p` is (0..1).
fn segment_t(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let ab = b - a;
    ((p - a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0)
}

fn length(curve: &[Vec3]) -> f32 {
    curve.windows(2).map(|w| (w[1] - w[0]).length()).sum()
}

/// A finger's knuckle (a third of its free length behind the web, back along the hand: the
/// web's own slice of skin is lopsided, so its direction there is not the finger's) and
/// joints, at the phalanges' shares of knuckle-to-tip.
fn finger_joints(curve: &[Vec3], along: Vec3) -> [Vec3; 4] {
    let span = length(curve);
    let knuckle = curve[0] - along * (span * KNUCKLE_BACK);
    let mut full = vec![knuckle];
    full.extend_from_slice(curve);
    let total = length(&full);
    let mut out = [knuckle, Vec3::ZERO, Vec3::ZERO, *curve.last().expect("tip")];
    let mut at = 0.0;
    for k in 1..3 {
        at += PHALANGES[k - 1] * total;
        out[k] = super::point_along(&full, at);
    }
    out
}

/// A thumb's base (in the palm, three quarters of its free length back along the hand from
/// the web), its knuckle at the web, its last joint halfway to the tip, and the tip.
fn thumb_joints(curve: &[Vec3], along: Vec3) -> [Vec3; 4] {
    let span = length(curve);
    [
        curve[0] - along * (0.75 * span),
        curve[0],
        super::point_along(curve, 0.5 * span),
        *curve.last().expect("tip"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat hand hanging down (along −Y) as one sheet of 2 mm squares: forearm, palm, four
    /// fingers apart from each other and a thumb out to +X; returns it with the fingers'
    /// (centre x, tip depth below the wrist), index first.
    fn sheet() -> (Vec<Vec3>, Vec<u32>, [(f32, f32); 4]) {
        let fingers = [
            (0.033, 0.18),
            (0.011, 0.19),
            (-0.011, 0.185),
            (-0.033, 0.165),
        ];
        let inside = |x: f32, a: f32| {
            (a < 0.0 && a > -0.06 && x.abs() < 0.04)
                || ((0.0..=0.1).contains(&a) && x.abs() <= 0.045)
                || (x > 0.045 && x < 0.1 && a > 0.02 && a < 0.04)
                || fingers
                    .iter()
                    .any(|&(c, tip)| a > 0.1 && a < tip && (x - c).abs() < 0.008)
        };
        let step = 0.002;
        let (nx, na) = (110, 130);
        let mut index = vec![u32::MAX; (nx + 1) * (na + 1)];
        let mut positions = Vec::new();
        let corner = |i: usize, k: usize| (-0.05 + i as f32 * step, -0.06 + k as f32 * step);
        let mut indices = Vec::new();
        for k in 0..na {
            for i in 0..nx {
                let (x, a) = corner(i, k);
                if !inside(x + 0.5 * step, a + 0.5 * step) {
                    continue;
                }
                let mut quad = [0u32; 4];
                for (q, (di, dk)) in [(0, 0), (1, 0), (1, 1), (0, 1)].into_iter().enumerate() {
                    let at = (k + dk) * (nx + 1) + i + di;
                    if index[at] == u32::MAX {
                        let (x, a) = corner(i + di, k + dk);
                        index[at] = positions.len() as u32;
                        positions.push(Vec3::new(x, -a, 0.0));
                    }
                    quad[q] = index[at];
                }
                indices.extend_from_slice(&[quad[0], quad[1], quad[2], quad[0], quad[2], quad[3]]);
            }
        }
        (positions, indices, fingers)
    }

    #[test]
    fn a_hand_sheet_shows_its_thumb_and_fingers_in_order() {
        let (positions, indices, fingers) = sheet();
        let rep: Vec<u32> = (0..positions.len() as u32).collect();
        let frame = HandFrame {
            wrist: Vec3::ZERO,
            length: 0.19,
            along: Vec3::NEG_Y,
            thumb: Vec3::X,
            palm: Vec3::Z,
            knuckles: Vec3::new(0.0, -0.1, 0.0),
        };
        let hand = Hand::find(&positions, &indices, &rep, &frame).expect("a hand");
        let thumb_tip = hand.joints[0][3];
        assert!(thumb_tip.x > 0.09, "thumb tip at {thumb_tip:?}");
        for (k, &(x, tip)) in fingers.iter().enumerate() {
            let j = hand.joints[k + 1];
            assert!(
                (j[3].x - x).abs() <= 0.0081 && (j[3].y + tip).abs() < 0.006,
                "finger {k}: tip {:?}, wanted x {x}, depth {tip}",
                j[3]
            );
            // (A square-ended strip's farthest point is a corner: within its half width.)
            // The knuckle sits in the palm behind the web; the joints go on down the finger.
            assert!(
                j[0].y > -0.1 && j[0].y < -0.05,
                "finger {k}: knuckle {:?}",
                j[0]
            );
            assert!(j[0].y > j[1].y && j[1].y > j[2].y && j[2].y > j[3].y);
        }
        // Each finger's skin on its own bones, the palm on the hand.
        let w = hand.weights(&positions);
        let slot_of = |p: Vec3| {
            let v = positions.iter().position(|q| q.distance(p) < 1e-4).unwrap() as u32;
            let (_, ws) = w.iter().find(|e| e.0 == v).unwrap();
            ws.iter()
                .copied()
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap()
                .0
        };
        assert_eq!(slot_of(Vec3::new(0.0, -0.05, 0.0)), 0, "palm");
        assert_eq!(
            slot_of(Vec3::new(0.012, -0.186, 0.0)),
            1 + 3 * 2 + 2,
            "middle fingertip"
        );
        assert_eq!(
            slot_of(Vec3::new(-0.034, -0.104, 0.0)),
            1 + 3 * 4,
            "little finger base"
        );
    }
}
