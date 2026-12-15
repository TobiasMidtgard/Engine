//! A village taking cover, heard: when a wolf or a bear comes in among the houses, or a fight
//! breaks out, the villagers run indoors (NPC AI's `danger.rs`), and the doors they shut
//! behind them are already heard ([`crate::doors`]). Now, once each is in, the bar goes
//! across: an oak beam slid through its iron staples and dropped home with a heavy knock. At
//! most houses a shutter is yanked to as well, banging against its frame, and its own bar
//! drops. When it has been quiet a while (`all_clear`) the bars are lifted out and stood
//! against the wall, and the shutters pushed open, one house after another.
//!
//! From the story words `sheltered` and `all_clear` (target: the villager), heard where the
//! villager is, a little muffled by the door between.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;

use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::shops::{board_knock, hinge, slide, tap};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Heard this far, m.
pub const REACH_M: f32 = 40.0;
/// After `sheltered`, the bar goes across this long after (s, lo..hi): the door shut first.
pub const BAR_AFTER_S: [f32; 2] = [0.7, 1.3];
/// After `all_clear`, a house opens up within this long (s): not all at once.
pub const OPEN_WITHIN_S: f32 = 2.5;
/// A villager barring the door twice this soon is heard once (s).
const AGAIN_S: f64 = 20.0;

/// What a house did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cover {
    /// The bar across, and maybe a shutter yanked to.
    Barred { shutter: bool },
    /// The bar lifted out, and maybe the shutter pushed open.
    Opened { shutter: bool },
}

impl Cover {
    fn cue(self) -> &'static str {
        match self {
            Cover::Barred { .. } => "cover.barred",
            Cover::Opened { .. } => "cover.opened",
        }
    }
}

/// The beam slid through its staples and dropped home.
fn bar_across(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32) {
    // Lifted off its pegs ...
    tap(f, rng, at, 0.6);
    // ... slid through the iron ...
    slide(f, rng, at + 0.08, 0.35);
    let fs = f.fs;
    let b = f.burst(
        at + 0.1,
        0.3,
        Biquad::bandpass(fs, rng.range(1_800.0, 2_400.0), 2.5),
        0.02,
        0.3,
    );
    b.grains = 0.3;
    // ... and dropped home.
    board_knock(f, rng, rec, at + 0.48, 1.2);
    f.strike(
        at + 0.48,
        0.002,
        0.12,
        modes(
            fs,
            rng.range(900.0, 1_200.0),
            &[(1.0, 0.12, 1.0), (2.4, 0.08, 0.4)],
        ),
    );
}

/// The beam lifted out and stood against the wall.
fn bar_out(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32) {
    tap(f, rng, at, 0.8);
    slide(f, rng, at + 0.06, 0.4);
    board_knock(f, rng, rec, at + 0.7, 0.5);
}

/// A shutter yanked to in a hurry: a short groan, a bang, its bar dropped.
fn shutter_yanked(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32) {
    hinge(f, rng, at, 0.25, 0.1);
    board_knock(f, rng, rec, at + 0.28, 1.1);
    tap(f, rng, at + 0.55, 1.0);
    tap(f, rng, at + 0.6, 0.4);
}

/// A shutter pushed open: its bar out, the hinge's slow groan, the board against the wall.
fn shutter_pushed(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32) {
    tap(f, rng, at, 0.7);
    hinge(f, rng, at + 0.15, 0.7, 0.07);
    board_knock(f, rng, rec, at + 0.9, 0.8);
}

/// One house's moment, and how long it lasts (s).
pub(crate) fn cover_sound(
    fs: f32,
    what: Cover,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> (Foley, f32) {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x434f_5645));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4241_5252),
    };
    let len = match what {
        Cover::Barred { shutter } => {
            bar_across(&mut f, &mut rng, &mut rec, 0.0);
            if shutter {
                let at = rng.range(0.9, 1.6);
                shutter_yanked(&mut f, &mut rng, &mut rec, at);
                at + 1.2
            } else {
                1.3
            }
        }
        Cover::Opened { shutter } => {
            bar_out(&mut f, &mut rng, &mut rec, 0.0);
            if shutter {
                let at = rng.range(1.4, 3.0);
                shutter_pushed(&mut f, &mut rng, &mut rec, at);
                at + 1.6
            } else {
                1.4
            }
        }
    };
    f.last(len);
    (f, len)
}

/// Houses barred and opened lately, and moments waiting their turn.
#[derive(Resource, Default)]
pub struct Covers {
    /// Each villager's last bar across (real s).
    barred: HashMap<Entity, f64>,
    /// Moments to come: when (real s), where, what.
    waiting: Vec<(f64, DVec3, Cover)>,
    rng: Option<Noise>,
    played: u64,
}

impl Covers {
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }
}

/// The village taking cover and coming out again, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn cover_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    mut state: ResMut<Covers>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !settings.cover {
        stories.clear();
        return;
    }
    let now = time.real_elapsed_secs_f64();
    let st = &mut *state;
    let rng = st.rng.get_or_insert_with(|| Noise::new(0x434f_5645_5253));
    for ev in stories.read() {
        let kind = ev.kind.as_str();
        if kind != "sheltered" && kind != "all_clear" {
            continue;
        }
        let Some(who) = ev.target else { continue };
        let Some(at) = places.get(who).ok().map(|t| t.translation()) else {
            continue;
        };
        // Most houses have a shutter to see to as well.
        let shutter = rng.chance(0.65);
        if kind == "sheltered" {
            if st.barred.get(&who).is_some_and(|t| now - t < AGAIN_S) {
                continue;
            }
            st.barred.insert(who, now);
            let after = rng.range(BAR_AFTER_S[0], BAR_AFTER_S[1]) as f64;
            st.waiting
                .push((now + after, at, Cover::Barred { shutter }));
        } else {
            st.barred.remove(&who);
            let after = rng.range(0.3, OPEN_WITHIN_S) as f64;
            st.waiting
                .push((now + after, at, Cover::Opened { shutter }));
        }
    }
    if !audio.is_running() {
        st.waiting.clear();
        return;
    }
    let due: Vec<(DVec3, Cover)> = {
        let (due, later): (Vec<_>, Vec<_>) = st.waiting.drain(..).partition(|w| w.0 <= now);
        st.waiting = later;
        due.into_iter().map(|w| (w.1, w.2)).collect()
    };
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (at, what) in due {
        if at.distance(ears) > REACH_M as f64 {
            continue;
        }
        st.played += 1;
        let seed = 0x434f_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let (f, _) = cover_sound(fs, what, seed, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(at + DVec3::Y * 1.2)
                .range(1.5, REACH_M)
                .gain_db(-3.0)
                .reverb(0.25)
                .outdoors(),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: what.cue().into(),
                loudness: 0.5,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    #[test]
    fn every_house_moment_sounds_and_ends() {
        let mut recordings = Recordings::default();
        for what in [
            Cover::Barred { shutter: false },
            Cover::Barred { shutter: true },
            Cover::Opened { shutter: false },
            Cover::Opened { shutter: true },
        ] {
            let (mut f, len) = cover_sound(48_000.0, what, 3, &mut recordings, false);
            let mut buf = vec![0.0; (len * 48_000.0) as usize + 4_800];
            let n = f.fill(&mut buf);
            assert!(n < buf.len(), "{what:?} ends");
            let peak = buf.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.02 && peak < 1.0, "{what:?} peak {peak}");
        }
    }
}
