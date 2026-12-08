//! Playing a quest live (scripting-research.md §34): one way through a quest that the planner
//! found, played in the running game at real speed, the way a player would play it, for the
//! RPG's film and for testers.
//!
//! The planner ([`crate::quest_play`]) knows every way through a quest as moves (a stage's exit)
//! made of acts (a fact set, a walk, someone dying); it plays them by setting facts and
//! teleporting. Here each move becomes a plan when it comes up, against the world as it is then
//! (Eidos-Montréal's explicit plans: a target and what to do there):
//!
//! * a walk is walked: the player's `MoveIntent` as if the stick were pushed (The Division's
//!   client bots), else a stand-in glide; stuck for a few seconds, the player is put there;
//! * a fact comes from where the files set it: a conversation (walk to whoever owns it, talk,
//!   and pick the options the walker ([`crate::walk`]) finds set it), a prop's script (walk to
//!   it and use it, an `Interact` as if the key were pressed), else the objective's marker (go
//!   there and use what is there); only then is it set by hand, and the log says so;
//! * someone a scene is about dies in their scene (waited for); anyone else dies at once
//!   (`rpg.kill`, a stand-in for the fight);
//! * scenes are waited out: the player walks into earshot or to where a scene waits, and the
//!   options a scene offers are picked by the walker for what the move needs;
//! * lines are read at reading pace and options picked after a moment, so the run can be
//!   filmed (`speed` hurries it).
//!
//! After each move the quest must move on within a time, else the run stops with what went
//! wrong, sorted as The Division sorts its bots' failures: the story (the quest didn't move on),
//! the world (someone or something isn't there), or the player (it couldn't get there or start
//! a conversation).

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use bevy_ecs::message::Messages;
use bevy_ecs::prelude::*;
use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::{Name, Time, Transform};
use engine_core::registry::{ApiRegistry, call_api};
use engine_world::locomotion::MoveIntent;
use engine_world::{DamageEvent, DamageKind, Interact};
use serde::Serialize;
use serde_json::{Value as Json, json};

use crate::quest_play::{Act, act, moves_at, put_player, resolve, where_now};
use crate::quest_world::{StoryEvent, StoryWorld, Talk, player, pos_of, push_event};
use crate::story::{Compiled, QuestBook, QuestState, RunInfo, StoryFacts, StoryRuns, cast};

/// How close counts as there, meters.
const NEAR_M: f64 = 1.6;
/// Talking distance: the conversation starts from here.
const TALK_M: f64 = 2.0;
/// A stand-in walk's pace (no movement module), meters a second.
const GLIDE_MPS: f64 = 1.5;
/// The stick pushed this far: a walk, not a run.
const WALK_STICK: f32 = 0.45;
/// At this speed or more a run is hurried: the player runs instead of walking.
const HURRY: f64 = 4.0;
/// No nearer than this after so many seconds: stuck (put there).
const STUCK_SECS: f64 = 4.0;
/// Farther than this: the film cuts (put there).
const FAR_M: f64 = 90.0;
/// Seconds the quest has to move on after a move is done (scenes can hold it).
const MOVE_SECS: f64 = 60.0;
/// Seconds a step may take before the run gives up on it.
const STEP_SECS: f64 = 150.0;
/// Seconds before an option is picked (read, then chosen).
const PICK_SECS: f64 = 1.4;
/// How long a killing blow may take to kill before the death is stood in for.
const BLOW_SECS: f64 = 2.0;
/// A conversation the player is in that shows the same thing this long (run seconds at speed one)
/// is pushed on once (the line closed under it, the last option picked); this long again and it
/// is ended and the move fails, instead of the run waiting on it for ever.
const STALL_SECS: f64 = 45.0;

/// One line of what a live run did.
#[derive(Clone, Debug, Serialize)]
pub struct LiveLog {
    /// Game seconds since it began.
    pub t: f64,
    /// "move", "step", "pick", "ok", "note", "fail" or "end".
    pub kind: &'static str,
    pub text: String,
}

/// A pick in a conversation: the option (from 1) and how its check goes.
type Pick = (usize, Option<bool>);

/// One thing to do (a node of the plan).
#[derive(Clone, Debug)]
enum Step {
    /// Walk to someone, something, a place or a role.
    Go { target: String, near: f64 },
    /// Talk to `owner`: their own conversation (`Talk`), or `path`/`node` started directly.
    Talk {
        owner: String,
        path: String,
        node: String,
        picks: Vec<Pick>,
        direct: bool,
    },
    /// Use it (as if the key were pressed beside it).
    Use { target: String },
    /// They die at once (a stand-in for the fight).
    Kill { target: String },
    /// They die in their scene: wait.
    WaitDead { target: String },
    /// Wait for a fact; set it by hand after `secs` when `set`, else fail.
    WaitFact {
        name: String,
        value: Json,
        secs: f64,
        set: bool,
    },
    /// Wait for someone else to make it happen (NPC AI's errands: `searched`, `found`, `ask`);
    /// after `secs`, it is said to have happened, as a stand-in.
    WaitEvent { ev: StoryEvent, secs: f64 },
    /// The planner's act, done at once (a stage set, time passing).
    Do(Act),
}

impl Step {
    fn describe(&self) -> String {
        match self {
            Step::Go { target, .. } => format!("go to {target}"),
            Step::Talk {
                owner,
                node,
                direct,
                ..
            } => {
                if *direct {
                    format!("talk to {owner} ({node})")
                } else {
                    format!("talk to {owner}")
                }
            }
            Step::Use { target } => format!("use {target}"),
            Step::Kill { target } => format!("{target} dies"),
            Step::WaitDead { target } => format!("wait for {target} to die in their scene"),
            Step::WaitFact { name, .. } => format!("wait for ${name}"),
            Step::WaitEvent { ev, .. } => format!("wait for {}", event_label(ev)),
            Step::Do(a) => a.describe(),
        }
    }
}

/// How a step goes this frame.
enum Going {
    On,
    Done,
    /// Failed: the kind ("story", "world", "player") and why.
    Failed(&'static str, String),
}

/// The move the player's character makes this fixed step (none: the player's own input).
#[derive(Resource, Default, Clone, Copy)]
pub struct LiveDrive {
    pub dir: Option<Vec3>,
    /// Running (a hurried run: a sweep's ways, not a film's).
    pub sprint: bool,
}

/// Where a quest is: its state, the stages it is in, the stages it passed.
type QuestAt = (QuestState, Vec<String>, Vec<String>);

/// A talk just started: whose, its picks, the conversations there were before it, and the one
/// it turned out to be.
type TalkStarted = (String, Vec<Pick>, HashSet<u64>, Option<u64>);

/// The quest being played live.
#[derive(Resource, Default)]
pub struct LiveRun {
    pub quest: String,
    /// The way: the planner's moves by label.
    pub moves: Vec<String>,
    /// The next move.
    pub next: usize,
    pub playing: bool,
    pub speed: f64,
    /// The quest is offered in conversation and not started yet: its first move starts it.
    pub offered: bool,
    pub log: Vec<LiveLog>,
    /// Game seconds since it began.
    pub clock: f64,
    /// Real seconds since it began: reading and picking in a conversation go by these, as a
    /// player's do, since a game may stop its world's time while a conversation is on screen
    /// (the RPG's is modal, and it stops time under a modal screen).
    pub talk_clock: f64,
    /// What stopped it: (the story, the world or the player; why).
    pub failure: Option<(String, String)>,
    /// How the quest ended ("completed", "failed") or "the way is done".
    pub ended: Option<String>,
    /// Changes whenever the log does.
    pub version: u64,
    steps: VecDeque<Step>,
    /// The step being done, when it began, and its own state.
    current: Option<(Step, f64, StepState)>,
    /// The move being made: its label and where the quest was before it.
    making: Option<(String, QuestAt)>,
    /// All steps of the move done: since when it waits for the quest to move on.
    waiting_since: Option<f64>,
    /// Since when the next move isn't open (the quest still passing through stages).
    unopen_since: Option<f64>,
    /// Where the player was, and when, while walking where a scene waits.
    scene_mark: Option<(DVec3, f64)>,
    /// Scenes holding the player: since when, what each waits on, and since when that.
    holds: HashMap<u64, (f64, String, f64)>,
    /// The facts the move needs (scene options are picked for them) and nodes to go through.
    wanted: Vec<(String, Json)>,
    wanted_nodes: Vec<String>,
    /// Picks planned per conversation.
    picks: HashMap<u64, VecDeque<Pick>>,
    /// A talk just started: whose, its picks, the conversations there were before it, and the
    /// one it turned out to be.
    talk: Option<TalkStarted>,
    /// Scenes already looked at for picks.
    scenes_seen: HashSet<u64>,
    /// Places scenes asked the player over to, already noted ("id:place").
    asked_seen: HashSet<String>,
    /// The room a scene asks the player into this frame (`<<wait_near player "tavern.cellar">>`
    /// counts the player there once inside it, however near its middle).
    scene_room: Option<String>,
    /// What a conversation waits on, and since when (to pace picks and reading).
    timers: HashMap<u64, (String, f64)>,
    /// What a conversation the player is in shows, since when, and whether it was pushed on
    /// (to see one stand still: [`STALL_SECS`]).
    stalls: HashMap<u64, (String, f64, bool)>,
    /// The story as the move being made began, and where the player stood (a bug report's
    /// replay starts there).
    pub move_start: Option<(Json, Option<DVec3>)>,
    /// The bug report its failure was filed in (crate::report).
    pub filed: Option<String>,
    /// Who sets which fact, read once when the run begins.
    setters: BTreeMap<String, Vec<(String, u32)>>,
    /// The `.yarn` files read so far.
    yarn: HashMap<String, Compiled>,
    /// Keeping out of sight on this move: a stage watches for the player and being seen isn't
    /// the way (sneak.rs); when that was last looked into.
    pub sneak: Option<Sneak>,
    sneak_looked: Option<f64>,
}

/// A move made out of the watchers' sight: the way round now, and waiting for them to look away.
#[derive(Clone, Debug, Default)]
pub struct Sneak {
    /// The way round from where the player was when it was planned (corners passed dropped).
    pub route: crate::sneak::Route,
    /// The straight line's length then (m).
    pub straight: f64,
    /// Since when it waits for the watchers to look away (run clock), and whether it gave up
    /// waiting and went on in their sight.
    pub held: Option<f64>,
    pub gave_up: bool,
    /// Who it keeps out of sight of.
    pub of: Vec<String>,
    /// They aren't watching yet: the stages the move goes to will set them watching (and the
    /// way's next move goes to these).
    pub ahead: Option<(Vec<String>, Vec<String>)>,
    /// How often it was planned, and how long it waited all told (s).
    pub plans: u32,
    pub waited: f64,
    /// Where it was planned to, when, and where the watchers stood and faced then.
    to: DVec3,
    planned: f64,
    looks: Vec<(DVec3, DVec3)>,
}

/// A step's own state while it goes.
#[derive(Default, Clone, Debug)]
struct StepState {
    /// Where the player was, and when, to see it stuck.
    mark: Option<(DVec3, f64)>,
    /// The conversation the talk started.
    run: Option<u64>,
    /// Tried starting the conversation directly after the key did nothing.
    retried: bool,
    /// The talk was started.
    started: bool,
}

impl LiveRun {
    fn note(&mut self, kind: &'static str, text: impl Into<String>) {
        let text = text.into();
        tracing::info!(target: "story.live", "{kind}: {text}");
        self.log.push(LiveLog {
            t: self.clock,
            kind,
            text,
        });
        if self.log.len() > 400 {
            self.log.remove(0);
        }
        self.version += 1;
    }

    fn fail(&mut self, kind: &'static str, why: String) {
        self.note("fail", format!("{kind}: {why}"));
        self.failure = Some((kind.into(), why));
        self.playing = false;
    }

    /// What it is doing now, for the log and the editor.
    pub fn doing(&self) -> String {
        self.current
            .as_ref()
            .map(|(s, _, _)| s.describe())
            .unwrap_or_default()
    }

    /// What it is doing now, as what and to whom (a role's filling): "go", "fight" (going
    /// for someone it then kills), "talk", "use", "kill", "wait_dead", "wait" or "do".
    pub fn doing_what(&self, world: &World) -> Option<(&'static str, String)> {
        let (s, _, _) = self.current.as_ref()?;
        let kills = |t: &str| matches!(self.steps.front(), Some(Step::Kill { target } | Step::WaitDead { target }) if target == t);
        let who = |n: &str| name_for(world, &self.quest, n);
        Some(match s {
            Step::Go { target, .. } if kills(target) => ("fight", who(target)),
            Step::Go { target, .. } => ("go", who(target)),
            Step::Talk { owner, .. } => ("talk", who(owner)),
            Step::Use { target } => ("use", who(target)),
            Step::Kill { target } => ("kill", who(target)),
            Step::WaitDead { target } => ("wait_dead", who(target)),
            Step::WaitFact { name, .. } => ("wait", name.clone()),
            Step::WaitEvent { ev, .. } => ("wait", ev.kind.clone()),
            Step::Do(_) => ("do", String::new()),
        })
    }

    pub fn to_json(&self) -> Json {
        json!({
            "quest": self.quest,
            "playing": self.playing,
            "speed": self.speed,
            "moves": self.moves,
            "next": self.next,
            "doing": self.doing(),
            "steps_left": self.steps.iter().map(Step::describe).collect::<Vec<_>>(),
            "clock": self.clock,
            "failure": self.failure.as_ref().map(|(k, w)| json!({"kind": k, "why": w})),
            "ended": self.ended,
            "log": self.log,
        })
    }
}

fn has_api(world: &World, name: &str) -> bool {
    world
        .get_resource::<ApiRegistry>()
        .is_some_and(|r| r.get(name).is_some())
}

/// A role's name ("@innkeeper" → who fills it), else the name as given.
fn name_for(world: &World, quest: &str, n: &str) -> String {
    resolve(world, quest, n).map_or_else(|| n.to_string(), |r| r.name)
}

/// Facts equal as the story reads them (true and 1, 2 and 2.0).
fn same(a: &Json, b: &Json) -> bool {
    let truth = |v: &Json| match v {
        Json::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Json::Number(n) => n.as_f64(),
        _ => None,
    };
    match (truth(a), truth(b)) {
        (Some(x), Some(y)) => (x - y).abs() < 1e-9 || (x != 0.0 && y != 0.0 && b.is_boolean()),
        _ => a == b,
    }
}

/// A fact in the world reads as `want`: one nothing has set yet reads as false, as the
/// story's conditions read it (`$a or $b` is false while both are unset).
fn fact_is(world: &World, name: &str, want: &Json) -> bool {
    let have = fact(world, name);
    same(&have, want) || (have.is_null() && matches!(want, Json::Bool(false)))
}

fn fact(world: &World, name: &str) -> Json {
    world
        .get_resource::<StoryFacts>()
        .and_then(|f| f.values.get(name).cloned())
        .unwrap_or(Json::Null)
}

/// `.yarn` paths as the story writes them: no extension, forward slashes.
fn bare(path: &str) -> String {
    path.trim_end_matches(".yarn").replace('\\', "/")
}

/// Whether a conversation under `root` starts quest `quest` (`<<quest start id>>`): a player
/// is offered it by someone, so a live run leaves it to that conversation to start.
pub(crate) fn offered_in_talk(root: &std::path::Path, quest: &str) -> bool {
    // Every layer's dialogue, merged ([`crate::mods`]): a mod may offer it.
    crate::story::find_files(root, "dialogue", "yarn")
        .iter()
        .any(|f| {
            crate::mods::read(root, f).is_ok_and(|t| {
                t.lines().any(|l| {
                    l.split("<<").skip(1).any(|c| {
                        let c = c.split(">>").next().unwrap_or("");
                        let w: Vec<&str> = c.split_whitespace().collect();
                        w.len() == 3 && w[0] == "quest" && w[1] == "start" && w[2] == quest
                    })
                })
            })
        })
}

/// Begins playing `moves` of quest `quest` live (from its start when `restart`). A quest that
/// is offered in conversation (`<<quest start id>>`) is left for that conversation to start,
/// as a player is offered it: its giver is brought in when nobody here could offer it.
pub fn start(
    world: &mut World,
    quest: &str,
    moves: Vec<String>,
    speed: f64,
    restart: bool,
) -> Result<(), String> {
    let root = crate::scripts_root(world);
    world
        .get_resource_or_insert_with(QuestBook::default)
        .reload(&root);
    if world.resource::<QuestBook>().def(quest).is_none() {
        return Err(format!("there is no quest '{quest}'"));
    }
    let offered = offered_in_talk(&root, quest);
    let inactive = world.resource::<QuestBook>().state(quest) == QuestState::Inactive;
    let mut givers = Vec::new();
    if restart {
        let mut b = world.resource_mut::<QuestBook>();
        b.runs.remove(quest);
        b.blocked.remove(quest);
    }
    if offered && (restart || inactive) {
        givers = crate::quest_do::bring_givers(world, quest);
    } else if restart || inactive {
        crate::story::start_quest(world, quest, None)?;
    }
    let game = crate::loose_ends::game_facts(world);
    let report = crate::loose_ends::loose_ends(&root, &game);
    let setters = report
        .facts
        .into_iter()
        .map(|f| (f.name, f.set_by))
        .collect();
    let mut run = LiveRun {
        quest: quest.into(),
        moves,
        playing: true,
        speed: speed.clamp(0.1, 20.0),
        setters,
        offered: offered && (restart || inactive),
        ..Default::default()
    };
    // From where the quest is: the way's moves already behind it are skipped.
    let (_, active, passed) = where_now(world, quest);
    if !restart {
        let here: Vec<&String> = active.iter().chain(&passed).collect();
        while run.next < run.moves.len() {
            let from = run.moves[run.next]
                .split(&[' ', ':'][..])
                .next()
                .unwrap_or("");
            if active.iter().any(|a| a == from) || !here.iter().any(|h| *h == from) {
                break;
            }
            run.next += 1;
        }
    }
    run.note(
        "move",
        format!(
            "playing {quest} live: {} moves (now at {})",
            run.moves.len() - run.next,
            if run.offered {
                "nothing: a conversation offers it".to_string()
            } else {
                active.join(" + ")
            }
        ),
    );
    if !givers.is_empty() {
        run.note(
            "note",
            format!(
                "stand-in: {} brought in to offer it (nobody here could: the quest's own \
                 people for a game without them)",
                givers.join(", ")
            ),
        );
    }
    world.insert_resource(run);
    world.insert_resource(LiveDrive::default());
    Ok(())
}

/// Stops a live run (what it did stays in its log).
pub fn stop(world: &mut World) {
    if let Some(mut r) = world.get_resource_mut::<LiveRun>()
        && r.playing
    {
        r.playing = false;
        r.note("end", "stopped");
    }
    world.insert_resource(LiveDrive::default());
    world.insert_resource(crate::story::StoryPace(1.0));
}

/// The live run, one frame (after the story's own frame).
pub(crate) fn step(world: &mut World) {
    let Some(mut run) = world.remove_resource::<LiveRun>() else {
        return;
    };
    // A hurried run hurries the story's own clock too (scenes' lines and waits).
    let pace = if run.playing && run.speed >= HURRY {
        run.speed
    } else {
        1.0
    };
    if world
        .get_resource::<crate::story::StoryPace>()
        .is_none_or(|p| p.0 != pace)
    {
        world.insert_resource(crate::story::StoryPace(pace));
    }
    if run.playing {
        world.insert_resource(LiveDrive::default());
        let (dt, real) = world
            .get_resource::<Time>()
            .map(|t| (t.delta_secs_f64(), f64::from(t.real_delta_secs())))
            .unwrap_or((1.0 / 60.0, 1.0 / 60.0));
        let dt = dt.min(0.5);
        run.clock += dt;
        run.talk_clock += real.min(0.5);
        frame(world, &mut run, dt);
    }
    world.insert_resource(run);
}

fn frame(world: &mut World, run: &mut LiveRun, dt: f64) {
    // Conversations first: their picks and lines, and where a scene wants the player. The
    // player goes where a scene waits only while the move waits on a scene (someone to die in
    // it, a fact it sets, the quest to move on); else it may be left, as a player leaves one.
    let scene_wants = drive_conversations(world, run);
    let holding = scene_holds(world, run);
    let on_scene = holding
        || match &run.current {
            Some((
                Step::WaitDead { .. } | Step::WaitFact { .. } | Step::WaitEvent { .. },
                _,
                _,
            )) => true,
            None => run.steps.is_empty() && run.making.is_some(),
            _ => false,
        };
    if let Some((to, near, asked)) = scene_wants
        && (on_scene || asked)
    {
        // There as the scene sees it: in its room (a cellar under the floor the player stands
        // on is near, but not there), else near enough.
        let me = player(world);
        let at = me.and_then(|p| pos_of(world, p)).unwrap_or(to);
        let left = flat(to - at).length();
        let room = run.scene_room.clone();
        let there = match (&room, me) {
            (Some(r), _) => crate::quest_world::at_place(world, "player", r),
            (None, Some(p)) => arrived(world, p, at, to, near),
            (None, None) => true,
        };
        // Stuck on the way (a wall, a door, a floor between): put there.
        match run.scene_mark {
            Some((was, since)) if run.clock - since > STUCK_SECS => {
                if flat(to - was).length() - left < 0.5 && !there {
                    match &room {
                        Some(_) => {
                            put_player(world, to);
                        }
                        None => put_near(world, to, near),
                    }
                    run.note("note", "stuck on the way to where a scene waits: put there");
                }
                run.scene_mark = None;
            }
            None => run.scene_mark = Some((at, run.clock)),
            _ => {}
        }
        if !there {
            let near = if room.is_some() { 0.3 } else { near };
            walk_toward(world, to, near, dt * run.speed, run.speed >= HURRY);
        }
        return;
    }
    run.scene_mark = None;
    if let Some(why) = stalled_talk(world, run) {
        run.fail("story", why);
        return;
    }
    if talking(world) {
        return;
    }
    let quest = run.quest.clone();
    // The move done once the quest moved on (the rest of its steps aren't needed).
    if let Some((label, before)) = run.making.clone() {
        let now = where_now(world, &quest);
        // Moved on, but not where the way goes (the wardens found you hiding): the world
        // chose another way, as it may for a player.
        let (_, to) = move_ends(&label);
        if now != before
            && now.0 == QuestState::Active
            && !to.is_empty()
            && !to.iter().any(|t| now.1.contains(t) || now.2.contains(t))
        {
            run.fail(
                "world",
                format!(
                    "{label}: the quest went another way (now {}), not to {}",
                    now.1.join(" + "),
                    to.join(" + ")
                ),
            );
            return;
        }
        if now != before {
            run.note("ok", format!("{label} (now {})", now.1.join(" + ")));
            run.making = None;
            run.waiting_since = None;
            run.steps.clear();
            run.current = None;
            run.wanted.clear();
            run.wanted_nodes.clear();
            run.next += 1;
            if let Some(sn) = run.sneak.take()
                && sn.plans > 0
            {
                run.note(
                    "ok",
                    format!(
                        "kept out of sight of {} ({} plans, waited {:.1} s)",
                        sn.of.join(", "),
                        sn.plans,
                        sn.waited
                    ),
                );
            }
        }
    }
    if holding {
        return;
    }
    if run.making.is_none() {
        let (state, mut active, _) = where_now(world, &quest);
        // Offered in conversation and not started yet: the first move is that conversation,
        // made from the stage it starts at.
        let offer = run.offered && run.next == 0 && state == QuestState::Inactive;
        if offer && let Some(def) = world.resource::<QuestBook>().def(&quest) {
            active = vec![def.start_stage()];
        }
        if state != QuestState::Active && !offer {
            let how = state.name().to_string();
            run.note("end", format!("the quest is {how}"));
            run.ended = Some(how);
            run.playing = false;
            return;
        }
        if run.next >= run.moves.len() {
            run.note(
                "end",
                format!("the way is done (the quest at {})", active.join(" + ")),
            );
            run.ended = Some("the way is done".into());
            run.playing = false;
            return;
        }
        let label = run.moves[run.next].clone();
        let Some(def) = world.resource::<QuestBook>().def(&quest).cloned() else {
            run.fail("story", format!("there is no quest '{quest}'"));
            return;
        };
        let (list, _) = moves_at(world, &def, &active);
        // A move the planner got for free: its teleports left the player where the next
        // stage's exit already held (out on the river bank when the fire began), so its way
        // goes on from a stage it never had to make a move to reach. Live, that move is made.
        let (want_from, _) = move_ends(&label);
        let bridge = (!want_from.is_empty()
            && !active.contains(&want_from)
            && !where_now(world, &quest).2.contains(&want_from))
        .then(|| {
            list.iter()
                .find(|m| move_ends(&m.label).1.contains(&want_from))
                .map(|m| m.label.clone())
        })
        .flatten();
        if let Some(b) = bridge
            && run.unopen_since.is_some_and(|s| run.clock - s >= 1.0)
        {
            run.note(
                "note",
                format!(
                    "the planner's way reached {want_from} without a move of its own (its \
                     teleports left the player where the exit held): making {b}"
                ),
            );
            run.moves.insert(run.next, b);
            run.unopen_since = None;
            return;
        }
        let Some(m) = list.into_iter().find(|m| m.label == label) else {
            // It happened by itself while a scene held the player (someone died in it, it set
            // the fact): the quest is already past that stage and in the one it leads to.
            let (_, _, passed) = where_now(world, &quest);
            let (from, to) = move_ends(&label);
            if !from.is_empty()
                && passed.contains(&from)
                && !active.contains(&from)
                && (to.is_empty() || to.iter().all(|t| active.contains(t) || passed.contains(t)))
            {
                run.note(
                    "ok",
                    format!(
                        "{label} (it happened by itself: now {})",
                        active.join(" + ")
                    ),
                );
                run.unopen_since = None;
                run.next += 1;
                return;
            }
            // Stages with nothing to do pass on by themselves (a frame or two): wait a moment.
            // The story as the move was to begin, for a bug report's replay of it.
            if run.unopen_since.is_none() {
                let at =
                    player(world).and_then(|p| world.get::<Transform>(p).map(|t| t.translation));
                run.move_start = Some((crate::quest_play::save_state(world), at));
            }
            let since = *run.unopen_since.get_or_insert(run.clock);
            if run.clock - since < 3.0 {
                return;
            }
            run.fail(
                "story",
                format!(
                    "the way's next move \"{label}\" isn't open now (the quest at {})",
                    active.join(" + ")
                ),
            );
            return;
        };
        run.unopen_since = None;
        run.note("move", label.clone());
        let at = player(world).and_then(|p| world.get::<Transform>(p).map(|t| t.translation));
        run.move_start = Some((crate::quest_play::save_state(world), at));
        let before = where_now(world, &quest);
        let steps = plan(world, run, &m.acts);
        run.steps = steps.into();
        run.sneak = None;
        run.sneak_looked = None;
        run.making = Some((label, before));
        run.waiting_since = None;
    }
    // The step going on, or the next.
    if run.current.is_none() {
        match run.steps.pop_front() {
            Some(s) => {
                run.note("step", s.describe());
                begin(world, run, &s);
                run.current = Some((s, run.clock, StepState::default()));
            }
            None => {
                let since = *run.waiting_since.get_or_insert(run.clock);
                if run.clock - since > MOVE_SECS {
                    let label = run.making.as_ref().map(|m| m.0.clone()).unwrap_or_default();
                    run.fail(
                        "story",
                        format!("the quest didn't move on after \"{label}\" was done"),
                    );
                }
                return;
            }
        }
    }
    let Some((s, began, mut st)) = run.current.take() else {
        return;
    };
    let going = if run.clock - began > STEP_SECS {
        Going::Failed("player", format!("\"{}\" took too long", s.describe()))
    } else {
        go_on(world, run, &s, &mut st, dt)
    };
    match going {
        Going::On => run.current = Some((s, began, st)),
        Going::Done => {}
        Going::Failed(kind, why) => run.fail(kind, why),
    }
}

/// The stage a move leaves and the stages it goes to, from its label ("job ➡ cellar (objectives
/// done)", "a ➡ b + c (way 2)", "end: do its objectives (the end)").
fn move_ends(label: &str) -> (String, Vec<String>) {
    if let Some((from, rest)) = label.split_once(" ➡ ") {
        let to = rest.split(" (").next().unwrap_or("");
        let to = to
            .split(" + ")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        return (from.trim().to_string(), to.collect());
    }
    match label.split_once(':') {
        Some((from, _)) => (from.trim().to_string(), Vec::new()),
        None => (String::new(), Vec::new()),
    }
}

/// A scene going holds the player while it plays (a player watches what happens in front of
/// them), walking over when it asks: not once it has waited a while on something else (a fact,
/// an event), nor for longer than a step may take.
fn scene_holds(world: &World, run: &mut LiveRun) -> bool {
    let runs: Vec<RunInfo> = world
        .get_resource::<StoryRuns>()
        .map(|r| {
            r.runs
                .iter()
                .filter(|x| !x.done && x.scene)
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let now = run.clock;
    let live: HashSet<u64> = runs.iter().map(|x| x.id).collect();
    run.holds.retain(|id, _| live.contains(id));
    let mut holds = false;
    for r in runs {
        let first = run.holds.entry(r.id).or_insert((now, String::new(), now)).0;
        let other = (r.waiting == "until" && r.near.is_empty()) || r.waiting == "earshot";
        let key = format!("{}:{}", r.waiting, r.lines.len());
        let e = run.holds.get_mut(&r.id).expect("just put in");
        if e.1 != key {
            e.1 = key;
            e.2 = now;
        }
        let waited_other = other && now - e.2 > 8.0;
        if !waited_other && now - first < STEP_SECS {
            holds = true;
        }
    }
    holds
}

/// A conversation on the screen (not a bark, not a scene): the player is talking.
fn talking(world: &World) -> bool {
    world
        .get_resource::<StoryRuns>()
        .is_some_and(|r| r.runs.iter().any(|x| !x.done && !x.bark && !x.scene))
}

/// A conversation the player is in that stood still: what it showed, waited on, and for how
/// long, once it was ended (else None; pushed on the first time). A run waits while the player
/// talks, past its steps' time limits, so a talk that never goes on (its line never closed, its
/// pick never taken) would hold it for ever. Waits that end by themselves (`<<wait>>`, a line
/// said aloud) aren't counted.
fn stalled_talk(world: &mut World, run: &mut LiveRun) -> Option<String> {
    let runs: Vec<RunInfo> = world
        .get_resource::<StoryRuns>()
        .map(|r| {
            r.runs
                .iter()
                .filter(|x| !x.done && !x.bark && !x.scene)
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let live: HashSet<u64> = runs.iter().map(|x| x.id).collect();
    run.stalls.retain(|id, _| live.contains(id));
    let now = run.talk_clock;
    let limit = (STALL_SECS / run.speed.max(1.0)).max(10.0);
    for r in runs {
        let key = format!(
            "{}|{}|{}|{}|{}",
            r.waiting,
            r.node,
            r.lines.len(),
            r.text,
            r.options.join("|")
        );
        let e = run
            .stalls
            .entry(r.id)
            .or_insert_with(|| (key.clone(), now, false));
        if e.0 != key || matches!(r.waiting.as_str(), "time" | "real") {
            *e = (key, now, false);
            continue;
        }
        if now - e.1 < limit {
            continue;
        }
        let shown = if r.text.is_empty() {
            r.node.clone()
        } else {
            format!("“{}”", r.text)
        };
        let what = format!(
            "the talk with {} stood still on {shown} (waiting on {}) for {:.0} s",
            if r.owner.is_empty() {
                "nobody"
            } else {
                &r.owner
            },
            if r.waiting.is_empty() {
                "nothing"
            } else {
                &r.waiting
            },
            now - e.1
        );
        if !e.2 {
            e.2 = true;
            e.1 = now;
            push_on(world, &r);
            run.note("note", format!("{what}: pushed on"));
            continue;
        }
        if let Some(mut s) = world.get_resource_mut::<StoryRuns>() {
            s.stops.push(r.id);
        }
        let _ = call_api(world, "ui.hide", json!({"screen": "dialogue"}));
        return Some(format!("{what}, pushed on and still: ended it"));
    }
    None
}

/// Pushes a conversation that stands still on, as a player would get out of it: options get
/// their last (as the live run picks when it has no plan), a line is gone on from both ways
/// (the conversation screen's next, the story's own), and the screen closed under it last.
fn push_on(world: &mut World, r: &RunInfo) {
    let ui = has_api(world, "dialogue.state");
    match r.waiting.as_str() {
        "options" | "spots" if !r.options.is_empty() => {
            if let Some(mut runs) = world.get_resource_mut::<StoryRuns>() {
                runs.choose_forced(r.id, r.options.len(), None);
            }
        }
        _ => {
            if ui {
                let _ = call_api(world, "dialogue.next", json!({}));
                let _ = call_api(world, "ui.hide", json!({"screen": "dialogue"}));
            }
            if let Some(mut runs) = world.get_resource_mut::<StoryRuns>() {
                runs.choose(r.id, 0);
            }
        }
    }
}

// ------------------------------------------------------------------------------- planning

/// A move's acts as steps, against the world as it is now.
fn plan(world: &mut World, run: &mut LiveRun, acts: &[Act]) -> Vec<Step> {
    let quest = run.quest.clone();
    let mut out = Vec::new();
    for a in acts {
        match a {
            Act::Walk(n) => out.push(Step::Go {
                target: n.clone(),
                near: NEAR_M,
            }),
            Act::Set(k, v) => {
                run.wanted.push((k.clone(), v.clone()));
                out.extend(plan_fact(world, run, k, v));
            }
            Act::Visit(t, _) => {
                run.wanted_nodes.push(t.clone());
                out.extend(plan_visit(world, run, t));
            }
            Act::Kill(pattern, n) => {
                for who in to_kill(world, &quest, pattern, *n) {
                    out.extend(plan_kill(world, &who));
                }
            }
            Act::Fire(ev) => {
                let mut ev = ev.clone();
                for f in [&mut ev.actor, &mut ev.target, &mut ev.place, &mut ev.item] {
                    *f = name_for(world, &quest, f);
                }
                match ev.kind.as_str() {
                    "kill" if !ev.target.is_empty() => out.extend(plan_kill(world, &ev.target)),
                    "talk" if !ev.target.is_empty() => {
                        out.push(Step::Go {
                            target: ev.target.clone(),
                            near: TALK_M,
                        });
                        out.push(Step::Talk {
                            owner: ev.target.clone(),
                            path: String::new(),
                            node: String::new(),
                            picks: Vec::new(),
                            direct: false,
                        });
                    }
                    "use" if !ev.target.is_empty() => {
                        out.push(Step::Go {
                            target: ev.target.clone(),
                            near: NEAR_M,
                        });
                        out.push(Step::Use {
                            target: ev.target.clone(),
                        });
                    }
                    "enter" if !ev.place.is_empty() => out.push(Step::Go {
                        target: ev.place.clone(),
                        near: NEAR_M,
                    }),
                    // What NPC AI's errands and the story's sight say: wait for it where
                    // the player is (hidden, say); to be found or seen, go to whoever is
                    // searching or watching; for people to leave, let them.
                    k if ERRAND_SAYS.contains(&k) || SIGHT_SAYS.contains(&k) => {
                        let who = event_who(&ev);
                        let seeker = match k {
                            "found" => crate::quest_errands::on_errand(world, &who),
                            "spotted" => crate::quest_sight::on_watch(world, &who),
                            _ => Vec::new(),
                        };
                        if let Some(seeker) = seeker.first().cloned() {
                            out.push(Step::Go {
                                target: seeker,
                                near: TALK_M,
                            });
                        }
                        // Nobody runs errands here: no use waiting the minute a search takes.
                        let secs = if ERRAND_SAYS.contains(&k)
                            && !crate::quest_errands::errands_run(world)
                        {
                            NOBODY_SECS
                        } else {
                            ERRAND_SECS
                        };
                        out.push(Step::WaitEvent { ev, secs });
                    }
                    _ => out.push(Step::Do(Act::Fire(ev))),
                }
            }
            other => out.push(Step::Do(other.clone())),
        }
    }
    out
}

/// Who of `pattern` should die (as the planner counts them).
fn to_kill(world: &mut World, quest: &str, pattern: &str, n: u32) -> Vec<String> {
    let pattern = name_for(world, quest, pattern);
    let dead = world
        .get_resource::<StoryWorld>()
        .map(|w| w.dead.clone())
        .unwrap_or_default();
    let have = dead
        .iter()
        .filter(|d| crate::quest_world::glob(&pattern, d))
        .count() as u32;
    let want = n.max(1).saturating_sub(have) as usize;
    let mut names: Vec<String> = world
        .query::<&Name>()
        .iter(world)
        .map(|n| n.as_str().to_string())
        .filter(|n| crate::quest_world::glob(&pattern, n) && !dead.contains(n))
        .collect();
    names.sort();
    names.dedup();
    if names.is_empty() && !pattern.contains('*') && want > 0 {
        names.push(pattern);
    }
    names.into_iter().take(want).collect()
}

/// Someone a scene going is about dies in it; anyone else at once, where they stand.
fn plan_kill(world: &World, who: &str) -> Vec<Step> {
    let in_scene = world.get_resource::<StoryRuns>().is_some_and(|r| {
        r.runs.iter().any(|x| {
            !x.done && x.scene && (x.owner == who || x.lines.iter().any(|l| l.speaker == who))
        })
    });
    if in_scene {
        vec![Step::WaitDead { target: who.into() }]
    } else {
        vec![
            Step::Go {
                target: who.into(),
                near: TALK_M,
            },
            Step::Kill { target: who.into() },
        ]
    }
}

/// The `.yarn` file `path` (as the setters list names it: "dialogue/shared/opening.yarn").
fn yarn<'a>(world: &World, run: &'a mut LiveRun, path: &str) -> Option<&'a Compiled> {
    if !run.yarn.contains_key(path) {
        let root = crate::scripts_root(world);
        let file = if path.ends_with(".yarn") {
            path.to_string()
        } else {
            format!("{path}.yarn")
        };
        let text = crate::mods::read(&root, &file).ok()?;
        run.yarn
            .insert(path.into(), crate::story::compile_yarn(&text, &file));
    }
    run.yarn.get(path)
}

/// The node of `path` that line `line` is in.
fn node_at(
    world: &World,
    run: &mut LiveRun,
    path: &str,
    line: u32,
) -> Option<crate::story::NodeInfo> {
    yarn(world, run, path)?
        .nodes
        .iter()
        .find(|n| n.line <= line && line <= n.end_line)
        .cloned()
}

/// Who a conversation node is had with: the Talk tag its `when:` asks for, else whoever
/// starts that file.
fn owner_of(world: &mut World, path: &str, node: &crate::story::NodeInfo) -> Option<Entity> {
    for w in &node.when {
        if let Some(i) = w.find("speaker_tag(") {
            let rest = &w[i + "speaker_tag(".len()..];
            let tag: String = rest
                .trim_start_matches(['"', '\''])
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if let Some(e) = tagged(world, &tag) {
                return Some(e);
            }
        }
    }
    let file = bare(path);
    let mut q = world.query::<(Entity, &Talk)>();
    let mut found = None;
    for (e, t) in q.iter(world) {
        if bare(&t.start().0) == file {
            found = Some(e);
            break;
        }
    }
    found
}

/// Someone with this Talk tag.
fn tagged(world: &mut World, tag: &str) -> Option<Entity> {
    let mut q = world.query::<(Entity, &Talk)>();
    q.iter(world)
        .find(|(_, t)| t.tags.iter().any(|x| x == tag))
        .map(|(e, _)| e)
}

fn name_of(world: &World, e: Entity) -> String {
    world
        .get::<Name>(e)
        .map(|n| n.as_str().to_string())
        .unwrap_or_default()
}

/// A scene going in file `path`.
fn scene_in(world: &World, path: &str) -> bool {
    let file = bare(path);
    world.get_resource::<StoryRuns>().is_some_and(|r| {
        r.runs
            .iter()
            .any(|x| !x.done && x.scene && bare(&x.path) == file)
    })
}

/// The picks through `path`/`node` (said with `owner`) that set every wanted fact and go
/// through every wanted node, by the walker.
fn picks_for(
    world: &mut World,
    path: &str,
    node: &str,
    owner: Option<Entity>,
    facts: &[(String, Json)],
    nodes: &[String],
) -> Option<Vec<Pick>> {
    if facts.is_empty() && nodes.is_empty() {
        return None;
    }
    let o = crate::walk::WalkOpts {
        path: bare(path),
        node: node.to_string(),
        owner,
        max_paths: 160,
        max_picks: 16,
        ..Default::default()
    };
    let out = crate::walk::walk(world, &o).ok()?;
    let ways = out["ways"].as_array()?;
    let fits = |w: &Json, all: bool| {
        let f = |(k, v): &(String, Json)| same(&w["sets"][k.as_str()], v);
        let n = |t: &String| {
            w["visited"]
                .as_array()
                .is_some_and(|l| l.iter().any(|x| x.as_str() == Some(t)))
        };
        if all {
            facts.iter().all(f) && nodes.iter().all(n)
        } else {
            facts.iter().any(f) || nodes.iter().any(n)
        }
    };
    let pick = ways
        .iter()
        .find(|w| fits(w, true))
        .or_else(|| ways.iter().find(|w| fits(w, false)))?;
    Some(
        pick["choices"]
            .as_array()
            .map(|l| {
                l.iter()
                    .map(|c| (c["i"].as_u64().unwrap_or(1) as usize, c["pass"].as_bool()))
                    .collect()
            })
            .unwrap_or_default(),
    )
}

/// How fact `k` comes to be `v`: where the files set it.
fn plan_fact(world: &mut World, run: &mut LiveRun, k: &str, v: &Json) -> Vec<Step> {
    if fact_is(world, k, v) {
        return Vec::new();
    }
    let want = vec![(k.to_string(), v.clone())];
    let setters = run.setters.get(k).cloned().unwrap_or_default();
    for (file, line) in &setters {
        if file.ends_with(".yarn") {
            let Some(node) = node_at(world, run, file, *line) else {
                continue;
            };
            if scene_in(world, file) {
                // Its scene is going: its options are picked for this fact.
                return vec![Step::WaitFact {
                    name: k.into(),
                    value: v.clone(),
                    secs: STEP_SECS * 0.8,
                    set: true,
                }];
            }
            let Some(owner) = owner_of(world, file, &node) else {
                continue;
            };
            let who = name_of(world, owner);
            // Their own conversation first (as the player starts it), else this node.
            let entry = world.get::<Talk>(owner).map(Talk::start);
            if let Some((p, n)) = entry
                && let Some(picks) = picks_for(world, &p, &n, Some(owner), &want, &[])
            {
                return vec![
                    Step::Go {
                        target: who.clone(),
                        near: TALK_M,
                    },
                    Step::Talk {
                        owner: who,
                        path: p,
                        node: n,
                        picks,
                        direct: false,
                    },
                ];
            }
            if let Some(picks) = picks_for(world, file, &node.title, Some(owner), &want, &[]) {
                return vec![
                    Step::Go {
                        target: who.clone(),
                        near: TALK_M,
                    },
                    Step::Talk {
                        owner: who,
                        path: bare(file),
                        node: node.title.clone(),
                        picks,
                        direct: true,
                    },
                ];
            }
        } else if file.starts_with("actors/") {
            // A prop's script sets it: use the prop the quest put the script on.
            let script = file.trim_end_matches(".luau");
            if let Some(on) = prop_with(world, &run.quest, script) {
                return vec![
                    Step::Go {
                        target: on.clone(),
                        near: NEAR_M,
                    },
                    Step::Use { target: on },
                    Step::WaitFact {
                        name: k.into(),
                        value: v.clone(),
                        secs: 6.0,
                        set: true,
                    },
                ];
            }
        }
    }
    // The game sets it (an item taken, a skill): go where the objective points and use what is
    // there.
    let mut out = Vec::new();
    if let Some(at) = marker_for(world, &run.quest, k) {
        out.push(Step::Go {
            target: at.clone(),
            near: NEAR_M,
        });
        if cast(world, &at).is_some() {
            out.push(Step::Use { target: at });
        }
    }
    out.push(Step::WaitFact {
        name: k.into(),
        value: v.clone(),
        secs: if setters.iter().any(|(f, _)| f.ends_with(".quest")) {
            20.0
        } else {
            3.0
        },
        set: true,
    });
    out
}

/// How node `t` comes to be gone through: talk to whoever has it.
fn plan_visit(world: &mut World, run: &mut LiveRun, t: &str) -> Vec<Step> {
    let root = crate::scripts_root(world);
    let files = crate::story::find_files(&root, "dialogue", "yarn");
    for f in files {
        let Some(node) = yarn(world, run, &f)
            .and_then(|c| c.nodes.iter().find(|n| n.title == t))
            .cloned()
        else {
            continue;
        };
        if scene_in(world, &f) {
            return Vec::new();
        }
        let Some(owner) = owner_of(world, &f, &node) else {
            continue;
        };
        let who = name_of(world, owner);
        let entry = world.get::<Talk>(owner).map(Talk::start);
        let nodes = vec![t.to_string()];
        let (path, start, picks, direct) = match entry
            .as_ref()
            .and_then(|(p, n)| picks_for(world, p, n, Some(owner), &[], &nodes).map(|k| (p, n, k)))
        {
            Some((p, n, k)) => (p.clone(), n.clone(), k, false),
            None => (bare(&f), t.to_string(), Vec::new(), true),
        };
        return vec![
            Step::Go {
                target: who.clone(),
                near: TALK_M,
            },
            Step::Talk {
                owner: who,
                path,
                node: start,
                picks,
                direct,
            },
        ];
    }
    vec![Step::Do(Act::Visit(t.into(), 1))]
}

/// The prop the quest puts script `script` ("actors/trap_door") on.
fn prop_with(world: &World, quest: &str, script: &str) -> Option<String> {
    let def = world.get_resource::<QuestBook>()?.def(quest)?.clone();
    for s in def.stage_list() {
        for d in &s.actions {
            if d.get("script").and_then(Json::as_str) == Some(script)
                && let Some(on) = d.get("on").and_then(Json::as_str)
            {
                return Some(on.to_string());
            }
        }
    }
    None
}

/// Where the objective that waits for fact `k` points (its `at`), in a stage the quest is in.
fn marker_for(world: &World, quest: &str, k: &str) -> Option<String> {
    let def = world.get_resource::<QuestBook>()?.def(quest)?.clone();
    let (_, active, _) = where_now(world, quest);
    let mention = format!("${k}");
    for s in def.stage_list() {
        if !active.contains(&s.id) {
            continue;
        }
        for o in &s.objectives {
            let waits = o.done_condition().is_some_and(|c| c.contains(&mention))
                || o.progress.as_deref() == Some(mention.as_str());
            if waits && let Some(at) = o.at.as_str() {
                return Some(name_for(world, quest, at));
            }
        }
    }
    None
}

// ------------------------------------------------------------------------------- doing

fn begin(world: &mut World, run: &mut LiveRun, s: &Step) {
    match s {
        Step::Talk { picks, .. } => {
            if !picks.is_empty() {
                run.note(
                    "note",
                    format!(
                        "the walker picks {}",
                        picks
                            .iter()
                            .map(|(i, p)| match p {
                                Some(true) => format!("{i} (passes)"),
                                Some(false) => format!("{i} (fails)"),
                                None => i.to_string(),
                            })
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                );
            }
        }
        Step::Do(a) => {
            let quest = run.quest.clone();
            if let Err(e) = act(world, &quest, a) {
                run.note("note", format!("{}: {e}", a.describe()));
            }
        }
        _ => {}
    }
}

/// Starts the talk: the key pressed beside them (their own conversation), else the node.
fn start_talk(world: &mut World, run: &mut LiveRun, s: &Step, st: &mut StepState, again: bool) {
    let Step::Talk {
        owner,
        path,
        node,
        direct,
        ..
    } = s
    else {
        return;
    };
    let Some(e) = cast(world, owner) else {
        return;
    };
    if !*direct && !again && world.get::<Talk>(e).is_some() {
        if !interact(world, e) {
            let _ = crate::quest_world::talk_to(world, e);
        }
        return;
    }
    if !*direct && world.get::<Talk>(e).is_some() {
        let _ = crate::quest_world::talk_to(world, e);
        return;
    }
    let name = name_of(world, e);
    match call_api(
        world,
        "story.start",
        json!({"path": path, "node": node, "owner": name}),
    ) {
        Ok(r) => st.run = r["id"].as_u64(),
        Err(err) => run.note("note", format!("{node} wouldn't start: {err}")),
    }
}

/// Presses the use key beside `target`: an `Interact` message, as the interaction module
/// sends it. False when there is no player or nobody reads them.
fn interact(world: &mut World, target: Entity) -> bool {
    let Some(p) = player(world) else {
        return false;
    };
    let from = pos_of(world, p).unwrap_or_default();
    match world.get_resource_mut::<Messages<Interact>>() {
        Some(mut m) => {
            m.write(Interact {
                actor: p,
                target,
                from,
            });
            true
        }
        None => false,
    }
}

fn go_on(world: &mut World, run: &mut LiveRun, s: &Step, st: &mut StepState, dt: f64) -> Going {
    let quest = run.quest.clone();
    match s {
        Step::Go { target, near } => {
            let Some(to) = crate::quest_play::where_is(world, &quest, target) else {
                return Going::Failed("world", format!("there is no {target} to go to"));
            };
            let Some(p) = player(world) else {
                return Going::Failed("world", "there is no player".into());
            };
            let at = pos_of(world, p).unwrap_or_default();
            let left = flat(to - at).length();
            if arrived(world, p, at, to, *near) {
                return Going::Done;
            }
            if left > FAR_M {
                put_near(world, to, *near);
                run.note(
                    "note",
                    format!("{target} is {left:.0} m away: put there (a cut)"),
                );
                return Going::Done;
            }
            // A stage watching for the player, and being seen not the way (its watch may begin
            // a frame after the move), or one the move goes to that will: keep out of sight,
            // the way round, not the straight line.
            if run.sneak.is_none()
                && run.sneak_looked.is_none_or(|t| run.clock - t >= 0.5)
                && let Some((label, _)) = run.making.clone()
            {
                run.sneak_looked = Some(run.clock);
                let (from, to) = move_ends(&label);
                if crate::sneak::wanted(world, &quest, &from, &to) {
                    run.sneak = Some(Sneak::default());
                } else if let Some(next) = run.moves.get(run.next + 1) {
                    let (_, then) = move_ends(next);
                    if !crate::sneak::watchers_ahead(world, &quest, &to, &then).is_empty() {
                        run.sneak = Some(Sneak {
                            ahead: Some((to, then)),
                            ..Default::default()
                        });
                    }
                }
            }
            if let Some(sn) = &run.sneak {
                let ws = match &sn.ahead {
                    Some((to, then)) => crate::sneak::watchers_ahead(world, &quest, to, then),
                    None => crate::sneak::watchers(world, &quest),
                };
                if !ws.is_empty() {
                    let way = Way {
                        at,
                        to,
                        near: *near,
                    };
                    return sneak_on(world, run, st, &ws, way, target, dt);
                }
            }
            // Stuck: no nearer for a while (a wall, a door): put there.
            match st.mark {
                Some((was, since)) if run.clock - since > STUCK_SECS => {
                    if flat(to - was).length() - left < 0.5 {
                        put_near(world, to, *near);
                        run.note("note", format!("stuck on the way to {target}: put there"));
                        return Going::Done;
                    }
                    st.mark = Some((at, run.clock));
                }
                None => st.mark = Some((at, run.clock)),
                _ => {}
            }
            walk_toward(world, to, *near, dt * run.speed, run.speed >= HURRY);
            Going::On
        }
        Step::Talk { owner, picks, .. } => {
            let Some(e) = cast(world, owner) else {
                return Going::Failed("world", format!("there is no {owner} to talk to"));
            };
            let who = name_of(world, e);
            let runs: Vec<RunInfo> = world
                .get_resource::<StoryRuns>()
                .map(|r| r.runs.clone())
                .unwrap_or_default();
            if !st.started {
                // Busy in a scene or a conversation of their own: wait until they're done.
                if runs.iter().any(|x| !x.done && !x.bark && x.owner == who) {
                    return Going::On;
                }
                st.started = true;
                let before: HashSet<u64> = runs.iter().map(|x| x.id).collect();
                run.talk = Some((who.clone(), picks.clone(), before, None));
                start_talk(world, run, s, st, false);
                st.mark = Some((DVec3::ZERO, run.clock));
                if let Some(id) = st.run {
                    claim_talk(run, id);
                }
                return Going::On;
            }
            if st.run.is_none() {
                st.run = run.talk.as_ref().and_then(|t| t.3);
            }
            match st.run.and_then(|id| runs.iter().find(|x| x.id == id)) {
                Some(x) if x.done => {
                    if let Some(e) = &x.error {
                        return Going::Failed("story", format!("the talk with {owner} broke: {e}"));
                    }
                    Going::Done
                }
                Some(_) => Going::On,
                None if run.clock - st.mark.map_or(run.clock, |m| m.1) > 2.0 => {
                    if st.retried {
                        Going::Failed("player", format!("talking to {owner} started nothing"))
                    } else {
                        st.retried = true;
                        st.mark = Some((DVec3::ZERO, run.clock));
                        start_talk(world, run, s, st, true);
                        if let Some(id) = st.run {
                            claim_talk(run, id);
                        }
                        Going::On
                    }
                }
                None => {
                    if st.mark.is_none() {
                        st.mark = Some((DVec3::ZERO, run.clock));
                    }
                    Going::On
                }
            }
        }
        Step::Use { target } => {
            let Some(e) = cast(world, target) else {
                return Going::Failed("world", format!("there is no {target} to use"));
            };
            if !interact(world, e) {
                let mut ev = StoryEvent::new("use");
                ev.target = target.clone();
                ev.actor = player(world).map(|p| name_of(world, p)).unwrap_or_default();
                push_event(world, ev);
            }
            Going::Done
        }
        Step::Kill { target } => {
            let dead = |w: &World| {
                w.get_resource::<StoryWorld>()
                    .is_some_and(|x| x.dead.contains(target))
            };
            if dead(world) {
                return Going::Done;
            }
            match st.mark {
                // The blow: the RPG's kill, else a killing blow as damage to whoever owns the
                // body's health (NPC AI's animals and people), which then says it died.
                None => {
                    st.mark = Some((DVec3::ZERO, run.clock));
                    if !strike(world, run, target) {
                        kill(world, run, target);
                        return Going::Done;
                    }
                    Going::On
                }
                Some((_, since)) if run.clock - since < BLOW_SECS => Going::On,
                Some(_) => {
                    // Nothing took the blow (no health on that body): a stand-in death.
                    kill(world, run, target);
                    Going::Done
                }
            }
        }
        Step::WaitDead { target } => {
            let dead = world
                .get_resource::<StoryWorld>()
                .is_some_and(|w| w.dead.contains(target));
            if dead {
                Going::Done
            } else if run.clock - st.mark.map_or(run.clock, |m| m.1) > STEP_SECS * 0.8 {
                run.note("note", format!("{target}'s scene never let them die"));
                if !strike(world, run, target) {
                    kill(world, run, target);
                }
                Going::Done
            } else {
                if st.mark.is_none() {
                    st.mark = Some((DVec3::ZERO, run.clock));
                }
                Going::On
            }
        }
        Step::WaitFact {
            name,
            value,
            secs,
            set,
        } => {
            if fact_is(world, name, value) {
                return Going::Done;
            }
            let since = st.mark.get_or_insert((DVec3::ZERO, run.clock)).1;
            if run.clock - since < *secs {
                return Going::On;
            }
            if *set {
                world
                    .get_resource_or_insert_with(StoryFacts::default)
                    .set(name, value.clone());
                run.note(
                    "note",
                    format!("stand-in: ${name} set to {value} (nothing in this world sets it)"),
                );
                Going::Done
            } else {
                Going::Failed("story", format!("${name} never became {value}"))
            }
        }
        Step::WaitEvent { ev, secs } => {
            let who = event_who(ev);
            let happened = world
                .get_resource::<StoryWorld>()
                .is_some_and(|w| crate::quest_world::has_happened(w, &ev.kind, &who));
            if happened {
                return Going::Done;
            }
            let since = st.mark.get_or_insert((DVec3::ZERO, run.clock)).1;
            if run.clock - since < *secs {
                return Going::On;
            }
            run.note(
                "note",
                format!(
                    "stand-in: {} (nobody in this world did it in {secs:.0} s)",
                    event_label(ev)
                ),
            );
            push_event(world, ev.clone());
            Going::Done
        }
        Step::Do(_) => Going::Done,
    }
}

/// What NPC AI's errands say happened (crates/npc/src/errands.rs).
const ERRAND_SAYS: [&str; 5] = ["arrive", "ask", "found", "searched", "lost"];
/// What the story's sight says (crate::quest_sight): someone on a watch saw the player,
/// someone leaving has gone or looked back.
const SIGHT_SAYS: [&str; 3] = ["spotted", "left", "looked_back"];
/// How long the live player waits for an errand to say so before standing in: a search of a
/// house room by room takes about a minute.
const ERRAND_SECS: f64 = 120.0;
/// How long it waits for an errand when nobody in the world runs errands.
const NOBODY_SECS: f64 = 3.0;

/// Whom an event the planner wants names: its actor, else its item (an errand's name).
fn event_who(ev: &StoryEvent) -> String {
    [&ev.actor, &ev.item, &ev.target, &ev.place]
        .into_iter()
        .find(|x| !x.is_empty())
        .cloned()
        .unwrap_or_default()
}

/// "searched (wardens.search)".
fn event_label(ev: &StoryEvent) -> String {
    let who = event_who(ev);
    if who.is_empty() {
        ev.kind.clone()
    } else {
        format!("{} ({who})", ev.kind)
    }
}

/// Someone dies at once: `rpg.kill` (the game's death), else the story marks them dead.
/// The player's killing blow on `target`: the RPG's `rpg.kill`, NPC AI's `npc.kill`, else
/// engine_world's `DamageEvent` (whoever owns that body's health reads it and says it died).
/// False when none can be sent (no such body, no damage in this world).
fn strike(world: &mut World, run: &mut LiveRun, target: &str) -> bool {
    if has_api(world, "rpg.kill")
        && call_api(
            world,
            "rpg.kill",
            json!({"who": target, "cause": "the quest played live"}),
        )
        .is_ok()
    {
        run.note("note", format!("{target} is killed (rpg.kill)"));
        return true;
    }
    // NPC AI's people and animals: its kill, the same blow its fights land.
    if has_api(world, "npc.kill") {
        let mut args = json!({"name": target, "cause": "slash"});
        if let Some(p) = player(world) {
            args["killer"] = json!(name_of(world, p));
        }
        if call_api(world, "npc.kill", args).is_ok() {
            run.note("note", format!("{target} is killed (npc.kill)"));
            return true;
        }
    }
    let Some(e) = crate::story::named(world, target) else {
        return false;
    };
    let me = player(world);
    let point = pos_of(world, e).unwrap_or_default();
    let Some(mut out) = world.get_resource_mut::<Messages<DamageEvent>>() else {
        return false;
    };
    out.write(DamageEvent {
        target: e,
        amount: 100_000.0,
        kind: DamageKind::Slash,
        point,
        impulse: Vec3::ZERO,
        source: me,
    });
    run.note("note", format!("a killing blow on {target} (damage)"));
    true
}

/// A death stood in for: nothing in this world kills `target`, so the story marks them dead
/// and hears of it.
fn kill(world: &mut World, run: &mut LiveRun, target: &str) {
    run.note(
        "note",
        format!("stand-in: {target} dies at once (no fight in this world)"),
    );
    let mut ev = StoryEvent::new("kill");
    ev.target = target.into();
    ev.actor = player(world).map(|p| name_of(world, p)).unwrap_or_default();
    world
        .get_resource_or_insert_with(StoryWorld::default)
        .dead
        .insert(target.into());
    push_event(world, ev);
}

fn flat(v: DVec3) -> DVec3 {
    DVec3::new(v.x, 0.0, v.z)
}

/// Farther above or below than this, a place near as the crow flies is on another floor (the
/// rat in the cellar under the player's feet).
const LEVEL_M: f64 = 1.8;

/// Whether player `p`, its body's middle at `at`, is within `near` of `to` (where feet go) and
/// on its floor.
fn arrived(world: &World, p: Entity, at: DVec3, to: DVec3, near: f64) -> bool {
    let feet = at.y - crate::quest_world::lift_of(world, p);
    flat(to - at).length() <= near && (to.y - feet).abs() < LEVEL_M
}

/// Puts the player a little short of `to`.
fn put_near(world: &mut World, to: DVec3, near: f64) {
    let Some(p) = player(world) else {
        return;
    };
    let at = pos_of(world, p).unwrap_or(to);
    let d = flat(at - to);
    let back = if d.length() > 1e-3 {
        d.normalize() * (near * 0.6).min(1.0)
    } else {
        DVec3::new(0.6, 0.0, 0.0)
    };
    put_player(world, DVec3::new(to.x + back.x, to.y, to.z + back.z));
}

/// Where a step walks: from where the player is, to where, and how near is there.
#[derive(Clone, Copy)]
struct Way {
    at: DVec3,
    to: DVec3,
    near: f64,
}

/// One frame of a walk that keeps out of the watchers' sight (sneak.rs): along the way round,
/// planned again when they move or turn; standing still while the stretch ahead is in their
/// view and here isn't, for at most [`crate::sneak::HOLD_S`], then on regardless.
fn sneak_on(
    world: &mut World,
    run: &mut LiveRun,
    st: &mut StepState,
    ws: &[crate::sneak::Watcher],
    way: Way,
    target: &str,
    dt: f64,
) -> Going {
    use crate::sneak::{HOLD_S, REPLAN_S, route, seen_by};
    let Way { at, to, near } = way;
    let Some(mut sn) = run.sneak.take() else {
        return Going::On;
    };
    let me = player(world);
    // To a place, anywhere well inside it will do: its middle may be in their sight, a side of
    // it not.
    let reach = world
        .get_resource::<crate::quest_world::StoryWorld>()
        .and_then(|w| w.place(target))
        .map(|p| f64::from(p.radius) - 0.4)
        .filter(|r| *r > near)
        .unwrap_or(near);
    if flat(to - at).length() <= reach
        && sn.route.points.len() <= 1
        && sn.plans > 0
        && flat(sn.route.points.first().copied().unwrap_or(to) - at).length() < 0.3
    {
        run.sneak = Some(sn);
        return Going::Done;
    }
    let turned = sn.looks.len() != ws.len()
        || sn
            .looks
            .iter()
            .zip(ws)
            .any(|(&(a, f), w)| flat(a - w.at).length() > 0.5 || f.dot(w.facing) < 0.995);
    if sn.plans == 0
        || sn.route.points.is_empty()
        || flat(sn.to - to).length() > 0.5
        || (turned && run.clock - sn.planned >= REPLAN_S)
    {
        sn.route = route(world, at, to, reach, ws, me);
        // The straight line to where the way round ends (a place's side, maybe, not its middle).
        sn.straight = flat(sn.route.points.last().copied().unwrap_or(to) - at).length();
        sn.to = to;
        sn.planned = run.clock;
        sn.looks = ws.iter().map(|w| (w.at, w.facing)).collect();
        sn.of = ws.iter().map(|w| w.name.clone()).collect();
        sn.of.dedup();
        sn.plans += 1;
        if sn.plans == 1 {
            let r = &sn.route;
            run.note(
                "note",
                format!(
                    "keeps out of sight of {}{}: a way round {:.0} m (straight {:.0} m){}",
                    sn.of.join(", "),
                    match &sn.ahead {
                        Some((to, _)) =>
                            format!(", who will watch once it is in {}", to.join(" + ")),
                        None => String::new(),
                    },
                    r.length,
                    sn.straight,
                    if r.seen_m > 0.5 {
                        format!(", {:.0} m of it in their sight", r.seen_m)
                    } else {
                        String::new()
                    }
                ),
            );
        }
    }
    // Corners reached.
    while sn.route.points.len() > 1 && flat(sn.route.points[0] - at).length() < 0.6 {
        sn.route.points.remove(0);
    }
    let next = sn.route.points.first().copied().unwrap_or(to);
    // The stretch this frame walks (at least 2 m): in someone's view, and here not? Wait.
    let d = flat(next - at);
    let ahead = (GLIDE_MPS * dt * run.speed).max(2.0).min(d.length());
    let dir = d.normalize_or_zero();
    let samples = (ahead / 0.5).ceil().max(1.0) as usize;
    let mut in_view: Vec<String> = Vec::new();
    for k in 1..=samples {
        for who in seen_by(world, ws, at + dir * ahead * k as f64 / samples as f64, me) {
            if !in_view.contains(&who) {
                in_view.push(who);
            }
        }
    }
    let blocked = !in_view.is_empty() && seen_by(world, ws, at, me).is_empty();
    if blocked && !sn.gave_up {
        let since = *sn.held.get_or_insert(run.clock);
        if since == run.clock {
            run.note(
                "note",
                format!("waits for {} to look away", in_view.join(", ")),
            );
        }
        if run.clock - since < HOLD_S {
            sn.waited += dt;
            st.mark = Some((at, run.clock));
            run.sneak = Some(sn);
            return Going::On;
        }
        sn.gave_up = true;
        run.note(
            "note",
            format!(
                "{} still look this way after {HOLD_S:.0} s: goes on in their sight",
                in_view.join(", ")
            ),
        );
    } else if !blocked {
        if let Some(since) = sn.held.take()
            && !sn.gave_up
        {
            run.note(
                "note",
                format!("the way is clear after {:.1} s: goes on", run.clock - since),
            );
        }
        sn.gave_up = false;
    }
    // Stuck: no further for a while (a wall the plan missed): put there.
    match st.mark {
        Some((was, since)) if run.clock - since > STUCK_SECS => {
            if flat(at - was).length() < 0.5 {
                put_near(world, to, near);
                run.note(
                    "note",
                    format!("stuck keeping out of sight on the way to {target}: put there"),
                );
                run.sneak = Some(sn);
                return Going::Done;
            }
            st.mark = Some((at, run.clock));
        }
        None => st.mark = Some((at, run.clock)),
        _ => {}
    }
    // To the corner itself (the last may be the target's or a spot near it out of sight; the
    // step is done once within `near` of the target, wherever).
    walk_toward(world, next, 0.2, dt * run.speed, run.speed >= HURRY);
    run.sneak = Some(sn);
    Going::On
}

/// One frame's walk toward `to`: the player's stick (`MoveIntent`, the movement module's),
/// else a stand-in glide.
fn walk_toward(world: &mut World, to: DVec3, near: f64, dt: f64, hurry: bool) {
    let Some(p) = player(world) else {
        return;
    };
    let Some(at) = world.get::<Transform>(p).map(|t| t.translation) else {
        return;
    };
    let d = flat(to - at);
    let left = d.length();
    if left <= near || left < 1e-6 {
        return;
    }
    let dir = d / left;
    if world.get::<MoveIntent>(p).is_some() {
        world.insert_resource(LiveDrive {
            dir: Some(dir.as_vec3() * if hurry { 1.0 } else { WALK_STICK }),
            sprint: hurry,
        });
        return;
    }
    let step = (GLIDE_MPS * dt).min(left - near * 0.5).max(0.0);
    // `to` is where feet go ([`crate::quest_play::where_is`]); a stand-in's position is its
    // body's middle (a capsule glided to someone's feet sank into the floor to the waist).
    let lift = crate::quest_world::lift_of(world, p);
    if let Some(mut t) = world.get_mut::<Transform>(p) {
        // Up or down stairs as it goes (a glide has no feet).
        let rise = (to.y - (t.translation.y - lift)) * (step / left).min(1.0);
        t.translation += dir * step;
        t.translation.y += rise;
        let yaw = (-dir.x).atan2(-dir.z) as f32;
        t.rotation = engine_core::math::Quat::from_rotation_y(yaw);
    }
}

/// The live run's walk, as the player's stick (FixedUpdate, after the player's own input).
pub(crate) fn drive_intent(
    drive: Option<Res<LiveDrive>>,
    mut q: Query<&mut MoveIntent, With<engine_world::Interactor>>,
) {
    let Some(drive) = drive else {
        return;
    };
    let Some(dir) = drive.dir else {
        return;
    };
    for mut i in &mut q {
        i.direction = dir;
        i.look = None;
        i.sprint = drive.sprint;
        i.jump = false;
        i.crouch = false;
    }
}

// ------------------------------------------------------------------------- conversations

/// Reading time for a line, seconds.
fn read_secs(text: &str) -> f64 {
    (1.0 + 0.055 * text.chars().count() as f64).clamp(1.6, 7.0)
}

/// Plays the conversations along: picks (the plan's, else the walker's for what the move
/// needs, else the last option), lines read and gone on from, and where a scene waits for the
/// player (returned, to walk there).
fn drive_conversations(world: &mut World, run: &mut LiveRun) -> Option<(DVec3, f64, bool)> {
    let runs: Vec<RunInfo> = world
        .get_resource::<StoryRuns>()
        .map(|r| {
            r.runs
                .iter()
                .filter(|x| !x.done && !x.bark)
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let live: HashSet<u64> = runs.iter().map(|x| x.id).collect();
    run.timers.retain(|id, _| live.contains(id));
    run.scene_room = None;
    let mut walk: Option<(DVec3, f64, bool)> = None;
    for r in runs {
        // The talk just started, once it shows: its planned picks.
        let started = run
            .talk
            .as_ref()
            .is_some_and(|t| t.3.is_none() && t.0 == r.owner && !t.2.contains(&r.id) && !r.scene);
        if started {
            claim_talk(run, r.id);
        }
        if r.scene && run.scenes_seen.insert(r.id) {
            let owner = cast(world, &r.owner);
            let (facts, nodes) = (run.wanted.clone(), run.wanted_nodes.clone());
            if let Some(p) = picks_for(world, &r.path, &r.start, owner, &facts, &nodes) {
                run.note(
                    "note",
                    format!(
                        "{} scene: the walker picks for what this move needs",
                        r.start
                    ),
                );
                run.picks.insert(r.id, p.into());
            }
        }
        match r.waiting.as_str() {
            "options" | "spots" if !r.options.is_empty() => {
                let key = format!("o{}:{}", r.lines.len(), r.options.join("|"));
                if waited(run, r.id, &key) < PICK_SECS / run.speed {
                    continue;
                }
                let planned = run.picks.get_mut(&r.id).and_then(VecDeque::pop_front);
                let (i, pass) = planned
                    .filter(|(i, _)| *i >= 1 && *i <= r.options.len())
                    .unwrap_or((r.options.len(), None));
                let text = r.options.get(i - 1).cloned().unwrap_or_default();
                run.note(
                    "pick",
                    format!(
                        "“{text}”{}",
                        match pass {
                            Some(true) => " (its check passes)",
                            Some(false) => " (its check fails)",
                            None => "",
                        }
                    ),
                );
                if let Some(mut runs) = world.get_resource_mut::<StoryRuns>() {
                    runs.choose_forced(r.id, i, pass);
                }
                run.timers.remove(&r.id);
            }
            "reading" => {
                let key = format!("r{}:{}", r.lines.len(), r.text);
                if waited(run, r.id, &key) < read_secs(&r.text) / run.speed {
                    continue;
                }
                if has_api(world, "dialogue.state") {
                    let _ = call_api(world, "dialogue.next", json!({}));
                } else if let Some(mut runs) = world.get_resource_mut::<StoryRuns>() {
                    runs.choose(r.id, 0);
                }
                run.timers.remove(&r.id);
            }
            "earshot" if !r.earshot_of.is_empty() && walk.is_none() => {
                if let Some(e) = cast(world, &r.earshot_of) {
                    walk = pos_of(world, e).map(|p| (p, 4.0, false));
                }
            }
            // A scene holding for the player goes before a line waiting for earshot.
            "until" if !r.near.is_empty() && !walk.is_some_and(|w| w.2) => {
                let near = (r.near_m * 0.7).max(0.5);
                let quest = run.quest.clone();
                // `<<wait_near player ...>>` is the scene asking the player over (Kit's "come
                // here", the innkeeper's "follow me"): always gone to.
                walk = crate::quest_play::where_is(world, &quest, &r.near).map(|p| (p, near, true));
                // A room of that name: the scene counts the player there once inside it.
                run.scene_room = world
                    .get_resource::<engine_world::Indoors>()
                    .and_then(|i| i.room(&r.near))
                    .map(|_| r.near.clone());
                if run.asked_seen.insert(format!("{}:{}", r.id, r.near)) {
                    run.note(
                        "note",
                        format!("the scene asks the player over to {}: going", r.near),
                    );
                }
            }
            _ => {}
        }
    }
    walk
}

/// Conversation `id` is the talk just started: it gets the talk's picks.
fn claim_talk(run: &mut LiveRun, id: u64) {
    if let Some(t) = run.talk.as_mut() {
        t.3 = Some(id);
        run.picks.insert(id, t.1.iter().copied().collect());
    }
}

/// Seconds conversation `id` has waited on `key` (a new key starts the count again).
fn waited(run: &mut LiveRun, id: u64, key: &str) -> f64 {
    let now = run.talk_clock;
    let e = run
        .timers
        .entry(id)
        .or_insert_with(|| (key.to_string(), now));
    if e.0 != key {
        *e = (key.to_string(), now);
    }
    now - e.1
}

// ------------------------------------------------------------------------------- api

pub(crate) fn register(app: &mut engine_core::App) {
    app.register_api(
        "story.live",
        "Plays a quest live, the way a player would (scripting-research.md §34): {quest, way: \
         n (the n-th way story.play finds, from 0) or moves: [labels], speed: 1, restart: \
         true}. The player walks (its MoveIntent, else a glide), talks to whoever sets what \
         the quest needs (the walker picks the options), uses props, waits out scenes, and \
         each move must move the quest on. {stop: true} stops it; {} says how it goes (the \
         log, what it is doing, the failure: story, world or player).",
        r#"{"quest": "a_rat_in_the_cellar", "way": 0}"#,
        |world, args| {
            if args.get("stop").and_then(Json::as_bool) == Some(true) {
                stop(world);
                return Ok(json!({"stopped": true}));
            }
            let Some(quest) = args.get("quest").and_then(Json::as_str) else {
                return Ok(world
                    .get_resource::<LiveRun>()
                    .map(LiveRun::to_json)
                    .unwrap_or_else(|| json!({"playing": false})));
            };
            let moves: Vec<String> = match args.get("moves").and_then(Json::as_array) {
                Some(l) => l
                    .iter()
                    .filter_map(Json::as_str)
                    .map(str::to_string)
                    .collect(),
                None => {
                    let n = args.get("way").and_then(Json::as_u64).unwrap_or(0) as usize;
                    let ways = crate::quest_play::play(world, quest, 256)?;
                    ways["paths"]
                        .get(n)
                        .and_then(|p| p["moves"].as_array())
                        .ok_or_else(|| format!("{quest} has no way {n}"))?
                        .iter()
                        .filter_map(Json::as_str)
                        .map(str::to_string)
                        .collect()
                }
            };
            let speed = args.get("speed").and_then(Json::as_f64).unwrap_or(1.0);
            let restart = args.get("restart").and_then(Json::as_bool).unwrap_or(true);
            start(world, quest, moves.clone(), speed, restart)?;
            Ok(json!({"playing": true, "moves": moves}))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A talk that shows the same line past [`STALL_SECS`] is pushed on once, then ended with
    /// the move failed, instead of holding the run for ever; a `<<wait>>` isn't standing still.
    #[test]
    fn a_talk_that_stands_still_is_pushed_on_then_ended() {
        let mut world = World::new();
        world.insert_resource(ApiRegistry::default());
        let mut runs = StoryRuns::default();
        runs.runs.push(RunInfo {
            id: 7,
            owner: "Wenna Kell".into(),
            text: "I might.".into(),
            waiting: "reading".into(),
            ..Default::default()
        });
        runs.runs.push(RunInfo {
            id: 8,
            owner: "Kit".into(),
            waiting: "time".into(),
            ..Default::default()
        });
        world.insert_resource(runs);
        let mut run = LiveRun {
            speed: 1.0,
            playing: true,
            ..Default::default()
        };
        let mut ended = None;
        for i in 0..400 {
            run.talk_clock = f64::from(i) * 0.5;
            if let Some(why) = stalled_talk(&mut world, &mut run) {
                ended = Some((run.talk_clock, why));
                break;
            }
        }
        let (at, why) = ended.expect("the talk was never ended");
        assert!(
            (2.0 * STALL_SECS..2.0 * STALL_SECS + 1.0).contains(&at),
            "ended at {at} s"
        );
        assert!(
            why.contains("Wenna Kell") && why.contains("“I might.”"),
            "{why}"
        );
        let pushed: Vec<&LiveLog> = run
            .log
            .iter()
            .filter(|l| l.text.ends_with("pushed on"))
            .collect();
        assert_eq!(pushed.len(), 1, "{:?}", run.log);
        assert!(pushed[0].text.contains("Wenna Kell"), "{:?}", pushed[0]);
        assert_eq!(world.resource::<StoryRuns>().stops, vec![7]);

        // Going on resets it.
        let mut run = LiveRun {
            speed: 1.0,
            playing: true,
            ..Default::default()
        };
        for i in 0..400 {
            run.talk_clock = f64::from(i) * 0.5;
            if i % 40 == 0
                && let Some(r) = world
                    .resource_mut::<StoryRuns>()
                    .runs
                    .iter_mut()
                    .find(|r| r.id == 7)
            {
                r.text = format!("line {i}");
            }
            assert_eq!(stalled_talk(&mut world, &mut run), None, "at {i}");
        }
    }
}
