//! The badly hurt heard: Animation's `slumped` and `dying` (`build/humanoid/wounded.rs`), a
//! villager hurt in a fight sinking down where it stands (NPC AI's `hurt.rs` and `wounds.rs`,
//! the RPG's `helped.rs`), and the played deaths (Kit Fenn with a bolt in his side: the RPG's
//! `people.rs` sits them down to breathe their last).
//!
//! * **Sinking down** ([`SLUMP_DOWN_S`]): a pained groan, the clothes, the feet shuffling as
//!   it crouches, a hand put down behind, the seat on the ground and the back against what it
//!   leans on, then a hard breath out.
//! * **Sitting slumped**: breathing hard and shallow, a short breath in and a long one out
//!   every [`BREATH_S`] as the clip has it, now and then a low groan; heard only close.
//! * **Dying** ([`DYING_S`]): the breaths slowing and growing shallow, one last deep breath
//!   drawn ([`LAST_BREATH`]), let out with a rattle, and nothing after.
//! * **Walking hunched over a wound** (`clutch`, Kit Fenn with a bolt in his side): ragged
//!   breaths every [`CLUTCH_BREATH_S`], quicker and harder than sitting, a groan every few.
//! * **Getting up alone** ([`SLUMP_UP_S`]): a hiss through the teeth, a palm pushed down, the
//!   grunt of it, a foot scraping under, a breath out once up. Helped up (`help_up`,
//!   `helped_up`) is `rescue.rs`'s; come round to sitting (`come_to_sitting`) has no sinking.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::{Appearance, AppearanceRequest};

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::rescue::{body_down, scuff, sleeve};
use crate::singing::Throat;
use crate::speech::{Looks, look_of};
use crate::winded::breath_sound;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Animation's parameters (`build/humanoid/wounded.rs`).
pub const SLUMPED: &str = "slumped";
pub const DYING: &str = "dying";
/// Walking hunched with a hand pressed to a wound (0..1).
pub const CLUTCH: &str = "clutch";
/// Between ragged breaths while walking hunched (s).
pub const CLUTCH_BREATH_S: f64 = 1.5;
/// Animation's clips (s): sinking down and getting up, the dying and its last breath, and the
/// slumped breathing's cycle (three breaths in its six-second loop).
pub const SLUMP_DOWN_S: f32 = 1.8;
pub const SLUMP_UP_S: f32 = 2.2;
pub const DYING_S: f32 = 8.0;
pub const LAST_BREATH: f32 = 5.9;
pub const BREATH_S: f64 = 2.0;
/// The blend from sinking down into sitting, and from sitting into the dying (s).
const INTO_SITTING_S: f64 = 0.3;
const INTO_DYING_S: f64 = 0.4;
/// Sinking down and getting up are heard within this, m.
pub const SLUMP_M: f32 = 22.0;
/// Hard breathing within this, m.
pub const BREATH_M: f32 = 7.0;
/// A death within this, m.
pub const DYING_M: f32 = 12.0;
/// A sinking or getting up waits this for a trigger that plays it instead (s).
const WAIT_S: f64 = 0.1;
/// Triggers that mean another clip took the body down or up.
const NOT_SINKING: [&str; 1] = ["come_to_sitting"];
const NOT_RISING: [&str; 2] = ["help_up", "helped_up"];

/// A moment heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wounded {
    Down,
    Breath,
    /// A ragged breath walking hunched.
    Gasp,
    Dying,
    Up,
}

impl Wounded {
    pub fn cue(self) -> &'static str {
        match self {
            Self::Down => "wounded.down",
            Self::Breath => "wounded.breath",
            Self::Gasp => "wounded.gasp",
            Self::Dying => "wounded.dying",
            Self::Up => "wounded.up",
        }
    }

    fn reach(self) -> f32 {
        match self {
            Self::Down | Self::Up => SLUMP_M,
            Self::Breath | Self::Gasp => BREATH_M,
            Self::Dying => DYING_M,
        }
    }

    /// Up from the feet (m).
    fn height(self) -> f64 {
        match self {
            Self::Down | Self::Up => 0.5,
            Self::Breath | Self::Dying => 0.75,
            Self::Gasp => 1.4,
        }
    }
}

fn base_of(rng: &mut Noise, high: bool) -> f32 {
    if high {
        rng.range(200.0, 235.0)
    } else {
        rng.range(100.0, 120.0)
    }
}

/// One moment (not a breath); `look` the body's (sex, age).
pub(crate) fn wounded_sound(
    fs: f32,
    what: Wounded,
    seed: u64,
    look: Option<(f32, f32)>,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let (throat, high) = Throat::of_look(seed, look);
    let base = base_of(&mut rng, high);
    let groan = if high { "groan_f" } else { "groan_m" };
    let male = !high;
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5755_4e44),
    };
    m.len = match what {
        Wounded::Down => {
            if !rec.take(&mut m.foley, groan, 0.0, 0.022, 0.9) {
                m.voice(
                    throat,
                    base,
                    Some(base * 0.8),
                    "uh",
                    0.3,
                    0.0,
                    0.1,
                    0.7,
                    0.25,
                    0.5,
                );
            }
            sleeve(&mut m.foley, &mut rec, 0.1);
            scuff(&mut m.foley, &mut rec, 0.55, 0.6);
            palm(&mut m.foley, &mut rng, 1.2);
            body_down(&mut m.foley, &mut rec, &mut rng, 1.5, 0.35);
            // The back against the log or the wall.
            m.foley.strike(
                1.72,
                0.006,
                0.07,
                modes(
                    fs,
                    rng.range(130.0, 170.0),
                    &[(1.0, 0.06, 1.0), (2.7, 0.025, 0.35)],
                ),
            );
            rec.take(&mut m.foley, "cloth", 1.7, 0.012, 0.4);
            if !rec.take(&mut m.foley, "exhale", 1.95, 0.018, 1.0) {
                let b = m
                    .foley
                    .burst(1.95, 0.8, Biquad::bandpass(fs, 850.0, 0.8), 0.04, 0.15);
                b.glide = Some((900.0, 650.0, 0.8));
            }
            3.0
        }
        Wounded::Up => {
            // A hiss of pain through the teeth.
            let b = m
                .foley
                .burst(0.0, 0.3, Biquad::bandpass(fs, 3_200.0, 1.2), 0.025, 0.08);
            b.grains = 0.05;
            palm(&mut m.foley, &mut rng, 0.15);
            sleeve(&mut m.foley, &mut rec, 0.3);
            if !rec.take(&mut m.foley, "effort", 0.35, 0.02, 0.6) {
                m.voice(
                    throat,
                    base * 1.15,
                    Some(base),
                    "uh",
                    0.4,
                    0.35,
                    0.03,
                    0.85,
                    0.1,
                    0.5,
                );
            }
            scuff(&mut m.foley, &mut rec, 0.9, 0.8);
            m.foley.strike(
                1.35,
                0.006,
                0.06,
                modes(fs, rng.range(100.0, 140.0), &[(1.0, 0.04, 1.0)]),
            );
            if !rec.take(&mut m.foley, "exhale", SLUMP_UP_S - 0.2, 0.014, 0.9) {
                let b = m.foley.burst(
                    SLUMP_UP_S - 0.2,
                    0.7,
                    Biquad::bandpass(fs, 850.0, 0.8),
                    0.03,
                    0.15,
                );
                b.glide = Some((900.0, 650.0, 0.8));
            }
            3.0
        }
        Wounded::Dying => {
            // The breaths slowing, each shallower: the clip's half a breath a second slowing
            // to a quarter (one at the start, the next at 2.25 s).
            for (at, level, period) in [(0.0, 0.55, 2.25), (2.25, 0.3, 3.0)] {
                let seed = rng.next_u32() as u64;
                let f = breath_sound(fs, seed, rec.recordings, wait, male, level, period);
                m.lay(at, 0.7, Box::new(f));
            }
            // The last breath drawn deep ...
            let drawn = LAST_BREATH - 0.7;
            if !rec.take(&mut m.foley, "gasp", drawn, 0.016, 0.7) {
                let b = m
                    .foley
                    .burst(drawn, 0.6, Biquad::bandpass(fs, 1_300.0, 0.9), 0.05, 0.5);
                b.glide = Some((1_100.0, 1_600.0, 0.9));
            }
            // ... and let out long, with a rattle in it.
            if !rec.take(&mut m.foley, "exhale", LAST_BREATH, 0.018, 1.4) {
                let b = m.foley.burst(
                    LAST_BREATH,
                    1.3,
                    Biquad::bandpass(fs, 800.0, 0.8),
                    0.05,
                    0.15,
                );
                b.glide = Some((850.0, 520.0, 0.8));
            }
            let r = m.foley.burst(
                LAST_BREATH + 0.1,
                0.8,
                Biquad::lowpass(fs, 280.0, 0.9),
                0.05,
                0.1,
            );
            r.grains = 0.9;
            DYING_S - 0.2
        }
        Wounded::Breath | Wounded::Gasp => 0.1,
    };
    m
}

/// A palm put down on the ground or pushed against it.
fn palm(f: &mut Foley, rng: &mut Noise, at: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.002,
        0.05,
        modes(
            fs,
            rng.range(180.0, 260.0),
            &[(1.0, 0.025, 1.0), (2.6, 0.012, 0.4)],
        ),
    );
    let b = f.burst(at, 0.12, Biquad::bandpass(fs, 1_700.0, 0.8), 0.02, 0.006);
    b.grains = 0.7;
}

/// One slumped body, followed.
struct Slump {
    /// When it sits slumped (after sinking down).
    sitting_from: f64,
    next_breath: f64,
    breaths: u32,
    dying: bool,
}

/// The badly hurt, followed.
#[derive(Resource, Default)]
pub struct Woundings {
    up: HashMap<Entity, (f32, f32)>,
    slumps: HashMap<Entity, Slump>,
    /// Walking hunched: the next ragged breath, and how many.
    clutching: HashMap<Entity, (f64, u32)>,
    triggered: HashMap<Entity, (String, f64)>,
    /// Sinkings and get-ups waiting on a trigger: who, what, from when.
    pending: Vec<(Entity, Wounded, f64)>,
    running: bool,
    played: u64,
    heard: Vec<Wounded>,
}

impl Woundings {
    /// What has been heard (tests).
    pub fn heard(&self) -> &[Wounded] {
        &self.heard
    }
}

type People<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static AnimationParams, &'static GlobalTransform),
    Or<(With<Appearance>, With<AppearanceRequest>)>,
>;

/// The badly hurt sinking down, breathing hard, dying and getting up, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn wounded_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    people: People,
    looks: Looks,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Woundings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    for t in triggers.read() {
        if NOT_SINKING.contains(&t.name.as_str()) || NOT_RISING.contains(&t.name.as_str()) {
            st.triggered.insert(t.entity, (t.name.clone(), now));
        }
    }
    st.triggered.retain(|_, t| now - t.1 < 3.0);
    let mut moments: Vec<(Entity, Wounded, f32)> = Vec::new();
    let mut seen: std::collections::HashSet<Entity> = Default::default();
    for (e, params, _) in &people {
        seen.insert(e);
        let v = (params.get(SLUMPED), params.get(DYING));
        let was = st.up.insert(e, v).unwrap_or(v);
        if !st.running {
            continue;
        }
        let is_up = |x: (f32, f32)| x.0 > 0.5 || x.1 > 0.5;
        if !is_up(was) && is_up(v) {
            // Down from standing: sinking takes the clip's time first.
            let from_lying = params.get("downed") > 0.5
                || params.get("knocked_down") > 0.5
                || params.get("knocked_out") > 0.5;
            let sitting_from = if from_lying {
                now
            } else {
                st.pending.push((e, Wounded::Down, now));
                now + f64::from(SLUMP_DOWN_S) + INTO_SITTING_S
            };
            st.slumps.insert(
                e,
                Slump {
                    sitting_from,
                    next_breath: sitting_from + 0.3,
                    breaths: 0,
                    dying: false,
                },
            );
        }
        if is_up(was) && !is_up(v) {
            if let Some(s) = st.slumps.remove(&e)
                && !s.dying
            {
                st.pending.push((e, Wounded::Up, now));
            }
            continue;
        }
        let Some(s) = st.slumps.get_mut(&e) else {
            if params.get(CLUTCH) > 0.5 {
                let c = st.clutching.entry(e).or_insert((now + 0.4, 0));
                if now >= c.0 {
                    c.0 = (c.0 + CLUTCH_BREATH_S).max(now);
                    c.1 += 1;
                    moments.push((e, Wounded::Gasp, 0.0));
                }
            } else {
                st.clutching.remove(&e);
            }
            continue;
        };
        if v.1 > 0.5 && !s.dying {
            s.dying = true;
            let starts = s.sitting_from.max(now) + INTO_DYING_S;
            moments.push((e, Wounded::Dying, (starts - now) as f32));
        } else if v.1 < 0.5 && s.dying {
            // Kept alive before the last breath: slumped again.
            s.dying = false;
            s.next_breath = now + BREATH_S;
        }
        if !s.dying && now >= s.next_breath {
            s.next_breath += BREATH_S;
            s.next_breath = s.next_breath.max(now);
            s.breaths += 1;
            moments.push((e, Wounded::Breath, 0.0));
        }
    }
    st.running = true;
    st.up.retain(|e, _| seen.contains(e));
    st.slumps.retain(|e, _| seen.contains(e));
    st.clutching.retain(|e, _| seen.contains(e));
    let mut keep = Vec::new();
    for (e, what, from) in std::mem::take(&mut st.pending) {
        let instead: &[&str] = if what == Wounded::Down {
            &NOT_SINKING
        } else {
            &NOT_RISING
        };
        let taken = st
            .triggered
            .get(&e)
            .is_some_and(|(n, t)| *t >= from - 0.5 && instead.contains(&n.as_str()));
        if taken || !seen.contains(&e) {
            if taken
                && what == Wounded::Down
                && let Some(s) = st.slumps.get_mut(&e)
            {
                // Come round to sitting: sat already, no sinking.
                s.sitting_from = from;
                s.next_breath = from + 3.0;
            }
            continue;
        }
        if now >= from + WAIT_S {
            moments.push((e, what, 0.0));
        } else {
            keep.push((e, what, from));
        }
    }
    st.pending = keep;
    if !audio.is_running() || !settings.rescue {
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (who, what, delay) in moments {
        let Ok((_, _, gt)) = people.get(who) else {
            continue;
        };
        let feet = gt.translation();
        if feet.distance(ears) > f64::from(what.reach()) {
            continue;
        }
        st.played += 1;
        let seed = 0x5755_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let look = look_of(&looks, who);
        let (_, high) = Throat::of_look(seed, look);
        let sound: Box<dyn crate::Sound> = match what {
            Wounded::Breath | Wounded::Gasp => {
                let gasp = what == Wounded::Gasp;
                let n = if gasp {
                    st.clutching.get(&who).map_or(0, |c| c.1)
                } else {
                    st.slumps.get(&who).map_or(0, |s| s.breaths)
                };
                let (level, period, every) = if gasp {
                    (0.7, CLUTCH_BREATH_S as f32, 4)
                } else {
                    (0.45, BREATH_S as f32, 5)
                };
                let mut rec = Rec {
                    recordings: &mut recordings,
                    wait,
                    rng: Noise::new(seed),
                };
                let mut f = breath_sound(fs, seed, rec.recordings, wait, !high, level, period);
                // Now and then a low groan on the breath out.
                if n % every == every - 1 {
                    let groan = if high { "groan_f" } else { "groan_m" };
                    rec.take(&mut f, groan, 0.7, 0.01, 1.2);
                    f.last(2.0);
                }
                Box::new(f)
            }
            _ => Box::new(wounded_sound(fs, what, seed, look, &mut recordings, wait)),
        };
        let at = feet + DVec3::Y * what.height();
        let gain = match what {
            Wounded::Breath => 0.0,
            Wounded::Gasp => 2.0,
            _ => 8.0,
        };
        let id = audio.play_boxed(
            sound,
            PlayOptions::at(at)
                .range(1.0, what.reach())
                .gain_db(gain)
                .delay(delay)
                .reverb(0.15),
        );
        if !id.is_none() {
            st.heard.push(what);
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: what.cue().into(),
                loudness: 0.05,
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
    fn sinking_dying_and_getting_up_are_heard_and_end() {
        let mut rec = Recordings::default();
        for what in [Wounded::Down, Wounded::Dying, Wounded::Up] {
            for (seed, look) in [(3, None), (8, Some((0.0, 30.0)))] {
                let mut m = wounded_sound(FS, what, seed, look, &mut rec, false);
                let mut buf = vec![0.0f32; (10.0 * FS) as usize];
                let n = m.fill(&mut buf);
                assert!(n < buf.len(), "{what:?} never ends");
                let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
                assert!(peak > 0.005 && peak < 0.99, "{what:?} {peak}");
            }
        }
    }

    #[test]
    fn the_last_breath_is_heard_and_nothing_after_it() {
        let mut rec = Recordings::default();
        let mut m = wounded_sound(FS, Wounded::Dying, 5, None, &mut rec, false);
        let mut buf = vec![0.0f32; (10.0 * FS) as usize];
        let n = m.fill(&mut buf);
        let peak = |a: f32, b: f32| {
            buf[(a * FS) as usize..((b * FS) as usize).min(n)]
                .iter()
                .fold(0.0f32, |x, v| x.max(v.abs()))
        };
        assert!(peak(LAST_BREATH - 0.7, LAST_BREATH + 1.0) > 0.005);
        // Between the second breath and the last, quiet.
        assert!(peak(4.2, 4.9) < peak(LAST_BREATH - 0.7, LAST_BREATH + 1.0) * 0.3);
    }
}
