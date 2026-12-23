//! A stretcher carried by two ([`crate::build::humanoid`]'s stretcher clips): the bearers'
//! `lift_stretcher` and `set_down_stretcher` triggers, their `carrying_stretcher` param eased
//! into each end's holding layer, and the stretcher itself, moved with the bearers' fists and
//! carrying the body on it.
//!
//! * [`spawn_stretcher`] lays a stretcher on the ground (its frame: the middle of the bed at
//!   the poles' height, the front toward −Z) with a bearer for each end and, if any, the body
//!   lying on it (fire `on_stretcher` on the body). Stand the front bearer ahead of it and the
//!   back one [`BEARER_SPAN`](crate::build::humanoid::BEARER_SPAN) behind the front one
//!   (× height / 1.8), both facing the front, and set each one's `stretcher_end` (0 front,
//!   1 back).
//! * Fire `lift_stretcher` on both together and set their `carrying_stretcher` to 1; move
//!   them together (walking pace) while they carry it. `set_down_stretcher` on both with
//!   `carrying_stretcher` 0 puts it down where they stand.
//! * While both bearers' fists hold the poles (the clips' `stretcher_grip` curve)
//!   the attachment system puts the stretcher between their fists and the body's root on its
//!   bed; otherwise the stretcher stays where it was put down.
//! * To lay a body on it first, set the stretcher beside the body
//!   ([`LOAD_MOVE`](crate::build::humanoid::LOAD_MOVE)), the bearers at
//!   [`LOADER_AT`](crate::build::humanoid::LOADER_AT), and fire `load_stretcher` on both with
//!   `laid_on_stretcher` on the body (see [`crate::build::humanoid`]'s loading clips), then
//!   set the stretcher's `body`.

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animator::{AnimationLibrary, Animator};
use crate::attach::{BoneAttachment, animator_world};
use crate::build::humanoid::{
    CARRYING_STRETCHER, LIFT_STRETCHER, LIFT_STRETCHER_CLIPS, LOAD_STRETCHER, LOAD_STRETCHER_CLIPS,
    POLE_DOWN, SET_DOWN_STRETCHER, SET_DOWN_STRETCHER_CLIPS, STRETCHER_END, STRETCHER_GAP,
    STRETCHER_GRIP, STRETCHER_HELD, STRETCHER_LENGTH,
};
use crate::build::weapons::GRIP;
use crate::crafts::eased;
use crate::tools::HoePart;
use crate::xform::Xf;

/// A stretcher, its bearers and the body on it. Its transform is where it lies (or, while
/// carried, where the fists hold it).
#[derive(Component, Clone, Copy, Debug)]
pub struct Stretcher {
    pub front: Entity,
    pub back: Entity,
    pub body: Option<Entity>,
}

/// A piece of a stretcher, placed in its frame.
#[derive(Component, Clone, Copy, Debug)]
pub struct StretcherPart {
    pub stretcher: Entity,
    pub offset: Vec3,
    pub turn: Quat,
}

/// Lay a stretcher on the ground at `at` (its translation on the ground, its front toward
/// the rotation's −Z) for `front` and `back` to carry, `body` lying on it.
pub fn spawn_stretcher(
    world: &mut World,
    at: Transform,
    front: Entity,
    back: Entity,
    body: Option<Entity>,
) -> Entity {
    let placed = Transform {
        translation: at.translation + DVec3::Y * POLE_DOWN as f64,
        ..at
    };
    let stretcher = world
        .spawn((
            placed,
            GlobalTransform::from(placed),
            Stretcher { front, back, body },
        ))
        .id();
    let wood = StandardMaterial::hex(0x7a5c3a).with_roughness(0.85);
    let canvas = StandardMaterial::hex(0xb9ad8f).with_roughness(0.95);
    let half = STRETCHER_GAP * 0.5;
    let along = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    let mut parts = vec![(
        Shape::Cuboid {
            size: [STRETCHER_GAP - 0.02, 0.012, 1.86],
        },
        canvas,
        Vec3::new(0.0, -0.006, 0.0),
        Quat::IDENTITY,
    )];
    for x in [-half, half] {
        parts.push((
            Shape::Cylinder {
                radius: 0.022,
                height: STRETCHER_LENGTH,
                segments: 10,
            },
            wood,
            Vec3::new(x, 0.0, 0.0),
            along,
        ));
        for z in [-0.78, 0.78] {
            parts.push((
                Shape::Cuboid {
                    size: [0.03, POLE_DOWN - 0.01, 0.03],
                },
                wood,
                Vec3::new(x, -(POLE_DOWN - 0.01) * 0.5, z),
                Quat::IDENTITY,
            ));
        }
    }
    for z in [-0.95, 0.95] {
        parts.push((
            Shape::Cuboid {
                size: [STRETCHER_GAP + 0.03, 0.026, 0.03],
            },
            wood,
            Vec3::new(0.0, -0.02, z),
            Quat::IDENTITY,
        ));
    }
    for (shape, material, offset, turn) in parts {
        let t = Transform {
            translation: placed.translation + (placed.rotation * offset).as_dvec3(),
            rotation: placed.rotation * turn,
            ..Transform::default()
        };
        world.spawn((
            t,
            GlobalTransform::from(t),
            MeshRenderer::new(shape, material),
            StretcherPart {
                stretcher,
                offset,
                turn,
            },
        ));
    }
    if let Some(body) = body
        && let Some(mut t) = world.get_mut::<Transform>(body)
    {
        t.translation = placed.translation;
        t.rotation = placed.rotation;
    }
    stretcher
}

/// Play each bearer's lift and set-down, for its end.
pub(crate) fn play_stretcher(
    mut triggers: MessageReader<AnimationTrigger>,
    library: Res<AnimationLibrary>,
    mut q: Query<(&mut Animator, &AnimationParams)>,
) {
    for t in triggers.read() {
        let clips = match t.name.as_str() {
            LIFT_STRETCHER => (LIFT_STRETCHER_CLIPS, (0.2, 0.25)),
            SET_DOWN_STRETCHER => (SET_DOWN_STRETCHER_CLIPS, (0.15, 0.3)),
            LOAD_STRETCHER => (LOAD_STRETCHER_CLIPS, (0.2, 0.3)),
            _ => continue,
        };
        let Ok((mut animator, params)) = q.get_mut(t.entity) else {
            continue;
        };
        if animator.skeleton.index_of("upper_arm_r").is_none() {
            continue;
        }
        let end = (params.get(STRETCHER_END).round() as usize).min(1);
        if let Some(clip) = library.clip(clips.0[end]) {
            animator.play_over(clip, clips.1.0, clips.1.1);
        }
    }
}

/// Ease each end's holding layer toward the game's `carrying_stretcher`.
pub(crate) fn ease_stretcher(
    time: Res<Time>,
    mut q: Query<(&mut AnimationParams, Option<&LocalTimeScale>), With<Animator>>,
) {
    for (mut params, local) in &mut q {
        let carrying = params.get(CARRYING_STRETCHER).clamp(0.0, 1.0);
        let end = (params.get(STRETCHER_END).round() as usize).min(1);
        for (k, held) in STRETCHER_HELD.iter().enumerate() {
            let want = if k == end { carrying } else { 0.0 };
            let now = params.get(held);
            if want != now {
                let dt = time.delta_for(local);
                params.set(held, eased(now, want, dt));
            }
        }
    }
}

/// A bearer's fists (left, right) in the world, and how much they hold the poles.
pub(crate) fn fists(animator: &Animator, owner: &GlobalTransform) -> Option<([DVec3; 2], f32)> {
    let fist = |bone: &str| -> Option<DVec3> {
        let hand = *animator.model.get(animator.skeleton.index_of(bone)?)?;
        Some(animator_world(owner, Xf::from_tr(hand.t + hand.r * GRIP, hand.r)).0)
    };
    Some((
        [fist("hand_l")?, fist("hand_r")?],
        animator.curve(STRETCHER_GRIP),
    ))
}

/// The stretchers, for [`follow_stretchers`].
pub(crate) type Stretchers<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Stretcher,
        &'static mut Transform,
        &'static mut GlobalTransform,
    ),
    (Without<Animator>, Without<BoneAttachment>, Without<HoePart>),
>;

/// Their parts, for [`follow_stretchers`].
pub(crate) type StretcherParts<'w, 's> = Query<
    'w,
    's,
    (
        &'static StretcherPart,
        &'static mut Transform,
        &'static mut GlobalTransform,
    ),
    (
        Without<Animator>,
        Without<BoneAttachment>,
        Without<HoePart>,
        Without<Stretcher>,
    ),
>;

/// Move each stretcher held by both bearers (`fists_of`) between their fists, and its parts
/// with it. Returns where each moved one is now and the body to lay on its bed (run in
/// [`crate::attach::attachment_system`], which writes the world transforms of the props).
pub(crate) fn follow_stretchers(
    stretchers: &mut Stretchers,
    parts: &mut StretcherParts,
    fists_of: impl Fn(Entity) -> Option<([DVec3; 2], f32)>,
) -> Vec<(Transform, Entity)> {
    let mut moved: Vec<(Entity, Transform, Option<Entity>)> = Vec::new();
    for (entity, stretcher, mut t, mut gt) in stretchers.iter_mut() {
        let (Some((front, f_grip)), Some((back, b_grip))) =
            (fists_of(stretcher.front), fists_of(stretcher.back))
        else {
            continue;
        };
        if f_grip < 0.5 || b_grip < 0.5 {
            continue;
        }
        let centre = (front[0] + front[1] + back[0] + back[1]) * 0.25;
        let ahead = ((front[0] + front[1]) - (back[0] + back[1])).as_vec3();
        let across = ((front[1] + back[1]) - (front[0] + back[0])).as_vec3();
        let z = (-ahead).normalize_or(Vec3::Z);
        let x = (across - z * across.dot(z)).normalize_or(Vec3::X);
        let y = z.cross(x);
        t.translation = centre;
        t.rotation = Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize();
        *gt = GlobalTransform::from(*t);
        moved.push((entity, *t, stretcher.body));
    }
    if moved.is_empty() {
        return Vec::new();
    }
    for (part, mut t, mut gt) in parts.iter_mut() {
        let Some((_, at, _)) = moved.iter().find(|(e, ..)| *e == part.stretcher) else {
            continue;
        };
        t.translation = at.translation + (at.rotation * part.offset).as_dvec3();
        t.rotation = at.rotation * part.turn;
        *gt = GlobalTransform::from(*t);
    }
    moved
        .into_iter()
        .filter_map(|(_, at, body)| Some((at, body?)))
        .collect()
}
