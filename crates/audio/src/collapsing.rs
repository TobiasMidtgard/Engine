//! A structure giving way (Destruction's collapse: pieces left without support coming down
//! together), and the rule that keeps spell impacts from also going off as bombs.
//!
//! * **Giving way**: the moment a wall or a span loses its hold, a deep crack runs through it,
//!   the load groans and grinds as it shifts, grit and dust pour out and the ground rumbles.
//!   The pieces' own landings are heard where they hit (contacts); this is the structure
//!   going, heard instead of the bang its push of air used to make. Known by the collapse's
//!   impulse (no energy, no heat, no source) and the noise beside it at the same place
//!   (Destruction: radius `20 × size`, 10 to 120 m, for an impulse reaching `3 × size`).
//! * **Spell impacts**: Magic's forceful spells push the air with an impulse as they land,
//!   and say how they look with a spell impact cue, which `spells.rs` voices in the spell's own
//!   family. An impulse within [`CUE_NEAR_M`] of an impact cue (in the same frame or the one
//!   either side) is the spell's, not an explosion; explosions wait one frame to know.

use engine_core::math::DVec3;
use engine_world::{NoiseEvent, WorldImpulse};

use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;

/// How near a spell's impact cue an impulse is the spell's own, m.
pub const CUE_NEAR_M: f64 = 2.0;

/// The collapse's size (Destruction: `cbrt(mass / 500)`, 0.4 to 4) when `i` is a collapse's
/// push of air with its noise in `noises`.
pub(crate) fn collapse_size(i: &WorldImpulse, noises: &[NoiseEvent]) -> Option<f32> {
    if i.source.is_some() || i.energy_j > 0.0 || i.heat_c > 0.0 {
        return None;
    }
    let size = i.radius / 3.0;
    if !(0.39..=4.01).contains(&size) {
        return None;
    }
    let radius = (20.0 * size).clamp(10.0, 120.0);
    noises
        .iter()
        .any(|n| {
            n.source.is_none()
                && n.position.distance(i.center) < 0.01
                && (n.radius - radius).abs() < 0.05
        })
        .then_some(size)
}

/// A structure of `size` giving way: the crack, the groan and grind, the grit and the rumble.
/// Recorded rubble pouring and wood cracking go under it where there are takes (`falls.json`).
pub(crate) fn giving_way_sound(
    fs: f32,
    seed: u64,
    size: f32,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4749_5645));
    let mut rng = Noise::new(seed | 1);
    let k = size.clamp(0.4, 4.0);
    let g = k.sqrt();
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5255_4242),
    };
    let rubble = rec.take(&mut f, "rubble_collapse", 0.06, 0.05 * g, 1.5 + 0.7 * k);
    let crack = rec.take(&mut f, "wood_crack", 0.0, 0.06 * g, 0.7);
    if rubble || crack {
        f.synth = 0.6;
    }
    let low = 1.0 / k.powf(0.25);
    // The crack running through it: a sharp split and a run of smaller ones.
    f.burst(0.0, 0.05, Biquad::bandpass(fs, 1_800.0, 0.6), 0.4 * g, 0.03);
    f.strike(
        0.0,
        0.004,
        0.9 * g,
        modes(
            fs,
            rng.range(110.0, 160.0) * low,
            &[(1.0, 0.25, 1.0), (2.3, 0.12, 0.5), (3.7, 0.07, 0.3)],
        ),
    );
    let mut t = 0.0;
    for i in 0..(4 + (k * 3.0) as u32) {
        t += rng.range(0.02, 0.09) * (1.0 + i as f32 * 0.15);
        let a = rng.range(0.08, 0.25) * g;
        let b = f.burst(
            t,
            rng.range(0.008, 0.03),
            Biquad::bandpass(fs, rng.range(900.0, 3_000.0), 0.9),
            a,
            0.05,
        );
        b.grains = 0.3;
        f.strike(
            t,
            0.002,
            a,
            modes(
                fs,
                rng.range(200.0, 500.0) * low,
                &[(1.0, 0.06, 1.0), (2.6, 0.03, 0.4)],
            ),
        );
    }
    // The load shifting: a groan of slow stick-slip and a grinding.
    f.squeal(
        0.05,
        (10.0 + 8.0 * k) as u32,
        rng.range(14.0, 22.0) * low,
        0.15 * g,
        modes(
            fs,
            rng.range(70.0, 110.0) * low,
            &[(1.0, 0.15, 1.0), (2.2, 0.08, 0.5), (3.9, 0.05, 0.25)],
        ),
    );
    let b = f.burst(
        0.08,
        0.9 + 0.3 * k,
        Biquad::bandpass(fs, 450.0 * low, 0.8),
        0.12 * g,
        0.3,
    );
    b.grains = 0.6;
    b.wobble = 0.4;
    // Grit and dust pouring, and the ground rumbling.
    let b = f.burst(
        0.15,
        1.4 + 0.5 * k,
        Biquad::bandpass(fs, 3_000.0, 0.6),
        0.05 * g,
        0.2,
    );
    b.grains = 0.9;
    f.burst(
        0.0,
        1.5 + 0.6 * k,
        Biquad::lowpass(fs, 70.0 * low, 0.7),
        0.3 * g,
        0.08,
    )
    .wobble = 0.3;
    f.last(2.2 + 0.7 * k);
    f
}

/// Whether a spell's impact cue (from `cues`, where each landed) is close enough to `at` for an
/// impulse there to be the spell's own.
pub(crate) fn near_a_cue(at: DVec3, cues: &[(DVec3, u8)]) -> bool {
    cues.iter().any(|(c, _)| c.distance(at) < CUE_NEAR_M)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    #[test]
    fn a_collapse_is_known_by_its_noise_and_gives_way_with_a_crack_and_a_rumble() {
        let i = WorldImpulse {
            center: DVec3::new(3.0, 2.0, 1.0),
            radius: 4.5,
            strength: 9.0,
            energy_j: 0.0,
            heat_c: 0.0,
            source: None,
        };
        let n = NoiseEvent {
            position: i.center,
            radius: 30.0,
            source: None,
        };
        assert!(collapse_size(&i, &[n]).is_some_and(|s| (s - 1.5).abs() < 1e-4));
        assert!(collapse_size(&i, &[]).is_none());
        let bang = WorldImpulse { energy_j: 2e5, ..i };
        assert!(collapse_size(&bang, &[n]).is_none());
        let mut f = giving_way_sound(48_000.0, 4, 1.5, &mut Recordings::default(), false);
        let mut buf = vec![0.0f32; 48_000 * 6];
        let len = f.fill(&mut buf);
        assert!(len < buf.len() && len > 48_000 * 2);
        let p = buf.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(p > 0.05 && p < 1.5, "{p}");
        let late: f32 = buf[48_000..72_000].iter().map(|v| v * v).sum::<f32>() / 24_000.0;
        assert!(late.sqrt() > 1e-3, "{}", late.sqrt());
    }

    #[test]
    fn an_impulse_by_a_spell_impact_is_the_spells() {
        let cues = [(DVec3::new(10.0, 0.0, 0.0), 0)];
        assert!(near_a_cue(DVec3::new(10.5, 0.4, 0.0), &cues));
        assert!(!near_a_cue(DVec3::new(20.0, 0.0, 0.0), &cues));
    }
}
