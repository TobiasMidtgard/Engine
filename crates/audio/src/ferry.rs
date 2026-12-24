//! A rope ferry: the ferryman hauls the punt hand over hand along a rope strung across the
//! water. A body with the animation param `haul` up (the NPC module sets it while the punt is
//! hauled) is heard as [`FerrySound`], following it:
//!
//! * each pull, the wet rope creaks over the punt's gunwale (a stick-slip squeal through the
//!   timber) and the rope slaps the water as it comes up and falls back behind;
//! * the punt surges with each pull: water chuckling along its sides, louder as it gathers way,
//!   and a knock of the boards now and then;
//! * drips running off the rope between pulls.
//!
//! Where the boat recordings are fetched (the kit punts' [`PuntTakes`]: rowing's hull laps,
//! oar and rope creaks, hull knocks and rope splashes), each pull's creak, slap and knock is a
//! recorded one with the modelled squeal low under it, and recorded laps run along the sides
//! as the punt gathers way.

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::AnimationParams;

use crate::belongings::Bed;
use crate::dsp::{Biquad, Limiter, Noise};
use crate::foley::{Foley, modes};
use crate::punts::PuntTakes;
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// Seconds a pull takes, hand over hand.
const PULL_S: f32 = 1.35;
/// Hauling ferries heard at once.
const MOST: usize = 2;
/// Heard this far, m.
const REACH_M: f32 = 45.0;
/// The whole ferry's level: a rope under a man's weight creaks loud.
const GAIN: f32 = 3.5;
/// Recorded levels (RMS): the rope creaking over the gunwale under load, coming up out of the
/// water, the boards knocked; the laps along the sides with full way on.
const CREAK_RMS: f32 = 0.025;
const SLAP_RMS: f32 = 0.015;
const KNOCK_RMS: f32 = 0.013;
const LAP_RMS: f32 = 0.025;
/// How loud the modelled pull and water play under recorded ones.
const MODELLED_UNDER: f32 = 0.45;
/// The crossing's peak ceiling.
const LIMIT: f32 = 0.8;

/// The rope ferry being hauled across. Params: `end` (1 fades it out).
pub struct FerrySound {
    fs: f32,
    t: f32,
    rng: Noise,
    next_pull: f32,
    pulls: Vec<Foley>,
    /// Water along the sides: two bands of noise.
    lap: Biquad,
    chuckle: Biquad,
    /// How much way the punt has on, 0..1.
    way: f32,
    level: f32,
    ending: bool,
    gone: f32,
    /// The punt's own timber and the rope's pitch, fixed by the ferry.
    rope_hz: f32,
    board_hz: f32,
    takes: PuntTakes,
    laps: Bed,
    bed: Vec<f32>,
    /// A pull's creak, knock and slap can land on a lap's crest: held under full scale.
    limit: Limiter,
}

impl FerrySound {
    pub fn new(fs: f32, seed: u64) -> Self {
        Self::recorded(fs, seed, PuntTakes::default())
    }

    /// With the boat recordings `takes` (empty: all modelled).
    pub fn recorded(fs: f32, seed: u64, takes: PuntTakes) -> Self {
        let mut rng = Noise::new(seed | 1);
        let rope_hz = rng.range(520.0, 760.0);
        let board_hz = rng.range(160.0, 230.0);
        Self {
            fs,
            t: 0.0,
            next_pull: rng.range(0.1, 0.4),
            pulls: Vec::new(),
            lap: Biquad::bandpass(fs, 420.0, 0.9),
            chuckle: Biquad::bandpass(fs, 1_300.0, 1.4),
            rng,
            way: 0.0,
            level: 0.0,
            ending: false,
            gone: 0.0,
            rope_hz,
            board_hz,
            laps: Bed::new(fs, takes.laps.clone(), 0.3, seed ^ 0x4645_5259),
            takes,
            bed: Vec::new(),
            limit: Limiter::new(fs, LIMIT),
        }
    }

    /// How loud the modelled parts play: low under recordings.
    fn modelled(&self, takes: &crate::belongings::Held) -> f32 {
        if takes.is_empty() {
            1.0
        } else {
            MODELLED_UNDER
        }
    }

    /// One pull: the rope over the gunwale, its slap on the water, drips after.
    fn pull(&mut self) -> Foley {
        let fs = self.fs;
        let seed = (self.rng.uniform() * 1e9) as u64;
        let mut f = Foley::new(fs, Noise::new(seed | 1));
        let (slap, creak, knock) = (
            self.modelled(&self.takes.ropes),
            self.modelled(&self.takes.creaks),
            self.modelled(&self.takes.knocks),
        );
        let r = &mut self.rng;
        // The rope comes up out of the water: a slap and a run of water off it.
        self.takes.ropes.play(&mut f, r, 0.0, SLAP_RMS, 0.5);
        let s = f.burst(
            0.0,
            0.18,
            Biquad::bandpass(fs, 900.0, 0.8),
            0.22 * slap,
            0.15,
        );
        s.grains = 0.25;
        // Drawn over the gunwale under load: wet rope on timber squeals, then knocks.
        let k = r.range(0.75, 1.1);
        self.takes.creaks.play(&mut f, r, 0.12, CREAK_RMS * k, 0.7);
        f.squeal(
            0.12,
            r.range(18.0, 34.0) as u32,
            r.range(55.0, 85.0),
            0.16 * creak,
            modes(
                fs,
                self.rope_hz * r.range(0.95, 1.05),
                &[(1.0, 0.05, 1.0), (2.3, 0.03, 0.5), (3.9, 0.02, 0.25)],
            ),
        );
        if r.chance(0.4) && !self.takes.knocks.play(&mut f, r, 0.5, KNOCK_RMS, 0.5) {
            f.strike(
                0.5,
                0.002,
                0.35 * knock,
                modes(fs, self.board_hz, &[(1.0, 0.09, 1.0), (2.6, 0.05, 0.4)]),
            );
        }
        // The slack falls back in behind.
        let b = f.burst(0.7, 0.25, Biquad::bandpass(fs, 600.0, 0.7), 0.16, 0.2);
        b.grains = 0.15;
        // Drips off the rope and the hands.
        let n = r.range(3.0, 7.0) as usize;
        for _ in 0..n {
            let at = r.range(0.4, 1.3);
            let hz = r.range(900.0, 2_200.0);
            f.strike(
                at,
                0.0006,
                r.range(0.08, 0.2),
                modes(fs, hz, &[(1.0, 0.03, 1.0)]),
            );
        }
        f.last(1.4);
        f
    }
}

impl Sound for FerrySound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let dt = 1.0 / self.fs;
        let mut scratch = vec![0.0; out.len()];
        // Pulls start on their beat (the block is short enough to start them at its head).
        if !self.ending && self.t >= self.next_pull {
            let p = self.pull();
            self.pulls.push(p);
            self.next_pull = self.t + PULL_S * self.rng.range(0.9, 1.12);
        }
        out.fill(0.0);
        for p in &mut self.pulls {
            let n = p.fill(&mut scratch);
            for (o, v) in out.iter_mut().zip(&scratch[..n]) {
                *o += v;
            }
        }
        self.pulls.retain(|p| p.t < p.len);
        // The recorded laps, with the way the punt had at the block's head.
        self.bed.resize(out.len(), 0.0);
        self.bed.fill(0.0);
        let recorded = !self.laps.is_empty();
        self.laps
            .fill(&mut self.bed, LAP_RMS * self.way * self.level);
        let still = if recorded { MODELLED_UNDER } else { 1.0 };
        for (o, b) in out.iter_mut().zip(&self.bed) {
            // Way on: gathers over the first pulls, surges a little with each.
            let phase = ((self.next_pull - self.t) / PULL_S).clamp(0.0, 1.0);
            let surge = 0.75 + 0.25 * phase;
            let target = if self.ending { 0.0 } else { 1.0 };
            self.way += (target - self.way) * dt / 3.0;
            self.level += (target - self.level) * dt / 0.4;
            let n = self.rng.white();
            let water = (self.lap.process(n) * 0.09 + self.chuckle.process(n) * 0.05) * still;
            *o = (*o + water * self.way * surge) * self.level * GAIN + b * surge * GAIN;
            let mut other = 0.0;
            self.limit.process(o, &mut other);
            self.t += dt;
        }
        if self.ending {
            self.gone += out.len() as f32 * dt;
            if self.gone > 1.5 {
                return 0;
            }
        }
        out.len()
    }

    fn set_param(&mut self, name: &str, value: f32) {
        if name == "end" && value > 0.5 {
            self.ending = true;
        }
    }
}

/// The hauling ferries now sounding.
#[derive(Default)]
pub(crate) struct Ferries {
    voices: Vec<(Entity, VoiceId)>,
    /// The boat recordings, once any have loaded; frames until they are looked for again.
    takes: Option<PuntTakes>,
    look_in: u32,
}

/// The nearest bodies hauling a punt are heard, following them.
pub(crate) fn ferry_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    bodies: Query<(Entity, &AnimationParams, &GlobalTransform)>,
    mut cues: MessageWriter<AudioCue>,
    mut recordings: ResMut<Recordings>,
    mut state: Local<Ferries>,
) {
    let enabled = audio.is_running() && settings.ferries;
    let listener = audio.listener_position();
    let mut hauling: Vec<(Entity, DVec3, f64)> = if enabled {
        bodies
            .iter()
            .filter(|(_, p, _)| p.get("haul") > 0.5)
            .map(|(e, _, t)| (e, t.translation(), t.translation().distance(listener)))
            .filter(|h| h.2 < REACH_M as f64)
            .collect()
    } else {
        Vec::new()
    };
    hauling.sort_by(|a, b| a.2.total_cmp(&b.2));
    hauling.truncate(MOST);
    state.voices.retain(|(e, id)| {
        let keep = hauling.iter().any(|h| h.0 == *e) && audio.is_playing(*id);
        if !keep {
            audio.set_param(*id, "end", 1.0);
        }
        keep
    });
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    // Crossings begun before the recordings loaded hand over to recorded ones once they have.
    if state.takes.is_none() {
        state.look_in = state.look_in.saturating_sub(1);
        if state.look_in == 0 {
            state.look_in = 30;
            let t = PuntTakes::gather(&mut recordings, wait);
            if !t.laps.is_empty() {
                state.takes = Some(t);
                for (_, id) in state.voices.drain(..) {
                    audio.stop(id, 1.0);
                }
            }
        }
    }
    for (e, at, _) in hauling {
        if state.voices.iter().any(|v| v.0 == e) {
            continue;
        }
        let seed = e.to_bits();
        let takes = state.takes.clone().unwrap_or_default();
        let id = audio.play_boxed(
            Box::new(FerrySound::recorded(fs, seed, takes)),
            PlayOptions::at(at)
                .follow(e)
                .range(2.0, REACH_M)
                .reverb(0.15)
                .fade_in(0.3),
        );
        if !id.is_none() {
            state.voices.push((e, id));
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: "ferry.haul".into(),
                loudness: 0.3,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crossing_pulls_on_its_beat_and_ends_when_told() {
        let fs = 48_000.0;
        let mut s = FerrySound::new(fs, 3);
        let mut buf = vec![0.0; 480];
        let mut rms = Vec::new();
        for _ in 0..(8.0 * fs / 480.0) as usize {
            assert_eq!(s.fill(&mut buf), 480);
            rms.push((buf.iter().map(|x| x * x).sum::<f32>() / 480.0).sqrt());
        }
        let loud = rms.iter().cloned().fold(0.0, f32::max);
        assert!(loud > 0.02 && loud < 0.9, "peak block rms {loud}");
        // Pulls come and go: the loudest blocks are well above the quietest after it gets way.
        let late = &rms[rms.len() / 2..];
        let quiet = late.iter().cloned().fold(1.0, f32::min);
        assert!(loud > 3.0 * quiet, "{loud} vs {quiet}");
        s.set_param("end", 1.0);
        let mut ended = false;
        for _ in 0..400 {
            if s.fill(&mut buf) == 0 {
                ended = true;
                break;
            }
        }
        assert!(ended);
    }

    #[test]
    fn a_crossing_with_the_boat_recordings_creaks_and_laps_and_stays_in_bounds() {
        let fs = 48_000.0;
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let mut rec = Recordings::with_root(root);
        let takes = PuntTakes::gather(&mut rec, true);
        let recorded = !takes.creaks.is_empty() && !takes.laps.is_empty();
        // Several crossings, so the takes each draws (which change as recordings are added)
        // are not all the quiet ones.
        for seed in 0..12 {
            let mut s = FerrySound::recorded(fs, seed, takes.clone());
            let mut buf = vec![0.0; 480];
            let (mut peak, mut energy) = (0.0f32, 0.0f32);
            for _ in 0..(8.0 * fs / 480.0) as usize {
                assert_eq!(s.fill(&mut buf), 480);
                peak = buf.iter().fold(peak, |p, x| p.max(x.abs()));
                energy += buf.iter().map(|x| x * x).sum::<f32>();
            }
            let rms = (energy / (8.0 * fs)).sqrt();
            assert!(peak < 1.0 && rms > 0.01, "seed {seed}: {peak} {rms}");
            assert_eq!(recorded, s.modelled(&s.takes.creaks) < 1.0);
        }
    }
}
