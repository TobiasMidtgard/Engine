//! Bells: tower bells striking the hours across a town, a bell rung in alarm, hand bells and
//! ships' bells. Each strike rings the bell's own partials ([`BellSound`]), so a bell sounds
//! like a bell from the strike's clang down to the hum that hangs in the air for most of a
//! minute, and a big bell is deep and slow where a small one is bright and short.
//!
//! A game marks a bell with [`Bell`]. Where it marked none, an entity whose `Name` says it is
//! a bell ("bell tower", "belfry", "chapel bell", "bell crane", "ship's bell"; the word "bell"
//! on its own, not "Halfbell" or "bellows") gets one of the kind its name says. Bells that
//! keep the hours strike them on [`engine_world::GameClock`]'s hour, once for each hour (one
//! to twelve) from dawn to late evening; [`RingBell`] rings any bell (or a bell at a place)
//! as a game or a script wants: a toll, a peal, an alarm.
//!
//! The partials are those of a tuned church bell (hum, prime, minor-third tierce, quint,
//! nominal and the partials above, after Rossing's measurements of tuned bells and the
//! bellfounders' "true-harmonic" profile), each a pair of slightly different modes that beat
//! (the bell's warble). Decay is longest in the hum, shortest in the high partials, and
//! longer for bigger bells.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::GameClock;

use crate::dsp::{Biquad, Noise, Resonator};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// What kind of bell, and how big.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BellKind {
    /// A bell hung in a tower, frame or pylon and struck by a clapper or hammer.
    Tower,
    /// A ship's or harbour bell (a few kilograms to tens): bright, carries over water.
    Ship,
    /// A hand bell (under two kilograms).
    Hand,
}

/// A bell. `mass_kg` sets its note and how long it rings (a village church bell 300 to 800,
/// a great bell several tonnes, a ship's bell 10 to 30, a hand bell about 1). With `hours`
/// it strikes the hours from [`FIRST_HOUR`] to [`LAST_HOUR`].
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Bell {
    pub kind: BellKind,
    pub mass_kg: f32,
    pub hours: bool,
}

impl Bell {
    /// A town's tower bell that keeps the hours.
    pub const TOWER: Bell = Bell {
        kind: BellKind::Tower,
        mass_kg: 600.0,
        hours: true,
    };
    /// A chapel's smaller bell that keeps the hours.
    pub const CHAPEL: Bell = Bell {
        kind: BellKind::Tower,
        mass_kg: 180.0,
        hours: true,
    };
    pub const SHIP: Bell = Bell {
        kind: BellKind::Ship,
        mass_kg: 15.0,
        hours: false,
    };
    pub const HAND: Bell = Bell {
        kind: BellKind::Hand,
        mass_kg: 1.0,
        hours: false,
    };

    /// The bell an entity's name says it is, if it names a bell.
    pub fn from_name(name: &str) -> Option<Bell> {
        let n = name.to_ascii_lowercase().replace(['_', '-'], " ");
        let words: Vec<&str> = n
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '\'')
            .filter(|w| !w.is_empty())
            .collect();
        let has = |w: &str| words.contains(&w);
        if has("belfry") {
            return Some(Self::TOWER);
        }
        if !(has("bell") || has("bells")) {
            return None;
        }
        if ["rope", "pull", "button", "jar", "pepper", "boy", "hop"]
            .iter()
            .any(|w| has(w))
        {
            return None;
        }
        if has("ship's") || has("ships") || has("ship") || has("harbour") || has("harbor") {
            Some(Self::SHIP)
        } else if has("hand") || has("door") || has("shop") || has("cow") || has("sheep") {
            Some(Self::HAND)
        } else if has("chapel") || has("shrine") || has("small") {
            Some(Self::CHAPEL)
        } else {
            Some(Self::TOWER)
        }
    }

    /// Frequency of the nominal (the partial the ear takes for the bell's note), Hz: a
    /// 600 kg bell's nominal is near 440 Hz; it falls as the cube root of the mass.
    pub fn nominal_hz(&self) -> f32 {
        (440.0 * (600.0 / self.mass_kg.max(0.05)).cbrt()).clamp(90.0, 5_000.0)
    }

    /// How far a strike is heard, m.
    pub fn reach_m(&self) -> f32 {
        (60.0 * self.mass_kg.max(0.1).powf(0.4)).clamp(60.0, 1_800.0)
    }

    /// Seconds between hour strikes (a big bell swings slower).
    pub fn strike_gap_s(&self) -> f32 {
        (1.4 + 0.35 * self.mass_kg.max(1.0).log10()).clamp(1.0, 3.2)
    }
}

/// The first and last hours struck (from six in the morning to ten at night; at night the
/// bells keep quiet).
pub const FIRST_HOUR: u32 = 6;
pub const LAST_HOUR: u32 = 22;
/// The curfew (`script::curfew::BELL_H`, nine at night as in London's 1285 ordinances): the
/// tower bells strike the hour and then toll the curfew, slow, [`CURFEW_TOLLS`] times.
pub const CURFEW_HOUR: u32 = 21;
pub const CURFEW_TOLLS: u32 = 24;
/// The day bell at dawn (`script::curfew::DAWN_H`), when the curfew ends: a shorter toll and
/// no hour struck (the bells keep quiet until six).
pub const DAWN_HOUR: u32 = 5;
pub const DAWN_TOLLS: u32 = 12;

/// How a bell is rung.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ringing {
    /// `n` slow strikes (the hour, a toll).
    Toll(u32),
    /// Rung fast and on for `secs` (alarm, fire, the chain crews about to move a ward).
    Alarm { secs: f32 },
    /// Struck once.
    Once,
    /// The hour struck (`hour` strikes, 0 for none), a pause, then `tolls` slower strokes
    /// dying away at the end: the curfew at night, the day bell at dawn.
    Curfew { hour: u32, tolls: u32 },
}

/// Ring a bell: the `bell` entity's (a [`Bell`], or one named as a bell), or a bell of
/// `kind`/`mass_kg` at `position`.
#[derive(Message, Debug, Clone, Copy)]
pub struct RingBell {
    pub bell: Option<Entity>,
    pub position: DVec3,
    pub kind: Option<Bell>,
    pub ringing: Ringing,
}

impl engine_world::FollowsWorldShift for RingBell {
    fn follow(&mut self, s: &engine_world::WorldShift) {
        self.position = s.point(self.position);
    }
}

/// One partial of a tuned bell: its frequency over the prime's, its level at the strike
/// and its ring time over the nominal's.
const PARTIALS: [(f32, f32, f32); 12] = [
    (0.5, 0.40, 5.0),   // hum
    (1.0, 0.45, 2.6),   // prime (fundamental)
    (1.2, 0.60, 1.8),   // tierce (minor third)
    (1.5, 0.22, 1.3),   // quint
    (2.0, 1.00, 1.0),   // nominal
    (2.52, 0.40, 0.62), // deciem (major third)
    (2.67, 0.30, 0.55), // undeciem
    (3.0, 0.32, 0.45),  // duodeciem
    (4.0, 0.26, 0.3),   // upper octave
    (4.33, 0.16, 0.25),
    (5.0, 0.13, 0.2),
    (5.95, 0.09, 0.15),
];

/// Ring time of the nominal, s, at `mass_kg`: about 4 s for a hand bell, 12 for a 600 kg
/// tower bell, 18 for a great bell.
fn nominal_t60(kind: BellKind, mass_kg: f32) -> f32 {
    let t = 4.0 * mass_kg.max(0.1).powf(0.17);
    match kind {
        BellKind::Hand => t.min(6.0),
        _ => t.clamp(3.0, 22.0),
    }
}

/// A clapper's strike: a short, bright clang of metal on metal.
struct Clang {
    left: u32,
    level: f32,
    decay: f32,
    band: Biquad,
}

/// A bell ringing: modal synthesis of its partials, each a beating pair of modes, struck now
/// and then. Mono. Params `"strike"` (any value strikes once at that strength, 0..1).
pub struct BellSound {
    fs: f32,
    rng: Noise,
    modes: Vec<(Resonator, Resonator, f32, f32)>,
    kicks: Vec<f32>,
    kicked: bool,
    clang: Option<Clang>,
    clang_hz: f32,
    /// Strikes still to come: samples to the next and its strength.
    queue: Vec<(u32, f32)>,
    gain: f32,
    /// Samples since the last strike (the sound ends once it has rung out).
    since: u32,
    ring_out: u32,
}

impl BellSound {
    /// A bell of `kind` and `mass_kg`, rung `ringing`.
    pub fn new(fs: f32, bell: Bell, ringing: Ringing, seed: u64) -> Self {
        let mut rng = Noise::new(seed ^ 0x00BE_110F_703E);
        let nominal = bell.nominal_hz();
        let prime = nominal / 2.0;
        let t_nom = nominal_t60(bell.kind, bell.mass_kg);
        // A hand bell or ship's bell is thinner: its partials sit less true and its hum
        // is weaker.
        let (spread, hum) = match bell.kind {
            BellKind::Tower => (0.008, 1.0),
            BellKind::Ship => (0.02, 0.6),
            BellKind::Hand => (0.03, 0.35),
        };
        let modes = PARTIALS
            .iter()
            .enumerate()
            .filter(|(_, (r, _, _))| prime * r < fs * 0.45)
            .map(|(i, &(ratio, level, ring))| {
                let f = prime * ratio * (1.0 + rng.range(-spread, spread));
                // The two modes of a pair sit a fraction of a hertz to two apart.
                let beat = rng.range(0.25, 1.8) * (f / 440.0).sqrt();
                let t60 = (t_nom * ring).min(70.0);
                let level = if i == 0 { level * hum } else { level };
                (
                    Resonator::new(fs, f, t60),
                    Resonator::new(fs, f + beat, t60 * rng.range(0.85, 1.0)),
                    level,
                    rng.range(0.3, 0.9),
                )
            })
            .collect::<Vec<_>>();
        let kicks = vec![0.0; modes.len()];
        let gap = (bell.strike_gap_s() * fs) as u32;
        let mut queue = Vec::new();
        match ringing {
            Ringing::Once => queue.push((0, 1.0)),
            Ringing::Toll(n) => {
                for k in 0..n.max(1) {
                    queue.push((k * gap, rng.range(0.85, 1.0)));
                }
            }
            Ringing::Curfew { hour, tolls } => {
                for k in 0..hour {
                    queue.push((k * gap, rng.range(0.85, 1.0)));
                }
                // A pause of a few strokes, then the toll: slower, and the last few weaker as
                // the ringer tires and lets the rope go.
                let mut at = if hour > 0 { (hour + 3) * gap } else { 0 };
                for k in 0..tolls.max(1) {
                    let left = tolls - k;
                    let fade = if left <= 4 {
                        0.5 + 0.1 * left as f32
                    } else {
                        1.0
                    };
                    queue.push((at, rng.range(0.8, 0.95) * fade));
                    at += (gap as f32 * 1.5 * rng.range(0.96, 1.04)) as u32;
                }
            }
            Ringing::Alarm { secs } => {
                // Swung hard back and forth: a strike every half to two thirds of the toll gap.
                let fast = (gap as f32 * 0.4) as u32;
                let n = ((secs.max(1.0) * fs) as u32 / fast.max(1)).clamp(2, 400);
                let mut at = 0u32;
                for _ in 0..n {
                    queue.push((at, rng.range(0.7, 1.0)));
                    at += (fast as f32 * rng.range(0.85, 1.15)) as u32;
                }
            }
        }
        // Relative timing: each entry is samples after the previous one.
        let mut last = 0;
        for q in &mut queue {
            let at = q.0;
            q.0 = at - last;
            last = at;
        }
        queue.reverse();
        Self {
            fs,
            rng,
            modes,
            kicks,
            kicked: false,
            clang: None,
            clang_hz: (nominal * 5.5).min(fs * 0.4),
            queue,
            gain: 0.13,
            since: 0,
            ring_out: ((t_nom * 5.0).min(70.0) * fs) as u32,
        }
    }

    /// Strike the bell now at `strength` (0..1).
    pub fn strike(&mut self, strength: f32) {
        let s = strength.clamp(0.0, 1.0);
        // Each mode is set going at its level (a little more or less each strike) on the
        // next sample.
        for (k, (_, _, level, _)) in self.kicks.iter_mut().zip(&self.modes) {
            *k = s * *level * self.rng.range(0.85, 1.15);
        }
        self.kicked = true;
        self.clang = Some(Clang {
            left: (0.012 * self.fs) as u32,
            level: s * 0.5,
            decay: crate::dsp::decay_coef(self.fs, 0.012),
            band: Biquad::bandpass(self.fs, self.clang_hz * self.rng.range(0.8, 1.2), 1.2),
        });
        self.since = 0;
    }

    /// Strikes still to come.
    pub fn pending(&self) -> usize {
        self.queue.len()
    }
}

impl Sound for BellSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        for (i, o) in out.iter_mut().enumerate() {
            while let Some(&(wait, strength)) = self.queue.last() {
                if wait > 0 {
                    self.queue.last_mut().unwrap().0 -= 1;
                    break;
                }
                self.queue.pop();
                self.strike(strength);
            }
            let mut y = 0.0;
            if self.kicked {
                for ((a, b, _, pair), k) in self.modes.iter_mut().zip(&self.kicks) {
                    y += a.process(*k) + b.process(*k * *pair);
                }
                self.kicked = false;
            } else {
                for (a, b, _, _) in &mut self.modes {
                    y += a.process(0.0) + b.process(0.0);
                }
            }
            if let Some(c) = &mut self.clang {
                y += c.band.process(self.rng.white()) * c.level;
                c.level *= c.decay;
                c.left = c.left.saturating_sub(1);
                if c.left == 0 {
                    self.clang = None;
                }
            }
            // Strikes on a bell still ringing add up: keep the peaks soft.
            *o = (y * self.gain).tanh();
            self.since += 1;
            if self.queue.is_empty() && self.since > self.ring_out {
                return i + 1;
            }
        }
        out.len()
    }

    fn set_param(&mut self, name: &str, value: f32) {
        if name == "strike" {
            self.strike(value);
        }
    }
}

/// Most bells ringing at once.
const MAX_BELLS: usize = 6;

#[derive(Default)]
pub(crate) struct BellState {
    named: HashMap<Entity, Bell>,
    /// The hour last struck (game hours since the first midnight).
    last_hour: Option<i64>,
    ringing: Vec<(Entity, VoiceId)>,
}

/// Names given this frame to entities not marked as bells.
type NewNames<'w, 's> = Query<'w, 's, (Entity, &'static Name), (Added<Name>, Without<Bell>)>;

/// Strike the hours on the bells that keep them, and ring the bells games and scripts ask for.
#[allow(clippy::too_many_arguments)]
pub(crate) fn bell_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    clock: Option<Res<GameClock>>,
    marked: Query<(Entity, &GlobalTransform, &Bell)>,
    new_names: NewNames,
    placed: Query<&GlobalTransform>,
    mut rings: MessageReader<RingBell>,
    mut cues: MessageWriter<AudioCue>,
    mut state: Local<BellState>,
) {
    for (e, name) in &new_names {
        if let Some(b) = Bell::from_name(name.as_str()) {
            state.named.insert(e, b);
        }
    }
    state.named.retain(|e, _| placed.get(*e).is_ok());
    state.ringing.retain(|(_, id)| audio.is_playing(*id));
    let enabled = audio.is_running() && settings.bells;
    let mut asked: Vec<(Option<Entity>, DVec3, Bell, Ringing)> = Vec::new();
    for r in rings.read() {
        let found = r.bell.and_then(|e| {
            let t = placed.get(e).ok()?;
            let b = marked
                .get(e)
                .ok()
                .map(|m| *m.2)
                .or_else(|| state.named.get(&e).copied())?;
            Some((t.translation(), b))
        });
        let (p, b) = found.unwrap_or((r.position, r.kind.unwrap_or(Bell::TOWER)));
        asked.push((r.bell, p, b, r.ringing));
    }
    // The hour.
    if let Some(c) = clock.as_deref() {
        let hour = c.total_hours().floor() as i64;
        let new_hour = state.last_hour.is_some_and(|h| hour == h + 1);
        state.last_hour = Some(hour);
        let of_day = hour.rem_euclid(24) as u32;
        let curfew = of_day == CURFEW_HOUR || of_day == DAWN_HOUR;
        if new_hour && ((FIRST_HOUR..=LAST_HOUR).contains(&of_day) || curfew) {
            let strikes = match of_day % 12 {
                0 => 12,
                h => h,
            };
            let ringing = match of_day {
                CURFEW_HOUR => Ringing::Curfew {
                    hour: strikes,
                    tolls: CURFEW_TOLLS,
                },
                DAWN_HOUR => Ringing::Curfew {
                    hour: 0,
                    tolls: DAWN_TOLLS,
                },
                _ => Ringing::Toll(strikes),
            };
            let mut keepers: Vec<(Entity, DVec3, Bell)> = marked
                .iter()
                .filter(|(_, _, b)| b.hours)
                .map(|(e, t, b)| (e, t.translation(), *b))
                .collect();
            let mut named: Vec<(Entity, Bell)> = state
                .named
                .iter()
                .filter(|(e, b)| b.hours && marked.get(**e).is_err())
                .map(|(e, b)| (*e, *b))
                .collect();
            named.sort_by_key(|(e, _)| *e);
            for (e, b) in named {
                if let Ok(t) = placed.get(e) {
                    keepers.push((e, t.translation(), b));
                }
            }
            for (e, p, b) in keepers {
                // The curfew is the town's great bell's: a chapel only strikes its hour.
                let ringing = match ringing {
                    Ringing::Curfew { .. } if b.mass_kg < 300.0 => {
                        if of_day == DAWN_HOUR {
                            continue;
                        }
                        Ringing::Toll(strikes)
                    }
                    r => r,
                };
                asked.push((Some(e), p, b, ringing));
            }
        }
    }
    if !enabled {
        return;
    }
    let listener = audio.listener_position();
    asked.retain(|(_, p, b, _)| p.distance(listener) < b.reach_m() as f64);
    asked.sort_by(|a, b| a.1.distance(listener).total_cmp(&b.1.distance(listener)));
    for (e, p, b, ringing) in asked {
        if state.ringing.len() >= MAX_BELLS {
            break;
        }
        // A bell already ringing is struck again rather than doubled.
        if let Some(e) = e
            && let Some((_, id)) = state.ringing.iter().find(|(x, _)| *x == e)
            && ringing == Ringing::Once
        {
            audio.set_param(*id, "strike", 1.0);
            continue;
        }
        let fs = audio.sample_rate();
        let seed = audio.next_seed();
        let sound = BellSound::new(fs, b, ringing, seed);
        let id = audio.play_boxed(
            Box::new(sound),
            PlayOptions::at(p)
                .range(bell_ref_m(&b), b.reach_m())
                .reverb(0.45)
                .source(e),
        );
        if id.is_none() {
            continue;
        }
        cues.write(AudioCue {
            voice: id,
            position: Some(p),
            name: "bell".into(),
            loudness: 1.0,
        });
        state.ringing.push((e.unwrap_or(Entity::PLACEHOLDER), id));
    }
}

/// Distance at which a bell plays at its own level, m: a big bell is loud far out (a 600 kg
/// bell is near 95 dB at 5 m, far over a market crowd at 40 m).
fn bell_ref_m(b: &Bell) -> f32 {
    (1.0 + 2.0 * b.mass_kg.max(0.1).sqrt()).clamp(1.0, 80.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn render(s: &mut dyn Sound, secs: f32) -> Vec<f32> {
        let mut out = vec![0.0; (secs * FS) as usize];
        let mut n = 0;
        for c in out.chunks_mut(512) {
            let k = s.fill(c);
            n += k;
            if k < c.len() {
                break;
            }
        }
        out.truncate(n);
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    /// Strength of `hz` in `x` (one DFT bin).
    fn tone(x: &[f32], hz: f32) -> f32 {
        let w = std::f32::consts::TAU * hz / FS;
        let (mut re, mut im) = (0.0f32, 0.0f32);
        for (n, v) in x.iter().enumerate() {
            re += v * (w * n as f32).cos();
            im += v * (w * n as f32).sin();
        }
        (re * re + im * im).sqrt() / x.len() as f32
    }

    #[test]
    fn names_that_say_bell_are_bells_and_halfbell_is_not() {
        assert_eq!(Bell::from_name("bell tower"), Some(Bell::TOWER));
        assert_eq!(Bell::from_name("bell_crane"), Some(Bell::TOWER));
        assert_eq!(Bell::from_name("Belfry"), Some(Bell::TOWER));
        assert_eq!(Bell::from_name("chapel bell"), Some(Bell::CHAPEL));
        assert_eq!(Bell::from_name("ship's bell"), Some(Bell::SHIP));
        assert_eq!(Bell::from_name("shop door bell"), Some(Bell::HAND));
        for not in [
            "Halfbell",
            "Halfbell inn",
            "bellows",
            "belly",
            "bell rope",
            "Bellamy",
        ] {
            assert_eq!(Bell::from_name(not), None, "{not}");
        }
    }

    #[test]
    fn a_bell_rings_its_partials_and_its_hum_outlasts_its_clang() {
        let b = Bell::TOWER;
        let x = render(&mut BellSound::new(FS, b, Ringing::Once, 1), 20.0);
        let nominal = b.nominal_hz();
        let early = &x[(0.2 * FS) as usize..(1.2 * FS) as usize];
        let late = &x[(12.0 * FS) as usize..(13.0 * FS) as usize];
        // The nominal, the hum an octave under the prime and the minor-third tierce sound.
        for (hz, what) in [
            (nominal, "nominal"),
            (nominal / 4.0, "hum"),
            (nominal * 0.6, "tierce"),
        ] {
            let around = (-6..=6)
                .map(|k| tone(early, hz * (1.0 + k as f32 * 0.003)))
                .fold(0.0, f32::max);
            assert!(around > tone(early, hz * 1.37) * 4.0, "{what}");
        }
        // The high partials die first: late on, the hum is most of what is left.
        let hum_share = |x: &[f32]| {
            let hum = (-6..=6)
                .map(|k| tone(x, nominal / 4.0 * (1.0 + k as f32 * 0.003)))
                .fold(0.0, f32::max);
            hum / rms(x)
        };
        assert!(hum_share(late) > hum_share(early) * 2.0);
        assert!(x.iter().all(|v| v.is_finite()));
        assert!(x.iter().fold(0.0f32, |m, v| m.max(v.abs())) < 0.95);
    }

    #[test]
    fn a_big_bell_is_deeper_and_rings_longer_than_a_hand_bell() {
        assert!(Bell::TOWER.nominal_hz() < Bell::HAND.nominal_hz() / 4.0);
        let len = |b: Bell| render(&mut BellSound::new(FS, b, Ringing::Once, 2), 80.0).len();
        assert!(len(Bell::TOWER) > len(Bell::HAND) * 2);
        assert!(Bell::TOWER.reach_m() > Bell::HAND.reach_m() * 5.0);
    }

    #[test]
    fn the_curfew_strikes_the_hour_then_tolls_slower_and_dies_away() {
        let b = Bell::TOWER;
        let gap = b.strike_gap_s();
        let mut s = BellSound::new(FS, b, Ringing::Curfew { hour: 2, tolls: 6 }, 4);
        assert_eq!(s.pending(), 8);
        // Strikes still to come after `secs` more.
        let mut after = |secs: f32| {
            render(&mut s, secs);
            s.pending()
        };
        // The hour's two strikes, then a pause of three strokes...
        assert_eq!(after(gap * 4.5), 6);
        // ... the first toll ...
        assert_eq!(after(gap * 0.7), 5);
        // ... and the next half as long again as the hour's gap after it.
        assert_eq!(after(gap * 1.2), 5);
        assert_eq!(after(gap * 0.5), 4);
        let x = render(&mut s, gap * 8.0);
        assert_eq!(s.pending(), 0);
        assert!(x.iter().fold(0.0f32, |m, v| m.max(v.abs())) < 0.95);
    }

    #[test]
    fn the_hour_is_struck_once_per_hour() {
        // Five o'clock: five strikes, a toll's gap apart.
        let b = Bell::CHAPEL;
        let x = render(&mut BellSound::new(FS, b, Ringing::Toll(5), 3), 14.0);
        let gap = b.strike_gap_s();
        let h = (0.01 * FS) as usize;
        let env: Vec<f32> = x.chunks(h).map(rms).collect();
        // A strike is a jump in level, the first at the start (one per 0.3 s at most).
        let mut onsets = 1;
        let mut last = 0;
        for i in 1..env.len() {
            if env[i] > env[i - 1] * 1.6 && env[i] > 0.01 && i - last > 30 {
                onsets += 1;
                last = i;
            }
        }
        assert!(x.iter().fold(0.0f32, |m, v| m.max(v.abs())) < 0.95);
        assert_eq!(onsets, 5, "gap {gap}");
    }
}
