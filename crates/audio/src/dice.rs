//! Bones at the inns' tables (the RPG's dice game), heard at the dice tray.
//!
//! * **The shake** (trigger `dice_shake` on the tray): the dice rattled in the leather cup, a
//!   hollow knocking clatter muffled by the leather.
//! * **The throw** (trigger `dice_throw`): the dice spill out onto the felt-lined tray and
//!   tumble for about a second, each bouncing three times lower and quicker, knocking into one
//!   another and the tray's wooden rim, then rolling to a stop.
//! * **They settle** (trigger `dice_land`): the last die tipping over onto its face.
//! * **Set aside** (trigger `dice_keep`): the dice that counted pushed across the felt onto the
//!   tray's wooden ledge.
//! * **Swept back** (trigger `dice_gather`): the dice scraped together across the felt and
//!   dropped back into the cup.
//! * **Won or lost** (trigger `dice_pay` on the tray, with the story event `dice_won` /
//!   `dice_lost` the same frame, `amount` the stake): the coins on the table scooped up, or
//!   pushed across to the other player, more of them the bigger the stake.
//!
//! The tray's param `dice_left` (1..6) says how many dice are in play (those set aside stay
//! out); six when unset. From recordings where the takes are in (`assets/audio/dice.json`:
//! `dice_shake`, `dice_throw`, `dice_sweep`, `dice_gather`, `dice_single`, and the `coins` of the work
//! takes), synthesized otherwise.

use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// The dice are heard within this, m (a quiet table game).
pub const DICE_M: f32 = 14.0;
/// Dice in the game.
pub const DICE: usize = 6;
/// How long a throw tumbles, s (the RPG's dice take about 0.95 s and three bounces).
pub const TUMBLE_S: f32 = 0.95;
/// A won or lost game is placed at the tray last played within this long, s, else at the
/// player.
const TRAY_REMEMBERED_S: f64 = 120.0;

/// Recorded takes: `dice_shake` (dice rattled in a cup), `dice_throw` (dice thrown and
/// tumbling on wood or felt), `dice_sweep` (dice swept off felt), `dice_gather` (dice dropped
/// into a cup), `dice_single` (one die rolled).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/dice.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/dice.json: {e}");
                Vec::new()
            })
    })
}

/// One moment of a game of dice heard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Toss {
    /// The cup shaken, with this many dice in it.
    Shake(usize),
    /// This many dice thrown.
    Throw(usize),
    /// The last die settling.
    Land,
    /// The dice that counted slid aside to the tray's ledge.
    Keep,
    /// This many dice swept back into the cup.
    Gather(usize),
    /// The game won, its stake.
    Won(f32),
    /// The game lost, its stake.
    Lost(f32),
}

impl Toss {
    /// The moment a trigger on the tray stands for, with `left` dice in play.
    pub fn of_trigger(name: &str, left: usize) -> Option<Self> {
        let n = left.clamp(1, DICE);
        match name {
            "dice_shake" => Some(Toss::Shake(n)),
            "dice_throw" => Some(Toss::Throw(n)),
            "dice_land" => Some(Toss::Land),
            "dice_keep" => Some(Toss::Keep),
            // Everything goes back in the cup, the dice set aside too.
            "dice_gather" => Some(Toss::Gather(DICE)),
            _ => None,
        }
    }

    /// The moment a story event stands for.
    pub fn of_story(kind: &str, stake: f64) -> Option<Self> {
        let stake = (stake as f32).max(0.0);
        match kind {
            "dice_won" => Some(Toss::Won(stake)),
            "dice_lost" => Some(Toss::Lost(stake)),
            _ => None,
        }
    }

    fn cue(self) -> &'static str {
        match self {
            Toss::Shake(_) => "dice.shake",
            Toss::Throw(_) => "dice.throw",
            Toss::Land => "dice.land",
            Toss::Keep => "dice.keep",
            Toss::Gather(_) => "dice.gather",
            Toss::Won(_) => "dice.won",
            Toss::Lost(_) => "dice.lost",
        }
    }
}

/// A bone die knocking on something: a short bright click (the die) over a dull knock (felt on
/// wood, or the rim when `rim`).
fn knock(f: &mut Foley, rng: &mut Noise, at: f32, amp: f32, rim: bool) {
    let fs = f.fs;
    f.strike(
        at,
        0.0003,
        amp * rng.range(0.8, 1.1),
        modes(
            fs,
            rng.range(2_600.0, 3_800.0),
            &[(1.0, 0.012, 1.0), (1.63, 0.008, 0.6), (2.41, 0.005, 0.35)],
        ),
    );
    let (hz, t60, body) = if rim {
        (rng.range(380.0, 520.0), 0.05, 0.9)
    } else {
        (rng.range(150.0, 230.0), 0.025, 0.5)
    };
    f.strike(
        at,
        0.001,
        amp * body,
        modes(fs, hz, &[(1.0, t60, 1.0), (2.3, t60 * 0.6, 0.3)]),
    );
}

/// Two dice knocking together: just the click, brighter.
fn clack(f: &mut Foley, rng: &mut Noise, at: f32, amp: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.0002,
        amp * rng.range(0.7, 1.0),
        modes(
            fs,
            rng.range(3_400.0, 4_600.0),
            &[(1.0, 0.009, 1.0), (1.52, 0.006, 0.5)],
        ),
    );
}

/// Dice rattling inside the leather cup for `len` s: knocks muffled by the leather, coming in
/// beats as the cup is shaken.
fn rattle(f: &mut Foley, rng: &mut Noise, at: f32, len: f32, n: usize, amp: f32) {
    let fs = f.fs;
    let beat = rng.range(0.11, 0.15);
    let mut t = at;
    while t < at + len {
        // Each shake throws the dice against the cup's end: a muffled thump, and the dice
        // clicking off one another.
        f.burst(t, 0.03, Biquad::lowpass(fs, 700.0, 0.7), amp * 0.5, 0.002);
        for _ in 0..n.max(1) {
            let dt = rng.range(0.0, beat * 0.7);
            let fs = f.fs;
            f.strike(
                t + dt,
                0.0004,
                amp * rng.range(0.25, 0.6),
                modes(
                    fs,
                    rng.range(1_700.0, 2_600.0),
                    &[(1.0, 0.01, 1.0), (1.7, 0.006, 0.4)],
                ),
            );
        }
        t += beat * rng.range(0.85, 1.15);
    }
}

/// The dice thrown: `n` of them leave the cup, bounce three times each and roll to rest within
/// [`TUMBLE_S`].
fn tumble(f: &mut Foley, rng: &mut Noise, n: usize, amp: f32) {
    let fs = f.fs;
    // Out of the cup: a hollow knock off its lip.
    f.burst(
        0.0,
        0.04,
        Biquad::bandpass(fs, 600.0, 1.2),
        amp * 0.25,
        0.003,
    );
    for _ in 0..n {
        let mut t = rng.range(0.03, 0.12);
        let mut gap = rng.range(0.16, 0.24);
        let mut a = amp * rng.range(0.8, 1.0);
        for k in 0..3 {
            let rim = k > 0 && rng.next_u32().is_multiple_of(5);
            knock(f, rng, t, a, rim);
            // A neighbour knocked on the way.
            if rng.next_u32().is_multiple_of(3) {
                let at = t + rng.range(0.01, gap * 0.6);
                clack(f, rng, at, a * 0.6);
            }
            t += gap;
            gap *= rng.range(0.55, 0.7);
            a *= rng.range(0.5, 0.65);
        }
        // Rolling over its edges on the felt: a short run of soft ticks, slowing.
        let mut tick = rng.range(0.03, 0.05);
        while t < TUMBLE_S - 0.05 && a > amp * 0.03 {
            knock(f, rng, t, a * 0.6, false);
            t += tick;
            tick *= rng.range(1.25, 1.5);
            a *= 0.7;
        }
    }
    // The felt hiss of them all sliding.
    let s = f.burst(
        0.05,
        TUMBLE_S * 0.7,
        Biquad::bandpass(fs, 2_400.0, 0.7),
        amp * 0.04 * (n as f32 / DICE as f32).sqrt(),
        0.05,
    );
    s.grains = 0.6;
}

/// Coins on the table, `stake` of them heard: scooped toward the player when `won`, pushed
/// across when not.
fn coins(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, stake: f32, won: bool) -> f32 {
    let fs = f.fs;
    let size = (0.5 + stake.max(1.0).log10() * 0.4).clamp(0.5, 1.4);
    // A palm on the table first.
    f.burst(
        at,
        0.03,
        Biquad::lowpass(fs, 400.0, 0.8),
        0.12 * size,
        0.002,
    );
    let len = if won { 1.4 } else { 0.9 };
    if !rec.take(f, "coins", at + 0.05, 0.018 * size, len) {
        let n = (6.0 * size) as usize + 3;
        let mut t = at + 0.05;
        for _ in 0..n {
            f.strike(
                t,
                0.0003,
                0.08 * rng.range(0.5, 1.0),
                modes(
                    fs,
                    rng.range(4_000.0, 6_500.0),
                    &[(1.0, 0.08, 1.0), (1.47, 0.06, 0.5), (2.09, 0.04, 0.3)],
                ),
            );
            t += rng.range(0.02, len / n as f32 * 1.6);
        }
        let s = f.burst(
            at + 0.05,
            len * 0.8,
            Biquad::bandpass(fs, 3_000.0, 0.8),
            0.015,
            0.1,
        );
        s.grains = 0.7;
    }
    at + len + 0.05
}

/// One moment of dice, and how long it lasts (s).
pub(crate) fn toss_sound(
    fs: f32,
    toss: Toss,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> (Foley, f32) {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4449_4345));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x424f_4e45),
    };
    let len = match toss {
        Toss::Shake(n) => {
            let len = rng.range(0.7, 1.1);
            let amp = 0.16 * (n as f32 / DICE as f32).sqrt();
            if !rec.take(&mut f, "dice_shake", 0.0, 0.012 * amp / 0.16, len) {
                rattle(&mut f, &mut rng, 0.0, len, n, amp);
            }
            len
        }
        Toss::Throw(n) => {
            let amp = 0.22;
            let few = (n as f32 / DICE as f32).sqrt();
            let took = if n == 1 {
                rec.take(&mut f, "dice_single", 0.0, 0.018, TUMBLE_S + 0.2)
            } else {
                rec.take(&mut f, "dice_throw", 0.0, 0.02 * few, TUMBLE_S + 0.25)
            };
            if !took {
                tumble(&mut f, &mut rng, n, amp);
            }
            TUMBLE_S + 0.25
        }
        Toss::Keep => {
            // Pushed across the felt with a finger, knocking together, onto the wooden ledge.
            let s = f.burst(0.0, 0.25, Biquad::bandpass(fs, 1_600.0, 0.8), 0.02, 0.04);
            s.grains = 0.7;
            for _ in 0..3 {
                let at = rng.range(0.02, 0.2);
                clack(&mut f, &mut rng, at, 0.08);
            }
            knock(&mut f, &mut rng, 0.26, 0.12, true);
            knock(&mut f, &mut rng, 0.31, 0.07, true);
            0.45
        }
        Toss::Land => {
            // The last die tips over: a tick and a softer one.
            knock(&mut f, &mut rng, 0.0, 0.2, false);
            let at = rng.range(0.05, 0.08);
            knock(&mut f, &mut rng, at, 0.08, false);
            0.3
        }
        Toss::Gather(n) => {
            // Swept together across the felt, knocking ...
            if !rec.take(&mut f, "dice_sweep", 0.0, 0.012, 0.6) {
                let s = f.burst(0.0, 0.35, Biquad::bandpass(fs, 1_800.0, 0.8), 0.03, 0.05);
                s.grains = 0.8;
                for _ in 0..n {
                    let at = rng.range(0.02, 0.32);
                    clack(&mut f, &mut rng, at, 0.1);
                }
            }
            // ... and dropped into the cup.
            if !rec.take(&mut f, "dice_gather", 0.45, 0.015, 0.75) {
                rattle(&mut f, &mut rng, 0.45, 0.2, n, 0.07);
            }
            1.25
        }
        Toss::Won(stake) => coins(&mut f, &mut rng, &mut rec, 0.0, stake, true),
        Toss::Lost(stake) => coins(&mut f, &mut rng, &mut rec, 0.0, stake, false),
    };
    f.last(len + 0.1);
    (f, len)
}

/// Where dice were played lately: each tray, and when.
#[derive(Resource, Default)]
pub struct DiceTables {
    trays: Vec<(DVec3, f64)>,
    played: u64,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn dice_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    mut stories: MessageReader<StoryEvent>,
    bodies: Query<(&GlobalTransform, Option<&AnimationParams>)>,
    mut state: ResMut<DiceTables>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let mut moments: Vec<(DVec3, Toss)> = Vec::new();
    let mut pays: Vec<DVec3> = Vec::new();
    let now = time.elapsed_secs_f64();
    for t in triggers.read() {
        if !t.name.starts_with("dice_") {
            continue;
        }
        let Ok((at, p)) = bodies.get(t.entity) else {
            continue;
        };
        let left = p.map_or(0.0, |p| p.get("dice_left"));
        let left = if left >= 0.5 {
            left.round() as usize
        } else {
            DICE
        };
        let at = at.translation();
        state.trays.retain(|(p, _)| p.distance(at) > 0.5);
        state.trays.push((at, now));
        // The stake changing hands: the coins are heard with the story's won or lost.
        if t.name == "dice_pay" {
            pays.push(at);
            continue;
        }
        let Some(toss) = Toss::of_trigger(&t.name, left) else {
            continue;
        };
        moments.push((at, toss));
    }
    state
        .trays
        .retain(|(_, when)| now - when < TRAY_REMEMBERED_S);
    for s in stories.read() {
        let Some(toss) = Toss::of_story(&s.kind, s.amount) else {
            continue;
        };
        let player = s
            .actor
            .and_then(|e| bodies.get(e).ok())
            .map(|(t, _)| t.translation());
        // At the tray paying out this frame, else the one the player sat at (the nearest
        // played lately), else the latest tray.
        let paying = (!pays.is_empty()).then(|| {
            let i = player.map_or(0, |p| {
                (0..pays.len())
                    .min_by(|&a, &b| pays[a].distance(p).total_cmp(&pays[b].distance(p)))
                    .unwrap_or(0)
            });
            pays.swap_remove(i)
        });
        let tray = paying.or_else(|| match player {
            Some(p) => state
                .trays
                .iter()
                .filter(|(t, _)| t.distance(p) < 4.0)
                .min_by(|a, b| a.0.distance(p).total_cmp(&b.0.distance(p)))
                .map(|(t, _)| *t),
            None => state.trays.last().map(|(t, _)| *t),
        });
        let at = match (tray, player) {
            (Some(t), _) => t,
            (None, Some(p)) => p + DVec3::Y * 0.8,
            (None, None) => continue,
        };
        moments.push((at, toss));
    }
    // A stake paid with no word of who won: coins pushed across.
    moments.extend(pays.into_iter().map(|at| (at, Toss::Lost(10.0))));
    if !audio.is_running() || !settings.dice {
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (at, toss) in moments {
        if at.distance(ears) > f64::from(DICE_M) {
            continue;
        }
        state.played += 1;
        let seed = 0x4449_0000 ^ state.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let (f, _) = toss_sound(fs, toss, seed, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(at)
                .range(0.8, DICE_M)
                .gain_db(match toss {
                    Toss::Won(_) => 3.0,
                    _ => -2.0,
                })
                .reverb(0.25),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: toss.cue().into(),
                loudness: 0.05,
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
    fn dice_moments_are_told_from_the_tray_and_the_story() {
        assert_eq!(Toss::of_trigger("dice_shake", 6), Some(Toss::Shake(6)));
        assert_eq!(Toss::of_trigger("dice_throw", 2), Some(Toss::Throw(2)));
        assert_eq!(Toss::of_trigger("dice_throw", 0), Some(Toss::Throw(1)));
        assert_eq!(Toss::of_trigger("dice_throw", 9), Some(Toss::Throw(6)));
        assert_eq!(Toss::of_trigger("dice_land", 3), Some(Toss::Land));
        assert_eq!(Toss::of_trigger("dice_keep", 3), Some(Toss::Keep));
        assert_eq!(Toss::of_trigger("dice_gather", 2), Some(Toss::Gather(6)));
        assert_eq!(Toss::of_trigger("throw", 6), None);
        assert_eq!(Toss::of_story("dice_won", 20.0), Some(Toss::Won(20.0)));
        assert_eq!(Toss::of_story("dice_lost", -3.0), Some(Toss::Lost(0.0)));
        assert_eq!(Toss::of_story("fish_caught", 1.0), None);
    }

    #[test]
    fn every_moment_is_heard_none_clip_and_six_dice_clatter_more_than_one() {
        let mut rec = Recordings::default();
        let mut run = |t: Toss| {
            let (mut f, _) = toss_sound(FS, t, 5, &mut rec, false);
            let mut buf = vec![0.0f32; (3.0 * FS) as usize];
            let n = f.fill(&mut buf);
            let peak = buf[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.01 && peak < 0.99, "{t:?} {peak}");
            buf[..n].iter().map(|v| v * v).sum::<f32>()
        };
        run(Toss::Shake(6));
        run(Toss::Land);
        run(Toss::Keep);
        run(Toss::Gather(6));
        run(Toss::Won(50.0));
        run(Toss::Lost(5.0));
        assert!(run(Toss::Throw(6)) > run(Toss::Throw(1)));
    }
}
