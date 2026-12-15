//! The church at prayer (NPC AI's worship: the priest at the altar, the folk on the benches).
//! The priest's prayer at the altar (animation param `pray`, in a room named for a church or
//! chapel) is heard chanted on a psalm tone; when the benches are full (three or more others
//! sitting or praying in the room) it is mass: the chant louder, and the congregation heard
//! under it, coughing, shifting on the creaking benches, a child fretting, answering "Amen"
//! together, and the little sanctus bell rung at the elevation. The church's stone answers
//! with its reverb when you are inside, and its walls muffle it outside.
//!
//! * The priest's hours, alone at the altar on a working day, are the same chant, quietly.
//! * The congregation is heard round where they sit.
//!
//! As the Sunday mass at Rattay's church in Kingdom Come: Deliverance.

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::Indoors;
use engine_world::animation::AnimationParams;

use crate::babble::{Babble, VoiceProfile};
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::funeral::Chant;
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, VoiceId};

/// The church at prayer heard within this, m.
pub const MASS_M: f64 = 45.0;
/// This many others at prayer with the priest make it mass.
pub const CONGREGATION: usize = 3;
/// The congregation's sounds laid out this long at a time, s.
const CYCLE_S: f32 = 40.0;
/// Words in the names of rooms for worship (NPC AI's `public_rooms` for worship).
const CHURCH: [&str; 7] = [
    "church",
    "chapel",
    "temple",
    "shrine",
    "kirk",
    "abbey",
    "cathedral",
];
/// What the congregation answers.
const RESPONSES: [&str; 4] = ["Amen.", "Et cum spiritu tuo.", "Amen.", "Deo gratias."];

/// Is the room named `name` one for worship?
pub fn is_church(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    CHURCH.iter().any(|w| n.contains(w))
}

/// The sanctus bell: a small altar bell shaken three times.
fn sanctus(f: &mut Foley, at: f32, rng: &mut Noise) {
    let fs = f.fs;
    let hz = rng.range(1_500.0, 1_900.0);
    let mut t = at;
    for _ in 0..3 {
        for k in 0..4 {
            f.strike(
                t + k as f32 * rng.range(0.07, 0.1),
                0.0004,
                if k == 0 { 0.3 } else { 0.18 },
                modes(
                    fs,
                    hz,
                    &[
                        (1.0, 1.6, 1.0),
                        (2.0, 1.0, 0.45),
                        (2.42, 0.8, 0.35),
                        (3.0, 0.6, 0.25),
                        (4.2, 0.4, 0.15),
                    ],
                ),
            );
        }
        t += rng.range(1.6, 2.2);
    }
}

/// Someone shifting on a bench: the wood creaking, cloth.
pub(crate) fn shift(f: &mut Foley, rec: &mut Rec, at: f32, rng: &mut Noise) {
    let fs = f.fs;
    if !rec.take(f, "floorboard", at, 0.015, 1.0) {
        let rate = rng.range(30.0, 50.0);
        f.squeal(
            at,
            (0.4 * rate) as u32,
            rate,
            0.03,
            modes(
                fs,
                rng.range(220.0, 360.0),
                &[(1.0, 0.05, 1.0), (2.3, 0.03, 0.5)],
            ),
        );
    }
    let s = f.burst(at, 0.6, Biquad::bandpass(fs, 1_600.0, 0.6), 0.02, 0.3);
    s.grains = 0.6;
}

/// A cough in the congregation: a recorded one, else the synthesis.
fn cough(f: &mut Foley, rec: &mut Rec, at: f32, seed: u64) {
    if rec.take(f, "cough", at, 0.03, 2.0) {
        return;
    }
    let c = crate::troubles::cough(f.fs, seed, 0.3);
    f.strikes.extend(c.strikes.into_iter().map(|mut s| {
        s.at += (at * f.fs) as u32;
        s
    }));
    f.bursts.extend(c.bursts.into_iter().map(|mut b| {
        b.at += (at * f.fs) as u32;
        b
    }));
    f.len = f.len.max(c.len + (at * f.fs) as u32);
}

/// The congregation for one cycle: coughs, benches creaking, feet; the sanctus bell on
/// `bell`.
pub(crate) fn congregation_sound(
    fs: f32,
    seed: u64,
    people: usize,
    bell: bool,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4d41_5353));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x434f_4e47),
    };
    // More people, more of everything: a cough or a creak every few seconds in a full church.
    let busy = (people as f32 / 8.0).clamp(0.4, 2.0);
    let mut at = rng.range(0.5, 3.0);
    while at < CYCLE_S {
        if rng.range(0.0, 1.0) < 0.4 {
            cough(&mut f, &mut rec, at, rng.next_u32() as u64);
        } else {
            shift(&mut f, &mut rec, at, &mut rng);
        }
        at += rng.range(2.5, 7.0) / busy;
    }
    // Feet on the flags: someone coming in late, or a child led out.
    let feet = rng.range(5.0, CYCLE_S - 6.0);
    for k in 0..6 {
        f.burst(
            feet + k as f32 * rng.range(0.5, 0.6),
            0.05,
            Biquad::bandpass(fs, 900.0, 0.8),
            0.05,
            0.05,
        );
    }
    if bell {
        sanctus(&mut f, rng.range(8.0, CYCLE_S - 8.0), &mut rng);
    }
    f.last(CYCLE_S + 0.5);
    f
}

/// A service being heard: the priest's chant, and when the congregation is next laid out.
#[derive(Debug, Clone)]
struct Service {
    priest: Entity,
    chant: VoiceId,
    mass: bool,
    next: f64,
    cycles: u32,
}

#[derive(Resource, Debug, Default)]
pub(crate) struct Worship {
    service: Option<Service>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn worship_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    indoors: Option<Res<Indoors>>,
    people: Query<(Entity, &AnimationParams, &GlobalTransform)>,
    mut state: ResMut<Worship>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let running = audio.is_running() && settings.worship;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let room_of = |p: DVec3| {
        indoors
            .as_ref()
            .and_then(|i| i.room_at(p).map(|r| r.name.clone()))
    };
    // The nearest priest at the altar in a church, and who is at prayer with them.
    let mut found: Option<(f64, Entity, DVec3, Vec<DVec3>)> = None;
    if running {
        for (who, p, t) in &people {
            if p.get("pray") <= 0.5 {
                continue;
            }
            let at = t.translation();
            let d = at.distance(ears);
            if d > MASS_M || found.as_ref().is_some_and(|f| f.0 <= d) {
                continue;
            }
            let Some(room) = room_of(at).filter(|r| is_church(r)) else {
                continue;
            };
            let flock: Vec<DVec3> = people
                .iter()
                .filter(|(e, q, _)| *e != who && (q.get("sit") > 0.5 || q.get("pray") > 0.5))
                .map(|(_, _, t)| t.translation())
                .filter(|p| room_of(*p).as_deref() == Some(room.as_str()))
                .collect();
            found = Some((d, who, at, flock));
        }
    }
    // The service heard ends when its priest stops or another is nearer.
    if let Some(s) = &state.service {
        let keep = found
            .as_ref()
            .is_some_and(|f| f.1 == s.priest && (f.3.len() >= CONGREGATION) == s.mass);
        if !keep || !audio.is_playing(s.chant) {
            audio.set_param(s.chant, "stop", 2.0);
            state.service = None;
        }
    }
    let Some((_, priest, at, flock)) = found else {
        return;
    };
    let mass = flock.len() >= CONGREGATION;
    if state.service.is_none() {
        let seed = audio.next_seed();
        let chant = audio.play_boxed(
            Box::new(Chant::new(fs, seed)),
            PlayOptions::at(at + DVec3::Y * 1.6)
                .range(3.0, MASS_M as f32)
                .gain_db(if mass { 0.0 } else { -10.0 })
                .follow(priest),
        );
        if chant.is_none() {
            return;
        }
        cues.write(AudioCue {
            voice: chant,
            position: Some(at),
            name: if mass {
                "worship.mass"
            } else {
                "worship.hours"
            }
            .into(),
            loudness: 0.3,
        });
        state.service = Some(Service {
            priest,
            chant,
            mass,
            next: now,
            cycles: 0,
        });
    }
    let Some(s) = state.service.as_mut() else {
        return;
    };
    if !s.mass || now < s.next {
        return;
    }
    // The congregation for the next while, round where they sit.
    let centre = flock.iter().copied().sum::<DVec3>() / flock.len() as f64;
    let seed = audio.next_seed();
    let mut rng = Noise::new(seed | 1);
    // The sanctus bell in the first cycle heard and every third after.
    let bell = s.cycles % 3 == 0;
    let id = audio.play_boxed(
        Box::new(congregation_sound(
            fs,
            seed,
            flock.len(),
            bell,
            &mut recordings,
            wait,
        )),
        PlayOptions::at(centre + DVec3::Y * 1.0).range(3.0, MASS_M as f32),
    );
    if !id.is_none() {
        cues.write(AudioCue {
            voice: id,
            position: Some(centre),
            name: "worship.congregation".into(),
            loudness: 0.15,
        });
    }
    // Their answer, all together, once in the while.
    let when = rng.range(6.0, CYCLE_S - 6.0);
    let text = RESPONSES[(seed as usize >> 5) % RESPONSES.len()];
    for (k, p) in flock.iter().take(8).enumerate() {
        let v = seed.wrapping_add(k as u64 * 0x9E37);
        let profile = VoiceProfile::from_name(&format!("parishioner {v}"));
        let id = audio.play_boxed(
            Box::new(Babble::new(fs, text, profile, "", v)),
            PlayOptions::at(*p + DVec3::Y * 1.2)
                .range(2.0, MASS_M as f32)
                .gain_db(-8.0)
                .delay(when + rng.range(0.0, 0.25)),
        );
        if k == 0 && !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(*p),
                name: "worship.amen".into(),
                loudness: 0.1,
            });
        }
    }
    s.cycles += 1;
    s.next = now + CYCLE_S as f64 - 0.5;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    #[test]
    fn churches_are_known_by_name() {
        assert!(is_church("valley.church.nave"));
        assert!(is_church("Halfbell Chapel"));
        assert!(!is_church("valley.inn.taproom"));
    }

    #[test]
    fn the_congregation_coughs_and_shifts_and_the_bell_rings_when_asked() {
        const FS: f32 = 48_000.0;
        let mut rec = Recordings::default();
        let mut level = Vec::new();
        for bell in [false, true] {
            let mut c = congregation_sound(FS, 4, 12, bell, &mut rec, true);
            let mut x = vec![0.0; (CYCLE_S * FS) as usize + 1_000];
            let got = c.fill(&mut x);
            x.truncate(got);
            assert!(x.iter().all(|v| v.is_finite()));
            let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.02 && peak < 1.0, "peak {peak}");
            // The bell rings: energy around its pitch.
            let hi: f32 = x
                .windows(2)
                .map(|w| (w[1] - w[0]) * (w[1] - w[0]))
                .sum::<f32>();
            level.push(hi);
        }
        assert!(
            level[1] > level[0],
            "the bell adds bright ringing: {level:?}"
        );
    }
}
