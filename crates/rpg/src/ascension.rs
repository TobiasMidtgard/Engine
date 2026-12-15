//! Past the human limit (wiki play/ascension.md, play/progression.md): Awakening, Ascension,
//! Sovereignty and signature techniques.
//!
//! * **Awakening** (level 60, the end of a major quest: `rpg.awaken {road}`): the body is
//!   [`Being::Awakened`] (levels to 80, attributes to 15, the vitals multiplied, skills past
//!   100). The road taken ([`RoadDef`], records kind `awakening_road`, made from the wiki by
//!   crates/rpg/data/ascension_from_wiki.py) leaves a **gift** and asks a **price**, both sets of
//!   powers. Every Awakened body shrugs off fire, cold and magic, more with each level, and from
//!   61 to 65 power **surges** out of it in a fight, uncontrolled, knocking back what stands
//!   close.
//! * **Ascension** (level 80, a claim the world recognises: `rpg.ascend {domain, claim}`): the
//!   body is [`Being::Ascendant`], and its **domain** ([`DomainDef`], kind `domain`) turns on
//!   powers early (from level 81) and late (from 91): Trespass opens every lock to you and then
//!   every door; Possession calls marked things to your hand; Severance cuts a lock at a
//!   distance; the Hunt keeps your quarry's trail in sight and then slows it; Making makes
//!   anywhere; Endurance closes wounds as you fight and then keeps you standing while it lasts.
//! * **Sovereignty** (level 96: `rpg.sovereignty`): sixty metres round you, until dawn, where the
//!   domain's law is the world's ([`Sovereignty`]).
//! * **Signature techniques** (`rpg.name_technique`, `rpg.use_technique`): named moves of your
//!   own the world remembers: the Empty Vault marks every valuable, door and watcher around you;
//!   Sever the Moment slows everything but you; Unbroken lets nothing hurt you for ten seconds.
//!   Everyone who sees one counts it, and the story hears `technique`.
//!
//! Powers are keys and numbers, `_scale` keys multiply and the rest add, as titles' do:
//! `resist_all` (fire, cold and magic taken), `fire_harm_scale`, `cold_harm_scale`,
//! `magic_harm_scale`, `health_scale`, `poise_scale`, `regen_scale`, `healed_scale`,
//! `mana_regen_scale`, `hit_scale` and `drain` (damage dealt, and the share of it healed),
//! `cheat_death` (once a game day), `learn_scale`, `carry_kg`, `opens_locks`, `no_trespass`,
//! `call_marked`, `sever_at_m`, `quarry_known`, `quarry_slow_scale`, `craft_anywhere`,
//! `making_tier`, `fight_regen` (of max health a second while fighting), `unfalling`. Story
//! keys (`hunted`, `owed`, `bond_call`, `animals_calm`, `sever_bonds`, `self_mending`) are for
//! the story and other modules to read from `rpg.beyond`.
//!
//! The game presents the moments ([`BeyondMoment`]): the card and the light, the surge, the
//! things called, the Sovereignty's field. Story events: `awakened` (item: road),
//! `ascended` (item: domain), `surge`, `cheated_death`, `sovereignty` (item: domain),
//! `sovereignty_ended`, `technique` (item: its name, amount: who saw it).

use std::collections::BTreeMap;

use engine_core::prelude::*;
use engine_world::{GameClock, StoryEvent};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::{arg_str, bump, who};
use crate::stats::{Attributes, Being, Progress, Vitals};
use crate::{RpgEvent, RpgEvents, RpgRecords};

/// A fight is on while a foe stands this near, m; and over this long after the last, s.
pub const FIGHT_M: f64 = 15.0;
pub const CALM_S: f32 = 4.0;
/// The surges of the newly Awakened (levels 61 to 65): every this many seconds of fighting
/// (lo, hi), knocking back what stands this near, m.
pub const SURGE_S: [f32; 2] = [22.0, 55.0];
pub const SURGE_M: f64 = 4.5;
/// The Awakening and Ascension levels, and the Sovereignty's.
pub const AWAKEN_AT: u32 = 60;
pub const ASCEND_AT: u32 = 80;
pub const LATE_AT: u32 = 91;
pub const SOVEREIGN_AT: u32 = 96;
/// A Sovereignty's reach, m, and the hour it ends (the next dawn).
pub const SOVEREIGN_M: f32 = 60.0;
pub const DAWN_H: f64 = 6.0;
/// Things marked to call (Possession) at once; a technique's rest, s (real); witnesses' reach.
pub const MARKS: usize = 6;
pub const TECHNIQUE_REST_S: f32 = 45.0;
pub const WITNESS_M: f64 = 20.0;
/// The Hunt's late slowing reaches this far, m.
pub const QUARRY_SLOW_M: f64 = 30.0;

/// A road past the human limit (records kind `awakening_road`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct RoadDef {
    pub id: String,
    pub name: String,
    pub catalyst: String,
    #[serde(rename = "where")]
    pub found: String,
    pub gift: String,
    pub gift_text: String,
    pub gift_powers: BTreeMap<String, f32>,
    pub price: String,
    pub price_text: String,
    pub price_powers: BTreeMap<String, f32>,
    pub colour: [f32; 3],
}

/// An Ascendant's domain (records kind `domain`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DomainDef {
    pub id: String,
    pub name: String,
    /// The path it grows from ("Thief", "Warrior", "Mage", "Healer", "Leader").
    pub path: String,
    pub concepts: Vec<String>,
    pub early: String,
    pub late: String,
    pub early_powers: BTreeMap<String, f32>,
    pub late_powers: BTreeMap<String, f32>,
    pub sovereignty: String,
    pub colour: [f32; 3],
}

/// A Sovereignty declared: where, how far, till when (game hours).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Sovereignty {
    pub at: [f64; 3],
    pub radius: f32,
    pub until_h: f64,
}

impl Sovereignty {
    pub fn holds(&self, p: DVec3) -> bool {
        DVec3::from_array(self.at).distance(p) <= f64::from(self.radius)
    }
}

/// A signature technique: its name, what it does, how many have seen it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Technique {
    pub name: String,
    /// "empty_vault", "sever_moment" or "unbroken".
    pub kind: String,
    pub seen: u32,
    pub used: u32,
}

/// The kinds of technique, what each does, and the domains that open them first.
pub const TECHNIQUES: [(&str, &str); 3] = [
    (
        "empty_vault",
        "For thirty seconds every valuable, door and watcher around you is marked.",
    ),
    (
        "sever_moment",
        "Your perception speeds so far that everything else almost stops.",
    ),
    ("unbroken", "For ten seconds nothing can hurt you."),
];

/// Past the human limit: the road Awakened by, the domain claimed, the Sovereignty and the
/// techniques. On the player; saved. The rest is worked out each frame.
#[derive(Component, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Beyond {
    pub road: String,
    pub awakened_h: f64,
    pub domain: String,
    /// How the claim was made ("legend", "domain", "principle", or the story's words).
    pub claim: String,
    pub ascended_h: f64,
    pub sovereignty: Option<Sovereignty>,
    /// The game day Step back from death was last spent.
    pub returned_day: Option<u64>,
    pub techniques: Vec<Technique>,
    /// The powers on now (road, domain, Sovereignty, the level's resistance).
    #[serde(skip)]
    pub powers: BTreeMap<String, f32>,
    /// A foe near (or one was, a moment ago).
    #[serde(skip)]
    pub fighting: bool,
    #[serde(skip)]
    pub calm_s: f32,
    /// Endurance's toll: what it kept off while the fight lasted, paid after.
    #[serde(skip)]
    pub toll: f32,
    #[serde(skip)]
    pub surge_in: f32,
    /// Unbroken: seconds left.
    #[serde(skip)]
    pub unbroken_s: f32,
    /// Techniques resting: name -> real seconds left.
    #[serde(skip)]
    pub resting: BTreeMap<String, f32>,
    /// Possession's marked things.
    #[serde(skip)]
    pub marked: Vec<Entity>,
    /// The Hunt's quarry.
    #[serde(skip)]
    pub quarry: Option<Entity>,
}

impl Beyond {
    /// A `_scale` power (1 without it).
    pub fn scale(&self, key: &str) -> f32 {
        self.powers.get(key).copied().unwrap_or(1.0)
    }
    /// An adding power (0 without it).
    pub fn bonus(&self, key: &str) -> f32 {
        self.powers.get(key).copied().unwrap_or(0.0)
    }
    pub fn has(&self, key: &str) -> bool {
        self.bonus(key) > 0.0
    }
    /// What is left of a hit of `kind` once the body's resistance and price have had it.
    pub fn taken(&self, kind: engine_world::DamageKind) -> f32 {
        use engine_world::DamageKind as K;
        let resist = 1.0 - self.bonus("resist_all").clamp(0.0, 0.9);
        match kind {
            K::Fire => resist * self.scale("fire_harm_scale"),
            K::Cold => resist * self.scale("cold_harm_scale"),
            K::Magic => resist * self.scale("magic_harm_scale"),
            _ => 1.0,
        }
    }
}

/// A moment past the limit for the game to show: `what` is "awakened", "ascended", "surge",
/// "cheated_death", "called", "severed", "hunt", "sovereignty", "sovereignty_ended" or
/// "technique"; `id` its road, domain, technique kind or the like; `at` where (a thing called
/// or cut: where it was).
#[derive(Message, Debug, Clone, PartialEq)]
pub struct BeyondMoment {
    pub who: Entity,
    pub what: String,
    pub id: String,
    pub at: DVec3,
}

/// What `powers` from several sources add up to: `_scale` keys multiply, the rest add.
pub fn add_powers(into: &mut BTreeMap<String, f32>, from: &BTreeMap<String, f32>) {
    for (k, v) in from {
        if k.ends_with("_scale") {
            *into.entry(k.clone()).or_insert(1.0) *= v;
        } else {
            *into.entry(k.clone()).or_insert(0.0) += v;
        }
    }
}

/// The resistance every Awakened body has at `level`: a fifth at 61, half at 80, seven tenths
/// at 100.
pub fn resistance(being: Being, level: u32) -> f32 {
    match being {
        Being::Human => 0.0,
        Being::Awakened => 0.2 + 0.3 * (level.saturating_sub(61) as f32 / 19.0).min(1.0),
        Being::Ascendant => 0.5 + 0.2 * (level.saturating_sub(81) as f32 / 19.0).min(1.0),
    }
}

/// The powers on for a body: its road's gift and price once Awakened, its domain early and late
/// once Ascendant, the level's resistance, and `inside` its own Sovereignty, the domain's law.
pub fn powers_for(
    records: &RpgRecords,
    b: &Beyond,
    being: Being,
    level: u32,
    inside: bool,
) -> BTreeMap<String, f32> {
    let mut out = BTreeMap::new();
    if being == Being::Human {
        return out;
    }
    if let Some(r) = records.roads.get(&b.road) {
        add_powers(&mut out, &r.gift_powers);
        add_powers(&mut out, &r.price_powers);
    }
    let r = resistance(being, level);
    if r > 0.0 {
        *out.entry("resist_all".into()).or_insert(0.0) += r;
    }
    if being == Being::Ascendant
        && let Some(d) = records.domains.get(&b.domain)
    {
        add_powers(&mut out, &d.early_powers);
        if level >= LATE_AT || inside {
            add_powers(&mut out, &d.late_powers);
        }
        if inside {
            add_powers(&mut out, &sovereign_powers(&d.id));
        }
    }
    out
}

/// What a Sovereignty of `domain` adds inside it, past the domain's late powers.
pub fn sovereign_powers(domain: &str) -> BTreeMap<String, f32> {
    let list: &[(&str, f32)] = match domain {
        "trespass" => &[("opens_locks", 1.0), ("no_trespass", 1.0)],
        "possession" => &[("claims_unattended", 1.0)],
        "severance" => &[("law_forgets", 1.0)],
        "the_hunt" => &[("all_quarry", 1.0)],
        "making" => &[("making_tier", 1.0)],
        "endurance" => &[("unfalling", 1.0)],
        _ => &[],
    };
    list.iter().map(|(k, v)| (k.to_string(), *v)).collect()
}

/// The powers on for `who` now (empty for a body that never went past the limit).
pub fn powers_of(world: &World, who: Entity) -> BTreeMap<String, f32> {
    world
        .get::<Beyond>(who)
        .map(|b| b.powers.clone())
        .unwrap_or_default()
}

/// Whether `who` holds `key` now.
pub fn has_power(world: &World, who: Entity, key: &str) -> bool {
    world.get::<Beyond>(who).is_some_and(|b| b.has(key))
}

fn level_being(world: &World, e: Entity) -> (u32, Being) {
    world
        .get::<Progress>(e)
        .map_or((1, Being::Human), |p| (p.level, p.being))
}

fn now_h(world: &World) -> f64 {
    world
        .get_resource::<GameClock>()
        .map_or(0.0, |c| c.total_hours())
}

fn at_of(world: &World, e: Entity) -> DVec3 {
    world
        .get::<Transform>(e)
        .map_or(DVec3::ZERO, |t| t.translation)
}

fn story(world: &mut World, kind: &str, who: Entity, item: &str, amount: f64) {
    world.write_message(StoryEvent {
        kind: kind.into(),
        actor: Some(who),
        target: None,
        item: item.into(),
        place: String::new(),
        amount,
    });
}

fn moment(world: &mut World, who: Entity, what: &str, id: &str, at: DVec3) {
    world.write_message(BeyondMoment {
        who,
        what: what.into(),
        id: id.into(),
        at,
    });
}

/// Trespass: opens `target`'s lock for `who` if their domain lets them (`opens_locks`). The
/// game calls it where a lock stops the player; the rules' own containers ask it too.
pub fn trespass(world: &mut World, who: Entity, target: Entity) -> bool {
    if !has_power(world, who, "opens_locks") {
        return false;
    }
    let owner = crate::thievery::lock_on(world, target).and_then(|l| l.owner);
    crate::thievery::open_lock(world, target);
    world.resource_mut::<RpgEvents>().push(RpgEvent::Unlocked {
        who,
        target,
        how: "trespass".into(),
        owner,
    });
    let at = at_of(world, target);
    moment(world, who, "trespass", "", at);
    true
}

/// Awakens `e` by `road` (checked by the caller): the gift's attributes, the story told.
fn awaken(world: &mut World, e: Entity, road: &RoadDef) {
    let now = now_h(world);
    if let Some(mut p) = world.get_mut::<Progress>(e) {
        p.being = Being::Awakened;
    }
    let extra = road.gift_powers.get("attributes").copied().unwrap_or(0.0) as i32;
    if extra > 0
        && let Some(mut a) = world.get_mut::<Attributes>(e)
    {
        let cap = Being::Awakened.attribute_cap();
        for name in Attributes::NAMES {
            if let Some(v) = a.get_mut(name) {
                *v = (*v + extra).min(cap);
            }
        }
    }
    let mut b = world.get::<Beyond>(e).cloned().unwrap_or_default();
    b.road = road.id.clone();
    b.awakened_h = now;
    b.surge_in = SURGE_S[0];
    world.entity_mut(e).insert(b);
    story(world, "awakened", e, &road.id, 0.0);
    let at = at_of(world, e);
    moment(world, e, "awakened", &road.id, at);
    bump(world);
}

/// The next surge's wait, s, from the hour (no dice of its own to save).
fn next_surge(now: f64, n: u32) -> f32 {
    let x = ((now * 7919.0 + f64::from(n) * 104_729.0).sin() * 43_758.545)
        .fract()
        .abs() as f32;
    SURGE_S[0] + (SURGE_S[1] - SURGE_S[0]) * x
}

// ---------------------------------------------------------------- systems

/// Keeps each body's powers, its fight, its Sovereignty and its surges (`Update`).
pub fn keep(world: &mut World) {
    let dt = world.resource::<Time>().delta_secs().clamp(0.0, 0.25);
    let real_dt = world.resource::<Time>().real_delta_secs().clamp(0.0, 0.25);
    let now = now_h(world);
    let bodies: Vec<Entity> = world
        .query_filtered::<Entity, With<Beyond>>()
        .iter(world)
        .collect();
    let foes: Vec<DVec3> = world
        .query_filtered::<(&Transform, &Vitals), With<crate::foes::FoeLevel>>()
        .iter(world)
        .filter(|(_, v)| !v.down)
        .map(|(t, _)| t.translation)
        .collect();
    for e in bodies {
        let (level, being) = level_being(world, e);
        let at = at_of(world, e);
        let Some(mut b) = world.get::<Beyond>(e).cloned() else {
            continue;
        };
        let was = b.clone();
        // The Sovereignty ends at dawn.
        if b.sovereignty.as_ref().is_some_and(|s| now >= s.until_h) {
            b.sovereignty = None;
            story(world, "sovereignty_ended", e, &b.domain.clone(), 0.0);
            moment(world, e, "sovereignty_ended", &b.domain.clone(), at);
        }
        let inside = b.sovereignty.as_ref().is_some_and(|s| s.holds(at));
        let powers = {
            let records = world.resource::<RpgRecords>();
            powers_for(records, &b, being, level, inside)
        };
        b.powers = powers;
        // The fight: a foe near, or one was a moment ago.
        let near = foes.iter().any(|f| f.distance(at) <= FIGHT_M);
        if near {
            b.calm_s = 0.0;
            b.fighting = true;
        } else if b.fighting {
            b.calm_s += dt;
            if b.calm_s >= CALM_S {
                b.fighting = false;
            }
        }
        b.unbroken_s = (b.unbroken_s - dt).max(0.0);
        for left in b.resting.values_mut() {
            *left -= real_dt;
        }
        b.resting.retain(|_, s| *s > 0.0);
        // Endurance's toll, paid when the fight is over: half of what it kept off, never the
        // last breath.
        let mut pay = 0.0;
        if !b.fighting && b.toll > 0.0 {
            pay = b.toll * 0.5;
            b.toll = 0.0;
        }
        // Wounds closing as you fight.
        let regen = if b.fighting {
            b.bonus("fight_regen")
        } else {
            0.0
        };
        if (pay > 0.0 || regen > 0.0)
            && let Some(mut v) = world.get_mut::<Vitals>(e)
            && !v.down
        {
            let top = v.max_health;
            v.health = (v.health + regen * top * dt - pay).clamp(1.0, top);
        }
        // Surges, uncontrolled, in the first levels Awakened.
        let mut surge = false;
        if being == Being::Awakened && (61..=65).contains(&level) && b.fighting {
            b.surge_in -= dt;
            if b.surge_in <= 0.0 {
                surge = true;
                b.surge_in = next_surge(now, level);
            }
        }
        if b != was {
            world.entity_mut(e).insert(b.clone());
        }
        if surge {
            surge_from(world, e, at, level, &b.road);
        }
        hunt(world, e, &b, at);
    }
}

/// A surge: what stands near is thrown back and hurt; the story and the game hear of it.
fn surge_from(world: &mut World, e: Entity, at: DVec3, level: u32, road: &str) {
    let near: Vec<(Entity, DVec3)> = world
        .query_filtered::<(Entity, &Transform), With<Vitals>>()
        .iter(world)
        .filter(|(o, t)| *o != e && t.translation.distance(at) <= SURGE_M)
        .map(|(o, t)| (o, t.translation))
        .collect();
    let amount = 10.0 + 0.8 * level as f32;
    for (o, p) in near {
        let out = (p - at).as_vec3();
        let dir = Vec3::new(out.x, 0.0, out.z).normalize_or(Vec3::X);
        world.write_message(engine_world::DamageEvent {
            target: o,
            amount,
            kind: engine_world::DamageKind::Blunt,
            point: p,
            impulse: (dir + Vec3::Y * 0.35) * 7.0,
            source: Some(e),
        });
    }
    story(world, "surge", e, road, f64::from(amount));
    moment(world, e, "surge", road, at);
}

/// The Hunt: a quarry slowed near its hunter (late), let go when far or gone.
fn hunt(world: &mut World, e: Entity, b: &Beyond, at: DVec3) {
    let Some(q) = b.quarry else { return };
    let Ok(qe) = world.get_entity(q) else {
        if let Some(mut bb) = world.get_mut::<Beyond>(e) {
            bb.quarry = None;
        }
        return;
    };
    let qat = qe.get::<Transform>().map_or(at, |t| t.translation);
    let slow = b.scale("quarry_slow_scale");
    let want = (slow < 1.0 && qat.distance(at) <= QUARRY_SLOW_M).then_some(slow);
    let have = world.get::<LocalTimeScale>(q).map(|l| l.factor);
    match (want, have) {
        (Some(f), h) if h != Some(f) => {
            world.entity_mut(q).insert(LocalTimeScale {
                factor: f,
                ignore_world_dilation: false,
            });
        }
        (None, Some(h)) if (h - slow).abs() < 1e-4 => {
            world.entity_mut(q).remove::<LocalTimeScale>();
        }
        _ => {}
    }
}

// ---------------------------------------------------------------- calls

fn beyond_json(world: &World, e: Entity) -> Value {
    let records = world.resource::<RpgRecords>();
    let (level, being) = level_being(world, e);
    let b = world.get::<Beyond>(e).cloned().unwrap_or_default();
    let road = records.roads.get(&b.road);
    let domain = records.domains.get(&b.domain);
    let path_of = |d: &DomainDef| d.path.clone();
    json!({
        "being": format!("{being:?}").to_lowercase(),
        "level": level,
        "road": road.map(|r| json!({"id": r.id, "name": r.name, "gift": r.gift,
            "gift_text": r.gift_text, "price": r.price, "price_text": r.price_text,
            "awakened_h": b.awakened_h})),
        "domain": domain.map(|d| json!({"id": d.id, "name": d.name, "path": path_of(d),
            "early": d.early, "late": d.late, "late_at": LATE_AT, "late_on": level >= LATE_AT,
            "sovereignty": d.sovereignty, "claim": b.claim, "ascended_h": b.ascended_h})),
        "powers": b.powers,
        "fighting": b.fighting,
        "sovereignty": b.sovereignty,
        "techniques": b.techniques,
        "roads": records.roads.values().map(|r| json!({"id": r.id, "name": r.name,
            "catalyst": r.catalyst, "where": r.found, "gift": r.gift, "price": r.price}))
            .collect::<Vec<_>>(),
        "domains": records.domains.values().map(|d| json!({"id": d.id, "name": d.name,
            "path": d.path, "concepts": d.concepts, "early": d.early, "late": d.late}))
            .collect::<Vec<_>>(),
    })
}

fn force(args: &Value) -> bool {
    args.get("force").and_then(Value::as_bool).unwrap_or(false)
}

fn api_awaken(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let (level, being) = level_being(world, e);
    if let Some(state) = args.get("state").and_then(Value::as_str) {
        // The plain state change scripts and tests have always used.
        let state = match state {
            "awakened" => Being::Awakened,
            "ascendant" => Being::Ascendant,
            "human" => Being::Human,
            s => return Err(format!("no state '{s}'")),
        };
        let mut p = world.get::<Progress>(e).cloned().ok_or("no character")?;
        p.being = state;
        world.entity_mut(e).insert(p);
        bump(world);
        return Ok(json!({"ok": true}));
    }
    let id = arg_str(&args, "road")?.to_string();
    let road = world
        .resource::<RpgRecords>()
        .roads
        .get(&id)
        .cloned()
        .ok_or_else(|| format!("no road '{id}'"))?;
    if being != Being::Human {
        return Ok(json!({"ok": false, "why": "already past the human limit"}));
    }
    if level < AWAKEN_AT && !force(&args) {
        return Ok(json!({"ok": false,
            "why": format!("the human limit is level {AWAKEN_AT}; this body is {level}")}));
    }
    awaken(world, e, &road);
    Ok(json!({"ok": true, "road": id, "gift": road.gift, "price": road.price}))
}

fn api_ascend(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let (level, being) = level_being(world, e);
    let id = arg_str(&args, "domain")?.to_string();
    let domain = world
        .resource::<RpgRecords>()
        .domains
        .get(&id)
        .cloned()
        .ok_or_else(|| format!("no domain '{id}'"))?;
    if being != Being::Awakened {
        return Ok(json!({"ok": false, "why": if being == Being::Human {
            "Awaken first" } else { "already Ascendant" }}));
    }
    if level < ASCEND_AT && !force(&args) {
        return Ok(json!({"ok": false,
            "why": format!("the Awakened limit is level {ASCEND_AT}; this body is {level}")}));
    }
    let claim = args
        .get("claim")
        .and_then(Value::as_str)
        .unwrap_or("domain")
        .to_string();
    let now = now_h(world);
    if let Some(mut p) = world.get_mut::<Progress>(e) {
        p.being = Being::Ascendant;
    }
    let mut b = world.get::<Beyond>(e).cloned().unwrap_or_default();
    b.domain = id.clone();
    b.claim = claim;
    b.ascended_h = now;
    world.entity_mut(e).insert(b);
    story(world, "ascended", e, &id, 0.0);
    let at = at_of(world, e);
    moment(world, e, "ascended", &id, at);
    bump(world);
    Ok(json!({"ok": true, "domain": id, "early": domain.early, "late": domain.late}))
}

fn api_sovereignty(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let (level, being) = level_being(world, e);
    let b = world.get::<Beyond>(e).cloned().unwrap_or_default();
    if being != Being::Ascendant || b.domain.is_empty() {
        return Ok(json!({"ok": false, "why": "only an Ascendant holds a Sovereignty"}));
    }
    if level < SOVEREIGN_AT && !force(&args) {
        return Ok(json!({"ok": false,
            "why": format!("a Sovereignty comes at the height of a domain (level {SOVEREIGN_AT})")}));
    }
    if b.sovereignty.is_some() {
        return Ok(json!({"ok": false, "why": "your Sovereignty already holds until dawn"}));
    }
    let clock = world.get_resource::<GameClock>().cloned();
    let now = clock.as_ref().map_or(0.0, |c| c.total_hours());
    let until = now + clock.as_ref().map_or(12.0, |c| c.hours_until(DAWN_H));
    let at = at_of(world, e);
    let s = Sovereignty {
        at: at.to_array(),
        radius: SOVEREIGN_M,
        until_h: until,
    };
    let domain = b.domain.clone();
    if let Some(mut bb) = world.get_mut::<Beyond>(e) {
        bb.sovereignty = Some(s.clone());
    }
    story(world, "sovereignty", e, &domain, f64::from(SOVEREIGN_M));
    moment(world, e, "sovereignty", &domain, at);
    bump(world);
    Ok(json!({"ok": true, "domain": domain, "until_h": until, "radius": SOVEREIGN_M}))
}

fn api_mark(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    if !has_power(world, e, "call_marked") {
        return Ok(json!({"ok": false, "why": "only Possession marks things to call"}));
    }
    let target =
        engine_core::registry::resolve_entity(world, args.get("target").ok_or("'target' needed")?)?;
    if world.get::<crate::world::WorldItem>(target).is_none() {
        return Ok(json!({"ok": false, "why": "only a thing lying in the world can be marked"}));
    }
    let mut b = world.get::<Beyond>(e).cloned().unwrap_or_default();
    b.marked.retain(|m| *m != target);
    b.marked.push(target);
    if b.marked.len() > MARKS {
        b.marked.remove(0);
    }
    let n = b.marked.len();
    world.entity_mut(e).insert(b);
    Ok(json!({"ok": true, "marked": n}))
}

fn api_call(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let Some(b) = world.get::<Beyond>(e).cloned() else {
        return Ok(json!({"ok": false, "why": "nothing answers your call"}));
    };
    if !b.has("call_marked") {
        return Ok(json!({"ok": false, "why": "only Possession calls things to the hand"}));
    }
    let at = at_of(world, e);
    let mut things: Vec<Entity> = b
        .marked
        .iter()
        .copied()
        .filter(|m| world.get::<crate::world::WorldItem>(*m).is_some())
        .collect();
    // Inside a Sovereignty of Possession, whatever lies about near you answers too.
    if b.has("claims_unattended") {
        let near: Vec<Entity> = world
            .query::<(Entity, &crate::world::WorldItem, &Transform)>()
            .iter(world)
            .filter(|(_, _, t)| t.translation.distance(at) <= 12.0)
            .map(|(x, ..)| x)
            .take(12)
            .collect();
        for x in near {
            if !things.contains(&x) {
                things.push(x);
            }
        }
    }
    let mut names = Vec::new();
    for t in &things {
        let from = at_of(world, *t);
        if let Some(w) = world.get::<crate::world::WorldItem>(*t) {
            names.push(w.item.clone());
        }
        moment(world, e, "called", "", from);
        world.write_message(engine_world::interact::Interact {
            actor: e,
            target: *t,
            from: at,
        });
    }
    if let Some(mut bb) = world.get_mut::<Beyond>(e) {
        bb.marked.retain(|m| !things.contains(m));
    }
    Ok(json!({"ok": true, "called": names}))
}

fn api_sever(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let reach = world
        .get::<Beyond>(e)
        .map_or(0.0, |b| b.bonus("sever_at_m"));
    if reach <= 0.0 {
        return Ok(json!({"ok": false, "why": "only Severance cuts at a distance"}));
    }
    let target =
        engine_core::registry::resolve_entity(world, args.get("target").ok_or("'target' needed")?)?;
    let at = at_of(world, e);
    let there = at_of(world, target);
    if there.distance(at) > f64::from(reach) {
        return Ok(json!({"ok": false, "why": format!("too far: you cut at {reach} m")}));
    }
    let locked = crate::thievery::lock_on(world, target).is_some_and(|l| l.locked);
    if !locked {
        return Ok(json!({"ok": false, "why": "nothing there to cut"}));
    }
    let owner = crate::thievery::lock_on(world, target).and_then(|l| l.owner);
    crate::thievery::open_lock(world, target);
    world.resource_mut::<RpgEvents>().push(RpgEvent::Unlocked {
        who: e,
        target,
        how: "severed".into(),
        owner,
    });
    moment(world, e, "severed", "", there);
    bump(world);
    Ok(json!({"ok": true}))
}

fn api_hunt(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    if !has_power(world, e, "quarry_known") {
        return Ok(json!({"ok": false, "why": "only the Hunt keeps a quarry's trail"}));
    }
    let quarry = match args.get("target") {
        None | Some(Value::Null) => None,
        Some(v) => Some(engine_core::registry::resolve_entity(world, v)?),
    };
    let old = world.get::<Beyond>(e).and_then(|b| b.quarry);
    if let Some(o) = old
        && Some(o) != quarry
        && world.get::<LocalTimeScale>(o).is_some()
    {
        world.entity_mut(o).remove::<LocalTimeScale>();
    }
    if let Some(mut b) = world.get_mut::<Beyond>(e) {
        b.quarry = quarry;
    }
    if let Some(q) = quarry {
        let at = at_of(world, q);
        moment(world, e, "hunt", "", at);
    }
    Ok(json!({"ok": true}))
}

fn api_quarry(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let Some(b) = world.get::<Beyond>(e).cloned() else {
        return Ok(json!({"quarry": []}));
    };
    let at = at_of(world, e);
    let mut list: Vec<Entity> = b.quarry.into_iter().collect();
    // Inside a Sovereignty of the Hunt, everyone in it is quarry.
    if b.has("all_quarry")
        && let Some(s) = &b.sovereignty
    {
        let inside: Vec<Entity> = world
            .query_filtered::<(Entity, &Transform), With<Vitals>>()
            .iter(world)
            .filter(|(o, t)| *o != e && s.holds(t.translation))
            .map(|(o, _)| o)
            .collect();
        list.extend(inside.into_iter().filter(|o| Some(*o) != b.quarry));
    }
    let out: Vec<Value> = list
        .iter()
        .filter(|q| world.get_entity(**q).is_ok())
        .map(|q| {
            let p = at_of(world, *q);
            json!({"who": q.to_bits(), "at": p.to_array(), "distance": p.distance(at)})
        })
        .collect();
    Ok(json!({"quarry": out}))
}

fn api_name_technique(world: &mut World, args: Value) -> Result<Value, String> {
    let e = who(world, &args)?;
    let (_, being) = level_being(world, e);
    if being != Being::Ascendant {
        return Ok(json!({"ok": false, "why": "signature techniques are an Ascendant's"}));
    }
    let name = arg_str(&args, "name")?.trim().to_string();
    let kind = arg_str(&args, "kind")?.to_string();
    if name.is_empty() || name.len() > 40 {
        return Err("a technique's name is 1 to 40 letters".into());
    }
    if !TECHNIQUES.iter().any(|(k, _)| *k == kind) {
        return Err(format!("no technique kind '{kind}'"));
    }
    let mut b = world.get::<Beyond>(e).cloned().unwrap_or_default();
    if b.techniques.iter().any(|t| t.name == name) {
        return Ok(json!({"ok": false, "why": "you have a technique by that name"}));
    }
    if b.techniques.len() >= 3 {
        return Ok(json!({"ok": false, "why": "three techniques are all one legend holds"}));
    }
    b.techniques.push(Technique {
        name: name.clone(),
        kind,
        seen: 0,
        used: 0,
    });
    world.entity_mut(e).insert(b);
    bump(world);
    Ok(json!({"ok": true, "name": name}))
}

/// Uses `name`: its effect, and everyone near who saw it remembers.
pub fn use_technique(world: &mut World, e: Entity, name: &str) -> Result<Value, String> {
    let Some(mut b) = world.get::<Beyond>(e).cloned() else {
        return Err("no techniques".into());
    };
    let Some(i) = b.techniques.iter().position(|t| t.name == name) else {
        return Err(format!("no technique '{name}'"));
    };
    if let Some(left) = b.resting.get(name) {
        return Ok(json!({"ok": false, "why": format!("{name} rests {left:.0} s more")}));
    }
    let kind = b.techniques[i].kind.clone();
    let at = at_of(world, e);
    let seen = world
        .query_filtered::<(Entity, &Transform), With<Vitals>>()
        .iter(world)
        .filter(|(o, t)| *o != e && t.translation.distance(at) <= WITNESS_M)
        .count() as u32;
    match kind.as_str() {
        "sever_moment" => {
            world
                .resource_mut::<TimeDilation>()
                .pulse(format!("technique:{name}"), 0.12, 3.0);
        }
        "unbroken" => b.unbroken_s = 10.0,
        _ => {}
    }
    b.techniques[i].used += 1;
    b.techniques[i].seen += seen;
    b.resting.insert(name.to_string(), TECHNIQUE_REST_S);
    world.entity_mut(e).insert(b);
    story(world, "technique", e, name, f64::from(seen));
    moment(world, e, "technique", &kind, at);
    bump(world);
    Ok(json!({"ok": true, "kind": kind, "seen": seen}))
}

/// Problems with the roads and domains.
pub fn check(records: &RpgRecords) -> Vec<String> {
    let mut out = Vec::new();
    if !records.roads.is_empty() && records.roads.len() < 8 {
        out.push(format!(
            "awakening roads: {} of the wiki's 8",
            records.roads.len()
        ));
    }
    for d in records.domains.values() {
        if d.early_powers.is_empty() {
            out.push(format!("domain '{}': no early powers", d.id));
        }
    }
    out
}

pub fn register(app: &mut App) {
    use engine_world::SaveAppExt;
    app.add_message::<BeyondMoment>();
    app.register_component::<Beyond>(
        "Past the human limit: the road Awakened by, the domain claimed, the Sovereignty \
         (until dawn) and the signature techniques; powers: what is on now.",
    )
    .save_component::<Beyond>();
    app.add_systems(Update, keep);
    app.register_api(
        "rpg.beyond",
        "Where the player stands past the human limit: {being, level, road {gift, price..}, \
         domain {early, late, late_on, sovereignty..}, powers, fighting, sovereignty, \
         techniques, roads [..], domains [..]}.",
        "{}",
        |world, args| {
            let e = who(world, &args)?;
            Ok(beyond_json(world, e))
        },
    )
    .register_api(
        "rpg.awaken",
        "Crosses the human limit (a major quest's end): {road} (an awakening_road: its gift \
         and price; from level 60, force: true for a story's exception) -> {ok, gift, price}. \
         The old {state: awakened | ascendant | human} still sets the state alone.",
        r#"{"road": "the_return"}"#,
        api_awaken,
    )
    .register_api(
        "rpg.ascend",
        "Ascends an Awakened body (level 80; force: true for a story's exception): {domain, \
         claim: legend | domain | principle | the story's words} -> {ok, early, late}.",
        r#"{"domain": "trespass", "claim": "legend"}"#,
        api_ascend,
    )
    .register_api(
        "rpg.sovereignty",
        "An Ascendant at a domain's height (level 96) declares a Sovereignty: sixty metres \
         round them, until dawn, where the domain's law is the world's. -> {ok, until_h}.",
        "{}",
        api_sovereignty,
    )
    .register_api(
        "rpg.mark",
        "Possession: marks a thing lying in the world to call later: {target} -> {ok, marked}.",
        r#"{"target": 4294967297}"#,
        api_mark,
    )
    .register_api(
        "rpg.call_marked",
        "Possession: every marked thing comes to the hand (inside a Sovereignty of Possession, \
         whatever lies about near you too) -> {ok, called: [items]}.",
        "{}",
        api_call,
    )
    .register_api(
        "rpg.sever",
        "Severance: cuts a lock at a distance: {target} -> {ok}.",
        r#"{"target": 4294967297}"#,
        api_sever,
    )
    .register_api(
        "rpg.hunt",
        "The Hunt: makes a body your quarry (its trail always in sight; late, it slows near \
         you): {target | null} -> {ok}.",
        r#"{"target": 4294967297}"#,
        api_hunt,
    )
    .register_api(
        "rpg.quarry",
        "Where your quarry is (inside a Sovereignty of the Hunt, everyone in it): {quarry: \
         [{who, at, distance}]}.",
        "{}",
        api_quarry,
    )
    .register_api(
        "rpg.name_technique",
        "An Ascendant names a signature technique: {name, kind: empty_vault | sever_moment | \
         unbroken} -> {ok}. Three at most.",
        r#"{"name": "King's Empty Vault", "kind": "empty_vault"}"#,
        api_name_technique,
    )
    .register_api(
        "rpg.use_technique",
        "Uses a signature technique by name -> {ok, kind, seen} (everyone near remembers it; \
         it rests 45 s).",
        r#"{"name": "King's Empty Vault"}"#,
        |world, args| {
            let e = who(world, &args)?;
            let name = arg_str(&args, "name")?.to_string();
            use_technique(world, e, &name)
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_roads_and_domains_come_from_the_wiki_and_hold_together() {
        let r = RpgRecords::base();
        assert!(check(&r).is_empty(), "{:?}", check(&r));
        assert_eq!(r.roads.len(), 8);
        assert_eq!(r.domains.len(), 6);
        let ret = &r.roads["the_return"];
        assert!(ret.catalyst.contains("death") || !ret.found.is_empty());
        assert_eq!(ret.gift_powers.get("cheat_death"), Some(&1.0));
        let t = &r.domains["trespass"];
        assert_eq!(t.path, "Thief");
        assert!(t.concepts.iter().any(|c| c == "Trespass"));
        assert!(t.early.starts_with("Walk into sealed places"));
    }

    #[test]
    fn powers_come_from_the_road_the_level_and_the_domain() {
        let r = RpgRecords::base();
        let mut b = Beyond {
            road: "the_forbidden_change".into(),
            ..Default::default()
        };
        assert!(powers_for(&r, &b, Being::Human, 60, false).is_empty());
        let p = powers_for(&r, &b, Being::Awakened, 61, false);
        assert!((p["resist_all"] - 0.2).abs() < 1e-5);
        assert_eq!(p["drain"], 0.2);
        b.powers = p;
        // Fire knows what you are: resisted a fifth, then half again.
        assert!((b.taken(engine_world::DamageKind::Fire) - 0.8 * 1.5).abs() < 1e-5);
        assert_eq!(b.taken(engine_world::DamageKind::Slash), 1.0);
        b.domain = "endurance".into();
        let early = powers_for(&r, &b, Being::Ascendant, 85, false);
        assert!(early.contains_key("fight_regen") && !early.contains_key("unfalling"));
        let late = powers_for(&r, &b, Being::Ascendant, 92, false);
        assert!(late.contains_key("unfalling"));
        // Inside its Sovereignty the domain's late law holds at any level.
        let inside = powers_for(&r, &b, Being::Ascendant, 85, true);
        assert!(inside.contains_key("unfalling"));
        assert!(resistance(Being::Ascendant, 100) > resistance(Being::Awakened, 80));
    }
}
