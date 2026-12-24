//! Potions, poisons and the effects they leave (wiki items/potions-and-poisons.md,
//! crafting/alchemy.md's recipes, play/status-effects.md).
//!
//! * **Brews** (`brews.json`, kind `brew`): what each potion, salve, smoke, dust, coating, acid
//!   and draught does when it is used. Each holds effects ([`EffectSpec`]: a power, how long in
//!   world seconds or game hours, and how much one dose fills the effect's bar), the catch that
//!   follows when they end (`after`), the law on it and, for a coating, how many cuts it lasts.
//!   A brew's quality makes it stronger (×1, ×1.25, ×1.5).
//! * **Effects** ([`Effects`], saved): timed effects on a body. Most take hold at once; some
//!   **build up** first: a bar fills with each cut of a coated blade or each second in a cloud
//!   and, after holding a few seconds ([`BUILD_HOLDS_S`]), empties slowly ([`BUILD_FADES`]);
//!   at full the effect takes hold.
//! * What they do: harder blows (`strength`), more damage and less armour (`rage`), faster
//!   swings and, for the player, a world slowed by a fifth (`quicken`), fewer fizzles
//!   (`clarity`, `steady`), steadier picks (`steady`), wound penalties ignored (`numb`), cold or
//!   heat kept out (`warmth`, `cool`), fire or frost halved (`ward_fire`, `ward_frost`), a joint
//!   unlocked and a bone knitted overnight (`knit`), restful sleep (`sleep_well`), and looks
//!   for the game (`night_eyes`, `glow`, `visions`, `seem_dead`, `seem_ill`, `seem_drunk`,
//!   `truthful`, `gills`, `breath`, `still_heart`, `unfeeling`).
//! * Harm: damage every second (`poisoned`, worse with Endurance below 5; `bane` burns only
//!   vampires and werebeasts), can't move (`paralysed`, the body's time nearly stopped), a fifth
//!   slower (`slowed`), weaker blows and breath (`weakened`), coughing and blind (`choking`:
//!   people flee the smoke), sneezing (`sour`: a dog loses the scent), asleep (`asleep`: the
//!   world's people drop, asleep to NPC AI (`MindKind::Sleep`); a blow wakes them), out cold
//!   (`out_cold`, from a takedown: senseless for hours, blows or no) and a sore head after, Blackroot (dead in a day unless a
//!   Masterwork clean-blood tonic is drunk in the first hour), slow grey (the grey fever, given
//!   quietly).
//! * **Catches**: bull tonic leaves shaking hands, quickening exhaustion, the berserk draught a
//!   Presence check or seeing red.
//! * **Using them** (`rpg.use_item` does the natural thing with each): drink or rub in
//!   ([`drank`]); coat the blade in hand (`rpg.coat`: each cut spends a dose); throw a smoke or
//!   a dust (`rpg.throw`: a cloud where it lands); pour acid on the nearest lock (`rpg.acid`:
//!   open in a minute, loudly); slip a draught into someone's cup (`rpg.slip`: thief's hands,
//!   and a crime when it is seen). `rpg.effects` lists what is on a body for the HUD.

use std::collections::BTreeMap;

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::math::Rng;
use engine_core::prelude::*;
use engine_core::registry::resolve_entity;
use engine_core::time::{LocalTimeScale, TimeDilation};
use engine_world::combat::{BodyInjuries, ItemClass};
use engine_world::{
    DamageEvent, DamageKind, Interactor, MindEffect, MindKind, NoiseEvent, StoryEvent, TimeSkipped,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::{arg_str, bump, fail, who};
use crate::items::Slot;
use crate::reputation::game_hours;
use crate::stats::{Attributes, Vitals};
use crate::{Belongings, CharacterStats, Quality, RpgRecords, Skills};

/// How fast a build-up bar empties, of its whole a second.
pub const BUILD_FADES: f32 = 0.08;
/// A bar holds this long after its last fill before it starts to empty.
pub const BUILD_HOLDS_S: f32 = 4.0;
/// A paralysed body's time runs this fast.
pub const PARALYSED_TIME: f32 = 0.04;
/// The world runs this fast while the player is quickened (a fifth slower).
pub const QUICK_WORLD: f32 = 0.8;
/// The time dilation key quickening holds.
pub const QUICKEN_KEY: &str = "rpg.quickening";
/// Below this Endurance poison does half again as much.
pub const WEAK_ENDURANCE: i32 = 5;
/// A Masterwork clean-blood tonic saves a Blackroot drinker within this many game hours.
pub const BLACKROOT_SAVE_H: f64 = 1.0;
/// Close enough to slip something into a cup, m.
pub const SLIP_M: f64 = 2.5;
/// How far a jar is thrown when nowhere is named, and the farthest, m.
pub const THROW_M: f64 = 6.0;
pub const THROW_MAX_M: f64 = 20.0;
/// Acid reaches a lock this near, m.
pub const ACID_M: f64 = 2.5;
/// Who sees a slip or a smoke from this near, m.
pub const WITNESS_M: f64 = 10.0;
/// Heard this far: a jar breaking, acid eating a lock, m.
pub const SMASH_HEARD_M: f32 = 12.0;
pub const ACID_HEARD_M: f32 = 18.0;
/// The world's people asleep are calmed this long at a time, s.
const CALM_S: f32 = 6.0;

// ---------------------------------------------------------------- records

/// One effect a brew gives.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EffectSpec {
    pub effect: String,
    /// How strong: a share (0.25 = a quarter more), damage a second, or 1.
    pub power: f32,
    /// How long, world seconds (or `hours`, game hours; neither: at once).
    pub secs: f32,
    pub hours: f32,
    /// How much one dose, cut or second in a cloud fills its bar (1: at once).
    pub build: f32,
}

impl Default for EffectSpec {
    fn default() -> Self {
        Self {
            effect: String::new(),
            power: 1.0,
            secs: 0.0,
            hours: 0.0,
            build: 1.0,
        }
    }
}

/// What a potion, salve, smoke, dust, coating, acid or draught does (`brews.json`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BrewDef {
    /// The item it is.
    pub id: String,
    /// drink | salve | draught (drunk, or slipped into a cup) | smoke | dust (thrown) | coating
    /// (on a blade) | acid (on a lock).
    pub form: String,
    pub effects: Vec<EffectSpec>,
    /// The catch, when the effects end.
    pub after: Vec<EffectSpec>,
    /// legal (empty) | licence | red (the Root Ledger's red pages).
    pub law: String,
    /// A coating's cuts.
    pub doses: u32,
    /// A cloud's reach, m, and how long it hangs, s (acid: how long it eats).
    pub radius_m: f32,
    pub cloud_s: f32,
    /// A draught takes hold this long after it is drunk, s.
    pub delay_s: f32,
}

impl BrewDef {
    /// Drunk or rubbed in by whoever uses it.
    pub fn drinkable(&self) -> bool {
        matches!(self.form.as_str(), "drink" | "salve" | "draught")
    }

    pub fn thrown(&self) -> bool {
        matches!(self.form.as_str(), "smoke" | "dust")
    }

    pub fn law_word(&self) -> &'static str {
        match self.law.as_str() {
            "licence" => "Licence",
            "red" => "Red pages",
            _ => "Legal",
        }
    }
}

/// Every effect: its id, its name, whether it harms, and what it does.
pub const EFFECTS: [(&str, &str, bool, &str); 44] = [
    ("strength", "Bull-strong", false, "Harder blows"),
    ("rage", "Raging", false, "More damage, less armour"),
    (
        "quicken",
        "Quickened",
        false,
        "Faster reflexes; danger seems slower",
    ),
    ("clarity", "Clear-headed", false, "Fewer fizzles"),
    (
        "steady",
        "Steady hands",
        false,
        "Locks, aim and spells steadier",
    ),
    (
        "blessed",
        "Blessed",
        false,
        "A beggar's blessing: a steadier hand",
    ),
    ("numb", "Numbed", false, "Wounds don't slow you"),
    (
        "unfeeling",
        "Stoneblood",
        false,
        "You don't know how hurt you are",
    ),
    ("warmth", "Warmed", false, "Cold can't reach you"),
    ("cool", "Cooled", false, "Heat can't reach you"),
    ("ward_fire", "Ash-warded", false, "Fire burns less"),
    ("ward_frost", "Frost-warded", false, "Frost bites less"),
    ("night_eyes", "Night eyes", false, "You see in the dark"),
    ("glow", "Glowing", false, "You give off a faint light"),
    ("gills", "Gilled", false, "You breathe water"),
    ("breath", "Clear lungs", false, "Smoke can't choke you"),
    (
        "still_heart",
        "Still heart",
        false,
        "You hold your breath longer",
    ),
    ("knit", "Knitting", false, "A bone knits, a joint moves"),
    ("sleep_well", "Drowsy", false, "Sleep heals faster"),
    (
        "visions",
        "Seeing visions",
        false,
        "Insight, and strange dreams",
    ),
    (
        "seem_dead",
        "Heart stopped",
        false,
        "You look dead to anyone but a necromancer",
    ),
    ("seem_ill", "Fever mask", false, "You look gravely ill"),
    (
        "seem_drunk",
        "Seeming drunk",
        false,
        "Drunk to anyone who looks",
    ),
    ("truthful", "Loose tongue", true, "Answers truthfully"),
    (
        "cleanse",
        "Cleansed",
        false,
        "Poison and fever leave the blood",
    ),
    ("unparalyse", "Antivenom", false, "Paralysis and venom end"),
    ("mend", "Mended", false, "The worst wound closes"),
    ("poisoned", "Poisoned", true, "Damage every second"),
    (
        "bane",
        "Burning silver",
        true,
        "Burns vampires and werebeasts",
    ),
    ("no_change", "Silvered", true, "The beast can't come out"),
    ("paralysed", "Paralysed", true, "Can't move"),
    ("slowed", "Slowed", true, "Moves and strikes slower"),
    (
        "weakened",
        "Weakened",
        true,
        "Weaker blows, short of breath",
    ),
    ("choking", "Choking", true, "Coughing and half blind"),
    ("sour", "Sneezing", true, "Sneezing; the scent is lost"),
    ("asleep", "Asleep", true, "Asleep until woken"),
    ("out_cold", "Out cold", true, "Senseless for hours"),
    (
        "sore_head",
        "Sore head",
        true,
        "A ringing head; hands unsteady",
    ),
    ("blackroot", "Blackroot", true, "Dying within a day"),
    ("slow_grey", "Slow grey", true, "A fever that looks natural"),
    ("shaking", "Shaking hands", true, "Aim sways, picks slip"),
    ("exhausted", "Exhausted", true, "No breath for running"),
    ("seeing_red", "Seeing red", true, "The rage won't stop"),
    ("smoke", "In smoke", true, "Smoke all round"),
];

/// An effect's name ("Poisoned"); its id when unknown.
pub fn effect_name(id: &str) -> &str {
    EFFECTS.iter().find(|e| e.0 == id).map_or(id, |e| e.1)
}

/// Whether an effect harms the one it is on.
pub fn harmful(id: &str) -> bool {
    EFFECTS.iter().any(|e| e.0 == id && e.2)
}

/// What an effect does, in a few words.
pub fn effect_words(id: &str) -> &'static str {
    EFFECTS.iter().find(|e| e.0 == id).map_or("", |e| e.3)
}

/// The effects done at once, that stay on nobody.
fn instant(id: &str) -> bool {
    matches!(id, "cleanse" | "unparalyse" | "mend" | "slow_grey")
}

/// What a cleanse takes out of the blood.
const POISONS: [&str; 8] = [
    "poisoned", "weakened", "slowed", "choking", "sour", "bane", "shaking", "truthful",
];

/// Cures a brew gives that the afflictions' records don't name.
const MORE_CURES: [(&str, &str); 1] = [("antivenom", "venom")];

// ---------------------------------------------------------------- effects on a body

/// One effect on a body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Effect {
    pub id: String,
    pub power: f32,
    /// World seconds left (an effect counted in seconds).
    pub left_s: f32,
    /// The game hour it ends (an effect counted in hours).
    pub until_h: Option<f64>,
    /// World seconds before it takes hold (a draught in a cup).
    pub wait_s: f32,
    /// Taken hold (its start was done).
    pub begun: bool,
    /// The game hour it was given.
    pub since_h: f64,
    /// The item it came from.
    pub brew: String,
    pub quality: Quality,
    /// A catch (it brings no catch of its own).
    pub catch: bool,
    /// Its number on this body.
    pub n: u32,
    /// Who gave it (not saved).
    #[serde(skip)]
    pub from: Option<Entity>,
}

impl Default for Effect {
    fn default() -> Self {
        Self {
            id: String::new(),
            power: 1.0,
            left_s: 0.0,
            until_h: None,
            wait_s: 0.0,
            begun: false,
            since_h: 0.0,
            brew: String::new(),
            quality: Quality::Common,
            catch: false,
            n: 0,
            from: None,
        }
    }
}

impl Effect {
    fn ended(&self, now_h: f64) -> bool {
        self.begun
            && match self.until_h {
                Some(u) => now_h >= u,
                None => self.left_s <= 0.0,
            }
    }

    /// Seconds left (game hours counted at the rules' clock for the HUD).
    pub fn left_text(&self, now_h: f64) -> String {
        match self.until_h {
            Some(u) => {
                let h = (u - now_h).max(0.0);
                if h >= 1.0 {
                    format!("{:.0} h", h.ceil())
                } else {
                    format!("{:.0} min", (h * 60.0).ceil())
                }
            }
            None => format!("{:.0} s", self.left_s.max(0.0).ceil()),
        }
    }
}

/// A coated weapon: the blade it is on, the coating and the cuts left.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Coat {
    pub weapon: String,
    pub brew: String,
    pub doses: u32,
    pub quality: Quality,
}

/// The timed effects on a body, the bars filling toward one, and the coating on its blade.
/// Saved.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Effects {
    pub on: Vec<Effect>,
    /// Bars toward an effect, 0..1.
    pub build: BTreeMap<String, f32>,
    /// Seconds before the bars start to empty.
    #[serde(default)]
    pub build_rest_s: f32,
    pub coat: Option<Coat>,
    pub next: u32,
    /// The time factor these effects wrote on the body (to give back only their own).
    #[serde(skip)]
    pub time_set: Option<f32>,
    /// Seconds toward the next poison tick, and the next calming of a sleeper.
    #[serde(skip)]
    pub tick_s: f32,
    #[serde(skip)]
    pub calm_s: f32,
}

impl Effects {
    /// The strongest power of `id` taken hold, 0 when it is not on.
    pub fn power(&self, id: &str) -> f32 {
        self.on
            .iter()
            .filter(|e| e.begun && e.id == id)
            .map(|e| e.power)
            .fold(0.0, f32::max)
    }

    pub fn has(&self, id: &str) -> bool {
        self.on.iter().any(|e| e.begun && e.id == id)
    }

    /// Wound penalties don't count (numbing brews, stoneblood).
    pub fn numb(&self) -> bool {
        self.has("numb")
    }

    /// How steady hands are on a pick: 1 as they are, more steadied, less shaking.
    pub fn steadiness(&self) -> f32 {
        (1.0 + self.power("steady") + self.power("blessed"))
            * (1.0 - 0.5 * self.power("shaking").min(1.0))
            * (1.0 - 0.3 * self.power("sore_head").min(1.0))
    }

    /// Stamina's return, times.
    pub fn stamina_regen(&self) -> f32 {
        (1.0 - self.power("weakened").min(0.9))
            * if self.has("choking") { 0.3 } else { 1.0 }
            * (1.0 - self.power("exhausted").min(0.9))
    }

    /// What the effects do to the numbers that come of what is worn.
    pub fn apply(&self, s: &mut CharacterStats) {
        let hit = (1.0 + self.power("strength"))
            * (1.0 + self.power("rage"))
            * (1.0 + self.power("seeing_red"))
            * (1.0 - self.power("weakened").min(0.9));
        s.melee_damage *= hit;
        s.damage_mult *= hit;
        if self.has("rage") || self.has("seeing_red") {
            for a in &mut s.armour {
                *a *= 0.7;
            }
            s.armour_poise *= 0.7;
        }
        s.swing_speed *= (1.0 + self.power("quicken")) * (1.0 - self.power("slowed").min(0.9));
        s.fizzle = (s.fizzle - self.power("clarity") - 0.5 * self.power("steady")
            + 0.25 * self.power("shaking")
            + 0.2 * self.power("sore_head")
            + if self.has("choking") { 0.3 } else { 0.0 })
        .max(0.0);
        s.resist_fire = (s.resist_fire + self.power("ward_fire")).min(0.9);
        s.resist_frost = (s.resist_frost + self.power("ward_frost")).min(0.9);
    }

    fn take_n(&mut self) -> u32 {
        self.next = self.next.wrapping_add(1);
        self.next
    }

    /// Nothing on, nothing building, nothing on the blade.
    pub fn empty(&self) -> bool {
        self.on.is_empty() && self.build.is_empty() && self.coat.is_none()
    }
}

/// `who` has effect `id` on now.
pub fn has(world: &World, who: Entity, id: &str) -> bool {
    world.get::<Effects>(who).is_some_and(|f| f.has(id))
}

/// How steady `who`'s hands are for a pick (1 as they are).
pub fn steadiness(world: &World, who: Entity) -> f32 {
    world.get::<Effects>(who).map_or(1.0, Effects::steadiness)
}

/// Something about potions for the game to show: `what` is "drank", "took_hold", "wore_off",
/// "catch", "coated", "coat_spent", "slipped", "seen" (a slip seen), "threw", "acid",
/// "lock_eaten", "woke", "building" or "died" (Blackroot); `effect` the effect (when one),
/// `item` the brew.
#[derive(Message, Debug, Clone, PartialEq)]
pub struct PotionMoment {
    pub who: Entity,
    pub what: String,
    pub effect: String,
    pub item: String,
    pub from: Option<Entity>,
    pub at: DVec3,
}

/// A cloud of smoke or dust where a jar broke.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Cloud {
    pub brew: String,
    pub quality: Quality,
    pub radius_m: f32,
    pub left_s: f32,
    /// How long it hangs in all (for the look's fade).
    pub total_s: f32,
    pub from: Option<Entity>,
}

/// Acid eating a lock.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Acid {
    pub lock: Entity,
    pub left_s: f32,
    pub from: Option<Entity>,
}

/// The messages the effects keep reading.
#[derive(Resource, Default)]
struct Seen {
    hits: MessageCursor<DamageEvent>,
    skips: MessageCursor<TimeSkipped>,
}

// ---------------------------------------------------------------- helpers

fn at_of(world: &World, e: Entity) -> DVec3 {
    world
        .get::<Transform>(e)
        .map_or(DVec3::ZERO, |t| t.translation)
}

fn moment(
    world: &mut World,
    who: Entity,
    what: &str,
    effect: &str,
    item: &str,
    from: Option<Entity>,
) {
    let at = at_of(world, who);
    world.write_message(PotionMoment {
        who,
        what: what.into(),
        effect: effect.into(),
        item: item.into(),
        from,
        at,
    });
}

fn story(world: &mut World, kind: &str, actor: Entity, target: Option<Entity>, item: &str) {
    world.write_message(StoryEvent {
        kind: kind.into(),
        actor: Some(actor),
        target,
        item: item.into(),
        ..Default::default()
    });
}

fn is_player(world: &World, e: Entity) -> bool {
    world.get::<Interactor>(e).is_some()
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map_or("someone".to_string(), |n| n.as_str().to_string())
}

/// The brew record of an item.
pub fn brew_def(world: &World, item: &str) -> Option<BrewDef> {
    world.resource::<RpgRecords>().brews.get(item).cloned()
}

/// A vampire or a werebeast (afflicted, or a foe of the family): silver and bane burn it.
pub fn burns_in_silver(world: &World, e: Entity) -> bool {
    if let Some(a) = world.get::<crate::afflictions::Afflicted>(e)
        && (a.showing("vampirism").is_some() || a.showing("lycanthropy").is_some())
    {
        return true;
    }
    world
        .get::<crate::foes::FoeLevel>(e)
        .and_then(|f| world.resource::<RpgRecords>().foes.get(&f.kind))
        .is_some_and(|d| matches!(d.family.as_str(), "vampire" | "werebeast"))
}

/// Bodies near `at` that could see (anyone with vitals, not foes; not `but`; not asleep).
fn eyes_near(world: &mut World, at: DVec3, reach: f64, but: &[Entity]) -> Vec<Entity> {
    let near: Vec<Entity> = world
        .query_filtered::<(Entity, &Transform), (With<Vitals>, Without<crate::foes::FoeLevel>)>()
        .iter(world)
        .filter(|(o, t)| !but.contains(o) && t.translation.distance(at) <= reach)
        .map(|(o, _)| o)
        .collect();
    near.into_iter()
        .filter(|e| {
            !crate::takedowns::senseless(world, *e)
                && !world.get::<Vitals>(*e).is_some_and(|v| v.down)
        })
        .collect()
}

/// `who` was seen doing harm to `to` (an assault, to reputation), by `to` (when awake) and
/// everyone awake near.
fn seen_harming(world: &mut World, who: Entity, to: Option<Entity>, at: DVec3) -> usize {
    let mut but = vec![who];
    let mut saw = Vec::new();
    if let Some(t) = to {
        but.push(t);
        if !crate::takedowns::senseless(world, t) {
            saw.push(t);
        }
    }
    saw.extend(eyes_near(world, at, WITNESS_M, &but));
    for w in &saw {
        world.write_message(StoryEvent {
            kind: "witnessed".into(),
            actor: Some(who),
            target: Some(*w),
            item: "assault".into(),
            amount: 1.0,
            ..Default::default()
        });
    }
    saw.len()
}

// ---------------------------------------------------------------- giving effects

/// Gives `target` what `brew` does, from `from`, after `wait_s`: effects that build up fill
/// their bar by one dose; the rest take hold. Returns the effects that took hold (or will).
pub fn give(
    world: &mut World,
    target: Entity,
    brew: &BrewDef,
    quality: Quality,
    from: Option<Entity>,
    wait_s: f32,
) -> Vec<String> {
    let mut took = Vec::new();
    for spec in &brew.effects {
        if dose(
            world, target, spec, &brew.id, quality, from, wait_s, spec.build,
        ) {
            took.push(spec.effect.clone());
        }
    }
    begin_due(world, target);
    took
}

/// One dose of `spec` (filling its bar by `fill`); true when it took hold (or will).
#[allow(clippy::too_many_arguments)]
fn dose(
    world: &mut World,
    target: Entity,
    spec: &EffectSpec,
    brew: &str,
    quality: Quality,
    from: Option<Entity>,
    wait_s: f32,
    fill: f32,
) -> bool {
    // Bane only burns what silver burns.
    if matches!(spec.effect.as_str(), "bane" | "no_change") && !burns_in_silver(world, target) {
        return false;
    }
    // Clear lungs keep smoke out.
    if matches!(spec.effect.as_str(), "choking" | "asleep")
        && fill < 1.0
        && has(world, target, "breath")
    {
        return false;
    }
    let mut fx = world.get::<Effects>(target).cloned().unwrap_or_default();
    if fill < 1.0 {
        let bar = fx.build.entry(spec.effect.clone()).or_default();
        *bar += fill;
        fx.build_rest_s = BUILD_HOLDS_S;
        if *bar < 1.0 {
            world.entity_mut(target).insert(fx);
            return false;
        }
        fx.build.remove(&spec.effect);
    }
    let now = game_hours(world);
    let k = quality.potency();
    // A fresh dose renews the effect (it doesn't stack).
    fx.on.retain(|e| e.id != spec.effect || e.catch);
    let n = fx.take_n();
    fx.on.push(Effect {
        id: spec.effect.clone(),
        power: spec.power * if spec.effect == "asleep" { 1.0 } else { k },
        left_s: spec.secs,
        until_h: (spec.hours > 0.0)
            .then(|| now + f64::from(spec.hours) + f64::from(wait_s) / 3600.0),
        wait_s: wait_s.max(0.0),
        begun: false,
        since_h: now,
        brew: brew.into(),
        quality,
        catch: false,
        n,
        from,
    });
    world.entity_mut(target).insert(fx);
    true
}

/// Starts every effect on `e` that is due: what happens at once, the story and the word.
fn begin_due(world: &mut World, e: Entity) {
    loop {
        let Some(eff) = world
            .get::<Effects>(e)
            .and_then(|f| f.on.iter().find(|x| !x.begun && x.wait_s <= 0.0).cloned())
        else {
            return;
        };
        if let Some(mut f) = world.get_mut::<Effects>(e)
            && let Some(x) = f.on.iter_mut().find(|x| x.n == eff.n)
        {
            x.begun = true;
        }
        begin(world, e, &eff);
        if instant(&eff.id)
            && let Some(mut f) = world.get_mut::<Effects>(e)
        {
            f.on.retain(|x| x.n != eff.n);
        }
    }
}

/// What happens as `eff` takes hold on `e`.
fn begin(world: &mut World, e: Entity, eff: &Effect) {
    let player = is_player(world, e);
    match eff.id.as_str() {
        "cleanse" => cleanse(world, e, eff),
        "unparalyse" => {
            if let Some(mut f) = world.get_mut::<Effects>(e) {
                f.on.retain(|x| x.id != "paralysed");
                f.build.remove("paralysed");
            }
        }
        "mend" => {
            crate::wounds::close_worst(world, e);
        }
        "knit" => {
            if let Some(mut inj) = world.get_mut::<BodyInjuries>(e) {
                for z in inj.zones.iter_mut() {
                    z.joint_locked = false;
                }
            }
        }
        "slow_grey" => {
            crate::afflictions::catch(world, e, "grey_fever", false);
        }
        "exhausted" => {
            if let Some(mut v) = world.get_mut::<Vitals>(e) {
                v.stamina = 0.0;
            }
        }
        "seeing_red" => {
            // The berserk's catch: a strong will shakes it off.
            let presence = world.get::<Attributes>(e).map_or(4, |a| a.presence);
            let seed = world
                .get_resource::<Time>()
                .map_or(0, |t| t.elapsed_secs_f64().to_bits());
            let roll = Rng::new(seed ^ e.to_bits() ^ u64::from(eff.n)).f32();
            if roll < presence as f32 / 10.0 {
                if let Some(mut f) = world.get_mut::<Effects>(e) {
                    f.on.retain(|x| x.n != eff.n);
                }
                moment(world, e, "shook_off", &eff.id, &eff.brew, eff.from);
                return;
            }
            if !player {
                world.write_message(MindEffect {
                    target: e,
                    kind: MindKind::Frenzy,
                    secs: eff.left_s,
                    source: None,
                });
            }
        }
        "asleep" => {
            // You drank it yourself: a sleep the clock passes, where the game allows one.
            if player && eff.until_h.is_some() && eff.from.is_none_or(|f| f == e) {
                let hours = eff
                    .until_h
                    .map_or(4.0, |u| (u - game_hours(world)).max(1.0))
                    .round();
                let slept = engine_core::registry::call_api(
                    world,
                    "rpg.rest",
                    json!({"who": e.to_bits(), "hours": hours, "ground": true}),
                )
                .is_ok_and(|v| v.get("ok").and_then(Value::as_bool) != Some(false));
                if slept && let Some(mut f) = world.get_mut::<Effects>(e) {
                    f.on.retain(|x| x.n != eff.n);
                }
            }
            if !player {
                world.write_message(MindEffect {
                    target: e,
                    kind: MindKind::Sleep,
                    secs: CALM_S,
                    source: eff.from,
                });
            }
            story(
                world,
                "fell_asleep",
                e,
                eff.from,
                &format!("item.{}", eff.brew),
            );
        }
        // Out cold (a takedown): senseless (NPC AI's sleep: deaf and blind below a shout), and
        // no longer merely asleep.
        "out_cold" if !player => {
            if let Some(mut f) = world.get_mut::<Effects>(e) {
                f.on.retain(|x| x.id != "asleep");
            }
            world.write_message(MindEffect {
                target: e,
                kind: MindKind::Sleep,
                secs: CALM_S,
                source: eff.from,
            });
        }
        // People flee the smoke; a dog loses the scent and its temper.
        "choking" | "sour" if !player => {
            let kind = if eff.id == "choking" {
                MindKind::Fear
            } else {
                MindKind::Calm
            };
            world.write_message(MindEffect {
                target: e,
                kind,
                secs: eff.left_s.max(4.0),
                source: eff.from,
            });
        }
        _ => {}
    }
    if harmful(&eff.id)
        && let Some(f) = eff.from.filter(|f| *f != e)
    {
        story(world, "poisoned", f, Some(e), &format!("effect.{}", eff.id));
    }
    let what = if eff.catch { "catch" } else { "took_hold" };
    moment(world, e, what, &eff.id, &eff.brew, eff.from);
    bump(world);
}

/// A cleanse: poisons out of the blood; Blackroot only for a Masterwork clean-blood tonic in
/// its first hour.
fn cleanse(world: &mut World, e: Entity, eff: &Effect) {
    let now = game_hours(world);
    let saves_blackroot = eff.brew == "clean_blood_tonic" && eff.quality == Quality::Masterwork;
    if let Some(mut f) = world.get_mut::<Effects>(e) {
        f.on.retain(|x| {
            if x.id == "blackroot" {
                return !(saves_blackroot && now - x.since_h <= BLACKROOT_SAVE_H);
            }
            !POISONS.contains(&x.id.as_str()) || x.n == eff.n
        });
        f.build.retain(|id, _| !POISONS.contains(&id.as_str()));
    }
}

/// `who` drank (or rubbed in) one `item` of `quality`: its effects, and the afflictions it
/// cures. The item is already taken from the bag.
pub fn drank(world: &mut World, who: Entity, b: &BrewDef, quality: Quality) -> Value {
    let item = b.id.clone();
    let mut cures: Vec<String> = world
        .resource::<RpgRecords>()
        .afflictions
        .values()
        .filter(|d| d.cures.contains(&item))
        .map(|d| d.id.clone())
        .collect();
    cures.extend(
        MORE_CURES
            .iter()
            .filter(|(i, _)| *i == item)
            .map(|(_, a)| a.to_string()),
    );
    let mut cured = Vec::new();
    for id in cures {
        if crate::afflictions::cure(world, who, &id, &item) {
            cured.push(id);
        }
    }
    let wait = if b.form == "draught" { b.delay_s } else { 0.0 };
    let took = give(world, who, b, quality, None, wait);
    story(world, "drank", who, None, &format!("item.{item}"));
    moment(world, who, "drank", "", &item, None);
    json!({"effects": took, "cured": cured, "takes_s": wait})
}

/// Gives `who` one effect as a story does (a scene's drugged cup, a trap's needle).
pub fn affect(
    world: &mut World,
    who: Entity,
    spec: EffectSpec,
    from: Option<Entity>,
    wait_s: f32,
) -> bool {
    let b = BrewDef {
        id: format!("story.{}", spec.effect),
        form: "drink".into(),
        effects: vec![spec],
        ..Default::default()
    };
    !give(world, who, &b, Quality::Common, from, wait_s).is_empty()
}

/// Takes every effect `id` off `who` (a cure a story gives); how many.
pub fn end(world: &mut World, who: Entity, id: &str) -> usize {
    let Some(mut f) = world.get_mut::<Effects>(who) else {
        return 0;
    };
    let n = f.on.len();
    f.on.retain(|x| x.id != id);
    f.build.remove(id);
    n - f.on.len()
}

/// Brings `who` round from effect `id` (asleep, out cold: shaken awake): it ends on the next
/// tick as if its time were up, with what that says (`woke`, `came_to`). Whether it was on.
pub fn rouse(world: &mut World, who: Entity, id: &str) -> bool {
    let now = game_hours(world);
    let Some(mut f) = world.get_mut::<Effects>(who) else {
        return false;
    };
    let mut any = false;
    for x in f.on.iter_mut().filter(|x| x.id == id && x.begun) {
        x.left_s = 0.0;
        if x.until_h.is_some() {
            x.until_h = Some(now);
        }
        any = true;
    }
    any
}

// ---------------------------------------------------------------- using them

/// Takes the best made `item` from `who`'s bag: its quality.
fn take(world: &mut World, who: Entity, item: &str) -> Result<Quality, String> {
    let name = world
        .resource::<RpgRecords>()
        .items
        .get(item)
        .map_or(item.to_string(), |d| d.name.clone());
    let mut bag = world
        .get_mut::<Belongings>(who)
        .ok_or_else(|| "carries nothing".to_string())?;
    bag.take_best(item).ok_or(format!("no {name} carried"))
}

/// The main hand's item: its id, class and name.
fn in_hand(world: &World, who: Entity) -> Option<(String, ItemClass, String)> {
    let records = world.resource::<RpgRecords>();
    let bag = world.get::<Belongings>(who)?;
    let (_, s) = bag.worn_in(records, Slot::MainHand)?;
    let def = records.items.get(&s.item)?;
    Some((s.item.clone(), def.class, def.name.clone()))
}

/// Hands that can carry a coating: blades, points, axes, arrows.
fn takes_coating(class: ItemClass) -> bool {
    !matches!(
        class,
        ItemClass::None
            | ItemClass::Shield
            | ItemClass::SpellFocus
            | ItemClass::Torch
            | ItemClass::Firearm
    )
}

/// Coats the weapon in `who`'s main hand with `item`: its cuts carry it (`doses`, one more
/// for each step of quality).
pub fn coat(world: &mut World, who: Entity, item: &str) -> Result<Value, String> {
    let Some(b) = brew_def(world, item).filter(|b| b.form == "coating") else {
        return Ok(fail("That doesn't go on a blade."));
    };
    let Some((weapon, class, name)) = in_hand(world, who) else {
        return Ok(fail("Nothing in your hand to coat."));
    };
    if !takes_coating(class) {
        return Ok(fail(format!("A coating won't hold on {name}.")));
    }
    let quality = match take(world, who, item) {
        Ok(q) => q,
        Err(why) => return Ok(fail(why)),
    };
    let doses = b.doses.max(1) + quality as u32;
    let mut fx = world.get::<Effects>(who).cloned().unwrap_or_default();
    fx.coat = Some(Coat {
        weapon: weapon.clone(),
        brew: item.into(),
        doses,
        quality,
    });
    world.entity_mut(who).insert(fx);
    story(world, "coated", who, None, &format!("item.{item}"));
    moment(world, who, "coated", "", item, None);
    bump(world);
    Ok(json!({"ok": true, "weapon": weapon, "coating": item, "doses": doses}))
}

/// Slips a draught (or any drink) into `target`'s cup. Thief's hands: the chance is a lift's
/// (Pickpocket, how alert they are, behind them, the light). Unseen, it takes hold after its
/// delay; seen, the cup is knocked away and it is an assault.
pub fn slip(
    world: &mut World,
    who: Entity,
    target: Entity,
    item: &str,
    args: &Value,
) -> Result<Value, String> {
    let Some(b) = brew_def(world, item).filter(BrewDef::drinkable) else {
        return Ok(fail("That doesn't go in a cup."));
    };
    if target == who {
        return Ok(fail("Drink it, then."));
    }
    if at_of(world, who).distance(at_of(world, target)) > SLIP_M {
        return Ok(fail("Too far from their cup."));
    }
    if world.get::<Vitals>(target).is_none() {
        return Ok(fail("No one drinks from that."));
    }
    if world
        .get::<Belongings>(who)
        .is_none_or(|bag| bag.count(item) == 0)
    {
        return Ok(fail("You carry none of that."));
    }
    let f = |k: &str, d: f32| args.get(k).and_then(Value::as_f64).map_or(d, |v| v as f32);
    let mut t = crate::thievery::pocket_try(
        world.resource::<RpgRecords>(),
        world.get::<Skills>(who),
        item,
    );
    t.aware = f("aware", 0.0);
    t.behind = args.get("behind").and_then(Value::as_bool).unwrap_or(true);
    t.light = f("light", 0.5);
    t.asleep = has(world, target, "asleep");
    let chance = crate::thievery::pocket_chance(&t);
    let roll = args.get("roll").and_then(Value::as_f64).map_or_else(
        || {
            let seed = world
                .get_resource::<Time>()
                .map_or(0, |t| t.elapsed_secs_f64().to_bits());
            Rng::new(seed ^ who.to_bits() ^ target.to_bits().rotate_left(7)).f32()
        },
        |r| r as f32,
    );
    let quality = take(world, who, item)?;
    let name = name_of(world, target);
    if roll >= chance {
        let at = at_of(world, target);
        let seen = seen_harming(world, who, Some(target), at);
        story(
            world,
            "slip_seen",
            who,
            Some(target),
            &format!("item.{item}"),
        );
        moment(world, target, "seen", "", item, Some(who));
        bump(world);
        return Ok(
            json!({"ok": true, "slipped": false, "seen": true, "seen_by": seen, "chance": chance, "name": name}),
        );
    }
    let wait = b.delay_s.max(1.0);
    let took = give(world, target, &b, quality, Some(who), wait);
    story(world, "slipped", who, Some(target), &format!("item.{item}"));
    moment(world, target, "slipped", "", item, Some(who));
    world.write_message(crate::SkillUse::new(who, "pickpocket", 6.0).on(format!("slip:{name}")));
    bump(world);
    Ok(
        json!({"ok": true, "slipped": true, "seen": false, "chance": chance, "takes_s": wait,
              "effects": took, "name": name}),
    )
}

/// Throws a smoke or a dust from `who`: where `at` says, at `target`, or a few metres ahead.
/// A cloud hangs there; the jar breaking is heard.
pub fn throw(
    world: &mut World,
    who: Entity,
    item: &str,
    at: Option<DVec3>,
) -> Result<Value, String> {
    let Some(b) = brew_def(world, item).filter(BrewDef::thrown) else {
        return Ok(fail("That isn't thrown."));
    };
    let from = world.get::<Transform>(who).copied().unwrap_or_default();
    let ahead =
        from.translation + (from.rotation * Vec3::new(0.0, 0.0, -THROW_M as f32)).as_dvec3();
    let mut spot = at.unwrap_or(ahead);
    let d = spot - from.translation;
    if d.length() > THROW_MAX_M {
        spot = from.translation + d.normalize() * THROW_MAX_M;
    }
    let quality = match take(world, who, item) {
        Ok(q) => q,
        Err(why) => return Ok(fail(why)),
    };
    let cloud = cloud_at(world, &b, quality, spot, Some(who));
    world.write_message(NoiseEvent {
        position: spot,
        radius: SMASH_HEARD_M,
        source: Some(who),
    });
    story(world, "threw", who, None, &format!("item.{item}"));
    moment(world, who, "threw", "", item, None);
    bump(world);
    Ok(
        json!({"ok": true, "cloud": cloud.to_bits(), "at": [spot.x, spot.y, spot.z],
              "radius_m": b.radius_m, "secs": b.cloud_s}),
    )
}

/// A smoke or dust of brew `b` bursting at `spot` (a thrown flask, a smoke mine): the cloud.
pub fn cloud_at(
    world: &mut World,
    b: &BrewDef,
    quality: Quality,
    spot: DVec3,
    from: Option<Entity>,
) -> Entity {
    let k = quality.potency();
    let cloud = world
        .spawn((
            Name::new(format!("{} cloud", b.id.replace('_', " "))),
            Transform::from_translation(spot),
            Cloud {
                brew: b.id.clone(),
                quality,
                radius_m: b.radius_m.max(1.0) * k.sqrt(),
                left_s: b.cloud_s.max(1.0),
                total_s: b.cloud_s.max(1.0),
                from,
            },
        ))
        .id();
    bump(world);
    cloud
}

/// Pours lock acid on `lock` (or the nearest locked lock within reach): it opens in a minute,
/// loudly and smokily.
pub fn acid(
    world: &mut World,
    who: Entity,
    item: &str,
    lock: Option<Entity>,
) -> Result<Value, String> {
    let Some(b) = brew_def(world, item).filter(|b| b.form == "acid") else {
        return Ok(fail("That doesn't eat locks."));
    };
    let here = at_of(world, who);
    let lock = match lock {
        Some(l) => Some(l),
        None => {
            let mut q = world.query::<(Entity, &Transform)>();
            let near: Vec<(Entity, f64)> = q
                .iter(world)
                .map(|(e, t)| (e, t.translation.distance(here)))
                .filter(|(_, d)| *d <= ACID_M)
                .collect();
            near.into_iter()
                .filter(|(e, _)| crate::thievery::is_locked(world, *e))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(e, _)| e)
        }
    };
    let Some(lock) = lock.filter(|l| crate::thievery::is_locked(world, *l)) else {
        return Ok(fail("No lock near to pour it on."));
    };
    if let Err(why) = take(world, who, item) {
        return Ok(fail(why));
    }
    let at = at_of(world, lock);
    let secs = b.cloud_s.max(1.0);
    world.spawn((
        Name::new("Lock acid"),
        Transform::from_translation(at),
        Acid {
            lock,
            left_s: secs,
            from: Some(who),
        },
    ));
    world.write_message(NoiseEvent {
        position: at,
        radius: ACID_HEARD_M,
        source: Some(who),
    });
    story(world, "acid", who, Some(lock), &format!("item.{item}"));
    moment(world, who, "acid", "", item, None);
    bump(world);
    Ok(json!({"ok": true, "lock": lock.to_bits(), "secs": secs}))
}

/// What `rpg.use_item` does with a brew that isn't drunk: throws a smoke, coats the blade,
/// pours acid on the nearest lock. `None` for one that is drunk.
pub fn use_brew(world: &mut World, who: Entity, item: &str) -> Option<Result<Value, String>> {
    let b = brew_def(world, item)?;
    match b.form.as_str() {
        "smoke" | "dust" => Some(throw(world, who, item, None)),
        "coating" => Some(coat(world, who, item)),
        "acid" => Some(acid(world, who, item, None)),
        _ => None,
    }
}

// ---------------------------------------------------------------- every frame

/// Whether anything is on, hanging or eating (the work below is queued only then).
pub fn busy(
    bodies: Query<(), With<Effects>>,
    clouds: Query<(), With<Cloud>>,
    acids: Query<(), With<Acid>>,
) -> bool {
    !bodies.is_empty() || !clouds.is_empty() || !acids.is_empty()
}

/// Effects count down, poisons bite, sleepers stay down and wake when struck, coated cuts
/// carry their coating, clouds fill bars, acid eats locks, and the catch follows a tonic.
pub fn tick(world: &mut World) {
    let mut seen = world.remove_resource::<Seen>().unwrap_or_default();
    let hits: Vec<DamageEvent> = world
        .get_resource::<Messages<DamageEvent>>()
        .map(|m| seen.hits.read(m).cloned().collect())
        .unwrap_or_default();
    let skipped: f64 = world
        .get_resource::<Messages<TimeSkipped>>()
        .map(|m| seen.skips.read(m).map(|s| s.hours.max(0.0)).sum())
        .unwrap_or(0.0);
    world.insert_resource(seen);
    let dt = world.get_resource::<Time>().map_or(0.0, |t| t.delta_secs());
    // A quickened body counts its own seconds at the speed it lives them.
    let own_dt = world.get_resource::<Time>().map_or(0.0, |t| {
        t.delta_for(Some(&LocalTimeScale::unaffected_by_dilation(1.0)))
    });
    strike(world, &hits);
    wake(world, &hits);
    clouds(world, dt);
    acids(world, dt);
    let now = game_hours(world);
    let bodies: Vec<Entity> = world
        .query_filtered::<Entity, With<Effects>>()
        .iter(world)
        .collect();
    for e in bodies {
        body(world, e, dt, own_dt, skipped, now);
    }
}

/// One body's effects for a frame.
fn body(world: &mut World, e: Entity, dt: f32, own_dt: f32, skipped: f64, now: f64) {
    let Some(mut fx) = world.get::<Effects>(e).cloned() else {
        return;
    };
    let dt = if fx.has("quicken") { own_dt } else { dt };
    let before = fx.clone();
    let player = is_player(world, e);
    // Waits and seconds run on; a jump of the clock ends what is counted in seconds.
    for x in &mut fx.on {
        if !x.begun {
            x.wait_s = if skipped > 0.0 { 0.0 } else { x.wait_s - dt };
        } else if x.until_h.is_none() {
            x.left_s = if skipped > 0.0 { 0.0 } else { x.left_s - dt };
        }
    }
    if fx.build_rest_s > 0.0 {
        fx.build_rest_s -= dt;
    } else {
        for bar in fx.build.values_mut() {
            *bar -= BUILD_FADES * dt;
        }
    }
    fx.build.retain(|_, b| *b > 0.0);
    // Poison bites once a second.
    let mut dmg = 0.0;
    let mut by = None;
    let bites = fx.has("poisoned") || fx.has("bane");
    fx.tick_s = if bites { fx.tick_s + dt } else { 0.0 };
    if fx.tick_s >= 1.0 {
        let ticks = fx.tick_s.floor();
        fx.tick_s -= ticks;
        let weak = world
            .get::<Attributes>(e)
            .is_some_and(|a| a.endurance < WEAK_ENDURANCE);
        let poison = fx.power("poisoned") * if weak { 1.5 } else { 1.0 };
        let bane = fx.power("bane");
        dmg = (poison + bane) * ticks;
        by = fx
            .on
            .iter()
            .find(|x| x.begun && matches!(x.id.as_str(), "poisoned" | "bane"))
            .and_then(|x| x.from);
    }
    // Sleepers (and the senseless) among the world's people stay asleep (NPC AI's sleep, sent
    // again while it lasts).
    if !player && (fx.has("asleep") || fx.has("out_cold")) {
        fx.calm_s -= dt;
        if fx.calm_s <= 0.0 {
            fx.calm_s = CALM_S * 0.6;
            world.write_message(MindEffect {
                target: e,
                kind: MindKind::Sleep,
                secs: CALM_S,
                source: None,
            });
        }
    }
    // Blackroot's day is up.
    let dying = fx
        .on
        .iter()
        .find(|x| x.id == "blackroot" && x.ended(now))
        .map(|x| (x.from, x.brew.clone()));
    // What ended, and the catch it brings.
    let ended: Vec<Effect> = fx.on.iter().filter(|x| x.ended(now)).cloned().collect();
    fx.on.retain(|x| !x.ended(now));
    let mut catches = Vec::new();
    for x in &ended {
        if x.catch || fx.on.iter().any(|o| o.brew == x.brew && !o.catch) {
            continue;
        }
        if catches
            .iter()
            .any(|(b, _): &(String, Quality)| *b == x.brew)
        {
            continue;
        }
        catches.push((x.brew.clone(), x.quality));
    }
    for (brew, quality) in &catches {
        let Some(b) = brew_def(world, brew).or_else(|| crate::takedowns::brew(brew)) else {
            continue;
        };
        for spec in &b.after {
            let n = fx.take_n();
            fx.on.retain(|o| o.id != spec.effect);
            fx.on.push(Effect {
                id: spec.effect.clone(),
                power: spec.power * quality.potency(),
                left_s: spec.secs,
                until_h: (spec.hours > 0.0).then(|| now + f64::from(spec.hours)),
                since_h: now,
                brew: brew.clone(),
                quality: *quality,
                catch: true,
                n,
                ..Default::default()
            });
        }
    }
    time_of(world, e, &mut fx);
    if player {
        quickening(world, fx.has("quicken"));
    }
    if fx != before {
        if fx.empty() {
            world.entity_mut(e).remove::<Effects>();
        } else {
            world.entity_mut(e).insert(fx);
        }
    }
    for x in &ended {
        if x.id != "blackroot" && !instant(&x.id) {
            moment(world, e, "wore_off", &x.id, &x.brew, x.from);
        }
        if x.id == "asleep" {
            story(world, "woke", e, None, "");
        }
        if x.id == "out_cold" {
            story(world, "came_to", e, None, &x.brew);
        }
    }
    if dmg > 0.0 && !world.get::<Vitals>(e).is_some_and(|v| v.down) {
        world.write_message(DamageEvent {
            target: e,
            amount: dmg,
            kind: DamageKind::Bleed,
            point: DVec3::ZERO,
            impulse: Vec3::ZERO,
            source: by,
        });
    }
    if let Some((from, brew)) = dying {
        let lethal = world
            .get::<Vitals>(e)
            .map_or(1000.0, |v| v.health + v.max_health);
        world.write_message(DamageEvent {
            target: e,
            amount: lethal,
            kind: DamageKind::Bleed,
            point: DVec3::ZERO,
            impulse: Vec3::ZERO,
            source: from,
        });
        story(world, "blackroot_death", e, from, &format!("item.{brew}"));
        moment(world, e, "died", "blackroot", &brew, from);
    }
    if !catches.is_empty() || fx_due(world, e) {
        begin_due(world, e);
    }
    if !ended.is_empty() {
        bump(world);
    }
}

fn fx_due(world: &World, e: Entity) -> bool {
    world
        .get::<Effects>(e)
        .is_some_and(|f| f.on.iter().any(|x| !x.begun && x.wait_s <= 0.0))
}

/// Paralysed nearly stops a body's time, slowed takes a fifth off; only the factor these
/// effects wrote is given back.
fn time_of(world: &mut World, e: Entity, fx: &mut Effects) {
    let want = if fx.has("paralysed") {
        Some(PARALYSED_TIME)
    } else if fx.has("slowed") {
        Some((1.0 - fx.power("slowed")).clamp(0.2, 1.0))
    } else {
        None
    };
    let cur = world.get::<LocalTimeScale>(e).map(|t| t.factor);
    let ours = |f: f32| fx.time_set.is_some_and(|s| (f - s).abs() < 1e-4);
    match want {
        Some(w) => {
            // Another's slowing (a spell's freeze) wins until it lets go.
            if cur.is_none_or(|f| (f - 1.0).abs() < 1e-4 || ours(f)) {
                if cur.is_none_or(|f| (f - w).abs() > 1e-4) {
                    let t = world.get::<LocalTimeScale>(e).copied().unwrap_or_default();
                    world
                        .entity_mut(e)
                        .insert(LocalTimeScale { factor: w, ..t });
                }
                fx.time_set = Some(w);
            }
        }
        None => {
            if cur.is_some_and(ours)
                && let Some(mut t) = world.get_mut::<LocalTimeScale>(e)
            {
                t.factor = 1.0;
            }
            fx.time_set = None;
        }
    }
}

/// The player quickened: the world runs a fifth slower round them.
fn quickening(world: &mut World, on: bool) {
    let Some(mut d) = world.get_resource_mut::<TimeDilation>() else {
        return;
    };
    let active = d.is_active(QUICKEN_KEY);
    if on && !active {
        d.hold(QUICKEN_KEY, QUICK_WORLD, 0.4);
    } else if !on && active {
        d.release(QUICKEN_KEY);
    }
}

/// A coated weapon's cut carries a dose to what it cut.
fn strike(world: &mut World, hits: &[DamageEvent]) {
    if hits.is_empty() {
        return;
    }
    for hit in hits {
        if hit.amount <= 0.0 || !matches!(hit.kind, DamageKind::Slash | DamageKind::Pierce) {
            continue;
        }
        let Some(src) = hit.source.filter(|s| *s != hit.target) else {
            continue;
        };
        let Some(c) = world.get::<Effects>(src).and_then(|f| f.coat.clone()) else {
            continue;
        };
        if in_hand(world, src).is_none_or(|(w, _, _)| w != c.weapon) {
            continue;
        }
        let Some(b) = brew_def(world, &c.brew) else {
            continue;
        };
        let left = c.doses.saturating_sub(1);
        if let Some(mut f) = world.get_mut::<Effects>(src) {
            f.coat = (left > 0).then(|| Coat {
                doses: left,
                ..c.clone()
            });
        }
        if world.get::<Vitals>(hit.target).is_some() {
            give(world, hit.target, &b, c.quality, Some(src), 0.0);
        }
        if left == 0 {
            moment(world, src, "coat_spent", "", &c.brew, None);
        }
    }
}

/// A blow wakes a sleeper (poison and bleeding don't).
fn wake(world: &mut World, hits: &[DamageEvent]) {
    for hit in hits {
        if hit.amount <= 0.0 || matches!(hit.kind, DamageKind::Bleed) {
            continue;
        }
        if !has(world, hit.target, "asleep") {
            continue;
        }
        end(world, hit.target, "asleep");
        story(world, "woke", hit.target, hit.source, "struck");
        moment(world, hit.target, "woke", "asleep", "", hit.source);
        bump(world);
    }
}

/// Clouds fill the bars of everyone inside a little each second; they thin and go.
fn clouds(world: &mut World, dt: f32) {
    let list: Vec<(Entity, Cloud, DVec3)> = world
        .query::<(Entity, &Cloud, &Transform)>()
        .iter(world)
        .map(|(e, c, t)| (e, c.clone(), t.translation))
        .collect();
    if list.is_empty() {
        return;
    }
    for (ce, c, at) in list {
        let left = c.left_s - dt;
        if left <= 0.0 {
            world.despawn(ce);
            continue;
        }
        if let Some(mut cl) = world.get_mut::<Cloud>(ce) {
            cl.left_s = left;
        }
        let Some(b) = brew_def(world, &c.brew) else {
            continue;
        };
        let inside: Vec<Entity> = world
            .query_filtered::<(Entity, &Transform), With<Vitals>>()
            .iter(world)
            .filter(|(_, t)| t.translation.distance(at) <= f64::from(c.radius_m))
            .map(|(e, _)| e)
            .collect();
        for e in inside {
            if world.get::<Vitals>(e).is_some_and(|v| v.down) {
                continue;
            }
            let mut held = Vec::new();
            for spec in &b.effects {
                // Once under it, a cloud holds you no deeper.
                if has(world, e, &spec.effect) {
                    continue;
                }
                // A dust takes hold at once on whoever it lands on; a smoke builds second by
                // second.
                let fill = if b.form == "dust" {
                    1.0
                } else {
                    (spec.build * dt.min(0.25)).min(0.999)
                };
                if dose(world, e, spec, &b.id, c.quality, c.from, 0.0, fill) {
                    held.push(spec.effect.clone());
                }
            }
            if held.is_empty() {
                continue;
            }
            begin_due(world, e);
            // Seen choking (not asleep) in a smoke someone threw: an assault.
            if let Some(from) = c.from.filter(|f| *f != e)
                && is_player(world, from)
                && !held.iter().any(|h| h == "asleep")
                && world.get::<crate::foes::FoeLevel>(e).is_none()
            {
                let at = at_of(world, e);
                seen_harming(world, from, Some(e), at);
            }
        }
    }
}

/// Acid eats; at the end the lock opens.
fn acids(world: &mut World, dt: f32) {
    let list: Vec<(Entity, Acid)> = world
        .query::<(Entity, &Acid)>()
        .iter(world)
        .map(|(e, a)| (e, a.clone()))
        .collect();
    for (ae, a) in list {
        let left = a.left_s - dt;
        if left > 0.0 {
            if let Some(mut x) = world.get_mut::<Acid>(ae) {
                x.left_s = left;
            }
            continue;
        }
        world.despawn(ae);
        if world.get_entity(a.lock).is_err() {
            continue;
        }
        crate::thievery::open_lock(world, a.lock);
        let at = at_of(world, a.lock);
        world.write_message(NoiseEvent {
            position: at,
            radius: ACID_HEARD_M,
            source: a.from,
        });
        if let Some(from) = a.from {
            story(world, "lock_eaten", from, Some(a.lock), "item.lock_acid");
            moment(world, from, "lock_eaten", "", "lock_acid", Some(a.lock));
        }
        bump(world);
    }
}

/// Warmth keeps the cold out and cool the heat (`Update`, after survival's tick).
pub fn weather(mut bodies: Query<(&Effects, &mut crate::survival::Needs)>) {
    for (fx, mut n) in &mut bodies {
        if fx.has("warmth") && n.chill > WARM_CHILL {
            n.chill = WARM_CHILL;
        }
        if fx.has("cool") && n.heat > COOL_HEAT {
            n.heat = COOL_HEAT;
        }
    }
}

/// Warmed, chill stays under Chilly; cooled, heat under Hot.
pub const WARM_CHILL: f32 = 110.0;
pub const COOL_HEAT: f32 = 100.0;

// ---------------------------------------------------------------- the calls

/// What is on a body, for the HUD and the sheet.
pub fn effects_json(world: &World, e: Entity) -> Value {
    let now = game_hours(world);
    let records = world.resource::<RpgRecords>();
    let Some(fx) = world.get::<Effects>(e) else {
        return json!({"on": [], "build": [], "coat": null, "hides_health": false});
    };
    let on: Vec<Value> = fx
        .on
        .iter()
        .filter(|x| x.begun || x.wait_s <= 0.0)
        .map(|x| {
            let item = records
                .items
                .get(&x.brew)
                .map_or(x.brew.as_str(), |d| d.name.as_str());
            json!({
                "id": x.id, "name": effect_name(&x.id), "does": effect_words(&x.id),
                "harmful": harmful(&x.id), "power": x.power, "left": x.left_text(now),
                "left_s": x.left_s, "until_h": x.until_h, "from_item": x.brew,
                "item_name": item, "catch": x.catch,
            })
        })
        .collect();
    let build: Vec<Value> = fx
        .build
        .iter()
        .map(|(id, b)| json!({"id": id, "name": effect_name(id), "bar": b.clamp(0.0, 1.0)}))
        .collect();
    let coat = fx.coat.as_ref().map(|c| {
        let name = records.items.get(&c.brew).map_or(c.brew.as_str(), |d| d.name.as_str());
        let weapon = records
            .items
            .get(&c.weapon)
            .map_or(c.weapon.as_str(), |d| d.name.as_str());
        json!({"weapon": c.weapon, "weapon_name": weapon, "coating": c.brew, "name": name, "doses": c.doses})
    });
    json!({"on": on, "build": build, "coat": coat, "hides_health": fx.has("unfeeling")})
}

fn api_effects(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let mut v = effects_json(world, e);
    v["ok"] = json!(true);
    Ok(v)
}

fn api_coat(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let item = arg_str(&args, "item")?.to_string();
    coat(world, e, &item)
}

fn api_slip(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let item = arg_str(&args, "item")?.to_string();
    let sel = args
        .get("target")
        .ok_or("'target' (who drinks it) is needed")?;
    let target = resolve_entity(world, sel)?;
    slip(world, e, target, &item, &args)
}

fn point(args: &Value, key: &str) -> Option<DVec3> {
    let v: [f64; 3] = serde_json::from_value(args.get(key)?.clone()).ok()?;
    Some(DVec3::new(v[0], v[1], v[2]))
}

fn api_throw(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let item = arg_str(&args, "item")?.to_string();
    let at = match (point(&args, "at"), args.get("target")) {
        (Some(p), _) => Some(p),
        (None, Some(sel)) => {
            let t = resolve_entity(world, sel)?;
            Some(at_of(world, t))
        }
        _ => None,
    };
    throw(world, e, &item, at)
}

fn api_acid(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let item = args
        .get("item")
        .and_then(Value::as_str)
        .unwrap_or("lock_acid")
        .to_string();
    let lock = match args.get("lock") {
        Some(sel) => Some(resolve_entity(world, sel)?),
        None => None,
    };
    acid(world, e, &item, lock)
}

fn api_affect(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let id = arg_str(&args, "effect")?.to_string();
    if args.get("end").and_then(Value::as_bool).unwrap_or(false) {
        let n = end(world, e, &id);
        bump(world);
        return Ok(json!({"ok": true, "ended": n}));
    }
    if !EFFECTS.iter().any(|x| x.0 == id) {
        return Ok(fail(format!("no effect '{id}'")));
    }
    let f = |k: &str, d: f32| args.get(k).and_then(Value::as_f64).map_or(d, |v| v as f32);
    let spec = EffectSpec {
        effect: id.clone(),
        power: f("power", 1.0),
        secs: f("secs", 0.0),
        hours: f("hours", 0.0),
        build: f("build", 1.0),
    };
    if spec.secs <= 0.0 && spec.hours <= 0.0 && !instant(&id) {
        return Ok(fail("give it secs or hours"));
    }
    let took = affect(world, e, spec, None, f("wait_s", 0.0));
    Ok(json!({"ok": true, "took_hold": took}))
}

fn api_brews(world: &mut World, _args: Value) -> Result<Value, String> {
    let records = world.resource::<RpgRecords>();
    let list: Vec<Value> = records
        .brews
        .values()
        .map(|b| {
            let name = records
                .items
                .get(&b.id)
                .map_or(b.id.as_str(), |d| d.name.as_str());
            json!({"item": b.id, "name": name, "form": b.form, "law": b.law_word(),
                   "effects": b.effects.iter().map(|s| &s.effect).collect::<Vec<_>>(),
                   "after": b.after.iter().map(|s| &s.effect).collect::<Vec<_>>()})
        })
        .collect();
    Ok(json!({"ok": true, "brews": list}))
}

/// Script facts: `effect_<id>` for every effect on the player.
pub fn facts(world: &World, who: Entity, f: &mut serde_json::Map<String, Value>) {
    if let Some(fx) = world.get::<Effects>(who) {
        for x in fx.on.iter().filter(|x| x.begun) {
            f.insert(format!("effect_{}", x.id), json!(1));
        }
    }
}

/// Every brew names an item, a known form and known effects.
pub fn check(records: &RpgRecords) -> Vec<String> {
    let mut out = Vec::new();
    for b in records.brews.values() {
        if !records.items.contains_key(&b.id) {
            out.push(format!("brew {}: no such item", b.id));
        }
        if !matches!(
            b.form.as_str(),
            "drink" | "salve" | "draught" | "smoke" | "dust" | "coating" | "acid"
        ) {
            out.push(format!("brew {}: unknown form '{}'", b.id, b.form));
        }
        for s in b.effects.iter().chain(&b.after) {
            if !EFFECTS.iter().any(|x| x.0 == s.effect) {
                out.push(format!("brew {}: unknown effect '{}'", b.id, s.effect));
            }
        }
    }
    out
}

pub fn register(app: &mut App) {
    use engine_world::SaveAppExt;
    app.add_message::<PotionMoment>();
    app.init_resource::<Seen>();
    app.register_component::<Effects>(
        "Timed effects on a body (potions, poisons, smokes), the bars building toward one, \
         and the coating on its blade.",
    )
    .save_component::<Effects>();
    app.add_systems(
        Update,
        (
            busy.pipe(engine_core::schedule::queue_when(tick)),
            weather.after(crate::survival::tick),
        ),
    );
    app.register_api(
        "rpg.effects",
        "What is on a body (the player's unless who): {on [{id, name, does, harmful, power, left, \
         left_s, until_h, from_item, item_name, catch}], build [{id, name, bar 0..1}], coat \
         {weapon, coating, doses}?, hides_health (stoneblood)}.",
        "{}",
        api_effects,
    )
    .register_api(
        "rpg.coat",
        "Coats the weapon in hand with a coating or venom: {item} -> {weapon, doses}. Each cut \
         spends a dose on what it cuts.",
        r#"{"item": "wolfsbane_coating"}"#,
        api_coat,
    )
    .register_api(
        "rpg.slip",
        "Slips a draught or drink into someone's cup: {target, item, aware?, behind?, light?} -> \
         {slipped, seen, chance, takes_s}. Thief's hands decide; seen, it is an assault.",
        r#"{"target": "Ostrow", "item": "nightcap"}"#,
        api_slip,
    )
    .register_api(
        "rpg.throw",
        "Throws a smoke or a dust: {item, at?: [x,y,z] | target?} (else a few metres ahead) -> \
         {cloud, at, radius_m, secs}.",
        r#"{"item": "sleeping_smoke"}"#,
        api_throw,
    )
    .register_api(
        "rpg.acid",
        "Pours lock acid on a lock (lock?, else the nearest locked one within reach): it opens \
         in a minute, loudly.",
        "{}",
        api_acid,
    )
    .register_api(
        "rpg.affect",
        "Gives a body one effect as a story does: {effect, power?, secs | hours, wait_s?, who?}; \
         end: true takes it off.",
        r#"{"effect": "asleep", "hours": 2}"#,
        api_affect,
    )
    .register_api(
        "rpg.brews",
        "Every brew: {brews [{item, name, form, law, effects, after}]}.",
        "{}",
        api_brews,
    );
}
