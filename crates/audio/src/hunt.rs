//! The hunt, heard: a culprit the hue has lost sight of is searched for (NPC AI's `hunt.rs`).
//!
//! * **The searchers.** Each one who takes part says so with a `hunt` [`StoryEvent`] (actor
//!   the culprit, target the searcher). Wherever a searcher stops to look about, it is heard
//!   looking: indoors, chests and crates shoved and things turned over; at a hiding place
//!   (a `hide` [`UseSpot`]: a hay pile, a cart), a pitchfork jabbed into the straw; out of
//!   doors, the bushes beaten with a stick or the barrels knocked and shifted.
//! * **The hidden.** When the culprit is the player (near the ears), the hiding is heard from
//!   inside: the heart thudding, faster and louder the nearer the nearest searcher, and
//!   quick, shallow breathing that stops (the breath held) when one comes within a few steps,
//!   let out shakily once they move off. Found (`found`): a gasp and the heart leaps. Got
//!   away (`lost`): a long breath out and the heart slowing. Settled (`settled`), or no word
//!   for [`GIVE_UP_S`]: it fades.
//!
//! Like Thief's and Hitman's hiding, where what you hear of the guards' search is how you
//! know how near they are, and The Last of Us's held breath when a hunter walks past.

use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::{Indoors, SpotKind, StoryEvent, UseSpot};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// Searchers heard looking within this, m.
pub const HEAR_M: f64 = 45.0;
/// The culprit is the player if this near the ears, m (a third-person camera).
const PLAYER_M: f64 = 8.0;
/// A searcher that has moved less than this since it stopped is still there, m ...
const STILL_M: f64 = 1.2;
/// ... and one stopped this long is looking about, s.
const STILL_S: f64 = 0.5;
/// A hiding place this near is the one being searched, m.
const HIDE_M: f64 = 3.0;
/// No word of a hunt for this long: it is over, s.
pub const GIVE_UP_S: f64 = 60.0;
/// The heart is at its fastest with a searcher this near, m ...
pub const CLOSE_M: f32 = 2.5;
/// ... and calm again beyond this, m.
pub const FAR_M: f32 = 20.0;
/// Nearer than this the breath is held (as nearness, 0..1) ...
const HOLD_AT: f32 = 0.72;
/// ... and taken again further than this.
const BREATHE_AT: f32 = 0.55;

/// Recorded takes: `hay`, `rummage`, `bush`, `barrel`, `breath`, `exhale`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/hunt.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/hunt.json: {e}");
                Vec::new()
            })
    })
}

/// How a searcher looks at a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// Indoors: a chest's lid, crates shoved, things turned over.
    Rummage,
    /// A hiding place: a pitchfork jabbed into the hay.
    Prod,
    /// The bushes beaten with a stick.
    Beat,
    /// Barrels and crates knocked and shifted.
    Knock,
}

impl Look {
    pub fn name(self) -> &'static str {
        match self {
            Look::Rummage => "hunt.rummage",
            Look::Prod => "hunt.prod",
            Look::Beat => "hunt.beat",
            Look::Knock => "hunt.knock",
        }
    }

    /// Where it is: indoors, by a hiding place, or (the `n`th place this searcher looks)
    /// out of doors.
    pub fn of(indoors: bool, by_hide: bool, n: u32) -> Look {
        if indoors {
            Look::Rummage
        } else if by_hide {
            Look::Prod
        } else if n.is_multiple_of(2) {
            Look::Beat
        } else {
            Look::Knock
        }
    }
}

/// Wood knocked: a crate or a barrel's hollow, `f` its lowest mode.
fn knock(f: &mut Foley, at: f32, force: f32, hz: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.002,
        force,
        modes(
            fs,
            hz,
            &[(1.0, 0.18, 1.0), (2.3, 0.1, 0.5), (3.9, 0.06, 0.3)],
        ),
    );
}

/// Something heavy shoved along a floor or the ground.
fn shove(f: &mut Foley, at: f32, len: f32, amp: f32, rng: &mut Noise) {
    let fs = f.fs;
    let hz = rng.range(450.0, 800.0);
    let b = f.burst(at, len, Biquad::bandpass(fs, hz, 1.3), amp, 0.15);
    b.grains = 0.6;
    b.glide = Some((hz, hz * 1.25, 1.3));
}

/// Leaves and twigs thrashed.
fn leaves(f: &mut Foley, at: f32, len: f32, amp: f32, rng: &mut Noise) {
    let fs = f.fs;
    let b = f.burst(
        at,
        len,
        Biquad::bandpass(fs, rng.range(2_800.0, 4_200.0), 0.8),
        amp,
        0.04,
    );
    b.grains = 0.85;
}

/// A searcher looking about one place, about as long as it looks (NPC AI's `LOOK_S`).
pub(crate) fn look_sound(
    look: Look,
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4855_4E54));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5345_454B),
    };
    match look {
        Look::Rummage => {
            // A lid up, things turned over, a crate dragged out and pushed back.
            if !rec.take(&mut f, "rummage", 0.0, 0.07, 2.4) {
                knock(&mut f, 0.0, 0.5, rng.range(210.0, 260.0));
                for k in 0..4 {
                    let at = 0.35 + k as f32 * rng.range(0.15, 0.25);
                    f.strike(
                        at,
                        0.0006,
                        rng.range(0.15, 0.3),
                        modes(
                            fs,
                            rng.range(900.0, 2_400.0),
                            &[(1.0, 0.04, 1.0), (2.7, 0.02, 0.4)],
                        ),
                    );
                }
                shove(&mut f, 1.3, 0.5, 0.25, &mut rng);
                knock(&mut f, 1.85, 0.7, rng.range(150.0, 190.0));
            }
            f.last(2.4);
        }
        Look::Prod => {
            // Three jabs into the straw, the tines' dull push and the crunch round them.
            for k in 0..3 {
                let at = k as f32 * rng.range(0.6, 0.8);
                if !rec.take(&mut f, "hay", at, 0.06, 0.7) {
                    let b = f.burst(at, 0.3, Biquad::highpass(fs, 2_400.0, 0.7), 0.15, 0.05);
                    b.grains = 0.9;
                    f.burst(at, 0.08, Biquad::lowpass(fs, 280.0, 0.8), 0.35, 0.1);
                }
            }
            f.last(2.4);
        }
        Look::Beat => {
            // The stick swung through the bushes, twice or three times, a twig snapping.
            let beats = 2 + rng.chance(0.5) as u32;
            for k in 0..beats {
                let at = k as f32 * rng.range(0.65, 0.85);
                f.whoosh(at, 0.14, 500.0, 1_600.0, 0.12);
                if !rec.take(&mut f, "bush", at + 0.1, 0.06, 0.8) {
                    leaves(&mut f, at + 0.1, rng.range(0.35, 0.55), 0.3, &mut rng);
                }
                if rng.chance(0.4) {
                    f.strike(
                        at + 0.13,
                        0.0004,
                        0.4,
                        modes(fs, rng.range(1_800.0, 2_800.0), &[(1.0, 0.02, 1.0)]),
                    );
                }
            }
            f.last(2.4);
        }
        Look::Knock => {
            // A barrel knocked to hear if it is full, rocked and shoved aside; a crate kicked.
            if rec.take(&mut f, "barrel", 0.0, 0.07, 1.2) {
                rec.take(&mut f, "barrel", 0.45, 0.05, 1.2);
            } else {
                knock(&mut f, 0.0, 0.8, rng.range(120.0, 160.0));
                knock(&mut f, 0.3, 0.6, rng.range(120.0, 160.0));
            }
            shove(&mut f, 0.9, 0.45, 0.2, &mut rng);
            if !rec.take(&mut f, "barrel", 1.6, 0.07, 0.8) {
                knock(&mut f, 1.6, 0.9, rng.range(190.0, 240.0));
            }
            f.last(2.4);
        }
    }
    f
}

/// How near the nearest searcher is, 0 (beyond [`FAR_M`]) to 1 ([`CLOSE_M`] or nearer).
pub fn nearness(d: f32) -> f32 {
    ((FAR_M - d) / (FAR_M - CLOSE_M)).clamp(0.0, 1.0)
}

/// A recording laid out in a [`Foley`], played a sample at a time.
struct Laid {
    f: Foley,
    buf: Vec<f32>,
}

impl Laid {
    fn next(&mut self) -> f32 {
        if self.buf.is_empty() {
            self.buf.resize(256, 0.0);
            let got = self.f.fill(&mut self.buf);
            self.buf.truncate(got);
            self.buf.reverse();
        }
        self.buf.pop().unwrap_or(0.0)
    }
}

/// How a hiding ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ending {
    Found,
    Lost,
    Faded,
}

/// The hidden player's own sounds: the heart, the breath. Params: `near` 0..1 (see
/// [`nearness`]); `found`, `lost` or `stop` end it.
pub struct Hunted {
    fs: f32,
    t: f32,
    /// Samples played.
    n: u32,
    near: f32,
    calm: f32,
    /// The heart: when the next beat falls, and the beats sounding.
    next_beat: f32,
    beats: Vec<f32>,
    rate: f32,
    /// The breath: where in the cycle, held, and a shaky one let out after a hold.
    cycle: f32,
    breathing: f32,
    held: bool,
    /// Fighting for one's life, not hiding: the breath is never held.
    fighting: bool,
    held_since: f32,
    let_out: Option<f32>,
    breath: Biquad,
    air: Biquad,
    /// Recorded breathing laid out, when there are takes (else synthesis).
    recorded: Option<Laid>,
    /// A recorded breath out for getting away, when there is one.
    exhale: Option<Laid>,
    end: Option<(f32, Ending)>,
    rng: Noise,
}

impl Hunted {
    pub(crate) fn new(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> Self {
        let mut f = Foley::new(fs, Noise::new(seed ^ 0x4252));
        let mut rec = Rec {
            recordings,
            wait,
            rng: Noise::new(seed ^ 0x4252_4541),
        };
        // A minute and a half of breathing, take after take.
        let mut at = 0.0;
        let mut any = false;
        while at < 90.0 && rec.take(&mut f, "breath", at, 0.03, 6.0) {
            any = true;
            at = f.len as f32 / fs - 0.15;
        }
        let mut out = Foley::new(fs, Noise::new(seed ^ 0x4558));
        let exhale = rec.take(&mut out, "exhale", 0.0, 0.06, 3.0).then(|| Laid {
            f: out,
            buf: Vec::new(),
        });
        Self {
            fs,
            t: 0.0,
            n: 0,
            near: 0.0,
            calm: 0.0,
            next_beat: 0.2,
            beats: Vec::new(),
            rate: 80.0,
            cycle: 0.0,
            breathing: 0.0,
            held: false,
            fighting: false,
            held_since: 0.0,
            let_out: None,
            breath: Biquad::bandpass(fs, 1_100.0, 0.9),
            air: Biquad::highpass(fs, 3_000.0, 0.7),
            recorded: any.then(|| Laid { f, buf: Vec::new() }),
            exhale,
            end: None,
            rng: Noise::new(seed | 1),
        }
    }

    /// Not hiding but beset (wolves round you): the breath comes harder, never held.
    pub(crate) fn fighting(mut self) -> Self {
        self.fighting = true;
        self
    }

    /// Seconds since it ended, and how.
    fn ended(&self) -> Option<(f32, Ending)> {
        self.end.map(|(at, e)| (self.t - at, e))
    }

    fn heart(&mut self) -> f32 {
        let t = self.t;
        let ended = self.ended();
        // Beats a minute and how hard: with how near they are; found, it leaps; got away,
        // it slows.
        let (bpm, level) = match ended {
            Some((x, Ending::Found)) => (150.0 - 6.0 * x, 0.75 * (1.0 - x / 4.0).max(0.0)),
            Some((x, Ending::Lost)) => (
                self.rate + (62.0 - self.rate) * (x / 5.0).min(1.0),
                (0.15 + 0.35 * self.calm) * (1.0 - x / 7.0).max(0.0),
            ),
            Some((x, Ending::Faded)) => (self.rate, 0.4 * (1.0 - x / 2.5).max(0.0)),
            None => (72.0 + 70.0 * self.calm, 0.15 + 0.35 * self.calm),
        };
        if ended.is_none_or(|(_, e)| e != Ending::Lost) {
            self.rate = bpm;
        }
        let fade_in = (t / 3.0).min(1.0);
        if t >= self.next_beat {
            self.beats.push(t);
            self.next_beat = t + 60.0 / bpm.max(30.0);
        }
        self.beats.retain(|&b| t - b < 0.6);
        let mut s = 0.0;
        for &b in &self.beats {
            // "Lub" and, a little after, a softer "dub".
            for (dt, hz, w) in [(0.0, 54.0, 1.0), (0.2, 46.0, 0.6)] {
                let x = t - b - dt;
                if (0.0..0.25).contains(&x) {
                    let env = (x / 0.01).min(1.0) * (-x / 0.055).exp();
                    let ph = x * hz * std::f32::consts::TAU;
                    // The thud's body and its knock, so small speakers carry it too.
                    s += (ph.sin() + 0.35 * (2.0 * ph).sin() + 0.15 * (3.0 * ph).sin()) * env * w;
                }
            }
        }
        s * level * fade_in
    }

    fn breathe(&mut self) -> f32 {
        let t = self.t;
        let dt = 1.0 / self.fs;
        let ended = self.ended();
        // Held when one is near; let out shakily when they move off.
        if ended.is_none() {
            if !self.held && !self.fighting && self.calm > HOLD_AT {
                self.held = true;
                self.held_since = t;
            } else if self.held && self.calm < BREATHE_AT {
                self.held = false;
                if t - self.held_since > 1.5 {
                    self.let_out = Some(t);
                }
            }
        }
        let want = match ended {
            Some((_, Ending::Lost)) | Some((_, Ending::Faded)) => 0.0,
            Some((_, Ending::Found)) => 0.0,
            None if self.held => 0.0,
            None => 1.0,
        };
        let rate = if want > self.breathing { 1.5 } else { 6.0 };
        self.breathing += (want - self.breathing) * (rate * dt).min(1.0);
        let mut s = 0.0;
        let n = self.rng.white();
        if let Some(r) = &mut self.recorded {
            s += r.next()
                * self.breathing
                * if self.fighting {
                    1.6 + 1.2 * self.calm
                } else {
                    1.6
                };
        } else {
            // Quick and shallow, quicker the nearer they are: in through the mouth, out.
            let period = 2.6 - 1.0 * self.calm;
            self.cycle = (self.cycle + dt / period).fract();
            let c = self.cycle;
            let (env, hz) = if c < 0.38 {
                ((c / 0.38 * std::f32::consts::PI).sin(), 1_400.0)
            } else {
                (
                    ((c - 0.38) / 0.62 * std::f32::consts::PI).sin().powf(1.5),
                    950.0,
                )
            };
            if self.n.is_multiple_of(64) {
                self.breath.retune(Biquad::bandpass(self.fs, hz, 0.9));
            }
            s += (self.breath.process(n) + 0.12 * self.air.process(n))
                * env
                * 0.06
                * (0.6 + 0.4 * self.calm)
                * self.breathing;
        }
        // The held breath let out, trembling.
        if let Some(at) = self.let_out {
            let x = t - at;
            if x > 1.1 {
                self.let_out = None;
            } else {
                let env = (x / 0.08).min(1.0) * (1.0 - x / 1.1).powf(1.3);
                let shake = 0.6 + 0.4 * (x * 9.0 * std::f32::consts::TAU).sin().abs();
                if self.n.is_multiple_of(64) {
                    let hz = 1_100.0 - 350.0 * x;
                    self.breath.retune(Biquad::bandpass(self.fs, hz, 0.9));
                }
                s += self.breath.process(n) * env * shake * 0.14;
            }
        }
        match ended {
            // A gasp: a sharp breath in, rising, caught.
            Some((x, Ending::Found)) if x < 0.5 => {
                let f = 1_300.0 + 2_200.0 * (x / 0.4).min(1.0);
                if self.n.is_multiple_of(32) {
                    self.breath.retune(Biquad::bandpass(self.fs, f, 1.1));
                }
                let env = (x / 0.06).min(1.0) * (1.0 - x / 0.5).max(0.0).powf(0.7);
                s += self.breath.process(n) * env * 0.3;
            }
            // Got away: a long breath out.
            Some((x, Ending::Lost)) if x >= 0.3 && self.exhale.is_some() => {
                s += self.exhale.as_mut().map_or(0.0, Laid::next) * 1.4;
            }
            Some((x, Ending::Lost)) if (0.3..2.5).contains(&x) => {
                let y = x - 0.3;
                if self.n.is_multiple_of(64) {
                    self.breath
                        .retune(Biquad::bandpass(self.fs, 1_000.0 - 220.0 * y, 0.8));
                }
                let env = (y / 0.25).min(1.0) * (1.0 - y / 2.2).max(0.0).powf(1.2);
                s += (self.breath.process(n) + 0.25 * self.air.process(n)) * env * 0.22;
            }
            _ => {}
        }
        s
    }
}

impl Sound for Hunted {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let dt = 1.0 / self.fs;
        let last = match self.end {
            Some((_, Ending::Found)) => 4.2,
            Some((_, Ending::Lost)) => 7.2,
            Some((_, Ending::Faded)) => 2.6,
            None => f32::INFINITY,
        };
        for (i, o) in out.iter_mut().enumerate() {
            if self.ended().is_some_and(|(x, _)| x >= last) {
                return i;
            }
            // How near, felt: quick to rise, slow to settle.
            let k = if self.near > self.calm { 3.0 } else { 0.5 };
            self.calm += (self.near - self.calm) * (k * dt).min(1.0);
            *o = self.heart() + self.breathe();
            self.t += dt;
            self.n = self.n.wrapping_add(1);
        }
        out.len()
    }

    fn set_param(&mut self, name: &str, value: f32) {
        let end = |e| {
            if self.end.is_none() && value > 0.5 {
                Some((self.t, e))
            } else {
                self.end
            }
        };
        match name {
            "near" => self.near = value.clamp(0.0, 1.0),
            "found" => self.end = end(Ending::Found),
            "lost" => self.end = end(Ending::Lost),
            "stop" => self.end = end(Ending::Faded),
            _ => {}
        }
    }
}

/// One searcher: where it stopped, since when, whether it has looked there, how many places.
#[derive(Debug, Clone)]
struct Searcher {
    who: Entity,
    anchor: DVec3,
    still_since: f64,
    looked: bool,
    places: u32,
}

/// One hunt: the culprit, its searchers, the last word of it, and the hidden player's voice.
#[derive(Debug)]
struct Hunt {
    culprit: Entity,
    word: f64,
    searchers: Vec<Searcher>,
    hidden: Option<VoiceId>,
}

#[derive(Resource, Debug, Default)]
pub(crate) struct Hunts {
    hunts: Vec<Hunt>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn hunt_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    spots: Query<(&UseSpot, &GlobalTransform)>,
    indoors: Option<Res<Indoors>>,
    mut state: ResMut<Hunts>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let running = audio.is_running() && settings.hunt;
    let ears = audio.listener_position();
    let at = |e: Entity| places.get(e).ok().map(|t| t.translation());
    for s in stories.read() {
        let Some(culprit) = s.actor else {
            continue;
        };
        match s.kind.as_str() {
            "hunt" => {
                if !running {
                    continue;
                }
                let k = match state.hunts.iter().position(|h| h.culprit == culprit) {
                    Some(k) => k,
                    None => {
                        state.hunts.push(Hunt {
                            culprit,
                            word: now,
                            searchers: Vec::new(),
                            hidden: None,
                        });
                        state.hunts.len() - 1
                    }
                };
                let h = &mut state.hunts[k];
                h.word = now;
                if let Some(who) = s.target
                    && let Some(p) = at(who)
                    && !h.searchers.iter().any(|x| x.who == who)
                {
                    // It is off to its place: heard once it gets there and stops.
                    h.searchers.push(Searcher {
                        who,
                        anchor: p,
                        still_since: now,
                        looked: true,
                        places: 0,
                    });
                }
                let player = at(culprit).is_some_and(|p| p.distance(ears) < PLAYER_M);
                if player && h.hidden.is_none_or(|v| !audio.is_playing(v)) {
                    let fs = audio.sample_rate();
                    let seed = audio.next_seed();
                    let wait = audio.is_offline();
                    let sound = Hunted::new(fs, seed, &mut recordings, wait);
                    let id = audio.play_boxed(Box::new(sound), PlayOptions::ui());
                    if !id.is_none() {
                        h.hidden = Some(id);
                        cues.write(AudioCue {
                            voice: id,
                            position: None,
                            name: "hunt.hidden".into(),
                            loudness: 0.2,
                        });
                    }
                }
            }
            "found" | "lost" | "settled" => {
                let Some(k) = state.hunts.iter().position(|h| h.culprit == culprit) else {
                    continue;
                };
                let h = state.hunts.remove(k);
                if let Some(v) = h.hidden {
                    let how = match s.kind.as_str() {
                        "found" => "found",
                        "lost" => "lost",
                        _ => "stop",
                    };
                    audio.set_param(v, how, 1.0);
                }
            }
            _ => {}
        }
    }
    // Over: no word for a long while, the culprit gone, or the hunt heard no more.
    state.hunts.retain(|h| {
        let over = !running || now - h.word > GIVE_UP_S || at(h.culprit).is_none();
        if over && let Some(v) = h.hidden {
            audio.set_param(v, "stop", 1.0);
        }
        !over
    });
    let indoors = indoors.as_deref();
    for h in &mut state.hunts {
        h.searchers.retain(|x| at(x.who).is_some());
        let culprit = at(h.culprit);
        let mut nearest = f32::INFINITY;
        for x in &mut h.searchers {
            let Some(p) = at(x.who) else {
                continue;
            };
            if let Some(c) = culprit {
                nearest = nearest.min(c.distance(p) as f32);
            }
            if p.distance(x.anchor) > STILL_M {
                x.anchor = p;
                x.still_since = now;
                x.looked = false;
                continue;
            }
            if x.looked || now - x.still_since < STILL_S || p.distance(ears) > HEAR_M {
                continue;
            }
            x.looked = true;
            let inside = indoors.is_some_and(|i| i.room_at(p).is_some_and(|r| r.indoor));
            let by_hide = spots.iter().any(|(u, t)| {
                matches!(&u.kind, SpotKind::Other(k) if k == "hide")
                    && t.translation().distance(p) < HIDE_M
            });
            // (Each searcher starts on a different one.)
            let look = Look::of(inside, by_hide, x.places + x.who.index_u32());
            x.places += 1;
            let fs = audio.sample_rate();
            let seed = audio.next_seed();
            let wait = audio.is_offline();
            let sound = look_sound(look, fs, seed, &mut recordings, wait);
            let where_ = p + DVec3::Y * 0.7;
            let id = audio.play_boxed(
                Box::new(sound),
                PlayOptions::at(where_).range(2.0, 40.0).reverb(0.3),
            );
            if !id.is_none() {
                cues.write(AudioCue {
                    voice: id,
                    position: Some(where_),
                    name: look.name().into(),
                    loudness: 0.35,
                });
            }
        }
        if let Some(v) = h.hidden {
            audio.set_param(v, "near", nearness(nearest));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn where_one_looks_picks_the_sound() {
        assert_eq!(Look::of(true, true, 0), Look::Rummage);
        assert_eq!(Look::of(false, true, 0), Look::Prod);
        assert_eq!(Look::of(false, false, 0), Look::Beat);
        assert_eq!(Look::of(false, false, 1), Look::Knock);
    }

    #[test]
    fn nearness_runs_from_far_to_close() {
        assert_eq!(nearness(30.0), 0.0);
        assert_eq!(nearness(1.0), 1.0);
        assert!(nearness(10.0) > 0.4 && nearness(10.0) < 0.7);
    }

    #[test]
    fn every_look_lasts_about_as_long_as_one_looks() {
        let mut recordings = Recordings::default();
        for look in [Look::Rummage, Look::Prod, Look::Beat, Look::Knock] {
            let mut f = look_sound(look, 48_000.0, 7, &mut recordings, false);
            let mut out = vec![0.0; 48_000 * 4];
            let n = f.fill(&mut out);
            let secs = n as f32 / 48_000.0;
            assert!((2.3..3.0).contains(&secs), "{look:?}: {secs} s");
            let peak = out[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.05 && peak < 0.99, "{look:?}: peak {peak}");
        }
    }

    #[test]
    fn the_heart_races_as_they_come_near_and_the_breath_is_held() {
        let fs = 48_000.0;
        let mut recordings = Recordings::default();
        let mut h = Hunted::new(fs, 3, &mut recordings, false);
        let mut far = vec![0.0; 48_000 * 6];
        assert_eq!(h.fill(&mut far), far.len());
        h.set_param("near", 1.0);
        let mut near = vec![0.0; 48_000 * 6];
        assert_eq!(h.fill(&mut near), near.len());
        // Louder near, and held: the breath gone, only the heart (below 120 Hz) heard.
        assert!(rms(&near[96_000..]) > 1.5 * rms(&far[96_000..]));
        assert!(h.held);
        // Beats a minute: counted from the beats sounding.
        assert!(h.rate > 130.0, "{}", h.rate);
        h.set_param("near", 0.0);
        let mut off = vec![0.0; 48_000 * 6];
        h.fill(&mut off);
        assert!(!h.held);
    }

    #[test]
    fn found_gasps_and_ends_and_got_away_breathes_out_and_ends() {
        let fs = 48_000.0;
        let mut recordings = Recordings::default();
        for (how, most) in [("found", 4.3), ("lost", 7.3), ("stop", 2.7)] {
            let mut h = Hunted::new(fs, 5, &mut recordings, false);
            h.set_param("near", 0.5);
            let mut out = vec![0.0; 48_000 * 2];
            h.fill(&mut out);
            h.set_param(how, 1.0);
            let mut out = vec![0.0; 48_000 * 10];
            let n = h.fill(&mut out);
            let secs = n as f32 / 48_000.0;
            assert!(secs < most && secs > most - 0.5, "{how}: {secs} s");
        }
    }
}
