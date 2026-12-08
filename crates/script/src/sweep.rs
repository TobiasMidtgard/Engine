//! Every way of every quest, played live (scripting-research.md §38).
//!
//! The planner ([`crate::quest_play`]) proves each way through a quest by setting facts and
//! teleporting; a live run ([`crate::live`]) plays one way the way a player would. A sweep
//! plays every way the planner finds live, one after another, putting the story back between
//! them as the planner does (its facts, quests, places and the people the quests brought in,
//! and the player where they stood), the way The Division's client bots played each mission
//! and Sea of Thieves's test servers ran every feature's tests overnight.
//!
//! Each way passes when it ends live as the planner said it would (completed, failed, or the
//! way done). A way that fails is played once more: passing then, it is *flaky* (the world
//! decided it, not the quest), and it is reported apart. Failures keep the live run's sorting:
//! the story (the quest didn't move on), the world (someone or something wasn't there) or the
//! player (it couldn't get there or start a conversation), with the end of its log.
//!
//! Coverage per quest: the stages and moves the planner knows against the ones played live, and
//! every line heard live (a line the planner can reach and nobody heard live was never read in
//! play by anything but the walker).
//!
//! Every way of a quest can be hundreds of game seconds; a *covering* sweep plays only the
//! fewest ways that between them make every move the planner knows (greedy set cover, shorter
//! ways first on a tie), the way test suites pick a covering set for every push and run the
//! whole matrix nightly. Its coverage is still counted against every way's moves, so a cover
//! that leaves a move unmade live shows.
//!
//! What a sweep can't put back between ways: what a way did outside the story (the RPG's bag,
//! health, NPC AI's own state). Ways are played in the planner's order, so one that needs what
//! another took away says so in its failure.

use std::collections::{BTreeMap, BTreeSet};

use bevy_ecs::prelude::*;
use engine_core::math::DVec3;
use engine_core::prelude::Transform;
use serde::Serialize;
use serde_json::{Value as Json, json};

use crate::live::LiveRun;
use crate::quest_play::{load_state, save_state, teleport_player, where_now};
use crate::quest_world::player;
use crate::story::{QuestBook, StoryRuns};

/// Ways per quest at most (the planner's own cap is 256).
pub const MAX_WAYS: usize = 64;
/// How fast ways are played (reading, picking and walking hurried).
pub const SPEED: f64 = 8.0;
/// A failed way is played this many times in all.
const TRIES: u32 = 2;
/// Lines of a failed way's live log kept with it.
const LOG_KEPT: usize = 8;

/// How a way went.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Not played yet.
    Waiting,
    /// Played now.
    Playing,
    Passed,
    /// Failed, then passed when played again.
    Flaky,
    Failed,
}

impl Outcome {
    pub fn mark(self) -> &'static str {
        match self {
            Outcome::Waiting => "·",
            Outcome::Playing => "▶",
            Outcome::Passed => "✓",
            Outcome::Flaky => "≈",
            Outcome::Failed => "✖",
        }
    }
}

/// One way through a quest, as planned and as played.
#[derive(Clone, Debug, Serialize)]
pub struct WayRun {
    pub quest: String,
    /// Its number among the quest's ways (story.live's `way`).
    pub n: usize,
    pub moves: Vec<String>,
    /// How the planner ended it: "completed", "failed", "stuck" or "too long".
    pub end: String,
    pub outcome: Outcome,
    pub tries: u32,
    /// Game seconds it took live (the last try).
    pub secs: f64,
    /// How it ended live: the quest's state or "the way is done".
    pub ended: Option<String>,
    /// What went wrong (the first try's when it was flaky): (story, world or player; why).
    pub failure: Option<(String, String)>,
    /// The moves it made live (of its own).
    pub made: usize,
    /// The end of the live run's log when it failed.
    pub log: Vec<String>,
    /// The bug report its failure was filed in (story.report's `auto`).
    pub report: Option<String>,
}

/// What a quest's ways covered.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Coverage {
    /// Stages the planner reaches, and the ones reached live.
    pub stages: BTreeSet<String>,
    pub stages_live: BTreeSet<String>,
    /// Moves (exits) the planner takes, and the ones made live.
    pub moves: BTreeSet<String>,
    pub moves_live: BTreeSet<String>,
}

/// A sweep: every way of some quests, played live.
#[derive(Resource, Default)]
pub struct Sweep {
    pub quests: Vec<String>,
    pub speed: f64,
    /// Plays only a covering set of ways ([`covering`]).
    pub cover: bool,
    /// Ways the planner found in all (more than `ways` when covering).
    pub planned: usize,
    pub ways: Vec<WayRun>,
    /// The way being played.
    pub at: usize,
    pub playing: bool,
    /// Ended by itself (not stopped).
    pub done: bool,
    /// Game seconds since it began.
    pub clock: f64,
    pub coverage: BTreeMap<String, Coverage>,
    /// Every line heard live ("speaker: text"), with how often.
    pub heard: BTreeMap<String, u32>,
    /// What the planner said it can't do, by quest.
    pub problems: Vec<String>,
    /// Changes whenever a way's outcome does.
    pub version: u64,
    /// The story before the sweep, put back between ways and at the end.
    before: Json,
    player_at: Option<DVec3>,
    /// The way being played began (the live run started) at this clock.
    began: Option<f64>,
}

impl Sweep {
    /// How many ways went each way: (passed, flaky, failed, left).
    pub fn counts(&self) -> (usize, usize, usize, usize) {
        let n = |o: Outcome| self.ways.iter().filter(|w| w.outcome == o).count();
        (
            n(Outcome::Passed),
            n(Outcome::Flaky),
            n(Outcome::Failed),
            n(Outcome::Waiting) + n(Outcome::Playing),
        )
    }

    pub fn to_json(&self) -> Json {
        let (passed, flaky, failed, left) = self.counts();
        json!({
            "quests": self.quests,
            "playing": self.playing,
            "done": self.done,
            "speed": self.speed,
            "cover": self.cover,
            "planned": self.planned,
            "at": self.at,
            "clock": self.clock,
            "passed": passed,
            "flaky": flaky,
            "failed": failed,
            "left": left,
            "ways": self.ways,
            "coverage": self.coverage,
            "heard": self.heard.len(),
            "problems": self.problems,
        })
    }
}

/// Starts a sweep of `quests` (from the story as it is now); with `cover`, of only the fewest
/// ways that make every move.
pub fn start(
    world: &mut World,
    quests: &[String],
    speed: f64,
    max_ways: usize,
    cover: bool,
) -> Result<Json, String> {
    if quests.is_empty() {
        return Err("no quests to sweep".into());
    }
    stop(world);
    let root = crate::scripts_root(world);
    world
        .get_resource_or_insert_with(QuestBook::default)
        .reload(&root);
    let mut sweep = Sweep {
        quests: quests.to_vec(),
        speed: speed.clamp(0.5, 20.0),
        cover,
        playing: true,
        ..Default::default()
    };
    for q in quests {
        if world.resource::<QuestBook>().def(q).is_none() {
            return Err(format!("there is no quest '{q}'"));
        }
        let plan = crate::quest_play::play(world, q, max_ways.clamp(1, 256))?;
        let cov = sweep.coverage.entry(q.clone()).or_default();
        for s in plan["reached"].as_array().into_iter().flatten() {
            if let Some(s) = s.as_str() {
                cov.stages.insert(s.to_string());
            }
        }
        for p in plan["problems"].as_array().into_iter().flatten() {
            if let Some(p) = p.as_str() {
                sweep.problems.push(format!("{q}: {p}"));
            }
        }
        let paths = plan["paths"].as_array().cloned().unwrap_or_default();
        let all: Vec<Vec<String>> = paths
            .iter()
            .map(|p| {
                p["moves"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Json::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .collect();
        sweep.planned += all.len();
        let kept = if cover {
            covering(&all)
        } else {
            (0..all.len()).collect()
        };
        for moves in &all {
            cov.moves.extend(moves.iter().cloned());
        }
        for n in kept {
            let (p, moves) = (&paths[n], all[n].clone());
            sweep.ways.push(WayRun {
                quest: q.clone(),
                n,
                moves,
                end: p["end"].as_str().unwrap_or("").to_string(),
                outcome: Outcome::Waiting,
                tries: 0,
                secs: 0.0,
                ended: None,
                failure: None,
                made: 0,
                log: Vec::new(),
                report: None,
            });
        }
    }
    sweep.before = save_state(world);
    sweep.player_at = player(world).and_then(|p| world.get::<Transform>(p).map(|t| t.translation));
    let out = json!({
        "quests": sweep.quests,
        "ways": sweep.ways.len(),
        "planned": sweep.planned,
        "problems": sweep.problems,
    });
    tracing::info!(
        target: "story.sweep",
        "sweeping {}: {} of {} ways",
        sweep.quests.join(", "),
        sweep.ways.len(),
        sweep.planned
    );
    world.insert_resource(sweep);
    Ok(out)
}

/// The fewest ways that between them make every move any of them makes (greedy set cover: the
/// way making the most moves not made yet, the shorter way on a tie), in the planner's order.
/// A quest whose ways make no move keeps its first way.
pub fn covering(ways: &[Vec<String>]) -> Vec<usize> {
    let mut left: BTreeSet<&str> = ways.iter().flatten().map(String::as_str).collect();
    let mut kept: Vec<usize> = Vec::new();
    while !left.is_empty() {
        let best = ways
            .iter()
            .enumerate()
            .filter(|(i, _)| !kept.contains(i))
            .map(|(i, w)| {
                let new: BTreeSet<&str> = w
                    .iter()
                    .map(String::as_str)
                    .filter(|m| left.contains(m))
                    .collect();
                (i, new.len(), w.len())
            })
            .filter(|&(_, new, _)| new > 0)
            .max_by(|a, b| a.1.cmp(&b.1).then(b.2.cmp(&a.2)).then(b.0.cmp(&a.0)));
        let Some((i, _, _)) = best else {
            break;
        };
        for m in &ways[i] {
            left.remove(m.as_str());
        }
        kept.push(i);
    }
    if kept.is_empty() && !ways.is_empty() {
        kept.push(0);
    }
    kept.sort_unstable();
    kept
}

/// Stops a sweep and puts the story back as it was before it.
pub fn stop(world: &mut World) {
    let Some(mut sweep) = world.remove_resource::<Sweep>() else {
        return;
    };
    if sweep.playing {
        crate::live::stop(world);
        restore(world, &sweep);
        sweep.playing = false;
        if let Some(w) = sweep.ways.get_mut(sweep.at)
            && w.outcome == Outcome::Playing
        {
            w.outcome = Outcome::Waiting;
        }
        sweep.version += 1;
    }
    world.insert_resource(sweep);
}

/// The story as it was before the sweep, and the player where they stood.
fn restore(world: &mut World, sweep: &Sweep) {
    if sweep.before.is_null() {
        return;
    }
    if let Err(e) = load_state(world, &sweep.before) {
        tracing::warn!(target: "story.sweep", "putting the story back: {e}");
    }
    if let Some(mut b) = world.get_resource_mut::<QuestBook>() {
        b.clear_mirror();
    }
    if let Some(at) = sweep.player_at {
        teleport_player(world, at);
    }
}

/// The sweep, one frame (after the live run's).
pub(crate) fn step(world: &mut World) {
    let Some(mut sweep) = world.remove_resource::<Sweep>() else {
        return;
    };
    if sweep.playing {
        let dt = world
            .get_resource::<engine_core::prelude::Time>()
            .map(|t| t.delta_secs_f64())
            .unwrap_or(1.0 / 60.0)
            .min(0.5);
        sweep.clock += dt;
        frame(world, &mut sweep);
    }
    world.insert_resource(sweep);
}

fn frame(world: &mut World, sweep: &mut Sweep) {
    listen(world, sweep);
    let Some(way) = sweep.ways.get(sweep.at).cloned() else {
        finish(world, sweep);
        return;
    };
    match sweep.began {
        None => begin(world, sweep, &way),
        Some(began) => {
            let Some(run) = world.get_resource::<LiveRun>() else {
                return;
            };
            if run.playing {
                return;
            }
            let secs = sweep.clock - began;
            let ended = run.ended.clone();
            let failure = run.failure.clone();
            let filed = run.filed.clone();
            let made = run.next.min(run.moves.len());
            let log: Vec<String> = run
                .log
                .iter()
                .rev()
                .take(LOG_KEPT)
                .rev()
                .map(|l| format!("{:6.1} {}: {}", l.t, l.kind, l.text))
                .collect();
            let moves_made: Vec<String> = run.moves[..made].to_vec();
            // The stages it went through live.
            let (_, active, passed) = where_now(world, &way.quest);
            if let Some(cov) = sweep.coverage.get_mut(&way.quest) {
                cov.stages_live.extend(active.into_iter().chain(passed));
                cov.moves_live.extend(moves_made);
            }
            let wrong_end = match (&failure, &ended) {
                (Some(_), _) => None,
                (None, Some(e)) if ends_as(&way.end, e) => None,
                (None, e) => Some((
                    "story".to_string(),
                    format!(
                        "the planner's way ends {}; live it ended {}",
                        way.end,
                        e.as_deref().unwrap_or("without an end")
                    ),
                )),
            };
            let failure = failure.or(wrong_end);
            let idx = sweep.at;
            let w = &mut sweep.ways[idx];
            w.tries += 1;
            w.secs = secs;
            w.ended = ended;
            w.made = made;
            if filed.is_some() {
                w.report = filed;
            }
            sweep.began = None;
            match failure {
                None => {
                    w.outcome = if w.tries > 1 {
                        Outcome::Flaky
                    } else {
                        Outcome::Passed
                    };
                    sweep.at += 1;
                }
                Some(f) if w.tries < TRIES => {
                    tracing::info!(
                        target: "story.sweep",
                        "{} way {} failed ({}: {}), played again",
                        w.quest,
                        w.n,
                        f.0,
                        f.1
                    );
                    w.failure = Some(f);
                    w.log = log;
                }
                Some(f) => {
                    if w.failure.is_none() {
                        w.failure = Some(f);
                    }
                    if w.log.is_empty() {
                        w.log = log;
                    }
                    w.outcome = Outcome::Failed;
                    sweep.at += 1;
                }
            }
            let w = &sweep.ways[idx];
            if matches!(
                w.outcome,
                Outcome::Passed | Outcome::Flaky | Outcome::Failed
            ) {
                tracing::info!(
                    target: "story.sweep",
                    "{} {} way {}: {:?} in {:.0} s",
                    w.outcome.mark(),
                    w.quest,
                    w.n,
                    w.outcome,
                    w.secs
                );
            }
            sweep.version += 1;
        }
    }
}

/// Plays the way at `sweep.at` from the story as it was before the sweep.
fn begin(world: &mut World, sweep: &mut Sweep, way: &WayRun) {
    restore(world, sweep);
    match crate::live::start(world, &way.quest, way.moves.clone(), sweep.speed, true) {
        Ok(()) => {
            sweep.began = Some(sweep.clock);
            sweep.ways[sweep.at].outcome = Outcome::Playing;
        }
        Err(e) => {
            let w = &mut sweep.ways[sweep.at];
            w.tries += 1;
            w.failure = Some(("story".into(), e));
            w.outcome = Outcome::Failed;
            sweep.at += 1;
        }
    }
    sweep.version += 1;
}

/// The end of a sweep: the story put back, and what it found.
fn finish(world: &mut World, sweep: &mut Sweep) {
    crate::live::stop(world);
    restore(world, sweep);
    sweep.playing = false;
    sweep.done = true;
    sweep.version += 1;
    let (passed, flaky, failed, _) = sweep.counts();
    tracing::info!(
        target: "story.sweep",
        "swept {}: {} ways, {passed} passed, {flaky} flaky, {failed} failed, {} lines heard",
        sweep.quests.join(", "),
        sweep.ways.len(),
        sweep.heard.len()
    );
}

/// The lines said in conversations now (counted once per conversation and line).
fn listen(world: &World, sweep: &mut Sweep) {
    let Some(runs) = world.get_resource::<StoryRuns>() else {
        return;
    };
    for r in &runs.runs {
        for l in &r.lines {
            if l.speaker.is_empty() || l.text.is_empty() {
                continue;
            }
            let key = format!("{}: {}", l.speaker, l.text);
            sweep.heard.entry(key).or_insert(0);
        }
    }
}

/// Whether a live end is the planner's end.
fn ends_as(planned: &str, live: &str) -> bool {
    match planned {
        "stuck" | "too long" => live == "the way is done",
        p => p == live,
    }
}

/// A sweep as text (the console's `sweep`).
pub fn text(s: &Json) -> String {
    let mut out = format!(
        "{} {}: {} passed, {} flaky, {} failed, {} left; {} lines heard{}",
        if s["playing"] == json!(true) {
            "sweeping"
        } else {
            "swept"
        },
        s["quests"]
            .as_array()
            .map(|a| a
                .iter()
                .filter_map(Json::as_str)
                .collect::<Vec<_>>()
                .join(", "))
            .unwrap_or_default(),
        s["passed"],
        s["flaky"],
        s["failed"],
        s["left"],
        s["heard"],
        if s["cover"] == json!(true) {
            format!(
                " ({} of {} ways, covering every move)",
                s["ways"].as_array().map_or(0, Vec::len),
                s["planned"]
            )
        } else {
            String::new()
        },
    );
    for (q, c) in s["coverage"].as_object().into_iter().flatten() {
        let n = |k: &str| c[k].as_array().map_or(0, Vec::len);
        out += &format!(
            "\n  {q}: stages {}/{} live, moves {}/{} live",
            n("stages_live"),
            n("stages"),
            n("moves_live"),
            n("moves")
        );
    }
    for w in s["ways"].as_array().into_iter().flatten() {
        let outcome = w["outcome"].as_str().unwrap_or("");
        if !matches!(outcome, "failed" | "flaky") {
            continue;
        }
        out += &format!(
            "\n{} {} way {} ({} moves): {}: {}",
            if outcome == "failed" { "✖" } else { "≈" },
            w["quest"].as_str().unwrap_or(""),
            w["n"],
            w["moves"].as_array().map_or(0, Vec::len),
            w["failure"][0].as_str().unwrap_or(""),
            w["failure"][1].as_str().unwrap_or("")
        );
        for l in w["log"].as_array().into_iter().flatten() {
            out += &format!("\n      {}", l.as_str().unwrap_or(""));
        }
    }
    out
}

pub(crate) fn register(app: &mut engine_core::App) {
    app.register_api(
        "story.sweep",
        "Plays every way of some quests live, one after another (scripting-research.md §38): \
         {quests: [ids] or quest: id or all: true, speed: 8, max_ways: 64, cover: false}; with \
         cover, only the fewest ways that make every move are played. The story is put \
         back between ways; a way passes when it ends live as the planner said; a failed way \
         is played again (passing then, it is flaky). {} says how it goes (each way, coverage \
         of stages and moves, lines heard); {stop: true} stops it and puts the story back.",
        r#"{"quest": "a_rat_in_the_cellar", "speed": 8}"#,
        |world, args| {
            if args.get("stop").and_then(Json::as_bool) == Some(true) {
                stop(world);
                return Ok(json!({"stopped": true}));
            }
            let mut quests: Vec<String> = match args.get("quests").and_then(Json::as_array) {
                Some(l) => l
                    .iter()
                    .filter_map(Json::as_str)
                    .map(str::to_string)
                    .collect(),
                None => args
                    .get("quest")
                    .and_then(Json::as_str)
                    .map(|q| vec![q.to_string()])
                    .unwrap_or_default(),
            };
            if args.get("all").and_then(Json::as_bool) == Some(true) {
                let root = crate::scripts_root(world);
                world
                    .get_resource_or_insert_with(QuestBook::default)
                    .reload(&root);
                quests = world
                    .resource::<QuestBook>()
                    .defs
                    .iter()
                    .map(|d| d.id.clone())
                    .collect();
            }
            if quests.is_empty() {
                return Ok(world
                    .get_resource::<Sweep>()
                    .map(Sweep::to_json)
                    .unwrap_or_else(|| json!({"playing": false})));
            }
            let speed = args.get("speed").and_then(Json::as_f64).unwrap_or(SPEED);
            let max = args
                .get("max_ways")
                .and_then(Json::as_u64)
                .map_or(MAX_WAYS, |n| n as usize);
            let cover = args.get("cover").and_then(Json::as_bool) == Some(true);
            start(world, &quests, speed, max, cover)
        },
    );
}
