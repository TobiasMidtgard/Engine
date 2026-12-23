//! Shots heard: bows and rifles, from the shot's own trace (`ProjectileTrace`, which NPC AI's
//! fighters and lobbed arrows send as each one flies) and the shooter's [`Loadout`]:
//!
//! * **Loosed**: a bow's string thrums and slaps the guard as the arrow leaves; a rifle's
//!   report cracks and booms at the muzzle and rolls off the land, heard far across it (a
//!   distant shot is a dull thump and its echoes).
//! * **Past you**: an arrow that passes close is a fluttering whoosh, a bullet a whiz and,
//!   being faster than sound, the snap of its shock wave.
//! * **Landing**: a miss lands where its trace stops: an arrow thunks into the earth or quivers
//!   in wood, a bullet kicks up dirt or cracks off stone and now and then whines away in a
//!   ricochet. (A shot that finds a body is the combat sounds' blow; `combat.rs`.)
//! * **The hands**: an archer's draw creaks the bow (trigger `draw`), letting it down is a
//!   softer creak (`lower`), and a rifleman changing magazines clicks one out and clacks the
//!   next home and racks the bolt (`reload`).
//!
//! * **Black powder**: a gun whose ball is slower than [`POWDER_MPS`] (the RPG's walnut
//!   carbines) is a powder gun: the hammer snaps, the charge goes off in a deep boom with no
//!   brass to fall, its ball hums past more than it cracks, and loading it is the breech
//!   thrown open, a paper cartridge torn and pushed home, the breech shut and the hammer
//!   cocked.
//!
//! Recorded takes (`gun_shot`, `gun_far`, `bullet_by`, `ricochet`, `bullet_hit`, `reload`,
//! `bow_draw`, `bow_release`, `arrow_by`, `arrow_hit`; for powder guns `musket_shot`,
//! `musket_far`, `powder_lock`, `breech_load`, `paper_tear`) play where they are loaded, with
//! the synthesis as the fallback.

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::AnimationTrigger;
use engine_world::{
    DamageEvent, DamageKind, Ground, ItemClass, Loadout, ProjectileTrace, StoryEvent,
};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, VoiceId};

/// A rifle's report heard within this, m.
pub const REPORT_M: f64 = 900.0;
/// Past this a report is a distant one, m.
pub const FAR_M: f64 = 90.0;
/// A bow loosed heard within this, m.
pub const BOW_M: f64 = 60.0;
/// The hands (draw, lower, reload) heard within this, m.
pub const HANDS_M: f64 = 30.0;
/// A shot passing closer than this is heard going by, m (bullets, arrows).
pub const BY_M: [f64; 2] = [8.0, 4.0];
/// A shot that stops this near a straw butt the RPG says was struck lately is in it, m (flat),
/// and how lately, s.
pub const BUTT_M: f64 = 1.2;
pub const BUTT_S: f64 = 1.5;
/// A miss landing heard within this, m (bullets, arrows).
pub const LANDS_M: [f64; 2] = [80.0, 40.0];
/// A flight not carried on for this long has landed, s (lobbed arrows send a piece a step).
const LANDED_S: f64 = 0.12;
/// A trace that starts this close to where the last ended carries the same shot on, m.
const ON_M: f64 = 0.05;
/// A blow on a body this close to where a shot stops is where it landed, m.
const BODY_M: f64 = 1.2;
/// Faster than this it is a bullet, m/s.
const BULLET_MPS: f32 = 200.0;
/// Speed of sound, m/s.
const SOUND_MPS: f32 = 343.0;
/// A gun whose ball flies slower than this is a black-powder gun (the RPG's carbines, 352 m/s;
/// a modern rifle's bullet goes 600 and more), m/s.
pub const POWDER_MPS: f32 = 450.0;

/// Recorded takes (`assets/audio/shots.json`, and `assets/audio/powder.json` for the
/// black-powder guns): see the module doc.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        [
            ("shots", include_str!("../../../assets/audio/shots.json")),
            ("powder", include_str!("../../../assets/audio/powder.json")),
        ]
        .into_iter()
        .flat_map(|(name, text)| {
            serde_json::from_str::<Json>(text)
                .map(|t| t.files)
                .unwrap_or_else(|e| {
                    engine_core::log::error!("audio: assets/audio/{name}.json: {e}");
                    Vec::new()
                })
        })
        .collect()
    })
}

/// What fired it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arm {
    Bow,
    Gun,
}

impl Arm {
    /// From the shooter's loadout, or the shot's speed.
    pub fn of(load: Option<&Loadout>, speed: f32) -> Option<Arm> {
        match load.map(|l| l.main) {
            Some(ItemClass::Bow) => Some(Arm::Bow),
            Some(ItemClass::Firearm) => Some(Arm::Gun),
            // A spell bolt or a thrown thing: not ours.
            Some(_) => None,
            None if speed > BULLET_MPS => Some(Arm::Gun),
            None => None,
        }
    }

    fn i(self) -> usize {
        match self {
            Arm::Gun => 0,
            Arm::Bow => 1,
        }
    }
}

fn foley(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> (Foley, Rec<'_>, Noise) {
    (
        Foley::new(fs, Noise::new(seed ^ 0x5348_4f54)),
        Rec {
            recordings,
            wait,
            rng: Noise::new(seed ^ 0x4152_524f),
        },
        Noise::new(seed | 1),
    )
}

// --------------------------------------------------------------------------- the pieces

/// A rifle's report close to: the muzzle's crack, the boom of the blast, its roll off the land,
/// and the brass tinkling down.
pub(crate) fn report_sound(
    fs: f32,
    seed: u64,
    close: bool,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    if !rec.take(&mut f, "gun_shot", 0.0, 0.3, 1.8) {
        f.burst(0.0, 0.006, Biquad::highpass(fs, 1_500.0, 0.7), 3.0, 0.05);
        f.strike(
            0.0,
            0.0015,
            5.0,
            modes(
                fs,
                rng.range(80.0, 100.0),
                &[(1.0, 0.18, 1.0), (1.7, 0.12, 0.6), (2.9, 0.08, 0.4)],
            ),
        );
        f.burst(0.002, 0.09, Biquad::bandpass(fs, 900.0, 0.7), 0.9, 0.04);
        f.burst(0.01, 1.4, Biquad::bandpass(fs, 450.0, 0.6), 0.14, 0.02);
        // The land answering.
        let echo = rng.range(0.3, 0.5);
        f.burst(echo, 1.0, Biquad::lowpass(fs, 700.0, 0.7), 0.06, 0.04);
    }
    if close {
        // The spent case kicked out, ringing on the ground.
        let at = rng.range(0.45, 0.6);
        for k in 0..2 {
            f.strike(
                at + k as f32 * rng.range(0.07, 0.11),
                0.0002,
                0.05 / (1.0 + k as f32),
                modes(
                    fs,
                    rng.range(5_200.0, 6_600.0),
                    &[(1.0, 0.06, 1.0), (1.47, 0.04, 0.5)],
                ),
            );
        }
    }
    f.last(1.6);
    f
}

/// A black-powder gun fired close to: the hammer's snap on the lock a moment before, then the
/// charge going off in a deep, rolling boom (slower and rounder than a rifle's crack, with the
/// whoomp of the smoke thrown out) and no case to fall.
pub(crate) fn powder_report_sound(
    fs: f32,
    seed: u64,
    close: bool,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    // The lock: heard only near.
    let lock = if close { 0.04 } else { 0.0 };
    if close && !rec.take(&mut f, "powder_lock", 0.0, 0.03, 0.12) {
        f.strike(
            0.0,
            0.0003,
            0.35,
            modes(
                fs,
                rng.range(2_000.0, 2_600.0),
                &[(1.0, 0.02, 1.0), (2.4, 0.015, 0.4)],
            ),
        );
    }
    if !rec.take(&mut f, "musket_shot", lock, 0.17, 2.5) {
        f.burst(lock, 0.01, Biquad::highpass(fs, 1_000.0, 0.7), 1.6, 0.05);
        f.strike(
            lock,
            0.003,
            6.0,
            modes(
                fs,
                rng.range(55.0, 70.0),
                &[(1.0, 0.3, 1.0), (1.6, 0.2, 0.6), (2.7, 0.12, 0.3)],
            ),
        );
        // The smoke thrown out of the barrel.
        f.whoosh(lock + 0.005, 0.35, 380.0, 160.0, 0.5);
        f.burst(
            lock + 0.01,
            1.8,
            Biquad::bandpass(fs, 320.0, 0.6),
            0.16,
            0.02,
        );
        let echo = rng.range(0.3, 0.5);
        f.burst(
            lock + echo,
            1.3,
            Biquad::lowpass(fs, 600.0, 0.7),
            0.07,
            0.04,
        );
    }
    f.last(lock + 2.2);
    f
}

/// A black-powder gun from far off: a soft deep thud and its long roll back off the land.
pub(crate) fn powder_far_sound(
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let (mut f, mut rec, _) = foley(fs, seed, recordings, wait);
    if rec.take(&mut f, "musket_far", 0.0, 0.2, 3.5) {
        f.last(3.5);
        return f;
    }
    // No far powder takes yet: a far rifle's, which is near enough.
    far_report_sound(fs, seed, recordings, wait)
}

/// A rifle's report from far off: a dull thump and the echoes rolling back off the land.
pub(crate) fn far_report_sound(
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    if !rec.take(&mut f, "gun_far", 0.0, 0.2, 3.0) {
        f.strike(
            0.0,
            0.004,
            2.5,
            modes(
                fs,
                rng.range(60.0, 75.0),
                &[(1.0, 0.3, 1.0), (1.6, 0.2, 0.5)],
            ),
        );
        f.burst(0.0, 0.6, Biquad::lowpass(fs, 500.0, 0.7), 0.25, 0.03);
        for k in 0..2 {
            let at = rng.range(0.5, 0.8) + k as f32 * rng.range(0.6, 0.9);
            f.burst(
                at,
                1.0,
                Biquad::lowpass(fs, 380.0, 0.7),
                0.1 / (1.0 + k as f32),
                0.08,
            );
        }
    }
    f.last(2.5);
    f
}

/// A bow loosed: the string's thrum and its slap on the guard, the arrow leaving.
pub(crate) fn loose_sound(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    if !rec.take(&mut f, "bow_release", 0.0, 0.06, 0.8) {
        f.strike(
            0.0,
            0.002,
            0.8,
            modes(
                fs,
                rng.range(120.0, 160.0),
                &[(1.0, 0.12, 1.0), (2.01, 0.08, 0.5), (3.02, 0.05, 0.3)],
            ),
        );
        f.burst(0.0, 0.025, Biquad::highpass(fs, 2_000.0, 0.7), 0.4, 0.1);
        f.whoosh(0.01, 0.25, 900.0, 500.0, 0.04);
    }
    f.last(0.6);
    f
}

/// A wooden bow drawn (`full`) or let down: the limbs creaking, the string stretched.
pub(crate) fn draw_sound(
    fs: f32,
    seed: u64,
    full: bool,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    let (len, rms) = if full { (0.8, 0.03) } else { (0.4, 0.015) };
    if !rec.take(&mut f, "bow_draw", 0.0, rms, len) {
        let rate = rng.range(40.0, 60.0);
        f.squeal(
            0.05,
            (len * 0.8 * rate) as u32,
            rate,
            if full { 0.05 } else { 0.025 },
            modes(
                fs,
                rng.range(300.0, 420.0),
                &[(1.0, 0.04, 1.0), (2.3, 0.03, 0.5), (3.6, 0.02, 0.25)],
            ),
        );
        let s = f.burst(0.0, len, Biquad::bandpass(fs, 2_400.0, 0.8), 0.012, 0.6);
        s.grains = 0.4;
    }
    f.last(len + 0.1);
    f
}

/// A magazine changed: the catch clicked, the empty one slid out, the full one clacked home,
/// the bolt racked.
pub(crate) fn reload_sound(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    if !rec.take(&mut f, "reload", 0.0, 0.015, 2.5) {
        let click = |f: &mut Foley, at: f32, hz: f32, force: f32| {
            let fs = f.fs;
            f.strike(
                at,
                0.0003,
                force,
                modes(
                    fs,
                    hz,
                    &[(1.0, 0.03, 1.0), (2.3, 0.02, 0.5), (3.8, 0.015, 0.3)],
                ),
            );
        };
        click(&mut f, 0.0, rng.range(2_800.0, 3_400.0), 0.25);
        f.burst(0.05, 0.18, Biquad::bandpass(fs, 1_800.0, 0.9), 0.03, 0.3);
        // The full one pushed home.
        let home = rng.range(0.75, 0.95);
        f.burst(
            home - 0.12,
            0.12,
            Biquad::bandpass(fs, 1_500.0, 0.9),
            0.025,
            0.4,
        );
        click(&mut f, home, rng.range(1_500.0, 1_900.0), 0.6);
        click(&mut f, home + 0.004, rng.range(500.0, 650.0), 0.4);
        // The bolt racked back and let fly.
        let rack = home + rng.range(0.4, 0.55);
        click(&mut f, rack, rng.range(2_200.0, 2_600.0), 0.3);
        f.burst(rack, 0.08, Biquad::bandpass(fs, 2_800.0, 1.0), 0.03, 0.2);
        click(&mut f, rack + 0.12, rng.range(1_200.0, 1_500.0), 0.7);
    }
    f.last(1.8);
    f
}

/// A breech-loading powder carbine loaded: the breech thrown open, a paper cartridge torn open
/// with the teeth and pushed in, the breech shut on it and the hammer cocked.
pub(crate) fn powder_reload_sound(
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    let clack = |f: &mut Foley, rng: &mut Noise, at: f32, force: f32| {
        let fs = f.fs;
        f.strike(
            at,
            0.0004,
            force,
            modes(
                fs,
                rng.range(1_300.0, 1_700.0),
                &[(1.0, 0.03, 1.0), (2.2, 0.02, 0.5), (0.35, 0.04, 0.6)],
            ),
        );
    };
    // The breech thrown open.
    if !rec.take(&mut f, "breech_load", 0.0, 0.03, 0.5) {
        clack(&mut f, &mut rng, 0.0, 0.5);
        clack(&mut f, &mut rng, 0.06, 0.3);
    }
    // The cartridge torn.
    let tear = rng.range(0.6, 0.8);
    if !rec.take(&mut f, "paper_tear", tear, 0.02, 0.4) {
        let b = f.burst(tear, 0.18, Biquad::bandpass(fs, 3_200.0, 0.7), 0.05, 0.3);
        b.grains = 0.9;
    }
    // Pushed home with the thumb.
    let push = tear + rng.range(0.55, 0.7);
    f.burst(push, 0.12, Biquad::bandpass(fs, 1_400.0, 0.9), 0.015, 0.4);
    // The breech shut.
    let shut = push + rng.range(0.4, 0.5);
    if !rec.take(&mut f, "breech_load", shut, 0.035, 0.5) {
        clack(&mut f, &mut rng, shut, 0.7);
    }
    // The hammer cocked.
    let cock = shut + rng.range(0.45, 0.55);
    if !rec.take(&mut f, "powder_lock", cock, 0.02, 0.4) {
        clack(&mut f, &mut rng, cock, 0.25);
        clack(&mut f, &mut rng, cock + 0.03, 0.2);
    }
    f.last(cock + 0.4);
    f
}

/// A shot going by `miss` m off at `speed` m/s: an arrow's flutter, a bullet's whiz and snap.
pub(crate) fn by_sound(
    fs: f32,
    seed: u64,
    arm: Arm,
    speed: f32,
    miss: f32,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    let near = 1.0 / (1.0 + miss.max(0.0) * 0.5);
    match arm {
        Arm::Gun if speed < POWDER_MPS => {
            // A round lead ball, barely faster than sound: a faint snap and a hum that drops
            // as it goes.
            if speed > SOUND_MPS {
                f.burst(
                    0.0,
                    0.004,
                    Biquad::highpass(fs, 900.0, 0.7),
                    0.6 * near,
                    0.1,
                );
            }
            let b = f.burst(
                0.0,
                0.35,
                Biquad::bandpass(fs, 1_800.0, 2.5),
                0.3 * near,
                0.4,
            );
            b.glide = Some((rng.range(1_900.0, 2_300.0), 700.0, 2.5));
            b.wobble = rng.range(55.0, 80.0);
            f.last(0.5);
        }
        Arm::Gun => {
            if !rec.take(&mut f, "bullet_by", 0.0, 0.12 * near, 0.7) {
                if speed > SOUND_MPS {
                    f.burst(
                        0.0,
                        0.004,
                        Biquad::highpass(fs, 900.0, 0.7),
                        2.0 * near,
                        0.1,
                    );
                    f.strike(
                        0.0,
                        0.0004,
                        0.8 * near,
                        modes(fs, 2_400.0, &[(1.0, 0.01, 1.0), (1.9, 0.008, 0.5)]),
                    );
                }
                let b = f.burst(
                    0.0,
                    0.2,
                    Biquad::bandpass(fs, 4_500.0, 2.0),
                    0.25 * near,
                    0.45,
                );
                b.glide = Some((4_500.0, 1_800.0, 2.0));
            }
            f.last(0.4);
        }
        Arm::Bow => {
            if !rec.take(&mut f, "arrow_by", 0.0, 0.05 * near, 0.6) {
                let b = f.burst(
                    0.0,
                    0.4,
                    Biquad::bandpass(fs, 1_200.0, 1.2),
                    0.12 * near,
                    0.5,
                );
                b.glide = Some((1_400.0, 500.0, 1.2));
                // The fletching's flutter.
                b.wobble = rng.range(28.0, 40.0);
            }
            f.last(0.5);
        }
    }
    f
}

/// A shot into a straw archery butt: the packed straw taking it with a deep, dull thump and a
/// crunch of its stalks; an arrow's shaft quivering where it stands, a ball's straw spraying.
pub(crate) fn butt_sound(
    fs: f32,
    seed: u64,
    arm: Arm,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    let gun = matches!(arm, Arm::Gun);
    f.strike(
        0.0,
        0.004,
        if gun { 0.7 } else { 0.55 },
        modes(
            fs,
            rng.range(85.0, 115.0),
            &[(1.0, 0.06, 1.0), (1.9, 0.035, 0.45), (3.3, 0.02, 0.2)],
        ),
    );
    f.burst(0.0, 0.06, Biquad::lowpass(fs, 600.0, 0.7), 0.12, 0.03);
    crate::crawl::straw(
        &mut f,
        &mut rec,
        &mut rng,
        0.004,
        if gun { 0.016 } else { 0.01 },
        if gun { 0.3 } else { 0.18 },
    );
    if gun {
        // Straw and chaff thrown out of the back.
        let s = f.burst(0.01, 0.35, Biquad::bandpass(fs, 3_200.0, 0.6), 0.05, 0.25);
        s.grains = 0.9;
    } else {
        // The shaft quivering where it stands.
        f.strike(
            0.006,
            0.002,
            0.12,
            modes(
                fs,
                rng.range(170.0, 220.0),
                &[(1.0, 0.3, 1.0), (2.76, 0.15, 0.3)],
            ),
        );
    }
    f.last(0.7);
    f
}

/// A miss landing: into earth, or on something hard (wood, stone).
pub(crate) fn lands_sound(
    fs: f32,
    seed: u64,
    arm: Arm,
    earth: bool,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let (mut f, mut rec, mut rng) = foley(fs, seed, recordings, wait);
    match arm {
        Arm::Bow => {
            if !rec.take(&mut f, "arrow_hit", 0.0, 0.03, 0.8) {
                if earth {
                    f.strike(
                        0.0,
                        0.003,
                        0.8,
                        modes(
                            fs,
                            rng.range(110.0, 150.0),
                            &[(1.0, 0.05, 1.0), (2.2, 0.03, 0.4)],
                        ),
                    );
                    f.burst(0.0, 0.08, Biquad::lowpass(fs, 1_200.0, 0.7), 0.15, 0.05);
                } else {
                    f.strike(
                        0.0,
                        0.001,
                        0.8,
                        modes(
                            fs,
                            rng.range(260.0, 340.0),
                            &[(1.0, 0.08, 1.0), (2.4, 0.05, 0.5), (4.1, 0.03, 0.25)],
                        ),
                    );
                }
            }
            // The shaft quivering where it stands.
            f.strike(
                0.004,
                0.002,
                if earth { 0.08 } else { 0.15 },
                modes(
                    fs,
                    rng.range(170.0, 220.0),
                    &[(1.0, 0.3, 1.0), (2.76, 0.15, 0.3)],
                ),
            );
            f.last(0.6);
        }
        Arm::Gun => {
            if !rec.take(&mut f, "bullet_hit", 0.0, 0.08, 0.6) {
                if earth {
                    let s = f.burst(0.0, 0.12, Biquad::lowpass(fs, 1_400.0, 0.7), 0.3, 0.03);
                    s.grains = 0.6;
                    f.strike(0.0, 0.002, 0.5, modes(fs, 140.0, &[(1.0, 0.04, 1.0)]));
                } else {
                    f.strike(
                        0.0,
                        0.0004,
                        0.8,
                        modes(
                            fs,
                            rng.range(2_200.0, 2_900.0),
                            &[(1.0, 0.03, 1.0), (2.1, 0.02, 0.5)],
                        ),
                    );
                    let s = f.burst(0.002, 0.15, Biquad::bandpass(fs, 3_000.0, 0.8), 0.08, 0.05);
                    s.grains = 0.8;
                }
            }
            // Off something hard, now and then it whines away.
            if rng.range(0.0, 1.0) < if earth { 0.12 } else { 0.35 } {
                let at = 0.03;
                if !rec.take(&mut f, "ricochet", at, 0.05, 0.8) {
                    let b = f.burst(at, 0.5, Biquad::bandpass(fs, 3_200.0, 9.0), 0.5, 0.05);
                    b.glide = Some((
                        rng.range(3_000.0, 3_800.0),
                        rng.range(1_400.0, 1_900.0),
                        9.0,
                    ));
                }
            }
            f.last(0.7);
        }
    }
    f
}

// --------------------------------------------------------------------------- following shots

/// A shot in the air: where its last piece stopped, when, how fast, by what.
#[derive(Debug, Clone, Copy)]
struct Flight {
    end: DVec3,
    when: f64,
    speed: f32,
    arm: Arm,
}

#[derive(Resource, Debug, Default)]
pub(crate) struct Shots {
    flights: HashMap<Entity, Flight>,
    /// When each shooter's shot was last heard going by (once a shot).
    by: HashMap<Entity, f64>,
    /// Blows that struck bodies lately: where, when.
    bodies: Vec<(DVec3, f64)>,
    /// Whether each gunner's last shot was black powder (their reload goes by it).
    powder: HashMap<Entity, bool>,
    /// Straw butts struck lately (the RPG's `butt_struck`): where, when.
    butts: Vec<(DVec3, f64)>,
}

/// How close the segment `a`..`b` passes `p`: the distance and the point.
fn closest(a: DVec3, b: DVec3, p: DVec3) -> (f64, DVec3) {
    let ab = b - a;
    let t = if ab.length_squared() > 1e-9 {
        ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let q = a + ab * t;
    (q.distance(p), q)
}

/// Bows and rifles loosed, going by, landing; draws and reloads (`PostUpdate`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn shot_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    ground: Option<Res<Ground>>,
    mut traces: MessageReader<ProjectileTrace>,
    mut damage: MessageReader<DamageEvent>,
    mut triggers: MessageReader<AnimationTrigger>,
    mut stories: MessageReader<StoryEvent>,
    arms: Query<(Option<&Loadout>, &GlobalTransform)>,
    mut state: ResMut<Shots>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let running = audio.is_running() && settings.shots;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let now = time.elapsed_secs_f64();
    let mut cue = |id: VoiceId, at: DVec3, name: &str, loud: f32| {
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: name.into(),
                loudness: loud,
            });
        }
    };

    for d in damage.read() {
        if matches!(d.kind, DamageKind::Pierce | DamageKind::Ballistic) {
            state.bodies.push((d.point, now));
        }
    }
    state.bodies.retain(|b| now - b.1 < 0.4);
    for s in stories.read() {
        if s.kind == "butt_struck"
            && let Some(b) = s.target
            && let Ok((_, at)) = arms.get(b)
        {
            state.butts.push((at.translation(), now));
        }
    }
    state.butts.retain(|b| now - b.1 < BUTT_S);

    // The hands: draws, lets down, reloads.
    for t in triggers.read() {
        let Ok((load, place)) = arms.get(t.entity) else {
            continue;
        };
        let Some(class) = load.map(|l| l.main) else {
            continue;
        };
        let at = place.translation() + DVec3::Y * 1.3;
        if !running || at.distance(ears) > HANDS_M {
            continue;
        }
        let seed = audio.next_seed();
        let (f, name) = match (t.name.as_str(), class) {
            ("draw", ItemClass::Bow) => (
                draw_sound(fs, seed, true, &mut recordings, wait),
                "shot.draw",
            ),
            ("lower", ItemClass::Bow) => (
                draw_sound(fs, seed, false, &mut recordings, wait),
                "shot.lower",
            ),
            ("reload", ItemClass::Firearm) if state.powder.get(&t.entity) == Some(&true) => (
                powder_reload_sound(fs, seed, &mut recordings, wait),
                "shot.reload",
            ),
            ("reload", ItemClass::Firearm) => {
                (reload_sound(fs, seed, &mut recordings, wait), "shot.reload")
            }
            _ => continue,
        };
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(at)
                .range(1.5, HANDS_M as f32)
                .follow(t.entity)
                .source(Some(t.entity)),
        );
        cue(id, at, name, 0.05);
    }

    // Shots, a piece at a time.
    let mut landed: Vec<Flight> = Vec::new();
    for tr in traces.read() {
        let Some(shooter) = tr.shooter else {
            continue;
        };
        let load = arms.get(shooter).ok().and_then(|(l, _)| l);
        let Some(arm) = Arm::of(load, tr.speed) else {
            continue;
        };
        let carried_on = state
            .flights
            .get(&shooter)
            .is_some_and(|f| f.end.distance(tr.from) < ON_M);
        if !carried_on {
            // A new one: the last from this shooter landed, and this one was loosed.
            if let Some(f) = state.flights.remove(&shooter) {
                landed.push(f);
            }
            state.by.remove(&shooter);
            if arm == Arm::Gun {
                if state.powder.len() > 512 {
                    state.powder.clear();
                }
                state.powder.insert(shooter, tr.speed < POWDER_MPS);
            }
            let d = tr.from.distance(ears);
            if running {
                let seed = audio.next_seed();
                let powder = arm == Arm::Gun && tr.speed < POWDER_MPS;
                let (f, name, far, loud): (Foley, &str, f64, f32) = match arm {
                    Arm::Gun if powder && d > FAR_M => (
                        powder_far_sound(fs, seed, &mut recordings, wait),
                        "shot.report_far",
                        REPORT_M,
                        0.8,
                    ),
                    Arm::Gun if powder => (
                        powder_report_sound(fs, seed, d < 12.0, &mut recordings, wait),
                        "shot.report",
                        REPORT_M,
                        1.0,
                    ),
                    Arm::Gun if d > FAR_M => (
                        far_report_sound(fs, seed, &mut recordings, wait),
                        "shot.report_far",
                        REPORT_M,
                        0.8,
                    ),
                    Arm::Gun => (
                        report_sound(fs, seed, d < 12.0, &mut recordings, wait),
                        "shot.report",
                        REPORT_M,
                        1.0,
                    ),
                    Arm::Bow => (
                        loose_sound(fs, seed, &mut recordings, wait),
                        "shot.loose",
                        BOW_M,
                        0.15,
                    ),
                };
                if d < far {
                    let (near, send) = match arm {
                        Arm::Gun => (10.0, 0.35),
                        Arm::Bow => (2.0, 0.1),
                    };
                    let id = audio.play_boxed(
                        Box::new(f),
                        PlayOptions::at(tr.from)
                            .range(near, far as f32)
                            .reverb(send)
                            .source(Some(shooter)),
                    );
                    cue(id, tr.from, name, loud);
                }
            }
        }
        // Going by the ears (not one's own).
        let (miss, by_at) = closest(tr.from, tr.to, ears);
        let heard_by = state.by.get(&shooter).is_some_and(|&w| now - w < 1.0);
        if running
            && !heard_by
            && miss < BY_M[arm.i()]
            && tr.from.distance(ears) > 3.0
            && tr.to.distance(ears) > 0.6
        {
            state.by.insert(shooter, now);
            let f = by_sound(
                fs,
                audio.next_seed(),
                arm,
                tr.speed,
                miss as f32,
                &mut recordings,
                wait,
            );
            let id = audio.play_boxed(
                Box::new(f),
                PlayOptions::at(by_at).range(0.5, BY_M[arm.i()] as f32 * 2.0),
            );
            cue(id, by_at, "shot.by", 0.3);
        }
        state.flights.insert(
            shooter,
            Flight {
                end: tr.to,
                when: now,
                speed: tr.speed,
                arm,
            },
        );
    }
    // Flights not carried on have landed.
    let gone: Vec<Entity> = state
        .flights
        .iter()
        .filter(|(_, f)| now - f.when >= LANDED_S)
        .map(|(e, _)| *e)
        .collect();
    for e in gone {
        if let Some(f) = state.flights.remove(&e) {
            landed.push(f);
        }
        state.by.remove(&e);
    }
    for f in landed {
        let d = f.end.distance(ears);
        let on_body = state.bodies.iter().any(|b| b.0.distance(f.end) < BODY_M);
        if !running || on_body || d > LANDS_M[f.arm.i()] || f.speed <= 0.0 {
            continue;
        }
        let in_butt = state.butts.iter().any(|(b, _)| {
            DVec3::new(f.end.x - b.x, 0.0, f.end.z - b.z).length() < BUTT_M
                && (f.end.y - b.y).abs() < 2.5
        });
        let earth = ground
            .as_ref()
            .and_then(|g| g.height(f.end))
            .is_some_and(|h| (f.end.y - h).abs() < 0.35);
        let sound = if in_butt {
            butt_sound(fs, audio.next_seed(), f.arm, &mut recordings, wait)
        } else {
            lands_sound(fs, audio.next_seed(), f.arm, earth, &mut recordings, wait)
        };
        let id = audio.play_boxed(
            Box::new(sound),
            PlayOptions::at(f.end)
                .range(2.0, LANDS_M[f.arm.i()] as f32)
                .reverb(0.15),
        );
        cue(
            id,
            f.end,
            if in_butt { "shot.butt" } else { "shot.lands" },
            0.2,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    fn render(f: &mut Foley, secs: f32) -> Vec<f32> {
        let mut out = vec![0.0; (secs * FS) as usize];
        let n = f.fill(&mut out);
        out.truncate(n);
        out
    }

    fn peak(s: &[f32]) -> f32 {
        s.iter().fold(0.0f32, |m, x| m.max(x.abs()))
    }

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|x| x * x).sum::<f32>() / s.len().max(1) as f32).sqrt()
    }

    #[test]
    fn a_report_is_a_hard_crack_that_rolls_off_and_a_far_one_is_dull() {
        let mut rec = Recordings::default();
        let near = render(&mut report_sound(FS, 3, true, &mut rec, false), 2.0);
        let far = render(&mut far_report_sound(FS, 3, &mut rec, false), 3.0);
        let at = |t: f32| (t * FS) as usize;
        // Sharp: the first 10 ms hold the peak.
        assert!(peak(&near[..at(0.01)]) > 0.5, "{}", peak(&near[..at(0.01)]));
        // And it rolls on after.
        assert!(rms(&near[at(0.3)..at(0.8)]) > 0.003);
        // A far one has no crack: little of it is above 2 kHz.
        let bright = |s: &[f32]| {
            let mut hp = Biquad::highpass(FS, 2_000.0, 0.7);
            let h: Vec<f32> = s.iter().map(|&x| hp.process(x)).collect();
            rms(&h) / rms(s)
        };
        assert!(
            bright(&far) < 0.5 * bright(&near),
            "{} {}",
            bright(&far),
            bright(&near)
        );
    }

    #[test]
    fn a_bow_thrums_and_a_draw_creaks_longer_than_a_let_down() {
        let mut rec = Recordings::default();
        let loose = render(&mut loose_sound(FS, 5, &mut rec, false), 1.0);
        assert!(peak(&loose) > 0.05);
        let draw = render(&mut draw_sound(FS, 5, true, &mut rec, false), 1.5);
        let lower = render(&mut draw_sound(FS, 5, false, &mut rec, false), 1.5);
        assert!(draw.len() > lower.len());
        assert!(rms(&draw) > 1e-4);
    }

    #[test]
    fn a_bullet_snaps_by_only_when_faster_than_sound() {
        let mut rec = Recordings::default();
        let fast = render(
            &mut by_sound(FS, 7, Arm::Gun, 600.0, 1.0, &mut rec, false),
            0.5,
        );
        let slow = render(
            &mut by_sound(FS, 7, Arm::Gun, 300.0, 1.0, &mut rec, false),
            0.5,
        );
        let at = |t: f32| (t * FS) as usize;
        assert!(peak(&fast[..at(0.01)]) > 2.0 * peak(&slow[..at(0.01)]));
    }

    #[test]
    fn shots_by_what_fired_them() {
        let bow = Loadout {
            main: ItemClass::Bow,
            ..Default::default()
        };
        let staff = Loadout {
            main: ItemClass::SpellFocus,
            ..Default::default()
        };
        assert_eq!(Arm::of(Some(&bow), 60.0), Some(Arm::Bow));
        assert_eq!(Arm::of(Some(&staff), 900.0), None);
        assert_eq!(Arm::of(None, 600.0), Some(Arm::Gun));
        assert_eq!(Arm::of(None, 40.0), None);
    }

    #[test]
    fn closest_point_of_a_shot_to_the_ears() {
        let (d, q) = closest(
            DVec3::new(-10.0, 1.5, 2.0),
            DVec3::new(10.0, 1.5, 2.0),
            DVec3::new(0.0, 1.5, 0.0),
        );
        assert!((d - 2.0).abs() < 1e-9 && q.x.abs() < 1e-9);
    }
}
