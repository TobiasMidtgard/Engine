//! Horses (E10, the rules; the game moves them): the horses there are, buying one at a stable,
//! riding at four gaits, the horse's wind, the whistle, saddlebags and the road at a horse's
//! pace.
//!
//! * **Records** ([`HorseDef`], kind `horse`, `assets/records/rpg/horses.json`): a name and a
//!   breed, the body to build (`horse`, `pony`, `fjord`: the animation module's kinds) and its
//!   height at the withers, its four gaits' speeds, how long it can gallop from fresh, what its
//!   saddlebags carry, its price and the stable that sells it (and which stall), or the person
//!   who lends it (a farm's cob).
//! * **Yours** ([`Steeds`] on the player, saved): the horses you own or are lent, each with its
//!   wind, where it was left and which way it faced, and the one you are on.
//! * **Gaits** ([`Gait`]): walk, trot, canter, gallop. Riding (the skill) makes a horse a little
//!   faster under you ([`speed`]) and is learned by riding at a trot or better ([`riding_xp`]).
//!   A gallop spends the horse's wind; a canter spends a little; a trot, a walk and standing
//!   give it back ([`wind_rate`]). A blown horse won't gallop until it has its wind back
//!   ([`BLOWN_BACK`]).
//! * **The whistle** ([`call_range`]): a horse in earshot comes; with Rider's bond (Riding,
//!   adept) it comes from anywhere it was left.
//! * **Saddlebags** ([`CarryExtra`]): while your horse is with you (ridden, or near), what its
//!   bags hold adds to what you can carry.
//! * **The road** ([`pace_kmh`]): riding, a trip takes the road's km at a horse's pace instead of
//!   a walk's.

use std::collections::BTreeMap;

use engine_core::prelude::*;
use engine_world::StoryEvent;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::{arg_str, bump, who};
use crate::items::Belongings;
use crate::skills::Skills;
use crate::{RpgRecords, items};

/// The bodies the animation module builds for horses.
pub const BODIES: [&str; 3] = ["horse", "pony", "fjord"];
/// A horse whose wind is under this won't gallop ...
pub const BLOWN: f32 = 0.02;
/// ... until it has this much back.
pub const BLOWN_BACK: f32 = 0.35;
/// A horse hears the whistle this far, m (from anywhere with Rider's bond).
pub const WHISTLE_M: f64 = 160.0;
/// Your horse's bags carry for you while it is this near, m.
pub const BAGS_NEAR_M: f64 = 30.0;
/// The road at a riding pace, km an hour (a walk and a trot, resting the horse).
pub const RIDE_KMH: f64 = 9.0;
/// Riding experience for each 100 m at a trot, a canter, a gallop.
pub const XP_PER_100M: [f32; 3] = [0.5, 0.9, 1.4];

/// A horse there is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HorseDef {
    pub id: String,
    /// Its name ("Hazel").
    pub name: String,
    /// What it is, in words ("bay riding mare").
    pub breed: String,
    /// The body the animation module builds: `horse`, `pony` or `fjord`.
    pub body: String,
    /// Height at the withers, m.
    pub withers: f32,
    /// Seeds its coat and build.
    pub seed: u64,
    /// Walk, trot, canter, gallop, m/s.
    pub gaits: [f32; 4],
    /// How long it gallops from fresh, s.
    pub wind_s: f32,
    /// What its saddlebags carry, kg.
    pub carry_kg: f32,
    /// What it costs, chits (0: not for sale).
    pub price: u64,
    /// The stable that sells it (a place id: `halfbell.stable`), and its stall there (from 0).
    pub sold_at: String,
    pub stall: u32,
    /// The person who lends it (a person id), and where it stands when nobody rides it (a
    /// place id: `farm`).
    pub lent_by: String,
    pub home: String,
    /// What the seller says of it. STAND-IN.
    pub text: String,
}

impl Default for HorseDef {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            breed: String::new(),
            body: "horse".into(),
            withers: 1.6,
            seed: 0,
            gaits: [1.6, 3.6, 6.5, 10.5],
            wind_s: 60.0,
            carry_kg: 40.0,
            price: 0,
            sold_at: String::new(),
            stall: 0,
            lent_by: String::new(),
            home: String::new(),
            text: String::new(),
        }
    }
}

/// How a horse goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub enum Gait {
    #[default]
    Stand,
    Walk,
    Trot,
    Canter,
    Gallop,
}

impl Gait {
    pub const ALL: [Gait; 5] = [
        Gait::Stand,
        Gait::Walk,
        Gait::Trot,
        Gait::Canter,
        Gait::Gallop,
    ];

    /// 0 standing .. 4 galloping (the rider's `ride_gait`).
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn word(self) -> &'static str {
        match self {
            Gait::Stand => "standing",
            Gait::Walk => "walking",
            Gait::Trot => "trotting",
            Gait::Canter => "cantering",
            Gait::Gallop => "galloping",
        }
    }

    /// One gait up (a gallop stays one).
    pub fn up(self) -> Gait {
        Gait::ALL[(self.index() + 1).min(4)]
    }

    /// One gait down (standing stays standing).
    pub fn down(self) -> Gait {
        Gait::ALL[self.index().saturating_sub(1)]
    }
}

/// One of the player's horses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Steed {
    /// Its record.
    pub id: String,
    /// Lent, not owned (its record's `lent_by` lends it).
    pub lent: bool,
    /// Its wind, 0 (blown) .. 1.
    pub wind: f32,
    /// Blown, and not yet back to [`BLOWN_BACK`].
    pub blown: bool,
    /// Where it was left (world, m) and which way it faced (radians about up), or none: at
    /// its stall or home.
    pub at: Option<[f64; 3]>,
    pub yaw: f32,
    /// Metres ridden at each of trot, canter and gallop, toward the next skill use.
    pub ridden_m: [f32; 3],
    /// Stolen from this place (where it was sold), if it was (the game's horse theft).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stolen_from: Option<String>,
}

impl Default for Steed {
    fn default() -> Self {
        Self {
            id: String::new(),
            lent: false,
            wind: 1.0,
            blown: false,
            at: None,
            yaw: 0.0,
            ridden_m: [0.0; 3],
            stolen_from: None,
        }
    }
}

/// The player's horses. Saved.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Steeds {
    pub horses: Vec<Steed>,
    /// The one being ridden (its record id).
    pub riding: Option<String>,
}

impl Steeds {
    pub fn get(&self, id: &str) -> Option<&Steed> {
        self.horses.iter().find(|s| s.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Steed> {
        self.horses.iter_mut().find(|s| s.id == id)
    }

    pub fn has(&self, id: &str) -> bool {
        self.get(id).is_some()
    }
}

/// More a body can carry for now (a horse's saddlebags near): added to its carry limit.
#[derive(Component, Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct CarryExtra {
    pub kg: f32,
}

/// How fast `horse` goes at `gait` under a rider of `riding` skill (0..100), m/s: its record's
/// speed, up to a tenth more for a master.
pub fn speed(horse: &HorseDef, gait: Gait, riding: u32) -> f32 {
    let base = match gait {
        Gait::Stand => 0.0,
        g => horse.gaits[g.index() - 1],
    };
    base * (1.0 + 0.1 * riding.min(100) as f32 / 100.0)
}

/// How its wind changes at `gait`, a share of full a second: a gallop spends all of it in its
/// `wind_s`, a canter a quarter as fast; a trot gives it back over two minutes, a walk over a
/// minute, standing over 40 s.
pub fn wind_rate(horse: &HorseDef, gait: Gait) -> f32 {
    let full = horse.wind_s.max(5.0);
    match gait {
        Gait::Gallop => -1.0 / full,
        Gait::Canter => -0.25 / full,
        Gait::Trot => 1.0 / 120.0,
        Gait::Walk => 1.0 / 60.0,
        Gait::Stand => 1.0 / 40.0,
    }
}

/// `dt` s at `gait`: the wind spent or got back, and whether it is blown (the gait it can
/// keep: a blown horse drops to a canter until it has its wind back).
pub fn breathe(steed: &mut Steed, horse: &HorseDef, gait: Gait, dt: f32) -> Gait {
    steed.wind = (steed.wind + wind_rate(horse, gait) * dt).clamp(0.0, 1.0);
    if steed.wind <= BLOWN {
        steed.blown = true;
    } else if steed.blown && steed.wind >= BLOWN_BACK {
        steed.blown = false;
    }
    if steed.blown && gait == Gait::Gallop {
        Gait::Canter
    } else {
        gait
    }
}

/// `metres` ridden at `gait`: the skill experience they earn once a full 100 m at a gait is
/// ridden (0 below a trot).
pub fn riding_xp(steed: &mut Steed, gait: Gait, metres: f32) -> f32 {
    let k = match gait {
        Gait::Trot => 0,
        Gait::Canter => 1,
        Gait::Gallop => 2,
        _ => return 0.0,
    };
    steed.ridden_m[k] += metres.max(0.0);
    let whole = (steed.ridden_m[k] / 100.0).floor();
    steed.ridden_m[k] -= whole * 100.0;
    whole * XP_PER_100M[k]
}

/// How far the whistle carries for a rider with `skills`, m (unlimited with Rider's bond).
pub fn call_range(skills: Option<&Skills>) -> f64 {
    if skills.is_some_and(|s| s.has_perk("riding", "riders_bond")) {
        f64::INFINITY
    } else {
        WHISTLE_M
    }
}

/// The player's pace on the road, km an hour: a walk's, or a horse's while riding.
pub fn pace_kmh(world: &World, player: Entity) -> f64 {
    if world
        .get::<Steeds>(player)
        .is_some_and(|s| s.riding.is_some())
    {
        RIDE_KMH
    } else {
        crate::travel::WALK_KMH
    }
}

/// Buys `id` for `player` at its stable: its price in chits, and it is theirs (standing in its
/// stall until they ride it). The story hears `horse_bought` (item: the horse, place: the
/// stable, amount: the price).
pub fn buy(world: &mut World, player: Entity, id: &str) -> Result<HorseDef, String> {
    let def = world
        .resource::<RpgRecords>()
        .horses
        .get(id)
        .cloned()
        .ok_or_else(|| format!("No horse '{id}'."))?;
    if def.price == 0 || def.sold_at.is_empty() {
        return Err(format!("{} isn't for sale.", def.name));
    }
    if world.get::<Steeds>(player).is_some_and(|s| s.has(id)) {
        return Err(format!("{} is yours already.", def.name));
    }
    let chits = world.get::<Belongings>(player).map_or(0, |b| b.chits);
    if chits < def.price {
        return Err(format!(
            "{} costs {}; you have {}.",
            def.name,
            items::money_text(def.price),
            items::money_text(chits)
        ));
    }
    if let Some(mut b) = world.get_mut::<Belongings>(player) {
        b.chits -= def.price;
    }
    give(world, player, id, false);
    world.write_message(StoryEvent {
        kind: "horse_bought".into(),
        actor: Some(player),
        item: def.id.clone(),
        place: def.sold_at.clone(),
        amount: def.price as f64,
        ..Default::default()
    });
    bump(world);
    Ok(def)
}

/// `id` becomes the player's (or lent to them), fresh and where its record keeps it.
pub fn give(world: &mut World, player: Entity, id: &str, lent: bool) {
    if world.get::<Steeds>(player).is_none() {
        world.entity_mut(player).insert(Steeds::default());
    }
    let mut s = world.get_mut::<Steeds>(player).unwrap();
    if !s.has(id) {
        s.horses.push(Steed {
            id: id.to_string(),
            lent,
            ..Default::default()
        });
    }
}

/// The horses there are, as the player sees them: {horses [{id, name, breed, body, withers,
/// gaits, wind_s, carry_kg, price, price_words, sold_at, stall, lent_by, yours, lent, wind,
/// riding}], riding}.
pub fn horses_json(world: &World, player: Option<Entity>) -> Value {
    let steeds = player
        .and_then(|p| world.get::<Steeds>(p))
        .cloned()
        .unwrap_or_default();
    let list: Vec<Value> = world
        .resource::<RpgRecords>()
        .horses
        .values()
        .map(|h| {
            let mine = steeds.get(&h.id);
            json!({
                "id": h.id, "name": h.name, "breed": h.breed, "body": h.body,
                "withers": h.withers, "gaits": h.gaits, "wind_s": h.wind_s,
                "carry_kg": h.carry_kg, "price": h.price,
                "price_words": items::money_text(h.price), "sold_at": h.sold_at,
                "stall": h.stall, "lent_by": h.lent_by, "home": h.home,
                "yours": mine.is_some(), "lent": mine.is_some_and(|m| m.lent),
                "wind": mine.map(|m| m.wind),
                "riding": steeds.riding.as_deref() == Some(h.id.as_str()),
            })
        })
        .collect();
    json!({"horses": list, "riding": steeds.riding})
}

/// Problems with the horse records.
pub fn check(records: &RpgRecords) -> Vec<String> {
    let mut out = Vec::new();
    let mut stalls: BTreeMap<(&str, u32), &str> = BTreeMap::new();
    for h in records.horses.values() {
        if !BODIES.contains(&h.body.as_str()) {
            out.push(format!("horse '{}': no body '{}'", h.id, h.body));
        }
        if !(0.9..=2.0).contains(&h.withers) {
            out.push(format!("horse '{}': withers {} m", h.id, h.withers));
        }
        if h.gaits.windows(2).any(|w| w[1] <= w[0]) || h.gaits[0] <= 0.0 {
            out.push(format!("horse '{}': gaits {:?} must rise", h.id, h.gaits));
        }
        if h.sold_at.is_empty() == (h.price > 0) {
            out.push(format!(
                "horse '{}': a price needs a stable that sells it (and the other way)",
                h.id
            ));
        }
        if h.sold_at.is_empty() && h.lent_by.is_empty() {
            out.push(format!("horse '{}': neither sold nor lent", h.id));
        }
        if !h.sold_at.is_empty()
            && let Some(other) = stalls.insert((h.sold_at.as_str(), h.stall), h.id.as_str())
        {
            out.push(format!(
                "horse '{}': stall {} at {} is '{other}''s",
                h.id, h.stall, h.sold_at
            ));
        }
    }
    out
}

pub fn register(app: &mut App) {
    use engine_world::SaveAppExt;
    app.register_component::<Steeds>(
        "The player's horses: each {id (its record), lent, wind 0..1, blown, at (where it was \
         left), yaw}, and the one ridden.",
    )
    .register_component::<CarryExtra>(
        "More a body can carry for now (a horse's saddlebags near), kg: added to its carry \
         limit.",
    )
    .save_component::<Steeds>();
    app.register_api(
        "rpg.horses",
        "The horses there are and yours: {horses [{id, name, breed, body, withers, gaits (walk, \
         trot, canter, gallop m/s), wind_s, carry_kg, price, price_words, sold_at, stall, \
         lent_by, home, yours, lent, wind, riding}], riding}.",
        "{}",
        |world, args| {
            let p = who(world, &args).ok();
            Ok(horses_json(world, p))
        },
    )
    .register_api(
        "rpg.buy_horse",
        "Buys a horse at its stable: {id}. Its price in chits; it is yours, in its stall. \
         Returns {ok, horse, paid} or why not.",
        r#"{"id": "hazel"}"#,
        |world, args| {
            let p = who(world, &args)?;
            let id = arg_str(&args, "id")?.to_string();
            match buy(world, p, &id) {
                Ok(h) => Ok(json!({"ok": true, "horse": h.id, "paid": h.price})),
                Err(e) => Ok(json!({"ok": false, "why": e})),
            }
        },
    )
    .register_api(
        "rpg.give_horse",
        "A horse becomes the player's for nothing (a story's gift, a test): {id, lent?}.",
        r#"{"id": "hazel"}"#,
        |world, args| {
            let p = who(world, &args)?;
            let id = arg_str(&args, "id")?.to_string();
            if !world.resource::<RpgRecords>().horses.contains_key(&id) {
                return Err(format!("no horse '{id}'"));
            }
            let lent = args["lent"].as_bool().unwrap_or(false);
            give(world, p, &id, lent);
            bump(world);
            Ok(json!({"ok": true, "horse": id}))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hazel() -> HorseDef {
        RpgRecords::base().horses.get("hazel").cloned().unwrap()
    }

    #[test]
    fn the_records_hold_together() {
        let r = RpgRecords::base();
        assert!(r.horses.len() >= 5, "{:?}", r.horses.keys());
        assert_eq!(check(&r), Vec::<String>::new());
        // The wiki: a horse is 15 ascents.
        assert_eq!(r.horses["hazel"].price, 1500);
        assert!(
            r.horses.values().any(|h| !h.lent_by.is_empty()),
            "a lent cob"
        );
    }

    #[test]
    fn gaits_wind_and_the_skill() {
        let h = hazel();
        assert_eq!(speed(&h, Gait::Stand, 50), 0.0);
        assert!(speed(&h, Gait::Gallop, 100) > speed(&h, Gait::Gallop, 0) * 1.09);
        let mut s = Steed::default();
        // A gallop from fresh blows it in its wind_s, then it can only canter.
        let mut t = 0.0;
        while breathe(&mut s, &h, Gait::Gallop, 0.5) == Gait::Gallop {
            t += 0.5;
            assert!(t < h.wind_s + 2.0, "blows in time");
        }
        assert!(t > h.wind_s * 0.9, "{t}");
        assert!(s.blown);
        // Standing gives it back; it gallops again past BLOWN_BACK.
        while s.blown {
            breathe(&mut s, &h, Gait::Stand, 1.0);
        }
        assert!(s.wind >= BLOWN_BACK);
        assert_eq!(breathe(&mut s, &h, Gait::Gallop, 0.1), Gait::Gallop);
        // A walk earns nothing; 250 m at a gallop earns two hundreds' worth.
        assert_eq!(riding_xp(&mut s, Gait::Walk, 500.0), 0.0);
        assert_eq!(riding_xp(&mut s, Gait::Gallop, 250.0), 2.0 * XP_PER_100M[2]);
        assert!((s.ridden_m[2] - 50.0).abs() < 1e-3);
        assert_eq!(Gait::Trot.up(), Gait::Canter);
        assert_eq!(Gait::Stand.down(), Gait::Stand);
    }
}
