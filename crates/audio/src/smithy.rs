//! The smithy and the still room (Animation's `smithy` clips: the game's `forge`, `bellows` and
//! `mortar` params and its `quench`, `heat_iron` and `pour_flask` triggers), heard on the body
//! doing it, timed to the clips (`anim` `build/humanoid/smithy.rs`):
//!
//! * **Forging** (`forge`): three hammer blows ringing on the anvil every [`FORGE_SECS`] loop
//!   ([`HAMMER_BLOWS`]), the bar turned over in the tongs with a scrape between. Each smith's
//!   anvil keeps its own note.
//! * **The bellows** (`bellows`): the leather wheezing as the handle comes down at
//!   [`BELLOWS_BLOW`] of each [`BELLOWS_SECS`] stroke, and the coals roaring up with it.
//! * **Grinding herbs** (`mortar`): the pestle grinding round the mortar once every
//!   [`MORTAR_SECS`], knocking at the bottom.
//! * **A quench** (`quench`): the bar lifted off the anvil, plunged into the trough at
//!   [`QUENCHED_AT`] with a splash and a long boiling hiss.
//! * **Back in the coals** (`heat_iron`): the bar pushed into the coals, which crunch and
//!   spit.
//! * **A potion poured** (`pour_flask`): flask and vial taken up with a glassy tick at
//!   [`TAKEN_UP_AT`], the pour rising in note as it fills from [`POURED_AT`], the flask set
//!   back at [`FLASK_DOWN_AT`] and the vial at [`VIAL_DOWN_AT`].
//!
//! The RPG's own `crafted` story still plays its summary (`crafting.rs`) when the piece is done.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// The forging loop and the hammer's blows in it (s).
pub const FORGE_SECS: f64 = 2.4;
pub const HAMMER_BLOWS: [f32; 3] = [0.5, 1.05, 1.6];
/// The bellows' stroke and when the handle is at the bottom (s).
pub const BELLOWS_SECS: f64 = 1.8;
pub const BELLOWS_BLOW: f32 = 0.75;
/// One round of the pestle (s).
pub const MORTAR_SECS: f64 = 1.6;
/// The quench: the bar in the water (s into the clip).
pub const QUENCHED_AT: f32 = 1.1;
/// The pouring: taken up, poured, flask and vial set back (s into the clip).
pub const TAKEN_UP_AT: f32 = 0.55;
pub const POURED_AT: f32 = 1.55;
pub const FLASK_DOWN_AT: f32 = 2.3;
pub const VIAL_DOWN_AT: f32 = 3.0;
/// Smiths, bellows and grinders heard at once, the nearest of each.
pub const MOST_WORKING: usize = 3;

/// One moment in the smithy or the still room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Smithy {
    /// One loop of blows; the anvil's note (Hz).
    Blows(u32),
    Bellows,
    Grind,
    Quench,
    Coals,
    Pour,
}

impl Smithy {
    pub fn cue(self) -> &'static str {
        match self {
            Smithy::Blows(_) => "smithy.blows",
            Smithy::Bellows => "smithy.bellows",
            Smithy::Grind => "smithy.grind",
            Smithy::Quench => "smithy.quench",
            Smithy::Coals => "smithy.coals",
            Smithy::Pour => "smithy.pour",
        }
    }

    fn reach(self) -> f32 {
        match self {
            Smithy::Blows(_) => 45.0,
            Smithy::Quench => 25.0,
            Smithy::Bellows => 18.0,
            Smithy::Coals => 12.0,
            Smithy::Grind | Smithy::Pour => 8.0,
        }
    }

    fn gain_db(self) -> f32 {
        match self {
            Smithy::Blows(_) => -1.0,
            Smithy::Quench => 4.0,
            Smithy::Bellows => 4.0,
            Smithy::Coals => 4.0,
            Smithy::Grind => 2.0,
            Smithy::Pour => 4.0,
        }
    }

    /// Where on the body (m ahead, m to the right, m up).
    fn spot(self) -> (f64, f64, f64) {
        match self {
            Smithy::Blows(_) => (0.55, 0.0, 0.8),
            Smithy::Bellows => (0.44, 0.3, 0.9),
            Smithy::Grind | Smithy::Pour => (0.42, 0.0, 0.9),
            Smithy::Quench => (0.37, -0.53, 0.6),
            Smithy::Coals => (0.6, 0.0, 0.9),
        }
    }
}

/// A smith's anvil note, the same for one body all along (Hz).
pub fn anvil_hz(e: Entity) -> u32 {
    let h = e.to_bits().wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 40;
    780 + (h % 140) as u32
}

/// Glass set down or touched (a flask, a vial).
fn glass(f: &mut Foley, rng: &mut Noise, at: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.0003,
        force,
        modes(
            fs,
            rng.range(2_600.0, 3_600.0),
            &[(1.0, 0.25, 1.0), (2.3, 0.15, 0.4), (4.4, 0.08, 0.2)],
        ),
    );
    // The thud of its foot on the bench.
    f.strike(
        at,
        0.002,
        force * 0.6,
        modes(fs, rng.range(380.0, 480.0), &[(1.0, 0.03, 1.0)]),
    );
}

/// The coals stirred: a crunch and a few spits.
fn coals(f: &mut Foley, rng: &mut Noise, at: f32, len: f32, amp: f32) {
    let fs = f.fs;
    let c = f.burst(at, len, Biquad::bandpass(fs, 2_400.0, 0.7), amp, 0.03);
    c.grains = 0.85;
    for _ in 0..rng.range(3.0, 7.0) as usize {
        let t = at + rng.range(0.0, len + 0.3);
        let s = f.burst(
            t,
            0.02,
            Biquad::highpass(fs, 3_500.0, 0.7),
            amp * 1.6,
            0.001,
        );
        s.grains = 0.4;
    }
}

/// One moment's sound.
pub(crate) fn smithy_sound(
    fs: f32,
    what: Smithy,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x534d_4954));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x464f_5247),
    };
    match what {
        Smithy::Blows(hz) => {
            // The loop starts at the param's beat; the blows come down at their times.
            for at in HAMMER_BLOWS {
                crate::crafting::anvil_blow(&mut f, &mut rng, at, rec.recordings, wait, hz as f32);
            }
            // The bar turned over in the tongs between: a short scrape on the anvil's face.
            let s = f.burst(1.85, 0.18, Biquad::bandpass(fs, 3_000.0, 1.2), 0.02, 0.03);
            s.grains = 0.6;
            f.last(2.3);
        }
        Smithy::Bellows => {
            let at = BELLOWS_BLOW - 0.45;
            if !rec.take(&mut f, "bellows", at, 0.08, 0.9) {
                f.burst(at, 0.7, Biquad::lowpass(fs, 420.0, 0.7), 0.35, 0.45);
                f.squeal(
                    at + 0.05,
                    rng.range(8.0, 14.0) as u32,
                    20.0,
                    0.06,
                    modes(fs, rng.range(260.0, 340.0), &[(1.0, 0.05, 1.0)]),
                );
            }
            // The coals roaring up as the air goes through them.
            let r = f.burst(
                BELLOWS_BLOW - 0.2,
                0.9,
                Biquad::bandpass(fs, 700.0, 0.6),
                0.1,
                0.35,
            );
            r.grains = 0.25;
            r.wobble = 6.0;
            f.last(1.7);
        }
        Smithy::Grind => {
            if !rec.take(&mut f, "mortar", 0.1, 0.05, 0.6) {
                let g = f.burst(0.1, 0.45, Biquad::bandpass(fs, 1_900.0, 1.0), 0.14, 0.3);
                g.grains = 0.6;
                g.wobble = 3.0;
            }
            f.strike(
                0.62,
                0.002,
                0.2,
                modes(
                    fs,
                    rng.range(800.0, 1_000.0),
                    &[(1.0, 0.06, 1.0), (2.2, 0.04, 0.4)],
                ),
            );
            f.last(1.2);
        }
        Smithy::Quench => {
            // The bar lifted off the anvil: the tongs' jaws clink.
            f.strike(
                0.25,
                0.0004,
                0.12,
                modes(
                    fs,
                    rng.range(2_000.0, 2_600.0),
                    &[(1.0, 0.12, 1.0), (2.7, 0.06, 0.4)],
                ),
            );
            let q = QUENCHED_AT;
            // Into the trough: a splash, then the water boiling off the steel.
            let s = f.burst(q, 0.12, Biquad::bandpass(fs, 1_000.0, 0.6), 0.25, 0.01);
            s.grains = 0.7;
            if !rec.take(&mut f, "quench", q, 0.1, 2.2) {
                let h = f.burst(q, 2.0, Biquad::highpass(fs, 2_400.0, 0.7), 0.16, 0.02);
                h.glide = Some((2_400.0, 4_200.0, 0.7));
                h.grains = 0.15;
                f.burst(q + 0.05, 1.4, Biquad::bandpass(fs, 800.0, 1.0), 0.12, 0.05)
                    .grains = 0.8;
            }
            // Lifted out dripping, then back on the anvil with a dull knock.
            let d = f.burst(2.3, 0.4, Biquad::bandpass(fs, 2_800.0, 1.0), 0.02, 0.05);
            d.grains = 0.95;
            f.strike(
                3.1,
                0.002,
                0.2,
                modes(fs, rng.range(700.0, 900.0), &[(1.0, 0.08, 1.0)]),
            );
            f.last(3.5);
        }
        Smithy::Coals => {
            coals(&mut f, &mut rng, 0.0, 0.5, 0.05);
            f.strike(
                0.05,
                0.0004,
                0.08,
                modes(fs, rng.range(1_800.0, 2_400.0), &[(1.0, 0.1, 1.0)]),
            );
            f.last(1.2);
        }
        Smithy::Pour => {
            glass(&mut f, &mut rng, TAKEN_UP_AT, 0.15);
            glass(&mut f, &mut rng, TAKEN_UP_AT + 0.12, 0.1);
            // The flask's lip on the vial's, then the pour, its note rising as it fills.
            f.strike(
                POURED_AT - 0.1,
                0.0002,
                0.025,
                modes(fs, rng.range(3_800.0, 4_600.0), &[(1.0, 0.2, 1.0)]),
            );
            if !rec.take(&mut f, "pour", POURED_AT, 0.05, 0.7) {
                let b = f.burst(POURED_AT, 0.7, Biquad::bandpass(fs, 700.0, 3.0), 0.16, 0.1);
                b.glide = Some((650.0, 1_500.0, 3.0));
                b.grains = 0.3;
            }
            glass(&mut f, &mut rng, FLASK_DOWN_AT, 0.24);
            glass(&mut f, &mut rng, VIAL_DOWN_AT, 0.15);
            f.last(VIAL_DOWN_AT + 0.6);
        }
    }
    f
}

/// Work going on: when each body's next loop is due.
#[derive(Resource, Default)]
pub struct Smithing {
    next: HashMap<(Entity, u8), f64>,
    played: u64,
}

/// The smithy and the still room worked in, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn smithy_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    bodies: Query<(Entity, &GlobalTransform, Option<&AnimationParams>)>,
    mut state: ResMut<Smithing>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    let place = |t: &GlobalTransform, what: Smithy| {
        let mut ahead = t.forward().as_dvec3();
        ahead.y = 0.0;
        let ahead = ahead.normalize_or_zero();
        let right = DVec3::new(-ahead.z, 0.0, ahead.x);
        let (out, side, up) = what.spot();
        t.translation() + ahead * out + right * side + DVec3::Y * up
    };
    let mut moments: Vec<(DVec3, Smithy, Entity)> = Vec::new();
    for t in triggers.read() {
        let Ok((e, at, _)) = bodies.get(t.entity) else {
            continue;
        };
        let what = match t.name.as_str() {
            "quench" => Smithy::Quench,
            "heat_iron" => Smithy::Coals,
            "pour_flask" => Smithy::Pour,
            _ => continue,
        };
        moments.push((place(at, what), what, e));
    }
    let ears = audio.listener_position();
    // Params held up: the nearest few of each kind of work.
    let mut working: [Vec<(f64, Entity, DVec3, Smithy)>; 3] = Default::default();
    for (e, t, p) in &bodies {
        let Some(p) = p else {
            continue;
        };
        for (k, (param, what)) in [
            ("forge", Smithy::Blows(anvil_hz(e))),
            ("bellows", Smithy::Bellows),
            ("mortar", Smithy::Grind),
        ]
        .into_iter()
        .enumerate()
        {
            if p.get(param) > 0.5 {
                let at = place(t, what);
                working[k].push((at.distance(ears), e, at, what));
            }
        }
    }
    let mut on: Vec<(Entity, u8)> = Vec::new();
    for (k, list) in working.iter_mut().enumerate() {
        list.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        list.truncate(MOST_WORKING);
        let every = [FORGE_SECS, BELLOWS_SECS, MORTAR_SECS][k];
        for &(_, e, at, what) in list.iter() {
            let key = (e, k as u8);
            on.push(key);
            let next = st.next.entry(key).or_insert(now);
            if now >= *next {
                *next += every;
                if *next < now {
                    *next = now + every;
                }
                moments.push((at, what, e));
            }
        }
    }
    st.next.retain(|k, _| on.contains(k));
    if !audio.is_running() || !settings.smithy {
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (p, what, e) in moments {
        if p.distance(ears) > f64::from(what.reach()) {
            continue;
        }
        st.played += 1;
        let seed = 0x534d_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let f = smithy_sound(fs, what, seed, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(p)
                .range(1.0, what.reach())
                .gain_db(what.gain_db())
                .reverb(0.3)
                .follow(e),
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
    fn every_smithy_sound_is_heard_ends_and_none_clip() {
        let mut rec = Recordings::default();
        for what in [
            Smithy::Blows(840),
            Smithy::Bellows,
            Smithy::Grind,
            Smithy::Quench,
            Smithy::Coals,
            Smithy::Pour,
        ] {
            for seed in [3, 8, 21] {
                let mut f = smithy_sound(FS, what, seed, &mut rec, false);
                let mut buf = vec![0.0f32; (6.0 * FS) as usize];
                let n = f.fill(&mut buf);
                assert!(n < buf.len(), "{what:?} never ends");
                let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
                assert!(peak > 0.003 && peak < 0.99, "{what:?} {peak}");
            }
        }
    }

    #[test]
    fn a_smiths_anvil_keeps_its_note() {
        let e = Entity::from_bits(42 | (1 << 32));
        assert_eq!(anvil_hz(e), anvil_hz(e));
        assert!((780..920).contains(&anvil_hz(e)));
    }

    #[test]
    fn the_timings_match_the_clips() {
        assert!(HAMMER_BLOWS.iter().all(|&b| f64::from(b) < FORGE_SECS));
        assert!(f64::from(BELLOWS_BLOW) < BELLOWS_SECS);
        const { assert!(TAKEN_UP_AT < POURED_AT && POURED_AT < FLASK_DOWN_AT) };
        const { assert!(FLASK_DOWN_AT < VIAL_DOWN_AT) };
    }
}
