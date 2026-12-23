//! Things in the world: items lying about, containers, traders and trainers.
//!
//! * [`WorldItem`]: an item on a table or the ground. It gets an `Interactable` ("Take …");
//!   pressing E puts it in the user's [`Belongings`] and despawns it, so a remembering cell
//!   remembers it gone (`CellMemory`), and a save keeps that.
//! * [`ItemContainer`]: a chest, a crate, a body. Its leveled list is rolled the first time
//!   it is searched, from its seed (its `PersistentId` when it has none), at the searcher's
//!   level; then it holds what it holds. "Search" takes everything for now (the container
//!   screen comes with the game's UI). Its contents are a registered component, so a
//!   remembering cell keeps a looted chest looted.
//! * [`Merchant`] and [`Trainer`]: who trades and who teaches (`rpg.buy`, `rpg.sell`,
//!   `rpg.train`).
//!
//! Taking something with an `owner` is stealing: it stacks apart, marked with the owner, and an
//! [`RpgEvent::Stole`](crate::RpgEvent) goes out for crime and reputation.
//!
//! A container with a `lock` gets a [`Lock`] when first seen. E on it opens it with its key if
//! the user carries one; otherwise [`RpgEvent::Locked`](crate::RpgEvent) goes out and the game
//! opens its lock screen ([`crate::thievery`]).

use engine_core::prelude::*;
use engine_world::PersistentId;
use engine_world::interact::{Interact, Interactable};

use crate::items::{Belongings, Stack};
use crate::stats::Progress;
use crate::thievery::Lock;
use crate::{RpgEvent, RpgEvents, RpgRecords};

/// An item lying in the world. Registered (cells remember it, saves keep it).
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorldItem {
    pub item: String,
    pub count: u32,
    pub condition: f32,
    /// Whose it is; taking it is stealing.
    pub owner: Option<String>,
}

impl Default for WorldItem {
    fn default() -> Self {
        Self {
            item: String::new(),
            count: 1,
            condition: 1.0,
            owner: None,
        }
    }
}

impl WorldItem {
    pub fn new(item: &str, count: u32) -> Self {
        Self {
            item: item.to_string(),
            count,
            ..Default::default()
        }
    }
}

/// A container: chest, barrel, crate, a body. Registered (cells remember what is left).
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ItemContainer {
    /// "Chest", "Barrel", "Bandit".
    pub label: String,
    pub stacks: Vec<Stack>,
    pub chits: u64,
    /// The leveled list rolled into it when first searched.
    pub loot: Option<String>,
    /// Seed of that roll (0: from its `PersistentId`, else its place).
    pub seed: u64,
    pub rolled: bool,
    /// Whose it is; taking from it is stealing.
    pub owner: Option<String>,
    /// Lock difficulty 0..100 (0: open). Locks are opened by Lockcraft (`rpg.pick_lock`).
    pub lock: u32,
}

impl ItemContainer {
    pub fn with_loot(label: &str, list: &str) -> Self {
        Self {
            label: label.to_string(),
            loot: Some(list.to_string()),
            ..Default::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.rolled && self.stacks.is_empty() && self.chits == 0
    }
}

/// Someone who trades. Registered and saved.
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Merchant {
    pub stock: Vec<Stack>,
    pub chits: u64,
    /// Categories it buys (empty: anything).
    pub buys: Vec<String>,
    /// Leveled list its stock is filled from, and that roll's seed.
    pub restock: Option<String>,
    pub seed: u64,
    pub stocked: bool,
    /// Buys stolen goods (a fence).
    pub fence: bool,
    /// Trading hours, from and till (game hours; till may pass midnight). None: any time.
    pub hours: Option<[f32; 2]>,
    /// What the purse is filled back to at each restock (0: what it held at the first).
    pub purse: u64,
    /// Game hour of the last restock ([`crate::market::RESTOCK_H`]).
    pub restocked_h: f64,
    /// How many of each item they bought lately (wearing off), and when that was last worn.
    pub glut: std::collections::BTreeMap<String, f32>,
    pub glut_h: f64,
    /// Patience with haggling (0..1), as of `patience_h`; won't haggle again before
    /// `sulk_until_h`.
    pub patience: f32,
    pub patience_h: f64,
    pub sulk_until_h: f64,
    /// The market region whose prices they trade at (empty: their home place's).
    pub region: String,
    /// Barred from trading (a market court's ban) until this game hour; 0: not barred.
    pub barred_until_h: f64,
    /// What they say while barred ("barred from the market till Thursday").
    pub barred_why: String,
    /// Their trade (their person's talk tag: "smith", "innkeeper"), which the calendar's rest
    /// day and festivals shut or price by.
    pub kind: String,
}

impl Default for Merchant {
    fn default() -> Self {
        Self {
            stock: Vec::new(),
            chits: 500,
            buys: Vec::new(),
            restock: None,
            seed: 0,
            stocked: false,
            fence: false,
            hours: None,
            purse: 0,
            restocked_h: 0.0,
            glut: Default::default(),
            glut_h: 0.0,
            patience: 1.0,
            patience_h: 0.0,
            sulk_until_h: 0.0,
            region: String::new(),
            barred_until_h: 0.0,
            barred_why: String::new(),
            kind: String::new(),
        }
    }
}

/// Someone who teaches skills, up to their rank: 1 Apprentice (49), 2 Adept (74), 3 Expert
/// (99), 4 Master (100). Registered.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Trainer {
    pub skills: Vec<String>,
    pub rank: u8,
}

impl Trainer {
    /// Highest level this trainer brings a skill to.
    pub fn cap(&self) -> u32 {
        match self.rank {
            0 | 1 => 49,
            2 => 74,
            3 => 99,
            _ => 100,
        }
    }
}

/// Gives new pickups and containers their prompt.
pub fn prompt(
    mut commands: Commands,
    records: Res<RpgRecords>,
    items: Query<(Entity, &WorldItem), Without<Interactable>>,
    boxes: Query<(Entity, &ItemContainer, Option<&Lock>), Without<Interactable>>,
) {
    for (e, w) in &items {
        let name = records
            .items
            .get(&w.item)
            .map_or(w.item.as_str(), |d| d.name.as_str());
        let verb = if w.count > 1 {
            format!("Take {name} ({})", w.count)
        } else if w.owner.is_some() {
            format!("Steal {name}")
        } else {
            format!("Take {name}")
        };
        commands.entity(e).insert(Interactable {
            verb,
            reach_m: 2.0,
            ..Default::default()
        });
    }
    for (e, c, lock) in &boxes {
        let mut ent = commands.entity(e);
        if lock.is_none() && c.lock > 0 {
            let mut l = Lock::new(c.lock);
            l.owner = c.owner.clone();
            ent.insert(l);
        }
        let locked = lock.map_or(c.lock > 0, |l| l.locked);
        ent.insert(Interactable {
            verb: container_verb(c, locked),
            reach_m: 2.2,
            ..Default::default()
        });
    }
}

/// What E on a container says.
pub fn container_verb(c: &ItemContainer, locked: bool) -> String {
    let label = if c.label.is_empty() {
        "container"
    } else {
        c.label.as_str()
    };
    if locked {
        format!("Unlock {label}")
    } else if c.is_empty() {
        format!("{label} (empty)")
    } else if c.owner.is_some() {
        // Someone's: what is taken from it is stolen.
        format!("Steal from {label}")
    } else {
        format!("Search {label}")
    }
}

/// Seed for a container's roll: its own, else its id, else its place.
pub fn container_seed(c: &ItemContainer, id: Option<&PersistentId>, at: Option<&Transform>) -> u64 {
    if c.seed != 0 {
        return c.seed;
    }
    if let Some(id) = id {
        return id.0;
    }
    at.map_or(1, |t| {
        let p = t.translation * 100.0;
        crate::loot::hash(&format!("{:.0},{:.0},{:.0}", p.x, p.y, p.z))
    })
}

/// Rolls a container's list into it, once.
pub fn fill(c: &mut ItemContainer, records: &RpgRecords, level: u32, seed: u64) {
    if c.rolled {
        return;
    }
    c.rolled = true;
    let Some(list) = c.loot.clone() else {
        return;
    };
    for (item, n) in crate::loot::roll(records, &list, level, seed) {
        if records
            .items
            .get(&item)
            .is_some_and(|d| d.category == "money")
        {
            c.chits += u64::from(n);
        } else {
            c.stacks.push(Stack::new(&item, n));
        }
    }
}

/// E on a pickup or a container.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn interact(
    mut commands: Commands,
    mut uses: MessageReader<Interact>,
    records: Res<RpgRecords>,
    mut events: ResMut<RpgEvents>,
    mut takers: Query<(
        &mut Belongings,
        Option<&Progress>,
        Option<&crate::ascension::Beyond>,
    )>,
    items: Query<&WorldItem>,
    mut boxes: Query<(
        &mut ItemContainer,
        Option<&PersistentId>,
        Option<&Transform>,
        Option<&mut Interactable>,
        Option<&mut Lock>,
    )>,
    names: Query<&Name>,
) {
    for u in uses.read() {
        let Ok((mut bag, progress, beyond)) = takers.get_mut(u.actor) else {
            continue;
        };
        if let Ok(w) = items.get(u.target) {
            if bag
                .add(&records, &w.item, w.count, w.owner.as_deref())
                .is_err()
            {
                continue;
            }
            if w.condition < 1.0
                && let Some(s) = bag.stacks.iter_mut().rev().find(|s| s.item == w.item)
            {
                s.condition = w.condition;
            }
            events.push(RpgEvent::Took {
                who: u.actor,
                item: w.item.clone(),
                count: w.count,
                from: names.get(u.target).ok().map(|n| n.as_str().to_string()),
            });
            if let Some(owner) = &w.owner {
                events.push(RpgEvent::Stole {
                    who: u.actor,
                    item: w.item.clone(),
                    count: w.count,
                    owner: owner.clone(),
                });
            }
            commands.entity(u.target).despawn();
            continue;
        }
        let Ok((mut c, id, at, prompt, mut lock)) = boxes.get_mut(u.target) else {
            continue;
        };
        let locked = lock.as_deref().map_or(c.lock > 0, |l| l.locked);
        if locked {
            let has_key = lock
                .as_deref()
                .and_then(|l| l.key.as_deref())
                .is_some_and(|k| bag.count(k) > 0);
            // Trespass: no lock keeps an Ascendant of it out.
            let trespass = beyond.is_some_and(|b| b.has("opens_locks"));
            if has_key || trespass {
                // Its key opens it; then it is searched as any other.
                c.lock = 0;
                if let Some(l) = lock.as_deref_mut() {
                    l.locked = false;
                }
                events.push(RpgEvent::Unlocked {
                    who: u.actor,
                    target: u.target,
                    how: if has_key { "key" } else { "trespass" }.into(),
                    owner: c.owner.clone(),
                });
            } else {
                events.push(RpgEvent::Locked {
                    who: u.actor,
                    target: u.target,
                    lock: lock.as_deref().map_or(c.lock, |l| l.level),
                });
                continue;
            }
        }
        let level = progress.map_or(1, |p| p.level);
        let seed = container_seed(&c, id, at);
        fill(&mut c, &records, level, seed);
        let owner = c.owner.clone();
        let from = names.get(u.target).ok().map(|n| n.as_str().to_string());
        for s in std::mem::take(&mut c.stacks) {
            if bag
                .add(&records, &s.item, s.count, owner.as_deref())
                .is_ok()
            {
                events.push(RpgEvent::Took {
                    who: u.actor,
                    item: s.item.clone(),
                    count: s.count,
                    from: from.clone(),
                });
                if let Some(owner) = &owner {
                    events.push(RpgEvent::Stole {
                        who: u.actor,
                        item: s.item.clone(),
                        count: s.count,
                        owner: owner.clone(),
                    });
                }
            }
        }
        if c.chits > 0 {
            bag.chits += c.chits;
            events.push(RpgEvent::Took {
                who: u.actor,
                item: "chit".into(),
                count: c.chits as u32,
                from: from.clone(),
            });
            c.chits = 0;
        }
        if let Some(mut p) = prompt {
            p.verb = container_verb(&c, false);
        }
    }
}
