//! Wind in the vegetation around the listener: broadleaf woods rustle and clatter, conifers
//! sigh (the needles' aeolian tone rises with the wind), bare winter branches whoosh, grass
//! and crops hiss in waves, and in a strong wind trunks creak.
//!
//! The bed is four mono voices placed around the listener (north, east, south and west, up
//! in the crowns), each made of what grows on its side, so a wood on your left is heard on
//! the left and an open field on the right stays quiet. Each side reads the wind where it is,
//! so the gust fronts the weather sends across the land ([`engine_world::GustWaves`]) are
//! heard rolling from one side to the other.
//!
//! Levels follow field measurements (Boersma and Etienne, "Characterization of the natural
//! ambient sound environment", IOA 1996): over grass the A-weighted level rises 22.6 dB per
//! decade of wind (amplitude ∝ v^1.13); in a deciduous wood it barely changes below 3 to 4 m/s
//! and then rises 50 to 55 dB per decade (amplitude ∝ v^2.6). Spectra are by ear: leaf rustle
//! 2 to 6 kHz with crisp clatter, conifer sough 0.4 to 1.5 kHz with the needle whistle near
//! 200·v Hz (a 1 mm needle at a Strouhal number of 0.2), grass hiss 3 to 6 kHz.
//!
//! Under the trees the rain changes too ([`CanopyRainSound`]): the crowns catch most of it
//! (broadleaf crowns intercept more than needles), so overhead it patters on the leaves, and
//! below it falls as fewer, heavier drips that knock on the leaf litter and go on for minutes
//! after the shower has passed, while the canopy drains.

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::{Env, ForestCover};
use std::sync::OnceLock;

use crate::animal_takes::TakeFile;
use crate::belongings::{Bed, Held};
use crate::recordings::Recordings;

use crate::dsp::{Biquad, Noise, OnePole, Resonator, decay_coef, pan_gains, soft_clip};
use crate::mixer::{Sound, VoiceId};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Seconds between looks at the land around the listener.
const SCAN_INTERVAL: f64 = 0.25;
/// How far out each side's voice sits, m (and the distance it is mixed at full level).
const SIDE_M: f64 = 18.0;
/// Height of the voices above the listener (in the crowns), m.
const CROWN_M: f64 = 8.0;
/// Most creaks at once.
const MAX_CREAKS: usize = 2;

/// What grows on one side, and the wind there.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stand {
    /// Wind speed in the crowns, m/s.
    pub wind: f32,
    /// Broadleaf canopy, 0..1.
    pub broadleaf: f32,
    /// Conifer canopy, 0..1.
    pub conifer: f32,
    /// Grass and crops on open ground, 0..1.
    pub grass: f32,
    /// Broadleaf trees in leaf, 0 (bare) .. 1 (summer).
    pub leaves: f32,
}

/// Amplitude of leaves in a wood at `v` m/s (flat-ish below 3.5 m/s, then v^2.6).
pub fn wood_level(v: f32) -> f32 {
    let v = v.max(0.0);
    (0.045 * (v / 5.0).powf(2.6) + 0.004 * (v / 3.5).min(1.0)).min(0.35)
}

/// Amplitude of grass hissing at `v` m/s (v^1.13).
pub fn grass_level(v: f32) -> f32 {
    let v = v.max(0.0);
    (0.022 * (v / 5.0).powf(1.13) * (v / 1.0).min(1.0)).min(0.12)
}

/// One side's wind in the vegetation. Params: `wind`, `broadleaf`, `conifer`, `grass`,
/// `leaves` (see [`Stand`]).
pub struct FoliageWindSound {
    fs: f32,
    rng: Noise,
    t: u32,
    now: Stand,
    target: Stand,
    rustle: Biquad,
    clatter: Biquad,
    grain: f32,
    grain_fall: f32,
    bare: Biquad,
    sough: Biquad,
    needles: Biquad,
    hiss: Biquad,
    flutter: OnePole,
    swell: OnePole,
    wave: OnePole,
    smooth_k: f32,
    beds: Option<Box<WindBeds>>,
}

/// Recorded wind in the vegetation (`assets/audio/woods.json`): `leaf_rustle` (leafy trees in
/// a breeze), `leaf_rustle_strong` (a gale through them), `pine_wind` (conifers soughing),
/// `grass_wind` (a meadow or a field hissing) and `bare_branches` (winter trees).
#[derive(Clone, Default)]
pub struct WindTakes {
    pub leaf: Held,
    pub strong: Held,
    pub pine: Held,
    pub grass: Held,
    pub bare: Held,
}

impl WindTakes {
    pub(crate) fn gather(recordings: &mut Recordings, wait: bool) -> Self {
        Self {
            leaf: Held::gather(recordings, wait, "leaf_rustle"),
            strong: Held::gather(recordings, wait, "leaf_rustle_strong"),
            pine: Held::gather(recordings, wait, "pine_wind"),
            grass: Held::gather(recordings, wait, "grass_wind"),
            bare: Held::gather(recordings, wait, "bare_branches"),
        }
    }

    fn is_empty(&self) -> bool {
        [
            &self.leaf,
            &self.strong,
            &self.pine,
            &self.grass,
            &self.bare,
        ]
        .iter()
        .all(|h| h.is_empty())
    }
}

/// The beds one side plays its recordings through.
struct WindBeds {
    leaf: Bed,
    strong: Bed,
    pine: Bed,
    grass: Bed,
    bare: Bed,
}

/// How loud each recorded bed plays against the model's level (RMS per unit of
/// [`wood_level`] or [`grass_level`]), matched by ear to the synthesis.
const LEAF_BED: f32 = 0.029;
const PINE_BED: f32 = 0.028;
const BARE_BED: f32 = 0.0135;
const GRASS_BED: f32 = 0.08;
/// The synthesis under the recordings, where there are any: it keeps the model's gusts and
/// clatter.
const SYNTH_UNDER: f32 = 0.4;
/// A bed is not played for a component weaker than this.
const BED_FROM: f32 = 0.05;

/// Recorded takes (`assets/audio/woods.json`), see [`WindTakes`].
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/woods.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/woods.json: {e}");
                Vec::new()
            })
    })
}

impl FoliageWindSound {
    pub fn new(fs: f32, stand: Stand, seed: u64) -> Self {
        let mut s = Self {
            fs,
            rng: Noise::new(seed ^ 0x776f_6f64),
            t: 0,
            now: stand,
            target: stand,
            rustle: Biquad::bandpass(fs, 2_500.0, 0.5),
            clatter: Biquad::highpass(fs, 2_800.0, 0.7),
            grain: 0.0,
            grain_fall: decay_coef(fs, 0.008),
            bare: Biquad::bandpass(fs, 900.0, 0.8),
            sough: Biquad::bandpass(fs, 600.0, 0.7),
            needles: Biquad::bandpass(fs, 1_000.0, 2.5),
            hiss: Biquad::bandpass(fs, 4_000.0, 0.6),
            flutter: OnePole::new(fs, 14.0),
            swell: OnePole::new(fs, 0.25),
            wave: OnePole::new(fs, 0.7),
            smooth_k: 1.0 - (-32.0 / (0.6 * fs)).exp(),
            beds: None,
        };
        s.retune();
        s
    }

    /// Wind in the vegetation recorded where there are takes, the synthesis under it.
    pub fn with_takes(mut self, takes: WindTakes, seed: u64) -> Self {
        if !takes.is_empty() {
            let fs = self.fs;
            let bed = |h: Held, k: u64| Bed::new(fs, h, 1.5, seed ^ k);
            self.beds = Some(Box::new(WindBeds {
                leaf: bed(takes.leaf, 1),
                strong: bed(takes.strong, 2),
                pine: bed(takes.pine, 3),
                grass: bed(takes.grass, 4),
                bare: bed(takes.bare, 5),
            }));
        }
        self
    }

    fn retune(&mut self) {
        let fs = self.fs;
        let v = self.now.wind.max(0.0);
        self.rustle.retune(Biquad::bandpass(
            fs,
            (1_900.0 + 220.0 * v).min(6_000.0),
            0.5,
        ));
        self.bare
            .retune(Biquad::bandpass(fs, (600.0 + 60.0 * v).min(2_000.0), 0.8));
        self.sough
            .retune(Biquad::bandpass(fs, (350.0 + 70.0 * v).min(1_500.0), 0.7));
        self.needles
            .retune(Biquad::bandpass(fs, (200.0 * v).clamp(300.0, 4_000.0), 2.5));
        self.hiss.retune(Biquad::bandpass(
            fs,
            (3_200.0 + 200.0 * v).min(7_000.0),
            0.6,
        ));
    }
}

impl Sound for FoliageWindSound {
    fn set_param(&mut self, name: &str, value: f32) {
        let v = value.max(0.0);
        match name {
            "wind" => self.target.wind = v,
            "broadleaf" => self.target.broadleaf = v.min(1.0),
            "conifer" => self.target.conifer = v.min(1.0),
            "grass" => self.target.grass = v.min(1.0),
            "leaves" => self.target.leaves = v.min(1.0),
            _ => {}
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        for o in out.iter_mut() {
            if self.t.is_multiple_of(32) {
                let k = self.smooth_k;
                let (n, t) = (&mut self.now, self.target);
                n.wind += (t.wind - n.wind) * k;
                n.broadleaf += (t.broadleaf - n.broadleaf) * k;
                n.conifer += (t.conifer - n.conifer) * k;
                n.grass += (t.grass - n.grass) * k;
                n.leaves += (t.leaves - n.leaves) * k;
                if self.t.is_multiple_of(256) {
                    self.retune();
                }
            }
            self.t = self.t.wrapping_add(1);
            let st = self.now;
            // Its own slow swell on top of the wind it is given.
            let swell = (1.0 + 9.0 * self.swell.process(self.rng.white())).clamp(0.55, 1.5);
            let v = st.wind * swell;
            let wood = wood_level(v);
            let n = self.rng.white();
            let mut y = 0.0;
            // Leaves: a band of rustle, fluttering, with crisp clatter on top.
            let leafy = st.broadleaf * st.leaves.powf(0.7);
            if leafy > 1e-3 {
                let flutter = (0.35 + 6.0 * self.flutter.process(self.rng.white()).abs()).min(1.4);
                y += self.rustle.process(n) * wood * leafy * flutter * 0.09;
                // Leaves knocking together: grains at a rate that rises with the wind.
                let rate = (25.0 * v * v * leafy).min(1_500.0);
                if self.rng.uniform() < rate / self.fs {
                    self.grain = self.grain.max(self.rng.range(0.3, 1.0));
                }
                self.grain *= self.grain_fall;
                y += self.clatter.process(n) * self.grain * wood * leafy * 0.12;
            }
            // Bare branches and twigs: a duller whoosh.
            let bare = st.broadleaf * (1.0 - st.leaves);
            if bare > 1e-3 {
                y += self.bare.process(n) * wood * bare * 0.09;
            }
            // Conifers: a smooth sigh and the needles' whistle.
            if st.conifer > 1e-3 {
                y += self.sough.process(n) * wood * st.conifer * 0.12;
                y += self.needles.process(n) * wood * st.conifer * 0.08;
            }
            // Grass and crops: waves of hiss as gusts comb across.
            if st.grass > 1e-3 {
                let wave = (1.0 + 8.0 * self.wave.process(self.rng.white())).clamp(0.2, 1.8);
                // Grass feels the wind near the ground, not in the crowns.
                y += self.hiss.process(n) * grass_level(0.6 * v) * st.grass * wave * 0.14;
            }
            *o = y;
        }
        if let Some(beds) = &mut self.beds {
            let st = self.now;
            let v = st.wind;
            let wood = wood_level(v);
            let on = |w: f32| w * smooth(0.5 * BED_FROM, BED_FROM, w);
            let leafy = on(st.broadleaf * st.leaves.powf(0.7));
            let gale = smooth(4.0, 9.0, v);
            let bare = on(st.broadleaf * (1.0 - st.leaves));
            for o in out.iter_mut() {
                *o *= SYNTH_UNDER;
            }
            let strong = if beds.strong.is_empty() { 0.0 } else { gale };
            beds.leaf
                .fill(out, LEAF_BED * wood * leafy * (1.0 - strong));
            beds.strong.fill(out, LEAF_BED * wood * leafy * strong);
            beds.pine.fill(out, PINE_BED * wood * on(st.conifer));
            beds.bare.fill(out, BARE_BED * wood * bare);
            beds.grass
                .fill(out, GRASS_BED * grass_level(0.6 * v) * on(st.grass));
        }
        for o in out.iter_mut() {
            *o = soft_clip(*o);
        }
        out.len()
    }
}

/// A trunk or bough creaking in a strong wind: stick-slip pulses gliding in rate, ringing
/// the wood's modes.
pub struct CreakSound {
    t: u32,
    len: u32,
    fs: f32,
    rng: Noise,
    phase: f32,
    rate: (f32, f32),
    modes: [Resonator; 3],
    amp: f32,
}

impl CreakSound {
    pub fn new(fs: f32, strength: f32, seed: u64) -> Self {
        let mut rng = Noise::new(seed ^ 0x6372_6561);
        let secs = rng.range(0.5, 1.6);
        let base = rng.range(260.0, 520.0);
        let r0 = rng.range(18.0, 40.0);
        let r1 = r0 * rng.range(0.6, 2.2);
        let modes = [
            Resonator::new(fs, base, 0.06),
            Resonator::new(fs, base * rng.range(1.7, 2.1), 0.05),
            Resonator::new(fs, base * rng.range(2.8, 3.4), 0.04),
        ];
        Self {
            t: 0,
            len: (secs * fs) as u32,
            fs,
            rng,
            phase: 0.0,
            rate: (r0, r1),
            modes,
            amp: 0.25 * strength.clamp(0.0, 1.5),
        }
    }

    pub fn secs(&self) -> f32 {
        self.len as f32 / self.fs
    }
}

impl Sound for CreakSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        for (i, o) in out.iter_mut().enumerate() {
            if self.t >= self.len {
                return i;
            }
            let x = self.t as f32 / self.len as f32;
            let rate = self.rate.0 + (self.rate.1 - self.rate.0) * x;
            self.phase += rate / self.fs;
            let mut kick = 0.0;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                kick = self.rng.range(0.6, 1.0);
            }
            let env = (x * std::f32::consts::PI).sin().powf(0.7);
            let y: f32 = self.modes.iter_mut().map(|m| m.process(kick)).sum();
            *o = soft_clip(y * env * self.amp);
            self.t += 1;
        }
        out.len()
    }
}

/// Broadleaf trees in leaf on `day` of the year (northern temperate: out by mid May, bare by
/// mid November).
pub fn leaves_on(day: f32) -> f32 {
    let d = day.rem_euclid(365.0);
    let out = smooth(112.0, 135.0, d);
    let fall = smooth(285.0, 318.0, d);
    out * (1.0 - fall)
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Grass or crops on ground of this material.
fn grassy(material: &str) -> f32 {
    let m = material.to_ascii_lowercase();
    if ["grass", "meadow", "field", "wheat", "crop", "hay", "reed"]
        .iter()
        .any(|k| m.contains(k))
    {
        1.0
    } else if ["leaves", "moss", "dirt", "soil"]
        .iter()
        .any(|k| m.contains(k))
    {
        0.3
    } else {
        0.0
    }
}

/// How wet thick fog keeps the crowns (as [`CanopyRainSound`]'s `wet`, 0..1): fog beads on
/// leaves and needles and drips through once thick, less as the wind dries and shakes them.
pub fn fog_wet(fog: f32, wind: f32) -> f32 {
    let thick = ((fog - 0.4) / 0.4).clamp(0.0, 1.0);
    let still = (1.0 - (wind - 2.0) / 8.0).clamp(0.0, 1.0);
    0.22 * thick * still
}

/// Rain on a canopy overhead and the drips falling from it. Stereo. Params: `intensity`
/// (mm/h above the crowns), `broadleaf` and `conifer` (canopy overhead, 0..1), `wet` (how
/// much water the crowns hold, 0..1: drips go on while it drains).
pub struct CanopyRainSound {
    fs: f32,
    rng: Noise,
    t: u32,
    intensity: f32,
    broadleaf: f32,
    conifer: f32,
    wet: f32,
    target: [f32; 4],
    patter: [Biquad; 2],
    patter_lp: [Biquad; 2],
    flicker: [f32; 2],
    drips: Vec<Drip>,
}

#[derive(Clone, Copy)]
struct Drip {
    left: u32,
    len: u32,
    amp: f32,
    knock: Biquad,
    ring: Resonator,
    gl: f32,
    gr: f32,
}

/// Drips playing at once.
const MAX_DRIPS: usize = 24;

impl CanopyRainSound {
    pub fn new(fs: f32, seed: u64) -> Self {
        Self {
            fs,
            rng: Noise::new(seed ^ 0x6472_6970),
            t: 0,
            intensity: 0.0,
            broadleaf: 0.0,
            conifer: 0.0,
            wet: 0.0,
            target: [0.0; 4],
            patter: [
                Biquad::bandpass(fs, 3_000.0, 0.6),
                Biquad::bandpass(fs, 3_400.0, 0.6),
            ],
            patter_lp: [Biquad::lowpass(fs, 7_000.0, 0.7); 2],
            flicker: [0.0; 2],
            drips: Vec::with_capacity(MAX_DRIPS),
        }
    }

    /// Drips per second below a canopy holding `wet` water, `density` thick.
    pub fn drip_rate(wet: f32, density: f32, mm_h: f32) -> f32 {
        density * (10.0 * wet + 1.5 * mm_h.max(0.0).powf(0.6))
    }

    fn drip(&mut self) {
        let fs = self.fs;
        let rng = &mut self.rng;
        // Big drops off the leaves: most land a few meters off on the litter; some close by,
        // some on a leaf below that rings a little.
        let near = rng.uniform().powi(2);
        let amp = (0.04 + 0.2 * near) * rng.range(0.6, 1.0);
        let (gl, gr) = pan_gains(rng.range(-1.0, 1.0));
        let leaf = rng.chance(0.35);
        let d = Drip {
            left: (rng.range(0.0006, 0.0018) * fs) as u32,
            len: 1,
            amp,
            knock: Biquad::bandpass(fs, rng.range(700.0, 1_800.0), 1.1),
            ring: if leaf {
                Resonator::new(fs, rng.range(1_800.0, 3_500.0), rng.range(0.015, 0.04))
            } else {
                Resonator::default()
            },
            gl,
            gr,
        };
        let d = Drip { len: d.left, ..d };
        if self.drips.len() < MAX_DRIPS {
            self.drips.push(d);
        } else if let Some(slot) = self
            .drips
            .iter_mut()
            .find(|d| d.left == 0 && d.ring.quiet())
        {
            *slot = d;
        }
    }
}

impl Sound for CanopyRainSound {
    fn channels(&self) -> usize {
        2
    }

    fn set_param(&mut self, name: &str, value: f32) {
        let v = value.max(0.0);
        match name {
            "intensity" => self.target[0] = v,
            "broadleaf" => self.target[1] = v.min(1.0),
            "conifer" => self.target[2] = v.min(1.0),
            "wet" => self.target[3] = v.min(1.0),
            _ => {}
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let frames = out.len() / 2;
        let fs = self.fs;
        for f in 0..frames {
            if self.t.is_multiple_of(64) {
                let k = 1.0 - (-64.0 / (0.8 * fs)).exp();
                self.intensity += (self.target[0] - self.intensity) * k;
                self.broadleaf += (self.target[1] - self.broadleaf) * k;
                self.conifer += (self.target[2] - self.conifer) * k;
                self.wet += (self.target[3] - self.wet) * k;
            }
            self.t = self.t.wrapping_add(1);
            let i = self.intensity;
            // Needles shed smaller, fewer drips than broad leaves.
            let density = (self.broadleaf + 0.6 * self.conifer).min(1.0);
            // Rain on the crowns: a busy patter, brighter and louder on broad leaves than on
            // needles, which take the drops almost silently.
            let crowns = self.broadleaf + 0.35 * self.conifer;
            let patter = 0.03 * (i / 10.0).powf(0.55).min(2.2) * crowns;
            let mut ch = [0.0f32; 2];
            if patter > 1e-5 {
                for (c, o) in ch.iter_mut().enumerate() {
                    // Leaves struck one after another: the hiss flickers.
                    if self.rng.uniform() < (400.0 * (i / 10.0).sqrt()).min(3_000.0) / fs {
                        self.flicker[c] = self.rng.range(0.5, 1.0);
                    }
                    self.flicker[c] *= 0.996;
                    let n = self.rng.white();
                    let x = self.patter_lp[c].process(self.patter[c].process(n));
                    *o += x * patter * (0.45 + 0.9 * self.flicker[c]);
                }
            }
            if self.rng.uniform() * fs < Self::drip_rate(self.wet, density, i) {
                self.drip();
            }
            for d in &mut self.drips {
                let mut x = 0.0;
                if d.left > 0 {
                    let e = d.left as f32 / d.len as f32;
                    x = self.rng.white() * d.amp * e;
                    d.left -= 1;
                }
                let y = d.knock.process(x) * 2.0 + d.ring.process(x) * 0.5;
                ch[0] += y * d.gl;
                ch[1] += y * d.gr;
            }
            out[f * 2] = soft_clip(ch[0]);
            out[f * 2 + 1] = soft_clip(ch[1]);
        }
        frames
    }
}

/// How much of the rain the canopy over the listener catches (the rain bed is turned down by
/// it), written by [`woods_wind`] and read by the weather ambience.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct Canopy {
    /// Share of the rain caught overhead, 0..~0.8.
    pub interception: f32,
}

/// Share of rain a canopy catches: broad leaves more than needles.
pub fn interception(broadleaf: f32, conifer: f32) -> f32 {
    (0.75 * broadleaf + 0.55 * conifer).min(0.85)
}

#[derive(Default)]
pub(crate) struct WoodsState {
    sides: [VoiceId; 4],
    creaks: Vec<VoiceId>,
    next_scan: f64,
    next_creak: f64,
    rng: Option<Noise>,
    canopy_rain: VoiceId,
    /// Water held in the crowns overhead, 0..1.
    wet: f32,
    /// Which sides play recordings.
    recorded: [bool; 4],
    /// When to look again for recordings that have loaded since a side started without.
    next_takes: f64,
}

/// The four sides around the listener: offsets on the ground (north, east, south, west).
const SIDES: [(f64, f64); 4] = [(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)];

/// What grows on one side of `at` and the wind there.
fn sample_side(env: &Env, forest: Option<&ForestCover>, at: DVec3, dir: (f64, f64)) -> Stand {
    let mut s = Stand {
        leaves: leaves_on(env.weather.day_of_year),
        ..Default::default()
    };
    let mut wind = 0.0;
    let mut n = 0.0;
    for d in [8.0, 22.0, 40.0] {
        // A little to each side of the line too, so the four sides overlap.
        for lat in [-0.6, 0.0, 0.6] {
            let p = at + DVec3::new(dir.0 - dir.1 * lat, 0.0, dir.1 + dir.0 * lat) * d;
            if let Some(f) = forest.and_then(|f| f.sample(p)) {
                s.broadleaf += f.density * (1.0 - f.conifer);
                s.conifer += f.density * f.conifer;
            }
            if let Some(g) = env.ground(p) {
                s.grass += grassy(&env.material(g.surface).name);
            }
            wind += env.wind(p + DVec3::Y * 10.0).length();
            n += 1.0;
        }
    }
    s.broadleaf /= n;
    s.conifer /= n;
    // Grass under trees is sheltered and quiet.
    s.grass = (s.grass / n) * (1.0 - (s.broadleaf + s.conifer)).max(0.0);
    s.wind = wind / n;
    s
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn woods_wind(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    env: Env,
    forest: Option<Res<ForestCover>>,
    time: Res<Time>,
    mut canopy: ResMut<Canopy>,
    mut cues: MessageWriter<AudioCue>,
    mut state: Local<WoodsState>,
    mut recordings: ResMut<Recordings>,
    fog: Res<crate::fog::FogAtEars>,
) {
    let state = &mut *state;
    let now = time.elapsed_secs_f64();
    if now < state.next_scan {
        return;
    }
    let dt = if state.next_scan > 0.0 {
        (now - state.next_scan + SCAN_INTERVAL) as f32
    } else {
        0.0
    };
    state.next_scan = now + SCAN_INTERVAL;
    if !audio.is_running() || !settings.weather_ambience || !settings.woods {
        for id in state.sides.into_iter().chain([state.canopy_rain]) {
            if !id.is_none() {
                audio.stop(id, 1.5);
            }
        }
        state.sides = [VoiceId::NONE; 4];
        state.canopy_rain = VoiceId::NONE;
        canopy.interception = 0.0;
        return;
    }
    let listener = audio.listener_position();
    // Under water, or high above the ground, the trees are not heard.
    let aloft = env
        .ground(listener)
        .map_or(f64::INFINITY, |g| listener.y - g.height);
    let submerged = env
        .water(listener)
        .is_some_and(|w| listener.y < w.surface_height);
    let away = if submerged || aloft > 60.0 { 0.0 } else { 1.0 };
    let fs = audio.sample_rate();
    let mut strongest: Option<(f32, DVec3)> = None;
    let wait = audio.is_offline();
    let mut takes: Option<WindTakes> = None;
    for (i, dir) in SIDES.into_iter().enumerate() {
        let stand = sample_side(&env, forest.as_deref(), listener, dir);
        let stand = Stand {
            broadleaf: stand.broadleaf * away,
            conifer: stand.conifer * away,
            grass: stand.grass * away,
            ..stand
        };
        let at = listener + DVec3::new(dir.0 * SIDE_M, CROWN_M, dir.1 * SIDE_M);
        let heard = stand.broadleaf + stand.conifer + stand.grass > 0.02 && stand.wind > 0.3;
        let mut id = state.sides[i];
        let mut handover = false;
        // A side that started before the recordings loaded hands over to one with them.
        if !id.is_none() && !state.recorded[i] && heard && now >= state.next_takes {
            let t = takes.get_or_insert_with(|| WindTakes::gather(&mut recordings, wait));
            if !t.is_empty() {
                audio.stop(id, 3.0);
                id = VoiceId::NONE;
                handover = true;
            }
        }
        if heard && (id.is_none() || !audio.is_playing(id)) {
            let seed = audio.next_seed();
            let t = takes
                .get_or_insert_with(|| WindTakes::gather(&mut recordings, wait))
                .clone();
            state.recorded[i] = !t.is_empty();
            let voice = audio.play(
                FoliageWindSound::new(fs, stand, seed).with_takes(t, seed),
                PlayOptions::at(at)
                    .bus(crate::mixer::Bus::Ambience)
                    .range(SIDE_M as f32, 200.0)
                    .no_propagation_delay()
                    .fade_in(if handover { 3.0 } else { 2.0 }),
            );
            state.sides[i] = voice;
            if !voice.is_none() {
                cues.write(AudioCue {
                    voice,
                    position: Some(at),
                    name: "woods.wind".into(),
                    loudness: 0.2,
                });
            }
        } else if !id.is_none() {
            audio.set_position(id, at, Vec3::ZERO);
            for (name, value) in [
                ("wind", stand.wind),
                ("broadleaf", stand.broadleaf),
                ("conifer", stand.conifer),
                ("grass", stand.grass),
                ("leaves", stand.leaves),
            ] {
                audio.set_param(id, name, value);
            }
            if !heard && stand.wind < 0.1 && stand.broadleaf + stand.conifer + stand.grass < 1e-3 {
                audio.stop(id, 2.0);
                state.sides[i] = VoiceId::NONE;
            }
        }
        let trees = stand.broadleaf + stand.conifer;
        if trees > 0.35 && strongest.is_none_or(|s| stand.wind > s.0) {
            strongest = Some((stand.wind, at));
        }
    }

    if takes.is_some_and(|t| t.is_empty()) {
        state.next_takes = now + 2.0;
    }

    // Rain on the crowns overhead, and the drips under them.
    let mut over = (0.0, 0.0);
    for (dx, dz) in [(0.0, 0.0), (4.0, 0.0), (-4.0, 0.0), (0.0, 4.0), (0.0, -4.0)] {
        if let Some(f) = forest
            .as_deref()
            .and_then(|f| f.sample(listener + DVec3::new(dx, 0.0, dz)))
        {
            over.0 += f.density * (1.0 - f.conifer) / 5.0;
            over.1 += f.density * f.conifer / 5.0;
        }
    }
    let (broadleaf, conifer) = (over.0 * away, over.1 * away);
    let w = &env.weather;
    let rain = if w.is_raining() {
        w.precipitation_mm_h
    } else {
        0.0
    };
    // The crowns fill in a minute of rain and drain over several after it stops. Thick fog
    // in still air beads on the leaves and needles too, and drips slowly through.
    let fog_drip = fog_wet(fog.fog, w.wind.length());
    let fill = (rain / 3.0).min(1.0).max(fog_drip);
    let tau = if fill > state.wet { 60.0 } else { 300.0 };
    state.wet += (fill - state.wet) * (1.0 - (-dt / tau).exp());
    canopy.interception = interception(broadleaf, conifer);
    let density = broadleaf + conifer;
    let heard = density > 0.05 && (rain > 0.05 || state.wet > 0.03);
    if heard && !audio.is_playing(state.canopy_rain) {
        let seed = audio.next_seed();
        state.canopy_rain = audio.play(
            CanopyRainSound::new(fs, seed),
            PlayOptions::ambience().outdoors().fade_in(2.0),
        );
        if !state.canopy_rain.is_none() {
            cues.write(AudioCue {
                voice: state.canopy_rain,
                position: None,
                name: "woods.rain".into(),
                loudness: 0.2,
            });
        }
    }
    if !state.canopy_rain.is_none() {
        let id = state.canopy_rain;
        audio.set_param(id, "intensity", rain);
        audio.set_param(id, "broadleaf", broadleaf);
        audio.set_param(id, "conifer", conifer);
        audio.set_param(id, "wet", state.wet);
        if !heard {
            audio.stop(id, 3.0);
            state.canopy_rain = VoiceId::NONE;
        }
    }

    // Trunks creak now and then in a strong wind, more often the stronger it blows.
    state.creaks.retain(|v| audio.is_playing(*v));
    let seed = audio.next_seed();
    let rng = state.rng.get_or_insert_with(|| Noise::new(seed));
    if let Some((wind, at)) = strongest
        && wind > 7.0
        && state.creaks.len() < MAX_CREAKS
        && now >= state.next_creak
    {
        let strength = ((wind - 7.0) / 8.0).clamp(0.2, 1.2);
        let spot = at
            + DVec3::new(
                rng.range(-10.0, 10.0) as f64,
                rng.range(-4.0, 4.0) as f64,
                rng.range(-10.0, 10.0) as f64,
            );
        let s = CreakSound::new(fs, strength, rng.next_u32() as u64);
        let voice = audio.play(
            s,
            PlayOptions::at(spot)
                .bus(crate::mixer::Bus::Ambience)
                .range(6.0, 120.0),
        );
        if !voice.is_none() {
            state.creaks.push(voice);
        }
        let mean = (30.0 / (1.0 + (wind - 7.0) * 0.6)).max(4.0);
        state.next_creak = now + rng.exp_interval(1.0 / mean) as f64;
    } else if now >= state.next_creak {
        state.next_creak = now + 2.0;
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

    fn centroid(x: &[f32]) -> f32 {
        // Zero-crossing rate stands in for brightness.
        let zc = x
            .windows(2)
            .filter(|w| (w[0] >= 0.0) != (w[1] >= 0.0))
            .count();
        zc as f32 / x.len() as f32 * FS * 0.5
    }

    fn stand(wind: f32, broadleaf: f32, conifer: f32, grass: f32) -> Stand {
        Stand {
            wind,
            broadleaf,
            conifer,
            grass,
            leaves: 1.0,
        }
    }

    #[test]
    fn woods_roar_faster_than_grass_as_the_wind_rises() {
        let level =
            |s: Stand| rms(&render(&mut FoliageWindSound::new(FS, s, 1), 4.0)[FS as usize..]);
        let wood = level(stand(10.0, 1.0, 0.0, 0.0)) / level(stand(4.0, 1.0, 0.0, 0.0));
        let grass = level(stand(10.0, 0.0, 0.0, 1.0)) / level(stand(4.0, 0.0, 0.0, 1.0));
        assert!(wood > 2.0 * grass, "wood x{wood}, grass x{grass}");
        assert!(level(stand(0.0, 1.0, 0.0, 0.0)) < 0.002);
    }

    #[test]
    fn leaves_rustle_brighter_than_conifers_sigh() {
        let c = |s: Stand| centroid(&render(&mut FoliageWindSound::new(FS, s, 2), 3.0));
        assert!(c(stand(6.0, 1.0, 0.0, 0.0)) > c(stand(6.0, 0.0, 1.0, 0.0)) * 1.4);
        let mut bare = stand(6.0, 1.0, 0.0, 0.0);
        bare.leaves = 0.0;
        assert!(c(stand(6.0, 1.0, 0.0, 0.0)) > c(bare) * 1.3);
    }

    #[test]
    fn under_leaves_the_rain_patters_overhead_and_drips_after_it_stops() {
        let level = |mm: f32, broadleaf: f32, conifer: f32, wet: f32| {
            let mut s = CanopyRainSound::new(FS, 4);
            for (n, v) in [
                ("intensity", mm),
                ("broadleaf", broadleaf),
                ("conifer", conifer),
                ("wet", wet),
            ] {
                s.set_param(n, v);
            }
            s.intensity = mm;
            s.broadleaf = broadleaf;
            s.conifer = conifer;
            s.wet = wet;
            let mut out = vec![0.0; (6.0 * FS) as usize * 2];
            s.fill(&mut out);
            rms(&out[(FS as usize) * 2..])
        };
        assert!(level(5.0, 1.0, 0.0, 0.0) > 1.4 * level(5.0, 0.0, 1.0, 0.0));
        // The shower has passed: the drips go on.
        let after = level(0.0, 1.0, 0.0, 0.8);
        let during = level(5.0, 1.0, 0.0, 1.0);
        assert!(
            after > 0.0005 && after < during,
            "after {after}, during {during}"
        );
        assert_eq!(level(0.0, 1.0, 0.0, 0.0), 0.0);
        assert!(interception(1.0, 0.0) > interception(0.0, 1.0));
    }

    #[test]
    fn creaks_end_and_leaves_fall_in_autumn() {
        let x = render(&mut CreakSound::new(FS, 1.0, 3), 3.0);
        assert!(x.len() < (1.7 * FS) as usize && rms(&x) > 0.005);
        assert!(leaves_on(180.0) > 0.99 && leaves_on(20.0) < 0.01 && leaves_on(340.0) < 0.01);
    }
}
#[cfg(test)]
mod calib {
    use super::*;
    use crate::ambience::{RainSound, WindSound};
    #[test]
    #[ignore]
    fn levels() {
        let fs = 48_000.0;
        let r = |s: &mut dyn Sound, ch: usize| {
            let mut b = vec![0.0; (6.0 * fs) as usize * ch];
            s.fill(&mut b);
            let b = &b[(2.0 * fs) as usize * ch..];
            20.0 * ((b.iter().map(|v| v * v).sum::<f32>() / b.len() as f32).sqrt()).log10()
        };
        for v in [2.0f32, 4.0, 6.0, 10.0, 15.0] {
            let mut w = WindSound::new(fs, 1);
            w.set_param("speed", v);
            let mk = |b: f32, c: f32, g: f32, l: f32| {
                FoliageWindSound::new(
                    fs,
                    Stand {
                        wind: v,
                        broadleaf: b,
                        conifer: c,
                        grass: g,
                        leaves: l,
                    },
                    3,
                )
            };
            println!(
                "v {v:>4}: wind {:6.1} dB  broadleaf {:6.1}  bare {:6.1}  conifer {:6.1}  grass {:6.1}",
                r(&mut w, 2),
                r(&mut mk(1.0, 0.0, 0.0, 1.0), 1),
                r(&mut mk(1.0, 0.0, 0.0, 0.0), 1),
                r(&mut mk(0.0, 1.0, 0.0, 1.0), 1),
                r(&mut mk(0.0, 0.0, 1.0, 1.0), 1),
            );
        }
        for mm in [1.0f32, 4.0] {
            let mut rain = RainSound::new(fs, 1);
            rain.set_param("intensity", mm);
            println!("rain {mm} mm/h: {:6.1} dB", r(&mut rain, 2));
        }
    }
}
