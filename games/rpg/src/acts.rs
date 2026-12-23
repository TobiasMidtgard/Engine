//! The hero plays the animation module's own clips for what the game has it do.
//!
//! The hero is the movement module's pilot: its rig poses the body and it has no animator of
//! the animation module's, so every clip the game asked of the hero did nothing: the takedown
//! from behind (the victim choked by nobody), lifting a body onto the shoulder and carrying
//! it, the chest's lid, the lever, the pick in a lock and in a seam, the anvil, the bellows
//! and the quench, setting a trap, reading tracks, skinning a kill, the bandage, the
//! whetstone, rolling a body over, patting it down, taking its cloak, tying its wrists,
//! hauling one tied up and marching them by the arm. Here the hero keeps a second animator of
//! its own, never drawn, on the animation module's humanoid graph: the triggers and
//! parameters the game gives the hero for those
//! acts (and only those: the rig keeps its walks, climbs, swings and the bow) go to it, it
//! plays them, and while it plays one its pose is laid over the rig's (`PostUpdate`, before
//! the hands bend onto what they hold and before the pose is drawn), with the moments it marks
//! (`hammer_strike`, `quenched`, `choke_limp`, `stab`, …) sent as the hero's own
//! `AnimationEvent`s, which the smithy's sparks and steam and the takedowns wait on.
//!
//! * The rig's bones keep their own lengths: each takes the clip's turn (model space, the two
//!   skeletons share the humanoid's frame and bone axes) and hangs from its parent as the rig
//!   made it; the hips go where the clip puts them, scaled from its legs to the hero's.
//! * Standing still (or crouched still), the whole body plays it; on the move, only the trunk,
//!   head and arms do, over the rig's legs. A few acts are worn over the rig's legs always
//!   (a body carried on the shoulder, shivering), so the rig still walks them and keeps its
//!   feet on the slope. Nothing plays while climbing, hanging, swimming, in the air or on a
//!   wall.
//! * It comes in over [`IN_S`] and goes over [`OUT_S`]; it is playing while the graph is in
//!   any state but moving, or one of the acts' parameters is up.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::core::schedule::UpdateSet;
use engine::prelude::*;
use engine::world::WorldShiftSet;
use engine::world::animation::{
    AnimationEvent, AnimationParams, AnimationTrigger, BonePose, SkeletonPose,
};
use engine::world::locomotion::{LocomotionMode, LocomotionState};
use engine_anim::build::humanoid as clips;
use engine_anim::xform::Xf;
use engine_anim::{AnimationLibrary, Animator, Skeleton};

use crate::flow::hero;

/// Seconds the act takes to come over the rig's pose, and to go.
pub const IN_S: f32 = 0.15;
pub const OUT_S: f32 = 0.25;
/// Faster than this over the ground (m/s), only the upper body plays.
const MOVING: f32 = 0.5;
/// The graph's state while it is only moving (standing about, for the hero's animator).
const MOVE_STATE: &str = "move";

/// The clips the game's triggers on the hero play over the whole body (as the animation
/// module's own players do for its bodies), with their fades in and out, s. The takedowns'
/// attacker clips (`takedown_*`) are played by their own names.
const OVERLAYS: &[(&str, &str, f32, f32)] = &[
    ("open_chest", clips::OPEN_CHEST_CLIP, 0.3, 0.4),
    ("pull_lever", clips::PULL_LEVER_CLIP, 0.3, 0.4),
    ("pick_snap", clips::PICK_SNAP_CLIP, 0.12, 0.2),
    // Face to face with one of the party (reactions.rs).
    (clips::SHAKE_HANDS, clips::SHAKE_HANDS, 0.3, 0.4),
    (clips::EMBRACE, clips::EMBRACE, 0.3, 0.4),
    ("quench", clips::QUENCH_CLIP, 0.3, 0.35),
    ("pour_flask", clips::POUR_CLIP, 0.3, 0.35),
    ("put_down_body", clips::PUT_DOWN_BODY, 0.2, 0.35),
    ("dump_body", clips::DUMP_BODY, 0.15, 0.3),
    ("set_device", clips::SET_DEVICE_CLIP, 0.25, 0.35),
    ("take_device", clips::TAKE_DEVICE_CLIP, 0.25, 0.35),
    ("wind_decoy", clips::WIND_DECOY_CLIP, 0.25, 0.35),
    ("wrench", clips::WRENCH_CLIP, 0.12, 0.25),
    ("wrench_free", clips::WRENCH_FREE_CLIP, 0.12, 0.3),
    ("study_track", clips::STUDY_TRACK_CLIP, 0.3, 0.35),
    ("yawn", clips::YAWN_CLIP, 0.3, 0.4),
    ("take_hide", clips::TAKE_HIDE_CLIP, 0.2, 0.3),
    (clips::SKIP_THROW_CLIP, clips::SKIP_THROW_CLIP, 0.12, 0.3),
    ("whetstone", clips::WHETSTONE_CLIP, 0.3, 0.35),
    ("ring_alarm", clips::RING_ALARM_CLIP, 0.2, 0.35),
    (clips::WAKE_SLEEPER, clips::WAKE_SLEEPER, 0.2, 0.35),
    (clips::GRAB_TO_DRAG, clips::GRAB_TO_DRAG, 0.25, 0.3),
    (clips::LET_GO_DRAG, clips::LET_GO_DRAG, 0.15, 0.35),
    (clips::TOSS_SCRAP_CLIP, clips::TOSS_SCRAP_CLIP, 0.15, 0.3),
    (clips::PAT_DOG_CLIP, clips::PAT_DOG_CLIP, 0.3, 0.4),
    // Over a body on the ground: patted down for its purse (frisk.rs), its cloak taken
    // (strip.rs), its wrists tied (bound.rs).
    (clips::PAT_DOWN, clips::PAT_DOWN, 0.2, 0.3),
    (clips::STRIP_CLOAK, clips::STRIP_CLOAK, 0.2, 0.3),
    (clips::TIE_WRISTS, clips::TIE_WRISTS, 0.2, 0.3),
    // Hauling one tied up off their face to march them in (escort.rs).
    (clips::HAUL_UP, clips::HAUL_UP, 0.25, 0.3),
    // Kneeling by one fainted: the wound bound, a drink given (tend.rs).
    (clips::BIND_LEG, clips::BIND_LEG, 0.2, 0.3),
    (clips::GIVE_DRINK, clips::GIVE_DRINK, 0.2, 0.3),
    // Behind one standing tied, sawing through the cord (escort.rs).
    (clips::CUT_ROPE, clips::CUT_ROPE, 0.25, 0.3),
    // At a door: knocking, the key turned, the latch lifted and pushed (doors.rs, knock.rs).
    (clips::KNOCK_DOOR, clips::KNOCK_DOOR, 0.2, 0.3),
    (clips::UNLOCK_DOOR, clips::UNLOCK_DOOR, 0.2, 0.3),
    (clips::OPEN_DOOR, clips::OPEN_DOOR, 0.15, 0.3),
    // Sat at a table: spoonfuls of stew, a pull at the ale, a toast across it (dining.rs).
    (clips::EAT, clips::EAT, 0.3, 0.35),
    (clips::DRINK_SEATED, clips::DRINK_SEATED, 0.3, 0.35),
    (clips::TOAST_SEATED, clips::TOAST_SEATED, 0.3, 0.35),
    // At a chopping block: a stroke of the axe, the split wood gathered up (woodcut.rs).
    ("chop", clips::CHOP_CLIP, 0.15, 0.25),
    ("gather_logs", clips::GATHER_CLIP, 0.25, 0.3),
    // Rotten produce thrown overarm at the one in the stocks, a drink held to their
    // mouth (stocks.rs).
    ("pelt", clips::PELT_CLIP, 0.15, 0.3),
    ("give_water", clips::GIVE_CLIP, 0.2, 0.3),
    // A coin flicked into a street player's hat, chits counted out of the purse into a
    // hawker's hand (street.rs).
    ("toss_coin", clips::TOSS_COIN_CLIP, 0.15, 0.25),
    ("pay", clips::PAY_CLIP, 0.2, 0.3),
    // A handful of grain thrown over a wedding's couple, a tankard raised to their health
    // (wedding.rs).
    (crate::wedding::GRAIN_TRIGGER, clips::GRAIN_CLIP, 0.12, 0.3),
    (
        crate::wedding::TOAST_TRIGGER,
        clips::TOAST_ONCE_CLIP,
        0.2,
        0.3,
    ),
    // The hands held out to the fire, sat by it (firepit.rs).
    (
        crate::firepit::WARM_TRIGGER,
        clips::WARM_HANDS_SEATED,
        0.35,
        0.4,
    ),
];
/// Triggers whose clip a parameter picks: a body lifted from its back, front or side
/// ([`clips::LIFT_FROM`]), the left or right leg splinted.
const LIFT: (&str, f32, f32) = ("lift_body", 0.25, 0.3);
const SPLINT: (&str, f32, f32) = ("splint", 0.3, 0.35);
/// A body rolled onto its face, from its side or its back ([`clips::ROLL_FROM_PARAM`]).
const ROLL: (&str, f32, f32) = (clips::ROLL_OVER, 0.25, 0.35);
/// The side a splint goes on (−1 left, +1 right; the game's).
const SPLINT_SIDE: &str = "splint_side";
/// Triggers the graph itself plays (states).
/// (The bucket thrown, wells.rs, only with `carry` up.)
const STATES: &[&str] = &[clips::BANDAGE, clips::THROW];
/// ... and every takedown's (from behind, gone wrong, on a sleeper).
const TRIGGER_PREFIX: &str = "takedown_";
/// The attacker's clips dropped from above, which start without a fade.
const DROPS: [&str; 2] = [clips::TAKEDOWN_DROP, clips::TAKEDOWN_DROP_LETHAL];

/// The game's parameters for the acts the graph plays as layers, each with the layer's
/// weight the graph reads (eased toward the game's, as the animation module does) and
/// whether the act is worn over the rig's legs always.
const LAYERS: &[(&str, &str, bool)] = &[
    (clips::MINE, clips::MINING, false),
    (clips::PICK_LOCK, clips::PICKING_LOCK, false),
    (clips::FORGE, clips::FORGING, false),
    (clips::BELLOWS, clips::BLOWING, false),
    (clips::MORTAR, clips::GRINDING_HERBS, false),
    (clips::CARRYING_BODY, clips::BODY_ON_SHOULDER, true),
    (clips::CAUGHT_LEG, clips::HELD_BY_LEG, false),
    (clips::CAGED, clips::IN_CAGE, false),
    (clips::SKIN, clips::SKINNING, false),
    (clips::CHILL, clips::SHIVERING, true),
    // A captive's arm and the cord at their wrists, marching them (escort.rs).
    (clips::ESCORTING, clips::ESCORT_HOLD, true),
    // The knife held out low at someone (threaten.rs).
    (clips::MENACE, clips::MENACING, true),
    // Sat at a table, the forearms on it (dining.rs).
    (clips::AT_TABLE, clips::DINING, false),
    // The axe in both hands at the block, the split wood in the arms (woodcut.rs).
    (clips::AXE, clips::HOLDING_AXE, false),
    (clips::CARRY_LOGS, clips::CARRYING_LOGS, true),
    // A bucket in the right hand, over the rig's legs (wells.rs).
    (clips::CARRY, clips::CARRY, true),
    // Piping and clapping along at the rest day's dance (dancing.rs).
    (clips::PIPE, clips::PIPING, false),
    (clips::CLAP, clips::CLAPPING, false),
    // Hand in hand in the ring at the dance, over the rig's legs (dancing.rs).
    (clips::DANCE, clips::DANCING, true),
    // Hauling on a rope hand over hand, raising a bent of a house frame (raising.rs).
    (clips::HAUL, clips::HAULING, false),
];
/// Parameters that only pick how an act plays.
const CHOOSERS: &[&str] = &[
    clips::LIFT_FROM,
    SPLINT_SIDE,
    clips::DRAGGING_BODY,
    clips::ROLL_FROM_PARAM,
    // Hauling a bucket up a well hand over hand (wells.rs): the graph's own state.
    clips::DRAW_WATER,
];
/// The graph's speed (its drag steps), the hero's over the ground scaled to the clip's body.
const SPEED: &str = "speed";
/// Which way the body crawls against the way it faces, lying (0 ahead, π back; the game's,
/// with the animation's `proned`: the hero in the hay, hide.rs).
pub const HEADING: &str = "heading";
/// Seconds a layer takes to come on (the animation module's craft ease).
const LAYER_EASE: f32 = 0.35;

/// The upper body, played over the rig's legs (fingers and twists follow their parents).
const UPPER: &[&str] = &[
    "spine",
    "chest",
    "neck",
    "head",
    "clavicle_l",
    "clavicle_r",
    "upper_arm_l",
    "lower_arm_l",
    "hand_l",
    "upper_arm_r",
    "lower_arm_r",
    "hand_r",
];

/// Whether the hero's animator plays the trigger `name`.
pub fn plays(name: &str) -> bool {
    name.starts_with(TRIGGER_PREFIX)
        || OVERLAYS.iter().any(|o| o.0 == name)
        || STATES.contains(&name)
        || name == LIFT.0
        || name == SPLINT.0
        || name == ROLL.0
}

/// The clip a trigger plays over the body and its fades, given the parameters (`None`: a
/// graph state, or nothing).
fn overlay_of(name: &str, params: &AnimationParams) -> Option<(&'static str, f32, f32)> {
    if let Some(&(_, clip, fade_in, fade_out)) = OVERLAYS.iter().find(|o| o.0 == name) {
        return Some((clip, fade_in, fade_out));
    }
    if name == LIFT.0 {
        let from = (params.get(clips::LIFT_FROM).round().max(0.0) as usize).min(2);
        return Some((clips::LIFT_BODY_CLIPS[from], LIFT.1, LIFT.2));
    }
    if name == SPLINT.0 {
        let side = clips::SPLINT_CLIPS[usize::from(params.get(SPLINT_SIDE) >= 0.0)];
        return Some((side, SPLINT.1, SPLINT.2));
    }
    if name == ROLL.0 {
        let from = (params.get(clips::ROLL_FROM_PARAM).round().max(0.0) as usize).min(1);
        return Some((clips::ROLL_OVER_CLIPS[from], ROLL.1, ROLL.2));
    }
    None
}

/// The hero's own animator, and how far its pose is laid over the rig's.
#[derive(Resource, Default)]
pub struct Acts {
    shadow: Option<Animator>,
    /// 0..1 over the rig's pose.
    pub weight: f32,
    /// Only over the trunk, head and arms (this frame).
    pub upper: bool,
    crouched: f32,
    /// The animator's parameters (the layers' weights eased here).
    params: AnimationParams,
    /// The graph's states this frame (outermost first).
    pub states: Vec<String>,
    /// The clip played over the body and how far it has run (s), if one is.
    pub overlay: Option<(String, f32)>,
}

impl Acts {
    /// A layer's weight now (eased), or any of the animator's parameters.
    pub fn layer(&self, name: &str) -> f32 {
        self.params.get(name)
    }

    #[cfg(test)]
    pub(crate) fn set_layer(&mut self, name: &str, v: f32) {
        self.params.set(name, v);
    }
}

/// Drops whatever act plays, at once (the tour's cut to later): the hero's own pose back.
pub fn cut(world: &mut World) {
    if let Some(mut a) = world.get_resource_mut::<Acts>() {
        a.shadow = None;
        a.weight = 0.0;
        a.overlay = None;
        a.states.clear();
    }
}

/// How far an act is laid over the rig's pose now (0: the rig's own; `hands.rs` lets go of
/// what it bends while one plays).
pub fn weight(world: &World) -> f32 {
    world.get_resource::<Acts>().map_or(0.0, |a| a.weight)
}

fn ease(now: f32, to: f32, dt: f32) -> f32 {
    if to > now {
        (now + dt / IN_S).min(to)
    } else {
        (now - dt / OUT_S).max(to)
    }
}

/// Bring the animator's parameters to the hero's: the acts' layers eased toward the game's
/// parameters, the choosers as they are, the crouch. Returns whether a layer is on, and
/// whether one that plays the whole body is.
fn params_of(
    mine: &mut AnimationParams,
    own: Option<&AnimationParams>,
    crouched: f32,
    dt: f32,
) -> (bool, bool) {
    let (mut any, mut legs) = (false, false);
    let get = |n: &str| own.map_or(0.0, |p| p.get(n));
    for &(want, weight, upper) in LAYERS {
        let to = get(want).clamp(0.0, 1.0);
        let now = mine.get(weight);
        let v = if (to - now).abs() < 0.002 {
            to
        } else {
            now + (to - now) * (1.0 - (-dt / LAYER_EASE).exp())
        };
        mine.set(want, to);
        mine.set(weight, v);
        if v > 0.01 {
            any = true;
            legs |= !upper;
        }
    }
    for &c in CHOOSERS {
        mine.set(c, get(c));
    }
    // Lying (the hero burrowed into the hay): the prone over everything, the whole body.
    let proned = get(clips::PRONED).clamp(0.0, 1.0);
    mine.set(clips::PRONED, proned);
    if proned > 0.01 {
        mine.set(HEADING, get(HEADING));
        any = true;
        legs = true;
    }
    // Sat (a bench, a chair): the graph sits down, stays sat, gets up again.
    let sit = get(clips::SIT).clamp(0.0, 1.0);
    mine.set(clips::SIT, sit);
    if sit > 0.5 {
        any = true;
        legs = true;
    }
    // Abed (beds.rs): the graph lies down, sleeps, gets out of bed again.
    let sleep = get(clips::SLEEP).clamp(0.0, 1.0);
    mine.set(clips::SLEEP, sleep);
    if sleep > 0.5 {
        any = true;
        legs = true;
    }
    // Sat on the ground by a fire (firepit.rs): the graph sits down, stays down, gets up;
    // how it sits eased toward the game's pose (taken as it is while not down).
    let ground = get(clips::SIT_GROUND).clamp(0.0, 1.0);
    let pose = get(clips::GROUND_POSE).clamp(0.0, 2.0);
    let posing = if mine.get(clips::SIT_GROUND) < 0.5 {
        pose
    } else {
        let now = mine.get(clips::GROUND_POSING);
        now + (pose - now) * (1.0 - (-dt / LAYER_EASE).exp())
    };
    mine.set(clips::GROUND_POSE, pose);
    mine.set(clips::GROUND_POSING, posing);
    mine.set(clips::SIT_GROUND, ground);
    if ground > 0.5 {
        any = true;
        legs = true;
    }
    mine.set(clips::CROUCHED, crouched);
    (any, legs)
}

/// Lay `model` (the animation module's humanoid pose, model space) over `pose` (the rig's)
/// by `w(bone)`. Each bone takes the clip's turn and hangs from its parent as the rig made it,
/// so the rig's bone lengths stay; the hips go where the clip has them, `k` times (the hero's
/// legs over the clip's), from the rig's root.
pub(crate) fn lay_over(
    pose: &mut SkeletonPose,
    skeleton: &Skeleton,
    model: &[Xf],
    k: f32,
    w: impl Fn(&str) -> f32,
) {
    let old: Vec<BonePose> = pose.bones.clone();
    let root = pose
        .index_of("root")
        .map_or(Vec3::ZERO, |r| old[r].translation);
    for i in 0..old.len() {
        let name = pose.names[i].as_str();
        let parent = pose.parents[i].map(usize::from).filter(|&p| p < i);
        let (mut at, mut turn) = match parent {
            Some(p) => {
                let back = old[p].rotation.inverse();
                let off = back * (old[i].translation - old[p].translation);
                let own = back * old[i].rotation;
                let (pt, pr) = (pose.bones[p].translation, pose.bones[p].rotation);
                (pt + pr * off, (pr * own).normalize())
            }
            None => (old[i].translation, old[i].rotation),
        };
        let wi = w(name).clamp(0.0, 1.0);
        if wi > 0.0
            && name != "root"
            && let Some(j) = skeleton.index_of(name)
            && let Some(m) = model.get(j)
        {
            turn = turn.slerp(m.r, wi).normalize();
            if name == "hips" {
                at = at.lerp(root + m.t * k, wi);
            }
        }
        pose.bones[i].translation = at;
        pose.bones[i].rotation = turn;
    }
}

/// Leg length (hip to knee to ankle) of a pose, m.
fn legs_of(at: impl Fn(&str) -> Option<Vec3>) -> Option<f32> {
    let (a, b, c) = (at("upper_leg_l")?, at("lower_leg_l")?, at("foot_l")?);
    Some(a.distance(b) + b.distance(c))
}

/// Make the hero's animator once the library has the humanoid.
fn make(world: &mut World) -> Option<Animator> {
    let lib = world.get_resource::<AnimationLibrary>()?;
    match lib.instantiate(clips::SKELETON, clips::GRAPH) {
        Ok(a) => Some(a),
        Err(why) => {
            tracing::debug!("acts: no humanoid yet: {why}");
            None
        }
    }
}

/// Play the hero's acts and lay them over the rig's pose (`PostUpdate`).
pub fn play(world: &mut World, mut seen: Local<MessageCursor<AnimationTrigger>>) {
    let asked: Vec<AnimationTrigger> = world
        .get_resource::<Messages<AnimationTrigger>>()
        .map(|m| seen.read(m).cloned().collect())
        .unwrap_or_default();
    let Some(h) = hero(world) else { return };
    let mut acts = world.remove_resource::<Acts>().unwrap_or_default();
    if acts.shadow.is_none() {
        acts.shadow = make(world);
    }
    let Some(mut shadow) = acts.shadow.take() else {
        world.insert_resource(acts);
        return;
    };
    let dt = world.resource::<Time>().delta_secs();
    let lib_clip = |world: &World, name: &str| {
        world
            .get_resource::<AnimationLibrary>()
            .and_then(|l| l.clip(name))
    };
    let loco = world.get::<LocomotionState>(h).copied().unwrap_or_default();
    let crouch = loco.mode == LocomotionMode::Crouch;
    acts.crouched = if crouch {
        (acts.crouched + dt * 4.0).min(1.0)
    } else {
        (acts.crouched - dt * 4.0).max(0.0)
    };
    let (by_param, legs) = params_of(
        &mut acts.params,
        world.get::<AnimationParams>(h),
        acts.crouched,
        dt,
    );
    // Dragging a body: the clip's own steps backward (the whole body, on the move too), by
    // the hero's pace.
    let dragging = acts.params.get(clips::DRAGGING_BODY) > 0.5
        || acts.states.iter().any(|s| s == clips::DRAGGING);
    let pace = Vec2::new(loco.velocity.x, loco.velocity.z).length()
        / crate::takedown::scale(world, h).max(0.1);
    // Lying, the crawl at the hero's pace (the game holds the hero and moves it).
    let lying = acts.params.get(clips::PRONED) > 0.01;
    // Sat, sitting down or getting up: held where the game put the hero, the whole body.
    let sat = acts.params.get(clips::SIT) > 0.5
        || acts.params.get(clips::SLEEP) > 0.5
        || acts.params.get(clips::SIT_GROUND) > 0.5
        || acts.states.iter().any(|s| {
            [
                clips::SIT_DOWN,
                clips::SEATED,
                clips::SIT_UP,
                clips::LIE_DOWN,
                clips::ASLEEP,
                clips::GET_OUT_OF_BED,
                clips::SIT_TO_GROUND,
                clips::ON_GROUND,
                clips::STAND_FROM_GROUND,
            ]
            .contains(&s.as_str())
        });
    acts.params
        .set(SPEED, if dragging || lying { pace } else { 0.0 });
    // A drop from above comes in at once: its first frame carries on the fall, the hips still
    // high over where the hero was just put down.
    let mut snap = false;
    for t in asked.iter().filter(|t| t.entity == h && plays(&t.name)) {
        let dropped = DROPS.contains(&t.name.as_str());
        snap |= dropped;
        let over = if dropped {
            Some((t.name.as_str(), 0.0, 0.3))
        } else if t.name.starts_with(TRIGGER_PREFIX) {
            Some((t.name.as_str(), 0.15, 0.3))
        } else {
            overlay_of(&t.name, &acts.params)
        };
        match over {
            Some((name, fade_in, fade_out)) => {
                if let Some(clip) = lib_clip(world, name) {
                    shadow.play_over(clip, fade_in, fade_out);
                }
            }
            None => shadow.trigger(&t.name),
        }
    }
    let off_move = |acts: &Acts| acts.states.first().is_some_and(|s| s != MOVE_STATE);
    let busy = acts.weight > 0.0
        || by_param
        || !shadow.triggers.is_empty()
        || shadow.overlay().is_some()
        || off_move(&acts);
    if busy {
        shadow.evaluate(&acts.params, dt);
        shadow.refresh_model();
        acts.states = shadow
            .graph()
            .map(|g| g.active_states())
            .unwrap_or_default();
        let marks: Vec<AnimationEvent> = shadow
            .events
            .drain(..)
            .map(|e| AnimationEvent {
                entity: h,
                name: e.name,
                bone: e.bone,
            })
            .collect();
        for m in marks {
            world.write_message(m);
        }
    }
    acts.overlay = shadow.overlay().map(|o| (o.clip.name.clone(), o.time));
    let whole = acts.overlay.is_some() || off_move(&acts);
    let acting = by_param || whole;
    // A takedown holds the hero where the game put it, on the ground or still coming down.
    let taking = acts
        .overlay
        .as_ref()
        .is_some_and(|(n, _)| n.starts_with(TRIGGER_PREFIX));
    let free = taking
        || lying
        || sat
        || (loco.grounded
            && matches!(
                loco.mode,
                LocomotionMode::Idle
                    | LocomotionMode::Walk
                    | LocomotionMode::Run
                    | LocomotionMode::Sprint
                    | LocomotionMode::Crouch
            ));
    acts.weight = ease(acts.weight, if acting && free { 1.0 } else { 0.0 }, dt);
    if snap && acting {
        acts.weight = 1.0;
    }
    let moving = Vec2::new(loco.velocity.x, loco.velocity.z).length() > MOVING;
    acts.upper = !dragging && !lying && !sat && (moving || !(whole || legs));
    if acts.weight > 0.0
        && let Some(mut pose) = world.get::<SkeletonPose>(h).cloned()
    {
        let skeleton = shadow.skeleton.clone();
        let theirs = legs_of(|n| skeleton.index_of(n).map(|i| skeleton.rest_model[i].t));
        let ours = legs_of(|n| pose.index_of(n).map(|i| pose.bones[i].translation));
        let k = match (ours, theirs) {
            (Some(o), Some(t)) if t > 0.1 => (o / t).clamp(0.6, 1.5),
            _ => 1.0,
        };
        let (w, upper) = (acts.weight, acts.upper);
        lay_over(&mut pose, &skeleton, &shadow.model, k, |name| {
            if !upper || UPPER.contains(&name) {
                w
            } else {
                0.0
            }
        });
        if let Some(mut p) = world.get_mut::<SkeletonPose>(h) {
            p.bones.clone_from(&pose.bones);
        }
    }
    acts.shadow = Some(shadow);
    world.insert_resource(acts);
}

pub fn register(app: &mut App) {
    app.init_resource::<Acts>().add_systems(
        PostUpdate,
        play.before(crate::hands::hold)
            .before(WorldShiftSet::Write)
            .before(UpdateSet::Propagate),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// The rig's pose at the humanoid's rest (its first bones, model space, a little taller).
    fn rig(skeleton: &Skeleton, grow: f32) -> SkeletonPose {
        let keep = [
            "root",
            "hips",
            "spine",
            "chest",
            "neck",
            "head",
            "upper_arm_l",
            "lower_arm_l",
            "hand_l",
            "upper_arm_r",
            "lower_arm_r",
            "hand_r",
            "upper_leg_l",
            "lower_leg_l",
            "foot_l",
            "upper_leg_r",
            "lower_leg_r",
            "foot_r",
        ];
        let names: Vec<String> = keep.iter().map(|s| s.to_string()).collect();
        let parent_of = |n: &str| -> Option<u16> {
            let mut p = skeleton.parents[skeleton.index_of(n)?];
            while let Some(i) = p {
                let pn = skeleton.names[i as usize].as_str();
                if let Some(k) = keep.iter().position(|k| *k == pn) {
                    return Some(k as u16);
                }
                p = skeleton.parents[i as usize];
            }
            None
        };
        let parents: Vec<Option<u16>> = keep.iter().map(|n| parent_of(n)).collect();
        let lift = Vec3::new(0.0, -0.9, 0.0);
        let bones = keep
            .iter()
            .map(|n| {
                let m = skeleton.rest_model[skeleton.index_of(n).unwrap()];
                BonePose {
                    translation: lift + m.t * grow,
                    rotation: m.r,
                    ..Default::default()
                }
            })
            .collect();
        SkeletonPose {
            names: Arc::from(names),
            parents: Arc::from(parents),
            bones,
        }
    }

    fn close(a: Vec3, b: Vec3) -> bool {
        a.distance(b) < 1e-3
    }

    #[test]
    fn only_the_acts_triggers_play_on_the_hero() {
        assert!(plays("takedown_choke"));
        assert!(plays("takedown_smother"));
        assert!(plays(clips::LIFT_BODY));
        assert!(plays(clips::OPEN_CHEST_CLIP));
        assert!(plays("quench"));
        assert!(plays(clips::BANDAGE));
        assert!(plays("splint"));
        for over_a_body in [
            clips::ROLL_OVER,
            clips::PAT_DOWN,
            clips::STRIP_CLOAK,
            clips::TIE_WRISTS,
        ] {
            assert!(plays(over_a_body), "{over_a_body}");
        }
        // The rig keeps the bow, the gun, the horse and the fishing rod.
        for own in ["draw", "loose", "lower", "fire", "reload", "mount", "cast"] {
            assert!(!plays(own), "{own}");
        }
    }

    #[test]
    fn the_acts_parameters_and_nothing_else_reach_the_animator() {
        let mut mine = AnimationParams::default();
        let mut own = AnimationParams::default();
        own.set(clips::CARRY_TORCH, 1.0);
        own.set("speed", 3.0);
        let (any, _) = params_of(&mut mine, Some(&own), 0.0, 0.05);
        assert!(!any);
        assert_eq!(
            mine.get(clips::CARRY_TORCH),
            0.0,
            "the hands hold the torch"
        );
        assert_eq!(mine.get("speed"), 0.0);
        // A body on the shoulder: the layer's weight eases on, worn over the rig's legs.
        own.set(clips::CARRYING_BODY, 1.0);
        let (any, legs) = params_of(&mut mine, Some(&own), 1.0, 0.05);
        assert!(any && !legs);
        let w = mine.get(clips::BODY_ON_SHOULDER);
        assert!(w > 0.05 && w < 0.5, "{w}");
        assert_eq!(mine.get(clips::CROUCHED), 1.0);
        for _ in 0..60 {
            params_of(&mut mine, Some(&own), 0.0, 0.05);
        }
        assert_eq!(mine.get(clips::BODY_ON_SHOULDER), 1.0);
        // A lock picked plays the whole body.
        own.set(clips::PICK_LOCK, 1.0);
        let (_, legs) = params_of(&mut mine, Some(&own), 0.0, 0.05);
        assert!(legs);
        // Let go: the layers ease off and nothing is on.
        let none = AnimationParams::default();
        for _ in 0..80 {
            params_of(&mut mine, Some(&none), 0.0, 0.05);
        }
        assert!(!params_of(&mut mine, Some(&none), 0.0, 0.05).0);
        // A chooser starts nothing, and is passed as it is.
        let mut chooser = AnimationParams::default();
        chooser.set(clips::LIFT_FROM, 2.0);
        assert!(!params_of(&mut mine, Some(&chooser), 0.0, 0.05).0);
        assert_eq!(mine.get(clips::LIFT_FROM), 2.0);
        assert_eq!(
            overlay_of("lift_body", &mine).unwrap().0,
            clips::LIFT_BODY_CLIPS[2]
        );
        mine.set(SPLINT_SIDE, -1.0);
        assert_eq!(
            overlay_of("splint", &mine).unwrap().0,
            clips::SPLINT_CLIPS[0]
        );
        assert!(overlay_of(clips::BANDAGE, &mine).is_none(), "a graph state");
        mine.set(clips::ROLL_FROM_PARAM, 1.0);
        assert_eq!(
            overlay_of(clips::ROLL_OVER, &mine).unwrap().0,
            clips::ROLL_OVER_CLIPS[1]
        );
        assert_eq!(
            overlay_of(clips::PAT_DOWN, &mine).unwrap().0,
            clips::PAT_DOWN
        );
    }

    #[test]
    fn the_rest_pose_over_a_taller_rig_keeps_its_lengths_and_its_place() {
        let skeleton = clips::skeleton();
        let mut pose = rig(&skeleton, 1.1);
        let before = pose.clone();
        lay_over(&mut pose, &skeleton, &skeleton.rest_model, 1.1, |_| 1.0);
        for (i, (a, b)) in before.bones.iter().zip(&pose.bones).enumerate() {
            assert!(
                close(a.translation, b.translation),
                "{}: {} vs {}",
                pose.names[i],
                a.translation,
                b.translation
            );
            assert!(a.rotation.angle_between(b.rotation) < 1e-3);
        }
    }

    #[test]
    fn an_arm_raised_by_the_clip_is_raised_on_the_rig_with_its_own_length() {
        let skeleton = clips::skeleton();
        let mut pose = rig(&skeleton, 1.0);
        let mut model = skeleton.rest_model.clone();
        // The right arm straight out ahead (hanging along −Y turned to −Z), the hand with it.
        let ahead = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        for n in ["upper_arm_r", "lower_arm_r", "hand_r"] {
            model[skeleton.index_of(n).unwrap()].r = ahead;
        }
        let names = pose.clone();
        let ix = |n: &str| names.index_of(n).unwrap();
        let (sh, el, wr) = (ix("upper_arm_r"), ix("lower_arm_r"), ix("hand_r"));
        let upper = pose.bones[sh]
            .translation
            .distance(pose.bones[el].translation);
        let lower = pose.bones[el]
            .translation
            .distance(pose.bones[wr].translation);
        let legs_before = pose.bones[ix("foot_l")].translation;
        lay_over(&mut pose, &skeleton, &model, 1.0, |n| {
            if UPPER.contains(&n) { 1.0 } else { 0.0 }
        });
        let (s, e, w) = (
            pose.bones[sh].translation,
            pose.bones[el].translation,
            pose.bones[wr].translation,
        );
        assert!((s.distance(e) - upper).abs() < 1e-4);
        assert!((e.distance(w) - lower).abs() < 1e-4);
        assert!(w.z < s.z - 0.4, "the wrist out ahead: {s} {w}");
        assert!((w.y - s.y).abs() < 0.05, "level with the shoulder: {s} {w}");
        assert!(close(pose.bones[ix("foot_l")].translation, legs_before));
        // Half way, half raised.
        let mut half = rig(&skeleton, 1.0);
        lay_over(&mut half, &skeleton, &model, 1.0, |_| 0.5);
        let hw = half.bones[wr].translation;
        assert!(hw.z < s.z - 0.1 && hw.y < s.y - 0.1, "{hw}");
    }

    #[test]
    fn the_hips_go_down_with_the_clip_and_the_legs_hang_from_them() {
        let skeleton = clips::skeleton();
        let mut pose = rig(&skeleton, 1.0);
        let mut model = skeleton.rest_model.clone();
        let hips = skeleton.index_of("hips").unwrap();
        model[hips].t.y -= 0.3;
        let leg = pose.index_of("upper_leg_l").unwrap();
        let before = pose.bones[leg].translation;
        lay_over(&mut pose, &skeleton, &model, 1.0, |_| 1.0);
        let after = pose.bones[leg].translation;
        assert!((before.y - after.y - 0.3).abs() < 1e-3, "{before} {after}");
    }
}
