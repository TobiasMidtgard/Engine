#![doc = include_str!("../README.md")]

pub mod actions;
pub mod alarm;
pub mod animal_model;
pub mod animator;
pub mod attach;
pub mod autorig;
pub mod body;
pub mod brigade;
pub mod build;
pub mod busk;
pub mod bvh;
pub mod camp;
pub mod carry;
pub mod character;
pub mod clip;
pub mod combat;
pub mod course;
pub mod crafts;
pub mod cut_free;
pub mod delve;
pub mod demo;
pub mod dining;
pub mod doors;
pub mod drag;
pub mod escort;
pub mod evening;
pub mod events;
pub mod face;
pub mod fallen;
pub mod fields;
pub mod fighter;
pub mod first_aid;
pub mod first_person;
pub mod footwork;
pub mod freeflow;
pub mod frisk;
pub mod fur_coat;
pub mod gestures;
pub mod graph;
pub mod greet;
pub mod grip;
pub mod haul;
pub mod hawk;
pub mod hip;
pub mod hit;
pub mod horse_model;
pub mod hunt;
pub mod hurt;
pub mod idles;
pub mod ik;
pub mod import;
pub mod inn;
pub mod knockdown;
pub mod lamp;
pub mod limewash;
pub mod market;
pub mod merry;
pub mod mocap;
pub mod model;
pub mod motion;
pub mod muscle;
pub mod nip;
pub mod paired;
pub mod parkour;
pub mod piggyback;
pub mod pike;
pub mod procedural;
pub mod props;
pub mod quay;
pub mod ragdoll;
pub mod retarget;
pub mod ride;
pub mod rites;
pub mod search;
mod shift;
pub mod shop;
pub mod shoulders;
pub mod shower;
pub mod shuttle;
pub mod skeleton;
pub mod skin;
pub mod smithy;
pub mod snow;
pub mod stream;
pub mod stretcher;
pub mod strip;
pub mod stunt;
pub mod support;
pub mod swim;
pub mod takedown;
pub mod talk;
pub mod tend;
pub mod tie;
pub mod tools;
pub mod town;
pub mod traps;
pub mod validate;
pub mod wade;
pub mod warp;
pub mod wary;
pub mod water;
pub mod wounds;
pub mod xform;
pub mod yardwork;

pub use animator::{AnimationLibrary, Animator, AnimatorSettings, PoseEdit, SETTLE};
pub use attach::{BoneAttachment, Hang};
pub use body::{Body, BodyKind, BodyMotion};
pub use character::{HumanModel, HumanModels};
pub use clip::AnimationClip;
pub use face::{Face, FaceControls, FaceRig};
pub use freeflow::Freeflow;
pub use graph::{AnimGraph, NodeDef};
pub use hit::HitReaction;
pub use horse_model::{HorseModel, HorseModels};
pub use hurt::{Hurt, HurtRegion};
pub use ik::{FootIk, IkShape, IkSurface, LegIk, LookAt, Reach, ReachIk};
pub use knockdown::{Knockdown, KnockdownPhase};
pub use muscle::{MorphWeights, Muscle, MuscleDriver, MuscleRig};
pub use procedural::gait::{GaitLeg, GaitStage, LeggedGait};
pub use procedural::spring::{SpringChainDef, SpringChains, SpringCollider};
pub use procedural::vehicle::{VehicleRig, WheelRig};
pub use ragdoll::{PhysicalBlend, PhysicalPulse, RagdollDef, RagdollPart, RagdollRig, RagdollTone};
pub use retarget::{HandGrip, HandRig, Retarget, RetargetMap, Retargeter};
pub use skeleton::Skeleton;
pub use skin::feature::SkinningFeature;
pub use skin::{SkinMaterial, SkinPose, SkinnedMesh, SkinnedMeshRenderer};
pub use warp::LocomotionWarp;

use engine_assets::AssetAppExt;
use engine_core::prelude::*;
use engine_core::registry::resolve_entity;
use engine_render::RenderAppExt;
use engine_world::animation::{AnimationEvent, AnimationParams, AnimationTrigger};
use engine_world::{GroundContact, NoiseEvent};
use serde_json::{Value, json};

/// Order of the animation systems.
///
/// In `Update` (after gameplay logic has moved things): [`AnimSet::Setup`] builds animators
/// and queues triggers, [`AnimSet::Graph`] advances clips and graphs (and applies root
/// motion). In `PostUpdate`, once world transforms are final: [`AnimSet::Procedural`] (gaits,
/// vehicle suspension, spring chains), [`AnimSet::Ik`] (feet, look-at, reach),
/// [`AnimSet::Ragdoll`] (physical bodies take over the pose), [`AnimSet::Muscles`], then
/// [`AnimSet::Output`] publishes `SkeletonPose`, skinning matrices, bone attachments and
/// events.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnimSet {
    Setup,
    Graph,
    Procedural,
    Ik,
    Ragdoll,
    Muscles,
    Output,
}

/// Skeletal and procedural animation: clips, blend graphs and state machines, IK, legged
/// gaits, vehicle rigs, spring chains, muscles, GPU skinning with cloth tension.
pub struct AnimationPlugin;

impl Plugin for AnimationPlugin {
    fn build(&self, app: &mut App) {
        // `ANIM_POSE_AUDIT=<file>`: check every humanoid's pose and write the worst values.
        if let Some(audit) = validate::PoseAudit::from_env() {
            app.insert_resource(audit);
        }
        app.init_resource::<AnimationLibrary>()
            .init_resource::<combat::AttackSets>()
            .init_resource::<grip::GripPresets>()
            .init_resource::<ik::IkSurfaces>()
            .init_resource::<ragdoll::RagdollDefs>()
            .init_resource::<water::Throws>()
            .init_resource::<market::InHand>()
            .init_resource::<rites::Rites>()
            .init_resource::<town::Town>()
            .init_resource::<fields::Fields>()
            .init_resource::<haul::Hauling>()
            .init_resource::<lamp::Lamplighting>()
            .init_resource::<busk::Busking>()
            .init_resource::<nip::Nipping>()
            .init_asset::<SkinnedMesh>()
            // Written and read here; registering them again is a no-op with WorldPlugin.
            .add_message::<AnimationTrigger>()
            .add_message::<AnimationEvent>()
            .add_message::<GroundContact>()
            .add_message::<NoiseEvent>()
            .add_message::<engine_world::physics::ContactEvent>()
            .add_render_feature(SkinningFeature::default());
        register_types(app);
        register_api(app);
        talk::register_api(app);
        demo::register(app);

        app.configure_sets(
            Update,
            (AnimSet::Setup, AnimSet::Graph)
                .chain()
                .after(UpdateSet::Logic)
                .before(UpdateSet::Camera),
        )
        .configure_sets(
            PostUpdate,
            (
                AnimSet::Procedural,
                AnimSet::Ik,
                AnimSet::Ragdoll,
                AnimSet::Muscles,
                AnimSet::Output,
            )
                .chain()
                .in_set(UpdateSet::AfterPropagate),
        )
        .add_systems(
            Update,
            (
                // Two groups, each ignoring its own systems' commands, so the setup needs one
                // sync point in the middle rather than one after each system that spawns or
                // inserts (each waits for every system running): bodies, models and the parts
                // later stages want (warp state, ragdoll rigs, faces, hand controls) land
                // between the groups, what the second queues lands before `AnimSet::Graph`.
                // None of these is exclusive, so on a frame with nothing to build they run
                // beside other modules' systems instead of draining the schedule.
                (
                    (
                        body::remove_bodies,
                        body::answer_requests,
                        character::load_human_models,
                        horse_model::load_horse_models,
                        animal_model::load_animal_models,
                        warp::add_warps,
                        ragdoll::add_rigs,
                        face::give_appearance_faces,
                        body::give_hand_controls,
                        parkour::give_parkour,
                        actions::give_animal_actions,
                        fighter::arm_fighters,
                        talk::give_talkers,
                        first_person::give_first_person,
                    )
                        .chain_ignore_deferred(),
                    (
                        body::fit_bodies,
                        animator::build_animators,
                        fighter::drive_fighters,
                        animator::queue_triggers,
                        freeflow::pick_targets,
                        combat::run_attacks,
                        fighter::publish_windows,
                        fighter::show_props,
                        paired::hold_pairs,
                        combat::evade_strikes,
                        footwork::step_footwork,
                        (model::spawn_rig_models, model::despawn_orphan_parts),
                        body::drive_bodies,
                        talk::talk_system,
                        (parkour::sense_parkour, swim::sense_swim),
                        actions::run_animal_actions,
                        body::hide_drawn_bodies,
                    )
                        .chain_ignore_deferred(),
                )
                    .chain()
                    .in_set(AnimSet::Setup),
                // After the game's logic set the merrymaking, before the graph plays it.
                merry::ease_merry.in_set(AnimSet::Setup),
                // Caught in a shower: the hand over the head, shaking off, feeling for rain.
                (shower::play_shower, shower::ease_shower)
                    .chain()
                    .in_set(AnimSet::Setup),
                // Shop fronts: the shutter, the board, and carrying home what was bought.
                (shop::play_shop, shop::ease_shop)
                    .chain()
                    .in_set(AnimSet::Setup),
                // Sitting out of an evening: the stool under the arm, the children called in.
                // On horseback after it: the seat through the gaits, mounting, whistling. Then
                // the crafts, limewashing, the wilds, tending hurts and the quay.
                (
                    evening::play_evening,
                    evening::ease_evening,
                    ride::play_ride,
                    ride::ease_ride,
                    crafts::play_crafts,
                    crafts::ease_crafts,
                    limewash::play_limewash,
                    limewash::ease_limewash,
                    hunt::play_hunt,
                    hunt::ease_hunt,
                    tend::play_tend,
                    tend::ease_tend,
                    quay::play_quay,
                    quay::ease_quay,
                )
                    .chain()
                    .in_set(AnimSet::Setup),
                // In caves and dungeons: the torch, mining, picking locks, chests and levers.
                (delve::play_delve, delve::ease_delve)
                    .chain()
                    .in_set(AnimSet::Setup),
                // The smithy and the still room: the anvil, the bellows, the mortar, the flask.
                (smithy::play_smithy, smithy::ease_smithy)
                    .chain()
                    .in_set(AnimSet::Setup),
                // A snow day: rolling, packing, snowballs and a ball lifted onto a snowman.
                (snow::play_snow, snow::ease_snow)
                    .chain()
                    .in_set(AnimSet::Setup),
                // Stealth takedowns: the attacker's side over its body, and the dagger.
                (takedown::play_takedown, takedown::show_dagger)
                    .chain()
                    .in_set(AnimSet::Setup),
                (
                    // Traps: setting, taking back, a decoy wound, a foot caught, a cage.
                    (traps::play_traps, traps::ease_traps).chain(),
                    // Carrying a body over the shoulder: the carrier's lift, put-down, dump.
                    (carry::play_carry, carry::ease_carry).chain(),
                    // A child on the shoulders: the carrier's hands up to its shins.
                    (shoulders::play_shoulders, shoulders::ease_shoulders).chain(),
                    // A child on the back: the carrier's lean and hands under its knees.
                    (piggyback::play_piggyback, piggyback::ease_piggyback).chain(),
                    // A small child on the hip: the carrier's left arm under it.
                    (hip::play_hip, hip::ease_hip).chain(),
                    // Dragging a body clear by the armpits: the dragger's grab and let-go.
                    drag::play_drag,
                    // Rolling a body on its side over onto its face.
                    fallen::play_roll_over,
                    // Helping the hurt up and along, an arm over the shoulders.
                    (support::play_support, support::ease_support).chain(),
                    // A pike pole held and heaved (a house raising's bents).
                    (pike::play_pike, pike::ease_pike).chain(),
                    // Searching after a noise: wary, listening, looking round, under, in.
                    (search::play_search, search::ease_search).chain(),
                )
                    .in_set(AnimSet::Setup),
                (
                    (inn::ease_inn, inn::play_brawls),
                    // Raising the alarm: a shout, a horn, the bell, a sleeper woken; the lantern.
                    (alarm::play_alarm, alarm::show_alarm, alarm::ease_lantern).chain(),
                    // Fighting a fire: the bucket chain's hand-on, the wet sack.
                    (brigade::play_brigade, brigade::ease_brigade).chain(),
                    // A stretcher carried by two: the lift, the set-down, each end's hold.
                    (stretcher::play_stretcher, stretcher::ease_stretcher).chain(),
                    // A double take; hands up to back away or give up.
                    (wary::play_wary, wary::ease_wary).chain(),
                    // Taking a cloak off a body on its back: the stripper's side, the cloak's hands.
                    (strip::play_strip, strip::note_cloak).chain(),
                    // First aid: binding a thigh, giving water; the bandage stays tied.
                    (first_aid::play_first_aid, first_aid::note_bandage).chain(),
                    // Patting down a body on its back; the purse changes hands.
                    (frisk::play_frisk, frisk::note_purse).chain(),
                    // Tying a captive's wrists; the rope stays knotted.
                    (tie::play_tie, tie::note_rope).chain(),
                    // Hauling a tied captive up and marching it off; tied arms walking.
                    (escort::play_escort, escort::ease_escort).chain(),
                    // Cutting a captive free: the rescuer's side; the rope comes off.
                    (cut_free::play_cut, cut_free::note_cut).chain(),
                    // At a door: knocking, unlocking, pushing it open; the key in hand.
                    (doors::play_door, doors::show_key).chain(),
                    // Greetings and gestures: a handshake, an embrace; pointing, shrugging,
                    // nodding; arms crossed, hands on hips (and wading and the stream after the camp).
                    (
                        greet::play_greet,
                        gestures::play_gestures,
                        gestures::ease_gestures,
                        dining::play_meals,
                        dining::dine,
                        idles::play_fidgets,
                        idles::fidget,
                        camp::play_camp,
                        camp::camp,
                        wade::wade,
                        stream::play_stream,
                    )
                        .chain(),
                )
                    .in_set(AnimSet::Setup),
                // By the water: a throw empties the skipper's hand before the easing reads it.
                (water::play_water, water::ease_water)
                    .chain()
                    .in_set(AnimSet::Setup),
                (
                    market::play_market,
                    market::ease_market,
                    rites::play_rites,
                    rites::ease_rites,
                    town::play_town,
                    town::ease_town,
                    fields::play_fields,
                    fields::ease_fields,
                    haul::play_haul,
                    haul::ease_haul,
                    lamp::play_lamp,
                    lamp::ease_lamp,
                    busk::play_busk,
                    busk::ease_busk,
                    nip::play_nip,
                    nip::ease_nip,
                    yardwork::play_yardwork,
                    yardwork::ease_yardwork,
                    hawk::play_hawk,
                    hawk::ease_hawk,
                )
                    .chain()
                    .in_set(AnimSet::Setup),
                animator::evaluate_animators.in_set(AnimSet::Graph),
                // After the graph fires the throws, before the balls are placed by them.
                // A cloak spread under a lying body, laid from this frame's pose (its
                // Transform only: the frame's propagation places it).
                (busk::keep_the_beat, strip::lay_cloaks).after(AnimSet::Graph),
                fur_coat::export_fur_coats.after(AnimSet::Graph),
                // After the graph so the events it fires aren't cleared before they are
                // published; `downed` takes effect the next frame.
                ragdoll::down_without_physics.after(AnimSet::Graph),
                // Over the game's own camera, from last frame's heads.
                talk::conversation_camera_system.after(UpdateSet::Camera),
                // Over the game's camera too, at the eyes; a conversation shot wins.
                first_person::first_person_camera
                    .after(UpdateSet::Camera)
                    .before(talk::conversation_camera_system),
                props::fly_arrows,
            ),
        )
        .add_systems(
            PostUpdate,
            (
                (
                    ik::gather_surfaces,
                    (
                        procedural::gait::gait_system,
                        procedural::vehicle::vehicle_rig_system,
                    ),
                    (
                        autorig::skirt::skirt_drive_system,
                        procedural::spring::spring_chain_system,
                    )
                        .chain(),
                    // Blows insert reactions (`HitReaction`, `Hurt`, `Knockdown`) the systems
                    // after them read this frame: one sync point for both; what knockdowns
                    // insert (ragdoll weight, tone, pushes) lands at the one before the IK.
                    // (PostUpdate's animation stages need three in all; they were nine.) The
                    // wound pose's first `WoundPose` insert shares that sync point too.
                    (wounds::wound_pose, hit::take_hits, hurt::take_hurts).chain_ignore_deferred(),
                    (
                        knockdown::knockdown_system,
                        hit::stagger_system,
                        hit::publish_knockback,
                        hit::flinch_system,
                        hurt::hurt_system,
                    )
                        .chain_ignore_deferred(),
                )
                    .chain()
                    .in_set(AnimSet::Procedural),
                (
                    // Pelvis and legs, then arms aiming, then hands on what they hold, then
                    // the head: later chains hang off bones earlier ones moved (a two-hand
                    // grip after the strike's aim, or the off hand drifts).
                    validate::heal_poses,
                    warp::warp_system,
                    ik::foot_ik_system,
                    parkour::wall_ik,
                    actions::reach_heads,
                    combat::aim_strikes,
                    ik::reach_ik_system,
                    merry::join_hands,
                    rites::link_arms,
                    market::stocks_hands,
                    talk::talk_body,
                    ik::look_at_system,
                    first_person::first_person_body,
                )
                    .chain()
                    .in_set(AnimSet::Ik),
                // Spawned and despawned parts land at the end of the frame: nothing after
                // the ragdoll stage looks at them.
                (
                    ragdoll::ragdoll_system,
                    (ragdoll::despawn_orphan_parts, ragdoll::ragdoll_impacts),
                )
                    .chain_ignore_deferred()
                    .in_set(AnimSet::Ragdoll),
                muscle::muscle_system.in_set(AnimSet::Muscles),
                (
                    grip::apply_grip_presets,
                    (wounds::sever_parts, first_person::hide_heads),
                    animator::publish_pose,
                    retarget::retarget_poses,
                    validate::audit_poses,
                    face::face_system,
                    (face::appearance_face_system, body::hand_controls_system),
                    (
                        skin::update_skin_poses,
                        attach::attachment_system,
                        events::emit_events,
                    ),
                    (props::bow_string_system, props::rifle_mag_system),
                )
                    .chain()
                    .in_set(AnimSet::Output),
                // Unordered, so its Commands add no sync point to the output chain: a new
                // body's PoseCheck lands at the frame's end and is audited from the next frame.
                validate::add_pose_checks.in_set(AnimSet::Output),
                // Unordered too: a tool taken up shows from the next frame.
                tools::take_up_tools.in_set(AnimSet::Output),
                // And a cloak worn or bundled in the hand; a bandage, its roll, a flask; a purse; rope.
                (
                    strip::dress_cloaks,
                    first_aid::dress_aid,
                    frisk::dress_purses,
                    tie::dress_ropes,
                )
                    .in_set(AnimSet::Output),
                shift::follow_world_shifts.in_set(engine_world::WorldShiftSet::Apply),
            ),
        );
    }
}

fn register_types(app: &mut App) {
    app.register_component::<AnimatorSettings>(
        "Animated character: skeleton and graph names from the AnimationLibrary, playback \
         speed, pause, root motion, LOD distance (m).",
    )
    .register_component::<combat::Evader>(
        "Moves its head out of the way of strikes at it: read_secs before a move's hit window \
         it plays the move's evaded_by clip (slips, roll, pull_back) with chance skill (only \
         while AnimationParams evasive > 0.5, where set); out of the evasions in \
         counter_after its own Attacker throws attack_heavy back.",
    )
    .register_component::<combat::Attacker>(
        "Attacks with a named AttackSet (boxing, sword_shield, greatsword, bow): takes \
         attack_light/attack_heavy presses (buffered 0.2 s), links combos in cancel windows, closes in on its target, lands DamageEvents \
         with hitstop; publishes the move, phase and cancel/armor flags.",
    )
    .register_component::<combat::Shield>(
        "A shield held by a bone (center in its frame, radius m): guarding (guarding or \
         shield_guard > 0.5), the character blocks strikes at its face, high and low, within \
         block.cone_deg, letting through block's shares of damage, push and hitstop.",
    )
    .register_component::<combat::Defense>(
        "A target's guard (put on anything an Attacker goes for): seconds up and down, the \
         deflect window it got as it rose (0.2 s, 0.07 s if it came down under 0.4 s before), \
         shield-stun and broken-guard seconds left, and counts of blocks, deflects and breaks.",
    )
    .register_component::<paired::Riposted>(
        "The victim of a paired move (a riposte, after a deflect or a broken guard): who has \
         it (by), its clip, the spot it is held on (distance m ahead of them, facing back, \
         reached over align_secs), and whether it is getting up after (up_secs). Nobody \
         else's blows touch it or its attacker meanwhile.",
    )
    .register_component::<actions::AnimalActions>(
        "A horse's or dog's actions (horse graze/drink/rear/shake/paw, dog sit/lie/play_bow/\
         shake_off/sniff): queue (request, or a parameter act.<action> rising past 0.5), the \
         one playing (clip, seconds, entry pose distance m and fade s), the idle picker \
         (idle_after s standing, seed) and the point the head reaches for at a spot.",
    )
    .register_component::<actions::ActionSpot>(
        "A place an animal does something (a trough, grass): the actions it is for, the point \
         they are about (local m; the head reaches for it) and how near to stop (radius m).",
    )
    .register_component::<parkour::Parkour>(
        "Parkour for a person with a LocomotionState: the wall it is running on (side +1 right \
         or -1 left, distance m from the body's axis to its face, normal), found with rays; \
         jumps, the air, landings, wall runs, kicks off walls and slides play from the state.",
    )
    .register_component::<footwork::Footwork>(
        "Footwork between blows: keeps the fighter at measure m (within slack) from its foe \
         (foe, or its Attacker's target), facing it, stepping in at advance_speed, back at \
         retreat_speed and round it at circle_speed when the circle parameter says (-1 right, 1 \
         left); rests while a move, an evasion, a knock-back or a fall plays. Moves the \
         Transform and writes speed and heading, or publishes velocity (move_transform off).",
    )
    .register_component::<Freeflow>(
        "Freeflow targeting for an Attacker: each press goes at the foe nearest the way the \
         stick points (stick, or the stick_x/stick_z parameters; within cone_deg and reach \
         m, which grows with the combo), keeping the current target unless the stick points \
         clearly elsewhere; a downed target is handed over at once, keeping the press. foes \
         lists whom it may pick (empty: anyone with a HitReaction). Publishes combo.",
    )
    .register_component::<FootIk>(
        "Plants feet on uneven ground: pelvis drop, two-bone legs, foot tilt (meters, degrees).",
    )
    .register_component::<LookAt>(
        "Turns spine, neck and head toward a world point (max angle in degrees, smoothing s).",
    )
    .register_component::<ReachIk>(
        "Two-bone IK chains that reach hands to world points or to points on other bones \
         (two-handed grips); a clip curve can fade each chain in and out.",
    )
    .register_component::<IkSurface>(
        "Box, ramp or stairs (half extents, m) that feet and gaits step on without physics.",
    )
    .register_component::<SpringChains>(
        "Tails, manes, ponytails, antennae: bone chains that lag, swing with gravity and wind.",
    )
    .register_component::<LeggedGait>(
        "Procedural legs for any number of legs: gait stages by speed (m/s), step height (m), \
         body follow and tilt, sways.",
    )
    .register_component::<VehicleRig>(
        "Vehicle body and wheel animation: suspension travel (m), frequency (Hz), damping, \
         roll and pitch per g (deg), steering (deg), wheel spin.",
    )
    .register_component::<MuscleRig>(
        "Muscles that flex from joint angles and effort, relax slowly and jiggle when slack \
         (strength, jiggle, boost 0..1).",
    )
    .register_component::<SkinnedMeshRenderer>(
        "Draws a skinned mesh deformed by the Animator, with cloth wrinkles, bunching, veins \
         and sheen (detail distance, m).",
    )
    .register_component::<BoneAttachment>(
        "Follows a bone of another entity (props, weapons): bone name, offset (m), rotation, \
         and an optional hang (a loosely held prop swings down while no clip holds it up).",
    )
    .register_component::<props::BowString>(
        "A piece of a bow's string or its nocked arrow: follows the archer's draw (the \
         draw and nocked curves) from the bow's limb tips to the draw hand.",
    )
    .register_component::<props::Arrow>(
        "A flying arrow: falls with gravity, turns along its flight and sticks where it \
         hits, then goes after a few seconds.",
    )
    .register_component::<HandGrip>(
        "Keeps a character's hands closed at least this much (left, right: 0..1), as when it \
         carries something.",
    )
    .register_component::<grip::HeldItems>(
        "The handle each hand holds (left, right: axis and radius in the standard fist), for \
         the fingers to close round; how the item sits in the fist (slide, roll), extra finger \
         curl, and the grip preset it came from.",
    )
    .register_component::<RagdollTone>(
        "Muscle tone in a limp body: joints hold the animated pose in the air (tone 0..1) \
         until the first hard landing, then relax over relax_secs.",
    )
    .register_component::<Face>(
        "Living face on an imported person with face joints: blinks (per minute), gaze at \
         look_at or its LookAt target, effort and limp expressions (expressiveness, 1 = normal).",
    )
    .register_component::<HitReaction>(
        "Hit flinch: a DamageEvent turns the spine, head and a struck arm away from the blow \
         (degrees_per_impulse per N·s, up to max_degrees), shoves the hips \
         (shove_per_impulse) and springs back over settle_secs; blows of at least \
         physical_above N·s also rock the upper body with physics for physical_secs, and \
         ones pushing at least stagger_above N·s along the ground knock the body back a step \
         or two (with a CharacterController or stagger_move off: only publishes \
         stagger_velocity for the movement module); past fall_beyond m of knock-back the \
         body is knocked down instead and lies down_secs before getting up.",
    )
    .register_component::<Hurt>(
        "What blows leave behind, by where they land: head blows fill daze (push over \
         daze_per) and past rocked_at the legs go to rubber, swaying and lurching; body blows \
         fill wind and past winded_at the body doubles over and the hands drop; a liver shot \
         of liver_above N·s folds the body onto a knee after liver_delay s. Tracks drain over \
         time; a rocked, winded or kneeling body can't block.",
    )
    .register_component::<LocomotionWarp>(
        "Fits the captured walk to how the body moves, before foot IK: the hips turn toward \
         the travel up to max_angle (radians) with the spine, chest, neck and head taking the \
         turn back, and each ankle's reach along the travel scales by the body's speed over \
         the speed the clip's feet cover (stride_min..stride_max), the hips dropping as \
         needed. Motion matching reads warp_max from the animation parameters. Added to \
         people with FootIk; acts only while motion matching plays, above min_speed m/s.",
    )
    .register_component::<Knockdown>(
        "A person knocked off their feet: limp and braced for the fall (phase Down), lying \
         still, then getting up (Rising); removed once up. Attackers hold off meanwhile.",
    )
    .register_component::<PhysicalBlend>(
        "Parts of a body made physical for a moment: each pulse simulates the parts from its \
         root bone down, showing up to peak of their simulated pose over rise + fall seconds, \
         while the rest stays animated (needs a physics backend).",
    );
}

fn entity_arg(world: &mut World, args: &Value) -> Result<Entity, String> {
    let selector = args
        .get("entity")
        .ok_or("pass the character as \"entity\" (an id or a Name)")?;
    resolve_entity(world, selector)
}

fn register_api(app: &mut App) {
    app.register_api(
        "anim.list",
        "Every animated entity: skeleton, graph, active states and parameters.",
        "{}",
        |world, _| {
            let mut out = Vec::new();
            let mut q = world.query::<(Entity, &Animator, Option<&AnimationParams>, Option<&Name>)>();
            for (e, a, params, name) in q.iter(world) {
                out.push(json!({
                    "id": e.to_bits(),
                    "name": name.map(|n| n.as_str().to_string()),
                    "skeleton": a.skeleton_name(),
                    "graph": a.graph_name(),
                    "states": a.graph().map(|g| g.active_states()).unwrap_or_default(),
                    "params": params.map(|p| json!(p.values)).unwrap_or(Value::Null),
                }));
            }
            Ok(json!({ "characters": out }))
        },
    )
    .register_api(
        "anim.set_param",
        "Set an animation parameter (speed, turn, blocking, effort…) on a character.",
        r#"{"entity": "Athlete", "name": "speed", "value": 1.4}"#,
        |world, args| {
            let e = entity_arg(world, &args)?;
            let name = args
                .get("name")
                .and_then(Value::as_str)
                .ok_or("pass the parameter as \"name\"")?;
            let value = args
                .get("value")
                .and_then(Value::as_f64)
                .ok_or("pass a number as \"value\"")? as f32;
            let mut ent = world.get_entity_mut(e).map_err(|_| "no such entity".to_string())?;
            match ent.get_mut::<AnimationParams>() {
                Some(mut p) => p.set(name, value),
                None => {
                    ent.insert(AnimationParams::default());
                    if let Some(mut p) = ent.get_mut::<AnimationParams>() {
                        p.set(name, value);
                    }
                }
            }
            Ok(json!({ "ok": true }))
        },
    )
    .register_api(
        "anim.trigger",
        "Fire a graph trigger (heavy_swing, block, reach, flex…) on a character.",
        r#"{"entity": "Athlete", "name": "heavy_swing"}"#,
        |world, args| {
            let e = entity_arg(world, &args)?;
            let name = args
                .get("name")
                .and_then(Value::as_str)
                .ok_or("pass the trigger as \"name\"")?;
            let mut a = world
                .get_mut::<Animator>(e)
                .ok_or("that entity has no Animator")?;
            a.trigger(name);
            Ok(json!({ "ok": true }))
        },
    )
    .register_api(
        "anim.pose",
        "Put a person in a named pose (slumped, dying, kneel, pray, surrender, sit, sleep, lean, \
         cower, lookout, aghast, watch) or stand them up (stand); now: true skips the getting there.",
        r#"{"who": "Kit Fenn", "pose": "slumped", "now": false}"#,
        |world, args| {
            let selector = args
                .get("who")
                .or_else(|| args.get("entity"))
                .ok_or("pass the person as \"who\" (an id or a Name)")?;
            let e = resolve_entity(world, selector)?;
            let pose = args
                .get("pose")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            use build::humanoid::{POSES, STAND};
            let param = POSES.iter().find(|p| p.0 == pose).map(|p| p.1);
            if param.is_none() && !matches!(pose.as_str(), STAND | "none" | "") {
                let names: Vec<_> = POSES.iter().map(|p| p.0).chain([STAND]).collect();
                return Err(format!("no pose {pose:?}; the poses are {}", names.join(", ")));
            }
            let mut params = world
                .get_mut::<AnimationParams>(e)
                .ok_or("that entity has no AnimationParams")?;
            for &(_, p) in POSES {
                if params.get(p) != 0.0 {
                    params.set(p, 0.0);
                }
            }
            if let Some(p) = param {
                params.set(p, 1.0);
            }
            if args.get("now").and_then(Value::as_bool).unwrap_or(false)
                && let Some(mut a) = world.get_mut::<Animator>(e)
            {
                a.settle();
            }
            Ok(json!({ "ok": true, "param": param }))
        },
    )
    .register_api(
        "anim.state",
        "A character's graph state, curves, events this frame and muscle activations.",
        r#"{"entity": "Athlete"}"#,
        |world, args| {
            let e = entity_arg(world, &args)?;
            let a = world.get::<Animator>(e).ok_or("that entity has no Animator")?;
            let mut out = json!({
                "skeleton": a.skeleton_name(),
                "graph": a.graph().map(|g| g.describe()).unwrap_or(Value::Null),
                "curves": a.curves.iter().map(|(n, v)| json!({"name": n, "value": v})).collect::<Vec<_>>(),
                "events": a.events.iter().map(|ev| json!({"name": ev.name, "bone": ev.bone})).collect::<Vec<_>>(),
            });
            if let Some(m) = world.get::<MuscleRig>(e) {
                out["muscles"] = json!(
                    m.activations()
                        .into_iter()
                        .map(|(n, v)| json!({"name": n, "activation": v}))
                        .collect::<Vec<_>>()
                );
            }
            if let Some(g) = world.get::<LeggedGait>(e) {
                out["gait"] = json!({"stage": g.stage_name(), "speed": g.speed(), "phase": g.phase()});
            }
            Ok(out)
        },
    )
    .register_api(
        "anim.clips",
        "Clips, skeletons and graphs in the animation library.",
        "{}",
        |world, _| {
            let lib = world.resource::<AnimationLibrary>();
            let mut clips: Vec<Value> = lib
                .clips
                .values()
                .map(|c| {
                    json!({
                        "name": c.name,
                        "duration": c.duration,
                        "looping": c.looping,
                        "events": c.events.iter().map(|e| json!({"time": e.time, "name": e.name})).collect::<Vec<_>>(),
                        "curves": c.curves.iter().map(|c| c.name.clone()).collect::<Vec<_>>(),
                    })
                })
                .collect();
            clips.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
            let mut skeletons: Vec<&String> = lib.skeletons.keys().collect();
            skeletons.sort();
            let mut graphs: Vec<&String> = lib.graphs.keys().collect();
            graphs.sort();
            Ok(json!({ "clips": clips, "skeletons": skeletons, "graphs": graphs }))
        },
    )
    .register_api(
        "anim.add_graph",
        "Add or replace an animation graph (JSON, see the graph module docs). Characters \
         using it pick it up when their AnimatorSettings change.",
        r#"{"name": "my_graph", "root": {"type": "clip", "clip": "walk"}}"#,
        |world, args| {
            let graph: AnimGraph = serde_json::from_value(args)
                .map_err(|e| format!("not a valid animation graph: {e}"))?;
            let name = graph.name.clone();
            world.resource_mut::<AnimationLibrary>().add_graph(graph);
            Ok(json!({ "ok": true, "name": name }))
        },
    )
    .register_api(
        "anim.set_graph",
        "Switch a character to another graph from the library (validated first).",
        r#"{"entity": "Athlete", "graph": "humanoid"}"#,
        |world, args| {
            let e = entity_arg(world, &args)?;
            let graph = args
                .get("graph")
                .and_then(Value::as_str)
                .ok_or("pass the graph name as \"graph\"")?
                .to_string();
            let skeleton = world
                .get::<Animator>(e)
                .map(|a| a.skeleton_name().to_string())
                .ok_or("that entity has no Animator")?;
            let animator = world
                .resource::<AnimationLibrary>()
                .instantiate(&skeleton, &graph)?;
            let mut ent = world.entity_mut(e);
            ent.insert(animator);
            if let Some(mut s) = ent.get_mut::<AnimatorSettings>() {
                s.graph = graph;
            }
            Ok(json!({ "ok": true }))
        },
    );
}
