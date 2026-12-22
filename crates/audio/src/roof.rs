//! Rain heard from under a roof, and water running off it.
//!
//! * [`RoofRainSound`]: indoors (or on a porch) the rain is the roof drumming above you.
//!   Tens of thousands of drops a second land on a house's roof, so most of it is a dense
//!   patter shaped by what the roof is made of: thatch soaks it up into a soft hush, planks
//!   and shingles drum with their own low resonances, tiles and slate tick, a tin roof rings.
//!   Over it the few drops right above you land as single taps. The level falls off with the
//!   roof's height above your ears and swells and eases with the gusts.
//! * [`RunoffSound`]: the water pouring off the eaves at a door or window, splashing into
//!   the puddle under it: a trickle in a shower, a stream in a downpour.

use crate::animal_takes::TakeFile;
use crate::belongings::{Bed, Held};
use crate::dsp::{Biquad, Bubble, Noise, Resonator, pan_gains};
use crate::mixer::Sound;
use crate::recordings::Recordings;

/// Recorded takes (`assets/audio/rain.json`): rain around you (`rain_soft` on leaves and grass,
/// `rain_hard` on stone, `rain_water` on ponds and puddles), rain heard under a roof
/// (`roof_thatch`, `roof_wood`, `roof_tile`, `roof_metal`) and `eaves_runoff`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: std::sync::OnceLock<Vec<TakeFile>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/rain.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/rain.json: {e}");
                Vec::new()
            })
    })
}

/// A recorded bed heard by two ears: each plays its own takes, so it is wide, not a mono
/// middle.
pub(crate) struct StereoBed {
    ears: [Bed; 2],
    scratch: [Vec<f32>; 2],
}

impl StereoBed {
    pub(crate) fn new(fs: f32, takes: Held, fade: f32, seed: u64) -> Self {
        Self {
            ears: [
                Bed::new(fs, takes.clone(), fade, seed ^ 0x4c45_4654),
                Bed::new(fs, takes, fade, seed ^ 0x5249_4748),
            ],
            scratch: [Vec::new(), Vec::new()],
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.ears[0].is_empty()
    }

    /// Add the bed into interleaved stereo `out` at `gain`.
    pub(crate) fn fill(&mut self, out: &mut [f32], gain: f32) {
        let frames = out.len() / 2;
        for (bed, buf) in self.ears.iter_mut().zip(&mut self.scratch) {
            buf.clear();
            buf.resize(frames, 0.0);
            bed.fill(buf, gain);
        }
        if gain <= 1e-5 {
            return;
        }
        for f in 0..frames {
            out[f * 2] += self.scratch[0][f];
            out[f * 2 + 1] += self.scratch[1][f];
        }
    }
}

/// The recorded rain under a roof of `kind`, as many takes as have loaded.
pub(crate) fn roof_takes(recordings: &mut Recordings, wait: bool, kind: RoofKind) -> Held {
    Held::gather(recordings, wait, kind.species())
}

/// The recorded water off the eaves, as many takes as have loaded.
pub(crate) fn runoff_takes(recordings: &mut Recordings, wait: bool) -> Held {
    Held::gather(recordings, wait, "eaves_runoff")
}

/// The modelled patter and the roof's modes under a recorded roof.
const UNDER_RECORDED: f32 = 0.35;
/// The single drops overhead under a recorded roof.
const TAPS_UNDER_RECORDED: f32 = 0.8;
/// The recorded runoff at RMS 1 for a full flow.
const RUNOFF_GAIN: f32 = 0.06;

/// What a roof is made of, as rain on it sounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoofKind {
    /// Reed or straw: a soft hush, no ring.
    Thatch,
    /// Planks or wooden shingles: a drumming patter with a low, woody body.
    Wood,
    /// Clay tiles, slate, stone: bright ticking with a hollow knock.
    Tile,
    /// Tin or copper: loud pinging over a sheet's low rumble.
    Metal,
}

impl RoofKind {
    pub const ALL: [RoofKind; 4] = [
        RoofKind::Thatch,
        RoofKind::Wood,
        RoofKind::Tile,
        RoofKind::Metal,
    ];

    /// The `roof` parameter's value for this kind.
    pub fn index(self) -> f32 {
        self as usize as f32
    }

    fn from_index(v: f32) -> Self {
        Self::ALL[(v.round().max(0.0) as usize).min(3)]
    }

    /// The recorded rain's species under this roof.
    pub fn species(self) -> &'static str {
        match self {
            RoofKind::Thatch => "roof_thatch",
            RoofKind::Wood => "roof_wood",
            RoofKind::Tile => "roof_tile",
            RoofKind::Metal => "roof_metal",
        }
    }

    /// The recorded roof at RMS 1 for the modelled roof's level: a tin roof rings out over
    /// the room, thatch hushes it.
    fn recorded_gain(self) -> f32 {
        match self {
            RoofKind::Thatch => 0.25,
            RoofKind::Wood => 0.28,
            RoofKind::Tile => 0.4,
            RoofKind::Metal => 0.65,
        }
    }

    fn material(self) -> &'static Material {
        &MATERIALS[self as usize]
    }
}

/// How a roof material shapes the rain.
struct Material {
    /// The dense patter: band (high-pass, low-pass), level.
    bed_band: (f32, f32),
    bed: f32,
    /// The roof's own resonances the patter drives: (Hz, Q), and how loud.
    modes: &'static [(f32, f32)],
    modes_gain: f32,
    /// Single drops: burst length (s), its filter's band (Hz), resonance (Hz range, T60 s),
    /// how many of the drop rate land close enough to hear alone, and how loud.
    tap_len: (f32, f32),
    tap_band: (f32, f32),
    tap_ring: (f32, f32, f32),
    tap_rate: f32,
    tap: f32,
}

const MATERIALS: [Material; 4] = [
    // Thatch: the reeds swallow the drops; a low hush with soft thuds.
    Material {
        bed_band: (90.0, 900.0),
        bed: 1.0,
        modes: &[(140.0, 1.5), (260.0, 1.5)],
        modes_gain: 0.25,
        tap_len: (0.002, 0.006),
        tap_band: (200.0, 500.0),
        tap_ring: (0.0, 0.0, 0.0),
        tap_rate: 0.25,
        tap: 0.35,
    },
    // Planks and shingles: the boards drum.
    Material {
        bed_band: (140.0, 3_500.0),
        bed: 0.6,
        modes: &[(185.0, 5.0), (290.0, 6.0), (430.0, 6.0), (640.0, 5.0)],
        modes_gain: 0.9,
        tap_len: (0.0003, 0.0011),
        tap_band: (900.0, 3_200.0),
        tap_ring: (220.0, 720.0, 0.035),
        tap_rate: 1.0,
        tap: 1.5,
    },
    // Tiles and slate: dry ticks over hollow knocks.
    Material {
        bed_band: (450.0, 6_500.0),
        bed: 0.8,
        modes: &[(950.0, 7.0), (1_450.0, 8.0), (2_300.0, 8.0)],
        modes_gain: 0.5,
        tap_len: (0.00015, 0.0004),
        tap_band: (1_600.0, 6_000.0),
        tap_ring: (1_700.0, 4_000.0, 0.012),
        tap_rate: 1.0,
        tap: 1.1,
    },
    // Tin: the sheet rumbles low and every drop pings.
    Material {
        bed_band: (250.0, 9_000.0),
        bed: 0.95,
        modes: &[(95.0, 9.0), (165.0, 10.0), (1_250.0, 14.0), (2_650.0, 16.0)],
        modes_gain: 0.8,
        tap_len: (0.0001, 0.0003),
        tap_band: (2_000.0, 9_000.0),
        tap_ring: (1_500.0, 5_200.0, 0.18),
        tap_rate: 1.3,
        tap: 1.0,
    },
];

/// Single drops ringing at once.
const MAX_TAPS: usize = 32;

#[derive(Clone, Copy)]
struct Tap {
    /// Samples before it lands (a hailstone's bounce).
    wait: u32,
    left: u32,
    len: u32,
    amp: f32,
    filter: Biquad,
    ring: Resonator,
    /// The ring's gain: a burst of `len` samples drives it ~√len harder than one impulse.
    ring_gain: f32,
    gl: f32,
    gr: f32,
}

/// Rain on the roof over the listener. Parameters: `intensity` (mm/h), `roof` (a
/// [`RoofKind::index`]), `height` (m from the ears up to the roof), `hail` (1 when it is hail:
/// fewer, much harder hits that bounce and rattle, over less of a wash).
pub struct RoofRainSound {
    fs: f32,
    rng: Noise,
    kind: RoofKind,
    intensity: f32,
    target: f32,
    near: f32,
    near_target: f32,
    bed_hp: [Biquad; 2],
    bed_lp: [Biquad; 2],
    modes: Vec<[Biquad; 2]>,
    /// Gusts: control-rate noise smoothed twice (one value per 64 samples).
    gust: [f32; 2],
    sway: f32,
    taps: Vec<Tap>,
    t: u32,
    hail: f32,
    hail_target: f32,
    /// The recorded roof under the modelled one, if any of its takes have loaded.
    bed: Option<Box<StereoBed>>,
}

impl RoofRainSound {
    pub fn new(fs: f32, kind: RoofKind, seed: u64) -> Self {
        let m = kind.material();
        Self {
            fs,
            rng: Noise::new(seed),
            kind,
            intensity: 0.0,
            target: 0.0,
            near: 1.0,
            near_target: 1.0,
            bed_hp: [Biquad::highpass(fs, m.bed_band.0, 0.7); 2],
            bed_lp: [Biquad::lowpass(fs, m.bed_band.1, 0.7); 2],
            // The two ears hear the roof's modes slightly apart, so it isn't a mono hum.
            modes: m
                .modes
                .iter()
                .map(|&(f, q)| {
                    [
                        Biquad::bandpass(fs, f, q),
                        Biquad::bandpass(fs, f * 1.04, q),
                    ]
                })
                .collect(),
            gust: [0.0; 2],
            sway: 1.0,
            taps: Vec::with_capacity(MAX_TAPS),
            t: 0,
            hail: 0.0,
            hail_target: 0.0,
            bed: None,
        }
    }

    /// The roof's recorded rain under the modelled drumming, if there are takes.
    pub(crate) fn with_bed(mut self, takes: Held, seed: u64) -> Self {
        if !takes.is_empty() {
            self.bed = Some(Box::new(StereoBed::new(self.fs, takes, 1.5, seed)));
        }
        self
    }

    /// Whether a recorded roof plays under the modelled one.
    pub fn is_recorded(&self) -> bool {
        self.bed.as_ref().is_some_and(|b| !b.is_empty())
    }

    pub fn kind(&self) -> RoofKind {
        self.kind
    }

    /// How loud the roof is from `height` m below it: 1 at 3 m.
    pub fn height_gain(height: f32) -> f32 {
        (3.0 / height.clamp(1.2, 30.0)).powf(0.8)
    }

    /// Drops close enough overhead to be heard alone, per second, at `mm_h`.
    pub fn tap_rate(mm_h: f32) -> f32 {
        40.0 * mm_h.max(0.0).powf(0.7)
    }

    fn spawn_tap(&mut self) {
        let fs = self.fs;
        let m = self.kind.material();
        let rng = &mut self.rng;
        // Most land a little way off; a few right over your head.
        let close = rng.uniform().powi(3);
        let hail = self.hail;
        let amp = (0.015 + 0.12 * close) * rng.range(0.5, 1.0) * m.tap * (1.0 + 2.5 * hail);
        let (gl, gr) = pan_gains(rng.range(-0.9, 0.9));
        let len = (rng.range(m.tap_len.0, m.tap_len.1) * fs * (1.0 + 1.5 * hail)).max(1.0) as u32;
        let band = rng.range(m.tap_band.0, m.tap_band.1);
        let ring = if m.tap_ring.2 > 0.0 {
            Resonator::new(
                fs,
                rng.range(m.tap_ring.0, m.tap_ring.1),
                m.tap_ring.2 * rng.range(0.6, 1.4),
            )
        } else {
            Resonator::default()
        };
        let tap = Tap {
            wait: 0,
            left: len,
            len,
            amp,
            filter: Biquad::bandpass(fs, band, 0.9),
            ring,
            ring_gain: 0.7 / (len as f32).sqrt(),
            gl,
            gr,
        };
        let mut all = vec![tap];
        // A hailstone hops on the roof once or twice before it rolls off.
        if hail > 0.5 && self.kind != RoofKind::Thatch {
            let mut at = 0.0;
            let mut gap = rng.range(0.05, 0.12);
            let mut a = amp;
            for _ in 0..1 + (rng.uniform() * 1.6) as u32 {
                at += gap;
                gap *= 0.6;
                a *= rng.range(0.3, 0.45);
                all.push(Tap {
                    wait: (at * fs) as u32,
                    amp: a,
                    ..tap
                });
            }
        }
        for tap in all {
            if self.taps.len() < MAX_TAPS {
                self.taps.push(tap);
            } else if let Some(slot) = self
                .taps
                .iter_mut()
                .find(|t| t.wait == 0 && t.left == 0 && t.ring.quiet())
            {
                *slot = tap;
            }
        }
    }
}

impl Sound for RoofRainSound {
    fn channels(&self) -> usize {
        2
    }

    fn set_param(&mut self, name: &str, value: f32) {
        match name {
            "intensity" => self.target = value.max(0.0),
            "height" => self.near_target = Self::height_gain(value),
            "hail" => self.hail_target = value.clamp(0.0, 1.0),
            "roof" => {
                let kind = RoofKind::from_index(value);
                if kind != self.kind {
                    // A new roof: rebuild its filters, keep the rain.
                    let mut s = Self::new(self.fs, kind, self.rng.next_u32() as u64);
                    s.intensity = self.intensity;
                    s.target = self.target;
                    s.near = self.near;
                    s.near_target = self.near_target;
                    s.hail = self.hail;
                    s.hail_target = self.hail_target;
                    *self = s;
                }
            }
            _ => {}
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let frames = out.len() / 2;
        let fs = self.fs;
        let m = self.kind.material();
        let mut level = 0.0;
        let mut rate = 0.0;
        let (under, taps_under) = if self.is_recorded() {
            (UNDER_RECORDED, TAPS_UNDER_RECORDED)
        } else {
            (1.0, 1.0)
        };
        for f in 0..frames {
            if self.t.is_multiple_of(64) {
                let k = 1.0 - (-64.0 / (0.6 * fs)).exp();
                self.intensity += (self.target - self.intensity) * k;
                self.near += (self.near_target - self.near) * k;
                self.hail += (self.hail_target - self.hail) * k;
                let i = self.intensity;
                // A roof gathers far more rain than falls around you: it's loud early on and
                // saturates in a downpour.
                level = 0.034 * (i / 6.0).powf(0.45).min(2.5) * self.near;
                if i < 0.02 {
                    level = 0.0;
                }
                rate = Self::tap_rate(i) * m.tap_rate * (1.0 - 0.6 * self.hail);
                // Hail is fewer, harder stones: less of a wash between the hits.
                level *= 1.0 - 0.45 * self.hail;
                // Gusts drive the rain at the roof in waves (~0.4 Hz).
                let g = 1.0 - (-64.0 * std::f32::consts::TAU * 0.4 / fs).exp();
                self.gust[0] += (self.rng.white() * 1.7 - self.gust[0]) * g;
                self.gust[1] += (self.gust[0] - self.gust[1]) * g;
                self.sway = (1.0 + 2.0 * self.gust[1]).clamp(0.6, 1.4);
            }
            self.t = self.t.wrapping_add(1);
            let lvl = level * self.sway;
            if self.rng.uniform() * fs < rate {
                self.spawn_tap();
            }
            let mut lr = [0.0f32; 2];
            for (c, v) in lr.iter_mut().enumerate() {
                // The modes are driven by drops of their own: fed the bed's noise, their sum
                // with it would cancel into a notch where the phases cross.
                let n = self.rng.white();
                let drive = self.rng.white();
                let mut body = 0.0;
                for mode in &mut self.modes {
                    body += mode[c].process(drive);
                }
                let bed = self.bed_lp[c].process(self.bed_hp[c].process(n));
                *v = (bed * m.bed + body * m.modes_gain) * lvl * under;
            }
            for t in &mut self.taps {
                if t.wait > 0 {
                    t.wait -= 1;
                    continue;
                }
                let mut x = 0.0;
                if t.left > 0 {
                    x = self.rng.white() * t.amp * (t.left as f32 / t.len as f32);
                    t.left -= 1;
                }
                let y = t.filter.process(x) + t.ring.process(x) * t.ring_gain;
                let y = y * self.near * taps_under;
                lr[0] += y * t.gl;
                lr[1] += y * t.gr;
            }
            out[f * 2] = lr[0];
            out[f * 2 + 1] = lr[1];
        }
        if let Some(bed) = &mut self.bed {
            // The recording follows the modelled roof's level, gusts and all.
            bed.fill(
                &mut out[..frames * 2],
                level * self.sway * self.kind.recorded_gain(),
            );
        }
        frames
    }
}

/// Water pouring off the eaves into a puddle below. Parameter: `flow` (the rain's mm/h on the
/// roof above). Mono, placed where it lands.
pub struct RunoffSound {
    fs: f32,
    rng: Noise,
    flow: f32,
    target: f32,
    stream: Biquad,
    stream_hp: Biquad,
    bubbles: Vec<Bubble>,
    splash: Biquad,
    splash_left: u32,
    splash_amp: f32,
    t: u32,
    /// Recorded water off the eaves under the modelled drips, if any takes have loaded.
    bed: Option<Box<Bed>>,
    scratch: Vec<f32>,
}

impl RunoffSound {
    pub fn new(fs: f32, seed: u64) -> Self {
        Self {
            fs,
            rng: Noise::new(seed),
            flow: 0.0,
            target: 0.0,
            stream: Biquad::bandpass(fs, 900.0, 0.6),
            stream_hp: Biquad::highpass(fs, 250.0, 0.7),
            bubbles: Vec::with_capacity(24),
            splash: Biquad::bandpass(fs, 1_800.0, 0.8),
            splash_left: 0,
            splash_amp: 0.0,
            t: 0,
            bed: None,
            scratch: Vec::new(),
        }
    }

    /// Recorded water off the eaves under the modelled drips, if there are takes.
    pub(crate) fn with_bed(mut self, takes: Held, seed: u64) -> Self {
        if !takes.is_empty() {
            self.bed = Some(Box::new(Bed::new(self.fs, takes, 1.2, seed)));
        }
        self
    }

    /// Whether recorded runoff plays under the modelled drips.
    pub fn is_recorded(&self) -> bool {
        self.bed.as_ref().is_some_and(|b| !b.is_empty())
    }

    /// The recorded runoff's level at `mm_h` of rain on the roof.
    pub fn recorded_level(mm_h: f32) -> f32 {
        if mm_h < 0.2 {
            0.0
        } else {
            RUNOFF_GAIN * (mm_h / 8.0).powf(0.6).min(1.6)
        }
    }

    /// Drips and gulps a second at `mm_h` of rain.
    pub fn drip_rate(mm_h: f32) -> f32 {
        if mm_h < 0.05 {
            0.0
        } else {
            (3.0 + 14.0 * mm_h.powf(0.6)).min(160.0)
        }
    }
}

impl Sound for RunoffSound {
    fn set_param(&mut self, name: &str, value: f32) {
        if name == "flow" {
            self.target = value.max(0.0);
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        let mut rate = 0.0;
        let mut pour = 0.0;
        let under = if self.is_recorded() { 0.5 } else { 1.0 };
        for o in out.iter_mut() {
            if self.t.is_multiple_of(64) {
                let k = 1.0 - (-64.0 / (1.0 * fs)).exp();
                self.flow += (self.target - self.flow) * k;
                rate = Self::drip_rate(self.flow);
                // Above a few mm/h the drips run together into a pouring stream.
                pour = 0.05 * ((self.flow - 2.0) / 20.0).clamp(0.0, 1.0);
            }
            self.t = self.t.wrapping_add(1);
            if self.rng.uniform() * fs < rate {
                // A drop or a gulp of water into the puddle: a splash, often a bubble.
                self.splash_left = (self.rng.range(0.0005, 0.002) * fs) as u32;
                self.splash_amp = self.rng.range(0.03, 0.12);
                if self.rng.chance(0.55) {
                    let r = self.rng.range(0.0012, 0.004);
                    let b = Bubble::new(fs, r, self.splash_amp * 0.8, 0.12, 0.0);
                    if self.bubbles.len() < 24 {
                        self.bubbles.push(b);
                    } else if let Some(slot) = self.bubbles.iter_mut().find(|b| b.done()) {
                        *slot = b;
                    }
                }
            }
            let mut x = 0.0;
            if self.splash_left > 0 {
                x = self.rng.white() * self.splash_amp;
                self.splash_left -= 1;
            }
            let mut y = self.splash.process(x);
            for b in &mut self.bubbles {
                if !b.done() {
                    y += b.process();
                }
            }
            if pour > 0.0 {
                let n = self.rng.white();
                y += self.stream.process(self.stream_hp.process(n)) * pour;
            }
            *o = y * under;
        }
        if let Some(bed) = &mut self.bed {
            self.scratch.clear();
            self.scratch.resize(out.len(), 0.0);
            bed.fill(&mut self.scratch, Self::recorded_level(self.flow));
            for (o, v) in out.iter_mut().zip(&self.scratch) {
                *o += v;
            }
        }
        out.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn render(s: &mut dyn Sound, secs: f32) -> Vec<f32> {
        let mut out = vec![0.0; (secs * FS) as usize * s.channels()];
        s.fill(&mut out);
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn rain_has_recordings_for_every_ground_and_roof_and_plays_without_them() {
        for species in [
            "rain_soft",
            "rain_hard",
            "rain_water",
            "roof_thatch",
            "roof_wood",
            "roof_tile",
            "roof_metal",
            "eaves_runoff",
        ] {
            let cuts: Vec<_> = takes()
                .iter()
                .filter(|t| t.species == species)
                .flat_map(|t| t.cuts.iter())
                .collect();
            assert!(cuts.len() >= 6, "{species}: {} cuts", cuts.len());
            // A bed drops a take not longer than two of its crossfades (2 s at most here).
            assert!(cuts.iter().all(|c| c.end - c.start > 6.0), "{species}");
            assert!(takes().iter().all(|t| t.file.starts_with("audio/")));
        }
        // With nothing loaded the roofs and the eaves are their modelled selves.
        let mut recordings = Recordings::default();
        for kind in RoofKind::ALL {
            let held = roof_takes(&mut recordings, false, kind);
            let mut s = RoofRainSound::new(FS, kind, 3).with_bed(held, 3);
            assert!(!s.is_recorded());
            s.set_param("intensity", 6.0);
            assert!(rms(&render(&mut s, 2.0)) > 1e-3, "{kind:?}");
        }
        let mut s = RunoffSound::new(FS, 4).with_bed(runoff_takes(&mut recordings, false), 4);
        assert!(!s.is_recorded());
        s.set_param("flow", 8.0);
        assert!(rms(&render(&mut s, 2.0)) > 1e-4);
        assert_eq!(RunoffSound::recorded_level(0.0), 0.0);
        assert!(RunoffSound::recorded_level(20.0) > RunoffSound::recorded_level(4.0));
    }

    /// Share of the left ear's energy above 2 kHz (a crude brightness) of a stereo render.
    fn bright(x: &[f32]) -> f32 {
        let mut hp = Biquad::highpass(FS, 2_000.0, 0.7);
        let left = || x.iter().step_by(2);
        let hi: f32 = left().map(|v| hp.process(*v).powi(2)).sum();
        hi / left().map(|v| v * v).sum::<f32>().max(1e-12)
    }

    fn roof(kind: RoofKind, mm_h: f32, height: f32) -> Vec<f32> {
        let mut s = RoofRainSound::new(FS, kind, 7);
        s.set_param("intensity", mm_h);
        s.set_param("height", height);
        render(&mut s, 3.0); // settle
        render(&mut s, 3.0)
    }

    #[test]
    fn the_roof_drums_louder_in_harder_rain_and_from_closer() {
        let light = rms(&roof(RoofKind::Wood, 1.0, 3.0));
        let heavy = rms(&roof(RoofKind::Wood, 20.0, 3.0));
        let high = rms(&roof(RoofKind::Wood, 20.0, 9.0));
        assert!(heavy > light * 1.8, "{light} {heavy}");
        assert!(high < heavy * 0.6, "{high} {heavy}");
        let x = roof(RoofKind::Metal, 50.0, 2.0);
        let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(
            peak < 0.9,
            "a downpour on tin stays out of clipping: {peak}"
        );
        let mut dry = RoofRainSound::new(FS, RoofKind::Tile, 1);
        assert!(rms(&render(&mut dry, 1.0)) < 1e-5, "no rain, no sound");
    }

    #[test]
    fn each_roof_sounds_like_what_it_is_made_of() {
        let x: Vec<(RoofKind, f32, f32)> = RoofKind::ALL
            .iter()
            .map(|&k| {
                let x = roof(k, 6.0, 3.0);
                (k, rms(&x), bright(&x))
            })
            .collect();
        println!("{x:?}");
        let get = |k: RoofKind| x.iter().find(|v| v.0 == k).copied().unwrap();
        let (thatch, wood, tile, metal) = (
            get(RoofKind::Thatch),
            get(RoofKind::Wood),
            get(RoofKind::Tile),
            get(RoofKind::Metal),
        );
        assert!(
            thatch.1 < wood.1 && thatch.1 < metal.1,
            "thatch is the quietest"
        );
        assert!(
            thatch.2 < wood.2 && wood.2 < tile.2,
            "thatch dull, tiles bright"
        );
        assert!(metal.2 > wood.2, "tin rings brighter than planks");
    }

    #[test]
    fn runoff_trickles_then_pours() {
        let level = |mm_h: f32| {
            let mut s = RunoffSound::new(FS, 3);
            s.set_param("flow", mm_h);
            render(&mut s, 3.0);
            rms(&render(&mut s, 3.0))
        };
        let (none, shower, downpour) = (level(0.0), level(2.0), level(25.0));
        assert!(none < 1e-5);
        assert!(downpour > shower * 1.5, "{shower} {downpour}");
    }
}
