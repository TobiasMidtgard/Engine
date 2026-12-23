//! First aid for someone lying hurt on their back ([`crate::build::humanoid`]'s first-aid
//! clips): the helper's side played over its body, and what is handled: a bandage roll and the
//! bandage bound round the thigh, and a leather water flask.
//!
//! * Lay the hurt one on its back. Kneel the helper at
//!   [`BINDER_AT`](crate::build::humanoid::BINDER_AT) (the right thigh) turned
//!   [`AID_TURN`](crate::build::humanoid::AID_TURN) and fire `bind_leg` on the helper and
//!   `leg_bound` on the body in the same frame; or at
//!   [`WATERER_AT`](crate::build::humanoid::WATERER_AT) (the head) and fire `give_drink` and
//!   `drink_given`.
//! * The roll and the flask show in the helper's right hand while the clip has them out. At
//!   [`BOUND_AT`](crate::build::humanoid::BOUND_AT) the body's [`BANDAGED_LEG`] goes to 1 and
//!   the bandage stays on the right thigh until the game sets it back to 0; the game can also
//!   set it on its own (someone found already bound).
//! * The game's `hide_props` hides all of it.

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::attach::BoneAttachment;
use crate::build::humanoid::{AID_FLASK, BANDAGE_ROLL, BIND_LEG, GIVE_DRINK, THIGH_BOUND};
use crate::skeleton::Skeleton;

/// The game's, and set by the binding: a bandage round this body's right thigh (0 or 1).
pub const BANDAGED_LEG: &str = "bandaged_leg";

const LINEN: u32 = 0xd8cfbd;
const BLOOD: u32 = 0x6a1a14;
const LEATHER: u32 = 0x5a3a22;
const CORK: u32 = 0x9a7a52;

/// What is drawn on a person (bits: [`BOUND`], [`ROLL`], [`FLASK`]) and its parts.
#[derive(Component, Debug, Clone)]
pub struct AidDrawn {
    pub what: u8,
    pub parts: Vec<Entity>,
}

const BOUND: u8 = 1;
const ROLL: u8 = 2;
const FLASK: u8 = 4;

/// Play the helper's side over its body.
pub(crate) fn play_first_aid(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
) {
    for t in triggers.read() {
        if t.name != BIND_LEG && t.name != GIVE_DRINK {
            continue;
        }
        let Ok(mut animator) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if let Some(clip) = library.clip(&t.name) {
            animator.play_over(clip, 0.2, 0.3);
        }
    }
}

/// The bandage stays on once it is tied.
pub(crate) fn note_bandage(mut q: Query<(&Animator, &mut AnimationParams)>) {
    for (animator, mut params) in &mut q {
        if animator.curve(THIGH_BOUND) > 0.5 && params.get(BANDAGED_LEG) < 0.5 {
            params.set(BANDAGED_LEG, 1.0);
        }
    }
}

type Part = (&'static str, Shape, u32, Vec3, Quat);

/// Linen turns round the right thigh over the wound, a hand's width above the knee, and the
/// blood come through on its front (bone, shape, colour, centre and turn in the character's
/// frame as at rest).
fn bandage_parts(s: &Skeleton) -> Vec<Part> {
    let hip = s.rest_model[s.bone("upper_leg_r")].t;
    let knee = s.rest_model[s.bone("lower_leg_r")].t;
    let length = (knee - hip).length();
    let along = (knee - hip) / length.max(1e-4);
    let side = along.any_orthonormal_vector();
    let mut parts: Vec<Part> = (0..7)
        .map(|k| {
            let u = 0.5 + 0.035 * k as f32;
            let slant = Quat::from_axis_angle(side, if k % 2 == 0 { 0.12 } else { -0.1 });
            (
                "upper_leg_r",
                Shape::Torus {
                    radius: 0.098 - 0.01 * (u - 0.5) / 0.21,
                    tube: 0.012,
                    segments: 32,
                },
                LINEN,
                along * length * u,
                slant * Quat::from_rotation_arc(Vec3::Y, along),
            )
        })
        .collect();
    // The layers under the turns, wrapped flat round the thigh.
    parts.push((
        "upper_leg_r",
        Shape::Cylinder {
            radius: 0.1,
            height: 0.2 * length,
            segments: 32,
        },
        LINEN,
        along * length * 0.605,
        Quat::from_rotation_arc(Vec3::Y, along),
    ));
    // The knot on top, and the stain under it.
    let front = Vec3::NEG_Z;
    parts.push((
        "upper_leg_r",
        Shape::Sphere {
            radius: 0.016,
            segments: 12,
        },
        LINEN,
        along * length * 0.6 + front * 0.108,
        Quat::IDENTITY,
    ));
    parts.push((
        "upper_leg_r",
        Shape::Sphere {
            radius: 0.024,
            segments: 14,
        },
        BLOOD,
        along * length * 0.55 + front * 0.1 + Vec3::X * 0.025,
        Quat::IDENTITY,
    ));
    parts
}

/// The roll in the right fist, its free end hanging from it.
fn roll_parts() -> Vec<Part> {
    vec![
        (
            "hand_r",
            Shape::Cylinder {
                radius: 0.028,
                height: 0.075,
                segments: 20,
            },
            LINEN,
            Vec3::new(0.0, -0.075, -0.02),
            Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
        ),
        (
            "hand_r",
            Shape::Cuboid {
                size: [0.05, 0.16, 0.004],
            },
            LINEN,
            Vec3::new(0.0, -0.17, -0.03),
            Quat::from_rotation_x(0.2),
        ),
    ]
}

/// A leather flask in the right fist, neck up past the thumb and stopped.
fn flask_parts() -> Vec<Part> {
    let up = Quat::IDENTITY;
    vec![
        (
            "hand_r",
            Shape::RoundedCuboid {
                size: [0.06, 0.15, 0.11],
                radius: 0.028,
                segments: 0,
            },
            LEATHER,
            Vec3::new(0.0, -0.08, -0.03),
            up,
        ),
        (
            "hand_r",
            Shape::Cylinder {
                radius: 0.013,
                height: 0.05,
                segments: 14,
            },
            LEATHER,
            Vec3::new(0.0, 0.01, -0.06),
            up,
        ),
        (
            "hand_r",
            Shape::Cylinder {
                radius: 0.011,
                height: 0.02,
                segments: 12,
            },
            CORK,
            Vec3::new(0.0, 0.04, -0.06),
            up,
        ),
    ]
}

/// Draw on each person what it has: the bandage, the roll, the flask.
pub(crate) fn dress_aid(
    mut commands: Commands,
    people: Query<(Entity, &Animator, &AnimationParams, Option<&AidDrawn>)>,
) {
    for (person, animator, params, drawn) in &people {
        let mut what = 0;
        if params.get("hide_props") == 0.0 {
            if params.get(BANDAGED_LEG) > 0.5 {
                what |= BOUND;
            }
            if animator.curve(BANDAGE_ROLL) > 0.5 {
                what |= ROLL;
            }
            if animator.curve(AID_FLASK) > 0.5 {
                what |= FLASK;
            }
        }
        if drawn.map_or(0, |d| d.what) == what {
            continue;
        }
        if let Some(d) = drawn {
            for &p in &d.parts {
                commands.entity(p).despawn();
            }
        }
        if what == 0 {
            commands.entity(person).remove::<AidDrawn>();
            continue;
        }
        let s = &animator.skeleton;
        if s.index_of("upper_leg_r").is_none() || s.index_of("hand_r").is_none() {
            continue;
        }
        let mut all = Vec::new();
        if what & BOUND != 0 {
            all.extend(bandage_parts(s));
        }
        if what & ROLL != 0 {
            all.extend(roll_parts());
        }
        if what & FLASK != 0 {
            all.extend(flask_parts());
        }
        let parts = all
            .into_iter()
            .filter_map(|(bone, shape, colour, at, turn)| {
                let b = s.index_of(bone)?;
                // Placed in the character's frame as at rest, from the bone's joint; the
                // socket is in the bone's frame.
                let rest = s.rest_model[b].r.inverse();
                let t = Transform::default();
                let rough = if colour == BLOOD { 0.6 } else { 0.9 };
                Some(
                    commands
                        .spawn((
                            t,
                            GlobalTransform::from(t),
                            MeshRenderer::new(
                                shape,
                                StandardMaterial::hex(colour).with_roughness(rough),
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
        commands.entity(person).insert(AidDrawn { what, parts });
    }
}
