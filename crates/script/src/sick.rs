//! The healer's hands and the beast in the lanes (Round 63, research §68). The RPG has sickness
//! and the blood (`engine_rpg::afflictions`): diseases a healer cures for chits (`rpg.cure`),
//! fevers of the blood that turn into vampirism or lycanthropy, a vampire's feeding (`fed`), a
//! werebeast's change seen by whoever is near (`change`, `beast_seen`, `change_end`). This is
//! what the Valley makes of them:
//!
//! * **The healer's look** ("Something's wrong with me."). The healer names what they find,
//!   what shows and what hasn't shown yet (a fever of the blood can still be mended before it
//!   turns), what they can't touch (the blood itself: "past my jars"; a sickness that wants its
//!   own cure), and a price (Mondeville: the rich pay, the poor are helped). Mend it for the
//!   price; **half now and half when well** (Bologna, 1326: Master Giovanni's 50 florins, half
//!   when the patient began to mend and half when well): the rest due in
//!   [`HealerDef::credit_days`], unpaid and the healer says so, and gives no more trust; **for
//!   nothing** to one with less than [`HealerDef::poor_below`] chits who hasn't cheated a healer
//!   (once a month: "for the love of God", Bologna 1596); a **relapse** within a week mended
//!   again for nothing (the jurists: unless the patient was at fault). The healer's book of
//!   cures is the editor's panel.
//! * **The beast seen.** Those near the player when the beast comes ([`KNOW_M`]) saw who it
//!   was; those it passes after ([`SAW_M`]) saw a beast. At the next morning bell the witnesses
//!   tell it at the cross, the crier cries the reeve's word, a chit from every house to whoever
//!   brings the beast's head (Scotland, 1457: "of ilk houshalder ... a penny"), and the night
//!   watch walks [`SickDefs::hunt_nights`] nights. A werebeast killed (the RPG's `slain`, a kind
//!   in `beasts`) while the hunt is up is claimed from the reeve.
//! * **The one who saw.** Those who saw the player turn decide by what they think of them
//!   (Bisclavret's wife, the priest of Ossory): one who thinks well of them (Respected, or of
//!   the house that answers for them) keeps it and comes to say so, and asks them to be far
//!   away at the full moon; seen again in the village and they can't keep it any longer. One
//!   who only knows them asks [`SickDefs::silence`] chits to have seen nothing. Anyone else (or
//!   anyone with a grudge) tells the reeve, and the player is named: the word "werebeast", and
//!   the night watch won't have them in the lanes (law.yarn's WhoGoesThere).
//! * **The night marks.** Someone the player fed on wakes with two marks at the throat and goes
//!   to the healer in the morning; the word goes round. Twice in a week, and the watch walks
//!   (William of Newburgh's Alnwick: the dead who walk).
//!
//! The places files' `sick`: `healers` (who, place, poor_below, credit_days), `court` (where the
//! morning's telling is), `reeve`, `crier`, `watch` (the night watch who walk the hunt),
//! `beasts` (the RPG's foe kinds whose head is claimed), `penny`, `silence`, `hunt_nights`. The
//! lines are in `sick.yarn` (STAND-IN). Facts: `sick_looked`, `sick_cured`, `sick_half`,
//! `sick_charity`, `sick_settled`, `sick_defaulted`, `sick_turned`, `sick_beast_seen`,
//! `sick_beast_told`, `sick_knower`, `sick_named`, `sick_silence_paid`, `sick_hunt_up`,
//! `sick_hunt_over`, `sick_beast_slain`, `sick_hunt_paid`, `sick_bite_found`. Save key "sick".

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_world::{RegardTier, StoryEvent};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::case::{PLAYER, flat, has_api, hour_words, name_of, place_at, real_now, set_fact};
use crate::fair::{alive, day_of, dismiss, errand, give, hour_of, near, where_is};
use crate::quest_world::{StoryWorld, game_hours, player, pos_of};

pub const SICK_FILE: &str = "dialogue/shared/sick";
/// Barks are this far apart (real seconds).
pub const SAY_S: f64 = 2.6;
/// Less than this many chits is poor, when the places file gives none.
pub const POOR_BELOW: u64 = 10;
/// Days to pay the rest of a cure taken on trust, when the places file gives none.
pub const CREDIT_DAYS: f64 = 3.0;
/// A sickness back this soon after the healer mended it is mended again for nothing (hours).
pub const RELAPSE_H: f64 = 168.0;
/// A cure for nothing at most this often (hours).
pub const CHARITY_H: f64 = 720.0;
/// Those this near when the beast comes saw who it was (metres).
pub const KNOW_M: f64 = 8.0;
/// Those the beast passes this near saw a beast (metres; the RPG frightens this near).
pub const SAW_M: f64 = 15.0;
/// The first sight reaches this far (metres; the RPG's witnesses).
pub const FIRST_M: f64 = 18.0;
/// The morning bell, when the night is told at the cross.
pub const BELL_H: f64 = 8.0;
/// Night for the watch: from dusk to first light.
pub const DUSK_H: f64 = 20.0;
pub const DAWN_H: f64 = 6.0;
/// Nights the watch walks, a chit a house, the price of silence, when the places file gives none.
pub const HUNT_NIGHTS: u32 = 3;
pub const PENNY: u64 = 1;
pub const SILENCE: u64 = 20;
/// The one who saw has their word when the player comes this near (metres).
pub const WORD_M: f64 = 6.0;
/// Witnesses talk of the beast this long after it is told (hours).
pub const FRESH_H: f64 = 48.0;
/// Two bites found this close together and the watch walks (hours).
pub const BITES_H: f64 = 168.0;
/// The beast is scanned for this often (real seconds).
const SCAN_S: f64 = 0.5;
const KEEP: usize = 24;

// ------------------------------------------------------------------------- the places files

/// A healer: who, where they keep their house (the bitten go there), less than how many chits
/// is poor, and the days they give to pay the rest of a cure taken on trust.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HealerDef {
    pub who: String,
    pub place: String,
    pub poor_below: u64,
    pub credit_days: f64,
}

impl HealerDef {
    pub fn poor(&self) -> u64 {
        if self.poor_below > 0 {
            self.poor_below
        } else {
            POOR_BELOW
        }
    }

    pub fn credit(&self) -> f64 {
        if self.credit_days > 0.0 {
            self.credit_days
        } else {
            CREDIT_DAYS
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SickDefs {
    pub healers: Vec<HealerDef>,
    pub court: String,
    pub reeve: String,
    pub crier: String,
    pub watch: Vec<String>,
    pub beasts: Vec<String>,
    pub penny: u64,
    pub silence: u64,
    pub hunt_nights: u32,
}

impl SickDefs {
    pub fn is_empty(&self) -> bool {
        self.healers.is_empty() && self.reeve.is_empty()
    }

    pub fn extend(&mut self, o: SickDefs) {
        self.healers.extend(o.healers);
        self.beasts.extend(o.beasts);
        if !o.watch.is_empty() {
            self.watch = o.watch;
        }
        for (mine, theirs) in [
            (&mut self.court, o.court),
            (&mut self.reeve, o.reeve),
            (&mut self.crier, o.crier),
        ] {
            if !theirs.is_empty() {
                *mine = theirs;
            }
        }
        for (mine, theirs) in [(&mut self.penny, o.penny), (&mut self.silence, o.silence)] {
            if theirs > 0 {
                *mine = theirs;
            }
        }
        if o.hunt_nights > 0 {
            self.hunt_nights = o.hunt_nights;
        }
    }

    pub fn healer(&self, who: &str) -> Option<&HealerDef> {
        self.healers.iter().find(|h| h.who == who)
    }

    fn reeve(&self) -> String {
        if self.reeve.is_empty() {
            "Aldous Penn".into()
        } else {
            self.reeve.clone()
        }
    }

    fn court(&self) -> String {
        if self.court.is_empty() {
            "village.cross".into()
        } else {
            self.court.clone()
        }
    }

    /// Who cries the reeve's word: the crier, else the reeve.
    fn crier(&self) -> String {
        if self.crier.is_empty() {
            self.reeve()
        } else {
            self.crier.clone()
        }
    }

    pub fn penny(&self) -> u64 {
        if self.penny > 0 { self.penny } else { PENNY }
    }

    pub fn silence(&self) -> u64 {
        if self.silence > 0 {
            self.silence
        } else {
            SILENCE
        }
    }

    pub fn nights(&self) -> u32 {
        if self.hunt_nights > 0 {
            self.hunt_nights
        } else {
            HUNT_NIGHTS
        }
    }

    /// A foe kind whose head is the beast's.
    pub fn is_beast(&self, kind: &str) -> bool {
        if self.beasts.is_empty() {
            return kind.contains("werebeast");
        }
        self.beasts.iter().any(|b| b == kind)
    }
}

fn defs(world: &World) -> SickDefs {
    world
        .get_resource::<StoryWorld>()
        .map(|w| w.sick.clone())
        .unwrap_or_default()
}

// ------------------------------------------------------------------------------ the state

/// Something the healer found.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ail {
    pub id: String,
    pub name: String,
    pub chits: u64,
    pub shown: bool,
    /// Of the blood (vampirism, lycanthropy): no healer's.
    pub blood: bool,
    /// What cures it, when a healer can't (its own cure's name).
    pub cures: String,
    /// Back since this healer mended it: mended again for nothing.
    pub relapse: bool,
}

/// The healer's look at the player: what they found and what it costs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub healer: String,
    pub h: f64,
    pub can: Vec<Ail>,
    pub cannot: Vec<Ail>,
    /// What they ask, relapses left out.
    pub price: u64,
    pub have: u64,
    /// Why they won't lay a hand on the player at all (the Hollowed).
    pub refused: String,
}

impl Look {
    pub fn half(&self) -> u64 {
        self.price.div_ceil(2)
    }

    fn ids(&self) -> Vec<String> {
        self.can.iter().map(|a| a.id.clone()).collect()
    }
}

/// A cure in the healer's book.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cure {
    pub id: u32,
    pub healer: String,
    pub h: f64,
    pub ids: Vec<String>,
    pub names: Vec<String>,
    pub price: u64,
    pub paid: u64,
    /// paid | half | charity | relapse
    pub how: String,
    pub owed: u64,
    pub due_h: f64,
    pub settled: bool,
    pub defaulted: bool,
}

/// Something the player caught, as the RPG told it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Caught {
    pub id: String,
    pub h: f64,
    pub shown_h: f64,
    pub ended_h: f64,
    /// How it ended: healer, an item, passed, turned (a fever became the blood), story.
    pub how: String,
}

/// A night the beast was out: when, where it came, who saw who it was, who saw a beast.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Night {
    pub id: u32,
    pub from_h: f64,
    /// 0 while the beast is out.
    pub to_h: f64,
    /// The moon forced it.
    pub forced: bool,
    pub place: String,
    pub knew: Vec<String>,
    pub saw: Vec<String>,
    /// When it is told at the cross, and whether it was.
    pub tell_h: f64,
    pub told: bool,
}

impl Night {
    pub fn witnesses(&self) -> Vec<String> {
        let mut w = self.knew.clone();
        w.extend(self.saw.iter().filter(|s| !self.knew.contains(s)).cloned());
        w
    }
}

/// One who saw the player turn, and what they did with it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Knower {
    pub who: String,
    pub night: u32,
    /// kept | asks | paid | told
    pub choice: String,
    /// What they ask for their silence.
    pub price: u64,
    /// They had their word with the player.
    pub came: bool,
    pub h: f64,
}

/// Someone the player fed on.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bite {
    pub target: String,
    pub h: f64,
    pub found: bool,
    pub found_h: f64,
    /// A week passed after it was found with no other.
    pub blew_over: bool,
}

/// The watch walking the nights, and the reeve's purse for the beast's head.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hunt {
    /// beast | marks
    pub kind: String,
    pub from_h: f64,
    pub nights_left: u32,
    pub houses: u64,
    pub purse: u64,
    pub out: bool,
    pub out_day: Option<i64>,
    pub slain: bool,
    pub slain_h: f64,
    pub paid: bool,
    pub over: bool,
}

/// A bark to be said.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Say {
    pub owner: String,
    pub node: String,
}

#[derive(Resource, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Sick {
    pub look: Option<Look>,
    /// The look the last cure was made on (the editor's panel).
    pub last_look: Option<Look>,
    pub cures: Vec<Cure>,
    pub caught: Vec<Caught>,
    pub nights: Vec<Night>,
    pub knowers: Vec<Knower>,
    pub bites: Vec<Bite>,
    pub hunt: Option<Hunt>,
    pub named: bool,
    pub named_by: String,
    pub named_h: f64,
    /// Last cure for nothing.
    pub charity_h: Option<f64>,
    /// The player left a healer unpaid.
    pub defaulted: bool,
    pub next_id: u32,
    pub notes: Vec<String>,
    #[serde(skip)]
    pub queue: Vec<Say>,
    #[serde(skip)]
    pub next_say: f64,
    #[serde(skip)]
    pub scan_at: f64,
    #[serde(skip)]
    pub cursor: MessageCursor<StoryEvent>,
    /// No morning telling, hunt, bites found or debts by themselves (the editor's shots).
    #[serde(skip)]
    pub quiet: bool,
    #[serde(skip)]
    pub version: u64,
}

impl Clone for Sick {
    fn clone(&self) -> Self {
        Sick {
            look: self.look.clone(),
            last_look: self.last_look.clone(),
            cures: self.cures.clone(),
            caught: self.caught.clone(),
            nights: self.nights.clone(),
            knowers: self.knowers.clone(),
            bites: self.bites.clone(),
            hunt: self.hunt.clone(),
            named: self.named,
            named_by: self.named_by.clone(),
            named_h: self.named_h,
            charity_h: self.charity_h,
            defaulted: self.defaulted,
            next_id: self.next_id,
            notes: self.notes.clone(),
            queue: self.queue.clone(),
            next_say: self.next_say,
            scan_at: self.scan_at,
            cursor: MessageCursor::default(),
            quiet: self.quiet,
            version: self.version,
        }
    }
}

impl Sick {
    fn note(&mut self, s: String) {
        self.notes.push(s);
        if self.notes.len() > KEEP {
            self.notes.remove(0);
        }
        self.version += 1;
    }

    fn id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    /// What the player owes `healer` ("" any).
    pub fn owed(&self, healer: &str) -> u64 {
        self.cures
            .iter()
            .filter(|c| (healer.is_empty() || c.healer == healer) && !c.settled && !c.defaulted)
            .map(|c| c.owed)
            .sum()
    }

    /// The beast's night open now.
    pub fn open_night(&self) -> Option<&Night> {
        self.nights.last().filter(|n| n.to_h <= 0.0)
    }

    /// The last night told at the cross.
    pub fn last_told(&self) -> Option<&Night> {
        self.nights.iter().rev().find(|n| n.told)
    }

    pub fn knower(&self, who: &str) -> Option<&Knower> {
        self.knowers.iter().rev().find(|k| k.who == who)
    }

    /// Bites found within [`BITES_H`] of `now`.
    pub fn bites_found(&self, now: f64) -> usize {
        self.bites
            .iter()
            .filter(|b| b.found && now - b.found_h <= BITES_H)
            .count()
    }
}

// ----------------------------------------------------------------------------- the helpers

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
    let mut s = world.resource_mut::<Sick>();
    for x in says {
        if !x.owner.is_empty() {
            s.queue.push(x);
        }
    }
    s.next_say = s.next_say.max(real);
    s.version += 1;
}

fn say(owner: &str, node: &str) -> Say {
    Say {
        owner: owner.into(),
        node: node.into(),
    }
}

fn say_step(world: &mut World) {
    let real = real_now(world);
    let next = {
        let s = world.resource::<Sick>();
        if s.queue.is_empty() || real < s.next_say {
            return;
        }
        s.queue[0].clone()
    };
    {
        let mut s = world.resource_mut::<Sick>();
        s.queue.remove(0);
        s.next_say = real + SAY_S;
        s.version += 1;
    }
    if has_api(world, "story.bark") && alive(world, &next.owner) {
        let _ = call_api(
            world,
            "story.bark",
            json!({"path": SICK_FILE, "node": next.node, "owner": next.owner}),
        );
    }
}

/// An affliction's id in words: "rot lung".
pub fn id_words(id: &str) -> String {
    id.replace('_', " ")
}

/// When a debt falls due, said `now`: "in three days, about half past nine in the morning".
pub fn due_words(due_h: f64, now: f64) -> String {
    let days = (due_h / 24.0).floor() - (now / 24.0).floor();
    let hour = hour_words(due_h.rem_euclid(24.0));
    match days as i64 {
        i64::MIN..=0 => hour,
        1 => format!("tomorrow, {hour}"),
        n => format!("in {} days, {hour}", crate::rumour::count_words(n as f64)),
    }
}

/// A place's name, as townsfolk say it ("" none).
pub fn place_words(world: &World, id: &str) -> String {
    if id.is_empty() {
        return String::new();
    }
    crate::case::place_name(world, id)
}

/// Where something happened, as said: "in the village" (a town, a wood, anywhere wide), "by
/// the market cross" (a spot), "out in the open" (nowhere named).
pub fn where_words(world: &World, id: &str) -> String {
    if id.is_empty() {
        return "out in the open".to_string();
    }
    let wide = world
        .get_resource::<crate::quest_world::StoryWorld>()
        .and_then(|w| w.places.iter().find(|p| p.id == id).cloned())
        .is_none_or(|p| {
            matches!(
                p.kind.as_str(),
                "town" | "woods" | "wood" | "yard" | "road" | "farm" | "camp" | "region"
            ) || p.radius >= 10.0
        });
    let name = place_words(world, id);
    if wide {
        format!("in {name}")
    } else {
        format!("by {name}")
    }
}

/// "rot lung, grey fever and venom".
pub fn and_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [a] => a.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn regard(world: &mut World, who: &str) -> RegardTier {
    crate::story::named(world, who)
        .and_then(|e| crate::standing::regard_of(world, e))
        .map(|r| r.tier)
        .unwrap_or_default()
}

fn grudge(world: &World, who: &str) -> bool {
    crate::case::grudges_of(world, who)
        .iter()
        .any(|g| g.against == PLAYER || g.against == "player")
}

fn me_at(world: &mut World) -> Option<DVec3> {
    player(world).and_then(|e| pos_of(world, e))
}

/// The households of the parish: the homes of the townsfolk, each once (an inn's bunks
/// counted as one house).
fn houses(world: &mut World) -> u64 {
    let folk = crate::case::people(world);
    let mut homes: Vec<String> = Vec::new();
    for (e, _) in folk {
        let h = crate::case::home_of(world, e);
        if !h.is_empty() && !homes.contains(&h) {
            homes.push(h);
        }
    }
    // Where NPC AI keeps no households (or fewer than are built), the places files' houses.
    let built = world
        .get_resource::<crate::quest_world::StoryWorld>()
        .map_or(0, |w| w.places.iter().filter(|p| p.kind == "house").count());
    homes.len().max(built).max(1) as u64
}

fn court_at(world: &mut World) -> Option<DVec3> {
    if let Some(p) = world.get_resource::<SickPlaces>().and_then(|p| p.court) {
        return Some(p);
    }
    let d = defs(world);
    place_at(world, &d.court())
}

fn healer_at(world: &mut World, healer: &str) -> Option<DVec3> {
    if let Some(p) = world.get_resource::<SickPlaces>().and_then(|p| p.healer) {
        return Some(p);
    }
    let d = defs(world);
    let place = d
        .healer(healer)
        .map(|h| h.place.clone())
        .unwrap_or_default();
    place_at(world, &place).or_else(|| where_is(world, healer))
}

fn first_healer(world: &World) -> String {
    defs(world)
        .healers
        .first()
        .map(|h| h.who.clone())
        .unwrap_or_default()
}

fn name_of_ent(world: &World, e: Option<Entity>) -> String {
    e.map(|e| name_of(world, e)).unwrap_or_default()
}

// ---------------------------------------------------------------------------- the healer

/// The healer looks the player over: what they can mend and for how much (the RPG's
/// `rpg.cure {healer, ask}`), what they can't, and what has come back since they mended it.
pub fn look(world: &mut World, healer: &str) -> Result<Look, String> {
    world.get_resource_or_insert_with(Sick::default);
    if healer.is_empty() {
        return Err("no healer".into());
    }
    let now = game_hours(world);
    let mut l = Look {
        healer: healer.into(),
        h: now,
        ..Default::default()
    };
    if has_api(world, "rpg.cure") {
        let r = call_api(world, "rpg.cure", json!({"healer": healer, "ask": true}))?;
        if r["ok"] == false {
            l.refused = r["why"].as_str().unwrap_or("No.").to_string();
        }
        l.have = r["have"].as_u64().unwrap_or(0);
        // The class of each, from what ails the player.
        let held = if has_api(world, "rpg.afflictions") {
            call_api(world, "rpg.afflictions", json!({}))
                .ok()
                .and_then(|v| v["held"].as_array().cloned())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let class = |id: &str| {
            held.iter()
                .find(|h| h["id"].as_str() == Some(id))
                .and_then(|h| h["class"].as_str())
                .unwrap_or("")
                .to_string()
        };
        let cured_here: Vec<String> = {
            let s = world.resource::<Sick>();
            s.cures
                .iter()
                .filter(|c| {
                    c.healer == healer
                        && now - c.h <= RELAPSE_H
                        && (c.how == "paid" || (c.how == "half" && c.settled))
                })
                .flat_map(|c| c.ids.clone())
                .collect()
        };
        for a in r["can"].as_array().cloned().unwrap_or_default() {
            let id = a["id"].as_str().unwrap_or_default().to_string();
            let relapse = cured_here.contains(&id);
            l.can.push(Ail {
                name: a["name"]
                    .as_str()
                    .map_or_else(|| id_words(&id), str::to_string),
                chits: a["chits"].as_u64().unwrap_or(0),
                shown: a["shown"].as_bool().unwrap_or(true),
                relapse,
                id,
                ..Default::default()
            });
        }
        for a in r["cannot"].as_array().cloned().unwrap_or_default() {
            let id = a["id"].as_str().unwrap_or_default().to_string();
            let cures: Vec<String> = a["cures"]
                .as_array()
                .map(|c| c.iter().filter_map(Json::as_str).map(id_words).collect())
                .unwrap_or_default();
            let blood = class(&id) == "affliction" || id == "vampirism" || id == "lycanthropy";
            l.cannot.push(Ail {
                name: a["name"]
                    .as_str()
                    .map_or_else(|| id_words(&id), str::to_string),
                blood,
                cures: and_list(&cures),
                id,
                ..Default::default()
            });
        }
        l.price = l.can.iter().filter(|a| !a.relapse).map(|a| a.chits).sum();
    }
    {
        let mut s = world.resource_mut::<Sick>();
        s.look = Some(l.clone());
        s.version += 1;
    }
    set_fact(world, "sick_looked", json!(healer));
    Ok(l)
}

fn current_look(world: &mut World, healer: &str) -> Result<Look, String> {
    let l = world
        .resource::<Sick>()
        .look
        .clone()
        .filter(|l| l.healer == healer);
    match l {
        Some(l) => Ok(l),
        None => look(world, healer),
    }
}

fn force_cure(world: &mut World, id: &str) {
    if has_api(world, "rpg.cure") {
        let _ = call_api(world, "rpg.cure", json!({"id": id, "force": true}));
    }
}

fn book(world: &mut World, l: &Look, how: &str, paid: u64, owed: u64, due_h: f64) -> u32 {
    let now = game_hours(world);
    let names: Vec<String> = l.can.iter().map(|a| a.name.clone()).collect();
    let mut s = world.resource_mut::<Sick>();
    let id = s.id();
    s.cures.push(Cure {
        id,
        healer: l.healer.clone(),
        h: now,
        ids: l.ids(),
        names: names.clone(),
        price: l.price,
        paid,
        how: how.into(),
        owed,
        due_h,
        ..Default::default()
    });
    if s.cures.len() > 40 {
        s.cures.remove(0);
    }
    s.last_look = s.look.take();
    let what = and_list(&names);
    let said = match how {
        "paid" => format!("{} mended {what} for {paid} chits", l.healer),
        "half" => format!(
            "{} mended {what} for {paid} chits now and {owed} on trust, due {}",
            l.healer,
            due_words(due_h, now)
        ),
        "charity" => format!(
            "{} mended {what} for nothing: you had {} chits",
            l.healer, l.have
        ),
        _ => format!(
            "{} mended {what} again, for nothing: it came back",
            l.healer
        ),
    };
    s.note(said);
    id
}

/// Mended for the price (what came back, for nothing).
pub fn cure(world: &mut World, healer: &str) -> Result<u64, String> {
    let l = current_look(world, healer)?;
    if !l.refused.is_empty() {
        return Err(l.refused);
    }
    if l.can.is_empty() {
        return Err("Nothing a healer's hands can mend.".into());
    }
    if l.have < l.price {
        return Err(format!("{} chits, and you have {}", l.price, l.have));
    }
    let mut paid = 0;
    if l.can.iter().all(|a| !a.relapse) {
        let r = call_api(world, "rpg.cure", json!({"healer": healer}))?;
        if r["ok"] == false {
            return Err(r["why"].as_str().unwrap_or("No.").to_string());
        }
        paid = r["price"].as_u64().unwrap_or(l.price);
    } else {
        for a in &l.can {
            if a.relapse {
                force_cure(world, &a.id);
            } else {
                let r = call_api(world, "rpg.cure", json!({"healer": healer, "id": a.id}))?;
                if r["ok"] == false {
                    return Err(r["why"].as_str().unwrap_or("No.").to_string());
                }
                paid += r["price"].as_u64().unwrap_or(a.chits);
            }
        }
    }
    let how = if l.price == 0 { "relapse" } else { "paid" };
    book(world, &l, how, paid, 0, 0.0);
    set_fact(world, "sick_cured", json!(healer));
    Ok(paid)
}

/// Half now and the rest when well (Bologna, 1326): the rest due in the healer's days.
pub fn half(world: &mut World, healer: &str) -> Result<u64, String> {
    let l = current_look(world, healer)?;
    if !l.refused.is_empty() {
        return Err(l.refused);
    }
    if l.can.is_empty() || l.price == 0 {
        return Err("Nothing to pay for.".into());
    }
    let (defaulted, owed) = {
        let s = world.resource::<Sick>();
        (s.defaulted, s.owed(healer))
    };
    if defaulted {
        return Err("You've had my trust once.".into());
    }
    if owed > 0 {
        return Err(format!("You owe me {owed} already."));
    }
    let half = l.half();
    if l.have < half {
        return Err(format!("{half} chits, and you have {}", l.have));
    }
    crate::fair::pay(world, half, healer)?;
    for id in l.ids() {
        force_cure(world, &id);
    }
    let days = defs(world)
        .healer(healer)
        .map_or(CREDIT_DAYS, HealerDef::credit);
    let due = game_hours(world) + days * 24.0;
    book(world, &l, "half", half, l.price - half, due);
    set_fact(world, "sick_half", json!(l.price - half));
    set_fact(world, "sick_cured", json!(healer));
    quest_event(
        world,
        "sick_half",
        healer,
        json!({"healer": healer, "owed": l.price - half}),
    );
    Ok(half)
}

/// Why the healer won't mend the player for nothing ("" they will).
pub fn charity_why(world: &mut World, healer: &str) -> &'static str {
    let Ok(l) = current_look(world, healer) else {
        return "no";
    };
    let d = defs(world);
    let poor = d.healer(healer).map_or(POOR_BELOW, HealerDef::poor);
    let now = game_hours(world);
    let s = world.resource::<Sick>();
    if l.can.is_empty() || !l.refused.is_empty() {
        "nothing"
    } else if s.defaulted {
        "cheated"
    } else if l.have >= poor {
        "not_poor"
    } else if s.charity_h.is_some_and(|h| now - h < CHARITY_H) {
        "lately"
    } else {
        ""
    }
}

/// For nothing, to the poor ("for the love of God").
pub fn charity(world: &mut World, healer: &str) -> Result<(), String> {
    match charity_why(world, healer) {
        "" => {}
        "cheated" => return Err("You've had my trust once.".into()),
        "not_poor" => return Err("You've the chits.".into()),
        "lately" => return Err("I mended you for nothing not a month since.".into()),
        _ => return Err("Nothing to mend.".into()),
    }
    let l = current_look(world, healer)?;
    for id in l.ids() {
        force_cure(world, &id);
    }
    let now = game_hours(world);
    world.resource_mut::<Sick>().charity_h = Some(now);
    book(world, &l, "charity", 0, 0, 0.0);
    set_fact(world, "sick_charity", json!(healer));
    set_fact(world, "sick_cured", json!(healer));
    Ok(())
}

/// The rest of a cure taken on trust paid.
pub fn settle(world: &mut World, healer: &str) -> Result<u64, String> {
    let owed = world.resource::<Sick>().owed(healer);
    if owed == 0 {
        return Err("You owe me nothing.".into());
    }
    crate::fair::pay(world, owed, healer)?;
    {
        let mut s = world.resource_mut::<Sick>();
        for c in s
            .cures
            .iter_mut()
            .filter(|c| c.healer == healer && !c.settled && !c.defaulted && c.owed > 0)
        {
            c.paid += c.owed;
            c.settled = true;
        }
        s.note(format!("you paid {healer} the {owed} chits you owed"));
    }
    set_fact(world, "sick_settled", json!(owed));
    Ok(owed)
}

fn debts_step(world: &mut World) {
    let now = game_hours(world);
    let due: Vec<(u32, String, u64)> = world
        .resource::<Sick>()
        .cures
        .iter()
        .filter(|c| c.owed > 0 && !c.settled && !c.defaulted && now >= c.due_h)
        .map(|c| (c.id, c.healer.clone(), c.owed))
        .collect();
    for (id, healer, owed) in due {
        {
            let mut s = world.resource_mut::<Sick>();
            if let Some(c) = s.cures.iter_mut().find(|c| c.id == id) {
                c.defaulted = true;
            }
            s.defaulted = true;
            s.note(format!(
                "the {owed} chits you owed {healer} came due unpaid: no more trust"
            ));
        }
        set_fact(world, "sick_defaulted", json!(healer));
        crate::rumour::court_word(
            world,
            "owes_healer".into(),
            "owes_healer",
            PLAYER,
            &healer,
            String::new(),
            std::slice::from_ref(&healer),
        );
        quest_event(
            world,
            "sick_defaulted",
            &healer,
            json!({"healer": healer, "owed": owed}),
        );
    }
}

// ------------------------------------------------------------------------- the player's log

fn caught_event(world: &mut World, kind: &str, id: &str, place: &str) {
    let now = game_hours(world);
    let mut s = world.resource_mut::<Sick>();
    let open = s
        .caught
        .iter()
        .rposition(|c| c.id == id && c.ended_h <= 0.0);
    match kind {
        "caught" => {
            if open.is_none() {
                s.caught.push(Caught {
                    id: id.into(),
                    h: now,
                    ..Default::default()
                });
            }
        }
        "fell_ill" => match open {
            Some(i) => s.caught[i].shown_h = now,
            None => s.caught.push(Caught {
                id: id.into(),
                h: now,
                shown_h: now,
                ..Default::default()
            }),
        },
        _ => {
            let how = match kind {
                "recovered" => "passed".to_string(),
                "afflicted" => "turned".to_string(),
                _ if place.is_empty() => "cured".to_string(),
                _ => place.to_string(),
            };
            if let Some(i) = open {
                s.caught[i].ended_h = now;
                s.caught[i].how = how;
            }
        }
    }
    if s.caught.len() > 30 {
        s.caught.remove(0);
    }
    s.version += 1;
}

// ------------------------------------------------------------------------------- the beast

fn open_night(world: &mut World, forced: bool) {
    if world.resource::<Sick>().open_night().is_some() {
        return;
    }
    let now = game_hours(world);
    let place = me_at(world)
        .map(|p| crate::case::place_holding(world, p))
        .unwrap_or_default();
    {
        let mut s = world.resource_mut::<Sick>();
        let id = s.id();
        s.nights.push(Night {
            id,
            from_h: now,
            forced,
            place,
            ..Default::default()
        });
        if s.nights.len() > 20 {
            s.nights.remove(0);
        }
        s.version += 1;
    }
    first_sight(world);
}

/// Those near the player as the beast comes: near enough saw who it was, the rest a beast.
fn first_sight(world: &mut World) {
    let Some(at) = me_at(world) else {
        return;
    };
    let close = near(world, at, KNOW_M, &[]);
    let far = near(world, at, FIRST_M, &[]);
    let mut s = world.resource_mut::<Sick>();
    let Some(n) = s.nights.last_mut().filter(|n| n.to_h <= 0.0) else {
        return;
    };
    for w in close {
        if !n.knew.contains(&w) {
            n.knew.push(w);
        }
    }
    for w in far {
        if !n.knew.contains(&w) && !n.saw.contains(&w) {
            n.saw.push(w);
        }
    }
    s.version += 1;
}

/// While the beast is out, whoever it passes saw it.
fn scan_step(world: &mut World) {
    if world.resource::<Sick>().open_night().is_none() {
        return;
    }
    let real = real_now(world);
    if real < world.resource::<Sick>().scan_at {
        return;
    }
    world.resource_mut::<Sick>().scan_at = real + SCAN_S;
    let Some(at) = me_at(world) else {
        return;
    };
    let seen = near(world, at, SAW_M, &[]);
    let mut s = world.resource_mut::<Sick>();
    let mut added = false;
    if let Some(n) = s.nights.last_mut().filter(|n| n.to_h <= 0.0) {
        for w in seen {
            if !n.knew.contains(&w) && !n.saw.contains(&w) {
                n.saw.push(w);
                added = true;
            }
        }
    }
    if added {
        s.version += 1;
    }
}

/// The next morning bell at or after `h`.
pub fn next_bell(h: f64) -> f64 {
    let day = day_of(h) as f64 * 24.0;
    let today = day + BELL_H;
    if h <= today { today } else { today + 24.0 }
}

fn close_night(world: &mut World) {
    let now = game_hours(world);
    let place = world
        .resource::<Sick>()
        .nights
        .last()
        .map(|n| n.place.clone())
        .unwrap_or_default();
    let near = if place.is_empty() {
        String::new()
    } else {
        format!(" {}", where_words(world, &place))
    };
    let mut s = world.resource_mut::<Sick>();
    if let Some(n) = s.nights.last_mut().filter(|n| n.to_h <= 0.0) {
        n.to_h = now;
        n.tell_h = next_bell(now);
        let seen = n.witnesses().len();
        s.note(format!("the beast was out{near}: {seen} saw it"));
    }
}

/// What one who saw the player turn does with it.
fn choose(world: &mut World, who: &str) -> &'static str {
    if grudge(world, who) {
        return "told";
    }
    let host = crate::stranger::host_of_player(world);
    let same_house =
        !host.is_empty() && (host == who || crate::rumour::same_home(world, &host, who));
    let t = regard(world, who);
    if t >= RegardTier::Respected || same_house {
        "kept"
    } else if t == RegardTier::Known {
        "asks"
    } else {
        "told"
    }
}

/// The player named the beast, by `by`.
fn name_player(world: &mut World, by: &str) {
    let d = defs(world);
    let reeve = d.reeve();
    let already = world.resource::<Sick>().named;
    let now = game_hours(world);
    {
        let mut s = world.resource_mut::<Sick>();
        if let Some(k) = s.knowers.iter_mut().rev().find(|k| k.who == by) {
            k.choice = "told".into();
        }
        if !already {
            s.named = true;
            s.named_by = by.into();
            s.named_h = now;
            s.note(format!(
                "{by} told the reeve they saw you turn: you are named the beast"
            ));
        }
    }
    if already {
        return;
    }
    set_fact(world, "sick_named", json!(by));
    let (place, from_h) = world
        .resource::<Sick>()
        .nights
        .last()
        .map(|n| (n.place.clone(), n.from_h))
        .unwrap_or_default();
    crate::rumour::court_word_at(
        world,
        "werebeast".into(),
        "werebeast",
        PLAYER,
        "",
        place,
        &[by.to_string(), reeve],
        from_h,
    );
    quest_event(world, "beast_named", by, json!({"by": by}));
}

/// The morning after: those who saw who it was choose (keep it, sell it, tell it); those who
/// saw a beast tell it at the cross, the crier cries the reeve's word and the hunt is up.
/// Nobody told if only those who keep it saw.
pub fn tell(world: &mut World, night: Option<u32>) -> Result<(), String> {
    world.get_resource_or_insert_with(Sick::default);
    let n = {
        let s = world.resource::<Sick>();
        match night {
            Some(id) => s.nights.iter().find(|n| n.id == id).cloned(),
            None => s.nights.iter().find(|n| n.to_h > 0.0 && !n.told).cloned(),
        }
    };
    let Some(n) = n else {
        return Err("no night to tell".into());
    };
    if n.told {
        return Err("told already".into());
    }
    let d = defs(world);
    let now = game_hours(world);
    {
        let mut s = world.resource_mut::<Sick>();
        if let Some(x) = s.nights.iter_mut().find(|x| x.id == n.id) {
            x.told = true;
            x.tell_h = now;
        }
    }
    let before: Vec<Knower> = world.resource::<Sick>().knowers.clone();
    let quiet_before = |w: &str| {
        before
            .iter()
            .rev()
            .find(|k| k.who == w)
            .is_some_and(|k| k.choice == "kept" || k.choice == "paid")
    };
    // Those who saw who it was: a second night seen, those who kept it can't any more, those
    // paid ask again (twice the price).
    let knew: Vec<String> = n.knew.iter().filter(|w| alive(world, w)).cloned().collect();
    let mut told_by: Vec<String> = Vec::new();
    for w in &knew {
        let prior = before.iter().rev().find(|k| &k.who == w).cloned();
        let choice = match prior.as_ref().map(|k| k.choice.as_str()) {
            Some("kept") => "told",
            Some("paid") => "asks",
            Some("told") => continue,
            _ => choose(world, w),
        };
        let price = match prior.as_ref().map(|k| k.choice.as_str()) {
            Some("paid") => prior.as_ref().map_or(0, |k| k.price) * 2,
            _ => d.silence(),
        };
        {
            let mut s = world.resource_mut::<Sick>();
            s.knowers.push(Knower {
                who: w.clone(),
                night: n.id,
                choice: choice.into(),
                price,
                came: false,
                h: now,
            });
            let said = match choice {
                "kept" => format!("{w} saw you turn, and keeps it"),
                "asks" => format!("{w} saw you turn, and wants {price} chits to forget it"),
                _ => format!("{w} saw you turn, and told the reeve"),
            };
            s.note(said);
        }
        set_fact(world, "sick_knower", json!(w));
        set_fact(world, "sick_knower_choice", json!(choice));
        quest_event(
            world,
            "beast_knower",
            w,
            json!({"knower": w, "choice": choice}),
        );
        if choice == "told" {
            told_by.push(w.clone());
        }
    }
    // Those who saw a beast (not those who keep it).
    let tellers: Vec<String> = n
        .saw
        .iter()
        .filter(|w| !n.knew.contains(w) && !quiet_before(w))
        .filter(|w| alive(world, w))
        .cloned()
        .collect();
    if tellers.is_empty() && told_by.is_empty() {
        world.resource_mut::<Sick>().note(if n.knew.is_empty() {
            "nobody saw the beast: nothing told".into()
        } else {
            "only those who keep it saw the beast: nothing told".into()
        });
        return Ok(());
    }
    let reeve = d.reeve();
    let crier = d.crier();
    let court = court_at(world);
    let speakers: Vec<String> = tellers.iter().take(3).cloned().collect();
    if let Some(c) = court {
        for w in speakers
            .iter()
            .chain(told_by.first())
            .chain([&reeve, &crier])
            .filter(|w| !w.is_empty())
        {
            errand(world, w, c, "the beast told at the cross", 2.5);
        }
    }
    let mut says: Vec<Say> = speakers.iter().map(|w| say(w, "BeastTold")).collect();
    let (up, back) = {
        let s = world.resource::<Sick>();
        let h = s.hunt.as_ref();
        (
            h.is_some_and(|h| !h.over && h.kind == "beast"),
            h.is_some_and(|h| h.slain && h.kind == "beast"),
        )
    };
    if back {
        says.push(say(&reeve, "BeastBack"));
    }
    if !up {
        let houses = houses(world);
        let purse = houses * d.penny();
        {
            let mut s = world.resource_mut::<Sick>();
            s.hunt = Some(Hunt {
                kind: "beast".into(),
                from_h: now,
                nights_left: d.nights(),
                houses,
                purse,
                ..Default::default()
            });
            s.note(format!(
                "the hunt is up: {} nights, {} chits for the beast's head ({houses} houses)",
                d.nights(),
                purse
            ));
        }
        set_fact(world, "sick_hunt_up", json!(purse));
        says.push(say(&crier, "BeastCry"));
        says.push(say(&reeve, "BeastHunt"));
    }
    if let Some(by) = told_by.first().cloned() {
        says.push(say(&by, "KnowerTells"));
        name_player(world, &by);
        says.push(say(&reeve, "BeastNamed"));
    }
    queue(world, says);
    set_fact(world, "sick_beast_told", json!(n.id));
    let mut holders = tellers.clone();
    holders.extend(told_by.iter().cloned());
    let first = holders.first().cloned().unwrap_or_default();
    crate::rumour::court_word_at(
        world,
        format!("beast_seen_{}", n.id),
        "beast_seen",
        &first,
        "",
        n.place.clone(),
        &holders,
        n.from_h,
    );
    quest_event(
        world,
        "beast_hue",
        &reeve,
        json!({"reeve": reeve, "witness": first, "place": n.place}),
    );
    Ok(())
}

fn tell_step(world: &mut World) {
    let now = game_hours(world);
    let due = world
        .resource::<Sick>()
        .nights
        .iter()
        .find(|n| n.to_h > 0.0 && !n.told && now >= n.tell_h)
        .map(|n| n.id);
    if let Some(id) = due {
        let _ = tell(world, Some(id));
    }
}

/// The night watch out at dusk on a hunt night, home at first light.
fn hunt_step(world: &mut World) {
    let Some(h) = world.resource::<Sick>().hunt.clone() else {
        return;
    };
    if h.over {
        return;
    }
    let now = game_hours(world);
    let hour = hour_of(now);
    let night = !(DAWN_H..DUSK_H).contains(&hour);
    let night_day = day_of(now - DAWN_H);
    if night && !h.out && h.nights_left > 0 && h.out_day != Some(night_day) {
        out(world);
    } else if !night && h.out {
        home(world);
    }
}

/// The watch goes out (the editor calls it at once).
pub fn out(world: &mut World) {
    let d = defs(world);
    let now = game_hours(world);
    let kind = {
        let mut s = world.resource_mut::<Sick>();
        let Some(h) = s.hunt.as_mut() else {
            return;
        };
        h.out = true;
        h.out_day = Some(day_of(now - DAWN_H));
        let k = h.kind.clone();
        s.version += 1;
        k
    };
    if let Some(c) = court_at(world) {
        for w in &d.watch {
            errand(world, w, c, "the night watch walks", 2.0);
        }
    }
    if let Some(w) = d.watch.first() {
        let node = if kind == "marks" {
            "MarksWatch"
        } else {
            "HuntOut"
        };
        queue(world, vec![say(w, node)]);
    }
}

fn home(world: &mut World) {
    let d = defs(world);
    let over = {
        let mut s = world.resource_mut::<Sick>();
        let Some(h) = s.hunt.as_mut() else {
            return;
        };
        h.out = false;
        h.nights_left = h.nights_left.saturating_sub(1);
        let over = h.nights_left == 0;
        if over {
            h.over = true;
        }
        let slain = h.slain;
        if over && !slain {
            s.note("the watch walked its nights: the beast got away".into());
        }
        s.version += 1;
        over && !slain
    };
    for w in &d.watch {
        dismiss(world, w);
    }
    if over {
        set_fact(world, "sick_hunt_over", json!(true));
        quest_event(world, "beast_got_away", &d.reeve(), json!({}));
    }
}

/// A werebeast killed while the hunt is up.
fn slain(world: &mut World, kind: &str) {
    let d = defs(world);
    if !d.is_beast(kind) {
        return;
    }
    let now = game_hours(world);
    let up = {
        let mut s = world.resource_mut::<Sick>();
        let Some(h) = s.hunt.as_mut().filter(|h| h.kind == "beast" && !h.slain) else {
            return;
        };
        h.slain = true;
        h.slain_h = now;
        h.over = true;
        let purse = h.purse;
        s.note(format!(
            "you killed a {}: the reeve owes you {purse} chits",
            id_words(kind)
        ));
        h_out(&mut s)
    };
    if up {
        for w in &d.watch {
            dismiss(world, w);
        }
    }
    set_fact(world, "sick_beast_slain", json!(kind));
    quest_event(world, "beast_slain", &d.reeve(), json!({"kind": kind}));
}

fn h_out(s: &mut Sick) -> bool {
    let Some(h) = s.hunt.as_mut() else {
        return false;
    };
    let was = h.out;
    h.out = false;
    was
}

/// The beast's head claimed from the reeve: a chit a house.
pub fn claim(world: &mut World) -> Result<u64, String> {
    let purse = {
        let s = world.resource::<Sick>();
        match s.hunt.as_ref() {
            Some(h) if h.slain && !h.paid => h.purse,
            Some(h) if h.paid => return Err("Paid already.".into()),
            _ => return Err("No beast killed.".into()),
        }
    };
    give(world, purse);
    {
        let mut s = world.resource_mut::<Sick>();
        if let Some(h) = s.hunt.as_mut() {
            h.paid = true;
        }
        s.note(format!(
            "the reeve paid you {purse} chits for the beast's head"
        ));
    }
    set_fact(world, "sick_hunt_paid", json!(purse));
    Ok(purse)
}

// ---------------------------------------------------------------------------- the knowers

/// The one who saw has their word when the player comes near (once).
fn word_step(world: &mut World) {
    let pending: Vec<(String, String)> = world
        .resource::<Sick>()
        .knowers
        .iter()
        .filter(|k| !k.came && (k.choice == "kept" || k.choice == "asks"))
        .map(|k| (k.who.clone(), k.choice.clone()))
        .collect();
    if pending.is_empty() || !world.resource::<Sick>().queue.is_empty() {
        return;
    }
    let Some(me) = me_at(world) else {
        return;
    };
    for (who, choice) in pending {
        let Some(at) = where_is(world, &who) else {
            continue;
        };
        if flat(at, me) > WORD_M {
            continue;
        }
        let hailed = {
            let mut s = world.resource_mut::<Sick>();
            let Some(k) = s.knowers.iter_mut().rev().find(|k| k.who == who && !k.came) else {
                continue;
            };
            if k.h < 0.0 {
                continue;
            }
            // Hailed once: h goes negative till they have their word.
            k.h = -k.h - 1.0;
            true
        };
        if hailed {
            let node = if choice == "kept" {
                "KnowerHail"
            } else {
                "KnowerAsks"
            };
            queue(world, vec![say(&who, node)]);
        }
        break;
    }
}

/// The one who saw had their word with the player.
pub fn came(world: &mut World, who: &str) -> Result<String, String> {
    let c = {
        let mut s = world.resource_mut::<Sick>();
        let Some(k) = s.knowers.iter_mut().rev().find(|k| k.who == who) else {
            return Err("They saw nothing.".into());
        };
        k.came = true;
        let c = k.choice.clone();
        s.version += 1;
        c
    };
    set_fact(world, "sick_knower_came", json!(who));
    Ok(c)
}

/// Their silence bought.
pub fn silence(world: &mut World, who: &str) -> Result<u64, String> {
    let price = world
        .resource::<Sick>()
        .knower(who)
        .filter(|k| k.choice == "asks")
        .map(|k| k.price);
    let Some(price) = price else {
        return Err("They aren't asking.".into());
    };
    crate::fair::pay(world, price, who)?;
    {
        let mut s = world.resource_mut::<Sick>();
        if let Some(k) = s.knowers.iter_mut().rev().find(|k| k.who == who) {
            k.choice = "paid".into();
            k.came = true;
        }
        s.note(format!("you paid {who} {price} chits to have seen nothing"));
    }
    set_fact(world, "sick_silence_paid", json!(price));
    Ok(price)
}

/// Their silence refused: they tell the reeve.
pub fn refuse(world: &mut World, who: &str) -> Result<(), String> {
    let asks = world
        .resource::<Sick>()
        .knower(who)
        .is_some_and(|k| k.choice == "asks");
    if !asks {
        return Err("They aren't asking.".into());
    }
    {
        let mut s = world.resource_mut::<Sick>();
        if let Some(k) = s.knowers.iter_mut().rev().find(|k| k.who == who) {
            k.came = true;
        }
    }
    let reeve = defs(world).reeve();
    if let Some(at) = where_is(world, &reeve) {
        errand(world, who, at, "telling the reeve", 1.5);
    }
    name_player(world, who);
    Ok(())
}

// ---------------------------------------------------------------------------- the bites

fn bite(world: &mut World, target: &str) {
    if target.is_empty() {
        return;
    }
    let now = game_hours(world);
    let mut s = world.resource_mut::<Sick>();
    s.bites.push(Bite {
        target: target.into(),
        h: now,
        ..Default::default()
    });
    if s.bites.len() > 20 {
        s.bites.remove(0);
    }
    s.version += 1;
}

/// The bitten find the marks in the morning and go to the healer.
pub fn find_bites(world: &mut World) -> usize {
    let now = game_hours(world);
    let due: Vec<String> = world
        .resource::<Sick>()
        .bites
        .iter()
        .filter(|b| !b.found)
        .map(|b| b.target.clone())
        .collect();
    let healer = first_healer(world);
    let at = healer_at(world, &healer);
    let n = due.len();
    for target in due {
        {
            let mut s = world.resource_mut::<Sick>();
            if let Some(b) = s.bites.iter_mut().find(|b| b.target == target && !b.found) {
                b.found = true;
                b.found_h = now;
            }
            s.note(format!(
                "{target} woke with two marks at the throat and went to {healer}"
            ));
        }
        if let Some(at) = at {
            errand(world, &target, at, "to the healer with the marks", 1.2);
        }
        queue(
            world,
            vec![say(&target, "MarksTold"), say(&healer, "MarksSeen")],
        );
        set_fact(world, "sick_bite_found", json!(target));
        crate::rumour::court_word(
            world,
            format!("night_marks_{}", crate::fair::slug(&target)),
            "night_marks",
            &target,
            &healer,
            String::new(),
            &[target.clone(), healer.clone()],
        );
        quest_event(
            world,
            "sick_bite_found",
            &target,
            json!({"bitten": target, "healer": healer}),
        );
    }
    // Twice in a week, and the watch walks.
    let twice = world.resource::<Sick>().bites_found(now) >= 2;
    let up = world
        .resource::<Sick>()
        .hunt
        .as_ref()
        .is_some_and(|h| !h.over);
    if n > 0 && twice && !up {
        let d = defs(world);
        {
            let mut s = world.resource_mut::<Sick>();
            s.hunt = Some(Hunt {
                kind: "marks".into(),
                from_h: now,
                nights_left: d.nights(),
                ..Default::default()
            });
            s.note("two bitten in a week: the night watch walks".into());
        }
        queue(world, vec![say(&d.crier(), "MarksCry")]);
        set_fact(world, "sick_marks_watch", json!(true));
        quest_event(world, "sick_marks_watch", &d.reeve(), json!({}));
    }
    n
}

fn bites_step(world: &mut World) {
    let now = game_hours(world);
    // A week since the last found, and nobody else: it blows over.
    let quiet = {
        let s = world.resource::<Sick>();
        let last = s.bites.iter().rposition(|b| b.found);
        last.filter(|&i| {
            let b = &s.bites[i];
            !b.blew_over && now - b.found_h >= BITES_H && s.bites_found(now) == 0
        })
    };
    if let Some(i) = quiet {
        let who = {
            let mut s = world.resource_mut::<Sick>();
            s.bites[i].blew_over = true;
            let who = s.bites[i].target.clone();
            s.note(format!(
                "a week since {who} was bitten, and nobody else: it blew over"
            ));
            who
        };
        set_fact(world, "sick_marks_quiet", json!(who));
    }
    let hour = hour_of(now);
    if !(7.0..DUSK_H).contains(&hour) {
        return;
    }
    let due = world
        .resource::<Sick>()
        .bites
        .iter()
        .any(|b| !b.found && now - b.h >= 2.0);
    if due {
        find_bites(world);
    }
}

// ------------------------------------------------------------------------------- the step

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Sick::default);
    let d = defs(world);
    let evs: Vec<StoryEvent> = {
        let mut cursor = std::mem::take(&mut world.resource_mut::<Sick>().cursor);
        let evs = world
            .get_resource::<Messages<StoryEvent>>()
            .map(|m| cursor.read(m).cloned().collect())
            .unwrap_or_default();
        world.resource_mut::<Sick>().cursor = cursor;
        evs
    };
    if d.is_empty() {
        return;
    }
    let me = player(world);
    for ev in &evs {
        let mine = ev.actor.is_none() || ev.actor == me;
        match ev.kind.as_str() {
            "caught" | "fell_ill" | "recovered" | "cured" | "afflicted" if mine => {
                caught_event(world, &ev.kind, &ev.item, &ev.place);
                if ev.kind == "afflicted" {
                    set_fact(world, "sick_turned", json!(ev.item));
                }
            }
            "change" if mine => open_night(world, ev.amount >= 1.0),
            "beast_seen" if mine => {
                open_night(world, false);
                first_sight(world);
                set_fact(world, "sick_beast_seen", json!(ev.amount));
            }
            "change_end" if mine => close_night(world),
            "fed" if mine => {
                let t = name_of_ent(world, ev.target);
                bite(world, &t);
            }
            "slain" if mine => {
                let kind = ev.item.strip_prefix("foe.").unwrap_or(&ev.item).to_string();
                slain(world, &kind);
            }
            _ => {}
        }
    }
    scan_step(world);
    if !world.resource::<Sick>().quiet {
        tell_step(world);
        hunt_step(world);
        bites_step(world);
        debts_step(world);
    }
    word_step(world);
    say_step(world);
}

// ----------------------------------------------------------------------------- what's asked

/// `story_info("sick", owner, what)`.
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, _text: &str) -> Json {
    world.get_resource_or_insert_with(Sick::default);
    let Some(e) = owner else {
        return global(world, what);
    };
    let me = name_of(world, e);
    let d = defs(world);
    let s = world.resource::<Sick>().clone();
    let now = game_hours(world);
    let fresh = s.last_told().filter(|n| now - n.tell_h <= FRESH_H).cloned();
    let k = s.knower(&me).cloned();
    match what {
        "is_healer" => json!(d.healer(&me).is_some()),
        "is_sick_reeve" => json!(!me.is_empty() && d.reeve() == me),
        "is_sick_crier" => json!(!me.is_empty() && d.crier() == me),
        "is_sick_watch" => json!(d.watch.contains(&me)),
        // Saw the beast on the night last told (those who keep it saw nothing, they say).
        "sick_saw_beast_me" => json!(fresh.as_ref().is_some_and(|n| {
            n.witnesses().contains(&me)
                && !matches!(
                    k.as_ref().map(|k| k.choice.as_str()),
                    Some("kept") | Some("paid")
                )
        })),
        "sick_knew_me" => json!(fresh.as_ref().is_some_and(|n| n.knew.contains(&me))),
        "sick_knower_me" => json!(k.as_ref().map(|k| k.choice.clone()).unwrap_or_default()),
        "sick_knower_came_me" => json!(k.as_ref().is_some_and(|k| k.came)),
        "sick_silence_me" => json!(k.as_ref().map_or(0, |k| k.price)),
        "sick_owes_me" => json!(s.owed(&me)),
        "sick_bitten_me" => json!(s.bites.iter().any(|b| b.target == me && b.found)),
        _ => global(world, what),
    }
}

fn global(world: &mut World, what: &str) -> Json {
    let d = defs(world);
    let s = world.resource::<Sick>().clone();
    let now = game_hours(world);
    let l = s.look.clone().unwrap_or_default();
    let names = |v: &[&Ail]| and_list(&v.iter().map(|a| a.name.clone()).collect::<Vec<_>>());
    let shown: Vec<&Ail> = l.can.iter().filter(|a| a.shown && !a.relapse).collect();
    let hidden: Vec<&Ail> = l.can.iter().filter(|a| !a.shown && !a.relapse).collect();
    let relapse: Vec<&Ail> = l.can.iter().filter(|a| a.relapse).collect();
    let blood: Vec<&Ail> = l.cannot.iter().filter(|a| a.blood).collect();
    let other: Vec<&Ail> = l
        .cannot
        .iter()
        .filter(|a| !a.blood && !a.cures.is_empty())
        .collect();
    let told = s.last_told().cloned().unwrap_or_default();
    let hunt = s.hunt.clone().unwrap_or_default();
    let healer = if l.healer.is_empty() {
        d.healers.first().map(|h| h.who.clone()).unwrap_or_default()
    } else {
        l.healer.clone()
    };
    let last_cure = s.cures.last().cloned().unwrap_or_default();
    let bitten = s
        .bites
        .iter()
        .rev()
        .find(|b| b.found)
        .map(|b| b.target.clone())
        .unwrap_or_default();
    match what {
        "sick_found" => json!(!l.can.is_empty() || !l.cannot.is_empty()),
        "sick_names" => json!(names(&shown)),
        "sick_hidden" => json!(names(&hidden)),
        "sick_relapse" => json!(names(&relapse)),
        "sick_blood" => json!(names(&blood)),
        "sick_beast" => json!(blood.iter().any(|a| a.id == "lycanthropy")),
        "sick_thirst" => json!(blood.iter().any(|a| a.id == "vampirism")),
        "sick_other" => json!(names(&other)),
        "sick_other_cure" => json!(other.first().map(|a| a.cures.clone()).unwrap_or_default()),
        "sick_can_mend" => json!(!l.can.is_empty()),
        "sick_price" => json!(l.price),
        "sick_half" => json!(l.half()),
        "sick_have" => json!(l.have),
        "sick_refused" => json!(!l.refused.is_empty()),
        "sick_why" => json!(l.refused),
        "sick_poor" => {
            json!(!l.can.is_empty() && l.price > 0 && charity_why(world, &healer).is_empty())
        }
        "sick_can_half" => {
            json!(l.price > 0 && !s.defaulted && s.owed(&healer) == 0 && l.have >= l.half())
        }
        "sick_cheated" => json!(s.defaulted),
        "sick_owes" => json!(s.owed("")),
        "sick_credit_days" => json!(
            d.healer(&healer)
                .map_or(CREDIT_DAYS, HealerDef::credit)
                .round() as u64
        ),
        "sick_due" => json!(
            s.cures
                .iter()
                .find(|c| c.owed > 0 && !c.settled && !c.defaulted)
                .map(|c| due_words(c.due_h, now))
                .unwrap_or_default()
        ),
        "sick_cured_names" => json!(and_list(&last_cure.names)),
        "sick_last_paid" => json!(last_cure.paid),
        "sick_last_owed" => json!(last_cure.owed),
        "sick_healer" => json!(healer),
        // The beast.
        "sick_beast_fresh" => json!(s.last_told().is_some_and(|n| now - n.tell_h <= FRESH_H)),
        "sick_night_place" => json!(where_words(world, &told.place)),
        "sick_night_witness" => json!(told.witnesses().first().cloned().unwrap_or_default()),
        "sick_night_saw" => json!(told.witnesses().len()),
        "sick_hunt_up" => json!(
            s.hunt
                .as_ref()
                .is_some_and(|h| !h.over && h.kind == "beast")
        ),
        "sick_hunt_purse" => json!(hunt.purse),
        "sick_hunt_houses" => json!(hunt.houses),
        "sick_hunt_nights" => json!(hunt.nights_left),
        "sick_hunt_all" => json!(d.nights()),
        "sick_beast_slain" => json!(hunt.slain),
        "sick_hunt_paid" => json!(hunt.paid),
        "sick_named" => json!(s.named),
        "sick_named_by" => json!(s.named_by),
        "sick_silence_price" => json!(d.silence()),
        "sick_bitten" => json!(bitten),
        "sick_bites" => json!(s.bites_found(now)),
        "sick_reeve" => json!(d.reeve()),
        _ => Json::Null,
    }
}

pub fn state(world: &World) -> Json {
    let Some(s) = world.get_resource::<Sick>() else {
        return json!({"cures": [], "nights": [], "notes": []});
    };
    json!({"look": s.look, "cures": s.cures, "caught": s.caught, "nights": s.nights,
           "knowers": s.knowers, "bites": s.bites, "hunt": s.hunt, "named": s.named,
           "named_by": s.named_by, "defaulted": s.defaulted, "owed": s.owed(""),
           "notes": s.notes})
}

/// A save's book put back.
pub fn restore(world: &mut World, saved: Sick) {
    let mut s = world.get_resource_or_insert_with(Sick::default);
    let quiet = s.quiet;
    *s = saved;
    s.quiet = quiet;
    s.version += 1;
}

pub fn after_load(world: &mut World) {
    if let Some(mut s) = world.get_resource_mut::<Sick>() {
        s.version += 1;
    }
}

/// Points the editor's shots put in (its yard is not the Valley's).
#[derive(Resource, Clone, Debug, Default)]
pub struct SickPlaces {
    pub court: Option<DVec3>,
    pub healer: Option<DVec3>,
}

fn point(v: Option<&Json>) -> Option<DVec3> {
    let a = v?.as_array()?;
    Some(DVec3::new(
        a.first()?.as_f64()?,
        a.get(1)?.as_f64()?,
        a.get(2)?.as_f64()?,
    ))
}

pub fn register(app: &mut App) {
    app.init_resource::<Sick>();
    app.register_api(
        "story.sick",
        "The healer's hands and the beast in the lanes. {act: \"look\", healer} the healer looks \
         the player over (rpg.cure's ask: what they can mend, what they can't, the price); \
         {act: \"cure\", healer} for the price; {act: \"half\", healer} half now, the rest due \
         in the healer's days; {act: \"charity\", healer} for nothing, to the poor; {act: \
         \"settle\", healer} the rest paid; {act: \"tell\", night?} the beast's night told at the \
         cross now; {act: \"out\"} the night watch out now; {act: \"bites\"} the bitten find the \
         marks now; {act: \"came\", who} / {act: \"silence\", who} / {act: \"refuse\", who} the \
         one who saw; {act: \"claim\"} the beast's head; {act: \"at\", court?: [x, y, z], \
         healer?: [x, y, z]} the editor's yard; {act: \"quiet\", quiet}. Returns the book.",
        r#"{"act": "look", "healer": "Una Vell"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            world.get_resource_or_insert_with(Sick::default);
            let res = |r: Result<Json, String>| match r {
                Ok(v) => {
                    let mut o = json!({"ok": true});
                    if let (Json::Object(o), Json::Object(v)) = (&mut o, v) {
                        o.extend(v);
                    }
                    o
                }
                Err(why) => json!({"ok": false, "why": why}),
            };
            let healer = if s("healer").is_empty() {
                first_healer(world)
            } else {
                s("healer")
            };
            let out = match s("act").as_str() {
                "look" => res(look(world, &healer).map(|l| json!({"found": l}))),
                "cure" => res(cure(world, &healer).map(|p| json!({"paid": p}))),
                "half" => res(half(world, &healer).map(|p| json!({"paid": p}))),
                "charity" => res(charity(world, &healer).map(|_| json!({}))),
                "settle" => res(settle(world, &healer).map(|p| json!({"paid": p}))),
                "tell" => {
                    let n = args["night"].as_u64().map(|n| n as u32);
                    res(tell(world, n).map(|_| json!({})))
                }
                "out" => {
                    out(world);
                    json!({"ok": true})
                }
                "bites" => json!({"ok": true, "found": find_bites(world)}),
                "came" => res(came(world, &s("who")).map(|c| json!({"choice": c}))),
                "silence" => res(silence(world, &s("who")).map(|p| json!({"paid": p}))),
                "refuse" => res(refuse(world, &s("who")).map(|_| json!({}))),
                "claim" => res(claim(world).map(|p| json!({"paid": p}))),
                "at" => {
                    let mut p = world.get_resource_or_insert_with(SickPlaces::default);
                    if let Some(c) = point(args.get("court")) {
                        p.court = Some(c);
                    }
                    if let Some(h) = point(args.get("healer")) {
                        p.healer = Some(h);
                    }
                    json!({"ok": true})
                }
                "quiet" => {
                    let q = args.get("quiet").and_then(Json::as_bool).unwrap_or(true);
                    world.resource_mut::<Sick>().quiet = q;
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

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn the_morning_bell_and_lists_read_as_said() {
        assert_eq!(next_bell(3.0), 8.0);
        assert_eq!(next_bell(8.0), 8.0);
        assert_eq!(next_bell(23.0), 32.0);
        assert_eq!(next_bell(30.0), 32.0);
        assert_eq!(and_list(&[]), "");
        assert_eq!(and_list(&["rot lung".into()]), "rot lung");
        assert!(due_words(9.5 + 72.0, 9.5).starts_with("in three days, "));
        assert!(due_words(33.0, 9.0).starts_with("tomorrow, "));
        assert!(!due_words(15.0, 9.0).contains("day"));
        assert_eq!(
            and_list(&["rot lung".into(), "venom".into(), "wolf fever".into()]),
            "rot lung, venom and wolf fever"
        );
        let l = Look {
            price: 45,
            ..Default::default()
        };
        assert_eq!(l.half(), 23);
    }
}
