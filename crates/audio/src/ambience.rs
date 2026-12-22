//! Ambience: rain and wind from the weather, and fire, synthesized live.
//!
//! * **Rain** is a stereo bed of hiss plus individual drops, each hitting something near the
//!   listener: leaves and grass tick softly, stone and concrete tap, puddles and lakes plink
//!   (a ringing bubble), metal roofs ping. As puddles grow the mix shifts toward plinks, so
//!   you hear the ground getting wet. Louder and denser with intensity (mm/h).
//! * **Wind** is band-passed noise whose pitch and level follow the air speed past the
//!   listener (wind plus your own motion), with buffeting at high speed and a whistle in
//!   storms.
//! * **Fire** roars, crackles and pops more densely and deeply the more area is in flames.
//!
//! Thunder lives in [`crate::thunder`]: it rolls along the lightning channel.

use crate::animal_takes::TakeFile;
use crate::belongings::{Bed, Held};
use crate::dsp::{Biquad, Bubble, Noise, OnePole, Resonator, decay_coef, pan_gains};
use crate::mixer::Sound;
use crate::recordings::Recordings;
use std::sync::OnceLock;

/// Drops in flight at once (more are dropped, which you can't hear in a downpour).
const MAX_DROPS: usize = 48;

#[derive(Clone, Copy)]
enum DropKind {
    /// Leaves, grass, soil.
    Tick,
    /// Stone, concrete, wood.
    Tap,
    /// Water: a ringing bubble.
    Plink,
    /// Metal.
    Ping,
}

#[derive(Clone, Copy)]
struct Drop {
    kind: DropKind,
    left: u32,
    len: u32,
    amp: f32,
    filter: Biquad,
    res: Resonator,
    bubble: Bubble,
    gl: f32,
    gr: f32,
}

/// Rain around the listener. Parameters: `intensity` (mm/h), and what the rain falls on as
/// fractions: `soft` (vegetation, soil), `hard` (stone, wood), `water`, `metal`; `slush` (0..1,
/// sleet: that share of the drops land as soft wet splats, with no ring or bubble).
pub struct RainSound {
    fs: f32,
    rng: Noise,
    intensity: f32,
    target: f32,
    mix: [f32; 4],
    mix_target: [f32; 4],
    bed: [Biquad; 2],
    bed_hp: [Biquad; 2],
    rumble: [Biquad; 2],
    drops: Vec<Drop>,
    slush: f32,
    /// Recorded rain on what it falls on, under the modelled drops, once takes have loaded.
    beds: Option<Box<RainBeds>>,
}

/// Recorded rain around you: on leaves and grass, on stone, on water.
#[derive(Clone, Default)]
pub struct RainTakes {
    pub soft: Held,
    pub hard: Held,
    pub water: Held,
}

impl RainTakes {
    pub(crate) fn gather(recordings: &mut Recordings, wait: bool) -> Self {
        Self {
            soft: Held::gather(recordings, wait, "rain_soft"),
            hard: Held::gather(recordings, wait, "rain_hard"),
            water: Held::gather(recordings, wait, "rain_water"),
        }
    }

    /// Whether every kind of ground has its takes.
    pub fn is_complete(&self) -> bool {
        !(self.soft.is_empty() || self.hard.is_empty() || self.water.is_empty())
    }
}

struct RainBeds {
    /// soft, hard, water.
    beds: [crate::roof::StereoBed; 3],
}

/// The recorded rain's level at RMS 1 for `mm_h` (all on one kind of ground).
pub fn recorded_rain_level(mm_h: f32) -> f32 {
    if mm_h < 0.05 {
        0.0
    } else {
        RAIN_GAIN * (mm_h / 6.0).powf(0.5).min(2.2)
    }
}

/// The recorded rain at 6 mm/h, RMS.
const RAIN_GAIN: f32 = 0.017;
/// The modelled hiss and rumble under the recorded rain.
const RAIN_UNDER_RECORDED: f32 = 0.3;
/// The modelled drops under the recorded rain.
const DROPS_UNDER_RECORDED: f32 = 0.7;

impl RainSound {
    pub fn new(fs: f32, seed: u64) -> Self {
        Self {
            fs,
            rng: Noise::new(seed),
            intensity: 0.0,
            target: 0.0,
            mix: [1.0, 0.0, 0.0, 0.0],
            mix_target: [1.0, 0.0, 0.0, 0.0],
            bed: [
                Biquad::bandpass(fs, 3_800.0, 0.5),
                Biquad::bandpass(fs, 4_200.0, 0.5),
            ],
            bed_hp: [Biquad::highpass(fs, 700.0, 0.7); 2],
            rumble: [Biquad::lowpass(fs, 380.0, 0.7); 2],
            drops: Vec::with_capacity(MAX_DROPS),
            slush: 0.0,
            beds: None,
        }
    }

    /// Recorded rain under the modelled drops, where there are takes (a kind of ground with
    /// none of its own borrows the hard ground's, or the soft's).
    pub fn with_takes(mut self, takes: RainTakes, seed: u64) -> Self {
        let any = [&takes.hard, &takes.soft, &takes.water]
            .into_iter()
            .find(|h| !h.is_empty())
            .cloned();
        if let Some(fallback) = any {
            let fs = self.fs;
            let or = |h: Held| if h.is_empty() { fallback.clone() } else { h };
            let bed = |h: Held, k: u64| crate::roof::StereoBed::new(fs, or(h), 2.0, seed ^ k);
            self.beds = Some(Box::new(RainBeds {
                beds: [
                    bed(takes.soft, 0x534f),
                    bed(takes.hard, 0x4841),
                    bed(takes.water, 0x5741),
                ],
            }));
        }
        self
    }

    /// Whether recorded rain plays under the modelled drops.
    pub fn is_recorded(&self) -> bool {
        self.beds.is_some()
    }

    /// Drops per second at `mm_h` (1 mm/h ≈ 60, 10 ≈ 340, 50 ≈ 1100).
    pub fn drop_rate(mm_h: f32) -> f32 {
        60.0 * mm_h.max(0.0).powf(0.75)
    }

    fn spawn_drop(&mut self) {
        let fs = self.fs;
        let rng = &mut self.rng;
        let total: f32 = self.mix.iter().sum::<f32>().max(1e-3);
        let mut pick = rng.uniform() * total;
        let mut kind = DropKind::Tick;
        for (i, k) in [
            DropKind::Tick,
            DropKind::Tap,
            DropKind::Plink,
            DropKind::Ping,
        ]
        .into_iter()
        .enumerate()
        {
            if pick < self.mix[i] {
                kind = k;
                break;
            }
            pick -= self.mix[i];
        }
        // Most drops land some distance away (quiet); a few right next to you.
        let near = rng.uniform().powi(3);
        let amp = (0.02 + 0.25 * near) * rng.range(0.5, 1.0);
        let (gl, gr) = pan_gains(rng.range(-1.0, 1.0));
        let mut d = Drop {
            kind,
            left: 0,
            len: 1,
            amp,
            filter: Biquad::default(),
            res: Resonator::default(),
            bubble: Bubble::new(fs, 0.002, 0.0, 0.0, 0.0),
            gl,
            gr,
        };
        match kind {
            DropKind::Tick => {
                d.len = (rng.range(0.0003, 0.0012) * fs) as u32;
                d.filter = Biquad::bandpass(fs, rng.range(2_500.0, 6_000.0), 1.2);
                d.amp *= 1.4;
            }
            DropKind::Tap => {
                d.len = (rng.range(0.0002, 0.0005) * fs) as u32;
                d.filter = Biquad::highpass(fs, 1_500.0, 0.7);
                d.res = Resonator::new(fs, rng.range(1_500.0, 3_500.0), 0.012);
            }
            DropKind::Plink => {
                d.len = (0.0003 * fs) as u32;
                d.filter = Biquad::bandpass(fs, 2_000.0, 0.8);
                // Only some drops trap a bubble; those are the ringing plinks.
                let r = rng.range(0.0008, 0.0026);
                let ring = if rng.chance(0.4) { 0.9 } else { 0.0 };
                d.bubble = Bubble::new(fs, r, amp * ring, 0.15, 0.0);
                d.amp *= 0.5;
            }
            DropKind::Ping => {
                d.len = (0.0002 * fs) as u32;
                d.filter = Biquad::highpass(fs, 2_000.0, 0.7);
                d.res = Resonator::new(fs, rng.range(1_800.0, 5_000.0), rng.range(0.08, 0.25));
            }
        }
        // Sleet: a wet clot of ice lands as a soft splat.
        if self.slush > 0.0 && rng.uniform() < self.slush {
            d.kind = DropKind::Tick;
            d.len = (rng.range(0.002, 0.005) * fs) as u32;
            d.filter = Biquad::bandpass(fs, rng.range(700.0, 1_800.0), 0.8);
            d.amp *= 1.3;
        }
        d.left = d.len.max(1);
        if self.drops.len() < MAX_DROPS {
            self.drops.push(d);
        } else if let Some(slot) = self
            .drops
            .iter_mut()
            .find(|d| d.left == 0 && d.res.quiet() && d.bubble.done())
        {
            *slot = d;
        }
    }
}

impl Sound for RainSound {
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
            "slush" => self.slush = value.clamp(0.0, 1.0),
            _ => {}
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let frames = out.len() / 2;
        let fs = self.fs;
        let (under, drops_under) = if self.beds.is_some() {
            (RAIN_UNDER_RECORDED, DROPS_UNDER_RECORDED)
        } else {
            (1.0, 1.0)
        };
        for f in 0..frames {
            if f % 64 == 0 {
                // Smooth parameter changes over ~0.5 s.
                let k = 1.0 - (-64.0 / (0.5 * fs)).exp();
                self.intensity += (self.target - self.intensity) * k;
                for i in 0..4 {
                    self.mix[i] += (self.mix_target[i] - self.mix[i]) * k;
                }
            }
            let i = self.intensity;
            if self.rng.uniform() * fs < Self::drop_rate(i) {
                self.spawn_drop();
            }
            let hiss = 0.03 * (i / 10.0).powf(0.5).min(2.2) * under;
            let rumble = 0.08 * ((i - 4.0) / 30.0).clamp(0.0, 1.0) * under;
            let mut l = 0.0;
            let mut r = 0.0;
            for c in 0..2 {
                let n = self.rng.white();
                let bed = self.bed[c].process(self.bed_hp[c].process(n)) * hiss
                    + self.rumble[c].process(n) * rumble;
                if c == 0 {
                    l += bed;
                } else {
                    r += bed;
                }
            }
            for d in &mut self.drops {
                let mut x = 0.0;
                if d.left > 0 {
                    let e = d.left as f32 / d.len as f32;
                    x = self.rng.white() * d.amp * e;
                    d.left -= 1;
                }
                let y = match d.kind {
                    DropKind::Tick => d.filter.process(x),
                    DropKind::Tap => d.filter.process(x) + d.res.process(x) * 0.6,
                    DropKind::Plink => d.filter.process(x) + d.bubble.process(),
                    DropKind::Ping => d.filter.process(x) * 0.5 + d.res.process(x) * 0.5,
                };
                l += y * d.gl * drops_under;
                r += y * d.gr * drops_under;
            }
            out[f * 2] = l;
            out[f * 2 + 1] = r;
        }
        if let Some(beds) = &mut self.beds {
            // Each kind of ground by its share of what the rain falls on (metal rings like
            // stone in a recording).
            let m = self.mix;
            let total = m.iter().sum::<f32>().max(1e-3);
            let shares = [m[0] / total, (m[1] + m[3]) / total, m[2] / total];
            let level = recorded_rain_level(self.intensity);
            for (bed, share) in beds.beds.iter_mut().zip(shares) {
                // Equal power across the kinds, so a mixed spot isn't quieter.
                bed.fill(&mut out[..frames * 2], level * share.sqrt());
            }
        }
        frames
    }
}

/// Recorded takes (`assets/audio/wind.json`): `wind_breeze`, `wind_strong`, `wind_gale`.
pub fn wind_takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/wind.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/wind.json: {e}");
                Vec::new()
            })
    })
}

/// Recorded wind: a breeze, a strong wind, a gale (a storm heard from indoors is the gale's,
/// `gale.rs`).
#[derive(Clone, Default)]
pub struct WindTakes {
    pub breeze: Held,
    pub strong: Held,
    pub gale: Held,
}

impl WindTakes {
    pub(crate) fn gather(recordings: &mut Recordings, wait: bool) -> Self {
        Self {
            breeze: Held::gather(recordings, wait, "wind_breeze"),
            strong: Held::gather(recordings, wait, "wind_strong"),
            gale: Held::gather(recordings, wait, "wind_gale"),
        }
    }

    /// Whether every strength of wind has its takes.
    pub fn is_complete(&self) -> bool {
        !(self.breeze.is_empty() || self.strong.is_empty() || self.gale.is_empty())
    }
}

struct WindBeds {
    /// breeze, strong, gale.
    beds: [crate::roof::StereoBed; 3],
    /// The world's wind at the listener (not their own motion), m/s, and its target.
    wind: f32,
    target: f32,
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The recorded wind's level at RMS 1 for a wind of `speed` m/s.
pub fn recorded_wind_level(speed: f32) -> f32 {
    WIND_GAIN * smoothstep(0.8, 3.0, speed) * (speed.max(0.0) / 10.0).powf(1.6).min(3.0)
}

/// How much of each recorded wind plays at `speed` m/s (breeze, strong, gale; their squares
/// sum to 1).
pub fn wind_shares(speed: f32) -> [f32; 3] {
    let breeze = 1.0 - smoothstep(6.0, 10.0, speed);
    let gale = smoothstep(12.0, 18.0, speed);
    let strong = (1.0 - breeze - gale).max(0.0);
    [breeze.sqrt(), strong.sqrt(), gale.sqrt()]
}

/// The recorded wind at 10 m/s, RMS.
const WIND_GAIN: f32 = 0.03;
/// The modelled wind under the recorded wind.
const WIND_UNDER_RECORDED: f32 = 0.5;

/// Wind past the listener. Parameters: `speed` (m/s of air past the ears), and `wind` (the
/// world's wind there, m/s, for the recorded wind: running doesn't raise a gale).
pub struct WindSound {
    fs: f32,
    rng: Noise,
    speed: f32,
    target: f32,
    beds: Option<Box<WindBeds>>,
    bands: [Biquad; 2],
    hiss: [Biquad; 2],
    rumble: [Biquad; 2],
    whistle: Biquad,
    gust: Biquad,
    wander: Biquad,
    t: u32,
}

impl WindSound {
    pub fn new(fs: f32, seed: u64) -> Self {
        Self {
            fs,
            rng: Noise::new(seed),
            speed: 0.0,
            target: 0.0,
            bands: [Biquad::bandpass(fs, 300.0, 0.8); 2],
            hiss: [Biquad::bandpass(fs, 1_200.0, 0.7); 2],
            rumble: [Biquad::lowpass(fs, 70.0, 0.7); 2],
            whistle: Biquad::bandpass(fs, 900.0, 25.0),
            gust: Biquad::lowpass(fs, 0.6, 0.7),
            wander: Biquad::lowpass(fs, 0.3, 0.7),
            t: 0,
            beds: None,
        }
    }

    /// Recorded wind under the modelled wind, where there are takes (a strength with none of
    /// its own borrows the nearest's).
    pub fn with_takes(mut self, takes: WindTakes, seed: u64) -> Self {
        let WindTakes {
            breeze,
            strong,
            gale,
        } = takes;
        let or =
            |h: &Held, a: &Held, b: &Held| [h, a, b].into_iter().find(|x| !x.is_empty()).cloned();
        let (Some(b), Some(s), Some(g)) = (
            or(&breeze, &strong, &gale),
            or(&strong, &breeze, &gale),
            or(&gale, &strong, &breeze),
        ) else {
            return self;
        };
        let fs = self.fs;
        let bed = |h: Held, k: u64| crate::roof::StereoBed::new(fs, h, 2.5, seed ^ k);
        self.beds = Some(Box::new(WindBeds {
            beds: [bed(b, 0x4252), bed(s, 0x5354), bed(g, 0x4741)],
            wind: 0.0,
            target: 0.0,
        }));
        self
    }

    /// Whether recorded wind plays under the modelled wind.
    pub fn is_recorded(&self) -> bool {
        self.beds.is_some()
    }

    /// Level of the main band at `speed` m/s (linear amplitude).
    pub fn level(speed: f32) -> f32 {
        (0.06 * (speed.max(0.0) / 10.0).powf(1.5)).min(0.35)
    }
}

impl Sound for WindSound {
    fn channels(&self) -> usize {
        2
    }

    fn set_param(&mut self, name: &str, value: f32) {
        match name {
            "speed" => self.target = value.max(0.0),
            "wind" => {
                if let Some(b) = &mut self.beds {
                    b.target = value.max(0.0);
                }
            }
            _ => {}
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let frames = out.len() / 2;
        let fs = self.fs;
        let under = if self.beds.is_some() {
            WIND_UNDER_RECORDED
        } else {
            1.0
        };
        for f in 0..frames {
            if self.t.is_multiple_of(64) {
                let k = 1.0 - (-64.0 / (0.4 * fs)).exp();
                self.speed += (self.target - self.speed) * k;
                if let Some(b) = &mut self.beds {
                    let k = 1.0 - (-64.0 / (1.5 * fs)).exp();
                    b.wind += (b.target - b.wind) * k;
                }
                let v = self.speed;
                for (c, b) in self.bands.iter_mut().enumerate() {
                    b.retune(Biquad::bandpass(
                        fs,
                        (170.0 + 26.0 * v) * (1.0 + 0.07 * c as f32),
                        0.8,
                    ));
                }
                for (c, b) in self.hiss.iter_mut().enumerate() {
                    b.retune(Biquad::bandpass(
                        fs,
                        (700.0 + 110.0 * v) * (1.0 + 0.05 * c as f32),
                        0.7,
                    ));
                }
            }
            self.t = self.t.wrapping_add(1);
            let v = self.speed;
            // Slow gusts swell the level and move it across the stereo field.
            let g = (1.0 + 60.0 * self.gust.process(self.rng.white())).clamp(0.3, 1.8);
            let level = Self::level(v) * g;
            let pan = (40.0 * self.wander.process(self.rng.white())).clamp(-0.6, 0.6);
            let (pl, pr) = pan_gains(pan);
            let whistle_amt = 0.04 * ((v - 9.0) / 13.0).clamp(0.0, 1.0);
            if f % 128 == 0 && whistle_amt > 0.0 {
                let wf = (650.0 + 35.0 * v) * (1.0 + 0.25 * (pan + g - 1.0));
                self.whistle.retune(Biquad::bandpass(fs, wf, 25.0));
            }
            let w = if whistle_amt > 0.0 {
                self.whistle.process(self.rng.white()) * whistle_amt * g
            } else {
                0.0
            };
            let buffet = 0.25 * ((v - 6.0) / 25.0).clamp(0.0, 1.0).powi(2);
            let mut ch = [0.0f32; 2];
            for (c, o) in ch.iter_mut().enumerate() {
                let n = self.rng.white();
                *o = self.bands[c].process(n) * level
                    + self.hiss[c].process(n) * level * 0.35
                    + self.rumble[c].process(n) * buffet * g
                    + w;
            }
            out[f * 2] = ch[0] * pl * std::f32::consts::SQRT_2 * under;
            out[f * 2 + 1] = ch[1] * pr * std::f32::consts::SQRT_2 * under;
        }
        if let Some(b) = &mut self.beds {
            let level = recorded_wind_level(b.wind);
            for (bed, share) in b.beds.iter_mut().zip(wind_shares(b.wind)) {
                bed.fill(&mut out[..frames * 2], level * share);
            }
        }
        frames
    }
}

/// A fire: the low roar of the flames, crackle and pops from the fuel, now and then a loud
/// snap. Big fires (a burning house or mill, 50 m² and up) also rumble low, gust as the draft
/// pulls air through them, and now and then a beam cracks. Mono, so the mixer places it. Param `"size"`: area in flames, m² (0 = out; a
/// campfire ≈ 1, a burning house ≈ 100, a forest front ≈ 2000).
pub struct FireSound {
    fs: f32,
    rng: Noise,
    size: f32,
    target: f32,
    roar: Biquad,
    roar2: Biquad,
    flutter: Biquad,
    hiss: Biquad,
    pops: Vec<Pop>,
    t: u32,
    // Big fires: the rumble, the draft and its gusts, cracking beams.
    rumble: [Biquad; 2],
    rumble_swell: OnePole,
    draft: Biquad,
    gust: Biquad,
    beams: Vec<Beam>,
    // Per-block levels.
    roar_amp: f32,
    hiss_amp: f32,
    pop_rate: f32,
    snap_rate: f32,
    big: f32,
    beam_rate: f32,
    /// Recorded fires of each size under the modelled one, once takes have loaded.
    beds: Option<Box<FireBeds>>,
}

/// Recorded fires: a campfire, a bonfire, a burning building, a forest fire.
#[derive(Clone, Default)]
pub struct FireTakes {
    pub camp: Held,
    pub bonfire: Held,
    pub building: Held,
    pub forest: Held,
}

impl FireTakes {
    pub(crate) fn gather(recordings: &mut Recordings, wait: bool) -> Self {
        Self {
            camp: Held::gather(recordings, wait, "fire_camp"),
            bonfire: Held::gather(recordings, wait, "fire_bonfire"),
            building: Held::gather(recordings, wait, "fire_building"),
            forest: Held::gather(recordings, wait, "fire_forest"),
        }
    }

    /// Whether every size of fire has its takes.
    pub fn is_complete(&self) -> bool {
        !(self.camp.is_empty()
            || self.bonfire.is_empty()
            || self.building.is_empty()
            || self.forest.is_empty())
    }
}

struct FireBeds {
    /// camp, bonfire, building, forest.
    beds: [Bed; 4],
    scratch: Vec<f32>,
}

/// Recorded takes (`assets/audio/fires.json`): `fire_camp`, `fire_bonfire`, `fire_building`,
/// `fire_forest`.
pub fn fire_takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/fires.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/fires.json: {e}");
                Vec::new()
            })
    })
}

/// The sizes, m², at which each recorded fire plays alone: a campfire, a bonfire, a burning
/// house, a forest front.
const FIRE_SIZES: [f32; 4] = [1.5, 15.0, 150.0, 1_200.0];

/// How much of each recorded fire plays under a fire of `size` m² (their squares sum to 1):
/// the two whose sizes it lies between, by the logarithm of its size.
pub fn fire_shares(size: f32) -> [f32; 4] {
    let x = size.clamp(FIRE_SIZES[0], FIRE_SIZES[3]).ln();
    let mut w = [0.0f32; 4];
    for k in 0..3 {
        let (a, b) = (FIRE_SIZES[k].ln(), FIRE_SIZES[k + 1].ln());
        if x <= b {
            let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
            w[k] = (1.0 - t).sqrt();
            w[k + 1] = t.sqrt();
            return w;
        }
    }
    w[3] = 1.0;
    w
}

/// The recorded fire's RMS for the modelled fire's level.
const FIRE_GAIN: f32 = 0.15;
/// Each recorded size against the others: the crackling small fires are levelled by their
/// pops (a pop stays within 26 dB of the bed), so they sit a little low by RMS.
const FIRE_BED_LEVEL: [f32; 4] = [1.4, 1.5, 1.0, 1.0];
/// The modelled fire under the recorded one.
const FIRE_UNDER_RECORDED: f32 = 0.5;

/// A beam or rafter cracking in a big fire: a splintering burst and the timber's low ring.
struct Beam {
    filter: Biquad,
    burst: f32,
    decay: f32,
    modes: [Resonator; 2],
    /// Follow-up splinters left, and the chance of one per sample.
    splinters: u32,
}

/// Most beams cracking at once.
const MAX_BEAMS: usize = 4;

struct Pop {
    filter: Biquad,
    amp: f32,
    decay: f32,
}

/// Most pops sounding at once.
const MAX_POPS: usize = 24;

impl FireSound {
    pub fn new(fs: f32, seed: u64) -> Self {
        Self {
            fs,
            rng: Noise::new(seed),
            size: 0.0,
            target: 0.0,
            roar: Biquad::lowpass(fs, 400.0, 0.7),
            roar2: Biquad::lowpass(fs, 400.0, 0.7),
            flutter: Biquad::lowpass(fs, 6.0, 0.7),
            hiss: Biquad::highpass(fs, 3_000.0, 0.7),
            pops: Vec::with_capacity(MAX_POPS),
            t: 0,
            rumble: [
                Biquad::lowpass(fs, 75.0, 0.7),
                Biquad::lowpass(fs, 75.0, 0.7),
            ],
            rumble_swell: OnePole::new(fs, 0.6),
            draft: Biquad::bandpass(fs, 850.0, 0.6),
            gust: Biquad::lowpass(fs, 1.2, 0.7),
            beams: Vec::with_capacity(MAX_BEAMS),
            roar_amp: 0.0,
            hiss_amp: 0.0,
            pop_rate: 0.0,
            snap_rate: 0.0,
            big: 0.0,
            beam_rate: 0.0,
            beds: None,
        }
    }

    /// Recorded fire under the modelled one, by its size, where there are takes (a size with
    /// none of its own borrows the nearest's).
    pub fn with_takes(mut self, takes: FireTakes, seed: u64) -> Self {
        let all = [takes.camp, takes.bonfire, takes.building, takes.forest];
        if all.iter().all(|h| h.is_empty()) {
            return self;
        }
        let pick = |k: usize| {
            let mut order: Vec<usize> = (0..4).collect();
            order.sort_by_key(|&j| (j as i32 - k as i32).abs());
            order
                .into_iter()
                .map(|j| all[j].clone())
                .find(|h| !h.is_empty())
                .unwrap_or_default()
        };
        let fs = self.fs;
        let bed = |k: usize| Bed::new(fs, pick(k), 2.0, seed ^ (0x4649_5245 + k as u64));
        self.beds = Some(Box::new(FireBeds {
            beds: [bed(0), bed(1), bed(2), bed(3)],
            scratch: Vec::new(),
        }));
        self
    }

    /// Whether recorded fire plays under the modelled one.
    pub fn is_recorded(&self) -> bool {
        self.beds.is_some()
    }

    /// How much of a big fire's character `size` m² has: 0 below a large bonfire, 1 for a
    /// burning house and up.
    fn bigness(size: f32) -> f32 {
        let x = ((size.max(1.0).ln() - 20f32.ln()) / (250f32.ln() - 20f32.ln())).clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    }

    fn beam(&mut self) {
        if self.beams.len() >= MAX_BEAMS {
            return;
        }
        let fs = self.fs;
        let r = &mut self.rng;
        let f = r.range(95.0, 210.0);
        self.beams.push(Beam {
            filter: Biquad::bandpass(fs, r.range(450.0, 1_100.0), 0.8),
            burst: r.range(0.5, 1.0),
            decay: decay_coef(fs, r.range(0.03, 0.08)),
            modes: [
                Resonator::new(fs, f, r.range(0.12, 0.25)),
                Resonator::new(fs, f * r.range(2.4, 2.9), 0.08),
            ],
            splinters: r.range(2.0, 7.0) as u32,
        });
    }

    /// Overall loudness for `size` m² of flames (linear, at the fire's reference distance).
    pub fn level(size: f32) -> f32 {
        if size <= 0.0 {
            0.0
        } else {
            (0.12 * (1.0 + size).ln().powf(0.8)).min(0.8)
        }
    }

    fn pop(&mut self, snap: bool) {
        if self.pops.len() >= MAX_POPS {
            return;
        }
        let fs = self.fs;
        let r = &mut self.rng;
        // Many small pops, a few loud ones (Pareto-like).
        let amp = (0.05 * r.uniform().max(1e-3).powf(-0.55)).min(1.0);
        let (f, q, t60) = if snap {
            (r.range(700.0, 1_600.0), 1.2, r.range(0.012, 0.03))
        } else {
            (r.range(1_800.0, 6_500.0), 1.8, r.range(0.002, 0.008))
        };
        self.pops.push(Pop {
            filter: Biquad::bandpass(fs, f, q),
            amp: if snap { amp.max(0.35) * 1.4 } else { amp },
            decay: decay_coef(fs, t60),
        });
    }
}

impl Sound for FireSound {
    fn set_param(&mut self, name: &str, value: f32) {
        if name == "size" {
            self.target = value.max(0.0);
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        for o in out.iter_mut() {
            if self.t.is_multiple_of(64) {
                let k = 1.0 - (-64.0 / (0.5 * fs)).exp();
                self.size += (self.target - self.size) * k;
                let level = Self::level(self.size);
                // Bigger fires roar deeper and crackle more densely.
                let cutoff = (520.0 / (1.0 + self.size).powf(0.12)).max(140.0);
                self.roar.retune(Biquad::lowpass(fs, cutoff, 0.7));
                self.roar2.retune(Biquad::lowpass(fs, cutoff * 1.6, 0.7));
                self.roar_amp = level * (0.5 + 0.5 * (self.size / 30.0).min(1.0));
                self.hiss_amp = level * 0.05;
                self.pop_rate = if self.size > 0.0 {
                    (12.0 * self.size.sqrt()).clamp(4.0, 400.0) / fs
                } else {
                    0.0
                };
                self.snap_rate = if self.size > 0.0 {
                    (0.4 + 0.15 * self.size.sqrt()).min(6.0) / fs
                } else {
                    0.0
                };
                self.big = Self::bigness(self.size);
                self.beam_rate = self.big * (0.08 + 0.002 * self.size.min(400.0)) / fs;
            }
            self.t = self.t.wrapping_add(1);
            if self.rng.chance(self.pop_rate) {
                self.pop(false);
            }
            if self.rng.chance(self.snap_rate) {
                self.pop(true);
            }
            let level = Self::level(self.size);
            // Turbulent flutter of the flames: slow random swells.
            let flutter = 1.0 + 1.8 * self.flutter.process(self.rng.white());
            let n = self.rng.white();
            let roar =
                self.roar2.process(self.roar.process(n)) * 2.2 * self.roar_amp * flutter.max(0.0);
            let hiss = self.hiss.process(self.rng.white()) * self.hiss_amp;
            let mut crackle = 0.0;
            for p in &mut self.pops {
                crackle += p.filter.process(self.rng.white()) * p.amp;
                p.amp *= p.decay;
            }
            self.pops.retain(|p| p.amp > 1e-4);
            let mut big = 0.0;
            if self.big > 1e-3 {
                // The rumble: deep, slowly swelling; the draft: air roaring in through the
                // openings, in gusts.
                let swell = (1.0 + 2.5 * self.rumble_swell.process(self.rng.white())).max(0.1);
                let n = self.rng.white();
                let r0 = self.rumble[0].process(n);
                let rumble = self.rumble[1].process(r0);
                let gust = (0.6 + 2.2 * self.gust.process(self.rng.white())).max(0.0);
                let draft = self.draft.process(self.rng.white()) * gust;
                big = (rumble * 1.3 * swell + draft * 0.25) * level * self.big;
                if self.rng.chance(self.beam_rate) {
                    self.beam();
                }
            }
            let mut beams = 0.0;
            for b in &mut self.beams {
                if b.splinters > 0 && b.burst < 0.15 && self.rng.chance(40.0 / self.fs) {
                    b.splinters -= 1;
                    b.burst = self.rng.range(0.25, 0.6);
                }
                let n = self.rng.white();
                let x = b.filter.process(n) * b.burst;
                beams += x + b.modes[0].process(x * 0.15) + b.modes[1].process(x * 0.08) * 0.5;
                b.burst *= b.decay;
            }
            self.beams.retain(|b| {
                b.burst > 1e-4 || b.splinters > 0 || !b.modes[0].quiet() || !b.modes[1].quiet()
            });
            *o = roar + hiss + crackle * level * 1.6 + big + beams * level * 0.9;
        }
        if let Some(b) = &mut self.beds {
            for o in out.iter_mut() {
                *o *= FIRE_UNDER_RECORDED;
            }
            let level = FIRE_GAIN * Self::level(self.size);
            b.scratch.clear();
            b.scratch.resize(out.len(), 0.0);
            let shares = fire_shares(self.size);
            for ((bed, share), bed_level) in b.beds.iter_mut().zip(shares).zip(FIRE_BED_LEVEL) {
                bed.fill(&mut b.scratch, level * share * bed_level);
            }
            for (o, v) in out.iter_mut().zip(&b.scratch) {
                *o += v;
            }
        }
        out.len()
    }
}

/// A burning building or a big tree coming down: beams groaning and snapping under the load
/// for about a second, then the crash (a deep thump, timber splintering, debris rattling down
/// for a few seconds) and the flames flaring up in a rush of air. Mono, one shot; bigger (more
/// fuel) is deeper, louder and longer.
pub struct CollapseSound {
    fs: f32,
    rng: Noise,
    t: u32,
    /// Sample the crash lands on, and the last sample.
    crash: u32,
    end: u32,
    tail_s: f32,
    loud: f32,
    /// Scales pitches: lower for bigger.
    pitch: f32,
    groans: [CreakVoice; 3],
    groan_modes: [Resonator; 3],
    thump: [Resonator; 2],
    thump_noise: Biquad,
    thump_env: f32,
    thump_decay: f32,
    flare: [Biquad; 2],
    flare_lp: OnePole,
    hiss: Biquad,
    hits: Vec<Knock>,
    /// Pieces bouncing: samples until they land again, and how hard.
    bounces: Vec<(u32, f32)>,
}

/// One timber under strain: stick-slip pulses gliding up in pitch as the load grows.
#[derive(Clone, Copy)]
struct CreakVoice {
    start: f32,
    f0: f32,
    rise: f32,
    phase: f32,
    amp: f32,
}

/// A piece of wood hitting something, or a splinter: a filtered burst and a couple of modes.
struct Knock {
    filter: Biquad,
    burst: f32,
    decay: f32,
    modes: [Resonator; 2],
    weight: f32,
}

/// Most knocks ringing at once in a collapse.
const MAX_KNOCKS: usize = 40;

impl CollapseSound {
    /// `fuel_kg`: how much was burning (a shed ≈ 150, a house ≈ 400–800, a mill or a barn
    /// 1000+).
    pub fn new(fs: f32, fuel_kg: f32, seed: u64) -> Self {
        let mut rng = Noise::new(seed);
        let fuel = fuel_kg.clamp(20.0, 20_000.0);
        let k = (fuel / 400.0).clamp(0.1, 25.0);
        let grow = (1.0 + fuel / 100.0).ln();
        let groan_s = (0.55 + 0.32 * grow).min(1.8);
        let tail_s = (1.4 + 0.75 * grow).min(5.0);
        let pitch = k.powf(-0.12);
        let mut voice = |start: f32| CreakVoice {
            start,
            f0: rng.range(55.0, 120.0) * pitch,
            rise: rng.range(0.15, 0.6),
            phase: 0.0,
            amp: rng.range(0.5, 1.0),
        };
        let groans = [voice(0.0), voice(0.25), voice(0.55)];
        let groan_modes = [
            Resonator::new(fs, rng.range(140.0, 190.0) * pitch, 0.12),
            Resonator::new(fs, rng.range(330.0, 420.0) * pitch, 0.07),
            Resonator::new(fs, rng.range(800.0, 1_000.0) * pitch, 0.04),
        ];
        let crash = (groan_s * fs) as u32;
        Self {
            fs,
            t: 0,
            crash,
            end: crash + ((tail_s + 1.6) * fs) as u32,
            tail_s,
            loud: (0.32 * k.powf(0.28)).min(0.85),
            pitch,
            groans,
            groan_modes,
            thump: [
                Resonator::new(fs, rng.range(36.0, 50.0) * pitch, 0.55),
                Resonator::new(fs, rng.range(70.0, 95.0) * pitch, 0.3),
            ],
            thump_noise: Biquad::lowpass(fs, 320.0 * pitch, 0.7),
            thump_env: 0.0,
            thump_decay: decay_coef(fs, 0.6 + 0.2 * grow),
            flare: [
                Biquad::bandpass(fs, 300.0, 0.6),
                Biquad::bandpass(fs, 300.0, 0.6),
            ],
            flare_lp: OnePole::new(fs, 3.0),
            hiss: Biquad::highpass(fs, 3_500.0, 0.7),
            hits: Vec::with_capacity(MAX_KNOCKS),
            bounces: Vec::with_capacity(16),
            rng,
        }
    }

    /// Seconds from start to the crash.
    pub fn crash_secs(&self) -> f32 {
        self.crash as f32 / self.fs
    }

    /// Whole length, seconds.
    pub fn secs(&self) -> f32 {
        self.end as f32 / self.fs
    }

    /// A knock: `splinter` is a sharp crack, otherwise a piece of timber landing.
    fn knock(&mut self, amp: f32, splinter: bool) {
        if self.hits.len() >= MAX_KNOCKS {
            return;
        }
        let fs = self.fs;
        let r = &mut self.rng;
        let (bf, q, t60, f, weight) = if splinter {
            (
                r.range(900.0, 4_200.0),
                1.1,
                r.range(0.003, 0.012),
                r.range(500.0, 1_200.0),
                0.15,
            )
        } else {
            (
                r.range(300.0, 1_400.0),
                0.8,
                r.range(0.006, 0.02),
                r.range(120.0, 600.0) * self.pitch,
                0.6,
            )
        };
        self.hits.push(Knock {
            filter: Biquad::bandpass(fs, bf, q),
            burst: amp,
            decay: decay_coef(fs, t60),
            modes: [
                Resonator::new(fs, f, r.range(0.03, 0.12)),
                Resonator::new(fs, f * r.range(2.2, 3.1), 0.03),
            ],
            weight,
        });
    }
}

impl Sound for CollapseSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        let mut n = 0;
        for o in out.iter_mut() {
            if self.t >= self.end {
                break;
            }
            let t = self.t;
            let secs = t as f32 / fs;
            let crash_s = self.crash as f32 / fs;
            let mut x = 0.0;

            if t < self.crash {
                // --- the strain: timbers groaning, small snaps coming faster
                let u = secs / crash_s;
                let mut excite = 0.0;
                for g in &mut self.groans {
                    if u < g.start {
                        continue;
                    }
                    let v = (u - g.start) / (1.0 - g.start).max(1e-3);
                    let env = (v * 4.0).min(1.0) * g.amp * (0.4 + 0.6 * v);
                    g.phase += g.f0 * (1.0 + g.rise * v) / fs * self.rng.range(0.85, 1.15);
                    if g.phase >= 1.0 {
                        g.phase -= 1.0;
                        excite += env * self.rng.range(0.5, 1.0);
                    }
                }
                for (m, w) in self.groan_modes.iter_mut().zip([1.0, 0.6, 0.3]) {
                    x += m.process(excite) * w * 0.09;
                }
                if self.rng.chance((2.0 + 30.0 * u * u) / fs) {
                    let a = self.rng.range(0.1, 0.35) * (0.4 + u);
                    self.knock(a, true);
                }
            } else {
                // Let the strained timbers ring out.
                for (m, w) in self.groan_modes.iter_mut().zip([1.0, 0.6, 0.3]) {
                    x += m.process(0.0) * w * 0.09;
                }
                let after = secs - crash_s;
                if t == self.crash {
                    // --- the crash
                    self.thump[0].process(2.2);
                    self.thump[1].process(1.3);
                    self.thump_env = 1.0;
                    for _ in 0..6 {
                        let a = self.rng.range(0.4, 1.0);
                        self.knock(a, false);
                    }
                }
                // Splintering in the first half second, then debris thinning out.
                let splinter_rate = 90.0 * (-after / 0.25).exp();
                if self.rng.chance(splinter_rate / fs) {
                    let a = self.rng.range(0.2, 0.7) * (-after / 0.4).exp();
                    self.knock(a, true);
                }
                let fall = (1.0 - after / self.tail_s).max(0.0);
                let debris_rate = 35.0 * fall.powf(1.3);
                if self.rng.chance(debris_rate / fs) {
                    let a = self.rng.range(0.08, 0.6) * fall.powf(0.5);
                    let splinter = self.rng.chance(0.25);
                    self.knock(a, splinter);
                    // Timber pieces bounce once or twice as they settle.
                    if !splinter && self.bounces.len() < 16 && self.rng.chance(0.6) {
                        let d = (self.rng.range(0.05, 0.14) * fs) as u32;
                        self.bounces.push((d, a * self.rng.range(0.3, 0.55)));
                    }
                }
                let tn = self.thump_noise.process(self.rng.white()) * self.thump_env;
                self.thump_env *= self.thump_decay;
                x += self.thump[0].process(0.0) * 0.55 + self.thump[1].process(0.0) * 0.3 + tn;

                // --- the flare: air rushing into the opened fire, rising in pitch
                let fa = (after / 0.3).min(1.0) * (-(after - 0.3).max(0.0) / 0.9).exp();
                if fa > 1e-4 {
                    let fc = 140.0 + 480.0 * (after / 0.8).min(1.0);
                    if t.is_multiple_of(64) {
                        self.flare[0].retune(Biquad::bandpass(fs, fc * self.pitch, 0.6));
                        self.flare[1].retune(Biquad::bandpass(fs, fc * 2.6 * self.pitch, 0.9));
                    }
                    let swell = (1.0 + 1.5 * self.flare_lp.process(self.rng.white())).max(0.2);
                    let w = self.rng.white();
                    x += (self.flare[0].process(w) * 0.9 + self.flare[1].process(w) * 0.2)
                        * fa
                        * swell;
                    // Sparks and embers thrown up.
                    x += self.hiss.process(self.rng.white()) * fa * 0.02;
                    if self.rng.chance(60.0 * fa / fs) {
                        let a = self.rng.range(0.05, 0.25) * fa;
                        self.knock(a, true);
                    }
                }
            }

            let mut i = 0;
            while i < self.bounces.len() {
                if self.bounces[i].0 == 0 {
                    let (_, a) = self.bounces.swap_remove(i);
                    self.knock(a, false);
                    if a > 0.05 && self.rng.chance(0.5) {
                        let d = (self.rng.range(0.04, 0.1) * fs) as u32;
                        self.bounces.push((d, a * 0.45));
                    }
                } else {
                    self.bounces[i].0 -= 1;
                    i += 1;
                }
            }
            let mut hits = 0.0;
            for h in &mut self.hits {
                let n = self.rng.white() * h.burst;
                let b = h.filter.process(n);
                // The wood's body rings from the whole hit, not just the click's band.
                hits +=
                    b + (h.modes[0].process(n * 0.25) + h.modes[1].process(n * 0.12)) * h.weight;
                h.burst *= h.decay;
            }
            self.hits
                .retain(|h| h.burst > 1e-4 || !h.modes[0].quiet() || !h.modes[1].quiet());
            x += hits;

            // Fade the last part so the tail never cuts off.
            let left = (self.end - t) as f32 / fs;
            // The crash of the biggest buildings is saturated rather than clipped.
            *o = crate::dsp::soft_clip(x * self.loud) * (left / 0.5).min(1.0);
            self.t += 1;
            n += 1;
        }
        n
    }
}

/// Water at the shore and in streams. Mono, so the mixer places it.
///
/// * `"waves"` 0..1: small waves lapping at the shore, one every couple of seconds: a slap as
///   it hits, the wash running up and draining back, and the gurgle of bubbles in the
///   backwash. Bigger waves come slower and wash longer.
/// * `"flow"` m/s: moving water babbling over stones, a continuous run of bubbles and a
///   hiss that grows into a roar in rapids.
/// * `"spray"` kg/s: water falling or thrown into water (a waterfall's foot, a boat's bow
///   wave): a broad roar with a deep rumble for big falls and dense bubble chatter.
pub struct WaterSound {
    fs: f32,
    rng: Noise,
    waves: f32,
    waves_target: f32,
    flow: f32,
    flow_target: f32,
    spray: f32,
    spray_target: f32,
    spray_band: Biquad,
    spray_low: Biquad,
    /// Samples until the next wave reaches the shore.
    next_wave: u32,
    /// The current wave: samples since it hit, its size.
    wave_t: u32,
    wave_size: f32,
    slap: Biquad,
    wash: [Biquad; 2],
    hiss: Biquad,
    roar: Biquad,
    bubbles: Vec<Bubble>,
    t: u32,
    beds: Option<Box<WaterBeds>>,
}

/// Most bubbles ringing at once.
const MAX_BUBBLES: usize = 40;

/// Recorded water (`assets/audio/waters.json`) for the shores and streams: `lake_lap` (small
/// waves lapping at a lake's stones and reeds), `shore_wash` (bigger waves washing up a beach
/// and draining back), `brook` (a stream babbling over stones) and `river_rapids` (a fast
/// river rushing over rocks).
#[derive(Clone, Default)]
pub struct WaterTakes {
    pub lap: Held,
    pub wash: Held,
    pub brook: Held,
    pub rapids: Held,
}

impl WaterTakes {
    pub(crate) fn gather(recordings: &mut Recordings, wait: bool) -> Self {
        Self {
            lap: Held::gather(recordings, wait, "lake_lap"),
            wash: Held::gather(recordings, wait, "shore_wash"),
            brook: Held::gather(recordings, wait, "brook"),
            rapids: Held::gather(recordings, wait, "river_rapids"),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        [&self.lap, &self.wash, &self.brook, &self.rapids]
            .iter()
            .all(|h| h.is_empty())
    }
}

struct WaterBeds {
    lap: Bed,
    wash: Bed,
    brook: Bed,
    rapids: Bed,
    scratch: Vec<f32>,
}

/// How loud each recorded bed plays (RMS at a full wave, or per unit of the brook's flow
/// level, or in full rapids), matched by ear to the synthesis.
const LAP_BED: f32 = 0.05;
const WASH_BED: f32 = 0.045;
const BROOK_BED: f32 = 0.04;
const RAPIDS_BED: f32 = 0.09;
/// The synthesis under the recordings, where there are any.
const WATER_SYNTH_UNDER: f32 = 0.4;

/// Recorded takes (`assets/audio/waters.json`), see [`WaterTakes`].
pub fn water_takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/waters.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/waters.json: {e}");
                Vec::new()
            })
    })
}

impl WaterSound {
    pub fn new(fs: f32, seed: u64) -> Self {
        let mut rng = Noise::new(seed);
        let first = (rng.range(0.2, 1.5) * fs) as u32;
        Self {
            fs,
            rng,
            waves: 0.0,
            waves_target: 0.0,
            flow: 0.0,
            flow_target: 0.0,
            spray: 0.0,
            spray_target: 0.0,
            spray_band: Biquad::bandpass(fs, 900.0, 0.45),
            spray_low: Biquad::lowpass(fs, 220.0, 0.7),
            next_wave: first,
            wave_t: u32::MAX,
            wave_size: 0.0,
            slap: Biquad::bandpass(fs, 700.0, 0.9),
            wash: [
                Biquad::lowpass(fs, 2_200.0, 0.7),
                Biquad::highpass(fs, 180.0, 0.7),
            ],
            hiss: Biquad::bandpass(fs, 2_800.0, 0.5),
            roar: Biquad::lowpass(fs, 500.0, 0.7),
            bubbles: Vec::with_capacity(MAX_BUBBLES),
            t: 0,
            beds: None,
        }
    }

    /// Recorded shores and streams under the synthesis, where there are takes.
    pub fn with_takes(mut self, takes: WaterTakes, seed: u64) -> Self {
        if !takes.is_empty() {
            let fs = self.fs;
            let bed = |h: Held, k: u64| Bed::new(fs, h, 1.5, seed ^ (0x5741_5445 + k));
            self.beds = Some(Box::new(WaterBeds {
                lap: bed(takes.lap, 1),
                wash: bed(takes.wash, 2),
                brook: bed(takes.brook, 3),
                rapids: bed(takes.rapids, 4),
                scratch: Vec::new(),
            }));
        }
        self
    }

    fn bubble(&mut self, small: f32, big: f32, amp: f32, delay_s: f32) {
        if self.bubbles.len() >= MAX_BUBBLES {
            return;
        }
        // Mostly small bubbles, a few big ones (bigger = lower and louder).
        let r = small + (big - small) * self.rng.uniform().powi(3);
        let loud = amp * (r / big).sqrt();
        let rise = self.rng.range(0.05, 0.3);
        self.bubbles
            .push(Bubble::new(self.fs, r, loud, rise, delay_s).damped(1.5, self.fs));
    }
}

impl Sound for WaterSound {
    fn set_param(&mut self, name: &str, value: f32) {
        match name {
            "waves" => self.waves_target = value.clamp(0.0, 1.0),
            "flow" => self.flow_target = value.max(0.0),
            "spray" => self.spray_target = value.max(0.0),
            _ => {}
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        let k = 1.0 - (-1.0 / (0.8 * fs)).exp();
        for o in out.iter_mut() {
            self.waves += (self.waves_target - self.waves) * k;
            self.flow += (self.flow_target - self.flow) * k;
            self.spray += (self.spray_target - self.spray) * k;

            // A wave reaches the shore.
            if self.waves > 0.01 {
                if self.next_wave == 0 {
                    self.wave_t = 0;
                    self.wave_size = self.waves * self.rng.range(0.5, 1.0);
                    let period = self.rng.range(1.4, 2.6) * (0.8 + 1.4 * self.waves);
                    self.next_wave = (period * fs) as u32;
                    // Backwash bubbles over the next second.
                    let n = (4.0 + 14.0 * self.wave_size) as usize;
                    let amp = 0.15 * self.wave_size.powf(0.7);
                    for _ in 0..n {
                        let at = self.rng.range(0.25, 1.4);
                        self.bubble(0.0015, 0.007, amp, at);
                    }
                } else {
                    self.next_wave -= 1;
                }
            }
            let mut y = 0.0;
            if self.wave_t != u32::MAX {
                let t = self.wave_t as f32 / fs;
                let size = self.wave_size;
                let loud = size.powf(0.7);
                let up = 0.35 + 0.4 * size;
                let back = 0.9 + 1.2 * size;
                if t > up + back {
                    self.wave_t = u32::MAX;
                } else {
                    // Slap: a short knock as the wave lands.
                    let slap = (-t / 0.025).exp() * loud * 2.0;
                    // Wash: up the shore, then draining back, swishing as it goes.
                    let wash = if t < up {
                        (t / up).powi(2)
                    } else {
                        (1.0 - (t - up) / back).max(0.0).powi(2)
                    } * loud
                        * 0.5;
                    let n = self.rng.white();
                    let slap = self.slap.process(n) * slap;
                    let low = self.wash[0].process(self.rng.white());
                    let wash = self.wash[1].process(low) * wash;
                    y += slap + wash;
                    self.wave_t += 1;
                }
            }

            // Moving water: bubbles popping up all the time, a hiss, a roar in rapids.
            if self.flow > 0.05 {
                let rate = (25.0 * self.flow).min(220.0) / fs;
                if self.rng.chance(rate) {
                    let amp = 0.08 * self.flow.min(2.0).sqrt();
                    self.bubble(0.0012, 0.006, amp, 0.0);
                }
                let hiss = self.hiss.process(self.rng.white()) * 0.05 * self.flow.min(3.0);
                let rapids = ((self.flow - 1.0) / 2.0).clamp(0.0, 1.0);
                let roar = self.roar.process(self.rng.white()) * 0.4 * rapids;
                y += hiss + roar;
            }

            // Falling water: roar and chatter that grow with the mass coming down.
            if self.spray > 0.01 {
                let level = (0.05 * self.spray.powf(0.4)).min(0.4);
                let roar = self.spray_band.process(self.rng.white()) * level;
                let big = ((self.spray - 5.0) / 50.0).clamp(0.0, 1.0);
                let rumble = self.spray_low.process(self.rng.white()) * level * 1.5 * big;
                if self
                    .rng
                    .chance((60.0 + 30.0 * self.spray.sqrt()).min(400.0) / fs)
                {
                    self.bubble(0.001, 0.005, level * 0.5, 0.0);
                }
                y += roar + rumble;
            }

            let mut b = 0.0;
            for bubble in &mut self.bubbles {
                b += bubble.process();
            }
            if self.t.is_multiple_of(256) {
                self.bubbles.retain(|b| !b.done());
            }
            self.t = self.t.wrapping_add(1);
            *o = y + b;
        }
        if let Some(beds) = &mut self.beds {
            for o in out.iter_mut() {
                *o *= WATER_SYNTH_UNDER;
            }
            let shore = self.waves.powf(0.7);
            let big = ((self.waves - 0.35) / 0.35).clamp(0.0, 1.0);
            let big = big * big * (3.0 - 2.0 * big);
            let big = if beds.wash.is_empty() { 0.0 } else { big };
            let rapids = ((self.flow - 1.0) / 2.0).clamp(0.0, 1.0);
            let rapids = if beds.rapids.is_empty() { 0.0 } else { rapids };
            let brook = self.flow.min(2.0).sqrt() * (self.flow > 0.05) as u8 as f32;
            beds.scratch.resize(out.len(), 0.0);
            beds.scratch.fill(0.0);
            beds.lap
                .fill(&mut beds.scratch, LAP_BED * shore * (1.0 - big));
            beds.wash.fill(&mut beds.scratch, WASH_BED * shore * big);
            beds.brook
                .fill(&mut beds.scratch, BROOK_BED * brook * (1.0 - rapids));
            beds.rapids.fill(&mut beds.scratch, RAPIDS_BED * rapids);
            for (o, b) in out.iter_mut().zip(&beds.scratch) {
                *o += b;
            }
        }
        out.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn rms_of(sound: &mut dyn Sound, secs: f32) -> f32 {
        let mut buf = vec![0.0; (secs * FS) as usize * 2];
        let n = sound.fill(&mut buf);
        let x = &buf[..n * 2];
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn wind_has_recordings_for_every_strength_and_blows_without_them() {
        for species in ["wind_breeze", "wind_strong", "wind_gale"] {
            let cuts: Vec<_> = wind_takes()
                .iter()
                .filter(|t| t.species == species)
                .flat_map(|t| t.cuts.iter())
                .collect();
            assert!(cuts.len() >= 20, "{species}: {} cuts", cuts.len());
            // A bed drops a take not longer than two of its crossfades (5 s here).
            assert!(cuts.iter().all(|c| c.end - c.start > 9.0), "{species}");
        }
        // The shares hand over from breeze to gale with equal power.
        for v in [0.0, 5.0, 8.0, 11.0, 15.0, 25.0] {
            let p: f32 = wind_shares(v).iter().map(|s| s * s).sum();
            assert!((p - 1.0).abs() < 1e-4, "{v}: {p}");
        }
        assert_eq!(wind_shares(2.0)[0], 1.0);
        assert_eq!(wind_shares(25.0)[2], 1.0);
        assert!(recorded_wind_level(15.0) > recorded_wind_level(5.0));
        assert_eq!(recorded_wind_level(0.0), 0.0);
        // With nothing loaded the wind is its modelled self.
        let mut recordings = Recordings::default();
        let mut w = WindSound::new(FS, 3).with_takes(WindTakes::gather(&mut recordings, false), 3);
        assert!(!w.is_recorded());
        w.set_param("speed", 12.0);
        w.set_param("wind", 12.0);
        assert!(rms_of(&mut w, 2.0) > 1e-3);
    }

    #[test]
    fn fires_have_recordings_for_every_size_and_burn_without_them() {
        for species in ["fire_camp", "fire_bonfire", "fire_building", "fire_forest"] {
            let cuts: Vec<_> = fire_takes()
                .iter()
                .filter(|t| t.species == species)
                .flat_map(|t| t.cuts.iter())
                .collect();
            assert!(cuts.len() >= 12, "{species}: {} cuts", cuts.len());
            assert!(cuts.iter().all(|c| c.end - c.start > 7.0), "{species}");
        }
        assert!(fire_takes().iter().all(|t| t.file.starts_with("audio/")));
        // The shares hand over from campfire to forest fire with equal power.
        for size in [0.5, 1.5, 5.0, 40.0, 300.0, 1_200.0, 9_000.0] {
            let p: f32 = fire_shares(size).iter().map(|s| s * s).sum();
            assert!((p - 1.0).abs() < 1e-4, "{size}: {p}");
        }
        assert_eq!(fire_shares(1.0)[0], 1.0);
        assert_eq!(fire_shares(5_000.0)[3], 1.0);
        // With nothing loaded the fire is its modelled self.
        let mut recordings = Recordings::default();
        let mut f = FireSound::new(FS, 4).with_takes(FireTakes::gather(&mut recordings, false), 4);
        assert!(!f.is_recorded());
        f.set_param("size", 15.0);
        assert!(rms_of_mono(&mut f, 2.0) > 1e-4);
    }

    fn render(sound: &mut dyn Sound, secs: f32) -> Vec<f32> {
        let mut buf = vec![0.0; (secs * FS) as usize];
        let n = sound.fill(&mut buf);
        buf.truncate(n);
        buf
    }

    fn rms_of_mono(sound: &mut dyn Sound, secs: f32) -> f32 {
        let x = render(sound, secs);
        let x = &x[x.len() / 4..];
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn rain_gets_louder_with_intensity() {
        let mut last = 0.0;
        for mm_h in [0.5, 2.0, 8.0, 25.0, 60.0] {
            let mut rain = RainSound::new(FS, 3);
            rain.set_param("intensity", mm_h);
            rms_of(&mut rain, 2.0); // settle the smoothing
            let level = rms_of(&mut rain, 2.0);
            assert!(level > last * 1.15, "{mm_h} mm/h: {level} vs {last}");
            last = level;
        }
    }

    #[test]
    fn no_rain_is_silent() {
        let mut rain = RainSound::new(FS, 3);
        assert!(rms_of(&mut rain, 1.0) < 1e-4);
    }

    #[test]
    fn puddles_change_the_rain() {
        // Same intensity, rain on grass vs. on water: water rings (more energy in the
        // bubbles' 1–4 kHz band, measured as total energy here since ticks are quieter).
        let render = |water: f32| {
            let mut rain = RainSound::new(FS, 5);
            rain.set_param("intensity", 10.0);
            rain.set_param("soft", 1.0 - water);
            rain.set_param("water", water);
            rms_of(&mut rain, 1.0);
            let mut buf = vec![0.0; (2.0 * FS) as usize * 2];
            rain.fill(&mut buf);
            buf
        };
        let grass = render(0.0);
        let puddles = render(1.0);
        assert_ne!(grass, puddles);
    }

    #[test]
    fn wind_follows_speed() {
        let mut last = 0.0;
        for v in [2.0, 6.0, 12.0, 25.0] {
            let mut wind = WindSound::new(FS, 1);
            wind.set_param("speed", v);
            rms_of(&mut wind, 2.0);
            let level = rms_of(&mut wind, 2.0);
            assert!(level > last, "{v} m/s: {level}");
            last = level;
        }
    }

    #[test]
    fn fire_grows_and_goes_out() {
        let render = |size: f32| {
            let mut f = FireSound::new(FS, 9);
            f.set_param("size", size);
            let mut out = vec![0.0; (FS * 3.0) as usize];
            f.fill(&mut out);
            let x = &out[(FS * 1.5) as usize..];
            (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
        };
        let (out, camp, house, forest) = (render(0.0), render(1.0), render(100.0), render(2_000.0));
        assert!(out < 1e-4, "a fire that's out is silent: {out}");
        assert!(camp > 0.005, "a campfire is audible: {camp}");
        assert!(
            house > camp * 1.5 && forest > house,
            "{camp} {house} {forest}"
        );
        assert!(forest < 0.6, "{forest}");
    }

    #[test]
    fn big_fires_rumble_low_and_crack_beams() {
        // Energy below 120 Hz relative to the whole: a burning house has a deep rumble a
        // bonfire lacks.
        let low_share = |size: f32| {
            let mut f = FireSound::new(FS, 11);
            f.set_param("size", size);
            let mut out = vec![0.0; (FS * 8.0) as usize];
            f.fill(&mut out);
            let x = &out[(FS * 2.0) as usize..];
            let mut lp = Biquad::lowpass(FS, 120.0, 0.7);
            let low: f32 = x.iter().map(|v| lp.process(*v).powi(2)).sum();
            let all: f32 = x.iter().map(|v| v * v).sum();
            assert!(x.iter().all(|v| v.is_finite() && v.abs() < 1.0), "{size}");
            low / all
        };
        let (bonfire, house) = (low_share(5.0), low_share(300.0));
        assert!(house > bonfire * 1.5, "bonfire {bonfire} house {house}");
        assert!(FireSound::bigness(5.0) == 0.0 && FireSound::bigness(300.0) == 1.0);
    }

    #[test]
    fn collapses_crash_louder_and_longer_with_more_fuel() {
        let render = |fuel: f32| {
            let mut c = CollapseSound::new(FS, fuel, 3);
            let crash = c.crash_secs();
            let mut out = vec![0.0; (FS * 12.0) as usize];
            let n = c.fill(&mut out);
            out.truncate(n);
            assert!(out.iter().all(|v| v.is_finite() && v.abs() < 1.0), "{fuel}");
            // Level just after the crash vs. the strain before it.
            let seg = |a: f32, b: f32| {
                let x = &out[(a * FS) as usize..((b * FS) as usize).min(out.len())];
                (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
            };
            (n as f32 / FS, seg(crash, crash + 0.5), seg(0.0, crash))
        };
        let (shed_len, shed, shed_strain) = render(150.0);
        let (mill_len, mill, _) = render(1_500.0);
        assert!(mill_len > shed_len + 0.5, "{shed_len} {mill_len}");
        assert!(mill > shed * 1.2, "{shed} {mill}");
        assert!(
            shed > shed_strain * 2.0,
            "the crash is the loud part: {shed_strain} {shed}"
        );
        assert!(shed_len > 3.0, "{shed_len}");
    }

    #[test]
    fn water_laps_in_waves_and_babbles_when_it_flows() {
        let mut still = WaterSound::new(FS, 4);
        assert!(rms_of_mono(&mut still, 3.0) < 1e-4, "still water is silent");

        let mut lake = WaterSound::new(FS, 4);
        lake.set_param("waves", 0.5);
        let x = render(&mut lake, 12.0);
        // Waves come and go: the level per half second swings.
        let levels: Vec<f32> = x
            .chunks((FS * 0.5) as usize)
            .skip(4)
            .map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt())
            .collect();
        let (lo, hi) = levels
            .iter()
            .fold((f32::MAX, 0.0f32), |(a, b), v| (a.min(*v), b.max(*v)));
        assert!(hi > 0.005 && hi > lo * 3.0, "waves {lo}..{hi}");

        let mut brook = WaterSound::new(FS, 5);
        brook.set_param("flow", 0.8);
        let calm = rms_of_mono(&mut brook, 4.0);
        let mut rapids = WaterSound::new(FS, 5);
        rapids.set_param("flow", 3.0);
        let wild = rms_of_mono(&mut rapids, 4.0);
        assert!(
            calm > 0.003 && wild > calm * 1.5,
            "brook {calm} rapids {wild}"
        );
    }
}
