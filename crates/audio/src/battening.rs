//! Battening down as a storm blows in (NPC AI's `storm.rs`): while the storm brews (story
//! `storm_coming` until `storm_over`) each `pack_in` is someone sheeting a woodpile or a
//! stall's goods, and in the while after it has blown over ([`UNCOVER_FROM_S`] ..
//! [`UNCOVER_TO_S`]) taking the sheet off again.
//!
//! * **Sheeting** ([`SHEET_S`], NPC AI's `COVER_S`): the sheet shaken out, thrown over with a
//!   rush of air, the wind catching it in hard flaps (more and harder the stronger the wind),
//!   the edges tucked and four stones set down on the corners, a grunt with the heaviest.
//! * **Taking it off**: the stones lifted and set down aside with a scrape, the sheet dragged
//!   off, shaken out and folded.
//!
//! Recorded takes where they have loaded (the washing's `flap` and `flap_hard`, the chores'
//! `cloth_shake`, the homes' `stone_set`, cloth), made otherwise. Other `pack_in`s (a worker
//! picking up its work) are not this module's.

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::AnimationTrigger;
use engine_world::{StoryEvent, WeatherState};

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::singing::Throat;
use crate::speech::{Looks, look_of};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// How long a sheet takes to put on or take off, s (NPC AI's `COVER_S`).
pub const SHEET_S: f32 = 4.5;
/// After the storm is over, the sheets come off from this until this, s (NPC AI's `CLEAR_S`
/// is 90 s).
pub const UNCOVER_FROM_S: f64 = 60.0;
pub const UNCOVER_TO_S: f64 = 900.0;
/// Heard within this, m.
pub const BATTEN_M: f32 = 30.0;
/// The stones on the corners, s into the sheeting.
const STONES_AT: [f32; 4] = [2.2, 2.85, 3.45, 4.05];

/// The wind on a sheet, 0..1.
fn wind_of(w: Option<&WeatherState>) -> f32 {
    w.map_or(0.6, |w| {
        ((w.wind.length() / 14.0) * (1.0 + 0.5 * w.gustiness)).clamp(0.2, 1.0)
    })
}

/// Hard flaps of a sheet caught by the wind: `n` cracks of canvas over `len` s.
fn flaps(f: &mut Foley, rng: &mut Noise, at: f32, len: f32, n: usize, amp: f32) {
    let fs = f.fs;
    let mut t = at;
    for _ in 0..n {
        let hz = rng.range(450.0, 900.0);
        let b = f.burst(
            t,
            rng.range(0.03, 0.07),
            Biquad::bandpass(fs, hz, 0.9),
            amp * rng.range(0.5, 1.0),
            0.004,
        );
        b.grains = 0.15;
        t += len / n as f32 * rng.range(0.6, 1.4);
    }
}

/// A stone set down on canvas over wood or goods.
fn stone(f: &mut Foley, rec: &mut Rec, rng: &mut Noise, at: f32, amp: f32) {
    if !rec.take(f, "stone_set", at, amp, 0.5) {
        let fs = f.fs;
        f.strike(
            at,
            0.002,
            amp * 4.0,
            modes(
                fs,
                rng.range(380.0, 560.0),
                &[(1.0, 0.035, 1.0), (2.3, 0.02, 0.5), (4.4, 0.01, 0.3)],
            ),
        );
        f.burst(at, 0.05, Biquad::lowpass(fs, 600.0, 0.7), amp * 1.5, 0.002);
    }
}

/// A sheet put on (`off` false) or taken off, in `wind` (0..1).
pub(crate) fn batten_sound(
    fs: f32,
    off: bool,
    wind: f32,
    seed: u64,
    look: Option<(f32, f32)>,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4241_5454),
    };
    let (throat, high) = Throat::of_look(seed, look);
    let base = if high {
        rng.range(210.0, 250.0)
    } else {
        rng.range(105.0, 130.0)
    };
    if !off {
        // Shaken out.
        if !rec.take(&mut m.foley, "tarp_flap", 0.0, 0.03, 0.8)
            && !rec.take(&mut m.foley, "cloth_shake", 0.0, 0.03, 0.7)
        {
            flaps(&mut m.foley, &mut rng, 0.0, 0.5, 3, 0.04);
        }
        // Thrown over: a rush of air, and the wind catching it.
        m.foley.whoosh(0.6, 0.55, 260.0, 900.0, 0.04);
        let flap = if wind > 0.55 { "flap_hard" } else { "flap" };
        if !rec.take(&mut m.foley, flap, 0.9, 0.025 + 0.04 * wind, 1.6) {
            flaps(
                &mut m.foley,
                &mut rng,
                0.9,
                1.4,
                (4.0 + 8.0 * wind) as usize,
                0.03 + 0.04 * wind,
            );
        }
        flaps(
            &mut m.foley,
            &mut rng,
            1.0,
            1.0,
            (2.0 + 5.0 * wind) as usize,
            0.02 + 0.03 * wind,
        );
        // The edges tucked under.
        for t in [1.6f32, 2.0] {
            rec.take(&mut m.foley, "cloth", t, 0.014, 0.4);
        }
        // Stones on the corners, a grunt with the heaviest; a last flap at a loose edge.
        for (k, &t) in STONES_AT.iter().enumerate() {
            stone(&mut m.foley, &mut rec, &mut rng, t, 0.03 + 0.005 * k as f32);
        }
        if rng.chance(0.6) {
            m.voice(
                throat,
                base * 1.15,
                Some(base),
                "uh",
                0.35,
                STONES_AT[1] - 0.15,
                0.03,
                STONES_AT[1] + 0.1,
                0.08,
                0.5,
            );
        }
        if wind > 0.4 {
            flaps(&mut m.foley, &mut rng, 3.1, 0.4, 2, 0.02 * wind);
        }
    } else {
        // The stones lifted off and set down aside, each with a scrape.
        for (k, t) in [0.4f32, 1.0, 1.6, 2.15].into_iter().enumerate() {
            let b = m.foley.burst(
                t - 0.12,
                0.1,
                Biquad::bandpass(fs, 1_600.0, 0.8),
                0.012,
                0.02,
            );
            b.grains = 0.8;
            stone(
                &mut m.foley,
                &mut rec,
                &mut rng,
                t + 0.15,
                0.025 + 0.004 * k as f32,
            );
        }
        // The sheet dragged off.
        let b = m
            .foley
            .burst(2.5, 0.65, Biquad::bandpass(fs, 1_200.0, 0.6), 0.03, 0.2);
        b.grains = 0.5;
        rec.take(&mut m.foley, "cloth", 2.55, 0.016, 0.5);
        // Shaken out and folded.
        if !rec.take(&mut m.foley, "tarp_flap", 3.25, 0.028, 0.7)
            && !rec.take(&mut m.foley, "cloth_shake", 3.25, 0.028, 0.7)
        {
            flaps(&mut m.foley, &mut rng, 3.25, 0.4, 3, 0.035);
        }
        for t in [3.9f32, 4.25] {
            rec.take(&mut m.foley, "cloth", t, 0.012, 0.35);
        }
    }
    m.len = SHEET_S + 0.4;
    m.foley.last(m.len);
    m
}

/// The storm as heard: brewing, or over since.
#[derive(Resource, Default)]
pub struct Battening {
    brewing: bool,
    over_at: Option<f64>,
    played: u64,
}

/// Sheets put on and taken off, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn batten_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    weather: Option<Res<WeatherState>>,
    mut stories: MessageReader<StoryEvent>,
    mut triggers: MessageReader<AnimationTrigger>,
    bodies: Query<&GlobalTransform>,
    looks: Looks,
    mut state: ResMut<Battening>,
    trades: Res<crate::trades::TradesOut>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    for s in stories.read() {
        match s.kind.as_str() {
            "storm_coming" => {
                st.brewing = true;
                st.over_at = None;
            }
            "storm_over" => {
                st.brewing = false;
                st.over_at = Some(now);
            }
            _ => {}
        }
    }
    let after = st
        .over_at
        .is_some_and(|t| (UNCOVER_FROM_S..UNCOVER_TO_S).contains(&(now - t)));
    let mut moments: Vec<(Entity, bool, DVec3)> = Vec::new();
    for t in triggers.read() {
        // A craftsperson carrying its work in out of the weather is `trades.rs`'s.
        if t.name != "pack_in" || !(st.brewing || after) || trades.is_out(t.entity) {
            continue;
        }
        if let Ok(at) = bodies.get(t.entity) {
            let mut ahead = at.forward().as_dvec3();
            ahead.y = 0.0;
            let p = at.translation() + ahead.normalize_or_zero() * 0.8 + DVec3::Y * 0.6;
            moments.push((t.entity, !st.brewing, p));
        }
    }
    if !audio.is_running() || !settings.battening {
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let wind = wind_of(weather.as_deref());
    for (e, off, p) in moments {
        if p.distance(ears) > f64::from(BATTEN_M) {
            continue;
        }
        st.played += 1;
        let seed = 0x4241_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let m = batten_sound(
            fs,
            off,
            wind,
            seed,
            look_of(&looks, e),
            &mut recordings,
            wait,
        );
        let id = audio.play_boxed(
            Box::new(m),
            PlayOptions::at(p)
                .range(1.0, BATTEN_M)
                .gain_db(6.0)
                .reverb(0.1)
                .follow(e),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: if off {
                    "batten.sheet_off"
                } else {
                    "batten.sheet_on"
                }
                .into(),
                loudness: 0.1,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    #[test]
    fn sheets_on_and_off_are_heard_end_and_none_clip() {
        let mut rec = Recordings::default();
        for off in [false, true] {
            for wind in [0.2, 0.6, 1.0] {
                for seed in [3, 8] {
                    let mut m = batten_sound(FS, off, wind, seed, None, &mut rec, false);
                    let mut buf = vec![0.0f32; (6.0 * FS) as usize];
                    let n = m.fill(&mut buf);
                    assert!(n < buf.len(), "{off} never ends");
                    let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
                    assert!(peak > 0.003 && peak < 0.99, "{off} {wind} {peak}");
                }
            }
        }
    }

    #[test]
    fn the_stones_go_on_within_the_sheeting() {
        assert!(STONES_AT.iter().all(|&t| t < SHEET_S));
        const { assert!(UNCOVER_FROM_S < 90.0 && 90.0 < UNCOVER_TO_S) };
    }
}
