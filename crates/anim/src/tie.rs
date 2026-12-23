//! Tying the wrists of someone lying on its face ([`crate::build::humanoid`]'s tie clips): the
//! captor's side played over its body, the coil of rope in its hand, and the rope bound round
//! the body's wrists.
//!
//! * The body lies on its face (`out_cold_front`). Kneel the captor at
//!   [`TIER_AT`](crate::build::humanoid::TIER_AT) turned
//!   [`TIE_TURN`](crate::build::humanoid::TIE_TURN) and fire `tie_wrists` on the captor and
//!   `wrists_tied` on the body in the same frame. The coil shows in the captor's right hand
//!   while it winds; at [`BOUND_TIGHT_AT`](crate::build::humanoid::BOUND_TIGHT_AT) the body's
//!   [`WRISTS_BOUND`] goes to 1 and the rope stays on its wrists until the game sets it back
//!   to 0 (cut free). The body lies on in `tied_face_down`.
//! * The game's `hide_props` hides it all.

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::attach::BoneAttachment;
use crate::build::humanoid::{ROPE_IN_HAND, TIE_WRISTS, WRISTS_ROPED};
use crate::skeleton::Skeleton;

/// The game's, and set by the tying: rope round this body's wrists (0 or 1).
pub const WRISTS_BOUND: &str = "wrists_bound";

const HEMP: u32 = 0x9a8458;

/// What is drawn on a person (`bound` wrists, the `coil` in hand) and its parts.
#[derive(Component, Debug, Clone)]
pub struct RopeDrawn {
    pub bound: bool,
    pub coil: bool,
    pub parts: Vec<Entity>,
}

/// Play the captor's side over its body.
pub(crate) fn play_tie(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
) {
    for t in triggers.read() {
        if t.name != TIE_WRISTS {
            continue;
        }
        let Ok(mut animator) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if let Some(clip) = library.clip(TIE_WRISTS) {
            animator.play_over(clip, 0.2, 0.3);
        }
    }
}

/// The rope stays on once it is knotted.
pub(crate) fn note_rope(mut q: Query<(&Animator, &mut AnimationParams)>) {
    for (animator, mut params) in &mut q {
        if animator.curve(WRISTS_ROPED) > 0.5 && params.get(WRISTS_BOUND) < 0.5 {
            params.set(WRISTS_BOUND, 1.0);
        }
    }
}

type Part = (&'static str, Shape, Vec3, Quat);

/// Turns of rope round each wrist (up the forearm from the hand's joint), the knot between
/// them and its loose end.
fn bound_parts(s: &Skeleton) -> Vec<Part> {
    let mut parts = Vec::new();
    for (hand, arm) in [("hand_l", "lower_arm_l"), ("hand_r", "lower_arm_r")] {
        let (Some(h), Some(a)) = (s.index_of(hand), s.index_of(arm)) else {
            continue;
        };
        let up = (s.rest_model[a].t - s.rest_model[h].t).normalize_or_zero();
        let side = up.any_orthonormal_vector();
        for (k, d) in [0.0f32, 0.018, 0.036, 0.054].into_iter().enumerate() {
            let tilt = Quat::from_axis_angle(side, if k % 2 == 0 { 0.15 } else { -0.12 });
            parts.push((
                hand,
                Shape::Torus {
                    radius: 0.038,
                    tube: 0.009,
                    segments: 20,
                },
                up * (d + 0.012),
                tilt * Quat::from_rotation_arc(Vec3::Y, up),
            ));
        }
        if hand == "hand_l" {
            parts.push((
                hand,
                Shape::Sphere {
                    radius: 0.02,
                    segments: 10,
                },
                up * 0.03 + side * 0.045,
                Quat::IDENTITY,
            ));
            parts.push((
                hand,
                Shape::Cylinder {
                    radius: 0.006,
                    height: 0.12,
                    segments: 6,
                },
                up * -0.03 + side * 0.05,
                Quat::from_rotation_arc(Vec3::Y, up),
            ));
        }
    }
    parts
}

/// A coil of rope hanging from the right fist.
fn coil_parts() -> Vec<Part> {
    vec![
        (
            "hand_r",
            Shape::Torus {
                radius: 0.08,
                tube: 0.014,
                segments: 24,
            },
            Vec3::new(0.0, -0.1, -0.02),
            Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
        ),
        (
            "hand_r",
            Shape::Torus {
                radius: 0.075,
                tube: 0.013,
                segments: 24,
            },
            Vec3::new(0.012, -0.105, -0.025),
            Quat::from_rotation_z(std::f32::consts::FRAC_PI_2 + 0.15),
        ),
    ]
}

/// Draw on each person its rope: bound round the wrists, or coiled in the hand.
pub(crate) fn dress_ropes(
    mut commands: Commands,
    people: Query<(Entity, &Animator, &AnimationParams, Option<&RopeDrawn>)>,
) {
    for (person, animator, params, drawn) in &people {
        let shown = params.get("hide_props") == 0.0;
        let bound = shown && params.get(WRISTS_BOUND) > 0.5;
        let coil = shown && animator.curve(ROPE_IN_HAND) > 0.5;
        if drawn.map_or((false, false), |d| (d.bound, d.coil)) == (bound, coil) {
            continue;
        }
        if let Some(d) = drawn {
            for &p in &d.parts {
                commands.entity(p).despawn();
            }
        }
        if !bound && !coil {
            commands.entity(person).remove::<RopeDrawn>();
            continue;
        }
        let s = &animator.skeleton;
        let mut all = Vec::new();
        if bound {
            all.extend(bound_parts(s));
        }
        if coil {
            all.extend(coil_parts());
        }
        let parts = all
            .into_iter()
            .filter_map(|(bone, shape, at, turn)| {
                let b = s.index_of(bone)?;
                // Placed in the character's frame as at rest; the socket is in the bone's.
                let rest = s.rest_model[b].r.inverse();
                let t = Transform::default();
                Some(
                    commands
                        .spawn((
                            t,
                            GlobalTransform::from(t),
                            MeshRenderer::new(
                                shape,
                                StandardMaterial::hex(HEMP).with_roughness(0.95),
                            ),
                            BoneAttachment {
                                offset: rest * at,
                                rotation: rest * turn,
                                ..BoneAttachment::new(person, bone)
                            },
                        ))
                        .id(),
                )
            })
            .collect();
        commands
            .entity(person)
            .insert(RopeDrawn { bound, coil, parts });
    }
}
