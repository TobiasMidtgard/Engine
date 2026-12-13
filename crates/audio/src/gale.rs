//! A gale among houses: what a strong wind does to a town's windows, shutters and doors, and
//! how it moans round the eaves.
//!
//! * **Windows** (an outside [`Portal`] of kind [`PortalKind::Window`] with glass): the panes
//!   chatter in their frames in the gusts, quick buzzing rattles, more and longer the harder it
//!   blows.
//! * **Shutters** (a window with little glass): shut, they knock and rattle on their hooks;
//!   left open, the gusts swing them and slam them against the wall or the frame, a heavy
//!   wooden bang and the iron hinges' clatter.
//! * **Doors** (an outside door): the latch ticks and the door knocks in its frame as the
//!   gusts lean on it.
//! * **The eaves**: among houses the wind moans and whistles round the corners and under the
//!   eaves, rising and falling with the gusts; indoors, muffled, with a thin draught whistling
//!   under the door.
//!
//! Gusts come from the weather's wind and `gustiness`: a windward opening takes them hardest,
//! a lee one less (it is sucked, not pushed). The nearest [`MOST_OPENINGS`] openings within
//! [`OPENING_M`] are heard; nothing stirs below [`STIR_MS`].

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::{Env, Indoors, PortalKind};

use crate::dsp::{Biquad, Noise, Resonator};
use crate::hail::BedStretch;
use crate::mixer::Sound;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, VoiceId};

/// Openings this near are heard rattling, m.
pub const OPENING_M: f64 = 28.0;
/// At most this many openings heard at once (the nearest).
pub const MOST_OPENINGS: usize = 6;
/// Below this wind (m/s) nothing stirs.
pub const STIR_MS: f32 = 7.0;
/// The eaves moan once this many outside openings are within [`EAVES_M`].
const EAVES_OPENINGS: usize = 3;
const EAVES_M: f64 = 25.0;

/// The gale heard from inside a house: wind howling at the windows, a rattling pane, gusts
/// leaning on a door (recordings looped under the synthesis).
pub const INSIDE_BEDS: &[BedStretch] = &[
    BedStretch {
        path: "fetched/audio/foley/gale/tonmeister88_house_wind_557380.ogg",
        from: 5.0,
        to: 100.0,
        rms: 0.0131,
    },
    BedStretch {
        path: "fetched/audio/foley/gale/moxobna_window_rattle_65454.ogg",
        from: 5.0,
        to: 45.0,
        rms: 0.1233,
    },
    BedStretch {
        path: "fetched/audio/foley/gale/benboncan_door_rattle_84111.ogg",
        from: 5.0,
        to: 55.0,
        rms: 0.0780,
    },
];
/// The gale in a street: gusts round the buildings.
pub const STREET_BEDS: &[BedStretch] = &[BedStretch {
    path: "fetched/audio/foley/gale/klankbeeld_house_wind_627078.ogg",
    from: 0.0,
    to: 80.0,
    rms: 0.0902,
}];

/// The recorded gale's level at `wind` m/s.
pub fn bed_level(wind: f32) -> f32 {
    0.04 * ((wind - 9.0) / 12.0).clamp(0.0, 1.3)
}

/// What kind of opening rattles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Rattler {
    /// A glazed window.
    Glass,
    /// A wooden shutter, `open` (swinging free) or shut on its hook.
    Shutter { open: bool },
    /// An outside door.
    Door,
}

impl Rattler {
    /// What an outside opening is.
    pub fn of(kind: PortalKind, glass: f32, open: f32) -> Option<Self> {
        match kind {
            PortalKind::Window if glass >= 0.4 => Some(Self::Glass),
            PortalKind::Window => Some(Self::Shutter { open: open > 0.3 }),
            PortalKind::Door if open < 0.2 => Some(Self::Door),
            _ => None,
        }
    }

    /// Its resonances: (Hz, T60 s, weight).
    fn modes(self) -> &'static [(f32, f32, f32)] {
        match self {
            Self::Glass => &[
                (1_120.0, 0.05, 1.0),
                (2_650.0, 0.03, 0.6),
                (4_300.0, 0.02, 0.35),
                (260.0, 0.06, 0.7),
            ],
            Self::Shutter { .. } => &[
                (140.0, 0.12, 1.0),
                (330.0, 0.08, 0.7),
                (760.0, 0.05, 0.4),
                (2_400.0, 0.05, 0.25),
            ],
            Self::Door => &[
                (175.0, 0.09, 1.0),
                (430.0, 0.05, 0.6),
                (2_900.0, 0.04, 0.45),
                (5_200.0, 0.02, 0.25),
            ],
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Glass => "gale.window",
            Self::Shutter { open: true } => "gale.shutter_bang",
            Self::Shutter { open: false } => "gale.shutter",
            Self::Door => "gale.door",
        }
    }
}

/// How hard the gusts push an opening, from the wind at it (m/s) and how squarely it faces
/// into it (`facing`: 1 windward .. -1 lee): 0 below [`STIR_MS`], about 1 in a full gale.
pub fn push(wind: f32, facing: f32) -> f32 {
    let face = if facing >= 0.0 {
        0.6 + 0.4 * facing
    } else {
        0.6 + 0.15 * facing
    };
    ((wind - STIR_MS) / 13.0).clamp(0.0, 1.5) * face
}

/// An opening rattling in the wind. Mono. Param `push` (0..1.5, gusts included).
pub struct RattleSound {
    fs: f32,
    rng: Noise,
    kind: Rattler,
    push: f32,
    target: f32,
    modes: Vec<(Resonator, f32)>,
    /// The bang's body (a shutter slamming).
    thump: [Resonator; 2],
    air: Biquad,
    /// A rattle going: samples left, samples to the next tick, ticks' spacing, loudness.
    rattle: Option<(u32, u32, f32, f32)>,
    /// Samples until a shutter can bang again.
    cool: u32,
    gain: f32,
}

impl RattleSound {
    pub fn new(fs: f32, kind: Rattler, seed: u64) -> Self {
        let mut rng = Noise::new(seed ^ 0x5241_5454);
        let tune = rng.range(0.9, 1.12);
        let modes = kind
            .modes()
            .iter()
            .map(|&(hz, t60, w)| {
                (
                    Resonator::new(fs, hz * tune * rng.range(0.97, 1.03), t60),
                    w,
                )
            })
            .collect();
        Self {
            fs,
            rng,
            kind,
            push: 0.0,
            target: 0.0,
            modes,
            thump: [
                Resonator::new(fs, 85.0 * tune, 0.15),
                Resonator::new(fs, 210.0 * tune, 0.09),
            ],
            air: Biquad::lowpass(fs, 6_500.0, 0.7),
            rattle: None,
            cool: 0,
            gain: match kind {
                Rattler::Glass => 0.5,
                Rattler::Shutter { .. } => 0.7,
                Rattler::Door => 0.6,
            },
        }
    }

    /// Rattles begun per second at `push`.
    fn rate(&self, push: f32) -> f32 {
        let (from, per) = match self.kind {
            Rattler::Glass => (0.25, 3.5),
            Rattler::Shutter { open: false } => (0.3, 2.5),
            Rattler::Shutter { open: true } => (0.3, 2.0),
            Rattler::Door => (0.35, 2.2),
        };
        (push - from).max(0.0) * per
    }

    fn start(&mut self) {
        let p = self.push;
        let fs = self.fs;
        let (len, hz) = match self.kind {
            Rattler::Glass => (
                self.rng.range(0.08, 0.5) * p.min(1.0) + 0.05,
                self.rng.range(26.0, 44.0),
            ),
            Rattler::Shutter { .. } => (self.rng.range(0.06, 0.25), self.rng.range(12.0, 20.0)),
            Rattler::Door => (self.rng.range(0.05, 0.25), self.rng.range(14.0, 24.0)),
        };
        let loud = (0.25 + 0.6 * p.min(1.2)) * self.rng.range(0.6, 1.0);
        self.rattle = Some(((len * fs) as u32, 0, fs / hz, loud));
    }

    fn bang(&mut self) {
        let hard = (0.5 + 0.5 * self.push.min(1.2)) * self.rng.range(0.7, 1.0);
        for (k, t) in self.thump.iter_mut().enumerate() {
            t.process(hard * if k == 0 { 2.2 } else { 1.2 });
        }
        for (m, w) in &mut self.modes {
            m.process(hard * *w * self.rng.range(0.7, 1.2));
        }
        // The hinges clatter after it.
        self.rattle = Some((
            (0.18 * self.fs) as u32,
            (0.03 * self.fs) as u32,
            self.fs / 18.0,
            0.35 * hard,
        ));
        self.cool = (self.rng.range(0.9, 2.2) * self.fs) as u32;
    }
}

impl Sound for RattleSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let k = 1.0 - (-1.0 / (0.08 * self.fs)).exp();
        for o in out.iter_mut() {
            self.push += (self.target - self.push) * k;
            self.cool = self.cool.saturating_sub(1);
            if self.rattle.is_none() && self.rng.uniform() * self.fs < self.rate(self.push) {
                if matches!(self.kind, Rattler::Shutter { open: true }) {
                    if self.cool == 0 {
                        self.bang();
                    }
                } else {
                    self.start();
                }
            }
            let mut kick = 0.0;
            if let Some((left, next, gap, loud)) = &mut self.rattle {
                if *next == 0 {
                    kick = *loud * self.rng.range(0.4, 1.0);
                    *next = (*gap * self.rng.range(0.7, 1.3)) as u32;
                } else {
                    *next -= 1;
                }
                *left = left.saturating_sub(1);
                if *left == 0 {
                    self.rattle = None;
                }
            }
            let mut y = 0.0;
            for (m, w) in &mut self.modes {
                y += m.process(kick * *w);
            }
            for t in &mut self.thump {
                y += t.process(0.0);
            }
            *o = (self.air.process(y) * self.gain).tanh();
        }
        out.len()
    }

    fn set_param(&mut self, name: &str, value: f32) {
        if name == "push" {
            self.target = value.max(0.0);
        }
    }
}

/// The wind moaning round the eaves and corners among houses. Stereo. Params `wind` (m/s,
/// gusts included), `houses` (0..1: how built-up), `inside` (0..1: heard from a room).
pub struct EavesSound {
    fs: f32,
    rng: Noise,
    wind: f32,
    houses: f32,
    inside: f32,
    targets: [f32; 3],
    /// Three moaning resonances per ear, their centers drifting.
    bands: [[Biquad; 3]; 2],
    centers: [[f32; 3]; 2],
    drift: [[f32; 3]; 2],
    draught: Biquad,
    draught_hz: f32,
    muffle: [Biquad; 2],
    t: u32,
}

impl EavesSound {
    pub fn new(fs: f32, seed: u64) -> Self {
        let mut rng = Noise::new(seed ^ 0x4541_5645);
        let mut centers = [[0.0; 3]; 2];
        for ear in &mut centers {
            for (i, c) in ear.iter_mut().enumerate() {
                *c = [340.0, 520.0, 780.0][i] * rng.range(0.9, 1.1);
            }
        }
        let bands = centers.map(|ear| ear.map(|c| Biquad::bandpass(fs, c, 12.0)));
        Self {
            fs,
            rng,
            wind: 0.0,
            houses: 0.0,
            inside: 0.0,
            targets: [0.0; 3],
            bands,
            centers,
            drift: [[0.0; 3]; 2],
            draught: Biquad::bandpass(fs, 1_500.0, 30.0),
            draught_hz: 1_500.0,
            muffle: [Biquad::lowpass(fs, 900.0, 0.7); 2],
            t: 0,
        }
    }

    /// How loud the moan is at `wind` m/s among `houses`.
    pub fn level(wind: f32, houses: f32) -> f32 {
        let w = ((wind - 9.0) / 12.0).clamp(0.0, 1.3);
        0.06 * w * w.sqrt() * houses.clamp(0.0, 1.0)
    }
}

impl Sound for EavesSound {
    fn channels(&self) -> usize {
        2
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let frames = out.len() / 2;
        let fs = self.fs;
        let k = 1.0 - (-1.0 / (0.5 * fs)).exp();
        for f in 0..frames {
            self.wind += (self.targets[0] - self.wind) * k;
            self.houses += (self.targets[1] - self.houses) * k;
            self.inside += (self.targets[2] - self.inside) * k;
            if self.t.is_multiple_of(256) {
                // The moans slide up with the gusts and wander on their own.
                let rise = 1.0 + 0.04 * (self.wind - 12.0).clamp(-4.0, 10.0);
                let step = 256.0 / fs;
                for ear in 0..2 {
                    for i in 0..3 {
                        let d = &mut self.drift[ear][i];
                        *d += (self.rng.white() * 0.6 - *d) * (step * 0.7).min(1.0);
                        let hz = self.centers[ear][i] * rise * (1.0 + 0.12 * *d);
                        self.bands[ear][i].retune(Biquad::bandpass(fs, hz, 12.0));
                    }
                }
                self.draught_hz += (self.rng.white() * 40.0) - (self.draught_hz - 1_500.0) * 0.02;
                self.draught.retune(Biquad::bandpass(
                    fs,
                    self.draught_hz.clamp(1_100.0, 1_900.0),
                    30.0,
                ));
            }
            self.t = self.t.wrapping_add(1);
            let level = Self::level(self.wind, self.houses);
            let draught = 0.012 * ((self.wind - 11.0) / 10.0).clamp(0.0, 1.0) * self.inside;
            // The draught is one crack: heard in both ears, a little more in one.
            let d = self.draught.process(self.rng.white()) * draught * 1.5;
            for ear in 0..2 {
                let n = self.rng.white();
                let mut y = 0.0;
                for (i, b) in self.bands[ear].iter_mut().enumerate() {
                    y += b.process(n) * [1.0, 0.7, 0.45][i];
                }
                let moan = y * level * 2.5;
                let heard =
                    moan * (1.0 - self.inside) + self.muffle[ear].process(moan) * self.inside * 0.6;
                out[f * 2 + ear] = heard + d * if ear == 0 { 1.0 } else { 0.7 };
            }
        }
        frames * 2
    }

    fn set_param(&mut self, name: &str, value: f32) {
        match name {
            "wind" => self.targets[0] = value.max(0.0),
            "houses" => self.targets[1] = value.clamp(0.0, 1.0),
            "inside" => self.targets[2] = value.clamp(0.0, 1.0),
            _ => {}
        }
    }
}

/// The gale heard among the houses.
#[derive(Resource, Default)]
pub struct Gale {
    /// Openings rattling: portal entity -> voice.
    rattling: HashMap<Entity, VoiceId>,
    eaves: VoiceId,
    inside_bed: VoiceId,
    street_bed: VoiceId,
    /// The gust on top of the mean wind, -1..1, and where it is heading.
    gust: f32,
    gust_to: f32,
    next_gust: f64,
    rng: Option<Noise>,
}

/// Windows, shutters and doors rattling in a strong wind, and the eaves moaning.
#[allow(clippy::too_many_arguments)]
pub(crate) fn gale_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    env: Env,
    indoors: Option<Res<Indoors>>,
    mut state: ResMut<Gale>,
    mut recordings: ResMut<crate::recordings::Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let dt = time.delta_secs().clamp(0.0, 0.25);
    let state = &mut *state;
    let running = audio.is_running() && settings.gale && settings.weather_ambience;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    // The gusts: a new one every second or few, eased into.
    if state.rng.is_none() {
        // A fixed seed: taking one from the mixer would shift every other sound's.
        state.rng = Some(Noise::new(0x6a1e_5eed));
    }
    let rng = state.rng.as_mut().expect("set above");
    if now >= state.next_gust {
        state.gust_to = rng.range(-0.6, 1.0);
        state.next_gust = now + f64::from(rng.range(0.8, 3.5));
    }
    state.gust += (state.gust_to - state.gust) * (1.0 - (-dt / 0.6).exp());
    let gustiness = env.weather.gustiness.clamp(0.0, 1.0);
    let mean = env.wind(ears);
    let speed = mean.length() * (1.0 + 0.5 * gustiness * state.gust).max(0.2);
    let dir = if mean.length() > 0.1 {
        mean / mean.length()
    } else {
        engine_core::math::Vec3::X
    };

    // The outside openings near by, the nearest few.
    let mut near: Vec<(f64, Entity, Rattler, DVec3, f32)> = Vec::new();
    let mut outside = 0usize;
    if let Some(ind) = indoors.as_deref() {
        for p in &ind.portals {
            let out_front = p.portal.front.is_empty();
            if !(out_front || p.portal.back.is_empty()) {
                continue;
            }
            let d = p.center.distance(ears);
            if d < EAVES_M {
                outside += 1;
            }
            if d > OPENING_M {
                continue;
            }
            let Some(kind) = Rattler::of(p.portal.kind, p.portal.glass, p.portal.open) else {
                continue;
            };
            // The outward normal: the wind comes against it when it blows the other way.
            let n = if out_front { p.normal } else { -p.normal };
            let facing = -n.dot(dir);
            // Heard from just outside it (the rattle is the outside of the frame; heard from
            // the room, the opening's own occlusion muffles it).
            let at = p.center + n.as_dvec3() * 0.3;
            near.push((d, p.entity, kind, at, facing));
        }
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.truncate(MOST_OPENINGS);
    let stirring = running && speed > STIR_MS;
    // Gone, out of reach or calm again: let them settle.
    state.rattling.retain(|e, v| {
        let keep = stirring && near.iter().any(|n| n.1 == *e) && audio.is_playing(*v);
        if !keep {
            audio.stop(*v, 1.0);
        }
        keep
    });
    if stirring {
        for &(_, e, kind, at, facing) in &near {
            let id = match state.rattling.get(&e) {
                Some(v) => *v,
                None => {
                    let seed = audio.next_seed() ^ e.to_bits();
                    let v = audio.play(
                        RattleSound::new(fs, kind, seed),
                        PlayOptions::at(at)
                            .range(2.5, OPENING_M as f32 + 6.0)
                            .reverb(0.2),
                    );
                    if v.is_none() {
                        continue;
                    }
                    cues.write(AudioCue {
                        voice: v,
                        position: Some(at),
                        name: kind.name().into(),
                        loudness: 0.05,
                    });
                    state.rattling.insert(e, v);
                    v
                }
            };
            audio.set_param(id, "push", push(speed, facing));
        }
    }

    // The eaves: among houses, in a strong wind.
    let houses = (outside as f32 / (EAVES_OPENINGS as f32 * 2.0)).min(1.0);
    let moaning = running && outside >= EAVES_OPENINGS && EavesSound::level(speed, houses) > 0.0;
    let inside = indoors
        .as_deref()
        .and_then(|i| i.room_at(ears))
        .is_some_and(|r| r.indoor);
    if moaning && !audio.is_playing(state.eaves) {
        let seed = audio.next_seed();
        state.eaves = audio.play(
            EavesSound::new(fs, seed),
            PlayOptions::ambience().fade_in(3.0),
        );
        if !state.eaves.is_none() {
            cues.write(AudioCue {
                voice: state.eaves,
                position: None,
                name: "gale.eaves".into(),
                loudness: 0.1,
            });
        }
    }
    if !state.eaves.is_none() {
        audio.set_param(state.eaves, "wind", speed);
        audio.set_param(state.eaves, "houses", houses);
        audio.set_param(state.eaves, "inside", if inside { 1.0 } else { 0.0 });
        if !moaning {
            audio.stop(state.eaves, 4.0);
            state.eaves = VoiceId::NONE;
        }
    }
    // Recorded gale under it: from a room, or in the street.
    let level = if moaning { bed_level(speed) } else { 0.0 };
    crate::systems::keep_bed(
        &mut audio,
        &mut recordings,
        &mut state.inside_bed,
        INSIDE_BEDS,
        if inside { level } else { 0.0 },
        false,
    );
    crate::systems::keep_bed(
        &mut audio,
        &mut recordings,
        &mut state.street_bed,
        STREET_BEDS,
        if inside { 0.0 } else { 0.8 * level * houses },
        true,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn openings_rattle_harder_in_a_harder_wind_and_not_at_all_in_a_breeze() {
        assert_eq!(push(5.0, 1.0), 0.0);
        assert!(push(20.0, 1.0) > push(20.0, -1.0) && push(20.0, -1.0) > 0.0);
        let fs = 48_000.0;
        for kind in [
            Rattler::Glass,
            Rattler::Shutter { open: true },
            Rattler::Shutter { open: false },
            Rattler::Door,
        ] {
            let at = |p: f32| {
                let mut r = RattleSound::new(fs, kind, 5);
                r.set_param("push", p);
                r.push = p;
                let mut x = vec![0.0; (fs * 20.0) as usize];
                r.fill(&mut x);
                assert!(x.iter().all(|v| v.is_finite()), "{kind:?}");
                rms(&x)
            };
            let (calm, gale) = (at(0.0), at(1.0));
            assert!(calm < 1e-6, "{kind:?} {calm}");
            assert!(gale > 1e-3, "{kind:?} {gale}");
        }
        let mut e = EavesSound::new(fs, 2);
        e.set_param("wind", 20.0);
        e.set_param("houses", 1.0);
        e.wind = 20.0;
        e.houses = 1.0;
        let mut x = vec![0.0; (fs * 4.0) as usize * 2];
        e.fill(&mut x);
        assert!(rms(&x) > 1e-3, "{}", rms(&x));
    }
}
