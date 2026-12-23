//! Rats about the yard at night (NPC AI's brown rats, Animation's `rat` bodies): they washed
//! their faces aloud (`feints.rs`) but were otherwise silent. Now, close to you:
//!
//! * **gnawing** while one feeds, head down and still: quick runs of its teeth rasping at
//!   wood or a sack, a woody tick to each stroke, a pause, a little chewing, and again;
//! * **a squeak** now and then from one at ease: a short thin chirp, or two or three;
//! * **squabbling** when two come within [`SQUABBLE_M`] of each other: a harsh run of
//!   chittering squeals from both, claws scrabbling and small bodies bumping;
//! * **bolting**: one that was still and dashes off gives a sharp squeak (most times) and its
//!   claws skitter away over the ground.
//!
//! Where the rat recordings are fetched (`assets/audio/rats.json`: pet rats and a trapped
//! mouse, squeaking, squabbling, gnawing and sniffing), each is a real one, the claws and
//! bumps still modelled under the squabbles and the bolts, and half the times one at ease
//! would squeak it sniffs about instead; without them, all of it is modelled.
//!
//! The nearest [`MOST_HEARD`] within [`RATS_M`]; gnawing only within [`GNAW_M`].

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, BodyRequest};

use crate::animal::AnimalCallSound;
use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::modes;
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Rats are heard within this, m, the nearest this many.
pub const RATS_M: f32 = 15.0;
pub const MOST_HEARD: usize = 4;
/// Gnawing is heard only within this, m.
pub const GNAW_M: f32 = 7.0;
/// After a run of gnawing (up to 3.4 s) the next starts about this much later while one
/// feeds, s.
pub const GNAW_EVERY_S: f32 = 2.5;
/// One at ease squeaks about this often, s.
pub const SQUEAK_EVERY_S: f32 = 14.0;
/// Two this close squabble, m, a pair about this often, s.
pub const SQUABBLE_M: f32 = 0.9;
pub const SQUABBLE_EVERY_S: f32 = 12.0;
/// Slower than this a rat is still, m/s; faster than [`BOLT_MS`] from still it bolts.
pub const STILL_MS: f32 = 0.15;
pub const BOLT_MS: f32 = 1.0;
const _: () = assert!(GNAW_M < RATS_M && STILL_MS < BOLT_MS && SQUABBLE_M < 2.0);

/// Recorded takes: `rat_squeak`, `rat_squabble`, `rat_gnaw` and `rat_sniff`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/rats.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/rats.json: {e}");
                Vec::new()
            })
    })
}

/// How loud the recorded takes play (RMS): a squeak, a squabble, a run of gnawing.
const SQUEAK_RMS: f32 = 0.014;
const SQUABBLE_RMS: f32 = 0.025;
const GNAW_RMS: f32 = 0.006;
const SNIFF_RMS: f32 = 0.012;

/// Animation's rat bodies (`build/wild.rs`).
pub fn is_rat(kind: &str) -> bool {
    matches!(kind, "rat" | "brown_rat" | "black_rat" | "house_rat")
}

/// What is heard of a rat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rat {
    Gnaw,
    Squeak,
    Squabble,
    Bolt,
}

impl Rat {
    pub fn cue(self) -> &'static str {
        match self {
            Rat::Gnaw => "rat.gnaw",
            Rat::Squeak => "rat.squeak",
            Rat::Squabble => "rat.squabble",
            Rat::Bolt => "rat.bolt",
        }
    }

    fn reach(self) -> f32 {
        match self {
            Rat::Gnaw => GNAW_M,
            Rat::Squeak | Rat::Bolt => RATS_M,
            Rat::Squabble => RATS_M + 5.0,
        }
    }
}

/// One stroke of the teeth at `at` s: a rasp and a woody tick.
fn stroke(m: &mut MomentSound, rng: &mut Noise, at: f32, force: f32) {
    let fs = m.fs;
    let r = m.foley.burst(
        at,
        rng.range(0.018, 0.034),
        Biquad::bandpass(fs, rng.range(2_600.0, 4_800.0), 1.3),
        0.085 * force,
        0.15,
    );
    r.grains = 0.9;
    m.foley.strike(
        at + 0.003,
        0.0008,
        0.05 * force,
        modes(
            fs,
            rng.range(1_700.0, 2_600.0),
            &[(1.0, 0.012, 1.0), (2.3, 0.008, 0.5), (3.9, 0.005, 0.25)],
        ),
    );
}

/// Claws scrabbling from `at` for `len` s, `rate` per second, fading by `fade` (0..1).
fn claws(m: &mut MomentSound, rng: &mut Noise, at: f32, len: f32, rate: f32, amp: f32, fade: f32) {
    let fs = m.fs;
    let mut t = at;
    while t < at + len {
        let x = (t - at) / len.max(1e-3);
        let a = amp * (1.0 - fade * x) * rng.range(0.6, 1.0);
        let c = m.foley.burst(
            t,
            rng.range(0.006, 0.014),
            Biquad::bandpass(fs, rng.range(4_000.0, 7_500.0), 1.2),
            a,
            0.05,
        );
        c.grains = 0.8;
        // Now and then a pad on the ground.
        if rng.chance(0.3) {
            m.foley.burst(
                t,
                0.012,
                Biquad::bandpass(fs, rng.range(500.0, 900.0), 1.5),
                a * 0.5,
                0.1,
            );
        }
        t += rng.exp_interval(rate).clamp(0.012, 0.15);
    }
}

/// The sound of one moment, and how long it lasts, s.
pub(crate) fn rat_sound(
    fs: f32,
    what: Rat,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> (MomentSound, f32) {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5241_5453),
    };
    let gnaw_s = rng.range(1.4, 3.2);
    let len = match what {
        Rat::Gnaw if rec.take(&mut m.foley, "rat_gnaw", 0.02, GNAW_RMS, gnaw_s) => {
            m.foley.len as f32 / fs
        }
        Rat::Gnaw => {
            let mut t = 0.02;
            let runs = 1 + usize::from(rng.chance(0.6));
            for k in 0..runs {
                let n = 6 + (rng.range(0.0, 9.0) as usize);
                let every = 1.0 / rng.range(8.0, 12.5);
                for i in 0..n {
                    let f = rng.range(0.7, 1.0) * if i % 2 == 0 { 1.0 } else { 0.8 };
                    stroke(&mut m, &mut rng, t, f);
                    t += every * rng.range(0.85, 1.15);
                }
                if k + 1 < runs {
                    // A pause and a little chewing.
                    t += 0.08;
                    for _ in 0..(2 + (rng.range(0.0, 3.0) as usize)) {
                        let c = m.foley.burst(
                            t,
                            0.03,
                            Biquad::bandpass(fs, rng.range(1_200.0, 2_000.0), 1.2),
                            0.012,
                            0.3,
                        );
                        c.grains = 0.7;
                        t += rng.range(0.07, 0.11);
                    }
                    t += rng.range(0.1, 0.3);
                }
            }
            t + 0.1
        }
        Rat::Squeak
            if (rng.chance(0.5) && rec.take(&mut m.foley, "rat_sniff", 0.0, SNIFF_RMS, 1.6))
                || rec.take(&mut m.foley, "rat_squeak", 0.0, SQUEAK_RMS, 0.7) =>
        {
            m.foley.len as f32 / fs
        }
        Rat::Squeak => {
            let call = AnimalCallSound::new(fs, "rat", "squeak", 0.0, 1.0, seed ^ 0x5351);
            m.lay(0.0, 1.0, Box::new(call));
            0.7
        }
        Rat::Squabble => {
            if !rec.take(&mut m.foley, "rat_squabble", 0.0, SQUABBLE_RMS, 1.5) {
                let a = AnimalCallSound::new(fs, "rat", "chitter", 0.8, 1.0, seed ^ 0x4348);
                let b = AnimalCallSound::new(fs, "rat", "chitter", 0.9, 0.9, seed ^ 0x4849);
                let lead = rng.range(0.08, 0.25);
                m.lay(0.0, 1.0, Box::new(a));
                m.lay(lead, 0.8, Box::new(b));
                let s = AnimalCallSound::new(fs, "rat", "squeak", 1.0, 1.0, seed ^ 0x5351);
                m.lay(rng.range(0.6, 0.9), 1.1, Box::new(s));
            }
            let run = rng.range(0.7, 1.1);
            claws(&mut m, &mut rng, 0.05, run, 22.0, 0.035, 0.3);
            // Small bodies bumping and rolling.
            for _ in 0..(2 + (rng.range(0.0, 3.0) as usize)) {
                let at = rng.range(0.1, 0.9);
                m.foley.burst(
                    at,
                    rng.range(0.03, 0.06),
                    Biquad::bandpass(fs, rng.range(250.0, 500.0), 1.0),
                    0.03,
                    0.1,
                );
                let fur = m.foley.burst(
                    at,
                    rng.range(0.05, 0.1),
                    Biquad::bandpass(fs, rng.range(3_000.0, 5_000.0), 0.8),
                    0.012,
                    0.3,
                );
                fur.grains = 0.5;
            }
            1.6
        }
        Rat::Bolt => {
            let squeaks = rng.chance(0.75);
            if squeaks && !rec.take(&mut m.foley, "rat_squeak", 0.0, SQUEAK_RMS * 1.3, 0.5) {
                let s = AnimalCallSound::new(fs, "rat", "squeak", 0.9, 0.95, seed ^ 0x424f);
                m.lay(0.0, 1.2, Box::new(s));
            }
            let run = rng.range(0.45, 0.7);
            claws(&mut m, &mut rng, 0.02, run, 28.0, 0.06, 0.85);
            0.9
        }
    };
    let len = len.max(m.foley.len as f32 / fs);
    m.len = len;
    m.foley.last(len);
    (m, len)
}

/// One rat followed.
#[derive(Debug, Clone, Copy)]
struct Followed {
    at: DVec3,
    speed: f32,
    /// When it was last still, s, and whether it has bolted since.
    last_still: f64,
    bolted: bool,
    next_gnaw: f64,
    next_squeak: f64,
}

/// The rats followed, and the pairs that squabbled last.
#[derive(Resource, Default)]
pub struct Rats {
    rats: HashMap<Entity, Followed>,
    squabbled: HashMap<(Entity, Entity), f64>,
    pub played: u64,
}

pub(crate) fn rat_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    bodies: Query<(
        Entity,
        &GlobalTransform,
        &BodyRequest,
        Option<&AnimationParams>,
    )>,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Rats>,
    mut cues: MessageWriter<AudioCue>,
) {
    let st = &mut *state;
    if !audio.is_running() || !settings.animals {
        st.rats.clear();
        return;
    }
    let now = time.elapsed_secs_f64();
    let dt = time.delta_secs().max(1e-3);
    let ears = audio.listener_position();
    // (distance, rat, where, what)
    let mut heard: Vec<(f64, Entity, DVec3, Rat)> = Vec::new();
    let mut near: Vec<(Entity, DVec3, bool)> = Vec::new();
    for (e, t, body, p) in &bodies {
        if !is_rat(&body.kind) {
            continue;
        }
        let at = t.translation();
        let mut rng = Noise::new(e.to_bits() ^ 0x5241_5453 ^ now.to_bits());
        let r = st.rats.entry(e).or_insert_with(|| Followed {
            at,
            speed: 0.0,
            last_still: now,
            bolted: false,
            next_gnaw: now + f64::from(rng.range(0.3, GNAW_EVERY_S)),
            next_squeak: now + f64::from(rng.range(2.0, SQUEAK_EVERY_S)),
        });
        let v = (at.distance(r.at) as f32 / dt).min(20.0);
        r.speed += (v - r.speed) * (dt * 10.0).min(1.0);
        r.at = at;
        let still = r.speed < STILL_MS;
        let d = at.distance(ears);
        if still {
            r.last_still = now;
            r.bolted = false;
        }
        // Off from still in a dash (not walking on and breaking into a run).
        let bolts = !r.bolted && r.speed > BOLT_MS && now - r.last_still < 0.6;
        if r.speed > BOLT_MS {
            r.bolted = true;
        }
        if d > f64::from(RATS_M + 5.0) {
            continue;
        }
        let feeding = still && p.is_some_and(|p| p.get("graze") > 0.5);
        if bolts {
            heard.push((d, e, at, Rat::Bolt));
        } else if feeding && now >= r.next_gnaw {
            // (After this run, up to 3.4 s.)
            r.next_gnaw = now + 3.5 + f64::from(rng.exp_interval(1.0 / GNAW_EVERY_S));
            if d < f64::from(GNAW_M) {
                heard.push((d, e, at, Rat::Gnaw));
            }
        } else if still && now >= r.next_squeak {
            r.next_squeak = now + f64::from(rng.exp_interval(1.0 / SQUEAK_EVERY_S).max(2.0));
            heard.push((d, e, at, Rat::Squeak));
        }
        if r.speed > BOLT_MS * 0.6 {
            // Going: its next run of gnawing a while after it settles.
            r.next_gnaw = r.next_gnaw.max(now + 1.0);
        }
        near.push((e, at, r.speed < BOLT_MS * 0.6));
    }
    // Two close together, neither running, squabble now and then.
    for i in 0..near.len() {
        for j in (i + 1)..near.len() {
            let (a, pa, ca) = near[i];
            let (b, pb, cb) = near[j];
            if !(ca && cb) || pa.distance(pb) > f64::from(SQUABBLE_M) {
                continue;
            }
            let key = if a < b { (a, b) } else { (b, a) };
            let mut rng = Noise::new(a.to_bits() ^ b.to_bits().rotate_left(17) ^ now.to_bits());
            let next = st
                .squabbled
                .entry(key)
                .or_insert_with(|| now + f64::from(rng.range(0.5, 4.0)));
            if now >= *next {
                *next = now + f64::from(SQUABBLE_EVERY_S * rng.range(0.5, 1.5));
                let mid = (pa + pb) * 0.5;
                heard.push((mid.distance(ears), a, mid, Rat::Squabble));
            }
        }
    }
    st.rats.retain(|e, _| bodies.contains(*e));
    st.squabbled
        .retain(|(a, b), _| bodies.contains(*a) && bodies.contains(*b));
    heard.sort_by(|a, b| a.0.total_cmp(&b.0));
    heard.truncate(MOST_HEARD);
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (d, e, at, what) in heard {
        if d > f64::from(what.reach()) {
            continue;
        }
        st.played += 1;
        let seed = 0x5241_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ e.to_bits();
        let (m, _) = rat_sound(fs, what, seed, &mut recordings, wait);
        let p = at + DVec3::Y * 0.05;
        let id = audio.play(m, PlayOptions::at(p).range(0.5, what.reach()).reverb(0.3));
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: what.cue().into(),
                loudness: 0.03,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    fn peak(what: Rat, seed: u64) -> (f32, f32, f32) {
        let mut rec = Recordings::default();
        let (mut m, len) = rat_sound(FS, what, seed, &mut rec, false);
        let mut buf = vec![0.0; (5.0 * FS) as usize];
        let n = m.fill(&mut buf);
        let p = buf[..n].iter().fold(0.0f32, |p, v| p.max(v.abs()));
        // Energy above 2 kHz against the whole: a rat is high and thin.
        let mut hp = Biquad::highpass(FS, 2_000.0, 0.7);
        let (mut hi, mut all) = (0.0f32, 0.0f32);
        for v in &buf[..n] {
            let h = hp.process(*v);
            hi += h * h;
            all += v * v;
        }
        (p, len, hi / all.max(1e-12))
    }

    #[test]
    fn every_rat_sound_is_short_quiet_and_high() {
        for what in [Rat::Gnaw, Rat::Squeak, Rat::Squabble, Rat::Bolt] {
            for seed in 1..6 {
                let (p, len, high) = peak(what, seed);
                assert!(p > 0.005 && p < 0.6, "{what:?} {seed} peak {p}");
                assert!(len < 4.0, "{what:?} {len}");
                assert!(high > 0.5, "{what:?} {seed} high {high}");
            }
        }
    }

    #[test]
    fn the_recorded_rats_are_short_quiet_and_each_kind_has_takes() {
        let cuts = |sp: &str| {
            takes()
                .iter()
                .filter(|t| t.species == sp)
                .map(|t| t.cuts.len())
                .sum::<usize>()
        };
        for (sp, n) in [
            ("rat_squeak", 8),
            ("rat_squabble", 8),
            ("rat_gnaw", 5),
            ("rat_sniff", 4),
        ] {
            assert!(cuts(sp) >= n, "{sp} {}", cuts(sp));
        }
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let mut rec = Recordings::with_root(root);
        for what in [Rat::Gnaw, Rat::Squeak, Rat::Squabble, Rat::Bolt] {
            for seed in 1..5 {
                let (mut m, len) = rat_sound(FS, what, seed, &mut rec, true);
                let mut buf = vec![0.0; (5.0 * FS) as usize];
                let n = m.fill(&mut buf);
                assert!(n < buf.len() && len < 4.0, "{what:?} {len}");
                let p = buf[..n].iter().fold(0.0f32, |p, v| p.max(v.abs()));
                assert!(p > 0.003 && p < 0.6, "{what:?} {seed} peak {p}");
            }
        }
    }

    #[test]
    fn a_squeak_is_a_rats_not_a_rabbits() {
        let (shape, _) = crate::animal::shape("rat", "squeak");
        assert!(shape.pitch.iter().all(|(_, hz)| *hz > 2_500.0));
        assert!(shape.secs.1 < 0.15);
        let (chitter, _) = crate::animal::shape("brown_rat", "squeal");
        assert!(chitter.repeats.0 >= 4);
        assert!(is_rat("rat") && is_rat("black_rat") && !is_rat("rabbit"));
    }
}
