//! Fishing (G13, G15): a rod, a cast into deep enough water, a wait for a bite, the strike, and
//! the fight to land what took it. The game draws the rod, the line and the float and reads
//! the keys; these are the rules and the numbers.
//!
//! * **The fish** ([`FishDef`], records kind `fish`): which waters each lives in (`lake`,
//!   `river`, `cave`), the hours it feeds best, how heavy it runs, how hard it fights, how
//!   common it is, and the item it is once landed (tagged `fish`, so it cooks).
//! * **The wait** ([`bite_after`]): seconds until something takes the bait: quicker at dawn and
//!   dusk, in rain and with bait on the hook.
//! * **The strike** ([`strike_window`]): how long the float stays under before the fish is
//!   gone with the bait; quicker hands (Agility) have longer.
//! * **The fight** ([`Fight`]): the fish runs and rests; reeling while it runs strains the
//!   line, and a line strained past breaking snaps. Let it run and it takes line; run out of
//!   line and it is gone. A tired fish comes in; bring it to the bank and it is landed. Strength
//!   reels faster.
//!
//! The `rpg.fish` call lists what bites where. Story events (written by the game):
//! `fish_caught` (item, amount: its weight), `fish_lost`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::RpgRecords;

/// A kind of fish.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FishDef {
    pub id: String,
    pub name: String,
    /// The item it is once landed.
    pub item: String,
    /// "lake", "river", "cave".
    pub waters: Vec<String>,
    /// Hours of the day it feeds best (from, to; may wrap past midnight).
    pub hours: Vec<[f32; 2]>,
    /// How heavy it runs, kg.
    pub weight_kg: [f32; 2],
    /// How hard it fights, 0..1.
    pub fight: f32,
    /// How often it is the one that bites, against the others in the same water.
    pub common: f32,
    /// Its wiki page.
    pub page: String,
}

impl Default for FishDef {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            item: String::new(),
            waters: Vec::new(),
            hours: Vec::new(),
            weight_kg: [0.2, 1.0],
            fight: 0.4,
            common: 1.0,
            page: String::new(),
        }
    }
}

impl FishDef {
    /// Whether it feeds best at `hour`.
    pub fn feeding(&self, hour: f32) -> bool {
        self.hours.iter().any(|[a, b]| {
            if a <= b {
                (*a..*b).contains(&hour)
            } else {
                hour >= *a || hour < *b
            }
        })
    }
}

/// What water is at a spot, from how fast it runs and whether it is under rock.
pub fn water_kind(current_ms: f32, in_cave: bool) -> &'static str {
    if in_cave {
        "cave"
    } else if current_ms > 0.25 {
        "river"
    } else {
        "lake"
    }
}

/// The least depth a float needs under it, m.
pub const DEPTH_M: f32 = 0.6;
/// How far a cast goes, m.
pub const CAST_M: [f32; 2] = [4.0, 11.0];

/// A small, fair dice from a seed (a splitmix stream).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Self {
        Self(seed ^ 0x9e37_79b9_7f4a_7c15)
    }

    /// 0..1.
    pub fn f(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        (z >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f()
    }
}

/// Dawn and dusk, when everything feeds.
fn twilight(hour: f32) -> bool {
    (4.5..8.0).contains(&hour) || (18.0..21.5).contains(&hour)
}

/// Seconds until something bites: 8 to 30 s, a third less at dawn and dusk, a fifth less in
/// rain, a third less with bait on the hook.
pub fn bite_after(hour: f32, raining: bool, bait: bool, dice: &mut Dice) -> f32 {
    let mut s = dice.range(8.0, 30.0);
    if twilight(hour) {
        s *= 0.66;
    }
    if raining {
        s *= 0.8;
    }
    if bait {
        s *= 0.66;
    }
    s
}

/// What takes the bait in `water` at `hour`: one of the fish that live there, the common ones
/// more often, those feeding now three times as often. `None` where nothing lives.
pub fn choose<'r>(
    records: &'r RpgRecords,
    water: &str,
    hour: f32,
    dice: &mut Dice,
) -> Option<&'r FishDef> {
    let here: Vec<(&FishDef, f32)> = records
        .fish
        .values()
        .filter(|f| f.waters.iter().any(|w| w == water))
        .map(|f| {
            (
                f,
                f.common.max(0.0) * if f.feeding(hour) { 3.0 } else { 1.0 },
            )
        })
        .filter(|(_, w)| *w > 0.0)
        .collect();
    let total: f32 = here.iter().map(|(_, w)| w).sum();
    if total <= 0.0 {
        return None;
    }
    let mut pick = dice.f() * total;
    for (f, w) in &here {
        if pick < *w {
            return Some(f);
        }
        pick -= w;
    }
    here.last().map(|(f, _)| *f)
}

/// Seconds the float stays under before the fish is gone with the bait: 1.2 s, and a tenth of
/// a second for each point of Agility over 4.
pub fn strike_window(agility: i32) -> f32 {
    (1.2 + 0.1 * (agility - 4) as f32).clamp(0.8, 2.4)
}

/// How a fight ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Outcome {
    /// Brought to the bank.
    Landed,
    /// The line was strained past breaking.
    Snapped,
    /// It ran out all the line.
    Ran,
}

/// A fish on the line.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Fight {
    pub fish: String,
    pub weight_kg: f32,
    /// How hard it fights, 0..1 (its kind's, heavier ones harder).
    pub fight: f32,
    /// Line out to it, m.
    pub line_m: f32,
    /// How hard the line is strained, 0..1 (it snaps at 1).
    pub tension: f32,
    /// What it has left in it, 0..1.
    pub stamina: f32,
    /// Whether it is running now, and for how much longer, s.
    pub running: bool,
    pub left_s: f32,
    /// How fast the hands reel, m/s.
    pub reel_ms: f32,
    dice: Dice,
}

/// All the line there is, m.
pub const LINE_M: f32 = 30.0;
/// Close enough to lift it out, m.
pub const BANK_M: f32 = 1.5;

impl Fight {
    /// `def` hooked at `line_m`, weighing `weight_kg`, against hands of `strength`.
    pub fn new(def: &FishDef, weight_kg: f32, line_m: f32, strength: i32, seed: u64) -> Self {
        let [lo, hi] = def.weight_kg;
        let heft = if hi > lo {
            ((weight_kg - lo) / (hi - lo)).clamp(0.0, 1.0)
        } else {
            0.5
        };
        Self {
            fish: def.id.clone(),
            weight_kg,
            fight: (def.fight * (0.75 + 0.5 * heft)).clamp(0.05, 1.0),
            line_m,
            tension: 0.0,
            stamina: 1.0,
            running: false,
            left_s: 0.8,
            reel_ms: 1.5 + 0.12 * (strength - 4) as f32,
            dice: Dice::new(seed),
        }
    }

    /// How hard it pulls now, 0..1.
    pub fn pull(&self) -> f32 {
        if self.running {
            self.fight * (0.35 + 0.65 * self.stamina)
        } else {
            0.0
        }
    }

    /// `dt` seconds of the fight, reeling or not.
    pub fn step(&mut self, reeling: bool, dt: f32) -> Option<Outcome> {
        // It runs and rests by turns; tired, it runs less and for less long.
        self.left_s -= dt;
        if self.left_s <= 0.0 {
            self.running = !self.running && self.dice.f() < 0.35 + 0.6 * self.stamina;
            self.left_s = if self.running {
                self.dice.range(0.8, 2.4) * (0.5 + 0.5 * self.stamina)
            } else {
                self.dice.range(0.7, 2.0)
            };
        }
        let pull = self.pull();
        if reeling {
            // Reeling against a run strains the line hard; against a resting fish, a little.
            self.tension += dt * (0.1 + 1.9 * pull * pull);
            self.line_m -= dt * (self.reel_ms * (1.0 - pull)).max(0.0);
            self.stamina -= dt * (0.05 + 0.12 * pull);
        } else {
            self.tension -= dt * 0.7;
            self.line_m += dt * 3.2 * pull;
            self.stamina -= dt * 0.04 * pull;
        }
        // A resting fish lets the line go slack again.
        if !self.running {
            self.tension -= dt * 0.25;
        }
        self.tension = self.tension.clamp(0.0, 1.2);
        self.stamina = self.stamina.clamp(0.0, 1.0);
        if self.tension >= 1.0 {
            return Some(Outcome::Snapped);
        }
        if self.line_m >= LINE_M {
            return Some(Outcome::Ran);
        }
        if self.line_m <= BANK_M {
            return Some(Outcome::Landed);
        }
        None
    }
}

/// A fish's weight, kg: anywhere in its kind's range, the heavy end rarer.
pub fn weigh(def: &FishDef, dice: &mut Dice) -> f32 {
    let [lo, hi] = def.weight_kg;
    let u = dice.f();
    lo + (hi - lo).max(0.0) * u * u
}

/// `rpg.fish`: what bites in a water ({water: lake | river | cave, hour?}).
pub fn api_fish(records: &RpgRecords, args: &Value) -> Value {
    let water = args.get("water").and_then(Value::as_str).unwrap_or("lake");
    let hour = args.get("hour").and_then(Value::as_f64).map(|h| h as f32);
    let list: Vec<Value> = records
        .fish
        .values()
        .filter(|f| f.waters.iter().any(|w| w == water))
        .map(|f| {
            json!({"id": f.id, "name": f.name, "item": f.item, "kg": f.weight_kg,
                   "fight": f.fight, "feeding": hour.map(|h| f.feeding(h))})
        })
        .collect();
    json!({"water": water, "fish": list})
}

/// Problems with the fish records: items that aren't there, waters nobody knows.
pub fn check(records: &RpgRecords) -> Vec<String> {
    let mut out = Vec::new();
    let mut waters: BTreeMap<&str, u32> = BTreeMap::new();
    for f in records.fish.values() {
        match records.items.get(&f.item) {
            None => out.push(format!("fish '{}': no item '{}'", f.id, f.item)),
            Some(i) if !i.tags.iter().any(|t| t == "fish") => {
                out.push(format!(
                    "fish '{}': item '{}' isn't tagged fish",
                    f.id, f.item
                ));
            }
            _ => {}
        }
        for w in &f.waters {
            if !matches!(w.as_str(), "lake" | "river" | "cave") {
                out.push(format!("fish '{}': no water '{w}'", f.id));
            }
            *waters.entry(w.as_str()).or_default() += 1;
        }
        if f.weight_kg[0] <= 0.0 || f.weight_kg[1] < f.weight_kg[0] {
            out.push(format!("fish '{}': weight {:?}", f.id, f.weight_kg));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn records() -> RpgRecords {
        RpgRecords::base()
    }

    #[test]
    fn the_fish_records_load_and_every_water_has_fish() {
        let r = records();
        assert!(check(&r).is_empty(), "{:?}", check(&r));
        for w in ["lake", "river", "cave"] {
            assert!(
                r.fish.values().any(|f| f.waters.iter().any(|x| x == w)),
                "{w}"
            );
        }
    }

    #[test]
    fn what_bites_depends_on_the_water_and_the_hour() {
        let r = records();
        let mut d = Dice::new(7);
        let mut seen: BTreeMap<String, u32> = BTreeMap::new();
        for _ in 0..600 {
            let f = choose(&r, "river", 6.0, &mut d).unwrap();
            assert!(f.waters.iter().any(|w| w == "river"));
            *seen.entry(f.id.clone()).or_default() += 1;
        }
        assert!(seen.len() >= 2, "{seen:?}");
        assert!(choose(&r, "the sea", 6.0, &mut d).is_none());
        // A fish feeding now bites more often than it does out of its hours.
        let eel = r.fish.values().find(|f| f.id == "eel").unwrap();
        assert!(eel.feeding(23.0) && !eel.feeding(12.0));
        let count = |hour: f32, d: &mut Dice| {
            (0..2000)
                .filter(|_| choose(&r, "lake", hour, d).is_some_and(|f| f.id == "eel"))
                .count()
        };
        assert!(count(23.0, &mut d) > count(12.0, &mut d) * 2);
    }

    #[test]
    fn dawn_rain_and_bait_bring_a_bite_sooner() {
        let avg = |hour: f32, rain: bool, bait: bool| {
            let mut d = Dice::new(3);
            (0..400)
                .map(|_| bite_after(hour, rain, bait, &mut d))
                .sum::<f32>()
                / 400.0
        };
        let noon = avg(12.0, false, false);
        assert!(noon > 15.0 && noon < 23.0, "{noon}");
        assert!(avg(6.0, false, false) < noon * 0.75);
        assert!(avg(12.0, true, true) < noon * 0.6);
        assert!(strike_window(8) > strike_window(4));
    }

    fn pike() -> FishDef {
        FishDef {
            id: "pike".into(),
            weight_kg: [1.0, 6.0],
            fight: 0.8,
            ..Default::default()
        }
    }

    /// Plays a fight with a hand that reels only while the fish rests (`patient`), or all the
    /// time.
    fn play(patient: bool, seed: u64) -> Outcome {
        let mut f = Fight::new(&pike(), 4.0, 9.0, 4, seed);
        for _ in 0..(600 * 60) {
            let reel = !patient || !f.running && f.tension < 0.6;
            if let Some(o) = f.step(reel, 1.0 / 60.0) {
                return o;
            }
        }
        panic!("a fight that never ended");
    }

    #[test]
    fn a_patient_hand_lands_a_pike_that_a_greedy_one_snaps() {
        let patient = (0..20)
            .filter(|s| play(true, *s) == Outcome::Landed)
            .count();
        let greedy = (0..20)
            .filter(|s| play(false, *s) == Outcome::Snapped)
            .count();
        assert!(patient >= 17, "patient landed {patient} of 20");
        assert!(greedy >= 14, "greedy snapped {greedy} of 20");
        // Let it run and never reel: it takes all the line.
        let mut f = Fight::new(&pike(), 5.0, 9.0, 4, 1);
        let mut end = None;
        for _ in 0..(600 * 60) {
            end = f.step(false, 1.0 / 60.0);
            if end.is_some() {
                break;
            }
        }
        assert_eq!(end, Some(Outcome::Ran));
    }

    #[test]
    fn a_small_fish_comes_in_whatever_the_hand() {
        let perch = FishDef {
            id: "perch".into(),
            weight_kg: [0.1, 0.6],
            fight: 0.25,
            ..Default::default()
        };
        for seed in 0..10 {
            let mut f = Fight::new(&perch, 0.3, 8.0, 4, seed);
            let mut end = None;
            for _ in 0..(120 * 60) {
                end = f.step(true, 1.0 / 60.0);
                if end.is_some() {
                    break;
                }
            }
            assert_eq!(end, Some(Outcome::Landed), "seed {seed}");
        }
    }
}
