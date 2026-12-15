//! A known culprit among the townsfolk (NPC AI's `word.rs`, `law.rs` and `cutpurse.rs`): how
//! the town treats one it knows of, heard.
//!
//! * **Shunned at the stall** (story `shun`, the keeper the target): the keeper's flat hand
//!   comes down on the board, the wares are pulled back across it out of reach with a scrape
//!   and a knock, and a sharp "tch".
//! * **Wary** (story `wary`, the villager the target): beside its muttered word (a bark), one
//!   in three spits on the cobbles as the culprit passes, the rest let out a short hard "hmph"
//!   through the nose. Once a minute for each villager and culprit.
//! * **Known again** (story `recognised`, the guard or witness the target): a sharp gasp a
//!   moment before the hue goes up (`alarm.rs` is the hue).
//! * **Sanctuary** (story `sanctuary`, the culprit the actor, inside a church or shrine): the
//!   iron ring of the door's knocker hammered on the oak, the bell rung in quick strokes to say
//!   that sanctuary is claimed, and the people who followed grumbling at the door if there
//!   are a few.
//! * **Got away** (story `got_away`, the cutpurse the actor): heard only near it, the thief
//!   pulling up and catching its breath in long pants, and a short breathless laugh.
//!
//! The sanctuary knocker is Durham's and Beverley's: a fugitive who reached it and struck it
//! was under the church's peace, and a bell was rung to tell the town (*Sanctuarium
//! Dunelmense*, 1464-1524).

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use std::sync::OnceLock;

use engine_world::{Appearance, StoryEvent};

use crate::animal_takes::TakeFile;
use crate::bells::{Bell, BellSound, Ringing};
use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::singing::Throat;
use crate::speech::{Looks, look_of};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Recorded takes: `hmph`, `tut`, `spit`, `door_knocker`, `table_slap`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/outcast.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/outcast.json: {e}");
                Vec::new()
            })
    })
}

/// A villager's scorn for one culprit is heard at most once in this long (s).
const SCORN_EVERY_S: f64 = 60.0;
/// Those within this of the church door are the ones who followed, m.
const FOLLOWED_M: f64 = 18.0;
/// The thief catching its breath is heard only this near, m.
const GOT_AWAY_M: f64 = 25.0;

/// One moment of the town's scorn, heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scorn {
    /// Turned away at the stall.
    Shun,
    /// Spat at the culprit's feet.
    Spit,
    /// A hard "hmph".
    Hmph,
    /// Known again: a gasp.
    Recognised,
    /// Sanctuary claimed: the knocker and the bell.
    Sanctuary,
    /// A cutpurse got away: panting and a laugh.
    GotAway,
}

impl Scorn {
    pub const ALL: [Scorn; 6] = [
        Scorn::Shun,
        Scorn::Spit,
        Scorn::Hmph,
        Scorn::Recognised,
        Scorn::Sanctuary,
        Scorn::GotAway,
    ];

    fn cue(self) -> &'static str {
        match self {
            Scorn::Shun => "outcast.shun",
            Scorn::Spit => "outcast.spit",
            Scorn::Hmph => "outcast.hmph",
            Scorn::Recognised => "outcast.recognised",
            Scorn::Sanctuary => "outcast.sanctuary",
            Scorn::GotAway => "outcast.got_away",
        }
    }

    /// Heard within this, m.
    pub fn reach(self) -> f32 {
        match self {
            Scorn::Shun => 16.0,
            Scorn::Spit | Scorn::Hmph => 10.0,
            Scorn::Recognised => 14.0,
            Scorn::Sanctuary => 120.0,
            Scorn::GotAway => GOT_AWAY_M as f32,
        }
    }

    fn gain_db(self) -> f32 {
        match self {
            Scorn::Shun => 4.0,
            Scorn::Spit => 5.0,
            Scorn::Hmph => 10.0,
            Scorn::Recognised => 3.0,
            Scorn::Sanctuary => 6.0,
            Scorn::GotAway => 3.0,
        }
    }
}

/// A flat hand slapped down on a wooden board.
fn hand_on_board(f: &mut Foley, rng: &mut Noise, at: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.002,
        0.3 * force,
        modes(
            fs,
            rng.range(220.0, 300.0),
            &[(1.0, 0.07, 1.0), (2.4, 0.04, 0.4), (4.1, 0.02, 0.2)],
        ),
    );
    let b = f.burst(
        at,
        0.04,
        Biquad::bandpass(fs, 1_800.0, 0.8),
        0.12 * force,
        0.02,
    );
    b.grains = 0.6;
}

/// A "tch": the tongue clicked off the teeth, twice.
fn tut(f: &mut Foley, rng: &mut Noise, at: f32) {
    let fs = f.fs;
    for k in 0..2 {
        f.strike(
            at + k as f32 * rng.range(0.09, 0.13),
            0.0004,
            0.05,
            modes(
                fs,
                rng.range(2_800.0, 3_600.0),
                &[(1.0, 0.006, 1.0), (1.7, 0.004, 0.5)],
            ),
        );
    }
}

/// The door knocker: an iron ring hammered on oak.
fn knock(f: &mut Foley, rng: &mut Noise, at: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.003,
        0.6 * force,
        modes(
            fs,
            rng.range(95.0, 115.0),
            &[(1.0, 0.12, 1.0), (2.3, 0.06, 0.4), (3.7, 0.03, 0.2)],
        ),
    );
    f.strike(
        at,
        0.0006,
        0.15 * force,
        modes(
            fs,
            rng.range(850.0, 1_050.0),
            &[(1.0, 0.25, 1.0), (2.76, 0.12, 0.5), (5.4, 0.06, 0.25)],
        ),
    );
}

/// One moment; `look` the one it comes from (sex 0 female .. 1 male, age), `many` the people
/// near.
pub(crate) fn scorn_sound(
    fs: f32,
    what: Scorn,
    seed: u64,
    look: Option<(f32, f32)>,
    many: usize,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let (throat, high) = Throat::of_look(seed, look);
    let base = if high {
        rng.range(200.0, 240.0)
    } else {
        rng.range(100.0, 125.0)
    };
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5343_4f52),
    };
    m.len = match what {
        Scorn::Shun => {
            if !rec.take(&mut m.foley, "table_slap", 0.0, 0.05, 0.5) {
                hand_on_board(&mut m.foley, &mut rng, 0.0, 1.0);
            }
            let f = &mut m.foley;
            // The wares drawn back across the board, knocking together.
            let b = f.burst(
                0.25,
                0.4,
                Biquad::bandpass(fs, rng.range(800.0, 1_100.0), 0.8),
                0.05,
                0.08,
            );
            b.grains = 0.6;
            b.glide = Some((1_100.0, 800.0, 0.8));
            crate::shops::tap(f, &mut rng, 0.62, 0.6);
            crate::shops::tap(f, &mut rng, 0.7, 0.35);
            if !rec.take(f, "tut", 0.95, 0.02, 0.7) {
                tut(f, &mut rng, 0.95);
            }
            1.8
        }
        Scorn::Spit => {
            if rec.take(&mut m.foley, "spit", 0.0, 0.035, 1.6) {
                m.len = 1.7;
                m.foley.last(m.len);
                return m;
            }
            // The breath drawn up, the lips' pop, the spray, and the spittle on the stones.
            let f = &mut m.foley;
            let b = f.burst(0.0, 0.25, Biquad::bandpass(fs, 1_400.0, 1.0), 0.03, 0.6);
            b.glide = Some((1_000.0, 2_000.0, 1.0));
            f.strike(
                0.3,
                0.002,
                0.2,
                modes(fs, rng.range(160.0, 220.0), &[(1.0, 0.02, 1.0)]),
            );
            let b = f.burst(0.3, 0.09, Biquad::highpass(fs, 2_500.0, 0.7), 0.08, 0.01);
            b.grains = 0.7;
            let at = 0.3 + rng.range(0.35, 0.45);
            let b = f.burst(at, 0.05, Biquad::bandpass(fs, 1_600.0, 1.2), 0.05, 0.005);
            b.grains = 0.8;
            1.1
        }
        Scorn::Hmph => {
            if rec.take(&mut m.foley, "hmph", 0.0, 0.05, 0.5) {
                m.len = 0.6;
                m.foley.last(m.len);
                return m;
            }
            // A short hard breath out through the nose with a grunt in it.
            let b = m
                .foley
                .burst(0.0, 0.22, Biquad::bandpass(fs, 1_100.0, 1.0), 0.06, 0.05);
            b.wobble = 0.0;
            m.voice(
                throat,
                base * 1.15,
                Some(base * 0.85),
                "hm",
                0.35,
                0.0,
                0.02,
                0.18,
                0.08,
                0.6,
            );
            0.5
        }
        Scorn::Recognised => {
            if !rec.take(&mut m.foley, "gasp", 0.0, 0.05, 0.8) {
                let b = m
                    .foley
                    .burst(0.0, 0.3, Biquad::bandpass(fs, 1_300.0, 1.2), 0.08, 0.5);
                b.glide = Some((1_000.0, 1_800.0, 1.2));
            }
            0.9
        }
        Scorn::Sanctuary => {
            // The knocker: hard blows on the door.
            let mut t = 2.6;
            if !rec.take(&mut m.foley, "door_knocker", 0.0, 0.08, t) {
                let f = &mut m.foley;
                t = 0.0;
                for k in 0..4 {
                    knock(f, &mut rng, t, if k == 3 { 1.2 } else { 1.0 });
                    t += if k == 2 { 0.7 } else { rng.range(0.38, 0.46) };
                }
            }
            // The bell, rung quickly.
            m.lay(
                t + 0.8,
                0.75,
                Box::new(BellSound::new(
                    fs,
                    Bell::CHAPEL,
                    Ringing::Alarm { secs: 5.0 },
                    seed,
                )),
            );
            if many >= 2 {
                let rms = (0.012 + 0.004 * many as f32).min(0.04);
                rec.take(&mut m.foley, "crowd_grumble", t + 0.3, rms, 4.0);
            }
            t + 8.0
        }
        Scorn::GotAway => {
            let species = if high { "pant_f" } else { "pant_m" };
            if !rec.take(&mut m.foley, species, 0.0, 0.03, 3.0)
                && !rec.take(&mut m.foley, "pant", 0.0, 0.03, 3.0)
            {
                for k in 0..5 {
                    let t = k as f32 * 0.6;
                    let b = m
                        .foley
                        .burst(t, 0.25, Biquad::bandpass(fs, 1_300.0, 0.8), 0.04, 0.4);
                    b.wobble = 2.0;
                    let b =
                        m.foley
                            .burst(t + 0.3, 0.28, Biquad::bandpass(fs, 900.0, 0.8), 0.05, 0.15);
                    b.wobble = 2.0;
                }
            }
            // A short breathless laugh.
            if !rec.take(&mut m.foley, "laugh", 3.1, 0.02, 1.2) {
                for k in 0..3 {
                    let t = 3.1 + k as f32 * 0.17;
                    m.voice(
                        throat,
                        base * 1.3,
                        Some(base * 1.1),
                        "ha",
                        0.25,
                        t,
                        0.01,
                        t + 0.1,
                        0.05,
                        0.3,
                    );
                }
            }
            4.4
        }
    };
    m.foley.last(m.len);
    m
}

/// The town's scorn lately heard: when each villager last scorned each culprit (s).
#[derive(Resource, Default)]
pub struct Outcasts {
    scorned: HashMap<(Entity, Entity), f64>,
    played: u64,
}

/// The town's scorn, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn outcast_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    people: Query<(Entity, &GlobalTransform), With<Appearance>>,
    looks: Looks,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Outcasts>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !audio.is_running() || !settings.outcast {
        stories.clear();
        return;
    }
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    st.scorned.retain(|_, t| now - *t < SCORN_EVERY_S);
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let ears = audio.listener_position();
    let pos = |e: Option<Entity>| e.and_then(|e| places.get(e).ok()).map(|t| t.translation());
    for ev in stories.read() {
        // Who it comes from, and what.
        let (who, what) = match ev.kind.as_str() {
            "shun" => (ev.target, Scorn::Shun),
            "wary" => {
                let (Some(c), Some(v)) = (ev.actor, ev.target) else {
                    continue;
                };
                if st.scorned.contains_key(&(v, c)) {
                    continue;
                }
                st.scorned.insert((v, c), now);
                let spits = (v.to_bits() ^ c.to_bits().rotate_left(17))
                    .wrapping_mul(0x9e37_79b9_7f4a_7c15)
                    >> 61
                    < 3;
                (Some(v), if spits { Scorn::Spit } else { Scorn::Hmph })
            }
            "recognised" => (ev.target, Scorn::Recognised),
            "sanctuary" => (ev.actor, Scorn::Sanctuary),
            "got_away" => (ev.actor, Scorn::GotAway),
            _ => continue,
        };
        let Some(at) = pos(who) else {
            continue;
        };
        if at.distance(ears) > f64::from(what.reach()) {
            continue;
        }
        let many = people
            .iter()
            .filter(|(e, t)| {
                Some(*e) != ev.actor
                    && Some(*e) != ev.target
                    && t.translation().distance(at) < FOLLOWED_M
            })
            .count();
        st.played += 1;
        let seed = 0x4f55_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let look = who.and_then(|e| look_of(&looks, e));
        let sound = scorn_sound(fs, what, seed, look, many, &mut recordings, wait);
        let height = match what {
            Scorn::Shun => 0.95,
            Scorn::Sanctuary => 1.4,
            _ => 1.6,
        };
        let p = at + DVec3::Y * height;
        let mut opts = PlayOptions::at(p)
            .range(1.5, what.reach())
            .gain_db(what.gain_db())
            .reverb(if what == Scorn::Sanctuary { 0.4 } else { 0.2 });
        if let Some(e) = who {
            opts = opts.follow(e);
        }
        let id = audio.play_boxed(Box::new(sound), opts);
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: what.cue().into(),
                loudness: 0.1,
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
    fn every_moment_of_scorn_sounds_and_ends() {
        let mut rec = Recordings::default();
        for what in Scorn::ALL {
            for (seed, look, many) in [
                (3, None, 0),
                (8, Some((0.0, 0.4)), 3),
                (21, Some((1.0, 0.7)), 6),
            ] {
                let mut m = scorn_sound(FS, what, seed, look, many, &mut rec, false);
                let mut buf = vec![0.0f32; (12.0 * FS) as usize];
                let n = m.fill(&mut buf);
                assert!(n < buf.len(), "{what:?} never ends");
                let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
                assert!(peak > 0.003 && peak < 0.99, "{what:?} {peak}");
            }
        }
    }

    #[test]
    fn sanctuary_carries_across_the_town_and_a_spit_only_close() {
        assert!(Scorn::Sanctuary.reach() > 5.0 * Scorn::Spit.reach());
    }
}
