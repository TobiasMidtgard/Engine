//! Horses standing: the RPG's stabled and tethered horses, any of Animation's horse kinds not
//! ridden, not grazing and not going anywhere, are never quite still. Every
//! [`FIDGET_EVERY_S`] or so (less often at night, when they doze) a horse does one of:
//!
//! * **shifts its weight**: a hind hoof lifted and set down, then the other, the straw or the
//!   earth under it;
//! * **stamps** at a fly: one hard knock of a hoof (by day);
//! * **swishes its tail**: the hair whisking through the air and slapping its flank (by day);
//! * **blows**: a fluttering snort out through the nostrils;
//! * **sighs**: a long breath let out through the nose, mostly dozing at night;
//! * **shakes its head**: the mane flapping, the ears, the halter's ring knocking.
//!
//! Heard within [`STALLED_M`], the nearest [`MOST_HEARD`]. A ridden horse is the riding's
//! (`riding.rs`: its tack as rider and horse shift); one with its head down is grazing's.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, BodyRequest};
use engine_world::{AnimalCall, WeatherState};

use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::riding::{Riders, rideable};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Heard within, m, and the nearest this many.
pub const STALLED_M: f32 = 16.0;
pub const MOST_HEARD: usize = 4;
/// A horse fidgets about this often by day, s; at night, dozing, this many times less often.
pub const FIDGET_EVERY_S: f32 = 5.0;
pub const DOZING_SLOWER: f32 = 2.2;
/// Slower than this a horse is standing, m/s.
pub const STILL_MS: f32 = 0.25;

/// What a standing horse does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fidget {
    Shift,
    Stamp,
    Swish,
    Blow,
    Sigh,
    Headshake,
}

impl Fidget {
    pub fn cue(self) -> &'static str {
        match self {
            Fidget::Shift => "stalled.shift",
            Fidget::Stamp => "stalled.stamp",
            Fidget::Swish => "stalled.swish",
            Fidget::Blow => "stalled.blow",
            Fidget::Sigh => "stalled.sigh",
            Fidget::Headshake => "stalled.headshake",
        }
    }

    /// One picked for a roll `r` (0..1): by day all sorts, dozing at night mostly a shift
    /// or a sigh.
    pub fn pick(r: f32, night: bool) -> Fidget {
        let table: &[(f32, Fidget)] = if night {
            &[
                (0.4, Fidget::Shift),
                (0.75, Fidget::Sigh),
                (0.9, Fidget::Blow),
                (1.0, Fidget::Headshake),
            ]
        } else {
            &[
                (0.28, Fidget::Shift),
                (0.42, Fidget::Stamp),
                (0.66, Fidget::Swish),
                (0.82, Fidget::Blow),
                (0.9, Fidget::Sigh),
                (1.0, Fidget::Headshake),
            ]
        };
        table
            .iter()
            .find(|(upto, _)| r < *upto)
            .map_or(Fidget::Shift, |(_, f)| *f)
    }

    /// Where on the horse it is heard: the hind feet, the tail, the head (m up, m along its
    /// facing from the middle).
    fn place(self) -> (f64, f64) {
        match self {
            Fidget::Shift | Fidget::Stamp => (0.1, -0.7),
            Fidget::Swish => (1.0, -1.1),
            Fidget::Blow | Fidget::Sigh | Fidget::Headshake => (1.4, 1.0),
        }
    }
}

/// A hoof set down on bedding or earth: a dull knock, the straw or grit under it.
fn hoof(f: &mut Foley, rng: &mut Noise, at: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.006,
        0.45 * force,
        modes(
            fs,
            rng.range(150.0, 210.0),
            &[(1.0, 0.05, 1.0), (2.3, 0.03, 0.4)],
        ),
    );
    f.burst(
        at,
        0.06,
        Biquad::lowpass(fs, rng.range(350.0, 500.0), 0.8),
        0.35 * force,
        0.05,
    );
    let g = f.burst(
        at + 0.005,
        0.18,
        Biquad::bandpass(fs, rng.range(1_800.0, 2_800.0), 0.7),
        0.05 * force,
        0.1,
    );
    g.grains = 0.5;
}

/// What a standing horse's fidget sounds like, and how long it lasts (s).
pub(crate) fn fidget_sound(
    fs: f32,
    what: Fidget,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> (Foley, f32) {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5354_4c44));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4649_4447),
    };
    let len = match what {
        Fidget::Shift => {
            // A hind hoof lifted (a scuff of straw), set down; then the other.
            let s = f.burst(0.0, 0.15, Biquad::bandpass(fs, 2_000.0, 0.7), 0.04, 0.4);
            s.grains = 0.6;
            hoof(&mut f, &mut rng, 0.25, 0.6);
            let at = rng.range(0.7, 1.1);
            hoof(&mut f, &mut rng, at, 0.5);
            at + 0.4
        }
        Fidget::Stamp => {
            hoof(&mut f, &mut rng, 0.1, 1.0);
            0.6
        }
        Fidget::Swish => {
            // The tail's hair whisking round and slapping the flank, sometimes twice.
            let n = if rng.chance(0.4) { 2 } else { 1 };
            let mut at = 0.0;
            for _ in 0..n {
                let hz = rng.range(2_200.0, 3_200.0);
                let w = f.burst(at, 0.28, Biquad::bandpass(fs, hz, 0.9), 0.05, 0.6);
                w.glide = Some((hz * 0.7, hz * 1.2, 0.9));
                w.grains = 0.15;
                let s = f.burst(
                    at + 0.27,
                    0.05,
                    Biquad::bandpass(fs, rng.range(700.0, 1_100.0), 0.8),
                    0.12,
                    0.05,
                );
                s.grains = 0.3;
                at += rng.range(0.45, 0.6);
            }
            at + 0.3
        }
        Fidget::Blow => {
            // A fluttering snort out through the nostrils.
            if !rec.take(&mut f, "horse_snort", 0.0, 0.03, 1.2) {
                let b = f.burst(0.0, 0.55, Biquad::bandpass(fs, 420.0, 0.8), 0.18, 0.06);
                b.wobble = 24.0;
                let h = f.burst(0.0, 0.45, Biquad::bandpass(fs, 2_400.0, 0.8), 0.03, 0.08);
                h.grains = 0.1;
            }
            1.3
        }
        Fidget::Sigh => {
            // A long breath out through the nose, a flutter of the lips at its end.
            let b = f.burst(0.0, 1.5, Biquad::bandpass(fs, 380.0, 0.7), 0.28, 0.35);
            b.glide = Some((450.0, 300.0, 0.7));
            let h = f.burst(0.05, 1.3, Biquad::bandpass(fs, 1_700.0, 0.8), 0.045, 0.4);
            h.grains = 0.05;
            let l = f.burst(1.3, 0.25, Biquad::lowpass(fs, 300.0, 0.8), 0.22, 0.1);
            l.wobble = 30.0;
            1.8
        }
        Fidget::Headshake => {
            // The mane flapping, the ears, the halter's ring knocking.
            for k in 0..5 {
                let at = 0.04 + k as f32 * rng.range(0.06, 0.09);
                let m = f.burst(
                    at,
                    0.07,
                    Biquad::bandpass(fs, rng.range(900.0, 1_600.0), 0.8),
                    0.07,
                    0.2,
                );
                m.grains = 0.4;
            }
            for k in 0..3 {
                f.strike(
                    0.08 + k as f32 * rng.range(0.08, 0.12),
                    0.0008,
                    rng.range(0.03, 0.07),
                    modes(
                        fs,
                        rng.range(2_600.0, 3_600.0),
                        &[(1.0, 0.08, 1.0), (2.7, 0.04, 0.4)],
                    ),
                );
            }
            if rng.chance(0.5) {
                let b = f.burst(0.35, 0.4, Biquad::bandpass(fs, 420.0, 0.8), 0.1, 0.06);
                b.wobble = 24.0;
            }
            0.9
        }
    };
    f.last(len + 0.2);
    (f, len)
}

/// Each standing horse: where it was, how fast it goes (smoothed), its next fidget.
struct Standing {
    at: DVec3,
    speed: f32,
    next: f64,
}

/// The horses standing about.
#[derive(Resource, Default)]
pub struct Stalled {
    horses: HashMap<Entity, Standing>,
    called_as: HashMap<Entity, String>,
    played: u64,
}

/// Every standing horse near the listener, now and then.
#[allow(clippy::too_many_arguments)]
pub(crate) fn stalled_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    weather: Option<Res<WeatherState>>,
    mut calls: MessageReader<AnimalCall>,
    bodies: Query<(
        Entity,
        &GlobalTransform,
        Option<&AnimationParams>,
        Option<&BodyRequest>,
    )>,
    riders: Res<Riders>,
    mut state: ResMut<Stalled>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let st = &mut *state;
    for c in calls.read() {
        st.called_as
            .entry(c.entity)
            .or_insert_with(|| c.species.clone());
    }
    if !audio.is_running() || !settings.animals {
        st.horses.clear();
        return;
    }
    let now = time.elapsed_secs_f64();
    let dt = time.delta_secs().max(1e-3);
    let ears = audio.listener_position();
    let night = weather
        .as_deref()
        .is_some_and(|w| !(6.0..21.0).contains(&w.time_of_day_h));
    let every = FIDGET_EVERY_S * if night { DOZING_SLOWER } else { 1.0 };
    // The nearest horses within reach, standing.
    let mut near: Vec<(f64, Entity, DVec3, DVec3)> = Vec::new();
    for (e, t, p, body) in &bodies {
        let horse = body.is_some_and(|b| rideable(&b.kind))
            || st.called_as.get(&e).is_some_and(|s| rideable(s));
        if !horse {
            continue;
        }
        let at = t.translation();
        let d = at.distance(ears);
        let mut rng = Noise::new(e.to_bits() ^ 0x484f_5253);
        let h = st.horses.entry(e).or_insert_with(|| Standing {
            at,
            speed: 0.0,
            next: now + f64::from(rng.range(0.5, FIDGET_EVERY_S)),
        });
        let v = (at.distance(h.at) as f32 / dt).min(30.0);
        h.speed += (v - h.speed) * (dt * 4.0).min(1.0);
        h.at = at;
        let grazing = p.is_some_and(|p| p.get("graze") > 0.5);
        let still = h.speed < STILL_MS && !grazing && !riders.is_ridden(e);
        if !still {
            // Going, grazing or ridden: the next fidget a while after it stops.
            h.next = h.next.max(now + 1.5);
            continue;
        }
        if d < f64::from(STALLED_M) {
            let mut ahead = t.forward().as_dvec3();
            ahead.y = 0.0;
            near.push((d, e, at, ahead.normalize_or_zero()));
        }
    }
    st.horses.retain(|e, _| bodies.contains(*e));
    st.called_as.retain(|e, _| bodies.contains(*e));
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.truncate(MOST_HEARD);
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (_, e, at, ahead) in near {
        let Some(h) = st.horses.get_mut(&e) else {
            continue;
        };
        if now < h.next {
            continue;
        }
        st.played += 1;
        let seed = 0x5354_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ e.to_bits();
        let mut rng = Noise::new(seed ^ 0x5049_434b);
        let what = Fidget::pick(rng.uniform(), night);
        let (f, len) = fidget_sound(fs, what, seed, &mut recordings, wait);
        h.next = now + f64::from(len) + f64::from(rng.exp_interval(1.0 / every));
        let (up, along) = what.place();
        let p = at + DVec3::Y * up + ahead * along;
        let id = audio.play(f, PlayOptions::at(p).range(1.0, STALLED_M).reverb(0.25));
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: what.cue().into(),
                loudness: 0.05,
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
    fn every_fidget_sounds_without_recordings_and_is_short() {
        for what in [
            Fidget::Shift,
            Fidget::Stamp,
            Fidget::Swish,
            Fidget::Blow,
            Fidget::Sigh,
            Fidget::Headshake,
        ] {
            let mut recordings = Recordings::default();
            let (mut f, len) = fidget_sound(FS, what, 5, &mut recordings, false);
            let mut buf = vec![0.0; (3.0 * FS) as usize];
            let n = f.fill(&mut buf);
            let peak = buf[..n].iter().fold(0.0f32, |p, v| p.max(v.abs()));
            assert!(peak > 0.02 && peak < 0.99, "{what:?} {peak}");
            assert!(len < 2.5, "{what:?} {len}");
        }
    }

    #[test]
    fn dozing_at_night_is_shifts_and_sighs_not_flies() {
        for i in 0..100 {
            let f = Fidget::pick(i as f32 / 100.0, true);
            assert!(!matches!(f, Fidget::Stamp | Fidget::Swish), "{f:?}");
        }
        let day: Vec<_> = (0..100)
            .map(|i| Fidget::pick(i as f32 / 100.0, false))
            .collect();
        assert!(day.contains(&Fidget::Swish) && day.contains(&Fidget::Stamp));
    }
}
