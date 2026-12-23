//! Traffic: carts on the roads, ships at sea, aircraft overhead. A game marks what moves with
//! [`Traffic`] and the nearest few of each kind are heard where they are, moving (their speed
//! comes from how far they went, so a Doppler shift comes free):
//!
//! * **A cart** trots: the horse's diagonal pairs of hooves on the beat of a trot (a walk's four
//!   beats when slow), iron-rimmed wheels rumbling and knocking over stones, the load rattling
//!   to each footfall, the harness jingling, the axle squeaking now and then.
//! * **A ship under sail**: the bow wave and the wake by speed and length, rising and falling as
//!   she pitches, the hull and rigging creaking, a sail flogging now and then.
//! * **Under steam**: the engine's beat through the funnel and its clank, the paddle floats
//!   slapping in if she has paddles, a big ship's shafts humming, the wake.
//! * **Aircraft**: radial engines (the piston engine synthesis) and the propellers' blade buzz;
//!   several engines beat against each other. **Airships** drone slow and low.
//!
//! Craft a game spawns without marking them are marked here by name ([`UNMARKED`]): the two
//! escort biplanes circling Brightsund's sky carrier (`flagships.rs`, "Escort fighter").
//!
//! Where the recordings have loaded (`traffic.json`), a cart rolls with a real horse and cart
//! under its modelled hooves and wheels (`horse_cart`, by its speed), and a wooden ship under
//! sail creaks with real timbers and rigging (`ship_creak`) and hisses with a real bow wave
//! (`bow_wave`, by her way); a steamer gets the bow wave alone.
//!
//! After: trot stride rates of 1.3 to 1.6 a second (Heglund and Taylor, 1988); a paddle wheel's
//! 20 to 35 turns a minute with eight to twelve floats; radial engines of the 1930s cruising
//! near 1,800 rpm with two- or three-bladed propellers.

use std::collections::HashMap;

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use serde::{Deserialize, Serialize};

use crate::animal_takes::TakeFile;
use crate::belongings::{Bed, Held};
use crate::dsp::{Biquad, Noise, Resonator};
use crate::recordings::Recordings;
use crate::vehicle::{EngineSound, EngineVoice};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// Something on the move that is heard: put it on the moving entity.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Traffic {
    /// A horse-drawn cart.
    Cart,
    /// A ship under sail, this long (m).
    Sail { length_m: f32 },
    /// A ship under steam, this long (m), with paddle wheels or screws.
    Steam { length_m: f32, paddles: bool },
    /// A propeller aircraft: engines and wingspan (m).
    Prop { engines: u8, span_m: f32 },
    /// An airship, this long (m).
    Airship { length_m: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    Road,
    Sea,
    Air,
}

impl Traffic {
    fn class(self) -> Class {
        match self {
            Traffic::Cart => Class::Road,
            Traffic::Sail { .. } | Traffic::Steam { .. } => Class::Sea,
            Traffic::Prop { .. } | Traffic::Airship { .. } => Class::Air,
        }
    }

    /// How far it is heard, m.
    pub fn reach_m(self) -> f32 {
        match self {
            Traffic::Cart => 50.0,
            Traffic::Sail { length_m } => 70.0 + 1.5 * length_m,
            Traffic::Steam { length_m, .. } => 120.0 + 2.5 * length_m,
            Traffic::Prop { engines, .. } => 1_200.0 + 300.0 * engines as f32,
            Traffic::Airship { length_m } => 500.0 + 3.0 * length_m,
        }
    }

    /// Full level within this, m.
    fn near_m(self) -> f32 {
        match self {
            Traffic::Cart => 3.0,
            Traffic::Sail { length_m } | Traffic::Steam { length_m, .. } => 3.0 + length_m * 0.25,
            Traffic::Prop { span_m, .. } => 10.0 + span_m,
            Traffic::Airship { length_m } => 20.0 + length_m * 0.3,
        }
    }

    fn sound(self, fs: f32, seed: u64) -> Box<dyn Sound> {
        match self {
            Traffic::Cart => Box::new(CartSound::new(fs, seed)),
            Traffic::Sail { length_m } => Box::new(ShipSound::new(fs, length_m, None, seed)),
            Traffic::Steam { length_m, paddles } => {
                Box::new(ShipSound::new(fs, length_m, Some(paddles), seed))
            }
            Traffic::Prop { engines, span_m } => {
                Box::new(PropSound::new(fs, engines, span_m, false, seed))
            }
            Traffic::Airship { length_m } => Box::new(PropSound::new(
                fs,
                if length_m > 150.0 { 6 } else { 4 },
                length_m,
                true,
                seed,
            )),
        }
    }
}

/// Recorded takes (`assets/audio/traffic.json`): `horse_cart`, `ship_creak`, `bow_wave`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: std::sync::OnceLock<Vec<TakeFile>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/traffic.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/traffic.json: {e}");
                Vec::new()
            })
    })
}

/// A recorded horse and cart's level at a trot (by speed below one).
const CART_GAIN: f32 = 0.08;
/// A sailing ship's recorded timbers and rigging (by her size).
const CREAK_GAIN: f32 = 0.02;
/// A recorded bow wave at full way (by her speed and size).
const BOW_GAIN: f32 = 0.05;
/// How loud the modelled sound stays under recordings.
const UNDER_RECORDED: f32 = 0.5;

/// How a recorded bed follows its mover.
#[derive(Debug, Clone, Copy)]
enum Follows {
    /// Full from this speed, m/s, silent at rest.
    Speed(f32),
    /// The same whatever her speed.
    Steady,
}

/// A modelled mover with recorded beds under it. Param `speed` (m/s) goes to both.
struct WithBeds {
    inner: Box<dyn Sound>,
    beds: Vec<(Bed, f32, Follows)>,
    fs: f32,
    speed: f32,
    target: f32,
    scratch: Vec<f32>,
}

impl Sound for WithBeds {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let n = self.inner.fill(out);
        for o in out.iter_mut().take(n) {
            *o *= UNDER_RECORDED;
        }
        // Speed eases as the modelled sound's does, a block at a time.
        let secs = out.len() as f32 / self.fs;
        self.speed += (self.target - self.speed) * (secs / 0.8).min(1.0);
        let mut bed = std::mem::take(&mut self.scratch);
        for (b, gain, follows) in &mut self.beds {
            let g = match *follows {
                Follows::Speed(full) => *gain * (self.speed / full).clamp(0.0, 1.0).sqrt(),
                Follows::Steady => *gain,
            };
            bed.clear();
            bed.resize(n, 0.0);
            b.fill(&mut bed, g);
            for (o, v) in out.iter_mut().zip(&bed) {
                *o += v;
            }
        }
        self.scratch = bed;
        n
    }

    fn set_param(&mut self, name: &str, value: f32) {
        if name == "speed" {
            self.target = value.abs();
        }
        self.inner.set_param(name, value);
    }
}

impl Traffic {
    /// The recorded beds it plays under its modelled sound.
    fn bed_species(self) -> &'static [&'static str] {
        match self {
            Traffic::Cart => &["horse_cart"],
            Traffic::Sail { .. } => &["ship_creak", "bow_wave"],
            Traffic::Steam { .. } => &["bow_wave"],
            Traffic::Prop { .. } | Traffic::Airship { .. } => &[],
        }
    }

    /// Whether all its recorded beds have loaded (and starts loading those that haven't).
    fn beds_loaded(self, recordings: &mut Recordings) -> bool {
        self.bed_species()
            .iter()
            .all(|s| !Held::gather(recordings, false, s).is_empty())
    }

    /// Its sound with whatever recorded beds have loaded (`wait`: offline, load them now).
    fn recorded_sound(
        self,
        fs: f32,
        seed: u64,
        recordings: &mut Recordings,
        wait: bool,
    ) -> Box<dyn Sound> {
        let inner = self.sound(fs, seed);
        let mut beds = Vec::new();
        let mut bed = |species: &str, fade: f32, gain: f32, follows: Follows| {
            let held = Held::gather(recordings, wait, species);
            if !held.is_empty() {
                beds.push((
                    Bed::new(fs, held, fade, seed ^ beds.len() as u64),
                    gain,
                    follows,
                ));
            }
        };
        match self {
            Traffic::Cart => bed("horse_cart", 1.5, CART_GAIN, Follows::Speed(3.0)),
            Traffic::Sail { length_m } => {
                let big = (length_m / 30.0).clamp(0.3, 3.0).sqrt();
                bed("ship_creak", 2.0, CREAK_GAIN * big, Follows::Steady);
                bed("bow_wave", 1.5, BOW_GAIN * big, Follows::Speed(6.0));
            }
            Traffic::Steam { length_m, .. } => {
                let big = (length_m / 30.0).clamp(0.3, 3.0).sqrt();
                bed("bow_wave", 1.5, BOW_GAIN * big, Follows::Speed(6.0));
            }
            Traffic::Prop { .. } | Traffic::Airship { .. } => {}
        }
        if beds.is_empty() {
            return inner;
        }
        Box::new(WithBeds {
            inner,
            beds,
            fs,
            speed: 0.0,
            target: 0.0,
            scratch: Vec::new(),
        })
    }
}

/// Of each kind, only the nearest few are heard.
pub const MOST_CARTS: usize = 4;
pub const MOST_SHIPS: usize = 4;
pub const MOST_AIRCRAFT: usize = 3;

// ---------------------------------------------------------------------------------------------
// A cart

/// A horse-drawn cart. Mono; param `speed` (m/s).
pub struct CartSound {
    fs: f32,
    rng: Noise,
    speed: f32,
    target_speed: f32,
    /// Phase of the stride, 0..1.
    stride: f32,
    /// Clops still to come this half-stride: samples to wait, strength.
    clops: Vec<(u32, f32)>,
    hoof: [Resonator; 3],
    thump: Resonator,
    grit: Biquad,
    grit_env: f32,
    rumble: Biquad,
    rumble2: Biquad,
    stones: [Resonator; 2],
    wheel: f32,
    knock: [Resonator; 2],
    rattle: Biquad,
    rattle_env: f32,
    bells: [Resonator; 3],
    squeak: Option<(f32, f32, f32)>,
    squeak_in: f32,
    fade: f32,
}

impl CartSound {
    pub fn new(fs: f32, seed: u64) -> Self {
        let mut rng = Noise::new(seed | 1);
        let h = rng.range(0.85, 1.15);
        Self {
            fs,
            speed: 0.0,
            target_speed: 0.0,
            stride: rng.uniform(),
            clops: Vec::new(),
            hoof: [
                Resonator::new(fs, 1_250.0 * h, 0.03),
                Resonator::new(fs, 2_300.0 * h, 0.02),
                Resonator::new(fs, 3_400.0 * h, 0.015),
            ],
            thump: Resonator::new(fs, 170.0 * h, 0.05),
            grit: Biquad::bandpass(fs, 2_800.0, 0.8),
            grit_env: 0.0,
            rumble: Biquad::lowpass(fs, 160.0, 0.9),
            rumble2: Biquad::bandpass(fs, 420.0, 1.0),
            stones: [
                Resonator::new(fs, rng.range(380.0, 520.0), 0.03),
                Resonator::new(fs, rng.range(700.0, 950.0), 0.02),
            ],
            wheel: 0.0,
            knock: [
                Resonator::new(fs, rng.range(240.0, 300.0), 0.06),
                Resonator::new(fs, rng.range(600.0, 720.0), 0.04),
            ],
            rattle: Biquad::bandpass(fs, rng.range(1_600.0, 2_200.0), 1.2),
            rattle_env: 0.0,
            bells: [
                Resonator::new(fs, 3_150.0 * h, 0.18),
                Resonator::new(fs, 4_620.0 * h, 0.12),
                Resonator::new(fs, 6_050.0 * h, 0.08),
            ],
            squeak: None,
            squeak_in: rng.range(2.0, 8.0),
            rng,
            fade: 0.0,
        }
    }

    fn footfall(&mut self, first: bool) {
        // A trot's diagonal pair: two hooves a few ms apart; a walk's single hoof.
        let walk = self.speed < 2.2;
        let pair = if walk { 1 } else { 2 };
        for k in 0..pair {
            let at = if k == 0 {
                self.rng.range(0.0, 0.006)
            } else {
                self.rng.range(0.012, 0.03)
            };
            let f = self.rng.range(0.6, 1.0) * if first { 1.0 } else { 0.9 };
            self.clops.push(((at * self.fs) as u32, f));
        }
    }
}

impl Sound for CartSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        let dt = 1.0 / fs;
        for o in out.iter_mut() {
            self.fade = (self.fade + dt / 0.5).min(1.0);
            self.speed += (self.target_speed - self.speed) * (dt / 0.5);
            let v = self.speed;
            let moving = (v / 1.5).clamp(0.0, 1.0);
            // The horse's stride: a walk's four beats, a trot's two diagonal pairs.
            let walk = v < 2.2;
            let rate = if walk {
                0.75 + 0.12 * v
            } else {
                (1.0 + 0.1 * v).min(1.65)
            };
            let beats = if walk { 4.0 } else { 2.0 };
            if v > 0.3 {
                let before = (self.stride * beats).floor();
                self.stride += rate * dt;
                if self.stride >= 1.0 {
                    self.stride -= 1.0;
                }
                let after = (self.stride * beats).floor();
                if after != before {
                    self.footfall(after == 0.0);
                }
            }
            let mut exc = 0.0;
            let mut i = 0;
            while i < self.clops.len() {
                if self.clops[i].0 == 0 {
                    exc += self.clops[i].1;
                    self.clops.swap_remove(i);
                } else {
                    self.clops[i].0 -= 1;
                    i += 1;
                }
            }
            let white = self.rng.white();
            let mut y = 0.0;
            if exc > 0.0 {
                self.grit_env = self.grit_env.max(exc * 0.4);
                self.rattle_env = self.rattle_env.max(exc * 0.5);
                if self.rng.chance(0.35) {
                    for (k, b) in self.bells.iter_mut().enumerate() {
                        b.process(exc * [0.25, 0.15, 0.08][k]);
                    }
                }
            }
            let mut hoof = 0.0;
            for (k, r) in self.hoof.iter_mut().enumerate() {
                hoof += r.process(exc * [1.0, 0.6, 0.35][k]);
            }
            hoof += self.thump.process(exc * 1.6);
            y += hoof * 0.35 + self.grit.process(white) * self.grit_env * 0.5;
            self.grit_env *= 1.0 - dt / 0.012;
            // The wheels: a rumble, stones under the iron rims, a knock each turn.
            let rumble = self.rumble.process(white) * 3.0 + self.rumble2.process(white) * 0.6;
            y += rumble * moving * 0.2;
            let mut st = 0.0;
            if self.rng.chance(6.0 * v * dt) {
                let f = self.rng.range(0.1, 0.4) * moving;
                self.stones[(self.rng.next_u32() % 2) as usize].process(f);
                self.rattle_env = self.rattle_env.max(f * 0.6);
            }
            for s in &mut self.stones {
                st += s.process(0.0);
            }
            y += st * 0.3;
            self.wheel += v / 3.6 * dt;
            let mut kn = 0.0;
            if self.wheel >= 1.0 {
                self.wheel -= 1.0;
                self.knock[0].process(0.4 * moving);
                self.knock[1].process(0.25 * moving);
            }
            for k in &mut self.knock {
                kn += k.process(0.0);
            }
            y += kn * 0.25;
            y += self.rattle.process(white) * self.rattle_env * 0.25;
            self.rattle_env *= 1.0 - dt / 0.08;
            let mut bell = 0.0;
            for b in &mut self.bells {
                bell += b.process(0.0);
            }
            y += bell * 0.12;
            // The axle squeaks now and then.
            self.squeak_in -= dt * moving;
            if self.squeak_in <= 0.0 && self.squeak.is_none() {
                self.squeak = Some((0.0, self.rng.range(700.0, 1_100.0), 0.0));
                self.squeak_in = self.rng.range(4.0, 12.0);
            }
            if let Some((t, f0, ph)) = self.squeak.as_mut() {
                *t += dt;
                let len = 0.35;
                let env = (std::f32::consts::PI * (*t / len)).sin().max(0.0);
                let f = *f0 * (1.0 + 0.15 * (*t / len));
                *ph = (*ph + f * dt).fract();
                let saw = 2.0 * *ph - 1.0;
                y += saw * env * 0.015 * (1.0 + 0.5 * (40.0 * *t).sin());
                if *t >= len {
                    self.squeak = None;
                }
            }
            *o = y * self.fade;
        }
        out.len()
    }

    fn set_param(&mut self, name: &str, value: f32) {
        if name == "speed" {
            self.target_speed = value.abs();
        }
    }
}

// ---------------------------------------------------------------------------------------------
// A ship

/// The wake, the hull, and under steam the engine and paddles. Mono; param `speed` (m/s).
pub struct ShipSound {
    fs: f32,
    rng: Noise,
    length: f32,
    steam: Option<bool>,
    speed: f32,
    target_speed: f32,
    hiss: Biquad,
    body: Biquad,
    crest: f32,
    crest_target: f32,
    swell: f32,
    swell_rate: f32,
    /// Creaks: (time left, pulses per second, phase).
    creak: Option<(f32, f32, f32)>,
    creak_in: f32,
    creak_body: [Resonator; 3],
    flog: f32,
    flog_in: f32,
    flog_band: Biquad,
    /// Under steam.
    engine: f32,
    chuff: Biquad,
    chuff_env: f32,
    clank: [Resonator; 2],
    paddle: f32,
    slap: Biquad,
    slap_env: f32,
    spray: Biquad,
    hum: f32,
    fade: f32,
}

impl ShipSound {
    /// `steam`: None under sail, Some(paddles) under steam.
    pub fn new(fs: f32, length_m: f32, steam: Option<bool>, seed: u64) -> Self {
        let mut rng = Noise::new(seed | 1);
        let big = (length_m / 30.0).clamp(0.3, 6.0);
        Self {
            fs,
            length: length_m,
            steam,
            speed: 0.0,
            target_speed: 0.0,
            hiss: Biquad::bandpass(fs, 1_600.0 / big.sqrt(), 0.6),
            body: Biquad::lowpass(fs, 260.0 / big.sqrt(), 0.8),
            crest: 0.5,
            crest_target: 0.5,
            swell: rng.uniform(),
            swell_rate: 1.0 / (6.0 + 2.0 * big),
            creak: None,
            creak_in: rng.range(1.0, 5.0),
            creak_body: [
                Resonator::new(fs, rng.range(160.0, 240.0) / big.sqrt(), 0.12),
                Resonator::new(fs, rng.range(480.0, 620.0), 0.08),
                Resonator::new(fs, rng.range(1_000.0, 1_400.0), 0.05),
            ],
            flog: 0.0,
            flog_in: rng.range(8.0, 25.0),
            flog_band: Biquad::lowpass(fs, 900.0, 0.7),
            engine: 0.0,
            chuff: Biquad::lowpass(fs, 700.0 / big.sqrt(), 0.9),
            chuff_env: 0.0,
            clank: [
                Resonator::new(fs, rng.range(200.0, 260.0), 0.06),
                Resonator::new(fs, rng.range(850.0, 1_000.0), 0.04),
            ],
            paddle: 0.0,
            slap: Biquad::bandpass(fs, 650.0, 0.9),
            slap_env: 0.0,
            spray: Biquad::highpass(fs, 2_500.0, 0.7),
            hum: 0.0,
            rng,
            fade: 0.0,
        }
    }
}

impl Sound for ShipSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        let dt = 1.0 / fs;
        let big = (self.length / 30.0).clamp(0.3, 6.0);
        for o in out.iter_mut() {
            self.fade = (self.fade + dt / 1.0).min(1.0);
            self.speed += (self.target_speed - self.speed) * (dt / 1.5);
            let v = self.speed;
            let white = self.rng.white();
            // She pitches to the swell: the bow wave rises and falls.
            self.swell = (self.swell + self.swell_rate * dt).fract();
            let pitch = 0.65 + 0.35 * (std::f32::consts::TAU * self.swell).sin();
            if self.rng.chance(dt * 1.5) {
                self.crest_target = self.rng.range(0.3, 1.0);
            }
            self.crest += (self.crest_target - self.crest) * (dt / 0.25);
            let way = (v / 8.0).clamp(0.0, 1.6).powf(1.5);
            let wake = (self.hiss.process(white) * 0.9 * self.crest
                + self.body.process(white) * 2.2)
                * way
                * pitch
                * big.sqrt();
            let mut y = wake * 0.45;
            // The hull and the rigging work.
            self.creak_in -= dt;
            if self.creak_in <= 0.0 && self.creak.is_none() {
                let sail = self.steam.is_none();
                self.creak = Some((self.rng.range(0.3, 0.9), self.rng.range(18.0, 60.0), 0.0));
                self.creak_in = if sail {
                    self.rng.range(1.5, 6.0)
                } else {
                    self.rng.range(5.0, 14.0)
                };
            }
            let mut push = 0.0;
            if let Some((left, rate, ph)) = self.creak.as_mut() {
                *left -= dt;
                *ph += *rate * dt * (1.0 + 0.3 * self.rng.white());
                if *ph >= 1.0 {
                    *ph -= 1.0;
                    push = 0.12 * (*left * 3.0).min(1.0);
                }
                if *left <= 0.0 {
                    self.creak = None;
                }
            }
            let mut creak = 0.0;
            for (k, r) in self.creak_body.iter_mut().enumerate() {
                creak += r.process(push * [1.0, 0.6, 0.3][k]);
            }
            y += creak * 0.35;
            // Under sail, a sail flogs now and then.
            if self.steam.is_none() {
                self.flog_in -= dt;
                if self.flog_in <= 0.0 && self.flog <= 0.0 {
                    self.flog = self.rng.range(0.6, 1.4);
                    self.flog_in = self.rng.range(12.0, 30.0);
                }
                if self.flog > 0.0 {
                    self.flog -= dt;
                    let flap = (std::f32::consts::TAU * 9.0 * self.flog)
                        .sin()
                        .max(0.0)
                        .powi(3);
                    y += self.flog_band.process(white) * flap * 0.25 * big.sqrt();
                }
            }
            // Under steam: the engine's beat, its clank, the paddles, the shafts.
            if let Some(paddles) = self.steam {
                let revs = 0.8 + 0.12 * v;
                let before = (self.engine * 4.0).floor();
                self.engine = (self.engine + revs * dt).fract();
                let after = (self.engine * 4.0).floor();
                if after != before {
                    self.chuff_env = if (after as u32).is_multiple_of(2) {
                        1.0
                    } else {
                        0.7
                    };
                    if after == 0.0 {
                        self.clank[0].process(0.3);
                        self.clank[1].process(0.15);
                    }
                }
                let chuff = self.chuff.process(white) * self.chuff_env;
                self.chuff_env *= 1.0 - dt / 0.07;
                let mut clank = 0.0;
                for c in &mut self.clank {
                    clank += c.process(0.0);
                }
                let throttle = (0.4 + v / 12.0).min(1.0);
                y += (chuff * 0.8 + clank * 0.2) * throttle * big.sqrt().min(1.6);
                if paddles {
                    let floats = 10.0;
                    let wheel = 0.3 + 0.03 * v;
                    let before = (self.paddle * floats).floor();
                    self.paddle = (self.paddle + wheel * dt).fract();
                    let after = (self.paddle * floats).floor();
                    if after != before {
                        self.slap_env = self.rng.range(0.6, 1.0);
                    }
                    let slap = self.slap.process(white) * self.slap_env;
                    self.slap_env *= 1.0 - dt / 0.06;
                    let spray = self.spray.process(white) * 0.15;
                    y += (slap * 0.7 + spray) * 0.5 * big.sqrt().min(1.6);
                }
                if self.length > 60.0 {
                    // A big ship's machinery: a low hum through the hull.
                    self.hum = (self.hum + 48.0 * dt).fract();
                    let x = self.hum * std::f32::consts::TAU;
                    y += (x.sin() + 0.4 * (2.0 * x).sin() + 0.2 * (3.0 * x).sin()) * 0.03;
                }
            }
            *o = y * self.fade;
        }
        out.len()
    }

    fn set_param(&mut self, name: &str, value: f32) {
        if name == "speed" {
            self.target_speed = value.abs();
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Aircraft

/// Radial engines and propellers (or an airship's slow engines). Mono; param `speed` (m/s).
pub struct PropSound {
    fs: f32,
    engines: Vec<EngineSound>,
    rpm: Vec<f32>,
    blades: Vec<f32>,
    blade_count: f32,
    buzz: Biquad,
    far: Biquad,
    scratch: Vec<f32>,
    one: Vec<f32>,
    level: f32,
    fade: f32,
}

impl PropSound {
    pub fn new(fs: f32, engines: u8, size_m: f32, airship: bool, seed: u64) -> Self {
        let mut rng = Noise::new(seed | 1);
        let n = engines.clamp(1, 6) as usize;
        // At most two engine syntheses; more engines are heard as these two beating.
        let synth = n.min(2);
        let voice = if airship {
            EngineVoice::Piston {
                cylinders: 12,
                litres: 30.0,
            }
        } else {
            EngineVoice::Piston {
                cylinders: 9,
                litres: 25.0,
            }
        };
        let base = if airship { 1_350.0 } else { 1_850.0 };
        let mut list = Vec::new();
        let mut rpm = Vec::new();
        for k in 0..synth {
            let mut e = EngineSound::new(fs, voice, seed ^ (k as u64 * 0x9E37 + 1));
            let r = base * rng.range(0.985, 1.015);
            e.set_param("rpm", r);
            e.set_param("throttle", 0.65);
            e.set_param("load", 0.55);
            e.set_param("running", 1.0);
            list.push(e);
            rpm.push(r);
        }
        Self {
            fs,
            engines: list,
            blades: vec![0.0; synth],
            blade_count: if airship { 2.0 } else { 3.0 },
            rpm,
            buzz: Biquad::lowpass(fs, 900.0, 0.7),
            far: Biquad::lowpass(fs, if airship { 1_800.0 } else { 6_000.0 }, 0.7),
            scratch: Vec::new(),
            one: Vec::new(),
            level: (n as f32).powf(0.25)
                * if airship { 0.06 } else { 3.0 }
                * (size_m / 12.0).clamp(0.8, 1.1),
            fade: 0.0,
        }
    }
}

impl Sound for PropSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let n = out.len();
        let mut mix = std::mem::take(&mut self.scratch);
        mix.clear();
        mix.resize(n, 0.0);
        let mut one = std::mem::take(&mut self.one);
        one.resize(n, 0.0);
        for e in &mut self.engines {
            one.iter_mut().for_each(|v| *v = 0.0);
            let got = e.fill(&mut one);
            for (m, v) in mix.iter_mut().zip(&one[..got]) {
                *m += *v * 0.6;
            }
        }
        let dt = 1.0 / self.fs;
        let k = 1.0 / (self.engines.len() as f32).sqrt();
        for (i, o) in out.iter_mut().enumerate() {
            self.fade = (self.fade + dt / 1.0).min(1.0);
            // The blades: a buzz at the blade-passing rate, with its harmonics.
            let mut buzz = 0.0;
            for (b, r) in self.blades.iter_mut().zip(&self.rpm) {
                *b = (*b + r / 60.0 * self.blade_count * dt).fract();
                let saw = 1.0 - 2.0 * *b;
                buzz += saw * saw * saw;
            }
            let y = mix[i] * k + self.buzz.process(buzz) * 0.35 * k;
            *o = self.far.process(y) * self.level * self.fade * 0.6;
        }
        self.scratch = mix;
        self.one = one;
        n
    }

    fn set_param(&mut self, name: &str, value: f32) {
        if name == "speed" {
            // Opened up to climb or hurry, throttled back to land.
            let t = (0.4 + value.abs() / 120.0).clamp(0.3, 1.0);
            for e in &mut self.engines {
                e.set_param("throttle", t);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The system

struct Track {
    at: DVec3,
    vel: Vec3,
    voice: Option<VoiceId>,
    seen: bool,
    /// Whether its voice has all its recorded beds.
    full: bool,
}

#[derive(Default)]
pub(crate) struct TrafficState {
    tracks: HashMap<Entity, Track>,
    /// When voices missing recorded beds next look for them, s.
    next_look: f64,
}

/// The nearest carts, ships and aircraft heard where they are and as fast as they go.
/// Craft that a game spawns by name without [`Traffic`], and what they are heard as.
pub const UNMARKED: [(&str, Traffic); 1] = [(
    "Escort fighter",
    Traffic::Prop {
        engines: 1,
        span_m: 9.0,
    },
)];

/// Marks the craft named in [`UNMARKED`] when they appear.
pub(crate) fn mark_unmarked(
    mut commands: Commands,
    named: Query<(Entity, &Name, Has<Traffic>), Added<Name>>,
) {
    for (e, name, marked) in &named {
        if marked {
            continue;
        }
        if let Some((_, t)) = UNMARKED.iter().find(|(n, _)| *n == name.as_str()) {
            commands.entity(e).insert(*t);
        }
    }
}

pub(crate) fn traffic_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    movers: Query<(Entity, &Traffic, &GlobalTransform)>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
    mut state: Local<TrafficState>,
) {
    let enabled = audio.is_running() && settings.traffic;
    let listener = audio.listener_position();
    let fs = audio.sample_rate();
    let dt = time.delta_secs().max(1e-4);
    for t in state.tracks.values_mut() {
        t.seen = false;
    }
    let mut heard: Vec<(Entity, Traffic, f64)> = Vec::new();
    for (e, kind, gt) in &movers {
        let at = gt.translation();
        let t = state.tracks.entry(e).or_insert(Track {
            at,
            vel: Vec3::ZERO,
            voice: None,
            seen: true,
            full: false,
        });
        t.seen = true;
        // A jump (the map recentred, a teleport) is not a speed.
        let step = at - t.at;
        let v = if step.length() < 200.0 * dt as f64 {
            (step / dt as f64).as_vec3()
        } else {
            t.vel
        };
        t.vel += (v - t.vel) * (dt / 0.3).min(1.0);
        t.at = at;
        let d = at.distance(listener);
        if enabled && d < kind.reach_m() as f64 {
            heard.push((e, *kind, d));
        }
    }
    heard.sort_by(|a, b| a.2.total_cmp(&b.2));
    let mut keep: Vec<(Entity, Traffic)> = Vec::new();
    let (mut road, mut sea, mut air) = (0, 0, 0);
    for (e, kind, _) in heard {
        let n = match kind.class() {
            Class::Road => &mut road,
            Class::Sea => &mut sea,
            Class::Air => &mut air,
        };
        let most = match kind.class() {
            Class::Road => MOST_CARTS,
            Class::Sea => MOST_SHIPS,
            Class::Air => MOST_AIRCRAFT,
        };
        if *n < most {
            *n += 1;
            keep.push((e, kind));
        }
    }
    // Those no longer heard stop; gone ones are forgotten.
    let tracks = &mut state.tracks;
    for (e, t) in tracks.iter_mut() {
        let wanted = keep.iter().any(|k| k.0 == *e);
        if let Some(id) = t.voice
            && (!wanted || !t.seen || !audio.is_playing(id))
        {
            audio.stop(id, 1.0);
            t.voice = None;
        }
    }
    tracks.retain(|_, t| t.seen);
    // A cart or ship heard before its recordings loaded hands over to one with them.
    let now = time.elapsed_secs_f64();
    if now >= state.next_look {
        state.next_look = now + 2.0;
        for (e, kind) in &keep {
            if let Some(t) = state.tracks.get_mut(e)
                && let Some(id) = t.voice
                && !t.full
                && kind.beds_loaded(&mut recordings)
            {
                audio.stop(id, 1.5);
                t.voice = None;
            }
        }
    }
    let tracks = &mut state.tracks;
    for (e, kind) in keep {
        let Some(t) = tracks.get_mut(&e) else {
            continue;
        };
        let speed = t.vel.length();
        match t.voice {
            Some(id) => {
                audio.set_position(id, t.at, t.vel);
                audio.set_param(id, "speed", speed);
            }
            None => {
                let seed = audio.next_seed() ^ e.to_bits();
                let wait = audio.is_offline();
                let mut sound = kind.recorded_sound(fs, seed, &mut recordings, wait);
                t.full = kind.beds_loaded(&mut recordings);
                sound.set_param("speed", speed);
                let mut opts = PlayOptions::at(t.at)
                    .range(kind.near_m(), kind.reach_m())
                    .reverb(0.1)
                    .fade_in(1.0);
                opts.velocity = t.vel;
                let id = audio.play_boxed(sound, opts);
                if !id.is_none() {
                    t.voice = Some(id);
                    cues.write(AudioCue {
                        voice: id,
                        position: Some(t.at),
                        name: match kind.class() {
                            Class::Road => "traffic.cart",
                            Class::Sea => "traffic.ship",
                            Class::Air => "traffic.air",
                        }
                        .into(),
                        loudness: 0.4,
                    });
                }
            }
        }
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

    #[test]
    fn carts_and_ships_have_recorded_beds_long_enough_to_cross_fade() {
        for species in ["horse_cart", "ship_creak", "bow_wave"] {
            let cuts: Vec<_> = takes()
                .iter()
                .filter(|t| t.species == species)
                .flat_map(|t| t.cuts.iter())
                .collect();
            assert!(cuts.len() >= 8, "{species}: {} cuts", cuts.len());
            // A bed drops a take not longer than two of its crossfades (2 s at most here).
            assert!(cuts.iter().all(|c| c.end - c.start > 4.5), "{species}");
        }
        // With nothing loaded a cart is its modelled self, and still sounds.
        let mut recordings = Recordings::default();
        let mut s = Traffic::Cart.recorded_sound(FS, 3, &mut recordings, false);
        s.set_param("speed", 5.0);
        assert!(rms(&render(s.as_mut(), 2.0)) > 1e-3);
    }

    #[test]
    fn every_kind_is_heard_and_faster_is_louder_at_sea() {
        for kind in [
            Traffic::Cart,
            Traffic::Sail { length_m: 30.0 },
            Traffic::Steam {
                length_m: 42.0,
                paddles: true,
            },
            Traffic::Steam {
                length_m: 80.0,
                paddles: false,
            },
            Traffic::Prop {
                engines: 1,
                span_m: 9.0,
            },
            Traffic::Prop {
                engines: 4,
                span_m: 32.0,
            },
            Traffic::Airship { length_m: 96.0 },
        ] {
            let mut s = kind.sound(FS, 5);
            s.set_param("speed", 6.0);
            let x = render(s.as_mut(), 4.0);
            assert_eq!(x.len(), (4.0 * FS) as usize);
            let r = rms(&x[(2.0 * FS) as usize..]);
            assert!(r > 0.005 && r < 0.6, "{kind:?} rms {r}");
            assert!(x.iter().all(|v| v.is_finite()));
        }
        let wake = |v: f32| {
            let mut s = ShipSound::new(FS, 30.0, None, 3);
            s.set_param("speed", v);
            let x = render(&mut s, 5.0);
            rms(&x[(3.0 * FS) as usize..])
        };
        assert!(wake(9.0) > wake(2.0) * 2.0);
    }

    #[test]
    fn a_trotting_horse_lands_two_beats_a_stride() {
        let mut c = CartSound::new(FS, 9);
        c.set_param("speed", 5.0);
        c.speed = 5.0;
        let x = render(&mut c, 6.0);
        // Count hoof onsets: 10 ms frames whose energy jumps.
        let frame = (0.01 * FS) as usize;
        let e: Vec<f32> = x.chunks(frame).map(rms).collect();
        // A diagonal pair lands within 30 ms: count onsets at least 80 ms apart.
        let mut onsets = 0;
        let mut quiet_until = 0;
        for i in 1..e.len() {
            if i >= quiet_until && e[i] > e[i - 1] * 2.5 && e[i] > 0.02 {
                onsets += 1;
                quiet_until = i + 8;
            }
        }
        // 1.5 strides a second, two footfalls each: about 18 in six seconds.
        assert!((12..=26).contains(&onsets), "onsets {onsets}");
    }
}
