//! Magic's ice floes (`engine_world::FreezeRequest`, answered by the magic module with a
//! plate of ice on the water: a body named `"Ice floe"` and its drawn `"Ice floe plate"`).
//! Nothing else says what a floe is doing, so it is followed by what happens to those two:
//!
//! * **Freezing over** (the floe appears): the water crackles into ice outward from the middle
//!   in a rush of tiny ticks, and the plate settles with a soft, deep crunch, bigger for a
//!   wider floe.
//! * **Lying**: now and then the sheet sings under its own strain, as lake ice does: a click
//!   that falls away into a "pew" whistle, sometimes with a low boom under it.
//! * **Telling** (its ice dulls in its last seconds): sharp cracks, closer together as it
//!   goes.
//! * **Breaking up** (its body goes): it splits with a crack and a crunch, the pieces knock
//!   and clink together and slosh as they tip, and it sinks with a gulp of water.
//!
//! Recorded ice cracks, singing ice, breaking ice and freezing crackle (`floes.json`) where
//! there are takes, synthesis otherwise.

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_render::MeshRenderer;
use engine_world::physics::{Collider, ColliderShape};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// What the magic module names a floe's body and its drawn plate.
pub const FLOE_NAME: &str = "Ice floe";
pub const PLATE_NAME: &str = "Ice floe plate";
/// Magic's floe size range, m (radius), and how long one takes to break up and sink, s
/// (`magic::ice::RADIUS_M`, `BREAK_SECS`).
const RADIUS_M: (f32, f32) = (1.1, 6.0);
const BREAK_SECS: f32 = 1.4;
/// Heard this far, m.
const REACH_M: f64 = 35.0;
/// Freezings heard at once (a frozen road lays a floe every few steps): the rest are
/// quieter.
const FREEZE_EVERY_S: f64 = 0.12;
/// Lying floes sing about this often each, s, and the whole lake no more often than this.
const SING_S: (f32, f32) = (7.0, 16.0);
const SING_GAP_S: f64 = 2.5;
/// Recorded levels (RMS).
const CRACK_RMS: f32 = 0.08;
const SING_RMS: f32 = 0.05;
const BREAK_RMS: f32 = 0.05;
const FORM_RMS: f32 = 0.025;

/// Recorded takes (`assets/audio/floes.json`): `ice_crack`, `ice_sing`, `ice_break`,
/// `ice_form`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/floes.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/floes.json: {e}");
                Vec::new()
            })
    })
}

/// How big a floe is, 0 (a stepping stone) .. 1 (a place to fight).
fn size_of(radius: f32) -> f32 {
    ((radius - RADIUS_M.0) / (RADIUS_M.1 - RADIUS_M.0)).clamp(0.0, 1.0)
}

/// The water crackling into ice and the plate settling.
pub(crate) fn freeze_sound(fs: f32, seed: u64, radius: f32, rec: &mut Rec) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4943_4546));
    let big = size_of(radius);
    // Ticks racing outward: thick at first, thinning as it reaches the rim.
    let ticks = (40.0 + 60.0 * big) as usize;
    let spread = 0.3 + 0.25 * big;
    for _ in 0..ticks {
        let u = rng.uniform();
        let at = spread * u * u;
        f.strike(
            at,
            0.0002,
            rng.range(0.01, 0.04) * (1.0 - 0.6 * u),
            modes(
                fs,
                rng.range(2_500.0, 7_500.0),
                &[(1.0, 0.004, 1.0), (1.7, 0.003, 0.4)],
            ),
        );
    }
    let c = f.burst(0.0, spread, Biquad::bandpass(fs, 3_500.0, 0.6), 0.03, 0.05);
    c.grains = 0.85;
    rec.take(
        &mut f,
        "ice_form",
        0.0,
        FORM_RMS * (0.7 + 0.5 * big),
        spread + 0.4,
    );
    // The plate settles on the water: a soft, deep crunch.
    let low = 110.0 - 50.0 * big;
    f.strike(
        spread * 0.6,
        0.01,
        0.25 + 0.25 * big,
        modes(
            fs,
            low * rng.range(0.9, 1.1),
            &[(1.0, 0.12, 1.0), (2.3, 0.06, 0.4)],
        ),
    );
    let w = f.burst(
        spread * 0.5,
        0.35,
        Biquad::lowpass(fs, 900.0, 0.7),
        0.05,
        0.04,
    );
    w.grains = 0.5;
    f.last(spread + 0.9);
    f
}

/// The sheet singing under its strain: a click falling away into a whistle.
pub(crate) fn sing_sound(fs: f32, seed: u64, radius: f32, rec: &mut Rec) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5349_4e47));
    let big = size_of(radius);
    if !rec.take(&mut f, "ice_sing", 0.0, SING_RMS * (0.7 + 0.5 * big), 1.6) {
        f.strike(
            0.0,
            0.0003,
            0.06,
            modes(fs, rng.range(3_000.0, 5_000.0), &[(1.0, 0.003, 1.0)]),
        );
        let len = rng.range(0.18, 0.4) * (1.0 + big);
        let top = rng.range(4_500.0, 7_000.0);
        let b = f.burst(0.0, len, Biquad::bandpass(fs, top, 9.0), 0.12, 0.002);
        b.glide = Some((top, rng.range(350.0, 700.0), 9.0));
        if rng.chance(0.5) {
            f.strike(
                0.02,
                0.02,
                0.12 + 0.15 * big,
                modes(fs, rng.range(45.0, 70.0), &[(1.0, 0.3, 1.0)]),
            );
        }
        f.last(len + 0.6);
    }
    f
}

/// A crack running through the ice; `going` 0..1 (sharper as it is nearer breaking).
pub(crate) fn crack_sound(fs: f32, seed: u64, radius: f32, going: f32, rec: &mut Rec) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4352_4b21));
    let big = size_of(radius);
    let loud = 0.7 + 0.4 * going;
    if !rec.take(&mut f, "ice_crack", 0.0, CRACK_RMS * loud, 0.8) {
        // A snap through the sheet, a zing along it, and the thud of it under the water.
        let s = f.burst(
            0.0,
            0.04,
            Biquad::highpass(fs, 1_800.0, 0.7),
            0.3 * loud,
            0.0005,
        );
        s.grains = 0.3;
        let top = rng.range(3_000.0, 5_500.0);
        let z = f.burst(
            0.01,
            0.25,
            Biquad::bandpass(fs, top, 7.0),
            0.08 * loud,
            0.002,
        );
        z.glide = Some((top, rng.range(500.0, 900.0), 7.0));
        f.strike(
            0.005,
            0.006,
            0.2 * loud,
            modes(
                fs,
                rng.range(80.0, 130.0) * (1.2 - 0.4 * big),
                &[(1.0, 0.1, 1.0), (2.7, 0.04, 0.3)],
            ),
        );
    }
    f.last(0.8);
    f
}

/// It splits up, the pieces knock, tip and slosh, and it goes down with a gulp.
pub(crate) fn break_sound(fs: f32, seed: u64, radius: f32, rec: &mut Rec) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4252_4b55));
    let big = size_of(radius);
    let taken = rec.take(
        &mut f,
        "ice_break",
        0.0,
        BREAK_RMS * (0.8 + 0.5 * big),
        BREAK_SECS + 0.4,
    );
    if !taken {
        let s = f.burst(0.0, 0.06, Biquad::highpass(fs, 1_500.0, 0.7), 0.35, 0.0005);
        s.grains = 0.35;
        let c = f.burst(0.02, 0.4, Biquad::bandpass(fs, 1_800.0, 0.7), 0.08, 0.02);
        c.grains = 0.8;
    }
    // The pieces knocking and clinking together as they tip.
    let n = (6.0 + 10.0 * big) as usize;
    for _ in 0..n {
        let at = rng.range(0.1, BREAK_SECS);
        f.strike(
            at,
            0.0006,
            rng.range(0.02, 0.07) * if taken { 0.5 } else { 1.0 },
            modes(
                fs,
                rng.range(1_200.0, 4_200.0),
                &[(1.0, 0.012, 1.0), (2.4, 0.006, 0.4)],
            ),
        );
    }
    // Sloshing as they tip, and the gulp as it goes under.
    for k in 0..3 {
        let at = 0.25 + k as f32 * 0.35 + rng.range(0.0, 0.15);
        let b = f.burst(
            at,
            0.4,
            Biquad::bandpass(fs, rng.range(350.0, 650.0), 0.8),
            0.07,
            0.1,
        );
        b.grains = 0.2;
    }
    let g = f.burst(
        BREAK_SECS - 0.1,
        0.3,
        Biquad::bandpass(fs, 260.0, 2.0),
        0.1 + 0.05 * big,
        0.03,
    );
    g.glide = Some((220.0, 420.0, 2.0));
    f.last(BREAK_SECS + 0.8);
    f
}

/// One floe followed.
struct Floe {
    at: DVec3,
    radius: f32,
    plate: Option<Entity>,
    broken: bool,
    next_sing: f32,
    cracks: u32,
    /// Seen a frame before (its plate's first paint is no crack).
    seen: bool,
}

/// Floes known.
#[derive(Default)]
pub(crate) struct Floes {
    floes: HashMap<Entity, Floe>,
    /// Plates not yet matched to a floe.
    plates: Vec<Entity>,
    last_freeze: f64,
    last_sing: f64,
    played: u64,
    rng: Option<Noise>,
}

/// Floes near the listener are heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn floe_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    named: Query<(Entity, &Name), Added<Name>>,
    bodies: Query<(&GlobalTransform, Option<&Collider>)>,
    repainted: Query<Entity, (Changed<MeshRenderer>, Without<Collider>)>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
    mut state: Local<Floes>,
) {
    let st = &mut *state;
    let now = time.elapsed_secs_f64();
    let dt = time.delta_secs();
    let rng = st.rng.get_or_insert_with(|| Noise::new(0x464c_4f45));
    let enabled = audio.is_running() && settings.ice;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let mut rec = Rec {
        recordings: &mut recordings,
        wait,
        rng: Noise::new(0x4943_4521 ^ st.played),
    };
    // (where, what, radius, gain)
    let mut play: Vec<(DVec3, Foley, f32, &'static str)> = Vec::new();
    let seed = |st_played: &mut u64| {
        *st_played += 1;
        0x464c_0000 ^ st_played.wrapping_mul(0x9e37_79b9_7f4a_7c15)
    };

    for (e, name) in &named {
        match name.as_str() {
            FLOE_NAME => {
                let Ok((t, c)) = bodies.get(e) else { continue };
                let radius = match c.map(|c| &c.shape) {
                    Some(ColliderShape::Cylinder { radius, .. }) => radius / 0.94,
                    _ => 2.0,
                };
                let at = t.translation();
                // Its plate is drawn at the same place.
                let plate = st
                    .plates
                    .iter()
                    .position(|p| {
                        bodies
                            .get(*p)
                            .is_ok_and(|(pt, _)| pt.translation().distance(at) < 0.05)
                    })
                    .map(|i| st.plates.swap_remove(i));
                st.floes.insert(
                    e,
                    Floe {
                        at,
                        radius,
                        plate,
                        broken: false,
                        next_sing: rng.range(2.0, SING_S.1),
                        cracks: 0,
                        seen: false,
                    },
                );
                if enabled && at.distance(ears) < REACH_M {
                    let s = seed(&mut st.played);
                    let crowd = now - st.last_freeze < FREEZE_EVERY_S;
                    st.last_freeze = now;
                    let f = freeze_sound(fs, s, radius, &mut rec);
                    play.push((at, f, if crowd { -8.0 } else { 0.0 }, "ice.freeze"));
                }
            }
            PLATE_NAME => st.plates.push(e),
            _ => {}
        }
    }
    st.plates.retain(|p| bodies.get(*p).is_ok());

    let mut gone = Vec::new();
    for (&e, fl) in st.floes.iter_mut() {
        let Ok((t, collider)) = bodies.get(e) else {
            gone.push(e);
            continue;
        };
        fl.at = t.translation();
        let near = enabled && fl.at.distance(ears) < REACH_M;
        if fl.broken {
            continue;
        }
        if collider.is_none() {
            // Its body went: it is breaking up.
            fl.broken = true;
            if near {
                let s = seed(&mut st.played);
                play.push((
                    fl.at,
                    break_sound(fs, s, fl.radius, &mut rec),
                    0.0,
                    "ice.break",
                ));
            }
            continue;
        }
        let seen = std::mem::replace(&mut fl.seen, true);
        if let Some(p) = fl.plate
            && seen
            && repainted.get(p).is_ok()
        {
            // Its ice dulled a step: it cracks (four steps in its last seconds).
            fl.cracks += 1;
            if near {
                let s = seed(&mut st.played);
                let going = (fl.cracks as f32 / 4.0).min(1.0);
                play.push((
                    fl.at,
                    crack_sound(fs, s, fl.radius, going, &mut rec),
                    0.0,
                    "ice.crack",
                ));
            }
        }
        fl.next_sing -= dt;
        if fl.next_sing <= 0.0 {
            fl.next_sing = rng.range(SING_S.0, SING_S.1);
            if near && now - st.last_sing > SING_GAP_S && fl.at.distance(ears) < REACH_M * 0.7 {
                st.last_sing = now;
                let s = seed(&mut st.played);
                play.push((
                    fl.at,
                    sing_sound(fs, s, fl.radius, &mut rec),
                    -2.0,
                    "ice.sing",
                ));
            }
        }
    }
    for e in gone {
        st.floes.remove(&e);
    }

    for (at, f, gain_db, cue) in play {
        let r = st
            .floes
            .values()
            .find(|fl| fl.at == at)
            .map_or(2.0, |fl| fl.radius);
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(at + DVec3::Y * 0.1)
                .range(2.0 + r * 0.5, REACH_M as f32)
                .gain_db(gain_db)
                .reverb(0.25),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: cue.into(),
                loudness: 0.3,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    #[test]
    fn every_floe_sound_is_heard_ends_and_none_clip() {
        let mut recordings = Recordings::default();
        let mut rec = Rec {
            recordings: &mut recordings,
            wait: false,
            rng: Noise::new(3),
        };
        let fs = 48_000.0;
        for radius in [1.2, 6.0] {
            for (what, mut f) in [
                ("freeze", freeze_sound(fs, 5, radius, &mut rec)),
                ("sing", sing_sound(fs, 6, radius, &mut rec)),
                ("crack", crack_sound(fs, 7, radius, 1.0, &mut rec)),
                ("break", break_sound(fs, 8, radius, &mut rec)),
            ] {
                let mut buf = vec![0.0f32; 48_000 * 4];
                let n = f.fill(&mut buf);
                let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
                assert!(n > 0 && n < buf.len(), "{what} {radius} ends");
                assert!(peak > 0.01 && peak < 1.0, "{what} {radius} peak {peak}");
            }
        }
    }
}
