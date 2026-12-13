//! The road, heard: a trip between signposts in the RPG.
//!
//! The game darkens the screen, sets the party down at the far signpost and tells the story
//! (`travel`, or `waylaid` with `item` "robbers" or "wolves"; `amount` the hours on the road),
//! holds the dark with the words of where you are, then clears ([`HOLD_S`], [`CLEAR_S`], from
//! `games/rpg/src/travel.rs`). While it is dark the world drains away under the party's steps on
//! the road, which fade into the distance as the hours pass in a breath of wind, and come back
//! close as you arrive and stop. Waylaid, the steps break off at a twig's snap; robbers whistle
//! and break cover with a cry as the screen clears; wolves howl, and another answers.

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;

use crate::alarm::{self, Alarm};
use crate::daze::Daze;
use crate::dsp::{Biquad, Noise};
use crate::foley::Foley;
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound};

/// The dark held after arriving, then its clearing, s (the game's).
pub const HOLD_S: f64 = 2.8;
pub const CLEAR_S: f64 = 1.5;
/// How deep the world is muffled in the dark (1: the daze's murmur).
const DEEP: f32 = 0.75;
/// How quickly it drains away once the party is set down, s.
const DRAIN_S: f64 = 0.35;

/// How a trip ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trip {
    Arrived,
    Robbers,
    Wolves,
}

impl Trip {
    pub fn of(kind: &str, item: &str) -> Option<Trip> {
        match kind {
            "travel" => Some(Trip::Arrived),
            "waylaid" if item.contains("wolf") || item.contains("wolves") => Some(Trip::Wolves),
            "waylaid" => Some(Trip::Robbers),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Trip::Arrived => "road.arrived",
            Trip::Robbers => "road.robbers",
            Trip::Wolves => "road.wolves",
        }
    }
}

/// How muffled the world is `t` s after the party is set down.
pub fn veil_at(t: f64) -> f32 {
    if t < 0.0 {
        0.0
    } else if t < DRAIN_S {
        DEEP * (t / DRAIN_S) as f32
    } else if t < HOLD_S {
        DEEP
    } else if t < HOLD_S + CLEAR_S {
        let x = ((t - HOLD_S) / CLEAR_S) as f32;
        DEEP * (1.0 - x * x * (3.0 - 2.0 * x))
    } else {
        0.0
    }
}

/// A footfall on a dirt road: the crunch of grit and the thud of a heel.
fn step(f: &mut Foley, fs: f32, at: f32, amp: f32, dull: f32) {
    let hz = 1_400.0 * (1.0 - 0.6 * dull);
    let s = f.burst(at, 0.07, Biquad::bandpass(fs, hz, 0.9), amp * 0.5, 0.004);
    s.grains = 0.5;
    f.burst(at, 0.05, Biquad::lowpass(fs, 220.0, 0.8), amp, 0.003);
}

/// A human two-note whistle, the robbers' signal.
struct Whistle {
    fs: f32,
    t: f32,
    phase: f32,
    at: f32,
}

impl Whistle {
    fn sample(&mut self, rng: &mut Noise) -> f32 {
        let x = self.t - self.at;
        self.t += 1.0 / self.fs;
        if !(0.0..0.7).contains(&x) {
            return 0.0;
        }
        // Up to the first note, a gap, a sharp rise to the second.
        let (hz, env) = if x < 0.28 {
            (
                1_700.0 + 500.0 * (x / 0.08).min(1.0),
                (x / 0.02).min(1.0) * (1.0 - x / 0.3).max(0.0).sqrt(),
            )
        } else if x < 0.34 {
            (2_200.0, 0.0)
        } else {
            let y = x - 0.34;
            (
                2_000.0 + 900.0 * (y / 0.1).min(1.0),
                (y / 0.015).min(1.0) * (1.0 - y / 0.36).max(0.0).sqrt(),
            )
        };
        self.phase = (self.phase + hz / self.fs) % 1.0;
        let breath = (rng.uniform() * 2.0 - 1.0) * 0.08;
        ((self.phase * std::f32::consts::TAU).sin() + breath) * env * 0.22
    }
}

/// The trip heard in the dark: steps, the hours in the wind, and the ending.
pub struct Road {
    foley: Foley,
    wind: Biquad,
    wind_env: f32,
    t: f32,
    fs: f32,
    rng: Noise,
    whistle: Option<Whistle>,
    /// When the wind is at its height and gone, s.
    wind_peak: f32,
    wind_end: f32,
}

impl Road {
    /// `hours` on the road; `walkers` in the party (you and your companions).
    pub fn new(fs: f32, trip: Trip, hours: f32, walkers: usize, seed: u64) -> Self {
        let mut rng = Noise::new(seed | 1);
        let mut f = Foley::new(fs, Noise::new(seed ^ 0x524F_4144));
        let walkers = walkers.clamp(1, 4);
        let pace = rng.range(0.52, 0.58);
        // A longer road fades farther before you arrive.
        let far = (hours / 6.0).clamp(0.3, 1.0);
        let broken = trip != Trip::Arrived;
        let fade_to = if broken { 1.6 } else { 2.3 };
        let mut t = 0.0;
        while t < fade_to {
            let x = t / fade_to;
            let amp = 0.5 * (1.0 - far * 0.85 * x);
            for w in 0..walkers {
                let lag = w as f32 * rng.range(0.13, 0.22);
                step(
                    &mut f,
                    fs,
                    t + lag,
                    amp * if w == 0 { 1.0 } else { 0.6 },
                    x * far,
                );
            }
            t += pace;
        }
        if broken {
            // A twig snaps under a foot ahead; the steps stop.
            f.strike(
                1.75,
                0.0005,
                0.6,
                crate::foley::modes(fs, 2_100.0, &[(1.0, 0.04, 1.0), (2.3, 0.03, 0.5)]),
            );
            f.burst(1.75, 0.04, Biquad::highpass(fs, 2_500.0, 0.7), 0.25, 0.001);
        } else {
            // Arriving: the steps come back close, slow, and stop with a scuff.
            let mut t = 2.45;
            for k in 0..3 {
                step(&mut f, fs, t, 0.45 + 0.05 * k as f32, 0.0);
                t += pace * (1.0 + 0.15 * k as f32);
            }
            let s = f.burst(
                t - 0.1,
                0.18,
                Biquad::bandpass(fs, 1_100.0, 0.7),
                0.12,
                0.02,
            );
            s.grains = 0.7;
        }
        let end = (HOLD_S + CLEAR_S) as f32 + 0.3;
        f.last(end);
        let whistle = (trip == Trip::Robbers).then_some(Whistle {
            fs,
            t: 0.0,
            phase: 0.0,
            at: 2.25,
        });
        Self {
            foley: f,
            wind: Biquad::bandpass(fs, 380.0, 0.6),
            wind_env: 0.0,
            t: 0.0,
            fs,
            rng: Noise::new(seed ^ 0x5749_4E44),
            whistle,
            wind_peak: 1.3 + 0.4 * far,
            wind_end: if broken { 2.0 } else { 3.2 },
        }
    }
}

impl Sound for Road {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let n = self.foley.fill(out);
        let dt = 1.0 / self.fs;
        for (i, o) in out[..n].iter_mut().enumerate() {
            let t = self.t;
            self.t += dt;
            // The hours passing: a breath of wind swelling and gone, its pitch wandering.
            let want = if t < self.wind_peak {
                (t / self.wind_peak).powf(1.5)
            } else {
                (1.0 - (t - self.wind_peak) / (self.wind_end - self.wind_peak).max(0.1)).max(0.0)
            };
            self.wind_env += (want - self.wind_env) * 0.0005;
            if i % 64 == 0 {
                let hz = 300.0 + 160.0 * (t * 1.7).sin() + 60.0 * (t * 4.3).sin();
                self.wind.retune(Biquad::bandpass(self.fs, hz, 0.6));
            }
            let w = self.wind.process(self.rng.uniform() * 2.0 - 1.0);
            *o += w * self.wind_env * 0.25;
            if let Some(wh) = &mut self.whistle {
                *o += wh.sample(&mut self.rng);
            }
        }
        n
    }
}

/// The trip being heard: when the party was set down.
#[derive(Resource, Debug, Default)]
pub(crate) struct Roads {
    since: Option<f64>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn road_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    named: Query<(Entity, &GlobalTransform), With<Name>>,
    mut state: ResMut<Roads>,
    mut daze: ResMut<Daze>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.real_elapsed_secs_f64();
    let running = audio.is_running() && settings.road;
    for s in stories.read() {
        let Some(trip) = Trip::of(&s.kind, &s.item) else {
            continue;
        };
        if !running {
            continue;
        }
        state.since = Some(now);
        let fs = audio.sample_rate();
        let seed = audio.next_seed();
        let wait = audio.is_offline();
        // You and whoever walks with you (the companions set down beside you).
        let hero = s
            .actor
            .and_then(|e| places.get(e).ok())
            .map(|t| t.translation());
        let walkers = 1 + hero.map_or(0, |h| {
            named
                .iter()
                .filter(|(e, t)| Some(*e) != s.actor && t.translation().distance(h) < 5.0)
                .count()
        });
        let road = Road::new(fs, trip, s.amount as f32, walkers, seed);
        let id = audio.play_boxed(Box::new(road), PlayOptions::ui().gain_db(2.0));
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: None,
                name: trip.name().into(),
                loudness: 0.3,
            });
        }
        // The trouble on the road, ahead of you as the screen clears.
        let ahead: Option<Box<dyn Sound>> = match trip {
            Trip::Arrived => None,
            Trip::Robbers => Some(Box::new(alarm::sound(Alarm::Ambush, fs, seed ^ 0xA3B))),
            Trip::Wolves => Some(crate::animal::close_call(
                fs,
                "wolf",
                "howl",
                seed,
                &mut recordings,
                wait,
            )),
        };
        if let Some(sound) = ahead {
            let at =
                hero.unwrap_or_else(|| audio.listener_position()) + DVec3::new(0.0, 1.0, -18.0);
            let id = audio.play_boxed(
                sound,
                PlayOptions::at(at)
                    .range(4.0, 120.0)
                    .reverb(0.4)
                    .delay(if trip == Trip::Wolves { 2.5 } else { 2.85 }),
            );
            if !id.is_none() {
                cues.write(AudioCue {
                    voice: id,
                    position: Some(at),
                    name: if trip == Trip::Wolves {
                        "road.howl"
                    } else {
                        "road.ambush"
                    }
                    .into(),
                    loudness: 0.5,
                });
            }
            if trip == Trip::Wolves {
                // Another answers, farther off.
                let answer = crate::animal::close_call(
                    fs,
                    "wolf",
                    "howl",
                    seed ^ 0x77,
                    &mut recordings,
                    wait,
                );
                let far = at + DVec3::new(-40.0, 0.0, -50.0);
                audio.play_boxed(
                    answer,
                    PlayOptions::at(far)
                        .range(4.0, 160.0)
                        .reverb(0.5)
                        .delay(4.4),
                );
            }
        }
    }
    daze.veil = match state.since {
        Some(t0) if running => {
            let t = now - t0;
            if t > HOLD_S + CLEAR_S + 0.2 {
                state.since = None;
            }
            veil_at(t)
        }
        _ => {
            state.since = None;
            0.0
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_veil_drains_holds_and_clears_with_the_screen() {
        assert_eq!(veil_at(-1.0), 0.0);
        assert!((veil_at(1.0) - DEEP).abs() < 1e-6);
        assert!(veil_at(HOLD_S + 0.5 * CLEAR_S) < DEEP && veil_at(HOLD_S + 0.5 * CLEAR_S) > 0.0);
        assert_eq!(veil_at(HOLD_S + CLEAR_S + 0.01), 0.0);
    }

    #[test]
    fn trips_read_from_the_story() {
        assert_eq!(Trip::of("travel", ""), Some(Trip::Arrived));
        assert_eq!(Trip::of("waylaid", "robbers"), Some(Trip::Robbers));
        assert_eq!(Trip::of("waylaid", "wolves"), Some(Trip::Wolves));
        assert_eq!(Trip::of("discover", ""), None);
    }

    #[test]
    fn the_road_is_heard_through_the_dark_and_no_longer() {
        for trip in [Trip::Arrived, Trip::Robbers, Trip::Wolves] {
            let mut r = Road::new(48_000.0, trip, 4.0, 2, 3);
            let mut out = vec![0.0; 48_000 * 8];
            let n = r.fill(&mut out);
            let secs = n as f32 / 48_000.0;
            assert!((4.0..5.0).contains(&secs), "{trip:?}: {secs} s");
            let peak = out[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.05 && peak < 0.95, "{trip:?}: peak {peak}");
        }
    }
}
