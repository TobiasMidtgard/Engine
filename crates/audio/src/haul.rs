//! Goods carried by hand (NPC AI's hauling: dockers unloading the barge at the quay up to the
//! warehouse, porters taking crates, sacks and kegs out to the shops' doorsteps). Each load
//! is heard from the pile to where it goes down:
//!
//! * **Lifting** (trigger `lift_load`): hands on the load, a grunt of effort now and then,
//!   the load dragged to the pile's edge; then, as it comes up (param `carry_load` with
//!   `carry_crate`, `carry_sack` or `carry_barrel`), a crate's slats creaking, a sack slung up
//!   onto the shoulder with its grain running, a keg hugged with its ale sloshing.
//! * **Carrying**: with every other step the load answers: the crate creaks and its goods
//!   knock about, the sack's grain shifts, the keg sloshes. The nearest four are heard.
//! * **Setting down** (trigger `set_down_load`): the crate grounded with a wooden thump and a
//!   rattle inside, the sack dropped with a heavy soft thud and a hiss of grain, the keg set
//!   down with a hollow knock and a slosh.
//! * **A basket on the arm** (param `basket`: shoppers, washers, buyers home from the fish
//!   board): its handle creaks with every other step and what is in it knocks now and then,
//!   heard close by only and after the haulers.
//!
//! As the quays of a river port before cranes: barges unloaded on backs and shoulders.

use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::GroundContact;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Loads lifted, carried and set down heard within this, m.
pub const HAUL_M: f64 = 25.0;
/// At most this many carriers' steps heard at once (the nearest).
pub const MOST_CARRIERS: usize = 4;
/// A basket's creak is heard within this, m.
pub const BASKET_M: f64 = 12.0;
/// A basket carrier counts as this much farther than a hauler when choosing whom to hear, m.
const BASKET_BEHIND_M: f64 = 8.0;
/// A step heard every this far walked, m, when no footfalls come for the carrier (every
/// other stride).
const STRIDE_M: f64 = 1.5;
/// A load coming up within this of its lift is heard coming up, s (NPC AI's `LIFT_S` 1.6).
const LIFTING_S: f64 = 3.0;
/// The load leaves the pile this long into the lift, as the hands close on it, s (NPC AI's
/// `GRIPPED_S`; its carry params are up from the lift itself).
const GRIPPED_S: f64 = 0.55;

/// Recorded takes: `sack_drop`, `sack_lift`, `crate_down`, `crate_creak`, `barrel_down`,
/// `barrel_roll`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/haul.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/haul.json: {e}");
                Vec::new()
            })
    })
}

/// What is carried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Load {
    Crate,
    Sack,
    Barrel,
    /// A shopping or laundry basket on the arm (NPC AI's `basket` param: the market's
    /// shoppers, washers with their washing, buyers going home from the fish board).
    Basket,
}

impl Load {
    /// The load someone holds, from NPC AI's hauling params.
    pub fn of(p: &AnimationParams) -> Option<Self> {
        if p.get("carry_load") <= 0.5 {
            return (p.get("basket") > 0.5).then_some(Self::Basket);
        }
        if p.get("carry_sack") > 0.5 {
            Some(Self::Sack)
        } else if p.get("carry_barrel") > 0.5 {
            Some(Self::Barrel)
        } else {
            // A crate, or a load of no named kind.
            Some(Self::Crate)
        }
    }
}

fn foley(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> (Foley, Rec<'_>, Noise) {
    (
        Foley::new(fs, Noise::new(seed ^ 0x4841_554c)),
        Rec {
            recordings,
            wait,
            rng: Noise::new(seed ^ 0x4c4f_4144),
        },
        Noise::new(seed | 1),
    )
}

/// A crate's slats and joints creaking under the weight.
fn creak(f: &mut Foley, rec: &mut Rec, at: f32, force: f32, rng: &mut Noise) {
    if rec.take(f, "crate_creak", at, 0.012 * force / 0.03, 0.8) {
        return;
    }
    let fs = f.fs;
    let rate = rng.range(40.0, 80.0);
    f.squeal(
        at,
        (rng.range(0.15, 0.35) * rate) as u32,
        rate,
        force,
        modes(
            fs,
            rng.range(380.0, 700.0),
            &[(1.0, 0.04, 1.0), (2.2, 0.025, 0.5), (3.9, 0.015, 0.25)],
        ),
    );
}

/// A basket's handle and weave creaking against the arm with a step: short, light and dry.
fn basket_creak(f: &mut Foley, rec: &mut Rec, rng: &mut Noise) {
    if rec.take(f, "wicker", 0.0, 0.004, 0.25) {
        return;
    }
    let fs = f.fs;
    let rate = rng.range(140.0, 220.0);
    f.squeal(
        0.0,
        (rng.range(0.08, 0.16) * rate) as u32,
        rate,
        0.006,
        modes(
            fs,
            rng.range(1_700.0, 2_500.0),
            &[(1.0, 0.01, 1.0), (1.6, 0.008, 0.6), (2.7, 0.006, 0.3)],
        ),
    );
}

/// Goods knocking about in a crate: a few small dull knocks.
fn contents(f: &mut Foley, at: f32, rng: &mut Noise) {
    let fs = f.fs;
    for k in 0..rng.range(1.0, 4.0) as usize {
        f.strike(
            at + k as f32 * rng.range(0.03, 0.08),
            0.002,
            rng.range(0.05, 0.1),
            modes(
                fs,
                rng.range(250.0, 500.0),
                &[(1.0, 0.03, 1.0), (2.7, 0.02, 0.4)],
            ),
        );
    }
}

/// Grain running inside a sack.
fn grain(f: &mut Foley, at: f32, secs: f32, gain: f32) {
    let fs = f.fs;
    let s = f.burst(at, secs, Biquad::bandpass(fs, 3_400.0, 0.7), gain, 0.3);
    s.grains = 0.95;
}

/// Ale sloshing in a keg: low and closed in.
fn slosh(f: &mut Foley, rec: &mut Rec, at: f32, gain: f32) {
    if rec.take(f, "bucket_slosh", at, gain * 0.6, 0.6) {
        return;
    }
    let fs = f.fs;
    let s = f.burst(at, 0.4, Biquad::lowpass(fs, 650.0, 1.1), gain, 0.25);
    s.wobble = 8.0;
}

/// A keg's hollow knock (its staves and hoops).
fn keg_knock(f: &mut Foley, at: f32, force: f32, rng: &mut Noise) {
    let fs = f.fs;
    f.strike(
        at,
        0.002,
        force,
        modes(
            fs,
            rng.range(140.0, 210.0),
            &[
                (1.0, 0.16, 1.0),
                (1.62, 0.1, 0.6),
                (2.31, 0.06, 0.4),
                (3.4, 0.03, 0.2),
            ],
        ),
    );
}

/// A heavy soft thud: a sack landing.
fn thud(f: &mut Foley, at: f32, force: f32, rng: &mut Noise) {
    let fs = f.fs;
    f.strike(
        at,
        0.004,
        force,
        modes(
            fs,
            rng.range(85.0, 130.0),
            &[(1.0, 0.05, 1.0), (1.9, 0.03, 0.5)],
        ),
    );
    f.burst(at, 0.12, Biquad::lowpass(fs, 500.0, 0.8), force * 0.25, 0.1);
}

/// Hands on the load at the pile: a grunt of effort now and then, the load dragged to the
/// edge, the breath taken to lift.
pub(crate) fn grip_sound(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    // Hands on (cloth and wood), then the drag.
    let s = f.burst(0.05, 0.12, Biquad::bandpass(fs, 1_800.0, 0.8), 0.05, 0.1);
    s.grains = 0.6;
    let s = f.burst(
        0.3,
        rng.range(0.35, 0.6),
        Biquad::bandpass(fs, 900.0, 0.9),
        0.06,
        0.3,
    );
    s.grains = 0.5;
    if rng.chance(0.55) {
        rec.take(&mut f, "effort", rng.range(0.9, 1.2), 0.035, 0.6);
    } else {
        rec.take(&mut f, "breath", 1.0, 0.02, 0.8);
    }
    f.last(1.8);
    f
}

/// The load coming up off the pile.
pub(crate) fn up_sound(
    fs: f32,
    seed: u64,
    load: Load,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    match load {
        Load::Crate => {
            creak(&mut f, &mut rec, 0.0, 0.08, &mut rng);
            contents(&mut f, 0.15, &mut rng);
        }
        Load::Sack => {
            // Slung up onto the shoulder: the thump of it landing, the grain running down.
            if !rec.take(&mut f, "sack_lift", 0.0, 0.03, 1.2) {
                thud(&mut f, 0.25, 0.18, &mut rng);
                rec.take(&mut f, "bag", 0.0, 0.02, 0.4);
            }
            grain(&mut f, 0.3, 0.6, 0.03);
        }
        Load::Barrel => {
            keg_knock(&mut f, 0.0, 0.08, &mut rng);
            slosh(&mut f, &mut rec, 0.1, 0.03);
        }
        Load::Basket => crate::shops::wicker(&mut f, &mut rng, &mut rec, 0.25, 0.6),
    }
    f.last(1.4);
    f
}

/// The load answering a step.
pub(crate) fn step_sound(
    fs: f32,
    seed: u64,
    load: Load,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    match load {
        Load::Crate => {
            creak(&mut f, &mut rec, 0.0, 0.06, &mut rng);
            if rng.chance(0.5) {
                contents(&mut f, 0.05, &mut rng);
            }
        }
        Load::Sack => grain(&mut f, 0.0, rng.range(0.2, 0.35), 0.025),
        Load::Barrel => slosh(&mut f, &mut rec, 0.0, 0.02),
        // The handle creaking on the arm, now and then the things in it knocking together.
        Load::Basket => {
            basket_creak(&mut f, &mut rec, &mut rng);
            if rng.chance(0.3) {
                contents(&mut f, 0.04, &mut rng);
            }
        }
    }
    f.last(0.9);
    f
}

/// The load set down.
pub(crate) fn down_sound(
    fs: f32,
    seed: u64,
    load: Load,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    // It goes down as the hands let go, near the end of the bend (NPC AI's `RELEASED_S` 0.85
    // of `SET_DOWN_S` 1.3).
    let at = 0.85;
    match load {
        Load::Crate => {
            if !rec.take(&mut f, "crate_down", at, 0.05, 1.0)
                && !rec.take(&mut f, "wood_plank", at, 0.04, 0.8)
            {
                let fs = f.fs;
                f.strike(
                    at,
                    0.002,
                    0.3,
                    modes(
                        fs,
                        rng.range(160.0, 240.0),
                        &[(1.0, 0.06, 1.0), (2.3, 0.04, 0.5), (3.7, 0.02, 0.3)],
                    ),
                );
            }
            contents(&mut f, at + 0.06, &mut rng);
            creak(&mut f, &mut rec, at + 0.25, 0.02, &mut rng);
        }
        Load::Sack => {
            if !rec.take(&mut f, "sack_drop", at, 0.045, 1.0)
                && !rec.take(&mut f, "sheaf_drop", at, 0.05, 0.6)
            {
                thud(&mut f, at, 0.35, &mut rng);
            }
            grain(&mut f, at + 0.05, 0.5, 0.01);
        }
        Load::Barrel => {
            if !rec.take(&mut f, "barrel_down", at, 0.05, 1.0)
                && !rec.take(&mut f, "barrel", at, 0.04, 0.6)
            {
                keg_knock(&mut f, at, 0.3, &mut rng);
            }
            slosh(&mut f, &mut rec, at + 0.05, 0.035);
        }
        Load::Basket => crate::shops::wicker(&mut f, &mut rng, &mut rec, at, 0.8),
    }
    f.last(at + 1.0);
    f
}

/// Someone carrying a load: where last, how far walked since the last step heard, when
/// their last footfall came, whether the next footfall is heard.
#[derive(Debug, Clone, Copy)]
struct Carrier {
    who: Entity,
    load: Load,
    last: DVec3,
    walked: f64,
    footfall: f64,
    heard_next: bool,
}

#[derive(Resource, Debug, Default)]
pub(crate) struct Hauling {
    /// Those lifting a load, since when.
    lifting: Vec<(Entity, f64)>,
    carrying: Vec<Carrier>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn haul_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    mut steps: MessageReader<GroundContact>,
    folk: Query<(Entity, &AnimationParams, &GlobalTransform)>,
    surface: Option<Res<engine_world::SurfaceLayers>>,
    mut state: ResMut<Hauling>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let running = audio.is_running() && settings.hauling;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let mut play =
        |audio: &mut Audio, f: Foley, at: DVec3, who: Entity, name: &str, loud: f32, delay: f32| {
            let id = audio.play_boxed(
                Box::new(f),
                PlayOptions::at(at)
                    .range(1.5, HAUL_M as f32)
                    .gain_db(4.0)
                    .follow(who)
                    .delay(delay),
            );
            if !id.is_none() {
                cues.write(AudioCue {
                    voice: id,
                    position: Some(at),
                    name: name.into(),
                    loudness: loud,
                });
            }
        };
    state.lifting.retain(|l| now - l.1 < LIFTING_S);
    for t in triggers.read() {
        let Ok((who, p, gt)) = folk.get(t.entity) else {
            continue;
        };
        let at = gt.translation();
        if !running || at.distance(ears) > HAUL_M {
            continue;
        }
        // Nothing held, in lying snow: a snowball lifted onto a snowman (`snowday.rs`).
        if matches!(t.name.as_str(), "lift_load" | "set_down_load")
            && Load::of(p).is_none()
            && !state.carrying.iter().any(|c| c.who == who)
            && surface
                .as_ref()
                .is_some_and(|s| s.sample(at).snow_m >= crate::snowday::SNOW_BALL_M)
        {
            continue;
        }
        match t.name.as_str() {
            "lift_load" => {
                let f = grip_sound(fs, audio.next_seed(), &mut recordings, wait);
                play(
                    &mut audio,
                    f,
                    at + DVec3::Y * 0.6,
                    who,
                    "haul.lift",
                    0.1,
                    0.0,
                );
                state.lifting.retain(|l| l.0 != who);
                state.lifting.push((who, now));
            }
            "set_down_load" => {
                let load = Load::of(p)
                    .or_else(|| state.carrying.iter().find(|c| c.who == who).map(|c| c.load))
                    .unwrap_or(Load::Crate);
                let f = down_sound(fs, audio.next_seed(), load, &mut recordings, wait);
                play(
                    &mut audio,
                    f,
                    at + DVec3::Y * 0.3,
                    who,
                    "haul.down",
                    0.2,
                    0.0,
                );
                state.carrying.retain(|c| c.who != who);
            }
            _ => {}
        }
    }
    // Who carries what, the nearest few.
    let mut near: Vec<(f64, Entity, DVec3, Load)> = Vec::new();
    for (who, p, gt) in &folk {
        let Some(load) = Load::of(p) else {
            continue;
        };
        let at = gt.translation();
        let d = at.distance(ears);
        if !running || d > HAUL_M || (load == Load::Basket && d > BASKET_M) {
            continue;
        }
        // Coming up off the pile.
        let known = state
            .carrying
            .iter()
            .any(|c| c.who == who && c.load == load);
        if !known && let Some(k) = state.lifting.iter().position(|l| l.0 == who) {
            let (_, since) = state.lifting.remove(k);
            // Off the pile as the hands close on it.
            let wait_s = (GRIPPED_S - (now - since)).max(0.0) as f32;
            let f = up_sound(fs, audio.next_seed(), load, &mut recordings, wait);
            let name = match load {
                Load::Crate => "haul.up.crate",
                Load::Sack => "haul.up.sack",
                Load::Barrel => "haul.up.barrel",
                Load::Basket => "haul.up.basket",
            };
            play(&mut audio, f, at + DVec3::Y * 1.2, who, name, 0.12, wait_s);
        }
        // Haulers before shoppers: a basket is heard only nearer than a load.
        let rank = if load == Load::Basket {
            d + BASKET_BEHIND_M
        } else {
            d
        };
        near.push((rank, who, at, load));
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.truncate(MOST_CARRIERS);
    let mut carrying: Vec<Carrier> = near
        .iter()
        .map(|&(_, who, at, load)| {
            state
                .carrying
                .iter()
                .find(|c| c.who == who)
                .map(|c| Carrier { load, ..*c })
                .unwrap_or(Carrier {
                    who,
                    load,
                    last: at,
                    walked: 0.0,
                    footfall: f64::NEG_INFINITY,
                    heard_next: false,
                })
        })
        .collect();
    let mut heard: Vec<(Entity, DVec3, Load)> = Vec::new();
    // Every other footfall, where they come.
    for c in steps.read() {
        let Some(who) = c.entity else { continue };
        if let Some(k) = carrying.iter_mut().find(|k| k.who == who) {
            k.footfall = now;
            k.walked = 0.0;
            if k.heard_next {
                heard.push((who, c.position, k.load));
            }
            k.heard_next = !k.heard_next;
        }
    }
    // Else every other stride walked.
    for (k, &(_, _, at, _)) in carrying.iter_mut().zip(&near) {
        if now - k.footfall > 1.5 {
            k.walked += DVec3::new(at.x - k.last.x, 0.0, at.z - k.last.z).length();
            if k.walked >= STRIDE_M {
                k.walked = 0.0;
                heard.push((k.who, at, k.load));
            }
        }
        k.last = at;
    }
    state.carrying = carrying;
    for (who, at, load) in heard {
        let f = step_sound(fs, audio.next_seed(), load, &mut recordings, wait);
        let y = if load == Load::Sack { 1.5 } else { 1.0 };
        play(
            &mut audio,
            f,
            DVec3::new(at.x, at.y + y, at.z),
            who,
            "haul.step",
            0.05,
            0.0,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    fn render(mut f: Foley) -> Vec<f32> {
        let mut x = vec![0.0; (3.0 * FS) as usize];
        let got = f.fill(&mut x);
        x.truncate(got);
        x
    }

    fn peak(x: &[f32]) -> f32 {
        x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }

    #[test]
    fn loads_are_known_from_the_hauling_params() {
        let mut p = AnimationParams::default();
        assert_eq!(Load::of(&p), None);
        p.set("carry_load", 1.0);
        assert_eq!(Load::of(&p), Some(Load::Crate));
        p.set("carry_sack", 1.0);
        assert_eq!(Load::of(&p), Some(Load::Sack));
        p.set("carry_sack", 0.0);
        p.set("carry_barrel", 1.0);
        assert_eq!(Load::of(&p), Some(Load::Barrel));
    }

    #[test]
    fn each_load_is_heard_coming_up_carried_and_set_down_hardest_when_it_lands() {
        let mut rec = Recordings::default();
        for load in [Load::Crate, Load::Sack, Load::Barrel] {
            let up = render(up_sound(FS, 3, load, &mut rec, true));
            let step = render(step_sound(FS, 3, load, &mut rec, true));
            let down = render(down_sound(FS, 3, load, &mut rec, true));
            for x in [&up, &step, &down] {
                assert!(x.iter().all(|v| v.is_finite()));
                assert!(peak(x) > 0.002 && peak(x) < 1.0, "{load:?} {}", peak(x));
            }
            assert!(
                peak(&down) > peak(&step),
                "{load:?}: down {} step {}",
                peak(&down),
                peak(&step)
            );
            // The landing comes at the end of the bend, not before.
            let early = peak(&down[..(0.6 * FS) as usize]);
            assert!(early < 0.5 * peak(&down), "{load:?} early {early}");
        }
        let grip = render(grip_sound(FS, 5, &mut rec, true));
        assert!(peak(&grip) > 0.002);
    }
}
