//! Up on the roofs: tiles that rock and clack under a running foot, thatch that crunches, a
//! tile knocked loose that slides down the roof, drops off the eaves and smashes in the street
//! below, and the pigeons on a roof clattering up off it as you come over.
//!
//! A roof is told from the physics world, not from a tag: a step on a collider that slopes
//! between [`ROOF_SLOPE`] (about 15 to 70 degrees) with a house's height of air or rooms under
//! it ([`ROOF_GAP_M`]). Its covering is its surface (stone or tile: tiles; straw or leaves:
//! thatch). Where a loose tile goes is found by feeling down the slope to the eaves, then down
//! to the street; it lands after its slide and its fall, so a tile off a tall house is heard
//! smash a beat later than one off a cottage.
//!
//! As in Assassin's Creed Unity and Thief, where the rooftops are their own place to be
//! heard. From recordings where there are takes (`assets/audio/roofs.json`: `roof_step`,
//! `tile_slide`, `tile_break`, `pigeon_flush`, `thatch_step`), synthesized otherwise.

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::physics::{PhysicsQueries, QueryFilter};
use engine_world::{ContactKind, Env, GroundContact};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// A roof slopes with its up-facing normal's height (cos of the pitch) in this range.
pub const ROOF_SLOPE: (f32, f32) = (0.34, 0.97);
/// A roof has at least this much under it to the ground or the next floor down, m.
pub const ROOF_GAP_M: f64 = 2.0;
/// Steps on roofs are heard within this, m.
pub const HEAR_M: f64 = 40.0;
/// A smashing tile carries this far, m.
const SMASH_M: f32 = 70.0;
/// A tile slides down a roof at about this, m/s (from rest, catching on each course).
const SLIDE_MPS: f32 = 2.2;
/// No roof is felt down further than this to its eaves, m.
const MOST_SLOPE_M: f64 = 9.0;
/// One loose tile a walker at a time, at most this often, s.
const LOOSE_EVERY_S: f64 = 4.0;
/// The share of roofs with pigeons on them.
const PIGEON_ROOFS: f32 = 0.65;
/// A roof's pigeons, once flushed, are back after this, s.
const PIGEONS_BACK_S: f64 = 240.0;

/// Recorded takes: `roof_step`, `thatch_step`, `tile_slide`, `tile_break`, `pigeon_flush`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/roofs.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/roofs.json: {e}");
                Vec::new()
            })
    })
}

/// What a roof is covered with, as it sounds underfoot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cover {
    /// Clay tiles or slates: they rock and clack, and come loose.
    Tiles,
    /// Straw or reed: a dense dry crunch.
    Thatch,
}

/// The covering a surface name makes, or `None` for a roof that is quiet here (shingles and
/// planks boom as hollow boards instead).
pub fn cover_of(material: &str) -> Option<Cover> {
    let m = material.to_ascii_lowercase();
    if ["rock", "stone", "tile", "slate", "clay", "ceramic"]
        .iter()
        .any(|k| m.contains(k))
    {
        Some(Cover::Tiles)
    } else if ["thatch", "straw", "reed", "leaves", "hay"]
        .iter()
        .any(|k| m.contains(k))
    {
        Some(Cover::Thatch)
    } else {
        None
    }
}

/// A step on a roof.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OnRoof {
    pub cover: Cover,
    /// The roof (its collider's entity): its own pigeons.
    pub roof: Entity,
    /// Where the foot is on it.
    pub point: DVec3,
    /// Down the slope, level, unit.
    pub down: DVec3,
    /// Where a tile slid down from here leaves the roof.
    pub eaves: DVec3,
    /// Along the slope from here to the eaves, m.
    pub slide_m: f32,
    /// Where it lands, under the eaves.
    pub street: DVec3,
}

impl OnRoof {
    /// Seconds a loose tile takes to slide off and fall to the street.
    pub fn smash_after(&self) -> f32 {
        let fall = (self.eaves.y - self.street.y).max(0.0) as f32;
        self.slide_m / SLIDE_MPS + (2.0 * fall / 9.81).sqrt()
    }

    /// The ridge above, roughly: where its pigeons sit.
    pub fn ridge(&self) -> DVec3 {
        self.point - self.down * 1.5 + DVec3::Y * 0.8
    }
}

/// Whether the step at `at` is on a roof, and what of it matters to the sound.
pub fn on_roof(
    physics: &PhysicsQueries,
    env: &Env,
    at: DVec3,
    walker: Option<Entity>,
) -> Option<OnRoof> {
    let mut filter = walker.map_or_else(QueryFilter::default, QueryFilter::excluding);
    let top = physics.raycast(at + DVec3::Y * 0.3, -Vec3::Y, 0.8, &filter)?;
    if !(ROOF_SLOPE.0..=ROOF_SLOPE.1).contains(&top.normal.y) {
        return None;
    }
    let cover = cover_of(&env.material(top.surface).name)?;
    let ground = |p: DVec3| env.ground(p).map(|g| g.height);
    filter.exclude.push(top.entity);
    let below = physics
        .raycast(top.point - DVec3::Y * 0.05, -Vec3::Y, 30.0, &filter)
        .map(|h| h.point.y);
    let floor = match (below, ground(at)) {
        (Some(b), Some(g)) => b.max(g),
        (Some(b), None) => b,
        (None, Some(g)) => g,
        (None, None) => return None,
    };
    if top.point.y - floor < ROOF_GAP_M {
        return None;
    }
    filter.exclude.pop();
    let down = DVec3::new(f64::from(top.normal.x), 0.0, f64::from(top.normal.z)).normalize();
    // Feel down the slope, a hand's breadth at a time, until the roof gives out.
    let mut eaves = top.point;
    let mut s = 0.0;
    while s < MOST_SLOPE_M {
        let probe = eaves + down * 0.35;
        match physics.raycast(probe + DVec3::Y * 1.5, -Vec3::Y, 2.5, &filter) {
            Some(h) if h.entity == top.entity && h.point.y <= eaves.y + 0.05 => {
                eaves = h.point;
                s += 0.35;
            }
            _ => break,
        }
    }
    let off = eaves + down * 0.4;
    let street_y = physics
        .raycast(off, -Vec3::Y, 40.0, &filter)
        .map(|h| h.point.y)
        .or_else(|| ground(off))
        .unwrap_or(floor);
    let pitch = top.normal.y.max(0.2);
    Some(OnRoof {
        cover,
        roof: top.entity,
        point: top.point,
        down,
        eaves,
        slide_m: (eaves.distance(top.point) as f32 / pitch).max(0.3),
        street: DVec3::new(off.x, street_y, off.z),
    })
}

/// Clay ringing short: a tile knocked.
fn clack(f: &mut Foley, at: f32, hz: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.0015,
        force,
        modes(
            fs,
            hz,
            &[(1.0, 0.035, 1.0), (2.31, 0.025, 0.55), (3.9, 0.018, 0.3)],
        ),
    );
}

/// The tiles under a step: the one trodden rocks and knocks back against its neighbour.
pub(crate) fn tile_step(
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
    hard: f32,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5449_4c45));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x524f_4f46),
    };
    if !rec.take(&mut f, "roof_step", 0.0, 0.02 + 0.03 * hard, 0.45) {
        let hz = rng.range(1_300.0, 2_300.0);
        clack(&mut f, 0.0, hz, 0.25 + 0.35 * hard);
        // ... and back, softer, as the weight comes off it.
        clack(
            &mut f,
            rng.range(0.05, 0.11),
            hz * rng.range(0.9, 1.1),
            0.12 + 0.2 * hard,
        );
        if rng.chance(0.5) {
            clack(
                &mut f,
                rng.range(0.02, 0.06),
                rng.range(2_400.0, 3_200.0),
                0.08,
            );
        }
        let g = f.burst(0.0, 0.12, Biquad::highpass(fs, 3_000.0, 0.7), 0.012, 0.1);
        g.grains = 0.08;
    }
    f.last(0.5);
    f
}

/// Thatch under a step: a dense, dry crunch of straw.
pub(crate) fn thatch_step(
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
    hard: f32,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5448_4154));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5354_5241),
    };
    if !rec.take(&mut f, "thatch_step", 0.0, 0.02 + 0.02 * hard, 0.5) {
        let len = rng.range(0.16, 0.26);
        let c = f.burst(
            0.0,
            len,
            Biquad::bandpass(fs, rng.range(2_200.0, 3_200.0), 0.6),
            0.05 + 0.05 * hard,
            0.12,
        );
        c.grains = 0.25;
        f.burst(0.0, len * 0.8, Biquad::lowpass(fs, 900.0, 0.7), 0.03, 0.1);
    }
    f.last(0.55);
    f
}

/// A tile knocked loose: it cracks free, then skitters down over the courses below, quicker
/// as it goes, for `slide_s`.
pub(crate) fn loose_tile(
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
    slide_s: f32,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4c4f_4f53));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x534c_4944),
    };
    let hz = rng.range(1_200.0, 2_000.0);
    clack(&mut f, 0.0, hz * 0.8, 0.9);
    clack(&mut f, 0.03, hz, 0.5);
    if !rec.take(&mut f, "tile_slide", 0.08, 0.035, slide_s) {
        let s = f.burst(
            0.08,
            slide_s,
            Biquad::bandpass(fs, 2_600.0, 0.7),
            0.035,
            0.15,
        );
        s.grains = 0.12;
    }
    // A knock at each course it drops over (one every 0.3 m), the gaps closing as it speeds up.
    let mut t = 0.15;
    let mut gap = 0.32f32;
    while t < 0.08 + slide_s {
        clack(&mut f, t, hz * rng.range(0.85, 1.15), rng.range(0.25, 0.45));
        t += gap * rng.range(0.85, 1.15);
        gap = (gap * 0.86).max(0.09);
    }
    f.last(0.1 + slide_s + 0.2);
    f
}

/// A tile smashing on the street: the crack, the body breaking up, the shards scattering.
pub(crate) fn smash(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x534d_4153));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4252_4b4e),
    };
    if !rec.take(&mut f, "tile_break", 0.0, 0.07, 1.6) {
        f.burst(0.0, 0.05, Biquad::bandpass(fs, 1_800.0, 0.5), 0.5, 0.02);
        f.burst(0.0, 0.25, Biquad::lowpass(fs, 600.0, 0.7), 0.15, 0.05);
        clack(&mut f, 0.0, rng.range(900.0, 1_300.0), 1.0);
        for _ in 0..rng.range(6.0, 11.0) as usize {
            let at = rng.range(0.03, 0.7);
            clack(
                &mut f,
                at,
                rng.range(2_500.0, 5_500.0),
                rng.range(0.05, 0.25),
            );
        }
    }
    f.last(1.7);
    f
}

/// A roof's pigeons clattering up off it: each bird's wings clap a few times as it takes off,
/// the flock a ragged second of it.
pub(crate) fn pigeons(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5049_4745));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x464c_5553),
    };
    if !rec.take(&mut f, "pigeon_flush", 0.0, 0.03, 3.0) {
        for _ in 0..rng.range(4.0, 10.0) as usize {
            let start = rng.range(0.0, 0.9);
            let every = rng.range(0.085, 0.12);
            let claps = rng.range(5.0, 11.0) as usize;
            let hz = rng.range(1_000.0, 2_200.0);
            for k in 0..claps {
                let at = start + k as f32 * every;
                // The first beats clap (the wings meet over the back), then it's air.
                let a = if k < 3 { 0.25 } else { 0.08 } * (1.0 - k as f32 / claps as f32 * 0.6);
                f.burst(at, 0.035, Biquad::bandpass(fs, hz, 0.9), a, 0.05);
            }
            f.whoosh(start, every * claps as f32, 700.0, 1_400.0, 0.03);
        }
    }
    f.last(3.1);
    f
}

/// What happens on roofs: their pigeons, a walker's last loose tile, the dice.
#[derive(Resource)]
pub struct RoofSounds {
    flushed: HashMap<Entity, f64>,
    loosed: HashMap<Entity, f64>,
    rng: Noise,
    played: u64,
}

impl Default for RoofSounds {
    fn default() -> Self {
        Self {
            flushed: HashMap::new(),
            loosed: HashMap::new(),
            rng: Noise::new(0x524f_4f46_5331),
            played: 0,
        }
    }
}

/// How likely a step at `speed` m/s with `load` (its weight over a standing one) knocks a
/// tile loose: now and then at a walk, more at a run, often on a hard landing.
pub fn loose_chance(speed: f32, load: f32) -> f32 {
    (0.015 + 0.02 * speed.max(0.0) + 0.6 * (load - 1.05).max(0.0)).min(0.7)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn roof_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    env: Env,
    physics: Option<Res<PhysicsQueries>>,
    mut contacts: MessageReader<GroundContact>,
    mut state: ResMut<RoofSounds>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let Some(physics) = physics.as_deref() else {
        contacts.clear();
        return;
    };
    if !audio.is_running() || !settings.roofs {
        contacts.clear();
        return;
    }
    let now = time.elapsed_secs_f64();
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let w = &env.weather;
    let daylight = w.sun_direction.dot(env.up(ears)) > -0.05 && w.precipitation_mm_h < 2.0;
    let st = &mut *state;
    st.flushed.retain(|_, t| now - *t < PIGEONS_BACK_S);
    for c in contacts.read() {
        if !matches!(c.kind, ContactKind::Foot | ContactKind::Body)
            || c.position.distance(ears) > HEAR_M
        {
            continue;
        }
        let Some(roof) = on_roof(physics, &env, c.position, c.entity) else {
            continue;
        };
        let load = if c.load_kg > 0.0 {
            c.load_kg / 75.0
        } else {
            1.0
        };
        let hard = (0.12 * c.speed + 0.8 * (load - 1.0)).clamp(0.0, 1.0);
        st.played += 1;
        let seed = 0x524f_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut play = |audio: &mut Audio, f: Foley, at: DVec3, opts: PlayOptions, name: &str| {
            let id = audio.play_boxed(Box::new(f), opts);
            if !id.is_none() {
                cues.write(AudioCue {
                    voice: id,
                    position: Some(at),
                    name: name.into(),
                    loudness: 0.2,
                });
            }
        };
        let under = PlayOptions::at(c.position)
            .range(1.5, HEAR_M as f32)
            .reverb(0.1)
            .outdoors();
        match roof.cover {
            Cover::Tiles => play(
                &mut audio,
                tile_step(fs, seed, &mut recordings, wait, hard),
                c.position,
                under,
                "roofs.tile",
            ),
            Cover::Thatch => play(
                &mut audio,
                thatch_step(fs, seed, &mut recordings, wait, hard),
                c.position,
                under,
                "roofs.thatch",
            ),
        }
        // The roof's pigeons go up the first time someone comes onto it.
        if daylight && !st.flushed.contains_key(&roof.roof) {
            st.flushed.insert(roof.roof, now);
            // Some roofs have pigeons, the same ones each time.
            if Noise::new(roof.roof.to_bits() ^ 0x5049_4745).chance(PIGEON_ROOFS) {
                let at = roof.ridge();
                play(
                    &mut audio,
                    pigeons(fs, seed ^ 0x50, &mut recordings, wait),
                    at,
                    PlayOptions::at(at)
                        .range(3.0, 60.0)
                        .delay(st.rng.range(0.1, 0.5))
                        .reverb(0.15)
                        .outdoors(),
                    "roofs.pigeons",
                );
            }
        }
        // A tile knocked loose slides off and smashes below.
        let walker = c.entity.unwrap_or(Entity::PLACEHOLDER);
        if roof.cover == Cover::Tiles
            && st
                .loosed
                .get(&walker)
                .is_none_or(|t| now - t > LOOSE_EVERY_S)
            && Noise::new(seed ^ 0x4c4f_4f53).chance(loose_chance(c.speed, load))
        {
            st.loosed.insert(walker, now);
            let slide_s = roof.slide_m / SLIDE_MPS;
            let mid = (roof.point + roof.eaves) * 0.5;
            play(
                &mut audio,
                loose_tile(fs, seed ^ 0x4c, &mut recordings, wait, slide_s),
                mid,
                PlayOptions::at(mid)
                    .range(2.0, HEAR_M as f32)
                    .reverb(0.15)
                    .outdoors(),
                "roofs.loose",
            );
            play(
                &mut audio,
                smash(fs, seed ^ 0x53, &mut recordings, wait),
                roof.street,
                PlayOptions::at(roof.street)
                    .range(3.0, SMASH_M)
                    .delay(roof.smash_after())
                    .reverb(0.3)
                    .outdoors(),
                "roofs.smash",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    fn render(mut f: Foley) -> Vec<f32> {
        let mut buf = vec![0.0f32; (4.0 * FS) as usize];
        let n = f.fill(&mut buf);
        buf.truncate(n);
        buf
    }

    fn peak(x: &[f32]) -> f32 {
        x.iter().fold(0.0f32, |a, v| a.max(v.abs()))
    }

    #[test]
    fn covers_are_told_by_their_surface() {
        assert_eq!(cover_of("rock"), Some(Cover::Tiles));
        assert_eq!(cover_of("roof_slate"), Some(Cover::Tiles));
        assert_eq!(cover_of("leaves"), Some(Cover::Thatch));
        assert_eq!(cover_of("wood"), None);
        assert_eq!(cover_of("metal"), None);
    }

    #[test]
    fn a_landing_looses_tiles_more_than_a_walk() {
        let walk = loose_chance(1.4, 1.0);
        let sprint = loose_chance(7.0, 1.0);
        let land = loose_chance(3.0, 1.6);
        assert!(
            walk < 0.05 && walk < sprint && sprint < land,
            "{walk} {sprint} {land}"
        );
    }

    #[test]
    fn synthesized_roof_sounds_are_heard_and_none_clips() {
        let mut rec = Recordings::default();
        for (name, f) in [
            ("tile", tile_step(FS, 3, &mut rec, false, 0.6)),
            ("thatch", thatch_step(FS, 3, &mut rec, false, 0.6)),
            ("loose", loose_tile(FS, 3, &mut rec, false, 1.5)),
            ("smash", smash(FS, 3, &mut rec, false)),
            ("pigeons", pigeons(FS, 3, &mut rec, false)),
        ] {
            let x = render(f);
            let p = peak(&x);
            assert!(p > 0.02 && p < 0.99, "{name} peak {p}");
        }
    }
}
