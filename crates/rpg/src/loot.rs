//! Leveled loot lists, as the Creation Kit's (ck.uesp.net, LeveledItem).
//!
//! A list's entries each have a level, an item or another list, and a count (fixed or a
//! range). Rolled for a player of level L, a list:
//!
//! * gives nothing at all with its `chance_none`;
//! * takes the entries at or below L: only those of the highest such level, unless
//!   `from_all_levels` ("Calculate from all levels <= PC's level");
//! * gives one of them at random, or every one if `use_all`; each entry may have its own
//!   `chance` (ours, not the Creation Kit's);
//! * for a list entry, rolls that list `count` times if `each_count` ("Calculate for each item
//!   in count"), else once and multiplies.
//!
//! Rolls are seeded ([`Dice`]): a chest with the same seed, opened at the same level, holds
//! the same things every time, so a save, a reload and another player all agree.

use engine_core::prelude::*;

use crate::RpgRecords;

/// A count: fixed (`3`) or a range (`[1, 4]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Count {
    Fixed(u32),
    Range([u32; 2]),
}

impl Default for Count {
    fn default() -> Self {
        Count::Fixed(1)
    }
}

impl Count {
    pub fn roll(self, dice: &mut Dice) -> u32 {
        match self {
            Count::Fixed(n) => n,
            Count::Range([a, b]) => {
                let (lo, hi) = (a.min(b), a.max(b));
                lo + (dice.roll() % u64::from(hi - lo + 1)) as u32
            }
        }
    }
}

/// One entry of a leveled list.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LootEntry {
    pub level: u32,
    pub item: Option<String>,
    pub list: Option<String>,
    pub count: Count,
    /// 0..1 chance this entry gives anything (1 when missing).
    pub chance: Option<f32>,
}

/// A leveled list record.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LootList {
    pub id: String,
    pub chance_none: f32,
    pub from_all_levels: bool,
    pub each_count: bool,
    pub use_all: bool,
    pub entries: Vec<LootEntry>,
}

/// A small seeded random source (SplitMix64): the same seed always rolls the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dice(pub u64);

impl Dice {
    pub fn new(seed: u64) -> Self {
        Dice(seed)
    }

    pub fn roll(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// 0..1.
    pub fn unit(&mut self) -> f32 {
        (self.roll() >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// FNV-1a of a string, for seeds.
pub fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Rolls the list `id` for a player of `level`: (item, count) pairs, alike items joined.
pub fn roll(records: &RpgRecords, id: &str, level: u32, seed: u64) -> Vec<(String, u32)> {
    let mut dice =
        Dice::new(seed ^ hash(id) ^ u64::from(level).wrapping_mul(0x2545_f491_4f6c_dd1d));
    let mut out: Vec<(String, u32)> = Vec::new();
    roll_into(records, id, level, &mut dice, 0, &mut out);
    out.retain(|(_, n)| *n > 0);
    out
}

fn roll_into(
    records: &RpgRecords,
    id: &str,
    level: u32,
    dice: &mut Dice,
    depth: u32,
    out: &mut Vec<(String, u32)>,
) {
    // Lists of lists of lists are fine; a loop is not.
    if depth > 8 {
        return;
    }
    let Some(list) = records.loot.get(id) else {
        return;
    };
    if list.chance_none > 0.0 && dice.unit() < list.chance_none {
        return;
    }
    let level = level.max(1);
    let top = list
        .entries
        .iter()
        .filter(|e| e.level <= level)
        .map(|e| e.level)
        .max();
    let Some(top) = top else {
        return;
    };
    let candidates: Vec<&LootEntry> = list
        .entries
        .iter()
        .filter(|e| e.level <= level && (list.from_all_levels || e.level == top))
        .collect();
    let picked: Vec<&LootEntry> = if list.use_all {
        candidates
    } else {
        let i = (dice.roll() % candidates.len() as u64) as usize;
        vec![candidates[i]]
    };
    for e in picked {
        if let Some(c) = e.chance
            && dice.unit() >= c
        {
            continue;
        }
        let n = e.count.roll(dice);
        if let Some(item) = &e.item {
            match out.iter_mut().find(|(i, _)| i == item) {
                Some((_, have)) => *have += n,
                None => out.push((item.clone(), n)),
            }
        } else if let Some(sub) = &e.list {
            if list.each_count {
                for _ in 0..n {
                    roll_into(records, sub, level, dice, depth + 1, out);
                }
            } else {
                let mut once = Vec::new();
                roll_into(records, sub, level, dice, depth + 1, &mut once);
                for (item, k) in once {
                    match out.iter_mut().find(|(i, _)| *i == item) {
                        Some((_, have)) => *have += k * n,
                        None => out.push((item, k * n)),
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_loot() {
        let r = RpgRecords::base();
        for seed in 0..20u64 {
            assert_eq!(
                roll(&r, "valley_farm_chest", 3, seed),
                roll(&r, "valley_farm_chest", 3, seed)
            );
        }
        let differ = (0..20u64)
            .map(|s| roll(&r, "valley_farm_chest", 3, s))
            .collect::<Vec<_>>();
        assert!(
            differ.windows(2).any(|w| w[0] != w[1]),
            "seeds should give different chests"
        );
    }

    #[test]
    fn levels_gate_what_drops() {
        let r = RpgRecords::base();
        let mut low = std::collections::BTreeSet::new();
        let mut high = std::collections::BTreeSet::new();
        for seed in 0..400u64 {
            for (i, _) in roll(&r, "weapon_common", 1, seed) {
                low.insert(i);
            }
            for (i, _) in roll(&r, "weapon_common", 30, seed) {
                high.insert(i);
            }
        }
        assert!(!low.contains("greatsword"), "{low:?}");
        assert!(low.contains("club") && low.contains("hatchet"), "{low:?}");
        assert!(
            high.contains("greatsword") && high.contains("club"),
            "{high:?}"
        );
    }

    #[test]
    fn highest_level_only_without_all_levels() {
        let r = RpgRecords::base();
        for seed in 0..50u64 {
            let coins = roll(&r, "coins_poor", 10, seed);
            assert_eq!(coins.len(), 1);
            let (item, n) = &coins[0];
            assert_eq!(item, "chit");
            assert!(
                (10..=30).contains(n),
                "level 10 takes the level 8 entry only: {n}"
            );
        }
    }
}
