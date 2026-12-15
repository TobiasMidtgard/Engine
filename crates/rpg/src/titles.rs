//! Titles (wiki play/titles.md): names the world gives you for what you have done, each with a
//! real power, earned by deeds and never by levels, worn a few at a time.
//!
//! * **Records** ([`TitleDef`], kind `title`, `assets/records/rpg/titles.json`, made from the
//!   wiki by `crates/rpg/data/titles_from_wiki.py`): the name, its group, the wiki's words for
//!   how it is earned and what it does, the deed the game counts and how many earn it, and the
//!   powers the rules read while it is worn.
//! * **Deeds** ([`Deeds`] on the player, saved): counters by deed (`pockets`, `armies`,
//!   `breakthroughs`, `protected`...) and sets where only different ones count (`faces`: each
//!   disguise passed as). The rules count what they see themselves (pockets picked unfelt, a
//!   large force put down alone, a breakthrough past a skill's limit, fights with an ally at
//!   your side, the disguises you wear); a story or another module counts the rest with
//!   `rpg.title_deed`, or hands a title over with `rpg.grant_title`.
//! * **Earned** ([`Titles`] on the player, saved): the titles earned, when, and the ones worn.
//!   A new title is worn at once if a slot is free. Slots ([`slots`]): two, and one more every
//!   twenty levels, at most five ("more as you grow"). Swap them at any rest (the game asks the
//!   rules only where a rest is allowed).
//! * **Powers** ([`Titles::scale`], [`Titles::bonus`]): what the worn titles add up to. Keys
//!   ending in `_scale` multiply (1 is no change), the rest add (0 is none). The rules read
//!   `mark_aware_scale` (Light Fingers: a mark notices a hand in their pocket less),
//!   `disguise_hold` (Ten Faces: a disguise passes better), `surrounded_cut` (Army of One: each
//!   foe past the second within 6 m takes this off every blow, three at most) and `ward_allies`
//!   (Shield of the Weak: your party within 8 m takes this much less), through [`TitleGuard`].
//!   The rest wait for the modules they belong to (NPC AI's sightings, Magic's heals and
//!   storms, Movement's falls) and are in `rpg.titles` for them.
//! * **Said** ([`TitleEarned`] and the story word `title`, item: the title's id): the game shows
//!   the revelation, and the people about react.
//!
//! As in Fable, where the villagers call you by your title, and Shadow of Mordor, where a deed
//! names the one who did it; but here every title does something.

use std::collections::{BTreeMap, BTreeSet};

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_world::{GameClock, StoryEvent};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::{arg_str, bump, who};
use crate::stats::{Progress, Vitals};
use crate::{RpgEvent, RpgRecords};

/// Foes within this of you count as surrounding you, m.
pub const SURROUNDED_M: f64 = 6.0;
/// Your party within this shares Shield of the Weak's ward, m.
pub const WARD_M: f64 = 8.0;
/// A large force put down alone: this many foes ...
pub const ARMY: usize = 5;
/// ... within this, game-free real seconds of each other.
pub const ARMY_S: f64 = 90.0;
/// One fight with an ally at your side counts once in this long, s.
pub const FIGHT_S: f64 = 60.0;

/// A title there is.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TitleDef {
    pub id: String,
    pub name: String,
    /// The wiki's group: "Stealth and thievery", "Combat", "Magic", "The world".
    pub group: String,
    /// The wiki's words: how it is earned, what it does.
    pub earned_by: String,
    pub power: String,
    /// The deed counted ([`Deeds`]), and how many earn it; empty: the story hands it over.
    pub deed: String,
    pub count: u32,
    /// What the rules read while it is worn.
    pub powers: BTreeMap<String, f32>,
    /// What people near say when you earn it (`{Title}`, `{them}`): stand-ins.
    pub reacts: Vec<String>,
}

/// A title earned, and when (game hours since the first day's midnight).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Earned {
    pub id: String,
    pub at_h: f64,
}

/// The titles a body has earned and wears. On the player; saved.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Titles {
    pub earned: Vec<Earned>,
    pub worn: Vec<String>,
    /// What the worn titles add up to (kept from the records by [`refresh_powers`]).
    #[serde(skip)]
    pub powers: BTreeMap<String, f32>,
}

impl Titles {
    pub fn has(&self, id: &str) -> bool {
        self.earned.iter().any(|e| e.id == id)
    }

    pub fn wears(&self, id: &str) -> bool {
        self.worn.iter().any(|w| w == id)
    }

    /// A multiplying power of the worn titles (1: none).
    pub fn scale(&self, key: &str) -> f32 {
        self.powers.get(key).copied().unwrap_or(1.0)
    }

    /// An adding power of the worn titles (0: none).
    pub fn bonus(&self, key: &str) -> f32 {
        self.powers.get(key).copied().unwrap_or(0.0)
    }
}

/// What a body has done that titles are earned by. On the player; saved.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Deeds {
    pub counts: BTreeMap<String, f64>,
    /// Deeds where only different ones count (`faces`: the disguises passed as).
    pub sets: BTreeMap<String, BTreeSet<String>>,
    /// Foes put down lately (seconds), and whether an ally stood by; the last fight counted
    /// for `protected`.
    #[serde(skip)]
    kills: Vec<(f64, bool)>,
    #[serde(skip)]
    fought_with_ally_s: Option<f64>,
}

impl Deeds {
    /// How much of `deed` is done: its counter, or how many different ones of its set.
    pub fn get(&self, deed: &str) -> f64 {
        self.counts.get(deed).copied().unwrap_or(0.0)
            + self.sets.get(deed).map_or(0.0, |s| s.len() as f64)
    }
}

/// How much of a blow a body takes, from titles worn (theirs or an ally's): written each frame
/// by [`guard`], read where damage takes health.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct TitleGuard {
    pub taken: f32,
}

/// A title was earned (`worn`: put on at once).
#[derive(Message, Debug, Clone, PartialEq)]
pub struct TitleEarned {
    pub who: Entity,
    pub id: String,
    pub name: String,
    pub worn: bool,
}

/// How many titles a body can wear at `level`: two, one more every twenty levels, at most five.
pub fn slots(level: u32) -> usize {
    (2 + level / 20).min(5) as usize
}

/// What `worn` titles add up to: `_scale` keys multiply, the rest add.
pub fn combine(defs: &BTreeMap<String, TitleDef>, worn: &[String]) -> BTreeMap<String, f32> {
    let mut out: BTreeMap<String, f32> = BTreeMap::new();
    for def in worn.iter().filter_map(|w| defs.get(w)) {
        for (k, v) in &def.powers {
            if k.ends_with("_scale") {
                *out.entry(k.clone()).or_insert(1.0) *= v;
            } else {
                *out.entry(k.clone()).or_insert(0.0) += v;
            }
        }
    }
    out
}

fn level_of(world: &World, e: Entity) -> u32 {
    world.get::<Progress>(e).map_or(1, |p| p.level)
}

fn hours_now(world: &World) -> f64 {
    world
        .get_resource::<GameClock>()
        .map_or(0.0, |c| c.seconds / 3600.0)
}

fn deeds_mut(world: &mut World, e: Entity) -> Option<Mut<'_, Deeds>> {
    world.get_entity(e).ok()?;
    if world.get::<Deeds>(e).is_none() {
        world.entity_mut(e).insert(Deeds::default());
    }
    world.get_mut::<Deeds>(e)
}

/// `who` did `deed` `n` more times; any title it earns is granted.
pub fn count(world: &mut World, who: Entity, deed: &str, n: f64) {
    if let Some(mut d) = deeds_mut(world, who) {
        *d.counts.entry(deed.to_string()).or_insert(0.0) += n;
    }
    earn_due(world, who);
}

/// `who` did `deed` with `key` (only different keys count); any title it earns is granted.
pub fn note(world: &mut World, who: Entity, deed: &str, key: &str) {
    if let Some(mut d) = deeds_mut(world, who) {
        d.sets
            .entry(deed.to_string())
            .or_default()
            .insert(key.to_string());
    }
    earn_due(world, who);
}

/// Grants every title whose deed is done.
pub fn earn_due(world: &mut World, who: Entity) {
    let Some(deeds) = world.get::<Deeds>(who).cloned() else {
        return;
    };
    let due: Vec<String> = world
        .resource::<RpgRecords>()
        .titles
        .values()
        .filter(|t| !t.deed.is_empty() && t.count > 0 && deeds.get(&t.deed) >= f64::from(t.count))
        .map(|t| t.id.clone())
        .collect();
    for id in due {
        let _ = grant(world, who, &id);
    }
}

/// `who` earns title `id` (worn at once if a slot is free). `Ok(false)`: had it already.
pub fn grant(world: &mut World, who: Entity, id: &str) -> Result<bool, String> {
    let def = world
        .resource::<RpgRecords>()
        .titles
        .get(id)
        .cloned()
        .ok_or_else(|| format!("no title '{id}'"))?;
    world
        .get_entity(who)
        .map_err(|_| "no such body".to_string())?;
    if world.get::<Titles>(who).is_none() {
        world.entity_mut(who).insert(Titles::default());
    }
    if world.get::<Titles>(who).is_some_and(|t| t.has(id)) {
        return Ok(false);
    }
    let at_h = hours_now(world);
    let free = slots(level_of(world, who));
    let defs = world.resource::<RpgRecords>().titles.clone();
    let worn = {
        let mut t = world.get_mut::<Titles>(who).unwrap();
        t.earned.push(Earned {
            id: id.to_string(),
            at_h,
        });
        let wear = t.worn.len() < free;
        if wear {
            t.worn.push(id.to_string());
        }
        t.powers = combine(&defs, &t.worn);
        wear
    };
    world.write_message(TitleEarned {
        who,
        id: id.to_string(),
        name: def.name.clone(),
        worn,
    });
    world.write_message(StoryEvent {
        kind: "title".into(),
        actor: Some(who),
        target: None,
        item: id.to_string(),
        place: String::new(),
        amount: 1.0,
    });
    bump(world);
    Ok(true)
}

/// Puts title `id` on (`on`) or takes it off. Wearing needs a free slot.
pub fn wear(world: &mut World, who: Entity, id: &str, on: bool) -> Result<(), String> {
    let defs = world.resource::<RpgRecords>().titles.clone();
    let def = defs.get(id).ok_or_else(|| format!("no title '{id}'"))?;
    let free = slots(level_of(world, who));
    let mut t = world.get_mut::<Titles>(who).ok_or("no titles earned yet")?;
    if !t.has(id) {
        return Err(format!("{} isn't yours yet", def.name));
    }
    if on && !t.wears(id) {
        if t.worn.len() >= free {
            return Err(format!(
                "you wear {free} titles already: take one off first"
            ));
        }
        t.worn.push(id.to_string());
    } else if !on {
        t.worn.retain(|w| w != id);
    }
    t.powers = combine(&defs, &t.worn);
    bump(world);
    Ok(())
}

/// Every title, and where `who` stands with each.
pub fn titles_json(world: &mut World, who: Option<Entity>) -> Value {
    let defs = world.resource::<RpgRecords>().titles.clone();
    let mine = who.and_then(|e| world.get::<Titles>(e).cloned());
    let deeds = who.and_then(|e| world.get::<Deeds>(e).cloned());
    let level = who.map_or(1, |e| level_of(world, e));
    let mut all: Vec<&TitleDef> = defs.values().collect();
    // As the wiki lists them: by group, then name.
    all.sort_by(|a, b| (group_order(&a.group), &a.name).cmp(&(group_order(&b.group), &b.name)));
    let rows: Vec<Value> = all
        .iter()
        .map(|t| {
            let earned = mine
                .as_ref()
                .and_then(|m| m.earned.iter().find(|e| e.id == t.id));
            json!({
                "id": t.id, "name": t.name, "group": t.group,
                "earned_by": t.earned_by, "power": t.power,
                "deed": t.deed, "count": t.count,
                "done": deeds.as_ref().map_or(0.0, |d| d.get(&t.deed)),
                "earned": earned.is_some(),
                "at_h": earned.map(|e| e.at_h),
                "worn": mine.as_ref().is_some_and(|m| m.wears(&t.id)),
                "powers": t.powers,
            })
        })
        .collect();
    json!({
        "slots": slots(level),
        "worn": mine.as_ref().map_or(vec![], |m| m.worn.clone()),
        "earned": mine.as_ref().map_or(0, |m| m.earned.len()),
        "powers": mine.as_ref().map(|m| m.powers.clone()).unwrap_or_default(),
        "titles": rows,
    })
}

/// The wiki's order of the groups.
pub fn group_order(group: &str) -> usize {
    match group {
        "Stealth and thievery" => 0,
        "Combat" => 1,
        "Magic" => 2,
        "The world" => 3,
        _ => 4,
    }
}

/// Problems in the title records.
pub fn check(records: &RpgRecords) -> Vec<String> {
    let mut out = Vec::new();
    for t in records.titles.values() {
        if t.name.is_empty() || t.power.is_empty() {
            out.push(format!("title '{}': no name or power", t.id));
        }
        if t.deed.is_empty() != (t.count == 0) {
            out.push(format!(
                "title '{}': a deed needs a count, and a count a deed",
                t.id
            ));
        }
        if t.powers.is_empty() {
            out.push(format!("title '{}': no powers", t.id));
        }
    }
    out
}

/// Counts what the rules see (`Update`): pockets picked unfelt are counted where they are
/// picked; here, breakthroughs, disguises worn, and foes put down (a large force alone, or a
/// fight with an ally at your side).
pub fn watch(world: &mut World, mut seen: Local<MessageCursor<RpgEvent>>) {
    let events: Vec<RpgEvent> = match world.get_resource::<Messages<RpgEvent>>() {
        Some(m) => seen.read(m).cloned().collect(),
        None => return,
    };
    if events.is_empty() || !world.contains_resource::<RpgRecords>() {
        return;
    }
    let now = world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.elapsed_secs_f64());
    for ev in events {
        match ev {
            RpgEvent::Breakthrough { who, .. } => count(world, who, "breakthroughs", 1.0),
            RpgEvent::Disguised { who, item, .. } => note(world, who, "faces", &item),
            RpgEvent::Slain { who, .. } => slain(world, who, now),
            _ => {}
        }
    }
}

/// A foe put down by `who` at `now` (s).
fn slain(world: &mut World, who: Entity, now: f64) {
    let at = world.get::<Transform>(who).map(|t| t.translation);
    let allies: Vec<Entity> = world
        .get::<crate::party::Party>(who)
        .map(|p| p.members.iter().filter_map(|m| m.who).collect())
        .unwrap_or_default();
    let ally_near = at.is_some_and(|a| {
        allies.iter().any(|&m| {
            world
                .get::<Transform>(m)
                .is_some_and(|t| t.translation.distance(a) <= 15.0)
        })
    });
    let Some((army, protected)) = deeds_mut(world, who).map(|mut d| {
        d.kills.retain(|(s, _)| now - s <= ARMY_S);
        d.kills.push((now, ally_near));
        let army = d.kills.len() >= ARMY && allies.is_empty();
        if army {
            d.kills.clear();
        }
        let protected = ally_near && d.fought_with_ally_s.is_none_or(|s| now - s > FIGHT_S);
        if protected {
            d.fought_with_ally_s = Some(now);
        }
        (army, protected)
    }) else {
        return;
    };
    if army {
        count(world, who, "armies", 1.0);
    }
    if protected {
        count(world, who, "protected", 1.0);
    }
}

/// Keeps each body's worn powers as its records say (`Update`; after a load, the saved titles
/// come without them).
pub fn refresh_powers(records: Res<RpgRecords>, mut q: Query<&mut Titles, Changed<Titles>>) {
    for mut t in &mut q {
        let p = combine(&records.titles, &t.worn);
        if p != t.powers {
            t.bypass_change_detection().powers = p;
        }
    }
}

/// Writes [`TitleGuard`] (`Update`): Army of One's cut while foes surround its wearer, Shield
/// of the Weak's ward on the wearer's party near.
#[allow(clippy::type_complexity)]
pub fn guard(
    mut commands: Commands,
    wearers: Query<(Entity, &Transform, &Titles, Option<&crate::party::Party>)>,
    foes: Query<(&Transform, &Vitals), With<crate::foes::FoeLevel>>,
    bodies: Query<&Transform>,
    guarded: Query<(Entity, &TitleGuard)>,
) {
    let mut want: BTreeMap<Entity, f32> = BTreeMap::new();
    for (e, t, titles, party) in &wearers {
        let cut = titles.bonus("surrounded_cut");
        if cut > 0.0 {
            let near = foes
                .iter()
                .filter(|(f, v)| !v.down && f.translation.distance(t.translation) <= SURROUNDED_M)
                .count();
            let past = near.saturating_sub(2).min(3) as f32;
            if past > 0.0 {
                let w = want.entry(e).or_insert(1.0);
                *w = w.min(1.0 - cut * past);
            }
        }
        let ward = titles.bonus("ward_allies");
        if ward > 0.0
            && let Some(p) = party
        {
            for m in p.members.iter().filter_map(|m| m.who) {
                if bodies
                    .get(m)
                    .is_ok_and(|b| b.translation.distance(t.translation) <= WARD_M)
                {
                    let w = want.entry(m).or_insert(1.0);
                    *w = w.min(1.0 - ward);
                }
            }
        }
    }
    for (e, g) in &guarded {
        if !want.contains_key(&e) {
            commands.entity(e).remove::<TitleGuard>();
        } else if want.get(&e).is_some_and(|w| (*w - g.taken).abs() < 1e-4) {
            want.remove(&e);
        }
    }
    for (e, taken) in want {
        commands.entity(e).insert(TitleGuard { taken });
    }
}

pub fn register(app: &mut App) {
    use engine_world::SaveAppExt;
    app.add_message::<TitleEarned>()
        .register_component::<Titles>(
            "Titles a body has earned ({id, at_h}) and wears (ids); powers: what the worn ones \
             add up to.",
        )
        .register_component::<Deeds>(
            "What a body has done that titles are earned by: counts by deed, and sets where \
             only different ones count.",
        )
        .save_component::<Titles>()
        .save_component::<Deeds>();
    app.add_systems(Update, (watch, refresh_powers, guard).chain());
    app.register_api(
        "rpg.titles",
        "Every title and where the player stands with it: {slots, worn, earned, powers, titles \
         [{id, name, group, earned_by, power, deed, count, done, earned, at_h, worn, powers}]}.",
        "{}",
        |world, args| {
            let p = who(world, &args).ok();
            Ok(titles_json(world, p))
        },
    )
    .register_api(
        "rpg.wear_title",
        "Puts on or takes off an earned title: {id, on (default true)}. The game asks only \
         where a rest is allowed. Returns {ok} or why not.",
        r#"{"id": "light_fingers", "on": true}"#,
        |world, args| {
            let p = who(world, &args)?;
            let id = arg_str(&args, "id")?.to_string();
            let on = args["on"].as_bool().unwrap_or(true);
            Ok(match wear(world, p, &id, on) {
                Ok(()) => json!({"ok": true}),
                Err(e) => json!({"ok": false, "why": e}),
            })
        },
    )
    .register_api(
        "rpg.title_deed",
        "Counts a deed titles are earned by (a story's or another module's): {deed, n \
         (default 1)} or {deed, key} where only different keys count. Returns {ok, done, \
         earned: [ids of titles it earned]}.",
        r#"{"deed": "freed", "n": 1}"#,
        |world, args| {
            let p = who(world, &args)?;
            let deed = arg_str(&args, "deed")?.to_string();
            let before: Vec<String> = world
                .get::<Titles>(p)
                .map(|t| t.earned.iter().map(|e| e.id.clone()).collect())
                .unwrap_or_default();
            match args["key"].as_str() {
                Some(key) => note(world, p, &deed, key),
                None => count(world, p, &deed, args["n"].as_f64().unwrap_or(1.0)),
            }
            let now: Vec<String> = world
                .get::<Titles>(p)
                .map(|t| t.earned.iter().map(|e| e.id.clone()).collect())
                .unwrap_or_default();
            let done = world.get::<Deeds>(p).map_or(0.0, |d| d.get(&deed));
            bump(world);
            Ok(json!({
                "ok": true,
                "done": done,
                "earned": now.into_iter().filter(|i| !before.contains(i)).collect::<Vec<_>>(),
            }))
        },
    )
    .register_api(
        "rpg.grant_title",
        "Hands the player a title (a story's great deed): {id}. Returns {ok, new}.",
        r#"{"id": "breaker_of_chains"}"#,
        |world, args| {
            let p = who(world, &args)?;
            let id = arg_str(&args, "id")?.to_string();
            let new = grant(world, p, &id)?;
            Ok(json!({"ok": true, "new": new}))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_records_come_from_the_wiki_and_hold_together() {
        let r = RpgRecords::base();
        assert!(r.titles.len() >= 24, "{}", r.titles.len());
        assert!(check(&r).is_empty(), "{:?}", check(&r));
        let lf = &r.titles["light_fingers"];
        assert_eq!(lf.name, "Light Fingers");
        assert_eq!((lf.deed.as_str(), lf.count), ("pockets", 100));
        assert!(lf.power.contains("Pickpocketing is faster"));
    }

    #[test]
    fn slots_grow_and_powers_add_up() {
        assert_eq!(slots(1), 2);
        assert_eq!(slots(20), 3);
        assert_eq!(slots(99), 5);
        let r = RpgRecords::base();
        let p = combine(
            &r.titles,
            &[
                "light_fingers".into(),
                "army_of_one".into(),
                "ten_faces".into(),
            ],
        );
        assert!((p["mark_aware_scale"] - 0.7).abs() < 1e-6);
        assert!((p["surrounded_cut"] - 0.1).abs() < 1e-6);
        assert!((p["disguise_hold"] - 0.1).abs() < 1e-6);
        let t = Titles {
            powers: p,
            ..Default::default()
        };
        assert_eq!(t.scale("heal_scale"), 1.0);
        assert_eq!(t.bonus("ward_allies"), 0.0);
    }
}
