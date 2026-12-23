//! Bodies that go down without being knocked down, heard: one who faints from loss of blood
//! (the RPG's `tend.rs`), one put to sleep where they stand, anyone Animation drops with its
//! `collapse_back` clip when `downed` rises (the legs give, the body drops onto the right
//! knee, sits back onto its hands and lies down on its back).
//!
//! * **The collapse** ([`COLLAPSE_S`]): a breath going out of them as the legs give, the
//!   clothes, a sole scuffing, the knee knocking down ([`KNEE_AT`]), the seat and the hands
//!   ([`SEAT_AT`]), the back and the head on the ground ([`BACK_AT`]), and a long breath out;
//!   one who fainted then breathes shallow and slow.
//! * **Getting up** when `downed` is let go: the get-up off the back (`feints.rs`), unless a
//!   `get_up_*` trigger already played it.
//!
//! Not heard here: a knockout's drop (`knocked_out`, the inn's brawl), a ragdoll gone limp
//! (`floored.rs`) and a sleeping draught's slump (`fell_asleep`, `brews.rs`).

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger, Ragdoll};
use engine_world::{Appearance, AppearanceRequest, StoryEvent};

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::modes;
use crate::recordings::Recordings;
use crate::rescue::{body_down, kneel, scuff, sleeve};
use crate::singing::Throat;
use crate::speech::{Looks, look_of};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Animation's parameter that drops a body (`build/humanoid.rs`).
pub const DOWNED: &str = "downed";
/// A knockout's own drop instead (the inn's, `build/humanoid/inn.rs`).
pub const KNOCKED_OUT: &str = "knocked_out";
/// Animation's `collapse_back` (s) and its moments in it: the legs buckled, down on the right
/// knee, sat back on the hands, lying on the back (`build/humanoid.rs`).
pub const COLLAPSE_S: f32 = 1.6;
pub const BUCKLED_AT: f32 = 0.25;
pub const KNEE_AT: f32 = 0.6;
pub const SEAT_AT: f32 = 1.0;
pub const BACK_AT: f32 = 1.35;
/// A collapse is heard within this, m.
pub const COLLAPSE_M: f32 = 25.0;
/// A get-up waits this for a `get_up_*` trigger that would play it instead (s).
const GET_UP_WAIT_S: f64 = 0.3;
/// A story naming the body this recently counts for its collapse (s).
const STORY_S: f64 = 3.0;

/// A moment heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Collapse {
    /// Going down; `faint` from loss of blood.
    Down { faint: bool },
    /// Getting up off the back.
    Up,
}

impl Collapse {
    pub fn cue(self) -> &'static str {
        match self {
            Self::Down { .. } => "collapse.down",
            Self::Up => "collapse.up",
        }
    }
}

/// The collapse; `look` the body's (sex, age).
pub(crate) fn collapse_sound(
    fs: f32,
    faint: bool,
    seed: u64,
    look: Option<(f32, f32)>,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let (throat, high) = Throat::of_look(seed, look);
    let base = if high {
        rng.range(200.0, 235.0)
    } else {
        rng.range(100.0, 120.0)
    };
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x434f_4c4c),
    };
    // The breath going out of them as the legs give: a faint "oh", or a sigh.
    if faint || !rec.take(&mut m.foley, "exhale", 0.0, 0.012, 0.6) {
        m.voice(
            throat,
            base * if faint { 1.1 } else { 0.95 },
            Some(base * 0.7),
            if faint { "oh" } else { "hm" },
            0.12,
            0.02,
            0.06,
            0.5,
            0.25,
            0.6,
        );
    }
    // The clothes as it sinks, a sole turning on the ground.
    sleeve(&mut m.foley, &mut rec, 0.05);
    scuff(&mut m.foley, &mut rec, BUCKLED_AT - 0.05, 0.6);
    // The right knee knocking down.
    kneel(&mut m.foley, &mut rec, &mut rng, KNEE_AT - 0.02);
    m.foley.strike(
        KNEE_AT,
        0.005,
        0.1,
        modes(
            fs,
            rng.range(110.0, 150.0),
            &[(1.0, 0.05, 1.0), (2.4, 0.03, 0.4)],
        ),
    );
    // Sat back: the seat, the palms slapped down behind it.
    body_down(&mut m.foley, &mut rec, &mut rng, SEAT_AT, 0.45);
    for k in 0..2 {
        let at = SEAT_AT - 0.03 + 0.05 * k as f32;
        m.foley.strike(
            at,
            0.002,
            0.05,
            modes(
                fs,
                rng.range(180.0, 260.0),
                &[(1.0, 0.025, 1.0), (2.6, 0.012, 0.4)],
            ),
        );
        let b = m
            .foley
            .burst(at, 0.05, Biquad::bandpass(fs, 1_800.0, 0.8), 0.02, 0.004);
        b.grains = 0.6;
    }
    // Lying back: the shoulders, the head knocking after them.
    body_down(&mut m.foley, &mut rec, &mut rng, BACK_AT, 0.6);
    m.foley.strike(
        BACK_AT + 0.08,
        0.003,
        0.07,
        modes(
            fs,
            rng.range(160.0, 210.0),
            &[(1.0, 0.035, 1.0), (2.8, 0.015, 0.3)],
        ),
    );
    // Still: a long breath out, and one fainted breathes shallow after it.
    let out_at = COLLAPSE_S + 0.2;
    if !rec.take(&mut m.foley, "exhale", out_at, 0.016, 1.2) {
        m.voice(
            throat,
            base * 0.8,
            Some(base * 0.65),
            "hm",
            0.1,
            out_at,
            0.15,
            out_at + 1.0,
            0.35,
            0.5,
        );
    }
    let mut end = out_at + 1.4;
    if faint {
        for k in 0..2 {
            let at = out_at + 1.6 + 1.5 * k as f32;
            if !rec.take(&mut m.foley, "breath", at, 0.008, 1.0) {
                let b = m
                    .foley
                    .burst(at, 0.8, Biquad::bandpass(fs, 1_100.0, 0.7), 0.008, 0.3);
                b.grains = 0.05;
            }
            end = at + 1.1;
        }
    }
    m.len = end;
    m
}

/// A body down, since when; `spoiled` if a knockout or a ragdoll had it instead.
struct Down {
    spoiled: bool,
}

/// Bodies going down and getting up, followed.
#[derive(Resource, Default)]
pub struct Collapses {
    downed: HashMap<Entity, f32>,
    downs: HashMap<Entity, Down>,
    /// Story-named bodies: fainted, fallen asleep from a draught; since.
    fainted: HashMap<Entity, f64>,
    slumped: HashMap<Entity, f64>,
    /// `get_up_*` triggers, since.
    triggered: HashMap<Entity, f64>,
    /// Get-ups waiting on a trigger: who, from when, due.
    pending: Vec<(Entity, f64, f64)>,
    running: bool,
    played: u64,
    heard: Vec<Collapse>,
}

impl Collapses {
    /// What has been heard (tests).
    pub fn heard(&self) -> &[Collapse] {
        &self.heard
    }
}

type People<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static AnimationParams,
        &'static GlobalTransform,
        Option<&'static Ragdoll>,
    ),
    Or<(With<Appearance>, With<AppearanceRequest>)>,
>;

/// Bodies collapsing and getting up, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn collapse_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    mut triggers: MessageReader<AnimationTrigger>,
    people: People,
    looks: Looks,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Collapses>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    for ev in stories.read() {
        match (ev.kind.as_str(), ev.actor) {
            ("fainted", Some(a)) => {
                st.fainted.insert(a, now);
            }
            ("fell_asleep", Some(a)) => {
                st.slumped.insert(a, now);
            }
            _ => {}
        }
    }
    for t in triggers.read() {
        if t.name.starts_with("get_up_") {
            st.triggered.insert(t.entity, now);
        }
    }
    st.fainted.retain(|_, t| now - *t < STORY_S);
    st.slumped.retain(|_, t| now - *t < STORY_S);
    st.triggered.retain(|_, t| now - *t < STORY_S);
    let mut moments: Vec<(Entity, Collapse)> = Vec::new();
    let mut seen: std::collections::HashSet<Entity> = Default::default();
    for (e, params, _, ragdoll) in &people {
        seen.insert(e);
        let v = params.get(DOWNED);
        let was = st.downed.insert(e, v).unwrap_or(v);
        let other = params.get(KNOCKED_OUT) >= 0.25 || ragdoll.is_some_and(|r| r.weight >= 0.5);
        if !st.running {
            continue;
        }
        if was < 0.5 && v >= 0.5 {
            st.downs.insert(e, Down { spoiled: other });
            if !other && !st.slumped.contains_key(&e) {
                let faint = st.fainted.contains_key(&e);
                moments.push((e, Collapse::Down { faint }));
            }
        } else if was >= 0.5 && v < 0.5 {
            if let Some(d) = st.downs.remove(&e)
                && !d.spoiled
                && !other
            {
                st.pending.push((e, now, now + GET_UP_WAIT_S));
            }
        } else if other && let Some(d) = st.downs.get_mut(&e) {
            d.spoiled = true;
        }
    }
    st.running = true;
    st.downed.retain(|e, _| seen.contains(e));
    st.downs.retain(|e, _| seen.contains(e));
    let mut keep = Vec::new();
    for (e, from, due) in std::mem::take(&mut st.pending) {
        let up_by_trigger = st.triggered.get(&e).is_some_and(|t| *t >= from - 0.5);
        if up_by_trigger || !seen.contains(&e) {
            continue;
        }
        if now >= due {
            moments.push((e, Collapse::Up));
        } else {
            keep.push((e, from, due));
        }
    }
    st.pending = keep;
    if !audio.is_running() || !settings.floored {
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (who, what) in moments {
        if what == Collapse::Up && !settings.get_ups {
            continue;
        }
        let Ok((_, _, gt, _)) = people.get(who) else {
            continue;
        };
        let feet = gt.translation();
        if feet.distance(ears) > f64::from(COLLAPSE_M) {
            continue;
        }
        st.played += 1;
        let seed = 0x434f_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let look = look_of(&looks, who);
        let (m, height) = match what {
            Collapse::Down { faint } => (
                collapse_sound(fs, faint, seed, look, &mut recordings, wait),
                0.5,
            ),
            Collapse::Up => (
                crate::feints::get_up_sound(fs, false, seed, look, &mut recordings, wait),
                0.4,
            ),
        };
        let at = feet + DVec3::Y * height;
        let id = audio.play_boxed(
            Box::new(m),
            PlayOptions::at(at)
                .range(1.0, COLLAPSE_M)
                .gain_db(8.0)
                .reverb(0.2),
        );
        if !id.is_none() {
            st.heard.push(what);
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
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
    fn a_collapse_lands_knee_seat_and_back_and_ends() {
        let mut rec = Recordings::default();
        for (seed, look, faint) in [(3, None, false), (8, Some((0.0, 30.0)), true)] {
            let mut m = collapse_sound(FS, faint, seed, look, &mut rec, false);
            let mut buf = vec![0.0f32; (8.0 * FS) as usize];
            let n = m.fill(&mut buf);
            assert!(n < buf.len(), "never ends");
            let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
            assert!(peak > 0.01 && peak < 0.99, "{peak}");
            // Each landing is heard where the clip has it.
            for at in [KNEE_AT, SEAT_AT, BACK_AT] {
                let i = (at * FS) as usize;
                let near = buf[i..i + (0.1 * FS) as usize]
                    .iter()
                    .fold(0.0f32, |a, v| a.max(v.abs()));
                assert!(near > 0.01, "nothing at {at} s: {near}");
            }
        }
    }
}
