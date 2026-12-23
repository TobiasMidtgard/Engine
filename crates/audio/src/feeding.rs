//! Wild birds feeding (NPC AI's wildlife birds, param `peck`): heard close by, each kind its
//! own way.
//!
//! * **Pecking** (`peck` held on the ground): small birds peck in quick little runs of two to
//!   five ticks, now and then cracking a seed or flicking the grass aside; crows, rooks, gulls
//!   and pigeons jab slower and heavier, tossing the litter about.
//! * **Dabbling** (`peck` held afloat: a mallard upending to feed): the head dipped in with a
//!   plop, the bill sifting the surface in fast wet chatters, and the head brought up with a
//!   shake and a few drips.
//! * **A heron's strike** (`peck` coming on in a heron standing in the shallows): the neck
//!   shot out, the bill stabbing into the water, drips off it, and now and then the catch
//!   gulped down; on dry ground a jab into the grass.
//!
//! Which bird it is: its body's kind (`BodyRequest`), as its wings (`wings.rs`). From
//! recordings where the takes are in (`assets/audio/feeding.json`: `duck_dabble` and
//! `water_stab`, and `bucket_hollow` for the bucket chain's empties), synthesized otherwise
//! (the pecks always: no recording of them clean enough was found).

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
use crate::wings::Wing;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Recorded takes: `duck_dabble` (ducks feeding close, bills clattering), `water_stab` (a
/// quick stab into water), `bucket_hollow` (an empty bucket knocked).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/feeding.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/feeding.json: {e}");
                Vec::new()
            })
    })
}

/// Feeding birds heard at once, the nearest (a heron's strike always).
pub const MOST_FEEDING: usize = 6;

/// How a bird feeds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feeder {
    /// A small bird pecking: quick light ticks.
    Small,
    /// Crow, rook, gull, pigeon, grouse: slower heavy jabs.
    Jabber,
    /// A duck afloat, dabbling.
    Dabbler,
    /// A heron (or crane, stork) striking.
    Striker,
}

impl Feeder {
    /// How a bird of this body feeds, afloat or not (`None`: it doesn't, here).
    pub fn of(kind: Option<&str>, afloat: bool) -> Option<Self> {
        let wing = Wing::of(kind)?;
        let k = kind.unwrap_or("");
        Some(match (wing, afloat) {
            (Wing::Duck, true) => Feeder::Dabbler,
            (_, true) => return None,
            (Wing::Small, false) => Feeder::Small,
            (Wing::Big, false) if matches!(k, "heron" | "crane" | "stork") => Feeder::Striker,
            (Wing::Big, false) => return None,
            _ => Feeder::Jabber,
        })
    }

    /// Heard within, m.
    pub fn reach(self) -> f64 {
        match self {
            Feeder::Small => 11.0,
            Feeder::Jabber => 16.0,
            Feeder::Dabbler => 24.0,
            Feeder::Striker => 30.0,
        }
    }

    fn gain_db(self) -> f32 {
        match self {
            Feeder::Small => 4.0,
            Feeder::Jabber => 5.0,
            Feeder::Dabbler => 7.0,
            Feeder::Striker => 8.0,
        }
    }

    /// Seconds to the next run of pecks (or chatter) while feeding.
    fn gap(self, rng: &mut Noise) -> f64 {
        f64::from(match self {
            Feeder::Small => rng.range(0.5, 1.7),
            Feeder::Jabber => rng.range(1.2, 3.0),
            Feeder::Dabbler => rng.range(0.7, 1.4),
            Feeder::Striker => 1.0e6,
        })
    }
}

/// One moment of feeding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feed {
    /// A run of pecks (small) or jabs.
    Pecks(Feeder),
    /// A duck's head dipped in.
    Dip,
    /// The bill sifting the surface.
    Sift,
    /// A duck's head brought up and shaken.
    Up,
    /// A heron's strike: into water or not.
    Strike { water: bool },
}

impl Feed {
    pub fn cue(self) -> &'static str {
        match self {
            Feed::Pecks(Feeder::Small) => "feeding.peck",
            Feed::Pecks(_) => "feeding.jab",
            Feed::Dip => "feeding.dip",
            Feed::Sift => "feeding.sift",
            Feed::Up => "feeding.up",
            Feed::Strike { .. } => "feeding.strike",
        }
    }
}

/// A wet plop: a short low bloop rising, and the spray.
fn plop(f: &mut Foley, rng: &mut Noise, at: f32, amp: f32) {
    let fs = f.fs;
    let b = f.burst(at, 0.07, Biquad::lowpass(fs, 900.0, 0.8), amp, 0.004);
    b.glide = Some((rng.range(260.0, 360.0), rng.range(700.0, 950.0), 3.0));
    let s = f.burst(
        at + 0.005,
        0.12,
        Biquad::highpass(fs, 2_400.0, 0.7),
        amp * 0.4,
        0.003,
    );
    s.grains = 0.85;
}

/// Drips off a bill: little plinks on the water.
fn drips(f: &mut Foley, rng: &mut Noise, at: f32, n: usize, amp: f32) {
    let fs = f.fs;
    let mut t = at;
    for _ in 0..n {
        let hz = rng.range(1_400.0, 2_600.0);
        f.strike(
            t,
            0.0006,
            amp,
            modes(fs, hz, &[(1.0, 0.018, 1.0), (1.9, 0.01, 0.3)]),
        );
        t += rng.range(0.07, 0.2);
    }
}

/// Grass or litter flicked aside.
fn flick(f: &mut Foley, rng: &mut Noise, at: f32, len: f32, amp: f32) {
    let fs = f.fs;
    let r = f.burst(
        at,
        len,
        Biquad::bandpass(fs, rng.range(2_600.0, 4_200.0), 0.9),
        amp,
        len * 0.3,
    );
    r.grains = 0.8;
}

/// One moment's sound.
pub(crate) fn feed_sound(
    fs: f32,
    what: Feed,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4645_4544));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5045_434b),
    };
    match what {
        Feed::Pecks(Feeder::Small) => {
            let n = 2 + (rng.range(0.0, 3.99) as usize);
            let mut t = 0.0;
            let hz = rng.range(2_800.0, 4_200.0);
            for _ in 0..n {
                let c = f.burst(t, 0.006, Biquad::bandpass(fs, hz, 1.6), 0.1, 0.0004);
                c.grains = 0.2;
                f.strike(
                    t,
                    0.0003,
                    0.03,
                    modes(fs, rng.range(700.0, 1_000.0), &[(1.0, 0.012, 1.0)]),
                );
                t += rng.range(0.1, 0.19);
            }
            if rng.chance(0.35) {
                // A seed cracked in the bill.
                f.strike(
                    t,
                    0.0002,
                    0.05,
                    modes(
                        fs,
                        rng.range(3_800.0, 5_200.0),
                        &[(1.0, 0.004, 1.0), (1.6, 0.003, 0.5)],
                    ),
                );
                t += 0.05;
            } else if rng.chance(0.4) {
                flick(&mut f, &mut rng, t, 0.06, 0.03);
            }
            f.last(t + 0.15);
        }
        Feed::Pecks(_) => {
            let n = 1 + (rng.range(0.0, 2.99) as usize);
            let mut t = 0.0;
            for _ in 0..n {
                f.strike(
                    t,
                    0.0008,
                    0.18,
                    modes(
                        fs,
                        rng.range(260.0, 420.0),
                        &[(1.0, 0.025, 1.0), (2.4, 0.012, 0.4)],
                    ),
                );
                let c = f.burst(t, 0.012, Biquad::bandpass(fs, 1_900.0, 1.0), 0.08, 0.001);
                c.grains = 0.4;
                flick(&mut f, &mut rng, t + 0.01, 0.09, 0.03);
                t += rng.range(0.24, 0.42);
            }
            if rng.chance(0.4) {
                // Litter tossed aside with a flick of the head.
                flick(&mut f, &mut rng, t, 0.18, 0.05);
                t += 0.18;
            }
            f.last(t + 0.2);
        }
        Feed::Dip => {
            plop(&mut f, &mut rng, 0.0, 0.16);
            // The tail-up wriggle: water lapping round the body.
            let l = f.burst(0.1, 0.35, Biquad::bandpass(fs, 700.0, 0.8), 0.05, 0.1);
            l.grains = 0.6;
            f.last(0.6);
        }
        Feed::Sift if rec.take_in(takes(), &mut f, "duck_dabble", 0.0, 0.03, 1.1) => {
            f.last(1.1);
        }
        Feed::Sift => {
            // The bill sifting the surface: fast wet chatter.
            let rate = rng.range(13.0, 20.0);
            let len = rng.range(0.4, 0.9);
            let n = (len * rate) as usize;
            let hz = rng.range(1_100.0, 1_800.0);
            for k in 0..n {
                let t = k as f32 / rate + rng.range(0.0, 0.012);
                let s = f.burst(
                    t,
                    0.022,
                    Biquad::bandpass(fs, hz * rng.range(0.85, 1.2), 2.2),
                    0.07 * rng.range(0.5, 1.0),
                    0.002,
                );
                s.grains = 0.55;
            }
            f.last(len + 0.1);
        }
        Feed::Up => {
            // Head up and shaken: two flicks of spray, then drips.
            for at in [0.0, 0.11] {
                let s = f.burst(at, 0.09, Biquad::highpass(fs, 2_000.0, 0.7), 0.06, 0.004);
                s.grains = 0.9;
            }
            let n = 2 + (rng.range(0.0, 2.99) as usize);
            drips(&mut f, &mut rng, 0.25, n, 0.03);
            f.last(1.0);
        }
        Feed::Strike { water } => {
            // The neck shot out.
            let w = f.burst(0.0, 0.12, Biquad::bandpass(fs, 800.0, 1.1), 0.05, 0.05);
            w.glide = Some((500.0, 1_300.0, 1.1));
            if water {
                if !rec.take_in(takes(), &mut f, "water_stab", 0.1, 0.2, 0.7) {
                    let s = f.burst(0.12, 0.05, Biquad::highpass(fs, 1_500.0, 0.7), 0.2, 0.001);
                    s.grains = 0.7;
                    plop(&mut f, &mut rng, 0.12, 0.2);
                }
                let n = 2 + (rng.range(0.0, 2.99) as usize);
                drips(&mut f, &mut rng, 0.45, n, 0.035);
            } else {
                f.strike(
                    0.12,
                    0.001,
                    0.2,
                    modes(fs, 240.0, &[(1.0, 0.03, 1.0), (2.2, 0.015, 0.3)]),
                );
                flick(&mut f, &mut rng, 0.12, 0.12, 0.05);
            }
            let mut end = 1.1;
            if rng.chance(0.45) {
                // The catch gulped down.
                for at in [0.95, 1.2] {
                    let g = f.burst(at, 0.09, Biquad::lowpass(fs, 500.0, 1.2), 0.08, 0.02);
                    g.glide = Some((420.0, 180.0, 2.0));
                }
                end = 1.5;
            }
            f.last(end);
        }
    }
    f
}

/// Each bird's feeding last frame, and when its next run is due.
#[derive(Resource, Default)]
pub struct Feeding {
    was: HashMap<Entity, bool>,
    next: HashMap<Entity, f64>,
    rng: Option<Noise>,
    played: u64,
}

/// Wild birds feeding heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn feeding_sounds(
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
    mut state: ResMut<Feeding>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !audio.is_running() || !settings.animals || !settings.feeding {
        state.was.clear();
        state.next.clear();
        return;
    }
    let now = time.elapsed_secs_f64();
    let ears = audio.listener_position();
    let st = &mut *state;
    let rng = st
        .rng
        .get_or_insert_with(|| Noise::new(0x4645_4544_494e_4701));
    let in_water = |p: DVec3| {
        env.water(p + DVec3::Y * 0.5)
            .is_some_and(|w| w.depth > 0.03 && w.surface_height > p.y - 0.05)
    };
    let mut moments: Vec<(f64, Entity, Feed, DVec3, Feeder)> = Vec::new();
    let mut seen: std::collections::HashSet<Entity> = Default::default();
    for (e, p, t, body) in &birds {
        if !p.values.contains_key("fly") || !p.values.contains_key("peck") {
            continue;
        }
        seen.insert(e);
        let peck = p.get("peck") > 0.5 && p.get("fly") <= 0.5;
        let was = st.was.insert(e, peck).unwrap_or(false);
        let afloat = p.get("swim") > 0.5;
        let Some(who) = Feeder::of(body.map(|b| b.kind.as_str()), afloat) else {
            continue;
        };
        let at = t.translation();
        let d = at.distance(ears);
        if d > who.reach() {
            st.next.remove(&e);
            continue;
        }
        match who {
            Feeder::Striker => {
                if peck && !was {
                    let water = in_water(at);
                    moments.push((0.0, e, Feed::Strike { water }, at, who));
                }
            }
            Feeder::Dabbler => {
                if peck && !was {
                    moments.push((d, e, Feed::Dip, at, who));
                    st.next.insert(e, now + 0.35);
                } else if !peck && was {
                    moments.push((d, e, Feed::Up, at, who));
                    st.next.remove(&e);
                } else if peck && st.next.get(&e).is_some_and(|n| now >= *n) {
                    moments.push((d, e, Feed::Sift, at, who));
                    st.next.insert(e, now + who.gap(rng));
                }
            }
            Feeder::Small | Feeder::Jabber => {
                if !peck {
                    st.next.remove(&e);
                    continue;
                }
                // Each starts at its own moment, not all together.
                let next = *st
                    .next
                    .entry(e)
                    .or_insert_with(|| now + f64::from(rng.range(0.0, 1.0)) * who.gap(rng));
                if now >= next {
                    moments.push((d, e, Feed::Pecks(who), at, who));
                    st.next.insert(e, now + who.gap(rng));
                }
            }
        }
    }
    st.was.retain(|e, _| seen.contains(e));
    st.next.retain(|e, _| seen.contains(e));
    // The nearest few (a strike always: it sorts first).
    moments.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut heard = 0;
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (_, e, what, at, who) in moments {
        if !matches!(what, Feed::Strike { .. }) {
            heard += 1;
            if heard > MOST_FEEDING {
                continue;
            }
        }
        st.played += 1;
        let seed = 0x4645_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let p = at + DVec3::Y * 0.1;
        let id = audio.play_boxed(
            Box::new(feed_sound(fs, what, seed, &mut recordings, wait)),
            PlayOptions::at(p)
                .range(1.0, who.reach() as f32)
                .gain_db(who.gain_db())
                .follow(e),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: what.cue().into(),
                loudness: 0.02,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_bird_feeds_its_own_way() {
        assert_eq!(Feeder::of(None, false), Some(Feeder::Small));
        assert_eq!(Feeder::of(Some("rook"), false), Some(Feeder::Jabber));
        assert_eq!(Feeder::of(Some("mallard"), true), Some(Feeder::Dabbler));
        assert_eq!(Feeder::of(Some("mallard"), false), Some(Feeder::Jabber));
        assert_eq!(Feeder::of(Some("heron"), false), Some(Feeder::Striker));
        assert_eq!(Feeder::of(Some("eagle"), false), None);
        assert_eq!(Feeder::of(Some("owl"), false), None);
        assert_eq!(Feeder::of(Some("gull"), true), None);
    }

    #[test]
    fn every_feeding_sound_is_heard_and_ends() {
        for what in [
            Feed::Pecks(Feeder::Small),
            Feed::Pecks(Feeder::Jabber),
            Feed::Dip,
            Feed::Sift,
            Feed::Up,
            Feed::Strike { water: true },
            Feed::Strike { water: false },
        ] {
            let mut r = Recordings::default();
            let mut f = feed_sound(48_000.0, what, 7, &mut r, false);
            let mut out = vec![0.0f32; 48_000 * 2];
            let n = crate::Sound::fill(&mut f, &mut out);
            let peak = out[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(n > 0 && n < out.len(), "{what:?} ends");
            assert!(peak > 0.005 && peak < 1.0, "{what:?} peak {peak}");
        }
    }
}
