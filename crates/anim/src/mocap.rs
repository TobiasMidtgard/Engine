//! Motion capture onto the engine's humanoid: takes from the CMU Graphics Lab Motion Capture
//! Database (Bruce Hahne's MotionBuilder-friendly `.bvh` conversion: frame 1 is a T-pose,
//! 120 fps, +Y up, the actor facing +Z) become clips on any humanoid skeleton, fitted ones
//! included.
//!
//! Retargeting is by world rotation: each humanoid bone turns, in the world, the way its
//! matching mocap joint turned away from that joint's T-pose, after the humanoid's own rest
//! pose has been swung onto the T-pose limb by limb (its arms hang 60° lower). So proportions
//! never matter for rotations; the hips move by the leg-length ratio. A take is then turned
//! to face −Z, its feet put on the spot (the floor under the clip's origin), its drift taken
//! out if it plays in place, and its loop seam blended.
//!
//! The files are fetched (`assets/manifests/animation.toml`, `anim/cmu/<id>.bvh`); without
//! them [`cmu`] says so once and callers keep their hand-made clips.
//!
//! The data used in this project was obtained from mocap.cs.cmu.edu.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use engine_core::math::{Quat, Vec3};

use crate::bvh::Bvh;
use crate::clip::{AnimationClip, BoneTrack, Track};
use crate::skeleton::Skeleton;
use crate::xform::{Xf, nlerp};

/// Keys per second of retargeted clips.
pub const KEY_RATE: f32 = 30.0;

/// A take from a file: which stretch, and how it plays.
#[derive(Debug, Clone, PartialEq)]
pub struct Take {
    /// The clip's name.
    pub name: &'static str,
    /// Seconds into the file (frame 1, the T-pose, is at 0).
    pub from: f32,
    pub to: f32,
    pub looping: bool,
    /// Seconds blended across the loop seam (the motion before `from` fades into the end).
    pub seam: f32,
    /// Take the hips' steady travel out over the take, so it plays in place: across the
    /// floor, and up or down too with `rise`.
    pub in_place: bool,
    pub rise: bool,
    /// Play it backwards (down a ladder the way it went up).
    pub reverse: bool,
    /// Measure facing, the floor and the spot over this stretch of the file instead of the
    /// take (seconds), so takes cut from one performance line up.
    pub measure: Option<(f32, f32)>,
    /// Put the hips (on average over the measured stretch) here on the floor plane (x, z)
    /// instead of the feet's middle over the origin: a seat.
    pub hips_at: Option<[f32; 2]>,
    /// How many times as fast as performed it plays.
    pub pace: f32,
}

impl Take {
    pub const fn new(name: &'static str, from: f32, to: f32) -> Self {
        Self {
            name,
            from,
            to,
            looping: false,
            seam: 0.0,
            in_place: false,
            rise: false,
            reverse: false,
            measure: None,
            hips_at: None,
            pace: 1.0,
        }
    }

    /// A loop over `from..to`, the last `seam` seconds blended into the start, in place.
    pub const fn looped(mut self, seam: f32) -> Self {
        self.looping = true;
        self.seam = seam;
        self.in_place = true;
        self
    }

    pub const fn rising(mut self) -> Self {
        self.rise = true;
        self
    }

    /// Measure over `from..to` of the file (see [`Take::measure`]).
    pub const fn measured(mut self, from: f32, to: f32) -> Self {
        self.measure = Some((from, to));
        self
    }

    /// Seat the hips at `(x, z)` (see [`Take::hips_at`]).
    pub const fn seated_at(mut self, x: f32, z: f32) -> Self {
        self.hips_at = Some([x, z]);
        self
    }

    /// Play `pace` times as fast as performed.
    pub const fn paced(mut self, pace: f32) -> Self {
        self.pace = pace;
        self
    }

    pub const fn reversed(mut self) -> Self {
        self.reverse = true;
        self
    }
}

/// What a retargeted take did, beside the clip.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TakeInfo {
    /// Steady travel taken out of an in-place take, m/s (up is +Y; what a mover should do
    /// for the clip's hands and feet to stay put).
    pub travel: Vec3,
}

/// One humanoid bone, the CMU joint it follows, and the joints that give both their
/// directions at rest (limbs only: the trunk, neck and head take the T-pose as their rest).
struct Map {
    bone: &'static str,
    joint: &'static str,
    /// Mocap child joint and humanoid child bone (or the bone's own axis, in its rest
    /// frame) that the bone points at.
    aim: Option<(&'static str, Aim)>,
}

enum Aim {
    Bone(&'static str),
    Axis(Vec3),
}

const fn trunk(bone: &'static str, joint: &'static str) -> Map {
    Map {
        bone,
        joint,
        aim: None,
    }
}

const fn limb(bone: &'static str, joint: &'static str, child: &'static str, aim: Aim) -> Map {
    Map {
        bone,
        joint,
        aim: Some((child, aim)),
    }
}

/// Humanoid bones and CMU joints, parents before children.
const MAP: [Map; 21] = [
    trunk("hips", "Hips"),
    trunk("spine", "Spine"),
    trunk("chest", "Spine1"),
    trunk("neck", "Neck"),
    trunk("head", "Head"),
    limb(
        "clavicle_l",
        "LeftShoulder",
        "LeftArm",
        Aim::Bone("upper_arm_l"),
    ),
    limb(
        "upper_arm_l",
        "LeftArm",
        "LeftForeArm",
        Aim::Bone("lower_arm_l"),
    ),
    limb(
        "lower_arm_l",
        "LeftForeArm",
        "LeftHand",
        Aim::Bone("hand_l"),
    ),
    limb(
        "hand_l",
        "LeftHand",
        "LeftFingerBase",
        Aim::Axis(Vec3::NEG_Y),
    ),
    limb(
        "clavicle_r",
        "RightShoulder",
        "RightArm",
        Aim::Bone("upper_arm_r"),
    ),
    limb(
        "upper_arm_r",
        "RightArm",
        "RightForeArm",
        Aim::Bone("lower_arm_r"),
    ),
    limb(
        "lower_arm_r",
        "RightForeArm",
        "RightHand",
        Aim::Bone("hand_r"),
    ),
    limb(
        "hand_r",
        "RightHand",
        "RightFingerBase",
        Aim::Axis(Vec3::NEG_Y),
    ),
    limb(
        "upper_leg_l",
        "LeftUpLeg",
        "LeftLeg",
        Aim::Bone("lower_leg_l"),
    ),
    limb("lower_leg_l", "LeftLeg", "LeftFoot", Aim::Bone("foot_l")),
    limb("foot_l", "LeftFoot", "LeftToeBase", Aim::Bone("toe_l")),
    limb(
        "toe_l",
        "LeftToeBase",
        "LeftToeBase_end",
        Aim::Axis(Vec3::NEG_Z),
    ),
    limb(
        "upper_leg_r",
        "RightUpLeg",
        "RightLeg",
        Aim::Bone("lower_leg_r"),
    ),
    limb("lower_leg_r", "RightLeg", "RightFoot", Aim::Bone("foot_r")),
    limb("foot_r", "RightFoot", "RightToeBase", Aim::Bone("toe_r")),
    limb(
        "toe_r",
        "RightToeBase",
        "RightToeBase_end",
        Aim::Axis(Vec3::NEG_Z),
    ),
];

/// A pose of the take: hips position (humanoid scale and frame) and each mapped bone's
/// world rotation.
#[derive(Clone)]
struct Frame {
    hips: Vec3,
    world: Vec<Quat>,
}

/// Retarget `take` of `bvh` onto humanoid skeleton `s` (stock or fitted). `None` if the file
/// lacks a joint the humanoid needs or the take is out of range.
pub fn humanoid_clip(bvh: &Bvh, s: &Skeleton, take: &Take) -> Option<(AnimationClip, TakeInfo)> {
    let maps = &MAP[..];
    let joints: Vec<usize> = maps
        .iter()
        .map(|m| bvh.index_of(m.joint))
        .collect::<Option<_>>()?;
    let bones: Vec<usize> = maps
        .iter()
        .map(|m| s.index_of(m.bone))
        .collect::<Option<_>>()?;
    let dt = bvh.frame_time.max(1e-4);
    let duration = take.to - take.from;
    if duration <= 0.0 || take.to > bvh.duration() + 1e-3 || take.from < 0.0 {
        return None;
    }
    // The actor faces +Z; the humanoid −Z.
    let turn = Quat::from_rotation_y(std::f32::consts::PI);
    let tpose = bvh.pose(0);
    // Each bone's rest swung onto its joint's T-pose direction.
    let mut base = Vec::with_capacity(maps.len());
    for (m, (&j, &b)) in maps.iter().zip(joints.iter().zip(&bones)) {
        let rest = s.rest_model[b].r;
        let align = match &m.aim {
            None => Quat::IDENTITY,
            Some((child, aim)) => {
                let c = bvh.index_of(child)?;
                let to = (turn * (tpose.position[c] - tpose.position[j])).normalize_or_zero();
                let from = match aim {
                    Aim::Bone(child) => {
                        (s.rest_model[s.index_of(child)?].t - s.rest_model[b].t).normalize_or_zero()
                    }
                    Aim::Axis(a) => rest * *a,
                };
                if to == Vec3::ZERO || from == Vec3::ZERO {
                    Quat::IDENTITY
                } else {
                    Quat::from_rotation_arc(from, to)
                }
            }
        };
        base.push((align * rest, tpose.rotation[j].inverse()));
    }
    // Leg-length ratio: humanoid meters per file unit.
    let leg = |hip: &str, knee: &str, ankle: &str| -> Option<(f32, f32)> {
        let (h, k, a) = (s.index_of(hip)?, s.index_of(knee)?, s.index_of(ankle)?);
        let ours = s.rest_model[h].t.distance(s.rest_model[k].t)
            + s.rest_model[k].t.distance(s.rest_model[a].t);
        let (h, k, a) = (
            bvh.index_of(hip_of(hip))?,
            bvh.index_of(knee_of(knee))?,
            bvh.index_of(ankle_of(ankle))?,
        );
        let theirs = tpose.position[h].distance(tpose.position[k])
            + tpose.position[k].distance(tpose.position[a]);
        Some((ours, theirs))
    };
    let (ol, tl) = leg("upper_leg_l", "lower_leg_l", "foot_l")?;
    let (or, tr) = leg("upper_leg_r", "lower_leg_r", "foot_r")?;
    let scale = (ol + or) / (tl + tr).max(1e-6);
    let hips_joint = joints[0];
    let frame_at = |t: f32| -> Frame {
        let f = (t / dt).round().max(0.0) as usize;
        let p = bvh.pose(f);
        Frame {
            hips: turn * p.position[hips_joint] * scale,
            world: joints
                .iter()
                .zip(&base)
                .map(|(&j, (rest, inv))| {
                    (turn * p.rotation[j] * *inv * turn.inverse() * *rest).normalize()
                })
                .collect(),
        }
    };
    // Source time of a clip time (before 0 or past the end for the seam blend).
    let source = |u: f32| {
        if take.reverse {
            take.to - u
        } else {
            take.from + u
        }
    };
    let keys = ((duration * KEY_RATE).round() as usize).max(1) + 1;
    let times: Vec<f32> = (0..keys)
        .map(|i| duration * i as f32 / (keys - 1) as f32)
        .collect();
    let mut frames: Vec<Frame> = times.iter().map(|&u| frame_at(source(u))).collect();
    // Steady travel over the take (in place: taken out, kept in the info).
    let (first, last) = (frames[0].hips, frames[keys - 1].hips);
    let mut drift = Vec3::ZERO;
    if take.in_place {
        drift = last - first;
        if !take.rise {
            drift.y = 0.0;
        }
        for (f, &u) in frames.iter_mut().zip(&times) {
            f.hips -= drift * (u / duration);
        }
    }
    // The seam: the end blends into the motion leading up to the start.
    if take.looping && take.seam > 0.0 {
        let seam = take.seam.min(duration * 0.5);
        for (i, &u) in times.iter().enumerate() {
            if u < duration - seam {
                continue;
            }
            let mut before = frame_at(source(u - duration));
            before.hips -= drift * ((u - duration) / duration);
            let w = ((u - (duration - seam)) / seam).clamp(0.0, 1.0);
            let w = w * w * (3.0 - 2.0 * w);
            let f = &mut frames[i];
            f.hips = f.hips.lerp(before.hips, w);
            for (q, b) in f.world.iter_mut().zip(&before.world) {
                *q = nlerp(*q, *b, w);
            }
        }
    }
    // Where facing, the floor and the spot are measured: the take itself, or a stretch of
    // the file several takes share (so they cut into each other without a jump).
    let measured: Vec<Frame> = match take.measure {
        None => frames.clone(),
        Some((a, b)) => {
            let n = (((b - a) * KEY_RATE).round() as usize).max(1) + 1;
            (0..n)
                .map(|i| frame_at(a + (b - a) * i as f32 / (n - 1) as f32))
                .collect()
        }
    };
    // Face −Z on average.
    let mut facing = Vec3::ZERO;
    for f in &measured {
        let ahead = f.world[0] * Vec3::NEG_Z;
        facing += Vec3::new(ahead.x, 0.0, ahead.z).normalize_or_zero();
    }
    let heading = (-facing.x).atan2(-facing.z);
    let face = Quat::from_rotation_y(-heading);
    let faced = |frames: &mut Vec<Frame>| {
        for f in frames {
            f.hips = face * f.hips;
            for q in &mut f.world {
                *q = (face * *q).normalize();
            }
        }
    };
    let mut measured = measured;
    faced(&mut frames);
    faced(&mut measured);
    drift = face * drift;
    let hips = s.index_of("hips")?;
    let parent_of_hips = s.parents[hips].map(usize::from);
    let root_model = parent_of_hips.map_or(Xf::IDENTITY, |p| s.rest_model[p]);
    let to_locals = |frames: &[Frame]| -> Vec<Vec<Xf>> {
        frames
            .iter()
            .map(|f| {
                let mut world: Vec<Quat> = vec![Quat::IDENTITY; s.len()];
                let mut local = s.rest.clone();
                for b in 0..s.len() {
                    let parent = s.parents[b].map(usize::from);
                    let pw = parent.map_or(Quat::IDENTITY, |p| world[p]);
                    world[b] = match bones.iter().position(|&x| x == b) {
                        Some(i) => f.world[i],
                        None => pw * s.rest[b].r,
                    };
                    local[b].r = (pw.inverse() * world[b]).normalize();
                }
                local[hips].t = root_model.r.inverse() * (f.hips - root_model.t);
                local
            })
            .collect()
    };
    let mut locals = to_locals(&frames);
    // Feet on the floor and on the spot: the lower ankle comes down to where it is at rest,
    // and the feet's middle (or the hips, where a take sits) over the spot on average.
    let ankles = [s.index_of("foot_l")?, s.index_of("foot_r")?];
    let rest_ankle = 0.5 * (s.rest_model[ankles[0]].t.y + s.rest_model[ankles[1]].t.y);
    let mut low = Vec::new();
    let mut middle = Vec3::ZERO;
    let mut seat = Vec3::ZERO;
    let mut model = Vec::new();
    let measured = to_locals(&measured);
    for local in &measured {
        s.to_model(local, &mut model);
        let (a, b) = (model[ankles[0]].t, model[ankles[1]].t);
        low.push(a.y.min(b.y));
        middle += 0.5 * (a + b);
        seat += model[hips].t;
    }
    let n = measured.len();
    middle /= n as f32;
    seat /= n as f32;
    low.sort_by(|a, b| a.total_cmp(b));
    let floor = low[n / 10];
    let shift = match take.hips_at {
        None => Vec3::new(-middle.x, rest_ankle - floor, -middle.z),
        Some([x, z]) => Vec3::new(x - seat.x, rest_ankle - floor, z - seat.z),
    };
    for local in &mut locals {
        local[hips].t += root_model.r.inverse() * shift;
    }
    // The clip: every mapped bone's rotation, the hips' translation.
    let pace = take.pace.max(1e-3);
    let times: Vec<f32> = times.iter().map(|t| t / pace).collect();
    let mut clip = AnimationClip::new(take.name, duration / pace);
    clip.looping = take.looping;
    let mut tracked: Vec<usize> = Vec::new();
    for &b in &bones {
        if !tracked.contains(&b) {
            tracked.push(b);
        }
    }
    for b in tracked {
        let mut track = BoneTrack {
            bone: s.names[b].clone(),
            rotation: Track::new(times.clone(), locals.iter().map(|l| l[b].r).collect()),
            ..Default::default()
        };
        if b == hips {
            track.translation = Track::new(times.clone(), locals.iter().map(|l| l[b].t).collect());
        }
        clip.tracks.push(track);
    }
    Some((
        clip,
        TakeInfo {
            travel: drift * pace / duration,
        },
    ))
}

fn hip_of(bone: &str) -> &'static str {
    if bone.ends_with("_l") {
        "LeftUpLeg"
    } else {
        "RightUpLeg"
    }
}
fn knee_of(bone: &str) -> &'static str {
    if bone.ends_with("_l") {
        "LeftLeg"
    } else {
        "RightLeg"
    }
}
fn ankle_of(bone: &str) -> &'static str {
    if bone.ends_with("_l") {
        "LeftFoot"
    } else {
        "RightFoot"
    }
}

/// A CMU take by file id (`"62_10"`), fetched to `anim/cmu/<id>.bvh`. Parsed once and kept;
/// `None` (said once) when it hasn't been fetched or doesn't parse.
pub fn cmu(id: &str) -> Option<Arc<Bvh>> {
    static FILES: OnceLock<Mutex<HashMap<String, Option<Arc<Bvh>>>>> = OnceLock::new();
    let files = FILES.get_or_init(Default::default);
    if let Some(found) = files.lock().ok()?.get(id) {
        return found.clone();
    }
    let relative = format!("anim/cmu/{id}.bvh");
    let loaded = match crate::demo::fetched_path(&relative) {
        None => {
            tracing::info!(
                "animation: motion capture {relative} not fetched (cargo run -p fetch-assets -- \
                 animation); hand-made clips stand in"
            );
            None
        }
        Some(path) => match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| Bvh::parse(&t))
        {
            Ok(b) => Some(Arc::new(b)),
            Err(e) => {
                tracing::warn!("animation: {path}: {e}");
                None
            }
        },
    };
    files.lock().ok()?.insert(id.to_string(), loaded.clone());
    loaded
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::humanoid;
    use crate::clip::ClipBinding;

    /// A CMU-shaped hierarchy in meters, T-pose at zero, facing +Z (left is +X).
    fn cmu_like(frames: &[Vec<(usize, f32)>]) -> Bvh {
        let mut text = String::from("HIERARCHY\n");
        let mut joints: Vec<&str> = Vec::new();
        fn open(
            text: &mut String,
            joints: &mut Vec<&'static str>,
            name: &'static str,
            o: [f32; 3],
        ) {
            let kind = if joints.is_empty() { "ROOT" } else { "JOINT" };
            let ch = if joints.is_empty() {
                "6 Xposition Yposition Zposition Zrotation Yrotation Xrotation"
            } else {
                "3 Zrotation Yrotation Xrotation"
            };
            text.push_str(&format!(
                "{kind} {name}\n{{\nOFFSET {} {} {}\nCHANNELS {ch}\n",
                o[0], o[1], o[2]
            ));
            joints.push(name);
        }
        fn end(text: &mut String, o: [f32; 3], close: usize) {
            text.push_str(&format!(
                "End Site\n{{\nOFFSET {} {} {}\n}}\n",
                o[0], o[1], o[2]
            ));
            for _ in 0..close {
                text.push_str("}\n");
            }
        }
        open(&mut text, &mut joints, "Hips", [0.0, 0.0, 0.0]);
        for (s, side) in [(1.0, "Left"), (-1.0, "Right")] {
            let n = |j: &str| -> &'static str { Box::leak(format!("{side}{j}").into_boxed_str()) };
            let hip: &'static str = if s > 0.0 { "LHipJoint" } else { "RHipJoint" };
            open(&mut text, &mut joints, hip, [0.0, 0.0, 0.0]);
            open(&mut text, &mut joints, n("UpLeg"), [0.1 * s, -0.05, 0.0]);
            open(&mut text, &mut joints, n("Leg"), [0.0, -0.45, 0.0]);
            open(&mut text, &mut joints, n("Foot"), [0.0, -0.42, 0.0]);
            open(&mut text, &mut joints, n("ToeBase"), [0.0, -0.05, 0.12]);
            end(&mut text, [0.0, 0.0, 0.05], 5);
        }
        open(&mut text, &mut joints, "LowerBack", [0.0, 0.05, 0.0]);
        open(&mut text, &mut joints, "Spine", [0.0, 0.1, 0.0]);
        open(&mut text, &mut joints, "Spine1", [0.0, 0.15, 0.0]);
        open(&mut text, &mut joints, "Neck", [0.0, 0.2, 0.0]);
        open(&mut text, &mut joints, "Neck1", [0.0, 0.05, 0.0]);
        open(&mut text, &mut joints, "Head", [0.0, 0.05, 0.0]);
        end(&mut text, [0.0, 0.1, 0.0], 3);
        for (s, side) in [(1.0, "Left"), (-1.0, "Right")] {
            let n = |j: &str| -> &'static str { Box::leak(format!("{side}{j}").into_boxed_str()) };
            open(&mut text, &mut joints, n("Shoulder"), [0.03 * s, 0.17, 0.0]);
            open(&mut text, &mut joints, n("Arm"), [0.15 * s, 0.0, 0.0]);
            open(&mut text, &mut joints, n("ForeArm"), [0.28 * s, 0.0, 0.0]);
            open(&mut text, &mut joints, n("Hand"), [0.25 * s, 0.0, 0.0]);
            open(
                &mut text,
                &mut joints,
                n("FingerBase"),
                [0.05 * s, 0.0, 0.0],
            );
            end(&mut text, [0.03 * s, 0.0, 0.0], 5);
        }
        text.push_str("}\n}\n}\n");
        let channels = 3 + 3 * joints.len();
        text.push_str(&format!(
            "MOTION\nFrames: {}\nFrame Time: 0.5\n",
            frames.len()
        ));
        for f in frames {
            let mut v = vec![0.0f32; channels];
            v[1] = 1.0;
            for &(i, x) in f {
                v[i] = x;
            }
            let line: Vec<String> = v.iter().map(|x| x.to_string()).collect();
            text.push_str(&line.join(" "));
            text.push('\n');
        }
        Bvh::parse(&text).expect("parses")
    }

    #[test]
    fn a_mocap_arm_lowered_from_the_t_pose_hangs_on_the_humanoid() {
        let probe = cmu_like(&[vec![]]);
        let arm = probe.index_of("LeftArm").unwrap();
        // Its first channel is Zrotation: −90° lowers the left arm (along +X) to point down.
        let z = probe.joints[arm].first;
        let bvh = cmu_like(&[vec![], vec![(z, -90.0)], vec![(z, -90.0)]]);
        let s = humanoid::skeleton();
        let (clip, info) = humanoid_clip(&bvh, &s, &Take::new("lowered", 0.5, 1.0)).unwrap();
        assert_eq!(info.travel, Vec3::ZERO);
        let binding = ClipBinding::new(&clip, &s);
        let mut local = s.rest.clone();
        clip.sample(0.0, &binding, &mut local);
        let mut model = Vec::new();
        s.to_model(&local, &mut model);
        let dir = |a: &str, b: &str| (model[s.bone(b)].t - model[s.bone(a)].t).normalize();
        let left = dir("upper_arm_l", "lower_arm_l");
        let right = dir("upper_arm_r", "lower_arm_r");
        assert!(left.dot(Vec3::NEG_Y) > 0.99, "the left arm hangs: {left}");
        assert!(
            right.dot(Vec3::X) > 0.99,
            "the right stays out to the side: {right}"
        );
        // Standing on the spot, feet on the floor as at rest.
        let ankle = model[s.bone("foot_l")].t;
        assert!(
            (ankle.y - s.rest_model[s.bone("foot_l")].t.y).abs() < 0.01,
            "{ankle}"
        );
        assert!(model[s.bone("hips")].t.x.abs() < 0.01);
    }
}
