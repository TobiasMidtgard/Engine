//! Someone praying alone, heard: NPC AI's `pray` (a villager at the altar between services,
//! the priest at the graveside or over the vows), Animation's `kneel_to_pray`, `praying` and
//! `rise_from_prayer` (`build/humanoid/trades.rs`). A service's congregation is
//! `worship.rs`; this is one body.
//!
//! * **Down** (`pray` up): the cloth, one knee knocking down on the boards or flags
//!   ([`FIRST_KNEE_AT`]) and the other ([`SECOND_KNEE_AT`]).
//! * **The prayer**: whispered under the breath, a line at a time with a pause between
//!   ([`LINE_EVERY_S`]), from [`MURMUR_FROM_S`] after going down. Not in a church, where
//!   `worship.rs` chants the prayer at the altar.
//! * **Up** (`pray` down): a knee lifted, a foot set and the weight on it, the clothes.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::Indoors;
use engine_world::animation::AnimationParams;

use crate::babble::{Babble, VoiceProfile};
use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::Noise;
use crate::foley::modes;
use crate::recordings::Recordings;
use crate::rescue::{kneel, scuff, sleeve};
use crate::speech::{Looks, look_of};
use crate::worship::is_church;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, VoiceId};

/// NPC AI's parameter (0 or 1).
pub const PRAY: &str = "pray";
/// Animation's `kneel_to_pray` (2 s): one knee at 0.42 of it, the other at 0.7.
pub const FIRST_KNEE_AT: f32 = 0.84;
pub const SECOND_KNEE_AT: f32 = 1.4;
/// The whispered prayer: from this long after going down, a line this often (s).
pub const MURMUR_FROM_S: f64 = 2.4;
pub const LINE_EVERY_S: f64 = 6.5;
/// Lines prayed under the breath.
const LINES: [&str; 6] = [
    "Our Father, who art in heaven, hallowed be thy name.",
    "Thy kingdom come, thy will be done, on earth as it is in heaven.",
    "Forgive us our trespasses, as we forgive those who trespass against us.",
    "Lead us not into temptation, but deliver us from evil.",
    "Keep them in thy care, and grant them rest.",
    "Hear me, Lord, and have mercy on me, a sinner.",
];
/// Heard within this, m (a whisper; the knees a little further).
pub const PRAYER_M: f32 = 9.0;

/// A moment of prayer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prayer {
    Down,
    Line,
    Up,
}

impl Prayer {
    pub fn cue(self) -> &'static str {
        match self {
            Self::Down => "prayer.down",
            Self::Line => "prayer.line",
            Self::Up => "prayer.up",
        }
    }
}

/// Going down, or getting up.
pub(crate) fn kneeling_sound(
    fs: f32,
    down: bool,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5052_4159),
    };
    if down {
        sleeve(&mut m.foley, &mut rec, 0.2);
        for at in [FIRST_KNEE_AT, SECOND_KNEE_AT] {
            kneel(&mut m.foley, &mut rec, &mut rng, at);
            m.foley.strike(
                at + 0.01,
                0.004,
                0.06,
                modes(
                    fs,
                    rng.range(120.0, 160.0),
                    &[(1.0, 0.04, 1.0), (2.4, 0.02, 0.4)],
                ),
            );
        }
        m.len = SECOND_KNEE_AT + 0.8;
    } else {
        sleeve(&mut m.foley, &mut rec, 0.1);
        // A knee lifted, the foot set, the weight onto it.
        scuff(&mut m.foley, &mut rec, 0.85, 0.7);
        m.foley.strike(
            0.9,
            0.004,
            0.04,
            modes(
                fs,
                rng.range(100.0, 140.0),
                &[(1.0, 0.04, 1.0), (2.2, 0.02, 0.3)],
            ),
        );
        scuff(&mut m.foley, &mut rec, 1.45, 0.5);
        m.len = 2.2;
    }
    m
}

/// One praying, followed.
struct Praying {
    next_line: f64,
    lines: usize,
    murmur: Option<VoiceId>,
}

/// Prayers heard.
#[derive(Resource, Default)]
pub struct Prayers {
    /// Each one's `pray` last frame.
    was: HashMap<Entity, f32>,
    praying: HashMap<Entity, Praying>,
    running: bool,
    played: u64,
    heard: Vec<Prayer>,
}

impl Prayers {
    /// What has been heard (tests).
    pub fn heard(&self) -> &[Prayer] {
        &self.heard
    }
}

/// Kneeling to pray, the prayer whispered, getting up (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn prayer_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    people: Query<(Entity, &AnimationParams, &GlobalTransform)>,
    looks: Looks,
    indoors: Option<Res<Indoors>>,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Prayers>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    let mut found: Vec<(Entity, Prayer, DVec3)> = Vec::new();
    for (e, params, gt) in &people {
        let v = params.get(PRAY);
        let was = st.was.get(&e).copied().unwrap_or(0.0);
        if v != was {
            st.was.insert(e, v);
        }
        let p = gt.translation();
        if st.running && was <= 0.5 && v > 0.5 {
            found.push((e, Prayer::Down, p));
            st.praying.insert(
                e,
                Praying {
                    next_line: now + MURMUR_FROM_S,
                    lines: (e.to_bits() as usize) % LINES.len(),
                    murmur: None,
                },
            );
        } else if was > 0.5 && v <= 0.5 {
            if let Some(pr) = st.praying.remove(&e)
                && let Some(id) = pr.murmur
            {
                audio.stop(id, 0.3);
            }
            if st.running {
                found.push((e, Prayer::Up, p));
            }
        } else if let Some(pr) = st.praying.get_mut(&e)
            && now >= pr.next_line
        {
            pr.next_line = now + LINE_EVERY_S;
            let church = indoors
                .as_ref()
                .and_then(|i| i.room_at(p))
                .is_some_and(|r| is_church(&r.name));
            if !church {
                found.push((e, Prayer::Line, p));
            }
        }
    }
    st.running = true;
    st.was.retain(|e, v| *v != 0.0 && people.contains(*e));
    st.praying.retain(|e, _| people.contains(*e));
    if found.is_empty() || !audio.is_running() || !settings.worship {
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (who, what, feet) in found {
        if feet.distance(ears) > f64::from(PRAYER_M) {
            continue;
        }
        st.played += 1;
        let seed = 0x5052_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let (sound, at, db): (Box<dyn crate::Sound>, DVec3, f32) = match what {
            Prayer::Line => {
                let Some(pr) = st.praying.get_mut(&who) else {
                    continue;
                };
                let text = LINES[pr.lines % LINES.len()];
                pr.lines += 1;
                let name = format!("praying {}", who.to_bits());
                let profile = match look_of(&looks, who) {
                    Some((sex, age)) => VoiceProfile::from_look(&name, sex, age),
                    None => VoiceProfile::from_name(&name),
                };
                (
                    Box::new(Babble::new(fs, text, profile, "whisper", seed)),
                    feet + DVec3::Y * 1.2,
                    2.0,
                )
            }
            Prayer::Down | Prayer::Up => (
                Box::new(kneeling_sound(
                    fs,
                    what == Prayer::Down,
                    seed,
                    &mut recordings,
                    wait,
                )),
                feet + DVec3::Y * 0.4,
                4.0,
            ),
        };
        let id = audio.play_boxed(
            sound,
            PlayOptions::at(at)
                .range(1.0, PRAYER_M)
                .gain_db(db)
                .reverb(0.3),
        );
        if !id.is_none() {
            st.heard.push(what);
            if what == Prayer::Line
                && let Some(pr) = st.praying.get_mut(&who)
            {
                pr.murmur = Some(id);
            }
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: what.cue().into(),
                loudness: 0.01,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    #[test]
    fn the_knees_go_down_on_the_clip_and_getting_up_ends() {
        let mut rec = Recordings::default();
        for (down, at) in [(true, FIRST_KNEE_AT), (false, 0.9)] {
            let mut m = kneeling_sound(FS, down, 3, &mut rec, false);
            let mut buf = vec![0.0f32; (4.0 * FS) as usize];
            let n = m.fill(&mut buf);
            assert!(n < buf.len(), "never ends");
            let peak = |a: f32, b: f32| {
                buf[(a * FS) as usize..(b * FS) as usize]
                    .iter()
                    .fold(0.0f32, |x, v| x.max(v.abs()))
            };
            let all = peak(0.0, n as f32 / FS);
            assert!(all > 0.003 && all < 0.99, "{all}");
            assert!(peak(at, at + 0.1) > 0.2 * all, "quiet at {at}");
        }
    }
}
