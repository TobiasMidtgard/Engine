//! Street hawkers (the NPC AI's `hawker`): the milk-woman's round in the early morning and the
//! pie-man's at dinner and supper. Their cries are their own spoken lines; this is the rest.
//!
//! * **The pie-man's bell** (story event `hawk` with item `pies`, at each stop's first cry): a
//!   small handbell shaken to bring the houses out, as the pie-men rang theirs.
//! * **A sale** (story event `buy`: the buyer the actor, the hawker the target, item the ware):
//!   at the hawker, milk is the tin dipper knocked on the pail's rim and the milk poured into
//!   the buyer's jug; a pie is the cloth over the tray turned back, the crust lifted out with a
//!   crackle and the cloth laid over again. Then the pennies counted into the hawker's palm, at
//!   the buyer.
//!
//! Recorded takes (pours, cloth, coins) play where they have loaded.

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;

use crate::bells::{Bell, BellKind, BellSound, Ringing};
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::market::Stall;
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// A sale is heard within this of the ears, m.
pub const SALE_M: f32 = 22.0;
/// The pie-man's bell carries this far, m.
pub const BELL_M: f32 = 90.0;
/// The pie-man shakes his bell this long, s.
pub const BELL_S: f32 = 1.6;

/// What a hawker sells, from a story event's item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ware {
    Milk,
    Pies,
}

impl Ware {
    pub fn of(item: &str) -> Option<Ware> {
        let item = item.to_ascii_lowercase();
        if item.contains("milk") {
            Some(Ware::Milk)
        } else if item.contains("pie") {
            Some(Ware::Pies)
        } else {
            None
        }
    }
}

/// The pie-man's bell: a small brass handbell.
pub const PIE_BELL: Bell = Bell {
    kind: BellKind::Hand,
    mass_kg: 0.45,
    hours: false,
};

/// Serving one buyer `ware`, at the hawker.
pub(crate) fn serve_sound(
    fs: f32,
    ware: Ware,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4841_574b));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5345_5256),
    };
    match ware {
        Ware::Milk => {
            // The tin dipper into the pail: knocked on the rim, the milk scooped.
            let tin = |hz: f32| {
                modes(
                    fs,
                    hz,
                    &[(1.0, 0.18, 1.0), (2.3, 0.1, 0.5), (3.9, 0.06, 0.3)],
                )
            };
            f.strike(0.0, 0.0006, 0.35, tin(rng.range(1_150.0, 1_400.0)));
            let b = f.burst(0.12, 0.3, Biquad::bandpass(fs, 700.0, 1.4), 0.12, 0.2);
            b.wobble = 7.0;
            // Poured into the jug, then the last drops.
            if !rec.take(&mut f, "pour", 0.55, 0.04, 1.1) {
                let b = f.burst(0.55, 1.0, Biquad::bandpass(fs, 1_100.0, 1.3), 0.16, 0.15);
                b.wobble = 12.0;
                b.glide = Some((900.0, 1_500.0, 1.3));
            }
            for k in 0..2 {
                let at = 1.75 + k as f32 * rng.range(0.15, 0.25);
                f.strike(
                    at,
                    0.0003,
                    0.06,
                    modes(fs, rng.range(1_600.0, 2_200.0), &[(1.0, 0.02, 1.0)]),
                );
            }
            // The dipper hung back on the pail.
            f.strike(2.3, 0.0006, 0.2, tin(rng.range(1_150.0, 1_400.0)));
            f.last(2.8);
        }
        Ware::Pies => {
            // The cloth turned back off the tray.
            if !rec.take(&mut f, "cloth", 0.0, 0.035, 0.5) {
                let b = f.burst(0.0, 0.35, Biquad::bandpass(fs, 2_400.0, 0.7), 0.08, 0.4);
                b.grains = 0.5;
            }
            // A pie lifted out: the crust crackling in the hand, the tin it sat in tapped.
            let b = f.burst(0.6, 0.22, Biquad::bandpass(fs, 3_200.0, 0.9), 0.07, 0.15);
            b.grains = 0.9;
            f.strike(
                0.62,
                0.0008,
                0.12,
                modes(
                    fs,
                    rng.range(900.0, 1_200.0),
                    &[(1.0, 0.08, 1.0), (2.7, 0.04, 0.4)],
                ),
            );
            // The cloth laid over again.
            if !rec.take(&mut f, "cloth", 1.3, 0.025, 0.5) {
                let b = f.burst(1.3, 0.3, Biquad::bandpass(fs, 2_200.0, 0.7), 0.05, 0.4);
                b.grains = 0.5;
            }
            f.last(1.9);
        }
    }
    f
}

/// The pennies and the pie-man's bell for the hawkers' story events near the listener.
pub(crate) fn hawker_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
    mut played: Local<u64>,
) {
    if !audio.is_running() || !settings.hawkers {
        stories.clear();
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let at = |e: Option<Entity>| -> Option<DVec3> {
        e.and_then(|e| places.get(e).ok()).map(|t| t.translation())
    };
    for s in stories.read() {
        let Some(ware) = Ware::of(&s.item) else {
            continue;
        };
        *played += 1;
        let seed = 0x4a57_0000 ^ played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        match s.kind.as_str() {
            "hawk" if ware == Ware::Pies => {
                let Some(p) = at(s.actor).filter(|p| p.distance(ears) < BELL_M as f64) else {
                    continue;
                };
                // Held at the hip, shaken.
                let p = p + DVec3::Y * 1.0;
                let bell = BellSound::new(fs, PIE_BELL, Ringing::Alarm { secs: BELL_S }, seed);
                let id = audio.play(
                    bell,
                    PlayOptions::at(p)
                        .range(3.0, BELL_M)
                        .reverb(0.3)
                        .outdoors()
                        .gain_db(-6.0),
                );
                if !id.is_none() {
                    cues.write(AudioCue {
                        voice: id,
                        position: Some(p),
                        name: "hawker.bell".into(),
                        loudness: 0.4,
                    });
                }
            }
            "buy" => {
                let hawker = at(s.target);
                let buyer = at(s.actor);
                if let Some(p) = hawker.filter(|p| p.distance(ears) < SALE_M as f64) {
                    let p = p + DVec3::Y * 1.0;
                    let f = serve_sound(fs, ware, seed, &mut recordings, wait);
                    let id = audio.play_boxed(
                        Box::new(f),
                        PlayOptions::at(p).range(1.5, SALE_M).reverb(0.2).outdoors(),
                    );
                    if !id.is_none() {
                        cues.write(AudioCue {
                            voice: id,
                            position: Some(p),
                            name: format!(
                                "hawker.serve.{}",
                                if ware == Ware::Milk { "milk" } else { "pies" }
                            ),
                            loudness: 0.2,
                        });
                    }
                }
                // Paid once served: a penny or two counted into the hawker's palm.
                if let Some(p) = buyer
                    .or(hawker)
                    .filter(|p| p.distance(ears) < SALE_M as f64)
                {
                    let p = p + DVec3::Y * 1.0;
                    let pennies = if ware == Ware::Milk { 1.0 } else { 2.0 };
                    let f = crate::market::sound(
                        Stall::Paid(pennies),
                        fs,
                        seed ^ 0x5041_5900,
                        &mut recordings,
                        wait,
                    );
                    let after = if ware == Ware::Milk { 2.8 } else { 1.9 };
                    let id = audio.play_boxed(
                        Box::new(f),
                        PlayOptions::at(p)
                            .range(1.5, SALE_M)
                            .reverb(0.2)
                            .outdoors()
                            .delay(after),
                    );
                    if !id.is_none() {
                        cues.write(AudioCue {
                            voice: id,
                            position: Some(p),
                            name: "hawker.paid".into(),
                            loudness: 0.2,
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
    use crate::Sound;

    const FS: f32 = 48_000.0;

    fn render(mut s: impl Sound, secs: f32) -> Vec<f32> {
        let mut buf = vec![0.0f32; (secs * FS) as usize];
        let n = s.fill(&mut buf);
        buf.truncate(n);
        buf
    }

    fn peak(x: &[f32]) -> f32 {
        x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }

    #[test]
    fn wares_are_known_by_name() {
        assert_eq!(Ware::of("milk"), Some(Ware::Milk));
        assert_eq!(Ware::of("hot_pies"), Some(Ware::Pies));
        assert_eq!(Ware::of("cloth"), None);
    }

    #[test]
    fn milk_is_dipped_and_poured_and_a_pie_is_uncovered_and_lifted() {
        let mut rec = Recordings::default();
        let milk = render(serve_sound(FS, Ware::Milk, 3, &mut rec, false), 4.0);
        let pie = render(serve_sound(FS, Ware::Pies, 3, &mut rec, false), 4.0);
        let at = |t: f32| (t * FS) as usize;
        assert!(peak(&milk[..at(0.1)]) > 0.02, "the dipper on the rim");
        assert!(peak(&milk[at(0.7)..at(1.5)]) > 0.01, "the pour");
        assert!(peak(&pie[at(0.55)..at(0.9)]) > 0.01, "the pie lifted");
        assert!(peak(&milk) < 1.0 && peak(&pie) < 1.0);
        assert!(milk.len() > pie.len());
    }
}
