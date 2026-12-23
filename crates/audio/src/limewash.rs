//! Limewashing the house front (the NPC AI's `limewash`): on a fair evening now and then one
//! of a household whitewashes the wall beside its door, heard at it.
//!
//! * **Out and in** (param `carry_bucket`): the bucket carried, the lime slopping in it with
//!   each step and the iron bail creaking in its ears.
//! * **The bucket down and up** (triggers `set_down_bucket`, `take_up_bucket`): the wooden
//!   bucket set on the cobbles with a dull knock and a slop, the bail clanking down onto the
//!   rim and the brush laid across it; lifted again with the bail's clink.
//! * **At the wall** (param `limewash`): the broad brush worked up and down the rough render,
//!   a wet swish each way with the bristles catching, now and then a few quick dabs into a
//!   crack, and a fleck of lime pattering on the stones below.
//! * **A dip** (trigger `dip_brush`, or `dip_brush_left` with the bucket on that hand): the
//!   brush plunged into the bucket and worked about, wiped twice on the rim, the drips falling
//!   back in.
//!
//! Recorded takes where in (`brush_wall` in `assets/audio/limewash.json`, `bucket_slosh` and
//! `bucket_down` of the well), synthesized otherwise.

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Recorded takes: `brush_wall` (a brush worked over a wall in strokes).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/limewash.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/limewash.json: {e}");
                Vec::new()
            })
    })
}

/// Workers heard at once, the nearest.
const MOST_AT_ONCE: usize = 4;

/// One stretch of limewashing, or one moment, heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lime {
    /// A stretch of brushing at the wall.
    Brush,
    /// The brush dipped in the bucket.
    Dip,
    /// The bucket set down by the wall.
    SetDown,
    /// The bucket taken up, done.
    TakeUp,
    /// A few steps with the bucket.
    Carry,
}

impl Lime {
    pub const ALL: [Lime; 5] = [
        Lime::Brush,
        Lime::Dip,
        Lime::SetDown,
        Lime::TakeUp,
        Lime::Carry,
    ];

    fn cue(self) -> &'static str {
        match self {
            Lime::Brush => "limewash.brush",
            Lime::Dip => "limewash.dip",
            Lime::SetDown => "limewash.set_down",
            Lime::TakeUp => "limewash.take_up",
            Lime::Carry => "limewash.carry",
        }
    }

    /// Its level in the mix, dB.
    fn gain_db(self) -> f32 {
        match self {
            Lime::Brush => 8.0,
            Lime::Dip => 6.0,
            Lime::SetDown | Lime::TakeUp => 1.0,
            Lime::Carry => 7.0,
        }
    }

    /// Heard within this, m.
    pub fn reach(self) -> f32 {
        match self {
            Lime::Brush => 14.0,
            Lime::Dip => 11.0,
            Lime::SetDown | Lime::TakeUp => 16.0,
            Lime::Carry => 10.0,
        }
    }
}

/// A short wooden knock: the bucket's staves.
fn knock(f: &mut Foley, rng: &mut Noise, at: f32, hz: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.0015,
        force,
        modes(
            fs,
            hz * rng.range(0.92, 1.08),
            &[(1.0, 0.06, 1.0), (2.3, 0.035, 0.45), (3.9, 0.02, 0.2)],
        ),
    );
}

/// The iron bail: a small bright clink.
fn clink(f: &mut Foley, rng: &mut Noise, at: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.0004,
        force,
        modes(
            fs,
            rng.range(2_000.0, 2_600.0),
            &[(1.0, 0.09, 1.0), (2.7, 0.05, 0.5), (5.2, 0.03, 0.25)],
        ),
    );
}

/// The bail turning in its ears: a short iron creak.
fn bail_creak(f: &mut Foley, rng: &mut Noise, at: f32, force: f32) {
    let fs = f.fs;
    let rate = rng.range(60.0, 90.0);
    f.squeal(
        at,
        (rng.range(0.12, 0.22) * rate) as u32,
        rate,
        force,
        modes(
            fs,
            rng.range(1_300.0, 1_700.0),
            &[(1.0, 0.03, 1.0), (2.1, 0.02, 0.5)],
        ),
    );
}

/// Lime slopping in the bucket.
fn slop(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, rms: f32, len: f32) {
    if rec.take(f, "bucket_slosh", at, rms, len) {
        return;
    }
    let fs = f.fs;
    let b = f.burst(
        at,
        len,
        Biquad::bandpass(fs, rng.range(350.0, 600.0), 1.1),
        rms * 2.5,
        0.06,
    );
    b.grains = 0.85;
    b.wobble = 7.0;
}

/// A drip of lime: a tiny rising bloop into the bucket, or a fleck ticking on the stones.
fn drip(f: &mut Foley, rng: &mut Noise, at: f32, into_bucket: bool, amp: f32) {
    let fs = f.fs;
    if into_bucket {
        let hz = rng.range(700.0, 1_100.0);
        let b = f.burst(at, 0.035, Biquad::bandpass(fs, hz, 8.0), amp, 0.003);
        b.glide = Some((hz, hz * 1.8, 8.0));
    } else {
        f.strike(
            at,
            0.0006,
            amp * 0.6,
            modes(
                fs,
                rng.range(2_400.0, 3_400.0),
                &[(1.0, 0.012, 1.0), (1.9, 0.008, 0.4)],
            ),
        );
    }
}

/// A stretch of brushing: strokes up and down, sometimes a few dabs; how long before the next
/// stretch (s, with its pause).
fn brush(f: &mut Foley, rng: &mut Noise, rec: &mut Rec) -> f32 {
    let fs = f.fs;
    // The strokes recorded, with the wet of the lime under them.
    let len = rng.range(3.0, 4.2);
    if rec.take(f, "brush_wall", 0.0, 0.025, len) {
        let w = f.burst(0.0, len, Biquad::bandpass(fs, 520.0, 1.0), 0.02, 0.2);
        w.grains = 0.85;
        w.wobble = 5.0;
        if rng.next_u32().is_multiple_of(2) {
            let at = rng.range(0.5, len);
            drip(f, rng, at, false, 0.03);
        }
        return len + rng.range(0.4, 1.2);
    }
    let strokes = 4 + (rng.next_u32() % 4) as usize;
    let mut t = 0.0;
    let mut up = rng.next_u32().is_multiple_of(2);
    for _ in 0..strokes {
        let len = rng.range(0.42, 0.68);
        // The bristles over the rough render, rising going up, falling coming down.
        let (a, b) = if up {
            (1_500.0, 2_200.0)
        } else {
            (2_100.0, 1_450.0)
        };
        let k = rng.range(0.9, 1.1);
        let s = f.burst(t, len, Biquad::bandpass(fs, a * k, 0.6), 0.06, 0.1);
        s.grains = 0.55;
        s.glide = Some((a * k, b * k, 0.6));
        s.wobble = 2.0;
        // The wet of it, a soft slap as the loaded brush meets the wall.
        let w = f.burst(t, len * 0.85, Biquad::bandpass(fs, 520.0, 1.0), 0.028, 0.04);
        w.grains = 0.85;
        w.wobble = 6.0;
        // A fleck of lime falling to the stones now and then.
        if rng.next_u32().is_multiple_of(3) {
            let at = t + len + rng.range(0.25, 0.4);
            drip(f, rng, at, false, 0.03);
        }
        up = !up;
        t += len + rng.range(0.04, 0.14);
    }
    // A few quick dabs into a crack or round the door frame.
    if rng.next_u32().is_multiple_of(3) {
        t += rng.range(0.2, 0.4);
        for _ in 0..3 + rng.next_u32() % 3 {
            let s = f.burst(t, 0.07, Biquad::bandpass(fs, 1_300.0, 0.8), 0.06, 0.01);
            s.grains = 0.6;
            t += rng.range(0.14, 0.2);
        }
    }
    t + rng.range(0.4, 1.4)
}

/// The brush dipped in the bucket, worked about, wiped on the rim, the drips falling back.
fn dip(f: &mut Foley, rng: &mut Noise, rec: &mut Rec) -> f32 {
    // Stooping to it: the brush plunged in ...
    slop(f, rng, rec, 0.3, 0.025, 0.6);
    // ... worked about in the lime ...
    slop(f, rng, rec, 0.85, 0.015, 0.45);
    // ... wiped on the rim, twice, the handle knocking the staves ...
    let fs = f.fs;
    for t in [1.35, 1.6] {
        let b = f.burst(t, 0.18, Biquad::bandpass(fs, 1_100.0, 1.0), 0.05, 0.02);
        b.grains = 0.7;
        knock(f, rng, t + 0.01, 420.0, 0.06);
    }
    // ... the drips falling back in.
    let mut t = 1.85;
    for _ in 0..4 + rng.next_u32() % 3 {
        drip(f, rng, t, true, 0.05);
        t += rng.range(0.07, 0.16);
    }
    t + 0.2
}

/// The bucket set down by the wall, the bail down on the rim, the brush laid across.
fn set_down(f: &mut Foley, rng: &mut Noise, rec: &mut Rec) -> f32 {
    if !rec.take(f, "bucket_down", 0.0, 0.06, 0.6) {
        knock(f, rng, 0.0, 240.0, 0.35);
    }
    slop(f, rng, rec, 0.03, 0.02, 0.5);
    clink(f, rng, 0.35, 0.05);
    clink(f, rng, 0.42, 0.025);
    knock(f, rng, 1.0, 750.0, 0.07);
    knock(f, rng, 1.05, 820.0, 0.04);
    1.5
}

/// The bucket taken up: the brush lifted off, the bail raised with a clink, a slop.
fn take_up(f: &mut Foley, rng: &mut Noise, rec: &mut Rec) -> f32 {
    knock(f, rng, 0.0, 780.0, 0.05);
    bail_creak(f, rng, 0.3, 0.03);
    clink(f, rng, 0.5, 0.04);
    slop(f, rng, rec, 0.6, 0.02, 0.5);
    1.3
}

/// A few steps with the bucket: the lime slopping with each and the bail creaking.
fn carry(f: &mut Foley, rng: &mut Noise, rec: &mut Rec) -> f32 {
    let step = rng.range(0.5, 0.6);
    for k in 0..2 {
        let t = k as f32 * step;
        slop(f, rng, rec, t + 0.05, 0.012, 0.4);
        bail_creak(f, rng, t, 0.02);
    }
    2.0 * step
}

/// One stretch or moment of limewashing, and how long before the next stretch (s).
pub(crate) fn lime_sound(
    fs: f32,
    what: Lime,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> (Foley, f32) {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4c49_4d45));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5741_5348),
    };
    let len = match what {
        Lime::Brush => brush(&mut f, &mut rng, &mut rec),
        Lime::Dip => dip(&mut f, &mut rng, &mut rec),
        Lime::SetDown => set_down(&mut f, &mut rng, &mut rec),
        Lime::TakeUp => take_up(&mut f, &mut rng, &mut rec),
        Lime::Carry => carry(&mut f, &mut rng, &mut rec),
    };
    f.last(len.min(8.0) + 0.4);
    (f, len)
}

/// Those limewashing, by worker: when its next stretch starts.
#[derive(Resource, Default)]
pub struct Limewashers {
    next: HashMap<Entity, f64>,
    played: u64,
}

/// Where a sound of `what` is, for a worker standing at `t`.
fn place(t: &GlobalTransform, what: Lime) -> DVec3 {
    let mut ahead = t.forward().as_dvec3();
    ahead.y = 0.0;
    let ahead = ahead.normalize_or_zero();
    match what {
        // At the wall before it, about head high.
        Lime::Brush => t.translation() + ahead * 0.55 + DVec3::Y * 1.3,
        // The bucket at its feet.
        Lime::Dip | Lime::SetDown | Lime::TakeUp => t.translation() + DVec3::Y * 0.3,
        Lime::Carry => t.translation() + DVec3::Y * 0.6,
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn limewash_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    bodies: Query<(Entity, &GlobalTransform, &AnimationParams)>,
    mut state: ResMut<Limewashers>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    // What is heard, and the worker whose stretch it is.
    let mut moments: Vec<(DVec3, Lime, Option<Entity>)> = Vec::new();
    for t in triggers.read() {
        let what = match t.name.as_str() {
            "set_down_bucket" => Lime::SetDown,
            "take_up_bucket" => Lime::TakeUp,
            "dip_brush" | "dip_brush_left" => Lime::Dip,
            _ => continue,
        };
        if let Ok((e, at, _)) = bodies.get(t.entity) {
            moments.push((place(at, what), what, None));
            // The brush is out of play while it is dipped.
            if what == Lime::Dip {
                let n = st.next.entry(e).or_insert(now);
                *n = n.max(now + 2.2);
            }
        }
    }
    for (e, t, p) in bodies.iter() {
        let what = if p.get("limewash") > 0.5 {
            Lime::Brush
        } else if p.get("carry_bucket") > 0.5 {
            Lime::Carry
        } else {
            st.next.remove(&e);
            continue;
        };
        let next = st.next.entry(e).or_insert(now + 0.3);
        if now < *next {
            continue;
        }
        // Until its length is known, below.
        *next = now + 3.0;
        moments.push((place(t, what), what, Some(e)));
    }
    st.next.retain(|e, _| bodies.contains(*e));
    if !audio.is_running() || !settings.limewash {
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    // The nearest few stretches; the moments always.
    let near = |m: &(DVec3, Lime, Option<Entity>)| m.0.distance(ears);
    moments.sort_by(|a, b| {
        (a.2.is_some(), near(a))
            .partial_cmp(&(b.2.is_some(), near(b)))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut stretches = 0;
    for (p, what, worker) in moments {
        if p.distance(ears) > f64::from(what.reach()) {
            continue;
        }
        if worker.is_some() {
            stretches += 1;
            if stretches > MOST_AT_ONCE {
                continue;
            }
        }
        st.played += 1;
        let seed = 0x4c57_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let (f, len) = lime_sound(fs, what, seed, &mut recordings, wait);
        if let Some(n) = worker.and_then(|e| st.next.get_mut(&e)) {
            *n = now + f64::from(len);
        }
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(p)
                .range(1.2, what.reach())
                .gain_db(what.gain_db())
                .reverb(0.2)
                .outdoors(),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: what.cue().into(),
                loudness: 0.08,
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
    fn every_moment_of_limewashing_is_heard_and_none_clip() {
        let mut rec = Recordings::default();
        for what in Lime::ALL {
            for seed in [3, 8, 21] {
                let (mut f, len) = lime_sound(FS, what, seed, &mut rec, false);
                assert!(len > 0.5 && len < 9.0, "{what:?} {len}");
                let mut buf = vec![0.0f32; (9.0 * FS) as usize];
                let n = f.fill(&mut buf);
                let peak = buf[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
                assert!(peak > 0.003 && peak < 0.99, "{what:?} {peak}");
            }
        }
    }

    #[test]
    fn the_brush_is_heard_at_the_wall_and_the_bucket_at_the_feet() {
        let t = GlobalTransform::from(Transform::from_translation(DVec3::new(1.0, 0.0, 2.0)));
        assert!(place(&t, Lime::Brush).y > place(&t, Lime::Dip).y + 0.8);
        assert!(Lime::SetDown.reach() > Lime::Carry.reach());
    }
}
