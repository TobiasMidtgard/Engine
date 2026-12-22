//! Weapon props for the humanoid's weapon moves ([`crate::build::weapons`]): a sword, a round
//! shield, a great sword, a bow and a carbine, built from primitives and held by the hands
//! ([`BoneAttachment`]) where the clips put the grip, plus the bow's string (from both tips
//! to the draw hand while the clip's `draw` curve is on), the arrow on it (while `nocked` is),
//! arrows in flight, and the carbine's magazines where a reload has them ([`RifleMag`]); a
//! wooden bucket of water carried by its bail ([`spawn_bucket`]); and the hurt's: a bolt in
//! the side ([`spawn_bolt`]) and a bandage round a forearm ([`spawn_bandage`]).
//!
//! The shapes match what the attack sets strike with ([`Striker::sword`],
//! [`Striker::greatsword`], [`Striker::shield`]) and what a [`Shield`] blocks with.
//!
//! [`Striker::sword`]: crate::combat::Striker::sword
//! [`Striker::greatsword`]: crate::combat::Striker::greatsword
//! [`Striker::shield`]: crate::combat::Striker::shield

use engine_core::prelude::*;
use engine_render::{MeshRenderer, Shape, StandardMaterial};

use crate::animator::Animator;
use crate::attach::{BoneAttachment, Hang};
use crate::build::weapons::{
    BLADE_AXIS, BLADE_EDGE, BOW_HALF, BOW_TIP_BACK, GREATSWORD_BLADE, GREATSWORD_HANDS, GRIP,
    HANDLE_AXIS, HANDLE_FACE, RIFLE_AXIS, RIFLE_BORE, RIFLE_BUTT, RIFLE_FORE, RIFLE_MAG,
    RIFLE_MUZZLE, RIFLE_UP, SHIELD_CENTER, SHIELD_RADIUS, SWORD_BLADE,
};
use crate::combat::Shield;
use crate::grip::{GripPresets, Handle, HeldItems, fist_correction};
use crate::ik::{Reach, ReachIk};
use crate::retarget::{Retarget, Retargeter};
use engine_world::animation::AnimationParams;
use engine_world::combat::WeaponPiece;

fn steel() -> StandardMaterial {
    StandardMaterial::hex(0xc9cdd3)
        .with_metallic(1.0)
        .with_roughness(0.22)
}

fn dark_steel() -> StandardMaterial {
    StandardMaterial::hex(0x4a4d52)
        .with_metallic(1.0)
        .with_roughness(0.4)
}

fn leather() -> StandardMaterial {
    StandardMaterial::hex(0x3b2717).with_roughness(0.8)
}

/// Spawn a part held by `bone` of `person`: `shape` at `offset` turned by `rotation` in the
/// bone's standard fist ([`crate::grip`]).
fn part(
    world: &mut World,
    person: Entity,
    bone: &str,
    shape: Shape,
    material: StandardMaterial,
    offset: Vec3,
    rotation: Quat,
) -> Entity {
    let at = world
        .get::<GlobalTransform>(person)
        .map_or(DVec3::ZERO, |gt| gt.translation());
    let t = Transform::from_translation(at);
    world
        .spawn((
            t,
            GlobalTransform::from(t),
            MeshRenderer::new(shape, material),
            BoneAttachment::new(person, bone)
                .with_offset(offset, rotation)
                .in_fist(),
        ))
        .id()
}

/// Let `person`'s `side` hand (0 left, 1 right) close round item `name`'s handle (its
/// [`GripPresets`] entry, along `axis`, moved `shift` along it).
fn hold(world: &mut World, person: Entity, side: usize, name: &str, axis: Vec3, shift: f32) {
    let preset = match world.get_resource::<GripPresets>() {
        Some(presets) => presets.get(name),
        None => GripPresets::builtin().get(name),
    };
    let held = world.get::<HeldItems>(person).cloned().unwrap_or_default();
    world.entity_mut(person).insert(held.hold_preset(
        side,
        preset.handle(axis, shift),
        name,
        &preset,
    ));
}

/// A rotation taking X to `width`, Y to `length` (square to each other), Z to their cross.
fn along(width: Vec3, length: Vec3) -> Quat {
    Quat::from_mat3(&Mat3::from_cols(width, length, width.cross(length))).normalize()
}

/// A blade from `blade[0]` to `blade[1]` along the grip, `width` wide (its flat square to the
/// edge), with a crossguard, a leather grip from `grip[0]` to `grip[1]` and a pommel.
fn sword_parts(
    world: &mut World,
    person: Entity,
    blade: [f32; 2],
    width: f32,
    guard: f32,
    grip: [f32; 2],
) -> Vec<Entity> {
    let flat = along(BLADE_EDGE, BLADE_AXIS);
    let at = |d: f32| GRIP + BLADE_AXIS * d;
    let length = blade[1] - blade[0];
    // The last tenth narrows to the point.
    let body = length * 0.9;
    vec![
        part(
            world,
            person,
            "hand_r",
            Shape::Cuboid {
                size: [width, body, 0.007],
            },
            steel(),
            at(blade[0] + body * 0.5),
            flat,
        ),
        part(
            world,
            person,
            "hand_r",
            Shape::Cuboid {
                size: [width * 0.5, length - body, 0.006],
            },
            steel(),
            at(blade[0] + body + (length - body) * 0.5),
            flat,
        ),
        part(
            world,
            person,
            "hand_r",
            Shape::Cuboid {
                size: [guard, 0.024, 0.032],
            },
            dark_steel(),
            at(blade[0] - 0.012),
            flat,
        ),
        part(
            world,
            person,
            "hand_r",
            Shape::Cylinder {
                radius: SWORD_GRIP_RADIUS,
                height: grip[1] - grip[0],
                segments: 12,
            },
            leather(),
            at((grip[0] + grip[1]) * 0.5),
            flat,
        ),
        part(
            world,
            person,
            "hand_r",
            Shape::Sphere {
                radius: 0.027,
                segments: 12,
            },
            dark_steel(),
            at(grip[0] - 0.02),
            flat,
        ),
    ]
}

/// A sword grip's radius, meters.
pub const SWORD_GRIP_RADIUS: f32 = 0.017;
/// A shield's handle and a bow's grip, meters.
pub const SHIELD_HANDLE_RADIUS: f32 = 0.015;
pub const BOW_GRIP_RADIUS: f32 = 0.02;
/// Where along the shield's bar the fist may close, meters from its middle.
const SHIELD_HANDLE: [f32; 2] = [-0.06, 0.06];

/// An arming sword in `person`'s right hand.
pub fn spawn_sword(world: &mut World, person: Entity) -> Vec<Entity> {
    let grip = [-0.065, 0.05];
    hold(world, person, 1, "sword", BLADE_AXIS, 0.0);
    let parts = sword_parts(world, person, SWORD_BLADE, 0.045, 0.2, grip);
    weapon_pieces(world, person, &parts);
    parts
}

/// Mark a held weapon's mesh pieces as its holder's ([`WeaponPiece`]), so readers (magic's
/// imbued blade, vfx, audio) find them without asking this module.
fn weapon_pieces(world: &mut World, holder: Entity, parts: &[Entity]) {
    for &e in parts {
        world.entity_mut(e).insert(WeaponPiece { holder });
    }
}

/// A great sword in `person`'s right hand, the left hand on the grip below it: the clips put
/// it there, and a [`ReachIk`] on the `grip` curve keeps it there on characters whose
/// proportions differ from the clips'.
pub fn spawn_greatsword(world: &mut World, person: Entity) -> Vec<Entity> {
    let grip = [-GREATSWORD_HANDS - 0.08, 0.055];
    let parts = sword_parts(world, person, GREATSWORD_BLADE, 0.055, 0.32, grip);
    weapon_pieces(world, person, &parts);
    hold(world, person, 1, "greatsword", BLADE_AXIS, 0.0);
    hold(world, person, 0, "greatsword", BLADE_AXIS, GREATSWORD_HANDS);
    // The left fist on the grip below the right, wrapped round it as the clip wraps it.
    world.entity_mut(person).insert(ReachIk::new(vec![Reach {
        target_bone: "hand_r".into(),
        target_offset: -BLADE_AXIS * GREATSWORD_HANDS,
        pole: Vec3::new(-0.6, -1.0, 0.2),
        weight_curve: "grip".into(),
        turn: 1.0,
        fist: true,
        keep_spin: true,
        ..Reach::arm(0)
    }]));
    parts
}

/// A round shield's boss: a steel cone on the painted face (`BOSS_BASE` out from the board's
/// centre), rounded at its top by a ball of `BOSS_CAP` that touches its sides, meters.
const BOSS_RADIUS: f32 = 0.07;
const BOSS_HEIGHT: f32 = 0.05;
const BOSS_BASE: f32 = 0.011;
const BOSS_CAP: f32 = 0.03;
/// Hammered, not polished: a mirror boss shows the ground and reads as a hole.
const BOSS_ROUGHNESS: f32 = 0.45;

/// How far out from the board's centre the boss's rounding ball sits: inside the cone, touching
/// its sides.
fn boss_cap_centre() -> f32 {
    let slant = BOSS_RADIUS.hypot(BOSS_HEIGHT);
    BOSS_BASE + BOSS_HEIGHT - BOSS_CAP * slant / BOSS_RADIUS
}

/// A round shield in `person`'s left fist (the fist on a bar behind the board, the face out
/// over the knuckles), and the [`Shield`] that blocks with it.
pub fn spawn_shield(world: &mut World, person: Entity) -> Vec<Entity> {
    let face = along(HANDLE_AXIS, HANDLE_FACE);
    let wood = StandardMaterial::hex(0x7b5634).with_roughness(0.75);
    let paint = StandardMaterial::hex(0x8c2a22).with_roughness(0.6);
    let handle = Handle::new(HANDLE_AXIS, SHIELD_HANDLE_RADIUS, SHIELD_HANDLE);
    let [a, b] = handle.ends(0);
    // The board's back, where the bar's blocks meet it.
    let back = SHIELD_CENTER - HANDLE_FACE * 0.008;
    let mut ids = vec![
        part(
            world,
            person,
            "hand_l",
            Shape::Cylinder {
                radius: SHIELD_RADIUS,
                height: 0.016,
                segments: 32,
            },
            wood,
            SHIELD_CENTER,
            face,
        ),
        // Painted front, a little smaller, so the wooden rim shows.
        part(
            world,
            person,
            "hand_l",
            Shape::Cylinder {
                radius: SHIELD_RADIUS - 0.03,
                height: 0.004,
                segments: 32,
            },
            paint,
            SHIELD_CENTER + HANDLE_FACE * 0.009,
            face,
        ),
        part(
            world,
            person,
            "hand_l",
            Shape::Torus {
                radius: SHIELD_RADIUS,
                tube: 0.012,
                segments: 32,
            },
            dark_steel(),
            SHIELD_CENTER,
            face,
        ),
        // The boss, all in front of the board, so none of it reaches the fist behind.
        part(
            world,
            person,
            "hand_l",
            Shape::Cone {
                radius: BOSS_RADIUS,
                height: BOSS_HEIGHT,
                segments: 24,
            },
            steel().with_roughness(BOSS_ROUGHNESS),
            SHIELD_CENTER + HANDLE_FACE * (BOSS_BASE + BOSS_HEIGHT * 0.5),
            face,
        ),
        part(
            world,
            person,
            "hand_l",
            Shape::Sphere {
                radius: BOSS_CAP,
                segments: 16,
            },
            steel().with_roughness(BOSS_ROUGHNESS),
            SHIELD_CENTER + HANDLE_FACE * boss_cap_centre(),
            face,
        ),
        // The bar the fist closes on.
        part(
            world,
            person,
            "hand_l",
            Shape::Cylinder {
                radius: SHIELD_HANDLE_RADIUS,
                height: (b - a).length() + 0.03,
                segments: 12,
            },
            leather(),
            (a + b) * 0.5,
            along(Vec3::X, HANDLE_AXIS),
        ),
    ];
    // A block at each end of the bar holds it off the board.
    for end in [a - HANDLE_AXIS * 0.008, b + HANDLE_AXIS * 0.008] {
        let depth = (back - end).dot(HANDLE_FACE) + SHIELD_HANDLE_RADIUS;
        ids.push(part(
            world,
            person,
            "hand_l",
            Shape::Cuboid {
                size: [0.025, depth, 0.02],
            },
            StandardMaterial::hex(0x5b4029).with_roughness(0.8),
            end + HANDLE_FACE * (depth * 0.5 - SHIELD_HANDLE_RADIUS),
            face,
        ));
    }
    world.entity_mut(person).insert(Shield::default());
    hold(world, person, 0, "shield", HANDLE_AXIS, 0.0);
    ids
}

/// Which piece of a bow's string (or the arrow on it) an entity is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StringPart {
    Upper,
    Lower,
    Arrow,
}

/// A bow string piece of `archer`'s bow, posed every frame after the pose is final: the
/// string from each tip to the nock (the draw hand while the clip's `draw` curve is on, else
/// straight between the tips), the arrow from the nock along the string's pull toward the
/// bow while the clip's `nocked` curve is on.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BowString {
    #[serde(skip)]
    pub archer: Option<Entity>,
    pub part: StringPart,
}

/// An arrow's length, meters.
pub const ARROW_LENGTH: f32 = 0.78;

/// The middle of the bow's grip in the left hand's standard fist: the grip is thicker than
/// the standard one, so its axis sits further from the palm.
fn bow_grip() -> Vec3 {
    Handle::new(HANDLE_AXIS, BOW_GRIP_RADIUS, [0.0, 0.0]).ends(0)[0]
}

/// The bow's tips in the left hand's standard fist.
fn bow_tips() -> [Vec3; 2] {
    let back = -HANDLE_FACE * BOW_TIP_BACK;
    [
        bow_grip() + HANDLE_AXIS * BOW_HALF + back,
        bow_grip() - HANDLE_AXIS * BOW_HALF + back,
    ]
}

fn arrow_shape() -> (Shape, StandardMaterial) {
    (
        Shape::Cylinder {
            radius: 0.0045,
            height: 1.0,
            segments: 6,
        },
        StandardMaterial::hex(0xb08a5a).with_roughness(0.6),
    )
}

/// A recurve bow in `person`'s left fist (its back out over the knuckles, the string toward
/// the archer), its string and an arrow for the draw hand.
pub fn spawn_bow(world: &mut World, person: Entity) -> Vec<Entity> {
    hold(world, person, 0, "bow", HANDLE_AXIS, 0.0);
    let wood = StandardMaterial::hex(0x5b3a1e).with_roughness(0.5);
    let back = -HANDLE_FACE;
    let mut ids = vec![part(
        world,
        person,
        "hand_l",
        Shape::Cylinder {
            radius: 0.02,
            height: 0.26,
            segments: 10,
        },
        leather(),
        bow_grip(),
        along(HANDLE_FACE, HANDLE_AXIS),
    )];
    // Each limb in two pieces: out from the riser bowing a little toward the target, then
    // back to the tip.
    for sign in [1.0, -1.0] {
        let riser = bow_grip() + HANDLE_AXIS * 0.13 * sign;
        let mid = bow_grip() + HANDLE_AXIS * 0.45 * sign - back * 0.02;
        let tip = bow_grip() + HANDLE_AXIS * BOW_HALF * sign + back * BOW_TIP_BACK;
        for (a, b, w) in [(riser, mid, 0.034), (mid, tip, 0.026)] {
            let length = (b - a).normalize();
            ids.push(part(
                world,
                person,
                "hand_l",
                Shape::Cuboid {
                    size: [w, a.distance(b), 0.012],
                },
                wood,
                (a + b) * 0.5,
                along(
                    HANDLE_AXIS.cross(length).cross(length).normalize_or(back),
                    length,
                ),
            ));
        }
    }
    let at = world
        .get::<GlobalTransform>(person)
        .map_or(DVec3::ZERO, |gt| gt.translation());
    let t = Transform::from_translation(at);
    let string = StandardMaterial::hex(0xe8e2d0).with_roughness(0.7);
    for p in [StringPart::Upper, StringPart::Lower, StringPart::Arrow] {
        let (shape, material) = match p {
            StringPart::Arrow => arrow_shape(),
            _ => (
                Shape::Cylinder {
                    radius: 0.0018,
                    height: 1.0,
                    segments: 5,
                },
                string,
            ),
        };
        let mut renderer = MeshRenderer::new(shape, material);
        renderer.cast_shadows = false;
        ids.push(
            world
                .spawn((
                    t,
                    GlobalTransform::from(t),
                    renderer,
                    BowString {
                        archer: Some(person),
                        part: p,
                    },
                ))
                .id(),
        );
    }
    ids
}

/// Where `archer`'s draw hand nocks the arrow (world), the bow's tips (world), and the draw
/// and nocked curves.
fn bow_state(
    animator: &Animator,
    gt: &GlobalTransform,
    retargeter: Option<&Retargeter>,
) -> Option<(DVec3, [DVec3; 2], f32, f32)> {
    let left =
        animator.model[animator.skeleton.index_of("hand_l")?].mul(&fist_correction(retargeter, 0));
    let right = animator.model[animator.skeleton.index_of("hand_r")?];
    let world = |p: Vec3| crate::ik::to_world(gt, p);
    let [a, b] = bow_tips().map(|t| world(left.transform_point(t)));
    let draw = animator.curve("draw");
    // The fist a hand's length past the wrist, along the forearm (the draw hand is held
    // straight).
    let lower = animator.model
        [animator.skeleton.parents[animator.skeleton.index_of("hand_r")?]? as usize]
        .t;
    let fist = world(right.t + (right.t - lower).normalize_or_zero() * -GRIP.y);
    let rest = (a + b) * 0.5;
    let nock = rest.lerp(fist, (draw as f64 * 20.0).min(1.0));
    Some((nock, [a, b], draw, animator.curve("nocked")))
}

/// Stretch a unit-tall cylinder from `a` to `b`.
fn span(t: &mut Transform, a: DVec3, b: DVec3) {
    let d = (b - a).as_vec3();
    t.translation = (a + b) * 0.5;
    t.rotation = Quat::from_rotation_arc(Vec3::Y, d.normalize_or(Vec3::Y));
    t.scale = Vec3::new(1.0, d.length().max(1e-4), 1.0);
}

/// Pose bow strings and nocked arrows (after the pose is final).
#[allow(clippy::type_complexity)]
pub(crate) fn bow_string_system(
    archers: Query<
        (
            &Animator,
            &GlobalTransform,
            Option<&Retarget>,
            Option<&AnimationParams>,
        ),
        Without<BowString>,
    >,
    mut q: Query<(
        &BowString,
        &mut Transform,
        &mut GlobalTransform,
        &mut MeshRenderer,
    )>,
) {
    for (piece, mut t, mut gt, mut renderer) in &mut q {
        let Some(((nock, [upper, lower], _, nocked), hidden)) = piece
            .archer
            .and_then(|e| archers.get(e).ok())
            .and_then(|(a, gt, r, p)| {
                let hidden = p.is_some_and(|p| p.get("hide_props") != 0.0);
                Some((bow_state(a, gt, r.map(|r| &*r.retargeter))?, hidden))
            })
        else {
            continue;
        };
        match piece.part {
            StringPart::Upper => span(&mut t, upper, nock),
            StringPart::Lower => span(&mut t, lower, nock),
            StringPart::Arrow => {
                // The fighter's `hide_props` hides it with the rest.
                let visible = nocked > 0.5 && !hidden;
                if renderer.visible != visible {
                    renderer.visible = visible;
                }
                // From the nock toward the bow, the point a little past its back.
                let toward = ((upper + lower) * 0.5 - nock).normalize_or(DVec3::NEG_Z);
                span(&mut t, nock, nock + toward * ARROW_LENGTH as f64);
            }
        }
        *gt = GlobalTransform::from(*t);
    }
}

/// Which magazine a [`RifleMag`] is: the one in the gun, or the one in the left hand while a
/// reload's `mag_in_hand` curve is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MagPlace {
    Fitted,
    InHand,
}

/// A rifle magazine, shown where `shooter`'s reload has it.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RifleMag {
    #[serde(skip)]
    pub shooter: Option<Entity>,
    pub place: MagPlace,
}

fn polymer() -> StandardMaterial {
    StandardMaterial::hex(0x23251f).with_roughness(0.65)
}

/// A carbine in `person`'s right fist on its pistol grip (the barrel along the hand, its top
/// on the thumb side), the left fist on its fore grip ahead, and a spare magazine for the
/// left hand to bring in a reload.
pub fn spawn_rifle(world: &mut World, person: Entity) -> Vec<Entity> {
    hold(world, person, 1, "rifle", HANDLE_AXIS, 0.0);
    hold(world, person, 0, "rifle", HANDLE_AXIS, 0.0);
    let (f, u) = (RIFLE_AXIS, RIFLE_UP);
    let side = f.cross(u);
    let bore = |d: f32| GRIP + u * RIFLE_BORE + f * d;
    // Long along the barrel, `w` across, `h` up.
    let block = |w: f32, len: f32, h: f32| Shape::Cuboid { size: [w, len, h] };
    let tube = |radius: f32, len: f32| Shape::Cylinder {
        radius,
        height: len,
        segments: 12,
    };
    let lengthwise = along(side, f);
    let upright = along(side, u);
    let parts: Vec<(Shape, StandardMaterial, Vec3, Quat)> = vec![
        // Receiver, rail and a short optic on it.
        (
            block(0.05, 0.3, 0.07),
            dark_steel(),
            bore(0.03) - u * 0.004,
            lengthwise,
        ),
        (
            block(0.024, 0.28, 0.012),
            dark_steel(),
            bore(0.06) + u * 0.04,
            lengthwise,
        ),
        (
            tube(0.019, 0.13),
            polymer(),
            bore(0.0) + u * 0.072,
            lengthwise,
        ),
        // Handguard, barrel and muzzle.
        (tube(0.025, 0.3), polymer(), bore(0.33), lengthwise),
        (tube(0.01, 0.2), dark_steel(), bore(0.57), lengthwise),
        (
            tube(0.014, 0.05),
            dark_steel(),
            bore(RIFLE_MUZZLE - 0.025),
            lengthwise,
        ),
        (
            block(0.008, 0.012, 0.05),
            dark_steel(),
            bore(0.46) + u * 0.04,
            lengthwise,
        ),
        // Stock and butt pad.
        (
            block(0.04, 0.27, 0.085),
            polymer(),
            bore(-0.26) - u * 0.022,
            lengthwise,
        ),
        (
            block(0.046, 0.022, 0.13),
            polymer(),
            bore(-RIFLE_BUTT + 0.011) - u * 0.03,
            lengthwise,
        ),
        // Pistol grip and fore grip, through the fists.
        (
            block(0.03, 0.036, 0.11),
            polymer(),
            GRIP + u * 0.012,
            lengthwise,
        ),
        (tube(0.016, 0.1), polymer(), GRIP + f * RIFLE_FORE, upright),
    ];
    let mut ids: Vec<Entity> = parts
        .into_iter()
        .map(|(shape, material, at, rotation)| {
            part(world, person, "hand_r", shape, material, at, rotation)
        })
        .collect();
    let mag = || block(0.026, 0.07, 0.18);
    // The magazine in the well, leaning a little forward.
    let fitted = part(
        world,
        person,
        "hand_r",
        mag(),
        dark_steel(),
        bore(RIFLE_MAG + 0.01) - u * 0.125,
        Quat::from_axis_angle(side, -0.12) * lengthwise,
    );
    // A magazine in the left fist: its top out of the thumb side.
    let in_hand = part(
        world,
        person,
        "hand_l",
        mag(),
        dark_steel(),
        GRIP + HANDLE_AXIS * 0.02,
        Quat::IDENTITY,
    );
    for (e, place) in [(fitted, MagPlace::Fitted), (in_hand, MagPlace::InHand)] {
        world.entity_mut(e).insert(RifleMag {
            shooter: Some(person),
            place,
        });
    }
    ids.extend([fitted, in_hand]);
    // The left fist on the fore grip, turned as the right one is.
    world.entity_mut(person).insert(ReachIk::new(vec![Reach {
        target_bone: "hand_r".into(),
        target_offset: RIFLE_AXIS * RIFLE_FORE,
        pole: Vec3::new(-0.5, -1.0, 0.2),
        weight_curve: "grip".into(),
        turn: 1.0,
        fist: true,
        keep_spin: true,
        ..Reach::arm(0)
    }]));
    ids
}

/// Show each rifle's magazines where the reload has them (and neither while the shooter's
/// `hide_props` is up).
pub(crate) fn rifle_mag_system(
    shooters: Query<(&Animator, Option<&AnimationParams>)>,
    mut q: Query<(&RifleMag, &mut MeshRenderer)>,
) {
    for (mag, mut renderer) in &mut q {
        let Some((animator, params)) = mag.shooter.and_then(|e| shooters.get(e).ok()) else {
            continue;
        };
        let in_hand = animator.curve("mag_in_hand") > 0.5;
        let hidden = params.is_some_and(|p| p.get("hide_props") != 0.0);
        let visible = !hidden && (mag.place == MagPlace::InHand) == in_hand;
        if renderer.visible != visible {
            renderer.visible = visible;
        }
    }
}

/// The bucket in the right fist while both hands hold it (the throw's `grip` curve on): from
/// the fist down the bucket toward its bottom, in the standard fist's frame. Measured from the
/// throw's release pose so the mouth faces the fire then; while carried it hangs plumb.
pub const BUCKET_AXIS: Vec3 = Vec3::new(-0.872, 0.489, -0.036);
/// From the fist down to the bucket's rim, and the bucket's radius and depth, meters.
pub const BUCKET_RIM: f32 = 0.135;
pub const BUCKET_RADIUS: f32 = 0.13;
pub const BUCKET_DEPTH: f32 = 0.285;

/// A wooden bucket of water in `person`'s right hand, held by its iron bail: it hangs plumb
/// from the fist while carried (the `carry` parameter holds the arm for it) and turns with
/// the hand while a clip's `grip` curve is on (the `throw`, both hands on it).
pub fn spawn_bucket(world: &mut World, person: Entity) -> Vec<Entity> {
    hold(world, person, 1, "bucket", Vec3::NEG_Z, 0.0);
    let at = world
        .get::<GlobalTransform>(person)
        .map_or(DVec3::ZERO, |gt| gt.translation());
    bucket_parts(person)
        .into_iter()
        .map(|(shape, material, attach)| {
            let t = Transform::from_translation(at);
            world
                .spawn((
                    t,
                    GlobalTransform::from(t),
                    MeshRenderer::new(shape, material),
                    attach,
                ))
                .id()
        })
        .collect()
}

/// The bucket's pieces and how each hangs from `person`'s right fist (as [`spawn_bucket`]
/// places them; [`crate::tools`] draws the same bucket while `carry` is up).
pub(crate) fn bucket_parts(person: Entity) -> Vec<(Shape, StandardMaterial, BoneAttachment)> {
    let axis = BUCKET_AXIS.normalize();
    let q = Quat::from_rotation_arc(Vec3::NEG_Y, axis);
    let wood = StandardMaterial::hex(0x7a5534).with_roughness(0.75);
    let iron = StandardMaterial::hex(0x3c3a38)
        .with_metallic(0.8)
        .with_roughness(0.55);
    let water = StandardMaterial::hex(0x1c2a30).with_roughness(0.06);
    let ring = |radius: f32, tube: f32| Shape::Torus {
        radius,
        tube,
        segments: 32,
    };
    let rim = BUCKET_RIM;
    let wall = BUCKET_DEPTH - 0.035;
    // (shape, material, how far below the fist, turned upright-bucket-frame)
    let parts = [
        // The bail across the fist, its ends at the rim.
        (
            ring(BUCKET_RADIUS + 0.004, 0.006),
            iron,
            rim,
            Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
        ),
        (
            Shape::Cylinder {
                radius: BUCKET_RADIUS,
                height: wall,
                segments: 24,
            },
            wood,
            rim + 0.035 + wall * 0.5,
            Quat::IDENTITY,
        ),
        // The water just under the rim, and the staves' top edge round it.
        (
            Shape::Cylinder {
                radius: BUCKET_RADIUS - 0.008,
                height: 0.004,
                segments: 24,
            },
            water,
            rim + 0.033,
            Quat::IDENTITY,
        ),
        (
            ring(BUCKET_RADIUS - 0.004, 0.01),
            wood,
            rim + 0.012,
            Quat::IDENTITY,
        ),
        // Two iron hoops.
        (
            ring(BUCKET_RADIUS + 0.003, 0.006),
            iron,
            rim + 0.07,
            Quat::IDENTITY,
        ),
        (
            ring(BUCKET_RADIUS + 0.003, 0.006),
            iron,
            rim + BUCKET_DEPTH - 0.03,
            Quat::IDENTITY,
        ),
    ];
    parts
        .into_iter()
        .map(|(shape, material, below, turn)| {
            (
                shape,
                material,
                BoneAttachment::new(person, "hand_r")
                    .with_offset(GRIP + axis * below, q * turn)
                    .in_fist()
                    .with_hang(Hang {
                        pivot: GRIP,
                        fist: -GRIP.y,
                        palm: Vec3::new(-0.025, 0.0, 0.0),
                        axis,
                        toward: Vec3::NEG_Y,
                        curves: vec!["grip".into()],
                    }),
            )
        })
        .collect()
}

/// An arrow in flight: it falls under gravity and sticks where it has flown `left` meters
/// (in what it was shot at), staying a while.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Arrow {
    pub velocity: DVec3,
    pub left: f64,
    /// Seconds since it stuck.
    pub stuck: Option<f32>,
}

impl Default for Arrow {
    fn default() -> Self {
        Self {
            velocity: DVec3::ZERO,
            left: 100.0,
            stuck: None,
        }
    }
}

/// How deep a shot arrow's head sinks into what it hits, m.
const ARROW_SINKS: f64 = 0.1;

/// How long a stuck arrow stays, s.
const ARROW_STAYS: f32 = 8.0;

/// Loose an arrow from `from` at `speed` m/s toward `at`, aimed high enough to drop onto it;
/// it sticks there.
pub fn shoot_arrow(world: &mut World, from: DVec3, at: DVec3, speed: f64) -> Entity {
    let to = at - from;
    let flight = to.length() / speed;
    // Aim above it by how far it falls on the way.
    let aim = to + DVec3::Y * (0.5 * 9.81 * flight * flight);
    let velocity = aim.normalize_or(DVec3::NEG_Z) * speed;
    let (shape, material) = arrow_shape();
    let mut t = Transform::default();
    span(
        &mut t,
        from,
        from + velocity.normalize() * ARROW_LENGTH as f64,
    );
    world
        .spawn((
            Name::new("Arrow"),
            t,
            GlobalTransform::from(t),
            MeshRenderer::new(shape, material),
            Arrow {
                velocity,
                // Until its head is a hand's width into what it was shot at.
                left: (to.length() - ARROW_LENGTH as f64 + ARROW_SINKS).max(0.0),
                stuck: None,
            },
        ))
        .id()
}

/// Fly arrows, stick them, clear old ones.
pub(crate) fn fly_arrows(
    mut commands: Commands,
    time: Res<Time>,
    mut q: Query<(Entity, &mut Arrow, &mut Transform)>,
) {
    let dt = time.delta_secs() as f64;
    for (e, mut arrow, mut t) in &mut q {
        if let Some(s) = &mut arrow.stuck {
            *s += dt as f32;
            if *s > ARROW_STAYS {
                commands.entity(e).despawn();
            }
            continue;
        }
        let step = arrow.velocity * dt;
        let go = step.length().min(arrow.left);
        let dir = step.normalize_or(DVec3::NEG_Z);
        t.translation += dir * go;
        arrow.left -= go;
        arrow.velocity.y -= 9.81 * dt;
        t.rotation =
            Quat::from_rotation_arc(Vec3::Y, arrow.velocity.as_vec3().normalize_or(Vec3::Y));
        if arrow.left <= 1e-6 {
            arrow.stuck = Some(0.0);
        }
    }
}

/// Where a bolt went in under the left ribs, in the `spine` bone's frame, and the way its
/// shaft stands out of the wound (out to the left, a little forward and up).
pub const BOLT_WOUND: Vec3 = Vec3::new(-0.115, 0.09, -0.06);
pub const BOLT_OUT: Vec3 = Vec3::new(-0.78, 0.2, -0.59);

/// A crossbow bolt stuck in `person`'s left side under the ribs, where [`CLUTCH`]'s hand and a
/// slumped person's hand press (Kit Fenn's wound): an ash shaft standing out about 28 cm with
/// three grey fletchings. Returns its parts (despawn them to draw it).
///
/// [`CLUTCH`]: crate::build::humanoid::CLUTCH
pub fn spawn_bolt(world: &mut World, person: Entity) -> Vec<Entity> {
    let out = BOLT_OUT.normalize();
    let along = Quat::from_rotation_arc(Vec3::Y, out);
    let (shaft, buried) = (0.36_f32, 0.08_f32);
    let ash = StandardMaterial::hex(0x6e5434).with_roughness(0.7);
    let feather = StandardMaterial::hex(0x4e4a44).with_roughness(0.95);
    let blood = StandardMaterial::hex(0x4a0a08).with_roughness(0.35);
    let mut parts = vec![
        (
            Shape::Cylinder {
                radius: 0.0055,
                height: shaft,
                segments: 10,
            },
            ash,
            BOLT_WOUND + out * (shaft * 0.5 - buried),
            along,
        ),
        // Blood round where it went in.
        (
            Shape::Cylinder {
                radius: 0.03,
                height: 0.004,
                segments: 16,
            },
            blood,
            BOLT_WOUND + out * 0.012,
            along,
        ),
    ];
    for k in 0..3 {
        let turn = Quat::from_axis_angle(out, k as f32 * std::f32::consts::TAU / 3.0);
        let side = turn * along * Vec3::X;
        parts.push((
            Shape::Cuboid {
                size: [0.022, 0.07, 0.002],
            },
            feather,
            BOLT_WOUND + out * (shaft - buried - 0.045) + side * 0.011,
            turn * along,
        ));
    }
    let at = world
        .get::<GlobalTransform>(person)
        .map_or(DVec3::ZERO, |gt| gt.translation());
    parts
        .into_iter()
        .map(|(shape, material, offset, rotation)| {
            let t = Transform::from_translation(at);
            world
                .spawn((
                    t,
                    GlobalTransform::from(t),
                    MeshRenderer::new(shape, material),
                    BoneAttachment::new(person, "spine").with_offset(offset, rotation),
                ))
                .id()
        })
        .collect()
}

/// A linen bandage wound round `person`'s forearm (`side` 0 left, 1 right) where
/// [`BANDAGING`] binds it: eight turns overlapping along the middle of the forearm, each a
/// little slanted, with a spot of blood come through. Put it on at the clip's `bandage_tied`
/// event; returns its parts (despawn them to take it off).
///
/// [`BANDAGING`]: crate::build::humanoid::BANDAGING
pub fn spawn_bandage(world: &mut World, person: Entity, side: usize) -> Vec<Entity> {
    let s = crate::build::humanoid::skeleton();
    let bone = crate::build::humanoid::LOWER_ARM[side.min(1)];
    let hand = ["hand_l", "hand_r"][side.min(1)];
    let elbow = s.rest_model[s.bone(bone)].t;
    let wrist = s.rest_model[s.bone(hand)].t;
    let length = (wrist - elbow).length();
    let along = (wrist - elbow) / length.max(1e-4);
    // The bone's frame at rest (offsets are in it).
    let to_bone = s.rest_model[s.bone(bone)].r.inverse();
    let linen = StandardMaterial::hex(0xd8cfbd).with_roughness(0.92);
    let blood = StandardMaterial::hex(0x6a1a14).with_roughness(0.6);
    let side_of = along.any_orthonormal_vector();
    // Eight turns, each overlapping the last, round the middle of the forearm (narrowing toward
    // the wrist), slanted alternately as a wound bandage lies.
    let girth = |u: f32| 0.035 + (0.027 - 0.035) * u + 0.003;
    let mut parts = Vec::new();
    for k in 0..8 {
        let u = 0.41 + 0.03 * k as f32;
        let slant = Quat::from_axis_angle(side_of, if k % 2 == 0 { 0.1 } else { -0.08 });
        parts.push((
            Shape::Torus {
                radius: girth(u),
                tube: 0.007,
                segments: 28,
            },
            linen,
            to_bone * (along * length * u),
            to_bone * slant * Quat::from_rotation_arc(Vec3::Y, along),
        ));
    }
    // Blood come through on top, over the bite.
    let up = (Vec3::Y - along * along.y).normalize();
    let mid = 0.5;
    parts.push((
        Shape::Sphere {
            radius: 0.008,
            segments: 12,
        },
        blood,
        to_bone * (along * length * mid + up * (girth(mid) + 0.004)),
        Quat::IDENTITY,
    ));
    let at = world
        .get::<GlobalTransform>(person)
        .map_or(DVec3::ZERO, |gt| gt.translation());
    parts
        .into_iter()
        .map(|(shape, material, offset, rotation)| {
            let t = Transform::from_translation(at);
            world
                .spawn((
                    t,
                    GlobalTransform::from(t),
                    MeshRenderer::new(shape, material),
                    BoneAttachment::new(person, bone).with_offset(offset, rotation),
                ))
                .id()
        })
        .collect()
}

/// A splint bound to `person`'s shin (`side` 0 left, 1 right) where the `splint` clip binds
/// it: two sticks down either side of the leg from above the knee to over the ankle, tied
/// with three turns of linen. Put it on at the clip's `splint_set` event; returns its parts
/// (despawn them to take it off).
pub fn spawn_splint(world: &mut World, person: Entity, side: usize) -> Vec<Entity> {
    let s = crate::build::humanoid::skeleton();
    let bone = crate::build::humanoid::LOWER_LEG[side.min(1)];
    let foot = ["foot_l", "foot_r"][side.min(1)];
    let knee = s.rest_model[s.bone(bone)].t;
    let ankle = s.rest_model[s.bone(foot)].t;
    let length = (ankle - knee).length();
    let along = (ankle - knee) / length.max(1e-4);
    let to_bone = s.rest_model[s.bone(bone)].r.inverse();
    let out = (Vec3::X - along * along.x).normalize();
    let wood = StandardMaterial::hex(0x7a5c3a).with_roughness(0.9);
    let linen = StandardMaterial::hex(0xd8cfbd).with_roughness(0.92);
    let mut parts = Vec::new();
    // The sticks: from a hand above the knee to near the ankle, either side.
    let (from, to) = (-0.22, 0.85);
    for x in [-1.0, 1.0] {
        parts.push((
            Shape::Cylinder {
                radius: 0.011,
                height: length * (to - from),
                segments: 8,
            },
            wood,
            to_bone * (along * length * (from + to) * 0.5 + out * (0.058 * x)),
            to_bone * Quat::from_rotation_arc(Vec3::Y, along),
        ));
    }
    for u in [0.08, 0.42, 0.72] {
        parts.push((
            Shape::Torus {
                radius: 0.066 - 0.012 * u,
                tube: 0.008,
                segments: 28,
            },
            linen,
            to_bone * (along * length * u),
            to_bone * Quat::from_rotation_arc(Vec3::Y, along),
        ));
    }
    let at = world
        .get::<GlobalTransform>(person)
        .map_or(DVec3::ZERO, |gt| gt.translation());
    parts
        .into_iter()
        .map(|(shape, material, offset, rotation)| {
            let t = Transform::from_translation(at);
            world
                .spawn((
                    t,
                    GlobalTransform::from(t),
                    MeshRenderer::new(shape, material),
                    BoneAttachment::new(person, bone).with_offset(offset, rotation),
                ))
                .id()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The grips file's handles are the ones the items' meshes are built round.
    #[test]
    fn the_grips_file_matches_the_items() {
        let presets = GripPresets::builtin();
        let gs = [-GREATSWORD_HANDS - 0.08, 0.055];
        for (name, radius, extent) in [
            ("sword", SWORD_GRIP_RADIUS, [-0.065, 0.05]),
            ("greatsword", SWORD_GRIP_RADIUS, gs),
            ("shield", SHIELD_HANDLE_RADIUS, SHIELD_HANDLE),
            ("bow", BOW_GRIP_RADIUS, [-0.07, 0.07]),
        ] {
            let p = presets
                .0
                .get(name)
                .unwrap_or_else(|| panic!("no {name} grip"));
            assert_eq!(p.radius, radius, "{name}");
            assert!(
                (p.extent[0] - extent[0]).abs() < 1e-6 && (p.extent[1] - extent[1]).abs() < 1e-6,
                "{name}: {:?}",
                p.extent
            );
        }
        // And it reads back as it was written.
        assert_eq!(GripPresets::parse(&presets.to_json()).unwrap(), presets);
    }

    #[test]
    fn a_swords_pieces_say_who_holds_it() {
        let mut world = World::new();
        let person = world.spawn_empty().id();
        for parts in [
            spawn_sword(&mut world, person),
            spawn_greatsword(&mut world, person),
        ] {
            assert!(!parts.is_empty());
            for e in parts {
                assert_eq!(
                    world.get::<WeaponPiece>(e),
                    Some(&WeaponPiece { holder: person })
                );
            }
        }
    }
}
