//! Work in caves and dungeons (Animation's `delve` clips: the game's `carry_torch`, `mine` and
//! `pick_lock` params and its `open_chest`, `pull_lever` and `pick_snap` triggers), heard on
//! the body doing it, timed to the clips (`anim` `build/humanoid/delve.rs`):
//!
//! * **A torch carried** (`carry_torch`): its flame by the head, a soft roar that flutters as
//!   it is carried, with the pitch in it crackling and spitting; the nearest [`MOST_TORCHES`].
//! * **A seam mined** (`mine`): every [`MINE_SECS`] the pick bites the rock at [`MINE_HIT`],
//!   the iron ringing, chips and grit pattering down, a grunt now and then.
//! * **A lock picked** (`pick_lock`): down on one knee, the pick raking the pins four times
//!   a [`PICK_LOCK_SECS`] pass ([`PICK_RAKES`]), the wrench's faint creak between.
//! * **A pick snapped** (`pick_snap`): a thin steel snap and a hiss through the teeth.
//! * **A chest opened** (`open_chest`): a knee down, the lid's hinges creaking up, the lid
//!   falling open against its stay, a hand in among coins, something stowed in the belt.
//! * **A lever hauled** (`pull_lever`): hands on the handle, its pivot groaning down through
//!   the arc with a grunt, and the clunk of the catch at [`LEVER_DOWN_AT`]; when the game's
//!   gate story already says so (`gates.rs`), its clunk is left to that.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, VoiceId};

/// The mining clip's length and when in it the pick bites (s).
pub const MINE_SECS: f64 = 1.7;
pub const MINE_HIT: f64 = 0.85;
/// The lock picking clip's length and its rakes (s into it).
pub const PICK_LOCK_SECS: f64 = 2.4;
pub const PICK_RAKES: [f32; 4] = [0.25, 0.55, 0.85, 1.75];
/// The chest: hands on the lid, let go, a hand in, stowed (s into the clip).
const LID_LIFT_FROM: f32 = 0.95;
const LID_LET_GO: f32 = 1.6;
const LOOT_TAKEN_AT: f32 = 2.45;
const LOOT_STOWED_AT: f32 = 3.5;
/// The lever: hands on, and the catch (s into the clip).
const LEVER_FROM: f32 = 0.7;
pub const LEVER_DOWN_AT: f32 = 1.45;
/// A torch's flame, heard a stretch this long at a time (s).
const TORCH_EVERY_S: f64 = 3.0;
/// Torches heard at once, the nearest.
pub const MOST_TORCHES: usize = 3;
/// Miners and lock pickers heard at once, the nearest.
const MOST_WORKING: usize = 3;
/// A gate story this recent from the same body: the lever's clunk is the gate's (s).
const GATE_STORY_S: f64 = 3.0;

/// One moment of delving.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delve {
    Torch,
    Strike,
    Rakes,
    Snap,
    Chest,
    /// A lever; whether its catch is heard here.
    Lever(bool),
}

impl Delve {
    pub fn cue(self) -> &'static str {
        match self {
            Delve::Torch => "delve.torch",
            Delve::Strike => "delve.strike",
            Delve::Rakes => "delve.rakes",
            Delve::Snap => "delve.snap",
            Delve::Chest => "delve.chest",
            Delve::Lever(_) => "delve.lever",
        }
    }

    fn reach(self) -> f32 {
        match self {
            Delve::Torch => 10.0,
            Delve::Rakes | Delve::Snap => 6.0,
            Delve::Strike => 35.0,
            Delve::Chest | Delve::Lever(_) => 18.0,
        }
    }

    fn gain_db(self) -> f32 {
        match self {
            Delve::Torch => 10.0,
            Delve::Strike => 8.0,
            Delve::Rakes => 4.0,
            Delve::Snap => 4.0,
            Delve::Chest => 4.0,
            Delve::Lever(_) => 5.0,
        }
    }

    /// Where on the body (m ahead, m up).
    fn spot(self) -> (f64, f64) {
        match self {
            Delve::Torch => (0.2, 1.7),
            Delve::Strike => (1.0, 1.2),
            Delve::Rakes | Delve::Snap => (0.62, 0.98),
            Delve::Chest => (0.74, 0.4),
            Delve::Lever(_) => (0.7, 1.1),
        }
    }
}

/// Hard wood knocked (a lid, a handle).
fn wood(f: &mut Foley, at: f32, hz: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.002,
        force,
        modes(
            fs,
            hz,
            &[(1.0, 0.05, 1.0), (2.3, 0.03, 0.4), (4.1, 0.015, 0.2)],
        ),
    );
}

/// One moment's sound.
pub(crate) fn delve_sound(
    fs: f32,
    what: Delve,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    if what == Delve::Strike {
        // The pick biting the seam, as the cave works' ore (`gates.rs`), with grit after.
        let mut f = crate::gates::sound(fs, crate::gates::Moment::Ore, seed, recordings, wait);
        let mut rec = Rec {
            recordings,
            wait,
            rng: Noise::new(seed ^ 0x4d49_4e45),
        };
        rec.take(&mut f, "grit", 0.05, 0.012, 0.7);
        if seed.is_multiple_of(3) {
            crate::belongings::Rec::take_in(
                &mut rec,
                crate::traversal::takes(),
                &mut f,
                "effort",
                0.0,
                0.02,
                0.4,
            );
        }
        f.last(1.0);
        return f;
    }
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4445_4c56));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4445_4c56_4501),
    };
    match what {
        Delve::Strike => {}
        Delve::Torch => {
            let len = TORCH_EVERY_S as f32 + 0.6;
            // The flame's roar, fluttering as it moves.
            let b = f.burst(0.0, len, Biquad::lowpass(fs, 420.0, 0.7), 0.05, 0.12);
            b.wobble = 3.5;
            let b = f.burst(0.0, len, Biquad::bandpass(fs, 1_100.0, 0.8), 0.012, 0.12);
            b.grains = 0.6;
            b.wobble = 6.0;
            // The pitch crackling and spitting.
            for _ in 0..(10 + rng.next_u32() % 8) {
                let at = rng.range(0.05, len - 0.1);
                let amp = rng.range(0.01, 0.05);
                f.strike(
                    at,
                    0.0003,
                    amp,
                    modes(fs, rng.range(1_800.0, 4_500.0), &[(1.0, 0.006, 1.0)]),
                );
            }
            f.last(len);
        }
        Delve::Rakes => {
            for &at in &PICK_RAKES {
                if !rec.take(&mut f, "lock", at, 0.02, 0.2) {
                    let b = f.burst(at, 0.05, Biquad::bandpass(fs, 5_500.0, 1.5), 0.04, 0.3);
                    b.grains = 0.4;
                    f.strike(
                        at + 0.04,
                        0.0003,
                        0.03,
                        modes(fs, rng.range(5_000.0, 6_500.0), &[(1.0, 0.01, 1.0)]),
                    );
                }
            }
            // The wrench's faint creak between rakes.
            f.squeal(
                1.1,
                10,
                rng.range(140.0, 180.0),
                0.04,
                modes(fs, rng.range(2_600.0, 3_100.0), &[(1.0, 0.02, 1.0)]),
            );
            f.last(PICK_LOCK_SECS as f32);
        }
        Delve::Snap => {
            if !rec.take(&mut f, "blade_snap", 0.2, 0.012, 0.25) {
                f.strike(
                    0.2,
                    0.0002,
                    0.08,
                    modes(
                        fs,
                        rng.range(3_800.0, 4_800.0),
                        &[(1.0, 0.03, 1.0), (2.7, 0.02, 0.5)],
                    ),
                );
            }
            // A hiss through the teeth, or a tch.
            if !rec.take(&mut f, "tut", 0.5, 0.02, 0.5) {
                let b = f.burst(0.5, 0.35, Biquad::highpass(fs, 3_500.0, 0.7), 0.02, 0.3);
                b.grains = 0.1;
            }
            f.last(1.2);
        }
        Delve::Chest => {
            rec.take(&mut f, "kneel", 0.0, 0.02, 0.6);
            // The hinges creaking up as the lid is lifted.
            if !rec.take(
                &mut f,
                "hinge",
                LID_LIFT_FROM,
                0.02,
                LID_LET_GO - LID_LIFT_FROM + 0.2,
            ) {
                f.squeal(
                    LID_LIFT_FROM,
                    30,
                    rng.range(90.0, 120.0),
                    0.08,
                    modes(
                        fs,
                        rng.range(700.0, 900.0),
                        &[(1.0, 0.03, 1.0), (2.2, 0.02, 0.4)],
                    ),
                );
            }
            // Let go: it falls open against its stay.
            wood(&mut f, LID_LET_GO + 0.25, rng.range(170.0, 220.0), 0.12);
            wood(&mut f, LID_LET_GO + 0.33, rng.range(240.0, 300.0), 0.04);
            // A hand in among coins and things.
            if !rec.take(&mut f, "coins", LOOT_TAKEN_AT - 0.15, 0.012, 0.45) {
                for k in 0..4 {
                    f.strike(
                        LOOT_TAKEN_AT - 0.15 + k as f32 * 0.07,
                        0.0004,
                        0.02,
                        modes(fs, rng.range(3_000.0, 5_000.0), &[(1.0, 0.05, 1.0)]),
                    );
                }
            }
            // Stowed in the belt.
            rec.take(&mut f, "bag", LOOT_STOWED_AT, 0.015, 0.3);
            f.last(4.2);
        }
        Delve::Lever(catch) => {
            // Hands on the handle.
            wood(&mut f, LEVER_FROM, rng.range(300.0, 380.0), 0.03);
            // The pivot groaning down through the arc.
            if !rec.take(&mut f, "plank_creak", LEVER_FROM + 0.1, 0.012, 0.6) {
                f.squeal(
                    LEVER_FROM + 0.1,
                    24,
                    rng.range(60.0, 80.0),
                    0.06,
                    modes(fs, rng.range(400.0, 600.0), &[(1.0, 0.04, 1.0)]),
                );
            }
            Rec::take_in(
                &mut rec,
                crate::traversal::takes(),
                &mut f,
                "effort",
                LEVER_FROM + 0.4,
                0.02,
                0.4,
            );
            if catch && !rec.take(&mut f, "gate_lever", LEVER_DOWN_AT - 0.05, 0.06, 0.6) {
                f.strike(
                    LEVER_DOWN_AT,
                    0.001,
                    0.25,
                    modes(
                        fs,
                        rng.range(600.0, 800.0),
                        &[(1.0, 0.08, 1.0), (2.6, 0.05, 0.5), (4.3, 0.03, 0.3)],
                    ),
                );
            }
            f.last(2.4);
        }
    }
    f
}

/// Torches and work going on, and the gate stories already told.
#[derive(Resource, Default)]
pub struct Delving {
    torch_next: HashMap<Entity, f64>,
    torch_playing: HashMap<Entity, VoiceId>,
    mine_next: HashMap<Entity, f64>,
    rakes_next: HashMap<Entity, f64>,
    gates: HashMap<Entity, f64>,
    played: u64,
}

/// Caves and dungeons worked in, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn delve_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    mut stories: MessageReader<StoryEvent>,
    bodies: Query<(Entity, &GlobalTransform, Option<&AnimationParams>)>,
    mut state: ResMut<Delving>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    for s in stories.read() {
        if matches!(s.kind.as_str(), "gate_opened" | "gate_shut")
            && let Some(a) = s.actor
        {
            st.gates.insert(a, now);
        }
    }
    st.gates.retain(|_, t| now - *t < GATE_STORY_S);
    let place = |t: &GlobalTransform, what: Delve| {
        let mut ahead = t.forward().as_dvec3();
        ahead.y = 0.0;
        let ahead = ahead.normalize_or_zero();
        let (out, up) = what.spot();
        t.translation() + ahead * out + DVec3::Y * up
    };
    let mut moments: Vec<(DVec3, Delve, Entity)> = Vec::new();
    // Levers are told after the gate's story in the same frame or before it.
    let mut levers: Vec<(Entity, DVec3)> = Vec::new();
    for t in triggers.read() {
        let Ok((e, at, _)) = bodies.get(t.entity) else {
            continue;
        };
        match t.name.as_str() {
            "pick_snap" => moments.push((place(at, Delve::Snap), Delve::Snap, e)),
            "open_chest" => moments.push((place(at, Delve::Chest), Delve::Chest, e)),
            "pull_lever" => levers.push((e, place(at, Delve::Lever(true)))),
            _ => {}
        }
    }
    for (e, p) in levers {
        let catch = !st.gates.contains_key(&e);
        moments.push((p, Delve::Lever(catch), e));
    }
    let ears = audio.listener_position();
    // Params held up: torches, mining, lock picking, the nearest few of each.
    let mut torches: Vec<(f64, Entity, DVec3)> = Vec::new();
    let mut mining: Vec<(f64, Entity, DVec3)> = Vec::new();
    let mut picking: Vec<(f64, Entity, DVec3)> = Vec::new();
    for (e, t, p) in &bodies {
        let Some(p) = p else {
            continue;
        };
        for (param, what, list) in [
            ("carry_torch", Delve::Torch, &mut torches),
            ("mine", Delve::Strike, &mut mining),
            ("pick_lock", Delve::Rakes, &mut picking),
        ] {
            if p.get(param) > 0.5 {
                let at = place(t, what);
                list.push((at.distance(ears), e, at));
            }
        }
    }
    for list in [&mut torches, &mut mining, &mut picking] {
        list.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    }
    torches.truncate(MOST_TORCHES);
    mining.truncate(MOST_WORKING);
    picking.truncate(MOST_WORKING);
    let lit: Vec<Entity> = torches.iter().map(|c| c.1).collect();
    st.torch_next.retain(|e, _| lit.contains(e));
    st.torch_playing.retain(|e, id| {
        let on = lit.contains(e);
        if !on {
            audio.stop(*id, 0.3);
        }
        on
    });
    for (_, e, at) in torches {
        let next = st.torch_next.entry(e).or_insert(now);
        if now >= *next {
            *next = now + TORCH_EVERY_S;
            moments.push((at, Delve::Torch, e));
        }
    }
    let swinging: Vec<Entity> = mining.iter().map(|c| c.1).collect();
    st.mine_next.retain(|e, _| swinging.contains(e));
    for (_, e, at) in mining {
        let next = st.mine_next.entry(e).or_insert(now + MINE_HIT);
        if now >= *next {
            *next += MINE_SECS;
            if *next < now {
                *next = now + MINE_SECS;
            }
            moments.push((at, Delve::Strike, e));
        }
    }
    let kneeling: Vec<Entity> = picking.iter().map(|c| c.1).collect();
    st.rakes_next.retain(|e, _| kneeling.contains(e));
    for (_, e, at) in picking {
        let next = st.rakes_next.entry(e).or_insert(now);
        if now >= *next {
            *next += PICK_LOCK_SECS;
            if *next < now {
                *next = now + PICK_LOCK_SECS;
            }
            moments.push((at, Delve::Rakes, e));
        }
    }
    if !audio.is_running() || !settings.delve {
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (p, what, e) in moments {
        if p.distance(ears) > f64::from(what.reach()) {
            continue;
        }
        st.played += 1;
        let seed = 0x444c_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let f = delve_sound(fs, what, seed, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(p)
                .range(1.0, what.reach())
                .gain_db(what.gain_db())
                .reverb(0.3)
                .follow(e),
        );
        if what == Delve::Torch && !id.is_none() {
            st.torch_playing.insert(e, id);
        }
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: what.cue().into(),
                loudness: 0.06,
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
    fn every_delving_sound_is_heard_ends_and_none_clip() {
        let mut rec = Recordings::default();
        for what in [
            Delve::Torch,
            Delve::Strike,
            Delve::Rakes,
            Delve::Snap,
            Delve::Chest,
            Delve::Lever(true),
            Delve::Lever(false),
        ] {
            for seed in [3, 8, 21] {
                let mut f = delve_sound(FS, what, seed, &mut rec, false);
                let mut buf = vec![0.0f32; (6.0 * FS) as usize];
                let n = f.fill(&mut buf);
                assert!(n < buf.len(), "{what:?} never ends");
                let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
                assert!(peak > 0.003 && peak < 0.99, "{what:?} {peak}");
            }
        }
    }
}
