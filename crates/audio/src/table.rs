//! Households at table (NPC AI's meals: villagers sitting down at home to breakfast, dinner
//! and supper). Folk sitting (animation param `sit`) in a room indoors that is not a church
//! or an inn are at their table, and the household is heard eating: the bench scraped back
//! and sat on, bowls set down and filled from the pot when someone is at the hearth
//! (`cook`), spoons knocking and scraping in wooden bowls, a slurp, a cup lifted, drunk from
//! and set down, bread torn and chewed, someone shifting on the bench. Grace is said when
//! the household first sits down. Their talk at table is NPC AI's (spoken lines).
//!
//! * The nearest two tables within [`TABLE_M`] are heard; walls and shutters muffle them
//!   from outside, so walking down a street at dinner time you hear a meal in each house.
//! * A table is heard until the last of them gets up.
//!
//! As a farmhouse at dinner in Kingdom Come: Deliverance, heard through the open door.

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::Indoors;
use engine_world::animation::AnimationParams;

use crate::animal_takes::TakeFile;
use crate::babble::{Babble, VoiceProfile};
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::farming::Laid;
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, VoiceId};

/// Tables heard within this, m.
pub const TABLE_M: f64 = 22.0;
/// At most this many tables heard at once.
pub const MOST_TABLES: usize = 2;
/// A meal laid out this long at a time, s.
const CYCLE_S: f32 = 30.0;
/// Words naming rooms where sitting is not a household at table: the tavern's crowd is the
/// crowd module's, the church's benches are worship's.
const NOT_HOME: [&str; 6] = ["tavern", "inn", "pub", "alehouse", "taproom", "theatre"];
/// Grace before meat.
const GRACES: [&str; 3] = [
    "Bless us, O Lord, and these thy gifts.",
    "For what we are about to receive, Lord, make us thankful.",
    "Give us this day our daily bread. Amen.",
];

/// Recorded takes: `spoon_bowl`, `bowl_down`, `ladle_pot`, `cup_down`, `bench_scrape`,
/// `bread_cut`, `slurp`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/table.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/table.json: {e}");
                Vec::new()
            })
    })
}

/// Is a room named `name` one where people sitting are at their own table?
pub fn is_household(name: &str) -> bool {
    if crate::worship::is_church(name) {
        return false;
    }
    let n = name.to_ascii_lowercase();
    !n.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|w| NOT_HOME.contains(&w))
}

/// A wooden spoon in a bowl: a knock or two on the bowl's side and a scrape round it.
pub(crate) fn spoonful(f: &mut Foley, rec: &mut Rec, at: f32, rng: &mut Noise) {
    if rec.take(f, "spoon_bowl", at, 0.012, 1.4) {
        return;
    }
    let fs = f.fs;
    let bowl = rng.range(650.0, 1_050.0);
    let knocks = if rng.chance(0.5) { 1 } else { 2 };
    for k in 0..knocks {
        f.strike(
            at + k as f32 * rng.range(0.12, 0.22),
            0.0012,
            rng.range(0.05, 0.11),
            modes(
                fs,
                bowl,
                &[(1.0, 0.05, 1.0), (2.1, 0.03, 0.45), (3.6, 0.018, 0.25)],
            ),
        );
    }
    // Round the bottom of the bowl for the last of it.
    if rng.chance(0.6) {
        let s = f.burst(
            at + 0.3,
            rng.range(0.15, 0.3),
            Biquad::bandpass(fs, rng.range(1_400.0, 2_200.0), 1.4),
            0.012,
            0.25,
        );
        s.grains = 0.5;
        s.wobble = 3.0;
    }
}

/// A bowl or trencher set down on the boards.
pub(crate) fn bowl_down(f: &mut Foley, rec: &mut Rec, at: f32, rng: &mut Noise) {
    if rec.take(f, "bowl_down", at, 0.03, 0.8) {
        return;
    }
    let fs = f.fs;
    let hz = rng.range(320.0, 480.0);
    for (k, force) in [(0.0, 0.2), (0.035, 0.07)] {
        f.strike(
            at + k,
            0.0015,
            force,
            modes(
                fs,
                hz,
                &[(1.0, 0.06, 1.0), (2.4, 0.035, 0.5), (4.1, 0.02, 0.3)],
            ),
        );
    }
}

/// The ladle in the pot at the hearth: a scrape round the iron, a knock on the rim, the
/// stew slopped into a bowl.
fn ladle(f: &mut Foley, rec: &mut Rec, at: f32, rng: &mut Noise) {
    if rec.take(f, "ladle_pot", at, 0.03, 2.0) {
        return;
    }
    let fs = f.fs;
    let s = f.burst(at, 0.5, Biquad::bandpass(fs, 1_100.0, 1.0), 0.025, 0.3);
    s.grains = 0.4;
    f.strike(
        at + 0.55,
        0.0008,
        0.12,
        modes(
            fs,
            rng.range(280.0, 360.0),
            &[
                (1.0, 0.5, 1.0),
                (1.59, 0.35, 0.6),
                (2.14, 0.25, 0.4),
                (2.65, 0.2, 0.3),
            ],
        ),
    );
    // The slop: thick and low.
    let s = f.burst(at + 0.8, 0.25, Biquad::lowpass(fs, 700.0, 0.9), 0.05, 0.2);
    s.wobble = 9.0;
}

/// A cup lifted, drunk from and set down.
fn drink(f: &mut Foley, rec: &mut Rec, at: f32, rng: &mut Noise) {
    let sip = if rng.chance(0.6) { "sip" } else { "gulp" };
    rec.take(f, sip, at, 0.01, 1.5);
    if !rec.take(f, "cup_down", at + 1.7, 0.03, 0.6) && !rec.take(f, "mug", at + 1.7, 0.03, 0.6) {
        bowl_down(f, rec, at + 1.7, rng);
    }
}

/// Bread: a piece torn or cut off, bitten and chewed.
fn bread(f: &mut Foley, rec: &mut Rec, at: f32, rng: &mut Noise) {
    if !rec.take(f, "bread_cut", at, 0.015, 1.5) {
        let fs = f.fs;
        let s = f.burst(at, 0.35, Biquad::bandpass(fs, 2_600.0, 0.9), 0.02, 0.2);
        s.grains = 0.9;
    }
    rec.take(f, "bite", at + 1.0, 0.008, 0.6);
    let mut t = at + 1.6;
    for _ in 0..rng.range(1.0, 3.0) as usize {
        rec.take(f, "chew", t, 0.004, 0.4);
        t += rng.range(0.4, 0.6);
    }
}

/// The bench scraped back and sat on.
fn sit_down(f: &mut Foley, rec: &mut Rec, at: f32, rng: &mut Noise) {
    if !rec.take(f, "bench_scrape", at, 0.03, 1.2) {
        let fs = f.fs;
        let rate = rng.range(60.0, 90.0);
        f.squeal(
            at,
            (0.35 * rate) as u32,
            rate,
            0.04,
            modes(
                fs,
                rng.range(180.0, 260.0),
                &[(1.0, 0.04, 1.0), (2.7, 0.03, 0.4)],
            ),
        );
    }
    rec.take(f, "floorboard", at + 0.6, 0.012, 1.0);
}

/// A household at table for one cycle: `diners` eating; `start` when they have just sat
/// down (benches, bowls set out, filled from the pot when `cooking`).
pub(crate) fn meal_sound(
    fs: f32,
    seed: u64,
    diners: usize,
    cooking: bool,
    start: bool,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4d45_414c));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5441_424c),
    };
    let diners = diners.clamp(1, 8);
    let mut eat_from = 0.5;
    if start {
        // Sitting down one after another, then the bowls set out (and filled).
        for k in 0..diners {
            sit_down(
                &mut f,
                &mut rec,
                0.3 + k as f32 * rng.range(0.5, 0.9),
                &mut rng,
            );
        }
        let mut t = 1.0 + diners as f32 * 0.7;
        for _ in 0..diners {
            if cooking {
                ladle(&mut f, &mut rec, t, &mut rng);
                t += 1.1;
            }
            bowl_down(&mut f, &mut rec, t, &mut rng);
            t += rng.range(0.5, 0.9);
        }
        // Grace before they eat.
        eat_from = t + 4.0;
    }
    // Each of them eating at their own pace.
    for _ in 0..diners {
        let mut at = eat_from + rng.range(0.0, 3.0);
        let pace = rng.range(2.4, 4.5);
        while at < CYCLE_S - 1.0 {
            match rng.range(0.0, 1.0) {
                x if x < 0.72 => spoonful(&mut f, &mut rec, at, &mut rng),
                x if x < 0.82 => {
                    // A slurp off the spoon.
                    if !rec.take(&mut f, "slurp", at, 0.006, 1.0) {
                        rec.take(&mut f, "sip", at, 0.006, 0.8);
                    }
                }
                x if x < 0.9 => drink(&mut f, &mut rec, at, &mut rng),
                x if x < 0.96 => bread(&mut f, &mut rec, at, &mut rng),
                _ => {
                    rec.take(&mut f, "floorboard", at, 0.01, 1.0);
                }
            }
            at += pace * rng.range(0.7, 1.4);
        }
    }
    f.last(CYCLE_S + 0.5);
    f
}

/// A table being heard.
#[derive(Debug, Clone)]
struct Table {
    room: String,
    voice: VoiceId,
    next: f64,
}

#[derive(Resource, Debug, Default)]
pub(crate) struct Tables {
    heard: Vec<Table>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn table_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    indoors: Option<Res<Indoors>>,
    people: Query<(&AnimationParams, &GlobalTransform)>,
    mut state: ResMut<Tables>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let running = audio.is_running() && settings.tables;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    // Who sits at which household's table, and whether someone is at that room's hearth.
    let mut rooms: HashMap<String, (Vec<DVec3>, bool)> = HashMap::new();
    if running && let Some(indoors) = indoors.as_ref() {
        for (p, t) in &people {
            let sitting = p.get("sit") > 0.5;
            let cooking = p.get("cook") > 0.5;
            if !sitting && !cooking {
                continue;
            }
            let at = t.translation();
            if at.distance(ears) > TABLE_M + 10.0 {
                continue;
            }
            let Some(room) = indoors
                .room_at(at)
                .filter(|r| r.indoor && is_household(&r.name))
            else {
                continue;
            };
            let e = rooms.entry(room.name.clone()).or_default();
            if sitting {
                e.0.push(at);
            }
            e.1 |= cooking;
        }
    }
    let mut near: Vec<(f64, String, DVec3, usize, bool)> = rooms
        .into_iter()
        .filter(|(_, (at, _))| !at.is_empty())
        .map(|(room, (at, cooking))| {
            let centre = at.iter().copied().sum::<DVec3>() / at.len() as f64;
            (centre.distance(ears), room, centre, at.len(), cooking)
        })
        .filter(|n| n.0 <= TABLE_M)
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    near.truncate(MOST_TABLES);
    // Tables that got up, or are now further than others, fall quiet.
    state.heard.retain(|t| {
        let keep = near.iter().any(|n| n.1 == t.room);
        if !keep {
            audio.set_param(t.voice, "stop", 1.0);
        }
        keep
    });
    for (_, room, centre, diners, cooking) in near {
        let fresh = !state.heard.iter().any(|t| t.room == room);
        if !fresh && state.heard.iter().any(|t| t.room == room && now < t.next) {
            continue;
        }
        let seed = audio.next_seed();
        let id = audio.play_boxed(
            Box::new(Laid::new(meal_sound(
                fs,
                seed,
                diners,
                cooking,
                fresh,
                &mut recordings,
                wait,
            ))),
            PlayOptions::at(centre + DVec3::Y * 0.8)
                .range(1.5, TABLE_M as f32)
                .gain_db(7.0),
        );
        if id.is_none() {
            continue;
        }
        cues.write(AudioCue {
            voice: id,
            position: Some(centre),
            name: "table.meal".into(),
            loudness: 0.08,
        });
        if fresh && diners >= 2 {
            let mut rng = Noise::new(seed ^ 0x4752_4143);
            let text = GRACES[(seed as usize >> 7) % GRACES.len()];
            let profile = VoiceProfile::from_name(&format!("householder {room}"));
            let when = 1.5 + diners as f32 * (0.7 + if cooking { 1.8 } else { 0.7 });
            let grace = audio.play_boxed(
                Box::new(Babble::new(fs, text, profile, "", seed)),
                PlayOptions::at(centre + DVec3::Y * 1.2)
                    .range(1.5, TABLE_M as f32)
                    .gain_db(-6.0)
                    .delay(when + rng.range(0.0, 0.5)),
            );
            if !grace.is_none() {
                cues.write(AudioCue {
                    voice: grace,
                    position: Some(centre),
                    name: "table.grace".into(),
                    loudness: 0.06,
                });
            }
        }
        let next = now + CYCLE_S as f64 - 0.5;
        match state.heard.iter_mut().find(|t| t.room == room) {
            Some(t) => {
                t.voice = id;
                t.next = next;
            }
            None => state.heard.push(Table {
                room,
                voice: id,
                next,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    #[test]
    fn homes_are_tables_and_inns_and_churches_are_not() {
        assert!(is_household("village.cottage_3.hall"));
        assert!(is_household("miller's house kitchen"));
        assert!(is_household("spinner's cottage"));
        assert!(!is_household("valley.inn.taproom"));
        assert!(!is_household("The Drowned Hare tavern"));
        assert!(!is_household("village.church.nave"));
    }

    #[test]
    fn a_meal_is_spoons_and_bowls_all_through_and_busier_with_more_at_table() {
        const FS: f32 = 48_000.0;
        let mut rec = Recordings::default();
        let mut busy = Vec::new();
        for diners in [1, 5] {
            let mut m = meal_sound(FS, 9, diners, true, true, &mut rec, true);
            let mut x = vec![0.0; (CYCLE_S * FS) as usize + 48_000];
            let got = m.fill(&mut x);
            x.truncate(got);
            assert!(x.iter().all(|v| v.is_finite()));
            let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.01 && peak < 1.0, "peak {peak}");
            // Heard all through: something in most of the five-second spans after sitting.
            let span = (5.0 * FS) as usize;
            let lively = x[span..]
                .chunks(span)
                .filter(|c| c.iter().any(|v| v.abs() > 0.003))
                .count();
            assert!(lively >= 4, "lively spans {lively}");
            busy.push(x.iter().map(|v| v * v).sum::<f32>());
        }
        assert!(busy[1] > busy[0], "more at table, more heard: {busy:?}");
    }
}
