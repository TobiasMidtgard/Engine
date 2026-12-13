//! Children at play, from the townsfolk's story events:
//!
//! * `play` (the one who is "it" the target, `item` `tag` or `hide_and_seek`, `amount` how
//!   many play): a game begins where they are.
//! * `tagged` (the chaser the actor, the one caught the target): a shriek from the one caught,
//!   and the chaser's laugh.
//! * `found_you` (the seeker the actor, the one found the target): a squeal and a giggle.
//!
//! Between them a game is heard as it goes: tag as laughter, shrieks and squeals off the
//! children running every second or two; hide and seek as stifled giggles from out of sight
//! while the seeker counts and goes round, and nothing much else. A game is heard until its
//! children have gone quiet for a while (half a minute for tag, longer for hide and seek, whose
//! seeking may run a minute and more without anyone found). The words ("You're it!", "Found
//! you!", "Ready or not!") are the townsfolk's barks, voiced by `speech.rs`.
//!
//! Recorded takes (assets/audio/play.json: children laughing, giggling, shrieking) play where
//! they have loaded; until then, and where none are, a child's voice is synthesised (the sung
//! voice of `singing.rs` with a child's short tract): "ha-ha-ha" falling, "hee-hee" quicker
//! and breathier, an "eee!" rising.

use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::Noise;
use crate::foley::Foley;
use crate::recordings::Recordings;
use crate::singing::{Onset, Singer, Syllable, Throat, Vowel};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound};

/// Tag goes quiet this long after its last tag before it is taken as over, seconds.
pub const TAG_QUIET_S: f64 = 30.0;
/// Hide and seek: counting (12 s) and seeking (up to 75 s) with no one found.
pub const HIDE_QUIET_S: f64 = 95.0;
/// Children are heard this far, meters.
pub const REACH_M: f32 = 55.0;
/// The seeker counts this long, seconds (`crates/npc` `play::COUNT_S`).
const COUNT_S: f64 = 12.0;

/// A child's cry at play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cry {
    /// "Ha-ha-ha", out loud.
    Laugh,
    /// "Hee-hee", quicker and lighter.
    Giggle,
    /// A scream of delight: caught, or nearly.
    Shriek,
    /// Found: an "eee!" and a giggle after it.
    Squeal,
    /// A giggle held in behind a hand, from a hiding place.
    Stifled,
}

impl Cry {
    pub const ALL: [Cry; 5] = [
        Cry::Laugh,
        Cry::Giggle,
        Cry::Shriek,
        Cry::Squeal,
        Cry::Stifled,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Cry::Laugh => "play.laugh",
            Cry::Giggle => "play.giggle",
            Cry::Shriek => "play.shriek",
            Cry::Squeal => "play.squeal",
            Cry::Stifled => "play.stifled",
        }
    }
}

/// The recorded takes of children at play.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/play.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/play.json: {e}");
                Vec::new()
            })
    })
}

/// One step of a synthesised cry.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Step {
    Sing(f32, Syllable, f32),
    Bend(f32),
    Hush,
}

/// A child's voice, synthesised, a step at a time.
pub(crate) struct Voice {
    singer: Singer,
    pub(crate) steps: Vec<(f32, Step)>,
    next: usize,
    t: f32,
    dt: f32,
    pub(crate) gain: f32,
}

impl Voice {
    fn new(fs: f32, seed: u64, breath: f32, press: f32) -> Self {
        let mut r = Noise::new(seed | 1);
        let throat = Throat {
            tract: r.range(1.28, 1.4),
            breath,
            rough: r.range(0.05, 0.2),
            press,
        };
        Self::with_throat(fs, throat, seed)
    }

    /// Anyone's voice: a grown-up's throat, a speaker's cast voice.
    pub(crate) fn with_throat(fs: f32, throat: Throat, seed: u64) -> Self {
        Self {
            singer: Singer::new(fs, throat, seed),
            steps: Vec::new(),
            next: 0,
            t: 0.0,
            dt: 1.0 / fs,
            gain: 1.0,
        }
    }

    /// Short syllables one after another: `count` of them from `at` s, `on` s each with `gap`
    /// s between, from `hz` falling by `fall` each, `loud` fading by `fade` each. When it ends.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn pulses(
        &mut self,
        at: f32,
        count: usize,
        syl: Syllable,
        hz: f32,
        fall: f32,
        loud: f32,
        fade: f32,
        on: f32,
        gap: f32,
    ) -> f32 {
        let mut t = at;
        let (mut hz, mut loud) = (hz, loud);
        for _ in 0..count {
            self.steps.push((t, Step::Sing(hz, syl, loud)));
            self.steps.push((t + on * 0.6, Step::Bend(hz * 0.93)));
            self.steps.push((t + on, Step::Hush));
            t += on + gap;
            hz *= fall;
            loud *= fade;
        }
        t
    }

    pub(crate) fn sample(&mut self) -> f32 {
        while let Some(&(at, step)) = self.steps.get(self.next) {
            if at > self.t {
                break;
            }
            match step {
                Step::Sing(hz, syl, loud) => self.singer.sing(hz, syl, loud, 0.0, false),
                Step::Bend(hz) => self.singer.bend(hz),
                Step::Hush => self.singer.hush(),
            }
            self.next += 1;
        }
        self.t += self.dt;
        self.singer.sample() * self.gain
    }
}

/// A child's cry: a recorded take, or a voice synthesised for it.
pub struct ChildCry {
    foley: Foley,
    voice: Option<Voice>,
}

impl Sound for ChildCry {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let n = self.foley.fill(out);
        if let Some(v) = &mut self.voice {
            for o in &mut out[..n] {
                *o += v.sample();
            }
        }
        n
    }
}

/// A cry, `seed` choosing the child and the take.
pub fn cry(c: Cry, fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> ChildCry {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4348_494C));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x504C_4159),
    };
    let taken = match c {
        Cry::Laugh => rec.take(&mut f, "laugh", 0.0, 0.1, 2.2),
        Cry::Giggle => rec.take(&mut f, "giggle", 0.0, 0.07, 1.8),
        Cry::Shriek => rec.take(&mut f, "shriek", 0.0, 0.12, 1.4),
        Cry::Squeal => {
            let a = rec.take(&mut f, "shriek", 0.0, 0.1, 0.8);
            rec.take(&mut f, "giggle", 0.7, 0.06, 1.4) || a
        }
        Cry::Stifled => rec.take(&mut f, "giggle", 0.0, 0.025, 1.2),
    };
    if taken {
        f.last(0.2);
        return ChildCry {
            foley: f,
            voice: None,
        };
    }
    // A child's voice: high and quick.
    let hz = rng.range(330.0, 450.0);
    let (breath, press) = match c {
        Cry::Shriek | Cry::Squeal => (0.15, 0.9),
        Cry::Giggle => (0.45, 0.4),
        Cry::Stifled => (0.8, 0.2),
        Cry::Laugh => (0.3, 0.6),
    };
    let mut v = Voice::new(fs, seed, breath, press);
    let end = match c {
        Cry::Laugh => {
            let n = 3 + (rng.next_u32() % 4) as usize;
            v.pulses(
                0.0,
                n,
                Syllable(Onset::H, Vowel::A),
                hz,
                0.96,
                0.9,
                0.85,
                rng.range(0.1, 0.13),
                rng.range(0.05, 0.08),
            )
        }
        Cry::Giggle | Cry::Stifled => {
            let n = 4 + (rng.next_u32() % 4) as usize;
            if c == Cry::Stifled {
                v.gain = 0.35;
            }
            v.pulses(
                0.0,
                n,
                Syllable(Onset::H, Vowel::I),
                hz * 1.25,
                0.97,
                0.6,
                0.88,
                rng.range(0.06, 0.08),
                rng.range(0.04, 0.06),
            )
        }
        Cry::Shriek => {
            let top = hz * rng.range(2.2, 2.7);
            let len = rng.range(0.4, 0.65);
            v.steps.push((
                0.0,
                Step::Sing(top * 0.8, Syllable(Onset::None, Vowel::I), 1.0),
            ));
            v.steps.push((0.05, Step::Bend(top)));
            v.steps.push((len * 0.75, Step::Bend(top * 0.85)));
            v.steps.push((len, Step::Hush));
            len + 0.1
        }
        Cry::Squeal => {
            let top = hz * rng.range(1.9, 2.3);
            v.steps.push((
                0.0,
                Step::Sing(top * 0.75, Syllable(Onset::None, Vowel::I), 0.9),
            ));
            v.steps.push((0.04, Step::Bend(top)));
            v.steps.push((0.3, Step::Hush));
            v.pulses(
                0.42,
                4,
                Syllable(Onset::H, Vowel::I),
                hz * 1.2,
                0.97,
                0.55,
                0.85,
                0.07,
                0.05,
            )
        }
    };
    f.last(end + 0.15);
    ChildCry {
        foley: f,
        voice: Some(v),
    }
}

/// A game heard.
#[derive(Debug, Clone)]
struct Game {
    /// Who is "it" (chasing or seeking).
    it: Entity,
    /// The children heard in it so far ("it" and everyone tagged or found).
    kids: Vec<Entity>,
    hide: bool,
    /// When this round began (the seeker's count), and the last event.
    began: f64,
    last: f64,
    /// When the next cry is due.
    next: f64,
    /// Where it began.
    base: DVec3,
}

impl Game {
    fn over(&self, now: f64) -> bool {
        now - self.last > if self.hide { HIDE_QUIET_S } else { TAG_QUIET_S }
    }

    fn has(&self, e: Option<Entity>) -> bool {
        e.is_some_and(|e| self.kids.contains(&e))
    }

    fn join(&mut self, e: Option<Entity>) {
        if let Some(e) = e
            && !self.kids.contains(&e)
        {
            self.kids.push(e);
        }
    }
}

/// The games going on.
#[derive(Resource, Default)]
pub(crate) struct Playground {
    games: Vec<Game>,
    rng: Option<Noise>,
}

/// What a game's story event is heard as (and does to the game).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Played {
    Begun { hide: bool },
    Tagged,
    Found,
}

impl Played {
    pub fn of(kind: &str, item: &str) -> Option<Played> {
        match kind {
            "play" => Some(Played::Begun {
                hide: item.contains("hide"),
            }),
            "tagged" => Some(Played::Tagged),
            "found_you" => Some(Played::Found),
            _ => None,
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn play_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    mut ground: ResMut<Playground>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    if !audio.is_running() || !settings.play {
        stories.clear();
        ground.games.clear();
        return;
    }
    let now = time.elapsed_secs_f64();
    let listener = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let ground = &mut *ground;
    let rng = ground.rng.get_or_insert_with(|| Noise::new(0x5441_4721));
    let at = |e: Option<Entity>| e.and_then(|e| places.get(e).ok()).map(|t| t.translation());
    // Cries to play: what, where, following whom, how loud.
    let mut heard: Vec<(Cry, DVec3, Option<Entity>, f32)> = Vec::new();
    for s in stories.read() {
        let Some(p) = Played::of(&s.kind, &s.item) else {
            continue;
        };
        let g = ground
            .games
            .iter()
            .position(|g| g.has(s.target) || g.has(s.actor));
        match p {
            Played::Begun { hide } => {
                let Some(it) = s.target else { continue };
                let base = at(Some(it)).unwrap_or(listener);
                let next = now + if hide { 2.5 } else { 1.0 };
                match g {
                    Some(i) => {
                        let g = &mut ground.games[i];
                        g.it = it;
                        g.hide = hide;
                        g.began = now;
                        g.last = now;
                        g.next = next;
                        g.base = base;
                    }
                    None => ground.games.push(Game {
                        it,
                        kids: vec![it],
                        hide,
                        began: now,
                        last: now,
                        next,
                        base,
                    }),
                }
                // Off they run: a whoop or a laugh as the game starts.
                heard.push((
                    if hide { Cry::Giggle } else { Cry::Laugh },
                    base,
                    Some(it),
                    -2.0,
                ));
            }
            Played::Tagged | Played::Found => {
                let tagged = p == Played::Tagged;
                let i = match g {
                    Some(i) => i,
                    None => {
                        let Some(it) = s.actor else { continue };
                        ground.games.push(Game {
                            it,
                            kids: vec![it],
                            hide: !tagged,
                            began: now,
                            last: now,
                            next: now + 1.5,
                            base: at(Some(it)).unwrap_or(listener),
                        });
                        ground.games.len() - 1
                    }
                };
                let g = &mut ground.games[i];
                g.join(s.actor);
                g.join(s.target);
                g.last = now;
                if tagged {
                    g.hide = false;
                    if let Some(t) = s.target {
                        g.it = t;
                    }
                }
                // Keep the next cry clear of this one.
                g.next = g.next.max(now + 1.2);
                if let Some(p) = at(s.target).or(at(s.actor)) {
                    heard.push((
                        if tagged { Cry::Shriek } else { Cry::Squeal },
                        p,
                        s.target,
                        0.0,
                    ));
                }
                if let Some(p) = at(s.actor)
                    && rng.chance(0.7)
                {
                    heard.push((Cry::Laugh, p, s.actor, -3.0));
                }
            }
        }
    }
    ground
        .games
        .retain(|g| !g.over(now) && places.get(g.it).is_ok());
    for g in &mut ground.games {
        if now < g.next {
            continue;
        }
        if !g.hide {
            // Tag: someone running laughs, shrieks or squeals every second or two.
            g.next = now + rng.range(0.7, 2.2) as f64;
            let who = g.kids[(rng.next_u32() as usize) % g.kids.len()];
            let Some(p) = at(Some(who)) else { continue };
            let r = rng.uniform();
            let c = if r < 0.35 {
                Cry::Laugh
            } else if r < 0.6 {
                Cry::Giggle
            } else if r < 0.85 {
                Cry::Shriek
            } else {
                Cry::Squeal
            };
            heard.push((c, p, Some(who), rng.range(-7.0, -1.0)));
        } else {
            // Hide and seek: a giggle held in, from somewhere out of sight round the base.
            let counting = now - g.began < COUNT_S;
            g.next = now
                + if counting {
                    rng.range(2.5, 5.0)
                } else {
                    rng.range(5.0, 11.0)
                } as f64;
            let a = rng.range(0.0, std::f32::consts::TAU) as f64;
            let d = rng.range(6.0, 16.0) as f64;
            let p = g.base + DVec3::new(a.cos() * d, 0.6, a.sin() * d);
            heard.push((Cry::Stifled, p, None, rng.range(-4.0, 0.0)));
        }
    }
    for (c, p, follow, gain) in heard {
        if p.distance(listener) > REACH_M as f64 {
            continue;
        }
        let seed = audio.next_seed();
        let f = cry(c, fs, seed, &mut recordings, wait);
        let mut opts = PlayOptions::at(p)
            .range(2.0, REACH_M)
            .reverb(0.2)
            .gain_db(gain);
        if let Some(e) = follow {
            opts = opts.follow(e);
        }
        let id = audio.play_boxed(Box::new(f), opts);
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: c.name().into(),
                loudness: 0.25,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn play_events_say_what_is_heard() {
        assert_eq!(
            Played::of("play", "tag"),
            Some(Played::Begun { hide: false })
        );
        assert_eq!(
            Played::of("play", "hide_and_seek"),
            Some(Played::Begun { hide: true })
        );
        assert_eq!(Played::of("tagged", "tag"), Some(Played::Tagged));
        assert_eq!(
            Played::of("found_you", "hide_and_seek"),
            Some(Played::Found)
        );
        assert_eq!(Played::of("bought", "bread"), None);
    }

    #[test]
    fn every_cry_is_short_heard_and_not_clipping() {
        let fs = 48_000.0;
        let mut recordings = Recordings::default();
        for c in Cry::ALL {
            for seed in [1u64, 7, 99] {
                let mut s = cry(c, fs, seed, &mut recordings, false);
                let mut out = vec![0.0; (fs * 4.0) as usize];
                let n = s.fill(&mut out);
                let secs = n as f32 / fs;
                assert!(secs > 0.2 && secs < 3.0, "{c:?} lasts {secs} s");
                let peak = out[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
                assert!(peak > 0.02 && peak < 1.0, "{c:?} peaks at {peak}");
            }
        }
    }
}
