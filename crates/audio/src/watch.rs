//! The night watch heard (NPC AI's `watch.rs`): lanterns swinging on their bails as people go
//! about after dark, the bellman's handbell after the hour is called, a watchman's staff
//! grounded as he stops a stranger, and a sleeper woken by a noise getting up, striking a
//! light and drawing the bolt to look out.
//!
//! * **Lanterns.** Anyone with the `lantern` param up who is walking: the iron bail squeaks in
//!   its eyes at each end of the swing and the little door and horn panes tick against the
//!   frame. The nearest [`MOST_LANTERNS`] within [`LANTERN_M`].
//! * **The hour.** At each `hour` (target = the watchman) a few swings of his handbell follow
//!   the call ("Ten o'clock, and all's well!", the call itself is his bark), as the town
//!   bellman rang his bell between his cries.
//! * **Who goes there?** At `challenge` (target = the watchman) the staff's iron butt is
//!   grounded on the stones and the lantern lifted toward the face.
//! * **Roused.** At `roused` (target = the sleeper) the bed creaks, feet on the boards, a light
//!   struck with flint and steel; when it reaches its door (it has walked and stands still) the
//!   bolt is drawn and the door swings open; when it turns back (or after [`LOOK_OUT_S`]) the
//!   door is shut and the bolt shot home.
//!
//! As the watch in Kingdom Come: Deliverance's Rattay at night and the bellman of Elizabethan
//! London ("Twelve o'clock, look well to your lock, your fire and your light").

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::AnimationParams;

use crate::belongings::Rec;
use crate::crier::Handbell;
use crate::doors::{DoorMove, DoorSound, DoorVoice};
use crate::dsp::{Biquad, Noise};
use crate::farming::Laid;
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, VoiceId};

/// Lanterns heard within this, m.
pub const LANTERN_M: f64 = 18.0;
/// At most this many lanterns heard at once (the nearest).
pub const MOST_LANTERNS: usize = 4;
/// A lantern is heard while its carrier moves at least this fast, m/s.
const WALKING: f64 = 0.35;
/// The bellman's bell heard within this, m.
pub const HOUR_M: f64 = 80.0;
/// The staff grounded heard within this, m.
pub const CHALLENGE_M: f64 = 35.0;
/// A sleeper roused heard within this, m.
pub const ROUSED_M: f64 = 30.0;
/// The bell rings after the call this long, s (the length of "Ten o'clock, and all's well!").
const CALL_S: f32 = 2.6;
/// And rings this long, s.
const BELL_S: f64 = 1.5;
/// NPC AI's sleeper looks out this long from waking, s ([`engine_npc`]'s `LOOK_OUT_S`).
pub const LOOK_OUT_S: f64 = 14.0;
/// At the door: walked this far from its bed and stood this long, m and s.
const WALKED_M: f64 = 1.2;
const STOOD_S: f64 = 0.5;
/// Laid out this long in one voice, s.
const SWING_LAID_S: f32 = 24.0;

// --------------------------------------------------------------------------- the pieces

/// The bail's iron squeak in its eye: a few stick-slip pulses ringing small iron modes.
fn squeak(f: &mut Foley, at: f32, hz: f32, force: f32) {
    let fs = f.fs;
    let rate = 70.0 + hz * 0.02;
    f.squeal(
        at,
        (0.09 * rate) as u32,
        rate,
        0.25 * force,
        modes(
            fs,
            hz,
            &[(1.0, 0.03, 1.0), (1.93, 0.02, 0.5), (3.1, 0.015, 0.25)],
        ),
    );
}

/// The lantern's little door and panes ticking in the frame.
fn tick(f: &mut Foley, at: f32, hz: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.0003,
        0.4 * force,
        modes(fs, hz, &[(1.0, 0.025, 1.0), (2.7, 0.015, 0.4)]),
    );
}

/// A lantern carried at a walk: a squeak at each end of the swing, a tick on the way back.
pub(crate) fn lantern_sound(fs: f32, seed: u64) -> Laid {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4c41_4e54));
    // Each lantern's bail its own: two eyes, a little apart in pitch.
    let hz = rng.range(1_900.0, 2_800.0);
    let other = hz * rng.range(1.08, 1.2);
    let rattle = rng.range(3_200.0, 4_600.0);
    // A swing each stride (a lantern on a 30 cm bail swings at about the walk's pace).
    let half = rng.range(0.52, 0.6);
    let mut at = rng.range(0.0, 0.3);
    let mut side = false;
    while at < SWING_LAID_S {
        if rng.range(0.0, 1.0) < 0.8 {
            squeak(
                &mut f,
                at,
                if side { other } else { hz },
                rng.range(0.6, 1.0),
            );
        }
        if rng.range(0.0, 1.0) < 0.55 {
            tick(
                &mut f,
                at + half * rng.range(0.4, 0.6),
                rattle * rng.range(0.95, 1.05),
                rng.range(0.5, 1.0),
            );
        }
        side = !side;
        at += half * rng.range(0.92, 1.08);
    }
    f.last(SWING_LAID_S + 0.5);
    Laid::new(f)
}

/// The staff's iron butt grounded on the stones, and the lantern lifted.
pub(crate) fn staff_sound(fs: f32, seed: u64) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5354_4146));
    // The ash shaft's knock through the stones.
    f.strike(
        0.0,
        0.002,
        0.9,
        modes(
            fs,
            rng.range(140.0, 180.0),
            &[(1.0, 0.08, 1.0), (2.4, 0.05, 0.5), (4.1, 0.03, 0.3)],
        ),
    );
    // The iron ferrule on stone.
    f.strike(
        0.001,
        0.0004,
        0.35,
        modes(
            fs,
            rng.range(1_500.0, 1_900.0),
            &[(1.0, 0.12, 1.0), (2.76, 0.08, 0.5), (5.4, 0.05, 0.25)],
        ),
    );
    let s = f.burst(0.0, 0.06, Biquad::bandpass(fs, 3_500.0, 0.9), 0.08, 0.05);
    s.grains = 0.7;
    // The lantern lifted: the bail swings up.
    let hz = rng.range(1_900.0, 2_800.0);
    squeak(&mut f, 0.45, hz, 1.0);
    squeak(&mut f, 0.85, hz * 1.12, 0.7);
    tick(&mut f, 0.62, rng.range(3_200.0, 4_600.0), 1.0);
    f.last(1.4);
    f
}

/// A wooden creak: a recorded floorboard, else stick-slip pulses gliding on wood modes.
fn creak(f: &mut Foley, rec: &mut Rec, at: f32, rms: f32, rng: &mut Noise) {
    if rec.take(f, "floorboard", at, rms, 1.0) {
        return;
    }
    let fs = f.fs;
    let rate = rng.range(35.0, 55.0);
    f.squeal(
        at,
        (0.45 * rate) as u32,
        rate,
        0.05,
        modes(
            fs,
            rng.range(260.0, 420.0),
            &[(1.0, 0.05, 1.0), (2.2, 0.03, 0.5), (3.7, 0.02, 0.3)],
        ),
    );
}

/// Flint struck on steel: the click, the sparks, and a few more until the tinder catches.
pub(crate) fn light(f: &mut Foley, at: f32, rng: &mut Noise) -> f32 {
    let fs = f.fs;
    let mut t = at;
    for _ in 0..rng.range(3.0, 5.0) as usize {
        f.strike(
            t,
            0.0003,
            0.3,
            modes(
                fs,
                rng.range(3_400.0, 4_400.0),
                &[(1.0, 0.02, 1.0), (2.4, 0.012, 0.5)],
            ),
        );
        let s = f.burst(t, 0.07, Biquad::bandpass(fs, 6_500.0, 1.0), 0.06, 0.05);
        s.grains = 0.95;
        t += rng.range(0.22, 0.38);
    }
    // The tinder catching, blown on, the candle lit from it.
    f.whoosh(t + 0.1, 0.5, 300.0, 900.0, 0.03);
    let s = f.burst(t + 0.2, 0.6, Biquad::bandpass(fs, 2_600.0, 0.8), 0.025, 0.3);
    s.grains = 0.9;
    t + 0.8
}

/// Woken: the bed creaks, feet on the boards, a light struck.
pub(crate) fn wake_sound(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5741_4b45));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4245_4421),
    };
    // The bed's frame and ropes as it sits up and swings its feet out.
    creak(&mut f, &mut rec, 0.0, 0.03, &mut rng);
    let s = f.burst(0.1, 0.5, Biquad::bandpass(fs, 1_400.0, 0.7), 0.025, 0.3);
    s.grains = 0.6;
    creak(&mut f, &mut rec, 0.9, 0.02, &mut rng);
    creak(&mut f, &mut rec, 1.6, 0.018, &mut rng);
    let end = light(&mut f, 2.3, &mut rng);
    f.last(end + 0.3);
    f
}

/// The bolt drawn back (`open`) or shot home: iron sliding in its staples and the knock.
fn bolt(f: &mut Foley, at: f32, open: bool, rng: &mut Noise) -> f32 {
    let fs = f.fs;
    let len = rng.range(0.18, 0.26);
    let (a, b) = if open {
        (1_600.0, 1_000.0)
    } else {
        (1_000.0, 1_700.0)
    };
    let s = f.burst(at, len, Biquad::bandpass(fs, a, 1.6), 0.07, 0.3);
    s.grains = 0.5;
    s.glide = Some((a, b, 1.6));
    let end = at + len;
    f.strike(
        end,
        0.0005,
        0.45,
        modes(
            fs,
            rng.range(1_200.0, 1_500.0),
            &[(1.0, 0.1, 1.0), (2.76, 0.07, 0.5), (5.4, 0.04, 0.2)],
        ),
    );
    f.strike(
        end,
        0.003,
        0.4,
        modes(fs, 170.0, &[(1.0, 0.08, 1.0), (2.3, 0.05, 0.5)]),
    );
    end
}

/// The bolt, at the door's moment (the door itself is a [`DoorSound`]).
pub(crate) fn bolt_sound(fs: f32, seed: u64, open: bool) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x424f_4c54));
    let end = bolt(&mut f, 0.0, open, &mut rng);
    f.last(end + 0.4);
    f
}

// --------------------------------------------------------------------------- the system

/// A sleeper roused, followed to its door and back.
#[derive(Debug, Clone)]
struct Rousing {
    who: Entity,
    since: f64,
    from: DVec3,
    last: DVec3,
    still: f64,
    /// Where it opened the door, when.
    opened: Option<(DVec3, f64)>,
}

#[derive(Resource, Debug, Default)]
pub(crate) struct NightWatch {
    /// Lanterns heard: who carries it, its voice.
    lanterns: Vec<(Entity, VoiceId)>,
    /// Where each lantern carrier was last frame.
    was: Vec<(Entity, DVec3)>,
    /// Bells ringing: their voice, when they stop.
    bells: Vec<(VoiceId, f64)>,
    roused: Vec<Rousing>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn watch_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    carriers: Query<(Entity, &AnimationParams, &GlobalTransform)>,
    places: Query<&GlobalTransform>,
    mut state: ResMut<NightWatch>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let dt = time.delta_secs_f64().max(1e-4);
    let running = audio.is_running() && settings.night_watch;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let cue = |cues: &mut MessageWriter<AudioCue>, id: VoiceId, at: DVec3, name: &str| {
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: name.into(),
                loudness: 0.1,
            });
        }
    };

    // Lanterns: who walks with one now, and how fast.
    let mut walking: Vec<(f64, Entity, DVec3)> = Vec::new();
    let mut was = Vec::new();
    for (who, p, t) in &carriers {
        if p.get("lantern") <= 0.5 {
            continue;
        }
        let at = t.translation();
        let speed = state
            .was
            .iter()
            .find(|w| w.0 == who)
            .map_or(0.0, |w| (at - w.1).with_y(0.0).length() / dt);
        was.push((who, at));
        let d = at.distance(ears);
        if speed > WALKING && d < LANTERN_M {
            walking.push((d, who, at));
        }
    }
    state.was = was;
    walking.sort_by(|a, b| a.0.total_cmp(&b.0));
    walking.truncate(MOST_LANTERNS);
    state.lanterns.retain(|&(who, v)| {
        let on = running && walking.iter().any(|w| w.1 == who);
        if !on {
            audio.set_param(v, "stop", 1.0);
        }
        on && audio.is_playing(v)
    });
    if running {
        for &(_, who, at) in &walking {
            if state.lanterns.iter().any(|l| l.0 == who) {
                continue;
            }
            let seed = audio.next_seed();
            let id = audio.play_boxed(
                Box::new(lantern_sound(fs, seed)),
                PlayOptions::at(at + DVec3::Y * 0.8)
                    .range(1.0, LANTERN_M as f32 * 1.2)
                    .gain_db(10.0)
                    .follow(who),
            );
            if !id.is_none() {
                state.lanterns.push((who, id));
                cue(&mut cues, id, at, "watch.lantern");
            }
        }
    }

    // Bells rung their swings.
    state.bells.retain(|&(v, until)| {
        if now >= until {
            audio.set_param(v, "stop", 1.0);
        }
        now < until
    });

    for s in stories.read() {
        if !running {
            continue;
        }
        let Some(who) = s.target else { continue };
        let Ok(at) = places.get(who).map(|t| t.translation()) else {
            continue;
        };
        let d = at.distance(ears);
        match s.kind.as_str() {
            "hour" if d < HOUR_M => {
                let seed = audio.next_seed();
                let id = audio.play_boxed(
                    Box::new(Handbell::new(fs, seed, &mut recordings, wait)),
                    PlayOptions::at(at + DVec3::Y * 1.2)
                        .range(3.0, HOUR_M as f32)
                        .gain_db(-4.0)
                        .follow(who)
                        .delay(CALL_S),
                );
                if !id.is_none() {
                    state.bells.push((id, now + CALL_S as f64 + BELL_S));
                    cue(&mut cues, id, at, "watch.bell");
                }
            }
            "challenge" if d < CHALLENGE_M => {
                let seed = audio.next_seed();
                let id = audio.play_boxed(
                    Box::new(staff_sound(fs, seed)),
                    PlayOptions::at(at + DVec3::Y * 0.3)
                        .range(1.5, CHALLENGE_M as f32)
                        .follow(who),
                );
                cue(&mut cues, id, at, "watch.staff");
            }
            "roused" if d < ROUSED_M => {
                if state.roused.iter().any(|r| r.who == who) {
                    continue;
                }
                let seed = audio.next_seed();
                let id = audio.play_boxed(
                    Box::new(wake_sound(fs, seed, &mut recordings, wait)),
                    PlayOptions::at(at + DVec3::Y * 0.5)
                        .range(1.0, ROUSED_M as f32)
                        .gain_db(10.0)
                        .follow(who),
                );
                cue(&mut cues, id, at, "watch.woken");
                state.roused.push(Rousing {
                    who,
                    since: now,
                    from: at,
                    last: at,
                    still: 0.0,
                    opened: None,
                });
            }
            _ => {}
        }
    }

    // The roused: at the door the bolt is drawn and it opens; turning back, it is shut.
    let mut doors: Vec<(DVec3, Entity, DoorMove)> = Vec::new();
    state.roused.retain_mut(|r| {
        let Ok(at) = places.get(r.who).map(|t| t.translation()) else {
            return false;
        };
        let moved = (at - r.last).with_y(0.0).length() / dt;
        r.last = at;
        r.still = if moved < 0.15 { r.still + dt } else { 0.0 };
        let age = now - r.since;
        match r.opened {
            None => {
                let there = (at - r.from).with_y(0.0).length() > WALKED_M && r.still > STOOD_S;
                if there || age > LOOK_OUT_S * 0.5 {
                    r.opened = Some((at, now));
                    doors.push((at, r.who, DoorMove::Open));
                }
                age < LOOK_OUT_S * 2.0
            }
            Some((door, when)) => {
                let left = (at - door).with_y(0.0).length() > 0.8;
                if left || age > LOOK_OUT_S + 2.0 || now - when > LOOK_OUT_S {
                    doors.push((door, r.who, DoorMove::Shut));
                    return false;
                }
                true
            }
        }
    });
    if !running {
        return;
    }
    for (at, who, what) in doors {
        if at.distance(ears) > ROUSED_M {
            continue;
        }
        let seed = audio.next_seed();
        let door = DoorVoice::of(0.9, 1.9, who.to_bits());
        let opts = PlayOptions::at(at + DVec3::Y * 1.0).range(1.5, ROUSED_M as f32);
        let open = what == DoorMove::Open;
        // Opening: the bolt is drawn first, then the door swings; shutting, the other way.
        let (bolt_at, door_at) = if open { (0.0, 0.3) } else { (0.9, 0.0) };
        let b = audio.play_boxed(
            Box::new(bolt_sound(fs, seed, open)),
            opts.clone().delay(bolt_at),
        );
        let d = audio.play_boxed(
            Box::new(
                DoorSound::new(fs, &door, what, 0.8, seed ^ 0xD00F).recorded(
                    &door,
                    &mut recordings,
                    wait,
                ),
            ),
            opts.delay(door_at),
        );
        cue(
            &mut cues,
            b,
            at,
            if open { "watch.unbolt" } else { "watch.bolt" },
        );
        cue(
            &mut cues,
            d,
            at,
            if open {
                "watch.door_open"
            } else {
                "watch.door_shut"
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    fn render(s: &mut dyn Sound, secs: f32) -> Vec<f32> {
        let mut out = vec![0.0; (secs * FS) as usize];
        let got = s.fill(&mut out);
        out.truncate(got);
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn a_lantern_squeaks_at_each_swing_and_stops_when_set_down() {
        let mut l = lantern_sound(FS, 7);
        let x = render(&mut l, 6.0);
        assert!(x.iter().all(|v| v.is_finite()));
        assert_eq!(x.len(), (6.0 * FS) as usize);
        let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.01 && peak < 0.9, "peak {peak}");
        // Squeaks, not a hiss: most 50 ms windows quiet, some loud.
        let w = (0.05 * FS) as usize;
        let loud: Vec<bool> = x.chunks(w).map(|c| rms(c) > peak * 0.05).collect();
        let n = loud.iter().filter(|l| **l).count();
        assert!(
            n > 10 && n < loud.len() * 2 / 3,
            "{n} of {} windows",
            loud.len()
        );
        l.set_param("stop", 1.0);
        let rest = render(&mut l, 2.0);
        assert!(rest.len() < FS as usize, "it fades out on stop");
    }

    #[test]
    fn waking_is_a_creak_then_a_light_struck_and_the_staff_rings_on_stone() {
        let mut rec = Recordings::default();
        let w = wake_sound(FS, 3, &mut rec, true);
        let x = render(&mut { w }, 8.0);
        assert!(x.iter().all(|v| v.is_finite()));
        assert!(x.len() > (3.0 * FS) as usize, "{} s", x.len() as f32 / FS);
        let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.02 && peak < 1.0, "peak {peak}");
        let s = render(&mut staff_sound(FS, 3), 2.0);
        let peak = s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.05 && peak < 1.0, "staff peak {peak}");
        for open in [true, false] {
            let b = render(&mut bolt_sound(FS, 5, open), 1.0);
            let peak = b.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.03 && peak < 1.0, "bolt peak {peak}");
        }
    }
}
