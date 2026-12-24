//! Bodies on request: the [`BodyRequest`] contract. A module that moves an entity itself (a
//! hiker on a footstep trail, a villager, a pilot) asks for a person or an animal on it; this
//! module gives the entity the paddock's rigs and models, animates them from the entity's own
//! motion, and takes them away again when the request goes.
//!
//! * `human`: one of the fetched Rocketbox people (eight grown-ups from 1.66 to 1.83 m, and a
//!   girl and a boy), with motion-capture locomotion; the generated person of the same outfit
//!   when they aren't fetched. With no height asked, a grown-up by seed at their own height;
//!   asked for a height, a child under 1.5 m or a grown-up near it, by seed, drawn at the
//!   height asked (to 4 cm). Speed blends idle, walk and run; turning leans.
//! * `horse`: the imported horse when fetched (scaled to the requested shoulder height), else
//!   the generated one; its gait picks walk, trot, canter and gallop from the motion. Also
//!   `mare`, `stallion`, `gelding`, `pony` (1.3 m unless asked), `wild_horse` (or
//!   `przewalski`, `takhi`; 1.35 m), `konik` and `fjord`; the coat comes from the kind and the
//!   seed (`build::horse::Coat::of`): a wild horse wears the Przewalski's (dun with a pale
//!   mealy muzzle and belly, dark legs and a stripe down the back), a Konik or Fjord a dun, a
//!   pony or a horse chestnut, bay, black, grey or dun.
//! * `dog`: a furred Labrador-type dog built at the requested withers height (0.56 m when
//!   none is given); its gait picks walk, trot, canter and rotary gallop from the motion.
//! * `spider`: eight procedural legs.
//! * `deer` (or `stag`, `doe`, `fawn`), `wolf`, `boar`, `rabbit` (or `hare`): the wild animals
//!   ([`crate::build::wild`]) at the requested shoulder height (a typical adult when none is
//!   given: 1.2, 0.8, 0.85 and 0.2 m). A deer taller than the typical adult is a stag with
//!   antlers; one under 70% of it a spotted fawn. Their gaits pick walk, trot, canter and
//!   gallop (a rabbit hops and bounds) from the motion; the parameters `graze`, `lie` (or
//!   `rest`), `alert` and `downed` hold a pose, and the triggers `flinch`, `rear` (deer) and
//!   `howl` (wolf) play once ([`crate::actions`]).
//! * `sheep`, `bear` and `rat` (or `brown_rat`, `black_rat`, `house_rat`; 7.5 cm at the
//!   shoulder): a rat walks, trots and gallops; its `graze` sits up to eat from its hands,
//!   `alert` rears up on its hind feet, and the trigger `groom` washes its face.
//! * `fox` (or `red_fox`, `vixen`; 0.4 m): walks, trots, canters and gallops; its
//!   `graze` is mousing (the nose over the grass, listening), `lie` curls it up with its brush
//!   over its nose, `alert` points with a forepaw lifted, and the trigger `pounce` is the
//!   mousing leap (event `pounce_land`; it leaps in place, so the mover carries it
//!   `wild::POUNCE_REACH` m ahead between `POUNCE_LEAP` and `POUNCE_LAND`).
//! * `goat` (or `billy`, `nanny`, `kid`, `domestic_goat`), `chamois` and `ibex` (or
//!   `alpine_ibex`, `steinbock`, `wild_goat`): one goat rig in three breeds
//!   (`wild::GoatBreed`), standing by breed and sex when no height is asked
//!   (`wild::default_height`: a billy ibex 0.94 m, a nanny 0.76; a chamois 0.8 and 0.74; a
//!   domestic goat 0.74 and 0.68; a kid 0.4). The sex comes from the kind or the seed; a
//!   billy wears his breed's full horns and (ibex, goat) a beard. Parameters `graze`, `lie`,
//!   `alert`, `downed`; triggers `flinch` and `rear` (up on its hind legs to clash heads).
//! * Birds ([`crate::build::bird`]; the request's height is the bird's length): `gull`
//!   (`seagull`, `herring_gull`; 0.43 m), `heron` (`grey_heron`; 0.95 m), `raven` (`rook`,
//!   `crow`; 0.62 m), `mallard` (`duck`, `drake`, `mallard_hen`; 0.56 m), `eagle`
//!   (`golden_eagle`; 0.85 m), `vulture` (`griffon_vulture`; 1 m) and `grouse` (`red_grouse`;
//!   0.38 m). Parameters `fly`, `glide`, `hover`, `swim`, `peck`, `alert`, `lie`, `downed`;
//!   triggers `take_off` and `land` (events `lift_off`, `touch_down`).
//!
//! Other kinds get no body (one warning per kind), so the requester's stand-in stays.
//!
//! While a character module draws every [`Appearance`] (`AppearanceBodies` exists), people
//! with an appearance (or asking for one) keep the generated humanoid skeleton, posed as
//! always, but none of this module's meshes once the character module has fitted its own body
//! to them (`BodyFit`): it skins that body to their `SkeletonPose`. Until then the generated
//! mesh stands in.
//!
//! People also get [`HandControls`]: how closed each hand is, from the clips' `grip`, `flex`
//! and `fist` curves and what the hand holds ([`HandGrip`]), so a character module curls the
//! fingers.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, BodyRequest, SkeletonPose};
use engine_world::character::{
    Appearance, AppearanceBodies, AppearanceRequest, BodyFit, HandControls, HandPose, HandShape,
};
use engine_world::{LocomotionMode, LocomotionState, MoveIntent};

use crate::SkinnedMesh;
use crate::animator::{AnimationLibrary, Animator, AnimatorSettings};
use crate::build::dog;
use crate::build::humanoid::{self, Outfit};
use crate::character::{AppliedHumanModel, HumanModel};
use crate::demo::{
    character_model, fetched_path, give_dog_body, give_horse_body, give_humanoid_body,
    give_spider_body, horse_model,
};
use crate::grip::HeldItems;
use crate::horse_model::{AppliedHorseModel, HorseModel};
use crate::ik::FootIk;
use crate::muscle::{MorphWeights, MuscleRig};
use crate::procedural::gait::LeggedGait;
use crate::procedural::spring::SpringChains;
use crate::ragdoll::RagdollRig;
use crate::retarget::{HandGrip, Retarget};
use crate::skin::{SkinPose, SkinnedMeshRenderer};
use crate::xform::smoothing;
use engine_assets::Assets;

/// The fetched people: file name, the generated outfit that stands in for them, standing
/// height (m). Below [`CHILD_HEIGHT`] they are children.
const PEOPLE: [(&str, Outfit, f32); 10] = [
    ("walker", Outfit::Shirt, 1.81),
    ("athlete", Outfit::Athlete, 1.74),
    ("reacher", Outfit::Shirt, 1.82),
    ("lifter", Outfit::Lifter, 1.81),
    ("woman", Outfit::Athlete, 1.66),
    ("mother", Outfit::Athlete, 1.7),
    ("farmer", Outfit::Shirt, 1.8),
    ("elder", Outfit::Shirt, 1.83),
    ("girl", Outfit::Athlete, 1.32),
    ("boy", Outfit::Shirt, 1.25),
];
/// Asked heights under this get a child, drawn at the height asked (m).
pub const CHILD_HEIGHT: f32 = 1.5;
/// How far from a person's own height a request may be and still pick them (m): the one
/// picked is scaled to the height asked, to [`HEIGHT_STEP`].
const HEIGHT_PICK: f32 = 0.08;
/// Asked heights are drawn to the nearest this (m), so a crowd of slightly different heights
/// shares a few loaded models, not one each.
pub const HEIGHT_STEP: f32 = 0.04;
/// Speed at which a person's effort (breathing, arm swing) is full, m/s.
const EFFORT_SPEED: f32 = 4.0;
/// Faster than this between two frames is a teleport, not motion, m/s.
const TELEPORT_SPEED: f32 = 60.0;

/// What a [`BodyRequest`] was answered with.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Body {
    /// The request this body answers; a changed request builds it again.
    pub request: BodyRequest,
    pub kind: BodyKind,
    /// The fetched model it wears (or will once loaded), if any.
    pub model: Option<String>,
    /// Whether the entity had no `AnimationParams` of its own (they go with the body).
    added_params: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyKind {
    Human,
    Horse,
    Dog,
    Spider,
    Wild(crate::build::wild::Wild),
    Bird(crate::build::bird::Bird),
}

/// How a body's entity has been moving, and which animation parameters this module writes.
#[derive(Component, Debug, Clone, Default)]
pub struct BodyMotion {
    last: Option<(DVec3, f32)>,
    /// Horizontal speed, m/s (smoothed).
    pub speed: f32,
    /// Turn rate, rad/s (smoothed; positive turns left).
    pub yaw_rate: f32,
    /// Which way it moves relative to where it faces, radians (smoothed): 0 ahead, positive
    /// to the left, ±π backwards.
    pub heading: f32,
    /// Velocity, m/s (smoothed).
    pub velocity: Vec3,
    /// How fast it speeds up along where it faces, m/s² (smoothed; negative slowing down or
    /// setting off backwards).
    pub accel: f32,
    /// How steeply it climbs (+) or descends (−) as it goes: rise per meter traveled
    /// (smoothed).
    pub grade: f32,
    /// How far crouched, 0..1 (eased toward the contract's `crouch`, a crouching
    /// [`MoveIntent`] or a crouched [`LocomotionMode`]).
    pub crouch: f32,
    /// How far lying down, 0..1 (ramped toward the contract-style `prone` over
    /// [`humanoid::PRONE_SECS`]; 0.5 is on hands and knees).
    pub prone: f32,
    /// How far into the prone firing position, 0..1 (eased in while a rifleman lying down
    /// aims).
    pub prone_aim: f32,
    /// On a ladder: which way it goes (eased toward −1 down or 1 up as it moves) and how
    /// fast against the climbing clip ([`humanoid::LADDER_RISE`] is 1).
    pub ladder_dir: f32,
    pub ladder_pace: f32,
    owners: [Owner; PARAMS.len()],
}

/// Who sets one of a person's animation parameters.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Owner {
    /// This module, from the motion (nothing written yet).
    #[default]
    Motion,
    /// This module, which wrote this value last frame.
    Wrote(f32),
    /// The requester (or anyone else): it was set before the body came, or changed since.
    Others,
}

const PARAMS: [&str; 12] = [
    "speed",
    "turn",
    "move_effort",
    "blocking",
    "heading",
    "accel",
    "grade",
    humanoid::CROUCHED,
    humanoid::PRONED,
    humanoid::PRONE_AIMED,
    humanoid::LADDER_DIR,
    humanoid::LADDER_PACE,
];

/// How quickly a rifleman lying down takes up the firing position or leaves it, s (time
/// constant).
const PRONE_AIM_EASE: f32 = 0.1;

/// How quickly a person drops into a crouch or rises from one, s (time constant).
const CROUCH_EASE: f32 = 0.14;

/// Build bodies for new or changed requests. A normal system that only queues world work
/// when a request changed, so on most frames it runs beside everything else instead of as
/// an exclusive system that waits for the whole schedule to drain.
pub(crate) fn answer_requests(
    mut commands: Commands,
    q: Query<(Entity, &BodyRequest, Option<&Body>), Changed<BodyRequest>>,
) {
    let todo: Vec<(Entity, BodyRequest, bool)> = q
        .iter()
        .filter(|(_, r, body)| body.is_none_or(|b| b.request != **r))
        .map(|(e, r, body)| (e, r.clone(), body.is_some()))
        .collect();
    if todo.is_empty() {
        return;
    }
    commands.queue(move |world: &mut World| {
        for (entity, request, rebuild) in todo {
            // (Despawned, or its request taken away, before the queue ran.)
            if !world
                .get_entity(entity)
                .is_ok_and(|e| e.contains::<BodyRequest>())
            {
                continue;
            }
            let _span = tracing::info_span!("body: answer a request").entered();
            if rebuild {
                strip(world, entity);
            }
            // A generated mesh not built yet is made on a worker (one to three seconds
            // each, so a zone's herd built here held a frame for half a minute); the body
            // goes on when it is in.
            // (Headless runs, tests and tools build at once, as `EngineConfig::off_frame`
            // asks.)
            let off_frame = world
                .get_resource::<EngineConfig>()
                .is_some_and(|c| c.off_frame());
            let job = {
                let _span = tracing::info_span!("body: which mesh").entered();
                mesh_job(&request).filter(|_| off_frame)
            };
            match job {
                Some((key, make)) if !mesh_built(world, &key) => {
                    wait_for_mesh(world, key, make, entity, request)
                }
                _ => build(world, entity, request),
            }
        }
    });
}

type MakeMesh = Box<dyn FnOnce() -> Made + Send>;

/// What a worker makes for a body: its mesh, and for a wild animal of a new size its skeleton
/// and clips (6 to 9 ms a size, which held the frame the herd came in on).
struct Made {
    mesh: SkinnedMesh,
    rig: Option<(crate::Skeleton, Vec<crate::AnimationClip>)>,
}

/// Bodies waiting for their generated mesh, by its asset key (one build each, however many
/// ask for it).
#[derive(Resource, Default)]
struct MeshesBuilding(HashMap<String, Vec<(Entity, BodyRequest)>>);

/// The generated mesh a request's body uses, if it is one this module makes (a person's
/// outfit, a wild animal): its asset key and how to make it.
fn mesh_job(request: &BodyRequest) -> Option<(String, MakeMesh)> {
    use crate::build::wild;
    match request.kind.as_str() {
        "human" | "person" => {
            let (_, outfit) = person(request);
            Some((
                crate::demo::humanoid_mesh_key(outfit).to_string(),
                Box::new(move || Made {
                    mesh: humanoid::mesh(outfit),
                    rig: None,
                }),
            ))
        }
        other if crate::build::bird::Bird::of_kind(other).is_some() => {
            use crate::build::bird;
            let kind = bird::Bird::of_kind(other)?;
            let scale = bird::scale_for(kind, other, request.height);
            let look = bird::Look::of(kind, other, request.seed);
            Some((
                crate::demo::bird_mesh_key(kind, scale, look),
                Box::new(move || {
                    let skeleton = bird::skeleton(kind, scale);
                    let clips = bird::clips(kind, &skeleton, scale);
                    Made {
                        mesh: bird::mesh(kind, scale, look),
                        rig: Some((skeleton, clips)),
                    }
                }),
            ))
        }
        other => {
            let kind = wild::Wild::of_kind(other)?;
            let scale = wild::scale_of(kind, &request.kind, request.height, request.seed);
            let look = wild::Look::of(kind, &request.kind, scale, request.seed);
            Some((
                crate::demo::wild_mesh_key(kind, scale, look),
                Box::new(move || {
                    let skeleton = wild::skeleton(kind, scale);
                    let clips = wild::action_clips(kind, &skeleton, scale);
                    Made {
                        mesh: wild::mesh(kind, scale, look),
                        rig: Some((skeleton, clips)),
                    }
                }),
            ))
        }
    }
}

fn mesh_built(world: &World, key: &str) -> bool {
    world
        .get_resource::<Assets<SkinnedMesh>>()
        .is_some_and(|a| a.loaded_by_key(key).is_some())
}

/// Build `entity`'s body once its mesh `key` is made (queuing the build if no one else
/// already has).
fn wait_for_mesh(
    world: &mut World,
    key: String,
    make: MakeMesh,
    entity: Entity,
    request: BodyRequest,
) {
    let mut building = world.get_resource_or_init::<MeshesBuilding>();
    let waiting = building.0.entry(key.clone()).or_default();
    waiting.push((entity, request));
    if waiting.len() > 1 {
        return;
    }
    engine_core::off_frame::off_frame(
        world,
        format!("anim mesh {key}"),
        make,
        move |world: &mut World, Made { mesh, rig }: Made| {
            if let Some((skeleton, clips)) = rig {
                let mut lib = world.get_resource_or_init::<AnimationLibrary>();
                if !lib.skeletons.contains_key(&skeleton.name) {
                    lib.add_skeleton(skeleton);
                }
                for clip in clips {
                    if !lib.clips.contains_key(&clip.name) {
                        lib.add_clip(clip);
                    }
                }
            }
            world
                .get_resource_or_init::<Assets<SkinnedMesh>>()
                .get_or_insert_keyed(&key, move || mesh);
            let waiting = world
                .get_resource_mut::<MeshesBuilding>()
                .and_then(|mut b| b.0.remove(&key))
                .unwrap_or_default();
            for (entity, request) in waiting {
                // Only if it still asks for this body and hasn't got it (a changed request
                // is answered on its own).
                let current = world.get_entity(entity).ok().and_then(|e| {
                    let asks = e.get::<BodyRequest>()? == &request;
                    let has = e.get::<Body>().is_some_and(|b| b.request == request);
                    (asks && !has).then_some(())
                });
                if current.is_some() {
                    build(world, entity, request);
                }
            }
        },
    );
}

/// Whether a character module draws this person (see the module docs).
fn drawn_elsewhere(world: &World, entity: Entity) -> bool {
    world.contains_resource::<AppearanceBodies>()
        && world
            .get_entity(entity)
            .is_ok_and(|e| e.contains::<Appearance>() || e.contains::<AppearanceRequest>())
}

/// Hide this module's mesh on people a character module draws, once it does: its first
/// build takes a few seconds, and until it has fitted the body ([`BodyFit`]) the generated
/// mesh stands in, so nobody shows as a floating sword.
pub(crate) fn hide_drawn_bodies(
    bodies: Option<Res<AppearanceBodies>>,
    mut q: Query<&mut SkinnedMeshRenderer, (With<Appearance>, With<BodyFit>)>,
) {
    if bodies.is_none() {
        return;
    }
    for mut renderer in &mut q {
        if renderer.visible {
            renderer.visible = false;
        }
    }
}

/// Take the body away from entities whose request was removed (queued, like
/// [`answer_requests`], only when there is one).
pub(crate) fn remove_bodies(
    mut commands: Commands,
    q: Query<Entity, (With<Body>, Without<BodyRequest>)>,
) {
    let gone: Vec<Entity> = q.iter().collect();
    if gone.is_empty() {
        return;
    }
    commands.queue(move |world: &mut World| {
        for entity in gone {
            if world
                .get_entity(entity)
                .is_ok_and(|e| e.contains::<Body>() && !e.contains::<BodyRequest>())
            {
                strip(world, entity);
            }
        }
    });
}

/// Turn each body's motion into its animation parameters (people; animals' gaits measure the
/// motion themselves).
#[allow(clippy::type_complexity)]
pub(crate) fn drive_bodies(
    time: Res<Time>,
    mut q: Query<(
        &Body,
        &GlobalTransform,
        &mut BodyMotion,
        &mut AnimationParams,
        Option<&LocomotionState>,
        Option<&MoveIntent>,
        Option<&LocalTimeScale>,
    )>,
) {
    for (body, gt, mut motion, mut params, locomotion, intent, local) in &mut q {
        let dt = time.delta_for(local);
        let p = gt.translation();
        let f = gt.rotation() * Vec3::NEG_Z;
        let yaw = (-f.x).atan2(-f.z);
        let Some((last_p, last_yaw)) = motion.last.replace((p, yaw)) else {
            continue;
        };
        if dt <= 0.0 {
            continue;
        }
        let measured = ((p - last_p).as_vec3() / dt).with_y(0.0);
        let velocity = locomotion.map_or(measured, |l| l.velocity.with_y(0.0));
        if velocity.length() > TELEPORT_SPEED {
            continue;
        }
        let k = smoothing(dt, 0.15);
        motion.speed += (velocity.length() - motion.speed) * k;
        let was = motion.velocity;
        motion.velocity = was + (velocity - was) * k;
        let forward = ((motion.velocity - was) / dt).dot(f.with_y(0.0).normalize_or_zero());
        motion.accel += (forward - motion.accel) * smoothing(dt, 0.2);
        // Rise per meter along the way: none standing about or in the air (a jump's or a
        // fall's height change is not a slope).
        let horizontal = measured.length();
        let grounded = locomotion.is_none_or(|l| l.grounded);
        let rise = if horizontal > 0.3 && grounded {
            ((p.y - last_p.y) as f32 / dt / horizontal).clamp(-1.5, 1.5)
        } else {
            0.0
        };
        motion.grade += (rise - motion.grade) * smoothing(dt, 0.25);
        let mut turn = yaw - last_yaw;
        turn =
            (turn + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        motion.yaw_rate += (turn / dt - motion.yaw_rate) * smoothing(dt, 0.25);
        // Heading follows the motion; standing still it drifts back to ahead (unseen, as the
        // blends are all standing then) so a person sets off forwards.
        let pi = std::f32::consts::PI;
        let wrap = |a: f32| (a + pi).rem_euclid(std::f32::consts::TAU) - pi;
        let ahead = velocity.dot(f.with_y(0.0).normalize_or_zero());
        let left = velocity.dot(Vec3::new(f.z, 0.0, -f.x).normalize_or_zero());
        let (target, tau) = if velocity.length() > 0.2 {
            (left.atan2(ahead), 0.12)
        } else {
            (0.0, 0.5)
        };
        motion.heading = wrap(motion.heading + wrap(target - motion.heading) * smoothing(dt, tau));
        if body.kind != BodyKind::Human {
            continue;
        }
        // Callers say crouch or not (0 or 1); the body sinks into it and rises out of it.
        let crouching = params.get("crouch") > 0.5
            || intent.is_some_and(|i| i.crouch)
            || locomotion.is_some_and(|l| l.mode == LocomotionMode::Crouch);
        let target = if crouching { 1.0 } else { 0.0 };
        motion.crouch += (target - motion.crouch) * smoothing(dt, CROUCH_EASE);
        if (motion.crouch - target).abs() < 1e-3 {
            motion.crouch = target;
        }
        // Callers say prone or not (0 or 1); the body goes down through hands and knees at a
        // steady pace, and comes up the same way.
        let target = if params.get("prone") > 0.5 { 1.0 } else { 0.0 };
        let step = dt / humanoid::PRONE_SECS;
        motion.prone += (target - motion.prone).clamp(-step, step);
        // Lying down with a long gun, `aim` takes up the firing position.
        let aiming = params.get("aim") > 0.5
            && params.get(crate::build::weapons::RIFLE_CARRY) > 0.5
            && motion.prone > 0.9;
        let target = if aiming { 1.0 } else { 0.0 };
        motion.prone_aim += (target - motion.prone_aim) * smoothing(dt, PRONE_AIM_EASE);
        if (motion.prone_aim - target).abs() < 1e-3 {
            motion.prone_aim = target;
        }
        // Up or down a ladder, at the pace it rises or sinks.
        let rise = motion.velocity.y;
        if rise.abs() > 0.05 {
            motion.ladder_dir += (rise.signum() - motion.ladder_dir) * smoothing(dt, 0.15);
        } else if motion.ladder_dir == 0.0 {
            motion.ladder_dir = 1.0;
        }
        motion.ladder_pace = (rise.abs() / humanoid::LADDER_RISE).clamp(0.25, 3.0);
        let values = [
            Some(motion.speed),
            Some((motion.yaw_rate / 1.2).clamp(-1.0, 1.0)),
            Some((motion.speed / EFFORT_SPEED).clamp(0.0, 1.0)),
            // Holds the graph's block pose while the mover says it blocks.
            locomotion.map(|l| if l.blocking { 1.0 } else { 0.0 }),
            Some(motion.heading),
            Some(accel_param(motion.accel)),
            Some(grade_param(motion.grade)),
            Some(motion.crouch),
            Some(motion.prone),
            Some(motion.prone_aim),
            Some(motion.ladder_dir),
            Some(motion.ladder_pace),
        ];
        for (i, (name, value)) in PARAMS.iter().zip(values).enumerate() {
            let Some(value) = value else {
                continue;
            };
            let current = params.values.get(*name).copied();
            motion.owners[i] = match motion.owners[i] {
                Owner::Wrote(w) if current != Some(w) => Owner::Others,
                Owner::Others => Owner::Others,
                _ => {
                    params.set(name, value);
                    Owner::Wrote(value)
                }
            };
        }
    }
}

/// Fit each person's logic skeleton to the body the character module draws ([`BodyFit`]):
/// their limb lengths, hips and shoulders, so feet plant and hands meet their grips on the
/// drawn proportions instead of the stock humanoid's. People with the same build share one
/// fitted skeleton (named after the build, to the millimetre); the animator is rebuilt on it.
#[allow(clippy::type_complexity)]
pub(crate) fn fit_bodies(
    mut library: ResMut<AnimationLibrary>,
    mut q: Query<
        (&Body, &BodyFit, &mut AnimatorSettings),
        Or<(Changed<BodyFit>, Added<AnimatorSettings>, Added<Body>)>,
    >,
) {
    use std::hash::{Hash, Hasher};
    for (body, fit, mut settings) in &mut q {
        if body.kind != BodyKind::Human
            || !(settings.skeleton == humanoid::SKELETON
                || settings.skeleton.starts_with(FIT_PREFIX))
        {
            continue;
        }
        // The spring chain of the stock ponytail keeps its own offsets (hair is drawn by the
        // character module).
        let joint = |bone: &str| -> Option<Vec3> {
            if bone.starts_with("ponytail") {
                return None;
            }
            let i = fit.names.iter().position(|n| n == bone)?;
            let t = fit.rest.get(i)?.translation;
            t.is_finite().then_some(t)
        };
        let base = humanoid::skeleton();
        if joint("hips").is_none() || joint("hand_r").is_none() || joint("foot_l").is_none() {
            continue;
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for name in base.names.iter() {
            if let Some(p) = joint(name) {
                name.hash(&mut h);
                ((p * 1000.0).round().as_ivec3()).to_array().hash(&mut h);
            }
        }
        let name = format!("{FIT_PREFIX}{:016x}", h.finish());
        if !library.skeletons.contains_key(&name) {
            library.add_skeleton(humanoid::fit_skeleton(&name, joint));
        }
        if settings.skeleton != name {
            settings.skeleton = name;
        }
    }
}

/// Skeletons [`fit_bodies`] fits start with this.
pub const FIT_PREFIX: &str = "humanoid.fit.";

/// Acceleration (m/s²) at which a person leans fully into a start or back into a stop.
pub const FULL_LEAN_ACCEL: f32 = 4.0;

/// Curves that close a person's hands (0..1); the same ones close an imported person's
/// fingers.
const GRIP_CURVES: [&str; 3] = ["grip", "flex", "fist"];

/// Give people their [`HandControls`].
#[allow(clippy::type_complexity)]
pub(crate) fn give_hand_controls(
    mut commands: Commands,
    q: Query<(Entity, &Body), (With<Animator>, Without<HandControls>)>,
) {
    for (e, body) in &q {
        if body.kind == BodyKind::Human {
            commands.entity(e).insert(HandControls::default());
        }
    }
}

/// Write how closed each person's hands are: the closing curves of what they're doing, at
/// least what they hold (closed all the way on a held item).
#[allow(clippy::type_complexity)]
pub(crate) fn hand_controls_system(
    mut q: Query<(
        &Body,
        &Animator,
        Option<&HandGrip>,
        Option<&HeldItems>,
        &mut HandControls,
    )>,
) {
    for (body, animator, held, items, mut out) in &mut q {
        if body.kind != BodyKind::Human || !animator.posed() {
            continue;
        }
        let closed = GRIP_CURVES
            .iter()
            .map(|c| animator.curve(c))
            .fold(0.0, f32::max);
        let mut held = held.map_or([0.0; 2], |h| [h.left, h.right]);
        if let Some(items) = items {
            for (side, handle) in items.hands.iter().enumerate() {
                if handle.is_some() {
                    held[side] = 1.0;
                }
            }
        }
        // (A hand held closes on its own: `grip_l`, `grip_r`.)
        for (side, h) in held.iter_mut().enumerate() {
            *h = h.max(animator.curve(crate::retarget::GRIP_SIDED[side]));
        }
        let grip = held.map(|h| closed.max(h).clamp(0.0, 1.0));
        let fist = animator.curve("fist");
        let hands = [0, 1].map(|side| {
            let right = Some(side == 1);
            let shaped = [
                crate::retarget::sided_curve(animator, crate::retarget::OPEN_CURVES, right),
                crate::retarget::sided_curve(animator, crate::retarget::POINT_CURVES, right),
            ];
            hand_pose(items, side, grip[side], fist, shaped)
        });
        if out.grip != grip || out.hands != hands {
            out.grip = grip;
            out.hands = hands;
        }
    }
}

/// The hand pose library shape for one hand: closed on what it holds (a shield's strap, a
/// bow's grip, a handle of its own radius), else a fist as far as the `fist` curve says, a
/// grip as far as the other closing curves do, pointing or flat as far as the `point` and
/// `open` curves do (`shaped`: open, point), or relaxed (the natural cascade).
fn hand_pose(
    items: Option<&HeldItems>,
    side: usize,
    grip: f32,
    fist: f32,
    shaped: [f32; 2],
) -> HandPose {
    if let Some(items) = items
        && let Some(handle) = items.hands[side]
    {
        let preset = items.presets[side].as_str();
        let shape = if preset.contains("shield") {
            HandShape::ShieldStrap
        } else if preset.contains("bow") {
            HandShape::Bow
        } else {
            HandShape::PowerGrip
        };
        return HandPose {
            shape,
            weight: 1.0,
            handle_radius_m: handle.radius,
            curl: None,
        };
    }
    if fist > 0.01 && fist >= grip - 1e-3 {
        return HandPose {
            shape: HandShape::Fist,
            weight: fist.min(1.0),
            ..Default::default()
        };
    }
    let [open, point] = shaped;
    for (shape, w) in [(HandShape::Point, point), (HandShape::Open, open)] {
        if w > 0.01 && w > grip.max(fist) {
            return HandPose {
                shape,
                weight: w.min(1.0),
                ..Default::default()
            };
        }
    }
    if grip > 0.01 {
        return HandPose {
            shape: HandShape::PowerGrip,
            weight: grip.min(1.0),
            handle_radius_m: crate::grip::STANDARD_RADIUS,
            curl: None,
        };
    }
    HandPose {
        shape: HandShape::Relaxed,
        weight: 1.0,
        ..Default::default()
    }
}

/// The `accel` animation parameter (−1..1) for an acceleration along the facing, m/s².
pub fn accel_param(accel: f32) -> f32 {
    (accel / FULL_LEAN_ACCEL).clamp(-1.0, 1.0)
}

/// Rise per meter at which a person takes a climb (or a descent) fully: about a flight of
/// stairs.
pub const FULL_GRADE: f32 = 0.35;

/// The `grade` animation parameter (−1 down a flight of stairs .. 1 up one) for a rise per
/// meter traveled.
pub fn grade_param(rise: f32) -> f32 {
    (rise / FULL_GRADE).clamp(-1.0, 1.0)
}

impl BodyMotion {
    /// Parameters already set on the entity stay with whoever set them.
    fn new(params: Option<&AnimationParams>) -> Self {
        let mut motion = Self::default();
        for (owner, name) in motion.owners.iter_mut().zip(PARAMS) {
            if params.is_some_and(|p| p.values.contains_key(name)) {
                *owner = Owner::Others;
            }
        }
        motion
    }
}

fn build(world: &mut World, entity: Entity, request: BodyRequest) {
    let kind = match request.kind.as_str() {
        "human" | "person" => BodyKind::Human,
        k if crate::build::horse::KINDS.contains(&k) => BodyKind::Horse,
        "dog" => BodyKind::Dog,
        "spider" => BodyKind::Spider,
        other if crate::build::wild::Wild::of_kind(other).is_some() => {
            BodyKind::Wild(crate::build::wild::Wild::of_kind(other).expect("a wild kind"))
        }
        other if crate::build::bird::Bird::of_kind(other).is_some() => {
            BodyKind::Bird(crate::build::bird::Bird::of_kind(other).expect("a bird kind"))
        }
        other => {
            static WARNED: Mutex<Option<HashSet<String>>> = Mutex::new(None);
            let mut warned = WARNED.lock().unwrap_or_else(|e| e.into_inner());
            if warned.get_or_insert_default().insert(other.to_string()) {
                tracing::warn!(
                    "body request: no {other:?} body yet (human, horse, dog, spider, deer, \
                     wolf, boar, rabbit, sheep, bear, rat, fox, goat, chamois, ibex, gull, heron, \
                     raven, mallard, eagle, vulture and grouse are built); the stand-in stays"
                );
            }
            return;
        }
    };
    let Ok(e) = world.get_entity(entity) else {
        return;
    };
    let params = e.get::<AnimationParams>().cloned();
    let model = match kind {
        BodyKind::Human => {
            let _span = tracing::info_span!("body: person").entered();
            let (mut model, outfit) = {
                let _span = tracing::info_span!("body: person: which").entered();
                person(&request)
            };
            if drawn_elsewhere(world, entity) {
                model = None;
            }
            {
                let _span = tracing::info_span!("body: person: give body").entered();
                give_humanoid_body(world, entity, outfit);
            }
            if let Some(m) = &model {
                world.entity_mut(entity).insert(m.clone());
            }
            model.map(|m| m.path)
        }
        BodyKind::Horse => {
            let model = horse(&request);
            let coat = crate::build::horse::Coat::of(&request.kind, request.seed);
            give_horse_body(world, entity, model.clone(), coat);
            model.map(|m| m.path)
        }
        BodyKind::Dog => {
            let height = request.height.unwrap_or(dog::WITHERS);
            give_dog_body(world, entity, dog::scale_for_height(height));
            None
        }
        BodyKind::Spider => {
            give_spider_body(world, entity);
            None
        }
        BodyKind::Bird(bird) => {
            let _span = tracing::info_span!("body: bird").entered();
            use crate::build::bird as b;
            let scale = b::scale_for(bird, &request.kind, request.height);
            let look = b::Look::of(bird, &request.kind, request.seed);
            crate::demo::give_bird_body(world, entity, bird, scale, look);
            None
        }
        BodyKind::Wild(wild) => {
            let _span = tracing::info_span!("body: wild animal").entered();
            let scale =
                crate::build::wild::scale_of(wild, &request.kind, request.height, request.seed);
            let look = crate::build::wild::Look::of(wild, &request.kind, scale, request.seed);
            crate::demo::give_wild_body(world, entity, wild, scale, look);
            // A model file (from a 3D generator) on the animal's rig.
            if let Some(path) = request.model.as_ref().and_then(|p| {
                crate::demo::fetched_path(p)
                    .or_else(|| std::path::Path::new(p).exists().then(|| p.clone()))
            }) {
                world
                    .entity_mut(entity)
                    .insert(crate::animal_model::AnimalModel {
                        path,
                        kind: request.kind.clone(),
                        scale,
                    });
            }
            None
        }
    };
    let motion = BodyMotion::new(params.as_ref());
    world.entity_mut(entity).insert((
        Body {
            request,
            kind,
            model,
            added_params: params.is_none(),
        },
        motion,
    ));
}

/// The fetched person a request asks for (if fetched) and the generated outfit standing in.
fn person(request: &BodyRequest) -> (Option<HumanModel>, Outfit) {
    if let Some(path) = &request.model {
        let stem = std::path::Path::new(path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        if let Some(&(name, outfit, own)) = PEOPLE.iter().find(|p| p.0 == stem) {
            let height = drawn_height(request.height, own);
            return (
                character_model(name).map(|m| HumanModel { height, ..m }),
                outfit,
            );
        }
        let model = fetched_path(path)
            .or_else(|| std::path::Path::new(path).exists().then(|| path.clone()))
            .map(|p| {
                let clip =
                    |c: &str| fetched_path(&format!("anim/clips/m_{c}.glb")).unwrap_or_default();
                HumanModel {
                    idle: clip("idle_neutral_01"),
                    walk: clip("walk_neutral_01"),
                    run: clip("run_neutral_01"),
                    moves: crate::demo::moves("m"),
                    height: request.height,
                    ..HumanModel::new(p)
                }
            });
        if model.is_none() {
            tracing::warn!(
                "body request: model {path} isn't fetched; a generated person stands in"
            );
        }
        return (model, Outfit::Shirt);
    }
    let fetched: Vec<_> = PEOPLE
        .iter()
        .filter(|p| crate::demo::character_fetched(p.0))
        .collect();
    let (name, outfit, height) = pick_person(request, &fetched);
    let model = character_model(name).map(|m| HumanModel { height, ..m });
    (model, outfit)
}

/// Who answers a human request with no model, among the fetched people (all of them when
/// none is, so the generated stand-in still follows the pick), and the height to draw them
/// at (`None`: their own). A child for a height under [`CHILD_HEIGHT`] (any, by seed), else a
/// grown-up by seed among those within [`HEIGHT_PICK`] of the height asked (or the nearest);
/// either scaled to the height asked.
fn pick_person(
    request: &BodyRequest,
    fetched: &[&(&'static str, Outfit, f32)],
) -> (&'static str, Outfit, Option<f32>) {
    let all: Vec<_> = PEOPLE.iter().collect();
    let pool = if fetched.is_empty() {
        &all[..]
    } else {
        fetched
    };
    let child = |h: f32| h < CHILD_HEIGHT;
    let want = request
        .height
        .map(|h| (h / HEIGHT_STEP).round() * HEIGHT_STEP);
    let of_age: Vec<_> = pool
        .iter()
        .filter(|p| child(p.2) == want.is_some_and(child))
        .copied()
        .collect();
    let of_age = if of_age.is_empty() {
        pool.to_vec()
    } else {
        of_age
    };
    let near: Vec<_> = match want {
        // Any child will do for a child (they grow at all rates): scaled to it.
        Some(h) if child(h) => of_age,
        Some(h) => {
            let close: Vec<_> = of_age
                .iter()
                .filter(|p| (p.2 - h).abs() <= HEIGHT_PICK)
                .copied()
                .collect();
            if close.is_empty() {
                let nearest = of_age
                    .iter()
                    .min_by(|a, b| (a.2 - h).abs().total_cmp(&(b.2 - h).abs()))
                    .copied();
                nearest.into_iter().collect()
            } else {
                close
            }
        }
        None => of_age,
    };
    let &(name, outfit, own) = near[request.seed as usize % near.len()];
    (name, outfit, drawn_height(want, own))
}

/// The height to draw a fetched person at: the height asked when it is off their own, else
/// their own. (Always given: some files stand at another height, the children's at a
/// grown-up's.)
fn drawn_height(want: Option<f32>, own: f32) -> Option<f32> {
    Some(
        want.filter(|h| (h - own).abs() > HEIGHT_STEP * 0.5)
            .unwrap_or(own),
    )
}

/// The imported horse, scaled to the requested shoulder height, if fetched.
fn horse(request: &BodyRequest) -> Option<HorseModel> {
    let mut model = match &request.model {
        // A fetched file, or one on disk (a generator's horse).
        Some(path) => HorseModel {
            path: fetched_path(path)
                .or_else(|| std::path::Path::new(path).exists().then(|| path.clone()))?,
            ..Default::default()
        },
        None => horse_model()?,
    };
    let kind = request.kind.as_str();
    model.coat = crate::build::horse::Coat::of(kind, request.seed);
    let withers = match request.height {
        Some(h) => Some(h),
        None if kind == "horse" => None,
        None => Some(crate::build::horse::withers_for(kind)),
    };
    if let Some(h) = withers {
        model.scale = (h / crate::horse_model::FILE_WITHERS).clamp(0.3, 1.5);
    }
    Some(model)
}

/// Remove everything a body added, leaving the entity as the requester made it.
fn strip(world: &mut World, entity: Entity) {
    let Ok(mut e) = world.get_entity_mut(entity) else {
        return;
    };
    if e.get::<Body>().is_some_and(|b| b.added_params) {
        e.remove::<AnimationParams>();
    }
    e.remove::<(
        Body,
        BodyMotion,
        HumanModel,
        AppliedHumanModel,
        HorseModel,
        AppliedHorseModel,
        Retarget,
        AnimatorSettings,
        Animator,
        SkeletonPose,
        SkinnedMeshRenderer,
        SkinPose,
        MorphWeights,
        MuscleRig,
        HandControls,
    )>();
    e.remove::<(
        FootIk,
        SpringChains,
        crate::autorig::skirt::SkirtDrive,
        LeggedGait,
        RagdollRig,
    )>();
    e.remove::<(
        crate::animal_model::AnimalModel,
        crate::animal_model::AppliedAnimalModel,
    )>();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(height: Option<f32>, seed: u64) -> (&'static str, Option<f32>) {
        let mut r = BodyRequest::human(seed);
        r.height = height;
        let (name, _, h) = pick_person(&r, &[]);
        (name, h)
    }

    fn own(name: &str) -> f32 {
        PEOPLE.iter().find(|p| p.0 == name).unwrap().2
    }

    #[test]
    fn a_child_height_gets_a_child_drawn_at_that_height() {
        for seed in 0..12 {
            for asked in [1.12, 1.2, 1.3, 1.38] {
                let (name, h) = pick(Some(asked), seed);
                assert!(own(name) < CHILD_HEIGHT, "{asked} m picked {name}");
                let drawn = h.unwrap_or(own(name));
                assert!(
                    (drawn - asked).abs() <= HEIGHT_STEP * 0.5 + 1e-4,
                    "{name} at {drawn}"
                );
            }
            // No height asked: always a grown-up at their own height.
            let (name, h) = pick(None, seed);
            assert!(
                own(name) >= CHILD_HEIGHT && h == Some(own(name)),
                "{name} {h:?}"
            );
            // A grown-up's height: a grown-up near it, scaled to it.
            let (name, h) = pick(Some(1.6), seed);
            assert!(own(name) >= CHILD_HEIGHT && (own(name) - 1.6).abs() <= HEIGHT_PICK);
            assert!(h.is_some_and(|h| (h - 1.6).abs() < 1e-4), "{name} {h:?}");
        }
        // Both children answer, by seed; at the girl's own height she is drawn at it (her
        // file stands at a grown-up's).
        let names: Vec<_> = (0..8).map(|s| pick(Some(1.28), s).0).collect();
        assert!(
            names.contains(&"girl") && names.contains(&"boy"),
            "{names:?}"
        );
        let girl = (0..8).map(|s| pick(Some(1.32), s)).find(|p| p.0 == "girl");
        assert_eq!(girl, Some(("girl", Some(1.32))));
    }
}
