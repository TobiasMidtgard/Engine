//! Wolves on the road, heard: a pack hunting a traveller (NPC AI's `stalk.rs`), and any animal
//! that bares its teeth (a wolf at the fold, a dog at bay).
//!
//! * **Snarling.** An animal whose `snarl` animation param is up (NPC AI sets it while a wolf
//!   rings someone, feints at them or crouches for the lunge) is heard snarling, growl on
//!   growl, until it stops: the nearest [`MOST_SNARLS`] within [`HEAR_M`].
//! * **The rush.** A wolf's `rush` trigger (going in from behind) is its paws drumming in.
//!   The bite itself is the melee module's (a blow and a snarl through the teeth).
//! * **The ring.** When the pack closes in (`wolves_circle`, target the one hunted) on the
//!   player, the player's heart is heard (the hunt's [`Hunted`], fighting: the breath comes
//!   harder, never held), faster as the nearest wolf comes in. When it breaks off
//!   (`wolves_gone`, item why), the hurt ones yelp as they run (`hurt`), one growls a last
//!   time as help comes (`help`), and the player breathes out.
//!
//! As the ring sounds in Red Dead Redemption 2 and The Long Dark: the snarls placed all round
//! you are how you know where the wolves are, and which one is behind you.

use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::{AnimationParams, AnimationTrigger, BodyRequest};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::Foley;
use crate::hunt::{Hunted, nearness};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// Snarls and rushes heard within this, m.
pub const HEAR_M: f64 = 40.0;
/// At most this many snarling at once (the nearest).
pub const MOST_SNARLS: usize = 4;
/// The one hunted is the player if this near the ears, m.
const PLAYER_M: f64 = 8.0;
/// Snarlers this near the one hunted are of the pack, m.
const PACK_M: f64 = 30.0;
/// A pack not heard of for this long is over, s.
const PACK_S: f64 = 120.0;
/// Growls laid out in one snarling voice (another follows while it goes on).
const GROWLS: usize = 12;

/// Recorded takes: `paws` (running). Growls, snarls and yelps are among the animal calls
/// (`animals.json`).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/wolves.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/wolves.json: {e}");
                Vec::new()
            })
    })
}

/// An animal snarling: growls one after another, a breath between, until `stop`.
pub struct Snarling {
    growls: Vec<Box<dyn Sound>>,
    gap: usize,
    fade: Option<f32>,
    fs: f32,
    rng: Noise,
}

impl Snarling {
    pub(crate) fn new(
        fs: f32,
        species: &str,
        seed: u64,
        recordings: &mut Recordings,
        wait: bool,
    ) -> Self {
        let mut growls: Vec<Box<dyn Sound>> = (0..GROWLS as u64)
            .map(|k| {
                let call = if k % 4 == 3 { "snarl" } else { "growl" };
                crate::animal::close_call(
                    fs,
                    species,
                    call,
                    seed.wrapping_add(k * 0x9E37),
                    recordings,
                    wait,
                )
            })
            .collect();
        growls.reverse();
        Self {
            growls,
            gap: 0,
            fade: None,
            fs,
            rng: Noise::new(seed | 1),
        }
    }
}

impl Sound for Snarling {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        out.fill(0.0);
        let mut i = 0;
        while i < out.len() {
            if self.gap > 0 {
                let skip = self.gap.min(out.len() - i);
                self.gap -= skip;
                i += skip;
                continue;
            }
            let Some(g) = self.growls.last_mut() else {
                return i;
            };
            let got = g.fill(&mut out[i..]);
            i += got;
            if i < out.len() {
                // That growl done: a quick breath, and the next.
                self.growls.pop();
                self.gap = (self.rng.range(0.03, 0.25) * self.fs) as usize;
            }
        }
        if let Some(f) = &mut self.fade {
            let step = 1.0 / (0.35 * self.fs);
            for (k, o) in out.iter_mut().enumerate() {
                *o *= *f;
                *f -= step;
                if *f <= 0.0 {
                    return k;
                }
            }
        }
        out.len()
    }

    fn set_param(&mut self, name: &str, value: f32) {
        if name == "stop" && value > 0.5 && self.fade.is_none() {
            self.fade = Some(1.0);
        }
    }
}

/// A wolf's paws drumming in at a run: quicker as it comes, scrabbling at the last.
pub(crate) fn rush_sound(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5255_5348));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5041_5753),
    };
    if !rec.take(&mut f, "paws", 0.0, 0.08, 1.4) {
        // A gallop: the four feet in a quick roll, the rolls coming quicker.
        let mut t = 0.0;
        let mut stride = 0.36;
        while t < 1.2 {
            for k in 0..4 {
                let at = t + k as f32 * 0.045 + rng.range(0.0, 0.01);
                f.burst(at, 0.035, Biquad::lowpass(fs, 200.0, 0.8), 0.5, 0.08);
                let s = f.burst(
                    at,
                    0.06,
                    Biquad::bandpass(fs, rng.range(1_500.0, 2_600.0), 0.9),
                    0.14,
                    0.05,
                );
                s.grains = 0.7;
            }
            t += stride;
            stride *= 0.93;
        }
        // Claws scrabbling as it checks for the lunge.
        let s = f.burst(1.2, 0.25, Biquad::bandpass(fs, 3_200.0, 1.0), 0.18, 0.1);
        s.grains = 0.9;
    }
    f.last(1.5);
    f
}

/// One pack after someone: who, the wolves heard of it, the last word, the player's heart.
#[derive(Debug)]
struct Pack {
    prey: Entity,
    wolves: Vec<Entity>,
    word: f64,
    heart: Option<VoiceId>,
}

#[derive(Resource, Debug, Default)]
pub(crate) struct Wolves {
    snarls: Vec<(Entity, VoiceId)>,
    packs: Vec<Pack>,
}

fn species_of(body: Option<&BodyRequest>) -> String {
    body.map(|b| b.kind.clone())
        .filter(|k| !k.is_empty() && k != "human")
        .unwrap_or_else(|| "wolf".into())
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn wolf_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    mut triggers: MessageReader<AnimationTrigger>,
    animals: Query<(
        Entity,
        &AnimationParams,
        &GlobalTransform,
        Option<&BodyRequest>,
    )>,
    places: Query<&GlobalTransform>,
    mut state: ResMut<Wolves>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let running = audio.is_running() && settings.wolves;
    let ears = audio.listener_position();
    let at = |e: Entity| places.get(e).ok().map(|t| t.translation());
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let snarling = |e: Entity| {
        animals
            .get(e)
            .ok()
            .filter(|(_, a, ..)| a.get("snarl") > 0.5)
    };
    for s in stories.read() {
        let Some(prey) = s.target else {
            continue;
        };
        match s.kind.as_str() {
            "wolves_circle" if running => {
                let k = match state.packs.iter().position(|p| p.prey == prey) {
                    Some(k) => k,
                    None => {
                        state.packs.push(Pack {
                            prey,
                            wolves: Vec::new(),
                            word: now,
                            heart: None,
                        });
                        state.packs.len() - 1
                    }
                };
                let p = &mut state.packs[k];
                p.word = now;
                if let Some(w) = s.actor
                    && !p.wolves.contains(&w)
                {
                    p.wolves.push(w);
                }
                let player = at(prey).is_some_and(|q| q.distance(ears) < PLAYER_M);
                if player && p.heart.is_none_or(|v| !audio.is_playing(v)) {
                    let seed = audio.next_seed();
                    let h = Hunted::new(fs, seed, &mut recordings, wait).fighting();
                    let id = audio.play_boxed(Box::new(h), PlayOptions::ui());
                    if !id.is_none() {
                        p.heart = Some(id);
                        cues.write(AudioCue {
                            voice: id,
                            position: None,
                            name: "wolves.heart".into(),
                            loudness: 0.2,
                        });
                    }
                }
            }
            "wolves_gone" => {
                let Some(k) = state.packs.iter().position(|p| p.prey == prey) else {
                    continue;
                };
                let p = state.packs.remove(k);
                if let Some(v) = p.heart {
                    audio.set_param(v, if s.item == "gone" { "stop" } else { "lost" }, 1.0);
                }
                if !running {
                    continue;
                }
                // The hurt yelp as they run; with help come, one growls a last time.
                let mut delay = 0.1;
                for (n, &w) in p.wolves.iter().enumerate() {
                    let Some(wp) = at(w).filter(|wp| wp.distance(ears) < HEAR_M * 1.5) else {
                        continue;
                    };
                    let (call, name) = match s.item.as_str() {
                        "hurt" => ("yelp", "wolves.yelp"),
                        "help" if n == 0 => ("growl", "wolves.growl"),
                        _ => continue,
                    };
                    let species = species_of(animals.get(w).ok().and_then(|a| a.3));
                    let seed = audio.next_seed();
                    let sound =
                        crate::animal::close_call(fs, &species, call, seed, &mut recordings, wait);
                    let id = audio.play_boxed(
                        sound,
                        PlayOptions::at(wp + DVec3::Y * 0.6)
                            .range(2.0, 90.0)
                            .reverb(0.35)
                            .follow(w)
                            .delay(delay),
                    );
                    delay += 0.35 + 0.1 * n as f32;
                    if !id.is_none() {
                        cues.write(AudioCue {
                            voice: id,
                            position: Some(wp),
                            name: name.into(),
                            loudness: 0.5,
                        });
                    }
                }
            }
            _ => {}
        }
    }
    // A wolf going in: its paws.
    for t in triggers.read() {
        if !running || t.name != "rush" {
            continue;
        }
        let Some(p) = at(t.entity).filter(|p| p.distance(ears) < HEAR_M) else {
            continue;
        };
        let seed = audio.next_seed();
        let sound = rush_sound(fs, seed, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(sound),
            PlayOptions::at(p)
                .range(2.0, 50.0)
                .reverb(0.25)
                .follow(t.entity),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: "wolves.rush".into(),
                loudness: 0.35,
            });
        }
    }
    // The packs: who is of them, how near the nearest, over when no word for long.
    let Wolves { snarls, packs } = &mut *state;
    packs.retain(|p| {
        let over = !running || now - p.word > PACK_S || at(p.prey).is_none();
        if over && let Some(v) = p.heart {
            audio.set_param(v, "stop", 1.0);
        }
        !over
    });
    for p in packs.iter_mut() {
        let Some(q) = at(p.prey) else {
            continue;
        };
        for (e, a, t, _) in &animals {
            if a.get("snarl") > 0.5
                && t.translation().distance(q) < PACK_M
                && !p.wolves.contains(&e)
            {
                p.wolves.push(e);
            }
        }
        p.wolves.retain(|&w| at(w).is_some());
        let nearest = p
            .wolves
            .iter()
            .filter_map(|&w| at(w))
            .map(|w| w.distance(q) as f32)
            .fold(f32::INFINITY, f32::min);
        if let Some(v) = p.heart {
            audio.set_param(v, "near", nearness(nearest));
        }
    }
    // Snarling: stop those that stopped (or went, or went out of earshot) ...
    snarls.retain(|&(e, v)| {
        let keep = running
            && audio.is_playing(v)
            && snarling(e).is_some_and(|(_, _, t, _)| t.translation().distance(ears) < HEAR_M);
        if !keep {
            audio.set_param(v, "stop", 1.0);
        }
        keep
    });
    if !running {
        return;
    }
    // ... and start the nearest of those snarling that aren't heard yet.
    let mut want: Vec<(f64, Entity, String)> = animals
        .iter()
        .filter(|(e, a, t, _)| {
            a.get("snarl") > 0.5
                && t.translation().distance(ears) < HEAR_M
                && !snarls.iter().any(|(s, _)| s == e)
        })
        .map(|(e, _, t, b)| (t.translation().distance(ears), e, species_of(b)))
        .collect();
    want.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, e, species) in want {
        if snarls.len() >= MOST_SNARLS {
            break;
        }
        let Some(p) = at(e) else {
            continue;
        };
        let seed = audio.next_seed();
        let sound = Snarling::new(fs, &species, seed, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(sound),
            PlayOptions::at(p + DVec3::Y * 0.6)
                .range(1.5, HEAR_M as f32)
                .reverb(0.3)
                .follow(e)
                .fade_in(0.15),
        );
        if !id.is_none() {
            snarls.push((e, id));
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: "wolves.snarl".into(),
                loudness: 0.4,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snarl_goes_on_growl_after_growl_and_fades_when_stopped() {
        let mut recordings = Recordings::default();
        let mut s = Snarling::new(48_000.0, "wolf", 9, &mut recordings, false);
        let mut out = vec![0.0; 48_000 * 4];
        assert_eq!(s.fill(&mut out), out.len());
        let peak = out.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.02 && peak < 0.99, "peak {peak}");
        s.set_param("stop", 1.0);
        let n = s.fill(&mut out);
        assert!(n < 48_000 / 2, "{n}");
    }

    #[test]
    fn a_rush_is_paws_drumming_in() {
        let mut recordings = Recordings::default();
        let mut f = rush_sound(48_000.0, 4, &mut recordings, false);
        let mut out = vec![0.0; 48_000 * 2];
        let n = f.fill(&mut out);
        assert!((1.4..1.7).contains(&(n as f32 / 48_000.0)));
        let peak = out[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.05 && peak < 0.99, "peak {peak}");
    }
}
