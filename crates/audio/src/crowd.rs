//! A room or a yard full of people: the tavern on a busy evening, the caravanserai's courtyard.
//! The game puts a [`Crowd`] on the room's entity (or any entity, with an area) and says how
//! many people are there; the crowd is heard as one source spread over the area, so inside it
//! surrounds you and outside it comes through the door (the rooms and portals muffle it like
//! any sound).
//!
//! Its layers, after Witcher 3's and Planet Coaster's crowds:
//!
//! * the bed: a fetched recording of a real crowd when the game names one (`bed`), its level
//!   by how full the place is (under 3 people no bed, 3–8 quiet, 8–20 busy, 20+ rowdy); without
//!   it, synthesized walla: a murmur floor and many stand-in voices ([`crate::babble`]) talking
//!   over each other at different distances,
//! * close-ups on top: a few nearer voices, laughter, mugs and cups knocked together, a bench
//!   scraped,
//! * agitation (a fire close by, or the game's `agitation`): the talk turns into frightened
//!   shouting, the laughs and clinks stop, and the `panic_bed` takes over where fetched.
//!
//! Rooms the game puts no crowd in are heard by who is in them ([`room_crowds`]): every
//! [`engine_world::Room`] with three or more people awake in it (anyone with an
//! [`engine_world::Appearance`], the player and sleepers in their beds left out) gets a crowd
//! of that many, with a recorded bar crowd indoors and a town's bustle in a courtyard, so the
//! tavern fills up at supper and empties at closing without the game counting anyone.

use std::sync::Arc;

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_world::{
    Appearance, BurnState, Combustible, FocusPoints, Indoors, SpotKind, SpotTaken, UseSpot,
};

use crate::babble::{Babble, VoiceProfile};
use crate::dsp::{Biquad, Noise, Resonator, pan_gains};
use crate::recordings::Recordings;
use crate::stream::{OggStream, Resampled};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// Most voices talking at once in the synthesized walla.
const MAX_TALKERS: usize = 10;
/// A crowd is heard this far past the edge of its area, meters.
const CROWD_REACH_M: f32 = 40.0;
/// Big fires this close to a crowd frighten it, meters.
const PANIC_FIRE_M: f64 = 50.0;

/// People gathered here. Put it on a room's entity (or anything) with the area they fill.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[require(Transform)]
#[serde(default)]
pub struct Crowd {
    /// How many people are here now (the game updates it as they come and go).
    pub people: u32,
    /// Half size of the area they fill, meters (entity axes).
    pub half_extents: Vec3,
    /// A fetched recording of a crowd to loop (`fetched/audio/ambience/crowd/…`); empty:
    /// synthesized walla.
    pub bed: String,
    /// What to loop when the crowd is frightened; empty: the voices shout.
    pub panic_bed: String,
    /// 0 calm .. 1 panic, set by the game (a fight breaking out); a big fire near does it too.
    pub agitation: f32,
    pub gain_db: f32,
}

impl Default for Crowd {
    fn default() -> Self {
        Self {
            people: 12,
            half_extents: Vec3::new(6.0, 2.0, 5.0),
            bed: String::new(),
            panic_bed: String::new(),
            agitation: 0.0,
            gain_db: 0.0,
        }
    }
}

/// How loud a crowd of `people` is (the bed's level), dB.
pub fn crowd_level_db(people: f32) -> f32 {
    if people < 3.0 {
        f32::NEG_INFINITY
    } else {
        // Voices add up like noise: +3 dB per doubling (3 → -12, 8 → -7.7, 20 → -3.8, 40 → -0.8).
        -12.0 + 10.0 * (people / 3.0).log10()
    }
}

/// How full a place is for its recorded bed: 0 for a handful (4 or fewer) .. 1 from 14.
fn fullness(people: f32) -> f32 {
    let x = ((people - 4.0) / 10.0).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

struct Talker {
    voice: Babble,
    gl: f32,
    gr: f32,
    gain: f32,
}

struct Clink {
    res: [Resonator; 2],
    exc: u32,
    left: u32,
    gl: f32,
    gr: f32,
    amp: f32,
}

/// The crowd's sound (stereo). Parameters: `people`, `agitation` (0..1).
pub struct CrowdSound {
    fs: f32,
    rng: Noise,
    people: f32,
    agitation: f32,
    /// 0 frightened .. 1 angry: what agitation turns the voices to (a riot, not a panic).
    anger: f32,
    bed: Option<Box<dyn Sound>>,
    panic: Option<Box<dyn Sound>>,
    bed_gain: f32,
    panic_gain: f32,
    talkers: Vec<Talker>,
    next_talk: f32,
    next_laugh: f32,
    next_clink: f32,
    next_scrape: f32,
    clinks: Vec<Clink>,
    scrape: (u32, u32, f32, Biquad, f32, f32),
    murmur: [Biquad; 2],
    murmur_lfo: f32,
    buf: Vec<f32>,
    one: Vec<f32>,
}

/// A line of pretend talk for a stand-in voice.
fn chatter(rng: &mut Noise) -> String {
    const ONSET: [&str; 14] = [
        "b", "d", "g", "k", "l", "m", "n", "p", "r", "s", "t", "v", "h", "",
    ];
    const VOWEL: [&str; 8] = ["a", "e", "i", "o", "u", "a", "e", "o"];
    let words = 3 + (rng.uniform() * 9.0) as usize;
    let mut s = String::new();
    for w in 0..words {
        if w > 0 {
            s.push(' ');
        }
        for _ in 0..1 + (rng.uniform() * 2.6) as usize {
            s.push_str(ONSET[(rng.uniform() * ONSET.len() as f32) as usize % ONSET.len()]);
            s.push_str(VOWEL[(rng.uniform() * VOWEL.len() as f32) as usize % VOWEL.len()]);
        }
        if rng.chance(0.3) {
            s.push('n');
        }
    }
    s.push(match (rng.uniform() * 6.0) as u32 {
        0 => '?',
        1 => '!',
        _ => '.',
    });
    s
}

impl CrowdSound {
    /// `bed` and `panic`: looping recordings at the mixer's rate (see [`Resampled`]).
    pub fn new(
        fs: f32,
        seed: u64,
        bed: Option<Box<dyn Sound>>,
        panic: Option<Box<dyn Sound>>,
    ) -> Self {
        Self {
            fs,
            rng: Noise::new(seed),
            people: 0.0,
            agitation: 0.0,
            anger: 0.0,
            bed,
            panic,
            bed_gain: 0.0,
            panic_gain: 0.0,
            talkers: Vec::new(),
            next_talk: 0.0,
            next_laugh: 2.0,
            next_clink: 0.5,
            next_scrape: 6.0,
            clinks: Vec::new(),
            scrape: (0, 0, 0.0, Biquad::bandpass(fs, 300.0, 3.0), 0.0, 0.0),
            murmur: [
                Biquad::bandpass(fs, 420.0, 0.8),
                Biquad::bandpass(fs, 380.0, 0.8),
            ],
            murmur_lfo: 0.0,
            buf: Vec::new(),
            one: vec![0.0; 256],
        }
    }

    fn start_talker(&mut self, close: bool) {
        let fs = self.fs;
        let r = &mut self.rng;
        let mut name = [0u8; 8];
        for b in &mut name {
            *b = (r.next_u32() & 0xff) as u8;
        }
        let profile = VoiceProfile::from_name(&String::from_utf8_lossy(&name));
        let afraid = self.agitation > 0.5;
        let mood = if afraid {
            if r.chance(0.5) {
                "shout"
            } else if self.anger > 0.5 {
                "angry"
            } else {
                "afraid"
            }
        } else if r.chance(0.15) {
            "happy"
        } else {
            ""
        };
        let text = chatter(r);
        let voice = Babble::new(fs, &text, profile, mood, r.next_u32() as u64 | 1);
        let pan = r.range(-0.9, 0.9);
        let (gl, gr) = pan_gains(pan);
        // Most voices are across the room; a few at the next table.
        let gain = if close {
            r.range(0.45, 0.7)
        } else {
            r.range(0.12, 0.35)
        };
        self.talkers.push(Talker {
            voice,
            gl,
            gr,
            gain,
        });
    }

    fn start_laugh(&mut self) {
        let fs = self.fs;
        let r = &mut self.rng;
        let mut name = [0u8; 6];
        for b in &mut name {
            *b = (r.next_u32() & 0xff) as u8;
        }
        let profile = VoiceProfile {
            rate: 1.5,
            range: 1.6,
            ..VoiceProfile::from_name(&String::from_utf8_lossy(&name))
        };
        let n = 3 + (r.uniform() * 4.0) as usize;
        let text = vec!["ha"; n].join(" ") + "!";
        let voice = Babble::new(fs, &text, profile, "happy", r.next_u32() as u64 | 1);
        let (gl, gr) = pan_gains(r.range(-0.8, 0.8));
        let gain = r.range(0.25, 0.55);
        self.talkers.push(Talker {
            voice,
            gl,
            gr,
            gain,
        });
    }

    fn start_clink(&mut self) {
        let fs = self.fs;
        let r = &mut self.rng;
        // Pewter mugs ring low and short, cups and bottles higher and longer.
        let (f, t60) = if r.chance(0.6) {
            (r.range(900.0, 1_500.0), r.range(0.06, 0.15))
        } else {
            (r.range(2_200.0, 3_600.0), r.range(0.12, 0.35))
        };
        let (gl, gr) = pan_gains(r.range(-0.9, 0.9));
        self.clinks.push(Clink {
            res: [
                Resonator::new(fs, f, t60),
                Resonator::new(fs, f * r.range(2.6, 2.9), t60 * 0.6),
            ],
            exc: 3,
            left: (t60 * 1.3 * fs) as u32,
            gl,
            gr,
            amp: r.range(0.04, 0.12) * crate::dsp::db(crowd_level_db(self.people).min(0.0) + 6.0),
        });
    }

    fn count_wanted(&self) -> usize {
        let base = if self.bed.is_some() {
            // The recording carries the walla of a full room; voices close by, and while the
            // room is not yet full they are most of what is heard.
            let f = fullness(self.people);
            (self.people * (0.35 * (1.0 - f) + 0.08 * f)).clamp(0.0, 4.0)
        } else {
            (self.people * 0.35).clamp(0.0, MAX_TALKERS as f32)
        };
        let k = 1.0 + self.agitation;
        ((base * k).round() as usize).min(MAX_TALKERS)
    }
}

impl Sound for CrowdSound {
    fn channels(&self) -> usize {
        2
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let frames = out.len() / 2;
        out.fill(0.0);
        let dt = frames as f32 / self.fs;
        let calm = (1.0 - self.agitation).clamp(0.0, 1.0);
        let level = crowd_level_db(self.people);
        let active = level.is_finite();

        // --- recorded beds, crossfaded by agitation
        let bed_target = if active {
            // A recording of a full bar is a full bar: a handful of people get only a trace
            // of it under their own voices.
            crate::dsp::db(level)
                * fullness(self.people).max(0.12)
                * if self.panic.is_some() { calm } else { 1.0 }
        } else {
            0.0
        };
        let panic_target = if active && self.panic.is_some() {
            crate::dsp::db(level + 3.0) * self.agitation
        } else {
            0.0
        };
        let k = 1.0 - (-dt / 1.5).exp();
        for (stream, gain, target) in [
            (&mut self.bed, &mut self.bed_gain, bed_target),
            (&mut self.panic, &mut self.panic_gain, panic_target),
        ] {
            let Some(s) = stream else { continue };
            let g0 = *gain;
            *gain += (target - g0) * k;
            if g0 < 1e-4 && *gain < 1e-4 {
                continue;
            }
            let ch = s.channels();
            self.buf.resize(frames * ch, 0.0);
            let n = s.fill(&mut self.buf[..frames * ch]);
            for i in 0..n {
                let g = g0 + (*gain - g0) * i as f32 / frames as f32;
                let (l, r) = if ch == 2 {
                    (self.buf[i * 2], self.buf[i * 2 + 1])
                } else {
                    (self.buf[i], self.buf[i])
                };
                out[i * 2] += l * g;
                out[i * 2 + 1] += r * g;
            }
        }

        // --- synthesized walla floor (only without a recording)
        if active && self.bed.is_none() {
            let g = crate::dsp::db(level - 14.0);
            for i in 0..frames {
                self.murmur_lfo += 0.31 / self.fs;
                let swell = 0.75 + 0.25 * (std::f32::consts::TAU * self.murmur_lfo).sin();
                let l = self.murmur[0].process(self.rng.white());
                let r = self.murmur[1].process(self.rng.white());
                out[i * 2] += l * g * swell;
                out[i * 2 + 1] += r * g * swell;
            }
        }

        // --- voices
        if active {
            self.next_talk -= dt;
            if self.talkers.len() < self.count_wanted() && self.next_talk <= 0.0 {
                let close = self.talkers.len() < 2 && self.rng.chance(0.5);
                self.start_talker(close);
                self.next_talk = self.rng.range(0.1, 0.7);
            }
            self.next_laugh -= dt;
            if self.next_laugh <= 0.0 {
                if calm > 0.7 && self.people >= 4.0 && self.talkers.len() < MAX_TALKERS + 2 {
                    self.start_laugh();
                }
                self.next_laugh = self.rng.exp_interval(0.02 * self.people.min(40.0));
            }
            self.next_clink -= dt;
            if self.next_clink <= 0.0 {
                if calm > 0.5 && self.clinks.len() < 6 {
                    self.start_clink();
                }
                self.next_clink = self.rng.exp_interval(0.06 * self.people.min(40.0));
            }
            self.next_scrape -= dt;
            if self.next_scrape <= 0.0 && self.scrape.1 == 0 {
                let len = (self.rng.range(0.25, 0.6) * self.fs) as u32;
                let (gl, gr) = pan_gains(self.rng.range(-0.9, 0.9));
                let hz = self.rng.range(180.0, 420.0);
                self.scrape = (
                    0,
                    len,
                    self.rng.range(0.04, 0.1),
                    Biquad::bandpass(self.fs, hz, 4.0),
                    gl,
                    gr,
                );
                self.next_scrape = self.rng.exp_interval(0.008 * self.people.min(40.0));
            }
        }
        // How many talk sets the walla's loudness; each voice keeps its own level.
        let gain = if active { 0.8 } else { 0.0 };
        let one = &mut self.one;
        one.resize(frames, 0.0);
        self.talkers.retain_mut(|t| {
            one.fill(0.0);
            let n = t.voice.fill(one);
            let g = t.gain * gain;
            for i in 0..n {
                out[i * 2] += one[i] * g * t.gl;
                out[i * 2 + 1] += one[i] * g * t.gr;
            }
            n == frames
        });
        self.clinks.retain_mut(|c| {
            let n = (c.left as usize).min(frames);
            for i in 0..n {
                let x = if c.exc > 0 {
                    c.exc -= 1;
                    self.rng.white()
                } else {
                    0.0
                };
                let y = (c.res[0].process(x) + 0.5 * c.res[1].process(x)) * c.amp;
                out[i * 2] += y * c.gl;
                out[i * 2 + 1] += y * c.gr;
            }
            c.left -= n as u32;
            c.left > 0
        });
        let (at, len, amp, f, gl, gr) = &mut self.scrape;
        if *len > 0 {
            for i in 0..frames {
                if *at >= *len {
                    *len = 0;
                    *at = 0;
                    break;
                }
                let x = *at as f32 / *len as f32;
                let env = (x * 8.0).min(1.0) * (1.0 - x);
                // Wood dragged on wood: stick-slip grains through a hollow resonance.
                let grain = if self.rng.chance(0.08) {
                    self.rng.white()
                } else {
                    0.0
                };
                let y = f.process(grain + 0.2 * self.rng.white()) * *amp * env * 3.0;
                out[i * 2] += y * *gl;
                out[i * 2 + 1] += y * *gr;
                *at += 1;
            }
        }
        frames
    }

    fn set_param(&mut self, name: &str, value: f32) {
        match name {
            "people" => self.people = value.max(0.0),
            "agitation" => self.agitation = value.clamp(0.0, 1.0),
            "anger" => self.anger = value.clamp(0.0, 1.0),
            _ => {}
        }
    }
}

struct PlayingCrowd {
    entity: Entity,
    id: VoiceId,
    sent: (f32, f32),
}

/// Recorded beds for the crowds of rooms (see [`room_crowds`]): a bar or a full restaurant
/// indoors, a town's bustle in a courtyard, panic for both.
const ROOM_BEDS: [&str; 2] = [
    "fetched/audio/ambience/crowd/wjb88_828867.ogg",
    "fetched/audio/ambience/crowd/bonnyorbit_334140.ogg",
];
const YARD_BED: &str = "fetched/audio/ambience/crowd/ogsoundfx_medieval_city_423119.ogg";
const PANIC_BED: &str = "fetched/audio/ambience/crowd/ienba_panic_491405.ogg";
/// RMS a recorded bed is brought to before the crowd's level (`crowd_level_db`, -3.8 dB for
/// 20 people) sets it: a full taproom around you sits near -21 dBFS, under close voices.
const BED_RMS: f32 = 0.14;
/// The [`RoomCrowd::room`] of the crowd of people about outdoors near the listener.
pub const STREET: &str = "outdoors";
/// People outdoors this close to the listener make up the street crowd, m.
const STREET_REACH_M: f64 = 30.0;
/// How often rooms are counted, seconds.
const COUNT_EVERY_S: f64 = 0.5;

/// On a [`Crowd`] this module made for a room (see [`room_crowds`]).
#[derive(Component, Debug, Clone)]
pub struct RoomCrowd {
    /// The room's name, or [`STREET`] for the people about outdoors near you.
    pub room: String,
}

/// Count the people awake in every room the game put no [`Crowd`] on, and keep a crowd of
/// that many in it: spawned at the room's middle with its size, its count kept up to date
/// (under three it falls silent), removed with the room.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(crate) fn room_crowds(
    mut commands: Commands,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    indoors: Res<Indoors>,
    focus: Res<FocusPoints>,
    people: Query<(Entity, &GlobalTransform), With<Appearance>>,
    spots: Query<(&GlobalTransform, &UseSpot, &SpotTaken)>,
    placed: Query<(Entity, &GlobalTransform), (With<Crowd>, Without<RoomCrowd>)>,
    mut made: Query<(Entity, &RoomCrowd, &mut Crowd, &mut Transform)>,
    audio: Res<Audio>,
    mut next: Local<f64>,
) {
    let now = time.real_elapsed_secs_f64();
    if now < *next {
        return;
    }
    *next = now + COUNT_EVERY_S;
    if !settings.room_crowds {
        for (e, ..) in &made {
            commands.entity(e).despawn();
        }
        return;
    }
    // Rooms that have a crowd of the game's own (on the room or standing in it) keep only that.
    let own: Vec<Entity> = placed
        .iter()
        .filter_map(|(e, g)| {
            if indoors.rooms.iter().any(|r| r.entity == e) {
                return Some(e);
            }
            indoors.room_at(g.translation()).map(|r| r.entity)
        })
        .collect();
    // In bed (a claimed bed with its sleeper on it): asleep, so not talking.
    let asleep: Vec<Entity> = spots
        .iter()
        .filter(|(_, spot, _)| spot.kind == SpotKind::Bed)
        .filter_map(|(g, _, taken)| {
            let (_, p) = people.get(taken.by).ok()?;
            (p.translation().distance(g.translation()) < 1.5).then_some(taken.by)
        })
        .collect();
    // The player: whoever stands nearest the primary focus, within a meter.
    let me = focus.points.first().and_then(|f| {
        people
            .iter()
            .map(|(e, g)| (e, g.translation().distance(*f)))
            .filter(|(_, d)| *d < 1.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(e, _)| e)
    });
    let listener = audio.listener_position();
    let mut counts: Vec<(usize, u32)> = Vec::new();
    let mut street: Vec<engine_core::math::DVec3> = Vec::new();
    for (e, g) in &people {
        if Some(e) == me || asleep.contains(&e) {
            continue;
        }
        let p = g.translation();
        let Some(room) = indoors.room_at(p + engine_core::math::DVec3::Y * 0.9) else {
            if p.distance(listener) < STREET_REACH_M {
                street.push(p);
            }
            continue;
        };
        let i = indoors
            .rooms
            .iter()
            .position(|r| r.entity == room.entity)
            .unwrap_or(0);
        match counts.iter_mut().find(|c| c.0 == i) {
            Some(c) => c.1 += 1,
            None => counts.push((i, 1)),
        }
    }
    // Update or remove the crowds made before.
    let mut have: Vec<String> = Vec::new();
    let (street_mid, street_half) = spread(&street);
    for (e, rc, mut crowd, mut t) in &mut made {
        if rc.room == STREET {
            let n = street.len() as u32;
            if crowd.people != n {
                crowd.people = n;
            }
            if n > 0 {
                if t.translation.distance(street_mid) > 1.0 {
                    t.translation = street_mid;
                }
                if (crowd.half_extents - street_half).abs().max_element() > 1.0 {
                    crowd.half_extents = street_half;
                }
            }
            have.push(STREET.into());
            continue;
        }
        let Some(i) = indoors.rooms.iter().position(|r| r.name == rc.room) else {
            commands.entity(e).despawn();
            continue;
        };
        if own.contains(&indoors.rooms[i].entity) {
            commands.entity(e).despawn();
            continue;
        }
        let n = counts.iter().find(|c| c.0 == i).map_or(0, |c| c.1);
        if crowd.people != n {
            crowd.people = n;
        }
        let (center, _) = room_middle(&indoors.rooms[i]);
        if t.translation.distance(center) > 0.5 {
            t.translation = center;
        }
        have.push(rc.room.clone());
    }
    // The people about outdoors near you: one crowd at their middle.
    if street.len() >= 3 && !have.iter().any(|h| h == STREET) {
        commands.spawn((
            Name::new("crowd outdoors"),
            RoomCrowd {
                room: STREET.into(),
            },
            Crowd {
                people: street.len() as u32,
                half_extents: street_half,
                bed: YARD_BED.into(),
                panic_bed: PANIC_BED.into(),
                ..Default::default()
            },
            Transform::from_translation(street_mid),
        ));
    }
    // New crowds where three or more have gathered.
    for &(i, n) in &counts {
        let r = &indoors.rooms[i];
        if n < 3 || own.contains(&r.entity) || have.contains(&r.name) {
            continue;
        }
        let (center, half) = room_middle(r);
        let bed = if r.indoor {
            let h = r
                .name
                .bytes()
                .fold(0u32, |h, b| h.wrapping_mul(31) ^ b as u32);
            ROOM_BEDS[h as usize % ROOM_BEDS.len()]
        } else {
            YARD_BED
        };
        commands.spawn((
            Name::new(format!("crowd in {}", r.name)),
            RoomCrowd {
                room: r.name.clone(),
            },
            Crowd {
                people: n,
                half_extents: half,
                bed: bed.into(),
                panic_bed: PANIC_BED.into(),
                ..Default::default()
            },
            Transform::from_translation(center),
        ));
    }
}

/// Where a street crowd stands (the middle of everyone heard outdoors) and how far it spreads
/// (half size, at least a 6 m circle).
fn spread(at: &[engine_core::math::DVec3]) -> (engine_core::math::DVec3, Vec3) {
    if at.is_empty() {
        return (engine_core::math::DVec3::ZERO, Vec3::new(6.0, 2.0, 6.0));
    }
    let mid = at.iter().sum::<engine_core::math::DVec3>() / at.len() as f64;
    let r = at
        .iter()
        .map(|p| ((p.x - mid.x).hypot(p.z - mid.z)) as f32)
        .fold(6.0f32, f32::max);
    (mid, Vec3::new(r, 2.0, r))
}

/// A room's middle (world) and the half size of the box round all its boxes (room axes).
fn room_middle(r: &engine_world::interior::RoomEntry) -> (engine_core::math::DVec3, Vec3) {
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for b in &r.boxes {
        lo = lo.min(b.center - b.half_extents);
        hi = hi.max(b.center + b.half_extents);
    }
    if r.boxes.is_empty() {
        (lo, hi) = (Vec3::ZERO, Vec3::ZERO);
    }
    let mid = ((lo + hi) * 0.5).as_dvec3();
    (r.to_local.inverse().transform_point3(mid), (hi - lo) * 0.5)
}

#[derive(Default)]
pub(crate) struct CrowdState {
    playing: Vec<PlayingCrowd>,
    next_fire_scan: f64,
    big_fires: Vec<DVec3>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn crowd_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    crowds: Query<(Entity, &GlobalTransform, &Crowd)>,
    fires: Query<(&GlobalTransform, &Combustible)>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
    time: Res<Time>,
    mut state: Local<CrowdState>,
) {
    let listener = audio.listener_position();
    let enabled = audio.is_running() && settings.weather_ambience;
    // Stop the ones gone, out of reach or emptied.
    state.playing.retain(|p| {
        let keep = enabled
            && crowds.get(p.entity).is_ok_and(|(_, t, c)| {
                c.people >= 3
                    && t.translation().distance(listener)
                        < (c.half_extents.max_element() + CROWD_REACH_M) as f64 + 5.0
            })
            && audio.is_playing(p.id);
        if !keep {
            audio.stop(p.id, 2.0);
        }
        keep
    });
    if !enabled {
        return;
    }
    // Fires are looked for only while a crowd is heard, a few times a second.
    let now = time.real_elapsed_secs_f64();
    let heard = crowds.iter().any(|(_, t, c)| {
        c.people >= 3
            && t.translation().distance(listener)
                < (c.half_extents.max_element() + CROWD_REACH_M) as f64
    });
    if !heard {
        return;
    }
    if now >= state.next_fire_scan {
        state.next_fire_scan = now + 0.5;
        state.big_fires = fires
            .iter()
            .filter(|(_, c)| c.state == BurnState::Burning && c.fuel_kg >= 150.0)
            .map(|(t, _)| t.translation())
            .collect();
    }
    let big_fires = std::mem::take(&mut state.big_fires);
    for (e, t, c) in &crowds {
        if c.people < 3 {
            continue;
        }
        let p = t.translation();
        let size = c.half_extents.max_element().max(1.0);
        if p.distance(listener) > (size + CROWD_REACH_M) as f64 {
            continue;
        }
        let fire = big_fires.iter().any(|f| f.distance(p) < PANIC_FIRE_M);
        let agitation = c.agitation.max(if fire { 1.0 } else { 0.0 });
        let params = (c.people as f32, agitation);
        if let Some(pc) = state.playing.iter_mut().find(|x| x.entity == e) {
            if pc.sent != params {
                audio.set_param(pc.id, "people", params.0);
                audio.set_param(pc.id, "agitation", params.1);
                pc.sent = params;
            }
            continue;
        }
        let (Some(bed), Some(panic)) = (recordings.get(&c.bed), recordings.get(&c.panic_bed))
        else {
            continue;
        };
        let (bed, panic) = (
            bed.map(|r| (r.bytes.clone(), r.gain_for(BED_RMS))),
            panic.map(|r| (r.bytes.clone(), r.gain_for(BED_RMS))),
        );
        let fs = audio.sample_rate();
        let seed = audio.next_seed();
        // Recordings are at their own rate (44.1 kHz mostly), the synthesis at the mixer's.
        let open = |b: Option<(Arc<[u8]>, f32)>, salt: u64| -> Option<Box<dyn Sound>> {
            let (b, gain) = b?;
            let s = OggStream::new(b).ok()?.gain(gain);
            let len = s.duration_s();
            let rate = s.sample_rate() as f32;
            // Start somewhere along it so two rooms with one recording don't speak in unison.
            let start = (seed.rotate_left(salt as u32) % 1000) as f32 / 1000.0 * (len * 0.8);
            Some(Box::new(Resampled::new(
                s.looping(0.0, 0.0).starting_at(start),
                rate,
                fs,
            )))
        };
        let bed = open(bed, 0);
        let panic = open(panic, 13);
        let mut sound = CrowdSound::new(fs, seed, bed, panic);
        sound.set_param("people", params.0);
        sound.set_param("agitation", params.1);
        let id = audio.play(
            sound,
            PlayOptions::at(p)
                .range(size, size + CROWD_REACH_M)
                .gain_db(c.gain_db)
                .reverb(0.25)
                .source(Some(e))
                .no_propagation_delay()
                .fade_in(2.5),
        );
        if id.is_none() {
            continue;
        }
        cues.write(AudioCue {
            voice: id,
            position: Some(p),
            name: "crowd".into(),
            loudness: crate::dsp::db(crowd_level_db(params.0)),
        });
        state.playing.push(PlayingCrowd {
            entity: e,
            id,
            sent: params,
        });
    }
    state.big_fires = big_fires;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(s: &mut CrowdSound, secs: f32) -> Vec<f32> {
        let mut out = vec![0.0; (secs * 48_000.0) as usize * 2];
        for c in out.chunks_mut(512) {
            s.fill(c);
        }
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn fuller_rooms_are_louder_and_a_couple_of_people_make_no_bed() {
        assert!(crowd_level_db(2.0).is_infinite());
        assert!(crowd_level_db(4.0) < crowd_level_db(10.0));
        assert!(crowd_level_db(10.0) < crowd_level_db(30.0));
        let level = |people: f32| {
            let mut s = CrowdSound::new(48_000.0, 3, None, None);
            s.set_param("people", people);
            let x = render(&mut s, 12.0);
            assert!(x.iter().all(|v| v.is_finite() && v.abs() < 0.9));
            20.0 * rms(&x[48_000 * 2 * 2..]).log10()
        };
        let (two, few, many) = (level(2.0), level(5.0), level(30.0));
        assert!(two < -80.0, "{two}");
        assert!(few > -45.0 && many > few + 3.0, "{few} {many}");
        assert!(many < -10.0, "a crowd is a bed, not a shout: {many}");
    }

    #[test]
    fn a_frightened_crowd_stops_laughing_and_clinking() {
        let mut s = CrowdSound::new(48_000.0, 9, None, None);
        s.set_param("people", 20.0);
        s.set_param("agitation", 1.0);
        render(&mut s, 20.0);
        assert!(s.clinks.is_empty());
        assert!(s.talkers.len() >= 5, "{}", s.talkers.len());
    }
}
