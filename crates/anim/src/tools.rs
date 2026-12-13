//! Tools in a person's hands while they work a spot ([`crate::build::humanoid::HAMMER`],
//! [`crate::build::humanoid::HOE`]): a smith's hand hammer in the right fist while `hammer`
//! is up, a long-handled hoe while `hoe` is, its blade on the ground ahead of the fists
//! (wherever the hoeing takes them); a ladle to `cook`, a kitchen knife to `chop`, a tankard
//! and a cloth to `serve`, a staff to `watch` with, a pipe at the lips to `pipe` for a dance,
//! a cup in the hand of anyone drinking at the inn
//! ([`crate::build::humanoid::COOK`] and the rest). Taken up when the parameter rises,
//! gone when it drops.

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::animation::AnimationParams;

use crate::animator::Animator;
use crate::attach::{BoneAttachment, animator_world};
use crate::body::{Body, BodyKind};
use crate::build::humanoid::{
    CHOP, COOK, HAMMER, HOE, HOLDING_CUP, MOUTH, PIPE, PIPE_DIR, PIPE_LENGTH, SERVE, WATCH,
};
use crate::build::weapons::{BLADE_AXIS, BLADE_EDGE, GRIP, HANDLE_AXIS};
use crate::grip::{GripPresets, HeldItems};
use crate::xform::Xf;

/// A tool for working a spot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Hammer,
    Hoe,
    Ladle,
    Knife,
    /// A tankard in the left hand, a cloth in the right.
    Tankard,
    Staff,
    /// A wooden pipe at the lips, played for a dance.
    Pipe,
    /// A pewter cup in the right hand, drinking at the inn.
    Cup,
}

/// The tool a person holds for the spot it works, and its parts.
#[derive(Component, Debug, Clone, Default)]
pub struct WorkTool {
    pub tool: Option<Tool>,
    parts: Vec<Entity>,
    /// Whether taking it up gave the person its [`HeldItems`] (put away with the tool).
    gripped: bool,
}

/// A hoe's part, placed each frame from `person`'s right fist to the ground ahead; or a
/// watchman's staff, stood upright from the ground under the fist.
#[derive(Component, Debug, Clone, Copy)]
pub struct HoePart {
    pub(crate) person: Entity,
    blade: bool,
    staff: bool,
}

/// The hand hammer in the right hand's frame: the handle leaves the fist across it, tipped a
/// little down (as [`crate::demo`]'s sledgehammer), the head square to it in the swing.
const HAMMER_DIR: Vec3 = Vec3::new(0.0, -0.34, -0.94);
const HAMMER_HANDLE: f32 = 0.34;
/// From the right fist to the blade's edge, and on past the fist to the handle's top, m.
const HOE_REACH: f32 = 1.6;
const HOE_TOP: f32 = 0.12;

fn wood() -> StandardMaterial {
    StandardMaterial::hex(0x8a6a45).with_roughness(0.75)
}

fn iron() -> StandardMaterial {
    StandardMaterial::hex(0x3c3d40)
        .with_metallic(1.0)
        .with_roughness(0.5)
}

/// A ladle's handle leaves the little-finger side of the fist, tipped toward the fingers, so
/// the bowl hangs below a hand held over the pot.
const LADLE_DIR: Vec3 = Vec3::new(0.0, -0.55, 0.835);
/// A staff's length above the fist, and all of it, m.
const STAFF_UP: f32 = 0.42;
const STAFF_LENGTH: f32 = 1.55;

/// The parts of a small held tool: (bone, shape, material, offset and rotation in the fist).
fn held_parts(tool: Tool) -> Vec<(&'static str, Shape, StandardMaterial, Vec3, Quat)> {
    let cyl = |radius: f32, height: f32| Shape::Cylinder {
        radius,
        height,
        segments: 12,
    };
    let along = |dir: Vec3| Quat::from_rotation_arc(Vec3::Y, dir.normalize());
    match tool {
        Tool::Ladle => {
            let d = LADLE_DIR.normalize();
            vec![
                (
                    "hand_r",
                    cyl(0.011, 0.42),
                    wood(),
                    GRIP + d * 0.15,
                    along(d),
                ),
                (
                    "hand_r",
                    Shape::Sphere {
                        radius: 0.045,
                        segments: 12,
                    },
                    iron(),
                    GRIP + d * 0.37,
                    Quat::IDENTITY,
                ),
            ]
        }
        Tool::Knife => {
            let d = BLADE_AXIS.normalize();
            let edge = BLADE_EDGE.normalize();
            let blade = Quat::from_mat3(&Mat3::from_cols(edge.cross(d), d, edge)).normalize();
            vec![
                ("hand_r", cyl(0.014, 0.11), wood(), GRIP + d * 0.0, along(d)),
                (
                    "hand_r",
                    Shape::Cuboid {
                        size: [0.003, 0.17, 0.035],
                    },
                    StandardMaterial::hex(0xbfc3c8)
                        .with_metallic(1.0)
                        .with_roughness(0.3),
                    GRIP + d * 0.14 + edge * 0.008,
                    blade,
                ),
            ]
        }
        Tool::Tankard => {
            // The tankard upright by its handle in the left fist (its body toward the palm),
            // a folded cloth in the right.
            let up = HANDLE_AXIS.normalize();
            let pewter = StandardMaterial::hex(0x9a9a94)
                .with_metallic(0.9)
                .with_roughness(0.35);
            vec![
                (
                    "hand_l",
                    cyl(0.045, 0.14),
                    pewter,
                    GRIP + Vec3::X * 0.065 + up * 0.01,
                    along(-up),
                ),
                (
                    "hand_r",
                    Shape::RoundedCuboid {
                        size: [0.06, 0.11, 0.07],
                        radius: 0.012,
                        segments: 0,
                    },
                    StandardMaterial::hex(0xd8d0bd).with_roughness(0.95),
                    GRIP,
                    Quat::IDENTITY,
                ),
            ]
        }
        Tool::Pipe => {
            // At the lips in the head's frame (the hands are posed onto it), a darker bell
            // at its end.
            let d = PIPE_DIR.normalize();
            vec![
                (
                    "head",
                    cyl(0.0105, PIPE_LENGTH),
                    StandardMaterial::hex(0x6e4f32).with_roughness(0.6),
                    MOUTH + d * (PIPE_LENGTH * 0.5 + 0.005),
                    along(d),
                ),
                (
                    "head",
                    cyl(0.017, 0.035),
                    StandardMaterial::hex(0x4a3320).with_roughness(0.6),
                    MOUTH + d * (PIPE_LENGTH - 0.012),
                    along(d),
                ),
            ]
        }
        Tool::Cup => {
            // Upright by its handle in the right fist, its body toward the palm.
            let up = HANDLE_AXIS.normalize();
            vec![(
                "hand_r",
                cyl(0.042, 0.13),
                StandardMaterial::hex(0x9a9a94)
                    .with_metallic(0.9)
                    .with_roughness(0.35),
                GRIP - Vec3::X * 0.062 + up * 0.01,
                along(-up),
            )]
        }
        // The staff stands on the ground (a [`HoePart`]), not in the fist's frame.
        _ => Vec::new(),
    }
}

/// Take tools up and put them away as the work parameters change.
#[allow(clippy::type_complexity)]
pub(crate) fn take_up_tools(
    mut commands: Commands,
    presets: Option<Res<GripPresets>>,
    people: Query<(
        Entity,
        &Body,
        &AnimationParams,
        &GlobalTransform,
        Option<&WorkTool>,
        Option<&HeldItems>,
    )>,
) {
    for (person, body, params, gt, current, held) in &people {
        if body.kind != BodyKind::Human {
            continue;
        }
        let want = if params.get(HAMMER) > 0.5 {
            Some(Tool::Hammer)
        } else if params.get(HOE) > 0.5 {
            Some(Tool::Hoe)
        } else if params.get(COOK) > 0.5 {
            Some(Tool::Ladle)
        } else if params.get(CHOP) > 0.5 {
            Some(Tool::Knife)
        } else if params.get(SERVE) > 0.5 {
            Some(Tool::Tankard)
        } else if params.get(WATCH) > 0.5 {
            Some(Tool::Staff)
        } else if params.get(PIPE) > 0.5 {
            Some(Tool::Pipe)
        } else if params.get(HOLDING_CUP) > 0.5 {
            Some(Tool::Cup)
        } else {
            None
        };
        if current.and_then(|c| c.tool) == want {
            continue;
        }
        let mut gripped = false;
        if let Some(c) = current {
            for &p in &c.parts {
                commands.entity(p).despawn();
            }
            if c.gripped {
                commands.entity(person).remove::<HeldItems>();
            }
        }
        let at = Transform::from_translation(gt.translation());
        let mut parts = Vec::new();
        match want {
            Some(Tool::Hammer) => {
                let dir = HAMMER_DIR.normalize();
                let head = Vec3::X.cross(dir).normalize();
                for (shape, material, offset, rotation) in [
                    (
                        Shape::Cylinder {
                            radius: 0.014,
                            height: HAMMER_HANDLE,
                            segments: 10,
                        },
                        wood(),
                        GRIP + dir * (HAMMER_HANDLE * 0.5 - 0.06),
                        Quat::from_rotation_arc(Vec3::Y, dir),
                    ),
                    (
                        Shape::Cuboid {
                            size: [0.042, 0.13, 0.042],
                        },
                        iron(),
                        GRIP + dir * (HAMMER_HANDLE - 0.08),
                        Quat::from_rotation_arc(Vec3::Y, head),
                    ),
                ] {
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(shape, material),
                                BoneAttachment::new(person, "hand_r")
                                    .with_offset(offset, rotation)
                                    .in_fist(),
                            ))
                            .id(),
                    );
                }
                if held.is_none() {
                    let preset = match presets.as_deref() {
                        Some(p) => p.get("hammer"),
                        None => GripPresets::builtin().get("hammer"),
                    };
                    commands
                        .entity(person)
                        .insert(HeldItems::default().hold_preset(
                            1,
                            preset.handle(dir, 0.0),
                            "hammer",
                            &preset,
                        ));
                    gripped = true;
                }
            }
            Some(Tool::Hoe) => {
                for (shape, material, blade) in [
                    (
                        Shape::Cylinder {
                            radius: 0.016,
                            height: HOE_REACH + HOE_TOP,
                            segments: 10,
                        },
                        wood(),
                        false,
                    ),
                    (
                        Shape::Cuboid {
                            size: [0.17, 0.13, 0.008],
                        },
                        iron(),
                        true,
                    ),
                ] {
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(shape, material),
                                HoePart {
                                    person,
                                    blade,
                                    staff: false,
                                },
                            ))
                            .id(),
                    );
                }
            }
            Some(tool @ (Tool::Ladle | Tool::Knife | Tool::Tankard | Tool::Staff)) => {
                if tool == Tool::Staff {
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(
                                    Shape::Cylinder {
                                        radius: 0.017,
                                        height: STAFF_LENGTH,
                                        segments: 12,
                                    },
                                    wood(),
                                ),
                                HoePart {
                                    person,
                                    blade: false,
                                    staff: true,
                                },
                            ))
                            .id(),
                    );
                }
                for (bone, shape, material, offset, rotation) in held_parts(tool) {
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(shape, material),
                                BoneAttachment::new(person, bone)
                                    .with_offset(offset, rotation)
                                    .in_fist(),
                            ))
                            .id(),
                    );
                }
                if held.is_none() {
                    let (side, name, axis) = match tool {
                        Tool::Ladle => (1, "ladle", LADLE_DIR),
                        Tool::Knife => (1, "knife", BLADE_AXIS),
                        Tool::Tankard => (0, "tankard", HANDLE_AXIS),
                        _ => (1, "staff", HANDLE_AXIS),
                    };
                    let preset = match presets.as_deref() {
                        Some(p) => p.get(name),
                        None => GripPresets::builtin().get(name),
                    };
                    commands
                        .entity(person)
                        .insert(HeldItems::default().hold_preset(
                            side,
                            preset.handle(axis.normalize(), 0.0),
                            name,
                            &preset,
                        ));
                    gripped = true;
                }
            }
            Some(tool @ (Tool::Pipe | Tool::Cup)) => {
                for (bone, shape, material, offset, rotation) in held_parts(tool) {
                    let attach = BoneAttachment::new(person, bone).with_offset(offset, rotation);
                    let attach = if bone.starts_with("hand") {
                        attach.in_fist()
                    } else {
                        attach
                    };
                    parts.push(
                        commands
                            .spawn((
                                at,
                                GlobalTransform::from(at),
                                MeshRenderer::new(shape, material),
                                attach,
                            ))
                            .id(),
                    );
                }
            }
            None => {}
        }
        commands.entity(person).insert(WorkTool {
            tool: want,
            parts,
            gripped,
        });
    }
}

/// Where a hoe's part goes this frame: laid from its person's right fist down to the ground
/// ahead, the blade flat there. Placed by [`crate::attach::attachment_system`] with the
/// other held props, so no extra pass writes transforms.
pub(crate) fn hoe_pose(
    part: &HoePart,
    animator: &Animator,
    owner: &GlobalTransform,
) -> Option<(DVec3, Quat)> {
    let s = &animator.skeleton;
    let (hand, hips) = (s.index_of("hand_r")?, s.index_of("hips")?);
    let hand = *animator.model.get(hand)?;
    let fist = hand.t + hand.r * GRIP;
    let (fist, _) = animator_world(owner, Xf::from_tr(fist, Quat::IDENTITY));
    let (hips, _) = animator_world(owner, *animator.model.get(hips)?);
    let ground = owner.translation().y + 0.01;
    if part.staff {
        // Upright through the fist, its foot by the ground under it (the watchman's fist is
        // about 1.12 m up).
        let top = fist + DVec3::Y * STAFF_UP as f64;
        return Some((top - DVec3::Y * STAFF_LENGTH as f64 * 0.5, Quat::IDENTITY));
    }
    // Ahead, swung a little toward where the fists are.
    let ahead = (owner.rotation() * Vec3::NEG_Z).as_dvec3();
    let ahead = DVec3::new(ahead.x, 0.0, ahead.z).normalize_or_zero();
    let side = DVec3::new(fist.x - hips.x, 0.0, fist.z - hips.z);
    let side = side - ahead * side.dot(ahead);
    let out = (ahead + side * 0.6).normalize_or_zero();
    let h = (fist.y - ground).max(0.0);
    let reach = HOE_REACH as f64;
    let d = (reach * reach - h * h).max(0.04).sqrt();
    let edge = DVec3::new(fist.x, ground, fist.z) + out * d;
    let axis = (edge - fist).normalize_or_zero();
    Some(if part.blade {
        let side = out.cross(DVec3::Y).normalize_or_zero();
        let back = -out;
        let up = side.cross(back);
        let m = DMat3::from_cols(side, back, up);
        (
            edge + back * 0.065 + DVec3::Y * 0.006,
            Quat::from_mat3(&m.as_mat3()).normalize(),
        )
    } else {
        let top = fist - axis * HOE_TOP as f64;
        (
            (top + edge) * 0.5,
            Quat::from_rotation_arc(Vec3::Y, axis.as_vec3()),
        )
    })
}
