//! The town's dead: murder in the law, the watch's view of the body, the wergild and the burial
//! (Round 47, research §52).
//!
//! NPC AI's villagers find a body, cry out, fetch the watch to view it, name the killer if they
//! saw it done, keep vigil and mourn at home (`engine_npc::dead`); "the game decides when the
//! body is taken away". This is the game's side, by story events and `Died` alone:
//!
//! * **The dead remembered** ([`Death`], saved): each resident who dies (`Died`), and anyone
//!   NPC AI finds dead (`found_dead`), with how they died (NPC AI's `murder`, `beast` or
//!   `dead`), who found them, who viewed the body (`viewed`: the medieval coroner's view, *super
//!   visum corporis*), who was named as the killer there (`named`) and who mourns them
//!   (`mourn`). The law panel shows it.
//! * **Murder** is charged as murder: [`WERGILD`] chits, the worst crime; word of it never
//!   fades ([`super::fade_days`]); the watch takes no coin for a life (no paying it off at the
//!   stop, no talking out of it) and the lockup is the longest ([`super::MOST_DAYS`]). An
//!   assault whose victim dies of it (NPC AI's `murder`) becomes murder.
//! * **Wergild.** Before the crown made killing a felony, a slayer paid the dead's kin their
//!   wergild (a churl's was 200 shillings): `<<pay_wergild>>` pays [`WERGILD`] chits to one of
//!   the household of the slain (`rpg.pay`), at the watch's stop (`law.yarn`) or at their door
//!   (`dead.yarn`), and the murder is answered: its charge goes, and the hue with it if nothing
//!   else is owed. A murder answered is not charged again when a witness names them later.
//! * **Burial.** A body found is taken away to be buried at [`BURY_HOUR`] the morning after
//!   ([`LIE_H`] at the least: the night's vigil, as a corpse lay at the lychgate a day or so
//!   before its funeral): the body is despawned, a grave is made (a stand-in mound and cross)
//!   in the region's churchyard (a place of kind [`GRAVE_KINDS`]) or beside its shrine or
//!   church, and the priest there comes to its foot (NPC AI's errand, [`BURIAL_H`]) and says
//!   `dead.yarn`'s `Burial` over it.
//! * **Mourning.** The household mourns from the day they hear of it through the burial and a
//!   day ([`MOURN_H`], NPC AI's span) past it: `mourning()` and `mourned()` for their greetings
//!   in `dead.yarn`, and `killed_their_kin()` when the player is the killer.

use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use engine_core::math::DVec3;
use engine_core::registry::call_api;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use super::{Law, SANCTUARY_KINDS, chits, has_api, name_of, region_of, settle};
use crate::quest_world::{StoryWorld, game_hours, place_center, player, pos_of};

/// A life's price: the murder charge, and the wergild the dead's kin take for it (the 200
/// shillings of a churl's wergild in the Anglo-Saxon codes, a shilling a chit).
pub const WERGILD: u64 = 200;
/// The hour of a burial (game hours of the day).
pub const BURY_HOUR: f64 = 10.0;
/// Hours a body lies before it is buried, at the least (the night's vigil).
pub const LIE_H: f64 = 8.0;
/// Game hours the household mourns (NPC AI's `dead::MOURN_H`).
pub const MOURN_H: f64 = 24.0;
/// Places the dead are buried in; else beside a shrine, church or chapel of the region.
pub const GRAVE_KINDS: [&str; 3] = ["churchyard", "graveyard", "cemetery"];
/// The dead's file, and the priest's words at a burial.
pub const DEAD_FILE: &str = "dialogue/shared/dead";
pub const BURIAL_NODE: &str = "Burial";
/// The priest's errand to the grave (NPC AI's `go_to`), how long they stay (game hours), and
/// how long the words wait for them to get there (seconds).
pub const BURIAL_ERRAND: &str = "law.burial";
pub const BURIAL_H: f64 = 1.0;
pub const BURIAL_WAIT_S: f64 = 30.0;
/// The dead remembered.
const DEATHS: usize = 32;

/// One of the dead.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Death {
    /// Their name, and their resident id ("" for a stranger).
    pub who: String,
    pub id: String,
    /// Their households as NPC AI keys them: `household.*` groups and `home:<their home>`.
    pub homes: Vec<String>,
    /// murder, beast or dead (NPC AI's word, once found).
    pub how: String,
    /// The player killed them.
    pub by_player: bool,
    pub region: String,
    /// Where they lie (a room or place id).
    pub place: String,
    /// Game hours: when they died.
    pub hours: f64,
    /// Who found them, and when.
    pub finder: String,
    pub found_h: Option<f64>,
    /// The watchman who viewed the body, and when.
    pub viewer: String,
    pub viewed_h: Option<f64>,
    /// Named as the killer at the view (the player's own name for them), and by whom.
    pub killer: String,
    pub named_by: String,
    /// Those who mourn them, and since when.
    pub kin: Vec<(String, f64)>,
    /// Game hours: buried; where (the place's name) and the grave's middle.
    pub buried_h: Option<f64>,
    pub grave: String,
    pub grave_at: Option<[f64; 3]>,
    /// The wergild paid for them, and to whom.
    pub wergild: u64,
    pub paid_to: String,
    /// The body, while it lies (not saved).
    #[serde(skip)]
    pub body: Option<Entity>,
}

impl Death {
    /// The view's verdict, in words.
    pub fn verdict(&self) -> &'static str {
        match self.how.as_str() {
            "murder" => "murder",
            "beast" => "killed by a beast",
            _ => "misadventure",
        }
    }

    /// When they are buried: [`BURY_HOUR`] of the first day at least [`LIE_H`] after they died.
    pub fn bury_at(&self) -> f64 {
        let earliest = self.hours + LIE_H;
        let at = (earliest / 24.0).floor() * 24.0 + BURY_HOUR;
        if at >= earliest { at } else { at + 24.0 }
    }

    /// Until when one who began to mourn them at `since` mourns: [`MOURN_H`] from then, and
    /// at the least till [`MOURN_H`] past the burial (the household mourns through the
    /// burial, and the day after it).
    pub fn mourn_until(&self, since: f64) -> f64 {
        let buried = self.buried_h.unwrap_or_else(|| self.bury_at());
        (since + MOURN_H).max(buried + MOURN_H)
    }

    fn kin_of(&self, homes: &[String]) -> bool {
        !self.homes.is_empty() && homes.iter().any(|h| self.homes.contains(h))
    }
}

/// A burial going on: the priest sent to the grave's foot (NPC AI's errand), when (game hours
/// and the real clock), and whether the words are said.
#[derive(Clone, Debug, PartialEq)]
pub struct Burial {
    pub priest: Entity,
    pub name: String,
    pub hours: f64,
    pub sent: f64,
    pub said: bool,
}

/// A resident's id and households (NPC AI's `Resident`, through the registry).
pub fn resident(world: &World, e: Entity) -> Option<(String, Vec<String>)> {
    let get = world
        .get_resource::<engine_core::registry::TypeRegistry>()
        .and_then(|r| r.component("Resident").map(|c| c.get))?;
    let r = get(world, e)?;
    let mut homes: Vec<String> = r["groups"]
        .as_array()
        .map(|gs| {
            gs.iter()
                .filter_map(Json::as_str)
                .filter(|g| g.starts_with("household."))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    if let Some(h) = r["home"].as_str().filter(|h| !h.is_empty()) {
        homes.push(format!("home:{h}"));
    }
    Some((r["id"].as_str().unwrap_or_default().to_string(), homes))
}

fn is_priest(world: &World, e: Entity) -> bool {
    let Some(get) = world
        .get_resource::<engine_core::registry::TypeRegistry>()
        .and_then(|r| r.component("Resident").map(|c| c.get))
    else {
        return false;
    };
    get(world, e).is_some_and(|r| {
        r["groups"]
            .as_array()
            .is_some_and(|gs| gs.iter().any(|g| g == "trade.priest"))
    })
}

/// The living residents: (entity, name, id, households).
fn residents(world: &mut World) -> Vec<(Entity, String, String, Vec<String>)> {
    let all: Vec<(Entity, String)> = world
        .query::<(Entity, &engine_core::prelude::Name)>()
        .iter(world)
        .map(|(e, n)| (e, n.as_str().to_string()))
        .collect();
    let law = world.resource::<Law>();
    let lying: Vec<Entity> = law.dead.iter().filter_map(|d| d.body).collect();
    all.into_iter()
        .filter(|(e, _)| !lying.contains(e))
        .filter_map(|(e, n)| resident(world, e).map(|(id, homes)| (e, n, id, homes)))
        .collect()
}

fn death_of(law: &Law, body: Entity) -> Option<usize> {
    law.dead
        .iter()
        .rposition(|d| d.body == Some(body) && d.buried_h.is_none())
}

/// The residents who died this step (`Died`), remembered.
pub(super) fn died(world: &mut World, me: Entity) {
    let deaths: Vec<engine_world::Died> = {
        let mut cursor = std::mem::take(&mut world.resource_mut::<Law>().died);
        let v = match world.get_resource::<Messages<engine_world::Died>>() {
            Some(m) => cursor.read(m).copied().collect(),
            None => Vec::new(),
        };
        world.resource_mut::<Law>().died = cursor;
        v
    };
    for d in deaths {
        if d.entity == me || death_of(world.resource::<Law>(), d.entity).is_some() {
            continue;
        }
        let Some((id, homes)) = resident(world, d.entity) else {
            continue;
        };
        let at = pos_of(world, d.entity);
        let region = region_of(world, "", at);
        let who = name_of(world, d.entity);
        let by_player = d.killer == Some(me);
        let death = Death {
            who: who.clone(),
            id,
            homes,
            how: if d.killer.is_some_and(|k| k != d.entity) {
                "murder".into()
            } else {
                "dead".into()
            },
            by_player,
            region,
            hours: game_hours(world),
            body: Some(d.entity),
            ..Default::default()
        };
        let mut law = world.resource_mut::<Law>();
        law.dead.push(death);
        if law.dead.len() > DEATHS {
            law.dead.remove(0);
        }
        if by_player {
            law.note(format!("killed {who}"));
        }
    }
}

/// NPC AI's words about the dead (`found_dead`, `report_dead`, `viewed`, `named`, `murder`,
/// `mourn`, and the priest's `arrive` at a grave): whether `ev` was one.
pub(super) fn told(world: &mut World, ev: &engine_world::StoryEvent, me: Entity) -> bool {
    let kind = ev.kind.as_str();
    // The priest at the grave's foot: the words.
    if kind == "arrive" && ev.item == BURIAL_ERRAND {
        if let Some(b) = world.resource::<Law>().burial.clone()
            && !b.said
        {
            words(world, &b.name);
        }
        return true;
    }
    if !matches!(
        kind,
        "found_dead" | "report_dead" | "viewed" | "named" | "murder" | "mourn"
    ) {
        return false;
    }
    let now = game_hours(world);
    let target = ev.target.map(|e| name_of(world, e)).unwrap_or_default();
    match kind {
        "found_dead" => {
            let Some(body) = ev.actor else {
                return true;
            };
            let i = match death_of(world.resource::<Law>(), body) {
                Some(i) => i,
                None => {
                    // A stranger (no resident), or dead before the law looked.
                    let at = pos_of(world, body);
                    let region = region_of(world, &ev.place, at);
                    let (id, homes) = resident(world, body).unwrap_or_default();
                    let who = name_of(world, body);
                    let mut law = world.resource_mut::<Law>();
                    law.dead.push(Death {
                        who,
                        id,
                        homes,
                        region,
                        hours: now,
                        body: Some(body),
                        ..Default::default()
                    });
                    law.dead.len() - 1
                }
            };
            let mut law = world.resource_mut::<Law>();
            let d = &mut law.dead[i];
            d.how = if ev.item.is_empty() {
                "dead".into()
            } else {
                ev.item.clone()
            };
            d.place = ev.place.clone();
            d.finder = target.clone();
            d.found_h = Some(now);
            let text = format!(
                "{} found dead{}: {}",
                d.who,
                if target.is_empty() {
                    String::new()
                } else {
                    format!(" by {target}")
                },
                d.verdict()
            );
            law.note(text);
        }
        "report_dead" => {
            if let Some(i) = ev.actor.and_then(|b| death_of(world.resource::<Law>(), b)) {
                let mut law = world.resource_mut::<Law>();
                let who = law.dead[i].who.clone();
                law.note(format!("word of {who}'s death taken to {target}"));
            }
        }
        "viewed" => {
            if let Some(i) = ev.actor.and_then(|b| death_of(world.resource::<Law>(), b)) {
                let mut law = world.resource_mut::<Law>();
                let d = &mut law.dead[i];
                d.viewer = target.clone();
                d.viewed_h = Some(now);
                if !ev.item.is_empty() {
                    d.how = ev.item.clone();
                }
                let text = format!("{target} views the body of {}: {}", d.who, d.verdict());
                law.note(text);
            }
        }
        "named" => {
            // At the view: the body the guard viewed last.
            let witness = residents(world)
                .into_iter()
                .find(|r| r.2 == ev.place)
                .map(|r| r.1)
                .unwrap_or_else(|| ev.place.clone());
            let killer = ev.actor;
            let killer_name = killer.map(|k| name_of(world, k)).unwrap_or_default();
            let mut law = world.resource_mut::<Law>();
            let Some(i) = law
                .dead
                .iter()
                .rposition(|d| d.viewer == target && d.killer.is_empty())
            else {
                return true;
            };
            let d = &mut law.dead[i];
            d.killer = killer_name.clone();
            d.named_by = witness.clone();
            if killer == Some(me) {
                d.by_player = true;
            }
            let who = d.who.clone();
            let whom = if killer == Some(me) {
                "them".to_string()
            } else {
                killer_name
            };
            law.note(format!("{witness} names {whom} as {who}'s killer"));
        }
        "murder" => {
            // Someone they struck has died of it: the assault is murder.
            if ev.actor != Some(me) {
                return true;
            }
            let slain = target.clone();
            let mut law = world.resource_mut::<Law>();
            if let Some(d) = law.dead.iter_mut().rev().find(|d| d.who == slain) {
                d.by_player = true;
                d.how = "murder".into();
            }
            let found = law.regions.iter_mut().find_map(|(name, r)| {
                let c = r.charges.iter_mut().rev().find(|c| c.crime == "assault")?;
                c.crime = "murder".into();
                c.slain = slain.clone();
                let more = WERGILD.saturating_sub(c.chits);
                c.chits += more;
                r.bounty += more;
                for o in r.open.iter_mut().filter(|o| *o == "assault") {
                    *o = "murder".into();
                }
                Some((name.clone(), r.bounty))
            });
            if let Some((region, owed)) = found {
                law.note(format!(
                    "{slain} died of it: the assault is murder ({WERGILD} chits, owed to their \
                     kin); {owed} owed in {region}"
                ));
            }
        }
        "mourn" => {
            if let Some(i) = ev.actor.and_then(|b| {
                let law = world.resource::<Law>();
                law.dead
                    .iter()
                    .rposition(|d| d.body == Some(b) || (!ev.place.is_empty() && d.id == ev.place))
            }) {
                let mut law = world.resource_mut::<Law>();
                let d = &mut law.dead[i];
                if !target.is_empty() && !d.kin.iter().any(|k| k.0 == target) {
                    let first = d.kin.is_empty();
                    d.kin.push((target.clone(), now));
                    if first {
                        let text = format!("{target} mourns {}", d.who);
                        law.note(text);
                    }
                }
            }
        }
        _ => {}
    }
    true
}

/// The one the player killed whose murder a new charge is for (in `region` first): unanswered
/// (no wergild) and not charged already. `None` when every killing is answered or charged.
pub(super) fn slain_for_charge(law: &Law, region: &str) -> Option<String> {
    let charged = |who: &str| {
        law.regions.values().any(|r| {
            r.charges
                .iter()
                .any(|c| c.crime == "murder" && c.slain == who)
        })
    };
    let open: Vec<&Death> = law
        .dead
        .iter()
        .filter(|d| d.by_player && d.wergild == 0 && !charged(&d.who))
        .collect();
    open.iter()
        .rev()
        .find(|d| d.region == region)
        .or(open.last())
        .map(|d| d.who.clone())
}

/// Whether every killing of theirs is answered (a wergild paid) and one was: a murder
/// named again after that is not charged again.
pub(super) fn answered(law: &Law) -> bool {
    let mine: Vec<&Death> = law.dead.iter().filter(|d| d.by_player).collect();
    !mine.is_empty() && mine.iter().all(|d| d.wergild > 0)
}

/// An unanswered murder charged in `region`: (its index, the slain, the chits).
pub fn murder_in(law: &Law, region: &str) -> Option<(usize, String, u64)> {
    law.regions.get(region).and_then(|r| {
        r.charges
            .iter()
            .position(|c| c.crime == "murder")
            .map(|i| (i, r.charges[i].slain.clone(), r.charges[i].chits))
    })
}

/// The murder charged for one of `homes`' household: (region, slain, chits).
fn murder_of_kin(law: &Law, homes: &[String]) -> Option<(String, String, u64)> {
    for (name, r) in &law.regions {
        for c in r.charges.iter().filter(|c| c.crime == "murder") {
            if law.dead.iter().any(|d| d.who == c.slain && d.kin_of(homes)) {
                return Some((name.clone(), c.slain.clone(), c.chits));
            }
        }
    }
    None
}

/// The murder the speaker can be paid for: theirs if they are of the slain's household, else
/// (the watchman at the stop) the stop's. (region, slain, chits).
fn murder_for(world: &mut World, owner: Option<Entity>) -> Option<(String, String, u64)> {
    let homes = owner.and_then(|o| resident(world, o)).map(|r| r.1);
    let law = world.resource::<Law>();
    if let Some(m) = homes.as_deref().and_then(|h| murder_of_kin(law, h)) {
        return Some(m);
    }
    let stop = law.stop.as_ref()?;
    if owner.is_some_and(|o| o != stop.guard) {
        return None;
    }
    murder_in(law, &stop.region).map(|(_, slain, chits)| (stop.region.clone(), slain, chits))
}

/// Whom the speaker mourns now ([`Death::mourn_until`]), and whether the player killed
/// them.
fn mourns(world: &mut World, owner: Entity) -> Option<(String, bool)> {
    let name = name_of(world, owner);
    let homes = resident(world, owner).map(|r| r.1).unwrap_or_default();
    let now = game_hours(world);
    let law = world.resource::<Law>();
    law.dead.iter().rev().find_map(|d| {
        let since = d
            .kin
            .iter()
            .find(|k| k.0 == name)
            .map(|k| k.1)
            .or_else(|| d.kin_of(&homes).then_some(d.found_h).flatten())?;
        (now < d.mourn_until(since)).then(|| (d.who.clone(), d.by_player))
    })
}

/// `story_info("law", …)` for the dead: `slain`, `wergild`, `can_pay_wergild`, `mourning`,
/// `mourned`, `killed_kin`, `buried`.
pub(super) fn info(world: &mut World, what: &str, owner: Option<Entity>) -> Json {
    match what {
        "slain" => json!(murder_for(world, owner).map(|m| m.1).unwrap_or_default()),
        "wergild" => json!(murder_for(world, owner).map_or(0, |m| m.2)),
        "can_pay_wergild" => {
            let owed = murder_for(world, owner).map_or(0, |m| m.2);
            json!(owed > 0 && chits(world).is_none_or(|c| c >= owed))
        }
        "mourning" => json!(owner.and_then(|o| mourns(world, o)).is_some()),
        "mourned" => json!(
            owner
                .and_then(|o| mourns(world, o))
                .map(|m| m.0)
                .unwrap_or_default()
        ),
        "killed_kin" => {
            let homes = owner.and_then(|o| resident(world, o)).map(|r| r.1);
            json!(homes.is_some_and(|h| {
                world
                    .resource::<Law>()
                    .dead
                    .iter()
                    .any(|d| d.by_player && d.kin_of(&h))
            }))
        }
        "buried" => json!(world.resource::<Law>().burying.clone()),
        _ => Json::Null,
    }
}

/// `story.law {act: "pay_wergild", kin?}`: the wergild of the murder the speaker can be paid
/// for, to them if they are of the slain's household, else to the nearest who is.
pub(super) fn pay_wergild(world: &mut World, args: &Json) -> Json {
    let speaker = args["kin"]
        .as_str()
        .filter(|n| !n.is_empty())
        .and_then(|n| engine_core::registry::find_by_name(world, n).ok());
    let Some((region, slain, owed)) = murder_for(world, speaker) else {
        return json!({"ok": false, "why": "There's no wergild owed here."});
    };
    let dead = world
        .resource::<Law>()
        .dead
        .iter()
        .rev()
        .find(|d| d.who == slain)
        .cloned()
        .unwrap_or_default();
    // Who takes it: the speaker if they are kin, else the nearest of the household.
    let me = player(world);
    let here = me.and_then(|p| pos_of(world, p)).unwrap_or(DVec3::ZERO);
    let kin: Vec<(Entity, String)> = residents(world)
        .into_iter()
        .filter(|r| dead.kin_of(&r.3))
        .map(|r| (r.0, r.1))
        .collect();
    let to = speaker
        .and_then(|s| kin.iter().find(|k| k.0 == s).cloned())
        .or_else(|| {
            kin.iter()
                .min_by(|a, b| {
                    let d = |e: Entity| pos_of(world, e).map_or(f64::MAX, |p| p.distance(here));
                    d(a.0).total_cmp(&d(b.0))
                })
                .cloned()
        });
    let Some((_, to_name)) = to else {
        return json!({"ok": false, "why": format!("Nobody of {slain}'s household is here to take it.")});
    };
    if has_api(world, "rpg.pay") {
        match call_api(world, "rpg.pay", json!({"amount": owed, "to": to_name})) {
            Ok(r) if r["ok"] == json!(false) => return json!({"ok": false, "why": r["why"]}),
            Err(e) => return json!({"ok": false, "why": e}),
            _ => {}
        }
    }
    let left = {
        let mut law = world.resource_mut::<Law>();
        if let Some(d) = law.dead.iter_mut().rev().find(|d| d.who == slain) {
            d.wergild = owed;
            d.paid_to = to_name.clone();
        }
        let r = law.regions.entry(region.clone()).or_default();
        if let Some(i) = r
            .charges
            .iter()
            .position(|c| c.crime == "murder" && c.slain == slain)
        {
            let c = r.charges.remove(i);
            r.bounty = r.bounty.saturating_sub(c.chits);
        }
        r.open.retain(|o| o != "murder");
        let left = r.bounty;
        law.note(format!(
            "paid {slain}'s wergild, {owed} chits, to {to_name}: the murder is answered"
        ));
        left
    };
    if left == 0 {
        settle(world, &region, "wergild", owed, 0);
    }
    json!({"ok": true, "paid": owed, "to": to_name, "owed": left})
}

/// Burials due, and the graves made.
pub(super) fn step(world: &mut World) {
    let now = game_hours(world);
    let due: Vec<usize> = world
        .resource::<Law>()
        .dead
        .iter()
        .enumerate()
        .filter(|(_, d)| d.found_h.is_some() && d.buried_h.is_none() && now >= d.bury_at())
        .map(|(i, _)| i)
        .collect();
    for i in due {
        bury(world, i, now);
    }
    // The priest walking to the grave: the words when there (or when they don't get there),
    // then back to their day.
    if let Some(b) = world.resource::<Law>().burial.clone() {
        if !b.said && super::real_now(world) - b.sent >= BURIAL_WAIT_S {
            words(world, &b.name);
        }
        if now - b.hours >= BURIAL_H {
            world.resource_mut::<Law>().burial = None;
            let _ = call_api(
                world,
                "npc.errand",
                json!({"who": b.priest.to_bits(), "off": true}),
            );
        }
    }
    graves(world);
}

/// The priest's words at the grave (`dead.yarn`'s `Burial`, a scene said over their head).
fn words(world: &mut World, priest: &str) {
    if let Some(b) = world.resource_mut::<Law>().burial.as_mut() {
        b.said = true;
    }
    if let Err(e) = call_api(
        world,
        "story.scene",
        json!({"path": DEAD_FILE, "node": BURIAL_NODE, "owner": priest, "actors": [priest],
               "earshot": 14.0}),
    ) {
        world
            .resource_mut::<Law>()
            .note(format!("dead.yarn {BURIAL_NODE} wouldn't play: {e}"));
    }
}

/// Taken away and buried: the body gone, the grave made, the priest's words.
fn bury(world: &mut World, i: usize, now: f64) {
    let d = world.resource::<Law>().dead[i].clone();
    if let Some(body) = d.body
        && let Ok(e) = world.get_entity_mut(body)
    {
        e.despawn();
    }
    let spot = grave_spot(world, &d.region);
    {
        let mut law = world.resource_mut::<Law>();
        let x = &mut law.dead[i];
        x.body = None;
        x.buried_h = Some(now);
        if let Some((title, at)) = &spot {
            x.grave = title.clone();
            x.grave_at = Some([at.x, at.y, at.z]);
        }
        law.burying = d.who.clone();
        law.note(match &spot {
            Some((title, _)) => format!("{} buried at {title}", d.who),
            None => format!("{} buried", d.who),
        });
    }
    // The priest of the region says the words, at the grave.
    let at = spot.map(|s| s.1);
    let priest = {
        let all: Vec<(Entity, String)> = world
            .query::<(Entity, &engine_core::prelude::Name)>()
            .iter(world)
            .map(|(e, n)| (e, n.as_str().to_string()))
            .collect();
        all.into_iter()
            .filter(|(e, _)| is_priest(world, *e))
            .min_by(|a, b| {
                let far = |e: Entity| match (pos_of(world, e), at) {
                    (Some(p), Some(g)) => p.distance(g),
                    _ => f64::MAX,
                };
                far(a.0).total_cmp(&far(b.0))
            })
    };
    // At the grave's foot, facing it, while the words are said (NPC AI's errand).
    if let (Some((pe, _)), Some(g)) = (&priest, at)
        && has_api(world, "npc.errand")
    {
        let foot = g + DVec3::new(1.5, 0.0, 0.0);
        let sent = call_api(
            world,
            "npc.errand",
            json!({"who": pe.to_bits(), "task": "go_to", "at": [foot.x, foot.y, foot.z],
                   "facing": [g.x, g.y, g.z], "name": BURIAL_ERRAND}),
        );
        if sent.is_ok() {
            let sent = super::real_now(world);
            world.resource_mut::<Law>().burial = Some(Burial {
                priest: *pe,
                name: priest.as_ref().map(|p| p.1.clone()).unwrap_or_default(),
                hours: now,
                sent,
                said: false,
            });
            return;
        }
    }
    if let Some((_, p)) = priest {
        words(world, &p);
    }
}

/// Where the region's next grave goes: in a churchyard (rows of graves) else beside a shrine,
/// church or chapel (a row going out from its side). (The place's name, the grave's middle.)
fn grave_spot(world: &mut World, region: &str) -> Option<(String, DVec3)> {
    let sw = world.get_resource::<StoryWorld>().cloned()?;
    let pick = |kinds: &[&str]| {
        sw.places
            .iter()
            .find(|p| p.region == region && kinds.contains(&p.kind.as_str()))
            .cloned()
    };
    let (place, inside) = match pick(&GRAVE_KINDS) {
        Some(p) => (p, true),
        None => (pick(&SANCTUARY_KINDS)?, false),
    };
    let c = place_center(world, &place)?;
    let title = place.title();
    let k = world
        .resource::<Law>()
        .dead
        .iter()
        .filter(|d| d.grave == title)
        .count() as f64;
    let r = place.radius_m();
    let at = if inside {
        // Rows of five graves side by side, from the yard's north-west quarter.
        let (col, row) = (k % 5.0, (k / 5.0).floor());
        c + DVec3::new(-r * 0.5 + row * 2.8, 0.0, -r * 0.5 + col * 1.3)
    } else {
        c + DVec3::new(r + 1.6, 0.0, k * 1.3)
    };
    Some((title, at))
}

/// Makes the graves not standing (just dug, or after a load): a mound and a cross, stand-ins
/// until the game has its own (`scene.spawn`; a bare marker where meshes can't be made).
fn graves(world: &mut World) {
    let made: Vec<(String, [f64; 3])> = {
        let law = world.resource::<Law>();
        law.dead
            .iter()
            .filter_map(|d| d.grave_at.map(|at| (d.who.clone(), at)))
            .filter(|(who, _)| !law.graves.contains(who))
            .collect()
    };
    for (who, at) in made {
        world.resource_mut::<Law>().graves.insert(who.clone());
        let name = format!("Grave of {who}");
        if engine_core::registry::find_by_name(world, &name).is_ok() {
            continue;
        }
        let part = |name: &str, at: [f64; 3], size: [f64; 3], rgb: [f64; 3]| {
            json!({"name": name, "components": {
                "Transform": {"translation": at},
                "MeshRenderer": {
                    "mesh": {"shape": {"Cuboid": {"size": size}}},
                    "material": {"inline": {"base_color": [rgb[0], rgb[1], rgb[2], 1.0],
                                            "perceptual_roughness": 0.95}}
                }
            }})
        };
        let earth = [0.27, 0.2, 0.14];
        let wood = [0.34, 0.24, 0.15];
        let doc = json!({"entities": [{
            "name": name,
            "components": {"Transform": {"translation": at}},
            "children": [
                part("Grave mound", [0.0, 0.13, 0.0], [2.0, 0.26, 0.95], earth),
                part("Grave cross", [-0.9, 0.55, 0.0], [0.07, 1.1, 0.09], wood),
                part("Grave cross bar", [-0.9, 0.8, 0.0], [0.07, 0.09, 0.55], wood),
            ]
        }]});
        if call_api(world, "scene.spawn", doc).is_err() {
            let _ = call_api(
                world,
                "entity.spawn",
                json!({"name": name, "components": {"Transform": {"translation": at}}}),
            );
        }
    }
}
