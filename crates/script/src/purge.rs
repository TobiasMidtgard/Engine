//! Clearing a name (Round 54, research §59): canonical purgation and the slanderer's penance.
//!
//! Common fame ([`crate::rumour`]) could hold a man for the court though nothing was proved.
//! The church's answer was purgation: the defamed swore they were innocent, and a number of
//! their neighbours of good report swore they believed it (compurgators: twelve for a bishop,
//! six for a priest, three for a deacon; the judge could set the number). They had to know the
//! accused, and not be strongly bound to them by feeling or money: so not their own household,
//! not those with a grudge, not those who believed the word. Too few, and the accused had
//! failed of purgation and answered as if proved. Defamation itself was the church courts' to
//! punish (Council of Oxford, 1222): the slanderer did public penance in church, before the
//! parish, and unsaid the words.
//!
//! * **Offered.** A case by common fame ([`crate::case`]) puts the one held to purgation: at the
//!   region's shrine, [`OATH_BEFORE_H`] before the court sits, [`NEED`] oath-helpers (the
//!   quest or `story.purge {act: "offer", need}` may say otherwise). The player of ill fame can
//!   ask for it too (the reeve's topic), and needs those who think well of them.
//! * **Asked.** `ask {who}`: they agree, or say why not ([`Helper::why`]: kin, spite, accuser,
//!   judge, believes, ill_fame, stranger, dead). One who believes the word can be set right
//!   (word.yarn's check) and asked again.
//! * **Sworn.** At the hour those who agreed are sent to the shrine (NPC AI's errands); once
//!   enough are there (or the time is up), the oaths are said over their heads one by one and
//!   the reeve gives the outcome: purged (let go, the word unsaid by oath, a player's charge
//!   struck off) or failed (the case holds whatever the talk does, and the court sentences).
//! * **Penance.** `sue {word}`: once the word is shown to be spite, or the accused purged, its
//!   source is put to penance at the shrine the next morning: they unsay it before everyone,
//!   the defamed forgives, and nobody holds the word any more.
//!
//! Facts: purge_<id> (open, purged, failed, withdrawn), purge_<id>_agreed, penance_<word>
//! (due, done, refused). StoryEvents: purged, purge_failed, penance (NPC AI and the RPG may
//! read them).

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_core::registry::call_api;
use engine_world::{RegardTier, StoryEvent};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::case::{PLAYER, flat, has_api, real_now, set_fact, tell};
use crate::quest_world::{game_hours, player, pos_of};

/// The node file of the oaths and the penance said over heads.
pub const PURGE_FILE: &str = "dialogue/shared/purge";
/// Oath-helpers a villager needs (STAND-IN: canon law set 3 for a deacon, 6 for a priest, 12
/// for a bishop, and let the judge choose).
pub const NEED: usize = 4;
/// The oaths are sworn this long before the court sits (game hours): ten for the noon court.
pub const OATH_BEFORE_H: f64 = 2.0;
/// An oath-helper within this of the shrine has come (m).
pub const COME_M: f64 = 12.0;
/// How long the reeve waits for oath-helpers to come: game hours, or real seconds (when the
/// clock stands still, as in the editor).
pub const WAIT_H: f64 = 0.5;
pub const WAIT_S: f64 = 40.0;
/// One oath said over a head every this many real seconds.
pub const SAY_S: f64 = 2.6;
/// The penance is done at this hour, at least [`PENANCE_AFTER_H`] after the suit (STAND-IN for
/// the next Sunday's service).
pub const PENANCE_HOUR: f64 = 9.0;
pub const PENANCE_AFTER_H: f64 = 8.0;
/// Notes kept.
pub const KEEP: usize = 24;

/// How an asked neighbour stands.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HelperState {
    /// Will swear.
    #[default]
    Agreed,
    /// Won't (see [`Helper::why`]).
    Refused,
    /// Came to the shrine and swore.
    Sworn,
    /// Agreed, and didn't come.
    Missing,
}

/// One asked to swear.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Helper {
    pub who: String,
    pub state: HelperState,
    /// Why they will or won't: known (they will), kin, spite, accuser, judge, believes,
    /// ill_fame, stranger, dead.
    pub why: String,
    /// Their grudge, in their words, when `why` is spite.
    pub grudge: String,
    pub asked_h: f64,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PurgeState {
    /// Waiting for the hour.
    #[default]
    Open,
    /// The hour came: the reeve waits for the oath-helpers.
    Gathering,
    /// The oaths are being said.
    Swearing,
    Purged,
    Failed,
    /// No longer needed (let go some other way).
    Withdrawn,
}

impl PurgeState {
    pub fn word(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Gathering => "gathering",
            Self::Swearing => "swearing",
            Self::Purged => "purged",
            Self::Failed => "failed",
            Self::Withdrawn => "withdrawn",
        }
    }

    pub fn ended(self) -> bool {
        matches!(self, Self::Purged | Self::Failed | Self::Withdrawn)
    }
}

/// One put to purgation.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Purgation {
    pub id: String,
    /// The word going round, and the case that holds them ("" none: the player's charge).
    pub word: String,
    pub case: String,
    /// Who swears ([`PLAYER`] the player), to what charge, in words ("the false sale of tin as
    /// copper").
    pub who: String,
    pub charge: String,
    pub crime: String,
    pub region: String,
    pub need: usize,
    /// Where (a place id) and when (game hours).
    pub place: String,
    pub place_name: String,
    pub at: Option<[f64; 3]>,
    pub due_h: f64,
    pub helpers: Vec<Helper>,
    pub state: PurgeState,
    pub outcome: String,
    pub ended_h: f64,
    /// The one held brought out of the cell to swear.
    pub brought: bool,
    /// Real seconds the gathering began (the editor's stand-still clock).
    #[serde(skip)]
    pub gather_real: f64,
}

impl Purgation {
    pub fn agreed(&self) -> usize {
        self.helpers
            .iter()
            .filter(|h| matches!(h.state, HelperState::Agreed | HelperState::Sworn))
            .count()
    }

    pub fn sworn(&self) -> usize {
        self.helpers
            .iter()
            .filter(|h| h.state == HelperState::Sworn)
            .count()
    }

    pub fn helper(&self, who: &str) -> Option<&Helper> {
        self.helpers.iter().find(|h| h.who == who)
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PenanceState {
    #[default]
    Due,
    /// At the shrine, saying it.
    Saying,
    Done,
    /// Didn't come: put out of the church (excommunicated) until they do.
    Refused,
}

impl PenanceState {
    pub fn word(self) -> &'static str {
        match self {
            Self::Due => "due",
            Self::Saying => "saying",
            Self::Done => "done",
            Self::Refused => "refused",
        }
    }
}

/// The slanderer put to penance.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Penance {
    pub word: String,
    /// Who unsays it, and of whom it was said.
    pub who: String,
    pub of: String,
    /// What they said ("Corwen sold three pots of tin ..."), as the penance repeats it.
    pub said: String,
    pub place: String,
    pub place_name: String,
    pub at: Option<[f64; 3]>,
    pub due_h: f64,
    pub state: PenanceState,
    #[serde(skip)]
    pub gather_real: f64,
}

/// A line to be said over someone's head (the oaths, the penance), in order.
#[derive(Clone, Debug, Default)]
struct Say {
    owner: String,
    node: String,
}

/// Purgations and penances, as the story keeps them.
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Purges {
    pub purges: Vec<Purgation>,
    pub penances: Vec<Penance>,
    pub notes: Vec<String>,
    /// The one whose oaths or penance are being said now (index into purges; or penances when
    /// `saying_penance`), for the nodes' `purge_*` functions.
    pub current: Option<usize>,
    pub saying_penance: bool,
    /// The last asked (for the asked-for lines): (helper, purgation id).
    pub last_ask: Option<(String, String)>,
    #[serde(skip)]
    cursor: MessageCursor<StoryEvent>,
    #[serde(skip)]
    queue: Vec<Say>,
    #[serde(skip)]
    next_say: f64,
    #[serde(skip)]
    pub version: u64,
}

impl Purges {
    fn note(&mut self, s: String) {
        self.notes.insert(0, s);
        self.notes.truncate(KEEP);
        self.version += 1;
    }

    pub fn by_id(&self, id: &str) -> Option<usize> {
        self.purges.iter().rposition(|p| p.id == id)
    }

    /// The open purgation of `who` (the newest), if any.
    pub fn open_for(&self, who: &str) -> Option<usize> {
        self.purges
            .iter()
            .rposition(|p| p.who == who && !p.state.ended())
    }

    /// The newest purgation not ended (what a neighbour is asked to swear to).
    pub fn open(&self) -> Option<usize> {
        self.purges.iter().rposition(|p| !p.state.ended())
    }
}

/// Words for a number of people ("four").
pub fn number_words(n: usize) -> String {
    const W: [&str; 13] = [
        "none", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve",
    ];
    W.get(n).map_or_else(|| n.to_string(), |w| w.to_string())
}

fn who_words(who: &str) -> String {
    if who == PLAYER {
        crate::rumour::OUTLANDER.to_string()
    } else {
        who.to_string()
    }
}

fn entity_of(world: &mut World, who: &str) -> Option<Entity> {
    if who == PLAYER {
        player(world)
    } else {
        crate::story::named(world, who)
    }
}

fn alive(world: &mut World, who: &str) -> bool {
    if entity_of(world, who).is_none() {
        return false;
    }
    who == PLAYER
        || !world
            .get_resource::<crate::quest_world::StoryWorld>()
            .is_some_and(|s| s.dead.iter().any(|d| d == who))
}

/// Whether `e` carries the talk tag `tag` (the reeve's "reeve").
fn has_tag(world: &World, e: Entity, tag: &str) -> bool {
    world
        .get::<crate::quest_world::Talk>(e)
        .is_some_and(|t| t.tags.iter().any(|t| t == tag))
}

/// The region's shrine (a place of kind "shrine" or "church"): its id.
fn shrine_of(world: &World, region: &str) -> String {
    world
        .get_resource::<crate::quest_world::StoryWorld>()
        .and_then(|w| {
            w.places
                .iter()
                .filter(|p| p.kind == "shrine" || p.kind == "church")
                .find(|p| region.is_empty() || p.region == region)
                .or_else(|| {
                    w.places
                        .iter()
                        .find(|p| p.kind == "shrine" || p.kind == "church")
                })
                .map(|p| p.id.clone())
        })
        .unwrap_or_default()
}

/// The next `hour` o'clock at least `after` hours from `now` (game hours).
fn next_at(now: f64, hour: f64, after: f64) -> f64 {
    let mut t = (now / 24.0).floor() * 24.0 + hour;
    while t < now + after {
        t += 24.0;
    }
    t
}

// ---------------------------------------------------------------------------------- offered

/// What an offer needs (all optional but who): the case, the word, how many, where, when.
#[derive(Clone, Debug, Default)]
pub struct Offer {
    pub who: String,
    pub word: String,
    pub case: String,
    pub crime: String,
    pub charge: String,
    pub region: String,
    pub need: usize,
    pub place: Option<Json>,
    pub due_h: Option<f64>,
}

/// Puts `o.who` to purgation (or returns the one open for them).
pub fn offer(world: &mut World, o: Offer) -> usize {
    world.get_resource_or_insert_with(Purges::default);
    if let Some(i) = world.resource::<Purges>().open_for(&o.who) {
        return i;
    }
    let now = game_hours(world);
    let place_json = o
        .place
        .clone()
        .unwrap_or_else(|| json!(shrine_of(world, &o.region)));
    let (place, at) = crate::case::place_or_point(world, Some(&place_json));
    let place_name = if place.is_empty() {
        "the shrine".to_string()
    } else {
        crate::case::place_name(world, &place)
    };
    let due = o
        .due_h
        .unwrap_or_else(|| next_at(now, crate::case::COURT_HOUR - OATH_BEFORE_H, 4.0));
    let id = if o.case.is_empty() {
        format!("purge_{}", slug(&o.who))
    } else {
        o.case.clone()
    };
    let p = Purgation {
        id: id.clone(),
        word: o.word,
        case: o.case,
        who: o.who.clone(),
        charge: o.charge,
        crime: o.crime,
        region: o.region,
        need: if o.need == 0 { NEED } else { o.need },
        place,
        place_name: place_name.clone(),
        at: at.map(|a| [a.x, a.y, a.z]),
        due_h: due,
        ..Default::default()
    };
    let need = p.need;
    let i = {
        let mut ps = world.resource_mut::<Purges>();
        ps.purges.push(p);
        let i = ps.purges.len() - 1;
        ps.note(format!(
            "{} put to purgation: {} oath-helpers, at {place_name}, {}",
            who_words(&o.who),
            number_words(need),
            crate::case::hour_words(due)
        ));
        i
    };
    set_fact(world, &format!("purge_{id}"), json!("open"));
    set_fact(world, &format!("purge_{id}_agreed"), json!(0));
    i
}

fn slug(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

/// A case by common fame holds someone: they are put to purgation, before the court.
fn offer_for_cases(world: &mut World) {
    let Some(cs) = world.get_resource::<crate::case::Cases>() else {
        return;
    };
    let held: Vec<(String, String, String, String, String, f64)> = cs
        .cases
        .iter()
        .filter(|c| c.held && !c.fame.is_empty() && !c.state.ended())
        .map(|c| {
            (
                c.id.clone(),
                c.named.clone(),
                c.fame.clone(),
                c.crime.clone(),
                format!("{} of {}", crate::case::crime_words(&c.crime), c.what),
                c.due_h,
            )
        })
        .collect();
    for (case, named, word, crime, charge, court_h) in held {
        let region = world.resource::<crate::case::Cases>().cases[world
            .resource::<crate::case::Cases>()
            .by_id(&case)
            .unwrap_or(0)]
        .region
        .clone();
        let had = world
            .get_resource::<Purges>()
            .is_some_and(|ps| ps.purges.iter().any(|p| p.case == case && p.who == named));
        if had {
            continue;
        }
        offer(
            world,
            Offer {
                who: named,
                word,
                case,
                crime,
                charge,
                region,
                need: 0,
                place: None,
                due_h: Some(court_h - OATH_BEFORE_H),
            },
        );
    }
}

// ------------------------------------------------------------------------------------ asked

/// Whether `helper` will swear for the open purgation `i`, and why (or why not).
pub fn willing(world: &mut World, i: usize, helper: &str) -> (bool, String, String) {
    let p = world.resource::<Purges>().purges[i].clone();
    let who = p.who.as_str();
    if helper == who {
        return (false, "self".into(), String::new());
    }
    if !alive(world, helper) {
        return (false, "dead".into(), String::new());
    }
    // The reeve judges it.
    if let Some(e) = crate::story::named(world, helper)
        && has_tag(world, e, "reeve")
    {
        return (false, "judge".into(), String::new());
    }
    // Who named them, or put the word about.
    let named_by = world
        .get_resource::<crate::case::Cases>()
        .and_then(|cs| cs.by_id(&p.case).map(|k| cs.cases[k].named_by.clone()))
        .unwrap_or_default();
    let source = crate::rumour::source_of(world, &p.word);
    if helper == named_by || helper == source {
        return (false, "accuser".into(), String::new());
    }
    let g = crate::rumour::grudge_of(world, helper, who);
    if !g.is_empty() {
        return (false, "spite".into(), g);
    }
    if who != PLAYER && crate::rumour::same_home(world, helper, who) {
        return (false, "kin".into(), String::new());
    }
    if crate::rumour::exposed_anywhere(world, helper) {
        return (false, "ill_fame".into(), String::new());
    }
    if crate::rumour::believes(world, helper, who) {
        return (false, "believes".into(), String::new());
    }
    // They must know the one they swear for: the player, by what they think of them; a
    // villager, by living in the same village.
    let knows = if who == PLAYER {
        crate::story::named(world, helper)
            .and_then(|e| crate::standing::regard_of(world, e))
            .is_some_and(|r| r.tier >= RegardTier::Known)
    } else {
        village_of(world, helper) == village_of(world, who) && !village_of(world, who).is_empty()
    };
    if !knows {
        return (false, "stranger".into(), String::new());
    }
    (true, "known".into(), String::new())
}

fn village_of(world: &mut World, who: &str) -> String {
    let home = world
        .get_resource::<crate::rumour::Rumours>()
        .and_then(|r| r.homes.get(who).cloned())
        .or_else(|| crate::story::named(world, who).map(|e| crate::case::home_of(world, e)))
        .unwrap_or_default();
    home.split('.').next().unwrap_or_default().to_string()
}

/// The player asks `helper` to swear for the open purgation (of `for_who`, else the newest).
fn ask(world: &mut World, helper: &str, for_who: &str) -> Json {
    let i = {
        let ps = world.get_resource_or_insert_with(Purges::default);
        if for_who.is_empty() {
            ps.open()
        } else {
            ps.open_for(for_who)
        }
    };
    let Some(i) = i else {
        return json!({"ok": false, "why": "Nobody is to purge themselves."});
    };
    let now = game_hours(world);
    let (yes, why, grudge) = willing(world, i, helper);
    let (id, who, agreed) = {
        let mut ps = world.resource_mut::<Purges>();
        let p = &mut ps.purges[i];
        let h = Helper {
            who: helper.to_string(),
            state: if yes {
                HelperState::Agreed
            } else {
                HelperState::Refused
            },
            why: why.clone(),
            grudge: grudge.clone(),
            asked_h: now,
        };
        match p.helpers.iter_mut().find(|x| x.who == helper) {
            Some(x) => *x = h,
            None => p.helpers.push(h),
        }
        let (id, who, agreed) = (p.id.clone(), p.who.clone(), p.agreed());
        ps.last_ask = Some((helper.to_string(), id.clone()));
        ps.note(format!(
            "{helper} {} for {}: {why}",
            if yes { "will swear" } else { "won't swear" },
            who_words(&who)
        ));
        (id, who, agreed)
    };
    set_fact(world, &format!("purge_{id}_agreed"), json!(agreed));
    json!({"ok": yes, "agreed": yes, "why": why, "grudge": grudge, "for": who,
           "count": agreed})
}

// ------------------------------------------------------------------------------------ sworn

/// Where the purgation is sworn (the place's middle, or the point given).
fn at_of(p: Option<[f64; 3]>) -> Option<DVec3> {
    p.map(|a| DVec3::new(a[0], a[1], a[2]))
}

fn summon(world: &mut World, who: &str, at: Option<DVec3>, name: &str) {
    let (Some(e), Some(at)) = (entity_of(world, who), at) else {
        return;
    };
    if who == PLAYER || !has_api(world, "npc.errand") {
        return;
    }
    // Round the shrine, not on top of each other.
    let n = (crate::rumour::roll(&[who, name], 1) * std::f64::consts::TAU).sin_cos();
    let spot = at + DVec3::new(n.0 * 2.2, 0.0, n.1 * 2.2);
    let _ = call_api(
        world,
        "npc.errand",
        json!({"who": e.to_bits(), "task": "go_to", "name": name,
               "at": [spot.x, spot.y, spot.z]}),
    );
}

fn dismiss(world: &mut World, who: &str) {
    if who == PLAYER || !has_api(world, "npc.errand") {
        return;
    }
    if let Some(e) = entity_of(world, who) {
        let _ = call_api(
            world,
            "npc.errand",
            json!({"who": e.to_bits(), "off": true}),
        );
    }
}

/// Whether `who` has come (within [`COME_M`] of the shrine; anyone alive, where nobody runs
/// errands or the shrine is nowhere).
fn come(world: &mut World, who: &str, at: Option<DVec3>) -> bool {
    if !alive(world, who) {
        return false;
    }
    let Some(at) = at else {
        return true;
    };
    if !crate::quest_errands::errands_run(world) {
        return true;
    }
    entity_of(world, who)
        .and_then(|e| pos_of(world, e))
        .is_some_and(|p| flat(p, at) <= COME_M)
}

fn purgation_step(world: &mut World, i: usize) {
    let now = game_hours(world);
    let real = real_now(world);
    let p = world.resource::<Purges>().purges[i].clone();
    match p.state {
        PurgeState::Open => {
            // Let go some other way (spite shown, a clue, a confession): nothing to swear.
            if !p.case.is_empty() && !case_holds(world, &p.case, &p.who) {
                end(world, i, PurgeState::Withdrawn, "let go before the oath");
                return;
            }
            if now + WAIT_H < p.due_h {
                return;
            }
            // The hour is near: those who agreed go to the shrine, and the one held is
            // brought out to swear.
            let at = at_of(p.at);
            for h in p.helpers.iter().filter(|h| h.state == HelperState::Agreed) {
                summon(world, &h.who.clone(), at, "purge.oath");
            }
            if !p.brought {
                if let (false, Some(at)) = (p.case.is_empty(), at) {
                    crate::case::to_oath(world, &p.case, at + DVec3::new(0.0, 0.0, 1.4));
                }
                world.resource_mut::<Purges>().purges[i].brought = true;
            }
            if now >= p.due_h {
                let mut ps = world.resource_mut::<Purges>();
                ps.purges[i].state = PurgeState::Gathering;
                ps.purges[i].gather_real = real;
                ps.version += 1;
            }
        }
        PurgeState::Gathering => {
            let at = at_of(p.at);
            let agreed: Vec<String> = p
                .helpers
                .iter()
                .filter(|h| h.state == HelperState::Agreed)
                .map(|h| h.who.clone())
                .collect();
            let here: Vec<String> = agreed
                .iter()
                .filter(|w| come(world, w, at))
                .cloned()
                .collect();
            let waited = now >= p.due_h + WAIT_H || real - p.gather_real >= WAIT_S;
            if here.len() < p.need.min(agreed.len()) && !waited {
                return;
            }
            // Those here swear; those not, missing.
            let purged = here.len() >= p.need;
            {
                let mut ps = world.resource_mut::<Purges>();
                for h in ps.purges[i].helpers.iter_mut() {
                    if h.state == HelperState::Agreed {
                        h.state = if here.contains(&h.who) {
                            HelperState::Sworn
                        } else {
                            HelperState::Missing
                        };
                    }
                }
                ps.purges[i].state = PurgeState::Swearing;
                ps.current = Some(i);
                ps.saying_penance = false;
                // The oaths, over each head in turn: the accused's, each helper's, the reeve's.
                let mut q = vec![Say {
                    owner: p.who.clone(),
                    node: "Oath".into(),
                }];
                q.extend(here.iter().map(|w| Say {
                    owner: w.clone(),
                    node: "Swears".into(),
                }));
                ps.queue = q;
                ps.next_say = real;
                ps.version += 1;
            }
            let reeve = reeve_of(world);
            let mut ps = world.resource_mut::<Purges>();
            ps.queue.push(Say {
                owner: reeve,
                node: if purged { "Purged" } else { "Failed" }.into(),
            });
        }
        PurgeState::Swearing => {
            if !world.resource::<Purges>().queue.is_empty() {
                return;
            }
            let purged = p.sworn() >= p.need;
            for h in &p.helpers {
                dismiss(world, &h.who);
            }
            // The court sat while they swore (a wait skipped over the hours): too late.
            if !p.case.is_empty() && !case_holds(world, &p.case, &p.who) {
                end(world, i, PurgeState::Withdrawn, "the court sat first");
            } else if purged {
                purged_now(world, i);
            } else {
                failed_now(world, i);
            }
        }
        _ => {}
    }
}

fn case_holds(world: &World, case: &str, who: &str) -> bool {
    world
        .get_resource::<crate::case::Cases>()
        .is_some_and(|cs| {
            cs.by_id(case)
                .is_some_and(|k| cs.cases[k].held && cs.cases[k].named == who)
        })
}

/// The reeve (talk tag "reeve"), else the watch's man, else nobody.
fn reeve_of(world: &mut World) -> String {
    let folk = crate::case::people(world);
    for (e, name) in &folk {
        if has_tag(world, *e, "reeve") {
            return name.clone();
        }
    }
    for (e, name) in &folk {
        if crate::bounty::is_watch(world, *e) {
            return name.clone();
        }
    }
    String::new()
}

fn end(world: &mut World, i: usize, state: PurgeState, why: &str) {
    let now = game_hours(world);
    let id = {
        let mut ps = world.resource_mut::<Purges>();
        let p = &mut ps.purges[i];
        p.state = state;
        p.ended_h = now;
        p.outcome = why.to_string();
        let (id, who) = (p.id.clone(), p.who.clone());
        ps.note(format!("{}: {} ({why})", who_words(&who), state.word()));
        id
    };
    set_fact(world, &format!("purge_{id}"), json!(state.word()));
}

fn purged_now(world: &mut World, i: usize) {
    let p = world.resource::<Purges>().purges[i].clone();
    let n = p.sworn();
    end(
        world,
        i,
        PurgeState::Purged,
        &format!("{} swore with them", number_words(n)),
    );
    if !p.case.is_empty() {
        crate::case::clear_by_oath(world, &p.case);
    }
    if !p.word.is_empty() {
        crate::rumour::unsay(world, &p.word, "oath");
    }
    if p.who == PLAYER && !p.crime.is_empty() {
        crate::bounty::purge_charge(world, &p.region, &p.crime);
    }
    if let Some(e) = entity_of(world, &p.who) {
        tell(
            world,
            StoryEvent {
                kind: "purged".into(),
                actor: Some(e),
                target: None,
                item: p.crime.clone(),
                place: p.place.clone(),
                amount: n as f64,
            },
        );
    }
}

fn failed_now(world: &mut World, i: usize) {
    let p = world.resource::<Purges>().purges[i].clone();
    let n = p.sworn();
    end(
        world,
        i,
        PurgeState::Failed,
        &format!("{} of {} swore", number_words(n), number_words(p.need)),
    );
    if !p.case.is_empty() {
        crate::case::failed_purgation(world, &p.case);
        crate::case::back_to_cell(world, &p.case);
    }
    if let Some(e) = entity_of(world, &p.who) {
        tell(
            world,
            StoryEvent {
                kind: "purge_failed".into(),
                actor: Some(e),
                target: None,
                item: p.crime.clone(),
                place: p.place.clone(),
                amount: n as f64,
            },
        );
    }
}

// --------------------------------------------------------------------------------- penance

/// The defamed (or the player for them) sues the word's source: penance at the shrine the
/// next morning. Only once the word is shown to be spite or the one it named purged.
fn sue(world: &mut World, word: &str) -> Json {
    world.get_resource_or_insert_with(Purges::default);
    let word = if word.is_empty() {
        // The newest word whose source is known.
        world
            .get_resource::<crate::rumour::Rumours>()
            .and_then(|rs| {
                rs.rumours
                    .iter()
                    .rev()
                    .find(|r| !crate::rumour::known_source(world, &r.id).is_empty())
                    .map(|r| r.id.clone())
            })
            .unwrap_or_default()
    } else {
        word.to_string()
    };
    if world
        .resource::<Purges>()
        .penances
        .iter()
        .any(|p| p.word == word)
    {
        return json!({"ok": false, "why": "They're already put to penance for it."});
    }
    let source = crate::rumour::known_source(world, &word);
    if source.is_empty() {
        return json!({"ok": false, "why": "Nobody knows who started it."});
    }
    let of = crate::rumour::subject_of(world, &word);
    let shown = world
        .get_resource::<crate::rumour::Rumours>()
        .and_then(|rs| rs.by_id(&word).map(|i| !rs.rumours[i].exposed.is_empty()))
        .unwrap_or(false);
    let purged = world.get_resource::<Purges>().is_some_and(|ps| {
        ps.purges
            .iter()
            .any(|p| p.word == word && p.state == PurgeState::Purged)
    });
    if !shown && !purged {
        return json!({"ok": false,
            "why": "Nothing's proved against them yet: show it was spite, or let the oath clear the name."});
    }
    if !alive(world, &source) {
        return json!({"ok": false, "why": "They're dead. It's God's to judge now."});
    }
    let now = game_hours(world);
    let region = world
        .get_resource::<crate::rumour::Rumours>()
        .and_then(|rs| rs.by_id(&word).map(|i| rs.rumours[i].region.clone()))
        .unwrap_or_default();
    let place = shrine_of(world, &region);
    let (place, at) = crate::case::place_or_point(world, Some(&json!(place)));
    let place_name = if place.is_empty() {
        "the shrine".into()
    } else {
        crate::case::place_name(world, &place)
    };
    let due = next_at(now, PENANCE_HOUR, PENANCE_AFTER_H);
    let said = format!(
        "{} {}",
        who_words(&of),
        crate::rumour::full_phrase(world, &word)
    );
    {
        let mut ps = world.resource_mut::<Purges>();
        ps.penances.push(Penance {
            word: word.clone(),
            who: source.clone(),
            of: of.clone(),
            said,
            place,
            place_name: place_name.clone(),
            at: at.map(|a| [a.x, a.y, a.z]),
            due_h: due,
            state: PenanceState::Due,
            gather_real: 0.0,
        });
        ps.note(format!(
            "{source} put to penance for what was said of {}: at {place_name}, {}",
            who_words(&of),
            crate::case::hour_words(due)
        ));
    }
    set_fact(world, &format!("penance_{word}"), json!("due"));
    json!({"ok": true, "who": source, "of": of, "due_h": due})
}

/// Who would set the penance going: a moved penance (a place to set a point for, the editor's).
pub fn set_penance_at(world: &mut World, word: &str, at: DVec3) {
    if let Some(mut ps) = world.get_resource_mut::<Purges>()
        && let Some(p) = ps.penances.iter_mut().rev().find(|p| p.word == word)
    {
        p.at = Some([at.x, at.y, at.z]);
    }
}

fn penance_step(world: &mut World, k: usize) {
    let now = game_hours(world);
    let real = real_now(world);
    let p = world.resource::<Purges>().penances[k].clone();
    match p.state {
        PenanceState::Due => {
            if now + WAIT_H < p.due_h {
                return;
            }
            let at = at_of(p.at);
            summon(world, &p.who, at, "purge.penance");
            summon(world, &p.of, at, "purge.penance");
            if now < p.due_h {
                return;
            }
            if p.gather_real == 0.0 {
                world.resource_mut::<Purges>().penances[k].gather_real = real;
                return;
            }
            if !alive(world, &p.who) {
                let mut ps = world.resource_mut::<Purges>();
                ps.penances[k].state = PenanceState::Refused;
                ps.note(format!("{}: dead before the penance", p.who));
                return;
            }
            let here = come(world, &p.who, at);
            let waited = now >= p.due_h + WAIT_H || real - p.gather_real >= WAIT_S;
            if !here && !waited {
                return;
            }
            if !here {
                {
                    let mut ps = world.resource_mut::<Purges>();
                    ps.penances[k].state = PenanceState::Refused;
                    ps.note(format!(
                        "{} didn't come to do penance: put out of the church",
                        p.who
                    ));
                }
                set_fact(world, &format!("penance_{}", p.word), json!("refused"));
                return;
            }
            let mut ps = world.resource_mut::<Purges>();
            ps.penances[k].state = PenanceState::Saying;
            ps.current = Some(k);
            ps.saying_penance = true;
            ps.queue = vec![
                Say {
                    owner: p.who.clone(),
                    node: "Penance".into(),
                },
                Say {
                    owner: p.of.clone(),
                    node: "Forgiven".into(),
                },
            ];
            ps.next_say = real;
            ps.version += 1;
        }
        PenanceState::Saying => {
            if !world.resource::<Purges>().queue.is_empty() {
                return;
            }
            dismiss(world, &p.who);
            dismiss(world, &p.of);
            crate::rumour::unsay(world, &p.word, "penance");
            {
                let mut ps = world.resource_mut::<Purges>();
                ps.penances[k].state = PenanceState::Done;
                ps.note(format!("{} unsaid it before everyone", p.who));
            }
            set_fact(world, &format!("penance_{}", p.word), json!("done"));
            let (a, b) = (crate::story::named(world, &p.who), entity_of(world, &p.of));
            if let Some(a) = a {
                tell(
                    world,
                    StoryEvent {
                        kind: "penance".into(),
                        actor: Some(a),
                        target: b,
                        item: p.word.clone(),
                        place: p.place.clone(),
                        amount: 0.0,
                    },
                );
            }
        }
        _ => {}
    }
}

/// The next line of the oaths or the penance, over its owner's head (a bark), once the one
/// before has had its time.
fn say_step(world: &mut World) {
    let real = real_now(world);
    let next = {
        let ps = world.resource::<Purges>();
        if ps.queue.is_empty() || real < ps.next_say {
            return;
        }
        ps.queue[0].clone()
    };
    {
        let mut ps = world.resource_mut::<Purges>();
        ps.queue.remove(0);
        ps.next_say = real + SAY_S;
        ps.version += 1;
    }
    if next.owner.is_empty() {
        return;
    }
    let owner = if next.owner == PLAYER {
        player(world).map(|e| json!(e.to_bits()))
    } else {
        Some(json!(next.owner))
    };
    if let Some(owner) = owner
        && has_api(world, "story.bark")
    {
        let _ = call_api(
            world,
            "story.bark",
            json!({"path": PURGE_FILE, "node": next.node, "owner": owner}),
        );
    }
}

pub fn step(world: &mut World) {
    world.get_resource_or_insert_with(Purges::default);
    // Read what was said of the dead (a helper killed is a helper missing).
    {
        let mut cursor = world.resource::<Purges>().cursor.clone();
        if let Some(m) = world.get_resource::<Messages<StoryEvent>>() {
            let _ = cursor.read(m).count();
        }
        world.resource_mut::<Purges>().cursor = cursor;
    }
    offer_for_cases(world);
    let n = world.resource::<Purges>().purges.len();
    for i in 0..n {
        if !world.resource::<Purges>().purges[i].state.ended() {
            purgation_step(world, i);
        }
    }
    let m = world.resource::<Purges>().penances.len();
    for k in 0..m {
        let s = world.resource::<Purges>().penances[k].state;
        if matches!(s, PenanceState::Due | PenanceState::Saying) {
            penance_step(world, k);
        }
    }
    say_step(world);
}

// ----------------------------------------------------------------------------- what's asked

pub fn state(world: &World) -> Json {
    let Some(ps) = world.get_resource::<Purges>() else {
        return json!({"purges": [], "penances": [], "notes": []});
    };
    json!({"purges": ps.purges, "penances": ps.penances, "notes": ps.notes,
           "current": ps.current, "saying_penance": ps.saying_penance})
}

/// `story_info("purge", owner or id, what)`: what Yarn and conditions ask.
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, text: &str) -> Json {
    world.get_resource_or_insert_with(Purges::default);
    // By purgation id (quest conditions): state, agreed, sworn, need; by word: penance.
    if owner.is_none() && !text.is_empty() {
        let ps = world.resource::<Purges>();
        return match what {
            "penance" => json!(
                ps.penances
                    .iter()
                    .rev()
                    .find(|p| p.word == text)
                    .map_or("", |p| p.state.word())
            ),
            _ => {
                let Some(p) = ps.by_id(text).map(|i| &ps.purges[i]) else {
                    return json!(match what {
                        "state" => json!(""),
                        _ => json!(0),
                    });
                };
                match what {
                    "state" => json!(p.state.word()),
                    "agreed" => json!(p.agreed()),
                    "sworn" => json!(p.sworn()),
                    "need" => json!(p.need),
                    _ => Json::Null,
                }
            }
        };
    }
    let ps = world.resource::<Purges>().clone();
    // The oaths or penance being said now (the nodes said over heads).
    let cur = ps.current.and_then(|i| {
        if ps.saying_penance {
            None
        } else {
            ps.purges.get(i).cloned()
        }
    });
    let pen = ps.current.and_then(|i| {
        if ps.saying_penance {
            ps.penances.get(i).cloned()
        } else {
            None
        }
    });
    let open = ps.open().map(|i| ps.purges[i].clone());
    // The oaths being sworn, else the purgation open, else the last sworn (a bark whose line
    // is read the frame after the outcome).
    let cur = cur
        .clone()
        .filter(|p| p.state == PurgeState::Swearing)
        .or_else(|| open.clone())
        .or(cur);
    let name = owner.map(|e| crate::case::name_of(world, e));
    let me = name.clone().unwrap_or_default();
    match what {
        // Of the purgation open (or being sworn).
        "open" => json!(open.is_some()),
        "for" => {
            if let Some(pe) = &pen
                && (pe.state == PenanceState::Saying || open.is_none())
            {
                return json!(who_words(&pe.of));
            }
            json!(cur.as_ref().map(|p| who_words(&p.who)).unwrap_or_default())
        }
        "charge" => json!(
            cur.as_ref()
                .or(open.as_ref())
                .map(|p| p.charge.clone())
                .unwrap_or_default()
        ),
        "need" => json!(cur.as_ref().map_or(0, |p| p.need)),
        "need_words" => json!(number_words(cur.as_ref().map_or(0, |p| p.need))),
        "agreed" => json!(cur.as_ref().map_or(0, |p| p.agreed())),
        "agreed_words" => json!(number_words(cur.as_ref().map_or(0, |p| p.agreed()))),
        "sworn_words" => json!(number_words(cur.as_ref().map_or(0, |p| p.sworn()))),
        "where" => json!(
            cur.as_ref()
                .or(open.as_ref())
                .map(|p| p.place_name.clone())
                .unwrap_or_default()
        ),
        "when" => json!(
            cur.as_ref()
                .or(open.as_ref())
                .map(|p| crate::case::hour_words(p.due_h))
                .unwrap_or_default()
        ),
        "me" => json!(open.as_ref().is_some_and(|p| p.who == PLAYER)),
        // The player of ill fame (a word is common fame of them) not yet put to purgation.
        "can_offer_me" => json!(
            ps.open_for(PLAYER).is_none()
                && world
                    .get_resource::<crate::rumour::Rumours>()
                    .is_some_and(|rs| rs.rumours.iter().any(|r| r.fame == PLAYER))
        ),
        // The penance being said: what they said, of whom.
        "said" => json!(pen.map(|p| p.said).unwrap_or_default()),
        // Of the speaker: whether they are the one to swear, whether they've been asked, and
        // how they answered.
        "accused" => json!(open.as_ref().is_some_and(|p| p.who == me)),
        "asked" => json!(open.as_ref().is_some_and(|p| p.helper(&me).is_some())),
        "will" => json!(
            open.as_ref()
                .and_then(|p| p.helper(&me))
                .is_some_and(|h| h.state == HelperState::Agreed)
        ),
        "why" => json!(
            open.as_ref()
                .and_then(|p| p.helper(&me))
                .map(|h| h.why.clone())
                .unwrap_or_default()
        ),
        "grudge" => json!(
            open.as_ref()
                .and_then(|p| p.helper(&me))
                .map(|h| h.grudge.clone())
                .unwrap_or_default()
        ),
        // Asked once and refused for believing it, and since set right: ask again.
        "ask_again" => json!(open.as_ref().and_then(|p| p.helper(&me)).is_some_and(|h| {
            h.state == HelperState::Refused
                && h.why == "believes"
                && !crate::rumour::believes(world, &me, &open.as_ref().unwrap().who)
        })),
        // A word whose source is known and could be sued (no penance yet).
        "suable" => {
            let words: Vec<String> = world
                .get_resource::<crate::rumour::Rumours>()
                .map(|rs| rs.rumours.iter().map(|r| r.id.clone()).collect())
                .unwrap_or_default();
            for w in words.iter().rev() {
                if ps.penances.iter().any(|p| &p.word == w) {
                    continue;
                }
                let src = crate::rumour::known_source(world, w);
                let shown = world
                    .get_resource::<crate::rumour::Rumours>()
                    .and_then(|rs| rs.by_id(w).map(|i| !rs.rumours[i].exposed.is_empty()))
                    .unwrap_or(false);
                let purged = ps
                    .purges
                    .iter()
                    .any(|p| &p.word == w && p.state == PurgeState::Purged);
                if !src.is_empty() && (shown || purged) {
                    return json!(src);
                }
            }
            json!("")
        }
        "penance_due" => json!(
            ps.penances
                .iter()
                .rev()
                .find(|p| p.state == PenanceState::Due)
                .map(|p| format!(
                    "{} does penance at {}, at {}",
                    p.who,
                    p.place_name,
                    crate::case::hour_words(p.due_h)
                ))
                .unwrap_or_default()
        ),
        _ => Json::Null,
    }
}

pub fn after_load(world: &mut World) {
    let story = world
        .get_resource::<Messages<StoryEvent>>()
        .map(Messages::get_cursor_current);
    let mut ps = world.get_resource_or_insert_with(Purges::default);
    if let Some(c) = story {
        ps.cursor = c;
    }
    // Oaths half said when saved are said again from the start.
    for p in ps.purges.iter_mut() {
        if p.state == PurgeState::Swearing {
            p.state = PurgeState::Gathering;
            for h in p.helpers.iter_mut() {
                if matches!(h.state, HelperState::Sworn | HelperState::Missing) {
                    h.state = HelperState::Agreed;
                }
            }
        }
    }
    for p in ps.penances.iter_mut() {
        if p.state == PenanceState::Saying {
            p.state = PenanceState::Due;
        }
    }
    ps.queue.clear();
    ps.version += 1;
}

pub fn register(app: &mut App) {
    app.init_resource::<Purges>();
    app.register_api(
        "story.purge",
        "Clearing a name: canonical purgation (the accused's oath and oath-helpers of good \
         report) and the slanderer's penance. {act: \"offer\", who, word?, case?, crime?, \
         need?, place? (id or [x,y,z]), hour? (game hours)} puts someone to purgation (a case \
         by common fame does so itself); {act: \"ask\", who, for?} asks someone to swear \
         (they agree, or say why not: kin, spite, accuser, judge, believes, ill_fame, \
         stranger, dead); {act: \"swear\", id?} brings the hour now; {act: \"sue\", word?} \
         puts the word's source to penance; {act: \"penance_now\", word?} brings it now; \
         {act: \"at\", word, at} moves a penance (the editor's). Returns purgations, \
         penances and notes.",
        r#"{"act": "ask", "who": "Hild Saddler"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            world.get_resource_or_insert_with(Purges::default);
            let out = match s("act").as_str() {
                "offer" => {
                    let who = match s("who").as_str() {
                        "" => return Err("story.purge offer: who?".into()),
                        "player" => PLAYER.to_string(),
                        w => w.to_string(),
                    };
                    let mut word = s("word");
                    let mut crime = s("crime");
                    // The player of ill fame: the word that is common fame of them.
                    if word.is_empty()
                        && let Some(r) =
                            world
                                .get_resource::<crate::rumour::Rumours>()
                                .and_then(|rs| {
                                    rs.rumours
                                        .iter()
                                        .rev()
                                        .find(|r| r.fame == who || r.was_fame.contains(&who))
                                        .cloned()
                                })
                    {
                        word = r.id.clone();
                        if crime.is_empty() {
                            crime = r.crime.clone();
                        }
                    }
                    if who == PLAYER && word.is_empty() {
                        return Err("Nobody says anything of you to purge.".into());
                    }
                    let region = world
                        .get_resource::<crate::rumour::Rumours>()
                        .and_then(|rs| rs.by_id(&word).map(|i| rs.rumours[i].region.clone()))
                        .unwrap_or_default();
                    let i = offer(
                        world,
                        Offer {
                            who,
                            word,
                            case: s("case"),
                            charge: crate::case::crime_words(&crime),
                            crime,
                            region,
                            need: args["need"].as_u64().unwrap_or(0) as usize,
                            place: args.get("place").cloned(),
                            due_h: args["hour"].as_f64(),
                        },
                    );
                    let id = world.resource::<Purges>().purges[i].id.clone();
                    json!({"ok": true, "id": id})
                }
                "ask" => ask(world, &s("who"), &s("for")),
                "swear" => {
                    let now = game_hours(world);
                    let id = s("id");
                    let mut ps = world.resource_mut::<Purges>();
                    let i = if id.is_empty() {
                        ps.open()
                    } else {
                        ps.by_id(&id)
                    };
                    match i {
                        Some(i) if ps.purges[i].state == PurgeState::Open => {
                            ps.purges[i].due_h = now;
                            json!({"ok": true})
                        }
                        _ => json!({"ok": false, "why": "Nothing to swear."}),
                    }
                }
                "sue" => sue(world, &s("word")),
                "penance_now" => {
                    let now = game_hours(world);
                    let word = s("word");
                    let mut ps = world.resource_mut::<Purges>();
                    match ps.penances.iter_mut().rev().find(|p| {
                        (word.is_empty() || p.word == word) && p.state == PenanceState::Due
                    }) {
                        Some(p) => {
                            p.due_h = now;
                            json!({"ok": true})
                        }
                        None => json!({"ok": false, "why": "No penance due."}),
                    }
                }
                "at" => {
                    let a: Vec<f64> = args["at"]
                        .as_array()
                        .map(|a| a.iter().filter_map(Json::as_f64).collect())
                        .unwrap_or_default();
                    if a.len() == 3 {
                        let p = DVec3::new(a[0], a[1], a[2]);
                        let word = s("word");
                        set_penance_at(world, &word, p);
                        if let Some(mut ps) = world.get_resource_mut::<Purges>() {
                            for x in ps.purges.iter_mut().filter(|x| !x.state.ended()) {
                                x.at = Some([p.x, p.y, p.z]);
                            }
                        }
                    }
                    json!({"ok": a.len() == 3})
                }
                "" => json!({"ok": true}),
                other => return Err(format!("story.purge: no act \"{other}\"")),
            };
            let mut st = state(world);
            if let (Json::Object(o), Json::Object(extra)) = (&mut st, out) {
                o.extend(extra);
            }
            Ok(st)
        },
    );
}
