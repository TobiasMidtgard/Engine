//! The party, heard: what a companion makes of what you do, in their own voice.
//!
//! The RPG tells the story when a follower joins (`companion_joins`), leaves
//! (`companion_parts`, `item` why: "dismissed", "unpaid" or "left" in disgust), is owed their
//! wage (`wage_due`) and sees a deed they like or mind (`approval`, `item` the deed, `amount`
//! the change: +4 a liked deed, -6 a minded one, times the deed's weight). The toast says it in
//! words; this is the sound beside you:
//!
//! * liked: an "mm-hm", a pleased "ah!" for a big one, a chuckle at drink;
//! * minded: a tut for theft, a lock picked or a lie, a "hmph" at violence, a sigh at the rest,
//!   a sharp breath in at murder;
//! * joining: their pack shouldered and a satisfied hum; leaving: a sigh or a "hmph" and the
//!   pack taken up; owed: an "a-hem".
//!
//! The voice is the speaker's stand-in voice ([`VoiceLibrary`]: cast in `audio/voices.json`, or
//! picked from their name), so the companion hums in the register their lines are said in.

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;

use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::Foley;
use crate::play::{Step, Voice};
use crate::recordings::Recordings;
use crate::singing::{Onset, Syllable, Throat, Vowel};
use crate::speech::VoiceLibrary;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound};

/// Heard from this far, m: a hum or a tut beside you, not across the square.
pub const REACH_M: f32 = 25.0;
/// One member's reactions this close together play once (a deed told twice).
const AGAIN_S: f64 = 1.5;

/// What a companion makes of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reaction {
    /// "Mm-hm": a liked deed.
    Approves,
    /// "Ah!" and a hum: a deed they like a lot.
    Pleased,
    /// A chuckle: drink.
    Laughs,
    /// "Tsk, tsk": theft, a lock picked, deceit.
    Tuts,
    /// A "hmph" through the nose: violence.
    Hmphs,
    /// A long breath out: a minded deed, being sent home.
    Sighs,
    /// A sharp breath in, then a low hum: murder.
    Gasps,
    /// The pack shouldered and a satisfied hum.
    Joins,
    /// Leaving: a sigh, or a "hmph" when they go in disgust, and the pack taken up.
    Parts { disgust: bool },
    /// "A-hem": the wage is due.
    Ahem,
}

impl Reaction {
    /// What an approval change for `deed` sounds like.
    pub fn of_approval(deed: &str, delta: f64) -> Option<Reaction> {
        if delta == 0.0 {
            return None;
        }
        Some(if delta > 0.0 {
            if deed == "drink" {
                Reaction::Laughs
            } else if delta >= 8.0 {
                Reaction::Pleased
            } else {
                Reaction::Approves
            }
        } else if delta <= -15.0 || deed == "murder" {
            Reaction::Gasps
        } else {
            match deed {
                "theft" | "lockpicking" | "deceit" => Reaction::Tuts,
                "violence" | "bandits" => Reaction::Hmphs,
                _ => Reaction::Sighs,
            }
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Reaction::Approves => "companion.approves",
            Reaction::Pleased => "companion.pleased",
            Reaction::Laughs => "companion.laughs",
            Reaction::Tuts => "companion.tuts",
            Reaction::Hmphs => "companion.hmphs",
            Reaction::Sighs => "companion.sighs",
            Reaction::Gasps => "companion.gasps",
            Reaction::Joins => "companion.joins",
            Reaction::Parts { .. } => "companion.parts",
            Reaction::Ahem => "companion.ahem",
        }
    }
}

/// Who is reacting: their voice's pitch and throat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Speaker {
    pub pitch_hz: f32,
    pub throat: Throat,
}

impl Speaker {
    /// The stand-in voice cast for (or picked from) `name`, in the register `look` (sex, age)
    /// calls for.
    pub fn named(library: &VoiceLibrary, name: &str, look: Option<(f32, f32)>) -> Self {
        let p = library.profile_for(name, look);
        Self {
            pitch_hz: p.pitch_hz.clamp(70.0, 320.0),
            throat: Throat {
                tract: p.formant.clamp(0.85, 1.4),
                breath: p.breath.clamp(0.02, 0.6),
                rough: p.rough.clamp(0.0, 0.8),
                press: 0.4,
            },
        }
    }

    /// Someone with no name: a voice picked from a seed.
    pub fn of(seed: u64) -> Self {
        let (throat, woman) = Throat::of(seed);
        let mut r = Noise::new(seed ^ 0x5350_4B52 | 1);
        Self {
            pitch_hz: if woman {
                r.range(185.0, 225.0)
            } else {
                r.range(98.0, 128.0)
            },
            throat,
        }
    }
}

/// A reaction: the voice and any foley (a click, a breath, the pack).
pub struct Reacting {
    foley: Foley,
    voice: Voice,
}

impl Sound for Reacting {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let n = self.foley.fill(out);
        for o in &mut out[..n] {
            *o += self.voice.sample();
        }
        n
    }
}

fn hum() -> Syllable {
    Syllable(Onset::N, Vowel::M)
}

/// One note: from `at` s, `len` s long, at `hz` gliding to `to`, `loud` 0..1.
fn note(v: &mut Voice, at: f32, len: f32, syl: Syllable, hz: f32, to: f32, loud: f32) {
    v.steps.push((at, Step::Sing(hz, syl, loud)));
    v.steps.push((at + len * 0.35, Step::Bend(to)));
    v.steps.push((at + len, Step::Hush));
}

/// A tongue click off the teeth ("tsk").
fn click(f: &mut Foley, fs: f32, at: f32, amp: f32) {
    f.burst(at, 0.014, Biquad::bandpass(fs, 3_400.0, 1.6), amp, 0.0008);
    // Its little knock in the mouth.
    f.burst(
        at,
        0.02,
        Biquad::bandpass(fs, 1_300.0, 2.5),
        amp * 0.4,
        0.0008,
    );
}

/// A breath through the nose or mouth: `len` s, centred on `hz`, rising in over `attack` s.
fn breath(f: &mut Foley, fs: f32, at: f32, len: f32, hz: f32, amp: f32, attack: f32) {
    f.burst(at, len, Biquad::bandpass(fs, hz, 0.7), amp, attack);
}

/// The sound of `r` from `who`; `seed` picks the takes and the little differences.
pub fn reaction(
    r: Reaction,
    who: Speaker,
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Reacting {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x434F_4D50));
    let p = who.pitch_hz * rng.range(0.96, 1.05);
    let mut throat = who.throat;
    if matches!(r, Reaction::Sighs | Reaction::Parts { disgust: false }) {
        // A sigh is mostly breath.
        throat.breath = (throat.breath + 0.45).min(0.85);
        throat.press = 0.15;
    }
    let mut v = Voice::with_throat(fs, throat, seed ^ 0x564F_4943);
    // About as loud as their spoken lines a step away.
    v.gain = 2.0;
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5041_434B),
    };
    let end = match r {
        Reaction::Approves => {
            // "Mm-HM": the second hum up and falling.
            note(&mut v, 0.0, 0.16, hum(), p * 0.97, p * 0.92, 0.8);
            note(&mut v, 0.22, 0.24, hum(), p * 1.22, p * 0.98, 1.0);
            0.5
        }
        Reaction::Pleased => {
            note(
                &mut v,
                0.0,
                0.26,
                Syllable(Onset::H, Vowel::A),
                p * 1.45,
                p * 1.05,
                0.6,
            );
            note(&mut v, 0.34, 0.3, hum(), p * 1.1, p * 0.95, 0.7);
            0.7
        }
        Reaction::Laughs => {
            let n = 3 + (rng.next_u32() % 3) as usize;
            v.pulses(
                0.0,
                n,
                Syllable(Onset::H, Vowel::E),
                p * 1.3,
                0.94,
                0.85,
                0.85,
                rng.range(0.08, 0.1),
                rng.range(0.06, 0.08),
            ) + 0.1
        }
        Reaction::Tuts => {
            let gap = rng.range(0.15, 0.2);
            click(&mut f, fs, 0.0, 0.9);
            click(&mut f, fs, gap, 0.8);
            if rng.chance(0.4) {
                click(&mut f, fs, gap * 2.0, 0.6);
            }
            gap * 2.0 + 0.1
        }
        Reaction::Hmphs => {
            // A short push of air through the nose with a grunt of voice in it.
            breath(&mut f, fs, 0.0, 0.18, 700.0, 0.22, 0.008);
            note(&mut v, 0.0, 0.14, hum(), p * 1.05, p * 0.8, 0.95);
            0.3
        }
        Reaction::Sighs => {
            breath(&mut f, fs, 0.0, 0.85, 1_100.0, 0.16, 0.12);
            note(
                &mut v,
                0.05,
                0.75,
                Syllable(Onset::H, Vowel::A),
                p * 1.12,
                p * 0.72,
                0.65,
            );
            0.95
        }
        Reaction::Gasps => {
            // In through the mouth, sharp, then a low disapproving hum.
            breath(&mut f, fs, 0.0, 0.3, 1_900.0, 0.3, 0.04);
            note(&mut v, 0.55, 0.42, hum(), p * 0.95, p * 0.75, 0.8);
            1.05
        }
        Reaction::Joins => {
            if !rec.take(&mut f, "bag", 0.0, 0.06, 0.6) {
                breath(&mut f, fs, 0.0, 0.25, 900.0, 0.06, 0.02);
            }
            rec.take(&mut f, "cloth", 0.35, 0.04, 0.5);
            note(&mut v, 0.8, 0.3, hum(), p * 1.08, p * 0.96, 0.8);
            1.2
        }
        Reaction::Parts { disgust } => {
            if disgust {
                breath(&mut f, fs, 0.0, 0.18, 700.0, 0.22, 0.008);
                note(&mut v, 0.0, 0.14, hum(), p * 1.05, p * 0.8, 0.95);
            } else {
                note(
                    &mut v,
                    0.0,
                    0.7,
                    Syllable(Onset::H, Vowel::A),
                    p * 1.08,
                    p * 0.75,
                    0.55,
                );
            }
            if !rec.take(&mut f, "bag", 0.8, 0.06, 0.6) {
                breath(&mut f, fs, 0.8, 0.25, 900.0, 0.06, 0.02);
            }
            1.5
        }
        Reaction::Ahem => {
            // The rasp of a throat cleared, then "a-HEM".
            f.burst(0.0, 0.07, Biquad::lowpass(fs, 700.0, 0.8), 0.14, 0.004)
                .grains = 0.6;
            note(
                &mut v,
                0.1,
                0.1,
                Syllable(Onset::None, Vowel::Uh),
                p,
                p * 0.98,
                0.35,
            );
            note(
                &mut v,
                0.22,
                0.3,
                Syllable(Onset::H, Vowel::E),
                p * 1.25,
                p * 1.0,
                0.55,
            );
            v.steps.push((0.4, Step::Sing(p * 0.98, hum(), 0.7)));
            v.steps.push((0.5, Step::Hush));
            0.65
        }
    };
    f.last(end + 0.15);
    Reacting { foley: f, voice: v }
}

/// When each member last reacted.
#[derive(Resource, Debug, Default)]
pub(crate) struct Companions {
    last: Vec<(Entity, f64)>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn companion_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    names: Query<&Name>,
    looks: crate::speech::Looks,
    library: Res<crate::speech::VoiceLibrary>,
    mut state: ResMut<Companions>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !audio.is_running() || !settings.companions {
        stories.clear();
        return;
    }
    let now = time.elapsed_secs_f64();
    let listener = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    state.last.retain(|(_, t)| now - t < AGAIN_S);
    for s in stories.read() {
        // NPC AI's own leaving names the companion as the actor (the leader the target).
        let member = if s.kind == "companion_leaves" {
            s.actor
        } else {
            s.target
        };
        let Some(member) = member else { continue };
        let seed = audio.next_seed();
        let r = match s.kind.as_str() {
            "approval" => Reaction::of_approval(&s.item, s.amount),
            "companion_joins" => Some(Reaction::Joins),
            "companion_parts" => Some(Reaction::Parts {
                disgust: s.item == "left",
            }),
            // Left waiting too long: gone in a huff.
            "companion_leaves" => Some(Reaction::Parts { disgust: true }),
            "wage_due" => Some(Reaction::Ahem),
            _ => None,
        };
        let Some(r) = r else { continue };
        let Ok(place) = places.get(member) else {
            continue;
        };
        let at = place.translation() + DVec3::Y * 1.55;
        if at.distance(listener) > REACH_M as f64 {
            continue;
        }
        if state.last.iter().any(|(e, _)| *e == member) {
            continue;
        }
        state.last.push((member, now));
        let who = names.get(member).map_or_else(
            |_| Speaker::of(member.to_bits()),
            |n| Speaker::named(&library, n.as_str(), crate::speech::look_of(&looks, member)),
        );
        let sound = reaction(r, who, fs, seed, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(sound),
            PlayOptions::at(at)
                .range(1.0, REACH_M)
                .follow(member)
                .reverb(0.2),
        );
        if id.is_none() {
            continue;
        }
        cues.write(AudioCue {
            voice: id,
            position: Some(at),
            name: r.name().into(),
            loudness: 0.3,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(r: Reaction, who: Speaker) -> Vec<f32> {
        let mut rec = Recordings::default();
        let mut s = reaction(r, who, 48_000.0, 7, &mut rec, false);
        let mut out = vec![0.0; 48_000 * 3];
        let n = s.fill(&mut out);
        out.truncate(n);
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn deeds_are_taken_as_they_should_be() {
        assert_eq!(Reaction::of_approval("theft", -6.0), Some(Reaction::Tuts));
        assert_eq!(
            Reaction::of_approval("murder", -18.0),
            Some(Reaction::Gasps)
        );
        assert_eq!(
            Reaction::of_approval("violence", -12.0),
            Some(Reaction::Hmphs)
        );
        assert_eq!(Reaction::of_approval("drink", 4.0), Some(Reaction::Laughs));
        assert_eq!(Reaction::of_approval("job", 8.0), Some(Reaction::Pleased));
        assert_eq!(Reaction::of_approval("paid", 4.0), Some(Reaction::Approves));
        assert_eq!(Reaction::of_approval("paid", 0.0), None);
    }

    #[test]
    fn every_reaction_is_short_audible_and_never_clips() {
        let who = Speaker::of(3);
        for r in [
            Reaction::Approves,
            Reaction::Pleased,
            Reaction::Laughs,
            Reaction::Tuts,
            Reaction::Hmphs,
            Reaction::Sighs,
            Reaction::Gasps,
            Reaction::Joins,
            Reaction::Parts { disgust: true },
            Reaction::Parts { disgust: false },
            Reaction::Ahem,
        ] {
            let x = render(r, who);
            let secs = x.len() as f32 / 48_000.0;
            assert!(secs < 1.8, "{r:?} lasts {secs} s");
            let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak < 0.95, "{r:?} peaks at {peak}");
            assert!(rms(&x) > 0.004, "{r:?} is inaudible: {}", rms(&x));
        }
    }

    #[test]
    fn a_womans_hum_sits_higher_than_a_mans() {
        let low = |hz: f32| {
            let who = Speaker {
                pitch_hz: hz,
                throat: Throat {
                    tract: 1.0,
                    breath: 0.1,
                    rough: 0.1,
                    press: 0.4,
                },
            };
            let x = render(Reaction::Approves, who);
            // The second hum's pitch, by autocorrelation over 60..400 Hz.
            let w = &x[(0.3 * 48_000.0) as usize..(0.4 * 48_000.0) as usize];
            let best = (120..800)
                .max_by(|&a, &b| {
                    let c = |lag: usize| -> f32 {
                        w.iter().zip(&w[lag..]).map(|(p, q)| p * q).sum::<f32>()
                    };
                    c(a).total_cmp(&c(b))
                })
                .unwrap();
            48_000.0 / best as f32
        };
        let (her, him) = (low(210.0), low(110.0));
        assert!(her > him * 1.5, "{her} Hz vs {him} Hz");
    }
}
