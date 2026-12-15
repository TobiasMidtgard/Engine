//! A snow day (NPC AI's `snow.rs`, Animation's `snow` clips): children rolling a snowman and
//! pelting each other, heard on the bodies and where the balls land.
//!
//! * **A snowball thrown** (trigger `snowball`): snow scooped up in both hands with a crunch
//!   at [`SCOOPED_AT`], squeezed round with two squeaky pats, and the throw's whoosh at
//!   [`RELEASE_AT`] (when the game lets the ball fly).
//! * **Where it lands**: each burst of snow the game draws (`Name` "snow burst") is a soft
//!   powdery thump, once a ball; on a body (story word `snowball`, target who was hit) a
//!   smack on the coat instead, and when that body flinches (trigger `flinch` or
//!   `hit_by_snowball`) the snow is brushed off its shoulder twice.
//! * **A snowball rolled big** (`roll_snow`, `ball_r`): the snow crunching and squeaking as
//!   it packs onto the ball every [`ROLL_SECS`] shuffle, deeper as the ball grows.
//! * **Snow packed on** (`pack_snow`): two pats and a smoothing stroke every [`PACK_SECS`].
//! * **A ball lifted on** (triggers `lift_load`/`set_down_load` with no load held, or
//!   `lift_ball`, in lying snow): hands crunching into it, and a heavy soft thump as it is set
//!   on the base (`haul.rs` leaves these to here).

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{StoryEvent, SurfaceLayers};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// The throw: snow scooped, and the ball let go (s into it; the release is the game's).
pub const SCOOPED_AT: f32 = 0.7;
pub const RELEASE_AT: f32 = 1.25;
/// Rolling: one shuffle (s).
pub const ROLL_SECS: f64 = 1.2;
/// Packing: one round of pats (s).
pub const PACK_SECS: f64 = 1.6;
/// Lifting a ball on: hands on it, and set on the base (s into `lift_ball`).
pub const GRIPPED_AT: f32 = 0.8;
pub const SET_AT: f32 = 2.1;
/// Snow lying at least this deep makes a held-nothing lift a snowball (m).
pub const SNOW_BALL_M: f32 = 0.03;
/// Bursts this close together, this soon, are one ball (m, s).
const ONE_BURST_M: f64 = 1.2;
const ONE_BURST_S: f64 = 0.8;
/// A flinch this soon after a hit on the body brushes the snow off (s).
const FLINCH_S: f64 = 1.2;
/// Rollers and packers heard at once, the nearest.
const MOST_WORKING: usize = 4;

/// Recorded takes: `snow_crunch` (single crunches of boots in snow).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/snow.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/snow.json: {e}");
                Vec::new()
            })
    })
}

/// One moment of a snow day.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Snowday {
    Throw,
    /// A ball bursting in the snow or on a wall.
    Burst,
    /// A ball smacking into someone.
    Hit,
    Brush,
    /// A rolled ball, its radius (m).
    Roll(f32),
    Pack,
    Grip,
    Set,
}

impl Snowday {
    pub fn cue(self) -> &'static str {
        match self {
            Snowday::Throw => "snow.throw",
            Snowday::Burst => "snow.burst",
            Snowday::Hit => "snow.hit",
            Snowday::Brush => "snow.brush",
            Snowday::Roll(_) => "snow.roll",
            Snowday::Pack => "snow.pack",
            Snowday::Grip => "snow.grip",
            Snowday::Set => "snow.set",
        }
    }

    fn reach(self) -> f32 {
        match self {
            Snowday::Hit | Snowday::Burst => 22.0,
            Snowday::Throw | Snowday::Set => 16.0,
            Snowday::Roll(_) | Snowday::Pack | Snowday::Grip => 12.0,
            Snowday::Brush => 8.0,
        }
    }

    fn gain_db(self) -> f32 {
        match self {
            Snowday::Hit => 6.0,
            Snowday::Burst => 4.0,
            Snowday::Set => 6.0,
            Snowday::Roll(_) => 8.0,
            Snowday::Pack => 7.0,
            Snowday::Throw => 6.0,
            _ => 4.0,
        }
    }

    /// Where on the body (m ahead, m up); a burst is where it is.
    fn spot(self) -> (f64, f64) {
        match self {
            Snowday::Throw => (0.3, 0.9),
            Snowday::Hit | Snowday::Brush => (0.0, 1.4),
            Snowday::Roll(_) => (0.5, 0.3),
            Snowday::Pack => (0.42, 0.8),
            Snowday::Grip | Snowday::Set => (0.4, 0.7),
            Snowday::Burst => (0.0, 0.0),
        }
    }
}

/// Snow squeezed: a recorded crunch, or a made one.
pub(crate) fn crunch(f: &mut Foley, rec: &mut Rec, rng: &mut Noise, at: f32, rms: f32, len: f32) {
    if rec.take_in(takes(), f, "snow_crunch", at, rms, len) {
        return;
    }
    let fs = f.fs;
    let c = f.burst(
        at,
        len,
        Biquad::bandpass(fs, rng.range(1_800.0, 2_800.0), 0.8),
        rms * 6.0,
        0.03,
    );
    c.grains = 0.9;
    f.burst(
        at,
        len * 0.6,
        Biquad::lowpass(fs, 400.0, 0.7),
        rms * 3.0,
        0.02,
    )
    .grains = 0.5;
}

/// A soft thump into snow: the low thud and the powder puffing out.
fn thump(f: &mut Foley, rng: &mut Noise, at: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.006,
        force,
        modes(
            fs,
            rng.range(90.0, 140.0),
            &[(1.0, 0.04, 1.0), (2.1, 0.02, 0.3)],
        ),
    );
    let p = f.burst(
        at,
        0.18,
        Biquad::lowpass(fs, 2_200.0, 0.7),
        force * 0.5,
        0.004,
    );
    p.grains = 0.85;
}

/// One moment's sound.
pub(crate) fn snow_sound(
    fs: f32,
    what: Snowday,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x534e_4f57));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4241_4c4c),
    };
    match what {
        Snowday::Throw => {
            crunch(&mut f, &mut rec, &mut rng, SCOOPED_AT, 0.012, 0.45);
            // Squeezed round in the hands: two short squeaks.
            for at in [0.95, 1.08] {
                let s = f.burst(
                    at,
                    0.07,
                    Biquad::bandpass(fs, rng.range(3_000.0, 4_200.0), 2.0),
                    0.05,
                    0.01,
                );
                s.grains = 0.6;
            }
            // The arm over and the throw.
            let w = f.burst(
                RELEASE_AT - 0.12,
                0.22,
                Biquad::bandpass(fs, 900.0, 1.2),
                0.12,
                0.12,
            );
            w.glide = Some((600.0, 1_400.0, 1.2));
            f.last(RELEASE_AT + 0.3);
        }
        Snowday::Burst => {
            thump(&mut f, &mut rng, 0.0, 0.18);
            f.last(0.4);
        }
        Snowday::Hit => {
            // On a coat: a flat smack, the snow bursting off it.
            let s = f.burst(0.0, 0.035, Biquad::bandpass(fs, 900.0, 0.8), 0.5, 0.001);
            s.grains = 0.3;
            thump(&mut f, &mut rng, 0.0, 0.12);
            let p = f.burst(0.01, 0.25, Biquad::highpass(fs, 2_500.0, 0.7), 0.04, 0.01);
            p.grains = 0.9;
            f.last(0.5);
        }
        Snowday::Brush => {
            for at in [0.75, 1.15] {
                let b = f.burst(at, 0.16, Biquad::bandpass(fs, 3_200.0, 0.9), 0.05, 0.05);
                b.grains = 0.7;
            }
            f.last(1.5);
        }
        Snowday::Roll(r) => {
            let big = (r / 0.45).clamp(0.2, 1.0);
            crunch(&mut f, &mut rec, &mut rng, 0.1, 0.008 + 0.012 * big, 0.6);
            // The snow packing onto the ball, a low squeaky creak as it turns.
            let rate = rng.range(30.0, 45.0);
            f.squeal(
                0.25,
                (0.35 * rate) as u32,
                rate,
                0.012 * big,
                modes(
                    fs,
                    rng.range(700.0, 1_000.0),
                    &[(1.0, 0.01, 1.0), (2.3, 0.006, 0.4)],
                ),
            );
            f.burst(0.1, 0.8, Biquad::lowpass(fs, 250.0, 0.7), 0.05 * big, 0.2)
                .grains = 0.4;
            f.last(1.0);
        }
        Snowday::Pack => {
            for at in [0.3, 0.7] {
                thump(&mut f, &mut rng, at, 0.06);
                crunch(&mut f, &mut rec, &mut rng, at, 0.005, 0.2);
            }
            let s = f.burst(1.05, 0.35, Biquad::bandpass(fs, 2_600.0, 0.8), 0.025, 0.12);
            s.grains = 0.75;
            f.last(1.5);
        }
        Snowday::Grip => {
            crunch(&mut f, &mut rec, &mut rng, 0.0, 0.01, 0.3);
            f.last(0.5);
        }
        Snowday::Set => {
            thump(&mut f, &mut rng, 0.0, 0.35);
            crunch(&mut f, &mut rec, &mut rng, 0.03, 0.014, 0.4);
            f.last(0.7);
        }
    }
    f
}

/// Recent bursts and hits, and work going on.
#[derive(Resource, Default)]
pub struct SnowDay {
    bursts: Vec<(DVec3, f64)>,
    hit: HashMap<Entity, f64>,
    next: HashMap<(Entity, u8), f64>,
    played: u64,
}

/// A snow day heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn snowday_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    mut stories: MessageReader<StoryEvent>,
    bodies: Query<(Entity, &GlobalTransform, Option<&AnimationParams>)>,
    bursts: Query<(&Name, &GlobalTransform), Added<Name>>,
    surface: Option<Res<SurfaceLayers>>,
    mut state: ResMut<SnowDay>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    let place = |t: &GlobalTransform, what: Snowday| {
        let mut ahead = t.forward().as_dvec3();
        ahead.y = 0.0;
        let ahead = ahead.normalize_or_zero();
        let (out, up) = what.spot();
        t.translation() + ahead * out + DVec3::Y * up
    };
    let snow_at = |p: DVec3| surface.as_ref().map_or(0.0, |s| s.sample(p).snow_m);
    let mut moments: Vec<(DVec3, Snowday, Option<Entity>, f32)> = Vec::new();
    st.bursts.retain(|b| now - b.1 < ONE_BURST_S);
    st.hit.retain(|_, t| now - *t < FLINCH_S);
    for s in stories.read() {
        if s.kind != "snowball" {
            continue;
        }
        let Some((e, t, _)) = s.target.and_then(|t| bodies.get(t).ok()) else {
            continue;
        };
        let at = place(t, Snowday::Hit);
        st.hit.insert(e, now);
        // The burst drawn on the body is this hit's.
        st.bursts.push((at, now));
        moments.push((at, Snowday::Hit, Some(e), 0.0));
    }
    for (name, t) in &bursts {
        if name.as_str() != "snow burst" {
            continue;
        }
        let at = t.translation();
        if st.bursts.iter().any(|b| b.0.distance(at) < ONE_BURST_M) {
            continue;
        }
        st.bursts.push((at, now));
        moments.push((at, Snowday::Burst, None, 0.0));
    }
    for t in triggers.read() {
        let Ok((e, at, p)) = bodies.get(t.entity) else {
            continue;
        };
        let snowy = || {
            p.is_none_or(|p| crate::haul::Load::of(p).is_none())
                && snow_at(at.translation()) >= SNOW_BALL_M
        };
        match t.name.as_str() {
            "snowball" => moments.push((place(at, Snowday::Throw), Snowday::Throw, Some(e), 0.0)),
            "flinch" | "hit_by_snowball" if st.hit.remove(&e).is_some() => {
                moments.push((place(at, Snowday::Brush), Snowday::Brush, Some(e), 0.0));
            }
            "lift_load" if snowy() => {
                moments.push((place(at, Snowday::Grip), Snowday::Grip, Some(e), 0.0))
            }
            "set_down_load" if snowy() => {
                moments.push((place(at, Snowday::Set), Snowday::Set, Some(e), 0.0))
            }
            "lift_ball" => {
                moments.push((place(at, Snowday::Grip), Snowday::Grip, Some(e), GRIPPED_AT));
                moments.push((place(at, Snowday::Set), Snowday::Set, Some(e), SET_AT));
            }
            _ => {}
        }
    }
    let ears = audio.listener_position();
    // Params held up: rolling and packing, the nearest few.
    let mut working: [Vec<(f64, Entity, DVec3, Snowday)>; 2] = Default::default();
    for (e, t, p) in &bodies {
        let Some(p) = p else {
            continue;
        };
        if p.get("roll_snow") > 0.5 {
            let r = p.get("ball_r");
            let what = Snowday::Roll(if r > 0.0 { r } else { 0.2 });
            let at = place(t, what);
            working[0].push((at.distance(ears), e, at, what));
        }
        if p.get("pack_snow") > 0.5 {
            let at = place(t, Snowday::Pack);
            working[1].push((at.distance(ears), e, at, Snowday::Pack));
        }
    }
    let mut on: Vec<(Entity, u8)> = Vec::new();
    for (k, list) in working.iter_mut().enumerate() {
        list.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        list.truncate(MOST_WORKING);
        let every = [ROLL_SECS, PACK_SECS][k];
        for &(_, e, at, what) in list.iter() {
            let key = (e, k as u8);
            on.push(key);
            let next = st.next.entry(key).or_insert(now);
            if now >= *next {
                *next += every;
                if *next < now {
                    *next = now + every;
                }
                moments.push((at, what, Some(e), 0.0));
            }
        }
    }
    st.next.retain(|k, _| on.contains(k));
    if !audio.is_running() || !settings.snowday {
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (p, what, e, delay) in moments {
        if p.distance(ears) > f64::from(what.reach()) {
            continue;
        }
        st.played += 1;
        let seed = 0x534e_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let f = snow_sound(fs, what, seed, &mut recordings, wait);
        let mut opts = PlayOptions::at(p)
            .range(1.0, what.reach())
            .gain_db(what.gain_db())
            .reverb(0.15)
            .delay(delay);
        if let Some(e) = e {
            opts = opts.follow(e);
        }
        let id = audio.play_boxed(Box::new(f), opts);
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
    fn every_snow_sound_is_heard_ends_and_none_clip() {
        let mut rec = Recordings::default();
        for what in [
            Snowday::Throw,
            Snowday::Burst,
            Snowday::Hit,
            Snowday::Brush,
            Snowday::Roll(0.15),
            Snowday::Roll(0.45),
            Snowday::Pack,
            Snowday::Grip,
            Snowday::Set,
        ] {
            for seed in [3, 8, 21] {
                let mut f = snow_sound(FS, what, seed, &mut rec, false);
                let mut buf = vec![0.0f32; (4.0 * FS) as usize];
                let n = f.fill(&mut buf);
                assert!(n < buf.len(), "{what:?} never ends");
                let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
                assert!(peak > 0.003 && peak < 0.99, "{what:?} {peak}");
            }
        }
    }

    #[test]
    fn the_snow_takes_load() {
        assert!(
            takes()
                .iter()
                .any(|t| t.species == "snow_crunch" && t.cuts.len() > 5)
        );
    }
}
