//! Bouts: fights that end before anyone dies (Round 50, research §55).
//!
//! A bout is a fight with a referee: the fighters fight as they always do (NPC AI's fighters,
//! the player's own combat), and the story watches the blows between them and calls it, as a
//! referee does. After Skyrim's brawls (fists only; a weapon or a spell forfeits), Kingdom
//! Come: Deliverance's tourney (no leaving the ring, no striking one who has yielded), the
//! holmgang (it "would normally end on the first blood"; stepping out of the borders forfeits)
//! and the German Fechtschulen's bouts "to the first red bloom".
//!
//! * **The rules** ([`Rules`]): `fists` (a blade or a spell from the player is a foul), `first
//!   blood` (the first cut ends it, either way; a spell is a foul) and `yield` (anything goes
//!   until one gives up). In all of them a blow before the call ("Fight!"), or at one who has
//!   yielded, is a foul ([`CALL_GRACE_S`] for a blow already swung), and leaving the ring
//!   ([`LEAVE_S`] outside it) forfeits. A foul loses the bout, and the referee remembers it.
//! * **Nobody dies.** An NPC fighter yields before a blow could kill them: once their health
//!   is under a quarter ([`YIELD_AT`]), or under the hardest blow they have taken so far
//!   ([`HARDEST_MARGIN`] of it), they are calmed and held at their mark, on their knees (the
//!   animation module's `surrender`). The player loses when the RPG puts them down (the
//!   opponent is marked a duellist, its `Foe`, so going down is the RPG's lost bout, not a
//!   robbery), when cut first in a first-blood bout, or by giving up ([`yield_bout`]). A fighter
//!   killed all the same ends the bout with no winner ([`How::Killed`]).
//! * **The story told.** The bout's facts (`won_fact`, `lost_fact`; by default
//!   `bout_<id>_won` and `bout_<id>_lost`: a loss at once, a win once the ring is cleared,
//!   [`AFTER_S`] after the call with no foul, so a quest doesn't move on past one), story events `bout_start` and `bout_over` (the
//!   winner the actor, the loser the target, the item `bout.<how>`), and the referee's calls
//!   said over their head (`dialogue/shared/bout.yarn`, a node per [`How`]). A bout lost can be
//!   fought again ([`again`]: the opponent rested to full health first).
//!
//! `story.bout` starts one (a quest stage's `do` row, or Yarn's `<<bout_again>>`), and Yarn and
//! conditions ask after them: `bout_on()`, `bout_how(id)`, `bout_won(id)`, `bout_lost(id)`,
//! `bout_opponent()`, `bout_can_again()`, `bout_fouls()`.

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_core::registry::{ApiRegistry, TypeRegistry, call_api};
use engine_world::animation::AnimationParams;
use engine_world::{DamageEvent, DamageKind, Died, MindEffect, MindKind, StoryEvent};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::quest_world::{game_hours, player, pos_of};

/// The ring's radius when the bout doesn't say (meters).
pub const RING_M: f64 = 10.0;
/// Seconds from both fighters being in the ring to the call ("Fight!").
pub const READY_S: f64 = 3.0;
/// Seconds outside the ring before it counts as leaving it.
pub const LEAVE_S: f64 = 3.0;
/// An NPC fighter yields at this share of their health...
pub const YIELD_AT: f32 = 0.25;
/// ...or once their health is under this much of the hardest blow they have taken.
pub const HARDEST_MARGIN: f32 = 1.25;
/// A blow this soon after the call was already swung: no foul (s).
pub const CALL_GRACE_S: f64 = 1.0;
/// The referee watches for a blow at the one who yielded this long after the call, and only
/// then is a win the player's for good (its fact set: the ring cleared) (s).
pub const AFTER_S: f64 = 5.0;
/// How long the one held after a bout stays calm, and how often it is calmed again while it
/// waits at its mark (s).
pub const HOLD_S: f32 = 120.0;
pub const RECALM_S: f64 = 60.0;
/// The referee's calls.
pub const BOUT_FILE: &str = "dialogue/shared/bout";
/// Bouts remembered.
const KEEP: usize = 32;

/// What ends a bout, besides yielding, leaving the ring and fouls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rules {
    /// Fists only: a blade or a spell from the player is a foul. Ends when one yields.
    #[default]
    Fists,
    /// Blades, to the first cut (Slash, Pierce, a shot), either way. A spell is a foul.
    FirstBlood,
    /// Anything goes, until one yields.
    Yield,
}

impl Rules {
    pub fn name(self) -> &'static str {
        match self {
            Rules::Fists => "fists",
            Rules::FirstBlood => "first_blood",
            Rules::Yield => "yield",
        }
    }

    pub fn from_name(s: &str) -> Option<Rules> {
        Some(match s {
            "fists" | "brawl" => Rules::Fists,
            "first_blood" | "blades" | "first blood" => Rules::FirstBlood,
            "yield" | "anything" | "anything_goes" => Rules::Yield,
            _ => return None,
        })
    }
}

/// How a bout ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// The opponent yielded (beaten to it).
    Yielded,
    /// The player drew first blood.
    FirstBlood,
    /// The opponent ran from the ring.
    Fled,
    /// The RPG put the player down.
    Beaten,
    /// The opponent drew first blood.
    Cut,
    /// The player yielded.
    GaveUp,
    /// The player left the ring.
    Left,
    /// A blade in a fist fight.
    FoulBlade,
    /// A spell where spells are barred.
    FoulSpell,
    /// A blow at one who had yielded.
    FoulYielded,
    /// A blow before the call.
    FoulEarly,
    /// Someone died: no one won.
    Killed,
    /// Called off (the API, the opponent gone).
    Stopped,
}

impl How {
    pub fn name(self) -> &'static str {
        match self {
            How::Yielded => "yielded",
            How::FirstBlood => "first_blood",
            How::Fled => "fled",
            How::Beaten => "beaten",
            How::Cut => "cut",
            How::GaveUp => "gave_up",
            How::Left => "left",
            How::FoulBlade => "foul_blade",
            How::FoulSpell => "foul_spell",
            How::FoulYielded => "foul_yielded",
            How::FoulEarly => "foul_early",
            How::Killed => "killed",
            How::Stopped => "stopped",
        }
    }

    /// Whether the player won it (None: no one did).
    pub fn won(self) -> Option<bool> {
        match self {
            How::Yielded | How::FirstBlood | How::Fled => Some(true),
            How::Killed | How::Stopped => None,
            _ => Some(false),
        }
    }

    pub fn foul(self) -> bool {
        matches!(
            self,
            How::FoulBlade | How::FoulSpell | How::FoulYielded | How::FoulEarly
        )
    }

    /// The referee's call (a node of [`BOUT_FILE`]).
    pub fn node(self) -> &'static str {
        match self {
            How::Yielded => "Yielded",
            How::FirstBlood => "FirstBlood",
            How::Fled => "Fled",
            How::Beaten => "Beaten",
            How::Cut => "Cut",
            How::GaveUp => "GaveUp",
            How::Left => "Left",
            How::FoulBlade => "FoulBlade",
            How::FoulSpell => "FoulSpell",
            How::FoulYielded => "FoulYielded",
            How::FoulEarly => "FoulEarly",
            How::Killed => "Killed",
            How::Stopped => "Stopped",
        }
    }
}

/// A bout as it was asked for (`story.bout`): kept to fight it again.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BoutDef {
    pub id: String,
    /// The opponent's name.
    pub with: String,
    pub rules: Rules,
    /// Who calls it (their name; "" for no one).
    pub referee: String,
    /// The ring's middle; else the referee's place, else the opponent's.
    pub at: Option<[f64; 3]>,
    /// The ring's radius (meters).
    pub ring: f64,
    /// The place it is fought at, by name (the story events' place).
    pub place: String,
    pub won_fact: String,
    pub lost_fact: String,
}

impl BoutDef {
    fn ring_m(&self) -> f64 {
        if self.ring > 0.0 { self.ring } else { RING_M }
    }
}

/// Where a bout is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    /// Waiting for both fighters to be in the ring.
    Waiting,
    /// Both in the ring; the call comes [`READY_S`] after `since`.
    Ready { since: f64 },
    /// Fighting since the call.
    Fight { since: f64 },
    /// Called at `at`; the one held waits at their mark.
    Over { at: f64, how: How },
}

/// The bout going on (not saved: a bout broken off by a load is fought again).
#[derive(Clone, Debug)]
pub struct Bout {
    pub def: BoutDef,
    pub opponent: Option<Entity>,
    pub centre: Option<DVec3>,
    /// Where the opponent waits.
    pub mark: Option<DVec3>,
    pub phase: Phase,
    /// The hardest blow the opponent has taken.
    pub hardest: f32,
    /// The player's blows that landed, and the opponent's.
    pub blows: u32,
    pub taken: u32,
    pub out_since: Option<f64>,
    pub fled_since: Option<f64>,
    pub calmed_at: f64,
    pub tries: u32,
    /// A win made good ([`AFTER_S`] after the call with no foul): its fact is set.
    pub cleared: bool,
}

/// A bout fought.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BoutRecord {
    pub id: String,
    pub with: String,
    pub rules: String,
    pub how: String,
    /// Whether the player won (None: no one did).
    pub won: Option<bool>,
    pub tries: u32,
    pub blows: u32,
    pub taken: u32,
    pub at_h: f64,
}

/// The bouts: the one going on, those fought (saved), the player's fouls (saved).
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Bouts {
    #[serde(skip)]
    pub now: Option<Bout>,
    pub records: Vec<BoutRecord>,
    /// The last bout asked for, to fight again.
    pub last: Option<BoutDef>,
    pub fouls: u32,
    #[serde(skip)]
    pub notes: Vec<String>,
    #[serde(skip)]
    pub version: u64,
    #[serde(skip)]
    damage: MessageCursor<DamageEvent>,
    #[serde(skip)]
    died: MessageCursor<Died>,
    #[serde(skip)]
    story: MessageCursor<StoryEvent>,
    #[serde(skip)]
    minds: MessageCursor<MindEffect>,
}

impl Bouts {
    fn note(&mut self, text: String) {
        engine_core::log::info!(target: "story.bout", "{text}");
        self.notes.push(text);
        if self.notes.len() > 12 {
            self.notes.remove(0);
        }
        self.version += 1;
    }

    /// The latest record of bout `id` ("" for the latest of all).
    pub fn record(&self, id: &str) -> Option<&BoutRecord> {
        self.records
            .iter()
            .rev()
            .find(|r| id.is_empty() || r.id == id)
    }

    /// Whether a bout is being fought (or waited for) now.
    pub fn on(&self) -> bool {
        self.now
            .as_ref()
            .is_some_and(|b| !matches!(b.phase, Phase::Over { .. }))
    }
}

fn now_s(world: &World) -> f64 {
    world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.elapsed_secs_f64())
}

fn has_api(world: &World, name: &str) -> bool {
    world
        .get_resource::<ApiRegistry>()
        .is_some_and(|r| r.get(name).is_some())
}

/// Someone's health, its most and whether they are down: NPC AI's `NpcVitals`, else the RPG's
/// `Vitals` (as the type registry has them).
pub fn health_of(world: &World, e: Entity) -> Option<(f32, f32, bool)> {
    let reg = world.get_resource::<TypeRegistry>()?;
    for (comp, down) in [("NpcVitals", "downed"), ("Vitals", "down")] {
        if let Some(v) = reg.component(comp).and_then(|c| (c.get)(world, e)) {
            let h = v["health"].as_f64()? as f32;
            let max = v["max_health"].as_f64().unwrap_or(100.0) as f32;
            return Some((h, max.max(1.0), v[down].as_bool().unwrap_or(false)));
        }
    }
    None
}

/// Puts a registered component on `e` (the RPG's `Foe`), when the game has it.
fn insert_component(world: &mut World, e: Entity, comp: &str, value: Json) -> bool {
    let Some(insert) = world
        .get_resource::<TypeRegistry>()
        .and_then(|r| r.component(comp))
        .map(|c| c.insert)
    else {
        return false;
    };
    insert(world, e, value).is_ok()
}

fn patch_component(world: &mut World, e: Entity, comp: &str, value: Json) -> bool {
    let Some(patch) = world
        .get_resource::<TypeRegistry>()
        .and_then(|r| r.component(comp))
        .map(|c| c.patch)
    else {
        return false;
    };
    patch(world, e, value).is_ok()
}

fn set_fact(world: &mut World, name: &str, value: Json) {
    if name.is_empty() {
        return;
    }
    world
        .get_resource_or_insert_with(crate::story::StoryFacts::default)
        .set(name, value);
}

fn tell(world: &mut World, ev: StoryEvent) {
    if world.contains_resource::<Messages<StoryEvent>>() {
        world.write_message(ev);
    }
}

/// The referee says a node of [`BOUT_FILE`] over their head (or the one named, `who`).
fn call(world: &mut World, who: &str, node: &str) {
    if who.is_empty() || crate::story::named(world, who).is_none() {
        world
            .resource_mut::<Bouts>()
            .note(format!("{node} (no one to call it)"));
        return;
    }
    if let Err(e) = call_api(
        world,
        "story.scene",
        json!({"path": BOUT_FILE, "node": node, "owner": who, "actors": [who], "earshot": 0.0}),
    ) {
        world
            .resource_mut::<Bouts>()
            .note(format!("bout.yarn {node} wouldn't play: {e}"));
    }
}

/// NPC AI's order for the opponent (held at a spot, set on the player, or none).
fn order(world: &mut World, who: Entity, order: Json) {
    if has_api(world, "npc.order") {
        let _ = call_api(
            world,
            "npc.order",
            json!({"ids": who.to_bits(), "order": order}),
        );
    }
}

fn calm(world: &mut World, who: Entity, source: Option<Entity>, secs: f32) {
    if world.contains_resource::<Messages<MindEffect>>() {
        world.write_message(MindEffect {
            target: who,
            kind: MindKind::Calm,
            secs,
            source,
        });
    }
}

/// Kneeling with the hands up (1), or up again (0): the animation module's `surrender`.
fn kneel(world: &mut World, who: Entity, on: bool) {
    let v = if on { 1.0 } else { 0.0 };
    match world.get_mut::<AnimationParams>(who) {
        Some(mut p) => p.set("surrender", v),
        None if on => {
            let mut p = AnimationParams::default();
            p.set("surrender", v);
            if let Ok(mut e) = world.get_entity_mut(who) {
                e.insert(p);
            }
        }
        None => {}
    }
}

/// Starts a bout from `story.bout`'s arguments.
pub fn start(world: &mut World, args: &Json) -> Result<Json, String> {
    let s = |k: &str| {
        args.get(k)
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let with = s("with");
    if with.is_empty() {
        return Err("name the opponent as \"with\"".into());
    }
    let rules = match args.get("rules").and_then(Json::as_str) {
        Some(r) => Rules::from_name(r)
            .ok_or_else(|| format!("unknown rules {r:?} (fists, first_blood or yield)"))?,
        None => Rules::Fists,
    };
    let id = match s("id") {
        id if id.is_empty() => slug(&with),
        id => id,
    };
    let (at, place) = match args.get("at") {
        Some(Json::Array(a)) => {
            let n: Vec<f64> = a.iter().filter_map(Json::as_f64).collect();
            ((n.len() == 3).then(|| [n[0], n[1], n[2]]), s("place"))
        }
        Some(Json::String(name)) => (
            crate::quest_do::where_of(world, "", &json!(name)).map(|p| [p.x, p.y, p.z]),
            name.clone(),
        ),
        _ => (None, s("place")),
    };
    let def = BoutDef {
        won_fact: match s("won_fact") {
            f if f.is_empty() => format!("bout_{id}_won"),
            f => f,
        },
        lost_fact: match s("lost_fact") {
            f if f.is_empty() => format!("bout_{id}_lost"),
            f => f,
        },
        id,
        with,
        rules,
        referee: s("referee"),
        at,
        ring: args.get("ring").and_then(Json::as_f64).unwrap_or(0.0),
        place,
    };
    let tries = world
        .resource::<Bouts>()
        .records
        .iter()
        .filter(|r| r.id == def.id)
        .count() as u32
        + 1;
    begin(world, def.clone(), tries);
    Ok(json!({"ok": true, "id": def.id, "rules": def.rules.name(), "try": tries}))
}

/// Sets the bout going: the opponent marked a duellist and held at their mark, rested when it
/// is a try again; its facts cleared.
fn begin(world: &mut World, def: BoutDef, tries: u32) {
    {
        let b = world.resource::<Bouts>();
        if b.on() && b.now.as_ref().is_some_and(|n| n.def.id == def.id) {
            return;
        }
    }
    set_fact(world, &def.won_fact, json!(false));
    set_fact(world, &def.lost_fact, json!(false));
    let bout = Bout {
        def: def.clone(),
        opponent: None,
        centre: def.at.map(|a| DVec3::new(a[0], a[1], a[2])),
        mark: None,
        phase: Phase::Waiting,
        hardest: 0.0,
        blows: 0,
        taken: 0,
        out_since: None,
        fled_since: None,
        calmed_at: f64::NEG_INFINITY,
        tries,
        cleared: false,
    };
    let mut b = world.resource_mut::<Bouts>();
    b.now = Some(bout);
    b.last = Some(def.clone());
    b.note(format!(
        "{}: {} with {}, try {tries}",
        def.id,
        def.rules.name(),
        def.with
    ));
}

/// The opponent found and made ready: marked a duellist (the RPG's lost bout when they put
/// the player down), rested (a try again), up off their knees, held at their mark.
fn ready_opponent(world: &mut World, b: &mut Bout, e: Entity) {
    b.opponent = Some(e);
    insert_component(world, e, "Foe", json!("duellist"));
    if b.tries > 1
        && let Some((_, max, false)) = health_of(world, e)
    {
        patch_component(world, e, "NpcVitals", json!({"health": max}));
    }
    kneel(world, e, false);
    let at = pos_of(world, e);
    b.mark = at;
    if b.centre.is_none() {
        let referee = crate::story::named(world, &b.def.referee);
        b.centre = referee.and_then(|r| pos_of(world, r)).or(at);
    }
    if let Some(m) = at {
        order(world, e, json!({"hold": [m.x, m.y, m.z]}));
    }
}

/// Gives up the bout going on (the player yields).
pub fn yield_bout(world: &mut World) -> Json {
    let Some(mut b) = world.resource_mut::<Bouts>().now.take() else {
        return json!({"ok": false, "why": "There's no bout to yield."});
    };
    if !matches!(b.phase, Phase::Fight { .. } | Phase::Ready { .. }) {
        world.resource_mut::<Bouts>().now = Some(b);
        return json!({"ok": false, "why": "The bout hasn't started."});
    }
    let me = player(world);
    end(world, &mut b, How::GaveUp, me);
    world.resource_mut::<Bouts>().now = Some(b);
    json!({"ok": true})
}

/// Fights the last bout again (a bout lost, or broken off): with the same opponent, who is
/// rested first. Not one won, or whose opponent is dead or gone.
pub fn again(world: &mut World, referee: Option<&str>) -> Json {
    match can_again(world) {
        Ok(mut def) => {
            if let Some(r) = referee.filter(|r| !r.is_empty()) {
                def.referee = r.to_string();
            }
            let tries = world
                .resource::<Bouts>()
                .records
                .iter()
                .filter(|r| r.id == def.id)
                .count() as u32
                + 1;
            begin(world, def, tries);
            json!({"ok": true})
        }
        Err(why) => json!({"ok": false, "why": why}),
    }
}

/// The last bout, when it can be fought again.
fn can_again(world: &mut World) -> Result<BoutDef, String> {
    let b = world.resource::<Bouts>();
    if b.on() {
        return Err("A bout is on now.".into());
    }
    let def = b.last.clone().ok_or("There's been no bout.")?;
    if let Some(r) = b.record(&def.id)
        && r.won != Some(false)
    {
        return Err(if r.won == Some(true) {
            "That bout is won.".into()
        } else {
            "That bout is over.".into()
        });
    }
    let Some(e) = crate::story::named(world, &def.with) else {
        return Err(format!("{} isn't here.", def.with));
    };
    if health_of(world, e).is_some_and(|(h, _, down)| down || h <= 0.0) {
        return Err(format!("{} is in no state to fight.", def.with));
    }
    Ok(def)
}

/// Calls it: the record, the facts, the story events, the opponent calmed and held (kneeling
/// when they yielded), the referee's call.
fn end(world: &mut World, b: &mut Bout, how: How, me: Option<Entity>) {
    let now = now_s(world);
    b.phase = Phase::Over { at: now, how };
    let won = how.won();
    let def = b.def.clone();
    // A win is the player's once the ring is cleared (below); a loss at once.
    set_fact(world, &def.won_fact, json!(false));
    set_fact(world, &def.lost_fact, json!(won == Some(false)));
    let record = BoutRecord {
        id: def.id.clone(),
        with: def.with.clone(),
        rules: def.rules.name().into(),
        how: how.name().into(),
        won,
        tries: b.tries,
        blows: b.blows,
        taken: b.taken,
        at_h: game_hours(world),
    };
    {
        let mut bouts = world.resource_mut::<Bouts>();
        bouts.records.push(record);
        if bouts.records.len() > KEEP {
            bouts.records.remove(0);
        }
        if how.foul() {
            bouts.fouls += 1;
        }
        bouts.note(format!("{}: {}", def.id, how.name()));
    }
    let (winner, loser) = match won {
        Some(true) => (me, b.opponent),
        Some(false) => (b.opponent, me),
        None => (None, b.opponent),
    };
    tell(
        world,
        StoryEvent {
            kind: "bout_over".into(),
            actor: winner.or(me),
            target: loser,
            item: format!("bout.{}", how.name()),
            place: def.place.clone(),
            amount: b.tries as f64,
        },
    );
    if let Some(o) = b.opponent.filter(|&o| world.get_entity(o).is_ok()) {
        if how != How::Killed {
            hold(world, b, o);
        }
        if how == How::Yielded {
            kneel(world, o, true);
            call(world, &def.with, "IYield");
        }
    }
    call(world, &def.referee, how.node());
}

/// A win called, then undone (a foul or a killing after the call): its record struck.
fn strike_win(world: &mut World, b: &Bout) {
    let mut bouts = world.resource_mut::<Bouts>();
    if bouts.records.last().is_some_and(|r| r.id == b.def.id) {
        bouts.records.pop();
    }
}

/// The opponent calmed and held at their mark (or where they stand). The calm is the
/// referee's, no one's spell (NPC AI reads a calm's source as the one up again after a defeat).
fn hold(world: &mut World, b: &mut Bout, o: Entity) {
    calm(world, o, None, HOLD_S);
    b.calmed_at = now_s(world);
    if let Some(m) = b.mark.or_else(|| pos_of(world, o)) {
        order(world, o, json!({"hold": [m.x, m.y, m.z]}));
    }
}

fn read<T: bevy_ecs::message::Message + Clone>(
    world: &mut World,
    cursor: impl Fn(&mut Bouts) -> &mut MessageCursor<T>,
) -> Vec<T> {
    let mut c = std::mem::take(cursor(&mut world.resource_mut::<Bouts>()));
    let out = match world.get_resource::<Messages<T>>() {
        Some(m) => c.read(m).cloned().collect(),
        None => Vec::new(),
    };
    *cursor(&mut world.resource_mut::<Bouts>()) = c;
    out
}

/// A blow a blade or a shot makes (a cut: first blood).
fn cuts(kind: DamageKind) -> bool {
    matches!(
        kind,
        DamageKind::Slash | DamageKind::Pierce | DamageKind::Ballistic | DamageKind::Bleed
    )
}

/// A blow only a spell makes.
fn spell(kind: DamageKind) -> bool {
    matches!(
        kind,
        DamageKind::Magic | DamageKind::Fire | DamageKind::Cold
    )
}

/// The referee's step: who is in the ring, the call, the blows judged, the one beaten made to
/// yield, and after the call, a blow at the one who yielded.
pub fn step(world: &mut World) {
    if !world.contains_resource::<Bouts>() {
        world.init_resource::<Bouts>();
    }
    let damage = read(world, |b| &mut b.damage);
    let died = read(world, |b| &mut b.died);
    let story = read(world, |b| &mut b.story);
    let minds = read(world, |b| &mut b.minds);
    let Some(mut b) = world.resource_mut::<Bouts>().now.take() else {
        return;
    };
    let keep = judge(world, &mut b, &damage, &died, &story, &minds);
    if keep {
        world.resource_mut::<Bouts>().now = Some(b);
    }
    world.resource_mut::<Bouts>().version += 1;
}

/// One step of a bout; false once it is done with (the opponent gone after the call).
fn judge(
    world: &mut World,
    b: &mut Bout,
    damage: &[DamageEvent],
    died: &[Died],
    story: &[StoryEvent],
    minds: &[MindEffect],
) -> bool {
    let now = now_s(world);
    let me = player(world);
    // The opponent, once there.
    let opp = match b.opponent.filter(|&o| world.get_entity(o).is_ok()) {
        Some(o) => o,
        None if b.opponent.is_some() || matches!(b.phase, Phase::Over { .. }) => {
            // Taken away (the quest's next stage): over with.
            if !matches!(b.phase, Phase::Over { .. }) {
                end(world, b, How::Stopped, me);
            }
            return false;
        }
        None => match crate::story::named(world, &b.def.with) {
            Some(o) => {
                ready_opponent(world, b, o);
                o
            }
            None => return true,
        },
    };
    let mine = |d: &DamageEvent| me.is_some() && d.source == me && d.target == opp;
    let theirs = |d: &DamageEvent| me.is_some() && d.source == Some(opp) && Some(d.target) == me;
    if let Phase::Over { at, how } = b.phase {
        // A blow at the one who yielded, after the call: a foul, and the bout lost.
        if how.won() == Some(true)
            && now - at > CALL_GRACE_S
            && now - at < AFTER_S
            && damage.iter().any(|d| mine(d) && d.amount > 0.0)
        {
            strike_win(world, b);
            end(world, b, How::FoulYielded, me);
            return true;
        }
        if died.iter().any(|d| d.entity == opp) {
            if how.won() == Some(true) && !b.cleared {
                // Killed after the call: no win at all.
                strike_win(world, b);
                end(world, b, How::Killed, me);
                return false;
            }
            world
                .resource_mut::<Bouts>()
                .note(format!("{} died after the bout", b.def.with));
            return false;
        }
        if how.won() == Some(true) && !b.cleared && now - at >= AFTER_S {
            b.cleared = true;
            set_fact(world, &b.def.won_fact, json!(true));
            world
                .resource_mut::<Bouts>()
                .note(format!("{}: the ring cleared, the bout won", b.def.id));
        }
        if now - b.calmed_at > RECALM_S {
            hold(world, b, opp);
        }
        return true;
    }
    // Someone died: no winning that.
    if died.iter().any(|d| d.entity == opp || Some(d.entity) == me)
        || health_of(world, opp).is_some_and(|(_, _, down)| down)
    {
        end(world, b, How::Killed, me);
        return true;
    }
    let (Some(me_e), Some(centre)) = (me, b.centre) else {
        return true;
    };
    let ring = b.def.ring_m();
    let me_in = pos_of(world, me_e).is_some_and(|p| flat(p, centre) <= ring);
    let opp_in = pos_of(world, opp).is_some_and(|p| flat(p, centre) <= ring + 2.0);
    // The player's blows and spells before the call: a foul.
    let struck = damage.iter().any(|d| mine(d) && d.amount > 0.0)
        || minds.iter().any(|m| m.source == me && m.target == opp);
    match b.phase {
        Phase::Waiting => {
            if struck {
                end(world, b, How::FoulEarly, me);
            } else if me_in && opp_in {
                b.phase = Phase::Ready { since: now };
                tell(
                    world,
                    StoryEvent {
                        kind: "bout_start".into(),
                        actor: me,
                        target: Some(opp),
                        item: format!("bout.{}", b.def.rules.name()),
                        place: b.def.place.clone(),
                        amount: b.tries as f64,
                    },
                );
                let r = b.def.referee.clone();
                call(world, &r, "Ready");
            }
            return true;
        }
        Phase::Ready { since } => {
            if struck {
                end(world, b, How::FoulEarly, me);
            } else if now - since >= READY_S {
                b.phase = Phase::Fight { since: now };
                order(world, opp, json!({"attack": me_e.to_bits()}));
                let r = b.def.referee.clone();
                call(world, &r, "Fight");
            }
            return true;
        }
        _ => {}
    }
    // The fight: the player's blows judged first, then the opponent's, the player's defeat,
    // the one beaten, the ring.
    for d in damage {
        if mine(d) && d.amount > 0.0 {
            b.blows += 1;
            b.hardest = b.hardest.max(d.amount);
            let how = match b.def.rules {
                _ if spell(d.kind) && b.def.rules != Rules::Yield => Some(How::FoulSpell),
                Rules::Fists if d.kind != DamageKind::Blunt && d.kind != DamageKind::Fall => {
                    Some(How::FoulBlade)
                }
                Rules::FirstBlood if cuts(d.kind) => Some(How::FirstBlood),
                _ => None,
            };
            if let Some(how) = how {
                end(world, b, how, me);
                return true;
            }
        } else if theirs(d) && d.amount > 0.0 {
            b.taken += 1;
            if b.def.rules == Rules::FirstBlood && cuts(d.kind) {
                end(world, b, How::Cut, me);
                return true;
            }
        }
    }
    if b.def.rules != Rules::Yield && minds.iter().any(|m| m.source == me && m.target == opp) {
        end(world, b, How::FoulSpell, me);
        return true;
    }
    if story.iter().any(|e| e.kind == "defeated" && e.target == me) {
        end(world, b, How::Beaten, me);
        return true;
    }
    if let Some((h, max, _)) = health_of(world, opp)
        && h > 0.0
        && h <= (max * YIELD_AT).max(b.hardest * HARDEST_MARGIN)
    {
        end(world, b, How::Yielded, me);
        return true;
    }
    b.out_since = if me_in {
        None
    } else {
        b.out_since.or(Some(now))
    };
    b.fled_since = if opp_in {
        None
    } else {
        b.fled_since.or(Some(now))
    };
    if b.out_since.is_some_and(|t| now - t >= LEAVE_S) {
        end(world, b, How::Left, me);
    } else if b.fled_since.is_some_and(|t| now - t >= LEAVE_S) {
        end(world, b, How::Fled, me);
    }
    true
}

/// A name as a fact's part: "Bout fighter 1" -> "bout_fighter_1".
fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    out.trim_end_matches('_').to_string()
}

fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec2::new(a.x - b.x, a.z - b.z).length()
}

/// After a load: no bout going on (the one broken off can be fought again), the messages
/// before it skipped.
pub fn after_load(world: &mut World) {
    let damage = world
        .get_resource::<Messages<DamageEvent>>()
        .map(Messages::get_cursor_current);
    let died = world
        .get_resource::<Messages<Died>>()
        .map(Messages::get_cursor_current);
    let story = world
        .get_resource::<Messages<StoryEvent>>()
        .map(Messages::get_cursor_current);
    let minds = world
        .get_resource::<Messages<MindEffect>>()
        .map(Messages::get_cursor_current);
    let mut b = world.get_resource_or_insert_with(Bouts::default);
    b.now = None;
    if let Some(c) = damage {
        b.damage = c;
    }
    if let Some(c) = died {
        b.died = c;
    }
    if let Some(c) = story {
        b.story = c;
    }
    if let Some(c) = minds {
        b.minds = c;
    }
    b.version += 1;
}

/// The bouts as the API and the editor's panel show them.
pub fn state(world: &World) -> Json {
    let Some(b) = world.get_resource::<Bouts>() else {
        return json!({"now": null, "records": [], "fouls": 0});
    };
    let now = b.now.as_ref().map(|n| {
        let (phase, how) = match n.phase {
            Phase::Waiting => ("waiting", None),
            Phase::Ready { .. } => ("ready", None),
            Phase::Fight { .. } => ("fight", None),
            Phase::Over { how, .. } => ("over", Some(how.name())),
        };
        let health = n.opponent.and_then(|o| health_of(world, o));
        json!({
            "id": n.def.id, "with": n.def.with, "rules": n.def.rules.name(),
            "referee": n.def.referee, "phase": phase, "how": how, "try": n.tries,
            "blows": n.blows, "taken": n.taken, "hardest": n.hardest,
            "health": health.map(|h| h.0), "max_health": health.map(|h| h.1),
            "yields_at": health.map(|h| (h.1 * YIELD_AT).max(n.hardest * HARDEST_MARGIN)),
            "ring": n.def.ring_m(), "centre": n.centre.map(|c| [c.x, c.y, c.z]),
        })
    });
    json!({"now": now, "records": b.records, "fouls": b.fouls, "notes": b.notes})
}

/// `story_info("bout", id, what)`: what Yarn and conditions ask (module docs).
pub fn info(world: &mut World, what: &str, id: &str) -> Json {
    let b = world.get_resource_or_insert_with(Bouts::default).clone();
    let last_id = || {
        b.now
            .as_ref()
            .map(|n| n.def.id.clone())
            .or_else(|| b.last.as_ref().map(|d| d.id.clone()))
            .unwrap_or_default()
    };
    let id = if id.is_empty() {
        last_id()
    } else {
        id.to_string()
    };
    let rec = b.record(&id);
    match what {
        "on" => json!(b.on()),
        "how" => json!(rec.map(|r| r.how.clone()).unwrap_or_default()),
        "won" => json!(rec.is_some_and(|r| r.won == Some(true))),
        "lost" => json!(rec.is_some_and(|r| r.won == Some(false))),
        "opponent" => json!(
            b.now
                .as_ref()
                .map(|n| n.def.with.clone())
                .or_else(|| b.last.as_ref().map(|d| d.with.clone()))
                .unwrap_or_default()
        ),
        "rules" => json!(
            b.now
                .as_ref()
                .map(|n| n.def.rules.name())
                .or_else(|| b.last.as_ref().map(|d| d.rules.name()))
                .unwrap_or_default()
        ),
        "tries" => json!(b.records.iter().filter(|r| r.id == id).count()),
        "fouls" => json!(b.fouls),
        "can_again" => json!(can_again(world).is_ok()),
        _ => Json::Null,
    }
}

pub fn register(app: &mut App) {
    app.init_resource::<Bouts>();
    app.register_api(
        "story.bout",
        "Bouts refereed by the story: fights that end before anyone dies. {with: name, rules: \
         \"fists\" | \"first_blood\" | \"yield\", id, referee: name, at: place or [x,y,z], \
         ring: m, place, won_fact, lost_fact} starts one: the opponent is marked a duellist \
         and held at their mark, the call comes once both are in the ring, a blade or spell \
         in a fist fight, a spell in a first-blood bout, a blow before the call or at one who \
         yielded is a foul, leaving the ring forfeits, an NPC fighter yields before a blow \
         could kill them; the facts (bout_<id>_won / _lost), story events bout_start and \
         bout_over (item bout.<how>) and the referee's calls (dialogue/shared/bout.yarn) \
         tell it. {act: \"yield\"} the player gives up, {act: \"again\", referee?} fights the \
         last bout again (lost or broken off), {act: \"stop\"} calls it off. Returns the \
         bout going on, the bouts fought and the player's fouls.",
        r#"{"with": "Bout fighter 1", "rules": "fists", "referee": "Arena trainer", "at": "arena", "id": "first_blood_1"}"#,
        |world, args| {
            let act = args.get("act").and_then(Json::as_str).unwrap_or_default();
            let out = match act {
                "yield" => yield_bout(world),
                "again" => again(world, args.get("referee").and_then(Json::as_str)),
                "stop" => {
                    let me = player(world);
                    match world.resource_mut::<Bouts>().now.take() {
                        Some(mut b) if !matches!(b.phase, Phase::Over { .. }) => {
                            end(world, &mut b, How::Stopped, me);
                            world.resource_mut::<Bouts>().now = Some(b);
                            json!({"ok": true})
                        }
                        other => {
                            world.resource_mut::<Bouts>().now = other;
                            json!({"ok": false, "why": "There's no bout on."})
                        }
                    }
                }
                "" if args.get("with").is_some() => start(world, &args)?,
                "" => json!({"ok": true}),
                other => return Err(format!("unknown act {other:?} (yield, again, stop)")),
            };
            let mut s = state(world);
            if let (Json::Object(o), Json::Object(extra)) = (&mut s, out) {
                o.extend(extra);
            }
            Ok(s)
        },
    );
}
