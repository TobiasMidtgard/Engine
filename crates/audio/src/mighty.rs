//! Power you can see, heard (the RPG's "Power you can see": `engine_rpg::power`, the game's
//! `power.rs`). The stronger the striker, the more of the world a blow touches, and each tier
//! sounds like what it does to the ground, not like a bomb:
//!
//! * **Felt** (a human from level 25): a swing that misses pushes the air down and the grass
//!   flat: a soft whuff and a hush of grass running out from where it fell.
//! * **Awakened**: the blow lands with a deep thud and the stone splits with a sharp crack,
//!   cracks run out and tick as they open, a ring of air whumps out across the ground with
//!   the grass hissing flat under it, and the chips and clods thrown up patter down after.
//! * **Ascendant**: the land gives way: a deep boom with the earth crunching in as the crater
//!   opens, longer cracks, a heavier ring of air, a rumble through the ground, a rain of clods
//!   and stones and the grit of the dust settling.
//!
//! How the game says so: an Awakened or Ascendant blow is a `WorldImpulse` from the striker and
//! a `power_seen` story (actor the striker, item the tier, amount the energy) in the same
//! frame; a Felt swing is an impulse with no energy and the `NoiseEvent` the game writes with
//! it (from the striker, [`FELT_NOISE_RATIO`] times the impulse's reach). Those impulses are
//! not also heard as explosions (`systems.rs`).

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::{NoiseEvent, StoryEvent, WorldImpulse};

use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// A Felt swing's noise radius over its impulse's reach (the game: `bend_m × 2` over
/// `bend_m × 1.25`).
pub const FELT_NOISE_RATIO: f32 = 1.6;
/// A Felt swing heard within this, m.
pub const FELT_M: f32 = 30.0;

/// How much of the world a blow touches (the RPG's `Might`, above Ordinary).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    Felt,
    Awakened,
    Ascendant,
}

impl Tier {
    pub fn parse(s: &str) -> Option<Tier> {
        Some(match s {
            "felt" => Tier::Felt,
            "awakened" => Tier::Awakened,
            "ascendant" => Tier::Ascendant,
            _ => return None,
        })
    }

    fn id(self) -> &'static str {
        match self {
            Tier::Felt => "felt",
            Tier::Awakened => "awakened",
            Tier::Ascendant => "ascendant",
        }
    }
}

/// One blow, as heard: its tier, energy (J), the air thrown (m/s) and its reach (m).
#[derive(Debug, Clone, Copy)]
pub struct Blow {
    pub tier: Tier,
    pub energy_j: f32,
    pub air_mps: f32,
    pub reach_m: f32,
}

impl Blow {
    /// How far it is heard, m: a Felt swing close by, a blow with energy as the game's own
    /// noise says (150 m × cbrt(energy / 250 kJ), 40 to 400 m).
    pub fn heard_m(&self) -> f32 {
        if self.tier == Tier::Felt || self.energy_j <= 0.0 {
            return FELT_M;
        }
        (150.0 * (self.energy_j / 250e3).cbrt()).clamp(40.0, 400.0)
    }

    /// How big within its tier: 1 at the tier's least, more for heavier blows.
    fn size(&self) -> f32 {
        match self.tier {
            Tier::Felt => (self.air_mps / 1.5).clamp(0.6, 4.5),
            Tier::Awakened => (self.energy_j / 60e3).clamp(0.5, 8.0),
            Tier::Ascendant => (self.energy_j / 0.6e6).clamp(0.5, 4.0),
        }
    }
}

/// A stone ticking as a crack opens: a dry snap and a short ring.
fn snap(f: &mut Foley, rng: &mut Noise, at: f32, amp: f32) {
    let fs = f.fs;
    let b = f.burst(
        at,
        rng.range(0.008, 0.022),
        Biquad::bandpass(fs, rng.range(1_600.0, 4_800.0), 0.9),
        amp,
        0.05,
    );
    b.grains = 0.3;
    f.strike(
        at,
        0.0006,
        amp * 0.5,
        modes(
            fs,
            rng.range(500.0, 1_300.0),
            &[(1.0, 0.05, 1.0), (2.3, 0.03, 0.5), (3.9, 0.02, 0.3)],
        ),
    );
}

/// A chip of stone (or a clod, `clod`) coming down: a click or a dull pat.
fn chip(f: &mut Foley, rng: &mut Noise, at: f32, amp: f32, clod: bool) {
    let fs = f.fs;
    if clod {
        f.strike(
            at,
            0.004,
            amp,
            modes(
                fs,
                rng.range(160.0, 320.0),
                &[(1.0, 0.06, 1.0), (1.7, 0.04, 0.5)],
            ),
        );
        f.burst(at, 0.05, Biquad::lowpass(fs, 700.0, 0.7), amp * 0.5, 0.05);
    } else {
        f.strike(
            at,
            0.0008,
            amp,
            modes(
                fs,
                rng.range(1_700.0, 3_400.0),
                &[(1.0, 0.035, 1.0), (2.6, 0.02, 0.4)],
            ),
        );
        f.burst(
            at,
            0.014,
            Biquad::bandpass(fs, 3_000.0, 0.8),
            amp * 0.4,
            0.05,
        );
    }
}

/// The air pushed down and out, and the grass flattened under it: a whump and a hush running
/// out over `len` s.
fn ring(f: &mut Foley, at: f32, len: f32, low_hz: f32, whump: f32, hush: f32) {
    let fs = f.fs;
    f.burst(at, len, Biquad::lowpass(fs, low_hz, 0.8), whump, 0.07);
    f.whoosh(at + 0.02, len * 0.8, 1_100.0, 220.0, whump * 0.3);
    let b = f.burst(
        at + 0.03,
        len * 1.4,
        Biquad::bandpass(fs, 3_200.0, 0.7),
        hush,
        0.2,
    );
    b.grains = 0.55;
    b.glide = Some((4_500.0, 2_200.0, 0.7));
}

/// One blow on the ground, heard.
/// A recorded heavy thud into earth goes under an Awakened or Ascendant blow where there is a
/// take (`falls.json`, `earth_thud`).
pub(crate) fn blow_sound(
    fs: f32,
    seed: u64,
    blow: Blow,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4d49_4748));
    let mut rng = Noise::new(seed | 1);
    let k = blow.size();
    let thud = match blow.tier {
        Tier::Felt => 0.0,
        Tier::Awakened => 0.1 * k.sqrt(),
        Tier::Ascendant => 0.16 * k.sqrt(),
    };
    if thud > 0.0 {
        let mut rec = Rec {
            recordings,
            wait,
            rng: Noise::new(seed ^ 0x5448_5544),
        };
        rec.take(&mut f, "earth_thud", 0.0, thud, 1.0);
    }
    match blow.tier {
        Tier::Felt => {
            // Air pushed down, then the grass hushing flat as it runs out.
            let a = 0.05 + 0.025 * k;
            f.burst(0.0, 0.3, Biquad::lowpass(fs, 220.0, 0.8), a * 1.6, 0.12);
            let b = f.burst(
                0.02,
                0.45 + 0.08 * k,
                Biquad::bandpass(fs, 3_500.0, 0.7),
                a * 0.45,
                0.25,
            );
            b.grains = 0.6;
            b.glide = Some((5_000.0, 2_600.0, 0.7));
            f.last(0.9);
        }
        Tier::Awakened => {
            let g = k.sqrt();
            // The blow: a deep thud into the ground and the stone splitting.
            f.strike(
                0.0,
                0.012,
                1.6 * g,
                modes(
                    fs,
                    rng.range(52.0, 60.0) / g.powf(0.15),
                    &[(1.0, 0.35, 1.0), (1.6, 0.25, 0.6), (2.7, 0.15, 0.35)],
                ),
            );
            f.burst(0.0, 0.06, Biquad::bandpass(fs, 2_500.0, 0.5), 0.45, 0.02);
            f.burst(0.0, 0.25, Biquad::lowpass(fs, 500.0, 0.7), 0.25 * g, 0.03)
                .grains = 0.4;
            // The cracks running out, ticking as they open.
            let n = 5 + (k * 1.5).min(7.0) as u32;
            let (mut t, mut gap, mut amp) = (0.03, 0.02, 0.3);
            for _ in 0..n {
                t += gap * rng.range(0.6, 1.4);
                snap(&mut f, &mut rng, t, amp);
                gap *= 1.3;
                amp *= 0.8;
            }
            // The ring of air.
            ring(&mut f, 0.01, 0.9, 120.0, 0.45 * g, 0.05 * g);
            // The ground shaken.
            f.burst(0.0, 1.4, Biquad::lowpass(fs, 70.0, 0.7), 0.25 * g, 0.05);
            // Chips and clods coming down.
            let chips = 5 + (k * 1.2).min(8.0) as u32;
            for i in 0..chips {
                let at = 0.3 + rng.range(0.0, 1.1) * rng.range(0.5, 1.0);
                let amp = rng.range(0.12, 0.35);
                chip(&mut f, &mut rng, at, amp, i % 2 == 1);
            }
            let b = f.burst(0.3, 1.0, Biquad::bandpass(fs, 4_000.0, 0.8), 0.025, 0.2);
            b.grains = 0.9;
            f.last(2.2);
        }
        Tier::Ascendant => {
            let g = k.sqrt();
            // The blow and the land giving way.
            f.strike(
                0.0,
                0.018,
                2.4 * g,
                modes(
                    fs,
                    rng.range(36.0, 42.0) / g.powf(0.15),
                    &[(1.0, 0.7, 1.0), (1.5, 0.45, 0.6), (2.4, 0.25, 0.4)],
                ),
            );
            f.burst(0.0, 0.08, Biquad::bandpass(fs, 2_000.0, 0.5), 0.55, 0.02);
            f.burst(0.0, 2.4, Biquad::lowpass(fs, 45.0, 0.7), 0.6 * g, 0.02);
            // The earth crunching in as the crater opens.
            let b = f.burst(0.02, 0.55, Biquad::lowpass(fs, 450.0, 0.7), 0.35 * g, 0.08);
            b.grains = 0.5;
            b.wobble = 0.3;
            // Long cracks.
            let n = 10 + (k * 3.0).min(8.0) as u32;
            let (mut t, mut gap, mut amp) = (0.03, 0.018, 0.35);
            for _ in 0..n {
                t += gap * rng.range(0.6, 1.4);
                snap(&mut f, &mut rng, t, amp);
                gap *= 1.2;
                amp *= 0.86;
            }
            // A heavier ring of air, and the rumble through the ground.
            ring(&mut f, 0.01, 1.4, 90.0, 0.65 * g, 0.07 * g);
            f.burst(0.05, 3.0, Biquad::lowpass(fs, 90.0, 0.7), 0.3 * g, 0.08)
                .wobble = 0.4;
            // A rain of clods and stones, the earth pattering, the dust settling.
            let chips = 12 + (k * 6.0).min(12.0) as u32;
            for i in 0..chips {
                let at = 0.5 + rng.range(0.0, 1.9) * rng.range(0.4, 1.0);
                let amp = rng.range(0.15, 0.4);
                chip(&mut f, &mut rng, at, amp, i % 3 != 0);
            }
            let b = f.burst(0.6, 2.0, Biquad::lowpass(fs, 1_500.0, 0.7), 0.05, 0.15);
            b.grains = 0.8;
            let b = f.burst(1.0, 3.0, Biquad::bandpass(fs, 5_000.0, 0.8), 0.02, 0.2);
            b.grains = 0.95;
            f.last(4.5);
        }
    }
    f
}

/// What is kept of this frame's impulses and noises between them.
#[derive(Resource, Default)]
pub struct Mighty {
    played: u64,
}

/// Blows of power, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn mighty_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut impulses: MessageReader<WorldImpulse>,
    mut noises: MessageReader<NoiseEvent>,
    mut stories: MessageReader<StoryEvent>,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Mighty>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !settings.power_blows || !audio.is_running() {
        impulses.clear();
        noises.clear();
        stories.clear();
        return;
    }
    let seen: Vec<(Entity, Tier, f32)> = stories
        .read()
        .filter(|s| s.kind == "power_seen")
        .filter_map(|s| Some((s.actor?, Tier::parse(&s.item)?, s.amount as f32)))
        .collect();
    let noises: Vec<NoiseEvent> = noises.read().copied().collect();
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for i in impulses.read() {
        let Some(who) = i.source else { continue };
        let blow = if let Some(&(_, tier, energy_j)) = seen.iter().find(|s| s.0 == who) {
            Blow {
                tier,
                energy_j,
                air_mps: i.strength,
                reach_m: i.radius,
            }
        } else if is_felt(i, &noises) {
            Blow {
                tier: Tier::Felt,
                energy_j: 0.0,
                air_mps: i.strength,
                reach_m: i.radius,
            }
        } else {
            continue;
        };
        let at = i.center;
        let heard = blow.heard_m();
        if at.distance(ears) > f64::from(heard) {
            continue;
        }
        state.played += 1;
        let (near, gain) = match blow.tier {
            Tier::Felt => (1.5, 0.0),
            Tier::Awakened => (3.0 + 0.3 * blow.reach_m, 2.0),
            Tier::Ascendant => (4.0 + 0.3 * blow.reach_m, 4.0),
        };
        let id = audio.play(
            blow_sound(fs, state.played ^ 0x504f_5745, blow, &mut recordings, wait),
            PlayOptions::at(at)
                .range(near, heard * 2.0)
                .gain_db(gain)
                .reverb(0.4)
                .outdoors(),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: format!("power.{}", blow.tier.id()),
                loudness: match blow.tier {
                    Tier::Felt => 0.2,
                    Tier::Awakened => 0.8,
                    Tier::Ascendant => 1.0,
                },
            });
        }
    }
}

/// A Felt swing's impulse: no energy or heat, from a body, with the game's noise beside it.
pub(crate) fn is_felt(i: &WorldImpulse, noises: &[NoiseEvent]) -> bool {
    i.energy_j <= 0.0
        && i.heat_c <= 0.0
        && i.source.is_some()
        && noises.iter().any(|n| {
            n.source == i.source
                && (n.radius - i.radius * FELT_NOISE_RATIO).abs() < 0.05
                && n.position.distance(i.center - DVec3::Y * 0.3) < 0.05
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    fn render(mut s: Foley) -> Vec<f32> {
        let mut buf = vec![0.0f32; 48_000 * 6];
        let n = s.fill(&mut buf);
        assert!(n < buf.len(), "never ends");
        buf.truncate(n);
        buf
    }

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|v| v * v).sum::<f32>() / s.len().max(1) as f32).sqrt()
    }

    #[test]
    fn each_tier_is_bigger_and_longer_than_the_last() {
        let felt = render(blow_sound(
            48_000.0,
            1,
            Blow {
                tier: Tier::Felt,
                energy_j: 0.0,
                air_mps: 3.0,
                reach_m: 2.0,
            },
            &mut Recordings::default(),
            false,
        ));
        let awakened = render(blow_sound(
            48_000.0,
            1,
            Blow {
                tier: Tier::Awakened,
                energy_j: 150e3,
                air_mps: 10.0,
                reach_m: 5.0,
            },
            &mut Recordings::default(),
            false,
        ));
        let ascendant = render(blow_sound(
            48_000.0,
            1,
            Blow {
                tier: Tier::Ascendant,
                energy_j: 1.0e6,
                air_mps: 22.0,
                reach_m: 9.0,
            },
            &mut Recordings::default(),
            false,
        ));
        assert!(felt.len() < awakened.len() && awakened.len() < ascendant.len());
        let r: Vec<f32> = [&felt, &awakened, &ascendant]
            .iter()
            .map(|s| rms(&s[..24_000.min(s.len())]))
            .collect();
        assert!(r[0] < r[1] && r[1] < r[2], "{r:?}");
        for s in [&felt, &awakened, &ascendant] {
            let p = s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(p > 0.01 && p < 1.5, "{p}");
        }
        // Chips still coming down after the thud has died.
        let late = rms(&awakened[48_000..72_000]);
        assert!(late > 1e-4, "{late}");
    }

    #[test]
    fn a_felt_swing_is_known_by_its_noise() {
        let who = Entity::from_bits(7 << 32 | 3);
        let i = WorldImpulse {
            center: DVec3::new(2.0, 0.3, 1.0),
            radius: 2.5,
            strength: 3.0,
            energy_j: 0.0,
            heat_c: 0.0,
            source: Some(who),
        };
        let noise = NoiseEvent {
            position: DVec3::new(2.0, 0.0, 1.0),
            radius: 4.0,
            source: Some(who),
        };
        assert!(is_felt(&i, &[noise]));
        assert!(!is_felt(&i, &[]));
        let other = NoiseEvent {
            radius: 12.0,
            ..noise
        };
        assert!(!is_felt(&i, &[other]));
    }
}
