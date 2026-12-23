//! The hero hiding in a chest, a crate or the hay (the RPG's hiding places: the story words
//! `hid`, `came_out` and `found_hiding`), heard from inside.
//!
//! * **Settled in** (`hid`, item `chest` or `crate`, as the lid drops shut over them): the
//!   body folding down in the box, a knee knocking hollow on its boards, the planks creaking
//!   under the weight, the clothes. In the hay (item `hay`, the burrowing is `crawl.rs`'s): the
//!   straw settling over the back.
//! * **Inside**: the world muffled, a box more ([`BOX_MUFFLE`]) than the hay ([`HAY_MUFFLE`]),
//!   eased in over [`MUFFLE_IN_S`]; the hero's own breath close in the dark every
//!   [`BREATH_EVERY_S`] or so, and now and then a shift of the weight (a board creaking, the
//!   straw rustling). With someone within [`CLOSE_M`] of the place the breath is held and the
//!   heart is heard thudding instead.
//! * **Out** (`came_out`, or the hero moved off the spot, as the lid comes up from inside or
//!   the hay is crawled out of): the world back at once; from a box, the boots dropped out onto
//!   the ground. **Found** (`found_hiding`, target the hero): the world back and a sharp gasp.
//!
//! The breath and the heart are on the voice bus, so the muffling (the mixer's daze, world
//! buses only) leaves them close. Setting `stealthy`.

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::AnimationParams;
use engine_world::{Interactor, StoryEvent};

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::crawl::straw;
use crate::daze::Daze;
use crate::dsp::{Biquad, Noise};
use crate::foley::modes;
use crate::mixer::Bus;
use crate::recordings::Recordings;
use crate::rescue::{CLOTH_RMS, kneel, scuff};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// How muffled the world is from inside a shut box and from under the hay (the mixer's daze,
/// 0..1: 0.45 is about 4.4 kHz and 8 dB down, 0.3 about 7.9 kHz and 5 dB down).
pub const BOX_MUFFLE: f32 = 0.45;
pub const HAY_MUFFLE: f32 = 0.3;
/// The muffling eased in after the lid shuts, s (out at once).
pub const MUFFLE_IN_S: f64 = 0.35;
/// The hero's breath inside, every so often, s; a shift of the weight, s.
pub const BREATH_EVERY_S: f64 = 4.2;
pub const SHIFT_EVERY_S: f64 = 13.0;
/// Someone this near the place, m: the breath held, the heart heard.
pub const CLOSE_M: f64 = 4.0;
/// The hero moved this far off where they hid, m: out.
pub const MOVED_M: f64 = 0.35;
/// The heart's beat while someone is close, s.
pub const HEART_EVERY_S: f64 = 0.62;

/// What is heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hide {
    /// Folding down into a box, or settled under the hay.
    Settle { hay: bool },
    /// A breath in the dark.
    Breath,
    /// Two beats of the heart, someone close.
    Heart,
    /// The weight shifted: a board creaking, or the straw.
    Shift { hay: bool },
    /// Out of a box onto the ground.
    OutOfBox,
    /// Found: a gasp.
    Found,
}

impl Hide {
    pub fn cue(self) -> &'static str {
        match self {
            Hide::Settle { hay: false } => "hide.settle_box",
            Hide::Settle { hay: true } => "hide.settle_hay",
            Hide::Breath => "hide.breath",
            Hide::Heart => "hide.heart",
            Hide::Shift { hay: false } => "hide.shift_box",
            Hide::Shift { hay: true } => "hide.shift_hay",
            Hide::OutOfBox => "hide.out_of_box",
            Hide::Found => "hide.found",
        }
    }

    /// The hero's own body, heard inside the ears: unmuffled.
    fn close(self) -> bool {
        matches!(self, Hide::Breath | Hide::Heart | Hide::Found)
    }
}

/// Planks creaking under a weight shifting in a box.
fn boards(m: &mut MomentSound, rng: &mut Noise, at: f32, amp: f32) {
    let fs = m.fs;
    let rate = rng.range(30.0, 55.0);
    m.foley.squeal(
        at,
        (rng.range(0.2, 0.4) * rate) as u32,
        rate,
        0.016 * amp,
        modes(
            fs,
            rng.range(260.0, 380.0),
            &[(1.0, 0.05, 1.0), (2.4, 0.03, 0.5), (4.1, 0.015, 0.25)],
        ),
    );
}

/// One of the sounds above.
pub(crate) fn hide_sound(
    fs: f32,
    what: Hide,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4849_4445),
    };
    let len = match what {
        Hide::Settle { hay: false } => {
            // Ducked down: a knee knocking hollow on the boards, the other, the planks taking
            // the weight, the clothes folding.
            for (t, force) in [(0.0, 0.3), (0.16, 0.22)] {
                m.foley.strike(
                    t,
                    0.006,
                    force,
                    modes(
                        fs,
                        rng.range(150.0, 210.0),
                        &[(1.0, 0.06, 1.0), (2.3, 0.035, 0.6), (3.9, 0.02, 0.3)],
                    ),
                );
            }
            rec.take(&mut m.foley, "cloth", 0.05, CLOTH_RMS * 0.9, 0.5);
            boards(&mut m, &mut rng, 0.25, 1.0);
            rec.take(&mut m.foley, "cloth", 0.7, CLOTH_RMS * 0.5, 0.4);
            boards(&mut m, &mut rng, 1.0, 0.5);
            1.6
        }
        Hide::Settle { hay: true } => {
            straw(&mut m.foley, &mut rec, &mut rng, 0.0, 0.012, 0.8);
            straw(&mut m.foley, &mut rec, &mut rng, 0.9, 0.007, 0.5);
            1.6
        }
        Hide::Breath => {
            // In through the nose, a beat, out slow.
            let a = rng.range(0.008, 0.011);
            let b = m
                .foley
                .burst(0.0, 0.9, Biquad::bandpass(fs, 1_400.0, 0.9), a, 0.35);
            b.grains = 0.08;
            b.glide = Some((1_100.0, 1_600.0, 0.9));
            let b = m
                .foley
                .burst(1.2, 1.3, Biquad::bandpass(fs, 900.0, 0.7), a * 1.1, 0.6);
            b.grains = 0.08;
            b.glide = Some((1_000.0, 750.0, 0.7));
            2.6
        }
        Hide::Heart => {
            // Lub-dub, low and close.
            for (t, force) in [(0.0, 0.08), (0.17, 0.05)] {
                m.foley.strike(
                    t,
                    0.014,
                    force,
                    modes(
                        fs,
                        rng.range(46.0, 52.0),
                        &[(1.0, 0.16, 1.0), (1.8, 0.08, 0.35), (3.0, 0.05, 0.12)],
                    ),
                );
            }
            0.6
        }
        Hide::Shift { hay: false } => {
            boards(&mut m, &mut rng, 0.0, 0.8);
            rec.take(&mut m.foley, "cloth", 0.1, CLOTH_RMS * 0.4, 0.3);
            0.8
        }
        Hide::Shift { hay: true } => {
            straw(&mut m.foley, &mut rec, &mut rng, 0.0, 0.005, 0.5);
            0.8
        }
        Hide::OutOfBox => {
            // A hand on the rim, a creak, the boots dropping out onto the ground.
            boards(&mut m, &mut rng, 0.0, 0.7);
            rec.take(&mut m.foley, "cloth", 0.1, CLOTH_RMS * 0.7, 0.4);
            kneel(&mut m.foley, &mut rec, &mut rng, 0.45);
            scuff(&mut m.foley, &mut rec, 0.6, 0.5);
            1.2
        }
        Hide::Found => {
            let b = m
                .foley
                .burst(0.0, 0.3, Biquad::bandpass(fs, 1_500.0, 1.2), 0.05, 0.06);
            b.glide = Some((1_100.0, 2_200.0, 1.2));
            b.grains = 0.1;
            0.6
        }
    };
    m.len = len;
    m.foley.last(len);
    m
}

#[derive(Debug, Clone, Copy)]
struct Hidden {
    hero: Entity,
    place: Option<Entity>,
    hay: bool,
    /// Where the hero was when they hid.
    at: DVec3,
    since: f64,
    next_breath: f64,
    next_shift: f64,
    next_heart: f64,
}

/// The hero hidden, if they are.
#[derive(Resource, Default)]
pub struct Hiding {
    hidden: Option<Hidden>,
    played: u64,
    /// The muffling now, 0..1.
    muffle: f32,
}

impl Hiding {
    /// How muffled the world is now, 0..1 (for tests and examples).
    pub fn muffle(&self) -> f32 {
        self.muffle
    }
}

/// The hero hiding, heard from inside (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn hide_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    heroes: Query<&GlobalTransform, With<Interactor>>,
    people: Query<(Entity, &GlobalTransform), With<AnimationParams>>,
    places: Query<&GlobalTransform>,
    mut state: ResMut<Hiding>,
    mut daze: ResMut<Daze>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    let mut moments: Vec<(Hide, DVec3)> = Vec::new();
    for s in stories.read() {
        match s.kind.as_str() {
            "hid" => {
                let Some(h) = s.actor else { continue };
                let Ok(t) = heroes.get(h) else { continue };
                let hay = s.item == "hay";
                let at = t.translation();
                st.hidden = Some(Hidden {
                    hero: h,
                    place: s.target,
                    hay,
                    at,
                    since: now,
                    next_breath: now + 2.5,
                    next_shift: now + SHIFT_EVERY_S * 0.7,
                    next_heart: now,
                });
                moments.push((Hide::Settle { hay }, at + DVec3::Y * 0.4));
            }
            "came_out" => {
                if let Some(hd) = st.hidden.take()
                    && !hd.hay
                {
                    let at = heroes.get(hd.hero).map_or(hd.at, |t| t.translation());
                    moments.push((Hide::OutOfBox, at + DVec3::Y * 0.3));
                }
                // Already out on moving off: the boots are still heard landing.
                else if s.item != "hay"
                    && let Some(h) = s.actor
                    && let Ok(t) = heroes.get(h)
                {
                    moments.push((Hide::OutOfBox, t.translation() + DVec3::Y * 0.3));
                }
            }
            "found_hiding" => {
                if let Some(hd) = st.hidden.take() {
                    let at = heroes.get(hd.hero).map_or(hd.at, |t| t.translation());
                    moments.push((Hide::Found, at + DVec3::Y * 1.2));
                }
            }
            _ => {}
        }
    }
    // Moved off the spot (the lid coming up from inside, crawling out, a load): out.
    if let Some(hd) = st.hidden
        && heroes
            .get(hd.hero)
            .map_or(true, |t| t.translation().distance(hd.at) > MOVED_M)
    {
        st.hidden = None;
    }
    let mut target = 0.0;
    if let Some(hd) = st.hidden.as_mut() {
        let full = if hd.hay { HAY_MUFFLE } else { BOX_MUFFLE };
        target = full * ((now - hd.since) / MUFFLE_IN_S).min(1.0) as f32;
        let centre = hd
            .place
            .and_then(|p| places.get(p).ok())
            .map_or(hd.at, |t| t.translation());
        let someone_close = people
            .iter()
            .any(|(e, t)| e != hd.hero && t.translation().distance(centre) < CLOSE_M);
        let at = hd.at + DVec3::Y * 0.6;
        if someone_close {
            // Holding the breath, the heart thudding.
            if now >= hd.next_heart {
                moments.push((Hide::Heart, at));
                hd.next_heart = now + HEART_EVERY_S;
            }
            hd.next_breath = hd.next_breath.max(now + 1.5);
        } else if now >= hd.next_breath {
            moments.push((Hide::Breath, at));
            let jitter = (st.played % 7) as f64 / 7.0;
            hd.next_breath = now + BREATH_EVERY_S * (0.85 + 0.3 * jitter);
        }
        if now >= hd.next_shift && !someone_close {
            moments.push((Hide::Shift { hay: hd.hay }, at));
            let jitter = (st.played % 5) as f64 / 5.0;
            hd.next_shift = now + SHIFT_EVERY_S * (0.7 + 0.6 * jitter);
        }
    }
    let running = audio.is_running() && settings.stealthy;
    st.muffle = if running { target } else { 0.0 };
    daze.hidden = st.muffle;
    if !running {
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (what, p) in moments {
        st.played += 1;
        let seed = 0x4849_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let m = hide_sound(fs, what, seed, &mut recordings, wait);
        let opts = PlayOptions::at(p).range(1.0, 12.0).reverb(0.1);
        let opts = if what.close() {
            opts.bus(Bus::Voice).no_propagation_delay()
        } else {
            opts
        };
        let id = audio.play(m, opts);
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: what.cue().into(),
                loudness: 0.2,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    #[test]
    fn every_hiding_sound_sounds_without_recordings() {
        let fs = 48_000.0;
        for what in [
            Hide::Settle { hay: false },
            Hide::Settle { hay: true },
            Hide::Breath,
            Hide::Heart,
            Hide::Shift { hay: false },
            Hide::Shift { hay: true },
            Hide::OutOfBox,
            Hide::Found,
        ] {
            let mut recordings = Recordings::default();
            let mut m = hide_sound(fs, what, 3, &mut recordings, false);
            let mut buf = vec![0.0; (m.len * fs) as usize + 4_800];
            let n = m.fill(&mut buf);
            let x = &buf[..n];
            let rms = (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt();
            assert!(rms > 1e-5, "{what:?} silent ({rms})");
        }
    }
}
