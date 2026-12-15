//! Takedowns from behind (wiki play/stealth.md "Takedowns"; skills.md: Unarmed's expert perk
//! Takedown, "knock out from behind", and Sneak's, Silent takedown).
//!
//! * **Who**: someone with their back to you who hasn't marked you (the thief's [`Moment`]:
//!   behind, not on their guard), asleep, or already out cold. Facing you, or hunting you: no.
//! * **Choke** ([`How::Choke`]): bare hands round the neck from behind, slow ([`CHOKE_S`]) and
//!   quiet; out cold for hours ([`CHOKE_HOURS`]). A struggle: your Strength and Unarmed against
//!   their Strength (a sleeper hardly struggles). Not through a gorget, not a beast or the dead.
//! * **Knockout** ([`How::Knockout`]): a blow to the head, quick ([`KNOCK_S`]) and a thud heard
//!   [`THUD_M`] round; out cold [`KNOCK_HOURS`], a quarter of them wake early
//!   ([`EARLY_WAKE`]), and all come to with a sore head (`sore_head`, [`SORE_HEAD_HOURS`]). A
//!   club or a mace in hand does it best, a fist or a pommel less; a helmet halves the chance.
//!   Unarmed's Takedown makes it all but sure. Not the dead.
//! * **Lethal** ([`How::Lethal`]): a blade across the throat or between the ribs ([`LETHAL_S`]):
//!   dead. Quiet with a dagger, a cry heard [`CRY_M`] round with any other blade, an axe or a
//!   spear; not with bare hands or a club. Murder (a bandit's death is no murder).
//! * **Silent takedown** (Sneak's): none of them is heard past arm's reach.
//! * **Missed**: the hold broken, the blow glancing, the blade turned: they are struck (a
//!   [`DamageEvent`] from you, so they wake, turn and fight or run as anyone struck does) and
//!   know who it was.
//! * **Seen** by anyone awake within [`WITNESS_M`] (and by the one you missed), it is an
//!   assault (a murder on the death, as reputation counts it); unseen, nobody knows.
//! * **Out cold** (`out_cold`, the potions' [`Effects`](crate::potions::Effects), saved): the
//!   body drops (the game lays it limp), sees and hears nothing, can be searched; when the hours
//!   are up it comes to (story `came_to`).
//! * Story event `taken_down` (actor the taker, target, item `takedown.<how>`, amount 1 when it
//!   worked, 0 when missed). Skills: Sneak always; Unarmed for a choke or a bare-handed blow,
//!   the weapon's skill for the rest. A choke or a knockout counts toward Mercy's Hand
//!   (`subdued`).
//! * Calls: `rpg.takedown_odds {victim}` (each way: can, chance, noise, time, crime, why not)
//!   and `rpg.takedown {victim, how}` (done at once; the game plays it out and lands it at the
//!   animation's moment with [`resolve`] and [`land`]).

use engine_core::math::Rng;
use engine_core::prelude::*;
use engine_world::{DamageEvent, DamageKind, NoiseEvent, StoryEvent};
use serde::Serialize;
use serde_json::{Value, json};

use crate::api::{bump, fail, teach, who};
use crate::foes::FoeLevel;
use crate::items::{ItemDef, Slot};
use crate::potions::{self, BrewDef, EffectSpec};
use crate::skills::SkillUse;
use crate::stats::{Attributes, Vitals};
use crate::thievery::Moment;
use crate::{Belongings, Quality, RpgRecords, Skills};

/// How long each takes, s (the lengths of the animation module's paired takedown clips).
pub const CHOKE_S: f32 = 4.2;
pub const KNOCK_S: f32 = 1.6;
pub const LETHAL_S: f32 = 2.6;
/// Out cold after a choke, game hours (from, to).
pub const CHOKE_HOURS: [f32; 2] = [4.0, 8.0];
/// Out cold after a knockout, game hours (from, to).
pub const KNOCK_HOURS: [f32; 2] = [1.0, 3.0];
/// The share of knockouts that wake early, at this much of their time.
pub const EARLY_WAKE: f32 = 0.25;
pub const EARLY_SHARE: f32 = 0.35;
pub const SORE_HEAD_HOURS: f32 = 1.0;
/// How far each is heard, m: quiet (a choke, a dagger, Silent takedown), a thud, a cry; a
/// missed takedown's struggle and shout.
pub const QUIET_M: f32 = 1.5;
pub const THUD_M: f32 = 8.0;
pub const CRY_M: f32 = 14.0;
pub const STRUGGLE_M: f32 = 12.0;
/// Who sees it, m.
pub const WITNESS_M: f64 = 10.0;
/// Watchfulness ([`Moment::aware`]) at which nobody can be come at from behind.
pub const ON_GUARD: f32 = 0.8;

/// The three ways to take someone down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    Choke,
    Knockout,
    Lethal,
}

impl How {
    pub const ALL: [How; 3] = [How::Choke, How::Knockout, How::Lethal];

    pub fn id(self) -> &'static str {
        match self {
            How::Choke => "choke",
            How::Knockout => "knockout",
            How::Lethal => "lethal",
        }
    }

    pub fn parse(s: &str) -> Option<How> {
        Some(match s {
            "choke" | "strangle" => How::Choke,
            "knockout" | "knock_out" | "ko" | "knock" => How::Knockout,
            "lethal" | "kill" | "stab" => How::Lethal,
            _ => return None,
        })
    }

    /// For a button: "Choke", "Knock out", "Kill".
    pub fn word(self) -> &'static str {
        match self {
            How::Choke => "Choke",
            How::Knockout => "Knock out",
            How::Lethal => "Kill",
        }
    }

    /// How long it takes, s.
    pub fn secs(self) -> f32 {
        match self {
            How::Choke => CHOKE_S,
            How::Knockout => KNOCK_S,
            How::Lethal => LETHAL_S,
        }
    }
}

/// What a body is, to a takedown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BodyKind {
    Person,
    Beast,
    /// The undead, spirits, constructs and demons: no breath, no sense to knock out of them.
    Dead,
}

fn body_kind(world: &World, victim: Entity) -> BodyKind {
    let Some(f) = world.get::<FoeLevel>(victim) else {
        return BodyKind::Person;
    };
    let kind = world
        .resource::<RpgRecords>()
        .foes
        .get(&f.kind)
        .map_or(String::new(), |d| d.kind.to_lowercase());
    if kind.contains("people") || kind.contains("person") || kind.is_empty() {
        BodyKind::Person
    } else if kind.contains("undead")
        || kind.contains("spirit")
        || kind.contains("construct")
        || kind.contains("demon")
    {
        BodyKind::Dead
    } else {
        BodyKind::Beast
    }
}

/// A bandit (an outlaw foe): killing one is no murder, striking one no assault.
fn outlaw(world: &World, victim: Entity) -> bool {
    world.get::<FoeLevel>(victim).is_some_and(|f| {
        world
            .resource::<RpgRecords>()
            .foes
            .get(&f.kind)
            .is_some_and(|d| d.family == "outlaws")
    })
}

/// Asleep or out cold: senseless.
pub fn senseless(world: &World, e: Entity) -> bool {
    potions::has(world, e, "asleep") || potions::has(world, e, "out_cold")
}

/// One way to take someone down, as it stands.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Odds {
    pub how: How,
    /// Why it can't be done ("" when it can).
    pub why_not: String,
    pub chance: f32,
    /// How far it is heard, m, and in a word ("quiet", "a thud", "a cry").
    pub noise_m: f32,
    pub noise: &'static str,
    pub secs: f32,
    /// The crime if it is seen: "assault", "murder", or "" (a bandit).
    pub crime: &'static str,
    /// Out cold for, game hours (from, to); 0 for a killing.
    pub hours: [f32; 2],
    /// What it is done with: "bare hands", "your club", "the pommel of your sabre".
    pub with: String,
}

impl Odds {
    pub fn can(&self) -> bool {
        self.why_not.is_empty()
    }
}

/// What is in `who`'s main hand.
fn in_hand(world: &World, who: Entity) -> Option<ItemDef> {
    let records = world.resource::<RpgRecords>();
    world
        .get::<Belongings>(who)
        .and_then(|b| b.main_hand(records).cloned())
        .filter(|d| d.category == "weapon")
}

fn blunt(d: &ItemDef) -> bool {
    d.skill.as_deref() == Some("maces")
        || d.damage_kinds.first() == Some(&DamageKind::Blunt)
        || d.id.contains("hammer")
        || d.id.contains("maul")
}

fn bladed(d: &ItemDef) -> bool {
    !blunt(d)
        && d.reach_m < 2.5
        && d.damage_kinds
            .iter()
            .any(|k| matches!(k, DamageKind::Slash | DamageKind::Pierce))
        && !d.thrown
        && d.range_m <= 0.0
}

fn dagger(d: &ItemDef) -> bool {
    d.skill.as_deref() == Some("daggers")
}

/// The armour piece `victim` wears in `slot`, if any: its name.
fn armour_in(world: &World, victim: Entity, slot: Slot) -> Option<String> {
    let records = world.resource::<RpgRecords>();
    let b = world.get::<Belongings>(victim)?;
    let (_, s) = b.worn_in(records, slot)?;
    let d = records.items.get(&s.item)?;
    d.armour.is_some().then(|| d.name.to_lowercase())
}

fn strength(world: &World, e: Entity) -> f32 {
    world
        .get::<Attributes>(e)
        .map_or(5.0, |a| a.strength as f32)
}

fn skill(world: &World, e: Entity, id: &str) -> f32 {
    world.get::<Skills>(e).map_or(0.0, |s| s.level(id) as f32)
}

fn perk(world: &World, e: Entity, skill: &str, perk: &str) -> bool {
    world
        .get::<Skills>(e)
        .is_some_and(|s| s.has_perk(skill, perk))
}

/// Whether `victim` can be come at in moment `m` at all ("" when they can).
fn approach(world: &World, victim: Entity, m: Moment) -> &'static str {
    if world
        .get::<Vitals>(victim)
        .is_some_and(|v| v.down || v.health <= 0.0)
    {
        return "they are down already";
    }
    if m.asleep || senseless(world, victim) {
        return "";
    }
    if !m.behind {
        return "they would see you coming";
    }
    if m.aware >= ON_GUARD {
        return "they are on their guard";
    }
    ""
}

/// Each way to take `victim` down for `who` in moment `m`.
pub fn odds(world: &World, who: Entity, victim: Entity, m: Moment) -> Vec<Odds> {
    How::ALL
        .iter()
        .map(|&how| odds_of(world, who, victim, m, how))
        .collect()
}

/// One way to take `victim` down.
pub fn odds_of(world: &World, who: Entity, victim: Entity, m: Moment, how: How) -> Odds {
    let kind = body_kind(world, victim);
    let hand = in_hand(world, who);
    let silent = perk(world, who, "sneak", "silent_takedown");
    let out_cold = potions::has(world, victim, "out_cold");
    let sleeping = m.asleep || senseless(world, victim);
    let unaware = if sleeping {
        0.0
    } else {
        m.aware.clamp(0.0, 1.0)
    };
    let str_edge = strength(world, who) - strength(world, victim);
    let unarmed = skill(world, who, "unarmed");
    let crime_of = |murder: bool| -> &'static str {
        if outlaw(world, victim) || kind != BodyKind::Person {
            ""
        } else if murder {
            "murder"
        } else {
            "assault"
        }
    };
    let mut o = Odds {
        how,
        why_not: approach(world, victim, m).to_string(),
        chance: 0.0,
        noise_m: QUIET_M,
        noise: "quiet",
        secs: how.secs(),
        crime: crime_of(how == How::Lethal),
        hours: [0.0, 0.0],
        with: "bare hands".into(),
    };
    match how {
        How::Choke => {
            o.hours = CHOKE_HOURS;
            if kind == BodyKind::Dead {
                o.why_not = "the dead don't breathe".into();
            } else if kind == BodyKind::Beast {
                o.why_not = "there is no holding that by the neck".into();
            } else if let Some(g) = armour_in(world, victim, Slot::Neck) {
                o.why_not = format!("their {g} guards the neck");
            } else if out_cold {
                o.why_not = "they are out cold already".into();
            }
            let base = if sleeping {
                0.92
            } else {
                0.55 + 0.06 * str_edge + 0.003 * unarmed + 0.25 * (1.0 - unaware) - 0.15
            };
            let perk = if perk(world, who, "unarmed", "takedown") {
                0.2
            } else {
                0.0
            };
            o.chance = (base + perk).clamp(0.05, 0.97);
        }
        How::Knockout => {
            o.hours = KNOCK_HOURS;
            o.noise_m = THUD_M;
            o.noise = "a thud";
            if kind == BodyKind::Dead {
                o.why_not = "the dead feel nothing".into();
            } else if out_cold {
                o.why_not = "they are out cold already".into();
            }
            let (tool, with) = match &hand {
                Some(d) if blunt(d) => (0.25, format!("your {}", d.name.to_lowercase())),
                Some(d) => {
                    let name = d.name.to_lowercase();
                    match d.skill.as_deref() {
                        Some("spears" | "firearms") => (0.1, format!("the butt of your {name}")),
                        Some("axes" | "great_axes_and_hammers") => {
                            (0.1, format!("the back of your {name}"))
                        }
                        Some("bows") => (0.0, "your fist".to_string()),
                        _ => (0.1, format!("the pommel of your {name}")),
                    }
                }
                None => (0.0, "your fist".to_string()),
            };
            o.with = with;
            let craft = hand
                .as_ref()
                .and_then(|d| d.skill.as_deref())
                .map_or(unarmed, |s| skill(world, who, s));
            let mut c = 0.45
                + tool
                + 0.04 * str_edge
                + 0.003 * craft
                + if sleeping { 0.25 } else { -0.2 * unaware };
            let sure = perk(world, who, "unarmed", "takedown");
            if sure {
                c = c.max(0.95);
            }
            if armour_in(world, victim, Slot::Head).is_some() {
                c *= if sure { 0.8 } else { 0.5 };
            }
            o.chance = c.clamp(0.05, 0.97);
        }
        How::Lethal => {
            o.noise_m = CRY_M;
            o.noise = "a cry";
            match &hand {
                Some(d) if bladed(d) => {
                    o.with = format!("your {}", d.name.to_lowercase());
                    if dagger(d) {
                        o.noise_m = QUIET_M;
                        o.noise = "quiet";
                    }
                }
                Some(d) => {
                    o.with = format!("your {}", d.name.to_lowercase());
                    o.why_not = "it takes a blade".into();
                }
                None => o.why_not = "it takes a blade".into(),
            }
            if kind == BodyKind::Dead {
                o.why_not = "it is dead already".into();
            }
            o.chance = (1.0 - 0.3 * unaware).clamp(0.05, 1.0);
        }
    }
    if silent && o.noise_m > QUIET_M {
        o.noise_m = QUIET_M;
        o.noise = "quiet";
    }
    if !o.can() {
        o.chance = 0.0;
    }
    o
}

/// A takedown decided: whether it works, and for how long they are out.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Outcome {
    pub how: How,
    pub worked: bool,
    /// Out cold for, game hours.
    pub hours: f32,
    pub odds: Odds,
    /// Woke early (a knockout's).
    pub early: bool,
}

/// Decides `how` on `victim` (the roll, the hours) without doing it: the game plays the move
/// and [`land`]s it at the animation's moment. `roll` (0..1) is for tests.
pub fn resolve(
    world: &World,
    who: Entity,
    victim: Entity,
    how: How,
    m: Moment,
    roll: Option<f32>,
) -> Result<Outcome, String> {
    let o = odds_of(world, who, victim, m, how);
    if !o.can() {
        return Err(o.why_not);
    }
    let seed = world
        .get_resource::<Time>()
        .map_or(0, |t| t.elapsed_secs_f64().to_bits())
        ^ who.to_bits().rotate_left(7)
        ^ victim.to_bits();
    let mut rng = Rng::new(seed);
    let roll = roll.unwrap_or_else(|| rng.f32());
    let worked = roll < o.chance;
    let span = rng.f32();
    let mut hours = o.hours[0] + (o.hours[1] - o.hours[0]) * span;
    let early = how == How::Knockout && rng.f32() < EARLY_WAKE;
    if early {
        hours *= EARLY_SHARE;
    }
    Ok(Outcome {
        how,
        worked,
        hours,
        odds: o,
        early,
    })
}

/// The effects of a takedown, as a brew the potions' machinery knows (its catch: a knockout's
/// sore head). `id` is `takedown.<how>`.
pub fn brew(id: &str) -> Option<BrewDef> {
    let how = How::parse(id.strip_prefix("takedown.")?)?;
    Some(BrewDef {
        id: id.into(),
        form: "drink".into(),
        effects: vec![EffectSpec {
            effect: "out_cold".into(),
            hours: match how {
                How::Choke => CHOKE_HOURS[0],
                _ => KNOCK_HOURS[0],
            },
            ..Default::default()
        }],
        after: if how == How::Knockout {
            vec![EffectSpec {
                effect: "sore_head".into(),
                power: 0.5,
                hours: SORE_HEAD_HOURS,
                ..Default::default()
            }]
        } else {
            Vec::new()
        },
        ..Default::default()
    })
}

fn at_of(world: &World, e: Entity) -> DVec3 {
    world
        .get::<Transform>(e)
        .map_or(DVec3::ZERO, |t| t.translation)
}

/// Bodies near `at` that could see it (awake, not foes, not `but`).
fn eyes_near(world: &mut World, at: DVec3, but: &[Entity]) -> Vec<Entity> {
    let near: Vec<Entity> = world
        .query_filtered::<(Entity, &Transform, &Vitals), Without<FoeLevel>>()
        .iter(world)
        .filter(|(o, t, v)| !but.contains(o) && !v.down && t.translation.distance(at) <= WITNESS_M)
        .map(|(o, _, _)| o)
        .collect();
    near.into_iter().filter(|e| !senseless(world, *e)).collect()
}

/// Does the takedown decided in `out`: out cold or dead, or missed and struck; heard, seen,
/// told, learned from.
pub fn land(world: &mut World, who: Entity, victim: Entity, out: &Outcome) {
    if world.get_entity(victim).is_err() {
        return;
    }
    let at = at_of(world, victim);
    let hand = in_hand(world, who);
    let o = &out.odds;
    // Heard.
    world.write_message(NoiseEvent {
        position: at,
        radius: if out.worked {
            o.noise_m
        } else {
            o.noise_m.max(STRUGGLE_M)
        },
        source: Some(who),
    });
    let head = at + DVec3::Y * 0.65;
    if out.worked {
        match out.how {
            How::Choke | How::Knockout => {
                // Asleep before: out cold now.
                potions::end(world, victim, "asleep");
                let mut b = brew(&format!("takedown.{}", out.how.id())).unwrap_or_default();
                if let Some(s) = b.effects.first_mut() {
                    s.hours = out.hours.max(0.1);
                }
                potions::give(world, victim, &b, Quality::Common, Some(who), 0.0);
                crate::titles::count(world, who, "subdued", 1.0);
            }
            How::Lethal => {
                let max = world.get::<Vitals>(victim).map_or(100.0, |v| v.max_health);
                let kind = hand
                    .as_ref()
                    .and_then(|d| d.damage_kinds.first().copied())
                    .unwrap_or(DamageKind::Pierce);
                world.write_message(DamageEvent {
                    target: victim,
                    amount: (max * 4.0).max(400.0),
                    kind,
                    point: head,
                    impulse: Vec3::ZERO,
                    source: Some(who),
                });
            }
        }
    } else {
        // Missed: struck all the same, and they know it.
        let (amount, kind) = match out.how {
            How::Choke => (1.0, DamageKind::Blunt),
            How::Knockout => (
                hand.as_ref().map_or(4.0, |d| d.damage * 0.5),
                DamageKind::Blunt,
            ),
            How::Lethal => (
                hand.as_ref().map_or(6.0, |d| d.damage * 2.0),
                hand.as_ref()
                    .and_then(|d| d.damage_kinds.first().copied())
                    .unwrap_or(DamageKind::Pierce),
            ),
        };
        potions::end(world, victim, "asleep");
        world.write_message(DamageEvent {
            target: victim,
            amount,
            kind,
            point: head,
            impulse: Vec3::ZERO,
            source: Some(who),
        });
    }
    // Seen: an assault (a murder on the death), by the one missed and anyone awake near.
    if !o.crime.is_empty() {
        let mut saw = eyes_near(world, at, &[who, victim]);
        if !out.worked {
            saw.push(victim);
        }
        for w in saw {
            world.write_message(StoryEvent {
                kind: "witnessed".into(),
                actor: Some(who),
                target: Some(w),
                item: "assault".into(),
                amount: 1.0,
                ..Default::default()
            });
        }
    }
    world.write_message(StoryEvent {
        kind: "taken_down".into(),
        actor: Some(who),
        target: Some(victim),
        item: format!("takedown.{}", out.how.id()),
        amount: if out.worked { 1.0 } else { 0.0 },
        ..Default::default()
    });
    // Learned from: Sneak, and the hands' skill.
    let name = world
        .get::<Name>(victim)
        .map_or("someone".to_string(), |n| n.as_str().to_string());
    let hard = (1.0 - o.chance) * 100.0;
    let xp = if out.worked { 6.0 } else { 2.0 };
    teach(
        world,
        who,
        SkillUse::new(who, "sneak", xp)
            .on(format!("takedown:{name}"))
            .difficulty(hard + 20.0),
    );
    let hands = match (out.how, &hand) {
        (How::Choke, _) | (_, None) => "unarmed".to_string(),
        (_, Some(d)) => d.skill.clone().unwrap_or_else(|| "unarmed".into()),
    };
    teach(
        world,
        who,
        SkillUse::new(who, &hands, xp * 0.75)
            .on(format!("takedown:{name}"))
            .difficulty(hard + 10.0),
    );
    bump(world);
}

/// The moment from a call's args (`behind`, `aware`, `asleep`, `light`), else from behind and
/// unaware.
fn moment_of(args: &Value) -> Moment {
    let d = Moment {
        aware: 0.2,
        ..Default::default()
    };
    let f = |k: &str, d: f32| args.get(k).and_then(Value::as_f64).map_or(d, |v| v as f32);
    let b = |k: &str, d: bool| args.get(k).and_then(Value::as_bool).unwrap_or(d);
    Moment {
        aware: f("aware", d.aware),
        asleep: b("asleep", d.asleep),
        behind: b("behind", d.behind),
        light: f("light", d.light),
    }
}

fn victim_of(world: &mut World, args: &Value) -> Result<Entity, String> {
    let sel = args
        .get("victim")
        .ok_or("'victim' (an entity id or name) is needed")?;
    engine_core::registry::resolve_entity(world, sel)
}

/// `rpg.takedown_odds`, `rpg.takedown`.
pub fn register(app: &mut App) {
    app.register_api(
        "rpg.takedown_odds",
        "The ways to take someone down from behind, for the player (or `who`): {victim, \
         behind?, aware? (0..1), asleep?} -> [{how, why_not, chance, noise_m, noise, secs, \
         crime, hours, with}].",
        r#"{"victim": "Ostrow", "aware": 0.1}"#,
        |world, args| {
            let e = who(world, &args)?;
            let v = victim_of(world, &args)?;
            Ok(json!(odds(world, e, v, moment_of(&args))))
        },
    )
    .register_api(
        "rpg.takedown",
        "Takes someone down from behind at once: {victim, how (choke | knockout | lethal), \
         behind?, aware?, asleep?, roll? (0..1)} -> {ok, worked, how, hours, chance, noise_m}. \
         Out cold for hours, or dead; missed, they are struck and know it. Seen, an assault.",
        r#"{"victim": "Ostrow", "how": "choke"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let v = victim_of(world, &args)?;
            let how = args
                .get("how")
                .and_then(Value::as_str)
                .and_then(How::parse)
                .ok_or("'how' is choke, knockout or lethal")?;
            let roll = args.get("roll").and_then(Value::as_f64).map(|r| r as f32);
            let out = match resolve(world, e, v, how, moment_of(&args), roll) {
                Ok(o) => o,
                Err(why) => return Ok(fail(why)),
            };
            land(world, e, v, &out);
            Ok(
                json!({"ok": true, "worked": out.worked, "how": how.id(), "hours": out.hours,
                      "chance": out.odds.chance, "noise_m": out.odds.noise_m,
                      "early": out.early}),
            )
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::registry::call_api;
    use engine_core::time::TimeSource;
    use engine_world::Interactor;

    fn app() -> (App, Entity, Entity) {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 20.0,
            });
        app.add_plugins((
            engine_world::WorldPlugin,
            crate::RpgPlugin {
                records: Some(RpgRecords::base()),
            },
        ));
        let me = app
            .world
            .spawn((
                Name::new("Wren"),
                Interactor,
                Transform::from_translation(DVec3::new(0.0, 0.95, 0.6)),
            ))
            .id();
        call_api(
            &mut app.world,
            "rpg.new_character",
            json!({"name": "Wren", "origin": "valley_hand", "points": ["strength", "agility"],
                   "keepsake": "nothing", "who": me.to_bits()}),
        )
        .unwrap();
        let them = app
            .world
            .spawn((
                Name::new("Joss"),
                Transform::from_translation(DVec3::new(0.0, 0.95, 0.0)),
                Vitals::default(),
                Attributes::default(),
                Belongings::default(),
            ))
            .id();
        app.update();
        (app, me, them)
    }

    /// Empty-handed (an origin may start you with something in hand).
    fn empty_handed(app: &mut App, me: Entity) {
        let records = app.world.resource::<RpgRecords>().clone();
        if let Some(mut b) = app.world.get_mut::<Belongings>(me) {
            for st in b.stacks.iter_mut() {
                if records
                    .items
                    .get(&st.item)
                    .is_some_and(|d| d.category == "weapon")
                {
                    st.worn = None;
                }
            }
        }
    }

    fn odds_for(app: &App, me: Entity, them: Entity, m: Moment, how: How) -> Odds {
        odds_of(&app.world, me, them, m, how)
    }

    fn behind() -> Moment {
        Moment {
            aware: 0.2,
            asleep: false,
            behind: true,
            light: 0.3,
        }
    }

    fn effect(app: &App, e: Entity, id: &str) -> bool {
        potions::has(&app.world, e, id)
    }

    /// From behind a choke and a knockout can be tried, a killing needs a blade; facing them or
    /// with them on their guard nothing can; a gorget stops a choke and a helmet blunts a blow.
    #[test]
    fn what_can_be_done_from_behind_and_with_what() {
        let (mut app, me, them) = app();
        empty_handed(&mut app, me);
        let c = odds_for(&app, me, them, behind(), How::Choke);
        assert!(c.can() && c.chance > 0.3 && c.noise == "quiet", "{c:?}");
        let k = odds_for(&app, me, them, behind(), How::Knockout);
        assert!(
            k.can() && k.noise == "a thud" && k.with == "your fist",
            "{k:?}"
        );
        let l = odds_for(&app, me, them, behind(), How::Lethal);
        assert_eq!(l.why_not, "it takes a blade");
        let front = Moment {
            behind: false,
            ..behind()
        };
        assert_eq!(
            odds_for(&app, me, them, front, How::Choke).why_not,
            "they would see you coming"
        );
        let guard = Moment {
            aware: 0.9,
            ..behind()
        };
        assert!(!odds_for(&app, me, them, guard, How::Knockout).can());
        // Asleep, facing or not: all but sure.
        let asleep = Moment {
            asleep: true,
            behind: false,
            ..behind()
        };
        assert!(odds_for(&app, me, them, asleep, How::Choke).chance > 0.9);

        // A dirk: a quiet killing; a club: a surer knockout.
        call_api(
            &mut app.world,
            "rpg.give",
            json!({"who": me.to_bits(), "item": "dirk"}),
        )
        .unwrap();
        call_api(
            &mut app.world,
            "rpg.equip",
            json!({"who": me.to_bits(), "item": "dirk"}),
        )
        .unwrap();
        let l = odds_for(&app, me, them, behind(), How::Lethal);
        assert!(
            l.can() && l.noise == "quiet" && l.crime == "murder",
            "{l:?}"
        );
        call_api(
            &mut app.world,
            "rpg.give",
            json!({"who": me.to_bits(), "item": "club"}),
        )
        .unwrap();
        call_api(
            &mut app.world,
            "rpg.equip",
            json!({"who": me.to_bits(), "item": "club"}),
        )
        .unwrap();
        let k2 = odds_for(&app, me, them, behind(), How::Knockout);
        assert!(k2.chance > k.chance && k2.with == "your club", "{k2:?}");
        assert_eq!(
            odds_for(&app, me, them, behind(), How::Lethal).why_not,
            "it takes a blade"
        );

        // Their gorget and helmet.
        let records = app.world.resource::<RpgRecords>().clone();
        {
            let mut b = app.world.get_mut::<Belongings>(them).unwrap();
            b.add(&records, "gorget", 1, None).unwrap();
            b.equip(&records, "gorget").unwrap();
            b.add(&records, "mail_coif", 1, None).unwrap();
            b.equip(&records, "mail_coif").unwrap();
        }
        let c = odds_for(&app, me, them, behind(), How::Choke);
        assert!(c.why_not.contains("guards the neck"), "{c:?}");
        let k3 = odds_for(&app, me, them, behind(), How::Knockout);
        assert!(k3.chance < k2.chance * 0.6, "{k3:?} {k2:?}");
    }

    /// A choke that works leaves them out cold for hours, quietly, and nobody saw; a knockout
    /// leaves a sore head when they come to.
    #[test]
    fn a_choke_puts_them_out_for_hours_and_a_knockout_leaves_a_sore_head() {
        let (mut app, me, them) = app();
        let r = call_api(
            &mut app.world,
            "rpg.takedown",
            json!({"victim": them.to_bits(), "how": "choke", "roll": 0.0}),
        )
        .unwrap();
        assert_eq!(r["worked"], true, "{r}");
        let hours = r["hours"].as_f64().unwrap();
        assert!((4.0..=8.0).contains(&hours), "{r}");
        app.update();
        assert!(effect(&app, them, "out_cold"));
        assert!(senseless(&app.world, them));
        // Already out: no second choke, but a knife still can.
        assert_eq!(
            odds_for(&app, me, them, behind(), How::Choke).why_not,
            "they are out cold already"
        );
        // The hours pass; they come to.
        potions::end(&mut app.world, them, "out_cold");
        app.update();
        assert!(!effect(&app, them, "out_cold"));

        let r = call_api(
            &mut app.world,
            "rpg.takedown",
            json!({"victim": them.to_bits(), "how": "knockout", "roll": 0.0}),
        )
        .unwrap();
        assert_eq!(r["worked"], true, "{r}");
        app.update();
        assert!(effect(&app, them, "out_cold"));
        // The knockout's time runs out: the sore head after it.
        if let Some(mut f) = app.world.get_mut::<potions::Effects>(them) {
            for e in f.on.iter_mut() {
                e.until_h = Some(-1.0);
            }
        }
        app.update_n(3);
        assert!(!effect(&app, them, "out_cold"));
        assert!(effect(&app, them, "sore_head"));
    }

    /// Missed, they are struck and know who did it: an assault on the reputation's books.
    #[test]
    fn a_missed_choke_strikes_them_and_they_know() {
        let (mut app, _me, them) = app();
        let r = call_api(
            &mut app.world,
            "rpg.takedown",
            json!({"victim": them.to_bits(), "how": "choke", "roll": 0.999}),
        )
        .unwrap();
        assert_eq!(r["worked"], false, "{r}");
        let m = app
            .world
            .resource::<bevy_ecs::message::Messages<StoryEvent>>();
        let story: Vec<StoryEvent> = m.get_cursor().read(m).cloned().collect();
        assert!(
            story
                .iter()
                .any(|s| s.kind == "witnessed" && s.target == Some(them) && s.item == "assault"),
            "{story:?}"
        );
        assert!(
            story
                .iter()
                .any(|s| s.kind == "taken_down" && s.amount == 0.0)
        );
        let m = app
            .world
            .resource::<bevy_ecs::message::Messages<DamageEvent>>();
        let hits = m.get_cursor().read(m).filter(|d| d.target == them).count();
        assert_eq!(hits, 1);
        assert!(!effect(&app, them, "out_cold"));
    }
}
