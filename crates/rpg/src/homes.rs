//! Homes (G16, wiki play/homes.md, engine-design/rpg-gap-plan/homes-rpg.md): a place of your
//! own, bought, built and furnished.
//!
//! * **Buying** ([`HomeDef`], the `home` records): a home has a price and a seller (a person's
//!   record id). Bought, its deed goes into your pack and it is yours ([`Homes`], saved).
//! * **Building**: a plot is raised in stages ([`StageDef`]): each takes its materials from
//!   your pack and the hours it says (the clock jumps while you work), and teaches Engineering.
//!   Hearthfire's drafting table, a stage at a time, with Kingdom Come's hours.
//! * **Furnishing** ([`UpgradeDef`], the `home_upgrade` records): a bed, a chest, an herb
//!   table, a cooking hearth, a weapon rack, a lock and bar, a garden bed, bought for the
//!   wiki's prices once the house stands. The game puts each one in the house.
//!
//! What the game builds of it (the stages' walls and roof, each upgrade's furniture) follows
//! [`Homes`], so a load puts back what was built.

use std::collections::{BTreeMap, BTreeSet};

use engine_core::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::api::{arg_str, fail, push_events, teach, who};
use crate::items::{Belongings, money_text};
use crate::reputation::game_hours;
use crate::skills::SkillUse;
use crate::{RpgEvent, RpgRecords};

/// One stage of building a home: what it takes and how long.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StageDef {
    pub id: String,
    pub name: String,
    /// Item id -> how many.
    pub needs: BTreeMap<String, u32>,
    /// Hours of work.
    pub hours: f64,
    pub about: String,
}

/// A home to buy (a `home` record): ready to live in, or a plot built in [`StageDef`]s.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HomeDef {
    pub id: String,
    pub name: String,
    pub region: String,
    /// The story's place id.
    pub place: String,
    /// The seller's person record id.
    pub seller: String,
    /// Chits.
    pub price: u64,
    /// The deed's item id, put in the pack on buying.
    pub deed: String,
    pub about: String,
    /// Building stages, in order (none: it stands when bought).
    pub stages: Vec<StageDef>,
    /// The `home_upgrade` ids it can take.
    pub upgrades: Vec<String>,
    /// Where the materials are sold, in words, for the plans.
    pub supply: String,
}

/// Something a home can be furnished with (a `home_upgrade` record).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpgradeDef {
    pub id: String,
    pub name: String,
    /// Chits.
    pub cost: u64,
    /// What the game puts in: "bed", "chest", "station:bench", "station:kitchen", "rack",
    /// "lock", "garden".
    pub adds: String,
    /// An item put in the pack with it (the lock's key).
    pub gives: Option<String>,
    pub about: String,
}

/// A home of the player's: how far it is built and what is in it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Owned {
    /// Stages built.
    pub built: usize,
    pub upgrades: BTreeSet<String>,
    /// Game hour it was bought.
    pub bought_h: f64,
}

/// The player's homes, by home id. Saved.
#[derive(Component, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Homes {
    pub owned: BTreeMap<String, Owned>,
}

impl Homes {
    pub fn owns(&self, id: &str) -> bool {
        self.owned.contains_key(id)
    }

    /// Whether `id` is owned and every stage of it built.
    pub fn standing(&self, id: &str, def: &HomeDef) -> bool {
        self.owned
            .get(id)
            .is_some_and(|o| o.built >= def.stages.len())
    }

    pub fn has(&self, id: &str, upgrade: &str) -> bool {
        self.owned
            .get(id)
            .is_some_and(|o| o.upgrades.contains(upgrade))
    }
}

/// Engineering experience for an hour of building.
pub const BUILD_XP_PER_H: f32 = 6.0;

fn def(world: &World, id: &str) -> Result<HomeDef, String> {
    world
        .resource::<RpgRecords>()
        .homes
        .get(id)
        .cloned()
        .ok_or_else(|| format!("no home '{id}'"))
}

fn homes(world: &World, e: Entity) -> Homes {
    world.get::<Homes>(e).cloned().unwrap_or_default()
}

/// What `e` still lacks for stage `stage` of `home`: (item name, need, have) for each short.
pub fn lacking(world: &World, e: Entity, stage: &StageDef) -> Vec<(String, u32, u32)> {
    let bag = world.get::<Belongings>(e);
    let records = world.resource::<RpgRecords>();
    stage
        .needs
        .iter()
        .filter_map(|(item, &n)| {
            let have = bag.map_or(0, |b| b.count(item));
            (have < n).then(|| {
                let name = records
                    .items
                    .get(item)
                    .map_or(item.clone(), |d| d.name.clone());
                (name, n, have)
            })
        })
        .collect()
}

fn lacking_words(l: &[(String, u32, u32)]) -> String {
    let parts: Vec<String> = l
        .iter()
        .map(|(name, n, have)| format!("{} more {}", n - have, name.to_lowercase()))
        .collect();
    format!("you need {}", parts.join(", "))
}

/// Buys `id` for its price: the deed in the pack, the home `e`'s.
pub fn buy(world: &mut World, e: Entity, id: &str) -> Result<Value, String> {
    let d = def(world, id)?;
    let mut h = homes(world, e);
    if h.owns(id) {
        return Ok(fail(format!("{} is yours already", d.name)));
    }
    let Some(mut bag) = world.get::<Belongings>(e).cloned() else {
        return Ok(fail("nothing to pay with"));
    };
    if let Err(why) = bag.pay(d.price) {
        return Ok(fail(why));
    }
    if !d.deed.is_empty() {
        let records = world.resource::<RpgRecords>().clone();
        bag.add(&records, &d.deed, 1, None)?;
    }
    world.entity_mut(e).insert(bag);
    h.owned.insert(
        id.to_string(),
        Owned {
            bought_h: game_hours(world),
            ..Default::default()
        },
    );
    world.entity_mut(e).insert(h);
    push_events(
        world,
        vec![RpgEvent::HomeBought {
            who: e,
            home: id.to_string(),
            name: d.name.clone(),
            price: d.price,
        }],
    );
    Ok(json!({"ok": true, "home": id, "price": money_text(d.price)}))
}

/// Builds the next stage of `id`: its materials out of the pack, its hours on the clock.
pub fn build(world: &mut World, e: Entity, id: &str) -> Result<Value, String> {
    let d = def(world, id)?;
    let mut h = homes(world, e);
    let Some(owned) = h.owned.get(id).cloned() else {
        return Ok(fail(format!("{} isn't yours", d.name)));
    };
    let Some(stage) = d.stages.get(owned.built).cloned() else {
        return Ok(fail(format!("{} is built", d.name)));
    };
    let short = lacking(world, e, &stage);
    if !short.is_empty() {
        return Ok(fail(lacking_words(&short)));
    }
    let mut bag = world.get::<Belongings>(e).cloned().unwrap_or_default();
    for (item, &n) in &stage.needs {
        bag.remove(item, n)?;
    }
    world.entity_mut(e).insert(bag);
    let built = owned.built + 1;
    h.owned.get_mut(id).expect("owned").built = built;
    world.entity_mut(e).insert(h);
    if stage.hours > 0.0 {
        world.write_message(engine_world::WaitRequest { hours: stage.hours });
    }
    teach(
        world,
        e,
        SkillUse::new(e, "engineering", stage.hours as f32 * BUILD_XP_PER_H)
            .on(format!("build:{id}")),
    );
    let done = built >= d.stages.len();
    push_events(
        world,
        vec![RpgEvent::HomeBuilt {
            who: e,
            home: id.to_string(),
            name: d.name.clone(),
            stage: built,
            stage_name: stage.name.clone(),
            done,
        }],
    );
    Ok(
        json!({"ok": true, "stage": built, "name": stage.name, "hours": stage.hours,
              "done": done}),
    )
}

/// Furnishes `id` with `upgrade`, for its cost, once the house stands.
pub fn furnish(world: &mut World, e: Entity, id: &str, upgrade: &str) -> Result<Value, String> {
    let d = def(world, id)?;
    let records = world.resource::<RpgRecords>().clone();
    let Some(up) = records.home_upgrades.get(upgrade).cloned() else {
        return Err(format!("no home upgrade '{upgrade}'"));
    };
    if !d.upgrades.iter().any(|u| u == upgrade) {
        return Ok(fail(format!(
            "{} can't take {}",
            d.name,
            up.name.to_lowercase()
        )));
    }
    let mut h = homes(world, e);
    if !h.owns(id) {
        return Ok(fail(format!("{} isn't yours", d.name)));
    }
    if !h.standing(id, &d) {
        return Ok(fail("build the house first"));
    }
    if h.has(id, upgrade) {
        return Ok(fail(format!("it has {} already", up.name.to_lowercase())));
    }
    let Some(mut bag) = world.get::<Belongings>(e).cloned() else {
        return Ok(fail("nothing to pay with"));
    };
    if let Err(why) = bag.pay(up.cost) {
        return Ok(fail(why));
    }
    if let Some(item) = &up.gives {
        bag.add(&records, item, 1, None)?;
    }
    world.entity_mut(e).insert(bag);
    h.owned
        .get_mut(id)
        .expect("owned")
        .upgrades
        .insert(upgrade.to_string());
    world.entity_mut(e).insert(h);
    push_events(
        world,
        vec![RpgEvent::Furnished {
            who: e,
            home: id.to_string(),
            upgrade: upgrade.to_string(),
            name: up.name.clone(),
        }],
    );
    Ok(json!({"ok": true, "upgrade": upgrade, "cost": money_text(up.cost)}))
}

/// Every home as the player sees it: price, seller, owned, its stages (built, what each
/// needs and what you have), the next and why not, its upgrades (cost, in, why not).
pub fn homes_json(world: &World, e: Entity) -> Value {
    let records = world.resource::<RpgRecords>();
    let h = homes(world, e);
    let chits = world.get::<Belongings>(e).map_or(0, |b| b.chits);
    let item_name = |id: &str| {
        records
            .items
            .get(id)
            .map_or(id.to_string(), |d| d.name.clone())
    };
    let list: Vec<Value> = records
        .homes
        .values()
        .map(|d| {
            let owned = h.owned.get(&d.id);
            let built = owned.map_or(0, |o| o.built);
            let stages: Vec<Value> = d
                .stages
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let needs: Vec<Value> = s
                        .needs
                        .iter()
                        .map(|(item, &n)| {
                            let have = world.get::<Belongings>(e).map_or(0, |b| b.count(item));
                            json!({"item": item, "name": item_name(item), "need": n, "have": have})
                        })
                        .collect();
                    json!({"id": s.id, "name": s.name, "about": s.about, "hours": s.hours,
                           "built": i < built, "needs": needs})
                })
                .collect();
            let next = d.stages.get(built);
            let why_not = match (owned, next) {
                (None, _) => Some(if chits < d.price {
                    format!("costs {}", money_text(d.price))
                } else {
                    "not yours yet".to_string()
                }),
                (Some(_), Some(s)) => {
                    let l = lacking(world, e, s);
                    (!l.is_empty()).then(|| lacking_words(&l))
                }
                (Some(_), None) => None,
            };
            let standing = owned.is_some() && built >= d.stages.len();
            let upgrades: Vec<Value> = d
                .upgrades
                .iter()
                .filter_map(|u| records.home_upgrades.get(u))
                .map(|u| {
                    let has = owned.is_some_and(|o| o.upgrades.contains(&u.id));
                    let why = if has {
                        None
                    } else if !standing {
                        Some("build the house first".to_string())
                    } else if chits < u.cost {
                        Some(format!("costs {}", money_text(u.cost)))
                    } else {
                        None
                    };
                    json!({"id": u.id, "name": u.name, "about": u.about, "cost": u.cost,
                           "cost_words": money_text(u.cost), "adds": u.adds, "has": has,
                           "why_not": why})
                })
                .collect();
            json!({
                "id": d.id, "name": d.name, "region": d.region, "place": d.place,
                "seller": d.seller, "price": d.price, "price_words": money_text(d.price),
                "about": d.about, "supply": d.supply, "owned": owned.is_some(), "built": built,
                "stages_total": d.stages.len(), "standing": standing,
                "next": next.map(|s| s.name.clone()), "why_not": why_not,
                "stages": stages, "upgrades": upgrades,
            })
        })
        .collect();
    json!({"chits": chits, "homes": list})
}

/// Facts: home_<id> (owned), home_<id>_built (stages), home_<id>_standing, home_<id>_<upgrade>,
/// homes_owned.
pub fn facts(world: &mut World, player: Entity, f: &mut Map<String, Value>) {
    let h = homes(world, player);
    let records = world.resource::<RpgRecords>();
    for (id, o) in &h.owned {
        f.insert(format!("home_{id}"), json!(1));
        f.insert(format!("home_{id}_built"), json!(o.built));
        let total = records.homes.get(id).map_or(0, |d| d.stages.len());
        f.insert(
            format!("home_{id}_standing"),
            json!(u8::from(o.built >= total)),
        );
        for u in &o.upgrades {
            f.insert(format!("home_{id}_{u}"), json!(1));
        }
    }
    f.insert("homes_owned".into(), json!(h.owned.len()));
}

pub fn register(app: &mut App) {
    use engine_world::SaveAppExt;
    app.register_component::<Homes>(
        "The player's homes by home id: stages built, upgrades in, when bought.",
    )
    .save_component::<Homes>();
    app.register_api(
        "rpg.homes",
        "Every home: {chits, homes [{id, name, region, place, seller, price, price_words, \
         about, supply, owned, built, stages_total, standing, next, why_not, stages [{id, name, about, \
         hours, built, needs [{item, name, need, have}]}], upgrades [{id, name, about, cost, \
         cost_words, adds, has, why_not}]}]}.",
        "{}",
        |world, args| {
            let e = who(world, &args)?;
            Ok(homes_json(world, e))
        },
    )
    .register_api(
        "rpg.buy_home",
        "Buys a home for its price (its deed into the pack): {home}.",
        r#"{"home": "old_paddock"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let id = arg_str(&args, "home")?.to_string();
            buy(world, e, &id)
        },
    )
    .register_api(
        "rpg.build",
        "Builds the next stage of a home of yours: its materials from your pack, its hours on \
         the clock, Engineering learned: {home}.",
        r#"{"home": "old_paddock"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let id = arg_str(&args, "home")?.to_string();
            build(world, e, &id)
        },
    )
    .register_api(
        "rpg.furnish",
        "Furnishes a home of yours that stands, for the upgrade's cost: {home, upgrade} (bed, \
         chest, herb_table, cook_hearth, weapon_rack, lock_and_bar, garden).",
        r#"{"home": "old_paddock", "upgrade": "bed"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let id = arg_str(&args, "home")?.to_string();
            let up = arg_str(&args, "upgrade")?.to_string();
            furnish(world, e, &id, &up)
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_paddock_is_built_in_four_stages_and_takes_seven_upgrades() {
        let r = RpgRecords::base();
        let d = &r.homes["old_paddock"];
        assert_eq!(d.stages.len(), 4);
        for s in &d.stages {
            assert!(s.hours > 0.0);
            for item in s.needs.keys() {
                assert!(r.items.contains_key(item), "{}: {item}", s.id);
            }
        }
        assert!(r.items.contains_key(&d.deed));
        for u in &d.upgrades {
            assert!(r.home_upgrades.contains_key(u), "{u}");
        }
        assert_eq!(d.upgrades.len(), 7);
        let h = Homes::default();
        assert!(!h.owns("old_paddock") && !h.standing("old_paddock", d));
    }
}
