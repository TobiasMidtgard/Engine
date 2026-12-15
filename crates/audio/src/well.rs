//! Fetching water, heard (NPC AI's `fetch.rs`): the bucket let down the well and wound up
//! again, a bucket dipped at the water's edge, the pails sloshing on the way home and set down
//! at the door.
//!
//! * **Drawing** (trigger `wind`, then param `draw` for NPC AI's 13 s). The pawl knocked off
//!   and the bucket let fall: the windlass spinning faster and faster as the rope runs out,
//!   the bucket glancing off the shaft wall, and far down the splash, booming up the shaft,
//!   and the bucket filling with glugs. Then the crank taken up: a creak of the axle in its
//!   bearings and the pawl's clicks each turn, the rope straining, water dripping back down
//!   the shaft from the rising bucket. The bucket knocks on the lip and is poured into the
//!   pail, the note rising as it fills. Everything below the lip is heard through the shaft:
//!   a stone tube that rings and booms.
//! * **Dipping** (param `dip`, 6 s at the water's edge): the bucket laid on the water, glugging
//!   full, lifted out streaming and dripping, set on the bank.
//! * **Carrying** (param `carry_water`): the water slapping in the pails with each stride, the
//!   handles creaking now and then.
//! * **Home** (trigger `set_down_pails`): one pail and the other set down on the step.
//!
//! As the wells of Kingdom Come: Deliverance and The Witcher 3's villages: the well is a place
//! that sounds like one, deep and stony, morning and evening.

use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::GroundContact;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Bubble, Noise, OnePole};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// A bucket drawn heard within this, m.
pub const DRAW_M: f64 = 40.0;
/// A bucket dipped heard within this, m.
pub const DIP_M: f64 = 25.0;
/// Pails carried (and set down) heard within this, m.
pub const CARRY_M: f64 = 18.0;
/// At most this many carriers heard at once (the nearest).
pub const MOST_CARRIERS: usize = 4;
/// A slosh each stride, m (when no footfalls come for the carrier).
const STRIDE_M: f64 = 0.75;
/// The one drawing stands this far from the well's middle (NPC AI's `DRAW_M`), m.
const LIP_M: f64 = 0.95;
/// A draw let go only when it is stopped this early, s (after, it is being poured).
const POURING_S: f64 = 11.4;

/// Recorded takes: `well_windlass` (winding up), `well_splash` (the bucket hitting the water
/// down the well), `bucket_fill`, `water_pour`, `bucket_slosh`, `bucket_down`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/well.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/well.json: {e}");
                Vec::new()
            })
    })
}

// --------------------------------------------------------------------------- the sound

/// The shaft: a stone tube a metre across and some metres deep. Two short combs (the walls'
/// flutter and the tube's boom) and a darkening.
struct Shaft {
    combs: [(Vec<f32>, usize, f32, OnePole); 2],
    tone: Biquad,
}

impl Shaft {
    fn new(fs: f32) -> Self {
        let comb = |secs: f32, fb: f32, fc: f32| {
            (vec![0.0; (secs * fs) as usize], 0, fb, OnePole::new(fs, fc))
        };
        Self {
            combs: [comb(0.0071, 0.62, 2_400.0), comb(0.0193, 0.55, 1_200.0)],
            tone: Biquad::lowpass(fs, 2_600.0, 0.7),
        }
    }

    fn process(&mut self, x: f32) -> f32 {
        let mut wet = 0.0;
        for (buf, k, fb, lp) in &mut self.combs {
            let d = buf[*k];
            buf[*k] = x + lp.process(d) * *fb;
            *k = (*k + 1) % buf.len();
            wet += d;
        }
        self.tone.process(0.55 * x + 0.6 * wet)
    }
}

/// Water sounds laid out ahead: at the lip (`top`) and down the shaft (`deep`), with bubbles
/// (glugs, drips) for each. Fades off quickly on `stop`.
pub struct WaterSound {
    top: Foley,
    deep: Foley,
    /// Bubbles to come: when (sample), the bubble, in the shaft.
    drops: Vec<(u32, Bubble, bool)>,
    next: usize,
    live: Vec<(Bubble, bool)>,
    shaft: Shaft,
    t: u32,
    len: u32,
    a: Vec<f32>,
    b: Vec<f32>,
    fade: Option<f32>,
    fs: f32,
}

impl WaterSound {
    fn new(top: Foley, deep: Foley, mut drops: Vec<(u32, Bubble, bool)>) -> Self {
        let fs = top.fs;
        drops.sort_by_key(|d| d.0);
        let ends = drops.last().map_or(0, |d| d.0 + (0.4 * fs) as u32);
        let len = top.len.max(deep.len).max(ends);
        Self {
            top,
            deep,
            drops,
            next: 0,
            live: Vec::new(),
            shaft: Shaft::new(fs),
            t: 0,
            len,
            a: Vec::new(),
            b: Vec::new(),
            fade: None,
            fs,
        }
    }
}

impl Sound for WaterSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let n = out.len().min(self.len.saturating_sub(self.t) as usize);
        self.a.clear();
        self.a.resize(n, 0.0);
        self.b.clear();
        self.b.resize(n, 0.0);
        self.top.fill(&mut self.a);
        self.deep.fill(&mut self.b);
        #[allow(clippy::needless_range_loop)]
        for k in 0..n {
            let t = self.t + k as u32;
            while self.next < self.drops.len() && self.drops[self.next].0 <= t {
                let (_, b, deep) = self.drops[self.next];
                self.live.push((b, deep));
                self.next += 1;
            }
            for (b, deep) in &mut self.live {
                let y = b.process();
                if *deep {
                    self.b[k] += y;
                } else {
                    self.a[k] += y;
                }
            }
            if k % 64 == 0 {
                self.live.retain(|(b, _)| !b.done());
            }
            out[k] = self.a[k] + self.shaft.process(self.b[k]);
        }
        self.t += n as u32;
        if let Some(g) = &mut self.fade {
            let step = 1.0 / (0.5 * self.fs);
            for (k, o) in out[..n].iter_mut().enumerate() {
                *o *= *g;
                *g -= step;
                if *g <= 0.0 {
                    return k;
                }
            }
        }
        n
    }

    fn set_param(&mut self, name: &str, value: f32) {
        if name == "stop" && value > 0.5 && self.fade.is_none() {
            self.fade = Some(1.0);
        }
    }
}

/// What goes into one [`WaterSound`].
struct Lay<'r> {
    top: Foley,
    deep: Foley,
    drops: Vec<(u32, Bubble, bool)>,
    rec: Rec<'r>,
    rng: Noise,
}

impl<'r> Lay<'r> {
    fn new(fs: f32, seed: u64, recordings: &'r mut Recordings, wait: bool) -> Self {
        Self {
            top: Foley::new(fs, Noise::new(seed ^ 0x5745_4c4c)),
            deep: Foley::new(fs, Noise::new(seed ^ 0x4445_4550)),
            drops: Vec::new(),
            rec: Rec {
                recordings,
                wait,
                rng: Noise::new(seed ^ 0x5041_494c),
            },
            rng: Noise::new(seed | 1),
        }
    }

    fn fs(&self) -> f32 {
        self.top.fs
    }

    fn bubble(&mut self, at: f32, radius_mm: f32, amp: f32, rise: f32, deep: bool) {
        let fs = self.fs();
        let b = Bubble::new(fs, radius_mm * 1e-3, amp, rise, 0.0);
        self.drops.push(((at.max(0.0) * fs) as u32, b, deep));
    }

    /// `n` glugs of a bucket filling over `len` s from `at`: big bubbles, the air coming out,
    /// coming slower and higher as it fills.
    fn glugs(&mut self, at: f32, len: f32, n: usize, loud: f32, deep: bool) {
        for k in 0..n {
            let x = k as f32 / n as f32;
            let t = at + len * x.powf(1.3) + self.rng.range(0.0, 0.05);
            let r = self.rng.range(7.0, 14.0) * (1.0 - 0.35 * x);
            let a = loud * self.rng.range(0.05, 0.1) * (1.0 - 0.5 * x);
            self.bubble(t, r, a, 0.3, deep);
        }
    }

    /// Water thrown hard into water (a bucket landing, a pour starting): the body, the spray,
    /// a cloud of bubbles.
    fn splash(&mut self, at: f32, loud: f32, deep: bool) {
        let fs = self.fs();
        let f = if deep { &mut self.deep } else { &mut self.top };
        f.burst(at, 0.12, Biquad::lowpass(fs, 110.0, 0.8), 0.5 * loud, 0.02);
        f.burst(at, 0.3, Biquad::lowpass(fs, 1_300.0, 0.7), 0.3 * loud, 0.02);
        let s = f.burst(
            at + 0.01,
            0.4,
            Biquad::bandpass(fs, 3_200.0, 0.8),
            0.12 * loud,
            0.04,
        );
        s.grains = 0.5;
        for _ in 0..22 {
            let t = at + self.rng.range(0.0, 0.45);
            let r = self.rng.range(2.5, 11.0);
            let a = loud * self.rng.range(0.02, 0.07);
            self.bubble(t, r, a, 0.15, deep);
        }
    }

    /// A wooden bucket knocked (on the lip, on the wall, set down): `hz` its body's note.
    fn knock(&mut self, at: f32, hz: f32, force: f32, deep: bool) {
        let fs = self.fs();
        let f = if deep { &mut self.deep } else { &mut self.top };
        f.strike(
            at,
            0.0015,
            force,
            modes(
                fs,
                hz,
                &[(1.0, 0.08, 1.0), (2.45, 0.05, 0.5), (4.1, 0.03, 0.3)],
            ),
        );
        f.burst(at, 0.06, Biquad::lowpass(fs, 260.0, 0.8), 0.3 * force, 0.05);
    }

    /// Water rocking in a carried pail: a slap and a few bubbles.
    fn slosh(&mut self, at: f32, loud: f32) {
        let fs = self.fs();
        if self
            .rec
            .take(&mut self.top, "bucket_slosh", at, 0.02 * loud, 0.6)
        {
            return;
        }
        let len = self.rng.range(0.2, 0.32);
        let s = self.top.burst(
            at,
            len,
            Biquad::lowpass(fs, self.rng.range(700.0, 1_100.0), 0.9),
            0.09 * loud,
            0.35,
        );
        s.grains = 0.15;
        let s = self.top.burst(
            at + 0.03,
            len * 0.8,
            Biquad::bandpass(fs, 2_200.0, 1.0),
            0.025 * loud,
            0.3,
        );
        s.grains = 0.4;
        for _ in 0..3 {
            let t = at + self.rng.range(0.02, len);
            let r = self.rng.range(4.0, 9.0);
            let a = loud * self.rng.range(0.015, 0.035);
            self.bubble(t, r, a, 0.2, false);
        }
    }

    /// An iron bail creaking in its ears.
    fn handle(&mut self, at: f32, loud: f32) {
        let fs = self.fs();
        let hz = self.rng.range(1_100.0, 1_600.0);
        let count = self.rng.range(5.0, 11.0) as u32;
        self.top.squeal(
            at,
            count,
            self.rng.range(90.0, 150.0),
            0.012 * loud,
            modes(fs, hz, &[(1.0, 0.04, 1.0), (2.76, 0.025, 0.4)]),
        );
    }

    fn done(mut self, secs: f32) -> WaterSound {
        self.top.last(secs);
        self.deep.last(secs);
        WaterSound::new(self.top, self.deep, self.drops)
    }
}

/// A bucket drawn from the well, timed to NPC AI's 13 s at the windlass.
pub(crate) fn draw_sound(
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> WaterSound {
    let mut l = Lay::new(fs, seed, recordings, wait);
    // The pawl knocked off the ratchet.
    l.top.strike(
        0.0,
        0.0005,
        0.35,
        modes(fs, 1_900.0, &[(1.0, 0.04, 1.0), (2.3, 0.025, 0.4)]),
    );
    // The bucket let fall: the windlass spinning up as the rope pays out, each turn of the drum
    // a knock, the rope hissing over it faster.
    let (fall, splash) = (0.15f32, 2.6f32);
    let mut at = fall;
    let mut turn = 0.32;
    while at < splash - 0.05 {
        let hz = l.rng.range(190.0, 230.0);
        l.top.strike(
            at,
            0.002,
            0.14,
            modes(
                fs,
                hz,
                &[(1.0, 0.06, 1.0), (2.4, 0.04, 0.5), (4.1, 0.02, 0.3)],
            ),
        );
        at += turn;
        turn = (turn * 0.84).max(0.075);
    }
    let s = l.top.burst(
        fall,
        splash - fall,
        Biquad::bandpass(fs, 1_800.0, 1.2),
        0.025,
        0.8,
    );
    s.grains = 0.4;
    s.glide = Some((1_300.0, 3_200.0, 1.2));
    let s = l.top.burst(
        fall,
        splash - fall,
        Biquad::lowpass(fs, 160.0, 0.8),
        0.03,
        0.9,
    );
    s.wobble = 9.0;
    // Glancing off the shaft wall on the way down.
    let glance = l.rng.range(1.1, 1.6);
    l.knock(glance, 330.0, 0.35, true);
    // Far down: the splash, and the bucket filling.
    if !l.rec.take(&mut l.deep, "well_splash", splash, 0.08, 1.2) {
        l.splash(splash, 1.8, true);
    }
    if !l
        .rec
        .take(&mut l.deep, "bucket_fill", splash + 0.25, 0.05, 1.8)
    {
        l.glugs(splash + 0.25, 1.6, 14, 1.0, true);
    }
    // Wound up: a turn of the crank every second or so.
    let (wind, top) = (4.5f32, 11.0f32);
    l.top.strike(
        wind - 0.15,
        0.0005,
        0.3,
        modes(fs, 2_100.0, &[(1.0, 0.04, 1.0), (2.3, 0.025, 0.4)]),
    );
    let recorded = l
        .rec
        .take(&mut l.top, "well_windlass", wind, 0.05, top - wind);
    // The drum turning under the load, the whole way up.
    let s = l.top.burst(
        wind,
        top - wind,
        Biquad::lowpass(fs, 220.0, 0.8),
        0.025,
        0.1,
    );
    s.wobble = 3.0;
    let mut at = wind;
    while at < top - 0.3 {
        let turn = l.rng.range(0.95, 1.15);
        if !recorded {
            // The axle in its bearing: a slow stick-slip, worst at the top of the turn.
            let rate = l.rng.range(35.0, 60.0);
            let len = l.rng.range(0.3, 0.45);
            let hz = l.rng.range(300.0, 420.0);
            l.top.squeal(
                at + turn * 0.35,
                (len * rate) as u32,
                rate,
                0.08,
                modes(
                    fs,
                    hz,
                    &[(1.0, 0.05, 1.0), (2.3, 0.03, 0.5), (3.7, 0.02, 0.3)],
                ),
            );
            // The pawl over the ratchet's teeth.
            for k in 0..2 {
                let hz = l.rng.range(1_800.0, 2_300.0);
                l.top.strike(
                    at + turn * (0.2 + 0.5 * k as f32),
                    0.0004,
                    0.25,
                    modes(fs, hz, &[(1.0, 0.03, 1.0), (2.3, 0.02, 0.4)]),
                );
            }
            // The rope coming up taut over the drum.
            let s = l
                .top
                .burst(at, turn * 1.1, Biquad::bandpass(fs, 900.0, 1.4), 0.03, 0.5);
            s.grains = 0.6;
        }
        at += turn;
    }
    // Water spilling back down the shaft from the rising bucket: many drips at first, fewer.
    let mut at = wind + 0.2;
    while at < top {
        let x = (at - wind) / (top - wind);
        let r = l.rng.range(1.4, 3.2);
        let a = l.rng.range(0.025, 0.05) * (1.0 - 0.5 * x);
        l.bubble(at, r, a, 0.25, true);
        at += l.rng.exp_interval(7.0 - 5.0 * x).max(0.03);
    }
    // At the lip: the bucket knocks on the stone, swung over and poured into the pail, the
    // note of the pail rising as it fills.
    l.knock(top + 0.05, 240.0, 0.8, false);
    l.slosh(top + 0.1, 1.0);
    let pour = top + 0.6;
    // Swung over the lip, still dripping back down the well.
    let mut at = top + 0.15;
    while at < pour {
        let r = l.rng.range(1.6, 3.0);
        let a = l.rng.range(0.03, 0.05);
        l.bubble(at, r, a, 0.25, true);
        at += l.rng.range(0.05, 0.1);
    }
    if !(l.rec.take(&mut l.top, "water_pour", pour, 0.07, 1.2)
        || l.rec.take(&mut l.top, "pour", pour, 0.05, 1.2))
    {
        let s = l
            .top
            .burst(pour, 1.1, Biquad::bandpass(fs, 700.0, 2.0), 0.12, 0.08);
        s.grains = 0.2;
        s.glide = Some((600.0, 1_500.0, 2.0));
        let s = l
            .top
            .burst(pour, 1.0, Biquad::bandpass(fs, 3_000.0, 0.9), 0.04, 0.1);
        s.grains = 0.35;
        for k in 0..30 {
            let t = pour + 1.05 * k as f32 / 30.0 + l.rng.range(0.0, 0.03);
            let r = l.rng.range(2.0, 5.5);
            let a = l.rng.range(0.012, 0.03);
            l.bubble(t, r, a, 0.3, false);
        }
    }
    // The last of it off the bucket's rim into the pail.
    for k in 0..5 {
        let at = pour + 1.1 + 0.09 * k as f32 + l.rng.range(0.0, 0.04);
        let r = l.rng.range(2.0, 3.5);
        l.bubble(at, r, 0.03 - 0.004 * k as f32, 0.3, false);
    }
    l.done(13.2)
}

/// A bucket dipped at the water's edge, timed to NPC AI's 6 s.
pub(crate) fn dip_sound(fs: f32, seed: u64, recordings: &mut Recordings, wait: bool) -> WaterSound {
    let mut l = Lay::new(fs, seed, recordings, wait);
    // Laid on its side on the water, pushed under.
    let s = l
        .top
        .burst(0.25, 0.12, Biquad::lowpass(fs, 1_800.0, 0.8), 0.22, 0.05);
    s.grains = 0.2;
    if !l.rec.take(&mut l.top, "bucket_fill", 0.45, 0.05, 2.2) {
        l.glugs(0.45, 2.1, 16, 1.0, false);
    }
    // Lifted out streaming, the stream thinning to drips.
    l.top.whoosh(3.0, 0.35, 300.0, 900.0, 0.03);
    let s = l
        .top
        .burst(3.05, 0.7, Biquad::bandpass(fs, 1_700.0, 0.8), 0.09, 0.05);
    s.grains = 0.3;
    for _ in 0..14 {
        let t = 3.1 + l.rng.range(0.0, 0.6);
        let r = l.rng.range(2.5, 6.0);
        let a = l.rng.range(0.02, 0.04);
        l.bubble(t, r, a, 0.2, false);
    }
    let mut at = 3.8;
    while at < 5.3 {
        let r = l.rng.range(1.5, 3.0);
        let a = l.rng.range(0.02, 0.04);
        l.bubble(at, r, a, 0.3, false);
        at += l.rng.exp_interval(4.0).max(0.05);
    }
    // Set on the bank.
    l.knock(5.5, 170.0, 0.5, false);
    l.slosh(5.55, 0.8);
    l.done(6.3)
}

/// A bucket chain's first drawing at the well, NPC AI's 3 s (`brigade.rs`): plunged in, filled
/// in a hurry, hauled out streaming and swung round.
pub(crate) fn chain_draw_sound(
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> WaterSound {
    let mut l = Lay::new(fs, seed, recordings, wait);
    l.splash(0.2, 0.6, false);
    if !l.rec.take(&mut l.top, "bucket_fill", 0.4, 0.05, 1.4) {
        l.glugs(0.4, 1.4, 10, 1.0, false);
    }
    l.top.whoosh(1.9, 0.3, 300.0, 900.0, 0.04);
    let s = l
        .top
        .burst(1.95, 0.5, Biquad::bandpass(fs, 1_700.0, 0.8), 0.09, 0.05);
    s.grains = 0.3;
    l.handle(2.1, 1.2);
    l.slosh(2.5, 1.0);
    l.done(3.0)
}

/// A bucket taken in hand (handed on down a chain, or taken up): the bail swung up creaking,
/// and the water slapping round in a `full` one, or an empty knocking hollow on the hand.
pub(crate) fn taken_sound(
    fs: f32,
    seed: u64,
    full: bool,
    recordings: &mut Recordings,
    wait: bool,
) -> WaterSound {
    let mut l = Lay::new(fs, seed, recordings, wait);
    let hz = l.rng.range(1_700.0, 2_100.0);
    l.top.strike(
        0.0,
        0.0004,
        0.08,
        modes(fs, hz, &[(1.0, 0.12, 1.0), (2.76, 0.08, 0.4)]),
    );
    l.handle(0.02, 1.2);
    if full {
        l.slosh(0.08, 1.2);
    } else if !l.rec.take_in(
        crate::feeding::takes(),
        &mut l.top,
        "bucket_hollow",
        0.04,
        0.02,
        0.5,
    ) {
        let hz = l.rng.range(260.0, 360.0);
        l.knock(0.06, hz, 0.45, false);
    }
    l.done(0.7)
}

/// A bucket's water heaved at a fire (Animation's `bucket_throw`): swung back low with the
/// water slapping, then flung out at `release` s in a sheet that spatters down (the fire's
/// hiss is the douse's, `aftermath.rs`).
pub(crate) fn heave_sound(
    fs: f32,
    seed: u64,
    release: f32,
    recordings: &mut Recordings,
    wait: bool,
) -> WaterSound {
    let mut l = Lay::new(fs, seed, recordings, wait);
    l.slosh(0.1, 1.2);
    l.handle(0.15, 1.0);
    if !l
        .rec
        .take(&mut l.top, "water_pour", release - 0.05, 0.06, 0.7)
    {
        l.top.whoosh(release - 0.05, 0.45, 500.0, 1_600.0, 0.12);
        let s = l
            .top
            .burst(release, 0.5, Biquad::bandpass(fs, 2_400.0, 0.7), 0.1, 0.05);
        s.grains = 0.55;
    }
    // Spattering down on the ground short of the fire.
    let s = l.top.burst(
        release + 0.35,
        0.5,
        Biquad::bandpass(fs, 3_000.0, 0.8),
        0.06,
        0.05,
    );
    s.grains = 0.8;
    l.done(release + 1.0)
}

/// One stride with full pails: the water slaps in each, a handle creaks now and then.
pub(crate) fn step_sound(
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> WaterSound {
    let mut l = Lay::new(fs, seed, recordings, wait);
    l.slosh(0.0, 1.0);
    let other = l.rng.range(0.04, 0.12);
    l.slosh(other, 0.7);
    if l.rng.chance(0.35) {
        let at = l.rng.range(0.0, 0.15);
        l.handle(at, 1.0);
    }
    l.done(0.5)
}

/// The pails set down at the door, one and then the other.
pub(crate) fn set_down_sound(
    fs: f32,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> WaterSound {
    let mut l = Lay::new(fs, seed, recordings, wait);
    for (k, at) in [0.0f32, 0.38].into_iter().enumerate() {
        if !l.rec.take(&mut l.top, "bucket_down", at, 0.08, 0.6) {
            let hz = l.rng.range(150.0, 190.0);
            l.knock(at, hz, 0.7, false);
            l.slosh(at + 0.04, 0.9);
        }
        if k == 1 {
            // The bail dropped against the rim.
            let hz = l.rng.range(1_700.0, 2_100.0);
            l.top.strike(
                at + 0.15,
                0.0004,
                0.12,
                modes(
                    fs,
                    hz,
                    &[(1.0, 0.15, 1.0), (2.76, 0.1, 0.5), (5.4, 0.06, 0.3)],
                ),
            );
        }
    }
    l.done(1.2)
}

// --------------------------------------------------------------------------- the system

#[derive(Resource, Debug, Default)]
pub(crate) struct Wells {
    /// Buckets being drawn: who, the voice, since when.
    drawing: Vec<(Entity, VoiceId, f64)>,
    /// Those dipping a bucket (heard once each dip).
    dipping: Vec<Entity>,
    /// Those carrying full pails: who, where last, how far since the last slosh, when their
    /// last footfall came.
    carrying: Vec<(Entity, DVec3, f64, f64)>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn well_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    mut steps: MessageReader<GroundContact>,
    folk: Query<(Entity, &AnimationParams, &GlobalTransform)>,
    places: Query<&GlobalTransform>,
    mut state: ResMut<Wells>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let running = audio.is_running() && settings.well;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let mut play = |audio: &mut Audio,
                    sound: WaterSound,
                    at: DVec3,
                    far: f64,
                    follow: Option<Entity>,
                    name: &str,
                    loudness: f32| {
        let mut o = PlayOptions::at(at).range(1.5, far as f32 * 1.3);
        if let Some(e) = follow {
            o = o.follow(e);
        }
        let id = audio.play_boxed(Box::new(sound), o);
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(at),
                name: name.into(),
                loudness,
            });
        }
        id
    };
    // A draw broken off (the drawer called away) is let go; one poured is let finish.
    state.drawing.retain(|&(who, v, since)| {
        let on = running
            && folk
                .get(who)
                .is_ok_and(|(_, p, _)| p.get("draw") > 0.5 || now - since > POURING_S);
        if !on {
            audio.set_param(v, "stop", 1.0);
        }
        on && audio.is_playing(v)
    });
    for t in triggers.read() {
        let Ok(gt) = places.get(t.entity) else {
            continue;
        };
        let p = gt.translation();
        if !running || p.distance(ears) > CARRY_M.max(DRAW_M) {
            continue;
        }
        let seed = audio.next_seed();
        match t.name.as_str() {
            "wind" if p.distance(ears) < DRAW_M => {
                // The well is before them; the drawing heard at its lip.
                let at = p + gt.forward().as_dvec3() * LIP_M + DVec3::Y * 0.7;
                let s = draw_sound(fs, seed, &mut recordings, wait);
                let id = play(&mut audio, s, at, DRAW_M, None, "well.draw", 0.3);
                if !id.is_none() {
                    state.drawing.retain(|d| d.0 != t.entity);
                    state.drawing.push((t.entity, id, now));
                }
            }
            "set_down_pails" if p.distance(ears) < CARRY_M => {
                let s = set_down_sound(fs, seed, &mut recordings, wait);
                play(
                    &mut audio,
                    s,
                    p + DVec3::Y * 0.2,
                    CARRY_M,
                    None,
                    "well.set_down",
                    0.2,
                );
                state.carrying.retain(|c| c.0 != t.entity);
            }
            _ => {}
        }
    }
    // Dipping at the water's edge: heard once each dip.
    state
        .dipping
        .retain(|&who| folk.get(who).is_ok_and(|(_, p, _)| p.get("dip") > 0.5));
    // Carrying: the nearest few.
    let mut carriers: Vec<(f64, Entity, DVec3)> = Vec::new();
    for (who, p, gt) in &folk {
        let at = gt.translation();
        let d = at.distance(ears);
        if running && p.get("dip") > 0.5 && !state.dipping.contains(&who) {
            state.dipping.push(who);
            if d < DIP_M {
                let s = dip_sound(fs, audio.next_seed(), &mut recordings, wait);
                play(
                    &mut audio,
                    s,
                    at + DVec3::Y * 0.3,
                    DIP_M,
                    Some(who),
                    "well.dip",
                    0.2,
                );
            }
        }
        if p.get("carry_water") > 0.5 && d < CARRY_M {
            carriers.push((d, who, at));
        }
    }
    carriers.sort_by(|a, b| a.0.total_cmp(&b.0));
    carriers.truncate(MOST_CARRIERS);
    let mut carrying: Vec<(Entity, DVec3, f64, f64)> = carriers
        .iter()
        .map(|&(_, who, at)| {
            state
                .carrying
                .iter()
                .find(|c| c.0 == who)
                .copied()
                .unwrap_or((who, at, 0.0, f64::NEG_INFINITY))
        })
        .collect();
    let mut slosh = Vec::new();
    // Footfalls, where they come: a slosh on each.
    for c in steps.read() {
        let Some(who) = c.entity else { continue };
        if let Some(k) = carrying.iter_mut().find(|k| k.0 == who) {
            k.2 = 0.0;
            k.3 = now;
            slosh.push((who, c.position));
        }
    }
    // Else a slosh each stride walked.
    for (k, &(_, who, at)) in carrying.iter_mut().zip(&carriers) {
        if now - k.3 > 1.5 {
            k.2 += DVec3::new(at.x - k.1.x, 0.0, at.z - k.1.z).length();
            if k.2 >= STRIDE_M {
                k.2 = 0.0;
                slosh.push((who, at));
            }
        }
        k.1 = at;
    }
    state.carrying = carrying;
    if running {
        for (who, at) in slosh {
            let s = step_sound(fs, audio.next_seed(), &mut recordings, wait);
            play(
                &mut audio,
                s,
                at + DVec3::Y * 0.5,
                CARRY_M,
                Some(who),
                "well.slosh",
                0.08,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    fn render(s: &mut dyn Sound, secs: f32) -> Vec<f32> {
        let len = (secs * FS) as usize;
        let mut out = vec![0.0; len];
        let mut n = 0;
        while n < len {
            let want = 1024.min(len - n);
            let got = s.fill(&mut out[n..n + want]);
            n += got;
            if got < want {
                break;
            }
        }
        out.truncate(n);
        out
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    /// The loudness of each 0.1 s.
    fn env(x: &[f32]) -> Vec<f32> {
        x.chunks(4_800).map(rms).collect()
    }

    #[test]
    fn a_bucket_falls_splashes_far_down_is_wound_up_and_poured() {
        let mut rec = Recordings::default();
        let a = render(&mut draw_sound(FS, 7, &mut rec, false), 15.0);
        assert!(
            a.len() > (13.0 * FS) as usize && a.len() < (14.0 * FS) as usize,
            "{} s",
            a.len() as f32 / FS
        );
        let peak = a.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.1 && peak < 1.0, "peak {peak}");
        let e = env(&a);
        // Never silent from first to last: the fall, the splash, the winding, the pour.
        for (k, v) in e[..130].iter().enumerate().skip(4) {
            assert!(*v > 0.001, "silent at {:.1} s ({v})", k as f32 * 0.1);
        }
        // The splash is the loudest moment of the fall and the winding.
        let splash = e[26..30].iter().fold(0.0f32, |m, v| m.max(*v));
        let fall = e[2..24].iter().fold(0.0f32, |m, v| m.max(*v));
        let winding = e[48..108].iter().fold(0.0f32, |m, v| m.max(*v));
        assert!(
            splash > fall && splash > winding,
            "{splash} {fall} {winding}"
        );
        // And it rings in the shaft: still sounding 0.3 s after the bubbles of the splash.
        assert!(e[33] > 0.002, "{}", e[33]);
    }

    #[test]
    fn a_draw_broken_off_fades_at_once() {
        let mut rec = Recordings::default();
        let mut s = draw_sound(FS, 3, &mut rec, false);
        render(&mut s, 5.0);
        s.set_param("stop", 1.0);
        assert!(render(&mut s, 3.0).len() < (0.6 * FS) as usize);
    }

    #[test]
    fn a_dip_glugs_full_and_drips_and_strides_slosh() {
        let mut rec = Recordings::default();
        let a = render(&mut dip_sound(FS, 2, &mut rec, false), 8.0);
        assert!(a.len() > (6.0 * FS) as usize && a.len() < (7.0 * FS) as usize);
        let e = env(&a);
        assert!(e[5..25].iter().all(|v| *v > 0.002), "glugging");
        for seed in 0..8 {
            let b = render(&mut step_sound(FS, seed, &mut rec, false), 2.0);
            assert!(b.len() < (0.9 * FS) as usize);
            let r = rms(&b[..(0.3 * FS) as usize]);
            assert!(r > 0.003 && r < 0.1, "stride {seed}: {r}");
        }
        let c = render(&mut set_down_sound(FS, 4, &mut rec, false), 3.0);
        let e = env(&c);
        assert!(e[0] > 0.01 && e[4] > 0.01, "{} {}", e[0], e[4]);
    }
}
