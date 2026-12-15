//! Shop fronts (the NPC AI's shops): the shutter let down into a stall-board in the morning,
//! the wares laid out on it, a buyer served over it, the takings, and all of it put away again.
//!
//! * **Opening** (trigger `open_shutter` on the keeper, 1.4 s): the bar lifted, the lower
//!   shutter swung down on its iron hinges with a creak and landing on its brackets with a
//!   wooden knock (1.0 s in), the upper half propped up over it as a pent.
//! * **Laying out** (trigger `lay_out`, 2.0 s, down at 1.05 s): the ware set on the board,
//!   heard as what it is: loaves thudding softly, a bolt of cloth flopped down, candles
//!   clattering in their bundle, pots clinking, a pair of shoes knocked down, a cheese's heavy
//!   thud, fish and meat slapped wet onto the wood, greens rustling, baskets creaking.
//! * **Serving** (trigger `serve_board`, 4.5 s): the last piece laid picked up (1.0 s), wrapped
//!   or tied as its ware is (cloth folded, a parcel tied with string, a pot in straw, bread
//!   handed bare), and handed over (2.7 s); then the pennies counted into the keeper's palm
//!   at the buyer (story event `buy`: the buyer the actor, the keeper the target, the ware the
//!   item), fewer for bread, more for shoes.
//! * **Taking in** (trigger `take_in` while the board has wares on it, 2.0 s): each lifted off
//!   with a slide over the wood and into the arms. With none out, `take_in` is the washing's.
//! * **Shutting** (trigger `close_shutter`, 1.4 s): the pent let down, the board swung up
//!   creaking and shut against the frame with a bang, and the bar dropped across.
//!
//! * **A market stall's sale** (trigger `hand_over` on the stallholder, with the market's story
//!   event `bought` naming the ware, the stallholder its target): the piece picked off the
//!   trestle, wrapped as its ware is and handed across; the market heard the pennies already
//!   (`market.rs`). The market sells eggs (bedded in straw, the shells clicking), nails (a twist
//!   of them chinking in a paper), ale (the jug knocked down, the ale slopping), firewood (a
//!   bundle's sticks clattering) and herbs (as greens) besides the shops' wares.
//!
//! The ware is the shop's (story events `shop_open`, `shop_shut`, `browse` and `buy` name it);
//! the board's count follows the animation's, so `take_in` goes to whichever it is.
//!
//! From recordings where the takes are in (`assets/audio/shops.json` and the table, haul,
//! belongings, crafting and laundry takes), synthesized otherwise.

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::AnimationTrigger;

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::market::Stall;
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// The shutter heard within this, m.
pub const SHUTTER_M: f32 = 45.0;
/// Laying out and taking in heard within this, m.
pub const LAY_M: f32 = 20.0;
/// A sale heard within this, m.
pub const SERVE_M: f32 = 16.0;
/// The board lands on its brackets (or the shutter shuts) this far in, s (Animation's
/// `SHUTTER_DONE`); the whole move lasts `SHUTTER_S`.
pub const SHUTTER_DONE: f32 = 1.0;
pub const SHUTTER_S: f32 = 1.4;
/// A ware comes down on the board (or up off it) this far into laying out, s (Animation's
/// `LAID`).
pub const LAID_S: f32 = 1.05;
/// Serving: the piece picked up, then handed over, s in (Animation's `BOARD_PIECE_HELD`).
pub const PICKED_S: f32 = 0.95;
pub const HANDED_S: f32 = 2.7;
/// A market sale: the piece lifted off the trestle, wrapped from, and in the buyer's hands, s
/// into `hand_over` (Animation's `WARE_HELD`).
pub const HAND_PICKED_S: f32 = 0.42;
pub const HAND_WRAP_S: f32 = 0.55;
pub const HAND_S: f32 = 1.3;
/// The pennies go into the keeper's palm this long after the ware is handed, s.
const PAID_AFTER_S: f32 = 0.35;
/// The board holds this many pieces at most (Animation's).
const BOARD_MOST: u8 = 3;

/// Recorded takes: `shutter_open` and `shutter_shut` (a wooden shutter or hatch swung open or
/// shut), `board_down` (a heavy board set down on wood), `pots` (crockery set down, clinking),
/// `wicker` (a basket handled), `parcel` (paper or cloth wrapped and tied), `loaf` (bread or a
/// soft heavy thing set down on a table).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/shops.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/shops.json: {e}");
                Vec::new()
            })
    })
}

/// What a shop sells (the NPC AI's `Ware`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Goods {
    Bread,
    Cloth,
    Candles,
    Pots,
    Shoes,
    Cheese,
    Fish,
    Meat,
    Greens,
    Baskets,
    Eggs,
    Nails,
    Ale,
    Firewood,
}

impl Goods {
    pub const ALL: [Goods; 14] = [
        Goods::Bread,
        Goods::Cloth,
        Goods::Candles,
        Goods::Pots,
        Goods::Shoes,
        Goods::Cheese,
        Goods::Fish,
        Goods::Meat,
        Goods::Greens,
        Goods::Baskets,
        Goods::Eggs,
        Goods::Nails,
        Goods::Ale,
        Goods::Firewood,
    ];

    /// From a story event's item.
    pub fn of(item: &str) -> Option<Goods> {
        Some(match item {
            "bread" => Goods::Bread,
            "cloth" => Goods::Cloth,
            "candles" => Goods::Candles,
            "pots" => Goods::Pots,
            "shoes" => Goods::Shoes,
            "cheese" => Goods::Cheese,
            "fish" => Goods::Fish,
            "meat" => Goods::Meat,
            "greens" => Goods::Greens,
            "baskets" => Goods::Baskets,
            "eggs" => Goods::Eggs,
            "nails" => Goods::Nails,
            "ale" => Goods::Ale,
            "firewood" => Goods::Firewood,
            _ => return None,
        })
    }

    /// From a market stall's ware (the NPC AI's `market::ware`): herbs as greens, a stall of
    /// this and that as a parcel in cloth.
    pub fn of_market(ware: &str) -> Goods {
        Goods::of(ware).unwrap_or(match ware {
            "herbs" => Goods::Greens,
            _ => Goods::Cloth,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Goods::Bread => "bread",
            Goods::Cloth => "cloth",
            Goods::Candles => "candles",
            Goods::Pots => "pots",
            Goods::Shoes => "shoes",
            Goods::Cheese => "cheese",
            Goods::Fish => "fish",
            Goods::Meat => "meat",
            Goods::Greens => "greens",
            Goods::Baskets => "baskets",
            Goods::Eggs => "eggs",
            Goods::Nails => "nails",
            Goods::Ale => "ale",
            Goods::Firewood => "firewood",
        }
    }

    /// The pennies it costs, counted out.
    pub fn pennies(self) -> f32 {
        match self {
            Goods::Bread | Goods::Eggs | Goods::Firewood => 1.0,
            Goods::Nails | Goods::Ale => 2.0,
            Goods::Greens | Goods::Fish | Goods::Candles | Goods::Cheese => 2.0,
            Goods::Meat | Goods::Pots | Goods::Baskets => 3.0,
            Goods::Cloth => 5.0,
            Goods::Shoes => 6.0,
        }
    }
}

/// One moment at a shop front.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Front {
    Open,
    Shut,
    Lay(Goods),
    Take(Goods),
    Serve(Goods),
    /// A market stallholder's sale handed across the trestle.
    Hand(Goods),
    /// The pennies for a sale, this many.
    Paid(f32),
}

impl Front {
    fn cue(self) -> String {
        match self {
            Front::Open => "shop.open".into(),
            Front::Shut => "shop.shut".into(),
            Front::Lay(g) => format!("shop.lay.{}", g.name()),
            Front::Take(g) => format!("shop.take.{}", g.name()),
            Front::Serve(g) => format!("shop.serve.{}", g.name()),
            Front::Hand(g) => format!("market.hand.{}", g.name()),
            Front::Paid(_) => "shop.paid".into(),
        }
    }

    /// Heard within this, m.
    pub fn reach(self) -> f32 {
        match self {
            Front::Open | Front::Shut => SHUTTER_M,
            Front::Lay(_) | Front::Take(_) => LAY_M,
            Front::Serve(_) | Front::Hand(_) | Front::Paid(_) => SERVE_M,
        }
    }

    fn gain_db(self) -> f32 {
        match self {
            Front::Open | Front::Shut => 1.0,
            Front::Serve(_) | Front::Hand(_) => 4.0,
            Front::Take(_) => 2.0,
            _ => 0.0,
        }
    }
}

/// The shutter's iron hinges: a slow, low groan.
pub(crate) fn hinge(f: &mut Foley, rng: &mut Noise, at: f32, len: f32, force: f32) {
    let fs = f.fs;
    let hz = rng.range(700.0, 1_100.0);
    let rate = rng.range(35.0, 60.0);
    f.squeal(
        at,
        (len * rate) as u32,
        rate,
        force,
        modes(
            fs,
            hz,
            &[(1.0, 0.04, 1.0), (1.93, 0.03, 0.6), (3.1, 0.02, 0.3)],
        ),
    );
}

/// The board meeting wood: a big, dull knock with the frame answering.
pub(crate) fn board_knock(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, amp: f32) {
    if rec.take(f, "board_down", at, 0.05 * amp, 0.6) {
        return;
    }
    let fs = f.fs;
    f.strike(
        at,
        0.003,
        0.6 * amp,
        modes(
            fs,
            rng.range(140.0, 190.0),
            &[
                (1.0, 0.09, 1.0),
                (2.3, 0.05, 0.5),
                (3.7, 0.03, 0.35),
                (6.2, 0.015, 0.2),
            ],
        ),
    );
    f.burst(at, 0.05, Biquad::lowpass(fs, 900.0, 0.7), 0.12 * amp, 0.002);
}

/// A small wooden tap: the bar, the prop, a latch.
pub(crate) fn tap(f: &mut Foley, rng: &mut Noise, at: f32, amp: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.001,
        0.25 * amp,
        modes(
            fs,
            rng.range(500.0, 800.0),
            &[(1.0, 0.03, 1.0), (2.6, 0.02, 0.4), (4.4, 0.01, 0.2)],
        ),
    );
}

/// The shutter swung open: the recorded swing, else the hinge and the landing.
fn shutter_open(f: &mut Foley, rng: &mut Noise, rec: &mut Rec) {
    // The bar lifted out of its staples.
    tap(f, rng, 0.08, 0.7);
    if rec.take(f, "shutter_open", 0.2, 0.035, SHUTTER_DONE) {
        board_knock(f, rng, rec, SHUTTER_DONE, 0.6);
    } else {
        hinge(f, rng, 0.25, SHUTTER_DONE - 0.3, 0.08);
        board_knock(f, rng, rec, SHUTTER_DONE, 1.0);
    }
    // The pent propped up over it.
    hinge(f, rng, SHUTTER_DONE + 0.08, 0.2, 0.04);
    tap(f, rng, SHUTTER_DONE + 0.32, 0.6);
}

/// The shutter swung shut: the pent down, the board up and banged against the frame, the bar.
fn shutter_shut(f: &mut Foley, rng: &mut Noise, rec: &mut Rec) {
    tap(f, rng, 0.05, 0.5);
    if rec.take(f, "shutter_shut", 0.15, 0.035, SHUTTER_DONE + 0.3) {
        // The take carries its own bang.
    } else {
        hinge(f, rng, 0.15, SHUTTER_DONE - 0.2, 0.08);
        board_knock(f, rng, rec, SHUTTER_DONE, 1.2);
    }
    // The bar dropped across.
    tap(f, rng, SHUTTER_DONE + 0.28, 1.0);
    tap(f, rng, SHUTTER_DONE + 0.33, 0.4);
}

/// A soft weight set on the board: loaves, a cheese, a sack.
fn soft(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, amp: f32) {
    if rec.take(f, "loaf", at, 0.05 * amp, 0.35) || rec.take(f, "sack_drop", at, 0.04 * amp, 0.35) {
        return;
    }
    let fs = f.fs;
    f.burst(
        at,
        0.07,
        Biquad::lowpass(fs, rng.range(450.0, 700.0), 0.7),
        0.25 * amp,
        0.004,
    );
    f.strike(
        at,
        0.006,
        0.15 * amp,
        modes(
            fs,
            rng.range(160.0, 220.0),
            &[(1.0, 0.04, 1.0), (2.4, 0.02, 0.3)],
        ),
    );
}

/// Cloth: a fold, a flop, a rustle.
fn cloth(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, len: f32, amp: f32) {
    if rec.take(f, "cloth", at, 0.04 * amp, len) || rec.take(f, "flap", at, 0.03 * amp, len) {
        return;
    }
    let fs = f.fs;
    let b = f.burst(
        at,
        len,
        Biquad::bandpass(fs, rng.range(1_800.0, 3_000.0), 0.6),
        0.05 * amp,
        len * 0.3,
    );
    b.grains = 0.4;
    b.wobble = 3.0 / len.max(0.1);
}

/// Paper or cloth wrapped round and tied: rustles and a tug of string.
fn wrap(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, len: f32) {
    if !rec.take(f, "parcel", at, 0.015, len) {
        let fs = f.fs;
        for k in 0..3 {
            let t = at + k as f32 * len / 3.0 + rng.range(0.0, 0.1);
            let b = f.burst(
                t,
                len / 3.5,
                Biquad::bandpass(fs, rng.range(2_500.0, 4_500.0), 0.7),
                0.05,
                0.02,
            );
            b.grains = 0.7;
        }
    }
    // The string pulled tight.
    let fs = f.fs;
    let b = f.burst(
        at + len - 0.12,
        0.1,
        Biquad::bandpass(fs, 1_400.0, 2.0),
        0.04,
        0.01,
    );
    b.glide = Some((1_200.0, 1_900.0, 2.0));
}

/// Fired clay knocking on wood and on each other.
fn clink(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, n: usize, amp: f32) {
    if rec.take(f, "pots", at, 0.02 * amp, 0.6)
        || rec.take(f, "bowl_down", at, 0.05 * amp, 0.5)
        || rec.take(f, "cup_down", at, 0.05 * amp, 0.5)
    {
        return;
    }
    let fs = f.fs;
    for k in 0..n {
        f.strike(
            at + k as f32 * rng.range(0.07, 0.16),
            0.0006,
            rng.range(0.12, 0.22) * amp,
            modes(
                fs,
                rng.range(900.0, 1_600.0),
                &[
                    (1.0, 0.12, 1.0),
                    (2.32, 0.08, 0.5),
                    (4.1, 0.05, 0.3),
                    (5.9, 0.03, 0.2),
                ],
            ),
        );
    }
}

/// Wicker creaking as it is handled, then a light knock.
pub(crate) fn wicker(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, amp: f32) {
    if !rec.take(f, "wicker", at - 0.2, 0.04 * amp, 0.6) {
        let fs = f.fs;
        let rate = rng.range(120.0, 200.0);
        f.squeal(
            at - 0.25,
            (0.25 * rate) as u32,
            rate,
            0.03 * amp,
            modes(
                fs,
                rng.range(1_800.0, 2_600.0),
                &[(1.0, 0.01, 1.0), (1.6, 0.008, 0.6), (2.7, 0.006, 0.3)],
            ),
        );
        let b = f.burst(
            at - 0.25,
            0.3,
            Biquad::bandpass(fs, 3_500.0, 0.8),
            0.025 * amp,
            0.05,
        );
        b.grains = 0.9;
    }
    tap(f, rng, at, 0.35 * amp);
}

/// A wet weight slapped onto the wood: fish, meat.
fn slap(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, heavy: bool, amp: f32) {
    let amp = amp * if heavy { 1.2 } else { 0.8 };
    if rec.take(f, "flesh", at, 0.05 * amp, 0.35) {
        return;
    }
    let fs = f.fs;
    f.burst(
        at,
        0.05,
        Biquad::bandpass(fs, rng.range(700.0, 1_200.0), 0.6),
        0.25 * amp,
        0.001,
    );
    let b = f.burst(
        at + 0.01,
        0.12,
        Biquad::bandpass(fs, 2_200.0, 0.8),
        0.05 * amp,
        0.005,
    );
    b.grains = 0.6;
}

/// Wax candles in their bundle: a dry clatter of thin sticks.
fn candles(f: &mut Foley, rng: &mut Noise, at: f32, amp: f32) {
    let fs = f.fs;
    for _ in 0..6 {
        let t = at + rng.range(0.0, 0.08);
        f.strike(
            t,
            0.0005,
            rng.range(0.03, 0.08) * amp,
            modes(
                fs,
                rng.range(1_200.0, 2_200.0),
                &[(1.0, 0.012, 1.0), (2.8, 0.008, 0.4)],
            ),
        );
    }
}

/// Leather soles knocked down, the pair.
fn shoes(f: &mut Foley, rng: &mut Noise, at: f32, amp: f32) {
    let fs = f.fs;
    for k in 0..2 {
        let t = at + k as f32 * rng.range(0.12, 0.2);
        f.strike(
            t,
            0.0015,
            rng.range(0.25, 0.35) * amp,
            modes(
                fs,
                rng.range(300.0, 420.0),
                &[(1.0, 0.025, 1.0), (2.2, 0.015, 0.5), (3.6, 0.01, 0.3)],
            ),
        );
    }
}

/// Greens: leaves rustling and a soft bundle down.
fn greens(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, amp: f32) {
    if !rec.take(f, "straw", at - 0.15, 0.03 * amp, 0.4) {
        let fs = f.fs;
        let b = f.burst(
            at - 0.2,
            0.35,
            Biquad::bandpass(fs, rng.range(3_000.0, 5_000.0), 0.7),
            0.04 * amp,
            0.06,
        );
        b.grains = 0.8;
    }
    soft(f, rng, rec, at, 0.4 * amp);
}

/// A ware coming down on the board (`amp` 1) or lifted off it (smaller).
fn ware_down(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, goods: Goods, at: f32, amp: f32) {
    match goods {
        Goods::Bread => {
            // A few loaves, one after another.
            for k in 0..3 {
                let t = at + k as f32 * rng.range(0.16, 0.24);
                soft(f, rng, rec, t, 0.55 * amp);
            }
        }
        Goods::Cloth => {
            cloth(f, rng, rec, at - 0.15, 0.4, amp);
            soft(f, rng, rec, at, 0.6 * amp);
        }
        Goods::Candles => candles(f, rng, at, amp),
        Goods::Pots => clink(f, rng, rec, at, 3, amp),
        Goods::Shoes => shoes(f, rng, at, amp),
        Goods::Cheese => soft(f, rng, rec, at, 1.1 * amp),
        Goods::Fish => slap(f, rng, rec, at, false, amp),
        Goods::Meat => slap(f, rng, rec, at, true, amp),
        Goods::Greens => greens(f, rng, rec, at, amp),
        Goods::Baskets => wicker(f, rng, rec, at, amp),
        Goods::Eggs => eggs(f, rng, rec, at, amp),
        Goods::Nails => nails(f, rng, rec, at, amp),
        Goods::Ale => ale(f, rng, rec, at, amp),
        Goods::Firewood => sticks(f, rng, rec, at, amp),
    }
}

/// Eggs in their straw: a soft bed down, and the shells clicking against each other.
fn eggs(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, amp: f32) {
    soft(f, rng, rec, at, 0.3 * amp);
    let fs = f.fs;
    for k in 0..3 {
        f.strike(
            at + 0.03 + k as f32 * rng.range(0.05, 0.11),
            0.0003,
            rng.range(0.02, 0.04) * amp,
            modes(
                fs,
                rng.range(2_600.0, 3_600.0),
                &[(1.0, 0.008, 1.0), (2.3, 0.005, 0.4)],
            ),
        );
    }
}

/// A twist of nails: iron chinking on iron.
fn nails(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, amp: f32) {
    if rec.take(f, "nails", at, 0.025 * amp, 0.5) {
        return;
    }
    let fs = f.fs;
    for _ in 0..7 {
        f.strike(
            at + rng.range(0.0, 0.12),
            0.0003,
            rng.range(0.02, 0.05) * amp,
            modes(
                fs,
                rng.range(3_000.0, 5_200.0),
                &[(1.0, 0.04, 1.0), (2.6, 0.025, 0.5), (4.9, 0.015, 0.3)],
            ),
        );
    }
    tap(f, rng, at, 0.15 * amp);
}

/// A jug of ale knocked down on the wood, the ale slopping in it.
fn ale(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, amp: f32) {
    let fs = f.fs;
    if !rec.take(f, "jug_down", at - 0.03, 0.035 * amp, 0.5) {
        jug_knock(f, rng, at, amp);
    }
    if !rec.take(f, "bucket_slosh", at + 0.02, 0.012 * amp, 0.4) {
        let b = f.burst(
            at + 0.02,
            0.35,
            Biquad::bandpass(fs, rng.range(450.0, 700.0), 1.2),
            0.04 * amp,
            0.03,
        );
        b.grains = 0.85;
        b.wobble = 8.0;
    }
}

/// An earthenware jug knocked down on wood, synthesized.
fn jug_knock(f: &mut Foley, rng: &mut Noise, at: f32, amp: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.002,
        0.22 * amp,
        modes(
            fs,
            rng.range(420.0, 560.0),
            &[(1.0, 0.07, 1.0), (2.2, 0.04, 0.4), (3.7, 0.025, 0.2)],
        ),
    );
    tap(f, rng, at, 0.25 * amp);
}

/// A bundle of firewood: a dull thump and the sticks clattering on each other.
fn sticks(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, amp: f32) {
    if rec.take(f, "firewood", at - 0.03, 0.05 * amp, 0.8) {
        return;
    }
    let fs = f.fs;
    f.strike(
        at,
        0.004,
        0.5 * amp,
        modes(
            fs,
            rng.range(150.0, 210.0),
            &[(1.0, 0.05, 1.0), (2.1, 0.03, 0.4)],
        ),
    );
    for _ in 0..5 {
        f.strike(
            at + rng.range(0.01, 0.15),
            0.001,
            rng.range(0.08, 0.16) * amp,
            modes(
                fs,
                rng.range(500.0, 900.0),
                &[(1.0, 0.03, 1.0), (2.5, 0.018, 0.4), (4.2, 0.01, 0.2)],
            ),
        );
    }
}

/// A piece slid over the boards as it is taken up.
pub(crate) fn slide(f: &mut Foley, rng: &mut Noise, at: f32, len: f32) {
    let fs = f.fs;
    let b = f.burst(
        at,
        len,
        Biquad::bandpass(fs, rng.range(600.0, 1_000.0), 0.8),
        0.05,
        len * 0.3,
    );
    b.grains = 0.5;
}

/// One shop-front moment, and how long it lasts (s).
pub(crate) fn shop_sound(
    fs: f32,
    front: Front,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> (Foley, f32) {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5348_4f50));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4655_4f4e),
    };
    let len = match front {
        Front::Open => {
            shutter_open(&mut f, &mut rng, &mut rec);
            SHUTTER_S + 0.5
        }
        Front::Shut => {
            shutter_shut(&mut f, &mut rng, &mut rec);
            SHUTTER_S + 0.5
        }
        Front::Lay(g) => {
            ware_down(&mut f, &mut rng, &mut rec, g, LAID_S, 1.0);
            LAID_S + 0.8
        }
        Front::Take(g) => {
            slide(&mut f, &mut rng, LAID_S - 0.15, 0.2);
            ware_down(&mut f, &mut rng, &mut rec, g, LAID_S + 0.05, 0.45);
            LAID_S + 0.7
        }
        Front::Serve(g) => {
            // The last piece picked up ...
            slide(&mut f, &mut rng, PICKED_S - 0.1, 0.15);
            ware_down(&mut f, &mut rng, &mut rec, g, PICKED_S + 0.05, 0.35);
            // ... wrapped as its ware is ...
            let wrap_at = PICKED_S + 0.35;
            let wrap_len = HANDED_S - wrap_at - 0.15;
            wrap_ware(&mut f, &mut rng, &mut rec, g, wrap_at, wrap_len);
            // ... and handed over the board.
            cloth(&mut f, &mut rng, &mut rec, HANDED_S - 0.05, 0.2, 0.5);
            HANDED_S + 0.4
        }
        Front::Hand(g) => {
            // Picked off the trestle, wrapped, handed across.
            slide(&mut f, &mut rng, HAND_PICKED_S - 0.1, 0.15);
            ware_down(&mut f, &mut rng, &mut rec, g, HAND_PICKED_S + 0.03, 0.35);
            wrap_ware(
                &mut f,
                &mut rng,
                &mut rec,
                g,
                HAND_WRAP_S,
                HAND_S - HAND_WRAP_S - 0.15,
            );
            cloth(&mut f, &mut rng, &mut rec, HAND_S - 0.05, 0.2, 0.35);
            HAND_S + 0.4
        }
        Front::Paid(n) => {
            let coins =
                crate::market::sound(Stall::Paid(n), fs, seed ^ 0x5041_4944, rec.recordings, wait);
            return (coins, 1.5);
        }
    };
    f.last(len + 0.1);
    (f, len)
}

/// A ware wrapped or tied as it is for the buyer, from `wrap_at` for `wrap_len` (s).
fn wrap_ware(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, g: Goods, wrap_at: f32, wrap_len: f32) {
    match g {
        // Bread handed bare, fish and meat in a cloth, a jug or a bundle as it is.
        Goods::Bread | Goods::Baskets | Goods::Ale | Goods::Firewood => {}
        Goods::Cloth | Goods::Fish | Goods::Meat | Goods::Cheese => {
            cloth(f, rng, rec, wrap_at, wrap_len, 0.8);
        }
        Goods::Pots | Goods::Eggs => {
            // Bedded in straw.
            let fs = f.fs;
            if !rec.take(f, "straw", wrap_at, 0.03, wrap_len) {
                let b = f.burst(
                    wrap_at,
                    wrap_len,
                    Biquad::bandpass(fs, 4_000.0, 0.7),
                    0.035,
                    0.1,
                );
                b.grains = 0.85;
            }
        }
        Goods::Candles | Goods::Shoes | Goods::Greens | Goods::Nails => {
            wrap(f, rng, rec, wrap_at, wrap_len);
        }
    }
}

/// A shop's board, as the animation has it.
#[derive(Debug, Clone, Copy, Default)]
struct Board {
    laid: u8,
    goods: Option<Goods>,
}

/// The shop fronts' boards and what they sell, by keeper.
#[derive(Resource, Default)]
pub struct ShopFronts {
    boards: HashMap<Entity, Board>,
    /// Market stallholders and what they sell (from the market's `bought`).
    stalls: HashMap<Entity, Goods>,
    played: u64,
}

impl ShopFronts {
    /// Whether `keeper` has wares out on its board (so a `take_in` is the shop's).
    pub fn has_wares(&self, keeper: Entity) -> bool {
        self.boards.get(&keeper).is_some_and(|b| b.laid > 0)
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn shop_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut stories: MessageReader<StoryEvent>,
    mut triggers: MessageReader<AnimationTrigger>,
    places: Query<&GlobalTransform>,
    mut state: ResMut<ShopFronts>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let st = &mut *state;
    let at = |e: Option<Entity>| e.and_then(|e| places.get(e).ok()).map(|t| t.translation());
    let mut moments: Vec<(DVec3, Front, f32)> = Vec::new();
    // What each shop sells, and its takings.
    for s in stories.read() {
        if s.kind == "bought" {
            // A market sale: what the stall sells, for its `hand_over`.
            if let Some(k) = s.target {
                st.stalls.insert(k, Goods::of_market(&s.item));
            }
            continue;
        }
        let Some(goods) = Goods::of(&s.item) else {
            continue;
        };
        match s.kind.as_str() {
            "shop_open" | "shop_shut" => {
                if let Some(k) = s.actor {
                    st.boards.entry(k).or_default().goods = Some(goods);
                }
            }
            "browse" => {
                if let Some(k) = s.target {
                    st.boards.entry(k).or_default().goods = Some(goods);
                }
            }
            "buy" => {
                // Only a shop's: the hawkers have their own sales.
                let Some(k) = s.target.filter(|k| st.boards.contains_key(k)) else {
                    continue;
                };
                st.boards.entry(k).or_default().goods = Some(goods);
                if let Some(p) = at(s.actor).or(at(Some(k))) {
                    moments.push((p + DVec3::Y, Front::Paid(goods.pennies()), PAID_AFTER_S));
                }
            }
            _ => {}
        }
    }
    for t in triggers.read() {
        let name = t.name.as_str();
        if name == "hand_over" {
            if let (Some(&g), Some(p)) = (st.stalls.get(&t.entity), at(Some(t.entity))) {
                moments.push((p + DVec3::Y * 0.9, Front::Hand(g), 0.0));
            }
            continue;
        }
        if !matches!(
            name,
            "open_shutter" | "close_shutter" | "lay_out" | "serve_board" | "take_in"
        ) {
            continue;
        }
        if name == "take_in" && !st.has_wares(t.entity) {
            continue;
        }
        // Laying out and serving are a shop's only once it has opened (craftspeople lay their
        // work out too, `trades.rs`).
        if matches!(name, "lay_out" | "serve_board") && !st.boards.contains_key(&t.entity) {
            continue;
        }
        let board = st.boards.entry(t.entity).or_default();
        let goods = board.goods.unwrap_or(Goods::Bread);
        let front = match name {
            "open_shutter" => {
                board.laid = 0;
                Front::Open
            }
            "close_shutter" => {
                board.laid = 0;
                Front::Shut
            }
            "lay_out" => {
                board.laid = (board.laid.min(BOARD_MOST - 1)) + 1;
                Front::Lay(goods)
            }
            "serve_board" => {
                board.laid = board.laid.clamp(1, BOARD_MOST) - 1;
                Front::Serve(goods)
            }
            _ => {
                board.laid -= 1;
                Front::Take(goods)
            }
        };
        if let Some(p) = at(Some(t.entity)) {
            moments.push((p + DVec3::Y * 0.9, front, 0.0));
        }
    }
    st.boards.retain(|e, _| places.contains(*e));
    st.stalls.retain(|e, _| places.contains(*e));
    if !audio.is_running() || !settings.shops {
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for (p, front, delay) in moments {
        if p.distance(ears) > f64::from(front.reach()) {
            continue;
        }
        st.played += 1;
        let seed = 0x5348_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let (f, _) = shop_sound(fs, front, seed, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(p)
                .range(1.5, front.reach())
                .gain_db(front.gain_db())
                .reverb(0.2)
                .outdoors()
                .delay(delay),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: front.cue(),
                loudness: if matches!(front, Front::Open | Front::Shut) {
                    0.3
                } else {
                    0.1
                },
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    fn render(front: Front) -> Vec<f32> {
        let mut rec = Recordings::default();
        let (mut f, _) = shop_sound(FS, front, 3, &mut rec, false);
        let mut buf = vec![0.0f32; (5.0 * FS) as usize];
        let n = f.fill(&mut buf);
        buf.truncate(n);
        buf
    }

    fn peak_at(buf: &[f32]) -> f32 {
        buf.iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .map_or(0, |(i, _)| i) as f32
            / FS
    }

    #[test]
    fn every_moment_is_heard_and_none_clip() {
        let mut all = vec![Front::Open, Front::Shut, Front::Paid(3.0)];
        for g in Goods::ALL {
            all.extend([
                Front::Lay(g),
                Front::Take(g),
                Front::Serve(g),
                Front::Hand(g),
            ]);
        }
        for front in all {
            let buf = render(front);
            let peak = buf.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.003 && peak < 0.99, "{front:?} {peak}");
        }
    }

    #[test]
    fn the_board_lands_late_in_the_shutter_and_wares_come_down_when_laid() {
        let open = render(Front::Open);
        let t = peak_at(&open);
        assert!(
            (SHUTTER_DONE - 0.05..SHUTTER_DONE + 0.4).contains(&t),
            "{t}"
        );
        for g in [Goods::Pots, Goods::Cheese, Goods::Shoes] {
            let t = peak_at(&render(Front::Lay(g)));
            assert!((LAID_S - 0.05..LAID_S + 0.5).contains(&t), "{g:?} {t}");
        }
    }

    #[test]
    fn every_ware_has_a_name_it_is_known_by_and_shoes_cost_more_than_bread() {
        for g in Goods::ALL {
            assert_eq!(Goods::of(g.name()), Some(g));
        }
        assert_eq!(Goods::of("milk"), None);
        assert!(Goods::Shoes.pennies() > Goods::Bread.pennies());
    }
}
