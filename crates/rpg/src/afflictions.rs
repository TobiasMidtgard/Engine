//! Sickness, venom, corruption and the afflictions of the blood (wiki play/status-effects.md,
//! "Lasting conditions", and magic/corruption.md).
//!
//! * **Catching it.** A bite from a foe whose family passes something on (a rat's rot lung, a
//!   lantern spider's venom, a vampire's sanguine fever, a werebeast's wolf fever) rolls that
//!   affliction's chance, less for a strong constitution (Endurance). The game says where a
//!   place passes one on (`exposed`), and the story can give one (`rpg.afflict`).
//! * **Waiting, showing, passing.** A disease waits its incubation before it shows (and a
//!   healer can find it before it does); some pass after their days, and the two fevers of the
//!   blood become vampirism and lycanthropy if nothing cures them in time. Venom runs for its
//!   seconds, worse in a weak body.
//! * **Cures.** Drinking a cure the record names (a clean-blood tonic, a cleansing brew, the
//!   grey fever's own cure), or paying a healer (`rpg.cure`), who can't touch the Hollowed.
//!   Vampirism and lycanthropy want more than a healer: the story cures them.
//! * **Vampirism.** Stronger and quicker to heal at night; sunlight burns (more the thirstier),
//!   fire bites deeper; thirst grows a stage at every dawn after a night without blood, and
//!   feeding (`rpg.feed`, on someone asleep at night) quenches it, a crime to anyone who sees.
//!   It holds corruption at Marked.
//! * **Lycanthropy.** The full moon forces the change for the night, wherever you are; once a
//!   day you can take it at will (`rpg.change`). Changed: far stronger, tougher, mending as you
//!   fight, no spells, no tools; people near you are frightened and the story hears who saw.
//! * **Corruption.** Magic's corruption (0..100, mirrored onto the body by the game, or set by
//!   the story) has five stages, each with its powers: animals uneasy, temples refusing, healing
//!   halved at Tainted, people fleeing and clean healers refusing at Hollowed, the Waiting Wound
//!   noticing at Claimed.
//!
//! Every affliction and stage has a **look** (pallor, red in the eyes, a wide dark pupil,
//! sweat, a yellow iris), which the game adds to the face the character was made with.
//!
//! Powers, as the roads' and titles' are (`_scale` multiply, the rest add): `stamina_scale`,
//! `endurance` (counts this much higher or lower), `mana_regen_scale`, `regen_scale`,
//! `healed_scale`, `health_scale`, `poise_scale`, `hit_scale`, `drain`, `fire_harm_scale`,
//! `cold_harm_scale`, `fight_regen`, `no_tools`; and for others to read from
//! `rpg.afflictions`: `no_casting`, `blood_spells_scale` (magic), `animals_uneasy`,
//! `people_flee`, `keen_senses` (NPC AI), `temples_refuse`, `searched`, `wound_notices`,
//! `spill_touched` (the story).
//!
//! Story events: `caught` (item: the affliction, not yet shown), `fell_ill` (it shows),
//! `afflicted` (a fever became the blood), `recovered`, `cured` (place: how: the cure's item
//! id or `healer`), `thirst` (amount: the stage), `fed` (target), `change` (amount 1 forced by
//! the moon), `change_end`, `beast_seen` (amount: how many saw), `corruption` (item: the stage,
//! amount: its number). Feeding seen is told to reputation as an assault witnessed.

use std::collections::BTreeMap;

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_world::{DamageEvent, DamageKind, GameClock, MindEffect, MindKind, StoryEvent};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::{arg_str, bump, who};
use crate::stats::{Attributes, Progress, Vitals};
use crate::survival::Surroundings;
use crate::{Belongings, RpgEvent, RpgEvents, RpgRecords};

/// Night, for the blood: from dusk to dawn, game hours.
pub const DUSK_H: f64 = 20.0;
pub const DAWN_H: f64 = 6.0;
/// The moon is full this near phase 0.5 (about a day either side of 29.5).
pub const FULL_MOON: f32 = 0.034;
/// The changed frighten people this near, m, every this often, s, for this long, s.
pub const FEAR_M: f64 = 15.0;
pub const FEAR_EVERY_S: f32 = 2.0;
pub const FEAR_S: f32 = 6.0;
/// Feeding reaches this far, m; people this near see it (and a change), m.
pub const FEED_M: f64 = 2.5;
pub const WITNESS_M: f64 = 18.0;
/// Damage over time and sunburn land this often, s.
pub const TICK_S: f32 = 0.5;
/// The game hears a sunburn at most this often, s.
pub const SUNBURN_EVERY_S: f32 = 2.5;
/// Endurance below this makes venom half as bad again.
pub const WEAK_ENDURANCE: i32 = 5;

/// A stage of an affliction (vampirism's thirst).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Stage {
    pub name: String,
    pub text: String,
    pub powers: BTreeMap<String, f32>,
    pub look: BTreeMap<String, f32>,
}

/// A disease, a venom or an affliction of the blood (records kind `affliction`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AfflictionDef {
    pub id: String,
    pub name: String,
    /// disease, poison or affliction (`kind` is the records' own word).
    pub class: String,
    /// The wiki's words: how you get it, what it does, what it needs, the law on it.
    pub got: String,
    pub does: String,
    pub needs: String,
    pub law: String,
    /// What the player notices (STAND-IN).
    pub symptoms: String,
    /// Foe families whose bite passes it on, at `chance` a bite.
    pub caught_from: Vec<String>,
    pub chance: f32,
    /// Places that pass it on (the game says when: [`exposed`]).
    pub places: Vec<String>,
    /// Game hours before it shows; days it lasts once shown (0: until cured).
    pub incubation_h: f64,
    pub lasts_days: f64,
    /// Venom: seconds it runs, and its damage a second.
    pub lasts_s: f32,
    pub dps: f32,
    /// What it becomes when its days are up uncured (the fevers of the blood).
    pub becomes: String,
    pub powers: BTreeMap<String, f32>,
    /// On at night only (vampirism).
    pub night_powers: BTreeMap<String, f32>,
    /// On while changed (lycanthropy), for `form_h` game hours at will.
    pub form_powers: BTreeMap<String, f32>,
    pub form_h: f64,
    /// The full moon forces the change.
    pub moon_forces: bool,
    /// Of max health a second in full sun, times one more for each thirst stage.
    pub sun_harm: f32,
    /// Holds corruption at least at this stage (1..5).
    pub holds_corruption: usize,
    pub stages: Vec<Stage>,
    /// Items that cure it when drunk; what a healer asks (0: a healer can't).
    pub cures: Vec<String>,
    pub healer_chits: u32,
    pub look: BTreeMap<String, f32>,
    pub form_look: BTreeMap<String, f32>,
    pub colour: [f32; 3],
}

impl AfflictionDef {
    /// A fever of the blood, or a disease: something a healer or a cure deals with.
    pub fn is_blood(&self) -> bool {
        self.class == "affliction"
    }
}

/// A stage of corruption (records kind `corruption_stage`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CorruptionStage {
    pub id: String,
    pub name: String,
    /// 1 Touched .. 5 Claimed.
    pub stage: usize,
    /// From this much corruption (of 100).
    pub at: f32,
    pub shows: String,
    pub world: String,
    pub powers: BTreeMap<String, f32>,
    pub look: BTreeMap<String, f32>,
}

/// One affliction a body carries.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Held {
    pub id: String,
    /// Caught, and shows (or showed), game hours.
    pub since_h: f64,
    pub shows_h: f64,
    pub shown: bool,
    /// Thirst stage (vampirism).
    pub stage: usize,
    /// Last fed, game hours.
    pub fed_h: f64,
    /// Venom left, s.
    pub left_s: f32,
}

/// What ails a body. Saved; the game adds it where it mirrors corruption, the rules where
/// something is caught.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Afflicted {
    pub held: Vec<Held>,
    /// Corruption, 0..100 (magic's, mirrored; or the story's).
    pub corruption: f32,
    /// The corruption stage now (0 clean, 1 Touched .. 5 Claimed).
    pub stage: usize,
    /// Changed (lycanthropy) until this game hour; forced by the moon.
    pub changed_until_h: Option<f64>,
    pub forced: bool,
    /// The day the change was last taken at will, and the night the moon last forced it.
    pub changed_day: Option<u64>,
    pub moon_night: Option<u64>,
    /// The last dawn thirst was counted at (a game day).
    pub thirst_day: Option<u64>,
    /// What is on now (from what is shown, the hour, the change and the stage).
    #[serde(skip)]
    pub powers: BTreeMap<String, f32>,
    /// The face's changes now.
    #[serde(skip)]
    pub look: BTreeMap<String, f32>,
    #[serde(skip)]
    pub tick_s: f32,
    #[serde(skip)]
    pub sun_harm: f32,
    #[serde(skip)]
    pub sunburn_s: f32,
    #[serde(skip)]
    pub fear_s: f32,
    #[serde(skip)]
    pub seen: bool,
}

impl Afflicted {
    /// A `_scale` power (1 without it).
    pub fn scale(&self, key: &str) -> f32 {
        self.powers.get(key).copied().unwrap_or(1.0)
    }
    pub fn bonus(&self, key: &str) -> f32 {
        self.powers.get(key).copied().unwrap_or(0.0)
    }
    pub fn has(&self, key: &str) -> bool {
        self.powers.get(key).is_some_and(|v| *v != 0.0)
    }
    /// Carries `id` (shown or not).
    pub fn holds(&self, id: &str) -> bool {
        self.held.iter().any(|h| h.id == id)
    }
    /// Carries `id`, shown.
    pub fn showing(&self, id: &str) -> Option<&Held> {
        self.held.iter().find(|h| h.id == id && h.shown)
    }
    /// Changed now.
    pub fn changed(&self, now_h: f64) -> bool {
        self.changed_until_h.is_some_and(|u| now_h < u)
    }
    /// Fire, cold and magic taken (a price's weakness, the blood's).
    pub fn taken(&self, kind: DamageKind) -> f32 {
        match kind {
            DamageKind::Fire => self.scale("fire_harm_scale"),
            DamageKind::Cold => self.scale("cold_harm_scale"),
            DamageKind::Magic => self.scale("magic_harm_scale"),
            _ => 1.0,
        }
    }
}

/// A `_scale` power from the roads and the blood together (1 without either).
pub fn scale_of(b: Option<&crate::ascension::Beyond>, a: Option<&Afflicted>, key: &str) -> f32 {
    b.map_or(1.0, |b| b.scale(key)) * a.map_or(1.0, |a| a.scale(key))
}

/// An adding power from the roads and the blood together.
pub fn bonus_of(b: Option<&crate::ascension::Beyond>, a: Option<&Afflicted>, key: &str) -> f32 {
    b.map_or(0.0, |b| b.bonus(key)) + a.map_or(0.0, |a| a.bonus(key))
}

/// Something about a body's afflictions for the game to show: `what` is "caught" (not yet
/// shown: the player doesn't know), "shows", "turned" (a fever became the blood), "cured",
/// "recovered", "venom_ends", "thirst", "sunburn", "fed", "change", "change_end" or
/// "corruption" (`id` the stage's, empty when clean again); `id` the affliction.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct AfflictionMoment {
    pub who: Entity,
    pub what: String,
    pub id: String,
    pub at: DVec3,
}

/// `who`'s powers from what ails them now.
pub fn has_power(world: &World, who: Entity, key: &str) -> bool {
    world.get::<Afflicted>(who).is_some_and(|a| a.has(key))
}

fn now_h(world: &World) -> f64 {
    crate::reputation::game_hours(world)
}

fn hour_day(world: &World) -> (f64, u64) {
    world
        .get_resource::<GameClock>()
        .map_or((12.0, 0), |c| (c.hour(), c.day()))
}

fn is_night(hour: f64) -> bool {
    !(DAWN_H..DUSK_H).contains(&hour)
}

fn at_of(world: &World, e: Entity) -> DVec3 {
    world
        .get::<Transform>(e)
        .map_or(DVec3::ZERO, |t| t.translation)
}

fn story(world: &mut World, kind: &str, who: Entity, item: &str, amount: f64) {
    story_to(world, kind, who, None, item, "", amount);
}

fn story_to(
    world: &mut World,
    kind: &str,
    who: Entity,
    target: Option<Entity>,
    item: &str,
    place: &str,
    amount: f64,
) {
    world.write_message(StoryEvent {
        kind: kind.into(),
        actor: Some(who),
        target,
        item: item.into(),
        place: place.into(),
        amount,
    });
}

fn moment(world: &mut World, who: Entity, what: &str, id: &str) {
    let at = at_of(world, who);
    world.write_message(AfflictionMoment {
        who,
        what: what.into(),
        id: id.into(),
        at,
    });
}

fn def(world: &World, id: &str) -> Option<AfflictionDef> {
    world.resource::<RpgRecords>().afflictions.get(id).cloned()
}

// ---------------------------------------------------------------- catching and curing

/// Gives `who` the affliction `id` now (waiting its incubation unless `at_once`). Returns
/// false when it is unknown or already carried.
pub fn catch(world: &mut World, who: Entity, id: &str, at_once: bool) -> bool {
    let Some(d) = def(world, id) else {
        return false;
    };
    let now = now_h(world);
    let mut a = world.get::<Afflicted>(who).cloned().unwrap_or_default();
    if a.holds(id) {
        return false;
    }
    let shows = if at_once { now } else { now + d.incubation_h };
    let shown = shows <= now;
    a.held.push(Held {
        id: id.into(),
        since_h: now,
        shows_h: shows,
        shown,
        stage: 0,
        fed_h: now,
        left_s: d.lasts_s,
    });
    world.entity_mut(who).insert(a);
    story(world, "caught", who, id, 0.0);
    moment(world, who, "caught", id);
    if shown {
        story(world, "fell_ill", who, id, 0.0);
        moment(world, who, "shows", id);
    }
    bump(world);
    true
}

/// `who` was exposed to `source` (a foe family or a place): rolls each affliction it passes
/// on, less for a strong constitution. `salt` makes the roll its own (the hit, the hour).
/// Returns what was caught.
pub fn exposed(world: &mut World, who: Entity, source: &str, salt: &str) -> Vec<String> {
    if world.get::<Progress>(who).is_none() {
        return Vec::new();
    }
    let endurance = world.get::<Attributes>(who).map_or(4, |a| a.endurance);
    let resist = (1.0 - 0.04 * endurance as f32).clamp(0.3, 1.0);
    let held: Vec<String> = world
        .get::<Afflicted>(who)
        .map(|a| a.held.iter().map(|h| h.id.clone()).collect())
        .unwrap_or_default();
    let candidates: Vec<(String, f32)> = world
        .resource::<RpgRecords>()
        .afflictions
        .values()
        .filter(|d| d.caught_from.iter().chain(&d.places).any(|s| s == source))
        .filter(|d| !held.contains(&d.id))
        .map(|d| (d.id.clone(), d.chance.max(0.0)))
        .collect();
    let me = who.to_bits().to_string();
    let mut out = Vec::new();
    for (id, chance) in candidates {
        let roll = crate::foes::unit(&[&id, &me, salt, "caught"]);
        if roll < chance * resist && catch(world, who, &id, false) {
            out.push(id);
        }
    }
    out
}

/// Takes `id` off `who` (cured or passed); `how` for the story ("healer", an item id,
/// "recovered", "story").
pub fn cure(world: &mut World, who: Entity, id: &str, how: &str) -> bool {
    let Some(mut a) = world.get::<Afflicted>(who).cloned() else {
        return false;
    };
    let before = a.held.len();
    a.held.retain(|h| h.id != id);
    if a.held.len() == before {
        return false;
    }
    if id == "lycanthropy" {
        a.changed_until_h = None;
    }
    world.entity_mut(who).insert(a);
    let what = if how == "recovered" {
        "recovered"
    } else {
        "cured"
    };
    story_to(world, what, who, None, id, how, 0.0);
    moment(world, who, what, id);
    bump(world);
    true
}

/// Drinks `item` if it cures something the records know (`None` when it cures nothing at
/// all, so the item's own use goes on). Cures every affliction it names that `who` carries.
pub fn drink_cure(world: &mut World, who: Entity, item: &str) -> Option<Result<Value, String>> {
    let cures: Vec<String> = world
        .resource::<RpgRecords>()
        .afflictions
        .values()
        .filter(|d| d.cures.iter().any(|c| c == item))
        .map(|d| d.id.clone())
        .collect();
    if cures.is_empty() {
        return None;
    }
    if has_power(world, who, "no_tools") {
        return Some(Ok(json!({"ok": false, "why": "Not with those hands."})));
    }
    let Some(mut bag) = world.get::<Belongings>(who).cloned() else {
        return Some(Err("carries nothing".into()));
    };
    if bag.take_best(item).is_none() {
        return Some(Ok(
            json!({"ok": false, "why": format!("no {item} carried")}),
        ));
    }
    world.entity_mut(who).insert(bag);
    let mut cured = Vec::new();
    for id in cures {
        if cure(world, who, &id, item) {
            cured.push(id);
        }
    }
    world.resource_mut::<RpgEvents>().push(RpgEvent::Used {
        who,
        item: item.into(),
        stopped_bleeding: false,
    });
    bump(world);
    Some(Ok(json!({"ok": true, "cured": cured})))
}

// ---------------------------------------------------------------- systems

/// Bites that pass something on (`Update`).
pub fn bites(world: &mut World, mut seen: Local<MessageCursor<DamageEvent>>) {
    let hits: Vec<DamageEvent> = match world.get_resource::<Messages<DamageEvent>>() {
        Some(m) => seen.read(m).cloned().collect(),
        None => return,
    };
    if hits.is_empty() {
        return;
    }
    let now = now_h(world);
    for (n, hit) in hits.into_iter().enumerate() {
        if hit.amount <= 0.0
            || !matches!(
                hit.kind,
                DamageKind::Blunt | DamageKind::Slash | DamageKind::Pierce
            )
        {
            continue;
        }
        let Some(src) = hit.source.filter(|s| *s != hit.target) else {
            continue;
        };
        let Some(kind) = world
            .get::<crate::foes::FoeLevel>(src)
            .map(|f| f.kind.clone())
        else {
            continue;
        };
        let family = world
            .resource::<RpgRecords>()
            .foes
            .get(&kind)
            .map_or(kind.clone(), |f| f.family.clone());
        let salt = format!("{now:.4}:{n}");
        exposed(world, hit.target, &family, &salt);
        if family != kind {
            exposed(world, hit.target, &kind, &salt);
        }
    }
}

/// What ails each body, kept (`Update`): incubations ending, days passing, venom running,
/// thirst and the sun, the moon and the change, corruption's stage, and the powers and the
/// look for now.
pub fn keep(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs().clamp(0.0, 0.25);
    let now = now_h(world);
    let (hour, day) = hour_day(world);
    let night = is_night(hour);
    let bodies: Vec<Entity> = world
        .query_filtered::<Entity, With<Afflicted>>()
        .iter(world)
        .collect();
    for e in bodies {
        let Some(mut a) = world.get::<Afflicted>(e).cloned() else {
            continue;
        };
        let was = a.clone();
        let mut said: Vec<(&'static str, String, f64)> = Vec::new();
        let mut hurt = 0.0f32;
        let mut burn = 0.0f32;
        let defs: Vec<Option<AfflictionDef>> = a.held.iter().map(|h| def(world, &h.id)).collect();
        let endurance = world.get::<Attributes>(e).map_or(4, |x| x.endurance);
        let surround = world.get::<Surroundings>(e).copied().unwrap_or_default();
        let max_health = world.get::<Vitals>(e).map_or(100.0, |v| v.max_health);
        let mut next: Vec<Held> = Vec::new();
        for (mut h, d) in a.held.drain(..).zip(defs) {
            let Some(d) = d else { continue };
            if !h.shown && now >= h.shows_h {
                h.shown = true;
                said.push(("fell_ill", h.id.clone(), 0.0));
            }
            if !h.shown {
                next.push(h);
                continue;
            }
            // Its days up: a fever of the blood turns; anything else passes.
            if d.lasts_days > 0.0 && now >= h.shows_h + d.lasts_days * 24.0 {
                if !d.becomes.is_empty() {
                    said.push(("afflicted", d.becomes.clone(), 0.0));
                    next.push(Held {
                        id: d.becomes.clone(),
                        since_h: now,
                        shows_h: now,
                        shown: true,
                        stage: 0,
                        fed_h: now,
                        left_s: 0.0,
                    });
                } else {
                    said.push(("recovered", h.id.clone(), 0.0));
                }
                continue;
            }
            // Venom running.
            if d.lasts_s > 0.0 {
                h.left_s -= dt;
                let weak = if endurance < WEAK_ENDURANCE { 1.5 } else { 1.0 };
                hurt += d.dps * weak * dt;
                if h.left_s <= 0.0 {
                    said.push(("venom_ends", h.id.clone(), 0.0));
                    continue;
                }
            }
            // Thirst: a stage more at each dawn after a day without blood.
            if !d.stages.is_empty() && hour >= DAWN_H && a.thirst_day != Some(day) {
                if a.thirst_day.is_some() && now - h.fed_h >= 20.0 && h.stage + 1 < d.stages.len() {
                    h.stage += 1;
                    said.push(("thirst", h.id.clone(), h.stage as f64));
                }
                a.thirst_day = Some(day);
            }
            // The sun.
            if d.sun_harm > 0.0 && surround.sun > 0.05 && !surround.sheltered {
                burn += d.sun_harm * max_health * (1.0 + h.stage as f32) * surround.sun * dt;
            }
            // The moon.
            if d.moon_forces && night && (surround.moon - 0.5).abs() < FULL_MOON {
                let key = if hour >= DUSK_H {
                    day
                } else {
                    day.saturating_sub(1)
                };
                if a.moon_night != Some(key) {
                    a.moon_night = Some(key);
                    if !a.changed_until_h.is_some_and(|u| now < u) {
                        let until = now + (DAWN_H - hour).rem_euclid(24.0);
                        a.changed_until_h = Some(until);
                        a.forced = true;
                        a.seen = false;
                        said.push(("change", h.id.clone(), 1.0));
                    }
                }
            }
            next.push(h);
        }
        a.held = next;
        // The change ends.
        if a.changed_until_h.is_some_and(|u| now >= u) {
            a.changed_until_h = None;
            a.forced = false;
            said.push(("change_end", "lycanthropy".into(), 0.0));
        }
        let changed = a.changed(now);
        // Powers and the look for now.
        let (powers, look, stage) = {
            let records = world.resource::<RpgRecords>();
            compose(records, &a, night, changed)
        };
        if stage != a.stage {
            let id = records_stage_id(world, stage);
            said.push(("corruption", id, stage as f64));
            a.stage = stage;
        }
        a.powers = powers;
        a.look = look;
        // Damage over time and the sun, a tick at a time.
        a.tick_s += dt;
        a.sun_harm += burn;
        let mut hits = Vec::new();
        if a.tick_s >= TICK_S {
            a.tick_s = 0.0;
            if hurt > 0.0 {
                hits.push((hurt / dt.max(1e-4) * TICK_S, DamageKind::Bleed));
            }
            if a.sun_harm > 0.0 {
                hits.push((a.sun_harm, DamageKind::Fire));
                a.sun_harm = 0.0;
            }
        }
        a.sunburn_s = (a.sunburn_s - dt).max(0.0);
        let sunburn = burn > 0.0 && a.sunburn_s <= 0.0;
        if sunburn {
            a.sunburn_s = SUNBURN_EVERY_S;
        }
        // The changed frighten whoever is near, and the story hears who saw.
        let mut frighten = false;
        if changed {
            a.fear_s -= dt;
            if a.fear_s <= 0.0 {
                a.fear_s = FEAR_EVERY_S;
                frighten = true;
            }
        }
        let first_seen = changed && !a.seen;
        if first_seen {
            a.seen = true;
        }
        if a != was {
            world.entity_mut(e).insert(a);
        }
        // Wounds closing while the beast fights.
        let mend = world
            .get::<Afflicted>(e)
            .map_or(0.0, |a| a.bonus("fight_regen"));
        if mend > 0.0
            && let Some(mut v) = world.get_mut::<Vitals>(e)
            && !v.down
            && v.since_hurt_s < 8.0
        {
            let top = v.max_health;
            v.health = (v.health + mend * top * dt).min(top);
        }
        let at = at_of(world, e);
        for (amount, kind) in hits {
            world.write_message(DamageEvent {
                target: e,
                amount,
                kind,
                point: at,
                impulse: Vec3::ZERO,
                source: None,
            });
        }
        if sunburn {
            moment(world, e, "sunburn", "vampirism");
        }
        if frighten || first_seen {
            let near = people_near(world, e, if first_seen { WITNESS_M } else { FEAR_M });
            if frighten {
                for p in &near {
                    world.write_message(MindEffect {
                        target: *p,
                        kind: MindKind::Fear,
                        secs: FEAR_S,
                        source: Some(e),
                    });
                }
            }
            if first_seen {
                story(world, "beast_seen", e, "lycanthropy", near.len() as f64);
            }
        }
        for (what, id, amount) in said {
            tell(world, e, what, &id, amount);
        }
    }
}

fn records_stage_id(world: &World, stage: usize) -> String {
    world
        .resource::<RpgRecords>()
        .corruption
        .values()
        .find(|s| s.stage == stage)
        .map_or(String::new(), |s| s.id.clone())
}

/// A moment told to the story and the game.
fn tell(world: &mut World, e: Entity, what: &str, id: &str, amount: f64) {
    let shown = match what {
        "fell_ill" => "shows",
        "afflicted" => "turned",
        w => w,
    };
    story(world, what, e, id, amount);
    moment(world, e, shown, id);
    bump(world);
}

/// Bodies near `e` that can be frightened or can see (people and beasts, not `e`).
fn people_near(world: &mut World, e: Entity, reach: f64) -> Vec<Entity> {
    let at = at_of(world, e);
    world
        .query_filtered::<(Entity, &Transform), With<Vitals>>()
        .iter(world)
        .filter(|(o, t)| *o != e && t.translation.distance(at) <= reach)
        .map(|(o, _)| o)
        .collect()
}

/// The powers, the look and the corruption stage from what is carried now.
pub fn compose(
    records: &RpgRecords,
    a: &Afflicted,
    night: bool,
    changed: bool,
) -> (BTreeMap<String, f32>, BTreeMap<String, f32>, usize) {
    let mut powers = BTreeMap::new();
    let mut look: BTreeMap<String, f32> = BTreeMap::new();
    let add_look = |look: &mut BTreeMap<String, f32>, from: &BTreeMap<String, f32>| {
        for (k, v) in from {
            *look.entry(k.clone()).or_insert(0.0) += v;
        }
    };
    let mut hold = 0usize;
    for h in a.held.iter().filter(|h| h.shown) {
        let Some(d) = records.afflictions.get(&h.id) else {
            continue;
        };
        crate::ascension::add_powers(&mut powers, &d.powers);
        add_look(&mut look, &d.look);
        if night {
            crate::ascension::add_powers(&mut powers, &d.night_powers);
        }
        if changed && !d.form_powers.is_empty() {
            crate::ascension::add_powers(&mut powers, &d.form_powers);
            add_look(&mut look, &d.form_look);
        }
        if let Some(s) = d.stages.get(h.stage) {
            crate::ascension::add_powers(&mut powers, &s.powers);
            add_look(&mut look, &s.look);
        }
        hold = hold.max(d.holds_corruption);
    }
    let by_number = records
        .corruption
        .values()
        .filter(|s| a.corruption >= s.at)
        .map(|s| s.stage)
        .max()
        .unwrap_or(0);
    let stage = by_number.max(hold);
    if let Some(s) = records.corruption.values().find(|s| s.stage == stage) {
        crate::ascension::add_powers(&mut powers, &s.powers);
        add_look(&mut look, &s.look);
    }
    (powers, look, stage)
}

// ---------------------------------------------------------------- calls

fn afflictions_json(world: &World, e: Entity) -> Value {
    let records = world.resource::<RpgRecords>();
    let now = now_h(world);
    let a = world.get::<Afflicted>(e).cloned().unwrap_or_default();
    let name_of = |id: &str| {
        records
            .items
            .get(id)
            .map_or(id.to_string(), |i| i.name.clone())
    };
    let held: Vec<Value> = a
        .held
        .iter()
        .filter_map(|h| {
            let d = records.afflictions.get(&h.id)?;
            Some(json!({
                "id": h.id, "name": d.name, "class": d.class, "shown": h.shown,
                "symptoms": if h.shown { d.symptoms.clone() } else { String::new() },
                "does": d.does, "needs": d.needs, "law": d.law,
                "since_h": h.since_h, "shows_h": h.shows_h,
                "days_left": (d.lasts_days > 0.0).then(|| (h.shows_h + d.lasts_days * 24.0 - now) / 24.0),
                "becomes": d.becomes,
                "stage": d.stages.get(h.stage).map(|s| json!({"n": h.stage, "name": s.name, "text": s.text})),
                "left_s": (d.lasts_s > 0.0).then_some(h.left_s),
                "cures": d.cures.iter().map(|c| name_of(c)).collect::<Vec<_>>(),
                "healer_chits": d.healer_chits,
                "colour": d.colour,
            }))
        })
        .collect();
    let stage = records.corruption.values().find(|s| s.stage == a.stage);
    json!({
        "held": held,
        "corruption": a.corruption,
        "stage": stage.map(|s| json!({"n": s.stage, "id": s.id, "name": s.name, "shows": s.shows,
            "world": s.world})),
        "changed": a.changed(now),
        "changed_until_h": a.changed_until_h,
        "forced": a.forced,
        "powers": a.powers,
        "look": a.look,
    })
}

fn api_afflict(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let id = arg_str(&args, "id")?.to_string();
    if def(world, &id).is_none() {
        return Err(format!("no affliction '{id}'"));
    }
    let at_once = args
        .get("at_once")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Ok(json!({"ok": catch(world, e, &id, at_once)}))
}

fn api_cure(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    // The story's cure: no price, anything at all.
    if args.get("force").and_then(Value::as_bool).unwrap_or(false) {
        let id = arg_str(&args, "id")?.to_string();
        return Ok(json!({"ok": cure(world, e, &id, "story")}));
    }
    let healer = engine_core::registry::resolve_entity(
        world,
        args.get("healer").ok_or("'healer' (who cures) needed")?,
    )?;
    let ask = args.get("ask").and_then(Value::as_bool).unwrap_or(false);
    let only = args.get("id").and_then(Value::as_str).map(str::to_string);
    let a = world.get::<Afflicted>(e).cloned().unwrap_or_default();
    if a.has("clean_healers_refuse") {
        return Ok(
            json!({"ok": false, "why": "The healer won't lay a hand on you: whatever is \
            in you has gone too deep for clean hands."}),
        );
    }
    let records = world.resource::<RpgRecords>();
    let mut can = Vec::new();
    let mut cannot = Vec::new();
    let mut price = 0u64;
    for h in &a.held {
        if only.as_deref().is_some_and(|o| o != h.id) {
            continue;
        }
        let Some(d) = records.afflictions.get(&h.id) else {
            continue;
        };
        if d.healer_chits > 0 && !d.is_blood() {
            price += u64::from(d.healer_chits);
            can.push(json!({"id": d.id, "name": d.name, "chits": d.healer_chits,
                "shown": h.shown}));
        } else {
            cannot.push(json!({"id": d.id, "name": d.name, "cures": d.cures}));
        }
    }
    let have = world.get::<Belongings>(e).map_or(0, |b| b.chits);
    if ask {
        return Ok(
            json!({"ok": true, "asked": true, "can": can, "cannot": cannot,
            "price": price, "have": have}),
        );
    }
    if can.is_empty() {
        return Ok(
            json!({"ok": false, "why": "Nothing a healer's hands can mend.",
            "cannot": cannot}),
        );
    }
    if have < price {
        return Ok(
            json!({"ok": false, "why": format!("{price} chits, and you have {have}"),
            "can": can, "price": price}),
        );
    }
    if let Some(mut b) = world.get_mut::<Belongings>(e) {
        b.chits -= price;
    }
    if let Some(mut b) = world.get_mut::<Belongings>(healer) {
        b.chits += price;
    }
    let ids: Vec<String> = can
        .iter()
        .filter_map(|c| c["id"].as_str().map(str::to_string))
        .collect();
    for id in &ids {
        cure(world, e, id, "healer");
    }
    story_to(world, "buy", e, Some(healer), "healing", "", price as f64);
    Ok(json!({"ok": true, "cured": ids, "price": price, "cannot": cannot}))
}

fn api_feed(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let target =
        engine_core::registry::resolve_entity(world, args.get("target").ok_or("'target' needed")?)?;
    let Some(a) = world.get::<Afflicted>(e).cloned() else {
        return Ok(json!({"ok": false, "why": "You have no thirst for that."}));
    };
    if a.showing("vampirism").is_none() {
        return Ok(json!({"ok": false, "why": "You have no thirst for that."}));
    }
    let (hour, _) = hour_day(world);
    if !is_night(hour) {
        return Ok(json!({"ok": false, "why": "Not by daylight."}));
    }
    if at_of(world, e).distance(at_of(world, target)) > FEED_M {
        return Ok(json!({"ok": false, "why": "Too far."}));
    }
    if world.get::<Vitals>(target).is_none() || target == e {
        return Ok(json!({"ok": false, "why": "There's no blood in that."}));
    }
    let now = now_h(world);
    let mut a = a;
    for h in a.held.iter_mut().filter(|h| h.id == "vampirism") {
        h.stage = 0;
        h.fed_h = now;
    }
    world.entity_mut(e).insert(a);
    let took = if let Some(mut v) = world.get_mut::<Vitals>(target) {
        let t = (v.max_health * 0.15).min((v.health - 1.0).max(0.0));
        v.health -= t;
        t
    } else {
        0.0
    };
    if let Some(mut v) = world.get_mut::<Vitals>(e) {
        v.health = (v.health + v.max_health * 0.2).min(v.max_health);
    }
    story_to(
        world,
        "fed",
        e,
        Some(target),
        "vampirism",
        "",
        f64::from(took),
    );
    moment(world, e, "fed", "vampirism");
    // Anyone awake and near enough saw it: an assault, to reputation.
    let saw: Vec<Entity> = people_near(world, e, WITNESS_M)
        .into_iter()
        .filter(|p| *p != target)
        .collect();
    for w in &saw {
        story_to(world, "witnessed", e, Some(*w), "assault", "", 1.0);
    }
    bump(world);
    Ok(json!({"ok": true, "seen_by": saw.len()}))
}

fn api_change(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let Some(mut a) = world.get::<Afflicted>(e).cloned() else {
        return Ok(json!({"ok": false, "why": "There is no beast in you."}));
    };
    let Some(d) = def(world, "lycanthropy") else {
        return Err("no lycanthropy record".into());
    };
    if a.showing("lycanthropy").is_none() {
        return Ok(json!({"ok": false, "why": "There is no beast in you."}));
    }
    let now = now_h(world);
    let (_, day) = hour_day(world);
    if args.get("end").and_then(Value::as_bool).unwrap_or(false) {
        if !a.changed(now) {
            return Ok(json!({"ok": false, "why": "You are yourself."}));
        }
        if a.forced {
            return Ok(json!({"ok": false, "why": "The moon holds you until dawn."}));
        }
        a.changed_until_h = Some(now);
        world.entity_mut(e).insert(a);
        return Ok(json!({"ok": true}));
    }
    if a.changed(now) {
        return Ok(json!({"ok": false, "why": "The beast is already out."}));
    }
    // Silver in the blood (silver dust, crate::potions).
    if crate::potions::has(world, e, "no_change") {
        return Ok(json!({"ok": false, "why": "Silver burns in you: the beast won't come."}));
    }
    if a.changed_day == Some(day) {
        return Ok(json!({"ok": false, "why": "The beast won't come twice in a day."}));
    }
    a.changed_until_h = Some(now + d.form_h);
    a.changed_day = Some(day);
    a.forced = false;
    a.seen = false;
    world.entity_mut(e).insert(a);
    tell(world, e, "change", "lycanthropy", 0.0);
    Ok(json!({"ok": true, "until_h": now + d.form_h}))
}

fn api_corruption(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let mut a = world.get::<Afflicted>(e).cloned().unwrap_or_default();
    if let Some(v) = args.get("set").and_then(Value::as_f64) {
        a.corruption = v.clamp(0.0, 100.0) as f32;
    }
    if let Some(v) = args.get("add").and_then(Value::as_f64) {
        a.corruption = (a.corruption + v as f32).clamp(0.0, 100.0);
    }
    let c = a.corruption;
    world.entity_mut(e).insert(a);
    Ok(json!({"ok": true, "corruption": c}))
}

/// Problems with the afflictions and corruption's stages.
pub fn check(records: &RpgRecords) -> Vec<String> {
    let mut out = Vec::new();
    for d in records.afflictions.values() {
        if !d.becomes.is_empty() && !records.afflictions.contains_key(&d.becomes) {
            out.push(format!(
                "affliction '{}': becomes unknown '{}'",
                d.id, d.becomes
            ));
        }
        for c in &d.cures {
            if !records.items.is_empty() && !records.items.contains_key(c) {
                out.push(format!("affliction '{}': cure '{c}' is no item", d.id));
            }
        }
        for f in &d.caught_from {
            if !records.foes.is_empty()
                && !records.foes.values().any(|x| &x.family == f || &x.id == f)
            {
                out.push(format!("affliction '{}': no foe of family '{f}'", d.id));
            }
        }
    }
    if !records.corruption.is_empty() && records.corruption.len() != 5 {
        out.push(format!(
            "corruption: {} stages of the wiki's 5",
            records.corruption.len()
        ));
    }
    out
}

pub fn register(app: &mut App) {
    use engine_world::SaveAppExt;
    app.add_message::<AfflictionMoment>();
    app.register_component::<Afflicted>(
        "What ails a body: diseases (shown or still waiting), venom, the blood (vampirism's \
         thirst, lycanthropy's change), corruption and its stage; powers and look: what is on now.",
    )
    .save_component::<Afflicted>();
    app.add_systems(Update, (bites, keep).chain());
    app.register_api(
        "rpg.afflictions",
        "What ails the player: {held [{id, name, class, shown, symptoms, days_left, becomes, \
         stage, left_s, cures, healer_chits}], corruption, stage {n, name, shows, world}, \
         changed, forced, powers, look}.",
        "{}",
        |world, args| {
            let e = who(world, &args)?;
            Ok(afflictions_json(world, e))
        },
    )
    .register_api(
        "rpg.afflict",
        "Gives the player an affliction (the story's): {id, at_once}; it waits its incubation \
         unless at_once.",
        r#"{"id": "rot_lung", "at_once": true}"#,
        api_afflict,
    )
    .register_api(
        "rpg.cure",
        "A healer cures what they can for chits: {healer, id?, ask} (ask: what they would cure \
         and the price, nothing paid); {id, force: true} is the story's cure, of anything.",
        r#"{"healer": "Una Vell"}"#,
        api_cure,
    )
    .register_api(
        "rpg.feed",
        "A vampire feeds on someone near, at night: {target}. Thirst gone; seen, an assault.",
        r#"{"target": "Ostrow"}"#,
        api_feed,
    )
    .register_api(
        "rpg.change",
        "A werebeast takes the change at will, once a day: {}; {end: true} ends one not forced \
         by the moon.",
        "{}",
        api_change,
    )
    .register_api(
        "rpg.corruption",
        "Sets or adds corruption on the player (0..100), where magic doesn't: {set} or {add}.",
        r#"{"add": 10}"#,
        api_corruption,
    );
}
