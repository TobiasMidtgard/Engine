//! Survival (G15, wiki play/attributes.md "Hunger, sleep and weather"; engine-design/
//! rpg-gap-plan/hunting-rpg.md, after Skyrim's Survival Mode and Kingdom Come's needs).
//!
//! * **Weariness** (always): hours awake since the last sleep. A day without sleep leaves you
//!   tired (the stamina ceiling down and Perception one lower), two exhausted; a sleep of six
//!   hours clears it, a shorter one part of it.
//! * **Exposure** (always): `chill` (and `heat`) from 0 to 1000 moving toward what the air asks
//!   of what you wear: the air at your height, the wind, rain and snow, being wet, less the
//!   warmth of your clothes, your Endurance, a fire near you, a roof over you. Its stages
//!   (Chilly, Very cold, Freezing, Numb) take the stamina ceiling down; on Hard and up Numb
//!   hurts. The game writes [`Surroundings`] from the weather, the rooms and the fires.
//! * **Hunger** (the Survival option, kept with the character): rises by the hour, falls with
//!   what you eat by its size, and its stages (Peckish .. Starving) take the stamina ceiling
//!   down; starving wears health down to a tenth. Off, you don't need to eat (the wiki).
//! * **Food goes off**: raw meat and fish keep three days in the bag (shellfish one), cooked
//!   food six, smoked, dried and salted two months; a stack's `condition` is its freshness,
//!   and spoiled food turns to `spoiled_food`. Raw or turning food can poison you: no health
//!   from food for six hours.

use engine_core::prelude::*;
use engine_world::combat::{CombatDifficulty, DifficultyTier};
use engine_world::{DamageEvent, DamageKind, TimeSkipped};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::api::{bump, who};
use crate::items::{Belongings, ItemDef, Slot};
use crate::stats::{Attributes, Vitals};
use crate::{RpgEvent, RpgEvents, RpgRecords};

/// Hours awake before you are tired, and exhausted.
pub const TIRED_H: f64 = 24.0;
pub const EXHAUSTED_H: f64 = 48.0;
/// A sleep this long clears weariness.
pub const FULL_SLEEP_H: f64 = 6.0;
/// Hunger a game hour (from fed to starving in about a day and a half).
pub const HUNGER_PER_H: f32 = 30.0;
/// Chill and heat a game hour toward a worse equilibrium, and back toward a better one.
pub const WORSE_PER_H: f32 = 160.0;
pub const BETTER_PER_H: f32 = 320.0;
/// ... and by a fire.
pub const FIRE_PER_H: f32 = 1500.0;
/// A fire this near warms you.
pub const FIRE_REACH_M: f32 = 4.5;
/// Food eaten raw (meat, fish) poisons this often; turning food always.
pub const RAW_POISON: f32 = 0.35;
pub const POISON_H: f64 = 6.0;

/// A body's needs. Registered and saved (the player's).
#[derive(Component, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Needs {
    /// Game hours since the last sleep.
    pub awake_h: f64,
    /// 0 warm .. 1000 numb.
    pub chill: f32,
    /// 0 comfortable .. 1000 collapsing.
    pub heat: f32,
    /// 0 dry .. 1 soaked.
    pub wet: f32,
    /// 0 fed .. 1000 starving (counts only with `survival`).
    pub hunger: f32,
    /// The Survival option: hunger counts and food matters.
    pub survival: bool,
    /// Food poisoning until this game hour (no health from food).
    pub poisoned_until_h: f64,
    /// A sleep the clock is about to pass (hours), from `rpg.rest`.
    pub sleeping_h: f64,
    /// The stages last told (weary, chill, heat, hunger), to tell each change once.
    pub told: [u8; 4],
    /// Game hour of the last tick.
    pub last_h: Option<f64>,
    /// The air as felt last tick (°C), and the warmth worn (for the sheet).
    pub feel_c: f32,
    pub warmth: f32,
    /// Times eaten (the poisoning dice).
    pub meals: u32,
}

impl Default for Needs {
    fn default() -> Self {
        Self {
            awake_h: 0.0,
            chill: 60.0,
            heat: 0.0,
            wet: 0.0,
            hunger: 100.0,
            survival: false,
            poisoned_until_h: 0.0,
            sleeping_h: 0.0,
            told: [0; 4],
            last_h: None,
            feel_c: 16.0,
            warmth: 0.0,
            meals: 0,
        }
    }
}

/// What the world round a body is like now. The game writes it every frame (from
/// `WeatherState`, the rooms and the fires); without it the air is a mild 16 °C.
#[derive(Component, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Surroundings {
    /// Air temperature at the body's height, °C.
    pub air_c: f32,
    /// Wind at the body, m/s.
    pub wind_ms: f32,
    /// Rain or snow falling, mm an hour.
    pub rain_mm_h: f32,
    pub snow: bool,
    /// Indoors or under a roof (no wind or rain).
    pub sheltered: bool,
    /// The nearest burning fire, m.
    pub fire_m: Option<f32>,
    /// In water to the chest.
    pub in_water: bool,
    /// Sunlight on the body, 0..1.
    pub sun: f32,
    /// The moon's phase: 0 new, 0.5 full (the werebeast's change).
    pub moon: f32,
}

impl Default for Surroundings {
    fn default() -> Self {
        Self {
            air_c: 16.0,
            wind_ms: 0.0,
            rain_mm_h: 0.0,
            snow: false,
            sheltered: false,
            fire_m: None,
            in_water: false,
            sun: 0.0,
            moon: 0.0,
        }
    }
}

// ---------------------------------------------------------------- stages

/// Chill's stages (Skyrim's): Warm, Comfortable, Chilly, Very cold, Freezing, Numb.
pub const CHILL_STAGES: [(f32, &str); 6] = [
    (0.0, "Warm"),
    (50.0, "Comfortable"),
    (120.0, "Chilly"),
    (300.0, "Very cold"),
    (500.0, "Freezing"),
    (800.0, "Numb"),
];
/// Heat's: Comfortable, Hot, Sweltering, Heat-struck, Collapsing.
pub const HEAT_STAGES: [(f32, &str); 5] = [
    (0.0, "Comfortable"),
    (120.0, "Hot"),
    (300.0, "Sweltering"),
    (500.0, "Heat-struck"),
    (800.0, "Collapsing"),
];
/// Hunger's: Well fed, Satisfied, Peckish, Hungry, Famished, Starving.
pub const HUNGER_STAGES: [(f32, &str); 6] = [
    (0.0, "Well fed"),
    (80.0, "Satisfied"),
    (160.0, "Peckish"),
    (340.0, "Hungry"),
    (520.0, "Famished"),
    (770.0, "Starving"),
];
pub const WEARY_STAGES: [&str; 3] = ["Rested", "Tired", "Exhausted"];

fn stage_of(v: f32, stages: &[(f32, &str)]) -> usize {
    stages.iter().rposition(|(at, _)| v >= *at).unwrap_or(0)
}

impl Needs {
    pub fn chill_stage(&self) -> usize {
        stage_of(self.chill, &CHILL_STAGES)
    }
    pub fn heat_stage(&self) -> usize {
        stage_of(self.heat, &HEAT_STAGES)
    }
    pub fn hunger_stage(&self) -> usize {
        if self.survival {
            stage_of(self.hunger, &HUNGER_STAGES)
        } else {
            1
        }
    }
    pub fn weary_stage(&self) -> usize {
        if self.awake_h >= EXHAUSTED_H {
            2
        } else if self.awake_h >= TIRED_H {
            1
        } else {
            0
        }
    }

    /// Perception counts this much lower (tired one, exhausted two).
    pub fn perception_cut(&self) -> i32 {
        self.weary_stage() as i32
    }

    /// The stamina ceiling's share left by cold, heat, hunger and weariness (Skyrim takes the
    /// ceiling, not the pool).
    pub fn stamina_factor(&self) -> f32 {
        let by = |s: usize| -> f32 {
            match s {
                2 => 0.9,
                3 => 0.75,
                4 => 0.6,
                5 => 0.45,
                _ => 1.0,
            }
        };
        // Heat's stages start one lower (no Warm).
        let heat = by(self.heat_stage() + 1);
        let hunger = if self.survival {
            match self.hunger_stage() {
                2 => 0.9,
                3 => 0.8,
                4 => 0.7,
                5 => 0.6,
                _ => 1.0,
            }
        } else {
            1.0
        };
        let weary = [1.0, 0.85, 0.7][self.weary_stage()];
        (by(self.chill_stage()) * heat * hunger * weary).max(0.3)
    }

    /// Stamina comes back a tenth faster well fed (Survival).
    pub fn stamina_regen(&self) -> f32 {
        if self.survival && self.hunger_stage() == 0 {
            1.1
        } else {
            1.0
        }
    }

    pub fn poisoned(&self, now_h: f64) -> bool {
        now_h < self.poisoned_until_h
    }
}

// ---------------------------------------------------------------- warmth

/// How warm a worn piece is: its record's `warmth`, else by where it is worn, more for fur,
/// wool and fleece, less for cold iron (Skyrim's body 27, head 18, hands and feet 13 for
/// ordinary kit, about twice for furs).
pub fn warmth_of(def: &ItemDef) -> f32 {
    if def.warmth > 0.0 {
        return def.warmth;
    }
    let base = def
        .slots
        .iter()
        .map(|s| match s {
            Slot::Body => 27.0,
            Slot::Clothes => 22.0,
            Slot::Back => 18.0,
            Slot::Head => 12.0,
            Slot::Legs => 12.0,
            Slot::Arms => 6.0,
            Slot::Hands => 8.0,
            Slot::Feet => 10.0,
            _ => 0.0,
        })
        .fold(0.0_f32, f32::max);
    if base <= 0.0 {
        return 0.0;
    }
    let text = format!("{} {} {}", def.id, def.name, def.tags.join(" ")).to_lowercase();
    let mut k = 1.0;
    if [
        "fur", "wool", "fleece", "pelt", "lynx", "bear", "padded", "quilted",
    ]
    .iter()
    .any(|w| text.contains(w))
    {
        k = 1.9;
    }
    if let Some(a) = &def.armour
        && a.weight == crate::items::ArmourWeight::Heavy
    {
        k *= 0.8;
    }
    let cold = def
        .resist
        .iter()
        .filter(|(k, _)| k.contains("cold") || k.contains("frost"))
        .map(|(_, v)| *v)
        .sum::<f32>();
    base * k + 40.0 * cold.max(0.0)
}

/// The warmth of everything worn, at most 200.
pub fn warmth(records: &RpgRecords, bag: &Belongings) -> f32 {
    bag.stacks
        .iter()
        .filter(|s| s.worn.is_some())
        .filter_map(|s| records.item(&s.item).ok())
        .map(warmth_of)
        .sum::<f32>()
        .min(200.0)
}

/// The air as the body feels it (°C): wind chill below 15 °C, wet clothes, a fire's warmth.
pub fn feel_c(s: &Surroundings, wet: f32) -> f32 {
    let mut air = s.air_c;
    if s.sheltered {
        // Out of the wind and rain, and a room holds a little warmth.
        air += 4.0;
    } else if air < 15.0 {
        air -= 0.9 * s.wind_ms.min(25.0);
    }
    air -= 8.0 * wet.clamp(0.0, 1.0);
    if let Some(d) = s.fire_m
        && d < FIRE_REACH_M
    {
        air += 25.0 * (1.0 - d / FIRE_REACH_M);
    }
    air + 6.0 * s.sun.clamp(0.0, 1.0) * if s.sheltered { 0.0 } else { 1.0 }
}

/// Where chill settles for this feel, warmth and Endurance: ten degrees below what your clothes
/// keep comfortable is Very cold, eighteen Numb.
pub fn chill_toward(feel: f32, warmth: f32, endurance: i32) -> f32 {
    let low = 14.0 - 0.18 * warmth - 0.5 * (endurance - 4) as f32;
    ((low - feel) * 45.0).clamp(0.0, 1000.0)
}

/// Where heat settles: above 27 °C, less for Endurance, more for heavy clothes.
pub fn heat_toward(feel: f32, warmth: f32, endurance: i32) -> f32 {
    let high = 27.0 + 0.5 * (endurance - 4) as f32 - 0.04 * warmth;
    ((feel - high) * 45.0).clamp(0.0, 1000.0)
}

fn toward(v: &mut f32, target: f32, up_per_h: f32, down_per_h: f32, h: f32) {
    if target > *v {
        *v = (*v + up_per_h * h).min(target);
    } else {
        *v = (*v - down_per_h * h).max(target);
    }
}

/// `hours` of game time lived through by a body with these needs (awake unless `asleep`).
pub fn live(
    n: &mut Needs,
    s: &Surroundings,
    warmth: f32,
    endurance: i32,
    hours: f32,
    asleep: bool,
) {
    if hours <= 0.0 {
        return;
    }
    let h = f64::from(hours);
    if !asleep {
        n.awake_h += h;
    }
    // Wet: soaked in water, wetter in rain or snow outside; dries in an hour or two, fast by
    // a fire.
    if s.in_water {
        n.wet = 1.0;
    } else {
        let fire = s.fire_m.is_some_and(|d| d < FIRE_REACH_M);
        if !s.sheltered && s.rain_mm_h > 0.05 {
            let rate = 0.25 * s.rain_mm_h * if s.snow { 0.4 } else { 1.0 };
            n.wet = (n.wet + rate * hours).min(1.0);
        } else {
            let dry = 0.6 + 2.5 * f32::from(u8::from(fire)) + 0.6 * s.sun;
            n.wet = (n.wet - dry * hours).max(0.0);
        }
    }
    let feel = feel_c(s, n.wet);
    n.feel_c = feel;
    n.warmth = warmth;
    let fire = s.fire_m.is_some_and(|d| d < FIRE_REACH_M);
    let better = if fire { FIRE_PER_H } else { BETTER_PER_H };
    toward(
        &mut n.chill,
        chill_toward(feel, warmth, endurance),
        WORSE_PER_H,
        better,
        hours,
    );
    toward(
        &mut n.heat,
        heat_toward(feel, warmth, endurance),
        WORSE_PER_H,
        BETTER_PER_H,
        hours,
    );
    if n.survival {
        // Asleep, hunger grows a little slower (Kingdom Come's grows; Skyrim's doesn't).
        let k = if asleep { 0.6 } else { 1.0 };
        n.hunger = (n.hunger + HUNGER_PER_H * k * hours).min(1000.0);
    }
}

/// What eating `def` does to hunger (by how much it heals and restores).
pub fn fills(def: &ItemDef) -> f32 {
    let Some(u) = &def.use_ else { return 0.0 };
    ((u.heal + u.stamina) * 6.0).max(20.0)
}

// ---------------------------------------------------------------- food going off

/// How long `def` keeps in the bag, game hours (none: it keeps).
pub fn shelf_h(def: &ItemDef) -> Option<f64> {
    if def.category != "food" || def.tags.iter().any(|t| t == "spoiled") {
        return None;
    }
    let id = def.id.as_str();
    if [
        "smoked", "jerky", "dried", "salted", "pickled", "cheese", "bread", "hardtack",
    ]
    .iter()
    .any(|w| id.contains(w))
    {
        return Some(60.0 * 24.0);
    }
    let tag = |t: &str| def.tags.iter().any(|x| x == t);
    if tag("shellfish") {
        Some(24.0)
    } else if tag("meat") || tag("fish") {
        Some(72.0)
    } else if def.use_.is_some()
        && (id.contains("stew")
            || id.contains("soup")
            || id.contains("roast")
            || id.contains("grilled")
            || id.contains("pie"))
    {
        Some(144.0)
    } else {
        None
    }
}

/// Eaten raw: meat, fish and shellfish not cooked.
pub fn raw(def: &ItemDef) -> bool {
    def.tags
        .iter()
        .any(|t| t == "meat" || t == "fish" || t == "shellfish")
}

/// What spoiled food becomes.
pub const SPOILED: &str = "spoiled_food";

/// `hours` pass for the food in a bag: each perishable stack loses freshness, and what is
/// gone turns to spoiled food. Returns what spoiled (item, count).
pub fn spoil(records: &RpgRecords, bag: &mut Belongings, hours: f64) -> Vec<(String, u32)> {
    if hours <= 0.0 {
        return Vec::new();
    }
    let mut gone: Vec<(String, u32)> = Vec::new();
    for s in bag.stacks.iter_mut() {
        let Some(shelf) = records.item(&s.item).ok().and_then(shelf_h) else {
            continue;
        };
        s.condition = (f64::from(s.condition) - hours / shelf).max(0.0) as f32;
        if s.condition <= 0.0 {
            gone.push((s.item.clone(), s.count));
            s.count = 0;
        }
    }
    if gone.is_empty() {
        return gone;
    }
    bag.stacks.retain(|s| s.count > 0);
    let n: u32 = gone.iter().map(|(_, c)| c).sum();
    if records.item(SPOILED).is_ok() {
        let _ = bag.add(records, SPOILED, n, None);
    }
    bag.dirty = true;
    gone
}

/// "fresh", "a day old", "turning".
pub fn freshness(condition: f32) -> &'static str {
    if condition >= 0.67 {
        "fresh"
    } else if condition >= 0.34 {
        "keeping"
    } else {
        "turning"
    }
}

/// Whether a meal of `def` at `condition` poisons (deterministic per meal).
pub fn poisons(def: &ItemDef, condition: f32, meal: u32) -> bool {
    if def.tags.iter().any(|t| t == "spoiled") || condition < 0.34 {
        return true;
    }
    if !raw(def) {
        return false;
    }
    crate::foes::unit(&[&def.id, &meal.to_string(), "poison"]) < RAW_POISON
}

// ---------------------------------------------------------------- systems

/// What the needs say to the story and the toasts: a stage changed.
fn tell(events: &mut RpgEvents, who: Entity, n: &mut Needs) {
    let now = [
        n.weary_stage() as u8,
        n.chill_stage() as u8,
        n.heat_stage() as u8,
        n.hunger_stage() as u8,
    ];
    for (k, need) in ["weary", "chill", "heat", "hunger"].into_iter().enumerate() {
        if now[k] == n.told[k] {
            continue;
        }
        let worse = now[k] > n.told[k];
        let stage = match k {
            0 => WEARY_STAGES[now[k] as usize],
            1 => CHILL_STAGES[now[k] as usize].1,
            2 => HEAT_STAGES[now[k] as usize].1,
            _ => HUNGER_STAGES[now[k] as usize].1,
        };
        // Chill's Warm/Comfortable and hunger's first two are not worth a word.
        let quiet = match k {
            1 => now[k] <= 1 && n.told[k] <= 1,
            3 => now[k] <= 1 && n.told[k] <= 1,
            _ => false,
        };
        n.told[k] = now[k];
        if quiet || (k == 3 && !n.survival) {
            continue;
        }
        events.push(RpgEvent::Need {
            who,
            need: need.into(),
            stage: stage.into(),
            level: now[k],
            worse,
        });
    }
}

/// Needs live with the game clock (`Update`): weariness, exposure, hunger, food going off;
/// Numb on Hard and up, and starving, wear health down.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn tick(
    mut bodies: Query<(
        Entity,
        &mut Needs,
        Option<&Surroundings>,
        Option<&Attributes>,
        Option<&mut Belongings>,
        Option<&Vitals>,
    )>,
    clock: Option<Res<engine_world::GameClock>>,
    time: Res<Time>,
    settings: Res<crate::RpgSettings>,
    records: Res<RpgRecords>,
    difficulty: Option<Res<CombatDifficulty>>,
    mut events: ResMut<RpgEvents>,
    mut hurt: MessageWriter<DamageEvent>,
) {
    let now_h = match &clock {
        Some(c) => c.total_hours(),
        None => time.elapsed_secs_f64() * f64::from(settings.timescale) / 3600.0,
    };
    let hard = difficulty.is_some_and(|d| d.tier >= DifficultyTier::Hard);
    for (e, mut n, s, a, bag, vitals) in &mut bodies {
        let Some(last) = n.last_h else {
            n.last_h = Some(now_h);
            continue;
        };
        let dh = now_h - last;
        // A jump (a wait, a sleep, a load) is the waited system's; small steps only here.
        if !(0.0..=0.5).contains(&dh) {
            n.last_h = Some(now_h);
            continue;
        }
        if dh < 1.0 / 120.0 {
            continue;
        }
        n.last_h = Some(now_h);
        let s = s.copied().unwrap_or_default();
        let w = bag.as_ref().map_or(0.0, |b| warmth(&records, b));
        let endurance = a.map_or(4, |a| a.endurance);
        live(&mut n, &s, w, endurance, dh as f32, false);
        // Only a bag with food in it is touched (a change re-equips the body).
        if let Some(mut bag) = bag
            && bag
                .stacks
                .iter()
                .any(|s| records.item(&s.item).ok().and_then(shelf_h).is_some())
        {
            for (item, count) in spoil(&records, &mut bag, dh) {
                events.push(RpgEvent::WentOff {
                    who: e,
                    item,
                    count,
                });
            }
        }
        if let Some(v) = vitals {
            // Numb on Hard and up hurts (2% a game minute); starving wears you to a tenth.
            let mut dmg = 0.0;
            if hard && n.chill_stage() == 5 {
                dmg += 0.02 * 60.0 * dh as f32 * v.max_health;
            }
            if n.survival && n.hunger_stage() == 5 && v.health > 0.1 * v.max_health {
                dmg += (0.005 * 60.0 * dh as f32 * v.max_health).min(v.health - 0.1 * v.max_health);
            }
            if dmg > 0.0 && !v.down {
                hurt.write(DamageEvent {
                    target: e,
                    amount: dmg,
                    kind: DamageKind::Cold,
                    point: engine_core::math::DVec3::ZERO,
                    impulse: engine_core::math::Vec3::ZERO,
                    source: None,
                });
            }
        }
        tell(&mut events, e, &mut n);
    }
}

/// The clock jumped (a wait, a sleep, a ride): the hours count as lived where you are; a sleep
/// clears weariness (six hours all of it).
#[allow(clippy::type_complexity)]
pub fn waited(
    mut skips: MessageReader<TimeSkipped>,
    mut bodies: Query<(
        Entity,
        &mut Needs,
        Option<&Surroundings>,
        Option<&Attributes>,
        Option<&mut Belongings>,
    )>,
    records: Res<RpgRecords>,
    mut events: ResMut<RpgEvents>,
) {
    let hours: f64 = skips.read().map(|s| s.hours.max(0.0)).sum();
    if hours <= 0.0 {
        return;
    }
    for (e, mut n, s, a, bag) in &mut bodies {
        let asleep = n.sleeping_h > 0.0;
        let s = s.copied().unwrap_or_default();
        let w = bag.as_ref().map_or(0.0, |b| warmth(&records, b));
        live(
            &mut n,
            &s,
            w,
            a.map_or(4, |a| a.endurance),
            hours as f32,
            asleep,
        );
        if asleep {
            sleep_off(&mut n, hours);
        }
        if let Some(l) = n.last_h.as_mut() {
            *l += hours;
        }
        if let Some(mut bag) = bag {
            for (item, count) in spoil(&records, &mut bag, hours) {
                events.push(RpgEvent::WentOff {
                    who: e,
                    item,
                    count,
                });
            }
        }
        tell(&mut events, e, &mut n);
    }
}

/// A sleep of `hours`: six clear weariness, fewer a share of it.
pub fn sleep_off(n: &mut Needs, hours: f64) {
    n.awake_h = if hours >= FULL_SLEEP_H {
        0.0
    } else {
        (n.awake_h * (1.0 - hours / FULL_SLEEP_H)).max(0.0)
    };
    n.sleeping_h = 0.0;
}

/// A meal: hunger down by its size; raw or turning food may poison (no health from food for
/// six hours). Returns (poisoned now, filled by).
pub fn eat(n: &mut Needs, def: &ItemDef, condition: f32, now_h: f64) -> (bool, f32) {
    n.meals += 1;
    let fill = if def.tags.iter().any(|t| t == "spoiled") {
        0.0
    } else {
        fills(def) * condition.clamp(0.34, 1.0)
    };
    if n.survival {
        n.hunger = (n.hunger - fill).max(0.0);
    }
    let sick = poisons(def, condition, n.meals);
    if sick {
        n.poisoned_until_h = n.poisoned_until_h.max(now_h) + POISON_H;
    }
    (sick, fill)
}

// ---------------------------------------------------------------- facts and API

pub fn needs_json(n: &Needs, now_h: f64) -> Value {
    json!({
        "awake_h": n.awake_h,
        "weary": WEARY_STAGES[n.weary_stage()],
        "chill": n.chill,
        "chill_stage": CHILL_STAGES[n.chill_stage()].1,
        "heat": n.heat,
        "heat_stage": HEAT_STAGES[n.heat_stage()].1,
        "wet": n.wet,
        "hunger": n.hunger,
        "hunger_stage": HUNGER_STAGES[n.hunger_stage()].1,
        "survival": n.survival,
        "poisoned": n.poisoned(now_h),
        "feel_c": n.feel_c,
        "warmth": n.warmth,
        "stamina_factor": n.stamina_factor(),
    })
}

/// Facts: tired (0/1/2), chill_stage, heat_stage, hunger_stage (0..5), wet (0/1), poisoned.
pub fn facts(world: &World, player: Entity, f: &mut Map<String, Value>) {
    let Some(n) = world.get::<Needs>(player) else {
        return;
    };
    let now = crate::reputation::game_hours(world);
    f.insert("tired".into(), json!(n.weary_stage()));
    f.insert("chill_stage".into(), json!(n.chill_stage()));
    f.insert("heat_stage".into(), json!(n.heat_stage()));
    f.insert("hunger_stage".into(), json!(n.hunger_stage()));
    f.insert("wet".into(), json!(u8::from(n.wet > 0.5)));
    f.insert("poisoned".into(), json!(u8::from(n.poisoned(now))));
    f.insert("survival".into(), json!(u8::from(n.survival)));
}

// ---------------------------------------------------------------- resting

/// Where the player stands, as the game sees it for resting (written every half second): what
/// forbids a rest here, and whether a rough sleep here is out in the wild.
#[derive(Resource, Debug, Clone, Default)]
pub struct RestHere {
    /// Why no rest is allowed here now ("enemies are near", "you are falling").
    pub blocked: Option<String>,
    /// Out in the wild: no settlement near and no roof (a rough sleep can be cut short).
    pub wild: bool,
    /// The danger of the nearest road (travel's 0..1) and what waits on it (wolves, bandits).
    pub danger: f32,
    pub waits: Vec<String>,
}

/// What a rough sleep is had in (the wiki's bedroll and tent).
pub const BEDROLL: &str = "bedroll_and_tent";

/// A fire by a rough sleep keeps this share of the night's trouble away.
pub const FIRE_GUARD: f64 = 0.5;
/// A rough sleep shorter than this gives no rest bonus (Skyrim's "Refreshed").
pub const ROUGH_REST_MIN_H: f64 = 2.0;
/// A rough sleep's rest bonus lasts this long (a bed's lasts half a day).
pub const ROUGH_REST_H: f64 = 8.0;

/// Why the player can't rest now (the game's word), if they can't.
pub fn why_no_rest(world: &World) -> Option<String> {
    world
        .get_resource::<RestHere>()
        .and_then(|r| r.blocked.clone())
}

/// A rough night: whether something comes, how far into the sleep (a share of it) and what
/// (wolves, bandits); travel's roll, by the nearest road's danger, the night, company and a
/// fire. None in a settlement or under a roof.
pub fn rough_night(
    here: &RestHere,
    now_h: f64,
    hours: f64,
    company: usize,
    fire: bool,
    seed: u64,
) -> Option<(f64, String)> {
    use crate::travel::{COMPANY_MULT, NIGHT_MULT, PER_HOUR, STOPS};
    if !here.wild || here.danger <= 0.0 || hours <= 0.0 {
        return None;
    }
    let waits: Vec<&str> = here
        .waits
        .iter()
        .map(String::as_str)
        .filter(|w| STOPS.contains(w))
        .collect();
    if waits.is_empty() {
        return None;
    }
    let steps = (hours * 4.0).ceil().max(1.0) as usize;
    let night = (0..steps)
        .filter(|i| crate::travel::is_night(now_h + hours * (*i as f64 + 0.5) / steps as f64))
        .count() as f64
        * hours
        / steps as f64;
    let guard = if fire { FIRE_GUARD } else { 1.0 };
    let exposure =
        PER_HOUR * f64::from(here.danger) * ((hours - night) + night * NIGHT_MULT) * guard;
    let risk = 1.0 - (-exposure * COMPANY_MULT.powi(company as i32)).exp();
    let (r, at, pick) = crate::travel::rolls(seed);
    (r < risk).then(|| {
        let f = 0.25 + 0.6 * at;
        let dark = crate::travel::is_night(now_h + hours * f);
        let first = if dark { "wolves" } else { "bandits" };
        let kind = if waits.contains(&first) && (waits.len() == 1 || pick < 0.7) {
            first
        } else {
            waits
                .iter()
                .copied()
                .find(|w| *w != first)
                .unwrap_or(waits[0])
        };
        (f, kind.to_string())
    })
}

pub fn register(app: &mut App) {
    use engine_world::SaveAppExt;
    app.register_component::<Needs>(
        "A body's needs: hours awake, chill and heat (0..1000), wet (0..1), hunger (0..1000, \
         Survival only), food poisoning.",
    )
    .register_component::<Surroundings>(
        "The air round a body as the game sees it: °C at its height, wind, rain or snow, \
         sheltered, the nearest fire, in water, sun.",
    )
    .save_component::<Needs>();
    app.init_resource::<RestHere>();
    app.add_systems(
        Update,
        (tick, waited)
            .chain()
            .after(crate::hooks::waited)
            .in_set(UpdateSet::Logic),
    );
    app.register_api(
        "rpg.needs",
        "A body's needs: {awake_h, weary, chill, chill_stage, heat, heat_stage, wet, hunger, \
         hunger_stage, survival, poisoned, feel_c, warmth, stamina_factor}. With {set: {...}} \
         sets any of awake_h, chill, heat, wet, hunger (for tests and the tour).",
        r#"{}"#,
        |world, args| {
            let e = who(world, &args)?;
            let now = crate::reputation::game_hours(world);
            let mut n = world.get::<Needs>(e).cloned().unwrap_or_default();
            if let Some(set) = args.get("set") {
                let num = |k: &str| set.get(k).and_then(Value::as_f64);
                if let Some(v) = num("awake_h") {
                    n.awake_h = v.max(0.0);
                }
                if let Some(v) = num("chill") {
                    n.chill = v.clamp(0.0, 1000.0) as f32;
                }
                if let Some(v) = num("heat") {
                    n.heat = v.clamp(0.0, 1000.0) as f32;
                }
                if let Some(v) = num("wet") {
                    n.wet = v.clamp(0.0, 1.0) as f32;
                }
                if let Some(v) = num("hunger") {
                    n.hunger = v.clamp(0.0, 1000.0) as f32;
                }
                world.entity_mut(e).insert(n.clone());
                bump(world);
            }
            Ok(needs_json(&n, now))
        },
    )
    .register_api(
        "rpg.survival",
        "Turns the Survival option on or off for the character: {on: true}. On, hunger counts \
         (food matters, starving wears you down). Returns {ok, survival}.",
        r#"{"on": true}"#,
        |world, args| {
            let e = who(world, &args)?;
            let on = args.get("on").and_then(Value::as_bool).unwrap_or(true);
            let mut n = world.get::<Needs>(e).cloned().unwrap_or_default();
            n.survival = on;
            world.entity_mut(e).insert(n);
            bump(world);
            Ok(json!({"ok": true, "survival": on}))
        },
    );
}
