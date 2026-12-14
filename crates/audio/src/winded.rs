//! Out of breath: the player's breathing after a sprint, a climb or a swim.
//!
//! The player is the moving body nearest the ears (within [`PLAYER_M`]). How hard they have
//! worked builds up while they sprint, climb, wall-run, dash or swim, and eases off while they
//! stand, walk or crouch ([`Exertion`]). Past [`WINDED_FROM`] they breathe so it is heard: a
//! breath in and out each cycle, quicker and louder the harder they have worked (about one
//! every two and a half seconds at first, more than one a second when spent), on and on until they have got
//! their breath back, then a long breath out. In their own register (from their look).
//!
//! As in Red Dead Redemption 2 and The Last of Us, where the body's effort is heard after the
//! run, not only during it. From recordings where there are takes (`assets/audio/winded.json`:
//! `winded_*` single breaths and `pant_*` quick pants, cut from people getting their breath back
//! after running and climbing stairs), synthesized otherwise.

use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::{LocomotionMode, LocomotionState};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::Foley;
use crate::recordings::Recordings;
use crate::speech::{Looks, look_of};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// The player is the moving body within this of the ears, m.
pub const PLAYER_M: f64 = 8.0;
/// Breathing is heard from this exertion up ...
pub const WINDED_FROM: f32 = 0.3;
/// ... and stops once it has eased below this.
pub const WINDED_UNTIL: f32 = 0.22;
/// Breaths quicker than this, s, are pants (`pant_m`, `pant_f`).
const PANT_BELOW: f32 = 1.6;
/// The breaths' gain, dB, like the body's other sounds (`needs.rs`).
const BODY_DB: f32 = 4.0;
/// The synthesized breaths' gain (the Foley default is 1).
const BREATH_SYNTH: f32 = 6.0;

/// Recorded takes: `winded_m`, `winded_f` (one breath in and out, hard) and `pant_m`, `pant_f`
/// (one quick pant).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/winded.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/winded.json: {e}");
                Vec::new()
            })
    })
}

/// How hard a body has worked lately, 0 (rested) to 1 (spent).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Exertion(pub f32);

impl Exertion {
    /// `dt` seconds more of `mode`.
    pub fn step(&mut self, mode: LocomotionMode, dt: f32) {
        use LocomotionMode::*;
        // Seconds of it from rested to spent; or, resting, to get the breath back.
        let change = match mode {
            Sprint => 1.0 / 14.0,
            Climb | Mantle | WallRun => 1.0 / 12.0,
            Dash => 1.0 / 2.0,
            Swim => 1.0 / 22.0,
            Run => 1.0 / 60.0,
            Slide | Air => 0.0,
            Walk => -1.0 / 40.0,
            Idle | Crouch => -1.0 / 22.0,
        };
        self.0 = (self.0 + change * dt).clamp(0.0, 1.0);
    }

    /// Seconds from one breath to the next.
    pub fn period(self) -> f32 {
        let e = ((self.0 - WINDED_UNTIL) / (1.0 - WINDED_UNTIL)).clamp(0.0, 1.0);
        2.4 - 1.6 * e
    }

    /// How loud the breathing is, 0..1.
    pub fn level(self) -> f32 {
        (0.45 + 0.55 * ((self.0 - WINDED_UNTIL) / (1.0 - WINDED_UNTIL))).clamp(0.0, 1.0)
    }
}

/// One breath in and out, hard: in through the mouth, out with a push.
pub(crate) fn breath_sound(
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
    male: bool,
    level: f32,
    period: f32,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5749_4e44));
    f.synth = BREATH_SYNTH;
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4252_4541),
    };
    let rms = 0.012 + 0.018 * level;
    let max_s = (period * 1.1).max(0.8);
    // Quick breaths are pants; slower ones a whole breath in and out.
    let quick = period < PANT_BELOW;
    let kinds: [&str; 4] = match (male, quick) {
        (true, true) => ["pant_m", "winded_m", "pant_f", "winded_f"],
        (true, false) => ["winded_m", "pant_m", "winded_f", "pant_f"],
        (false, true) => ["pant_f", "winded_f", "pant_m", "winded_m"],
        (false, false) => ["winded_f", "pant_f", "winded_m", "pant_m"],
    };
    if !kinds.iter().any(|k| rec.take(&mut f, k, 0.0, rms, max_s)) {
        // In: a short rush through the open mouth; out: longer, lower, pushed.
        let inn = (0.3 * period).clamp(0.25, 0.6);
        let out = (0.4 * period).clamp(0.3, 0.8);
        let shift = if male { 1.0 } else { 1.25 };
        let a = 0.03 + 0.03 * level;
        f.burst(
            0.0,
            inn,
            Biquad::bandpass(fs, rng.range(1_200.0, 1_500.0) * shift, 0.8),
            a,
            0.55,
        );
        let s = f.burst(
            inn + 0.05,
            out,
            Biquad::bandpass(fs, rng.range(750.0, 950.0) * shift, 0.8),
            a * 1.4,
            0.15,
        );
        s.glide = Some((950.0 * shift, 700.0 * shift, 0.8));
    }
    f.last(max_s + 0.1);
    f
}

/// The long breath out once the breath is back.
pub(crate) fn recover_sound(
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
    male: bool,
) -> Foley {
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5245_434f));
    f.synth = BREATH_SYNTH;
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5048_4557),
    };
    let (own, other) = if male {
        ("relief_m", "relief_f")
    } else {
        ("relief_f", "relief_m")
    };
    if !(rec.take(&mut f, own, 0.0, 0.025, 2.0)
        || rec.take(&mut f, "relief", 0.0, 0.025, 2.0)
        || rec.take(&mut f, other, 0.0, 0.025, 2.0))
    {
        let shift = if male { 1.0 } else { 1.25 };
        let s = f.burst(
            0.0,
            1.1,
            Biquad::bandpass(fs, 800.0 * shift, 0.8),
            0.06,
            0.2,
        );
        s.glide = Some((850.0 * shift, 600.0 * shift, 0.8));
    }
    f.last(2.2);
    f
}

/// Whose breath, how hard they have worked, when the next breath is due.
#[derive(Resource, Debug, Default)]
pub struct Winded {
    who: Option<Entity>,
    exertion: Exertion,
    breathing: bool,
    next: f64,
    /// The hardest it got this time, so a light jog ends without a sigh.
    peak: f32,
    /// The long breath out, due once the last hard breath has run its course.
    sigh_at: Option<f64>,
    played: u64,
}

/// Keep the player breathing as hard as they have worked.
#[allow(clippy::too_many_arguments)]
pub(crate) fn winded_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    bodies: Query<(Entity, &LocomotionState, &GlobalTransform)>,
    looks: Looks,
    mut state: ResMut<Winded>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let dt = time.delta_secs().min(0.25);
    if !audio.is_running() || !settings.winded {
        state.breathing = false;
        return;
    }
    let ears = audio.listener_position();
    let Some((who, loco, at)) = bodies
        .iter()
        .map(|(e, l, t)| (e, *l, t.translation()))
        .filter(|(.., p)| p.distance(ears) < PLAYER_M)
        .min_by(|a, b| a.2.distance(ears).total_cmp(&b.2.distance(ears)))
    else {
        return;
    };
    let st = &mut *state;
    if st.who != Some(who) {
        *st = Winded {
            who: Some(who),
            played: st.played,
            ..Default::default()
        };
    }
    st.exertion.step(loco.mode, dt);
    let e = st.exertion.0;
    st.peak = st.peak.max(e);
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let male = look_of(&looks, who).map_or(who.to_bits().is_multiple_of(2), |(sex, _)| sex >= 0.5);
    let mouth = at + DVec3::Y * 1.6;
    let mut play = |audio: &mut Audio, f: Foley, name: &str| {
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(mouth)
                .range(1.5, 15.0)
                .follow(who)
                .gain_db(BODY_DB)
                .reverb(0.15),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(mouth),
                name: name.into(),
                loudness: 0.1,
            });
        }
    };
    if st.sigh_at.is_some_and(|due| now >= due) {
        st.sigh_at = None;
        st.played += 1;
        let f = recover_sound(fs, 0x5245_0000 ^ st.played, &mut recordings, wait, male);
        play(&mut audio, f, "winded.recover");
    }
    if !st.breathing {
        if e >= WINDED_FROM {
            st.breathing = true;
            st.next = now;
        }
        return;
    }
    if e < WINDED_UNTIL {
        st.breathing = false;
        if st.peak > 0.55 {
            // After the breath already under way, not over it.
            st.sigh_at = Some(st.next.max(now));
        }
        st.peak = e;
        return;
    }
    if now >= st.next {
        let period = st.exertion.period();
        st.played += 1;
        let seed = 0x5749_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let f = breath_sound(
            fs,
            seed,
            &mut recordings,
            wait,
            male,
            st.exertion.level(),
            period,
        );
        play(&mut audio, f, "winded.breath");
        let jitter = Noise::new(seed).range(0.92, 1.08) as f64;
        st.next = now + period as f64 * jitter;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    #[test]
    fn a_sprint_winds_you_and_standing_gets_it_back() {
        let mut e = Exertion::default();
        for _ in 0..(10 * 30) {
            e.step(LocomotionMode::Sprint, 1.0 / 30.0);
        }
        assert!(e.0 > 0.65, "{}", e.0);
        let hard = e.period();
        let mut rested = 0.0;
        while e.0 >= WINDED_UNTIL {
            e.step(LocomotionMode::Idle, 1.0 / 30.0);
            rested += 1.0 / 30.0;
        }
        assert!((8.0..20.0).contains(&rested), "{rested} s");
        assert!(hard < e.period(), "breaths slow as it comes back");
        // A long walk never winds you.
        let mut w = Exertion::default();
        for _ in 0..(120 * 30) {
            w.step(LocomotionMode::Walk, 1.0 / 30.0);
        }
        assert!(w.0 < WINDED_FROM);
    }

    #[test]
    fn a_synthesized_breath_is_heard_and_a_woman_breathes_higher() {
        let mut rec = Recordings::default();
        let render = |mut f: Foley| {
            let mut buf = vec![0.0f32; (3.0 * FS) as usize];
            let n = f.fill(&mut buf);
            buf.truncate(n);
            buf
        };
        let m = render(breath_sound(FS, 3, &mut rec, false, true, 1.0, 1.2));
        let w = render(breath_sound(FS, 3, &mut rec, false, false, 1.0, 1.2));
        let peak = |x: &[f32]| x.iter().fold(0.0f32, |a, v| a.max(v.abs()));
        assert!(peak(&m) > 0.02 && peak(&m) < 1.0);
        let rate = |x: &[f32]| x.windows(2).filter(|p| p[0] < 0.0 && p[1] >= 0.0).count();
        assert!(rate(&w) > rate(&m));
    }
}
