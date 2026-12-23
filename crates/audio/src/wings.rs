//! Wild birds' wings (NPC AI's wildlife birds): going up, flying past and coming down.
//!
//! * **Going up** (param `fly` rising on a bird): a flock of small birds goes up in a rush of
//!   little wings, rooks, gulls and ravens clatter up with their wings clapping, a grouse
//!   bursts out of the heather in a loud whirr, a mallard patters across the water and
//!   splashes up on whistling wings, and a heron, eagle or vulture heaves itself up on a few
//!   slow heavy beats. Birds going up together are heard as one flock, bigger the more there
//!   are.
//! * **Flying past** (`fly` held, `flap` the wing-beat phase, `glide` when not beating): each
//!   downstroke of a big bird close by is a deep whump, a crow-sized bird's beats a soft
//!   rhythmic whistle of feathers, a mallard's a thin singing whistle; gliding is silent.
//! * **Coming down** (`fly` falling): a few braking beats, and on water (or `swim` rising)
//!   the skid and splash of the landing.
//!
//! * **Cawing** (rooks, crows, jackdaws, ravens, magpies: two or more going up together): a
//!   flock put up goes up in a racket, each of a few birds cawing once to three times over the
//!   first seconds, raucous and overlapping, heard [`CAW_M`] off (the RPG's rooks that give the
//!   hero away "tell everyone within a hundred metres"). From the birdsong's crow recordings,
//!   else a synthesized harsh nasal "kraa".
//!
//! Which bird it is: its body's kind (`BodyRequest`: the breed, gull, heron, eagle), a small
//! flocking bird when it has none. From recordings where the takes are in
//! (`assets/audio/wings.json`: `flush_game`, `duck_takeoff`, `flock_takeoff`, `big_wings`,
//! `pigeon_pass`, `water_landing`, and the roofs' `pigeon_flush` and the minions'
//! `wing_flap`), synthesized otherwise.

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::Env;
use engine_world::animation::{AnimationParams, BodyRequest};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Birds going up within this long of the first, and this close, are one flock (s, m).
const FLOCK_S: f64 = 0.15;
const FLOCK_M: f64 = 12.0;
/// After a flock is heard going up, stragglers within this long are part of it, s.
const STRAGGLE_S: f64 = 1.5;
/// A stretch of a smaller bird's beats in flight, s.
const STRETCH_S: f64 = 0.9;
/// Birds in flight heard beating at once.
const MAX_FLYING: usize = 4;
/// A corvid flock going up is heard cawing within this, m.
pub const CAW_M: f32 = 90.0;
/// At most this many of a flock heard cawing.
const MOST_CALLERS: usize = 6;

/// Whether a bird whose body is `kind` caws as it goes up with others (the corvids).
pub fn caws(kind: Option<&str>) -> bool {
    matches!(
        kind,
        Some("rook" | "crow" | "carrion_crow" | "hooded_crow" | "jackdaw" | "raven" | "magpie")
    )
}

/// One harsh nasal caw, synthesized: a rasp of pulses through the beak's resonances.
fn caw(f: &mut Foley, rng: &mut Noise, at: f32) {
    let fs = f.fs;
    let len = rng.range(0.22, 0.36);
    let rate = rng.range(150.0, 220.0);
    f.squeal(
        at,
        (len * rate) as u32,
        rate,
        0.05,
        modes(
            fs,
            rng.range(1_050.0, 1_400.0),
            &[(1.0, 0.02, 1.0), (1.9, 0.015, 0.6), (2.8, 0.01, 0.3)],
        ),
    );
}

/// A corvid flock of `n` put up: a few of them cawing once to three times each over the first
/// seconds, overlapping.
pub(crate) fn caw_sound(
    fs: f32,
    n: usize,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4341_5753));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x524f_4f4b),
    };
    for _ in 0..n.clamp(2, MOST_CALLERS) {
        let mut at = rng.range(0.15, 1.4);
        for _ in 0..rng.range(1.0, 3.99) as usize {
            let rms = rng.range(0.035, 0.055);
            if !rec.take(&mut f, "bird_crow", at, rms, 0.9) {
                caw(&mut f, &mut rng, at);
            }
            at += rng.range(0.45, 0.85);
        }
    }
    f.last(4.5);
    f
}

/// Recorded takes: `flush_game` (a pheasant or grouse bursting up), `duck_takeoff` (ducks
/// running off the water), `flock_takeoff` (a flock of small birds going up), `big_wings`
/// (heavy wing beats close), `pigeon_pass` (a pigeon's beats flying past), `water_landing` (a
/// bird skidding down onto water).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/wings.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/wings.json: {e}");
                Vec::new()
            })
    })
}

/// What a bird's wings sound like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Wing {
    /// Small flocking birds: a flurry.
    Small,
    /// Crow, gull, pigeon-sized: clapping and feather whistle.
    Clapper,
    /// A dabbling duck: whistling wings, and running off the water.
    Duck,
    /// Grouse, pheasant, partridge: an explosive whirr.
    Game,
    /// Heron, eagle, vulture, swan: slow heavy beats.
    Big,
}

impl Wing {
    /// The wings of a bird whose body is `kind` (`None`: a small flocking bird). Owls fly in
    /// silence.
    pub fn of(kind: Option<&str>) -> Option<Self> {
        Some(match kind {
            None => Wing::Small,
            Some(k) => match k {
                "owl" | "barn_owl" => return None,
                "starling" | "sparrow" | "finch" | "swallow" | "bird" | "songbird" | "tit" => {
                    Wing::Small
                }
                "mallard" | "duck" | "teal" | "wigeon" => Wing::Duck,
                "grouse" | "pheasant" | "partridge" | "ptarmigan" | "quail" => Wing::Game,
                "heron" | "eagle" | "vulture" | "swan" | "goose" | "crane" | "stork"
                | "buzzard" => Wing::Big,
                _ => Wing::Clapper,
            },
        })
    }

    /// Heard going up within this, m.
    pub fn reach(self) -> f32 {
        match self {
            Wing::Small => 30.0,
            Wing::Clapper => 40.0,
            Wing::Duck => 50.0,
            Wing::Game => 60.0,
            Wing::Big => 45.0,
        }
    }

    /// Its beats in flight heard within this, m (0: not heard).
    pub fn beats_reach(self) -> f32 {
        match self {
            Wing::Small | Wing::Game => 0.0,
            Wing::Clapper => 10.0,
            Wing::Duck => 18.0,
            Wing::Big => 28.0,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Wing::Small => "small",
            Wing::Clapper => "clapper",
            Wing::Duck => "duck",
            Wing::Game => "game",
            Wing::Big => "big",
        }
    }
}

/// One moment of wings heard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Flight {
    /// Going up: how many together, off the water.
    Up { wing: Wing, n: usize, water: bool },
    /// A downstroke of a big bird, or a stretch of a smaller one's beats.
    Beat(Wing),
    /// Coming down, onto water.
    Down { wing: Wing, water: bool },
}

impl Flight {
    fn cue(self) -> String {
        match self {
            Flight::Up { wing, .. } => format!("wings.up.{}", wing.name()),
            Flight::Beat(w) => format!("wings.beat.{}", w.name()),
            Flight::Down { wing, .. } => format!("wings.down.{}", wing.name()),
        }
    }
}

/// One wing beat: a whump of air (`low` Hz and below) and the feathers' hiss.
fn beat(f: &mut Foley, rng: &mut Noise, at: f32, len: f32, low: f32, amp: f32) {
    let fs = f.fs;
    f.burst(at, len, Biquad::lowpass(fs, low, 0.7), amp, len * 0.35);
    let s = f.burst(
        at + len * 0.1,
        len * 0.8,
        Biquad::bandpass(fs, rng.range(1_800.0, 3_200.0), 0.8),
        amp * 0.25,
        len * 0.3,
    );
    s.grains = 0.4;
}

/// A clap of wings meeting over the back (a pigeon or crow going up).
fn clap(f: &mut Foley, rng: &mut Noise, at: f32, amp: f32) {
    let fs = f.fs;
    f.burst(
        at,
        0.025,
        Biquad::bandpass(fs, rng.range(900.0, 1_500.0), 0.9),
        amp,
        0.002,
    );
}

/// Water thrown up: a slap and a spray.
fn splash(f: &mut Foley, rng: &mut Noise, at: f32, size: f32) {
    let fs = f.fs;
    f.burst(
        at,
        0.05,
        Biquad::lowpass(fs, 600.0, 0.8),
        0.15 * size,
        0.003,
    );
    let s = f.burst(
        at + 0.01,
        rng.range(0.15, 0.3),
        Biquad::bandpass(fs, rng.range(1_800.0, 3_000.0), 0.6),
        0.06 * size,
        0.01,
    );
    s.grains = 0.7;
}

/// One moment of wings, and how long it lasts (s).
pub(crate) fn flight_sound(
    fs: f32,
    flight: Flight,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> (Foley, f32) {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5749_4e47));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4645_4154),
    };
    let len = match flight {
        Flight::Up { wing, n, water } => {
            let more = (n.max(1) as f32).sqrt().min(4.0);
            match wing {
                Wing::Small => {
                    if !rec.take(&mut f, "flock_takeoff", 0.0, 0.02 * more, 1.6) {
                        for _ in 0..(3 * n).clamp(4, 40) {
                            let t0 = rng.range(0.0, 0.5);
                            let hz = rng.range(14.0, 20.0);
                            for k in 0..rng.range(4.0, 9.0) as usize {
                                beat(&mut f, &mut rng, t0 + k as f32 / hz, 0.03, 900.0, 0.035);
                            }
                        }
                    }
                    1.6
                }
                Wing::Clapper => {
                    if !rec.take(&mut f, "pigeon_flush", 0.0, 0.03 * more, 2.0) {
                        for b in 0..n.clamp(1, 12) {
                            let t0 = b as f32 * rng.range(0.03, 0.12);
                            for k in 0..4 {
                                let at = t0 + k as f32 * rng.range(0.11, 0.14);
                                clap(&mut f, &mut rng, at, 0.12);
                                beat(&mut f, &mut rng, at + 0.03, 0.07, 500.0, 0.05);
                            }
                        }
                    }
                    2.0
                }
                Wing::Duck => {
                    let took = water && rec.take(&mut f, "duck_takeoff", 0.0, 0.04 * more, 2.5);
                    if !took {
                        if water {
                            // Running off the water, the feet slapping.
                            for k in 0..8 {
                                splash(&mut f, &mut rng, k as f32 * 0.09, 0.5 + k as f32 * 0.05);
                            }
                        }
                        // Whistling wings away.
                        let s = f.burst(
                            0.2,
                            1.6,
                            Biquad::bandpass(fs, rng.range(2_400.0, 3_200.0), 4.0),
                            0.04 * more,
                            0.2,
                        );
                        s.wobble = rng.range(7.0, 10.0);
                    }
                    2.5
                }
                Wing::Game => {
                    if !rec.take(&mut f, "flush_game", 0.0, 0.07, 1.5) {
                        // A whirr: fast stiff beats, loudest at the start.
                        let mut t = 0.0;
                        let mut a = 0.18;
                        while t < 1.0 {
                            beat(&mut f, &mut rng, t, 0.035, 700.0, a);
                            t += 1.0 / rng.range(18.0, 22.0);
                            a *= 0.96;
                        }
                    }
                    1.5
                }
                Wing::Big => {
                    if water {
                        for k in 0..3 {
                            splash(&mut f, &mut rng, k as f32 * 0.35, 0.8);
                        }
                    }
                    let mut t = 0.05;
                    for _ in 0..4 {
                        if !rec.take(&mut f, "big_wings", t, 0.09, 0.6)
                            && !rec.take(&mut f, "wing_flap", t, 0.09, 0.6)
                        {
                            beat(&mut f, &mut rng, t, 0.22, 260.0, 0.25);
                        }
                        t += rng.range(0.38, 0.48);
                    }
                    t + 0.4
                }
            }
        }
        Flight::Beat(wing) => match wing {
            Wing::Big => {
                if !rec.take(&mut f, "big_wings", 0.0, 0.035, 0.5)
                    && !rec.take(&mut f, "wing_flap", 0.0, 0.035, 0.5)
                {
                    beat(&mut f, &mut rng, 0.0, 0.2, 240.0, 0.15);
                }
                0.5
            }
            Wing::Duck => {
                let s = f.burst(
                    0.0,
                    STRETCH_S as f32,
                    Biquad::bandpass(fs, rng.range(2_600.0, 3_400.0), 5.0),
                    0.035,
                    0.2,
                );
                s.wobble = rng.range(8.0, 10.0);
                STRETCH_S as f32
            }
            _ => {
                if rec.take(&mut f, "pigeon_pass", 0.0, 0.03, STRETCH_S as f32) {
                    return {
                        f.last(STRETCH_S as f32 + 0.1);
                        (f, STRETCH_S as f32)
                    };
                }
                let hz = rng.range(4.0, 5.5);
                let mut t = 0.0;
                while t < STRETCH_S as f32 - 0.1 {
                    beat(&mut f, &mut rng, t, 0.09, 400.0, 0.03);
                    t += 1.0 / hz;
                }
                STRETCH_S as f32
            }
        },
        Flight::Down { wing, water } => {
            // A few braking beats ...
            let (n, low, amp, gap) = match wing {
                Wing::Big => (3, 260.0, 0.2, 0.3),
                Wing::Small => (3, 900.0, 0.02, 0.06),
                _ => (4, 500.0, 0.06, 0.1),
            };
            for k in 0..n {
                beat(&mut f, &mut rng, k as f32 * gap, gap * 0.7, low, amp);
            }
            let end = n as f32 * gap;
            // ... and a skid onto the water.
            if water && !rec.take(&mut f, "water_landing", end - 0.1, 0.05, 1.5) {
                let s = f.burst(end, 0.6, Biquad::bandpass(fs, 1_400.0, 0.7), 0.05, 0.03);
                s.grains = 0.8;
                splash(&mut f, &mut rng, end + 0.5, 0.6);
            }
            end + if water { 1.4 } else { 0.2 }
        }
    };
    f.last(len + 0.1);
    (f, len)
}

/// A bird as it was last frame.
#[derive(Default)]
struct Was {
    flying: bool,
    swimming: bool,
    flap: f32,
    stretch_at: f64,
}

/// Birds going up, waiting a moment for the rest of their flock.
struct Rising {
    wing: Wing,
    at: DVec3,
    since: f64,
    n: usize,
    water: bool,
    /// Corvids, cawing as they go.
    cawing: bool,
}

/// The birds heard.
#[derive(Resource, Default)]
pub struct Wings {
    was: HashMap<Entity, Was>,
    rising: Vec<Rising>,
    /// Flocks heard going up lately: (wing, where, until).
    gone_up: Vec<(Wing, DVec3, f64)>,
    played: u64,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn wing_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    env: Env,
    birds: Query<(
        Entity,
        &AnimationParams,
        &GlobalTransform,
        Option<&BodyRequest>,
    )>,
    mut state: ResMut<Wings>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !audio.is_running() || !settings.animals || !settings.wings {
        state.was.clear();
        state.rising.clear();
        return;
    }
    let now = time.elapsed_secs_f64();
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let st = &mut *state;
    let on_water = |p: DVec3| {
        env.water(p + DVec3::Y * 0.5)
            .is_some_and(|w| w.depth > 0.05 && (w.surface_height - p.y).abs() < 0.6)
    };

    let mut moments: Vec<(DVec3, Flight)> = Vec::new();
    let mut flying: Vec<(f64, Entity, Wing, DVec3)> = Vec::new();
    for (e, p, t, body) in &birds {
        // Wildlife birds are told by their `fly` param.
        if !p.values.contains_key("fly") {
            continue;
        }
        let Some(wing) = Wing::of(body.map(|b| b.kind.as_str())) else {
            continue;
        };
        let at = t.translation();
        let fly = p.get("fly") > 0.5;
        let swim = p.get("swim") > 0.5;
        let flap = p.get("flap");
        let gliding = p.get("glide") > 0.5;
        let fresh = !st.was.contains_key(&e);
        let was = st.was.entry(e).or_default();
        if !fresh {
            if fly && !was.flying {
                let water = was.swimming || on_water(at);
                if let Some(r) = st
                    .rising
                    .iter_mut()
                    .find(|r| r.wing == wing && r.at.distance(at) < FLOCK_M)
                {
                    r.n += 1;
                    r.water |= water;
                    r.cawing |= caws(body.map(|b| b.kind.as_str()));
                } else if !st
                    .gone_up
                    .iter()
                    .any(|(w, p, until)| *w == wing && p.distance(at) < FLOCK_M && now < *until)
                {
                    st.rising.push(Rising {
                        wing,
                        at,
                        since: now,
                        n: 1,
                        water,
                        cawing: caws(body.map(|b| b.kind.as_str())),
                    });
                }
            } else if !fly && was.flying {
                let water = swim || on_water(at);
                if at.distance(ears) < f64::from(wing.beats_reach().max(12.0)) {
                    moments.push((at, Flight::Down { wing, water }));
                }
            } else if fly && !gliding && wing.beats_reach() > 0.0 {
                let d = at.distance(ears);
                if d < f64::from(wing.beats_reach()) {
                    flying.push((d, e, wing, at));
                }
            }
        }
        was.flying = fly;
        was.swimming = swim;
        let wrapped = flap < was.flap;
        was.flap = flap;
        // A big bird's downstroke is heard each beat; a smaller one's beats in stretches.
        if let Some(f) = flying.last_mut().filter(|f| f.1 == e) {
            let beat_now = match wing {
                Wing::Big => wrapped,
                _ => now >= was.stretch_at,
            };
            if beat_now {
                was.stretch_at = now + STRETCH_S;
            } else {
                f.0 = f64::INFINITY;
            }
        }
    }
    st.was.retain(|e, _| birds.contains(*e));
    flying.retain(|f| f.0.is_finite());
    flying.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, _, wing, at) in flying.into_iter().take(MAX_FLYING) {
        moments.push((at, Flight::Beat(wing)));
    }
    // Flocks heard once the rest have gone up with them.
    st.gone_up.retain(|g| now < g.2);
    let mut cawing: Vec<(DVec3, usize)> = Vec::new();
    let mut i = 0;
    while i < st.rising.len() {
        let wait_for = match st.rising[i].wing {
            Wing::Game | Wing::Big => 0.0,
            _ => FLOCK_S,
        };
        if now - st.rising[i].since >= wait_for {
            let r = st.rising.swap_remove(i);
            st.gone_up.push((r.wing, r.at, now + STRAGGLE_S));
            if r.cawing && r.n >= 2 && r.at.distance(ears) < f64::from(CAW_M) {
                cawing.push((r.at, r.n));
            }
            if r.at.distance(ears) < f64::from(r.wing.reach()) {
                moments.push((
                    r.at,
                    Flight::Up {
                        wing: r.wing,
                        n: r.n,
                        water: r.water,
                    },
                ));
            }
        } else {
            i += 1;
        }
    }

    for (at, n) in cawing {
        st.played += 1;
        let seed = 0x4341_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let f = caw_sound(fs, n, seed, &mut recordings, wait);
        let at = at + DVec3::Y * 2.0;
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(at).range(3.0, CAW_M).reverb(0.2).outdoors(),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: "wings.cawing".into(),
                loudness: 0.15,
            });
        }
    }
    for (at, flight) in moments {
        st.played += 1;
        let seed = 0x5749_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let (f, _) = flight_sound(fs, flight, seed, &mut recordings, wait);
        let (reach, db) = match flight {
            Flight::Up { wing, n, .. } => (wing.reach(), 2.0 + 3.0 * (n.max(1) as f32).log10()),
            Flight::Beat(w) => (w.beats_reach(), -2.0),
            Flight::Down { wing, .. } => (wing.reach() * 0.6, 0.0),
        };
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(at)
                .range(1.5, reach)
                .gain_db(db)
                .reverb(0.15)
                .outdoors(),
        );
        if !id.is_none() && !matches!(flight, Flight::Beat(_)) {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: flight.cue(),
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
    fn wings_are_told_by_the_bird() {
        assert_eq!(Wing::of(None), Some(Wing::Small));
        assert_eq!(Wing::of(Some("heron")), Some(Wing::Big));
        assert_eq!(Wing::of(Some("eagle")), Some(Wing::Big));
        assert_eq!(Wing::of(Some("mallard")), Some(Wing::Duck));
        assert_eq!(Wing::of(Some("grouse")), Some(Wing::Game));
        assert_eq!(Wing::of(Some("rook")), Some(Wing::Clapper));
        assert_eq!(Wing::of(Some("gull")), Some(Wing::Clapper));
        assert_eq!(Wing::of(Some("owl")), None);
        assert!(caws(Some("rook")) && caws(Some("jackdaw")));
        assert!(!caws(Some("gull")) && !caws(None) && !caws(Some("pigeon")));
    }

    #[test]
    fn a_rook_flock_put_up_caws_without_clipping() {
        let mut rec = Recordings::default();
        let mut f = caw_sound(FS, 5, 3, &mut rec, false);
        let mut buf = vec![0.0f32; (4.5 * FS) as usize];
        let n = f.fill(&mut buf);
        let peak = buf[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.01 && peak < 0.99, "{peak}");
    }

    #[test]
    fn every_moment_is_heard_none_clip_and_a_big_flock_is_louder() {
        let mut rec = Recordings::default();
        let mut run = |fl: Flight| {
            let (mut f, _) = flight_sound(FS, fl, 9, &mut rec, false);
            let mut buf = vec![0.0f32; (4.0 * FS) as usize];
            let n = f.fill(&mut buf);
            let peak = buf[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.005 && peak < 0.99, "{fl:?} {peak}");
            buf[..n].iter().map(|v| v * v).sum::<f32>()
        };
        for wing in [
            Wing::Small,
            Wing::Clapper,
            Wing::Duck,
            Wing::Game,
            Wing::Big,
        ] {
            run(Flight::Up {
                wing,
                n: 3,
                water: true,
            });
            run(Flight::Down { wing, water: true });
            run(Flight::Down { wing, water: false });
        }
        for wing in [Wing::Clapper, Wing::Duck, Wing::Big] {
            run(Flight::Beat(wing));
        }
        let one = run(Flight::Up {
            wing: Wing::Small,
            n: 1,
            water: false,
        });
        let many = run(Flight::Up {
            wing: Wing::Small,
            n: 20,
            water: false,
        });
        assert!(many > one);
    }
}
