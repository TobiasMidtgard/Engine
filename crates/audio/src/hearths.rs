//! Fires people keep lit: hearths, kitchen fires, braziers, campfires and bonfires. Each one
//! near the listener is heard where it burns ([`HearthSound`]): the flames' soft roar and
//! crackle, sap hissing out of a log, now and then a log settling with a knock, a shower of
//! embers and a brief flare, and in a chimney the draft breathing low.
//!
//! A game marks one with [`Hearth`]. Where it marked none, an entity whose `Name` says it is
//! a lit fire ("tavern hearth fire", "farmhouse hearth glow", "kitchen fire", "fireplace",
//! "campfire", "bonfire", "brazier") gets one of that kind, so the fires already in a scene
//! are heard without changes to it; two names for one fire (its flames and its glow) are one
//! hearth. Fires that spread and consume ([`engine_world::Combustible`]) are the fire
//! ambience's (`fires.rs`), not these.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::Indoors;

use crate::ambience::FireSound;
use crate::dsp::{Biquad, Noise, OnePole, Resonator, decay_coef};
use crate::layers::{Layer, Layered};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// A recording of logs burning in an open fireplace, under each hearth's synthesis (each
/// starting somewhere else in it).
pub const HEARTH_BED: &str = "fetched/audio/ambience/fire/juskiddink_fireplace_215658.ogg";

/// A fire kept lit. `size_m2` is the area in flames (a hearth about 0.35, a campfire 1, a
/// bonfire 4); `chimney` is a fireplace drawing up a flue (its draft is heard). Set `lit`
/// false to put it out.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Hearth {
    pub size_m2: f32,
    pub chimney: bool,
    pub lit: bool,
}

impl Hearth {
    /// A fireplace or kitchen hearth.
    pub const FIREPLACE: Hearth = Hearth {
        size_m2: 0.35,
        chimney: true,
        lit: true,
    };
    pub const BRAZIER: Hearth = Hearth {
        size_m2: 0.2,
        chimney: false,
        lit: true,
    };
    pub const CAMPFIRE: Hearth = Hearth {
        size_m2: 1.0,
        chimney: false,
        lit: true,
    };
    pub const BONFIRE: Hearth = Hearth {
        size_m2: 4.0,
        chimney: false,
        lit: true,
    };

    /// The fire an entity's name says it is, if it says it is a lit fire.
    pub fn from_name(name: &str) -> Option<Hearth> {
        let n = name.to_ascii_lowercase();
        if [
            "smoke", "spot", "lean", "stool", "sword", "ash", "unlit", "cold",
        ]
        .iter()
        .any(|w| n.contains(w))
        {
            return None;
        }
        if n.contains("bonfire") {
            Some(Self::BONFIRE)
        } else if n.contains("campfire") || n.contains("camp fire") {
            Some(Self::CAMPFIRE)
        } else if n.contains("brazier") {
            Some(Self::BRAZIER)
        } else if n.contains("hearth fire")
            || n.contains("hearth glow")
            || n.contains("kitchen fire")
            || n.contains("fireplace")
        {
            Some(Self::FIREPLACE)
        } else {
            None
        }
    }

    /// How far it is heard, m.
    pub fn reach_m(&self) -> f32 {
        (14.0 + 10.0 * self.size_m2.max(0.0).sqrt()).min(45.0)
    }
}

/// A hearth over the fire synthesis's own level: a fireplace in a quiet room crackles at
/// about 45 dB(A) from 2 m, some 10 to 15 dB under footsteps on its floor.
const HEARTH_GAIN: f32 = 2.5;

/// Fires closer than this (m) are one fire (a hearth's flames and its glow).
const SAME_FIRE_M: f64 = 1.5;
/// Most hearths heard at once (the nearest).
const MAX_HEARTHS: usize = 4;

/// Seconds between a settling log and the next, at the least and on average beyond that.
const SETTLE_MIN_S: f32 = 25.0;
const SETTLE_MEAN_S: f32 = 50.0;
/// The same for sap hissing out of a log.
const HISS_MIN_S: f32 = 15.0;
const HISS_MEAN_S: f32 = 35.0;

/// A knock of wood on wood or on the hearth stone as a log rolls: a short noise burst
/// through two body modes.
struct Knock {
    delay: u32,
    burst: f32,
    burst_decay: f32,
    color: Biquad,
    modes: [Resonator; 2],
}

/// An ember's tick as it falls through the grate or hits the stone.
struct Tick {
    delay: u32,
    mode: Resonator,
    kick: f32,
}

/// Sap or water boiling out of a log end: a narrow, wavering whistle-hiss.
struct Hiss {
    band: Biquad,
    fc: f32,
    t: u32,
    attack: u32,
    hold: u32,
    release: u32,
    amp: f32,
    wobble: f32,
}

/// A fire kept lit: [`FireSound`] at the hearth's size with the life of a fire someone tends.
/// Mono. Params `"size"` (m², 0 puts it out) and `"chimney"` (0 or 1).
pub struct HearthSound {
    fs: f32,
    rng: Noise,
    fire: FireSound,
    size: f32,
    chimney: f32,
    /// Flare after a settle: the fire's size is this much over its own, easing back.
    flare: f32,
    flare_decay: f32,
    knocks: Vec<Knock>,
    ticks: Vec<Tick>,
    hiss: Option<Hiss>,
    next_settle: u32,
    next_hiss: u32,
    draft: Biquad,
    draft_swell: OnePole,
    draft_lfo: f32,
    t: u32,
}

impl HearthSound {
    pub fn new(fs: f32, size: f32, chimney: bool, seed: u64) -> Self {
        let mut rng = Noise::new(seed ^ 0x4ea7);
        let mut fire = FireSound::new(fs, seed);
        fire.set_param("size", size);
        let next_settle = ((SETTLE_MIN_S * rng.range(0.2, 1.0)) * fs) as u32;
        let next_hiss = ((HISS_MIN_S * rng.range(0.3, 1.0)) * fs) as u32;
        Self {
            fs,
            rng,
            fire,
            size: size.max(0.0),
            chimney: if chimney { 1.0 } else { 0.0 },
            flare: 0.0,
            flare_decay: decay_coef(fs, 6.0),
            knocks: Vec::new(),
            ticks: Vec::new(),
            hiss: None,
            next_settle,
            next_hiss,
            draft: Biquad::lowpass(fs, 70.0, 0.7),
            draft_swell: OnePole::new(fs, 0.25),
            draft_lfo: 0.0,
            t: 0,
        }
    }

    /// Loudness of the fire's own sound at its reference distance (linear).
    pub fn level(size: f32) -> f32 {
        FireSound::level(size)
    }

    /// A log settles: it knocks once to three times as it rolls, embers shower through the
    /// grate, and the fire flares as air gets under it.
    fn settle(&mut self) {
        let fs = self.fs;
        let r = &mut self.rng;
        let knocks = 1 + (r.uniform() * 2.99) as usize;
        let mut at = 0.0;
        for k in 0..knocks {
            let heavy = k == 0;
            let f = if heavy {
                r.range(90.0, 150.0)
            } else {
                r.range(240.0, 520.0)
            };
            self.knocks.push(Knock {
                delay: (at * fs) as u32,
                burst: if heavy { 1.0 } else { r.range(0.35, 0.7) },
                burst_decay: decay_coef(fs, r.range(0.008, 0.02)),
                color: Biquad::lowpass(fs, if heavy { 900.0 } else { 2_200.0 }, 0.7),
                modes: [
                    Resonator::new(fs, f, if heavy { 0.14 } else { 0.06 }),
                    Resonator::new(fs, f * r.range(2.3, 2.9), 0.04),
                ],
            });
            at += r.range(0.07, 0.22);
        }
        // Embers: a few dozen ticks, thick at first, thinning over a second and a half.
        let n = r.range(14.0, 40.0) as usize;
        for _ in 0..n {
            let u = r.uniform();
            let when = at * 0.5 + 1.6 * u * u;
            self.ticks.push(Tick {
                delay: (when * fs) as u32,
                mode: Resonator::new(fs, r.range(2_800.0, 8_500.0), r.range(0.006, 0.02)),
                kick: r.range(0.1, 0.45) * (1.0 - u * 0.6),
            });
        }
        self.flare = r.range(0.5, 1.1);
        self.next_settle =
            ((SETTLE_MIN_S + r.exp_interval(1.0 / (SETTLE_MEAN_S - SETTLE_MIN_S))) * fs) as u32;
    }

    fn start_hiss(&mut self) {
        let fs = self.fs;
        let r = &mut self.rng;
        let fc = r.range(2_300.0, 4_800.0);
        self.hiss = Some(Hiss {
            band: Biquad::bandpass(fs, fc, 9.0),
            fc,
            t: 0,
            attack: (r.range(0.3, 1.0) * fs) as u32,
            hold: (r.range(1.5, 5.0) * fs) as u32,
            release: (r.range(0.6, 1.5) * fs) as u32,
            amp: r.range(0.5, 1.0),
            wobble: r.range(2.0, 6.0),
        });
        self.next_hiss =
            ((HISS_MIN_S + r.exp_interval(1.0 / (HISS_MEAN_S - HISS_MIN_S))) * fs) as u32;
    }
}

impl Sound for HearthSound {
    fn set_param(&mut self, name: &str, value: f32) {
        match name {
            "size" => self.size = value.max(0.0),
            "chimney" => self.chimney = value.clamp(0.0, 1.0),
            _ => {}
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        let n = out.len();
        // The fire, flaring after a settle.
        self.fire.set_param("size", self.size * (1.0 + self.flare));
        self.fire.fill(out);
        self.flare *= self.flare_decay.powi(n as i32);
        if self.size <= 0.0 {
            return n;
        }
        let level = Self::level(self.size);
        // Events scale with the fire, as its own crackle does.
        let knock_amp = level * 0.3;
        let tick_amp = level * 0.15;
        let hiss_amp = level * 0.06;
        let draft_amp = level * 0.5 * self.chimney;
        let lfo_step = std::f32::consts::TAU * 0.07 / fs;
        for o in out.iter_mut() {
            self.t = self.t.wrapping_add(1);
            if self.next_settle == 0 {
                self.settle();
            } else {
                self.next_settle -= 1;
            }
            if self.hiss.is_none() {
                if self.next_hiss == 0 {
                    self.start_hiss();
                } else {
                    self.next_hiss -= 1;
                }
            }
            let mut s = 0.0;
            for k in &mut self.knocks {
                if k.delay > 0 {
                    k.delay -= 1;
                    continue;
                }
                let x = k.color.process(self.rng.white() * k.burst);
                k.burst *= k.burst_decay;
                s += (k.modes[0].process(x) + 0.5 * k.modes[1].process(x)) * knock_amp;
            }
            for tk in &mut self.ticks {
                if tk.delay > 0 {
                    tk.delay -= 1;
                    continue;
                }
                s += tk.mode.process(tk.kick) * tick_amp;
                tk.kick = 0.0;
            }
            if let Some(h) = &mut self.hiss {
                let env = if h.t < h.attack {
                    h.t as f32 / h.attack as f32
                } else if h.t < h.attack + h.hold {
                    1.0
                } else {
                    1.0 - (h.t - h.attack - h.hold) as f32 / h.release as f32
                };
                if h.t % 64 == 0 {
                    let w = (h.t as f32 / fs * h.wobble * std::f32::consts::TAU).sin();
                    h.band
                        .retune(Biquad::bandpass(fs, h.fc * (1.0 + 0.04 * w), 9.0));
                }
                s += h.band.process(self.rng.white()) * env.max(0.0) * h.amp * hiss_amp * 4.0;
                h.t += 1;
            }
            if self
                .hiss
                .as_ref()
                .is_some_and(|h| h.t >= h.attack + h.hold + h.release)
            {
                self.hiss = None;
            }
            if draft_amp > 0.0 {
                self.draft_lfo = (self.draft_lfo + lfo_step) % std::f32::consts::TAU;
                let swell = 0.6
                    + 0.25 * self.draft_lfo.sin()
                    + 2.5 * self.draft_swell.process(self.rng.white()).abs();
                s += self.draft.process(self.rng.white()) * swell * draft_amp * 3.0;
            }
            *o = (*o + s) * HEARTH_GAIN;
        }
        self.knocks
            .retain(|k| k.delay > 0 || k.burst > 1e-4 || !k.modes[0].quiet());
        self.ticks.retain(|t| t.delay > 0 || !t.mode.quiet());
        n
    }
}

/// Names given since the last look, on entities the game marked no [`Hearth`].
type NewNames = (Added<Name>, Without<Hearth>);

/// The RMS a recorded fireplace plays at under a hearth of `size` m²: about the synthesis's
/// own, so each brings half the sound.
pub fn bed_rms(size: f32) -> f32 {
    HearthSound::level(size) * 0.1 * HEARTH_GAIN
}

/// A hearth that is heard, and what it was last told.
struct Playing {
    entity: Entity,
    id: VoiceId,
    sent: (f32, bool),
}

#[derive(Default)]
pub(crate) struct HearthState {
    /// Fires found by name (entity, the fire it is).
    named: HashMap<Entity, Hearth>,
    playing: Vec<Playing>,
}

/// Every lit hearth near the listener, the nearest [`MAX_HEARTHS`], each as one
/// [`HearthSound`] with the recorded fireplace under it when that is fetched.
#[allow(clippy::too_many_arguments)]
pub(crate) fn hearth_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    marked: Query<(Entity, &GlobalTransform, &Hearth)>,
    new_names: Query<(Entity, &Name), NewNames>,
    placed: Query<&GlobalTransform>,
    indoors: Option<Res<Indoors>>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
    mut state: Local<HearthState>,
) {
    for (e, name) in &new_names {
        if let Some(h) = Hearth::from_name(name.as_str()) {
            state.named.insert(e, h);
        }
    }
    let listener = audio.listener_position();
    let enabled = audio.is_running() && settings.hearths;
    // Every lit fire: the game's own first, then those found by name, one per fire.
    let mut fires: Vec<(Entity, DVec3, Hearth)> = marked
        .iter()
        .filter(|(_, _, h)| h.lit && h.size_m2 > 0.0)
        .map(|(e, t, h)| (e, t.translation(), *h))
        .collect();
    let gone: Vec<Entity> = state
        .named
        .keys()
        .copied()
        .filter(|e| placed.get(*e).is_err() || marked.get(*e).is_ok())
        .collect();
    for e in gone {
        state.named.remove(&e);
    }
    let mut named: Vec<(Entity, Hearth)> = state.named.iter().map(|(e, h)| (*e, *h)).collect();
    named.sort_by_key(|(e, _)| *e);
    for (e, h) in named {
        let Ok(t) = placed.get(e) else { continue };
        let p = t.translation();
        if fires.iter().all(|(_, q, _)| q.distance(p) > SAME_FIRE_M) {
            fires.push((e, p, h));
        }
    }
    // The nearest few in reach.
    fires.retain(|(_, p, h)| p.distance(listener) < h.reach_m() as f64);
    fires.sort_by(|a, b| a.1.distance(listener).total_cmp(&b.1.distance(listener)));
    fires.truncate(MAX_HEARTHS);
    state.playing.retain(|p| {
        let keep = enabled && audio.is_playing(p.id) && fires.iter().any(|f| f.0 == p.entity);
        if !keep {
            audio.stop(p.id, 1.5);
        }
        keep
    });
    if !enabled {
        return;
    }
    // Loading: wait for it rather than start without it.
    let Some(bed) = recordings.get(HEARTH_BED) else {
        return;
    };
    for (e, p, h) in fires {
        // A fireplace draws only indoors; the same fire in the open has no flue.
        let chimney = h.chimney
            && indoors
                .as_ref()
                .is_none_or(|i| i.room_at(p).is_some_and(|r| r.indoor));
        let params = (h.size_m2, chimney);
        if let Some(pl) = state.playing.iter_mut().find(|x| x.entity == e) {
            if pl.sent != params {
                audio.set_param(pl.id, "size", params.0);
                audio.set_param(pl.id, "chimney", if chimney { 1.0 } else { 0.0 });
                pl.sent = params;
            }
            continue;
        }
        let fs = audio.sample_rate();
        let seed = audio.next_seed();
        let hearth = HearthSound::new(fs, h.size_m2, chimney, seed);
        let level = HearthSound::level(h.size_m2);
        let sound: Box<dyn Sound> = match bed.as_ref().and_then(|rec| {
            let start = (seed % 1000) as f32 / 1000.0 * rec.secs * 0.8;
            rec.open(fs, start, Some(0.0))
                .map(|s| (s, rec.gain_for(bed_rms(h.size_m2))))
        }) {
            Some((stream, gain)) => {
                Box::new(Layered::new(hearth, fs).with(Layer::new(stream).gain(gain)))
            }
            None => Box::new(hearth),
        };
        let id = audio.play_boxed(
            sound,
            PlayOptions::at(p)
                .range(1.0, h.reach_m())
                .reverb(0.3)
                .source(Some(e))
                .no_propagation_delay()
                .fade_in(1.5),
        );
        if id.is_none() {
            continue;
        }
        cues.write(AudioCue {
            voice: id,
            position: Some(p),
            name: "hearth".into(),
            loudness: (level * 2.0).min(1.0),
        });
        state.playing.push(Playing {
            entity: e,
            id,
            sent: params,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn render(s: &mut dyn Sound, secs: f32) -> Vec<f32> {
        let mut out = vec![0.0; (secs * FS) as usize];
        for c in out.chunks_mut(512) {
            s.fill(c);
        }
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn names_that_say_a_fire_is_lit_are_hearths() {
        assert_eq!(
            Hearth::from_name("tavern hearth fire"),
            Some(Hearth::FIREPLACE)
        );
        assert_eq!(
            Hearth::from_name("farmhouse hearth glow"),
            Some(Hearth::FIREPLACE)
        );
        assert_eq!(
            Hearth::from_name("tavern kitchen fire"),
            Some(Hearth::FIREPLACE)
        );
        assert_eq!(Hearth::from_name("Campfire"), Some(Hearth::CAMPFIRE));
        assert_eq!(Hearth::from_name("camp brazier"), Some(Hearth::BRAZIER));
        for not in [
            "tavern hearth",
            "hearth sword",
            "hearth stool spot",
            "tavern hearth lean",
            "torch smoke",
            "tavern kitchen hearth spot",
            "cold campfire ash",
        ] {
            assert_eq!(Hearth::from_name(not), None, "{not}");
        }
    }

    /// A hearth is a fire at its size, and it lives: in two minutes a log settles (a knock
    /// louder than the crackle around it) and sap hisses; a chimney adds low draft; put out,
    /// it is silent.
    #[test]
    fn a_hearth_crackles_settles_and_draws() {
        let mut open = HearthSound::new(FS, 0.35, false, 3);
        let mut flue = HearthSound::new(FS, 0.35, true, 3);
        let a = render(&mut open, 120.0);
        let b = render(&mut flue, 120.0);
        let level = HearthSound::level(0.35);
        let r = rms(&a) / HEARTH_GAIN;
        // (The fire's own RMS is about a tenth of its nominal level.)
        assert!(r > level * 0.05 && r < level * 0.5, "rms {r} level {level}");
        // A settle: some 50 ms window well over the median.
        let w = (0.05 * FS) as usize;
        let mut win: Vec<f32> = a.chunks(w).map(rms).collect();
        let peak = win.iter().cloned().fold(0.0, f32::max);
        win.sort_by(f32::total_cmp);
        let median = win[win.len() / 2];
        assert!(peak > median * 3.0, "peak {peak} median {median}");
        // The flue's draft: more energy below 100 Hz.
        let low = |x: &[f32]| {
            let mut f = Biquad::lowpass(FS, 100.0, 0.7);
            rms(&x.iter().map(|v| f.process(*v)).collect::<Vec<_>>())
        };
        assert!(low(&b) > low(&a) * 1.2, "{} {}", low(&b), low(&a));
        // Out.
        flue.set_param("size", 0.0);
        render(&mut flue, 3.0);
        assert!(rms(&render(&mut flue, 1.0)) < level * 0.01);
    }

    #[test]
    fn bigger_fires_are_heard_further() {
        assert!(Hearth::BRAZIER.reach_m() < Hearth::FIREPLACE.reach_m() + 1.0);
        assert!(Hearth::FIREPLACE.reach_m() < Hearth::CAMPFIRE.reach_m());
        assert!(Hearth::CAMPFIRE.reach_m() < Hearth::BONFIRE.reach_m());
    }
}
