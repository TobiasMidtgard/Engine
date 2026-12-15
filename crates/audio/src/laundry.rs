//! Wash day, heard (NPC AI's `laundry.rs`): the first morning of the week each household's
//! washing is done at the river, the well or a tub before the door, beaten, hung out on a line
//! beside the house, and taken in again in the afternoon, or in a hurry when it rains.
//!
//! * **Washing** (the washer's param `wash`): the linen scrubbed and rubbed, sloshed and dunked,
//!   wrung now and then, at the washer's hands.
//! * **The battledore** (trigger `beat`): the wet linen beaten with a wooden paddle, a flat
//!   smack that carries across the village (heard from [`BEAT_FAR_M`]).
//! * **Hanging out** (trigger `hang`): a piece shaken out with a snap and pegged on the line;
//!   **taking in** (trigger `take_in`): the pegs off and the piece folded.
//! * **The line** (story `washing_out` to `washing_in`): the linen flapping and snapping in the
//!   wind, harder as it blows ([`engine_world::WeatherState`]), still on a calm day.
//!
//! Recorded takes ([`takes`], `assets/audio/laundry.json`) where there are some; a synthesised
//! sound otherwise.

use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{StoryEvent, WeatherState};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// Washing heard within this, m.
pub const NEAR_M: f32 = 30.0;
/// The battledore heard from this far, m.
pub const BEAT_FAR_M: f32 = 140.0;
/// Lines of washing heard within this, m, and at most this many.
pub const LINE_M: f32 = 35.0;
const MOST_LINES: usize = 4;
/// One stretch of washing heard, s (another follows while the washing goes on).
const STRETCH_S: f32 = 9.0;
/// A line's recorded flapping is laid out this long, s, then a fresh one takes over.
const CHAIN_S: f32 = 60.0;

/// Recorded wash-day takes: `scrub`, `slosh`, `slap`, `wring`, `flap`, `shake`, `peg`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/laundry.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/laundry.json: {e}");
                Vec::new()
            })
    })
}

/// A moment of wash day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wash {
    /// A stretch of scrubbing and sloshing (`water`: at the river's edge).
    Washing { water: bool },
    /// The battledore on the wet linen.
    Beat,
    /// A piece shaken out and pegged.
    Hang,
    /// A piece unpegged and folded.
    TakeIn,
}

impl Wash {
    pub fn name(self) -> &'static str {
        match self {
            Wash::Washing { .. } => "laundry.washing",
            Wash::Beat => "laundry.beat",
            Wash::Hang => "laundry.hang",
            Wash::TakeIn => "laundry.take_in",
        }
    }
}

/// A wet rub of linen on linen or a board.
fn rub(f: &mut Foley, fs: f32, at: f32, amp: f32, rng: &mut Noise) {
    let hz = rng.range(800.0, 1_500.0);
    let b = f.burst(
        at,
        rng.range(0.18, 0.3),
        Biquad::bandpass(fs, hz, 1.1),
        amp,
        0.06,
    );
    b.grains = 0.75;
    b.glide = Some((hz, hz * rng.range(0.8, 1.2), 1.1));
}

/// Water moved with the cloth: a low wash and the drips off it.
fn slosh(f: &mut Foley, fs: f32, at: f32, amp: f32, rng: &mut Noise) {
    f.burst(at, 0.4, Biquad::lowpass(fs, 500.0, 0.8), amp, 0.12);
    let d = f.burst(
        at + 0.1,
        0.7,
        Biquad::bandpass(fs, rng.range(1_800.0, 2_600.0), 1.4),
        amp * 0.35,
        0.05,
    );
    d.grains = 0.9;
}

/// One moment's sound; `seed` picks the takes and the little differences.
pub(crate) fn sound(w: Wash, fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4C41_554E));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5741_5348),
    };
    match w {
        Wash::Washing { water } => {
            // Rubs in runs, a slosh or a dunk between, a wring now and then.
            let mut t = 0.0;
            while t < STRETCH_S - 1.0 {
                if rng.chance(0.25) {
                    let taken = rec.take(&mut f, "wring", t, 0.05, 4.5);
                    if !taken {
                        slosh(&mut f, fs, t, 0.12, &mut rng);
                    }
                    t += if taken { 4.0 } else { 2.0 };
                } else if rng.chance(0.35) {
                    let taken = rec.take(&mut f, "slosh", t, if water { 0.07 } else { 0.06 }, 3.0);
                    if !taken {
                        slosh(&mut f, fs, t, 0.2, &mut rng);
                    }
                    t += if taken { 2.4 } else { 1.4 };
                } else {
                    let taken = rec.take(&mut f, "scrub", t, 0.06, 4.5);
                    if !taken {
                        for k in 0..(3 + rng.next_u32() % 4) {
                            rub(
                                &mut f,
                                fs,
                                t + k as f32 * rng.range(0.32, 0.42),
                                0.12,
                                &mut rng,
                            );
                        }
                    }
                    t += if taken { 4.0 } else { 1.8 };
                }
            }
            f.last(STRETCH_S);
        }
        Wash::Beat => {
            // The wet cloth smacked (recorded where there is a take), the paddle's board under
            // it, and the spray.
            let taken = rec.take(&mut f, "slap", 0.0, 0.16, 0.6);
            f.strike(
                0.0,
                0.0015,
                if taken { 0.5 } else { 0.9 },
                modes(
                    fs,
                    rng.range(170.0, 220.0),
                    &[(1.0, 0.07, 1.0), (2.6, 0.04, 0.5), (4.1, 0.025, 0.3)],
                ),
            );
            if !taken {
                let s = f.burst(0.0, 0.08, Biquad::bandpass(fs, 700.0, 0.8), 0.7, 0.0015);
                s.grains = 0.3;
                let sp = f.burst(0.01, 0.3, Biquad::highpass(fs, 2_800.0, 0.7), 0.12, 0.004);
                sp.grains = 0.85;
            }
            f.last(0.8);
        }
        Wash::Hang => {
            if !rec.take(&mut f, "shake", 0.0, 0.12, 0.8) {
                f.whoosh(0.0, 0.35, 400.0, 1_400.0, 0.2);
                f.burst(0.32, 0.03, Biquad::bandpass(fs, 1_600.0, 0.9), 0.5, 0.001);
            }
            for (k, at) in [1.0, 1.7].into_iter().enumerate() {
                if !rec.take(&mut f, "peg", at, 0.06, 0.4) {
                    f.strike(
                        at,
                        0.0004,
                        0.5,
                        modes(
                            fs,
                            2_600.0 + 300.0 * k as f32,
                            &[(1.0, 0.03, 1.0), (2.2, 0.02, 0.4)],
                        ),
                    );
                }
            }
            f.last(2.2);
        }
        Wash::TakeIn => {
            for (k, at) in [0.0, 0.4].into_iter().enumerate() {
                if !rec.take(&mut f, "peg", at, 0.05, 0.4) {
                    f.strike(
                        at,
                        0.0004,
                        0.4,
                        modes(
                            fs,
                            2_400.0 + 250.0 * k as f32,
                            &[(1.0, 0.03, 1.0), (2.2, 0.02, 0.4)],
                        ),
                    );
                }
            }
            if !rec.take(&mut f, "cloth", 0.7, 0.05, 0.9) {
                f.whoosh(0.7, 0.6, 900.0, 500.0, 0.08);
            }
            f.last(1.7);
        }
    }
    f
}

/// A line of washing in the wind: cloth fluttering and snapping, param `wind` 0..1.
pub struct Line {
    fs: f32,
    rng: Noise,
    band: Biquad,
    snap_band: Biquad,
    wind: f32,
    target: f32,
    flutter: f32,
    phase: f32,
    snap: f32,
    gust: f32,
    gust_phase: f32,
    stop: bool,
    level: f32,
    takes: Option<Foley>,
    t: f32,
}

impl Line {
    /// `pieces` on the line; `seed` the cloth.
    pub(crate) fn new(fs: f32, pieces: usize, seed: u64, takes: Option<Foley>) -> Self {
        let mut rng = Noise::new(seed | 1);
        let size = (pieces as f32 / 4.0).clamp(0.6, 1.4);
        Self {
            fs,
            band: Biquad::bandpass(fs, rng.range(600.0, 900.0) / size.sqrt(), 0.7),
            snap_band: Biquad::bandpass(fs, 1_300.0, 0.9),
            rng,
            wind: 0.0,
            target: 0.3,
            flutter: 0.0,
            phase: 0.0,
            snap: 0.0,
            gust: 0.0,
            gust_phase: (seed % 1000) as f32 * 0.01,
            stop: false,
            level: 0.0,
            takes,
            t: 0.0,
        }
    }
}

impl Sound for Line {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let dt = 1.0 / self.fs;
        let n_takes = self.takes.as_mut().map_or(0, |f| f.fill(out));
        // Under a recorded flutter the synthesis keeps only a little body and the cracks.
        let body_gain = if self.takes.is_some() { 0.3 } else { 1.0 };
        if n_takes < out.len() {
            for o in &mut out[n_takes..] {
                *o = 0.0;
            }
            // A take ran out: the synthesis carries on alone.
            self.takes = None;
        }
        for o in out.iter_mut() {
            self.t += dt;
            self.wind += (self.target - self.wind) * 0.0002;
            self.level += if self.stop {
                -self.level * 0.00003
            } else {
                (1.0 - self.level) * 0.0004
            };
            // Gusts every few seconds lift the cloth.
            self.gust_phase += dt * 0.23;
            let g = (self.gust_phase * std::f32::consts::TAU).sin() * 0.5 + 0.5;
            self.gust = g * g * self.wind;
            let w = (0.25 * self.wind + 0.75 * self.gust).clamp(0.0, 1.0);
            // The cloth flutters faster in a stronger wind.
            self.phase += dt * (4.0 + 9.0 * w);
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                self.flutter = self.rng.range(0.4, 1.0);
                // Now and then it fills and cracks.
                if self.rng.chance(0.04 + 0.25 * w) {
                    self.snap = self.rng.range(0.5, 1.0) * w.max(0.2);
                }
            }
            self.flutter *= 1.0 - 18.0 * dt;
            self.snap *= 1.0 - 60.0 * dt;
            let noise = self.rng.uniform() * 2.0 - 1.0;
            let body = self.band.process(noise)
                * (0.15 + 0.85 * self.flutter)
                * (0.08 + 0.5 * w)
                * body_gain;
            let crack = self.snap_band.process(noise) * self.snap * 0.9;
            *o += (body + crack) * self.level * 0.6;
        }
        if self.stop && self.level < 0.001 {
            0
        } else {
            out.len()
        }
    }

    fn set_param(&mut self, name: &str, value: f32) {
        match name {
            "wind" => self.target = value.clamp(0.0, 1.0),
            "stop" if value > 0.5 => self.stop = true,
            _ => {}
        }
    }
}

/// What is being heard on wash day.
#[derive(Resource, Debug, Default)]
pub(crate) struct WashDay {
    /// A washer's stretch of washing playing.
    washing: Vec<(Entity, VoiceId)>,
    /// The lines out.
    lines: Vec<Hung>,
}

/// A line of washing out.
#[derive(Debug, Clone, Copy)]
struct Hung {
    washer: Entity,
    at: DVec3,
    pieces: usize,
    /// The voice when heard, when it began, and the wind it began in.
    voice: VoiceId,
    since: f64,
    wind: f32,
}

/// The recorded flapping for `wind` laid end to end for [`CHAIN_S`], or `None` without takes.
fn flapping(
    fs: f32,
    wind: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Option<Foley> {
    let mut f = Foley::new(fs, Noise::new(seed));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0xF1A9),
    };
    let (species, rms) = if wind > 0.55 {
        ("flap_hard", 0.05 + 0.04 * wind)
    } else {
        ("flap", 0.02 + 0.06 * wind)
    };
    let mut t = 0.0;
    while t < CHAIN_S {
        if !rec.take(&mut f, species, t, rms, 8.5) {
            return None;
        }
        // Each take is about 8 s; the next comes in under its tail.
        t += 7.0;
    }
    f.last(CHAIN_S);
    Some(f)
}

/// The wind on the line, 0..1, from the weather.
fn wind_of(weather: Option<&WeatherState>) -> f32 {
    weather.map_or(0.3, |w| {
        let v = w.wind.length();
        ((v / 12.0) * (1.0 + 0.5 * w.gustiness)).clamp(0.05, 1.0)
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn laundry_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    weather: Option<Res<WeatherState>>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    mut triggers: MessageReader<AnimationTrigger>,
    bodies: Query<(&AnimationParams, &GlobalTransform)>,
    places: Query<&GlobalTransform>,
    mut state: ResMut<WashDay>,
    shops: Option<Res<crate::shops::ShopFronts>>,
    trades: Option<Res<crate::trades::TradesOut>>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let state = &mut *state;
    if !audio.is_running() || !settings.laundry {
        stories.clear();
        triggers.clear();
        for (_, id) in state.washing.drain(..) {
            audio.stop(id, 0.3);
        }
        for l in state.lines.drain(..) {
            audio.stop(l.voice, 0.5);
        }
        return;
    }
    let listener = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let pos = |e: Entity| places.get(e).ok().map(|t| t.translation());
    let mut heard: Vec<(Wash, DVec3, f32, Option<Entity>)> = Vec::new();
    // Where each washer washes, for the stretches below.
    let mut at_water: Vec<(Entity, bool)> = Vec::new();
    for s in stories.read() {
        let Some(washer) = s.actor else { continue };
        match s.kind.as_str() {
            "wash" => at_water.push((washer, s.place == "water" || s.item == "water")),
            "washing_out" => {
                if let Some(p) = pos(washer) {
                    state.lines.retain(|l| l.washer != washer);
                    state.lines.push(Hung {
                        washer,
                        at: p,
                        pieces: s.amount.max(1.0) as usize,
                        voice: VoiceId::NONE,
                        since: 0.0,
                        wind: 0.0,
                    });
                }
            }
            "washing_in" => {
                state.lines.retain(|l| {
                    if l.washer == washer {
                        audio.set_param(l.voice, "stop", 1.0);
                    }
                    l.washer != washer
                });
            }
            _ => {}
        }
    }
    for t in triggers.read() {
        let w = match t.name.as_str() {
            "beat" => Wash::Beat,
            "hang" => Wash::Hang,
            // With wares out on a shop's board, or work out before the door, it takes those
            // in instead (`shops.rs`, `trades.rs`).
            "take_in"
                if !shops.as_ref().is_some_and(|s| s.has_wares(t.entity))
                    && !trades.as_ref().is_some_and(|c| c.is_out(t.entity)) =>
            {
                Wash::TakeIn
            }
            _ => continue,
        };
        let Some(p) = pos(t.entity) else { continue };
        let far = if w == Wash::Beat {
            BEAT_FAR_M
        } else {
            NEAR_M * 0.6
        };
        if p.distance(listener) <= far as f64 {
            heard.push((w, p + DVec3::Y * 0.6, far, Some(t.entity)));
        }
    }
    // Washers at it: a stretch of washing each while their hands are in the water.
    state.washing.retain(|(e, id)| {
        let going = bodies.get(*e).is_ok_and(|(a, t)| {
            a.get("wash") > 0.5 && t.translation().distance(listener) < NEAR_M as f64 + 5.0
        });
        if !going {
            audio.stop(*id, 0.4);
        }
        going && audio.is_playing(*id)
    });
    for (washer, water) in at_water {
        if state.washing.iter().any(|(e, _)| *e == washer) {
            continue;
        }
        let Ok((a, t)) = bodies.get(washer) else {
            continue;
        };
        let p = t.translation();
        if a.get("wash") > 0.5 && p.distance(listener) < NEAR_M as f64 {
            heard.push((
                Wash::Washing { water },
                p + DVec3::Y * 0.4,
                NEAR_M,
                Some(washer),
            ));
        }
    }
    for (w, at, far, who) in heard {
        let seed = audio.next_seed();
        let f = sound(w, fs, seed, &mut recordings, wait);
        let mut opts = PlayOptions::at(at)
            .range(1.0, far)
            .reverb(if w == Wash::Beat { 0.45 } else { 0.25 });
        if let Some(e) = who {
            opts = opts.follow(e);
        }
        let id = audio.play_boxed(Box::new(f), opts);
        if id.is_none() {
            continue;
        }
        if let (Wash::Washing { .. }, Some(e)) = (w, who) {
            state.washing.push((e, id));
        }
        cues.write(AudioCue {
            voice: id,
            position: Some(at),
            name: w.name().into(),
            loudness: if w == Wash::Beat { 0.5 } else { 0.25 },
        });
    }
    // The lines: the nearest few heard, flapping as the wind blows.
    let wind = wind_of(weather.as_deref());
    let now = time.elapsed_secs_f64();
    let mut order: Vec<usize> = (0..state.lines.len()).collect();
    order.sort_by(|a, b| {
        let d = |i: usize| state.lines[i].at.distance(listener);
        d(*a).total_cmp(&d(*b))
    });
    for (rank, i) in order.into_iter().enumerate() {
        let l = state.lines[i];
        let near = l.at.distance(listener) < LINE_M as f64 && rank < MOST_LINES;
        let playing = !l.voice.is_none() && audio.is_playing(l.voice);
        // A fresh line when none plays, when its recording is running out, or when the wind
        // has changed a lot since it began.
        let stale =
            playing && (now - l.since > (CHAIN_S - 2.0) as f64 || (wind - l.wind).abs() > 0.3);
        if near && (!playing || stale) {
            if stale {
                audio.set_param(l.voice, "stop", 1.0);
            }
            let seed = audio.next_seed();
            let takes = flapping(fs, wind, seed, &mut recordings, wait);
            let mut line = Line::new(fs, l.pieces, seed, takes);
            line.set_param("wind", wind);
            line.wind = wind;
            let new = audio.play_boxed(
                Box::new(line),
                PlayOptions::at(l.at + DVec3::Y * 1.6)
                    .range(1.5, LINE_M)
                    .reverb(0.2)
                    .fade_in(if stale { 1.5 } else { 1.0 }),
            );
            state.lines[i].voice = new;
            state.lines[i].since = now;
            state.lines[i].wind = wind;
            if !new.is_none() && !stale {
                cues.write(AudioCue {
                    voice: new,
                    position: Some(l.at),
                    name: "laundry.line".into(),
                    loudness: 0.15,
                });
            }
        } else if !near && !l.voice.is_none() {
            audio.set_param(l.voice, "stop", 1.0);
            state.lines[i].voice = VoiceId::NONE;
        } else if playing {
            audio.set_param(l.voice, "wind", wind);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(s: &mut dyn Sound, secs: f32) -> Vec<f32> {
        let mut out = vec![0.0; (48_000.0 * secs) as usize];
        let n = s.fill(&mut out);
        out.truncate(n);
        out
    }

    #[test]
    fn every_moment_is_audible_and_never_clips() {
        let mut rec = Recordings::default();
        for w in [
            Wash::Washing { water: true },
            Wash::Beat,
            Wash::Hang,
            Wash::TakeIn,
        ] {
            let x = render(&mut sound(w, 48_000.0, 5, &mut rec, false), 12.0);
            let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            let rms = (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
            assert!(peak < 0.95, "{w:?} peaks at {peak}");
            assert!(rms > 0.003, "{w:?} is inaudible: {rms}");
        }
    }

    #[test]
    fn a_line_flaps_harder_in_a_wind_and_stops_when_asked() {
        let level = |wind: f32| {
            let mut l = Line::new(48_000.0, 4, 3, None);
            l.set_param("wind", wind);
            l.wind = wind;
            let x = render(&mut l, 6.0);
            (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
        };
        let (calm, gale) = (level(0.1), level(0.9));
        assert!(gale > calm * 2.0, "{calm} vs {gale}");
        let mut l = Line::new(48_000.0, 4, 3, None);
        l.set_param("stop", 1.0);
        let mut out = vec![0.0; 48_000 * 30];
        assert!(
            l.fill(&mut out) == 0 || l.fill(&mut out) == 0,
            "a stopped line ends"
        );
    }
}
