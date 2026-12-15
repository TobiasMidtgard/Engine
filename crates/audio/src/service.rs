//! Church on the day of rest (NPC AI's service: `church_bell`, `service` and `sermon` story
//! words, the place the church's room), heard:
//!
//! * **The bell** (`church_bell`, one a toll): the church's tower bell struck once a toll,
//!   from its belfry above the church's roof, for the quarter hour the town walks in.
//! * **Standing, kneeling, sitting** (`service` as each step begins): the whole church moving
//!   at once, the pews creaking and the clothes rustling all down the nave; knees knocking
//!   down onto the boards for the prayers.
//! * **The hymns** (`service` steps 2 and 5): the congregation singing the Old Hundredth in
//!   unison ([`crate::merry::Hymn`]), as many voices as there are people in the church, until
//!   the next step begins; then it fades.
//! * **The blessing** (step 6): the priest's "Go in peace" is his own line; the church
//!   answers with a sung "Amen".
//! * **Out** (step 7): the rows filing out, the benches creaking as they get up, feet on the
//!   boards.
//!
//! The sermon is the priest's own spoken lines (NPC AI says them); the prayers are
//! [`crate::worship`]'s chant. The church is found by its room's name in
//! [`engine_world::Indoors`]; without one, where the priest is.

use std::collections::HashMap;

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::animation::AnimationParams;
use engine_world::{Indoors, StoryEvent};

use crate::bells::{Bell, BellKind, RingBell, Ringing};
use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::modes;
use crate::merry::{Hymn, hymn_tune};
use crate::recordings::Recordings;
use crate::singing::Throat;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, VoiceId};

/// The service heard within this, m (the bell carries on its own reach).
pub const SERVICE_M: f64 = 70.0;
/// The church's bell: a village church's tower bell, kg.
pub const CHURCH_BELL_KG: f32 = 650.0;
/// The belfry stands this far above the top of the church's room, m.
const BELFRY_ABOVE_M: f64 = 4.0;
/// A hymn not ended by the next step is ended after this, s.
const LONGEST_HYMN_S: f64 = 150.0;
/// Singers at most and at least.
const MOST_SINGERS: usize = 12;
const FEWEST_SINGERS: usize = 3;

/// What a step of the service sounds like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    /// Everyone getting to their feet (for a hymn).
    Stand,
    /// Everyone down on their knees (the prayers).
    Kneel,
    /// Everyone sitting (the sermon).
    Sit,
    /// The sung "Amen" (the blessing).
    Amen,
    /// The rows filing out.
    Out,
}

impl Move {
    /// From the step (NPC AI's `Step`: 0 bell, 1 gathering, 2 hymn, 3 prayer, 4 sermon, 5 last
    /// hymn, 6 blessing, 7 out).
    pub fn of_step(step: u8) -> Option<Self> {
        Some(match step {
            2 | 5 => Move::Stand,
            3 => Move::Kneel,
            4 => Move::Sit,
            6 => Move::Amen,
            7 => Move::Out,
            _ => return None,
        })
    }

    pub fn cue(self) -> &'static str {
        match self {
            Move::Stand => "service.stand",
            Move::Kneel => "service.kneel",
            Move::Sit => "service.sit",
            Move::Amen => "service.amen",
            Move::Out => "service.out",
        }
    }
}

/// A step's sound for `people` in the church.
pub(crate) fn move_sound(
    fs: f32,
    what: Move,
    people: usize,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5345_5256),
    };
    let n = people.clamp(2, MOST_SINGERS);
    let len = match what {
        Move::Stand | Move::Sit | Move::Kneel => {
            // The whole church at once, over a second or two: pews, clothes, a knee or a boot.
            let spread = 1.2 + 0.08 * n as f32;
            for k in 0..n {
                let at = rng.range(0.0, spread) * (k as f32 / n as f32).sqrt();
                if k % 2 == 0 || what == Move::Sit {
                    crate::worship::shift(&mut m.foley, &mut rec, at, &mut rng);
                }
                rec.take(&mut m.foley, "cloth", at + 0.05, 0.008, 0.5);
                match what {
                    Move::Kneel => {
                        if !rec.take(&mut m.foley, "kneel", at + 0.2, 0.012, 0.6) {
                            m.foley.strike(
                                at + 0.2,
                                0.005,
                                0.08,
                                modes(
                                    fs,
                                    rng.range(110.0, 150.0),
                                    &[(1.0, 0.05, 1.0), (2.4, 0.03, 0.4)],
                                ),
                            );
                        }
                    }
                    Move::Stand => {
                        // A boot shifting on the boards.
                        let b = m.foley.burst(
                            at + 0.3,
                            0.08,
                            Biquad::bandpass(fs, rng.range(500.0, 800.0), 0.8),
                            0.02,
                            0.01,
                        );
                        b.grains = 0.5;
                    }
                    _ => {}
                }
            }
            spread + 1.0
        }
        Move::Amen => {
            // "A-men", sung together in unison: fa held, falling to mi, the men an octave
            // under, a little apart; the "m" hummed between.
            let tune = hymn_tune();
            let tonic = rng.range(330.0, 370.0);
            let fa = tonic * tune.mode.ratio(3);
            let mi = tonic * tune.mode.ratio(2);
            for k in 0..n {
                let (throat, woman) = Throat::of(seed.wrapping_add(k as u64 * 7_919 + 3));
                let oct = if woman && k % 2 == 0 { 1.0 } else { 0.5 };
                let late = rng.range(0.0, 0.1);
                let err = 2f32.powf(rng.range(-0.18, 0.18) / 12.0);
                let gain = 0.9 / (n as f32).sqrt();
                m.voice(
                    throat,
                    fa * oct * err,
                    None,
                    "ah",
                    0.7,
                    late,
                    0.12,
                    1.15 + late,
                    0.05,
                    gain,
                );
                m.voice(
                    throat,
                    mi * oct * err,
                    None,
                    "mm",
                    0.55,
                    1.2 + late,
                    0.03,
                    1.32 + late,
                    0.03,
                    gain,
                );
                m.voice(
                    throat,
                    mi * oct * err,
                    None,
                    "eh",
                    0.65,
                    1.33 + late,
                    0.05,
                    3.2 + late,
                    0.6,
                    gain,
                );
            }
            4.0
        }
        Move::Out => {
            // Row by row: the benches creaking as they get up, feet on the boards, a cough.
            let mut t = 0.0;
            for k in 0..n {
                crate::worship::shift(&mut m.foley, &mut rec, t, &mut rng);
                for s in 0..4 {
                    let at = t + 0.5 + s as f32 * rng.range(0.45, 0.6);
                    if !rec.take(&mut m.foley, "floorboard", at, 0.006, 0.4) {
                        let b = m.foley.burst(
                            at,
                            0.07,
                            Biquad::bandpass(fs, rng.range(400.0, 700.0), 0.8),
                            0.015,
                            0.01,
                        );
                        b.grains = 0.5;
                    }
                }
                if k == n / 2 {
                    rec.take(&mut m.foley, "cough", t + 1.0, 0.02, 1.2);
                }
                t += rng.range(0.5, 0.9);
            }
            t + 2.6
        }
    };
    m.len = len;
    m.foley.last(len);
    m
}

/// A church as the service finds it: the middle of its nave, and its belfry.
fn church_of(indoors: Option<&Indoors>, room: &str) -> Option<(DVec3, DVec3)> {
    let r = indoors?.rooms.iter().find(|r| r.name == room)?;
    let back = r.to_local.inverse();
    // The biggest box is the nave.
    let b = r.boxes.iter().max_by(|a, b| {
        let v = |x: &engine_world::RoomBox| x.half_extents.x * x.half_extents.y * x.half_extents.z;
        v(a).total_cmp(&v(b))
    })?;
    let mid = back.transform_point3(b.center.as_dvec3());
    let floor = back.transform_point3((b.center - Vec3::Y * b.half_extents.y).as_dvec3());
    let top = back.transform_point3((b.center + Vec3::Y * b.half_extents.y).as_dvec3());
    Some((
        DVec3::new(mid.x, floor.y + 1.5, mid.z),
        top + DVec3::Y * BELFRY_ABOVE_M,
    ))
}

#[derive(Debug, Clone, Copy)]
struct Singing {
    voice: VoiceId,
    since: f64,
    singers: usize,
}

/// Services going.
#[derive(Resource, Default)]
pub struct Services {
    /// The priest of each church's service, as last told.
    priests: HashMap<String, Entity>,
    /// The hymn sung in each church.
    hymns: HashMap<String, Singing>,
    played: u64,
}

/// The church's service heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn service_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    indoors: Option<Res<Indoors>>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    people: Query<&GlobalTransform, With<AnimationParams>>,
    mut state: ResMut<Services>,
    mut recordings: ResMut<Recordings>,
    mut bells: MessageWriter<RingBell>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    let indoors = indoors.as_deref();
    let running = audio.is_running() && settings.church_service;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    // Who is in the church (the priest among them).
    let inside = |room: &str| -> usize {
        let Some(r) = indoors.and_then(|i| i.rooms.iter().find(|r| r.name == room)) else {
            return 0;
        };
        people
            .iter()
            .filter(|t| r.contains(t.translation() + DVec3::Y * 0.5))
            .count()
    };
    let mut moments: Vec<(DVec3, Move, usize)> = Vec::new();
    for ev in stories.read() {
        match ev.kind.as_str() {
            "church_bell" | "service" | "sermon" => {}
            _ => continue,
        }
        if let Some(p) = ev.actor {
            st.priests.insert(ev.place.clone(), p);
        }
        let priest_at = st
            .priests
            .get(&ev.place)
            .and_then(|p| places.get(*p).ok())
            .map(|t| t.translation());
        let church = church_of(indoors, &ev.place);
        match ev.kind.as_str() {
            "church_bell" => {
                let Some(belfry) = church
                    .map(|c| c.1)
                    .or(priest_at.map(|p| p + DVec3::Y * 12.0))
                else {
                    continue;
                };
                if running {
                    bells.write(RingBell {
                        bell: None,
                        position: belfry,
                        kind: Some(Bell {
                            kind: BellKind::Tower,
                            mass_kg: CHURCH_BELL_KG,
                            hours: false,
                        }),
                        ringing: Ringing::Once,
                    });
                }
            }
            "service" => {
                let step = ev.amount.round().clamp(0.0, 255.0) as u8;
                // Whatever was sung is over when the next step begins.
                if let Some(h) = st.hymns.remove(&ev.place) {
                    audio.set_param(h.voice, "end", 1.0);
                }
                let Some(at) = church.map(|c| c.0).or(priest_at) else {
                    continue;
                };
                let people = inside(&ev.place).saturating_sub(1).max(FEWEST_SINGERS);
                if let Some(what) = Move::of_step(step) {
                    moments.push((at, what, people));
                }
                if (step == 2 || step == 5) && running && at.distance(ears) < SERVICE_M {
                    st.played += 1;
                    let seed = 0x5356_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
                    let singers = people.min(MOST_SINGERS);
                    let voice = audio.play_boxed(
                        Box::new(Hymn::new(fs, singers, seed)),
                        PlayOptions::at(at)
                            .range(3.0, SERVICE_M as f32)
                            .gain_db(2.0)
                            .reverb(0.45),
                    );
                    if !voice.is_none() {
                        st.hymns.insert(
                            ev.place.clone(),
                            Singing {
                                voice,
                                since: now,
                                singers,
                            },
                        );
                        cues.write(AudioCue {
                            voice,
                            position: Some(at),
                            name: "service.hymn".into(),
                            loudness: 0.5,
                        });
                    }
                }
            }
            _ => {}
        }
    }
    // Hymns follow how many are singing; none goes on for ever.
    let rooms: Vec<String> = st.hymns.keys().cloned().collect();
    for room in rooms {
        let h = st.hymns[&room];
        if !running || now - h.since > LONGEST_HYMN_S {
            audio.set_param(h.voice, "end", 1.0);
            st.hymns.remove(&room);
            continue;
        }
        let n = inside(&room)
            .saturating_sub(1)
            .clamp(FEWEST_SINGERS, MOST_SINGERS);
        if n != h.singers && indoors.is_some() {
            audio.set_param(h.voice, "singers", n as f32);
            if let Some(s) = st.hymns.get_mut(&room) {
                s.singers = n;
            }
        }
    }
    if !running {
        return;
    }
    for (at, what, people) in moments {
        if at.distance(ears) > SERVICE_M {
            continue;
        }
        st.played += 1;
        let seed = 0x5356_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let m = move_sound(fs, what, people, seed, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(m),
            PlayOptions::at(at)
                .range(3.0, SERVICE_M as f32)
                .gain_db(if what == Move::Amen { 4.0 } else { 6.0 })
                .reverb(0.45),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: what.cue().into(),
                loudness: 0.2,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    #[test]
    fn every_step_is_heard_ends_and_none_clip() {
        let mut rec = Recordings::default();
        for what in [Move::Stand, Move::Kneel, Move::Sit, Move::Amen, Move::Out] {
            for (seed, people) in [(3, 2), (8, 12), (21, 40)] {
                let mut m = move_sound(48_000.0, what, people, seed, &mut rec, false);
                let mut buf = vec![0.0f32; 48_000 * 20];
                let n = m.fill(&mut buf);
                let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
                assert!(n > 0 && n < buf.len(), "{what:?} ends");
                assert!(peak > 0.003 && peak < 1.0, "{what:?} peak {peak}");
            }
        }
    }

    #[test]
    fn the_steps_are_told_from_their_numbers() {
        assert_eq!(Move::of_step(0), None);
        assert_eq!(Move::of_step(1), None);
        assert_eq!(Move::of_step(2), Some(Move::Stand));
        assert_eq!(Move::of_step(3), Some(Move::Kneel));
        assert_eq!(Move::of_step(4), Some(Move::Sit));
        assert_eq!(Move::of_step(5), Some(Move::Stand));
        assert_eq!(Move::of_step(6), Some(Move::Amen));
        assert_eq!(Move::of_step(7), Some(Move::Out));
    }
}
