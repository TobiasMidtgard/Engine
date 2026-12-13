//! In disguise, heard (NPC AI's `disguise.rs`): the player in someone else's clothes, and the
//! moments the clothes stop working.
//!
//! * **Suspicious.** When one of those the disguise imitates looks the player over ("Do I know
//!   you?": `suspicious`, actor the player), the player's heart is heard quickening and their
//!   breath held (the hunt's [`Hunted`], close), tighter for a few seconds as the look goes on.
//! * **Talked past.** A lie that works (`talked_past`), or the look ebbing away unanswered
//!   ([`EBB_S`]), lets the breath out.
//! * **Seen through.** `unmasked`, `seen_through` or `disguise_blown`: the heart leaps, a gasp,
//!   and the sting of a crime seen (the same the menus play), so the player knows the coat no
//!   longer covers them.
//!
//! Putting the clothes on and off is the pack's equip sound (`interface.rs`), not here. The
//! villagers' words are barks.
//!
//! As Hitman's suspicion and Kingdom Come: Deliverance's guards: the danger is told to the
//! player in their own body before anyone shouts.

use engine_core::prelude::*;
use engine_world::StoryEvent;

use crate::belongings;
use crate::dsp::Noise;
use crate::foley::Foley;
use crate::hunt::Hunted;
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, VoiceId};

/// The one disguised is the player if this near the ears, m.
pub const PLAYER_M: f64 = 8.0;
/// A look not followed up for this long ebbs away, s.
pub const EBB_S: f64 = 10.0;
/// The look tightens over this long, s: the breath is held from [`HOLD_NEAR`].
const TIGHTEN_S: f64 = 3.0;
const START_NEAR: f32 = 0.55;
const HOLD_NEAR: f32 = 0.9;
/// The heart under the world, dB.
const HEART_DB: f32 = -3.0;

/// How a disguise story word is heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    Suspicious,
    TalkedPast,
    SeenThrough,
    Off,
}

impl Moment {
    pub fn of(kind: &str) -> Option<Self> {
        Some(match kind {
            "suspicious" => Self::Suspicious,
            "talked_past" => Self::TalkedPast,
            "unmasked" | "seen_through" | "disguise_blown" => Self::SeenThrough,
            "undisguise" => Self::Off,
            _ => return None,
        })
    }
}

/// A look under way: the player's heart, since when, the last word of it.
#[derive(Debug, Clone, Copy)]
struct Look {
    heart: VoiceId,
    since: f64,
    word: f64,
}

#[derive(Resource, Debug, Default)]
pub(crate) struct Disguises {
    look: Option<Look>,
    /// The last time the disguise was seen through (one sting for an unmasking and the alarm
    /// words after it).
    stung: Option<f64>,
}

/// The sting of being seen.
fn sting(fs: f32, seed: u64) -> Foley {
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5354_494e));
    belongings::crime(&mut f, true, &mut Noise::new(seed | 1));
    f
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn disguise_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    mut state: ResMut<Disguises>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let running = audio.is_running() && settings.disguise;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let player = |e: Option<Entity>| {
        e.and_then(|e| places.get(e).ok())
            .is_some_and(|t| t.translation().distance(ears) < PLAYER_M)
    };
    // The look tightening, or ebbing away.
    if let Some(l) = state.look {
        if !running || !audio.is_playing(l.heart) {
            state.look = None;
        } else if now - l.word > EBB_S {
            audio.set_param(l.heart, "lost", 1.0);
            state.look = None;
        } else {
            let k = ((now - l.since) / TIGHTEN_S).clamp(0.0, 1.0) as f32;
            audio.set_param(l.heart, "near", START_NEAR + (HOLD_NEAR - START_NEAR) * k);
        }
    }
    for s in stories.read() {
        let Some(m) = Moment::of(&s.kind) else {
            continue;
        };
        if !running || !player(s.actor) {
            continue;
        }
        match m {
            Moment::Suspicious => {
                if let Some(l) = &mut state.look {
                    l.word = now;
                    continue;
                }
                let seed = audio.next_seed();
                let mut h = Hunted::new(fs, seed, &mut recordings, wait);
                crate::Sound::set_param(&mut h, "near", START_NEAR);
                let id = audio.play_boxed(Box::new(h), PlayOptions::ui().gain_db(HEART_DB));
                if !id.is_none() {
                    state.look = Some(Look {
                        heart: id,
                        since: now,
                        word: now,
                    });
                    cues.write(AudioCue {
                        voice: id,
                        position: None,
                        name: "disguise.suspicious".into(),
                        loudness: 0.2,
                    });
                }
            }
            Moment::TalkedPast | Moment::Off => {
                if let Some(l) = state.look.take() {
                    audio.set_param(l.heart, if m == Moment::Off { "stop" } else { "lost" }, 1.0);
                    if m == Moment::TalkedPast {
                        cues.write(AudioCue {
                            voice: l.heart,
                            position: None,
                            name: "disguise.talked_past".into(),
                            loudness: 0.1,
                        });
                    }
                }
            }
            Moment::SeenThrough => {
                if state.stung.is_some_and(|t| now - t < 6.0) {
                    continue;
                }
                state.stung = Some(now);
                // The heart leaps and they gasp: the look's own heart, or one that starts so.
                let heart = match state.look.take() {
                    Some(l) => Some(l.heart),
                    None => {
                        let seed = audio.next_seed();
                        let mut h = Hunted::new(fs, seed, &mut recordings, wait);
                        crate::Sound::set_param(&mut h, "near", HOLD_NEAR);
                        let id = audio.play_boxed(Box::new(h), PlayOptions::ui().gain_db(HEART_DB));
                        (!id.is_none()).then_some(id)
                    }
                };
                if let Some(h) = heart {
                    audio.set_param(h, "found", 1.0);
                }
                let seed = audio.next_seed();
                let id =
                    audio.play_boxed(Box::new(sting(fs, seed)), PlayOptions::ui().gain_db(-2.0));
                if !id.is_none() {
                    cues.write(AudioCue {
                        voice: id,
                        position: None,
                        name: "disguise.seen_through".into(),
                        loudness: 0.4,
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
    fn disguise_words_say_how_they_are_heard() {
        assert_eq!(Moment::of("suspicious"), Some(Moment::Suspicious));
        assert_eq!(Moment::of("talked_past"), Some(Moment::TalkedPast));
        for k in ["unmasked", "seen_through", "disguise_blown"] {
            assert_eq!(Moment::of(k), Some(Moment::SeenThrough));
        }
        assert_eq!(Moment::of("undisguise"), Some(Moment::Off));
        assert_eq!(Moment::of("disguise"), None);
    }
}
