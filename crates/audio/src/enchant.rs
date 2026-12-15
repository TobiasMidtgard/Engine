//! Enchanting, heard. The RPG's enchanting (`engine_rpg::enchanting`) says its moments as
//! story words, the hero the actor:
//!
//! * **enchanted**: an enchantment bound into a weapon, a garment or a vessel at the table. A
//!   hum gathers under a glassy shimmer, the air is drawn in, and it locks home with a deep
//!   thrum and a ringing chord.
//! * **unmade**: an enchanted piece broken down for what it knows: a crackle, glass shattering
//!   fine, the shimmer falling away.
//! * **enchantment_learned**: three soft glass notes rising, felt rather than placed.
//! * **recharged**: a wand or blade's charge filled: a hum swelling up, sparks quickening, a
//!   click and a soft ring when it is full.
//! * **curse_lifted**: a low dark drone that cracks and lifts in a sigh of air and a bright
//!   bell.
//! * **scroll_read** and **wand_used**: a scroll unrolled that flares and burns away as its
//!   bolt leaves, or a wand's sharp release; the bolt is the enchantment's own element
//!   (`place`: Ember edge fire, Frostbite frost, Arc storm, Radiant light), voiced as spells are
//!   ([`crate::spells`]). Where it strikes (the elemental `DamageEvent` the hero just loosed),
//!   it bursts.
//!
//! An enchanted weapon's blow carries its element too: an elemental `DamageEvent` from the
//! same striker on the same body just after a blade or a club landed flares there, small (fire
//! a whoomp, cold a crackle of frost, magic a swirl).

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::{DamageEvent, DamageKind, StoryEvent};

use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::modes;
use crate::recordings::Recordings;
use crate::spells::{Moment, SpellBurst};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Enchanting at a table is heard this far, m.
pub const TABLE_M: f32 = 25.0;
/// A wand or scroll's bolt (and where it lands) this far.
pub const BOLT_M: f32 = 45.0;
/// An enchanted blow's flare this far.
pub const FLARE_M: f32 = 25.0;
/// An elemental hit this soon after a cast (s) is the cast's bolt landing; this soon after a
/// blow, the blow's enchantment.
const MATCH_S: f64 = 0.35;
/// A bolt flies this fast, m/s: its burst waits for the distance.
const BOLT_SPEED: f64 = 40.0;

/// A moment of enchanting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Enchant {
    Bound,
    Unmade,
    Learned,
    Recharged,
    CurseLifted,
    /// A scroll read, its bolt the element (a spell look word).
    Scroll(&'static str),
    /// A wand's bolt loosed.
    Wand(&'static str),
}

impl Enchant {
    /// The moment a story word names (`place` the enchantment's id for a scroll or wand).
    pub fn of_story(kind: &str, place: &str) -> Option<Self> {
        Some(match kind {
            "enchanted" => Enchant::Bound,
            "unmade" => Enchant::Unmade,
            "enchantment_learned" => Enchant::Learned,
            "recharged" => Enchant::Recharged,
            "curse_lifted" => Enchant::CurseLifted,
            "scroll_read" => Enchant::Scroll(element(place)),
            "wand_used" => Enchant::Wand(element(place)),
            _ => return None,
        })
    }

    fn cue(self) -> &'static str {
        match self {
            Enchant::Bound => "enchant.bound",
            Enchant::Unmade => "enchant.unmade",
            Enchant::Learned => "enchant.learned",
            Enchant::Recharged => "enchant.recharged",
            Enchant::CurseLifted => "enchant.curse_lifted",
            Enchant::Scroll(_) => "enchant.scroll",
            Enchant::Wand(_) => "enchant.wand",
        }
    }

    fn gain_db(self) -> f32 {
        match self {
            Enchant::Bound => 0.0,
            Enchant::Unmade => 2.0,
            Enchant::Learned => -6.0,
            Enchant::Recharged => 3.0,
            Enchant::CurseLifted => 0.0,
            Enchant::Scroll(_) | Enchant::Wand(_) => -5.0,
        }
    }
}

/// A bolt enchantment's element, as a spell look word.
fn element(id: &str) -> &'static str {
    let id = id.to_ascii_lowercase();
    if id.contains("ember") || id.contains("fire") || id.contains("flame") {
        "fire"
    } else if id.contains("frost") || id.contains("cold") || id.contains("ice") {
        "frost"
    } else if id.contains("arc") || id.contains("storm") || id.contains("shock") {
        "storm"
    } else if id.contains("radiant") || id.contains("light") || id.contains("sun") {
        "light"
    } else {
        "arcane"
    }
}

/// A hit's element by its kind, where it has one.
fn element_of_kind(kind: DamageKind) -> Option<&'static str> {
    match kind {
        DamageKind::Fire => Some("fire"),
        DamageKind::Cold => Some("frost"),
        DamageKind::Magic => Some("arcane"),
        _ => None,
    }
}

fn physical(kind: DamageKind) -> bool {
    matches!(
        kind,
        DamageKind::Slash | DamageKind::Pierce | DamageKind::Blunt
    )
}

/// Glass struck: a thin, high, long ring.
fn glass(m: &mut MomentSound, at: f32, hz: f32, force: f32, ring_s: f32) {
    let fs = m.fs;
    m.foley.strike(
        at,
        0.0005,
        force,
        modes(
            fs,
            hz,
            &[
                (1.0, ring_s, 1.0),
                (2.32, ring_s * 0.6, 0.35),
                (4.25, ring_s * 0.3, 0.12),
            ],
        ),
    );
}

/// A shimmer: many tiny glass ticks, swelling over `len` s.
fn shimmer(m: &mut MomentSound, rng: &mut Noise, at: f32, len: f32, amp: f32, per_s: f32) {
    let n = (len * per_s) as usize;
    for k in 0..n {
        let t = at + len * (k as f32 + rng.uniform()) / n as f32;
        let swell = (std::f32::consts::PI * (t - at) / len).sin().max(0.0);
        glass(
            m,
            t,
            rng.range(2_400.0, 6_500.0),
            amp * (0.3 + 0.7 * swell) * rng.range(0.5, 1.0),
            rng.range(0.15, 0.5),
        );
    }
}

/// A rising hum: a band of noise gliding up and tightening.
fn hum(m: &mut MomentSound, at: f32, len: f32, f0: f32, f1: f32, amp: f32) {
    let fs = m.fs;
    let b = m
        .foley
        .burst(at, len, Biquad::bandpass(fs, f0, 6.0), amp, 0.85);
    b.glide = Some((f0, f1, 8.0));
    b.wobble = 3.0;
}

/// One enchanting moment, put together.
pub(crate) fn enchant_sound(
    fs: f32,
    what: Enchant,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    m.len = match what {
        Enchant::Bound => {
            // A hum gathering under a glassy shimmer, the air drawn in ...
            let root = rng.range(108.0, 116.0);
            hum(&mut m, 0.0, 1.9, 180.0, 720.0, 0.12);
            m.horn(root, 0.1, 1.6, 2.0, 0.3, 0.035, 0.25);
            shimmer(&mut m, &mut rng, 0.1, 1.8, 0.05, 14.0);
            m.foley.whoosh(0.3, 1.5, 2_600.0, 300.0, 0.08);
            // ... and it locks home: a deep thrum and a ringing chord.
            let fsr = m.fs;
            m.foley.strike(
                1.85,
                0.012,
                0.9,
                modes(
                    fsr,
                    root * 0.5,
                    &[(1.0, 0.9, 1.0), (2.0, 0.5, 0.4), (3.0, 0.3, 0.2)],
                ),
            );
            for (k, step) in [4.0f32, 6.0, 8.0, 10.08].iter().enumerate() {
                glass(
                    &mut m,
                    1.86 + k as f32 * 0.03,
                    root * step,
                    0.12 - 0.02 * k as f32,
                    2.2,
                );
            }
            m.horn(root * 2.0, 1.85, 0.05, 2.6, 1.6, 0.03, 0.5);
            4.6
        }
        Enchant::Unmade => {
            // A crackle as it gives way ...
            let fsr = m.fs;
            for k in 0..14 {
                let t = k as f32 * rng.range(0.03, 0.07);
                let b = m.foley.burst(
                    t,
                    0.03,
                    Biquad::bandpass(fsr, rng.range(2_000.0, 5_000.0), 1.0),
                    rng.range(0.04, 0.1),
                    0.1,
                );
                b.grains = 0.5;
            }
            // ... glass shattering fine ...
            for _ in 0..22 {
                let t = 0.55 + rng.range(0.0, 0.35) * rng.uniform();
                glass(
                    &mut m,
                    t,
                    rng.range(2_000.0, 7_000.0),
                    rng.range(0.03, 0.1),
                    rng.range(0.08, 0.4),
                );
            }
            m.foley.strike(
                0.55,
                0.008,
                0.5,
                modes(fsr, rng.range(70.0, 85.0), &[(1.0, 0.25, 1.0)]),
            );
            // ... the shimmer falling away.
            m.foley.whoosh(0.6, 1.4, 3_200.0, 250.0, 0.07);
            hum(&mut m, 0.6, 1.5, 900.0, 160.0, 0.06);
            2.6
        }
        Enchant::Learned => {
            let root = rng.range(520.0, 560.0);
            for (k, step) in [1.0f32, 1.25, 1.5].iter().enumerate() {
                glass(&mut m, k as f32 * 0.22, root * step, 0.16, 1.6);
            }
            shimmer(&mut m, &mut rng, 0.3, 1.2, 0.02, 10.0);
            2.2
        }
        Enchant::Recharged => {
            // A hum swelling up, sparks quickening ...
            hum(&mut m, 0.0, 1.7, 150.0, 900.0, 0.14);
            let fsr = m.fs;
            let mut t = 0.15;
            let mut gap = 0.22f32;
            while t < 1.6 {
                let b = m.foley.burst(
                    t,
                    0.02,
                    Biquad::bandpass(fsr, rng.range(3_000.0, 6_000.0), 1.2),
                    0.06,
                    0.05,
                );
                b.grains = 0.6;
                t += gap * rng.range(0.7, 1.3);
                gap = (gap * 0.85).max(0.035);
            }
            // ... a click and a soft ring when it is full.
            m.foley.strike(
                1.7,
                0.0006,
                0.25,
                modes(fsr, rng.range(2_200.0, 2_600.0), &[(1.0, 0.03, 1.0)]),
            );
            glass(&mut m, 1.72, rng.range(980.0, 1_060.0), 0.12, 1.4);
            3.2
        }
        Enchant::CurseLifted => {
            // A low dark drone ...
            let root = rng.range(52.0, 56.0);
            m.horn(root, 0.0, 0.6, 1.3, 0.15, 0.06, 0.35);
            m.horn(root * 1.41, 0.2, 0.6, 1.3, 0.15, 0.03, 0.35);
            let fsr = m.fs;
            let b = m
                .foley
                .burst(0.0, 1.3, Biquad::bandpass(fsr, 300.0, 1.5), 0.03, 0.6);
            b.wobble = 5.0;
            // ... that cracks ...
            m.foley.strike(
                1.3,
                0.0015,
                0.4,
                modes(
                    fsr,
                    rng.range(900.0, 1_200.0),
                    &[(1.0, 0.04, 1.0), (2.7, 0.02, 0.4)],
                ),
            );
            m.foley
                .strike(1.3, 0.01, 0.5, modes(fsr, 70.0, &[(1.0, 0.2, 1.0)]));
            // ... and lifts in a sigh of air and a bright bell.
            m.foley.whoosh(1.35, 1.2, 300.0, 2_400.0, 0.08);
            let hz = rng.range(760.0, 800.0);
            m.foley.strike(
                1.5,
                0.0008,
                0.18,
                modes(
                    fsr,
                    hz,
                    &[
                        (0.5, 2.6, 0.5),
                        (1.0, 2.0, 1.0),
                        (1.2, 1.6, 0.4),
                        (1.5, 1.2, 0.3),
                        (2.0, 1.0, 0.3),
                    ],
                ),
            );
            4.4
        }
        Enchant::Scroll(look) => {
            // The scroll unrolled ...
            let fsr = m.fs;
            for k in 0..5 {
                let b = m.foley.burst(
                    k as f32 * 0.05,
                    0.07,
                    Biquad::bandpass(fsr, rng.range(2_500.0, 5_500.0), 0.8),
                    0.05,
                    0.2,
                );
                b.grains = 0.4;
            }
            // ... flaring and burning away ...
            m.foley.whoosh(0.32, 0.45, 300.0, 1_400.0, 0.12);
            for _ in 0..10 {
                let t = 0.35 + rng.range(0.0, 0.5);
                let b = m.foley.burst(
                    t,
                    0.012,
                    Biquad::bandpass(fsr, rng.range(1_500.0, 4_000.0), 1.0),
                    0.06,
                    0.05,
                );
                b.grains = 0.7;
            }
            // ... as the bolt leaves.
            m.lay(
                0.45,
                1.0,
                Box::new(bolt_leaving(fs, look, seed, recordings, wait)),
            );
            1.8
        }
        Enchant::Wand(look) => {
            let fsr = m.fs;
            m.foley.strike(
                0.0,
                0.0008,
                0.3,
                modes(
                    fsr,
                    rng.range(1_600.0, 2_000.0),
                    &[(1.0, 0.05, 1.0), (2.4, 0.02, 0.3)],
                ),
            );
            m.foley.whoosh(0.0, 0.35, 500.0, 2_200.0, 0.1);
            m.lay(
                0.02,
                1.0,
                Box::new(bolt_leaving(fs, look, seed, recordings, wait)),
            );
            1.3
        }
    };
    m.foley.last(m.len);
    m
}

/// A bolt leaving the hand: its element breathed out for a moment.
fn bolt_leaving(
    fs: f32,
    look: &str,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> SpellBurst {
    SpellBurst::new(fs, look, Moment::Beam, 0.8, 0.35, seed ^ 0x424f_4c54).recorded(
        look,
        Moment::Beam,
        0.35,
        recordings,
        wait,
    )
}

/// A cast lately: who, the element, where, when (real s).
type Cast = (Entity, &'static str, DVec3, f64);

/// Enchanting lately heard.
#[derive(Resource, Default)]
pub struct Enchants {
    casts: Vec<Cast>,
    /// Blows lately landed: (striker, struck) to when (real s).
    blows: HashMap<(Entity, Entity), f64>,
    /// Bursts to come: when (real s), where, the element, how big.
    waiting: Vec<(f64, DVec3, &'static str, f32)>,
    played: u64,
}

/// Enchanting, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn enchant_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    mut hits: MessageReader<DamageEvent>,
    places: Query<&GlobalTransform>,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Enchants>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !audio.is_running() || !settings.enchanting {
        stories.clear();
        hits.clear();
        return;
    }
    let now = time.real_elapsed_secs_f64();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let ears = audio.listener_position();
    let st = &mut *state;
    let mut heard: Vec<(Enchant, Entity)> = Vec::new();
    for ev in stories.read() {
        let Some(what) = Enchant::of_story(&ev.kind, &ev.place) else {
            continue;
        };
        let Some(who) = ev.actor else { continue };
        if heard.contains(&(what, who)) {
            continue;
        }
        heard.push((what, who));
        let at = places.get(who).ok().map(|t| t.translation());
        if let (Enchant::Scroll(look) | Enchant::Wand(look), Some(at)) = (what, at) {
            st.casts.push((who, look, at, now));
        }
        st.played += 1;
        let seed = 0x454e_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let (opts, position) = if what == Enchant::Learned {
            (PlayOptions::ui().gain_db(what.gain_db()), None)
        } else {
            let Some(at) = at else { continue };
            let reach = if matches!(what, Enchant::Scroll(_) | Enchant::Wand(_)) {
                BOLT_M
            } else {
                TABLE_M
            };
            if at.distance(ears) > reach as f64 {
                continue;
            }
            (
                PlayOptions::at(at + DVec3::Y * 1.2)
                    .range(2.0, reach)
                    .gain_db(what.gain_db())
                    .reverb(0.3),
                Some(at),
            )
        };
        let sound = enchant_sound(fs, what, seed, &mut recordings, wait);
        let id = audio.play_boxed(Box::new(sound), opts);
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position,
                name: what.cue().into(),
                loudness: 0.6,
            });
        }
    }
    st.casts.retain(|c| now - c.3 < MATCH_S);
    st.blows.retain(|_, t| now - *t < MATCH_S);
    let mut burst_for: Vec<(Entity, Entity)> = Vec::new();
    for h in hits.read() {
        let Some(src) = h.source else { continue };
        if src == h.target || h.amount <= 0.0 {
            continue;
        }
        if physical(h.kind) {
            st.blows.insert((src, h.target), now);
            continue;
        }
        let Some(kind_look) = element_of_kind(h.kind) else {
            continue;
        };
        if burst_for.contains(&(src, h.target)) {
            continue;
        }
        if let Some(&(_, look, from, _)) = st.casts.iter().rev().find(|c| c.0 == src) {
            burst_for.push((src, h.target));
            let look = if look == "arcane" { kind_look } else { look };
            let flight = from.distance(h.point) / BOLT_SPEED;
            st.waiting.push((now + flight.min(1.5), h.point, look, 1.0));
        } else if st.blows.contains_key(&(src, h.target)) {
            burst_for.push((src, h.target));
            st.waiting.push((now, h.point, kind_look, 0.5));
        }
    }
    let (due, later): (Vec<_>, Vec<_>) = st.waiting.drain(..).partition(|w| w.0 <= now);
    st.waiting = later;
    for (_, at, look, scale) in due {
        let bolt = scale >= 1.0;
        let reach = if bolt { BOLT_M } else { FLARE_M };
        if at.distance(ears) > reach as f64 {
            continue;
        }
        let sound = SpellBurst::new(fs, look, Moment::Impact, scale, 0.0, audio.next_seed())
            .recorded(look, Moment::Impact, 0.0, &mut recordings, wait);
        let id = audio.play(
            sound,
            PlayOptions::at(at)
                .range(2.0, reach)
                .gain_db(if bolt { 0.0 } else { 2.0 })
                .reverb(0.35),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: if bolt {
                    "enchant.bolt_hit".into()
                } else {
                    "enchant.flare".into()
                },
                loudness: 0.6,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    #[test]
    fn every_enchanting_moment_sounds_and_ends() {
        let mut recordings = Recordings::default();
        for what in [
            Enchant::Bound,
            Enchant::Unmade,
            Enchant::Learned,
            Enchant::Recharged,
            Enchant::CurseLifted,
            Enchant::Scroll("fire"),
            Enchant::Wand("frost"),
            Enchant::Wand("storm"),
        ] {
            let mut s = enchant_sound(48_000.0, what, 9, &mut recordings, false);
            let mut x = Vec::new();
            let mut buf = vec![0.0; 1024];
            loop {
                let n = s.fill(&mut buf);
                x.extend_from_slice(&buf[..n]);
                if n < buf.len() {
                    break;
                }
            }
            let secs = x.len() as f32 / 48_000.0;
            let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            let rms = (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
            if std::env::var("ENCHANT_LEVELS").is_ok() {
                eprintln!("L {what:?} {secs:.1}s peak {peak:.3} rms {rms:.4}");
            }
            assert!((1.0..6.0).contains(&secs), "{what:?} {secs}");
            assert!(peak > 0.02 && peak < 1.0, "{what:?} peak {peak}");
        }
    }

    #[test]
    fn the_story_words_and_enchantments_name_the_moments() {
        assert_eq!(Enchant::of_story("enchanted", ""), Some(Enchant::Bound));
        assert_eq!(
            Enchant::of_story("wand_used", "frostbite"),
            Some(Enchant::Wand("frost"))
        );
        assert_eq!(
            Enchant::of_story("scroll_read", "ember_edge"),
            Some(Enchant::Scroll("fire"))
        );
        assert_eq!(
            Enchant::of_story("wand_used", "arc"),
            Some(Enchant::Wand("storm"))
        );
        assert_eq!(
            Enchant::of_story("scroll_read", "radiant"),
            Some(Enchant::Scroll("light"))
        );
        assert_eq!(Enchant::of_story("fell_ill", ""), None);
    }
}
