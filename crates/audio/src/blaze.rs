//! A burning building's moments, from the fire module's room fires (`crates/fire` `rooms.rs`):
//!
//! * `room_on_fire` (`place` the room): the fire takes hold, a soft "fwoomp" as the flames
//!   reach up and a rush of crackling.
//! * `room_flashover` (`place` the room): everything in the room catches at once, a deep
//!   "whump" and the roar swelling to a full-room fire.
//! * `flour_flash` (`target` the sack): a sack of flour burst in the flames and its dust cloud
//!   flashing to a fireball, a soft, huge "whoomph" and a rushing roar gone in a second or two
//!   (the blast's own [`engine_world::WorldImpulse`] is not also heard as an explosion).
//! * `beam_falls` (`target` the timber): a charred beam groans, cracks and comes down, crashing
//!   and throwing up embers.
//! * A window's glass breaking in the heat (a [`Portal`] window whose glass goes to nothing as
//!   it bursts open), heard as a pop and the shards falling; shutters or a door burning through
//!   by a room on fire, as boards cracking and giving way.
//!
//! The burning itself is `fires.rs` (each burning thing in the room plays as a fire): these are
//! the moments on top of it. A room is heard at the middle of its boxes. A big fire recording
//! (the one `fires.rs` layers under big fires) roars under a flashover where it has loaded, and
//! the collapse's creaks and debris under a falling beam.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::{Portal, PortalKind, Room, StoryEvent};

use crate::animal_takes::{Cut, TakeSound};
use crate::dsp::{Biquad, Noise};
use crate::fires::{COLLAPSE_DEBRIS, FIRE_BED, TIMBER_CREAK, collapse_sound};
use crate::foley::{Foley, modes};
use crate::recordings::{Recording, Recordings};
use crate::troubles::{smash_glass, smash_wood};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound};

/// A room counts as burning (for its windows and doors) this long after it caught, seconds.
const BURNING_S: f64 = 1_800.0;
/// A falling beam's collapse, as `fires.rs` sizes collapses: fuel kilograms.
const BEAM_KG: f32 = 90.0;

/// A moment of a burning building.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blaze {
    Caught,
    Flashover,
    BeamFalls,
    /// A window's glass gone in the heat.
    Shatters,
    /// Shutters or a door burnt through.
    BurnsThrough,
    /// A sack of flour (meal, sawdust) burst in the flames, its dust cloud flashing to a
    /// fireball.
    DustFlash,
}

impl Blaze {
    pub fn of(kind: &str) -> Option<Blaze> {
        match kind {
            "room_on_fire" => Some(Blaze::Caught),
            "room_flashover" => Some(Blaze::Flashover),
            "beam_falls" => Some(Blaze::BeamFalls),
            "flour_flash" => Some(Blaze::DustFlash),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Blaze::Caught => "blaze.caught",
            Blaze::Flashover => "blaze.flashover",
            Blaze::BeamFalls => "blaze.beam",
            Blaze::Shatters => "blaze.glass",
            Blaze::BurnsThrough => "blaze.boards",
            Blaze::DustFlash => "blaze.dust_flash",
        }
    }

    /// Heard how far, meters, and how loud, dB.
    fn reach(self) -> (f32, f32) {
        match self {
            Blaze::Caught => (60.0, 4.0),
            Blaze::Flashover => (140.0, 4.0),
            Blaze::BeamFalls => (100.0, 6.0),
            Blaze::Shatters => (80.0, 0.0),
            Blaze::BurnsThrough => (70.0, -2.0),
            Blaze::DustFlash => (150.0, 6.0),
        }
    }
}

/// A stretch of a recording, `rms` loud, from `start` s, `secs` long.
fn stretch(fs: f32, rec: &Recording, start: f32, secs: f32, rms: f32) -> Option<TakeSound> {
    let start = start.min((rec.secs - secs).max(0.0));
    TakeSound::new(
        fs,
        rec,
        Cut {
            start,
            end: (start + secs).min(rec.secs),
            rms: 1.0,
        },
        1.0,
        rec.gain_for(rms),
    )
}

/// The flames taking hold of a room.
fn caught(fs: f32, seed: u64, bed: Option<&Recording>) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4341_5547));
    // The flames reach up the wall: a breathy rise.
    f.whoosh(0.0, 1.4, 180.0, 900.0, 0.35);
    // A soft low "fwoomp" as the gas in it lights.
    f.strike(
        0.05,
        0.02,
        0.45,
        modes(
            fs,
            rng.range(55.0, 75.0),
            &[(1.0, 0.35, 1.0), (1.9, 0.2, 0.4)],
        ),
    );
    // A rush of crackling.
    let c = f.burst(0.2, 1.8, Biquad::bandpass(fs, 2_400.0, 0.9), 0.18, 0.3);
    c.grains = 0.92;
    for _ in 0..10 {
        let at = rng.range(0.25, 1.9);
        f.strike(
            at,
            0.0004,
            rng.range(0.1, 0.35),
            modes(fs, rng.range(1_200.0, 3_000.0), &[(1.0, 0.03, 1.0)]),
        );
    }
    if let Some(rec) = bed
        && let Some(t) = stretch(fs, rec, (seed % 40) as f32, 2.2, 0.02)
    {
        f.take(0.15, t);
    }
    f.last(2.4);
    f
}

/// A room flashing over: a deep whump and the roar of a whole room burning swelling up.
fn flashover(fs: f32, seed: u64, bed: Option<&Recording>) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x464C_4153));
    // The whump: the room's air pushed out at once.
    f.strike(
        0.0,
        0.03,
        1.0,
        modes(
            fs,
            rng.range(38.0, 50.0),
            &[(1.0, 0.6, 1.0), (1.7, 0.4, 0.5), (2.6, 0.25, 0.3)],
        ),
    );
    f.burst(0.0, 0.5, Biquad::lowpass(fs, 400.0, 0.7), 0.7, 0.05);
    // The roar: low and rising, opening out as it grows.
    let r = f.burst(0.1, 3.8, Biquad::bandpass(fs, 250.0, 0.6), 0.65, 0.35);
    r.glide = Some((180.0, 750.0, 0.6));
    r.wobble = 0.3;
    let w = f.burst(0.3, 3.4, Biquad::bandpass(fs, 1_200.0, 0.8), 0.25, 0.4);
    w.glide = Some((700.0, 2_200.0, 0.8));
    w.grains = 0.5;
    // Everything catching: a storm of crackles.
    for _ in 0..40 {
        let at = rng.range(0.2, 3.6);
        f.strike(
            at,
            0.0004,
            rng.range(0.15, 0.5),
            modes(fs, rng.range(900.0, 3_500.0), &[(1.0, 0.03, 1.0)]),
        );
    }
    if let Some(rec) = bed
        && let Some(t) = stretch(fs, rec, (seed % 60) as f32, 4.0, 0.09)
    {
        f.take(0.2, t);
    }
    f.last(4.4);
    f
}

/// A dust cloud flashing: the sack bursting in a puff, then a soft, huge "whoomph" as the
/// cloud lights all through, the fireball's rushing roar rising and gone in a second or two,
/// the burning dust fizzing down after it. No crack: a dust flash in the open pushes, it does
/// not shatter.
fn dust_flash(fs: f32, seed: u64, bed: Option<&Recording>) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4455_5354));
    // The sack giving way and the flour thrown up.
    let p = f.burst(0.0, 0.18, Biquad::bandpass(fs, 900.0, 0.8), 0.25, 0.1);
    p.grains = 0.3;
    let t0 = 0.12;
    // The whoomph: the air pushed out all round, low and long.
    f.strike(
        t0,
        0.06,
        1.0,
        modes(
            fs,
            rng.range(30.0, 40.0),
            &[(1.0, 0.9, 1.0), (1.6, 0.5, 0.6), (2.3, 0.3, 0.35)],
        ),
    );
    f.burst(t0, 0.7, Biquad::lowpass(fs, 300.0, 0.7), 0.9, 0.25);
    // The fireball's roar: rising fast as it swells, opening out, falling away.
    let r = f.burst(t0 + 0.02, 1.6, Biquad::bandpass(fs, 350.0, 0.6), 0.8, 0.2);
    r.glide = Some((220.0, 1_300.0, 0.6));
    r.wobble = 0.5;
    let w = f.burst(
        t0 + 0.08,
        1.3,
        Biquad::bandpass(fs, 1_800.0, 0.7),
        0.3,
        0.25,
    );
    w.glide = Some((900.0, 3_200.0, 0.7));
    // The burning dust fizzing as it falls.
    let z = f.burst(t0 + 0.5, 1.8, Biquad::bandpass(fs, 5_000.0, 0.9), 0.1, 0.3);
    z.grains = 0.95;
    for _ in 0..18 {
        let at = t0 + rng.range(0.3, 2.0);
        f.strike(
            at,
            0.0004,
            rng.range(0.1, 0.3),
            modes(fs, rng.range(1_200.0, 3_500.0), &[(1.0, 0.03, 1.0)]),
        );
    }
    if let Some(rec) = bed
        && let Some(t) = stretch(fs, rec, (seed % 50) as f32, 1.8, 0.07)
    {
        f.take(t0 + 0.05, t);
    }
    f.last(t0 + 2.6);
    f
}

/// Glass bursting in the heat: a sharp pop (the pane cracking across), then the shards.
fn shatters(fs: f32, seed: u64) -> Foley {
    let mut f = smash_glass(fs, seed);
    f.strike(
        0.0,
        0.0002,
        0.8,
        modes(fs, 4_200.0, &[(1.0, 0.05, 1.0), (2.2, 0.03, 0.4)]),
    );
    f
}

/// One moment's sound.
pub fn sound(
    b: Blaze,
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Box<dyn Sound> {
    let mut get = |path: &str| {
        if wait {
            recordings.wait(path, 5.0)
        } else {
            recordings.get(path);
            recordings.loaded(path)
        }
    };
    match b {
        Blaze::Caught => Box::new(caught(fs, seed, get(FIRE_BED).as_ref())),
        Blaze::Flashover => Box::new(flashover(fs, seed, get(FIRE_BED).as_ref())),
        Blaze::BeamFalls => {
            let debris = get(COLLAPSE_DEBRIS);
            let creak = get(TIMBER_CREAK);
            collapse_sound(fs, BEAM_KG, seed, debris.as_ref(), creak.as_ref())
        }
        Blaze::Shatters => Box::new(shatters(fs, seed)),
        Blaze::BurnsThrough => Box::new(smash_wood(fs, seed)),
        Blaze::DustFlash => Box::new(dust_flash(fs, seed, get(FIRE_BED).as_ref())),
    }
}

/// What the building fires have heard so far.
#[derive(Resource, Default)]
pub(crate) struct Blazes {
    /// Rooms burning, by name, and since when.
    burning: HashMap<String, f64>,
    /// Each window and door's glass and opening last frame.
    portals: HashMap<Entity, (f32, f32)>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn blaze_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    rooms: Query<(&Room, &GlobalTransform)>,
    portals: Query<(Entity, &Portal, &GlobalTransform), Changed<Portal>>,
    places: Query<&GlobalTransform>,
    mut seen: ResMut<Blazes>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let running = audio.is_running() && settings.blaze;
    let mut heard: Vec<(Blaze, DVec3)> = Vec::new();
    let room_at = |name: &str| {
        rooms.iter().find(|(r, _)| r.name == name).map(|(r, gt)| {
            let n = r.boxes.len().max(1) as f32;
            let mid = r
                .boxes
                .iter()
                .fold(engine_core::math::Vec3::ZERO, |s, b| s + b.center)
                / n;
            gt.transform_point(mid.as_dvec3())
        })
    };
    for s in stories.read() {
        let Some(b) = Blaze::of(&s.kind) else {
            continue;
        };
        if !matches!(b, Blaze::BeamFalls | Blaze::DustFlash) && !s.place.is_empty() {
            seen.burning.insert(s.place.clone(), now);
        }
        let at = match b {
            Blaze::BeamFalls | Blaze::DustFlash => s
                .target
                .and_then(|e| places.get(e).ok())
                .map(|t| t.translation())
                .or_else(|| room_at(&s.place)),
            _ => room_at(&s.place),
        };
        if let Some(at) = at {
            heard.push((b, at));
        }
    }
    seen.burning.retain(|_, t| now - *t < BURNING_S);
    for (e, p, gt) in &portals {
        let was = seen.portals.insert(e, (p.glass, p.open));
        let Some((glass, open)) = was else {
            // First seen: nothing has happened to it.
            continue;
        };
        let burst = p.open >= 0.99 && open < 0.5;
        if !burst || p.kind == PortalKind::Opening {
            continue;
        }
        let hot = [&p.front, &p.back]
            .iter()
            .any(|r| !r.is_empty() && seen.burning.contains_key(r.as_str()));
        if glass > 0.05 && p.glass <= 0.01 && (hot || p.kind == PortalKind::Window) {
            heard.push((Blaze::Shatters, gt.translation()));
        } else if hot && p.glass <= 0.01 {
            heard.push((Blaze::BurnsThrough, gt.translation()));
        }
    }
    if !running {
        return;
    }
    let listener = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (b, at) in heard {
        let (reach, gain) = b.reach();
        if at.distance(listener) > reach as f64 {
            continue;
        }
        let seed = audio.next_seed();
        let s = sound(b, fs, seed, &mut recordings, wait);
        let id = audio.play_boxed(
            s,
            PlayOptions::at(at)
                .range(3.0, reach)
                .reverb(0.3)
                .gain_db(gain),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: b.name().into(),
                loudness: 0.5,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_fire_events_say_what_is_heard() {
        assert_eq!(Blaze::of("room_on_fire"), Some(Blaze::Caught));
        assert_eq!(Blaze::of("room_flashover"), Some(Blaze::Flashover));
        assert_eq!(Blaze::of("beam_falls"), Some(Blaze::BeamFalls));
        assert_eq!(Blaze::of("flour_flash"), Some(Blaze::DustFlash));
        assert_eq!(Blaze::of("fire_out"), None);
    }

    #[test]
    fn every_blaze_moment_is_heard_and_not_clipping() {
        let fs = 48_000.0;
        let mut recordings = Recordings::default();
        for b in [
            Blaze::Caught,
            Blaze::Flashover,
            Blaze::BeamFalls,
            Blaze::Shatters,
            Blaze::BurnsThrough,
            Blaze::DustFlash,
        ] {
            let mut s = sound(b, fs, 5, &mut recordings, false);
            let mut out = vec![0.0; (fs * 12.0) as usize];
            let n = s.fill(&mut out);
            let secs = n as f32 / fs;
            assert!(secs > 0.5 && secs < 11.0, "{b:?} lasts {secs} s");
            let peak = out[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.05 && peak <= 1.0, "{b:?} peaks at {peak}");
        }
    }
}
