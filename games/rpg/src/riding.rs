//! Horses in the world (the rules in `engine_rpg::horses`): the farm's cob by the farmhouse,
//! horses for sale in Halfbell's stalls, and yours where you left them. E on one buys it, or
//! gets you up; on its back the move keys ride it.
//!
//! * **Riding**: W goes (a trot; C for a walk), Shift held a canter, Shift twice a gallop while
//!   it is held; S reins in (and backs a step from a stand); the horse turns toward where the
//!   camera looks, A and D turn it too. A gallop spends its wind; blown, it won't gallop till
//!   it has the wind back. E gets you down (reined in first). The road's signposts work from
//!   the saddle, and the trip is a horse's pace.
//! * **The whistle** (H): your horse comes, from as far as it can hear (anywhere with Rider's
//!   bond), and stands by you.
//! * **Saddlebags**: while your horse is with you, what its bags carry adds to what you can.
//! * **Tack**: saddle, blanket, stirrups and bags on the horse's back, following its `body`
//!   bone, fitted to whatever skeleton the animation module gave it; bit rings at its mouth and
//!   reins from them to the rider's fists (over the withers to the pommel when nobody rides).
//!
//! The horse's body is the animation module's (`BodyRequest` horse, pony, fjord), moved by
//! its `Transform` here: its gaits come from how fast it goes. The rider leaves physics while
//! up (its capsule put back when down, as the vehicles do it), its root put on the seat as
//! the animation module's riding layer wants it (`RIDE_HIPS` under the seat, from the first
//! frame of the mount to the last of the dismount, the clips carrying the climb), and drives
//! that layer with `ride`, `ride_gait` and `ride_turn`. The stirrups hang where its feet are
//! kept (`STIRRUPS`).
//!
//! Sounds hear `AnimationTrigger`s on the rider (`mount`, `dismount`, `whistle`) and the
//! horse's own `AnimalCall`s (a nicker when it comes, a snort when blown, a whinny when
//! bought).

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::animation::{AnimationParams, AnimationTrigger, BodyRequest};
use engine::world::interact::{Interact, Interactable};
use engine::world::physics::{CharacterController, PhysicsQueries, QueryFilter};
use engine::world::{AnimalCall, MoveIntent};
use engine_anim::animator::Animator;
use engine_anim::attach::BoneAttachment;
use engine_anim::build::humanoid::{
    DISMOUNT_SECS, HIPS_HEIGHT, MOUNT_SECS, MOUNT_SIDE, RIDE_HIPS, STIRRUPS,
};
use engine_anim::xform::Xf;
use engine_movement::camera::PilotCamera;
use engine_movement::mover::Mover;
use engine_movement::player::PlayerControlled;
use engine_rpg::horses::{self, Gait, HorseDef, Steeds};
use engine_rpg::items::money_text;
use engine_rpg::skills::SkillUse;
use engine_rpg::{RpgRecords, Skills};

use crate::Phase;
use crate::flow::hero;
use crate::stage::Site;

/// The rider's hips over the saddle's seat (the seat's leather and the rider's seat), m.
const SEAT_UP: f32 = 0.11;
/// Getting up takes this long, and getting down this long, s (the animation module's clips).
const MOUNT_S: f32 = MOUNT_SECS;
const DISMOUNT_S: f32 = DISMOUNT_SECS;
/// The reins are taken up this far into the mount, and let go as the dismount starts.
const REINS_UP: f32 = 0.7;
/// Faster than this the rider must rein in to get down, m/s.
const DOWN_SPEED: f32 = 2.2;
/// Speeding up and slowing down, m/s² (and harder when reined in).
const ACCEL: f32 = 2.6;
const EASE_OFF: f32 = 3.2;
const REIN_IN: f32 = 6.5;
/// Backing up, m/s.
const BACK_UP: f32 = 0.7;
/// How fast it turns at each gait (stand, walk, trot, canter, gallop), rad/s.
const TURN: [f32; 5] = [1.3, 1.9, 1.6, 1.25, 0.95];
/// Shift twice within this, s: a gallop.
const DOUBLE_TAP: f32 = 0.38;
/// A horse called stops this far from the rider, m.
const COME_STOP: f64 = 3.2;
/// A horse called trots, or canters past this far, m.
const COME_CANTER: f64 = 25.0;
/// A step it can take up or down while going, m (more is a wall).
const STEP: f64 = 0.55;
/// How far the bags carry: checked this often, s.
const BAGS_EVERY: f32 = 0.5;

/// A horse in the world.
#[derive(Component, Debug, Clone)]
pub struct Horse {
    pub def: HorseDef,
    pub gait: Gait,
    /// Its speed along where it faces, m/s (negative backing).
    pub speed: f32,
    /// Which way it faces, radians about up (0: -Z).
    pub yaw: f32,
    /// Called: where to come to.
    pub coming: Option<DVec3>,
    /// The skeleton its tack was fitted to (the animation module may swap it for a file's),
    /// and the rider's size the stirrups were hung for.
    fitted: Option<FitKey>,
    /// The seat, in the `body` bone's frame, and that bone's index.
    seat: Option<(usize, Vec3)>,
    /// Seconds without getting nearer while called.
    stuck_s: f32,
    last_gap: f64,
}

/// One piece of a horse's tack (top level, placed by its `BoneAttachment`).
#[derive(Component, Debug, Clone, Copy)]
pub struct Tack {
    pub horse: Entity,
}

/// What tack is fitted for: the skeleton (its address) and the rider's size (cm).
type FitKey = (usize, i32);

/// A rein (left 0, right 1): from the bit to the rider's fist, or over the withers to the
/// pommel when nobody rides; placed each frame.
#[derive(Component, Debug, Clone, Copy)]
pub struct Rein {
    pub horse: Entity,
    pub side: usize,
}

/// Where the bit is at the mouth, in the horse's `head` bone's frame for a 1.6 m horse (the
/// animation module's riders example), left then right.
fn bit_offset(side: usize, withers: f32) -> Vec3 {
    let x = if side == 0 { -0.07 } else { 0.07 };
    Vec3::new(x, -0.45, -0.15) * withers / 1.6
}

/// The rider's size against the 1.8 m body the riding layer was made for.
fn rider_scale(world: &World, h: Entity) -> f32 {
    world
        .get::<Animator>(h)
        .and_then(|a| {
            let i = a.skeleton.index_of("hips")?;
            Some(a.skeleton.rest_model[i].t.y / HIPS_HEIGHT)
        })
        .filter(|k| k.is_finite() && *k > 0.3)
        .unwrap_or(1.0)
}

/// The player is up on `horse`.
#[derive(Component, Debug, Clone)]
pub struct Mounted {
    pub horse: Entity,
    /// The capsule, put back when down.
    controller: Option<CharacterController>,
    /// The boom before getting up.
    boom: f32,
    /// Seconds into getting up (to [`MOUNT_S`]).
    up_s: f32,
    /// Getting down: seconds left, and where to.
    down: Option<(f32, DVec3)>,
    /// A walk asked for (C).
    walking: bool,
    /// Seconds since Shift was last let go, and the gallop it set.
    tap_s: f32,
    galloping: bool,
    /// The ride's lean and gait as the body is shown them (eased).
    lean: f32,
    shown_gait: f32,
}

/// Where the saddlebags last were.
#[derive(Resource, Default)]
struct BagsClock(f32);

/// The ridden horse turns toward where the camera looks (off: the keys alone turn it, for a
/// tour's camera looking at the horse from aside).
#[derive(Resource, Debug, Clone, Copy)]
pub struct CameraSteers(pub bool);

impl Default for CameraSteers {
    fn default() -> Self {
        Self(true)
    }
}

fn tell(world: &mut World, icon: &str, title: &str, text: &str) {
    if world.contains_resource::<engine_ui::Theme>() {
        engine_ui::toast::notify(
            world,
            engine_ui::toast::ToastKind::Info,
            icon,
            title,
            text,
            2.8,
        );
    }
}

fn trigger(world: &mut World, e: Entity, name: &str) {
    world.write_message(AnimationTrigger {
        entity: e,
        name: name.into(),
    });
}

fn call(world: &mut World, horse: Entity, what: &str, urgency: f32) {
    let Some(at) = world.get::<Transform>(horse).map(|t| t.translation) else {
        return;
    };
    world.write_message(AnimalCall {
        entity: horse,
        position: at + DVec3::Y * 1.5,
        species: "horse".into(),
        call: what.into(),
        urgency,
    });
}

/// Ahead for a horse facing `yaw`.
pub fn ahead(yaw: f32) -> Vec3 {
    Vec3::new(-yaw.sin(), 0.0, -yaw.cos())
}

fn yaw_of(dir: Vec3) -> f32 {
    (-dir.x).atan2(-dir.z)
}

fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

// --- Where horses stand ---------------------------------------------------------------------

/// Where `def` stands when nobody has it out: its stall at the stable that sells it, or its
/// home (the farm's cob by the farmhouse wall); feet and facing.
pub fn home_of(world: &World, def: &HorseDef) -> Option<(DVec3, f32)> {
    let site = *world.get_resource::<Site>()?;
    if def.sold_at == crate::halfbell::STABLE {
        let (x, z) = crate::halfbell::stall(def.stall);
        // Tied facing out of the stall, shown to buyers.
        return Some((
            site.at(crate::halfbell::HALFBELL + DVec3::new(x, 0.0, z)),
            0.0,
        ));
    }
    if def.home == "farm" {
        // Tied by the farmhouse's east end, looking down the yard (east).
        return Some((site.at(DVec3::new(-1.7, 0.0, -3.4)), -FRAC_PI_2 * 0.8));
    }
    None
}

/// The ground under `p` for a horse: what physics has there (a floor, a bridge), else the land.
fn ground_at(world: &World, p: DVec3, skip: &[Entity]) -> Option<f64> {
    let land = world
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.0.height(p + DVec3::Y * 1.0));
    let hit = world.get_resource::<PhysicsQueries>().and_then(|q| {
        let filter = QueryFilter {
            exclude: skip.to_vec(),
            ..Default::default()
        };
        q.0.raycast(p + DVec3::Y * 1.1, Vec3::NEG_Y, 3.0, &filter)
            .filter(|h| h.normal.y > 0.55)
            .map(|h| h.point.y)
    });
    match (land, hit) {
        (Some(l), Some(h)) => Some(l.max(h)),
        (l, h) => l.or(h),
    }
}

/// Puts up the horses there should be (`Update`): those for sale not yet sold, in their
/// stalls; lent ones at home; yours where you left them. Once each, as the places stand.
fn keep_horses(world: &mut World) {
    if world.get_resource::<Site>().is_none() || !world.contains_resource::<RpgRecords>() {
        return;
    }
    let defs: Vec<HorseDef> = world
        .resource::<RpgRecords>()
        .horses
        .values()
        .cloned()
        .collect();
    let have: Vec<String> = {
        let mut q = world.query::<&Horse>();
        q.iter(world).map(|h| h.def.id.clone()).collect()
    };
    let steeds = hero(world)
        .and_then(|h| world.get::<Steeds>(h).cloned())
        .unwrap_or_default();
    for def in defs {
        if have.contains(&def.id) {
            continue;
        }
        let left = steeds.get(&def.id).and_then(|s| s.at.map(|a| (a, s.yaw)));
        let (feet, yaw) = match left {
            Some((a, yaw)) => (DVec3::from_array(a), yaw),
            None => match home_of(world, &def) {
                Some(x) => x,
                None => continue,
            },
        };
        spawn(world, &def, feet, yaw);
    }
}

/// A horse of `def` standing at `feet` facing `yaw`.
pub fn spawn(world: &mut World, def: &HorseDef, feet: DVec3, yaw: f32) -> Entity {
    let y = ground_at(world, feet, &[]).unwrap_or(feet.y);
    let at = DVec3::new(feet.x, y, feet.z);
    let rot = Quat::from_rotation_y(yaw);
    let mut body = BodyRequest::new(def.body.clone()).with_seed(def.seed);
    body.height = Some(def.withers);
    world
        .spawn((
            Name::new(def.name.clone()),
            Transform::from_translation(at).with_rotation(rot),
            body,
            Horse {
                def: def.clone(),
                gait: Gait::Stand,
                speed: 0.0,
                yaw,
                coming: None,
                fitted: None,
                seat: None,
                stuck_s: 0.0,
                last_gap: f64::MAX,
            },
            Interactable::new("Ride").reach(2.6),
        ))
        .id()
}

// --- Tack -----------------------------------------------------------------------------------

fn leather() -> StandardMaterial {
    StandardMaterial::hex(0x4a2c1a).with_roughness(0.62)
}

fn wool() -> StandardMaterial {
    StandardMaterial::hex(0x6b2622).with_roughness(0.95)
}

fn iron() -> StandardMaterial {
    StandardMaterial::hex(0x3c3a38)
        .with_metallic(0.85)
        .with_roughness(0.4)
}

/// Fits tack to horses whose skeleton is new to it (`Update`): the pieces are placed round the
/// barrel in the horse's model space (its back from the withers' height, its barrel from the
/// `body` bone), then held to the `body` bone.
fn tack_horses(world: &mut World) {
    let size = hero(world).map_or(1.0, |h| rider_scale(world, h));
    let cm = (size * 100.0).round() as i32;
    let todo: Vec<(Entity, FitKey, Xf, Vec3, f32)> = {
        let mut q = world.query::<(Entity, &Horse, &Animator)>();
        q.iter(world)
            .filter_map(|(e, h, a)| {
                let key = (std::sync::Arc::as_ptr(&a.skeleton) as usize, cm);
                if h.fitted == Some(key) {
                    return None;
                }
                let body = a.skeleton.index_of("body")?;
                let neck = a
                    .skeleton
                    .index_of("neck_1")
                    .map_or(Vec3::new(0.0, 1.45, -0.85), |n| a.skeleton.rest_model[n].t);
                Some((e, key, a.skeleton.rest_model[body], neck, h.def.withers))
            })
            .collect()
    };
    for (horse, key, body, neck, withers) in todo {
        // Clear the old fit.
        let old: Vec<Entity> = {
            let mut q = world.query::<(Entity, Option<&Tack>, Option<&Rein>)>();
            q.iter(world)
                .filter(|(_, t, r)| {
                    t.is_some_and(|t| t.horse == horse) || r.is_some_and(|r| r.horse == horse)
                })
                .map(|(e, ..)| e)
                .collect()
        };
        for e in old {
            world.despawn(e);
        }
        let k = withers / 1.6;
        let top = withers * 0.955;
        let z = body.t.z + (neck.z - body.t.z) * 0.42;
        let r = (top - body.t.y).clamp(0.22 * k, 0.4 * k);
        let cy = top - r;
        let inv = body.inverse();
        let mut pieces: Vec<(&str, Vec3, Quat, Shape, StandardMaterial)> = Vec::new();
        // Round the barrel at angle a from the top (+ toward +x), radius out, at z.
        let round = |a: f32, out: f32, z: f32| -> (Vec3, Quat) {
            (
                Vec3::new((r + out) * a.sin(), cy + (r + out) * a.cos(), z),
                Quat::from_rotation_z(-a),
            )
        };
        // The blanket: down the flanks in seven strips.
        let n = 7;
        let span = 1.25f32;
        for i in 0..n {
            let a = -span + 2.0 * span * (i as f32 + 0.5) / n as f32;
            let (p, q) = round(a, 0.012, z + 0.03 * k);
            pieces.push((
                "saddle blanket",
                p,
                q,
                Shape::RoundedCuboid {
                    size: [2.0 * span * r / n as f32 + 0.012, 0.018, 0.74 * k],
                    radius: 0.006,
                    segments: 1,
                },
                wool(),
            ));
        }
        // The saddle: a seat round the top, its pommel before and cantle behind.
        for i in 0..5 {
            let a = -0.62 + 1.24 * (i as f32 + 0.5) / 5.0;
            let (p, q) = round(a, 0.045, z);
            pieces.push((
                "saddle",
                p,
                q,
                Shape::RoundedCuboid {
                    size: [1.24 * r / 5.0 + 0.02, 0.05, 0.5 * k],
                    radius: 0.014,
                    segments: 2,
                },
                leather(),
            ));
        }
        let (pommel, _) = round(0.0, 0.1, z - 0.24 * k);
        pieces.push((
            "saddle pommel",
            pommel,
            Quat::from_rotation_x(-0.35),
            Shape::RoundedCuboid {
                size: [0.2 * k, 0.1, 0.07],
                radius: 0.03,
                segments: 2,
            },
            leather(),
        ));
        let (cantle, _) = round(0.0, 0.11, z + 0.26 * k);
        pieces.push((
            "saddle cantle",
            cantle,
            Quat::from_rotation_x(0.4),
            Shape::RoundedCuboid {
                size: [0.3 * k, 0.12, 0.05],
                radius: 0.024,
                segments: 2,
            },
            leather(),
        ));
        // Stirrups on their leathers, down each side: the irons where the riding layer keeps
        // the rider's ankles (`STIRRUPS` under the seat, for this rider's size), their treads
        // under the soles.
        let seat_y = top + 0.045 + 0.025 + SEAT_UP;
        for side in [-1.0f32, 1.0] {
            let a = 1.05 * side;
            let ankle = STIRRUPS[usize::from(side > 0.0)] - RIDE_HIPS;
            let ring = Vec3::new(
                ankle.x * size,
                seat_y + ankle.y * size - 0.06 + 0.055,
                z + ankle.z * size,
            );
            let (hang, _) = round(a, 0.03, ring.z);
            let foot = ring + Vec3::Y * 0.04;
            let mid = (hang + foot) * 0.5;
            let len = hang.distance(foot);
            pieces.push((
                "stirrup leather",
                mid,
                Quat::from_rotation_z((foot.x - hang.x).atan2(hang.y - foot.y)),
                Shape::Cuboid {
                    size: [0.006, len, 0.035],
                },
                leather(),
            ));
            pieces.push((
                "stirrup",
                ring,
                Quat::from_rotation_z(FRAC_PI_2) * Quat::from_rotation_x(FRAC_PI_2),
                Shape::Torus {
                    radius: 0.055,
                    tube: 0.008,
                    segments: 12,
                },
                iron(),
            ));
            // A saddlebag behind the saddle, hung on the flank.
            let (bag, q) = round(1.0 * side, 0.08, z + 0.5 * k);
            pieces.push((
                "saddlebag",
                bag,
                q,
                Shape::RoundedCuboid {
                    size: [0.3 * k, 0.12, 0.26 * k],
                    radius: 0.035,
                    segments: 2,
                },
                leather(),
            ));
        }
        // The girth under the barrel.
        let (girth, gq) = round(PI, 0.008, z - 0.1 * k);
        pieces.push((
            "girth",
            girth,
            gq,
            Shape::Cuboid {
                size: [0.32 * k, 0.012, 0.07],
            },
            leather(),
        ));
        let mut queue = bevy_ecs::world::CommandQueue::default();
        {
            let mut c = Commands::new(&mut queue, world);
            for (name, p, q, shape, m) in pieces {
                let offset = inv.transform_point(p);
                let rot = inv.r * q;
                c.spawn((
                    Name::new(name),
                    Transform::default(),
                    MeshRenderer::new(shape, m),
                    BoneAttachment::new(horse, "body").with_offset(offset, rot),
                    Tack { horse },
                ));
            }
        }
        // The bit's rings at the corners of the mouth, and the reins (placed each frame).
        if let Some(bone) = world
            .get::<Animator>(horse)
            .and_then(|a| a.skeleton.index_of("head"))
            .is_some()
            .then_some("head")
        {
            let mut c = Commands::new(&mut queue, world);
            for side in 0..2 {
                c.spawn((
                    Name::new("bit ring"),
                    Transform::default(),
                    MeshRenderer::new(
                        Shape::Torus {
                            radius: 0.032,
                            tube: 0.006,
                            segments: 12,
                        },
                        iron(),
                    ),
                    BoneAttachment::new(horse, bone)
                        .with_offset(bit_offset(side, withers), Quat::from_rotation_z(FRAC_PI_2)),
                    Tack { horse },
                ));
                c.spawn((
                    Name::new("rein"),
                    Transform::from_translation(DVec3::new(0.0, -100.0, 0.0)),
                    MeshRenderer::new(
                        Shape::Cylinder {
                            radius: 0.5,
                            height: 1.0,
                            segments: 6,
                        },
                        leather(),
                    ),
                    Rein { horse, side },
                ));
            }
        }
        queue.apply(world);
        let seat = Vec3::new(0.0, seat_y, z);
        let bone = world
            .get::<Animator>(horse)
            .and_then(|a| a.skeleton.index_of("body"))
            .unwrap_or(0);
        if let Some(mut h) = world.get_mut::<Horse>(horse) {
            h.fitted = Some(key);
            h.seat = Some((bone, inv.transform_point(seat)));
        }
    }
}

/// The seat on `horse` in the world now (its transform as set this frame, its `body` bone as
/// posed last frame), or over its middle at the withers' height before its body is built.
fn seat_of(world: &World, horse: Entity) -> Option<DVec3> {
    let t = world.get::<Transform>(horse)?;
    let h = world.get::<Horse>(horse)?;
    let local = match (h.seat, world.get::<Animator>(horse)) {
        (Some((bone, off)), Some(a)) if bone < a.model.len() => a.model[bone].transform_point(off),
        _ => Vec3::new(
            0.0,
            h.def.withers + SEAT_UP + 0.07,
            -0.25 * h.def.withers / 1.6,
        ),
    };
    Some(t.translation + (t.rotation * (local * t.scale)).as_dvec3())
}

// --- Up and down ----------------------------------------------------------------------------

/// The hero gets up on `horse`.
pub fn mount(world: &mut World, h: Entity, horse: Entity) {
    get_up(world, h, horse, true);
}

/// Up on `horse`: with the mount clip (`climb`), or already astride (a tour, a load).
fn get_up(world: &mut World, h: Entity, horse: Entity, climb: bool) {
    if world.get::<Mounted>(h).is_some() {
        return;
    }
    let Some(id) = world.get::<Horse>(horse).map(|x| x.def.id.clone()) else {
        return;
    };
    let lent = world
        .get::<Horse>(horse)
        .is_some_and(|x| !x.def.lent_by.is_empty());
    horses::give(world, h, &id, lent);
    if let Some(mut s) = world.get_mut::<Steeds>(h) {
        s.riding = Some(id);
    }
    let controller = world.get::<CharacterController>(h).copied();
    let mut e = world.entity_mut(h);
    e.remove::<CharacterController>();
    e.remove::<PlayerControlled>();
    if let Some(mut m) = e.get_mut::<Mover>() {
        m.disabled = true;
        m.reset_motion();
    }
    if let Some(mut i) = e.get_mut::<MoveIntent>() {
        *i = MoveIntent::default();
    }
    let boom = world.resource::<crate::view::View>().boom;
    crate::view::third_person(world);
    crate::view::ease_to(world, boom.max(4.8));
    world.entity_mut(h).insert(Mounted {
        horse,
        controller,
        boom,
        up_s: if climb { 0.0 } else { MOUNT_S },
        down: None,
        walking: false,
        tap_s: 9.0,
        galloping: false,
        lean: 0.0,
        shown_gait: 0.0,
    });
    if let Some(mut i) = world.get_mut::<Interactable>(horse) {
        i.verb = "Get down".into();
    }
    if climb {
        trigger(world, h, "mount");
    }
    // On the seat from the mount's first frame, astride.
    seat_params(world, h, 1.0, 0.0, 0.0);
    sit(world, h, horse);
}

/// Down on the horse's left, on the ground there (or the right if the left is blocked).
fn down_point(world: &World, horse: Entity, h: Entity) -> DVec3 {
    let Some(t) = world.get::<Transform>(horse) else {
        return DVec3::ZERO;
    };
    let fwd = t.rotation * Vec3::NEG_Z;
    let left = Vec3::Y.cross(fwd).normalize_or(Vec3::NEG_X);
    let skip = [horse, h];
    let physics = world.get_resource::<PhysicsQueries>();
    for side in [1.0f32, -1.0] {
        let dir = left * side;
        let from = t.translation + DVec3::Y * 1.0;
        let blocked = physics.is_some_and(|q| {
            q.0.raycast(
                from,
                dir,
                1.3,
                &QueryFilter {
                    exclude: skip.to_vec(),
                    ..Default::default()
                },
            )
            .is_some()
        });
        if !blocked {
            // Where the dismount clip lands the rider: `MOUNT_SIDE` (for the rider's size)
            // beside the seat.
            let seat = seat_of(world, horse).unwrap_or(t.translation);
            let p = seat + (dir * MOUNT_SIDE * rider_scale(world, h)).as_dvec3();
            let y = ground_at(world, p, &skip).unwrap_or(t.translation.y);
            return DVec3::new(p.x, y, p.z);
        }
    }
    t.translation
}

/// Starts getting down from the horse.
pub fn dismount(world: &mut World, h: Entity) {
    let Some(m) = world.get::<Mounted>(h).cloned() else {
        return;
    };
    if m.down.is_some() {
        return;
    }
    let to = down_point(world, m.horse, h);
    if let Some(mut mm) = world.get_mut::<Mounted>(h) {
        mm.down = Some((DISMOUNT_S, to));
    }
    trigger(world, h, "dismount");
}

/// Down at `feet`: the capsule and the keys back, the horse left standing.
fn land(world: &mut World, h: Entity, feet: DVec3) {
    let Some(m) = world.get::<Mounted>(h).cloned() else {
        return;
    };
    let dir = world
        .get::<Horse>(m.horse)
        .map_or(Vec3::NEG_Z, |x| ahead(x.yaw));
    let mut e = world.entity_mut(h);
    e.remove::<Mounted>();
    if let Some(c) = m.controller {
        e.insert(c);
    }
    e.insert(PlayerControlled::default());
    if let Some(mut mv) = e.get_mut::<Mover>() {
        mv.disabled = false;
    }
    seat_params(world, h, 0.0, 0.0, 0.0);
    crate::flow::place_hero(world, h, feet, dir);
    crate::view::ease_to(world, m.boom);
    if let Some(mut i) = world.get_mut::<Interactable>(m.horse) {
        i.verb = "Ride".into();
    }
    if let Some(mut x) = world.get_mut::<Horse>(m.horse) {
        x.gait = Gait::Stand;
        x.speed = 0.0;
    }
    remember(world, h);
    if let Some(mut s) = world.get_mut::<Steeds>(h) {
        s.riding = None;
    }
}

/// The rider's pose asked of the animation module's riding layer: astride (`ride`), the gait
/// 0..4 and the lean into the turn (−1 left to 1 right).
fn seat_params(world: &mut World, h: Entity, on: f32, gait: f32, lean: f32) {
    if on > 0.0 && world.get::<AnimationParams>(h).is_none() {
        world.entity_mut(h).insert(AnimationParams::default());
    }
    if let Some(mut p) = world.get_mut::<AnimationParams>(h) {
        for (k, v) in [("ride", on), ("ride_gait", gait), ("ride_turn", lean)] {
            if p.get(k) != v {
                p.set(k, v);
            }
        }
    }
}

/// Where each of the player's horses is, kept on them (for saves and the next load).
fn remember(world: &mut World, h: Entity) {
    let at: Vec<(String, [f64; 3], f32)> = {
        let mut q = world.query::<(&Horse, &Transform)>();
        q.iter(world)
            .map(|(x, t)| (x.def.id.clone(), t.translation.to_array(), x.yaw))
            .collect()
    };
    if let Some(mut s) = world.get_mut::<Steeds>(h) {
        for (id, p, yaw) in at {
            if let Some(st) = s.get_mut(&id) {
                st.at = Some(p);
                st.yaw = yaw;
            }
        }
    }
}

// --- Riding ---------------------------------------------------------------------------------

/// What the keys ask of the horse this frame.
struct Ask {
    gait: Gait,
    rein: bool,
    back: bool,
    turn: f32,
    steer_to: Option<f32>,
}

fn keys_ask(world: &mut World, h: Entity, dt: f32) -> Ask {
    let (axis, shift, shift_tap, c) = {
        let a = world.get_resource::<engine::input::ActionState>();
        let k = world.get_resource::<ButtonInput<KeyCode>>();
        (
            a.map_or(Vec2::ZERO, |a| a.axis("move")),
            a.is_some_and(|a| a.pressed("sprint")),
            a.is_some_and(|a| a.just_pressed("sprint")),
            k.is_some_and(|k| k.just_pressed(KeyCode::C)),
        )
    };
    let cam = if world.get_resource::<CameraSteers>().is_none_or(|c| c.0) {
        let mut q = world.query::<&PilotCamera>();
        q.iter(world).next().map(|p| p.yaw)
    } else {
        None
    };
    let Some(mut m) = world.get_mut::<Mounted>(h) else {
        return Ask {
            gait: Gait::Stand,
            rein: false,
            back: false,
            turn: 0.0,
            steer_to: None,
        };
    };
    if c {
        m.walking = !m.walking;
    }
    if shift_tap {
        m.galloping = m.tap_s < DOUBLE_TAP;
    }
    if shift {
        m.tap_s = 0.0;
    } else {
        m.tap_s += dt;
        m.galloping = false;
    }
    let going = axis.y > 0.3;
    let gait = if !going {
        Gait::Stand
    } else if shift && m.galloping {
        Gait::Gallop
    } else if shift {
        Gait::Canter
    } else if m.walking {
        Gait::Walk
    } else {
        Gait::Trot
    };
    Ask {
        gait,
        rein: axis.y < -0.3,
        back: axis.y < -0.3,
        turn: -axis.x,
        steer_to: going.then_some(cam).flatten(),
    }
}

/// The ridden horse goes where the keys ask, and carries its rider (`Update`).
fn ride(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let Some(m) = world.get::<Mounted>(h).cloned() else {
        return;
    };
    if world.get::<Horse>(m.horse).is_none() {
        // The horse went (a load): down where the rider is.
        let at = world
            .get::<Transform>(h)
            .map_or(DVec3::ZERO, |t| t.translation);
        land(world, h, at - DVec3::Y * 1.2);
        return;
    }
    let dt = world.resource::<Time>().delta_secs().clamp(0.0, 0.1);
    let playing = *world.resource::<Phase>() == Phase::Play && !crate::flow::menu_open(world);
    // Getting down.
    if let Some((left, to)) = m.down {
        let left = left - dt;
        if left <= 0.0 {
            land(world, h, to);
            return;
        }
        if let Some(mut mm) = world.get_mut::<Mounted>(h) {
            mm.down = Some((left, to));
        }
        // On the seat till the clip has brought the rider down beside it.
        seat_params(world, h, 0.0, 0.0, 0.0);
        sit(world, h, m.horse);
        return;
    }
    // The rider moved by something else (a trip, a tour, a load): the horse goes with them.
    let seat_was = seat_of(world, m.horse);
    let hero_at = world.get::<Transform>(h).map(|t| t.translation);
    if m.up_s >= MOUNT_S
        && let (Some(seat), Some(at)) = (seat_was, hero_at)
        && seat.distance(at) > 6.0
    {
        let yaw = world
            .get::<Mover>(h)
            .map(|mv| yaw_of(mv.facing))
            .unwrap_or(0.0);
        let y = ground_at(world, at, &[m.horse, h]).unwrap_or(at.y - 1.6);
        if let Some(mut t) = world.get_mut::<Transform>(m.horse) {
            t.translation = DVec3::new(at.x, y, at.z);
            t.rotation = Quat::from_rotation_y(yaw);
        }
        if let Some(mut x) = world.get_mut::<Horse>(m.horse) {
            x.yaw = yaw;
            x.speed = 0.0;
        }
    }
    let ask = if playing && m.up_s >= MOUNT_S {
        keys_ask(world, h, dt)
    } else {
        Ask {
            gait: Gait::Stand,
            rein: false,
            back: false,
            turn: 0.0,
            steer_to: None,
        }
    };
    let riding = world.get::<Skills>(h).map_or(0, |s| s.level("riding"));
    let (moved, gait, lean) = drive(world, m.horse, h, &ask, riding, dt);
    // Wind and the skill.
    let mut blown_now = false;
    let mut xp = 0.0;
    if let Some(def) = world.get::<Horse>(m.horse).map(|x| x.def.clone())
        && let Some(mut s) = world.get_mut::<Steeds>(h)
        && let Some(st) = s.get_mut(&def.id)
    {
        let was = st.blown;
        let kept = horses::breathe(st, &def, gait, dt);
        blown_now = st.blown && !was;
        xp = horses::riding_xp(st, kept, moved);
    }
    if blown_now {
        call(world, m.horse, "snort", 0.7);
        let name = world
            .get::<Horse>(m.horse)
            .map(|x| x.def.name.clone())
            .unwrap_or_default();
        tell(
            world,
            "horse",
            &format!("{name} is blown"),
            "No more galloping till the wind is back.",
        );
    }
    if xp > 0.0 {
        world.write_message(SkillUse::new(h, "riding", xp));
    }
    // The rider on the seat.
    let mut mm = world.get::<Mounted>(h).cloned().unwrap();
    mm.up_s = (mm.up_s + dt).min(MOUNT_S);
    let k = 1.0 - (-dt / 0.25).exp();
    mm.shown_gait += (gait.index() as f32 - mm.shown_gait) * k;
    mm.lean += (lean - mm.lean) * k;
    let (shown, lean_shown) = (mm.shown_gait, mm.lean);
    world.entity_mut(h).insert(mm);
    seat_params(world, h, 1.0, shown, lean_shown);
    sit(world, h, m.horse);
}

/// Moves the horse `dt` as `ask` says (or as it is going); returns how far it went, its gait
/// and the rider's lean into the turn.
fn drive(
    world: &mut World,
    horse: Entity,
    rider: Entity,
    ask: &Ask,
    riding: u32,
    dt: f32,
) -> (f32, Gait, f32) {
    let Some(mut x) = world.get::<Horse>(horse).cloned() else {
        return (0.0, Gait::Stand, 0.0);
    };
    let Some(t) = world.get::<Transform>(horse).copied() else {
        return (0.0, Gait::Stand, 0.0);
    };
    // A blown horse keeps to a canter.
    let blown = hero(world)
        .and_then(|h| world.get::<Steeds>(h))
        .and_then(|s| s.get(&x.def.id))
        .is_some_and(|s| s.blown);
    let mut want_gait = ask.gait;
    if blown && want_gait == Gait::Gallop {
        want_gait = Gait::Canter;
    }
    let want = if ask.back && x.speed.abs() < 0.3 {
        -BACK_UP
    } else {
        horses::speed(&x.def, want_gait, riding)
    };
    let rate = if ask.rein {
        REIN_IN
    } else if want > x.speed {
        ACCEL
    } else {
        EASE_OFF
    };
    x.speed += (want - x.speed).clamp(-rate * dt, rate * dt);
    // The gait it is in, by its speed (the body's gaits do the same).
    let g = &x.def.gaits;
    x.gait = if x.speed.abs() < 0.15 {
        Gait::Stand
    } else if x.speed < (g[0] + g[1]) * 0.5 {
        Gait::Walk
    } else if x.speed < (g[1] + g[2]) * 0.5 {
        Gait::Trot
    } else if x.speed < (g[2] + g[3]) * 0.5 {
        Gait::Canter
    } else {
        Gait::Gallop
    };
    // Turning: toward where the camera looks while going, and the keys.
    let rate = TURN[x.gait.index()];
    let mut turn = ask.turn * rate;
    if let Some(cam) = ask.steer_to {
        let off = wrap(cam - x.yaw);
        turn += (off * 2.5).clamp(-rate, rate);
    }
    let turn = turn.clamp(-rate * 1.2, rate * 1.2);
    x.yaw = wrap(x.yaw + turn * dt);
    let lean = (-turn / rate.max(0.1) * (x.speed / 6.0).min(1.0)).clamp(-1.0, 1.0);
    // Ahead, unless something stands in the way.
    let fwd = ahead(x.yaw);
    let step = x.speed * dt;
    let mut to = t.translation + (fwd * step).as_dvec3();
    let skip = [horse, rider];
    if step.abs() > 1e-4 {
        let dir = fwd * step.signum();
        let reach = step.abs() + 1.25 * x.def.withers / 1.6;
        let physics = world.get_resource::<PhysicsQueries>().map(|q| q.0.clone());
        let filter = QueryFilter {
            exclude: skip.to_vec(),
            ..Default::default()
        };
        let wall = physics.as_ref().and_then(|q| {
            [0.55f64, 1.2]
                .into_iter()
                .filter_map(|hgt| {
                    q.raycast(t.translation + DVec3::Y * hgt, dir, reach, &filter)
                        .filter(|hit| hit.normal.y.abs() < 0.6)
                })
                .min_by(|a, b| a.distance.total_cmp(&b.distance))
        });
        if let Some(hit) = wall {
            // Along the wall, not into it.
            let n = Vec3::new(hit.normal.x, 0.0, hit.normal.z).normalize_or_zero();
            let slide = (fwd * step) - n * (fwd * step).dot(n).min(0.0);
            to = t.translation + (slide * 0.6).as_dvec3();
            if hit.distance < 0.9 * x.def.withers / 1.6 {
                x.speed *= 0.5;
            }
        }
    }
    let y = ground_at(world, to, &skip).unwrap_or(t.translation.y);
    if (y - t.translation.y).abs() > STEP {
        // A drop or a step too big: it stops at the edge.
        to = t.translation;
        x.speed = 0.0;
    } else {
        to.y = y;
    }
    let moved = t.translation.distance(to) as f32;
    // Pitched to the ground fore and aft.
    let len = 1.0 * x.def.withers as f64 / 1.6;
    let fore = ground_at(world, to + (fwd * len as f32).as_dvec3(), &skip).unwrap_or(to.y);
    let aft = ground_at(world, to - (fwd * len as f32).as_dvec3(), &skip).unwrap_or(to.y);
    let pitch = ((fore - aft) / (2.0 * len)).atan() as f32;
    let rot = Quat::from_rotation_y(x.yaw) * Quat::from_rotation_x(pitch.clamp(-0.35, 0.35));
    if let Some(mut tt) = world.get_mut::<Transform>(horse) {
        tt.translation = to;
        tt.rotation = rot;
    }
    let gait = x.gait;
    world.entity_mut(horse).insert(x);
    (moved, gait, lean)
}

/// The rider on the horse's seat, facing as the horse faces: the root `RIDE_HIPS` (for the
/// rider's size) under the seat, as the riding layer wants it from the first frame of the
/// mount to the last of the dismount (the clips carry the climb up and down).
fn sit(world: &mut World, h: Entity, horse: Entity) {
    let Some(seat) = seat_of(world, horse) else {
        return;
    };
    let yaw = world.get::<Horse>(horse).map_or(0.0, |x| x.yaw);
    let face = Quat::from_rotation_y(yaw);
    let on = seat - (face * RIDE_HIPS * rider_scale(world, h)).as_dvec3();
    if let Some(mut m) = world.get_mut::<Mover>(h) {
        m.facing = ahead(yaw);
    }
    if let Some(mut t) = world.get_mut::<Transform>(h) {
        t.translation = on;
        t.rotation = face;
    }
}

/// Where a bone of `e`'s pose (as it stood last frame) is in the world, `off` in its frame.
fn bone_at(world: &World, e: Entity, bone: &str, off: Vec3) -> Option<DVec3> {
    let t = world.get::<Transform>(e)?;
    let a = world.get::<Animator>(e)?;
    let m = a.model.get(a.skeleton.index_of(bone)?)?;
    Some(t.translation + (t.rotation * (m.transform_point(off) * t.scale)).as_dvec3())
}

/// The reins each frame (`Update`): from the bit's rings to the rider's fists once they are
/// taken up in the mount, till the dismount starts; out of sight on a horse nobody rides
/// (the bit's rings stay).
fn reins(world: &mut World) {
    let held: Option<(Entity, Entity)> = hero(world).and_then(|h| {
        let m = world.get::<Mounted>(h)?;
        (m.down.is_none() && m.up_s >= REINS_UP).then_some((h, m.horse))
    });
    let todo: Vec<(Entity, Entity, usize)> = world
        .query::<(Entity, &Rein)>()
        .iter(world)
        .map(|(e, r)| (e, r.horse, r.side))
        .collect();
    for (e, horse, side) in todo {
        let withers = world.get::<Horse>(horse).map_or(1.6, |x| x.def.withers);
        let ends = held
            .filter(|(_, ridden)| *ridden == horse)
            .and_then(|(h, _)| {
                let fist = bone_at(world, h, ["hand_l", "hand_r"][side], Vec3::ZERO)?;
                let bit = bone_at(world, horse, "head", bit_offset(side, withers))?;
                Some((fist, bit))
            });
        let Some(mut t) = world.get_mut::<Transform>(e) else {
            continue;
        };
        match ends {
            Some((a, b)) => {
                let d = (b - a).as_vec3();
                t.translation = (a + b) * 0.5;
                t.rotation = Quat::from_rotation_arc(Vec3::Y, d.normalize_or(Vec3::Y));
                t.scale = Vec3::new(0.016, d.length().max(0.01), 0.016);
            }
            None => {
                t.translation = DVec3::new(0.0, -100.0, 0.0);
                t.scale = Vec3::splat(0.01);
            }
        }
    }
}

/// Horses nobody rides: called ones come, the rest ease to a stand (`Update`).
fn idle(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs().clamp(0.0, 0.1);
    if dt <= 0.0 {
        return;
    }
    let rider = hero(world);
    let ridden = rider.and_then(|h| world.get::<Mounted>(h)).map(|m| m.horse);
    let horses: Vec<Entity> = {
        let mut q = world.query_filtered::<Entity, With<Horse>>();
        q.iter(world).filter(|e| Some(*e) != ridden).collect()
    };
    let hero_at = rider.and_then(|h| world.get::<Transform>(h).map(|t| t.translation));
    for e in horses {
        let Some(x) = world.get::<Horse>(e).cloned() else {
            continue;
        };
        let Some(t) = world.get::<Transform>(e).copied() else {
            continue;
        };
        let mut ask = Ask {
            gait: Gait::Stand,
            rein: false,
            back: false,
            turn: 0.0,
            steer_to: None,
        };
        let mut come = x.coming;
        if let (Some(_), Some(p)) = (come, hero_at) {
            // Come to the rider where they are now.
            come = Some(p);
            let gap = DVec3::new(p.x - t.translation.x, 0.0, p.z - t.translation.z);
            let d = gap.length();
            if d <= COME_STOP {
                come = None;
                call(world, e, "nicker", 0.2);
            } else {
                ask.gait = if d > COME_CANTER {
                    Gait::Canter
                } else if d > 8.0 {
                    Gait::Trot
                } else {
                    Gait::Walk
                };
                ask.steer_to = Some(yaw_of(gap.as_vec3()));
            }
            // Not getting nearer: it finds its own way round, out of sight behind the rider.
            let mut stuck = x.stuck_s;
            if d > x.last_gap - 0.05 * f64::from(dt) {
                stuck += dt;
            } else {
                stuck = 0.0;
            }
            if stuck > 3.0
                && let Some(h) = rider
            {
                let dir = crate::flow::facing(world, h);
                let behind = p - (dir * 6.0).as_dvec3();
                let y = ground_at(world, behind, &[e, h]).unwrap_or(p.y - 0.95);
                if let Some(mut tt) = world.get_mut::<Transform>(e) {
                    tt.translation = DVec3::new(behind.x, y, behind.z);
                }
                stuck = 0.0;
            }
            if let Some(mut xx) = world.get_mut::<Horse>(e) {
                xx.stuck_s = stuck;
                xx.last_gap = d;
            }
        }
        if let Some(mut xx) = world.get_mut::<Horse>(e) {
            xx.coming = come;
        }
        if x.speed.abs() < 0.01 && come.is_none() {
            continue;
        }
        let skip_rider = rider.unwrap_or(e);
        let _ = drive(world, e, skip_rider, &ask, 0, dt);
    }
}

/// H: the player's horse hears the whistle and comes (`Update`).
fn whistle(world: &mut World) {
    if *world.resource::<Phase>() != Phase::Play || crate::flow::menu_open(world) {
        return;
    }
    let pressed = world
        .get_resource::<ButtonInput<KeyCode>>()
        .is_some_and(|k| k.just_pressed(KeyCode::H));
    if !pressed {
        return;
    }
    let Some(h) = hero(world) else { return };
    if world.get::<Mounted>(h).is_some() || crate::down::hero_down(world) {
        return;
    }
    whistle_for(world, h);
}

/// The hero whistles: the nearest of their horses that hears it comes. Returns the horse.
pub fn whistle_for(world: &mut World, h: Entity) -> Option<Entity> {
    trigger(world, h, "whistle");
    let steeds = world.get::<Steeds>(h).cloned().unwrap_or_default();
    if steeds.horses.is_empty() {
        tell(
            world,
            "horse",
            "No horse",
            "You have no horse to whistle for.",
        );
        return None;
    }
    let at = world.get::<Transform>(h)?.translation;
    let range = horses::call_range(world.get::<Skills>(h));
    let mut best: Option<(f64, Entity, String)> = None;
    let mut q = world.query::<(Entity, &Horse, &Transform)>();
    for (e, x, t) in q.iter(world) {
        if !steeds.has(&x.def.id) {
            continue;
        }
        let d = t.translation.distance(at);
        if best.as_ref().is_none_or(|b| d < b.0) {
            best = Some((d, e, x.def.name.clone()));
        }
    }
    let (d, e, name) = best?;
    if d > range {
        tell(
            world,
            "horse",
            "Too far",
            &format!("{name} is too far off to hear you."),
        );
        return None;
    }
    if let Some(mut x) = world.get_mut::<Horse>(e) {
        x.coming = Some(at);
        x.stuck_s = 0.0;
        x.last_gap = f64::MAX;
    }
    call(world, e, "whinny", 0.3);
    if d > 40.0 && range.is_infinite() {
        // From far off: it comes over the rise behind you.
        let dir = crate::flow::facing(world, h);
        let behind = at - (dir * 45.0).as_dvec3();
        let y = ground_at(world, behind, &[e, h]).unwrap_or(at.y - 0.95);
        if let Some(mut t) = world.get_mut::<Transform>(e) {
            t.translation = DVec3::new(behind.x, y, behind.z);
        }
    }
    Some(e)
}

/// E on a horse: buy it (or steal it, crouched), get up, or get down (`Update`).
fn use_horses(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let presses: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    let Some(h) = hero(world) else { return };
    for p in presses {
        if p.actor != h {
            continue;
        }
        let Some(x) = world.get::<Horse>(p.target).cloned() else {
            continue;
        };
        if crate::flow::menu_open(world) {
            continue;
        }
        let up = world.get::<Mounted>(h).map(|m| m.horse);
        if up == Some(p.target) {
            if x.speed.abs() > DOWN_SPEED {
                tell(world, "horse", "Too fast", "Rein in first (S).");
            } else {
                dismount(world, h);
            }
            continue;
        }
        if up.is_some() {
            continue;
        }
        let mine = world.get::<Steeds>(h).is_some_and(|s| s.has(&x.def.id));
        if !mine && x.def.price > 0 {
            if crate::horsethief::sneaking(world, h) {
                crate::horsethief::steal(world, h, p.target);
                continue;
            }
            match horses::buy(world, h, &x.def.id) {
                Ok(def) => {
                    call(world, p.target, "whinny", 0.2);
                    tell(
                        world,
                        "horse",
                        &format!("{} is yours", def.name),
                        &format!("{}. {}", capital(&def.breed), def.text),
                    );
                }
                Err(e) => tell(world, "horse", "Not yet", &e),
            }
            continue;
        }
        mount(world, h, p.target);
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// What E says at each horse (`Update`): buy it (and for what), steal it (crouched), ride
/// it, get down.
fn prompts(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let steeds = world.get::<Steeds>(h).cloned().unwrap_or_default();
    let up = world.get::<Mounted>(h).map(|m| m.horse);
    let sneaking = crate::horsethief::sneaking(world, h);
    let mut q = world.query::<(Entity, &Horse, &mut Interactable)>();
    for (e, x, mut i) in q.iter_mut(world) {
        let verb = if up == Some(e) {
            "Get down".to_string()
        } else if steeds.has(&x.def.id) || x.def.price == 0 {
            format!("Ride {}", x.def.name)
        } else if sneaking {
            // Crouched: taken, not bought (horsethief.rs).
            format!("Steal {}", x.def.name)
        } else {
            format!(
                "Buy {}, {} ({})",
                x.def.name,
                x.def.breed,
                money_text(x.def.price)
            )
        };
        if i.verb != verb {
            i.verb = verb;
        }
        let on = up.is_none() || up == Some(e);
        if i.enabled != on {
            i.enabled = on;
        }
    }
}

/// The saddlebags: while one of the player's horses is ridden or near, what it carries adds to
/// what they can; the horses' places kept on the player (`Update`, twice a second).
fn bags(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    {
        let mut c = world.resource_mut::<BagsClock>();
        c.0 += dt;
        if c.0 < BAGS_EVERY {
            return;
        }
        c.0 = 0.0;
    }
    let Some(h) = hero(world) else { return };
    let Some(mut steeds) = world.get::<Steeds>(h).cloned() else {
        return;
    };
    // Riding by the save but not up (a load): on foot.
    if steeds.riding.is_some() && world.get::<Mounted>(h).is_none() {
        steeds.riding = None;
        if let Some(mut s) = world.get_mut::<Steeds>(h) {
            s.riding = None;
        }
    }
    let at = world
        .get::<Transform>(h)
        .map_or(DVec3::ZERO, |t| t.translation);
    let mut kg = 0.0f32;
    let mut q = world.query::<(&Horse, &Transform)>();
    for (x, t) in q.iter(world) {
        if !steeds.has(&x.def.id) {
            continue;
        }
        let near = steeds.riding.as_deref() == Some(x.def.id.as_str())
            || t.translation.distance(at) <= horses::BAGS_NEAR_M;
        if near {
            kg = kg.max(x.def.carry_kg);
        }
    }
    let now = world.get::<horses::CarryExtra>(h).map(|c| c.kg);
    if kg > 0.0 {
        if now != Some(kg) {
            world.entity_mut(h).insert(horses::CarryExtra { kg });
        }
    } else if now.is_some() {
        world.entity_mut(h).remove::<horses::CarryExtra>();
    }
    remember(world, h);
}

/// After a trip: a horse ridden comes along under the rider (see [`ride`]); one left near
/// where the trip set out from (`from`) is brought, behind the player.
pub fn bring_the_horse(world: &mut World, h: Entity, feet: DVec3, facing: Vec3, from: DVec3) {
    if world.get::<Mounted>(h).is_some() {
        let horse = world.get::<Mounted>(h).map(|m| m.horse).unwrap();
        let y = ground_at(world, feet, &[horse, h]).unwrap_or(feet.y);
        let yaw = yaw_of(facing);
        if let Some(mut t) = world.get_mut::<Transform>(horse) {
            t.translation = DVec3::new(feet.x, y, feet.z);
            t.rotation = Quat::from_rotation_y(yaw);
        }
        if let Some(mut x) = world.get_mut::<Horse>(horse) {
            x.yaw = yaw;
            x.speed = 0.0;
        }
        return;
    }
    let Some(steeds) = world.get::<Steeds>(h).cloned() else {
        return;
    };
    let near: Vec<Entity> = {
        let mut q = world.query::<(Entity, &Horse, &Transform)>();
        q.iter(world)
            .filter(|(_, x, t)| {
                steeds.has(&x.def.id) && t.translation.distance(from) <= horses::BAGS_NEAR_M
            })
            .map(|(e, ..)| e)
            .collect()
    };
    let left = Vec3::Y.cross(facing).normalize_or(Vec3::X);
    for (i, e) in near.into_iter().enumerate() {
        let p = feet - (facing * (3.5 + 2.5 * i as f32)).as_dvec3() + (left * 1.6).as_dvec3();
        let y = ground_at(world, p, &[e, h]).unwrap_or(feet.y);
        let yaw = yaw_of(facing);
        if let Some(mut t) = world.get_mut::<Transform>(e) {
            t.translation = DVec3::new(p.x, y, p.z);
            t.rotation = Quat::from_rotation_y(yaw);
        }
        if let Some(mut x) = world.get_mut::<Horse>(e) {
            x.yaw = yaw;
            x.speed = 0.0;
            x.coming = None;
        }
    }
}

/// Down at once (quitting to the title, a load, a scene): no getting down, just down where the
/// rider is.
pub fn off_at_once(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let Some(m) = world.get::<Mounted>(h).cloned() else {
        return;
    };
    let to = down_point(world, m.horse, h);
    land(world, h, to);
}

// --- The tour's hooks -----------------------------------------------------------------------

/// The tour: the horse `id` (put up if missing) standing at `feet` facing `dir`, the player up
/// on it already.
pub(crate) fn tour_up(world: &mut World, id: &str, feet: DVec3, dir: Vec3) -> Option<Entity> {
    let h = hero(world)?;
    off_at_once(world);
    let horse = horse_named(world, id).or_else(|| {
        let def = world.resource::<RpgRecords>().horses.get(id).cloned()?;
        Some(spawn(world, &def, feet, yaw_of(dir)))
    })?;
    let yaw = yaw_of(dir);
    let y = ground_at(world, feet, &[horse, h]).unwrap_or(feet.y);
    if let Some(mut t) = world.get_mut::<Transform>(horse) {
        t.translation = DVec3::new(feet.x, y, feet.z);
        t.rotation = Quat::from_rotation_y(yaw);
    }
    if let Some(mut x) = world.get_mut::<Horse>(horse) {
        x.yaw = yaw;
        x.speed = 0.0;
        x.coming = None;
    }
    get_up(world, h, horse, false);
    Some(horse)
}

/// The tour: the ridden horse at `gait` (its speed at once), going straight.
pub(crate) fn tour_gait(world: &mut World, gait: Gait) {
    let Some(h) = hero(world) else { return };
    let Some(horse) = world.get::<Mounted>(h).map(|m| m.horse) else {
        return;
    };
    let riding = world.get::<Skills>(h).map_or(0, |s| s.level("riding"));
    if let Some(mut x) = world.get_mut::<Horse>(horse) {
        x.speed = horses::speed(&x.def, gait, riding);
        x.gait = gait;
    }
    if let Some(mut m) = world.get_mut::<Mounted>(h) {
        m.shown_gait = gait.index() as f32;
        m.galloping = gait == Gait::Gallop;
    }
}

/// A horse in the world by its record id.
pub fn horse_named(world: &mut World, id: &str) -> Option<Entity> {
    let mut q = world.query::<(Entity, &Horse)>();
    q.iter(world).find(|(_, x)| x.def.id == id).map(|(e, _)| e)
}

pub fn register(app: &mut App) {
    app.init_resource::<BagsClock>();
    app.init_resource::<CameraSteers>();
    app.add_systems(
        Update,
        (
            keep_horses,
            tack_horses,
            use_horses,
            whistle,
            ride,
            idle,
            reins,
            prompts,
            bags,
        )
            .chain()
            .before(UpdateSet::Camera),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;

    fn app() -> (App, Entity) {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
        app.add_plugins((
            engine::input::InputPlugin,
            engine::world::WorldPlugin,
            engine_rpg::RpgPlugin {
                records: Some(RpgRecords::base()),
            },
        ));
        app.insert_resource(Site::default());
        app.insert_resource(Phase::Play);
        app.init_resource::<crate::view::View>();
        register(&mut app);
        let h = app
            .world
            .spawn((
                Name::new("Wren"),
                engine::world::Interactor,
                crate::Hero,
                Transform::from_translation(DVec3::new(0.0, 0.95, 0.0)),
                CharacterController::default(),
                PlayerControlled::default(),
                AnimationParams::default(),
            ))
            .id();
        engine::core::registry::call_api(
            &mut app.world,
            "rpg.new_character",
            json!({"name": "Wren", "origin": "valley_hand",
                   "points": ["agility", "perception"], "keepsake": "nothing"}),
        )
        .unwrap();
        app.update();
        (app, h)
    }

    use serde_json::json;

    /// The cob by the farmhouse and Halfbell's four for sale stand where they belong; E on one
    /// for sale buys it (with the money), and on the cob gets you up.
    #[test]
    fn horses_stand_in_their_places_and_e_buys_or_rides() {
        let (mut app, h) = app();
        app.update();
        let names: Vec<String> = app
            .world
            .query::<&Horse>()
            .iter(&app.world)
            .map(|x| x.def.id.clone())
            .collect();
        for id in ["bracken", "hazel", "ash", "tuva", "pip"] {
            assert!(names.iter().any(|n| n == id), "{id}: {names:?}");
        }
        let hazel = horse_named(&mut app.world, "hazel").unwrap();
        let stall = app.world.get::<Transform>(hazel).unwrap().translation;
        let (sx, sz) = crate::halfbell::stall(1);
        let want = crate::halfbell::HALFBELL + DVec3::new(sx, 0.0, sz);
        assert!(
            (stall.x - want.x).hypot(stall.z - want.z) < 0.5,
            "{stall} {want}"
        );
        app.update();
        let verb = app.world.get::<Interactable>(hazel).unwrap().verb.clone();
        assert!(
            verb.starts_with("Buy Hazel") && verb.contains("15 ascents"),
            "{verb}"
        );
        // Buying with the money.
        app.world
            .get_mut::<engine_rpg::Belongings>(h)
            .unwrap()
            .chits = 1600;
        app.world.write_message(Interact {
            actor: h,
            target: hazel,
            from: DVec3::ZERO,
        });
        app.update();
        assert!(app.world.get::<Steeds>(h).unwrap().has("hazel"));
        assert_eq!(
            app.world.get::<engine_rpg::Belongings>(h).unwrap().chits,
            100
        );
        app.update();
        assert_eq!(
            app.world.get::<Interactable>(hazel).unwrap().verb,
            "Ride Hazel"
        );
        // The cob: up on him (lent), the capsule and keys gone while up.
        let cob = horse_named(&mut app.world, "bracken").unwrap();
        app.world.write_message(Interact {
            actor: h,
            target: cob,
            from: DVec3::ZERO,
        });
        app.update();
        assert!(app.world.get::<Mounted>(h).is_some());
        assert!(app.world.get::<CharacterController>(h).is_none());
        assert!(app.world.get::<PlayerControlled>(h).is_none());
        // On the seat from the mount's first frame, astride (the clip carries the climb): the
        // root `RIDE_HIPS` under the seat.
        let seat = seat_of(&app.world, cob).unwrap();
        let root = app.world.get::<Transform>(h).unwrap().translation;
        assert!(
            (seat - root - RIDE_HIPS.as_dvec3()).length() < 1e-3,
            "{seat} {root}"
        );
        assert_eq!(
            app.world.get::<AnimationParams>(h).unwrap().get("ride"),
            1.0
        );
        let s = app.world.get::<Steeds>(h).unwrap();
        assert_eq!(s.riding.as_deref(), Some("bracken"));
        assert!(s.get("bracken").is_some_and(|b| b.lent));
        app.update_n(60);
        // Sitting on him: over his back, above the withers' height.
        let cob_at = app.world.get::<Transform>(cob).unwrap().translation;
        let rider = app.world.get::<Transform>(h).unwrap().translation;
        assert!(
            (rider.x - cob_at.x).hypot(rider.z - cob_at.z) < 0.8,
            "{rider} {cob_at}"
        );
        // Saddlebags while up.
        let extra = app.world.get::<horses::CarryExtra>(h).map(|c| c.kg);
        assert_eq!(extra, Some(60.0));
        // Down again: on the seat through the dismount clip, then on the ground at his left,
        // `MOUNT_SIDE` from the seat, the capsule and keys back.
        let seat = seat_of(&app.world, cob).unwrap();
        dismount(&mut app.world, h);
        app.update_n(20);
        let root = app.world.get::<Transform>(h).unwrap().translation;
        assert!((seat - root - RIDE_HIPS.as_dvec3()).length() < 0.05);
        assert_eq!(
            app.world.get::<AnimationParams>(h).unwrap().get("ride"),
            0.0
        );
        app.update_n(40);
        let feet = app.world.get::<Transform>(h).unwrap().translation;
        let side = (feet.x - seat.x).hypot(feet.z - seat.z);
        assert!((side - f64::from(MOUNT_SIDE)).abs() < 0.05, "{side}");
        let fwd = app.world.get::<Transform>(cob).unwrap().rotation * Vec3::NEG_Z;
        let left = Vec3::Y.cross(fwd).as_dvec3();
        assert!((feet - seat).dot(left) > 0.4, "on his left");
        assert!(app.world.get::<Mounted>(h).is_none());
        assert!(app.world.get::<CharacterController>(h).is_some());
        assert!(app.world.get::<PlayerControlled>(h).is_some());
        assert!(app.world.get::<Steeds>(h).unwrap().riding.is_none());
    }

    /// Up on the cob, W trots him off ahead; Shift canters; twice, a gallop that blows him in
    /// time; then he keeps to a canter. Riding teaches Riding.
    #[test]
    fn the_keys_ride_through_the_gaits_and_a_gallop_spends_the_wind() {
        let (mut app, h) = app();
        app.update();
        let cob = horse_named(&mut app.world, "bracken").unwrap();
        let start = app.world.get::<Transform>(cob).unwrap().translation;
        tour_up(&mut app.world, "bracken", start, Vec3::NEG_Z).unwrap();
        let set = |app: &mut App, y: f32| {
            let mut a = app.world.resource_mut::<engine::input::ActionState>();
            a.set_axis("move", Vec2::new(0.0, y), None);
        };
        set(&mut app, 1.0);
        app.update_n(120);
        let x = app.world.get::<Horse>(cob).unwrap().clone();
        assert_eq!(x.gait, Gait::Trot, "{}", x.speed);
        let now = app.world.get::<Transform>(cob).unwrap().translation;
        assert!(start.z - now.z > 4.0, "went ahead (-z): {start} {now}");
        assert!((now.x - start.x).abs() < 0.5);
        // Shift held: a canter.
        app.world
            .resource_mut::<engine::input::ActionState>()
            .press("sprint");
        app.update_n(150);
        assert_eq!(app.world.get::<Horse>(cob).unwrap().gait, Gait::Canter);
        // Let go and press twice: a gallop.
        {
            let mut a = app.world.resource_mut::<engine::input::ActionState>();
            a.release("sprint");
        }
        app.update();
        app.world
            .resource_mut::<engine::input::ActionState>()
            .press("sprint");
        app.update();
        app.world
            .resource_mut::<engine::input::ActionState>()
            .release("sprint");
        app.update();
        app.world
            .resource_mut::<engine::input::ActionState>()
            .press("sprint");
        app.update_n(200);
        assert_eq!(app.world.get::<Horse>(cob).unwrap().gait, Gait::Gallop);
        let skill_before = app.world.get::<Skills>(h).unwrap().level("riding");
        // Bracken gallops 45 s from fresh: then he keeps to a canter.
        app.update_n(60 * 50);
        let s = app
            .world
            .get::<Steeds>(h)
            .unwrap()
            .get("bracken")
            .cloned()
            .unwrap();
        assert!(s.blown, "{}", s.wind);
        assert_eq!(app.world.get::<Horse>(cob).unwrap().gait, Gait::Canter);
        let skills = app.world.get::<Skills>(h).unwrap();
        assert!(
            skills.level("riding") > skill_before
                || skills.skills.get("riding").is_some_and(|s| s.xp > 0.0),
            "riding was learned"
        );
    }

    /// H: the horse left behind comes and stands by the player.
    #[test]
    fn the_whistle_brings_your_horse() {
        let (mut app, h) = app();
        app.update();
        let cob = horse_named(&mut app.world, "bracken").unwrap();
        horses::give(&mut app.world, h, "bracken", true);
        let at = app.world.get::<Transform>(cob).unwrap().translation;
        let me = at + DVec3::new(30.0, 0.95, 0.0);
        app.world.get_mut::<Transform>(h).unwrap().translation = me;
        assert_eq!(whistle_for(&mut app.world, h), Some(cob));
        app.update_n(60 * 12);
        let now = app.world.get::<Transform>(cob).unwrap().translation;
        let d = (now.x - me.x).hypot(now.z - me.z);
        assert!(d < COME_STOP + 1.0, "came: {d}");
        assert!(app.world.get::<Horse>(cob).unwrap().coming.is_none());
    }
}
