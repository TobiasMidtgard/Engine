//! Talking: a person saying a line ([`Speaking`]) moves its mouth with the words, wears the
//! line's mood, looks at the one it speaks to (glancing away as it starts a longer line, the
//! way people gather their thoughts, and back as it finishes), nods its head on the stressed
//! words, raises its brows on emphasis and at a question's end, and talks with its hands when
//! they are free: open palms, a hand offered, a hand to its own chest for "I", a shrug for a
//! question, hands together. The one spoken to looks back at the speaker and nods now and
//! then where a phrase ends.
//!
//! - [`lipsync`] turns the text into a timed mouth track (until voices exist).
//! - [`ConversationCamera`] frames a conversation over the listener's shoulder; scripts ask
//!   for it with `anim.talk_camera`.
//!
//! Gestures are arm poses in the humanoid graph ([`crate::build::humanoid::TALK_GESTURE`]),
//! raised by the talk system only while the body stands or sits idle with empty hands.

pub mod lipsync;

use std::sync::Arc;

use engine_core::prelude::*;
use engine_world::animation::AnimationParams;

use crate::animator::Animator;
use crate::build::humanoid::{TALK_GESTURE, TALK_GESTURE_KIND};
use crate::ik::{look_at, to_model, to_world};
use crate::xform::smoothing;
use engine_world::speech::{LineKind, reading_time};
pub use lipsync::{Mouth, Track, Viseme};

/// A line being said now ([`engine_world::speech`]: the engine puts it on the speaker from
/// each `SpokenLine` and takes it off when the line is over).
pub use engine_world::speech::Speaking;

/// How much bigger a shouted line's mouth and brows are.
const SHOUT: f32 = 1.45;

/// A line's mood, from its tag (`Speaking::mood`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Mood {
    #[default]
    Neutral,
    Happy,
    Angry,
    Afraid,
    Sad,
    Pained,
}

impl Mood {
    /// The mood and voice a line's tags give: `angry`, `afraid`, `sad`, `happy`, `pained`
    /// (and a few kin, like `scared` or `hurt`), `shout`, `whisper`.
    pub fn parse(tags: &str) -> (Self, f32) {
        let mut mood = Mood::Neutral;
        let mut voice = 1.0f32;
        for tag in tags
            .split(|c: char| c.is_whitespace() || c == ',' || c == '#')
            .filter(|t| !t.is_empty())
        {
            match tag.to_ascii_lowercase().as_str() {
                "happy" | "glad" | "laugh" | "warm" | "amused" => mood = Mood::Happy,
                "angry" | "furious" | "cold" | "stern" => mood = Mood::Angry,
                "afraid" | "scared" | "fear" | "nervous" => mood = Mood::Afraid,
                "sad" | "grief" | "sorry" | "tired" => mood = Mood::Sad,
                "pained" | "hurt" | "dying" | "wounded" => mood = Mood::Pained,
                "shout" | "yell" => voice = SHOUT,
                "whisper" | "quiet" | "murmur" => voice = 0.5,
                _ => {}
            }
        }
        (mood, voice)
    }
}

/// What talking does to a face this frame (read by [`crate::face`]).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TalkFace {
    pub mouth: Mouth,
    /// How much each mood shows, 0..1 (eased between lines).
    pub moods: [f32; 6],
    /// Brows raised for emphasis or a question, 0..1.
    pub brows: f32,
    /// Where to look (world), if at someone.
    pub look: Option<DVec3>,
    /// Glancing away from them, radians (left, up) added to the gaze.
    pub away: Vec2,
}

impl TalkFace {
    pub fn mood(&self, m: Mood) -> f32 {
        self.moods[m as usize]
    }
}

/// Gesture poses, by `talk_gesture_kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    /// Both palms open and up.
    Open = 0,
    /// The right hand offered, palm up.
    Offer = 1,
    /// The right hand on the chest ("I", "me").
    Own = 2,
    /// Hands open at the sides, shoulders up (a question, "who knows").
    Shrug = 3,
    /// Hands loosely together in front.
    Together = 4,
    /// The right hand pointing ahead ("you", "there").
    Point = 5,
}

/// How long a gesture takes to rise and to fall, s.
const GESTURE_RISE: f32 = 0.4;
const GESTURE_FALL: f32 = 0.55;
/// Lines shorter than this get no glance away at their start, s.
const AVERT_MIN_LINE: f32 = 1.2;
/// How long after its last line a speaker's mood and look linger, s.
const LINGER: f32 = 1.2;

/// One person's talking state (added to anyone who speaks or is spoken to).
#[derive(Component, Debug, Clone, Default)]
pub struct Talker {
    key: Option<(String, u64)>,
    track: Option<Arc<Track>>,
    started: f64,
    mood: Mood,
    voice: f32,
    to: Option<Entity>,
    rng: u64,
    /// Glancing away until (line time s), toward.
    avert: Option<(f32, Vec2)>,
    gesture: Option<(Gesture, f32, f32)>,
    gesture_weight: f32,
    next_phrase: usize,
    /// Since the last line ended, s (None while speaking).
    quiet_for: Option<f32>,
    /// Listening to someone: who, and their line's start (to follow their phrase ends).
    listening: Option<(Entity, f64)>,
    nods: Vec<f64>,
    nod: f32,
    pub face: TalkFace,
}

impl Talker {
    /// Whether it is saying a line now.
    pub fn speaking(&self) -> bool {
        self.track.is_some() && self.quiet_for.is_none()
    }

    /// Who it listens to.
    pub fn listening_to(&self) -> Option<Entity> {
        self.listening.map(|l| l.0)
    }
}

fn splitmix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

fn unit(rng: &mut u64) -> f32 {
    *rng = splitmix(*rng);
    (*rng >> 40) as f32 / (1u64 << 24) as f32
}

fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100_0000_01b3)
    })
}

/// Give speakers, and those they speak to, a [`Talker`].
pub(crate) fn give_talkers(
    mut commands: Commands,
    speakers: Query<(Entity, &Speaking, Has<Talker>), With<Animator>>,
    listeners: Query<(), (With<Animator>, Without<Talker>)>,
) {
    for (e, speaking, has) in &speakers {
        if !has {
            commands.entity(e).try_insert(Talker::default());
        }
        if let Some(to) = speaking.to
            && to != e
            && listeners.contains(to)
        {
            commands.entity(to).try_insert(Talker::default());
        }
    }
}

/// Where someone's head is (world): its posed head, else 1.6 m above its feet.
fn head_of<F: bevy_ecs::query::QueryFilter, G: bevy_ecs::query::QueryFilter>(
    e: Entity,
    bodies: &Query<(&Animator, &GlobalTransform), F>,
    others: &Query<&GlobalTransform, G>,
) -> Option<DVec3> {
    if let Ok((a, gt)) = bodies.get(e)
        && let Some(h) = a.skeleton.index_of("head")
        && let Some(x) = a.model.get(h)
    {
        return Some(to_world(gt, x.t + Vec3::new(0.0, 0.08, -0.06)));
    }
    others
        .get(e)
        .ok()
        .map(|gt| gt.translation() + gt.up().as_dvec3() * 1.6)
}

/// Follow lines: build each new line's track, mark who listens, schedule glances, nods and
/// gestures, and work out the face. Runs before the pose is edited ([`talk_body`]).
#[allow(clippy::type_complexity)]
pub(crate) fn talk_system(
    time: Res<Time>,
    mut q: Query<(
        Entity,
        &mut Talker,
        &Animator,
        Option<&Speaking>,
        Option<&mut AnimationParams>,
    )>,
    bodies: Query<(&Animator, &GlobalTransform)>,
    others: Query<&GlobalTransform>,
) {
    let now = time.elapsed_secs_f64();
    // Who is spoken to by whom (and since when).
    let mut heard: Vec<(Entity, Entity, f64)> = Vec::new();
    for (e, mut talker, animator, speaking, params) in &mut q {
        let dt = animator.dt;
        let talker = &mut *talker;
        if talker.rng == 0 {
            talker.rng = splitmix(e.to_bits()) | 1;
        }
        // A new line.
        if let Some(s) = speaking {
            let key = (s.text.clone(), s.started.to_bits());
            if talker.key.as_ref() != Some(&key) {
                let (mood, mut voice) = Mood::parse(&s.mood);
                if s.kind == LineKind::Shout {
                    voice = voice.max(SHOUT);
                }
                let pace = if voice > 1.2 { 0.9 } else { 1.0 };
                // At the words' own pace, unless a voice sets the length (or the time the
                // line is shown is shorter than that).
                let natural = lipsync::track(&s.text, 0.0, pace);
                let unvoiced = (s.duration - reading_time(&s.text)).abs() < 0.01;
                let track = if s.duration > 0.0 && (!unvoiced || natural.duration > s.duration) {
                    lipsync::track(&s.text, s.duration, pace)
                } else {
                    natural
                };
                talker.track = Some(Arc::new(track));
                talker.key = Some(key);
                talker.started = s.started;
                talker.mood = mood;
                talker.voice = voice;
                talker.next_phrase = 0;
                talker.quiet_for = None;
                talker.rng = splitmix(talker.rng ^ hash(&s.text));
                let long = talker
                    .track
                    .as_ref()
                    .is_some_and(|t| t.duration > AVERT_MIN_LINE);
                talker.avert = (long && unit(&mut talker.rng) < 0.7).then(|| {
                    let side = if unit(&mut talker.rng) < 0.5 {
                        -1.0
                    } else {
                        1.0
                    };
                    (
                        0.45 + 0.6 * unit(&mut talker.rng),
                        Vec2::new(side * 0.22, -0.12 - 0.08 * unit(&mut talker.rng)),
                    )
                });
            }
            talker.to = s.to.filter(|t| *t != e);
            if let Some(to) = talker.to {
                heard.push((to, e, s.started));
            }
        } else if talker.track.is_some() && talker.quiet_for.is_none() {
            talker.quiet_for = Some(0.0);
        }
        let t = (now - talker.started) as f32;
        let track = talker.track.clone();
        let speaking_now = speaking.is_some()
            && track
                .as_ref()
                .is_some_and(|tr| t >= -0.2 && t <= tr.duration + 0.3);
        if let Some(q) = talker.quiet_for.as_mut() {
            *q += dt;
        }
        if talker.quiet_for.is_some_and(|q| q > LINGER) {
            talker.track = None;
            talker.key = None;
            talker.to = None;
            talker.mood = Mood::Neutral;
        }

        // The mouth, brows and moods.
        let mut face = TalkFace::default();
        if let (true, Some(tr)) = (speaking_now, track.as_ref()) {
            let mut m = tr.mouth(t);
            m.jaw *= talker.voice;
            if talker.voice < 0.8 {
                m.stretch *= 0.7;
            }
            face.mouth = m;
            // Brows up on the stressed words, and through the end of a question.
            let beat = tr
                .beats
                .iter()
                .map(|b| {
                    let d = t - b.at;
                    if (-0.05..0.35).contains(&d) {
                        (b.strength - 0.6).max(0.0) * (1.0 - d / 0.35)
                    } else {
                        0.0
                    }
                })
                .fold(0.0f32, f32::max);
            let question = tr
                .phrase_ends
                .iter()
                .filter(|(_, q)| *q)
                .map(|(at, _)| {
                    let d = at - t;
                    if (-0.4..0.6).contains(&d) {
                        1.0 - (d.abs() / 0.6)
                    } else {
                        0.0
                    }
                })
                .fold(0.0f32, f32::max);
            face.brows = (0.8 * beat + 0.8 * question).min(1.0);
        }
        let want_mood = |m: Mood| {
            if talker.track.is_some() && talker.mood == m && m != Mood::Neutral {
                1.0
            } else {
                0.0
            }
        };
        for (i, m) in [
            Mood::Neutral,
            Mood::Happy,
            Mood::Angry,
            Mood::Afraid,
            Mood::Sad,
            Mood::Pained,
        ]
        .into_iter()
        .enumerate()
        {
            let w = talker.face.moods[i];
            face.moods[i] = w + (want_mood(m) - w) * smoothing(dt, 0.35);
        }

        // Looking at the one spoken to, away now and then.
        if let Some(to) = talker.to {
            face.look = head_of(to, &bodies, &others);
            if let Some((until, dir)) = talker.avert
                && speaking_now
                && t < until
            {
                face.away = dir;
            }
        }
        // Listening: at the speaker.
        if let Some((who, _)) = talker.listening
            && !speaking_now
        {
            face.look = head_of(who, &bodies, &others);
        }

        // Gestures, phrase by phrase, while the hands are free.
        let free = params.as_deref().is_some_and(|p| hands_free(animator, p));
        let mut target = 0.0;
        if let (true, Some(tr)) = (speaking_now, track.as_ref()) {
            while talker.next_phrase < tr.phrases.len() && tr.phrases[talker.next_phrase].0 <= t {
                let (start, end, ref words) = tr.phrases[talker.next_phrase];
                let last = talker.next_phrase + 1 == tr.phrases.len();
                let question = last && tr.phrase_ends.last().is_some_and(|p| p.1);
                talker.next_phrase += 1;
                if end - start < 0.8 || unit(&mut talker.rng) > 0.75 {
                    continue;
                }
                let g = pick_gesture(words, question, talker.to.is_some(), &mut talker.rng);
                talker.gesture = Some((g, start, end));
            }
            if let Some((_, _, end)) = talker.gesture
                && t < end + 0.15
            {
                target = 1.0;
            }
        }
        // A new pose waits until the old one is down: the shown weight belongs to the kind in
        // the params, so a different pick first lets that fall.
        let kind = params.as_deref().map(|p| p.get(TALK_GESTURE_KIND));
        let switch = match (talker.gesture, kind) {
            (Some((g, ..)), Some(k)) => (k != g as i32 as f32).then_some(g),
            _ => None,
        };
        if !free || switch.is_some() {
            target = 0.0;
        }
        let rate = if target > talker.gesture_weight {
            GESTURE_RISE
        } else {
            GESTURE_FALL
        };
        talker.gesture_weight += (target - talker.gesture_weight).clamp(-dt / rate, dt / rate);
        if let Some(mut p) = params {
            if let Some(g) = switch
                && talker.gesture_weight < 0.02
            {
                talker.gesture_weight = 0.0;
                p.set(TALK_GESTURE_KIND, g as i32 as f32);
            }
            let w = smoothstep(talker.gesture_weight);
            if (p.get(TALK_GESTURE) - w).abs() > 1e-4 || (w == 0.0 && p.get(TALK_GESTURE) != 0.0) {
                p.set(TALK_GESTURE, w);
            }
        }
        let over = !speaking_now || talker.gesture.is_some_and(|(.., end)| t >= end + 0.15);
        if talker.gesture_weight <= 0.0 && over {
            talker.gesture = None;
        }

        // Nods: the speaker's head dips on its stressed words; a listener's at phrase ends.
        let mut nod = 0.0f32;
        if let (true, Some(tr)) = (speaking_now, track.as_ref()) {
            for b in &tr.beats {
                let d = t - b.at;
                if (0.0..0.4).contains(&d) {
                    nod = nod
                        .max((b.strength - 0.5).max(0.0) * (d / 0.4 * std::f32::consts::PI).sin());
                }
            }
            nod *= 0.6;
        }
        talker.nods.retain(|&at| now - at < 0.7);
        for &at in &talker.nods {
            let d = (now - at) as f32;
            if d >= 0.0 {
                nod = nod.max((d / 0.6 * std::f32::consts::PI).sin().max(0.0));
            }
        }
        talker.nod = nod;
        talker.face = face;
    }

    // Listeners follow their speakers' phrases.
    for (listener, speaker, started) in heard {
        let Ok((_, mut talker, ..)) = q.get_mut(listener) else {
            continue;
        };
        let fresh = talker.listening != Some((speaker, started));
        talker.listening = Some((speaker, started));
        if fresh {
            talker.rng = splitmix(talker.rng ^ started.to_bits());
        }
    }
    // Listener nods: at a speaker's phrase ends, sometimes, a moment after.
    let ends: Vec<(Entity, Vec<f64>)> = q
        .iter()
        .filter_map(|(e, t, ..)| {
            let tr = t.track.as_ref()?;
            t.speaking().then(|| {
                (
                    e,
                    tr.phrase_ends
                        .iter()
                        .map(|(at, _)| t.started + *at as f64)
                        .collect(),
                )
            })
        })
        .collect();
    for (_, mut talker, animator, ..) in &mut q {
        let Some((speaker, _)) = talker.listening else {
            continue;
        };
        let Some((_, at)) = ends.iter().find(|(e, _)| *e == speaker) else {
            continue;
        };
        let dt = animator.dt as f64;
        for &end in at {
            let when = end + 0.6;
            if now - dt < when && when <= now && !talker.speaking() {
                let mut rng = talker.rng;
                if unit(&mut rng) < 0.55 {
                    talker.nods.push(when);
                }
                talker.rng = rng;
            }
        }
    }
    // Lose the speaker once it has stopped for a while.
    let speaking: Vec<Entity> = q
        .iter()
        .filter(|(_, t, ..)| t.track.is_some())
        .map(|(e, ..)| e)
        .collect();
    for (_, mut talker, ..) in &mut q {
        if let Some((who, _)) = talker.listening
            && !speaking.contains(&who)
        {
            talker.listening = None;
        }
    }
}

fn smoothstep(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Whether the arms are free to gesture: standing or sitting idle, nothing in hand, no
/// stance, no tool.
fn hands_free(animator: &Animator, p: &AnimationParams) -> bool {
    let busy = [
        "sword_stance",
        "greatsword_stance",
        "shield_guard",
        "bow_carry",
        "rifle_carry",
        "sword_carry",
        "greatsword_carry",
        "guarding",
        "aim",
        "proned",
        "crouch",
        crate::build::humanoid::HAMMER,
        crate::build::humanoid::HOE,
        crate::build::humanoid::LEAN,
        crate::build::humanoid::SLEEP,
        crate::build::humanoid::CLIMB,
    ]
    .iter()
    .any(|n| p.get(n) > 0.5);
    let still = p.get("speed") < 0.6;
    let state = animator
        .graph()
        .is_some_and(|g| g.in_state("move") || g.in_state(crate::build::humanoid::SEATED));
    !busy && still && state
}

fn pick_gesture(words: &str, question: bool, at_someone: bool, rng: &mut u64) -> Gesture {
    let first = words.split_whitespace().next().unwrap_or("");
    let has = |w: &str| words.split_whitespace().any(|x| x == w);
    let r = unit(rng);
    if matches!(
        first,
        "i" | "i'm" | "i've" | "i'll" | "me" | "my" | "we" | "we're" | "our"
    ) {
        return if r < 0.75 {
            Gesture::Own
        } else {
            Gesture::Open
        };
    }
    if question {
        return if r < 0.6 {
            Gesture::Shrug
        } else {
            Gesture::Open
        };
    }
    if at_someone && (first == "you" || first == "your" || has("you")) && r < 0.45 {
        return Gesture::Point;
    }
    if (has("there") || has("that")) && r < 0.4 {
        return Gesture::Point;
    }
    match (r * 4.0) as u32 {
        0 => Gesture::Open,
        1 => Gesture::Offer,
        2 => Gesture::Together,
        _ => Gesture::Offer,
    }
}

/// Turn heads to whom they talk with and nod: before the look-at and the face.
pub(crate) fn talk_body(mut q: Query<(&mut Animator, &Talker, &GlobalTransform)>) {
    for (mut animator, talker, gt) in &mut q {
        if !animator.posed() {
            continue;
        }
        let s = animator.skeleton.clone();
        let chain: Vec<(usize, f32)> = [("chest", 0.15), ("neck", 0.35), ("head", 0.5)]
            .iter()
            .filter_map(|(b, w)| s.index_of(b).map(|i| (i, *w)))
            .collect();
        let Some(&(head, _)) = chain.last() else {
            continue;
        };
        animator.refresh_model();
        if let Some(look) = talker.face.look {
            let target = to_model(gt, look);
            let weight = if talker.speaking() { 0.65 } else { 0.8 };
            look_at(
                &mut animator.edit(),
                &chain,
                Vec3::NEG_Z,
                target,
                55f32.to_radians(),
                weight,
            );
        }
        if talker.nod > 0.0
            && let Some(neck) = s.index_of("neck")
        {
            // Down about the body's own right axis (model +X).
            let mut edit = animator.edit();
            let right = Vec3::X;
            edit.rotate_model(neck, Quat::from_axis_angle(right, -0.05 * talker.nod));
            edit.rotate_model(head, Quat::from_axis_angle(right, -0.09 * talker.nod));
        }
    }
}

/// A camera that frames a conversation: over the listener's shoulder onto whichever of the two
/// is speaking, keeping to one side of the line between them (the 180-degree rule), and cutting
/// when the other one starts a line. With nobody to look over, a close shot from in front.
/// Put it on a camera (or ask with `anim.talk_camera`); it places the camera after the game's
/// own camera has moved it, every frame it is on.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConversationCamera {
    #[serde(skip)]
    pub speaker: Option<Entity>,
    #[serde(skip)]
    pub listener: Option<Entity>,
    /// Vertical field of view, degrees (a close shot: 25 to 32).
    pub fov_deg: f32,
    /// How far behind the listener's head the camera sits, m.
    pub back: f32,
    /// How far to the side of the listener's head, m.
    pub side: f32,
    /// Which side of the line it keeps to (+1 or −1), chosen when it starts.
    #[serde(skip)]
    pub hand: f32,
    /// Who the shot is on now.
    #[serde(skip)]
    pub on: Option<Entity>,
}

impl Default for ConversationCamera {
    fn default() -> Self {
        Self {
            speaker: None,
            listener: None,
            fov_deg: 28.0,
            back: 0.75,
            side: 0.38,
            hand: 0.0,
            on: None,
        }
    }
}

impl ConversationCamera {
    pub fn between(speaker: Entity, listener: Option<Entity>) -> Self {
        Self {
            speaker: Some(speaker),
            listener,
            ..Default::default()
        }
    }
}

/// The over-the-shoulder shot of `on` (the one speaking) past `off`: where the camera goes and
/// where it looks. `hand` picks the side of the line between them.
pub fn shoulder_shot(
    on: DVec3,
    off: DVec3,
    up: DVec3,
    hand: f64,
    back: f64,
    side: f64,
) -> (DVec3, DVec3) {
    let line = on - off;
    let flat = (line - up * line.dot(up)).normalize_or(DVec3::NEG_Z);
    let across = flat.cross(up).normalize_or(DVec3::X) * hand;
    let eye = off - flat * back + across * side + up * 0.06;
    // The speaker's eyes on the upper third: aim a little below them.
    let look = on - up * 0.1;
    (eye, look)
}

/// Place conversation cameras.
#[allow(clippy::type_complexity)]
pub(crate) fn conversation_camera_system(
    mut cams: Query<(
        &mut ConversationCamera,
        &mut Transform,
        Option<&mut engine_render::Camera>,
    )>,
    bodies: Query<(&Animator, &GlobalTransform), Without<ConversationCamera>>,
    others: Query<&GlobalTransform, Without<ConversationCamera>>,
    speaking: Query<(), With<Speaking>>,
) {
    for (mut cc, mut t, camera) in &mut cams {
        let Some(a) = cc.speaker else {
            continue;
        };
        let b = cc.listener;
        // Whoever of the two speaks now; else stay on the last.
        let now_on = if speaking.contains(a) {
            Some(a)
        } else if let Some(b) = b.filter(|b| speaking.contains(*b)) {
            Some(b)
        } else {
            cc.on.or(Some(a))
        };
        cc.on = now_on;
        let on = now_on.unwrap_or(a);
        let off = if on == a { b } else { Some(a) };
        let others_q = &others;
        let Some(on_head) = head_of(on, &bodies, others_q) else {
            continue;
        };
        let up = others
            .get(on)
            .map(|g| g.up().as_dvec3())
            .unwrap_or(DVec3::Y);
        let (eye, look) = match off.and_then(|o| head_of(o, &bodies, others_q)) {
            Some(off_head) => {
                if cc.hand == 0.0 {
                    cc.hand = 1.0;
                }
                // Keep the side fixed relative to the pair, not to who is on.
                let hand = if on == a { cc.hand } else { -cc.hand } as f64;
                shoulder_shot(on_head, off_head, up, hand, cc.back as f64, cc.side as f64)
            }
            None => {
                let fwd = others
                    .get(on)
                    .map(|g| (g.rotation() * Vec3::NEG_Z).as_dvec3())
                    .unwrap_or(DVec3::NEG_Z);
                let right = fwd.cross(up).normalize_or(DVec3::X);
                (on_head + fwd * 1.3 + right * 0.35, on_head - up * 0.1)
            }
        };
        let dir = (look - eye).normalize_or(DVec3::NEG_Z);
        t.translation = eye;
        t.look_to(dir.as_vec3(), up.as_vec3());
        if let Some(mut cam) = camera
            && let engine_render::Projection::Perspective { fov_y_deg, .. } = &mut cam.projection
            && (*fov_y_deg - cc.fov_deg).abs() > 1e-3
        {
            *fov_y_deg = cc.fov_deg;
        }
    }
}

/// `anim.talk_camera`: frame a conversation on a camera, or stop.
pub(crate) fn register_api(app: &mut App) {
    app.register_api(
        "anim.talk_camera",
        "Frame a conversation: over the listener's shoulder onto whoever of speaker and `to` \
         is saying a line (engine_world Speaking), cutting between them; {\"off\": true} lets \
         the camera go. `camera` defaults to the active camera with the highest order.",
        r#"{"speaker": {"name": "Kit Fenn"}, "to": {"name": "Player"}}"#,
        |world, args| {
            use engine_core::registry::resolve_entity;
            let camera = match args.get("camera") {
                Some(c) => resolve_entity(world, c)?,
                None => {
                    let mut q = world.query::<(Entity, &engine_render::Camera)>();
                    q.iter(world)
                        .filter(|(_, c)| c.active)
                        .max_by_key(|(_, c)| c.order)
                        .map(|(e, _)| e)
                        .ok_or("no active camera")?
                }
            };
            if args.get("off").and_then(|v| v.as_bool()) == Some(true) {
                world.entity_mut(camera).remove::<ConversationCamera>();
                return Ok(serde_json::json!({ "camera": camera.to_bits(), "on": false }));
            }
            let speaker = resolve_entity(world, args.get("speaker").ok_or("speaker is required")?)?;
            let to = match args.get("to") {
                Some(v) => Some(resolve_entity(world, v)?),
                None => None,
            };
            world
                .entity_mut(camera)
                .insert(ConversationCamera::between(speaker, to));
            Ok(serde_json::json!({ "camera": camera.to_bits(), "on": true }))
        },
    );
}
