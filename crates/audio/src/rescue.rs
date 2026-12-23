//! The hurt tended, heard from Animation's rescue clips (`anim::drag`, `anim::fallen`,
//! `anim::support`, `anim::stretcher`):
//!
//! * **Dragged clear** (dragger's `grab_to_drag`, [`GRAB_S`]): hands worked in under the
//!   armpits (clothes), the chest hauled up with a strained grunt at [`GRABBED_AT`]. While the
//!   param `dragging_body` is on and the dragger backs away, each hitch drags the body over
//!   the ground: its clothes and heels scraping ([`DRAG_EVERY_S`], louder the faster it goes),
//!   the dragger's breath on every other. `let_go_drag` ([`LET_GO_S`]) lowers it: a grunt, the
//!   body down at [`LET_GO_AT`], a breath out.
//! * **Turned over** (roller's `roll_over`, [`ROLL_OVER_S`]): a knee down, the hands on the
//!   body's shoulder and hip, a push with a grunt, the body flopping onto its face at
//!   [`ROLLED_AT`] and its limbs settling.
//! * **Helped up** (helper's `help_up`, [`HELP_UP_S`]): the helper's heave; the hurt one's
//!   own `helped_up` is a groan as they come up, and two scuffing steps as they find their
//!   feet at [`ON_FEET_AT`]. While the hurt one is `supported`, every [`SUPPORTED_EVERY_S`]
//!   their laboured breath, a groan now and then, and a dragging foot.
//! * **On a stretcher** (bearers' `lift_stretcher`, [`LIFT_STRETCHER_S`]): each bearer's
//!   effort; the front one's is the poles taking the weight with a creak at
//!   [`STRETCHER_UP_AT`]. While the front bearer is `carrying_stretcher`, the poles creak in
//!   their hands every [`CREAK_EVERY_S`]. `set_down_stretcher` ([`SET_DOWN_S`]) puts it down:
//!   the poles' feet knocking on the ground at [`STRETCHER_DOWN_AT`].
//! * **Laid on it** (bearers' `load_stretcher` and the body's `laid_on_stretcher`,
//!   [`LOAD_S`]): each bearer down on a knee, hands worked in under the body, a grunt as they
//!   lift it together at [`LOAD_LIFT_AT`] and breath after; the body's clothes as it comes up,
//!   and its weight let down on the canvas at [`LAID_DOWN_AT`] with a creak of the poles.
//! * **Coming round** (`come_to_sitting`, [`SIT_UP_S`]): one out cold, shaken awake, stirs
//!   with a moan, pushes up off the ground and sits, a hand to the head, a long dazed breath.
//! * **First aid** (anim's `first_aid.rs`): a thigh bound (`bind_leg` on the helper,
//!   [`BIND_LEG_S`]): down on a knee, both hands pressing on the wound, the knee lifted, the
//!   linen wound twice round the thigh ([`WIND_FROM`]) and tied off tight ([`BOUND_AT`]),
//!   and up; the hurt one (`leg_bound`) groaning as it is pressed and crying out as it is
//!   pulled tight. Water given (`give_drink`, [`DRINK_S`]): a hand under the head, the flask
//!   unstoppered and tipped to the lips; the one drinking (`drink_given`) gulping, a cough
//!   at [`DRANK_AT`] and a breath let out.
//! * **A cloak taken off a body on its back** (`strip_cloak`, [`STRIP_S`]; anim's
//!   `strip.rs`): down on a knee, the shoulder lifted, an arm drawn out of its sleeve, the
//!   body rolled away and the cloak tugged out from under it, laid back, the other sleeve,
//!   and up with the cloak bundled ([`CLOAK_TAKEN_AT`]).
//! * **Patted down and the purse taken** (`pat_down`, [`PAT_DOWN_S`]; anim's `frisk.rs`):
//!   down on a knee, both hands patting down the chest in turn ([`CHEST_PATS`]), a hand in
//!   under the coat, the hips patted ([`HIP_PATS`]) and a muffled chink at the far one, the
//!   belt held while the purse is tugged off it at [`PURSE_TAKEN_AT`] (its thong giving, the
//!   coins inside), weighed in the hand with a chink or two, and up. The body's own
//!   `patted_down` makes no sound.
//! * **Wrists tied behind the back** (`tie_wrists`, [`TIE_S`]; anim's `tie.rs`): down on a
//!   knee at the hip of a body lying on its face, the wrists taken and drawn up behind the
//!   back ([`WRISTS_UP_AT`]), crossed and pinned under one hand ([`CROSSED_AT`]), the rope
//!   run off its coil, wound three times round them through [`TIE_WIND`] (each turn rasping
//!   over the sleeves), knotted, and pulled tight with a grunt and the rope creaking at
//!   [`BOUND_TIGHT_AT`], and up. The body's own `wrists_tied` makes no sound (out cold).
//!
//! Who is heard: within [`RESCUE_M`]; the nearest [`MOST_GOING`] draggers, supported and
//! stretchers for what goes on.

use std::collections::HashMap;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::singing::Throat;
use crate::speech::{Looks, look_of};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Animation's rescue clips (s) and their events (`build/humanoid/{drag, fallen, support,
/// stretcher}.rs`).
pub const GRAB_S: f32 = 1.8;
pub const GRABBED_AT: f32 = 0.6;
pub const LET_GO_S: f32 = 1.3;
pub const LET_GO_AT: f32 = 0.8;
pub const ROLL_OVER_S: f32 = 2.9;
pub const ROLLED_AT: f32 = 1.9;
pub const HELP_UP_S: f32 = 2.8;
pub const ON_FEET_AT: f32 = 2.3;
pub const LIFT_STRETCHER_S: f32 = 1.9;
pub const STRETCHER_UP_AT: f32 = 1.45;
pub const SET_DOWN_S: f32 = 1.7;
pub const STRETCHER_DOWN_AT: f32 = 0.95;
/// Laying a body on a stretcher (`build/humanoid/loading.rs`): the bearers' `load_stretcher`
/// and the body's `laid_on_stretcher`, [`LOAD_S`] long; hands under it at [`HANDS_UNDER_AT`],
/// up off the ground at [`LOAD_LIFT_AT`], at the bearers' waists at [`LOAD_UP_AT`], down on
/// the stretcher's bed at [`LAID_DOWN_AT`].
pub const LOAD_S: f32 = 5.6;
/// One out cold coming round where they lie (`come_to_sitting`, anim's `fallen.rs`):
/// [`SIT_UP_S`] long, pushing up off the ground from [`PUSH_UP_AT`], sitting at [`SAT_AT`],
/// a hand to the head after.
pub const SIT_UP_S: f32 = 3.6;
pub const PUSH_UP_AT: f32 = 0.6;
pub const SAT_AT: f32 = 1.8;
pub const HANDS_UNDER_AT: f32 = 0.9;
pub const LOAD_LIFT_AT: f32 = 1.5;
pub const LOAD_UP_AT: f32 = 2.5;
pub const LAID_DOWN_AT: f32 = 4.1;

/// First aid (`build/humanoid/first_aid.rs`): binding a thigh, [`BIND_LEG_S`] long, the
/// hands on the wound at [`PRESSED_AT`], the bandage wound from [`WIND_FROM`] to
/// [`WIND_TO`], tied off at [`BOUND_AT`]; giving water, [`DRINK_S`], the head raised at
/// [`HEAD_UP_AT`], drunk at [`DRANK_AT`], laid down at [`HEAD_DOWN_AT`].
pub const BIND_LEG_S: f32 = 7.6;
pub const PRESSED_AT: f32 = 1.3;
pub const WIND_FROM: f32 = 2.9;
pub const WIND_TO: f32 = 5.1;
pub const BOUND_AT: f32 = 5.6;
pub const DRINK_S: f32 = 6.8;
pub const HEAD_UP_AT: f32 = 2.2;
pub const DRANK_AT: f32 = 3.6;
pub const HEAD_DOWN_AT: f32 = 5.0;
/// A cloak off a body on its back (`build/humanoid/strip.rs`), [`STRIP_S`] long: the right
/// sleeve drawn at [`SLEEVE_AT`], rolled away by [`ROLLED_AWAY_AT`], laid back at
/// [`LAID_BACK_AT`], the cloak off at [`CLOAK_TAKEN_AT`].
pub const STRIP_S: f32 = 8.6;
pub const SLEEVE_AT: f32 = 2.9;
pub const ROLLED_AWAY_AT: f32 = 4.7;
pub const LAID_BACK_AT: f32 = 6.1;
pub const CLOAK_TAKEN_AT: f32 = 7.3;
/// Patting down a body on its back (`build/humanoid/frisk.rs`), [`PAT_DOWN_S`] long: the
/// two hands land in turn every 0.2 s (five pats a second between them) on the chest
/// through [`CHEST_PATS`] and on the hips through [`HIP_PATS`], in under the coat at
/// [`UNDER_COAT_AT`], on the purse and belt from [`AT_PURSE`], the purse off at
/// [`PURSE_TAKEN_AT`], weighed at [`WEIGHED_AT`], up from [`FRISK_UP_AT`].
pub const PAT_DOWN_S: f32 = 7.6;
pub const PAT_EVERY_S: f32 = 0.2;
pub const CHEST_PATS: (f32, f32) = (1.4, 2.4);
pub const UNDER_COAT_AT: f32 = 2.6;
pub const HIP_PATS: (f32, f32) = (3.6, 4.2);
pub const AT_PURSE: f32 = 4.5;
pub const PURSE_TAKEN_AT: f32 = 5.4;
pub const WEIGHED_AT: f32 = 6.0;
pub const FRISK_UP_AT: f32 = 6.5;
/// Tying the wrists of a body lying on its face (`build/humanoid/tie.rs`), [`TIE_S`] long:
/// the wrists taken from [`WRISTS_TAKEN_AT`], drawn up behind the back by [`WRISTS_UP_AT`]
/// and crossed at [`CROSSED_AT`], three turns of rope through [`TIE_WIND`], the knot pulled
/// tight at [`BOUND_TIGHT_AT`], up from [`TIE_UP_AT`].
pub const TIE_S: f32 = 7.4;
pub const WRISTS_TAKEN_AT: f32 = 1.2;
pub const WRISTS_UP_AT: f32 = 1.9;
pub const CROSSED_AT: f32 = 2.4;
pub const TIE_WIND: (f32, f32) = (2.9, 4.8);
pub const BOUND_TIGHT_AT: f32 = 5.4;
pub const TIE_UP_AT: f32 = 5.8;

// Each event inside its clip (copied from `anim::build::humanoid`: audio can't depend on anim).
const _: () = assert!(GRABBED_AT < GRAB_S && LET_GO_AT < LET_GO_S && ROLLED_AT < ROLL_OVER_S);
const _: () = assert!(ON_FEET_AT < HELP_UP_S && STRETCHER_UP_AT < LIFT_STRETCHER_S);
const _: () = assert!(STRETCHER_DOWN_AT < SET_DOWN_S);
const _: () = assert!(HANDS_UNDER_AT < LOAD_LIFT_AT && LOAD_UP_AT < LAID_DOWN_AT);
const _: () = assert!(LAID_DOWN_AT < LOAD_S);
const _: () = assert!(PUSH_UP_AT < SAT_AT && SAT_AT < SIT_UP_S);
const _: () = assert!(PRESSED_AT < WIND_FROM && WIND_TO < BOUND_AT && BOUND_AT < BIND_LEG_S);
const _: () = assert!(HEAD_UP_AT < DRANK_AT && DRANK_AT < HEAD_DOWN_AT && HEAD_DOWN_AT < DRINK_S);
const _: () = assert!(SLEEVE_AT < ROLLED_AWAY_AT && LAID_BACK_AT < CLOAK_TAKEN_AT);
const _: () = assert!(CLOAK_TAKEN_AT < STRIP_S);
const _: () = assert!(CHEST_PATS.1 < UNDER_COAT_AT && UNDER_COAT_AT < HIP_PATS.0);
const _: () = assert!(HIP_PATS.1 < AT_PURSE && AT_PURSE < PURSE_TAKEN_AT);
const _: () = assert!(PURSE_TAKEN_AT < WEIGHED_AT && WEIGHED_AT < FRISK_UP_AT);
const _: () = assert!(FRISK_UP_AT < PAT_DOWN_S);
const _: () = assert!(WRISTS_TAKEN_AT < WRISTS_UP_AT && WRISTS_UP_AT < CROSSED_AT);
const _: () = assert!(CROSSED_AT < TIE_WIND.0 && TIE_WIND.1 < BOUND_TIGHT_AT);
const _: () = assert!(BOUND_TIGHT_AT < TIE_UP_AT && TIE_UP_AT < TIE_S);

/// A hitch of a drag (about a backward step at Animation's 0.7 m/s), s.
pub const DRAG_EVERY_S: f64 = 1.05;
/// The supported one's breath and steps come this often, s.
pub const SUPPORTED_EVERY_S: f64 = 2.4;
/// The stretcher's poles creak this often while carried, s (about every other step).
pub const CREAK_EVERY_S: f64 = 1.1;
/// Slower than this a dragger is standing (no scrape), m/s.
const DRAG_STILL_MS: f32 = 0.12;
/// Animation's top drag speed, m/s.
const DRAG_SPEED: f32 = 0.7;
/// The nearest this many of each going on are heard.
pub const MOST_GOING: usize = 2;
/// Heard within this, m.
pub const RESCUE_M: f32 = 30.0;

/// The scrape of a body dragged: a recording's level (RMS) at full drag speed.
const DRAG_RMS: f32 = 0.03;
pub(crate) const EFFORT_RMS: f32 = 0.026;
pub(crate) const GROAN_RMS: f32 = 0.04;
pub(crate) const CLOTH_RMS: f32 = 0.016;

/// What is heard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Rescue {
    Grab,
    /// One hitch of a drag at this speed, m/s; `breath`: the dragger breathes on it.
    Drag {
        speed: f32,
        breath: bool,
    },
    LetGo,
    RollOver,
    HelpUp,
    HelpedUp,
    Supported,
    /// `front`: the front bearer (who carries the creak of the poles).
    LiftStretcher {
        front: bool,
    },
    Creak,
    SetDownStretcher {
        front: bool,
    },
    /// A bearer laying a body on a stretcher; `front`: the one at the knees.
    LoadStretcher {
        front: bool,
    },
    /// The body laid on a stretcher.
    LaidOnStretcher,
    /// One out cold coming round, up to sitting with a hand to the head.
    ComeToSitting,
    /// Binding a thigh wound (the helper).
    BindLeg,
    /// Having it bound (the hurt one).
    LegBound,
    /// Giving water (the helper).
    GiveDrink,
    /// Given it (the one lying).
    DrinkGiven,
    /// Taking the cloak off a body on its back.
    StripCloak,
    /// Patting a body on its back down and taking its purse.
    PatDown,
    /// Tying the wrists of a body lying on its face behind its back.
    TieWrists,
}

impl Rescue {
    pub fn cue(self) -> &'static str {
        match self {
            Rescue::Grab => "rescue.grab_to_drag",
            Rescue::Drag { .. } => "rescue.dragging_body",
            Rescue::LetGo => "rescue.let_go_drag",
            Rescue::RollOver => "rescue.roll_over",
            Rescue::HelpUp => "rescue.help_up",
            Rescue::HelpedUp => "rescue.helped_up",
            Rescue::LoadStretcher { .. } => "rescue.load_stretcher",
            Rescue::LaidOnStretcher => "rescue.laid_on_stretcher",
            Rescue::ComeToSitting => "rescue.come_to_sitting",
            Rescue::BindLeg => "rescue.bind_leg",
            Rescue::LegBound => "rescue.leg_bound",
            Rescue::GiveDrink => "rescue.give_drink",
            Rescue::DrinkGiven => "rescue.drink_given",
            Rescue::StripCloak => "rescue.strip_cloak",
            Rescue::PatDown => "rescue.pat_down",
            Rescue::TieWrists => "rescue.tie_wrists",
            Rescue::Supported => "rescue.supported",
            Rescue::LiftStretcher { .. } => "rescue.lift_stretcher",
            Rescue::Creak => "rescue.carrying_stretcher",
            Rescue::SetDownStretcher { .. } => "rescue.set_down_stretcher",
        }
    }
}

/// Recorded takes of a body dragged (`assets/audio/rescue.json`): `body_drag`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: std::sync::OnceLock<Vec<TakeFile>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/rescue.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/rescue.json: {e}");
                Vec::new()
            })
    })
}

/// A body coming down on the ground, gently or flopping (`weight` 0..1).
pub(crate) fn body_down(f: &mut Foley, rec: &mut Rec, rng: &mut Noise, at: f32, weight: f32) {
    let fs = f.fs;
    if !rec.take(f, "bodyfall", at - 0.01, 0.03 * weight, 0.7) {
        f.burst(
            at,
            0.1,
            Biquad::lowpass(fs, 380.0, 0.7),
            0.1 * weight,
            0.004,
        );
    }
    f.strike(
        at,
        0.012,
        0.3 * weight,
        modes(
            fs,
            rng.range(65.0, 85.0),
            &[(1.0, 0.07, 1.0), (2.1, 0.04, 0.4)],
        ),
    );
    rec.take(f, "cloth", at + 0.02, CLOTH_RMS * weight, 0.4);
    for k in 0..2 {
        let t = at + 0.14 + k as f32 * rng.range(0.1, 0.18);
        f.strike(
            t,
            0.006,
            0.07 * weight / (k + 1) as f32,
            modes(
                fs,
                rng.range(110.0, 170.0),
                &[(1.0, 0.03, 1.0), (2.5, 0.02, 0.4)],
            ),
        );
    }
}

/// A boot scuffing the ground.
pub(crate) fn scuff(f: &mut Foley, rec: &mut Rec, at: f32, amp: f32) {
    let fs = f.fs;
    if !rec.take(f, "grit", at, 0.012 * amp, 0.35) {
        let b = f.burst(
            at,
            0.18,
            Biquad::bandpass(fs, 1_400.0, 0.7),
            0.02 * amp,
            0.02,
        );
        b.grains = 0.8;
    }
}

/// Wooden poles creaking under a load.
fn poles_creak(f: &mut Foley, rec: &mut Rec, rng: &mut Noise, at: f32, amp: f32) {
    let fs = f.fs;
    if !Rec::take_in(
        rec,
        crate::traversal::climbing_takes(),
        f,
        "plank_creak",
        at,
        0.014 * amp,
        0.5,
    ) {
        let rate = rng.range(25.0, 45.0);
        f.squeal(
            at,
            (0.3 * rate) as u32,
            rate,
            0.014 * amp,
            modes(
                fs,
                rng.range(300.0, 420.0),
                &[(1.0, 0.04, 1.0), (2.3, 0.025, 0.5)],
            ),
        );
    }
}

/// One of the sounds above; `look` is the one heard's (sex, age) where it has one.
/// A knee put down on the ground: a soft thud, the clothes.
pub(crate) fn kneel(f: &mut Foley, rec: &mut Rec, rng: &mut Noise, at: f32) {
    if !rec.take(f, "kneel", at, 0.02, 0.4) {
        body_down(f, rec, rng, at, 0.08);
    }
}

/// Linen wound round a limb from `from` to `to`: a turn every half second or so, each a
/// soft rising rustle (the recorded one where it is loaded, it being a single short turn).
fn linen(f: &mut Foley, rec: &mut Rec, rng: &mut Noise, from: f32, to: f32) {
    let fs = f.fs;
    let mut t = from;
    while t < to - 0.2 {
        let d = rng.range(0.4, 0.55);
        if !rec.take(f, "bandage", t, rng.range(0.013, 0.019), d) {
            let hz = rng.range(1_500.0, 2_100.0);
            let b = f.burst(t, d, Biquad::bandpass(fs, hz, 0.7), 0.03, 0.35);
            b.grains = 0.4;
            b.glide = Some((hz, hz * 1.3, 0.7));
        }
        t += d + 0.05;
    }
}

/// Cloth pulled tight or tugged: a short creak of the weave.
pub(crate) fn tug(f: &mut Foley, rng: &mut Noise, at: f32, amp: f32) {
    let fs = f.fs;
    let b = f.burst(
        at,
        0.12,
        Biquad::bandpass(fs, rng.range(900.0, 1_300.0), 1.2),
        0.04 * amp,
        0.02,
    );
    b.grains = 0.6;
}

/// Rope drawn hard over cloth or rope: a grainy rasp round `hz`.
pub(crate) fn rope_rasp(f: &mut Foley, rng: &mut Noise, at: f32, len: f32, hz: f32, amp: f32) {
    let fs = f.fs;
    let hz = hz * rng.range(0.9, 1.1);
    let b = f.burst(at, len, Biquad::bandpass(fs, hz, 0.8), amp, len * 0.3);
    b.grains = 0.75;
    b.wobble = 2.0;
    b.glide = Some((hz * 0.85, hz * 1.2, 0.8));
}

/// The captor's side of tying the wrists (from taking them, after the knee is down; the
/// grunt as the knot is pulled tight is the caller's).
fn tie(m: &mut MomentSound, rec: &mut Rec, rng: &mut Noise) {
    let fs = m.fs;
    // The wrists taken at the body's sides and drawn up behind its back: the sleeves dragged
    // over the coat.
    rec.take(&mut m.foley, "cloth", WRISTS_TAKEN_AT, CLOTH_RMS * 0.8, 0.3);
    if !rec.take(
        &mut m.foley,
        "cloth",
        WRISTS_TAKEN_AT + 0.35,
        CLOTH_RMS,
        0.6,
    ) {
        sleeve(&mut m.foley, rec, WRISTS_TAKEN_AT + 0.35);
    }
    // Crossed and pinned under one hand: a soft thump on the small of the back.
    m.foley
        .burst(CROSSED_AT, 0.05, Biquad::lowpass(fs, 320.0, 0.9), 0.3, 0.03);
    rec.take(
        &mut m.foley,
        "cloth",
        CROSSED_AT + 0.02,
        CLOTH_RMS * 0.5,
        0.25,
    );
    // The rope run off its coil.
    if !rec.take(&mut m.foley, "rope_handle", CROSSED_AT + 0.15, 0.014, 0.4) {
        rope_rasp(&mut m.foley, rng, CROSSED_AT + 0.15, 0.3, 900.0, 0.025);
    }
    // Three turns round the crossed wrists: over the sleeves (a long rasp), under and back
    // (a shorter one).
    let turn = (TIE_WIND.1 - TIE_WIND.0) / 3.0;
    for k in 0..3 {
        let at = TIE_WIND.0 + turn * k as f32;
        let a = 0.042 + 0.008 * k as f32;
        rope_rasp(&mut m.foley, rng, at, turn * 0.5, 1_100.0, a);
        rope_rasp(
            &mut m.foley,
            rng,
            at + turn * 0.58,
            turn * 0.3,
            1_600.0,
            a * 0.6,
        );
        rec.take(
            &mut m.foley,
            "cloth",
            at + turn * 0.5,
            CLOTH_RMS * 0.35,
            0.15,
        );
    }
    // The knot: the ends worked through and drawn.
    if !rec.take(&mut m.foley, "rope_tie", TIE_WIND.1 + 0.05, 0.01, 0.45) {
        rope_rasp(&mut m.foley, rng, TIE_WIND.1 + 0.05, 0.18, 1_300.0, 0.03);
        rope_rasp(&mut m.foley, rng, TIE_WIND.1 + 0.3, 0.15, 1_500.0, 0.03);
    }
    // Pulled tight (and a grunt, by the caller): the rope's fibres creaking as they bite.
    rope_rasp(&mut m.foley, rng, BOUND_TIGHT_AT - 0.08, 0.1, 1_400.0, 0.04);
    m.foley.squeal(
        BOUND_TIGHT_AT,
        14,
        rng.range(80.0, 110.0),
        0.05,
        modes(
            fs,
            rng.range(650.0, 850.0),
            &[(1.0, 0.02, 1.0), (2.1, 0.012, 0.4), (3.3, 0.008, 0.2)],
        ),
    );
    rec.take(
        &mut m.foley,
        "cloth",
        BOUND_TIGHT_AT + 0.05,
        CLOTH_RMS * 0.6,
        0.25,
    );
}

/// Hands patting clothes on a body, the two in turn every [`PAT_EVERY_S`] from `span.0` to
/// `span.1`: each a dull thump through the cloth and a brush of the weave.
fn pats(f: &mut Foley, rng: &mut Noise, span: (f32, f32), amp: f32) {
    let fs = f.fs;
    let n = ((span.1 - span.0) / PAT_EVERY_S).round() as usize;
    for k in 0..=n {
        let at = span.0 + k as f32 * PAT_EVERY_S + rng.range(-0.012, 0.012);
        let a = amp * rng.range(0.75, 1.1) * if k % 2 == 0 { 1.0 } else { 0.85 };
        f.burst(
            at,
            0.045,
            Biquad::lowpass(fs, rng.range(260.0, 380.0), 0.9),
            0.5 * a,
            0.04,
        );
        let b = f.burst(
            at,
            0.07,
            Biquad::bandpass(fs, rng.range(1_600.0, 2_400.0), 0.8),
            0.05 * a,
            0.08,
        );
        b.grains = 0.5;
    }
}

/// Coins in a leather purse knocking together, `n` of them, `amp` of a clear chink (low for
/// one felt through a coat).
fn coins(f: &mut Foley, rng: &mut Noise, at: f32, n: usize, amp: f32) {
    let fs = f.fs;
    for k in 0..n {
        let t = at + 0.035 * k as f32 + rng.range(0.0, 0.03);
        f.strike(
            t,
            0.002,
            rng.range(0.2, 0.32) * amp,
            modes(
                fs,
                rng.range(2_500.0, 3_500.0),
                &[(1.0, 0.03, 1.0), (2.76, 0.014, 0.4)],
            ),
        );
    }
}

/// A leather thong or belt strained: a short low creak.
fn leather(f: &mut Foley, rng: &mut Noise, at: f32, amp: f32) {
    let fs = f.fs;
    let b = f.burst(
        at,
        0.14,
        Biquad::bandpass(fs, rng.range(420.0, 600.0), 2.5),
        0.1 * amp,
        0.3,
    );
    b.grains = 0.8;
}

/// An arm drawn out of a sleeve: a long slither of cloth.
pub(crate) fn sleeve(f: &mut Foley, rec: &mut Rec, at: f32) {
    if !rec.take(f, "cloth", at, CLOTH_RMS * 1.2, 0.6) {
        let fs = f.fs;
        let b = f.burst(at, 0.5, Biquad::bandpass(fs, 2_200.0, 0.6), 0.035, 0.15);
        b.grains = 0.7;
        b.glide = Some((1_800.0, 2_600.0, 0.6));
    }
}

pub(crate) fn rescue_sound(
    fs: f32,
    what: Rescue,
    seed: u64,
    look: Option<(f32, f32)>,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5245_5343),
    };
    let (throat, high) = Throat::of_look(seed, look);
    let base = if high {
        rng.range(210.0, 250.0)
    } else {
        rng.range(105.0, 130.0)
    };
    let grunt = |m: &mut MomentSound, rec: &mut Rec, at: f32, len: f32, loud: f32| {
        let species = if high { "effort_f" } else { "effort" };
        let played = if high {
            rec.take(
                &mut m.foley,
                species,
                at,
                EFFORT_RMS * loud * 1.6,
                len + 0.2,
            )
        } else {
            Rec::take_in(
                rec,
                crate::traversal::takes(),
                &mut m.foley,
                species,
                at,
                EFFORT_RMS * loud * 1.6,
                len + 0.2,
            )
        };
        if !played {
            m.voice(
                throat,
                base * 1.2,
                Some(base),
                "uh",
                loud,
                at,
                0.04,
                at + len,
                0.1,
                0.5,
            );
        }
    };
    let breath = |m: &mut MomentSound, at: f32, amp: f32| {
        let b = m
            .foley
            .burst(at, 0.45, Biquad::bandpass(fs, 950.0, 0.6), amp, 0.12);
        b.grains = 0.1;
    };
    let groan = |m: &mut MomentSound, rec: &mut Rec, at: f32, loud: f32| {
        let species = if high { "groan_f" } else { "groan_m" };
        if !rec.take(&mut m.foley, species, at, GROAN_RMS * loud, 1.2) {
            m.voice(
                throat,
                base * 1.1,
                Some(base * 0.85),
                "oh",
                0.35 * loud,
                at,
                0.15,
                at + 0.7,
                0.3,
                0.5,
            );
        }
    };
    let len = match what {
        Rescue::Grab => {
            // Hands worked in under the armpits.
            rec.take(&mut m.foley, "cloth", 0.15, CLOTH_RMS, 0.5);
            rec.take(&mut m.foley, "cloth", 0.4, CLOTH_RMS * 0.8, 0.4);
            // The chest hauled up off the ground.
            grunt(&mut m, &mut rec, GRABBED_AT, 0.4, 0.6);
            if !rec.take(&mut m.foley, "sack_lift", GRABBED_AT + 0.05, 0.016, 0.6) {
                m.foley.burst(
                    GRABBED_AT + 0.1,
                    0.25,
                    Biquad::bandpass(fs, 650.0, 0.6),
                    0.025,
                    0.05,
                );
            }
            breath(&mut m, 1.3, 0.022);
            GRAB_S + 0.3
        }
        Rescue::Drag { speed, breath: b } => {
            let pull = (speed / DRAG_SPEED).clamp(0.3, 1.3);
            // The body's clothes and heels over the ground.
            let len = DRAG_EVERY_S as f32 + 0.25;
            if !Rec::take_in(
                &mut rec,
                takes(),
                &mut m.foley,
                "body_drag",
                0.0,
                DRAG_RMS * pull,
                len,
            ) {
                let s = m.foley.burst(
                    0.05,
                    len - 0.2,
                    Biquad::bandpass(fs, 900.0, 0.5),
                    0.03 * pull,
                    0.25,
                );
                s.grains = 0.6;
                rec.take(&mut m.foley, "cloth", 0.2, CLOTH_RMS * pull, 0.6);
            }
            // A heel catching now and then.
            if rng.chance(0.35) {
                scuff(&mut m.foley, &mut rec, rng.range(0.3, 0.8), 0.6 * pull);
            }
            if b {
                breath(&mut m, 0.5, 0.02 + 0.008 * pull);
            }
            len
        }
        Rescue::LetGo => {
            grunt(&mut m, &mut rec, 0.35, 0.3, 0.35);
            rec.take(&mut m.foley, "cloth", 0.55, CLOTH_RMS, 0.4);
            body_down(&mut m.foley, &mut rec, &mut rng, LET_GO_AT, 0.5);
            breath(&mut m, 1.1, 0.026);
            LET_GO_S + 0.4
        }
        Rescue::RollOver => {
            // A knee down beside the body.
            if !rec.take(&mut m.foley, "kneel", 0.2, 0.018, 0.6) {
                scuff(&mut m.foley, &mut rec, 0.25, 0.8);
            }
            // The hands on shoulder and hip, a push.
            rec.take(&mut m.foley, "cloth", 0.8, CLOTH_RMS, 0.5);
            grunt(&mut m, &mut rec, 1.35, 0.4, 0.5);
            rec.take(
                &mut m.foley,
                "cloth",
                ROLLED_AT - 0.25,
                CLOTH_RMS * 1.2,
                0.5,
            );
            // Over onto its face.
            body_down(&mut m.foley, &mut rec, &mut rng, ROLLED_AT, 0.8);
            breath(&mut m, 2.5, 0.02);
            ROLL_OVER_S + 0.4
        }
        Rescue::HelpUp => {
            rec.take(&mut m.foley, "cloth", 0.3, CLOTH_RMS, 0.5);
            grunt(&mut m, &mut rec, 1.0, 0.5, 0.55);
            rec.take(&mut m.foley, "cloth", 1.5, CLOTH_RMS, 0.5);
            scuff(&mut m.foley, &mut rec, ON_FEET_AT - 0.1, 0.8);
            breath(&mut m, 2.5, 0.022);
            HELP_UP_S + 0.4
        }
        Rescue::ComeToSitting => {
            // Stirring: a low moan, then the hands pushing up off the ground.
            groan(&mut m, &mut rec, 0.15, 0.6);
            scuff(&mut m.foley, &mut rec, PUSH_UP_AT, 0.6);
            rec.take(&mut m.foley, "cloth", PUSH_UP_AT + 0.1, CLOTH_RMS, 0.6);
            scuff(&mut m.foley, &mut rec, PUSH_UP_AT + 0.55, 0.5);
            // Sat up, the weight settling.
            body_down(&mut m.foley, &mut rec, &mut rng, SAT_AT, 0.15);
            rec.take(&mut m.foley, "cloth", SAT_AT + 0.05, CLOTH_RMS * 0.7, 0.4);
            // A hand to the head, and a long dazed breath out.
            rec.take(&mut m.foley, "cloth", SAT_AT + 0.6, CLOTH_RMS * 0.5, 0.3);
            groan(&mut m, &mut rec, SAT_AT + 0.9, 0.45);
            breath(&mut m, SIT_UP_S - 0.4, 0.016);
            SIT_UP_S + 0.6
        }
        Rescue::BindLeg
        | Rescue::GiveDrink
        | Rescue::StripCloak
        | Rescue::PatDown
        | Rescue::TieWrists => {
            // Down on a knee.
            scuff(&mut m.foley, &mut rec, 0.4, 0.6);
            kneel(&mut m.foley, &mut rec, &mut rng, 0.8);
            let (len, up_from) = match what {
                Rescue::BindLeg => {
                    // Both hands pressing on the wound.
                    rec.take(&mut m.foley, "cloth", PRESSED_AT, CLOTH_RMS, 0.5);
                    rec.take(&mut m.foley, "cloth", 2.75, CLOTH_RMS * 0.7, 0.3);
                    // The linen wound twice round the thigh, then tied off tight.
                    linen(&mut m.foley, &mut rec, &mut rng, WIND_FROM, WIND_TO);
                    for (k, at) in [BOUND_AT - 0.25, BOUND_AT].into_iter().enumerate() {
                        tug(&mut m.foley, &mut rng, at, 0.8 + 0.4 * k as f32);
                    }
                    breath(&mut m, BOUND_AT + 0.2, 0.012);
                    (BIND_LEG_S, 6.8)
                }
                Rescue::GiveDrink => {
                    // A hand worked in under the head; the flask unstoppered.
                    rec.take(&mut m.foley, "cloth", 1.4, CLOTH_RMS * 0.8, 0.4);
                    if !rec.take(&mut m.foley, "cork", 1.75, 0.025, 0.4) {
                        let b = m.foley.burst(
                            1.75,
                            0.12,
                            Biquad::bandpass(fs, 1_700.0, 4.0),
                            0.04,
                            0.6,
                        );
                        b.grains = 0.4;
                        m.foley.strike(
                            1.88,
                            0.0006,
                            0.2,
                            modes(fs, 620.0, &[(1.0, 0.03, 1.0), (2.1, 0.015, 0.3)]),
                        );
                    }
                    // Tipped to the lips: the water in the flask.
                    if !rec.take(&mut m.foley, "slosh", HEAD_UP_AT + 0.2, 0.012, 1.0) {
                        let s = m.foley.burst(
                            HEAD_UP_AT + 0.2,
                            0.6,
                            Biquad::bandpass(fs, 600.0, 1.2),
                            0.03,
                            0.2,
                        );
                        s.grains = 0.8;
                    }
                    rec.take(&mut m.foley, "cloth", HEAD_DOWN_AT, CLOTH_RMS * 0.7, 0.4);
                    (DRINK_S, 5.6)
                }
                Rescue::PatDown => {
                    // Both hands patting down the chest in turn.
                    pats(&mut m.foley, &mut rng, CHEST_PATS, 1.0);
                    // A hand slipped in under the coat.
                    if !rec.take(&mut m.foley, "cloth", UNDER_COAT_AT, CLOTH_RMS * 0.9, 0.5) {
                        sleeve(&mut m.foley, &mut rec, UNDER_COAT_AT);
                    }
                    // The hips; at the far one, the purse's coins under the hand.
                    pats(&mut m.foley, &mut rng, HIP_PATS, 0.9);
                    coins(&mut m.foley, &mut rng, HIP_PATS.1 + 0.02, 2, 0.4);
                    // The belt held, the purse worked at and tugged free: its thong giving.
                    rec.take(&mut m.foley, "cloth", AT_PURSE, CLOTH_RMS * 0.7, 0.3);
                    coins(&mut m.foley, &mut rng, AT_PURSE + 0.25, 2, 0.45);
                    leather(&mut m.foley, &mut rng, PURSE_TAKEN_AT - 0.35, 0.8);
                    grunt(&mut m, &mut rec, PURSE_TAKEN_AT - 0.2, 0.25, 0.2);
                    leather(&mut m.foley, &mut rng, PURSE_TAKEN_AT - 0.08, 1.2);
                    m.foley.strike(
                        PURSE_TAKEN_AT,
                        0.002,
                        0.25,
                        modes(fs, rng.range(1_400.0, 1_900.0), &[(1.0, 0.012, 1.0)]),
                    );
                    coins(&mut m.foley, &mut rng, PURSE_TAKEN_AT + 0.04, 4, 0.8);
                    // Weighed in the hand: tossed an inch and caught, twice.
                    for at in [WEIGHED_AT, WEIGHED_AT + 0.32] {
                        m.foley
                            .burst(at, 0.03, Biquad::lowpass(fs, 500.0, 0.8), 0.08, 0.1);
                        coins(&mut m.foley, &mut rng, at, 3, 1.0);
                    }
                    (PAT_DOWN_S, FRISK_UP_AT)
                }
                Rescue::TieWrists => {
                    tie(&mut m, &mut rec, &mut rng);
                    grunt(&mut m, &mut rec, BOUND_TIGHT_AT - 0.15, 0.3, 0.25);
                    (TIE_S, TIE_UP_AT)
                }
                _ => {
                    // The shoulder lifted, the right arm drawn out of its sleeve.
                    rec.take(&mut m.foley, "cloth", 1.3, CLOTH_RMS, 0.4);
                    grunt(&mut m, &mut rec, 1.85, 0.3, 0.3);
                    sleeve(&mut m.foley, &mut rec, SLEEVE_AT - 0.3);
                    body_down(&mut m.foley, &mut rec, &mut rng, 3.5, 0.08);
                    // Rolled away, the cloak tugged out from under it.
                    grunt(&mut m, &mut rec, 4.0, 0.5, 0.5);
                    body_down(&mut m.foley, &mut rec, &mut rng, ROLLED_AWAY_AT, 0.25);
                    for at in [ROLLED_AWAY_AT + 0.15, ROLLED_AWAY_AT + 0.6] {
                        if !rec.take(&mut m.foley, "cloth", at, CLOTH_RMS * 1.4, 0.5) {
                            tug(&mut m.foley, &mut rng, at, 1.0);
                        }
                    }
                    // Laid back; the other sleeve; the arm let drop.
                    body_down(&mut m.foley, &mut rec, &mut rng, LAID_BACK_AT, 0.3);
                    sleeve(&mut m.foley, &mut rec, CLOAK_TAKEN_AT - 0.5);
                    body_down(&mut m.foley, &mut rec, &mut rng, 7.8, 0.08);
                    // The cloak bundled in the hand.
                    if !rec.take(&mut m.foley, "cloth_shake", 8.1, CLOTH_RMS, 0.5) {
                        rec.take(&mut m.foley, "cloth", 8.1, CLOTH_RMS, 0.5);
                    }
                    (STRIP_S, 7.9)
                }
            };
            // Up off the knee.
            scuff(&mut m.foley, &mut rec, up_from + 0.3, 0.6);
            len + 0.5
        }
        Rescue::LegBound => {
            // Pressed on: a groan; the knee lifted: breath hissed in; pulled tight: a cry.
            groan(&mut m, &mut rec, PRESSED_AT + 0.1, 0.7);
            let h = m.foley.burst(
                WIND_FROM,
                0.45,
                Biquad::bandpass(fs, 3_000.0, 1.0),
                0.02,
                0.08,
            );
            h.grains = 0.2;
            m.voice(
                throat,
                base * 1.5,
                Some(base * 1.15),
                "ah",
                0.5,
                BOUND_AT + 0.02,
                0.02,
                BOUND_AT + 0.4,
                0.15,
                0.6,
            );
            breath(&mut m, BOUND_AT + 0.9, 0.016);
            BIND_LEG_S + 0.5
        }
        Rescue::DrinkGiven => {
            // Gulps, a cough, a breath let out.
            let mut t = HEAD_UP_AT + 0.5;
            while t < DRANK_AT - 0.1 {
                if !rec.take(&mut m.foley, "gulp", t, 0.02, 0.5) {
                    m.foley.strike(
                        t + 0.08,
                        0.01,
                        0.15,
                        modes(fs, 180.0, &[(1.0, 0.05, 1.0), (1.7, 0.03, 0.3)]),
                    );
                }
                t += rng.range(0.38, 0.5);
            }
            if !rec.take(&mut m.foley, "cough", DRANK_AT + 0.05, 0.03, 0.8) {
                m.voice(
                    throat,
                    base * 1.3,
                    Some(base),
                    "eh",
                    0.4,
                    DRANK_AT + 0.05,
                    0.01,
                    DRANK_AT + 0.18,
                    0.04,
                    0.4,
                );
            }
            breath(&mut m, DRANK_AT + 0.7, 0.018);
            DRINK_S + 0.5
        }
        Rescue::HelpedUp => {
            // Coming up hurts.
            groan(&mut m, &mut rec, 1.15, 1.0);
            scuff(&mut m.foley, &mut rec, ON_FEET_AT, 0.9);
            scuff(&mut m.foley, &mut rec, ON_FEET_AT + 0.35, 0.7);
            HELP_UP_S + 0.6
        }
        Rescue::Supported => {
            // Laboured breath, a foot dragging, a groan now and then.
            let pant = if high { "pant_f" } else { "pant_m" };
            if !rec.take(&mut m.foley, pant, 0.0, 0.018, 1.2) {
                breath(&mut m, 0.0, 0.02);
                breath(&mut m, 0.7, 0.024);
            }
            scuff(&mut m.foley, &mut rec, rng.range(0.6, 1.2), 0.7);
            if rng.chance(0.35) {
                groan(&mut m, &mut rec, 1.4, 0.6);
            }
            SUPPORTED_EVERY_S as f32 + 0.6
        }
        Rescue::LiftStretcher { front } => {
            rec.take(&mut m.foley, "cloth", 0.2, CLOTH_RMS * 0.8, 0.4);
            grunt(&mut m, &mut rec, STRETCHER_UP_AT - 0.35, 0.35, 0.45);
            if front {
                // The poles take the weight; the canvas pulls taut.
                poles_creak(&mut m.foley, &mut rec, &mut rng, STRETCHER_UP_AT, 1.2);
                rec.take(
                    &mut m.foley,
                    "cloth",
                    STRETCHER_UP_AT + 0.05,
                    CLOTH_RMS * 1.2,
                    0.5,
                );
            }
            breath(&mut m, LIFT_STRETCHER_S, 0.018);
            LIFT_STRETCHER_S + 0.6
        }
        Rescue::LoadStretcher { front } => {
            // Down on a knee beside the body; the hands worked in under it.
            rec.take(&mut m.foley, "cloth", 0.4, CLOTH_RMS * 0.8, 0.4);
            rec.take(&mut m.foley, "cloth", HANDS_UNDER_AT, CLOTH_RMS, 0.5);
            // Up together on a count: the back bearer, at the shoulders, takes more of it.
            let loud = if front { 0.4 } else { 0.55 };
            grunt(&mut m, &mut rec, LOAD_LIFT_AT, 0.5, loud);
            breath(&mut m, LOAD_UP_AT + 0.6, 0.02);
            breath(&mut m, LAID_DOWN_AT + 0.35, 0.016);
            LOAD_S + 0.4
        }
        Rescue::LaidOnStretcher => {
            // Lifted off the ground in its clothes, then let down onto the canvas, which takes
            // it with a creak of its poles.
            rec.take(&mut m.foley, "cloth", LOAD_LIFT_AT, CLOTH_RMS, 0.5);
            rec.take(
                &mut m.foley,
                "cloth",
                LOAD_UP_AT + 0.7,
                CLOTH_RMS * 0.7,
                0.4,
            );
            body_down(&mut m.foley, &mut rec, &mut rng, LAID_DOWN_AT, 0.45);
            poles_creak(&mut m.foley, &mut rec, &mut rng, LAID_DOWN_AT + 0.06, 0.8);
            LOAD_S
        }
        Rescue::Creak => {
            let amp = rng.range(0.6, 1.0);
            poles_creak(&mut m.foley, &mut rec, &mut rng, 0.0, amp);
            if rng.chance(0.4) {
                rec.take(&mut m.foley, "cloth", 0.4, CLOTH_RMS * 0.6, 0.4);
            }
            CREAK_EVERY_S as f32 + 0.3
        }
        Rescue::SetDownStretcher { front } => {
            if front {
                poles_creak(&mut m.foley, &mut rec, &mut rng, 0.4, 1.0);
                // The poles' feet on the ground, front and back.
                for (k, t) in [STRETCHER_DOWN_AT, STRETCHER_DOWN_AT + 0.09]
                    .into_iter()
                    .enumerate()
                {
                    m.foley.strike(
                        t,
                        0.004,
                        0.16 / (k + 1) as f32,
                        modes(
                            fs,
                            rng.range(240.0, 320.0),
                            &[(1.0, 0.04, 1.0), (2.7, 0.02, 0.5), (5.1, 0.01, 0.3)],
                        ),
                    );
                }
            }
            breath(&mut m, 1.2, 0.024);
            SET_DOWN_S + 0.4
        }
    };
    m.len = len;
    m.foley.last(len);
    m
}

/// What goes on, by who: when its next is due.
#[derive(Resource, Default)]
pub struct Rescuing {
    next: HashMap<Entity, f64>,
    /// Draggers' last places, for their speed, and their hitches so far.
    dragged: HashMap<Entity, (DVec3, u32)>,
    played: u64,
}

/// The hurt dragged, turned, helped up and carried on stretchers, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn rescue_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut triggers: MessageReader<AnimationTrigger>,
    people: Query<(Entity, &GlobalTransform, Option<&AnimationParams>)>,
    looks: Looks,
    mut state: ResMut<Rescuing>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let dt = time.delta_secs().max(1e-3);
    let st = &mut *state;
    let running = audio.is_running() && settings.rescue;
    let mut moments: Vec<(Entity, Rescue, DVec3)> = Vec::new();
    for t in triggers.read() {
        let Ok((e, at, params)) = people.get(t.entity) else {
            continue;
        };
        let front = params.is_none_or(|p| p.get("stretcher_end") < 0.5);
        let what = match t.name.as_str() {
            "grab_to_drag" => Rescue::Grab,
            "let_go_drag" => Rescue::LetGo,
            "roll_over" => Rescue::RollOver,
            "help_up" => Rescue::HelpUp,
            "helped_up" => Rescue::HelpedUp,
            "lift_stretcher" => Rescue::LiftStretcher { front },
            "set_down_stretcher" => Rescue::SetDownStretcher { front },
            "load_stretcher" => Rescue::LoadStretcher { front },
            "laid_on_stretcher" => Rescue::LaidOnStretcher,
            "come_to_sitting" => Rescue::ComeToSitting,
            "bind_leg" => Rescue::BindLeg,
            // Lying flat (NPC AI's hurt, tended where they fell): the same clips rerooted.
            "leg_bound" | "leg_bound_downed" => Rescue::LegBound,
            "give_drink" => Rescue::GiveDrink,
            "drink_given" | "drink_given_downed" => Rescue::DrinkGiven,
            "strip_cloak" => Rescue::StripCloak,
            "pat_down" => Rescue::PatDown,
            "tie_wrists" => Rescue::TieWrists,
            _ => continue,
        };
        // What goes on starts a while after the clip that begins it.
        match what {
            Rescue::Grab => {
                st.next.insert(e, now + f64::from(GRAB_S) - 0.2);
            }
            Rescue::HelpedUp => {
                st.next.insert(e, now + f64::from(HELP_UP_S) + 0.4);
            }
            Rescue::LiftStretcher { .. } => {
                st.next.insert(e, now + f64::from(LIFT_STRETCHER_S) + 0.3);
            }
            _ => {}
        }
        moments.push((e, what, at.translation() + DVec3::Y * 0.9));
    }
    let ears = audio.listener_position();
    // What goes on: (distance, who, what, where).
    let mut going: [Vec<(f64, Entity, DVec3, f32)>; 3] = Default::default();
    let mut moving: Vec<Entity> = Vec::new();
    for (e, t, p) in &people {
        let Some(p) = p else { continue };
        let at = t.translation();
        let d = at.distance(ears);
        if p.get("dragging_body") > 0.5 {
            let (last, _) = st.dragged.entry(e).or_insert((at, 0));
            let speed = (at.distance(*last) as f32 / dt).min(3.0);
            *last = at;
            moving.push(e);
            going[0].push((d, e, at + DVec3::Y * 0.3, speed));
        } else if p.get("supported") > 0.5 {
            going[1].push((d, e, at + DVec3::Y * 1.0, 0.0));
        } else if p.get("carrying_stretcher") > 0.5 && p.get("stretcher_end") < 0.5 {
            going[2].push((d, e, at + DVec3::Y * 0.9, 0.0));
        }
    }
    st.dragged.retain(|e, _| moving.contains(e));
    let mut on: Vec<Entity> = Vec::new();
    for (kind, list) in going.iter_mut().enumerate() {
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
        list.truncate(MOST_GOING);
        for &(_, e, at, speed) in list.iter() {
            on.push(e);
            let every = [DRAG_EVERY_S, SUPPORTED_EVERY_S, CREAK_EVERY_S][kind];
            let next = st.next.entry(e).or_insert(now + 0.3);
            if now < *next {
                continue;
            }
            let what = match kind {
                0 => {
                    if speed < DRAG_STILL_MS {
                        continue;
                    }
                    let hitch = st.dragged.get_mut(&e).map_or(0, |h| {
                        h.1 += 1;
                        h.1
                    });
                    Rescue::Drag {
                        speed,
                        breath: hitch.is_multiple_of(2),
                    }
                }
                1 => Rescue::Supported,
                _ => Rescue::Creak,
            };
            *next = now + every;
            moments.push((e, what, at));
        }
    }
    st.next.retain(|e, t| on.contains(e) || *t > now);
    if !running {
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (e, what, p) in moments {
        if p.distance(ears) > f64::from(RESCUE_M) {
            continue;
        }
        st.played += 1;
        let seed = 0x5245_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let m = rescue_sound(fs, what, seed, look_of(&looks, e), &mut recordings, wait);
        let id = audio.play(m, PlayOptions::at(p).range(1.5, RESCUE_M).reverb(0.25));
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: what.cue().into(),
                loudness: 0.4,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    fn rms(what: Rescue) -> (f32, f32) {
        let mut recordings = Recordings::default();
        let mut m = rescue_sound(FS, what, 7, None, &mut recordings, false);
        let len = m.len;
        let mut buf = vec![0.0; (len * FS) as usize + 4_800];
        let n = m.fill(&mut buf);
        let x = &buf[..n];
        (
            (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt(),
            len,
        )
    }

    #[test]
    fn every_rescue_moment_sounds_without_recordings_and_fits_its_clip() {
        for (what, clip) in [
            (Rescue::Grab, GRAB_S),
            (Rescue::LetGo, LET_GO_S),
            (Rescue::RollOver, ROLL_OVER_S),
            (Rescue::HelpUp, HELP_UP_S),
            (Rescue::HelpedUp, HELP_UP_S),
            (Rescue::LiftStretcher { front: true }, LIFT_STRETCHER_S),
            (Rescue::SetDownStretcher { front: true }, SET_DOWN_S),
            (Rescue::LoadStretcher { front: true }, LOAD_S),
            (Rescue::LoadStretcher { front: false }, LOAD_S),
            (Rescue::LaidOnStretcher, LOAD_S),
            (Rescue::ComeToSitting, SIT_UP_S),
            (Rescue::BindLeg, BIND_LEG_S),
            (Rescue::LegBound, BIND_LEG_S),
            (Rescue::GiveDrink, DRINK_S),
            (Rescue::DrinkGiven, DRINK_S),
            (Rescue::StripCloak, STRIP_S),
            (Rescue::PatDown, PAT_DOWN_S),
            (Rescue::TieWrists, TIE_S),
        ] {
            let (r, len) = rms(what);
            assert!(r > 1e-4, "{what:?} silent");
            assert!(len >= clip && len < clip + 1.0, "{what:?}: {len}");
        }
        // A faster drag scrapes louder.
        let slow = rms(Rescue::Drag {
            speed: 0.25,
            breath: false,
        })
        .0;
        let fast = rms(Rescue::Drag {
            speed: 0.7,
            breath: false,
        })
        .0;
        assert!(fast > slow * 1.5, "{slow} {fast}");
    }

    #[test]
    fn a_dragged_body_has_real_scrapes() {
        let cuts: Vec<_> = takes()
            .iter()
            .filter(|t| t.species == "body_drag")
            .flat_map(|t| t.cuts.iter())
            .collect();
        assert!(cuts.len() >= 12, "{} cuts", cuts.len());
        // Each hitch plays at most DRAG_EVERY_S + 0.25 of a cut: they are at least that long.
        assert!(
            cuts.iter()
                .all(|c| c.end - c.start >= DRAG_EVERY_S as f32 + 0.25)
        );
        assert!(takes().iter().all(|t| t.file.starts_with("audio/")));
    }
}
