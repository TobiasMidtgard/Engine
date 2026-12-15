//! Sleepers heard through the walls at night: everyone abed (animation param `sleep`, NPC
//! AI's bed spots) breathes as the asleep do, and many snore, each in their own way; now and
//! then one sighs or turns over with the bed creaking under them. Walking down a street after
//! dark you hear the houses asleep, muffled by their walls (the room acoustics do that).
//!
//! * A sleeper's style is fixed by who they are: a deep rattling snore, a light one, a wheezy
//!   whistle on the breath in, or just slow heavy breathing.
//! * The nearest [`MOST_SLEEPERS`] within [`SLEEP_M`] are heard.
//! * Recorded snores (`snore_deep`, `snore_light`; 7 sleepers), else the synthesis: the
//!   soft palate fluttering at 25 to 45 Hz through the throat's and nose's resonances on the
//!   breath in, the breath out through the mouth.
//!
//! * **Put to sleep** where they stood ([`MindKind::Sleep`]: sleeping smoke, a drugged cup, a
//!   spell): from [`DROP_OFF_S`] after it takes they sleep the same way on the ground (a
//!   coat's rustle where a bed would creak) until it runs out, when they wake with a snort
//!   and a sniff, or until a blow ([`DamageEvent`]) jerks them awake with a snort and a gasp.
//!
//! As the inns and cottages of Kingdom Come: Deliverance at night.

use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::AnimationParams;
use engine_world::{DamageEvent, MindEffect, MindKind};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::farming::Laid;
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, VoiceId};

/// Sleepers heard within this, m.
pub const SLEEP_M: f64 = 14.0;
/// One put to sleep starts sleeping this long after it takes (s): the slump is the potion's or
/// the spell's own sound.
pub const DROP_OFF_S: f64 = 2.5;
/// At most this many sleepers heard at once (the nearest).
pub const MOST_SLEEPERS: usize = 3;
/// Laid out this long in one voice (another follows while they sleep on), s.
const LAID_S: f32 = 40.0;

/// Recorded takes: `snore_deep`, `snore_light`, `bed_turn` (the bedding), `bed_creak`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/sleepers.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/sleepers.json: {e}");
                Vec::new()
            })
    })
}

/// How one sleeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sleep {
    /// A deep rattling snore.
    Deep,
    /// A light snore.
    Light,
    /// A whistle in the nose on the breath in.
    Wheezy,
    /// Slow heavy breathing, no snore.
    Breathing,
}

impl Sleep {
    /// The style of the sleeper with `seed` (their entity): most snore.
    pub fn of(seed: u64) -> Self {
        let mut r = Noise::new(seed ^ 0x534c_4550);
        match (r.range(0.0, 1.0) * 10.0) as u32 {
            0..=2 => Self::Deep,
            3..=5 => Self::Light,
            6 => Self::Wheezy,
            _ => Self::Breathing,
        }
    }
}

/// The voice of one sleeper, from who they are: pitch of the flutter, the throat, the pace.
#[derive(Debug, Clone, Copy)]
struct Throat {
    /// Soft palate flutter, Hz.
    flutter: f32,
    /// Throat resonance, Hz.
    throat: f32,
    /// A breath every this long, s.
    breath: f32,
    /// Loudness.
    loud: f32,
}

impl Throat {
    fn of(sleep: Sleep, seed: u64) -> Self {
        let mut r = Noise::new(seed ^ 0x5448_524f);
        let (flutter, loud) = match sleep {
            Sleep::Deep => (r.range(24.0, 32.0), 1.0),
            Sleep::Light => (r.range(32.0, 45.0), 0.55),
            Sleep::Wheezy => (r.range(30.0, 40.0), 0.5),
            Sleep::Breathing => (0.0, 0.4),
        };
        Self {
            flutter,
            throat: r.range(150.0, 240.0),
            breath: r.range(3.8, 5.2),
            loud,
        }
    }
}

/// One snore on the breath in: the palate flutters, swelling and fading, under the air.
fn snore_in(f: &mut Foley, at: f32, len: f32, t: &Throat, rng: &mut Noise) {
    let fs = f.fs;
    // The flutter in a few runs, swelling to the middle of the breath and fading.
    let runs = 6;
    let step = len / runs as f32;
    for k in 0..runs {
        let x = (k as f32 + 0.5) / runs as f32;
        let swell = (std::f32::consts::PI * x).sin().powf(1.5);
        let rate = t.flutter * rng.range(0.94, 1.06);
        f.squeal(
            at + k as f32 * step,
            (step * rate) as u32,
            rate,
            0.22 * t.loud * swell,
            modes(
                fs,
                t.throat * rng.range(0.97, 1.03),
                &[
                    (1.0, 0.035, 1.0),
                    (2.9, 0.02, 0.55),
                    (5.6, 0.012, 0.3),
                    (9.0, 0.008, 0.15),
                ],
            ),
        );
    }
    // The air drawn in under it.
    let s = f.burst(
        at,
        len,
        Biquad::bandpass(fs, 1_100.0, 0.7),
        0.03 * t.loud,
        0.45,
    );
    s.wobble = 0.3;
}

/// A breath in through the nose, whistling for a wheezy sleeper.
fn breath_in(f: &mut Foley, at: f32, len: f32, t: &Throat, whistle: bool) {
    let fs = f.fs;
    let s = f.burst(at, len, Biquad::bandpass(fs, 1_400.0, 0.8), 0.05, 0.5);
    s.wobble = 0.2;
    if whistle {
        let s = f.burst(
            at + len * 0.2,
            len * 0.7,
            Biquad::bandpass(fs, 2_400.0, 9.0),
            0.06 * t.loud,
            0.5,
        );
        s.glide = Some((2_200.0, 2_700.0, 9.0));
    }
}

/// The breath let out through the mouth, the lips puffing a little at its start.
fn breath_out(f: &mut Foley, at: f32, len: f32, t: &Throat, puff: bool) {
    let fs = f.fs;
    if puff {
        f.burst(
            at,
            0.08,
            Biquad::lowpass(fs, 380.0, 0.8),
            0.18 * t.loud,
            0.2,
        );
    }
    let s = f.burst(at, len, Biquad::bandpass(fs, 650.0, 0.6), 0.045, 0.15);
    s.glide = Some((750.0, 480.0, 0.6));
}

/// A sigh in sleep: a long voiced breath out, falling.
fn sigh(f: &mut Foley, at: f32, t: &Throat) {
    let fs = f.fs;
    let s = f.burst(at, 1.3, Biquad::bandpass(fs, 600.0, 2.5), 0.07, 0.2);
    s.glide = Some((700.0, 380.0, 2.5));
    let rate = t.throat * 0.55;
    f.squeal(
        at + 0.1,
        (0.7 * rate) as u32,
        rate,
        0.02,
        modes(fs, 520.0, &[(1.0, 0.02, 1.0), (2.2, 0.015, 0.4)]),
    );
}

/// Turning over on the ground: the coat rustling, a boot scuffing.
fn shift(f: &mut Foley, at: f32, rng: &mut Noise) {
    let fs = f.fs;
    let s = f.burst(at, 0.9, Biquad::bandpass(fs, 1_500.0, 0.6), 0.035, 0.3);
    s.grains = 0.6;
    let b = f.burst(
        at + rng.range(0.3, 0.6),
        0.18,
        Biquad::bandpass(fs, 700.0, 0.9),
        0.03,
        0.05,
    );
    b.grains = 0.5;
}

/// Waking: a last snore cut off in a snort, then a sharp breath in (a gasp when jerked awake
/// by a blow, a sniff when it wore off), and a mumble.
pub(crate) fn waking_sound(fs: f32, who: u64, seed: u64, jerked: bool) -> Foley {
    let sleep = Sleep::of(who);
    let mut t = Throat::of(sleep, who);
    t.loud = t.loud.max(0.8);
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5741_4b45));
    snore_in(&mut f, 0.0, 0.3, &t, &mut rng);
    f.burst(0.28, 0.06, Biquad::lowpass(fs, 500.0, 0.8), 0.25, 0.005);
    if jerked {
        let g = f.burst(0.4, 0.35, Biquad::bandpass(fs, 1_600.0, 0.9), 0.14, 0.03);
        g.glide = Some((1_300.0, 2_000.0, 0.9));
    } else {
        for k in 0..2 {
            let s = f.burst(
                0.6 + k as f32 * 0.18,
                0.1,
                Biquad::bandpass(fs, 2_600.0, 1.2),
                0.05,
                0.02,
            );
            s.wobble = 0.2;
        }
    }
    // A mumble through closed lips.
    let rate = t.throat * 0.6;
    f.squeal(
        if jerked { 0.9 } else { 1.1 },
        (0.4 * rate) as u32,
        rate,
        0.03,
        modes(fs, 300.0, &[(1.0, 0.02, 1.0), (2.4, 0.015, 0.4)]),
    );
    f.last(1.8);
    f
}

/// Turning over: the bed creaks, the bedding rustles.
fn turn(f: &mut Foley, rec: &mut Rec, at: f32, rng: &mut Noise) {
    let fs = f.fs;
    let rustled = rec.take(f, "bed_turn", at, 0.02, 3.0);
    if !rec.take(f, "bed_creak", at + 0.2, 0.02, 1.3) && !rec.take(f, "floorboard", at, 0.025, 1.0)
    {
        let rate = rng.range(35.0, 55.0);
        f.squeal(
            at,
            (0.5 * rate) as u32,
            rate,
            0.05,
            modes(
                fs,
                rng.range(260.0, 400.0),
                &[(1.0, 0.05, 1.0), (2.2, 0.03, 0.5)],
            ),
        );
    }
    if !rustled {
        let s = f.burst(at + 0.1, 1.1, Biquad::bandpass(fs, 1_800.0, 0.6), 0.04, 0.3);
        s.grains = 0.65;
    }
}

/// A sleeper's breathing laid out ahead: snores or breaths, with now and then a sigh or a turn.
pub(crate) fn sleeper_sound(
    fs: f32,
    who: u64,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
    abed: bool,
) -> (Laid, bool) {
    let sleep = Sleep::of(who);
    let t = Throat::of(sleep, who);
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x534e_4f52));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5a5a_5a5a),
    };
    // A recorded sleeper when there are takes of the style.
    let kind = match sleep {
        Sleep::Breathing => "sleep_breath",
        Sleep::Deep => "snore_deep",
        Sleep::Light | Sleep::Wheezy => "snore_light",
    };
    let rms = 0.07 * t.loud;
    let mut at = 0.0;
    while at < LAID_S && rec.take(&mut f, kind, at, rms, LAID_S - at) {
        at = (f.len as f32 / fs).max(at + 2.0);
        // Between one stretch of snoring and the next, now and then they turn over.
        if at < LAID_S - 4.0 && rng.range(0.0, 1.0) < 0.4 {
            if abed {
                turn(&mut f, &mut rec, at + 0.4, &mut rng);
            } else {
                shift(&mut f, at + 0.4, &mut rng);
            }
            at += rng.range(3.0, 5.0);
        }
    }
    if at > 0.0 {
        f.last(LAID_S.min(at));
        return (Laid::new(f), true);
    }
    let mut at = rng.range(0.0, t.breath);
    let mut next_aside = rng.range(12.0, 30.0);
    while at < LAID_S {
        let len_in = t.breath * rng.range(0.32, 0.4);
        let len_out = t.breath * rng.range(0.38, 0.46);
        match sleep {
            Sleep::Breathing => breath_in(&mut f, at, len_in, &t, false),
            Sleep::Wheezy => {
                breath_in(&mut f, at, len_in, &t, true);
                snore_in(&mut f, at, len_in, &t, &mut rng);
            }
            _ => snore_in(&mut f, at, len_in, &t, &mut rng),
        }
        let out = at + len_in + rng.range(0.05, 0.3);
        breath_out(
            &mut f,
            out,
            len_out,
            &t,
            sleep == Sleep::Deep && rng.range(0.0, 1.0) < 0.5,
        );
        at += t.breath * rng.range(0.92, 1.08);
        if at > next_aside && at < LAID_S - 4.0 {
            // A sigh, or turning over; a pause in the snoring after it.
            if rng.range(0.0, 1.0) < 0.5 {
                sigh(&mut f, at, &t);
            } else if abed {
                turn(&mut f, &mut rec, at, &mut rng);
            } else {
                shift(&mut f, at, &mut rng);
            }
            at += rng.range(2.5, 5.0);
            next_aside = at + rng.range(18.0, 40.0);
        }
    }
    f.last(LAID_S + 1.0);
    (Laid::new(f), false)
}

#[derive(Resource, Debug, Default)]
pub(crate) struct Sleepers {
    heard: Vec<(Entity, VoiceId)>,
    /// Those put to sleep: from when they sleep, and until when.
    spelled: Vec<(Entity, f64, f64)>,
    played: u64,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn sleeper_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut minds: MessageReader<MindEffect>,
    mut blows: MessageReader<DamageEvent>,
    abed: Query<(Entity, Option<&AnimationParams>, &GlobalTransform)>,
    mut state: ResMut<Sleepers>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let running = audio.is_running() && settings.sleepers;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for m in minds.read() {
        if m.kind == MindKind::Sleep && m.secs > 0.0 {
            state.spelled.retain(|s| s.0 != m.target);
            state.spelled.push((
                m.target,
                now + DROP_OFF_S,
                now + f64::from(m.secs).max(DROP_OFF_S),
            ));
        }
    }
    // Waking: struck, or it wore off.
    let mut woken: Vec<(Entity, bool)> = Vec::new();
    for b in blows.read() {
        if let Some(i) = state.spelled.iter().position(|s| s.0 == b.target) {
            if now >= state.spelled[i].1 {
                woken.push((b.target, true));
            }
            state.spelled.swap_remove(i);
        }
    }
    state.spelled.retain(|s| {
        let on = now < s.2;
        if !on {
            woken.push((s.0, false));
        }
        on
    });
    let asleep = |who: Entity, p: Option<&AnimationParams>| {
        if p.is_some_and(|p| p.get("sleep") > 0.5) {
            Some(true)
        } else {
            state
                .spelled
                .iter()
                .any(|s| s.0 == who && now >= s.1)
                .then_some(false)
        }
    };
    let mut near: Vec<(f64, Entity, DVec3, bool)> = if running {
        abed.iter()
            .filter_map(|(who, p, t)| {
                let bed = asleep(who, p)?;
                let at = t.translation();
                let d = at.distance(ears);
                (d < SLEEP_M).then_some((d, who, at, bed))
            })
            .collect()
    } else {
        Vec::new()
    };
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.truncate(MOST_SLEEPERS);
    state.heard.retain(|&(who, v)| {
        let on = near.iter().any(|n| n.1 == who);
        if !on {
            audio.set_param(v, "stop", 1.0);
        }
        on && audio.is_playing(v)
    });
    for (who, jerked) in woken {
        let Ok((_, _, t)) = abed.get(who) else {
            continue;
        };
        let at = t.translation() + DVec3::Y * 0.4;
        if !running || at.distance(ears) > SLEEP_M {
            continue;
        }
        state.played += 1;
        let seed = 0x5741_0000 ^ state.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let id = audio.play_boxed(
            Box::new(waking_sound(fs, who.to_bits(), seed, jerked)),
            PlayOptions::at(at)
                .range(1.0, SLEEP_M as f32 * 1.2)
                .gain_db(4.0)
                .follow(who),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: if jerked {
                    "sleep.jerked_awake"
                } else {
                    "sleep.woke"
                }
                .into(),
                loudness: 0.1,
            });
        }
    }
    for (_, who, at, bed) in near {
        if state.heard.iter().any(|h| h.0 == who) {
            continue;
        }
        let seed = audio.next_seed();
        let (sound, recorded) = sleeper_sound(fs, who.to_bits(), seed, &mut recordings, wait, bed);
        let id = audio.play_boxed(
            Box::new(sound),
            PlayOptions::at(at + DVec3::Y * if bed { 0.5 } else { 0.3 })
                .range(1.0, SLEEP_M as f32 * 1.2)
                .follow(who),
        );
        if !id.is_none() {
            state.heard.push((who, id));
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: if recorded {
                    "sleep.snore"
                } else {
                    "sleep.breath"
                }
                .into(),
                loudness: 0.05,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    fn render(s: &mut dyn Sound, secs: f32) -> Vec<f32> {
        let mut out = vec![0.0; (secs * FS) as usize];
        let got = s.fill(&mut out);
        out.truncate(got);
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    /// A sleeper of each style.
    fn of(style: Sleep) -> u64 {
        (0..200u64).find(|&w| Sleep::of(w) == style).unwrap()
    }

    #[test]
    fn sleepers_breathe_in_a_slow_rhythm_and_snorers_are_louder() {
        let mut rec = Recordings::default();
        let mut level = Vec::new();
        for style in [Sleep::Deep, Sleep::Light, Sleep::Wheezy, Sleep::Breathing] {
            let x = render(
                &mut sleeper_sound(FS, of(style), 9, &mut rec, true, true).0,
                20.0,
            );
            assert!(x.iter().all(|v| v.is_finite()));
            let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.005 && peak < 0.9, "{style:?} peak {peak}");
            // Breaths: the level rises and falls every few seconds, it never drones.
            let w = (0.25 * FS) as usize;
            let env: Vec<f32> = x.chunks(w).map(rms).collect();
            let hi = env.iter().cloned().fold(0.0, f32::max);
            let quiet = env.iter().filter(|e| **e < hi * 0.25).count();
            assert!(
                quiet > env.len() / 6,
                "{style:?}: {quiet} quiet of {}",
                env.len()
            );
            level.push(rms(&x));
        }
        assert!(
            level[0] > level[3],
            "a deep snore is louder than breathing: {level:?}"
        );
    }
}
