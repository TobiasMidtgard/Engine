//! The farmyard: hens about the yard by day and the cockerel crowing at dawn.
//!
//! A farm is any [`Room`] whose name has "farm" in one of its parts ("yard.farmhouse",
//! "valley.farm.kitchen"); rooms of one farm within [`SAME_FARM_M`] are one farm. Its yard is
//! a few meters out from the front of the house (the room's +Z side), where the hens are.
//!
//! * **Hens** scratch and cluck in a loose flock from sunrise to dusk, each cluck somewhere
//!   about the yard; in rain they shelter and fall quiet. Now and then in the morning one
//!   that has laid sings her egg song, "buk-buk-buk-BAAK".
//! * **The cockerel** crows from first light (nautical twilight) to a couple of hours after
//!   sunrise every half minute or so, farm answering farm across the valley, and only now
//!   and then through the day; never at night. A crow carries hundreds of meters.
//!
//! From recordings where the takes are in (`assets/audio/farmyard.json`), synthesized calls
//! ([`crate::animal::AnimalCallSound`]) otherwise. The hens are heard within
//! [`HENS_M`] of the ears; the crows within [`CROW_M`].

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::{Env, Room};

use crate::animal::AnimalCallSound;
use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::Noise;
use crate::foley::Foley;
use crate::footstep::smooth;
use crate::mixer::Sound;
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Rooms of one farm lie within this of each other, m.
pub const SAME_FARM_M: f64 = 30.0;
/// The yard lies this far out from the house's front wall, m.
pub const YARD_OUT_M: f32 = 5.0;
/// Hens are heard within this of the ears, m.
pub const HENS_M: f64 = 70.0;
/// Crows are heard within this of the ears, m.
pub const CROW_M: f64 = 700.0;
/// Farms heard at once, the nearest.
pub const MOST_FARMS: usize = 4;
/// How often the farms are looked for again, s.
const LOOK_EVERY_S: f64 = 2.0;

/// Recorded takes: `rooster` (cockerels crowing), `hens` (a flock clucking about a yard),
/// `hen_cackle` (a hen's egg song).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/farmyard.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/farmyard.json: {e}");
                Vec::new()
            })
    })
}

/// Whether a room's name makes it part of a farm.
pub fn is_farm(name: &str) -> bool {
    name.split(['.', '_', ' ', '-'])
        .any(|p| p.contains("farm") && !p.contains("farmer"))
}

/// How eager the yard is at this sun height (`sun`: sine of its elevation) and hour, and in
/// this rain: (hens 0..1, cockerel's crows per minute).
pub fn eagerness(sun: f32, hour: f32, rain_mm_h: f32) -> (f32, f32) {
    let morning = hour < 12.0;
    // Hens are out from just before sunrise to just after sunset, and go in out of the rain.
    let shelter = 1.0 - 0.8 * smooth(1.0, 5.0, rain_mm_h);
    let hens = smooth(-0.04, 0.06, sun) * shelter;
    // The cockerel: from nautical twilight to a couple of hours after sunrise, eagerly; a
    // crow or so a quarter hour through the day; never in the dark.
    let dawn = if morning {
        smooth(-0.2, -0.1, sun) * (1.0 - smooth(0.3, 0.5, sun))
    } else {
        0.0
    };
    let day = smooth(-0.02, 0.1, sun) * 0.25;
    let crows = (3.0 * dawn).max(day) * (1.0 - 0.6 * smooth(2.0, 8.0, rain_mm_h));
    (hens, crows)
}

/// One farm's yard and what it is doing.
struct Yard {
    at: DVec3,
    /// Which way out of the yard (the house's front), for spreading the flock.
    out: DVec3,
    next_cluck: f64,
    next_crow: f64,
    next_cackle: f64,
    rng: Noise,
}

/// The farmyards near the listener.
#[derive(Resource, Default)]
pub struct Farmyard {
    yards: HashMap<Entity, Yard>,
    next_look: f64,
}

/// One cluck, crow or egg song: a recorded take where there is one, else synthesized.
pub(crate) fn call_sound(
    fs: f32,
    species: &'static str,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Box<dyn Sound> {
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4641_524d));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5941_5244),
    };
    let (rms, max_s) = match species {
        "rooster" => (0.09, 4.5),
        "hen_cackle" => (0.06, 5.0),
        _ => (0.035, 4.0),
    };
    if rec.take(&mut f, species, 0.0, rms, max_s) {
        f.last(max_s + 0.3);
        return Box::new(f);
    }
    let (animal, call) = match species {
        "rooster" => ("rooster", "crow"),
        "hen_cackle" => ("hen", "cackle"),
        _ => ("hen", "cluck"),
    };
    Box::new(AnimalCallSound::new(fs, animal, call, 0.0, 1.0, seed))
}

/// Hens and the cockerel at the farms near the listener.
#[allow(clippy::too_many_arguments)]
pub(crate) fn farmyard_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    env: Env,
    rooms: Query<(Entity, &Room, &GlobalTransform)>,
    mut state: ResMut<Farmyard>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let running = audio.is_running() && settings.farmyard && settings.nature;
    let state = &mut *state;
    if !running {
        state.yards.clear();
        return;
    }
    let ears = audio.listener_position();
    if now >= state.next_look {
        state.next_look = now + LOOK_EVERY_S;
        // The farms in earshot: one yard per farm, in front of its biggest room.
        let mut found: Vec<(Entity, DVec3, DVec3, f32)> = Vec::new();
        for (e, room, at) in &rooms {
            if !is_farm(&room.name) {
                continue;
            }
            let Some(b) = room
                .boxes
                .iter()
                .max_by(|a, b| a.half_extents.length().total_cmp(&b.half_extents.length()))
            else {
                continue;
            };
            let size = b.half_extents.x * b.half_extents.z;
            let front = b.center + Vec3::Z * (b.half_extents.z + YARD_OUT_M);
            let yard = at.transform_point(front.as_dvec3());
            let yard = DVec3::new(
                yard.x,
                at.translation().y - f64::from(b.half_extents.y) + 0.3,
                yard.z,
            );
            if yard.distance(ears) > CROW_M {
                continue;
            }
            let out = (yard - at.translation()).with_y(0.0).normalize_or(DVec3::Z);
            match found.iter_mut().find(|f| f.1.distance(yard) < SAME_FARM_M) {
                Some(f) if f.3 >= size => {}
                Some(f) => *f = (f.0, yard, out, size),
                None => found.push((e, yard, out, size)),
            }
        }
        found.sort_by(|a, b| a.1.distance(ears).total_cmp(&b.1.distance(ears)));
        found.truncate(MOST_FARMS);
        state.yards.retain(|e, _| found.iter().any(|f| f.0 == *e));
        for (e, at, out, _) in found {
            let yard = state.yards.entry(e).or_insert_with(|| {
                let mut rng = Noise::new(0xFA2E_0000 ^ e.to_bits());
                Yard {
                    at,
                    out,
                    next_cluck: now + f64::from(rng.range(0.2, 2.0)),
                    next_crow: now + f64::from(rng.range(1.0, 12.0)),
                    next_cackle: now + f64::from(rng.range(20.0, 120.0)),
                    rng,
                }
            });
            yard.at = at;
            yard.out = out;
        }
    }
    let w = &env.weather;
    let sun = w.sun_direction.dot(env.up(ears));
    let (hens, crows) = eagerness(sun, w.time_of_day_h, w.precipitation_mm_h);
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for yard in state.yards.values_mut() {
        let d = yard.at.distance(ears);
        let side = DVec3::new(-yard.out.z, 0.0, yard.out.x);
        // Hens: a cluck every second or few about the yard, fewer as they settle or shelter.
        if now >= yard.next_cluck {
            let rng = &mut yard.rng;
            yard.next_cluck = now
                + if hens > 0.05 {
                    f64::from(rng.range(0.8, 3.0) / hens.max(0.3))
                } else {
                    // Still in the coop: look again soon.
                    2.0
                };
            if hens > 0.05 && d < HENS_M {
                let spot = yard.at
                    + side * f64::from(rng.range(-5.0, 5.0))
                    + yard.out * f64::from(rng.range(-1.5, 4.0));
                let seed = u64::from(rng.next_u32()) << 32 | u64::from(rng.next_u32());
                let v = audio.play_boxed(
                    call_sound(fs, "hens", seed, &mut recordings, wait),
                    PlayOptions::at(spot)
                        .range(2.0, HENS_M as f32)
                        .gain_db(-4.0 + 10.0 * hens.log10().max(-1.0))
                        .reverb(0.15)
                        .outdoors(),
                );
                if !v.is_none() {
                    cues.write(AudioCue {
                        voice: v,
                        position: Some(spot),
                        name: "farmyard.hens".into(),
                        loudness: 0.03,
                    });
                }
            }
        }
        // The egg song: a morning thing, every few minutes.
        if now >= yard.next_cackle {
            let rng = &mut yard.rng;
            yard.next_cackle = now + f64::from(rng.range(150.0, 420.0));
            let morning = (6.5..12.5).contains(&w.time_of_day_h);
            if morning && hens > 0.5 && d < HENS_M * 2.0 {
                let spot = yard.at - yard.out * 2.0 + side * f64::from(rng.range(-4.0, 4.0));
                let seed = u64::from(rng.next_u32()) << 32 | u64::from(rng.next_u32());
                let v = audio.play_boxed(
                    call_sound(fs, "hen_cackle", seed, &mut recordings, wait),
                    PlayOptions::at(spot)
                        .range(3.0, 150.0)
                        .reverb(0.2)
                        .outdoors(),
                );
                if !v.is_none() {
                    cues.write(AudioCue {
                        voice: v,
                        position: Some(spot),
                        name: "farmyard.cackle".into(),
                        loudness: 0.06,
                    });
                }
            }
        }
        // The cockerel: crows at a rate, each a little apart from the last.
        if now >= yard.next_crow {
            let rng = &mut yard.rng;
            yard.next_crow = now
                + if crows > 0.05 {
                    f64::from(60.0 / crows * rng.range(0.6, 1.4))
                } else {
                    // Not his hour: look again soon, so first light is not missed.
                    f64::from(rng.range(3.0, 8.0))
                };
            if crows > 0.05 && d < CROW_M {
                // On the fence or the midden at the yard's edge.
                let spot = yard.at + yard.out * 3.0 + side * f64::from(rng.range(-6.0, 6.0));
                let seed = u64::from(rng.next_u32()) << 32 | u64::from(rng.next_u32());
                let v = audio.play_boxed(
                    call_sound(fs, "rooster", seed, &mut recordings, wait),
                    PlayOptions::at(spot)
                        .range(6.0, CROW_M as f32)
                        .reverb(0.3)
                        .outdoors(),
                );
                if !v.is_none() {
                    cues.write(AudioCue {
                        voice: v,
                        position: Some(spot),
                        name: "farmyard.rooster".into(),
                        loudness: 0.2,
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn farms_are_known_by_name() {
        assert!(is_farm("yard.farmhouse"));
        assert!(is_farm("valley.farm.kitchen"));
        assert!(is_farm("hill_farm"));
        assert!(!is_farm("valley.tavern"));
        assert!(!is_farm("farmer.cottage"));
    }

    #[test]
    fn the_cockerel_crows_at_dawn_and_the_hens_keep_the_day() {
        // Before sunrise in the morning: crows, the hens still in.
        let (h, c) = eagerness(-0.12, 5.5, 0.0);
        assert!(h < 0.01 && c > 1.0, "{h} {c}");
        // Midday: hens about, the odd crow.
        let (h, c) = eagerness(0.8, 12.5, 0.0);
        assert!(h > 0.99 && c > 0.1 && c < 0.5, "{h} {c}");
        // Night: nothing.
        let (h, c) = eagerness(-0.4, 23.0, 0.0);
        assert!(h == 0.0 && c == 0.0, "{h} {c}");
        // Evening twilight: no dawn chorus of crows.
        let (_, c) = eagerness(-0.12, 19.5, 0.0);
        assert_eq!(c, 0.0);
        // Heavy rain: the hens shelter.
        let (h, _) = eagerness(0.8, 12.5, 8.0);
        assert!(h < 0.3, "{h}");
    }

    #[test]
    fn the_synthesized_calls_sound() {
        let fs = 48_000.0;
        let mut recordings = Recordings::default();
        for species in ["rooster", "hens", "hen_cackle"] {
            let mut s = call_sound(fs, species, 3, &mut recordings, false);
            let mut x = vec![0.0; (fs * 3.0) as usize];
            s.fill(&mut x);
            let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(
                x.iter().all(|v| v.is_finite()) && peak > 0.01,
                "{species} {peak}"
            );
        }
    }
}
