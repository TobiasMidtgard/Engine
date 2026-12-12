//! Traversal heard. The movement module fires an animation trigger for each move a body makes
//! (`jump`, `ledge_grab`, `mantle`, `roll`, `grapple_fire` ...); each is heard where the body
//! is ([`MoveSound`]): the cloth whooshing as a body leaps, a dash's rush of air, hands
//! slapping onto a ledge or ringing a bar, a rope creaking as it takes the weight, a hard
//! landing's thud, a roll tumbling over the ground, the grapple's hook flying out and biting
//! into stone, shoes squeaking up a wall. Efforts (a breath, a grunt) come with the hardest
//! moves. Footsteps, landings' steps and slides' scrapes stay the footstep sounds' (the
//! movement module sends those as ground contacts).
//!
//! The body nearest the listener (the player's own, in practice) also hears the air rushing
//! past at speed ([`WindRush`]): falling, sprinting, dashing, swinging on a grapple.
//!
//! Recorded foley (`assets/audio/traversal.json`) plays under the synthesis where it loads.

use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::LocomotionState;
use engine_world::animation::AnimationTrigger;

use crate::animal_takes::{Cut, TakeFile, TakeSound};
use crate::dsp::{Biquad, Noise, OnePole};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// Moves farther than this are not heard, m.
const REACH_M: f32 = 30.0;
/// A body this near the listener is the one whose wind is heard, m (a third-person camera
/// rides a few meters behind its body).
const OWN_BODY_M: f64 = 8.0;
/// Below this speed no wind is heard, m/s.
const WIND_FROM: f32 = 6.0;

/// What a hand closes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    /// A ledge, a sill, a wall top: stone.
    Ledge,
    /// A bar, a pipe, a pole: metal or hard wood that rings.
    Bar,
    /// A rope.
    Rope,
    /// A ladder's rung.
    Ladder,
}

/// A move heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Jump,
    /// A long leap or a dyno: more push, more cloth.
    Leap,
    DoubleJump,
    WallJump,
    WallRun,
    Land,
    HardLand,
    Roll,
    Grab(Hold),
    Mantle,
    Vault,
    Slide,
    Dash,
    LetGo,
    GrappleFire,
    GrappleHit,
    GrappleRelease,
    /// Hooked onto a zip line: the pulley runs.
    Zip,
    /// Bounced off an awning: canvas.
    Awning,
    /// Into a haystack.
    Hay,
    /// A takedown's blow.
    Takedown,
}

impl Move {
    /// The move a movement trigger names.
    pub fn of(trigger: &str) -> Option<Move> {
        Some(match trigger {
            "jump" | "takedown_leap" => Move::Jump,
            "leap" | "dyno" => Move::Leap,
            "double_jump" => Move::DoubleJump,
            "wall_jump" | "wall_runup" => Move::WallJump,
            "wallrun" => Move::WallRun,
            "land" | "line_land" | "perch" | "step_onto" => Move::Land,
            "hard_land" => Move::HardLand,
            "roll" => Move::Roll,
            "ledge_grab" | "ledge_corner" | "fall_catch" | "drop_hang" => Move::Grab(Hold::Ledge),
            "bar_grab" | "pole_top" => Move::Grab(Hold::Bar),
            "rope_grab" => Move::Grab(Hold::Rope),
            "ladder_grab" => Move::Grab(Hold::Ladder),
            "mantle" | "crawl" => Move::Mantle,
            "vault" => Move::Vault,
            "slide" => Move::Slide,
            "dash" => Move::Dash,
            "let_go" | "drop" | "bar_release" | "pole_release" => Move::LetGo,
            "grapple_fire" => Move::GrappleFire,
            "grapple_hit" => Move::GrappleHit,
            "grapple_release" => Move::GrappleRelease,
            "zip_grab" => Move::Zip,
            "awning_bounce" => Move::Awning,
            "hay" => Move::Hay,
            "takedown" => Move::Takedown,
            _ => return None,
        })
    }

    fn cue(self) -> &'static str {
        match self {
            Move::Jump | Move::Leap | Move::DoubleJump => "move.jump",
            Move::WallJump | Move::WallRun => "move.wall",
            Move::Land => "move.land",
            Move::HardLand => "move.hard_land",
            Move::Roll => "move.roll",
            Move::Grab(_) => "move.grab",
            Move::Mantle | Move::Vault => "move.climb",
            Move::Slide => "move.slide",
            Move::Dash => "move.dash",
            Move::LetGo => "move.let_go",
            Move::GrappleFire | Move::GrappleHit | Move::GrappleRelease => "move.grapple",
            Move::Zip => "move.zip",
            Move::Awning => "move.awning",
            Move::Hay => "move.hay",
            Move::Takedown => "move.takedown",
        }
    }

    /// Where on the body it is heard, m above the feet.
    fn height(self) -> f32 {
        match self {
            Move::Grab(_) | Move::Zip | Move::GrappleFire | Move::GrappleRelease => 1.9,
            Move::Land | Move::HardLand | Move::Roll | Move::Slide | Move::Hay => 0.3,
            _ => 1.0,
        }
    }

    /// The chance the body puts a breath or a grunt into it.
    fn effort(self) -> f32 {
        match self {
            Move::Leap | Move::WallJump => 0.45,
            Move::Jump => 0.12,
            Move::HardLand => 0.75,
            Move::Grab(Hold::Ledge) | Move::Grab(Hold::Bar) => 0.4,
            Move::Mantle => 0.55,
            Move::Vault => 0.3,
            Move::Roll => 0.35,
            Move::Takedown => 0.8,
            _ => 0.0,
        }
    }
}

/// A move's sound. Mono.
pub struct MoveSound {
    f: Foley,
    mv: Move,
    seed: u64,
}

impl MoveSound {
    /// `mv` by a body of `mass_kg`; `body` seeds what it wears (the same body, the same
    /// cloth).
    pub fn new(fs: f32, mv: Move, mass_kg: f32, body: u64, seed: u64) -> Self {
        let mut f = Foley::new(fs, Noise::new(seed ^ 0x7A4E_0115));
        let mut wear = Noise::new(body ^ 0x0C10_7435);
        // A heavier cloak or coat whooshes lower.
        let cloth = wear.range(0.75, 1.3);
        let heavy = (mass_kg / 75.0).clamp(0.4, 2.5);
        let r = |f: &mut Foley, a: f32, b: f32| f.rng.range(a, b);
        let end = match mv {
            Move::Jump | Move::Leap | Move::DoubleJump => {
                let big: f32 = match mv {
                    Move::Leap => 1.5,
                    Move::DoubleJump => 1.2,
                    _ => 1.0,
                };
                if mv != Move::DoubleJump {
                    // The push off the ground: a scuff.
                    let fs = f.fs;
                    f.burst(0.0, 0.05, Biquad::bandpass(fs, 1_800.0, 0.8), 0.12, 0.1)
                        .grains = 0.1;
                }
                let len = r(&mut f, 0.22, 0.32) * big.sqrt();
                let lo = 350.0 * cloth;
                f.whoosh(0.02, len, lo, lo * 3.0, 0.12 * big);
                0.5
            }
            Move::WallJump | Move::WallRun => {
                // Shoe rubber squeaking on the wall, then the push.
                let fs = f.fs;
                let hz = r(&mut f, 1_400.0, 2_300.0);
                let n = r(&mut f, 10.0, 22.0) as u32;
                let rate = r(&mut f, 350.0, 520.0);
                f.squeal(
                    0.0,
                    n,
                    rate,
                    0.05,
                    modes(fs, hz, &[(1.0, 0.04, 1.0), (2.03, 0.03, 0.5)]),
                );
                f.burst(0.0, 0.06, Biquad::bandpass(fs, 2_200.0, 0.7), 0.08, 0.1)
                    .grains = 0.12;
                if mv == Move::WallJump {
                    f.whoosh(0.06, 0.3, 400.0 * cloth, 1_300.0 * cloth, 0.12);
                }
                0.5
            }
            Move::Land => {
                // Cloth and gear settling after the feet.
                let fs = f.fs;
                f.burst(
                    0.01,
                    0.12,
                    Biquad::bandpass(fs, 900.0 * cloth, 0.7),
                    0.05,
                    0.2,
                )
                .grains = 0.06;
                0.3
            }
            Move::HardLand => {
                // The whole body coming down: a thud through the legs, the knees and a hand
                // to the ground, cloth slapping.
                let fs = f.fs;
                let f0 = r(&mut f, 60.0, 85.0) / heavy.powf(0.25);
                f.strike(
                    0.0,
                    0.006,
                    0.9 * heavy.sqrt(),
                    modes(fs, f0, &[(1.0, 0.12, 1.0), (2.3, 0.07, 0.5)]),
                );
                f.burst(0.0, 0.03, Biquad::lowpass(fs, 900.0, 0.7), 0.5, 0.1);
                f.burst(
                    0.03,
                    0.18,
                    Biquad::bandpass(fs, 1_000.0 * cloth, 0.6),
                    0.09,
                    0.15,
                )
                .grains = 0.1;
                let hand = r(&mut f, 0.06, 0.1);
                f.burst(hand, 0.012, Biquad::lowpass(fs, 2_500.0, 0.7), 0.25, 0.1);
                0.6
            }
            Move::Roll => {
                // Shoulder, back, hip, feet: four knocks through cloth tumbling.
                let fs = f.fs;
                let at = [0.0, 0.16, 0.3, 0.46];
                for (i, a) in at.into_iter().enumerate() {
                    let a = a * r(&mut f, 0.9, 1.1);
                    let f0 = r(&mut f, 70.0, 120.0);
                    let k = if i == 0 { 0.6 } else { 0.35 };
                    f.strike(
                        a,
                        0.008,
                        k * heavy.sqrt(),
                        modes(fs, f0, &[(1.0, 0.08, 1.0), (2.6, 0.05, 0.4)]),
                    );
                }
                let b = f.burst(
                    0.0,
                    0.6,
                    Biquad::bandpass(fs, 1_100.0 * cloth, 0.6),
                    0.08,
                    0.2,
                );
                b.grains = 0.12;
                b.wobble = 3.5;
                0.8
            }
            Move::Grab(hold) => {
                let fs = f.fs;
                // The palms' slap.
                f.burst(0.0, 0.01, Biquad::lowpass(fs, 3_000.0, 0.7), 0.35, 0.1);
                f.burst(0.0, 0.05, Biquad::bandpass(fs, 2_000.0, 0.8), 0.06, 0.1)
                    .grains = 0.15;
                match hold {
                    Hold::Ledge => {
                        let f0 = r(&mut f, 180.0, 260.0);
                        f.strike(
                            0.0,
                            0.002,
                            0.25,
                            modes(fs, f0, &[(1.0, 0.03, 1.0), (2.7, 0.02, 0.4)]),
                        );
                    }
                    Hold::Bar => {
                        // A bar rings under the hands.
                        let f0 = r(&mut f, 500.0, 900.0);
                        f.strike(
                            0.0,
                            0.0012,
                            0.22,
                            modes(
                                fs,
                                f0,
                                &[
                                    (1.0, 0.6, 1.0),
                                    (2.76, 0.45, 0.6),
                                    (5.4, 0.3, 0.35),
                                    (8.93, 0.2, 0.2),
                                ],
                            ),
                        );
                    }
                    Hold::Rope => {
                        // The rope taking the weight: a creak.
                        let n = r(&mut f, 20.0, 45.0) as u32;
                        let rate = r(&mut f, 60.0, 140.0);
                        let hz = r(&mut f, 300.0, 600.0);
                        f.squeal(
                            0.03,
                            n,
                            rate,
                            0.08,
                            modes(fs, hz, &[(1.0, 0.05, 1.0), (1.93, 0.04, 0.6)]),
                        );
                    }
                    Hold::Ladder => {
                        let f0 = r(&mut f, 300.0, 450.0);
                        f.strike(
                            0.0,
                            0.002,
                            0.3,
                            modes(fs, f0, &[(1.0, 0.06, 1.0), (2.4, 0.04, 0.5)]),
                        );
                    }
                }
                // The body swinging in under the hands.
                f.whoosh(0.03, 0.3, 300.0 * cloth, 900.0 * cloth, 0.07);
                0.7
            }
            Move::Mantle | Move::Vault => {
                let fs = f.fs;
                // Hands on top, a knee or a hip scraping over, cloth.
                f.burst(0.0, 0.01, Biquad::lowpass(fs, 3_000.0, 0.7), 0.25, 0.1);
                let scrape = if mv == Move::Mantle { 0.25 } else { 0.12 };
                f.burst(0.12, 0.3, Biquad::bandpass(fs, 1_500.0, 0.6), 0.06, 0.3)
                    .grains = 0.1;
                f.whoosh(scrape, 0.3, 350.0 * cloth, 1_100.0 * cloth, 0.08);
                0.75
            }
            Move::Slide => {
                // Dropping into the slide: a rush of cloth (the scrape is the ground's).
                f.whoosh(0.0, 0.25, 500.0 * cloth, 250.0 * cloth, 0.1);
                0.35
            }
            Move::Dash => {
                let fs = f.fs;
                f.whoosh(0.0, 0.4, 250.0, 1_800.0, 0.2);
                f.burst(0.0, 0.35, Biquad::lowpass(fs, 200.0, 0.7), 0.25, 0.3);
                0.5
            }
            Move::LetGo => {
                f.whoosh(0.0, 0.2, 500.0 * cloth, 1_000.0 * cloth, 0.05);
                0.3
            }
            Move::GrappleFire => {
                // The launcher's click, then the line paying out.
                let fs = f.fs;
                f.strike(
                    0.0,
                    0.0003,
                    0.2,
                    modes(fs, 3_100.0, &[(1.0, 0.03, 1.0), (1.71, 0.02, 0.6)]),
                );
                let b = f.burst(0.02, 0.45, Biquad::bandpass(fs, 2_400.0, 3.0), 0.06, 0.1);
                b.glide = Some((2_400.0, 1_100.0, 3.0));
                f.whoosh(0.0, 0.3, 600.0, 2_500.0, 0.08);
                0.6
            }
            Move::GrappleHit => {
                // An iron hook biting into stone, the line snapping taut.
                let fs = f.fs;
                let f0 = r(&mut f, 1_100.0, 1_500.0);
                f.strike(
                    0.0,
                    0.0005,
                    0.35,
                    modes(
                        fs,
                        f0,
                        &[(1.0, 0.25, 1.0), (2.41, 0.18, 0.7), (3.93, 0.12, 0.4)],
                    ),
                );
                f.burst(0.0, 0.04, Biquad::bandpass(fs, 2_800.0, 0.8), 0.12, 0.1)
                    .grains = 0.2;
                f.strike(
                    0.05,
                    0.001,
                    0.1,
                    modes(fs, 180.0, &[(1.0, 0.15, 1.0), (2.0, 0.1, 0.5)]),
                );
                0.6
            }
            Move::GrappleRelease => {
                let fs = f.fs;
                f.strike(
                    0.0,
                    0.0003,
                    0.15,
                    modes(fs, 2_700.0, &[(1.0, 0.03, 1.0), (1.63, 0.02, 0.6)]),
                );
                f.whoosh(0.02, 0.25, 900.0, 400.0, 0.05);
                0.4
            }
            Move::Zip => {
                // The pulley running down the line, rising as it speeds up.
                let fs = f.fs;
                f.strike(
                    0.0,
                    0.0005,
                    0.25,
                    modes(fs, 1_900.0, &[(1.0, 0.1, 1.0), (2.2, 0.06, 0.5)]),
                );
                let b = f.burst(0.03, 1.4, Biquad::bandpass(fs, 700.0, 6.0), 0.12, 0.2);
                b.glide = Some((700.0, 1_400.0, 6.0));
                1.5
            }
            Move::Awning => {
                let fs = f.fs;
                f.strike(
                    0.0,
                    0.012,
                    0.5,
                    modes(fs, 95.0, &[(1.0, 0.1, 1.0), (1.8, 0.07, 0.5)]),
                );
                let b = f.burst(0.0, 0.35, Biquad::bandpass(fs, 700.0, 0.7), 0.1, 0.1);
                b.wobble = 9.0;
                0.5
            }
            Move::Hay => {
                let fs = f.fs;
                let b = f.burst(0.0, 0.45, Biquad::bandpass(fs, 2_500.0, 0.6), 0.25, 0.08);
                b.grains = 0.25;
                f.burst(0.0, 0.06, Biquad::lowpass(fs, 400.0, 0.7), 0.4, 0.1);
                0.6
            }
            Move::Takedown => {
                let fs = f.fs;
                f.strike(
                    0.0,
                    0.007,
                    0.8,
                    modes(fs, 90.0, &[(1.0, 0.1, 1.0), (2.2, 0.06, 0.5)]),
                );
                f.burst(0.0, 0.25, Biquad::bandpass(fs, 1_000.0, 0.6), 0.1, 0.1)
                    .grains = 0.12;
                0.5
            }
        };
        f.last(end);
        Self { f, mv, seed }
    }

    /// Recorded foley under the synthesis where it has loaded (`wait` for tools and tests): a
    /// cloth whoosh, hands on stone, a landing, a roll, an effort.
    pub fn recorded(mut self, recordings: &mut Recordings, wait: bool) -> Self {
        let mut rng = Noise::new(self.seed ^ 0x0F01_E7A3);
        let mut want: Vec<(&str, f32, f32)> = Vec::new();
        match self.mv {
            Move::Jump | Move::Leap | Move::DoubleJump | Move::WallJump | Move::LetGo => {
                want.push(("whoosh", 0.0, 0.03))
            }
            Move::Dash => want.push(("whoosh", 0.0, 0.06)),
            Move::Grab(Hold::Ledge) | Move::Mantle | Move::Vault => want.push(("grab", 0.0, 0.07)),
            Move::Grab(_) => want.push(("grab", 0.0, 0.06)),
            Move::HardLand | Move::Takedown => want.push(("land", 0.0, 0.12)),
            Move::Roll => want.push(("roll", 0.0, 0.06)),
            Move::WallRun => want.push(("squeak", 0.0, 0.03)),
            Move::GrappleHit => want.push(("hook", 0.0, 0.08)),
            Move::GrappleFire => want.push(("launch", 0.0, 0.05)),
            _ => {}
        }
        if rng.chance(self.mv.effort()) {
            want.push(("effort", 0.02, 0.05));
        }
        let mut any = false;
        for (kind, at, rms) in want {
            let all = cuts(kind);
            if all.is_empty() {
                continue;
            }
            for (f, _) in &all {
                recordings.get(&f.path());
            }
            // Efforts keep to one voice per body.
            let pick = if kind == "effort" {
                (self.seed % all.len() as u64) as usize
            } else {
                rng.next_u32() as usize % all.len()
            };
            let (file, cut) = all[pick];
            let rec = if wait {
                recordings.wait(&file.path(), 5.0)
            } else {
                recordings.loaded(&file.path())
            };
            let Some(rec) = rec else { continue };
            let pitch = rng.range(0.94, 1.06);
            if let Some(take) = TakeSound::filtered(
                self.f.fs,
                &rec,
                cut,
                pitch,
                rms * rng.range(0.8, 1.1) / cut.rms.max(1e-5),
                file.highpass_hz,
            ) {
                self.f.take(at, take);
                any |= kind != "effort";
            }
        }
        if any {
            self.f.synth = 0.45;
        }
        self
    }
}

impl Sound for MoveSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        self.f.fill(out)
    }
}

/// Air rushing past a moving body's ears: a broad roar rising and brightening with speed,
/// buffeting. Mono; param `"speed"` (m/s). Plays until stopped.
pub struct WindRush {
    fs: f32,
    rng: Noise,
    speed: f32,
    level: f32,
    band: Biquad,
    low: OnePole,
    gust: f32,
    gust_to: f32,
    n: u32,
}

impl WindRush {
    pub fn new(fs: f32, seed: u64) -> Self {
        Self {
            fs,
            rng: Noise::new(seed ^ 0x0A12_4054),
            speed: 0.0,
            level: 0.0,
            band: Biquad::bandpass(fs, 400.0, 0.5),
            low: OnePole::new(fs, 120.0),
            gust: 1.0,
            gust_to: 1.0,
            n: 0,
        }
    }

    /// Its level at `speed` m/s: nothing below a run, rising as the square of the speed.
    pub fn level_at(speed: f32) -> f32 {
        let v = (speed - WIND_FROM).max(0.0);
        (0.35 * (v / 14.0).powi(2)).min(0.6)
    }
}

impl Sound for WindRush {
    fn set_param(&mut self, name: &str, value: f32) {
        if name == "speed" {
            self.speed = value.max(0.0);
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        let want = Self::level_at(self.speed);
        let k = 1.0 - (-1.0 / (0.15 * fs)).exp();
        for o in out.iter_mut() {
            if self.n == 0 {
                self.n = (0.02 * fs) as u32;
                let f = (250.0 + 45.0 * self.speed).min(2_500.0);
                self.band.retune(Biquad::bandpass(fs, f, 0.45));
                if self.rng.chance(0.1) {
                    self.gust_to = self.rng.range(0.6, 1.3);
                }
            }
            self.n -= 1;
            self.gust += (self.gust_to - self.gust) * 0.0005;
            self.level += (want - self.level) * k;
            let w = self.rng.white();
            let y = self.band.process(w) * 0.8 + self.low.process(w) * 1.6;
            *o = y * self.level * self.gust;
        }
        out.len()
    }
}

/// Recorded traversal foley (`assets/audio/traversal.json`), by species.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/traversal.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/traversal.json: {e}");
                Vec::new()
            })
    })
}

fn cuts(kind: &str) -> Vec<(&'static TakeFile, Cut)> {
    takes()
        .iter()
        .filter(|f| f.species == kind)
        .flat_map(|f| f.cuts.iter().map(move |c| (f, *c)))
        .collect()
}

#[derive(Default)]
pub(crate) struct TraversalState {
    /// The wind on the body nearest the listener: which body, its voice.
    wind: Option<(Entity, VoiceId)>,
}

/// Every move near the listener heard, and the wind past the nearest body.
#[allow(clippy::too_many_arguments)]
pub(crate) fn traversal_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut triggers: MessageReader<AnimationTrigger>,
    bodies: Query<&GlobalTransform>,
    moving: Query<(Entity, &LocomotionState, &GlobalTransform)>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
    mut state: Local<TraversalState>,
) {
    let enabled = audio.is_running() && settings.traversal;
    let listener = audio.listener_position();
    let fs = audio.sample_rate();
    let moves: Vec<(Entity, Move)> = triggers
        .read()
        .filter_map(|t| Move::of(&t.name).map(|m| (t.entity, m)))
        .collect();
    if enabled {
        for (e, mv) in moves {
            let Ok(t) = bodies.get(e) else { continue };
            let up = (t.rotation() * Vec3::Y).as_dvec3();
            let at: DVec3 = t.translation() + up * mv.height() as f64;
            if at.distance(listener) > REACH_M as f64 {
                continue;
            }
            let sound = MoveSound::new(fs, mv, 75.0, e.to_bits(), audio.next_seed())
                .recorded(&mut recordings, audio.is_offline());
            // The listener's own body (a camera rides behind it) is heard at full level.
            let d = at.distance(listener) as f32;
            let near = if (d as f64) < OWN_BODY_M {
                d.max(1.0)
            } else {
                1.0
            };
            let id = audio.play(sound, PlayOptions::at(at).range(near, REACH_M).reverb(0.3));
            if !id.is_none() {
                cues.write(AudioCue {
                    voice: id,
                    position: Some(at),
                    name: mv.cue().into(),
                    loudness: 0.3,
                });
            }
        }
    }
    // The wind past the nearest moving body.
    let own = moving
        .iter()
        .map(|(e, l, t)| (e, l, t.translation().distance(listener)))
        .filter(|(_, _, d)| *d < OWN_BODY_M)
        .min_by(|a, b| a.2.total_cmp(&b.2));
    let speed = own.map(|(_, l, _)| l.velocity.length()).unwrap_or(0.0);
    match (&state.wind, own) {
        (Some((e, id)), Some((o, ..))) if enabled && *e == o && audio.is_playing(*id) => {
            audio.set_param(*id, "speed", speed);
        }
        (Some((_, id)), _) => {
            audio.stop(*id, 0.5);
            state.wind = None;
        }
        _ => {}
    }
    if state.wind.is_none()
        && enabled
        && speed > WIND_FROM
        && let Some((e, ..)) = own
    {
        let mut rush = WindRush::new(fs, audio.next_seed());
        rush.set_param("speed", speed);
        // At the ears: unpositioned, it is the listener's own.
        let id = audio.play(
            rush,
            PlayOptions {
                at: None,
                reverb: 0.0,
                ..PlayOptions::at(DVec3::ZERO)
            }
            .fade_in(0.3),
        );
        if !id.is_none() {
            state.wind = Some((e, id));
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
    fn movement_triggers_name_moves() {
        assert_eq!(Move::of("ledge_grab"), Some(Move::Grab(Hold::Ledge)));
        assert_eq!(Move::of("bar_grab"), Some(Move::Grab(Hold::Bar)));
        assert_eq!(Move::of("hard_land"), Some(Move::HardLand));
        assert_eq!(Move::of("attack_light"), None);
    }

    #[test]
    fn every_move_sounds_and_ends() {
        for name in [
            "jump",
            "leap",
            "double_jump",
            "wall_jump",
            "wallrun",
            "land",
            "hard_land",
            "roll",
            "ledge_grab",
            "bar_grab",
            "rope_grab",
            "ladder_grab",
            "mantle",
            "vault",
            "slide",
            "dash",
            "let_go",
            "grapple_fire",
            "grapple_hit",
            "grapple_release",
            "zip_grab",
            "awning_bounce",
            "hay",
            "takedown",
        ] {
            let mv = Move::of(name).unwrap();
            let x = render(&mut MoveSound::new(FS, mv, 75.0, 3, 9), 3.0);
            assert!(x.len() < (2.0 * FS) as usize, "{name} {}", x.len());
            let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.005 && peak < 0.99, "{name} {peak}");
        }
    }

    #[test]
    fn a_hard_landing_thuds_harder_than_a_landing() {
        let soft = rms(&render(
            &mut MoveSound::new(FS, Move::Land, 75.0, 1, 1),
            1.0,
        ));
        let hard = rms(&render(
            &mut MoveSound::new(FS, Move::HardLand, 75.0, 1, 1),
            1.0,
        ));
        assert!(hard > soft * 2.0, "{hard} vs {soft}");
    }

    #[test]
    fn the_wind_rises_with_speed() {
        assert_eq!(WindRush::level_at(3.0), 0.0);
        let mut w = WindRush::new(FS, 1);
        w.set_param("speed", 12.0);
        let slow = rms(&render(&mut w, 2.0)[48_000..]);
        w.set_param("speed", 30.0);
        let fast = rms(&render(&mut w, 2.0)[48_000..]);
        assert!(fast > slow * 3.0 && slow > 0.0, "{fast} vs {slow}");
    }
}
