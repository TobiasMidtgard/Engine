//! Merchants and prices (G11, engine-design/rpg-gap-plan/merchants-rpg.md): when a shop is
//! open, how it restocks, what a region pays for things, how a merchant's price falls for what
//! they have bought too much of lately, and haggling.
//!
//! * **Hours** ([`Merchant::hours`]): a stall or a shop trades from its opening hour to its
//!   closing one (Skyrim's eight to eight); an inn, a caravan master or a fence any time.
//! * **Restocks** every [`RESTOCK_H`] game hours (Skyrim's 48): the shelf is filled again from
//!   its list and the purse is back to what the merchant keeps ([`Merchant::purse`]), as
//!   Morrowind's and Skyrim's merchants do.
//! * **Regions** ([`MarketDef`], the `market` records): what a kind of goods is worth where.
//!   Food is cheap in the farming Valley and dear at the caravanserai; what the caravans bring
//!   from afar is cheaper on the Bell Road. A merchant's region is their home place's.
//! * **Glut**: each one of a thing sold to a merchant lately takes [`GLUT_FALL`] off what they
//!   pay for the next (down to [`GLUT_FLOOR`]); it wears off by half every [`GLUT_HALF_H`].
//! * **Haggling** (Kingdom Come's): name your price. Within what the merchant will give (more
//!   with Trade, Presence and their liking) they shake on it; past it they meet you half way,
//!   and their patience runs down, faster the further you push. Out of patience they won't
//!   haggle with you for [`SULK_H`] hours. A haggled deal teaches Trade the more you saved.

use std::collections::BTreeMap;

use engine_core::prelude::*;
use engine_world::GameClock;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::{prices_with, push_events};
use crate::items::ItemDef;
use crate::reputation::{self, Opinion, Regions, game_hours};
use crate::stats::Attributes;
use crate::world::Merchant;
use crate::{RpgEvent, RpgRecords, Skills};

/// A merchant fills their shelf and purse again this often (game hours).
pub const RESTOCK_H: f64 = 48.0;
/// Each one of a thing sold to them lately: they pay this much of the last price for the next.
pub const GLUT_FALL: f32 = 0.92;
/// ... but never less than this of the full price.
pub const GLUT_FLOOR: f32 = 0.5;
/// What they bought lately counts half after this many game hours.
pub const GLUT_HALF_H: f64 = 24.0;
/// A fence pays this much of a clean price.
pub const FENCE_CUT: f32 = 0.6;
/// A merchant's patience comes back in full over this many game hours.
pub const PATIENCE_BACK_H: f64 = 6.0;
/// Out of patience, a merchant won't haggle with you for this many game hours.
pub const SULK_H: f64 = 6.0;

/// What goods are worth in a region (a `market` record): by item category, times the item's
/// value, both what you pay and what you are paid.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MarketDef {
    /// The region's name ("the Valley").
    pub id: String,
    /// Category -> times its value.
    pub prices: BTreeMap<String, f32>,
    /// Why, in a line (shown on the trade screen).
    pub about: String,
}

/// The hour in words for a shop's sign ("eight in the morning").
pub fn hour_words(h: f32) -> String {
    let h = h.rem_euclid(24.0);
    let whole = h.floor() as u32;
    let half = h.fract() >= 0.5;
    let n = match whole % 12 {
        0 if whole == 0 => "midnight".to_string(),
        0 => "noon".to_string(),
        k => [
            "", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
            "eleven",
        ][k as usize]
            .to_string(),
    };
    if whole == 0 || whole == 12 {
        return if half { format!("half past {n}") } else { n };
    }
    let part = match whole {
        1..=11 => "in the morning",
        13..=17 => "in the afternoon",
        18..=20 => "in the evening",
        _ => "at night",
    };
    if half {
        format!("half past {n} {part}")
    } else {
        format!("{n} {part}")
    }
}

/// Whether `m` trades at game hour `hour`, and if not, when it opens.
pub fn open_at(m: &Merchant, hour: f64) -> Result<(), f32> {
    let Some([from, to]) = m.hours else {
        return Ok(());
    };
    let h = hour.rem_euclid(24.0) as f32;
    let open = if from <= to {
        (from..to).contains(&h)
    } else {
        h >= from || h < to
    };
    if open { Ok(()) } else { Err(from) }
}

fn clock_hour(world: &World) -> f64 {
    world.get_resource::<GameClock>().map_or(12.0, |c| c.hour())
}

/// What a barred merchant says while the bar lasts (`now` in game hours), if barred.
pub fn barred(m: &Merchant, now: f64) -> Option<String> {
    (now < m.barred_until_h).then(|| {
        if m.barred_why.is_empty() {
            "barred from the market".to_string()
        } else {
            m.barred_why.clone()
        }
    })
}

/// Why `merchant` won't trade now: barred (a market court's ban), or shut, with when they
/// open. Sends [`RpgEvent::Shut`].
pub fn shut(world: &mut World, who: Entity, merchant: Entity) -> Option<String> {
    let now = game_hours(world);
    let m = world.get::<Merchant>(merchant)?;
    let bar = barred(m, now);
    let kind = m.kind.clone();
    let (opens, line) = match &bar {
        Some(why) => (m.hours.map_or(0.0, |h| h[0]), why.clone()),
        None => match open_at(m, clock_hour(world)) {
            Err(opens) => (opens, format!("shut till {}", hour_words(opens))),
            // Open by the hour; the calendar may still shut them (the rest day, a festival).
            Ok(()) => {
                let region = region_of(world, merchant);
                let (why, opens) = crate::calendar::shut_today(world, &kind, &region)?;
                (opens, why)
            }
        },
    };
    let name = world
        .get::<Name>(merchant)
        .map_or("They".to_string(), |n| n.as_str().to_string());
    push_events(
        world,
        vec![RpgEvent::Shut {
            who,
            merchant,
            name,
            opens,
            barred: bar,
        }],
    );
    Some(line)
}

/// Bars `merchant` from trading for `days` game days, saying `why` meanwhile (`days` 0 lifts
/// the bar). Sends [`RpgEvent::Barred`].
pub fn bar(world: &mut World, merchant: Entity, days: f64, why: &str) -> Result<(), String> {
    let now = game_hours(world);
    let name = world
        .get::<Name>(merchant)
        .map_or("They".to_string(), |n| n.as_str().to_string());
    let mut m = world
        .get_mut::<Merchant>(merchant)
        .ok_or("they don't trade")?;
    let lifted = days <= 0.0;
    if lifted {
        m.barred_until_h = 0.0;
        m.barred_why.clear();
    } else {
        m.barred_until_h = now + days * 24.0;
        m.barred_why = why.to_string();
    }
    let why = if lifted {
        String::new()
    } else if why.is_empty() {
        "barred from the market".to_string()
    } else {
        why.to_string()
    };
    push_events(
        world,
        vec![RpgEvent::Barred {
            merchant,
            name,
            days: days.max(0.0),
            why,
            lifted,
        }],
    );
    crate::api::bump(world);
    Ok(())
}

/// Fills the shelf from its list the first time, and again every [`RESTOCK_H`]: the list rolled
/// afresh (a new seed each time) and the purse back to what they keep.
pub fn restock(world: &mut World, m: Entity, buyer: Entity) -> Result<(), String> {
    let level = world.get::<crate::Progress>(buyer).map_or(1, |p| p.level);
    let now = game_hours(world);
    let records = world.resource::<RpgRecords>().clone();
    // Every two days, and on market day at first bell (the calendar's day for it).
    let market_bell = crate::calendar::last_market_bell(world, now);
    let Some(mut merchant) = world.get_mut::<Merchant>(m) else {
        return Err("they don't trade".into());
    };
    let due = !merchant.stocked
        || now - merchant.restocked_h >= RESTOCK_H
        || market_bell.is_some_and(|b| merchant.restocked_h < b);
    if !due {
        return Ok(());
    }
    let again = merchant.stocked;
    merchant.stocked = true;
    merchant.restocked_h = now;
    if merchant.purse == 0 {
        merchant.purse = merchant.chits.max(1);
    }
    if again {
        merchant.chits = merchant.purse;
        merchant.glut.clear();
        if merchant.restock.is_some() {
            merchant.stock.clear();
        }
    }
    if let Some(list) = merchant.restock.clone() {
        let base = if merchant.seed == 0 {
            crate::loot::hash(&list)
        } else {
            merchant.seed
        };
        // A new roll each restock (the first is the merchant's own seed).
        let round = (now / RESTOCK_H).floor() as u64;
        let seed = if again {
            base ^ round.wrapping_mul(0x9e37_79b9_7f4a_7c15)
        } else {
            base
        };
        for (item, n) in crate::loot::roll(&records, &list, level, seed) {
            if records
                .items
                .get(&item)
                .is_some_and(|d| d.category == "money")
            {
                merchant.chits += u64::from(n);
            } else {
                merchant.stock.push(crate::items::Stack::new(&item, n));
            }
        }
    }
    Ok(())
}

/// The region a merchant trades in: theirs if set, else their home place's.
pub fn region_of(world: &World, m: Entity) -> String {
    if let Some(r) = world
        .get::<Merchant>(m)
        .map(|m| m.region.clone())
        .filter(|r| !r.is_empty())
    {
        return r;
    }
    let place = world
        .get::<Opinion>(m)
        .map(|o| o.place.clone())
        .unwrap_or_default();
    world
        .get_resource::<Regions>()
        .and_then(|r| r.of(&place).map(str::to_string))
        .unwrap_or_default()
}

/// What a category is worth in `region`, times its value.
pub fn region_factor(records: &RpgRecords, region: &str, category: &str) -> f32 {
    records
        .markets
        .iter()
        .find(|(id, _)| id.eq_ignore_ascii_case(region))
        .and_then(|(_, d)| d.prices.get(category).copied())
        .unwrap_or(1.0)
}

/// How many of `item` the merchant has bought lately, worn off to now.
pub fn glut(m: &Merchant, item: &str, now_h: f64) -> f32 {
    let n = m.glut.get(item).copied().unwrap_or(0.0);
    let dt = (now_h - m.glut_h).max(0.0);
    n * 0.5f32.powf((dt / GLUT_HALF_H) as f32)
}

fn wear_glut(m: &mut Merchant, now_h: f64) {
    let dt = (now_h - m.glut_h).max(0.0);
    let k = 0.5f32.powf((dt / GLUT_HALF_H) as f32);
    m.glut.retain(|_, n| {
        *n *= k;
        *n > 0.05
    });
    m.glut_h = now_h;
}

/// A merchant's price to `e` for one `item`: what they ask, and what they pay (the region's
/// worth, their glut of it, a fence's cut for stolen goods).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Asking {
    pub buy: u64,
    pub sell: u64,
    /// The region's factor and what glut takes off what they pay.
    pub region: f32,
    pub glut: f32,
}

pub fn asking(world: &World, e: Entity, m: Entity, def: &ItemDef, stolen: bool) -> Asking {
    let (buy, sell, region) = base(world, e, m, def);
    let g = lately(world, m, &def.id);
    let glut_k = GLUT_FALL.powf(g).max(GLUT_FLOOR);
    // A festival's prices (half off at a feast, free ale).
    let kind = world
        .get::<Merchant>(m)
        .map(|m| m.kind.clone())
        .unwrap_or_default();
    let fest = crate::calendar::price_factor(world, &kind, &region_of(world, m), &def.category);
    let buy = if fest == 1.0 {
        buy
    } else {
        (buy as f32 * fest).round() as u64
    };
    Asking {
        buy,
        sell: (sell as f32 * glut_k * fence_cut(world, m, stolen)).floor() as u64,
        region,
        glut: 1.0 - glut_k,
    }
}

/// What `n` of `item` fetch sold together, the `after`-th onward of this deal: each one more
/// they take pays [`GLUT_FALL`] of the last, so a cartload is worth less than its count.
pub fn selling(
    world: &World,
    e: Entity,
    m: Entity,
    def: &ItemDef,
    stolen: bool,
    n: u32,
    after: u32,
) -> u64 {
    let (_, sell, _) = base(world, e, m, def);
    let g = lately(world, m, &def.id) + after as f32;
    let cut = fence_cut(world, m, stolen);
    (0..n)
        .map(|i| {
            let k = GLUT_FALL.powf(g + i as f32).max(GLUT_FLOOR);
            (sell as f32 * k * cut).floor() as u64
        })
        .sum()
}

/// Buy and sell prices of one by the region's worth, before glut and a fence's cut.
fn base(world: &World, e: Entity, m: Entity, def: &ItemDef) -> (u64, u64, f32) {
    let records = world.resource::<RpgRecords>();
    let region = region_factor(records, &region_of(world, m), &def.category);
    let value = ((def.value_chits as f32) * region).round().max(1.0) as u32;
    let (buy, sell) = prices_with(world, e, Some(m), value);
    (buy, sell, region)
}

fn lately(world: &World, m: Entity, item: &str) -> f32 {
    let now = game_hours(world);
    world
        .get::<Merchant>(m)
        .map_or(0.0, |mm| glut(mm, item, now))
}

fn fence_cut(world: &World, m: Entity, stolen: bool) -> f32 {
    if stolen && world.get::<Merchant>(m).is_some_and(|mm| mm.fence) {
        FENCE_CUT
    } else {
        1.0
    }
}

/// What a merchant just bought (`delta` > 0) adds to their glut of it; what they sold takes
/// from it.
pub fn glut_add(world: &mut World, m: Entity, item: &str, delta: f32) {
    let now = game_hours(world);
    if let Some(mut mm) = world.get_mut::<Merchant>(m) {
        wear_glut(&mut mm, now);
        let n = mm.glut.entry(item.to_string()).or_default();
        *n = (*n + delta).max(0.0);
        if *n <= 0.05 {
            mm.glut.remove(item);
        }
    }
}

/// How far a merchant will come down (or up) for `e`, of the asking price: their Trade and
/// Presence, and the merchant's liking.
pub fn give(world: &World, e: Entity, m: Entity) -> f32 {
    let presence = world.get::<Attributes>(e).map_or(4, |a| a.presence) as f32;
    let trade = world.get::<Skills>(e).map_or(0, |s| s.level("trade")) as f32;
    let liking =
        reputation::trade_terms(world, e, m).map_or(0.0, |(fb, _)| (1.0 - fb).clamp(-0.1, 0.15));
    (0.04 + 0.003 * trade + 0.015 * (presence - 4.0) + liking).clamp(0.02, 0.32)
}

/// A merchant's patience with haggling now (it comes back over [`PATIENCE_BACK_H`]).
pub fn patience(m: &Merchant, now_h: f64) -> f32 {
    (m.patience + ((now_h - m.patience_h).max(0.0) / PATIENCE_BACK_H) as f32).min(1.0)
}

/// What came of an offer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Haggled {
    /// Shaken on: the trade is done at `each`.
    pub deal: bool,
    pub each: u64,
    /// Their price, when they met you part way.
    pub counter: Option<u64>,
    /// Their patience left (0..1).
    pub patience: f32,
    /// Out of patience: they won't haggle for a while.
    pub walked: bool,
    /// What they said.
    pub line: String,
    /// The asking price you haggled from.
    pub ask: u64,
    /// The lucky chit took back an offer that would have made them walk off.
    pub lucky: bool,
}

/// Offers `offer` chits each for `count` of `item` (or asks it, `selling`). Within what the
/// merchant gives, the trade is done at that price; past it they counter half way, and lose
/// patience; out of it they walk off. Errors say why there's no haggling at all.
pub fn haggle(
    world: &mut World,
    e: Entity,
    m: Entity,
    item: &str,
    count: u32,
    offer: u64,
    selling: bool,
) -> Result<Haggled, String> {
    let name = world
        .get::<Name>(m)
        .map_or("The merchant".to_string(), |n| n.as_str().to_string());
    if world.get::<Merchant>(m).is_none() {
        return Err("they don't trade".into());
    }
    if let Some(why) = shut(world, e, m) {
        return Err(why);
    }
    if reputation::trade_terms(world, e, m).is_none() {
        return Err(format!("{name} won't deal with you"));
    }
    restock(world, m, e)?;
    let now = game_hours(world);
    let merchant = world.get::<Merchant>(m).cloned().unwrap_or_default();
    if now < merchant.sulk_until_h {
        return Err(format!("{name} won't haggle with you again today"));
    }
    let def = world.resource::<RpgRecords>().item(item)?.clone();
    let have: u32 = merchant
        .stock
        .iter()
        .filter(|s| s.item == item)
        .map(|s| s.count)
        .sum();
    if !selling && have < count {
        return Err(format!("they have no {} to sell", def.name));
    }
    if selling && !merchant.buys.is_empty() && !merchant.buys.contains(&def.category) {
        return Err(format!("they don't buy {}", def.category));
    }
    let stolen = selling
        && world.get::<crate::Belongings>(e).is_some_and(|b| {
            !b.stacks
                .iter()
                .any(|s| s.item == item && s.worn.is_none() && s.stolen_from.is_none())
        });
    let a = asking(world, e, m, &def, stolen);
    let ask = if selling { a.sell } else { a.buy };
    if ask == 0 {
        return Err("it's worth nothing to them".into());
    }
    let g = give(world, e, m);
    let mut p = patience(&merchant, now);
    let (ask_f, offer_f) = (ask as f32, offer as f32);
    // How far past the asking price, as a share of it.
    let push = if selling {
        offer_f / ask_f - 1.0
    } else {
        1.0 - offer_f / ask_f
    };
    let mut out = Haggled {
        deal: false,
        each: ask,
        counter: None,
        patience: p,
        walked: false,
        line: String::new(),
        ask,
        lucky: false,
    };
    if push <= g + 1e-4 {
        out.deal = true;
        out.each = offer.max(1);
        out.line = if push <= 0.0 {
            format!("{name} takes your price gladly.")
        } else {
            format!("{name} shakes on {} chits.", out.each)
        };
    } else {
        p -= if push <= g * 2.5 {
            0.25 + (push - g)
        } else {
            0.5 + 2.0 * (push - g)
        };
        // A stretch is met half way (no further than they give); an insult not at all.
        let mid = (ask_f + offer_f) * 0.5;
        let insult = push > g * 2.5;
        let counter = if insult {
            ask
        } else if selling {
            mid.min(ask_f * (1.0 + g)).floor() as u64
        } else {
            mid.max(ask_f * (1.0 - g)).ceil() as u64
        };
        // The lucky chit, once a day: the offer that would have ended it is let pass.
        if p <= 0.0 && crate::keepsakes::second_try(world, e, "haggle") {
            p = patience(&merchant, now);
            out.lucky = true;
        }
        if p <= 0.0 {
            out.walked = true;
            out.line = format!("{name} has had enough of your haggling.");
            p = 0.0;
        } else {
            out.counter = Some(counter);
            out.line = if out.lucky {
                format!("{name} turns to go, then thinks better of it. \"{counter}, then.\"")
            } else if insult {
                format!(
                    "\"You insult me. {counter}, and not a chit {}.\"",
                    if selling { "more" } else { "less" }
                )
            } else {
                format!("\"{counter}, and that's fair.\"")
            };
        }
    }
    out.patience = p.max(0.0);
    // A deal the trade itself refuses (no money, nothing to sell) costs no patience.
    if out.deal {
        let res = crate::api::trade_at(world, e, m, item, count, !selling, Some(out.each))?;
        if res.get("ok") == Some(&Value::Bool(false)) {
            return Err(res["why"].as_str().unwrap_or("no deal").to_string());
        }
    }
    if let Some(mut mm) = world.get_mut::<Merchant>(m) {
        mm.patience = out.patience;
        mm.patience_h = now;
        if out.walked {
            mm.sulk_until_h = now + SULK_H;
        }
    }
    if out.deal {
        let saved = if selling {
            out.each.saturating_sub(ask)
        } else {
            ask.saturating_sub(out.each)
        } * u64::from(count);
        if saved > 0 {
            crate::api::teach(
                world,
                e,
                crate::skills::SkillUse::new(e, "trade", saved as f32 * 0.5)
                    .on(format!("haggle:{name}")),
            );
            push_events(
                world,
                vec![RpgEvent::Haggled {
                    who: e,
                    merchant: m,
                    name,
                    item: item.to_string(),
                    saved,
                }],
            );
        }
    }
    Ok(out)
}

/// A merchant as the trade screen and the story see them: region and its line, open or shut
/// and the hours, the hours to their next restock, patience, what they give in a haggle.
pub fn market_json(world: &mut World, e: Entity, m: Entity) -> Value {
    let now = game_hours(world);
    let hour = clock_hour(world);
    let Some(mm) = world.get::<Merchant>(m).cloned() else {
        return json!({"ok": false, "why": "they don't trade"});
    };
    let region = region_of(world, m);
    let about = world
        .resource::<RpgRecords>()
        .markets
        .iter()
        .find(|(id, _)| id.eq_ignore_ascii_case(&region))
        .map(|(_, d)| d.about.clone())
        .unwrap_or_default();
    let open = open_at(&mm, hour);
    let bar = barred(&mm, now);
    json!({
        "region": region,
        "about": about,
        "open": open.is_ok() && bar.is_none(),
        "opens": bar.clone().or_else(|| open.err().map(hour_words)),
        "barred": bar,
        "barred_until_h": if mm.barred_until_h > now { Some(mm.barred_until_h) } else { None },
        "hours": mm.hours.map(|[a, b]| format!("{} till {}", hour_words(a), hour_words(b))),
        "restock_in_h": if mm.stocked { (RESTOCK_H - (now - mm.restocked_h)).max(0.0) } else { 0.0 },
        "patience": patience(&mm, now),
        "sulking": now < mm.sulk_until_h,
        "give": give(world, e, m),
        "fence": mm.fence,
        "chits": mm.chits,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shop_keeps_its_hours_and_the_sign_says_them() {
        let mut m = Merchant {
            hours: Some([8.0, 20.0]),
            ..Default::default()
        };
        assert!(open_at(&m, 9.0).is_ok());
        assert_eq!(open_at(&m, 21.0), Err(8.0));
        assert_eq!(open_at(&m, 3.0), Err(8.0));
        m.hours = Some([18.0, 2.0]);
        assert!(open_at(&m, 23.0).is_ok() && open_at(&m, 1.0).is_ok());
        assert!(open_at(&m, 12.0).is_err());
        m.hours = None;
        assert!(open_at(&m, 3.0).is_ok());
        assert_eq!(hour_words(8.0), "eight in the morning");
        assert_eq!(hour_words(20.0), "eight in the evening");
        assert_eq!(hour_words(22.0), "ten at night");
        assert_eq!(hour_words(12.0), "noon");
        assert_eq!(hour_words(14.5), "half past two in the afternoon");
    }

    #[test]
    fn what_they_bought_lately_wears_off_by_half_a_day() {
        let mut m = Merchant::default();
        m.glut.insert("apple".into(), 8.0);
        m.glut_h = 10.0;
        assert!((glut(&m, "apple", 10.0) - 8.0).abs() < 1e-5);
        assert!((glut(&m, "apple", 34.0) - 4.0).abs() < 1e-4);
        assert!(
            (patience(
                &Merchant {
                    patience: 0.2,
                    patience_h: 0.0,
                    ..Default::default()
                },
                3.0
            ) - 0.7)
                .abs()
                < 1e-5
        );
        assert!(GLUT_FALL.powf(8.0) > GLUT_FLOOR);
    }
}
