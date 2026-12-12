//! Robes, skirts and long coats on imported people: cloth that hangs round both legs.
//!
//! A generator (or an artist in a hurry) weights a robe to the thighs and shins under it, so
//! the cloth between the legs stretches and the front panel kicks up with each knee like a
//! plate of armour. Here the robe is found from the body's shape (below the hips, one solid
//! slice holds both legs), and its surface is handed to a ring of [`CHAINS`] bone chains
//! hanging from the hips to the hem. Spring chains ([`crate::procedural::spring`]) swing them,
//! and capsules on the thighs and shins push them aside, so the robe sways, trails a stride
//! and is pushed out by each knee instead of riding on it. The legs that show (a gap in a
//! coat, boots below the hem) keep their own weights: a point stays on its leg in proportion
//! to how close it lies to the leg's bones.

use std::f32::consts::TAU;

use engine_core::math::{Quat, Vec3};
use engine_core::prelude::*;

use super::Solid;
use crate::animator::Animator;
use crate::procedural::spring::{SpringChainDef, SpringCollider};
use crate::skeleton::Skeleton;
use crate::skin::SkinnedMesh;
use crate::xform::{Xf, rotation_between};

/// Chains round the body.
pub const CHAINS: usize = 8;
/// Bones in each chain, hips to hem.
pub const LEVELS: usize = 3;

/// A robe found on a body (model space, facing −Z).
#[derive(Debug, Clone, PartialEq)]
pub struct Skirt {
    /// Per chain (round from the front-left, see [`direction`]): its joints from the hips
    /// down, then the tip at the hem.
    pub chains: Vec<[Vec3; LEVELS + 1]>,
    /// Height where the chains hang from (the hip joints) and of the hem.
    pub top: f32,
    pub hem: f32,
    /// Under the hem, slices (height, then the box round each piece of the body holding a
    /// leg) a cell apart: what lies in them is leg (trousers, boots), what hangs apart robe.
    pub under: Vec<(f32, Vec<(Vec3, Vec3)>)>,
    /// The voxel size the slices were cut at (m).
    pub cell: f32,
}

/// A robe's bones and how they swing, for a person's logic skeleton.
#[derive(Debug, Clone, PartialEq)]
pub struct SkirtRig {
    pub chains: Vec<SpringChainDef>,
    pub colliders: Vec<SpringCollider>,
    pub drive: SkirtDrive,
}

/// Lays a robe's chains on the legs before the springs add their lag, so the cloth goes where
/// the legs go, a stride never opens a gap under the hem, and a seated or kneeling body's robe
/// lies along the thighs instead of standing off them. Down to the knees each chain joint
/// rides on the thighs (in proportion to how close the chain hangs to each), as if stitched
/// to them where it lies at rest; below the knees it hangs from the joint above, with the
/// flare it has at rest, turned with the hips, and rests on the ground rather than going
/// through it (a kneeling body's hem).
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SkirtDrive {
    pub hips: String,
    /// Left and right thigh bones.
    pub thighs: [String; 2],
    pub chains: Vec<DrapedChain>,
    /// Joints at rest lower than this (model space, the knees) hang instead of riding.
    pub knee: f32,
    /// The ground (model space) a hanging joint rests on.
    pub floor: f32,
    /// How near a leg (m) a joint hangs at rest to be kept off it.
    pub reach: f32,
    /// Left and right shin and foot bones: a joint is kept as far from each leg as it hangs
    /// at rest (less a little), so a leg swinging back doesn't push through the cloth.
    pub shins: [String; 2],
    pub feet: [String; 2],
}

/// One chain of a [`SkirtDrive`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DrapedChain {
    /// Its bones from the hips down.
    pub bones: Vec<String>,
    /// How much it rides on the left and right thigh (they add up to 1).
    pub thighs: [f32; 2],
    /// Its joints at rest (model space), from the top, then the tip at the hem.
    pub rest: Vec<Vec3>,
}

/// Lay the robes' chains on the legs ([`SkirtDrive`]).
pub(crate) fn skirt_drive_system(mut q: Query<(&mut Animator, &SkirtDrive)>) {
    for (mut animator, drive) in &mut q {
        if !animator.posed() {
            continue;
        }
        let skeleton = animator.skeleton.clone();
        let (Some(hips), Some(l), Some(r)) = (
            skeleton.index_of(&drive.hips),
            skeleton.index_of(&drive.thighs[0]),
            skeleton.index_of(&drive.thighs[1]),
        ) else {
            continue;
        };
        // Each thigh from rest to now (model space): a point stitched to it goes along.
        let carry = |a: &Animator, b: usize| a.model[b].mul(&skeleton.rest_model[b].inverse());
        let thighs = [carry(&animator, l), carry(&animator, r)];
        // The hips' turn about the vertical, for the hanging cloth's flare.
        let yaw = {
            let f = animator.model[hips].r * skeleton.rest_model[hips].r.conjugate() * Vec3::NEG_Z;
            let f = Vec3::new(f.x, 0.0, f.z);
            if f.length_squared() > 1e-6 {
                rotation_between(Vec3::NEG_Z, f.normalize())
            } else {
                Quat::IDENTITY
            }
        };
        // The legs' bones now and at rest (thigh, then shin, each side).
        let leg_bones: Vec<usize> = [&drive.thighs, &drive.shins, &drive.feet]
            .iter()
            .flat_map(|n| n.iter().filter_map(|b| skeleton.index_of(b)))
            .collect();
        let segments = |m: &dyn Fn(usize) -> Vec3| -> Vec<(Vec3, Vec3)> {
            if leg_bones.len() != 6 {
                return Vec::new();
            }
            let [tl, tr, sl, sr, fl, fr] = std::array::from_fn(|i| m(leg_bones[i]));
            vec![(tl, sl), (tr, sr), (sl, fl), (sr, fr)]
        };
        let now = segments(&|b| animator.model[b].t);
        let rest_legs = segments(&|b| skeleton.rest_model[b].t);
        let mut edit = animator.edit();
        for chain in &drive.chains {
            let bones: Vec<usize> = chain
                .bones
                .iter()
                .filter_map(|b| skeleton.index_of(b))
                .collect();
            if bones.len() != chain.bones.len() || chain.rest.len() != bones.len() + 1 {
                continue;
            }
            // Where each joint goes: on the thighs, or hanging from the one above.
            let mut target = vec![edit.position(bones[0]); chain.rest.len()];
            for k in 1..chain.rest.len() {
                let rest = chain.rest[k];
                target[k] = if rest.y >= drive.knee {
                    thighs[0].transform_point(rest) * chain.thighs[0]
                        + thighs[1].transform_point(rest) * chain.thighs[1]
                } else {
                    let d = rest - chain.rest[k - 1];
                    let flat = yaw * Vec3::new(d.x, 0.0, d.z);
                    let mut p = target[k - 1] + flat + Vec3::new(0.0, d.y, 0.0);
                    if p.y < drive.floor {
                        // On the ground: what would hang below it lies out along the floor.
                        let above = (target[k - 1].y - drive.floor).max(0.0);
                        let out = (d.length().powi(2) - above * above).max(0.0).sqrt();
                        let dir = Vec3::new(flat.x, 0.0, flat.z).normalize_or(yaw * Vec3::NEG_Z);
                        p = target[k - 1] + dir * out - Vec3::new(0.0, above, 0.0);
                    }
                    p
                };
                // Kept off each leg it hangs near at rest: nearly as far from the thighs, and
                // a little further from the shins (the cloth between this joint and the next
                // runs straight, so a shin swinging forward would bulge through it).
                for (n, ((a0, b0), (a, b))) in rest_legs.iter().zip(&now).enumerate() {
                    let keep = if n < 2 { 0.9 } else { 1.15 } * segment_distance(rest, *a0, *b0);
                    if keep > drive.reach {
                        continue;
                    }
                    let ab = *b - *a;
                    let t =
                        ((target[k] - *a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0);
                    let q = *a + ab * t;
                    let d = target[k] - q;
                    if d.length() < keep {
                        target[k] = q + d.normalize_or(Vec3::NEG_Z) * keep;
                    }
                }
            }
            // Aim each bone at its joint below, the top first.
            for (k, &bone) in bones.iter().enumerate() {
                let here = edit.position(bone);
                let child = if k + 1 < bones.len() {
                    edit.position(bones[k + 1])
                } else {
                    let local = skeleton.rest_model[bone]
                        .inverse()
                        .transform_point(chain.rest[k + 1]);
                    edit.model[bone].transform_point(local)
                };
                let from = (child - here).normalize_or(Vec3::NEG_Y);
                let to = (target[k + 1] - here).normalize_or(from);
                edit.rotate_model(bone, rotation_between(from, to));
            }
        }
    }
}

/// A leg at rest: hip, knee and ankle joints (model space).
pub type Leg = [Vec3; 3];

pub fn bone_name(chain: usize, level: usize) -> String {
    format!("skirt_{chain}_{level}")
}

/// Unit direction (XZ) of chain `i` from the robe's axis: chain 0 just left of the front
/// (−Z), then round by the left side to the back and the right.
fn direction(i: usize) -> Vec3 {
    let a = TAU * (i as f32 + 0.5) / CHAINS as f32;
    Vec3::new(-a.sin(), 0.0, -a.cos())
}

/// The angle of `d` (XZ) in chains: 0.5 is chain 0's direction, `CHAINS` all the way round.
fn chains_round(d: Vec3) -> f32 {
    let a = (-d.x).atan2(-d.z).rem_euclid(TAU);
    a / TAU * CHAINS as f32
}

/// Where the leg crosses height `y` (clamped to its hip and ankle).
fn leg_at(leg: &Leg, y: f32) -> Vec3 {
    let [hip, knee, ankle] = *leg;
    if y >= hip.y {
        return hip;
    }
    if y <= ankle.y {
        return ankle;
    }
    let (a, b) = if y >= knee.y {
        (hip, knee)
    } else {
        (knee, ankle)
    };
    a.lerp(b, (a.y - y) / (a.y - b.y).max(1e-6))
}

/// The robe's axis at height `y`: halfway between the legs.
fn axis_at(legs: &[Leg; 2], y: f32) -> Vec3 {
    let c = 0.5 * (leg_at(&legs[0], y) + leg_at(&legs[1], y));
    Vec3::new(c.x, y, c.z)
}

fn segment_distance(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

/// How far a point is from the nearer leg's bones, and that leg's radius there (a thigh's
/// at the hip down to an ankle's: the size of a slim body, so trousers stay on the legs).
fn from_legs(legs: &[Leg; 2], p: Vec3, height: f32) -> (f32, f32) {
    let d = legs
        .iter()
        .map(|l| segment_distance(p, l[0], l[1]).min(segment_distance(p, l[1], l[2])))
        .fold(f32::MAX, f32::min);
    let [hip, knee, ankle] = legs[0];
    let r = if p.y >= knee.y {
        let f = ((p.y - knee.y) / (hip.y - knee.y).max(1e-6)).clamp(0.0, 1.0);
        0.032 + (0.05 - 0.032) * f
    } else {
        let f = ((p.y - ankle.y) / (knee.y - ankle.y).max(1e-6)).clamp(0.0, 1.0);
        0.022 + (0.032 - 0.022) * f
    };
    (d, r * height)
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Find a robe, skirt or long coat on a body standing at rest (`legs` from its rig).
/// `None` for legs that stand apart (trousers, shorts, bare legs) or a hem above the knees.
pub fn find(positions: &[Vec3], indices: &[u32], legs: &[Leg; 2], height: f32) -> Option<Skirt> {
    let top = 0.5 * (legs[0][0].y + legs[1][0].y);
    let knee = 0.5 * (legs[0][1].y + legs[1][1].y);
    let ankle = 0.5 * (legs[0][2].y + legs[1][2].y);
    if !(top > knee && knee > ankle) {
        return None;
    }
    let cell = 0.012 * height;
    let solid = Solid::new(positions, indices, cell);
    // How far the slice reaches out beyond the legs' centres, side to side (m): the pieces
    // round either leg (a robe is one piece round both; its panels below a slit are two).
    let beyond = |y: f32| {
        let (a, b) = (leg_at(&legs[0], y), leg_at(&legs[1], y));
        let (lo, hi) = solid
            .layer(solid.row(y))
            .into_iter()
            .filter(|p| p.holds(a, 0.0) || p.holds(b, 0.0))
            .fold((f32::MAX, f32::MIN), |(lo, hi), p| {
                (lo.min(p.lo.x), hi.max(p.hi.x))
            });
        (hi - lo) - (b.x - a.x).abs()
    };
    // The hem: the lowest slice where one piece still holds both legs (above the ankles).
    let round_both = |y: f32| {
        let (a, b) = (leg_at(&legs[0], y), leg_at(&legs[1], y));
        solid
            .layer(solid.row(y))
            .iter()
            .any(|p| p.holds(a, 0.0) && p.holds(b, 0.0))
    };
    // Cloth out to a hand's breadth (each side) past the thighs, from high on the thigh to
    // just above the knees: trousers, shorts and bare legs fit closer (5-10% of height; a
    // robe stands out 18% or more). Or, for a fitted coat or dress, cloth that closes round
    // both legs together and bridges the gap between them just above the knees.
    let crotch = top - 0.25 * (top - knee);
    let thigh = knee + 0.1 * (top - knee);
    let slices = |from: f32, f: &dyn Fn(f32) -> bool| {
        let mut y = from;
        while y > thigh {
            if !f(y) {
                return false;
            }
            y -= cell;
        }
        true
    };
    // Bridged: straight ahead of and behind the point between the legs there is cloth, either
    // solid from the legs' middle (a robe modelled without legs inside) or a shell beyond a
    // gap (a coat over trousers). Touching knees or thighs meet at a point, with nothing in
    // front of or behind it.
    let bridged = |y: f32| {
        let (a, b) = (leg_at(&legs[0], y), leg_at(&legs[1], y));
        let mid = Vec3::new(0.5 * (a.x + b.x), y, 0.5 * (a.z + b.z));
        let solid_run = 0.8 * 0.032 * height;
        [-1.0f32, 1.0].iter().all(|&side| {
            let mut gap = None;
            let mut z = 0.0;
            while z < 0.2 * height {
                let filled = solid.filled(mid + Vec3::new(0.0, 0.0, side * z));
                match (filled, gap) {
                    (true, Some(_)) => return true,
                    (false, None) if z >= solid_run => return true,
                    (false, None) => gap = Some(z),
                    _ => {}
                }
                z += 0.5 * cell;
            }
            false
        })
    };
    let flared = slices(crotch, &|y| beyond(y) >= 0.14 * height);
    // A fitted coat still stands off the legs further than trousers do (a tenth of the
    // height past the legs' centres each side, trousers 8-9%), and bridges most slices (by
    // the knees the cloth may close in on them).
    let fitted = || {
        let (mut all, mut bridges) = (0, 0);
        let mut y = knee + 0.3 * (top - knee);
        while y > thigh {
            if !round_both(y) || beyond(y) < 0.105 * height {
                return false;
            }
            all += 1;
            bridges += usize::from(bridged(y));
            y -= cell;
        }
        all > 0 && 4 * bridges >= 3 * all
    };
    if !flared && !fitted() {
        return None;
    }
    let mut hem = thigh;
    let mut y = thigh;
    while y > ankle + 0.02 * height {
        if !round_both(y) {
            break;
        }
        hem = y;
        y -= cell;
    }
    // The cloth's distance from the axis round each chain, at each joint's height: the
    // furthest vertex in the chain's slice of the robe.
    let band = 0.025 * height;
    let levels: Vec<f32> = (0..=LEVELS)
        .map(|k| top + (hem - top) * k as f32 / LEVELS as f32)
        .collect();
    let mut reach = [[0.0f32; LEVELS + 1]; CHAINS];
    for p in positions {
        for (k, &ly) in levels.iter().enumerate() {
            if (p.y - ly).abs() > band {
                continue;
            }
            let d = *p - axis_at(legs, ly);
            let flat = Vec3::new(d.x, 0.0, d.z);
            let at = chains_round(flat) - 0.5;
            let i = (at.round() as i64).rem_euclid(CHAINS as i64) as usize;
            reach[i][k] = reach[i][k].max(flat.length());
        }
    }
    let chains = (0..CHAINS)
        .map(|i| {
            std::array::from_fn(|k| {
                let r = if reach[i][k] > 0.0 {
                    reach[i][k]
                } else {
                    0.12 * height
                };
                // Joints just inside the cloth, so the robe wraps round them.
                axis_at(legs, levels[k]) + direction(i) * (r - 0.01 * height).max(0.02 * height)
            })
        })
        .collect();
    // Under the hem, the pieces round the legs.
    let mut under = Vec::new();
    let mut y = hem - cell;
    while y > hem - 0.12 * height && y > ankle {
        let (a, b) = (leg_at(&legs[0], y), leg_at(&legs[1], y));
        let boxes = solid
            .layer(solid.row(y))
            .into_iter()
            .filter(|p| p.holds(a, 0.0) || p.holds(b, 0.0))
            .map(|p| (p.lo, p.hi))
            .collect();
        under.push((y, boxes));
        y -= cell;
    }
    Some(Skirt {
        chains,
        top,
        hem,
        under,
        cell,
    })
}

/// The logic skeleton with the robe's bones added, hanging from `parent` (its hips).
pub fn with_bones(logic: &Skeleton, skirt: &Skirt, parent: &str) -> Skeleton {
    let mut names = logic.names.to_vec();
    let mut parents = logic.parents.to_vec();
    let mut rest = logic.rest.clone();
    let mut model = logic.rest_model.clone();
    let hips = logic.bone(parent);
    for (i, chain) in skirt.chains.iter().enumerate() {
        let mut up = hips;
        for (k, &at) in chain.iter().take(LEVELS).enumerate() {
            let x = Xf::from_t(at);
            names.push(bone_name(i, k));
            parents.push(Some(up as u16));
            rest.push(model[up].inverse().mul(&x));
            model.push(x);
            up = names.len() - 1;
        }
    }
    Skeleton::from_parts(&logic.name, names, parents, rest, None)
}

/// How the robe's chains swing (on `logic` from [`with_bones`]) and the legs they keep out of.
/// Under a generated robe there are no thighs (the mesh is only its outside), so each leg's
/// capsules reach out to the robe's nearest joints at rest: a knee swinging forward carries
/// the cloth in front of it and the boot never shows a cut-off top.
pub fn rig(skirt: &Skirt, legs: &[Leg; 2], height: f32, names: [[&str; 3]; 2]) -> SkirtRig {
    let chains = skirt
        .chains
        .iter()
        .enumerate()
        .map(|(i, c)| SpringChainDef {
            bones: (0..LEVELS).map(|k| bone_name(i, k)).collect(),
            stiffness: 0.07,
            damping: 0.88,
            gravity: 0.6,
            wind: 0.5,
            tip_length: c[LEVELS].distance(c[LEVELS - 1]),
        })
        .collect();
    let nearest = |a: Vec3, b: Vec3, levels: std::ops::RangeInclusive<usize>| {
        skirt
            .chains
            .iter()
            .flat_map(|c| levels.clone().map(move |k| c[k]))
            .map(|p| segment_distance(p, a, b))
            .fold(f32::MAX, f32::min)
            .clamp(0.04 * height, 0.08 * height)
    };
    // How thick a leg is just under the hem (trousers, a boot top): the hem must cover it.
    let cuff = |leg: &Leg| {
        skirt.under.first().map_or(0.0, |(y, boxes)| {
            let a = leg_at(leg, *y);
            boxes
                .iter()
                .filter(|(lo, hi)| a.x >= lo.x && a.x <= hi.x && a.z >= lo.z && a.z <= hi.z)
                .map(|(lo, hi)| 0.5 * (hi.x - lo.x).max(hi.z - lo.z))
                .fold(0.0f32, f32::max)
                .min(0.07 * height)
        })
    };
    let colliders = legs
        .iter()
        .zip(names)
        .flat_map(|(leg, [up, low, foot])| {
            let [hip, knee, ankle] = *leg;
            let shin = nearest(knee, ankle, LEVELS..=LEVELS).max(1.1 * cuff(leg));
            [
                SpringCollider {
                    a: up.into(),
                    b: low.into(),
                    radius: nearest(hip, knee, 1..=2).max(shin),
                },
                SpringCollider {
                    a: low.into(),
                    b: foot.into(),
                    radius: shin,
                },
            ]
        })
        .collect();
    // How much each chain rides on each thigh: its own side's fully, the far side's not at
    // all, the middle front and back half and half.
    let knee = 0.5 * (legs[0][1].y + legs[1][1].y);
    let drive = SkirtDrive {
        hips: "hips".into(),
        thighs: [names[0][0].into(), names[1][0].into()],
        chains: skirt
            .chains
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let left = smoothstep(-0.75, 0.75, -direction(i).x);
                DrapedChain {
                    bones: (0..LEVELS).map(|k| bone_name(i, k)).collect(),
                    thighs: [left, 1.0 - left],
                    rest: c.to_vec(),
                }
            })
            .collect(),
        knee: knee - 0.03 * height,
        floor: 0.01 * height,
        reach: 0.1 * height,
        shins: [names[0][1].into(), names[1][1].into()],
        feet: [names[0][2].into(), names[1][2].into()],
    };
    SkirtRig {
        chains,
        colliders,
        drive,
    }
}

/// Hand the robe's surface to its bones (added to the mesh's joints from `logic`, which has
/// them): from the hips down it moves with the two nearest chains at its height, fading in
/// below the hips and out just under the hem, and staying on the legs where it lies on them.
pub fn weight(
    mesh: &mut SkinnedMesh,
    skirt: &Skirt,
    legs: &[Leg; 2],
    logic: &Skeleton,
    height: f32,
) {
    let first = mesh.joints.len();
    for i in 0..CHAINS {
        for k in 0..LEVELS {
            let b = logic.bone(&bone_name(i, k));
            mesh.joints.push(bone_name(i, k));
            mesh.inverse_bind
                .push(logic.rest_model[b].to_mat4().inverse());
        }
    }
    let joint = |i: usize, k: usize| (first + i * LEVELS + k) as u16;
    let span = (skirt.top - skirt.hem).max(1e-4);
    let knee = 0.5 * (legs[0][1].y + legs[1][1].y);
    // The robe's outer shell: how far out from the axis the body reaches, by height and
    // direction. What lies well inside it (trousers under a coat, a modelled body) is the
    // legs', hidden by the cloth over it.
    const AROUND: usize = 32;
    let row_of = |y: f32| ((skirt.top - y) / skirt.cell).floor().max(0.0) as usize;
    let bin_of = |p: Vec3| {
        let flat = p - axis_at(legs, p.y);
        let a = (-flat.x).atan2(-flat.z).rem_euclid(TAU);
        ((a / TAU * AROUND as f32) as usize).min(AROUND - 1)
    };
    let radial = |p: Vec3| {
        let flat = p - axis_at(legs, p.y);
        Vec3::new(flat.x, 0.0, flat.z).length()
    };
    let rows = row_of(skirt.hem) + 1;
    let mut shell = vec![[0.0f32; AROUND]; rows];
    for v in &mesh.vertices {
        let p = v.position;
        if p.y > skirt.top || p.y < skirt.hem {
            continue;
        }
        let (r, b) = (row_of(p.y).min(rows - 1), bin_of(p));
        shell[r][b] = shell[r][b].max(radial(p));
    }
    let inside = |p: Vec3| -> f32 {
        let r = row_of(p.y).min(rows - 1);
        let b = bin_of(p);
        // The shell over a few neighbouring rows and directions (thin cloth, sparse meshes).
        let mut out = 0.0f32;
        for row in &shell[r.saturating_sub(1)..(r + 2).min(rows)] {
            for db in [AROUND - 1, 0, 1] {
                out = out.max(row[(b + db) % AROUND]);
            }
        }
        out - radial(p)
    };
    let mut robe = vec![0.0f32; mesh.vertices.len()];
    for (v, robe) in mesh.vertices.iter().zip(&mut robe) {
        let p = v.position;
        let down = smoothstep(skirt.top + 0.02 * height, skirt.top - 0.1 * height, p.y);
        if down <= 0.0 || p.y < skirt.hem - 0.12 * height {
            continue;
        }
        let s = if p.y >= skirt.hem {
            // Inside the robe the legs aren't there to see: a slim body's thickness, so the
            // trousers that show through a slit stay on the legs.
            // Trousers or a body modelled under the cloth: above the knees they go with the
            // robe over them (so a thigh can't push them out through it), below the knees,
            // where the cloth hangs loose, they stay on the legs.
            let (d, r) = from_legs(legs, p, height);
            let depth = inside(p) / height;
            let high = smoothstep(knee - 0.03 * height, knee + 0.03 * height, p.y);
            let near = smoothstep(1.1 * r, 1.2 * r, d)
                * (1.0 - smoothstep(0.02, 0.03, depth) * (1.0 - high));
            down * near.max(smoothstep(0.006, 0.012, depth) * high)
        } else {
            // Under the hem, what is in the pieces round the legs is leg; a dipped hem hanging
            // apart from them is robe. Below the rows looked at (the feet) is all leg.
            let row = skirt
                .under
                .iter()
                .filter(|r| (r.0 - p.y).abs() <= skirt.cell)
                .min_by(|a, b| (a.0 - p.y).abs().total_cmp(&(b.0 - p.y).abs()));
            let m = skirt.cell;
            let on_leg = row.is_none_or(|(_, boxes)| {
                boxes.iter().any(|(lo, hi)| {
                    p.x >= lo.x - m && p.x <= hi.x + m && p.z >= lo.z - m && p.z <= hi.z + m
                })
            });
            if on_leg { 0.0 } else { down }
        };
        *robe = s;
    }
    for (v, &s) in mesh.vertices.iter_mut().zip(&robe) {
        if s <= 0.01 {
            continue;
        }
        let p = v.position;
        // Along the chains: between the two bones whose middles it lies between.
        let t = ((skirt.top - p.y) / span).clamp(0.0, 1.0) * LEVELS as f32 - 0.5;
        let k0 = (t.floor().max(0.0) as usize).min(LEVELS - 1);
        let k1 = (k0 + 1).min(LEVELS - 1);
        let fk = (t - k0 as f32).clamp(0.0, 1.0);
        // Round: between the two chains either side.
        let flat = p - axis_at(legs, p.y);
        let at = chains_round(Vec3::new(flat.x, 0.0, flat.z)) - 0.5;
        let i0 = (at.floor() as i64).rem_euclid(CHAINS as i64) as usize;
        let i1 = (i0 + 1) % CHAINS;
        let fi = at - at.floor();
        let mut w: Vec<(u16, f32)> = v
            .joints
            .iter()
            .zip(v.weights)
            .filter(|(_, w)| *w > 0.0)
            .map(|(&j, w)| (j, w * (1.0 - s)))
            .collect();
        for (j, x) in [
            (joint(i0, k0), (1.0 - fi) * (1.0 - fk)),
            (joint(i0, k1), (1.0 - fi) * fk),
            (joint(i1, k0), fi * (1.0 - fk)),
            (joint(i1, k1), fi * fk),
        ] {
            match w.iter_mut().find(|(b, _)| *b == j) {
                Some(e) => e.1 += x * s,
                None => w.push((j, x * s)),
            }
        }
        w.sort_by(|a, b| b.1.total_cmp(&a.1));
        w.truncate(4);
        let total: f32 = w.iter().map(|e| e.1).sum();
        let mut joints = [0u16; 4];
        let mut weights = [0.0f32; 4];
        for (n, (j, x)) in w.into_iter().enumerate() {
            joints[n] = j;
            weights[n] = x / total.max(1e-6);
        }
        v.joints = joints;
        v.weights = weights;
    }
    // A generated mesh is closed: under the hem a floor of cloth joins the robe to the legs.
    // Its triangles between the two (facing down, or at the hem) would stretch into sheets
    // as a leg swings out, so they are dropped (made empty; seen only from below, into the
    // robe).
    let p = |i: u32| mesh.vertices[i as usize].position;
    for t in mesh.indices.as_chunks_mut::<3>().0 {
        let s = t.map(|i| robe[i as usize]);
        let mixed = s.iter().any(|&x| x > 0.5) && s.iter().any(|&x| x < 0.5);
        let normal = (p(t[1]) - p(t[0]))
            .cross(p(t[2]) - p(t[0]))
            .normalize_or_zero();
        let y = (p(t[0]).y + p(t[1]).y + p(t[2]).y) / 3.0;
        let low = y < skirt.hem + 0.03 * height;
        // Cloth facing down higher up (under a coat's seat) is the robe's own, not a floor.
        if mixed && (low || normal.y < -0.3 && y < knee) {
            *t = [t[0]; 3];
        }
    }
}
