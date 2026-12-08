//! Bug reports that carry a save (the RPG gap plan's T7, scripting-research.md §41).
//!
//! `story.report {note}` (console `report <note>`, the Story tab's 🐞) files what it takes to see
//! a bug again into `reports/<when>-<what>/`:
//!
//! * `report.json`: where the player stands and faces, what the camera looks at, the places
//!   they are in, the people within [`NEAR_M`] and what they are, the game's clock, the
//!   language, the quests going and where, the conversations open and what each waits on, the
//!   last story events and script errors, and a live run's moves, log and failure (the bot's
//!   actions before it went wrong), with the build it came from. Versioned ([`VERSION`]).
//! * `story.json`: the story's state (quests, facts, conversations' memory), loadable without
//!   the game, and where the player stood; for a live run, also the state the failed move began
//!   from.
//! * `screen.png` when the game renders (`render.screenshot`), and the game's own save
//!   (`game.save`, slot `report <id>`) when it has one: the world as it was, not only the story.
//!
//! A live run that fails files one by itself once `auto` is on (a sweep's failing ways, a
//! film's stuck part), each failure once a session: the same one again counts as seen again.
//!
//! `story.report {load}` puts it back: the game's save when there is one (else the story's state,
//! the player put where they stood and the clock moved on to the hour it was), as QA loads a
//! save to look at a bug. `story.report {replay, times}` plays the move that failed again from
//! the story as it was when that move began, `times` times, and counts how often it fails the
//! same way: its repro rate.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use bevy_ecs::message::{MessageCursor, Messages};
use bevy_ecs::prelude::*;
use engine_core::math::DVec3;
use engine_core::prelude::{Name, Transform};
use engine_core::registry::{ApiRegistry, call_api};
use serde_json::{Value as Json, json};

use crate::live::LiveRun;
use crate::quest_world::{StoryWorld, feet_of, player};

/// The report files' shape; raise it when they change.
pub const VERSION: u32 = 1;
/// People this near the player are in a report, meters.
pub const NEAR_M: f64 = 40.0;
const REPORT_FILE: &str = "report.json";
const STORY_FILE: &str = "story.json";
const SHOT_FILE: &str = "screen.png";
/// Story events and script errors a report keeps (the last ones).
const EVENTS_KEPT: usize = 20;
/// A live run's log lines a report keeps (the last ones).
const LOG_KEPT: usize = 60;

/// Reports: where they go, whether failed live runs file them, and what is being done with one.
#[derive(Resource)]
pub struct Reports {
    /// The folder they go in (relative to where the game runs, as screenshots are).
    pub dir: PathBuf,
    /// A live run that fails files a report by itself.
    pub auto: bool,
    /// With the game's own save, when the game has one (`game.save`).
    pub game_save: bool,
    /// With a screenshot, when the game renders (`render.screenshot`).
    pub screenshot: bool,
    /// Reports to file at the next story frame: (id, note, by).
    queued: Vec<(String, String, String)>,
    /// A report to put back at the next story frame: (id, the game's save too, replay after).
    loading: Option<(String, bool, u32)>,
    /// A report whose game save is loading: (id, replay after).
    awaiting_game: Option<(String, u32)>,
    loaded_seen: MessageCursor<engine_world::GameLoaded>,
    /// This session's failures filed, by what failed: the report's id.
    filed: HashMap<String, String>,
    /// The move that failed, being played again.
    pub replay: Option<Replay>,
    /// The last replay played out (its rate).
    pub finished: Option<Replay>,
    /// The last report filed or loaded, and what happened.
    pub last: Option<String>,
    pub said: Vec<String>,
    /// Changes whenever a report is filed, loaded or replayed.
    pub version: u64,
}

impl Default for Reports {
    fn default() -> Self {
        Self {
            dir: PathBuf::from("reports"),
            auto: false,
            game_save: true,
            screenshot: true,
            queued: Vec::new(),
            loading: None,
            awaiting_game: None,
            loaded_seen: MessageCursor::default(),
            filed: HashMap::new(),
            replay: None,
            finished: None,
            last: None,
            said: Vec::new(),
            version: 0,
        }
    }
}

impl Reports {
    fn say(&mut self, line: impl Into<String>) {
        let line = line.into();
        tracing::info!(target: "story.report", "{line}");
        self.said.push(line);
        if self.said.len() > 40 {
            self.said.remove(0);
        }
        self.version += 1;
    }
}

/// The move that failed, played again from the story as it was when it began.
#[derive(Clone, Debug)]
pub struct Replay {
    pub id: String,
    pub quest: String,
    /// The way's moves (the live run goes on from the move the story is at).
    pub moves: Vec<String>,
    /// The move that failed, and how (kind, why).
    pub failed_move: String,
    pub failure: Option<(String, String)>,
    pub times: u32,
    pub speed: f64,
    story: Json,
    position: Option<DVec3>,
    /// Each try: how it ended.
    pub tries: Vec<Tried>,
    playing: bool,
}

/// One replay of a failed move.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Tried {
    /// It failed the way the report says (the same kind, on the same move).
    pub same: bool,
    /// How it failed, if it did.
    pub failure: Option<(String, String)>,
    /// How it ended otherwise.
    pub ended: Option<String>,
    /// The move it was on when it stopped.
    pub on: String,
}

impl Replay {
    /// How often it failed the same way, of the tries played.
    pub fn rate(&self) -> (usize, usize) {
        (
            self.tries.iter().filter(|t| t.same).count(),
            self.tries.len(),
        )
    }

    pub fn to_json(&self) -> Json {
        let (same, of) = self.rate();
        json!({
            "id": self.id,
            "quest": self.quest,
            "move": self.failed_move,
            "failure": self.failure.as_ref().map(|(k, w)| json!({"kind": k, "why": w})),
            "times": self.times,
            "tries": self.tries,
            "reproduced": same,
            "of": of,
            "playing": self.playing,
        })
    }
}

fn has_api(world: &World, name: &str) -> bool {
    world
        .get_resource::<ApiRegistry>()
        .is_some_and(|r| r.get(name).is_some())
}

// ------------------------------------------------------------------------------- ids

/// UTC date and time of `secs` since 1970: (year, month, day, hour, minute, second).
fn civil(secs: u64) -> (i64, u32, u32, u32, u32, u32) {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (
        y,
        m,
        d,
        (rem / 3600) as u32,
        (rem % 3600 / 60) as u32,
        (rem % 60) as u32,
    )
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// A few words of `text` for a folder name: lowercase letters and digits, joined by dashes.
fn slug(text: &str) -> String {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(6)
        .map(str::to_lowercase)
        .collect();
    let s = words.join("-");
    let s: String = s.chars().take(40).collect();
    if s.is_empty() { "report".into() } else { s }
}

/// A new report's id: when (UTC) and what, unique in `dir`.
fn new_id(dir: &Path, what: &str, taken: &[String]) -> String {
    let (y, mo, d, h, mi, s) = civil(now_secs());
    let base = format!("{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}-{}", slug(what));
    let mut id = base.clone();
    let mut n = 2;
    while dir.join(&id).exists() || taken.contains(&id) {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

// ------------------------------------------------------------------------------- filing

/// What the live run failed at, as a key that is the same each time it fails so.
fn failure_key(run: &LiveRun) -> Option<String> {
    let (kind, why) = run.failure.as_ref()?;
    // The why's numbers (seconds waited) differ from run to run.
    let why: String = why.chars().filter(|c| !c.is_ascii_digit()).collect();
    Some(format!("{}|{}|{kind}|{why}", run.quest, failed_move(run)))
}

/// The move a live run was making (or was to make) when it stopped.
fn failed_move(run: &LiveRun) -> String {
    run.moves.get(run.next).cloned().unwrap_or_default()
}

/// Queues a report (filed at the next story frame, outside any script): its id.
pub fn queue(world: &mut World, note: &str, by: &str) -> String {
    let mut r = world.get_resource_or_insert_with(Reports::default);
    let taken: Vec<String> = r.queued.iter().map(|q| q.0.clone()).collect();
    let id = new_id(&r.dir, note, &taken);
    r.queued
        .push((id.clone(), note.to_string(), by.to_string()));
    id
}

/// Files report `id` now: its folder and what went in it.
pub fn file(world: &mut World, id: &str, note: &str, by: &str) -> Result<Json, String> {
    let (dir, want_save, want_shot) = {
        let r = world.get_resource_or_insert_with(Reports::default);
        (r.dir.join(id), r.game_save, r.screenshot)
    };
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut report = snapshot(world);
    report["id"] = json!(id);
    report["note"] = json!(note);
    report["by"] = json!(by);
    report["seen"] = json!(1);
    let mut files = vec![REPORT_FILE.to_string(), STORY_FILE.to_string()];
    // The story's own state: loadable without the game's save.
    let me = player(world);
    let position = me.and_then(|p| world.get::<Transform>(p).map(|t| t.translation));
    let mut story = json!({
        "version": VERSION,
        "state": crate::quest_play::save_state(world),
        "position": position.map(|p| p.to_array()),
    });
    if let Some(run) = world.get_resource::<LiveRun>()
        && let Some((state, at)) = run.move_start.clone()
    {
        story["move_start"] = json!({"state": state, "position": at.map(|p| p.to_array())});
    }
    write_json(&dir.join(STORY_FILE), &story)?;
    if want_shot && has_api(world, "render.screenshot") {
        let path = dir.join(SHOT_FILE);
        match call_api(
            world,
            "render.screenshot",
            json!({"path": path.to_string_lossy()}),
        ) {
            Ok(_) => {
                report["screenshot"] = json!(SHOT_FILE);
                files.push(SHOT_FILE.into());
            }
            Err(e) => report["screenshot_failed"] = json!(e),
        }
    }
    if want_save && has_api(world, "game.save") {
        let slot = format!("report {id}");
        match call_api(world, "game.save", json!({"slot": slot})) {
            Ok(r) => report["game_save"] = json!({"slot": slot, "dir": r["dir"]}),
            Err(e) => report["game_save_failed"] = json!(e),
        }
    }
    report["files"] = json!(files);
    write_json(&dir.join(REPORT_FILE), &report)?;
    Ok(json!({"id": id, "dir": dir.to_string_lossy(), "files": files}))
}

fn write_json(path: &Path, v: &Json) -> Result<(), String> {
    let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

fn read_json(path: &Path) -> Result<Json, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Everything a report says about now (without its id, note and files).
pub fn snapshot(world: &mut World) -> Json {
    let (y, mo, d, h, mi, s) = civil(now_secs());
    let mut out = json!({
        "version": VERSION,
        "when": format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02} UTC"),
        "build": option_env!("ENGINE_COMMIT").or(option_env!("GITHUB_SHA")).unwrap_or(env!("CARGO_PKG_VERSION")),
        "game": std::env::current_exe().ok().and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned())),
    });
    out["where"] = where_now(world);
    out["people"] = json!(people_near(world));
    if let Some(c) = world.get_resource::<engine_world::GameClock>() {
        out["clock"] = json!({"hour": (c.hour() * 100.0).round() / 100.0, "day": c.day(), "seconds": c.seconds});
    }
    if let Some(l) = world.get_resource::<crate::translate::Language>() {
        out["language"] = json!(if l.lang.is_empty() {
            "as written"
        } else {
            l.lang.as_str()
        });
    }
    // The quests going: where each is and its objectives (not every stage's text).
    let going: Vec<Json> = crate::story::describe_quests(world)
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|x| x["state"] != "inactive")
                .map(|x| {
                    json!({
                        "id": x["id"], "state": x["state"], "active": x["active"],
                        "passed": x["passed"], "objectives": x["objectives"],
                        "roles": x["roles"],
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    out["quests"] = json!(going);
    if let Some(runs) = world.get_resource::<crate::story::StoryRuns>() {
        let open: Vec<&crate::story::RunInfo> = runs.runs.iter().filter(|r| !r.done).collect();
        out["conversations"] = json!(open);
    }
    if let Some(log) = world.get_resource::<crate::quest_do::StageLog>() {
        let n = log.lines.len().saturating_sub(EVENTS_KEPT);
        out["events"] = json!(log.lines.iter().skip(n).collect::<Vec<_>>());
    }
    if let Ok(e) = call_api(world, "script.errors", json!({}))
        && let Some(a) = e.as_array()
    {
        let n = a.len().saturating_sub(EVENTS_KEPT);
        out["script_errors"] = json!(a[n..].to_vec());
    }
    if let Some(run) = world.get_resource::<LiveRun>() {
        let mut j = run.to_json();
        if let Some(log) = j["log"].as_array().cloned() {
            let n = log.len().saturating_sub(LOG_KEPT);
            j["log"] = json!(log[n..].to_vec());
        }
        j["failed_move"] = json!(failed_move(run));
        out["live"] = j;
    }
    if let Some(f) = world.get_resource::<crate::film::Filming>() {
        let s = f.to_json();
        out["film"] = json!({
            "name": s["name"], "part": s["part"], "failure": s["failure"],
            "shot": f.shot_now(),
        });
    }
    out
}

/// Where the player stands (feet), faces, and is (the places round them), and what the camera
/// sees from where.
fn where_now(world: &mut World) -> Json {
    let mut out = json!({});
    let Some(p) = player(world) else {
        return json!({"player": null});
    };
    let feet = feet_of(world, p);
    let pose = crate::cutscene::world_pose(world, p);
    out["feet"] = json!(feet.map(|f| round3(f.to_array())));
    out["position"] = json!(pose.map(|t| round3(t.translation.to_array())));
    if let Some(t) = pose {
        let f = t.rotation * engine_core::math::Vec3::NEG_Z;
        out["facing"] = json!([round2(f64::from(f.x)), round2(f64::from(f.z))]);
    }
    // The places the story has them in (rooms and places' radii).
    if let Some(w) = world.get_resource::<StoryWorld>() {
        out["places"] = json!(w.inside);
    }
    let mut cams = world.query::<(Entity, &engine_render::Camera)>();
    let cam = cams
        .iter(world)
        .filter(|(_, c)| c.active)
        .max_by_key(|(_, c)| c.order)
        .map(|(e, _)| e);
    if let Some(t) = cam.and_then(|c| crate::cutscene::world_pose(world, c)) {
        let f = t.rotation * engine_core::math::Vec3::NEG_Z;
        out["camera"] = json!({
            "at": round3(t.translation.to_array()),
            "looking": [round2(f64::from(f.x)), round2(f64::from(f.y)), round2(f64::from(f.z))],
        });
    }
    out
}

fn round3(a: [f64; 3]) -> [f64; 3] {
    a.map(|x| (x * 1000.0).round() / 1000.0)
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// The people within [`NEAR_M`] of the player, nearest first: name, feet, how far, and what
/// they are to the story (talks, a quest brought them, walks with a controller).
fn people_near(world: &mut World) -> Vec<Json> {
    let Some(p) = player(world) else {
        return Vec::new();
    };
    let Some(me) = feet_of(world, p) else {
        return Vec::new();
    };
    let mut q = world.query_filtered::<(Entity, &Name), Or<(
        With<crate::quest_world::Talk>,
        With<crate::quest_do::QuestSpawned>,
        With<engine_world::physics::CharacterController>,
    )>>();
    let found: Vec<(Entity, String)> = q
        .iter(world)
        .filter(|(e, _)| *e != p)
        .map(|(e, n)| (e, n.as_str().to_string()))
        .collect();
    let mut out: Vec<(f64, Json)> = found
        .into_iter()
        .filter_map(|(e, name)| {
            let at = feet_of(world, e)?;
            let d = at.distance(me);
            if d > NEAR_M {
                return None;
            }
            let mut what = Vec::new();
            if world.get::<crate::quest_world::Talk>(e).is_some() {
                what.push("talks".to_string());
            }
            if let Some(s) = world.get::<crate::quest_do::QuestSpawned>(e) {
                what.push(format!("brought by {}", s.quest));
            }
            if world
                .get::<engine_world::physics::CharacterController>(e)
                .is_some()
            {
                what.push("walks".to_string());
            }
            Some((
                d,
                json!({"name": name, "feet": round3(at.to_array()), "m": round2(d), "is": what}),
            ))
        })
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|x| x.1).collect()
}

// ------------------------------------------------------------------------------- reading

/// The reports in the folder, newest first: id, note, by, quest, failure, seen.
pub fn list(world: &mut World) -> Vec<Json> {
    let dir = world
        .get_resource_or_insert_with(Reports::default)
        .dir
        .clone();
    let mut out: Vec<Json> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let r = read_json(&e.path().join(REPORT_FILE)).ok()?;
            Some(json!({
                "id": r["id"],
                "when": r["when"],
                "note": r["note"],
                "by": r["by"],
                "seen": r["seen"],
                "quest": r["live"]["quest"],
                "move": r["live"]["failed_move"],
                "failure": r["live"]["failure"],
                "game_save": r["game_save"]["slot"],
                "screenshot": r["screenshot"],
                "where": r["where"]["places"],
            }))
        })
        .collect();
    out.sort_by(|a, b| b["id"].as_str().cmp(&a["id"].as_str()));
    out
}

/// Report `id` (its report.json).
pub fn read(world: &mut World, id: &str) -> Result<Json, String> {
    let dir = world
        .get_resource_or_insert_with(Reports::default)
        .dir
        .clone();
    read_json(&dir.join(id).join(REPORT_FILE))
}

// ------------------------------------------------------------------------------- loading

/// The story as the report has it (or as it was when its failed move began), and where the
/// player stood then.
fn story_of(dir: &Path, at_move: bool) -> Result<(Json, Option<DVec3>), String> {
    let s = read_json(&dir.join(STORY_FILE))?;
    let src = if at_move && s["move_start"].is_object() {
        &s["move_start"]
    } else {
        &s
    };
    let pos = src["position"].as_array().and_then(|a| {
        let v: Vec<f64> = a.iter().filter_map(Json::as_f64).collect();
        (v.len() == 3).then(|| DVec3::new(v[0], v[1], v[2]))
    });
    Ok((src["state"].clone(), pos))
}

/// Puts the story back as `state`, the player where they stood.
fn restore(world: &mut World, state: &Json, position: Option<DVec3>) -> Result<(), String> {
    crate::live::stop(world);
    crate::quest_play::load_state(world, state)?;
    if let Some(mut b) = world.get_resource_mut::<crate::story::QuestBook>() {
        b.clear_mirror();
    }
    if let Some(at) = position {
        crate::quest_play::teleport_player(world, at);
    }
    Ok(())
}

/// Loads report `id` now: the game's save (`game`, when it has one: the rest waits for it to
/// load), else the story's state, the player where they stood and the clock moved on to the
/// hour it was. `replay` > 0 plays its failed move again that often once it is back.
fn load(world: &mut World, id: &str, game: bool, replay: u32) -> Result<String, String> {
    let dir = world
        .get_resource_or_insert_with(Reports::default)
        .dir
        .join(id);
    let report = read_json(&dir.join(REPORT_FILE))?;
    if game
        && let Some(slot) = report["game_save"]["slot"].as_str()
        && has_api(world, "game.load")
    {
        call_api(world, "game.load", json!({"slot": slot}))?;
        let mut r = world.resource_mut::<Reports>();
        r.awaiting_game = Some((id.to_string(), replay));
        return Ok(format!("loading the game's save \"{slot}\""));
    }
    let (state, at) = story_of(&dir, false)?;
    restore(world, &state, at)?;
    let mut said = format!("the story put back as report {id} has it");
    if let Some(h) = report["clock"]["hour"].as_f64()
        && let Some(ahead) = world
            .get_resource::<engine_world::GameClock>()
            .map(|c| c.hours_until(h))
        && (0.02..12.0).contains(&ahead)
    {
        crate::quest_world::wait_hours(world, ahead);
        said.push_str(&format!(", the clock moved on {ahead:.1} h to its hour"));
    }
    if replay > 0 {
        start_replay(world, id, replay, None)?;
        said.push_str(&format!(", its failed move played again {replay}×"));
    }
    Ok(said)
}

/// Plays report `id`'s failed move again `times` times from the story as it was when that move
/// began.
pub fn start_replay(
    world: &mut World,
    id: &str,
    times: u32,
    speed: Option<f64>,
) -> Result<(), String> {
    let dir = world
        .get_resource_or_insert_with(Reports::default)
        .dir
        .join(id);
    let report = read_json(&dir.join(REPORT_FILE))?;
    let live = &report["live"];
    let quest = live["quest"]
        .as_str()
        .filter(|q| !q.is_empty())
        .ok_or("the report has no live run to play again")?
        .to_string();
    let moves: Vec<String> = live["moves"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|m| m.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let failure = live["failure"]["kind"].as_str().map(|k| {
        (
            k.to_string(),
            live["failure"]["why"].as_str().unwrap_or("").to_string(),
        )
    });
    let (story, position) = story_of(&dir, true)?;
    let speed = speed.or(live["speed"].as_f64()).unwrap_or(1.0);
    let mut r = world.resource_mut::<Reports>();
    r.replay = Some(Replay {
        id: id.into(),
        quest,
        moves,
        failed_move: live["failed_move"].as_str().unwrap_or("").into(),
        failure,
        times: times.clamp(1, 50),
        speed,
        story,
        position,
        tries: Vec::new(),
        playing: false,
    });
    r.say(format!("{id}: its failed move played again {times}×"));
    Ok(())
}

// ------------------------------------------------------------------------------- frame

/// Each story frame (after the live run's): files what is queued and failed live runs' reports,
/// loads a report, and plays replays.
pub(crate) fn step(world: &mut World) {
    let Some(mut r) = world.remove_resource::<Reports>() else {
        return;
    };
    let queued = std::mem::take(&mut r.queued);
    let loading = r.loading.take();
    world.insert_resource(r);
    for (id, note, by) in queued {
        let said = match file(world, &id, &note, &by) {
            Ok(_) => format!("filed {id}"),
            Err(e) => format!("{id} wasn't filed: {e}"),
        };
        let mut r = world.resource_mut::<Reports>();
        r.last = Some(id);
        r.say(said);
    }
    if let Some((id, game, replay)) = loading {
        let said = match load(world, &id, game, replay) {
            Ok(s) => s,
            Err(e) => format!("{id} wouldn't load: {e}"),
        };
        let mut r = world.resource_mut::<Reports>();
        r.last = Some(id);
        r.say(said);
    }
    game_loaded(world);
    if world.resource::<Reports>().replay.is_some() {
        replay_frame(world);
    } else {
        auto_file(world);
    }
}

/// A report's game save loaded: then its replay.
fn game_loaded(world: &mut World) {
    let Some((id, replay)) = world.resource::<Reports>().awaiting_game.clone() else {
        return;
    };
    if !world.contains_resource::<Messages<engine_world::GameLoaded>>() {
        return;
    }
    let mut cursor = std::mem::take(&mut world.resource_mut::<Reports>().loaded_seen);
    let done: Vec<engine_world::GameLoaded> = cursor
        .read(world.resource::<Messages<engine_world::GameLoaded>>())
        .cloned()
        .collect();
    world.resource_mut::<Reports>().loaded_seen = cursor;
    let Some(ev) = done.into_iter().last() else {
        return;
    };
    let mut said = match &ev.result {
        Ok(()) => format!("{id}: the game's save loaded"),
        Err(e) => format!("{id}: the game's save didn't load: {e}"),
    };
    world.resource_mut::<Reports>().awaiting_game = None;
    if replay > 0 && ev.result.is_ok() {
        match start_replay(world, &id, replay, None) {
            Ok(()) => said.push_str(&format!(", its failed move played again {replay}×")),
            Err(e) => said.push_str(&format!(", no replay: {e}")),
        }
    }
    world.resource_mut::<Reports>().say(said);
}

/// A live run that failed files its report (once a failure a session; again: seen again).
fn auto_file(world: &mut World) {
    if !world.resource::<Reports>().auto {
        return;
    }
    let Some((key, quest, why)) = world.get_resource::<LiveRun>().and_then(|run| {
        if run.filed.is_some() {
            return None;
        }
        let key = failure_key(run)?;
        let (kind, why) = run.failure.clone()?;
        Some((key, run.quest.clone(), format!("{kind}: {why}")))
    }) else {
        return;
    };
    let known = world.resource::<Reports>().filed.get(&key).cloned();
    let id = match known {
        Some(id) => {
            // Seen again: counted in the report that has it.
            let dir = world.resource::<Reports>().dir.join(&id).join(REPORT_FILE);
            if let Ok(mut rep) = read_json(&dir) {
                rep["seen"] = json!(rep["seen"].as_u64().unwrap_or(1) + 1);
                let _ = write_json(&dir, &rep);
            }
            world
                .resource_mut::<Reports>()
                .say(format!("{id} seen again ({quest})"));
            id
        }
        None => {
            let note = format!("{quest} failed: {why}");
            let id = {
                let r = world.resource::<Reports>();
                new_id(&r.dir, &note, &[])
            };
            let said = match file(world, &id, &note, "live") {
                Ok(_) => format!("filed {id}"),
                Err(e) => format!("{id} wasn't filed: {e}"),
            };
            let mut r = world.resource_mut::<Reports>();
            r.filed.insert(key, id.clone());
            r.last = Some(id.clone());
            r.say(said);
            id
        }
    };
    if let Some(mut run) = world.get_resource_mut::<LiveRun>() {
        run.filed = Some(id);
    }
}

/// A replay's frame: a try begun (the story put back as the failed move began, the live run
/// started), or a try over (how it ended noted; the next begun, or the rate said).
fn replay_frame(world: &mut World) {
    let Some(mut rp) = world.resource_mut::<Reports>().replay.take() else {
        return;
    };
    let done = (|| {
        if !rp.playing {
            if rp.tries.len() >= rp.times as usize {
                return true;
            }
            if let Err(e) = restore(world, &rp.story, rp.position) {
                world
                    .resource_mut::<Reports>()
                    .say(format!("{}: can't put the story back: {e}", rp.id));
                return true;
            }
            if let Err(e) = crate::live::start(world, &rp.quest, rp.moves.clone(), rp.speed, false)
            {
                world
                    .resource_mut::<Reports>()
                    .say(format!("{}: can't play it again: {e}", rp.id));
                return true;
            }
            rp.playing = true;
            return false;
        }
        let Some(run) = world.get_resource::<LiveRun>() else {
            return true;
        };
        if run.playing {
            return false;
        }
        let on = failed_move(run);
        let failure = run.failure.clone();
        let same = match (&failure, &rp.failure) {
            (Some((k, _)), Some((want, _))) => *k == *want && on == rp.failed_move,
            _ => false,
        };
        rp.tries.push(Tried {
            same,
            failure,
            ended: run.ended.clone(),
            on,
        });
        // Its failure is the replay's to count, not one to file.
        if let Some(mut run) = world.get_resource_mut::<LiveRun>() {
            run.filed = Some(rp.id.clone());
        }
        rp.playing = false;
        let n = rp.tries.len();
        let line = format!(
            "{}: try {n} of {}: {}",
            rp.id,
            rp.times,
            match &rp.tries[n - 1] {
                Tried { same: true, .. } => "failed again the same way".to_string(),
                Tried {
                    failure: Some((k, w)),
                    ..
                } => format!("failed otherwise ({k}: {w})"),
                Tried { ended, .. } =>
                    format!("went through ({})", ended.as_deref().unwrap_or("stopped")),
            }
        );
        world.resource_mut::<Reports>().say(line);
        n >= rp.times as usize
    })();
    let mut r = world.resource_mut::<Reports>();
    r.version += 1;
    if done {
        rp.playing = false;
        let (same, of) = rp.rate();
        r.say(format!(
            "{}: reproduced {same} of {of} (the move \"{}\")",
            rp.id, rp.failed_move
        ));
        r.last = Some(rp.id.clone());
        // Kept for its rate; a replay over no longer holds auto-filing off.
        r.finished = Some(rp);
    } else {
        r.replay = Some(rp);
    }
}

// ------------------------------------------------------------------------------- api

/// `story.report`'s status: the settings, what was said, the replay going and the last one's
/// rate.
fn status(world: &mut World) -> Json {
    let count = list(world).len();
    let r = world.resource::<Reports>();
    let n = r.said.len().saturating_sub(10);
    json!({
        "dir": r.dir.to_string_lossy(),
        "auto": r.auto,
        "game_save": r.game_save,
        "screenshot": r.screenshot,
        "last": r.last,
        "said": r.said[n..].to_vec(),
        "replay": r.replay.as_ref().map(Replay::to_json),
        "finished": r.finished.as_ref().map(Replay::to_json),
        "reports": count,
        "version": r.version,
    })
}

fn api(world: &mut World, args: &Json) -> Result<Json, String> {
    {
        let mut r = world.get_resource_or_insert_with(Reports::default);
        if let Some(d) = args["dir"].as_str() {
            r.dir = d.into();
        }
        if let Some(a) = args["auto"].as_bool() {
            r.auto = a;
        }
        if let Some(a) = args["game_save"].as_bool() {
            r.game_save = a;
        }
        if let Some(a) = args["screenshot"].as_bool() {
            r.screenshot = a;
        }
    }
    if let Some(note) = args["note"].as_str() {
        let by = args["by"].as_str().unwrap_or("player");
        let id = queue(world, note, by);
        let dir = world.resource::<Reports>().dir.join(&id);
        return Ok(json!({"queued": id, "dir": dir.to_string_lossy()}));
    }
    if args["list"].as_bool() == Some(true) {
        return Ok(json!({"reports": list(world)}));
    }
    if let Some(id) = args["read"].as_str() {
        return read(world, id);
    }
    if let Some(id) = args["load"].as_str() {
        read(world, id)?;
        let game = args["game"].as_bool().unwrap_or(true);
        let times = args["times"].as_u64().unwrap_or(0) as u32;
        world.resource_mut::<Reports>().loading = Some((id.to_string(), game, times));
        return Ok(json!({"loading": id}));
    }
    if let Some(id) = args["replay"].as_str() {
        let times = args["times"].as_u64().unwrap_or(3) as u32;
        start_replay(world, id, times, args["speed"].as_f64())?;
        return Ok(json!({"replaying": id, "times": times}));
    }
    if args["stop"].as_bool() == Some(true) {
        let stopped = world.resource_mut::<Reports>().replay.take();
        if let Some(mut rp) = stopped {
            crate::live::stop(world);
            rp.playing = false;
            let mut r = world.resource_mut::<Reports>();
            r.say(format!("{}: replay stopped", rp.id));
            r.finished = Some(rp);
        }
    }
    Ok(status(world))
}

/// The console's `report` and `reports`.
pub(crate) fn console(world: &mut World, cmd: &str, args: &[&str]) -> Result<String, String> {
    if cmd == "reports" {
        let all = list(world);
        if all.is_empty() {
            let dir = world.resource::<Reports>().dir.display().to_string();
            return Ok(format!("no reports in {dir}"));
        }
        return Ok(all
            .iter()
            .take(12)
            .map(|r| {
                format!(
                    "{}  {}{}",
                    r["id"].as_str().unwrap_or(""),
                    r["note"].as_str().unwrap_or(""),
                    match r["seen"].as_u64() {
                        Some(n) if n > 1 => format!(" (seen {n}×)"),
                        _ => String::new(),
                    }
                )
            })
            .collect::<Vec<_>>()
            .join("\n"));
    }
    match args.first().copied() {
        None => {
            let s = status(world);
            Ok(format!(
                "reports in {} ({}): auto {}, last {}",
                s["dir"].as_str().unwrap_or(""),
                s["reports"],
                if s["auto"] == json!(true) {
                    "on"
                } else {
                    "off"
                },
                s["last"].as_str().unwrap_or("none")
            ))
        }
        Some("auto") => {
            let on = args.get(1).is_none_or(|a| *a != "off");
            api(world, &json!({"auto": on}))?;
            Ok(format!(
                "a live run that fails files a report: {}",
                if on { "on" } else { "off" }
            ))
        }
        Some("load") => {
            let id = args.get(1).ok_or("report load <id> [story]")?;
            let game = args.get(2).is_none_or(|a| *a != "story");
            api(world, &json!({"load": id, "game": game}))?;
            Ok(format!("loading {id}"))
        }
        Some("replay") => {
            let id = args.get(1).ok_or("report replay <id> [times]")?;
            let times: u64 = args.get(2).and_then(|n| n.parse().ok()).unwrap_or(3);
            api(world, &json!({"replay": id, "times": times}))?;
            Ok(format!("playing {id}'s failed move again {times}×"))
        }
        Some(_) => {
            let note = args.join(" ");
            let r = api(world, &json!({"note": note}))?;
            Ok(format!(
                "filing {} (next frame)",
                r["dir"].as_str().unwrap_or("")
            ))
        }
    }
}

pub(crate) fn register(app: &mut engine_core::App) {
    app.init_resource::<Reports>();
    app.register_api(
        "story.report",
        "Bug reports that carry a save. {note} files one (where the player is, who is near, the \
         clock, quests, conversations, events, errors, a live run's log; a screenshot, the \
         game's save and the story's state) into reports/<when>-<what>/. {list: true}; {read: \
         id}; {load: id, game: true, times: 0} puts it back (the game's save, else the \
         story's, the player where they stood) and plays its failed move again `times` times; \
         {replay: id, times: 3, speed} plays a live run's failed move again from the story as it \
         was when the move began and counts how often it fails the same way; {stop: true}. \
         Settings: {dir, auto (a failed live run files one), game_save, screenshot}. {}: status.",
        r#"{"note": "Wenna's talk never ends"}"#,
        |world, args| api(world, &args),
    );
}
