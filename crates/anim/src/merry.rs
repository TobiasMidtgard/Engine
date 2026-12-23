//! Merrymaking ([`crate::build::humanoid`]'s `dance`, `pipe`, `clap` and `count`): the
//! layers ease in and out, and dancers side by side in a ring take each other's hands.
//!
//! Hands are joined in pairs: a dancer's left hand with the right hand of the dancer on its
//! left, when that one has it on its right and their shoulders are within both arms' reach.
//! The two hands meet between their shoulders, hanging low (lower the closer they stand) and
//! a little ahead toward the ring's middle; each arm is drawn there by two-bone IK, so the
//! joined hands go round with the ring's steps.

use std::collections::HashMap;

use engine_core::prelude::*;
use engine_world::animation::AnimationParams;

use crate::animator::Animator;
use crate::build::humanoid::{
    DANCING, HAND, HOLDING_HANDS, LOWER_ARM, MERRY, RING_SECS, UPPER_ARM,
};
use crate::ik::{Limb, rest_hinge, to_model, two_bone_live};
use crate::retarget::GRIP_SIDED;

/// How quickly dancing, piping, clapping or counting comes on or goes, s (time constant).
pub const EASE: f32 = 0.3;

/// Half the distance between two joined wrists, m (for a body of the humanoid's size).
pub const JOIN_GAP: f64 = 0.05;
/// How far ahead of the shoulders (toward the ring's middle) joined hands are, m.
pub const JOIN_AHEAD: f64 = 0.1;
/// The share of an arm's length from shoulder to joined hand (the elbow a little bent).
pub const JOIN_REACH: f64 = 0.9;
/// Joined hands stay this many shoulder half widths out from either body's middle.
pub const HIP_CLEAR: f64 = 1.8;
/// How far held hands close round each other (0..1).
pub const HOLD_GRIP: f32 = 0.65;

/// Ease each person's merrymaking layers toward the game's parameters.
pub(crate) fn ease_merry(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    for (mut params, local) in &mut q {
        let dt = time.delta_for(local);
        let k = 1.0 - (-dt / EASE).exp();
        for (game, eased) in MERRY {
            let (want, now) = (params.get(game).clamp(0.0, 1.0), params.get(eased));
            if want == now {
                continue;
            }
            let next = if (want - now).abs() < 0.002 {
                want
            } else {
                now + (want - now) * k
            };
            params.set(eased, next);
        }
    }
}

/// Where a dancer stands, for pairing: its feet, its right (world, flat), its shoulders and
/// its arms' length (world).
#[derive(Debug, Clone, Copy)]
pub struct DancerSpot {
    pub at: DVec3,
    pub right: DVec3,
    pub shoulders: [DVec3; 2],
    pub reach: f64,
}

fn flat(v: DVec3) -> DVec3 {
    DVec3::new(v.x, 0.0, v.z)
}

/// Hand-holding pairs among `dancers`: `(a, b)` joins `a`'s left hand with `b`'s right,
/// nearest first, each hand once.
pub fn pair_up(dancers: &[DancerSpot]) -> Vec<(usize, usize)> {
    let mut candidates = Vec::new();
    for (a, da) in dancers.iter().enumerate() {
        for (b, db) in dancers.iter().enumerate() {
            if a == b {
                continue;
            }
            let d = flat(db.at - da.at);
            let Some(u) = d.try_normalize() else {
                continue;
            };
            // `b` on `a`'s left, `a` on `b`'s right.
            if u.dot(flat(da.right).normalize_or_zero()) > -0.35
                || u.dot(flat(db.right).normalize_or_zero()) > -0.35
            {
                continue;
            }
            let gap = (da.shoulders[0] - db.shoulders[1]).length();
            if gap < 0.97 * (da.reach + db.reach) {
                candidates.push((gap, a, b));
            }
        }
    }
    candidates.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut left = vec![false; dancers.len()];
    let mut right = vec![false; dancers.len()];
    let mut out = Vec::new();
    for (_, a, b) in candidates {
        if !left[a] && !right[b] {
            left[a] = true;
            right[b] = true;
            out.push((a, b));
        }
    }
    out
}

/// Where `a`'s left wrist and `b`'s right wrist go to hold hands, and the point between
/// them. `scale` is the bodies' size against the humanoid's; `ahead` the way the pair faces.
/// The hands meet as low as both arms reach (each to [`JOIN_REACH`] of its length from its
/// shoulder, the shoulders taken a little ahead): straight below the shorter arm's shoulder
/// if the longer arm gets there, else the lowest point both reach (a child and a grown-up
/// meet nearer the child, the grown-up's arm reaching down and across to it).
pub fn joined_wrists(a: &DancerSpot, b: &DancerSpot, ahead: DVec3, scale: f64) -> [DVec3; 3] {
    let push = flat(ahead).normalize_or_zero() * JOIN_AHEAD * scale;
    let (sa, sb) = (a.shoulders[0] + push, b.shoulders[1] + push);
    let (ra, rb) = (JOIN_REACH * a.reach, JOIN_REACH * b.reach);
    let meet = lowest_shared(sa, ra, sb, rb);
    // Clear of both bodies: no nearer either's middle than [`HIP_CLEAR`] of its shoulders'
    // half width (two walking close, a grown-up leading a child, would meet at the hip).
    let across = flat(sb - sa).normalize_or_zero();
    let along = |p: DVec3| flat(p).dot(across);
    let clear = |d: &DancerSpot| HIP_CLEAR * 0.5 * (d.shoulders[1] - d.shoulders[0]).length();
    let (lo, hi) = (along(a.at) + clear(a), along(b.at) - clear(b));
    let m = along(meet);
    let want = if lo <= hi {
        m.clamp(lo, hi)
    } else {
        0.5 * (lo + hi)
    };
    let meet = meet + across * (want - m);
    let u = (sb - sa).normalize_or_zero();
    let gap = JOIN_GAP * scale;
    [meet - u * gap, meet + u * gap, meet]
}

/// The lowest point inside both balls (centre, radius); for balls apart, the point between
/// them each radius's share of the way.
fn lowest_shared(a: DVec3, ra: f64, b: DVec3, rb: f64) -> DVec3 {
    let d = (b - a).length();
    if d >= ra + rb || d < 1e-6 {
        return a + (b - a) * (ra / (ra + rb).max(1e-6));
    }
    for (c, r, o, ro) in [(a, ra, b, rb), (b, rb, a, ra)] {
        let low = c - DVec3::Y * r;
        if (low - o).length() <= ro {
            return low;
        }
    }
    // On the circle where the spheres cross, its lowest point.
    let n = (b - a) / d;
    let x = ((d * d + ra * ra - rb * rb) / (2.0 * d)).clamp(-ra, ra);
    let rho = (ra * ra - x * x).max(0.0).sqrt();
    let down = DVec3::NEG_Y - n * n.dot(DVec3::NEG_Y);
    a + n * x + down.normalize_or_zero() * rho
}

/// Two holding hands face to face, no further apart than this (m).
pub const FACE_TO_FACE_M: f64 = 1.6;
/// The hands meet for the ring this far below the middle of the shoulders (m, a standard
/// body).
pub const RING_DROP: f64 = 0.2;

/// The weight of the ring hands, `t` s into giving it: in, held, out.
fn ring_weight(t: f64) -> f64 {
    let s = |x: f64| {
        let x = x.clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    };
    s(t / 0.6) * (1.0 - s((t - (RING_SECS as f64 - 0.7)) / 0.6))
}

/// The weight of a pair's hold: full while their shoulders are well within reach.
fn hold_weight(a: &DancerSpot, b: &DancerSpot) -> f32 {
    let r = (a.shoulders[0] - b.shoulders[1]).length() / (a.reach + b.reach);
    let t = ((r - 0.88) / 0.09).clamp(0.0, 1.0);
    (1.0 - t * t * (3.0 - 2.0 * t)) as f32
}

/// Dancers side by side in a ring take hands, and so does anyone holding hands with the one
/// beside them; two holding hands face to face join right hands, or, while one gives the
/// other a ring, the giver's right and the other's left, up at the chest (after the clips,
/// before the head looks).
pub(crate) fn join_hands(
    mut q: Query<(Entity, &mut Animator, &GlobalTransform, &AnimationParams)>,
    rites: Option<Res<crate::rites::Rites>>,
) {
    let ringing = |e: Entity| {
        rites
            .as_deref()
            .and_then(|r| r.ring(e))
            .map(|t| ring_weight(t as f64))
    };
    let mut found: Vec<(Entity, f32, DancerSpot, DVec3, f64)> = Vec::new();
    let mut holding: Vec<bool> = Vec::new();
    for (e, mut animator, gt, params) in &mut q {
        let hold = params
            .get(HOLDING_HANDS)
            .max(ringing(e).map_or(0.0, |_| 1.0));
        let w = params.get(DANCING).max(hold);
        if w <= 0.01 || !animator.posed() {
            continue;
        }
        let s = animator.skeleton.clone();
        let Some(arms) = arm_bones(&s) else {
            continue;
        };
        animator.refresh_model();
        let scale = gt.scale().x as f64;
        let [u, l, h] = arms[0];
        let reach = ((s.rest_model[l].t - s.rest_model[u].t).length()
            + (s.rest_model[h].t - s.rest_model[l].t).length()) as f64
            * scale;
        let hips = s.index_of("hips").map_or(1.0, |i| s.rest_model[i].t.y) as f64;
        let spot = DancerSpot {
            at: gt.translation(),
            right: (gt.rotation() * Vec3::X).as_dvec3(),
            shoulders: [0, 1].map(|side| animator.bone_world(gt, arms[side][0]).0),
            reach,
        };
        let forward = (gt.rotation() * Vec3::NEG_Z).as_dvec3();
        found.push((e, w, spot, forward, hips * scale / 0.98));
        holding.push(hold > 0.01);
    }
    if found.len() < 2 {
        return;
    }
    let spots: Vec<DancerSpot> = found.iter().map(|f| f.2).collect();
    let mut goals: HashMap<Entity, [Option<(DVec3, f32)>; 2]> = HashMap::new();
    for (a, b) in pair_up(&spots) {
        let (fa, fb) = (&found[a], &found[b]);
        let w = fa.1.min(fb.1) * hold_weight(&fa.2, &fb.2);
        if w <= 0.01 {
            continue;
        }
        let scale = 0.5 * (fa.4 + fb.4);
        let [wa, wb, _] = joined_wrists(&fa.2, &fb.2, fa.3 + fb.3, scale);
        goals.entry(fa.0).or_default()[0] = Some((wa, w));
        goals.entry(fb.0).or_default()[1] = Some((wb, w));
    }
    // Face to face.
    for a in 0..found.len() {
        for b in a + 1..found.len() {
            if !(holding[a] && holding[b]) {
                continue;
            }
            let (fa, fb) = (&found[a], &found[b]);
            let d = flat(fb.2.at - fa.2.at);
            let dist = d.length();
            if !(0.3..FACE_TO_FACE_M).contains(&dist)
                || flat(fa.3)
                    .normalize_or_zero()
                    .dot(flat(fb.3).normalize_or_zero())
                    > -0.5
                || flat(fa.3).normalize_or_zero().dot(d / dist) < 0.7
            {
                continue;
            }
            let scale = 0.5 * (fa.4 + fb.4);
            let base = fa.1.min(fb.1);
            let ring = ringing(fa.0)
                .map(|w| (fa, fb, w))
                .or_else(|| ringing(fb.0).map(|w| (fb, fa, w)));
            // The right hands, low between them; while a ring is given the giver's right
            // goes up to meet the other's left at the chest instead.
            let (sa, sb) = (fa.2.shoulders[1], fb.2.shoulders[1]);
            let (ra, rb) = (JOIN_REACH * fa.2.reach, JOIN_REACH * fb.2.reach);
            let meet = lowest_shared(sa, ra, sb, rb);
            let u = (sb - sa).normalize_or_zero() * JOIN_GAP * scale;
            let mut held = [(fa.0, meet - u), (fb.0, meet + u)];
            let r = ring.map_or(0.0, |r| r.2);
            if let Some((giver, other, _)) = ring {
                let (sg, so) = (giver.2.shoulders[1], other.2.shoulders[0]);
                let up = (sg + so) * 0.5 - DVec3::Y * RING_DROP * scale;
                let v = (so - sg).normalize_or_zero() * JOIN_GAP * scale * 0.6;
                let held_by_giver = held.iter_mut().find(|h| h.0 == giver.0).unwrap();
                held_by_giver.1 = held_by_giver.1.lerp(up - v, r);
                goals.entry(other.0).or_default()[0] = Some((up + v, base * r as f32));
            }
            for (e, wrist) in held {
                let giving = ring.is_some_and(|g| g.0.0 == e);
                let w = if giving {
                    base
                } else {
                    base * (1.0 - r) as f32
                };
                goals.entry(e).or_default()[1] = Some((wrist, w));
            }
        }
    }
    for (e, hands) in goals {
        let Ok((_, mut animator, gt, _)) = q.get_mut(e) else {
            continue;
        };
        let s = animator.skeleton.clone();
        let Some(arms) = arm_bones(&s) else {
            continue;
        };
        let mut edit = animator.edit();
        for (side, goal) in hands.into_iter().enumerate() {
            let Some((wrist, w)) = goal else { continue };
            let [u, l, h] = arms[side];
            let sign = [-1.0, 1.0][side];
            let limb = Limb {
                weight: w,
                hinge: rest_hinge(&s, u, l, Vec3::Z),
                ..Limb::animated(Vec3::new(0.5 * sign, -0.4, 0.75))
            };
            two_bone_live(&mut edit, u, l, h, to_model(gt, wrist), limb);
        }
        // The held hands close round each other.
        for (side, goal) in hands.into_iter().enumerate() {
            let Some((_, w)) = goal else { continue };
            let (name, grip) = (GRIP_SIDED[side], HOLD_GRIP * w);
            match animator.curves.iter_mut().find(|(n, _)| n == name) {
                Some((_, v)) => *v = v.max(grip),
                None => animator.curves.push((name.into(), grip)),
            }
        }
    }
}

/// Each arm's upper arm, forearm and hand, if the skeleton is a humanoid's.
fn arm_bones(s: &crate::Skeleton) -> Option<[[usize; 3]; 2]> {
    let one = |side: usize| {
        Some([
            s.index_of(UPPER_ARM[side])?,
            s.index_of(LOWER_ARM[side])?,
            s.index_of(HAND[side])?,
        ])
    };
    Some([one(0)?, one(1)?])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `n` dancers round a ring of radius `r`, facing its middle.
    fn ring(n: usize, r: f64) -> Vec<DancerSpot> {
        (0..n)
            .map(|i| {
                let a = i as f64 / n as f64 * std::f64::consts::TAU;
                let at = DVec3::new(a.cos() * r, 0.0, a.sin() * r);
                let forward = -at.normalize();
                let right = DVec3::new(-forward.z, 0.0, forward.x);
                DancerSpot {
                    at,
                    right,
                    shoulders: [-1.0, 1.0].map(|s| at + right * 0.18 * s + DVec3::Y * 1.45),
                    reach: 0.54,
                }
            })
            .collect()
    }

    #[test]
    fn a_ring_of_dancers_holds_hands_all_round() {
        for (n, r) in [(6, 0.9), (8, 1.25), (12, 1.8)] {
            let d = ring(n, r);
            let pairs = pair_up(&d);
            assert_eq!(pairs.len(), n, "{n} dancers, {pairs:?}");
            for &(a, b) in &pairs {
                // Neighbours round the ring.
                assert!(
                    (a + 1) % n == b || (b + 1) % n == a,
                    "{a} and {b} of {n} hold hands"
                );
                let ahead = -(d[a].at + d[b].at);
                let [wa, wb, meet] = joined_wrists(&d[a], &d[b], ahead, 1.0);
                assert!((wa - wb).length() < 0.12, "wrists together");
                for (spot, side, w) in [(&d[a], 0, wa), (&d[b], 1, wb)] {
                    let from = (w - spot.shoulders[side]).length();
                    assert!(from < spot.reach, "{n}: reach {from}");
                }
                assert!(meet.y < 1.25, "hands held low: {}", meet.y);
            }
        }
    }

    #[test]
    fn a_child_and_a_grown_up_meet_within_both_arms_reach() {
        let mut d = ring(8, 1.3);
        // The child on the grown-up's left (index 1 is on 0's left).
        let child = &mut d[1];
        for s in &mut child.shoulders {
            s.y = 1.05;
        }
        child.reach = 0.4;
        assert!(pair_up(&d).contains(&(0, 1)));
        let ahead = -(d[0].at + d[1].at);
        let [wa, wb, meet] = joined_wrists(&d[0], &d[1], ahead, 1.0);
        assert!((wa - d[0].shoulders[0]).length() < 0.54);
        assert!((wb - d[1].shoulders[1]).length() < 0.4);
        assert!(
            meet.y < 1.2,
            "the child's arm isn't up over its head: {}",
            meet.y
        );
    }

    #[test]
    fn walking_close_beside_a_child_the_hands_meet_between_them_not_at_the_hip() {
        // A grown-up walking ahead (-z) with a child 0.6 m to its left.
        let grown = DancerSpot {
            at: DVec3::ZERO,
            right: DVec3::X,
            shoulders: [-1.0, 1.0].map(|s| DVec3::new(0.19 * s, 1.45, 0.0)),
            reach: 0.6,
        };
        let child = DancerSpot {
            at: DVec3::new(-0.6, 0.0, 0.0),
            right: DVec3::X,
            shoulders: [-1.0, 1.0].map(|s| DVec3::new(-0.6 + 0.14 * s, 1.05, 0.0)),
            reach: 0.44,
        };
        let d = [grown, child];
        assert_eq!(pair_up(&d), vec![(0, 1)]);
        let [_, _, meet] = joined_wrists(&d[0], &d[1], DVec3::NEG_Z, 1.0);
        assert!(
            meet.x < -0.19 * HIP_CLEAR + 1e-9,
            "clear of the grown-up: {meet}"
        );
        assert!(
            meet.x > -0.6 + 0.14 * HIP_CLEAR - 1e-9,
            "clear of the child: {meet}"
        );
        assert!(meet.y < 1.05, "below the child's shoulder: {meet}");
    }

    #[test]
    fn people_back_to_back_or_far_apart_do_not_hold_hands() {
        let mut d = ring(2, 0.4);
        // Back to back.
        for x in &mut d {
            x.right = -x.right;
        }
        assert!(pair_up(&d).is_empty());
        let d = ring(4, 3.0);
        assert!(pair_up(&d).is_empty(), "too far apart");
    }
}
