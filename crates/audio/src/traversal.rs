//! Traversal heard. The movement module fires an animation trigger for each move a body makes
//! (`jump`, `ledge_grab`, `mantle`, `roll`, `grapple_fire` ...); each is heard where the body
//! is ([`MoveSound`]): the cloth whooshing as a body leaps, a dash's rush of air, hands
//! slapping onto a ledge or ringing a bar, a rope creaking as it takes the weight, a hard
//! landing's thud, a roll tumbling over the ground, the grapple's hook flying out and biting
//! into stone, shoes squeaking up a wall, a runner ducking under a beam, a leap landed dead
//! still on a spot. Efforts (a breath, a grunt) come with the hardest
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
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::physics::{PhysicsQueries, QueryFilter};
use engine_world::{LocomotionState, SurfaceMaterials};

use crate::animal_takes::{Cut, TakeFile, TakeSound};
use crate::dsp::{Biquad, Noise, OnePole, Resonator};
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

/// What a line walked with balance is (from what is under the feet: nothing solid is a rope
/// or a cable).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    /// A tightrope, a cable, a clothesline: it creaks and thrums under each step.
    Rope,
    /// A beam, a plank, a branch: wood creaking.
    Plank,
    /// A railing or a pipe: metal ringing faintly.
    Rail,
}

impl Line {
    /// The line a surface named `name` makes (no surface hit: a rope).
    pub fn of_surface(name: Option<&str>) -> Self {
        let Some(n) = name.map(str::to_ascii_lowercase) else {
            return Self::Rope;
        };
        if ["metal", "iron", "steel", "brass", "copper"]
            .iter()
            .any(|w| n.contains(w))
        {
            Self::Rail
        } else if ["rope", "cable", "hemp", "cloth"]
            .iter()
            .any(|w| n.contains(w))
        {
            Self::Rope
        } else {
            Self::Plank
        }
    }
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
    /// A hand onto a hold on a rock face: a slap on stone, grit.
    RockHand,
    /// A foot onto a hold on a rock face: rubber scuffing, grit.
    RockFoot,
    /// An ice axe swung into an ice face: the pick biting, ice crackling and chips falling.
    IcePick,
    /// Crampon points kicked into ice.
    Crampon,
    /// A step along a line walked with balance.
    LineStep(Line),
    /// A swing or a perch released at just the right moment: thrown farther.
    Perfect,
    /// Swung round a pole: the pole creaking under the hands, cloth rushing.
    PoleSwing,
    /// A hand or a foot onto a ladder's next rung.
    Rung,
    /// Ducked under a beam or an eave at the head while running: the body drops, cloth and
    /// gear rushing down, a breath let out through the nose.
    Duck,
    /// A leap at a spot landed dead still: the soles bite and stop, the knees take it, the
    /// arms check the balance.
    Stick,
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
            "land" | "line_land" | "perch" | "step_onto" | "step_off" => Move::Land,
            "land_stick" => Move::Stick,
            "duck" => Move::Duck,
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
            "face_grab" | "hold" => Move::RockHand,
            "foothold" => Move::RockFoot,
            "pick" => Move::IcePick,
            "crampon" => Move::Crampon,
            "line_step" => Move::LineStep(Line::Rope),
            "step_down" => Move::Land,
            "perfect" => Move::Perfect,
            "ledge_hop" | "ledge_leap" | "ledge_drop" => Move::Grab(Hold::Ledge),
            "pole_grab" => Move::Grab(Hold::Bar),
            "pole_swing" => Move::PoleSwing,
            "ladder_exit" => Move::Mantle,
            "rope_release" | "zip_release" => Move::LetGo,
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
            Move::RockHand | Move::RockFoot => "move.rock",
            Move::IcePick | Move::Crampon => "move.ice",
            Move::LineStep(_) => "move.line",
            Move::Perfect => "move.perfect",
            Move::PoleSwing => "move.swing",
            Move::Rung => "move.rung",
            Move::Duck => "move.duck",
            Move::Stick => "move.stick",
        }
    }

    /// Where on the body it is heard, m above the feet.
    fn height(self) -> f32 {
        match self {
            Move::Grab(_) | Move::Zip | Move::GrappleFire | Move::GrappleRelease => 1.9,
            Move::RockHand | Move::IcePick => 2.0,
            Move::PoleSwing | Move::Rung => 1.4,
            Move::Land | Move::HardLand | Move::Roll | Move::Slide | Move::Hay | Move::Stick => 0.3,
            Move::Duck => 1.4,
            Move::RockFoot | Move::Crampon => 0.2,
            Move::LineStep(_) => 0.0,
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
            Move::IcePick => 0.25,
            Move::RockHand => 0.12,
            Move::Perfect => 0.6,
            Move::Stick => 0.3,
            _ => 0.0,
        }
    }
}

/// A few bits of grit and pebbles knocked loose, skittering down the face below.
fn pebbles(f: &mut Foley, at: f32) {
    let fs = f.fs;
    let n = f.rng.range(3.0, 7.0) as usize;
    let mut t = at;
    for k in 0..n {
        let hz = f.rng.range(1_800.0, 3_600.0);
        let force = 0.05 * (1.0 - k as f32 / n as f32 * 0.7);
        f.strike(
            t,
            0.0006,
            force,
            modes(fs, hz, &[(1.0, 0.012, 1.0), (1.8, 0.008, 0.5)]),
        );
        t += f.rng.range(0.06, 0.2);
    }
}

/// Ice chips falling away: bright little tinkles, thinning.
fn chips(f: &mut Foley, at: f32) {
    let fs = f.fs;
    let n = f.rng.range(5.0, 10.0) as usize;
    let mut t = at;
    for k in 0..n {
        let hz = f.rng.range(3_500.0, 6_500.0);
        let force = 0.12 * (1.0 - k as f32 / n as f32 * 0.8);
        f.strike(
            t,
            0.0003,
            force,
            modes(fs, hz, &[(1.0, 0.03, 1.0), (1.53, 0.02, 0.5)]),
        );
        t += f.rng.range(0.04, 0.14);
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
                f.burst(0.0, 0.01, Biquad::lowpass(fs, 3_000.0, 0.7), 0.22, 0.1);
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
            Move::Duck => {
                // The body dropping under it: cloth and gear rushing down, a strap or a
                // buckle jostling, a short breath out through the nose.
                let fs = f.fs;
                let len = r(&mut f, 0.2, 0.28);
                f.whoosh(0.0, len, 750.0 * cloth, 320.0 * cloth, 0.1);
                let ghz = r(&mut f, 2_200.0, 3_200.0);
                let g = f.burst(0.05, 0.06, Biquad::bandpass(fs, ghz, 1.2), 0.03, 0.1);
                g.grains = 0.6;
                let hz = r(&mut f, 1_500.0, 2_400.0);
                let b = f.burst(0.03, 0.13, Biquad::bandpass(fs, hz, 1.0), 0.035, 0.15);
                b.glide = Some((hz, hz * 0.75, 1.0));
                // Coming up past it: the cloth again, softer.
                f.whoosh(0.35, 0.2, 300.0 * cloth, 650.0 * cloth, 0.05);
                0.6
            }
            Move::Stick => {
                // The soles biting and stopping dead: rubber grabbing the ground, a firm
                // plant through the legs.
                let fs = f.fs;
                let hz = r(&mut f, 900.0, 1_400.0);
                let n = r(&mut f, 4.0, 8.0) as u32;
                let rate = r(&mut f, 260.0, 360.0);
                f.squeal(
                    0.0,
                    n,
                    rate,
                    0.04,
                    modes(fs, hz, &[(1.0, 0.03, 1.0), (2.05, 0.02, 0.4)]),
                );
                let f0 = r(&mut f, 75.0, 100.0) / heavy.powf(0.25);
                f.strike(
                    0.0,
                    0.005,
                    0.35 * heavy.sqrt(),
                    modes(fs, f0, &[(1.0, 0.06, 1.0), (2.3, 0.03, 0.4)]),
                );
                f.burst(0.0, 0.04, Biquad::bandpass(fs, 1_600.0, 0.8), 0.09, 0.05)
                    .grains = 0.15;
                // The cloth settling hard, and the arms thrown out to check the balance.
                f.burst(
                    0.02,
                    0.14,
                    Biquad::bandpass(fs, 900.0 * cloth, 0.7),
                    0.07,
                    0.15,
                )
                .grains = 0.08;
                f.whoosh(0.08, 0.22, 450.0 * cloth, 1_100.0 * cloth, 0.05);
                0.5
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
            Move::RockHand => {
                let fs = f.fs;
                // The palm's slap on stone, the fingers' grit.
                f.burst(0.0, 0.01, Biquad::lowpass(fs, 2_500.0, 0.7), 0.3, 0.1);
                let f0 = r(&mut f, 200.0, 320.0);
                f.strike(
                    0.0,
                    0.002,
                    0.18,
                    modes(fs, f0, &[(1.0, 0.025, 1.0), (2.9, 0.015, 0.4)]),
                );
                let g = f.burst(0.01, 0.09, Biquad::bandpass(fs, 3_200.0, 0.8), 0.05, 0.2);
                g.grains = 0.7;
                if f.rng.chance(0.3) {
                    pebbles(&mut f, 0.2);
                }
                0.9
            }
            Move::RockFoot => {
                let fs = f.fs;
                // Shoe rubber scuffing onto the hold, grit under it.
                let s = f.burst(0.0, 0.12, Biquad::bandpass(fs, 1_400.0, 0.7), 0.09, 0.3);
                s.grains = 0.35;
                let g = f.burst(0.02, 0.1, Biquad::bandpass(fs, 3_800.0, 0.8), 0.04, 0.2);
                g.grains = 0.8;
                if f.rng.chance(0.35) {
                    pebbles(&mut f, 0.15);
                }
                0.9
            }
            Move::IcePick => {
                let fs = f.fs;
                // The swing, then the pick biting: a hard high crack over a thunk, the ice
                // crackling round it and chips falling away.
                f.whoosh(0.0, 0.14, 500.0 * cloth, 1_600.0 * cloth, 0.06);
                let bite = 0.13;
                let f0 = r(&mut f, 2_300.0, 3_100.0);
                f.strike(
                    bite,
                    0.0003,
                    0.2,
                    modes(
                        fs,
                        f0,
                        &[(1.0, 0.02, 1.0), (1.47, 0.015, 0.7), (2.31, 0.01, 0.5)],
                    ),
                );
                let f1 = r(&mut f, 260.0, 360.0);
                f.strike(
                    bite,
                    0.002,
                    0.25,
                    modes(fs, f1, &[(1.0, 0.04, 1.0), (2.2, 0.025, 0.4)]),
                );
                let c = f.burst(bite, 0.16, Biquad::bandpass(fs, 5_000.0, 0.9), 0.08, 0.15);
                c.grains = 0.9;
                chips(&mut f, bite + 0.03);
                0.9
            }
            Move::Crampon => {
                let fs = f.fs;
                // The front points kicked in: a crunch and a thunk.
                let c = f.burst(0.0, 0.08, Biquad::bandpass(fs, 2_600.0, 0.8), 0.2, 0.15);
                c.grains = 0.85;
                let f0 = r(&mut f, 170.0, 240.0);
                f.strike(
                    0.0,
                    0.003,
                    0.3,
                    modes(fs, f0, &[(1.0, 0.04, 1.0), (2.5, 0.02, 0.4)]),
                );
                if f.rng.chance(0.5) {
                    chips(&mut f, 0.04);
                }
                0.7
            }
            Move::LineStep(line) => {
                let fs = f.fs;
                match line {
                    Line::Rope => {
                        // The rope creaking where the foot presses, the span thrumming low.
                        let n = r(&mut f, 8.0, 18.0) as u32;
                        let rate = r(&mut f, 80.0, 150.0);
                        let hz = r(&mut f, 240.0, 420.0);
                        f.squeal(
                            0.0,
                            n,
                            rate,
                            0.06,
                            modes(fs, hz, &[(1.0, 0.05, 1.0), (1.93, 0.04, 0.6)]),
                        );
                        let f0 = r(&mut f, 70.0, 110.0);
                        f.strike(
                            0.0,
                            0.01,
                            0.08,
                            modes(
                                fs,
                                f0,
                                &[(1.0, 0.35, 1.0), (2.0, 0.25, 0.5), (3.0, 0.15, 0.25)],
                            ),
                        );
                    }
                    Line::Plank => {
                        let n = r(&mut f, 6.0, 14.0) as u32;
                        let rate = r(&mut f, 50.0, 90.0);
                        let hz = r(&mut f, 180.0, 320.0);
                        f.squeal(
                            0.02,
                            n,
                            rate,
                            0.05,
                            modes(fs, hz, &[(1.0, 0.04, 1.0), (2.6, 0.03, 0.4)]),
                        );
                        f.burst(0.0, 0.02, Biquad::lowpass(fs, 900.0, 0.7), 0.12, 0.1);
                    }
                    Line::Rail => {
                        let f0 = r(&mut f, 700.0, 1_100.0);
                        f.strike(
                            0.0,
                            0.001,
                            0.08,
                            modes(
                                fs,
                                f0,
                                &[(1.0, 0.4, 1.0), (2.76, 0.3, 0.5), (5.4, 0.2, 0.3)],
                            ),
                        );
                        f.burst(0.0, 0.02, Biquad::lowpass(fs, 1_500.0, 0.7), 0.08, 0.1);
                    }
                }
                0.6
            }
            Move::Perfect => {
                // Thrown out at the top of the swing: a big bright rush of cloth.
                f.whoosh(0.0, 0.4, 450.0 * cloth, 2_200.0 * cloth, 0.2);
                0.6
            }
            Move::PoleSwing => {
                let fs = f.fs;
                // The pole creaking round in the hands, the body swung through the air.
                let n = r(&mut f, 12.0, 24.0) as u32;
                let rate = r(&mut f, 70.0, 120.0);
                let hz = r(&mut f, 420.0, 700.0);
                f.squeal(
                    0.0,
                    n,
                    rate,
                    0.06,
                    modes(fs, hz, &[(1.0, 0.05, 1.0), (2.4, 0.03, 0.5)]),
                );
                f.whoosh(0.05, 0.45, 300.0 * cloth, 1_100.0 * cloth, 0.12);
                0.7
            }
            Move::Rung => {
                let fs = f.fs;
                // A knock on the wooden rung, the stiles creaking now and then.
                let f0 = r(&mut f, 320.0, 480.0);
                f.strike(
                    0.0,
                    0.002,
                    0.18,
                    modes(
                        fs,
                        f0,
                        &[(1.0, 0.05, 1.0), (2.4, 0.03, 0.5), (4.1, 0.02, 0.25)],
                    ),
                );
                if f.rng.chance(0.3) {
                    let n = r(&mut f, 5.0, 12.0) as u32;
                    let rate = r(&mut f, 50.0, 90.0);
                    let hz = r(&mut f, 200.0, 320.0);
                    f.squeal(
                        0.03,
                        n,
                        rate,
                        0.04,
                        modes(fs, hz, &[(1.0, 0.04, 1.0), (2.6, 0.03, 0.4)]),
                    );
                }
                0.4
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
            Move::Duck => want.push(("whoosh", 0.0, 0.022)),
            Move::Stick => want.push(("land", 0.0, 0.06)),
            Move::Grab(Hold::Ledge) | Move::Mantle | Move::Vault => want.push(("grab", 0.0, 0.045)),
            Move::Grab(_) => want.push(("grab", 0.0, 0.04)),
            Move::HardLand | Move::Takedown => want.push(("land", 0.0, 0.12)),
            Move::Roll => want.push(("roll", 0.0, 0.06)),
            Move::WallRun => want.push(("squeak", 0.0, 0.03)),
            Move::GrappleHit => want.push(("hook", 0.0, 0.08)),
            Move::GrappleFire => want.push(("launch", 0.0, 0.05)),
            Move::RockHand => {
                want.push(("rock_hand", 0.0, 0.05));
                if rng.chance(0.25) {
                    want.push(("pebbles", 0.25, 0.015));
                }
            }
            Move::RockFoot => {
                want.push(("rock_foot", 0.0, 0.035));
                if rng.chance(0.3) {
                    want.push(("pebbles", 0.2, 0.015));
                }
            }
            Move::IcePick => {
                want.push(("ice_pick", 0.11, 0.045));
                want.push(("ice_chips", 0.18, 0.02));
            }
            Move::Crampon => want.push(("crampon", 0.0, 0.035)),
            Move::LineStep(Line::Rope) => want.push(("rope_creak", 0.0, 0.016)),
            Move::LineStep(Line::Plank) => want.push(("plank_creak", 0.0, 0.03)),
            Move::Perfect => want.push(("whoosh", 0.0, 0.06)),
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

/// A zip line ridden: the pulley's wheels rolling and whining along the cable, rising with
/// the speed, the cable humming. Mono; param `"speed"` (m/s). Plays until stopped.
pub struct ZipRide {
    fs: f32,
    rng: Noise,
    speed: f32,
    level: f32,
    roll: Biquad,
    hum: Biquad,
    phase: f32,
    wobble: f32,
    n: u32,
}

impl ZipRide {
    pub fn new(fs: f32, seed: u64) -> Self {
        Self {
            fs,
            rng: Noise::new(seed ^ 0x2190_11DE),
            speed: 0.0,
            level: 0.0,
            roll: Biquad::bandpass(fs, 500.0, 3.0),
            hum: Biquad::lowpass(fs, 140.0, 0.8),
            phase: 0.0,
            wobble: 1.0,
            n: 0,
        }
    }

    /// Its level at `speed` m/s.
    pub fn level_at(speed: f32) -> f32 {
        (0.05 + 0.012 * speed).min(0.3) * (speed / 1.5).min(1.0)
    }
}

impl Sound for ZipRide {
    fn set_param(&mut self, name: &str, value: f32) {
        if name == "speed" {
            self.speed = value.max(0.0);
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        let k = 1.0 - (-1.0 / (0.08 * fs)).exp();
        for o in out.iter_mut() {
            if self.n == 0 {
                self.n = (0.01 * fs) as u32;
                let f = 300.0 + 45.0 * self.speed;
                self.roll.retune(Biquad::bandpass(fs, f.min(3_000.0), 3.0));
                // The wheels bumping over the cable's strands.
                self.wobble = 0.8 + 0.4 * self.rng.range(0.0, 1.0);
            }
            self.n -= 1;
            self.level += (Self::level_at(self.speed) - self.level) * k;
            let w = self.rng.white();
            // The whine: the wheels' axle singing, an octave over the roll.
            let hz = 2.0 * (300.0 + 45.0 * self.speed).min(3_000.0);
            self.phase = (self.phase + hz / fs).fract();
            let whine = (self.phase * std::f32::consts::TAU).sin() * 0.25;
            let y = self.roll.process(w) * 1.6 + whine + self.hum.process(w) * 1.2;
            *o = y * self.level * self.wobble;
        }
        out.len()
    }
}

/// The grapple's winch reeling its owner in: a ratchet clicking faster with the speed over a
/// motor's whirr. Mono; param `"speed"` (m/s). Plays until stopped.
pub struct GrappleReel {
    fs: f32,
    rng: Noise,
    speed: f32,
    level: f32,
    click: Resonator,
    whirr: Biquad,
    until: f32,
}

impl GrappleReel {
    pub fn new(fs: f32, seed: u64) -> Self {
        Self {
            fs,
            rng: Noise::new(seed ^ 0x6EE1_0001),
            speed: 0.0,
            level: 0.0,
            click: Resonator::new(fs, 2_600.0, 0.004),
            whirr: Biquad::bandpass(fs, 900.0, 2.0),
            until: 0.0,
        }
    }
}

impl Sound for GrappleReel {
    fn set_param(&mut self, name: &str, value: f32) {
        if name == "speed" {
            self.speed = value.max(0.0);
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        let k = 1.0 - (-1.0 / (0.05 * fs)).exp();
        let want = (0.06 + 0.01 * self.speed).min(0.2);
        let rate = 18.0 + 5.0 * self.speed;
        for o in out.iter_mut() {
            self.level += (want - self.level) * k;
            self.until -= 1.0;
            let tick = if self.until <= 0.0 {
                self.until = fs / rate * self.rng.range(0.9, 1.1);
                1.0
            } else {
                0.0
            };
            let w = self.rng.white();
            let y = self.click.process(tick * 1.2) + self.whirr.process(w) * 0.6;
            *o = y * self.level;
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

/// Recorded climbing and line-walking foley (`assets/audio/climbing.json`): `ice_pick`,
/// `crampon`, `ice_chips`, `rock_hand`, `rock_foot`, `pebbles`, `rope_creak`, `plank_creak`.
pub fn climbing_takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/climbing.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/climbing.json: {e}");
                Vec::new()
            })
    })
}

fn cuts(kind: &str) -> Vec<(&'static TakeFile, Cut)> {
    takes()
        .iter()
        .chain(climbing_takes().iter())
        .filter(|f| f.species == kind)
        .flat_map(|f| f.cuts.iter().map(move |c| (f, *c)))
        .collect()
}

#[derive(Default)]
pub(crate) struct TraversalState {
    /// The wind on the body nearest the listener: which body, its voice.
    wind: Option<(Entity, VoiceId)>,
    /// The nearest zip line ridden: who, the voice.
    zip: Option<(Entity, VoiceId)>,
    /// The nearest grapple reeling in: who, the voice.
    reel: Option<(Entity, VoiceId)>,
    /// Those on ladders: who, where they were (height), how far climbed since the last rung.
    ladders: Vec<(Entity, f64, f64)>,
}

/// A rung every this far climbed, m.
const RUNG_M: f64 = 0.3;
/// NPC AI's parameter while a person crosses a ladder (Animation's `chores.rs` `CLIMB`).
pub const NPC_CLIMB: &str = "climb";
/// At most this many climbers' rungs heard.
const MOST_LADDERS: usize = 3;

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
    physics: Option<Res<PhysicsQueries>>,
    surfaces: Option<Res<SurfaceMaterials>>,
    riders: Query<(
        Entity,
        &AnimationParams,
        &GlobalTransform,
        Option<&LocomotionState>,
    )>,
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
            // A line's step: what is under the feet says what the line is.
            let mv = match mv {
                Move::LineStep(_) => {
                    let hit = physics.as_ref().and_then(|p| {
                        p.raycast(at + up * 0.3, -Vec3::Y, 0.8, &QueryFilter::excluding(e))
                    });
                    let name = hit.and_then(|h| {
                        surfaces
                            .as_ref()
                            .map(|s| s.get(h.surface).name.clone())
                            .or(Some(String::new()))
                    });
                    Move::LineStep(Line::of_surface(name.as_deref()))
                }
                mv => mv,
            };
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
    // Zip lines ridden, grapples reeling in, ladders climbed.
    let nearest = |param: &str| {
        riders
            .iter()
            .filter(|(_, p, ..)| p.get(param) > 0.5)
            .map(|(e, _, t, l)| {
                let at = t.translation();
                (
                    e,
                    at,
                    at.distance(listener),
                    l.map_or(0.0, |l| l.velocity.length()),
                )
            })
            .filter(|r| r.2 < REACH_M as f64)
            .min_by(|a, b| a.2.total_cmp(&b.2))
    };
    let st = &mut *state;
    for (param, slot) in [("zipline", &mut st.zip), ("grapple", &mut st.reel)] {
        let on = if enabled { nearest(param) } else { None };
        match (*slot, on) {
            (Some((e, id)), Some((o, _, _, v))) if e == o && audio.is_playing(id) => {
                audio.set_param(id, "speed", v);
            }
            (Some((_, id)), _) => {
                audio.stop(id, 0.25);
                *slot = None;
            }
            _ => {}
        }
        if slot.is_none()
            && let Some((e, at, d, v)) = on
        {
            let sound: Box<dyn Sound> = if param == "zipline" {
                let mut z = ZipRide::new(fs, audio.next_seed());
                z.set_param("speed", v);
                Box::new(z)
            } else {
                let mut r = GrappleReel::new(fs, audio.next_seed());
                r.set_param("speed", v);
                Box::new(r)
            };
            let near = if d < OWN_BODY_M {
                (d as f32).max(1.0)
            } else {
                1.0
            };
            let id = audio.play_boxed(
                sound,
                PlayOptions::at(at + DVec3::Y * 1.9)
                    .range(near, REACH_M)
                    .follow(e)
                    .fade_in(0.1),
            );
            if !id.is_none() {
                cues.write(AudioCue {
                    voice: id,
                    position: Some(at),
                    name: if param == "zipline" {
                        "move.zip_ride"
                    } else {
                        "move.reel"
                    }
                    .into(),
                    loudness: 0.2,
                });
                *slot = Some((e, id));
            }
        }
    }
    let mut climbing: Vec<(f64, Entity, DVec3)> = riders
        .iter()
        // Movement's `ladder` (the player) or NPC AI's `climb` (a villager up a ladder).
        .filter(|(_, p, ..)| enabled && (p.get("ladder") > 0.5 || p.get(NPC_CLIMB) > 0.5))
        .map(|(e, _, t, _)| (t.translation().distance(listener), e, t.translation()))
        .filter(|c| c.0 < REACH_M as f64)
        .collect();
    climbing.sort_by(|a, b| a.0.total_cmp(&b.0));
    climbing.truncate(MOST_LADDERS);
    let mut ladders = Vec::new();
    for (d, e, at) in climbing {
        let (last, mut climbed) = state
            .ladders
            .iter()
            .find(|l| l.0 == e)
            .map_or((at.y, 0.0), |l| (l.1, l.2));
        climbed += (at.y - last).abs();
        if climbed >= RUNG_M {
            climbed = 0.0;
            let sound = MoveSound::new(fs, Move::Rung, 75.0, e.to_bits(), audio.next_seed());
            let near = if d < OWN_BODY_M {
                (d as f32).max(1.0)
            } else {
                1.0
            };
            let id = audio.play(
                sound,
                PlayOptions::at(at + DVec3::Y * Move::Rung.height() as f64)
                    .range(near, REACH_M)
                    .reverb(0.3),
            );
            if !id.is_none() {
                cues.write(AudioCue {
                    voice: id,
                    position: Some(at),
                    name: Move::Rung.cue().into(),
                    loudness: 0.1,
                });
            }
        }
        ladders.push((e, at.y, climbed));
    }
    state.ladders = ladders;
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
        assert_eq!(Move::of("duck"), Some(Move::Duck));
        assert_eq!(Move::of("land_stick"), Some(Move::Stick));
        assert_eq!(Move::of("step_off"), Some(Move::Land));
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
            "face_grab",
            "hold",
            "foothold",
            "pick",
            "crampon",
            "line_step",
            "step_down",
            "perfect",
            "ledge_hop",
            "pole_grab",
            "pole_swing",
            "ladder_exit",
            "zip_release",
            "duck",
            "land_stick",
            "step_off",
        ] {
            let mv = Move::of(name).unwrap();
            let x = render(&mut MoveSound::new(FS, mv, 75.0, 3, 9), 3.0);
            assert!(x.len() < (2.0 * FS) as usize, "{name} {}", x.len());
            let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.005 && peak < 0.99, "{name} {peak}");
        }
    }

    #[test]
    fn lines_are_told_by_what_is_underfoot() {
        assert_eq!(Line::of_surface(None), Line::Rope);
        assert_eq!(Line::of_surface(Some("wood")), Line::Plank);
        assert_eq!(Line::of_surface(Some("default")), Line::Plank);
        assert_eq!(Line::of_surface(Some("metal")), Line::Rail);
        assert_eq!(Line::of_surface(Some("rope")), Line::Rope);
        for line in [Line::Rope, Line::Plank, Line::Rail] {
            let x = render(
                &mut MoveSound::new(FS, Move::LineStep(line), 75.0, 3, 9),
                1.0,
            );
            let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.005, "{line:?} {peak}");
        }
    }

    #[test]
    fn an_ice_pick_bites_hard_and_its_chips_fall_after() {
        let x = render(&mut MoveSound::new(FS, Move::IcePick, 75.0, 3, 9), 1.0);
        let at = |a: f32, b: f32| rms(&x[(a * FS) as usize..(b * FS) as usize]);
        // The swing before the bite is quieter than the bite.
        assert!(
            at(0.13, 0.18) > 3.0 * at(0.0, 0.1),
            "{} {}",
            at(0.13, 0.18),
            at(0.0, 0.1)
        );
        // The chips still falling after it.
        assert!(at(0.3, 0.6) > 0.0005, "{}", at(0.3, 0.6));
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
    fn a_zip_line_whines_higher_and_louder_as_it_speeds_up() {
        let mut z = ZipRide::new(FS, 1);
        z.set_param("speed", 4.0);
        let slow = rms(&render(&mut z, 1.0)[24_000..]);
        z.set_param("speed", 16.0);
        let fast = rms(&render(&mut z, 1.0)[24_000..]);
        assert!(fast > slow * 1.5 && slow > 0.005, "{fast} vs {slow}");
        let mut r = GrappleReel::new(FS, 2);
        r.set_param("speed", 10.0);
        let x = render(&mut r, 1.0);
        assert!(rms(&x) > 0.005 && x.iter().all(|v| v.abs() < 1.0));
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
