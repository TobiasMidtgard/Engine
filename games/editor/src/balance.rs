//! Balance views' sums: a line through items' stats with the ones far off it, a loot list
//! rolled many times, origins' starting wealth. Drawn by [`crate::balance_ui`]; round notes in
//! editor-import.md (Round 31).
//!
//! The line is fitted by least squares in the chart's own space (log value when the chart is
//! logarithmic), the way a stat budget is a curve over item level (World of Warcraft's item
//! budget): an item far from the line gives much more, or much less, than its peers for what it
//! costs. "Far" is more than two standard deviations of the others' distance from the line.

use std::collections::BTreeMap;

use engine_rpg::RpgRecords;
use serde_json::{Map, Value};

/// A straight line `y = slope * x + intercept` and how far points sit from it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    pub slope: f64,
    pub intercept: f64,
    /// The standard deviation of the points' distance from the line.
    pub sigma: f64,
}

impl Fit {
    pub fn at(&self, x: f64) -> f64 {
        self.slope * x + self.intercept
    }
}

/// The least-squares line through points (None with fewer than three, or all at one x).
pub fn fit(points: &[(f64, f64)]) -> Option<Fit> {
    let n = points.len() as f64;
    if points.len() < 3 {
        return None;
    }
    let mx = points.iter().map(|p| p.0).sum::<f64>() / n;
    let my = points.iter().map(|p| p.1).sum::<f64>() / n;
    let sxx: f64 = points.iter().map(|p| (p.0 - mx).powi(2)).sum();
    if sxx <= f64::EPSILON {
        return None;
    }
    let sxy: f64 = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let slope = sxy / sxx;
    let intercept = my - slope * mx;
    let var = points
        .iter()
        .map(|p| (p.1 - (slope * p.0 + intercept)).powi(2))
        .sum::<f64>()
        / (n - 2.0).max(1.0);
    Some(Fit {
        slope,
        intercept,
        sigma: var.sqrt(),
    })
}

/// The points more than `k` standard deviations from the line fitted through the others
/// (each point is left out of its own line, so one wild item can't hide itself), with how far.
pub fn outliers(points: &[(f64, f64)], k: f64) -> Vec<(usize, f64)> {
    let mut out = Vec::new();
    if points.len() < 5 {
        return out;
    }
    for i in 0..points.len() {
        let others: Vec<(f64, f64)> = points
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .map(|(_, p)| *p)
            .collect();
        let Some(f) = fit(&others) else {
            continue;
        };
        if f.sigma <= f64::EPSILON {
            continue;
        }
        let d = (points[i].1 - f.at(points[i].0)) / f.sigma;
        if d.abs() > k {
            out.push((i, d));
        }
    }
    out
}

/// The fields that hold a number in at least `min` of these records, most common first.
pub fn number_fields<'a>(
    rows: impl Iterator<Item = &'a Map<String, Value>>,
    min: usize,
) -> Vec<String> {
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    for r in rows {
        for (k, v) in r {
            if v.is_number() {
                *count.entry(k.clone()).or_default() += 1;
            }
        }
    }
    let mut out: Vec<(String, usize)> = count.into_iter().filter(|(_, n)| *n >= min).collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    out.into_iter().map(|(k, _)| k).collect()
}

/// The loot list's records with the editor's unsaved edits laid over the saved ones, so a
/// simulation shows a change before Save.
pub fn with_drafts(
    records: &engine::world::records::Records,
    drafts: &BTreeMap<(String, String), Map<String, Value>>,
) -> RpgRecords {
    if drafts.is_empty() {
        return RpgRecords::from_records(records);
    }
    let mut r = records.clone();
    let list: Vec<Value> = drafts
        .iter()
        .map(|((kind, id), data)| {
            let mut d = data.clone();
            d.insert("kind".into(), Value::String(kind.clone()));
            d.insert("id".into(), Value::String(id.clone()));
            Value::Object(d)
        })
        .collect();
    r.apply("unsaved edits", serde_json::json!({ "records": list }));
    RpgRecords::from_records(&r)
}

/// What a loot list gives over many rolls at one level.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LootStats {
    pub rolls: u32,
    /// Item, the share of rolls that give it, and how many on average when it comes.
    pub items: Vec<(String, f64, f64)>,
    /// The share of rolls that give nothing.
    pub nothing: f64,
    /// Chits' worth per roll on average (items at their value, chits themselves at 1).
    pub value: f64,
}

/// An item's worth in chits (the "chit" item is money itself).
pub fn worth(rpg: &RpgRecords, item: &str) -> f64 {
    if item == "chit" || item == "chits" {
        return 1.0;
    }
    rpg.items
        .get(item)
        .map_or(0.0, |i| f64::from(i.value_chits))
}

/// Rolls the list `rolls` times for a player of `level` (seeds 1..=rolls, as containers do).
pub fn simulate(rpg: &RpgRecords, list: &str, level: u32, rolls: u32) -> LootStats {
    let mut seen: BTreeMap<String, (u32, u64)> = BTreeMap::new();
    let mut nothing = 0;
    let mut value = 0.0;
    for seed in 1..=u64::from(rolls) {
        let got = engine_rpg::loot::roll(rpg, list, level, seed);
        if got.is_empty() {
            nothing += 1;
        }
        for (item, n) in got {
            value += worth(rpg, &item) * f64::from(n);
            let e = seen.entry(item).or_default();
            e.0 += 1;
            e.1 += u64::from(n);
        }
    }
    let r = f64::from(rolls.max(1));
    let mut items: Vec<(String, f64, f64)> = seen
        .into_iter()
        .map(|(item, (times, count))| {
            (
                item,
                f64::from(times) / r,
                count as f64 / f64::from(times.max(1)),
            )
        })
        .collect();
    items.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    LootStats {
        rolls,
        items,
        nothing: f64::from(nothing) / r,
        value: value / r,
    }
}

/// An origin's start: its kit's worth and weight, and its purse in chits.
#[derive(Debug, Clone, PartialEq)]
pub struct Start {
    pub id: String,
    pub name: String,
    pub kit_value: f64,
    pub kit_kg: f64,
    pub purse: f64,
    /// Kit items with no record.
    pub missing: Vec<String>,
}

impl Start {
    pub fn total(&self) -> f64 {
        self.kit_value + self.purse
    }
}

/// Every origin's start, in id order.
pub fn starts(rpg: &RpgRecords) -> Vec<Start> {
    rpg.origins
        .values()
        .map(|o| {
            let mut s = Start {
                id: o.id.clone(),
                name: o.name.clone(),
                kit_value: 0.0,
                kit_kg: 0.0,
                // 10 chits a mark (engine_rpg::origins).
                purse: f64::from(o.marks) * 10.0,
                missing: Vec::new(),
            };
            for k in &o.kit {
                match rpg.items.get(&k.item) {
                    Some(i) => {
                        s.kit_value += f64::from(i.value_chits) * f64::from(k.count);
                        s.kit_kg += f64::from(i.weight_kg) * f64::from(k.count);
                    }
                    None => s.missing.push(k.item.clone()),
                }
            }
            s
        })
        .collect()
}

/// Someone who trades (a people record with a `merchant`), as the game makes them.
#[derive(Debug, Clone, PartialEq)]
pub struct Shop {
    pub id: String,
    pub name: String,
    pub role: String,
    /// Their place (`at`).
    pub at: String,
    pub chits: u64,
    /// Categories they buy (empty: anything).
    pub buys: Vec<String>,
    pub fence: bool,
    pub restock: Option<String>,
    /// Their stock's seed: the merchant's own, else the person's (games/rpg PersonDef::seed:
    /// the look seed, else FNV-1a of the id, 24 bits).
    pub seed: u64,
}

impl Shop {
    pub fn buys(&self, category: &str) -> bool {
        self.buys.is_empty() || self.buys.iter().any(|b| b == category)
    }
}

/// The traders among these people records (id and fields), in id order.
pub fn shops<'a>(people: impl Iterator<Item = (&'a str, &'a Map<String, Value>)>) -> Vec<Shop> {
    let mut out: Vec<Shop> = people
        .filter_map(|(id, d)| {
            let m = d.get("merchant")?.as_object()?;
            let text = |f: &str| d.get(f).and_then(Value::as_str).unwrap_or("").to_string();
            let own = m.get("seed").and_then(Value::as_u64).unwrap_or(0);
            let look = d
                .get("look")
                .and_then(|l| l.get("seed"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let seed = if own != 0 {
                own
            } else if look != 0 {
                look
            } else {
                crate::records::hash_str(id) & 0xff_ffff
            };
            Some(Shop {
                id: id.to_string(),
                name: if text("name").is_empty() {
                    id.to_string()
                } else {
                    text("name")
                },
                role: text("role"),
                at: text("at"),
                chits: m.get("chits").and_then(Value::as_u64).unwrap_or(500),
                buys: m
                    .get("buys")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect(),
                fence: m.get("fence").and_then(Value::as_bool).unwrap_or(false),
                restock: m
                    .get("restock")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                seed,
            })
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// What a shop holds when a player of `level` first trades (engine_rpg's restock: its list
/// rolled once with its seed; money adds to its chits): stock and chits.
pub fn stock(rpg: &RpgRecords, shop: &Shop, level: u32) -> (Vec<(String, u32)>, u64) {
    let mut chits = shop.chits;
    let mut out: Vec<(String, u32)> = Vec::new();
    if let Some(list) = &shop.restock {
        for (item, n) in engine_rpg::loot::roll(rpg, list, level, shop.seed) {
            if rpg.items.get(&item).is_some_and(|d| d.category == "money") {
                chits += u64::from(n);
            } else if let Some(e) = out.iter_mut().find(|(i, _)| *i == item) {
                e.1 += n;
            } else {
                out.push((item, n));
            }
        }
    }
    (out, chits)
}

/// What a player pays a merchant for one item of `value`, and what they get selling one (as
/// engine_rpg's `prices`: presence from 4 and the trade skill move both).
pub fn prices(value: u32, presence: i32, trade: u32) -> (u64, u64) {
    let (p, t) = (presence as f32, trade as f32);
    let buy = (1.2 - 0.02 * (p - 4.0) - 0.002 * t).max(0.9);
    let sell = (0.35 + 0.02 * (p - 4.0) + 0.0025 * t).min(0.85);
    let v = value as f32;
    ((v * buy).ceil().max(1.0) as u64, (v * sell).floor() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::world::records::Records;
    use serde_json::json;

    #[test]
    fn a_line_through_items_and_the_one_far_off_it() {
        // Value about 10 per point of damage, and one sword priced like a treasure.
        let mut pts: Vec<(f64, f64)> = (1..=10)
            .map(|d| (d as f64 * 3.0, d as f64 * 30.0 + (d % 3) as f64))
            .collect();
        pts.push((15.0, 900.0));
        let f = fit(&pts[..10]).unwrap();
        assert!((f.slope - 10.0).abs() < 0.2, "{f:?}");
        let out = outliers(&pts, 2.0);
        assert_eq!(out.len(), 1, "{out:?}");
        assert_eq!(out[0].0, 10);
        assert!(out[0].1 > 2.0);
        assert!(fit(&[(1.0, 1.0), (1.0, 2.0), (1.0, 3.0)]).is_none());
        assert!(outliers(&pts[..3], 2.0).is_empty());
    }

    fn rpg() -> (Records, RpgRecords) {
        let mut r = Records::default();
        for f in ["items", "skills", "loot", "origins"] {
            let path = format!(
                "{}/../../assets/records/rpg/{f}.json",
                env!("CARGO_MANIFEST_DIR")
            );
            let v: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            r.apply(&format!("records/rpg/{f}.json"), v);
        }
        let rpg = RpgRecords::from_records(&r);
        (r, rpg)
    }

    #[test]
    fn loot_rolled_many_times_and_an_unsaved_edit_shows() {
        let (records, rpg) = rpg();
        let s = simulate(&rpg, "coins_poor", 1, 400);
        assert_eq!(s.rolls, 400);
        assert_eq!(s.items.len(), 1);
        assert_eq!(s.items[0].0, "chit");
        // 3 to 12 chits at level 1.
        assert!(s.value > 3.0 && s.value < 12.0, "{s:?}");
        assert!(s.items[0].2 >= 3.0 && s.items[0].2 <= 12.0);
        let mut drafts = BTreeMap::new();
        drafts.insert(
            ("loot".to_string(), "coins_poor".to_string()),
            json!({"entries": [{"level": 1, "item": "chit", "count": [100, 100]}]})
                .as_object()
                .unwrap()
                .clone(),
        );
        let edited = with_drafts(&records, &drafts);
        let s2 = simulate(&edited, "coins_poor", 1, 50);
        assert!((s2.value - 100.0).abs() < 1e-9, "{s2:?}");
    }

    #[test]
    fn shops_stock_from_their_lists_and_price_like_the_game() {
        let (records, rpg) = rpg();
        let people: Value = serde_json::from_str(
            &std::fs::read_to_string(format!(
                "{}/../../assets/records/rpg/people.json",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap(),
        )
        .unwrap();
        let list: Vec<(String, Map<String, Value>)> = people["records"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|r| Some((r["id"].as_str()?.to_string(), r.as_object()?.clone())))
            .collect();
        let shops = shops(list.iter().map(|(id, d)| (id.as_str(), d)));
        let inn = shops
            .iter()
            .find(|s| s.id == "innkeeper")
            .expect("the innkeeper trades");
        assert_eq!(inn.restock.as_deref(), Some("tavern_stock"));
        assert!(inn.buys("food") && !inn.buys("weapon"));
        let (goods, chits) = stock(&rpg, inn, 1);
        assert!(!goods.is_empty() && chits >= inn.chits, "{goods:?}");
        // The same seed and level stock the same every time.
        assert_eq!(stock(&rpg, inn, 1), (goods, chits));
        // f32 as the game does it: 100 × 1.2 comes out a hair over 120 and rounds up.
        assert_eq!(prices(100, 4, 0), (121, 35));
        assert_eq!(prices(100, 14, 100), (90, 79));
        let _ = records;
    }

    #[test]
    fn origins_start_with_their_kit_and_purse() {
        let (_, rpg) = rpg();
        let starts = starts(&rpg);
        assert!(starts.len() >= 10);
        let hand = starts.iter().find(|s| s.id == "valley_hand").unwrap();
        assert_eq!(hand.purse, 60.0);
        assert!(hand.kit_value > 0.0 && hand.kit_kg > 0.0, "{hand:?}");
        assert!(hand.missing.is_empty());
        let fields = number_fields(
            [json!({"a": 1, "b": "x"}), json!({"a": 2.5, "c": 3})]
                .iter()
                .filter_map(Value::as_object),
            2,
        );
        assert_eq!(fields, ["a"]);
    }
}
