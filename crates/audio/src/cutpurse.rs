//! A cutpurse in the street players' crowd (NPC AI's `cutpurse.rs`): the lift, the crowd
//! stirring as the thief runs, the struggle when it is caught, and the robbed finding out.
//!
//! * **The lift** (story event `cut_purse`, the mark the target): a knife's two quick snips at
//!   the purse strings by the mark's belt, the pouch eased away with a muffled chink of its
//!   coins and a brush of cloth. Only heard close by: it is meant to go unnoticed.
//! * **The run** (story `fled`): the ring stirs where the thief breaks from it, a gasp and a
//!   rising murmur (the shouts themselves are the hue and cry, `alarm.rs`).
//! * **Caught** (story `seized`): hands on the collar, the thief's grunt as it is wrenched
//!   round and slammed into the cobbles or a wall, a struggle of cloth and boots, a seam
//!   tearing, the cut purse dropped with its coins skittering away on the stones, and then
//!   the two of them panting; the crowd cheers if the catch was made among it.
//! * **The robbed at the hat** (story `purse_gone`, the giver the actor): two pats at the belt,
//!   the cut strings felt, a long breath out.
//! * **A lift felt** (Animation trigger `pat_purse` on the mark with no `purse_gone`): the
//!   same hand clapped to the belt where the purse was, just after the snips.
//!
//! Robert Greene's "nip" and "foist" (1591-92) worked the crowds round plays and fairs; the
//! sounds here are the small ones of their trade and the noise of its end.

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::AnimationTrigger;

use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// A lift is heard only this near, m.
pub const LIFT_M: f64 = 9.0;
/// The run and the catch are heard within this, m (a market square).
pub const SCUFFLE_M: f64 = 45.0;
/// The purse hangs this high on a belt, m.
const BELT_H: f64 = 0.9;
/// The ring cheers a catch made within this of where its thief broke from it, m.
const CHEER_M: f64 = 15.0;
/// Where thieves ran from, remembered this long, s.
const RAN_S: f64 = 120.0;

/// The robbed, the run and the catches heard.
#[derive(Resource, Default)]
pub struct Cutpurses {
    /// Thieves running: (thief, where it broke from the ring, when).
    ran: Vec<(Entity, DVec3, f64)>,
    /// `pat_purse` waiting [`PAT_WAIT_S`] to see whether it is the hat's `purse_gone` (heard
    /// with that), and the `purse_gone`s just heard: (who, when).
    pats: Vec<(Entity, f64)>,
    gone: Vec<(Entity, f64)>,
}

/// A `pat_purse` and the `purse_gone` it may go with arrive within this of each other, s.
pub const PAT_WAIT_S: f64 = 0.3;

fn foley<'a>(
    fs: f32,
    seed: u64,
    recordings: &'a mut Recordings,
    wait: bool,
) -> (Foley, Rec<'a>, Noise) {
    (
        Foley::new(fs, Noise::new(seed ^ 0x4e49_5050)),
        Rec {
            recordings,
            wait,
            rng: Noise::new(seed ^ 0x464f_4953),
        },
        Noise::new(seed | 1),
    )
}

/// The lift: a knife snipping the purse strings, the pouch's coins chinking in the leather as
/// it is eased away, a brush of cloth.
pub(crate) fn lift_sound(
    fs: f32,
    seed: u64,
    coins: u32,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    // Two snips: steel on steel through a cord, bright and short.
    for (k, at) in [0.0f32, rng.range(0.16, 0.24)].into_iter().enumerate() {
        let force = if k == 0 { 0.5 } else { 0.65 };
        f.strike(
            at,
            0.003,
            force,
            modes(
                fs,
                rng.range(5_400.0, 6_600.0),
                &[(1.0, 0.02, 1.0), (1.71, 0.012, 0.5), (2.43, 0.008, 0.3)],
            ),
        );
        let s = f.burst(at, 0.012, Biquad::bandpass(fs, 3_800.0, 1.4), 0.3, 0.002);
        s.grains = 0.3;
    }
    // The cord giving, a dull tug.
    f.burst(0.3, 0.04, Biquad::lowpass(fs, 600.0, 0.8), 0.18, 0.01);
    // The pouch eased away: cloth, and the coins inside, muffled by the leather.
    let at = 0.42;
    if !rec.take(&mut f, "cloth", at, 0.03, 0.5) {
        let s = f.burst(at, 0.35, Biquad::bandpass(fs, 1_900.0, 0.8), 0.04, 0.12);
        s.grains = 0.6;
    }
    let chinks = (coins as usize).clamp(2, 5);
    for k in 0..chinks {
        let t = at + 0.08 + 0.07 * k as f32 + rng.range(0.0, 0.04);
        f.strike(
            t,
            0.002,
            rng.range(0.1, 0.18),
            modes(
                fs,
                rng.range(2_600.0, 3_400.0),
                &[(1.0, 0.025, 1.0), (2.76, 0.012, 0.4)],
            ),
        );
    }
    f.last(1.2);
    f
}

/// The ring stirring where the thief broke from it: a gasp and a rising murmur.
pub(crate) fn stir_sound(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    if !rec.take(&mut f, "crowd_gasp", 0.0, 0.04, 2.0) {
        rec.take(&mut f, "crowd_ooh", 0.0, 0.035, 2.0);
    }
    rec.take(&mut f, "crowd_murmur", rng.range(0.5, 0.8), 0.03, 3.5);
    f.last(4.2);
    f
}

/// Caught: grabbed and wrenched round, slammed down, a struggle of cloth and boots, a seam
/// tearing, the purse dropped with its coins skittering away, and the two of them panting;
/// a cheer from the crowd if it was there to see it.
pub(crate) fn seized_sound(
    fs: f32,
    seed: u64,
    coins: u32,
    cheer: bool,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    // Hands on the collar.
    if !rec.take(&mut f, "grab", 0.0, 0.05, 0.4) {
        let s = f.burst(0.0, 0.12, Biquad::bandpass(fs, 1_500.0, 0.9), 0.12, 0.01);
        s.grains = 0.6;
    }
    rec.take(&mut f, "cloth", 0.05, 0.05, 0.5);
    // The thief's grunt as it is wrenched round and slammed down.
    rec.take(&mut f, "effort", 0.22, 0.045, 0.6);
    let down = rng.range(0.38, 0.46);
    if !rec.take(&mut f, "fall", down, 0.07, 1.0) {
        f.burst(down, 0.12, Biquad::lowpass(fs, 220.0, 0.8), 0.6, 0.004);
        f.burst(down, 0.05, Biquad::bandpass(fs, 1_100.0, 0.8), 0.15, 0.003);
    }
    // The struggle: cloth, boots scraping the stones, knees and elbows.
    let mut t = down + 0.35;
    let until = down + 2.2;
    while t < until {
        let r = rng.range(0.0, 1.0);
        if r < 0.4 {
            if !rec.take(&mut f, "cloth", t, rng.range(0.03, 0.05), 0.4) {
                let s = f.burst(t, 0.2, Biquad::bandpass(fs, 1_800.0, 0.8), 0.07, 0.04);
                s.grains = 0.6;
            }
        } else if r < 0.75 {
            // A boot scraping the cobbles.
            let s = f.burst(
                t,
                rng.range(0.12, 0.25),
                Biquad::bandpass(fs, 2_600.0, 0.7),
                0.06,
                0.02,
            );
            s.grains = 0.8;
        } else {
            // A knee or an elbow on the stones.
            f.burst(t, 0.05, Biquad::lowpass(fs, 300.0, 0.8), 0.25, 0.004);
        }
        t += rng.range(0.15, 0.32);
    }
    // A seam going.
    if !rec.take(&mut f, "tear", down + 1.1, 0.035, 0.6) {
        let s = f.burst(
            down + 1.1,
            0.25,
            Biquad::bandpass(fs, 3_000.0, 1.0),
            0.06,
            0.02,
        );
        s.grains = 0.9;
    }
    // The purse dropped: the pouch's thump, coins spilling and skittering away.
    let spill = down + 1.5;
    f.burst(spill, 0.05, Biquad::lowpass(fs, 500.0, 0.8), 0.2, 0.004);
    if !rec.take(&mut f, "coins", spill + 0.03, 0.03, 0.7) {
        for _ in 0..3 {
            f.strike(
                spill + rng.range(0.02, 0.1),
                0.002,
                0.12,
                modes(
                    fs,
                    rng.range(2_800.0, 3_600.0),
                    &[(1.0, 0.05, 1.0), (2.76, 0.02, 0.4)],
                ),
            );
        }
    }
    for _ in 0..(coins as usize).clamp(1, 4) {
        // One rolls off, bouncing on its edge, ringing as it settles.
        let mut b = spill + rng.range(0.1, 0.25);
        let hz = rng.range(3_000.0, 4_200.0);
        let mut force = rng.range(0.08, 0.14);
        let mut gap = rng.range(0.07, 0.12);
        while force > 0.015 {
            f.strike(
                b,
                0.0015,
                force,
                modes(fs, hz, &[(1.0, 0.07, 1.0), (2.76, 0.03, 0.4)]),
            );
            b += gap;
            gap *= 0.78;
            force *= 0.7;
        }
    }
    // Held: the two of them panting.
    let held = down + 2.4;
    if !rec.take(&mut f, "breath", held, 0.03, 1.6) {
        for k in 0..3 {
            let s = f.burst(
                held + 0.45 * k as f32,
                0.3,
                Biquad::bandpass(fs, 1_000.0, 0.7),
                0.04,
                0.08,
            );
            s.glide = Some((1_200.0, 800.0, 0.3));
        }
    }
    if cheer {
        rec.take(&mut f, "crowd_cheer", down + 0.8, 0.03, 2.5);
    }
    f.last(held + 2.0);
    f
}

/// The cutpurse's lifts, the run, the catch and the robbed finding out.
#[allow(clippy::too_many_arguments)]
pub(crate) fn cutpurse_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    mut triggers: MessageReader<AnimationTrigger>,
    places: Query<&GlobalTransform>,
    mut state: ResMut<Cutpurses>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let running = audio.is_running() && settings.cutpurse;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    state.ran.retain(|r| now - r.2 < RAN_S);
    state.gone.retain(|g| now - g.1 < 2.0 * PAT_WAIT_S);
    for t in triggers.read() {
        if t.name == "pat_purse" && !state.gone.iter().any(|g| g.0 == t.entity) {
            state.pats.push((t.entity, now));
        }
    }
    let at_of = |e: Option<Entity>| e.and_then(|e| places.get(e).ok()).map(|g| g.translation());
    for ev in stories.read() {
        let kind = ev.kind.as_str();
        if !matches!(kind, "cut_purse" | "fled" | "seized" | "purse_gone") {
            continue;
        }
        let actor = at_of(ev.actor);
        if kind == "purse_gone"
            && let Some(who) = ev.actor
        {
            state.pats.retain(|p| p.0 != who);
            state.gone.push((who, now));
        }
        if kind == "fled"
            && let (Some(who), Some(p)) = (ev.actor, actor)
        {
            state.ran.retain(|r| r.0 != who);
            state.ran.push((who, p, now));
        }
        if !running {
            continue;
        }
        let seed = audio.next_seed();
        let coins = ev.amount.max(0.0) as u32;
        let (sound, at, follow, near, far, name, loud, db) = match kind {
            "cut_purse" => {
                let Some(p) = at_of(ev.target).or(actor) else {
                    continue;
                };
                let f = lift_sound(fs, seed, coins, &mut recordings, wait);
                (
                    f,
                    p + DVec3::Y * BELT_H,
                    ev.target,
                    0.6,
                    LIFT_M as f32,
                    "cutpurse.lift",
                    0.01,
                    4.0,
                )
            }
            "fled" => {
                let Some(p) = actor else { continue };
                let f = stir_sound(fs, seed, &mut recordings, wait);
                (
                    f,
                    p + DVec3::Y * 1.5,
                    None,
                    3.0,
                    SCUFFLE_M as f32,
                    "cutpurse.stir",
                    0.05,
                    0.0,
                )
            }
            "seized" => {
                let Some(p) = actor else { continue };
                let cheer = ev.actor.is_some_and(|who| {
                    state
                        .ran
                        .iter()
                        .any(|r| r.0 == who && r.1.distance(p) < CHEER_M)
                });
                let f = seized_sound(fs, seed, coins, cheer, &mut recordings, wait);
                (
                    f,
                    p + DVec3::Y * 0.6,
                    None,
                    2.0,
                    SCUFFLE_M as f32,
                    "cutpurse.seized",
                    0.12,
                    2.0,
                )
            }
            _ => {
                let Some(p) = actor else { continue };
                let f = crate::daze::robbed_sound(fs, seed, &mut recordings, wait);
                (
                    f,
                    p + DVec3::Y * BELT_H,
                    ev.actor,
                    1.0,
                    14.0,
                    "cutpurse.gone",
                    0.03,
                    0.0,
                )
            }
        };
        if at.distance(ears) > far as f64 {
            continue;
        }
        let mut o = PlayOptions::at(at)
            .range(near, far)
            .gain_db(db)
            .reverb(0.15);
        if let Some(e) = follow {
            o = o.follow(e);
        }
        let id = audio.play_boxed(Box::new(sound), o);
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: name.into(),
                loudness: loud,
            });
        }
    }
    // A lift felt: the hand at the belt.
    let (felt, waiting): (Vec<_>, Vec<_>) =
        state.pats.iter().partition(|p| now - p.1 >= PAT_WAIT_S);
    state.pats = waiting;
    for (who, _) in felt {
        let Some(p) = at_of(Some(who)) else { continue };
        let at = p + DVec3::Y * BELT_H;
        if !running || at.distance(ears) > LIFT_M * 1.5 {
            continue;
        }
        let f = crate::daze::robbed_sound(fs, audio.next_seed(), &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(at)
                .range(1.0, (LIFT_M * 1.5) as f32)
                .reverb(0.15)
                .follow(who),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: "cutpurse.felt".into(),
                loudness: 0.03,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(mut f: Foley) -> Vec<f32> {
        let mut out = vec![0.0; (f.len as usize).max(1)];
        crate::Sound::fill(&mut f, &mut out);
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn a_lift_is_a_whisper_beside_the_struggle_at_its_end() {
        let fs = 48_000.0;
        let mut r = Recordings::with_root("/nonexistent");
        let lift = render(lift_sound(fs, 3, 4, &mut r, false));
        let caught = render(seized_sound(fs, 3, 4, true, &mut r, false));
        assert!(lift.iter().all(|v| v.is_finite()) && caught.iter().all(|v| v.is_finite()));
        assert!(rms(&lift) > 1e-5, "the lift is there");
        // All told, the struggle carries far more sound than the lift.
        let energy = |x: &[f32]| x.iter().map(|v| v * v).sum::<f32>();
        assert!(
            energy(&caught) > 3.0 * energy(&lift),
            "{} vs {}",
            energy(&caught),
            energy(&lift)
        );
        assert!(caught.len() as f32 / fs > 3.5, "a struggle, not a thump");
    }
}
