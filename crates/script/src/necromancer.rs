//! The lights on the barrow: a hill-digger with a head in a bag, hunted (Round 68, research
//! §74).
//!
//! A stranger lodges at the caravanserai and goes out after the bell. By night a lantern moves
//! on the Barrows of Ruthven, and by dusk the dead stand about on the lake flats. The places
//! files' `necromancer` names them all; in the Valley it is Bennet Crane, a hill-digger out of
//! the Tollands (STAND-IN).
//!
//! * **The signs.** What the Valley saw is told in talk ([`SIGNS`]): the watch saw the lights,
//!   the shepherd the dead on the flats, the keeper of the shrine a grave opened and its head
//!   gone, and a stranger who asked her to christen a cockerel (Forncett, 1465: a spirit called
//!   up with a christened cock on Nonmetehill); the host a lodger out every night who pays in
//!   old silver. After [`NecromancerDefs::harm_days`] nights the dead kill a ewe: harm done.
//!   Every morning cry is heard once, near the one who found it.
//! * **The warrant.** Told [`WARRANT_SIGNS`] of them, the reeve gives a warrant and puts a
//!   bounty on the digger ([`NecromancerDefs::bounty`]).
//! * **The barrow.** Digging hours, [`COME_M`] from the dig: the digger is there (Magic's
//!   necromancer, `game.mage`, calmed till words fail; a named stand-in in the editor), with a
//!   lantern on the grass. Within [`MEET_M`] the digger speaks first, once a night: taken in the reeve's
//!   name (a warrant and a persuasion), a share of the treasure for silence (the Norfolk diggers'
//!   bargains; Bracton: treasure hid from the king is "quasi crimen furti"), or a fight.
//!   Killed, the bag is the player's: a head and a book. Left alone at dawn, the digger goes back to
//!   bed and is there again the next night.
//! * **The court.** Taken, the marshal brings the digger to the cross at noon (John Crok, 1371: a
//!   Saracen's head in a bag and a book; no harm done to any, so Crok swore never to do the like
//!   and went free, and the head and the book were burned). Harm done, the digger is held for the
//!   justices. Either way the book burns and the head goes back to the keeper.
//! * **The head laid.** The keeper lays it back in its grave with an absolution on its breast
//!   (William of Newburgh V.22: the Buckingham dead laid by the bishop's scroll); the dead on
//!   the flats lie down.
//! * **The share.** Shared, the digger digs on [`LEAVE_NIGHTS`] nights and is gone with the head; word
//!   gets round half the time ([`TROVE_TOLD_P`]) and the player is presented at the view for
//!   treasure concealed: the share back and a fine ([`crate::offices::present`]).
//!
//! The places files' `necromancer` {who, words, at, lodges, reeve, marshal, keeper, shrine,
//! court, hold, from_day, dig_from, dig_to, harm_days, bounty, share, trove_fine, court_h,
//! level, signs [{key, who}]}. Lines in `necromancer.yarn` (STAND-IN). Facts: `necro_signs`,
//! `necro_warrant`, `necro_met`, `necro_outcome`, `necro_bag`, `necro_court`, `necro_harm`,
//! `necro_bounty_paid`, `necro_trove`, `necro_fled`, `barrow_laid`. Save key "necromancer".

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_core::registry::{call_api, resolve_entity};
use engine_render::{MeshRenderer, PointLight, Shape, StandardMaterial};
use engine_world::{Died, MindEffect, MindKind};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::arms::Say;
use crate::case::{PLAYER, flat, has_api, place_at, real_now, set_fact};
use crate::fair::{alive, day_of, give, hour_of, where_is};
use crate::offices::Presentment;
use crate::quest_world::{StoryWorld, game_hours, player, pos_of};

pub const NECRO_FILE: &str = "dialogue/shared/necromancer";
/// Digging hours (game hours): from an hour before midnight to half past three.
pub const DIG_FROM_H: f64 = 23.0;
pub const DIG_TO_H: f64 = 3.5;
/// The digger is at the barrow when the player comes this near the dig (meters).
pub const COME_M: f64 = 40.0;
/// The digger speaks first this near (meters).
pub const MEET_M: f64 = 8.0;
/// Signs told before the reeve gives a warrant.
pub const WARRANT_SIGNS: usize = 2;
/// Nights dug before the dead do harm (a ewe killed).
pub const HARM_DAYS: i64 = 4;
pub const BOUNTY: u64 = 20;
pub const SHARE: u64 = 30;
/// The fine for treasure concealed, on top of the share given back.
pub const TROVE_FINE: u64 = 10;
/// The court at the cross (game hours).
pub const COURT_H: f64 = 12.0;
/// Shared with: nights the digger digs on before going.
pub const LEAVE_NIGHTS: i64 = 2;
/// Word of a share gets round this often.
pub const TROVE_TOLD_P: f64 = 0.5;
/// A morning cry is heard this near the one who found it (meters), between [`CRY_FROM_H`]
/// and [`CRY_TO_H`].
pub const CRY_M: f64 = 25.0;
pub const CRY_FROM_H: f64 = 6.0;
pub const CRY_TO_H: f64 = 13.0;
/// The court's words are heard this near the cross (meters).
pub const COURT_M: f64 = 60.0;
/// Magic's necromancer's level when the places file gives none.
pub const LEVEL: u32 = 12;
pub const SAY_S: f64 = 2.6;
/// Magic's necromancer is kept calm while words last: NPC AI's calmed have no enemies and
/// follow no order to attack, so the calm is short and renewed this often (real seconds),
/// and a fight starts within [`CALM_S`] of the renewals stopping.
pub const CALM_EVERY_S: f64 = 1.0;
pub const CALM_S: f32 = 3.0;
/// The signs the Valley can tell, in the order a player is likeliest to hear them.
pub const SIGNS: [&str; 6] = ["lights", "lodger", "grave", "cockerel", "dead", "ewe"];
const KEEP: usize = 24;

// ------------------------------------------------------------------------------- the places

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SignDef {
    /// One of [`SIGNS`].
    pub key: String,
    /// Who saw it and tells it.
    pub who: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NecromancerDefs {
    /// The digger's name and words ("a hill-digger out of the Tollands").
    pub who: String,
    pub words: String,
    /// Where the digger digs (a place id).
    pub at: String,
    /// Where the digger lodges (a place id).
    pub lodges: String,
    /// Gives the warrant and the bounty; sits at the court.
    pub reeve: String,
    /// Takes the digger and burns the book.
    pub marshal: String,
    /// The keeper of the shrine, whose grave was opened.
    pub keeper: String,
    pub shrine: String,
    pub court: String,
    pub hold: String,
    pub from_day: i64,
    pub dig_from: f64,
    pub dig_to: f64,
    pub harm_days: i64,
    pub bounty: u64,
    pub share: u64,
    pub trove_fine: u64,
    pub court_h: f64,
    pub level: u32,
    pub signs: Vec<SignDef>,
}

impl NecromancerDefs {
    pub fn is_empty(&self) -> bool {
        self.who.is_empty()
    }

    pub fn extend(&mut self, o: NecromancerDefs) {
        for (mine, theirs) in [
            (&mut self.who, o.who),
            (&mut self.words, o.words),
            (&mut self.at, o.at),
            (&mut self.lodges, o.lodges),
            (&mut self.reeve, o.reeve),
            (&mut self.marshal, o.marshal),
            (&mut self.keeper, o.keeper),
            (&mut self.shrine, o.shrine),
            (&mut self.court, o.court),
            (&mut self.hold, o.hold),
        ] {
            if !theirs.is_empty() {
                *mine = theirs;
            }
        }
        for (mine, theirs) in [
            (&mut self.dig_from, o.dig_from),
            (&mut self.dig_to, o.dig_to),
            (&mut self.court_h, o.court_h),
        ] {
            if theirs > 0.0 {
                *mine = theirs;
            }
        }
        for (mine, theirs) in [
            (&mut self.bounty, o.bounty),
            (&mut self.share, o.share),
            (&mut self.trove_fine, o.trove_fine),
        ] {
            if theirs > 0 {
                *mine = theirs;
            }
        }
        for (mine, theirs) in [
            (&mut self.from_day, o.from_day),
            (&mut self.harm_days, o.harm_days),
        ] {
            if theirs > 0 {
                *mine = theirs;
            }
        }
        if o.level > 0 {
            self.level = o.level;
        }
        self.signs.extend(o.signs);
    }

    fn or(v: f64, d: f64) -> f64 {
        if v > 0.0 { v } else { d }
    }
    fn or_n(v: u64, d: u64) -> u64 {
        if v > 0 { v } else { d }
    }
    pub fn dig_from(&self) -> f64 {
        Self::or(self.dig_from, DIG_FROM_H)
    }
    pub fn dig_to(&self) -> f64 {
        Self::or(self.dig_to, DIG_TO_H)
    }
    pub fn court_h(&self) -> f64 {
        Self::or(self.court_h, COURT_H)
    }
    pub fn harm_days(&self) -> i64 {
        if self.harm_days > 0 {
            self.harm_days
        } else {
            HARM_DAYS
        }
    }
    pub fn bounty(&self) -> u64 {
        Self::or_n(self.bounty, BOUNTY)
    }
    pub fn share(&self) -> u64 {
        Self::or_n(self.share, SHARE)
    }
    pub fn trove_fine(&self) -> u64 {
        Self::or_n(self.trove_fine, TROVE_FINE)
    }
    pub fn level(&self) -> u32 {
        if self.level > 0 { self.level } else { LEVEL }
    }
    /// Who tells a sign.
    pub fn teller(&self, key: &str) -> Option<&str> {
        self.signs
            .iter()
            .find(|s| s.key == key)
            .map(|s| s.who.as_str())
    }
    /// Whether an hour is in the digging hours.
    pub fn dig_hour(&self, hr: f64) -> bool {
        let (a, b) = (self.dig_from(), self.dig_to());
        if a > b {
            hr >= a || hr < b
        } else {
            hr >= a && hr < b
        }
    }
}

pub fn defs(world: &World) -> NecromancerDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|w| w.necromancer.clone())
        .unwrap_or_default()
}

/// Where the shots put the dig, the cross, the hold, the shrine and the court's fire
/// (`story.necromancer {act: "at"}`).
#[derive(Resource, Clone, Debug, Default)]
pub struct NecroPlaces {
    pub at: Option<DVec3>,
    pub court: Option<DVec3>,
    pub hold: Option<DVec3>,
    pub shrine: Option<DVec3>,
    pub fire: Option<DVec3>,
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

/// The court at the cross, once the digger is taken.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Court {
    pub day: i64,
    pub sat: bool,
    /// "released" (sworn and let go) or "held" (for the justices).
    pub verdict: String,
    /// The player was there to hear it.
    pub heard: bool,
}

#[derive(Resource, Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Necromancer {
    /// The first night of digging (the evening of this day).
    pub begun_day: Option<i64>,
    pub told: Vec<Told>,
    /// When the reeve gave the warrant (game hours; negative none).
    pub warrant_h: f64,
    /// The last night the digger spoke first, and how often all told.
    pub met_night: i64,
    pub meetings: u32,
    /// "" (digging), "fight", "slain", "taken", "shared", "gone".
    pub outcome: String,
    pub outcome_h: f64,
    /// The dead killed a ewe.
    pub harm: bool,
    pub harm_h: f64,
    pub grave_cried: bool,
    pub ewe_cried: bool,
    /// The head: "" (with the digger), "carried" (the player has it), "keeper" (the keeper has it),
    /// "laid" (back in its grave), "gone" (away with the digger).
    pub bag: String,
    pub court: Option<Court>,
    pub bounty_paid: u64,
    pub share_paid: u64,
    /// Shared with on this night.
    pub shared_night: i64,
    /// "" , "presented", "quiet".
    pub trove: String,
    pub fled: u32,
    pub notes: Vec<String>,
    /// The line being said speaks of this.
    pub ctx: Json,
    #[serde(skip)]
    pub queue: Vec<Say>,
    #[serde(skip)]
    pub next_say: f64,
    /// The digger's body, and whether this module brought it (and takes it away).
    #[serde(skip)]
    pub body: Option<Entity>,
    #[serde(skip)]
    pub spawned: bool,
    #[serde(skip)]
    pub lamp: Option<Entity>,
    #[serde(skip)]
    pub calm_at: f64,
    /// The court's hour came: brought to the cross.
    #[serde(skip)]
    pub brought: bool,
    #[serde(skip)]
    pub died: MessageCursor<Died>,
    /// The shots' clock: digging now whatever the hour.
    #[serde(skip)]
    pub digging: Option<bool>,
    #[serde(skip)]
    pub quiet: bool,
    #[serde(skip)]
    pub version: u64,
}

impl Default for Necromancer {
    fn default() -> Self {
        Necromancer {
            begun_day: None,
            told: Vec::new(),
            warrant_h: -1.0,
            met_night: i64::MIN,
            meetings: 0,
            outcome: String::new(),
            outcome_h: 0.0,
            harm: false,
            harm_h: 0.0,
            grave_cried: false,
            ewe_cried: false,
            bag: String::new(),
            court: None,
            bounty_paid: 0,
            share_paid: 0,
            shared_night: 0,
            trove: String::new(),
            fled: 0,
            notes: Vec::new(),
            ctx: Json::Null,
            queue: Vec::new(),
            next_say: 0.0,
            body: None,
            spawned: false,
            lamp: None,
            calm_at: 0.0,
            brought: false,
            died: MessageCursor::default(),
            digging: None,
            quiet: false,
            version: 0,
        }
    }
}

impl Necromancer {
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

    /// Done with: killed, taken, or gone with the head.
    pub fn ended(&self) -> bool {
        matches!(self.outcome.as_str(), "slain" | "taken" | "gone")
    }

    pub fn warrant(&self) -> bool {
        self.warrant_h >= 0.0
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

fn state_of(world: &World) -> Necromancer {
    world
        .get_resource::<Necromancer>()
        .cloned()
        .unwrap_or_default()
}

/// Nights dug through to the end (dawn past), up to now or the night it was done with.
pub fn nights_dug(world: &World) -> i64 {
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
    // Night n (its evening on day n) is through at day n + 1, dig_to.
    let through = ((now - d.dig_to()) / 24.0).floor() as i64 - 1;
    (through - first + 1).max(0)
}

/// Whether the digger is at the barrow now: the digging hours of a night since it began, not done
/// with, and (shared with) not past the last nights.
pub fn digging(world: &World) -> bool {
    let s = state_of(world);
    if let Some(d) = s.digging {
        return d && !s.ended();
    }
    let d = defs(world);
    let now = game_hours(world);
    let Some(first) = s.begun_day else {
        return false;
    };
    let night = night_of(now);
    if s.ended() || night < first || !d.dig_hour(hour_of(now)) {
        return false;
    }
    s.outcome != "shared" || night <= s.shared_night + LEAVE_NIGHTS
}

fn roll(who: &str, night: i64, what: &str) -> f64 {
    let mut x: u64 = 0xcbf29ce484222325;
    for b in who.bytes().chain(what.bytes()).chain(night.to_le_bytes()) {
        x ^= u64::from(b);
        x = x.wrapping_mul(0x100000001b3);
    }
    (x >> 11) as f64 / (1u64 << 53) as f64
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
    let mut s = world.resource_mut::<Necromancer>();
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

/// The book and the bag to the fire: what is laid there to burn catches (a pyre, a brazier the
/// game or a shot put at the court's fire). Only that: the ground round the cross never does, so a
/// court on the green sets no grass fire, and with nothing laid the burning is in words only.
fn burn(world: &mut World) {
    let Some(f) = world.get_resource::<NecroPlaces>().and_then(|p| p.fire) else {
        return;
    };
    let laid: Vec<Entity> = world
        .query_filtered::<Entity, With<engine_world::Combustible>>()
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
        let s = world.resource::<Necromancer>();
        if s.queue.is_empty() || real < s.next_say {
            return;
        }
        s.queue[0].clone()
    };
    {
        let mut s = world.resource_mut::<Necromancer>();
        s.queue.remove(0);
        s.next_say = real + SAY_S;
        if !next.ctx.is_null() {
            s.ctx = next.ctx.clone();
        }
        s.version += 1;
    }
    if has_api(world, "story.bark") && alive(world, &next.owner) {
        let _ = call_api(
            world,
            "story.bark",
            json!({"path": NECRO_FILE, "node": next.node, "owner": next.owner}),
        );
    }
    if next.node == "NecroCourtBurns" {
        burn(world);
    }
}

fn me_at(world: &mut World) -> Option<DVec3> {
    player(world).and_then(|e| pos_of(world, e))
}

fn dig_at(world: &mut World) -> Option<DVec3> {
    if let Some(p) = world.get_resource::<NecroPlaces>().and_then(|p| p.at) {
        return Some(p);
    }
    let d = defs(world);
    place_at(world, &d.at)
}

fn court_at(world: &mut World) -> Option<DVec3> {
    if let Some(p) = world.get_resource::<NecroPlaces>().and_then(|p| p.court) {
        return Some(p);
    }
    let d = defs(world);
    place_at(world, &d.court).or_else(|| crate::arms::court_at(world))
}

fn hold_at(world: &mut World) -> Option<DVec3> {
    if let Some(p) = world.get_resource::<NecroPlaces>().and_then(|p| p.hold) {
        return Some(p);
    }
    let d = defs(world);
    place_at(world, &d.hold).or_else(|| court_at(world))
}

/// The dig's words: "the Barrows of Ruthven".
fn dig_words(world: &World) -> String {
    let d = defs(world);
    world
        .get_resource::<StoryWorld>()
        .and_then(|w| w.place(&d.at).map(|p| p.title()))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "the barrows".into())
}

fn you(world: &mut World) -> String {
    crate::offices::you(world)
}

fn facts(world: &mut World) {
    let s = world.resource::<Necromancer>().clone();
    set_fact(world, "necro_outcome", json!(s.outcome));
    set_fact(world, "necro_bag", json!(s.bag));
    set_fact(world, "necro_signs", json!(s.told.len()));
    set_fact(world, "necro_warrant", json!(s.warrant()));
    set_fact(world, "necro_met", json!(s.meetings));
    set_fact(world, "necro_harm", json!(s.harm));
    set_fact(world, "necro_bounty_paid", json!(s.bounty_paid > 0));
    set_fact(world, "necro_trove", json!(s.trove));
    set_fact(world, "necro_fled", json!(s.fled));
    set_fact(
        world,
        "necro_court",
        json!(
            s.court
                .as_ref()
                .map(|c| c.verdict.clone())
                .unwrap_or_default()
        ),
    );
    set_fact(world, "barrow_laid", json!(s.bag == "laid"));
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

/// The digger's body, if there is one now (the name found, else the one brought).
fn body(world: &mut World) -> Option<Entity> {
    let who = defs(world).who;
    let kept = world.resource::<Necromancer>().body;
    if let Some(e) = kept
        && world.get_entity(e).is_ok()
    {
        return Some(e);
    }
    let found = if who.is_empty() {
        None
    } else {
        crate::story::named(world, &who)
    };
    world.resource_mut::<Necromancer>().body = found;
    found
}

/// Brings the digger to the barrow: Magic's necromancer where the game has one (calmed till
/// the talk turns to a fight), else whoever bears the name already.
fn bring(world: &mut World, dig: DVec3) -> Option<Entity> {
    if let Some(e) = body(world) {
        return Some(e);
    }
    let d = defs(world);
    if d.who.is_empty() || !has_api(world, "game.mage") {
        return None;
    }
    let at = dig + DVec3::new(1.4, 0.0, 0.3);
    let v = call_api(
        world,
        "game.mage",
        json!({"calling": "necromancer", "at": [at.x, at.y, at.z],
               "face": [dig.x, dig.y, dig.z], "level": d.level(), "name": d.who}),
    )
    .ok()?;
    let e = resolve_entity(world, &v["id"]).ok()?;
    calm(world, e, CALM_S);
    let mut s = world.resource_mut::<Necromancer>();
    s.body = Some(e);
    s.spawned = true;
    s.calm_at = 0.0;
    s.note(format!(
        "{} is at the barrow with a lantern and a spade",
        d.who
    ));
    Some(e)
}

/// Takes away a body this module brought (the player well off).
fn take_away(world: &mut World) {
    let (e, spawned) = {
        let s = world.resource::<Necromancer>();
        (s.body, s.spawned)
    };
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
    let mut s = world.resource_mut::<Necromancer>();
    s.body = None;
    s.spawned = false;
}

/// The digger's lantern on the grass by the dig: the lights on the barrow.
fn lamp(world: &mut World, on: bool) {
    let have = world.resource::<Necromancer>().lamp;
    match (on, have) {
        (true, None) => {
            let Some(dig) = dig_at(world) else {
                return;
            };
            let at = dig + DVec3::new(0.7, 0.0, -0.5);
            let warm = [1.0, 0.62, 0.3];
            let root = world
                .spawn((
                    Name::new("barrow lantern"),
                    Transform::from_xyz(at.x, at.y + 0.12, at.z),
                    MeshRenderer::new(
                        Shape::Cylinder {
                            radius: 0.07,
                            height: 0.22,
                            segments: 12,
                        },
                        StandardMaterial::color(0.25, 0.18, 0.1).with_emissive(warm, 6.0),
                    )
                    .without_shadows(),
                ))
                .id();
            world.spawn((
                Transform::from_xyz(0.0, 0.25, 0.0),
                PointLight {
                    color: warm,
                    intensity_lm: 160.0,
                    range: 11.0,
                    radius: 0.05,
                },
                ChildOf(root),
            ));
            world.resource_mut::<Necromancer>().lamp = Some(root);
        }
        (false, Some(e)) => {
            if let Ok(em) = world.get_entity_mut(e) {
                em.despawn();
            }
            world.resource_mut::<Necromancer>().lamp = None;
        }
        _ => {}
    }
}

/// Puts a body down at a spot, facing another.
fn put(world: &mut World, e: Entity, at: DVec3, face: DVec3) {
    crate::quest_world::put_feet(world, e, at);
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        let dir = (face - at) * DVec3::new(1.0, 0.0, 1.0);
        if dir.length_squared() > 1e-6 {
            t.look_to(dir.normalize().as_vec3(), Vec3::Y);
        }
    }
}

// ------------------------------------------------------------------------------ the acts

/// The player is told a sign by `who` (in talk: `<<necro_tell lights>>`).
pub fn tell(world: &mut World, key: &str, who: &str) -> Result<usize, String> {
    if !SIGNS.contains(&key) {
        return Err(format!("no sign '{key}'"));
    }
    let now = game_hours(world);
    let first = {
        let s = world.resource::<Necromancer>();
        if s.heard(key) {
            return Ok(s.told.len());
        }
        s.told.is_empty() && s.meetings == 0
    };
    let n = {
        let mut s = world.resource_mut::<Necromancer>();
        s.told.push(Told {
            key: key.into(),
            who: who.into(),
            h: now,
        });
        let n = s.told.len();
        s.note(format!("{who} told you of the {key}"));
        n
    };
    if first {
        quest_event(world, "necro_begun", who, json!({"sign": key}));
    }
    quest_event(world, "necro_sign", who, json!({"sign": key, "signs": n}));
    facts(world);
    Ok(n)
}

pub fn warrant(world: &mut World) -> Result<u64, String> {
    let d = defs(world);
    let s = world.resource::<Necromancer>().clone();
    if s.warrant() {
        return Err("The warrant's given already.".into());
    }
    if s.told.len() < WARRANT_SIGNS {
        return Err("Lights and talk. Bring me more than that.".into());
    }
    let now = game_hours(world);
    {
        let mut s = world.resource_mut::<Necromancer>();
        s.warrant_h = now;
        s.note(format!(
            "{} gave you a warrant for {}, and {} chits on the digger's head",
            d.reeve,
            d.who,
            d.bounty()
        ));
    }
    quest_event(
        world,
        "necro_warrant",
        &d.reeve,
        json!({"bounty": d.bounty()}),
    );
    facts(world);
    Ok(d.bounty())
}

/// The digger speaks first, at the barrow (once a night).
pub fn meet(world: &mut World) -> bool {
    let d = defs(world);
    let night = night_of(game_hours(world));
    let first = {
        let mut s = world.resource_mut::<Necromancer>();
        s.met_night = night;
        s.meetings += 1;
        s.told.is_empty() && s.meetings == 1
    };
    if first {
        quest_event(world, "necro_begun", &d.who, json!({"sign": "met"}));
    }
    quest_event(world, "necro_met", &d.who, json!({}));
    facts(world);
    has_api(world, "story.start")
        && call_api(
            world,
            "story.start",
            json!({"path": NECRO_FILE, "node": "NecroMeets", "owner": d.who}),
        )
        .is_ok()
}

fn end(world: &mut World, outcome: &str) {
    let now = game_hours(world);
    let mut s = world.resource_mut::<Necromancer>();
    s.outcome = outcome.into();
    s.outcome_h = now;
    s.version += 1;
}

/// The dead the digger raised lie down for good (Magic's bones scattered round the dig).
fn lay_the_dead(world: &mut World) {
    if let Some(dig) = dig_at(world)
        && has_api(world, "magic.scatter")
    {
        let _ = call_api(
            world,
            "magic.scatter",
            json!({"at": [dig.x, dig.y, dig.z], "reach": 40.0}),
        );
    }
}

/// Taken in the reeve's name: led to the hold, the court at noon.
pub fn take(world: &mut World) -> Result<i64, String> {
    let d = defs(world);
    let s = world.resource::<Necromancer>().clone();
    if s.ended() {
        return Err("It's done with.".into());
    }
    if !s.warrant() {
        return Err("You've no warrant.".into());
    }
    let now = game_hours(world);
    let day = if hour_of(now) < d.court_h() - 4.0 {
        day_of(now)
    } else {
        day_of(now) + 1
    };
    end(world, "taken");
    {
        let mut s = world.resource_mut::<Necromancer>();
        s.court = Some(Court {
            day,
            ..Default::default()
        });
        s.brought = false;
        s.note(format!(
            "you took {} in the reeve's name; the court sits at the cross at noon",
            d.who
        ));
    }
    if let Some(e) = body(world) {
        calm(world, e, CALM_S);
        if let Some(h) = hold_at(world) {
            order(world, e, json!({"move": [h.x, h.y, h.z]}));
        }
    }
    lay_the_dead(world);
    quest_event(world, "necro_taken", &d.who, json!({"day": day}));
    facts(world);
    Ok(day)
}

/// Half of what the digger finds, and the player never saw them.
pub fn share(world: &mut World) -> Result<u64, String> {
    let d = defs(world);
    let s = world.resource::<Necromancer>().clone();
    if s.ended() || s.outcome == "shared" {
        return Err("It's done with.".into());
    }
    let night = night_of(game_hours(world));
    give(world, d.share());
    end(world, "shared");
    {
        let mut s = world.resource_mut::<Necromancer>();
        s.share_paid += d.share();
        s.shared_night = night;
        s.note(format!(
            "{} gave you {} chits of old silver to see nothing",
            d.who,
            d.share()
        ));
    }
    quest_event(world, "necro_shared", &d.who, json!({"share": d.share()}));
    facts(world);
    Ok(d.share())
}

/// Words failed: the digger fights.
pub fn fight(world: &mut World) {
    let d = defs(world);
    if world.resource::<Necromancer>().ended() {
        return;
    }
    end(world, "fight");
    world
        .resource_mut::<Necromancer>()
        .note(format!("{} came at you", d.who));
    if let Some(e) = body(world)
        && let Some(me) = player(world)
    {
        order(world, e, json!("clear"));
        order(world, e, json!({"attack": me.to_bits()}));
    }
    facts(world);
}

/// The digger fell: the bag is the player's.
pub fn slain(world: &mut World) {
    let d = defs(world);
    if world.resource::<Necromancer>().ended() {
        return;
    }
    end(world, "slain");
    {
        let mut s = world.resource_mut::<Necromancer>();
        s.bag = "carried".into();
        s.note(format!(
            "{} is dead; you took the bag from the body: a head in it, and a book",
            d.who
        ));
    }
    lay_the_dead(world);
    quest_event(world, "necro_slain", &d.who, json!({}));
    quest_event(world, "necro_bag", &d.who, json!({"how": "slain"}));
    facts(world);
}

pub fn bounty(world: &mut World) -> Result<u64, String> {
    let d = defs(world);
    let s = world.resource::<Necromancer>().clone();
    if !can_bounty(&s) {
        return Err("Nothing's owed you.".into());
    }
    give(world, d.bounty());
    {
        let mut s = world.resource_mut::<Necromancer>();
        s.bounty_paid = d.bounty();
        s.note(format!(
            "{} paid you the bounty, {} chits",
            d.reeve,
            d.bounty()
        ));
    }
    quest_event(
        world,
        "necro_bounty",
        &d.reeve,
        json!({"chits": d.bounty()}),
    );
    facts(world);
    Ok(d.bounty())
}

fn can_bounty(s: &Necromancer) -> bool {
    s.warrant()
        && s.bounty_paid == 0
        && (s.outcome == "slain"
            || (s.outcome == "taken" && s.court.as_ref().is_some_and(|c| c.sat)))
}

/// The keeper lays the head back in its grave.
pub fn lay(world: &mut World) -> Result<(), String> {
    let d = defs(world);
    let bag = world.resource::<Necromancer>().bag.clone();
    if bag != "carried" && bag != "keeper" {
        return Err("There's nothing to lay.".into());
    }
    {
        let mut s = world.resource_mut::<Necromancer>();
        s.bag = "laid".into();
        s.note(format!(
            "{} laid the head back in its grave, the absolution on its breast",
            d.keeper
        ));
    }
    quest_event(world, "necro_laid", &d.keeper, json!({}));
    facts(world);
    Ok(())
}

/// The dead kill a ewe: harm done.
pub fn harm(world: &mut World) {
    let d = defs(world);
    let now = game_hours(world);
    {
        let mut s = world.resource_mut::<Necromancer>();
        if s.harm || s.ended() {
            return;
        }
        s.harm = true;
        s.harm_h = now;
        s.note("the dead killed a ewe on the lake flats: harm done".into());
    }
    let joss = d.teller("ewe").unwrap_or_default().to_string();
    quest_event(world, "necro_harm", &joss, json!({}));
    facts(world);
}

/// The court at the cross: sworn and released (no harm done), or held for the justices.
pub fn sit(world: &mut World) {
    let d = defs(world);
    let s = world.resource::<Necromancer>().clone();
    let Some(court) = s.court.clone() else {
        return;
    };
    if court.sat {
        return;
    }
    let verdict = if s.harm { "held" } else { "released" };
    let near = match (me_at(world), court_at(world)) {
        (Some(me), Some(c)) => flat(me, c) <= COURT_M,
        _ => false,
    };
    {
        let mut s = world.resource_mut::<Necromancer>();
        if let Some(c) = s.court.as_mut() {
            c.sat = true;
            c.verdict = verdict.into();
            c.heard = near;
        }
        s.bag = "keeper".into();
        s.note(if verdict == "held" {
            format!(
                "the court held {} for the justices; the book burned, the head went to {}",
                d.who, d.keeper
            )
        } else {
            format!(
                "{} swore at the cross never to do the like and went free; the book burned, \
                 the head went to {}",
                d.who, d.keeper
            )
        });
    }
    if near {
        let ctx = json!({"verdict": verdict});
        let mut says = vec![
            say(&d.reeve, "NecroCourtCalls", ctx.clone()),
            say(&d.marshal, "NecroCourtCharge", ctx.clone()),
        ];
        if verdict == "held" {
            says.push(say(&d.who, "NecroCourtSilent", ctx.clone()));
            says.push(say(&d.reeve, "NecroCourtHeld", ctx.clone()));
        } else {
            says.push(say(&d.who, "NecroCourtSwears", ctx.clone()));
            says.push(say(&d.reeve, "NecroCourtReleased", ctx.clone()));
        }
        says.push(say(&d.marshal, "NecroCourtBurns", ctx.clone()));
        says.push(say(&d.keeper, "NecroCourtHead", ctx));
        queue(world, says);
    }
    // Heard, the fire is lit on the marshal's word; else now.
    if !near {
        burn(world);
    }
    quest_event(world, "necro_court", &d.reeve, json!({"verdict": verdict}));
    quest_event(world, "necro_bag", &d.keeper, json!({"how": "court"}));
    facts(world);
}

// ------------------------------------------------------------------------------- the steps

/// Morning cries: the keeper's opened grave, the shepherd's ewe.
fn cry_step(world: &mut World) {
    let d = defs(world);
    let now = game_hours(world);
    let hr = hour_of(now);
    if !(CRY_FROM_H..CRY_TO_H).contains(&hr) {
        return;
    }
    let Some(me) = me_at(world) else {
        return;
    };
    let s = world.resource::<Necromancer>().clone();
    let near = |world: &mut World, who: &str| {
        !who.is_empty() && where_is(world, who).is_some_and(|p| flat(p, me) <= CRY_M)
    };
    let keeper = d.teller("grave").unwrap_or(&d.keeper).to_string();
    if !s.grave_cried && !s.heard("grave") && nights_dug(world) >= 1 && near(world, &keeper) {
        world.resource_mut::<Necromancer>().grave_cried = true;
        queue(world, vec![say(&keeper, "NecroGraveCry", Json::Null)]);
    }
    let joss = d.teller("ewe").unwrap_or_default().to_string();
    if s.harm && !s.ewe_cried && !s.heard("ewe") && near(world, &joss) {
        world.resource_mut::<Necromancer>().ewe_cried = true;
        queue(world, vec![say(&joss, "NecroEweCry", Json::Null)]);
    }
}

/// The barrow by night: the lantern, the digger brought when the player comes near, their
/// words when they come nearer, taken away at dawn.
fn barrow_step(world: &mut World) {
    let d = defs(world);
    let on = digging(world);
    lamp(world, on);
    let me = me_at(world);
    let dig = dig_at(world);
    let outcome = world.resource::<Necromancer>().outcome.clone();
    if on {
        if let (Some(me), Some(dig)) = (me, dig)
            && flat(me, dig) <= COME_M
        {
            bring(world, dig);
        }
    } else {
        // Dawn: a fight not won is broken off; the digger goes home to bed.
        if outcome == "fight" {
            {
                let mut s = world.resource_mut::<Necromancer>();
                s.outcome.clear();
                s.fled += 1;
                s.note(format!("{} got away in the dark", d.who));
            }
            facts(world);
        }
        if outcome != "taken" {
            let far = match (me, body(world).and_then(|e| pos_of(world, e))) {
                (Some(me), Some(at)) => flat(me, at) > 30.0,
                _ => true,
            };
            if far {
                take_away(world);
            }
        }
    }
    let Some(e) = body(world) else {
        return;
    };
    let real = real_now(world);
    let outcome = world.resource::<Necromancer>().outcome.clone();
    if outcome != "fight" && real >= world.resource::<Necromancer>().calm_at {
        calm(world, e, CALM_S);
        world.resource_mut::<Necromancer>().calm_at = real + CALM_EVERY_S;
    }
    let night = night_of(game_hours(world));
    let met = world.resource::<Necromancer>().met_night == night;
    if on && outcome.is_empty() && !met && !crate::arms::talking(world) {
        let near = match (me, pos_of(world, e)) {
            (Some(me), Some(at)) => flat(me, at) <= MEET_M,
            _ => false,
        };
        if near {
            meet(world);
        }
    }
}

/// The digger fell (Magic's Died, or the name among the dead).
fn died_step(world: &mut World) {
    let mut c = std::mem::take(&mut world.resource_mut::<Necromancer>().died);
    let deaths: Vec<Entity> = match world.get_resource::<Messages<Died>>() {
        Some(m) => c.read(m).map(|d| d.entity).collect(),
        None => Vec::new(),
    };
    world.resource_mut::<Necromancer>().died = c;
    let s = world.resource::<Necromancer>().clone();
    if s.ended() {
        return;
    }
    let who = defs(world).who;
    let by_died = s.body.is_some_and(|b| deaths.contains(&b));

    let by_name = !who.is_empty()
        && world
            .get_resource::<StoryWorld>()
            .is_some_and(|w| w.dead.iter().any(|d| *d == who));
    if by_died || by_name {
        slain(world);
    }
}

/// The court's day: brought to the cross an hour before, the court at its hour; after it,
/// released, the digger walks off; held, back to the hold.
fn court_step(world: &mut World) {
    let d = defs(world);
    let s = world.resource::<Necromancer>().clone();
    let Some(court) = s.court.clone() else {
        return;
    };
    let now = game_hours(world);
    let at = court.day as f64 * 24.0 + d.court_h();
    if !court.sat && now >= at - 1.0 && !s.brought {
        world.resource_mut::<Necromancer>().brought = true;
        if let (Some(e), Some(c)) = (body(world), court_at(world)) {
            let spot = c + DVec3::new(1.6, 0.0, 0.8);
            let seen = me_at(world)
                .zip(pos_of(world, e))
                .is_some_and(|(me, p)| flat(me, p) < 25.0);
            if seen {
                order(world, e, json!({"move": [spot.x, spot.y, spot.z]}));
            } else {
                put(world, e, spot, c);
            }
        }
    }
    if !court.sat && now >= at {
        sit(world);
    }
    if court.sat
        && now >= at + 0.5
        && court.verdict == "held"
        && let (Some(e), Some(h)) = (body(world), hold_at(world))
    {
        order(world, e, json!({"move": [h.x, h.y, h.z]}));
    }
    if court.sat && now >= at + 1.0 {
        let far = match (me_at(world), body(world).and_then(|e| pos_of(world, e))) {
            (Some(me), Some(p)) => flat(me, p) > 30.0,
            _ => true,
        };
        if far {
            take_away(world);
        }
    }
}

/// The nights: the ewe killed after enough of them; shared with, gone after the last, and
/// word of the share got round or not.
fn nights_step(world: &mut World) {
    let d = defs(world);
    let n = nights_dug(world);
    let s = world.resource::<Necromancer>().clone();
    if !s.harm && !s.ended() && n >= d.harm_days() {
        harm(world);
    }
    let now = game_hours(world);
    // Gone at the dawn after the last night dug.
    let last = (s.shared_night + LEAVE_NIGHTS + 1) as f64 * 24.0 + d.dig_to();
    if s.outcome == "shared" && now >= last {
        end(world, "gone");
        let told = roll(&d.who, s.shared_night, "trove") < TROVE_TOLD_P;
        let fine = s.share_paid + d.trove_fine();
        {
            let mut st = world.resource_mut::<Necromancer>();
            st.bag = "gone".into();
            st.trove = if told { "presented" } else { "quiet" }.into();
            st.note(format!(
                "{} is gone from the Valley with the head{}",
                d.who,
                if told {
                    "; word of your share got round"
                } else {
                    ""
                }
            ));
        }
        if told {
            let by = if d.marshal.is_empty() {
                d.reeve.clone()
            } else {
                d.marshal.clone()
            };
            crate::offices::present(
                world,
                Presentment {
                    key: format!("trove:{}", s.shared_night),
                    by,
                    who: PLAYER.into(),
                    kind: "trove".into(),
                    fault: format!(
                        "a share of treasure dug out of {} and hid from the escheator",
                        dig_words(world)
                    ),
                    fine,
                    still: false,
                    day: day_of(now),
                    h: now,
                    paid: false,
                },
            );
        }
        quest_event(world, "necro_gone", &d.who, json!({"told": told}));
        facts(world);
    }
}

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Necromancer::default);
    if defs(world).is_empty() {
        say_step(world);
        return;
    }
    if world.resource::<Necromancer>().begun_day.is_none() {
        let d = defs(world);
        let day = day_of(game_hours(world)).max(d.from_day);
        world.resource_mut::<Necromancer>().begun_day = Some(day);
    }
    if !world.resource::<Necromancer>().quiet {
        died_step(world);
        nights_step(world);
        barrow_step(world);
        court_step(world);
        cry_step(world);
    }
    say_step(world);
}

// ----------------------------------------------------------------------------- what's asked

/// Whether `who` can tell the sign `key` now.
fn can_tell(world: &mut World, s: &Necromancer, key: &str, who: &str) -> bool {
    let d = defs(world);
    if who.is_empty() || s.heard(key) || s.ended() || d.teller(key) != Some(who) {
        return false;
    }
    let n = nights_dug(world);
    match key {
        "cockerel" => s.begun_day.is_some(),
        "lights" | "lodger" | "grave" => n >= 1,
        "dead" => n >= 2,
        "ewe" => s.harm,
        _ => false,
    }
}

/// `story_info("necromancer", owner, what)`; `what` may carry an argument after a colon
/// ("can_tell:lights").
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    world.get_resource_or_insert_with(Necromancer::default);
    let (what, arg) = what.split_once(':').unwrap_or((what, ""));
    let Some(e) = owner else {
        return global(world, what, arg);
    };
    let me = crate::case::name_of(world, e);
    let d = defs(world);
    let s = world.resource::<Necromancer>().clone();
    match what {
        "can_tell" => json!(can_tell(world, &s, arg, &me)),
        "is_necro" => json!(!me.is_empty() && me == d.who),
        "is_necro_reeve" => json!(!me.is_empty() && me == d.reeve),
        "is_necro_keeper" => json!(!me.is_empty() && me == d.keeper),
        "can_warrant" => json!(
            !me.is_empty()
                && me == d.reeve
                && !s.warrant()
                && !s.ended()
                && s.told.len() >= WARRANT_SIGNS
        ),
        "can_bounty" => json!(!me.is_empty() && me == d.reeve && can_bounty(&s)),
        "can_lay" => {
            json!(!me.is_empty() && me == d.keeper && (s.bag == "carried" || s.bag == "keeper"))
        }
        _ => global(world, what, arg),
    }
}

/// When the court sits, as said: "at noon today", "tomorrow at noon".
fn court_words(world: &World) -> String {
    let s = state_of(world);
    let Some(c) = s.court.filter(|c| !c.sat) else {
        return String::new();
    };
    let today = day_of(game_hours(world));
    if c.day <= today {
        "at noon today".into()
    } else if c.day == today + 1 {
        "tomorrow at noon".into()
    } else {
        format!("in {} days, at noon", c.day - today)
    }
}

fn global(world: &mut World, what: &str, arg: &str) -> Json {
    let d = defs(world);
    let s = world.resource::<Necromancer>().clone();
    match what {
        "necro_who" => json!(d.who),
        "necro_words" => json!(d.words),
        "necro_place" => json!(dig_words(world)),
        "necro_signs" => json!(s.told.len()),
        "necro_heard" => json!(s.heard(arg)),
        "necro_warrant" => json!(s.warrant()),
        "necro_outcome" => json!(s.outcome),
        "necro_bag" => json!(s.bag),
        "necro_harm" => json!(s.harm),
        "necro_meetings" => json!(s.meetings),
        "necro_bounty" => json!(d.bounty()),
        "necro_share" => json!(d.share()),
        "necro_digging" => json!(digging(world)),
        "necro_court_when" => json!(court_words(world)),
        "necro_court" => json!(s.court.map(|c| c.verdict).unwrap_or_default()),
        "necro_keeper" => json!(d.keeper),
        "necro_reeve" => json!(d.reeve),
        "necro_you" => json!(you(world)),
        "necro_you_cap" => json!(crate::arms::cap(&you(world))),
        _ => Json::Null,
    }
}

pub fn state(world: &World) -> Json {
    let Some(s) = world.get_resource::<Necromancer>() else {
        return json!({"told": [], "notes": []});
    };
    json!({"begun_day": s.begun_day, "told": s.told, "warrant": s.warrant(),
           "meetings": s.meetings, "outcome": s.outcome, "harm": s.harm, "bag": s.bag,
           "court": s.court, "bounty_paid": s.bounty_paid, "share_paid": s.share_paid,
           "trove": s.trove, "fled": s.fled, "nights_dug": nights_dug(world),
           "digging": digging(world), "notes": s.notes})
}

/// A save's state put back (the body and the lantern are brought again when needed).
pub fn restore(world: &mut World, saved: Necromancer) {
    lamp(world, false);
    let died = world
        .get_resource::<Messages<Died>>()
        .map(Messages::get_cursor_current);
    let mut s = world.get_resource_or_insert_with(Necromancer::default);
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
    app.init_resource::<Necromancer>();
    app.register_api(
        "story.necromancer",
        "The lights on the barrow: the hill-digger hunted. {act: \"tell\", key, who} a sign \
         told; {act: \"warrant\"} the reeve's warrant; {act: \"meet\"} the digger speaks first now; \
         {act: \"take\"} taken in the reeve's name; {act: \"share\"} half for silence; {act: \
         \"fight\"}; {act: \"slain\"}; {act: \"bounty\"}; {act: \"lay\"} the head laid again; \
         {act: \"harm\"} the dead kill a ewe; {act: \"sit\"} the court sits now; {act: \
         \"begin\", day}; {act: \"digging\", digging?} the shots' night; {act: \"at\", at?, \
         court?, hold?, shrine?, fire?} the shots' places; {act: \"quiet\", quiet}. Returns the state.",
        r#"{"act": "tell", "key": "lights", "who": "Corran Pike"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            world.get_resource_or_insert_with(Necromancer::default);
            let out = match s("act").as_str() {
                "tell" => done(tell(world, &s("key"), &s("who")).map(|n| json!({"ok": true, "signs": n}))),
                "warrant" => done(warrant(world).map(|b| json!({"ok": true, "bounty": b}))),
                "meet" => json!({"ok": meet(world)}),
                "take" => done(take(world).map(|d| json!({"ok": true, "court_day": d}))),
                "share" => done(share(world).map(|c| json!({"ok": true, "share": c}))),
                "fight" => {
                    fight(world);
                    json!({"ok": true})
                }
                "slain" => {
                    slain(world);
                    json!({"ok": true})
                }
                "bounty" => done(bounty(world).map(|c| json!({"ok": true, "chits": c}))),
                "lay" => done(lay(world).map(|_| json!({"ok": true}))),
                "harm" => {
                    harm(world);
                    json!({"ok": true})
                }
                "sit" => {
                    sit(world);
                    json!({"ok": true})
                }
                "leave" => {
                    let who = defs(world).who;
                    world
                        .resource_mut::<Necromancer>()
                        .note(format!("you left {who} to the digging"));
                    json!({"ok": true})
                }
                "begin" => {
                    let day = args
                        .get("day")
                        .and_then(Json::as_i64)
                        .unwrap_or_else(|| day_of(game_hours(world)));
                    world.resource_mut::<Necromancer>().begun_day = Some(day);
                    json!({"ok": true})
                }
                "digging" => {
                    let v = args.get("digging").and_then(Json::as_bool);
                    world.resource_mut::<Necromancer>().digging = v;
                    json!({"ok": true})
                }
                "at" => {
                    // Only the places given change.
                    let mut p = world.get_resource::<NecroPlaces>().cloned().unwrap_or_default();
                    for (key, slot) in [
                        ("at", &mut p.at),
                        ("court", &mut p.court),
                        ("hold", &mut p.hold),
                        ("shrine", &mut p.shrine),
                        ("fire", &mut p.fire),
                    ] {
                        if args.get(key).is_some() {
                            *slot = point(args.get(key));
                        }
                    }
                    world.insert_resource(p);
                    lamp(world, false);
                    json!({"ok": true})
                }
                "quiet" => {
                    let q = args.get("quiet").and_then(Json::as_bool).unwrap_or(true);
                    world.resource_mut::<Necromancer>().quiet = q;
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

/// What came of it, for the editor's panel: "taken; the court sits tomorrow at noon".
pub fn outcome_words(world: &World) -> String {
    let s = state_of(world);
    let d = defs(world);
    match s.outcome.as_str() {
        "" if s.meetings > 0 => format!("{} digs on; met {} times", d.who, s.meetings),
        "" => format!("{} digs by night, unmet", d.who),
        "fight" => format!("fighting {}", d.who),
        "slain" => format!("{} slain; the bag carried", d.who),
        "taken" => match &s.court {
            Some(c) if c.sat => format!("{} taken; the court {} them", d.who, c.verdict),
            _ => format!("{} taken; the court sits {}", d.who, court_words(world)),
        },
        "shared" => format!("shared with {}: {} chits", d.who, s.share_paid),
        "gone" => format!("{} gone with the head", d.who),
        other => other.into(),
    }
}
