//! A rope ferry: the ferryman hauls the punt hand over hand along a rope strung across the
//! water. A body with the animation param `haul` up (the NPC module sets it while the punt is
//! hauled) is heard as [`FerrySound`], following it:
//!
//! * each pull, the wet rope creaks over the punt's gunwale (a stick-slip squeal through the
//!   timber) and the rope slaps the water as it comes up and falls back behind;
//! * the punt surges with each pull: water chuckling along its sides, louder as it gathers way,
//!   and a knock of the boards now and then;
//! * drips running off the rope between pulls.

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::AnimationParams;

use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// Seconds a pull takes, hand over hand.
const PULL_S: f32 = 1.35;
/// Hauling ferries heard at once.
const MOST: usize = 2;
/// Heard this far, m.
const REACH_M: f32 = 45.0;
/// The whole ferry's level: a rope under a man's weight creaks loud.
const GAIN: f32 = 3.5;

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
}

impl FerrySound {
    pub fn new(fs: f32, seed: u64) -> Self {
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
        }
    }

    /// One pull: the rope over the gunwale, its slap on the water, drips after.
    fn pull(&mut self) -> Foley {
        let fs = self.fs;
        let seed = (self.rng.uniform() * 1e9) as u64;
        let mut f = Foley::new(fs, Noise::new(seed | 1));
        let r = &mut self.rng;
        // The rope comes up out of the water: a slap and a run of water off it.
        let s = f.burst(0.0, 0.18, Biquad::bandpass(fs, 900.0, 0.8), 0.22, 0.15);
        s.grains = 0.25;
        // Drawn over the gunwale under load: wet rope on timber squeals, then knocks.
        f.squeal(
            0.12,
            r.range(18.0, 34.0) as u32,
            r.range(55.0, 85.0),
            0.16,
            modes(
                fs,
                self.rope_hz * r.range(0.95, 1.05),
                &[(1.0, 0.05, 1.0), (2.3, 0.03, 0.5), (3.9, 0.02, 0.25)],
            ),
        );
        if r.chance(0.4) {
            f.strike(
                0.5,
                0.002,
                0.35,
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
        for o in out.iter_mut() {
            // Way on: gathers over the first pulls, surges a little with each.
            let phase = ((self.next_pull - self.t) / PULL_S).clamp(0.0, 1.0);
            let surge = 0.75 + 0.25 * phase;
            let target = if self.ending { 0.0 } else { 1.0 };
            self.way += (target - self.way) * dt / 3.0;
            self.level += (target - self.level) * dt / 0.4;
            let n = self.rng.white();
            let water = self.lap.process(n) * 0.09 + self.chuckle.process(n) * 0.05;
            *o = (*o + water * self.way * surge) * self.level * GAIN;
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
}

/// The nearest bodies hauling a punt are heard, following them.
pub(crate) fn ferry_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    bodies: Query<(Entity, &AnimationParams, &GlobalTransform)>,
    mut cues: MessageWriter<AudioCue>,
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
    for (e, at, _) in hauling {
        if state.voices.iter().any(|v| v.0 == e) {
            continue;
        }
        let seed = e.to_bits();
        let id = audio.play_boxed(
            Box::new(FerrySound::new(fs, seed)),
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
}
