//! Funerals, from the townsfolk's story events and the bearers' animation triggers
//! (`crates/npc` `funeral.rs`):
//!
//! * `knell` (actor the priest): the passing bell. The nearest bell (one marked [`Bell`] or
//!   named as one, else a church or chapel by its name, a chapel's bell above it) rings the
//!   tellers, nine slow strokes, then tolls a stroke every [`TOLL_S`] seconds until the dead
//!   are `buried` (or [`KNELL_MOST_S`] has passed).
//! * `funeral` (actor the priest leading): the priest chants a psalm as the cortege walks, a
//!   plain psalm tone (intonation, a reciting note, a half-verse cadence, a falling close) in
//!   a man's voice, until the priest stops to pray at the grave (param `pray`).
//! * The bearers: the coffin lifted from its trestles (trigger `lift`), its boards creaking on
//!   their shoulders as they walk (param `carry_coffin`), set down at the grave (`set_down`),
//!   and lowered on ropes (`lower`): the ropes creak, the coffin settles at the bottom, and
//!   earth is spaded in, the first spadefuls drumming on the lid.
//!
//! The prayers and the household's keening are the townsfolk's barks (`speech.rs`).

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::bells::{Bell, RingBell, Ringing};
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::singing::{Singer, Syllable, Throat, syllable};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// A stroke of the passing bell this often after the tellers, seconds.
pub const TOLL_S: f64 = 8.0;
/// The knell stops by itself after this long, seconds.
pub const KNELL_MOST_S: f64 = 480.0;
/// A bell or a church this far from the priest is the one that tolls, meters.
const BELL_NEAR_M: f64 = 600.0;
/// The tellers: nine strokes (for a man; the custom varied).
const TELLERS: u32 = 9;
/// The chant is heard this far, meters.
const CHANT_M: f32 = 45.0;

/// A moment at the coffin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coffin {
    Lifted,
    Creak,
    SetDown,
    Lowered,
}

impl Coffin {
    pub fn of_trigger(name: &str) -> Option<Coffin> {
        match name {
            "lift" => Some(Coffin::Lifted),
            "set_down" => Some(Coffin::SetDown),
            "lower" => Some(Coffin::Lowered),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Coffin::Lifted => "funeral.lift",
            Coffin::Creak => "funeral.creak",
            Coffin::SetDown => "funeral.set_down",
            Coffin::Lowered => "funeral.lower",
        }
    }
}

/// A wooden creak: boards or a rope straining, at `at` s.
fn creak(f: &mut Foley, at: f32, rng: &mut Noise, force: f32) {
    let fs = f.fs;
    let hz = rng.range(240.0, 480.0);
    f.squeal(
        at,
        rng.range(6.0, 14.0) as u32,
        rng.range(28.0, 60.0),
        force,
        modes(
            fs,
            hz,
            &[(1.0, 0.05, 1.0), (2.3, 0.04, 0.5), (4.1, 0.03, 0.25)],
        ),
    );
}

/// A heavy box of boards set on something: a dull thud and its boards' knock.
fn thud(f: &mut Foley, at: f32, rng: &mut Noise, force: f32, earth: bool) {
    let fs = f.fs;
    f.strike(
        at,
        0.004,
        force,
        modes(
            fs,
            rng.range(90.0, 130.0),
            &[(1.0, 0.12, 1.0), (2.2, 0.08, 0.6), (3.7, 0.05, 0.3)],
        ),
    );
    if earth {
        f.burst(
            at,
            0.25,
            Biquad::lowpass(fs, 600.0, 0.7),
            0.25 * force,
            0.02,
        )
        .grains = 0.6;
    } else {
        f.strike(
            at + 0.01,
            0.001,
            0.4 * force,
            modes(fs, rng.range(500.0, 800.0), &[(1.0, 0.05, 1.0)]),
        );
    }
}

/// A spadeful of earth thrown into the grave at `at` s: the spade bitten into the heap, the
/// earth landing (drumming on the lid while it shows, else on earth).
fn spadeful(f: &mut Foley, at: f32, rec: &mut Rec, rng: &mut Noise, on_lid: bool) {
    let fs = f.fs;
    if !rec.take(f, "hoe", at, 0.03, 0.5) {
        f.burst(at, 0.18, Biquad::bandpass(fs, 1_200.0, 0.8), 0.25, 0.05)
            .grains = 0.8;
    }
    let land = at + rng.range(0.6, 0.8);
    if on_lid {
        // The lid drums hollow under the clods.
        for k in 0..3 {
            f.strike(
                land + k as f32 * rng.range(0.02, 0.05),
                0.003,
                rng.range(0.4, 0.7),
                modes(
                    fs,
                    rng.range(110.0, 150.0),
                    &[(1.0, 0.18, 1.0), (2.05, 0.12, 0.6), (3.3, 0.06, 0.3)],
                ),
            );
        }
    }
    let b = f.burst(
        land,
        0.5,
        Biquad::lowpass(fs, if on_lid { 1_800.0 } else { 900.0 }, 0.7),
        0.35,
        0.02,
    );
    b.grains = 0.85;
}

/// A moment at the coffin, `seed` choosing the details.
pub(crate) fn coffin_sound(
    c: Coffin,
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x434F_4646));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4752_4156),
    };
    match c {
        Coffin::Lifted => {
            // Hands under it, a knock as it leaves the trestles, a creak as it settles on
            // the shoulders.
            f.burst(0.0, 0.3, Biquad::bandpass(fs, 900.0, 0.8), 0.08, 0.3)
                .grains = 0.6;
            f.strike(
                0.25,
                0.002,
                0.5,
                modes(
                    fs,
                    rng.range(180.0, 240.0),
                    &[(1.0, 0.08, 1.0), (2.6, 0.05, 0.4)],
                ),
            );
            creak(&mut f, 0.7, &mut rng, 0.45);
            f.last(1.8);
        }
        Coffin::Creak => {
            creak(&mut f, 0.0, &mut rng, 0.3);
            f.last(0.8);
        }
        Coffin::SetDown => {
            creak(&mut f, 0.0, &mut rng, 0.35);
            thud(&mut f, 0.5, &mut rng, 0.8, false);
            f.last(1.4);
        }
        Coffin::Lowered => {
            // The ropes creak as it goes down, it settles at the bottom, and the earth goes in.
            for k in 0..3 {
                creak(&mut f, 0.2 + k as f32 * rng.range(0.8, 1.1), &mut rng, 0.4);
            }
            thud(&mut f, 3.4, &mut rng, 0.7, true);
            let mut at = 5.0;
            for k in 0..6 {
                spadeful(&mut f, at, &mut rec, &mut rng, k < 3);
                at += rng.range(1.6, 2.2);
            }
            f.last(at + 0.6);
        }
    }
    f
}

/// One sung note of the chant: when it starts and ends (s into the verse), its pitch and its
/// syllable.
#[derive(Debug, Clone, Copy)]
struct Note {
    start: f32,
    end: f32,
    hz: f32,
    syl: Syllable,
    loud: f32,
}

/// The priest's psalm: verse after verse on a plain psalm tone, until stopped.
pub struct Chant {
    fs: f32,
    singer: Singer,
    rng: Noise,
    final_hz: f32,
    notes: Vec<Note>,
    next: usize,
    t: f32,
    verse_len: f32,
    first: bool,
    syl: usize,
    singing: bool,
    /// Fading out (stopped): gain left and its step a sample.
    fade: f32,
    fade_step: f32,
}

/// Latin-ish syllables, sung in turn.
const WORDS: [&str; 12] = [
    "do", "mi", "ne", "la", "di", "lo", "na", "le", "no", "fa", "li", "oh",
];

impl Chant {
    pub fn new(fs: f32, seed: u64) -> Self {
        let mut rng = Noise::new(seed | 1);
        let throat = Throat {
            tract: rng.range(0.95, 1.02),
            breath: 0.15,
            rough: 0.15,
            press: 0.35,
        };
        let mut c = Self {
            fs,
            singer: Singer::new(fs, throat, seed),
            final_hz: rng.range(105.0, 125.0),
            rng,
            notes: Vec::new(),
            next: 0,
            t: 0.0,
            verse_len: 0.0,
            first: true,
            syl: (seed % 12) as usize,
            singing: false,
            fade: 1.0,
            fade_step: 0.0,
        };
        c.verse();
        c
    }

    fn word(&mut self) -> Syllable {
        let s = syllable(WORDS[self.syl % WORDS.len()]);
        self.syl += 1 + (self.rng.next_u32() % 2) as usize;
        s
    }

    /// The next verse: (on the first, an intonation up to the reciting note), the reciting
    /// note, the half-verse cadence a step above and back; a breath; the reciting note and the
    /// close falling to the final; a longer breath.
    fn verse(&mut self) {
        let f = self.final_hz;
        let st = |d: f32| f * 2f32.powf(d / 12.0);
        // In semitones over the final: the eighth tone's G, A, B, C, D.
        let (tenor, up, a, b) = (5.0, 7.0, 2.0, 4.0);
        let mut seq: Vec<(f32, f32, f32)> = Vec::new(); // (degree, length s, loud)
        let syl_s = self.rng.range(0.24, 0.3);
        if self.first {
            seq.extend([
                (0.0, syl_s, 0.5),
                (a, syl_s, 0.5),
                (tenor, syl_s * 1.3, 0.55),
            ]);
            self.first = false;
        }
        for _ in 0..(5 + self.rng.next_u32() % 5) {
            seq.push((tenor, syl_s, self.rng.range(0.45, 0.55)));
        }
        seq.extend([(up, syl_s * 1.2, 0.6), (tenor, syl_s * 3.0, 0.5)]);
        seq.push((f32::NAN, self.rng.range(0.6, 0.9), 0.0));
        for _ in 0..(4 + self.rng.next_u32() % 5) {
            seq.push((tenor, syl_s, self.rng.range(0.45, 0.55)));
        }
        seq.extend([
            (a, syl_s * 1.2, 0.55),
            (b, syl_s, 0.5),
            (a, syl_s, 0.48),
            (0.0, syl_s * 4.0, 0.45),
        ]);
        seq.push((f32::NAN, self.rng.range(1.4, 2.0), 0.0));
        self.notes.clear();
        self.next = 0;
        let mut t = 0.0;
        for (d, len, loud) in seq {
            if !d.is_nan() {
                let syl = self.word();
                self.notes.push(Note {
                    start: t,
                    end: t + len * 0.95,
                    hz: st(d),
                    syl,
                    loud,
                });
            }
            t += len;
        }
        self.verse_len = t;
        self.t = 0.0;
    }
}

impl Sound for Chant {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let dt = 1.0 / self.fs;
        for (i, o) in out.iter_mut().enumerate() {
            if self.t >= self.verse_len {
                self.verse();
            }
            if let Some(n) = self.notes.get(self.next).copied() {
                if !self.singing && self.t >= n.start {
                    // Slurred within a phrase: the voice goes on from the last note.
                    let slur = self.next > 0 && (n.start - self.notes[self.next - 1].end) < 0.05;
                    self.singer.sing(n.hz, n.syl, n.loud, 0.0, slur);
                    self.singing = true;
                }
                if self.singing && self.t >= n.end {
                    self.singing = false;
                    self.next += 1;
                    let gap = self
                        .notes
                        .get(self.next)
                        .is_none_or(|m| m.start - n.end > 0.05);
                    if gap {
                        self.singer.hush();
                    }
                }
            }
            self.t += dt;
            *o = self.singer.sample() * self.fade;
            if self.fade_step > 0.0 {
                self.fade -= self.fade_step;
                if self.fade <= 0.0 {
                    return i;
                }
            }
        }
        out.len()
    }

    fn set_param(&mut self, name: &str, value: f32) {
        if name == "stop" && value > 0.0 && self.fade_step == 0.0 {
            self.fade_step = 1.0 / (value * self.fs);
        }
    }
}

/// A knell being tolled.
#[derive(Debug, Clone)]
struct Knell {
    dead: String,
    bell: Option<Entity>,
    at: DVec3,
    next: f64,
    until: f64,
}

/// The funerals being heard.
#[derive(Resource, Default)]
pub(crate) struct Funerals {
    knells: Vec<Knell>,
    /// The priest chanting, the dead, the voice.
    chants: Vec<(Entity, String, VoiceId)>,
    /// Each bearer's next creak.
    creaks: HashMap<Entity, f64>,
    /// Coffin moments lately heard (the four bearers send each together): what, where, when.
    lately: Vec<(Coffin, DVec3, f64)>,
}

type Mourners<'w, 's> = Query<'w, 's, (Entity, &'static AnimationParams, &'static GlobalTransform)>;
pub(crate) type Named<'w, 's> = Query<'w, 's, (Entity, &'static Name, &'static GlobalTransform)>;
pub(crate) type Bells<'w, 's> = Query<'w, 's, (Entity, &'static GlobalTransform), With<Bell>>;

/// The church's bell for something happening at `from`: the nearest bell (marked, or named as
/// one); else a church or chapel by its name, its bell 12 m up; else a chapel's bell 14 m above
/// `from`. The bell's entity, if it has one, and where it hangs.
pub(crate) fn church_bell(from: DVec3, bells: &Bells, named: &Named) -> (Option<Entity>, DVec3) {
    let near = |p: &DVec3| p.distance(from) < BELL_NEAR_M;
    let closest = |a: &(Option<Entity>, DVec3), b: &(Option<Entity>, DVec3)| {
        a.1.distance(from).total_cmp(&b.1.distance(from))
    };
    bells
        .iter()
        .map(|(e, t)| (Some(e), t.translation()))
        .chain(
            named
                .iter()
                .filter(|(_, n, _)| Bell::from_name(n.as_str()).is_some())
                .map(|(e, _, t)| (Some(e), t.translation())),
        )
        .filter(|(_, p)| near(p))
        .min_by(closest)
        .or_else(|| {
            named
                .iter()
                .filter(|(_, n, _)| {
                    let n = n.as_str().to_ascii_lowercase();
                    n.contains("church") || n.contains("chapel") || n.contains("kirk")
                })
                .map(|(_, _, t)| (None, t.translation() + DVec3::Y * 12.0))
                .filter(|(_, p)| near(p))
                .min_by(closest)
        })
        .unwrap_or((None, from + DVec3::new(0.0, 14.0, 0.0)))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn funeral_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    mut triggers: MessageReader<AnimationTrigger>,
    people: Mourners,
    places: Query<&GlobalTransform>,
    bells: Bells,
    named: Named,
    mut rings: MessageWriter<RingBell>,
    mut state: ResMut<Funerals>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let running = audio.is_running() && settings.funerals;
    let state = &mut *state;
    let pos = |e: Option<Entity>| e.and_then(|e| places.get(e).ok()).map(|t| t.translation());
    let mut heard: Vec<(Coffin, DVec3)> = Vec::new();
    for s in stories.read() {
        match s.kind.as_str() {
            "knell" => {
                let Some(from) = pos(s.actor) else { continue };
                let (bell, at) = church_bell(from, &bells, &named);
                if running {
                    rings.write(RingBell {
                        bell,
                        position: at,
                        kind: bell.is_none().then_some(Bell::CHAPEL),
                        ringing: Ringing::Toll(TELLERS),
                    });
                }
                let gap = Bell::CHAPEL.strike_gap_s() as f64;
                state.knells.push(Knell {
                    dead: s.item.clone(),
                    bell,
                    at,
                    next: now + gap * TELLERS as f64 + TOLL_S,
                    until: now + KNELL_MOST_S,
                });
            }
            "funeral" => {
                let Some(priest) = s.actor else { continue };
                if !running || state.chants.iter().any(|c| c.0 == priest) {
                    continue;
                }
                let Some(at) = pos(Some(priest)) else {
                    continue;
                };
                if at.distance(audio.listener_position()) > (CHANT_M * 3.0) as f64 {
                    continue;
                }
                let seed = audio.next_seed();
                let chant = Chant::new(audio.sample_rate(), seed);
                let id = audio.play_boxed(
                    Box::new(chant),
                    PlayOptions::at(at)
                        .range(2.0, CHANT_M)
                        .reverb(0.3)
                        .gain_db(3.0)
                        .follow(priest),
                );
                if !id.is_none() {
                    state.chants.push((priest, s.item.clone(), id));
                    cues.write(AudioCue {
                        voice: id,
                        position: Some(at),
                        name: "funeral.chant".into(),
                        loudness: 0.3,
                    });
                }
            }
            "buried" => {
                for k in &mut state.knells {
                    if k.dead == s.item {
                        k.until = now;
                    }
                }
                state.chants.retain(|(_, dead, id)| {
                    let keep = *dead != s.item;
                    if !keep {
                        audio.stop(*id, 2.0);
                    }
                    keep
                });
            }
            _ => {}
        }
    }
    // The toll: a stroke every few seconds until the dead are in the ground.
    state.knells.retain(|k| now < k.until);
    for k in &mut state.knells {
        if now >= k.next {
            k.next = now + TOLL_S;
            if running {
                rings.write(RingBell {
                    bell: k.bell,
                    position: k.at,
                    kind: k.bell.is_none().then_some(Bell::CHAPEL),
                    ringing: Ringing::Once,
                });
            }
        }
    }
    // The chant ends when the priest stops to pray, or is gone.
    state.chants.retain(|(priest, _, id)| {
        let praying = people
            .get(*priest)
            .map(|(_, a, _)| a.values.get("pray").copied().unwrap_or(0.0) > 0.5);
        let keep = matches!(praying, Ok(false)) && audio.is_playing(*id);
        if !keep {
            audio.stop(*id, 2.5);
        }
        keep
    });
    // The bearers' load creaking on their shoulders.
    let carrying: Vec<(Entity, DVec3)> = people
        .iter()
        .filter(|(_, a, _)| a.values.get("carry_coffin").copied().unwrap_or(0.0) > 0.5)
        .map(|(e, _, t)| (e, t.translation()))
        .collect();
    state
        .creaks
        .retain(|e, _| carrying.iter().any(|(c, _)| c == e));
    let rng = &mut Noise::new(now.to_bits() | 1);
    for (e, at) in carrying {
        let next = state
            .creaks
            .entry(e)
            .or_insert(now + rng.range(1.0, 4.0) as f64);
        if now >= *next {
            *next = now + rng.range(3.0, 7.0) as f64;
            // One coffin on four shoulders: a creak at a time.
            if !state
                .lately
                .iter()
                .any(|(k, p, w)| *k == Coffin::Creak && p.distance(at) < 4.0 && now - w < 2.5)
            {
                state.lately.push((Coffin::Creak, at, now));
                heard.push((Coffin::Creak, at));
            }
        }
    }
    for t in triggers.read() {
        let Some(c) = Coffin::of_trigger(&t.name) else {
            continue;
        };
        let Some(at) = pos(Some(t.entity)) else {
            continue;
        };
        // The four bearers are sent each together: the coffin is heard once.
        if state
            .lately
            .iter()
            .any(|(k, p, w)| *k == c && p.distance(at) < 4.0 && now - w < 3.0)
        {
            continue;
        }
        state.lately.push((c, at, now));
        heard.push((c, at));
    }
    state.lately.retain(|(_, _, w)| now - w < 3.0);
    if !running {
        return;
    }
    let listener = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (c, at) in heard {
        let reach = if c == Coffin::Creak { 15.0 } else { 30.0 };
        if at.distance(listener) > reach as f64 {
            continue;
        }
        let seed = audio.next_seed();
        let f = coffin_sound(c, fs, seed, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(at)
                .range(1.5, reach)
                .reverb(0.25)
                .gain_db(if c == Coffin::Creak { -6.0 } else { 0.0 }),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: c.name().into(),
                loudness: 0.2,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bearers_triggers_say_what_is_heard() {
        assert_eq!(Coffin::of_trigger("lift"), Some(Coffin::Lifted));
        assert_eq!(Coffin::of_trigger("set_down"), Some(Coffin::SetDown));
        assert_eq!(Coffin::of_trigger("lower"), Some(Coffin::Lowered));
        assert_eq!(Coffin::of_trigger("spring"), None);
    }

    #[test]
    fn every_coffin_moment_is_heard_and_not_clipping() {
        let fs = 48_000.0;
        let mut recordings = Recordings::default();
        for c in [
            Coffin::Lifted,
            Coffin::Creak,
            Coffin::SetDown,
            Coffin::Lowered,
        ] {
            let mut s = coffin_sound(c, fs, 3, &mut recordings, false);
            let mut out = vec![0.0; (fs * 20.0) as usize];
            let n = s.fill(&mut out);
            let secs = n as f32 / fs;
            assert!(secs > 0.5 && secs < 19.0, "{c:?} lasts {secs} s");
            let peak = out[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.02 && peak < 1.0, "{c:?} peaks at {peak}");
        }
    }

    #[test]
    fn the_chant_sings_on_until_stopped_and_then_fades() {
        let fs = 48_000.0;
        let mut c = Chant::new(fs, 9);
        let mut out = vec![0.0; (fs * 20.0) as usize];
        assert_eq!(c.fill(&mut out), out.len());
        let rms = (out.iter().map(|v| v * v).sum::<f32>() / out.len() as f32).sqrt();
        assert!(rms > 0.01 && rms < 0.4, "rms {rms}");
        c.set_param("stop", 1.0);
        let n = c.fill(&mut out);
        assert!(n < (fs * 1.1) as usize, "{n}");
    }
}
