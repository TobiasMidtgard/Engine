//! Voices in a fight: people grunt as they swing and cry out when they are hurt.
//!
//! * **Effort.** A person's strike going in (its [`AttackWindow`] from wind-up into its
//!   active phase): a heavy one always with a yell of effort, a light one now and then with
//!   a short grunt.
//! * **Hurt.** A blow, an arrow or a fall that hurts a person ([`DamageEvent`]): a grunt for
//!   a light one, a cry for a hard one, in their own voice (a man's or a woman's, from their
//!   look).
//! * **Guarded.** A blow taken on a shield or a blade ([`BodyHit::blocked_by`]): a short
//!   grunt as it is held.
//! * **Dying.** A person killed by a blow ([`Died`]): a last cry and a breath going out (the
//!   body falling is the aftermath's, `aftermath.rs`).
//!
//! Only people: animals have their own yelps and snarls (`wolves.rs`, `combat.rs` bites). Each
//! body cries out at most once in [`HURT_GAP_S`] and grunts at most once in [`EFFORT_GAP_S`],
//! so a flurry is not a chorus. From recordings of fighters' grunts and cries
//! (`assets/audio/fight.json`), synthesized otherwise.

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::BodyRequest;
use engine_world::{Appearance, AttackPhase, AttackWindow, BodyHit, DamageEvent, DamageKind, Died};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::recordings::Recordings;
use crate::singing::Throat;
use crate::speech::{Looks, look_of};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Recorded takes: `pain_m`, `pain_f`, `effort_f`, `effort_heavy`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/fight.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/fight.json: {e}");
                Vec::new()
            })
    })
}

/// A body cries out at most once in this (s).
pub const HURT_GAP_S: f64 = 0.55;
/// And grunts with effort at most once in this (s).
pub const EFFORT_GAP_S: f64 = 0.9;
/// Heard within this far, m.
pub const REACH_M: f32 = 28.0;
/// Of light strikes, this share is grunted.
const LIGHT_GRUNTED: u64 = 40;
/// Damage that makes a full cry (0..1 severity at this).
const HARD_DAMAGE: f32 = 30.0;
/// Voices started in one frame at most.
const MOST_AT_ONCE: usize = 4;

/// What a fighter's voice does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cry {
    /// A strike going in; heavy or light.
    Effort { heavy: bool },
    /// Hurt, 0..1 how badly.
    Hurt { hard: f32 },
    /// A blow held on a guard.
    Guarded,
    /// Killed.
    Dying,
}

impl Cry {
    pub fn cue(self) -> &'static str {
        match self {
            Cry::Effort { heavy: true } => "fight.effort_heavy",
            Cry::Effort { heavy: false } => "fight.effort",
            Cry::Hurt { hard } if hard >= 0.5 => "fight.cry",
            Cry::Hurt { .. } => "fight.hurt",
            Cry::Guarded => "fight.guarded",
            Cry::Dying => "fight.dying",
        }
    }

    fn gain_db(self) -> f32 {
        match self {
            Cry::Effort { heavy: true } => 3.0,
            Cry::Effort { heavy: false } => 4.0,
            Cry::Hurt { .. } => 2.0,
            Cry::Guarded => 3.0,
            Cry::Dying => 2.0,
        }
    }
}

/// One fighter's voice; `look` the body's (sex, age).
pub(crate) fn cry_sound(
    fs: f32,
    what: Cry,
    seed: u64,
    look: Option<(f32, f32)>,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let (throat, high) = Throat::of_look(seed, look);
    let base = if high {
        rng.range(210.0, 260.0)
    } else {
        rng.range(105.0, 135.0)
    };
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4649_4748),
    };
    let tr = crate::traversal::takes();
    let fight = takes();
    // A breath pushed out through the mouth under every sound of effort.
    let breath = |m: &mut MomentSound, at: f32, len: f32, amp: f32| {
        let b = m
            .foley
            .burst(at, len, Biquad::bandpass(fs, 1_400.0, 0.6), amp, 0.1);
        b.grains = 0.2;
        m.foley.last(at + len + 0.05);
    };
    m.len = match what {
        Cry::Effort { heavy } => {
            let (species, rms, most) = match (heavy, high) {
                (true, false) => ("effort_heavy", 0.05, 0.9),
                (true, true) => ("effort_f", 0.045, 0.8),
                (false, false) => ("effort", 0.03, 0.45),
                (false, true) => ("effort_f", 0.028, 0.4),
            };
            let got = if species == "effort" {
                rec.take_in(tr, &mut m.foley, species, 0.0, rms, most)
            } else {
                rec.take_in(fight, &mut m.foley, species, 0.0, rms, most)
                    || (!high && rec.take_in(tr, &mut m.foley, "effort", 0.0, rms, most))
            };
            if !got {
                let len = if heavy { 0.42 } else { 0.2 };
                breath(&mut m, 0.0, len, 0.015);
                m.voice(
                    throat,
                    base * if heavy { 1.45 } else { 1.25 },
                    Some(base * 1.05),
                    "ah",
                    if heavy { 0.7 } else { 0.45 },
                    0.0,
                    0.02,
                    len,
                    0.08,
                    0.55,
                );
            }
            if heavy { 1.0 } else { 0.55 }
        }
        Cry::Guarded => {
            let species = if high { "effort_f" } else { "effort" };
            let files = if high { fight } else { tr };
            if !rec.take_in(files, &mut m.foley, species, 0.0, 0.02, 0.28) {
                breath(&mut m, 0.0, 0.16, 0.012);
                m.voice(
                    throat,
                    base * 1.1,
                    Some(base),
                    "hm",
                    0.35,
                    0.0,
                    0.03,
                    0.16,
                    0.06,
                    0.45,
                );
            }
            0.4
        }
        Cry::Hurt { hard } => {
            let hard = hard.clamp(0.0, 1.0);
            let species = if high { "pain_f" } else { "pain_m" };
            let rms = 0.025 + 0.025 * hard;
            let most = 0.35 + 0.6 * hard;
            if !rec.take_in(fight, &mut m.foley, species, 0.0, rms, most) {
                // A grunt forced out, or a cry falling away.
                breath(&mut m, 0.0, 0.12, 0.02);
                m.voice(
                    throat,
                    base * (1.2 + 0.5 * hard),
                    Some(base * (0.95 + 0.1 * hard)),
                    if hard > 0.5 { "ah" } else { "uh" },
                    0.45 + 0.35 * hard,
                    0.01,
                    0.015,
                    most,
                    0.1 + 0.15 * hard,
                    0.55,
                );
            }
            most + 0.35
        }
        Cry::Dying => {
            let species = if high { "pain_f" } else { "pain_m" };
            if !rec.take_in(fight, &mut m.foley, species, 0.0, 0.05, 0.9) {
                m.voice(
                    throat,
                    base * 1.6,
                    Some(base * 0.9),
                    "ah",
                    0.8,
                    0.0,
                    0.02,
                    0.7,
                    0.3,
                    0.6,
                );
            }
            // The last breath going out.
            let groan = if high { "winded_f" } else { "groan_m" };
            if !rec.take(&mut m.foley, groan, 1.0, 0.022, 1.2) {
                m.voice(
                    throat,
                    base * 0.85,
                    Some(base * 0.65),
                    "uh",
                    0.2,
                    1.0,
                    0.1,
                    1.9,
                    0.4,
                    0.4,
                );
            }
            2.4
        }
    };
    m
}

/// Who grunted and cried out when, and the strikes going.
#[derive(Resource, Default)]
pub struct FightVoices {
    phases: HashMap<Entity, AttackPhase>,
    hurt: HashMap<Entity, f64>,
    effort: HashMap<Entity, f64>,
    swings: u64,
    played: u64,
}

/// Fighters' voices heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn fight_voices(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut damage: MessageReader<DamageEvent>,
    mut hits: MessageReader<BodyHit>,
    mut died: MessageReader<Died>,
    windows: Query<(Entity, &AttackWindow)>,
    people: Query<(&GlobalTransform, Option<&Appearance>, Option<&BodyRequest>)>,
    looks: Looks,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<FightVoices>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    let person = |e: Entity| -> Option<DVec3> {
        let (t, look, body) = people.get(e).ok()?;
        let human = look.is_some() || body.is_some_and(|b| b.kind == "human");
        human.then(|| t.translation())
    };
    let mut cries: Vec<(Entity, Cry)> = Vec::new();
    // Killed: a last cry, nothing else from them this frame.
    let dead: Vec<Entity> = died
        .read()
        .filter(|d| {
            matches!(
                d.cause,
                DamageKind::Slash
                    | DamageKind::Pierce
                    | DamageKind::Blunt
                    | DamageKind::Ballistic
                    | DamageKind::Explosive
            )
        })
        .map(|d| d.entity)
        .collect();
    for &e in &dead {
        cries.push((e, Cry::Dying));
        st.hurt.insert(e, now);
    }
    // Hurt: the hardest blow this frame on each body.
    let mut worst: HashMap<Entity, f32> = HashMap::new();
    for d in damage.read() {
        if d.amount <= 0.0
            || !matches!(
                d.kind,
                DamageKind::Slash
                    | DamageKind::Pierce
                    | DamageKind::Blunt
                    | DamageKind::Ballistic
                    | DamageKind::Explosive
                    | DamageKind::Fall
            )
        {
            continue;
        }
        let hard = (d.amount / HARD_DAMAGE).clamp(0.0, 1.0);
        let w = worst.entry(d.target).or_insert(0.0);
        *w = w.max(hard);
    }
    for (e, hard) in worst {
        if dead.contains(&e) || st.hurt.get(&e).is_some_and(|t| now - t < HURT_GAP_S) {
            continue;
        }
        st.hurt.insert(e, now);
        cries.push((e, Cry::Hurt { hard }));
    }
    // Held on a guard.
    for h in hits.read() {
        if h.blocked_by.is_none()
            || st.hurt.get(&h.target).is_some_and(|t| now - t < HURT_GAP_S)
            || st.effort.get(&h.target).is_some_and(|t| now - t < 0.3)
        {
            continue;
        }
        st.effort.insert(h.target, now);
        cries.push((h.target, Cry::Guarded));
    }
    // Strikes going in.
    let mut seen: std::collections::HashSet<Entity> = Default::default();
    for (e, w) in &windows {
        seen.insert(e);
        let Some(phase) = w.phase else {
            st.phases.remove(&e);
            continue;
        };
        let was = st.phases.insert(e, phase);
        if phase != AttackPhase::Active || was == Some(AttackPhase::Active) || was.is_none() {
            continue;
        }
        st.swings += 1;
        let heavy = w.name.contains("heavy");
        let picked = heavy
            || (st.swings.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ e.to_bits()) % 100 < LIGHT_GRUNTED;
        if !picked
            || st.effort.get(&e).is_some_and(|t| now - t < EFFORT_GAP_S)
            || st.hurt.get(&e).is_some_and(|t| now - t < 0.3)
        {
            continue;
        }
        st.effort.insert(e, now);
        cries.push((e, Cry::Effort { heavy }));
    }
    st.phases.retain(|e, _| seen.contains(e));
    st.hurt.retain(|_, t| now - *t < 2.0);
    st.effort.retain(|_, t| now - *t < 2.0);
    if !audio.is_running() || !settings.fight_voices {
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let ears = audio.listener_position();
    let mut started = 0;
    for (e, what) in cries {
        if started >= MOST_AT_ONCE {
            break;
        }
        let Some(p) = person(e) else {
            continue;
        };
        if p.distance(ears) > f64::from(REACH_M) {
            continue;
        }
        started += 1;
        st.played += 1;
        let seed = 0x4656_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ e.to_bits();
        let look = look_of(&looks, e);
        let m = cry_sound(fs, what, seed, look, &mut recordings, wait);
        let at = p + DVec3::Y * 1.6;
        let id = audio.play_boxed(
            Box::new(m),
            PlayOptions::at(at)
                .range(1.5, REACH_M)
                .gain_db(what.gain_db())
                .reverb(0.25)
                .follow(e),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: what.cue().into(),
                loudness: 0.3,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    #[test]
    fn every_cry_is_heard_ends_and_none_clip() {
        let mut rec = Recordings::default();
        let all = [
            Cry::Effort { heavy: false },
            Cry::Effort { heavy: true },
            Cry::Hurt { hard: 0.1 },
            Cry::Hurt { hard: 1.0 },
            Cry::Guarded,
            Cry::Dying,
        ];
        for what in all {
            for (seed, look) in [(3, None), (8, Some((0.0, 30.0))), (21, Some((1.0, 70.0)))] {
                let mut m = cry_sound(FS, what, seed, look, &mut rec, false);
                let mut buf = vec![0.0f32; (5.0 * FS) as usize];
                let n = m.fill(&mut buf);
                assert!(n < buf.len(), "{what:?} never ends");
                let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
                assert!(peak > 0.003 && peak < 0.99, "{what:?} {peak}");
            }
        }
    }
}
