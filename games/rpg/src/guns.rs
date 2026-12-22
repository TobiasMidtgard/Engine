//! The powder carbine in hand (round 19; wiki play/combat.md, Loadouts: "Firearm: Carbines and
//! rifles, held in both hands, slow to reload, loud, and banned without a licence in most
//! cities"; Weapons: "Firearms: Pierce, slow to reload, very long reach, punching through armour
//! and thin walls"; the rules are [`engine_rpg::guns`]).
//!
//! * **In hand**: a breech-loading carbine of walnut and browned iron with brass furniture (a
//!   pistol is the same gun cut short), held as the animation module holds a long gun (carried
//!   low at the ready; the left fist on the fore-end), out and away with the other weapons
//!   ([`crate::archery`]).
//! * **Aim and fire**: the guard held shoulders it and draws the view in over the shoulder; the
//!   attack fires. The ball flies fast and nearly flat from the muzzle to whatever it meets:
//!   a body takes it as the combat module judges it, through half of any armour; wood and earth
//!   take it with a puff of dust and splinters; a lantern shatters, a candle goes out. A shot
//!   kicks the aim up and the camera with it, throws a flash and sparks from the muzzle, and
//!   leaves a cloud of white powder smoke hanging; it is heard [`engine_rpg::guns::HEARD_M`]
//!   off (beasts bolt, people come to see who fired).
//! * **Loading**: one shot, then a paper round from the pouch into the breech (the reload clip),
//!   on its own after each shot while there are rounds; the reticle fills as it loads.
//! * The perks as the rules say; a Piercing round goes on through planks and bodies, a
//!   Suppression shot sends foes near its path to ground, an Ascended shot bends over cover to
//!   the mark.

use engine::input::ActionState;
use engine::prelude::*;
use engine::render::PointLight;
use engine::world::animation::AnimationParams;
use engine::world::combat::{ItemClass, Loadout, MeleeContact, MeleeJudge};
use engine::world::physics::{PhysicsQueries, QueryFilter};
use engine::world::{
    DamageEvent, DamageKind, MindEffect, MindKind, NoiseEvent, ProjectileTrace, SmokeEmission,
    StoryEvent,
};
use engine_anim::BoneAttachment;
use engine_anim::build::weapons::{
    GRIP, HANDLE_AXIS, RIFLE_AXIS, RIFLE_BORE, RIFLE_BUTT, RIFLE_FORE, RIFLE_MUZZLE, RIFLE_UP,
};
use engine_anim::ik::{Reach, ReachIk};
use engine_anim::props::{MagPlace, RifleMag};
use engine_fire::lamps::{Lamp, LampKind};
use engine_movement::CameraFx;
use engine_movement::camera::PilotCamera;
use engine_npc::{AlertLevel, NpcBrain};
use engine_rpg::guns::{self, Gunner, Shot};
use engine_rpg::{Belongings, RpgRecords, SkillUse};
use engine_ui::screens::ScreenRegistry;
use engine_ui::toast::{self, ToastKind};
use serde_json::{Value, json};

use crate::archery::{self as bows, Met, Missile};
use crate::flow::hero;

/// The ball is traced in steps this long, s, out to [`BALL_MAX_S`].
const BALL_STEP_S: f32 = 0.02;
const BALL_MAX_S: f32 = 1.4;
/// A shot is followed by this pause before the loading starts, s.
const AFTER_SHOT_S: f32 = 0.45;
/// The kick settles back at this rate, 1/s.
const KICK_SETTLE: f32 = 5.0;
/// How much of the kick lifts the view, and how hard the camera shakes.
const KICK_VIEW_K: f32 = 0.55;
const KICK_TRAUMA: f32 = 0.32;
/// The flash's light and how long it lasts, s.
const FLASH_LM: f32 = 5200.0;
const FLASH_S: f32 = 0.07;
const FLASH_FRAMES: u32 = 5;
/// The ball's streak lasts this long, s, and is drawn out to this share of the way.
const TRAIL_S: f32 = 0.09;
/// Sparks of burning powder from the muzzle, and how long each glows, s.
const SPARKS: u32 = 9;
const SPARK_S: f32 = 0.35;
/// The white cloud left hanging: puffed out for this long after the shot, s, and this heavy.
const PLUME_S: f32 = 1.4;
const PLUME_KG: f32 = 0.05;
/// A ball meeting a thing is heard this far, m (its striking a body, half again).
const STRUCK_HEARD_M: f32 = 14.0;
/// A Piercing round loses this share of its damage through each thing it goes through.
const THROUGH_K: f32 = 0.65;
/// What a body is to a ball that it goes on through it (a Piercing round), at most.
const THROUGH_MAX: u8 = 2;

/// The gun: loaded or loading, aimed, the kick and wander of the aim.
#[derive(Resource, Debug, Clone, Default)]
pub struct Gun {
    pub loaded: bool,
    /// Seconds of loading left (`None`: not loading).
    pub loading: Option<f32>,
    /// The whole load's time, for the reticle.
    pub load_s: f32,
    pub aiming: bool,
    /// The kick still in the aim, degrees.
    pub kick: f32,
    pub wander: (f32, f32),
    /// The last shot fired (`rpg.fire`'s answer).
    pub last: Option<Value>,
    t: f32,
    rest_s: f32,
    /// A shot fired and not yet loaded after.
    fired: bool,
    told_empty: bool,
    /// Brought out once (it is carried loaded).
    primed: bool,
    /// Where the hero was last frame (for walking).
    last_at: Option<DVec3>,
    /// How much the kick lifted the view, rad, still to settle back.
    view_kick: f32,
    /// The gun's muzzle part in hand.
    muzzle: Option<Entity>,
}

/// The muzzle's flash: its flame and light, gone in a blink (but drawn in at least
/// [`FLASH_FRAMES`] frames, however slow they come).
#[derive(Component, Debug, Clone, Copy)]
struct Flash {
    t: f32,
    frames: u32,
}

/// The ball's streak through the air (drawn in at least [`FLASH_FRAMES`] frames too).
#[derive(Component, Debug, Clone, Copy)]
struct Trail {
    t: f32,
    frames: u32,
}

/// A grain of burning powder thrown from the muzzle.
#[derive(Component, Debug, Clone, Copy)]
struct Spark {
    vel: Vec3,
    t: f32,
}

/// The white smoke of a shot, still puffing out from where the muzzle was.
#[derive(Component, Debug, Clone, Copy)]
struct Plume {
    dir: Vec3,
    t: f32,
}

/// The gun's muzzle (the end of the barrel), a part of the gun in hand.
#[derive(Component, Debug, Clone, Copy)]
pub struct Muzzle;

fn holds_gun(l: &Loadout) -> bool {
    l.main == ItemClass::Firearm || l.off == ItemClass::Firearm
}

/// Whether the gun in the hero's hands is aimed now (the view is drawn in for it).
pub fn aiming(world: &World) -> bool {
    world.get_resource::<Gun>().is_some_and(|g| g.aiming)
}

/// Whether `l` holds a gun (the movement module's swing and guard are kept from it).
pub fn gun_in(l: &Loadout) -> bool {
    holds_gun(l)
}

// ---------------------------------------------------------------- the gun in hand

/// A rotation taking X to `width`, Y to `length` (square to each other), Z to their cross.
fn along(width: Vec3, length: Vec3) -> Quat {
    Quat::from_mat3(&Mat3::from_cols(width, length, width.cross(length))).normalize()
}

fn walnut() -> StandardMaterial {
    StandardMaterial::hex(0x4a2c18).with_roughness(0.55)
}

fn browned() -> StandardMaterial {
    StandardMaterial::hex(0x3a3631)
        .with_metallic(1.0)
        .with_roughness(0.42)
}

fn brass() -> StandardMaterial {
    StandardMaterial::hex(0xb08d4a)
        .with_metallic(1.0)
        .with_roughness(0.3)
}

fn paper() -> StandardMaterial {
    StandardMaterial::hex(0xe4d8b8).with_roughness(0.9)
}

/// A part held by `bone` of `h`: `shape` at `offset` turned by `rotation` in the bone's
/// standard fist.
fn part(
    world: &mut World,
    h: Entity,
    bone: &str,
    shape: Shape,
    material: StandardMaterial,
    offset: Vec3,
    rotation: Quat,
) -> Entity {
    let at = world
        .get::<GlobalTransform>(h)
        .map_or(DVec3::ZERO, |g| g.translation());
    let t = Transform::from_translation(at);
    world
        .spawn((
            t,
            GlobalTransform::from(t),
            MeshRenderer::new(shape, material),
            BoneAttachment::new(h, bone)
                .with_offset(offset, rotation)
                .in_fist(),
        ))
        .id()
}

/// Whether the gun `h` wears is a long gun (else a pistol).
pub(crate) fn long_gun(world: &World, h: Entity) -> bool {
    worn_gun(world, h).is_none_or(|(_, long)| long)
}

/// The gun the hero wears: its record's id and whether it is a long gun.
fn worn_gun(world: &World, h: Entity) -> Option<(String, bool)> {
    let records = world.get_resource::<RpgRecords>()?;
    let bag = world.get::<Belongings>(h)?;
    bag.worn(records)
        .find(|(_, d)| d.class == ItemClass::Firearm)
        .map(|(_, d)| (d.id.clone(), d.two_handed))
}

/// The gun in `h`'s hands (the animation module's long-gun hold, this game's gun): a carbine
/// of walnut and browned iron, its breech and lock, brass bands and butt plate; a pistol cut
/// short with the left hand cupped under the right. A paper round shows in the left fist
/// while the reload has one in hand. Returns its parts.
pub fn spawn_gun(world: &mut World, h: Entity) -> Vec<Entity> {
    let long = worn_gun(world, h).is_none_or(|(_, long)| long);
    // The hands' hold and the left fist's reach to the fore-end; the animation module's own
    // rifle (polymer and a box magazine) is not this world's, so its parts go.
    for e in engine_anim::props::spawn_rifle(world, h) {
        if let Ok(e) = world.get_entity_mut(e) {
            e.despawn();
        }
    }
    let (ids, muzzle) = build_gun(world, h, long);
    hold_gun(world, h, long);
    if let Some(mut g) = world.get_resource_mut::<Gun>() {
        g.muzzle = Some(muzzle);
    }
    ids
}

/// This world's gun in `h`'s hands, its parts held by the right fist (a long gun or a pistol)
/// and a paper round in the left while the reload has one in hand: the parts, and the muzzle.
pub fn build_gun(world: &mut World, h: Entity, long: bool) -> (Vec<Entity>, Entity) {
    let (f, u) = (RIFLE_AXIS, RIFLE_UP);
    let side = f.cross(u);
    let bore = |d: f32| GRIP + u * RIFLE_BORE + f * d;
    let block = |w: f32, len: f32, h: f32| Shape::Cuboid { size: [w, len, h] };
    let tube = |radius: f32, len: f32| Shape::Cylinder {
        radius,
        height: len,
        segments: 14,
    };
    let lengthwise = along(side, f);
    let upright = along(side, u);
    let (muzzle_at, butt) = if long {
        (RIFLE_MUZZLE, RIFLE_BUTT)
    } else {
        (0.27, 0.0)
    };
    let barrel_from = 0.05;
    let barrel = muzzle_at - barrel_from;
    let mut parts: Vec<(Shape, StandardMaterial, Vec3, Quat)> = vec![
        // The barrel, its muzzle swell and front sight.
        (
            tube(0.0115, barrel),
            browned(),
            bore(barrel_from + barrel * 0.5),
            lengthwise,
        ),
        (
            block(0.004, 0.006, 0.01),
            browned(),
            bore(muzzle_at - 0.02) + u * 0.014,
            lengthwise,
        ),
        // The breech and lock: the receiver, the side plate, the hammer cocked back, the
        // lever under the grip.
        (
            block(0.042, 0.13, 0.05),
            browned(),
            bore(0.0) - u * 0.012,
            lengthwise,
        ),
        (
            block(0.046, 0.08, 0.034),
            browned(),
            bore(-0.02) - u * 0.016,
            lengthwise,
        ),
        (
            block(0.01, 0.014, 0.04),
            browned(),
            bore(-0.055) + u * 0.022,
            Quat::from_axis_angle(side, 0.5) * upright,
        ),
        (
            Shape::Torus {
                radius: 0.028,
                tube: 0.0045,
                segments: 16,
            },
            brass(),
            GRIP - u * 0.05 + f * 0.035,
            Quat::from_rotation_arc(Vec3::Y, side),
        ),
        // The wrist through the right fist.
        (
            block(0.034, 0.1, 0.048),
            walnut(),
            GRIP + u * 0.022 - f * 0.035,
            Quat::from_axis_angle(side, -0.25) * lengthwise,
        ),
    ];
    if long {
        parts.extend([
            // The fore-end under the barrel, two brass bands round both, and the butt stock
            // dropping a little to its brass plate.
            (
                block(0.038, 0.44, 0.04),
                walnut(),
                bore(0.29) - u * 0.026,
                lengthwise,
            ),
            (
                tube(0.023, 0.014),
                brass(),
                bore(0.2) - u * 0.012,
                lengthwise,
            ),
            (
                tube(0.023, 0.014),
                brass(),
                bore(0.47) - u * 0.012,
                lengthwise,
            ),
            (
                block(0.042, 0.3, 0.1),
                walnut(),
                bore(-butt * 0.6) - u * 0.05,
                Quat::from_axis_angle(side, 0.09) * lengthwise,
            ),
            (
                block(0.045, 0.012, 0.115),
                brass(),
                bore(-butt + 0.004) - u * 0.066,
                Quat::from_axis_angle(side, 0.09) * lengthwise,
            ),
        ]);
    } else {
        parts.extend([
            // A pistol's short fore-end and its bird's-head grip with a brass cap.
            (
                block(0.034, 0.18, 0.034),
                walnut(),
                bore(0.13) - u * 0.024,
                lengthwise,
            ),
            (
                block(0.034, 0.04, 0.03),
                brass(),
                GRIP - u * 0.02 - f * 0.06,
                Quat::from_axis_angle(side, -0.25) * lengthwise,
            ),
        ]);
    }
    let mut ids: Vec<Entity> = parts
        .into_iter()
        .map(|(shape, material, at, rotation)| {
            part(world, h, "hand_r", shape, material, at, rotation)
        })
        .collect();
    // The muzzle, last: where the ball and the flash come out.
    let muzzle = part(
        world,
        h,
        "hand_r",
        tube(0.0135, 0.02),
        browned(),
        bore(muzzle_at - 0.01),
        lengthwise,
    );
    world.entity_mut(muzzle).insert(Muzzle);
    ids.push(muzzle);
    // A paper round in the left fist while the reload has it in hand.
    let round = part(
        world,
        h,
        "hand_l",
        tube(0.0075, 0.065),
        paper(),
        GRIP + HANDLE_AXIS * 0.02,
        Quat::IDENTITY,
    );
    world.entity_mut(round).insert(RifleMag {
        shooter: Some(h),
        place: MagPlace::InHand,
    });
    ids.push(round);
    (ids, muzzle)
}

/// The left fist where `h` holds this world's gun: on a long gun's fore-end, a little further
/// out than a rifle's grip; cupped under the right hand on a pistol.
pub fn hold_gun(world: &mut World, h: Entity, long: bool) {
    if long {
        world.entity_mut(h).insert(ReachIk::new(vec![Reach {
            target_bone: "hand_r".into(),
            target_offset: RIFLE_AXIS * (RIFLE_FORE + 0.04) - RIFLE_UP * 0.01,
            pole: Vec3::new(-0.5, -1.0, 0.2),
            weight_curve: "grip".into(),
            turn: 1.0,
            fist: true,
            keep_spin: true,
            ..Reach::arm(0)
        }]));
    } else {
        world.entity_mut(h).insert(ReachIk::new(vec![Reach {
            target_bone: "hand_r".into(),
            target_offset: RIFLE_AXIS * 0.03 - RIFLE_UP * 0.06,
            pole: Vec3::new(-0.5, -1.0, 0.2),
            weight_curve: "grip".into(),
            turn: 1.0,
            fist: true,
            keep_spin: true,
            ..Reach::arm(0)
        }]));
    }
}

/// Where the ball leaves the muzzle and the way the barrel points: the gun in hand's muzzle,
/// else from the hero's shoulder.
fn muzzle_at(world: &World, h: Entity) -> Option<(DVec3, Vec3)> {
    let m = world.get_resource::<Gun>().and_then(|g| g.muzzle);
    if let Some(g) = m.and_then(|m| world.get::<GlobalTransform>(m)) {
        let dir = (g.rotation() * Vec3::Y).normalize_or(Vec3::NEG_Z);
        return Some((g.translation() + (dir * 0.012).as_dvec3(), dir));
    }
    let (p, fwd) = bows::bow_hand(world, h)?;
    Some((p + fwd.as_dvec3() * 0.35, fwd))
}

// ---------------------------------------------------------------- aim, fire, load

/// Aim, fire and load (`Update`, before the bow: it keeps the view drawn in while the gun is
/// aimed).
pub(crate) fn gun(world: &mut World, mut was: Local<bool>) {
    let dt = world.resource::<Time>().delta_secs();
    let Some(h) = hero(world) else { return };
    let (attack, block) = world
        .get_resource::<ActionState>()
        .map_or((false, false), |a| {
            (a.pressed("attack"), a.pressed("block"))
        });
    let rose = attack && !*was;
    *was = attack;
    let mut g = world.resource::<Gun>().clone();
    g.t += dt;
    g.rest_s = (g.rest_s - dt).max(0.0);
    g.kick *= (-KICK_SETTLE * dt).exp();
    // Most of the kick's lift of the view settles back.
    if g.view_kick > 1e-4 {
        let back = g.view_kick * (1.0 - (-KICK_SETTLE * dt).exp());
        g.view_kick -= back;
        let mut q = world.query::<&mut PilotCamera>();
        for mut cam in q.iter_mut(world) {
            cam.pitch = (cam.pitch - back * 0.7).max(cam.min_pitch);
        }
    }
    let here = world.get::<Transform>(h).map(|t| t.translation);
    let moving = match (here, g.last_at) {
        (Some(a), Some(b)) if dt > 1e-4 => (a - b).with_y(0.0).length() / f64::from(dt) > 0.6,
        _ => false,
    };
    g.last_at = here;
    let out = world.resource::<bows::Arms>().out;
    let gunner = guns::gunner_of(world, h).filter(|_| out);
    let ready = gunner.is_some() && bows::playing(world);
    let Some(gunner) = gunner.filter(|_| ready) else {
        if g.aiming {
            set_param(world, h, "aim", 0.0);
        }
        g.aiming = false;
        // A load under way finishes even put away.
        if let Some(left) = g.loading {
            let left = left - dt;
            if left <= 0.0 {
                g.loading = None;
                g.loaded = true;
            } else {
                g.loading = Some(left);
            }
        }
        *world.resource_mut::<Gun>() = g;
        return;
    };
    // Carried loaded: the first time out, a round goes in at once.
    if !g.primed {
        g.primed = true;
        if !g.loaded && spend(world, h) {
            g.loaded = true;
        }
    }
    if g.aiming != block {
        set_param(world, h, "aim", if block { 1.0 } else { 0.0 });
    }
    g.aiming = block;
    let sway = guns::sway_deg(&gunner, g.aiming, moving);
    g.wander = bows::wander(g.t * 1.2, sway);
    if let Some(left) = g.loading {
        let left = left - dt;
        if left <= 0.0 {
            g.loading = None;
            g.loaded = true;
            g.fired = false;
        } else {
            g.loading = Some(left);
        }
    }
    if rose && g.rest_s <= 0.0 && g.loading.is_none() {
        if g.loaded {
            let shot = guns::fire(&gunner, g.aiming, moving);
            let to = world.resource::<bows::AimAt>().0;
            g.last = fire_now(world, h, &gunner, &shot, &mut g, to);
        } else {
            g.fired = true;
        }
    }
    // After a shot, the next round goes in.
    if g.fired && !g.loaded && g.loading.is_none() && g.rest_s <= 0.0 {
        start_load(world, h, &gunner, &mut g);
    }
    if g.aiming
        && let Some((from, fwd)) = muzzle_at(world, h)
    {
        let to = bows::mark(world, h, from, fwd);
        crate::flow::face(world, h, (to - from).as_vec3());
    }
    *world.resource_mut::<Gun>() = g;
}

fn set_param(world: &mut World, h: Entity, key: &str, v: f32) {
    let mut params = world.get::<AnimationParams>(h).cloned().unwrap_or_default();
    params.set(key, v);
    world.entity_mut(h).insert(params);
}

fn note(world: &mut World, kind: ToastKind, title: &str, text: &str) {
    if world.contains_resource::<ScreenRegistry>() {
        toast::notify(world, kind, "bow", title, text, 3.0);
    }
}

/// The rounds the gun in `h`'s hands fires.
fn rounds_of(world: &World, h: Entity) -> &'static str {
    worn_gun(world, h).map_or(guns::ROUNDS, |(id, _)| guns::rounds_for(&id))
}

/// One round from the hero's pouch, if there is one.
fn spend(world: &mut World, h: Entity) -> bool {
    let rounds = rounds_of(world, h);
    world
        .get_mut::<Belongings>(h)
        .is_some_and(|mut b| guns::spend_round(&mut b, rounds))
}

/// What the rounds for the gun in `h`'s hands are called ("Powder rounds").
fn label(world: &World, h: Entity) -> String {
    let rounds = rounds_of(world, h);
    world
        .get_resource::<RpgRecords>()
        .and_then(|r| r.items.get(rounds))
        .map_or_else(|| "Rounds".to_string(), |d| d.name.clone())
}

/// The shots left in `h`'s pouch for the gun in their hands.
fn rounds_in_pouch(world: &World, h: Entity) -> u32 {
    let rounds = rounds_of(world, h);
    world
        .get::<Belongings>(h)
        .map_or(0, |b| guns::rounds_left(b, rounds))
}

/// The next round into the breech: the reload, paced to the gun's loading time.
fn start_load(world: &mut World, h: Entity, gunner: &Gunner, g: &mut Gun) {
    if spend(world, h) {
        bows::trigger(world, h, "reload");
        let secs = guns::reload_secs(gunner);
        g.loading = Some(secs);
        g.load_s = secs;
        g.told_empty = false;
    } else {
        g.fired = false;
        if !g.told_empty {
            g.told_empty = true;
            let title = format!("Out of {}", label(world, h).to_lowercase());
            note(world, ToastKind::Bad, &title, "The pouch is empty.");
        }
    }
}

/// Fires `shot` from the hero `h`'s gun at the mark (`to`, else the view's): the ball's flight
/// and what it meets, the flash, the sparks, the smoke, the kick, the bang. Returns what
/// happened.
fn fire_now(
    world: &mut World,
    h: Entity,
    gunner: &Gunner,
    shot: &Shot,
    g: &mut Gun,
    to: Option<DVec3>,
) -> Option<Value> {
    let (from, barrel) = muzzle_at(world, h)?;
    let mark = to.unwrap_or_else(|| bows::mark(world, h, from, barrel));
    let gravity = 9.81 * f64::from(shot.gravity_k);
    let speed = f64::from(shot.speed_mps);
    let lift = bows::lift_m(from, mark, speed, gravity, f64::from(gunner.range_m));
    let straight = (mark + DVec3::Y * lift - from).normalize_or(barrel.as_dvec3());
    let (wy, wp) = g.wander;
    let dir = bows::turned(straight.as_vec3(), wy, wp);
    bows::trigger(world, h, "fire");
    g.loaded = false;
    g.fired = true;
    g.rest_s = AFTER_SHOT_S;
    g.kick += shot.kick_deg;
    g.view_kick += (shot.kick_deg * KICK_VIEW_K).to_radians();
    let flight = fly_ball(world, h, from, dir, shot, mark);
    let end = flight.end;
    // Heard far off, and seen by the wildlife as a gunshot.
    world.write_message(ProjectileTrace {
        from,
        to: end,
        radius: 0.006,
        speed: shot.speed_mps,
        shooter: Some(h),
    });
    world.write_message(NoiseEvent {
        position: from,
        radius: shot.heard_m,
        source: Some(h),
    });
    crate::hearing::send_to_look(world, from, shot.heard_m * 0.7, "shot");
    if shot.suppress_s > 0.0 {
        suppress(world, h, &flight.path, shot.suppress_s);
    }
    flash(world, from, barrel);
    trail(world, from, end);
    kick(world, shot.kick_deg);
    world.write_message(StoryEvent {
        kind: "gun_fired".into(),
        actor: Some(h),
        item: gunner.gun.clone(),
        amount: f64::from(shot.heard_m),
        ..Default::default()
    });
    Some(json!({
        "from": [from.x, from.y, from.z],
        "to": [end.x, end.y, end.z],
        "struck": flight.struck.iter().map(|e| e.to_bits()).collect::<Vec<_>>(),
        "met": flight.met,
        "bent": flight.bent,
        "speed_mps": shot.speed_mps,
        "kick_deg": shot.kick_deg,
    }))
}

/// A ball's flight: where it ended, the bodies it struck, what it met last, the path.
#[derive(Debug, Clone, Default)]
struct Flight {
    end: DVec3,
    struck: Vec<Entity>,
    met: &'static str,
    bent: bool,
    path: Vec<DVec3>,
}

/// The ball flies from `from` along `dir` and meets what it meets; an Ascended shot whose way is
/// blocked short of the `mark` bends over or round the cover to it.
fn fly_ball(
    world: &mut World,
    h: Entity,
    from: DVec3,
    dir: Vec3,
    shot: &Shot,
    mark: DVec3,
) -> Flight {
    let speed = f64::from(shot.speed_mps);
    let gravity = 9.81 * f64::from(shot.gravity_k);
    let mut p = from;
    let mut v = dir.as_dvec3() * speed;
    let mut f = Flight {
        end: from,
        met: "air",
        path: vec![from],
        ..Default::default()
    };
    let mut damage = shot.damage;
    let mut passed: Option<Entity> = None;
    let mut through = 0u8;
    let mut t = 0.0;
    let mut tried_bend = shot.bend_deg <= 0.0;
    let mut steps = 0;
    while t < BALL_MAX_S && steps < 400 {
        steps += 1;
        let dt = f64::from(BALL_STEP_S);
        let p1 = p + v * dt + DVec3::Y * (-0.5 * gravity * dt * dt);
        let Some((at, met)) = bows::strike_path(world, h, Missile::Ball, passed, p, p1) else {
            v.y -= gravity * dt;
            p = p1;
            f.path.push(p);
            t += BALL_STEP_S;
            continue;
        };
        let d = v.normalize_or(DVec3::NEG_Z).as_vec3();
        // Cover in the way short of the mark: an Ascended ball finds a way round it.
        if !tried_bend
            && matches!(met, Met::Thing { .. })
            && at.distance(from) + 0.5 < mark.distance(from)
        {
            tried_bend = true;
            if let Some(via) = bend(world, h, p, at, mark, shot.bend_deg) {
                f.bent = true;
                f.path.push(via);
                let leg = (mark - via).normalize_or(d.as_dvec3());
                p = via;
                v = leg * speed;
                continue;
            }
        }
        f.path.push(at);
        match met {
            Met::Body(b) => {
                hit_body(world, h, b, at, d, damage, shot, from);
                f.struck.push(b);
                f.met = "body";
                if shot.through_cover && through < THROUGH_MAX {
                    through += 1;
                    damage *= THROUGH_K;
                    passed = Some(b);
                    p = at + d.as_dvec3() * 0.05;
                    continue;
                }
                f.end = at;
                return f;
            }
            Met::Lamp(l) => {
                shatter(world, l, h);
                passed = Some(l);
                p = at + d.as_dvec3() * 0.02;
                continue;
            }
            Met::Thing {
                entity,
                normal,
                hard,
                ..
            } => {
                hit_thing(world, h, entity, at, d, normal, hard);
                f.met = if hard { "stone" } else { "wood" };
                if shot.through_cover && !hard && through < THROUGH_MAX {
                    // Through the planks and on.
                    through += 1;
                    damage *= THROUGH_K;
                    passed = entity;
                    p = at + d.as_dvec3() * 0.25;
                    continue;
                }
                f.end = at;
                return f;
            }
        }
    }
    f.end = p;
    f
}

/// A way for an Ascended ball from `p` to `mark` round the cover it met at `at`: over it, or
/// to either side, within `max_deg` of its line, clear on both legs.
fn bend(
    world: &mut World,
    h: Entity,
    p: DVec3,
    at: DVec3,
    mark: DVec3,
    max_deg: f32,
) -> Option<DVec3> {
    let line = (mark - p).normalize_or(DVec3::NEG_Z);
    let side = line.cross(DVec3::Y).normalize_or(DVec3::X);
    let filter = QueryFilter::excluding(h);
    let clear = |world: &World, a: DVec3, b: DVec3| {
        let d = b - a;
        let len = d.length();
        len < 1e-6
            || world
                .get_resource::<PhysicsQueries>()
                .and_then(|q| {
                    q.0.raycast(a, (d / len).as_vec3(), (len - 0.3).max(0.0) as f32, &filter)
                })
                .is_none()
    };
    for off in [DVec3::Y * 1.2, side * 1.2, -side * 1.2, DVec3::Y * 2.2] {
        let via = at - line * 0.4 + off;
        let turn = (via - p)
            .normalize_or(line)
            .angle_between(line)
            .to_degrees();
        if turn as f32 <= max_deg && clear(&*world, p, via) && clear(&*world, via, mark) {
            return Some(via);
        }
    }
    None
}

/// The ball strikes the body `b` at `at`: the blow, judged where a module judges blows.
#[allow(clippy::too_many_arguments)]
fn hit_body(
    world: &mut World,
    h: Entity,
    b: Entity,
    at: DVec3,
    dir: Vec3,
    damage: f32,
    shot: &Shot,
    from: DVec3,
) {
    if crate::bodies::body(world, b) == Some("dead") {
        return;
    }
    let unseen = bows::unseen(world, b, h);
    let mut amount = if unseen {
        damage * guns::SNEAK_K
    } else {
        damage
    };
    if bows::armoured(world, b) {
        amount *= 1.0 + shot.armour_ignored;
    }
    let blow = DamageEvent {
        target: b,
        amount,
        kind: DamageKind::Pierce,
        point: at,
        impulse: dir * 6.0,
        source: Some(h),
    };
    if world.contains_resource::<MeleeJudge>() {
        world.write_message(MeleeContact {
            blow,
            item: ItemClass::Firearm,
            off_hand: false,
            entry: Some(at),
            edge_dir: Some(dir),
            bone: None,
        });
    } else {
        world.write_message(blow);
    }
    if world.get::<engine_rpg::Skills>(h).is_some() {
        let far = at.distance(from) as f32;
        let xp = (1.0 + far / 20.0) * if unseen { 2.0 } else { 1.0 };
        let name = world
            .get::<Name>(b)
            .map_or("someone".to_string(), |n| n.as_str().to_string());
        world.write_message(SkillUse::new(h, "firearms", xp).on(name));
    }
    world.write_message(StoryEvent {
        kind: "shot_struck".into(),
        actor: Some(h),
        target: Some(b),
        item: rounds_of(world, h).into(),
        amount: f64::from(amount),
        ..Default::default()
    });
    world.write_message(NoiseEvent {
        position: at,
        radius: STRUCK_HEARD_M * 1.5,
        source: None,
    });
}

/// The ball strikes a thing (or the ground) at `at`: a chip and a puff of dust, splinters from
/// wood, sparks from stone.
pub(crate) fn hit_thing(
    world: &mut World,
    h: Entity,
    entity: Option<Entity>,
    at: DVec3,
    dir: Vec3,
    normal: Vec3,
    hard: bool,
) {
    bows::chip(world, at, normal, if hard { 0.05 } else { 0.035 });
    world.write_message(SmokeEmission {
        position: at + normal.as_dvec3() * 0.08,
        velocity: (normal * 1.4 - dir * 0.3) + Vec3::Y * 0.3,
        radius: 0.14,
        mass_kg: 0.006,
        temperature_c: 18.0,
        darkness: if hard { 0.25 } else { 0.4 },
    });
    if hard {
        sparks(world, at, normal, 5, [1.0, 0.85, 0.55]);
    }
    world.write_message(NoiseEvent {
        position: at,
        radius: STRUCK_HEARD_M,
        source: None,
    });
    if let Some(e) = entity
        && world.get::<bows::Butt>(e).is_some()
    {
        world.write_message(StoryEvent {
            kind: "butt_struck".into(),
            actor: Some(h),
            target: Some(e),
            item: rounds_of(world, h).into(),
            ..Default::default()
        });
    }
}

/// A ball through a lamp: a lantern's glass shatters and its flame dies, a candle or a torch's
/// flame is snuffed.
pub(crate) fn shatter(world: &mut World, lamp: Entity, h: Entity) {
    let kind = world.get::<Lamp>(lamp).map(|l| l.kind);
    match kind {
        Some(LampKind::Lantern) => {
            let p = crate::lamps::flame_at(world, lamp);
            if let Some(mut l) = world.get_mut::<Lamp>(lamp) {
                l.lit = false;
                l.broken = true;
            }
            if let Some(p) = p {
                sparks(world, p, Vec3::Y, 6, [0.85, 0.9, 1.0]);
                world.write_message(NoiseEvent {
                    position: p,
                    radius: STRUCK_HEARD_M,
                    source: None,
                });
            }
            world.write_message(StoryEvent {
                kind: "lamp_doused".into(),
                actor: Some(h),
                target: Some(lamp),
                item: "lantern".into(),
                ..Default::default()
            });
        }
        Some(_) if world.get::<Lamp>(lamp).is_some_and(|l| l.lit) => {
            crate::lamps::douse(world, lamp, Some(h));
        }
        _ => {}
    }
}

/// Foes near the ball's path keep their heads down (Suppression): they break off and get out of
/// the line a moment.
fn suppress(world: &mut World, h: Entity, path: &[DVec3], secs: f32) {
    let foes: Vec<(Entity, DVec3)> = world
        .query::<(Entity, &NpcBrain, &GlobalTransform)>()
        .iter(world)
        .filter(|(e, b, _)| *e != h && b.alert == AlertLevel::Combat)
        .map(|(e, _, g)| (e, g.translation() + DVec3::Y * 1.0))
        .collect();
    for (e, p) in foes {
        let near = path
            .windows(2)
            .map(|w| bows::nearest(w[0], w[1], p, p).0)
            .fold(f64::MAX, f64::min);
        if near < f64::from(guns::SUPPRESS_M) {
            world.write_message(MindEffect {
                target: e,
                kind: MindKind::Fear,
                secs,
                source: Some(h),
            });
        }
    }
}

// ---------------------------------------------------------------- flash, smoke, kick

/// The muzzle's flash and its light, sparks of burning powder, and the white cloud.
pub(crate) fn flash(world: &mut World, at: DVec3, dir: Vec3) {
    let fire = |c: [f32; 3], k: f32| {
        StandardMaterial::hex(0xffd28a)
            .with_emissive(c, k)
            .with_roughness(1.0)
    };
    let along = Quat::from_rotation_arc(Vec3::Y, dir);
    let root = world
        .spawn((
            Name::new("Muzzle flash"),
            Flash { t: 0.0, frames: 0 },
            Transform::from_translation(at).with_rotation(along),
            PointLight {
                color: [1.0, 0.72, 0.38],
                intensity_lm: FLASH_LM,
                range: 14.0,
                radius: 0.06,
            },
        ))
        .id();
    for (shape, mat, y) in [
        (
            Shape::Cone {
                radius: 0.055,
                height: 0.32,
                segments: 12,
            },
            fire([1.0, 0.62, 0.22], 14.0),
            0.17,
        ),
        (
            Shape::Cone {
                radius: 0.03,
                height: 0.18,
                segments: 10,
            },
            fire([1.0, 0.9, 0.6], 24.0),
            0.1,
        ),
        (
            Shape::Sphere {
                radius: 0.06,
                segments: 12,
            },
            fire([1.0, 0.7, 0.3], 12.0),
            0.03,
        ),
    ] {
        world.spawn((
            Transform::from_xyz(0.0, y, 0.0),
            MeshRenderer::new(shape, mat).without_shadows(),
            ChildOf(root),
        ));
    }
    sparks(world, at, dir, SPARKS, [1.0, 0.6, 0.2]);
    world.spawn((
        Name::new("Powder smoke"),
        Plume { dir, t: 0.0 },
        Transform::from_translation(at),
    ));
}

/// `n` sparks thrown from `at` about `dir`, glowing `colour`.
pub(crate) fn sparks(world: &mut World, at: DVec3, dir: Vec3, n: u32, colour: [f32; 3]) {
    let side = dir.cross(Vec3::Y).normalize_or(Vec3::X);
    let up = side.cross(dir).normalize_or(Vec3::Y);
    for i in 0..n {
        let a = i as f32 * 2.399 + at.x as f32 * 7.0;
        let spread = 0.35 + 0.15 * ((i * 7 % 5) as f32 / 5.0);
        let vel = (dir + (side * a.cos() + up * a.sin()) * spread).normalize_or(dir)
            * (6.0 + (i % 3) as f32 * 3.0);
        world.spawn((
            Spark { vel, t: 0.0 },
            Transform::from_translation(at),
            MeshRenderer::new(
                Shape::Sphere {
                    radius: 0.006,
                    segments: 6,
                },
                StandardMaterial::hex(0xffc070).with_emissive(colour, 18.0),
            )
            .without_shadows(),
        ));
    }
}

/// The ball's streak from the muzzle toward where it went, a thin bright line for a blink.
pub(crate) fn trail(world: &mut World, from: DVec3, to: DVec3) {
    let d = to - from;
    let len = d.length().min(60.0);
    if len < 0.5 {
        return;
    }
    let dir = (d / d.length()).as_vec3();
    let mid = from + dir.as_dvec3() * (len * 0.5);
    world.spawn((
        Trail { t: 0.0, frames: 0 },
        Transform::from_translation(mid).with_rotation(Quat::from_rotation_arc(Vec3::Y, dir)),
        MeshRenderer::new(
            Shape::Cylinder {
                radius: 0.0035,
                height: len as f32,
                segments: 6,
            },
            StandardMaterial::hex(0xfff0c8).with_emissive([1.0, 0.85, 0.6], 6.0),
        )
        .without_shadows(),
    ));
}

/// The shot kicks the aim up and the camera with it.
fn kick(world: &mut World, deg: f32) {
    let up = (deg * KICK_VIEW_K).to_radians();
    let mut q = world.query::<&mut PilotCamera>();
    for mut cam in q.iter_mut(world) {
        cam.pitch = (cam.pitch + up).min(cam.max_pitch);
    }
    let mut q = world.query::<&mut CameraFx>();
    for mut fx in q.iter_mut(world) {
        fx.trauma = fx.trauma.clamp(KICK_TRAUMA, 1.0);
    }
}

/// The flash dies, the sparks fly and fade, the streak goes, the smoke puffs out and hangs
/// (`Update`).
fn after_shot(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs();
    if dt <= 0.0 {
        return;
    }
    let gone: Vec<Entity> = {
        let mut out = Vec::new();
        let mut q = world.query::<(Entity, &mut Flash, &mut PointLight)>();
        for (e, mut f, mut l) in q.iter_mut(world) {
            f.t += dt;
            f.frames += 1;
            l.intensity_lm = FLASH_LM * if f.frames < 2 { 1.0 } else { 0.45 };
            if f.t > FLASH_S && f.frames >= FLASH_FRAMES {
                out.push(e);
            }
        }
        let mut q = world.query::<(Entity, &mut Trail)>();
        for (e, mut tr) in q.iter_mut(world) {
            tr.t += dt;
            tr.frames += 1;
            if tr.t > TRAIL_S && tr.frames >= FLASH_FRAMES {
                out.push(e);
            }
        }
        let mut q = world.query::<(Entity, &mut Spark, &mut Transform)>();
        for (e, mut s, mut t) in q.iter_mut(world) {
            s.t += dt;
            s.vel.y -= 9.81 * dt;
            s.vel *= (-2.5 * dt).exp();
            t.translation += (s.vel * dt).as_dvec3();
            if s.t > SPARK_S {
                out.push(e);
            }
        }
        out
    };
    for e in gone {
        if let Ok(e) = world.get_entity_mut(e) {
            e.despawn();
        }
    }
    let plumes: Vec<(Entity, Plume, DVec3)> = world
        .query::<(Entity, &Plume, &Transform)>()
        .iter(world)
        .map(|(e, p, t)| (e, *p, t.translation))
        .collect();
    for (e, mut p, at) in plumes {
        let first = p.t == 0.0;
        p.t += dt;
        if first {
            // The great white burst out of the muzzle: puffs along the first two metres.
            for i in 0..7 {
                let k = i as f32 / 6.0;
                world.write_message(SmokeEmission {
                    position: at + (p.dir * (0.15 + 1.9 * k)).as_dvec3(),
                    velocity: p.dir * (7.0 * (1.0 - k) + 0.6) + Vec3::Y * 0.4,
                    radius: 0.12 + 0.3 * k,
                    mass_kg: PLUME_KG * (0.6 + 0.6 * k),
                    temperature_c: 160.0,
                    darkness: 0.07,
                });
            }
        } else {
            // Then it keeps coming from the breech and muzzle a while, thinning.
            let left = (1.0 - p.t / PLUME_S).max(0.0);
            world.write_message(SmokeEmission {
                position: at - (p.dir * 0.4).as_dvec3() + DVec3::Y * 0.05,
                velocity: p.dir * 0.4 + Vec3::Y * 0.35,
                radius: 0.1,
                mass_kg: PLUME_KG * 0.6 * left * dt,
                temperature_c: 60.0,
                darkness: 0.1,
            });
        }
        if p.t > PLUME_S {
            world.entity_mut(e).despawn();
        } else {
            world.entity_mut(e).insert(p);
        }
    }
}

// ---------------------------------------------------------------- scripts

fn point(v: &Value) -> Option<DVec3> {
    let a = v.as_array()?;
    Some(DVec3::new(
        a.first()?.as_f64()?,
        a.get(1)?.as_f64()?,
        a.get(2)?.as_f64()?,
    ))
}

/// `rpg.fire`: fires the gun in the hero's hands now (loaded or not: a round from the pouch),
/// at `at` or the view's mark, aimed down the barrel unless `aiming` says otherwise.
fn fire_api(world: &mut World, args: &Value) -> Result<Value, String> {
    let h = hero(world).ok_or("no hero")?;
    let gunner = guns::gunner_of(world, h).ok_or("no gun in hand")?;
    let mut g = world.resource::<Gun>().clone();
    if !g.loaded && !spend(world, h) {
        return Err("no powder rounds".into());
    }
    let aiming = args.get("aiming").and_then(Value::as_bool).unwrap_or(true);
    let mut shot = guns::fire(&gunner, aiming, false);
    if args.get("steady").and_then(Value::as_bool).unwrap_or(true) {
        g.wander = (0.0, 0.0);
        shot.sway_deg = 0.0;
    }
    let to = args.get("at").and_then(point);
    let out = fire_now(world, h, &gunner, &shot, &mut g, to).ok_or("no muzzle")?;
    g.last = Some(out.clone());
    *world.resource_mut::<Gun>() = g;
    Ok(out)
}

pub fn register(app: &mut App) {
    app.init_resource::<Gun>()
        .add_systems(Update, after_shot)
        .register_api(
            "rpg.fire",
            "Fires the gun in the hero's hands at once (a round from the pouch if it isn't \
             loaded): {at?: [x,y,z], aiming? (default true), steady? (default true)} -> \
             {from, to, struck, met, bent, speed_mps, kick_deg}; then it loads again.",
            r#"{"at": [0, 1.2, -20]}"#,
            |world, args: Value| fire_api(world, &args),
        )
        .register_api(
            "rpg.gun_state",
            "The gun in the hero's hands: {} -> {loaded, loading_s, aiming, rounds, last}.",
            "{}",
            |world, _args: Value| {
                let h = hero(world).ok_or("no hero")?;
                let g = world.resource::<Gun>().clone();
                let rounds = rounds_in_pouch(world, h);
                Ok(json!({
                    "loaded": g.loaded,
                    "loading_s": g.loading,
                    "aiming": g.aiming,
                    "rounds": rounds,
                    "last": g.last,
                }))
            },
        );
}

/// The reticle's ring and words while the gun is aimed or loading: the ring as wide as the
/// aim wanders (with the kick), gold when steady and loaded, and filling round while loading.
pub fn sight(world: &mut World, h: Entity) -> Option<(f32, u32, (f32, f32), String)> {
    let out = world.resource::<bows::Arms>().out;
    let gunner = guns::gunner_of(world, h).filter(|_| out)?;
    let g = world.get_resource::<Gun>()?.clone();
    if !(g.aiming || g.loading.is_some()) {
        return None;
    }
    let sway = guns::sway_deg(&gunner, g.aiming, false);
    let px = (12.0 + (sway + g.kick) * 14.0).clamp(14.0, 70.0);
    let rounds = rounds_in_pouch(world, h);
    let (colour, words) = match g.loading {
        Some(left) => {
            let done = (1.0 - left / g.load_s.max(0.1)).clamp(0.0, 1.0);
            (
                0xe8c070c0,
                format!("Loading  {}%", (done * 100.0).round() as u32),
            )
        }
        None if g.loaded && g.kick < 0.5 => (0xf2d27ae8, format!("{}  {rounds}", label(world, h))),
        None => (0xf2ead8c0, format!("{}  {rounds}", label(world, h))),
    };
    let (wy, wp) = g.wander;
    Some((px, colour, (wy, wp + g.kick), words))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::people::Person;
    use bevy_ecs::message::Messages;

    fn world() -> World {
        let mut w = World::new();
        w.init_resource::<Messages<ProjectileTrace>>();
        w.init_resource::<Messages<DamageEvent>>();
        w.init_resource::<Messages<NoiseEvent>>();
        w.init_resource::<Messages<StoryEvent>>();
        w.init_resource::<Messages<MeleeContact>>();
        w.init_resource::<Messages<SkillUse>>();
        w.init_resource::<Messages<MindEffect>>();
        w.init_resource::<Messages<SmokeEmission>>();
        w
    }

    fn shot() -> Shot {
        guns::fire(
            &Gunner {
                gun: "powder_carbine".into(),
                damage: 60.0,
                range_m: 120.0,
                reload_s: 4.0,
                long_gun: true,
                perception: 5,
                firearms: 15,
                ..Default::default()
            },
            true,
            false,
        )
    }

    fn person(w: &mut World, id: &str, at: DVec3) -> Entity {
        w.spawn((Person { id: id.into() }, Transform::from_translation(at)))
            .id()
    }

    #[test]
    fn a_ball_strikes_the_first_body_in_its_way_and_a_piercing_round_goes_on_through() {
        let mut w = world();
        let from = DVec3::new(0.0, 1.4, 0.0);
        let shooter = w.spawn(Transform::from_translation(from)).id();
        let near = person(&mut w, "near", DVec3::new(0.1, 0.0, -15.0));
        let far = person(&mut w, "far", DVec3::new(-0.1, 0.0, -30.0));
        let mark = DVec3::new(0.0, 1.3, -15.0);
        let f = fly_ball(&mut w, shooter, from, Vec3::NEG_Z, &shot(), mark);
        assert_eq!(f.struck, vec![near]);
        assert_eq!(f.met, "body");
        assert!((f.end.z + 15.0).abs() < 0.5, "{}", f.end);
        let hits: Vec<DamageEvent> = w.resource_mut::<Messages<DamageEvent>>().drain().collect();
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].target, hits[0].kind), (near, DamageKind::Pierce));
        assert!(hits[0].amount >= 60.0, "{}", hits[0].amount);
        let mut through = shot();
        through.through_cover = true;
        let f = fly_ball(&mut w, shooter, from, Vec3::NEG_Z, &through, mark);
        assert_eq!(f.struck, vec![near, far]);
        let hits: Vec<DamageEvent> = w.resource_mut::<Messages<DamageEvent>>().drain().collect();
        assert!(
            hits[1].amount < hits[0].amount,
            "it loses some going through"
        );
    }

    #[test]
    fn a_ball_through_a_lantern_shatters_it_and_flies_on() {
        let mut w = world();
        let at = Transform::from_xyz(0.05, 1.4, -6.0);
        let lamp = w
            .spawn((
                Lamp {
                    lit: true,
                    flame: Vec3::ZERO,
                    ..Lamp::lantern()
                },
                at,
                GlobalTransform::from(at),
            ))
            .id();
        let from = DVec3::new(0.0, 1.4, 0.0);
        let shooter = w.spawn(Transform::from_translation(from)).id();
        let f = fly_ball(
            &mut w,
            shooter,
            from,
            Vec3::NEG_Z,
            &shot(),
            DVec3::new(0.0, 1.4, -40.0),
        );
        let l = w.get::<Lamp>(lamp).unwrap();
        assert!(l.broken && !l.lit);
        assert!(f.end.z < -6.5, "it flew on: {}", f.end);
        assert!(f.struck.is_empty());
    }

    #[test]
    fn a_gun_is_a_gun_in_either_hand() {
        let l = Loadout {
            main: ItemClass::Firearm,
            off: ItemClass::None,
            two_handed: true,
        };
        assert!(gun_in(&l));
        assert!(!gun_in(&Loadout::default()));
        let a = along(Vec3::X, Vec3::NEG_Z);
        assert!((a * Vec3::Y - Vec3::NEG_Z).length() < 1e-5);
    }
}
