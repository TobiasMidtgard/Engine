//! Animal actions: a horse grazing, drinking, rearing, shaking its head and pawing; a dog
//! sitting, lying down, bowing to play, shaking off and sniffing. Each is a clip played over
//! the animal's graph ([`Animator::play_over`]) that frees the legs it moves from the gait with
//! its `release` curves ([`crate::build::quadruped`]).
//!
//! Three ideas are borrowed from MotionBricks (see
//! `engine-design/anim-animals-wallrun.md`), with no part of it used:
//! - **Target-pose entries.** An action may have several entry clips that end in the same pose
//!   (a dog lies down from standing or from a sit). The one whose first pose is nearest the pose
//!   shown now is played, and its fade-in is set from how far that is ([`fade_for`]).
//! - **Smart spots.** An [`ActionSpot`] (a trough, a patch of grass) names the actions it is
//!   for and the point they are about. An animal that stops within its radius plays the first
//!   of them it has, and while the clip's `reach` curve is up its neck reaches the head for the
//!   point ([`reach_heads`]), so the muzzle meets the water wherever the animal stopped.
//! - **Actions asked for as data.** A game asks with [`AnimalActions::request`] (or a parameter
//!   `act.<action>` rising past 0.5); requests queue, and a queued action cuts into the one
//!   playing at its chain point (a dog that sat lies down from the sit), else waits for it.
//!
//! An idle picker plays one of the animal's idle actions (deterministic by seed) when it has
//! stood still a while.
//!
//! The wild animals ([`crate::build::wild`]: deer, wolf, boar, rabbit, sheep, bear, rat, fox) also
//! *hold* actions while a parameter is up: `downed` (it falls on its side), `lie` or `rest`,
//! `stand` (a bear up on its hind legs), `drag` (a wolf backing away with its kill, on the
//! move), `snarl` (a wolf), `crouch` (a wolf low before it lunges, or stalking, on the move),
//! `alert` and `graze`, in that order of precedence. The clip plays to its held pose and stays there; when
//! the parameter falls it plays on to its end (the animal gets up, lifts its head). A higher
//! one cuts in at once only for `downed`; the others wait for the one playing to finish. The
//! triggers `flinch`, `rear`, `howl`, `bark` and `bite` (a wolf; `attack_light` is its bite
//! too, with the `bite` event as the jaws close), `huff` and `ground_slap` (a bear) cut in at
//! once and, like a fall, play on the move; so does a rat's `groom` (it sits up and washes its
//! face) and a fox's `pounce` (its mousing leap, the `pounce_land` event as it comes down).

use std::collections::HashMap;
use std::sync::Arc;

use engine_core::prelude::*;
use engine_world::MoveIntent;
use engine_world::animation::AnimationParams;

use crate::build::quadruped::sized_name;
use crate::build::{dog, horse, wild};
use crate::xform::rotation_between;
use crate::{AnimationLibrary, Animator};

/// Below this ground speed an animal is standing, m/s (scaled by its size).
const STILL_SPEED: f32 = 0.15;
/// Above it an action under way is cut short, m/s (scaled).
const MOVING_SPEED: f32 = 0.6;
/// How long an animal must have stood before a spot's action starts, s.
const SPOT_SETTLE: f32 = 0.4;
/// Fade-in bounds for an action's entry, s (MotionBricks' transitions run 0.6-1.9 s for whole
/// moves; an overlay onto a standing animal needs far less).
const FADE_MIN: f32 = 0.15;
const FADE_MAX: f32 = 0.6;
/// Seconds of fade per body height of pose distance.
const FADE_PER_HEIGHT: f32 = 3.0;
const FADE_OUT: f32 = 0.4;
/// How long an animal must have stood before a held action (other than a fall) starts, s.
const HOLD_SETTLE: f32 = 0.25;
/// The longest fade into an action that cuts in (a flinch, a fall), s.
const FADE_URGENT: f32 = 0.12;
/// The most each neck bone turns toward a spot's point, degrees.
const REACH_PER_BONE: f32 = 25.0;

/// Which animal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AnimalKind {
    #[default]
    Horse,
    Dog,
    /// A deer, wolf, boar or rabbit.
    Wild(wild::Wild),
}

/// One action an animal has.
struct ActionDef {
    name: &'static str,
    /// Clips that perform it (base names, before any size suffix), first the usual one.
    entries: &'static [&'static str],
    /// Seconds into it from which a queued action may cut in (its hold), if it may.
    chain_from: Option<f32>,
    /// Played by the idle picker.
    idle: bool,
    /// Seconds into it where it holds while its parameter is up (wild animals' held actions).
    hold: Option<f32>,
    /// Plays on while the animal moves (a flinch, a deer rearing as it bolts, a fall).
    moving_ok: bool,
}

impl ActionDef {
    const fn new(name: &'static str, entries: &'static [&'static str], idle: bool) -> Self {
        Self {
            name,
            entries,
            chain_from: None,
            idle,
            hold: None,
            moving_ok: false,
        }
    }
}

const HORSE_ACTIONS: &[ActionDef] = &[
    ActionDef {
        name: "graze",
        entries: &["horse_graze"],
        chain_from: Some(4.0),
        idle: true,
        hold: None,
        moving_ok: false,
    },
    ActionDef {
        name: "drink",
        entries: &["horse_drink"],
        chain_from: Some(3.8),
        idle: false,
        hold: None,
        moving_ok: false,
    },
    ActionDef {
        name: "rear",
        entries: &["horse_rear"],
        chain_from: None,
        idle: false,
        hold: None,
        moving_ok: false,
    },
    ActionDef {
        name: "shake",
        entries: &["horse_shake"],
        chain_from: None,
        idle: true,
        hold: None,
        moving_ok: false,
    },
    ActionDef {
        name: "paw",
        entries: &["horse_paw"],
        chain_from: None,
        idle: true,
        hold: None,
        moving_ok: false,
    },
];

const DOG_ACTIONS: &[ActionDef] = &[
    jolt("bark", &["dog_bark"]),
    // Snapping a scrap out of the air and wagging go on the move; begging sits.
    jolt("catch", &["dog_catch"]),
    jolt("wag", &["dog_wag"]),
    ActionDef::new("beg", &["dog_beg"], false),
    held("snarl", &["dog_snarl"], wild::SNARL_HOLD),
    ActionDef {
        name: "sit",
        entries: &["dog_sit"],
        chain_from: Some(1.4),
        idle: true,
        hold: None,
        moving_ok: false,
    },
    ActionDef {
        name: "lie",
        entries: &["dog_lie", "dog_lie_from_sit"],
        chain_from: None,
        idle: true,
        hold: None,
        moving_ok: false,
    },
    ActionDef {
        name: "play_bow",
        entries: &["dog_play_bow"],
        chain_from: None,
        idle: true,
        hold: None,
        moving_ok: false,
    },
    ActionDef {
        name: "shake_off",
        entries: &["dog_shake_off"],
        chain_from: None,
        idle: false,
        hold: None,
        moving_ok: false,
    },
    ActionDef {
        name: "sniff",
        entries: &["dog_sniff"],
        chain_from: None,
        idle: true,
        hold: None,
        moving_ok: false,
    },
];

/// A wild animal's held action.
const fn held(name: &'static str, entries: &'static [&'static str], hold: f32) -> ActionDef {
    ActionDef {
        hold: Some(hold),
        ..ActionDef::new(name, entries, false)
    }
}

/// A held action that goes on while it moves (a wolf backing away dragging its kill).
const fn held_moving(name: &'static str, entries: &'static [&'static str], hold: f32) -> ActionDef {
    ActionDef {
        hold: Some(hold),
        moving_ok: true,
        ..ActionDef::new(name, entries, false)
    }
}

/// A one-shot that cuts in and plays on the move.
const fn jolt(name: &'static str, entries: &'static [&'static str]) -> ActionDef {
    ActionDef {
        moving_ok: true,
        ..ActionDef::new(name, entries, false)
    }
}

/// A wild animal's fall: held, and played on the move.
const fn fall(entries: &'static [&'static str]) -> ActionDef {
    ActionDef {
        hold: Some(wild::FALL_HOLD),
        moving_ok: true,
        ..ActionDef::new("fall", entries, false)
    }
}

const DEER_ACTIONS: &[ActionDef] = &[
    held("graze", &["deer_graze"], wild::GRAZE_HOLD),
    held("lie", &["deer_lie"], wild::LIE_HOLD),
    held("alert", &["deer_alert"], wild::ALERT_HOLD),
    fall(&["deer_fall"]),
    jolt("flinch", &["deer_flinch"]),
    jolt("rear", &["deer_rear"]),
];
const GOAT_ACTIONS: &[ActionDef] = &[
    held("graze", &["goat_graze"], wild::GRAZE_HOLD),
    held("lie", &["goat_lie"], wild::LIE_HOLD),
    held("alert", &["goat_alert"], wild::ALERT_HOLD),
    fall(&["goat_fall"]),
    jolt("flinch", &["goat_flinch"]),
    jolt("rear", &["goat_rear"]),
];
const WOLF_ACTIONS: &[ActionDef] = &[
    held("graze", &["wolf_graze"], wild::GRAZE_HOLD),
    held("lie", &["wolf_lie"], wild::LIE_HOLD),
    held("alert", &["wolf_alert"], wild::ALERT_HOLD),
    fall(&["wolf_fall"]),
    jolt("flinch", &["wolf_flinch"]),
    ActionDef::new("howl", &["wolf_howl"], false),
    held("snarl", &["wolf_snarl"], wild::SNARL_HOLD),
    held_moving("drag", &["wolf_drag"], wild::DRAG_HOLD),
    jolt("bark", &["wolf_bark"]),
    held_moving("crouch", &["wolf_crouch"], wild::CROUCH_HOLD),
    jolt("bite", &["wolf_bite"]),
];
const BOAR_ACTIONS: &[ActionDef] = &[
    held("graze", &["boar_graze"], wild::GRAZE_HOLD),
    held("lie", &["boar_lie"], wild::LIE_HOLD),
    held("alert", &["boar_alert"], wild::ALERT_HOLD),
    fall(&["boar_fall"]),
    jolt("flinch", &["boar_flinch"]),
];
const SHEEP_ACTIONS: &[ActionDef] = &[
    held("graze", &["sheep_graze"], wild::GRAZE_HOLD),
    held("lie", &["sheep_lie"], wild::LIE_HOLD),
    held("alert", &["sheep_alert"], wild::ALERT_HOLD),
    fall(&["sheep_fall"]),
    jolt("flinch", &["sheep_flinch"]),
];
const BEAR_ACTIONS: &[ActionDef] = &[
    held("graze", &["bear_graze"], wild::GRAZE_HOLD),
    held("lie", &["bear_lie"], wild::LIE_HOLD),
    held("alert", &["bear_alert"], wild::ALERT_HOLD),
    held("stand", &["bear_stand"], wild::STAND_HOLD),
    fall(&["bear_fall"]),
    jolt("flinch", &["bear_flinch"]),
    jolt("huff", &["bear_huff"]),
    jolt("ground_slap", &["bear_ground_slap"]),
];
/// A rat: `graze` sits up to eat from its hands, `alert` rears up on its hind feet, `groom`
/// washes its face.
const RAT_ACTIONS: &[ActionDef] = &[
    held("graze", &["rat_graze"], wild::GRAZE_HOLD),
    held("lie", &["rat_lie"], wild::LIE_HOLD),
    held("alert", &["rat_alert"], wild::ALERT_HOLD),
    fall(&["rat_fall"]),
    jolt("flinch", &["rat_flinch"]),
    jolt("groom", &["rat_groom"]),
];
/// A fox: `graze` is mousing (the nose over the grass, listening), `lie` curls it up with
/// its brush over its nose, `alert` points with a forepaw lifted, `pounce` is the mousing
/// leap.
const FOX_ACTIONS: &[ActionDef] = &[
    held("graze", &["fox_graze"], wild::GRAZE_HOLD),
    held("lie", &["fox_lie"], wild::LIE_HOLD),
    held("alert", &["fox_alert"], wild::ALERT_HOLD),
    fall(&["fox_fall"]),
    jolt("flinch", &["fox_flinch"]),
    jolt("pounce", &["fox_pounce"]),
];
const RABBIT_ACTIONS: &[ActionDef] = &[
    held("graze", &["rabbit_graze"], wild::GRAZE_HOLD),
    held("lie", &["rabbit_lie"], wild::LIE_HOLD),
    held("alert", &["rabbit_alert"], wild::ALERT_HOLD),
    fall(&["rabbit_fall"]),
    jolt("flinch", &["rabbit_flinch"]),
];

/// Held actions by the parameter that holds them, first the one that wins.
const HELD_BY: [(&str, &str); 9] = [
    ("downed", "fall"),
    ("lie", "lie"),
    ("rest", "lie"),
    ("stand", "stand"),
    ("drag", "drag"),
    ("snarl", "snarl"),
    ("crouch", "crouch"),
    ("alert", "alert"),
    ("graze", "graze"),
];

/// Triggers that play an animal's action at once (those it has).
const TRIGGERED: [&str; 15] = [
    "beg",
    "catch",
    "wag",
    "sniff",
    "play_bow",
    "flinch",
    "groom",
    "pounce",
    "rear",
    "howl",
    "bark",
    "huff",
    "ground_slap",
    "bite",
    "attack_light",
];

/// The action a trigger plays: an `attack_light` (a wild animal's attack, as NPC AI sends it)
/// is a wolf's `bite`.
fn triggered_action(trigger: &str) -> &str {
    match trigger {
        "attack_light" => "bite",
        t => t,
    }
}

impl AnimalKind {
    /// The animal a skeleton is, if it is one with actions.
    pub fn of_skeleton(name: &str) -> Option<AnimalKind> {
        // A horse rig fitted to a model: `horse.<file>` (the paddock's rigged file) or
        // `horse@<size>.<file>` (any other horse model, with actions of its own size).
        let fitted = |sep: char| {
            name.strip_prefix(horse::SKELETON)
                .is_some_and(|rest| rest.starts_with(sep))
        };
        if name == horse::SKELETON || fitted('.') || fitted('@') {
            Some(AnimalKind::Horse)
        } else if name == dog::SKELETON || name.starts_with("dog@") {
            Some(AnimalKind::Dog)
        } else {
            wild::Wild::of_skeleton(name).map(AnimalKind::Wild)
        }
    }

    fn actions(self) -> &'static [ActionDef] {
        match self {
            AnimalKind::Horse => HORSE_ACTIONS,
            AnimalKind::Dog => DOG_ACTIONS,
            AnimalKind::Wild(wild::Wild::Deer) => DEER_ACTIONS,
            AnimalKind::Wild(wild::Wild::Wolf) => WOLF_ACTIONS,
            AnimalKind::Wild(wild::Wild::Boar) => BOAR_ACTIONS,
            AnimalKind::Wild(wild::Wild::Rabbit) => RABBIT_ACTIONS,
            AnimalKind::Wild(wild::Wild::Sheep) => SHEEP_ACTIONS,
            AnimalKind::Wild(wild::Wild::Bear) => BEAR_ACTIONS,
            AnimalKind::Wild(wild::Wild::Rat) => RAT_ACTIONS,
            AnimalKind::Wild(wild::Wild::Fox) => FOX_ACTIONS,
            AnimalKind::Wild(wild::Wild::Goat) => GOAT_ACTIONS,
        }
    }

    fn def(self, action: &str) -> Option<&'static ActionDef> {
        self.actions().iter().find(|a| a.name == action)
    }

    /// The action names it has.
    pub fn action_names(self) -> impl Iterator<Item = &'static str> {
        self.actions().iter().map(|a| a.name)
    }

    fn neck(self) -> &'static [&'static str] {
        match self {
            AnimalKind::Horse => &["neck_1", "neck_2", "neck_3", "head"],
            AnimalKind::Dog | AnimalKind::Wild(_) => &["neck_1", "neck_2", "head"],
        }
    }

    /// Where the muzzle is in the head's frame at full size, and the head's rest height there.
    fn muzzle(self) -> (Vec3, f32) {
        match self {
            AnimalKind::Horse => (horse::MUZZLE, horse::head_height()),
            AnimalKind::Dog => (dog::MUZZLE, 0.69),
            AnimalKind::Wild(w) => wild::muzzle(w),
        }
    }
}

/// An action under way.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayingAction {
    pub action: String,
    /// The clip chosen for it (with its size suffix).
    pub clip: String,
    /// Seconds into it.
    pub time: f32,
    /// How far the pose was from the clip's first one when it started (RMS over the bones, m),
    /// and the fade-in that gave.
    pub distance: f32,
    pub fade_in: f32,
}

/// A horse's or a dog's actions (published): what is playing, what is asked for, and the
/// idle picker. Given to every horse and dog body; a game turns the picker off with
/// `idle_after` 0.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimalActions {
    pub kind: AnimalKind,
    /// Seconds standing still before the idle picker plays an action (0 = never).
    pub idle_after: f32,
    pub seed: u32,
    /// Actions asked for, played in turn.
    pub queue: Vec<String>,
    pub playing: Option<PlayingAction>,
    /// The point the head reaches for while a clip's `reach` curve is up (world), from the
    /// spot it stopped at.
    pub reach_to: Option<DVec3>,
    #[serde(skip)]
    still: f32,
    #[serde(skip)]
    last: Option<DVec3>,
    #[serde(skip)]
    picks: u32,
    /// Parameters `act.<action>` that were up last frame.
    #[serde(skip)]
    raised: Vec<String>,
    /// Stopped at a spot (until it moves again), and the action it is for.
    #[serde(skip)]
    spotted: bool,
    #[serde(skip)]
    spot_action: Option<String>,
    /// An action to start at once (a trigger, a fall).
    #[serde(skip)]
    urgent: Option<String>,
}

impl Default for AnimalActions {
    fn default() -> Self {
        Self::new(AnimalKind::Horse, 0)
    }
}

impl AnimalActions {
    pub fn new(kind: AnimalKind, seed: u32) -> Self {
        Self {
            kind,
            idle_after: 9.0,
            seed,
            queue: Vec::new(),
            playing: None,
            reach_to: None,
            still: 0.0,
            last: None,
            picks: 0,
            raised: Vec::new(),
            spotted: false,
            spot_action: None,
            urgent: None,
        }
    }

    /// Ask for an action by name (`graze`, `sit`...); unknown names are ignored.
    pub fn request(&mut self, action: &str) {
        if self.kind.action_names().any(|a| a == action) {
            self.queue.push(action.to_string());
        }
    }
}

/// A place an animal does something (published): the actions it is for (the first one the
/// animal has is played), the point they are about (the water's surface, the grass; local,
/// m) and how near the animal must stop, m.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ActionSpot {
    pub actions: Vec<String>,
    pub point: Vec3,
    pub radius: f32,
}

/// Give every horse and dog body its [`AnimalActions`].
pub(crate) fn give_animal_actions(
    mut commands: Commands,
    q: Query<(Entity, &Animator), Without<AnimalActions>>,
) {
    for (entity, animator) in &q {
        if let Some(kind) = AnimalKind::of_skeleton(&animator.skeleton.name) {
            commands
                .entity(entity)
                .try_insert(AnimalActions::new(kind, entity.to_bits() as u32));
        }
    }
}

/// How long to fade into a clip whose first pose is `distance` (RMS, m) from the pose shown,
/// for a body `height` m tall: the farther the pose has to travel, the longer.
pub fn fade_for(distance: f32, height: f32) -> f32 {
    (FADE_MIN + FADE_PER_HEIGHT * distance / height.max(0.1)).clamp(FADE_MIN, FADE_MAX)
}

/// A clip's first pose in model space (bone positions).
fn first_pose(clip: &crate::clip::AnimationClip, s: &crate::skeleton::Skeleton) -> Vec<Vec3> {
    let binding = crate::clip::ClipBinding::new(clip, s);
    let mut local = s.rest.clone();
    clip.sample(0.0, &binding, &mut local);
    let mut model = s.rest_model.clone();
    s.to_model(&local, &mut model);
    model.iter().map(|x| x.t).collect()
}

/// RMS distance between two poses' bone positions, m.
pub fn pose_distance(a: &[Vec3], b: &[Vec3]) -> f32 {
    let n = a.len().min(b.len()).max(1);
    let sum: f32 = a.iter().zip(b).map(|(p, q)| p.distance_squared(*q)).sum();
    (sum / n as f32).sqrt()
}

/// Of an action's entry clips, the one to play from the pose shown: (clip, distance).
fn choose_entry(
    def: &ActionDef,
    animator: &Animator,
    library: &AnimationLibrary,
    cache: &mut HashMap<String, Arc<Vec<Vec3>>>,
) -> Option<(Arc<crate::clip::AnimationClip>, f32)> {
    let s = &animator.skeleton;
    let shown: Vec<Vec3> = animator.model.iter().map(|x| x.t).collect();
    def.entries
        .iter()
        .filter_map(|base| {
            let name = sized_name(base, &s.name);
            let clip = library.clips.get(&name)?.clone();
            let pose = cache
                .entry(name)
                .or_insert_with(|| Arc::new(first_pose(&clip, s)))
                .clone();
            Some((clip, pose_distance(&shown, &pose)))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

fn hash(seed: u32, n: u32) -> u32 {
    let mut x = seed.wrapping_mul(0x9e37_79b9) ^ n.wrapping_mul(0x85eb_ca6b);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^ (x >> 15)
}

/// Run each animal's actions (`AnimSet::Setup`): spots, parameters and the idle picker ask for
/// them, the queue starts them with the nearest entry, and moving off cuts them short.
#[allow(clippy::type_complexity)]
pub(crate) fn run_animal_actions(
    time: Res<Time>,
    library: Res<AnimationLibrary>,
    spots: Query<(&GlobalTransform, &ActionSpot)>,
    mut q: Query<(
        &GlobalTransform,
        &mut Animator,
        &mut AnimalActions,
        Option<&AnimationParams>,
        Option<&LocalTimeScale>,
        Option<&MoveIntent>,
    )>,
    mut cache: Local<HashMap<String, Arc<Vec<Vec3>>>>,
) {
    for (gt, mut animator, mut actions, params, local, intent) in &mut q {
        let dt = time.delta_for(local);
        if dt <= 0.0 {
            continue;
        }
        let actions = &mut *actions;
        let kind = actions.kind;
        let height = animator
            .skeleton
            .index_of("body")
            .map_or(1.0, |b| animator.skeleton.rest_model[b].t.y);
        let size = gt.scale().y * height;
        let here = gt.translation();
        let speed = actions
            .last
            .map_or(0.0, |p| (here - p).with_y(0.0).length() as f32 / dt);
        actions.last = Some(here);
        if speed < STILL_SPEED * size {
            actions.still += dt;
        } else {
            actions.still = 0.0;
            actions.spotted = false;
            actions.spot_action = None;
            actions.reach_to = None;
        }

        // What is playing: the overlay it started, or nothing if something else took over.
        if let Some(p) = &mut actions.playing {
            match animator.overlay() {
                Some(o) if o.clip.name == p.clip => p.time = o.time,
                _ => actions.playing = None,
            }
        }
        if let Some(p) = &actions.playing
            && p.time >= library.clips.get(&p.clip).map_or(0.0, |c| c.duration)
        {
            actions.playing = None;
            actions.still = 0.0;
        }
        let moving_ok = actions
            .playing
            .as_ref()
            .and_then(|p| kind.def(&p.action))
            .is_some_and(|d| d.moving_ok);
        if actions.playing.is_some() && !moving_ok && speed > MOVING_SPEED * size {
            animator.stop_overlay(0.3);
            actions.playing = None;
            actions.queue.clear();
        }

        // Asked for by parameters.
        if let Some(params) = params {
            for name in kind.action_names() {
                let key = format!("act.{name}");
                let up = params.get(&key) > 0.5;
                let was = actions.raised.contains(&key);
                if up && !was {
                    actions.raised.push(key);
                    actions.request(name);
                } else if !up && was {
                    actions.raised.retain(|r| *r != key);
                }
            }
        }

        // Held actions: the parameter that wins holds its action at its held pose; the one
        // under way plays on once its parameter falls (or another wins), and a fall cuts in.
        if let Some(params) = params {
            let want = HELD_BY
                .iter()
                .find(|(param, action)| {
                    // A crouching MoveIntent crouches as the parameter does.
                    let up = params.get(param) > 0.5
                        || (*param == "crouch" && intent.is_some_and(|i| i.crouch));
                    up && kind.def(action).is_some()
                })
                .map(|(_, action)| *action);
            if let Some(p) = &actions.playing
                && let Some(hold) = kind.def(&p.action).and_then(|d| d.hold)
            {
                let keep = want == Some(p.action.as_str());
                animator.set_overlay_rate(if keep && p.time >= hold { 0.0 } else { 1.0 });
            }
            if let Some(want) = want {
                let playing = actions.playing.as_ref().is_some_and(|p| p.action == want);
                let asked = actions.queue.iter().any(|q| q == want)
                    || actions.urgent.as_deref() == Some(want);
                let def = kind.def(want);
                if !playing && !asked {
                    if def.is_some_and(|d| d.moving_ok) {
                        actions.urgent = Some(want.to_string());
                    } else if actions.still > HOLD_SETTLE {
                        actions.queue.insert(0, want.to_string());
                    }
                }
            }
        }

        // Triggers that cut in (not while it lies fallen).
        let fallen = actions.playing.as_ref().is_some_and(|p| p.action == "fall")
            || actions.urgent.as_deref() == Some("fall");
        let pulled: Vec<String> = animator
            .triggers
            .iter()
            .map(|t| t.0.clone())
            .filter(|t| TRIGGERED.contains(&t.as_str()) && kind.def(triggered_action(t)).is_some())
            .collect();
        if !pulled.is_empty() {
            animator.triggers.retain(|t| !pulled.contains(&t.0));
            if !fallen {
                actions.urgent = pulled.last().map(|t| triggered_action(t).to_string());
            }
        }

        // A spot it has stopped at: the head reaches for its point, and its action is asked
        // for unless it already has been.
        if !actions.spotted && actions.still > SPOT_SETTLE {
            let near = spots.iter().find_map(|(sgt, spot)| {
                let center = sgt.translation();
                let off = (center - here).with_y(0.0).length() as f32;
                if off > spot.radius {
                    return None;
                }
                let action = spot
                    .actions
                    .iter()
                    .find(|a| kind.action_names().any(|n| n == a.as_str()))?;
                Some((action.clone(), sgt.transform_point(spot.point.as_dvec3())))
            });
            if let Some((action, point)) = near {
                actions.spotted = true;
                actions.reach_to = Some(point);
                let asked = actions.queue.contains(&action)
                    || actions.playing.as_ref().is_some_and(|p| p.action == action);
                if !asked {
                    actions.request(&action);
                }
                actions.spot_action = Some(action);
            }
        }
        let idle = actions.playing.is_none() && actions.queue.is_empty();

        // The idle picker.
        if idle && actions.idle_after > 0.0 && actions.still > actions.idle_after {
            let pool: Vec<&str> = kind
                .actions()
                .iter()
                .filter(|a| a.idle)
                .map(|a| a.name)
                .collect();
            if !pool.is_empty() {
                let pick = pool[hash(actions.seed, actions.picks) as usize % pool.len()];
                actions.picks += 1;
                actions.still = 0.0;
                actions.request(pick);
            }
        }

        // What cuts in starts now, from whatever is shown.
        if let Some(name) = actions.urgent.take()
            && let Some(def) = kind.def(&name)
            && let Some((clip, distance)) = choose_entry(def, &animator, &library, &mut cache)
        {
            actions.queue.retain(|q| *q != name);
            actions.reach_to = None;
            let fade_in = fade_for(distance, height).min(FADE_URGENT);
            actions.playing = Some(PlayingAction {
                action: name,
                clip: clip.name.clone(),
                time: 0.0,
                distance,
                fade_in,
            });
            animator.play_over(clip, fade_in, FADE_OUT);
            continue;
        }

        // Start the next action asked for, cutting in at the playing one's chain point.
        let ready = match &actions.playing {
            None => true,
            Some(p) => kind
                .actions()
                .iter()
                .find(|a| a.name == p.action)
                .and_then(|a| a.chain_from)
                .is_some_and(|from| p.time >= from),
        };
        if ready && !actions.queue.is_empty() {
            let name = actions.queue.remove(0);
            let Some(def) = kind.actions().iter().find(|a| a.name == name) else {
                continue;
            };
            if let Some((clip, distance)) = choose_entry(def, &animator, &library, &mut cache) {
                // The head reaches only in the action its spot is for.
                if actions.spot_action.as_deref() != Some(name.as_str()) {
                    actions.reach_to = None;
                }
                let fade_in = fade_for(distance, height);
                actions.playing = Some(PlayingAction {
                    action: name,
                    clip: clip.name.clone(),
                    time: 0.0,
                    distance,
                    fade_in,
                });
                animator.play_over(clip, fade_in, FADE_OUT);
            }
        }
    }
}

/// Turn the neck of an animal at a spot so its muzzle meets the spot's point, as far as the
/// playing clip's `reach` curve asks (`AnimSet::Ik`): cyclic coordinate descent from the head
/// down the neck, each bone turning at most [`REACH_PER_BONE`].
pub(crate) fn reach_heads(mut q: Query<(&GlobalTransform, &mut Animator, &AnimalActions)>) {
    for (gt, mut animator, actions) in &mut q {
        let Some(point) = actions.reach_to else {
            continue;
        };
        let w = animator.curve("reach").clamp(0.0, 1.0);
        if w <= 1e-3 {
            continue;
        }
        let skeleton = animator.skeleton.clone();
        let bones: Vec<usize> = actions
            .kind
            .neck()
            .iter()
            .filter_map(|b| skeleton.index_of(b))
            .collect();
        let Some(&head) = bones.last() else {
            continue;
        };
        let (muzzle, rest_height) = actions.kind.muzzle();
        let scale = if rest_height > 0.0 {
            skeleton.rest_model[head].t.y / rest_height
        } else {
            1.0
        };
        let muzzle = muzzle * scale;
        let inv = gt.inverse();
        let target = inv.transform_point3(point).as_vec3();
        let limit = REACH_PER_BONE.to_radians() * w;
        let mut edit = animator.edit();
        for _ in 0..2 {
            for &b in bones.iter().rev() {
                let p = edit.position(b);
                let tip = edit.model[head].transform_point(muzzle);
                let (from, to) = (tip - p, target - p);
                if from.length_squared() < 1e-6 || to.length_squared() < 1e-6 {
                    continue;
                }
                let turn = rotation_between(from.normalize(), to.normalize());
                let (axis, angle) = turn.to_axis_angle();
                let angle = angle.min(limit) * w;
                if angle > 1e-4 {
                    edit.rotate_model(b, Quat::from_axis_angle(axis, angle));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::{dog, horse, wild};

    #[test]
    fn a_far_pose_fades_in_longer_within_bounds() {
        assert_eq!(fade_for(0.0, 0.5), FADE_MIN);
        assert!(fade_for(0.05, 0.5) > FADE_MIN);
        assert_eq!(fade_for(5.0, 0.5), FADE_MAX);
    }

    #[test]
    fn a_sitting_dog_lies_down_from_the_sit() {
        let s = dog::skeleton(1.0);
        let clips = dog::action_clips(&s, 1.0);
        let get = |n: &str| clips.iter().find(|c| c.name == n).expect(n);
        let sit = get("dog_sit");
        // Halfway through the sit's hold.
        let binding = crate::clip::ClipBinding::new(sit, &s);
        let mut local = s.rest.clone();
        sit.sample(2.0, &binding, &mut local);
        let mut model = s.rest_model.clone();
        s.to_model(&local, &mut model);
        let sitting: Vec<Vec3> = model.iter().map(|x| x.t).collect();
        let standing: Vec<Vec3> = s.rest_model.iter().map(|x| x.t).collect();
        let from_stand = first_pose(get("dog_lie"), &s);
        let from_sit = first_pose(get("dog_lie_from_sit"), &s);
        assert!(pose_distance(&sitting, &from_sit) < pose_distance(&sitting, &from_stand));
        assert!(pose_distance(&standing, &from_stand) < pose_distance(&standing, &from_sit));
    }

    #[test]
    fn every_action_has_its_clips_at_every_size() {
        let h = horse::skeleton();
        let names: Vec<String> = horse::clips(&h).into_iter().map(|c| c.name).collect();
        for def in HORSE_ACTIONS {
            for e in def.entries {
                assert!(names.iter().any(|n| n == e), "{e}");
            }
        }
        for scale in [1.0, dog::scale_for_height(0.35)] {
            let s = dog::skeleton(scale);
            let names: Vec<String> = dog::action_clips(&s, scale)
                .into_iter()
                .map(|c| c.name)
                .collect();
            for def in DOG_ACTIONS {
                for e in def.entries {
                    let want = sized_name(e, &s.name);
                    assert!(names.contains(&want), "{want}");
                }
            }
        }
    }

    #[test]
    fn wild_animals_hold_their_poses_clear_of_the_fade_out() {
        for kind in wild::ALL {
            for scale in [1.0, 0.5] {
                let s = wild::skeleton(kind, scale);
                let clips = wild::action_clips(kind, &s, scale);
                for def in AnimalKind::Wild(kind).actions() {
                    for e in def.entries {
                        let want = sized_name(e, &s.name);
                        let clip = clips.iter().find(|c| c.name == want).expect(&want);
                        if let Some(hold) = def.hold {
                            assert!(hold + FADE_OUT <= clip.duration, "{want} holds in its fade");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn requests_ignore_actions_the_animal_lacks() {
        let mut a = AnimalActions::new(AnimalKind::Dog, 1);
        a.request("graze");
        a.request("sit");
        assert_eq!(a.queue, vec!["sit".to_string()]);
    }
}
