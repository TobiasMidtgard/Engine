//! Work on the quay (Animation's `quay.rs`): coiling a line, throwing it, making it fast at a
//! bollard and fending a boat off with a hook, heard.
//!
//! * **Coiling** (param `coil_rope`): each loop the rope drawn back through the right fist
//!   with a rasp of fibre on the palm, and laid over the coil in the left with a soft slap,
//!   one every [`COIL_SECS`].
//! * **Throwing a line** (trigger `throw_line`): the coil split between the hands with a
//!   rustle, swung back low and heaved out with a whoosh, the line paying out of the fist as
//!   it flies, and [`LINE_FLIGHT_S`] later landing where it falls, the slap of the coil and the
//!   slither of rope (heard there, [`THROW_REACH_M`] ahead or the `throw_reach` param).
//! * **Making fast** (trigger `make_fast`): down at the bollard, the rope passed round it in
//!   turns, each rubbing over the wood with a dull knock of the post, a hitch dropped over its
//!   head, and two hard pulls with the rope creaking tight and a grunt on the last.
//! * **Fending off** (trigger `fend_off`): the boat hook's head set on the hull below the edge
//!   with a hollow knock, leaned into with a grunt, the hull creaking as it gives and the water
//!   slapping between them as it swings off.
//!
//! The times are the clips' (`build/humanoid/quay.rs`), so each sound lands on its move.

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
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, VoiceId};

/// Recorded takes: `rope_handle`, `rope_tie`, `hull_knock`, `boat_rock`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/quay.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/quay.json: {e}");
                Vec::new()
            })
    })
}

/// One loop of the coiling (s), Animation's `COIL_SECS`.
pub const COIL_SECS: f64 = 2.0;
/// When in a loop it is laid over the coil (s).
const LOOP_LAID_S: f32 = 1.1;
/// When the line leaves the hands (s), Animation's `LINE_THROWN_AT`.
const LINE_THROWN_S: f32 = 1.35;
/// How long the line flies (s).
pub const LINE_FLIGHT_S: f32 = 0.8;
/// How far ahead a thrown line lands when the game doesn't say (m), Animation's `THROW_REACH`.
pub const THROW_REACH_M: f32 = 4.5;
/// The rope's turns round the bollard: the first (s), the time between and how many.
const TURNS_FROM_S: f32 = 1.0;
const TURN_EVERY_S: f32 = 0.27;
const TURNS: usize = 7;
/// The hitch over the bollard's head and the pulls tight (s), Animation's `MADE_FAST_AT` last.
const HITCH_S: f32 = 2.95;
const PULLS_S: [f32; 3] = [3.15, 3.3, 3.45];
/// The hook set on the hull and the boat pushed off (s), Animation's `FENDED_AT` the second.
const HOOK_SET_S: f32 = 0.95;
const FENDED_S: f32 = 1.35;
/// Coilers heard at once, the nearest.
const MOST_COILING: usize = 3;

/// A piece of the quay's work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quay {
    Coil,
    Throw,
    Land,
    MakeFast,
    Fend,
}

impl Quay {
    /// Every one, for tests and tools.
    pub const ALL: [Quay; 5] = [
        Quay::Coil,
        Quay::Throw,
        Quay::Land,
        Quay::MakeFast,
        Quay::Fend,
    ];

    fn cue(self) -> &'static str {
        match self {
            Quay::Coil => "quay.coil",
            Quay::Throw => "quay.throw",
            Quay::Land => "quay.land",
            Quay::MakeFast => "quay.make_fast",
            Quay::Fend => "quay.fend",
        }
    }

    /// Heard within this, m.
    pub fn reach(self) -> f32 {
        match self {
            Quay::Coil => 10.0,
            Quay::Fend => 22.0,
            _ => 16.0,
        }
    }

    fn gain_db(self) -> f32 {
        match self {
            Quay::Coil => 7.0,
            _ => 10.0,
        }
    }

    /// Where it is from the body: ahead (m) and up from its feet (m).
    fn spot(self) -> (f64, f64) {
        match self {
            Quay::Coil => (0.3, 1.0),
            Quay::Throw => (0.2, 1.1),
            Quay::Land => (f64::from(THROW_REACH_M), -0.6),
            Quay::MakeFast => (0.5, 0.45),
            Quay::Fend => (1.15, -0.5),
        }
    }
}

/// Rope rasping through a hand or over wood: `len` s from `at`, bright for a palm, dull for wood.
fn rasp(f: &mut Foley, rng: &mut Noise, at: f32, len: f32, hz: f32, amp: f32) {
    let fs = f.fs;
    let b = f.burst(
        at,
        len,
        Biquad::bandpass(fs, hz * rng.range(0.9, 1.1), 0.7),
        amp,
        len * 0.3,
    );
    b.grains = 0.75;
    b.wobble = 2.0;
}

/// A soft slap of rope laid down on rope or wood.
fn slap(f: &mut Foley, rng: &mut Noise, at: f32, amp: f32) {
    let fs = f.fs;
    let b = f.burst(
        at,
        0.07,
        Biquad::bandpass(fs, rng.range(380.0, 520.0), 0.8),
        amp,
        0.004,
    );
    b.grains = 0.4;
}

/// The hollow knock of a wooden hull.
fn hull_knock(f: &mut Foley, rng: &mut Noise, at: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.003,
        0.35 * force,
        modes(
            fs,
            rng.range(140.0, 190.0),
            &[(1.0, 0.12, 1.0), (2.1, 0.07, 0.5), (3.4, 0.04, 0.25)],
        ),
    );
    f.strike(
        at,
        0.0008,
        0.08 * force,
        modes(fs, rng.range(1_200.0, 1_500.0), &[(1.0, 0.02, 1.0)]),
    );
}

/// One piece of work, and its length (s).
pub(crate) fn quay_sound(
    fs: f32,
    what: Quay,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x51));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5155_4159),
    };
    let len = match what {
        Quay::Coil => {
            if !rec.take(&mut f, "rope_handle", 0.05, 0.012, 0.6) {
                rasp(&mut f, &mut rng, 0.05, 0.5, 1_500.0, 0.025);
            }
            slap(&mut f, &mut rng, LOOP_LAID_S, 0.05);
            rasp(&mut f, &mut rng, LOOP_LAID_S + 0.02, 0.2, 900.0, 0.012);
            COIL_SECS as f32
        }
        Quay::Throw => {
            // The coil split between the hands.
            if !rec.take(&mut f, "rope_handle", 0.45, 0.012, 0.4) {
                rasp(&mut f, &mut rng, 0.45, 0.3, 1_200.0, 0.015);
            }
            // Swung back low, then heaved out.
            rec.take(&mut f, "whoosh", 0.75, 0.01, 0.5);
            if !rec.take(&mut f, "whoosh", LINE_THROWN_S - 0.2, 0.025, 0.6) {
                let fs = f.fs;
                let b = f.burst(
                    LINE_THROWN_S - 0.2,
                    0.45,
                    Biquad::bandpass(fs, 500.0, 0.6),
                    0.04,
                    0.2,
                );
                b.glide = Some((350.0, 900.0, 0.6));
            }
            // The line paying out of the fist as it flies.
            rasp(
                &mut f,
                &mut rng,
                LINE_THROWN_S,
                LINE_FLIGHT_S,
                1_300.0,
                0.02,
            );
            LINE_THROWN_S + LINE_FLIGHT_S + 0.3
        }
        Quay::Land => {
            if !rec.take(&mut f, "line_throw", 0.0, 0.035, 1.2) {
                slap(&mut f, &mut rng, 0.0, 0.15);
                rasp(&mut f, &mut rng, 0.06, 0.5, 1_100.0, 0.03);
            }
            1.3
        }
        Quay::MakeFast => {
            // Down at the post: the coat and knees.
            let fs = f.fs;
            let b = f.burst(0.2, 0.35, Biquad::bandpass(fs, 900.0, 0.6), 0.02, 0.15);
            b.grains = 0.5;
            for i in 0..TURNS {
                let at = TURNS_FROM_S + TURN_EVERY_S * i as f32;
                if i % 2 == 0 || !rec.take(&mut f, "rope_tie", at, 0.02, 0.25) {
                    rasp(&mut f, &mut rng, at, 0.22, 700.0, 0.03);
                }
                // The rope coming round hard against the post.
                let fs = f.fs;
                f.strike(
                    at + 0.12,
                    0.003,
                    0.06,
                    modes(fs, rng.range(170.0, 230.0), &[(1.0, 0.05, 1.0)]),
                );
            }
            slap(&mut f, &mut rng, HITCH_S, 0.08);
            for (k, at) in PULLS_S.into_iter().enumerate() {
                if !rec.take(&mut f, "rope_creak", at, 0.02, 0.3) {
                    let rate = rng.range(60.0, 90.0);
                    let fs = f.fs;
                    f.squeal(
                        at,
                        (0.2 * rate) as u32,
                        rate,
                        0.08,
                        modes(fs, rng.range(550.0, 800.0), &[(1.0, 0.03, 1.0)]),
                    );
                }
                if k == PULLS_S.len() - 1 {
                    rec.take(&mut f, "effort", at - 0.05, 0.02, 0.4);
                }
            }
            4.2
        }
        Quay::Fend => {
            if !rec.take(&mut f, "hull_knock", HOOK_SET_S, 0.04, 0.6) {
                hull_knock(&mut f, &mut rng, HOOK_SET_S, 1.0);
            }
            rec.take(&mut f, "effort", HOOK_SET_S + 0.1, 0.02, 0.4);
            if !rec.take(&mut f, "hull_creak", FENDED_S - 0.15, 0.02, 0.8) {
                let rate = rng.range(30.0, 50.0);
                let fs = f.fs;
                f.squeal(
                    FENDED_S - 0.15,
                    (0.5 * rate) as u32,
                    rate,
                    0.06,
                    modes(
                        fs,
                        rng.range(260.0, 360.0),
                        &[(1.0, 0.05, 1.0), (2.3, 0.03, 0.4)],
                    ),
                );
            }
            // The water slapping between hull and quay as the boat swings off.
            if !rec.take(&mut f, "boat_rock", FENDED_S + 0.1, 0.02, 1.4) {
                for k in 0..3 {
                    let at = FENDED_S + 0.15 + k as f32 * rng.range(0.35, 0.5);
                    let fs = f.fs;
                    let b = f.burst(at, 0.25, Biquad::lowpass(fs, 700.0, 0.7), 0.05, 0.03);
                    b.wobble = 6.0;
                }
            }
            2.9
        }
    };
    f.last(len);
    f
}

/// Who is coiling, and the work heard.
#[derive(Resource, Default)]
pub struct Quaysides {
    /// The next loop of each coiler (s).
    next: HashMap<Entity, f64>,
    playing: HashMap<Entity, VoiceId>,
    played: u64,
}

/// The quay's work heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn quay_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    bodies: Query<(Entity, &GlobalTransform, Option<&AnimationParams>)>,
    mut state: ResMut<Quaysides>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    // Where, what, the body and the delay.
    let mut moments: Vec<(DVec3, Quay, Entity, f32)> = Vec::new();
    let place = |t: &GlobalTransform, what: Quay, ahead_m: Option<f64>| {
        let mut ahead = t.forward().as_dvec3();
        ahead.y = 0.0;
        let ahead = ahead.normalize_or_zero();
        let (out, up) = what.spot();
        t.translation() + ahead * ahead_m.unwrap_or(out) + DVec3::Y * up
    };
    for t in triggers.read() {
        let Ok((e, at, params)) = bodies.get(t.entity) else {
            continue;
        };
        match t.name.as_str() {
            "throw_line" => {
                moments.push((place(at, Quay::Throw, None), Quay::Throw, e, 0.0));
                let reach = params
                    .map(|p| p.get("throw_reach"))
                    .filter(|r| *r > 0.0)
                    .unwrap_or(THROW_REACH_M);
                moments.push((
                    place(at, Quay::Land, Some(f64::from(reach))),
                    Quay::Land,
                    e,
                    LINE_THROWN_S + LINE_FLIGHT_S,
                ));
                // The coil is gone from the hands.
                st.next.remove(&e);
            }
            "make_fast" => moments.push((place(at, Quay::MakeFast, None), Quay::MakeFast, e, 0.0)),
            "fend_off" => moments.push((place(at, Quay::Fend, None), Quay::Fend, e, 0.0)),
            _ => {}
        }
    }
    let ears = audio.listener_position();
    let mut coiling: Vec<(f64, Entity, DVec3)> = Vec::new();
    for (e, t, p) in &bodies {
        if p.is_some_and(|p| p.get("coil_rope") > 0.5) {
            let at = place(t, Quay::Coil, None);
            coiling.push((at.distance(ears), e, at));
        }
    }
    coiling.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let live: Vec<Entity> = coiling.iter().map(|c| c.1).collect();
    st.next.retain(|e, _| live.contains(e));
    st.playing.retain(|e, id| {
        let on = live.contains(e);
        if !on {
            audio.stop(*id, 0.15);
        }
        on
    });
    for (_, e, at) in coiling.into_iter().take(MOST_COILING) {
        let next = st.next.entry(e).or_insert(now);
        if now >= *next {
            *next += COIL_SECS;
            if *next < now {
                *next = now + COIL_SECS;
            }
            moments.push((at, Quay::Coil, e, 0.0));
        }
    }
    if !audio.is_running() || !settings.quay {
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (p, what, e, delay) in moments {
        if p.distance(ears) > f64::from(what.reach()) {
            continue;
        }
        st.played += 1;
        let seed = 0x5155_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let f = quay_sound(fs, what, seed, &mut recordings, wait);
        let mut opts = PlayOptions::at(p)
            .range(1.2, what.reach())
            .delay(delay)
            .gain_db(what.gain_db())
            .reverb(0.15)
            .outdoors();
        if what != Quay::Land {
            opts = opts.follow(e);
        }
        let id = audio.play_boxed(Box::new(f), opts);
        if what == Quay::Coil && !id.is_none() {
            st.playing.insert(e, id);
        }
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: what.cue().into(),
                loudness: 0.07,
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
    fn every_piece_of_quay_work_is_heard_ends_and_none_clip() {
        let mut rec = Recordings::default();
        for what in Quay::ALL {
            for seed in [3, 8, 21] {
                let mut f = quay_sound(FS, what, seed, &mut rec, false);
                let mut buf = vec![0.0f32; (8.0 * FS) as usize];
                let n = f.fill(&mut buf);
                assert!(n < buf.len(), "{what:?} never ends");
                let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
                assert!(peak > 0.003 && peak < 0.99, "{what:?} {peak}");
            }
        }
    }
}
