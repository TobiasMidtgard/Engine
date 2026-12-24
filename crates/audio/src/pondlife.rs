//! Still water alive: the water module draws rings across a swamp's glassy water where marsh
//! gas bubbles up and bursts, and fewer, wider ones where a fish or a frog breaks the surface
//! (`water.wgsl`'s `swamp_rises`). Heard at the shallow still water round the listener (not
//! flowing, under [`SHALLOW_M`] deep, open to the sky):
//!
//! * **Marsh gas**: a bubble, or a little string of them, coming up from the mud and
//!   bursting, a hollow "blup" and the faint tick of the film breaking. Quiet: heard within
//!   [`GAS_M`].
//! * **A rise**: a fish taking something off the surface, a sharp kiss of a "tsip" and a
//!   ring of tiny drips; now and then a bigger one turning with a low "plop" and a splash.
//!   Heard within [`RISE_M`].
//!
//! As often as the water module's rings come (its cells, shares and periods: about four
//! bursts a minute for each 5 m² of water and three rises a minute for each 100 m²), for the
//! share of the ground round the listener that is such water; the faintest are left out
//! ([`GAS_HEARD`], [`RISES_HEARD`]). Rain hides them and a
//! wind ruffling the water stills them (the rings aren't drawn in the gusts either); ice
//! stops them.
//!
//! Recorded where the takes have loaded: each bubble of marsh gas is one of [`takes`]' single
//! bubbles (gas venting up through mud and water at a seep field, and a pool bubbling close
//! to), and a fish turning is `angling.rs`'s plop with the drips falling back after it. A
//! sip off the surface stays modelled.

use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::{Env, WeatherState};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Bubble, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound};

/// Water this shallow or shallower (m), and slower (m/s), is a swamp's or a pond's.
pub const SHALLOW_M: f32 = 4.0;
pub const STILL_MS: f32 = 0.2;
/// Marsh gas heard within this (m), a rise within this.
pub const GAS_M: f64 = 7.0;
pub const RISE_M: f64 = 20.0;
/// The water module's rings (`RISE_GAS_*`, `RISE_FISH_*`): cell (m), share of cells with a
/// source, mean time between rings (s).
const GAS_CELL_M: f32 = 2.5;
const GAS_SHARE: f32 = 0.45;
const GAS_EVERY_S: f32 = 5.5;
const FISH_CELL_M: f32 = 9.0;
const FISH_SHARE: f32 = 0.5;
const FISH_EVERY_S: f32 = 11.5;
/// Bursts a second for each m² of such water, and rises.
pub const GAS_PER_M2_S: f32 = GAS_SHARE / (GAS_CELL_M * GAS_CELL_M) / GAS_EVERY_S;
pub const RISES_PER_M2_S: f32 = FISH_SHARE / (FISH_CELL_M * FISH_CELL_M) / FISH_EVERY_S;
/// Of the bursts and the rises, so many are heard: the rest are a whisper under the near ones.
pub const GAS_HEARD: f32 = 0.4;
pub const RISES_HEARD: f32 = 0.7;
/// Rain over this (mm/h) hides them; wind over this (m/s) ruffles the water.
const RAIN_HIDES_MM_H: f32 = 1.0;
const WIND_STILLS_MS: f32 = 6.0;
/// The water is looked at again this often, s, at this many points.
const LOOK_EVERY_S: f64 = 2.0;
const LOOK_POINTS: usize = 48;

/// Recorded takes (`assets/audio/pondlife.json`): `marsh_gas`, one bubble of gas coming up
/// and bursting.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/pondlife.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/pondlife.json: {e}");
                Vec::new()
            })
    })
}

/// How loud a recorded bubble plays (RMS, a tenth of its peak), and a fish's plop.
pub const GAS_RMS: f32 = 0.014;
pub const PLOP_RMS: f32 = 0.025;

/// What comes up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rise {
    /// Marsh gas: `n` bubbles.
    Gas { n: u32 },
    /// A fish at the surface; `big`: one turning with a plop.
    Fish { big: bool },
}

impl Rise {
    pub fn cue(self) -> &'static str {
        match self {
            Rise::Gas { .. } => "pond.gas",
            Rise::Fish { .. } => "pond.rise",
        }
    }
}

/// A rise heard: bubbles ringing in the water, and the splash on top.
pub struct RiseSound {
    f: Foley,
    bubbles: Vec<Bubble>,
    len: u32,
    t: u32,
}

impl RiseSound {
    /// Modelled.
    pub fn new(fs: f32, what: Rise, seed: u64) -> Self {
        Self::make(fs, what, seed, None)
    }

    /// With recorded bubbles and plops where they have loaded (`wait`: offline, load them now).
    pub fn recorded(
        fs: f32,
        what: Rise,
        seed: u64,
        recordings: &mut Recordings,
        wait: bool,
    ) -> Self {
        let mut rec = Rec {
            recordings,
            wait,
            rng: Noise::new(seed ^ 0x6d61_7273),
        };
        Self::make(fs, what, seed, Some(&mut rec))
    }

    fn make(fs: f32, what: Rise, seed: u64, mut rec: Option<&mut Rec>) -> Self {
        let mut rng = Noise::new(seed | 1);
        let mut f = Foley::new(fs, Noise::new(seed ^ 0x504f_4e44));
        let mut bubbles = Vec::new();
        let secs = match what {
            Rise::Gas { n } => {
                // Up from the mud one after another, bursting: a hollow blup each, and the
                // film breaking with a tiny tick.
                let mut at = 0.0;
                for k in 0..n.max(1) {
                    let r = rng.range(0.004, 0.009) * if k == 0 { 1.0 } else { 0.8 };
                    let loud = if k == 0 { 1.0 } else { rng.range(0.5, 0.9) };
                    if let Some(rec) = rec.as_deref_mut()
                        && rec.take(&mut f, "marsh_gas", at, GAS_RMS * loud, 0.31)
                    {
                        at += rng.range(0.08, 0.3);
                        continue;
                    }
                    bubbles.push(Bubble::new(fs, r, rng.range(0.12, 0.2), 0.35, at));
                    f.strike(
                        at + 0.01,
                        0.0004,
                        rng.range(0.02, 0.04),
                        modes(fs, rng.range(3_000.0, 5_000.0), &[(1.0, 0.006, 1.0)]),
                    );
                    at += rng.range(0.08, 0.3);
                }
                at + 0.3
            }
            Rise::Fish { big } => {
                if big {
                    // A fish turning at the top: a low plop, the splash, drips falling back.
                    let plopped =
                        rec.is_some_and(|rec| rec.take(&mut f, "plop", 0.0, PLOP_RMS, 0.6));
                    if !plopped {
                        bubbles.push(Bubble::new(fs, rng.range(0.016, 0.026), 0.35, 0.6, 0.0));
                        let s =
                            f.burst(0.005, 0.18, Biquad::highpass(fs, 1_800.0, 0.7), 0.12, 0.004);
                        s.grains = 0.8;
                    }
                    for _ in 0..5 {
                        let at = rng.range(0.12, 0.45);
                        bubbles.push(Bubble::new(fs, rng.range(0.0015, 0.003), 0.06, 0.1, at));
                    }
                    0.8
                } else {
                    // A sip off the surface: a sharp kiss, a small bubble, a few drips.
                    let k = f.burst(0.0, 0.025, Biquad::bandpass(fs, 2_600.0, 1.2), 0.18, 0.002);
                    k.grains = 0.4;
                    bubbles.push(Bubble::new(fs, rng.range(0.003, 0.005), 0.18, 0.4, 0.005));
                    for _ in 0..3 {
                        let at = rng.range(0.06, 0.25);
                        bubbles.push(Bubble::new(fs, rng.range(0.0012, 0.0025), 0.05, 0.1, at));
                    }
                    0.5
                }
            }
        };
        f.last(secs);
        Self {
            f,
            bubbles,
            len: (secs * fs) as u32,
            t: 0,
        }
    }
}

impl Sound for RiseSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let n = self.f.fill(out);
        let left = self.len.saturating_sub(self.t).min(out.len() as u32) as usize;
        if left > n {
            out[n..left].fill(0.0);
        }
        let n = n.max(left);
        for o in out[..left].iter_mut() {
            for b in &mut self.bubbles {
                *o += b.process();
            }
        }
        self.t += left as u32;
        n
    }
}

/// Where the still shallow water is round the listener.
#[derive(Resource, Default)]
pub struct PondLife {
    /// Points on such water, each standing for as much of the ground round the listener.
    water: Vec<DVec3>,
    looked_at: f64,
    looked_from: DVec3,
    played: u64,
}

/// Bursts and rises at the still water near the listener.
#[allow(clippy::too_many_arguments)]
pub(crate) fn pond_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    env: Env,
    weather: Option<Res<WeatherState>>,
    mut state: ResMut<PondLife>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let st = &mut *state;
    if !audio.is_running() || !settings.water {
        st.water.clear();
        return;
    }
    let now = time.elapsed_secs_f64();
    let dt = time.delta_secs().clamp(0.0, 0.25);
    let ears = audio.listener_position();
    if now - st.looked_at >= LOOK_EVERY_S || ears.distance(st.looked_from) > 4.0 {
        st.looked_at = now;
        st.looked_from = ears;
        st.water.clear();
        // A sunflower spiral over the disc the rises are heard in.
        for k in 0..LOOK_POINTS {
            let r = RISE_M * ((k as f64 + 0.5) / LOOK_POINTS as f64).sqrt();
            let a = k as f64 * 2.399_963;
            let p = ears + DVec3::new(a.cos() * r, 0.0, a.sin() * r);
            let Some(w) = env.water(DVec3::new(p.x, p.y + 50.0, p.z)) else {
                continue;
            };
            if w.depth > 0.1 && w.depth < SHALLOW_M && w.velocity.length() < STILL_MS {
                st.water.push(DVec3::new(p.x, w.surface_height + 0.02, p.z));
            }
        }
    }
    if st.water.is_empty() {
        return;
    }
    if let Some(w) = weather.as_deref()
        && (w.precipitation_mm_h > RAIN_HIDES_MM_H
            || w.wind.length() > WIND_STILLS_MS
            || w.temperature_c < 0.0)
    {
        return;
    }
    st.played += 1;
    let mut rng = Noise::new(0x504f_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    // The spiral's points are spread evenly over the disc: each stands for as much water.
    let per_point = std::f32::consts::PI * (RISE_M * RISE_M) as f32 / LOOK_POINTS as f32;
    let area = |r: f64| st.water.iter().filter(|p| p.distance(ears) < r).count() as f32 * per_point;
    let gas = GAS_PER_M2_S * GAS_HEARD * area(GAS_M) * dt;
    let fish = RISES_PER_M2_S * RISES_HEARD * area(RISE_M) * dt;
    let mut moments: Vec<(Rise, f64)> = Vec::new();
    if rng.chance(gas) {
        let n = if rng.chance(0.3) {
            rng.range(2.0, 5.0) as u32
        } else {
            1
        };
        moments.push((Rise::Gas { n }, GAS_M));
    }
    if rng.chance(fish) {
        moments.push((
            Rise::Fish {
                big: rng.chance(0.25),
            },
            RISE_M,
        ));
    }
    let fs = audio.sample_rate();
    for (what, reach) in moments {
        // Somewhere on the water within its reach.
        let within: Vec<DVec3> = st
            .water
            .iter()
            .copied()
            .filter(|p| p.distance(ears) < reach)
            .collect();
        if within.is_empty() {
            continue;
        }
        let p = within[(rng.next_u32() as usize) % within.len()]
            + DVec3::new(
                rng.range(-1.0, 1.0) as f64,
                0.0,
                rng.range(-1.0, 1.0) as f64,
            );
        let seed = audio.next_seed();
        let wait = audio.is_offline();
        let sound = RiseSound::recorded(fs, what, seed, &mut recordings, wait);
        let id = audio.play(
            sound,
            PlayOptions::at(p)
                .range(1.0, reach as f32)
                .reverb(0.15)
                .outdoors(),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: what.cue().into(),
                loudness: 0.02,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    #[test]
    fn every_rise_is_short_and_quiet_the_gas_quietest() {
        let peak = |what| {
            let mut s = RiseSound::new(FS, what, 3);
            let mut out = vec![0.0; (2.0 * FS) as usize];
            let n = s.fill(&mut out);
            assert!(n < (1.5 * FS) as usize, "{what:?} {n}");
            out[..n].iter().fold(0.0f32, |p, v| p.max(v.abs()))
        };
        let gas = peak(Rise::Gas { n: 3 });
        let sip = peak(Rise::Fish { big: false });
        let turn = peak(Rise::Fish { big: true });
        assert!(gas > 0.02 && sip > 0.05 && turn > 0.1, "{gas} {sip} {turn}");
        assert!(turn < 0.99 && gas < turn, "{gas} {turn}");
    }

    #[test]
    fn as_often_as_the_water_draws_its_rings() {
        // About four bursts a minute for each 5 m² of water, three rises a minute per 100 m².
        let gas = GAS_PER_M2_S * 60.0 * 5.0;
        let rises = RISES_PER_M2_S * 60.0 * 100.0;
        assert!((3.0..5.0).contains(&gas), "{gas}");
        assert!((2.5..4.0).contains(&rises), "{rises}");
    }

    #[test]
    fn recorded_bubbles_are_single_short_and_quiet() {
        use std::path::PathBuf;
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let mut rec = Recordings::with_root(root);
        let cuts: Vec<_> = takes().iter().flat_map(|t| t.cuts.iter()).collect();
        assert!(cuts.len() >= 40, "{}", cuts.len());
        assert!(cuts.iter().all(|c| c.end - c.start < 0.4));
        // Several seeds, so the takes drawn (which change as recordings are added) are not all
        // the quiet ones.
        for (what, seed) in [
            Rise::Gas { n: 1 },
            Rise::Gas { n: 4 },
            Rise::Fish { big: true },
        ]
        .into_iter()
        .flat_map(|w| (0..12).map(move |s| (w, s)))
        {
            let mut s = RiseSound::recorded(FS, what, seed, &mut rec, true);
            let mut out = vec![0.0; (2.0 * FS) as usize];
            let n = s.fill(&mut out);
            assert!(n < (1.6 * FS) as usize, "{what:?} {n}");
            let peak = out[..n].iter().fold(0.0f32, |p, v| p.max(v.abs()));
            assert!(peak > 0.005 && peak < 0.9, "{what:?} {peak}");
        }
    }
}
