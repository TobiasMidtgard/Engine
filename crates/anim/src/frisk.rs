//! Patting down someone lying on its back and taking its purse ([`crate::build::humanoid`]'s
//! frisk clips): the thief's side played over its body, and the purse, drawn on the body's
//! belt and then in the thief's right hand.
//!
//! * Set [`PURSE_ON_BELT`] to 1 on a body to draw a leather purse hanging at its left hip.
//! * Lay the body on its back, kneel the thief at
//!   [`FRISKER_AT`](crate::build::humanoid::FRISKER_AT) turned
//!   [`FRISK_TURN`](crate::build::humanoid::FRISK_TURN) and fire `pat_down` on the thief and
//!   `patted_down` on the body in the same frame. At
//!   [`PURSE_TAKEN_AT`](crate::build::humanoid::PURSE_TAKEN_AT) the body's `purse_on_belt`
//!   drops to 0 and the thief's [`HOLDING_PURSE`] goes to 1: the purse stays in the right hand
//!   until the game sets it back to 0 (stowed, dropped, handed on).
//! * The game's `hide_props` hides both.

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::attach::BoneAttachment;
use crate::build::humanoid::{PAT_DOWN, PURSE_GRABBED, PURSE_OFF};

/// The game's: a purse at this body's belt (0 or 1). Dropped to 0 when it is taken.
pub const PURSE_ON_BELT: &str = "purse_on_belt";
/// In the right hand (0 or 1): set to 1 when it is taken; the game clears it.
pub const HOLDING_PURSE: &str = "holding_purse";

const LEATHER: u32 = 0x6a4428;
const CORD: u32 = 0xc9a35a;

/// The purse drawn on a person: at the belt, or in the hand; its parts.
#[derive(Component, Debug, Clone)]
pub struct PurseDrawn {
    pub held: bool,
    pub parts: Vec<Entity>,
}

/// Play the thief's side over its body.
pub(crate) fn play_frisk(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
) {
    for t in triggers.read() {
        if t.name != PAT_DOWN {
            continue;
        }
        let Ok(mut animator) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if let Some(clip) = library.clip(PAT_DOWN) {
            animator.play_over(clip, 0.2, 0.3);
        }
    }
}

/// The purse changes hands as the clips say.
pub(crate) fn note_purse(mut q: Query<(&Animator, &mut AnimationParams)>) {
    for (animator, mut params) in &mut q {
        if animator.curve(PURSE_OFF) > 0.5 && params.get(PURSE_ON_BELT) != 0.0 {
            params.set(PURSE_ON_BELT, 0.0);
        }
        if animator.curve(PURSE_GRABBED) > 0.5 && params.get(HOLDING_PURSE) < 0.5 {
            params.set(HOLDING_PURSE, 1.0);
        }
    }
}

type Part = (&'static str, Shape, u32, Vec3, Quat);

/// A plump leather purse with its drawn neck and cord, its middle at `at` on `bone` (the
/// character's frame as at rest, from the bone's joint), its neck along `up`.
fn purse(bone: &'static str, at: Vec3, up: Vec3) -> Vec<Part> {
    let up = up.normalize();
    let along = Quat::from_rotation_arc(Vec3::Y, up);
    vec![
        (
            bone,
            Shape::Sphere {
                radius: 0.045,
                segments: 14,
            },
            LEATHER,
            at,
            Quat::IDENTITY,
        ),
        (
            bone,
            Shape::Cylinder {
                radius: 0.015,
                height: 0.035,
                segments: 12,
            },
            LEATHER,
            at + up * 0.05,
            along,
        ),
        (
            bone,
            Shape::Torus {
                radius: 0.017,
                tube: 0.003,
                segments: 12,
            },
            CORD,
            at + up * 0.058,
            along,
        ),
    ]
}

/// At the belt: hanging at the front of the left hip on its thong.
fn at_belt() -> Vec<Part> {
    let at = Vec3::new(-0.15, -0.11, -0.1);
    let mut parts = purse("hips", at, Vec3::Y);
    parts.push((
        "hips",
        Shape::Cylinder {
            radius: 0.004,
            height: 0.07,
            segments: 6,
        },
        CORD,
        at + Vec3::Y * 0.09,
        Quat::IDENTITY,
    ));
    parts
}

/// In the right hand: in the palm, the neck up past the thumb.
fn in_hand() -> Vec<Part> {
    purse(
        "hand_r",
        Vec3::new(0.0, -0.08, -0.03),
        Vec3::new(0.0, 0.3, -1.0),
    )
}

/// Draw each purse where it is: at the belt, or in the hand.
pub(crate) fn dress_purses(
    mut commands: Commands,
    people: Query<(Entity, &Animator, &AnimationParams, Option<&PurseDrawn>)>,
) {
    for (person, animator, params, drawn) in &people {
        let want = if params.get("hide_props") != 0.0 {
            None
        } else if params.get(HOLDING_PURSE) > 0.5 {
            Some(true)
        } else if params.get(PURSE_ON_BELT) > 0.5 {
            Some(false)
        } else {
            None
        };
        if drawn.map(|d| d.held) == want {
            continue;
        }
        if let Some(d) = drawn {
            for &p in &d.parts {
                commands.entity(p).despawn();
            }
        }
        let Some(held) = want else {
            commands.entity(person).remove::<PurseDrawn>();
            continue;
        };
        let s = &animator.skeleton;
        let parts = if held { in_hand() } else { at_belt() }
            .into_iter()
            .filter_map(|(bone, shape, colour, at, turn)| {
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
                                StandardMaterial::hex(colour).with_roughness(0.8),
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
        commands.entity(person).insert(PurseDrawn { held, parts });
    }
}
