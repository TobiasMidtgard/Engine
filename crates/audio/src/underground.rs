//! Under the ground: the air of a cave or a barrow around you, water dripping from fixed
//! spots in a cave's roof, grit settling in a barrow's dry stone.
//!
//! A [`Room`](engine_world::Room) is underground by its name ([`under_of`]): a part with
//! "cave", "cavern", "grotto" or "mine" is a [`Under::Cave`]; "barrow", "crypt", "tomb",
//! "catacomb" or "ossuary" a [`Under::Barrow`]. While the listener is in one:
//!
//! * **The air**: a low hollow hum of the space (a recorded room tone where one is in,
//!   [`CAVE_BEDS`] / [`CRYPT_BEDS`], over a synthesized one).
//! * **Drips** (a cave, and the odd one in a damp barrow): each from its own spot in the roof,
//!   falling at its own steady pace, into a pool (a round "plonk") or on stone (a sharp
//!   "tik"); the room's reverb carries them. The same spots in the same room each time.
//! * **Grit** (a barrow, now and then in a cave): a trickle of dust and small stones down a
//!   wall; rarely a deep settle of the stones somewhere in the dark.
//!
//! Drips and grit from recordings where the takes are in (`assets/audio/underground.json`),
//! synthesized otherwise.

use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::Indoors;

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::hail::BedStretch;
use crate::mixer::{Sound, VoiceId};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Drips heard within this of the ears, m.
pub const DRIP_M: f64 = 30.0;
/// Most drip spots in one room.
pub const MOST_SPOTS: usize = 7;

/// What kind of underground a room is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Under {
    /// Wet rock: dripping, a deep hollow air.
    Cave,
    /// Dry built stone (a barrow, a crypt): still, stale air, grit settling.
    Barrow,
}

/// What kind of underground a room of this name is, if any.
pub fn under_of(name: &str) -> Option<Under> {
    let name = name.to_ascii_lowercase();
    let parts: Vec<&str> = name.split(['.', '_', ' ', '-', '/']).collect();
    let has = |keys: &[&str]| parts.iter().any(|p| keys.iter().any(|k| p.contains(k)));
    if has(&["barrow", "crypt", "tomb", "catacomb", "ossuary", "sepulch"]) {
        Some(Under::Barrow)
    } else if has(&["cave", "cavern", "grotto"]) || parts.contains(&"mine") {
        Some(Under::Cave)
    } else {
        None
    }
}

/// Recorded cave air: room tones of caves, and the dripping chambers of old mines.
pub const CAVE_BEDS: &[BedStretch] = &[
    BedStretch {
        path: "fetched/audio/foley/underground/deleteduser2104797_cave_bed_164785.ogg",
        from: 2.0,
        to: 110.0,
        rms: 0.1133,
    },
    BedStretch {
        path: "fetched/audio/foley/underground/fonografico_cave_bed_636105.ogg",
        from: 5.0,
        to: 260.0,
        rms: 0.2642,
    },
    BedStretch {
        path: "fetched/audio/foley/underground/fonografico_cave_bed_636109.ogg",
        from: 5.0,
        to: 295.0,
        rms: 0.1972,
    },
    BedStretch {
        path: "fetched/audio/foley/underground/benboncan_drip_60086.ogg",
        from: 1.0,
        to: 58.0,
        rms: 0.0464,
    },
    BedStretch {
        path: "fetched/audio/foley/underground/ecfike_drip_476316.ogg",
        from: 1.0,
        to: 120.0,
        rms: 0.0480,
    },
];
/// Recorded crypt and cellar room tones: still, stale air.
pub const CRYPT_BEDS: &[BedStretch] = &[
    BedStretch {
        path: "fetched/audio/foley/underground/klankbeeld_crypt_bed_754947.ogg",
        from: 0.0,
        to: 32.0,
        rms: 0.0021,
    },
    BedStretch {
        path: "fetched/audio/foley/underground/klankbeeld_crypt_bed_622190.ogg",
        from: 10.0,
        to: 60.0,
        rms: 0.0495,
    },
];
/// The recorded air's level (RMS) in a cave and in a barrow.
pub const CAVE_BED_RMS: f32 = 0.006;
pub const CRYPT_BED_RMS: f32 = 0.003;

/// Recorded takes: `cave_drip` (single drops in a cave), `grit` (dust and small stones
/// falling on stone).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/underground.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/underground.json: {e}");
                Vec::new()
            })
    })
}

/// One drop of water: a click as it hits, and if it hits water the ringing bubble it traps,
/// its pitch rising as the bubble closes (Minnaert); on stone a short bright tick.
pub struct DripSound {
    fs: f32,
    t: u32,
    len: u32,
    phase: f32,
    f0: f32,
    rise: f32,
    tau: f32,
    amp: f32,
    click: f32,
    hp: Biquad,
    rng: Noise,
}

impl DripSound {
    /// A drop `into_pool` or onto stone; `seed` picks its size.
    pub fn new(fs: f32, into_pool: bool, seed: u64) -> Self {
        let mut rng = Noise::new(seed | 1);
        let (f0, rise, tau, amp, click) = if into_pool {
            (
                rng.range(650.0, 1_400.0),
                rng.range(6.0, 14.0),
                rng.range(0.025, 0.045),
                0.13,
                0.04,
            )
        } else {
            (
                rng.range(2_600.0, 4_200.0),
                rng.range(2.0, 5.0),
                rng.range(0.003, 0.006),
                0.09,
                0.1,
            )
        };
        Self {
            fs,
            t: 0,
            len: (fs * (tau * 7.0 + 0.01)) as u32,
            phase: 0.0,
            f0,
            rise,
            tau,
            amp,
            click,
            hp: Biquad::highpass(fs, 1_500.0, 0.7),
            rng,
        }
    }
}

impl Sound for DripSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let mut n = 0;
        for o in out.iter_mut() {
            if self.t >= self.len {
                break;
            }
            let t = self.t as f32 / self.fs;
            let f = self.f0 * (1.0 + self.rise * t);
            self.phase = (self.phase + f / self.fs).fract();
            let ring = (std::f32::consts::TAU * self.phase).sin() * (-t / self.tau).exp();
            // The hit: a millisecond of bright noise.
            let hit = if t < 0.0015 {
                self.hp.process(self.rng.white()) * (1.0 - t / 0.0015)
            } else {
                0.0
            };
            // Ramp in over a few samples, so the ring doesn't click.
            let edge = (self.t as f32 / 8.0).min(1.0);
            *o = self.amp * ring * edge + self.click * hit;
            self.t += 1;
            n += 1;
        }
        n
    }
}

/// A trickle of grit down a wall: a hiss of dust and the small stones ticking down, thinning
/// out; a `settle` is the stones of the place shifting, a deep dull knock and grit after it.
pub(crate) fn grit_sound(
    fs: f32,
    settle: bool,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Box<dyn Sound> {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4752_4954));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5345_5454),
    };
    let start = if settle {
        f.burst(0.0, 0.35, Biquad::lowpass(fs, 110.0, 0.9), 3.0, 0.05);
        f.strike(
            0.0,
            0.004,
            0.8,
            modes(fs, 180.0, &[(1.0, 0.12, 1.0), (2.3, 0.06, 0.4)]),
        );
        0.25
    } else {
        0.0
    };
    if !rec.take(&mut f, "grit", start, 0.02, 2.0) {
        let len = rng.range(0.8, 1.6);
        let s = f.burst(start, len, Biquad::bandpass(fs, 4_200.0, 0.8), 0.06, 0.15);
        s.grains = 0.95;
        let mut t = start + 0.05;
        while t < start + len {
            let w = 0.0015;
            let hz = rng.range(2_200.0, 4_500.0);
            f.strike(
                t,
                w,
                rng.range(0.05, 0.15),
                modes(fs, hz, &[(1.0, 0.03, 1.0), (1.7, 0.02, 0.5)]),
            );
            t += rng.range(0.05, 0.25) * (1.0 + (t - start) * 1.5);
        }
    }
    f.last(start + 2.2);
    Box::new(f)
}

/// The air of the place: a deep hum of the rock (brown noise under 150 Hz) and the hollow
/// moan of air moving in it (a slow, wandering band), at `level`.
pub struct AirSound {
    under: Under,
    rng: Noise,
    brown: f32,
    low: Biquad,
    moan: Biquad,
    moan_hz: f32,
    drift: f32,
    t: u32,
    fs: f32,
    level: f32,
    gain: f32,
}

impl AirSound {
    pub fn new(fs: f32, under: Under, seed: u64) -> Self {
        Self {
            under,
            rng: Noise::new(seed | 1),
            brown: 0.0,
            low: Biquad::lowpass(fs, 150.0, 0.7),
            moan: Biquad::bandpass(fs, 260.0, 6.0),
            moan_hz: 260.0,
            drift: 0.0,
            t: 0,
            fs,
            level: 1.0,
            gain: 0.0,
        }
    }
}

impl Sound for AirSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let (hum, moan) = match self.under {
            Under::Cave => (0.35, 0.05),
            Under::Barrow => (0.22, 0.02),
        };
        for o in out.iter_mut() {
            // Retune the moan's band slowly, a few times a second.
            if self.t.is_multiple_of(2_400) {
                let s = self.t as f32 / self.fs;
                self.drift = 0.5 * (0.11 * s).sin() + 0.3 * (0.047 * s + 1.0).sin();
                let hz = 260.0 * (1.0 + 0.25 * self.drift);
                if (hz - self.moan_hz).abs() > 1.0 {
                    self.moan_hz = hz;
                    self.moan = Biquad::bandpass(self.fs, hz, 6.0);
                }
            }
            let w = self.rng.white();
            self.brown = (self.brown + 0.02 * w) * 0.998;
            let swell = 0.75 + 0.25 * self.drift;
            let x = hum * self.low.process(self.brown * 0.1) + moan * swell * self.moan.process(w);
            self.gain += (self.level - self.gain) * 0.0002;
            *o = x * self.gain;
            self.t = self.t.wrapping_add(1);
        }
        out.len()
    }

    fn set_param(&mut self, name: &str, value: f32) {
        if name == "level" {
            self.level = value.max(0.0);
        }
    }
}

/// A spot in the roof that drips: where it lands, how often, into water or onto stone.
#[derive(Debug, Clone)]
struct Spot {
    at: DVec3,
    every: f64,
    next: f64,
    pool: bool,
}

/// The underground room the listener is in and what is going on in it.
#[derive(Resource, Default)]
pub struct Underground {
    room: Option<Entity>,
    under: Option<Under>,
    spots: Vec<Spot>,
    air: VoiceId,
    bed: VoiceId,
    next_grit: f64,
    next_settle: f64,
    rng: Option<Noise>,
    played: u64,
}

/// A seed from a room's name, so its spots are the same each visit.
fn name_seed(name: &str) -> u64 {
    name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100_0000_01b3)
    })
}

/// The drip spots of a room: a few per hundred square meters of floor, more in a cave.
fn spots_for(room: &engine_world::interior::RoomEntry, under: Under, now: f64) -> Vec<Spot> {
    let mut rng = Noise::new(name_seed(&room.name) | 1);
    let to_world = room.to_local.inverse();
    let floor: f32 = room
        .boxes
        .iter()
        .map(|b| 4.0 * b.half_extents.x * b.half_extents.z)
        .sum();
    let n = match under {
        Under::Cave => ((floor / 45.0).ceil() as usize).clamp(3, MOST_SPOTS),
        Under::Barrow => 1,
    };
    let mut spots = Vec::with_capacity(n);
    for k in 0..n {
        let b = &room.boxes[k % room.boxes.len()];
        let local = b.center
            + engine_core::math::Vec3::new(
                rng.range(-0.85, 0.85) * b.half_extents.x,
                -b.half_extents.y + 0.05,
                rng.range(-0.85, 0.85) * b.half_extents.z,
            );
        let every = match under {
            Under::Cave => rng.range(1.1, 6.5) as f64,
            Under::Barrow => rng.range(9.0, 16.0) as f64,
        };
        spots.push(Spot {
            at: to_world.transform_point3(local.as_dvec3()),
            every,
            next: now + every * rng.uniform() as f64,
            pool: under == Under::Cave && rng.chance(0.55),
        });
    }
    spots
}

/// Keep the underground's air, drips and grit going while the listener is in a cave or barrow.
#[allow(clippy::too_many_arguments)]
pub(crate) fn underground_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    indoors: Option<Res<Indoors>>,
    mut state: ResMut<Underground>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let running = audio.is_running() && settings.underground;
    let ears = audio.listener_position();
    let here = indoors
        .as_deref()
        .filter(|_| running)
        .and_then(|i| i.room_at(ears))
        .and_then(|r| under_of(&r.name).map(|u| (r, u)));
    let st = &mut *state;
    let rng = st.rng.get_or_insert_with(|| Noise::new(0x0bad_ca7e));
    match &here {
        Some((room, under)) if st.room != Some(room.entity) => {
            // From a cave straight into a barrow: its air, not the cave's.
            if st.under.is_some_and(|u| u != *under) {
                for v in [&mut st.air, &mut st.bed] {
                    audio.stop(*v, 1.5);
                    *v = VoiceId::NONE;
                }
            }
            st.room = Some(room.entity);
            st.under = Some(*under);
            st.spots = spots_for(room, *under, now);
            st.next_grit = now + rng.range(3.0, 12.0) as f64;
            st.next_settle = now + rng.range(30.0, 90.0) as f64;
        }
        None if st.room.is_some() => {
            st.room = None;
            st.under = None;
            st.spots.clear();
        }
        _ => {}
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    // The air.
    let level = match st.under {
        Some(Under::Cave) => CAVE_BED_RMS,
        Some(Under::Barrow) => CRYPT_BED_RMS,
        None => 0.0,
    };
    if let Some(under) = st.under {
        if !audio.is_playing(st.air) {
            st.played += 1;
            st.air = audio.play(
                AirSound::new(fs, under, 0xa1e5 ^ st.played),
                PlayOptions::ambience().fade_in(2.0),
            );
            if !st.air.is_none() {
                cues.write(AudioCue {
                    voice: st.air,
                    position: None,
                    name: format!(
                        "underground.{}",
                        if under == Under::Cave {
                            "cave"
                        } else {
                            "barrow"
                        }
                    ),
                    loudness: 0.05,
                });
            }
        }
    } else if !st.air.is_none() {
        audio.stop(st.air, 2.0);
        st.air = VoiceId::NONE;
    }
    let beds = match st.under {
        Some(Under::Cave) => CAVE_BEDS,
        Some(Under::Barrow) => CRYPT_BEDS,
        None => &[],
    };
    crate::systems::keep_bed(&mut audio, &mut recordings, &mut st.bed, beds, level, false);
    let Some(under) = st.under else {
        return;
    };
    // Drips, each spot at its own pace.
    let mut drips = Vec::new();
    for s in st.spots.iter_mut() {
        if now < s.next {
            continue;
        }
        s.next = now + s.every * rng.range(0.9, 1.1) as f64;
        if s.at.distance(ears) < DRIP_M {
            drips.push((s.at, s.pool));
        }
    }
    for (at, pool) in drips {
        st.played += 1;
        let seed = 0xd819_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let sound = drip_sound(fs, pool, seed, &mut recordings, wait);
        let id = audio.play_boxed(
            sound,
            PlayOptions::at(at).range(1.5, DRIP_M as f32).reverb(0.8),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: "underground.drip".into(),
                loudness: 0.05,
            });
        }
    }
    // Grit down a wall, and now and then the stones settling.
    let gap = match under {
        Under::Barrow => (8.0, 25.0),
        Under::Cave => (30.0, 80.0),
    };
    for settle in [false, true] {
        let next = if settle { st.next_settle } else { st.next_grit };
        if now < next {
            continue;
        }
        let at = ears
            + DVec3::new(
                rng.range(-1.0, 1.0) as f64,
                0.0,
                rng.range(-1.0, 1.0) as f64,
            )
            .normalize_or_zero()
                * rng.range(4.0, 12.0) as f64;
        if settle {
            st.next_settle = now + rng.range(45.0, 120.0) as f64;
        } else {
            st.next_grit = now + rng.range(gap.0, gap.1) as f64;
        }
        st.played += 1;
        let seed = 0x6217_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let sound = grit_sound(fs, settle, seed, &mut recordings, wait);
        let id = audio.play_boxed(sound, PlayOptions::at(at).range(2.0, 25.0).reverb(0.8));
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: if settle {
                    "underground.settle"
                } else {
                    "underground.grit"
                }
                .into(),
                loudness: 0.05,
            });
        }
    }
}

/// One drip: a recorded drop where the takes are in, else a synthesized one.
fn drip_sound(
    fs: f32,
    pool: bool,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Box<dyn Sound> {
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4452_4950));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x504f_4f4c),
    };
    if pool && seed & 0x100 != 0 && rec.take(&mut f, "cave_drip", 0.0, 0.005, 1.0) {
        f.last(1.3);
        return Box::new(f);
    }
    Box::new(DripSound::new(fs, pool, seed))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn render(mut s: Box<dyn Sound>, secs: f32) -> Vec<f32> {
        let mut buf = vec![0.0f32; (secs * FS) as usize];
        let n = s.fill(&mut buf);
        buf.truncate(n);
        buf
    }

    fn peak(x: &[f32]) -> f32 {
        x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }

    #[test]
    fn caves_and_barrows_are_known_by_name() {
        assert_eq!(under_of("cave.wolfden.chamber_2"), Some(Under::Cave));
        assert_eq!(under_of("ruthven.barrow.hall"), Some(Under::Barrow));
        assert_eq!(under_of("abbey.crypt"), Some(Under::Barrow));
        assert_eq!(under_of("hill.mine.adit"), Some(Under::Cave));
        assert_eq!(under_of("valley.inn.taproom"), None);
        // Not every word with "mine" in it.
        assert_eq!(under_of("vantress.minerva_house"), None);
    }

    #[test]
    fn a_drop_into_a_pool_rings_longer_and_lower_than_one_on_stone() {
        let pool = render(Box::new(DripSound::new(FS, true, 3)), 0.5);
        let stone = render(Box::new(DripSound::new(FS, false, 3)), 0.5);
        assert!(
            pool.len() > stone.len() * 3,
            "{} {}",
            pool.len(),
            stone.len()
        );
        assert!(peak(&pool) > 0.03 && peak(&stone) > 0.03);
        assert!(peak(&pool) < 1.0 && peak(&stone) < 1.0);
        // Zero crossings: the pool's ring is lower.
        let rate = |x: &[f32]| {
            x.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f32 / x.len() as f32
        };
        assert!(rate(&pool[100..]) < rate(&stone[100..]));
    }

    #[test]
    fn grit_trickles_and_a_settle_knocks_first() {
        let mut rec = Recordings::default();
        let grit = render(grit_sound(FS, false, 5, &mut rec, false), 3.0);
        let settle = render(grit_sound(FS, true, 5, &mut rec, false), 3.0);
        assert!(peak(&grit) > 0.01 && peak(&grit) < 1.0);
        let at = |t: f32| (t * FS) as usize;
        let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
        let (a, b) = (rms(&settle[..at(0.2)]), rms(&grit[..at(0.2)]));
        assert!(a > 2.0 * b && peak(&settle) < 1.0, "{a} {b}");
    }

    #[test]
    fn the_air_hums_quietly() {
        let x = render(Box::new(AirSound::new(FS, Under::Cave, 1)), 20.0);
        let late = &x[(10.0 * FS) as usize..];
        let rms = (late.iter().map(|v| v * v).sum::<f32>() / late.len() as f32).sqrt();
        assert!((0.003..0.03).contains(&rms), "{rms}");
    }
}
