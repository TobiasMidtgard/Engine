//! Hail, sleet and snowstorms around the listener.
//!
//! * [`HailSound`]: hailstones are fewer than raindrops but hard and heavy, and they bounce.
//!   On stone and wood each lands with a sharp icy click and skitters on in two or three
//!   smaller hops; on grass and soil a dull thud in the leaves; in water a deep plunk; on
//!   metal a loud ping. Under the near stones, the far ones fill the air with a dry crackle
//!   (dense ticks, not a hiss like rain), swelling to a roar in a heavy squall.
//! * [`SnowSound`]: falling snow is nearly silent (the mixer muffles the world under it); but
//!   in a wind it is driven against everything, and a blizzard hisses and rattles like blown
//!   sand, gust by gust. In still air a heavy fall ticks faintly on your clothes.
//! * [`Bed`]: a recording looped without a seam (two passes half a loop apart), for the
//!   recorded hail and blizzard under the synthesis.
//!
//! Sleet is rain with the `slush` parameter ([`crate::ambience::RainSound`]); hail on the
//! roof over you is the roof's rain with `hail` ([`crate::roof::RoofRainSound`]).

use crate::dsp::{Biquad, Bubble, Noise, Resonator, pan_gains};
use crate::mixer::Sound;
use crate::recordings::Recording;
use crate::stream::{OggStream, Resampled};

/// Stones ringing at once.
const MAX_STONES: usize = 96;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Lands {
    Soft,
    Hard,
    Water,
    Metal,
}

#[derive(Clone, Copy)]
struct Stone {
    /// Samples before it lands (a bounce comes after the stone it is).
    wait: u32,
    left: u32,
    len: u32,
    amp: f32,
    lands: Lands,
    filter: Biquad,
    res: Resonator,
    res_gain: f32,
    bubble: Bubble,
    gl: f32,
    gr: f32,
}

impl Stone {
    fn done(&self) -> bool {
        self.wait == 0 && self.left == 0 && self.res.quiet() && self.bubble.done()
    }
}

/// Hail around the listener. Parameters: `intensity` (mm/h), and what it falls on as
/// fractions: `soft` (vegetation, soil), `hard` (stone, wood), `water`, `metal`.
pub struct HailSound {
    fs: f32,
    rng: Noise,
    intensity: f32,
    target: f32,
    mix: [f32; 4],
    mix_target: [f32; 4],
    crackle: [Biquad; 2],
    crackle_lp: [Biquad; 2],
    roar: [Biquad; 2],
    stones: Vec<Stone>,
}

impl HailSound {
    pub fn new(fs: f32, seed: u64) -> Self {
        Self {
            fs,
            rng: Noise::new(seed | 1),
            intensity: 0.0,
            target: 0.0,
            mix: [1.0, 0.0, 0.0, 0.0],
            mix_target: [1.0, 0.0, 0.0, 0.0],
            crackle: [
                Biquad::highpass(fs, 1_800.0, 0.7),
                Biquad::highpass(fs, 2_000.0, 0.7),
            ],
            crackle_lp: [Biquad::lowpass(fs, 9_000.0, 0.7); 2],
            roar: [Biquad::bandpass(fs, 700.0, 0.6); 2],
            stones: Vec::with_capacity(MAX_STONES),
        }
    }

    /// Stones heard landing alone per second at `mm_h` (10 mm/h of hail ≈ 170).
    pub fn stone_rate(mm_h: f32) -> f32 {
        30.0 * mm_h.max(0.0).powf(0.75)
    }

    fn push(&mut self, s: Stone) {
        if self.stones.len() < MAX_STONES {
            self.stones.push(s);
        } else if let Some(slot) = self.stones.iter_mut().find(|x| x.done()) {
            *slot = s;
        }
    }

    fn spawn_stone(&mut self) {
        let fs = self.fs;
        let total: f32 = self.mix.iter().sum::<f32>().max(1e-3);
        let mut pick = self.rng.uniform() * total;
        let mut lands = Lands::Soft;
        for (i, k) in [Lands::Soft, Lands::Hard, Lands::Water, Lands::Metal]
            .into_iter()
            .enumerate()
        {
            if pick < self.mix[i] {
                lands = k;
                break;
            }
            pick -= self.mix[i];
        }
        let rng = &mut self.rng;
        // Most land a way off; a few at your feet.
        let near = rng.uniform().powi(3);
        let amp = (0.03 + 0.35 * near) * rng.range(0.5, 1.0);
        let (gl, gr) = pan_gains(rng.range(-1.0, 1.0));
        let mut all = vec![Self::stone(fs, rng, lands, amp, 0, gl, gr)];
        // Hard ground throws it up again, two or three times, lower and quicker each hop.
        let hops = match lands {
            Lands::Hard => 1 + (rng.uniform() * 2.5) as u32,
            Lands::Metal => 1 + (rng.uniform() * 1.5) as u32,
            Lands::Soft if rng.chance(0.25) => 1,
            _ => 0,
        };
        let mut at = 0.0;
        let mut gap = rng.range(0.06, 0.14);
        let mut a = amp;
        for _ in 0..hops {
            at += gap;
            gap *= rng.range(0.45, 0.7);
            a *= rng.range(0.3, 0.5);
            all.push(Self::stone(fs, rng, lands, a, (at * fs) as u32, gl, gr));
        }
        for s in all {
            self.push(s);
        }
    }

    fn stone(
        fs: f32,
        rng: &mut Noise,
        lands: Lands,
        amp: f32,
        wait: u32,
        gl: f32,
        gr: f32,
    ) -> Stone {
        let mut s = Stone {
            wait,
            left: 1,
            len: 1,
            amp,
            lands,
            filter: Biquad::default(),
            res: Resonator::default(),
            res_gain: 0.0,
            bubble: Bubble::new(fs, 0.002, 0.0, 0.0, 0.0),
            gl,
            gr,
        };
        match lands {
            Lands::Hard => {
                // Ice on stone: a hard click with a glassy tink in it.
                s.len = (rng.range(0.0002, 0.0006) * fs) as u32;
                s.filter = Biquad::bandpass(fs, rng.range(3_000.0, 7_000.0), 0.9);
                s.res = Resonator::new(fs, rng.range(4_500.0, 8_500.0), rng.range(0.006, 0.014));
                s.res_gain = 0.5;
                s.amp *= 1.6;
            }
            Lands::Soft => {
                // A thud in the grass, the blades ticking.
                s.len = (rng.range(0.002, 0.005) * fs) as u32;
                s.filter = Biquad::bandpass(fs, rng.range(350.0, 900.0), 0.8);
                s.res = Resonator::new(fs, rng.range(2_500.0, 4_000.0), 0.004);
                s.res_gain = 0.25;
                s.amp *= 1.3;
            }
            Lands::Water => {
                // A stone is bigger than a drop: a deeper plunk.
                s.len = (0.0006 * fs) as u32;
                s.filter = Biquad::bandpass(fs, 1_400.0, 0.8);
                let r = rng.range(0.0025, 0.005);
                s.bubble = Bubble::new(fs, r, amp * 0.8, 0.12, 0.0);
                s.amp *= 0.6;
            }
            Lands::Metal => {
                s.len = (rng.range(0.0002, 0.0004) * fs) as u32;
                s.filter = Biquad::highpass(fs, 2_500.0, 0.7);
                s.res = Resonator::new(fs, rng.range(1_500.0, 5_500.0), rng.range(0.12, 0.35));
                s.res_gain = 0.6;
                s.amp *= 1.2;
            }
        }
        s.len = s.len.max(1);
        s.left = s.len;
        s
    }
}

impl Sound for HailSound {
    fn channels(&self) -> usize {
        2
    }

    fn set_param(&mut self, name: &str, value: f32) {
        match name {
            "intensity" => self.target = value.max(0.0),
            "soft" => self.mix_target[0] = value.max(0.0),
            "hard" => self.mix_target[1] = value.max(0.0),
            "water" => self.mix_target[2] = value.max(0.0),
            "metal" => self.mix_target[3] = value.max(0.0),
            _ => {}
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let frames = out.len() / 2;
        let fs = self.fs;
        for f in 0..frames {
            if f % 64 == 0 {
                let k = 1.0 - (-64.0 / (0.5 * fs)).exp();
                self.intensity += (self.target - self.intensity) * k;
                for i in 0..4 {
                    self.mix[i] += (self.mix_target[i] - self.mix[i]) * k;
                }
            }
            let i = self.intensity;
            if self.rng.uniform() * fs < Self::stone_rate(i) {
                self.spawn_stone();
            }
            // The far stones: a crackle (dense, uneven ticks), and a roar in a squall.
            let tick_p = (1_500.0 * (i / 10.0).powf(0.6)).min(6_000.0) / fs;
            let crackle = 0.12 * (i / 10.0).powf(0.35).min(1.8);
            let roar = 0.05 * ((i - 8.0) / 30.0).clamp(0.0, 1.0);
            let mut lr = [0.0f32; 2];
            for (c, v) in lr.iter_mut().enumerate() {
                let tick = if self.rng.uniform() < tick_p {
                    self.rng.white() * 3.0
                } else {
                    0.0
                };
                let x = self.crackle_lp[c]
                    .process(self.crackle[c].process(tick + 0.15 * self.rng.white()));
                *v = x * crackle + self.roar[c].process(self.rng.white()) * roar;
            }
            for s in &mut self.stones {
                if s.wait > 0 {
                    s.wait -= 1;
                    continue;
                }
                let mut x = 0.0;
                if s.left > 0 {
                    x = self.rng.white() * s.amp * (s.left as f32 / s.len as f32);
                    s.left -= 1;
                }
                let y = match s.lands {
                    Lands::Water => s.filter.process(x) + s.bubble.process(),
                    _ => s.filter.process(x) + s.res.process(x) * s.res_gain,
                };
                lr[0] += y * s.gl;
                lr[1] += y * s.gr;
            }
            out[f * 2] = lr[0];
            out[f * 2 + 1] = lr[1];
        }
        frames
    }
}

/// Snow around the listener. Parameters: `snow` (mm/h of melt water), `wind` (m/s of air past
/// the ears).
pub struct SnowSound {
    fs: f32,
    rng: Noise,
    snow: f32,
    snow_target: f32,
    wind: f32,
    wind_target: f32,
    hiss_hp: [Biquad; 2],
    hiss_lp: [Biquad; 2],
    /// Gusts (slow) and the grains' flutter (fast), control-rate smoothed noise.
    gust: [f32; 2],
    flutter: [f32; 2],
    grains: [Biquad; 2],
    flakes: [Biquad; 2],
}

impl SnowSound {
    pub fn new(fs: f32, seed: u64) -> Self {
        Self {
            fs,
            rng: Noise::new(seed | 1),
            snow: 0.0,
            snow_target: 0.0,
            wind: 0.0,
            wind_target: 0.0,
            hiss_hp: [Biquad::highpass(fs, 1_400.0, 0.7); 2],
            hiss_lp: [Biquad::lowpass(fs, 8_500.0, 0.7); 2],
            gust: [0.0; 2],
            flutter: [0.0; 2],
            grains: [
                Biquad::bandpass(fs, 6_000.0, 1.2),
                Biquad::bandpass(fs, 6_600.0, 1.2),
            ],
            flakes: [Biquad::bandpass(fs, 2_600.0, 1.0); 2],
        }
    }

    /// How hard the snow is driven: 0 in still air, 1 in a full blizzard (~18 m/s).
    pub fn drive(snow_mm_h: f32, wind: f32) -> f32 {
        let s = (snow_mm_h / 2.0).sqrt().min(1.5);
        let w = ((wind - 3.0) / 15.0).clamp(0.0, 1.2);
        s * w * w
    }
}

impl Sound for SnowSound {
    fn channels(&self) -> usize {
        2
    }

    fn set_param(&mut self, name: &str, value: f32) {
        match name {
            "snow" => self.snow_target = value.max(0.0),
            "wind" => self.wind_target = value.max(0.0),
            _ => {}
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let frames = out.len() / 2;
        let fs = self.fs;
        let mut drive = 0.0;
        let mut flake_p = 0.0;
        let mut flake_amp = 0.0;
        let mut gain = [0.0f32; 2];
        for f in 0..frames {
            if f % 64 == 0 {
                let k = 1.0 - (-64.0 / (0.8 * fs)).exp();
                self.snow += (self.snow_target - self.snow) * k;
                self.wind += (self.wind_target - self.wind) * k;
                drive = Self::drive(self.snow, self.wind);
                // Gusts ~0.25 Hz, the grains' flutter ~12 Hz; the ears a little apart.
                let g = 1.0 - (-64.0 * std::f32::consts::TAU * 0.25 / fs).exp();
                let q = 1.0 - (-64.0 * std::f32::consts::TAU * 12.0 / fs).exp();
                for (c, gain) in gain.iter_mut().enumerate() {
                    self.gust[c] += (self.rng.white() * 2.2 - self.gust[c]) * g;
                    self.flutter[c] += (self.rng.white() - self.flutter[c]) * q;
                    let sway = (1.0 + 1.6 * self.gust[c]).clamp(0.25, 2.0);
                    *gain = sway * (0.65 + 0.7 * self.flutter[c].abs().min(0.5));
                }
                // In calm air a heavy fall ticks on your hood and shoulders.
                let calm = (1.0 - self.wind / 6.0).clamp(0.0, 1.0);
                flake_p = 25.0 * self.snow.min(6.0) * calm / fs;
                flake_amp = 0.02;
            }
            let mut lr = [0.0f32; 2];
            for (c, v) in lr.iter_mut().enumerate() {
                let n = self.rng.white();
                let hiss = self.hiss_lp[c].process(self.hiss_hp[c].process(n)) * 0.16 * drive;
                // Grains striking you: sparse sharp ticks, many in a gust.
                let p = 900.0 * drive * gain[c] / fs;
                let g = if self.rng.uniform() < p {
                    self.rng.white() * 0.5
                } else {
                    0.0
                };
                let grain = self.grains[c].process(g);
                let flake = if self.rng.uniform() < flake_p {
                    self.rng.white() * flake_amp
                } else {
                    0.0
                };
                *v = hiss * gain[c] + grain + self.flakes[c].process(flake);
            }
            out[f * 2] = lr[0];
            out[f * 2 + 1] = lr[1];
        }
        frames
    }
}

/// A stretch of a recording looped without a seam, stereo. Parameter: `level` (the RMS to
/// play it at; it glides there over a second).
pub struct Bed {
    a: Resampled<OggStream>,
    b: Resampled<OggStream>,
    ch: usize,
    len: f32,
    phase: f32,
    norm: f32,
    gain: f32,
    target: f32,
    k: f32,
    bufs: [Vec<f32>; 2],
}

impl Bed {
    /// The stretch `from`..`to` s of `rec` (its RMS there `rms`), starting `seed`'s way in.
    pub fn new(rec: &Recording, from: f32, to: f32, rms: f32, fs: f32, seed: u64) -> Option<Self> {
        let span = (to - from).max(1.0);
        let phase = (seed % 997) as f32 / 997.0;
        let open = |at: f32| -> Option<Resampled<OggStream>> {
            let st = OggStream::new(rec.bytes.clone())
                .ok()?
                .looping(from, from + span)
                .starting_at(from + at.fract() * span);
            Some(Resampled::new(st, rec.rate as f32, fs))
        };
        let a = open(phase)?;
        let ch = a.channels().max(1);
        Some(Self {
            a,
            b: open(phase + 0.5)?,
            ch,
            len: span * fs,
            phase,
            norm: 1.0 / rms.max(1e-4),
            gain: 0.0,
            target: 0.0,
            k: 1.0 - (-1.0 / fs).exp(),
            bufs: [Vec::new(), Vec::new()],
        })
    }
}

impl Sound for Bed {
    fn channels(&self) -> usize {
        2
    }

    fn set_param(&mut self, name: &str, value: f32) {
        if name == "level" {
            self.target = value.max(0.0) * self.norm;
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let frames = out.len() / 2;
        let ch = self.ch;
        for (buf, s) in self.bufs.iter_mut().zip([&mut self.a, &mut self.b]) {
            buf.resize(frames * ch, 0.0);
            let got = s.fill(buf);
            buf[got * ch..].fill(0.0);
        }
        let step = 1.0 / self.len.max(1.0);
        for f in 0..frames {
            self.gain += (self.target - self.gain) * self.k;
            let w = (self.phase * std::f32::consts::PI).sin();
            let v = (self.phase * std::f32::consts::PI).cos().abs();
            for c in 0..2 {
                let i = f * ch + c.min(ch - 1);
                out[f * 2 + c] = (self.bufs[0][i] * w + self.bufs[1][i] * v) * self.gain;
            }
            self.phase = (self.phase + step).fract();
        }
        frames
    }
}

/// A stretch of a recording to loop as a bed: its path under the asset root, the span (s)
/// and its RMS there.
pub struct BedStretch {
    pub path: &'static str,
    pub from: f32,
    pub to: f32,
    pub rms: f32,
}

/// Hail in the open (on grass, soil and paving).
pub const HAIL_BEDS: &[BedStretch] = &[
    BedStretch {
        path: "fetched/audio/foley/weather/eleonora_diana_hail_ground_274093.ogg",
        from: 5.0,
        to: 85.0,
        rms: 0.1371,
    },
    BedStretch {
        path: "fetched/audio/foley/weather/urkki69_hail_ground_822760.ogg",
        from: 0.0,
        to: 60.0,
        rms: 0.0613,
    },
];
/// Hail on a tin roof, heard under it.
pub const METAL_HAIL_BEDS: &[BedStretch] = &[
    BedStretch {
        path: "fetched/audio/foley/weather/klankbeeld_hail_roof_347003.ogg",
        from: 70.0,
        to: 135.0,
        rms: 0.0657,
    },
    BedStretch {
        path: "fetched/audio/foley/weather/flyingmarmot_hail_metal_609901.ogg",
        from: 0.0,
        to: 60.0,
        rms: 0.0092,
    },
];
/// Hail on a tiled, slated or wooden roof, heard under it.
pub const ROOF_HAIL_BEDS: &[BedStretch] = &[
    BedStretch {
        path: "fetched/audio/foley/weather/sadiquecat_hail_roof_730271.ogg",
        from: 115.0,
        to: 205.0,
        rms: 0.0990,
    },
    BedStretch {
        path: "fetched/audio/foley/weather/joly1_hail_roof_81452.ogg",
        from: 20.0,
        to: 55.0,
        rms: 0.0727,
    },
];
/// A blizzard: wind-driven snow.
pub const BLIZZARD_BEDS: &[BedStretch] = &[
    BedStretch {
        path: "fetched/audio/foley/weather/martypinso_blizzard_22606.ogg",
        from: 0.0,
        to: 205.0,
        rms: 0.0547,
    },
    BedStretch {
        path: "fetched/audio/foley/weather/ylearkisto_blizzard_243348.ogg",
        from: 5.0,
        to: 130.0,
        rms: 0.1286,
    },
];
/// Sleet: wet snow and ice pellets ticking down together.
pub const SLEET_BEDS: &[BedStretch] = &[BedStretch {
    path: "fetched/audio/foley/weather/joshuarlyon_sleet_558415.ogg",
    from: 60.0,
    to: 200.0,
    rms: 0.0210,
}];

/// The recorded hail's level under the synthesis at `mm_h`.
pub fn hail_bed_level(mm_h: f32) -> f32 {
    if mm_h < 0.05 {
        return 0.0;
    }
    0.03 * (mm_h / 10.0).powf(0.5).min(1.8)
}

/// The recorded sleet's level under the synthesis at `mm_h`.
pub fn sleet_bed_level(mm_h: f32) -> f32 {
    if mm_h < 0.05 {
        return 0.0;
    }
    0.02 * (mm_h / 5.0).powf(0.5).min(1.6)
}

/// The recorded blizzard's level at a [`SnowSound::drive`].
pub fn blizzard_bed_level(drive: f32) -> f32 {
    0.045 * drive.min(1.3)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(s: &mut impl Sound, secs: f32) -> Vec<f32> {
        let mut out = vec![0.0; (48_000.0 * secs) as usize * 2];
        s.fill(&mut out);
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    /// Spikiness: peak over RMS.
    fn crest(x: &[f32]) -> f32 {
        x.iter().fold(0.0f32, |m, v| m.max(v.abs())) / rms(x).max(1e-9)
    }

    #[test]
    fn hail_is_spikier_than_rain_and_grows_with_the_fall() {
        let fs = 48_000.0;
        let mut hail = HailSound::new(fs, 3);
        hail.set_param("intensity", 10.0);
        hail.set_param("hard", 1.0);
        hail.set_param("soft", 0.0);
        let mut rain = crate::ambience::RainSound::new(fs, 3);
        rain.set_param("intensity", 10.0);
        rain.set_param("hard", 1.0);
        rain.set_param("soft", 0.0);
        let h = render(&mut hail, 3.0);
        let r = render(&mut rain, 3.0);
        let (h, r) = (&h[96_000..], &r[96_000..]);
        assert!(
            crest(h) > 1.3 * crest(r),
            "hail {} rain {}",
            crest(h),
            crest(r)
        );
        let mut light = HailSound::new(fs, 3);
        light.set_param("intensity", 2.0);
        let l = render(&mut light, 3.0);
        assert!(rms(h) > 1.5 * rms(&l[96_000..]));
    }

    #[test]
    fn snow_hisses_only_in_a_wind() {
        let fs = 48_000.0;
        let mut calm = SnowSound::new(fs, 5);
        calm.set_param("snow", 3.0);
        calm.set_param("wind", 1.0);
        let mut storm = SnowSound::new(fs, 5);
        storm.set_param("snow", 3.0);
        storm.set_param("wind", 18.0);
        let c = render(&mut calm, 4.0);
        let s = render(&mut storm, 4.0);
        let (c, s) = (rms(&c[192_000..]), rms(&s[192_000..]));
        assert!(s > 10.0 * c, "storm {s} calm {c}");
        assert!(c > 0.0, "a heavy fall still ticks");
    }
}
