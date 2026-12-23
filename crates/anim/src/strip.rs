//! Taking a cloak off a body on its back ([`crate::build::humanoid`]'s strip clips): the
//! stripper's side played over its body, and the cloak itself, drawn as a stand-in wool cloak
//! spread on the ground under the body while it wears one and as a bundle in the stripper's
//! right hand after.
//!
//! * Set [`CLOAKED`] to 1 on a body lying on its back to draw its cloak spread under it, from
//!   the shoulders to the knees (it stays flat on the ground as the body is rolled off it).
//! * Lay the body on its back, kneel the stripper at
//!   [`STRIPPER_AT`](crate::build::humanoid::STRIPPER_AT) turned
//!   [`STRIPPER_TURN`](crate::build::humanoid::STRIPPER_TURN) and fire `strip_cloak` on the
//!   stripper and `cloak_stripped` on the body in the same frame. At
//!   [`CLOAK_TAKEN_AT`](crate::build::humanoid::CLOAK_TAKEN_AT) the body's `cloaked` drops to
//!   0 and the stripper's [`HOLDING_CLOAK`] goes to 1: the bundle stays in the right hand
//!   until the game sets it back to 0 (put away, put on, dropped).
//! * The game's `hide_props` hides both.

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::attach::BoneAttachment;
use crate::build::humanoid::{CLOAK_OFF, CLOAK_TAKEN, STRIP_CLOAK};

/// The game's: this body wears a cloak (0 or 1). Dropped to 0 when it is taken off.
pub const CLOAKED: &str = "cloaked";
/// Held in the right hand, bundled (0 or 1): set to 1 when it is taken; the game clears it.
pub const HOLDING_CLOAK: &str = "holding_cloak";

/// The cloak's wool.
const WOOL: u32 = 0x5c2328;

/// The cloak drawn on a person: worn, or held bundled; its parts.
#[derive(Component, Debug, Clone)]
pub struct CloakDrawn {
    pub held: bool,
    pub parts: Vec<Entity>,
}

/// Play the stripper's side over its body.
pub(crate) fn play_strip(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<&mut Animator>,
) {
    for t in triggers.read() {
        if t.name != STRIP_CLOAK {
            continue;
        }
        let Ok(mut animator) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        if let Some(clip) = library.clip(STRIP_CLOAK) {
            animator.play_over(clip, 0.2, 0.3);
        }
    }
}

/// The cloak changes hands as the clips say.
pub(crate) fn note_cloak(mut q: Query<(&Animator, &mut AnimationParams)>) {
    for (animator, mut params) in &mut q {
        if animator.curve(CLOAK_OFF) > 0.5 && params.get(CLOAKED) != 0.0 {
            params.set(CLOAKED, 0.0);
        }
        if animator.curve(CLOAK_TAKEN) > 0.5 && params.get(HOLDING_CLOAK) < 0.5 {
            params.set(HOLDING_CLOAK, 1.0);
        }
    }
}

/// The bundle in the right hand (bone, shape, centre and turn in the character's frame as at
/// rest, from the hand's joint).
fn bundle_parts() -> Vec<(&'static str, Shape, Vec3, Quat)> {
    vec![
        // Gathered in the fingers and hanging in folds below the fist.
        (
            "hand_r",
            sheet(0.13, 0.3, 0.24),
            Vec3::new(-0.01, -0.17, 0.0),
            Quat::from_rotation_y(0.2),
        ),
        (
            "hand_r",
            sheet(0.1, 0.2, 0.18),
            Vec3::new(0.03, -0.26, 0.06),
            Quat::from_rotation_x(0.35),
        ),
    ]
}

fn sheet(w: f32, h: f32, t: f32) -> Shape {
    Shape::RoundedCuboid {
        size: [w, h, t],
        radius: (t.min(w).min(h) * 0.45).min(0.03),
        segments: 0,
    }
}

/// The spread cloak's pieces (shape, centre in its frame: +X the body's right, +Z toward its
/// head, from under the middle of its back): the cloth, a fold along each side, the hood
/// bunched at the top.
fn spread_parts() -> Vec<(Shape, Vec3)> {
    vec![
        (sheet(1.0, 0.05, 1.24), Vec3::new(0.0, 0.03, -0.12)),
        (sheet(0.16, 0.07, 1.1), Vec3::new(0.44, 0.04, -0.16)),
        (sheet(0.14, 0.065, 1.0), Vec3::new(-0.45, 0.038, -0.2)),
        (sheet(0.5, 0.1, 0.18), Vec3::new(0.0, 0.05, 0.5)),
    ]
}

/// A piece of a cloak spread under `body`, `at` in the cloak's frame.
#[derive(Component, Debug, Clone, Copy)]
pub struct CloakSpread {
    pub body: Entity,
    pub at: Vec3,
}

/// Keep each spread cloak flat on the ground under its body: centred under the middle of its
/// back, along it from the hips to the neck.
pub(crate) fn lay_cloaks(
    bodies: Query<(&Animator, &GlobalTransform)>,
    mut pieces: Query<(&CloakSpread, &mut Transform, &mut GlobalTransform), Without<Animator>>,
) {
    for (piece, mut t, mut gt) in &mut pieces {
        let Ok((animator, body)) = bodies.get(piece.body) else {
            continue;
        };
        let s = &animator.skeleton;
        let (Some(hips), Some(neck)) = (s.index_of("hips"), s.index_of("neck")) else {
            continue;
        };
        let (h, _) = animator.bone_world(body, hips);
        let (n, _) = animator.bone_world(body, neck);
        let along = (n - h).with_y(0.0);
        if along.length_squared() < 1e-4 {
            continue;
        }
        let yaw = (along.x as f32).atan2(along.z as f32);
        let r = Quat::from_rotation_y(yaw);
        let mid = (h + n) * 0.5;
        let ground = DVec3::new(mid.x, body.translation().y, mid.z);
        *t = Transform::from_translation(ground + (r * piece.at).as_dvec3()).with_rotation(r);
        *gt = GlobalTransform::from(*t);
    }
}

/// Draw each cloak where it is: on the body wearing it, or bundled in the hand.
pub(crate) fn dress_cloaks(
    mut commands: Commands,
    people: Query<(Entity, &Animator, &AnimationParams, Option<&CloakDrawn>)>,
) {
    for (person, animator, params, drawn) in &people {
        let hidden = params.get("hide_props") != 0.0;
        let want = if hidden {
            None
        } else if params.get(HOLDING_CLOAK) > 0.5 {
            Some(true)
        } else if params.get(CLOAKED) > 0.5 {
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
            commands.entity(person).remove::<CloakDrawn>();
            continue;
        };
        let wool = || StandardMaterial::hex(WOOL).with_roughness(0.97);
        let mut parts = Vec::new();
        if !held {
            for (shape, at) in spread_parts() {
                // Out of sight until it is laid under the body.
                let t = Transform::from_translation(DVec3::new(0.0, -1000.0, 0.0));
                parts.push(
                    commands
                        .spawn((
                            t,
                            GlobalTransform::from(t),
                            MeshRenderer::new(shape, wool()),
                            CloakSpread { body: person, at },
                        ))
                        .id(),
                );
            }
        }
        let s = &animator.skeleton;
        let bundle = if held { bundle_parts() } else { Vec::new() };
        for (bone, shape, at, turn) in bundle {
            let Some(b) = s.index_of(bone) else {
                continue;
            };
            // Placed in the character's frame as at rest; the socket is in the bone's.
            let rest = s.rest_model[b].r.inverse();
            let t = Transform::default();
            parts.push(
                commands
                    .spawn((
                        t,
                        GlobalTransform::from(t),
                        MeshRenderer::new(shape, wool()),
                        BoneAttachment {
                            offset: rest * at,
                            rotation: rest * turn,
                            ..BoneAttachment::new(person, bone)
                        },
                    ))
                    .id(),
            );
        }
        commands.entity(person).insert(CloakDrawn { held, parts });
    }
}
