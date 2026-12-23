//! Villagers heard talking. The NPCs stop in the street to talk, talk at table, and sit out by
//! their doors of an evening talking by turns, but only their hands moved: each turn is the
//! `talk_gesture` animation param, and nothing was said. Now whoever has the turn murmurs in
//! their own stand-in voice ([`crate::babble`], the register their sex and age call for), a
//! sentence after another for as long as the turn lasts, and stops when it ends; now and then
//! one who was listening laughs at the end of a turn. Nothing is subtitled (the words are not
//! real; only a bark or a scripted line says something).
//!
//! Sitting out of an evening, a stool is heard set down on the stones, and its creak as one
//! sits down on it or gets up.
//!
//! Only the nearest few talkers are voiced ([`MAX_TALKERS`]), quietly: a conversation is heard
//! at a few meters and lost past [`TALK_M`], under any bark.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::Speaking;
use engine_world::animation::AnimationParams;

use crate::babble::{Babble, hash};
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::speech::{Looks, VoiceLibrary, look_of};
use crate::{Audio, AudioCue, AudioSettings, Clock, PlayOptions, VoiceId};

/// A conversation is heard within this, meters.
pub const TALK_M: f32 = 22.0;
/// Talkers voiced at once, the nearest.
pub const MAX_TALKERS: usize = 5;
/// A stool or a creak is heard within this, meters.
pub const STOOL_M: f32 = 14.0;
/// Height of a mouth over the feet, standing and sitting, meters.
const MOUTH_M: f64 = 1.6;
const SEATED_MOUTH_M: f64 = 1.15;
/// Talk sits well under a bark or a line meant for you.
const TALK_DB: f32 = -9.0;
/// A listener laughs at the end of one turn in this many.
const LAUGH_IN: u64 = 7;

/// What people say to each other, for its rhythm only (it is murmured, never shown).
const SMALL_TALK: &[&str] = &[
    "Did you hear what the miller's boy went and did?",
    "Well, I said to her, I said, you'll not get it cheaper anywhere.",
    "It'll rain before the week's out, mark my words.",
    "And the price of salt again, can you believe it?",
    "She's been poorly since the feast, poor thing.",
    "I told him to mend that fence before the goats got out.",
    "They say there's wolves come down as far as the ford.",
    "Oh, he'll come round, he always does.",
    "No, no, it was the other one, with the red cap.",
    "We'll have the hay in by Thursday if it holds.",
    "You never did! What did she say to that?",
    "That's what I keep telling them, but nobody listens.",
    "My back's been at me all day with the washing.",
    "Is your Tom still apprenticed to the cooper?",
    "Ah well, there's nothing to be done about it now.",
    "The reeve was round again asking after the rents.",
    "I'd not trust that one as far as I could throw him.",
    "Lovely bit of bread your sister brought over.",
    "Mind, it's not like it was when we were young.",
    "Three days that cart's been stood in the lane.",
    "Have you seen the size of the new bell?",
    "Aye, and the beer's gone thin at the inn as well.",
    "She'll be wed by the spring, you see if she isn't.",
    "Well I never. Who'd have thought it.",
    "Go on then, tell me, what happened next?",
    "He's a good lad, really, just wants a firm hand.",
    "We had a fox at the hens again last night.",
    "Fair's on the green in a fortnight, they reckon.",
];

/// A laugh, for its rhythm.
const LAUGHS: &[&str] = &["Ha ha ha!", "Ha! Ha ha.", "Heh heh heh.", "Ha ha!"];

struct Talker {
    voice: VoiceId,
    /// Sentences said this turn.
    said: u32,
    /// The turn's start, to pick its sentences.
    turn: u64,
}

/// Who is talking, who sits, who carries a stool.
#[derive(Resource, Default)]
pub struct Talk {
    talking: HashMap<Entity, Talker>,
    /// Each body's last `sit` and `carry_stool` (0 or 1).
    seated: HashMap<Entity, (bool, bool)>,
    turns: u64,
}

/// A stool knocked down on the stones, or the creak of one sat on. `down` is set down.
fn stool_sound(fs: f32, down: bool, seed: u64) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5354_4F4F));
    if down {
        // Its legs on the cobbles: one, then the rest.
        for (k, at) in [0.0, rng.range(0.02, 0.05)].into_iter().enumerate() {
            f.strike(
                at,
                0.002,
                if k == 0 { 0.35 } else { 0.22 },
                modes(
                    fs,
                    rng.range(320.0, 420.0),
                    &[(1.0, 0.05, 1.0), (2.6, 0.035, 0.5), (4.3, 0.02, 0.3)],
                ),
            );
            f.burst(at, 0.03, Biquad::bandpass(fs, 1_800.0, 1.0), 0.03, 0.01);
        }
        f.last(0.5);
    } else {
        // The seat's joints taking the weight.
        let c = f.burst(
            0.0,
            0.3,
            Biquad::bandpass(fs, rng.range(600.0, 900.0), 6.0),
            0.05,
            0.3,
        );
        c.grains = 0.4;
        c.wobble = rng.range(9.0, 15.0);
        f.last(0.5);
    }
    f
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn talk_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    library: Res<VoiceLibrary>,
    bodies: Query<(Entity, &AnimationParams, &GlobalTransform, Option<&Name>)>,
    speaking: Query<(), With<Speaking>>,
    looks: Looks,
    mut state: ResMut<Talk>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !audio.is_running() || !settings.talk {
        for (_, t) in state.talking.drain() {
            audio.stop(t.voice, 0.2);
        }
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();

    // The nearest with the turn.
    let mut turns: Vec<(f64, Entity, DVec3, String, bool)> = bodies
        .iter()
        .filter(|(_, p, ..)| p.get("talk_gesture") > 0.5)
        .map(|(e, p, t, n)| {
            let seated = p.get("sit") > 0.5;
            let mouth = if seated { SEATED_MOUTH_M } else { MOUTH_M };
            let at = t.translation() + DVec3::Y * mouth;
            let name = n.map_or_else(|| format!("villager {}", e.index()), |n| n.to_string());
            (at.distance(ears), e, at, name, seated)
        })
        .filter(|t| t.0 < TALK_M as f64 && speaking.get(t.1).is_err())
        .collect();
    turns.sort_by(|a, b| a.0.total_cmp(&b.0));
    turns.truncate(MAX_TALKERS);

    // Turns that ended: the voice stops, and a listener may laugh.
    let ended: Vec<Entity> = state
        .talking
        .keys()
        .copied()
        .filter(|e| !turns.iter().any(|t| t.1 == *e))
        .collect();
    for e in ended {
        let Some(t) = state.talking.remove(&e) else {
            continue;
        };
        audio.stop(t.voice, 0.25);
        if t.said == 0 || !hash(&t.turn.to_le_bytes()).is_multiple_of(LAUGH_IN) {
            continue;
        }
        // The one nearest the talker who is listening (not talking) laughs.
        let Ok((_, _, at, _)) = bodies.get(e) else {
            continue;
        };
        let at = at.translation();
        if let Some((le, lp, lt, ln)) = bodies
            .iter()
            .filter(|(o, p, t, _)| {
                *o != e && p.get("talk_gesture") < 0.5 && t.translation().distance(at) < 3.0
            })
            .min_by(|a, b| {
                a.2.translation()
                    .distance(at)
                    .total_cmp(&b.2.translation().distance(at))
            })
        {
            let mouth = if lp.get("sit") > 0.5 {
                SEATED_MOUTH_M
            } else {
                MOUTH_M
            };
            let p = lt.translation() + DVec3::Y * mouth;
            if p.distance(ears) < TALK_M as f64 {
                let name = ln.map_or_else(|| format!("villager {}", le.index()), |n| n.to_string());
                let profile = library.profile_for(&name, look_of(&looks, le));
                let text = LAUGHS[(t.turn % LAUGHS.len() as u64) as usize];
                let laugh = Babble::new(fs, text, profile, "happy", t.turn);
                let id = audio.play(
                    laugh,
                    talk_options(p, le).delay(0.15).gain_db(TALK_DB + 1.0),
                );
                if !id.is_none() {
                    cues.write(AudioCue {
                        voice: id,
                        position: Some(p),
                        name: "talk.laugh".into(),
                        loudness: 0.08,
                    });
                }
            }
        }
    }

    // Whoever has the turn says a sentence, and another when it is done.
    for (_, e, at, name, _) in turns {
        let turn = match state.talking.get(&e) {
            Some(t) if audio.is_playing(t.voice) => continue,
            Some(t) => t.turn,
            None => {
                state.turns += 1;
                hash(&[e.to_bits().to_le_bytes(), state.turns.to_le_bytes()].concat())
            }
        };
        let said = state.talking.get(&e).map_or(0, |t| t.said);
        let k = hash(&[turn.to_le_bytes(), u64::from(said).to_le_bytes()].concat());
        let text = SMALL_TALK[(k % SMALL_TALK.len() as u64) as usize];
        let profile = library.profile_for(&name, look_of(&looks, e));
        let voice = Babble::new(fs, text, profile, "", k);
        // A breath between sentences.
        let gap = if said == 0 { 0.0 } else { 0.35 };
        let id = audio.play(voice, talk_options(at, e).delay(gap).gain_db(TALK_DB));
        if said == 0 && !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: "talk".into(),
                loudness: 0.08,
            });
        }
        state.talking.insert(
            e,
            Talker {
                voice: id,
                said: said + 1,
                turn,
            },
        );
    }

    // Stools set down and sat on.
    let mut seen: std::collections::HashSet<Entity> = Default::default();
    for (e, p, t, _) in &bodies {
        let sit = p.get("sit") > 0.5;
        let carry = p.get("carry_stool") > 0.5;
        let was = state.seated.get(&e).copied();
        if sit || carry || was.is_some() {
            seen.insert(e);
        }
        let Some((was_sit, was_carry)) = was else {
            if sit || carry {
                state.seated.insert(e, (sit, carry));
            }
            continue;
        };
        if (sit, carry) == (was_sit, was_carry) {
            continue;
        }
        state.seated.insert(e, (sit, carry));
        let at = t.translation();
        if at.distance(ears) > STOOL_M as f64 {
            continue;
        }
        let down = was_carry && !carry;
        let creak = sit != was_sit;
        for (play, is_down, lift) in [(down, true, 0.05), (creak, false, 0.45)] {
            if !play {
                continue;
            }
            let p = at + DVec3::Y * lift;
            let seed =
                hash(&[e.to_bits().to_le_bytes(), [is_down as u8; 8]].concat()) ^ state.turns;
            let id = audio.play_boxed(
                Box::new(stool_sound(fs, is_down, seed)),
                PlayOptions::at(p).range(1.0, STOOL_M).reverb(0.1),
            );
            if !id.is_none() {
                cues.write(AudioCue {
                    voice: id,
                    position: Some(p),
                    name: if is_down { "stool.down" } else { "stool.creak" }.into(),
                    loudness: 0.05,
                });
            }
        }
    }
    state.seated.retain(|e, _| seen.contains(e));
}

fn talk_options(at: DVec3, who: Entity) -> PlayOptions {
    PlayOptions::at(at)
        .range(1.2, TALK_M)
        .reverb(0.15)
        .no_propagation_delay()
        // On the world bus: murmured talk must not duck the world as a line meant for you does.
        .clock(Clock::Real(1.0))
        .follow(who)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    #[test]
    fn small_talk_is_said_in_a_sentence_or_so_and_a_stool_is_heard() {
        let profile = crate::babble::VoiceProfile::from_look("Meg", 0.0, 40.0);
        for text in SMALL_TALK {
            let s = crate::babble::babble_secs(text, &profile, "");
            assert!((1.0..6.0).contains(&s), "{text}: {s}");
        }
        for down in [true, false] {
            let mut f = stool_sound(48_000.0, down, 3);
            let mut buf = vec![0.0f32; 48_000];
            let n = f.fill(&mut buf);
            let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
            assert!(peak > 0.005 && peak < 0.9, "{down} {peak}");
        }
    }
}
