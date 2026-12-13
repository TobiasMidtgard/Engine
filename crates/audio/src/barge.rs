//! Barges at the quay (NPC AI's `haul.rs`: at first light and after noon a laden barge ties up
//! alongside each landing, the dockers carry its cargo up, and once it is empty it casts off).
//! The barge's hull (an entity named `barge`) is heard from when it comes in to when it goes:
//!
//! * **Tying up**: the bargemen's poles plunge and swirl as it is worked in, the hull bumps the
//!   quay with a deep wooden knock and a groan, and bumps again lighter; a line is thrown onto
//!   the stones and hauled taut round a post, then the stern line.
//! * **Alongside**: small waves slap and slosh between hull and quay wall, the hull grinds and
//!   creaks against the stones and its lines creak as the water lifts it ([`MooringSound`] and
//!   a recording of a floating pier grinding).
//! * **Casting off**: the lines thrown aboard, a pole knocked against the quay wall to push
//!   off, and the poles working it out into the stream.
//!
//! As on a river quay before steam: barges worked in on poles and made fast with lines.

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::layers::{HighPassed, Layer, Layered};
use crate::moorings::{MooringSound, PIER_CREAKS, UNDER_WHARF};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// A barge tying up or casting off heard within this, m.
pub const SCENE_M: f64 = 45.0;
/// A barge lying alongside heard within this, m (and let go past [`LET_GO_M`]).
pub const ALONGSIDE_M: f64 = 30.0;
const LET_GO_M: f64 = 36.0;
/// How choppy the river is at the quay (a sheltered landing).
const WAVES: f32 = 0.3;
/// What NPC AI names a barge's hull.
pub const HULL: &str = "barge";

/// Recorded takes: `hull_bump`, `line_throw`, `line_haul`, `pole_push`, `hull_creak`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/barge.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/barge.json: {e}");
                Vec::new()
            })
    })
}

fn foley(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> (Foley, Rec<'_>, Noise) {
    (
        Foley::new(fs, Noise::new(seed ^ 0x4241_5247)),
        Rec {
            recordings,
            wait,
            rng: Noise::new(seed ^ 0x5155_4159),
        },
        Noise::new(seed | 1),
    )
}

/// A pole's foot driven into the river: the plunge, a muffled knock on the bed, the swirl
/// as it is leaned on and drawn out.
fn pole(f: &mut Foley, rec: &mut Rec, at: f32, rng: &mut Noise) {
    if rec.take(f, "pole_push", at, 0.014, 1.6) {
        return;
    }
    let fs = f.fs;
    let p = f.burst(at, 0.14, Biquad::lowpass(fs, 700.0, 0.7), 0.3, 0.08);
    p.wobble = 0.4;
    f.strike(
        at + 0.08,
        0.004,
        0.25,
        modes(
            fs,
            rng.range(75.0, 110.0),
            &[(1.0, 0.08, 1.0), (2.2, 0.05, 0.4)],
        ),
    );
    let s = f.burst(
        at + 0.25,
        rng.range(0.7, 1.0),
        Biquad::bandpass(fs, 650.0, 0.7),
        0.08,
        0.35,
    );
    s.wobble = 0.9;
    s.glide = Some((650.0, 380.0, 0.7));
    // Drawn out: the water running off it.
    let d = f.burst(
        at + 1.1,
        0.35,
        Biquad::bandpass(fs, 1_800.0, 0.8),
        0.03,
        0.2,
    );
    d.grains = 0.4;
}

/// The hull against the quay: a deep wooden knock through the planking, its timbers
/// groaning, a slap of water squeezed out between.
fn bump(f: &mut Foley, rec: &mut Rec, at: f32, force: f32, rng: &mut Noise) {
    // The timbers taking it, recorded where there is one.
    if force > 0.4 {
        rec.take(f, "hull_creak", at + 0.12, 0.012 * force, 1.0);
    }
    if rec.take(f, "hull_bump", at, 0.05 * force, 1.4) {
        return;
    }
    let fs = f.fs;
    f.strike(
        at,
        0.012,
        0.9 * force,
        modes(
            fs,
            rng.range(62.0, 85.0),
            &[
                (1.0, 0.3, 1.0),
                (2.3, 0.18, 0.5),
                (3.9, 0.1, 0.3),
                (6.1, 0.05, 0.15),
            ],
        ),
    );
    let rate = rng.range(22.0, 34.0);
    f.squeal(
        at + 0.05,
        (0.5 * rate) as u32,
        rate,
        0.08 * force,
        modes(
            fs,
            rng.range(180.0, 260.0),
            &[(1.0, 0.06, 1.0), (2.1, 0.04, 0.5), (3.3, 0.03, 0.3)],
        ),
    );
    let s = f.burst(
        at + 0.02,
        0.25,
        Biquad::bandpass(fs, 500.0, 0.8),
        0.12 * force,
        0.1,
    );
    s.wobble = 0.6;
}

/// A line's coil thrown down: the slap and the slither of it running out.
fn throw(f: &mut Foley, rec: &mut Rec, at: f32, rng: &mut Noise) {
    if rec.take(f, "line_throw", at, 0.035, 1.2) {
        return;
    }
    let fs = f.fs;
    let s = f.burst(at, 0.12, Biquad::bandpass(fs, 700.0, 0.8), 0.3, 0.05);
    s.grains = 0.3;
    let s = f.burst(
        at + 0.08,
        rng.range(0.4, 0.6),
        Biquad::bandpass(fs, 1_400.0, 0.7),
        0.06,
        0.1,
    );
    s.grains = 0.6;
}

/// A line hauled taut round a post: hand over hand, then the rope creaking as it takes the
/// hull's weight.
fn haul(f: &mut Foley, rec: &mut Rec, at: f32, rng: &mut Noise) {
    if rec.take(f, "line_haul", at, 0.025, 1.5) {
        return;
    }
    let fs = f.fs;
    for k in 0..3 {
        let s = f.burst(
            at + k as f32 * rng.range(0.28, 0.36),
            0.12,
            Biquad::bandpass(fs, 1_100.0, 0.8),
            0.05,
            0.2,
        );
        s.grains = 0.5;
    }
    let rate = rng.range(55.0, 95.0);
    f.squeal(
        at + 1.0,
        (0.6 * rate) as u32,
        rate,
        0.12,
        modes(
            fs,
            rng.range(550.0, 850.0),
            &[(1.0, 0.04, 1.0), (2.4, 0.03, 0.5), (3.7, 0.02, 0.2)],
        ),
    );
}

/// A pole's iron shoe knocked against the quay's stones to push off.
fn fend(f: &mut Foley, at: f32, rng: &mut Noise) {
    let fs = f.fs;
    f.strike(
        at,
        0.002,
        0.45,
        modes(
            fs,
            rng.range(1_300.0, 1_700.0),
            &[(1.0, 0.06, 1.0), (2.7, 0.04, 0.4)],
        ),
    );
    f.strike(
        at,
        0.004,
        0.35,
        modes(
            fs,
            rng.range(150.0, 200.0),
            &[(1.0, 0.07, 1.0), (2.5, 0.04, 0.4)],
        ),
    );
}

/// A barge worked in to the quay and made fast.
pub(crate) fn arrive_sound(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    pole(&mut f, &mut rec, 0.0, &mut rng);
    pole(&mut f, &mut rec, rng.range(1.3, 1.6), &mut rng);
    let hit = rng.range(2.6, 2.9);
    bump(&mut f, &mut rec, hit, 1.0, &mut rng);
    bump(&mut f, &mut rec, hit + rng.range(0.7, 0.9), 0.45, &mut rng);
    // The head line, then the stern line.
    let line = hit + rng.range(1.3, 1.6);
    throw(&mut f, &mut rec, line, &mut rng);
    haul(&mut f, &mut rec, line + rng.range(0.8, 1.0), &mut rng);
    let stern = line + rng.range(2.4, 2.8);
    throw(&mut f, &mut rec, stern, &mut rng);
    haul(&mut f, &mut rec, stern + rng.range(0.8, 1.0), &mut rng);
    f.last(stern + 3.0);
    f
}

/// An emptied barge's lines cast off and the barge pushed out into the stream.
pub(crate) fn cast_off_sound(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    throw(&mut f, &mut rec, 0.0, &mut rng);
    throw(&mut f, &mut rec, rng.range(0.9, 1.2), &mut rng);
    let push = rng.range(2.0, 2.3);
    fend(&mut f, push, &mut rng);
    bump(&mut f, &mut rec, push + 0.4, 0.25, &mut rng);
    pole(&mut f, &mut rec, push + rng.range(1.5, 1.8), &mut rng);
    pole(&mut f, &mut rec, push + rng.range(3.0, 3.4), &mut rng);
    f.last(push + 5.0);
    f
}

/// The barges this listener has met, and the voice each lies alongside with.
#[derive(Resource, Default)]
pub struct Barges {
    known: HashMap<Entity, (DVec3, VoiceId)>,
    /// Those already there when the barges were first looked at are not heard coming in.
    looked: bool,
}

/// Barges tying up, lying alongside and casting off.
#[allow(clippy::too_many_arguments)]
pub(crate) fn barge_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    named: Query<(Entity, &Name, Option<&Transform>), Added<Name>>,
    places: Query<&GlobalTransform>,
    mut state: ResMut<Barges>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let running = audio.is_running() && settings.barges;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    // The hulls known and still there, and any newly named so (not every name every frame).
    let mut here: Vec<(Entity, DVec3)> = state
        .known
        .keys()
        .filter_map(|e| places.get(*e).ok().map(|g| (*e, g.translation())))
        .collect();
    for (e, n, t) in &named {
        if n.as_str() == HULL
            && !state.known.contains_key(&e)
            && let Ok(g) = places.get(e)
        {
            // Spawned this frame, its global place may not be worked out yet (a hull has no
            // parent, so its own place is the same).
            let at = match t {
                Some(t) if g.translation() == DVec3::ZERO => t.translation,
                _ => g.translation(),
            };
            here.push((e, at));
        }
    }
    let mut cue = |id: VoiceId, at: DVec3, name: &str, loud: f32| {
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: name.into(),
                loudness: loud,
            });
        }
    };
    // Gone: cast off.
    let gone: Vec<Entity> = state
        .known
        .keys()
        .filter(|e| !here.iter().any(|h| h.0 == **e))
        .copied()
        .collect();
    for e in gone {
        let Some((at, voice)) = state.known.remove(&e) else {
            continue;
        };
        if !voice.is_none() {
            audio.stop(voice, 3.0);
        }
        if running && at.distance(ears) < SCENE_M {
            let f = cast_off_sound(fs, audio.next_seed(), &mut recordings, wait);
            let id = audio.play_boxed(
                Box::new(f),
                PlayOptions::at(at).range(2.0, SCENE_M as f32).reverb(0.2),
            );
            cue(id, at, "barge.cast_off", 0.2);
        }
    }
    let looked = state.looked;
    state.looked = true;
    for (e, at) in here {
        let fresh = !state.known.contains_key(&e);
        let seen = state.known.entry(e).or_insert((at, VoiceId::NONE));
        seen.0 = at;
        let d = at.distance(ears);
        if fresh && looked && running && d < SCENE_M {
            let f = arrive_sound(fs, audio.next_seed(), &mut recordings, wait);
            let id = audio.play_boxed(
                Box::new(f),
                PlayOptions::at(at).range(2.0, SCENE_M as f32).reverb(0.2),
            );
            cue(id, at, "barge.in", 0.25);
        }
        let playing = !seen.1.is_none() && audio.is_playing(seen.1);
        // The water under a wharf and a hull's grinding, once loaded (offline, waited for).
        let mut beds = || {
            if wait {
                return Some((
                    recordings.wait(UNDER_WHARF, 2.0),
                    recordings.wait(PIER_CREAKS, 2.0),
                ));
            }
            match (recordings.get(UNDER_WHARF), recordings.get(PIER_CREAKS)) {
                (Some(a), Some(b)) => Some((a, b)),
                _ => None,
            }
        };
        if running
            && d < ALONGSIDE_M
            && !playing
            && let Some((bed, grind)) = beds()
        {
            let seed = audio.next_seed();
            let mut layered = Layered::new(MooringSound::new(fs, WAVES, 0.0, seed), fs);
            if let Some((stream, gain)) = bed.as_ref().and_then(|rec| {
                let from = (seed % 991) as f32 / 991.0 * rec.secs * 0.85;
                rec.open(fs, from, Some(0.0))
                    .map(|s| (s, rec.gain_for(0.04)))
            }) {
                layered = layered.with(Layer::new(stream).gain(gain));
            }
            // The hull rubbing on the quay wall as the water lifts it.
            if let Some((stream, gain)) = grind.as_ref().and_then(|rec| {
                let from = (seed % 977) as f32 / 977.0 * rec.secs * 0.8;
                rec.open(fs, from, Some(0.0))
                    .map(|s| (HighPassed::new(s, fs, 90.0), rec.gain_for(0.014)))
            }) {
                layered = layered.with(Layer::new(stream).gain(gain));
            }
            let sound: Box<dyn Sound> = Box::new(layered);
            let id = audio.play_boxed(
                sound,
                PlayOptions::at(at)
                    .range(2.0, ALONGSIDE_M as f32)
                    .reverb(0.2)
                    .fade_in(if fresh { 4.0 } else { 2.0 }),
            );
            seen.1 = id;
            cue(id, at, "barge.alongside", 0.3);
        } else if playing && (!running || d > LET_GO_M) {
            audio.stop(seen.1, 2.0);
            seen.1 = VoiceId::NONE;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn render(mut f: Foley) -> Vec<f32> {
        let mut out = vec![0.0; (12.0 * FS) as usize];
        let n = f.fill(&mut out);
        out.truncate(n);
        out
    }

    fn peak(s: &[f32]) -> f32 {
        s.iter().fold(0.0f32, |m, x| m.max(x.abs()))
    }

    fn low_energy(s: &[f32]) -> f32 {
        // A one-pole lowpass at ~150 Hz: the hull's boom.
        let a = (-2.0 * std::f32::consts::PI * 150.0 / FS).exp();
        let mut y = 0.0;
        let mut e = 0.0;
        for x in s {
            y = a * y + (1.0 - a) * x;
            e += y * y;
        }
        (e / s.len().max(1) as f32).sqrt()
    }

    #[test]
    fn tying_up_is_poles_then_a_deep_bump_then_lines() {
        let mut rec = Recordings::default();
        let s = render(arrive_sound(FS, 5, &mut rec, false));
        assert!(s.len() as f32 > 7.0 * FS, "{}", s.len());
        let at = |t: f32| (t * FS) as usize;
        // The bump is the deepest moment.
        let bump = low_energy(&s[at(2.5)..at(3.4)]);
        let poles = low_energy(&s[at(0.3)..at(1.2)]);
        assert!(bump > poles * 2.0, "{bump} {poles}");
        // The lines after it are heard.
        assert!(peak(&s[at(4.0)..at(7.5)]) > 0.03);
        assert!(peak(&s) < 1.0);
    }

    #[test]
    fn casting_off_knocks_the_quay_and_poles_out() {
        let mut rec = Recordings::default();
        let s = render(cast_off_sound(FS, 5, &mut rec, false));
        let at = |t: f32| (t * FS) as usize;
        assert!(peak(&s[at(0.0)..at(0.4)]) > 0.03, "the line thrown aboard");
        assert!(peak(&s[at(2.0)..at(2.5)]) > 0.03, "the pole on the stones");
        assert!(s.len() as f32 > 6.5 * FS);
    }
}
