//! First person with a body: a camera at a character's eyes that still sees its own arms,
//! legs and what its hands hold.
//!
//! Put [`FirstPersonView`] on the game's camera, naming the body. Each frame, after the
//! game's camera has turned to where the player looks (`UpdateSet::Camera`), it moves the
//! camera to the eyes: the head (from the last pose) plus a few centimetres up and ahead
//! ([`EYE_UP`], [`EYE_AHEAD`]), side to side at once but up and down through a short
//! low-pass ([`EYE_SETTLE`]) so the step-by-step bob of the head does not shake the view.
//! The rotation stays the game's (input only, no lag: lag in first person makes people
//! sick). The near plane comes in to [`NEAR`] so the hands don't clip.
//!
//! The body gets a [`FirstPerson`] it reads in the IK stage: the look spreads down the spine
//! (spine, chest, neck and head, [`LOOK_CHAIN`]) so the arms and what they hold follow the
//! view up and down; the head shrinks to nothing at the neck so the camera doesn't see the
//! inside of it; and while it aims a bow, casts or holds a gun up, its hands are steadied:
//! moved by however far the real eyes are from the camera's, so they stay still in the view
//! while the body bobs under them. Turning the whole body to the view (beyond the spine's
//! [`MAX_TWIST_DEG`]) is the mover's: face the body to the camera's yaw in first person.
//!
//! A [`crate::talk::ConversationCamera`] on the same camera wins while it frames someone.

use engine_core::prelude::*;
use engine_world::animation::SkeletonPose;

use crate::animator::Animator;
use crate::ik::{Limb, look_at};
use crate::xform::smoothing;

/// The eyes above the head bone's pivot, m.
pub const EYE_UP: f32 = 0.075;
/// The eyes ahead of the head bone's pivot along the look, m.
pub const EYE_AHEAD: f32 = 0.1;
/// Time constant of the vertical low-pass on the eye height, s.
pub const EYE_SETTLE: f32 = 0.3;
/// Near plane while in first person, m.
pub const NEAR: f32 = 0.05;
/// How far the spine and head turn the body toward the view (beyond that the mover turns
/// it), degrees.
pub const MAX_TWIST_DEG: f32 = 80.0;
/// How the look is shared from spine to head.
pub const LOOK_CHAIN: [(&str, f32); 4] = [
    ("spine", 0.1),
    ("chest", 0.25),
    ("neck", 0.25),
    ("head", 0.4),
];
/// How far ahead of the chest the eyes may go (a bowed head, a bent back), m: looking down,
/// the view stays over the chest so it sees the body and the feet.
pub const EYE_MAX_AHEAD: f32 = 0.2;
/// How far a steadied hand may be moved, m.
pub const STEADY_MAX: f32 = 0.1;

/// On a camera: see through `body`'s eyes while `on`.
#[derive(Component, Debug, Clone)]
pub struct FirstPersonView {
    pub body: Entity,
    pub on: bool,
    /// The smoothed eye in the body's frame, and the near plane the camera had before.
    eye: Option<Vec3>,
    near_before: Option<f32>,
}

impl FirstPersonView {
    pub fn new(body: Entity) -> Self {
        Self {
            body,
            on: true,
            eye: None,
            near_before: None,
        }
    }
}

/// On a body seen from inside (kept by [`FirstPersonView`]).
#[derive(Component, Debug, Clone, Default)]
pub struct FirstPerson {
    /// Seen from inside now.
    pub on: bool,
    /// Where the view looks, world direction.
    pub look: Vec3,
    /// Where the camera's eyes are, in the body's frame.
    pub eye: Vec3,
    /// How far the look turns the spine (eased), and the hands are steadied, 0..1.
    pub(crate) weight: f32,
    pub(crate) steady: f32,
}

/// The states whose hands are steadied in first person.
const STEADY_STATES: [&str; 9] = [
    crate::build::weapons::BOW_DRAW,
    crate::build::weapons::BOW_HOLD,
    crate::build::weapons::BOW_LOOSE,
    crate::build::weapons::RIFLE_AIM,
    crate::build::weapons::RIFLE_FIRE,
    crate::build::humanoid::CAST_ONE_HAND,
    crate::build::humanoid::CAST_TWO_HAND,
    crate::build::humanoid::CHANNEL,
    crate::build::humanoid::CHANNELING,
];

/// Give the bodies first-person views name their [`FirstPerson`] (setup, with the other
/// inserts).
pub(crate) fn give_first_person(
    mut commands: Commands,
    views: Query<&FirstPersonView>,
    bodies: Query<(), (With<Animator>, Without<FirstPerson>)>,
) {
    for v in &views {
        if bodies.contains(v.body) {
            commands.entity(v.body).try_insert(FirstPerson::default());
        }
    }
}

/// Put first-person cameras at their bodies' eyes (Update, after the game's camera).
#[allow(clippy::type_complexity)]
pub(crate) fn first_person_camera(
    time: Res<Time>,
    mut cams: Query<
        (
            &mut FirstPersonView,
            &mut Transform,
            Option<&mut engine_render::Camera>,
            Option<&crate::talk::ConversationCamera>,
        ),
        Without<FirstPerson>,
    >,
    mut bodies: Query<
        (
            Entity,
            &Transform,
            Option<&SkeletonPose>,
            Option<&mut FirstPerson>,
        ),
        Without<FirstPersonView>,
    >,
) {
    let dt = time.delta_secs();
    let mut seen: Vec<Entity> = Vec::new();
    for (mut view, mut t, camera, talk) in &mut cams {
        let framing = talk.is_some_and(|c| c.on.is_some());
        let on = view.on && !framing;
        // The near plane in and out.
        if let Some(mut cam) = camera
            && let engine_render::Projection::Perspective { near, .. } = &mut cam.projection
        {
            match (on, view.near_before) {
                (true, None) => {
                    view.near_before = Some(*near);
                    *near = NEAR;
                }
                (false, Some(before)) => {
                    *near = before;
                    view.near_before = None;
                }
                _ => {}
            }
        }
        if !on {
            view.eye = None;
            continue;
        }
        let Ok((body, bt, pose, fp)) = bodies.get_mut(view.body) else {
            continue;
        };
        let bone = |name: &str| pose.and_then(|p| p.index_of(name).map(|i| p.bones[i].translation));
        let Some(head) = bone("head") else {
            continue;
        };
        // Up and down settles; side to side and ahead follows at once.
        let want = head + Vec3::Y * EYE_UP;
        let eye = match view.eye {
            Some(e) => Vec3::new(
                want.x,
                e.y + (want.y - e.y) * smoothing(dt, EYE_SETTLE),
                want.z,
            ),
            None => want,
        };
        view.eye = Some(eye);
        let look = t.rotation * Vec3::NEG_Z;
        // Ahead of the head along the view's heading (not down into the chest), but never
        // far out over the chest.
        let flat = (bt.rotation.inverse() * look)
            .with_y(0.0)
            .normalize_or(Vec3::NEG_Z);
        let mut at = eye + flat * EYE_AHEAD;
        if let Some(chest) = bone("chest") {
            at.z = at.z.max(chest.z - EYE_MAX_AHEAD);
        }
        let world = bt.translation + (bt.rotation * at).as_dvec3();
        t.translation = world;
        seen.push(body);
        // (A body named by a view gets its `FirstPerson` in setup, the frame before.)
        if let Some(mut fp) = fp {
            fp.on = true;
            fp.look = look;
            fp.eye = eye;
        }
    }
    for (body, .., fp) in &mut bodies {
        if let Some(mut fp) = fp
            && fp.on
            && !seen.contains(&body)
        {
            fp.on = false;
        }
    }
}

/// The body seen from inside: the look down the spine, the hands steadied (IK stage, last).
pub(crate) fn first_person_body(
    time: Res<Time>,
    mut q: Query<(&mut Animator, &mut FirstPerson, &GlobalTransform)>,
) {
    let dt = time.delta_secs();
    for (mut animator, mut fp, gt) in &mut q {
        let aiming = animator.graph().is_some_and(|g| {
            g.active_states()
                .iter()
                .any(|s| STEADY_STATES.contains(&s.as_str()))
        });
        let (want, want_steady) = if fp.on {
            (1.0, if aiming { 1.0 } else { 0.0 })
        } else {
            (0.0, 0.0)
        };
        let k = smoothing(dt, 0.12);
        fp.weight += (want - fp.weight) * k;
        fp.steady += (want_steady - fp.steady) * k;
        if fp.on {
            fp.weight = fp.weight.max(0.999 * want);
        }
        if fp.weight < 1e-3 || !animator.posed() {
            continue;
        }
        let s = animator.skeleton.clone();
        let chain: Vec<(usize, f32)> = LOOK_CHAIN
            .iter()
            .filter_map(|(b, w)| s.index_of(b).map(|i| (i, *w)))
            .collect();
        let Some(&(head, _)) = chain.last() else {
            continue;
        };
        animator.refresh_model();
        // Aiming, the upper body rides level over the walking hips: their pitch and roll
        // (and the twist of each step) taken back out at the spine.
        if fp.steady > 1e-3
            && let (Some(hips), Some(spine)) = (s.index_of("hips"), s.index_of("spine"))
        {
            let mut edit = animator.edit();
            let sway = edit.model[hips].r * s.rest_model[hips].r.conjugate();
            let back = Quat::IDENTITY.slerp(sway.conjugate(), fp.steady);
            edit.rotate_model(spine, back);
        }
        let look = (gt.rotation().inverse() * fp.look).normalize_or(Vec3::NEG_Z);
        {
            let mut edit = animator.edit();
            let from = edit.position(head);
            look_at(
                &mut edit,
                &chain,
                Vec3::NEG_Z,
                from + look * 10.0,
                MAX_TWIST_DEG.to_radians(),
                fp.weight,
            );
        }
        // Steady hands: by however far the real eyes are from the camera's.
        if fp.steady > 1e-3 {
            let mut edit = animator.edit();
            let eye = edit.position(head) + Vec3::Y * EYE_UP;
            let shift = (fp.eye - eye).clamp_length_max(STEADY_MAX) * fp.steady;
            let chest = s.index_of("chest").map(|c| edit.model[c].r);
            for side in ["l", "r"] {
                let bones = [
                    format!("upper_arm_{side}"),
                    format!("lower_arm_{side}"),
                    format!("hand_{side}"),
                ]
                .map(|b| s.index_of(&b));
                let [Some(upper), Some(lower), Some(hand)] = bones else {
                    continue;
                };
                let out = if side == "l" { -0.6 } else { 0.6 };
                let pole = chest.unwrap_or(Quat::IDENTITY) * Vec3::new(out, 0.0, 1.0);
                let target = edit.position(hand) + shift;
                let held = edit.model[hand].r;
                crate::ik::two_bone_live(
                    &mut edit,
                    upper,
                    lower,
                    hand,
                    target,
                    Limb {
                        end_rotation: Some((held, 1.0)),
                        ..Limb::animated(pole)
                    },
                );
            }
        }
    }
}

/// Hide the head of a body seen from inside (output stage, with severed parts).
pub(crate) fn hide_heads(mut q: Query<(&FirstPerson, &mut Animator)>) {
    for (fp, mut animator) in &mut q {
        if !fp.on || !animator.posed() {
            continue;
        }
        if let Some(h) = animator.skeleton.index_of("head") {
            animator.local[h].s = Vec3::splat(crate::wounds::SEVERED_SCALE);
        }
    }
}
