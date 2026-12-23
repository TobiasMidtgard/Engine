//! Knocking at a door and unlocking it, heard from Animation's door clips (`anim::doors`,
//! played over the body on the game's triggers). The door itself swinging is `doors.rs`,
//! from the [`engine_world::Portal`] the game turns; this is the hand at it:
//!
//! * **A knock** (`knock_door`, [`KNOCK_SECS`]): three knuckle raps on the planks at
//!   [`KNOCKS`], the leaf booming a little behind them, then the quiet of listening.
//! * **Unlocking** (`unlock_door`, [`UNLOCK_SECS`]): the keys jingling off the belt at
//!   [`KEY_TAKEN_AT`], the key scraping into the keyhole ([`KEY_IN`]), a first turn that
//!   clicks over the wards at [`FIRST_TURN_AT`], and the second that shoots the bolt back with
//!   a heavy clack at [`UNLOCKED_AT`]; the key drawn out ([`KEY_OUT`]) and the bunch put away
//!   at [`KEY_STOWED_AT`].
//!
//! Heard at the door ([`KNOCK_AT`] / [`KEYHOLE`] in the person's frame), within
//! [`DOOR_HAND_M`].

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::animation::AnimationTrigger;

use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Animation's door clips (`build/humanoid/doors.rs`), s.
pub const KNOCK_SECS: f32 = 2.6;
pub const KNOCKS: [f32; 3] = [0.8, 1.06, 1.32];
pub const UNLOCK_SECS: f32 = 3.2;
pub const KEY_TAKEN_AT: f32 = 0.5;
/// The key going in (from its first key at the keyhole to seated), turned once over the
/// wards and back, then home.
pub const KEY_IN: (f32, f32) = (0.95, 1.15);
pub const FIRST_TURN_AT: f32 = 1.45;
pub const UNLOCKED_AT: f32 = 1.95;
pub const KEY_OUT: (f32, f32) = (2.2, 2.4);
pub const KEY_STOWED_AT: f32 = 2.8;
const _: () = assert!(KNOCKS[2] < KNOCK_SECS);
const _: () = assert!(
    KEY_TAKEN_AT < KEY_IN.0
        && KEY_IN.1 < FIRST_TURN_AT
        && FIRST_TURN_AT < UNLOCKED_AT
        && UNLOCKED_AT < KEY_OUT.0
        && KEY_OUT.1 < KEY_STOWED_AT
        && KEY_STOWED_AT < UNLOCK_SECS
);
/// Where the knocks land and the keyhole, in the person's frame (m, a 1.8 m body).
pub const KNOCK_AT: Vec3 = Vec3::new(0.06, 1.45, -0.36);
pub const KEYHOLE: Vec3 = Vec3::new(0.2, 1.12, -0.36);
/// Heard within this, m.
pub const DOOR_HAND_M: f32 = 30.0;

/// What is heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorHand {
    Knock,
    Unlock,
}

impl DoorHand {
    pub fn of_trigger(name: &str) -> Option<Self> {
        match name {
            "knock_door" => Some(DoorHand::Knock),
            "unlock_door" => Some(DoorHand::Unlock),
            _ => None,
        }
    }

    pub fn cue(self) -> &'static str {
        match self {
            DoorHand::Knock => "door.knock",
            DoorHand::Unlock => "door.unlock",
        }
    }
}

/// A knuckle rap on a plank door: the knuckle's click and the leaf's low boom.
fn rap(f: &mut Foley, rng: &mut Noise, at: f32, force: f32, leaf_hz: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.0015,
        0.55 * force,
        modes(
            fs,
            leaf_hz * rng.range(0.97, 1.03),
            &[
                (1.0, 0.14, 1.0),
                (1.62, 0.1, 0.55),
                (2.43, 0.07, 0.35),
                (3.9, 0.04, 0.2),
            ],
        ),
    );
    let b = f.burst(
        at,
        0.012,
        Biquad::bandpass(fs, rng.range(1_600.0, 2_200.0), 1.0),
        0.12 * force,
        0.001,
    );
    b.grains = 0.0;
}

/// A small iron click in the lock (a ward, a lever), `force` 0..1.
fn click(f: &mut Foley, rng: &mut Noise, at: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.0004,
        0.25 * force,
        modes(
            fs,
            rng.range(2_600.0, 3_400.0),
            &[(1.0, 0.03, 1.0), (2.7, 0.02, 0.5)],
        ),
    );
}

/// The key sliding in or out of the keyhole: a short iron scrape.
fn scrape(f: &mut Foley, rng: &mut Noise, from: f32, to: f32) {
    let fs = f.fs;
    let b = f.burst(
        from,
        to - from,
        Biquad::bandpass(fs, rng.range(3_800.0, 4_800.0), 2.0),
        0.02,
        0.4,
    );
    b.grains = 0.4;
}

pub(crate) fn door_hand_sound(
    fs: f32,
    what: DoorHand,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x444f_4f52),
    };
    match what {
        DoorHand::Knock => {
            // One door, three raps, the middle one lightest.
            let leaf = rng.range(150.0, 210.0);
            for (k, at) in KNOCKS.into_iter().enumerate() {
                let force = [1.0, 0.8, 0.95][k] * rng.range(0.9, 1.0);
                rap(&mut m.foley, &mut rng, at, force, leaf);
            }
            m.len = KNOCK_SECS;
        }
        DoorHand::Unlock => {
            let f = &mut m.foley;
            // The bunch off the belt.
            rec.take(f, "key_jingle", KEY_TAKEN_AT - 0.1, 0.008, 0.5);
            // In, over the wards, back, and home with the bolt.
            scrape(f, &mut rng, KEY_IN.0, KEY_IN.1);
            click(f, &mut rng, KEY_IN.1, 0.5);
            click(f, &mut rng, FIRST_TURN_AT, 0.8);
            click(f, &mut rng, FIRST_TURN_AT + 0.03, 0.4);
            if !rec.take(f, "unlock", UNLOCKED_AT - 0.12, 0.012, 0.6) {
                f.strike(
                    UNLOCKED_AT,
                    0.001,
                    0.45,
                    modes(
                        fs,
                        rng.range(380.0, 460.0),
                        &[(1.0, 0.08, 1.0), (2.2, 0.05, 0.5), (5.1, 0.03, 0.3)],
                    ),
                );
            }
            click(f, &mut rng, UNLOCKED_AT, 1.0);
            scrape(f, &mut rng, KEY_OUT.0, KEY_OUT.1);
            rec.take(f, "key_jingle", KEY_STOWED_AT - 0.1, 0.006, 0.4);
            m.len = UNLOCK_SECS + 0.3;
        }
    }
    let len = m.len;
    m.foley.last(len);
    m
}

/// How many have been played, for seeds.
#[derive(Resource, Default)]
pub struct DoorHands {
    played: u64,
}

pub(crate) fn door_hand_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut triggers: MessageReader<AnimationTrigger>,
    people: Query<&GlobalTransform>,
    mut state: ResMut<DoorHands>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let running = audio.is_running() && settings.doors;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for t in triggers.read() {
        let Some(what) = DoorHand::of_trigger(&t.name) else {
            continue;
        };
        if !running {
            continue;
        }
        let Ok(g) = people.get(t.entity) else {
            continue;
        };
        let local = match what {
            DoorHand::Knock => KNOCK_AT,
            DoorHand::Unlock => KEYHOLE,
        };
        let p: DVec3 = g.transform_point(local.as_dvec3());
        if p.distance(ears) > f64::from(DOOR_HAND_M) {
            continue;
        }
        state.played += 1;
        let seed = 0x444f_0000 ^ state.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let m = door_hand_sound(fs, what, seed, &mut recordings, wait);
        let id = audio.play(m, PlayOptions::at(p).range(1.0, DOOR_HAND_M).reverb(0.2));
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: what.cue().into(),
                loudness: 0.4,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(what: DoorHand) -> (f32, f32, f32) {
        let fs = 48_000.0;
        let mut rec = Recordings::default();
        let mut m = door_hand_sound(fs, what, 7, &mut rec, false);
        let len = m.len;
        let mut buf = vec![0.0; (fs * (len + 0.5)) as usize];
        let n = crate::Sound::fill(&mut m, &mut buf);
        let s = &buf[..n];
        let rms = (s.iter().map(|x| x * x).sum::<f32>() / s.len().max(1) as f32).sqrt();
        let peak = s.iter().fold(0.0f32, |a, x| a.max(x.abs()));
        (rms, peak, len)
    }

    #[test]
    fn knocks_and_keys_sound_without_recordings_and_fit_their_clips() {
        for (what, most) in [
            (DoorHand::Knock, KNOCK_SECS),
            (DoorHand::Unlock, UNLOCK_SECS + 0.5),
        ] {
            let (rms, peak, len) = render(what);
            assert!(rms > 1e-4 && peak < 0.99, "{what:?}: {rms} {peak}");
            assert!(len <= most, "{what:?}: {len}");
        }
        assert_eq!(DoorHand::of_trigger("knock_door"), Some(DoorHand::Knock));
        assert_eq!(DoorHand::of_trigger("open_door"), None);
    }
}
