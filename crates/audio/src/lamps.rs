//! The lamplighter (NPC AI's `lamp.rs`): at dusk it goes from post to post with a long pole and
//! a little flame and lights each street lamp; at first light it goes round again and puts
//! them out. Each lamp it tends is heard up at the lantern, over the lamplighter's head:
//!
//! * **Lighting** (trigger `light_lamp`): the pole goes up with a swish, its hook knocks the
//!   lantern's tin frame and the panes tick, the little door is hooked open on a squeaking
//!   hinge, the wick takes the flame with a soft flutter that settles to a small steady burn,
//!   the door is knocked shut on its latch, and the pole's iron butt is grounded on the stones.
//! * **Putting out** (trigger `snuff_lamp`): the same reach, but the pole's snuffer cap comes
//!   down over the flame with a dull tin tock and the wick dies with a breath and a tiny hiss.
//!
//! The lantern is found at the lamp spot (`UseSpot` of kind `Other("lamp")`) the lamplighter
//! stands by, [`LANTERN_H`] above its foot; failing one, just ahead of the lamplighter.
//!
//! As in a town before gas: the lamplighter's pole with its hook, its flame and its cap, the
//! oil lamps lit one by one at nightfall.

use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::AnimationTrigger;
use engine_world::{SpotKind, UseSpot};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// A lamp being lit or put out heard within this, m (a still street at night).
pub const LAMP_M: f64 = 30.0;
/// The lantern over the foot of its post, m (NPC AI's `LAMP_H`).
pub const LANTERN_H: f64 = 2.75;
/// A lamp spot this near the lamplighter (flat m) is the lamp it tends.
const SPOT_M: f64 = 1.6;
/// Without a spot, the lantern this far ahead of the lamplighter, m (NPC AI's `STAND_M`).
const STAND_M: f64 = 0.65;
/// When the lamp changes, s into the tending (NPC AI's `TEND_S` 3.4 x `CHANGE_AT` 0.62).
pub const CHANGE_S: f32 = 2.1;

/// Recorded takes: `lantern_door`, `wick_light`, `snuff`, `pole_tap`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/lamps.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/lamps.json: {e}");
                Vec::new()
            })
    })
}

fn foley(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> (Foley, Rec<'_>, Noise) {
    (
        Foley::new(fs, Noise::new(seed ^ 0x4c41_4d50)),
        Rec {
            recordings,
            wait,
            rng: Noise::new(seed ^ 0x5749_434b),
        },
        Noise::new(seed | 1),
    )
}

/// The lantern's tin frame knocked: a thin ring with the panes ticking in it.
pub(crate) fn knock(f: &mut Foley, at: f32, force: f32, rng: &mut Noise) {
    let fs = f.fs;
    f.strike(
        at,
        0.0006,
        0.5 * force,
        modes(
            fs,
            rng.range(1_150.0, 1_450.0),
            &[
                (1.0, 0.09, 1.0),
                (2.31, 0.06, 0.6),
                (3.9, 0.04, 0.35),
                (6.2, 0.025, 0.2),
            ],
        ),
    );
    // A pane rattling in its lead.
    for k in 0..rng.range(2.0, 4.0) as usize {
        f.strike(
            at + 0.012 + k as f32 * rng.range(0.018, 0.03),
            0.0002,
            0.12 * force * rng.range(0.5, 1.0),
            modes(
                fs,
                rng.range(3_800.0, 5_200.0),
                &[(1.0, 0.03, 1.0), (1.6, 0.02, 0.5)],
            ),
        );
    }
}

/// The little door on its hinge: a dry iron squeak, short.
pub(crate) fn hinge(f: &mut Foley, at: f32, len: f32, rng: &mut Noise) {
    let fs = f.fs;
    let hz = rng.range(1_500.0, 2_300.0);
    let rate = rng.range(90.0, 140.0);
    f.squeal(
        at,
        (len * rate) as u32,
        rate,
        0.09,
        modes(
            fs,
            hz,
            &[(1.0, 0.03, 1.0), (1.87, 0.02, 0.5), (2.95, 0.015, 0.3)],
        ),
    );
}

/// The door shut on its latch: a click and the frame answering.
pub(crate) fn latch(f: &mut Foley, at: f32, rng: &mut Noise) {
    let fs = f.fs;
    f.strike(
        at,
        0.0003,
        0.3,
        modes(
            fs,
            rng.range(2_600.0, 3_400.0),
            &[(1.0, 0.03, 1.0), (2.2, 0.02, 0.5)],
        ),
    );
    knock(f, at + 0.006, 0.45, rng);
}

/// The pole swung up or down: the air past a long ash stave.
fn swish(f: &mut Foley, at: f32, up: bool, rng: &mut Noise) {
    let (a, b) = if up { (350.0, 900.0) } else { (800.0, 300.0) };
    f.whoosh(at, rng.range(0.35, 0.5), a, b, 0.035);
}

/// The pole's iron butt grounded on the stones.
fn ground(f: &mut Foley, at: f32, rng: &mut Noise) {
    let fs = f.fs;
    f.strike(
        at,
        0.002,
        0.18,
        modes(
            fs,
            rng.range(140.0, 180.0),
            &[(1.0, 0.07, 1.0), (2.4, 0.045, 0.5), (4.1, 0.03, 0.3)],
        ),
    );
    f.strike(
        at + 0.001,
        0.0004,
        0.06,
        modes(
            fs,
            rng.range(1_500.0, 1_900.0),
            &[(1.0, 0.1, 1.0), (2.76, 0.07, 0.5)],
        ),
    );
}

/// The wick taking the flame: a soft low flutter of air drawn in.
pub(crate) fn fwup(f: &mut Foley, at: f32) {
    let fs = f.fs;
    let b = f.burst(at, 0.22, Biquad::lowpass(fs, 320.0, 0.7), 0.22, 0.25);
    b.wobble = 0.5;
}

/// The flame climbing the wick: a flutter, a few spits, settling to a small burn.
pub(crate) fn catch(f: &mut Foley, at: f32, rng: &mut Noise) {
    let fs = f.fs;
    let b = f.burst(at + 0.02, 0.9, Biquad::bandpass(fs, 900.0, 0.8), 0.05, 0.12);
    b.wobble = 0.8;
    let b = f.burst(
        at + 0.05,
        0.7,
        Biquad::bandpass(fs, 3_000.0, 0.7),
        0.03,
        0.05,
    );
    b.grains = 0.15;
    // The oil spitting once or twice as the flame climbs the wick.
    for _ in 0..rng.range(1.0, 3.0) as usize {
        let t = at + rng.range(0.1, 0.6);
        let s = f.burst(t, 0.012, Biquad::bandpass(fs, 4_500.0, 0.9), 0.08, 0.1);
        s.grains = 0.9;
    }
}

/// The snuffer cap over the flame: a dull tin tock.
fn cap(f: &mut Foley, at: f32, rng: &mut Noise) {
    let fs = f.fs;
    f.strike(
        at,
        0.0015,
        0.3,
        modes(
            fs,
            rng.range(620.0, 820.0),
            &[(1.0, 0.05, 1.0), (2.6, 0.03, 0.5), (4.4, 0.02, 0.25)],
        ),
    );
}

/// The breath of air the cap pushes out, and the wick's tiny hiss as it dies.
pub(crate) fn snuff(f: &mut Foley, at: f32) {
    let fs = f.fs;
    f.burst(at + 0.01, 0.2, Biquad::lowpass(fs, 500.0, 0.7), 0.16, 0.1);
    let s = f.burst(
        at + 0.03,
        0.45,
        Biquad::highpass(fs, 5_000.0, 0.7),
        0.012,
        0.1,
    );
    s.grains = 0.3;
}

/// A lamp lit (`lighting`) or put out by the lamplighter, from its reaching up.
pub(crate) fn tend_sound(
    fs: f32,
    seed: u64,
    lighting: bool,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    // Small sounds, close to; up to the recorded takes' level.
    f.synth = 3.0;
    swish(&mut f, 0.15, true, &mut rng);
    // The hook finds the lantern.
    let met = rng.range(0.75, 0.95);
    if !rec.take(&mut f, "pole_tap", met, 0.012, 0.4) {
        knock(&mut f, met, 1.0, &mut rng);
    }
    if lighting {
        // The door hooked open.
        let open = met + rng.range(0.25, 0.4);
        if !rec.take(&mut f, "lantern_door", open, 0.025, 0.8) {
            hinge(&mut f, open, 0.35, &mut rng);
            knock(&mut f, open + 0.33, 0.35, &mut rng);
        }
        let lit = CHANGE_S + rng.range(-0.05, 0.05);
        fwup(&mut f, lit);
        if !rec.take(&mut f, "wick_light", lit - 0.03, 0.012, 1.0) {
            catch(&mut f, lit, &mut rng);
        }
        // And shut again.
        let shut = lit + rng.range(0.45, 0.6);
        if !rec.take(&mut f, "lantern_door", shut, 0.025, 0.6) {
            hinge(&mut f, shut - 0.2, 0.18, &mut rng);
            latch(&mut f, shut, &mut rng);
        }
    } else {
        let out = CHANGE_S + rng.range(-0.05, 0.05);
        cap(&mut f, out, &mut rng);
        // Not a breath blown: the little air the cap pushes past the flame.
        if !rec.take(&mut f, "snuff", out - 0.02, 0.008, 0.6) {
            snuff(&mut f, out);
        }
        // The cap lifted off and the frame left swinging a little.
        knock(&mut f, out + rng.range(0.4, 0.55), 0.3, &mut rng);
    }
    swish(&mut f, 2.85, false, &mut rng);
    ground(&mut f, 3.25, &mut rng);
    f.last(3.9);
    f
}

/// Where the lantern hangs that `who` reaches up to, from the lamp spots about.
fn lantern(at: DVec3, ahead: DVec3, spots: &[DVec3]) -> DVec3 {
    spots
        .iter()
        .map(|s| (*s, DVec2::new(s.x - at.x, s.z - at.z).length()))
        .filter(|s| s.1 < SPOT_M)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|s| s.0 + DVec3::Y * LANTERN_H)
        .unwrap_or_else(|| {
            let flat = ahead.with_y(0.0).normalize_or(DVec3::Z);
            at + flat * STAND_M + DVec3::Y * LANTERN_H
        })
}

/// Lamps lit and put out by the lamplighter, heard at the lantern.
#[allow(clippy::too_many_arguments)]
pub(crate) fn lamp_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut triggers: MessageReader<AnimationTrigger>,
    folk: Query<&GlobalTransform>,
    spots: Query<(&UseSpot, &GlobalTransform)>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let running = audio.is_running() && settings.lamps;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let mut lamps: Option<Vec<DVec3>> = None;
    for t in triggers.read() {
        let lighting = match t.name.as_str() {
            "light_lamp" => true,
            "snuff_lamp" => false,
            _ => continue,
        };
        let Ok(gt) = folk.get(t.entity) else {
            continue;
        };
        let p = gt.translation();
        if !running || p.distance(ears) > LAMP_M {
            continue;
        }
        let near = lamps.get_or_insert_with(|| {
            spots
                .iter()
                .filter(|(s, _)| matches!(&s.kind, SpotKind::Other(k) if k == "lamp"))
                .map(|(_, g)| g.translation())
                .collect()
        });
        let at = lantern(p, gt.forward().as_dvec3(), near);
        let f = tend_sound(fs, audio.next_seed(), lighting, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(at).range(1.5, LAMP_M as f32).gain_db(3.0),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: if lighting { "lamp.light" } else { "lamp.snuff" }.into(),
                loudness: 0.08,
            });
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

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|x| x * x).sum::<f32>() / s.len().max(1) as f32).sqrt()
    }

    fn peak(s: &[f32]) -> f32 {
        s.iter().fold(0.0f32, |m, x| m.max(x.abs()))
    }

    #[test]
    fn lighting_a_lamp_knocks_opens_catches_and_grounds_the_pole() {
        let mut rec = Recordings::default();
        let s = render(&mut tend_sound(FS, 7, true, &mut rec, false), 4.0);
        assert!(s.len() as f32 > 3.5 * FS, "{}", s.len());
        let at = |t: f32| (t * FS) as usize;
        // The knock, the flame catching and the pole grounded each stand out of the quiet.
        let knock = peak(&s[at(0.7)..at(1.05)]);
        let lit = rms(&s[at(2.0)..at(2.4)]);
        let ground = peak(&s[at(3.2)..at(3.45)]);
        let quiet = rms(&s[at(0.0)..at(0.1)]);
        assert!(knock > 0.02, "{knock}");
        assert!(lit > 0.004 && lit > quiet * 3.0, "{lit} {quiet}");
        assert!(ground > 0.02, "{ground}");
        assert!(peak(&s) < 1.0);
    }

    #[test]
    fn putting_a_lamp_out_is_a_tock_and_a_breath_not_a_flame() {
        let mut rec = Recordings::default();
        let out = render(&mut tend_sound(FS, 7, false, &mut rec, false), 4.0);
        let mut rec = Recordings::default();
        let lit = render(&mut tend_sound(FS, 7, true, &mut rec, false), 4.0);
        let at = |t: f32| (t * FS) as usize;
        let tock = peak(&out[at(2.0)..at(2.25)]);
        assert!(tock > 0.02, "{tock}");
        // The flame's flutter lasts; the snuffing is over quickly.
        let tail_out = rms(&out[at(2.3)..at(2.55)]);
        let tail_lit = rms(&lit[at(2.3)..at(2.55)]);
        assert!(tail_lit > tail_out, "{tail_lit} {tail_out}");
    }

    #[test]
    fn the_lantern_is_over_the_nearest_lamp_spot_else_ahead() {
        let spots = [DVec3::new(10.0, 0.0, 0.0), DVec3::new(1.0, 0.0, 0.5)];
        let at = lantern(DVec3::new(0.5, 0.0, 0.0), DVec3::X, &spots);
        assert!(
            (at - DVec3::new(1.0, LANTERN_H, 0.5)).length() < 1e-9,
            "{at}"
        );
        let at = lantern(DVec3::new(-5.0, 0.0, 0.0), -DVec3::Z, &spots);
        assert!(
            (at - DVec3::new(-5.0, LANTERN_H, -STAND_M)).length() < 1e-9,
            "{at}"
        );
    }
}
