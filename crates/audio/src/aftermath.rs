//! What spells leave behind, heard. Spells set bodies' [`Statuses`] and send the world's
//! requests (ignite, douse, freeze, growth, a mind turned, a death); each is heard where it
//! happens:
//!
//! * a body catching fire whoomps, frost closing round it crackles shut, and a frozen body
//!   breaking free shatters; each chill stack hisses faintly;
//! * a shock zaps; stone gripping the feet grinds up and crumbles away; a ward broken in the
//!   hands cracks like glass; a body going veiled breathes out of hearing, and back in;
//! * dread comes with a whisper and a low swell;
//! * fire set to a spot whoomps by its size; water thrown splashes and hisses into steam;
//!   open water freezing over cracks and sings the falling "pew" of lake ice, and groans as
//!   it thaws; plants sped up creak and rustle, withered ones crackle dry;
//! * a mind turned is marked on its body: fear whispers, calm chimes, a command sounds a
//!   low fifth, frenzy growls;
//! * a body killed by fire flares out, by cold shatters, by magic dissolves in a whisper.
//!
//! Held statuses (a body burning, frozen, shocked, bleeding, rotting) are heard from the
//! status looks magic attaches (`crate::spells`); this module plays the moments. A body is
//! first seen silent; the same moment at the same spot is heard once.
//!
//! Recordings from `assets/audio/spells.json` play under the synthesis where they load.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::{
    DamageKind, Died, Douse, FreezeRequest, GrowthPulse, IgniteRequest, MindEffect, MindKind,
    Statuses,
};

use crate::animal_takes::TakeSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::spells::{Family, cuts, impact};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Bodies whose statuses are listened to, within this far, m.
pub const STATUS_RANGE_M: f64 = 40.0;
/// The same moment within this far and this long of another is heard once.
const SAME_SPOT_M: f64 = 2.0;
const SAME_SECS: f64 = 0.35;

/// A moment left behind by a spell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Aftermath {
    /// Fire set to a spot, `radius` m.
    Ignite {
        radius: f32,
    },
    /// Water thrown, kg.
    Douse {
        kg: f32,
    },
    /// Open water freezing over, `radius` m.
    Freeze {
        radius: f32,
    },
    /// Ice thawing, `radius` m.
    Thaw {
        radius: f32,
    },
    /// Plants sped up over `secs`.
    Grow {
        secs: f32,
    },
    /// Plants withered over `secs`.
    Wither {
        secs: f32,
    },
    Fear,
    Calm,
    Command,
    Frenzy,
    /// A body caught fire.
    Burn,
    /// Frost closed round a body.
    Frozen,
    /// A frozen body broke free.
    Shatter,
    /// A chill stack.
    Chill,
    Shock,
    Root,
    Unroot,
    /// A held ward broke in the hands.
    WardBreak,
    VeilOn,
    VeilOff,
    Dread,
    DiedBurning,
    DiedFrozen,
    DiedMagic,
    /// Killed by a blow or an arrow: the body falling.
    Fell,
}

impl Aftermath {
    /// The cue name, `aftermath.<name>`, and the key two moments are "the same" by.
    pub fn name(self) -> &'static str {
        match self {
            Aftermath::Ignite { .. } | Aftermath::Burn => "ignite",
            Aftermath::Douse { .. } => "douse",
            Aftermath::Freeze { .. } => "freeze",
            Aftermath::Thaw { .. } => "thaw",
            Aftermath::Grow { .. } => "grow",
            Aftermath::Wither { .. } => "wither",
            Aftermath::Fear | Aftermath::Dread => "fear",
            Aftermath::Calm => "calm",
            Aftermath::Command => "command",
            Aftermath::Frenzy => "frenzy",
            Aftermath::Frozen => "frozen",
            // A frozen body killed shatters once.
            Aftermath::Shatter | Aftermath::DiedFrozen => "shatter",
            Aftermath::Chill => "chill",
            Aftermath::Shock => "shock",
            Aftermath::Root => "root",
            Aftermath::Unroot => "unroot",
            Aftermath::WardBreak => "ward_break",
            Aftermath::VeilOn => "veil_on",
            Aftermath::VeilOff => "veil_off",
            Aftermath::DiedBurning => "died_burning",
            Aftermath::DiedMagic => "died_magic",
            Aftermath::Fell => "fell",
        }
    }

    /// How far it is heard, m.
    pub fn reach_m(self) -> f32 {
        match self {
            Aftermath::Ignite { radius } => 30.0 * radius.clamp(0.4, 4.0).sqrt(),
            Aftermath::Douse { kg } => 25.0 * (kg / 10.0).clamp(0.3, 4.0).sqrt(),
            Aftermath::Freeze { .. } | Aftermath::Thaw { .. } => 45.0,
            Aftermath::Grow { .. } | Aftermath::Wither { .. } => 25.0,
            Aftermath::Shatter | Aftermath::WardBreak => 30.0,
            Aftermath::DiedBurning | Aftermath::DiedFrozen | Aftermath::DiedMagic => 30.0,
            Aftermath::Fell => 35.0,
            Aftermath::Burn | Aftermath::Frozen | Aftermath::Shock | Aftermath::Root => 25.0,
            Aftermath::Fear | Aftermath::Calm | Aftermath::Command | Aftermath::Frenzy => 20.0,
            Aftermath::Unroot => 20.0,
            Aftermath::VeilOn | Aftermath::VeilOff | Aftermath::Dread => 15.0,
            Aftermath::Chill => 12.0,
        }
    }

    /// The sound, with recordings under it where they have loaded (`wait` for tools).
    pub(crate) fn sound(
        self,
        fs: f32,
        seed: u64,
        recordings: &mut Recordings,
        wait: bool,
    ) -> Foley {
        let mut rng = Noise::new(seed ^ 0xAF7E_0A70);
        let mut f = Foley::new(fs, Noise::new(rng.next_u32() as u64));
        let mut rec = Rec {
            recordings,
            wait,
            rng: Noise::new(rng.next_u32() as u64),
        };
        match self {
            Aftermath::Ignite { radius } => {
                let k = radius.clamp(0.4, 4.0).sqrt();
                whoomp(&mut f, k);
                rec.take(&mut f, "fire", 0.0, 0.12 * k, 9.0, 1.0);
            }
            Aftermath::Burn => {
                whoomp(&mut f, 0.6);
                rec.take(&mut f, "fire", 0.0, 0.08, 9.0, 1.05);
            }
            Aftermath::Douse { kg } => {
                let k = (kg / 10.0).clamp(0.2, 4.0).sqrt();
                f.burst(0.0, 0.06, Biquad::lowpass(fs, 600.0, 0.7), 0.5 * k, 0.1);
                let s = f.burst(0.0, 0.5, Biquad::bandpass(fs, 1_800.0, 0.6), 0.2 * k, 0.05);
                s.grains = 0.1;
                // The water flashing to steam where it lands on what burns.
                let h = f.burst(
                    0.05,
                    1.8,
                    Biquad::highpass(fs, 2_500.0, 0.7),
                    0.07 * k,
                    0.08,
                );
                h.glide = Some((2_500.0, 4_500.0, 0.7));
                rec.take(&mut f, "water", 0.0, 0.15 * k, 9.0, 1.0);
                rec.take(&mut f, "water_long", 0.1, 0.05 * k, 1.8, 1.0);
                f.last(2.0);
            }
            Aftermath::Freeze { radius } => {
                // Cracks running out over the water, the sheet singing as it settles.
                let n = (radius * 3.0).clamp(5.0, 16.0) as usize;
                for i in 0..n {
                    let at = 1.2 * (i as f32 / n as f32) + rng.range(0.0, 0.08);
                    let b = f.burst(
                        at,
                        0.03,
                        Biquad::bandpass(fs, rng.range(2_200.0, 4_800.0), 0.8),
                        rng.range(0.15, 0.35),
                        0.05,
                    );
                    b.grains = 0.4;
                }
                sing(&mut f, 0.55, rng.range(2_400.0, 3_200.0), 0.5);
                sing(&mut f, 1.1, rng.range(1_800.0, 2_600.0), 0.35);
                groan(&mut f, 0.2, 1.2, 0.35);
                for at in [0.0, 0.4, 0.9] {
                    rec.take(&mut f, "frost", at, 0.06, 9.0, 1.2);
                }
                f.last(2.0);
            }
            Aftermath::Thaw { .. } => {
                groan(&mut f, 0.0, 1.4, 0.45);
                for _ in 0..4 {
                    let at = rng.range(0.1, 1.2);
                    let b = f.burst(at, 0.04, Biquad::bandpass(fs, 1_800.0, 0.7), 0.25, 0.05);
                    b.grains = 0.3;
                }
                let s = f.burst(0.3, 1.2, Biquad::bandpass(fs, 1_200.0, 0.6), 0.1, 0.4);
                s.grains = 0.2;
                rec.take(&mut f, "frost", 0.2, 0.06, 9.0, 0.8);
                f.last(1.8);
            }
            Aftermath::Grow { secs } => {
                let d = secs.clamp(0.8, 2.5);
                for _ in 0..5 {
                    let at = rng.range(0.0, d * 0.8);
                    f.squeal(
                        at,
                        rng.range(15.0, 40.0) as u32,
                        rng.range(25.0, 60.0),
                        0.03,
                        modes(
                            fs,
                            rng.range(280.0, 700.0),
                            &[(1.0, 0.05, 1.0), (2.3, 0.04, 0.5)],
                        ),
                    );
                }
                let r = f.burst(0.0, d, Biquad::bandpass(fs, 3_500.0, 0.6), 0.14, 0.7);
                r.grains = 0.25;
                f.whoosh(0.0, d, 400.0, 2_000.0, 0.05);
                f.last(d + 0.4);
            }
            Aftermath::Wither { secs } => {
                let d = secs.clamp(0.8, 2.5);
                let c = f.burst(0.0, d, Biquad::bandpass(fs, 3_000.0, 0.7), 0.16, 0.3);
                c.grains = 0.5;
                f.whoosh(0.0, d, 3_000.0, 500.0, 0.07);
                f.squeal(
                    0.2,
                    30,
                    18.0,
                    0.03,
                    modes(fs, 220.0, &[(1.0, 0.04, 1.0), (2.7, 0.03, 0.4)]),
                );
                f.last(d + 0.3);
            }
            Aftermath::Fear | Aftermath::Dread => {
                f.burst(0.0, 1.2, Biquad::lowpass(fs, 120.0, 0.7), 0.5, 0.8);
                f.whoosh(0.0, 0.8, 300.0, 1_500.0, 0.06);
                rec.take(&mut f, "shadow", 0.05, 0.08, 1.4, 1.0);
                f.last(1.6);
            }
            Aftermath::Calm => {
                let hz = rng.range(600.0, 720.0);
                let ring = [(1.0, 2.0, 1.0), (2.0, 1.5, 0.5), (3.0, 1.0, 0.25)];
                f.strike(0.0, 0.001, 0.12, modes(fs, hz, &ring));
                f.strike(0.15, 0.001, 0.08, modes(fs, hz * 1.5, &ring));
                f.burst(0.0, 1.5, Biquad::bandpass(fs, 6_000.0, 1.0), 0.02, 0.5);
                f.last(2.5);
            }
            Aftermath::Command => {
                let hz = rng.range(100.0, 120.0);
                let ring = [(1.0, 1.6, 1.0), (2.0, 1.0, 0.4)];
                f.strike(0.0, 0.01, 0.3, modes(fs, hz, &ring));
                f.strike(0.0, 0.01, 0.22, modes(fs, hz * 1.5, &ring));
                f.whoosh(0.0, 0.6, 2_000.0, 300.0, 0.08);
                f.last(2.0);
            }
            Aftermath::Frenzy => {
                // A growl: pulses into a low throat, a rumble shaking under it.
                f.squeal(
                    0.0,
                    40,
                    38.0,
                    0.08,
                    modes(
                        fs,
                        95.0,
                        &[(1.0, 0.08, 1.0), (2.0, 0.06, 0.6), (3.1, 0.05, 0.4)],
                    ),
                );
                let r = f.burst(0.0, 0.9, Biquad::lowpass(fs, 400.0, 0.7), 0.25, 0.3);
                r.wobble = 8.0;
                rec.take(&mut f, "shadow", 0.0, 0.06, 1.0, 0.7);
                f.last(1.3);
            }
            Aftermath::Frozen => {
                // Frost closing round: cracks quickening and growing, a tinkle as it sets.
                for i in 0..10 {
                    let u = i as f32 / 10.0;
                    let b = f.burst(
                        0.5 * u.sqrt(),
                        0.025,
                        Biquad::bandpass(fs, rng.range(2_500.0, 5_000.0), 0.8),
                        0.08 + 0.25 * u,
                        0.05,
                    );
                    b.grains = 0.4;
                }
                for _ in 0..6 {
                    let at = rng.range(0.45, 0.8);
                    let hz = rng.range(3_000.0, 8_000.0);
                    f.strike(
                        at,
                        0.0002,
                        rng.range(0.02, 0.05),
                        modes(fs, hz, &[(1.0, 0.25, 1.0), (2.37, 0.1, 0.4)]),
                    );
                }
                f.burst(0.0, 0.6, Biquad::highpass(fs, 4_500.0, 0.7), 0.04, 0.6);
                rec.take(&mut f, "frost", 0.3, 0.07, 0.8, 1.2);
                f.last(1.0);
            }
            Aftermath::Shatter | Aftermath::DiedFrozen => {
                impact(&mut f, Family::Frost, 1.0, &mut rng, 1.0);
                rec.take(&mut f, "frost", 0.0, 0.15, 9.0, 1.0);
            }
            Aftermath::Chill => {
                f.burst(0.0, 0.25, Biquad::highpass(fs, 5_000.0, 0.7), 0.05, 0.3);
                for _ in 0..3 {
                    let at = rng.range(0.0, 0.2);
                    let hz = rng.range(4_000.0, 8_000.0);
                    f.strike(at, 0.0002, 0.02, modes(fs, hz, &[(1.0, 0.2, 1.0)]));
                }
                f.last(0.4);
            }
            Aftermath::Shock => {
                let b = f.burst(0.0, 0.09, Biquad::bandpass(fs, 4_000.0, 0.8), 0.45, 0.05);
                b.glide = Some((6_000.0, 1_500.0, 0.8));
                b.grains = 0.2;
                f.burst(0.0, 0.006, Biquad::highpass(fs, 800.0, 0.7), 0.6, 0.05);
                rec.take(&mut f, "storm", 0.0, 0.08, 0.4, 1.0);
                f.last(0.5);
            }
            Aftermath::Root => {
                impact(&mut f, Family::Stone, 1.0, &mut rng, 0.4);
                let g = f.burst(0.0, 0.6, Biquad::bandpass(fs, 900.0, 0.6), 0.15, 0.4);
                g.grains = 0.15;
                rec.take(&mut f, "stone_long", 0.0, 0.08, 0.8, 1.0);
            }
            Aftermath::Unroot => {
                impact(&mut f, Family::Stone, 1.2, &mut rng, 0.3);
                rec.take(&mut f, "stone", 0.0, 0.06, 0.8, 1.1);
            }
            Aftermath::WardBreak => {
                // Glass-like: a crack and shards, the ward's ring falling away.
                impact(&mut f, Family::Frost, 0.8, &mut rng, 0.6);
                let b = f.burst(0.0, 0.5, Biquad::bandpass(fs, 1_200.0, 6.0), 0.4, 0.05);
                b.glide = Some((1_200.0, 300.0, 6.0));
                f.whoosh(0.0, 0.6, 3_000.0, 300.0, 0.1);
                rec.take(&mut f, "light", 0.0, 0.06, 0.8, 0.7);
            }
            Aftermath::VeilOn | Aftermath::VeilOff => {
                let on = self == Aftermath::VeilOn;
                let (a, b) = if on {
                    (2_500.0, 500.0)
                } else {
                    (500.0, 2_500.0)
                };
                f.whoosh(0.0, 0.7, a, b, 0.12);
                for i in 0..6 {
                    let u = i as f32 / 5.0;
                    let k = if on { 1.0 - u } else { u };
                    f.strike(
                        0.08 * i as f32,
                        0.0003,
                        0.025,
                        modes(fs, 1_500.0 + 4_000.0 * k, &[(1.0, 0.3, 1.0)]),
                    );
                }
                f.last(0.9);
            }
            Aftermath::DiedBurning => {
                whoomp(&mut f, 0.8);
                let c = f.burst(0.2, 2.0, Biquad::bandpass(fs, 2_200.0, 0.6), 0.1, 0.1);
                c.grains = 0.1;
                rec.take(&mut f, "fire_long", 0.1, 0.06, 2.0, 0.9);
                f.last(2.4);
            }
            Aftermath::DiedMagic => {
                impact(&mut f, Family::Shadow, 1.0, &mut rng, 0.5);
                f.whoosh(0.1, 1.2, 1_500.0, 250.0, 0.08);
                rec.take(&mut f, "shadow", 0.1, 0.07, 1.5, 0.85);
                f.last(1.8);
            }
            Aftermath::Fell => {
                // A recorded body falling on the ground, else knees and then the rest.
                match crate::combat::take(fs, "fall", 0.035, 1.4, rec.recordings, wait, &mut rng) {
                    Some(t) => f.take(0.0, t),
                    None => return crate::merry::fall(fs, seed),
                }
                f.last(1.4);
            }
        }
        f
    }
}

/// Fire catching: the whoomp of air, a rush, flames crackling out.
fn whoomp(f: &mut Foley, k: f32) {
    let fs = f.fs;
    let low = k.powf(-0.3);
    f.burst(
        0.0,
        0.4,
        Biquad::lowpass(fs, 400.0 * low, 0.7),
        0.8 * k,
        0.2,
    );
    f.whoosh(0.0, 0.5, 200.0, 1_200.0, 0.15 * k);
    let c = f.burst(0.1, 1.2, Biquad::bandpass(fs, 2_500.0, 0.6), 0.08 * k, 0.05);
    c.grains = 0.08;
    f.last(1.4);
}

/// The falling "pew" of a sheet of ice: high frequencies run ahead of low ones through it.
fn sing(f: &mut Foley, at: f32, hz: f32, amp: f32) {
    let fs = f.fs;
    let b = f.burst(at, 0.4, Biquad::bandpass(fs, hz, 14.0), amp, 0.02);
    b.glide = Some((hz, hz * 0.11, 14.0));
}

/// A low groan through ice or timber.
fn groan(f: &mut Foley, at: f32, len: f32, amp: f32) {
    let fs = f.fs;
    let g = f.burst(at, len, Biquad::lowpass(fs, 120.0, 0.7), amp, 0.4);
    g.wobble = 1.5;
}

/// Recorded pieces from `spells.json`.
struct Rec<'a> {
    recordings: &'a mut Recordings,
    wait: bool,
    rng: Noise,
}

impl Rec<'_> {
    /// A recorded piece of `kind` at `at` s, at `rms`, at most `max_s` long, about `pitch`.
    fn take(&mut self, f: &mut Foley, kind: &str, at: f32, rms: f32, max_s: f32, pitch: f32) {
        let all = cuts(kind);
        if all.is_empty() {
            return;
        }
        for (file, _) in &all {
            self.recordings.get(&file.path());
        }
        let (file, mut cut) = all[self.rng.next_u32() as usize % all.len()];
        let rec = if self.wait {
            self.recordings.wait(&file.path(), 5.0)
        } else {
            self.recordings.loaded(&file.path())
        };
        let Some(rec) = rec else { return };
        cut.end = cut.end.min(cut.start + max_s);
        let pitch = pitch * self.rng.range(0.94, 1.06);
        let rms = rms * self.rng.range(0.85, 1.1);
        if let Some(take) = TakeSound::filtered(
            f.fs,
            &rec,
            cut,
            pitch,
            rms / cut.rms.max(1e-5),
            file.highpass_hz,
        ) {
            f.take(at, take);
            f.synth = 0.6;
        }
    }
}

/// The moments a body's statuses changing makes, from `was` to `now`.
pub fn status_moments(was: &Statuses, now: &Statuses) -> Vec<Aftermath> {
    let mut out = Vec::new();
    if was.burning <= 0.0 && now.burning > 0.0 {
        out.push(Aftermath::Burn);
    }
    if !was.frozen && now.frozen {
        out.push(Aftermath::Frozen);
    } else if was.frozen && !now.frozen {
        out.push(Aftermath::Shatter);
    } else if now.chill > was.chill && !now.frozen {
        out.push(Aftermath::Chill);
    }
    if !was.shocked && now.shocked {
        out.push(Aftermath::Shock);
    }
    if !was.rooted && now.rooted {
        out.push(Aftermath::Root);
    } else if was.rooted && !now.rooted {
        out.push(Aftermath::Unroot);
    }
    if !was.staggered && now.staggered {
        out.push(Aftermath::WardBreak);
    }
    if was.veil < 0.5 && now.veil >= 0.5 {
        out.push(Aftermath::VeilOn);
    } else if was.veil >= 0.5 && now.veil < 0.5 {
        out.push(Aftermath::VeilOff);
    }
    if was.dread <= 0.0 && now.dread > 0.0 {
        out.push(Aftermath::Dread);
    }
    out
}

#[derive(Default)]
pub(crate) struct AftermathState {
    seen: HashMap<Entity, Statuses>,
    /// Moments just heard: where, when, which.
    recent: Vec<(DVec3, f64, &'static str)>,
}

/// Every moment a spell leaves behind near the listener, heard where it happens.
#[allow(clippy::too_many_arguments)]
pub(crate) fn aftermath_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    bodies: Query<(Entity, &Statuses, &GlobalTransform)>,
    places: Query<&GlobalTransform>,
    mut ignites: MessageReader<IgniteRequest>,
    mut douses: MessageReader<Douse>,
    mut freezes: MessageReader<FreezeRequest>,
    mut growth: MessageReader<GrowthPulse>,
    mut minds: MessageReader<MindEffect>,
    mut deaths: MessageReader<Died>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
    mut state: Local<AftermathState>,
) {
    let enabled = audio.is_running() && settings.aftermath;
    let listener = audio.listener_position();
    let mut heard: Vec<(DVec3, Aftermath)> = Vec::new();
    for r in ignites.read() {
        heard.push((r.position, Aftermath::Ignite { radius: r.radius }));
    }
    for d in douses.read() {
        heard.push((d.at, Aftermath::Douse { kg: d.water_kg }));
    }
    for r in freezes.read() {
        let m = if r.secs >= 0.0 {
            Aftermath::Freeze { radius: r.radius_m }
        } else {
            Aftermath::Thaw { radius: r.radius_m }
        };
        heard.push((r.center, m));
    }
    for g in growth.read() {
        let m = if g.amount >= 0.0 {
            Aftermath::Grow { secs: g.secs }
        } else {
            Aftermath::Wither { secs: g.secs }
        };
        heard.push((g.center, m));
    }
    for m in minds.read() {
        let what = match m.kind {
            MindKind::Fear => Aftermath::Fear,
            MindKind::Calm | MindKind::Sleep => Aftermath::Calm,
            MindKind::Command { .. } => Aftermath::Command,
            MindKind::Frenzy => Aftermath::Frenzy,
            // Heard as the body's veil fading (its status).
            MindKind::Veil => continue,
        };
        if let Ok(t) = places.get(m.target) {
            heard.push((t.translation(), what));
        }
    }
    for d in deaths.read() {
        let what = match d.cause {
            DamageKind::Fire => Aftermath::DiedBurning,
            DamageKind::Cold => Aftermath::DiedFrozen,
            DamageKind::Magic => Aftermath::DiedMagic,
            _ => Aftermath::Fell,
        };
        heard.push((d.point, what));
    }
    // Bodies' statuses changing; a body first seen is silent.
    let mut alive: std::collections::HashSet<Entity> = Default::default();
    for (e, st, t) in &bodies {
        let at = t.translation();
        if at.distance(listener) > STATUS_RANGE_M {
            continue;
        }
        alive.insert(e);
        if let Some(was) = state.seen.insert(e, *st) {
            for m in status_moments(&was, st) {
                heard.push((at, m));
            }
        }
    }
    state.seen.retain(|e, _| alive.contains(e));
    if !enabled {
        return;
    }
    let now = time.elapsed_secs_f64();
    state.recent.retain(|r| now - r.1 < SAME_SECS);
    let fs = audio.sample_rate();
    for (at, what) in heard {
        let reach = what.reach_m();
        if at.distance(listener) > reach as f64 {
            continue;
        }
        let name = what.name();
        if state
            .recent
            .iter()
            .any(|r| r.2 == name && r.0.distance(at) < SAME_SPOT_M)
        {
            continue;
        }
        state.recent.push((at, now, name));
        let sound = what.sound(fs, audio.next_seed(), &mut recordings, audio.is_offline());
        let id = audio.play(sound, PlayOptions::at(at).range(2.0, reach).reverb(0.4));
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: format!("aftermath.{name}"),
                loudness: 0.6,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    fn rms(what: Aftermath) -> (f32, f32) {
        let mut rec = Recordings::default();
        let mut s = what.sound(FS, 7, &mut rec, false);
        let mut out = vec![0.0; (4.0 * FS) as usize];
        let n = s.fill(&mut out);
        out.truncate(n);
        let r = (out.iter().map(|v| v * v).sum::<f32>() / n.max(1) as f32).sqrt();
        (r, n as f32 / FS)
    }

    #[test]
    fn every_moment_is_heard_and_ends() {
        let all = [
            Aftermath::Ignite { radius: 1.0 },
            Aftermath::Douse { kg: 10.0 },
            Aftermath::Freeze { radius: 4.0 },
            Aftermath::Thaw { radius: 4.0 },
            Aftermath::Grow { secs: 2.0 },
            Aftermath::Wither { secs: 2.0 },
            Aftermath::Fear,
            Aftermath::Calm,
            Aftermath::Command,
            Aftermath::Frenzy,
            Aftermath::Burn,
            Aftermath::Frozen,
            Aftermath::Shatter,
            Aftermath::Chill,
            Aftermath::Shock,
            Aftermath::Root,
            Aftermath::Unroot,
            Aftermath::WardBreak,
            Aftermath::VeilOn,
            Aftermath::VeilOff,
            Aftermath::Dread,
            Aftermath::DiedBurning,
            Aftermath::DiedFrozen,
            Aftermath::DiedMagic,
            Aftermath::Fell,
        ];
        for what in all {
            let (r, secs) = rms(what);
            assert!(r > 1e-4, "{what:?} silent ({r})");
            assert!(r < 0.5, "{what:?} too loud ({r})");
            assert!(secs > 0.2 && secs < 3.5, "{what:?} lasts {secs} s");
        }
    }

    #[test]
    fn statuses_changing_make_their_moments() {
        let calm = Statuses::default();
        let frozen = Statuses {
            frozen: true,
            ..calm
        };
        assert_eq!(status_moments(&calm, &frozen), vec![Aftermath::Frozen]);
        assert_eq!(status_moments(&frozen, &calm), vec![Aftermath::Shatter]);
        let burning = Statuses {
            burning: 0.4,
            ..calm
        };
        assert_eq!(status_moments(&calm, &burning), vec![Aftermath::Burn]);
        // Still burning, a little more: nothing new.
        let more = Statuses {
            burning: 0.6,
            ..calm
        };
        assert!(status_moments(&burning, &more).is_empty());
        let veiled = Statuses { veil: 0.9, ..calm };
        assert_eq!(status_moments(&calm, &veiled), vec![Aftermath::VeilOn]);
        assert_eq!(status_moments(&veiled, &calm), vec![Aftermath::VeilOff]);
        let chilled = Statuses { chill: 2, ..calm };
        assert_eq!(status_moments(&calm, &chilled), vec![Aftermath::Chill]);
    }
}
