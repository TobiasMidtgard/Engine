//! The player's own lantern (the RPG's `lamps.rs`: when it is dark and the player has a lantern
//! in their pack, it is brought out lit and hangs from the left hand by its ring, an entity
//! named `Carried lantern`; at daybreak it goes back in the pack):
//!
//! * **Brought out**: the pack's flap and the lantern drawn out of it, its frame knocking, the
//!   little door opened, flint struck on steel until the tinder catches and the wick takes the
//!   flame, and the door shut on its latch.
//! * **Carried**: while it moves at a walk or more, the iron bail squeaks in its eyes at each
//!   end of the swing and the door and panes tick in the frame, as the watch's lanterns do
//!   (`watch.rs`), only closer.
//! * **Put away**: the door opened, the flame blown out, the door latched and the lantern back
//!   in the pack.
//!
//! As in Kingdom Come: Deliverance, where the lantern on the belt is heard rattling at every
//! step.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;

use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::Foley;
use crate::lamps::{catch, fwup, hinge, knock, latch, snuff};
use crate::recordings::Recordings;
use crate::watch::{lantern_sound, light};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, VoiceId};

/// What the RPG names the lantern the player carries.
pub const CARRIED: &str = "Carried lantern";
/// Heard within this of the ears, m (the player's own, a step or two from the camera).
pub const HEARD_M: f64 = 12.0;
/// It swings while it goes at least this fast, m/s (smoothed over [`PACE_S`]).
const WALKING: f64 = 0.45;
/// How long its pace is smoothed over, s (a hand swings it back and forth every stride).
const PACE_S: f64 = 0.4;
/// A jump further than this in one frame is a fast travel, not a walk, m.
const JUMP_M: f64 = 3.0;
/// The swing's gain, dB (a bail's squeak is small; the watch's lanterns are laid at +10 dB).
const SWING_DB: f32 = 12.0;

fn foley(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> (Foley, Rec<'_>, Noise) {
    (
        Foley::new(fs, Noise::new(seed ^ 0x4341_5252)),
        Rec {
            recordings,
            wait,
            rng: Noise::new(seed ^ 0x4c41_4e54),
        },
        Noise::new(seed | 1),
    )
}

/// The pack opened or closed: its flap and buckle, a rummage.
fn pack(f: &mut Foley, rec: &mut Rec, at: f32, rng: &mut Noise) {
    if rec.take(f, "bag", at, 0.02, 0.9) {
        return;
    }
    let fs = f.fs;
    let s = f.burst(at, 0.5, Biquad::bandpass(fs, 1_800.0, 0.6), 0.03, 0.15);
    s.grains = 0.7;
    knock(f, at + rng.range(0.25, 0.4), 0.2, rng);
}

/// Brought out of the pack and lit: the pack, the frame, the door, flint and steel, the wick
/// taking the flame, the door shut. About 4.5 s.
pub(crate) fn out_sound(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    // Small sounds, close to: up to the recorded takes' level.
    f.synth = 3.0;
    pack(&mut f, &mut rec, 0.0, &mut rng);
    // Drawn out by its ring, the frame knocking as it comes free.
    let drawn = rng.range(0.55, 0.7);
    knock(&mut f, drawn, 0.7, &mut rng);
    knock(&mut f, drawn + rng.range(0.12, 0.2), 0.35, &mut rng);
    // The little door opened.
    let open = drawn + rng.range(0.45, 0.6);
    if !rec.take(&mut f, "lantern_door", open, 0.02, 0.6) {
        hinge(&mut f, open, 0.3, &mut rng);
    }
    // Flint and steel until the tinder catches, the wick lit from it.
    let caught = light(&mut f, open + 0.5, &mut rng);
    let lit = caught - 0.1;
    fwup(&mut f, lit);
    if !rec.take(&mut f, "wick_light", lit - 0.03, 0.01, 0.9) {
        catch(&mut f, lit, &mut rng);
    }
    let shut = lit + rng.range(0.5, 0.65);
    if !rec.take(&mut f, "lantern_door", shut, 0.02, 0.5) {
        hinge(&mut f, shut - 0.18, 0.16, &mut rng);
        latch(&mut f, shut, &mut rng);
    }
    f.last(shut + 0.6);
    f
}

/// Put out and put away: the door opened, the flame blown out, the door latched, the pack.
/// About 2.8 s.
pub(crate) fn away_sound(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    f.synth = 3.0;
    if !rec.take(&mut f, "lantern_door", 0.0, 0.02, 0.6) {
        hinge(&mut f, 0.0, 0.3, &mut rng);
    }
    // A breath into the frame.
    let out = rng.range(0.55, 0.7);
    if !rec.take(&mut f, "snuff", out, 0.01, 0.7) {
        snuff(&mut f, out);
    }
    let shut = out + rng.range(0.5, 0.6);
    hinge(&mut f, shut - 0.16, 0.14, &mut rng);
    latch(&mut f, shut, &mut rng);
    // Into the pack, the frame knocking on what else is in it.
    let stowed = shut + rng.range(0.4, 0.5);
    knock(&mut f, stowed, 0.4, &mut rng);
    pack(&mut f, &mut rec, stowed + 0.15, &mut rng);
    f.last(stowed + 1.2);
    f
}

/// A lantern being carried.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Held {
    /// Where it was last frame.
    was: DVec3,
    /// How fast it goes, m/s, smoothed.
    pace: f64,
    /// Its swing, when heard.
    swing: VoiceId,
}

#[derive(Resource, Debug, Default)]
pub(crate) struct CarriedLanterns {
    held: HashMap<Entity, Held>,
}

/// The player's lantern brought out, carried and put away (`PostUpdate`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn carried_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    named: Query<(Entity, &Name, Option<&Transform>), Added<Name>>,
    places: Query<&GlobalTransform>,
    mut state: ResMut<CarriedLanterns>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let running = audio.is_running() && settings.carried_lantern;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let dt = time.delta_secs_f64().max(1e-4);
    let mut cue = |id: VoiceId, at: DVec3, name: &str| {
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: name.into(),
                loudness: 0.05,
            });
        }
    };

    // Put away: gone since last frame.
    let gone: Vec<Entity> = state
        .held
        .keys()
        .filter(|e| places.get(**e).is_err())
        .copied()
        .collect();
    for e in gone {
        let Some(h) = state.held.remove(&e) else {
            continue;
        };
        if !h.swing.is_none() {
            audio.set_param(h.swing, "stop", 1.0);
        }
        if running && h.was.distance(ears) < HEARD_M {
            let f = away_sound(fs, audio.next_seed(), &mut recordings, wait);
            let id = audio.play_boxed(
                Box::new(f),
                PlayOptions::at(h.was).range(1.0, HEARD_M as f32 * 1.5),
            );
            cue(id, h.was, "lantern.away");
        }
    }

    // Brought out.
    for (e, n, t) in &named {
        if n.as_str() != CARRIED || state.held.contains_key(&e) {
            continue;
        }
        let Ok(g) = places.get(e) else {
            continue;
        };
        // Spawned this frame, its global place may not be worked out yet.
        let at = match t {
            Some(t) if g.translation() == DVec3::ZERO => t.translation,
            _ => g.translation(),
        };
        state.held.insert(
            e,
            Held {
                was: at,
                pace: 0.0,
                swing: VoiceId::NONE,
            },
        );
        if running && at.distance(ears) < HEARD_M {
            let f = out_sound(fs, audio.next_seed(), &mut recordings, wait);
            let id = audio.play_boxed(
                Box::new(f),
                PlayOptions::at(at)
                    .range(1.0, HEARD_M as f32 * 1.5)
                    .follow(e),
            );
            cue(id, at, "lantern.out");
        }
    }

    // Carried: swinging while it goes at a walk.
    let k = (dt / PACE_S).min(1.0);
    for (&e, h) in state.held.iter_mut() {
        let Ok(g) = places.get(e) else {
            continue;
        };
        let at = g.translation();
        let step = (at - h.was).with_y(0.0).length();
        h.was = at;
        let speed = if step > JUMP_M { 0.0 } else { step / dt };
        h.pace += (speed - h.pace) * k;
        let walking = running && h.pace > WALKING && at.distance(ears) < HEARD_M;
        let playing = !h.swing.is_none() && audio.is_playing(h.swing);
        if !walking {
            if playing {
                audio.set_param(h.swing, "stop", 1.0);
            }
            h.swing = VoiceId::NONE;
            continue;
        }
        if !playing {
            let seed = audio.next_seed();
            let id = audio.play_boxed(
                Box::new(lantern_sound(fs, seed)),
                PlayOptions::at(at)
                    .range(1.0, HEARD_M as f32 * 1.5)
                    .gain_db(SWING_DB)
                    .follow(e),
            );
            h.swing = id;
            cue(id, at, "lantern.swing");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    fn render(f: &mut Foley, secs: f32) -> Vec<f32> {
        let mut out = vec![0.0; (secs * FS) as usize];
        let n = f.fill(&mut out);
        out.truncate(n);
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn brought_out_is_the_pack_then_the_flint_then_the_door_shut() {
        let mut recs = Recordings::default();
        let mut f = out_sound(FS, 5, &mut recs, false);
        let x = render(&mut f, 5.0);
        let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.01 && peak < 1.0, "peak {peak}");
        // Sound through the striking, not all at the start.
        let mid = &x[(1.8 * FS) as usize..(2.8 * FS) as usize];
        assert!(rms(mid) > 1e-4, "striking {}", rms(mid));
    }

    #[test]
    fn put_away_ends_with_the_pack() {
        let mut recs = Recordings::default();
        let mut f = away_sound(FS, 9, &mut recs, false);
        let x = render(&mut f, 3.5);
        assert!(rms(&x) > 1e-4);
        assert!((x.len() as f32) < 3.4 * FS, "it ends: {}", x.len());
    }
}
