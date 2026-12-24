//! Quests that test themselves, a console, and the story's state as one snapshot
//! (scripting-research.md §31).
//!
//! `story.play {quest}` walks every way through a quest in the running game: at each stage it
//! takes each exit in turn, making its condition true the way a player would (setting the
//! facts it tests, walking the player to what `near` wants, sending the events an objective
//! counts, finishing the quests it waits for), puts the story back between branches, and
//! reports each path to an end and the problems on the way: stages no path reaches, exits
//! that hold before anything happened, conditions it can't make true by itself, roles
//! nothing fits. Balyo et al. and ENDWEAVER plan over a model of the game; a quest's
//! conditions already are one.
//!
//! `story.console "setstage bounty hunt"` is Skyrim's console for quests and facts.

use std::collections::{BTreeMap, BTreeSet};

use bevy_ecs::prelude::*;
use engine_core::math::DVec3;
use engine_core::prelude::Transform;
use engine_core::registry::call_api;
use serde_json::{Value as Json, json};

use crate::quest_world::{
    PlaceDef, RoleFill, StoryEvent, StoryWorld, fill_pos, place_center, player, push_event,
};
use crate::story::{
    QuestBook, QuestDef, QuestRun, QuestState, StoryFacts, Tok, binding, handle_events, lex, named,
    set_stage_now, start_quest, tick,
};

// --------------------------------------------------------------------------- snapshot

/// The story's state: facts, quests (runs and clock), places visited and the dead.
pub fn save_state(world: &World) -> Json {
    let facts = world
        .get_resource::<StoryFacts>()
        .cloned()
        .unwrap_or_default();
    let book = world.get_resource::<QuestBook>();
    let runs = book.map(|b| b.runs.clone()).unwrap_or_default();
    let hours = book.map_or(0.0, |b| b.hours);
    let ahead = book.map_or(0.0, |b| b.ahead);
    let sw = world
        .get_resource::<StoryWorld>()
        .cloned()
        .unwrap_or_default();
    let law = world
        .get_resource::<crate::bounty::Law>()
        .cloned()
        .unwrap_or_default();
    let bouts = world
        .get_resource::<crate::bout::Bouts>()
        .cloned()
        .unwrap_or_default();
    let guises = world
        .get_resource::<crate::disguise::Guises>()
        .cloned()
        .unwrap_or_default();
    let cases = world
        .get_resource::<crate::case::Cases>()
        .cloned()
        .unwrap_or_default();
    let rumours = world
        .get_resource::<crate::rumour::Rumours>()
        .cloned()
        .unwrap_or_default();
    let purges = world
        .get_resource::<crate::purge::Purges>()
        .cloned()
        .unwrap_or_default();
    let road = world
        .get_resource::<crate::road::Road>()
        .cloned()
        .unwrap_or_default();
    let fair = world
        .get_resource::<crate::fair::Fair>()
        .cloned()
        .unwrap_or_default();
    let guild = world
        .get_resource::<crate::guild::Guild>()
        .cloned()
        .unwrap_or_default();
    let chase = world
        .get_resource::<crate::chase::Chase>()
        .cloned()
        .unwrap_or_default();
    let strangers = world
        .get_resource::<crate::stranger::Strangers>()
        .cloned()
        .unwrap_or_default();
    let warrant = world
        .get_resource::<crate::warrant::Warrant>()
        .cloned()
        .unwrap_or_default();
    let fish = world
        .get_resource::<crate::fish::Fish>()
        .cloned()
        .unwrap_or_default();
    let bones = world
        .get_resource::<crate::bones::Bones>()
        .cloned()
        .unwrap_or_default();
    let sick = world
        .get_resource::<crate::sick::Sick>()
        .cloned()
        .unwrap_or_default();
    let wounds = world
        .get_resource::<crate::wounds::Wounds>()
        .cloned()
        .unwrap_or_default();
    let arms = world
        .get_resource::<crate::arms::Arms>()
        .cloned()
        .unwrap_or_default();
    let offices = world
        .get_resource::<crate::offices::Offices>()
        .cloned()
        .unwrap_or_default();
    let curfew = world
        .get_resource::<crate::curfew::Curfew>()
        .cloned()
        .unwrap_or_default();
    let necromancer = world
        .get_resource::<crate::necromancer::Necromancer>()
        .cloned()
        .unwrap_or_default();
    let revenant = world
        .get_resource::<crate::revenant::Revenant>()
        .cloned()
        .unwrap_or_default();
    let constable = world
        .get_resource::<crate::constable::Constable>()
        .cloned()
        .unwrap_or_default();
    let shrine_ale = world
        .get_resource::<crate::shrine_ale::ShrineAle>()
        .cloned()
        .unwrap_or_default();
    let bounds = world
        .get_resource::<crate::bounds::Bounds>()
        .cloned()
        .unwrap_or_default();
    let harvest = world
        .get_resource::<crate::harvest::Harvest>()
        .cloned()
        .unwrap_or_default();
    let michaelmas = world
        .get_resource::<crate::michaelmas::Michaelmas>()
        .cloned()
        .unwrap_or_default();
    let martinmas = world
        .get_resource::<crate::martinmas::Martinmas>()
        .cloned()
        .unwrap_or_default();
    let christmas = world
        .get_resource::<crate::christmas::Christmas>()
        .cloned()
        .unwrap_or_default();
    let candlemas = world
        .get_resource::<crate::candlemas::Candlemas>()
        .cloned()
        .unwrap_or_default();
    let lady_day = world
        .get_resource::<crate::lady_day::LadyDay>()
        .cloned()
        .unwrap_or_default();
    json!({
        "facts": facts,
        "quests": { "runs": runs, "hours": hours, "ahead": ahead },
        "world": sw,
        "law": law,
        "bouts": bouts,
        "guises": guises,
        "cases": cases,
        "rumours": rumours,
        "purges": purges,
        "road": road,
        "fair": fair,
        "guild": guild,
        "chase": chase,
        "strangers": strangers,
        "warrant": warrant,
        "fish": fish,
        "bones": bones,
        "sick": sick,
        "wounds": wounds,
        "arms": arms,
        "offices": offices,
        "curfew": curfew,
        "necromancer": necromancer,
        "revenant": revenant,
        "constable": constable,
        "shrine_ale": shrine_ale,
        "bounds": bounds,
        "harvest": harvest,
        "michaelmas": michaelmas,
        "martinmas": martinmas,
        "christmas": christmas,
        "candlemas": candlemas,
        "lady_day": lady_day,
    })
}

/// The story's entry in a save game.
pub const SAVE_NAME: &str = "Story";

/// After a load, the conversations going on before it end (what they were saying is gone).
fn end_talks_on_load(
    mut loaded: MessageReader<engine_world::save::GameLoaded>,
    runs: Option<ResMut<crate::story::StoryRuns>>,
) {
    if !loaded.read().any(|l| l.result.is_ok()) {
        return;
    }
    if let Some(mut runs) = runs {
        let open: Vec<u64> = runs.runs.iter().filter(|r| !r.done).map(|r| r.id).collect();
        runs.stops.extend(open);
    }
}

/// Puts a [`save_state`] back.
pub fn load_state(world: &mut World, state: &Json) -> Result<(), String> {
    let facts: StoryFacts =
        serde_json::from_value(state["facts"].clone()).map_err(|e| format!("facts: {e}"))?;
    let runs: BTreeMap<String, QuestRun> = serde_json::from_value(state["quests"]["runs"].clone())
        .map_err(|e| format!("quests: {e}"))?;
    let hours = state["quests"]["hours"].as_f64().unwrap_or(0.0);
    let ahead = state["quests"]["ahead"].as_f64().unwrap_or(0.0);
    let sw: StoryWorld = serde_json::from_value(state["world"].clone()).unwrap_or_default();
    let law: crate::bounty::Law = serde_json::from_value(state["law"].clone()).unwrap_or_default();
    {
        // What the law keeps (its doings of the moment start afresh).
        let mut l = world.get_resource_or_insert_with(crate::bounty::Law::default);
        l.regions = law.regions;
        l.lifted = law.lifted;
        l.fences = law.fences;
        l.dead = law.dead;
        l.robbed = law.robbed;
        l.version += 1;
    }
    let bouts: crate::bout::Bouts =
        serde_json::from_value(state["bouts"].clone()).unwrap_or_default();
    {
        let mut b = world.get_resource_or_insert_with(crate::bout::Bouts::default);
        b.records = bouts.records;
        b.last = bouts.last;
        b.fouls = bouts.fouls;
    }
    crate::bout::after_load(world);
    let guises: crate::disguise::Guises =
        serde_json::from_value(state["guises"].clone()).unwrap_or_default();
    {
        // What is worn and every wearing (who saw through it starts afresh).
        let mut g = world.get_resource_or_insert_with(crate::disguise::Guises::default);
        g.on = guises.on;
        g.chances = guises.chances;
        g.charged = guises.charged;
        g.record = guises.record;
        g.notes = guises.notes;
    }
    crate::disguise::after_load(world);
    let cases: crate::case::Cases =
        serde_json::from_value(state["cases"].clone()).unwrap_or_default();
    {
        let mut c = world.get_resource_or_insert_with(crate::case::Cases::default);
        c.cases = cases.cases;
        c.grudges = cases.grudges;
        c.notes = cases.notes;
    }
    crate::case::after_load(world);
    let rumours: crate::rumour::Rumours =
        serde_json::from_value(state["rumours"].clone()).unwrap_or_default();
    {
        let mut r = world.get_resource_or_insert_with(crate::rumour::Rumours::default);
        r.rumours = rumours.rumours;
        r.homes = rumours.homes;
        r.notes = rumours.notes;
        r.told = rumours.told;
    }
    crate::rumour::after_load(world);
    let purges: crate::purge::Purges =
        serde_json::from_value(state["purges"].clone()).unwrap_or_default();
    {
        let mut p = world.get_resource_or_insert_with(crate::purge::Purges::default);
        p.purges = purges.purges;
        p.penances = purges.penances;
        p.notes = purges.notes;
        p.current = purges.current;
        p.saying_penance = purges.saying_penance;
        p.last_ask = purges.last_ask;
    }
    crate::purge::after_load(world);
    crate::companion::after_load(world);
    let road: crate::road::Road = serde_json::from_value(state["road"].clone()).unwrap_or_default();
    {
        let mut r = world.get_resource_or_insert_with(crate::road::Road::default);
        r.ways = road.ways;
        r.bookings = road.bookings;
        r.letters = road.letters;
        r.told = road.told;
        r.sold = road.sold;
        r.asked = road.asked;
        r.notes = road.notes;
    }
    crate::road::after_load(world);
    let fair: crate::fair::Fair = serde_json::from_value(state["fair"].clone()).unwrap_or_default();
    crate::fair::restore(world, fair);
    let guild: crate::guild::Guild =
        serde_json::from_value(state["guild"].clone()).unwrap_or_default();
    crate::guild::restore(world, guild);
    let chase: crate::chase::Chase =
        serde_json::from_value(state["chase"].clone()).unwrap_or_default();
    crate::chase::restore(world, chase);
    let strangers: crate::stranger::Strangers =
        serde_json::from_value(state["strangers"].clone()).unwrap_or_default();
    crate::stranger::restore(world, strangers);
    let warrant: crate::warrant::Warrant =
        serde_json::from_value(state["warrant"].clone()).unwrap_or_default();
    crate::warrant::restore(world, warrant);
    let fish: crate::fish::Fish = serde_json::from_value(state["fish"].clone()).unwrap_or_default();
    crate::fish::restore(world, fish);
    let bones: crate::bones::Bones =
        serde_json::from_value(state["bones"].clone()).unwrap_or_default();
    crate::bones::restore(world, bones);
    let sick: crate::sick::Sick = serde_json::from_value(state["sick"].clone()).unwrap_or_default();
    crate::sick::restore(world, sick);
    let wounds: crate::wounds::Wounds =
        serde_json::from_value(state["wounds"].clone()).unwrap_or_default();
    crate::wounds::restore(world, wounds);
    let arms: crate::arms::Arms = serde_json::from_value(state["arms"].clone()).unwrap_or_default();
    crate::arms::restore(world, arms);
    let offices: crate::offices::Offices =
        serde_json::from_value(state["offices"].clone()).unwrap_or_default();
    crate::offices::restore(world, offices);
    let curfew: crate::curfew::Curfew =
        serde_json::from_value(state["curfew"].clone()).unwrap_or_default();
    crate::curfew::restore(world, curfew);
    let necromancer: crate::necromancer::Necromancer =
        serde_json::from_value(state["necromancer"].clone()).unwrap_or_default();
    crate::necromancer::restore(world, necromancer);
    let revenant: crate::revenant::Revenant =
        serde_json::from_value(state["revenant"].clone()).unwrap_or_default();
    crate::revenant::restore(world, revenant);
    let constable: crate::constable::Constable =
        serde_json::from_value(state["constable"].clone()).unwrap_or_default();
    crate::constable::restore(world, constable);
    let shrine_ale: crate::shrine_ale::ShrineAle =
        serde_json::from_value(state["shrine_ale"].clone()).unwrap_or_default();
    crate::shrine_ale::restore(world, shrine_ale);
    let bounds: crate::bounds::Bounds =
        serde_json::from_value(state["bounds"].clone()).unwrap_or_default();
    crate::bounds::restore(world, bounds);
    let harvest: crate::harvest::Harvest =
        serde_json::from_value(state["harvest"].clone()).unwrap_or_default();
    crate::harvest::restore(world, harvest);
    let michaelmas: crate::michaelmas::Michaelmas =
        serde_json::from_value(state["michaelmas"].clone()).unwrap_or_default();
    crate::michaelmas::restore(world, michaelmas);
    let martinmas: crate::martinmas::Martinmas =
        serde_json::from_value(state["martinmas"].clone()).unwrap_or_default();
    crate::martinmas::restore(world, martinmas);
    let christmas: crate::christmas::Christmas =
        serde_json::from_value(state["christmas"].clone()).unwrap_or_default();
    crate::christmas::restore(world, christmas);
    let candlemas: crate::candlemas::Candlemas =
        serde_json::from_value(state["candlemas"].clone()).unwrap_or_default();
    crate::candlemas::restore(world, candlemas);
    let lady_day: crate::lady_day::LadyDay =
        serde_json::from_value(state["lady_day"].clone()).unwrap_or_default();
    crate::lady_day::restore(world, lady_day);
    let version = world.get_resource::<StoryFacts>().map_or(0, |f| f.version) + 1;
    world.insert_resource(StoryFacts { version, ..facts });
    {
        let mut book = world.get_resource_or_insert_with(QuestBook::default);
        book.runs = runs;
        book.hours = hours;
        book.ahead = ahead;
        book.events_out.clear();
        book.blocked.clear();
    }
    let mut w = world.get_resource_or_insert_with(StoryWorld::default);
    w.visited = sw.visited;
    w.inside = sw.inside;
    w.dead = sw.dead;
    w.happened = sw.happened;
    w.seed = sw.seed;
    w.standing = sw.standing;
    w.errands = sw.errands;
    w.leaving = sw.leaving;
    w.delayed = sw.delayed;
    w.watches = sw.watches;
    w.queue.clear();
    w.version += 1;
    // Who the quests brought in is there again (and no one they didn't), on their errands,
    // and those who were leaving walk on.
    crate::quest_do::restore_standing(world);
    crate::quest_errands::keep(world);
    crate::quest_sight::after_load(world);
    Ok(())
}

// ------------------------------------------------------------------------ expressions

/// A condition, read (the same language `compile_expr` turns into Luau).
#[derive(Clone, Debug, PartialEq)]
pub enum Ex {
    Num(f64),
    Str(String),
    Bool(bool),
    Nil,
    Var(String),
    Call(String, Vec<Ex>),
    Not(Box<Ex>),
    Neg(Box<Ex>),
    Bin(&'static str, Box<Ex>, Box<Ex>),
}

struct Parser {
    toks: Vec<Tok>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.at)
    }

    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.at).cloned();
        self.at += 1;
        t
    }

    fn expr(&mut self, min: u8) -> Result<Ex, String> {
        let mut left = self.unary()?;
        while let Some(Tok::Op(op)) = self.peek() {
            let op = *op;
            let Some(bp) = binding(op) else {
                break;
            };
            if bp < min {
                break;
            }
            self.at += 1;
            let right = self.expr(bp + 1)?;
            left = Ex::Bin(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Ex, String> {
        match self.peek() {
            Some(Tok::Op("not")) => {
                self.at += 1;
                Ok(Ex::Not(Box::new(self.expr(8)?)))
            }
            Some(Tok::Op("-")) => {
                self.at += 1;
                Ok(Ex::Neg(Box::new(self.expr(8)?)))
            }
            _ => self.primary(),
        }
    }

    fn primary(&mut self) -> Result<Ex, String> {
        match self.next() {
            Some(Tok::Num(n)) => Ok(Ex::Num(n)),
            Some(Tok::Str(s)) => Ok(Ex::Str(s)),
            Some(Tok::Var(v)) => Ok(Ex::Var(v)),
            Some(Tok::Ident(w)) => match w.as_str() {
                "true" => Ok(Ex::Bool(true)),
                "false" => Ok(Ex::Bool(false)),
                "null" | "nil" => Ok(Ex::Nil),
                _ if self.peek() == Some(&Tok::LParen) => {
                    self.at += 1;
                    let mut args = Vec::new();
                    if self.peek() == Some(&Tok::RParen) {
                        self.at += 1;
                    } else {
                        loop {
                            args.push(self.expr(0)?);
                            match self.next() {
                                Some(Tok::Comma) => continue,
                                Some(Tok::RParen) => break,
                                _ => return Err(format!("{w}( is missing its )")),
                            }
                        }
                    }
                    Ok(Ex::Call(w, args))
                }
                _ => Err(format!("'{w}' isn't a value")),
            },
            Some(Tok::LParen) => {
                let e = self.expr(0)?;
                match self.next() {
                    Some(Tok::RParen) => Ok(e),
                    _ => Err("a ( is missing its )".into()),
                }
            }
            _ => Err("the expression ends too soon".into()),
        }
    }
}

pub fn parse_expr(src: &str) -> Result<Ex, String> {
    let toks = lex(src)?;
    let mut p = Parser { toks, at: 0 };
    let e = p.expr(0)?;
    if p.at < p.toks.len() {
        return Err("more after the expression".into());
    }
    Ok(e)
}

/// Something the player (or the world) does to move a quest on.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// A fact set (as dialogue or a script would).
    Set(String, Json),
    /// The player walks to an entity, a place or a role ("@den").
    Walk(String),
    /// A node of a conversation left (so many times).
    Visit(String, u32),
    StartQuest(String),
    EndQuest(String, bool),
    SetStage(String, String),
    /// A story event, its fields maybe roles ("@pack").
    Fire(StoryEvent),
    /// Someone dies (by name, or so many of a pattern: "Bandit*").
    Kill(String, u32),
    /// Someone (not the player) is put in a place.
    Put(String, String),
    /// The story clock passes to the next time it is this hour.
    Hour(f64),
}

impl Act {
    pub fn describe(&self) -> String {
        match self {
            Act::Set(k, v) => format!("set ${k} = {v}"),
            Act::Walk(n) => format!("walk to {n}"),
            Act::Visit(t, n) => format!(
                "go through node {t}{}",
                if *n > 1 {
                    format!(" ×{n}")
                } else {
                    String::new()
                }
            ),
            Act::StartQuest(q) => format!("start quest {q}"),
            Act::EndQuest(q, f) => format!("{} quest {q}", if *f { "fail" } else { "complete" }),
            Act::SetStage(q, s) => format!("put quest {q} at stage {s}"),
            Act::Fire(e) => format!("event {}", e.describe()),
            Act::Kill(n, k) if *k > 1 => format!("{k} of {n} die"),
            Act::Kill(n, _) => format!("{n} dies"),
            Act::Put(n, p) => format!("{n} goes to {p}"),
            Act::Hour(h) => format!("wait until {h:.1} o'clock"),
        }
    }
}

fn lit(e: &Ex) -> Option<Json> {
    match e {
        Ex::Num(n) => Some(json!(n)),
        Ex::Str(s) => Some(json!(s)),
        Ex::Bool(b) => Some(json!(b)),
        Ex::Nil => Some(Json::Null),
        Ex::Neg(x) => match **x {
            Ex::Num(n) => Some(json!(-n)),
            _ => None,
        },
        _ => None,
    }
}

fn str_arg(args: &[Ex], i: usize) -> Option<String> {
    match args.get(i)? {
        Ex::Str(s) => Some(s.clone()),
        Ex::Call(f, a) if f == "role" => str_arg(a, 0).map(|r| format!("@{r}")),
        _ => None,
    }
}

/// A value not equal to `v` (to make `$x == v` false).
fn other_than(v: &Json) -> Json {
    match v {
        Json::Bool(b) => json!(!b),
        Json::Number(n) => json!(n.as_f64().unwrap_or(0.0) + 1.0),
        Json::String(s) => json!(format!("{s}_not")),
        _ => json!(true),
    }
}

const MAX_WAYS: usize = 8;

/// The ways (each a list of acts) to make `e` come out `want`; Err says what can't be made
/// true by the planner alone.
pub fn ways(e: &Ex, want: bool) -> Result<Vec<Vec<Act>>, String> {
    let one = |a: Act| Ok(vec![vec![a]]);
    let nothing = || Ok(vec![vec![]]);
    match e {
        Ex::Bool(b) => {
            if *b == want {
                nothing()
            } else {
                Err(format!("{b} can't be made {want}"))
            }
        }
        Ex::Not(x) => ways(x, !want),
        Ex::Var(v) => one(Act::Set(v.clone(), json!(want))),
        Ex::Bin(op, a, b) if *op == "and" || *op == "or" => {
            let both = (*op == "and") == want;
            let wa = ways(a, want);
            let wb = ways(b, want);
            if both {
                // Every side: each way of a with each way of b.
                let (wa, wb) = (wa?, wb?);
                let mut out = Vec::new();
                for x in &wa {
                    for y in &wb {
                        let mut v = x.clone();
                        v.extend(y.iter().cloned());
                        out.push(v);
                        if out.len() >= MAX_WAYS {
                            return Ok(out);
                        }
                    }
                }
                Ok(out)
            } else {
                // Either side.
                let mut out = Vec::new();
                let mut err = None;
                for w in [wa, wb] {
                    match w {
                        Ok(v) => out.extend(v),
                        Err(e) => err = Some(e),
                    }
                }
                if out.is_empty() {
                    Err(err.unwrap_or_default())
                } else {
                    out.truncate(MAX_WAYS);
                    Ok(out)
                }
            }
        }
        Ex::Bin(op, a, b) => compare(op, a, b, want),
        Ex::Call(f, args) => call_ways(f, args, want),
        _ => Err(format!("{e:?} isn't a condition")),
    }
}

fn compare(op: &str, a: &Ex, b: &Ex, want: bool) -> Result<Vec<Vec<Act>>, String> {
    // Put the side to change on the left.
    let (op, var, value) = match (a, b) {
        (x, y) if lit(y).is_some() && !matches!(x, Ex::Bin(..)) => {
            (op.to_string(), x, lit(y).unwrap_or_default())
        }
        (x, y) if lit(x).is_some() => (
            match op {
                "<" => ">",
                ">" => "<",
                "<=" => ">=",
                ">=" => "<=",
                o => o,
            }
            .to_string(),
            y,
            lit(x).unwrap_or_default(),
        ),
        _ => return Err("a comparison of two things that both change".into()),
    };
    // `!=` is `==` the other way, and a false `<` a true `>=`.
    let (op, want) = match (op.as_str(), want) {
        ("!=", w) => ("==", !w),
        ("<", false) => (">=", true),
        (">", false) => ("<=", true),
        ("<=", false) => (">", true),
        (">=", false) => ("<", true),
        (o, w) => (o, w),
    };
    let n = value.as_f64().unwrap_or(0.0);
    let target = match (op, want) {
        ("==", true) => value.clone(),
        ("==", false) => other_than(&value),
        (">=", _) => json!(n),
        (">", _) => json!(n + 1.0),
        ("<=", _) => json!(n),
        ("<", _) => json!(n - 1.0),
        _ => return Err(format!("can't use {op} here")),
    };
    match var {
        Ex::Var(v) => Ok(vec![vec![Act::Set(v.clone(), target)]]),
        Ex::Call(f, args) => match f.as_str() {
            "visited_count" => {
                let t = str_arg(args, 0).ok_or("visited_count of what")?;
                Ok(vec![vec![Act::Visit(
                    t,
                    target.as_f64().unwrap_or(1.0).max(0.0) as u32,
                )]])
            }
            "quest_stage" => {
                let q = str_arg(args, 0).ok_or("quest_stage of what")?;
                let s = target.as_str().ok_or("a stage's name")?.to_string();
                Ok(vec![vec![Act::SetStage(q, s)]])
            }
            "count_dead" => {
                let t = str_arg(args, 0).ok_or("count_dead of what")?;
                Ok(vec![vec![Act::Kill(
                    t,
                    target.as_f64().unwrap_or(1.0).max(0.0) as u32,
                )]])
            }
            "hour" => Ok(vec![vec![Act::Hour(
                target.as_f64().unwrap_or(0.0).rem_euclid(24.0),
            )]]),
            "quest_state" => {
                let q = str_arg(args, 0).ok_or("quest_state of what")?;
                match target.as_str() {
                    Some("active") => Ok(vec![vec![Act::StartQuest(q)]]),
                    Some("completed") => Ok(vec![vec![Act::EndQuest(q, false)]]),
                    Some("failed") => Ok(vec![vec![Act::EndQuest(q, true)]]),
                    _ => Err(format!("quest_state({q}) can't be made that")),
                }
            }
            other => Err(format!("{other}() can't be changed by the planner")),
        },
        _ => Err("a comparison it can't change".into()),
    }
}

fn call_ways(f: &str, args: &[Ex], want: bool) -> Result<Vec<Vec<Act>>, String> {
    let nothing = || Ok(vec![vec![]]);
    if !want {
        // Most of these are false until something happens: assume they are.
        return match f {
            "near" | "visited" | "quest_done" | "quest_active" | "quest_reached"
            | "visited_place" | "inside" | "passed" | "dead" | "at_place" | "happened" => nothing(),
            "alive" => Ok(vec![vec![Act::Kill(
                str_arg(args, 0).ok_or("alive() needs a name the planner can read")?,
                1,
            )]]),
            _ => Err(format!("{f}() can't be made false by the planner")),
        };
    }
    let a0 = || str_arg(args, 0).ok_or_else(|| format!("{f}() needs a name the planner can read"));
    match f {
        "near" => Ok(vec![vec![Act::Walk(a0()?)]]),
        "visited" => Ok(vec![vec![Act::Visit(a0()?, 1)]]),
        "visited_place" | "inside" => Ok(vec![vec![Act::Walk(a0()?)]]),
        "quest_done" => Ok(vec![vec![Act::EndQuest(a0()?, false)]]),
        "quest_active" => Ok(vec![vec![Act::StartQuest(a0()?)]]),
        "quest_reached" => {
            let s = str_arg(args, 1).ok_or("quest_reached(quest, stage)")?;
            Ok(vec![vec![Act::SetStage(a0()?, s)]])
        }
        "dead" => Ok(vec![vec![Act::Kill(a0()?, 1)]]),
        // `happened("surrender", "Old Sorrel")`: the event, with them as its actor.
        "happened" => {
            let who = str_arg(args, 1).ok_or("happened(kind, who)")?;
            let mut ev = StoryEvent::new(&a0()?);
            ev.actor = who.trim_end_matches('*').to_string();
            Ok(vec![vec![Act::Fire(ev)]])
        }
        // Assumed: who a quest names is about until they die.
        "alive" => nothing(),
        "at_place" => {
            let p = str_arg(args, 1).ok_or("at_place(name, place)")?;
            let who = a0()?;
            if who.eq_ignore_ascii_case("player") {
                Ok(vec![vec![Act::Walk(p)]])
            } else {
                Ok(vec![vec![Act::Put(who, p)]])
            }
        }
        _ => Err(format!("{f}() can't be made true by the planner")),
    }
}

/// The fields of an event that would make `when` hold (`event("target") == role("pack")`).
fn event_fields(when: &Ex, ev: &mut StoryEvent) -> Result<(), String> {
    match when {
        Ex::Bin("and", a, b) => {
            event_fields(a, ev)?;
            event_fields(b, ev)
        }
        Ex::Bin("or", a, _) => event_fields(a, ev),
        Ex::Bin("==", a, b) => {
            let (field, value) = match (&**a, &**b) {
                (Ex::Call(f, x), v) | (v, Ex::Call(f, x)) if f == "event" => (str_arg(x, 0), v),
                _ => return Err("an event condition other than event(\"field\") == ...".into()),
            };
            let field = field.unwrap_or_else(|| "kind".into());
            let text = match value {
                Ex::Call(f, x) if f == "role" => format!("@{}", str_arg(x, 0).unwrap_or_default()),
                v => match lit(v) {
                    Some(Json::String(s)) => s,
                    Some(j) => j.to_string(),
                    None => {
                        return Err("an event field compared with something it can't read".into());
                    }
                },
            };
            match field.as_str() {
                "actor" => ev.actor = text,
                "target" => ev.target = text,
                "place" => ev.place = text,
                "item" => ev.item = text,
                "kind" => {}
                other => {
                    let mut d = ev.data.as_object().cloned().unwrap_or_default();
                    d.insert(other.to_string(), json!(text));
                    ev.data = Json::Object(d);
                }
            }
            Ok(())
        }
        _ => Err("an event condition the planner can't read".into()),
    }
}

// ------------------------------------------------------------------------------ acting

pub(crate) fn resolve(world: &World, quest: &str, name: &str) -> Option<RoleFill> {
    let r = name.strip_prefix('@')?;
    world
        .get_resource::<QuestBook>()?
        .runs
        .get(quest)?
        .roles
        .get(r)
        .cloned()
}

/// Sets the player's position as it was (`to` is a position read from their Transform: the
/// planner and sweeps putting them back).
pub(crate) fn teleport_player(world: &mut World, to: DVec3) -> bool {
    let Some(p) = player(world) else {
        return false;
    };
    match world.get_mut::<Transform>(p) {
        Some(mut t) => {
            t.translation = to;
            true
        }
        None => false,
    }
}

/// Puts the player with their feet at `feet` (a place, beside someone's feet).
pub(crate) fn put_player(world: &mut World, feet: DVec3) -> bool {
    match player(world) {
        Some(p) => crate::quest_world::put_feet(world, p, feet),
        None => false,
    }
}

/// Where a name the planner walks to is: a role, an entity, a place (where feet go: someone's
/// feet, a place's spot on its floor).
pub(crate) fn where_is(world: &mut World, quest: &str, name: &str) -> Option<DVec3> {
    if let Some(f) = resolve(world, quest, name) {
        if f.kind == "entity"
            && let Some(e) = named(world, &f.name)
        {
            return crate::quest_world::feet_of(world, e);
        }
        return fill_pos(world, &f);
    }
    if let Some(e) = named(world, name) {
        return crate::quest_world::feet_of(world, e);
    }
    match world.get_resource::<StoryWorld>()?.place(name).cloned() {
        Some(p) => place_center(world, &p),
        None => crate::quest_do::room_center(world, name),
    }
}

/// Does `act` in the world. Err when it can't (nobody to walk to).
pub(crate) fn act(world: &mut World, quest: &str, a: &Act) -> Result<(), String> {
    match a {
        Act::Set(k, v) => {
            world
                .get_resource_or_insert_with(StoryFacts::default)
                .set(k, v.clone());
        }
        Act::Walk(n) => {
            let at =
                where_is(world, quest, n).ok_or_else(|| format!("there is no {n} to walk to"))?;
            if !put_player(world, at + DVec3::new(0.4, 0.0, 0.0)) {
                return Err("there is no player (an Interactor) to walk".into());
            }
        }
        Act::Visit(t, n) => {
            let mut f = world.get_resource_or_insert_with(StoryFacts::default);
            let c = f.visits.entry(t.clone()).or_default();
            *c = (*c).max(*n);
            f.version += 1;
        }
        Act::StartQuest(q) => start_quest(world, q, None)?,
        Act::EndQuest(q, failed) => {
            if world.resource::<QuestBook>().state(q) == QuestState::Inactive {
                start_quest(world, q, None)?;
            }
            let mut facts = world.remove_resource::<StoryFacts>().unwrap_or_default();
            world
                .resource_mut::<QuestBook>()
                .finish(&mut facts, q, *failed);
            world.insert_resource(facts);
        }
        Act::SetStage(q, s) => set_stage_now(world, q, s)?,
        Act::Kill(pattern, n) => {
            let pattern = resolve(world, quest, pattern).map_or(pattern.clone(), |r| r.name);
            let dead = world
                .get_resource::<StoryWorld>()
                .map(|w| w.dead.clone())
                .unwrap_or_default();
            let have = dead
                .iter()
                .filter(|d| crate::quest_world::glob(&pattern, d))
                .count() as u32;
            let mut names: Vec<String> = world
                .query::<&engine_core::prelude::Name>()
                .iter(world)
                .map(|n| n.as_str().to_string())
                .filter(|n| crate::quest_world::glob(&pattern, n) && !dead.contains(n))
                .collect();
            names.sort();
            names.dedup();
            let want = (*n).max(1).saturating_sub(have) as usize;
            if names.len() < want {
                if !pattern.contains('*') && want == 1 {
                    names.push(pattern.clone());
                } else {
                    return Err(format!(
                        "only {} of {pattern} to die, {want} wanted",
                        names.len()
                    ));
                }
            }
            for name in names.into_iter().take(want) {
                let mut ev = StoryEvent::new("kill");
                ev.target = name.clone();
                world
                    .get_resource_or_insert_with(StoryWorld::default)
                    .dead
                    .insert(name);
                push_event(world, ev);
            }
        }
        Act::Put(who, place) => {
            let who = resolve(world, quest, who).map_or(who.clone(), |r| r.name);
            let at = where_is(world, quest, place)
                .ok_or_else(|| format!("there is no {place} to put {who} in"))?;
            let e = named(world, &who).ok_or_else(|| format!("there is no {who}"))?;
            crate::quest_world::put_feet(world, e, at);
        }
        Act::Hour(h) => {
            let now = crate::quest_world::game_hours(world);
            let wait = (h - now.rem_euclid(24.0)).rem_euclid(24.0);
            crate::quest_world::wait_hours(world, wait.max(0.01));
        }
        Act::Fire(ev) => {
            let mut ev = ev.clone();
            for f in [&mut ev.actor, &mut ev.target, &mut ev.place, &mut ev.item] {
                if let Some(r) = resolve(world, quest, f) {
                    *f = r.name;
                }
            }
            push_event(world, ev);
        }
    }
    Ok(())
}

/// Lets the story catch up after acting: places, events, the quests' conditions (a few
/// rounds, as exits chain).
fn settle(world: &mut World) {
    for _ in 0..4 {
        crate::quest_world::scan_now(world);
        handle_events(world);
        tick(world, true);
        // Who the stages started bring in (the rest of their steps aren't done).
        crate::quest_do::run_actions(world, true);
        let out = world
            .get_resource_mut::<QuestBook>()
            .map(|mut b| std::mem::take(&mut b.events_out))
            .unwrap_or_default();
        if !out.is_empty() {
            for e in out {
                push_event(world, e);
            }
        }
    }
    // What the quests would have shown and played isn't, while the planner plays.
    if let Some(mut b) = world.get_resource_mut::<QuestBook>() {
        b.clear_mirror();
    }
}

// ----------------------------------------------------------------------------- playing

/// Where a quest is: its state, the stages it is in and went through.
pub(crate) fn where_now(world: &World, quest: &str) -> (QuestState, Vec<String>, Vec<String>) {
    let run = world
        .get_resource::<QuestBook>()
        .and_then(|b| b.runs.get(quest).cloned())
        .unwrap_or_default();
    let mut active = run.active.clone();
    active.sort();
    (run.state, active, run.passed)
}

/// One way the planner can move a quest on from where it is: an exit of a stage it is in.
pub(crate) struct Move {
    pub(crate) label: String,
    pub(crate) acts: Vec<Act>,
}

pub(crate) fn moves(world: &mut World, def: &QuestDef) -> (Vec<Move>, Vec<String>) {
    let (_, active, _) = where_now(world, &def.id);
    moves_at(world, def, &active)
}

/// The moves out of stages `active` (a quest not started yet: its start stage, for a live run
/// whose first move is the conversation that starts it).
pub(crate) fn moves_at(
    world: &mut World,
    def: &QuestDef,
    active: &[String],
) -> (Vec<Move>, Vec<String>) {
    let mut out = Vec::new();
    let mut problems = Vec::new();
    let stages = def.stage_list();
    let offsets = def.offsets();
    let run = world
        .resource::<QuestBook>()
        .runs
        .get(&def.id)
        .cloned()
        .unwrap_or_default();
    for name in active {
        let Some(k) = stages.iter().position(|s| &s.id == name) else {
            continue;
        };
        let st = &stages[k];
        // What doing the stage's objectives takes.
        let mut finish = Vec::new();
        let mut finish_err = None;
        for (j, o) in st.objectives.iter().enumerate() {
            let i = offsets[k] + j;
            if o.optional || run.done.get(i).copied().unwrap_or(false) {
                continue;
            }
            if let Some(m) = &o.on {
                let mut ev = StoryEvent::new(&m.event);
                if let Some(w) = &m.when {
                    match parse_expr(w).and_then(|e| event_fields(&e, &mut ev)) {
                        Ok(()) => {}
                        Err(e) => {
                            finish_err = Some(format!("objective \"{}\": {e}", o.text));
                            continue;
                        }
                    }
                }
                let left = o
                    .count
                    .max(1)
                    .saturating_sub(run.progress.get(i).copied().unwrap_or(0));
                for _ in 0..left.min(20) {
                    finish.push(Act::Fire(ev.clone()));
                }
            } else if let Some(c) = o.done_condition() {
                match parse_expr(&c).and_then(|e| ways(&e, true)) {
                    Ok(w) => finish.extend(w.into_iter().next().unwrap_or_default()),
                    Err(e) => finish_err = Some(format!("objective \"{}\": {e}", o.text)),
                }
            } else if let Some(p) = &o.progress {
                match parse_expr(p) {
                    Ok(Ex::Var(v)) => finish.push(Act::Set(v, json!(o.count.max(1)))),
                    _ => {
                        finish_err =
                            Some(format!("objective \"{}\": progress isn't one fact", o.text))
                    }
                }
            }
        }
        if st.next.is_empty() {
            out.push(Move {
                label: format!("{name}: do its objectives (the end)"),
                acts: finish.clone(),
            });
        }
        // Exits are tried in order, so taking one means the conditions of those before it
        // don't hold: what makes each false comes first (when it can be made false).
        let mut earlier_false: Vec<Act> = Vec::new();
        for (e, x) in st.next.iter().enumerate() {
            let to = x.to.join(" + ");
            let before = earlier_false.clone();
            if let Some(w) = &x.when
                && let Ok(mut no) = parse_expr(w).and_then(|ex| ways(&ex, false))
                && !no.is_empty()
            {
                earlier_false.extend(no.swap_remove(0));
            }
            match &x.when {
                Some(w) => match parse_expr(w).and_then(|e| ways(&e, true)) {
                    Ok(list) => {
                        for (n, acts) in list.into_iter().enumerate().take(2) {
                            let acts = before.iter().cloned().chain(acts).collect();
                            out.push(Move {
                                label: format!(
                                    "{name} ➡ {to}{}",
                                    if n > 0 { format!(" (way {})", n + 1) } else { String::new() }
                                ),
                                acts,
                            });
                        }
                    }
                    Err(err) => problems.push(format!(
                        "stage {name}, exit {} to {to}: \"{w}\": {err} (a hand-written step is needed)",
                        e + 1
                    )),
                },
                None => {
                    if let Some(err) = &finish_err {
                        problems.push(format!("stage {name}, exit to {to}: {err}"));
                    } else {
                        out.push(Move {
                            label: format!("{name} ➡ {to} (objectives done)"),
                            acts: before.iter().cloned().chain(finish.iter().cloned()).collect(),
                        });
                    }
                }
            }
        }
    }
    (out, problems)
}

/// What [`play`] found.
#[derive(Default, Debug)]
pub struct PlayReport {
    pub paths: Vec<Json>,
    pub reached: BTreeSet<String>,
    pub problems: Vec<String>,
    pub explored: usize,
}

/// The planner is playing ways through (its waits move only the story's clock).
#[derive(Resource)]
pub(crate) struct Planning;

/// Plays every way through quest `id` (up to `max_paths` ends) and puts the story back as it
/// was.
pub fn play(world: &mut World, id: &str, max_paths: usize) -> Result<Json, String> {
    let nested = world.contains_resource::<Planning>();
    world.insert_resource(Planning);
    let out = play_ways(world, id, max_paths);
    if !nested {
        world.remove_resource::<Planning>();
    }
    out
}

fn play_ways(world: &mut World, id: &str, max_paths: usize) -> Result<Json, String> {
    let root = crate::scripts_root(world);
    world
        .get_resource_or_insert_with(QuestBook::default)
        .reload(&root);
    let def = world
        .resource::<QuestBook>()
        .def(id)
        .cloned()
        .ok_or_else(|| format!("there is no quest '{id}'"))?;
    let before = save_state(world);
    // The story events list as it was (the planner's events aren't the player's).
    let log_before = world
        .get_resource::<StoryWorld>()
        .map(|w| (w.log.clone(), w.queue.clone()));
    let player_at = player(world).and_then(|p| world.get::<Transform>(p).map(|t| t.translation));
    let mut rep = PlayReport::default();
    if let Err(e) = start_afresh(world, &def, &mut rep.problems) {
        rep.problems.push(format!("it can't start: {e}"));
    } else {
        let (_, active, passed) = where_now(world, id);
        let start = def.start_stage();
        if !passed.is_empty() && !active.contains(&start) {
            let to = if active.is_empty() {
                passed
                    .iter()
                    .filter(|s| **s != start)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" ➡ ")
            } else {
                active.join(" + ")
            };
            rep.problems.push(format!(
                "stage {start} was left at once, before anything happened (to {to}): an exit's \
                 condition already holds (a fact never set reads as 0, \"\" or false)"
            ));
        }
        let mut steps: Vec<(String, String)> = Vec::new();
        explore(world, &def, &mut rep, &mut steps, 0, max_paths);
    }
    let all: Vec<String> = def.stage_list().iter().map(|s| s.id.clone()).collect();
    let unreached: Vec<&String> = all.iter().filter(|s| !rep.reached.contains(*s)).collect();
    for s in &unreached {
        rep.problems
            .push(format!("no path the planner took reaches stage {s}"));
    }
    load_state(world, &before)?;
    if let Some((log, queue)) = log_before
        && let Some(mut w) = world.get_resource_mut::<StoryWorld>()
    {
        w.log = log;
        w.queue = queue;
        w.version += 1;
    }
    if let Some(at) = player_at {
        teleport_player(world, at);
    }
    if let Some(mut b) = world.get_resource_mut::<QuestBook>() {
        b.clear_mirror();
    }
    let ends: BTreeMap<String, usize> = rep.paths.iter().fold(BTreeMap::new(), |mut m, p| {
        *m.entry(p["end"].as_str().unwrap_or("").to_string())
            .or_default() += 1;
        m
    });
    Ok(json!({
        "quest": id,
        "paths": rep.paths,
        "ends": ends,
        "reached": rep.reached,
        "unreached": unreached,
        "problems": rep.problems,
        "explored": rep.explored,
    }))
}

/// Starts quest `def` from the beginning, as the player would: inactive, then its `start_on`
/// event sent (when it has one and no `start_when`), else started; the story settled after.
fn start_afresh(
    world: &mut World,
    def: &QuestDef,
    problems: &mut Vec<String>,
) -> Result<(), String> {
    let id = def.id.as_str();
    {
        let mut b = world.resource_mut::<QuestBook>();
        b.runs.remove(id);
        b.blocked.remove(id);
    }
    let started = match &def.start_on {
        Some(m) if def.start_when.is_none() => {
            let mut ev = StoryEvent::new(&m.event);
            if let Some(w) = &m.when
                && let Err(e) = parse_expr(w).and_then(|e| event_fields(&e, &mut ev))
            {
                problems.push(format!("start_on: {e}"));
            }
            push_event(world, ev);
            settle(world);
            if world.resource::<QuestBook>().state(id) == QuestState::Inactive {
                start_quest(world, id, None)
            } else {
                Ok(())
            }
        }
        _ => start_quest(world, id, None),
    };
    if started.is_ok() {
        settle(world);
    }
    started
}

/// Brings quest `id` through the moves `labels` (as [`play`] names them) at once, from its
/// beginning, the way the planner plays them, and keeps what came of it: its stages, the facts,
/// who died, who stands where, the story's clock (story.film's earlier parts,
/// scripting-research.md §44). Err names the move that wasn't there to take; the story is then
/// left part way.
pub(crate) fn play_through(world: &mut World, id: &str, labels: &[String]) -> Result<(), String> {
    let nested = world.contains_resource::<Planning>();
    world.insert_resource(Planning);
    let out = through(world, id, labels);
    if !nested {
        world.remove_resource::<Planning>();
    }
    if let Some(mut b) = world.get_resource_mut::<QuestBook>() {
        b.clear_mirror();
    }
    out
}

fn through(world: &mut World, id: &str, labels: &[String]) -> Result<(), String> {
    let def = world
        .resource::<QuestBook>()
        .def(id)
        .cloned()
        .ok_or_else(|| format!("there is no quest '{id}'"))?;
    let mut problems = Vec::new();
    start_afresh(world, &def, &mut problems).map_err(|e| format!("{id} can't start: {e}"))?;
    for l in labels {
        let (list, _) = moves(world, &def);
        let Some(m) = list.into_iter().find(|m| &m.label == l) else {
            let (state, active, _) = where_now(world, id);
            let at = if active.is_empty() {
                format!("its end ({})", state.name())
            } else {
                active.join(" + ")
            };
            return Err(format!("{id}: there is no move \"{l}\" from {at}"));
        };
        for a in &m.acts {
            act(world, id, a).map_err(|e| format!("{id}: {l}: {e}"))?;
            settle(world);
        }
        settle(world);
    }
    Ok(())
}

/// A way through a quest as `play` returns it: the stages, how it ended, each step (what was
/// done) and the moves taken by label (what `story.live` follows).
fn path_json(stages: &[String], end: &str, steps: &[(String, String)]) -> Json {
    json!({
        "stages": stages,
        "end": end,
        "steps": steps.iter().map(|(_, d)| d).collect::<Vec<_>>(),
        "moves": steps.iter().map(|(l, _)| l).collect::<Vec<_>>(),
    })
}

fn explore(
    world: &mut World,
    def: &QuestDef,
    rep: &mut PlayReport,
    steps: &mut Vec<(String, String)>,
    depth: usize,
    max_paths: usize,
) {
    rep.explored += 1;
    let (state, active, passed) = where_now(world, &def.id);
    for s in active.iter().chain(&passed) {
        rep.reached.insert(s.clone());
    }
    let mut path: Vec<String> = passed.clone();
    path.extend(active.iter().cloned());
    if state != QuestState::Active || depth > 24 {
        let end = if depth > 24 { "too long" } else { state.name() };
        rep.paths.push(path_json(&path, end, steps));
        return;
    }
    let (list, problems) = moves(world, def);
    for p in problems {
        if !rep.problems.contains(&p) {
            rep.problems.push(p);
        }
    }
    if list.is_empty() {
        rep.paths.push(path_json(&path, "stuck", steps));
        return;
    }
    let here = save_state(world);
    let player_here = player(world).and_then(|p| world.get::<Transform>(p).map(|t| t.translation));
    // Who the quests brought in stands where they stood (a branch may move them).
    let placed: Vec<(Entity, DVec3)> = world
        .query_filtered::<(Entity, &Transform), With<crate::quest_do::QuestSpawned>>()
        .iter(world)
        .map(|(e, t)| (e, t.translation))
        .collect();
    for m in list {
        if rep.paths.len() >= max_paths {
            return;
        }
        let mut failed = None;
        for a in &m.acts {
            if let Err(e) = act(world, &def.id, a) {
                failed = Some(e);
                break;
            }
            settle(world);
        }
        settle(world);
        let now = where_now(world, &def.id);
        let moved = now.0 != state || now.1 != active || now.2 != passed;
        let n = steps.len();
        steps.push((
            m.label.clone(),
            format!(
                "{}: {}",
                m.label,
                if m.acts.is_empty() {
                    "nothing to do".to_string()
                } else {
                    m.acts
                        .iter()
                        .map(Act::describe)
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            ),
        ));
        match (failed, moved) {
            (Some(e), _) => {
                let p = format!("{}: {e}", m.label);
                if !rep.problems.contains(&p) {
                    rep.problems.push(p);
                }
            }
            (None, false) => {
                let p = format!("{}: the quest didn't move on after {}", m.label, steps[n].1);
                if !rep.problems.contains(&p) {
                    rep.problems.push(p);
                }
            }
            (None, true) => explore(world, def, rep, steps, depth + 1, max_paths),
        }
        steps.truncate(n);
        let _ = load_state(world, &here);
        if let Some(at) = player_here {
            teleport_player(world, at);
        }
        for (e, at) in &placed {
            if let Some(mut t) = world.get_mut::<Transform>(*e) {
                t.translation = *at;
            }
        }
    }
}

// ----------------------------------------------------------------------------- console

const HELP: &str = "Quests: sqo (running quests and their objectives), sqs <quest> (its stages), \
getstage <quest>, setstage <quest> <stage>, startquest <quest>, completequest <quest>, \
failquest <quest>, resetquest <quest>, setobjectivecompleted <quest> <n> [0|1], \
movetoqt <quest> (to its target), roles <quest>, play <quest> (every path), live <quest> \
[way] [speed] (play a way live, as a player would; live: how it goes; live stop), film \
<name> [speed] [from <part>] (play a film's quests live, filmed; from a later part, the parts \
before it brought through first; film: how it goes; film stop; film list), sweep \
<quest|all> [speed] [cover] (play every way of a quest live, or only the fewest that make every \
move; sweep: how it goes; sweep stop). Facts: set \
<fact> <value>, get <fact>, facts [prefix]. World: event <kind> [key=value...], wait <hours>, \
places, visit <place>, talk <entity>, events. Law: bounty (what is owed in each region), \
bounty [region] <chits> (set it), bounty pardon [region]. Talk: walk <file> [node] (every way through), \
lines [file] (the line table), taglines [file] (give lines ids), loose (loose ends). \
Language: lang [code|qps|written] (the language the game shows: a table's, the pseudo-language, \
or as written), strings [lang] [write] (how far a language's table is; write: as it should be \
now). Bugs: report <note> (a report with the game's save), reports, report load <id> [story], \
report replay <id> [times] (its failed move again: how often it fails), report auto [off].";

/// story.live's status, for the console.
fn live_text(s: &Json) -> String {
    let Some(quest) = s["quest"].as_str() else {
        return "not playing a quest live (live <quest> [way] [speed])".into();
    };
    let mut out = format!(
        "{quest}: {}, move {} of {}",
        if s["playing"] == json!(true) {
            "playing"
        } else {
            "stopped"
        },
        (s["next"].as_u64().unwrap_or(0) + 1).min(s["moves"].as_array().map_or(0, Vec::len) as u64),
        s["moves"].as_array().map_or(0, Vec::len)
    );
    if let Some(d) = s["doing"].as_str() {
        out += &format!(", doing: {d}");
    }
    if let Some(e) = s["ended"].as_str() {
        out += &format!(", ended: {e}");
    }
    if let Some(k) = s["failure"]["kind"].as_str() {
        out += &format!("\n  ✖ {k}: {}", s["failure"]["why"].as_str().unwrap_or(""));
    }
    let log = s["log"].as_array().cloned().unwrap_or_default();
    for l in log.iter().skip(log.len().saturating_sub(12)) {
        out += &format!(
            "\n  {} {}",
            l["kind"].as_str().unwrap_or(""),
            l["text"].as_str().unwrap_or("")
        );
    }
    out
}

fn value_of(s: &str) -> Json {
    match s {
        "true" => json!(true),
        "false" => json!(false),
        "null" | "nil" => Json::Null,
        _ => s
            .parse::<f64>()
            .map(|n| {
                if n.fract() == 0.0 {
                    json!(n as i64)
                } else {
                    json!(n)
                }
            })
            .unwrap_or_else(|_| json!(s.trim_matches('"'))),
    }
}

fn quest_lines(world: &World, id: &str) -> Result<String, String> {
    let book = world
        .get_resource::<QuestBook>()
        .ok_or("there are no quests")?;
    let def = book
        .def(id)
        .ok_or_else(|| format!("there is no quest '{id}'"))?;
    let run = book.runs.get(id).cloned().unwrap_or_default();
    let mut out = format!(
        "{} ({}): {}",
        def.id,
        crate::quest_world::fill_text(&def.title, &run.roles),
        run.state.name()
    );
    if run.times > 1 {
        out += &format!(", run {} times", run.times);
    }
    out.push('\n');
    let offsets = def.offsets();
    for (k, st) in def.stage_list().iter().enumerate() {
        let mark = if run.active.contains(&st.id) {
            "▶"
        } else if run.passed.contains(&st.id) {
            "✓"
        } else {
            " "
        };
        out += &format!("{mark} {}", st.id);
        if st.complete {
            out += " (completes)";
        }
        if st.fail {
            out += " (fails)";
        }
        for x in &st.next {
            out += &format!(
                "  ➡ {}{}",
                x.to.join("+"),
                x.when
                    .as_ref()
                    .map(|w| format!(" if {w}"))
                    .unwrap_or_default()
            );
        }
        out.push('\n');
        for (j, o) in st.objectives.iter().enumerate() {
            let i = offsets[k] + j;
            let done = run.done.get(i).copied().unwrap_or(false);
            out += &format!(
                "    {} {}{}\n",
                if done { "[x]" } else { "[ ]" },
                crate::quest_world::fill_text(&o.text, &run.roles),
                if o.count > 1 {
                    format!(
                        " ({}/{})",
                        run.progress.get(i).copied().unwrap_or(0),
                        o.count
                    )
                } else {
                    String::new()
                }
            );
        }
    }
    Ok(out.trim_end().to_string())
}

/// Runs one console line; returns what it prints.
pub fn console(world: &mut World, line: &str) -> Result<String, String> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let Some((cmd, args)) = words.split_first() else {
        return Ok(HELP.into());
    };
    let arg = |i: usize, what: &str| {
        args.get(i)
            .map(|s| s.to_string())
            .ok_or_else(|| format!("{cmd}: give the {what}"))
    };
    let root = crate::scripts_root(world);
    world
        .get_resource_or_insert_with(QuestBook::default)
        .reload(&root);
    let cmd = cmd.to_lowercase();
    let out = match cmd.as_str() {
        "help" | "?" => HELP.to_string(),
        "sqo" => {
            let book = world.resource::<QuestBook>();
            let mut out = String::new();
            for d in &book.defs {
                if book.state(&d.id) == QuestState::Active {
                    out += &quest_lines(world, &d.id)?;
                    out.push('\n');
                }
            }
            if out.is_empty() {
                "no quest is running".into()
            } else {
                out.trim_end().to_string()
            }
        }
        "sqs" | "quest" => quest_lines(world, &arg(0, "quest")?)?,
        "getstage" => {
            let q = arg(0, "quest")?;
            let b = world.resource::<QuestBook>();
            let r = b.runs.get(&q).cloned().unwrap_or_default();
            format!(
                "{q}: {} ({})",
                if r.active.is_empty() {
                    "-".into()
                } else {
                    r.active.join(" + ")
                },
                r.state.name()
            )
        }
        "setstage" => {
            let (q, s) = (arg(0, "quest")?, arg(1, "stage")?);
            set_stage_now(world, &q, &s)?;
            crate::story::send_to_journal(world);
            format!("{q} is at {s}")
        }
        "startquest" | "start" => {
            let q = arg(0, "quest")?;
            start_quest(world, &q, None)?;
            crate::story::send_to_journal(world);
            quest_lines(world, &q)?
        }
        "completequest" | "failquest" => {
            let q = arg(0, "quest")?;
            let failed = cmd == "failquest";
            let mut facts = world.remove_resource::<StoryFacts>().unwrap_or_default();
            world
                .resource_mut::<QuestBook>()
                .finish(&mut facts, &q, failed);
            world.insert_resource(facts);
            crate::story::send_to_journal(world);
            format!("{q}: {}", world.resource::<QuestBook>().state(&q).name())
        }
        "resetquest" => {
            let q = arg(0, "quest")?;
            let mut b = world.resource_mut::<QuestBook>();
            b.runs.remove(&q);
            b.blocked.remove(&q);
            crate::quest_do::forget_quest(world, &q);
            format!("{q} is inactive again")
        }
        "setobjectivecompleted" | "sqc" => {
            let q = arg(0, "quest")?;
            let n: usize = arg(1, "objective (1 is the first)")?
                .parse()
                .map_err(|_| "the objective is a number")?;
            let done = args.get(2).is_none_or(|v| *v != "0");
            let mut b = world.resource_mut::<QuestBook>();
            let count = b.def(&q).map(|d| d.all_objectives()).unwrap_or_default();
            let run = b
                .runs
                .get_mut(&q)
                .ok_or_else(|| format!("{q} isn't running"))?;
            let i = n
                .checked_sub(1)
                .filter(|i| *i < count.len())
                .ok_or("no such objective")?;
            run.done.resize(count.len(), false);
            run.progress.resize(count.len(), 0);
            run.done[i] = done;
            run.progress[i] = if done { count[i].count.max(1) } else { 0 };
            format!(
                "{q}: objective {n} {}",
                if done { "done" } else { "not done" }
            )
        }
        "movetoqt" => {
            let q = arg(0, "quest")?;
            let target = {
                let b = world.resource::<QuestBook>();
                let def = b
                    .def(&q)
                    .ok_or_else(|| format!("there is no quest '{q}'"))?
                    .clone();
                let run = b
                    .runs
                    .get(&q)
                    .cloned()
                    .ok_or_else(|| format!("{q} isn't running"))?;
                let stages = def.stage_list();
                let offsets = def.offsets();
                let offsets = &offsets;
                run.active
                    .iter()
                    .filter_map(|a| stages.iter().position(|s| &s.id == a))
                    .flat_map(|k| {
                        stages[k]
                            .objectives
                            .iter()
                            .enumerate()
                            .map(move |(j, o)| (offsets[k] + j, o.clone()))
                    })
                    .find(|(i, o)| {
                        !run.done.get(*i).copied().unwrap_or(false)
                            && !o.target_in(&run.roles).is_null()
                    })
                    .map(|(_, o)| o.target_in(&run.roles))
                    .ok_or("no open objective has a place")?
            };
            // Someone's feet (a place's spot already is where feet go).
            let someone = match &target {
                Json::String(n) => named(world, n),
                Json::Array(a) => a
                    .first()
                    .and_then(Json::as_str)
                    .and_then(|n| named(world, n)),
                _ => None,
            };
            let at = match someone {
                Some(e) => crate::quest_world::feet_of(world, e),
                None => crate::story::target_pos(world, &target),
            }
            .ok_or("its target isn't in the world")?;
            if !put_player(world, at + DVec3::new(1.0, 0.0, 0.0)) {
                return Err("there is no player to move".into());
            }
            format!("moved to {target}")
        }
        "roles" => {
            let q = arg(0, "quest")?;
            let b = world.resource::<QuestBook>();
            let def = b
                .def(&q)
                .ok_or_else(|| format!("there is no quest '{q}'"))?;
            let run = b.runs.get(&q).cloned().unwrap_or_default();
            let mut out = String::new();
            for r in &def.roles {
                out += &format!(
                    "{}: {}  ({})\n",
                    r.id,
                    run.roles
                        .get(&r.id)
                        .map_or("-".to_string(), |f| format!("{} [{}]", f.text, f.kind)),
                    crate::quest_world::describe_role(r)
                );
            }
            if out.is_empty() {
                format!("{q} has no roles")
            } else {
                out.trim_end().to_string()
            }
        }
        "set" => {
            let k = arg(0, "fact")?.trim_start_matches('$').to_string();
            let v = value_of(&arg(1, "value")?);
            world
                .get_resource_or_insert_with(StoryFacts::default)
                .set(&k, v.clone());
            format!("${k} = {v}")
        }
        "get" => {
            let k = arg(0, "fact")?.trim_start_matches('$').to_string();
            let v = world
                .get_resource::<StoryFacts>()
                .and_then(|f| f.get(&k).cloned())
                .unwrap_or(Json::Null);
            format!("${k} = {v}")
        }
        "facts" => {
            let prefix = args
                .first()
                .map(|s| s.trim_start_matches('$'))
                .unwrap_or("");
            let f = world
                .get_resource::<StoryFacts>()
                .cloned()
                .unwrap_or_default();
            let list: Vec<String> = f
                .values
                .iter()
                .filter(|(k, _)| k.starts_with(prefix))
                .map(|(k, v)| format!("${k} = {v}"))
                .collect();
            if list.is_empty() {
                "no facts".into()
            } else {
                list.join("\n")
            }
        }
        "event" => {
            let kind = arg(0, "event's kind")?;
            let mut j = serde_json::Map::new();
            j.insert("kind".into(), json!(kind));
            for kv in &args[1..] {
                if let Some((k, v)) = kv.split_once('=') {
                    j.insert(k.into(), value_of(v));
                }
            }
            let ev = StoryEvent::from_json(&Json::Object(j))?;
            let d = ev.describe();
            push_event(world, ev);
            format!("sent: {d}")
        }
        "bounty" => crate::bounty::console(world, args)?,
        "wait" => {
            let h: f64 = arg(0, "hours")?.parse().map_err(|_| "wait <hours>")?;
            crate::quest_world::wait_hours(world, h.max(0.0));
            format!(
                "waited {h} h (story clock {:.1} h)",
                world.resource::<QuestBook>().hours
            )
        }
        "places" => {
            let sw = world
                .get_resource::<StoryWorld>()
                .cloned()
                .unwrap_or_default();
            let list: Vec<String> = sw
                .places
                .iter()
                .map(|p| {
                    format!(
                        "{}{} {} ({}{})",
                        if sw.inside.contains(&p.id) {
                            "▶ "
                        } else {
                            "  "
                        },
                        p.id,
                        p.title(),
                        p.kind,
                        if sw.visited.contains_key(&p.id) {
                            ", visited"
                        } else {
                            ""
                        }
                    )
                })
                .collect();
            if list.is_empty() {
                "no places (places/*.places)".into()
            } else {
                list.join("\n")
            }
        }
        "visit" => {
            let id = arg(0, "place")?;
            let p = world
                .get_resource::<StoryWorld>()
                .and_then(|s| s.place(&id).cloned())
                .ok_or_else(|| format!("there is no place '{id}'"))?;
            let at = place_center(world, &p).ok_or("it isn't in the world")?;
            put_player(world, at);
            format!("moved to {}", p.title())
        }
        "talk" => {
            let n = args.join(" ");
            let e = named(world, &n).ok_or_else(|| format!("there is no entity '{n}'"))?;
            match crate::quest_world::talk_to(world, e)? {
                Some(id) => format!("talking with {n} (conversation {id})"),
                None => format!("already talking with {n}"),
            }
        }
        "events" => {
            let sw = world
                .get_resource::<StoryWorld>()
                .cloned()
                .unwrap_or_default();
            let list: Vec<String> = sw
                .log
                .iter()
                .rev()
                .take(20)
                .map(|e| format!("{:>6.1} h  {}", e.at, e.describe()))
                .collect();
            if list.is_empty() {
                "no events yet".into()
            } else {
                list.join("\n")
            }
        }
        "play" => {
            let q = arg(0, "quest")?;
            let r = play(world, &q, 32)?;
            let mut out = format!("{q}: {} paths", r["paths"].as_array().map_or(0, Vec::len));
            for (n, p) in r["paths"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .enumerate()
            {
                out += &format!(
                    "\n  {}. {} ➡ {}",
                    n + 1,
                    p["stages"]
                        .as_array()
                        .map(|a| a
                            .iter()
                            .filter_map(Json::as_str)
                            .collect::<Vec<_>>()
                            .join(" › "))
                        .unwrap_or_default(),
                    p["end"].as_str().unwrap_or("")
                );
            }
            for p in r["problems"].as_array().cloned().unwrap_or_default() {
                out += &format!("\n  ! {}", p.as_str().unwrap_or(""));
            }
            out
        }
        "film" => match args.first().copied() {
            None => crate::film::text(&call_api(world, "story.film", json!({}))?),
            Some("stop") => {
                call_api(world, "story.film", json!({"stop": true}))?;
                "stopped".into()
            }
            Some("list") => {
                let r = call_api(world, "story.film", json!({"list": true}))?;
                format!(
                    "films: {}",
                    r["films"]
                        .as_array()
                        .map(|a| a
                            .iter()
                            .filter_map(Json::as_str)
                            .collect::<Vec<_>>()
                            .join(", "))
                        .unwrap_or_default()
                )
            }
            Some(name) => {
                let mut a = json!({"film": name});
                let mut rest = args[1..].iter();
                while let Some(w) = rest.next() {
                    if *w == "from" {
                        let n = rest
                            .next()
                            .and_then(|v| v.parse::<u64>().ok())
                            .ok_or("film <name> from <part number, 0 the first>")?;
                        a["from"] = json!(n);
                    } else if let Ok(s) = w.parse::<f64>() {
                        a["speed"] = json!(s);
                    }
                }
                let r = call_api(world, "story.film", a)?;
                format!(
                    "filming {name}: {} (film: how it goes; film stop)",
                    r["parts"]
                        .as_array()
                        .map(|a| a
                            .iter()
                            .filter_map(Json::as_str)
                            .collect::<Vec<_>>()
                            .join(" ➡ "))
                        .unwrap_or_default()
                )
            }
        },
        "lang" | "language" => {
            let a = match args.first().copied() {
                None => json!({}),
                Some("written" | "-" | "off") => json!({"lang": ""}),
                Some(code) => json!({"lang": code}),
            };
            let r = call_api(world, "story.language", a)?;
            let lang = r["lang"].as_str().unwrap_or("?");
            let mut out = if r["as_written"] == json!(true) {
                format!("showing {lang}: as written")
            } else if r["pseudo"] == json!(true) {
                "showing the pseudo-language (qps): accented, longer, in brackets".to_string()
            } else {
                let tables: Vec<String> = r["tables"]
                    .as_array()
                    .map(|t| {
                        t.iter()
                            .map(|t| {
                                format!(
                                    "strings/{}.csv ({} rows)",
                                    t["lang"].as_str().unwrap_or(""),
                                    t["rows"]
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                format!(
                    "showing {lang}: {}",
                    if tables.is_empty() {
                        "no table, so as written".to_string()
                    } else {
                        tables.join(", then ")
                    }
                )
            };
            let t = &r["tally"];
            let n = |k: &str| t[k].as_u64().unwrap_or(0);
            if n("translated") + n("stand_in") + n("stale") + n("missing") > 0 {
                out += &format!(
                    "\n  since: {} translated, {} by a stand-in, {} stale, {} missing",
                    n("translated"),
                    n("stand_in"),
                    n("stale"),
                    n("missing")
                );
                for m in t["missed"].as_array().into_iter().flatten().rev().take(5) {
                    out += &format!(
                        "\n  missing {}: {}",
                        m[0].as_str().unwrap_or(""),
                        m[1].as_str().unwrap_or("")
                    );
                }
            }
            out += &format!(
                "\n  languages: {}",
                r["languages"]
                    .as_array()
                    .map(|a| a
                        .iter()
                        .filter_map(Json::as_str)
                        .collect::<Vec<_>>()
                        .join(", "))
                    .unwrap_or_default()
            );
            out
        }
        "report" | "reports" => crate::report::console(world, &cmd, args)?,
        "strings" => match args.first().copied() {
            None => {
                let r = call_api(world, "story.strings", json!({}))?;
                let langs = r["languages"].as_array().cloned().unwrap_or_default();
                if langs.is_empty() {
                    format!(
                        "{} texts to translate, no table yet (strings <lang> write)",
                        r["count"]
                    )
                } else {
                    langs
                        .iter()
                        .map(crate::translate::coverage_text)
                        .collect::<Vec<_>>()
                        .join("\n")
                }
            }
            Some(lang) => {
                let write = args[1..].contains(&"write");
                let r = call_api(
                    world,
                    "story.strings",
                    json!({"lang": lang, "write": write}),
                )?;
                let mut out = crate::translate::coverage_text(&r["coverage"]);
                if write {
                    let w = &r["written"];
                    let n = |k: &str| w[k].as_array().map_or(0, Vec::len);
                    out = format!(
                        "wrote strings/{lang}.csv: {} new, {} marked stale, {} gone\n{out}",
                        n("added"),
                        n("stale"),
                        n("removed")
                    );
                }
                for p in r["coverage"]["problems"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .take(8)
                {
                    out += &format!(
                        "\n  ⚠ {}: {}",
                        p[0].as_str().unwrap_or(""),
                        p[1].as_str().unwrap_or("")
                    );
                }
                out
            }
        },
        "sweep" => match args.first().copied() {
            None => crate::sweep::text(&call_api(world, "story.sweep", json!({}))?),
            Some("stop") => {
                call_api(world, "story.sweep", json!({"stop": true}))?;
                "stopped; the story is as it was".into()
            }
            Some(q) => {
                let mut a = if q == "all" {
                    json!({"all": true})
                } else {
                    json!({"quest": q})
                };
                if let Some(s) = args[1..].iter().find_map(|v| v.parse::<f64>().ok()) {
                    a["speed"] = json!(s);
                }
                if args[1..].contains(&"cover") {
                    a["cover"] = json!(true);
                }
                let r = call_api(world, "story.sweep", a)?;
                format!(
                    "sweeping {}: {} of {} ways (sweep: how it goes; sweep stop)",
                    q, r["ways"], r["planned"]
                )
            }
        },
        "live" => match args.first().copied() {
            None => {
                let s = call_api(world, "story.live", json!({}))?;
                live_text(&s)
            }
            Some("stop") => {
                call_api(world, "story.live", json!({"stop": true}))?;
                "stopped".into()
            }
            Some(q) => {
                let n = args
                    .get(1)
                    .and_then(|w| w.parse::<usize>().ok())
                    .unwrap_or(1)
                    .max(1);
                let speed = args
                    .get(2)
                    .and_then(|v| v.parse::<f64>().ok())
                    .unwrap_or(1.0);
                let r = play(world, q, 32)?;
                let moves = r["paths"]
                    .get(n - 1)
                    .map(|p| p["moves"].clone())
                    .ok_or_else(|| format!("{q} has no way {n} (play {q} lists them)"))?;
                call_api(
                    world,
                    "story.live",
                    json!({"quest": q, "moves": moves, "speed": speed}),
                )?;
                format!(
                    "playing {q} live, way {n}: {} (live: how it goes; live stop)",
                    moves
                        .as_array()
                        .map(|a| a
                            .iter()
                            .filter_map(Json::as_str)
                            .collect::<Vec<_>>()
                            .join(", "))
                        .unwrap_or_default()
                )
            }
        },
        "walk" => {
            let path = arg(0, "file")?;
            let mut o = crate::walk::WalkOpts {
                path,
                ..Default::default()
            };
            if let Some(n) = args.get(1) {
                o.node = n.to_string();
            }
            let r = crate::walk::walk(world, &o)?;
            let mut out = format!(
                "{}: {} ways, {} of {} lines reached{}",
                r["path"].as_str().unwrap_or(""),
                r["ways"].as_array().map_or(0, Vec::len),
                r["lines_reached"],
                r["lines"],
                if r["cut_short"] == json!(true) {
                    " (cut short)"
                } else {
                    ""
                }
            );
            for w in r["ways"].as_array().cloned().unwrap_or_default() {
                let picks: Vec<&str> = w["picks"]
                    .as_array()
                    .map(|a| a.iter().filter_map(Json::as_str).collect())
                    .unwrap_or_default();
                out += &format!(
                    "\n  {} ➡ {}{}",
                    if picks.is_empty() {
                        "(no picks)".to_string()
                    } else {
                        picks.join(" › ")
                    },
                    w["ended"].as_str().unwrap_or(""),
                    match w["sets"].as_object() {
                        Some(m) if !m.is_empty() => format!(
                            "; sets {}",
                            m.iter()
                                .map(|(k, v)| format!("${k}={v}"))
                                .collect::<Vec<_>>()
                                .join(" ")
                        ),
                        _ => String::new(),
                    }
                );
            }
            for u in r["unreached"].as_array().cloned().unwrap_or_default() {
                out += &format!(
                    "\n  never: {}:{} {}",
                    u["file"].as_str().unwrap_or(""),
                    u["line"],
                    u["text"].as_str().unwrap_or("")
                );
            }
            out
        }
        "lines" => {
            let (rows, problems) = crate::lines::line_table(&root, args.first().copied());
            let bare = rows.iter().filter(|r| r.id.is_empty()).count();
            let mut by: BTreeMap<String, usize> = BTreeMap::new();
            for r in &rows {
                *by.entry(if r.status.is_empty() {
                    "unmarked".into()
                } else {
                    r.status.clone()
                })
                .or_default() += 1;
            }
            let mut out = format!(
                "{} lines ({}), {bare} without an id",
                rows.len(),
                by.iter()
                    .map(|(k, n)| format!("{n} {k}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            for (f, l, m) in problems {
                out += &format!("\n  ! {f}:{l} {m}");
            }
            out
        }
        "taglines" => {
            let done = crate::lines::tag_lines(&root, args.first().copied())?;
            let mut out = format!(
                "{} lines given ids",
                done.iter().map(|(_, n)| n).sum::<usize>()
            );
            for (f, n) in done.iter().filter(|(_, n)| *n > 0) {
                out += &format!("\n  {f}: {n}");
            }
            out
        }
        "loose" => {
            let game = crate::loose_ends::game_facts(world);
            let r = crate::loose_ends::loose_ends(&root, &game);
            let mut out = format!(
                "{} errors, {} notes in {} files",
                r.errors().count(),
                r.ends.len() - r.errors().count(),
                r.files
            );
            for e in &r.ends {
                out += &format!("\n  {} {}:{} {}", e.severity, e.file, e.line, e.message);
            }
            out
        }
        other => return Err(format!("{other}: no such command (help lists them)")),
    };
    Ok(out)
}

// ---------------------------------------------------------------------------------- API

pub(crate) fn register(app: &mut engine_core::App) {
    // Save games (engine_world::save) keep the story as one entry, put back into the running
    // resources (their caches and compiled files stay), and a load ends the conversations
    // that were going.
    {
        let mut reg = app
            .world
            .get_resource_or_init::<engine_world::save::SaveRegistry>();
        if !reg.resources.iter().any(|r| r.name == SAVE_NAME) {
            reg.resources.push(engine_world::save::SavedResource {
                name: SAVE_NAME.into(),
                get: |w| Some(save_state(w)),
                set: |w, v| {
                    load_state(w, &v)?;
                    crate::quest_world::skip_messages_before_load(w);
                    Ok(())
                },
            });
        }
    }
    app.add_message::<engine_world::save::GameLoaded>()
        .add_systems(engine_core::prelude::Update, end_talks_on_load);
    app.register_api(
        "story.event",
        "Tells the quests something happened (Skyrim's Story Manager events): {kind: \"take\", \
         actor, target (entity names), place (a place's id), item, amount, ...anything else}. \
         Quests with start_on that kind may start (their roles filled from it), objectives \
         with on count it. Scripting sends kill, use, enter, leave, talk, check, quest_done \
         and quest_failed itself.",
        r#"{"kind": "take", "item": "wolf_pelt", "amount": 1}"#,
        |world, args| {
            let ev = StoryEvent::from_json(&args)?;
            push_event(world, ev);
            Ok(json!({ "ok": true }))
        },
    );
    app.register_api(
        "story.places",
        "The places (places/*.places): each one's id, name, kind, keywords, region and radius, \
         whether the player has been there and is there. {add: {id, name, kind, keywords, \
         region, at: \"Entity\" | [x, y, z], radius}} adds one; {visit: id} marks it visited.",
        r#"{"add": {"id": "mill", "name": "The Mill", "kind": "farm", "at": [40, 0, 12], "radius": 20}}"#,
        |world, args| {
            let root = crate::scripts_root(world);
            let mut sw = world.get_resource_or_insert_with(StoryWorld::default);
            sw.reload(&root);
            if let Some(a) = args.get("add") {
                let p: PlaceDef = serde_json::from_value(a.clone()).map_err(|e| format!("add: {e}"))?;
                if p.id.is_empty() {
                    return Err("add: give the place an \"id\"".into());
                }
                sw.added.retain(|q| q.id != p.id);
                sw.added.push(p.clone());
                sw.places.retain(|q| q.id != p.id);
                sw.places.push(p);
                sw.version += 1;
            }
            if let Some(id) = args.get("visit").and_then(Json::as_str) {
                let h = 0.0;
                sw.visited.entry(id.to_string()).or_insert(h);
            }
            let list: Vec<Json> = sw
                .places
                .iter()
                .map(|p| {
                    json!({
                        "id": p.id, "name": p.title(), "kind": p.kind, "keywords": p.keywords,
                        "region": p.region, "at": p.at, "radius": p.radius_m(),
                        "visited": sw.visited.contains_key(&p.id), "inside": sw.inside.contains(&p.id),
                    })
                })
                .collect();
            Ok(json!({ "places": list, "problems": sw.problems.iter().map(|(f, p)| format!("{f}:{}: {}", p.line, p.message)).collect::<Vec<_>>() }))
        },
    );
    app.register_api(
        "story.save",
        "The story's state as one value (facts, quests with their roles and history, the \
         story clock, places visited, the dead), for story.load. Saves keep the same.",
        "{}",
        |world, _| Ok(save_state(world)),
    );
    app.register_api(
        "story.load",
        "Puts back what story.save gave: {state}.",
        r#"{"state": {}}"#,
        |world, args| {
            load_state(
                world,
                args.get("state")
                    .ok_or("pass story.save's value as \"state\"")?,
            )?;
            crate::quest_world::skip_messages_before_load(world);
            crate::story::send_to_journal(world);
            Ok(json!({ "ok": true }))
        },
    );
    app.register_api(
        "story.console",
        "Runs a console line for quests and facts (Skyrim's): {command: \"setstage bounty \
         hunt\"}; \"help\" lists them (sqo, sqs, getstage, setstage, startquest, \
         completequest, failquest, resetquest, setobjectivecompleted, movetoqt, roles, play, \
         set, get, facts, event, wait, places, visit, talk, events). Returns {output}.",
        r#"{"command": "sqo"}"#,
        |world, args| {
            let cmd = args
                .get("command")
                .and_then(Json::as_str)
                .ok_or("pass the line as \"command\"")?;
            console(world, cmd).map(|output| json!({ "output": output }))
        },
    );
    app.register_api(
        "story.play",
        "Plays every way through a quest by itself and puts the story back: {quest, \
         max_paths: 32}. At each stage it takes each exit, making its condition true as a \
         player would (facts, walking where near() wants, the events objectives count, \
         quests it waits for). Returns each path (stages, end: completed, failed or stuck, \
         steps), the stages reached and not, and problems (exits that hold at once, \
         conditions it can't make true by itself, roles nothing fits).",
        r#"{"quest": "dawn_parley"}"#,
        |world, args| {
            let q = args
                .get("quest")
                .and_then(Json::as_str)
                .ok_or("pass the quest's id as \"quest\"")?
                .to_string();
            let max = args.get("max_paths").and_then(Json::as_u64).unwrap_or(32) as usize;
            let out = play(world, &q, max.clamp(1, 256))?;
            Ok(out)
        },
    );
    app.register_api(
        "story.events",
        "The last story events handled (newest last): kind, actor, target, place, item, \
         amount, data, at (game hours).",
        "{}",
        |world, _| {
            let sw = world
                .get_resource::<StoryWorld>()
                .cloned()
                .unwrap_or_default();
            let events: Vec<Json> = sw
                .log
                .iter()
                .map(|e| {
                    let mut v = serde_json::to_value(e).unwrap_or(Json::Null);
                    let text = e.describe();
                    v["text"] = json!(text.strip_prefix(&e.kind).unwrap_or(&text).trim());
                    v["hours"] = json!(e.at);
                    v
                })
                .collect();
            Ok(json!({ "events": events, "hours": crate::quest_world::game_hours(world) }))
        },
    );
}
