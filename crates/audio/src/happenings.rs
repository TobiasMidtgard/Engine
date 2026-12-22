//! Moments a city builder makes: a building going up, a road laid, a building pulled down, a
//! ship mooring, casting off, launched down the slipway. A game says so with a [`Happening`]
//! message and it is heard where it happened.
//!
//! * **Built**: timbers set down and hammered home, a last thump as it settles, dust; a bigger
//!   building takes longer and sounds heavier.
//! * **Paved**: gravel shovelled and stones knocked into place.
//! * **Demolished**: timber cracking, the walls coming down, rubble rattling, dust.
//! * **Moored**: the ship's bell, ropes thrown and hauled taut; a steamer's whistle.
//! * **Cast off**: a steamer's whistle (a liner's deep horn), or under sail the bell and canvas
//!   filling.
//! * **Launched**: the hull rumbling down the ways, the splash, the yard cheering.
//!
//! Real recordings play where there are takes (`assets/audio/happenings.json`: hammering,
//! mallets, beams dropped, gravel shovelled, stones tamped, steam whistles, a big splash; and
//! others' cracking timber, rubble, ropes, a hull bumping the quay, a foghorn and a cheering
//! crowd); the synthesis stays as the fallback.

use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;

use crate::animal_takes::TakeFile;
use crate::bells::{Bell, BellKind, BellSound, Ringing};
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::merry::CheerCrowd;
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound};

/// What happened.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Happen {
    /// A building put up, this wide (m).
    Built { size_m: f32 },
    /// A stretch of road laid.
    Paved,
    /// A building pulled down, this wide (m).
    Demolished { size_m: f32 },
    /// A ship moored at a quay.
    Moored { steam: bool, length_m: f32 },
    /// A ship casting off.
    CastOff { steam: bool, length_m: f32 },
    /// A ship launched from a yard.
    Launched { length_m: f32 },
}

/// Something happened at `at` (world position).
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct Happening {
    pub at: DVec3,
    pub what: Happen,
}

impl engine_world::FollowsWorldShift for Happening {
    fn follow(&mut self, s: &engine_world::WorldShift) {
        self.at = s.point(self.at);
    }
}

impl Happen {
    /// How far it is heard, m.
    pub fn reach_m(self) -> f32 {
        match self {
            Happen::Built { size_m } | Happen::Demolished { size_m } => 90.0 + 4.0 * size_m,
            Happen::Paved => 50.0,
            Happen::Moored { steam, .. } | Happen::CastOff { steam, .. } => {
                if steam {
                    900.0
                } else {
                    250.0
                }
            }
            Happen::Launched { .. } => 400.0,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Happen::Built { .. } => "happen.built",
            Happen::Paved => "happen.paved",
            Happen::Demolished { .. } => "happen.demolished",
            Happen::Moored { .. } => "happen.moored",
            Happen::CastOff { .. } => "happen.cast_off",
            Happen::Launched { .. } => "happen.launched",
        }
    }
}

/// Timber set down and hammered: `size_m` sets how long and how heavy.
pub(crate) fn built(fs: f32, size_m: f32, seed: u64, rec: &mut Rec) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0xB0117));
    let big = (size_m / 8.0).clamp(0.5, 3.0);
    // Recorded: beams thrown down, then hammers and mallets in turn, a run for each part.
    if rec.take(&mut f, "beam_drop", 0.0, 0.07 * big.sqrt(), 1.4) {
        let mut t = 1.0;
        for k in 0..(1.0 + big * 0.6) as usize {
            let kind = if k % 2 == 0 {
                "hammer_wood"
            } else {
                "mallet_timber"
            };
            if !rec.take(&mut f, kind, t, 0.05, 1.8) {
                rec.take(&mut f, "hammer_wood", t, 0.05, 1.8);
            }
            t += rng.range(1.5, 1.9);
        }
        // It settles, and the dust.
        f.strike(
            t,
            0.008,
            0.35,
            modes(fs, 70.0 / big.sqrt(), &[(1.0, 0.2, 1.0), (1.9, 0.12, 0.6)]),
        );
        f.burst(t, 0.9, Biquad::lowpass(fs, 1_200.0, 0.7), 0.1, 0.05);
        f.last(t + 1.0);
        return f;
    }
    // Beams laid down.
    let beams = (2.0 + big * 1.5) as usize;
    let mut t = 0.0;
    for _ in 0..beams {
        let hz = rng.range(90.0, 140.0) / big.sqrt();
        f.strike(
            t,
            0.004,
            rng.range(0.25, 0.4),
            modes(
                fs,
                hz,
                &[(1.0, 0.18, 1.0), (2.4, 0.1, 0.6), (5.1, 0.05, 0.4)],
            ),
        );
        t += rng.range(0.18, 0.35);
    }
    // Hammered home: mallets and nails in a quick run.
    let blows = (4.0 + big * 3.0) as usize;
    for k in 0..blows {
        let nail = rng.chance(0.5);
        let hz = if nail {
            rng.range(1_800.0, 2_600.0)
        } else {
            rng.range(380.0, 520.0)
        };
        // A nail rings as it goes in; a mallet knocks.
        let (t60, loud, contact) = if nail {
            (0.2, 1.0, 0.0002)
        } else {
            (0.1, 1.2, 0.0008)
        };
        f.strike(
            t + k as f32 * rng.range(0.13, 0.2),
            contact,
            loud * rng.range(0.8, 1.0),
            modes(fs, hz, &[(1.0, t60, 1.0), (2.7, t60 * 0.6, 0.5)]),
        );
    }
    t += blows as f32 * 0.17 + 0.1;
    // It settles, and the dust.
    f.strike(
        t,
        0.008,
        0.45,
        modes(fs, 70.0 / big.sqrt(), &[(1.0, 0.2, 1.0), (1.9, 0.12, 0.6)]),
    );
    f.burst(t, 0.9, Biquad::lowpass(fs, 1_200.0, 0.7), 0.12, 0.05);
    f.last(t + 1.0);
    f
}

/// Gravel shovelled and stones knocked into a road.
pub(crate) fn paved(fs: f32, seed: u64, rec: &mut Rec) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x9A7E));
    if rec.take(&mut f, "shovel_gravel", 0.0, 0.06, 1.2) {
        if !rec.take(&mut f, "stone_tamp", 1.1, 0.06, 1.4) {
            rec.take(&mut f, "stone_hard", 1.1, 0.05, 0.8);
        }
        f.last(2.6);
        return f;
    }
    let s = f.burst(0.0, 0.35, Biquad::bandpass(fs, 1_800.0, 0.6), 0.3, 0.2);
    s.grains = 0.35;
    for k in 0..3 {
        let hz = rng.range(700.0, 1_200.0);
        f.strike(
            0.4 + k as f32 * 0.16,
            0.0008,
            0.4,
            modes(fs, hz, &[(1.0, 0.04, 1.0), (2.2, 0.03, 0.5)]),
        );
    }
    // Stones tamped down.
    for k in 0..2 {
        f.strike(
            0.95 + k as f32 * 0.3,
            0.004,
            0.6,
            modes(
                fs,
                rng.range(180.0, 260.0),
                &[(1.0, 0.06, 1.0), (2.3, 0.04, 0.5)],
            ),
        );
    }
    f.last(1.8);
    f
}

/// Timber cracking, walls falling, rubble and dust.
pub(crate) fn demolished(fs: f32, size_m: f32, seed: u64, rec: &mut Rec) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0xDE70));
    let big = (size_m / 8.0).clamp(0.5, 3.0);
    // Recorded timber giving and rubble coming down, over the synthesised weight of the walls.
    let cracked = rec.take(&mut f, "wood_crack", 0.0, 0.07, 0.8);
    let poured = rec.take(&mut f, "rubble_collapse", 0.3, 0.08 * big.sqrt(), 3.0);
    if cracked || poured {
        f.synth = 0.55;
    }
    // A beam gives: a crack and its splintering.
    let c = f.burst(0.0, 0.25, Biquad::bandpass(fs, 2_500.0, 0.7), 0.5, 0.01);
    c.grains = 0.6;
    f.squeal(
        0.05,
        30,
        120.0,
        0.15,
        modes(
            fs,
            rng.range(300.0, 500.0),
            &[(1.0, 0.05, 1.0), (2.3, 0.03, 0.5)],
        ),
    );
    // The walls come down: heavy thumps and a rumble.
    let falls = (3.0 + 2.0 * big) as usize;
    for k in 0..falls {
        let at = 0.3 + k as f32 * rng.range(0.08, 0.2);
        f.strike(
            at,
            0.01,
            rng.range(0.6, 1.0),
            modes(
                fs,
                rng.range(55.0, 90.0) / big.sqrt(),
                &[(1.0, 0.25, 1.0), (2.1, 0.15, 0.5), (3.7, 0.08, 0.3)],
            ),
        );
    }
    let r = f.burst(
        0.3,
        1.2 * big.sqrt(),
        Biquad::lowpass(fs, 300.0, 0.7),
        0.5,
        0.1,
    );
    r.grains = 0.1;
    // Rubble rattling down, and the dust.
    let d = f.burst(0.6, 1.5, Biquad::bandpass(fs, 1_400.0, 0.8), 0.25, 0.1);
    d.grains = 0.45;
    f.burst(0.8, 2.0, Biquad::lowpass(fs, 900.0, 0.7), 0.1, 0.3);
    f.last(3.0);
    f
}

/// A steam whistle: a chime of three pipes (a big ship's deep horn: one low, rich note).
pub struct Whistle {
    fs: f32,
    t: f32,
    len: f32,
    pipes: Vec<(f32, f32)>,
    rng: Noise,
    breath: Biquad,
    deep: bool,
    blasts: Vec<(f32, f32)>,
}

impl Whistle {
    /// `blasts`: (start s, length s) of each blast.
    pub fn new(fs: f32, length_m: f32, blasts: &[(f32, f32)], seed: u64) -> Self {
        let mut rng = Noise::new(seed | 1);
        let deep = length_m >= 70.0;
        let root = if deep {
            rng.range(95.0, 125.0)
        } else {
            rng.range(260.0, 340.0) * (40.0 / length_m.max(10.0)).sqrt().clamp(0.7, 1.3)
        };
        // A chime whistle's pipes sound a chord; a horn is one note.
        let notes: &[f32] = if deep { &[1.0] } else { &[1.0, 1.25, 1.5] };
        let pipes = notes.iter().map(|r| (root * r, rng.uniform())).collect();
        let len = blasts.iter().map(|b| b.0 + b.1).fold(0.0, f32::max) + 1.2;
        Self {
            fs,
            t: 0.0,
            len,
            pipes,
            breath: Biquad::bandpass(fs, root * 2.0, 1.5),
            rng,
            deep,
            blasts: blasts.to_vec(),
        }
    }
}

impl Sound for Whistle {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let dt = 1.0 / self.fs;
        for (i, o) in out.iter_mut().enumerate() {
            if self.t >= self.len {
                return i;
            }
            // The blast's envelope: steam takes a moment to come up to pitch and to die.
            let mut env: f32 = 0.0;
            let mut into: f32 = 1.0;
            for &(s, l) in &self.blasts {
                if self.t >= s {
                    let a = ((self.t - s) / 0.15).min(1.0);
                    let r = if self.t > s + l {
                        (1.0 - (self.t - s - l) / 0.35).max(0.0)
                    } else {
                        1.0
                    };
                    if a * r > env {
                        env = a * r;
                        into = a;
                    }
                }
            }
            let mut y = 0.0;
            // Pitch rises into the note as the steam comes up.
            let bend = 0.94 + 0.06 * into;
            for (hz, ph) in &mut self.pipes {
                *ph = (*ph + *hz * bend * dt).fract();
                let x = *ph * std::f32::consts::TAU;
                y += if self.deep {
                    // A diaphone's buzz: rich in harmonics.
                    let s = x.sin();
                    s + 0.6 * (2.0 * x).sin()
                        + 0.45 * (3.0 * x).sin()
                        + 0.3 * (4.0 * x).sin()
                        + 0.2 * (5.0 * x).sin()
                } else {
                    x.sin() + 0.25 * (2.0 * x).sin() + 0.1 * (3.0 * x).sin()
                };
            }
            y /= self.pipes.len() as f32;
            let breath = self.breath.process(self.rng.white()) * 0.5;
            *o = (y * 0.35 + breath * 0.25) * env;
            self.t += dt;
        }
        out.len()
    }
}

/// Ropes thrown down on a quay and hauled taut.
pub(crate) fn ropes(fs: f32, at: f32, seed: u64, rec: &mut Rec) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x2093));
    // Recorded: the line thrown and hauled, the hull nudging the quay.
    if rec.take(&mut f, "rope_handle", at, 0.03, 0.6) {
        rec.take(&mut f, "rope_handle", at + 0.7, 0.025, 0.6);
        rec.take(&mut f, "hull_knock", at + 1.2, 0.04, 0.45);
        f.last(at + 2.0);
        return f;
    }
    // A coil thrown down: a slap and a slither.
    let s = f.burst(at, 0.25, Biquad::bandpass(fs, 900.0, 0.8), 0.35, 0.05);
    s.grains = 0.3;
    // Hauled taut round a bollard: a creak.
    f.squeal(
        at + rng.range(0.6, 1.0),
        40,
        rng.range(60.0, 110.0),
        0.12,
        modes(
            fs,
            rng.range(600.0, 900.0),
            &[(1.0, 0.04, 1.0), (2.4, 0.03, 0.5)],
        ),
    );
    f.last(at + 2.0);
    f
}

/// The hull rumbling down the ways, the splash.
pub(crate) fn launch(fs: f32, length_m: f32, seed: u64, rec: &mut Rec) -> Foley {
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x1A0C));
    let big = (length_m / 30.0).clamp(0.5, 3.0);
    let splashed = rec.take(&mut f, "splash_big", 2.5, 0.14 * big.sqrt(), 3.5);
    let r = f.burst(
        0.0,
        2.5,
        Biquad::lowpass(fs, 220.0 / big.sqrt(), 0.8),
        0.8,
        0.5,
    );
    r.grains = 0.15;
    f.squeal(
        0.2,
        200,
        80.0,
        0.06,
        modes(
            fs,
            180.0 / big.sqrt(),
            &[(1.0, 0.08, 1.0), (2.6, 0.05, 0.4)],
        ),
    );
    // The splash: a heavy body of water thrown up and falling back (its weight under a
    // recorded one).
    f.burst(2.5, 0.6, Biquad::lowpass(fs, 500.0, 0.7), 1.0, 0.05);
    if !splashed {
        let s = f.burst(2.55, 1.8, Biquad::bandpass(fs, 1_500.0, 0.6), 0.6, 0.05);
        s.grains = 0.25;
        f.burst(3.0, 2.5, Biquad::highpass(fs, 2_500.0, 0.7), 0.15, 0.2);
    }
    f.last(6.0);
    f
}

/// A steamer's blast `secs` long: a recorded steam whistle (a big ship's foghorn-deep horn)
/// where there is a take, else the synthesised one.
fn whistle(fs: f32, length_m: f32, secs: f32, seed: u64, rec: &mut Rec) -> Box<dyn Sound> {
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5748));
    let (kind, rms) = if length_m >= 70.0 {
        ("foghorn", 0.12)
    } else {
        ("steam_whistle", 0.1)
    };
    if rec.take(&mut f, kind, 0.0, rms, secs + 0.6) {
        f.last(secs + 1.2);
        return Box::new(f);
    }
    Box::new(Whistle::new(fs, length_m, &[(0.0, secs)], seed))
}

/// Recorded takes (`assets/audio/happenings.json`): `hammer_wood`, `mallet_timber`,
/// `beam_drop`, `shovel_gravel`, `stone_tamp`, `steam_whistle` and `splash_big`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/happenings.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/happenings.json: {e}");
                Vec::new()
            })
    })
}

/// Everything that happened, heard where it did.
pub(crate) fn happening_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut events: MessageReader<Happening>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let enabled = audio.is_running() && settings.happenings;
    let wait = audio.is_offline();
    let listener = audio.listener_position();
    let fs = audio.sample_rate();
    for h in events.read() {
        if !enabled || h.at.distance(listener) > h.what.reach_m() as f64 {
            continue;
        }
        let at = h.at;
        let reach = h.what.reach_m();
        let mut sounds: Vec<(Box<dyn Sound>, f32, f32)> = Vec::new();
        let seed = audio.next_seed();
        let mut rec = Rec {
            recordings: &mut recordings,
            wait,
            rng: Noise::new(seed ^ 0x4841_5050),
        };
        let ship_bell = |seed: u64| {
            BellSound::new(
                fs,
                Bell {
                    kind: BellKind::Ship,
                    mass_kg: 12.0,
                    hours: false,
                },
                Ringing::Toll(2),
                seed,
            )
        };
        match h.what {
            Happen::Built { size_m } => {
                sounds.push((Box::new(built(fs, size_m, seed, &mut rec)), 0.0, 14.0))
            }
            Happen::Paved => sounds.push((Box::new(paved(fs, seed, &mut rec)), 0.0, 10.0)),
            Happen::Demolished { size_m } => {
                sounds.push((Box::new(demolished(fs, size_m, seed, &mut rec)), 0.0, 14.0))
            }
            Happen::Moored { steam, length_m } => {
                sounds.push((Box::new(ship_bell(seed)), 0.0, 10.0));
                sounds.push((Box::new(ropes(fs, 0.8, seed ^ 3, &mut rec)), 0.0, 6.0));
                if steam {
                    sounds.push((whistle(fs, length_m, 0.9, seed ^ 5, &mut rec), 0.3, 30.0));
                }
            }
            Happen::CastOff { steam, length_m } => {
                if steam {
                    // One long blast: leaving the berth.
                    sounds.push((whistle(fs, length_m, 2.6, seed ^ 5, &mut rec), 0.0, 30.0));
                } else {
                    sounds.push((Box::new(ship_bell(seed)), 0.0, 10.0));
                    sounds.push((Box::new(ropes(fs, 0.0, seed ^ 3, &mut rec)), 0.5, 6.0));
                }
            }
            Happen::Launched { length_m } => {
                sounds.push((Box::new(launch(fs, length_m, seed, &mut rec)), 0.0, 16.0));
                let mut cheer = Foley::new(fs, Noise::new(seed ^ 9));
                if rec.take(&mut cheer, "crowd_cheer", 0.0, 0.25, 3.6) {
                    cheer.last(3.8);
                    sounds.push((Box::new(cheer), 2.6, 6.0));
                } else {
                    let mut crowd = CheerCrowd::new(fs, seed ^ 7);
                    crowd.set_param("people", 8.0);
                    crowd.set_param("excite", 0.9);
                    crowd.set_param("down", 1.0);
                    sounds.push((Box::new(Ending::new(crowd, fs, 6.0)), 2.6, 6.0));
                }
            }
        }
        for (k, (sound, delay, near)) in sounds.into_iter().enumerate() {
            let mut opts = PlayOptions::at(at).range(near, reach).reverb(0.2);
            opts.delay_secs = delay;
            let id = audio.play_boxed(sound, opts);
            if k == 0 && !id.is_none() {
                cues.write(AudioCue {
                    voice: id,
                    position: Some(at),
                    name: h.what.name().into(),
                    loudness: 0.5,
                });
            }
        }
    }
}

/// A sound told to end after `secs` (it fades out over its own ending).
struct Ending<S: Sound> {
    inner: S,
    left: u32,
    told: bool,
}

impl<S: Sound> Ending<S> {
    fn new(inner: S, fs: f32, secs: f32) -> Self {
        Self {
            inner,
            left: (secs * fs) as u32,
            told: false,
        }
    }
}

impl<S: Sound> Sound for Ending<S> {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let n = out.len() as u32;
        if !self.told && self.left <= n {
            self.inner.set_param("end", 1.0);
            self.told = true;
        }
        self.left = self.left.saturating_sub(n);
        self.inner.fill(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn render(s: &mut dyn Sound, secs: f32) -> Vec<f32> {
        let mut out = vec![0.0; (secs * FS) as usize];
        let n = s.fill(&mut out);
        out.truncate(n);
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    fn built_plain(size_m: f32, seed: u64) -> Foley {
        let mut recordings = Recordings::default();
        let mut rec = Rec {
            recordings: &mut recordings,
            wait: false,
            rng: Noise::new(seed),
        };
        built(FS, size_m, seed, &mut rec)
    }

    #[test]
    fn each_moment_sounds_and_ends() {
        let mut recordings = Recordings::default();
        let mut rec = Rec {
            recordings: &mut recordings,
            wait: false,
            rng: Noise::new(1),
        };
        let cases: Vec<(&str, Box<dyn Sound>)> = vec![
            ("built", Box::new(built(FS, 10.0, 1, &mut rec))),
            ("paved", Box::new(paved(FS, 2, &mut rec))),
            ("demolished", Box::new(demolished(FS, 12.0, 3, &mut rec))),
            ("ropes", Box::new(ropes(FS, 0.0, 4, &mut rec))),
            ("launch", Box::new(launch(FS, 40.0, 5, &mut rec))),
            (
                "whistle",
                Box::new(Whistle::new(FS, 40.0, &[(0.0, 1.0)], 6)),
            ),
            ("horn", Box::new(Whistle::new(FS, 120.0, &[(0.0, 2.0)], 7))),
        ];
        for (name, mut s) in cases {
            let x = render(s.as_mut(), 12.0);
            assert!(x.len() < (11.0 * FS) as usize, "{name} ends: {}", x.len());
            let r = rms(&x);
            assert!(r > 0.003 && r < 0.5, "{name} rms {r}");
            assert!(x.iter().all(|v| v.is_finite()));
        }
        // A bigger building takes longer to put up.
        assert!(
            render(&mut built_plain(24.0, 1), 12.0).len()
                > render(&mut built_plain(6.0, 1), 12.0).len()
        );
    }
}
