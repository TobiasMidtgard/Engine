//! Landing the catch (the NPC module's `catch.rs`): fishers home with fish set a board up on
//! trestles at the landing and sell off it.
//!
//! * **Laid out** (story `catch_landed`, the fisher): fish slapped down wet on the board, one
//!   after another.
//! * **Sold** (story `fish_sale`, the fisher): a fish lifted off the board and wrapped in a
//!   cloth for the buyer's basket, then the pennies counted into the fisher's hand
//!   (the shop fronts' own sounds, `shops.rs`).
//! * **Sold out** (story `fish_sold`): the board lifted off its trestles and knocked down
//!   flat to carry.
//! * **The net hung** (story `net_hung`, the fisher): the wet net heaved over the rack's pole,
//!   the pole knocking in its forks and creaking, the wooden floats clacking, then the water
//!   dripping out of it. Mending it there under its `mend` param is the net maker's work
//!   (`trades.rs`).
//! * **The guts** (trigger `toss_scrap` from someone gutting at the board, param `chop`):
//!   thrown aside, landing with a wet slap on the stones a step to the side.
//!
//! The cries over the board are the hawkers' (`hawkers.rs`), the gutting knife the work's
//! (`work.rs`), the net's flop over the rack the laundry's hang (`laundry.rs`), and the
//! buyers' baskets the hauling's (`haul.rs`).

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::shops::{Front, Goods, shop_sound};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Heard within this far, m.
pub const REACH_M: f32 = 22.0;
/// Guts land this far to the thrower's side (m), this long after the toss (s).
const GUTS_SIDE_M: f64 = 1.6;
const GUTS_FLIGHT_S: f32 = 0.35;
/// Pennies for a fish.
const FISH_PENNIES: f32 = 3.0;

/// A moment at the landing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landing {
    LaidOut,
    Sold,
    SoldOut,
    Guts,
    NetHung,
}

impl Landing {
    pub fn cue(self) -> &'static str {
        match self {
            Landing::LaidOut => "landing.laid_out",
            Landing::Sold => "landing.sold",
            Landing::SoldOut => "landing.sold_out",
            Landing::Guts => "landing.guts",
            Landing::NetHung => "landing.net_hung",
        }
    }

    fn gain_db(self) -> f32 {
        match self {
            Landing::Guts => -1.0,
            Landing::NetHung => 3.0,
            _ => 0.0,
        }
    }
}

/// The parts of a moment: (sound, delay s).
pub(crate) fn landing_sound(
    fs: f32,
    what: Landing,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Vec<(Foley, f32)> {
    match what {
        Landing::LaidOut => {
            let mut parts = Vec::new();
            let mut at = 0.0;
            for k in 0..3u64 {
                let (f, len) = shop_sound(
                    fs,
                    Front::Lay(Goods::Fish),
                    seed ^ (k << 20),
                    recordings,
                    wait,
                );
                parts.push((f, at));
                at += len.min(1.2) + 0.2;
            }
            parts
        }
        Landing::Sold => {
            let (hand, len) = shop_sound(fs, Front::Hand(Goods::Fish), seed, recordings, wait);
            let (paid, _) = shop_sound(
                fs,
                Front::Paid(FISH_PENNIES),
                seed ^ 0x5041_4944,
                recordings,
                wait,
            );
            vec![(hand, 0.0), (paid, len + 0.3)]
        }
        Landing::SoldOut => {
            let mut rng = Noise::new(seed | 1);
            let mut f = Foley::new(fs, Noise::new(seed ^ 0x534f_4c44));
            let mut rec = Rec {
                recordings,
                wait,
                rng: Noise::new(seed ^ 0x4c41_4e44),
            };
            // The board lifted off its trestles, then laid flat on them to carry.
            crate::shops::board_knock(&mut f, &mut rng, &mut rec, 0.0, 0.5);
            crate::shops::slide(&mut f, &mut rng, 0.15, 0.35);
            crate::shops::board_knock(&mut f, &mut rng, &mut rec, 0.9, 0.7);
            crate::shops::board_knock(&mut f, &mut rng, &mut rec, 1.25, 0.4);
            f.last(1.8);
            vec![(f, 0.0)]
        }
        Landing::NetHung => {
            let mut rng = Noise::new(seed | 1);
            let mut f = Foley::new(fs, Noise::new(seed ^ 0x4e45_5448));
            let mut rec = Rec {
                recordings,
                wait,
                rng: Noise::new(seed ^ 0x4e45_5452),
            };
            // The wet net heaved over the rack's pole: the pole knocks in its forks and
            // creaks under the weight, the wooden floats clack against it and each other.
            let pole = |f: &mut Foley, at: f32, force: f32, rng: &mut Noise| {
                let hz = rng.range(150.0, 210.0);
                f.strike(
                    at,
                    0.003,
                    force,
                    modes(
                        fs,
                        hz,
                        &[(1.0, 0.09, 1.0), (2.4, 0.05, 0.45), (4.1, 0.025, 0.2)],
                    ),
                );
            };
            pole(&mut f, 0.05, 0.16, &mut rng);
            pole(&mut f, 0.5, 0.08, &mut rng);
            let rate = rng.range(35.0, 60.0);
            f.squeal(
                0.12,
                (0.45 * rate) as u32,
                rate,
                0.05,
                modes(
                    fs,
                    rng.range(420.0, 640.0),
                    &[(1.0, 0.04, 1.0), (2.2, 0.025, 0.5), (3.9, 0.015, 0.25)],
                ),
            );
            let mut at = 0.08;
            if rec.take(&mut f, "wood_floats", 0.1, 0.03, 1.0) {
                at = 1.1;
            } else {
                for _ in 0..rng.range(7.0, 11.0) as usize {
                    at += rng.range(0.04, 0.16);
                    let hz = rng.range(650.0, 1_150.0);
                    f.strike(
                        at,
                        0.0015,
                        rng.range(0.03, 0.08),
                        modes(fs, hz, &[(1.0, 0.025, 1.0), (2.6, 0.012, 0.35)]),
                    );
                }
            }
            // The mesh settling with a wet slap.
            if !rec.take(&mut f, "wet_net", 0.3, 0.03, 1.4) {
                let b = f.burst(0.3, 0.16, Biquad::bandpass(fs, 1_100.0, 0.7), 0.05, 0.05);
                b.grains = 0.6;
            }
            f.last(at + 0.4);
            let mut parts = vec![(f, 0.0)];
            // Then the water running out of it, a few drops at a time.
            for k in 0..4u64 {
                let d = crate::soaked::drip_sound(fs, seed ^ (k << 24), 0.4, recordings, wait);
                parts.push((d, 0.9 + k as f32 * 0.7));
            }
            parts
        }
        Landing::Guts => {
            let mut rng = Noise::new(seed | 1);
            let mut f = Foley::new(fs, Noise::new(seed ^ 0x4755_5453));
            let mut rec = Rec {
                recordings,
                wait,
                rng: Noise::new(seed ^ 0x4f46_4641),
            };
            crate::market::splat(&mut f, 0.0, 0.18, 0.9, &mut rng, &mut rec);
            f.last(0.8);
            vec![(f, GUTS_FLIGHT_S)]
        }
    }
}

/// Sounds played at the landing.
#[derive(Resource, Default)]
pub struct Landings {
    played: u64,
}

/// The catch landed and sold, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn landing_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut stories: MessageReader<StoryEvent>,
    mut triggers: MessageReader<AnimationTrigger>,
    bodies: Query<(&GlobalTransform, Option<&AnimationParams>)>,
    mut state: ResMut<Landings>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let st = &mut *state;
    let mut moments: Vec<(DVec3, Landing, Entity)> = Vec::new();
    let ahead = |t: &GlobalTransform, out: f64, side: f64| {
        let mut fwd = t.forward().as_dvec3();
        fwd.y = 0.0;
        let fwd = fwd.normalize_or_zero();
        let right = DVec3::new(-fwd.z, 0.0, fwd.x);
        t.translation() + fwd * out + right * side
    };
    for s in stories.read() {
        let what = match s.kind.as_str() {
            "catch_landed" if s.amount > 0.0 => Landing::LaidOut,
            "fish_sale" => Landing::Sold,
            "fish_sold" => Landing::SoldOut,
            "net_hung" => Landing::NetHung,
            _ => continue,
        };
        let Some(who) = s.actor else {
            continue;
        };
        let Ok((t, _)) = bodies.get(who) else {
            continue;
        };
        moments.push((ahead(t, 0.6, 0.0) + DVec3::Y * 0.85, what, who));
    }
    for t in triggers.read() {
        if t.name != "toss_scrap" {
            continue;
        }
        let Ok((at, params)) = bodies.get(t.entity) else {
            continue;
        };
        // Only guts from the gutting board: a stallholder's scrap to the dog is the dog's.
        if !params.is_some_and(|p| p.get("chop") > 0.5) {
            continue;
        }
        let side = if st.played.is_multiple_of(2) {
            GUTS_SIDE_M
        } else {
            -GUTS_SIDE_M
        };
        moments.push((ahead(at, 0.4, side), Landing::Guts, t.entity));
    }
    if !audio.is_running() || !settings.landing {
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let ears = audio.listener_position();
    for (p, what, _who) in moments {
        if p.distance(ears) > f64::from(REACH_M) {
            continue;
        }
        st.played += 1;
        let seed = 0x4c41_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        for (k, (f, delay)) in landing_sound(fs, what, seed, &mut recordings, wait)
            .into_iter()
            .enumerate()
        {
            let id = audio.play_boxed(
                Box::new(f),
                PlayOptions::at(p)
                    .range(1.2, REACH_M)
                    .delay(delay)
                    .gain_db(what.gain_db())
                    .reverb(0.15)
                    .outdoors(),
            );
            if k == 0 && !id.is_none() {
                cues.write(AudioCue {
                    voice: id,
                    position: Some(p),
                    name: what.cue().into(),
                    loudness: 0.08,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    #[test]
    fn every_landing_moment_is_heard_ends_and_none_clip() {
        let mut rec = Recordings::default();
        for what in [
            Landing::LaidOut,
            Landing::Sold,
            Landing::SoldOut,
            Landing::Guts,
            Landing::NetHung,
        ] {
            for seed in [3, 8, 21] {
                for (mut f, _) in landing_sound(FS, what, seed, &mut rec, false) {
                    let mut buf = vec![0.0f32; (6.0 * FS) as usize];
                    let n = f.fill(&mut buf);
                    assert!(n < buf.len(), "{what:?} never ends");
                    let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
                    assert!(peak > 0.003 && peak < 0.99, "{what:?} {peak}");
                }
            }
        }
    }
}
