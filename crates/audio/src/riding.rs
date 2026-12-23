//! Riding a horse (the RPG's horses): getting up and down, the tack as it goes, the whistle.
//!
//! * **Mounting** (trigger `mount` on the rider, about 0.9 s): a foot in the stirrup with the
//!   iron clinking and the leather taking the weight, the swing up, and the saddle creaking as
//!   the rider settles into it, the bridle jingling as the horse takes the weight.
//! * **Dismounting** (trigger `dismount`, about 0.8 s): the saddle creaking as the rider swings
//!   off, the boots landing, the stirrup knocking back against the horse's side.
//! * **Whistling** (trigger `whistle`): a loud two-finger whistle, rising and falling, heard a
//!   long way off.
//! * **Ridden** (from a mount to the dismount, the horse the rider sits on): every stride the
//!   saddle creaks and the bit and buckles jingle, gently at a walk, in a bouncing double beat
//!   at a trot, rolling at a canter and hard at a gallop; stood still, a creak and a jingle now
//!   and then as rider and horse shift; at the canter and gallop the horse blows a breath out
//!   through its nostrils every stride. The gait is the one the game shows the rider in
//!   (`ride_gait` while `ride` is up, as the RPG's horses set it), else from how fast the horse
//!   goes. Any of the animation module's horse kinds can be ridden (a fjord, a konik, a
//!   mare..). The hooves are the footsteps' own.
//!
//! From recordings where the takes are in (`assets/audio/riding.json`: `saddle_creak`,
//! `tack_jingle`, `mount`, `finger_whistle`), synthesized otherwise.

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger, BodyRequest};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Getting up or down heard within this, m.
pub const MOUNT_M: f32 = 18.0;
/// The tack heard within this, m.
pub const TACK_M: f32 = 22.0;
/// A whistle heard within this, m.
pub const WHISTLE_M: f32 = 140.0;
/// A rider sits on the nearest horse within this of them, m (across).
const ON_HORSE_M: f64 = 2.5;

/// Recorded takes: `saddle_creak` (saddle leather creaking), `tack_jingle` (bit and buckles),
/// `mount` (sitting down into a saddle), `finger_whistle` (a loud whistle to call a horse).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/riding.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/riding.json: {e}");
                Vec::new()
            })
    })
}

/// Whether a body of `kind` can be ridden.
pub fn rideable(kind: &str) -> bool {
    // The animation module's horse kinds (`build::horse::KINDS`), and the other mounts.
    matches!(
        kind,
        "horse"
            | "mare"
            | "stallion"
            | "gelding"
            | "pony"
            | "wild_horse"
            | "przewalski"
            | "przewalskis_horse"
            | "takhi"
            | "konik"
            | "fjord"
            | "fjord_horse"
            | "dun_horse"
            | "warhorse"
            | "cob"
            | "mule"
            | "donkey"
    )
}

/// How a ridden horse is going.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Gait {
    Stand,
    Walk,
    Trot,
    Canter,
    Gallop,
}

impl Gait {
    /// The gait at `speed` m/s (the RPG's horses: walk 1.5-1.7, trot 3.2-3.9, canter 5.4-7,
    /// gallop 8.2-11.8).
    pub fn of(speed: f32) -> Self {
        match speed {
            s if s < 0.4 => Gait::Stand,
            s if s < 2.5 => Gait::Walk,
            s if s < 4.7 => Gait::Trot,
            s if s < 7.7 => Gait::Canter,
            _ => Gait::Gallop,
        }
    }

    /// From a gait's index, 0 (stood) to 4 (a gallop).
    pub fn of_index(i: i32) -> Self {
        match i {
            i if i <= 0 => Gait::Stand,
            1 => Gait::Walk,
            2 => Gait::Trot,
            3 => Gait::Canter,
            _ => Gait::Gallop,
        }
    }

    /// Strides a second (stood still: how often rider and horse shift).
    fn strides_hz(self) -> f32 {
        match self {
            Gait::Stand => 0.25,
            Gait::Walk => 0.95,
            Gait::Trot => 1.4,
            Gait::Canter => 1.75,
            Gait::Gallop => 2.3,
        }
    }

    /// How hard the tack is worked, 0..1.
    fn vigour(self) -> f32 {
        match self {
            Gait::Stand => 0.35,
            Gait::Walk => 0.45,
            Gait::Trot => 0.7,
            Gait::Canter => 0.85,
            Gait::Gallop => 1.0,
        }
    }
}

/// One moment of riding heard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ride {
    Mount,
    Dismount,
    Whistle,
    /// One stride's tack.
    Stride(Gait),
}

impl Ride {
    pub fn of_trigger(name: &str) -> Option<Self> {
        match name {
            "mount" => Some(Ride::Mount),
            "dismount" => Some(Ride::Dismount),
            "whistle" => Some(Ride::Whistle),
            _ => None,
        }
    }

    fn cue(self) -> &'static str {
        match self {
            Ride::Mount => "riding.mount",
            Ride::Dismount => "riding.dismount",
            Ride::Whistle => "riding.whistle",
            Ride::Stride(_) => "riding.tack",
        }
    }
}

/// A horse's breath at the canter and gallop, one a stride (its breathing locks to its
/// stride): blown hard out through the nostrils, fluttering.
fn blow(f: &mut Foley, rng: &mut Noise, at: f32, len: f32, vigour: f32) {
    let fs = f.fs;
    let b = f.burst(
        at,
        len,
        Biquad::bandpass(fs, rng.range(450.0, 650.0), 0.9),
        0.12 * vigour,
        0.03,
    );
    // The soft nostrils fluttering in the rush of air.
    b.wobble = rng.range(25.0, 35.0);
    let b = f.burst(
        at,
        len * 0.7,
        Biquad::bandpass(fs, rng.range(1_500.0, 2_200.0), 1.2),
        0.035 * vigour,
        0.02,
    );
    b.grains = 0.3;
}

/// Saddle leather creaking for `len` s.
fn creak(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, len: f32, amp: f32) {
    if rec.take(f, "saddle_creak", at, 0.06 * amp, len) {
        return;
    }
    let fs = f.fs;
    let hz = rng.range(260.0, 520.0);
    let c = f.burst(
        at,
        len,
        Biquad::bandpass(fs, hz, 5.0),
        0.05 * amp,
        len * 0.3,
    );
    c.grains = 0.9;
    c.glide = Some((hz, hz * rng.range(0.7, 1.3), 5.0));
}

/// The bit, rings and buckles jingling.
fn jingle(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, len: f32, amp: f32) {
    if rec.take(f, "tack_jingle", at, 0.04 * amp, len) {
        return;
    }
    let fs = f.fs;
    for _ in 0..(3.0 + 4.0 * amp) as usize {
        let t = at + rng.range(0.0, len * 0.8);
        f.strike(
            t,
            0.0003,
            0.05 * amp * rng.range(0.5, 1.0),
            modes(
                fs,
                rng.range(3_200.0, 5_200.0),
                &[(1.0, 0.12, 1.0), (1.52, 0.08, 0.5), (2.37, 0.05, 0.3)],
            ),
        );
    }
}

/// A two-finger whistle: a breathy tone sliding up, held, and dropping away.
fn whistle(f: &mut Foley, rng: &mut Noise) -> f32 {
    let fs = f.fs;
    let lo = rng.range(1_900.0, 2_300.0);
    let hi = lo * rng.range(1.35, 1.55);
    let a = f.burst(0.0, 0.25, Biquad::bandpass(fs, lo, 40.0), 0.6, 0.04);
    a.glide = Some((lo, hi, 40.0));
    let b = f.burst(0.22, 0.35, Biquad::bandpass(fs, hi, 40.0), 0.6, 0.02);
    b.wobble = rng.range(4.0, 6.0);
    let c = f.burst(0.55, 0.25, Biquad::bandpass(fs, hi, 40.0), 0.5, 0.02);
    c.glide = Some((hi, lo * 0.9, 40.0));
    // Breath through the fingers.
    f.burst(0.0, 0.8, Biquad::bandpass(fs, hi, 1.5), 0.02, 0.05);
    0.85
}

/// One moment of riding, and how long it lasts (s).
pub(crate) fn ride_sound(
    fs: f32,
    ride: Ride,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> (Foley, f32) {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5249_4445));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5341_444c),
    };
    let len = match ride {
        Ride::Mount => {
            // A foot in the stirrup: the iron clinks, the leather takes the weight ...
            jingle(&mut f, &mut rng, &mut rec, 0.0, 0.25, 0.6);
            creak(&mut f, &mut rng, &mut rec, 0.08, 0.3, 0.8);
            // ... the swing up, the cloak and leg over ...
            f.whoosh(0.3, 0.3, 500.0, 1_100.0, 0.03);
            // ... and settling into the saddle.
            if !rec.take(&mut f, "mount", 0.55, 0.08, 0.8) {
                creak(&mut f, &mut rng, &mut rec, 0.6, 0.45, 1.0);
                f.burst(0.6, 0.06, Biquad::lowpass(fs, 220.0, 0.8), 0.12, 0.01);
            }
            jingle(&mut f, &mut rng, &mut rec, 0.75, 0.4, 0.7);
            1.4
        }
        Ride::Dismount => {
            creak(&mut f, &mut rng, &mut rec, 0.0, 0.35, 1.0);
            f.whoosh(0.15, 0.3, 1_000.0, 500.0, 0.03);
            // The boots landing ...
            let t = 0.55;
            f.burst(t, 0.05, Biquad::lowpass(fs, 180.0, 0.8), 0.15, 0.004);
            let s = f.burst(t, 0.08, Biquad::bandpass(fs, 900.0, 0.8), 0.06, 0.004);
            s.grains = 0.5;
            // ... and the stirrup knocking back against the horse.
            jingle(&mut f, &mut rng, &mut rec, t + 0.05, 0.35, 0.6);
            1.1
        }
        Ride::Whistle => {
            if rec.take(&mut f, "finger_whistle", 0.0, 0.12, 1.4) {
                1.4
            } else {
                whistle(&mut f, &mut rng)
            }
        }
        Ride::Stride(gait) => {
            let v = gait.vigour();
            let stride = 1.0 / gait.strides_hz();
            match gait {
                Gait::Stand => {
                    // Rider or horse shifting: one or the other.
                    if rng.next_u32().is_multiple_of(2) {
                        creak(&mut f, &mut rng, &mut rec, 0.0, 0.4, v);
                    } else {
                        jingle(&mut f, &mut rng, &mut rec, 0.0, 0.5, v);
                    }
                    0.6
                }
                Gait::Trot => {
                    // The rider rising and sitting: two creaks a stride, the bit bouncing.
                    creak(&mut f, &mut rng, &mut rec, 0.0, stride * 0.35, v);
                    creak(
                        &mut f,
                        &mut rng,
                        &mut rec,
                        stride * 0.5,
                        stride * 0.35,
                        v * 0.8,
                    );
                    jingle(&mut f, &mut rng, &mut rec, 0.02, stride * 0.4, v);
                    jingle(
                        &mut f,
                        &mut rng,
                        &mut rec,
                        stride * 0.52,
                        stride * 0.3,
                        v * 0.7,
                    );
                    stride
                }
                _ => {
                    creak(&mut f, &mut rng, &mut rec, 0.0, stride * 0.5, v);
                    jingle(&mut f, &mut rng, &mut rec, stride * 0.1, stride * 0.6, v);
                    if matches!(gait, Gait::Canter | Gait::Gallop) {
                        blow(&mut f, &mut rng, stride * 0.55, stride * 0.4, v);
                    }
                    stride
                }
            }
        }
    };
    f.last(len + 0.15);
    (f, len)
}

/// A rider up, the horse they sit on, and when the next stride's tack is due.
struct Riding {
    horse: Option<Entity>,
    next: f64,
}

/// A horse's way: where it was, and how fast it goes (smoothed).
struct Pace {
    at: DVec3,
    speed: f32,
}

/// The riders up.
#[derive(Resource, Default)]
pub struct Riders {
    up: HashMap<Entity, Riding>,
    pace: HashMap<Entity, Pace>,
    played: u64,
}

impl Riders {
    /// Whether someone sits on `horse` now.
    pub fn is_ridden(&self, horse: Entity) -> bool {
        self.up.values().any(|r| r.horse == Some(horse))
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn riding_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    bodies: Query<(
        Entity,
        &GlobalTransform,
        Option<&BodyRequest>,
        Option<&AnimationParams>,
    )>,
    mut state: ResMut<Riders>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let dt = time.delta_secs().max(1e-4);
    let st = &mut *state;
    let mut moments: Vec<(DVec3, Ride)> = Vec::new();
    for t in triggers.read() {
        let Some(ride) = Ride::of_trigger(&t.name) else {
            continue;
        };
        let Ok((_, at, _, _)) = bodies.get(t.entity) else {
            continue;
        };
        match ride {
            Ride::Mount => {
                st.up.insert(
                    t.entity,
                    Riding {
                        horse: None,
                        next: now + 1.0,
                    },
                );
            }
            Ride::Dismount => {
                st.up.remove(&t.entity);
            }
            _ => {}
        }
        moments.push((at.translation() + DVec3::Y * 1.0, ride));
    }
    // How fast each horse goes.
    for (e, t, body, _) in &bodies {
        if !body.is_some_and(|b| rideable(&b.kind)) {
            continue;
        }
        let at = t.translation();
        let pace = st.pace.entry(e).or_insert(Pace { at, speed: 0.0 });
        let d = DVec3::new(at.x - pace.at.x, 0.0, at.z - pace.at.z).length() as f32;
        let v = (d / dt).min(25.0);
        let k = (dt / 0.3).min(1.0);
        pace.speed += (v - pace.speed) * k;
        pace.at = at;
    }
    st.pace.retain(|e, _| bodies.contains(*e));
    st.up.retain(|e, _| bodies.contains(*e));
    // Each rider's horse, and its tack each stride.
    for (rider, riding) in st.up.iter_mut() {
        let Ok((_, rt, _, seat)) = bodies.get(*rider) else {
            continue;
        };
        let r = rt.translation();
        let horse = riding.horse.filter(|h| bodies.contains(*h)).or_else(|| {
            st.pace
                .iter()
                .map(|(h, p)| (*h, DVec3::new(p.at.x - r.x, 0.0, p.at.z - r.z).length()))
                .filter(|(_, d)| *d < ON_HORSE_M)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(h, _)| h)
        });
        riding.horse = horse;
        let Some(h) = horse else { continue };
        let Some(p) = st.pace.get(&h) else { continue };
        if now < riding.next {
            continue;
        }
        // The gait the game shows the rider in (`ride_gait`, 0 stand to 4 gallop), else the
        // horse's own speed.
        let gait = match seat.filter(|s| s.get("ride") > 0.5) {
            Some(s) => Gait::of_index(s.get("ride_gait").round() as i32),
            None => Gait::of(p.speed),
        };
        let mut rng = Noise::new(h.to_bits() ^ (now * 1000.0) as u64);
        let jitter = if gait == Gait::Stand {
            rng.range(0.4, 1.8)
        } else {
            rng.range(0.95, 1.05)
        };
        riding.next = now + f64::from(jitter / gait.strides_hz());
        moments.push((p.at + DVec3::Y * 1.3, Ride::Stride(gait)));
    }
    if !audio.is_running() || !settings.riding {
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (at, ride) in moments {
        let reach = match ride {
            Ride::Whistle => WHISTLE_M,
            Ride::Stride(_) => TACK_M,
            _ => MOUNT_M,
        };
        if at.distance(ears) > f64::from(reach) {
            continue;
        }
        st.played += 1;
        let seed = 0x5249_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let (f, _) = ride_sound(fs, ride, seed, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(at)
                .range(1.0, reach)
                .gain_db(match ride {
                    Ride::Whistle => 2.0,
                    Ride::Stride(_) => 0.0,
                    _ => 3.0,
                })
                .reverb(0.15)
                .outdoors(),
        );
        if !id.is_none() && !matches!(ride, Ride::Stride(Gait::Stand)) {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: ride.cue().into(),
                loudness: match ride {
                    Ride::Whistle => 0.6,
                    _ => 0.08,
                },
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
    fn gaits_are_told_from_speed_and_moments_from_triggers() {
        assert_eq!(Gait::of(0.0), Gait::Stand);
        assert_eq!(Gait::of(1.6), Gait::Walk);
        assert_eq!(Gait::of(3.5), Gait::Trot);
        assert_eq!(Gait::of(6.0), Gait::Canter);
        assert_eq!(Gait::of(10.0), Gait::Gallop);
        assert_eq!(Ride::of_trigger("mount"), Some(Ride::Mount));
        assert_eq!(Ride::of_trigger("whistle"), Some(Ride::Whistle));
        assert_eq!(Ride::of_trigger("sit"), None);
        assert!(rideable("pony") && rideable("fjord") && !rideable("dog"));
        assert_eq!(Gait::of_index(2), Gait::Trot);
    }

    #[test]
    fn every_moment_is_heard_and_none_clip() {
        let mut rec = Recordings::default();
        let mut run = |r: Ride| {
            let (mut f, _) = ride_sound(FS, r, 4, &mut rec, false);
            let mut buf = vec![0.0f32; (3.0 * FS) as usize];
            let n = f.fill(&mut buf);
            let peak = buf[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.005 && peak < 0.99, "{r:?} {peak}");
        };
        for r in [Ride::Mount, Ride::Dismount, Ride::Whistle] {
            run(r);
        }
        for g in [
            Gait::Stand,
            Gait::Walk,
            Gait::Trot,
            Gait::Canter,
            Gait::Gallop,
        ] {
            run(Ride::Stride(g));
        }
    }
}
