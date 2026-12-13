//! Weddings, from the townsfolk's story events and the guests' animation triggers
//! (`crates/npc` `wedding.rs`):
//!
//! * `wedded` (the couple, as the vows are made): the church's bells ring out, a peal on six
//!   bells, rounds and then plain hunting (each bell moving a place each row, the changes
//!   English ringers have rung since the seventeenth century), for [`PEAL_S`] seconds.
//! * The ring given (trigger `give_ring`): a small clink.
//! * The guests' cheer (trigger `cheer`, all together): a crowd's hurrah.
//! * The grain (event `shower`, the target the one showered): a patter of grain on hair and
//!   shoulders and the ground about.
//! * The toast on the green (trigger `toast`, all together): cups knocked and a "hey!".
//! * The feast (event `feast`, the couple, amount the party): for NPC AI's 45 s on the green,
//!   a pipe and tabor playing at the ring's edge, the party's chatter and laughter, cups
//!   knocked down on the boards and knives on trenchers, and a few calling out to the couple.
//!
//! The vows, the blessing and the hurrahs are the townsfolk's barks (`speech.rs`).

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::AnimationTrigger;

use crate::babble::{Babble, VoiceProfile};
use crate::bells::{Bell, BellKind, BellSound, Ringing};
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::funeral::{Bells, Named, church_bell};
use crate::merry::{Band, CheerCrowd, GreenMusic, Toast, branle};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// The peal rings this long, seconds.
pub const PEAL_S: f32 = 75.0;
/// Bells in the ring.
const BELLS: usize = 6;
/// A stroke every this many seconds (about two seconds a row of six, with the handstroke gap).
const STROKE_S: f32 = 0.27;
/// The tenor's (the heaviest bell's) mass, kilograms.
const TENOR_KG: f32 = 650.0;
/// The cheer lasts this long before it dies down, seconds.
const CHEER_S: f64 = 3.0;
/// The feast lasts this long (NPC AI's `FEAST_S`), seconds.
pub const FEAST_S: f32 = 45.0;
/// The feast heard within this, meters.
pub const FEAST_M: f32 = 60.0;
/// What the feasters call out to the couple and to each other.
const FEAST_CALLS: [&str; 8] = [
    "Long life to them!",
    "More ale here!",
    "Pass the bread down.",
    "A kiss! A kiss!",
    "To the bride!",
    "Who baked this? Lovely.",
    "Another cup for the groom!",
    "Health and many children!",
];

/// A ring of bells rung in rounds and changes.
pub struct Peal {
    fs: f32,
    bells: Vec<Option<BellSound>>,
    masses: [f32; BELLS],
    seed: u64,
    /// The row being rung (bell numbers, treble 0 .. tenor 5) and how far into it.
    row: [usize; BELLS],
    rows: u32,
    place: usize,
    next: u32,
    t: u32,
    stop: u32,
    end: u32,
    rng: Noise,
    scratch: Vec<f32>,
    tmp: Vec<f32>,
}

impl Peal {
    pub fn new(fs: f32, seed: u64, secs: f32) -> Self {
        // A major scale down from the treble: the nominal falls as the cube root of the mass.
        let semis = [9.0f32, 7.0, 5.0, 4.0, 2.0, 0.0];
        let masses = semis.map(|s| TENOR_KG * 2f32.powf(-s * 3.0 / 12.0));
        Self {
            fs,
            bells: (0..BELLS).map(|_| None).collect(),
            masses,
            seed,
            row: [0, 1, 2, 3, 4, 5],
            rows: 0,
            place: 0,
            next: 0,
            t: 0,
            stop: (secs * fs) as u32,
            end: ((secs + 8.0) * fs) as u32,
            rng: Noise::new(seed | 1),
            scratch: Vec::new(),
            tmp: Vec::new(),
        }
    }

    /// The next row: rounds for a few rows, then plain hunting (swap 1-2 3-4 5-6, then 2-3
    /// 4-5, by turns), back to rounds when it comes round.
    fn change(&mut self) {
        self.rows += 1;
        if self.rows < 4 {
            return;
        }
        let k = self.rows - 4;
        let start = if k.is_multiple_of(2) { 0 } else { 1 };
        let mut i = start;
        while i + 1 < BELLS {
            self.row.swap(i, i + 1);
            i += 2;
        }
    }

    fn strike(&mut self, bell: usize) {
        let force = self.rng.range(0.75, 1.0);
        let b = &mut self.bells[bell];
        match b {
            Some(s) => s.strike(force),
            None => {
                let mut s = BellSound::new(
                    self.fs,
                    Bell {
                        kind: BellKind::Tower,
                        mass_kg: self.masses[bell],
                        hours: false,
                    },
                    Ringing::Once,
                    self.seed.wrapping_add(bell as u64 * 7919),
                );
                s.strike(force);
                *b = Some(s);
            }
        }
    }
}

impl Sound for Peal {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let n = out.len().min(self.end.saturating_sub(self.t) as usize);
        out[..n].fill(0.0);
        let mut i = 0;
        while i < n {
            // Up to the next stroke.
            let until = if self.t < self.stop {
                (self.next.saturating_sub(self.t) as usize).min(n - i)
            } else {
                n - i
            };
            if until == 0 {
                let bell = self.row[self.place];
                self.strike(bell);
                self.place += 1;
                let mut gap = STROKE_S * self.rng.range(0.96, 1.04);
                if self.place == BELLS {
                    self.place = 0;
                    self.change();
                    // The handstroke gap: a beat's rest before every other row.
                    if self.rows.is_multiple_of(2) {
                        gap += STROKE_S;
                    }
                }
                self.next = self.t + (gap * self.fs) as u32;
                continue;
            }
            self.scratch.clear();
            self.scratch.resize(until, 0.0);
            for b in self.bells.iter_mut().flatten() {
                self.tmp.clear();
                self.tmp.resize(until, 0.0);
                let got = b.fill(&mut self.tmp);
                for (s, v) in self.scratch.iter_mut().zip(&self.tmp[..got]) {
                    *s += v;
                }
            }
            for (o, s) in out[i..i + until].iter_mut().zip(&self.scratch) {
                *o = s * 0.4;
            }
            i += until;
            self.t += until as u32;
        }
        n
    }
}

/// A small clink: a ring given.
fn ring_given(fs: f32, seed: u64) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5249_4E47));
    f.strike(
        0.0,
        0.0002,
        0.25,
        modes(
            fs,
            rng.range(3_800.0, 4_800.0),
            &[(1.0, 0.25, 1.0), (2.4, 0.15, 0.4)],
        ),
    );
    f.last(0.6);
    f
}

/// A handful of grain over someone: a patter on hair and shoulders, then on the ground.
fn grain(fs: f32, seed: u64) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4752_4149));
    let b = f.burst(0.0, 0.35, Biquad::bandpass(fs, 4_500.0, 0.9), 0.18, 0.1);
    b.grains = 0.93;
    let b = f.burst(0.25, 0.5, Biquad::bandpass(fs, 2_600.0, 0.8), 0.12, 0.2);
    b.grains = 0.95;
    for _ in 0..12 {
        f.strike(
            rng.range(0.05, 0.7),
            0.0002,
            rng.range(0.03, 0.1),
            modes(fs, rng.range(2_500.0, 6_000.0), &[(1.0, 0.01, 1.0)]),
        );
    }
    f.last(0.9);
    f
}

/// What the weddings have going.
#[derive(Resource, Default)]
pub(crate) struct Weddings {
    /// The feasts' music, and when it ends.
    feasts: Vec<(VoiceId, f64)>,
    /// Cheers dying down when.
    cheers: Vec<(VoiceId, f64)>,
    /// Moments lately heard (the guests are sent each together): what, where, when.
    lately: Vec<(&'static str, DVec3, f64)>,
    /// The last patter of grain on each of the couple.
    showered: Vec<(Entity, f64)>,
}

/// The feast at the table on the green for `secs`: the party talking all at once, laughing
/// now and then, cups knocked down on the boards, knives on trenchers. `guests` sets how
/// busy it is.
pub(crate) fn feast_bed(
    fs: f32,
    seed: u64,
    secs: f32,
    guests: usize,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4645_4153));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5441_424c),
    };
    let busy = (guests.max(4) as f32 / 12.0).sqrt().clamp(0.6, 1.6);
    // The talk: murmur after murmur, overlapping, for the whole feast.
    let mut at = 0.0;
    while at < secs - 1.0 {
        if !rec.take(&mut f, "crowd_murmur", at, 0.03 * busy, 3.2) {
            let s = f.burst(at, 3.2, Biquad::bandpass(fs, 480.0, 1.6), 0.05 * busy, 0.3);
            s.wobble = 6.0;
            s.grains = 0.1;
        }
        at += rng.range(2.1, 2.5);
    }
    // Laughter at a joke now and then.
    let mut at = rng.range(3.0, 6.0);
    while at < secs - 3.0 {
        rec.take(&mut f, "crowd_laugh", at, 0.035 * busy, 3.0);
        at += rng.range(7.0, 12.0);
    }
    // Cups set down: turned wood on the boards, now and then pewter.
    let mut at = rng.range(0.2, 1.0);
    while at < secs - 0.5 {
        if rng.chance(0.3) {
            let hz = rng.range(2_000.0, 2_900.0);
            f.strike(
                at,
                0.0004,
                rng.range(0.05, 0.1),
                modes(
                    fs,
                    hz,
                    &[(1.0, 0.18, 1.0), (2.32, 0.1, 0.5), (4.25, 0.05, 0.3)],
                ),
            );
        } else {
            let hz = rng.range(420.0, 650.0);
            f.strike(
                at,
                0.001,
                rng.range(0.12, 0.25),
                modes(
                    fs,
                    hz,
                    &[(1.0, 0.04, 1.0), (2.6, 0.025, 0.5), (4.3, 0.015, 0.3)],
                ),
            );
        }
        at += rng.exp_interval(1.1 * busy).max(0.15);
    }
    // Knives on wooden trenchers.
    let mut at = rng.range(0.5, 2.0);
    while at < secs - 0.5 {
        let n = rng.range(1.0, 4.0) as usize;
        for k in 0..n {
            let s = f.burst(
                at + 0.18 * k as f32,
                rng.range(0.08, 0.14),
                Biquad::bandpass(fs, rng.range(2_800.0, 4_200.0), 1.2),
                0.025,
                0.2,
            );
            s.grains = 0.6;
        }
        at += rng.range(2.0, 5.0);
    }
    f.last(secs);
    f
}

/// A sound to play: what, where, the sound, its near and far, whether it is a cheer.
type Heard = (&'static str, DVec3, Box<dyn Sound>, f32, f32, bool);

#[allow(clippy::too_many_arguments)]
pub(crate) fn wedding_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    mut triggers: MessageReader<AnimationTrigger>,
    places: Query<&GlobalTransform>,
    bells: Bells,
    named: Named,
    mut state: ResMut<Weddings>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    if !audio.is_running() || !settings.weddings {
        stories.clear();
        triggers.clear();
        return;
    }
    let state = &mut *state;
    let listener = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let pos = |e: Option<Entity>| e.and_then(|e| places.get(e).ok()).map(|t| t.translation());
    let mut heard: Vec<Heard> = Vec::new();
    for s in stories.read() {
        match s.kind.as_str() {
            "wedded" => {
                let Some(from) = pos(s.actor) else { continue };
                let (_, at) = church_bell(from, &bells, &named);
                let seed = audio.next_seed();
                heard.push((
                    "wedding.peal",
                    at,
                    Box::new(Peal::new(fs, seed, PEAL_S)),
                    30.0,
                    900.0,
                    false,
                ));
            }
            "feast" => {
                let Some(at) = pos(s.actor) else { continue };
                if at.distance(listener) > FEAST_M as f64 {
                    continue;
                }
                let guests = (s.amount.max(0.0) as usize).max(4);
                let seed = audio.next_seed();
                let mut rng = Noise::new(seed | 1);
                // The table round the couple.
                heard.push((
                    "wedding.feast",
                    at,
                    Box::new(feast_bed(fs, seed, FEAST_S, guests, &mut recordings, wait)),
                    3.0,
                    FEAST_M,
                    false,
                ));
                // The music at the ring's edge, a branle on pipe and tabor.
                let side = rng.range(0.0, std::f32::consts::TAU);
                let off = DVec3::new(side.cos() as f64, 0.0, side.sin() as f64) * 4.0;
                let tune = (seed % 3) as usize;
                let mut m =
                    GreenMusic::new(fs, Band::PipeAndTabor, branle(tune), 0.0, seed ^ 0xFEA5);
                m.set_param("clappers", (guests / 4).min(4) as f32);
                let id = audio.play_boxed(
                    Box::new(m),
                    PlayOptions::at(at + off)
                        .range(3.0, Band::PipeAndTabor.reach_m().min(120.0))
                        .gain_db(-9.0)
                        .reverb(0.2),
                );
                if !id.is_none() {
                    state.feasts.push((id, now + FEAST_S as f64 - 1.5));
                    cues.write(AudioCue {
                        voice: id,
                        position: Some(at + off),
                        name: "wedding.feast_music".into(),
                        loudness: 0.4,
                    });
                }
                // A few calling out.
                for k in 0..4u64 {
                    let v = seed.wrapping_add(k * 0x9E37_79B9);
                    let a = rng.range(0.0, std::f32::consts::TAU);
                    let p = at + DVec3::new(a.cos() as f64, 1.6, a.sin() as f64) * 2.8;
                    let text = FEAST_CALLS[(v as usize >> 7) % FEAST_CALLS.len()];
                    let profile = VoiceProfile::from_name(&format!("guest {v}"));
                    let id = audio.play_boxed(
                        Box::new(Babble::new(fs, text, profile, "happy", v)),
                        PlayOptions::at(p)
                            .range(2.0, 40.0)
                            .gain_db(-4.0)
                            .delay(10.0 + k as f32 * 8.0 + rng.range(0.0, 4.0)),
                    );
                    if !id.is_none() {
                        cues.write(AudioCue {
                            voice: id,
                            position: Some(p),
                            name: "wedding.feast_call".into(),
                            loudness: 0.3,
                        });
                    }
                }
            }
            "shower" => {
                let Some(e) = s.target else { continue };
                let Some(at) = pos(Some(e)) else { continue };
                if state.showered.iter().any(|(x, t)| *x == e && now - t < 0.3) {
                    continue;
                }
                state.showered.retain(|(x, _)| *x != e);
                state.showered.push((e, now));
                let seed = audio.next_seed();
                heard.push((
                    "wedding.grain",
                    at + DVec3::Y * 0.5,
                    Box::new(grain(fs, seed)),
                    1.0,
                    12.0,
                    false,
                ));
            }
            _ => {}
        }
    }
    state.showered.retain(|(_, t)| now - t < 2.0);
    let mut cheering: Vec<DVec3> = Vec::new();
    let mut toasting: Vec<DVec3> = Vec::new();
    for t in triggers.read() {
        let Some(at) = pos(Some(t.entity)) else {
            continue;
        };
        match t.name.as_str() {
            "give_ring" => {
                let seed = audio.next_seed();
                heard.push((
                    "wedding.ring",
                    at + DVec3::Y * 0.2,
                    Box::new(ring_given(fs, seed)),
                    1.0,
                    12.0,
                    false,
                ));
            }
            "cheer" => cheering.push(at),
            "toast" => toasting.push(at),
            _ => {}
        }
    }
    for (what, all) in [("wedding.cheer", cheering), ("wedding.toast", toasting)] {
        if all.is_empty() {
            continue;
        }
        let mid = all.iter().fold(DVec3::ZERO, |s, p| s + *p) / all.len() as f64;
        if state
            .lately
            .iter()
            .any(|(k, p, w)| *k == what && p.distance(mid) < 15.0 && now - w < 3.0)
        {
            continue;
        }
        state.lately.push((what, mid, now));
        let seed = audio.next_seed();
        if what == "wedding.cheer" {
            let mut c = CheerCrowd::new(fs, seed);
            c.set_param("people", all.len().max(4) as f32);
            c.set_param("excite", 1.0);
            c.set_param("ooh", 1.0);
            heard.push((what, mid, Box::new(c), 3.0, 70.0, true));
        } else {
            heard.push((
                what,
                mid,
                Box::new(Toast::new(fs, all.len().max(4), seed)),
                2.0,
                40.0,
                false,
            ));
        }
    }
    state.lately.retain(|(_, _, w)| now - w < 3.0);
    // The feast's music stops at the end of the feast.
    state.feasts.retain(|(id, until)| {
        let going = now < *until;
        if !going {
            audio.set_param(*id, "end", 1.0);
        }
        going
    });
    // Cheers die down.
    state.cheers.retain(|(id, until)| {
        let going = now < *until;
        if !going {
            audio.set_param(*id, "end", 1.0);
        }
        going
    });
    for (what, at, sound, near, far, cheer) in heard {
        if at.distance(listener) > far as f64 {
            continue;
        }
        let id = audio.play_boxed(sound, PlayOptions::at(at).range(near, far).reverb(0.3));
        if id.is_none() {
            continue;
        }
        if cheer {
            state.cheers.push((id, now + CHEER_S));
        }
        cues.write(AudioCue {
            voice: id,
            position: Some(at),
            name: what.into(),
            loudness: 0.5,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_feast_is_talk_cups_and_laughter_all_through() {
        let fs = 48_000.0;
        let mut rec = Recordings::default();
        let mut f = feast_bed(fs, 5, 20.0, 16, &mut rec, false);
        let mut out = vec![0.0; (fs * 22.0) as usize];
        let n = f.fill(&mut out);
        assert!((n as f32 / fs - 20.0).abs() < 0.5, "{}", n as f32 / fs);
        // Never a quiet second, never clipping.
        for (k, s) in out[..n].chunks(fs as usize).enumerate() {
            let r = (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt();
            assert!(r > 0.004 && r < 0.3, "second {k}: {r}");
        }
    }

    #[test]
    fn the_peal_rings_rounds_then_changes_and_rings_out() {
        let fs = 48_000.0;
        let mut p = Peal::new(fs, 3, 10.0);
        let mut out = vec![0.0; (fs * 20.0) as usize];
        let n = p.fill(&mut out);
        let secs = n as f32 / fs;
        assert!((secs - 18.0).abs() < 0.1, "{secs}");
        let peak = out[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.1 && peak < 1.0, "{peak}");
        // Rounds, then the bells move: the row is no longer in order.
        assert!(p.rows > 4);
        let mut q = Peal::new(fs, 3, 10.0);
        for _ in 0..5 {
            q.change();
        }
        assert_ne!(q.row, [0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn plain_hunting_comes_round_again() {
        let mut p = Peal::new(48_000.0, 1, 10.0);
        for _ in 0..3 {
            p.change();
        }
        // Plain hunt on six comes round after twelve changes.
        for _ in 0..12 {
            p.change();
        }
        assert_eq!(p.row, [0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn grain_and_the_ring_are_short_and_heard() {
        let fs = 48_000.0;
        for mut f in [grain(fs, 2), ring_given(fs, 2)] {
            let mut out = vec![0.0; (fs * 2.0) as usize];
            let n = f.fill(&mut out);
            assert!(n < (fs * 1.2) as usize);
            let peak = out[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.01 && peak < 1.0, "{peak}");
        }
    }
}
