//! Traps laid and taken up, decoys wound, and bodies caught by the leg or caged, heard from
//! Animation's trap clips (`anim::traps`):
//!
//! * **A trap laid** (`set_device`, [`SET_DEVICE_S`]): a stride in and the clothes, the trap's
//!   chain clinking in the fists, a knee down, the iron set on the ground at
//!   [`DEVICE_DOWN_AT`] with its chain slithering after it, the springs pressed flat with both
//!   palms twice (the spring groaning, a grunt each time) and the catch clicking home at
//!   [`DEVICE_ARMED_AT`], then up and back.
//! * **A trap taken up** (`take_device`, [`TAKE_DEVICE_S`]): the stride and kneel, the shut
//!   jaws lifted with a clank at [`DEVICE_TAKEN_AT`], the chain swinging as it is carried up,
//!   and hung at the hip with a soft thump and a last clink at [`DEVICE_STOWED_AT`].
//! * **A decoy wound** (`wind_decoy`, [`WIND_DECOY_S`]): the brass walker set down on its
//!   wheels at [`DECOY_DOWN_AT`], four turns of its key ([`WIND_TURNS`]), each a run of
//!   pawl clicks that come a little higher as the spring tightens, and the catch let go at
//!   [`DECOY_LET_GO_AT`].
//! * **Wrenching at a trap** (`wrench`, `wrench_free`): the heave at [`WRENCH_AT`], the chain
//!   snatched taut against its stake, the jaws grinding on the boot, a strained grunt and a
//!   hiss of pain; when the foot comes out the jaws scrape off and clatter back, there is a
//!   gasp, and the boots stagger.
//! * **Caught by the leg** (param `caught_leg`): while held, every [`CAUGHT_S`] the chain
//!   rattles as the leg is hauled at, the jaws grate as they are pried at, and a pained breath
//!   or whimper. The nearest [`MOST_HELD`].
//! * **Caged** (param `caged`): every [`CAGED_S`] the bars shaken in a burst of iron rattles
//!   and the door's latch knocking, then a slump back and a sigh. The nearest [`MOST_HELD`].
//!
//! The trap's own works when it is set (`device_set` in [`crate::tinker`]) are the clip's here
//! when the clip is played: whichever is heard first, the other leaves them out.

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::singing::Throat;
use crate::speech::{Looks, look_of};
use crate::tinker::{click, iron, spring};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Animation's trap clips (s) and their events (`build/humanoid/traps.rs`).
pub const SET_DEVICE_S: f32 = 3.6;
pub const DEVICE_DOWN_AT: f32 = 1.3;
pub const DEVICE_ARMED_AT: f32 = 2.05;
pub const TAKE_DEVICE_S: f32 = 3.4;
pub const DEVICE_TAKEN_AT: f32 = 1.3;
pub const DEVICE_STOWED_AT: f32 = 2.95;
pub const WIND_DECOY_S: f32 = 4.6;
pub const DECOY_DOWN_AT: f32 = 1.2;
pub const WIND_TURNS: [f32; 4] = [1.75, 2.1, 2.45, 2.8];
pub const DECOY_LET_GO_AT: f32 = 3.05;
pub const WRENCH_S: f32 = 1.0;
pub const WRENCH_FREE_S: f32 = 1.6;
pub const WRENCH_AT: f32 = 0.45;
pub const CAUGHT_S: f64 = 3.2;
pub const CAGED_S: f64 = 4.0;
/// How far ahead the device lies, m.
const DEVICE_AHEAD: f64 = 0.92;
/// Heard within this, m.
pub const SNARED_M: f32 = 30.0;
/// The nearest this many caught and caged bodies are heard struggling.
pub const MOST_HELD: usize = 3;
/// A trap set (or a decoy wound) by the same hands this close to the clip is the clip's (s).
pub(crate) const SAME_SET_S: f64 = 4.6;

/// What is heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Snared {
    /// Laying a trap; `works`: the springs and the catch with it (not already heard).
    Set {
        works: bool,
    },
    Take,
    /// Winding a decoy; `works`: its key's turns (not already heard).
    Wind {
        works: bool,
    },
    Wrench {
        free: bool,
    },
    Caught,
    Caged,
}

impl Snared {
    pub fn cue(self) -> &'static str {
        match self {
            Snared::Set { .. } => "trap.lay",
            Snared::Take => "trap.take_up",
            Snared::Wind { .. } => "decoy.wind",
            Snared::Wrench { free: false } => "trap.wrench",
            Snared::Wrench { free: true } => "trap.wrench_free",
            Snared::Caught => "trap.caught",
            Snared::Caged => "cage.shaken",
        }
    }
}

/// Recorded chains, body falls, gate bars and sheets (`assets/audio/trapping.json`): the
/// traps here, the carried body's landing (`shouldered.rs`) and the storm's sheets
/// (`battening.rs`).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/trapping.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/trapping.json: {e}");
                Vec::new()
            })
    })
}

/// A recorded chain (`species`, at `rms`, at most `len` s), else `n` made clinks.
#[allow(clippy::too_many_arguments)]
fn rattle(
    f: &mut Foley,
    rec: &mut Rec,
    rng: &mut Noise,
    species: &str,
    at: f32,
    len: f32,
    n: usize,
    amp: f32,
    rms: f32,
) {
    if !rec.take(f, species, at, rms, len) {
        chain(f, rng, at, len, n, amp);
    }
}

/// A chain link knocking another.
fn clink(f: &mut Foley, rng: &mut Noise, at: f32, amp: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.0004,
        amp,
        modes(
            fs,
            rng.range(1_900.0, 3_200.0),
            &[(1.0, 0.05, 1.0), (2.3, 0.03, 0.5), (4.2, 0.015, 0.3)],
        ),
    );
}

/// A chain shaken or dragged: `n` clinks over `len` s.
fn chain(f: &mut Foley, rng: &mut Noise, at: f32, len: f32, n: usize, amp: f32) {
    for _ in 0..n {
        let t = at + rng.range(0.0, len);
        let a = amp * rng.range(0.5, 1.0);
        clink(f, rng, t, a);
    }
}

/// Iron jaws grinding on leather and bone, or on each other.
fn grind(f: &mut Foley, rng: &mut Noise, at: f32, len: f32, amp: f32) {
    let fs = f.fs;
    let b = f.burst(
        at,
        len,
        Biquad::bandpass(fs, rng.range(1_400.0, 2_000.0), 1.4),
        amp,
        0.2,
    );
    b.grains = 0.7;
    b.wobble = 0.4;
    let rate = rng.range(35.0, 60.0);
    f.squeal(
        at + 0.05,
        (len * rate) as u32,
        rate,
        amp * 0.5,
        modes(
            fs,
            rng.range(650.0, 900.0),
            &[(1.0, 0.04, 1.0), (2.6, 0.03, 0.5)],
        ),
    );
}

/// Grit under a boot.
fn grit(f: &mut Foley, rec: &mut Rec, at: f32, amp: f32) {
    if !rec.take(f, "grit", at, amp, 0.3) {
        let fs = f.fs;
        let b = f.burst(
            at,
            0.14,
            Biquad::bandpass(fs, 1_500.0, 0.7),
            amp * 2.0,
            0.01,
        );
        b.grains = 0.8;
    }
}

/// A knee down on the ground.
fn kneel(f: &mut Foley, rec: &mut Rec, rng: &mut Noise, at: f32) {
    if !rec.take(f, "kneel", at - 0.05, 0.014, 0.6) {
        let fs = f.fs;
        f.strike(
            at,
            0.005,
            0.08,
            modes(
                fs,
                rng.range(110.0, 150.0),
                &[(1.0, 0.05, 1.0), (2.4, 0.03, 0.4)],
            ),
        );
    }
}

/// One of the sounds above; `look` is the body's (pitch, breath) where it has one.
pub(crate) fn snared_sound(
    fs: f32,
    what: Snared,
    seed: u64,
    look: Option<(f32, f32)>,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x534e_4152),
    };
    let (throat, high) = Throat::of_look(seed, look);
    let base = if high {
        rng.range(210.0, 250.0)
    } else {
        rng.range(105.0, 130.0)
    };
    // A short voiced grunt or breath.
    let grunt = |m: &mut MomentSound, at: f32, len: f32, loud: f32, vowel: &'static str| {
        m.voice(
            throat,
            base * 1.15,
            Some(base),
            vowel,
            loud,
            at,
            0.03,
            at + len,
            0.08,
            0.5,
        );
    };
    let len = match what {
        Snared::Set { works } => {
            rec.take(&mut m.foley, "cloth", 0.05, 0.01, 0.4);
            grit(&mut m.foley, &mut rec, 0.3, 0.012);
            rattle(
                &mut m.foley,
                &mut rec,
                &mut rng,
                "chain_rattle",
                0.0,
                1.1,
                7,
                0.012,
                0.005,
            );
            rec.take(&mut m.foley, "cloth", 0.6, 0.012, 0.4);
            kneel(&mut m.foley, &mut rec, &mut rng, 0.75);
            // The iron down on the ground, the chain slithering after it.
            iron(&mut m.foley, &mut rng, DEVICE_DOWN_AT, 0.07);
            let b = m.foley.burst(
                DEVICE_DOWN_AT,
                0.08,
                Biquad::lowpass(fs, 700.0, 0.7),
                0.05,
                0.003,
            );
            b.grains = 0.3;
            rattle(
                &mut m.foley,
                &mut rec,
                &mut rng,
                "chain_rattle",
                DEVICE_DOWN_AT + 0.05,
                0.35,
                6,
                0.016,
                0.01,
            );
            if works {
                // Both palms on the springs, twice: the spring groans down, a grunt each time.
                for (k, at) in [1.5f32, 1.82].into_iter().enumerate() {
                    spring(&mut m.foley, &mut rng, at, 0.22, 0.03 + 0.008 * k as f32);
                    grunt(&mut m, at, 0.18, 0.3, "mm");
                }
                click(&mut m.foley, &mut rng, DEVICE_ARMED_AT, 0.12);
                iron(&mut m.foley, &mut rng, DEVICE_ARMED_AT + 0.02, 0.015);
            }
            // Up and back.
            rec.take(&mut m.foley, "cloth", 2.55, 0.012, 0.4);
            m.foley
                .burst(2.7, 0.4, Biquad::bandpass(fs, 900.0, 0.6), 0.015, 0.15);
            grit(&mut m.foley, &mut rec, 3.15, 0.01);
            SET_DEVICE_S + 0.3
        }
        Snared::Take => {
            rec.take(&mut m.foley, "cloth", 0.05, 0.01, 0.4);
            grit(&mut m.foley, &mut rec, 0.3, 0.012);
            kneel(&mut m.foley, &mut rec, &mut rng, 0.75);
            // The shut jaws lifted, the chain swinging as it is carried up to the belly.
            iron(&mut m.foley, &mut rng, DEVICE_TAKEN_AT, 0.04);
            iron(&mut m.foley, &mut rng, DEVICE_TAKEN_AT + 0.006, 0.025);
            chain(
                &mut m.foley,
                &mut rng,
                DEVICE_TAKEN_AT + 0.05,
                0.3,
                6,
                0.018,
            );
            rattle(
                &mut m.foley,
                &mut rec,
                &mut rng,
                "chain_rattle",
                1.8,
                0.9,
                6,
                0.01,
                0.005,
            );
            rec.take(&mut m.foley, "cloth", 1.9, 0.012, 0.4);
            // Hung at the hip: a soft thump on the leather, a last clink.
            let b = m.foley.burst(
                DEVICE_STOWED_AT,
                0.09,
                Biquad::lowpass(fs, 500.0, 0.7),
                0.05,
                0.004,
            );
            b.grains = 0.2;
            clink(&mut m.foley, &mut rng, DEVICE_STOWED_AT + 0.06, 0.012);
            clink(&mut m.foley, &mut rng, DEVICE_STOWED_AT + 0.19, 0.006);
            TAKE_DEVICE_S + 0.3
        }
        Snared::Wind { works } => {
            rec.take(&mut m.foley, "cloth", 0.05, 0.01, 0.4);
            grit(&mut m.foley, &mut rec, 0.3, 0.01);
            kneel(&mut m.foley, &mut rec, &mut rng, 0.7);
            // The brass walker on its wheels: a little knock and the wheels ticking round.
            m.foley.strike(
                DECOY_DOWN_AT,
                0.0008,
                0.04,
                modes(
                    fs,
                    rng.range(900.0, 1_200.0),
                    &[(1.0, 0.12, 1.0), (2.7, 0.07, 0.5), (5.1, 0.04, 0.3)],
                ),
            );
            for k in 0..3 {
                click(
                    &mut m.foley,
                    &mut rng,
                    DECOY_DOWN_AT + 0.05 + 0.04 * k as f32,
                    0.02,
                );
            }
            if works {
                // Each turn: the pawl ticking over, higher as the spring tightens.
                for (k, turn) in WIND_TURNS.into_iter().enumerate() {
                    let n = 5 + k / 2;
                    let hz = 2_700.0 + 220.0 * k as f32;
                    for j in 0..n {
                        let t = turn - 0.28 + j as f32 * (0.28 / n as f32);
                        m.foley.strike(
                            t,
                            0.0003,
                            0.05 + 0.006 * k as f32,
                            modes(
                                fs,
                                hz * rng.range(0.97, 1.03),
                                &[(1.0, 0.012, 1.0), (1.8, 0.008, 0.5)],
                            ),
                        );
                    }
                }
                // Let go: the catch.
                click(&mut m.foley, &mut rng, DECOY_LET_GO_AT, 0.09);
            }
            rec.take(&mut m.foley, "cloth", 3.4, 0.012, 0.4);
            grit(&mut m.foley, &mut rec, 4.1, 0.01);
            WIND_DECOY_S + 0.2
        }
        Snared::Wrench { free } => {
            let at = WRENCH_AT;
            rec.take(&mut m.foley, "cloth", at - 0.2, 0.014, 0.4);
            // The heave: a strained grunt.
            if !rec.take(&mut m.foley, "effort", at - 0.15, 0.022, 0.5) {
                grunt(&mut m, at - 0.15, 0.35, 0.5, "uh");
            }
            // The chain snatched taut against its stake, the jaws grinding on the boot.
            iron(&mut m.foley, &mut rng, at, 0.06);
            rattle(
                &mut m.foley,
                &mut rec,
                &mut rng,
                "chain_jerk",
                at - 0.03,
                0.45,
                8,
                0.03,
                0.03,
            );
            grind(&mut m.foley, &mut rng, at + 0.02, 0.3, 0.02);
            grit(&mut m.foley, &mut rec, at + 0.05, 0.014);
            if free {
                // The foot out: the jaws scrape off and clatter back, a gasp, a stagger.
                grind(&mut m.foley, &mut rng, at + 0.3, 0.12, 0.03);
                iron(&mut m.foley, &mut rng, at + 0.45, 0.05);
                rattle(
                    &mut m.foley,
                    &mut rec,
                    &mut rng,
                    "chain_rattle",
                    at + 0.46,
                    0.45,
                    7,
                    0.016,
                    0.012,
                );
                if !rec.take(&mut m.foley, "gasp", at + 0.5, 0.02, 0.6) {
                    grunt(&mut m, at + 0.5, 0.25, 0.35, "ah");
                }
                for t in [0.85, 1.15, 1.45] {
                    grit(&mut m.foley, &mut rec, t, 0.014);
                }
                WRENCH_FREE_S + 0.5
            } else {
                // A hiss of pain, the chain falling slack.
                let b = m.foley.burst(
                    at + 0.4,
                    0.35,
                    Biquad::highpass(fs, 2_500.0, 0.7),
                    0.012,
                    0.1,
                );
                b.grains = 0.05;
                chain(&mut m.foley, &mut rng, at + 0.25, 0.3, 4, 0.01);
                WRENCH_S + 0.4
            }
        }
        Snared::Caught => {
            // Hauling at the thigh: the chain rattles twice; prying at the jaws: they grate.
            for at in [0.35f32, 0.95] {
                rattle(
                    &mut m.foley,
                    &mut rec,
                    &mut rng,
                    "chain_rattle",
                    at,
                    0.35,
                    6,
                    0.045,
                    0.02,
                );
                rec.take(&mut m.foley, "cloth", at - 0.05, 0.01, 0.35);
                if rng.chance(0.6) {
                    grunt(&mut m, at - 0.08, 0.22, 0.3, "uh");
                }
            }
            grind(&mut m.foley, &mut rng, 1.7, 0.5, 0.035);
            iron(&mut m.foley, &mut rng, 2.25, 0.04);
            // A pained breath, or a whimper.
            if rng.chance(0.5) {
                m.voice(
                    throat,
                    base * 1.6,
                    Some(base * 1.25),
                    "mm",
                    0.4,
                    2.5,
                    0.08,
                    3.0,
                    0.15,
                    0.5,
                );
            } else {
                m.foley
                    .burst(2.5, 0.5, Biquad::bandpass(fs, 1_100.0, 0.6), 0.016, 0.15);
            }
            CAUGHT_S as f32
        }
        Snared::Caged => {
            // Both fists on the bars, shaking them: iron rattling, the latch knocking.
            let shakes = 5 + (rng.next_u32() % 3) as usize;
            let recorded = rec.take(&mut m.foley, "bars_rattle", 0.3, 0.03, 1.2);
            for k in 0..if recorded { 0 } else { shakes } {
                let t = 0.3 + k as f32 * rng.range(0.13, 0.18);
                let force = rng.range(0.06, 0.1);
                iron(&mut m.foley, &mut rng, t, force);
                clink(&mut m.foley, &mut rng, t + 0.015, 0.045);
                if k % 2 == 0 {
                    click(&mut m.foley, &mut rng, t + 0.03, 0.1);
                }
            }
            if rng.chance(0.5) {
                grunt(&mut m, 0.3, 0.6, 0.35, "uh");
            }
            // Slumping back: the clothes, a sigh.
            rec.take(&mut m.foley, "cloth", 2.0, 0.012, 0.4);
            m.foley
                .burst(2.2, 0.8, Biquad::bandpass(fs, 800.0, 0.6), 0.02, 0.25);
            CAGED_S as f32
        }
    };
    m.len = len;
    m.foley.last(len);
    m
}

/// Clips heard, and bodies held.
#[derive(Resource, Default)]
pub struct Snaring {
    /// Hands that began laying a trap (`false`) or winding a decoy (`true`), and when.
    pub(crate) laying: HashMap<Entity, (f64, bool)>,
    /// Caught (`false`) or caged (`true`) bodies: when their next struggle is due.
    next: HashMap<(Entity, bool), f64>,
    played: u64,
}

/// Traps laid, taken and wrenched at, decoys wound, bodies caught and caged, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn snared_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    bodies: Query<(Entity, &GlobalTransform, Option<&AnimationParams>)>,
    tinkering: Res<crate::tinker::Tinkering>,
    looks: Looks,
    mut state: ResMut<Snaring>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    st.laying.retain(|_, (t, _)| now - *t < SAME_SET_S);
    let ahead = |t: &GlobalTransform, out: f64| {
        let mut a = t.forward().as_dvec3();
        a.y = 0.0;
        t.translation() + a.normalize_or_zero() * out + DVec3::Y * 0.3
    };
    let mut moments: Vec<(Entity, Snared, DVec3)> = Vec::new();
    for t in triggers.read() {
        let Ok((e, at, _)) = bodies.get(t.entity) else {
            continue;
        };
        let what = match t.name.as_str() {
            "set_device" | "wind_decoy" => {
                let decoy = t.name == "wind_decoy";
                let works = !tinkering.set_by(e, decoy, now);
                if settings.trapping && audio.is_running() {
                    st.laying.insert(e, (now, decoy));
                }
                if decoy {
                    Snared::Wind { works }
                } else {
                    Snared::Set { works }
                }
            }
            "take_device" => Snared::Take,
            "wrench" => {
                // The caught loop's own struggle waits until the wrench is over.
                if let Some(next) = st.next.get_mut(&(e, false)) {
                    *next = next.max(now + f64::from(WRENCH_S) + 1.0);
                }
                Snared::Wrench { free: false }
            }
            "wrench_free" => {
                st.next.remove(&(e, false));
                Snared::Wrench { free: true }
            }
            _ => continue,
        };
        moments.push((e, what, ahead(at, DEVICE_AHEAD * 0.6)));
    }
    let ears = audio.listener_position();
    // Bodies held: the nearest few of each.
    let mut held: [Vec<(f64, Entity, DVec3)>; 2] = Default::default();
    for (e, t, p) in &bodies {
        let Some(p) = p else {
            continue;
        };
        for (k, param) in ["caught_leg", "caged"].into_iter().enumerate() {
            if p.get(param) > 0.5 {
                let at = t.translation() + DVec3::Y * if k == 0 { 0.3 } else { 0.6 };
                held[k].push((at.distance(ears), e, at));
            }
        }
    }
    let mut on: Vec<(Entity, bool)> = Vec::new();
    for (k, list) in held.iter_mut().enumerate() {
        list.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        list.truncate(MOST_HELD);
        let caged = k == 1;
        let every = if caged { CAGED_S } else { CAUGHT_S };
        for &(_, e, at) in list.iter() {
            let key = (e, caged);
            on.push(key);
            // The first struggle a moment after being caught (the snap is the trap's own).
            let next = st.next.entry(key).or_insert(now + 1.2);
            if now >= *next {
                *next += every;
                if *next < now {
                    *next = now + every;
                }
                let what = if caged { Snared::Caged } else { Snared::Caught };
                moments.push((e, what, at));
            }
        }
    }
    st.next.retain(|k, _| on.contains(k));
    if !audio.is_running() || !settings.trapping {
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (e, what, p) in moments {
        if p.distance(ears) > f64::from(SNARED_M) {
            continue;
        }
        st.played += 1;
        let seed = 0x534e_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let m = snared_sound(fs, what, seed, look_of(&looks, e), &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(m),
            PlayOptions::at(p)
                .range(1.0, SNARED_M)
                .gain_db(10.0)
                .reverb(0.2)
                .follow(e),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: what.cue().into(),
                loudness: 0.1,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    #[test]
    fn every_snared_sound_is_heard_ends_and_none_clip() {
        let mut rec = Recordings::default();
        for what in [
            Snared::Set { works: true },
            Snared::Set { works: false },
            Snared::Take,
            Snared::Wind { works: true },
            Snared::Wind { works: false },
            Snared::Wrench { free: false },
            Snared::Wrench { free: true },
            Snared::Caught,
            Snared::Caged,
        ] {
            for seed in [3, 8, 21] {
                let mut m = snared_sound(FS, what, seed, None, &mut rec, false);
                let mut buf = vec![0.0f32; (6.0 * FS) as usize];
                let n = m.fill(&mut buf);
                assert!(n < buf.len(), "{what:?} never ends");
                let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
                assert!(peak > 0.003 && peak < 0.99, "{what:?} {peak}");
            }
        }
    }

    #[test]
    fn the_timings_match_the_clips() {
        const { assert!(DEVICE_DOWN_AT < DEVICE_ARMED_AT && DEVICE_ARMED_AT < SET_DEVICE_S) };
        const { assert!(DEVICE_TAKEN_AT < DEVICE_STOWED_AT && DEVICE_STOWED_AT < TAKE_DEVICE_S) };
        const { assert!(DECOY_DOWN_AT < WIND_TURNS[0] && WIND_TURNS[3] < DECOY_LET_GO_AT) };
        const { assert!(WRENCH_AT < WRENCH_S) };
    }
}
