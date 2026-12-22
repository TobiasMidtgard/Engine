//! The dead who walk: a villager buried unshriven walks after midnight (Round 69, research
//! §75).
//!
//! The places files' `revenant` names the dead, their household and who answers for the
//! village; in the Valley it is Hob Brisk (STAND-IN), who fell from the Brisks' roof and lies
//! by the shrine.
//!
//! * **The walking.** From the night after the burial, in the walking hours, the dead rises
//!   from the grave and walks: the first night to the household's bed (William of Newburgh
//!   V.22: the Buckingham dead came to the wife's bed and nearly crushed her with the weight),
//!   then each night to another door, calling a name (Walter Map, De nugis II.27: whoever was
//!   called sickened). The one called keeps to bed sick and says so in the morning. A body is
//!   brought for the walk (NPC AI's fighter in grave-clothes, calmed; a named stand-in in the
//!   editor) and goes back into the grave at the walk's end.
//! * **The signs.** The household tells of the weight on the bed, the watch of the dogs, the
//!   called of their names, the keeper of the shrine that the dead died unshriven ([`SIGNS`]).
//! * **The keeper's way.** The keeper watches the grave with the player after midnight; the
//!   dead caught there is conjured in God's name and says what it did (the Byland ghosts): the
//!   wrong in the places file (a merestone moved into a neighbour's field). Told the reeve, it is
//!   set right; then at noon the grave is opened and the keeper lays an absolution on the
//!   corpse's breast (Hugh of Lincoln at Buckingham). It walks no more and the sick mend.
//! * **The bold way.** Told [`LEAVE_SIGNS`] signs, the reeve gives the bold leave to dig the
//!   dead up at noon (Berwick: ten young men known for boldness); the corpse is found ruddy and
//!   bleeding (Anantis), the heart cut out and burned on a pyre by the water (only what is laid
//!   there catches). The household and the keeper hold it against the player.
//! * **Struck.** The dead killed by night flees into its grave; the bold open it the next noon
//!   and find the wound on the corpse (Melrose), and burn it.
//! * **Left alone.** After [`RevenantDefs::burn_nights`] walking nights the bold do it without
//!   the player.
//!
//! The places files' `revenant` {who, words, grave, kin, home, keeper, reeve, watch, wronged,
//! wrong, pyre, bold [..], called [..], from_day, walk_from, walk_to, burn_nights, open_h}. Lines
//! in `revenant.yarn` (STAND-IN). Facts: `rev_signs`, `rev_called`, `rev_watch`,
//! `rev_confessed`, `rev_righted`, `rev_leave`, `rev_wound`, `rev_opening`, `rev_outcome`,
//! `rev_laid`, `rev_by_village`. Save key "revenant".

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_core::registry::{call_api, resolve_entity};
use engine_world::{Died, MindEffect, MindKind};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::arms::Say;
use crate::case::{PLAYER, flat, has_api, place_at, real_now, set_fact};
use crate::fair::{alive, day_of, errand, hour_of, where_is};
use crate::quest_world::{StoryWorld, game_hours, player, pos_of};

pub const REV_FILE: &str = "dialogue/shared/revenant";
/// Walking hours (game hours): from half past midnight to half past three.
pub const WALK_FROM_H: f64 = 0.5;
pub const WALK_TO_H: f64 = 3.5;
/// Walking nights before the bold dig the dead up without the player.
pub const BURN_NIGHTS: i64 = 5;
/// The grave is opened at noon (game hours).
pub const OPEN_H: f64 = 12.0;
/// The dead is conjured this near the grave, the player as near (meters).
pub const MEET_M: f64 = 8.0;
/// At a door or a bed (meters): the name called.
pub const CALL_M: f64 = 2.5;
/// Back in the grave this near it (meters).
pub const GRAVE_M: f64 = 1.5;
/// Words by night are heard this near (meters).
pub const HEAR_M: f64 = 30.0;
/// A morning cry is heard this near the one who cries it (meters), between [`CRY_FROM_H`] and
/// [`CRY_TO_H`].
pub const CRY_M: f64 = 25.0;
pub const CRY_FROM_H: f64 = 6.0;
pub const CRY_TO_H: f64 = 13.0;
/// The opening's words are heard this near the grave (meters).
pub const OPEN_M: f64 = 40.0;
/// Signs told before the reeve gives the bold leave.
pub const LEAVE_SIGNS: usize = 2;
pub const SAY_S: f64 = 2.6;
/// NPC AI's calmed have no enemies: the walking dead is kept calm, renewed this often (real
/// seconds), so it walks its round and harms nobody.
pub const CALM_EVERY_S: f64 = 1.0;
pub const CALM_S: f32 = 3.0;
/// The signs the Valley can tell.
pub const SIGNS: [&str; 4] = ["bed", "dogs", "called", "unshriven"];
const KEEP: usize = 24;

// ------------------------------------------------------------------------------- the places

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RevenantDefs {
    /// The dead's name and words ("of the Brisk house, who fell from the roof").
    pub who: String,
    pub words: String,
    /// Where the dead lies (a place id).
    pub grave: String,
    /// The household: who wakes under the weight, and their house (a place id).
    pub kin: String,
    pub home: String,
    /// The keeper of the shrine: watches, conjures, absolves.
    pub keeper: String,
    /// Gives the bold leave; sets the wrong right.
    pub reeve: String,
    /// The night watch, who saw it pass.
    pub watch: String,
    /// Whom the dead wronged, and how (said in the confession).
    pub wronged: String,
    pub wrong: String,
    /// Where the bold burn it (a place id).
    pub pyre: String,
    /// The bold, who dig it up.
    pub bold: Vec<String>,
    /// The doors it calls at, night after night.
    pub called: Vec<String>,
    pub from_day: i64,
    pub walk_from: f64,
    pub walk_to: f64,
    pub burn_nights: i64,
    pub open_h: f64,
}

impl RevenantDefs {
    pub fn is_empty(&self) -> bool {
        self.who.is_empty()
    }

    pub fn extend(&mut self, o: RevenantDefs) {
        for (mine, theirs) in [
            (&mut self.who, o.who),
            (&mut self.words, o.words),
            (&mut self.grave, o.grave),
            (&mut self.kin, o.kin),
            (&mut self.home, o.home),
            (&mut self.keeper, o.keeper),
            (&mut self.reeve, o.reeve),
            (&mut self.watch, o.watch),
            (&mut self.wronged, o.wronged),
            (&mut self.wrong, o.wrong),
            (&mut self.pyre, o.pyre),
        ] {
            if !theirs.is_empty() {
                *mine = theirs;
            }
        }
        for (mine, theirs) in [
            (&mut self.walk_from, o.walk_from),
            (&mut self.walk_to, o.walk_to),
            (&mut self.open_h, o.open_h),
        ] {
            if theirs > 0.0 {
                *mine = theirs;
            }
        }
        if o.from_day > 0 {
            self.from_day = o.from_day;
        }
        if o.burn_nights > 0 {
            self.burn_nights = o.burn_nights;
        }
        if !o.bold.is_empty() {
            self.bold = o.bold;
        }
        if !o.called.is_empty() {
            self.called = o.called;
        }
    }

    fn or(v: f64, d: f64) -> f64 {
        if v > 0.0 { v } else { d }
    }
    pub fn walk_from(&self) -> f64 {
        Self::or(self.walk_from, WALK_FROM_H)
    }
    pub fn walk_to(&self) -> f64 {
        Self::or(self.walk_to, WALK_TO_H)
    }
    pub fn open_h(&self) -> f64 {
        Self::or(self.open_h, OPEN_H)
    }
    pub fn burn_nights(&self) -> i64 {
        if self.burn_nights > 0 {
            self.burn_nights
        } else {
            BURN_NIGHTS
        }
    }
    /// Whether an hour is in the walking hours.
    pub fn walk_hour(&self, hr: f64) -> bool {
        let (a, b) = (self.walk_from(), self.walk_to());
        if a > b {
            hr >= a || hr < b
        } else {
            hr >= a && hr < b
        }
    }
    /// Who tells a sign: the household, the watch, the keeper; "called" any of the called.
    pub fn tells(&self, key: &str, who: &str) -> bool {
        match key {
            "bed" => who == self.kin,
            "dogs" => who == self.watch,
            "unshriven" => who == self.keeper,
            "called" => self.called.iter().any(|c| c == who),
            _ => false,
        }
    }
    /// The bold, by number (the first is their leader).
    pub fn bold_one(&self, i: usize) -> &str {
        if self.bold.is_empty() {
            &self.reeve
        } else {
            &self.bold[i % self.bold.len()]
        }
    }
}

pub fn defs(world: &World) -> RevenantDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|w| w.revenant.clone())
        .unwrap_or_default()
}

/// Where the shots put the grave, the household's bed, the pyre and the doors called at
/// (`story.revenant {act: "at"}`).
#[derive(Resource, Clone, Debug, Default)]
pub struct RevPlaces {
    pub grave: Option<DVec3>,
    pub home: Option<DVec3>,
    pub pyre: Option<DVec3>,
    pub doors: Vec<(String, DVec3)>,
}

// ------------------------------------------------------------------------------- the state

/// A sign told to the player.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Told {
    pub key: String,
    pub who: String,
    pub h: f64,
}

/// A night's walk: whose door, and whether the name was called.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Walk {
    pub night: i64,
    pub to: String,
    pub called: bool,
}

/// The grave opened at noon: to lay the dead with an absolution, or to burn it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Opening {
    pub day: i64,
    /// "lay" or "burn".
    pub how: String,
    pub done: bool,
    /// The player was there.
    pub heard: bool,
    /// The bold went without the player's word (left alone too long).
    pub by_village: bool,
}

#[derive(Resource, Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Revenant {
    /// The day of the burial: the dead walks from that night.
    pub begun_day: Option<i64>,
    pub told: Vec<Told>,
    pub walks: Vec<Walk>,
    /// Those called, kept to bed until it is over.
    pub sick: Vec<String>,
    /// Morning cries said (the household's "kin", else a name).
    pub cried: Vec<String>,
    /// The keeper watches the grave with the player this night.
    pub watch_night: Option<i64>,
    /// The night the dead was conjured.
    pub met_night: i64,
    pub conjured: bool,
    /// When it confessed, the wrong was set right, the reeve gave the bold leave (game hours;
    /// negative never).
    pub confessed_h: f64,
    pub righted_h: f64,
    pub leave_h: f64,
    /// Struck by night: the wound is on the corpse.
    pub wound: bool,
    pub opening: Option<Opening>,
    /// "" (walking), "laid", "burned".
    pub outcome: String,
    pub outcome_h: f64,
    pub notes: Vec<String>,
    pub ctx: Json,
    #[serde(skip)]
    pub queue: Vec<Say>,
    #[serde(skip)]
    pub next_say: f64,
    /// The walking body, and whether this module brought it (and puts it back).
    #[serde(skip)]
    pub body: Option<Entity>,
    #[serde(skip)]
    pub spawned: bool,
    #[serde(skip)]
    pub calm_at: f64,
    /// The night the body is out for, and whether it is on its way back.
    #[serde(skip)]
    pub out_night: Option<i64>,
    #[serde(skip)]
    pub back: bool,
    #[serde(skip)]
    pub died: MessageCursor<Died>,
    /// The shots' clock: walking now whatever the hour.
    #[serde(skip)]
    pub walking: Option<bool>,
    #[serde(skip)]
    pub quiet: bool,
    #[serde(skip)]
    pub version: u64,
}

impl Default for Revenant {
    fn default() -> Self {
        Revenant {
            begun_day: None,
            told: Vec::new(),
            walks: Vec::new(),
            sick: Vec::new(),
            cried: Vec::new(),
            watch_night: None,
            met_night: i64::MIN,
            conjured: false,
            confessed_h: -1.0,
            righted_h: -1.0,
            leave_h: -1.0,
            wound: false,
            opening: None,
            outcome: String::new(),
            outcome_h: 0.0,
            notes: Vec::new(),
            ctx: Json::Null,
            queue: Vec::new(),
            next_say: 0.0,
            body: None,
            spawned: false,
            calm_at: 0.0,
            out_night: None,
            back: false,
            died: MessageCursor::default(),
            walking: None,
            quiet: false,
            version: 0,
        }
    }
}

impl Revenant {
    fn note(&mut self, s: String) {
        self.notes.push(s);
        if self.notes.len() > KEEP {
            self.notes.remove(0);
        }
        self.version += 1;
    }

    pub fn heard(&self, key: &str) -> bool {
        self.told.iter().any(|t| t.key == key)
    }

    pub fn ended(&self) -> bool {
        !self.outcome.is_empty()
    }

    pub fn confessed(&self) -> bool {
        self.confessed_h >= 0.0
    }

    pub fn righted(&self) -> bool {
        self.righted_h >= 0.0
    }

    pub fn leave(&self) -> bool {
        self.leave_h >= 0.0
    }

    /// The grave is to be opened (or was).
    pub fn opening_how(&self) -> &str {
        self.opening.as_ref().map_or("", |o| o.how.as_str())
    }

    pub fn called(&self) -> usize {
        self.walks.iter().filter(|w| w.called).count()
    }
}

// ----------------------------------------------------------------------------- the helpers

/// The night an hour belongs to: before noon it is still last night.
pub fn night_of(h: f64) -> i64 {
    if hour_of(h) < 12.0 {
        day_of(h) - 1
    } else {
        day_of(h)
    }
}

fn state_of(world: &World) -> Revenant {
    world
        .get_resource::<Revenant>()
        .cloned()
        .unwrap_or_default()
}

/// Whether the dead walks now: the walking hours of a night since the burial, not laid or
/// burned, the grave not opened.
pub fn walking(world: &World) -> bool {
    let s = state_of(world);
    // Laid, burned, the grave opened, or the wrong told: it walks no more.
    if s.ended() || s.opening.as_ref().is_some_and(|o| o.done) || s.confessed() {
        return false;
    }
    if let Some(w) = s.walking {
        return w;
    }
    let d = defs(world);
    let now = game_hours(world);
    let Some(first) = s.begun_day else {
        return false;
    };
    night_of(now) >= first && d.walk_hour(hour_of(now))
}

/// Walking nights through to their end, up to now (or the end).
pub fn nights_walked(world: &World) -> i64 {
    let d = defs(world);
    let s = state_of(world);
    let Some(first) = s.begun_day else {
        return 0;
    };
    let now = if s.ended() {
        s.outcome_h
    } else {
        game_hours(world)
    };
    // Night n (its small hours on day n + 1) is through at day n + 1, walk_to.
    let through = ((now - d.walk_to()) / 24.0).floor() as i64 - 1;
    (through - first + 1).max(0)
}

/// Whose door the dead goes to on a night: the household's bed the first night, then the
/// called in turn.
pub fn visit_of(d: &RevenantDefs, first: i64, night: i64) -> String {
    let k = night - first;
    if k <= 0 || d.called.is_empty() {
        return d.kin.clone();
    }
    d.called[((k - 1) as usize) % d.called.len()].clone()
}

fn quest_event(world: &mut World, kind: &str, actor: &str, data: Json) {
    let now = game_hours(world);
    crate::quest_world::push_event(
        world,
        crate::quest_world::StoryEvent {
            kind: kind.into(),
            actor: actor.into(),
            target: PLAYER.into(),
            data,
            at: now,
            ..Default::default()
        },
    );
}

fn queue(world: &mut World, says: Vec<Say>) {
    let real = real_now(world);
    let mut s = world.resource_mut::<Revenant>();
    for x in says {
        if !x.owner.is_empty() {
            s.queue.push(x);
        }
    }
    s.next_say = s.next_say.max(real);
    s.version += 1;
}

fn say(owner: &str, node: &str, ctx: Json) -> Say {
    Say {
        owner: owner.into(),
        node: node.into(),
        ctx,
    }
}

/// The heart to the fire: what is laid at the pyre catches (a named pyre the game or a shot
/// put there), never the ground or the growing things round it (Foliage's plants are
/// combustible and nameless); with nothing laid, the burning is words only.
fn burn(world: &mut World) {
    let Some(f) = pyre_at(world) else {
        return;
    };
    let laid: Vec<Entity> = world
        .query_filtered::<Entity, (With<engine_world::Combustible>, With<Name>)>()
        .iter(world)
        .collect();
    for e in laid {
        if pos_of(world, e).is_some_and(|at| flat(at, f) <= 1.5)
            && let Some(mut c) = world.get_mut::<engine_world::Combustible>(e)
        {
            c.temperature_c = c.temperature_c.max(900.0);
        }
    }
}

fn say_step(world: &mut World) {
    let real = real_now(world);
    let next = {
        let s = world.resource::<Revenant>();
        if s.queue.is_empty() || real < s.next_say {
            return;
        }
        s.queue[0].clone()
    };
    {
        let mut s = world.resource_mut::<Revenant>();
        s.queue.remove(0);
        s.next_say = real + SAY_S;
        if !next.ctx.is_null() {
            s.ctx = next.ctx.clone();
        }
        s.version += 1;
    }
    if next.node == "RevConjured" {
        if has_api(world, "story.start") {
            let _ = call_api(
                world,
                "story.start",
                json!({"path": REV_FILE, "node": "RevConjured", "owner": next.owner}),
            );
        }
        return;
    }
    // The dead speaks through its walking body (not among the living).
    let speaks = next.owner == defs(world).who && body(world).is_some();
    if has_api(world, "story.bark") && (speaks || alive(world, &next.owner)) {
        let _ = call_api(
            world,
            "story.bark",
            json!({"path": REV_FILE, "node": next.node, "owner": next.owner}),
        );
    }
    if next.node == "RevBurnFire" {
        burn(world);
    }
}

fn me_at(world: &mut World) -> Option<DVec3> {
    player(world).and_then(|e| pos_of(world, e))
}

fn grave_at(world: &mut World) -> Option<DVec3> {
    if let Some(p) = world.get_resource::<RevPlaces>().and_then(|p| p.grave) {
        return Some(p);
    }
    let d = defs(world);
    place_at(world, &d.grave)
}

fn pyre_at(world: &mut World) -> Option<DVec3> {
    if let Some(p) = world.get_resource::<RevPlaces>().and_then(|p| p.pyre) {
        return Some(p);
    }
    let d = defs(world);
    place_at(world, &d.pyre)
}

/// Where the dead goes to call `who`: the shots' door, else where they are (abed), else the
/// household's house for the household.
fn door_of(world: &mut World, who: &str) -> Option<DVec3> {
    if let Some(p) = world.get_resource::<RevPlaces>() {
        if let Some((_, at)) = p.doors.iter().find(|(n, _)| n == who) {
            return Some(*at);
        }
        if who == defs(world).kin
            && let Some(h) = p.home
        {
            return Some(h);
        }
    }
    where_is(world, who).or_else(|| {
        let d = defs(world);
        if who == d.kin {
            place_at(world, &d.home)
        } else {
            None
        }
    })
}

/// The grave's words: "the shrine".
fn grave_words(world: &World) -> String {
    let d = defs(world);
    world
        .get_resource::<StoryWorld>()
        .and_then(|w| w.place(&d.grave).map(|p| p.title()))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "the shrine".into())
}

fn pyre_words(world: &World) -> String {
    let d = defs(world);
    world
        .get_resource::<StoryWorld>()
        .and_then(|w| w.place(&d.pyre).map(|p| p.title()))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "the pyre".into())
}

fn you(world: &mut World) -> String {
    crate::offices::you(world)
}

fn facts(world: &mut World) {
    let s = world.resource::<Revenant>().clone();
    set_fact(world, "rev_signs", json!(s.told.len()));
    set_fact(world, "rev_called", json!(s.called()));
    set_fact(world, "rev_watch", json!(s.watch_night.is_some()));
    set_fact(world, "rev_confessed", json!(s.confessed()));
    set_fact(world, "rev_righted", json!(s.righted()));
    set_fact(world, "rev_leave", json!(s.leave()));
    set_fact(world, "rev_wound", json!(s.wound));
    set_fact(world, "rev_opening", json!(s.opening_how()));
    set_fact(world, "rev_outcome", json!(s.outcome));
    set_fact(world, "rev_laid", json!(s.outcome == "laid"));
    set_fact(
        world,
        "rev_by_village",
        json!(s.opening.as_ref().is_some_and(|o| o.by_village)),
    );
}

fn order(world: &mut World, who: Entity, order: Json) {
    if has_api(world, "npc.order") {
        let _ = call_api(
            world,
            "npc.order",
            json!({"ids": [who.to_bits()], "order": order}),
        );
    }
}

fn calm(world: &mut World, who: Entity, secs: f32) {
    if world.contains_resource::<Messages<MindEffect>>() {
        world.write_message(MindEffect {
            target: who,
            kind: MindKind::Calm,
            secs,
            source: None,
        });
    }
}

/// The walking body, if there is one now (the one brought, else the name found).
fn body(world: &mut World) -> Option<Entity> {
    let kept = world.resource::<Revenant>().body;
    if let Some(e) = kept
        && world.get_entity(e).is_ok()
    {
        return Some(e);
    }
    let who = defs(world).who;
    let found = if who.is_empty() {
        None
    } else {
        crate::story::named(world, &who)
    };
    world.resource_mut::<Revenant>().body = found;
    found
}

/// The dead rises from the grave: NPC AI's fighter in its grave-clothes where the game has
/// one (calmed, slow), else whoever bears the name already (the editor's stand-in).
fn rise(world: &mut World, grave: DVec3) -> Option<Entity> {
    if let Some(e) = body(world) {
        return Some(e);
    }
    let d = defs(world);
    if d.who.is_empty() || !has_api(world, "npc.spawn") {
        return None;
    }
    let at = grave + DVec3::new(0.0, 0.0, 0.9);
    let v = call_api(
        world,
        "npc.spawn",
        json!({"position": [at.x, at.y, at.z], "skills": "rookie", "weapon": "claws",
               "faction": "enemy", "name": d.who, "lame": "left", "slumped": true}),
    )
    .ok()?;
    let e = resolve_entity(world, &v["id"]).ok()?;
    calm(world, e, CALM_S);
    let mut s = world.resource_mut::<Revenant>();
    s.body = Some(e);
    s.spawned = true;
    s.calm_at = 0.0;
    Some(e)
}

/// Back into the grave: a body this module brought is taken away.
fn into_grave(world: &mut World) {
    let (e, spawned) = {
        let s = world.resource::<Revenant>();
        (s.body, s.spawned)
    };
    {
        let mut s = world.resource_mut::<Revenant>();
        s.out_night = None;
        s.back = false;
    }
    let Some(e) = e else {
        return;
    };
    if !spawned {
        return;
    }
    if has_api(world, "npc.despawn") {
        let _ = call_api(world, "npc.despawn", json!({"id": e.to_bits()}));
    } else if let Ok(em) = world.get_entity_mut(e) {
        em.despawn();
    }
    let mut s = world.resource_mut::<Revenant>();
    s.body = None;
    s.spawned = false;
}

fn talking(world: &mut World) -> bool {
    crate::arms::talking(world)
        || world
            .resource::<Revenant>()
            .queue
            .iter()
            .any(|x| x.node == "RevConjured")
}

fn end(world: &mut World, outcome: &str) {
    let now = game_hours(world);
    let mut s = world.resource_mut::<Revenant>();
    s.outcome = outcome.into();
    s.outcome_h = now;
    s.version += 1;
}

/// A deed known to a few (the RPG's reputation rules), if the game keeps them.
fn deed(world: &mut World, kind: &str, weight: f64, text: &str, to: &str) {
    if to.is_empty() || !has_api(world, "rpg.deed") {
        return;
    }
    let _ = call_api(
        world,
        "rpg.deed",
        json!({"kind": kind, "weight": weight, "text": text, "to": to, "known_by": 4}),
    );
}

/// The day a noon opening falls on: today if it is early enough, else tomorrow.
fn opening_day(world: &World) -> i64 {
    let d = defs(world);
    let now = game_hours(world);
    if hour_of(now) < d.open_h() - 2.0 {
        day_of(now)
    } else {
        day_of(now) + 1
    }
}

fn schedule(world: &mut World, how: &str, by_village: bool) -> i64 {
    let day = opening_day(world);
    world.resource_mut::<Revenant>().opening = Some(Opening {
        day,
        how: how.into(),
        by_village,
        ..Default::default()
    });
    quest_event(
        world,
        "rev_opening",
        &defs(world).reeve,
        json!({"how": how, "day": day}),
    );
    day
}

// ------------------------------------------------------------------------------ the acts

/// The player is told a sign by `who` (in talk: `<<rev_tell bed>>`).
pub fn tell(world: &mut World, key: &str, who: &str) -> Result<usize, String> {
    if !SIGNS.contains(&key) {
        return Err(format!("no sign '{key}'"));
    }
    let now = game_hours(world);
    let first = {
        let s = world.resource::<Revenant>();
        if s.heard(key) {
            return Ok(s.told.len());
        }
        s.told.is_empty()
    };
    let n = {
        let mut s = world.resource_mut::<Revenant>();
        s.told.push(Told {
            key: key.into(),
            who: who.into(),
            h: now,
        });
        let n = s.told.len();
        let what = match key {
            "bed" => "the weight on the bed",
            "dogs" => "the dogs and what went by",
            "called" => "the name called at the door",
            _ => "the dead dying unshriven",
        };
        s.note(format!("{who} told you of {what}"));
        n
    };
    if first {
        quest_event(world, "rev_begun", who, json!({"sign": key}));
    }
    quest_event(world, "rev_sign", who, json!({"sign": key, "signs": n}));
    facts(world);
    Ok(n)
}

/// The keeper will watch the grave with the player tonight.
pub fn watch(world: &mut World) -> Result<i64, String> {
    let d = defs(world);
    let s = world.resource::<Revenant>().clone();
    if s.ended() || s.opening.is_some() {
        return Err("It's past watching.".into());
    }
    if s.confessed() {
        return Err("Hob's said it. There's nothing more to hear at the grave.".into());
    }
    let now = game_hours(world);
    let night = if hour_of(now) < d.walk_to() {
        night_of(now)
    } else {
        day_of(now)
    };
    {
        let mut s = world.resource_mut::<Revenant>();
        s.watch_night = Some(night);
        s.note(format!(
            "{} will watch the grave with you after midnight",
            d.keeper
        ));
    }
    quest_event(world, "rev_watch", &d.keeper, json!({"night": night}));
    facts(world);
    Ok(night)
}

/// Caught at the grave on a watched night: the keeper conjures the dead in God's name.
pub fn conjure(world: &mut World) -> bool {
    let d = defs(world);
    let night = night_of(game_hours(world));
    {
        let mut s = world.resource_mut::<Revenant>();
        s.met_night = night;
        s.conjured = true;
        s.note(format!("{} conjured {} at the grave", d.keeper, d.who));
    }
    quest_event(world, "rev_conjured", &d.keeper, json!({}));
    facts(world);
    // The dead stands where the keeper's words stopped it.
    if let Some(e) = body(world)
        && let Some(at) = pos_of(world, e)
    {
        order(world, e, json!({"move": [at.x, at.y, at.z]}));
    }
    // The keeper's conjuring first, then the dead answers (the talk starts when its turn in
    // the queue comes).
    queue(
        world,
        vec![
            say(&d.keeper, "RevConjure", Json::Null),
            say(&d.who, "RevConjured", Json::Null),
        ],
    );
    has_api(world, "story.start")
}

/// The dead says the wrong it did.
pub fn confess(world: &mut World) -> Result<(), String> {
    let d = defs(world);
    let s = world.resource::<Revenant>().clone();
    if s.ended() {
        return Err("It's over.".into());
    }
    if s.confessed() {
        return Ok(());
    }
    let now = game_hours(world);
    {
        let mut s = world.resource_mut::<Revenant>();
        s.confessed_h = now;
        s.back = true;
        s.note(format!("{} confessed: {}", d.who, d.wrong));
    }
    quest_event(
        world,
        "rev_confessed",
        &d.who,
        json!({"wronged": d.wronged}),
    );
    facts(world);
    Ok(())
}

/// The reeve sets the wrong right (the stone set back).
pub fn right(world: &mut World) -> Result<(), String> {
    let d = defs(world);
    let s = world.resource::<Revenant>().clone();
    if !s.confessed() {
        return Err("Set what right?".into());
    }
    if s.righted() {
        return Ok(());
    }
    let now = game_hours(world);
    {
        let mut s = world.resource_mut::<Revenant>();
        s.righted_h = now;
        s.note(format!(
            "{} had the wrong set right for {}",
            d.reeve, d.wronged
        ));
    }
    deed(
        world,
        "help",
        2.0,
        &format!("Saw {} put right what {} took", d.wronged, d.who),
        &d.wronged,
    );
    quest_event(
        world,
        "rev_righted",
        &d.reeve,
        json!({"wronged": d.wronged}),
    );
    facts(world);
    Ok(())
}

/// The keeper will open the grave at noon and lay the absolution on the corpse's breast.
pub fn lay_day(world: &mut World) -> Result<i64, String> {
    let s = world.resource::<Revenant>().clone();
    if s.ended() || s.opening.is_some() {
        return Err("The grave's spoken for.".into());
    }
    if !s.confessed() || !s.righted() {
        return Err("Not while the wrong's still on Hob.".into());
    }
    let d = defs(world);
    let day = schedule(world, "lay", false);
    world.resource_mut::<Revenant>().note(format!(
        "{} will open the grave at noon and lay the absolution on {}'s breast",
        d.keeper, d.who
    ));
    facts(world);
    Ok(day)
}

/// The reeve gives the bold leave to dig the dead up at noon and burn it.
pub fn leave(world: &mut World) -> Result<i64, String> {
    let s = world.resource::<Revenant>().clone();
    if s.ended() || s.opening.is_some() {
        return Err("The grave's spoken for.".into());
    }
    if s.told.len() < LEAVE_SIGNS && !s.wound {
        return Err("Talk isn't reason enough to dig up a neighbour.".into());
    }
    let d = defs(world);
    let now = game_hours(world);
    world.resource_mut::<Revenant>().leave_h = now;
    let day = schedule(world, "burn", false);
    world.resource_mut::<Revenant>().note(format!(
        "{} gave the bold leave: {} dug up at noon and burned",
        d.reeve, d.who
    ));
    quest_event(world, "rev_leave", &d.reeve, json!({"day": day}));
    facts(world);
    Ok(day)
}

/// Struck by night: the dead flees into its grave, and the wound will show on the corpse.
pub fn strike(world: &mut World) {
    let d = defs(world);
    let s = world.resource::<Revenant>().clone();
    if s.ended() || s.wound {
        return;
    }
    let now = game_hours(world);
    {
        let mut s = world.resource_mut::<Revenant>();
        s.wound = true;
        s.leave_h = now;
        s.note(format!(
            "you struck {} at night; it fled into its grave, and the wound will show",
            d.who
        ));
    }
    into_grave(world);
    if world.resource::<Revenant>().opening.is_none() {
        schedule(world, "burn", false);
    }
    quest_event(world, "rev_struck", &d.who, json!({}));
    quest_event(world, "rev_leave", &d.reeve, json!({"struck": true}));
    facts(world);
}

/// The grave opened at noon: laid with the absolution, or the heart burned.
pub fn open(world: &mut World) {
    let d = defs(world);
    let Some(o) = world.resource::<Revenant>().opening.clone() else {
        return;
    };
    if o.done {
        return;
    }
    let heard = match (me_at(world), grave_at(world)) {
        (Some(me), Some(g)) => flat(me, g) <= OPEN_M,
        _ => false,
    };
    let wound = world.resource::<Revenant>().wound;
    let ctx = json!({"how": o.how, "wound": wound});
    if o.how == "lay" {
        if heard {
            queue(
                world,
                vec![
                    say(&d.keeper, "RevLayOpen", ctx.clone()),
                    say(&d.keeper, "RevLayAbsolve", ctx.clone()),
                    say(&d.kin, "RevLayKin", ctx.clone()),
                ],
            );
        }
        end(world, "laid");
        {
            let mut s = world.resource_mut::<Revenant>();
            s.note(format!(
                "{} laid the absolution on {}'s breast; the grave is closed again",
                d.keeper, d.who
            ));
        }
        deed(
            world,
            "help",
            4.0,
            &format!("Helped lay {} to rest", d.who),
            &d.kin,
        );
        deed(
            world,
            "help",
            2.0,
            &format!("Watched the grave and heard {} confess", d.who),
            &d.keeper,
        );
        quest_event(world, "rev_laid", &d.keeper, json!({}));
    } else {
        if heard {
            queue(
                world,
                vec![
                    say(d.bold_one(0), "RevBurnOpen", ctx.clone()),
                    say(d.bold_one(1), "RevBurnShroud", ctx.clone()),
                    say(&d.reeve, "RevBurnStrike", ctx.clone()),
                    say(d.bold_one(2), "RevBurnBleeds", ctx.clone()),
                    say(&d.reeve, "RevBurnHeart", ctx.clone()),
                    say(&d.kin, "RevBurnKin", ctx.clone()),
                    say(d.bold_one(0), "RevBurnFire", ctx.clone()),
                ],
            );
        } else {
            burn(world);
        }
        end(world, "burned");
        let place = pyre_words(world);
        world.resource_mut::<Revenant>().note(if o.by_village {
            format!(
                "the bold dug {} up without you and burned the heart by {place}",
                d.who
            )
        } else {
            format!("{} dug up at noon, the heart burned by {place}", d.who)
        });
        if !o.by_village {
            deed(
                world,
                "desecration",
                -4.0,
                &format!("Had {} dug up and burned", d.who),
                &d.kin,
            );
            deed(
                world,
                "desecration",
                -2.0,
                &format!("Had {} dug up and burned", d.who),
                &d.keeper,
            );
        }
        quest_event(
            world,
            "rev_burned",
            &d.reeve,
            json!({"by_village": o.by_village}),
        );
    }
    {
        let mut s = world.resource_mut::<Revenant>();
        if let Some(o) = s.opening.as_mut() {
            o.done = true;
            o.heard = heard;
        }
        s.queue.retain(|x| !x.node.starts_with("RevCall"));
    }
    into_grave(world);
    facts(world);
}

// ------------------------------------------------------------------------------ the steps

/// The dead's walk: up from the grave, to the door, the name called, back down.
fn walk_step(world: &mut World) {
    let d = defs(world);
    let on = walking(world);
    let Some(grave) = grave_at(world) else {
        return;
    };
    let night = night_of(game_hours(world));
    let out = world.resource::<Revenant>().out_night;
    if !on {
        if out.is_some() && !talking(world) {
            into_grave(world);
        }
        return;
    }
    let first = world.resource::<Revenant>().begun_day.unwrap_or(night);
    let to = visit_of(&d, first, night);
    // Up from the grave, once a night.
    if out != Some(night) {
        let done = world
            .resource::<Revenant>()
            .walks
            .iter()
            .any(|w| w.night == night && w.called);
        if done {
            return;
        }
        let Some(e) = rise(world, grave) else {
            return;
        };
        {
            let mut s = world.resource_mut::<Revenant>();
            s.out_night = Some(night);
            s.back = false;
            if !s.walks.iter().any(|w| w.night == night) {
                s.walks.push(Walk {
                    night,
                    to: to.clone(),
                    called: false,
                });
            }
        }
        // The keeper keeps the watch they promised.
        if world.resource::<Revenant>().watch_night == Some(night) {
            errand(world, &d.keeper, grave, "watch the grave", 1.6);
        }
        if let Some(door) = door_of(world, &to) {
            order(world, e, json!({"move": [door.x, door.y, door.z]}));
        }
    }
    let Some(e) = body(world) else {
        return;
    };
    let real = real_now(world);
    if real >= world.resource::<Revenant>().calm_at {
        calm(world, e, CALM_S);
        world.resource_mut::<Revenant>().calm_at = real + CALM_EVERY_S;
    }
    let at = pos_of(world, e);
    let me = me_at(world);
    // The watch at the grave: the keeper conjures it.
    let s = world.resource::<Revenant>().clone();
    if s.watch_night == Some(night)
        && s.met_night != night
        && !s.confessed()
        && !talking(world)
        && let (Some(at), Some(me)) = (at, me)
        && flat(at, grave) <= MEET_M
        && flat(me, grave) <= MEET_M
    {
        conjure(world);
        return;
    }
    if !s.back {
        // At the door: the name called.
        if let (Some(at), Some(door)) = (at, door_of(world, &to))
            && flat(at, door) <= CALL_M
        {
            call(world, &to, night);
            world.resource_mut::<Revenant>().back = true;
            order(world, e, json!({"move": [grave.x, grave.y, grave.z]}));
        }
    } else if let Some(at) = at
        && flat(at, grave) <= GRAVE_M
        && !talking(world)
        && s.spawned
    {
        into_grave(world);
    }
}

/// The name called at the door (or the household woken under the weight).
fn call(world: &mut World, to: &str, night: i64) {
    let d = defs(world);
    {
        let mut s = world.resource_mut::<Revenant>();
        if let Some(w) = s.walks.iter_mut().find(|w| w.night == night) {
            if w.called {
                return;
            }
            w.called = true;
        }
        if to != d.kin && !s.sick.iter().any(|x| x == to) {
            s.sick.push(to.into());
        }
        s.note(if to == d.kin {
            format!("{} came to the bed where {} sleeps", d.who, d.kin)
        } else {
            format!("{} called {}'s name at the door", d.who, to)
        });
    }
    let heard = match (me_at(world), door_of(world, to)) {
        (Some(me), Some(door)) => flat(me, door) <= HEAR_M,
        _ => false,
    };
    if heard {
        let ctx = json!({"name": to});
        if to == d.kin {
            queue(
                world,
                vec![
                    say(&d.who, "RevCallsKin", ctx.clone()),
                    say(&d.kin, "RevKinWakes", ctx),
                ],
            );
        } else {
            queue(
                world,
                vec![
                    say(&d.who, "RevCalls", ctx.clone()),
                    say(to, "RevCalledWakes", ctx),
                ],
            );
        }
    }
    quest_event(world, "rev_called", &d.who, json!({"name": to}));
    facts(world);
}

/// The dead killed by night (Magic's, NPC AI's Died, or the name among the dead) flees into
/// its grave with the wound.
fn died_step(world: &mut World) {
    let mut c = std::mem::take(&mut world.resource_mut::<Revenant>().died);
    let deaths: Vec<Entity> = match world.get_resource::<Messages<Died>>() {
        Some(m) => c.read(m).map(|d| d.entity).collect(),
        None => Vec::new(),
    };
    world.resource_mut::<Revenant>().died = c;
    let s = world.resource::<Revenant>().clone();
    if s.ended() || s.wound || s.out_night.is_none() {
        return;
    }
    if let Some(e) = s.body
        && deaths.contains(&e)
    {
        strike(world);
    }
}

/// A night through with no name called (the dead walked unseen, its body never got there):
/// the call is made all the same.
fn dawn_step(world: &mut World) {
    let d = defs(world);
    let s = world.resource::<Revenant>().clone();
    let Some(first) = s.begun_day else {
        return;
    };
    if s.ended() || s.confessed() || s.out_night.is_some() {
        return;
    }
    for k in 0..nights_walked(world) {
        let night = first + k;
        if s.walks.iter().any(|w| w.night == night && w.called) {
            continue;
        }
        let to = visit_of(&d, first, night);
        if !s.walks.iter().any(|w| w.night == night) {
            world.resource_mut::<Revenant>().walks.push(Walk {
                night,
                to: to.clone(),
                called: false,
            });
        }
        call(world, &to, night);
    }
}

/// Mornings: the household under the weight, the called abed.
fn cry_step(world: &mut World) {
    let d = defs(world);
    let now = game_hours(world);
    let hr = hour_of(now);
    if !(CRY_FROM_H..CRY_TO_H).contains(&hr) || talking(world) {
        return;
    }
    let Some(me) = me_at(world) else {
        return;
    };
    let s = world.resource::<Revenant>().clone();
    let last = night_of(now);
    let mut cries: Vec<(String, &str, String)> = Vec::new();
    for w in s.walks.iter().filter(|w| w.called && w.night <= last) {
        let key = if w.to == d.kin {
            "kin".to_string()
        } else {
            w.to.clone()
        };
        if s.cried.contains(&key) || s.ended() {
            continue;
        }
        let node = if w.to == d.kin {
            "RevBedCry"
        } else {
            "RevCalledCry"
        };
        cries.push((key, node, w.to.clone()));
    }
    for (key, node, who) in cries {
        if where_is(world, &who).is_some_and(|p| flat(p, me) <= CRY_M) {
            world.resource_mut::<Revenant>().cried.push(key);
            queue(world, vec![say(&who, node, json!({"name": who}))]);
            return;
        }
    }
}

/// Noon: the grave opened; and left alone too long, the bold go without the player.
fn noon_step(world: &mut World) {
    let d = defs(world);
    let now = game_hours(world);
    let s = world.resource::<Revenant>().clone();
    if s.ended() {
        return;
    }
    if let Some(o) = &s.opening {
        if !o.done && (day_of(now) > o.day || (day_of(now) == o.day && hour_of(now) >= d.open_h()))
        {
            open(world);
        }
        return;
    }
    if s.begun_day.is_some() && !s.confessed() && nights_walked(world) >= d.burn_nights() {
        schedule(world, "burn", true);
        world.resource_mut::<Revenant>().note(format!(
            "the bold won't wait any longer: {} will be dug up at noon",
            d.who
        ));
        quest_event(world, "rev_village", &d.reeve, json!({}));
        facts(world);
    }
}

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Revenant::default);
    if defs(world).is_empty() {
        say_step(world);
        return;
    }
    if world.resource::<Revenant>().begun_day.is_none() {
        let d = defs(world);
        let day = day_of(game_hours(world)).max(d.from_day);
        world.resource_mut::<Revenant>().begun_day = Some(day);
    }
    if !world.resource::<Revenant>().quiet {
        died_step(world);
        walk_step(world);
        dawn_step(world);
        noon_step(world);
        cry_step(world);
    }
    say_step(world);
}

// ----------------------------------------------------------------------------- what's asked

/// Whether `who` can tell the sign `key` now.
fn can_tell(world: &mut World, s: &Revenant, key: &str, who: &str) -> bool {
    let d = defs(world);
    if who.is_empty() || s.heard(key) || s.ended() || !d.tells(key, who) {
        return false;
    }
    match key {
        "bed" => s.walks.iter().any(|w| w.called && w.to == d.kin),
        "dogs" => nights_walked(world) >= 1,
        "called" => s.sick.iter().any(|x| x == who),
        "unshriven" => !s.told.is_empty() || nights_walked(world) >= 2,
        _ => false,
    }
}

/// `story_info("revenant", owner, what)`; `what` may carry an argument after a colon
/// ("can_tell:bed").
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    world.get_resource_or_insert_with(Revenant::default);
    let (what, arg) = what.split_once(':').unwrap_or((what, ""));
    let Some(e) = owner else {
        return global(world, what, arg);
    };
    let me = crate::case::name_of(world, e);
    let d = defs(world);
    let s = world.resource::<Revenant>().clone();
    let open = !s.ended() && s.opening.is_none();
    match what {
        "can_tell" => json!(can_tell(world, &s, arg, &me)),
        "is_rev" => json!(!me.is_empty() && me == d.who),
        "is_rev_kin" => json!(!me.is_empty() && me == d.kin),
        "is_rev_keeper" => json!(!me.is_empty() && me == d.keeper),
        "is_rev_reeve" => json!(!me.is_empty() && me == d.reeve),
        "rev_was_called" => json!(s.sick.contains(&me)),
        "can_watch" => json!(
            me == d.keeper && open && !s.confessed() && !s.told.is_empty() && {
                let now = game_hours(world);
                let night = if hour_of(now) < d.walk_to() {
                    night_of(now)
                } else {
                    day_of(now)
                };
                s.watch_night != Some(night)
            }
        ),
        "can_leave" => {
            json!(me == d.reeve && open && !s.leave() && (s.told.len() >= LEAVE_SIGNS || s.wound))
        }
        "can_right" => json!(me == d.reeve && s.confessed() && !s.righted() && !s.ended()),
        "can_lay_day" => json!(me == d.keeper && open && s.confessed() && s.righted()),
        _ => global(world, what, arg),
    }
}

/// When the grave is opened, as said: "at noon today", "tomorrow at noon".
pub fn open_words(world: &World) -> String {
    let s = state_of(world);
    let Some(o) = s.opening.filter(|o| !o.done) else {
        return String::new();
    };
    let today = day_of(game_hours(world));
    if o.day <= today {
        "at noon today".into()
    } else if o.day == today + 1 {
        "tomorrow at noon".into()
    } else {
        format!("in {} days, at noon", o.day - today)
    }
}

fn global(world: &mut World, what: &str, arg: &str) -> Json {
    let d = defs(world);
    let s = world.resource::<Revenant>().clone();
    match what {
        "rev_who" => json!(d.who),
        "rev_words" => json!(d.words),
        "rev_grave" => json!(grave_words(world)),
        "rev_pyre" => json!(pyre_words(world)),
        "rev_kin" => json!(d.kin),
        "rev_keeper" => json!(d.keeper),
        "rev_reeve" => json!(d.reeve),
        "rev_wronged" => json!(d.wronged),
        "rev_wrong" => json!(d.wrong),
        "rev_signs" => json!(s.told.len()),
        "rev_heard" => json!(s.heard(arg)),
        "rev_called" => json!(s.called()),
        "rev_sick" => json!(s.sick.len()),
        "rev_name" => json!(s.ctx["name"].as_str().unwrap_or_default()),
        "rev_wound" => json!(s.wound),
        "rev_confessed" => json!(s.confessed()),
        "rev_righted" => json!(s.righted()),
        "rev_leave" => json!(s.leave()),
        "rev_opening" => json!(s.opening_how()),
        "rev_open_when" => json!(open_words(world)),
        "rev_outcome" => json!(s.outcome),
        "rev_nights" => json!(nights_walked(world)),
        "rev_walking" => json!(walking(world)),
        "rev_you" => json!(you(world)),
        "rev_you_cap" => json!(crate::arms::cap(&you(world))),
        _ => Json::Null,
    }
}

pub fn state(world: &World) -> Json {
    let Some(s) = world.get_resource::<Revenant>() else {
        return json!({"told": [], "walks": [], "notes": []});
    };
    json!({"begun_day": s.begun_day, "told": s.told, "walks": s.walks, "sick": s.sick,
           "watch_night": s.watch_night, "conjured": s.conjured, "confessed": s.confessed(),
           "righted": s.righted(), "leave": s.leave(), "wound": s.wound,
           "opening": s.opening, "outcome": s.outcome, "nights_walked": nights_walked(world),
           "walking": walking(world), "out": s.out_night.is_some(), "notes": s.notes})
}

/// A save's state put back (the body rises again when needed).
pub fn restore(world: &mut World, saved: Revenant) {
    let died = world
        .get_resource::<Messages<Died>>()
        .map(Messages::get_cursor_current);
    let mut s = world.get_resource_or_insert_with(Revenant::default);
    let quiet = s.quiet;
    *s = saved;
    s.quiet = quiet;
    if let Some(c) = died {
        s.died = c;
    }
    s.version += 1;
}

fn point(v: Option<&Json>) -> Option<DVec3> {
    let a = v?.as_array()?;
    Some(DVec3::new(
        a.first()?.as_f64()?,
        a.get(1)?.as_f64()?,
        a.get(2)?.as_f64()?,
    ))
}

fn done(r: Result<Json, String>) -> Json {
    match r {
        Ok(v) => v,
        Err(why) => json!({"ok": false, "why": why}),
    }
}

pub fn register(app: &mut App) {
    app.init_resource::<Revenant>();
    app.register_api(
        "story.revenant",
        "The dead who walk. {act: \"tell\", key, who} a sign told; {act: \"watch\"} the keeper \
         watches the grave with the player tonight; {act: \"conjure\"} the dead conjured now; \
         {act: \"confess\"}; {act: \"right\"} the wrong set right; {act: \"lay_day\"} the \
         grave opened at noon for the absolution; {act: \"leave\"} the reeve's leave to dig up \
         and burn; {act: \"strike\"} struck by night; {act: \"open\"} the grave opened now; \
         {act: \"begin\", day}; {act: \"walking\", walking?} the shots' night; {act: \"at\", \
         grave?, home?, pyre?, doors?: [[name, [x, y, z]]]} the shots' places; {act: \"quiet\", \
         quiet}. Returns the state.",
        r#"{"act": "tell", "key": "bed", "who": "Ama Brisk"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            world.get_resource_or_insert_with(Revenant::default);
            let out = match s("act").as_str() {
                "tell" => {
                    done(tell(world, &s("key"), &s("who")).map(|n| json!({"ok": true, "signs": n})))
                }
                "watch" => done(watch(world).map(|n| json!({"ok": true, "night": n}))),
                "conjure" => json!({"ok": conjure(world)}),
                "confess" => done(confess(world).map(|_| json!({"ok": true}))),
                "right" => done(right(world).map(|_| json!({"ok": true}))),
                "lay_day" => done(lay_day(world).map(|d| json!({"ok": true, "day": d}))),
                "leave" => done(leave(world).map(|d| json!({"ok": true, "day": d}))),
                "strike" => {
                    strike(world);
                    json!({"ok": true})
                }
                "open" => {
                    open(world);
                    json!({"ok": true})
                }
                "begin" => {
                    let day = args
                        .get("day")
                        .and_then(Json::as_i64)
                        .unwrap_or_else(|| day_of(game_hours(world)));
                    world.resource_mut::<Revenant>().begun_day = Some(day);
                    json!({"ok": true})
                }
                "walking" => {
                    let v = args.get("walking").and_then(Json::as_bool);
                    world.resource_mut::<Revenant>().walking = v;
                    json!({"ok": true})
                }
                "at" => {
                    // Only the places given change.
                    let mut p = world
                        .get_resource::<RevPlaces>()
                        .cloned()
                        .unwrap_or_default();
                    for (key, slot) in [
                        ("grave", &mut p.grave),
                        ("home", &mut p.home),
                        ("pyre", &mut p.pyre),
                    ] {
                        if args.get(key).is_some() {
                            *slot = point(args.get(key));
                        }
                    }
                    if let Some(Json::Array(ds)) = args.get("doors") {
                        p.doors = ds
                            .iter()
                            .filter_map(|x| {
                                let a = x.as_array()?;
                                Some((a.first()?.as_str()?.to_string(), point(a.get(1))?))
                            })
                            .collect();
                    }
                    world.insert_resource(p);
                    json!({"ok": true})
                }
                "quiet" => {
                    let q = args.get("quiet").and_then(Json::as_bool).unwrap_or(true);
                    world.resource_mut::<Revenant>().quiet = q;
                    json!({"ok": true})
                }
                "" => json!({"ok": true}),
                other => json!({"ok": false, "why": format!("no act '{other}'")}),
            };
            let mut o = out;
            if let (Json::Object(o), Json::Object(st)) = (&mut o, state(world)) {
                for (k, v) in st {
                    o.entry(k).or_insert(v);
                }
            }
            Ok(o)
        },
    );
}

/// What came of it, for the editor's panel: "laid with the absolution".
pub fn outcome_words(world: &World) -> String {
    let s = state_of(world);
    let d = defs(world);
    match s.outcome.as_str() {
        "laid" => format!("{} laid with the absolution", d.who),
        "burned" if s.opening.as_ref().is_some_and(|o| o.by_village) => {
            format!("{} dug up and burned by the bold, without you", d.who)
        }
        "burned" => format!("{} dug up, the heart burned", d.who),
        _ => match &s.opening {
            Some(o) if o.how == "lay" => {
                format!("the grave opened {} to lay {}", open_words(world), d.who)
            }
            Some(_) => format!("{} to be dug up {}", d.who, open_words(world)),
            None if walking(world) => format!("{} walks now", d.who),
            None => format!("{} walks after midnight", d.who),
        },
    }
}
