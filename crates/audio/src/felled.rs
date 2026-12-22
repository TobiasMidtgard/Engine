//! A tree coming down (Foliage's felling): from the last chop to the crash.
//!
//! * **It goes** (a tree just felled: a new `Combustible` body with its own `NoiseEvent`, as
//!   `engine_foliage::felling::fell_tree` writes it): the hinge of wood left at the cut tears,
//!   fibres popping faster and faster as the trunk leans, with a long groan of the wood
//!   bending; as the lean grows the hinge gives and the crown starts to rush through the air,
//!   its leaves hissing louder and higher the faster it swings. Heard from the tree itself,
//!   followed each frame by how far it leans (its rotation).
//! * **It lands** (its landing: an impulse from it with no energy and the noise beside it, the
//!   game's `GroundContact`s along it): the crown crashes in a storm of snapping twigs and
//!   branches and thrashing leaves, the trunk hits with a deep thud and bounces once, and the
//!   leaves and twigs settle after. A dead or burnt tree (dry, `moisture` under
//!   [`DRY_MOISTURE`]) cracks harder and has few leaves to thrash.
//!
//! The landing impulse is not also heard as an explosion (`systems.rs`).

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::{BurnState, Combustible, GroundContact, NoiseEvent, WorldImpulse};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise, Resonator};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, VoiceId};

/// Wood drier than this is a dead or burnt tree's.
pub const DRY_MOISTURE: f32 = 0.3;
/// A tree heard coming down within this, m.
pub const FALL_M: f32 = 350.0;

/// Recorded takes (`assets/audio/falls.json`): `tree_crash` and `tree_crash_dry` (a tree
/// landing, green or dead), `tree_creak` (the trunk cracking and groaning as it goes),
/// `wood_crack`, `branch_snap`, `rubble_collapse` (`collapsing.rs`) and `earth_thud`
/// (`mighty.rs`).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/falls.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/falls.json: {e}");
                Vec::new()
            })
    })
}

/// The trunk cracking and groaning as a tree starts to go, recorded: `None` where there is
/// no take (the fall's own synthesised hinge carries it).
pub(crate) fn creak_sound(
    fs: f32,
    seed: u64,
    size: f32,
    recordings: &mut Recordings,
    wait: bool,
) -> Option<Foley> {
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4352_454b));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed | 1),
    };
    let rms = 0.03 * (0.5 + 0.5 * size.min(2.0));
    rec.take(&mut f, "tree_creak", 0.0, rms, 3.2).then_some(f)
}

/// A tree's size from the noise of its felling (Foliage: `30 + 40 × size` m).
pub fn size_from_felling(radius: f32) -> Option<f32> {
    let s = (radius - 30.0) / 40.0;
    (0.02..=4.0).contains(&s).then_some(s)
}

/// A tree's size from its landing impulse (Foliage: `3 + 5 × size` m/s).
fn size_from_landing(strength: f32) -> f32 {
    ((strength - 3.0) / 5.0).max(0.02)
}

/// About how long the trunk above the cut is, m, for a tree of `size`.
fn length_of(size: f32) -> f32 {
    3.0 + 16.0 * size
}

/// A tree's landing: an impulse from it with no energy, and its noise beside it (Foliage:
/// radius `60 + 120 × size`).
pub(crate) fn is_tree_landing(i: &WorldImpulse, noises: &[NoiseEvent]) -> bool {
    if i.energy_j > 0.0 || i.heat_c > 0.0 || i.source.is_none() || i.strength < 3.0 {
        return false;
    }
    let size = size_from_landing(i.strength);
    let radius = 60.0 + 120.0 * size;
    noises
        .iter()
        .any(|n| n.source == i.source && (n.radius - radius).abs() < 0.05)
}

/// The tree going over: the hinge tearing and groaning, then the crown rushing down. Live
/// (`tilt` from upright and `omega`, its swing, in radians and radians per second).
pub struct FallSound {
    fs: f32,
    rng: Noise,
    length: f32,
    size: f32,
    dry: bool,
    tilt: f32,
    omega: f32,
    s_tilt: f32,
    s_omega: f32,
    /// How loud the synthesised hinge is (lower under a recorded creak).
    hinge: f32,
    // The hinge's fibres popping.
    pop_in: u32,
    pop_env: f32,
    pop_decay: f32,
    pop_band: Biquad,
    snap: [Resonator; 2],
    // The groan of the bending wood: stick-slip pulses into its body.
    groan_phase: f32,
    groan: [Resonator; 3],
    // The crown in the air.
    leaves: Biquad,
    leaf_grain: Biquad,
    whoosh: Biquad,
    retune_in: u32,
}

impl FallSound {
    pub fn new(fs: f32, seed: u64, size: f32, dry: bool) -> Self {
        let mut rng = Noise::new(seed ^ 0x4645_4c4c);
        let body = 170.0 / size.max(0.2).powf(0.3) * rng.range(0.9, 1.1);
        Self {
            fs,
            length: length_of(size),
            size,
            dry,
            tilt: 0.0,
            omega: 0.0,
            s_tilt: 0.0,
            s_omega: 0.0,
            hinge: 1.0,
            pop_in: (fs * 0.05) as u32,
            pop_env: 0.0,
            pop_decay: 0.0,
            pop_band: Biquad::bandpass(fs, 2_000.0, 1.0),
            snap: [
                Resonator::new(fs, body * 2.1, 0.05),
                Resonator::new(fs, body * 3.7, 0.03),
            ],
            groan_phase: 0.0,
            groan: [
                Resonator::new(fs, body, 0.12),
                Resonator::new(fs, body * 2.3, 0.08),
                Resonator::new(fs, body * 4.1, 0.05),
            ],
            leaves: Biquad::bandpass(fs, 1_500.0, 0.6),
            leaf_grain: Biquad::lowpass(fs, 30.0, 0.7),
            whoosh: Biquad::lowpass(fs, 300.0, 0.7),
            retune_in: 0,
            rng,
        }
    }

    /// The crown's speed through the air, m/s.
    fn tip_speed(&self) -> f32 {
        self.s_omega * self.length * 0.8
    }
}

impl crate::Sound for FallSound {
    fn set_param(&mut self, name: &str, value: f32) {
        match name {
            "tilt" => self.tilt = value.clamp(0.0, 2.0),
            "omega" => self.omega = value.clamp(0.0, 20.0),
            "hinge" => self.hinge = value.clamp(0.0, 1.0),
            _ => {}
        }
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        let k = 1.0 - (-1.0 / (0.08 * fs)).exp();
        let loud = 0.5 + 0.5 * self.size.min(2.0);
        for o in out.iter_mut() {
            self.s_tilt += k * (self.tilt - self.s_tilt);
            self.s_omega += k * (self.omega - self.s_omega);
            if self.retune_in == 0 {
                let v = self.tip_speed();
                self.leaves
                    .retune(Biquad::bandpass(fs, 1_200.0 + 110.0 * v, 0.6));
                self.whoosh
                    .retune(Biquad::lowpass(fs, 200.0 + 18.0 * v, 0.7));
                self.retune_in = 256;
            }
            self.retune_in -= 1;
            // How much of the hinge still holds.
            let hold = (1.0 - self.s_tilt / 0.75).clamp(0.0, 1.0) * self.hinge;
            let mut y = 0.0;
            // Fibres popping, faster as it leans.
            if self.pop_in == 0 {
                let rate = (3.0 + 45.0 * self.s_omega) * hold.sqrt();
                let gap = self.rng.exp_interval(rate.max(0.5));
                self.pop_in = (gap * fs).max(1.0) as u32;
                if hold > 0.0 {
                    let big = self.rng.chance(if self.dry { 0.35 } else { 0.18 });
                    let a = self.rng.range(0.15, 0.5) * hold.powf(0.3) * loud;
                    self.pop_env = if big { a * 1.8 } else { a };
                    self.pop_decay =
                        (-1.0 / (self.rng.range(0.003, if big { 0.02 } else { 0.008 }) * fs)).exp();
                    let hz = self.rng.range(900.0, 3_500.0);
                    self.pop_band.retune(Biquad::bandpass(fs, hz, 1.1));
                    if big {
                        let f = self.pop_env * 0.6;
                        y += self.snap[0].process(f) + self.snap[1].process(f * 0.6);
                    }
                }
            }
            self.pop_in -= 1;
            if self.pop_env > 1e-4 {
                y += self.pop_band.process(self.rng.white()) * self.pop_env;
                self.pop_env *= self.pop_decay;
            }
            y += self.snap[0].process(0.0) + self.snap[1].process(0.0);
            // The groan: slipping faster as it leans, until the hinge gives.
            let groan_hz = 14.0 + 60.0 * self.s_omega;
            self.groan_phase += groan_hz * (1.0 + 0.3 * self.rng.white()) / fs;
            let mut push = 0.0;
            if self.groan_phase >= 1.0 {
                self.groan_phase -= 1.0;
                push = 0.35 * hold * (self.s_omega / 0.25).min(1.0) * loud;
            }
            let g = &mut self.groan;
            y += g[0].process(push) + 0.6 * g[1].process(push) + 0.35 * g[2].process(push);
            // The crown rushing down.
            let v = self.tip_speed();
            let rush = ((v / 14.0).powi(2)).min(2.0) * loud;
            if rush > 1e-4 {
                let grain = self.leaf_grain.process(self.rng.white() * 4.0);
                let leafy = if self.dry { 0.25 } else { 1.0 };
                y += self.leaves.process(self.rng.white())
                    * rush
                    * 0.5
                    * leafy
                    * (0.6 + grain.abs()).min(1.6);
                y += self.whoosh.process(self.rng.white()) * rush * 0.9;
            }
            *o = y;
        }
        out.len()
    }
}

/// A twig or branch snapping: a dry crack and the wood's short ring.
fn crack(f: &mut Foley, rng: &mut Noise, at: f32, amp: f32, low: bool) {
    let fs = f.fs;
    let b = f.burst(
        at,
        rng.range(0.006, if low { 0.04 } else { 0.015 }),
        Biquad::bandpass(fs, rng.range(1_200.0, 4_000.0), 0.9),
        amp,
        0.04,
    );
    b.grains = 0.35;
    if low {
        f.strike(
            at,
            0.002,
            amp * 0.8,
            modes(
                fs,
                rng.range(150.0, 420.0),
                &[(1.0, 0.07, 1.0), (2.4, 0.04, 0.5)],
            ),
        );
    }
}

/// The landing: the crown crashing, the trunk's thud and bounce, the settling.
pub(crate) fn crash_sound(
    fs: f32,
    seed: u64,
    size: f32,
    tip_mps: f32,
    dry: bool,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4352_4153));
    let mut rng = Noise::new(seed | 1);
    let k = size.clamp(0.1, 3.0);
    let g = k.sqrt() * (tip_mps / 20.0).clamp(0.4, 1.5);
    // A real tree landing, with the synthesis under it for weight and the settling.
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5245_4320),
    };
    let crash = if dry { "tree_crash_dry" } else { "tree_crash" };
    if rec.take(&mut f, crash, 0.0, 0.09 * g, 3.5) {
        f.synth = 0.45;
        for at in [rng.range(0.7, 1.1), rng.range(1.3, 2.0)] {
            rec.take(&mut f, "branch_snap", at, 0.025 * g, 0.7);
        }
    }
    let leafy = if dry { 0.2 } else { 1.0 };
    // The crown: twigs and branches snapping all at once, leaves thrashing.
    let twigs = 25 + (k * 30.0) as u32;
    for _ in 0..twigs {
        let at = rng.range(0.0, 0.35) * rng.range(0.3, 1.0);
        let a = rng.range(0.03, 0.12) * g;
        crack(&mut f, &mut rng, at, a, false);
    }
    let branches = 3 + (k * 5.0) as u32 + if dry { 4 } else { 0 };
    for _ in 0..branches {
        let at = rng.range(0.0, 0.5);
        let a = rng.range(0.15, 0.35) * g;
        crack(&mut f, &mut rng, at, a, true);
    }
    let b = f.burst(
        0.0,
        0.9,
        Biquad::bandpass(fs, 2_400.0, 0.5),
        0.35 * g * leafy,
        0.04,
    );
    b.grains = 0.45;
    b.glide = Some((3_200.0, 1_800.0, 0.5));
    let b = f.burst(0.0, 0.5, Biquad::lowpass(fs, 600.0, 0.7), 0.25 * g, 0.05);
    b.grains = 0.4;
    // The trunk: a deep thud into the ground, a bounce, and the ground shaken.
    let hz = 62.0 / k.powf(0.3);
    let trunk = [(1.0, 0.3, 1.0), (2.1, 0.18, 0.5), (3.4, 0.1, 0.3)];
    f.strike(0.03, 0.012, 1.5 * g, modes(fs, hz, &trunk));
    let bounce = rng.range(0.22, 0.32);
    f.strike(0.03 + bounce, 0.01, 0.5 * g, modes(fs, hz * 1.05, &trunk));
    f.burst(0.03, 0.6, Biquad::lowpass(fs, 110.0, 0.7), 0.3 * g, 0.05);
    // Settling: leaves still rustling, a few twigs giving, a last shake.
    let b = f.burst(
        0.4,
        1.6,
        Biquad::bandpass(fs, 3_000.0, 0.7),
        0.07 * g * leafy,
        0.15,
    );
    b.grains = 0.75;
    for _ in 0..(4 + (k * 4.0) as u32) {
        let at = rng.range(0.5, 2.2);
        let a = rng.range(0.02, 0.07) * g;
        let low = rng.chance(0.2);
        crack(&mut f, &mut rng, at, a, low);
    }
    f.last(2.6);
    f
}

struct Falling {
    voice: VoiceId,
    tilt: f32,
    omega: f32,
    still_s: f32,
    size: f32,
    dry: bool,
}

/// Trees heard coming down.
#[derive(Resource, Default)]
pub struct Felled {
    falling: HashMap<Entity, Falling>,
    played: u64,
}

/// Where a tree's sound comes from: up its trunk from the cut.
fn crown_of(t: &Transform, size: f32) -> DVec3 {
    t.translation + (t.rotation * Vec3::Y * length_of(size) * 0.55).as_dvec3()
}

/// How far a body leans from upright, radians.
fn tilt_of(t: &Transform) -> f32 {
    (t.rotation * Vec3::Y).dot(Vec3::Y).clamp(-1.0, 1.0).acos()
}

/// Trees falling and landing, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn felled_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut noises: MessageReader<NoiseEvent>,
    mut impulses: MessageReader<WorldImpulse>,
    mut contacts: MessageReader<GroundContact>,
    new: Query<(&Transform, &Combustible), Added<Combustible>>,
    bodies: Query<&Transform>,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Felled>,
    mut cues: MessageWriter<AudioCue>,
) {
    let st = &mut *state;
    if !settings.felled_trees || !audio.is_running() {
        noises.clear();
        impulses.clear();
        contacts.clear();
        for (_, f) in st.falling.drain() {
            audio.stop(f.voice, 0.1);
        }
        return;
    }
    let dt = time.delta_secs();
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let noises: Vec<NoiseEvent> = noises.read().copied().collect();
    // Felled: a new combustible body with a noise of its own.
    for n in &noises {
        let Some(e) = n.source else { continue };
        if st.falling.contains_key(&e) {
            continue;
        }
        let (Ok((t, c)), Some(size)) = (new.get(e), size_from_felling(n.radius)) else {
            continue;
        };
        let at = crown_of(t, size);
        if at.distance(ears) > f64::from(FALL_M) {
            continue;
        }
        let dry = c.moisture < DRY_MOISTURE || c.state != BurnState::Intact;
        st.played += 1;
        let voice = audio.play(
            FallSound::new(fs, st.played, size, dry),
            PlayOptions::at(at)
                .range(3.0 + 2.0 * size, FALL_M)
                .reverb(0.35)
                .outdoors(),
        );
        if voice.is_none() {
            continue;
        }
        // The trunk cracking at the cut, recorded where there is a take.
        if let Some(creak) = creak_sound(fs, st.played ^ 0x4849_4e47, size, &mut recordings, wait) {
            audio.set_param(voice, "hinge", 0.35);
            audio.play(
                creak,
                PlayOptions::at(t.translation + DVec3::Y)
                    .range(3.0 + 2.0 * size, FALL_M)
                    .reverb(0.35)
                    .outdoors(),
            );
        }
        cues.write(AudioCue {
            voice,
            position: Some(at),
            name: "tree.falling".into(),
            loudness: 0.6,
        });
        st.falling.insert(
            e,
            Falling {
                voice,
                tilt: tilt_of(t),
                omega: 0.0,
                still_s: 0.0,
                size,
                dry,
            },
        );
    }
    // Leaning further each frame.
    st.falling.retain(|e, f| {
        let Ok(t) = bodies.get(*e) else {
            audio.stop(f.voice, 0.2);
            return false;
        };
        let tilt = tilt_of(t);
        if dt > 0.0 {
            let w = ((tilt - f.tilt) / dt).max(0.0);
            f.omega += (w - f.omega) * 0.5;
        }
        f.still_s = if (tilt - f.tilt).abs() < 1e-4 {
            f.still_s + dt
        } else {
            0.0
        };
        f.tilt = tilt;
        audio.set_param(f.voice, "tilt", tilt);
        audio.set_param(f.voice, "omega", f.omega);
        audio.set_position(f.voice, crown_of(t, f.size), Vec3::ZERO);
        if f.still_s > 1.5 {
            audio.stop(f.voice, 0.5);
            return false;
        }
        true
    });
    // Landed.
    let contacts: Vec<GroundContact> = contacts.read().copied().collect();
    for i in impulses.read() {
        if !is_tree_landing(i, &noises) {
            continue;
        }
        let e = i.source.expect("a landing has a source");
        let mut size = size_from_landing(i.strength);
        let mut dry = false;
        if let Some(f) = st.falling.remove(&e) {
            audio.stop(f.voice, 0.06);
            size = f.size;
            dry = f.dry;
        }
        let tip = contacts
            .iter()
            .filter(|c| c.entity == Some(e))
            .map(|c| c.speed / 0.8)
            .fold(0.0f32, f32::max);
        let tip = if tip > 0.0 {
            tip
        } else {
            (3.0 * 9.81 * length_of(size)).sqrt()
        };
        let at = i.center;
        if at.distance(ears) > f64::from(FALL_M) {
            continue;
        }
        st.played += 1;
        let voice = audio.play(
            crash_sound(
                fs,
                st.played ^ 0x5452_4545,
                size,
                tip,
                dry,
                &mut recordings,
                wait,
            ),
            PlayOptions::at(at + DVec3::Y)
                .range(4.0 + 3.0 * size, FALL_M)
                .gain_db(3.0)
                .reverb(0.45)
                .outdoors(),
        );
        if !voice.is_none() {
            cues.write(AudioCue {
                voice,
                position: Some(at),
                name: "tree.crash".into(),
                loudness: 1.0,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|v| v * v).sum::<f32>() / s.len().max(1) as f32).sqrt()
    }

    #[test]
    fn the_hinge_groans_then_the_crown_rushes_louder_as_it_swings() {
        let mut s = FallSound::new(48_000.0, 3, 1.0, false);
        let mut buf = vec![0.0f32; 24_000];
        s.set_param("tilt", 0.05);
        s.set_param("omega", 0.15);
        s.fill(&mut buf);
        s.fill(&mut buf);
        let early = rms(&buf);
        assert!(early > 1e-3 && early < 0.5, "{early}");
        s.set_param("tilt", 1.2);
        s.set_param("omega", 1.6);
        s.fill(&mut buf);
        s.fill(&mut buf);
        let late = rms(&buf);
        assert!(late > early * 1.5, "{early} {late}");
        assert!(buf.iter().all(|v| v.is_finite() && v.abs() < 2.0));
    }

    #[test]
    fn a_crash_is_loud_then_settles_and_a_dry_tree_thrashes_less() {
        let render = |dry| {
            let mut f = crash_sound(
                48_000.0,
                5,
                1.0,
                22.0,
                dry,
                &mut Recordings::default(),
                false,
            );
            let mut buf = vec![0.0f32; 48_000 * 4];
            let n = f.fill(&mut buf);
            assert!(n < buf.len());
            buf.truncate(n);
            buf
        };
        let green = render(false);
        let dry = render(true);
        let head = rms(&green[..12_000]);
        let tail = rms(&green[72_000..96_000]);
        assert!(head > tail * 5.0 && tail > 1e-4, "{head} {tail}");
        let p = green.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(p > 0.05 && p < 1.5, "{p}");
        // Leaves: the green crown's hiss, high up.
        let hiss = |s: &[f32]| {
            let mut hp = Biquad::highpass(48_000.0, 2_000.0, 0.7);
            rms(&s[..24_000]
                .iter()
                .map(|v| hp.process(*v))
                .collect::<Vec<_>>())
        };
        assert!(hiss(&green) > hiss(&dry), "{} {}", hiss(&green), hiss(&dry));
    }

    #[test]
    fn a_landing_is_known_by_its_noise() {
        let e = Entity::from_bits(9 << 32 | 2);
        let i = WorldImpulse {
            center: DVec3::ZERO,
            radius: 6.0,
            strength: 3.0 + 5.0 * 0.8,
            energy_j: 0.0,
            heat_c: 0.0,
            source: Some(e),
        };
        let n = NoiseEvent {
            position: DVec3::ZERO,
            radius: 60.0 + 120.0 * 0.8,
            source: Some(e),
        };
        assert!(is_tree_landing(&i, &[n]));
        assert!(!is_tree_landing(&i, &[NoiseEvent { radius: 40.0, ..n }]));
        assert!(size_from_felling(30.0 + 40.0 * 0.8).is_some_and(|s| (s - 0.8).abs() < 1e-4));
    }
}
