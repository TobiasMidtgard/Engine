//! The hero's hands round what they hold.
//!
//! The hero is the movement module's pilot: its rig poses the body (walks, climbs, the
//! sword's cuts) and writes the `SkeletonPose` the character module skins the person to. The
//! rig knows nothing of bows, guns, torches or shields, and the animation module's sockets
//! (`BoneAttachment`, the bow's string) follow only that module's own animated bodies, so on
//! the hero they stayed where they were made, at the hip. Here, once the rig has written the
//! pose and before anything reads it to draw (`PostUpdate`, before the world shift and the
//! scalp hair that rides the head), the arms are bent onto what the hands hold and each held
//! thing is put in its hand:
//!
//! * **Bow.** Carried in the left fist as the rig swings it. Raised (the guard held) or drawn,
//!   the archer stands side-on to the mark ([`BOW_STANCE`]) with the head turned back to it,
//!   the bow arm straight at it and the string hand coming back to the jaw as the draw does;
//!   the string runs from each tip to the nock, the arrow on it while drawn.
//! * **Long gun.** Carried at the low ready, the muzzle down ahead; aimed, bladed a little
//!   ([`GUN_STANCE`]), the bore at the cheek on the mark and the stock back into the shoulder,
//!   the left fist on the fore-end; loading, brought up before the chest with the muzzle high
//!   and a paper round in the left fist at the breech. A pistol hangs in the right hand, and is
//!   held out toward the mark, cupped in the left, to aim.
//! * **Torch.** Held up in the left fist before the shoulder, upright, the flame over the head.
//! * **Shield.** On the left arm across the body, raised before the chest while guarding.
//!
//! The blade is the movement module's own sword, already in the rig's right hand. Nothing is
//! bent while the rig climbs, hangs, swims, jumps or runs on a wall: traversal keeps its arms,
//! and what the hands hold still goes with them.

use engine::core::schedule::UpdateSet;
use engine::prelude::*;
use engine::render::MeshRenderer;
use engine::world::WorldShiftSet;
use engine::world::animation::SkeletonPose;
use engine::world::character::{HandControls, HandPose, HandShape};
use engine::world::locomotion::{LocomotionMode, LocomotionState};
use engine_anim::BoneAttachment;
use engine_anim::build::weapons::{
    BOW_HALF, BOW_TIP_BACK, GRIP, HANDLE_AXIS, HANDLE_FACE, RIFLE_BORE, RIFLE_BUTT, RIFLE_FORE,
};
use engine_anim::grip::Handle;
use engine_anim::props::{
    ARROW_LENGTH, BOW_GRIP_RADIUS, BowString, MagPlace, RifleMag, StringPart,
};

use crate::flow::hero;

/// How far the archer turns side-on to the mark with the bow raised, rad (the head turns
/// back to it by [`HEAD_BACK`] of that).
pub const BOW_STANCE: f32 = 1.13;
/// How far a shooter blades to the mark with a gun shouldered, rad.
pub const GUN_STANCE: f32 = 0.6;
/// The share of the stance the neck and head turn back toward the mark.
pub const HEAD_BACK: f32 = 0.85;
/// A full draw: the nock this far behind the bow's grip, m.
pub const DRAW_M: f32 = 0.7;
/// How fast a hold comes and goes, 1/s (about a fifth of a second).
const EASE: f32 = 14.0;
/// The arrow rests on the bow hand this far above the middle of the fist, m.
const ARROW_REST: f32 = 0.04;
/// The bow canted, its top over toward the string hand, as a share of the upright.
const CANT: f32 = 0.17;

/// How far each hold has come (0..1, eased) and where the bow's string is.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct Hands {
    /// The bow raised at the mark.
    pub bow: f32,
    /// The gun shouldered; brought up to load.
    pub aim: f32,
    pub load: f32,
    /// The shield up in the guard.
    pub guard: f32,
    /// The body turned side-on, rad.
    pub stance: f32,
    /// Bent onto what the hands hold at all (off while the rig's traversal has the arms).
    pub held: f32,
    /// The nock (world) while the bow is posed in hand: where an arrow leaves the string.
    pub nock: Option<DVec3>,
}

/// What the hero's hands hold this frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Holding {
    bow: bool,
    /// A long gun (true) or a pistol (false).
    gun: Option<bool>,
    shield: bool,
    torch: bool,
}

fn holding(world: &mut World, h: Entity) -> Holding {
    let arms = world
        .resource::<crate::archery::Arms>()
        .held()
        .map(|l| engine_anim::fighter::Arms::of(&l));
    Holding {
        bow: arms.is_some_and(|a| a.bow),
        gun: arms
            .filter(|a| a.rifle)
            .map(|_| crate::guns::long_gun(world, h)),
        shield: arms.is_some_and(|a| a.shield),
        torch: world
            .get_resource::<crate::torch::TorchHand>()
            .and_then(|t| t.lamp)
            .is_some_and(|l| world.get_entity(l).is_ok()),
    }
}

/// An arm of the pose: its upper arm, forearm and hand bones.
#[derive(Debug, Clone, Copy)]
struct Arm {
    upper: usize,
    lower: usize,
    hand: usize,
}

impl Arm {
    fn of(pose: &SkeletonPose, side: &str) -> Option<Arm> {
        Some(Arm {
            upper: pose.index_of(&format!("upper_arm_{side}"))?,
            lower: pose.index_of(&format!("lower_arm_{side}"))?,
            hand: pose.index_of(&format!("hand_{side}"))?,
        })
    }
}

/// Where a hand goes: its fist's middle and the hand's turn (model space), the elbow toward
/// `pole`.
#[derive(Debug, Clone, Copy)]
struct Goal {
    fist: Vec3,
    rot: Quat,
    pole: Vec3,
}

/// The hand's turn with its knuckles out along `knuckles` and its thumb side toward `thumb`
/// (the bone's −Y and −Z, as the animation module's fists hold their items).
pub fn hand_turn(knuckles: Vec3, thumb: Vec3) -> Quat {
    let y = -knuckles.normalize_or(Vec3::NEG_Y);
    let t = thumb - (-y) * thumb.dot(-y);
    let z = -t.normalize_or(if y.y.abs() < 0.9 {
        Vec3::NEG_Y
    } else {
        Vec3::Z
    });
    let x = y.cross(z).normalize_or(Vec3::X);
    let z = x.cross(y);
    Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize()
}

/// A limb bone's turn: hanging along its −Y from `from` toward `to`, hinged about `hinge`.
fn limb_turn(along: Vec3, hinge: Vec3) -> Quat {
    let y = -along.normalize_or(Vec3::NEG_Y);
    let x = (hinge - y * hinge.dot(y)).normalize_or(Vec3::X);
    let z = x.cross(y);
    Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize()
}

/// The shoulder, elbow and wrist (model space) and the upper arm's and forearm's turns that
/// bring a fist to `goal`, the arm's lengths kept; out of reach, the arm reaches straight
/// toward it.
fn solve(shoulder: Vec3, l1: f32, l2: f32, goal: &Goal) -> (Vec3, Vec3, Quat, Quat) {
    let wrist = goal.fist - goal.rot * GRIP;
    let to = wrist - shoulder;
    let dir = to.normalize_or(Vec3::NEG_Y);
    let d = to.length().clamp(1e-3, (l1 + l2) * 0.999);
    let wrist = shoulder + dir * d;
    let a = (l1 * l1 - l2 * l2 + d * d) / (2.0 * d);
    let lift = (l1 * l1 - a * a).max(0.0).sqrt();
    let side = (goal.pole - dir * goal.pole.dot(dir))
        .normalize_or((Vec3::Z - dir * dir.z).normalize_or(Vec3::X));
    let elbow = shoulder + dir * a + side * lift;
    // The elbow bends the forearm away from where it points: about `side × dir`.
    let hinge = side.cross(dir).normalize_or(Vec3::X);
    (
        elbow,
        wrist,
        limb_turn(elbow - shoulder, hinge),
        limb_turn(wrist - elbow, hinge),
    )
}

/// Bend `arm` of `pose` onto `goal`, `w` of the way from the rig's own arm.
fn reach(pose: &mut SkeletonPose, arm: Arm, goal: &Goal, w: f32) {
    if w <= 1e-3 {
        return;
    }
    let b = &pose.bones;
    let (s, e0, w0) = (
        b[arm.upper].translation,
        b[arm.lower].translation,
        b[arm.hand].translation,
    );
    let (l1, l2) = (e0.distance(s).max(0.05), w0.distance(e0).max(0.05));
    let (elbow, wrist, upper, lower) = solve(s, l1, l2, goal);
    let w = w.min(1.0);
    let b = &mut pose.bones;
    b[arm.upper].rotation = b[arm.upper].rotation.slerp(upper, w);
    b[arm.lower].translation = e0.lerp(elbow, w);
    b[arm.lower].rotation = b[arm.lower].rotation.slerp(lower, w);
    b[arm.hand].translation = w0.lerp(wrist, w);
    b[arm.hand].rotation = b[arm.hand].rotation.slerp(goal.rot, w);
}

/// Turn the whole pose `yaw` rad about the upright through the hips, then the neck and head
/// back by `back` rad about the neck, so the face keeps to the mark.
fn stand(pose: &mut SkeletonPose, yaw: f32, back: f32) {
    if yaw.abs() < 1e-4 {
        return;
    }
    let Some(hips) = pose.index_of("hips") else {
        return;
    };
    let pivot = pose.bones[hips].translation.with_y(0.0);
    let q = Quat::from_rotation_y(yaw);
    for (i, b) in pose.bones.iter_mut().enumerate() {
        if pose.names[i] == "root" {
            continue;
        }
        b.translation = pivot + q * (b.translation - pivot);
        b.rotation = q * b.rotation;
    }
    let Some(neck) = pose.index_of("neck") else {
        return;
    };
    let q = Quat::from_rotation_y(back);
    let at = pose.bones[neck].translation;
    for name in ["neck", "head"] {
        if let Some(i) = pose.index_of(name) {
            let b = &mut pose.bones[i];
            b.translation = at + q * (b.translation - at);
            b.rotation = q * b.rotation;
        }
    }
}

fn ease(now: f32, to: f32, dt: f32) -> f32 {
    now + (to - now) * (1.0 - (-EASE * dt).exp())
}

/// The way `v` points across the upright, or `or`.
fn flat(v: Vec3, or: Vec3) -> Vec3 {
    v.with_y(0.0).normalize_or(or)
}

/// Up, square to `d`.
fn up_from(d: Vec3) -> Vec3 {
    (Vec3::Y - d * d.y).normalize_or(Vec3::Z)
}

/// The jaw on the side of the string hand, for a head at `head` facing `face` (model space):
/// where the draw comes back to and the cheek lies on a stock.
fn jaw(head: Vec3, face: Vec3) -> Vec3 {
    let right = Vec3::new(-face.z, 0.0, face.x);
    head + face * 0.06 + right * 0.055 - Vec3::Y * 0.03
}

/// A grip's hand pose, closed `w` of the way.
fn grip(shape: HandShape, w: f32, radius: f32) -> HandPose {
    HandPose {
        shape,
        weight: w,
        handle_radius_m: radius,
        curl: None,
    }
}

/// What the hold needs from the rest of the game this frame.
#[derive(Debug, Clone, Copy, Default)]
struct Inputs {
    /// Drawing: how far (0..1).
    draw: Option<f32>,
    bow_raised: bool,
    gun_aimed: bool,
    loading: bool,
    blocking: bool,
    /// The rig has the arms free of traversal, and is standing or walking (for the stances).
    free: bool,
    steady: bool,
    arrows: bool,
}

fn inputs(world: &mut World, h: Entity, hold: &Holding) -> Inputs {
    let loco = world.get::<LocomotionState>(h).copied().unwrap_or_default();
    // The animation module's clip for an act (acts.rs) has the arms while it plays.
    let free = loco.grounded
        && matches!(
            loco.mode,
            LocomotionMode::Idle
                | LocomotionMode::Walk
                | LocomotionMode::Run
                | LocomotionMode::Sprint
                | LocomotionMode::Crouch
        )
        && crate::acts::weight(world) < 0.5;
    let steady = matches!(
        loco.mode,
        LocomotionMode::Idle | LocomotionMode::Walk | LocomotionMode::Crouch
    );
    let d = *world.resource::<crate::archery::Draw>();
    let draw = d.held_s.map(|held| {
        let draw_s = engine_rpg::archery::archer_of(world, h).map_or(1.0, |a| a.draw_s);
        engine_rpg::archery::draw_frac(held, draw_s)
    });
    let gun = world.get_resource::<crate::guns::Gun>();
    Inputs {
        draw: draw.filter(|_| hold.bow),
        bow_raised: hold.bow && (d.aiming || d.held_s.is_some()),
        gun_aimed: hold.gun.is_some() && gun.is_some_and(|g| g.aiming),
        loading: hold.gun.is_some() && gun.is_some_and(|g| g.loading.is_some()),
        blocking: loco.blocking,
        free,
        steady,
        arrows: d.held_s.is_some(),
    }
}

/// Bend the hero's arms onto what the hands hold, and put each held thing in its hand
/// (`PostUpdate`, after the rig has posed the body and before the pose is drawn).
pub fn hold(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let Some(g) = world.get::<GlobalTransform>(h).copied() else {
        return;
    };
    let Some(mut pose) = world.get::<SkeletonPose>(h).cloned() else {
        return;
    };
    let (Some(arm_l), Some(arm_r)) = (Arm::of(&pose, "l"), Arm::of(&pose, "r")) else {
        return;
    };
    let dt = world.resource::<Time>().delta_secs();
    let what = holding(world, h);
    let inp = inputs(world, h, &what);
    let mut hands = *world.resource::<Hands>();
    let raised = inp.bow_raised && inp.free;
    let aimed = inp.gun_aimed && inp.free;
    hands.held = ease(hands.held, if inp.free { 1.0 } else { 0.0 }, dt);
    hands.bow = ease(hands.bow, if raised { 1.0 } else { 0.0 }, dt);
    hands.aim = ease(hands.aim, if aimed { 1.0 } else { 0.0 }, dt);
    hands.load = ease(
        hands.load,
        if inp.loading && !aimed { 1.0 } else { 0.0 },
        dt,
    );
    hands.guard = ease(hands.guard, if inp.blocking { 1.0 } else { 0.0 }, dt);
    let stance = if raised && inp.steady {
        BOW_STANCE
    } else if aimed && inp.steady && what.gun == Some(true) {
        GUN_STANCE
    } else {
        0.0
    };
    hands.stance = ease(hands.stance, stance, dt);
    hands.nock = None;

    // Where the mark is, in the pose's space, while aiming at it.
    let aim = if hands.bow > 0.01 || hands.aim > 0.01 {
        let from = g.translation() + DVec3::Y * 0.5;
        let fwd = crate::flow::facing(world, h);
        let mark = crate::archery::mark(world, h, from, fwd);
        let d = (g.rotation().inverse() * (mark - from).as_vec3()).normalize_or(Vec3::NEG_Z);
        // Never behind the archer's back.
        if d.z > 0.2 { Vec3::NEG_Z } else { d }
    } else {
        Vec3::NEG_Z
    };

    // Side-on to the mark (turned right), the head back to it.
    stand(&mut pose, -hands.stance, hands.stance * HEAD_BACK);
    let body = Quat::from_rotation_y(-hands.stance);
    let (fwd, right, up) = (body * Vec3::NEG_Z, body * Vec3::X, Vec3::Y);
    let bone = |p: &SkeletonPose, n: &str| p.index_of(n).map(|i| p.bones[i].translation);
    let shoulder_l = pose.bones[arm_l.upper].translation;
    let shoulder_r = pose.bones[arm_r.upper].translation;
    let head = bone(&pose, "head").unwrap_or(shoulder_l.lerp(shoulder_r, 0.5) + up * 0.2);
    let face = flat(aim, fwd);
    let cheek = jaw(head, face);
    let w = hands.held;
    let mut controls = world.get::<HandControls>(h).cloned().unwrap_or_default();

    // ------------------------------------------------------------ the right hand: a gun
    if let Some(long) = what.gun {
        let (fist, d, fore) = if long {
            // Low ready: the right fist before the hip, the muzzle down ahead and inward.
            let carry_d = (fwd * 0.75 - up * 0.5 - right * 0.35).normalize();
            let carry = shoulder_r - up * 0.4 + fwd * 0.2 - right * 0.04;
            // Loading: up before the chest, the muzzle high.
            let load_d = (fwd * 0.6 + up * 0.75 - right * 0.15).normalize();
            let load = shoulder_r - up * 0.22 + fwd * 0.28 - right * 0.1;
            // Shouldered: the bore under the cheek, along the aim.
            let aim_u = up_from(aim);
            let shouldered = cheek + aim * (RIFLE_BUTT - 0.12) - aim_u * RIFLE_BORE;
            let (mut fist, mut d) = (carry, carry_d);
            fist = fist.lerp(load, hands.load);
            d = d.lerp(load_d, hands.load).normalize_or(fwd);
            fist = fist.lerp(shouldered, hands.aim);
            d = d.lerp(aim, hands.aim).normalize_or(fwd);
            (fist, d, RIFLE_FORE + 0.04)
        } else {
            // A pistol: out toward the mark at the eye, else hanging in the rig's hand.
            let out = cheek + aim * 0.5 - up_from(aim) * 0.08;
            let hang = pose.bones[arm_r.hand].translation;
            let fist = hang.lerp(out, hands.aim);
            (fist, aim, 0.03)
        };
        let u = up_from(d);
        let side = d.cross(u).normalize_or(right);
        let gun_w = if long { w } else { w * hands.aim };
        reach(
            &mut pose,
            arm_r,
            &Goal {
                fist,
                rot: hand_turn(d, u),
                pole: -up * 0.5 + right * 0.8 - fwd * 0.4,
            },
            gun_w,
        );
        // The left fist on the fore-end (cupped under the right on a pistol), or at the breech
        // with a round while loading.
        let rot_r = pose.bones[arm_r.hand].rotation;
        let fist_r = pose.bones[arm_r.hand].translation + rot_r * GRIP;
        let d_now = rot_r * Vec3::NEG_Y;
        let u_now = rot_r * Vec3::NEG_Z;
        let side_now = d_now.cross(u_now).normalize_or(side);
        let on_fore = if long {
            fist_r + d_now * fore - u_now * 0.01
        } else {
            fist_r + d_now * fore - u_now * 0.06
        };
        let at_breech = fist_r + d_now * 0.06 + u_now * 0.08 - side_now * 0.03;
        let fist_l = on_fore.lerp(at_breech, hands.load);
        let knuckles = (-side_now * 0.9 - u_now * 0.45).lerp(side_now, hands.load);
        reach(
            &mut pose,
            arm_l,
            &Goal {
                fist: fist_l,
                rot: hand_turn(knuckles, d_now),
                pole: -up - right * 0.2,
            },
            gun_w,
        );
        controls.grip[1] = w;
        controls.hands[1] = grip(HandShape::PowerGrip, w, 0.016);
        controls.grip[0] = gun_w;
        controls.hands[0] = grip(HandShape::PowerGrip, gun_w, 0.022);
    }

    // ------------------------------------------------------------ the bow, raised and drawn
    if what.bow {
        let wb = w * hands.bow;
        let a_up = up_from(aim);
        let a_right = aim.cross(a_up).normalize_or(right);
        let draw = inp.draw.unwrap_or(0.0);
        let anchor = cheek;
        let bow_fist = anchor + aim * DRAW_M - a_up * ARROW_REST;
        // The string hand takes the string half drawn already and brings it back.
        let start = anchor + aim * (DRAW_M * 0.45);
        reach(
            &mut pose,
            arm_l,
            &Goal {
                fist: bow_fist,
                rot: hand_turn(aim, a_up + a_right * CANT),
                pole: -up * 0.7 - a_right * 0.5,
            },
            wb,
        );
        let k = draw * draw * (3.0 - 2.0 * draw);
        if inp.draw.is_some() {
            reach(
                &mut pose,
                arm_r,
                &Goal {
                    fist: start.lerp(anchor, k),
                    rot: hand_turn(aim, a_up),
                    pole: -aim + up * 0.25 + a_right * 0.3,
                },
                wb,
            );
        }
        controls.grip[0] = w;
        controls.hands[0] = grip(HandShape::PowerGrip, w, BOW_GRIP_RADIUS);
        if wb > 0.01 && inp.draw.is_some() {
            controls.grip[1] = wb;
            controls.hands[1] = grip(HandShape::Bow, wb, 0.004);
        }
    }

    // ------------------------------------------------------------ the left hand: torch, shield
    if what.torch && what.gun.is_none() && !what.bow {
        let flame = (up + fwd * 0.22 - right * 0.06).normalize();
        reach(
            &mut pose,
            arm_l,
            &Goal {
                fist: shoulder_l - up * 0.2 + fwd * 0.34 - right * 0.06,
                rot: hand_turn(fwd, flame),
                pole: -up - right * 0.5 - fwd * 0.2,
            },
            w,
        );
        controls.grip[0] = w;
        controls.hands[0] = grip(HandShape::PowerGrip, w, 0.02);
    } else if what.shield && what.gun.is_none() && !what.bow {
        let low = Goal {
            fist: shoulder_l - up * 0.32 + fwd * 0.26 + right * 0.1,
            rot: hand_turn(fwd - right * 0.35, up),
            pole: -up - right * 0.6,
        };
        let high = Goal {
            fist: shoulder_l - up * 0.06 + fwd * 0.36 + right * 0.16,
            rot: hand_turn(fwd, up),
            pole: -up - right * 0.6,
        };
        let goal = Goal {
            fist: low.fist.lerp(high.fist, hands.guard),
            rot: low.rot.slerp(high.rot, hands.guard),
            pole: low.pole,
        };
        reach(&mut pose, arm_l, &goal, w);
        controls.grip[0] = w;
        controls.hands[0] = grip(HandShape::ShieldStrap, w, 0.016);
    }

    let posed = what != Holding::default() || hands.stance > 1e-3;
    if posed && let Some(mut p) = world.get_mut::<SkeletonPose>(h) {
        p.bones.clone_from(&pose.bones);
    }
    if what != Holding::default() {
        match world.get_mut::<HandControls>(h) {
            Some(mut c) => {
                if *c != controls {
                    *c = controls;
                }
            }
            None => {
                world.entity_mut(h).insert(controls);
            }
        }
    }
    hands.nock = place(world, h, &g, &pose, inp.arrows && what.bow, inp.loading);
    *world.resource_mut::<Hands>() = hands;
}

/// Put each thing the hero holds in its hand (everything made to follow one of the hero's
/// bones), the bow's string from its tips to the nock and the arrow on it, and the paper round
/// in the left fist while loading. Returns the nock (world) while a bow is in hand.
fn place(
    world: &mut World,
    h: Entity,
    g: &GlobalTransform,
    pose: &SkeletonPose,
    nocked: bool,
    loading: bool,
) -> Option<DVec3> {
    let mut q = world.query::<(&BoneAttachment, &mut Transform, &mut GlobalTransform)>();
    for (a, mut t, mut gt) in q.iter_mut(world) {
        if a.target != Some(h) {
            continue;
        }
        let Some((p, r)) = pose.index_of(&a.bone).and_then(|i| pose.bone_world(g, i)) else {
            continue;
        };
        t.translation = p + (r * a.offset).as_dvec3();
        t.rotation = r * a.rotation;
        *gt = GlobalTransform::from(*t);
    }
    let mut mags = world.query::<(&RifleMag, &mut MeshRenderer)>();
    for (m, mut r) in mags.iter_mut(world) {
        if m.shooter == Some(h) && m.place == MagPlace::InHand && r.visible != loading {
            r.visible = loading;
        }
    }
    // The bow's string and the arrow on it.
    let (l, r) = (pose.index_of("hand_l")?, pose.index_of("hand_r")?);
    let (lp, lr) = pose.bone_world(g, l)?;
    let (rp, rr) = pose.bone_world(g, r)?;
    let grip = Handle::new(HANDLE_AXIS, BOW_GRIP_RADIUS, [0.0, 0.0]).ends(0)[0];
    let back = -HANDLE_FACE * BOW_TIP_BACK;
    let tips = [
        grip + HANDLE_AXIS * BOW_HALF + back,
        grip - HANDLE_AXIS * BOW_HALF + back,
    ]
    .map(|t| lp + (lr * t).as_dvec3());
    let rest = (tips[0] + tips[1]) * 0.5;
    let nock = if nocked {
        rp + (rr * GRIP).as_dvec3()
    } else {
        rest
    };
    let mut strings = world.query::<(
        &BowString,
        &mut Transform,
        &mut GlobalTransform,
        &mut MeshRenderer,
    )>();
    let mut any = false;
    for (s, mut t, mut gt, mut renderer) in strings.iter_mut(world) {
        if s.archer != Some(h) {
            continue;
        }
        any = true;
        match s.part {
            StringPart::Upper => span(&mut t, tips[0], nock),
            StringPart::Lower => span(&mut t, tips[1], nock),
            StringPart::Arrow => {
                if renderer.visible != nocked {
                    renderer.visible = nocked;
                }
                let toward = (rest - nock).normalize_or(DVec3::NEG_Z);
                span(&mut t, nock, nock + toward * f64::from(ARROW_LENGTH));
            }
        }
        *gt = GlobalTransform::from(*t);
    }
    any.then_some(nock)
}

/// Stretch a unit-tall cylinder from `a` to `b`.
fn span(t: &mut Transform, a: DVec3, b: DVec3) {
    let d = (b - a).as_vec3();
    t.translation = (a + b) * 0.5;
    t.rotation = Quat::from_rotation_arc(Vec3::Y, d.normalize_or(Vec3::Y));
    t.scale = Vec3::new(1.0, d.length().max(1e-4), 1.0);
}

/// Where an arrow leaves the string: the nock while the bow is raised in the hero's hands.
pub fn nock(world: &World) -> Option<DVec3> {
    let h = world.get_resource::<Hands>()?;
    h.nock.filter(|_| h.bow > 0.5)
}

pub fn register(app: &mut App) {
    app.init_resource::<Hands>().add_systems(
        PostUpdate,
        hold.before(WorldShiftSet::Write)
            .before(UpdateSet::Propagate),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        a.distance(b) < 1e-3
    }

    #[test]
    fn a_hand_turns_its_knuckles_and_thumb_where_it_is_told() {
        // At rest a hand hangs, knuckles down and thumb ahead: no turn at all.
        let rest = hand_turn(Vec3::NEG_Y, Vec3::NEG_Z);
        assert!(rest.angle_between(Quat::IDENTITY) < 1e-3);
        let aim = Vec3::new(0.3, 0.1, -1.0).normalize();
        let q = hand_turn(aim, Vec3::Y);
        assert!(close(q * Vec3::NEG_Y, aim));
        // The thumb up, square to the knuckles.
        let t = q * Vec3::NEG_Z;
        assert!(t.dot(aim).abs() < 1e-4 && t.y > 0.9);
    }

    #[test]
    fn the_arm_reaches_the_fist_with_its_own_lengths_and_the_elbow_toward_the_pole() {
        let shoulder = Vec3::new(-0.18, 1.4, 0.0);
        let goal = Goal {
            fist: Vec3::new(-0.1, 1.15, -0.35),
            rot: hand_turn(Vec3::NEG_Z, Vec3::Y),
            pole: Vec3::new(-0.3, -1.0, 0.2),
        };
        let (elbow, wrist, upper, lower) = solve(shoulder, 0.28, 0.25, &goal);
        assert!((elbow.distance(shoulder) - 0.28).abs() < 1e-3);
        assert!((wrist.distance(elbow) - 0.25).abs() < 1e-3);
        assert!(
            close(wrist + goal.rot * GRIP, goal.fist),
            "the fist on its mark"
        );
        // The bones hang along their −Y toward the next joint.
        assert!(close(upper * Vec3::NEG_Y, (elbow - shoulder).normalize()));
        assert!(close(lower * Vec3::NEG_Y, (wrist - elbow).normalize()));
        // The elbow down and out, toward the pole, from the shoulder–wrist line.
        let mid = shoulder.lerp(wrist, 0.5);
        assert!((elbow - mid).dot(goal.pole) > 0.0);
        // Out of reach: straight toward it, the lengths still kept.
        let far = Goal {
            fist: Vec3::new(-0.18, 1.4, -2.0),
            ..goal
        };
        let (elbow, wrist, ..) = solve(shoulder, 0.28, 0.25, &far);
        assert!((elbow.distance(shoulder) - 0.28).abs() < 1e-3);
        assert!((wrist.distance(shoulder) - 0.53).abs() < 2e-3);
    }

    #[test]
    fn standing_side_on_turns_the_body_and_brings_the_face_back() {
        let mut pose = SkeletonPose {
            names: ["root", "hips", "neck", "head", "upper_arm_l"]
                .map(String::from)
                .into(),
            parents: vec![None, Some(0), Some(1), Some(2), Some(1)].into(),
            bones: vec![Default::default(); 5],
        };
        let at = [
            Vec3::ZERO,
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 1.5, 0.0),
            Vec3::new(0.0, 1.6, -0.02),
            Vec3::new(-0.18, 1.4, 0.0),
        ];
        for (b, p) in pose.bones.iter_mut().zip(at) {
            b.translation = p;
        }
        stand(&mut pose, -BOW_STANCE, BOW_STANCE * HEAD_BACK);
        // The left shoulder swings round toward the mark ahead (−Z).
        assert!(pose.bones[4].translation.z < -0.1);
        // The face looks most of the way back to the mark.
        let face = pose.bones[3].rotation * Vec3::NEG_Z;
        let off = face.angle_between(Vec3::NEG_Z);
        assert!(off < BOW_STANCE * 0.2, "{off}");
        assert_eq!(pose.bones[0].translation, Vec3::ZERO);
    }
}
