//! Witnesses who see wrong (Round 52, research §57): a crime the watch didn't see done, kept as
//! a case. NPC AI's witnesses (`engine_npc::law`) see a crime at first hand and raise the hue;
//! the law charges what they saw ([`crate::bounty`]). But people also half see things: a figure
//! at dusk across the square, and they name the one they expect.
//!
//! * **Accounts.** Each witness's account says what they saw, from where (how far off) and in
//!   what light, and whom they name. Wagenaar and Van der Schrier's "Rule of 15": a face is
//!   seen only within [`FACE_M`] and in [`FACE_LUX`] or more ([`Account::face_seen`]); else it
//!   was a figure, and a figure is named for whoever the witness bears a grudge against (the
//!   medieval writ *de odio et atia* asked whether an accusation was brought "of spite and
//!   hatred"). One afraid of the culprit tells the watch nothing (Kingdom Come's witness who
//!   runs off).
//! * **The named** is held in the region's lockup ([`crate::bounty::lockup`]) until the
//!   reeve's court, at noon at least [`COURT_AFTER_H`] hours on, and punished then, rightly or
//!   wrongly. No truth is told at the end, as Pentiment tells none: who was punished, and
//!   whether the player knew.
//! * **The player** can ask a witness where they stood and when (`<<case_asked>>`), shake an
//!   account that breaks the rule (case.yarn's `#doubt` check, +2 for each part of the rule it
//!   breaks; `<<case_doubt>>` withdraws it), find clues where they lie (walking near, or
//!   `<<case_find id>>`), take a culprit's confession (`<<case_confess>>`), tell the watch
//!   (`<<case_clear>>` when nobody stands by the naming any more or a clue clears them,
//!   `<<case_accuse who>>` with a clue or a confession), own up to their own crime
//!   (`<<case_own_up>>`: charged as the law charges, the named let go), or keep a culprit's
//!   secret (`<<case_keep>>`).
//!
//! Cases open two ways: a quest or a script opens one with `story.case {act: "open", ...}`
//! (accounts written in, each from a place at an hour: the distance and the light are worked
//! out, [`lux_at`]), or the player steals and none of NPC AI's witnesses sees it
//! ([`UNSEEN_S`]): those near enough to glimpse a figure ([`GLIMPSE_M`]) give accounts then, and
//! one with a grudge names someone. Grudges come from the places files (`"grudges": [{who,
//! against, why}]`) and `story.case {act: "grudge"}`.
//!
//! Facts: `case_<id>` (open, named, cleared, settled, punished, unsolved), `case_<id>_named`,
//! `case_<id>_wrong` (true when the one punished didn't do it), `case_<id>_kept` (the player
//! knew who did and kept it), `case_<id>_asked` (a witness asked), `case_<id>_doubted` (one
//! took their account back), `case_<id>_confessed` (who owned up to the player). Story words: `accused` and `released` (actor the named),
//! `punished` (actor the punished, item the crime). Saved under "cases".

use bevy_ecs::message::{MessageCursor, Messages};
use engine_core::prelude::*;
use engine_core::registry::{ApiRegistry, TypeRegistry, call_api};
use engine_world::StoryEvent;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::quest_world::{game_hours, player, pos_of};

/// Case talk: the witnesses', the kin's, the culprit's and the watch's.
pub const CASE_FILE: &str = "dialogue/shared/case";
/// The Rule of 15: a face is made out no further off than this (meters)...
pub const FACE_M: f64 = 15.0;
/// ...and in no less light than this (lux; a badly lit room is 30, a full moon 0.3).
pub const FACE_LUX: f64 = 15.0;
/// Those this near an unseen crime (meters) may have glimpsed a figure.
pub const GLIMPSE_M: f64 = 40.0;
/// NPC AI's witnesses get this long (seconds) to see a crime before it's one nobody saw.
pub const UNSEEN_S: f64 = 3.0;
/// The reeve sits at this hour, at least [`COURT_AFTER_H`] hours after the naming.
pub const COURT_HOUR: f64 = 12.0;
pub const COURT_AFTER_H: f64 = 6.0;
/// The latitude the light is worked out at (the weather's own climate's).
pub const LATITUDE_DEG: f64 = 35.0;
/// Notes kept.
pub const KEEP: usize = 24;
/// A clue is found this near its place (meters) unless it says.
pub const CLUE_M: f64 = 2.5;
/// The player owning up to a case's crime: charged as the watch charges a crime seen.
pub const PLAYER: &str = "player";
/// Who names one held by common fame ([`Case::fame`]).
pub const FAME: &str = "common fame";
/// Setting robbers on a traveller's road (Round 55, [`crate::road`]).
pub const ABETTING: &str = "abetting_robbery";

/// One witness's account.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Account {
    pub who: String,
    /// What they say they saw: "a slight figure in a pale shawl, running".
    pub saw: String,
    /// Whom they name ("" nobody).
    pub names: String,
    /// The place they saw it from ("" where they stood), and its name.
    pub from: String,
    pub from_name: String,
    /// How far off (meters) and the light on the culprit (lux).
    pub from_m: f64,
    pub lux: f64,
    /// The hour of the day they saw it at.
    pub hour: f64,
    /// Facing that way (a glimpse behind them is no glimpse).
    pub facing: bool,
    /// Why they'd name whom they name ("" no grudge).
    pub grudge: String,
    /// Afraid of the culprit: they haven't told the watch.
    pub afraid: bool,
    /// Told the watch.
    pub told: bool,
    /// Taken back: they couldn't swear to it.
    pub withdrawn: bool,
    /// The player asked them where they stood and when.
    pub asked: bool,
}

impl Account {
    /// Did they see a face (the Rule of 15 met), or only a figure?
    pub fn face_seen(&self) -> bool {
        self.facing && self.from_m <= FACE_M && self.lux >= FACE_LUX
    }

    /// The parts of the rule the account breaks (too far, too dark): 0 to 2.
    pub fn broken(&self) -> u32 {
        u32::from(self.from_m > FACE_M) + u32::from(self.lux < FACE_LUX)
    }

    /// Does it still name someone before the watch?
    pub fn stands(&self) -> bool {
        self.told && !self.withdrawn && !self.names.is_empty()
    }
}

/// Something left where it happened.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Clue {
    pub id: String,
    /// What it is, as the player notes it: "flour on the board by the cut cord".
    pub text: String,
    /// The place it lies at ("" found only by `<<case_find>>`), and how near it is noticed.
    pub at: String,
    pub near_m: f64,
    /// Whom it points at, and whom it clears ("" nobody).
    pub points: String,
    pub clears: String,
    pub found: bool,
    pub found_h: f64,
}

/// One who'd name another for a figure in the dark.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Grudge {
    pub who: String,
    pub against: String,
    pub why: String,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CaseState {
    /// Nobody named.
    #[default]
    Open,
    /// Someone named and held for the court.
    Named,
    /// The named let go, nobody else held.
    Cleared,
    /// The culprit owned up or was taken for it.
    Settled,
    /// The named punished at the court.
    Punished,
    /// The court sat with nobody named.
    Unsolved,
}

impl CaseState {
    pub fn word(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Named => "named",
            Self::Cleared => "cleared",
            Self::Settled => "settled",
            Self::Punished => "punished",
            Self::Unsolved => "unsolved",
        }
    }

    pub fn ended(self) -> bool {
        matches!(self, Self::Settled | Self::Punished | Self::Unsolved)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Case {
    pub id: String,
    pub title: String,
    /// The crime ("theft", "murder", ...) and what of ("a bolt of red cloth").
    pub crime: String,
    pub what: String,
    pub victim: String,
    pub place: String,
    pub place_name: String,
    pub region: String,
    /// When it was done (game hours).
    pub when_h: f64,
    /// Who did it, as the story knows ("" unknown; [`PLAYER`] the player).
    pub culprit: String,
    pub accounts: Vec<Account>,
    pub clues: Vec<Clue>,
    pub state: CaseState,
    /// Named and held now ("" nobody), by whose word, and until the court (game hours).
    pub named: String,
    pub named_by: String,
    pub held: bool,
    pub due_h: f64,
    /// Who confessed to the player ("" nobody), and whether the player keeps it.
    pub confessed: String,
    pub kept: bool,
    /// Everyone ever named, and let go, in order.
    pub let_go: Vec<String>,
    /// How it ended (words), when (game hours), and whether the one punished was innocent.
    pub outcome: String,
    pub ended_h: f64,
    pub wrong: bool,
    /// The player stole it and none of NPC AI's witnesses saw.
    pub live: bool,
    /// Named by common fame (Round 53, [`crate::rumour`]): the word going round that named
    /// them ("" a witness named them), whether enough of good report still say it, and
    /// whether the crime was ever done (a lie put about: whoever is punished, it is wrong).
    pub fame: String,
    pub fame_holds: bool,
    pub no_crime: bool,
    /// Put to purgation and failed of it (Round 54, [`crate::purge`]): held as if proved,
    /// whatever the talk does now.
    pub failed_purgation: bool,
}

impl Case {
    /// Who the standing accounts name most (ties: the first told).
    pub fn naming(&self) -> Option<(String, String)> {
        let mut best: Option<(String, usize, String)> = None;
        for a in self.accounts.iter().filter(|a| a.stands()) {
            let n = self
                .accounts
                .iter()
                .filter(|b| b.stands() && b.names == a.names)
                .count();
            if best.as_ref().is_none_or(|b| n > b.1) {
                best = Some((a.names.clone(), n, a.who.clone()));
            }
        }
        best.map(|b| (b.0, b.2))
    }

    /// Can the watch let the named go: nobody stands by the naming now, or a found clue clears
    /// them, or the culprit confessed?
    pub fn can_clear(&self) -> bool {
        if self.named.is_empty() {
            return false;
        }
        // On common fame: while enough of good report say it, only a clue or a confession.
        let stands = if self.fame.is_empty() {
            self.accounts
                .iter()
                .any(|a| a.stands() && a.names == self.named)
        } else {
            self.fame_holds || self.failed_purgation
        };
        !stands
            || self.clues.iter().any(|c| c.found && c.clears == self.named)
            || (!self.confessed.is_empty() && self.confessed != self.named)
    }

    /// Grounds to accuse `who` before the watch: a found clue points at them, or they confessed.
    pub fn grounds(&self, who: &str) -> bool {
        self.confessed == who || self.clues.iter().any(|c| c.found && c.points == who)
    }

    pub fn account_of(&self, who: &str) -> Option<&Account> {
        self.accounts.iter().find(|a| a.who == who)
    }
}

/// A crime of the player's waiting for NPC AI's witnesses.
#[derive(Clone, Debug)]
struct Pending {
    ev: StoryEvent,
    since: f64,
    at: DVec3,
    when_h: f64,
    lux: f64,
    glimpses: Vec<Account>,
}

/// The cases, as the story keeps them.
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct Cases {
    pub cases: Vec<Case>,
    /// Grudges given at run time (the places files' are added to these when asked).
    pub grudges: Vec<Grudge>,
    pub notes: Vec<String>,
    #[serde(skip)]
    pending: Vec<Pending>,
    #[serde(skip)]
    cursor: MessageCursor<StoryEvent>,
    #[serde(skip)]
    next_look: f64,
    #[serde(skip)]
    pub version: u64,
}

impl Cases {
    fn note(&mut self, s: String) {
        self.notes.insert(0, s);
        self.notes.truncate(KEEP);
        self.version += 1;
    }

    /// The newest case not ended.
    pub fn current(&self) -> Option<usize> {
        self.cases.iter().rposition(|c| !c.state.ended())
    }

    pub fn by_id(&self, id: &str) -> Option<usize> {
        self.cases.iter().rposition(|c| c.id == id)
    }
}

// ------------------------------------------------------------------------------- the light

/// The sun's height (degrees) at `hour` of day `doy` of the year, at [`LATITUDE_DEG`].
pub fn sun_elevation(hour: f64, doy: f64) -> f64 {
    let decl = (-23.44f64).to_radians() * (std::f64::consts::TAU / 365.0 * (doy + 10.0)).cos();
    let lat = LATITUDE_DEG.to_radians();
    let h = (15.0 * (hour - 12.0)).to_radians();
    (lat.sin() * decl.sin() + lat.cos() * decl.cos() * h.cos())
        .clamp(-1.0, 1.0)
        .asin()
        .to_degrees()
}

/// Light on open ground under a clear sky with the sun `elevation` degrees up (lux): the sun at
/// the horizon about 700, the end of civil twilight (-6) about 3, night with no moon well under
/// a hundredth.
pub fn sky_lux(elevation: f64) -> f64 {
    const AT: [(f64, f64); 9] = [
        (-18.0, 0.001),
        (-12.0, 0.01),
        (-6.0, 3.0),
        (0.0, 700.0),
        (5.0, 4000.0),
        (10.0, 12000.0),
        (20.0, 30000.0),
        (40.0, 70000.0),
        (90.0, 110000.0),
    ];
    if elevation <= AT[0].0 {
        return AT[0].1;
    }
    for w in AT.windows(2) {
        let ((e0, l0), (e1, l1)) = (w[0], w[1]);
        if elevation <= e1 {
            let t = (elevation - e0) / (e1 - e0);
            return 10f64.powf(l0.log10() + t * (l1.log10() - l0.log10()));
        }
    }
    AT[8].1
}

/// The light out of doors at `hour` of day `doy`.
pub fn lux_at(hour: f64, doy: f64) -> f64 {
    sky_lux(sun_elevation(hour, doy))
}

fn day_of_year(world: &World) -> f64 {
    world
        .get_resource::<engine_world::GameClock>()
        .map_or(80.0, |c| c.day_of_year())
}

/// The light on `who` now: what the renderer measured on them, else the sun's.
fn light_on(world: &World, who: Entity, hour: f64) -> f64 {
    if let Some(l) = world.get::<engine_world::LightOnBody>(who) {
        return f64::from(l.lux);
    }
    if let Some(w) = world.get_resource::<engine_world::WeatherState>() {
        return sky_lux(
            f64::from(w.sun_direction.y)
                .clamp(-1.0, 1.0)
                .asin()
                .to_degrees(),
        );
    }
    lux_at(hour, day_of_year(world))
}

/// An hour of the day in words: "half past six in the evening".
pub fn hour_words(hour: f64) -> String {
    let m = ((hour.rem_euclid(24.0)) * 60.0).round() as i64 % (24 * 60);
    let (h, min) = (m / 60, m % 60);
    let q = ((min as f64) / 15.0).round() as i64;
    let (h, q) = if q == 4 { ((h + 1) % 24, 0) } else { (h, q) };
    let next = (h + 1) % 24;
    let name = |h: i64| {
        [
            "twelve", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
            "ten", "eleven",
        ][(h % 12) as usize]
    };
    let part = |h: i64| match h {
        0..=4 => "at night",
        5..=11 => "in the morning",
        12..=17 => "in the afternoon",
        18..=21 => "in the evening",
        _ => "at night",
    };
    match q {
        0 => format!("{} o'clock {}", name(h), part(h)),
        1 => format!("a quarter past {} {}", name(h), part(h)),
        2 => format!("half past {} {}", name(h), part(h)),
        _ => format!("a quarter to {} {}", name(next), part(next)),
    }
}

// ------------------------------------------------------------------------------ the people

pub(crate) fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map(|n| n.as_str().to_string())
        .unwrap_or_default()
}

pub(crate) fn set_fact(world: &mut World, name: &str, value: Json) {
    world
        .get_resource_or_insert_with(crate::story::StoryFacts::default)
        .set(name, value);
}

pub(crate) fn tell(world: &mut World, ev: StoryEvent) {
    if world.contains_resource::<Messages<StoryEvent>>() {
        world.write_message(ev);
    }
}

pub(crate) fn has_api(world: &World, name: &str) -> bool {
    world
        .get_resource::<ApiRegistry>()
        .is_some_and(|r| r.get(name).is_some())
}

pub(crate) fn real_now(world: &World) -> f64 {
    world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.elapsed_secs_f64())
}

fn resident(world: &World, e: Entity) -> Option<Json> {
    let get = world
        .get_resource::<TypeRegistry>()
        .and_then(|r| r.component("Resident").map(|c| c.get))?;
    get(world, e)
}

/// The townsfolk: named, with a talk or a day of their own (NPC AI's residents).
pub(crate) fn people(world: &mut World) -> Vec<(Entity, String)> {
    let all: Vec<(Entity, String)> = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .map(|(e, n)| (e, n.as_str().to_string()))
        .collect();
    let dead = world
        .get_resource::<crate::quest_world::StoryWorld>()
        .map(|w| w.dead.clone())
        .unwrap_or_default();
    all.into_iter()
        .filter(|(e, n)| {
            !dead.contains(n)
                && (world.get::<crate::quest_world::Talk>(*e).is_some()
                    || resident(world, *e).is_some())
        })
        .collect()
}

/// Their household (NPC AI's resident's home; "" none, or an inn, open to all).
pub(crate) fn home_of(world: &World, e: Entity) -> String {
    resident(world, e)
        .and_then(|r| r["home"].as_str().map(str::to_string))
        .filter(|h| !h.contains("inn"))
        .unwrap_or_default()
}

/// The grudges of `who`: the places files' and those given at run time.
pub(crate) fn grudges_of(world: &World, who: &str) -> Vec<Grudge> {
    let mut g: Vec<Grudge> = world
        .get_resource::<crate::quest_world::StoryWorld>()
        .map(|w| w.grudges.clone())
        .unwrap_or_default();
    if let Some(c) = world.get_resource::<Cases>() {
        g.extend(c.grudges.iter().cloned());
    }
    g.retain(|g| g.who == who);
    g
}

/// Whom a witness who saw only a figure names: the one they bear a grudge against who could
/// have been it (alive, not themselves; in a disguise, one who wears its like).
fn expected(world: &mut World, who: &str, guise: Option<&str>) -> Option<(String, String)> {
    let folk = people(world);
    let fits = |world: &World, name: &str| {
        let Some(&(e, _)) = folk.iter().find(|(_, n)| n == name) else {
            return false;
        };
        guise.is_none_or(|g| crate::disguise::wears_it(world, e, g))
    };
    grudges_of(world, who)
        .into_iter()
        .find(|g| g.against != who && fits(world, &g.against))
        .map(|g| (g.against, g.why))
}

pub(crate) fn place_name(world: &World, id: &str) -> String {
    world
        .get_resource::<crate::quest_world::StoryWorld>()
        .and_then(|w| w.place(id).map(|p| p.title()))
        .unwrap_or_else(|| id.to_string())
}

pub(crate) fn place_at(world: &mut World, id: &str) -> Option<DVec3> {
    let p = world
        .get_resource::<crate::quest_world::StoryWorld>()?
        .place(id)
        .cloned()?;
    crate::quest_world::place_center(world, &p)
}

/// A place given as its id, or as a point (a quest's stage puts positions in for `from` and
/// `at`): its id ("" when no place holds the point) and where it is.
pub(crate) fn place_or_point(world: &mut World, v: Option<&Json>) -> (String, Option<DVec3>) {
    match v {
        Some(Json::String(id)) if !id.is_empty() => (id.clone(), place_at(world, id)),
        Some(Json::Array(a)) => {
            let n: Vec<f64> = a.iter().filter_map(Json::as_f64).collect();
            if n.len() != 3 {
                return (String::new(), None);
            }
            let p = DVec3::new(n[0], n[1], n[2]);
            (place_holding(world, p), Some(p))
        }
        _ => (String::new(), None),
    }
}

/// The smallest place that holds `p` ("" none).
pub(crate) fn place_holding(world: &mut World, p: DVec3) -> String {
    let places = world
        .get_resource::<crate::quest_world::StoryWorld>()
        .map(|w| w.places.clone())
        .unwrap_or_default();
    let mut best: Option<(f64, String)> = None;
    for pl in &places {
        let Some(c) = crate::quest_world::place_center(world, pl) else {
            continue;
        };
        if pl.holds(c, p) && best.as_ref().is_none_or(|b| pl.radius_m() < b.0) {
            best = Some((pl.radius_m(), pl.id.clone()));
        }
    }
    best.map(|b| b.1).unwrap_or_default()
}

pub(crate) fn flat(a: DVec3, b: DVec3) -> f64 {
    DVec3::new(a.x - b.x, 0.0, a.z - b.z).length()
}

// --------------------------------------------------------------------------- the named held

/// `name` held for the court, on `by`'s word: in the region's lockup cell (NPC AI told to hold
/// them there), the court set.
fn hold(world: &mut World, i: usize, name: &str, by: &str) {
    let now = game_hours(world);
    let (region, crime, what) = {
        let c = &world.resource::<Cases>().cases[i];
        (c.region.clone(), c.crime.clone(), c.what.clone())
    };
    let due = court_after(now);
    let e = crate::story::named(world, name);
    let cell = crate::bounty::lockup(world, &region);
    if let (Some(e), Some(cell)) = (e, &cell) {
        crate::quest_world::put_feet(world, e, cell.feet);
        // NPC AI keeps them there: an errand to stand where they are put outranks their day
        // until it is taken off (the cell's door is too narrow to walk them in).
        if has_api(world, "npc.errand") {
            let _ = call_api(
                world,
                "npc.errand",
                json!({"who": e.to_bits(), "task": "go_to", "name": "case.held",
                       "at": [cell.feet.x, cell.feet.y, cell.feet.z]}),
            );
        }
    }
    if let Some(e) = e {
        let target = crate::story::named(world, by);
        tell(
            world,
            StoryEvent {
                kind: "accused".into(),
                actor: Some(e),
                target,
                item: crime.clone(),
                place: cell.as_ref().map(|c| c.id.clone()).unwrap_or_default(),
                amount: 0.0,
            },
        );
    }
    let id = {
        let mut cs = world.resource_mut::<Cases>();
        let c = &mut cs.cases[i];
        c.named = name.to_string();
        c.named_by = by.to_string();
        c.held = true;
        c.due_h = due;
        c.state = CaseState::Named;
        let id = c.id.clone();
        let at = cell
            .as_ref()
            .map(|c| format!(" in {}", c.title))
            .unwrap_or_default();
        let word = if by == name {
            "on their own word".to_string()
        } else if by == FAME {
            "by common fame".to_string()
        } else {
            format!("on {by}'s word")
        };
        cs.note(format!(
            "{name} named for the {} of {what} {word}, held{at} for the court at {}",
            crime_words(&crime),
            hour_words(due)
        ));
        id
    };
    set_fact(world, &format!("case_{id}"), json!("named"));
    set_fact(world, &format!("case_{id}_named"), json!(name));
}

/// NPC AI's errand that kept `e` in the cell taken off (before they are moved by hand).
fn let_out(world: &mut World, e: Entity) {
    if has_api(world, "npc.errand") {
        let _ = call_api(
            world,
            "npc.errand",
            json!({"who": e.to_bits(), "off": true}),
        );
    }
}

/// The next court: [`COURT_HOUR`] at least [`COURT_AFTER_H`] hours after `now` (game hours).
pub fn court_after(now: f64) -> f64 {
    let day = (now / 24.0).floor();
    let mut t = day * 24.0 + COURT_HOUR;
    while t < now + COURT_AFTER_H {
        t += 24.0;
    }
    t
}

/// The named let go (`why`): out of the cell, NPC AI's hold taken off.
fn release(world: &mut World, i: usize, why: &str) {
    let (name, region, id) = {
        let c = &world.resource::<Cases>().cases[i];
        (c.named.clone(), c.region.clone(), c.id.clone())
    };
    if name.is_empty() {
        return;
    }
    let e = crate::story::named(world, &name);
    if let Some(e) = e {
        let_out(world, e);
        // Out through the door, to where the watchman waits.
        if let Some(out) = crate::bounty::lockup(world, &region).and_then(|c| c.guard_room) {
            crate::quest_world::put_feet(world, e, out + DVec3::new(0.8, 0.0, 0.8));
        }
        tell(
            world,
            StoryEvent {
                kind: "released".into(),
                actor: Some(e),
                target: None,
                item: why.to_string(),
                place: String::new(),
                amount: 0.0,
            },
        );
    }
    let mut cs = world.resource_mut::<Cases>();
    let c = &mut cs.cases[i];
    c.let_go.push(name.clone());
    c.named.clear();
    c.named_by.clear();
    c.held = false;
    if c.state == CaseState::Named {
        c.state = CaseState::Cleared;
    }
    let state = c.state;
    cs.note(format!("{name} let go: {why}"));
    set_fact(world, &format!("case_{id}"), json!(state.word()));
    set_fact(world, &format!("case_{id}_named"), json!(""));
}

/// The court sits: the named punished (rightly or not), or nobody.
fn court(world: &mut World, i: usize) {
    let now = game_hours(world);
    let c = world.resource::<Cases>().cases[i].clone();
    let id = c.id.clone();
    // Named by common fame, and nobody of good report says it any more: the reeve has nothing.
    if c.held
        && !c.fame.is_empty()
        && !c.fame_holds
        && !c.failed_purgation
        && c.state != CaseState::Settled
    {
        release(world, i, "the reeve heard no good report of it");
        let mut cs = world.resource_mut::<Cases>();
        cs.cases[i].ended_h = now;
        cs.cases[i].outcome = format!("{} let go: no good report of it", c.named);
        return;
    }
    if c.held && !c.named.is_empty() {
        // Settled already (owned up, or taken on what was found): the court only passes sentence.
        let settled = c.state == CaseState::Settled;
        let wrong = c.no_crime || (!c.culprit.is_empty() && c.culprit != c.named);
        let how = punishment(&c.crime);
        if let Some(e) = crate::story::named(world, &c.named) {
            let_out(world, e);
            tell(
                world,
                StoryEvent {
                    kind: "punished".into(),
                    actor: Some(e),
                    target: None,
                    item: c.crime.clone(),
                    place: String::new(),
                    amount: 0.0,
                },
            );
        }
        {
            let mut cs = world.resource_mut::<Cases>();
            let x = &mut cs.cases[i];
            if !settled {
                x.state = CaseState::Punished;
            }
            x.held = false;
            x.wrong = wrong;
            x.ended_h = now;
            x.outcome = format!("{} {how} for the {}", c.named, crime_words(&c.crime));
            cs.note(format!(
                "the court: {} {how} for the {} of {}",
                c.named,
                crime_words(&c.crime),
                c.what
            ));
        }
        if !settled {
            set_fact(world, &format!("case_{id}"), json!("punished"));
        }
        set_fact(world, &format!("case_{id}_wrong"), json!(wrong));
    } else {
        let mut cs = world.resource_mut::<Cases>();
        let x = &mut cs.cases[i];
        x.state = CaseState::Unsolved;
        x.ended_h = now;
        x.outcome = format!("nobody answered for the {}", crime_words(&c.crime));
        cs.note(format!(
            "the court: nobody answers for the {} of {}",
            crime_words(&c.crime),
            c.what
        ));
        set_fact(world, &format!("case_{id}"), json!("unsolved"));
    }
}

/// A crime in words, for the case's lines ("the false sale of tin as copper").
pub fn crime_words(crime: &str) -> String {
    match crime {
        "false_wares" => "false sale".into(),
        // Selling a traveller's road to the robbers.
        "abetting_robbery" => "sale".into(),
        // Selling goods robbed off a road (Round 60).
        "receiving" => "sale of stolen goods".into(),
        c => c.replace('_', " "),
    }
}

/// What the reeve's court gives for a crime (STAND-IN: the RPG's law may say otherwise).
pub fn punishment(crime: &str) -> &'static str {
    match crime {
        "murder" => "hanged",
        "assault" => "flogged",
        "trespass" => "fined",
        // Selling false wares: the pillory, and the wares burnt before them (the London
        // custumals' punishment for false goods).
        "false_wares" => "put in the pillory, the wares burnt before them",
        // Setting robbers on a traveller: the stocks, and the loss made good out of their
        // goods (STAND-IN: an accessory before a felony could hang with the felons).
        "abetting_robbery" => "put in the stocks, the traveller's loss paid out of their goods",
        // Selling what was robbed (Round 60): the goods back to their owner, and the stocks
        // (STAND-IN: a receiver was an accessory after the felony).
        "receiving" => "put in the stocks, the goods given back to their owner",
        _ => "put in the stocks and fined the worth",
    }
}

// ------------------------------------------------------------------------- opening a case

/// An account written into `story.case {act: "open"}`: the distance from its place to the
/// crime's, the light from its hour, unless given.
fn account_of_json(world: &mut World, a: &Json, crime_at: Option<DVec3>, hour: f64) -> Account {
    let s = |k: &str| {
        a.get(k)
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let (from, at) = place_or_point(world, a.get("from"));
    let from_m = a
        .get("from_m")
        .and_then(Json::as_f64)
        .unwrap_or_else(|| match (at, crime_at) {
            (Some(a), Some(b)) => flat(a, b),
            _ => 0.0,
        });
    let hour = a.get("hour").and_then(Json::as_f64).unwrap_or(hour);
    let lux = a
        .get("lux")
        .and_then(Json::as_f64)
        .unwrap_or_else(|| lux_at(hour, day_of_year(world)));
    let afraid = a.get("afraid").and_then(Json::as_bool).unwrap_or(false);
    Account {
        who: s("who"),
        saw: s("saw"),
        names: s("names"),
        from_name: if from.is_empty() {
            String::new()
        } else {
            place_name(world, &from)
        },
        from,
        from_m: (from_m * 10.0).round() / 10.0,
        lux: (lux * 10.0).round() / 10.0,
        hour,
        facing: a.get("facing").and_then(Json::as_bool).unwrap_or(true),
        grudge: s("grudge"),
        afraid,
        told: a.get("told").and_then(Json::as_bool).unwrap_or(!afraid),
        withdrawn: false,
        asked: false,
    }
}

/// `story.case {act: "open", id, title, crime, what, victim, place, hour, culprit, accounts,
/// clues, grudges}`.
fn open(world: &mut World, args: &Json) -> Result<Json, String> {
    let s = |k: &str| {
        args.get(k)
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let id = s("id");
    if id.is_empty() {
        return Err("a case needs an id".into());
    }
    if let Some(i) = world
        .get_resource_or_insert_with(Cases::default)
        .by_id(&id)
        .filter(|&i| !world.resource::<Cases>().cases[i].state.ended())
    {
        return Ok(
            json!({"ok": true, "already": true, "case": world.resource::<Cases>().cases[i].id}),
        );
    }
    for g in args
        .get("grudges")
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
    {
        if let Ok(g) = serde_json::from_value::<Grudge>(g.clone()) {
            world.resource_mut::<Cases>().grudges.push(g);
        }
    }
    let now = game_hours(world);
    let place = s("place");
    let crime_at = (!place.is_empty())
        .then(|| place_at(world, &place))
        .flatten();
    let hour = args
        .get("hour")
        .and_then(Json::as_f64)
        .unwrap_or_else(|| (now - 1.0).rem_euclid(24.0));
    // When: the last time it was that hour.
    let mut when = (now / 24.0).floor() * 24.0 + hour;
    if when > now {
        when -= 24.0;
    }
    let region = {
        let r = s("region");
        if r.is_empty() {
            crate::bounty::region_of(world, &place, crime_at)
        } else {
            r
        }
    };
    let accounts: Vec<Account> = args
        .get("accounts")
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
        .map(|a| account_of_json(world, a, crime_at, hour))
        .collect();
    let clues: Vec<Clue> = args
        .get("clues")
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
        .map(|c| {
            // A point (from a quest's stage) becomes the place that holds it.
            let mut c = c.clone();
            if c.get("at").is_some_and(Json::is_array) {
                c["at"] = json!(place_or_point(world, c.get("at")).0);
            }
            c
        })
        .filter_map(|c| serde_json::from_value::<Clue>(c).ok())
        .map(|mut c| {
            if c.near_m <= 0.0 {
                c.near_m = CLUE_M;
            }
            c
        })
        .collect();
    let case = Case {
        id: id.clone(),
        title: s("title"),
        crime: if s("crime").is_empty() {
            "theft".into()
        } else {
            s("crime")
        },
        what: s("what"),
        victim: s("victim"),
        place_name: if place.is_empty() {
            String::new()
        } else {
            place_name(world, &place)
        },
        place,
        region,
        when_h: when,
        culprit: s("culprit"),
        accounts,
        clues,
        ..Default::default()
    };
    let i = {
        let mut cs = world.resource_mut::<Cases>();
        cs.cases.push(case);
        let i = cs.cases.len() - 1;
        let c = &cs.cases[i];
        let line = format!(
            "case {}: the {} of {} at {}, {}",
            c.id,
            crime_words(&c.crime),
            if c.what.is_empty() {
                "something"
            } else {
                &c.what
            },
            if c.place_name.is_empty() {
                "?"
            } else {
                &c.place_name
            },
            hour_words(hour)
        );
        cs.note(line);
        i
    };
    set_fact(world, &format!("case_{id}"), json!("open"));
    let named = world.resource::<Cases>().cases[i].naming();
    if let Some((name, by)) = named {
        hold(world, i, &name, &by);
    }
    Ok(json!({"ok": true, "case": id}))
}

// -------------------------------------------------------------------- the player's crimes

/// The player's crime, heard: NPC AI's witnesses get [`UNSEEN_S`] to see it; who might have
/// glimpsed a figure is noted now, where everyone stands.
fn heard_crime(world: &mut World, ev: &StoryEvent, me: Entity) {
    let Some(at) = pos_of(world, me) else {
        return;
    };
    let now_h = game_hours(world);
    let hour = now_h.rem_euclid(24.0);
    let lux = light_on(world, me, hour);
    let mut glimpses = Vec::new();
    for (e, name) in people(world) {
        if e == me {
            continue;
        }
        let Some(p) = pos_of(world, e) else {
            continue;
        };
        let d = flat(p, at);
        if d > GLIMPSE_M {
            continue;
        }
        let facing = world.get::<Transform>(e).is_none_or(|t| {
            let f = t.rotation * Vec3::NEG_Z;
            let to = (at - p).as_vec3();
            let to = Vec3::new(to.x, 0.0, to.z).normalize_or_zero();
            Vec3::new(f.x, 0.0, f.z).normalize_or_zero().dot(to) > 0.0 || d < 3.0
        });
        if !facing {
            continue;
        }
        let afraid = crate::standing::regard_of(world, e).is_some_and(|r| r.fears);
        glimpses.push(Account {
            who: name,
            from_m: (d * 10.0).round() / 10.0,
            lux: (lux * 10.0).round() / 10.0,
            hour,
            facing: true,
            afraid,
            told: !afraid,
            ..Default::default()
        });
    }
    if glimpses.is_empty() {
        return;
    }
    let since = real_now(world);
    world.resource_mut::<Cases>().pending.push(Pending {
        ev: ev.clone(),
        since,
        at,
        when_h: now_h,
        lux,
        glimpses,
    });
}

/// A crime of the player's that none of NPC AI's witnesses saw: a case, its accounts the
/// glimpses, and one with a grudge names someone.
fn open_unseen(world: &mut World, p: Pending) {
    let guise = world
        .get_resource::<crate::disguise::Guises>()
        .and_then(|g| g.on.as_ref().map(|o| o.what.clone()));
    let what =
        p.ev.item
            .strip_prefix("item.")
            .unwrap_or(&p.ev.item)
            .replace('_', " ");
    let victim = p.ev.target.map(|e| name_of(world, e)).unwrap_or_default();
    // Where: the event's place, else the smallest place that holds the spot, else the region.
    let place = if p.ev.place.is_empty() {
        Some(place_holding(world, p.at))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| crate::bounty::region_of(world, "", Some(p.at)))
    } else {
        p.ev.place.clone()
    };
    let region = crate::bounty::region_of(world, &p.ev.place, Some(p.at));
    let mut accounts = p.glimpses;
    for a in &mut accounts {
        let figure = match guise.as_deref() {
            Some(g) if !g.is_empty() => format!("someone in a {g}'s coat"),
            _ if a.lux < 1.0 => "a shape in the dark".to_string(),
            _ => "a figure, too far off to know".to_string(),
        };
        a.saw = figure;
        if !a.face_seen()
            && let Some((who, why)) = expected(world, &a.who, guise.as_deref())
        {
            a.names = who;
            a.grudge = why;
        }
    }
    let n = world.resource::<Cases>().cases.len() + 1;
    let case = Case {
        id: format!("unseen_{n}"),
        title: format!("The {} nobody saw", what),
        crime: "theft".into(),
        what,
        victim,
        place_name: place_name(world, &place),
        place,
        region,
        when_h: p.when_h,
        culprit: PLAYER.into(),
        accounts,
        live: true,
        ..Default::default()
    };
    let id = case.id.clone();
    let i = {
        let mut cs = world.resource_mut::<Cases>();
        cs.cases.push(case);
        let i = cs.cases.len() - 1;
        let (lux, n) = (p.lux, cs.cases[i].accounts.len());
        cs.note(format!(
            "case {id}: a theft none of the witnesses saw done ({} lux); {n} glimpsed a figure",
            (lux * 10.0).round() / 10.0
        ));
        i
    };
    set_fact(world, &format!("case_{id}"), json!("open"));
    let named = world.resource::<Cases>().cases[i].naming();
    if let Some((name, by)) = named {
        hold(world, i, &name, &by);
    }
}

// ---------------------------------------------------------------------------- each frame

pub fn step(world: &mut World) {
    let evs: Vec<StoryEvent> = {
        let mut cursor = world
            .get_resource_or_insert_with(Cases::default)
            .cursor
            .clone();
        let evs = match world.get_resource::<Messages<StoryEvent>>() {
            Some(m) => cursor.read(m).cloned().collect(),
            None => Vec::new(),
        };
        world.resource_mut::<Cases>().cursor = cursor;
        evs
    };
    let me = player(world);
    for ev in evs {
        if ev.actor != me || me.is_none() {
            continue;
        }
        match ev.kind.as_str() {
            "crime" => heard_crime(world, &ev, me.expect("checked")),
            // NPC AI's witness saw it done: the law has it, no case.
            "witnessed" | "hue" | "accost" => world.resource_mut::<Cases>().pending.clear(),
            _ => {}
        }
    }
    let now = real_now(world);
    let due: Vec<Pending> = {
        let mut cs = world.resource_mut::<Cases>();
        let (due, wait): (Vec<Pending>, Vec<Pending>) = std::mem::take(&mut cs.pending)
            .into_iter()
            .partition(|p| now - p.since >= UNSEEN_S);
        cs.pending = wait;
        due
    };
    for p in due {
        open_unseen(world, p);
    }
    // Clues found where they lie, and the court.
    if now < world.resource::<Cases>().next_look {
        return;
    }
    world.resource_mut::<Cases>().next_look = now + 0.25;
    let at = me.and_then(|m| pos_of(world, m));
    // Open cases, and settled ones whose culprit the watch still holds for the court.
    let open: Vec<usize> = {
        let cs = world.resource::<Cases>();
        (0..cs.cases.len())
            .filter(|&i| !cs.cases[i].state.ended() || cs.cases[i].held)
            // A lie put about, its named let go: nothing was done, no court for it.
            .filter(|&i| !(cs.cases[i].no_crime && !cs.cases[i].held))
            .collect()
    };
    let hours = game_hours(world);
    for i in open {
        let live = !world.resource::<Cases>().cases[i].state.ended();
        if let (Some(at), true) = (at, live) {
            let clues = world.resource::<Cases>().cases[i].clues.clone();
            for c in clues.iter().filter(|c| !c.found && !c.at.is_empty()) {
                if place_at(world, &c.at).is_some_and(|p| flat(p, at) <= c.near_m) {
                    found(world, i, &c.id);
                }
            }
        }
        let c = &world.resource::<Cases>().cases[i];
        let court_due = (c.held && c.due_h > 0.0 && hours >= c.due_h)
            || (!c.held && c.state != CaseState::Named && hours >= court_after(c.when_h) + 24.0);
        if court_due {
            court(world, i);
        }
    }
}

fn found(world: &mut World, i: usize, clue: &str) -> bool {
    let now = game_hours(world);
    let mut cs = world.resource_mut::<Cases>();
    let Some(c) = cs.cases[i].clues.iter_mut().find(|c| c.id == clue) else {
        return false;
    };
    if c.found {
        return false;
    }
    c.found = true;
    c.found_h = now;
    let text = c.text.clone();
    cs.note(format!("found: {text}"));
    true
}

// ------------------------------------------------------------------- what the player does

/// The case the speaker has a part in (their account, their kin held, theirs to confess, the
/// watch), else the newest open one.
fn case_for(world: &World, who: &str) -> Option<usize> {
    let cs = world.get_resource::<Cases>()?;
    cs.cases
        .iter()
        .rposition(|c| {
            !c.state.ended() && (c.account_of(who).is_some() || c.named == who || c.culprit == who)
        })
        .or_else(|| cs.current())
}

fn no_case() -> Json {
    json!({"ok": false, "why": "There's no case open."})
}

/// `<<case_asked>>`: the player asked the speaker where they stood and when.
fn asked(world: &mut World, who: &str) -> Json {
    let Some(i) = case_for(world, who) else {
        return no_case();
    };
    let mut cs = world.resource_mut::<Cases>();
    let Some(a) = cs.cases[i].accounts.iter_mut().find(|a| a.who == who) else {
        return json!({"ok": false, "why": format!("{who} saw nothing of it.")});
    };
    if a.asked {
        return json!({"ok": true});
    }
    a.asked = true;
    let (m, lux, hour, broken) = (a.from_m, a.lux, a.hour, a.broken());
    let id = cs.cases[i].id.clone();
    cs.note(format!(
        "{who} saw it from {m} m, {}, in {lux} lux: {}",
        hour_words(hour),
        match broken {
            0 => "near enough, and light enough, to know a face".to_string(),
            1 if m > FACE_M => "too far off to know a face".to_string(),
            1 => "too dark to know a face".to_string(),
            _ => "too far off and too dark to know a face".to_string(),
        }
    ));
    set_fact(world, &format!("case_{id}_asked"), json!(true));
    json!({"ok": true, "from_m": m, "lux": lux, "broken": broken})
}

/// `<<case_doubt>>`: the speaker takes back their account (the `#doubt` check passed).
fn doubt(world: &mut World, who: &str) -> Json {
    let Some(i) = case_for(world, who) else {
        return no_case();
    };
    let mut cs = world.resource_mut::<Cases>();
    let Some(a) = cs.cases[i].accounts.iter_mut().find(|a| a.who == who) else {
        return json!({"ok": false, "why": format!("{who} saw nothing of it.")});
    };
    if a.withdrawn {
        return json!({"ok": true});
    }
    a.withdrawn = true;
    let names = a.names.clone();
    let id = cs.cases[i].id.clone();
    cs.note(format!(
        "{who} won't swear it was {} any more",
        if names.is_empty() { "anyone" } else { &names }
    ));
    set_fact(world, &format!("case_{id}_doubted"), json!(true));
    json!({"ok": true})
}

/// `<<case_find clue>>`: the player finds a clue (searching, or told it).
fn find(world: &mut World, clue: &str) -> Json {
    let i = {
        let Some(cs) = world.get_resource::<Cases>() else {
            return no_case();
        };
        cs.cases
            .iter()
            .rposition(|c| !c.state.ended() && c.clues.iter().any(|x| x.id == clue))
    };
    let Some(i) = i else {
        return json!({"ok": false, "why": format!("There's no clue {clue:?} in an open case.")});
    };
    let new = found(world, i, clue);
    json!({"ok": true, "new": new})
}

/// `<<case_confess>>`: the speaker owns up to the player.
fn confess(world: &mut World, who: &str) -> Json {
    let Some(i) = case_for(world, who) else {
        return no_case();
    };
    let mut cs = world.resource_mut::<Cases>();
    let c = &mut cs.cases[i];
    c.confessed = who.to_string();
    let (crime, id) = (c.crime.clone(), c.id.clone());
    cs.note(format!("{who} owned up to the {crime}, to you"));
    set_fact(world, &format!("case_{id}_confessed"), json!(who));
    json!({"ok": true})
}

/// `<<case_keep>>`: the player keeps the culprit's secret.
fn keep(world: &mut World) -> Json {
    let Some(i) = world.get_resource::<Cases>().and_then(|c| c.current()) else {
        return no_case();
    };
    let id = {
        let mut cs = world.resource_mut::<Cases>();
        let c = &mut cs.cases[i];
        c.kept = true;
        let (id, who) = (c.id.clone(), c.confessed.clone());
        cs.note(format!("you keep {who}'s secret"));
        id
    };
    set_fact(world, &format!("case_{id}_kept"), json!(true));
    json!({"ok": true})
}

/// `<<case_clear>>` (to the watch): the named let go, when nobody stands by the naming now, a
/// clue clears them or someone else owned up.
fn clear(world: &mut World, guard: &str) -> Json {
    let Some(i) = world
        .get_resource::<Cases>()
        .and_then(|c| c.cases.iter().rposition(|c| !c.state.ended() && c.held))
    else {
        return json!({"ok": false, "why": "The watch holds nobody for it."});
    };
    let c = world.resource::<Cases>().cases[i].clone();
    if !c.can_clear() {
        let by = c
            .accounts
            .iter()
            .find(|a| a.stands() && a.names == c.named)
            .map(|a| a.who.clone())
            .unwrap_or_default();
        return json!({"ok": false, "why": format!("{by} still swears it was {}.", c.named)});
    }
    let why = if c.clues.iter().any(|x| x.found && x.clears == c.named) {
        "what was found clears them"
    } else if !c.confessed.is_empty() && c.confessed != c.named {
        "another owned up"
    } else {
        "nobody swears to it now"
    };
    let why = if guard.is_empty() {
        why.to_string()
    } else {
        format!("{why} ({guard})")
    };
    release(world, i, &why);
    json!({"ok": true})
}

/// `<<case_accuse who>>` (to the watch): `who` taken for it, on a clue or their confession.
fn accuse(world: &mut World, who: &str, guard: &str) -> Json {
    let Some(i) = world.get_resource::<Cases>().and_then(|c| c.current()) else {
        return no_case();
    };
    let c = world.resource::<Cases>().cases[i].clone();
    // Nobody named: the one who owned up to the player.
    let who = if who.is_empty() {
        c.confessed.as_str()
    } else {
        who
    };
    if who.is_empty() {
        return json!({"ok": false, "why": "Nobody has owned up to you."});
    }
    let who = &who.to_string();
    if !c.grounds(who) {
        return json!({"ok": false, "why": format!("Nothing you have points at {who}.")});
    }
    if c.held {
        release(world, i, &format!("{who} taken for it instead"));
    }
    // On the word of the watchman told, or their own.
    let by = if guard.is_empty() {
        who.as_str()
    } else {
        guard
    };
    hold(world, i, who, by);
    // Owned up, or caught out by what was found: settled now, as the watch takes them.
    let id = {
        let mut cs = world.resource_mut::<Cases>();
        let now_crime = cs.cases[i].crime.clone();
        let x = &mut cs.cases[i];
        x.state = CaseState::Settled;
        x.outcome = if x.confessed == *who {
            format!("{who} owned up to the {now_crime} and was taken")
        } else {
            format!("{who} taken for the {now_crime} on what was found")
        };
        let id = x.id.clone();
        cs.note(format!("{who} taken for it"));
        id
    };
    set_fact(world, &format!("case_{id}"), json!("settled"));
    json!({"ok": true})
}

/// `<<case_own_up>>` (to the watch): the player owns up to a crime of theirs someone else is
/// held for: charged as a crime seen, the named let go.
fn own_up(world: &mut World, guard: &str) -> Json {
    let Some(me) = player(world) else {
        return json!({"ok": false, "why": "There's no player."});
    };
    let Some(i) = world.get_resource::<Cases>().and_then(|c| {
        c.cases
            .iter()
            .rposition(|c| !c.state.ended() && c.culprit == PLAYER)
    }) else {
        return json!({"ok": false, "why": "It wasn't you."});
    };
    let (crime, place, id, held) = {
        let c = &world.resource::<Cases>().cases[i];
        (c.crime.clone(), c.place.clone(), c.id.clone(), c.held)
    };
    let g = crate::story::named(world, guard);
    crate::bounty::charge_crime(world, me, &crime, g, &place);
    if held {
        release(world, i, "the one who did it owned up");
    }
    {
        let mut cs = world.resource_mut::<Cases>();
        let x = &mut cs.cases[i];
        x.state = CaseState::Settled;
        x.outcome = format!("you owned up to the {crime}");
        cs.note(format!("you owned up to the {crime}"));
    }
    set_fact(world, &format!("case_{id}"), json!("settled"));
    json!({"ok": true})
}

// ------------------------------------------------------------------------ what is asked

/// The cases as the API and the editor's panel show them.
pub fn state(world: &World) -> Json {
    let Some(cs) = world.get_resource::<Cases>() else {
        return json!({"cases": [], "notes": []});
    };
    json!({"cases": cs.cases, "notes": cs.notes, "current": cs.current()})
}

/// `story_info("case", owner or name, what)`: what Yarn and conditions ask (module docs).
pub fn info(world: &mut World, what: &str, owner: Option<Entity>, text: &str) -> Json {
    let who = owner
        .map(|e| name_of(world, e))
        .unwrap_or_else(|| text.to_string());
    let held_home = |world: &mut World, c: &Case| -> bool {
        let (Some(o), Some(h)) = (owner, crate::story::named(world, &c.named)) else {
            return false;
        };
        let home = home_of(world, o);
        !home.is_empty() && home == home_of(world, h) && o != h
    };
    let Some(i) = case_for(world, &who) else {
        return match what {
            "open" | "held" | "what" | "victim" | "place" | "hour" | "named_by" => json!(""),
            "due" | "clues" => json!(0),
            _ => json!(false),
        };
    };
    let c = world.resource::<Cases>().cases[i].clone();
    let a = c.account_of(&who).cloned();
    match what {
        "open" => json!(c.id),
        "held" => json!(if c.held {
            c.named.clone()
        } else {
            String::new()
        }),
        "named_by" => json!(c.named_by),
        "what" => json!(c.what),
        "victim" => json!(c.victim),
        "place" => json!(c.place_name),
        "hour" => json!(hour_words(c.when_h)),
        "due" => json!(((c.due_h - game_hours(world)).max(0.0) * 10.0).round() / 10.0),
        "clues" => json!(c.clues.iter().filter(|x| x.found).count()),
        "can_clear" => json!(c.held && c.can_clear()),
        "confessed" => json!(c.confessed),
        "doubted" => json!(c.accounts.iter().any(|a| a.withdrawn)),
        "mine" => json!(c.culprit == PLAYER),
        "by_fame" => json!(!c.fame.is_empty()),
        // Of the speaker.
        "witness" => json!(a.as_ref().is_some_and(|a| a.told || a.afraid)),
        "names" => json!(a.as_ref().map(|a| a.names.clone()).unwrap_or_default()),
        "saw" => json!(a.as_ref().map(|a| a.saw.clone()).unwrap_or_default()),
        "from" => json!(a.as_ref().map(|a| a.from_name.clone()).unwrap_or_default()),
        "from_m" => json!(a.as_ref().map_or(0.0, |a| a.from_m)),
        "lux" => json!(a.as_ref().map_or(0.0, |a| a.lux)),
        "at_hour" => json!(a.as_ref().map(|a| hour_words(a.hour)).unwrap_or_default()),
        "broken" => json!(a.as_ref().map_or(0, Account::broken)),
        "face_seen" => json!(a.as_ref().is_some_and(Account::face_seen)),
        "grudge" => json!(a.as_ref().map(|a| a.grudge.clone()).unwrap_or_default()),
        "asked" => json!(a.as_ref().is_some_and(|a| a.asked)),
        "withdrawn" => json!(a.as_ref().is_some_and(|a| a.withdrawn)),
        "afraid" => json!(a.as_ref().is_some_and(|a| a.afraid && !a.told)),
        "kin_held" => json!(c.held && held_home(world, &c)),
        "is_held" => json!(c.held && c.named == who),
        "caught_out" => json!(
            c.confessed.is_empty()
                && c.culprit == who
                && c.clues.iter().any(|x| x.found && x.points == who)
        ),
        "owned_up" => json!(c.confessed == who),
        _ => Json::Null,
    }
}

/// What a word going round gives the reeve to hold someone on ([`crate::rumour`]).
pub(crate) struct FameCharge {
    pub word: String,
    pub title: String,
    pub named: String,
    pub crime: String,
    pub what: String,
    pub victim: String,
    pub place: String,
    pub region: String,
    pub when_h: f64,
    /// Who really did it ("" unknown), and whether it was ever done.
    pub culprit: String,
    pub no_crime: bool,
}

/// Common fame names someone (Round 53): the reeve has them held for the court, as on a
/// witness's word, until nobody of good report says it ([`Case::fame_holds`]). Nothing if a
/// case of that word already holds them.
pub(crate) fn open_by_fame(world: &mut World, f: FameCharge) {
    let id = format!("fame_{}", f.word);
    world.get_resource_or_insert_with(Cases::default);
    if let Some(i) = world.resource::<Cases>().by_id(&id) {
        let c = &world.resource::<Cases>().cases[i];
        if (c.held && c.named == f.named) || (c.state.ended() && !c.no_crime) {
            return;
        }
    }
    let place_name = place_name(world, &f.place);
    let case = Case {
        id: id.clone(),
        title: f.title,
        crime: f.crime,
        what: f.what,
        victim: f.victim,
        place: f.place,
        place_name,
        region: f.region,
        when_h: f.when_h,
        culprit: f.culprit,
        fame: f.word,
        fame_holds: true,
        no_crime: f.no_crime,
        ..Default::default()
    };
    let i = {
        let mut cs = world.resource_mut::<Cases>();
        match cs.by_id(&id) {
            Some(i) => {
                cs.cases[i] = case;
                i
            }
            None => {
                cs.cases.push(case);
                cs.cases.len() - 1
            }
        }
    };
    hold(world, i, &f.named, FAME);
}

/// What a robber's word gives the reeve (Round 55, [`crate::road`]): who set them on the
/// player's road, named by them.
pub(crate) struct ApproverCharge {
    /// The informer named, and the robber who named them.
    pub named: String,
    pub approver: String,
    /// The road sold (its waystation's name), where and when it was sold, the region.
    pub to_name: String,
    pub place: String,
    pub region: String,
    pub when_h: f64,
    /// Whose road it was.
    pub victim: String,
    /// The waystation the road led to.
    pub to: String,
}

/// A robber names who sold them the player's road (Round 55): the reeve holds the one named
/// for the court on it, as a medieval approver's appeal held his fellows. The informer did it,
/// so the court punishes rightly. The case's id.
pub(crate) fn open_by_approver(world: &mut World, a: ApproverCharge) -> String {
    world.get_resource_or_insert_with(Cases::default);
    let n = world
        .resource::<Cases>()
        .cases
        .iter()
        .filter(|c| c.id.starts_with("sold_"))
        .count();
    let id = format!("sold_{}_{}", a.to, n + 1);
    let place_name = place_name(world, &a.place);
    let case = Case {
        id: id.clone(),
        title: format!("The road to {} sold", a.to_name),
        crime: ABETTING.into(),
        what: format!("the road to {}", a.to_name),
        victim: a.victim,
        place: a.place,
        place_name,
        region: a.region,
        when_h: a.when_h,
        culprit: a.named.clone(),
        ..Default::default()
    };
    let i = {
        let mut cs = world.resource_mut::<Cases>();
        cs.cases.push(case);
        cs.cases.len() - 1
    };
    hold(world, i, &a.named, &a.approver);
    id
}

/// A charge laid before the reeve with someone to hold for it (Round 60): the toll book's
/// seller of stolen goods ([`crate::warrant`]), or whoever a witness saw at night. The reeve
/// holds the one named for the court, by the word of `by`.
pub(crate) struct Charge {
    /// The case's id prefix ("receiving", "seen"): the id is `<prefix>_<n>`.
    pub prefix: String,
    pub title: String,
    pub crime: String,
    pub what: String,
    pub victim: String,
    pub place: String,
    pub region: String,
    pub when_h: f64,
    /// Who is held, whether they did it (false: held wrongly), and on whose word.
    pub named: String,
    pub did_it: bool,
    pub by: String,
}

/// Opens a case on `c` and holds the one named: the case's id.
pub(crate) fn open_by_charge(world: &mut World, c: Charge) -> String {
    world.get_resource_or_insert_with(Cases::default);
    let n = world
        .resource::<Cases>()
        .cases
        .iter()
        .filter(|x| x.id.starts_with(&format!("{}_", c.prefix)))
        .count();
    let id = format!("{}_{}", c.prefix, n + 1);
    let place_name = place_name(world, &c.place);
    let case = Case {
        id: id.clone(),
        title: c.title,
        crime: c.crime,
        what: c.what,
        victim: c.victim,
        place: c.place,
        place_name,
        region: c.region,
        when_h: c.when_h,
        culprit: if c.did_it {
            c.named.clone()
        } else {
            String::new()
        },
        ..Default::default()
    };
    let i = {
        let mut cs = world.resource_mut::<Cases>();
        cs.cases.push(case);
        cs.cases.len() - 1
    };
    hold(world, i, &c.named, &c.by);
    id
}

/// Whether enough of good report still say what the case of `word` holds its named for.
pub(crate) fn fame_holds(world: &mut World, word: &str, holds: bool) {
    let Some(mut cs) = world.get_resource_mut::<Cases>() else {
        return;
    };
    let mut changed = false;
    for c in cs.cases.iter_mut().filter(|c| c.fame == word) {
        if c.fame_holds != holds {
            c.fame_holds = holds;
            changed = true;
        }
    }
    if changed {
        cs.version += 1;
    }
}

/// The reeve shown that the word going round came from spite (Round 53): the one held for it
/// let go, if no good report holds them now. Whether they were.
pub(crate) fn clear_by_fame(world: &mut World, word: &str) -> bool {
    let Some(i) = world
        .get_resource::<Cases>()
        .and_then(|cs| cs.cases.iter().rposition(|c| c.fame == word && c.held))
    else {
        return false;
    };
    if world.resource::<Cases>().cases[i].fame_holds {
        return false;
    }
    let now = game_hours(world);
    let named = world.resource::<Cases>().cases[i].named.clone();
    release(world, i, "it came from spite, not good report");
    let mut cs = world.resource_mut::<Cases>();
    if cs.cases[i].no_crime {
        cs.cases[i].ended_h = now;
        cs.cases[i].outcome = format!("{named} let go: the word came from spite");
    }
    true
}

/// The one held for a case by common fame purged themselves by oath (Round 54): let go, the
/// case cleared. Whether they were held.
pub(crate) fn clear_by_oath(world: &mut World, id: &str) -> bool {
    let Some(i) = world.get_resource::<Cases>().and_then(|cs| cs.by_id(id)) else {
        return false;
    };
    let c = world.resource::<Cases>().cases[i].clone();
    if !c.held {
        return false;
    }
    let now = game_hours(world);
    release(world, i, "purged by oath");
    let mut cs = world.resource_mut::<Cases>();
    cs.cases[i].fame_holds = false;
    cs.cases[i].ended_h = now;
    cs.cases[i].outcome = format!("{} let go: purged by oath", c.named);
    true
}

/// The one held is brought out of the cell to swear (Round 54): out by the guard room, sent to
/// `at` (NPC AI's errand), still held for the court.
pub(crate) fn to_oath(world: &mut World, id: &str, at: DVec3) {
    let Some(i) = world.get_resource::<Cases>().and_then(|cs| cs.by_id(id)) else {
        return;
    };
    let c = world.resource::<Cases>().cases[i].clone();
    if !c.held {
        return;
    }
    let Some(e) = crate::story::named(world, &c.named) else {
        return;
    };
    let_out(world, e);
    if let Some(out) = crate::bounty::lockup(world, &c.region).and_then(|c| c.guard_room) {
        crate::quest_world::put_feet(world, e, out + DVec3::new(0.8, 0.0, 0.8));
    }
    if has_api(world, "npc.errand") {
        let _ = call_api(
            world,
            "npc.errand",
            json!({"who": e.to_bits(), "task": "go_to", "name": "case.oath",
                   "at": [at.x, at.y, at.z]}),
        );
    }
}

/// Back in the cell after the oath failed (Round 54).
pub(crate) fn back_to_cell(world: &mut World, id: &str) {
    let Some(i) = world.get_resource::<Cases>().and_then(|cs| cs.by_id(id)) else {
        return;
    };
    let c = world.resource::<Cases>().cases[i].clone();
    if !c.held {
        return;
    }
    let Some(e) = crate::story::named(world, &c.named) else {
        return;
    };
    let_out(world, e);
    if let Some(cell) = crate::bounty::lockup(world, &c.region) {
        crate::quest_world::put_feet(world, e, cell.feet);
        if has_api(world, "npc.errand") {
            let _ = call_api(
                world,
                "npc.errand",
                json!({"who": e.to_bits(), "task": "go_to", "name": "case.held",
                       "at": [cell.feet.x, cell.feet.y, cell.feet.z]}),
            );
        }
    }
}

/// The one held failed of purgation (Round 54): the case holds them for the court whatever
/// the talk does now.
pub(crate) fn failed_purgation(world: &mut World, id: &str) {
    let Some(mut cs) = world.get_resource_mut::<Cases>() else {
        return;
    };
    let Some(i) = cs.by_id(id) else {
        return;
    };
    let named = cs.cases[i].named.clone();
    cs.cases[i].failed_purgation = true;
    cs.note(format!("{named} failed of purgation: held as if proved"));
}

/// After a load (or a skip past old messages): read only what comes next; a crime waiting on
/// witnesses is gone with the frame it was done in.
pub fn after_load(world: &mut World) {
    let story = world
        .get_resource::<Messages<StoryEvent>>()
        .map(Messages::get_cursor_current);
    let mut cs = world.get_resource_or_insert_with(Cases::default);
    if let Some(c) = story {
        cs.cursor = c;
    }
    cs.pending.clear();
    cs.next_look = 0.0;
    cs.version += 1;
}

pub fn register(app: &mut App) {
    app.init_resource::<Cases>();
    app.register_api(
        "story.case",
        "Cases: crimes the watch didn't see done, with witnesses' accounts that can name the \
         wrong person (the Rule of 15: a face is known within 15 m and in 15 lux; else a figure, \
         named for whoever the witness has a grudge against). {act: \"open\", id, title, crime, \
         what, victim, place, hour, culprit, accounts: [{who, saw, names, from (place) or \
         from_m, hour, lux, grudge, afraid}], clues: [{id, text, at, points, clears}], grudges: \
         [{who, against, why}]} opens one (the named is held for the court at noon); {act: \
         \"asked\" | \"doubt\" | \"confess\", who}, {act: \"find\", clue}, {act: \"clear\" | \
         \"own_up\", guard}, {act: \"accuse\", who, guard}, {act: \"keep\"}, {act: \"grudge\", \
         who, against, why}. Returns the cases and notes.",
        r#"{"act": "doubt", "who": "Agnes"}"#,
        |world, args| {
            let s = |k: &str| {
                args.get(k)
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            world.get_resource_or_insert_with(Cases::default);
            let out = match s("act").as_str() {
                "open" => open(world, &args)?,
                "asked" => asked(world, &s("who")),
                "doubt" => doubt(world, &s("who")),
                "confess" => confess(world, &s("who")),
                "find" => find(world, &s("clue")),
                "clear" => clear(world, &s("guard")),
                "accuse" => accuse(world, &s("who"), &s("guard")),
                "own_up" => own_up(world, &s("guard")),
                "keep" => keep(world),
                "grudge" => {
                    let g = Grudge {
                        who: s("who"),
                        against: s("against"),
                        why: s("why"),
                    };
                    world.resource_mut::<Cases>().grudges.push(g);
                    json!({"ok": true})
                }
                "court" => {
                    // Sit the court now (tests and the console).
                    match world.resource::<Cases>().current() {
                        Some(i) => {
                            court(world, i);
                            json!({"ok": true})
                        }
                        None => no_case(),
                    }
                }
                "" => json!({"ok": true}),
                other => {
                    return Err(format!(
                        "unknown act {other:?} (open, asked, doubt, confess, find, clear, \
                         accuse, own_up, keep, grudge, court)"
                    ));
                }
            };
            let mut st = state(world);
            if let (Json::Object(o), Json::Object(extra)) = (&mut st, out) {
                o.extend(extra);
            }
            Ok(st)
        },
    );
}
