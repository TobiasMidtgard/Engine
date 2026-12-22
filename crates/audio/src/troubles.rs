//! A town's troubles: a building on fire, a riot in the street, sickness in a house, and the
//! crews that answer them. The game puts a [`Trouble`] on the building's sound entity while
//! it lasts, [`Smouldering`] on a burnt-out ruin, and a [`Responder`] on each crew.
//!
//! * A fire roars by how bad it is (the fire module's synthesis with the recorded blaze
//!   under it). When it breaks out a hand bell is rung and people shout; while a crew fights
//!   it, water hits it and flashes to steam; put out, a last great hiss; left to burn, the
//!   roof comes in with a crash and the ruin smoulders, ticking and settling.
//! * A riot is an angry crowd, by how bad it is, with windows and crates smashed in it.
//! * Sickness is coughing from the house, a fit now and then; when it ends unfought the
//!   chapel bell tolls.
//! * The fire crew's hand pump cart rings its bell through the streets and, at the fire,
//!   its pump clanks and gushes; the constables swing a watchman's rattle on the way and blow
//!   whistles at the riot.
//!
//! What is already burning or rioting when the game loads is heard, but no alarm rings for
//! it.

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;

use crate::aftermath::Aftermath;
use crate::ambience::FireSound;
use crate::animal_takes::{Cut, TakeFile, TakeSound};
use crate::babble::{Babble, VoiceProfile};
use crate::bells::{Bell, BellSound, Ringing};
use crate::crowd::CrowdSound;
use crate::dsp::{Biquad, Noise, OnePole};
use crate::fires::{COLLAPSE_DEBRIS, FIRE_BED, TIMBER_CREAK, collapse_sound, fire_sound};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// What has gone wrong at a building.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TroubleKind {
    Fire,
    Riot,
    Sickness,
}

/// A trouble at the building this is on, while it lasts. Remove it when it is over.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
#[require(Transform)]
pub struct Trouble {
    pub what: TroubleKind,
    /// 0..1: how bad it is.
    pub level: f32,
    /// A crew is at work on it.
    pub fought: bool,
}

/// A burnt-out ruin, still smoking. Put it on the building's sound entity in the same frame
/// the fire's [`Trouble`] is removed and the roof is heard coming in.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
#[require(Transform)]
pub struct Smouldering;

/// A crew answering a trouble: the fire's pump cart, the constables, the doctor.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
#[require(Transform)]
pub struct Responder {
    pub what: TroubleKind,
    /// Driving to it (false: going home, or at work).
    pub going: bool,
    /// At work on it.
    pub working: bool,
}

impl TroubleKind {
    fn name(self) -> &'static str {
        match self {
            TroubleKind::Fire => "fire",
            TroubleKind::Riot => "riot",
            TroubleKind::Sickness => "sickness",
        }
    }

    /// Heard this far, meters.
    fn reach_m(self) -> f64 {
        match self {
            TroubleKind::Fire => 220.0,
            TroubleKind::Riot => 160.0,
            TroubleKind::Sickness => 45.0,
        }
    }
}

/// A fire's area in flames for how bad it is, m² (a burning house ≈ 100).
pub fn fire_size(level: f32) -> f32 {
    15.0 + 135.0 * level.clamp(0.0, 1.0)
}

/// People in a riot for how bad it is.
pub fn rioters(level: f32) -> f32 {
    12.0 + 48.0 * level.clamp(0.0, 1.0)
}

/// Most troubles heard at once (the nearest).
const MOST: usize = 4;
/// Most ruins smouldering aloud at once.
const MOST_RUINS: usize = 3;
/// Most crews heard at once.
const MOST_CREWS: usize = 3;
/// Crews are heard this far, meters.
const CREW_M: f64 = 140.0;
/// Ruins are heard this far, meters.
const RUIN_M: f64 = 45.0;

/// Recorded mobs: the bed under a riot's voices when they are fetched.
pub const RIOT_BEDS: [&str; 2] = [
    "fetched/audio/ambience/crowd/fillmat_riot_384401.ogg",
    "fetched/audio/ambience/crowd/beeproductive_angry_395583.ogg",
];
/// A hand pump worked, looped under the pump crew's synthesis.
pub const PUMP_BED: &str = "fetched/audio/foley/troubles/garuda1982_hand_pump_580670.ogg";

/// Recorded coughs, smashes and rattles (`assets/audio/troubles.json`).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/troubles.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/troubles.json: {e}");
                Vec::new()
            })
    })
}

fn cuts(species: &str) -> Vec<(&'static TakeFile, Cut)> {
    takes()
        .iter()
        .filter(|f| f.species == species)
        .flat_map(|f| f.cuts.iter().map(move |c| (f, *c)))
        .collect()
}

/// A recorded `species` take under `f` at `rms`, the synthesis turned down to `synth`; `f`
/// as it was when none has loaded.
fn recorded(
    mut f: Foley,
    species: &str,
    rms: f32,
    synth: f32,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let all = cuts(species);
    if all.is_empty() {
        return f;
    }
    for (file, _) in &all {
        recordings.get(&file.path());
    }
    let (file, cut) = all[f.rng.next_u32() as usize % all.len()];
    let Some(rec) = (if wait {
        recordings.wait(&file.path(), 5.0)
    } else {
        recordings.loaded(&file.path())
    }) else {
        return f;
    };
    let pitch = f.rng.range(0.95, 1.05);
    let rms = rms * f.rng.range(0.8, 1.1);
    if let Some(take) = TakeSound::filtered(
        f.fs,
        &rec,
        cut,
        pitch,
        rms / cut.rms.max(1e-5),
        file.highpass_hz,
    ) {
        f.take(0.0, take);
        f.synth = synth;
    }
    f
}

/// A recording looped from somewhere along it, at `rms`, at the mixer's rate.
fn looped(
    rec: &crate::recordings::Recording,
    fs: f32,
    seed: u64,
    rms: f32,
) -> Option<Box<dyn Sound>> {
    let s = crate::stream::OggStream::new(rec.bytes.clone())
        .ok()?
        .gain(rec.gain_for(rms));
    let len = s.duration_s();
    let rate = s.sample_rate() as f32;
    let start = (seed % 1000) as f32 / 1000.0 * len * 0.8;
    Some(Box::new(crate::stream::Resampled::new(
        s.looping(0.0, 0.0).starting_at(start),
        rate,
        fs,
    )))
}

struct Heard {
    what: TroubleKind,
    level: f32,
    fought: bool,
    at: DVec3,
    /// The fire's roar, the riot's crowd, nothing for sickness.
    bed: Option<VoiceId>,
    /// Next moment (water on the fire, a smash, a cough), s.
    next: f64,
    rng: Noise,
}

struct Crew {
    what: TroubleKind,
    voice: Option<VoiceId>,
    working: bool,
    next: f64,
    rng: Noise,
}

#[derive(Default)]
pub(crate) struct TroubleState {
    ready: bool,
    heard: HashMap<Entity, Heard>,
    ruins: HashMap<Entity, VoiceId>,
    crews: HashMap<Entity, Crew>,
}

/// One moment of a trouble, made and played at `at`.
fn moment(
    audio: &mut Audio,
    sound: Box<dyn Sound>,
    at: DVec3,
    near: f32,
    reach: f32,
    gain_db: f32,
    follow: Option<Entity>,
) -> VoiceId {
    let mut opts = PlayOptions::at(at)
        .range(near, reach)
        .reverb(0.25)
        .gain_db(gain_db);
    if let Some(e) = follow {
        opts = opts.follow(e);
    }
    audio.play_boxed(sound, opts)
}

/// Hear every trouble near the listener, and the crews answering them.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn trouble_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    troubles: Query<(Entity, &Trouble, &GlobalTransform)>,
    ruins: Query<(Entity, &GlobalTransform), With<Smouldering>>,
    crews: Query<(Entity, &Responder, &GlobalTransform)>,
    alive: Query<(), With<Transform>>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
    mut state: Local<TroubleState>,
) {
    let fs = audio.sample_rate();
    if !audio.is_running() || !settings.troubles {
        for (_, h) in state.heard.drain() {
            if let Some(id) = h.bed {
                audio.stop(id, 0.5);
            }
        }
        for (_, id) in state.ruins.drain() {
            audio.stop(id, 0.5);
        }
        for (_, c) in state.crews.drain() {
            if let Some(id) = c.voice {
                audio.stop(id, 0.5);
            }
        }
        return;
    }
    let now = time.elapsed_secs_f64();
    let listener = audio.listener_position();
    let wait = audio.is_offline();
    let first = !state.ready;
    state.ready = true;
    let cue = |cues: &mut MessageWriter<AudioCue>, id: VoiceId, at: DVec3, name: String| {
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name,
                loudness: 0.6,
            });
        }
    };

    // Over: put out, burnt down, ended.
    let gone: Vec<Entity> = state
        .heard
        .keys()
        .copied()
        .filter(|e| !troubles.contains(*e))
        .collect();
    for e in gone {
        let Some(h) = state.heard.remove(&e) else {
            continue;
        };
        let near = h.at.distance(listener) <= h.what.reach_m();
        match h.what {
            TroubleKind::Fire => {
                if let Some(id) = h.bed {
                    audio.stop(id, if ruins.contains(e) { 4.0 } else { 2.5 });
                }
                if !near || !alive.contains(e) {
                    continue;
                }
                let seed = audio.next_seed();
                if ruins.contains(e) {
                    // The roof comes in.
                    let debris = load(&mut recordings, COLLAPSE_DEBRIS, wait);
                    let creak = load(&mut recordings, TIMBER_CREAK, wait);
                    let s = collapse_sound(fs, 900.0, seed, debris.as_ref(), creak.as_ref());
                    let id = moment(&mut audio, s, h.at, 25.0, 320.0, 0.0, None);
                    cue(&mut cues, id, h.at, "trouble.fire.collapse".into());
                } else {
                    // Put out: the last of it flashes to steam.
                    let s = Aftermath::Douse { kg: 40.0 }.sound(fs, seed, &mut recordings, wait);
                    let id = moment(&mut audio, Box::new(s), h.at, 12.0, 160.0, 2.0, None);
                    cue(&mut cues, id, h.at, "trouble.fire.out".into());
                }
            }
            TroubleKind::Riot => {
                if let Some(id) = h.bed {
                    audio.stop(id, 4.0);
                }
            }
            TroubleKind::Sickness => {
                if near && !h.fought && alive.contains(e) {
                    // It took some with it: the chapel bell tolls.
                    let seed = audio.next_seed();
                    let s = BellSound::new(fs, Bell::CHAPEL, Ringing::Toll(3), seed);
                    let id = moment(&mut audio, Box::new(s), h.at, 30.0, 500.0, -4.0, None);
                    cue(&mut cues, id, h.at, "trouble.sickness.knell".into());
                }
            }
        }
    }

    // The nearest few troubles.
    let mut near: Vec<(Entity, Trouble, DVec3, f64)> = troubles
        .iter()
        .map(|(e, t, g)| {
            let at = g.translation();
            (e, *t, at, at.distance(listener))
        })
        .filter(|(_, t, _, d)| *d <= t.what.reach_m())
        .collect();
    near.sort_by(|a, b| a.3.total_cmp(&b.3));
    near.truncate(MOST);
    for (e, t, at, _) in &near {
        let (e, t, at) = (*e, *t, *at);
        let fresh = !state.heard.contains_key(&e);
        let h = state.heard.entry(e).or_insert_with(|| Heard {
            what: t.what,
            level: t.level,
            fought: t.fought,
            at,
            bed: None,
            next: now + 0.4,
            rng: Noise::new(e.to_bits() ^ 0x07B0_B1E5),
        });
        h.at = at;
        if h.bed.is_some_and(|id| !audio.is_playing(id)) {
            h.bed = None;
        }
        if h.bed.is_none() {
            let seed = audio.next_seed();
            let bed: Option<(Box<dyn Sound>, f32, f32, f32)> = match t.what {
                TroubleKind::Fire => {
                    let rec = load(&mut recordings, FIRE_BED, wait);
                    let takes = crate::ambience::FireTakes::gather(&mut recordings, wait);
                    Some((
                        fire_sound(fs, fire_size(t.level), seed, rec.as_ref(), takes),
                        20.0,
                        t.what.reach_m() as f32,
                        2.0,
                    ))
                }
                TroubleKind::Riot => {
                    let path = RIOT_BEDS[(seed >> 3) as usize % RIOT_BEDS.len()];
                    let bed =
                        load(&mut recordings, path, wait).and_then(|r| looped(&r, fs, seed, 0.14));
                    let mut crowd = CrowdSound::new(fs, seed, None, bed);
                    crowd.set_param("people", rioters(t.level));
                    crowd.set_param("agitation", 1.0);
                    crowd.set_param("anger", 1.0);
                    Some((Box::new(crowd), 15.0, t.what.reach_m() as f32, 0.0))
                }
                TroubleKind::Sickness => None,
            };
            if let Some((s, near_m, reach, gain)) = bed {
                let id = audio.play_boxed(
                    s,
                    PlayOptions::at(at)
                        .range(near_m, reach)
                        .reverb(0.25)
                        .gain_db(gain)
                        .fade_in(if fresh && !first { 1.5 } else { 3.0 }),
                );
                if !id.is_none() {
                    h.bed = Some(id);
                    cue(&mut cues, id, at, format!("trouble.{}", t.what.name()));
                }
            }
        }
        if let Some(id) = h.bed
            && ((h.level - t.level).abs() > 0.02 || fresh)
        {
            match t.what {
                TroubleKind::Fire => audio.set_param(id, "size", fire_size(t.level)),
                TroubleKind::Riot => audio.set_param(id, "people", rioters(t.level)),
                TroubleKind::Sickness => {}
            }
            h.level = t.level;
        }
        h.fought = t.fought;
        // It breaks out: the alarm.
        if fresh && !first && t.what == TroubleKind::Fire {
            let seed = audio.next_seed();
            let bell = BellSound::new(fs, Bell::HAND, Ringing::Alarm { secs: 7.0 }, seed);
            let id = moment(&mut audio, Box::new(bell), at, 15.0, 300.0, 4.0, None);
            cue(&mut cues, id, at, "trouble.fire.alarm".into());
            for (k, words) in ["Fire! Fire!", "Fire!", "Water! Bring water!"]
                .iter()
                .enumerate()
            {
                let seed = audio.next_seed();
                let profile = VoiceProfile::from_name(&format!("{seed}"));
                let s = Babble::new(fs, words, profile, "shout", seed | 1);
                let mut opts = PlayOptions::at(at + DVec3::new(k as f64 * 4.0 - 4.0, 0.0, 3.0))
                    .range(8.0, 180.0)
                    .reverb(0.3)
                    .gain_db(2.0);
                opts.delay_secs = 0.3 + k as f32 * 1.1;
                audio.play_boxed(Box::new(s), opts);
            }
        }
        if now < h.next {
            continue;
        }
        let seed = audio.next_seed();
        let level = t.level.clamp(0.0, 1.0);
        match t.what {
            TroubleKind::Fire => {
                h.next = now + h.rng.range(1.4, 2.4) as f64;
                if t.fought {
                    // Water from the pump's hose on what burns.
                    let kg = h.rng.range(5.0, 12.0);
                    let s = Aftermath::Douse { kg }.sound(fs, seed, &mut recordings, wait);
                    let id = moment(&mut audio, Box::new(s), at, 10.0, 140.0, 3.0, None);
                    cue(&mut cues, id, at, "trouble.fire.water".into());
                }
            }
            TroubleKind::Riot => {
                h.next = now + (h.rng.range(1.5, 4.5) / (0.6 + level)) as f64;
                let glass = h.rng.chance(0.5);
                let s = if glass {
                    recorded(
                        smash_glass(fs, seed),
                        "glass",
                        0.12,
                        0.3,
                        &mut recordings,
                        wait,
                    )
                } else {
                    recorded(
                        smash_wood(fs, seed),
                        "wood",
                        0.15,
                        0.5,
                        &mut recordings,
                        wait,
                    )
                };
                let off = DVec3::new(
                    h.rng.range(-6.0, 6.0) as f64,
                    0.0,
                    h.rng.range(-6.0, 6.0) as f64,
                );
                let id = moment(&mut audio, Box::new(s), at + off, 8.0, 140.0, 0.0, None);
                cue(
                    &mut cues,
                    id,
                    at,
                    format!("trouble.riot.{}", if glass { "glass" } else { "wood" }),
                );
            }
            TroubleKind::Sickness => {
                h.next = now + (h.rng.range(2.5, 7.0) / (0.5 + level)) as f64;
                let s = recorded(
                    cough(fs, seed, level),
                    "cough",
                    0.1,
                    0.0,
                    &mut recordings,
                    wait,
                );
                let off = DVec3::new(
                    h.rng.range(-3.0, 3.0) as f64,
                    -2.0,
                    h.rng.range(-3.0, 3.0) as f64,
                );
                let id = moment(&mut audio, Box::new(s), at + off, 6.0, 45.0, 5.0, None);
                cue(&mut cues, id, at, "trouble.sickness.cough".into());
            }
        }
    }
    // Troubles gone out of earshot fall quiet (but are kept, so their end is still known).
    for (e, h) in state.heard.iter_mut() {
        if !near.iter().any(|n| n.0 == *e)
            && let Some(id) = h.bed.take()
        {
            audio.stop(id, 1.5);
        }
    }

    // Ruins smoulder.
    let mut smoking: Vec<(Entity, DVec3, f64)> = ruins
        .iter()
        .map(|(e, g)| {
            let at = g.translation();
            (e, at, at.distance(listener))
        })
        .filter(|r| r.2 <= RUIN_M)
        .collect();
    smoking.sort_by(|a, b| a.2.total_cmp(&b.2));
    smoking.truncate(MOST_RUINS);
    state.ruins.retain(|e, id| {
        let keep = smoking.iter().any(|r| r.0 == *e) && audio.is_playing(*id);
        if !keep {
            audio.stop(*id, 2.0);
        }
        keep
    });
    for (e, at, _) in smoking {
        if state.ruins.contains_key(&e) {
            continue;
        }
        let mut s = FireSound::new(fs, audio.next_seed());
        s.set_param("size", 2.5);
        let id = audio.play_boxed(
            Box::new(s),
            PlayOptions::at(at)
                .range(3.0, RUIN_M as f32)
                .gain_db(-6.0)
                .fade_in(if first { 3.0 } else { 6.0 }),
        );
        if !id.is_none() {
            state.ruins.insert(e, id);
        }
    }

    // The crews.
    let mut out: Vec<(Entity, Responder, DVec3, f64)> = crews
        .iter()
        .map(|(e, r, g)| {
            let at = g.translation();
            (e, *r, at, at.distance(listener))
        })
        .filter(|c| c.3 <= CREW_M && (c.1.going || c.1.working))
        .collect();
    out.sort_by(|a, b| a.3.total_cmp(&b.3));
    out.truncate(MOST_CREWS);
    state.crews.retain(|e, c| {
        let keep = out.iter().any(|o| o.0 == *e);
        if !keep && let Some(id) = c.voice.take() {
            audio.stop(id, 1.0);
        }
        keep
    });
    for (e, r, at, _) in out {
        let c = state.crews.entry(e).or_insert_with(|| Crew {
            what: r.what,
            voice: None,
            working: !r.working,
            next: now,
            rng: Noise::new(e.to_bits() ^ 0xC2E3),
        });
        c.what = r.what;
        if c.working != r.working {
            // Arrived (or done): what was playing gives way.
            if let Some(id) = c.voice.take() {
                audio.stop(id, 0.6);
            }
            c.working = r.working;
            c.next = now;
        }
        if c.voice.is_some_and(|id| !audio.is_playing(id)) {
            c.voice = None;
        }
        match (r.what, r.working) {
            (TroubleKind::Fire, true) => {
                if c.voice.is_none() {
                    let seed = audio.next_seed();
                    let bed = load(&mut recordings, PUMP_BED, wait)
                        .and_then(|r| looped(&r, fs, seed, 0.1));
                    let s = PumpSound::new(fs, seed).with_bed(bed);
                    let id = moment(
                        &mut audio,
                        Box::new(s),
                        at,
                        6.0,
                        CREW_M as f32,
                        7.0,
                        Some(e),
                    );
                    c.voice = (!id.is_none()).then_some(id);
                    cue(&mut cues, id, at, "trouble.crew.pump".into());
                }
            }
            (TroubleKind::Fire, false) => {
                // The cart's bell, rung all the way.
                if now >= c.next {
                    let seed = audio.next_seed();
                    let s = BellSound::new(fs, Bell::HAND, Ringing::Alarm { secs: 3.0 }, seed);
                    let id = moment(
                        &mut audio,
                        Box::new(s),
                        at,
                        8.0,
                        CREW_M as f32,
                        0.0,
                        Some(e),
                    );
                    c.voice = (!id.is_none()).then_some(id);
                    cue(&mut cues, id, at, "trouble.crew.bell".into());
                    c.next = now + 2.9;
                }
            }
            (TroubleKind::Riot, working) => {
                if now >= c.next && c.voice.is_none() {
                    let seed = audio.next_seed();
                    let (s, name, gap): (Box<dyn Sound>, &str, (f32, f32)) = if working {
                        (Box::new(Whistle::new(fs, seed)), "whistle", (2.5, 5.0))
                    } else {
                        (
                            Box::new(recorded(
                                rattle(fs, seed),
                                "rattle",
                                0.1,
                                0.0,
                                &mut recordings,
                                wait,
                            )),
                            "rattle",
                            (3.0, 6.0),
                        )
                    };
                    let id = moment(&mut audio, s, at, 6.0, CREW_M as f32, 0.0, Some(e));
                    c.voice = (!id.is_none()).then_some(id);
                    cue(&mut cues, id, at, format!("trouble.crew.{name}"));
                    c.next = now + c.rng.range(gap.0, gap.1) as f64;
                }
            }
            (TroubleKind::Sickness, _) => {}
        }
    }
}

/// A recording, waited for offline.
fn load(
    recordings: &mut Recordings,
    path: &str,
    wait: bool,
) -> Option<crate::recordings::Recording> {
    if wait {
        recordings.wait(path, 5.0)
    } else {
        recordings.get(path).flatten()
    }
}

/// A window pane put in: the crack, the shards falling and tinkling on the cobbles.
pub(crate) fn smash_glass(fs: f32, seed: u64) -> Foley {
    let mut rng = Noise::new(seed ^ 0x0006_1A55);
    let mut f = Foley::new(fs, Noise::new(rng.next_u32() as u64));
    // The pane cracks: a bright knock and a splash of noise.
    let hz = rng.range(2_600.0, 3_600.0);
    f.strike(
        0.0,
        0.0003,
        0.9,
        modes(
            fs,
            hz,
            &[(1.0, 0.25, 1.0), (1.62, 0.18, 0.7), (2.41, 0.12, 0.5)],
        ),
    );
    f.burst(0.0, 0.25, Biquad::highpass(fs, 3_000.0, 0.7), 0.5, 0.02)
        .grains = 0.4;
    // Shards: a shower of grains, then single tinkles as the last land.
    f.burst(0.05, 0.7, Biquad::bandpass(fs, 5_500.0, 0.8), 0.25, 0.05)
        .grains = 0.85;
    let n = 6 + (rng.uniform() * 8.0) as u32;
    for _ in 0..n {
        let at = rng.range(0.08, 0.9);
        let hz = rng.range(3_500.0, 8_000.0);
        f.strike(
            at,
            0.0002,
            rng.range(0.1, 0.35),
            modes(fs, hz, &[(1.0, 0.12, 1.0), (1.53, 0.08, 0.5)]),
        );
    }
    f.last(1.2);
    f
}

/// A crate or a shutter broken: a heavy blow, the boards cracking, splinters.
pub(crate) fn smash_wood(fs: f32, seed: u64) -> Foley {
    let mut rng = Noise::new(seed ^ 0x0003_00D5);
    let mut f = Foley::new(fs, Noise::new(rng.next_u32() as u64));
    let hz = rng.range(140.0, 240.0);
    f.strike(
        0.0,
        0.003,
        1.0,
        modes(
            fs,
            hz,
            &[(1.0, 0.12, 1.0), (2.3, 0.08, 0.6), (4.1, 0.05, 0.3)],
        ),
    );
    // The boards give: a crack and a creaking tear.
    f.burst(0.01, 0.12, Biquad::bandpass(fs, 1_400.0, 0.9), 0.6, 0.02)
        .grains = 0.6;
    f.squeal(
        0.05,
        rng.range(10.0, 25.0) as u32,
        rng.range(60.0, 120.0),
        0.25,
        modes(
            fs,
            rng.range(500.0, 900.0),
            &[(1.0, 0.04, 1.0), (2.7, 0.03, 0.4)],
        ),
    );
    for k in 0..(2 + (rng.uniform() * 3.0) as u32) {
        let at = 0.15 + k as f32 * rng.range(0.08, 0.2);
        f.strike(
            at,
            0.001,
            rng.range(0.15, 0.4),
            modes(
                fs,
                rng.range(300.0, 700.0),
                &[(1.0, 0.06, 1.0), (2.5, 0.04, 0.4)],
            ),
        );
    }
    f.last(1.0);
    f
}

/// A fit of coughing: two to four coughs, harsher the worse it is.
pub(crate) fn cough(fs: f32, seed: u64, level: f32) -> Foley {
    let mut rng = Noise::new(seed ^ 0xC006);
    let mut f = Foley::new(fs, Noise::new(rng.next_u32() as u64));
    // A voice's chest: lower for a man, higher for a woman or a child.
    let chest = rng.range(450.0, 1_000.0);
    let n = 1 + (rng.uniform() * (2.0 + 2.0 * level)) as u32;
    let mut at = 0.0;
    for k in 0..n {
        let amp = if k == 0 { 1.0 } else { rng.range(0.55, 0.85) };
        let len = rng.range(0.14, 0.24);
        // The glottis bursts open: a thump in the chest, the throat's noise, the breath.
        f.strike(
            at,
            0.004,
            0.35 * amp,
            modes(fs, chest * 0.22, &[(1.0, 0.05, 1.0)]),
        );
        let b = f.burst(at, len, Biquad::bandpass(fs, chest, 1.4), 0.55 * amp, 0.03);
        b.glide = Some((chest * 1.1, chest * 0.8, 1.4));
        b.grains = 0.15 + 0.3 * level;
        f.burst(
            at + 0.01,
            len * 0.8,
            Biquad::bandpass(fs, chest * 2.6, 1.8),
            0.25 * amp,
            0.05,
        );
        f.burst(
            at + 0.02,
            len * 1.2,
            Biquad::highpass(fs, 2_500.0, 0.7),
            0.08 * amp,
            0.1,
        );
        at += len + rng.range(0.08, 0.22);
    }
    // The breath drawn in after.
    f.burst(
        at + 0.1,
        0.45,
        Biquad::bandpass(fs, 1_800.0, 0.8),
        0.06,
        0.6,
    );
    f.last(at + 0.6);
    f
}

/// A watchman's rattle swung: a wooden tongue snapping over a cog, 15–25 times a second.
pub(crate) fn rattle(fs: f32, seed: u64) -> Foley {
    let mut rng = Noise::new(seed ^ 0x002A_771E);
    let mut f = Foley::new(fs, Noise::new(rng.next_u32() as u64));
    let rate = rng.range(16.0, 24.0);
    let secs = rng.range(1.2, 2.2);
    let wood = rng.range(1_600.0, 2_300.0);
    // Swung in bursts: the speed rises and falls with each turn of the wrist.
    let mut t = 0.0;
    while t < secs {
        let swing = 0.75 + 0.25 * (t * TAU * 1.3).sin();
        let r = rate * swing;
        f.strike(
            t,
            0.0003,
            rng.range(0.5, 0.8),
            modes(
                fs,
                wood * rng.range(0.97, 1.03),
                &[(1.0, 0.025, 1.0), (2.2, 0.018, 0.5), (0.45, 0.03, 0.5)],
            ),
        );
        f.burst(t, 0.008, Biquad::highpass(fs, 3_000.0, 0.7), 0.2, 0.1);
        t += 1.0 / r;
    }
    f.last(secs + 0.2);
    f
}

/// A constable's pea whistle: a long blast and two short, trilling.
pub(crate) struct Whistle {
    fs: f32,
    t: f32,
    f0: f32,
    phase: f32,
    trill: f32,
    rng: Noise,
    breath: Biquad,
    blasts: Vec<(f32, f32)>,
    env: OnePole,
}

impl Whistle {
    pub fn new(fs: f32, seed: u64) -> Self {
        let mut rng = Noise::new(seed ^ 0x3415);
        let long = rng.range(0.7, 1.1);
        let blasts = if rng.chance(0.5) {
            vec![(0.0, long), (long + 0.15, 0.18), (long + 0.45, 0.18)]
        } else {
            vec![(0.0, long), (long + 0.2, long * 0.8)]
        };
        Self {
            fs,
            t: 0.0,
            f0: rng.range(2_700.0, 3_300.0),
            phase: 0.0,
            trill: 0.0,
            breath: Biquad::bandpass(fs, 3_000.0, 2.0),
            rng,
            blasts,
            env: OnePole::new(fs, 60.0),
        }
    }

    fn secs(&self) -> f32 {
        self.blasts.last().map_or(0.0, |b| b.0 + b.1) + 0.1
    }
}

impl Sound for Whistle {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let end = self.secs();
        let dt = 1.0 / self.fs;
        for (i, o) in out.iter_mut().enumerate() {
            if self.t >= end {
                return i;
            }
            let on = self
                .blasts
                .iter()
                .any(|&(a, l)| self.t >= a && self.t < a + l);
            let e = self.env.process(if on { 1.0 } else { 0.0 });
            // The pea rattles round the chamber: the tone trills and its pitch wobbles.
            self.trill += 32.0 * dt;
            let am = 0.65 + 0.35 * (self.trill * TAU).sin();
            let f = self.f0 * (1.0 + 0.02 * (self.trill * TAU).sin());
            self.phase = (self.phase + f * dt).fract();
            let tone = (self.phase * TAU).sin() + 0.15 * (self.phase * 2.0 * TAU).sin();
            let air = self.breath.process(self.rng.white()) * 0.3;
            *o = 0.22 * e * (tone * am + air);
            self.t += dt;
        }
        out.len()
    }
}

/// A hand fire pump worked by its crew: the beam's clank and creak each stroke, the water
/// gushing from the hose on the downstroke and spraying between. Endless; stop it.
pub(crate) struct PumpSound {
    fs: f32,
    rng: Noise,
    stroke: Option<Foley>,
    /// The recorded pump, looped; the synthesis turned down under it.
    bed: Option<Box<dyn Sound>>,
    spray: Biquad,
    spray_lo: Biquad,
    level: OnePole,
    phase: f32,
    period: f32,
    buf: Vec<f32>,
}

impl PumpSound {
    pub fn new(fs: f32, seed: u64) -> Self {
        let mut rng = Noise::new(seed ^ 0x0009_0F17);
        let period = rng.range(0.9, 1.2);
        Self {
            fs,
            stroke: None,
            bed: None,
            spray: Biquad::highpass(fs, 2_200.0, 0.7),
            spray_lo: Biquad::bandpass(fs, 700.0, 0.7),
            level: OnePole::new(fs, 4.0),
            phase: 0.0,
            period,
            rng,
            buf: Vec::new(),
        }
    }

    /// Loop a recorded pump under it.
    pub fn with_bed(mut self, bed: Option<Box<dyn Sound>>) -> Self {
        self.bed = bed;
        self
    }

    fn next_stroke(&mut self) -> Foley {
        let fs = self.fs;
        let r = &mut self.rng;
        let mut f = Foley::new(fs, Noise::new(r.next_u32() as u64));
        // The beam's iron at the top of the stroke, the valves knocking, the timber's creak.
        f.strike(
            0.0,
            0.0006,
            0.7,
            modes(
                fs,
                r.range(520.0, 640.0),
                &[(1.0, 0.18, 1.0), (2.7, 0.1, 0.5), (5.1, 0.06, 0.3)],
            ),
        );
        f.strike(
            0.05,
            0.002,
            0.4,
            modes(
                fs,
                r.range(160.0, 220.0),
                &[(1.0, 0.08, 1.0), (2.2, 0.05, 0.4)],
            ),
        );
        f.squeal(
            0.08,
            r.range(18.0, 30.0) as u32,
            r.range(70.0, 110.0),
            0.12,
            modes(
                fs,
                r.range(380.0, 520.0),
                &[(1.0, 0.05, 1.0), (2.6, 0.03, 0.4)],
            ),
        );
        // The gush down the hose.
        let g = f.burst(0.12, 0.45, Biquad::lowpass(fs, 1_000.0, 0.7), 0.45, 0.2);
        g.grains = 0.25;
        f.last(0.6);
        f
    }
}

impl Sound for PumpSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let n = out.len();
        if self.buf.len() < n {
            self.buf.resize(n, 0.0);
        }
        let dt = 1.0 / self.fs;
        for o in out.iter_mut() {
            self.phase += dt / self.period;
            let surge = if self.phase.fract() < 0.4 { 1.0 } else { 0.45 };
            let lvl = self.level.process(surge);
            let w = self.rng.white();
            *o = 0.05 * lvl * (self.spray.process(w) + 0.8 * self.spray_lo.process(w));
        }
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            let s = self.next_stroke();
            self.stroke = Some(s);
        }
        let synth = if self.bed.is_some() { 0.35 } else { 1.0 };
        if let Some(s) = self.stroke.as_mut() {
            let buf = &mut self.buf[..n];
            buf.fill(0.0);
            let got = s.fill(buf);
            for (o, b) in out.iter_mut().zip(buf.iter()).take(got) {
                *o += *b;
            }
            if got < n {
                self.stroke = None;
            }
        }
        if let Some(bed) = self.bed.as_mut() {
            for o in out.iter_mut() {
                *o *= synth;
            }
            // Folded to mono when it is stereo.
            let ch = bed.channels().max(1);
            if self.buf.len() < n * ch {
                self.buf.resize(n * ch, 0.0);
            }
            let buf = &mut self.buf[..n * ch];
            buf.fill(0.0);
            let got = bed.fill(buf);
            for (o, b) in out.iter_mut().zip(buf.chunks(ch)).take(got) {
                *o += b.iter().sum::<f32>() / ch as f32;
            }
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn render(s: &mut dyn Sound, secs: f32) -> Vec<f32> {
        let mut out = vec![0.0; (secs * FS) as usize];
        let n = s.fill(&mut out);
        out.truncate(n);
        out
    }

    fn peak(x: &[f32]) -> f32 {
        x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }

    #[test]
    fn each_trouble_sound_is_short_heard_and_not_clipping() {
        let sounds: Vec<(&str, Box<dyn Sound>)> = vec![
            ("glass", Box::new(smash_glass(FS, 3))),
            ("wood", Box::new(smash_wood(FS, 4))),
            ("cough", Box::new(cough(FS, 5, 0.8))),
            ("rattle", Box::new(rattle(FS, 6))),
            ("whistle", Box::new(Whistle::new(FS, 7))),
        ];
        for (name, mut s) in sounds {
            let x = render(s.as_mut(), 6.0);
            let secs = x.len() as f32 / FS;
            assert!((0.3..4.0).contains(&secs), "{name} lasts {secs} s");
            let p = peak(&x);
            assert!((0.05..1.0).contains(&p), "{name} peaks at {p}");
        }
        let mut pump = PumpSound::new(FS, 8);
        let x = render(&mut pump, 5.0);
        assert_eq!(x.len(), (5.0 * FS) as usize, "the pump goes on");
        assert!((0.05..1.0).contains(&peak(&x)));
    }

    #[test]
    fn a_worse_fire_is_bigger_and_a_worse_riot_is_more_people() {
        assert!(fire_size(1.0) > fire_size(0.2) * 3.0);
        assert!(rioters(1.0) > rioters(0.0) * 3.0);
    }
}
