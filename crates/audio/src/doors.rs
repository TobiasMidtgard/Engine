//! Doors heard. Whenever a door ([`Portal`] of kind [`PortalKind::Door`]) opens or shuts,
//! whoever moves it (the player, a villager walking through, a script), it is heard where it
//! hangs ([`DoorSound`]): opening, the latch lifts with a clack and the hinges may creak as the
//! leaf swings; shutting, the hinges creak again, the leaf meets the frame with a thud and the
//! latch drops. Each door keeps its own voice: how heavy its leaf is (from its size), whether
//! its hinges creak and how.
//!
//! A door's owner may set `open` straight to 0 or 1 and swing the leaf after it (the RPG's
//! doors take [`SWING_S`]); a jump like that is heard as a swing of that length, the thud when
//! the leaf would reach the frame. A door eased shut over many frames thuds when it gets there.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::{Portal, PortalKind};

use crate::animal_takes::{Cut, TakeFile, TakeSound};
use crate::dsp::{Biquad, Noise, Resonator};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound};

/// Seconds a door set straight open or shut is taken to swing.
pub const SWING_S: f32 = 0.8;
/// Open below this is shut.
const SHUT: f32 = 0.08;
/// Doors farther than this are not heard, m.
const REACH_M: f32 = 45.0;
/// Doors' share of hinges that creak.
const CREAKY: f32 = 0.55;

/// What a door did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorMove {
    Open,
    Shut,
}

/// A door's own voice, the same each time it moves: fixed by the door.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DoorVoice {
    /// Leaf mass, kg.
    pub mass_kg: f32,
    /// Its hinges creak, and the creak's pitch (Hz) and pulse rates (/s).
    pub creaks: bool,
    pub creak_hz: f32,
    pub creak_rate: (f32, f32),
    /// The latch's ring (Hz).
    pub latch_hz: f32,
    /// Seed for the rest.
    pub seed: u64,
}

impl DoorVoice {
    /// The voice of a door `w` by `h` m, from `seed` (its entity).
    pub fn of(w: f32, h: f32, seed: u64) -> Self {
        let mut r = Noise::new(seed ^ 0xD002_5EED);
        // A plank leaf about 4 cm thick, oak and pine.
        let mass_kg = (w * h * 0.04 * r.range(500.0, 720.0)).clamp(6.0, 90.0);
        let r0 = r.range(25.0, 90.0);
        Self {
            mass_kg,
            creaks: r.chance(CREAKY),
            creak_hz: r.range(420.0, 1_300.0),
            creak_rate: (r0, r0 * r.range(1.5, 3.5)),
            latch_hz: r.range(1_800.0, 3_200.0),
            seed,
        }
    }
}

/// A hinge creaking: start and length (samples), pulse phase, pulse rates (/s) from start
/// to end, the hinge's modes and level.
type Hinge = (u32, u32, f32, (f32, f32), [Resonator; 3], f32);

/// A door opening or shutting. Mono.
pub struct DoorSound {
    fs: f32,
    t: u32,
    len: u32,
    rng: Noise,
    /// Hits: sample, strength, which resonator bank (0 latch, 1 leaf thud, 2 frame knock).
    hits: Vec<(u32, f32, usize)>,
    latch: [Resonator; 3],
    leaf: [Resonator; 3],
    frame: [Resonator; 2],
    /// The hinge creak: start, length (samples), pulse phase, rates, modes, level.
    creak: Option<Hinge>,
    /// A recorded creak in its place, from its start.
    take: Option<(u32, TakeSound)>,
    take_rms: f32,
    /// A recorded door shutting under the synthesized blows, from its start.
    shut: Option<(u32, TakeSound)>,
    /// When the leaf meets the frame (shutting), and the leaf's weight.
    meets: Option<u32>,
    heavy: f32,
    /// The air pushed by the swing.
    swish: (u32, u32, Biquad, f32),
    scratch: Vec<f32>,
}

impl DoorSound {
    /// `door` doing `what`; `swing_s` how long the leaf takes (0: it is already there).
    pub fn new(fs: f32, door: &DoorVoice, what: DoorMove, swing_s: f32, seed: u64) -> Self {
        let mut rng = Noise::new(seed ^ 0xD00B_5001);
        let mut v = Noise::new(door.seed ^ 0x0011_7C4E);
        let s = |x: f32| (x * fs) as u32;
        let heavy = (door.mass_kg / 30.0).clamp(0.3, 2.5);
        // Leaf: low plank modes, lower for a heavier leaf; frame: the jamb's knock.
        let f_leaf = v.range(85.0, 140.0) / heavy.powf(0.3);
        let leaf = [
            Resonator::new(fs, f_leaf, 0.12),
            Resonator::new(fs, f_leaf * 2.76, 0.07),
            Resonator::new(fs, f_leaf * 5.4, 0.04),
        ];
        let f_frame = v.range(260.0, 480.0);
        let frame = [
            Resonator::new(fs, f_frame, 0.05),
            Resonator::new(fs, f_frame * v.range(2.1, 2.7), 0.03),
        ];
        let latch = [
            Resonator::new(fs, door.latch_hz, 0.02),
            Resonator::new(fs, door.latch_hz * 1.58, 0.015),
            Resonator::new(fs, door.latch_hz * 2.43, 0.01),
        ];
        let swing = swing_s.clamp(0.0, 2.0);
        let mut hits = Vec::new();
        let mut creak = None;
        let mut end: f32;
        // How much of the swing the hinges creak through.
        let creak_s = |rng: &mut Noise| (swing * rng.range(0.45, 0.85)).max(0.25);
        match what {
            DoorMove::Open => {
                // Thumb latch: the bar lifts with two clacks; then the leaf swings.
                hits.push((0, 1.4, 0));
                hits.push((s(rng.range(0.03, 0.06)), 0.9, 0));
                let at = rng.range(0.08, 0.14);
                // The leaf leaves the frame with a soft knock.
                hits.push((s(at), 0.35 * heavy.sqrt(), 2));
                if door.creaks && rng.chance(0.85) {
                    let len = creak_s(&mut rng);
                    creak = Some((
                        s(at + 0.02),
                        s(len),
                        0.0,
                        door.creak_rate,
                        Self::hinge(fs, door),
                        0.07,
                    ));
                }
                end = at + swing.max(0.3) + 0.3;
            }
            DoorMove::Shut => {
                if door.creaks && rng.chance(0.7) && swing > 0.15 {
                    let len = creak_s(&mut rng).min(swing);
                    let rate = (door.creak_rate.1, door.creak_rate.0);
                    creak = Some((0, s(len), 0.0, rate, Self::hinge(fs, door), 0.06));
                }
                // The leaf meets the frame, the jamb knocks, the latch drops and rattles.
                let at = swing;
                let hard = rng.range(0.7, 1.2);
                hits.push((s(at), 0.9 * hard * heavy.sqrt(), 1));
                hits.push((s(at + 0.004), 0.55 * hard, 2));
                hits.push((s(at + rng.range(0.02, 0.04)), 0.45, 0));
                hits.push((s(at + rng.range(0.07, 0.1)), 0.15, 0));
                end = at + 0.6;
            }
        }
        let swish_start = match what {
            DoorMove::Open => s(0.1),
            DoorMove::Shut => s((swing * 0.3).max(0.0)),
        };
        let swish_len = s((swing * 0.7).max(0.15));
        end = end.max(swing + 0.4);
        Self {
            fs,
            t: 0,
            len: s(end),
            rng,
            hits,
            latch,
            leaf,
            frame,
            creak,
            take: None,
            take_rms: 0.035,
            shut: None,
            meets: (what == DoorMove::Shut).then(|| s(swing)),
            heavy,
            swish: (
                swish_start,
                swish_len,
                Biquad::bandpass(fs, v.range(300.0, 700.0), 0.5),
                0.02 * heavy.sqrt(),
            ),
            scratch: Vec::new(),
        }
    }

    fn hinge(fs: f32, door: &DoorVoice) -> [Resonator; 3] {
        let f = door.creak_hz;
        [
            Resonator::new(fs, f, 0.03),
            Resonator::new(fs, f * 1.9, 0.024),
            Resonator::new(fs, f * 2.9, 0.018),
        ]
    }

    /// Whether its hinges creak this time.
    pub fn creaks(&self) -> bool {
        self.creak.is_some()
    }

    /// A recorded hinge creak in place of the synthesized one, where one has loaded (`wait`
    /// for tools and tests): the same door, the same creak, at its own pitch.
    pub fn recorded(mut self, door: &DoorVoice, recordings: &mut Recordings, wait: bool) -> Self {
        self = self.recorded_shut(door, recordings, wait);
        let Some((start, len, ..)) = self.creak else {
            return self;
        };
        let all = door_cuts("hinge");
        if all.is_empty() {
            return self;
        }
        for (f, _) in &all {
            recordings.get(&f.path());
        }
        let (file, cut) = all[(door.seed % all.len() as u64) as usize];
        let rec = if wait {
            recordings.wait(&file.path(), 5.0)
        } else {
            recordings.loaded(&file.path())
        };
        let Some(rec) = rec else {
            return self;
        };
        let fs = self.fs;
        // Stretch or squeeze toward the swing: a quick swing creaks quicker and higher.
        let want = len as f32 / fs;
        let pitch = ((cut.end - cut.start) / want.max(0.1)).clamp(0.85, 1.25)
            * Noise::new(door.seed).range(0.92, 1.08);
        if let Some(take) = TakeSound::filtered(
            fs,
            &rec,
            cut,
            pitch,
            self.take_rms / cut.rms.max(1e-5),
            file.highpass_hz,
        ) {
            let end = start + (take.secs(fs) * fs) as u32;
            self.len = self.len.max(end + (0.05 * fs) as u32);
            self.take = Some((start, take));
        }
        self
    }

    /// A recorded door meeting its frame under the synthesized blows, which then sit lower
    /// (the recording has the thud; they keep the leaf's own weight and latch).
    fn recorded_shut(mut self, door: &DoorVoice, recordings: &mut Recordings, wait: bool) -> Self {
        let Some(meets) = self.meets else {
            return self;
        };
        let all = door_cuts("shut");
        if all.is_empty() {
            return self;
        }
        for (f, _) in &all {
            recordings.get(&f.path());
        }
        let (file, cut) = all[((door.seed >> 7) % all.len() as u64) as usize];
        let rec = if wait {
            recordings.wait(&file.path(), 5.0)
        } else {
            recordings.loaded(&file.path())
        };
        let Some(rec) = rec else {
            return self;
        };
        let fs = self.fs;
        // A heavier leaf, a lower thud.
        let pitch = self.heavy.powf(-0.15).clamp(0.8, 1.2) * self.rng.range(0.97, 1.03);
        let rms = 0.09 * self.heavy.sqrt().min(1.3) * self.rng.range(0.8, 1.1);
        if let Some(take) = TakeSound::filtered(
            fs,
            &rec,
            cut,
            pitch,
            rms / cut.rms.max(1e-5),
            file.highpass_hz,
        ) {
            // The cut starts a little before its blow.
            let start = meets.saturating_sub((0.02 * fs) as u32);
            self.len = self
                .len
                .max(start + (take.secs(fs) * fs) as u32 + (0.05 * fs) as u32);
            for h in &mut self.hits {
                if h.0 >= meets && h.2 != 0 {
                    h.1 *= 0.35;
                }
            }
            self.shut = Some((start, take));
        }
        self
    }

    fn synth(&mut self, out: &mut [f32]) -> usize {
        let fs = self.fs;
        // A latch's blow is a click; the jamb's a knock; the leaf's a push.
        let widths = [
            (0.0004 * fs) as u32,
            (0.006 * fs) as u32,
            (0.002 * fs) as u32,
        ];
        for (i, o) in out.iter_mut().enumerate() {
            if self.t >= self.len {
                return i;
            }
            let t = self.t;
            // Each blow a few ms of force.
            let mut force = [0.0f32; 3];
            for &(at, s, bank) in &self.hits {
                let w = widths[bank].max(1);
                if t >= at && t < at + w {
                    let x = (t - at) as f32 / w as f32;
                    force[bank] +=
                        s * (x * std::f32::consts::PI).sin() * std::f32::consts::FRAC_PI_2
                            / w as f32;
                }
            }
            let mut y: f32 = self
                .latch
                .iter_mut()
                .map(|m| m.process(force[0]))
                .sum::<f32>()
                * 0.8;
            y += self
                .leaf
                .iter_mut()
                .map(|m| m.process(force[1]))
                .sum::<f32>();
            y += self
                .frame
                .iter_mut()
                .map(|m| m.process(force[2]))
                .sum::<f32>()
                * 0.6;
            let recorded = self.take.is_some();
            if let Some((start, len, phase, rate, modes, amp)) = &mut self.creak {
                let mut kick = 0.0;
                if !recorded && t >= *start && t < *start + *len {
                    let x = (t - *start) as f32 / *len as f32;
                    let r = rate.0 + (rate.1 - rate.0) * x;
                    *phase += r * self.rng.range(0.8, 1.2) / fs;
                    if *phase >= 1.0 {
                        *phase -= 1.0;
                        kick = (x * std::f32::consts::PI).sin().powf(0.5)
                            * *amp
                            * self.rng.range(0.5, 1.0);
                    }
                }
                y += modes.iter_mut().map(|m| m.process(kick)).sum::<f32>();
            }
            let (s0, sl, band, amp) = &mut self.swish;
            if t >= *s0 && t < *s0 + *sl {
                let x = (t - *s0) as f32 / *sl as f32;
                y += band.process(self.rng.white()) * (x * std::f32::consts::PI).sin() * *amp;
            }
            *o = y.tanh();
            self.t += 1;
        }
        out.len()
    }
}

impl Sound for DoorSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let n = self.synth(out);
        let t0 = self.t - n as u32;
        for (start, take) in [&mut self.take, &mut self.shut].into_iter().flatten() {
            let from = start.saturating_sub(t0) as usize;
            if from < n {
                self.scratch.clear();
                self.scratch.resize(n - from, 0.0);
                let got = take.fill(&mut self.scratch);
                for (o, v) in out[from..from + got].iter_mut().zip(&self.scratch) {
                    *o += v;
                }
            }
        }
        n
    }
}

/// Recorded door sounds (`assets/audio/creaks.json`): `"hinge"` creaks, `"shut"` doors
/// meeting their frames.
fn door_cuts(kind: &str) -> Vec<(&'static TakeFile, Cut)> {
    crate::hollow::takes()
        .iter()
        .filter(|f| f.species == kind)
        .flat_map(|f| f.cuts.iter().map(move |c| (f, *c)))
        .collect()
}

#[derive(Default)]
pub(crate) struct DoorState {
    /// Each door's open as last seen.
    seen: HashMap<Entity, f32>,
}

/// Play every door that opened or shut this frame, where it hangs.
pub(crate) fn door_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    doors: Query<(Entity, &Portal, &GlobalTransform), Changed<Portal>>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
    mut state: Local<DoorState>,
) {
    let enabled = audio.is_running() && settings.doors;
    let listener = audio.listener_position();
    let fs = audio.sample_rate();
    for (e, p, t) in &doors {
        if p.kind != PortalKind::Door {
            continue;
        }
        let now = p.open.clamp(0.0, 1.0);
        // A door seen for the first time is only noted.
        let Some(was) = state.seen.insert(e, now) else {
            continue;
        };
        let what = if was < SHUT && now >= SHUT {
            DoorMove::Open
        } else if was >= SHUT && now < SHUT {
            DoorMove::Shut
        } else {
            continue;
        };
        let at: DVec3 = t.translation();
        if !enabled || at.distance(listener) > REACH_M as f64 {
            continue;
        }
        // Set straight there: the leaf swings after it.
        let swing = if (now - was).abs() > 0.5 {
            SWING_S
        } else {
            0.0
        };
        let voice = DoorVoice::of(p.half_size.x * 2.0, p.half_size.y * 2.0, e.to_bits());
        let sound = DoorSound::new(fs, &voice, what, swing, audio.next_seed()).recorded(
            &voice,
            &mut recordings,
            audio.is_offline(),
        );
        let creaks = sound.creaks();
        let id = audio.play(sound, PlayOptions::at(at).range(1.5, REACH_M).reverb(0.4));
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: match (what, creaks) {
                    (DoorMove::Open, false) => "door.open",
                    (DoorMove::Open, true) => "door.open.creak",
                    (DoorMove::Shut, false) => "door.shut",
                    (DoorMove::Shut, true) => "door.shut.creak",
                }
                .into(),
                loudness: 0.5,
            });
        }
    }
    // Forget doors that are gone.
    if state.seen.len() > 4_096 {
        state.seen.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(s: &mut DoorSound) -> Vec<f32> {
        let mut out = vec![0.0; 48_000 * 3];
        let n = s.fill(&mut out);
        out.truncate(n);
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn a_shut_door_thuds_when_the_leaf_gets_there() {
        let door = DoorVoice::of(0.95, 2.0, 3);
        let x = render(&mut DoorSound::new(
            48_000.0,
            &door,
            DoorMove::Shut,
            SWING_S,
            1,
        ));
        let at = (SWING_S * 48_000.0) as usize;
        let before = rms(&x[at - 4_800..at - 200]);
        let thud = rms(&x[at..at + 4_800]);
        assert!(thud > before * 3.0, "{thud} vs {before}");
        let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak < 1.0 && peak > 0.05, "{peak}");
    }

    #[test]
    fn a_door_keeps_its_voice_and_heavier_doors_thud_lower() {
        let a = DoorVoice::of(0.9, 2.0, 77);
        assert_eq!(a, DoorVoice::of(0.9, 2.0, 77));
        let creaky = (0..300u64)
            .filter(|s| DoorVoice::of(0.9, 2.0, *s).creaks)
            .count();
        assert!((120..210).contains(&creaky), "{creaky}");
        let small = DoorVoice::of(0.7, 1.6, 5);
        let big = DoorVoice::of(1.6, 2.6, 5);
        assert!(big.mass_kg > small.mass_kg * 2.0);
    }

    #[test]
    fn opening_clacks_first() {
        let door = DoorVoice::of(0.95, 2.0, 9);
        let x = render(&mut DoorSound::new(
            48_000.0,
            &door,
            DoorMove::Open,
            SWING_S,
            2,
        ));
        let first = rms(&x[..2_400]);
        assert!(first > 0.005, "{first}");
        assert!(x.len() as f32 / 48_000.0 > SWING_S);
    }
}
