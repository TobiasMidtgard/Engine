//! The `rpg.*` API: everything a game, a script, a conversation or an agent does with the
//! rules. Calls that act for someone take `who` (an entity id or name); without it they act
//! for the player (the body with `Progress` and `Interactor`, else the first with `Progress`).
//! Services that can fail in play (pay, give, take, train, buy, sell) answer `{ok, why}`
//! instead of an error, so a conversation can branch on them.

use engine_core::prelude::*;
use engine_core::registry::resolve_entity;
use engine_world::Interactor;
use serde_json::{Map, Value, json};

use crate::items::{Belongings, CharacterStats, Slot, money_text};
use crate::loot::hash;
use crate::market;
use crate::origins::{Creation, create};
use crate::reputation;
use crate::skills::{self, Rank, SkillUse, Skills};
use crate::stats::{self, Attributes, Being, Progress, Vitals, level_cost};
use crate::world::{Merchant, Trainer, WorldItem};
use crate::{FactsVersion, RpgEvent, RpgEvents, RpgLog, RpgRecords, RpgSettings};

/// The body an API call acts for.
pub fn who(world: &mut World, args: &Value) -> Result<Entity, String> {
    if let Some(sel) = args.get("who") {
        return resolve_entity(world, sel);
    }
    player(world).ok_or_else(|| {
        "no character yet: rpg.new_character makes one (or pass \"who\")".to_string()
    })
}

/// The player's body: the one with `Progress` and `Interactor`, else the first with
/// `Progress`.
pub fn player(world: &mut World) -> Option<Entity> {
    let mut q = world.query_filtered::<Entity, (With<Progress>, With<Interactor>)>();
    if let Some(e) = q.iter(world).next() {
        return Some(e);
    }
    let mut q = world.query_filtered::<Entity, With<Progress>>();
    q.iter(world).next()
}

pub(crate) fn arg_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("'{key}' (a string) is needed"))
}

pub(crate) fn arg_u32(args: &Value, key: &str, default: u32) -> u32 {
    args.get(key)
        .and_then(Value::as_u64)
        .map_or(default, |v| v as u32)
}

pub(crate) fn fail(why: impl Into<String>) -> Value {
    json!({"ok": false, "why": why.into()})
}

pub(crate) fn bump(world: &mut World) {
    world.resource_mut::<FactsVersion>().0 += 1;
}

pub(crate) fn push_events(world: &mut World, events: Vec<RpgEvent>) {
    if !events.is_empty() {
        world.resource_mut::<RpgEvents>().0.extend(events);
    }
}

/// Runs `f` on a body's skills and progress (inserting empty skills if missing).
fn with_skills<R>(
    world: &mut World,
    e: Entity,
    f: impl FnOnce(
        &mut Skills,
        Option<&mut Progress>,
        &RpgRecords,
        &RpgSettings,
        &mut Vec<RpgEvent>,
    ) -> R,
) -> Result<R, String> {
    if world.get::<Skills>(e).is_none() {
        world
            .get_entity_mut(e)
            .map_err(|_| "no such entity".to_string())?
            .insert(Skills::default());
    }
    let records = world.resource::<RpgRecords>().clone();
    let settings = world.resource::<RpgSettings>().clone();
    let mut events = Vec::new();
    let r = {
        let mut ent = world.entity_mut(e);
        let mut skills = ent.take::<Skills>().unwrap_or_default();
        let mut progress = ent.take::<Progress>();
        let r = f(
            &mut skills,
            progress.as_mut(),
            &records,
            &settings,
            &mut events,
        );
        ent.insert(skills);
        if let Some(p) = progress {
            ent.insert(p);
        }
        r
    };
    push_events(world, events);
    bump(world);
    Ok(r)
}

/// Opens a book to read (see `rpg.read`): the first time a character reads one that teaches,
/// its skill rises by the book's points.
fn read_book(world: &mut World, e: Entity, item: &str, carried: bool) -> Result<Value, String> {
    let records = world.resource::<RpgRecords>().clone();
    let def = records.item(item)?;
    if def.category != "document" {
        return Ok(fail(format!("{} isn't something to read", def.name)));
    }
    if carried
        && world
            .get::<Belongings>(e)
            .is_none_or(|b| b.count(item) == 0)
    {
        return Ok(fail(format!("you have no {}", def.name)));
    }
    let lesson = def
        .teaches
        .clone()
        .filter(|t| t.levels > 0 && records.skill(&t.skill).is_ok());
    let taught = match lesson {
        Some(t) => with_skills(world, e, |s, mut p, r, _, ev| {
            if s.read.iter().any(|b| b == item) {
                return None;
            }
            s.read.push(item.to_string());
            let st = s.skills.entry(t.skill.clone()).or_default();
            let mut n = 0;
            while n < t.levels && st.level < 100 {
                skills::raise(e, &t.skill, st, p.as_deref_mut(), r, ev);
                n += 1;
            }
            Some((t.skill.clone(), n))
        })?,
        None => None,
    };
    world.resource_mut::<RpgEvents>().push(RpgEvent::Read {
        who: e,
        item: item.to_string(),
        taught: taught.clone(),
    });
    bump(world);
    Ok(json!({
        "ok": true,
        "taught": taught.map(|(skill, levels)| json!({"skill": skill, "levels": levels})),
    }))
}

/// A body's whole sheet as JSON.
pub fn describe(world: &mut World, e: Entity) -> Value {
    let records = world.resource::<RpgRecords>().clone();
    let a = world.get::<Attributes>(e).copied();
    let v = world.get::<Vitals>(e).cloned();
    let p = world.get::<Progress>(e).cloned();
    let s = world.get::<Skills>(e).cloned().unwrap_or_default();
    let b = world.get::<Belongings>(e).cloned();
    let st = world.get::<CharacterStats>(e).cloned();
    let name = world.get::<Name>(e).map(|n| n.as_str().to_string());
    let skills: Vec<Value> = records
        .skill_order
        .iter()
        .filter_map(|id| records.skills.get(id))
        .map(|d| {
            let state = s.skills.get(&d.id).cloned().unwrap_or_default();
            let rank = Rank::of(state.level, state.ascended);
            json!({
                "id": d.id, "name": d.name, "group": d.group, "level": state.level,
                "rank": rank.name(), "xp": state.xp,
                "next": skills::cost(state.level, world.resource::<RpgSettings>()),
                "perks": state.perks, "uses": state.uses,
            })
        })
        .collect();
    let choices: Vec<Value> = s
        .pending_choices(&records)
        .into_iter()
        .map(|(skill, rank, opts)| json!({"skill": skill, "rank": rank, "options": opts}))
        .collect();
    let belongings = b.as_ref().map(|b| {
        let stacks: Vec<Value> = b
            .stacks
            .iter()
            .map(|s| {
                let d = records.items.get(&s.item);
                json!({
                    "item": s.item, "name": d.map_or(s.item.as_str(), |d| d.name.as_str()),
                    "category": d.map(|d| d.category.as_str()), "count": s.count,
                    "worn": s.worn.map(Slot::name), "condition": s.condition,
                    "weight_kg": d.map_or(0.0, |d| d.weight_kg) * s.count as f32,
                    "value_chits": d.map_or(0, |d| d.value_chits) * s.count,
                    "stolen_from": s.stolen_from,
                })
            })
            .collect();
        json!({"stacks": stacks, "chits": b.chits, "money": money_text(b.chits)})
    });
    json!({
        "id": e.to_bits(), "name": p.as_ref().map(|p| p.name.clone()).or(name),
        "origin": p.as_ref().map(|p| p.origin.clone()),
        "keepsake": p.as_ref().map(|p| p.keepsake.clone()),
        "level": p.as_ref().map(|p| p.level), "xp": p.as_ref().map(|p| p.xp),
        "next_level_xp": p.as_ref().map(|p| level_cost(p.level)),
        "being": p.as_ref().map(|p| p.being),
        "attribute_points": p.as_ref().map(|p| p.attribute_points),
        "training_points": p.as_ref().map(|p| p.training_points),
        "rested_s": p.as_ref().map(|p| p.rested_s),
        "breakthroughs": p.as_ref().map(|p| p.breakthroughs.clone()),
        "attributes": a, "vitals": v, "skills": skills, "perk_choices": choices,
        "belongings": belongings, "stats": st,
    })
}

/// Flat facts for dialogue conditions and quests (`$skill_persuasion >= 40`).
pub fn facts(world: &mut World, e: Entity) -> Map<String, Value> {
    let records = world.resource::<RpgRecords>().clone();
    let mut f = Map::new();
    if let Some(a) = world.get::<Attributes>(e) {
        for n in Attributes::NAMES {
            f.insert(format!("attr_{n}"), json!(a.get(n)));
        }
    }
    let s = world.get::<Skills>(e).cloned().unwrap_or_default();
    for id in &records.skill_order {
        f.insert(format!("skill_{id}"), json!(s.level(id)));
    }
    for (id, st) in &s.skills {
        for p in &st.perks {
            f.insert(format!("perk_{id}_{p}"), json!(1));
        }
    }
    if let Some(p) = world.get::<Progress>(e) {
        f.insert("level".into(), json!(p.level));
        f.insert("origin".into(), json!(p.origin));
        f.insert("keepsake".into(), json!(p.keepsake));
        f.insert(
            "being".into(),
            json!(format!("{:?}", p.being).to_lowercase()),
        );
        f.insert("rested".into(), json!(u8::from(p.rested_s > 0.0)));
    }
    if let Some(b) = world.get::<Belongings>(e) {
        f.insert("chits".into(), json!(b.chits));
        f.insert("marks".into(), json!(b.chits / 10));
        for s in &b.stacks {
            let key = format!("has_{}", s.item);
            let n = f.get(&key).and_then(Value::as_u64).unwrap_or(0) + u64::from(s.count);
            f.insert(key, json!(n));
        }
    }
    if let Some(v) = world.get::<Vitals>(e) {
        f.insert("health".into(), json!(v.health.round()));
    }
    if let Some(st) = world.get::<CharacterStats>(e) {
        f.insert("carry_kg".into(), json!(st.carried_kg));
    }
    reputation::facts(world, e, &mut f);
    crate::defeat::facts(world, e, &mut f);
    crate::party::facts(world, e, &mut f);
    crate::travel::facts(world, e, &mut f);
    crate::homes::facts(world, e, &mut f);
    crate::foes::facts(world, e, &mut f);
    crate::survival::facts(world, e, &mut f);
    crate::calendar::facts(world, &mut f);
    crate::keepsakes::facts(world, e, &mut f);
    crate::dungeons::facts(world, e, &mut f);
    crate::potions::facts(world, e, &mut f);
    crate::tinkering::facts(world, e, &mut f);
    f
}

/// Chance of a check of `skill` against `difficulty` (0..100), and its parts.
pub fn check(
    world: &mut World,
    e: Entity,
    skill: &str,
    difficulty: f32,
    opinion: f32,
) -> Result<Value, String> {
    let records = world.resource::<RpgRecords>().clone();
    let def = records.skill(skill)?;
    let level = world.get::<Skills>(e).map_or(0, |s| s.level(skill)) as f32;
    let attr = world
        .get::<Attributes>(e)
        .and_then(|a| a.get(&def.attribute))
        .unwrap_or(4);
    let attr_part = 5.0 * (attr - 5) as f32;
    let opinion_part = 20.0 * opinion.clamp(-1.0, 1.0);
    let x = (level + attr_part + opinion_part - difficulty) / 15.0;
    let chance = (1.0 / (1.0 + (-x).exp())).clamp(0.02, 0.98);
    let mut parts = vec![
        json!({"value": level, "why": format!("{} {}", def.name, level as u32)}),
        json!({"value": attr_part, "why": format!("{} {attr}", capital(&def.attribute))}),
    ];
    if opinion_part != 0.0 {
        parts.push(json!({"value": opinion_part,
            "why": if opinion > 0.0 { "they like you" } else { "they dislike you" }}));
    }
    parts.push(json!({"value": -difficulty, "why": "what you ask"}));
    Ok(json!({"chance": chance, "parts": parts}))
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

/// Price the body pays for one `item` from a merchant, and what it gets selling one: by their
/// presence and trade skill, and the opinion of the trader they are dealing with
/// ([`reputation::Dealing`]: up to 15% either way).
pub fn prices(world: &World, e: Entity, value: u32) -> (u64, u64) {
    let with = world.get::<reputation::Dealing>(e).map(|d| d.0);
    prices_with(world, e, with, value)
}

/// [`prices`] with merchant `m` (their opinion of `e`), whoever `e` dealt with last.
pub fn prices_with(world: &World, e: Entity, m: Option<Entity>, value: u32) -> (u64, u64) {
    let presence = world.get::<Attributes>(e).map_or(4, |a| a.presence) as f32;
    let trade = world.get::<Skills>(e).map_or(0, |s| s.level("trade")) as f32;
    let (fb, fs) = m
        .and_then(|m| reputation::trade_terms(world, e, m))
        .unwrap_or((1.0, 1.0));
    let buy = (1.2 - 0.02 * (presence - 4.0) - 0.002 * trade).max(0.9) * fb;
    let sell = ((0.35 + 0.02 * (presence - 4.0) + 0.0025 * trade).min(0.85) * fs).min(0.95);
    let v = value as f32;
    ((v * buy).ceil().max(1.0) as u64, (v * sell).floor() as u64)
}

pub(crate) fn teach(world: &mut World, e: Entity, u: SkillUse) {
    let _ = with_skills(world, e, |s, p, r, set, ev| {
        skills::apply_use(e, s, p, &u, r, set, ev);
    });
}

pub(crate) fn spawn_item(
    world: &mut World,
    item: &str,
    count: u32,
    at: DVec3,
    owner: Option<String>,
) -> Result<Entity, String> {
    let name = world.resource::<RpgRecords>().item(item)?.name.clone();
    // Kept by saves under an id of its own (what, where and when it was dropped).
    let when = world
        .get_resource::<Time>()
        .map_or(0, |t| t.elapsed_secs_f64().to_bits());
    let mut id = crate::loot::hash(&format!(
        "dropped:{item}:{:.3},{:.3},{:.3}:{when}",
        at.x, at.y, at.z
    ));
    // Two of the same dropped in one frame at one spot get ids of their own.
    while world
        .get_resource::<engine_world::PersistentIds>()
        .is_some_and(|ids| ids.get(engine_world::PersistentId(id)).is_some())
    {
        id = crate::loot::hash(&format!("dropped again:{id}"));
    }
    Ok(world
        .spawn((
            Name::new(name),
            Transform::from_translation(at),
            WorldItem {
                item: item.to_string(),
                count,
                owner,
                ..Default::default()
            },
            engine_world::PersistentId(id),
            engine_world::Saved,
        ))
        .id())
}

pub fn register(app: &mut App) {
    app.register_api(
        "rpg.describe",
        "A character's sheet: level, xp, attributes, vitals, the 42 skills (level, rank, \
         perks), perk choices waiting, belongings, derived stats.",
        r#"{}"#,
        |world, args| {
            let e = who(world, &args)?;
            Ok(describe(world, e))
        },
    )
    .register_api(
        "rpg.new_character",
        "Makes a level 1 character on `who` (or the player, or a new entity): origin (13), \
         two free attribute points, keepsake; equips the origin's kit.",
        r#"{"name": "Wren", "origin": "valley_hand", "points": ["agility", "perception"], "keepsake": "mothers_whetstone"}"#,
        |world, args| {
            let c: Creation = serde_json::from_value(args.clone()).map_err(|e| e.to_string())?;
            let records = world.resource::<RpgRecords>().clone();
            let made = create(&records, &c)?;
            let e = match args.get("who") {
                Some(sel) => resolve_entity(world, sel)?,
                None => match player(world) {
                    Some(e) => e,
                    None => {
                        let mut q = world.query_filtered::<Entity, With<Interactor>>();
                        match q.iter(world).next() {
                            Some(e) => e,
                            None => world.spawn(Name::new(c.name.clone())).id(),
                        }
                    }
                },
            };
            let mut belongings = made.belongings;
            belongings.dirty = true;
            let today = world
                .get_resource::<engine_world::GameClock>()
                .map(|c| c.day());
            world.entity_mut(e).insert((
                made.attributes,
                made.skills,
                made.progress,
                belongings,
                made.vitals,
                reputation::Reputation::default(),
                crate::defeat::Defeats::default(),
                crate::survival::Needs {
                    survival: args.get("survival").and_then(Value::as_bool).unwrap_or(false),
                    ..Default::default()
                },
                // The first day is not told at its first bell (the opening tells it).
                crate::calendar::Almanac { told_day: today },
            ));
            bump(world);
            Ok(describe(world, e))
        },
    )
    .register_api(
        "rpg.use_skill",
        "A skill was used: teaches by the rules (challenge, novelty, failure, rested). xp is \
         the use's base (a blow's damage, 10 to 40 for a lock); difficulty 0..100.",
        r#"{"skill": "lockcraft", "xp": 25, "difficulty": 40, "subject": "lock:cellar door", "success": true}"#,
        |world, args| {
            let e = who(world, &args)?;
            let skill = arg_str(&args, "skill")?.to_string();
            world.resource::<RpgRecords>().skill(&skill)?;
            let u = SkillUse {
                who: e,
                skill,
                xp: args.get("xp").and_then(Value::as_f64).unwrap_or(10.0) as f32,
                difficulty: args.get("difficulty").and_then(Value::as_f64).map(|d| d as f32),
                subject: args.get("subject").and_then(Value::as_str).map(str::to_string),
                success: args.get("success").and_then(Value::as_bool).unwrap_or(true),
            };
            let r = with_skills(world, e, |s, p, r, set, ev| {
                skills::apply_use(e, s, p, &u, r, set, ev)
            })?;
            let level = world.get::<Skills>(e).map_or(0, |s| s.level(&u.skill));
            Ok(json!({"gained": r, "level": level}))
        },
    )
    .register_api(
        "rpg.raise_attribute",
        "Spends attribute points on one attribute (1 to 7, 2 to 8 and 9, 3 to 10, 4 past).",
        r#"{"attribute": "agility"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let name = arg_str(&args, "attribute")?.to_string();
            let mut p = world.get::<Progress>(e).cloned().ok_or("no character")?;
            let mut a = world.get::<Attributes>(e).copied().unwrap_or_default();
            let cur = a
                .get(&name)
                .ok_or_else(|| format!("no attribute '{name}'; they are {:?}", Attributes::NAMES))?;
            let cap = p.being.attribute_cap();
            let cost = stats::raise_cost(cur, cap)
                .ok_or_else(|| format!("{name} is at its ceiling ({cap}) for a {:?}", p.being))?;
            if p.attribute_points < cost {
                return Ok(fail(format!(
                    "raising {name} to {} costs {cost} points; {} left",
                    cur + 1,
                    p.attribute_points
                )));
            }
            p.attribute_points -= cost;
            *a.get_mut(&name).unwrap() += 1;
            world.entity_mut(e).insert((p.clone(), a));
            bump(world);
            Ok(json!({"ok": true, "attribute": name, "value": cur + 1, "points_left": p.attribute_points}))
        },
    )
    .register_api(
        "rpg.choose_perk",
        "Takes one of the two perks open at Adept (50) or Master (100).",
        r#"{"skill": "one_handed_blades", "perk": "duellist"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let skill = arg_str(&args, "skill")?.to_string();
            let perk = arg_str(&args, "perk")?.to_string();
            with_skills(world, e, |s, _, r, _, ev| {
                skills::choose_perk(s, r, &skill, &perk)?;
                ev.push(RpgEvent::PerkGained { who: e, skill: skill.clone(), perk: perk.clone() });
                Ok::<_, String>(())
            })??;
            Ok(json!({"ok": true}))
        },
    )
    .register_api(
        "rpg.train",
        "Pays a trainer to raise a skill: 2 chits per point of the new level (3 ascents for \
         Master), up to the trainer's rank, five points a level. {trainer, skill, points}",
        r#"{"skill": "persuasion", "points": 1}"#,
        |world, args| {
            let e = who(world, &args)?;
            let skill = arg_str(&args, "skill")?.to_string();
            let points = arg_u32(&args, "points", 1).max(1);
            let records = world.resource::<RpgRecords>().clone();
            let def = records.skill(&skill)?.clone();
            let trainer = match args.get("trainer") {
                Some(sel) => {
                    let t = resolve_entity(world, sel)?;
                    let tr = world.get::<Trainer>(t).cloned().ok_or("they don't teach")?;
                    if !tr.skills.contains(&skill) {
                        return Ok(fail(format!("they don't teach {}", def.name)));
                    }
                    tr
                }
                None => Trainer { skills: vec![skill.clone()], rank: 1 },
            };
            let p = world.get::<Progress>(e).cloned().ok_or("no character")?;
            if p.training_points < points {
                return Ok(fail(format!(
                    "{} training points left at this level",
                    p.training_points
                )));
            }
            let level = world.get::<Skills>(e).map_or(0, |s| s.level(&skill));
            if level + points > trainer.cap() {
                return Ok(fail(format!(
                    "they can teach {} up to {} only",
                    def.name,
                    trainer.cap()
                )));
            }
            let price: u64 = (1..=points)
                .map(|k| {
                    let to = level + k;
                    if to >= 100 { 300 } else { 2 * u64::from(to) }
                })
                .sum();
            let Some(mut bag) = world.get::<Belongings>(e).cloned() else {
                return Ok(fail("nothing to pay with"));
            };
            if let Err(why) = bag.pay(price) {
                return Ok(fail(why));
            }
            world.entity_mut(e).insert(bag);
            if let Some(mut p) = world.get_mut::<Progress>(e) {
                p.training_points -= points;
            }
            let new_level = with_skills(world, e, |s, mut p, r, _, ev| {
                let st = s.skills.entry(skill.clone()).or_default();
                for _ in 0..points {
                    skills::raise(e, &skill, st, p.as_deref_mut(), r, ev);
                }
                st.xp = 0.0;
                ev.push(RpgEvent::Trained { who: e, skill: skill.clone(), level: st.level, chits: price });
                st.level
            })?;
            Ok(json!({"ok": true, "level": new_level, "paid": money_text(price), "chits": price}))
        },
    )
    .register_api(
        "rpg.train_free",
        "Raises skills to a level for nothing (a reward: First Blood's sparring): {skills: [id] or \
         id, to, who}. Skills already there stay. Each point counts as gained (perks, level xp). Unknown \
         ids are named back under `unknown`.",
        r#"{"skills": ["one_handed_blades", "block"], "to": 15}"#,
        |world, args| {
            let e = who(world, &args)?;
            let to = arg_u32(&args, "to", 0).min(100);
            let ids: Vec<String> = match args.get("skills") {
                Some(Value::String(s)) => vec![s.clone()],
                Some(Value::Array(a)) => a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
                _ => return Err("skills: a skill id or a list of them".into()),
            };
            let records = world.resource::<RpgRecords>().clone();
            // A reward trains what it can: unknown ids are named back, not fatal.
            let (ids, unknown): (Vec<String>, Vec<String>) =
                ids.into_iter().partition(|id| records.skill(id).is_ok());
            if ids.is_empty() {
                return Err(format!("no such skills: {unknown:?}"));
            }
            if !unknown.is_empty() {
                tracing::warn!("rpg.train_free: no such skills {unknown:?}");
            }
            let levels = with_skills(world, e, |s, mut p, r, _, ev| {
                let mut out = serde_json::Map::new();
                for id in &ids {
                    let st = s.skills.entry(id.clone()).or_default();
                    while st.level < to {
                        skills::raise(e, id, st, p.as_deref_mut(), r, ev);
                    }
                    out.insert(id.clone(), json!(st.level));
                }
                out
            })?;
            Ok(json!({"ok": true, "levels": levels, "unknown": unknown}))
        },
    )
    .register_api(
        "rpg.give",
        "Gives the player (or `who`) items: {item, count, quality: Common|Fine|Masterwork}. \
         Money: item \"chit\".",
        r#"{"item": "healing_potion", "count": 2}"#,
        |world, args| {
            let e = who(world, &args)?;
            let item = arg_str(&args, "item")?.to_string();
            let count = arg_u32(&args, "count", 1);
            let quality = args
                .get("quality")
                .and_then(Value::as_str)
                .and_then(crate::craft::Quality::from_name)
                .unwrap_or_default();
            let records = world.resource::<RpgRecords>().clone();
            let mut bag = world.get::<Belongings>(e).cloned().unwrap_or_default();
            if let Err(why) = bag.add_quality(&records, &item, count, quality, None) {
                return Ok(fail(why));
            }
            world.entity_mut(e).insert(bag);
            push_events(world, vec![RpgEvent::Took { who: e, item, count, from: None }]);
            Ok(json!({"ok": true}))
        },
    )
    .register_api(
        "rpg.take",
        "Takes items from the player (or `who`): {item, count}; fails if there are fewer.",
        r#"{"item": "iron_key", "count": 1}"#,
        |world, args| {
            let e = who(world, &args)?;
            let item = arg_str(&args, "item")?.to_string();
            let count = arg_u32(&args, "count", 1);
            let Some(mut bag) = world.get::<Belongings>(e).cloned() else {
                return Ok(fail("carries nothing"));
            };
            if let Err(why) = bag.remove(&item, count) {
                return Ok(fail(why));
            }
            world.entity_mut(e).insert(bag);
            bump(world);
            Ok(json!({"ok": true}))
        },
    )
    .register_api(
        "rpg.pay",
        "The player pays an amount in chits (10 a mark): {amount}.",
        r#"{"amount": 20}"#,
        |world, args| {
            let e = who(world, &args)?;
            let amount = args.get("amount").and_then(Value::as_u64).ok_or("'amount' in chits")?;
            let Some(mut bag) = world.get::<Belongings>(e).cloned() else {
                return Ok(fail("nothing to pay with"));
            };
            if let Err(why) = bag.pay(amount) {
                return Ok(fail(why));
            }
            world.entity_mut(e).insert(bag);
            bump(world);
            Ok(json!({"ok": true, "left": money_text(world.get::<Belongings>(e).map_or(0, |b| b.chits))}))
        },
    )
    .register_api(
        "rpg.confiscate",
        "Takes back what the player (or `who`) stole, worn or not: every stolen stack, or only \
         those stolen from `owner`. Returns them: [{item, count, owner, value_chits}].",
        r#"{"owner": "Miller Ost"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let owner = args.get("owner").and_then(Value::as_str);
            let Some(mut bag) = world.get::<Belongings>(e).cloned() else {
                return Ok(json!({"ok": true, "taken": []}));
            };
            let taken = bag.confiscate(owner);
            world.entity_mut(e).insert(bag);
            let records = world.resource::<RpgRecords>();
            let taken: Vec<Value> = taken
                .iter()
                .map(|s| {
                    let value = records.items.get(&s.item).map_or(0, |d| d.value_chits);
                    json!({"item": s.item, "count": s.count, "owner": s.stolen_from,
                           "value_chits": value * s.count})
                })
                .collect();
            bump(world);
            Ok(json!({"ok": true, "taken": taken}))
        },
    )
    .register_api(
        "rpg.jail",
        "Serves time in jail: {days} (1 to 365). The game clock moves on that many days, and \
         each day one skill loses its progress toward its next point (never a point already \
         earned). Returns what was lost: {days, lost: [{skill, xp}]}.",
        r#"{"days": 2}"#,
        |world, args| {
            let e = who(world, &args)?;
            let days = arg_u32(&args, "days", 1).clamp(1, 365);
            let today = world
                .get_resource::<engine_world::GameClock>()
                .map_or(0, |c| c.day());
            let mut rng = engine_core::math::Rng::new(
                e.to_bits() ^ today.wrapping_mul(0x9e37_79b9_7f4a_7c15),
            );
            let mut lost = Vec::new();
            if let Some(mut skills) = world.get_mut::<Skills>(e) {
                for _ in 0..days {
                    let learning: Vec<String> = skills
                        .skills
                        .iter()
                        .filter(|(_, s)| s.xp > 0.0)
                        .map(|(id, _)| id.clone())
                        .collect();
                    if learning.is_empty() {
                        break;
                    }
                    let id = &learning[rng.next_u32() as usize % learning.len()];
                    if let Some(s) = skills.skills.get_mut(id) {
                        lost.push(json!({"skill": id, "xp": s.xp}));
                        s.xp = 0.0;
                    }
                }
            }
            if world.contains_resource::<engine_world::GameClock>() {
                world.write_message(engine_world::WaitRequest {
                    hours: f64::from(days) * 24.0,
                });
                // Days in a cell are slept through (no "Exhausted" on the way out).
                if let Some(mut n) = world.get_mut::<crate::survival::Needs>(e) {
                    n.sleeping_h = f64::from(days) * 24.0;
                }
            }
            bump(world);
            Ok(json!({"ok": true, "days": days, "lost": lost}))
        },
    )
    .register_api(
        "rpg.equip",
        "Wears or holds an item carried; takes off whatever shares its slots.",
        r#"{"item": "arming_sword"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let item = arg_str(&args, "item")?.to_string();
            let records = world.resource::<RpgRecords>().clone();
            let mut bag = world.get::<Belongings>(e).cloned().ok_or("carries nothing")?;
            let off = bag.equip(&records, &item)?;
            world.entity_mut(e).insert(bag);
            bump(world);
            Ok(json!({"ok": true, "took_off": off}))
        },
    )
    .register_api(
        "rpg.unequip",
        "Takes off an item, or what is in a slot (main_hand, off_hand, head, neck, body, arms, \
         hands, legs, feet, clothes, back, ring).",
        r#"{"slot": "main_hand"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let records = world.resource::<RpgRecords>().clone();
            let mut bag = world.get::<Belongings>(e).cloned().ok_or("carries nothing")?;
            let slot = match args.get("slot").and_then(Value::as_str) {
                Some(s) => Some(Slot::parse(s).ok_or_else(|| format!("no slot '{s}'"))?),
                None => None,
            };
            let id = bag.unequip(&records, args.get("item").and_then(Value::as_str), slot)?;
            world.entity_mut(e).insert(bag);
            bump(world);
            Ok(json!({"ok": true, "took_off": id}))
        },
    )
    .register_api(
        "rpg.use_item",
        "Eats, drinks or applies one of an item (food, potions, bandages): heals, restores \
         stamina or mana, or stops the body's wounds bleeding (`stopped_bleeding` says if any \
         did). A whetstone hones the blade in hand ({honed, took_h}); the keepsake letter is \
         opened ({opened}); a bedroll is slept in till first bell; a book is read; a cure \
         cures what it names ({cured}); an enchanted scroll or wand fires at {target?} \
         ({fired, target, charge}). A potion or poison does what its brew says: drunk or \
         rubbed in, its timed effects ({effects, cured, takes_s}); a smoke or dust is thrown \
         ahead, a coating goes on the blade in hand, lock acid on the nearest lock. A trap, a \
         bell, a noisemaker, a powder charge or a decoy is set down a step ahead ({device}); a \
         pattern sheet teaches its pattern ({learned}).",
        r#"{"item": "healing_potion"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let item = arg_str(&args, "item")?.to_string();
            let records = world.resource::<RpgRecords>().clone();
            let def = records.item(&item)?;
            // An enchanted scroll is read, a wand used: its bolt flies.
            if let Some(r) = crate::enchanting::use_enchanted(world, e, &item, &args) {
                return r;
            }
            // A book is read, not used up.
            if def.category == "document" && def.teaches.is_some() {
                return read_book(world, e, &item, true);
            }
            // A bedroll is slept in where you stand, till first bell (at least two hours).
            if item == crate::survival::BEDROLL {
                if world.get::<Belongings>(e).is_none_or(|b| b.count(&item) == 0) {
                    return Ok(fail(format!("no {} carried", def.name)));
                }
                let hours = crate::calendar::hours_till_first_bell(world).clamp(2.0, 10.0);
                return engine_core::registry::call_api(
                    world,
                    "rpg.rest",
                    json!({"who": e.to_bits(), "hours": hours.round(), "sleep": true}),
                )
                .map(|mut v| {
                    v["slept"] = json!(true);
                    v
                });
            }
            // A whetstone hones the blade in hand (the keepsake in a moment); the keepsake
            // letter is opened.
            if item == crate::keepsakes::WHETSTONE || item == crate::keepsakes::MOTHERS_WHETSTONE {
                return Ok(match crate::keepsakes::hone(world, e, &item) {
                    Ok(took_h) => {
                        if took_h > 0.0 && world.contains_resource::<engine_world::GameClock>() {
                            world.write_message(engine_world::WaitRequest { hours: took_h });
                        }
                        json!({"ok": true, "honed": true, "took_h": took_h})
                    }
                    Err(why) => fail(why),
                });
            }
            if item == crate::keepsakes::LETTER {
                return Ok(match crate::keepsakes::open_letter(world, e) {
                    Ok(()) => json!({"ok": true, "opened": true}),
                    Err(why) => fail(why),
                });
            }
            // Not with a beast's hands.
            if crate::afflictions::has_power(world, e, "no_tools")
                && (def.use_.is_some() || records.brews.contains_key(&item))
            {
                return Ok(fail("Not with those hands.".to_string()));
            }
            // A smoke is thrown, a coating goes on the blade, acid on the nearest lock
            // (crate::potions).
            if let Some(r) = crate::potions::use_brew(world, e, &item) {
                return r;
            }
            // A trap, a bell or a charge is set down a step ahead; a pattern sheet is read
            // (crate::tinkering).
            if let Some(r) = crate::tinkering::use_device(world, e, &item) {
                return r;
            }
            let brewed = records.brews.get(&item).cloned();
            // A cure for a sickness, a venom or a fever of the blood (a brew cures as it is
            // drunk, below).
            if brewed.is_none()
                && let Some(r) = crate::afflictions::drink_cure(world, e, &item)
            {
                return r;
            }
            let u = match (def.use_, &brewed) {
                (Some(u), _) => u,
                (None, Some(_)) => crate::items::ItemUse::default(),
                (None, None) => {
                    return Ok(fail(format!("{} can't be used like that", def.name)));
                }
            };
            let mut bag = world.get::<Belongings>(e).cloned().ok_or("carries nothing")?;
            // Food oldest first; anything else the best made first (a Fine draught works a
            // quarter again as strongly).
            let food = def.category == "food";
            let taken = if food {
                bag.take_oldest(&item)
            } else {
                bag.take_best(&item).map(|q| (q, 1.0))
            };
            let Some((quality, fresh)) = taken else {
                return Ok(fail(format!("no {} carried", def.name)));
            };
            world.entity_mut(e).insert(bag);
            let mut k = quality.potency();
            let mut sick = false;
            if food {
                let now = reputation::game_hours(world);
                if let Some(mut n) = world.get_mut::<crate::survival::Needs>(e) {
                    let was = n.poisoned(now);
                    sick = crate::survival::eat(&mut n, def, fresh, now).0;
                    // Poisoned, food gives no health back.
                    if was || sick {
                        k = 0.0;
                    }
                }
                if sick {
                    world
                        .resource_mut::<RpgEvents>()
                        .push(RpgEvent::Poisoned {
                            who: e,
                            item: item.clone(),
                        });
                }
            }
            if let Some(mut v) = world.get_mut::<Vitals>(e) {
                if u.over_s > 0.0 {
                    v.healing += u.heal * k;
                    v.healing_rate = v.healing / u.over_s;
                } else {
                    v.health = (v.health + u.heal * k).min(v.max_health);
                }
                v.stamina = (v.stamina + u.stamina * k).min(v.max_stamina);
                v.mana = (v.mana + u.mana * k).min(v.max_mana);
            }
            let mut stopped = false;
            if u.stops_bleeding {
                stopped = world
                    .get::<engine_world::combat::BodyInjuries>(e)
                    .is_some_and(|inj| inj.zones.iter().any(|z| z.bleeding > 0.0));
                // A bandage binds every open wound too: they heal now (crate::wounds).
                crate::wounds::dress(world, e);
            }
            // A strong healing potion closes the worst injury to a scratch.
            if !food && u.heal * k >= crate::wounds::STRONG_POTION {
                crate::wounds::close_worst(world, e);
            }
            // What the brew does: timed effects, cures, the catch later (crate::potions).
            let brew = brewed.map(|b| crate::potions::drank(world, e, &b, quality));
            world.resource_mut::<RpgEvents>().push(RpgEvent::Used {
                who: e,
                item,
                stopped_bleeding: stopped,
            });
            bump(world);
            let mut out = json!({"ok": true, "stopped_bleeding": stopped, "poisoned": sick});
            if let Some(b) = brew {
                out["effects"] = b["effects"].clone();
                out["cured"] = b["cured"].clone();
                out["takes_s"] = b["takes_s"].clone();
            }
            Ok(out)
        },
    )
    .register_api(
        "rpg.read",
        "Opens a book or letter to read: {item, who, shelf}. The game shows its pages \
         (RpgEvent::Read, story event `read` item.<id>). The first time a character reads a \
         book that teaches, its skill rises by the book's points (`taught`: {skill, levels}); \
         after that it is only read. It must be carried, unless `shelf` is true (read where it \
         lies).",
        r#"{"item": "a_hedge_herbal"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let item = arg_str(&args, "item")?.to_string();
            let shelf = args.get("shelf").and_then(Value::as_bool).unwrap_or(false);
            read_book(world, e, &item, !shelf)
        },
    )
    .register_api(
        "rpg.drop",
        "Drops items at the body's feet as a pickup.",
        r#"{"item": "apple", "count": 1}"#,
        |world, args| {
            let e = who(world, &args)?;
            let item = arg_str(&args, "item")?.to_string();
            let count = arg_u32(&args, "count", 1);
            let records = world.resource::<RpgRecords>().clone();
            if records.item(&item)?.quest {
                return Ok(fail("you need that"));
            }
            let mut bag = world.get::<Belongings>(e).cloned().ok_or("carries nothing")?;
            if let Err(why) = bag.remove(&item, count) {
                return Ok(fail(why));
            }
            world.entity_mut(e).insert(bag);
            let t = world.get::<Transform>(e).copied().unwrap_or_default();
            let at = t.translation + (t.rotation * Vec3::new(0.0, 0.0, -0.7)).as_dvec3();
            let id = spawn_item(world, &item, count, at, None)?;
            bump(world);
            Ok(json!({"ok": true, "entity": id.to_bits()}))
        },
    )
    .register_api(
        "rpg.spawn_item",
        "Puts an item in the world as a pickup: {item, count, at: [x, y, z], owner}.",
        r#"{"item": "arming_sword", "at": [0, 1, 0]}"#,
        |world, args| {
            let item = arg_str(&args, "item")?.to_string();
            let count = arg_u32(&args, "count", 1);
            let at: [f64; 3] = serde_json::from_value(args.get("at").cloned().unwrap_or(json!([0, 0, 0])))
                .map_err(|e| format!("at: {e}"))?;
            let owner = args.get("owner").and_then(Value::as_str).map(str::to_string);
            let id = spawn_item(world, &item, count, DVec3::from(at), owner)?;
            Ok(json!({"entity": id.to_bits()}))
        },
    )
    .register_api(
        "rpg.check",
        "Chance of a skill check (persuade, intimidate, lie): skill, its attribute and the \
         listener's opinion (-1..1) against difficulty (0..100), with the parts that make it.",
        r#"{"skill": "persuasion", "difficulty": 40, "opinion": 0.2}"#,
        |world, args| {
            let e = who(world, &args)?;
            let skill = arg_str(&args, "skill")?.to_string();
            let d = args.get("difficulty").and_then(Value::as_f64).unwrap_or(50.0) as f32;
            let o = args.get("opinion").and_then(Value::as_f64).unwrap_or(0.0) as f32;
            check(world, e, &skill, d, o)
        },
    )
    .register_api(
        "rpg.roll_check",
        "Rolls a check (see rpg.check) with a seed and teaches the skill by its outcome.",
        r#"{"skill": "intimidation", "difficulty": 60, "seed": 7}"#,
        |world, args| {
            let e = who(world, &args)?;
            let skill = arg_str(&args, "skill")?.to_string();
            let d = args.get("difficulty").and_then(Value::as_f64).unwrap_or(50.0) as f32;
            let o = args.get("opinion").and_then(Value::as_f64).unwrap_or(0.0) as f32;
            let c = check(world, e, &skill, d, o)?;
            let chance = c["chance"].as_f64().unwrap_or(0.0) as f32;
            let seed = args.get("seed").and_then(Value::as_u64).unwrap_or(0);
            let roll = crate::loot::Dice::new(seed ^ hash(&skill)).unit();
            let passed = roll < chance;
            let subject = args.get("subject").and_then(Value::as_str).unwrap_or("talk").to_string();
            teach(world, e, SkillUse { who: e, skill, xp: 10.0 + d * 0.3, difficulty: Some(d), subject: Some(subject), success: passed });
            Ok(json!({"passed": passed, "chance": chance, "roll": roll, "parts": c["parts"]}))
        },
    )
    .register_api(
        "rpg.facts",
        "Flat facts for dialogue and quests: skill_<id>, attr_<name>, level, chits, marks, \
         origin, keepsake, perk_<skill>_<perk>, has_<item>, health, carry_kg, fame and infamy \
         (0..4), standing_<region or faction> (-100..100), tier_<..> (-2..4), rank_<faction> \
         (1 the first), defeats, robbed, beaten_by_<name>, paid_lives, one_life, in_fight, \
         down, difficulty (0 Easy .. 4 Extreme), party_size, party_room, in_party_<key>, \
         approval_<key> (-100..100), approval_tier_<key>, known_<waystation>, \
         waystations_known, trips, waylaid; version changes with them.",
        r#"{}"#,
        |world, args| {
            let e = who(world, &args)?;
            let f = facts(world, e);
            let version = hash(&serde_json::to_string(&f).unwrap_or_default());
            Ok(json!({"version": version, "facts": f}))
        },
    )
    .register_api(
        "rpg.grant_xp",
        "Character experience for a deed (a discovery, a quest stage): {amount, why}.",
        r#"{"amount": 50, "why": "found the old weir"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let amount = args.get("amount").and_then(Value::as_f64).unwrap_or(0.0) as f32;
            let mut p = world.get::<Progress>(e).cloned().ok_or("no character")?;
            let mut ev = Vec::new();
            p.gain_xp(e, amount, &mut ev);
            let level = p.level;
            world.entity_mut(e).insert(p);
            push_events(world, ev);
            bump(world);
            Ok(json!({"level": level}))
        },
    )
    .register_api(
        "rpg.breakthrough",
        "A breakthrough proven through play: the skill jumps (5 points by default), past \
         trainers; at 100 it ascends once the body has Awakened (I) or Ascended (II, III). \
         {skill, what, points}",
        r#"{"skill": "lockcraft", "what": "robbed a master locksmith", "points": 5}"#,
        |world, args| {
            let e = who(world, &args)?;
            let skill = arg_str(&args, "skill")?.to_string();
            let what = args.get("what").and_then(Value::as_str).unwrap_or("").to_string();
            let points = arg_u32(&args, "points", 5);
            world.resource::<RpgRecords>().skill(&skill)?;
            let being = world.get::<Progress>(e).map_or(Being::Human, |p| p.being);
            let r = with_skills(world, e, |s, mut p, r, _, ev| {
                let st = s.skills.entry(skill.clone()).or_default();
                let from = st.level;
                if st.level >= skills::SKILL_MAX {
                    let allowed = match being {
                        Being::Human => 0,
                        Being::Awakened => 1,
                        Being::Ascendant => 3,
                    };
                    if st.ascended >= allowed {
                        return Err(format!(
                            "{skill} is at 100; ascending it further needs {}",
                            if being == Being::Human { "Awakening" } else { "Ascension" }
                        ));
                    }
                    st.ascended += 1;
                } else {
                    for _ in 0..points.min(skills::SKILL_MAX - st.level) {
                        skills::raise(e, &skill, st, p.as_deref_mut(), r, ev);
                    }
                }
                let to = st.level;
                ev.push(RpgEvent::Breakthrough { who: e, skill: skill.clone(), what: what.clone(), from, to });
                if let Some(p) = p {
                    let level = p.level;
                    p.breakthroughs.push(stats::BreakthroughNote { skill: skill.clone(), what: what.clone(), from, to, level });
                }
                Ok((from, to, st.ascended))
            })??;
            Ok(json!({"ok": true, "from": r.0, "to": r.1, "ascended": r.2}))
        },
    )
    .register_api(
        "rpg.rest",
        "Rests for some hours (the game clock jumps): vitals come back; in a bed you own or \
         rent (bed: true) you are rested for half a day after (skills learn 10% faster). A \
         bed, or sleep: true (rough: with a bedroll and tent, rested 5% for 8 hours; ground: \
         true without one, no bonus), is a sleep and clears weariness; a plain wait does not. \
         Refused where the game says no rest is allowed (enemies near, falling, swimming). A \
         rough sleep out in the wild can be cut short by what the nearest road holds: \
         {woken: wolves | bandits, hours: slept}; ambush: wolves | bandits arranges it (a \
         story's night attack).",
        r#"{"hours": 8, "bed": true}"#,
        |world, args| {
            let e = who(world, &args)?;
            let mut hours = args.get("hours").and_then(Value::as_f64).unwrap_or(1.0) as f32;
            let bed = args.get("bed").and_then(Value::as_bool).unwrap_or(false);
            let ground = args.get("ground").and_then(Value::as_bool).unwrap_or(false);
            let rough =
                !bed && (args.get("sleep").and_then(Value::as_bool).unwrap_or(false) || ground);
            if let Some(why) = crate::survival::why_no_rest(world) {
                push_events(
                    world,
                    vec![RpgEvent::RestRefused {
                        who: e,
                        why: why.clone(),
                    }],
                );
                return Err(why);
            }
            let bedroll = world
                .get::<Belongings>(e)
                .is_some_and(|b| b.count(crate::survival::BEDROLL) > 0);
            if rough && !ground && !bedroll {
                return Err("you have no bedroll to sleep in (sleep on the ground?)".into());
            }
            let world_has_clock = world.contains_resource::<engine_world::GameClock>();
            // A rough sleep out in the wild can be cut short.
            let mut woken = None;
            if rough && world_has_clock {
                let here = world
                    .get_resource::<crate::survival::RestHere>()
                    .cloned()
                    .unwrap_or_default();
                let now = reputation::game_hours(world);
                let company = world
                    .get::<crate::party::Party>(e)
                    .map_or(0, |p| p.members.len());
                let fire = world
                    .get::<crate::survival::Surroundings>(e)
                    .is_some_and(|s| s.fire_m.is_some_and(|d| d < crate::survival::FIRE_REACH_M));
                let name = world.get::<Progress>(e).map(|p| p.name.clone()).unwrap_or_default();
                let minute = ((now * 60.0).floor() as i64).to_string();
                let seed = crate::travel::fnv(&[&name, "night", &minute]);
                // A story can arrange the night's trouble (as rpg.ambush does a trip's).
                let forced = args
                    .get("ambush")
                    .and_then(Value::as_str)
                    .map(|k| (0.4, k.to_string()));
                if let Some((f, by)) = forced.or_else(|| {
                    crate::survival::rough_night(&here, now, f64::from(hours), company, fire, seed)
                }) {
                    hours = (f64::from(hours) * f) as f32;
                    woken = Some(by);
                }
            }
            if world_has_clock {
                // The clock jumps; the hours heal when it says so (TimeSkipped).
                world.write_message(engine_world::WaitRequest { hours: f64::from(hours) });
            } else if let Some(mut v) = world.get_mut::<Vitals>(e) {
                let k = (hours / 8.0).clamp(0.0, 1.0);
                v.health = (v.health + k * v.max_health).min(v.max_health);
                v.stamina = v.max_stamina;
                v.mana = (v.mana + k * 2.0 * v.max_mana).min(v.max_mana);
                v.poise = v.max_poise;
            }
            if let Some(mut p) = world.get_mut::<Progress>(e) {
                if bed && hours >= 6.0 {
                    // Half a day from waking (the wait's hours come off it as they pass).
                    p.rested_s = 12.0 * 3600.0 + hours * 3600.0;
                    p.rested_rough = false;
                } else if rough
                    && !ground
                    && f64::from(hours) >= crate::survival::ROUGH_REST_MIN_H
                    && (p.rested_s <= 0.0 || p.rested_rough)
                {
                    p.rested_s = ((crate::survival::ROUGH_REST_H + f64::from(hours)) * 3600.0) as f32;
                    p.rested_rough = true;
                }
            }
            // A sleep clears weariness as the clock passes it (now, with no clock); a wait
            // where you stand is hours awake like any others.
            if (bed || rough) && let Some(mut n) = world.get_mut::<crate::survival::Needs>(e) {
                if world_has_clock {
                    n.sleeping_h = f64::from(hours);
                } else {
                    crate::survival::sleep_off(&mut n, f64::from(hours));
                }
            }
            if let Some(by) = &woken {
                push_events(
                    world,
                    vec![RpgEvent::Woken {
                        who: e,
                        by: by.clone(),
                        slept_h: f64::from(hours),
                    }],
                );
            }
            bump(world);
            Ok(json!({"ok": true, "hours": hours, "woken": woken}))
        },
    )
    .register_api(
        "rpg.rent_room",
        "Pays for a room at an inn and sleeps: {price} in chits; rested afterwards. A festival \
         that gives rooms free where the player is makes it free ({free: festival}).",
        r#"{"price": 10}"#,
        |world, args| {
            let e = who(world, &args)?;
            let here = world
                .get_resource::<reputation::Regions>()
                .map(|r| r.here.clone())
                .unwrap_or_default();
            let free = crate::calendar::free_room(world, &here);
            let price = if free.is_some() {
                0
            } else {
                args.get("price").and_then(Value::as_u64).unwrap_or(10)
            };
            let Some(mut bag) = world.get::<Belongings>(e).cloned() else {
                return Ok(fail("nothing to pay with"));
            };
            if let Err(why) = bag.pay(price) {
                return Ok(fail(why));
            }
            world.entity_mut(e).insert(bag);
            engine_core::registry::call_api(world, "rpg.rest", json!({"who": e.to_bits(), "hours": 8, "bed": true}))?;
            Ok(json!({"ok": true, "free": free}))
        },
    )
    .register_api(
        "rpg.trade",
        "Opens trade with a merchant: their stock with your prices (the game shows the \
         screen).",
        r#"{"merchant": "Miller Ost"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let m = resolve_entity(world, args.get("merchant").ok_or("'merchant' is needed")?)?;
            let merchant = world.get::<Merchant>(m).cloned().ok_or("they don't trade")?;
            world.entity_mut(e).insert(reputation::Dealing(m));
            if reputation::trade_terms(world, e, m).is_none() {
                return Ok(refused(world, e, m));
            }
            if let Some(why) = market::shut(world, e, m) {
                return Ok(fail(why));
            }
            market::restock(world, m, e)?;
            let merchant = world.get::<Merchant>(m).cloned().unwrap_or(merchant);
            let records = world.resource::<RpgRecords>().clone();
            let stock: Vec<Value> = merchant
                .stock
                .iter()
                .filter_map(|s| records.items.get(&s.item).map(|d| (s, d)))
                .map(|(s, d)| {
                    let buy = market::asking(world, e, m, d, false).buy;
                    json!({"item": s.item, "name": d.name, "count": s.count, "price": buy})
                })
                .collect();
            push_events(world, vec![RpgEvent::OpenTrade { who: e, merchant: m }]);
            let about = market::market_json(world, e, m);
            Ok(json!({"ok": true, "stock": stock, "chits": merchant.chits, "market": about}))
        },
    )
    .register_api(
        "rpg.buy",
        "Buys from a merchant: {merchant, item, count}.",
        r#"{"merchant": "Miller Ost", "item": "ration", "count": 2}"#,
        |world, args| trade(world, &args, true),
    )
    .register_api(
        "rpg.sell",
        "Sells to a merchant: {merchant, item, count}; only fences buy stolen goods.",
        r#"{"merchant": "Miller Ost", "item": "apple", "count": 3}"#,
        |world, args| trade(world, &args, false),
    )
    .register_api(
        "rpg.haggle",
        "Names your price for {count} of an item, each: {merchant, item, count, offer, sell}. \
         Within what they give they shake on it and the deal is done; past it they counter \
         half way and lose patience; out of patience they won't haggle for six hours.",
        r#"{"merchant": "Garr Holm", "item": "arming_sword", "count": 1, "offer": 60}"#,
        |world, args| {
            let e = who(world, &args)?;
            let m = resolve_entity(world, args.get("merchant").ok_or("'merchant' is needed")?)?;
            let item = arg_str(&args, "item")?.to_string();
            let count = arg_u32(&args, "count", 1).max(1);
            let offer = args
                .get("offer")
                .and_then(Value::as_u64)
                .ok_or("'offer' (chits each) is needed")?;
            let selling = args.get("sell").and_then(Value::as_bool).unwrap_or(false);
            match market::haggle(world, e, m, &item, count, offer, selling) {
                Ok(h) => {
                    let mut v = serde_json::to_value(&h).map_err(|e| e.to_string())?;
                    v["ok"] = json!(true);
                    Ok(v)
                }
                Err(why) => Ok(fail(why)),
            }
        },
    )
    .register_api(
        "rpg.market",
        "A merchant's market: region and why its prices are so, open or shut and their hours, \
         hours to the next restock, their patience and how far they give in a haggle: {merchant}.",
        r#"{"merchant": "Garr Holm"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let m = resolve_entity(world, args.get("merchant").ok_or("'merchant' is needed")?)?;
            Ok(market::market_json(world, e, m))
        },
    )
    .register_api(
        "rpg.bar",
        "Bars a merchant from trading for some game days (a market court's ban): {merchant, \
         days, why} (why: what they say meanwhile, \"barred from the market till Thursday\"); \
         {merchant, clear: true} lifts it. Trading with them meanwhile is refused with `why`, \
         rpg.market says barred, and the story hears `barred` (or `unbarred`), the merchant \
         as actor and the days as amount.",
        r#"{"merchant": "Garr Holm", "days": 3, "why": "barred from the market till Thursday"}"#,
        |world, args| {
            let m = resolve_entity(world, args.get("merchant").ok_or("'merchant' is needed")?)?;
            let days = if args["clear"].as_bool() == Some(true) {
                0.0
            } else {
                args.get("days")
                    .and_then(Value::as_f64)
                    .filter(|d| *d > 0.0)
                    .ok_or("'days' (more than 0) or 'clear': true is needed")?
            };
            let why = args.get("why").and_then(Value::as_str).unwrap_or("");
            market::bar(world, m, days, why)?;
            let now = crate::reputation::game_hours(world);
            let mm = world.get::<Merchant>(m).cloned().unwrap_or_default();
            Ok(json!({"ok": true, "barred": market::barred(&mm, now),
                      "until_h": (mm.barred_until_h > now).then_some(mm.barred_until_h)}))
        },
    )
    .register_api(
        "rpg.loot",
        "Rolls a leveled list without giving it (preview): {list, level, seed}.",
        r#"{"list": "valley_farm_chest", "level": 3, "seed": 42}"#,
        |world, args| {
            let list = arg_str(&args, "list")?.to_string();
            let level = arg_u32(&args, "level", 1);
            let seed = args.get("seed").and_then(Value::as_u64).unwrap_or(0);
            let records = world.resource::<RpgRecords>();
            if !records.loot.contains_key(&list) {
                return Err(format!("no list '{list}'; lists are {:?}", records.loot.keys().collect::<Vec<_>>()));
            }
            let rolled = crate::loot::roll(records, &list, level, seed);
            Ok(json!(rolled.into_iter().map(|(i, n)| json!({"item": i, "count": n})).collect::<Vec<_>>()))
        },
    )
    .register_api(
        "rpg.events",
        "The last milestones (skills raised, levels, perks, items taken, thefts): {last}.",
        r#"{"last": 10}"#,
        |world, args| {
            let n = arg_u32(&args, "last", 20) as usize;
            let records = world.resource::<RpgRecords>().clone();
            let log = world.resource::<RpgLog>();
            let rows: Vec<Value> = log
                .events
                .iter()
                .rev()
                .take(n)
                .map(|(t, e)| json!({"t": t, "text": e.text(&records), "event": e}))
                .collect();
            Ok(json!({"total": log.total, "last": rows}))
        },
    )
    .register_api(
        "rpg.settings",
        "Read the rules' settings, or change some: {\"skill_rate\": 2}.",
        r#"{"motion_xp": false}"#,
        |world, args| {
            let mut cur = serde_json::to_value(world.resource::<RpgSettings>()).map_err(|e| e.to_string())?;
            if let Value::Object(map) = &args {
                for (k, v) in map {
                    if cur.get(k).is_none() {
                        return Err(format!("'{k}' is not an rpg setting"));
                    }
                    cur[k] = v.clone();
                }
                let s: RpgSettings = serde_json::from_value(cur.clone()).map_err(|e| e.to_string())?;
                *world.resource_mut::<RpgSettings>() = s;
            }
            Ok(cur)
        },
    );
}

/// A trader won't deal with `e`: told as a toast, and why.
fn refused(world: &mut World, e: Entity, m: Entity) -> Value {
    let name = world
        .get::<Name>(m)
        .map_or("They".to_string(), |n| n.as_str().to_string());
    push_events(
        world,
        vec![RpgEvent::Refused {
            who: e,
            merchant: m,
            name: name.clone(),
        }],
    );
    fail(format!("{name} won't deal with you"))
}

fn trade(world: &mut World, args: &Value, buying: bool) -> Result<Value, String> {
    let e = who(world, args)?;
    let m = resolve_entity(world, args.get("merchant").ok_or("'merchant' is needed")?)?;
    let item = arg_str(args, "item")?.to_string();
    let count = arg_u32(args, "count", 1).max(1);
    trade_at(world, e, m, &item, count, buying, None)
}

/// `e` buys (or sells) `count` of `item` from merchant `m`: at the merchant's asking price
/// ([`market::asking`]: the region's worth, what they have too much of, a fence's cut), or at
/// `each` chits apiece when a haggle settled it. Not while they are shut, nor when they won't
/// deal with you.
pub(crate) fn trade_at(
    world: &mut World,
    e: Entity,
    m: Entity,
    item: &str,
    count: u32,
    buying: bool,
    each: Option<u64>,
) -> Result<Value, String> {
    let item = item.to_string();
    if world.get::<Merchant>(m).is_none() {
        return Err("they don't trade".into());
    }
    world.entity_mut(e).insert(reputation::Dealing(m));
    if reputation::trade_terms(world, e, m).is_none() {
        return Ok(refused(world, e, m));
    }
    if let Some(why) = market::shut(world, e, m) {
        return Ok(fail(why));
    }
    market::restock(world, m, e)?;
    let records = world.resource::<RpgRecords>().clone();
    let def = records.item(&item)?.clone();
    let mut merchant = world
        .get::<Merchant>(m)
        .cloned()
        .ok_or("they don't trade")?;
    let mut bag = world.get::<Belongings>(e).cloned().unwrap_or_default();
    let merchant_name = world
        .get::<Name>(m)
        .map_or("a merchant".to_string(), |n| n.as_str().to_string());
    let total;
    if buying {
        let have: u32 = merchant
            .stock
            .iter()
            .filter(|s| s.item == item)
            .map(|s| s.count)
            .sum();
        if have < count {
            return Ok(fail(format!("they have {have} {}", def.name)));
        }
        let price = each.unwrap_or_else(|| market::asking(world, e, m, &def, false).buy);
        total = price * u64::from(count);
        if let Err(why) = bag.pay(total) {
            return Ok(fail(why));
        }
        let mut left = count;
        merchant.stock.retain_mut(|s| {
            if s.item == item && left > 0 {
                let n = left.min(s.count);
                s.count -= n;
                left -= n;
            }
            s.count > 0
        });
        merchant.chits += total;
        bag.add(&records, &item, count, None)?;
    } else {
        if def.quest {
            return Ok(fail("you need that"));
        }
        if !merchant.buys.is_empty() && !merchant.buys.contains(&def.category) {
            return Ok(fail(format!("they don't buy {}", def.category)));
        }
        let loose = |stolen: bool| -> u32 {
            bag.stacks
                .iter()
                .filter(|s| s.item == item && s.worn.is_none() && s.stolen_from.is_some() == stolen)
                .map(|s| s.count)
                .sum()
        };
        let clean = loose(false);
        let stolen = if merchant.fence { loose(true) } else { 0 };
        if clean + stolen < count {
            return Ok(fail(if merchant.fence || clean > 0 {
                format!("you have {} to sell", clean + stolen)
            } else {
                "they won't buy stolen goods".to_string()
            }));
        }
        // Clean goods go first; a fence takes the rest at their cut.
        let n_clean = count.min(clean);
        let n_stolen = count - n_clean;
        total = match each {
            Some(p) => p * u64::from(count),
            None => {
                market::selling(world, e, m, &def, false, n_clean, 0)
                    + market::selling(world, e, m, &def, true, n_stolen, n_clean)
            }
        };
        if total == 0 {
            return Ok(fail("it's worth nothing to them"));
        }
        if merchant.chits < total {
            return Ok(fail(format!(
                "they have only {}",
                money_text(merchant.chits)
            )));
        }
        let (mut left_clean, mut left_stolen) = (n_clean, n_stolen);
        for s in bag.stacks.iter_mut().rev() {
            if s.item != item || s.worn.is_some() {
                continue;
            }
            let left = if s.stolen_from.is_some() {
                &mut left_stolen
            } else {
                &mut left_clean
            };
            let n = (*left).min(s.count);
            s.count -= n;
            *left -= n;
        }
        bag.stacks.retain(|s| s.count > 0);
        bag.chits += total;
        bag.dirty = true;
        merchant.chits -= total;
        merchant.stock.push(crate::items::Stack::new(&item, count));
    }
    world.entity_mut(e).insert(bag);
    world.entity_mut(m).insert(merchant);
    // What they bought lately lowers what they pay for more; buying it back takes that away.
    let delta = if buying {
        -(count as f32)
    } else {
        count as f32
    };
    market::glut_add(world, m, &item, delta);
    let ev = if buying {
        RpgEvent::Bought {
            who: e,
            item: item.clone(),
            count,
            chits: total,
            merchant: Some(m),
        }
    } else {
        RpgEvent::Sold {
            who: e,
            item: item.clone(),
            count,
            chits: total,
            merchant: Some(m),
        }
    };
    push_events(world, vec![ev]);
    reputation::dealt(world, m);
    teach(
        world,
        e,
        SkillUse::new(e, "trade", (total as f32 * 0.2).max(1.0))
            .on(format!("merchant:{merchant_name}")),
    );
    Ok(json!({"ok": true, "chits": total, "price": money_text(total)}))
}
