//! Lying down flat and crawling on the belly (Animation's prone: the graph parameter `proned`,
//! 0 standing, 1 flat on the floor), and burrowing into hay (the RPG's hiding places: a heap
//! named for its hay, the `found_hiding` story).
//!
//! * **Down** (`proned` starting up from 0): one knee and the other onto the ground, the
//!   hands, and the chest let down with a breath out. **Up** (starting down from 1): the
//!   hands pushing, a knee, up onto the feet and the clothes brushed off.
//! * **Crawling** (flat and moving): each pull on a forearm (every [`PULL_M`] of the way) the
//!   elbow planted with a soft thud and the body dragged over the ground, the clothes
//!   scraping; in hay (within [`HAY_M`] of something named for its hay) the straw crunching
//!   and rustling over the back instead.
//! * **Found in the hay** (`found_hiding`, item `hay`): a hand thrust into the heap, the straw
//!   thrown aside, the one hiding hauled out of it.
//!
//! Heard close ([`CRAWL_M`]): a crawl is meant to be quiet.

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Heard within this, m.
pub const CRAWL_M: f64 = 14.0;
/// One pull of the low crawl carries the body this far (Animation's `PRONE_CRAWL_SPEED` 0.45 m/s
/// × its 1.6 s cycle / 2), m.
pub const PULL_M: f64 = 0.36;
/// Crawling in hay within this of a heap named for it, m.
pub const HAY_M: f64 = 2.6;
/// `proned` past this going up is going down; flat from this (below it again, getting up).
const LYING_FROM: f32 = 0.02;
const FLAT_FROM: f32 = 0.98;
/// Going down flat or getting up (Animation's `PRONE_SECS`), s.
pub const DOWN_S: f32 = 1.3;

/// One moment of a crawl.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Crawl {
    /// Down onto the belly; in hay.
    Down { hay: bool },
    /// Up off it.
    Up { hay: bool },
    /// A pull on a forearm.
    Pull { hay: bool },
    /// Found in the hay and hauled out.
    FoundInHay,
}

impl Crawl {
    pub fn cue(self) -> &'static str {
        match self {
            Crawl::Down { .. } => "crawl.down",
            Crawl::Up { .. } => "crawl.up",
            Crawl::Pull { hay: false } => "crawl.pull",
            Crawl::Pull { hay: true } => "crawl.pull_hay",
            Crawl::FoundInHay => "crawl.found_in_hay",
        }
    }
}

/// Straw shoved about: a recorded take, else a crackling rustle.
pub(crate) fn straw(f: &mut Foley, rec: &mut Rec, rng: &mut Noise, at: f32, rms: f32, len: f32) {
    if !rec.take(f, "hay", at, rms, len) && !rec.take(f, "straw", at, rms, len) {
        let fs = f.fs;
        let s = f.burst(
            at,
            len,
            Biquad::bandpass(fs, rng.range(2_200.0, 3_400.0), 0.6),
            rms * 2.5,
            len * 0.2,
        );
        s.grains = 0.85;
    }
}

/// Clothes dragged over the ground: a recorded take, else a dry scrape.
fn drag(f: &mut Foley, rec: &mut Rec, rng: &mut Noise, at: f32, len: f32, amp: f32) {
    rec.take(f, "cloth", at, 0.012 * amp, len);
    if !rec.take(f, "grit", at + 0.05, 0.008 * amp, len) {
        let fs = f.fs;
        let s = f.burst(
            at,
            len,
            Biquad::bandpass(fs, rng.range(1_000.0, 1_600.0), 0.6),
            0.03 * amp,
            len * 0.3,
        );
        s.grains = 0.7;
    }
}

/// A knee, an elbow or the hands put down: a soft thud.
fn thud(f: &mut Foley, rng: &mut Noise, at: f32, amp: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.006,
        0.12 * amp,
        modes(fs, rng.range(90.0, 130.0), &[(1.0, 0.04, 1.0)]),
    );
    f.burst(at, 0.05, Biquad::lowpass(fs, 400.0, 0.7), 0.04 * amp, 0.004);
}

/// The sound of one moment, and how long it lasts (s).
pub(crate) fn crawl_sound(
    fs: f32,
    what: Crawl,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> (Foley, f32) {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4352_4157));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4c4f_5743),
    };
    let len = match what {
        Crawl::Down { hay } => {
            // One knee and the other, the hands, the chest let down.
            thud(&mut f, &mut rng, 0.25, 0.8);
            thud(&mut f, &mut rng, 0.45, 0.7);
            thud(&mut f, &mut rng, 0.7, 0.5);
            thud(&mut f, &mut rng, 0.78, 0.45);
            if hay {
                straw(&mut f, &mut rec, &mut rng, 0.2, 0.03, 1.2);
            } else {
                drag(&mut f, &mut rec, &mut rng, 0.9, 0.4, 0.8);
            }
            f.burst(1.05, 0.12, Biquad::lowpass(fs, 300.0, 0.7), 0.05, 0.01);
            let b = f.burst(1.1, 0.5, Biquad::bandpass(fs, 900.0, 0.6), 0.015, 0.1);
            b.grains = 0.3;
            DOWN_S + 0.5
        }
        Crawl::Up { hay } => {
            // The hands push, a knee, up onto the feet; the clothes brushed off.
            thud(&mut f, &mut rng, 0.15, 0.5);
            thud(&mut f, &mut rng, 0.55, 0.7);
            if hay {
                straw(&mut f, &mut rec, &mut rng, 0.0, 0.028, 1.0);
            }
            for k in 0..3 {
                let at = 1.15 + k as f32 * rng.range(0.14, 0.2);
                if !rec.take(&mut f, "cloth", at, 0.012, 0.2) {
                    let s = f.burst(at, 0.1, Biquad::bandpass(fs, 2_800.0, 0.8), 0.03, 0.01);
                    s.grains = 0.6;
                }
            }
            DOWN_S + 0.5
        }
        Crawl::Pull { hay } => {
            // The forearm planted, the body dragged over it.
            thud(&mut f, &mut rng, 0.0, 0.5);
            if hay {
                straw(&mut f, &mut rec, &mut rng, 0.02, 0.026, 0.7);
            } else {
                drag(&mut f, &mut rec, &mut rng, 0.05, 0.55, 0.7);
            }
            0.9
        }
        Crawl::FoundInHay => {
            // A hand thrust into the heap, the straw thrown aside, hauled out.
            straw(&mut f, &mut rec, &mut rng, 0.0, 0.04, 0.6);
            straw(&mut f, &mut rec, &mut rng, 0.45, 0.035, 1.0);
            rec.take(&mut f, "cloth", 0.5, 0.016, 0.4);
            thud(&mut f, &mut rng, 0.9, 0.7);
            thud(&mut f, &mut rng, 1.2, 0.6);
            2.0
        }
    };
    f.last(len);
    (f, len)
}

/// Those lying down or crawling: (who, `proned`, where last, way since the last pull).
#[derive(Resource, Default)]
pub struct Crawling {
    bodies: Vec<(Entity, f32, DVec3, f64)>,
    hay: Vec<Entity>,
    played: u64,
}

/// Crawls heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn crawl_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut stories: MessageReader<StoryEvent>,
    lying: Query<(Entity, &AnimationParams, &GlobalTransform)>,
    named: Query<(Entity, &Name), Added<Name>>,
    places: Query<&GlobalTransform>,
    mut state: ResMut<Crawling>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let st = &mut *state;
    for (e, n) in &named {
        let n = n.as_str();
        if n == "hay" || n.ends_with(" hay") || n.ends_with("hay heap") || n.ends_with("haystack") {
            st.hay.push(e);
        }
    }
    st.hay.retain(|e| places.contains(*e));
    let running = audio.is_running() && settings.stealthy;
    let ears = audio.listener_position();
    let hay_at = |p: DVec3| {
        st.hay.iter().any(|&h| {
            places
                .get(h)
                .is_ok_and(|t| t.translation().with_y(p.y).distance(p) < HAY_M)
        })
    };
    let mut moments: Vec<(Entity, DVec3, Crawl)> = Vec::new();
    for s in stories.read() {
        if s.kind == "found_hiding"
            && s.item == "hay"
            && let Some(e) = s.target
            && let Ok(t) = places.get(e)
        {
            moments.push((e, t.translation(), Crawl::FoundInHay));
        }
    }
    let mut bodies: Vec<(Entity, f32, DVec3, f64)> = Vec::new();
    for (e, p, t) in &lying {
        let proned = p.get("proned");
        let at = t.translation();
        let was = st.bodies.iter().find(|b| b.0 == e).copied();
        if proned <= 0.0 && was.is_none_or(|w| w.1 <= 0.0) {
            continue;
        }
        let mut way = was.map_or(0.0, |w| w.3);
        // First seen part way down: from standing.
        let (_, before, last, _) = was.unwrap_or((e, 0.0, at, 0.0));
        let hay = hay_at(at);
        // Going down from the first of it, getting up from the first of that.
        if before <= LYING_FROM && proned > LYING_FROM {
            moments.push((e, at, Crawl::Down { hay }));
            way = 0.0;
        } else if before >= FLAT_FROM && proned < FLAT_FROM {
            moments.push((e, at, Crawl::Up { hay }));
        } else if proned >= FLAT_FROM {
            let step = at.with_y(0.0).distance(last.with_y(0.0));
            // A jump in place (put there by the game) is not crawled.
            if step < 0.5 {
                way += step;
            }
            if way >= PULL_M {
                way -= PULL_M;
                moments.push((e, at, Crawl::Pull { hay }));
            }
        }
        bodies.push((e, proned, at, way));
    }
    st.bodies = bodies;
    if !running {
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (e, at, what) in moments {
        if at.distance(ears) > CRAWL_M {
            continue;
        }
        st.played += 1;
        let seed = 0x4352_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let (f, _) = crawl_sound(fs, what, seed, &mut recordings, wait);
        let at = at + DVec3::Y * 0.2;
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(at)
                .range(1.0, CRAWL_M as f32)
                .reverb(0.1)
                .follow(e),
        );
        if !id.is_none() && !matches!(what, Crawl::Pull { .. }) {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: what.cue().into(),
                loudness: 0.03,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    #[test]
    fn every_crawl_moment_is_heard_ends_and_none_clip() {
        let mut rec = Recordings::default();
        for what in [
            Crawl::Down { hay: false },
            Crawl::Down { hay: true },
            Crawl::Up { hay: false },
            Crawl::Up { hay: true },
            Crawl::Pull { hay: false },
            Crawl::Pull { hay: true },
            Crawl::FoundInHay,
        ] {
            let (mut f, len) = crawl_sound(48_000.0, what, 5, &mut rec, false);
            let mut buf = vec![0.0f32; (48_000.0 * (len + 1.0)) as usize];
            let n = f.fill(&mut buf);
            let peak = buf[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(n > 0 && n < buf.len(), "{what:?} ends");
            assert!(peak > 0.003 && peak < 0.99, "{what:?} peak {peak}");
        }
    }
}
