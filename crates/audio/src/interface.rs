//! The menus' own sounds: a game says what the player did with a [`UiSound`] and it plays on
//! the UI bus, unpositioned and in real time (a paused or slowed game still clicks).
//!
//! One palette, walnut and brass and paper, so the menus sound like one made thing:
//!
//! * **Click**: a crisp knock of hard wood with a brass tick in it (a right click knocks lower).
//! * **Hover**: the faintest tick, never more than one every 50 ms.
//! * **Open / close**: a sheet of paper unfolding and the card set down; folding it away.
//! * **Tab**: a page turned. **Adjust**: a ratchet's tooth.
//! * **Pick / drop / cancel**: lifted, set down with a thunk, put back.
//! * **Notices**: good news two bright chimes rising, bad news a dull double knock, a warning
//!   a lower bell twice, news one soft chime, a rare find a rising run of bells.
//! * **Coins**: a few coins or a heap of them, by how much was spent.
//!
//! A role-playing game's pack, hands, locks and getting better are heard the same way
//! ([`crate::belongings`]): things taken, put on and used by what they are made of, a level's
//! drum and bells, a pick in a lock.

use engine_core::prelude::*;

use crate::belongings::{self, Handled, Rec, Rise, Tumbler};
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// What kind of notice it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Info,
    Good,
    Bad,
    Warn,
    /// Something rare.
    Loot,
}

/// Something the player did in the menus, or the game told them.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub enum UiSound {
    /// A button pressed (`alt`: a right click).
    Click { alt: bool },
    /// The pointer or focus moved onto something that can be pressed.
    Hover,
    /// A panel or window opened.
    Open,
    /// A panel or window closed.
    Close,
    /// A tab changed.
    Tab,
    /// A slider or stepper moved one step.
    Adjust,
    /// Something picked up to drag.
    Pick,
    /// Something dropped where it goes.
    Drop,
    /// A drag put back, or a choice refused.
    Cancel,
    /// A notice.
    Notify(Tone),
    /// Coins paid out, this many.
    Coins { amount: f32 },
    /// Something taken into the pack (picked up, bought, given, looted).
    Take(Handled),
    /// Something put on, or taken in hand.
    Equip(Handled),
    /// Something taken off, or put away.
    Unequip(Handled),
    /// Something used up: eaten (food, herbs), drunk (glass), bound on (cloth), read (paper,
    /// a book).
    Use(Handled),
    /// Getting better at something (or standing lost).
    Rise(Rise),
    /// A pick in a lock, or a locked latch tried.
    Lock(Tumbler),
    /// A crime: done (something taken that wasn't yours) or seen.
    Crime { seen: bool },
}

impl UiSound {
    /// The cue's name ("ui.click", "ui.take.blade", "ui.rise.level"...).
    pub fn name(self) -> String {
        let kind = |what: &str, h: &str| format!("ui.{what}.{h}");
        match self {
            UiSound::Take(h) => return kind("take", h.name()),
            UiSound::Equip(h) => return kind("equip", h.name()),
            UiSound::Unequip(h) => return kind("unequip", h.name()),
            UiSound::Use(h) => return kind("use", h.name()),
            UiSound::Rise(r) => return kind("rise", r.name()),
            UiSound::Lock(t) => return kind("lock", t.name()),
            UiSound::Crime { seen: true } => return "ui.crime.seen".into(),
            UiSound::Crime { seen: false } => return "ui.crime.done".into(),
            _ => {}
        }
        match self {
            UiSound::Click { .. } => "ui.click",
            UiSound::Hover => "ui.hover",
            UiSound::Open => "ui.open",
            UiSound::Close => "ui.close",
            UiSound::Tab => "ui.tab",
            UiSound::Adjust => "ui.adjust",
            UiSound::Pick => "ui.pick",
            UiSound::Drop => "ui.drop",
            UiSound::Cancel => "ui.cancel",
            UiSound::Notify(Tone::Info) => "ui.notify.info",
            UiSound::Notify(Tone::Good) => "ui.notify.good",
            UiSound::Notify(Tone::Bad) => "ui.notify.bad",
            UiSound::Notify(Tone::Warn) => "ui.notify.warn",
            UiSound::Notify(Tone::Loot) => "ui.notify.loot",
            UiSound::Coins { .. } => "ui.coins",
            _ => "ui",
        }
        .into()
    }

    /// Level on the UI bus, dB: the small, frequent ones sit low.
    fn gain_db(self) -> f32 {
        match self {
            UiSound::Hover => -9.0,
            UiSound::Adjust => -4.0,
            UiSound::Tab => -6.0,
            UiSound::Click { .. } | UiSound::Drop => -4.0,
            UiSound::Open | UiSound::Close | UiSound::Pick | UiSound::Cancel => -1.0,
            UiSound::Notify(_) => -6.0,
            UiSound::Coins { .. } => 0.0,
            UiSound::Take(_) => -3.0,
            UiSound::Equip(_) | UiSound::Unequip(_) => -2.0,
            UiSound::Use(_) => -2.0,
            UiSound::Rise(Rise::Level) => -3.0,
            UiSound::Rise(_) => -6.0,
            UiSound::Lock(Tumbler::Slide) => -7.0,
            UiSound::Lock(Tumbler::Spring | Tumbler::Give) => -3.0,
            UiSound::Lock(Tumbler::Bind) => 2.0,
            UiSound::Lock(_) => -2.0,
            UiSound::Crime { seen: true } => -9.0,
            UiSound::Crime { seen: false } => -4.0,
        }
    }

    /// How soon the same sound again is still the same one, s.
    fn gap(self) -> f64 {
        match self {
            UiSound::Hover => 0.05,
            UiSound::Adjust => 0.03,
            // Taking everything from a chest is one handful, not a clatter.
            UiSound::Take(_) => 0.12,
            UiSound::Rise(_) => 0.5,
            _ => 0.02,
        }
    }
}

/// Hard wood knocked: a click's body.
fn knock(f: &mut Foley, at: f32, hz: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.0003,
        force,
        modes(
            fs,
            hz,
            &[(1.0, 0.035, 1.0), (2.32, 0.02, 0.5), (4.1, 0.012, 0.3)],
        ),
    );
}

/// A small brass tick.
fn tick(f: &mut Foley, at: f32, hz: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.00015,
        force,
        modes(fs, hz, &[(1.0, 0.05, 1.0), (2.76, 0.03, 0.4)]),
    );
}

/// A small hand bell, struck once: partials of a bell (hum, prime, tierce, quint, nominal).
fn chime(f: &mut Foley, at: f32, hz: f32, force: f32, ring: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.0002,
        force,
        modes(
            fs,
            hz,
            &[
                (0.5, 1.4 * ring, 0.25),
                (1.0, 1.1 * ring, 1.0),
                (1.19, 0.8 * ring, 0.35),
                (1.5, 0.6 * ring, 0.3),
                (2.0, 0.45 * ring, 0.4),
                (2.97, 0.25 * ring, 0.15),
            ],
        ),
    );
}

/// The sound of `ui` (recorded takes for the pack and the lock from `recordings`, waited for
/// when `wait`).
pub(crate) fn sound(
    fs: f32,
    ui: UiSound,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x0071));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x0B31_0261),
    };
    // A little variety so a run of clicks doesn't sound like a machine gun.
    let v = rng.range(0.96, 1.04);
    match ui {
        UiSound::Click { alt } => {
            let k = if alt { 0.72 } else { 1.0 };
            knock(&mut f, 0.0, 1_500.0 * k * v, 0.55);
            tick(&mut f, 0.0015, 4_300.0 * k * v, 0.18);
            f.last(0.2);
        }
        UiSound::Hover => {
            tick(&mut f, 0.0, 3_400.0 * v, 0.2);
            f.last(0.1);
        }
        UiSound::Open => {
            let b = f.burst(0.0, 0.17, Biquad::bandpass(fs, 700.0, 1.0), 0.3, 0.55);
            b.glide = Some((700.0, 2_600.0, 1.0));
            b.grains = 0.12;
            knock(&mut f, 0.15, 720.0 * v, 0.4);
            tick(&mut f, 0.152, 2_900.0 * v, 0.06);
            f.last(0.35);
        }
        UiSound::Close => {
            let b = f.burst(0.0, 0.14, Biquad::bandpass(fs, 2_400.0, 1.0), 0.26, 0.4);
            b.glide = Some((2_400.0, 650.0, 1.0));
            b.grains = 0.12;
            knock(&mut f, 0.11, 560.0 * v, 0.38);
            f.last(0.3);
        }
        UiSound::Tab => {
            let b = f.burst(0.0, 0.09, Biquad::bandpass(fs, 2_400.0, 0.8), 0.32, 0.3);
            b.grains = 0.5;
            tick(&mut f, 0.06, 2_200.0 * v, 0.12);
            f.last(0.2);
        }
        UiSound::Adjust => {
            tick(&mut f, 0.0, 2_600.0 * v, 0.3);
            knock(&mut f, 0.0, 1_900.0 * v, 0.12);
            f.last(0.1);
        }
        UiSound::Pick => {
            knock(&mut f, 0.0, 950.0 * v, 0.35);
            let b = f.burst(0.01, 0.08, Biquad::bandpass(fs, 800.0, 1.2), 0.15, 0.5);
            b.glide = Some((800.0, 1_700.0, 1.2));
            f.last(0.2);
        }
        UiSound::Drop => {
            let fs = f.fs;
            f.strike(
                0.0,
                0.0015,
                0.7,
                modes(fs, 300.0 * v, &[(1.0, 0.06, 1.0), (2.4, 0.03, 0.4)]),
            );
            tick(&mut f, 0.008, 2_200.0 * v, 0.12);
            f.last(0.25);
        }
        UiSound::Cancel => {
            knock(&mut f, 0.0, 900.0 * v, 0.35);
            knock(&mut f, 0.085, 690.0 * v, 0.3);
            f.last(0.3);
        }
        UiSound::Notify(tone) => match tone {
            Tone::Good => {
                // A major third up: brightly done.
                chime(&mut f, 0.0, 1_320.0, 0.5, 1.0);
                chime(&mut f, 0.11, 1_650.0, 0.55, 1.2);
                f.last(1.8);
            }
            Tone::Bad => {
                // Denied: two dull knocks falling a semitone, a thud under them.
                let fs = f.fs;
                for (k, hz) in [430.0, 405.0].into_iter().enumerate() {
                    f.strike(
                        k as f32 * 0.13,
                        0.001,
                        0.6,
                        modes(
                            fs,
                            hz,
                            &[(1.0, 0.07, 1.0), (2.1, 0.04, 0.4), (3.3, 0.02, 0.2)],
                        ),
                    );
                }
                f.strike(
                    0.0,
                    0.003,
                    0.5,
                    modes(fs, 140.0, &[(1.0, 0.1, 1.0), (2.0, 0.05, 0.3)]),
                );
                f.last(0.6);
            }
            Tone::Warn => {
                chime(&mut f, 0.0, 880.0, 0.5, 0.8);
                chime(&mut f, 0.2, 880.0, 0.45, 0.8);
                f.last(1.4);
            }
            Tone::Info => {
                chime(&mut f, 0.0, 1_760.0, 0.4, 0.7);
                f.last(1.0);
            }
            Tone::Loot => {
                // A rising run of little bells and a sparkle over it.
                for (k, hz) in [1_320.0, 1_650.0, 1_980.0, 2_640.0].into_iter().enumerate() {
                    chime(&mut f, k as f32 * 0.065, hz, 0.4 + 0.05 * k as f32, 1.1);
                }
                for k in 0..6 {
                    tick(
                        &mut f,
                        0.25 + k as f32 * rng.range(0.03, 0.06),
                        rng.range(5_000.0, 7_500.0),
                        0.08,
                    );
                }
                f.last(2.0);
            }
        },
        UiSound::Coins { amount } => {
            // A few coins for a little, a heap for a lot.
            let n = (2.0 + (amount.max(1.0) / 10.0).log2()).clamp(2.0, 9.0) as usize;
            let mut t = 0.0;
            let fs = f.fs;
            for k in 0..n {
                let hz = rng.range(3_600.0, 6_000.0);
                f.strike(
                    t,
                    0.0002,
                    rng.range(0.25, 0.45) * (1.0 - 0.05 * k as f32),
                    modes(
                        fs,
                        hz,
                        &[(1.0, 0.22, 1.0), (1.47, 0.15, 0.6), (2.31, 0.1, 0.35)],
                    ),
                );
                t += rng.range(0.03, 0.09);
            }
            // The purse.
            f.burst(0.0, 0.12, Biquad::lowpass(fs, 900.0, 0.7), 0.12, 0.3);
            f.last(t + 0.5);
        }
        UiSound::Take(h) => belongings::taken(&mut f, h, &mut rec, &mut rng),
        UiSound::Equip(h) => belongings::equipped(&mut f, h, &mut rec, &mut rng),
        UiSound::Unequip(h) => belongings::unequipped(&mut f, h, &mut rec, &mut rng),
        UiSound::Use(h) => belongings::used(&mut f, h, &mut rec, &mut rng),
        UiSound::Rise(r) => belongings::rise(&mut f, r, &mut rng),
        UiSound::Lock(t) => belongings::tumbler(&mut f, t, &mut rec, &mut rng),
        UiSound::Crime { seen } => belongings::crime(&mut f, seen, &mut rng),
    }
    f
}

/// When each kind last played (real seconds), so a burst of the same one plays once.
#[derive(Default)]
pub(crate) struct Recent {
    last: Vec<(String, f64)>,
    preloaded: bool,
}

/// Plays what the player did in the menus.
pub(crate) fn interface_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut events: MessageReader<UiSound>,
    mut cues: MessageWriter<AudioCue>,
    mut recordings: ResMut<Recordings>,
    mut recent: Local<Recent>,
) {
    let enabled = audio.is_running() && settings.interface;
    if enabled && !recent.preloaded {
        // The pack's recordings are small; have them in memory before the first is wanted.
        belongings::preload(&mut recordings);
        recent.preloaded = true;
    }
    let now = time.real_elapsed_secs_f64();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let mut played = 0;
    for ui in events.read() {
        if !enabled || played >= 4 {
            continue;
        }
        let name = ui.name();
        // The same sound again this soon is one sound (hover: at most every 50 ms).
        let gap = ui.gap();
        if recent
            .last
            .iter()
            .any(|(n, t)| *n == name && now - *t < gap)
        {
            continue;
        }
        recent.last.retain(|(n, t)| *n != name && now - *t < 1.0);
        recent.last.push((name.clone(), now));
        let seed = audio.next_seed();
        let id = audio.play_boxed(
            Box::new(sound(fs, *ui, seed, &mut recordings, wait)),
            PlayOptions::ui().gain_db(ui.gain_db()),
        );
        if !id.is_none() {
            played += 1;
            cues.write(AudioCue {
                voice: id,
                position: None,
                name,
                // Nobody in the world hears the menus.
                loudness: 0.0,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    #[test]
    fn every_menu_sound_is_short_and_not_too_loud() {
        let all = [
            UiSound::Click { alt: false },
            UiSound::Click { alt: true },
            UiSound::Hover,
            UiSound::Open,
            UiSound::Close,
            UiSound::Tab,
            UiSound::Adjust,
            UiSound::Pick,
            UiSound::Drop,
            UiSound::Cancel,
            UiSound::Notify(Tone::Info),
            UiSound::Notify(Tone::Good),
            UiSound::Notify(Tone::Bad),
            UiSound::Notify(Tone::Warn),
            UiSound::Notify(Tone::Loot),
            UiSound::Coins { amount: 5.0 },
            UiSound::Coins { amount: 5_000.0 },
            UiSound::Rise(Rise::Skill),
            UiSound::Rise(Rise::Level),
            UiSound::Rise(Rise::Perk),
            UiSound::Rise(Rise::Rank),
            UiSound::Rise(Rise::Fall),
            UiSound::Crime { seen: false },
            UiSound::Crime { seen: true },
        ]
        .into_iter()
        .chain(
            [
                Handled::Coins,
                Handled::Blade,
                Handled::Blunt,
                Handled::Bow,
                Handled::Shield,
                Handled::Mail,
                Handled::Plate,
                Handled::Leather,
                Handled::Cloth,
                Handled::Glass,
                Handled::Herb,
                Handled::Food,
                Handled::Paper,
                Handled::Book,
                Handled::Metal,
                Handled::Stone,
                Handled::Wood,
            ]
            .into_iter()
            .flat_map(|h| {
                [
                    UiSound::Take(h),
                    UiSound::Equip(h),
                    UiSound::Unequip(h),
                    UiSound::Use(h),
                ]
            }),
        )
        .chain(
            [
                Tumbler::Slide,
                Tumbler::Spring,
                Tumbler::Bind,
                Tumbler::Give,
                Tumbler::Set,
                Tumbler::Drop,
                Tumbler::Snap,
                Tumbler::Turn,
                Tumbler::Rattle,
            ]
            .map(UiSound::Lock),
        );
        let fs = 48_000.0;
        let mut recordings = Recordings::default();
        for ui in all {
            let mut s = sound(fs, ui, 7, &mut recordings, false);
            let mut buf = vec![0.0; (fs * 4.0) as usize];
            let n = s.fill(&mut buf);
            let secs = n as f32 / fs;
            let peak = buf[..n].iter().fold(0.0f32, |a, x| a.max(x.abs()));
            let most = if ui == UiSound::Rise(Rise::Level) {
                3.6
            } else {
                2.9
            };
            assert!(secs < most, "{ui:?} lasts {secs} s");
            assert!(peak > 0.02 && peak < 0.99, "{ui:?} peak {peak}");
        }
    }
}
