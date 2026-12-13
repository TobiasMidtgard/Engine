//! Sneaking past, heard in the player's own body (NPC AI's `notice.rs`: a villager makes
//! someone out over a moment, stares when unsure, goes to look, and gives up or knows).
//!
//! * **Hm?** A villager growing curious about the player (`curious`, actor the player,
//!   target the villager): the player's heart is heard quickening and their breath caught and
//!   held while it stares ([`Hunted`], the hunt's hidden heart, close).
//! * **Who's there?** A villager coming to look (`search`): the heart thuds harder and the
//!   breath is held as it comes near, and eases as it looks about further off, as when hiding
//!   from the hue.
//! * **Must have been the wind.** When the last one watching gives up (`gave_up`), or its
//!   stare ebbs away unanswered, the breath is let out long and the heart slows.
//! * **There you are.** Made out by one already watching (`noticed`): the heart leaps and a
//!   gasp. One that simply knows the player at a glance (a greeting) is not a scare.
//!
//! The villagers' "Hm?", "Who's there?" and "Must have been the wind" are barks.
//!
//! As Thief and Splinter Cell tell the player a guard's half-sighting, and Hitman and Kingdom
//! Come: Deliverance their own nerves, before anyone raises the alarm.

use std::collections::HashMap;

use engine_core::prelude::*;
use engine_world::StoryEvent;

use crate::hunt::{Hunted, nearness};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, VoiceId};

/// The one made out is the player if this near the ears, m.
pub const PLAYER_M: f64 = 8.0;
/// A stare not renewed for this long has ebbed, s (NPC AI's `STARE_S` and `EBB_AFTER_S`).
pub const STARE_EBB_S: f64 = 7.0;
/// A search not given up nor renewed for this long is over, s (NPC AI's `SEARCH_GIVE_UP_S`).
pub const SEARCH_EBB_S: f64 = 35.0;
/// The heart under the world, dB.
const HEART_DB: f32 = -4.0;
/// Stared at from this near, the breath is held, m.
const STARE_HOLD_M: f64 = 12.0;

/// How a villager is minding the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Watching {
    /// Staring, unsure.
    Curious,
    /// Gone to look.
    Search,
}

/// What a noticing word does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    Watch(Watching),
    GaveUp,
    Noticed,
}

impl Notice {
    pub fn of(kind: &str) -> Option<Self> {
        Some(match kind {
            "curious" => Self::Watch(Watching::Curious),
            "search" => Self::Watch(Watching::Search),
            "gave_up" => Self::GaveUp,
            "noticed" => Self::Noticed,
            _ => return None,
        })
    }
}

/// How hard the heart goes and whether the breath is held, for a villager `d` m off.
pub fn tension(how: Watching, d: f64) -> f32 {
    match how {
        // Stared at: caught and held while it is near enough to see a breath.
        Watching::Curious => {
            if d < STARE_HOLD_M {
                0.92
            } else {
                0.7
            }
        }
        Watching::Search => nearness(d as f32).max(0.5),
    }
}

/// The villagers minding the player, and the player's heart while any do.
#[derive(Resource, Debug, Default)]
pub struct Sneaking {
    watchers: HashMap<Entity, (Watching, f64)>,
    heart: Option<VoiceId>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn sneak_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    mut state: ResMut<Sneaking>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let running = audio.is_running() && settings.sneaking;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let at = |e: Option<Entity>| e.and_then(|e| places.get(e).ok()).map(|t| t.translation());
    let player = |e: Option<Entity>| at(e).is_some_and(|p| p.distance(ears) < PLAYER_M);
    let st = &mut *state;
    let mut seen = false;
    for s in stories.read() {
        let Some(n) = Notice::of(&s.kind) else {
            continue;
        };
        let Some(who) = s.target else {
            continue;
        };
        match n {
            Notice::Watch(how) if running && player(s.actor) => {
                st.watchers.insert(who, (how, now));
            }
            Notice::GaveUp => {
                st.watchers.remove(&who);
            }
            Notice::Noticed if st.watchers.remove(&who).is_some() && player(s.actor) => {
                seen = true;
            }
            _ => {}
        }
    }
    // Stares ebbed, searches over, watchers gone.
    st.watchers.retain(|e, (how, since)| {
        let ebb = match how {
            Watching::Curious => STARE_EBB_S,
            Watching::Search => SEARCH_EBB_S,
        };
        now - *since < ebb && places.get(*e).is_ok()
    });
    if let Some(h) = st.heart
        && (!running || !audio.is_playing(h))
    {
        st.heart = None;
    }
    if seen && running {
        // The heart leaps and they gasp: the watch's own heart, or one that starts so.
        let heart = st.heart.take().or_else(|| {
            let mut h = Hunted::new(fs, audio.next_seed(), &mut recordings, wait);
            crate::Sound::set_param(&mut h, "near", 0.95);
            let id = audio.play_boxed(Box::new(h), PlayOptions::ui().gain_db(HEART_DB));
            (!id.is_none()).then_some(id)
        });
        if let Some(h) = heart {
            audio.set_param(h, "found", 1.0);
            cues.write(AudioCue {
                voice: h,
                position: None,
                name: "sneak.seen".into(),
                loudness: 0.3,
            });
        }
        st.watchers.clear();
        return;
    }
    // The tightest of those watching.
    let near = st
        .watchers
        .iter()
        .filter_map(|(e, (how, _))| at(Some(*e)).map(|p| tension(*how, p.distance(ears))))
        .fold(None, |m: Option<f32>, t| Some(m.map_or(t, |m| m.max(t))));
    match (near, st.heart) {
        (Some(n), Some(h)) => audio.set_param(h, "near", n),
        (Some(n), None) if running => {
            let mut h = Hunted::new(fs, audio.next_seed(), &mut recordings, wait);
            crate::Sound::set_param(&mut h, "near", n);
            let id = audio.play_boxed(Box::new(h), PlayOptions::ui().gain_db(HEART_DB));
            if !id.is_none() {
                st.heart = Some(id);
                cues.write(AudioCue {
                    voice: id,
                    position: None,
                    name: "sneak.watched".into(),
                    loudness: 0.2,
                });
            }
        }
        (None, Some(h)) => {
            // Slipped by: the breath let out.
            audio.set_param(h, "lost", 1.0);
            st.heart = None;
            cues.write(AudioCue {
                voice: h,
                position: None,
                name: "sneak.slipped_by".into(),
                loudness: 0.1,
            });
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noticing_words_say_what_they_do() {
        assert_eq!(
            Notice::of("curious"),
            Some(Notice::Watch(Watching::Curious))
        );
        assert_eq!(Notice::of("search"), Some(Notice::Watch(Watching::Search)));
        assert_eq!(Notice::of("gave_up"), Some(Notice::GaveUp));
        assert_eq!(Notice::of("noticed"), Some(Notice::Noticed));
        assert_eq!(Notice::of("greet"), None);
    }

    #[test]
    fn a_stare_holds_the_breath_near_and_a_search_tightens_as_it_comes() {
        assert!(tension(Watching::Curious, 5.0) > 0.9);
        assert!(tension(Watching::Curious, 20.0) < 0.9);
        let far = tension(Watching::Search, 25.0);
        let near = tension(Watching::Search, 1.5);
        assert!(near > far && near > 0.9 && far >= 0.5, "{near} {far}");
    }
}
