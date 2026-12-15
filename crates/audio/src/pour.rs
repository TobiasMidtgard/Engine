//! Drains, flumes and outfalls pouring. The water module writes an
//! [`engine_world::WaterPour`] every so often for each stream of water falling from a lip near
//! the camera (Vantress's street drains, the tanneries' flumes, culverts into the canals):
//! where it lands, how much (l/s) and how far it falls. Each is heard there for as long as the
//! pours keep coming, faded out a moment after they stop:
//!
//! * into water: a steady splashing plunge, a big outfall a roar over a weir;
//! * onto stone: a hard splatter, a downpipe's gush in the rain;
//! * a thin flow (under [`TRICKLE_L_S`]): a trickle.
//!
//! The more water and the farther it falls, the louder and the farther it carries. Real
//! recordings (`audio/foley/pour/`), looped from a different place for each; a hiss of
//! filtered noise where they are not fetched.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::{Env, WaterPour};

use crate::dsp::{Biquad, Noise};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// Pours heard at once, the nearest.
pub const MAX_POURS: usize = 6;
/// A flow under this is a trickle, l/s.
pub const TRICKLE_L_S: f32 = 0.6;
/// A flow over this (and falling over a meter) is a gush, l/s.
pub const GUSH_L_S: f32 = 40.0;
/// A pour not heard of for this long has stopped, s.
const GONE_S: f64 = 1.6;

const POUR_WATER: [(&str, f32); 3] = [
    ("fetched/audio/foley/pour/kyles_pour_water_454340.ogg", 0.0),
    (
        "fetched/audio/foley/pour/zabuhailo_pour_water_168694.ogg",
        0.0,
    ),
    (
        "fetched/audio/foley/pour/poyekhali_pour_water_241842.ogg",
        0.0,
    ),
];
const POUR_STONE: [(&str, f32); 2] = [
    (
        "fetched/audio/foley/pour/zabuhailo_pour_stone_190998.ogg",
        0.0,
    ),
    (
        "fetched/audio/foley/pour/clifcreates_pour_stone_381419.ogg",
        0.0,
    ),
];
const TRICKLE: [(&str, f32); 3] = [
    (
        "fetched/audio/foley/pour/bonnyorbit_trickle_442539.ogg",
        14.0,
    ),
    ("fetched/audio/foley/pour/kyles_trickle_637970.ogg", 0.0),
    ("fetched/audio/foley/pour/kyles_trickle_451224.ogg", 0.0),
];
const GUSH: [(&str, f32); 3] = [
    ("fetched/audio/foley/pour/outofphaze_gush_423925.ogg", 0.0),
    (
        "fetched/audio/foley/pour/lukiacostello_gush_446256.ogg",
        0.0,
    ),
    (
        "fetched/audio/foley/pour/huskpodcastcom_gush_443459.ogg",
        0.0,
    ),
];

/// What a pour sounds like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Fall {
    Trickle,
    Water,
    Stone,
    Gush,
}

impl Fall {
    /// A pour of `flow_l_s` falling `drop_m`, onto water or not.
    pub fn of(flow_l_s: f32, drop_m: f32, into_water: bool) -> Self {
        if flow_l_s < TRICKLE_L_S {
            Fall::Trickle
        } else if flow_l_s >= GUSH_L_S && drop_m > 1.0 {
            Fall::Gush
        } else if into_water {
            Fall::Water
        } else {
            Fall::Stone
        }
    }

    /// Its recordings, each with where its loop ends (0: the file's end), s.
    fn files(self) -> &'static [(&'static str, f32)] {
        match self {
            Fall::Trickle => &TRICKLE,
            Fall::Water => &POUR_WATER,
            Fall::Stone => &POUR_STONE,
            Fall::Gush => &GUSH,
        }
    }

    fn cue(self) -> &'static str {
        match self {
            Fall::Trickle => "pour.trickle",
            Fall::Water => "pour.water",
            Fall::Stone => "pour.stone",
            Fall::Gush => "pour.gush",
        }
    }

    /// The hiss standing in for it: band centre Hz, q.
    fn band(self) -> (f32, f32) {
        match self {
            Fall::Trickle => (2_800.0, 1.2),
            Fall::Water => (1_400.0, 0.7),
            Fall::Stone => (2_200.0, 0.6),
            Fall::Gush => (700.0, 0.5),
        }
    }
}

/// Its loudness (dB) and reach (m) for this much water falling this far: the falling water's
/// power, roughly flow times drop.
pub fn level(flow_l_s: f32, drop_m: f32) -> (f32, f32) {
    let power = (flow_l_s.max(0.01) * drop_m.clamp(0.2, 30.0)).max(0.01);
    let db = (10.0 * power.log10()).clamp(-18.0, 10.0) - 3.0;
    let reach = (12.0 + 10.0 * power.sqrt()).clamp(10.0, 120.0);
    (db, reach)
}

/// Filtered noise, softly churning: a pour where no recording is fetched.
struct Hiss {
    noise: Noise,
    band: Biquad,
    churn: Biquad,
}

impl Sound for Hiss {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        for s in out.iter_mut() {
            let churn = 0.6 + 0.4 * self.churn.process(self.noise.white()).abs().min(1.0) * 6.0;
            *s = self.band.process(self.noise.white()) * 0.08 * churn.min(1.6);
        }
        out.len()
    }
}

fn hiss(fs: f32, fall: Fall, seed: u64) -> Box<dyn Sound> {
    let (hz, q) = fall.band();
    Box::new(Hiss {
        noise: Noise::new(seed | 1),
        band: Biquad::bandpass(fs, hz, q),
        churn: Biquad::lowpass(fs, 6.0, 0.7),
    })
}

/// The looped recording's level (rms) and the ceiling its splashes are softly held under:
/// some takes have spikes 30 dB over their body.
const LOOP_RMS: f32 = 0.045;
const CEILING: f32 = 4.0 * LOOP_RMS;

/// A sound with its peaks rounded off under [`CEILING`].
struct Tamed(Box<dyn Sound>);

impl Sound for Tamed {
    fn channels(&self) -> usize {
        self.0.channels()
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let n = self.0.fill(out);
        let end = (n * self.0.channels()).min(out.len());
        for s in &mut out[..end] {
            *s = CEILING * (*s / CEILING).tanh();
        }
        n
    }
}

/// A recording looped from somewhere along it.
fn looped(
    rec: &crate::recordings::Recording,
    end: f32,
    fs: f32,
    seed: u64,
) -> Option<Box<dyn Sound>> {
    let s = crate::stream::OggStream::new(rec.bytes.clone())
        .ok()?
        .gain(rec.gain_for(LOOP_RMS));
    let len = if end > 0.0 { end } else { s.duration_s() };
    let rate = s.sample_rate() as f32;
    let start = (seed % 1000) as f32 / 1000.0 * len * 0.8;
    Some(Box::new(Tamed(Box::new(crate::stream::Resampled::new(
        s.looping(0.0, end).starting_at(start),
        rate,
        fs,
    )))))
}

struct Pouring {
    at: DVec3,
    flow: f32,
    drop: f32,
    seen: f64,
    fall: Option<Fall>,
    voice: VoiceId,
}

/// The pours heard of, by their source (or where they land).
#[derive(Resource, Default)]
pub struct Pours {
    pours: HashMap<u64, Pouring>,
}

/// Its key: the source, else where it lands to the decimeter.
fn key(p: &WaterPour) -> u64 {
    match p.source {
        Some(e) => e.to_bits(),
        None => {
            let q = |v: f64| (v * 10.0).round() as i64 as u64;
            (q(p.position.x).wrapping_mul(0x9e37_79b9) ^ q(p.position.z).wrapping_mul(0x85eb_ca6b))
                | 1 << 63
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn pour_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    env: Env,
    mut pours: MessageReader<WaterPour>,
    mut state: ResMut<Pours>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    for p in pours.read() {
        let e = st.pours.entry(key(p)).or_insert(Pouring {
            at: p.position,
            flow: p.flow_l_s,
            drop: p.drop_m,
            seen: now,
            fall: None,
            voice: VoiceId::NONE,
        });
        e.at = p.position;
        e.flow += (p.flow_l_s - e.flow) * 0.3;
        e.drop = p.drop_m;
        e.seen = now;
    }
    if !audio.is_running() || !settings.pours {
        for p in st.pours.values_mut() {
            audio.stop(p.voice, 0.3);
            p.voice = VoiceId::NONE;
            p.fall = None;
        }
        st.pours.clear();
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();

    // Stopped pours fade out.
    st.pours.retain(|_, p| {
        let on = now - p.seen < GONE_S;
        if !on {
            audio.stop(p.voice, 1.0);
        }
        on
    });
    // The nearest within their reach are heard; the rest fall silent.
    let mut near: Vec<(f64, u64)> = st
        .pours
        .iter()
        .filter_map(|(k, p)| {
            let d = p.at.distance(ears);
            (d < f64::from(level(p.flow, p.drop).1)).then_some((d, *k))
        })
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.truncate(MAX_POURS);
    for (k, p) in st.pours.iter_mut() {
        let heard = near.iter().any(|n| n.1 == *k);
        let into_water = env
            .water(p.at + DVec3::Y * 0.5)
            .is_some_and(|w| w.depth > 0.1 && w.surface_height > p.at.y - 0.3);
        let fall = Fall::of(p.flow, p.drop, into_water);
        let (db, reach) = level(p.flow, p.drop);
        if !heard || p.fall.is_some_and(|f| f != fall) {
            audio.stop(p.voice, 0.8);
            p.voice = VoiceId::NONE;
            p.fall = None;
        }
        if !heard {
            continue;
        }
        if p.fall.is_some() && audio.is_playing(p.voice) {
            audio.set_gain_db(p.voice, db);
            audio.set_position(p.voice, p.at, engine_core::math::Vec3::ZERO);
            continue;
        }
        let seed = *k ^ 0x504f_5552;
        let files = fall.files();
        let (path, end) = files[(seed >> 5) as usize % files.len()];
        let rec = if wait {
            recordings.wait(path, 5.0)
        } else {
            recordings.get(path).flatten()
        };
        let sound = rec
            .and_then(|r| looped(&r, end, fs, seed))
            .unwrap_or_else(|| hiss(fs, fall, seed));
        let id = audio.play_boxed(
            sound,
            PlayOptions::at(p.at)
                .range(2.0, reach)
                .gain_db(db)
                .reverb(0.2)
                .fade_in(1.0),
        );
        if !id.is_none() {
            p.voice = id;
            p.fall = Some(fall);
            cues.write(AudioCue {
                voice: id,
                position: Some(p.at),
                name: fall.cue().into(),
                loudness: 0.1,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pour_is_told_by_its_flow_drop_and_what_it_falls_into() {
        assert_eq!(Fall::of(0.2, 2.0, true), Fall::Trickle);
        assert_eq!(Fall::of(5.0, 2.0, true), Fall::Water);
        assert_eq!(Fall::of(5.0, 2.0, false), Fall::Stone);
        assert_eq!(Fall::of(80.0, 3.0, true), Fall::Gush);
        assert_eq!(Fall::of(80.0, 0.5, true), Fall::Water);
    }

    #[test]
    fn more_water_falling_farther_is_louder_and_carries_farther() {
        let (small, near) = level(0.5, 1.0);
        let (big, far) = level(60.0, 4.0);
        assert!(
            big > small + 10.0 && far > near * 2.0,
            "{small} {near} {big} {far}"
        );
        assert!(big <= 10.0 && far <= 120.0);
    }

    #[test]
    fn the_stand_in_hiss_is_heard_and_does_not_clip() {
        let mut s = hiss(48_000.0, Fall::Water, 3);
        let mut buf = vec![0.0f32; 48_000];
        assert_eq!(s.fill(&mut buf), buf.len());
        let peak = buf.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.005 && peak < 0.9, "{peak}");
    }
}
