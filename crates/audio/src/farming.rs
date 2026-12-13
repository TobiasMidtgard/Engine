//! The farming year, heard (NPC AI's `farming.rs`): the field sown, reaped and bound, the
//! stooks set up, and the cheer when the last of it is cut. The hoeing is heard as work
//! (`work.rs`, param `hoe`).
//!
//! * **Sowing.** While a hand's `sow` param is up they walk their land casting seed from the
//!   basket on each stride: the hand into the grain, the cast, and the seed pattering down on
//!   the tilled earth a moment later.
//! * **Reaping.** While `reap` is up (the band of reapers cutting, then a step on together) each
//!   reaper gathers a handful of stems and cuts it with the sickle: the rustle, the crisp
//!   tearing slash, the cut corn laid down.
//! * **Binding.** At each sheaf (trigger `bind`) the binder gathers an armful, twists a band of
//!   straw round it, and drops it on the stubble.
//! * **Stooks.** At each `stook` the sheaves are set up leaning together, near the binders.
//! * **Harvest home.** When the field is done (`harvest_home`), the band cheers and a few call
//!   "Harvest home!".
//!
//! As the harvest in Kingdom Come: Deliverance and Red Dead Redemption 2's farms: the field is
//! heard as many hands working at once, each where they stand.

use std::sync::OnceLock;

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::{AnimationParams, AnimationTrigger};
use engine_world::interior::Room;

use crate::animal_takes::TakeFile;
use crate::babble::{Babble, VoiceProfile};
use crate::belongings::Rec;
use crate::crier::{Stir, Utter};
use crate::dsp::{Biquad, Noise};
use crate::foley::Foley;
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// Sowing heard within this, m.
pub const SOW_M: f64 = 22.0;
/// Reaping heard within this, m.
pub const REAP_M: f64 = 35.0;
/// Binding and stooks heard within this, m.
pub const BIND_M: f64 = 28.0;
/// At most this many hands heard sowing or reaping at once (the nearest).
pub const MOST_HANDS: usize = 6;
/// A cast every this long while sowing, s (a stride at NPC AI's 0.55 m/s).
const CAST_S: f32 = 1.3;
/// Sowing laid out this long in one voice (another follows while it goes on), s.
const SOW_LAID_S: f32 = 30.0;
/// A reaper's handful cut every this long, s; a cut laid out this long (NPC AI cuts for
/// about 5 s of each 6 s cycle, then steps on).
const STROKE_S: f32 = 1.25;
const REAP_LAID_S: f32 = 6.0;

/// Recorded takes: `sickle`, `scythe` (reaping), `seed_cast` (seed falling on soil),
/// `seed_handful` (a hand in the grain), `straw` (gathered, bound), `sheaf_drop`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/farming.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/farming.json: {e}");
                Vec::new()
            })
    })
}

// --------------------------------------------------------------------------- the pieces

/// Straw or stems rustled for `len` s: a recorded take, else grainy noise.
fn rustle(f: &mut Foley, rec: &mut Rec, at: f32, len: f32, loud: f32) {
    if rec.take(f, "straw", at, 0.04 * loud, len) || rec.take(f, "hay", at, 0.04 * loud, len) {
        return;
    }
    let fs = f.fs;
    let s = f.burst(
        at,
        len,
        Biquad::bandpass(fs, 3_200.0, 0.8),
        0.07 * loud,
        0.3,
    );
    s.grains = 0.85;
    let s = f.burst(
        at,
        len * 0.9,
        Biquad::bandpass(fs, 1_200.0, 0.9),
        0.04 * loud,
        0.35,
    );
    s.grains = 0.7;
}

/// One cast of seed: the hand into the basket, the throw, the seed pattering down.
fn cast(f: &mut Foley, rec: &mut Rec, rng: &mut Noise, at: f32) {
    let fs = f.fs;
    if !rec.take(f, "seed_handful", at, 0.015, 0.45) {
        let s = f.burst(at, 0.22, Biquad::bandpass(fs, 4_500.0, 1.0), 0.05, 0.2);
        s.grains = 0.9;
    }
    // The arm's swing.
    f.whoosh(at + 0.3, 0.22, 500.0, 1_400.0, 0.025);
    let land = at + rng.range(0.55, 0.7);
    if !rec.take(f, "seed_cast", land, 0.012, 0.8) {
        // Many small seeds on soft earth: sparse ticks, spread out as the arc lands.
        let s = f.burst(land, 0.5, Biquad::bandpass(fs, 6_000.0, 0.9), 0.05, 0.15);
        s.grains = 0.97;
        let s = f.burst(
            land + 0.05,
            0.4,
            Biquad::bandpass(fs, 2_400.0, 1.0),
            0.025,
            0.2,
        );
        s.grains = 0.95;
    }
}

/// One handful cut: gathered, slashed with the sickle, laid down.
fn stroke(f: &mut Foley, rec: &mut Rec, rng: &mut Noise, at: f32) {
    let fs = f.fs;
    rustle(f, rec, at, 0.3, 0.7);
    let cut = at + rng.range(0.32, 0.4);
    if !(rec.take(f, "sickle", cut, 0.06, 0.6) || rec.take(f, "scythe", cut, 0.05, 0.6)) {
        // Stems torn through by the edge: a fast run of crisp ticks, the blade's swish.
        let s = f.burst(cut, 0.11, Biquad::bandpass(fs, 3_600.0, 0.9), 0.3, 0.1);
        s.grains = 0.55;
        let s = f.burst(
            cut + 0.01,
            0.08,
            Biquad::bandpass(fs, 7_000.0, 1.0),
            0.12,
            0.1,
        );
        s.grains = 0.6;
        f.whoosh(cut - 0.06, 0.16, 1_500.0, 4_000.0, 0.05);
    }
    // The cut corn laid on the stubble.
    rustle(f, rec, cut + rng.range(0.35, 0.5), 0.25, 0.5);
}

/// A sheaf dropped (or set up) on the stubble: a soft thump and the straw.
fn sheaf_down(f: &mut Foley, rec: &mut Rec, at: f32, loud: f32) {
    let fs = f.fs;
    if !rec.take(f, "sheaf_drop", at, 0.05 * loud, 0.8) {
        f.burst(at, 0.07, Biquad::lowpass(fs, 220.0, 0.8), 0.45 * loud, 0.08);
        let s = f.burst(
            at,
            0.3,
            Biquad::bandpass(fs, 2_800.0, 0.8),
            0.08 * loud,
            0.05,
        );
        s.grains = 0.8;
    }
}

/// A sheaf bound: an armful gathered, a band of straw twisted round it and tucked, dropped.
pub(crate) fn bind_sound(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4249_4e44));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5348_4541),
    };
    rustle(&mut f, &mut rec, 0.0, 0.6, 1.0);
    // The band twisted: the straw creaking round on itself, then tucked.
    let s = f.burst(0.65, 0.35, Biquad::bandpass(fs, 1_800.0, 1.4), 0.06, 0.4);
    s.grains = 0.75;
    s.glide = Some((1_400.0, 2_600.0, 1.4));
    let s = f.burst(1.05, 0.08, Biquad::bandpass(fs, 3_000.0, 1.0), 0.08, 0.1);
    s.grains = 0.6;
    sheaf_down(&mut f, &mut rec, rng.range(1.3, 1.45), 1.0);
    f.last(2.0);
    f
}

/// A stook set up: two sheaves stood leaning together, then the rest round them.
pub(crate) fn stook_sound(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5354_4f4f));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4b53_544f),
    };
    let mut at = 0.0;
    for k in 0..3 {
        sheaf_down(&mut f, &mut rec, at, if k == 0 { 1.2 } else { 0.8 });
        rustle(&mut f, &mut rec, at + 0.08, 0.35, 0.8);
        at += rng.range(0.55, 0.8);
    }
    f.last(at + 0.8);
    f
}

/// A hand sowing their land: a cast each stride.
pub(crate) fn sow_sound(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> Laid {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x534f_5753));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5345_4544),
    };
    let mut at = rng.range(0.0, 0.5);
    while at < SOW_LAID_S {
        cast(&mut f, &mut rec, &mut rng, at);
        at += CAST_S * rng.range(0.93, 1.07);
    }
    f.last(SOW_LAID_S + 1.0);
    Laid::new(f)
}

/// A reaper cutting: a handful each stroke until they stop to step on.
pub(crate) fn reap_sound(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> Laid {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5245_4150));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5349_434b),
    };
    let mut at = rng.range(0.05, 0.3);
    while at < REAP_LAID_S {
        stroke(&mut f, &mut rec, &mut rng, at);
        at += STROKE_S * rng.range(0.9, 1.1);
    }
    f.last(REAP_LAID_S + 1.0);
    Laid::new(f)
}

/// Work laid out ahead, faded off quickly on `stop` (the hand stops).
pub struct Laid {
    f: Foley,
    fade: Option<f32>,
}

impl Laid {
    pub(crate) fn new(f: Foley) -> Self {
        Self { f, fade: None }
    }
}

impl Sound for Laid {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let got = self.f.fill(out);
        if let Some(g) = &mut self.fade {
            // What is in the air still lands: a short fade.
            let step = 1.0 / (0.6 * self.f.fs);
            for (k, o) in out[..got].iter_mut().enumerate() {
                *o *= *g;
                *g -= step;
                if *g <= 0.0 {
                    return k;
                }
            }
        }
        got
    }

    fn set_param(&mut self, name: &str, value: f32) {
        if name == "stop" && value > 0.5 && self.fade.is_none() {
            self.fade = Some(1.0);
        }
    }
}

// --------------------------------------------------------------------------- the system

/// What a hand in the field is doing, from their params.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldWork {
    Sow,
    Reap,
}

impl FieldWork {
    pub fn doing(p: &AnimationParams) -> Option<Self> {
        if p.get("sow") > 0.5 {
            Some(Self::Sow)
        } else if p.get("reap") > 0.5 {
            Some(Self::Reap)
        } else {
            None
        }
    }

    fn reach(self) -> f64 {
        match self {
            Self::Sow => SOW_M,
            Self::Reap => REAP_M,
        }
    }
}

#[derive(Resource, Debug, Default)]
pub(crate) struct Fields {
    /// Hands heard at work: who, what, the voice.
    hands: Vec<(Entity, FieldWork, VoiceId)>,
    /// The last binder heard (the stooks go up behind them): where, when.
    binder: Option<(DVec3, f64)>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn field_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    mut triggers: MessageReader<AnimationTrigger>,
    hands: Query<(Entity, &AnimationParams, &GlobalTransform)>,
    rooms: Query<(&Room, &GlobalTransform)>,
    places: Query<&GlobalTransform>,
    mut state: ResMut<Fields>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let running = audio.is_running() && settings.farming;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    // Hands that stopped (or moved off to other work, or out of earshot) are let go; the
    // others keep their voice, or get another when it has run out.
    state.hands.retain(|&(who, w, v)| {
        let on = running
            && hands.get(who).is_ok_and(|(_, p, t)| {
                FieldWork::doing(p) == Some(w) && t.translation().distance(ears) < w.reach() * 1.2
            });
        if !on {
            audio.set_param(v, "stop", 1.0);
        }
        on && audio.is_playing(v)
    });
    if running {
        let mut want: Vec<(f64, Entity, FieldWork, DVec3)> = hands
            .iter()
            .filter_map(|(who, p, t)| {
                let w = FieldWork::doing(p)?;
                let at = t.translation();
                let d = at.distance(ears);
                (d < w.reach()).then_some((d, who, w, at))
            })
            .collect();
        want.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, who, w, at) in want.into_iter().take(MOST_HANDS) {
            if state.hands.iter().any(|h| h.0 == who) {
                continue;
            }
            let seed = audio.next_seed();
            let (sound, name, gain) = match w {
                FieldWork::Sow => (
                    sow_sound(fs, seed, &mut recordings, wait),
                    "field.sow",
                    -2.0,
                ),
                FieldWork::Reap => (
                    reap_sound(fs, seed, &mut recordings, wait),
                    "field.reap",
                    0.0,
                ),
            };
            let id = audio.play_boxed(
                Box::new(sound),
                PlayOptions::at(at + DVec3::Y * 0.6)
                    .range(1.5, w.reach() as f32 * 1.3)
                    .gain_db(gain)
                    .follow(who),
            );
            if !id.is_none() {
                state.hands.push((who, w, id));
                cues.write(AudioCue {
                    voice: id,
                    position: Some(at),
                    name: name.into(),
                    loudness: 0.15,
                });
            }
        }
    }
    // A sheaf bound.
    for t in triggers.read() {
        if t.name != "bind" {
            continue;
        }
        let Ok(at) = places.get(t.entity).map(|g| g.translation()) else {
            continue;
        };
        state.binder = Some((at, now));
        if !running || at.distance(ears) > BIND_M {
            continue;
        }
        let seed = audio.next_seed();
        let id = audio.play_boxed(
            Box::new(bind_sound(fs, seed, &mut recordings, wait)),
            PlayOptions::at(at + DVec3::Y * 0.7)
                .range(1.5, BIND_M as f32 * 1.3)
                .follow(t.entity),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: "field.bind".into(),
                loudness: 0.15,
            });
        }
    }
    let room_at = |name: &str| {
        rooms.iter().find(|(r, _)| r.name == name).map(|(r, gt)| {
            let n = r.boxes.len().max(1) as f32;
            let mid = r.boxes.iter().fold(Vec3::ZERO, |s, b| s + b.center) / n;
            gt.transform_point(mid.as_dvec3())
        })
    };
    for s in stories.read() {
        if !running {
            continue;
        }
        match s.kind.as_str() {
            "stook" => {
                // Behind the binders, if one has bound lately; else the field.
                let at = state
                    .binder
                    .filter(|b| now - b.1 < 20.0)
                    .map(|b| b.0)
                    .or_else(|| room_at(&s.place));
                let Some(at) = at.filter(|p| p.distance(ears) < BIND_M) else {
                    continue;
                };
                let seed = audio.next_seed();
                let id = audio.play_boxed(
                    Box::new(stook_sound(fs, seed, &mut recordings, wait)),
                    PlayOptions::at(at + DVec3::Y * 0.6)
                        .range(1.5, BIND_M as f32 * 1.3)
                        .delay(1.6),
                );
                if !id.is_none() {
                    cues.write(AudioCue {
                        voice: id,
                        position: Some(at),
                        name: "field.stook".into(),
                        loudness: 0.2,
                    });
                }
            }
            "harvest_home" => {
                let at = state
                    .binder
                    .filter(|b| now - b.1 < 60.0)
                    .map(|b| b.0)
                    .or_else(|| room_at(&s.place));
                let Some(at) = at.filter(|p| p.distance(ears) < 120.0) else {
                    continue;
                };
                let seed = audio.next_seed();
                let mut rng = Noise::new(seed | 1);
                for k in 0..6u64 {
                    let v = seed.wrapping_add(k * 0x9E37_79B9);
                    let off = DVec3::new(
                        rng.range(-5.0, 5.0) as f64,
                        1.6,
                        rng.range(-3.0, 3.0) as f64,
                    );
                    let sound: Box<dyn Sound> = if k < 2 {
                        let p = VoiceProfile::from_name(&format!("reaper {v}"));
                        Box::new(Babble::new(fs, "Harvest home!", p, "shout", v))
                    } else {
                        Box::new(Utter::new(fs, Stir::Cheer, v))
                    };
                    let id = audio.play_boxed(
                        sound,
                        PlayOptions::at(at + off)
                            .range(3.0, 150.0)
                            .gain_db(-5.0)
                            .reverb(0.2)
                            .delay(if k < 2 {
                                k as f32 * 0.5
                            } else {
                                1.0 + rng.range(0.0, 0.5)
                            }),
                    );
                    if !id.is_none() {
                        cues.write(AudioCue {
                            voice: id,
                            position: Some(at),
                            name: "field.harvest_home".into(),
                            loudness: 0.5,
                        });
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn render(s: &mut dyn Sound, secs: f32) -> Vec<f32> {
        let len = (secs * FS) as usize;
        let mut out = vec![0.0; len];
        let mut n = 0;
        while n < len {
            let want = 1024.min(len - n);
            let got = s.fill(&mut out[n..n + want]);
            n += got;
            if got < want {
                break;
            }
        }
        out.truncate(n);
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    /// Loud moments a second over `secs`: rises of a 20 ms envelope past half its top.
    fn beats(x: &[f32]) -> usize {
        let env: Vec<f32> = x.chunks(960).map(rms).collect();
        let top = env.iter().fold(0.0f32, |m, v| m.max(*v));
        let (mut n, mut up) = (0, false);
        for e in env {
            if !up && e > top * 0.5 {
                n += 1;
                up = true;
            } else if up && e < top * 0.25 {
                up = false;
            }
        }
        n
    }

    #[test]
    fn a_sower_casts_on_each_stride_until_they_stop() {
        let mut rec = Recordings::default();
        let mut s = sow_sound(FS, 3, &mut rec, false);
        let a = render(&mut s, 10.0);
        assert_eq!(a.len(), (10.0 * FS) as usize);
        let r = rms(&a);
        assert!(r > 0.003 && r < 0.08, "rms {r}");
        // About a cast every 1.3 s (each a dip and a patter).
        let n = beats(&a);
        assert!((6..=18).contains(&n), "{n} beats");
        s.set_param("stop", 1.0);
        assert!(render(&mut s, 3.0).len() < (0.7 * FS) as usize);
    }

    #[test]
    fn a_reaper_cuts_a_handful_at_a_time() {
        let mut rec = Recordings::default();
        let mut s = reap_sound(FS, 5, &mut rec, false);
        let a = render(&mut s, 8.0);
        assert!(a.len() > (6.0 * FS) as usize && a.len() < (7.5 * FS) as usize);
        let peak = a.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.08 && peak < 1.0, "peak {peak}");
        let n = beats(&a);
        assert!((4..=10).contains(&n), "{n} cuts");
    }

    #[test]
    fn a_sheaf_is_bound_and_dropped_and_stooks_set_up() {
        let mut rec = Recordings::default();
        let a = render(&mut bind_sound(FS, 2, &mut rec, false), 3.0);
        assert!(a.len() < (2.2 * FS) as usize);
        // The drop is the loudest part.
        let env: Vec<f32> = a.chunks(960).map(rms).collect();
        let (k, _) = env
            .iter()
            .enumerate()
            .fold((0, 0.0f32), |m, (k, v)| if *v > m.1 { (k, *v) } else { m });
        assert!(k as f32 * 0.02 > 1.2, "loudest at {} s", k as f32 * 0.02);
        let b = render(&mut stook_sound(FS, 2, &mut rec, false), 4.0);
        assert!(rms(&b) > 0.005 && b.len() < (3.5 * FS) as usize);
    }
}
