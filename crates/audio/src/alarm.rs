//! Alarms, ambushes and surrenders, from the townsfolk's and the bandits' story events
//! (`crates/npc` `camp.rs`, `law.rs`):
//!
//! * `raise` (the one who raised it the actor, else the gang's place): a gang roused. The
//!   lookout bellows, winds a cow horn (two short calls and a long one), and the gang shouts
//!   back from round about.
//! * `ambush` (the one springing the actor): out of the hiding place, brush and boards thrown
//!   aside, and a war cry.
//! * `surrender` (the leader the actor): the weapon thrown down clattering, a knee on the
//!   ground.
//! * `fight_on` (the leader): the weapon snatched up again with a roar.
//! * `alarm_raised` with item `horn` (the RPG's guard over a body, at the blast of
//!   Animation's `blow_horn`, the blower the actor): one long blast of the horn from the belt,
//!   [`HORN_BLAST_S`], heard far across the village. (Item `bell`: the bell rings itself.)
//! * `hue` (the witness the target): the hue and cry taken up, shouts from the folk about.
//!
//! Where there are recordings (`assets/audio/alarm.json`) the cries, the horn, the gang's
//! answer, the thrown-down weapon and the hue are real; otherwise the voices are the sung and
//! shouted voice of `singing.rs`, the horn a horn's harmonics brightening as it is blown
//! harder.

use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::singing::{Onset, Singer, Syllable, Throat, Vowel};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound};

/// Recorded takes (`assets/audio/alarm.json`): `war_cry` / `war_cry_f` (a man's or a
/// woman's battle cry), `alarm_shout` (a man bellowing to rouse the others), `gang_shout`
/// (men roaring back), `war_horn` (a natural horn blown), `weapon_drop` (a blade thrown
/// down) and `angry_crowd` (townsfolk taking up the hue).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/alarm.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/alarm.json: {e}");
                Vec::new()
            })
    })
}

/// How loud the recorded takes play (RMS over the cut).
const CRY_RMS: f32 = 0.14;
const SHOUT_RMS: f32 = 0.15;
const HORN_RMS: f32 = 0.22;
const GANG_RMS: f32 = 0.06;
const DROP_RMS: f32 = 0.08;
const CROWD_RMS: f32 = 0.07;
/// A guard's alarm horn: one blast this long (Animation's `HORN_BLAST`, 0.85 to 2.6 s).
pub const HORN_BLAST_S: f32 = 1.75;

/// What an alarm event is heard as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alarm {
    Raised,
    Ambush,
    Surrender,
    FightOn,
    Hue,
    /// One long blast on a horn over a body found.
    Horn,
}

impl Alarm {
    pub fn of(kind: &str) -> Option<Alarm> {
        match kind {
            "raise" => Some(Alarm::Raised),
            "ambush" => Some(Alarm::Ambush),
            "surrender" => Some(Alarm::Surrender),
            "fight_on" => Some(Alarm::FightOn),
            "hue" => Some(Alarm::Hue),
            _ => None,
        }
    }

    /// What a story event is heard as, by its kind and item.
    pub fn of_event(kind: &str, item: &str) -> Option<Alarm> {
        match (kind, item) {
            ("alarm_raised", "horn") => Some(Alarm::Horn),
            _ => Alarm::of(kind),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Alarm::Raised => "alarm.raised",
            Alarm::Ambush => "alarm.ambush",
            Alarm::Surrender => "alarm.surrender",
            Alarm::FightOn => "alarm.fight_on",
            Alarm::Hue => "alarm.hue",
            Alarm::Horn => "alarm.horn",
        }
    }

    /// Heard how far, meters.
    fn reach(self) -> f32 {
        match self {
            Alarm::Raised | Alarm::Horn => 160.0,
            Alarm::Ambush => 60.0,
            Alarm::Surrender | Alarm::FightOn => 40.0,
            Alarm::Hue => 90.0,
        }
    }
}

/// A cow horn: harmonics of a low note, brighter the harder it is blown, a lip's scoop up
/// into each call.
struct Horn {
    fs: f32,
    hz: f32,
    phase: f32,
    t: f32,
    /// Calls: (start, length, strength).
    calls: Vec<(f32, f32, f32)>,
    breath: Biquad,
    rng: Noise,
    amp: f32,
}

impl Horn {
    fn new(fs: f32, seed: u64, at: f32) -> Self {
        Self::with_calls(
            fs,
            seed,
            vec![
                (at, 0.45, 0.8),
                (at + 0.65, 0.45, 0.8),
                (at + 1.3, 1.9, 1.0),
            ],
        )
    }

    /// One long blast.
    fn blast(fs: f32, seed: u64, len: f32) -> Self {
        Self::with_calls(fs, seed, vec![(0.0, len, 1.0)])
    }

    fn with_calls(fs: f32, seed: u64, calls: Vec<(f32, f32, f32)>) -> Self {
        let mut rng = Noise::new(seed | 1);
        let hz = rng.range(190.0, 240.0);
        Self {
            fs,
            hz,
            phase: 0.0,
            t: 0.0,
            calls,
            breath: Biquad::bandpass(fs, hz * 4.0, 2.0),
            rng,
            amp: 0.0,
        }
    }

    fn end(&self) -> f32 {
        self.calls.iter().map(|c| c.0 + c.1).fold(0.0, f32::max) + 0.2
    }

    fn sample(&mut self) -> f32 {
        let t = self.t;
        self.t += 1.0 / self.fs;
        let (target, scoop) = self
            .calls
            .iter()
            .find(|c| t >= c.0 && t < c.0 + c.1)
            .map(|c| {
                let into = t - c.0;
                // Lips find the note: a scoop up from a semitone below over 80 ms.
                (c.2, 2f32.powf(-(1.0 - (into / 0.08).min(1.0)) / 12.0))
            })
            .unwrap_or((0.0, 1.0));
        let k = if target > self.amp { 0.004 } else { 0.0015 };
        self.amp += (target - self.amp) * k;
        let a = self.amp;
        if a < 1e-4 {
            return 0.0;
        }
        self.phase = (self.phase + self.hz * scoop / self.fs).fract();
        let p = self.phase * std::f32::consts::TAU;
        // Brassy: the upper harmonics come up with the breath.
        let mut s = 0.0;
        for h in 1..=8 {
            let w = (a.powf(1.0 + h as f32 * 0.35)) / h as f32;
            s += (p * h as f32).sin() * w;
        }
        let breath = self.breath.process(self.rng.uniform() * 2.0 - 1.0) * 0.06 * a;
        (s * 0.35 + breath) * a
    }
}

/// A shout's step: a note to start (pitch, syllable, loudness), or a bend to a pitch, or
/// (neither) a hush.
type Step = (f32, Option<(f32, Syllable, f32)>, Option<f32>);

/// Shouts: a voice a step at a time.
struct Shout {
    singer: Singer,
    steps: Vec<Step>,
    next: usize,
    t: f32,
    dt: f32,
}

impl Shout {
    fn new(fs: f32, seed: u64, rough: f32, look: Option<(f32, f32)>) -> Self {
        let (mut throat, _) = Throat::of_look(seed, look);
        throat.press = 0.95;
        throat.rough = (throat.rough + rough).min(1.0);
        Self {
            singer: Singer::new(fs, throat, seed),
            steps: Vec::new(),
            next: 0,
            t: 0.0,
            dt: 1.0 / fs,
        }
    }

    /// A shouted syllable at `at` s, `hz`, falling to `fall`×`hz` over `len` s.
    fn call(&mut self, at: f32, hz: f32, syl: Syllable, len: f32, fall: f32) {
        self.steps.push((at, Some((hz, syl, 1.0)), None));
        self.steps.push((at + len * 0.4, None, Some(hz * fall)));
        self.steps.push((at + len, None, None));
    }

    fn sample(&mut self) -> f32 {
        while let Some(&(at, note, bend)) = self.steps.get(self.next) {
            if at > self.t {
                break;
            }
            match (note, bend) {
                (Some((hz, syl, loud)), _) => self.singer.sing(hz, syl, loud, 1.5, false),
                (None, Some(hz)) => self.singer.bend(hz),
                (None, None) => self.singer.hush(),
            }
            self.next += 1;
        }
        self.t += self.dt;
        self.singer.sample()
    }
}

/// An alarm's sound: foley, a horn, shouts.
pub struct AlarmSound {
    foley: Foley,
    horn: Option<Horn>,
    shouts: Vec<(Shout, f32)>,
}

impl Sound for AlarmSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let n = self.foley.fill(out);
        for o in &mut out[..n] {
            let mut s = 0.0;
            if let Some(h) = &mut self.horn {
                s += h.sample();
            }
            for (v, g) in &mut self.shouts {
                s += v.sample() * *g;
            }
            *o += s;
        }
        n
    }
}

const HEY: Syllable = Syllable(Onset::H, Vowel::E);
const HO: Syllable = Syllable(Onset::H, Vowel::O);
const AH: Syllable = Syllable(Onset::None, Vowel::A);

/// A man's or a woman's shouting pitch.
fn shout_hz(seed: u64, rng: &mut Noise, look: Option<(f32, f32)>) -> f32 {
    let (_, woman) = Throat::of_look(seed, look);
    (if woman { 420.0 } else { 230.0 }) * rng.range(0.9, 1.15)
}

/// A weapon thrown down on the ground: a ringing clatter, bouncing.
fn clatter(f: &mut Foley, at: f32, rng: &mut Noise) {
    let fs = f.fs;
    let hz = rng.range(900.0, 1_400.0);
    for (k, (dt, force)) in [(0.0, 0.8), (0.17, 0.45), (0.29, 0.25), (0.36, 0.12)]
        .into_iter()
        .enumerate()
    {
        f.strike(
            at + dt,
            0.0004,
            force,
            modes(
                fs,
                hz * (1.0 + k as f32 * 0.01),
                &[(1.0, 0.35, 1.0), (2.76, 0.2, 0.6), (5.4, 0.1, 0.3)],
            ),
        );
        f.burst(
            at + dt,
            0.06,
            Biquad::bandpass(fs, 600.0, 0.8),
            0.2 * force,
            0.01,
        );
    }
}

/// One alarm's sound, `seed` choosing the voices (synthesised: no recordings).
pub fn sound(a: Alarm, fs: f32, seed: u64) -> AlarmSound {
    let mut recordings = Recordings::default();
    let mut rec = Rec {
        recordings: &mut recordings,
        wait: false,
        rng: Noise::new(seed),
    };
    sound_from(a, fs, seed, None, &mut rec)
}

/// One alarm's sound with the one raising it (the lookout, the ambusher, the leader, the
/// witness) in the voice `look` (sex, age) calls for; the others' voices from `seed`.
/// Recorded cries, horn and clatter from `rec` where there are takes.
pub(crate) fn sound_from(
    a: Alarm,
    fs: f32,
    seed: u64,
    look: Option<(f32, f32)>,
    rec: &mut Rec,
) -> AlarmSound {
    let woman = Throat::of_look(seed, look).1;
    let cry = if woman { "war_cry_f" } else { "war_cry" };
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x414C_524D));
    let mut horn = None;
    let mut shouts = Vec::new();
    match a {
        Alarm::Raised => {
            if woman || !rec.take(&mut f, "alarm_shout", 0.0, SHOUT_RMS, 1.6) {
                let mut v = Shout::new(fs, seed, 0.3, look);
                let hz = shout_hz(seed, &mut rng, look);
                v.call(0.0, hz, HO, 0.7, 0.85);
                v.call(0.85, hz * 1.05, HEY, 0.6, 0.8);
                shouts.push((v, 0.6));
            }
            let answer = if rec.take(&mut f, "war_horn", 1.7, HORN_RMS, 3.5) {
                1.7 + 3.0
            } else {
                let h = Horn::new(fs, seed, 1.7);
                let answer = h.end();
                horn = Some(h);
                answer
            };
            // The gang answers.
            if rec.take(&mut f, "gang_shout", answer, GANG_RMS, 2.5) {
                f.last(answer + 3.0);
                return AlarmSound {
                    foley: f,
                    horn,
                    shouts,
                };
            }
            for k in 0..3 {
                let s = seed.wrapping_add(31 * (k + 1));
                let mut v = Shout::new(fs, s, 0.4, None);
                let hz = shout_hz(s, &mut rng, None);
                let at = answer + k as f32 * rng.range(0.4, 0.8);
                v.call(at, hz, if k % 2 == 0 { HEY } else { HO }, 0.55, 0.82);
                shouts.push((v, rng.range(0.25, 0.4)));
            }
            f.last(answer + 3.0);
        }
        Alarm::Ambush => {
            // Out of the brush: leaves and twigs thrown aside, a stamp, and a war cry.
            let b = f.burst(0.0, 0.5, Biquad::bandpass(fs, 2_800.0, 0.7), 0.45, 0.05);
            b.grains = 0.8;
            for _ in 0..6 {
                f.strike(
                    rng.range(0.0, 0.35),
                    0.0004,
                    rng.range(0.2, 0.5),
                    modes(fs, rng.range(1_500.0, 3_200.0), &[(1.0, 0.02, 1.0)]),
                );
            }
            f.whoosh(0.05, 0.4, 500.0, 1_800.0, 0.3);
            f.strike(
                0.45,
                0.004,
                0.6,
                modes(fs, 80.0, &[(1.0, 0.08, 1.0), (2.3, 0.05, 0.4)]),
            );
            if rec.take(&mut f, cry, 0.3, CRY_RMS, 1.8) {
                f.last(2.2);
            } else {
                let mut v = Shout::new(fs, seed, 0.5, look);
                let hz = shout_hz(seed, &mut rng, look) * 0.9;
                v.steps.push((0.3, Some((hz * 0.8, AH, 1.0)), None));
                v.steps.push((0.4, None, Some(hz * 1.15)));
                v.steps.push((1.1, None, Some(hz * 0.9)));
                v.steps.push((1.4, None, None));
                shouts.push((v, 0.6));
                f.last(1.8);
            }
        }
        Alarm::Surrender => {
            if !rec.take(&mut f, "weapon_drop", 0.0, DROP_RMS, 1.2) {
                clatter(&mut f, 0.0, &mut rng);
            }
            // A knee, then the other, on the ground.
            for at in [0.7, 1.0] {
                f.strike(
                    at,
                    0.006,
                    0.35,
                    modes(fs, 95.0, &[(1.0, 0.06, 1.0), (2.1, 0.04, 0.4)]),
                );
                f.burst(at, 0.15, Biquad::bandpass(fs, 1_500.0, 0.7), 0.08, 0.2)
                    .grains = 0.5;
            }
            f.last(1.6);
        }
        Alarm::FightOn => {
            // The blade snatched up off the ground: a scrape and its ring, and a roar.
            let b = f.burst(0.0, 0.2, Biquad::bandpass(fs, 3_000.0, 1.5), 0.3, 0.1);
            b.glide = Some((2_000.0, 4_500.0, 1.5));
            f.strike(
                0.18,
                0.0004,
                0.4,
                modes(fs, 2_300.0, &[(1.0, 0.6, 1.0), (2.7, 0.4, 0.5)]),
            );
            if rec.take(&mut f, cry, 0.25, CRY_RMS, 1.4) {
                f.last(1.8);
            } else {
                let mut v = Shout::new(fs, seed, 0.6, look);
                let hz = shout_hz(seed, &mut rng, look) * 0.85;
                v.steps.push((0.25, Some((hz, AH, 1.0)), None));
                v.steps.push((0.5, None, Some(hz * 1.1)));
                v.steps.push((1.1, None, None));
                shouts.push((v, 0.6));
                f.last(1.6);
            }
        }
        Alarm::Horn => {
            if rec.take(&mut f, "war_horn", 0.0, HORN_RMS, HORN_BLAST_S + 0.5) {
                f.last(HORN_BLAST_S + 0.8);
            } else {
                let h = Horn::blast(fs, seed, HORN_BLAST_S);
                f.last(h.end());
                horn = Some(h);
            }
        }
        Alarm::Hue => {
            // The hue taken up: folk about shout and call it on.
            if rec.take(&mut f, "angry_crowd", 0.3, CROWD_RMS, 3.2) {
                f.last(3.6);
                return AlarmSound {
                    foley: f,
                    horn,
                    shouts,
                };
            }
            for k in 0..4 {
                let s = seed.wrapping_add(17 * (k + 1));
                let mut v = Shout::new(fs, s, 0.3, None);
                let hz = shout_hz(s, &mut rng, None);
                let at = 0.4 + k as f32 * rng.range(0.4, 0.8);
                v.call(at, hz, if k % 2 == 0 { HO } else { HEY }, 0.5, 0.8);
                shouts.push((v, rng.range(0.25, 0.45)));
            }
            f.last(3.6);
        }
    }
    AlarmSound {
        foley: f,
        horn,
        shouts,
    }
}

pub(crate) fn alarm_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    looks: crate::speech::Looks,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !audio.is_running() || !settings.alarms {
        stories.clear();
        return;
    }
    let listener = audio.listener_position();
    let fs = audio.sample_rate();
    for s in stories.read() {
        let Some(a) = Alarm::of_event(&s.kind, &s.item) else {
            continue;
        };
        let who = match a {
            Alarm::Hue => s.target.or(s.actor),
            _ => s.actor,
        };
        let Some(at) = who
            .and_then(|e| places.get(e).ok())
            .map(|t| t.translation())
        else {
            continue;
        };
        let reach = a.reach();
        if at.distance(listener) > reach as f64 {
            continue;
        }
        let seed = audio.next_seed();
        let mut opts = PlayOptions::at(at + DVec3::Y * 0.3)
            .range(3.0, reach)
            .reverb(0.3)
            .gain_db(if a == Alarm::Hue { 4.0 } else { 0.0 });
        if let Some(e) = who {
            opts = opts.follow(e);
        }
        let look = who.and_then(|e| crate::speech::look_of(&looks, e));
        let mut rec = Rec {
            recordings: &mut recordings,
            wait: audio.is_offline(),
            rng: Noise::new(seed ^ 0x4352_5945),
        };
        let id = audio.play_boxed(Box::new(sound_from(a, fs, seed, look, &mut rec)), opts);
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: a.name().into(),
                loudness: 0.6,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alarm_events_say_what_is_heard() {
        assert_eq!(Alarm::of("raise"), Some(Alarm::Raised));
        assert_eq!(Alarm::of("ambush"), Some(Alarm::Ambush));
        assert_eq!(Alarm::of("surrender"), Some(Alarm::Surrender));
        assert_eq!(Alarm::of("fight_on"), Some(Alarm::FightOn));
        assert_eq!(Alarm::of("hue"), Some(Alarm::Hue));
        assert_eq!(Alarm::of("found"), None);
        assert_eq!(Alarm::of_event("alarm_raised", "horn"), Some(Alarm::Horn));
        assert_eq!(Alarm::of_event("alarm_raised", "bell"), None);
        assert_eq!(Alarm::of_event("hue", ""), Some(Alarm::Hue));
    }

    #[test]
    fn every_alarm_is_heard_and_not_clipping() {
        let fs = 48_000.0;
        for a in [
            Alarm::Raised,
            Alarm::Ambush,
            Alarm::Surrender,
            Alarm::FightOn,
            Alarm::Hue,
            Alarm::Horn,
        ] {
            for seed in [2u64, 11] {
                let mut s = sound(a, fs, seed);
                let mut out = vec![0.0; (fs * 10.0) as usize];
                let n = s.fill(&mut out);
                let secs = n as f32 / fs;
                assert!(secs > 1.0 && secs < 9.0, "{a:?} lasts {secs} s");
                let peak = out[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
                assert!(peak > 0.05 && peak < 1.0, "{a:?} peaks at {peak}");
            }
        }
    }
}
