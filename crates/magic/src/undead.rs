//! Necromancy's raise dead (round-6-plan.md): the dead rise and serve.
//!
//! A Summon woven with `raise` picks what rises by where it is aimed:
//! * at a fallen body, the body itself stands as a **thrall** for the raiser (Skyrim's
//!   Reanimate: one at a time, two from Master; when it falls again or its time ends it
//!   collapses into ash);
//! * at the ground, a **skeleton warrior** climbs out with a bone blade, or with an element a
//!   **skeletal mage** that shoots bolts of it; a caster keeps a handful, more with skill
//!   (Diablo II's Raise Skeleton keeps 1 to 8);
//! * with stone, the golem rises in bone (summon.rs).
//!
//! Skeletons walk and fight through summon.rs's walker (planted feet, two-bone legs); this
//! module holds their build, their pose and their blade, and the thralls.

use std::f32::consts::PI;

use engine_core::math::{DVec3, Quat, Vec3};
use engine_core::prelude::*;
use engine_render::{MaterialRef, MeshRef, MeshRenderer, PointLight, Shape, StandardMaterial};
use engine_world::animation::{Ragdoll, SkeletonPose};
use engine_world::physics::{BodyKind, Collider, ColliderShape, RigidBody};
use engine_world::{Faction, Factions};

use crate::caster::{Aim, CastRequest, MagicCaster, SpellChoice, Vitality};
use crate::design::{CastType, SpellDesign};
use crate::looks::{LookCmd, Role};
use crate::runtime::{Allegiance, CastInfo, MagicQueue};
use crate::schools::Mastery;
use crate::schools::Status;
use crate::status::Afflictions;
use crate::summon::{Act, Gait, Minion, MinionKind, NewMinion, Rubble, Stance, two_bone};

// ------------------------------------------------------------------------------- numbers

/// A skeleton at size 1, about 1.85 m: upright, narrow, quick.
pub const SKELETON_GAIT: Gait = Gait {
    hip_y: 0.92,
    hip_x: 0.11,
    thigh: 0.45,
    shin: 0.44,
    ankle_y: 0.07,
    // Quick, short steps (a skittering run): a foot is down only while the other swings,
    // 0.65 m of travel, so a stride of half that each side of the hip stays in a 0.89 m leg.
    step_secs: 0.25,
    step_h: 0.16,
    step_far: 0.3,
    settle: 0.1,
    lead: 0.36,
    walk: 2.6,
    turn: 5.0,
    rise_secs: 1.2,
    rise_depth: 1.95,
};
const UPPER: f32 = 0.3;
const FORE: f32 = 0.28;
const LEAN: f32 = 0.06;

/// A slash: the whole swing, the moment it lands, and the rest after it, s.
pub const SLASH_SECS: f32 = 0.75;
pub const SLASH_HIT: f32 = 0.38;
pub const SLASH_REST: f32 = 0.35;
/// A skeletal mage keeps this far off its foe, m, and shoots this often, s.
pub const MAGE_KEEP_M: f32 = 9.0;
pub const MAGE_EVERY: f32 = 2.0;
/// How far a fallen body may lie from where a raise is aimed, m.
pub const CORPSE_M: f32 = 3.0;
/// A thrall stands at this share of its health, and casts this often, s.
pub const THRALL_HEALTH: f32 = 0.6;
pub const THRALL_EVERY: f32 = 2.2;
/// The violet of the dead's eyes.
pub const GRAVE_LIGHT: [f32; 3] = crate::combine::RAISE_COLOR;
/// Grave dust and ash, grey-brown.
pub const GRAVE_DUST: [f32; 3] = [0.45, 0.42, 0.38];

/// How near a skeleton walks to what it fights, m (arm, blade and the foe's girth).
pub fn reach(k: f32) -> f32 {
    0.95 * k + 0.35
}

/// Where a skeletal mage's casting hand is, under its root (size `k`).
pub fn mage_hand(k: f32) -> Vec3 {
    Vec3::new(0.18, 1.38, -0.5) * k
}

// ------------------------------------------------------------------------------- the body

/// The skeleton's pieces, in order.
pub const PELVIS: usize = 0;
pub const SPINE: [usize; 5] = [1, 2, 3, 4, 5];
pub const RIBS: [usize; 4] = [6, 7, 8, 9];
pub const STERNUM: usize = 10;
pub const COLLAR: usize = 11;
pub const SKULL: usize = 12;
pub const JAW: usize = 13;
pub const EYES: [usize; 2] = [14, 15];
/// Thigh, shin, foot; left then right.
pub const LEG: [usize; 2] = [16, 19];
/// Upper arm, forearm, hand; left then right.
pub const ARM: [usize; 2] = [22, 25];
/// A warrior's blade, or a mage's glow in its hand.
pub const HELD: usize = 28;
pub const SKELETON_PARTS: usize = 29;

/// Rib hoops from the top: height over the pelvis and radius, m at size 1.
const RIB_HOOPS: [(f32, f32); 4] = [(0.5, 0.12), (0.43, 0.15), (0.36, 0.16), (0.29, 0.145)];

/// Bone: ivory, a little waxy.
pub fn bone_material() -> StandardMaterial {
    StandardMaterial::default()
        .with_tint(0.86, 0.8, 0.66)
        .with_roughness(0.55)
}

fn piece(shape: Shape, material: StandardMaterial) -> MeshRenderer {
    MeshRenderer::new(MeshRef::Shape(shape), MaterialRef::Inline(material))
}

fn glow(radius: f32, color: [f32; 3], nits: f32) -> MeshRenderer {
    MeshRenderer::new(
        MeshRef::Shape(Shape::Sphere {
            radius,
            segments: 12,
        }),
        MaterialRef::Inline(
            StandardMaterial::default()
                .with_tint(color[0], color[1], color[2])
                .with_emissive(color, nits),
        ),
    )
    .without_shadows()
}

/// A skeleton's pieces at size `k`: (index, size for its rubble box, mesh). Glowing pieces
/// have no size (they go out rather than fall).
pub fn skeleton_parts(k: f32, color: [f32; 3], mage: bool) -> Vec<(usize, Vec3, MeshRenderer)> {
    let bone = bone_material();
    let capsule = |r: f32, h: f32| Shape::Capsule {
        radius: r * k,
        height: h * k,
        segments: 10,
    };
    let cuboid = |x: f32, y: f32, z: f32| Shape::Cuboid {
        size: [x * k, y * k, z * k],
    };
    let mut out = vec![(
        PELVIS,
        Vec3::new(0.3, 0.12, 0.16) * k,
        piece(
            Shape::RoundedCuboid {
                size: [0.3 * k, 0.12 * k, 0.16 * k],
                radius: 0.04 * k,
                segments: 3,
            },
            bone,
        ),
    )];
    for i in SPINE {
        out.push((
            i,
            Vec3::splat(0.06) * k,
            piece(
                Shape::Cylinder {
                    radius: 0.04 * k,
                    height: 0.07 * k,
                    segments: 8,
                },
                bone,
            ),
        ));
    }
    for (j, i) in RIBS.iter().enumerate() {
        let r = RIB_HOOPS[j].1;
        out.push((
            *i,
            Vec3::new(2.0 * r, 0.04, 1.6 * r) * k,
            piece(
                Shape::Torus {
                    radius: r * k,
                    tube: 0.022 * k,
                    segments: 20,
                },
                bone,
            ),
        ));
    }
    out.push((
        STERNUM,
        Vec3::new(0.04, 0.22, 0.03) * k,
        piece(cuboid(0.04, 0.22, 0.025), bone),
    ));
    out.push((
        COLLAR,
        Vec3::new(0.05, 0.42, 0.05) * k,
        piece(capsule(0.028, 0.42), bone),
    ));
    out.push((
        SKULL,
        Vec3::splat(0.2) * k,
        piece(
            Shape::Sphere {
                radius: 0.105 * k,
                segments: 16,
            },
            bone,
        ),
    ));
    out.push((
        JAW,
        Vec3::new(0.1, 0.04, 0.09) * k,
        piece(cuboid(0.1, 0.04, 0.09), bone),
    ));
    for i in EYES {
        out.push((i, Vec3::ZERO, glow(0.026 * k, color, 90.0)));
    }
    for leg in LEG {
        out.push((
            leg,
            Vec3::new(0.07, SKELETON_GAIT.thigh, 0.07) * k,
            piece(capsule(0.045, SKELETON_GAIT.thigh), bone),
        ));
        out.push((
            leg + 1,
            Vec3::new(0.06, SKELETON_GAIT.shin, 0.06) * k,
            piece(capsule(0.038, SKELETON_GAIT.shin), bone),
        ));
        out.push((
            leg + 2,
            Vec3::new(0.07, 0.04, 0.2) * k,
            piece(cuboid(0.07, 0.04, 0.2), bone),
        ));
    }
    for arm in ARM {
        out.push((
            arm,
            Vec3::new(0.05, UPPER, 0.05) * k,
            piece(capsule(0.036, UPPER), bone),
        ));
        out.push((
            arm + 1,
            Vec3::new(0.045, FORE, 0.045) * k,
            piece(capsule(0.03, FORE), bone),
        ));
        out.push((
            arm + 2,
            Vec3::new(0.06, 0.1, 0.03) * k,
            piece(cuboid(0.06, 0.1, 0.025), bone),
        ));
    }
    if mage {
        out.push((HELD, Vec3::ZERO, glow(0.07 * k, color, 45.0)));
    } else {
        // A notched blade of bone, darker at the grip.
        out.push((
            HELD,
            Vec3::new(0.05, 0.75, 0.015) * k,
            piece(
                cuboid(0.055, 0.75, 0.014),
                bone_material()
                    .with_tint(0.74, 0.68, 0.55)
                    .with_roughness(0.4),
            ),
        ));
    }
    out
}

/// A skeleton's body for physics once it stands: a thin capsule from knee to neck.
pub fn skeleton_collider(k: f32) -> (Collider, RigidBody) {
    (
        Collider {
            shape: ColliderShape::Compound(vec![(
                Vec3::new(0.0, 1.0 * k, 0.0),
                Quat::IDENTITY,
                ColliderShape::Capsule {
                    radius: 0.24 * k,
                    half_height: 0.55 * k,
                },
            )]),
            density: 600.0,
            ..Default::default()
        },
        RigidBody {
            kind: BodyKind::Kinematic,
            ..Default::default()
        },
    )
}

// ------------------------------------------------------------------------------- the pose

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn ramp(a: f32, b: f32, t: f32) -> f32 {
    smooth((t - a) / (b - a).max(1e-4))
}

/// The skeleton's stance for an act (size 1, root axes), with its feet (root-local) driving
/// the arm swing, bob and sway. A warrior carries its blade low and forward; a mage holds its
/// glowing hand out.
pub fn skeleton_stance(
    act: Act,
    feet: [Vec3; 2],
    stepping: Option<(usize, f32)>,
    dip: f32,
    mage: bool,
) -> Stance {
    let reach = UPPER + FORE;
    let swing = |other: Vec3| (0.9 * other.z).clamp(-0.4, 0.4);
    let mut hang = [
        Vec3::new(-0.05, -reach * 0.92, swing(feet[1])),
        Vec3::new(0.05, -reach * 0.92, swing(feet[0])),
    ];
    if mage {
        hang[1] = Vec3::new(0.08, -0.22, -0.36);
    } else {
        hang[1] = Vec3::new(0.08, -0.42, -0.22 + 0.5 * swing(feet[0]));
    }
    let (lift, sway) = match stepping {
        Some((i, t)) => {
            let s = (PI * t).sin();
            (s, if i == 0 { 0.03 } else { -0.03 } * s)
        }
        None => (0.0, 0.0),
    };
    let mut st = Stance {
        twist: 0.0,
        lunge: 0.0,
        // Leaning into the run.
        pitch: if stepping.is_some() { 0.16 } else { LEAN },
        bob: 0.035 * lift - 0.02 - dip,
        sway,
        fists: hang,
        eyes: 1.0,
    };
    match act {
        Act::Rise { t } => {
            // Clawing up over the rim: both hands overhead first, the eyes lighting at the top.
            let rise = SKELETON_GAIT.rise_secs;
            let up = 1.0 - ramp(rise * 0.55, rise, t);
            for (i, f) in st.fists.iter_mut().enumerate() {
                let side = if i == 0 { -1.0 } else { 1.0 };
                let claw = 0.08 * (t * 14.0 + i as f32 * PI).sin();
                *f = f.lerp(Vec3::new(0.12 * side, 0.5 + claw, -0.3), up);
            }
            st.pitch = 0.35 * up;
            st.eyes = ramp(rise * 0.6, rise, t);
        }
        Act::Slash { t } => {
            let cock = ramp(0.0, 0.3, t) * (1.0 - ramp(0.3, 0.42, t));
            let cut = ramp(0.3, 0.42, t) * (1.0 - ramp(0.55, SLASH_SECS, t));
            st.twist = 0.45 * cock - 0.55 * cut;
            st.lunge = -0.14 * cut;
            st.pitch += 0.18 * cut;
            let cocked = Vec3::new(0.2, 0.42, 0.06);
            let cleft = Vec3::new(-0.36, -0.4, -0.42);
            st.fists[1] = st.fists[1].lerp(cocked, cock).lerp(cleft, cut);
            let guard = Vec3::new(-0.04, -0.3, -0.28);
            st.fists[0] = st.fists[0].lerp(guard, cock.max(cut));
        }
        Act::Shoot { t } => {
            let out = ramp(0.0, 0.25, t);
            st.fists[1] = st.fists[1].lerp(Vec3::new(0.02, -0.02, -0.56), out);
            st.fists[0] = st.fists[0].lerp(Vec3::new(-0.1, -0.25, -0.3), out);
            st.pitch = LEAN;
        }
        Act::Ready
        | Act::Punch { .. }
        | Act::Slam { .. }
        | Act::Pounce { .. }
        | Act::Bite { .. } => {}
    }
    st
}

/// Each piece's place, turn and scale under the skeleton's root (m at size `k`), from its
/// stance and its ankles (root-local, at size `k`).
pub fn pose_skeleton(st: &Stance, ankles: [Vec3; 2], k: f32) -> Vec<(Vec3, Quat, Vec3)> {
    let g = &SKELETON_GAIT;
    let mut out = vec![(Vec3::ZERO, Quat::IDENTITY, Vec3::ONE); SKELETON_PARTS];
    let ry = Quat::from_rotation_y;
    let pelvis = Vec3::new(st.sway, g.hip_y + st.bob, st.lunge) * k;
    let r_pelvis = ry(st.twist * 0.35);
    let r_torso = ry(st.twist) * Quat::from_rotation_x(-st.pitch);
    let r_head = r_torso * Quat::from_rotation_x(0.6 * st.pitch);
    let at = |p: Vec3| pelvis + r_torso * p * k;
    out[PELVIS] = (pelvis, r_pelvis, Vec3::ONE);
    for (i, s) in SPINE.iter().enumerate() {
        out[*s] = (
            at(Vec3::new(0.0, 0.08 + 0.105 * i as f32, 0.05)),
            r_torso,
            Vec3::ONE,
        );
    }
    for (j, r) in RIBS.iter().enumerate() {
        // Hoops a little deeper than wide... no: wider than deep, as a chest is.
        out[*r] = (
            at(Vec3::new(0.0, RIB_HOOPS[j].0, -0.04)),
            r_torso,
            Vec3::new(1.0, 1.0, 0.72),
        );
    }
    out[STERNUM] = (
        at(Vec3::new(0.0, 0.4, -0.15)),
        r_torso * Quat::from_rotation_x(0.12),
        Vec3::ONE,
    );
    out[COLLAR] = (
        at(Vec3::new(0.0, 0.57, -0.01)),
        r_torso * Quat::from_rotation_z(PI * 0.5),
        Vec3::ONE,
    );
    let head = at(Vec3::new(0.0, 0.76, -0.02));
    out[SKULL] = (head, r_head, Vec3::new(0.92, 1.05, 1.12));
    out[JAW] = (
        head + r_head * Vec3::new(0.0, -0.095, -0.045) * k,
        r_head,
        Vec3::ONE,
    );
    let bone = |a: Vec3, b: Vec3| {
        (
            (a + b) * 0.5,
            Quat::from_rotation_arc(Vec3::Y, (b - a).normalize_or(Vec3::NEG_Y)),
            Vec3::ONE,
        )
    };
    for i in 0..2 {
        let side = if i == 0 { -1.0 } else { 1.0 };
        let hip = pelvis + r_pelvis * Vec3::new(side * g.hip_x, -0.04, 0.0) * k;
        let (knee, ankle) = two_bone(
            hip,
            ankles[i],
            g.thigh * k,
            g.shin * k,
            Vec3::new(0.1 * side, 0.0, -1.0),
        );
        out[LEG[i]] = bone(hip, knee);
        out[LEG[i] + 1] = bone(knee, ankle);
        out[LEG[i] + 2] = (
            ankle + Vec3::new(0.0, -0.035, -0.06) * k,
            Quat::IDENTITY,
            Vec3::ONE,
        );
        let shoulder = at(Vec3::new(side * 0.2, 0.56, 0.0));
        let (elbow, wrist) = two_bone(
            shoulder,
            shoulder + st.fists[i] * k,
            UPPER * k,
            FORE * k,
            Vec3::new(0.4 * side, -0.3, 1.0),
        );
        out[ARM[i]] = bone(shoulder, elbow);
        out[ARM[i] + 1] = bone(elbow, wrist);
        let fore = (wrist - elbow).normalize_or(Vec3::NEG_Y);
        let turn = Quat::from_rotation_arc(Vec3::Y, fore);
        out[ARM[i] + 2] = (wrist + fore * 0.05 * k, turn, Vec3::ONE);
        // Points of light set a little proud of the face, where the sockets would be.
        out[EYES[i]] = (
            head + r_head * Vec3::new(side * 0.038, 0.012, -0.1) * k,
            r_head,
            Vec3::splat(st.eyes.max(0.001)),
        );
        if i == 1 {
            // The blade runs on from the forearm, tipped a little up off it; a mage's glow sits
            // in its palm.
            let blade = (fore + r_torso * Vec3::new(0.0, 0.35, -0.25)).normalize_or(fore);
            out[HELD] = (
                wrist + blade * (0.1 + 0.375) * k,
                Quat::from_rotation_arc(Vec3::Y, blade),
                Vec3::ONE,
            );
        }
    }
    out
}

// ------------------------------------------------------------------------------- thralls

/// A fallen body raised to fight for its raiser: it stands at [`THRALL_HEALTH`], takes the
/// raiser's side, casts at its foes, and collapses into ash when it falls again or its time
/// is up (Skyrim's Reanimate).
#[derive(Component, Debug, Clone)]
pub struct Thrall {
    pub cast: CastInfo,
    pub age: f32,
    pub life: f32,
    pub cooldown: f32,
    pub target: Option<Entity>,
}

/// A violet glow in a thrall's eye, kept on its head by [`run_thralls`].
#[derive(Component, Debug, Clone, Copy)]
pub struct ThrallEye {
    pub owner: Entity,
    /// -1 left, +1 right.
    pub side: f32,
}

/// Where a standing body's eye is from its head bone (root axes), and the height over its feet
/// above which the head counts as up (a get-up is over), m.
const EYE_FROM_HEAD: Vec3 = Vec3::new(0.033, 0.075, -0.095);
const HEAD_UP_M: f64 = 1.35;

/// How many thralls a caster keeps: one, two from Master up (Twin Souls).
pub fn thrall_limit(mastery: Mastery) -> usize {
    crate::summon::limit(MinionKind::Golem, mastery)
}

/// A fallen body near `at` (or `on` itself): down, whole, not already raised or summoned.
pub fn corpse_near<'a>(
    on: Option<Entity>,
    at: DVec3,
    bodies: impl Iterator<Item = (Entity, DVec3, bool)> + Clone + 'a,
) -> Option<Entity> {
    if let Some(e) = on
        && bodies.clone().any(|(b, _, down)| b == e && down)
    {
        return Some(e);
    }
    bodies
        .filter(|(_, p, down)| {
            let d = *p - at;
            *down && DVec3::new(d.x, 0.0, d.z).length() <= CORPSE_M as f64
        })
        .min_by(|a, b| a.1.distance(at).total_cmp(&b.1.distance(at)))
        .map(|(e, ..)| e)
}

/// Raise summons: a fallen body near the aim stands as a thrall; otherwise bones climb out of
/// the ground (a skeleton, through the summon flush).
#[allow(clippy::type_complexity)]
pub fn raise_dead(
    mut queue: ResMut<MagicQueue>,
    mut bodies: Query<
        (
            Entity,
            &GlobalTransform,
            &mut Vitality,
            Option<&mut MagicCaster>,
        ),
        (Without<Minion>, Without<Thrall>),
    >,
    mut thralls: Query<&mut Thrall>,
    mut commands: Commands,
) {
    if queue.raises.is_empty() {
        return;
    }
    for nm in std::mem::take(&mut queue.raises) {
        let seen: Vec<(Entity, DVec3, bool)> = bodies
            .iter()
            .map(|(e, g, v, _)| (e, g.translation(), v.down()))
            .collect();
        // Plain raise only: with an element or stone it calls bones from the ground.
        let corpse = if nm.kind == MinionKind::Skeleton {
            corpse_near(nm.on, nm.at, seen.iter().copied())
        } else {
            None
        };
        let Some(body) = corpse else {
            queue.minions.push(nm);
            continue;
        };
        tracing::debug!("magic: a raise stands {body:?} up as a thrall");
        let Ok((e, g, mut v, caster)) = bodies.get_mut(body) else {
            continue;
        };
        // Past the limit, the oldest thrall of this raiser turns to dust.
        let mut mine: Vec<Mut<Thrall>> = thralls
            .iter_mut()
            .filter(|t| t.cast.caster == nm.cast.caster && t.age < t.life)
            .collect();
        mine.sort_by(|a, b| b.age.total_cmp(&a.age));
        let keep = thrall_limit(nm.cast.spell.mastery).saturating_sub(1);
        for (i, t) in mine.iter_mut().enumerate() {
            if i >= keep {
                t.life = t.age;
            }
        }
        v.health = v.max * THRALL_HEALTH;
        v.down_secs = 0.0;
        v.revive_secs = 0.0;
        match caster {
            Some(mut c) => {
                c.side = nm.cast.side;
                c.max_mana = c.max_mana.max(400.0);
                c.mana = c.max_mana;
                c.mana_regen = c.mana_regen.max(60.0);
            }
            None => {
                commands.entity(e).insert(MagicCaster {
                    learns: false,
                    side: nm.cast.side,
                    max_mana: 400.0,
                    mana: 400.0,
                    mana_regen: 60.0,
                    ..MagicCaster::new(40.0, Mastery::Adept)
                });
            }
        }
        match nm.cast.faction {
            Some(f) => {
                commands.entity(e).insert(f);
            }
            None => {
                commands.entity(e).remove::<Faction>();
            }
        }
        // Up off the floor, with the grave's light in its eyes and the shadow on it.
        commands.entity(e).insert((
            Ragdoll { weight: 0.0 },
            Thrall {
                cast: nm.cast.clone(),
                age: 0.0,
                life: nm.cast.spell.carrier.duration.max(1.0),
                cooldown: 1.4,
                target: None,
            },
        ));
        // Its eyes follow its head (run_thralls), lit once it stands.
        for side in [-1.0, 1.0] {
            commands.spawn((
                Name::new("Thrall eye"),
                Transform::from_translation(g.translation()).with_scale(Vec3::ZERO),
                glow(0.022, GRAVE_LIGHT, 90.0),
                ThrallEye { owner: e, side },
            ));
        }
        let at = g.translation();
        queue.looks.push(LookCmd::Attach {
            entity: e,
            look: "shadow".into(),
            role: Role::Aura,
            scale: 1.0,
            color: GRAVE_LIGHT,
            power_j: nm.cast.spell.power.energy_j as f32 * 0.2,
        });
        queue.looks.push(LookCmd::Burst {
            at: at + DVec3::Y * 0.9,
            up: Vec3::Y,
            look: "shadow".into(),
            role: Role::Impact,
            scale: 1.1,
            color: GRAVE_LIGHT,
        });
        queue.looks.push(LookCmd::Burst {
            at,
            up: Vec3::Y,
            look: "raise".into(),
            role: Role::Impact,
            scale: 0.9,
            color: GRAVE_DUST,
        });
    }
}

/// Thralls fight: each faces the nearest foe and casts at it (its own spell when it knows one,
/// else a shadow bolt); when it falls again or its time is up it collapses into ash.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn run_thralls(
    time: Res<Time>,
    factions: Option<Res<Factions>>,
    mut thralls: Query<(
        Entity,
        &mut Thrall,
        &mut Transform,
        &GlobalTransform,
        &Vitality,
        &MagicCaster,
        Option<&crate::status::Afflictions>,
    )>,
    bodies: Query<(Entity, &GlobalTransform, &Vitality, Allegiance)>,
    creatures: Query<(), Or<(With<Minion>, With<Thrall>, With<crate::minds::Phantasm>)>>,
    poses: Query<&SkeletonPose>,
    mut eyes: Query<(Entity, &ThrallEye, &mut Transform), Without<Thrall>>,
    mut casts: MessageWriter<CastRequest>,
    mut queue: ResMut<MagicQueue>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    // Eyes on their thrall's head while it stands, out while it gets up; gone with it.
    for (eye, te, mut etf) in &mut eyes {
        let Ok((_, _, _, g, ..)) = thralls.get(te.owner) else {
            commands.entity(eye).despawn();
            continue;
        };
        let head = poses
            .get(te.owner)
            .ok()
            .and_then(|p| p.bone_world(g, p.index_of("head")?));
        let (at, up) = match head {
            Some((h, _)) => (h, h.y - g.translation().y > HEAD_UP_M),
            // No animated body: a man's eye height.
            None => (g.translation() + DVec3::Y * 1.555, true),
        };
        let off = Vec3::new(te.side * EYE_FROM_HEAD.x, EYE_FROM_HEAD.y, EYE_FROM_HEAD.z);
        etf.translation = at + (g.rotation() * off).as_dvec3();
        etf.scale = Vec3::splat(if up { 1.0 } else { 0.0 });
    }
    for (e, mut t, mut tf, g, v, c, afflictions) in &mut thralls {
        t.age += dt;
        t.cooldown -= dt;
        let at = g.translation();
        if v.down() || t.age >= t.life {
            collapse(e, at, &mut queue, &mut commands);
            continue;
        }
        // Still getting up off the floor (anim's get-up): it neither turns nor casts.
        let head = poses
            .get(e)
            .ok()
            .and_then(|p| p.bone_world(g, p.index_of("head")?));
        if head.is_some_and(|(h, _)| h.y - at.y < HEAD_UP_M) {
            t.cooldown = t.cooldown.max(0.6);
            continue;
        }
        // Terrified: it casts at nothing and turns its back on the terror (minds.rs).
        if let Some(from) = afflictions
            .filter(|a| a.dread > 0.0)
            .and_then(|a| a.dread_from)
        {
            t.target = None;
            let away = crate::minds::flee_dir(at, from, t.age, t.cast.seed as u64);
            let want = (-away.x).atan2(-away.z);
            let (yaw, ..) = tf.rotation.to_euler(EulerRot::YXZ);
            let diff = (want - yaw + PI).rem_euclid(2.0 * PI) - PI;
            tf.rotation = Quat::from_rotation_y(yaw + diff.clamp(-4.0 * dt, 4.0 * dt));
            t.cooldown = t.cooldown.max(0.8);
            continue;
        }
        let foe = bodies
            .iter()
            .filter(|(b, bg, bv, al)| {
                *b != e
                    && !bv.down()
                    && bg.translation().distance(at) <= 22.0
                    && !t
                        .cast
                        .friend(*b, al.caster, al.faction, factions.as_deref())
            })
            // Its classmates' creatures first, as minions engage minions.
            .min_by(|a, b| {
                (!creatures.contains(a.0), a.1.translation().distance(at))
                    .partial_cmp(&(!creatures.contains(b.0), b.1.translation().distance(at)))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(b, bg, ..)| (b, bg.translation()));
        t.target = foe.map(|f| f.0);
        let Some((foe, fp)) = foe else { continue };
        // Turn to it, then cast.
        let to = (fp - at).as_vec3();
        let want = (-to.x).atan2(-to.z);
        let (yaw, ..) = tf.rotation.to_euler(EulerRot::YXZ);
        let diff = (want - yaw + PI).rem_euclid(2.0 * PI) - PI;
        tf.rotation = Quat::from_rotation_y(yaw + diff.clamp(-3.0 * dt, 3.0 * dt));
        if diff.abs() < 0.35 && t.cooldown <= 0.0 {
            t.cooldown = THRALL_EVERY;
            let design = c
                .grown(c.selected)
                .filter(|d| matches!(d.cast, CastType::Bolt | CastType::Lob | CastType::Chain))
                .unwrap_or_else(|| SpellDesign::new(&["shadow"], CastType::Bolt));
            casts.write(CastRequest {
                caster: e,
                spell: SpellChoice::Design(design),
                aim: Aim::Entity(foe),
                charge: 0.0,
                gathered: false,
                off_hand: false,
            });
        }
    }
}

/// A thrall's end: it falls into a heap of ash, which settles and sinks.
fn collapse(e: Entity, at: DVec3, queue: &mut MagicQueue, commands: &mut Commands) {
    // Particles' ash pours down from about 0.9 m over the floor point it is given.
    queue.looks.push(LookCmd::Burst {
        at,
        up: Vec3::Y,
        look: "ash".into(),
        role: Role::Impact,
        scale: 1.0,
        color: [0.3, 0.29, 0.3],
    });
    queue.looks.push(LookCmd::Burst {
        at: at + DVec3::Y * 1.0,
        up: Vec3::Y,
        look: "shadow".into(),
        role: Role::Impact,
        scale: 0.8,
        color: GRAVE_LIGHT,
    });
    let ash = StandardMaterial::default()
        .with_tint(0.2, 0.19, 0.19)
        .with_roughness(1.0);
    commands.spawn((
        Name::new("Ash heap"),
        Transform::from_translation(at),
        MeshRenderer::new(
            MeshRef::Shape(Shape::Rock {
                size: [0.9, 0.22, 0.6],
                seed: (at.x.to_bits() ^ at.z.to_bits().rotate_left(13)) as u32 % 100_000,
                detail: 2,
            }),
            MaterialRef::Inline(ash),
        ),
        Rubble {
            age: 0.0,
            life: 6.0,
        },
    ));
    commands.entity(e).despawn();
}

// ------------------------------------------------------------------------------- knitting

/// A knitter's fallen skeleton lies this long before the thread reaches it, s ...
pub const KNIT_AFTER: f32 = 5.0;
/// ... and the knitting takes this long: its bones draw together, then it climbs up.
pub const KNIT_SECS: f32 = 2.0;
/// A hit this near a pile scatters it for good, m ...
pub const SCATTER_M: f64 = 1.2;
/// ... once it has lain this long, s: the blow that felled it, and the blast it fell in, are
/// not the blow that breaks its bones.
pub const SCATTER_GRACE: f32 = 0.6;
/// A knitter's thread reaches this far, m.
pub const KNIT_REACH_M: f64 = 30.0;
/// How often one skeleton gets up again.
pub const KNIT_TIMES: u32 = 3;
/// A knit skeleton stands at this share of its health.
pub const KNIT_HEALTH: f32 = 0.6;
/// The thread is drawn this often while it knits, s.
const THREAD_EVERY: f32 = 0.25;
/// A pile's grave light as it lies, and at its brightest as the bones draw together, lumens:
/// a pile that will get up is plain to see in the dusk (Elden Ring's piles glow).
const PILE_GLOW_LM: (f32, f32) = (60.0, 520.0);

/// A raiser whose fallen skeletons knit and stand again while it lives, and whose dead all
/// fall for good when it does (round-26-plan.md: a necromancer). Elden Ring's skeletons get
/// up unless they are struck again as they lie; Diablo's shaman raises what you kill until
/// you kill the shaman. Put it beside the raiser's [`MagicCaster`].
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Knitter {
    /// How many times one skeleton gets up again.
    pub times: u32,
    /// Its body lives. Magic sees a [`Vitality`] fall and a body go by itself; a game whose
    /// bodies keep their own health says so here.
    pub alive: bool,
}

impl Default for Knitter {
    fn default() -> Self {
        Self {
            times: KNIT_TIMES,
            alive: true,
        }
    }
}

/// On a knitter's skeleton or thrall: bound to its raiser's life.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Knits {
    /// The times it may still get up.
    pub left: u32,
    /// Just knit: the seconds of its summons it stands for, set once it has a body.
    pub stand: Option<f32>,
}

/// A knitter's fallen skeleton: its bones lie until the thread reaches them and it stands
/// again, unless they are scattered first (a hit on the pile, daylight) or the knitter falls.
#[derive(Component, Debug, Clone)]
pub struct Pile {
    pub master: Entity,
    /// How to make it again.
    pub new: NewMinion,
    /// Seconds of its summons left when it fell.
    pub left: f32,
    pub age: f32,
    /// The times it may still get up, this one counted.
    pub knits: u32,
    pub pieces: Vec<Entity>,
    /// The thread has reached it: its bones are drawing together.
    pub knitting: bool,
    /// Seconds to the thread's next drawing.
    thread: f32,
}

impl Pile {
    /// Seconds until it stands, if nothing scatters it.
    pub fn stands_in(&self) -> f32 {
        (KNIT_AFTER + KNIT_SECS - self.age).max(0.0)
    }
}

/// A knitter's skeleton fell (`summon::fall`, before the skeleton is gone): its bones lie as
/// a [`Pile`] if its raiser lives and knits, it has a rising left, its summons would outlast
/// the knitting, and it was not burning (ash does not knit).
pub fn pile(world: &mut World, was: Entity, new: NewMinion, left: f32, pieces: Vec<Entity>) {
    let Some(master) = new.cast.caster else {
        return;
    };
    let Some(k) = world.get::<Knitter>(master).copied().filter(|k| k.alive) else {
        return;
    };
    if world.get::<Vitality>(master).is_some_and(|v| v.down()) {
        return;
    }
    let knits = world.get::<Knits>(was).map_or(k.times, |k| k.left);
    let burning = world
        .get::<Afflictions>(was)
        .is_some_and(|a| a.has(Status::Burning));
    if knits == 0 || burning || left < KNIT_AFTER + KNIT_SECS + 1.0 || pieces.is_empty() {
        return;
    }
    for &p in &pieces {
        if let Some(mut r) = world.get_mut::<Rubble>(p) {
            // (They lie until it stands; `knit_piles` takes them from there.)
            r.life = r.life.max(KNIT_AFTER + KNIT_SECS + 1.0);
        }
    }
    let at = new.at;
    world.spawn((
        Name::new("Bone pile"),
        Transform::from_translation(at + DVec3::Y * 0.35),
        GlobalTransform::from(Transform::from_translation(at + DVec3::Y * 0.35)),
        PointLight {
            color: GRAVE_LIGHT,
            intensity_lm: 0.0,
            range: 5.0,
            radius: 0.2,
        },
        Pile {
            master,
            new,
            left,
            age: 0.0,
            knits,
            pieces,
            knitting: false,
            thread: 0.0,
        },
    ));
}

/// A pile is scattered for good: its bones sink away as any fallen skeleton's do.
fn scatter_pile(
    pile: &Pile,
    hit: bool,
    rubble: &mut Query<(&mut Rubble, &mut Transform), Without<Pile>>,
    queue: &mut MagicQueue,
) {
    for &p in &pile.pieces {
        if let Ok((mut r, _)) = rubble.get_mut(p) {
            r.life = r.age + 0.4;
        }
    }
    if hit {
        queue.looks.push(LookCmd::Burst {
            at: pile.new.at,
            up: Vec3::Y,
            look: "bones".into(),
            role: Role::Impact,
            scale: 0.7,
            color: GRAVE_DUST,
        });
    }
}

/// A knitter's dead (`FixedUpdate`, after the minions and thralls have run):
///
/// * its new skeletons and thralls are bound to it ([`Knits`]);
/// * when it falls (its [`Vitality`] is down, it says so in [`Knitter::alive`], it died or is
///   gone) every one of them falls with it and its piles lie still;
/// * its piles wait [`KNIT_AFTER`], then a thread from its hand draws the bones together and
///   the skeleton climbs up again at [`KNIT_HEALTH`]; a spell that lands on the ground or
///   in the bones within [`SCATTER_M`] of a pile (not its own side's, and not in the pile's
///   first [`SCATTER_GRACE`]) or daylight on it scatters it for good. A spell that lands on
///   a body standing by the bones does not: a fight over a pile is not aimed at it.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn knit_piles(
    time: Res<Time>,
    mut piles: Query<(Entity, &mut Pile, Option<&mut PointLight>)>,
    masters: Query<
        (
            &GlobalTransform,
            &Knitter,
            Option<&Vitality>,
            Option<&MagicCaster>,
        ),
        (Without<Minion>, Without<Thrall>),
    >,
    mut rubble: Query<(&mut Rubble, &mut Transform), Without<Pile>>,
    mut minions: Query<
        (
            Entity,
            &mut Minion,
            Option<&mut Vitality>,
            Option<&mut Knits>,
        ),
        Without<Thrall>,
    >,
    mut thralls: Query<(Entity, &mut Thrall, Has<Knits>), Without<Minion>>,
    mut spells: MessageReader<crate::hits::SpellHit>,
    standing: Query<(), crate::runtime::CreatureFilter>,
    mut died: MessageReader<engine_world::Died>,
    mut queue: ResMut<MagicQueue>,
    mut commands: Commands,
) {
    let dt = time.delta_secs();
    let died: Vec<Entity> = died.read().map(|d| d.entity).collect();
    let lives = |master: Entity| {
        !died.contains(&master)
            && masters
                .get(master)
                .is_ok_and(|(_, k, v, _)| k.alive && !v.is_some_and(|v| v.down()))
    };
    // Bound to their raiser, and down with it.
    for (e, mut m, vitality, knits) in &mut minions {
        let Some(master) = m.cast.caster else {
            continue;
        };
        match knits {
            None => {
                if m.kind.skeletal()
                    && let Ok((_, k, ..)) = masters.get(master)
                {
                    commands.entity(e).try_insert(Knits {
                        left: k.times,
                        stand: None,
                    });
                }
            }
            Some(mut k) => {
                if let (Some(secs), Some(mut v)) = (k.stand, vitality) {
                    // Just knit: weaker each time it gets up, for what was left of its summons.
                    v.health = v.max * KNIT_HEALTH;
                    m.life = m.age + secs.max(1.0);
                    k.stand = None;
                }
                if !lives(master) && m.age < m.life {
                    m.life = m.age;
                }
            }
        }
    }
    for (e, mut t, bound) in &mut thralls {
        let Some(master) = t.cast.caster else {
            continue;
        };
        if !bound {
            if masters.contains(master) {
                commands.entity(e).try_insert(Knits {
                    left: 0,
                    stand: None,
                });
            }
        } else if !lives(master) && t.age < t.life {
            t.life = t.age;
        }
    }
    // What landed this step, and by whom (a pile's own side does not scatter it).
    let landed: Vec<(DVec3, Option<Entity>)> = spells
        .read()
        .filter(|h| h.spell.payload.heal <= 0.0)
        // (On the ground, a wall or the bones themselves: not on a body standing there.)
        .filter(|h| {
            h.target
                .is_none_or(|t| !standing.contains(t) || rubble.contains(t))
        })
        .map(|h| (h.point, h.caster))
        .collect();
    let daylights = std::mem::take(&mut queue.daylights);
    for (pe, mut pile, light) in &mut piles {
        pile.age += dt;
        if let Some(mut light) = light {
            // It breathes as it lies, and swells as the thread takes it.
            let (lies, knits) = PILE_GLOW_LM;
            let breath = 0.75 + 0.25 * (pile.age * 2.4).sin();
            let taken = ((pile.age - KNIT_AFTER) / KNIT_SECS).clamp(0.0, 1.0);
            let come = (pile.age / 0.8).min(1.0);
            light.intensity_lm = come * (lies * breath + (knits - lies) * taken);
        }
        let at = pile.new.at;
        let master = pile.master;
        let own = |by: Option<Entity>| {
            by == Some(master)
                || by.is_some_and(|b| {
                    minions
                        .get(b)
                        .is_ok_and(|(_, m, ..)| m.cast.caster == Some(master))
                })
        };
        let struck = pile.age >= SCATTER_GRACE
            && landed
                .iter()
                .any(|(p, by)| p.distance(at) <= SCATTER_M && !own(*by));
        let lit = daylights
            .iter()
            .any(|(c, reach)| c.distance(at) <= f64::from(*reach));
        let hand = masters
            .get(master)
            .ok()
            .filter(|_| lives(master))
            .map(|(g, _, _, c)| {
                c.map_or(g.translation() + DVec3::Y * 1.3, |c| {
                    crate::runtime::hand_of(g, c)
                })
            })
            .filter(|h| h.distance(at) <= KNIT_REACH_M);
        let Some(hand) = hand.filter(|_| !struck && !lit) else {
            scatter_pile(&pile, struck || lit, &mut rubble, &mut queue);
            if lit {
                // Gold fire off the bones, as daylight burns the standing dead.
                queue.looks.push(LookCmd::Burst {
                    at: at + DVec3::Y * 0.3,
                    up: Vec3::Y,
                    look: "radiance".into(),
                    role: Role::Impact,
                    scale: 0.7,
                    color: crate::life::LIFE,
                });
            }
            commands.entity(pe).despawn();
            continue;
        };
        if pile.age < KNIT_AFTER {
            continue;
        }
        if !pile.knitting {
            pile.knitting = true;
            for &p in &pile.pieces {
                // They are drawn in by hand from here: no longer loose bodies.
                commands.entity(p).try_remove::<(
                    engine_world::physics::Collider,
                    engine_world::physics::RigidBody,
                    engine_world::physics::Velocity,
                )>();
            }
            queue.looks.push(LookCmd::Burst {
                at,
                up: Vec3::Y,
                look: "raise".into(),
                role: Role::Impact,
                scale: 0.8,
                color: GRAVE_LIGHT,
            });
        }
        pile.thread -= dt;
        if pile.thread <= 0.0 {
            pile.thread = THREAD_EVERY;
            queue.looks.push(LookCmd::Beam {
                from: hand,
                to: at + DVec3::Y * 0.3,
                look: "shadow".into(),
                color: GRAVE_LIGHT,
                width: 0.05,
                secs: THREAD_EVERY + 0.1,
            });
        }
        // The bones draw together over the grave they will climb out of.
        let left = pile.stands_in();
        let pull = f64::from((dt / left.max(dt).max(1e-3)).clamp(0.0, 1.0));
        for &p in &pile.pieces {
            if let Ok((_, mut t)) = rubble.get_mut(p) {
                let to = DVec3::new(at.x, t.translation.y.min(at.y + 0.25), at.z);
                t.translation = t.translation.lerp(to, pull);
            }
        }
        if left <= 0.0 {
            for &p in &pile.pieces {
                commands.entity(p).try_despawn();
            }
            let mut looks = Vec::new();
            let id = crate::summon::spawn_minion(&mut commands, pile.new.clone(), &mut looks);
            queue.looks.extend(looks);
            commands.entity(id).insert(Knits {
                left: pile.knits.saturating_sub(1),
                stand: Some(pile.left - pile.age),
            });
            commands.entity(pe).despawn();
        }
    }
}

/// Scatters the piles within `reach` of `at` for good (a blow on the bones: a game's melee
/// says so, since a pile is no body its rules can strike). Answers how many.
pub fn scatter(world: &mut World, at: DVec3, reach: f64) -> usize {
    let mut q = world.query::<(Entity, &Pile)>();
    let hit: Vec<(Entity, Vec<Entity>, DVec3)> = q
        .iter(world)
        .filter(|(_, p)| p.new.at.distance(at) <= reach)
        .map(|(e, p)| (e, p.pieces.clone(), p.new.at))
        .collect();
    for (e, pieces, place) in &hit {
        for &p in pieces {
            if let Some(mut r) = world.get_mut::<Rubble>(p) {
                r.life = r.age + 0.4;
            }
        }
        if let Some(mut queue) = world.get_resource_mut::<MagicQueue>() {
            queue.looks.push(LookCmd::Burst {
                at: *place,
                up: Vec3::Y,
                look: "bones".into(),
                role: Role::Impact,
                scale: 0.7,
                color: GRAVE_DUST,
            });
        }
        world.despawn(*e);
    }
    hit.len()
}

/// `magic.piles` and `magic.scatter`.
pub fn register(app: &mut App) {
    use serde_json::{Value, json};
    app.register_api(
        "magic.piles",
        "A knitter's fallen skeletons that lie waiting to get up again: where, whose, the \
         seconds until each stands, and the times it may still rise. A spell that lands \
         within 1.2 m of one, daylight, magic.scatter or its raiser's fall ends it for good.",
        "{}",
        |world, _| {
            let mut q = world.query::<(Entity, &Pile)>();
            let piles: Vec<Value> = q
                .iter(world)
                .map(|(e, p)| {
                    json!({
                        "id": e.to_bits(), "at": [p.new.at.x, p.new.at.y, p.new.at.z],
                        "master": p.master.to_bits(), "stands_in_s": p.stands_in(),
                        "knitting": p.knitting, "knits_left": p.knits,
                    })
                })
                .collect();
            Ok(json!({ "piles": piles }))
        },
    )
    .register_api(
        "magic.scatter",
        "A blow on the bones: scatters the piles within `reach` m (1.2) of `at` for good. For \
         a game's melee, since a pile is no body its rules can strike.",
        r#"{"at": [0.0, 0.0, 0.0], "reach": 1.2}"#,
        |world, args| {
            let a = args
                .get("at")
                .and_then(Value::as_array)
                .filter(|a| a.len() == 3)
                .ok_or("at: [x, y, z]")?;
            let at = DVec3::new(
                a[0].as_f64().unwrap_or(0.0),
                a[1].as_f64().unwrap_or(0.0),
                a[2].as_f64().unwrap_or(0.0),
            );
            let reach = args
                .get("reach")
                .and_then(Value::as_f64)
                .unwrap_or(SCATTER_M);
            Ok(json!({ "scattered": scatter(world, at, reach) }))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::summon::stance;

    #[test]
    fn a_skeleton_stands_about_a_man_high_and_its_blade_cuts_down() {
        let g = &SKELETON_GAIT;
        let rest = [
            Vec3::new(-g.hip_x, g.ankle_y, 0.0),
            Vec3::new(g.hip_x, g.ankle_y, 0.0),
        ];
        let pose = |act| pose_skeleton(&skeleton_stance(act, rest, None, 0.0, false), rest, 1.0);
        let idle = pose(Act::Ready);
        let top = idle[SKULL].0.y + 0.11;
        assert!((1.7..2.0).contains(&top), "{top}");
        // The legs reach the feet: the shin's lower end (its +Y runs knee to ankle) is near
        // the ankle.
        let shin = idle[LEG[0] + 1];
        let lower = shin.0 + shin.1 * Vec3::Y * g.shin * 0.5;
        assert!(lower.distance(rest[0]) < 0.02, "{lower}");
        let cocked = pose(Act::Slash { t: 0.3 })[HELD].0;
        let cut = pose(Act::Slash { t: SLASH_HIT })[HELD].0;
        assert!(cocked.y > idle[HELD].0.y + 0.4, "{cocked}");
        assert!(cut.y < cocked.y - 0.5, "{cut} vs {cocked}");
        assert!(cut.z < -0.2, "forward: {cut}");
        // The golem's stance is untouched by it.
        let _ = stance(Act::Ready, rest, None, 0.0);
    }

    #[test]
    fn a_raise_finds_the_fallen_body_near_its_aim() {
        let a = Entity::from_raw_u32(1).unwrap();
        let b = Entity::from_raw_u32(2).unwrap();
        let c = Entity::from_raw_u32(3).unwrap();
        let bodies = [
            (a, DVec3::new(0.0, 0.0, 0.0), false),
            (b, DVec3::new(1.5, 0.0, 0.5), true),
            (c, DVec3::new(9.0, 0.0, 0.0), true),
        ];
        assert_eq!(
            corpse_near(None, DVec3::ZERO, bodies.iter().copied()),
            Some(b)
        );
        assert_eq!(
            corpse_near(Some(c), DVec3::ZERO, bodies.iter().copied()),
            Some(c)
        );
        assert_eq!(
            corpse_near(None, DVec3::new(20.0, 0.0, 0.0), bodies.iter().copied()),
            None
        );
        // A standing body is no corpse.
        assert_eq!(
            corpse_near(Some(a), DVec3::new(30.0, 0.0, 0.0), bodies.iter().copied()),
            None
        );
    }
}
