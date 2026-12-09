//! Hair another module grows and draws (the character module's people, through the
//! [`HairGuides`] contract), simulated here: the guides become strands of the strand solver
//! ([`crate::tress`]: the owner's `gta-hair-sim` simulation) on a child of the person, sliding
//! off the person's head and body ([`crate::hair_body`]), and every fixed step the posed points
//! go back as [`HairGuidesPosed`] in the person's model space. That module draws the hair, so
//! these bodies aren't drawn here.
//!
//! A guide is simulated as points about two centimeters apart ([`SEGMENT`]), whatever it was
//! grown with, and handed back at its own points: each rides the simulated strand where it lay
//! along it.
//!
//! The grown shape is the hair at rest. Left to itself the simulation rests off it (a
//! centimeter or two by the tips of long hair: its hold on the grown shape gives under
//! gravity, and the hair's own pressure spreads it), so each body learns where it rests with
//! nothing moving ([`GroomedRest`], solved on a worker) and hands on the grown shape moved by
//! how far the simulation is from there: still hair is exactly as grown, and every swing,
//! drape and push of the simulation shows on top of it. (But a lock grown in the body, through
//! a shoulder, that rests on the body far from where it was grown is handed on as simulated:
//! [`GROWN_OFF`], [`GROWN_IN`].) The shapes the hair is held out of go along
//! ([`HairGuidesPosed::capsules`]), for the hairs drawn between the guides.

use std::collections::HashMap;

use engine_core::off_frame::OffFrameCommands;
use engine_core::prelude::*;
use engine_world::animation::{BonePose, SkeletonPose};
use engine_world::character::Appearance;
use engine_world::{HairBody, HairCapsule, HairGuides, HairGuidesPosed};

use crate::body::{FrameSource, SoftBodySim, SoftKind};
use crate::character::{BoneCapsule, BoneColliders};
use crate::hair::{self, BoneBlend, Guide, HairGroom, HairStyle, Strands};
use crate::hair_body;
use crate::settings::SoftMaterial;
use crate::solver::Sim;
use crate::systems::{SETTLE_DAMPING, SoftBodyFailed};
use crate::tress::{MAX_BOXES, MAX_VERTS, Tress, TressBox, TressCapsule, TressStrand, TressVertex};

/// On the child entity that simulates `person`'s [`HairGuides`] of `version`.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuideHair {
    pub person: Entity,
    pub version: u32,
    /// The [`HairBody`] version the hair is held out of (`None`: fitted capsules).
    pub surface: Option<u32>,
}

/// On the hair body: the grown shape it is handed on in at rest, and where each grown point
/// rides the simulated strand.
///
/// Drawn straight from the simulation, combed hair came out ruffled: guides that were grown
/// side by side in ordered layers rested millimetres apart from where they were grown, each
/// by its own amount, so the hairs drawn between them crossed, and locks framing the face hung
/// out from the temple. With the rest shape known, [`write_posed_guides`] hands on the grown
/// shape moved as the simulation is moved from its rest.
#[derive(Component, Debug, Clone, Default)]
pub struct GroomedRest {
    /// Every guide point as grown, in its guide's frame, guides in order.
    grown: Vec<Vec3>,
    /// Per grown point, where it rides its strand: the particle before it and how far on to
    /// the next (0..1). Once `kept` is worked out that is where the strand at rest passes
    /// nearest it ([`rides`]).
    at: Vec<(u32, f32)>,
    /// Grown points per simulated guide.
    counts: Vec<u32>,
    /// Every particle where the simulation leaves it with nothing moving, in its guide's
    /// frame; the strand as grown until that is solved.
    rest: Vec<Vec3>,
    /// Per guide, 0..1: how much of what it was grown off its strand's rest goes along
    /// ([`GROWN_OFF`]); empty until worked out for this `rest`.
    kept: Vec<f32>,
    /// Per box of the measured body ([`Tress::boxes`]): its bone as the hair was grown on it.
    box_bones: Vec<BonePose>,
    /// `rest` is solved; the hair is handed on as grown, riding its bones, until then.
    solved: bool,
    /// 0..1: how much of the simulation's motion is handed on. It comes in over
    /// [`SHOWN_OVER`] steps once the rest shape is known and the body has settled.
    shown: f32,
    /// Per grown point: what it was grown off its strand at rest with the lock's waves
    /// smoothed out of it ([`WAVE`]): how far the lock stands off where its strand rests.
    stands: Vec<Vec3>,
    /// Per guide, 0..1: how far the lock has settled where it lies now ([`LIES`]).
    lain: Vec<f32>,
    /// Per guide: its strand's end from its root last step, turned back by its bone's turn
    /// about the vertical.
    ends: Vec<Vec3>,
}

impl GroomedRest {
    /// Whether the simulation's motion is handed on in full.
    pub fn shown(&self) -> bool {
        self.shown >= 1.0
    }
}

/// A guide that rests on the body (within [`ON_BODY`] of the neck, the shoulders or the
/// trunk) further than the second of these from where it was grown, m, is handed on as
/// simulated, one nearer than the first as grown. A lock grown through a shoulder or the
/// back rests a hand's breadth from there, on the body, and that much carried along with it
/// stood stiffly out in the air beside it whenever the head turned. (Hair that holds a shape
/// off the body, grown up or out, is handed on as grown however far it sags.)
///
/// That is for a lock grown in the body: deeper in it at some point than the second of
/// [`GROWN_IN`], m, and not at all for one nowhere deeper than the first. (Whatever its grown
/// shape: a lock grown in waves two centimetres deep, lying on the back clear of it, rests
/// nearly straight and so a hand's breadth lower by its end, and was handed on as simulated:
/// 99 of the 220 locks of one person's long wavy hair hung more than two centimetres from
/// where they were grown, 64 of them more than five, straight where they were grown in waves,
/// narrower by a few centimetres a side, and up to nine centimetres below the hem their hairs
/// were cut to.)
const GROWN_OFF: (f32, f32) = (0.03, 0.08);
const GROWN_IN: (f32, f32) = (0.01, 0.03);
const ON_BODY: f32 = 0.015;
/// What a point was grown off where its strand rests (a lock's waves, its width, its length:
/// centimeters by the tips of long wavy hair) goes along with the whole turn of its bone up
/// to the first of these down the lock from its root, m, and from the second on only with
/// the bone's turn about the vertical: hair that hangs keeps hanging when the head nods or
/// tilts, and the shape it hangs in with it. (Turned with the bone all the way down, a nod
/// of the head tipped the hem of long hair forward off the back as one stiff bell, by as
/// much again as the simulation let it swing.)
const HANGS: (f32, f32) = (0.04, 0.12);
/// A lock whose strand has come to rest further from where it rests on its head than the
/// first of these, m, settles there (all the way from the second on): what it stands off its
/// strand at rest ([`GroomedRest::stands`]) goes, and only its waves stay on the strand.
/// Hair a head shake threw over a shoulder lies there on the body; carrying what it stood
/// off the back at rest (centimeters, the way the back faces), it stood out level in the
/// air over the shoulder for good. Swinging or blown hair keeps its shape: only a strand
/// slower than [`LIES_STILL`], m/s against its head, settles, over [`LIES_OVER`] seconds,
/// and it has its shape back as fast once it is back in its place. (Hair a steady wind holds
/// out is still too, and no flatter for it: nothing settles in a wind over the second of
/// [`LIES_IN_AIR`], m/s, and all of it only under the first.)
const LIES: (f32, f32) = (0.08, 0.16);
const LIES_STILL: f32 = 0.03;
const LIES_OVER: f32 = 0.5;
const LIES_IN_AIR: (f32, f32) = (1.0, 3.0);
/// What a point was grown off its strand at rest, averaged this far up and down the lock,
/// m, is what the lock stands off the strand; the rest is its waves (one every 10 to 14 cm
/// of wavy hair).
const WAVE: f32 = 0.1;
/// Fixed steps over which a body's motion comes in once its rest shape is known.
const SHOWN_OVER: f32 = 24.0;
/// Most steps the rest shape is solved for, and the speed (m/s) under which it is at rest.
const REST_STEPS: u32 = 600;
const REST_SPEED: f32 = 0.0005;
/// Settling steps a body takes in its own pose once it is put in its rest shape.
const SETTLE_IN_POSE: u32 = 12;

/// Every particle of `guides` in its guide's frame.
fn in_guide_frames(sim: &Sim, guides: &[Guide]) -> Vec<Vec3> {
    let mut out = sim.pos.clone();
    for g in guides {
        let Some(f) = sim.frames.get(g.frame as usize) else {
            continue;
        };
        let back = f.to_rot.conjugate();
        let run = g.first as usize..(g.first + g.count) as usize;
        for (local, at) in out[run.clone()].iter_mut().zip(&sim.pos[run]) {
            *local = back * (*at - f.to_pos);
        }
    }
    out
}

/// Where the simulation leaves `guides` with nothing moving: the person standing as the hair
/// was grown (`grown`: its skeleton at [`HairGuides::grown_on`]), in still air. Every particle
/// in its guide's frame. Seconds of simulation: run on a worker.
fn rest_shape(
    guides: &HairGuides,
    person: Entity,
    grown: &SkeletonPose,
    male: f32,
    surface: Option<&HairBody>,
) -> Option<Vec<Vec3>> {
    let stand = GlobalTransform::IDENTITY;
    let (mut body, _) = build(guides, person, &stand, grown, male, surface).ok()?;
    let sim = &mut body.sim;
    // Damped as a body settling in view is: it sags into place instead of swinging there.
    sim.params.damping = sim.params.damping.max(SETTLE_DAMPING);
    for step in 0..REST_STEPS {
        sim.step(1.0 / 60.0, &[]);
        let fastest = sim
            .vel
            .iter()
            .fold(0.0f32, |m, v| m.max(v.length_squared()));
        if step >= 30 && fastest < REST_SPEED * REST_SPEED {
            break;
        }
    }
    let strands = body.strands.as_ref()?;
    Some(in_guide_frames(&body.sim, &strands.guides))
}

/// On a person whose [`BoneColliders`] this module made (refitted when the guides change).
#[derive(Component, Debug, Clone, Copy)]
pub struct CollidersFittedToHair;

/// Humanoid capsules fitted to the hair: the skull sphere to the hair's roots, which sit on
/// the scalp (a head smaller than the default sphere would push the hair off it, a larger one
/// let it sink in), and every capsule slimmed until the hair as grown lies outside it (the
/// module that grew it kept it out of the body, so a capsule reaching into the hair is fatter
/// than the body there and would shove the hair away from it).
pub fn colliders_for(guides: &HairGuides, pose: &SkeletonPose) -> BoneColliders {
    let mut colliders = fit_skull(guides, pose);
    for c in &mut colliders.capsules {
        let Some(rest) = RestCapsule::new(c, guides, pose) else {
            continue;
        };
        let nearest = guides
            .guides
            .iter()
            .flat_map(|g| g.points.iter().skip(2))
            .map(|p| p.distance(rest.axis_point(*p)))
            .fold(f32::MAX, f32::min);
        c.radius = c.radius.min((nearest - HAIR_CLEARANCE).max(0.02));
    }
    colliders
}

/// A capsule's axis where it was when the hair was grown (model space).
struct RestCapsule {
    start: Vec3,
    end: Vec3,
}

impl RestCapsule {
    fn new(c: &BoneCapsule, guides: &HairGuides, pose: &SkeletonPose) -> Option<Self> {
        let at = |name: &str| {
            pose.index_of(name)
                .and_then(|i| guides.grown_on.get(i).copied())
        };
        let a = at(&c.bone)?;
        let start = a.translation + a.rotation * (Vec3::from(c.offset) * a.scale);
        let end = match &c.to {
            Some(to) => at(to)?.translation,
            None => start,
        };
        Some(Self { start, end })
    }

    /// Where along the axis `p` lies (0 start .. 1 end, outside beyond the ends).
    fn along(&self, p: Vec3) -> f32 {
        let axis = self.end - self.start;
        (p - self.start).dot(axis) / axis.length_squared().max(1e-12)
    }

    /// The point on the axis nearest `p`.
    fn axis_point(&self, p: Vec3) -> Vec3 {
        self.start + (self.end - self.start) * self.along(p).clamp(0.0, 1.0)
    }
}

/// How far hair as grown stays outside the fitted capsules, m (about a lock's collision
/// radius).
const HAIR_CLEARANCE: f32 = 0.006;

/// Humanoid capsules with the skull sphere fitted to the hair's roots.
fn fit_skull(guides: &HairGuides, pose: &SkeletonPose) -> BoneColliders {
    let mut colliders = BoneColliders::humanoid();
    let Some(head) = pose.index_of("head") else {
        return colliders;
    };
    let roots: Vec<Vec3> = guides
        .guides
        .iter()
        .filter(|g| g.bones[0] as usize == head && g.points.len() > 1)
        .map(|g| g.points[0])
        .collect();
    let Some(center) = hair_body::fit_sphere(&roots) else {
        return colliders;
    };
    // Inside nearly every root (a few sit lower, at the nape or temples), by a little more
    // than the hair stands off the scalp.
    let mut d: Vec<f32> = roots.iter().map(|r| r.distance(center)).collect();
    d.sort_by(f32::total_cmp);
    let radius = d[d.len() / 10] - 0.004;
    let Some(bone) = guides.grown_on.get(head) else {
        return colliders;
    };
    if !(0.04..0.2).contains(&radius) {
        return colliders;
    }
    let offset = bone.rotation.inverse() * (center - bone.translation) / bone.scale;
    colliders
        .capsules
        .retain(|c| !(c.bone == "head" && c.to.is_none()));
    colliders
        .capsules
        .push(BoneCapsule::sphere("head", radius, offset.to_array()));
    colliders
}

/// Length of a simulated strand's segments, m (the source project's guides are 20 points over
/// 0.25 to 0.5 m), and the fewest points of a strand.
pub const SEGMENT: f32 = 0.02;
const MIN_VERTS: usize = 4;
/// [`HairGuides::stiffness`] of long hair: the source project's stiffnesses are for that.
const LONG_HAIR: f32 = 0.2;
/// The source project's long, free-hanging strands, root to tip: how firmly every segment
/// holds its grown direction and every bend its shape, and how firmly the head carries the
/// first points. (The free cascade of its Lucia hairstyle holds at 0.76 to 0.46 and 0.78 to
/// 0.52: with those a lock thrown off by a jolt of the head stayed caught in front of the
/// face, and long locks let go from level whipped through faster than they fall.)
const SHAPE: (f32, f32) = (0.50, 0.14);
const BEND: (f32, f32) = (0.46, 0.16);
const PINS: [f32; 3] = [1.0, 0.38, 0.12];
/// How firmly the head carries hair lying on the scalp (the source project's sleek crown is
/// carried at 0.9 to 0.96).
const SWEPT_PIN: f32 = 0.9;

/// `turn`'s part about `up`.
fn about(up: Vec3, turn: Quat) -> Quat {
    let along = up * Vec3::new(turn.x, turn.y, turn.z).dot(up);
    let level = Quat::from_xyzw(along.x, along.y, along.z, turn.w);
    if level.length_squared() > 1e-6 {
        level.normalize()
    } else {
        Quat::IDENTITY
    }
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// Hair grown closer than this to a capsule's surface (or inside it) may come that close
/// again, m; up to [`SUNK_MAX`] deep. That is deep: a lock grown through the face hangs
/// through it as grown (capped at 3 cm, what was grown deeper was pushed out of capsules it
/// couldn't leave, and thrashed about at 6 m/s for good).
const GROWN_CLEAR: f32 = 0.003;
const SUNK_MAX: f32 = 0.1;

/// `points` (root first) as `n` points evenly along its length, and where each of `points`
/// lies among those: the resampled point before it and how far on to the next (0..1).
fn resample(points: &[Vec3], n: usize) -> (Vec<Vec3>, Vec<(u32, f32)>) {
    let mut along = Vec::with_capacity(points.len());
    let mut total = 0.0f32;
    for (i, p) in points.iter().enumerate() {
        if i > 0 {
            total += p.distance(points[i - 1]);
        }
        along.push(total);
    }
    let total = total.max(1e-6);
    let mut out = Vec::with_capacity(n);
    let mut seg = 1;
    for k in 0..n {
        let s = total * k as f32 / (n - 1) as f32;
        while seg + 1 < points.len() && along[seg] < s {
            seg += 1;
        }
        let span = (along[seg] - along[seg - 1]).max(1e-9);
        let t = ((s - along[seg - 1]) / span).clamp(0.0, 1.0);
        out.push(points[seg - 1].lerp(points[seg], t));
    }
    let at = along
        .iter()
        .map(|s| {
            let u = s / total * (n - 1) as f32;
            let k = (u.floor() as usize).min(n - 2);
            (k as u32, (u - k as f32).clamp(0.0, 1.0))
        })
        .collect();
    (out, at)
}

/// Where each of a guide's points as `grown` rides its strand, whose particles are `rest`
/// when nothing moves (the first of them particle `first`): the place on the strand nearest
/// the point, going down the strand, and no further on from the point before than the hair
/// between the two is long.
///
/// A lock grown in waves rests nearly straight, so a hand's breadth longer: its grown tip is
/// level with the strand some way up from its end. Riding the strand point for point by the
/// share of its length, the grown tip rode the strand's end and carried that hand's breadth
/// along as it stood at rest, straight up: a lock a head shake had thrown over the shoulder
/// stood out level in the air beyond it, its end held up off the strand that hung there.
/// Riding the nearest place, a point carries only what it was grown to the side of its
/// strand.
fn rides(grown: &[Vec3], rest: &[Vec3], first: u32) -> Vec<(u32, f32)> {
    let last = rest.len().saturating_sub(1);
    if last == 0 {
        return vec![(first, 0.0); grown.len()];
    }
    // The place so far, in particles down the strand.
    let mut place = 0.0f32;
    grown
        .iter()
        .enumerate()
        .map(|(i, g)| {
            if i > 0 {
                let mut reach = g.distance(grown[i - 1]);
                let mut k = (place.floor() as usize).min(last - 1);
                let mut from = place - k as f32;
                let mut nearest = f32::INFINITY;
                loop {
                    let (a, along) = (rest[k], rest[k + 1] - rest[k]);
                    let len = along.length().max(1e-9);
                    let to = (from + reach / len).min(1.0);
                    let t = ((*g - a).dot(along) / (len * len)).clamp(from, to);
                    let off = g.distance_squared(a + along * t);
                    if off < nearest {
                        nearest = off;
                        place = k as f32 + t;
                    }
                    reach -= (to - from) * len;
                    if reach <= 1e-6 || k + 1 >= last {
                        break;
                    }
                    k += 1;
                    from = 0.0;
                }
            }
            let k = (place.floor() as usize).min(last - 1);
            (first + k as u32, (place - k as f32).clamp(0.0, 1.0))
        })
        .collect()
}

/// What each point of a lock stands off its strand, of what it was grown off it (`off`: how
/// far down the lock the point is, m, and what it was grown off the strand at rest there):
/// that averaged [`WAVE`] up and down the lock, which leaves its waves out.
fn stands_off(off: &[(f32, Vec3)]) -> impl Iterator<Item = Vec3> + '_ {
    off.iter().map(|(at, _)| {
        let (sum, weight) = off
            .iter()
            .fold((Vec3::ZERO, 0.0f32), |(sum, weight), (down, o)| {
                let w = (1.0 - (down - at).abs() / WAVE).max(0.0);
                (sum + *o * w, weight + w)
            });
        sum / weight.max(1e-6)
    })
}

/// How far a lock has settled where it lies ([`LIES`]) a step of `dt` seconds on from
/// `lain`: its strand is `far` from where it rests (0 in its place, 1 well away), `still`
/// or not, in air that lets `settles` of it settle (0 in a wind).
fn lies(lain: f32, far: f32, still: bool, settles: f32, dt: f32) -> f32 {
    if far < lain {
        (lain - dt / LIES_OVER).max(far)
    } else if still {
        (lain + settles * dt / LIES_OVER).min(far)
    } else {
        lain
    }
}

/// Whether `surface` can hold the hair of `guides` on a skeleton of `bones` bones out.
pub fn usable(surface: &HairBody, guides: &HairGuides, bones: usize) -> bool {
    surface.version == guides.version
        && !surface.parts.is_empty()
        && surface.parts.iter().all(|p| {
            let n = p.size.iter().map(|s| *s as usize).product::<usize>();
            (p.bone as usize) < bones
                && p.cell > 0.0
                && p.size.iter().all(|s| *s >= 2)
                && p.distance.len() == n
                && p.weight.len() == n
        })
}

/// The hair body for `guides` on `person` (at `person_t`, posed as `pose`; `male`: 0 a woman's
/// build .. 1 a man's, for the body the hair slides off), and how its particles are handed
/// back as the guides' points. With the person's measured `surface` the hair is held out of
/// that, skin and clothes as they are drawn; without, out of capsules fitted to the skeleton.
pub fn build(
    guides: &HairGuides,
    person: Entity,
    person_t: &GlobalTransform,
    pose: &SkeletonPose,
    male: f32,
    surface: Option<&HairBody>,
) -> Result<(SoftBodySim, GroomedRest), String> {
    let bones = pose.bones.len();
    if guides.grown_on.len() != bones {
        return Err(format!(
            "HairGuides were grown on {} bones, but the SkeletonPose has {bones}.",
            guides.grown_on.len()
        ));
    }
    let origin = person_t.translation();
    let mut sim = Sim::new(origin);
    let mut frames = Vec::new();
    let mut frame_of: HashMap<(u16, u16, u8), u16> = HashMap::new();
    let mut uses: HashMap<u16, usize> = HashMap::new();
    let mut out = Vec::new();
    let mut thickness = 0.0;
    let rest_of = |i: u16| {
        let p = guides.grown_on[i as usize];
        (p.translation, p.rotation)
    };
    // Every guide rides a skinning blend of its bones from the pose it was grown on, so its
    // model-space rest points are its points in that frame; a capsule rides its bone alike.
    let mut frame_for = |sim: &mut Sim, a: u16, b: u16, t: f32| {
        let blend = BoneBlend {
            owner: person,
            a: a as usize,
            b: b as usize,
            t,
            rest_a: rest_of(a),
            rest_b: rest_of(b),
        };
        let (bp, br) = blend.world(person_t, pose)?;
        let placed = ((bp - origin).as_vec3(), br);
        Some((
            *frame_of
                .entry((a, b, (t * 32.0).round() as u8))
                .or_insert_with(|| {
                    frames.push(FrameSource::Blend(blend));
                    sim.add_frame(placed.0, placed.1)
                }),
            placed,
        ))
    };
    let body = hair_body::capsules(guides, pose, male);
    let scalp = hair_body::root_sphere(guides, pose).filter(|_| !body.is_empty());
    let surface = surface.filter(|s| usable(s, guides, bones));
    let mut tress = Tress::default();
    // Each strand's tie (0: none).
    let mut tied: Vec<u16> = Vec::new();
    let mut boxes = Vec::new();
    let mut box_bones = Vec::new();
    for part in surface.iter().flat_map(|s| &s.parts).take(MAX_BOXES) {
        let Some((frame, _)) = frame_for(&mut sim, part.bone, part.bone, 0.0) else {
            continue;
        };
        let Some(held) = TressBox::new(frame, part) else {
            continue;
        };
        box_bones.push(guides.grown_on[part.bone as usize]);
        boxes.push(held);
    }
    // Out of the measured surface the hair may only sit as deep as it was grown where the
    // groom knows the skin: by its roots, and lying on the head. Lower down it was grown
    // without the clothes, and is held out of them.
    let measured = |q: Vec3, t: f32| {
        let (mut sum, mut total) = (0.0, 0.0);
        for b in &boxes {
            if let Some((d, w)) = b.distance_at(q) {
                sum += d * w.max(1e-3);
                total += w.max(1e-3);
            }
        }
        if total <= 0.0 {
            return 0.0;
        }
        let on_head = scalp.map_or(0.0, |(center, radius)| {
            smoothstep(-0.75, -0.45, (q.y - center.y) / radius)
        });
        (GROWN_CLEAR - sum / total).clamp(0.0, SUNK_MAX)
            * on_head.max(1.0 - smoothstep(0.08, 0.2, t))
    };
    let has_boxes = !boxes.is_empty();
    tress.config.stiffness = (guides.stiffness / LONG_HAIR).clamp(0.5, 4.0);
    let mut groomed = GroomedRest {
        box_bones,
        ..GroomedRest::default()
    };
    for (index, g) in guides.guides.iter().enumerate() {
        if g.points.len() < 2 {
            continue;
        }
        let [a, b] = g.bones;
        if a as usize >= bones || b as usize >= bones {
            return Err(format!("A hair guide rides bone {a} or {b} of {bones}."));
        }
        let t = g.blend.clamp(0.0, 1.0);
        let (b, t) = if t < 1.0 / 32.0 { (a, 0.0) } else { (b, t) };
        let Some((frame, placed)) = frame_for(&mut sim, a, b, t) else {
            continue;
        };
        *uses.entry(frame).or_default() += 1;
        let length: f32 = g.points.windows(2).map(|w| w[0].distance(w[1])).sum();
        let n = ((length / SEGMENT).round() as usize + 1).clamp(MIN_VERTS, MAX_VERTS);
        let (rest, at) = resample(&g.points, n);
        // Hair lying on the scalp is held there by the hair around it: where it was grown
        // within a centimeter or two of the cranium, above the ears. Without a fitted head,
        // what was grown swept back from the front and the crown, as far as that sweep goes.
        let held = |q: Vec3, arc: f32| match scalp {
            Some((center, radius)) => {
                let off = hair_body::distance(&body, q, false);
                (1.0 - smoothstep(0.008, 0.02, off))
                    * smoothstep(-0.35, -0.1, (q.y - center.y) / radius)
            }
            None => {
                let sweep = (-g.normal.z).max(g.normal.y);
                smoothstep(0.5, 0.9, sweep) * (1.0 - smoothstep(0.14, 0.26, arc))
            }
        };
        let first = sim.len() as u32;
        let mass = hair::GUIDE_MASS / n as f32;
        for (k, q) in rest.iter().enumerate() {
            sim.add_particle(placed.0 + placed.1 * *q, mass);
            let t = k as f32 / (n - 1) as f32;
            let sunk = |kind: bool| {
                if has_boxes {
                    return measured(*q, t);
                }
                let d = hair_body::distance(&body, *q, kind);
                (GROWN_CLEAR - d).clamp(0.0, SUNK_MAX)
            };
            tress.verts.push(TressVertex {
                rest: *q,
                rest_len: if k > 0 { q.distance(rest[k - 1]) } else { 0.0 },
                t,
                stiffness: SHAPE.0 + (SHAPE.1 - SHAPE.0) * t,
                bend: BEND.0 + (BEND.1 - BEND.0) * t,
                pin: PINS
                    .get(k)
                    .copied()
                    .unwrap_or(0.0)
                    .max(SWEPT_PIN * held(*q, length * t)),
                damping: 1.0,
                sunk: [sunk(false), sunk(true)],
            });
        }
        sim.pin(first, frame, rest[0]);
        tied.push(g.tie);
        tress.strands.push(TressStrand {
            first,
            count: n as u32,
            frame,
            seed: (index as f32 * 0.618_034).fract(),
        });
        groomed.grown.extend_from_slice(&g.points);
        groomed
            .at
            .extend(at.into_iter().map(|(k, f)| (first + k, f)));
        groomed.counts.push(g.points.len() as u32);
        let tangent = (g.points[1] - g.points[0])
            .reject_from(g.normal)
            .normalize_or(g.normal.any_orthonormal_vector());
        out.push(Guide {
            first,
            count: n as u32,
            frame,
            normal: g.normal.normalize_or(Vec3::Y),
            tangent,
        });
        thickness += g.thickness.max(0.0);
    }
    if out.is_empty() {
        return Err("HairGuides has no guide with two or more points.".into());
    }
    // (The fitted capsules stand in for a body nobody measured.)
    for c in body.iter().filter(|_| !has_boxes) {
        let Some((frame, _)) = frame_for(&mut sim, c.bone, c.bone, 0.0) else {
            continue;
        };
        tress.capsules.push(TressCapsule {
            frame,
            a: c.a,
            ra: c.ra,
            b: c.b,
            rb: c.rb,
            friction: c.friction,
            body: c.body,
        });
    }
    // The frame most of the hair rides (the head): what its motion is measured against.
    tress.carrier = uses
        .iter()
        .max_by_key(|(f, n)| (**n, std::cmp::Reverse(**f)))
        .map_or(0, |(f, _)| *f);
    groomed.rest = tress.verts.iter().map(|v| v.rest).collect();
    tress.boxes = boxes;
    tress.tie(&sim.pos, &tied);
    sim.tress = Some(Box::new(tress));
    let settings = crate::SimSettings {
        // The strand solver has its own damping and follows a dash itself; what is left
        // here is only what a settling body adds.
        damping: 0.0,
        follow: 0.0,
        ..HairGroom::hair_settings()
    };
    let thickness = (thickness / out.len() as f32 * 0.5 + 0.003).max(settings.thickness);
    sim.params.radius = thickness;
    let style = HairStyle {
        stiffness: guides.stiffness,
        ..HairStyle::long()
    };
    let mut body = SoftBodySim::new(
        SoftKind::Hair,
        sim,
        crate::SimSettings {
            thickness,
            ..settings
        },
        SoftMaterial::default(),
    );
    body.frames = frames;
    body.time_owner = Some(person);
    body.drawn_elsewhere = true;
    let anchor = out.first().map_or(0, |g| g.frame);
    body.strands = Some(Strands {
        guides: out,
        style,
        color: style.color(),
        anchor,
    });
    Ok((body, groomed))
}

/// Simulate the hair of people with [`HairGuides`]: build it once their pose is evaluated,
/// rebuild it when the guides' version changes, drop it when they lose the guides.
#[allow(clippy::type_complexity)]
pub fn build_guide_hair(
    mut commands: Commands,
    people: Query<(
        Entity,
        &HairGuides,
        &GlobalTransform,
        &SkeletonPose,
        Option<&BoneColliders>,
        Has<CollidersFittedToHair>,
        Option<&Appearance>,
        Option<&HairBody>,
    )>,
    sims: Query<(Entity, &GuideHair)>,
) {
    let mut built: HashMap<Entity, (Entity, u32, Option<u32>)> = sims
        .iter()
        .map(|(e, g)| (g.person, (e, g.version, g.surface)))
        .collect();
    for (person, guides, t, pose, own_colliders, fitted, look, surface) in &people {
        let surface = surface.filter(|s| usable(s, guides, pose.bones.len()));
        let measured = surface.map(|s| s.version);
        match built.remove(&person) {
            Some((_, version, was)) if version == guides.version && was == measured => continue,
            Some((stale, _, _)) => commands.entity(stale).despawn(),
            None => {}
        }
        if pose.bones.is_empty() {
            continue; // the pose isn't evaluated yet
        }
        // The person's own capsules (for cloth, and for other bodies' hair and cloth to
        // meet): fitted to the hair when the person has none.
        if own_colliders.is_none() || fitted {
            commands
                .entity(person)
                .insert((colliders_for(guides, pose), CollidersFittedToHair));
        }
        let mut child = commands.spawn((
            Name::new("Hair simulation"),
            Transform::default(),
            GuideHair {
                person,
                version: guides.version,
                surface: measured,
            },
            ChildOf(person),
        ));
        // Without a look, shapes midway between a woman's and a man's.
        let male = look.map_or(0.5, |a| a.sex);
        match build(guides, person, t, pose, male, surface) {
            Ok((body, groomed)) => {
                child.insert((body, groomed));
                let hair = child.id();
                let version = guides.version;
                let guides = guides.clone();
                let surface = surface.cloned();
                let stand = SkeletonPose {
                    names: pose.names.clone(),
                    parents: pose.parents.clone(),
                    bones: guides.grown_on.clone(),
                };
                commands.off_frame(
                    "softbody hair at rest",
                    move || rest_shape(&guides, person, &stand, male, surface.as_ref()),
                    move |world: &mut World, rest: Option<Vec<Vec3>>| {
                        rests_at(world, hair, version, rest);
                    },
                );
            }
            Err(reason) => {
                engine_core::log::warn!(
                    "HairGuides on entity {person} can't be simulated: {reason}"
                );
                // Kept (unsimulated) until the guides change, so it isn't retried every frame.
                child.insert(SoftBodyFailed(reason));
            }
        }
    }
    for (stale, _, _) in built.into_values() {
        commands.entity(stale).despawn();
    }
}

/// Hair is as wet as its person at least (`Appearance::wear.wet`: someone who climbed out of
/// the water, whatever the weather where the hair hangs).
pub fn wet_with_the_person(
    mut sims: Query<(&GuideHair, &mut SoftBodySim)>,
    people: Query<&Appearance>,
) {
    for (hair, mut body) in &mut sims {
        let wet = people
            .get(hair.person)
            .map_or(0.0, |a| a.wear.wet.clamp(0.0, 1.0));
        // (Not marked written: a step in flight would be dropped for it, every frame that
        // someone dries, and the step doesn't carry this.)
        if body.wet_floor != wet {
            body.bypass_change_detection().wet_floor = wet;
        }
    }
}

/// The hair body `hair` (built from guides of `version`) rests at `rest`: it is put there
/// now, in the pose its person is in, to settle the little that pose differs by, and its
/// motion is handed on from then.
fn rests_at(world: &mut World, hair: Entity, version: u32, rest: Option<Vec<Vec3>>) {
    let Some(rest) = rest else {
        return;
    };
    // The body may have gone or been rebuilt meanwhile.
    if world.get::<GuideHair>(hair).map(|g| g.version) != Some(version) {
        return;
    }
    let Some(mut body) = world.get_mut::<SoftBodySim>(hair) else {
        return;
    };
    if rest.len() != body.sim.len() {
        return;
    }
    let body = &mut *body;
    if let Some(strands) = &body.strands {
        for g in &strands.guides {
            let Some(f) = body.sim.frames.get(g.frame as usize).copied() else {
                continue;
            };
            let run = g.first as usize..(g.first + g.count) as usize;
            for (at, local) in body.sim.pos[run.clone()].iter_mut().zip(&rest[run]) {
                *at = f.to_pos + f.to_rot * *local;
            }
        }
        body.sim.rest_here();
        body.pending_prewarm = SETTLE_IN_POSE;
        body.calm = 0;
    }
    if let Some(mut groomed) = world.get_mut::<GroomedRest>(hair)
        && groomed.rest.len() == rest.len()
    {
        groomed.rest = rest;
        groomed.kept.clear();
        groomed.solved = true;
        groomed.shown = 0.0;
    }
}

/// A point `t` (0..1) of the way from `points[k]` to `points[k + 1]` on the smooth curve
/// through a strand's particles `lo..=hi` (Catmull-Rom), and the curve's direction there.
fn on_strand(points: &[Vec3], (lo, hi): (usize, usize), k: usize, t: f32) -> (Vec3, Vec3) {
    let (p1, p2) = (points[k], points[k + 1]);
    let p0 = if k > lo { points[k - 1] } else { p1 * 2.0 - p2 };
    let p3 = if k + 1 < hi {
        points[k + 2]
    } else {
        p2 * 2.0 - p1
    };
    let (t2, t3) = (t * t, t * t * t);
    let at = 0.5
        * (p1 * 2.0
            + (p2 - p0) * t
            + (p0 * 2.0 - p1 * 5.0 + p2 * 4.0 - p3) * t2
            + (p1 * 3.0 - p0 - p2 * 3.0 + p3) * t3);
    let along = 0.5
        * ((p2 - p0)
            + (p0 * 2.0 - p1 * 5.0 + p2 * 4.0 - p3) * (2.0 * t)
            + (p1 * 3.0 - p0 - p2 * 3.0 + p3) * (3.0 * t2));
    (at, along)
}

/// [`on_strand`]'s point on a strand a blade cut (`cut`, of the strand whose particles are
/// `lo..=hi`; `len` the length of the segment the cut is in): what is left of it is one curve
/// and the piece that came off another, each ending at the cut. Past a piece that is gone:
/// the strand's new end.
fn on_cut_strand(
    points: &[Vec3],
    (lo, hi): (usize, usize),
    cut: crate::tress::TressCut,
    len: f32,
    k: usize,
    t: f32,
) -> Vec3 {
    if cut.at == 0 {
        return on_strand(points, (lo, hi), k, t).0;
    }
    let (c, e) = (
        (lo + cut.at as usize).min(hi),
        (lo + cut.end as usize).min(hi + 1),
    );
    let gone = cut.shed >= 1.0 || e <= c;
    if k + 1 < c {
        return on_strand(points, (lo, c - 1), k, t).0;
    }
    let onward = |from: usize, to: usize| (points[to] - points[from]).normalize_or(Vec3::NEG_Y);
    if k + 1 == c {
        // The segment the blade crossed: each side runs straight on to the cut.
        let kept = points[c - 1] + onward(c.saturating_sub(2).max(lo), c - 1) * (len * cut.part);
        return if t <= cut.part || gone {
            if c - 1 > lo {
                points[c - 1] + onward(c - 2, c - 1) * (len * t.min(cut.part))
            } else {
                kept
            }
        } else if c + 1 < e {
            points[c] - onward(c, c + 1) * (len * (1.0 - t))
        } else {
            points[c]
        };
    }
    if gone {
        return points[c - 1];
    }
    if k + 1 < e {
        on_strand(points, (c, e - 1), k, t).0
    } else {
        points[e - 1]
    }
}

/// Hand the simulated points back to the people, in their model space: every grown point on
/// its simulated strand, carrying what it was grown off the strand at rest ([`GroomedRest`]).
pub fn write_posed_guides(
    mut commands: Commands,
    mut sims: Query<(&GuideHair, &SoftBodySim, &mut GroomedRest)>,
    mut people: Query<(&GlobalTransform, Option<&mut HairGuidesPosed>)>,
    fixed: Res<engine_core::time::FixedTime>,
) {
    let dt = (fixed.world_step_secs() as f32).max(1e-4);
    for (hair, body, mut groomed) in &mut sims {
        let Ok((t, posed)) = people.get_mut(hair.person) else {
            continue;
        };
        let Some(strands) = &body.strands else {
            continue;
        };
        let sim = &body.sim;
        if groomed.rest.len() != sim.len() || groomed.counts.len() != strands.guides.len() {
            continue;
        }
        if groomed.shown < 1.0 && groomed.solved && body.pending_prewarm == 0 {
            groomed.shown = (groomed.shown + 1.0 / SHOWN_OVER).min(1.0);
        }
        if groomed.kept.len() != groomed.counts.len() {
            let mut first_point = 0usize;
            let mut at = Vec::with_capacity(groomed.at.len());
            for (g, count) in strands.guides.iter().zip(&groomed.counts) {
                let points = first_point..first_point + *count as usize;
                first_point = points.end;
                let run = g.first as usize..(g.first + g.count) as usize;
                at.extend(rides(&groomed.grown[points], &groomed.rest[run], g.first));
            }
            groomed.at = at;
            // What each lock stands off its strand at rest, its waves smoothed out.
            let mut first_point = 0usize;
            let mut stands = Vec::with_capacity(groomed.grown.len());
            for (g, count) in strands.guides.iter().zip(&groomed.counts) {
                let points = first_point..first_point + *count as usize;
                first_point = points.end;
                let run = (g.first as usize, (g.first + g.count) as usize - 1);
                let mut down = 0.0f32;
                let off: Vec<(f32, Vec3)> = points
                    .clone()
                    .map(|i| {
                        if i > points.start {
                            down += groomed.grown[i].distance(groomed.grown[i - 1]);
                        }
                        let (k, along) = groomed.at[i];
                        let k = (k as usize).clamp(run.0, run.1.saturating_sub(1));
                        let rest = on_strand(&groomed.rest, run, k, along).0;
                        (down, groomed.grown[i] - rest)
                    })
                    .collect();
                stands.extend(stands_off(&off));
            }
            groomed.stands = stands;
            // The body's shapes where they are now, in the solver's space.
            let body: Vec<(Vec3, Vec3, f32, f32)> = sim
                .tress
                .iter()
                .flat_map(|t| &t.capsules)
                .filter(|c| c.body)
                .filter_map(|c| {
                    let f = sim.frames.get(c.frame as usize)?;
                    Some((
                        f.to_pos + f.to_rot * c.a,
                        f.to_pos + f.to_rot * c.b,
                        c.ra,
                        c.rb,
                    ))
                })
                .collect();
            let mut first_point = 0usize;
            let kept: Vec<f32> = strands
                .guides
                .iter()
                .zip(&groomed.counts)
                .map(|(g, count)| {
                    let start = first_point;
                    first_point += *count as usize;
                    let run = (g.first as usize, (g.first + g.count) as usize - 1);
                    let Some(f) = sim.frames.get(g.frame as usize) else {
                        return 1.0;
                    };
                    // How far outside the neck, the shoulders and the trunk a point is (m;
                    // negative inside them).
                    let off_body = |at: Vec3| {
                        let capsules = body
                            .iter()
                            .map(|&(a, b, ra, rb)| {
                                crate::tress::tapered_capsule(at, a, b, ra, rb).1
                            })
                            .fold(f32::INFINITY, f32::min);
                        let surface = sim
                            .tress
                            .as_ref()
                            .and_then(|t| t.surface_at(&sim.frames, at))
                            .filter(|(_, _, head)| *head < 0.5)
                            .map_or(f32::INFINITY, |(_, d, _)| d);
                        capsules.min(surface)
                    };
                    let mut on_body = false;
                    let mut sunk = 0.0f32;
                    let off = (start..start + *count as usize)
                        .map(|i| {
                            let (k, along) = groomed.at[i];
                            let k = (k as usize).clamp(run.0, run.1.saturating_sub(1));
                            let rest = on_strand(&groomed.rest, run, k, along).0;
                            on_body |= off_body(f.to_pos + f.to_rot * rest) < ON_BODY;
                            sunk = sunk.max(-off_body(f.to_pos + f.to_rot * groomed.grown[i]));
                            groomed.grown[i].distance(rest)
                        })
                        .fold(0.0f32, f32::max);
                    if on_body {
                        1.0 - smoothstep(GROWN_OFF.0, GROWN_OFF.1, off)
                            * smoothstep(GROWN_IN.0, GROWN_IN.1, sunk)
                    } else {
                        1.0
                    }
                })
                .collect();
            groomed.kept = kept;
        }
        let up = (-sim.params.gravity).try_normalize().unwrap_or(Vec3::Y);
        let cuts = sim.tress.as_ref().map_or(&[][..], |t| &t.cuts[..]);
        let verts = sim.tress.as_ref().map_or(&[][..], |t| &t.verts[..]);
        let wet = sim.tress.as_ref().map_or(&[][..], |t| &t.wet[..]);
        // Which locks have come to rest away from their place ([`LIES`]).
        if groomed.lain.len() != strands.guides.len() {
            groomed.lain = vec![0.0; strands.guides.len()];
            groomed.ends = vec![Vec3::ZERO; strands.guides.len()];
        }
        let settles = 1.0 - smoothstep(LIES_IN_AIR.0, LIES_IN_AIR.1, sim.params.wind.length());
        for (strand, g) in strands.guides.iter().enumerate() {
            let Some(f) = sim.frames.get(g.frame as usize) else {
                continue;
            };
            // (Of a lock a blade cut: what is left of it.)
            let root = g.first as usize;
            let end = match cuts.get(strand) {
                Some(c) if c.at != 0 => root + (c.at as usize).saturating_sub(1),
                _ => (g.first + g.count) as usize - 1,
            };
            let hangs = about(up, f.to_rot).inverse() * (sim.pos[end] - sim.pos[root]);
            let still = hangs.distance(groomed.ends[strand]) < LIES_STILL * dt;
            groomed.ends[strand] = hangs;
            let far = smoothstep(
                LIES.0,
                LIES.1,
                hangs.distance(groomed.rest[end] - groomed.rest[root]),
            );
            let still = still && groomed.shown >= 1.0;
            groomed.lain[strand] = lies(groomed.lain[strand], far, still, settles, dt);
        }
        let groomed = &*groomed;
        let w = groomed.shown;
        let to_model = t.rotation().conjugate();
        let scale = t.scale().max(Vec3::splat(1e-6));
        let mut first_point = 0usize;
        let points = strands
            .guides
            .iter()
            .enumerate()
            .zip(groomed.counts.iter().zip(&groomed.kept))
            .flat_map(|((strand, g), (count, kept))| {
                let start = first_point;
                first_point += *count as usize;
                let frame = sim.frames.get(g.frame as usize).copied();
                let run = (g.first as usize, (g.first + g.count) as usize - 1);
                let cut = cuts.get(strand).copied().unwrap_or_default();
                let cut_len = verts
                    .get(g.first as usize + cut.at as usize)
                    .map_or(0.0, |v| v.rest_len);
                // The bone's turn about the vertical alone: what hanging hair's grown shape
                // goes along with.
                let level = frame.map_or(Quat::IDENTITY, |f| about(up, f.to_rot));
                let lain = groomed.lain[strand];
                let mut down_lock = 0.0f32;
                // (The lock's grown length.)
                let grown_long: f32 = (start + 1..start + *count as usize)
                    .map(|i| groomed.grown[i].distance(groomed.grown[i - 1]))
                    .sum();
                (start..start + *count as usize).map(move |i| {
                    let Some(f) = frame else {
                        return Vec3::ZERO;
                    };
                    let grown = groomed.grown[i];
                    if i > start {
                        down_lock += grown.distance(groomed.grown[i - 1]);
                    }
                    let hangs = smoothstep(HANGS.0, HANGS.1, down_lock);
                    let carried = f.to_pos + f.to_rot * grown;
                    let (k, along) = groomed.at[i];
                    let k = (k as usize).clamp(run.0, run.1.saturating_sub(1));
                    let now = on_cut_strand(&sim.pos, run, cut, cut_len, k, along);
                    let (rest, _) = on_strand(&groomed.rest, run, k, along);
                    // What the point was grown off where the strand rests goes along as it
                    // is, with the bone: turned as the strand bends there, the centimeters
                    // between the two by the tips swung about with every kink of a lock (a
                    // comb of hairs stood out sideways from a turning head).
                    // Down the lock, where it hangs, only the bone's turn about the vertical
                    // takes it along ([`HANGS`]).
                    // (Where that leaves a guide inside the measured body, grown without its
                    // clothes, the drawing side holds every hair out of it.)
                    let turn = if hangs > 0.0 {
                        f.to_rot.slerp(level, hangs)
                    } else {
                        f.to_rot
                    };
                    // (A lock that lies somewhere else keeps only its waves: [`LIES`].)
                    let off = grown - rest - groomed.stands[i] * lain;
                    // (Soaked, the lock hangs as its strand does: straighter than it was
                    // grown, and longer by the waves the water's weight pulled out. So each
                    // point goes toward the place as far down the strand as it is down its
                    // lock, where dry it rides the place nearest it: [`rides`].)
                    let straight = crate::tress::WET_STRAIGHTENS
                        * hangs
                        * wet.get(k).copied().unwrap_or(0.0).clamp(0.0, 1.0);
                    let shown = if straight > 0.0 && cut.at == 0 && run.1 > run.0 {
                        let place = down_lock / grown_long.max(1e-6) * (run.1 - run.0) as f32;
                        let k = (place as usize).min(run.1 - run.0 - 1);
                        let hung = on_strand(&sim.pos, run, run.0 + k, place - k as f32).0;
                        (now + turn * off * *kept).lerp(hung, straight)
                    } else {
                        now + turn * off * (*kept * (1.0 - straight))
                    };
                    carried.lerp(shown, w)
                })
            })
            .map(|at| {
                let world = sim.origin + at.as_dvec3();
                to_model * (world - t.translation()).as_vec3() / scale
            });
        // The shapes the hair was held out of, for the hairs drawn between the guides.
        let capsules = sim.tress.iter().flat_map(|t| &t.capsules).filter_map(|c| {
            let f = sim.frames.get(c.frame as usize)?;
            let to_model = |at: Vec3| {
                let world = sim.origin + (f.to_pos + f.to_rot * at).as_dvec3();
                to_model * (world - t.translation()).as_vec3() / scale
            };
            let size = scale.max_element();
            Some(HairCapsule {
                a: to_model(c.a),
                ra: c.ra / size,
                b: to_model(c.b),
                rb: c.rb / size,
            })
        });
        // The measured body's bones as this step posed them.
        let bones = sim
            .tress
            .iter()
            .flat_map(|t| t.boxes.iter().zip(&groomed.box_bones))
            .filter_map(|(b, grown)| {
                let f = sim.frames.get(b.frame as usize)?;
                let turn = to_model * f.to_rot;
                let moved =
                    to_model * ((sim.origin - t.translation()).as_vec3() + f.to_pos) / scale;
                Some(BonePose {
                    translation: moved + turn * grown.translation,
                    rotation: turn * grown.rotation,
                    scale: grown.scale,
                })
            });
        // How wet each lock is: its particles' mean.
        let wet = strands.guides.iter().map(|g| {
            let run = g.first as usize..(g.first + g.count) as usize;
            body.wet
                .get(run)
                .map_or(0.0, |w| w.iter().sum::<f32>() / w.len().max(1) as f32)
        });
        let any_wet = body.wet.iter().any(|w| *w > 0.0);
        // Where a blade cut each lock: the share of its grown points left (the cut's place
        // on the strand among theirs), and how far gone the piece is.
        let any_cut = cuts.iter().any(|c| c.at != 0);
        let mut first_point = 0usize;
        let cut_at =
            strands
                .guides
                .iter()
                .enumerate()
                .zip(&groomed.counts)
                .map(|((strand, g), count)| {
                    let start = first_point;
                    first_point += *count as usize;
                    let cut = cuts.get(strand).copied().unwrap_or_default();
                    if cut.at == 0 || *count < 2 {
                        return (1.0, 1.0);
                    }
                    let lo = g.first as usize;
                    let run = (lo, (g.first + g.count) as usize - 1);
                    let place = |i: usize| {
                        let (k, along) = groomed.at[i];
                        ((k as usize).clamp(run.0, run.1.saturating_sub(1)) - lo) as f32 + along
                    };
                    let cut_place = cut.at as f32 - 1.0 + cut.part;
                    let last = *count as usize - 1;
                    let mut share = 1.0;
                    for j in 0..last {
                        let (a, b) = (place(start + j), place(start + j + 1));
                        if cut_place < b || j + 1 == last {
                            let part = ((cut_place - a) / (b - a).max(1e-6)).clamp(0.0, 1.0);
                            share = (j as f32 + part) / last as f32;
                            break;
                        }
                    }
                    (share, cut.shed)
                });
        let (cut, shed): (Vec<f32>, Vec<f32>) = if any_cut {
            cut_at.unzip()
        } else {
            Default::default()
        };
        match posed {
            Some(mut posed) => {
                posed.wet.clear();
                if any_wet {
                    posed.wet.extend(wet);
                }
                (posed.cut, posed.shed) = (cut, shed);
                posed.version = hair.version;
                posed.points.clear();
                posed.points.extend(points);
                posed.capsules.clear();
                posed.capsules.extend(capsules);
                posed.body.clear();
                posed.body.extend(bones);
            }
            None => {
                commands.entity(hair.person).insert(HairGuidesPosed {
                    version: hair.version,
                    points: points.collect(),
                    capsules: capsules.collect(),
                    body: bones.collect(),
                    wet: if any_wet { wet.collect() } else { Vec::new() },
                    cut,
                    shed,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lock of 40 cm in waves 2.5 cm deep every 10 cm, and the strand it rests as: as
    /// long, hanging straight.
    fn wavy_over_straight() -> (Vec<Vec3>, Vec<Vec3>) {
        let mut grown = vec![Vec3::ZERO];
        let mut length = 0.0;
        for i in 1..=4000 {
            let y = -0.0001 * i as f32;
            let p = Vec3::new(0.025 * (y / 0.1 * std::f32::consts::TAU).sin(), y, 0.0);
            let last = *grown.last().unwrap();
            if p.distance(last) >= 0.01 && length + p.distance(last) <= 0.4 {
                length += p.distance(last);
                grown.push(p);
            }
        }
        let rest = (0..=20)
            .map(|k| Vec3::NEG_Y * (length * k as f32 / 20.0))
            .collect();
        (grown, rest)
    }

    #[test]
    fn a_wavy_lock_rides_its_straighter_strand_where_it_is_nearest() {
        let (grown, rest) = wavy_over_straight();
        let at = rides(&grown, &rest, 7);
        let place = |(k, t): (u32, f32)| (k - 7) as f32 + t;
        assert!(
            at.windows(2).all(|w| place(w[1]) >= place(w[0])),
            "every point rides the strand no higher up than the point before it"
        );
        // Each point rides the strand level with itself: all it carries is its wave, to the
        // side. (By its share of the length, the tip rode the strand's end, a hand's breadth
        // below where it was grown.)
        let most = grown
            .iter()
            .zip(&at)
            .map(|(g, at)| {
                let on = on_strand(&rest, (0, rest.len() - 1), (at.0 - 7) as usize, at.1).0;
                (g.y - on.y).abs()
            })
            .fold(0.0, f32::max);
        assert!(
            most < 0.004,
            "a point rides {most} m up or down from itself"
        );
        let hangs_below = -rest[20].y + grown.last().unwrap().y;
        assert!(
            hangs_below > 0.04,
            "the strand ends {hangs_below} m below the lock's grown tip"
        );
        // Grown as it rests, it rides point for point.
        let straight = rides(&rest, &rest, 0);
        let off = straight
            .iter()
            .enumerate()
            .map(|(i, at)| (place((at.0 + 7, at.1)) - i as f32).abs())
            .fold(0.0, f32::max);
        assert!(
            off < 1e-3,
            "a lock grown as it rests rides {off} particles off"
        );
    }

    #[test]
    fn what_a_lock_stands_off_its_strand_leaves_its_waves_out() {
        // Grown three centimetres behind its strand all the way down, and in waves two and
        // a half deep to the side.
        let (grown, _) = wavy_over_straight();
        let mut down = 0.0;
        let off: Vec<(f32, Vec3)> = grown
            .iter()
            .enumerate()
            .map(|(i, g)| {
                if i > 0 {
                    down += g.distance(grown[i - 1]);
                }
                (down, Vec3::new(g.x, 0.0, 0.03))
            })
            .collect();
        // (Away from the ends, where half the average is missing.)
        for ((down, _), stands) in off.iter().zip(stands_off(&off)) {
            assert!((stands.z - 0.03).abs() < 1e-4, "stands {stands} off");
            if (0.11..0.29).contains(down) {
                assert!(stands.x.abs() < 0.006, "{} m of its wave left in", stands.x);
            }
        }
    }

    #[test]
    fn a_lock_settles_where_it_comes_to_rest_and_not_while_it_swings_or_blows() {
        let dt = 1.0 / 60.0;
        let after = |mut lain: f32, far: f32, still: bool, settles: f32, steps: usize| {
            for _ in 0..steps {
                lain = lies(lain, far, still, settles, dt);
            }
            lain
        };
        // Thrown over a shoulder and still: settled in half a second, and no further than
        // it is from its place.
        assert_eq!(after(0.0, 1.0, true, 1.0, 12), 0.4);
        assert_eq!(after(0.0, 1.0, true, 1.0, 40), 1.0);
        assert_eq!(after(0.0, 0.3, true, 1.0, 40), 0.3);
        // Swinging far out, or held out by a wind: its shape as grown.
        assert_eq!(after(0.0, 1.0, false, 1.0, 40), 0.0);
        assert_eq!(after(0.0, 1.0, true, 0.0, 40), 0.0);
        // Back in its place, moving or not: its shape back as fast.
        assert_eq!(after(1.0, 0.0, false, 1.0, 40), 0.0);
        assert!((after(1.0, 0.0, true, 0.0, 15) - 0.5).abs() < 1e-3);
    }
}
