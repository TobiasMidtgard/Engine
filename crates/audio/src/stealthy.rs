//! The thief's small sounds, from the RPG's "being heard" stories: a pebble thrown to draw
//! someone off, landing where it was aimed; a candle, lantern or torch put out; a lamp lit
//! again by the keeper who notices it dark.
//!
//! * **A pebble lands** (`stone_landed`, item the floor): it lands with the floor's own knock
//!   and bounces once or twice: a sharp click and skitter on flagstones and tiles, a dull tock
//!   on packed earth, a hollow knock on boards, a crunch in gravel, a muffled thump in grass, a
//!   plip in shallow water, a soft puff in snow, a wet slap in mud. Where comes from the
//!   `NoiseEvent` the game writes with it (a place, no source, the story's radius).
//! * **Put out** (`lamp_doused`, item candle / lantern / torch): a candle's wick pinched with a
//!   tiny wet hiss; a lantern's little door opened, the flame blown and the door shut; a
//!   torch's head smothered with a scuff and a sizzle.
//! * **Lit** (`lamp_lit`): flint struck on steel a few times, the spark taken, and the wick
//!   catching (a torch's pitch with a bigger rush).
//!
//! Heard as close, quiet sounds (the game makes them carry to its villagers a few metres:
//! [`STONE_M`] for the loudest pebble, [`LAMP_M`] for a lamp).

use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::{NoiseEvent, StoryEvent};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::lamps::{catch, fwup, hinge, latch, snuff};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// A pebble heard within this, m.
pub const STONE_M: f32 = 30.0;
/// A lamp put out or lit heard within this, m.
pub const LAMP_M: f32 = 15.0;
/// How long a place-only noise waits for its story, s.
const NOISE_KEEP_S: f64 = 0.5;
const STONE_RMS: f32 = 0.04;

/// Recorded takes: `stone_hard`, `stone_wood` (pebbles landing), `flint_steel`, `candle_blow`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/stealth.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/stealth.json: {e}");
                Vec::new()
            })
    })
}

/// What a pebble lands on (the RPG's floors).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Floor {
    Soft,
    Earth,
    Loose,
    Boards,
    Water,
    Hard,
    Snow,
    Mud,
}

impl Floor {
    pub fn parse(s: &str) -> Floor {
        match s {
            "soft" => Floor::Soft,
            "loose" => Floor::Loose,
            "boards" => Floor::Boards,
            "water" => Floor::Water,
            "hard" => Floor::Hard,
            "snow" => Floor::Snow,
            "mud" => Floor::Mud,
            _ => Floor::Earth,
        }
    }

    /// How hard the pebble bounces back up, 0 (stays put) .. 1.
    fn bounce(self) -> f32 {
        match self {
            Floor::Hard => 0.55,
            Floor::Boards => 0.45,
            Floor::Earth => 0.3,
            Floor::Loose => 0.12,
            _ => 0.0,
        }
    }
}

/// One knock of a pebble on `floor` at `at` s, `force` 0..1.
fn knock(f: &mut Foley, rng: &mut Noise, floor: Floor, at: f32, force: f32) {
    let fs = f.fs;
    match floor {
        Floor::Hard => {
            let hz = rng.range(2_600.0, 3_400.0);
            f.strike(
                at,
                0.0003,
                0.5 * force,
                modes(
                    fs,
                    hz,
                    &[(1.0, 0.03, 1.0), (1.71, 0.02, 0.6), (2.9, 0.012, 0.35)],
                ),
            );
            f.burst(
                at,
                0.01,
                Biquad::highpass(fs, 4_000.0, 0.7),
                0.1 * force,
                0.1,
            );
        }
        Floor::Boards => {
            f.strike(
                at,
                0.0006,
                0.45 * force,
                modes(
                    fs,
                    rng.range(200.0, 260.0),
                    &[(1.0, 0.06, 1.0), (2.3, 0.04, 0.5)],
                ),
            );
            f.strike(
                at,
                0.0003,
                0.25 * force,
                modes(fs, rng.range(1_300.0, 1_700.0), &[(1.0, 0.015, 1.0)]),
            );
        }
        Floor::Earth => {
            f.strike(
                at,
                0.0008,
                0.3 * force,
                modes(
                    fs,
                    rng.range(700.0, 950.0),
                    &[(1.0, 0.012, 1.0), (2.2, 0.008, 0.4)],
                ),
            );
            f.burst(
                at,
                0.03,
                Biquad::lowpass(fs, 1_500.0, 0.7),
                0.12 * force,
                0.1,
            );
        }
        Floor::Loose => {
            let b = f.burst(
                at,
                0.09,
                Biquad::bandpass(fs, 2_200.0, 0.8),
                0.2 * force,
                0.05,
            );
            b.grains = 0.8;
            f.burst(at, 0.04, Biquad::lowpass(fs, 700.0, 0.7), 0.15 * force, 0.1);
        }
        Floor::Soft => {
            f.burst(
                at,
                0.05,
                Biquad::lowpass(fs, 450.0, 0.7),
                0.25 * force,
                0.15,
            );
            let b = f.burst(
                at,
                0.07,
                Biquad::bandpass(fs, 2_500.0, 0.7),
                0.03 * force,
                0.2,
            );
            b.grains = 0.5;
        }
        Floor::Water => {
            // The plip: a bubble's chirp rising, and a little spray.
            let b = f.burst(
                at + 0.005,
                0.05,
                Biquad::bandpass(fs, 900.0, 4.0),
                0.3 * force,
                0.1,
            );
            b.glide = Some((700.0, 1_900.0, 4.0));
            let s = f.burst(
                at,
                0.12,
                Biquad::highpass(fs, 3_000.0, 0.7),
                0.05 * force,
                0.1,
            );
            s.grains = 0.6;
        }
        Floor::Snow => {
            let b = f.burst(
                at,
                0.08,
                Biquad::lowpass(fs, 1_200.0, 0.7),
                0.1 * force,
                0.3,
            );
            b.grains = 0.3;
        }
        Floor::Mud => {
            let b = f.burst(
                at,
                0.06,
                Biquad::bandpass(fs, 500.0, 1.2),
                0.25 * force,
                0.1,
            );
            b.glide = Some((650.0, 380.0, 1.2));
            f.burst(
                at + 0.02,
                0.1,
                Biquad::bandpass(fs, 1_800.0, 1.0),
                0.04 * force,
                0.3,
            );
        }
    }
}

/// A pebble landing on `floor`: the knock, a bounce or two, a skitter on hard floors. On
/// stone and boards a recorded pebble where there is one.
pub(crate) fn stone_sound(
    fs: f32,
    seed: u64,
    floor: Floor,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5354_4f4e));
    let mut rng = Noise::new(seed | 1);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5045_4242),
    };
    let recorded = match floor {
        Floor::Hard => rec.take(&mut f, "stone_hard", 0.0, STONE_RMS, 1.2),
        Floor::Boards => rec.take(&mut f, "stone_wood", 0.0, STONE_RMS, 0.8),
        _ => false,
    };
    if recorded {
        f.last(1.3);
        return f;
    }
    knock(&mut f, &mut rng, floor, 0.0, 1.0);
    let mut t = 0.0;
    let mut force = 1.0;
    let mut gap = rng.range(0.13, 0.19) * floor.bounce();
    for _ in 0..3 {
        force *= floor.bounce();
        if force < 0.08 {
            break;
        }
        t += gap;
        knock(&mut f, &mut rng, floor, t, force);
        gap *= floor.bounce() + 0.2;
    }
    if floor == Floor::Hard || floor == Floor::Boards {
        // Rolling to a stop.
        let b = f.burst(
            t + 0.02,
            rng.range(0.25, 0.4),
            Biquad::bandpass(
                fs,
                if floor == Floor::Hard {
                    3_500.0
                } else {
                    1_400.0
                },
                1.0,
            ),
            0.03,
            0.1,
        );
        b.grains = 0.85;
    }
    f.last(t + 0.6);
    f
}

/// Flint struck on steel: a scrape and click with a spit of sparks.
fn flint(f: &mut Foley, rng: &mut Noise, at: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.0002,
        0.25,
        modes(
            fs,
            rng.range(3_800.0, 4_600.0),
            &[(1.0, 0.012, 1.0), (1.5, 0.008, 0.5)],
        ),
    );
    let s = f.burst(at, 0.05, Biquad::highpass(fs, 5_000.0, 0.7), 0.07, 0.1);
    s.grains = 0.6;
}

/// A lamp put out (`out`) or lit, of kind `kind` ("candle", "lantern", "torch").
pub(crate) fn lamp_sound(
    fs: f32,
    seed: u64,
    kind: &str,
    out: bool,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4c41_4d50));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4455_5345),
    };
    let mut rng = Noise::new(seed | 1);
    let fsr = f.fs;
    let len = match (kind, out) {
        ("lantern", true) => {
            hinge(&mut f, 0.0, 0.3, &mut rng);
            // A short breath blown in.
            if !rec.take(&mut f, "candle_blow", 0.4, 0.02, 0.8) {
                f.burst(0.45, 0.22, Biquad::bandpass(fsr, 700.0, 0.6), 0.07, 0.25);
            }
            if !rec.take(&mut f, "snuff", 0.6, 0.008, 0.6) {
                snuff(&mut f, 0.62);
            }
            hinge(&mut f, 1.0, 0.18, &mut rng);
            latch(&mut f, 1.2, &mut rng);
            1.7
        }
        ("torch", true) => {
            // Ground out against stone or a boot: a scuff, a sizzle, the pitch smoking.
            let b = f.burst(0.0, 0.35, Biquad::bandpass(fsr, 1_200.0, 0.7), 0.12, 0.1);
            b.grains = 0.4;
            f.burst(0.05, 0.3, Biquad::lowpass(fsr, 350.0, 0.7), 0.25, 0.1);
            let s = f.burst(0.1, 0.9, Biquad::highpass(fsr, 4_000.0, 0.7), 0.05, 0.05);
            s.grains = 0.5;
            1.3
        }
        (_, true) => {
            // A candle pinched: the finger's soft touch and the wet tss.
            f.burst(0.0, 0.03, Biquad::lowpass(fsr, 900.0, 0.7), 0.02, 0.2);
            let s = f.burst(0.01, 0.18, Biquad::highpass(fsr, 4_500.0, 0.7), 0.025, 0.05);
            s.grains = 0.4;
            0.6
        }
        (kind, false) => {
            let mut t = 0.0;
            if rec.take(&mut f, "flint_steel", 0.0, 0.03, 1.5) {
                t = 1.5;
            } else {
                let n = 2 + (rng.uniform() * 3.0) as usize;
                for _ in 0..n {
                    flint(&mut f, &mut rng, t);
                    t += rng.range(0.22, 0.38);
                }
            }
            fwup(&mut f, t);
            if kind == "torch" {
                // The pitch taking with a rush.
                let b = f.burst(t, 0.6, Biquad::lowpass(fsr, 600.0, 0.7), 0.3, 0.2);
                b.wobble = 0.6;
                catch(&mut f, t + 0.1, &mut rng);
            } else if !rec.take(&mut f, "wick_light", t - 0.03, 0.012, 1.0) {
                catch(&mut f, t, &mut rng);
            }
            t + 1.2
        }
    };
    f.last(len);
    f
}

/// Place-only noises lately (a pebble's), waiting for their story.
#[derive(Resource, Default)]
pub struct Stealthy {
    noises: Vec<(f64, DVec3, f32)>,
    played: u64,
}

/// The thief's pebbles and lamps, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn stealthy_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut noises: MessageReader<NoiseEvent>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Stealthy>,
    mut cues: MessageWriter<AudioCue>,
) {
    let st = &mut *state;
    if !settings.stealthy || !audio.is_running() {
        noises.clear();
        stories.clear();
        st.noises.clear();
        return;
    }
    let now = time.real_elapsed_secs_f64();
    st.noises.retain(|n| now - n.0 < NOISE_KEEP_S);
    st.noises.extend(
        noises
            .read()
            .filter(|n| n.source.is_none())
            .map(|n| (now, n.position, n.radius)),
    );
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for ev in stories.read() {
        let (sound, at, reach, name) = match ev.kind.as_str() {
            "stone_landed" => {
                // Its place: the place-only noise of the same radius (the latest).
                let Some(i) = st
                    .noises
                    .iter()
                    .rposition(|n| (f64::from(n.2) - ev.amount).abs() < 0.01)
                else {
                    continue;
                };
                let (_, at, _) = st.noises.remove(i);
                st.played += 1;
                let floor = Floor::parse(&ev.item);
                (
                    stone_sound(fs, st.played ^ 0x5045_4242, floor, &mut recordings, wait),
                    at + DVec3::Y * 0.05,
                    STONE_M,
                    "stealth.stone",
                )
            }
            kind @ ("lamp_doused" | "lamp_lit") => {
                let Some(at) = ev
                    .target
                    .and_then(|l| places.get(l).ok())
                    .map(|t| t.translation())
                else {
                    continue;
                };
                st.played += 1;
                let out = kind == "lamp_doused";
                (
                    lamp_sound(
                        fs,
                        st.played ^ 0x4c41_4d50,
                        &ev.item,
                        out,
                        &mut recordings,
                        wait,
                    ),
                    at,
                    LAMP_M,
                    if out { "stealth.doused" } else { "stealth.lit" },
                )
            }
            _ => continue,
        };
        if at.distance(ears) > f64::from(reach) {
            continue;
        }
        let id = audio.play(
            sound,
            PlayOptions::at(at)
                .range(1.5, reach)
                .gain_db(2.0)
                .reverb(0.3),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: name.into(),
                loudness: 0.3,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    fn render(mut s: Foley) -> Vec<f32> {
        let mut buf = vec![0.0f32; 48_000 * 4];
        let n = s.fill(&mut buf);
        assert!(n < buf.len(), "never ends");
        buf.truncate(n);
        buf
    }

    fn peak(s: &[f32]) -> f32 {
        s.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }

    #[test]
    fn a_pebble_on_flagstones_clicks_and_bounces_and_in_grass_only_thumps() {
        let hard = render(stone_sound(
            48_000.0,
            3,
            Floor::Hard,
            &mut Recordings::default(),
            false,
        ));
        let soft = render(stone_sound(
            48_000.0,
            3,
            Floor::Soft,
            &mut Recordings::default(),
            false,
        ));
        assert!(hard.len() > soft.len());
        for s in [&hard, &soft] {
            let p = peak(s);
            assert!(p > 0.01 && p < 1.0, "{p}");
        }
        // Hard: a second knock after the first has died down.
        let first = peak(&hard[..480]);
        let later = peak(&hard[2_400..14_400]);
        assert!(later > first * 0.1, "{first} {later}");
        for floor in ["earth", "loose", "boards", "water", "snow", "mud", "?"] {
            let s = render(stone_sound(
                48_000.0,
                5,
                Floor::parse(floor),
                &mut Recordings::default(),
                false,
            ));
            assert!(peak(&s) > 0.005, "{floor}");
        }
    }

    #[test]
    fn every_lamp_goes_out_and_is_lit() {
        let mut rec = Recordings::default();
        for kind in ["candle", "lantern", "torch"] {
            for out in [true, false] {
                let s = render(lamp_sound(48_000.0, 9, kind, out, &mut rec, false));
                let p = peak(&s);
                assert!(p > 0.005 && p < 1.0, "{kind} {out} {p}");
            }
        }
    }
}
