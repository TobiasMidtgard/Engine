//! The Story tab: conversations (`.yarn` files in Yarn Spinner's language,
//! [`engine_script::story`]) drawn as a map of their nodes, with the story's facts and quests
//! beside it, all live while the game plays (Yarn Spinner's graph view, articy:draft's flow
//! view, Unreal's gameplay debugger for quests).
//!
//! The map: a card per node with its title, its `when:` conditions (nodes that share a title
//! are a node group: of those whose conditions hold, the one that tests the most runs) and its
//! lines, options and commands; arrows show where it jumps (solid), detours (dashed) and where
//! each option leads (labeled with the option). Cards sit at their `position:` headers, or are
//! laid out by how far they are from the start; dragging one writes its `position:` back into
//! the file, as Yarn Spinner's editors do. Double-click a card to edit its text in the Scripts
//! tab, where `.yarn` files are colored and their mistakes marked like Luau's.
//!
//! While the game plays: the node a conversation is in glows and the ones it went through are
//! tinted; each card shows how many times it was left. The conversation's transcript and its
//! options are on the right (click one to pick it), under them the facts (editable, also
//! before Play: they are the scene's starting facts) and the quests, which can be started,
//! completed or failed by hand. ▶ Talk starts this file's conversation at the selected node,
//! a line at a time, its commands run by the script whose `conversation` prop is this file.
//!
//! Choices made by walking (options tagged `#spot:<name>`, [`engine_script::spots`]): their
//! cards mark each option's spot, and "Walked to" on the right is the plan of the choice from
//! above (Pendragon's board; Unreal's top view to lay things out):
//! the speaker, the people round them, the player and each spot's ring, to drag where it
//! belongs (one undo step), a button to place a spot that is missing, and one to look down on
//! it all in the scene view. In the scene view each spot is a dashed ring with its name; while
//! the choice is open it shows what the game shows (each option over its ring, filling as the
//! player stands in it, the speaker's prompt and the time left) and the corner preview looks
//! through the game's view from above.
//!
//! Skill checks (options tagged `#check:skill:difficulty`, `#red` for one try): their cards
//! show the odds with the scene's facts (green likely, amber even, red unlikely; Disco Elysium's
//! check labels), the panel shows each offered check's odds and what makes them (the skill,
//! each bonus and why, the luck, the difficulty setting), the options a failed check keeps shut
//! and each roll in the transcript; "Checks" sets the dice, the difficulty and the luck. In the
//! scene view a roll shows over its ring for a moment, and the barks said while the player walks
//! show over the speakers' heads. Labels there and in the plan make room for each other.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::SystemTime;

use egui::text::LayoutJob;
use egui::{
    Align2, Color32, FontId, Galley, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind,
    TextFormat, Vec2,
};
use engine::core::registry::call_api;
use engine::prelude::*;
use engine_script::Script;
use engine_script::film::Filming;
use engine_script::lines::{LineProblem, LineRow};
use engine_script::live::LiveRun;
use engine_script::spots::{SpotChoice, SpotChoices, SpotView, StorySpot};
use engine_script::story::{
    self, CheckInfo, Compiled, NodeInfo, ObjectiveDef, OptionInfo, QuestBook, QuestDef, QuestRun,
    QuestState, RunInfo, StoryBarks, StoryFacts, StoryRuns, StorySettings,
};
use engine_script::sweep::{Outcome, Sweep};
use serde_json::{Value, json};

use crate::camera::EditorCamera;
use crate::editor::{self, Editor, Mode, Tab};
use crate::scene_ops::{self, InScene, SceneOrder};
use crate::theme;
use crate::ui::EditorDock;
use crate::undo::Command;
use crate::view::ViewInfo;

pub struct StoryTabPlugin;

impl Plugin for StoryTabPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StoryTab>();
    }
}

/// A card's width, its title row's height and a line's.
const CARD_W: f32 = 260.0;
const QUEST_CARD_W: f32 = 330.0;
const TITLE_H: f32 = 30.0;
const LINE_H: f32 = 19.0;
/// The lines a card shows at most.
const CARD_LINES: usize = 9;
/// Laid out by depth: a column's width and the gap between cards.
const COLUMN_W: f32 = 360.0;
const GAP: f32 = 34.0;
const SIDE_W: f32 = 360.0;

const CANVAS_BG: Color32 = Color32::from_rgb(0x16, 0x17, 0x1a);
const GRID: Color32 = Color32::from_rgb(0x1d, 0x1f, 0x23);
const CARD_BG: Color32 = Color32::from_rgb(0x24, 0x26, 0x2b);
const CARD_TITLE: Color32 = Color32::from_rgb(0x2e, 0x46, 0x6e);
const CARD_GROUP: Color32 = Color32::from_rgb(0x4a, 0x36, 0x6e);
const SPEAKER: Color32 = Color32::from_rgb(0xf2, 0xc9, 0x4c);
const OPTION: Color32 = Color32::from_rgb(0x5f, 0xb8, 0xff);
const GROUP_LINE: Color32 = Color32::from_rgb(0xc0, 0x8c, 0xff);
const COMMAND: Color32 = Color32::from_rgb(0xd0, 0x7c, 0xd8);
const FACT: Color32 = Color32::from_rgb(0x7e, 0xe0, 0xa8);
const WHEN: Color32 = Color32::from_rgb(0xff, 0xb3, 0x6b);
const JUMP: Color32 = Color32::from_rgb(0x9a, 0xa0, 0xaa);
const DETOUR: Color32 = Color32::from_rgb(0xc0, 0x8c, 0xff);
const NOW: Color32 = Color32::from_rgb(0x4c, 0xe0, 0x8a);
/// A translated text in the Lines view.
const LANG_DONE: Color32 = Color32::from_rgb(0xa8, 0xe0, 0xc0);
const TAKEN: Color32 = Color32::from_rgb(0x2a, 0x5a, 0x3e);
/// 🔌 A mod's change, one identical to what it replaces, one putting back the game's own, and a
/// file or node a mod adds.
const MOD: Color32 = Color32::from_rgb(0xb4, 0x8c, 0xf4);
const MOD_SAME: Color32 = Color32::from_rgb(0xe8, 0xb4, 0x4c);
const MOD_BACK: Color32 = Color32::from_rgb(0xf0, 0x78, 0x6c);
const MOD_ADD: Color32 = Color32::from_rgb(0x74, 0xcc, 0x84);
const PICKED: Color32 = Color32::from_rgb(0xff, 0xd0, 0x5a);
const ERROR: Color32 = Color32::from_rgb(0xff, 0x6b, 0x6b);
const COMMENT: Color32 = Color32::from_rgb(0x6a, 0x73, 0x7d);
/// A spot's ring: gold for a choice, silver-blue for the one taken if the player waits (the
/// game's colors).
const SPOT_WARM: Color32 = Color32::from_rgb(0xff, 0xb0, 0x48);
const SPOT_COOL: Color32 = Color32::from_rgb(0x8c, 0xc0, 0xff);
const OWNER: Color32 = Color32::from_rgb(0xe8, 0x6a, 0x58);
const PERSON: Color32 = Color32::from_rgb(0x7c, 0x82, 0x8c);
/// A check's odds: likely, even, unlikely; a white check's mark and a red one's.
const ODDS_GOOD: Color32 = Color32::from_rgb(0x7e, 0xe0, 0x8a);
const ODDS_EVEN: Color32 = Color32::from_rgb(0xff, 0xc8, 0x5a);
const ODDS_BAD: Color32 = Color32::from_rgb(0xff, 0x7a, 0x6b);
const CHECK_WHITE: Color32 = Color32::from_rgb(0xe6, 0xe6, 0xea);
const CHECK_RED: Color32 = Color32::from_rgb(0xf0, 0x52, 0x4c);
/// A quest objective's place (the UI's quest marker gold).
const QUEST_MARK: Color32 = Color32::from_rgb(0xf5, 0xc5, 0x4a);
const CARD_END: Color32 = Color32::from_rgb(0x2a, 0x5e, 0x40);
const CARD_FAIL: Color32 = Color32::from_rgb(0x6e, 0x2c, 0x2c);

/// The Story tab's state.
#[derive(Resource)]
pub struct StoryTab {
    /// The `.yarn` file shown.
    pub path: String,
    files: Vec<String>,
    next_poll: f64,
    doc: Option<Doc>,
    /// The selected card (a node's index in the file).
    pub selected: Option<usize>,
    /// The map's middle (in map units) and its zoom.
    pub center: Pos2,
    pub zoom: f32,
    pub fit: bool,
    drag: Option<Drag>,
    /// The conversation ▶ Talk started.
    pub talking: Option<u64>,
    fact_edit: Option<(String, String)>,
    new_fact: String,
    toast: Option<(String, f64, bool)>,
    /// Where things were drawn (shot scripts click them).
    pub drawn_at: HashMap<String, Rect>,
    /// The choice's camera this tab pinned in the corner preview.
    pinned: Option<Entity>,
    /// A spot dragged in the plan, and its transform before.
    plan_drag: Option<(Entity, Transform)>,
    /// The scene view's width over its height, as last drawn.
    view_aspect: f32,
    /// The quest console's line, and what it printed (command, output, an error?).
    pub console_line: String,
    pub console_log: Vec<(String, String, bool)>,
    /// What ⏵ Play every path found, by quest.
    pub plays: HashMap<String, Value>,
    /// Something drawn in the side panel to scroll to once (a `drawn_at` key; shot scripts).
    pub scroll_to: Option<String>,
    /// What the middle shows: the node map, every line, or the story's loose ends.
    pub view: StoryView,
    /// What 🔀 Walk every way found (story.walk's answer), for the file it walked.
    pub walk: Option<Value>,
    /// The line table and the loose ends, as last read (and when).
    lines: Option<(Vec<LineRow>, Vec<LineProblem>, f64)>,
    loose: Option<(Value, f64)>,
    /// The Lines view's filters: text, speaker, status, this file only.
    pub lines_find: String,
    pub lines_speaker: String,
    pub lines_status: String,
    pub lines_here: bool,
    /// 🌐 The language shown beside each line ("" none, `qps` the pseudo-language), only the
    /// lines that need a translator, a new language's code being typed, and the language's
    /// table as last read (story.strings: its coverage and each text by id) and the game's
    /// language (story.language), with when.
    pub lines_lang: String,
    pub lines_todo: bool,
    pub new_lang: String,
    strings: Option<(String, Value, HashMap<String, Value>, f64)>,
    language: Option<(Value, f64)>,
    /// 🐞 Bug reports: the list (story.report's, newest first) and when it was read, the note
    /// being typed, and the report opened (its report.json).
    pub reports: (Vec<Value>, f64),
    pub report_note: String,
    pub report_open: Option<(String, Value)>,
    /// 🎬 Films: how fast a film plays, whether the scene view watches through its camera,
    /// and the film files (read again every few seconds).
    pub film_speed: f64,
    pub film_watch: bool,
    /// Thirds: the frame's thirds and everyone's eyes over the watched film, to judge
    /// how a shot is composed.
    pub film_thirds: bool,
    films: (Vec<String>, f64),
    /// The scene view's own lens while it looks through the film's.
    film_lens_was: Option<f32>,
    /// 🔄 Every way, live: how fast the ways are played, whether only the fewest ways that
    /// make every move are, and the way picked to look at.
    pub sweep_speed: f64,
    pub sweep_cover: bool,
    pub sweep_pick: Option<usize>,
    /// 🔌 Mods: story.mods' answer and when to ask again, and the mod opened.
    pub mods: (Value, f64),
    pub mod_open: Option<String>,
}

/// What the Story tab's middle shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StoryView {
    #[default]
    Map,
    Lines,
    Loose,
}

impl Default for StoryTab {
    fn default() -> Self {
        Self {
            path: "dialogue/keeper.yarn".into(),
            files: Vec::new(),
            next_poll: 0.0,
            doc: None,
            selected: None,
            center: Pos2::ZERO,
            zoom: 1.0,
            fit: true,
            drag: None,
            talking: None,
            fact_edit: None,
            new_fact: String::new(),
            toast: None,
            drawn_at: HashMap::new(),
            pinned: None,
            plan_drag: None,
            view_aspect: 16.0 / 9.0,
            console_line: String::new(),
            console_log: Vec::new(),
            plays: HashMap::new(),
            scroll_to: None,
            view: StoryView::Map,
            walk: None,
            lines: None,
            loose: None,
            lines_find: String::new(),
            lines_speaker: String::new(),
            lines_status: String::new(),
            lines_here: false,
            lines_lang: String::new(),
            lines_todo: false,
            new_lang: String::new(),
            strings: None,
            language: None,
            reports: (Vec::new(), 0.0),
            report_note: String::new(),
            report_open: None,
            film_speed: 1.0,
            film_watch: true,
            film_thirds: false,
            films: (Vec::new(), 0.0),
            film_lens_was: None,
            sweep_speed: engine_script::sweep::SPEED,
            sweep_cover: false,
            sweep_pick: None,
            mods: (Value::Null, 0.0),
            mod_open: None,
        }
    }
}

enum Drag {
    /// A card, and how far it has moved (map units).
    Card(usize, Vec2),
    Pan,
}

/// The file shown, compiled, and where each card goes.
struct Doc {
    path: String,
    text: String,
    stamp: Option<(SystemTime, u64)>,
    /// The layers that have the file: the game's, then the mods' in load order
    /// (engine_script::mods); the text shown is theirs merged.
    layers: Vec<String>,
    /// Each card a mod changes: the last mod that does, and how ("changes", "adds", "same",
    /// "reverts").
    marks: HashMap<String, (String, &'static str)>,
    compiled: Compiled,
    places: Vec<Pos2>,
    sizes: Vec<Vec2>,
    /// A `.quest` file's quest: its stages are the cards.
    quest: Option<QuestDef>,
}

/// Shows `path` ("dialogue/keeper", or a quest: "quests/dawn_parley.quest").
pub fn open(world: &mut World, path: &str) {
    let mut tab = world.resource_mut::<StoryTab>();
    tab.path = if path.ends_with(".quest") {
        path.trim_start_matches("./").to_string()
    } else {
        story::normalize_yarn(path)
    };
    tab.doc = None;
    tab.next_poll = 0.0;
    tab.selected = None;
    tab.fit = true;
}

/// Reads the file, the line table and the loose ends again (after files changed on disk).
pub fn reread(world: &mut World) {
    let mut tab = world.resource_mut::<StoryTab>();
    tab.doc = None;
    tab.next_poll = 0.0;
    tab.lines = None;
    tab.loose = None;
}

/// Selects node `title` of the file shown and brings its card to the middle at full size.
pub fn focus(world: &mut World, title: &str) {
    let mut tab = world.resource_mut::<StoryTab>();
    let Some(doc) = tab.doc.as_ref() else {
        return;
    };
    let Some(i) = doc.compiled.nodes.iter().position(|n| n.title == title) else {
        return;
    };
    let center = doc.places[i] + doc.sizes[i] * 0.5;
    tab.selected = Some(i);
    tab.center = center;
    tab.zoom = 1.0;
    tab.fit = false;
}

pub fn panel(ui: &mut egui::Ui, world: &mut World, editor: &mut Editor) {
    let mut tab = world.remove_resource::<StoryTab>().unwrap_or_default();
    let now = editor::now(world);
    poll(world, &mut tab, now);
    tab.drawn_at.clear();
    egui::Panel::right("story side")
        .resizable(true)
        .default_size(SIDE_W)
        .size_range(260.0..=560.0)
        .show(ui, |ui| {
            ui.set_min_height(ui.available_height());
            // Asked to show a panel, the list jumps to it: an animated scroll keeps its first
            // target's timing, and in a slow or paused frame never gets there.
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .animated(false)
                .show(ui, |ui| {
                    // The panel keeps its width: a row wider than it (a long gauge, a wide
                    // grid) is cut at its edge instead of widening the panel under the map.
                    let room = ui.available_rect_before_wrap();
                    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(room));
                    side(&mut inner, world, editor, &mut tab);
                    let used = Rect::from_min_size(
                        room.min,
                        Vec2::new(room.width(), inner.min_rect().height()),
                    );
                    ui.allocate_rect(used, Sense::hover());
                });
        });
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ui, |ui| {
            tool_bar(ui, world, editor, &mut tab, now);
            match tab.view {
                StoryView::Map => map(ui, world, editor, &mut tab, now),
                StoryView::Lines => lines_view(ui, world, &mut tab, now),
                StoryView::Loose => loose_view(ui, world, &mut tab, now),
            }
        });
    if let Some((text, until, error)) = &tab.toast {
        if now < *until {
            toast(ui, text, *error);
        } else {
            tab.toast = None;
        }
    }
    world.insert_resource(tab);
}

/// Lists the `.yarn` files and reads the one shown again when it changed on disk.
fn poll(world: &World, tab: &mut StoryTab, now: f64) {
    if now < tab.next_poll && tab.doc.is_some() {
        return;
    }
    tab.next_poll = now + 0.5;
    let root = engine_script::scripts_root(world);
    tab.files = story::find_files(&root, story::DIALOGUE_FOLDER, "yarn");
    tab.files
        .extend(story::find_files(&root, story::QUEST_FOLDER, "quest"));
    // Through the mods' layers (engine_script::mods): what the game plays.
    let stamp = engine_script::mods::stamp(&root, &tab.path);
    if tab
        .doc
        .as_ref()
        .is_some_and(|d| d.path == tab.path && d.stamp == stamp)
    {
        return;
    }
    let (text, layers, marks) = layered(&root, &tab.path);
    let (compiled, quest) = if tab.path.ends_with(".quest") {
        quest_doc(&text, &tab.path)
    } else {
        (story::compile_yarn(&text, &tab.path), None)
    };
    let mut sizes: Vec<Vec2> = compiled.nodes.iter().map(card_size).collect();
    if quest.is_some() {
        // A stage's rows (its log, objectives, exits with conditions) are long.
        for s in &mut sizes {
            s.x = QUEST_CARD_W;
        }
    }
    let places = lay_out(&compiled.nodes, &sizes);
    if tab.selected.is_some_and(|i| i >= compiled.nodes.len()) {
        tab.selected = None;
    }
    tab.doc = Some(Doc {
        path: tab.path.clone(),
        text,
        stamp,
        layers,
        marks,
        compiled,
        places,
        sizes,
        quest,
    });
}

/// A story file's text as the game reads it (every layer merged), the layers that have it, and
/// the cards the mods change.
#[allow(clippy::type_complexity)]
fn layered(
    root: &std::path::Path,
    rel: &str,
) -> (String, Vec<String>, HashMap<String, (String, &'static str)>) {
    let src = engine_script::mods::sources(root, rel);
    let layers: Vec<String> = src.iter().map(|(n, _)| n.clone()).collect();
    let mut marks = HashMap::new();
    if src.len() < 2 {
        let text = src
            .first()
            .and_then(|(_, p)| std::fs::read_to_string(p).ok())
            .unwrap_or_default();
        return (text, layers, marks);
    }
    let texts: Vec<(String, String)> = src
        .iter()
        .filter_map(|(n, p)| std::fs::read_to_string(p).ok().map(|t| (n.clone(), t)))
        .collect();
    let m = engine_script::mods::merge(rel, &texts);
    for c in m.changes {
        if c.layer == engine_script::mods::GAME || c.key.is_empty() {
            continue;
        }
        // A quest's stage changes are keyed stages.<id>.<field>: the card is the stage.
        let card = match c.key.strip_prefix("stages.") {
            Some(k) => k.split('.').next().unwrap_or(k).to_string(),
            None => c.key.clone(),
        };
        // The last change to a card marks it ("same" only where nothing else changed it).
        if !(c.kind == "same" && marks.get(&card).is_some_and(|(_, k)| *k != "same")) {
            marks.insert(card, (c.layer.clone(), c.kind));
        }
    }
    (m.text, layers, marks)
}

/// How a mod's change is shown: its sign and colour.
fn mod_kind(kind: &str) -> (&'static str, Color32) {
    match kind {
        "adds" => ("+", MOD_ADD),
        "same" => ("=", MOD_SAME),
        "reverts" => ("↩", MOD_BACK),
        "deletes" => ("−", MOD_BACK),
        _ => ("✏", MOD),
    }
}

/// A `.quest` file as the map draws it: a card per stage ([`quest_nodes`]), and its mistakes.
fn quest_doc(text: &str, path: &str) -> (Compiled, Option<QuestDef>) {
    let mut c = Compiled::default();
    if let Some((line, message)) = story::check_quest(text) {
        c.problems.push(story::Problem { line, message });
    }
    let def = serde_json::from_str::<QuestDef>(text).ok().map(|mut d| {
        if d.id.is_empty() {
            d.id = std::path::Path::new(path)
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
        }
        d
    });
    if let Some(d) = &def {
        c.nodes = quest_nodes(d, text);
    }
    (c, def)
}

/// A quest's stages as cards (The Witcher 3's quest graph, Skyrim's stage list): a row for
/// the stages it waits for, its journal line, each objective (with the place it is marked at),
/// the facts it sets, how it ends the quest, and each exit, whose arrow leaves from its row
/// (orange when a condition takes it, grey once the objectives are done).
fn quest_nodes(def: &QuestDef, text: &str) -> Vec<NodeInfo> {
    let start = def.start_stage();
    def.stage_list()
        .iter()
        .map(|st| {
            let mut lines: Vec<(u32, String)> = Vec::new();
            let row = |lines: &mut Vec<(u32, String)>, s: String| {
                let k = lines.len() as u32 + 1;
                lines.push((k, s));
                k
            };
            if !st.after.is_empty() {
                row(&mut lines, format!("after {}", st.after.join(" + ")));
            }
            if !st.log.is_empty() {
                row(&mut lines, format!("“{}”", st.log));
            }
            for o in &st.objectives {
                row(&mut lines, objective_row(o));
            }
            for (k, v) in &st.set {
                row(&mut lines, format!("${k} = {v}"));
            }
            if let Some(c) = st.cutscene_args() {
                let at = c["at"]["name"]
                    .as_str()
                    .map_or(String::new(), |a| format!(" at {a}"));
                row(
                    &mut lines,
                    format!("plays {}{at}", c["path"].as_str().unwrap_or("")),
                );
            }
            if st.complete {
                row(&mut lines, "✔ completes the quest".into());
            } else if st.fail {
                row(&mut lines, "✖ fails the quest".into());
            } else if st.next.is_empty() {
                row(&mut lines, "✔ then the quest is complete".into());
            }
            let mut links = Vec::new();
            for x in &st.next {
                let how = match &x.when {
                    Some(c) => format!("when {c}"),
                    None => "done".to_string(),
                };
                let r = row(&mut lines, format!("➡ {} · {how}", x.to.join(" + ")));
                for t in &x.to {
                    links.push((t.clone(), how.clone(), r));
                }
            }
            let mut tags = Vec::new();
            if st.id == start {
                tags.push("start".to_string());
            }
            if st.complete {
                tags.push("complete".into());
            }
            if st.fail {
                tags.push("fail".into());
            }
            NodeInfo {
                title: st.id.clone(),
                line: stage_line(text, &st.id),
                position: st.position,
                lines,
                links,
                tags,
                ..Default::default()
            }
        })
        .collect()
}

/// An objective's row: its text, then where it is marked and how it is done.
fn objective_row(o: &ObjectiveDef) -> String {
    let mut s = format!("○ {}", o.text);
    if let Some(r) = &o.reach {
        s.push_str(&format!(" 📍 {r} {} m", o.reach_radius()));
    } else {
        match o.target() {
            Value::String(n) => s.push_str(&format!(" 📍 {n}")),
            Value::Array(a) if a.iter().all(Value::is_string) => {
                let names: Vec<&str> = a.iter().filter_map(Value::as_str).collect();
                s.push_str(&format!(" 📍 {}", names.join(", ")));
            }
            Value::Array(_) => s.push_str(" 📍 a place"),
            _ => {}
        }
    }
    s
}

/// The line of the stage `id`'s `"id"` in the file (for Edit text).
fn stage_line(text: &str, id: &str) -> u32 {
    let a = format!("\"id\": \"{id}\"");
    let b = format!("\"id\":\"{id}\"");
    text.lines()
        .position(|l| l.contains(&a) || l.contains(&b))
        .map_or(1, |i| i as u32 + 1)
}

/// A quest card's row, colored by what it is.
fn quest_line(text: &str, size: f32, width: f32) -> LayoutJob {
    let font = FontId::proportional(size);
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let add = |job: &mut LayoutJob, s: &str, color: Color32| {
        job.append(s, 0.0, TextFormat::simple(font.clone(), color));
    };
    if let Some(rest) = text.strip_prefix("➡ ") {
        let (to, how) = rest.split_once(" · ").unwrap_or((rest, ""));
        add(&mut job, "➡ ", JUMP);
        add(&mut job, to, OPTION);
        add(&mut job, "  ", JUMP);
        add(&mut job, how, if how == "done" { JUMP } else { WHEN });
    } else if let Some(rest) = text.strip_prefix("○ ") {
        let (what, place) = rest.split_once(" 📍 ").unwrap_or((rest, ""));
        add(&mut job, "○ ", theme::TEXT_DIM);
        add(&mut job, what, theme::TEXT);
        if !place.is_empty() {
            add(&mut job, "  📍 ", QUEST_MARK);
            add(&mut job, place, QUEST_MARK);
        }
    } else if text.starts_with('“') {
        add(&mut job, text, COMMENT);
    } else if text.starts_with("after ") {
        add(&mut job, text, WHEN);
    } else if text.starts_with('$') {
        add(&mut job, text, FACT);
    } else if text.starts_with("plays ") {
        add(&mut job, text, COMMAND);
    } else if text.starts_with('✔') {
        add(&mut job, text, NOW);
    } else if text.starts_with('✖') {
        add(&mut job, text, ERROR);
    } else {
        add(&mut job, text, theme::TEXT);
    }
    job
}

fn card_size(n: &NodeInfo) -> Vec2 {
    let when = if n.when.is_empty() { 0.0 } else { LINE_H + 4.0 };
    let lines = n.lines.len().min(CARD_LINES) as f32;
    let more = if n.lines.len() > CARD_LINES { 1.0 } else { 0.0 };
    Vec2::new(CARD_W, TITLE_H + when + (lines + more) * LINE_H + 12.0)
}

/// Each card's top-left: its `position:` header, or by its distance from the start nodes in
/// links (a column each), in file order down a column.
fn lay_out(nodes: &[NodeInfo], sizes: &[Vec2]) -> Vec<Pos2> {
    let mut depth: Vec<Option<usize>> = vec![None; nodes.len()];
    let mut queue = VecDeque::new();
    for (i, n) in nodes.iter().enumerate() {
        if n.title == "Start" || (i == 0 && !nodes.iter().any(|m| m.title == "Start")) {
            depth[i] = Some(0);
            queue.push_back(i);
        }
    }
    while let Some(i) = queue.pop_front() {
        let d = depth[i].unwrap_or(0);
        for (target, _, _) in &nodes[i].links {
            for (j, m) in nodes.iter().enumerate() {
                if &m.title == target && depth[j].is_none() {
                    depth[j] = Some(d + 1);
                    queue.push_back(j);
                }
            }
        }
    }
    let deepest = depth.iter().flatten().max().copied().unwrap_or(0);
    let mut column_y: BTreeMap<usize, f32> = BTreeMap::new();
    nodes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            if let Some((x, y)) = n.position {
                return Pos2::new(x, y);
            }
            let d = depth[i].unwrap_or(deepest + 1);
            let y = column_y.entry(d).or_insert(0.0);
            let at = Pos2::new(d as f32 * COLUMN_W, *y);
            *y += sizes[i].y + GAP;
            at
        })
        .collect()
}

// ------------------------------------------------------------------------------ toolbar

fn tool_bar(
    ui: &mut egui::Ui,
    world: &mut World,
    editor: &mut Editor,
    tab: &mut StoryTab,
    now: f64,
) {
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        for (view, label, tip) in [
            (
                StoryView::Map,
                "🗺 Map",
                "The file's nodes and where they go",
            ),
            (
                StoryView::Lines,
                "📋 Lines",
                "Every line of every .yarn file: its id, who says it, its mood, whether it is a \
                 stand-in or written; for voices and translation",
            ),
            (
                StoryView::Loose,
                "⚠ Loose ends",
                "The story's files checked against each other: facts waited for that nothing \
                 sets, scenes and places that aren't there",
            ),
        ] {
            let b = ui
                .selectable_label(tab.view == view, label)
                .on_hover_text(tip);
            tab.drawn_at.insert(format!("view {label}"), b.rect);
            if b.clicked() {
                tab.view = view;
            }
        }
        ui.separator();
        let mut pick = None;
        egui::ComboBox::from_id_salt("story file")
            .selected_text(RichText::new(&tab.path).monospace())
            .width(260.0)
            .show_ui(ui, |ui| {
                for f in &tab.files {
                    if ui.selectable_label(*f == tab.path, f).clicked() {
                        pick = Some(f.clone());
                    }
                }
            });
        if let Some(p) = pick {
            tab.path = p;
            tab.doc = None;
            tab.next_poll = 0.0;
            tab.selected = None;
            tab.fit = true;
        }
        let playing = editor.mode != Mode::Edit;
        let quest_id = tab
            .doc
            .as_ref()
            .and_then(|d| d.quest.as_ref())
            .map(|q| q.id.clone());
        if let Some(id) = quest_id {
            let stage = tab
                .selected
                .and_then(|i| tab.doc.as_ref()?.compiled.nodes.get(i))
                .map(|n| n.title.clone());
            let go = ui
                .add_enabled(
                    playing && stage.is_some(),
                    egui::Button::new(format!("⏭ Go to stage {}", stage.as_deref().unwrap_or("…"))),
                )
                .on_hover_text(
                    "Puts the quest in the selected stage (started if it wasn't), as Skyrim's \
                     setstage does: its facts are set and its markers go up",
                )
                .on_disabled_hover_text(if playing {
                    "Select a stage's card first"
                } else {
                    "Press Play first: quests run in the game"
                });
            tab.drawn_at.insert("go to stage".into(), go.rect);
            if go.clicked()
                && let Some(stage) = stage
                && let Err(e) = call_api(world, "story.quests", json!({"id": id, "stage": stage}))
            {
                tab.toast = Some((e, now + 5.0, true));
            }
        } else {
            talk_button(ui, world, tab, playing, now);
            walk_button(ui, world, tab, now);
        }
        if ui
            .button("📜 Edit text")
            .on_hover_text("Opens the file in the Scripts tab (at the selected node)")
            .clicked()
        {
            let line = tab
                .selected
                .and_then(|i| tab.doc.as_ref()?.compiled.nodes.get(i))
                .map(|n| n.line);
            show_in_scripts(world, &tab.path, line);
        }
        if ui
            .button("⛶ Fit")
            .on_hover_text("Fits the map in view")
            .clicked()
        {
            tab.fit = true;
        }
        let sight = world
            .get_resource::<engine_script::quest_sight::ShowSight>()
            .is_none_or(|s| s.0);
        let b = ui.selectable_label(sight, "👁 Sight").on_hover_text(
            "Draws the story's sight in the scene while scripts' gizmos show: what each \
             watcher sees (orange, red once they see you), where people leaving are going, the \
             ring over them yellow while the camera holds them there, and who looks back",
        );
        tab.drawn_at.insert("sight".into(), b.rect);
        if b.clicked() {
            world.insert_resource(engine_script::quest_sight::ShowSight(!sight));
        }
        if let Some(doc) = &tab.doc {
            ui.separator();
            if let Some(q) = &doc.quest {
                let stages = q.stage_list();
                let marked = q
                    .all_objectives()
                    .iter()
                    .filter(|o| !o.target().is_null())
                    .count();
                ui.label(theme::dim(format!(
                    "{} · {} stages · {} exits · {marked} marked places",
                    q.title,
                    stages.len(),
                    stages.iter().map(|s| s.next.len()).sum::<usize>(),
                )));
            } else {
                let groups = group_sizes(&doc.compiled.nodes);
                ui.label(theme::dim(format!(
                    "{} nodes · {} node groups · {} facts declared",
                    doc.compiled.nodes.len(),
                    groups.values().filter(|n| **n > 1).count(),
                    doc.compiled.declares.len()
                )));
            }
            if let Some(p) = doc.compiled.problems.first() {
                let more = doc.compiled.problems.len() - 1;
                let text = if more > 0 {
                    format!("⚠ line {}: {} (+{more})", p.line, p.message)
                } else {
                    format!("⚠ line {}: {}", p.line, p.message)
                };
                if ui
                    .add(egui::Label::new(RichText::new(text).color(ERROR)).sense(Sense::click()))
                    .on_hover_text("Click to see it in the Scripts tab")
                    .clicked()
                {
                    show_in_scripts(world, &tab.path, Some(p.line));
                }
            }
        }
    });
    ui.add_space(2.0);
}

/// ▶ Talk from the selected node (or Start).
fn talk_button(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab, playing: bool, now: f64) {
    let node = tab
        .selected
        .and_then(|i| tab.doc.as_ref()?.compiled.nodes.get(i))
        .map(|n| n.title.clone())
        .unwrap_or_else(|| "Start".into());
    let talk = ui
        .add_enabled(playing, egui::Button::new(format!("▶ Talk from {node}")))
        .on_hover_text(
            "Starts this file's conversation at the selected node, a line at a time; its \
             commands run on the script whose conversation prop is this file",
        )
        .on_disabled_hover_text("Press Play first: conversations run in the game");
    tab.drawn_at.insert("talk".into(), talk.rect);
    if talk.clicked() {
        talk_from(world, tab, &node, now);
    }
}

/// 🔀 Walk every way: plays the conversation from the selected node (or Start) every way
/// it can go, with nothing done in the world (story.walk); the lines no way reached are
/// marked on the cards and listed in the side panel.
fn walk_button(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab, now: f64) {
    let node = tab
        .selected
        .and_then(|i| tab.doc.as_ref()?.compiled.nodes.get(i))
        .map(|n| n.title.clone())
        .unwrap_or_else(|| "Start".into());
    let b = ui.button("🔀 Walk every way").on_hover_text(
        "Plays the conversation from the selected node (or Start) every way it can go, as a \
         tester would: each option in turn, each skill check passing and failing, with \
         nothing done in the world. Lines no way reaches are marked red on the cards",
    );
    tab.drawn_at.insert("walk".into(), b.rect);
    if b.clicked() {
        walk_from(world, tab, &node, now);
    }
}

/// Walks this file from `node` (story.walk) and keeps what it found.
pub fn walk_from(world: &mut World, tab: &mut StoryTab, node: &str, now: f64) {
    let mut args = json!({"path": tab.path, "node": node});
    if let Some(owner) = owner_of(world, &tab.path) {
        args["owner"] = json!(owner);
    }
    match call_api(world, "story.walk", args) {
        Ok(r) => {
            tab.toast = Some((
                format!(
                    "{} ways · {} of {} lines reached",
                    r["ways"].as_array().map_or(0, Vec::len),
                    r["lines_reached"],
                    r["lines"]
                ),
                now + 4.0,
                false,
            ));
            tab.walk = Some(r);
        }
        Err(e) => tab.toast = Some((e, now + 6.0, true)),
    }
}

/// The lines of the file shown that the last walk never reached.
fn never_reached(tab: &StoryTab) -> HashSet<u32> {
    let Some(w) = &tab.walk else {
        return HashSet::new();
    };
    w["unreached"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|u| u["file"].as_str() == Some(tab.path.as_str()))
        .filter_map(|u| u["line"].as_u64().map(|n| n as u32))
        .collect()
}

/// The side panel's account of the last walk: each way (what was picked, where it ended, what
/// it set) and the lines no way reached.
fn walked(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    let Some(w) = tab.walk.clone() else {
        return;
    };
    if w["path"].as_str() != Some(tab.path.as_str()) {
        return;
    }
    let top = ui.cursor().min;
    ui.horizontal(|ui| {
        heading(ui, "🔀 Every way through");
        if ui
            .small_button("✖")
            .on_hover_text("Forget the walk")
            .clicked()
        {
            tab.walk = None;
        }
    });
    let ways = w["ways"].as_array().cloned().unwrap_or_default();
    let (lines, hit) = (
        w["lines"].as_u64().unwrap_or(0),
        w["lines_reached"].as_u64().unwrap_or(0),
    );
    ui.label(theme::dim(format!(
        "From {} · {} ways{} · {hit} of {lines} lines reached",
        w["node"].as_str().unwrap_or("Start"),
        ways.len(),
        if w["cut_short"] == json!(true) {
            " (cut short)"
        } else {
            ""
        }
    )));
    let frac = if lines > 0 {
        hit as f32 / lines as f32
    } else {
        1.0
    };
    let bar = ui.allocate_space(Vec2::new(ui.available_width(), 6.0)).1;
    ui.painter()
        .rect_filled(bar, 3.0, ERROR.gamma_multiply(0.45));
    ui.painter().rect_filled(
        Rect::from_min_size(bar.min, Vec2::new(bar.width() * frac, bar.height())),
        3.0,
        NOW.gamma_multiply(0.8),
    );
    ui.add_space(4.0);
    for (k, way) in ways.iter().enumerate().take(24) {
        let picks: Vec<&str> = way["picks"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let ended = way["ended"].as_str().unwrap_or("");
        let color = match ended {
            "error" => ERROR,
            "end" | "stop" => theme::TEXT,
            _ => theme::TEXT_DIM,
        };
        let mut job = LayoutJob::default();
        let f = FontId::proportional(12.5);
        job.append(
            &format!("{}. ", k + 1),
            0.0,
            TextFormat::simple(f.clone(), theme::TEXT_DIM),
        );
        job.append(
            &if picks.is_empty() {
                "(no choice)".to_string()
            } else {
                picks.join(" › ")
            },
            0.0,
            TextFormat::simple(f.clone(), OPTION),
        );
        job.append(
            &format!("  ➡ {}", way["node"].as_str().unwrap_or(ended)),
            0.0,
            TextFormat::simple(f.clone(), color),
        );
        if let Some(m) = way["sets"].as_object().filter(|m| !m.is_empty()) {
            let sets: Vec<String> = m.iter().map(|(k, v)| format!("${k} = {v}")).collect();
            job.append(
                &format!("   {}", sets.join(", ")),
                0.0,
                TextFormat::simple(FontId::monospace(11.0), FACT),
            );
        }
        if let Some(e) = way["error"].as_str() {
            job.append(
                &format!("   {e}"),
                0.0,
                TextFormat::simple(f.clone(), ERROR),
            );
        }
        job.wrap.max_width = ui.available_width();
        ui.label(job);
    }
    if ways.len() > 24 {
        ui.label(theme::dim(format!("… {} more", ways.len() - 24)));
    }
    let never = w["unreached"].as_array().cloned().unwrap_or_default();
    if !never.is_empty() {
        ui.add_space(4.0);
        ui.label(RichText::new(format!("Never reached ({})", never.len())).color(ERROR));
        for u in never.iter().take(16) {
            let text = format!(
                "{}:{}  {}",
                u["node"].as_str().unwrap_or(""),
                u["line"],
                u["text"].as_str().unwrap_or("")
            );
            if ui
                .add(
                    egui::Label::new(RichText::new(short(&text, 70)).color(theme::TEXT_DIM))
                        .sense(Sense::click()),
                )
                .on_hover_text("Click to see it in the Scripts tab")
                .clicked()
            {
                let file = u["file"].as_str().unwrap_or("").to_string();
                show_in_scripts(world, &file, u["line"].as_u64().map(|n| n as u32));
            }
        }
    }
    tab.drawn_at
        .insert("walked".into(), Rect::from_min_max(top, ui.cursor().min));
    ui.add_space(8.0);
}

/// A status's chip color: stand-in amber, draft blue, written green, final bright, rework red.
fn status_color(status: &str) -> Color32 {
    match status {
        "stand_in" => Color32::from_rgb(0xe8, 0xa8, 0x48),
        "draft" => Color32::from_rgb(0x6c, 0xa8, 0xff),
        "written" => Color32::from_rgb(0x6c, 0xd8, 0x8c),
        "final" => Color32::from_rgb(0x9c, 0xf0, 0x6c),
        "rework" => ERROR,
        _ => theme::TEXT_DIM,
    }
}

/// A chip that says more on hover.
fn chip_tip(ui: &mut egui::Ui, text: &str, color: Color32, tip: &str) {
    let g = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::monospace(11.0), color);
    let size = g.size() + Vec2::new(10.0, 4.0);
    let (r, resp) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(r, 4.0, color.gamma_multiply(0.16));
    ui.painter().galley(r.min + Vec2::new(5.0, 2.0), g, color);
    resp.on_hover_text(tip);
}

fn chip(ui: &mut egui::Ui, text: &str, color: Color32) {
    let g = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::monospace(11.0), color);
    let size = g.size() + Vec2::new(10.0, 4.0);
    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(r, 4.0, color.gamma_multiply(0.16));
    ui.painter().galley(r.min + Vec2::new(5.0, 2.0), g, color);
}

/// The Lines view: every line of every .yarn file, as a recording script or a translator's
/// sheet reads it, with its stable id, who says it, its mood and how far its writing is.
fn lines_view(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab, now: f64) {
    let root = engine_script::scripts_root(world);
    if tab.lines.as_ref().is_none_or(|l| now - l.2 > 2.0) {
        let (rows, problems) = engine_script::lines::line_table(&root, None);
        tab.lines = Some((rows, problems, now));
    }
    let Some((rows, problems, _)) = tab.lines.clone() else {
        return;
    };
    let outer = ui.available_rect_before_wrap();
    ui.painter().rect_filled(outer, 0.0, CANVAS_BG);
    let mut speakers: Vec<String> = rows
        .iter()
        .filter(|r| r.kind != "option")
        .map(|r| r.speaker.clone())
        .collect();
    speakers.sort();
    speakers.dedup();
    let mut by_status: BTreeMap<String, usize> = BTreeMap::new();
    for r in &rows {
        *by_status.entry(r.status.clone()).or_default() += 1;
    }
    let bare = rows.iter().filter(|r| r.id.is_empty()).count();
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.label(
            RichText::new(format!("{} lines", rows.len()))
                .strong()
                .size(15.0)
                .color(theme::TEXT),
        );
        for (st, n) in &by_status {
            let label = if st.is_empty() {
                format!("{n} unmarked")
            } else {
                format!("{n} {}", st.replace('_', "-"))
            };
            chip(ui, &label, status_color(st));
        }
        if bare > 0 {
            chip(ui, &format!("{bare} without an id"), ERROR);
        } else {
            chip(ui, "every line has an id", NOW);
        }
        ui.separator();
        let tag = ui
            .add_enabled(bare > 0, egui::Button::new("🏷 Give lines ids"))
            .on_hover_text(
                "Writes a #line: id on every line that has none (8 hex digits, unique in the \
                 project). An id never changes once written: voices and translations stay \
                 with their lines whatever happens to the text",
            );
        tab.drawn_at.insert("tag lines".into(), tag.rect);
        if tag.clicked() {
            match call_api(world, "story.tag_lines", json!({})) {
                Ok(r) => {
                    tab.toast = Some((format!("{} lines given ids", r["tagged"]), now + 4.0, false))
                }
                Err(e) => tab.toast = Some((e, now + 6.0, true)),
            }
            tab.lines = None;
            tab.doc = None;
            tab.next_poll = 0.0;
        }
        let export = ui.button("💾 Export lines.csv").on_hover_text(
            "Writes dialogue/lines.csv: a row a line (id, speaker, text, mood, status, file, \
             node, line, lock), for a recording script or a translator. Each row's lock is a \
             hash of its text: compare a new table with an old one to see what changed",
        );
        if export.clicked() {
            match call_api(world, "story.lines", json!({"csv": "dialogue/lines.csv"})) {
                Ok(_) => tab.toast = Some(("Wrote dialogue/lines.csv".into(), now + 4.0, false)),
                Err(e) => tab.toast = Some((e, now + 6.0, true)),
            }
        }
    });
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.label("🔍");
        ui.add(
            egui::TextEdit::singleline(&mut tab.lines_find)
                .hint_text("Find in the text, a speaker, an id…")
                .desired_width(240.0),
        );
        egui::ComboBox::from_id_salt("lines speaker")
            .selected_text(if tab.lines_speaker.is_empty() {
                "Anyone".to_string()
            } else {
                tab.lines_speaker.clone()
            })
            .width(150.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut tab.lines_speaker, String::new(), "Anyone");
                for sp in &speakers {
                    let label = if sp.is_empty() {
                        "(nobody named)"
                    } else if sp == "_" {
                        "_ (whoever you talk to)"
                    } else {
                        sp.as_str()
                    };
                    ui.selectable_value(&mut tab.lines_speaker, sp.clone(), label);
                }
            });
        egui::ComboBox::from_id_salt("lines status")
            .selected_text(if tab.lines_status.is_empty() {
                "Any status".to_string()
            } else {
                tab.lines_status.replace('_', "-")
            })
            .width(120.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut tab.lines_status, String::new(), "Any status");
                for st in engine_script::lines::STATUSES {
                    ui.selectable_value(
                        &mut tab.lines_status,
                        st.to_string(),
                        st.replace('_', "-"),
                    );
                }
            });
        ui.checkbox(&mut tab.lines_here, format!("Only {}", tab.path));
    });
    translation_bar(ui, world, tab, now);
    for (f, l, m) in &problems {
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            ui.label(RichText::new(format!("⚠ {f}:{l} {m}")).color(ERROR));
        });
    }
    ui.add_space(4.0);
    let find = tab.lines_find.to_lowercase();
    let lang = tab.lines_lang.clone();
    let pseudo = lang == engine_script::translate::PSEUDO;
    let words: HashMap<String, Value> = match &tab.strings {
        Some((l, _, map, _)) if *l == lang => map.clone(),
        _ => HashMap::new(),
    };
    let row_id = |r: &LineRow| engine_script::translate::row_id(&r.file, &r.node, r.line, &r.id);
    let needs = |id: &str| {
        !tab.lines_todo
            || pseudo
            || words
                .get(id)
                .is_none_or(|e| matches!(e["state"].as_str(), Some("missing" | "stale")))
    };
    let shown: Vec<&LineRow> = rows
        .iter()
        .filter(|r| tab.lines_speaker.is_empty() || r.speaker == tab.lines_speaker)
        .filter(|r| tab.lines_status.is_empty() || r.status == tab.lines_status)
        .filter(|r| !tab.lines_here || r.file == tab.path)
        .filter(|r| {
            find.is_empty()
                || r.text.to_lowercase().contains(&find)
                || r.speaker.to_lowercase().contains(&find)
                || r.id.contains(&find)
                || words.get(&row_id(r)).is_some_and(|e| {
                    e["text"]
                        .as_str()
                        .is_some_and(|t| t.to_lowercase().contains(&find))
                })
        })
        .filter(|r| lang.is_empty() || needs(&row_id(r)))
        .collect();
    // With a language: the other texts it translates (topics, names, the quests').
    let others: Vec<Value> = if lang.is_empty() || pseudo || tab.lines_here {
        Vec::new()
    } else {
        let mut v: Vec<Value> = words
            .values()
            .filter(|e| {
                !matches!(
                    e["source"]["kind"].as_str(),
                    Some("line" | "option" | "group")
                )
            })
            .filter(|e| needs(e["source"]["id"].as_str().unwrap_or("")))
            .filter(|e| {
                find.is_empty()
                    || e["source"]["text"]
                        .as_str()
                        .is_some_and(|t| t.to_lowercase().contains(&find))
                    || e["text"]
                        .as_str()
                        .is_some_and(|t| t.to_lowercase().contains(&find))
            })
            .cloned()
            .collect();
        v.sort_by_key(|e| e["order"].as_u64().unwrap_or(0));
        v
    };
    let mut open = None;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("story lines")
                .striped(true)
                .spacing(Vec2::new(14.0, 5.0))
                .min_col_width(40.0)
                .show(ui, |ui| {
                    let width = if lang.is_empty() { 96 } else { 70 };
                    let mut heads = vec!["  id", "who", "line"];
                    let lang_head = if pseudo {
                        "qps (pseudo)".to_string()
                    } else {
                        lang.clone()
                    };
                    if !lang.is_empty() {
                        heads.push(&lang_head);
                    }
                    heads.extend(["mood", "status", "where"]);
                    for h in heads {
                        ui.label(RichText::new(h).small().color(theme::TEXT_DIM));
                    }
                    ui.end_row();
                    let mut last_file = "";
                    for r in shown {
                        if r.file != last_file {
                            last_file = &r.file;
                            ui.label(
                                RichText::new(format!("  {}", r.file))
                                    .strong()
                                    .color(theme::ACCENT),
                            );
                            ui.end_row();
                        }
                        ui.label(
                            RichText::new(format!(
                                "  {}",
                                if r.id.is_empty() {
                                    "—"
                                } else {
                                    r.id.as_str()
                                }
                            ))
                            .monospace()
                            .size(11.5)
                            .color(if r.id.is_empty() {
                                ERROR
                            } else {
                                theme::TEXT_DIM
                            }),
                        );
                        let who = match (r.kind.as_str(), r.speaker.as_str()) {
                            ("option", _) => "› you".to_string(),
                            (_, "_") => "(whoever you talk to)".to_string(),
                            (_, "") => "".to_string(),
                            (_, s) => s.to_string(),
                        };
                        ui.label(RichText::new(who).color(if r.kind == "option" {
                            OPTION
                        } else {
                            SPEAKER
                        }));
                        let text = ui.add(
                            egui::Label::new(RichText::new(short(&r.text, width)).color(
                                if r.kind == "option" {
                                    OPTION
                                } else {
                                    theme::TEXT
                                },
                            ))
                            .sense(Sense::click()),
                        );
                        let text = if r.note.is_empty() {
                            text
                        } else {
                            text.on_hover_text(format!("Note: {}", r.note))
                        };
                        if text.clicked() {
                            open = Some((r.file.clone(), r.line));
                        }
                        if !lang.is_empty() {
                            translation_cell(ui, words.get(&row_id(r)), &r.text, pseudo, width);
                        }
                        if r.mood.is_empty() {
                            ui.label("");
                        } else {
                            chip(ui, &r.mood, WHEN);
                        }
                        if r.status.is_empty() {
                            ui.label(theme::dim("—"));
                        } else {
                            chip(ui, &r.status.replace('_', "-"), status_color(&r.status));
                        }
                        ui.label(
                            RichText::new(format!("{} :{}", r.node, r.line))
                                .monospace()
                                .size(11.0)
                                .color(theme::TEXT_DIM),
                        );
                        ui.end_row();
                    }
                    if !others.is_empty() {
                        ui.label(
                            RichText::new("  Topics, names and the quests' texts")
                                .strong()
                                .color(theme::ACCENT),
                        );
                        ui.end_row();
                    }
                    for e in &others {
                        let src = &e["source"];
                        let id = src["id"].as_str().unwrap_or("");
                        ui.label(
                            RichText::new(format!("  {}", short(id, 26)))
                                .monospace()
                                .size(11.5)
                                .color(theme::TEXT_DIM),
                        );
                        ui.label(RichText::new(src["kind"].as_str().unwrap_or("")).color(SPEAKER));
                        let t = src["text"].as_str().unwrap_or("");
                        ui.label(RichText::new(short(t, width)).color(theme::TEXT))
                            .on_hover_text(src["note"].as_str().unwrap_or(""));
                        translation_cell(ui, Some(e), t, false, width);
                        ui.label("");
                        ui.label("");
                        ui.label(
                            RichText::new(src["file"].as_str().unwrap_or(""))
                                .monospace()
                                .size(11.0)
                                .color(theme::TEXT_DIM),
                        );
                        ui.end_row();
                    }
                });
        });
    if let Some((f, l)) = open {
        show_in_scripts(world, &f, Some(l));
    }
}

/// A text's translation as the Lines view shows it: translated, by a stand-in, stale (the
/// line changed since: what it said then on hover) or missing; in the pseudo-language, as
/// the game would show it.
fn translation_cell(ui: &mut egui::Ui, e: Option<&Value>, src: &str, pseudo: bool, width: usize) {
    if pseudo {
        ui.label(
            RichText::new(short(&engine_script::translate::pseudo(src), width + 12))
                .color(theme::TEXT),
        );
        return;
    }
    let text = e.and_then(|e| e["text"].as_str()).unwrap_or("");
    match e.and_then(|e| e["state"].as_str()).unwrap_or("missing") {
        "translated" => {
            ui.label(RichText::new(short(text, width)).color(LANG_DONE));
        }
        "stand_in" => {
            ui.label(RichText::new(short(text, width)).color(status_color("stand_in")))
                .on_hover_text("A stand-in translation, not a translator's");
        }
        "stale" => {
            let was = e.and_then(|e| e["was"].as_str()).unwrap_or("");
            ui.label(RichText::new(format!("⟳ {}", short(text, width - 2))).color(WHEN))
                .on_hover_text(format!(
                    "The line changed since this was translated.\nThen: {}\nNow: {src}",
                    if was.is_empty() { "(not known)" } else { was }
                ));
        }
        _ => {
            ui.label(RichText::new("— missing").color(ERROR.gamma_multiply(0.8)));
        }
    }
}

/// The Lines view's language row: the language shown beside each line (its table's coverage,
/// writing it, starting a new one), and the language the game shows.
fn translation_bar(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab, now: f64) {
    use engine_script::translate::PSEUDO;
    if tab.language.as_ref().is_none_or(|l| now - l.1 > 2.0)
        && let Ok(v) = call_api(world, "story.language", json!({}))
    {
        tab.language = Some((v, now));
    }
    let lang = tab.lines_lang.clone();
    let stale = tab
        .strings
        .as_ref()
        .is_none_or(|(l, _, _, at)| *l != lang || now - at > 2.0);
    if !lang.is_empty() && lang != PSEUDO && stale {
        match call_api(world, "story.strings", json!({"lang": lang, "rows": true})) {
            Ok(v) => {
                let mut map = HashMap::new();
                for (i, e) in v["rows"].as_array().into_iter().flatten().enumerate() {
                    if let Some(id) = e["source"]["id"].as_str() {
                        let mut e = e.clone();
                        e["order"] = json!(i);
                        map.insert(id.to_string(), e);
                    }
                }
                tab.strings = Some((lang.clone(), v["coverage"].clone(), map, now));
            }
            Err(e) => tab.toast = Some((e, now + 6.0, true)),
        }
    }
    let (game, langs) = match &tab.language {
        Some((v, _)) => (
            if v["as_written"] == json!(true) {
                String::new()
            } else {
                v["lang"].as_str().unwrap_or("").to_string()
            },
            v["languages"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default(),
        ),
        None => (String::new(), Vec::new()),
    };
    let name = |l: &str| match l {
        "" => "— none —".to_string(),
        PSEUDO => "qps · pseudo".to_string(),
        l => l.to_string(),
    };
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.label(RichText::new("🌐 Translation").color(theme::TEXT));
        let combo = egui::ComboBox::from_id_salt("lines lang")
            .selected_text(name(&lang))
            .width(110.0)
            .show_ui(ui, |ui| {
                for l in std::iter::once(String::new()).chain(langs.iter().cloned()) {
                    let label = name(&l);
                    ui.selectable_value(&mut tab.lines_lang, l, label);
                }
            });
        tab.drawn_at
            .insert("lines lang".into(), combo.response.rect);
        ui.add(
            egui::TextEdit::singleline(&mut tab.new_lang)
                .hint_text("de, pt-BR…")
                .desired_width(64.0),
        );
        let start = ui
            .add_enabled(!tab.new_lang.trim().is_empty(), egui::Button::new("+ New"))
            .on_hover_text(
                "Starts a table for this language: strings/<code>.csv, a row for every line, \
                 option, topic, name and quest text, untranslated, for a translator",
            );
        if start.clicked() {
            let code = tab.new_lang.trim().to_string();
            match call_api(world, "story.strings", json!({"lang": code, "write": true})) {
                Ok(_) => {
                    tab.toast = Some((format!("Wrote strings/{code}.csv"), now + 4.0, false));
                    tab.lines_lang = code;
                    tab.new_lang.clear();
                    tab.language = None;
                    tab.strings = None;
                }
                Err(e) => tab.toast = Some((e, now + 6.0, true)),
            }
        }
        if lang == PSEUDO {
            chip(ui, "every text accented, longer, in brackets", WHEN);
        } else if let Some((l, c, _, _)) = &tab.strings
            && *l == lang
            && !lang.is_empty()
        {
            let n = |k: &str| c[k].as_u64().unwrap_or(0);
            coverage_bar(
                ui,
                n("count"),
                &[
                    (n("translated"), LANG_DONE),
                    (n("stand_in"), status_color("stand_in")),
                    (n("stale"), WHEN),
                    (n("missing"), ERROR),
                ],
            );
            chip(ui, &format!("{} translated", n("translated")), LANG_DONE);
            if n("stand_in") > 0 {
                chip(
                    ui,
                    &format!("{} stand-in", n("stand_in")),
                    status_color("stand_in"),
                );
            }
            if n("stale") > 0 {
                chip(ui, &format!("{} stale", n("stale")), WHEN);
            }
            if n("missing") > 0 {
                chip(ui, &format!("{} missing", n("missing")), ERROR);
            }
            let problems = c["problems"].as_array().map_or(0, Vec::len);
            if problems > 0 {
                let tip: Vec<String> = c["problems"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .take(12)
                    .map(|p| {
                        format!(
                            "{}: {}",
                            p[0].as_str().unwrap_or(""),
                            p[1].as_str().unwrap_or("")
                        )
                    })
                    .collect();
                chip_tip(ui, &format!("⚠ {problems}"), ERROR, &tip.join("\n"));
            }
            ui.checkbox(&mut tab.lines_todo, "Only what needs a translator");
            let write = ui
                .button(format!("💾 Write strings/{lang}.csv"))
                .on_hover_text(
                    "Writes the table as it should be now, keeping every translation: new \
                     lines added untranslated, lines taken out of the story taken out, and a \
                     line whose text changed since its translation marked stale with what it \
                     said then, until the translator clears the mark",
                );
            if write.clicked() {
                match call_api(world, "story.strings", json!({"lang": lang, "write": true})) {
                    Ok(r) => {
                        let w = &r["written"];
                        let n = |k: &str| w[k].as_array().map_or(0, Vec::len);
                        tab.toast = Some((
                            format!(
                                "Wrote strings/{lang}.csv: {} new, {} marked stale, {} gone",
                                n("added"),
                                n("stale"),
                                n("removed")
                            ),
                            now + 5.0,
                            false,
                        ));
                    }
                    Err(e) => tab.toast = Some((e, now + 6.0, true)),
                }
                tab.strings = None;
            }
        }
        ui.separator();
        ui.label(RichText::new("🔊 The game shows").color(theme::TEXT));
        let mut pick = game.clone();
        let combo = egui::ComboBox::from_id_salt("game lang")
            .selected_text(if game.is_empty() {
                "as written".to_string()
            } else {
                name(&game)
            })
            .width(110.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut pick, String::new(), "as written");
                for l in &langs {
                    ui.selectable_value(&mut pick, l.clone(), name(l));
                }
            });
        tab.drawn_at.insert("game lang".into(), combo.response.rect);
        if pick != game {
            match call_api(world, "story.language", json!({"lang": pick})) {
                Ok(v) => tab.language = Some((v, now)),
                Err(e) => tab.toast = Some((e, now + 6.0, true)),
            }
        }
    });
}

/// A thin bar of how far a table is: each part's share in its colour.
fn coverage_bar(ui: &mut egui::Ui, count: u64, parts: &[(u64, Color32)]) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(150.0, 10.0), Sense::hover());
    ui.painter().rect_filled(r, 3.0, GRID);
    if count == 0 {
        return;
    }
    let mut x = r.min.x;
    for (n, c) in parts {
        let w = r.width() * *n as f32 / count as f32;
        if w > 0.0 {
            ui.painter().rect_filled(
                Rect::from_min_size(Pos2::new(x, r.min.y), Vec2::new(w, r.height())),
                0.0,
                *c,
            );
        }
        x += w;
    }
}

/// The Loose ends view: the story's files checked against each other (story.loose_ends).
fn loose_view(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab, now: f64) {
    if tab.loose.as_ref().is_none_or(|l| now - l.1 > 2.0) {
        match call_api(world, "story.loose_ends", json!({})) {
            Ok(r) => tab.loose = Some((r, now)),
            Err(e) => {
                ui.label(RichText::new(e).color(ERROR));
                return;
            }
        }
    }
    let Some((r, _)) = tab.loose.clone() else {
        return;
    };
    let outer = ui.available_rect_before_wrap();
    ui.painter().rect_filled(outer, 0.0, CANVAS_BG);
    ui.add_space(6.0);
    let (errors, notes) = (
        r["errors"].as_u64().unwrap_or(0),
        r["notes"].as_u64().unwrap_or(0),
    );
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.label(
            RichText::new(if errors == 0 {
                "No loose ends".to_string()
            } else {
                format!("{errors} loose end{}", if errors == 1 { "" } else { "s" })
            })
            .strong()
            .size(15.0)
            .color(if errors == 0 { NOW } else { ERROR }),
        );
        ui.label(theme::dim(format!(
            "{notes} notes · {} files read: every .yarn, .quest, .luau and .places",
            r["files"]
        )));
    });
    let mut open = None;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(4.0);
            for e in r["ends"].as_array().into_iter().flatten() {
                let error = e["severity"] == json!("error");
                let ask = e["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("waits for the game"));
                let (mark, color) = match (error, ask) {
                    (true, _) => ("✖", ERROR),
                    (false, true) => ("➡", SPEAKER),
                    _ => ("•", theme::TEXT_DIM),
                };
                ui.horizontal(|ui| {
                    ui.add_space(10.0);
                    ui.label(RichText::new(mark).color(color));
                    let place = ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "{}:{}",
                                e["file"].as_str().unwrap_or(""),
                                e["line"]
                            ))
                            .monospace()
                            .size(11.5)
                            .color(theme::ACCENT),
                        )
                        .sense(Sense::click()),
                    );
                    if place.clicked() {
                        open = Some((
                            e["file"].as_str().unwrap_or("").to_string(),
                            e["line"].as_u64().unwrap_or(0) as u32,
                        ));
                    }
                    ui.label(
                        RichText::new(e["message"].as_str().unwrap_or("")).color(if error {
                            theme::TEXT
                        } else {
                            theme::TEXT_DIM
                        }),
                    );
                });
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                heading(ui, "Facts: who waits for each, and who sets it");
            });
            egui::Grid::new("loose facts")
                .striped(true)
                .spacing(Vec2::new(16.0, 4.0))
                .show(ui, |ui| {
                    for h in ["  fact", "waited for in", "set by"] {
                        ui.label(RichText::new(h).small().color(theme::TEXT_DIM));
                    }
                    ui.end_row();
                    let at = |l: &Value| -> String {
                        let list: Vec<String> = l
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|a| format!("{}:{}", a[0].as_str().unwrap_or(""), a[1]))
                            .collect();
                        let n = list.len();
                        let mut s = list.into_iter().take(2).collect::<Vec<_>>().join(", ");
                        if n > 2 {
                            s += &format!(" +{}", n - 2);
                        }
                        s
                    };
                    for f in r["facts"].as_array().into_iter().flatten() {
                        let set = at(&f["set_by"]);
                        let read = at(&f["read_by"]);
                        let game = f["game"] == json!(true);
                        ui.label(
                            RichText::new(format!("  ${}", f["name"].as_str().unwrap_or("")))
                                .monospace()
                                .color(FACT),
                        );
                        ui.label(theme::dim(if read.is_empty() {
                            "—".to_string()
                        } else {
                            read
                        }));
                        let (text, color) = match (set.is_empty(), game) {
                            (_, true) if set.is_empty() => ("the game".to_string(), SPEAKER),
                            (true, false) => ("nothing".to_string(), ERROR),
                            _ => (set, theme::TEXT_DIM),
                        };
                        ui.label(RichText::new(text).color(color));
                        ui.end_row();
                    }
                });
        });
    if let Some((f, l)) = open {
        show_in_scripts(world, &f, Some(l));
    }
}

/// Starts a conversation of this file at `node`, a line at a time.
fn talk_from(world: &mut World, tab: &mut StoryTab, node: &str, now: f64) {
    let owner = owner_of(world, &tab.path);
    let mut args = json!({"path": tab.path, "node": node, "headless": true, "step": true});
    if let Some(name) = owner {
        args["owner"] = json!(name);
    }
    match call_api(world, "story.start", args) {
        Ok(v) => tab.talking = v["id"].as_u64(),
        Err(e) => tab.toast = Some((e, now + 5.0, true)),
    }
}

/// The name of the entity whose script talks from `path` (its `conversation` prop, set on the
/// entity or the class's default).
fn owner_of(world: &mut World, path: &str) -> Option<String> {
    let want = story::normalize_yarn(path);
    let mut q = world.query::<(&Name, &Script)>();
    let scripted: Vec<(String, Script)> = q
        .iter(world)
        .map(|(n, s)| (n.as_str().to_string(), s.clone()))
        .collect();
    scripted.into_iter().find_map(|(name, s)| {
        let set = s
            .props
            .get("conversation")
            .and_then(Value::as_str)
            .map(str::to_string);
        let talks = set.or_else(|| {
            engine_script::props::of(world, &s.path)
                .ok()?
                .into_iter()
                .find(|p| p.name == "conversation")?
                .default
                .as_str()
                .map(str::to_string)
        });
        talks
            .is_some_and(|c| story::normalize_yarn(&c) == want)
            .then_some(name)
    })
}

pub fn show_in_scripts(world: &mut World, path: &str, line: Option<u32>) {
    world.resource_scope(|world, mut scripts: Mut<crate::scripts::ScriptsTab>| {
        crate::scripts::open(world, &mut scripts, path, line)
    });
    let mut dock = world.resource_mut::<EditorDock>();
    if let Some(at) = dock.0.find_tab(&Tab::Scripts) {
        let _ = dock.0.set_active_tab(at);
    }
}

fn group_sizes(nodes: &[NodeInfo]) -> HashMap<&str, usize> {
    let mut out: HashMap<&str, usize> = HashMap::new();
    for n in nodes {
        *out.entry(n.title.as_str()).or_default() += 1;
    }
    out
}

// ---------------------------------------------------------------------------------- map

/// Live state for the map: the conversation of this file to show, and how often each node
/// was left.
struct Live {
    run: Option<RunInfo>,
    visits: BTreeMap<String, u32>,
    /// A quest file's quest, where it is.
    quest: Option<QuestRun>,
}

fn live(world: &World, tab: &StoryTab) -> Live {
    let runs = world.get_resource::<StoryRuns>();
    let run = runs.and_then(|r| {
        tab.talking
            .and_then(|id| r.get(id))
            .filter(|x| x.path == tab.path)
            .or_else(|| r.runs.iter().rev().find(|x| x.path == tab.path && !x.bark))
            .cloned()
    });
    let visits = world
        .get_resource::<StoryFacts>()
        .map(|f| f.visits.clone())
        .unwrap_or_default();
    let quest = tab
        .doc
        .as_ref()
        .and_then(|d| d.quest.as_ref())
        .and_then(|q| world.get_resource::<QuestBook>()?.runs.get(&q.id).cloned());
    Live { run, visits, quest }
}

fn map(ui: &mut egui::Ui, world: &mut World, editor: &mut Editor, tab: &mut StoryTab, now: f64) {
    let outer = ui.available_rect_before_wrap();
    let response = ui.allocate_rect(outer, Sense::click_and_drag());
    let painter = ui.painter_at(outer);
    painter.rect_filled(outer, 0.0, CANVAS_BG);
    let Some(doc) = tab.doc.as_ref() else {
        return;
    };
    let nodes = &doc.compiled.nodes;
    if nodes.is_empty() {
        painter.text(
            outer.center(),
            Align2::CENTER_CENTER,
            if doc.text.is_empty() {
                format!("{} is empty or missing: pick a file above", tab.path)
            } else {
                "No nodes: a node is headers (title: Name), ---, its lines, then ===".into()
            },
            FontId::proportional(14.0),
            theme::TEXT_DIM,
        );
        return;
    }
    let places: Vec<Pos2> = (0..nodes.len())
        .map(|i| match &tab.drag {
            Some(Drag::Card(j, by)) if *j == i => doc.places[i] + *by,
            _ => doc.places[i],
        })
        .collect();
    let bounds = places
        .iter()
        .zip(&doc.sizes)
        .fold(Rect::NOTHING, |r, (p, s)| {
            r.union(Rect::from_min_size(*p, *s))
        });
    if tab.fit {
        tab.fit = false;
        let r = bounds.expand(50.0);
        tab.center = r.center();
        tab.zoom = (outer.width() / r.width())
            .min(outer.height() / r.height())
            .clamp(0.3, 1.0);
    }
    // Wheel zooms about the pointer; dragging the background (or with the right or middle
    // button anywhere) pans.
    if let Some(hover) = response.hover_pos() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            let before = to_map(outer, tab, hover);
            tab.zoom = (tab.zoom * (scroll * 0.0015).exp()).clamp(0.25, 2.0);
            let after = to_map(outer, tab, hover);
            tab.center += before - after;
        }
    }
    let zoom = tab.zoom;
    let to_screen = |p: Pos2| outer.center() + (p - tab.center) * zoom;
    let rects: Vec<Rect> = places
        .iter()
        .zip(&doc.sizes)
        .map(|(p, s)| Rect::from_min_size(to_screen(*p), *s * zoom))
        .collect();

    // The grid.
    let step = 40.0 * zoom;
    if step > 6.0 {
        let o = to_screen(Pos2::ZERO);
        let mut x = outer.left() + (o.x - outer.left()).rem_euclid(step);
        while x < outer.right() {
            painter.line_segment(
                [Pos2::new(x, outer.top()), Pos2::new(x, outer.bottom())],
                Stroke::new(1.0, GRID),
            );
            x += step;
        }
        let mut y = outer.top() + (o.y - outer.top()).rem_euclid(step);
        while y < outer.bottom() {
            painter.line_segment(
                [Pos2::new(outer.left(), y), Pos2::new(outer.right(), y)],
                Stroke::new(1.0, GRID),
            );
            y += step;
        }
    }

    let live = live(world, tab);
    let quest = doc.quest.is_some();
    let current = live
        .run
        .as_ref()
        .filter(|r| !r.done)
        .map(|r| (r.node.clone(), r.node_line));
    let taken: HashSet<&str> = live
        .run
        .as_ref()
        .map(|r| r.taken.iter().map(String::as_str).collect())
        .unwrap_or_default();
    let groups = group_sizes(nodes);
    let spot_names = engine_script::spots::spot_names(world);
    let never = never_reached(tab);
    let facts = world
        .get_resource::<StoryFacts>()
        .cloned()
        .unwrap_or_default();
    let settings = world
        .get_resource::<StorySettings>()
        .cloned()
        .unwrap_or_default();

    // Arrows first, under the cards.
    for (i, n) in nodes.iter().enumerate() {
        // The row each leaves from: the last one shown at or before its line (a jump under an
        // option leaves from the option's row). Those whose rows are cut off leave from the
        // card's foot, one above the other, each labeled.
        let rows: Vec<Option<usize>> = n
            .links
            .iter()
            .map(|(_, _, line)| {
                n.lines
                    .iter()
                    .rposition(|(l, _)| l <= line)
                    .filter(|r| *r < CARD_LINES)
            })
            .collect();
        let hidden = rows.iter().filter(|r| r.is_none()).count();
        let mut below = 0;
        for (k, (target, how, _)) in n.links.iter().enumerate() {
            let row = rows[k];
            let from_y = match row {
                Some(r) => {
                    rects[i].top() + (TITLE_H + when_h(n) + (r as f32 + 0.5) * LINE_H) * zoom
                }
                None => {
                    below += 1;
                    let up = (hidden - below) as f32 * 15.0 + 9.0;
                    (rects[i].bottom() - up * zoom).max(rects[i].center().y)
                }
            };
            for (j, m) in nodes.iter().enumerate() {
                if &m.title != target {
                    continue;
                }
                let a = Pos2::new(rects[i].right(), from_y);
                let b = Pos2::new(rects[j].left(), rects[j].top() + TITLE_H * 0.5 * zoom);
                let color = match how.as_str() {
                    "jump" | "done" => JUMP,
                    "detour" => DETOUR,
                    h if quest && h.starts_with("when ") => WHEN,
                    _ => OPTION,
                };
                let lit = match &live.quest {
                    Some(q) => q.reached(&m.title) && q.passed.contains(&n.title),
                    None => {
                        current.as_ref().is_some_and(|(t, _)| t == &m.title)
                            && taken.contains(n.title.as_str())
                    }
                };
                let stroke = Stroke::new(if lit { 2.6 } else { 1.7 } * zoom.max(0.6), color);
                let pts = arrow_path(a, b, i == j, k);
                if how == "detour" {
                    let line: Vec<Pos2> = flatten(&pts);
                    painter.extend(Shape::dashed_line(&line, stroke, 7.0, 5.0));
                } else {
                    painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                        pts,
                        false,
                        Color32::TRANSPARENT,
                        stroke,
                    ));
                }
                arrow_head(
                    &painter,
                    pts[3],
                    pts[3] - pts[2],
                    9.0 * zoom.max(0.6),
                    color,
                );
                if how != "jump" && how != "detour" && row.is_none() {
                    // The option's text, near where the arrow leaves.
                    painter.text(
                        a + Vec2::new(8.0, -8.0),
                        Align2::LEFT_BOTTOM,
                        short(how, 28),
                        FontId::proportional(11.0 * zoom.max(0.7)),
                        color,
                    );
                }
            }
        }
    }

    // The cards.
    let mut clicked_card = None;
    let mut double_card = None;
    let pointer = ui.input(|i| i.pointer.interact_pos());
    let over_card = pointer.and_then(|p| rects.iter().rposition(|r| r.contains(p)));
    for (i, n) in nodes.iter().enumerate() {
        let r = rects[i];
        if !r.intersects(outer) {
            continue;
        }
        tab.drawn_at.insert(format!("node {}", n.title), r);
        let (is_now, was) = match &live.quest {
            Some(q) => (q.active.contains(&n.title), q.passed.contains(&n.title)),
            None => (
                current
                    .as_ref()
                    .is_some_and(|(t, line)| *t == n.title && (*line == 0 || *line == n.line)),
                taken.contains(n.title.as_str()),
            ),
        };
        let selected = tab.selected == Some(i);
        let round = 6.0 * zoom;
        if is_now {
            let pulse = 0.5 + 0.5 * (now * 4.0).sin() as f32;
            painter.rect_filled(
                r.expand(6.0 * zoom),
                round + 4.0,
                NOW.gamma_multiply(0.18 + 0.2 * pulse),
            );
        }
        painter.rect_filled(
            r,
            round,
            if was {
                mix(CARD_BG, TAKEN, 0.45)
            } else {
                CARD_BG
            },
        );
        let in_group = groups.get(n.title.as_str()).copied().unwrap_or(1) > 1;
        let title_rect = Rect::from_min_size(r.min, Vec2::new(r.width(), TITLE_H * zoom));
        painter.rect_filled(
            title_rect,
            egui::CornerRadius {
                nw: round as u8,
                ne: round as u8,
                sw: 0,
                se: 0,
            },
            if n.tags.iter().any(|t| t == "complete") {
                CARD_END
            } else if n.tags.iter().any(|t| t == "fail") {
                CARD_FAIL
            } else if in_group {
                CARD_GROUP
            } else {
                CARD_TITLE
            },
        );
        let font = |size: f32| FontId::proportional(size * zoom);
        let mono = |size: f32| FontId::monospace(size * zoom);
        let title = if n.tags.iter().any(|t| t == "start") {
            format!("▶ {}", n.title)
        } else {
            n.title.clone()
        };
        painter.text(
            title_rect.left_center() + Vec2::new(10.0 * zoom, 0.0),
            Align2::LEFT_CENTER,
            title,
            font(14.5),
            Color32::WHITE,
        );
        // A node group's nodes share a title: the mods' changes are keyed by title and when.
        let mark = doc
            .marks
            .get(&engine_script::mods::node_key_of(&n.title, &n.when));
        if let Some((layer, kind)) = mark {
            // 🔌 The mod that changes the card (the last loaded, which wins).
            let (sign, color) = mod_kind(kind);
            let right =
                title_rect.right() - if quest && (is_now || was) { 44.0 } else { 8.0 } * zoom;
            let g = painter.layout_no_wrap(format!("🔌{sign} {layer}"), font(11.5), color);
            let chip = Rect::from_min_size(
                Pos2::new(
                    right - g.size().x - 10.0 * zoom,
                    title_rect.center().y - 9.0 * zoom,
                ),
                Vec2::new(g.size().x + 10.0 * zoom, 18.0 * zoom),
            );
            painter.rect_filled(chip, 9.0 * zoom, Color32::from_rgb(0x1e, 0x18, 0x2c));
            painter.rect_stroke(
                chip,
                9.0 * zoom,
                Stroke::new(1.0, color),
                StrokeKind::Inside,
            );
            painter.galley(
                chip.left_center() + Vec2::new(5.0 * zoom, -g.size().y * 0.5),
                g,
                color,
            );
        }
        if quest && (is_now || was) {
            painter.text(
                Pos2::new(title_rect.right() - 8.0 * zoom, title_rect.center().y),
                Align2::RIGHT_CENTER,
                if is_now { "now" } else { "✔" },
                font(11.5),
                if is_now { NOW } else { FACT },
            );
        }
        // Right of the title: which of a group it is, and how often it was left.
        let mut right = title_rect.right() - 8.0 * zoom;
        let left_n = if quest {
            0
        } else {
            live.visits.get(&n.title).copied().unwrap_or(0)
        };
        if left_n > 0 {
            let g = painter.text(
                Pos2::new(right, title_rect.center().y),
                Align2::RIGHT_CENTER,
                format!("×{left_n}"),
                mono(12.0),
                FACT,
            );
            right = g.left() - 8.0 * zoom;
        }
        if in_group {
            let k = nodes[..=i].iter().filter(|m| m.title == n.title).count();
            painter.text(
                Pos2::new(right, title_rect.center().y),
                Align2::RIGHT_CENTER,
                format!("{k} of {}", groups[n.title.as_str()]),
                font(11.5),
                Color32::from_rgb(0xd8, 0xc8, 0xff),
            );
        }
        let mut y = title_rect.bottom() + 5.0 * zoom;
        if !n.when.is_empty() {
            let mut x = r.left() + 8.0 * zoom;
            for w in &n.when {
                let text = if w == "once" || w == "always" {
                    w.clone()
                } else {
                    short(w, 30)
                };
                let g = painter.layout_no_wrap(format!("when {text}"), mono(11.0), WHEN);
                let chip =
                    Rect::from_min_size(Pos2::new(x, y), g.size() + Vec2::new(10.0, 4.0) * zoom);
                painter.rect_filled(chip, 4.0 * zoom, WHEN.gamma_multiply(0.16));
                painter.galley(chip.min + Vec2::new(5.0, 2.0) * zoom, g, WHEN);
                x = chip.right() + 5.0 * zoom;
            }
            y += (LINE_H + 4.0) * zoom;
        }
        for (k, (line, text)) in n.lines.iter().enumerate() {
            if k >= CARD_LINES {
                painter.text(
                    Pos2::new(r.left() + 10.0 * zoom, y + LINE_H * 0.5 * zoom),
                    Align2::LEFT_CENTER,
                    format!("… {} more", n.lines.len() - CARD_LINES),
                    font(11.5),
                    theme::TEXT_DIM,
                );
                break;
            }
            let said_now = live
                .run
                .as_ref()
                .filter(|run| !run.done)
                .and_then(|run| run.lines.last())
                .is_some_and(|l| l.line == *line && is_now);
            if never.contains(line) {
                // No way through the conversation reaches it (🔀 Walk every way).
                let band = Rect::from_min_size(
                    Pos2::new(r.left() + 3.0 * zoom, y),
                    Vec2::new(r.width() - 6.0 * zoom, LINE_H * zoom),
                );
                painter.rect_filled(band, 3.0 * zoom, ERROR.gamma_multiply(0.16));
                painter.rect_filled(
                    Rect::from_min_size(band.min, Vec2::new(3.0 * zoom, band.height())),
                    1.5 * zoom,
                    ERROR,
                );
            }
            if said_now {
                painter.rect_filled(
                    Rect::from_min_size(
                        Pos2::new(r.left() + 3.0 * zoom, y),
                        Vec2::new(r.width() - 6.0 * zoom, LINE_H * zoom),
                    ),
                    3.0 * zoom,
                    NOW.gamma_multiply(0.25),
                );
            }
            // On the right of an option: its spot when it is walked to ("○ ear", red when
            // the scene has no spot of that name), and its check with the odds the scene's
            // facts give ("🎲 8 58%", red for a red check).
            let mut right = r.right() - 7.0 * zoom;
            if let Some(o) = n.options.iter().find(|o| o.line == *line) {
                let mut chips: Vec<(LayoutJob, Color32)> = Vec::new();
                if let Some(name) = &o.spot {
                    let missing = !spot_names.contains(name);
                    let (mark, color) = match (missing, o.fallback) {
                        (true, _) => ("⚠", ERROR),
                        (false, true) => ("○", SPOT_COOL),
                        (false, false) => ("○", SPOT_WARM),
                    };
                    let mut job = LayoutJob::default();
                    job.append(
                        &format!("{mark} {name}"),
                        0.0,
                        TextFormat::simple(mono(10.5), color),
                    );
                    chips.push((job, color));
                }
                if let Some((skill, difficulty)) = &o.check {
                    let (target, chance) = static_odds(
                        &doc.compiled.declares,
                        &facts,
                        &settings,
                        skill,
                        *difficulty,
                    );
                    chips.push(check_chip(o.red, target, chance, mono(10.5)));
                }
                for (job, color) in chips {
                    let g = ui.fonts_mut(|f| f.layout_job(job));
                    let size = g.size() + Vec2::new(10.0, 3.0) * zoom;
                    let chip = Rect::from_min_size(
                        Pos2::new(right - size.x, y + (LINE_H * zoom - size.y) * 0.5),
                        size,
                    );
                    painter.rect_filled(chip, 4.0 * zoom, color.gamma_multiply(0.15));
                    painter.galley(chip.min + Vec2::new(5.0, 1.5) * zoom, g, color);
                    right = chip.left() - 4.0 * zoom;
                }
            }
            let width = right - r.left() - 12.0 * zoom;
            let job = if quest {
                quest_line(text, 12.0 * zoom, width.max(20.0))
            } else {
                card_line(text, 12.0 * zoom, width.max(20.0))
            };
            let g = ui.fonts_mut(|f| f.layout_job(job));
            painter.galley(
                Pos2::new(
                    r.left() + 10.0 * zoom,
                    y + (LINE_H * zoom - g.size().y) * 0.5,
                ),
                g,
                theme::TEXT,
            );
            y += LINE_H * zoom;
        }
        let edge = if is_now {
            Stroke::new(2.4, NOW)
        } else if selected {
            Stroke::new(2.0, theme::ACCENT)
        } else if let Some((_, kind)) = mark {
            Stroke::new(1.6, mod_kind(kind).1)
        } else {
            Stroke::new(1.0, Color32::from_rgb(0x3a, 0x3d, 0x44))
        };
        painter.rect_stroke(r, round, edge, StrokeKind::Outside);
        if over_card == Some(i) {
            if response.double_clicked() {
                double_card = Some(i);
            } else if response.clicked() || response.drag_started_by(egui::PointerButton::Primary) {
                clicked_card = Some(i);
            }
        }
    }

    // 🔌 A file the mods change: what the map shows is the game's with theirs merged in.
    let mods: Vec<&String> = doc
        .layers
        .iter()
        .filter(|l| *l != engine_script::mods::GAME)
        .collect();
    if !mods.is_empty() {
        let names = mods
            .iter()
            .map(|m| m.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let text = if doc
            .layers
            .first()
            .is_some_and(|l| l == engine_script::mods::GAME)
        {
            format!(
                "🔌 As the game reads it: the game's file with {names} merged in ({} of its cards \
                 changed)",
                doc.marks.len()
            )
        } else {
            format!("🔌 {names}'s own file: the game has none")
        };
        let g = painter.layout_no_wrap(text, FontId::proportional(13.0), MOD);
        let r = Rect::from_min_size(
            outer.left_top() + Vec2::new(10.0, 10.0),
            g.size() + Vec2::new(16.0, 10.0),
        );
        painter.rect_filled(r, 5.0, Color32::from_rgb(0x1e, 0x18, 0x2c));
        painter.rect_stroke(r, 5.0, Stroke::new(1.0, MOD), StrokeKind::Inside);
        painter.galley(r.min + Vec2::new(8.0, 5.0), g, MOD);
    }

    // Dragging: a card moves (written to the file when let go); the background pans.
    if response.drag_started_by(egui::PointerButton::Primary) {
        tab.drag = Some(match over_card {
            Some(i) => Drag::Card(i, Vec2::ZERO),
            None => Drag::Pan,
        });
    } else if response.drag_started() {
        tab.drag = Some(Drag::Pan);
    }
    if response.dragged() {
        let d = response.drag_delta() / zoom;
        match &mut tab.drag {
            Some(Drag::Card(_, by)) => *by += d,
            Some(Drag::Pan) => tab.center -= d,
            None => {}
        }
    }
    if response.drag_stopped() {
        if let Some(Drag::Card(i, by)) = tab.drag.take()
            && by.length() > 1.0
        {
            let at = places[i];
            if quest {
                // A stage's place is its "position" in the file: moved for this look only.
                if let Some(d) = tab.doc.as_mut() {
                    d.places[i] = at;
                }
            } else {
                place_card(world, tab, i, at, now);
            }
        }
        tab.drag = None;
    }
    if let Some(i) = clicked_card {
        tab.selected = Some(i);
    } else if response.clicked() && over_card.is_none() {
        tab.selected = None;
    }
    if let Some(i) = double_card
        && let Some(n) = tab.doc.as_ref().and_then(|d| d.compiled.nodes.get(i))
    {
        let line = n.line;
        let path = tab.path.clone();
        show_in_scripts(world, &path, Some(line));
    }
    let _ = editor;

    // Corner: what the map shows.
    let hint = if live
        .quest
        .as_ref()
        .is_some_and(|q| q.state == QuestState::Active)
    {
        "LIVE · green: the stages the quest is in · tinted: the way it came"
    } else if quest {
        "A quest's stages: each exit an arrow (orange: taken when its condition holds, grey: once \
         the objectives are done) · 📍 marked in the world · select one, then Go to stage"
    } else if live.run.as_ref().is_some_and(|r| !r.done) {
        "LIVE · the green card is where the conversation is"
    } else {
        "Drag a card to move it (saved in its position: header) · double-click to edit · wheel zooms"
    };
    painter.text(
        outer.left_bottom() + Vec2::new(10.0, -10.0),
        Align2::LEFT_BOTTOM,
        hint,
        FontId::proportional(12.0),
        theme::TEXT_DIM,
    );
}

fn when_h(n: &NodeInfo) -> f32 {
    if n.when.is_empty() { 0.0 } else { LINE_H + 4.0 }
}

fn to_map(outer: Rect, tab: &StoryTab, screen: Pos2) -> Pos2 {
    tab.center + (screen - outer.center()) / tab.zoom
}

/// A curve from `a` (a card's right side) to `b` (another's left side); a loop back to its
/// own card goes round above it. `k` spreads the arrows leaving one card.
fn arrow_path(a: Pos2, b: Pos2, own: bool, k: usize) -> [Pos2; 4] {
    if own {
        let up = 40.0 + 10.0 * k as f32;
        return [a, a + Vec2::new(60.0, -up), b + Vec2::new(-60.0, -up), b];
    }
    let dx = ((b.x - a.x).abs() * 0.5).max(60.0);
    [a, a + Vec2::new(dx, 0.0), b - Vec2::new(dx, 0.0), b]
}

fn flatten(pts: &[Pos2; 4]) -> Vec<Pos2> {
    (0..=24)
        .map(|i| {
            let t = i as f32 / 24.0;
            let u = 1.0 - t;
            let p = pts[0].to_vec2() * u * u * u
                + pts[1].to_vec2() * 3.0 * u * u * t
                + pts[2].to_vec2() * 3.0 * u * t * t
                + pts[3].to_vec2() * t * t * t;
            p.to_pos2()
        })
        .collect()
}

fn arrow_head(p: &egui::Painter, tip: Pos2, dir: Vec2, size: f32, color: Color32) {
    let d = if dir.length() < 1e-3 {
        Vec2::X
    } else {
        dir.normalized()
    };
    let n = Vec2::new(-d.y, d.x);
    p.add(Shape::convex_polygon(
        vec![
            tip,
            tip - d * size + n * size * 0.5,
            tip - d * size - n * size * 0.5,
        ],
        color,
        Stroke::NONE,
    ));
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

fn short(text: &str, n: usize) -> String {
    if text.chars().count() <= n {
        text.to_string()
    } else {
        format!("{}…", text.chars().take(n - 1).collect::<String>())
    }
}

/// A check's odds as people read them: "58%".
fn percent(chance: f64) -> String {
    format!("{}%", (chance * 100.0).round() as i64)
}

/// Green when likely, amber when about even, red when unlikely.
fn odds_color(chance: f64) -> Color32 {
    if chance >= 0.67 {
        ODDS_GOOD
    } else if chance >= 0.34 {
        ODDS_EVEN
    } else {
        ODDS_BAD
    }
}

/// `8`, `2.5`, `-1`.
fn num(x: f64) -> String {
    if x.fract() == 0.0 {
        format!("{}", x as i64)
    } else {
        format!("{x:.1}")
    }
}

/// `+2`, `−1` (a bonus).
fn signed(x: f64) -> String {
    if x < 0.0 {
        format!("−{}", num(-x))
    } else {
        format!("+{}", num(x))
    }
}

/// A check's chip: the dice, what to reach (white, or red for a red check) and the odds in
/// their color: "🎲 8 58%". Its color is the chip's tint.
fn check_chip(red: bool, target: f64, chance: f64, font: FontId) -> (LayoutJob, Color32) {
    let kind = if red { CHECK_RED } else { CHECK_WHITE };
    let mut job = LayoutJob::default();
    job.append(
        &format!("🎲 {}", num(target)),
        0.0,
        TextFormat::simple(font.clone(), kind),
    );
    job.append(
        &percent(chance),
        5.0,
        TextFormat::simple(font, odds_color(chance)),
    );
    (job, kind)
}

/// A check's target and odds before it is offered: the chooser's skill from its
/// `$skill_<name>` fact (or the file's `<<declare>>` of it), the luck so far and the difficulty
/// setting. The bonuses the moment brings come once it is offered (the panel shows those).
fn static_odds(
    declares: &[(String, Value)],
    facts: &StoryFacts,
    settings: &StorySettings,
    skill: &str,
    difficulty: f64,
) -> (f64, f64) {
    let key = format!("skill_{skill}");
    let value = facts
        .values
        .get(&key)
        .or_else(|| declares.iter().find(|(k, _)| *k == key).map(|(_, v)| v))
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let luck = if settings.luck {
        facts.luck as f64
    } else {
        0.0
    };
    let target = difficulty + settings.shift();
    (
        target,
        story::check_chance(&settings.dice, value + luck, target),
    )
}

/// A card's line: `Speaker: text` with the speaker colored, options and line groups with
/// their arrows, commands in their own color, `{expressions}` and `$facts` picked out.
fn card_line(text: &str, size: f32, width: f32) -> LayoutJob {
    let font = FontId::proportional(size);
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let add = |job: &mut LayoutJob, s: &str, color: Color32| {
        job.append(s, 0.0, TextFormat::simple(font.clone(), color));
    };
    if text.starts_with("<<") {
        add(&mut job, text, COMMAND);
        return job;
    }
    let (mark, rest, color) = if let Some(r) = text.strip_prefix("-> ") {
        ("› ", r, OPTION)
    } else if let Some(r) = text.strip_prefix("=> ") {
        ("» ", r, GROUP_LINE)
    } else {
        ("", text, theme::TEXT)
    };
    if !mark.is_empty() {
        add(&mut job, mark, color);
    }
    let rest = match rest.split_once(": ") {
        Some((who, said))
            if !who.is_empty() && who.len() <= 40 && !who.contains(['{', '<', '$', '"']) =>
        {
            add(&mut job, who, SPEAKER);
            add(&mut job, ": ", theme::TEXT_DIM);
            said
        }
        _ => rest,
    };
    // `{...}` and `$name` in the text.
    let mut plain = String::new();
    let mut chars = rest.chars().peekable();
    let base = if mark.is_empty() { theme::TEXT } else { color };
    while let Some(c) = chars.next() {
        if c == '{' {
            add(&mut job, &std::mem::take(&mut plain), base);
            let mut inner = String::from("{");
            for d in chars.by_ref() {
                inner.push(d);
                if d == '}' {
                    break;
                }
            }
            add(&mut job, &inner, FACT);
        } else {
            plain.push(c);
        }
    }
    add(&mut job, &plain, base);
    job
}

/// Writes the card's place into its node's `position:` header (adding the header after its
/// title line if it has none).
fn place_card(world: &mut World, tab: &mut StoryTab, i: usize, at: Pos2, now: f64) {
    let Some(doc) = tab.doc.as_mut() else {
        return;
    };
    let Some(n) = doc.compiled.nodes.get(i) else {
        return;
    };
    // A file a mod changes is shown merged: saving it would write the mod's nodes into the
    // game's file, so its cards move for this look only.
    if doc.layers.iter().any(|l| l != engine_script::mods::GAME) {
        doc.places[i] = at;
        tab.toast = Some((
            format!(
                "Moved for this look only: {} changes this file (its cards are saved in the \
                 game's own file with the mod off)",
                doc.layers
                    .iter()
                    .filter(|l| *l != engine_script::mods::GAME)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            now + 5.0,
            false,
        ));
        return;
    }
    let mut lines: Vec<String> = doc.text.lines().map(str::to_string).collect();
    let title_line = (n.line as usize).saturating_sub(1);
    // The node's headers: from its first header line to its `---`.
    let mut start = title_line;
    while start > 0 {
        let l = lines[start - 1].trim();
        if l.is_empty() || l == "===" || l.starts_with("//") || !l.contains(':') {
            break;
        }
        start -= 1;
    }
    let mut end = title_line;
    while end < lines.len() && lines[end].trim() != "---" {
        end += 1;
    }
    let header = format!("position: {},{}", at.x.round() as i64, at.y.round() as i64);
    match (start..end).find(|k| lines[*k].trim_start().starts_with("position:")) {
        Some(k) => lines[k] = header,
        None => {
            let k = (start..end)
                .find(|k| lines[*k].trim_start().starts_with("title:"))
                .unwrap_or(start);
            lines.insert(k + 1, header);
        }
    }
    let mut text = lines.join("\n");
    if doc.text.ends_with('\n') {
        text.push('\n');
    }
    match call_api(
        world,
        "script.write",
        json!({"path": doc.path, "source": text}),
    ) {
        Ok(_) => {
            doc.places[i] = at;
            doc.text = text.clone();
            doc.compiled = story::compile_yarn(&text, &doc.path);
            doc.stamp = engine_script::mods::stamp(&engine_script::scripts_root(world), &doc.path);
        }
        Err(e) => tab.toast = Some((format!("Can't save the card's place: {e}"), now + 5.0, true)),
    }
}

// --------------------------------------------------------------------------------- side

fn side(ui: &mut egui::Ui, world: &mut World, editor: &mut Editor, tab: &mut StoryTab) {
    let playing = editor.mode != Mode::Edit;
    // A sweep going (or just done) comes first: the conversations it plays change the height
    // of everything above it as they go.
    let swept = world.get_resource::<Sweep>().is_some();
    if swept {
        sweep_panel(ui, world, tab, playing);
        ui.add_space(8.0);
    }
    conversation(ui, world, tab, playing);
    ui.add_space(8.0);
    walked(ui, world, tab);
    checks(ui, world, tab);
    walk_plan(ui, world, editor, tab);
    // Each section in its own child of the side's width: one row wider than the side cuts
    // inside its own section instead of widening every section after it.
    let w = ui.available_width();
    type Section = fn(&mut egui::Ui, &mut World, &mut StoryTab);
    let sections: [Section; 32] = [
        facts,
        law_panel,
        bouts_panel,
        disguise_panel,
        case_panel,
        rumour_panel,
        purge_panel,
        companion_panel,
        road_panel,
        fair_panel,
        lodge_panel,
        chase_panel,
        stranger_panel,
        warrant_panel,
        fish_panel,
        bones_panel,
        sick_panel,
        wounds_panel,
        arms_panel,
        offices_panel,
        curfew_panel,
        necro_panel,
        rev_panel,
        con_panel,
        sa_panel,
        bd_panel,
        hv_panel,
        mc_panel,
        mt_panel,
        ch_panel,
        cm_panel,
        ld_panel,
    ];
    for section in sections {
        fenced(ui, w, |ui| section(ui, world, tab));
    }
    ui.add_space(8.0);
    film_panel(ui, world, editor, tab, playing);
    if !swept {
        sweep_panel(ui, world, tab, playing);
    }
    reports_panel(ui, world, tab, playing);
    mods_panel(ui, world, tab);
    quests(ui, world, tab, playing);
    ui.add_space(8.0);
    story_console(ui, world, tab, playing);
    ui.add_space(8.0);
    story_events(ui, world);
    stage_steps(ui, world);
}

/// Runs `add` in a child of `width` at the cursor, and takes up only that width and the
/// height it used: a row wider than `width` is cut at the side's edge, and the sections after
/// it keep their width.
fn fenced(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    let mut room = ui.available_rect_before_wrap();
    room.set_width(width);
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(room));
    add(&mut inner);
    let h = inner.min_rect().height();
    // A section with nothing to show takes no room (nor the spacing after it).
    if h > 0.5 {
        ui.allocate_rect(
            Rect::from_min_size(room.min, Vec2::new(width, h)),
            Sense::hover(),
        );
    }
}

/// Skyrim's quest console: setstage, sqo, startquest, set, wait, visit, talk... on the running
/// story. Enter runs the line; ↑ takes the last one again.
fn story_console(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab, playing: bool) {
    heading(ui, "🔧 Console");
    if !playing {
        ui.label(theme::dim(
            "In Play: setstage, sqo, startquest, set, get, wait, visit, talk, event, play, \
             walk, lines, taglines, loose (type help for all).",
        ));
        return;
    }
    let shown = tab.console_log.len().saturating_sub(8);
    for (cmd, out, err) in &tab.console_log[shown..] {
        ui.label(
            RichText::new(format!("> {cmd}"))
                .monospace()
                .small()
                .color(theme::TEXT_DIM),
        );
        ui.label(RichText::new(out).monospace().small().color(if *err {
            ERROR
        } else {
            theme::TEXT
        }));
    }
    let edit = ui.add(
        egui::TextEdit::singleline(&mut tab.console_line)
            .font(egui::TextStyle::Monospace)
            .hint_text("setstage wolf_bounty collect")
            .desired_width(f32::INFINITY),
    );
    tab.drawn_at.insert("console".into(), edit.rect);
    if tab.scroll_to.as_deref() == Some("console") {
        edit.scroll_to_me(Some(egui::Align::Max));
        tab.scroll_to = None;
    }
    if edit.has_focus()
        && ui.input(|i| i.key_pressed(egui::Key::ArrowUp))
        && let Some((last, _, _)) = tab.console_log.last()
    {
        tab.console_line = last.clone();
    }
    if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        run_console(world, tab);
        edit.request_focus();
    }
}

/// Runs the console's line (also for shot scripts).
pub fn run_console(world: &mut World, tab: &mut StoryTab) {
    let line = std::mem::take(&mut tab.console_line);
    if line.trim().is_empty() {
        return;
    }
    let (out, err) = match call_api(world, "story.console", json!({ "command": line })) {
        Ok(v) => (v["output"].as_str().unwrap_or("").to_string(), false),
        Err(e) => (e, true),
    };
    tab.console_log.push((line, out, err));
    if tab.console_log.len() > 40 {
        tab.console_log.remove(0);
    }
}

/// What happened lately that quests listen for (kills, uses, places entered, talks, the
/// RPG's takes and crimes), newest first.
fn story_events(ui: &mut egui::Ui, world: &mut World) {
    let Ok(v) = call_api(world, "story.events", json!({})) else {
        return;
    };
    let events = v["events"].as_array().cloned().unwrap_or_default();
    egui::CollapsingHeader::new(
        RichText::new(format!("⚡ Story events ({})", events.len()))
            .strong()
            .color(theme::TEXT),
    )
    .id_salt("story events")
    .default_open(true)
    .show(ui, |ui| {
        if events.is_empty() {
            ui.label(theme::dim(
                "Kills, uses, places entered and left, talks, checks, and what the RPG sends \
                 (take, crime, buy, learn...) show here; quests start and count from them.",
            ));
        }
        for e in events.iter().rev().take(10) {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if let Some(h) = e["hours"].as_f64() {
                    ui.label(
                        RichText::new(format!(
                            "{:02}:{:02}",
                            (h % 24.0) as u32,
                            ((h * 60.0) % 60.0) as u32
                        ))
                        .monospace()
                        .small()
                        .color(theme::TEXT_DIM),
                    );
                }
                ui.label(
                    RichText::new(e["kind"].as_str().unwrap_or("?"))
                        .small()
                        .strong()
                        .color(WHEN),
                );
                ui.label(
                    RichText::new(e["text"].as_str().unwrap_or(""))
                        .small()
                        .color(theme::TEXT),
                );
            });
        }
    });
}

/// What quest stages did as they began (who came in, which scene started, what was given) and
/// what a game doesn't have yet (a stand-in, in orange), newest first.
fn stage_steps(ui: &mut egui::Ui, world: &mut World) {
    let lines: Vec<String> = world
        .get_resource::<engine_script::quest_do::StageLog>()
        .map(|l| l.lines.iter().rev().take(12).cloned().collect())
        .unwrap_or_default();
    egui::CollapsingHeader::new(
        RichText::new(format!("🎬 Stage steps ({})", lines.len()))
            .strong()
            .color(theme::TEXT),
    )
    .id_salt("stage steps")
    .default_open(true)
    .show(ui, |ui| {
        // Who is on an errand a stage gave (NPC AI's: ask, search, follow), and what it said.
        let errands: Vec<(String, String)> = world
            .get_resource::<engine_script::quest_world::StoryWorld>()
            .map(|sw| {
                sw.errands
                    .iter()
                    .map(|st| {
                        let name = st.action["errand_name"].as_str().unwrap_or_default();
                        let said: Vec<&str> = ["arrive", "ask", "found", "searched", "lost"]
                            .into_iter()
                            .filter(|k| engine_script::quest_world::has_happened(sw, k, name))
                            .collect();
                        let said = if said.is_empty() {
                            "under way".to_string()
                        } else {
                            format!("said: {}", said.join(", "))
                        };
                        (
                            engine_script::quest_errands::describe(&st.action),
                            format!("{name} · stage {} · {said}", st.stage),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        for (what, how) in &errands {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("➡ {what}"))
                        .small()
                        .color(theme::ACCENT),
                );
                ui.label(theme::dim(how));
            });
        }
        if lines.is_empty() && errands.is_empty() {
            ui.label(theme::dim(
                "A stage's \"do\" steps show here as it begins: people and props brought in, \
                 scenes started, items given, errands given, and the stand-ins used for what \
                 this game lacks.",
            ));
        }
        for l in &lines {
            let stand_in = l.contains("stand-in") || l.contains("isn't in this game");
            ui.label(RichText::new(l).small().color(if stand_in {
                theme::WARN
            } else {
                theme::TEXT
            }));
        }
    });
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).strong().size(14.0).color(theme::TEXT));
    ui.add_space(2.0);
}

fn conversation(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab, playing: bool) {
    if tab.scroll_to.as_deref() == Some("conversation") {
        ui.scroll_to_cursor(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    heading(ui, "💬 Conversation");
    // This file's conversation, else one going on in another file (talking to someone while a
    // quest is open), with a link to open its file. One going on that began after this file's
    // last one ended wins (a talk back at its topics after a node of this file).
    let mine = live(world, tab).run;
    let going = |w: &World| {
        w.get_resource::<StoryRuns>()?
            .runs
            .iter()
            .rev()
            .find(|x| !x.bark && !x.done)
            .cloned()
    };
    let mine = mine.filter(|m| !m.done || going(world).is_none_or(|g| g.id < m.id));
    let run = mine.or_else(|| {
        let elsewhere = going(world)?;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(theme::dim("in"));
            if ui
                .link(RichText::new(&elsewhere.path).small().color(SPEAKER))
                .on_hover_text("Open this file")
                .clicked()
            {
                tab.path = elsewhere.path.clone();
                tab.doc = None;
                tab.next_poll = 0.0;
                tab.selected = None;
                tab.fit = true;
            }
        });
        Some(elsewhere)
    });
    // Barks being said now (over the speakers' heads in the scene view).
    let barks: Vec<(String, String)> = world
        .get_resource::<StoryBarks>()
        .map(|b| {
            b.lines
                .iter()
                .map(|l| (l.speaker.clone(), l.text.clone()))
                .collect()
        })
        .unwrap_or_default();
    let Some(run) = run else {
        ui.label(theme::dim(if playing {
            "None yet. ▶ Talk starts this file at the selected node; talking to its owner in \
             the game starts one too."
        } else {
            "Conversations run while the game plays: press Play, then ▶ Talk (or talk to the \
             character in the game)."
        }));
        return;
    };
    let state = if let Some(e) = &run.error {
        RichText::new(format!("stopped: {e}")).color(ERROR)
    } else if run.done {
        RichText::new("ended").color(theme::TEXT_DIM)
    } else {
        RichText::new(format!("in {} · {}", run.node, waiting_text(&run.waiting))).color(NOW)
    };
    ui.label(state);
    // What the one spoken to thinks of the player (Round 48: the game's reputation rules write
    // it; their greeting and the checks go by it).
    if !run.owner.is_empty()
        && let Some(e) = find_named(world, &run.owner)
        && let Some(r) = engine_script::standing::regard_of(world, e)
    {
        let color = if r.tier.ill() || r.fears {
            ERROR
        } else if r.tier >= engine::world::RegardTier::Respected {
            NOW
        } else {
            theme::TEXT_DIM
        };
        ui.label(
            RichText::new(format!(
                "{} {} · {} {}{}",
                run.owner,
                engine_script::standing::person_words(r.tier),
                engine_script::standing::tier_name(r.tier),
                signed(f64::from(r.value)),
                if r.fears { " · fears you" } else { "" }
            ))
            .small()
            .strong()
            .color(color),
        );
    }
    egui::Frame::new()
        .fill(Color32::from_rgb(0x18, 0x19, 0x1c))
        .corner_radius(6.0)
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let shown = run.lines.len().saturating_sub(14);
            if shown > 0 {
                ui.label(theme::dim(format!("… {shown} lines before")));
            }
            for l in &run.lines[shown..] {
                if l.roll {
                    // A check's roll: the dice, what they made and how it went.
                    let color = if l.passed { ODDS_GOOD } else { ODDS_BAD };
                    ui.label(RichText::new(format!("🎲 {}", l.text)).small().color(color));
                } else if l.choice {
                    ui.label(RichText::new(format!("➡ {}", l.text)).color(PICKED));
                } else if l.speaker.is_empty() {
                    ui.label(RichText::new(&l.text).italics().color(theme::TEXT));
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(RichText::new(&l.speaker).strong().color(SPEAKER));
                        ui.label(RichText::new(&l.text).color(theme::TEXT));
                    });
                }
            }
            for (who, said) in &barks {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new(format!("💭 {who}")).small().color(SPEAKER));
                    ui.label(RichText::new(said).small().italics().color(theme::TEXT_DIM));
                });
            }
        });
    if run.done {
        return;
    }
    let mut pick = None;
    // Picked by walking: each option's spot, how far the player is into its ring, the time.
    let walk = world
        .get_resource::<SpotChoices>()
        .and_then(|c| c.of_run(run.id).cloned());
    let settings = world
        .get_resource::<StorySettings>()
        .cloned()
        .unwrap_or_default();
    if !run.options.is_empty() {
        if let Some(c) = &walk {
            let left = c
                .seconds_left()
                .map(|s| format!(" · {} s left", s.ceil() as i32))
                .unwrap_or_default();
            ui.label(
                RichText::new(format!(
                    "Walk to choose: stand in a ring or press E there (or click){left}"
                ))
                .small()
                .color(SPOT_WARM),
            );
        }
        for (i, o) in run.options.iter().enumerate() {
            let spot = walk.as_ref().and_then(|c| c.options.get(i));
            let mut job = LayoutJob::default();
            let font = FontId::proportional(14.0);
            job.append(
                &format!("{}. {o}", i + 1),
                0.0,
                TextFormat::simple(font.clone(), OPTION),
            );
            if let Some(name) = spot.and_then(|s| s.spot_name.as_ref()) {
                let color = if spot.is_some_and(|s| s.fallback) {
                    SPOT_COOL
                } else {
                    SPOT_WARM
                };
                job.append(
                    &format!("○ {name}"),
                    10.0,
                    TextFormat::simple(FontId::monospace(11.5), color),
                );
            }
            let b = ui.add(egui::Button::new(job).min_size(Vec2::new(ui.available_width(), 26.0)));
            if let Some(s) = spot.filter(|s| s.progress > 0.0) {
                let color = if s.fallback { SPOT_COOL } else { SPOT_WARM };
                let bar = Rect::from_min_size(
                    b.rect.left_bottom() + Vec2::new(3.0, -4.0),
                    Vec2::new((b.rect.width() - 6.0) * s.progress, 3.0),
                );
                ui.painter().rect_filled(bar, 1.5, color);
            }
            tab.drawn_at.insert(format!("option {}", i + 1), b.rect);
            if b.clicked() {
                pick = Some(i + 1);
            }
            if let Some(c) = run.checks.iter().find(|c| c.option == i + 1) {
                check_line(ui, c, &settings);
            }
        }
        // The options a failed check keeps shut, and what opens them.
        for s in &run.shut {
            ui.label(
                RichText::new(format!(
                    "🔒 {} · shut until {} is above {}",
                    s.text,
                    story::skill_title(&s.skill),
                    num(s.above)
                ))
                .small()
                .color(theme::TEXT_DIM),
            );
        }
    } else if run.waiting == "reading" {
        let b = ui.button("Continue ›");
        tab.drawn_at.insert("continue".into(), b.rect);
        if b.clicked() {
            pick = Some(0);
        }
    }
    ui.horizontal(|ui| {
        if ui.small_button("■ Stop").clicked() {
            let _ = call_api(world, "story.stop", json!({"id": run.id}));
        }
    });
    if let Some(i) = pick {
        let _ = call_api(world, "story.choose", json!({"id": run.id, "index": i}));
    }
}

/// Under an option with a check: the check (red or white), its odds, and what makes them: "🎲
/// RED · Nerve 9 · 41%  2d6 + 1 vs 9: Nerve 0, +1 luck (1 failed in a row)".
fn check_line(ui: &mut egui::Ui, c: &CheckInfo, settings: &StorySettings) {
    let modifier = c.value + c.bonuses.iter().map(|(n, _)| n).sum::<f64>();
    let mut parts = vec![format!("{} {}", story::skill_title(&c.skill), num(c.value))];
    for (n, why) in &c.bonuses {
        parts.push(format!("{} {why}", signed(*n)));
    }
    if c.target != c.difficulty {
        parts.push(format!(
            "{} {} on the difficulty",
            settings.difficulty,
            signed(c.target - c.difficulty)
        ));
    }
    let head = format!(
        "{}{} {} · {}",
        if c.red { "RED · " } else { "" },
        story::skill_title(&c.skill),
        num(c.target),
        percent(c.chance)
    );
    let mut job = LayoutJob::default();
    job.wrap.max_width = ui.available_width();
    let small = FontId::proportional(11.5);
    job.append(
        "🎲 ",
        0.0,
        TextFormat::simple(small.clone(), if c.red { CHECK_RED } else { CHECK_WHITE }),
    );
    job.append(
        &head,
        0.0,
        TextFormat::simple(small.clone(), odds_color(c.chance)),
    );
    job.append(
        &format!(
            "{} {} vs {}: {}",
            c.dice,
            signed(modifier),
            num(c.target),
            parts.join(", ")
        ),
        8.0,
        TextFormat::simple(small, theme::TEXT_DIM),
    );
    ui.label(job);
}

/// How checks roll (when this file has any): the dice, the difficulty setting and the luck.
fn checks(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    let any = tab.doc.as_ref().is_some_and(|d| {
        d.compiled
            .nodes
            .iter()
            .any(|n| n.options.iter().any(|o| o.check.is_some()))
    });
    if !any {
        return;
    }
    heading(ui, "🎲 Checks");
    let st = world
        .get_resource::<StorySettings>()
        .cloned()
        .unwrap_or_default();
    let luck = world.get_resource::<StoryFacts>().map_or(0, |f| f.luck);
    let mut set = None;
    ui.horizontal(|ui| {
        let r = egui::ComboBox::from_id_salt("story dice")
            .width(58.0)
            .selected_text(st.dice.as_str())
            .show_ui(ui, |ui| {
                for d in ["2d6", "d20"] {
                    if ui.selectable_label(st.dice == d, d).clicked() {
                        set = Some(json!({ "dice": d }));
                    }
                }
            });
        tab.drawn_at.insert("checks dice".into(), r.response.rect);
        let r = egui::ComboBox::from_id_salt("story difficulty")
            .width(76.0)
            .selected_text(st.difficulty.as_str())
            .show_ui(ui, |ui| {
                for d in ["easy", "normal", "hard"] {
                    if ui.selectable_label(st.difficulty == d, d).clicked() {
                        set = Some(json!({ "difficulty": d }));
                    }
                }
            });
        tab.drawn_at
            .insert("checks difficulty".into(), r.response.rect);
        let mut on = st.luck;
        if ui
            .checkbox(&mut on, "Luck")
            .on_hover_text("+1 on a check for each one failed in a row before it")
            .changed()
        {
            set = Some(json!({ "luck": on }));
        }
    });
    let dice = if st.dice == "d20" {
        "d20: a natural 20 passes, a natural 1 fails"
    } else {
        "2d6: double six passes, double one fails"
    };
    let luck = match (st.luck, luck) {
        (false, _) => String::new(),
        (true, 0) => " · luck +0".into(),
        (true, n) => format!(" · luck +{n} ({n} failed in a row)"),
    };
    ui.label(theme::dim(format!(
        "{dice} · {} {} on every difficulty{luck}",
        st.difficulty,
        signed(st.shift())
    )));
    if let Some(args) = set {
        let _ = call_api(world, "story.settings", args);
    }
    ui.add_space(8.0);
}

fn waiting_text(w: &str) -> &'static str {
    match w {
        "options" => "waiting for a pick",
        "reading" => "waiting to go on",
        "time" => "waiting (<<wait>>)",
        "until" => "waiting for a command to finish",
        "closing" => "the last lines on screen",
        "spots" => "waiting for a walk",
        "real" => "a moment (the roll)",
        _ => "running",
    }
}

/// What a bout's rules allow, in words.
fn bout_rules_text(rules: &str) -> &'static str {
    match rules {
        "fists" => "Fists only: a blade or a spell is a foul. Until one yields.",
        "first_blood" => "Blades, to the first cut either way. A spell is a foul.",
        "yield" => "Anything goes, until one yields.",
        _ => "",
    }
}

/// How a bout ended, in words, and whether the player won it (None: no one did).
fn bout_how_text(how: &str) -> (&'static str, Option<bool>) {
    match how {
        "yielded" => ("they yielded", Some(true)),
        "first_blood" => ("first blood to you", Some(true)),
        "fled" => ("they ran from the ring", Some(true)),
        "beaten" => ("you went down", Some(false)),
        "cut" => ("first blood to them", Some(false)),
        "gave_up" => ("you yielded", Some(false)),
        "left" => ("you left the ring: forfeit", Some(false)),
        "foul_blade" => ("foul: steel in a fist fight", Some(false)),
        "foul_spell" => ("foul: a spell", Some(false)),
        "foul_yielded" => ("foul: struck one who had yielded", Some(false)),
        "foul_early" => ("foul: struck before the call", Some(false)),
        "killed" => ("someone died: no winner", None),
        "stopped" => ("called off", None),
        _ => ("", None),
    }
}

/// The bouts (engine_script::bout, Round 50): the one going on (its rules, where it is, the
/// opponent's health against where they will yield, the blows), the bouts fought and how each
/// ended, the player's fouls. Shown once there is a bout.
fn bouts_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    if world
        .get_resource::<engine_script::bout::Bouts>()
        .is_none_or(|b| b.now.is_none() && b.records.is_empty())
    {
        return;
    }
    let s = engine_script::bout::state(world);
    ui.add_space(8.0);
    let top = ui.vertical(|ui| heading(ui, "The bouts")).response;
    if tab.scroll_to.as_deref() == Some("bouts") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let panel = egui::Frame::new()
        .fill(Color32::from_rgb(0x1a, 0x1a, 0x1e))
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x4a, 0x4a, 0x62)))
        .inner_margin(egui::Margin::same(8))
        .corner_radius(4.0);
    panel.show(ui, |ui| {
        ui.set_width(ui.available_width());
        let n = &s["now"];
        if n.is_object() {
            let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
            ui.label(
                RichText::new(format!(
                    "{}: {} with {}, try {}",
                    text(&n["id"]),
                    text(&n["rules"]).replace('_', " "),
                    text(&n["with"]),
                    n["try"].as_u64().unwrap_or(1)
                ))
                .strong()
                .color(WHEN),
            );
            ui.label(
                RichText::new(bout_rules_text(n["rules"].as_str().unwrap_or("")))
                    .color(theme::TEXT),
            );
            ui.label(
                RichText::new(
                    "Always: no blow before the call or at one who yielded; leaving the ring \
                     forfeits; nobody dies.",
                )
                .small()
                .color(theme::TEXT_DIM),
            );
            let referee = text(&n["referee"]);
            let phase = match n["phase"].as_str().unwrap_or("") {
                "waiting" => "waiting for both fighters in the ring".to_string(),
                "ready" => format!("{referee}: to your marks. The call comes."),
                "fight" => "fighting".to_string(),
                _ => {
                    let (words, won) = bout_how_text(n["how"].as_str().unwrap_or(""));
                    format!(
                        "called by {referee}: {words}{}",
                        match won {
                            Some(true) => ", the bout is yours",
                            Some(false) => ", the bout is lost",
                            None => "",
                        }
                    )
                }
            };
            ui.label(RichText::new(phase).strong().color(SPOT_COOL));
            if let (Some(h), Some(max)) = (n["health"].as_f64(), n["max_health"].as_f64()) {
                let at = n["yields_at"].as_f64().unwrap_or(0.0);
                ui.add_space(2.0);
                let w = ui.available_width().min(320.0);
                let (r, painter) = ui.allocate_painter(egui::vec2(w, 12.0), egui::Sense::hover());
                let rect = r.rect;
                painter.rect_filled(rect, 2.0, Color32::from_rgb(0x30, 0x2a, 0x2a));
                let f = (h / max.max(1.0)).clamp(0.0, 1.0) as f32;
                let mut full = rect;
                full.set_width(rect.width() * f);
                let color = if h <= at { ODDS_BAD } else { ODDS_GOOD };
                painter.rect_filled(full, 2.0, color);
                let x = rect.left() + rect.width() * (at / max.max(1.0)).clamp(0.0, 1.0) as f32;
                painter.line_segment(
                    [
                        egui::pos2(x, rect.top() - 2.0),
                        egui::pos2(x, rect.bottom() + 2.0),
                    ],
                    egui::Stroke::new(2.0, WHEN),
                );
                let hardest = n["hardest"].as_f64().unwrap_or(0.0);
                ui.label(
                    RichText::new(format!(
                        "{}: {:.0} of {:.0} health · yields at {:.0} (a quarter, or 1.25 × the \
                         hardest blow, {:.0})",
                        text(&n["with"]),
                        h,
                        max,
                        at,
                        hardest
                    ))
                    .color(theme::TEXT),
                );
            }
            ui.label(
                RichText::new(format!(
                    "your blows landed {} · theirs {}",
                    n["blows"].as_u64().unwrap_or(0),
                    n["taken"].as_u64().unwrap_or(0)
                ))
                .color(theme::TEXT_DIM),
            );
            ui.add_space(4.0);
        }
        for r in s["records"].as_array().into_iter().flatten().rev().take(8) {
            let (words, won) = bout_how_text(r["how"].as_str().unwrap_or(""));
            let color = match won {
                Some(true) => ODDS_GOOD,
                Some(false) => ODDS_BAD,
                None => theme::TEXT_DIM,
            };
            ui.label(
                RichText::new(format!(
                    "  • {} ({}), try {}: {}",
                    r["id"].as_str().unwrap_or(""),
                    r["rules"].as_str().unwrap_or("").replace('_', " "),
                    r["tries"].as_u64().unwrap_or(1),
                    words
                ))
                .color(color),
            );
        }
        let fouls = s["fouls"].as_u64().unwrap_or(0);
        if fouls > 0 {
            ui.label(
                RichText::new(format!("Fouls: {fouls} (the referee remembers)")).color(ODDS_BAD),
            );
        }
        for note in s["notes"].as_array().into_iter().flatten().rev().take(4) {
            ui.label(
                RichText::new(note.as_str().unwrap_or(""))
                    .small()
                    .color(theme::TEXT_DIM),
            );
        }
    });
}

/// What a disguise is called in the panel: "a watch coat".
fn disguise_words(what: &str) -> String {
    match what {
        "watch" => "a watch coat".into(),
        "guard" => "a guard's coat".into(),
        "seal" => "a Warden of the Seal's coat".into(),
        "priest" => "a priest's habit".into(),
        "hood" => "a hood".into(),
        "" => "nothing".into(),
        w => format!("a {w}'s clothes"),
    }
}

/// The disguise (engine_script::disguise, Round 51): what the player wears to pass as someone
/// else and how good it is, who takes them for one of their own, who asked "Do I know you?",
/// who a lie talked past (and how many lies will still hold), who saw through it, whether
/// wearing the watch's colours was charged, and the wearings before. Shown once one was worn.
fn disguise_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    if world
        .get_resource::<engine_script::disguise::Guises>()
        .is_none_or(|g| g.on.is_none() && g.record.is_empty())
    {
        return;
    }
    let s = engine_script::disguise::state(world);
    ui.add_space(8.0);
    let top = ui.vertical(|ui| heading(ui, "The disguise")).response;
    if tab.scroll_to.as_deref() == Some("disguise") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let panel = egui::Frame::new()
        .fill(Color32::from_rgb(0x1a, 0x1c, 0x1e))
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x3e, 0x5a, 0x5e)))
        .inner_margin(egui::Margin::same(8))
        .corner_radius(4.0);
    let names = |v: &Value| -> String {
        v.as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default()
    };
    panel.show(ui, |ui| {
        ui.set_width(ui.available_width());
        let on = &s["on"];
        if on.is_object() {
            let what = on["what"].as_str().unwrap_or("");
            let q = on["quality"].as_f64().unwrap_or(0.0);
            ui.label(
                RichText::new(format!(
                    "Wearing {} ({:.0}% good)",
                    disguise_words(what),
                    q * 100.0
                ))
                .strong()
                .color(WHEN),
            );
            let mimics = match what {
                "watch" | "guard" => "the watch take them for one of their own",
                "seal" => "the Seal's wardens take them for one of their own",
                "hood" => "it imitates nobody: it only hides the face",
                _ => "those who wear the real thing take them for one of their own",
            };
            ui.label(
                RichText::new(format!(
                    "Nobody who hasn't seen through it knows their face (what they think of the \
                     player counts for nothing); {mimics}, the rest answer to it."
                ))
                .color(theme::TEXT),
            );
            if engine_script::disguise::WATCH_COLOURS.contains(&what) {
                ui.label(
                    RichText::new(
                        "The watch's colours: seen through in them is impersonating the watch.",
                    )
                    .small()
                    .color(theme::TEXT_DIM),
                );
            }
            let left = s["chances"].as_u64().unwrap_or(0);
            ui.label(
                RichText::new(format!(
                    "\"Do I know you?\": {left} of {} lies will still hold",
                    engine_script::disguise::CHANCES
                ))
                .strong()
                .color(if left > 0 { SPOT_COOL } else { ODDS_BAD }),
            );
            for (key, words, color) in [
                ("asked", "asking now", WHEN),
                ("suspect", "half sure", WHEN),
                ("talked", "talked past", ODDS_GOOD),
                ("seen", "saw through it", ODDS_BAD),
            ] {
                let who = if key == "asked" {
                    s[key].as_str().unwrap_or("").to_string()
                } else {
                    names(&s[key])
                };
                if !who.is_empty() {
                    ui.label(RichText::new(format!("  • {words}: {who}")).color(color));
                }
            }
            if s["charged"].as_bool() == Some(true) {
                ui.label(
                    RichText::new(format!(
                        "Charged: impersonating the watch ({} chits)",
                        engine_script::bounty::fine_for(engine_script::disguise::IMPERSONATION)
                    ))
                    .strong()
                    .color(ODDS_BAD),
                );
            }
        } else {
            ui.label(
                RichText::new("Wearing nothing: known to all")
                    .strong()
                    .color(theme::TEXT),
            );
        }
        let record = s["record"].as_array().cloned().unwrap_or_default();
        if !record.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new("Worn before").color(theme::TEXT_DIM));
        }
        for w in record.iter().rev().take(6) {
            let seen = w["seen"].as_array().map_or(0, Vec::len);
            let talked = w["talked"].as_array().map_or(0, Vec::len);
            let how = w["how"].as_str().unwrap_or("");
            let color = if how.starts_with("blown") || seen > 0 {
                ODDS_BAD
            } else {
                theme::TEXT
            };
            ui.label(
                RichText::new(format!(
                    "  • {} ({:.0}%): {how} \u{b7} seen through by {seen}, talked past {talked}",
                    disguise_words(w["what"].as_str().unwrap_or("")),
                    w["quality"].as_f64().unwrap_or(0.0) * 100.0
                ))
                .color(color),
            );
        }
        for note in s["notes"].as_array().into_iter().flatten().take(4) {
            ui.label(
                RichText::new(note.as_str().unwrap_or(""))
                    .small()
                    .color(theme::TEXT_DIM),
            );
        }
    });
}

/// The case (engine_script::case, Round 52): a crime the watch didn't see done, each witness's
/// account against the Rule of 15 (how far off, how dark: a face, or only a figure), whom they
/// name and why, what was found at the place, who is held and when the reeve sits, and how it
/// ended. Shown once a case was opened.
fn case_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::case::{CaseState, FACE_LUX, FACE_M, hour_words};
    let Some(cs) = world.get_resource::<engine_script::case::Cases>().cloned() else {
        return;
    };
    let Some(i) = cs.current().or(cs.cases.len().checked_sub(1)) else {
        return;
    };
    let c = &cs.cases[i];
    let now_h = engine_script::quest_world::game_hours(world);
    ui.add_space(8.0);
    let top = ui.vertical(|ui| heading(ui, "The case")).response;
    if tab.scroll_to.as_deref() == Some("case") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let panel = egui::Frame::new()
        .fill(Color32::from_rgb(0x1c, 0x1b, 0x19))
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x6e, 0x5c, 0x3e)))
        .inner_margin(egui::Margin::same(8))
        .corner_radius(4.0);
    panel.show(ui, |ui| {
        ui.set_width(ui.available_width());
        let (state, state_color) = match c.state {
            CaseState::Open => ("open: nobody named", WHEN),
            CaseState::Named => ("someone named and held", WHEN),
            CaseState::Cleared => ("the named let go", SPOT_COOL),
            CaseState::Settled => ("settled", ODDS_GOOD),
            CaseState::Punished if c.wrong => ("punished: the wrong one", ODDS_BAD),
            CaseState::Punished => ("punished", ODDS_GOOD),
            CaseState::Unsolved => ("unsolved", theme::TEXT_DIM),
        };
        ui.horizontal_wrapped(|ui| {
            let title = if c.title.is_empty() { &c.id } else { &c.title };
            ui.label(RichText::new(title).strong().size(15.0).color(SPEAKER));
            ui.label(RichText::new(state).strong().color(state_color));
            if c.live {
                ui.label(
                    RichText::new("(the player's own, unseen)")
                        .small()
                        .color(theme::TEXT_DIM),
                );
            }
        });
        let from = if c.victim.is_empty() {
            String::new()
        } else if c.crime == engine_script::case::ABETTING {
            // A road sold: the traveller is the one waylaid, not robbed of the road.
            format!(", {} waylaid", c.victim)
        } else {
            format!(" from {}", c.victim)
        };
        ui.label(
            RichText::new(format!(
                "The {} of {}{from}, at {}, {}",
                engine_script::case::crime_words(&c.crime),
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
                hour_words(c.when_h)
            ))
            .color(theme::TEXT),
        );
        if c.held {
            let left = (c.due_h - now_h).max(0.0);
            ui.label(
                RichText::new(format!(
                    "{} held in the lockup {}: the reeve sits at noon, in {left:.1} h",
                    c.named,
                    if c.named_by == c.named {
                        "on their own word".to_string()
                    } else if c.named_by == engine_script::case::FAME {
                        "by common fame".to_string()
                    } else {
                        format!("on {}'s word", c.named_by)
                    }
                ))
                .strong()
                .color(WHEN),
            );
        }
        ui.add_space(4.0);
        if !c.fame.is_empty() {
            let (words, color) = if c.fame_holds {
                ("enough of good report still say it", WHEN)
            } else {
                ("no longer enough of good report say it", ODDS_GOOD)
            };
            ui.label(
                RichText::new(format!(
                    "No witness: named by common fame (the word \"{}\"), {words}",
                    c.fame
                ))
                .color(color),
            );
            if c.no_crime {
                ui.label(
                    RichText::new("Nothing of it was ever done: whoever is punished, it's wrong")
                        .small()
                        .color(ODDS_BAD),
                );
            }
        } else {
            ui.label(
                RichText::new(format!(
                    "Witnesses (the Rule of 15: a face is known within {FACE_M:.0} m and in \
                     {FACE_LUX:.0} lux; past that, a figure)"
                ))
                .color(theme::TEXT_DIM),
            );
        }
        for a in &c.accounts {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&a.who).strong().color(SPEAKER));
                if !a.from_name.is_empty() {
                    ui.label(RichText::new(format!("from {}", a.from_name)).color(theme::TEXT));
                }
                ui.label(RichText::new(hour_words(a.hour)).color(theme::TEXT_DIM));
            });
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                // Distance: 0 to 45 m, the face known left of 15 m.
                let far = a.from_m > FACE_M;
                rule_gauge(
                    ui,
                    (a.from_m / 45.0) as f32,
                    (FACE_M / 45.0) as f32,
                    true,
                    !far,
                );
                ui.label(RichText::new(format!("{:.1} m", a.from_m)).color(if far {
                    ODDS_BAD
                } else {
                    ODDS_GOOD
                }));
                ui.add_space(6.0);
                // Light: 0.001 to 100000 lux on a log scale, the face known right of 15 lux.
                let scale = |l: f64| ((l.max(0.001).log10() + 3.0) / 8.0) as f32;
                let dark = a.lux < FACE_LUX;
                rule_gauge(ui, scale(a.lux), scale(FACE_LUX), false, !dark);
                let lux = if a.lux < 1.0 {
                    format!("{:.2} lux", a.lux)
                } else {
                    format!("{:.0} lux", a.lux)
                };
                ui.label(RichText::new(lux).color(if dark { ODDS_BAD } else { ODDS_GOOD }));
                ui.add_space(6.0);
                let (seen, color) = if a.face_seen() {
                    ("a face", ODDS_GOOD)
                } else if !a.facing {
                    ("looking away", ODDS_BAD)
                } else {
                    ("a figure only", ODDS_BAD)
                };
                ui.label(RichText::new(seen).strong().color(color));
            });
            if !a.saw.is_empty() {
                ui.label(
                    RichText::new(format!("    \"{}\"", a.saw))
                        .italics()
                        .color(theme::TEXT),
                );
            }
            ui.horizontal_wrapped(|ui| {
                ui.add_space(12.0);
                if a.names.is_empty() {
                    ui.label(RichText::new("names nobody").color(theme::TEXT_DIM));
                } else {
                    let color = if a.withdrawn { theme::TEXT_DIM } else { WHEN };
                    ui.label(
                        RichText::new(format!("names {}", a.names))
                            .strong()
                            .color(color),
                    );
                    if !a.grudge.is_empty() {
                        ui.label(
                            RichText::new(format!("a grudge: {} {}", a.names, a.grudge))
                                .color(MOD_BACK),
                        );
                    }
                }
                for (on, words, color) in [
                    (a.told && !a.withdrawn, "told the watch", theme::TEXT_DIM),
                    (a.afraid && !a.told, "afraid to tell", WHEN),
                    (a.asked, "asked", SPOT_COOL),
                    (a.withdrawn, "won't swear to it now", ODDS_GOOD),
                ] {
                    if on {
                        ui.label(RichText::new(format!("\u{b7} {words}")).color(color));
                    }
                }
            });
        }
        if !c.clues.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new("At the place").color(theme::TEXT_DIM));
        }
        for x in &c.clues {
            let mut what = if x.found {
                x.text.clone()
            } else {
                "(not found yet)".to_string()
            };
            if x.found && !x.points.is_empty() {
                what.push_str(&format!(" \u{b7} points at {}", x.points));
            }
            if x.found && !x.clears.is_empty() {
                what.push_str(&format!(" \u{b7} clears {}", x.clears));
            }
            ui.label(
                RichText::new(format!("  \u{2022} {what}")).color(if x.found {
                    FACT
                } else {
                    theme::TEXT_DIM
                }),
            );
        }
        if !c.confessed.is_empty() {
            let kept = if c.kept {
                " (you keep it to yourself)"
            } else {
                ""
            };
            ui.label(
                RichText::new(format!("{} owned up to you{kept}", c.confessed))
                    .strong()
                    .color(ODDS_GOOD),
            );
        }
        if !c.let_go.is_empty() {
            ui.label(RichText::new(format!("Let go: {}", c.let_go.join(", "))).color(SPOT_COOL));
        }
        if !c.outcome.is_empty() {
            let wrong = if c.wrong { " (they didn't do it)" } else { "" };
            ui.label(
                RichText::new(format!("{}{wrong}", c.outcome))
                    .strong()
                    .color(if c.wrong { ODDS_BAD } else { ODDS_GOOD }),
            );
        }
        for note in cs.notes.iter().take(4) {
            ui.label(RichText::new(note).small().color(theme::TEXT_DIM));
        }
    });
}

/// 🗣 What they say (engine_script::rumour, Round 53): each word going round, who says it of
/// whom, the good report against what common fame needs, and every version as a tree of who
/// told whom, each as they tell it now (the detail dropped, the count grown, the grudge, the
/// set right). Shown once a word goes round.
fn rumour_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::rumour::{Rumours, TALK, phrase, subject_words};
    let Some(rs) = world.get_resource::<Rumours>().cloned() else {
        return;
    };
    if rs.rumours.is_empty() {
        return;
    }
    let now_h = engine_script::quest_world::game_hours(world);
    ui.add_space(8.0);
    let top = ui.vertical(|ui| heading(ui, "What they say")).response;
    if tab.scroll_to.as_deref() == Some("rumour") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let panel = egui::Frame::new()
        .fill(Color32::from_rgb(0x1a, 0x1c, 0x1d))
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x4e, 0x62, 0x6a)))
        .inner_margin(egui::Margin::same(8))
        .corner_radius(4.0);
    // The newest words first: the live ones, then one that died.
    let mut order: Vec<usize> = (0..rs.rumours.len()).rev().collect();
    order.sort_by_key(|&i| rs.rumours[i].dead);
    order.truncate(2);
    panel.show(ui, |ui| {
        ui.set_width(ui.available_width());
        for (n, &i) in order.iter().enumerate() {
            let r = &rs.rumours[i];
            if n > 0 {
                ui.separator();
            }
            ui.horizontal_wrapped(|ui| {
                let title = if r.title.is_empty() { &r.id } else { &r.title };
                ui.label(RichText::new(title).strong().size(15.0).color(SPEAKER));
                let (state, color) = if r.dead {
                    ("dead: nobody cares to tell it".to_string(), theme::TEXT_DIM)
                } else if !r.fame.is_empty() {
                    (
                        format!("common fame of {}", subject_words(&r.fame)),
                        ODDS_BAD,
                    )
                } else {
                    ("going round".to_string(), WHEN)
                };
                ui.label(RichText::new(state).strong().color(color));
                if r.lie {
                    ui.label(RichText::new("\u{b7} a lie").color(MOD_BACK));
                }
            });
            let truth = if r.lie {
                let by = if r.started.is_empty() {
                    "someone".to_string()
                } else {
                    r.started.clone()
                };
                format!("The truth: {by} put it about. Nothing of it happened.")
            } else {
                let first = engine_script::rumour::Heard {
                    subject: r.about.clone(),
                    amount: r.amount,
                    ..Default::default()
                };
                format!(
                    "The truth: {} {}.",
                    subject_words(&r.about),
                    phrase(r, &first, now_h)
                )
            };
            ui.label(RichText::new(truth).color(theme::TEXT));
            // Good report against what common fame needs.
            let (who, reports) = r.most_said();
            let needed = r.needed();
            let spite = r.heard.iter().filter(|h| !h.spite.is_empty()).count();
            let right = r.heard.iter().filter(|h| h.right).count();
            ui.horizontal_wrapped(|ui| {
                fame_gauge(ui, reports, needed);
                ui.label(
                    RichText::new(format!(
                        "{reports} of good report say it of {} (common fame at {needed})",
                        if who.is_empty() {
                            "anyone".to_string()
                        } else {
                            subject_words(&who)
                        }
                    ))
                    .color(if reports >= needed {
                        ODDS_BAD
                    } else {
                        theme::TEXT
                    }),
                );
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("{} hold it", r.holders())).color(theme::TEXT_DIM));
                if spite > 0 {
                    ui.label(
                        RichText::new(format!("\u{b7} {spite} from spite (not counted)"))
                            .color(MOD_BACK),
                    );
                }
                if right > 0 {
                    ui.label(
                        RichText::new(format!("\u{b7} {right} know it isn't so")).color(ODDS_GOOD),
                    );
                }
                if !r.exposed.is_empty() {
                    ui.label(
                        RichText::new(format!(
                            "\u{b7} shown the reeve as spite: {}",
                            r.exposed.join(", ")
                        ))
                        .color(SPOT_COOL),
                    );
                }
                if !r.source_found.is_empty() {
                    ui.label(
                        RichText::new(format!("\u{b7} traced to {}", r.source_found))
                            .color(SPOT_COOL),
                    );
                }
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new("Who told whom, and how each tells it now").color(theme::TEXT_DIM),
            );
            // The tree: those who had it from nobody (or from the talk) at the root.
            let roots: Vec<&engine_script::rumour::Heard> = r
                .heard
                .iter()
                .filter(|h| h.via.is_empty() || h.via == TALK || r.holder(&h.via).is_none())
                .collect();
            let mut shown = 0usize;
            for h in roots {
                rumour_branch(ui, r, h, 0, now_h, &mut shown);
            }
        }
        if !rs.told.is_empty() {
            ui.add_space(4.0);
            ui.label(RichText::new("Just told").color(theme::TEXT_DIM));
            for t in rs.told.iter().take(3) {
                let mut how = Vec::new();
                if t.levelled {
                    how.push("levelled");
                }
                if t.sharpened {
                    how.push("sharpened");
                }
                if t.assimilated {
                    how.push("put on someone");
                }
                let how = if how.is_empty() {
                    String::new()
                } else {
                    format!(" \u{b7} {}", how.join(", "))
                };
                let text = if t.right {
                    format!("{} {}", t.teller, t.text)
                } else {
                    format!("{} to {}: \"{}\"{how}", t.teller, t.hearer, t.text)
                };
                ui.label(RichText::new(text).small().color(theme::TEXT));
            }
        }
        for note in rs.notes.iter().take(3) {
            ui.label(RichText::new(note).small().color(theme::TEXT_DIM));
        }
    });
}

/// One version and those who had it from them, indented by how many tellings from the source.
fn rumour_branch(
    ui: &mut egui::Ui,
    r: &engine_script::rumour::Rumour,
    h: &engine_script::rumour::Heard,
    depth: usize,
    now_h: f64,
    shown: &mut usize,
) {
    use engine_script::rumour::{PLAYER, TALK, telling};
    *shown += 1;
    if *shown > 16 || depth > 8 {
        return;
    }
    let exposed = r.chain(&h.who).iter().any(|c| r.exposed.contains(c));
    let name = if h.who == PLAYER {
        "you".to_string()
    } else {
        h.who.clone()
    };
    ui.horizontal_wrapped(|ui| {
        ui.add_space(14.0 * depth as f32);
        let color = if h.right {
            ODDS_GOOD
        } else if !h.spite.is_empty() {
            MOD_BACK
        } else if exposed {
            theme::TEXT_DIM
        } else {
            SPEAKER
        };
        ui.label(RichText::new(name).strong().color(color));
        let from = if h.via.is_empty() {
            if r.lie && h.who == r.started {
                "started it".to_string()
            } else {
                "saw it".to_string()
            }
        } else if h.via == TALK {
            "from the talk going round".to_string()
        } else {
            String::new()
        };
        if !from.is_empty() {
            ui.label(RichText::new(from).small().color(theme::TEXT_DIM));
        }
        let detail = r.levels.len().saturating_sub(1).max(1);
        let kept = 1.0 - (h.level.min(detail) as f32 / detail as f32);
        ui.label(
            RichText::new(format!("detail {:.0}%", kept * 100.0))
                .small()
                .color(if h.level > 0 { WHEN } else { theme::TEXT_DIM }),
        );
        if h.sharp > 0 {
            ui.label(
                RichText::new(format!("grown {}x", h.sharp))
                    .small()
                    .color(ODDS_BAD),
            );
        }
        if !h.spite.is_empty() {
            ui.label(RichText::new("spite").small().color(MOD_BACK));
        }
        if h.asked {
            ui.label(RichText::new("asked").small().color(SPOT_COOL));
        }
    });
    let text = if h.right {
        let by = if h.right_by == h.who {
            "won't have it said of their own".to_string()
        } else if h.right_by == PLAYER {
            "set right by you".to_string()
        } else {
            format!("set right by {}", h.right_by)
        };
        format!("knows it isn't so ({by})")
    } else {
        format!("\"{}\"", telling(r, h, now_h))
    };
    ui.horizontal_wrapped(|ui| {
        ui.add_space(14.0 * depth as f32 + 10.0);
        ui.label(RichText::new(text).italics().color(if h.right {
            ODDS_GOOD
        } else if exposed {
            theme::TEXT_DIM
        } else {
            theme::TEXT
        }));
    });
    let children: Vec<&engine_script::rumour::Heard> =
        r.heard.iter().filter(|x| x.via == h.who).collect();
    for c in children {
        rumour_branch(ui, r, c, depth + 1, now_h, shown);
    }
}

/// Why someone will or won't swear, in words.
fn purge_why_words(h: &engine_script::purge::Helper) -> String {
    use engine_script::purge::HelperState;
    match h.state {
        HelperState::Sworn => "swore".into(),
        HelperState::Missing => "agreed, and didn't come".into(),
        HelperState::Agreed => "will swear: knows them".into(),
        HelperState::Refused => match h.why.as_str() {
            "kin" => "won't: of their own house".into(),
            "spite" => format!("won't: a grudge (\"{}\")", h.grudge),
            "accuser" => "won't: put the word about".into(),
            "judge" => "won't: judges it".into(),
            "believes" => "won't: believes what's said (set them right)".into(),
            "ill_fame" => "won't: of ill fame themselves".into(),
            "stranger" => "won't: doesn't know them".into(),
            "dead" => "dead".into(),
            w => format!("won't: {w}"),
        },
    }
}

/// Clearing a name (engine_script::purge, Round 54): each purgation (who swears to what, where
/// and when; the oath-helpers asked, who will and why the rest won't, against how many the law
/// asks), how it went, and the penance of whoever started the word.
fn purge_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::case::hour_words;
    use engine_script::purge::{HelperState, PenanceState, PurgeState, Purges};
    use engine_script::rumour::subject_words;
    let Some(ps) = world.get_resource::<Purges>().cloned() else {
        return;
    };
    if ps.purges.is_empty() && ps.penances.is_empty() {
        return;
    }
    ui.add_space(8.0);
    let top = ui.vertical(|ui| heading(ui, "Clearing a name")).response;
    if tab.scroll_to.as_deref() == Some("purge") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let panel = egui::Frame::new()
        .fill(Color32::from_rgb(0x1c, 0x1b, 0x18))
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x7a, 0x6a, 0x3e)))
        .inner_margin(egui::Margin::same(8))
        .corner_radius(4.0);
    panel.show(ui, |ui| {
        ui.set_width(ui.available_width());
        for (n, p) in ps.purges.iter().rev().take(2).enumerate() {
            if n > 0 {
                ui.separator();
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("{}'s purgation", subject_words(&p.who)))
                        .strong()
                        .size(15.0)
                        .color(SPEAKER),
                );
                let (state, color) = match p.state {
                    PurgeState::Open => ("to swear".to_string(), WHEN),
                    PurgeState::Gathering => ("gathering at the shrine".to_string(), WHEN),
                    PurgeState::Swearing => ("swearing".to_string(), SPOT_COOL),
                    PurgeState::Purged => ("purged: let go".to_string(), ODDS_GOOD),
                    PurgeState::Failed => ("failed: held as if proved".to_string(), ODDS_BAD),
                    PurgeState::Withdrawn => ("withdrawn".to_string(), theme::TEXT_DIM),
                };
                ui.label(RichText::new(state).strong().color(color));
            });
            ui.label(
                RichText::new(format!(
                    "Their oath that they didn't do it ({}), and oath-helpers of good report \
                     who swear they believe it: at {}, {}.",
                    p.charge,
                    p.place_name,
                    hour_words(p.due_h)
                ))
                .color(theme::TEXT),
            );
            let agreed = p
                .helpers
                .iter()
                .filter(|h| matches!(h.state, HelperState::Agreed | HelperState::Sworn))
                .count();
            ui.horizontal_wrapped(|ui| {
                purge_pips(ui, p);
                ui.label(
                    RichText::new(format!(
                        "{agreed} of {} {}",
                        p.need,
                        if p.state.ended() || p.state == PurgeState::Swearing {
                            "swore"
                        } else {
                            "will swear"
                        }
                    ))
                    .color(if agreed >= p.need {
                        ODDS_GOOD
                    } else {
                        theme::TEXT
                    }),
                );
            });
            if !p.helpers.is_empty() {
                ui.add_space(2.0);
                ui.label(RichText::new("Asked to swear").color(theme::TEXT_DIM));
            }
            for h in &p.helpers {
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(10.0);
                    let color = match h.state {
                        HelperState::Sworn | HelperState::Agreed => ODDS_GOOD,
                        HelperState::Missing => WHEN,
                        HelperState::Refused if h.why == "believes" => WHEN,
                        HelperState::Refused => MOD_BACK,
                    };
                    ui.label(RichText::new(&h.who).strong().color(color));
                    ui.label(RichText::new(purge_why_words(h)).color(theme::TEXT));
                });
            }
            if !p.outcome.is_empty() {
                ui.label(RichText::new(&p.outcome).italics().color(theme::TEXT_DIM));
            }
        }
        for pe in ps.penances.iter().rev().take(1) {
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("{}'s penance", pe.who))
                        .strong()
                        .size(15.0)
                        .color(SPEAKER),
                );
                let (state, color) = match pe.state {
                    PenanceState::Due => ("due".to_string(), WHEN),
                    PenanceState::Saying => ("unsaying it".to_string(), SPOT_COOL),
                    PenanceState::Done => ("done: forgiven".to_string(), ODDS_GOOD),
                    PenanceState::Refused => {
                        ("didn't come: put out of the church".to_string(), ODDS_BAD)
                    }
                };
                ui.label(RichText::new(state).strong().color(color));
            });
            ui.label(
                RichText::new(format!(
                    "To unsay before everyone at {}, {}: \"{}\", of {}.",
                    pe.place_name,
                    hour_words(pe.due_h),
                    pe.said,
                    subject_words(&pe.of)
                ))
                .color(theme::TEXT),
            );
        }
        for note in ps.notes.iter().rev().take(3) {
            ui.label(RichText::new(note).small().color(theme::TEXT_DIM));
        }
    });
}

/// The oath-helpers as pips: one for each the law asks, filled for each who will swear (or
/// swore), green once enough.
fn purge_pips(ui: &mut egui::Ui, p: &engine_script::purge::Purgation) {
    use engine_script::purge::HelperState;
    let will = p
        .helpers
        .iter()
        .filter(|h| matches!(h.state, HelperState::Agreed | HelperState::Sworn))
        .count();
    let n = p.need.max(will).max(1);
    let (r, _) = ui.allocate_exact_size(Vec2::new(16.0 * n as f32, 14.0), Sense::hover());
    let painter = ui.painter();
    for k in 0..n {
        let c = Pos2::new(r.min.x + 8.0 + 16.0 * k as f32, r.center().y);
        if k < will {
            let color = if will >= p.need { ODDS_GOOD } else { WHEN };
            painter.circle_filled(c, 6.0, color);
        } else {
            painter.circle_stroke(c, 5.5, egui::Stroke::new(1.4, theme::TEXT_DIM));
        }
    }
}

/// On the road (engine_script::road, Round 55; the RPG's travel): the road as a strip, the
/// waystations on it (found ones filled; a road sold marked), the ways told, a cart booked, the
/// Road's letter, who asked where the player was bound and what came of a road sold.
fn road_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::case::hour_words;
    use engine_script::road::{Road, days_words, stations};
    let Some(r) = world.get_resource::<Road>().cloned() else {
        return;
    };
    if r.ways.is_empty()
        && r.bookings.is_empty()
        && r.letters.is_empty()
        && r.told.is_empty()
        && r.sold.is_empty()
    {
        return;
    }
    let st = stations(world);
    let now = engine_script::quest_world::game_hours(world);
    ui.add_space(8.0);
    let top = ui.vertical(|ui| heading(ui, "On the road")).response;
    if tab.scroll_to.as_deref() == Some("road") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let panel = egui::Frame::new()
        .fill(Color32::from_rgb(0x1a, 0x1b, 0x17))
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x8a, 0x74, 0x48)))
        .inner_margin(egui::Margin::same(8))
        .corner_radius(4.0);
    panel.show(ui, |ui| {
        ui.set_width(ui.available_width());
        if !st.is_empty() {
            road_strip(ui, &st, &r);
        }
        for b in r.bookings.iter().rev().take(1) {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("{}'s cart", b.master))
                        .strong()
                        .size(15.0)
                        .color(SPEAKER),
                );
                // Set out, and waylaid all the same on a road sold.
                let sold = r
                    .sold
                    .iter()
                    .any(|s| s.to == b.to && s.sprung_h >= b.leaves_h - 0.1 && s.state != "armed");
                let (s, c) = match b.state.as_str() {
                    "booked" => ("booked".to_string(), WHEN),
                    "gone" if sold => (
                        "set out, and waylaid: the road was sold".to_string(),
                        ODDS_BAD,
                    ),
                    "gone" => ("set out: nothing waits by chance".to_string(), ODDS_GOOD),
                    "missed" => ("missed: the fee kept".to_string(), ODDS_BAD),
                    _ => (format!("couldn't go: {}", b.why), ODDS_BAD),
                };
                ui.label(RichText::new(s).strong().color(c));
            });
            ui.label(
                RichText::new(format!(
                    "{} to {}, leaving {}, a seat {} chits.",
                    b.from_name,
                    b.to_name,
                    hour_words(b.leaves_h),
                    b.fee
                ))
                .color(theme::TEXT),
            );
        }
        for l in r.letters.iter().rev().take(1) {
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&l.name).strong().size(15.0).color(SPEAKER));
                let (s, c) = match l.state.as_str() {
                    "" => (format!("good {}", days_words(l.until_h - now)), ODDS_GOOD),
                    "owed" => (format!("robbed under it: {} chits owed", l.owed), WHEN),
                    "paid" => (format!("paid {} chits: spent", l.paid), ODDS_GOOD),
                    _ => ("lapsed".to_string(), theme::TEXT_DIM),
                };
                ui.label(RichText::new(s).strong().color(c));
            });
            ui.label(
                RichText::new(format!(
                    "Of {}: pays one robbery on {}, at {}.",
                    l.seller,
                    l.covers.join(", "),
                    l.pays_at.join(" or ")
                ))
                .color(theme::TEXT),
            );
        }
        if !r.told.is_empty() {
            ui.separator();
            ui.label(RichText::new("Asked where you were bound").color(theme::TEXT_DIM));
        }
        for t in r.told.iter().rev().take(4) {
            let sold = r
                .sold
                .iter()
                .any(|s| s.informer == t.who && s.to == t.to && s.state != "armed");
            ui.horizontal_wrapped(|ui| {
                ui.add_space(10.0);
                ui.label(RichText::new(&t.who).strong().color(if sold {
                    ODDS_BAD
                } else {
                    theme::TEXT
                }));
                ui.label(RichText::new(format!("told: {}", t.to_name)).color(theme::TEXT));
            });
        }
        for s in r.sold.iter().rev().take(2) {
            if s.state == "armed" || s.state == "lapsed" {
                continue;
            }
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("The road to {} sold", s.to_name))
                        .strong()
                        .size(15.0)
                        .color(ODDS_BAD),
                );
                let (w, c) = match s.state.as_str() {
                    "sprung" => ("they were waiting: who knew?".to_string(), WHEN),
                    "named" => (format!("{} named {}", s.named_by, s.informer), SPOT_COOL),
                    "held" => (format!("{} held for the court", s.informer), ODDS_GOOD),
                    "paid" => (format!("{} paid the loss", s.informer), ODDS_GOOD),
                    _ => (format!("{} let off", s.informer), theme::TEXT_DIM),
                };
                ui.label(RichText::new(w).strong().color(c));
            });
            let mut line = format!("Suspects: everyone told ({})", s.suspects.join(", "));
            if s.loss > 0 {
                line += &format!("; robbed of {} chits by {}", s.loss, s.robbed_by);
            }
            ui.label(RichText::new(line).color(theme::TEXT));
        }
        for w in r.ways.iter().rev().take(2) {
            ui.label(
                RichText::new(format!(
                    "{} told the way to {}{}",
                    w.who,
                    w.to_name,
                    if w.coin > 0 {
                        format!(" ({} chits)", w.coin)
                    } else {
                        String::new()
                    }
                ))
                .color(theme::TEXT),
            );
        }
        for note in r.notes.iter().rev().take(3) {
            ui.label(RichText::new(note).small().color(theme::TEXT_DIM));
        }
    });
}

/// The road as a strip: the waystations in road order on a line, found ones filled, the one the
/// player stands by ringed, a road sold to a band in red, the cart booked as an arrow.
fn road_strip(
    ui: &mut egui::Ui,
    st: &[engine_script::road::Station],
    r: &engine_script::road::Road,
) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 64.0), Sense::hover());
    let painter = ui.painter();
    let n = st.len().max(2);
    let x_of = |i: usize| rect.min.x + 14.0 + (w - 28.0) * i as f32 / (n - 1) as f32;
    let y = rect.min.y + 26.0;
    painter.line_segment(
        [Pos2::new(x_of(0), y), Pos2::new(x_of(n - 1), y)],
        egui::Stroke::new(2.0, Color32::from_rgb(0x6e, 0x5e, 0x40)),
    );
    let idx = |id: &str| st.iter().position(|s| s.id == id);
    // A road sold: the road into its waystation red, a cross where the band waits on it.
    for s in r.sold.iter().filter(|s| s.state != "lapsed") {
        if let Some(j) = idx(&s.to).filter(|&j| j > 0) {
            let a = Pos2::new(x_of(j - 1), y);
            let b = Pos2::new(x_of(j), y);
            painter.line_segment([a, b], egui::Stroke::new(4.0, ODDS_BAD));
            let m = a + (b - a) * 0.6;
            let k = 4.5;
            let cross = egui::Stroke::new(2.0, theme::TEXT);
            painter.line_segment([m + Vec2::new(-k, -k), m + Vec2::new(k, k)], cross);
            painter.line_segment([m + Vec2::new(-k, k), m + Vec2::new(k, -k)], cross);
        }
    }
    if let Some(b) = r.bookings.iter().rev().find(|b| b.state == "booked")
        && let (Some(i), Some(j)) = (idx(&b.from), idx(&b.to))
    {
        let (a, c) = (Pos2::new(x_of(i), y - 9.0), Pos2::new(x_of(j), y - 9.0));
        painter.arrow(a, c - a, egui::Stroke::new(2.0, WHEN));
    }
    for (i, s) in st.iter().enumerate() {
        let c = Pos2::new(x_of(i), y);
        if s.known {
            painter.circle_filled(c, 6.0, SPEAKER);
        } else {
            painter.circle_filled(c, 6.0, Color32::from_rgb(0x1a, 0x1b, 0x17));
            painter.circle_stroke(c, 5.5, egui::Stroke::new(1.4, theme::TEXT_DIM));
        }
        if s.here {
            painter.circle_stroke(c, 10.0, egui::Stroke::new(1.6, ODDS_GOOD));
        }
        // Names below and above the road by turns, so neighbours don't run together.
        let below = i % 2 == 0;
        let align = match (i == 0, i + 1 == st.len(), below) {
            (true, _, true) => egui::Align2::LEFT_TOP,
            (true, _, false) => egui::Align2::LEFT_BOTTOM,
            (_, true, true) => egui::Align2::RIGHT_TOP,
            (_, true, false) => egui::Align2::RIGHT_BOTTOM,
            (_, _, true) => egui::Align2::CENTER_TOP,
            _ => egui::Align2::CENTER_BOTTOM,
        };
        let name = s.name.strip_prefix("the ").unwrap_or(&s.name);
        painter.text(
            Pos2::new(c.x, if below { y + 11.0 } else { y - 11.0 }),
            align,
            name,
            egui::FontId::proportional(12.0),
            if s.known {
                theme::TEXT
            } else {
                theme::TEXT_DIM
            },
        );
    }
}

/// Market day (engine_script::fair, Round 56): the market and its bell, the pleas at its
/// court (judges, witnesses, what it found), each trader's faults on the assize's ladder,
/// whoever is in the pillory, deals seen on the road before the bell, what the player bought
/// and how it weighed, and merchants beaten down lately.
fn fair_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::case::hour_words;
    use engine_script::fair::{Fair, weighs_words};
    let Some(f) = world.get_resource::<Fair>().cloned() else {
        return;
    };
    if f.purchases.is_empty()
        && f.forestalled.is_empty()
        && f.pleas.is_empty()
        && f.notes.is_empty()
    {
        return;
    }
    let defs = world
        .get_resource::<engine_script::quest_world::StoryWorld>()
        .map(|w| w.fair.clone())
        .unwrap_or_default();
    let now = engine_script::quest_world::game_hours(world);
    let saying = !f.queue.is_empty();
    ui.add_space(8.0);
    let top = ui.vertical(|ui| heading(ui, "Market day")).response;
    if tab.scroll_to.as_deref() == Some("market") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let panel = egui::Frame::new()
        .fill(Color32::from_rgb(0x1b, 0x1a, 0x16))
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x8e, 0x76, 0x3c)))
        .inner_margin(egui::Margin::same(8))
        .corner_radius(4.0);
    panel.show(ui, |ui| {
        ui.set_width(ui.available_width());
        if let Some(m) = defs.markets.first() {
            let h = now.rem_euclid(24.0);
            let rung = f.rung.get(&m.id).copied() == Some((now / 24.0).floor() as i64);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(m.name.clone())
                        .strong()
                        .size(15.0)
                        .color(SPEAKER),
                );
                let (s, c) = if h < m.bell {
                    (format!("before the bell ({})", hour_words(m.bell)), WHEN)
                } else if h < m.close || m.close <= 0.0 {
                    (
                        if rung {
                            "open: the bell has rung".to_string()
                        } else {
                            "open".to_string()
                        },
                        ODDS_GOOD,
                    )
                } else {
                    ("shut for the day".to_string(), theme::TEXT_DIM)
                };
                ui.label(RichText::new(s).strong().color(c));
            });
            ui.label(
                RichText::new(format!(
                    "{} keeps it; its court sits at the cross, {} judging.",
                    m.steward,
                    m.traders.join(", ")
                ))
                .color(theme::TEXT_DIM),
            );
        }
        for (n, p) in f.pleas.iter().rev().take(2).enumerate() {
            ui.separator();
            let kind = if p.kind == "forestalling" {
                "forestalling"
            } else {
                "short weight"
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("{}: {kind}", p.defendant))
                        .strong()
                        .size(15.0)
                        .color(SPEAKER),
                );
                let (s, c) = match p.state.as_str() {
                    "summoned" => (format!("the court sits {}", hour_words(p.due_h)), WHEN),
                    "sitting" => ("gathering at the cross".to_string(), WHEN),
                    "saying" => ("the court sits".to_string(), SPOT_COOL),
                    "agreed" => ("agreed: no plea".to_string(), ODDS_GOOD),
                    _ => match p.sentence.as_str() {
                        "plaintiff_amerced" => ("not proved".to_string(), ODDS_BAD),
                        "amerced" => (format!("found: amerced {} chits", p.fine), ODDS_GOOD),
                        "forfeit" => ("found: goods forfeit".to_string(), ODDS_GOOD),
                        "pillory" => ("found: the pillory".to_string(), ODDS_GOOD),
                        "barred" => ("found: barred from the market".to_string(), ODDS_GOOD),
                        s => (s.to_string(), theme::TEXT_DIM),
                    },
                };
                ui.label(RichText::new(s).strong().color(c));
                if n == 0 && saying {
                    ui.label(RichText::new("(said over heads now)").color(theme::TEXT_DIM));
                }
            });
            let mut line = format!("{}, pleaded by you", p.what);
            if !p.judges.is_empty() {
                line += &format!("; judged by {}", p.judges.join(" and "));
            }
            line += &if p.witnesses.is_empty() {
                "; nobody saw it but you".to_string()
            } else {
                format!("; saw it: {}", p.witnesses.join(", "))
            };
            ui.label(RichText::new(line).color(theme::TEXT));
            // What the court gives, once it has said it.
            if !p.sentence_words.is_empty() && matches!(p.state.as_str(), "heard" | "agreed") {
                ui.label(
                    RichText::new(format!("\u{201c}{}.\u{201d}", p.sentence_words))
                        .italics()
                        .color(theme::TEXT),
                );
            }
        }
        let mut faults: Vec<(&String, &u32)> = f.faults.iter().filter(|(_, n)| **n > 0).collect();
        faults.sort();
        if !faults.is_empty() {
            ui.separator();
            ui.label(RichText::new("The assize's ladder").color(theme::TEXT_DIM));
        }
        for (who, n) in faults {
            let barred = f.barred.get(who).is_some_and(|u| *u > now);
            ui.horizontal_wrapped(|ui| {
                ui.add_space(10.0);
                ui.label(RichText::new(who).strong().color(if barred {
                    ODDS_BAD
                } else {
                    theme::TEXT
                }));
                fair_ladder(ui, *n);
                let next = match n {
                    1 => "next: 8 chits",
                    2 => "next: the pillory",
                    3 => "next: barred",
                    _ if barred => "barred",
                    _ => "barred again",
                };
                ui.label(RichText::new(next).color(theme::TEXT_DIM));
            });
        }
        for x in f.pillory.iter().filter(|x| !x.done) {
            ui.label(
                RichText::new(format!(
                    "{} in the pillory for {}, till {}",
                    x.who,
                    x.why,
                    hour_words(x.until_h)
                ))
                .strong()
                .color(WHEN),
            );
        }
        for d in f.forestalled.iter().rev().take(1) {
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("Before the bell")
                        .strong()
                        .size(15.0)
                        .color(SPEAKER),
                );
                let seen = d.saw.iter().any(|s| s == "player");
                ui.label(
                    RichText::new(if d.pleaded {
                        "pleaded"
                    } else if seen {
                        "you saw it"
                    } else {
                        "nobody saw it"
                    })
                    .strong()
                    .color(if seen { WHEN } else { theme::TEXT_DIM }),
                );
            });
            ui.label(
                RichText::new(format!(
                    "{} bought up {}'s {} at {}, {}, to sell dear.",
                    d.who,
                    d.seller,
                    d.goods,
                    d.at_name,
                    hour_words(d.at_h)
                ))
                .color(theme::TEXT),
            );
        }
        if !f.purchases.is_empty() {
            ui.separator();
            ui.label(RichText::new("Bought at the market").color(theme::TEXT_DIM));
        }
        for p in f.purchases.iter().rev().take(3) {
            let what = defs
                .assize
                .iter()
                .find(|a| a.item == p.item)
                .map(|a| a.name.clone())
                .unwrap_or_else(|| p.item.replace('_', " "));
            let (w, c) = match p.weighed.as_str() {
                "short" => (format!("weighed {}", weighs_words(p.weighs)), ODDS_BAD),
                "full" => ("full weight".to_string(), ODDS_GOOD),
                _ => ("not weighed".to_string(), theme::TEXT_DIM),
            };
            ui.horizontal_wrapped(|ui| {
                ui.add_space(10.0);
                ui.label(
                    RichText::new(format!("{what} from {}", p.merchant))
                        .strong()
                        .color(theme::TEXT),
                );
                ui.label(RichText::new(w).color(c));
                ui.label(
                    RichText::new(if p.saw.is_empty() {
                        "nobody saw it sold".to_string()
                    } else {
                        format!("{} saw it sold", p.saw.len())
                    })
                    .color(theme::TEXT_DIM),
                );
            });
        }
        for b in f.bargains.iter().rev().take(2) {
            ui.label(
                RichText::new(format!(
                    "{} beaten down {} chits lately{}",
                    b.merchant,
                    b.saved,
                    if b.saved >= 5.0 { ": remembers it" } else { "" }
                ))
                .color(theme::TEXT),
            );
        }
        for note in f.notes.iter().rev().take(3) {
            ui.label(RichText::new(note).small().color(theme::TEXT_DIM));
        }
    });
}

/// The assize's ladder as four pips (amerced, amerced, the pillory, barred), filled to the
/// faults found.
fn fair_ladder(ui: &mut egui::Ui, faults: u32) {
    const STEPS: [&str; 4] = ["4", "8", "P", "B"];
    let (r, _) = ui.allocate_exact_size(Vec2::new(22.0 * 4.0, 16.0), Sense::hover());
    let painter = ui.painter();
    for (k, label) in STEPS.iter().enumerate() {
        let c = Pos2::new(r.min.x + 11.0 + 22.0 * k as f32, r.center().y);
        let done = (k as u32) < faults;
        if done {
            let color = if k >= 2 { ODDS_BAD } else { WHEN };
            painter.circle_filled(c, 8.0, color);
        } else {
            painter.circle_stroke(c, 7.5, egui::Stroke::new(1.4, theme::TEXT_DIM));
        }
        painter.text(
            c,
            egui::Align2::CENTER_CENTER,
            *label,
            egui::FontId::proportional(10.0),
            if done {
                Color32::from_rgb(0x1b, 0x1a, 0x16)
            } else {
                theme::TEXT_DIM
            },
        );
    }
}

/// The lodge (engine_script::guild, Round 57): the player's rank in the smiths' lodge (its
/// ladder), who vouched, the piece before the wardens, the searchers' round shop by shop, the
/// false work the player knows of, blank work, contracts, quarterage and relief.
fn lodge_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::guild::{Guild, rank_n};
    let Some(g) = world.get_resource::<Guild>().cloned() else {
        return;
    };
    let defs = world
        .get_resource::<engine_script::quest_world::StoryWorld>()
        .map(|w| w.guild.clone())
        .unwrap_or_default();
    let Some(l) = defs.lodges.first().cloned() else {
        return;
    };
    let me = g.member(&l.id).cloned().unwrap_or_default();
    if g.made.is_empty()
        && g.searches.is_empty()
        && g.notes.is_empty()
        && g.falses.is_empty()
        && me.rank.is_empty()
    {
        return;
    }
    let now = engine_script::quest_world::game_hours(world);
    let saying = !g.queue.is_empty();
    ui.add_space(8.0);
    let top = ui.vertical(|ui| heading(ui, "The lodge")).response;
    if tab.scroll_to.as_deref() == Some("lodge") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let panel = egui::Frame::new()
        .fill(Color32::from_rgb(0x1b, 0x1a, 0x16))
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x8e, 0x76, 0x3c)))
        .inner_margin(egui::Margin::same(8))
        .corner_radius(4.0);
    panel.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(l.name.clone())
                    .strong()
                    .size(15.0)
                    .color(SPEAKER),
            );
            ui.label(RichText::new("of the Makers' Compact").color(theme::TEXT_DIM));
        });
        lodge_ladder(ui, rank_n(&me.rank));
        let mut who = format!(
            "Wardens and searchers: {}. Members: {}.",
            l.wardens.join(" and "),
            l.members.join(", ")
        );
        if !me.lost.is_empty() {
            who += " The freedom lost: quarterage unpaid.";
        }
        ui.label(RichText::new(who).color(theme::TEXT_DIM));
        if rank_n(&me.rank) == 2 || !me.vouched.is_empty() {
            ui.label(
                RichText::new(format!(
                    "Vouched for by {} ({} of {})",
                    if me.vouched.is_empty() {
                        "nobody yet".to_string()
                    } else {
                        me.vouched.join(", ")
                    },
                    me.vouched.len(),
                    l.vouch
                ))
                .color(if me.vouched.len() >= l.vouch {
                    ODDS_GOOD
                } else {
                    theme::TEXT
                }),
            );
        }
        if let Some(x) = g.exam.clone().or_else(|| g.last_exam.clone()) {
            ui.separator();
            let kind = if x.kind == "piece" {
                "The masterpiece"
            } else {
                "The lodge's test"
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(kind).strong().size(15.0).color(SPEAKER));
                let (s, c) = match x.state.as_str() {
                    "gathering" => ("the wardens gather at the smithy", WHEN),
                    "saying" => ("before the wardens", SPOT_COOL),
                    _ if x.passed => ("passed", ODDS_GOOD),
                    _ => ("failed", ODDS_BAD),
                };
                ui.label(RichText::new(s).strong().color(c));
                if g.exam.is_some() && saying {
                    ui.label(RichText::new("(said over heads now)").color(theme::TEXT_DIM));
                }
            });
            ui.label(
                RichText::new(format!(
                    "{} {} of the player's make shown; {} or better wanted",
                    x.quality,
                    x.item.replace('_', " "),
                    x.need
                ))
                .color(theme::TEXT),
            );
            if me.missed > 0 && x.kind == "test" {
                ui.label(
                    RichText::new(format!(
                        "{} of the three questions missed: one better wanted",
                        me.missed
                    ))
                    .color(theme::TEXT_DIM),
                );
            }
        }
        if let Some(s) = g.searches.last() {
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("The searchers' round")
                        .strong()
                        .size(15.0)
                        .color(SPEAKER),
                );
                let (t, c) = match s.state.as_str() {
                    "going" | "saying" => ("going round", WHEN),
                    "burning" => ("to the cross with the false work", ODDS_BAD),
                    "burnt" => ("burning it at the cross", ODDS_BAD),
                    _ if s.found.is_empty() => ("done: nothing false found", theme::TEXT_DIM),
                    _ => ("done: false work burnt", ODDS_GOOD),
                };
                ui.label(RichText::new(t).strong().color(c));
            });
            for (k, st) in s.stops.iter().enumerate() {
                let here = k == s.i && matches!(s.state.as_str(), "going" | "saying");
                let (t, c) = match st.state.as_str() {
                    "clean" => ("clean".to_string(), ODDS_GOOD),
                    "found" => ("false work found".to_string(), ODDS_BAD),
                    "hidden" => ("nothing found (it was hidden)".to_string(), theme::TEXT_DIM),
                    _ if here => ("searching now".to_string(), WHEN),
                    _ => ("not yet".to_string(), theme::TEXT_DIM),
                };
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(format!("{}'s", st.who))
                            .strong()
                            .color(if here { WHEN } else { theme::TEXT }),
                    );
                    ui.label(RichText::new(t).color(c));
                    let mut by = format!("searched by {}", st.searcher);
                    if !st.aside.is_empty() {
                        by += &format!("; {} stands aside", st.aside);
                    }
                    ui.label(RichText::new(by).color(theme::TEXT_DIM));
                });
            }
        } else if l.search_every > 0 {
            ui.label(
                RichText::new(format!(
                    "The searchers go round every {} days at {}.",
                    l.search_every,
                    engine_script::case::hour_words(l.search_hour)
                ))
                .color(theme::TEXT_DIM),
            );
        }
        for f in defs.false_work.iter() {
            let Some(st) = g.falses.get(&f.id) else {
                continue;
            };
            if st.state.is_empty() {
                continue;
            }
            ui.separator();
            let (t, c) = match st.state.as_str() {
                "bought" => (format!("bought of {}: whose?", st.bought_from), WHEN),
                "named" => (format!("{} named as its maker", f.who), WHEN),
                "told" => (format!("told to {}", st.told_to), SPOT_COOL),
                "found" => ("found by the searchers".to_string(), ODDS_GOOD),
                _ => ("burnt at the cross".to_string(), ODDS_GOOD),
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("False work")
                        .strong()
                        .size(15.0)
                        .color(SPEAKER),
                );
                ui.label(RichText::new(t).strong().color(c));
            });
            let maker = if matches!(st.state.as_str(), "bought") {
                "someone's".to_string()
            } else {
                format!("{}'s", f.who)
            };
            ui.label(RichText::new(format!("{maker} {}: {}", f.what, f.flaw)).color(theme::TEXT));
            if let Some(n) = g.faults.get(&f.who).filter(|n| **n > 0) {
                ui.label(
                    RichText::new(format!(
                        "{}: fault {n}, {}",
                        f.who,
                        match n {
                            1 => "amerced 6 chits",
                            2 => "amerced 12 chits",
                            _ => "put out of the lodge",
                        }
                    ))
                    .color(ODDS_BAD),
                );
            }
        }
        if !g.blanks.is_empty() || !g.orders.is_empty() || rank_n(&me.rank) >= 3 {
            ui.separator();
        }
        for b in g.blanks.iter().rev().take(2) {
            let (t, c) = match b.state.as_str() {
                "sold" => (format!("the lodge wants {} chits", l.blank_fine), WHEN),
                "paid" => ("fined, paid".to_string(), theme::TEXT_DIM),
                _ => ("unpaid: the lodge's shops barred".to_string(), ODDS_BAD),
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!(
                        "Blank work: {} sold to {}",
                        b.item.replace('_', " "),
                        b.merchant
                    ))
                    .strong()
                    .color(theme::TEXT),
                );
                ui.label(RichText::new(t).color(c));
            });
        }
        for o in g.orders.iter().rev().take(2) {
            let d = defs.orders.iter().find(|d| d.id == o.id);
            let Some(d) = d else {
                continue;
            };
            let (t, c) = match o.state.as_str() {
                "taken" if now > o.due_h => ("late: half pay".to_string(), ODDS_BAD),
                "taken" => (
                    format!("due {}", engine_script::rumour::when_words(o.due_h, now)),
                    WHEN,
                ),
                _ if o.late => ("delivered late".to_string(), theme::TEXT_DIM),
                _ => ("delivered".to_string(), ODDS_GOOD),
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("Contract: {} for {}", d.words, d.who))
                        .strong()
                        .color(theme::TEXT),
                );
                ui.label(RichText::new(t).color(c));
            });
        }
        if rank_n(&me.rank) >= 3 {
            let paid = me.paid_to_h > now;
            ui.label(
                RichText::new(format!(
                    "Quarterage {} chits a week: {}. Relief from the box: {} of {} times.",
                    l.dues,
                    if paid { "paid" } else { "owed" },
                    me.relief_n,
                    l.relief_times
                ))
                .color(if paid { theme::TEXT_DIM } else { WHEN }),
            );
        }
        let made: Vec<String> = g
            .made
            .iter()
            .rev()
            .take(4)
            .map(|m| {
                let mut s = format!("{} {}", m.quality, m.item.replace('_', " "));
                if !m.sold_to.is_empty() {
                    s += &format!(" (sold to {})", m.sold_to);
                } else if m.gone {
                    s += " (given up)";
                }
                s
            })
            .collect();
        if !made.is_empty() {
            ui.label(
                RichText::new(format!("Made lately: {}", made.join(", "))).color(theme::TEXT_DIM),
            );
        }
        for note in g.notes.iter().rev().take(3) {
            ui.label(RichText::new(note).small().color(theme::TEXT_DIM));
        }
    });
}

/// The Compact's ranks as a row of steps, the player's filled, as wide as the side allows.
fn lodge_ladder(ui: &mut egui::Ui, rank: usize) {
    const STEPS: [&str; 5] = ["foreign", "apprentice", "journeyman", "free", "master"];
    let w = (ui.available_width() / 5.0).clamp(60.0, 86.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(w * 5.0, 24.0), Sense::hover());
    let painter = ui.painter();
    for (k, label) in STEPS.iter().enumerate() {
        let x0 = r.min.x + w * k as f32;
        let rect =
            egui::Rect::from_min_size(Pos2::new(x0 + 2.0, r.min.y + 2.0), Vec2::new(w - 6.0, 20.0));
        let (fill, text) = if k == rank {
            (SPEAKER, Color32::from_rgb(0x1b, 0x1a, 0x16))
        } else if k < rank {
            (Color32::from_rgb(0x3e, 0x5a, 0x3a), theme::TEXT)
        } else {
            (Color32::from_rgb(0x26, 0x25, 0x20), theme::TEXT_DIM)
        };
        painter.rect_filled(rect, 3.0, fill);
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            *label,
            egui::FontId::proportional(12.0),
            text,
        );
    }
}

/// Companions (engine_script::companion, Round 54; the RPG's party): who travels with the
/// player, how they think it goes (approval, its tier), and what each last said over their
/// head.
fn companion_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::companion::{Companions, deed_words, members};
    let ms = members(world);
    let Some(cs) = world.get_resource::<Companions>().cloned() else {
        return;
    };
    if ms.is_empty() && cs.said.is_empty() {
        return;
    }
    ui.add_space(8.0);
    let top = ui.vertical(|ui| heading(ui, "Companions")).response;
    if tab.scroll_to.as_deref() == Some("companion") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let panel = egui::Frame::new()
        .fill(Color32::from_rgb(0x19, 0x1c, 0x1a))
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x4e, 0x6a, 0x58)))
        .inner_margin(egui::Margin::same(8))
        .corner_radius(4.0);
    panel.show(ui, |ui| {
        ui.set_width(ui.available_width());
        if ms.is_empty() {
            ui.label(RichText::new("Nobody travels with you.").color(theme::TEXT_DIM));
        }
        for m in &ms {
            let name = m["name"].as_str().unwrap_or_default();
            let approval = m["approval"].as_i64().unwrap_or(0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(name).strong().size(15.0).color(SPEAKER));
                let kind = m["kind"].as_str().unwrap_or_default();
                let wage = m["wage"].as_u64().unwrap_or(0);
                let what = if kind == "companion" {
                    "companion".to_string()
                } else {
                    format!("follower \u{b7} {wage} chits a day")
                };
                ui.label(RichText::new(what).color(theme::TEXT_DIM));
                if m["due"] == true {
                    ui.label(RichText::new("wage owed").strong().color(ODDS_BAD));
                }
            });
            ui.horizontal_wrapped(|ui| {
                approval_bar(ui, approval);
                ui.label(
                    RichText::new(format!(
                        "{} ({approval:+})",
                        m["tier"].as_str().unwrap_or_default()
                    ))
                    .strong()
                    .color(if approval < -20 {
                        ODDS_BAD
                    } else if approval >= 25 {
                        ODDS_GOOD
                    } else {
                        theme::TEXT
                    }),
                );
            });
            if let Some(s) = cs.said.get(name) {
                let what = match s.kind.as_str() {
                    "approval" => format!(
                        "{} {} ({:+})",
                        if s.amount > 0.0 {
                            "approved of"
                        } else {
                            "minded"
                        },
                        deed_words(&s.what),
                        s.amount
                    ),
                    "companion_joins" => "joined".to_string(),
                    "wage_due" => format!("asked for their wage ({} chits)", s.amount),
                    _ => format!("parted: {}", s.what),
                };
                ui.label(RichText::new(format!("Last said: {what}")).color(theme::TEXT));
            }
        }
        for (name, s) in cs
            .said
            .iter()
            .filter(|(n, _)| !ms.iter().any(|m| m["name"] == n.as_str()))
        {
            if s.kind == "companion_parts" {
                ui.label(
                    RichText::new(format!("{name} parted: {}", s.what)).color(theme::TEXT_DIM),
                );
            }
        }
        for note in cs.notes.iter().rev().take(3) {
            ui.label(RichText::new(note).small().color(theme::TEXT_DIM));
        }
    });
}

/// Approval -100..100 as a bar: the tiers marked, where they stand.
fn approval_bar(ui: &mut egui::Ui, approval: i64) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(160.0, 10.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 3.0, GRID);
    let x = |a: f32| r.min.x + r.width() * ((a + 100.0) / 200.0).clamp(0.0, 1.0);
    for t in [-20.0, 25.0, 50.0, 80.0] {
        p.line_segment(
            [Pos2::new(x(t), r.min.y), Pos2::new(x(t), r.max.y)],
            egui::Stroke::new(1.0, theme::TEXT_DIM),
        );
    }
    let zero = x(0.0);
    let at = x(approval as f32);
    let color = if approval < -20 {
        ODDS_BAD
    } else if approval >= 25 {
        ODDS_GOOD
    } else {
        WHEN
    };
    p.rect_filled(
        Rect::from_min_max(
            Pos2::new(zero.min(at), r.min.y + 2.0),
            Pos2::new(zero.max(at), r.max.y - 2.0),
        ),
        2.0,
        color,
    );
    p.circle_filled(Pos2::new(at, r.center().y), 5.0, color);
}

/// Good report as pips: filled for each that says it, the ones common fame needs outlined.
fn fame_gauge(ui: &mut egui::Ui, reports: usize, needed: usize) {
    let n = needed.max(reports).max(1);
    let (r, _) = ui.allocate_exact_size(Vec2::new(14.0 * n as f32, 12.0), Sense::hover());
    let p = ui.painter();
    for k in 0..n {
        let c = Pos2::new(r.min.x + 7.0 + 14.0 * k as f32, r.center().y);
        if k < reports {
            let color = if reports >= needed { ODDS_BAD } else { WHEN };
            p.circle_filled(c, 5.0, color);
        } else {
            p.circle_stroke(c, 4.5, egui::Stroke::new(1.2, theme::TEXT_DIM));
        }
    }
}

/// A small bar for one half of the Rule of 15: the part where a face is known tinted (left of
/// the mark when `known_left`, else right), the mark, and where this account stands.
fn rule_gauge(ui: &mut egui::Ui, value: f32, limit: f32, known_left: bool, ok: bool) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(120.0, 10.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 3.0, GRID);
    let x = |f: f32| r.min.x + r.width() * f.clamp(0.0, 1.0);
    let known = if known_left {
        Rect::from_min_max(r.min, Pos2::new(x(limit), r.max.y))
    } else {
        Rect::from_min_max(Pos2::new(x(limit), r.min.y), r.max)
    };
    p.rect_filled(known, 3.0, ODDS_GOOD.gamma_multiply(0.25));
    p.line_segment(
        [
            Pos2::new(x(limit), r.min.y - 2.0),
            Pos2::new(x(limit), r.max.y + 2.0),
        ],
        egui::Stroke::new(1.5, theme::TEXT_DIM),
    );
    let at = Pos2::new(x(value), r.center().y);
    p.circle_filled(at, 5.0, if ok { ODDS_GOOD } else { ODDS_BAD });
}

/// 🔒 The law (engine_script::bounty, Round 42): each region's bounty, the crimes it is for
/// (who saw them, what was taken), how earlier ones were settled, the watchman's stop going on
/// and the last things that happened. Shown once anything is owed or was settled.
fn law_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    let Some(law) = world.get_resource::<engine_script::bounty::Law>() else {
        return;
    };
    if law.regions.is_empty()
        && law.stop.is_none()
        && law.asked.is_none()
        && law.escort.is_none()
        && law.notes.is_empty()
        && law.fences.is_empty()
        && law.lifted.is_empty()
        && law.dead.is_empty()
        && law.robbed.is_empty()
    {
        return;
    }
    let law = law.clone();
    // When word of each region fades and how long its bar runs (round 44), as story.law says.
    let told = engine_script::bounty::describe(world);
    ui.add_space(8.0);
    let top = ui.vertical(|ui| heading(ui, "🔒 The law")).response;
    if tab.scroll_to.as_deref() == Some("law") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let panel = egui::Frame::new()
        .fill(Color32::from_rgb(0x1c, 0x1a, 0x16))
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x5a, 0x4a, 0x2e)))
        .inner_margin(egui::Margin::same(8))
        .corner_radius(4.0);
    panel.show(ui, |ui| {
        ui.set_width(ui.available_width());
        if let Some(s) = &law.stop {
            ui.label(
                RichText::new(format!(
                    "Stopped by {} for {} in {}",
                    if s.guard_name.is_empty() {
                        "the watch"
                    } else {
                        s.guard_name.as_str()
                    },
                    s.crime,
                    s.region
                ))
                .strong()
                .color(ODDS_BAD),
            );
            if s.sanctuary {
                ui.label(
                    RichText::new("  in sanctuary at a shrine: the watch can't take them there")
                        .color(SPOT_COOL),
                );
            }
            ui.add_space(4.0);
        }
        // Round 45: the night watch's question, and a night held till morning.
        if let Some(a) = &law.asked {
            ui.label(
                RichText::new(format!(
                    "Who goes there? {} asks, in {}",
                    a.guard_name, a.region
                ))
                .strong()
                .color(WHEN),
            );
            let how = match (a.passed, a.dark) {
                (true, _) => "  answered: the watch lets them pass",
                (false, true) => {
                    "  out in the dark with no light but the watch's lantern: harder to talk round"
                }
                (false, false) => "  a lodging here, a good word or a few chits lets them pass",
            };
            ui.label(RichText::new(how).color(theme::TEXT));
            ui.add_space(4.0);
        }
        if let Some(e) = &law.escort {
            let text = if e.night && e.leg == engine_script::bounty::Leg::Released {
                format!(
                    "Let out of {} at first light by {}: nothing owed",
                    e.cell_title, e.guard_name
                )
            } else if e.night {
                format!(
                    "Held till morning by {} in {}: nothing owed, out at first light",
                    e.guard_name, e.cell_title
                )
            } else {
                format!("{} takes them to {}", e.guard_name, e.cell_title)
            };
            ui.label(RichText::new(text).strong().color(WHEN));
            ui.add_space(4.0);
        }
        for (name, r) in &law.regions {
            let about = &told["regions"][name.as_str()];
            let owed = if r.bounty > 0 {
                RichText::new(format!("{name}: {} chits owed", r.bounty))
                    .strong()
                    .color(ODDS_BAD)
            } else {
                RichText::new(format!("{name}: nothing owed"))
                    .strong()
                    .color(ODDS_GOOD)
            };
            ui.label(owed);
            for c in &r.charges {
                let mut parts = vec![if c.slain.is_empty() {
                    format!("{} {} chits", c.crime, c.chits)
                } else {
                    format!(
                        "{} of {} {} chits, owed to their household",
                        c.crime, c.slain, c.chits
                    )
                }];
                if !c.goods.is_empty() {
                    parts.push(c.goods.clone());
                }
                if !c.witness.is_empty() {
                    parts.push(format!("seen by {}", c.witness));
                }
                if !c.place.is_empty() {
                    parts.push(format!("at {}", c.place));
                }
                ui.label(RichText::new(format!("  • {}", parts.join(" · "))).color(theme::TEXT));
            }
            for s in &r.history {
                let mut text = format!("  settled: {}", s.how);
                if s.chits > 0 {
                    text += &format!(", {} chits", s.chits);
                }
                if s.days > 0 {
                    text += &format!(
                        ", {} in the lockup",
                        if s.days == 1 {
                            "a day".to_string()
                        } else {
                            format!("{} days", s.days)
                        }
                    );
                }
                if !s.crimes.is_empty() {
                    text += &format!(" ({})", s.crimes.join(", "));
                }
                ui.label(RichText::new(text).color(theme::TEXT_DIM));
            }
            if r.charges.iter().any(|c| c.crime == "murder") {
                ui.label(
                    RichText::new("  word of a murder never fades; the watch takes no coin for it")
                        .color(ODDS_BAD),
                );
            }
            if let Some(h) = about["fades_in_h"].as_f64() {
                let when = hours_words(h);
                let text = if told["here"].as_str() == Some(name.as_str()) {
                    format!("  word of it fades {when} after they leave")
                } else {
                    format!("  word of it fades in {when} if they keep away")
                };
                ui.label(RichText::new(text).color(WHEN));
            }
            let barred = about["barred_h"].as_f64().unwrap_or(0.0);
            if barred > 0.0 {
                let leave = about["leave_h"].as_f64().unwrap_or(0.0);
                let mut text = format!("  abjured: barred for {}", hours_words(barred));
                if leave > 0.0 {
                    text += &format!(
                        ", {} to be gone (the watch lets them go)",
                        hours_words(leave)
                    );
                }
                ui.label(RichText::new(text).color(ODDS_BAD));
            }
            if r.let_off {
                ui.label(theme::dim("  let off here once: not again"));
            }
            if r.evaded > 0 {
                ui.label(
                    RichText::new(format!(
                        "  walked off from the night watch {}: the next watchman has heard",
                        if r.evaded == 1 {
                            "once".to_string()
                        } else {
                            format!("{} times", r.evaded)
                        }
                    ))
                    .color(WHEN),
                );
            }
        }
        // Round 46: the fences and what each makes of them, and the goods still hot.
        for f in told["fences"].as_array().into_iter().flatten() {
            let name = f["name"].as_str().unwrap_or_default();
            let worth = f["worth"].as_u64().unwrap_or(0);
            let wary = f["wary_h"].as_f64().unwrap_or(0.0);
            let (text, color) = if f["known"] == json!(true) {
                (
                    format!(
                        "{name}, a fence, knows them: {worth} chits' worth fenced{}",
                        if f["trusted"] == json!(true) {
                            ", trusted with hot goods"
                        } else {
                            ""
                        }
                    ),
                    ODDS_GOOD,
                )
            } else if wary > 0.0 {
                (
                    format!(
                        "{name}, a fence, won't hear of it for {}",
                        hours_words(wary)
                    ),
                    ODDS_BAD,
                )
            } else {
                (
                    format!("{name}, a fence, doesn't know them"),
                    theme::TEXT_DIM,
                )
            };
            ui.label(RichText::new(text).strong().color(color));
        }
        let hot: Vec<String> = told["lifted"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|l| l["hot_h"].as_f64().unwrap_or(0.0) > 0.0 && l["carried"] == json!(true))
            .map(|l| {
                format!(
                    "  hot in {}: {} (word of it fades in {})",
                    l["region"].as_str().unwrap_or_default(),
                    l["name"].as_str().unwrap_or_default(),
                    hours_words(l["hot_h"].as_f64().unwrap_or(0.0))
                )
            })
            .collect();
        for h in hot {
            ui.label(RichText::new(h).color(WHEN));
        }
        // Round 47: the dead, as the town found them, and what became of them.
        for d in told["dead"].as_array().into_iter().flatten() {
            let text = |k: &str| d[k].as_str().unwrap_or_default().to_string();
            let mine = d["by_player"] == json!(true);
            ui.label(
                RichText::new(format!(
                    "{}: {}{}",
                    text("who"),
                    text("verdict"),
                    if mine { ", at their hand" } else { "" }
                ))
                .strong()
                .color(if mine { ODDS_BAD } else { theme::TEXT }),
            );
            let mut parts = Vec::new();
            if !text("finder").is_empty() {
                parts.push(format!("found by {}", text("finder")));
            }
            if !text("viewer").is_empty() {
                parts.push(format!("viewed by {}", text("viewer")));
            }
            if !text("named_by").is_empty() {
                parts.push(format!(
                    "{} named {}",
                    text("named_by"),
                    if mine && d["killer"] != json!("") {
                        "them".to_string()
                    } else {
                        text("killer")
                    }
                ));
            }
            if d["wergild"].as_u64().unwrap_or(0) > 0 {
                parts.push(format!(
                    "wergild {} chits paid to {}",
                    d["wergild"],
                    text("paid_to")
                ));
            }
            if !text("grave").is_empty() {
                parts.push(format!("buried at {}", text("grave")));
            } else if let Some(h) = d["bury_in_h"].as_f64() {
                parts.push(format!("to be buried in {}", hours_words(h)));
            }
            let mourned = d["mourned_h"].as_f64().unwrap_or(0.0);
            if mourned > 0.0 {
                parts.push(format!(
                    "the household mourns {} more",
                    hours_words(mourned)
                ));
            }
            if !parts.is_empty() {
                ui.label(RichText::new(format!("  {}", parts.join(" · "))).color(theme::TEXT));
            }
        }
        // Round 49: robberies of the player, and what became of each.
        if let Some(f) = told["fetching"].as_str() {
            ui.label(RichText::new(f).strong().color(SPOT_COOL));
        }
        for r in told["robbed"].as_array().into_iter().flatten() {
            let text = |k: &str| r[k].as_str().unwrap_or_default().to_string();
            let open = r["how"] == json!("");
            ui.label(
                RichText::new(format!(
                    "Robbed by {}{}: {}",
                    text("by"),
                    if text("place").is_empty() {
                        String::new()
                    } else {
                        format!(" at {}", text("place"))
                    },
                    text("what")
                ))
                .strong()
                .color(if open { ODDS_BAD } else { theme::TEXT }),
            );
            ui.label(
                RichText::new(format!("  {}", text("state"))).color(if open {
                    WHEN
                } else {
                    theme::TEXT
                }),
            );
        }
        if !law.notes.is_empty() {
            ui.add_space(4.0);
            for n in law.notes.iter().rev().take(5) {
                ui.label(RichText::new(n).small().color(theme::TEXT_DIM));
            }
        }
    });
}

/// Game hours in words: "5 hours", "a day", "about 3 days".
fn hours_words(h: f64) -> String {
    let days = (h / 24.0).round();
    if h < 23.5 {
        format!("{} hours", h.ceil().max(1.0))
    } else if days <= 1.0 {
        "a day".to_string()
    } else if (h / 24.0 - days).abs() < 0.05 {
        format!("{days} days")
    } else {
        format!("about {days} days")
    }
}

fn facts(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    heading(ui, "🏷 Facts");
    let facts = world
        .get_resource::<StoryFacts>()
        .cloned()
        .unwrap_or_default();
    if facts.values.is_empty() {
        ui.label(theme::dim(
            "None set. $name in a .yarn file and facts.name in a script read and write them; \
             set one here (name = value) to start the scene with it.",
        ));
    }
    let mut set: Option<(String, Value)> = None;
    // Long names and values (a rumour's fact, a court's hour in words) are cut to half the
    // panel each, the whole shown on hover: a wider grid widened the side panel's content past
    // its edge, and scrolling to a section then cut its other side off.
    let col = ((ui.available_width() - 10.0) * 0.5).max(60.0);
    egui::Grid::new("story facts")
        .num_columns(2)
        .striped(true)
        .spacing(Vec2::new(10.0, 3.0))
        .max_col_width(col)
        .show(ui, |ui| {
            for (k, v) in &facts.values {
                ui.add(
                    egui::Label::new(RichText::new(format!("${k}")).monospace().color(FACT))
                        .truncate(),
                );
                let editing = tab.fact_edit.as_ref().is_some_and(|(name, _)| name == k);
                if editing {
                    let (_, text) = tab.fact_edit.as_mut().unwrap();
                    let r = ui.add(
                        egui::TextEdit::singleline(text)
                            .desired_width(140.0)
                            .code_editor(),
                    );
                    r.request_focus();
                    if r.lost_focus() {
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            set = Some((k.clone(), parse_value(text)));
                        }
                        tab.fact_edit = None;
                    }
                } else {
                    let shown = match v {
                        Value::String(s) => format!("\"{s}\""),
                        other => other.to_string(),
                    };
                    let r = ui.add(
                        egui::Label::new(RichText::new(&shown).monospace().color(theme::TEXT))
                            .truncate()
                            .sense(Sense::click()),
                    );
                    if r.on_hover_text(format!("{shown}\nClick to change it"))
                        .clicked()
                    {
                        tab.fact_edit = Some((k.clone(), v.to_string()));
                    }
                }
                ui.end_row();
            }
        });
    ui.horizontal(|ui| {
        let r = ui.add(
            egui::TextEdit::singleline(&mut tab.new_fact)
                .hint_text("name = value")
                .desired_width(ui.available_width() - 40.0)
                .code_editor(),
        );
        let go = ui.button("+").clicked()
            || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
        if go && let Some((k, v)) = tab.new_fact.split_once('=') {
            let k = k.trim().trim_start_matches('$').to_string();
            if !k.is_empty() {
                set = Some((k, parse_value(v)));
                tab.new_fact.clear();
            }
        }
    });
    if let Some((k, v)) = set {
        let mut m = serde_json::Map::new();
        m.insert(k, v);
        let _ = call_api(world, "story.facts", json!({ "set": m }));
    }
    let visits: Vec<(&String, &u32)> = facts
        .visits
        .iter()
        .filter(|(k, _)| !k.starts_with('@'))
        .collect();
    if !visits.is_empty() {
        egui::CollapsingHeader::new(theme::dim(format!("Nodes left ({})", visits.len())))
            .id_salt("story visits")
            .show(ui, |ui| {
                for (k, n) in visits {
                    ui.label(
                        RichText::new(format!("{k} ×{n}"))
                            .monospace()
                            .color(theme::TEXT_DIM),
                    );
                }
            });
    }
}

/// `3`, `true`, `"text"` or bare text.
fn parse_value(text: &str) -> Value {
    let t = text.trim();
    serde_json::from_str(t).unwrap_or_else(|_| json!(t))
}

/// A director's idiom's colour in the shot strip.
fn idiom_color(idiom: &str) -> Color32 {
    match idiom {
        "talk" => OPTION,
        "scene" => SPEAKER,
        "fight" => ERROR,
        "establish" => FACT,
        "leave" | "let_go" => GROUP_LINE,
        "moment" => WHEN,
        "travel" => JUMP,
        _ => COMMENT,
    }
}

/// Where a film's camera stood, as the director fitted it (scripting-research.md §43, §45): the
/// room it was kept in, how far it was moved in from where its shot wanted it, the lens it took
/// for that (wider than the film's `fov`), and how it was taken when not as asked.
fn camera_place(s: &engine_script::film::ShotLog, fov: f64) -> String {
    let mut out = camera_room(s);
    let mut add = |t: String| {
        if !out.is_empty() {
            out.push_str("; ");
        }
        out.push_str(&t);
    };
    match s.take {
        "over" => add("taken over the shoulder instead of both in the shot".into()),
        "single" => add("taken of them alone".into()),
        "turned" => add("taken from the other way round".into()),
        "high" => add("taken from above".into()),
        _ => {}
    }
    if s.fov > fov + 0.5 {
        add(format!(
            "a {:.0}° lens (the film's {fov:.0}°) keeps them the size the shot wanted",
            s.fov
        ));
    }
    if !s.fits {
        add("no place fitted: the nearest one".into());
    }
    let framed: Vec<String> = s
        .placed
        .iter()
        .take(2)
        .map(|p| format!("{} {}", p.what, frame_spot(p.got)))
        .collect();
    if !framed.is_empty() {
        add(format!("framed: {}", framed.join(", ")));
    }
    if let Some([turned, size]) = s.recut {
        add(
            if turned < engine_script::film::JUMP_TURN_DEG && size < engine_script::film::JUMP_SIZE
            {
                format!("a jump cut: only {turned:.0}° round them from the last shot")
            } else if turned >= engine_script::film::JUMP_TURN_DEG {
                format!("{turned:.0}° round them from the last shot (no jump cut)")
            } else {
                format!("{size:.1}× the size of the last shot of them (no jump cut)")
            },
        );
    }
    out
}

/// Where in the frame a point landed, in words (the frame from -1 to 1 across and up).
fn frame_spot([x, y]: [f64; 2]) -> String {
    let across = match x {
        x if x < -0.6 => "at the left edge",
        x if x < -0.2 => "on the left third",
        x if x <= 0.2 => "in the middle",
        x if x <= 0.6 => "on the right third",
        _ => "at the right edge",
    };
    let up = match y {
        y if y > 0.5 => "high",
        y if y >= 0.2 => "on the upper third",
        y if y >= -0.2 => "half way up",
        y if y >= -0.5 => "on the lower third",
        _ => "low",
    };
    format!("{across}, {up}")
}

/// The room a film's camera was kept in, and how far it was moved in.
fn camera_room(s: &engine_script::film::ShotLog) -> String {
    let moved = (s.pulled * 100.0).round();
    match (s.room.is_empty(), moved >= 5.0) {
        (false, true) => format!(
            "camera kept in {}: moved {moved}% of the way in from where the shot wanted it",
            s.room
        ),
        (false, false) => format!("camera in {}, where the shot wanted it", s.room),
        (true, true) => {
            format!("camera moved {moved}% of the way in, in front of what was in the way")
        }
        (true, false) => String::new(),
    }
}

/// What a film's idiom is called in the panel.
fn idiom_name(idiom: &str) -> &'static str {
    match idiom {
        "talk" => "talk",
        "scene" => "scene",
        "fight" => "fight",
        "establish" => "arrival",
        "leave" => "leaving",
        "let_go" => "let go",
        "moment" => "moment",
        "travel" => "walking",
        _ => "standing",
    }
}

/// A film as the panel shows it (read once a frame).
struct FilmState {
    /// The film file's name ("" an inline film).
    name: String,
    title: String,
    parts: Vec<(String, String)>,
    part: usize,
    /// The part it began at.
    began_at: usize,
    /// Those before it brought through at once (else left as the story was).
    caught_up: bool,
    playing: bool,
    ended: bool,
    failure: Option<String>,
    clock: f64,
    shot: Option<engine_script::film::ShotLog>,
    shots: Vec<engine_script::film::ShotLog>,
    cues: Vec<engine_script::film::Cue>,
    log: Vec<(f64, String)>,
    /// The director's lens (vertical degrees).
    fov: f64,
    /// It has no parts: it films whatever plays live.
    watching: bool,
}

impl FilmState {
    fn of(f: &Filming) -> Self {
        Self {
            name: f.name.clone(),
            title: if f.film.title.is_empty() {
                f.name.clone()
            } else {
                f.film.title.clone()
            },
            parts: f
                .film
                .parts
                .iter()
                .map(|p| (p.quest.clone(), p.title.clone()))
                .collect(),
            part: f.part,
            began_at: f.began_at,
            caught_up: f.caught_up,
            playing: f.playing,
            ended: f.ended,
            failure: f.failure.clone(),
            clock: f.clock,
            shot: f.shot_now(),
            shots: f.shots.clone(),
            cues: f.cues.clone(),
            log: f.log.iter().rev().take(8).rev().cloned().collect(),
            fov: f64::from(f.film.director.fov),
            watching: f.watching,
        }
    }
}

/// An outcome's colour on the sweep's grid.
fn outcome_color(o: Outcome) -> Color32 {
    match o {
        Outcome::Passed => NOW,
        Outcome::Flaky => PICKED,
        Outcome::Failed => ERROR,
        Outcome::Playing => Color32::from_rgb(0x5b, 0x8a, 0xe0),
        Outcome::Waiting => Color32::from_rgb(0x3a, 0x3d, 0x46),
    }
}

/// 🔄 Every way, live: story.sweep plays every way the planner finds through a quest live,
/// one after another, the story put back between them; a square per way, coverage of stages
/// and moves, and what went wrong.
fn sweep_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab, playing: bool) {
    let now = editor::now(world);
    let quest = tab
        .path
        .strip_prefix("quests/")
        .and_then(|p| p.strip_suffix(".quest"))
        .map(str::to_string);
    let state = world.get_resource::<Sweep>().map(|s| {
        (
            s.quests.clone(),
            s.ways.clone(),
            s.coverage.clone(),
            s.heard.len(),
            s.playing,
            s.done,
            s.clock,
            s.counts(),
            s.at,
            s.planned,
        )
    });
    if quest.is_none() && state.is_none() {
        return;
    }
    heading(ui, "🔄 Every way, live");
    let filming = world
        .get_resource::<Filming>()
        .is_some_and(|f| f.watching && f.playing);
    let mut film_it = filming;
    let mut start: Option<Value> = None;
    let mut stop = false;
    let mut watch: Option<(String, Vec<String>)> = None;
    let r = egui::Frame::new()
        .fill(Color32::from_rgb(0x16, 0x1a, 0x1e))
        .stroke(egui::Stroke::new(
            1.0,
            match &state {
                Some(s) if s.7.2 > 0 => ERROR,
                Some(s) if s.4 => NOW,
                _ => Color32::from_rgb(0x30, 0x3a, 0x40),
            },
        ))
        .corner_radius(4.0)
        .inner_margin(6.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                if let Some(q) = &quest {
                    let b = ui
                        .add_enabled(
                            playing,
                            egui::Button::new(RichText::new(format!("▶ Every way of {q}")).small()),
                        )
                        .on_hover_text(
                            "Play every way the planner finds through this quest live, one after \
                             another, the story put back between them",
                        )
                        .on_disabled_hover_text("Press ▶ Play first: the ways play in the game");
                    if b.clicked() {
                        start = Some(json!({"quest": q}));
                    }
                }
                let b = ui
                    .add_enabled(
                        playing,
                        egui::Button::new(RichText::new("▶ Every quest").small()),
                    )
                    .on_hover_text("Every way of every quest, live (the nightly sweep)")
                    .on_disabled_hover_text("Press ▶ Play first: the ways play in the game");
                if b.clicked() {
                    start = Some(json!({"all": true}));
                }
                ui.separator();
                for x in [4.0, 8.0, 20.0] {
                    let on = (tab.sweep_speed - x).abs() < 0.01;
                    if ui
                        .selectable_label(on, RichText::new(format!("{x}×")).small())
                        .on_hover_text("How fast each way is played (walking, reading, picking)")
                        .clicked()
                    {
                        tab.sweep_speed = x;
                    }
                }
                ui.checkbox(&mut tab.sweep_cover, RichText::new("✂ Fewest ways").small())
                    .on_hover_text(
                        "Only the fewest ways that between them make every move (quick, for \
                         every change); the others wait for a sweep of every way",
                    );
                ui.checkbox(&mut film_it, RichText::new("🎥 Film the ways").small())
                    .on_hover_text(
                        "The film's director films whatever is played live: two-shots, over \
                         the shoulder, fights, arrivals (🎥 Watch in 🎬 Films looks through it)",
                    );
            });
            let Some((quests, ways, coverage, heard, going, done, clock, counts, at, planned)) =
                &state
            else {
                ui.label(theme::dim(
                    "Plays each way through the quest the way a player would, as the planner \
                     found it: a way passes when it ends live as planned. A way that fails is \
                     played again; passing then, it is flaky.",
                ));
                return;
            };
            let (passed, flaky, failed, left) = *counts;
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let (head, color) = if *going {
                    (format!("🔄 {}", quests.join(", ")), NOW)
                } else if *done && failed == 0 {
                    (format!("✔ {}", quests.join(", ")), NOW)
                } else if *done {
                    (format!("✖ {}", quests.join(", ")), ERROR)
                } else {
                    (format!("■ {}", quests.join(", ")), theme::TEXT_DIM)
                };
                ui.label(RichText::new(head).small().strong().color(color));
                ui.label(
                    RichText::new(format!(
                        "way {} of {}{} · {:.0} s",
                        (*at + 1).min(ways.len()),
                        ways.len(),
                        if *planned > ways.len() {
                            format!(" (the fewest of {planned} that make every move)")
                        } else {
                            String::new()
                        },
                        clock
                    ))
                    .small()
                    .color(theme::TEXT_DIM),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if *going && ui.small_button("■ Stop").clicked() {
                        stop = true;
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                for (n, label, o) in [
                    (passed, "passed", Outcome::Passed),
                    (flaky, "flaky", Outcome::Flaky),
                    (failed, "failed", Outcome::Failed),
                    (left, "to play", Outcome::Waiting),
                ] {
                    ui.label(
                        RichText::new(format!("■ {n} {label}"))
                            .small()
                            .strong()
                            .color(if o == Outcome::Waiting {
                                theme::TEXT_DIM
                            } else {
                                outcome_color(o)
                            }),
                    );
                }
                ui.label(
                    RichText::new(format!("💬 {heard} lines heard"))
                        .small()
                        .color(theme::TEXT_DIM),
                );
            });
            // A square per way, by quest; hover for the way, click to look at it.
            let mut hovered = None;
            let side = 14.0;
            let per_row = ((ui.available_width() + 3.0) / (side + 3.0))
                .floor()
                .max(1.0) as usize;
            let mut groups: Vec<(&str, Vec<usize>)> = Vec::new();
            for (i, w) in ways.iter().enumerate() {
                match groups.last_mut() {
                    Some((q, l)) if *q == w.quest => l.push(i),
                    _ => groups.push((&w.quest, vec![i])),
                }
            }
            for (q, list) in &groups {
                if groups.len() > 1 {
                    ui.label(RichText::new(*q).small().color(theme::TEXT_DIM));
                }
                let rows = list.len().div_ceil(per_row);
                let (rect, resp) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), rows as f32 * (side + 3.0)),
                    egui::Sense::click(),
                );
                let painter = ui.painter_at(rect);
                for (k, i) in list.iter().enumerate() {
                    let w = &ways[*i];
                    let x = rect.left() + (k % per_row) as f32 * (side + 3.0);
                    let y = rect.top() + (k / per_row) as f32 * (side + 3.0);
                    let r = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(side, side));
                    painter.rect_filled(r, 2.0, outcome_color(w.outcome));
                    if tab.sweep_pick == Some(*i) {
                        painter.rect_stroke(
                            r.expand(1.5),
                            2.0,
                            egui::Stroke::new(1.5, theme::TEXT),
                            egui::StrokeKind::Outside,
                        );
                    }
                    if let Some(p) = resp.hover_pos()
                        && r.contains(p)
                    {
                        hovered = Some(*i);
                        if resp.clicked() {
                            tab.sweep_pick = Some(*i);
                        }
                    }
                }
            }
            if let Some(i) = hovered {
                let w = &ways[i];
                egui::Tooltip::always_open(
                    ui.ctx().clone(),
                    ui.layer_id(),
                    egui::Id::new("sweep way tip"),
                    egui::PopupAnchor::Pointer,
                )
                .show(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} {} way {} · {:?} · {:.0} s",
                            w.outcome.mark(),
                            w.quest,
                            w.n,
                            w.outcome,
                            w.secs
                        ))
                        .strong(),
                    );
                    for m in &w.moves {
                        ui.label(RichText::new(m).small());
                    }
                });
            }
            // Coverage: the stages and moves the planner knows, played live.
            for (q, c) in coverage {
                let bar = |ui: &mut egui::Ui, label: &str, have: usize, of: usize| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{label} {have}/{of}"))
                                .small()
                                .color(theme::TEXT_DIM),
                        );
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width().min(220.0), 6.0),
                            egui::Sense::hover(),
                        );
                        let p = ui.painter_at(rect);
                        p.rect_filled(rect, 2.0, Color32::from_rgb(0x2a, 0x2d, 0x34));
                        let f = if of == 0 {
                            0.0
                        } else {
                            have as f32 / of as f32
                        };
                        let mut full = rect;
                        full.set_width(rect.width() * f.clamp(0.0, 1.0));
                        p.rect_filled(full, 2.0, if have >= of { NOW } else { PICKED });
                    });
                };
                ui.label(RichText::new(format!("{q}, played live")).small().strong());
                bar(ui, "stages", c.stages_live.len(), c.stages.len());
                bar(ui, "moves", c.moves_live.len(), c.moves.len());
            }
            // The way picked, else the first that failed.
            let pick = tab.sweep_pick.or_else(|| {
                ways.iter()
                    .position(|w| matches!(w.outcome, Outcome::Failed | Outcome::Flaky))
            });
            if let Some(w) = pick.and_then(|i| ways.get(i)) {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} {} way {}: {}",
                            w.outcome.mark(),
                            w.quest,
                            w.n,
                            match w.outcome {
                                Outcome::Passed => format!(
                                    "ended {} live, as planned",
                                    w.ended.as_deref().unwrap_or(&w.end)
                                ),
                                Outcome::Flaky => "failed once, then passed".into(),
                                Outcome::Failed => "failed twice".into(),
                                Outcome::Playing => "playing now".into(),
                                Outcome::Waiting => "not played yet".into(),
                            }
                        ))
                        .small()
                        .strong()
                        .color(outcome_color(w.outcome)),
                    );
                    if !*going
                        && ui
                            .small_button("▶ Watch it")
                            .on_hover_text("Play this way live again, to watch it")
                            .clicked()
                    {
                        watch = Some((w.quest.clone(), w.moves.clone()));
                    }
                });
                if let Some((kind, why)) = &w.failure {
                    ui.label(
                        RichText::new(format!("✖ {kind}: {why}"))
                            .small()
                            .color(ERROR),
                    );
                }
                for (k, m) in w.moves.iter().enumerate() {
                    let (mark, color) =
                        if k < w.made || matches!(w.outcome, Outcome::Passed | Outcome::Flaky) {
                            ("✔", NOW)
                        } else if k == w.made && w.outcome == Outcome::Failed {
                            ("✖", ERROR)
                        } else {
                            ("○", theme::TEXT_DIM)
                        };
                    ui.label(RichText::new(format!("{mark} {m}")).small().color(color));
                }
                for l in &w.log {
                    ui.label(RichText::new(l).monospace().small().color(COMMENT));
                }
            }
        });
    tab.drawn_at.insert("sweep panel".into(), r.response.rect);
    if tab.scroll_to.as_deref() == Some("sweep panel") {
        r.response.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    if let Some(mut a) = start {
        a["speed"] = json!(tab.sweep_speed);
        a["cover"] = json!(tab.sweep_cover);
        tab.sweep_pick = None;
        match call_api(world, "story.sweep", a) {
            Ok(r) => {
                tab.toast = Some((
                    if r["planned"] == r["ways"] {
                        format!("🔄 Playing {} ways live", r["ways"])
                    } else {
                        format!(
                            "🔄 Playing {} of {} ways live (they make every move)",
                            r["ways"], r["planned"]
                        )
                    },
                    now + 4.0,
                    false,
                ))
            }
            Err(e) => tab.toast = Some((e, now + 6.0, true)),
        }
    }
    if stop {
        let _ = call_api(world, "story.sweep", json!({"stop": true}));
    }
    if film_it != filming {
        let _ = call_api(
            world,
            "story.film",
            if film_it {
                json!({"watch": true})
            } else {
                json!({"stop": true})
            },
        );
    }
    if let Some((q, moves)) = watch
        && let Err(e) = call_api(
            world,
            "story.live",
            json!({"quest": q, "moves": moves, "speed": 1, "restart": true}),
        )
    {
        tab.toast = Some((e, now + 6.0, true));
    }
}

/// 🎬 Films: the film files (`films/*.film`), each ▶ played and filmed (story.film, research
/// §37): its quests live one after the other as they chain, the shot being taken and why, the
/// shot list as a strip coloured by idiom (hover for each shot), its cues and log. 🎥 Watch
/// keeps the scene view on the film's camera while it plays.
/// 🐞 Bug reports (story.report): file one with a note (where the player is, who is near, the
/// clock, quests, conversations, a live run's log, a screenshot, the game's save and the
/// story's), or have a live run that fails file one; the reports filed, newest first: open one
/// (where it was, who was near, the run's last steps), load it (the game as it was), and play its
/// failed move again three times to see how often it fails.
fn reports_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab, playing: bool) {
    let now = editor::now(world);
    if now >= tab.reports.1 {
        let list = call_api(world, "story.report", json!({"list": true}))
            .ok()
            .and_then(|r| r["reports"].as_array().cloned())
            .unwrap_or_default();
        tab.reports = (list, now + 1.0);
    }
    let status = call_api(world, "story.report", json!({})).unwrap_or_default();
    heading(ui, "🐞 Bug reports");
    let mut ask: Option<Value> = None;
    let replaying = status["replay"].is_object();
    let finished = status["finished"].clone();
    let panel = egui::Frame::new()
        .fill(Color32::from_rgb(0x1e, 0x18, 0x18))
        .stroke(egui::Stroke::new(
            1.0,
            if replaying {
                NOW
            } else {
                Color32::from_rgb(0x46, 0x34, 0x34)
            },
        ))
        .corner_radius(4.0)
        .inner_margin(6.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 120.0).max(80.0);
                ui.add(
                    egui::TextEdit::singleline(&mut tab.report_note)
                        .hint_text("What went wrong?")
                        .desired_width(w),
                );
                let b = ui
                    .add_enabled(
                        playing,
                        egui::Button::new(RichText::new("🐞 File a report").small()),
                    )
                    .on_hover_text(
                        "Where you stand and look, who is near, the clock, the quests, the \
                         conversations, the last events and errors, a live run's log, a \
                         screenshot, the game's save and the story's",
                    )
                    .on_disabled_hover_text("Press ▶ Play first: a report is of the game");
                if b.clicked() {
                    let note = if tab.report_note.trim().is_empty() {
                        "A bug".to_string()
                    } else {
                        tab.report_note.trim().to_string()
                    };
                    ask = Some(json!({"note": note}));
                    tab.report_note.clear();
                    tab.reports.1 = 0.0;
                }
            });
            let mut auto = status["auto"] == json!(true);
            if ui
                .checkbox(
                    &mut auto,
                    RichText::new("File one when a live run fails").small(),
                )
                .on_hover_text(
                    "A sweep's failing way or a film's stuck part files its own report (each \
                     failure once; again: seen again)",
                )
                .changed()
            {
                ask = Some(json!({"auto": auto}));
            }
            ui.label(theme::dim(format!(
                "Into {}/<when>-<what>/",
                status["dir"].as_str().unwrap_or("reports")
            )));
            if let Some(r) = status["replay"].as_object() {
                let n = r.get("tries").and_then(Value::as_array).map_or(0, Vec::len);
                ui.label(
                    RichText::new(format!(
                        "🔁 {}: try {} of {}, the move \"{}\"",
                        r.get("id").and_then(Value::as_str).unwrap_or(""),
                        n + 1,
                        r.get("times").and_then(Value::as_u64).unwrap_or(0),
                        r.get("move").and_then(Value::as_str).unwrap_or("")
                    ))
                    .small()
                    .color(NOW),
                );
            } else if finished.is_object() {
                let (k, of) = (
                    finished["reproduced"].as_u64().unwrap_or(0),
                    finished["of"].as_u64().unwrap_or(0),
                );
                ui.label(
                    RichText::new(format!(
                        "🔁 {}: failed again the same way {k} of {of} times",
                        finished["id"].as_str().unwrap_or("")
                    ))
                    .small()
                    .strong()
                    .color(if k > 0 { ERROR } else { ODDS_GOOD }),
                )
                .on_hover_text(if k == of {
                    "It fails every time: a bug to fix, not chance"
                } else if k > 0 {
                    "It fails some of the time: something in the world decides it"
                } else {
                    "It didn't fail again from the move's start"
                });
            }
            if tab.reports.0.is_empty() {
                ui.label(theme::dim("No reports yet."));
            }
            let open_id = tab.report_open.as_ref().map(|o| o.0.clone());
            let shown: Vec<Value> = tab.reports.0.iter().take(8).cloned().collect();
            for r in &shown {
                let id = r["id"].as_str().unwrap_or("").to_string();
                let failed = r["failure"].is_object();
                let open = open_id.as_deref() == Some(id.as_str());
                egui::Frame::new()
                    .fill(Color32::from_rgb(0x26, 0x1e, 0x1e))
                    .stroke(egui::Stroke::new(
                        1.0,
                        if open {
                            PICKED
                        } else if failed {
                            CARD_FAIL
                        } else {
                            Color32::from_rgb(0x3a, 0x30, 0x30)
                        },
                    ))
                    .corner_radius(3.0)
                    .inner_margin(4.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let title = ui.add(
                            egui::Label::new(
                                RichText::new(r["note"].as_str().unwrap_or("A bug"))
                                    .small()
                                    .strong()
                                    .color(if failed { ERROR } else { theme::TEXT }),
                            )
                            .sense(egui::Sense::click()),
                        );
                        if title
                            .on_hover_text("Open: where it was, who was near, the last steps")
                            .clicked()
                        {
                            tab.report_open = if open {
                                None
                            } else {
                                call_api(world, "story.report", json!({"read": id}))
                                    .ok()
                                    .map(|j| (id.clone(), j))
                            };
                        }
                        let mut bits = vec![id.clone()];
                        if let Some(p) = r["where"].as_array().filter(|p| !p.is_empty()) {
                            bits.push(format!(
                                "in {}",
                                p.iter()
                                    .filter_map(Value::as_str)
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            ));
                        }
                        if let Some(n) = r["seen"].as_u64().filter(|n| *n > 1) {
                            bits.push(format!("seen {n}×"));
                        }
                        if r["game_save"].is_string() {
                            bits.push("💾 the game's save".into());
                        }
                        if r["screenshot"].is_string() {
                            bits.push("📷".into());
                        }
                        ui.label(theme::dim(bits.join(" · ")));
                        ui.horizontal_wrapped(|ui| {
                            let b = ui
                                .add_enabled(
                                    playing,
                                    egui::Button::new(RichText::new("⏮ Load").small()),
                                )
                                .on_hover_text(
                                    "Put the game back as it was: its save (else the story's), \
                                     you where you stood",
                                )
                                .on_disabled_hover_text("Press ▶ Play first");
                            if b.clicked() {
                                ask = Some(json!({"load": id}));
                            }
                            if r["quest"].is_string() {
                                let b = ui
                                    .add_enabled(
                                        playing && !replaying,
                                        egui::Button::new(RichText::new("🔁 Again ×3").small()),
                                    )
                                    .on_hover_text(format!(
                                        "Play the move \"{}\" of {} again three times from the \
                                         story as it was when it began: how often it fails",
                                        r["move"].as_str().unwrap_or(""),
                                        r["quest"].as_str().unwrap_or("")
                                    ))
                                    .on_disabled_hover_text("Press ▶ Play first");
                                if b.clicked() {
                                    ask = Some(json!({"replay": id, "times": 3}));
                                }
                            }
                        });
                        if open && let Some((_, rep)) = &tab.report_open {
                            report_details(ui, rep);
                        }
                    });
            }
        });
    if tab.scroll_to.as_deref() == Some("reports panel") {
        panel.response.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    if let Some(a) = ask {
        let _ = call_api(world, "story.report", a);
        tab.reports.1 = 0.0;
    }
}

/// An opened report: where the player stood and looked, who was near, the clock, the live
/// run's failure and last steps, the last events.
/// 🔌 Mods: each plugin in the load order with a story folder, what it adds and changes (node,
/// field, stage, place, line), what two mods both change (the last loaded wins), changes
/// identical to what they replace and ones putting back the game's own; switched on and off
/// here (its line in `plugins/load_order.txt` commented out, as the records' Mods window does).
fn mods_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    let now = editor::now(world);
    if now >= tab.mods.1 {
        let r = call_api(world, "story.mods", json!({})).unwrap_or_default();
        tab.mods = (r, now + 1.0);
    }
    let st = tab.mods.0.clone();
    heading(ui, "🔌 Mods");
    let order = st["load_order"].as_array().cloned().unwrap_or_default();
    let mods = st["mods"].as_array().cloned().unwrap_or_default();
    let conflicts = st["conflicts"].as_array().cloned().unwrap_or_default();
    let mut toggle: Option<String> = None;
    let mut open_file: Option<String> = None;
    let panel = egui::Frame::new()
        .fill(Color32::from_rgb(0x1b, 0x19, 0x22))
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x3c, 0x34, 0x4c)))
        .corner_radius(4.0)
        .inner_margin(6.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let sub = st["sub"].as_str().unwrap_or("");
            let at = if sub.is_empty() {
                "plugins/<name>/".to_string()
            } else {
                format!("plugins/<name>/{sub}/")
            };
            if order.is_empty() {
                ui.label(
                    RichText::new(format!(
                        "No mods. A mod is a plugin in plugins/load_order.txt with its story in \
                         {at}: its files are laid over the game's in load order, the last \
                         loaded winning."
                    ))
                    .small()
                    .color(theme::TEXT_DIM),
                );
                return;
            }
            ui.label(
                RichText::new(format!(
                    "In load order, the last loaded wins · a mod's story is {at} · dialogue \
                     merges by node, quests by field and stage, places by id, translations by \
                     line"
                ))
                .small()
                .color(theme::TEXT_DIM),
            );
            ui.add_space(2.0);
            for (i, e) in order.iter().enumerate() {
                let name = e["name"].as_str().unwrap_or("").to_string();
                let on = e["on"].as_bool().unwrap_or(false);
                let story = e["story"].as_bool().unwrap_or(false);
                let does = mods.iter().find(|m| m["name"] == json!(name));
                let changes = does
                    .and_then(|m| m["changes"].as_array().cloned())
                    .unwrap_or_default();
                let count = |k: &str| changes.iter().filter(|c| c["kind"] == json!(k)).count();
                let adds = does.and_then(|m| m["adds"].as_array().cloned()).unwrap_or_default();
                let errs = does.and_then(|m| m["errors"].as_array().cloned()).unwrap_or_default();
                let r = ui.horizontal(|ui| {
                    let b = ui
                        .add(egui::Button::new(
                            RichText::new(if on { "✔" } else { "○" })
                                .small()
                                .color(if on { NOW } else { theme::TEXT_DIM }),
                        ))
                        .on_hover_text(if on {
                            "On: switch it off (its line in load_order.txt is commented out)"
                        } else {
                            "Off: switch it on"
                        });
                    if b.clicked() {
                        toggle = Some(name.clone());
                    }
                    let open = tab.mod_open.as_deref() == Some(name.as_str());
                    let l = ui.add(
                        egui::Label::new(
                            RichText::new(format!("{} {}. {name}", if open { "⏷" } else { "⏵" }, i + 1))
                                .strong()
                                .color(if on { theme::TEXT } else { theme::TEXT_DIM }),
                        )
                        .sense(Sense::click()),
                    );
                    if l.clicked() {
                        tab.mod_open = if open { None } else { Some(name.clone()) };
                    }
                    if !story {
                        chip(ui, "no story", theme::TEXT_DIM);
                    } else if !on {
                        chip(ui, "off", theme::TEXT_DIM);
                    } else {
                        let n_add = adds.len() + count("adds");
                        if n_add > 0 {
                            chip_tip(ui, &format!("+{n_add}"), MOD_ADD, "files and nodes, stages, places or lines it adds");
                        }
                        let n = count("changes") + count("deletes");
                        if n > 0 {
                            chip_tip(ui, &format!("✏ {n}"), MOD, "things it changes or takes out");
                        }
                        if count("same") > 0 {
                            chip_tip(ui, &format!("= {}", count("same")), MOD_SAME, "changes identical to what they replace: harmless here, but they undo an earlier mod's fix (clean them out)");
                        }
                        if count("reverts") > 0 {
                            chip_tip(ui, &format!("↩ {}", count("reverts")), MOD_BACK, "changes that put back the game's own after an earlier mod changed it");
                        }
                        if !errs.is_empty() {
                            chip_tip(ui, &format!("⚠ {}", errs.len()), theme::WARN, "files it has that can't be read: skipped");
                        }
                    }
                });
                tab.drawn_at.insert(format!("mod {name}"), r.response.rect);
                if tab.mod_open.as_deref() == Some(name.as_str()) && on && story {
                    egui::Frame::new()
                        .inner_margin(egui::Margin { left: 22, right: 0, top: 0, bottom: 4 })
                        .show(ui, |ui| {
                            for f in &adds {
                                let f = f.as_str().unwrap_or("");
                                let b = ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("+ {f}")).small().color(MOD_ADD),
                                    )
                                    .sense(Sense::click()),
                                );
                                if b.clicked() {
                                    open_file = Some(f.to_string());
                                }
                            }
                            let mut last = "";
                            for c in &changes {
                                let file = c["file"].as_str().unwrap_or("");
                                if file != last {
                                    last = file;
                                    let b = ui.add(
                                        egui::Label::new(
                                            RichText::new(file).small().color(theme::TEXT),
                                        )
                                        .sense(Sense::click()),
                                    );
                                    if b.clicked() {
                                        open_file = Some(file.to_string());
                                    }
                                }
                                let kind = c["kind"].as_str().unwrap_or("");
                                let (sign, color) = mod_kind(kind);
                                let what = match kind {
                                    "same" => "the same as what it replaces",
                                    "reverts" => "puts back the game's own",
                                    "adds" => "adds",
                                    "deletes" => "takes out",
                                    _ => "changes",
                                };
                                ui.label(
                                    RichText::new(format!(
                                        "   {sign} {}  ·  {what}",
                                        short(c["key"].as_str().unwrap_or(""), 44)
                                    ))
                                    .small()
                                    .color(color),
                                );
                            }
                            for e in &errs {
                                ui.label(
                                    RichText::new(format!("⚠ {}", e.as_str().unwrap_or("")))
                                        .small()
                                        .color(theme::WARN),
                                );
                            }
                        });
                }
            }
            if !conflicts.is_empty() {
                ui.add_space(4.0);
                let r = ui.label(
                    RichText::new("⚔ Both change it: the last loaded wins")
                        .small()
                        .strong()
                        .color(MOD_SAME),
                );
                tab.drawn_at.insert("mod conflicts".into(), r.rect);
                for c in &conflicts {
                    let lost: Vec<&str> = c["overridden"]
                        .as_array()
                        .map(|a| a.iter().filter_map(Value::as_str).collect())
                        .unwrap_or_default();
                    let b = ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "{} · {}: {} wins over {}",
                                c["file"].as_str().unwrap_or(""),
                                short(c["key"].as_str().unwrap_or(""), 44),
                                c["winner"].as_str().unwrap_or(""),
                                lost.join(", ")
                            ))
                            .small()
                            .color(theme::TEXT),
                        )
                        .sense(Sense::click()),
                    );
                    if b.clicked() {
                        open_file = c["file"].as_str().map(str::to_string);
                    }
                }
            }
            for e in st["order_errors"].as_array().into_iter().flatten() {
                ui.label(
                    RichText::new(format!("⚠ {}", e.as_str().unwrap_or("")))
                        .small()
                        .color(theme::WARN),
                );
            }
        });
    if tab.scroll_to.as_deref() == Some("mods panel") {
        panel.response.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    if let Some(name) = toggle {
        let plugins = std::path::PathBuf::from(st["plugins"].as_str().unwrap_or(""));
        match switch_mod(&plugins, &name) {
            Ok(()) => {
                let r = call_api(world, "story.mods", json!({})).unwrap_or_default();
                tab.mods = (r, now + 1.0);
                tab.next_poll = 0.0;
                tab.lines = None;
                tab.loose = None;
            }
            Err(e) => tab.toast = Some((format!("Can't switch {name}: {e}"), now + 5.0, true)),
        }
    }
    if let Some(f) = open_file
        && (f.ends_with(".yarn") || f.ends_with(".quest"))
    {
        tab.path = f;
        tab.doc = None;
        tab.next_poll = 0.0;
        tab.selected = None;
        tab.fit = true;
        tab.view = StoryView::Map;
    }
}

/// Switches plugin `name` on or off in `plugins/load_order.txt` (its line commented out, so it
/// keeps its place).
pub fn switch_mod(plugins: &std::path::Path, name: &str) -> Result<(), String> {
    use crate::mods::{OrderLine, read_order, write_order};
    let path = plugins.join("load_order.txt");
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut lines = read_order(&text);
    let file = format!("{name}.json");
    let mut found = false;
    for l in &mut lines {
        if let OrderLine::Plugin { name: n, on } = l
            && *n == file
        {
            *on = !*on;
            found = true;
        }
    }
    if !found {
        return Err(format!("{file} isn't in the load order"));
    }
    std::fs::write(&path, write_order(&lines)).map_err(|e| e.to_string())
}

fn report_details(ui: &mut egui::Ui, rep: &Value) {
    let w = &rep["where"];
    let xyz = |v: &Value| -> String {
        v.as_array()
            .map(|a| {
                a.iter()
                    .map(|x| format!("{:.1}", x.as_f64().unwrap_or(0.0)))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_else(|| "?".into())
    };
    ui.add_space(2.0);
    ui.label(
        RichText::new(format!(
            "📍 feet ({}){}",
            xyz(&w["feet"]),
            rep["clock"]["hour"]
                .as_f64()
                .map(|h| format!(
                    " · {:02}:{:02} day {}",
                    h.floor() as u32,
                    ((h - h.floor()) * 60.0) as u32,
                    rep["clock"]["day"]
                ))
                .unwrap_or_default()
        ))
        .small()
        .color(theme::TEXT),
    );
    if w["camera"].is_object() {
        ui.label(theme::dim(format!(
            "🎥 camera ({}) looking ({})",
            xyz(&w["camera"]["at"]),
            xyz(&w["camera"]["looking"])
        )));
    }
    if let Some(people) = rep["people"].as_array().filter(|p| !p.is_empty()) {
        let list: Vec<String> = people
            .iter()
            .take(6)
            .map(|p| {
                format!(
                    "{} {:.1} m (y {:.1})",
                    p["name"].as_str().unwrap_or("?"),
                    p["m"].as_f64().unwrap_or(0.0),
                    p["feet"][1].as_f64().unwrap_or(0.0)
                )
            })
            .collect();
        ui.label(theme::dim(format!("👥 {}", list.join(" · "))));
    }
    let live = &rep["live"];
    if live.is_object() {
        if let Some(why) = live["failure"]["why"].as_str() {
            ui.label(
                RichText::new(format!(
                    "✖ {} on \"{}\": {why}",
                    live["failure"]["kind"].as_str().unwrap_or(""),
                    live["failed_move"].as_str().unwrap_or("")
                ))
                .small()
                .color(ERROR),
            );
        }
        if let Some(log) = live["log"].as_array() {
            let n = log.len().saturating_sub(6);
            for l in &log[n..] {
                ui.label(
                    RichText::new(format!(
                        "{:>6.1}  {}: {}",
                        l["t"].as_f64().unwrap_or(0.0),
                        l["kind"].as_str().unwrap_or(""),
                        l["text"].as_str().unwrap_or("")
                    ))
                    .small()
                    .monospace()
                    .color(COMMENT),
                );
            }
        }
    }
    if let Some(ev) = rep["events"].as_array().filter(|e| !e.is_empty()) {
        let n = ev.len().saturating_sub(3);
        for e in &ev[n..] {
            ui.label(theme::dim(format!("· {}", e.as_str().unwrap_or(""))));
        }
    }
}

fn film_panel(
    ui: &mut egui::Ui,
    world: &mut World,
    editor: &mut Editor,
    tab: &mut StoryTab,
    playing: bool,
) {
    let now = editor::now(world);
    if now >= tab.films.1 {
        let root = engine_script::scripts_root(world);
        tab.films = (engine_script::film::list(&root), now + 2.0);
    }
    let state = world
        .get_resource::<Filming>()
        .filter(|f| !f.film.parts.is_empty() || f.watching)
        .map(FilmState::of);
    let watching = world.get_resource::<Filming>().is_some_and(|f| f.watching);
    if tab.films.0.is_empty() && state.is_none() && !watching {
        return;
    }
    heading(ui, "🎬 Films");
    let mut start: Option<(String, usize)> = None;
    let mut stop = false;
    let r = egui::Frame::new()
        .fill(Color32::from_rgb(0x1a, 0x18, 0x22))
        .stroke(egui::Stroke::new(
            1.0,
            match &state {
                Some(v) if v.failure.is_some() => ERROR,
                Some(v) if v.playing => NOW,
                _ => Color32::from_rgb(0x3a, 0x34, 0x4a),
            },
        ))
        .corner_radius(4.0)
        .inner_margin(6.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                for name in &tab.films.0 {
                    let b = ui
                        .add_enabled(
                            playing,
                            egui::Button::new(RichText::new(format!("▶ {name}")).small()),
                        )
                        .on_hover_text(
                            "Play the film's quests live one after the other, filmed by the \
                             director",
                        )
                        .on_disabled_hover_text("Press ▶ Play first: a film plays in the game");
                    if b.clicked() {
                        start = Some((name.clone(), 0));
                    }
                }
                ui.separator();
                for x in [1.0, 2.0, 4.0] {
                    let on = (tab.film_speed - x).abs() < 0.01;
                    if ui
                        .selectable_label(on, RichText::new(format!("{x}×")).small())
                        .on_hover_text("How fast the film plays (walking, reading)")
                        .clicked()
                    {
                        tab.film_speed = x;
                    }
                }
                ui.checkbox(&mut tab.film_watch, RichText::new("🎥 Watch").small())
                    .on_hover_text("The scene view looks through the film's camera while it plays");
                ui.checkbox(&mut tab.film_thirds, RichText::new("# Thirds").small())
                    .on_hover_text(
                        "Over the watched film: the frame in thirds and a ring on everyone's \
                         eyes, to see where the director put them",
                    );
            });
            let Some(v) = &state else {
                ui.label(theme::dim(
                    "A film plays quests live, one after the other, and a director picks the \
                     shots: two-shots and over the shoulder from one side of the line, fights, \
                     arrivals, people let go unseen, walking.",
                ));
                return;
            };
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let (head, color) = match (&v.failure, v.ended, v.playing) {
                    (Some(_), _, _) => (format!("✖ {}", v.title), ERROR),
                    (_, true, _) => (format!("🏁 {}", v.title), NOW),
                    (_, _, true) => (format!("🎬 {}", v.title), NOW),
                    _ => (format!("■ {}", v.title), theme::TEXT_DIM),
                };
                ui.label(RichText::new(head).small().strong().color(color));
                let at = if v.watching {
                    "what plays live".to_string()
                } else {
                    format!(
                        "part {} of {}",
                        (v.part + 1).min(v.parts.len()),
                        v.parts.len()
                    )
                };
                ui.label(
                    RichText::new(format!("{at} · {} shots · {:.0} s", v.shots.len(), v.clock))
                        .small()
                        .color(theme::TEXT_DIM),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if v.playing && ui.small_button("■ Stop").clicked() {
                        stop = true;
                    }
                });
            });
            for (i, (quest, title)) in v.parts.iter().enumerate() {
                let (mark, color) = if i < v.began_at && v.caught_up {
                    ("⏩", theme::TEXT_DIM)
                } else if i < v.began_at {
                    ("–", theme::TEXT_DIM)
                } else if i < v.part || v.ended {
                    ("✔", NOW)
                } else if i == v.part && v.playing {
                    ("▶", PICKED)
                } else if i == v.part && v.failure.is_some() {
                    ("✖", ERROR)
                } else {
                    ("○", theme::TEXT_DIM)
                };
                let name = if title.is_empty() { quest } else { title };
                ui.horizontal(|ui| {
                    let l = ui.label(
                        RichText::new(format!("{mark} {name}  ({quest})"))
                            .small()
                            .color(color),
                    );
                    if i < v.began_at && v.caught_up {
                        l.on_hover_text(
                            "Brought through at once before filming began, its film way \
                             played as the planner plays it (what came of it kept)",
                        );
                    } else if i < v.began_at {
                        l.on_hover_text("Not filmed, and left as the story had it");
                    }
                    if i > 0 && !v.name.is_empty() {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let b = ui
                                .add_enabled(
                                    playing,
                                    egui::Button::new(RichText::new("⏩ from here").small())
                                        .small(),
                                )
                                .on_hover_text(
                                    "Film from this part: the parts before it are brought \
                                     through their ways at once first, so it plays as they \
                                     leave the story",
                                )
                                .on_disabled_hover_text(
                                    "Press ▶ Play first: a film plays in the game",
                                );
                            if b.clicked() {
                                start = Some((v.name.clone(), i));
                            }
                        });
                    }
                });
            }
            if let Some(s) = &v.shot {
                ui.label(
                    RichText::new(format!(
                        "🎥 {} on {}: {}",
                        idiom_name(s.idiom),
                        if s.who == "@player" {
                            "the player"
                        } else {
                            s.who.as_str()
                        },
                        s.why
                    ))
                    .small()
                    .strong()
                    .color(idiom_color(s.idiom)),
                );
                let place = camera_place(s, v.fov);
                if !place.is_empty() {
                    ui.label(RichText::new(place).small().color(theme::TEXT_DIM));
                }
            }
            // The shot list as a strip: each shot as long as it was held, coloured by idiom;
            // ticks over it where a part began.
            let width = ui.available_width();
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 26.0), egui::Sense::hover());
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 2.0, Color32::from_rgb(0x12, 0x12, 0x16));
            let total = v.clock.max(1.0);
            let x_of = |t: f64| rect.left() + (t / total).clamp(0.0, 1.0) as f32 * rect.width();
            let strip = egui::Rect::from_min_max(
                egui::pos2(rect.left(), rect.top() + 6.0),
                rect.right_bottom(),
            );
            let hover = ui.ctx().pointer_hover_pos().filter(|p| strip.contains(*p));
            let mut hovered = None;
            for (i, s) in v.shots.iter().enumerate() {
                let end = v.shots.get(i + 1).map_or(v.clock, |n| n.t);
                let r = egui::Rect::from_min_max(
                    egui::pos2(x_of(s.t), strip.top()),
                    egui::pos2(x_of(end).max(x_of(s.t) + 1.0), strip.bottom()),
                );
                painter.rect_filled(r.shrink2(egui::vec2(0.5, 0.0)), 1.0, idiom_color(s.idiom));
                if hover.is_some_and(|p| p.x >= r.left() && p.x < r.right()) {
                    hovered = Some(s.clone());
                }
            }
            for c in v
                .cues
                .iter()
                .filter(|c| c.kind == "part" || c.kind == "moment")
            {
                let x = x_of(c.t);
                painter.line_segment(
                    [egui::pos2(x, rect.top()), egui::pos2(x, strip.top() + 4.0)],
                    egui::Stroke::new(2.0, if c.kind == "part" { theme::TEXT } else { WHEN }),
                );
            }
            if let Some(s) = hovered {
                egui::Tooltip::always_open(
                    ui.ctx().clone(),
                    ui.layer_id(),
                    egui::Id::new("film shot tip"),
                    egui::PopupAnchor::Pointer,
                )
                .show(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{:.1} s: {} on {}{}",
                            s.t,
                            idiom_name(s.idiom),
                            s.who,
                            if s.run != 0 {
                                format!(" (conversation {}, side {:+})", s.run, s.side)
                            } else {
                                String::new()
                            }
                        ))
                        .strong(),
                    );
                    ui.label(&s.why);
                    let place = camera_place(&s, v.fov);
                    if !place.is_empty() {
                        ui.label(RichText::new(place).small().color(theme::TEXT_DIM));
                    }
                });
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for i in [
                    "talk",
                    "scene",
                    "fight",
                    "establish",
                    "leave",
                    "moment",
                    "travel",
                    "still",
                ] {
                    let n = v
                        .shots
                        .iter()
                        .filter(|s| {
                            idiom_name(s.idiom) == idiom_name(i)
                                || (i == "leave" && s.idiom == "let_go")
                        })
                        .count();
                    ui.label(
                        RichText::new(format!("■ {} {n}", idiom_name(i)))
                            .small()
                            .color(idiom_color(i)),
                    );
                }
            });
            if let Some(f) = &v.failure {
                ui.label(
                    RichText::new(format!("✖ {f}"))
                        .small()
                        .strong()
                        .color(ERROR),
                );
            }
            for (t, line) in &v.log {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(
                        RichText::new(format!("{t:>5.1}"))
                            .monospace()
                            .small()
                            .color(COMMENT),
                    );
                    ui.label(RichText::new(line).small().color(theme::TEXT_DIM));
                });
            }
        });
    tab.drawn_at.insert("film panel".into(), r.response.rect);
    if tab.scroll_to.as_deref() == Some("film panel") {
        r.response.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    if let Some((name, from)) = start {
        match call_api(
            world,
            "story.film",
            json!({"film": name, "speed": tab.film_speed, "from": from}),
        ) {
            Ok(_) if from > 0 => {
                tab.toast = Some((
                    format!("🎬 Filming {name} from part {}", from + 1),
                    now + 4.0,
                    false,
                ))
            }
            Ok(_) => tab.toast = Some((format!("🎬 Filming {name}"), now + 4.0, false)),
            Err(e) => tab.toast = Some((e, now + 6.0, true)),
        }
    }
    if stop {
        let _ = call_api(world, "story.film", json!({"stop": true}));
    }
    // 🎥 Watch: the scene view looks through the film's camera (then the film needs no camera
    // of its own: the scene view is the one the story's sight checks use).
    let watch = tab.film_watch && playing;
    if let Some(mut f) = world.get_resource_mut::<Filming>()
        && f.own_view == watch
    {
        f.own_view = !watch;
    }
    // Shots composed for the frame they are watched in (the scene view's shape).
    let aspect = watch.then_some(f64::from(tab.view_aspect));
    if let Some(mut f) = world.get_resource_mut::<Filming>()
        && f.aspect != aspect
    {
        f.aspect = aspect;
    }
    let shot = world
        .get_resource::<Filming>()
        .filter(|f| f.showing())
        .and_then(Filming::shot_now);
    // Through the film's lens too (wider where its camera was moved in), the scene view's own
    // put back after.
    let lens = shot.as_ref().filter(|_| watch).map(|s| s.fov as f32);
    if let Some(mut c) = world.get_mut::<Camera>(editor.camera)
        && let Projection::Perspective { fov_y_deg, near } = c.projection
    {
        match lens {
            Some(l) => {
                tab.film_lens_was.get_or_insert(fov_y_deg);
                if (fov_y_deg - l).abs() > 1e-3 {
                    c.projection = Projection::Perspective { fov_y_deg: l, near };
                }
            }
            None => {
                if let Some(was) = tab.film_lens_was.take() {
                    c.projection = Projection::Perspective {
                        fov_y_deg: was,
                        near,
                    };
                }
            }
        }
    }
    if watch
        && let Some(s) = shot
        && let Some(mut t) = world.get_mut::<Transform>(editor.camera)
    {
        *t = Transform::from_translation(DVec3::from_array(s.from))
            .looking_at(DVec3::from_array(s.at), Vec3::Y);
        let fwd = t.forward();
        if let Some(mut cam) = world.get_mut::<EditorCamera>(editor.camera) {
            *cam = EditorCamera::looking(fwd);
        }
    }
}

fn quests(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab, playing: bool) {
    heading(ui, "📜 Quests");
    let now = editor::now(world);
    let Some(book) = world.get_resource::<QuestBook>().cloned() else {
        return;
    };
    if book.defs.is_empty() {
        ui.label(theme::dim(
            "No quests yet: a quest is a .quest file in scripts/quests, its objectives \
             conditions on the facts (done_when, progress), so it moves on by itself.",
        ));
    }
    let mut act: Option<(&str, String)> = None;
    let mut show: Option<String> = None;
    let mut play: Option<String> = None;
    // ▶ Live: the quest played live as a player would (story.live), and what was clicked.
    let live_now = world.get_resource::<LiveRun>().map(LiveView::of);
    let mut live: Option<LiveAsk> = None;
    for d in &book.defs {
        let run = book.runs.get(&d.id).cloned().unwrap_or_default();
        // The objectives to show: a staged quest's in the stages it is in.
        let shown: Vec<(usize, ObjectiveDef)> = if d.staged() {
            let stages = d.stage_list();
            let offsets = d.offsets();
            stages
                .iter()
                .enumerate()
                .filter(|(_, st)| run.active.contains(&st.id))
                .flat_map(|(k, st)| {
                    let base = offsets[k];
                    st.objectives
                        .iter()
                        .enumerate()
                        .map(move |(j, o)| (base + j, o.clone()))
                })
                .collect()
        } else {
            d.objectives.iter().cloned().enumerate().collect()
        };
        egui::Frame::new()
            .fill(Color32::from_rgb(0x1f, 0x21, 0x25))
            .corner_radius(6.0)
            .inner_margin(8.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let title = engine_script::quest_world::fill_text(&d.title, &run.roles);
                    ui.label(RichText::new(title).strong().color(theme::TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (text, color) = match run.state {
                            QuestState::Inactive => ("inactive", theme::TEXT_DIM),
                            QuestState::Active => ("active", theme::ACCENT),
                            QuestState::Completed => ("completed", NOW),
                            QuestState::Failed => ("failed", ERROR),
                        };
                        ui.label(RichText::new(text).small().strong().color(color));
                    });
                });
                if let Some(w) = &d.start_when
                    && run.state == QuestState::Inactive
                {
                    ui.label(
                        RichText::new(format!("starts when {w}"))
                            .monospace()
                            .small()
                            .color(WHEN),
                    );
                }
                if let Some(on) = &d.start_on
                    && run.state == QuestState::Inactive
                {
                    let when = on
                        .when
                        .as_ref()
                        .map(|w| format!(" if {w}"))
                        .unwrap_or_default();
                    ui.label(
                        RichText::new(format!("starts on {}{when}", on.event))
                            .monospace()
                            .small()
                            .color(WHEN),
                    );
                }
                // A radiant job: its pool, when it comes back, how often it ran.
                if d.repeat.is_some() || !d.pool.is_empty() || run.times > 1 {
                    let mut bits = Vec::new();
                    if !d.pool.is_empty() {
                        bits.push(format!("pool {}", d.pool));
                    }
                    if let Some(r) = &d.repeat {
                        bits.push(format!("back {} h after it ends", num(r.after_hours)));
                    }
                    if run.times > 0 {
                        bits.push(format!(
                            "run {} time{}",
                            run.times,
                            if run.times == 1 { "" } else { "s" }
                        ));
                    }
                    ui.label(
                        RichText::new(bits.join(" · "))
                            .small()
                            .color(theme::TEXT_DIM),
                    );
                }
                // What filled its roles (Skyrim's aliases).
                if !run.roles.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for (k, f) in &run.roles {
                            ui.label(
                                RichText::new(format!("🏷 {k}"))
                                    .small()
                                    .color(theme::TEXT_DIM),
                            );
                            ui.label(RichText::new(&f.text).small().strong().color(FACT));
                        }
                    });
                }
                if d.staged() {
                    // The way it came, then where it is.
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for st in &run.passed {
                            ui.label(RichText::new(st).small().color(FACT));
                            ui.label(RichText::new("➡").small().color(theme::TEXT_DIM));
                        }
                        for st in &run.active {
                            ui.label(RichText::new(st).small().strong().color(NOW));
                        }
                        if run.passed.is_empty() && run.active.is_empty() {
                            ui.label(
                                RichText::new(format!("{} stages", d.stages.len()))
                                    .small()
                                    .color(theme::TEXT_DIM),
                            );
                        }
                    });
                    let log = run
                        .passed
                        .iter()
                        .chain(&run.active)
                        .filter_map(|id| d.stages.iter().find(|s| &s.id == id))
                        .rfind(|s| !s.log.is_empty())
                        // Its roles filled in, as the game's journal shows it (Round 49).
                        .map(|s| engine_script::quest_world::fill_text(&s.log, &run.roles));
                    if let Some(log) = log {
                        ui.label(RichText::new(log).small().italics().color(theme::TEXT_DIM));
                    }
                }
                // What it promises, and once ended what it paid (Round 48: the RPG's
                // experience, purse, reputation and guilds).
                if !run.paid.is_empty() {
                    ui.label(
                        RichText::new(format!("✔ paid: {}", run.paid.join(" · ")))
                            .small()
                            .color(NOW),
                    );
                } else if let Some(words) = rewards_words(&d.rewards) {
                    ui.label(
                        RichText::new(format!("pays: {words}"))
                            .small()
                            .color(theme::TEXT_DIM),
                    );
                }
                for (i, o) in &shown {
                    let (i, o) = (*i, o);
                    let done = run.done.get(i).copied().unwrap_or(false);
                    let n = run.progress.get(i).copied().unwrap_or(0);
                    let count = o.count.max(1);
                    ui.horizontal(|ui| {
                        ui.label(if done {
                            RichText::new("✔").color(NOW)
                        } else {
                            RichText::new("○").color(theme::TEXT_DIM)
                        });
                        let filled = engine_script::quest_world::fill_text(&o.text, &run.roles);
                        let text = if o.optional {
                            format!("{filled} (optional)")
                        } else {
                            filled
                        };
                        ui.label(RichText::new(text).color(if done {
                            theme::TEXT_DIM
                        } else {
                            theme::TEXT
                        }));
                    });
                    if count > 1 {
                        let k = if done {
                            1.0
                        } else {
                            n.min(count) as f32 / count as f32
                        };
                        ui.horizontal(|ui| {
                            ui.add_space(20.0);
                            ui.add(
                                egui::ProgressBar::new(k)
                                    .desired_width(ui.available_width() - 6.0)
                                    .desired_height(12.0)
                                    .fill(if done { NOW } else { theme::ACCENT })
                                    .text(
                                        RichText::new(format!(
                                            "{} / {count}",
                                            if done { count } else { n }
                                        ))
                                        .small(),
                                    ),
                            );
                        });
                    }
                    let cond = o
                        .done_condition()
                        .or(o.progress.clone())
                        .or(o.on.as_ref().map(|e| {
                            format!(
                                "on {}{}",
                                e.event,
                                e.when
                                    .as_ref()
                                    .map(|w| format!(" if {w}"))
                                    .unwrap_or_default()
                            )
                        }));
                    if let Some(c) = cond {
                        ui.horizontal(|ui| {
                            ui.add_space(20.0);
                            ui.label(RichText::new(c).monospace().small().color(COMMENT));
                        });
                    }
                }
                if let Some(e) = &run.error {
                    ui.label(RichText::new(e).small().color(ERROR));
                }
                if let Some(v) = live_now.as_ref().filter(|v| v.quest == d.id)
                    && let Some(a) = live_panel(ui, &mut tab.drawn_at, &mut tab.scroll_to, v)
                {
                    live = Some(a);
                }
                if let Some(r) = tab.plays.get(&d.id)
                    && let Some(n) = play_result(ui, &mut tab.drawn_at, &d.id, r, playing)
                {
                    let moves = r["paths"][n]["moves"].clone();
                    live = Some(LiveAsk::Start(d.id.clone(), n, moves));
                }
                ui.horizontal(|ui| {
                    if d.staged()
                        && ui
                            .small_button("🗺 Stages")
                            .on_hover_text("Shows its stages on the map, live")
                            .clicked()
                    {
                        show = Some(d.id.clone());
                    }
                    if !playing {
                        return;
                    }
                    if run.state == QuestState::Inactive && ui.small_button("Start").clicked() {
                        act = Some(("start", d.id.clone()));
                    }
                    let b = ui.small_button("⏵ Play every path").on_hover_text(
                        "Plays the quest through every way it can go, as a player would \
                             (facts set, places walked to, events sent), each to an end, then \
                             puts the story back; shows stages no way reaches and exits that \
                             hold too soon",
                    );
                    let key = format!("play {}", d.id);
                    if tab.scroll_to.as_ref() == Some(&key) {
                        b.scroll_to_me(Some(egui::Align::Max));
                        tab.scroll_to = None;
                    }
                    tab.drawn_at.insert(key, b.rect);
                    if b.clicked() {
                        play = Some(d.id.clone());
                    }
                    if run.state == QuestState::Active {
                        if ui.small_button("Complete").clicked() {
                            act = Some(("complete", d.id.clone()));
                        }
                        if ui.small_button("Fail").clicked() {
                            act = Some(("fail", d.id.clone()));
                        }
                    }
                });
            });
        ui.add_space(4.0);
    }
    for (file, p) in &book.problems {
        ui.label(
            RichText::new(format!("{file}: {}", p.message))
                .small()
                .color(ERROR),
        );
    }
    if let Some((what, id)) = act {
        let _ = call_api(world, "story.quests", json!({ what: id }));
    }
    if let Some(id) = play {
        play_quest(world, tab, &id);
    }
    match live {
        Some(LiveAsk::Start(quest, n, moves)) => {
            let speed = world
                .get_resource::<LiveRun>()
                .map_or(1.0, |r| r.speed.max(0.1));
            match call_api(
                world,
                "story.live",
                json!({ "quest": quest, "moves": moves, "speed": speed }),
            ) {
                Ok(_) => {
                    tab.toast = Some((
                        format!("▶ Playing {quest} live, way {}", n + 1),
                        now + 4.0,
                        false,
                    ))
                }
                Err(e) => tab.toast = Some((e, now + 6.0, true)),
            }
        }
        Some(LiveAsk::Stop) => {
            let _ = call_api(world, "story.live", json!({ "stop": true }));
        }
        Some(LiveAsk::Speed(x)) => {
            if let Some(mut r) = world.get_resource_mut::<LiveRun>() {
                r.speed = x;
            }
        }
        None => {}
    }
    if let Some(id) = show {
        let root = engine_script::scripts_root(world);
        let path = story::find_files(&root, story::QUEST_FOLDER, "quest")
            .into_iter()
            .find(|f| {
                std::path::Path::new(f)
                    .file_stem()
                    .is_some_and(|s| s.to_string_lossy() == id)
            })
            .unwrap_or_else(|| format!("{}/{id}.quest", story::QUEST_FOLDER));
        tab.path = path;
        tab.doc = None;
        tab.next_poll = 0.0;
        tab.selected = None;
        tab.fit = true;
    }
}

/// ⏵ Play every path (also for shot scripts).
pub fn play_quest(world: &mut World, tab: &mut StoryTab, id: &str) {
    let r = match call_api(
        world,
        "story.play",
        json!({ "quest": id, "max_paths": 256 }),
    ) {
        Ok(r) => r,
        Err(e) => json!({ "error": e }),
    };
    tab.plays.insert(id.to_string(), r);
}

/// What playing every path found: the ways to each end, stages no way reaches, problems.
/// Each way has ▶ Live (in Play): the way it clicked.
fn play_result(
    ui: &mut egui::Ui,
    drawn_at: &mut HashMap<String, Rect>,
    quest: &str,
    r: &Value,
    playing: bool,
) -> Option<usize> {
    let mut clicked = None;
    egui::Frame::new()
        .fill(Color32::from_rgb(0x17, 0x19, 0x1c))
        .corner_radius(4.0)
        .inner_margin(6.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some(e) = r["error"].as_str() {
                ui.label(RichText::new(e).small().color(ERROR));
                return;
            }
            let paths = r["paths"].as_array().cloned().unwrap_or_default();
            let unreached = r["unreached"].as_array().cloned().unwrap_or_default();
            let problems = r["problems"].as_array().cloned().unwrap_or_default();
            let ok = unreached.is_empty() && problems.is_empty();
            ui.label(
                RichText::new(format!(
                    "{} Played {} way{} through, {} state{} explored",
                    if ok { "✔" } else { "⚠" },
                    paths.len(),
                    if paths.len() == 1 { "" } else { "s" },
                    r["explored"].as_u64().unwrap_or(0),
                    if r["explored"].as_u64() == Some(1) {
                        ""
                    } else {
                        "s"
                    },
                ))
                .small()
                .strong()
                .color(if ok { NOW } else { WHEN }),
            );
            for (n, p) in paths.iter().enumerate().take(PATHS_SHOWN) {
                let stages: Vec<String> = p["stages"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|s| s.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default();
                let end = p["end"].as_str().unwrap_or("?");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(
                        RichText::new(stages.join(" ➡ "))
                            .monospace()
                            .small()
                            .color(FACT),
                    );
                    ui.label(
                        RichText::new(end)
                            .small()
                            .strong()
                            .color(if end == "failed" { ERROR } else { NOW }),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{} steps",
                            p["steps"].as_array().map_or(0, Vec::len)
                        ))
                        .small()
                        .color(theme::TEXT_DIM),
                    );
                    if playing {
                        let b = ui.small_button("▶ Live").on_hover_text(
                            "Plays this way live, as a player would: walks there, talks to \
                             whoever sets what the quest needs (picking the options that set \
                             it), uses things, waits out the scenes, and checks every move \
                             moves the quest on",
                        );
                        drawn_at.insert(format!("live {quest} {n}"), b.rect);
                        if b.clicked() {
                            clicked = Some(n);
                        }
                    }
                });
            }
            if paths.len() > PATHS_SHOWN {
                ui.label(
                    RichText::new(format!(
                        "and {} more (the console's play {quest} lists them; live {quest} <n> \
                         plays one)",
                        paths.len() - PATHS_SHOWN
                    ))
                    .small()
                    .color(theme::TEXT_DIM),
                );
            }
            if !unreached.is_empty() {
                let names: Vec<&str> = unreached.iter().filter_map(Value::as_str).collect();
                ui.label(
                    RichText::new(format!("No way reaches: {}", names.join(", ")))
                        .small()
                        .color(ERROR),
                );
            }
            for p in problems.iter().take(6) {
                ui.label(
                    RichText::new(format!("⚠ {}", p.as_str().unwrap_or(&p.to_string())))
                        .small()
                        .color(WHEN),
                );
            }
        });
    clicked
}

/// Ways shown under ⏵ Play every path.
const PATHS_SHOWN: usize = 10;

/// What ▶ Live asked for.
enum LiveAsk {
    /// Play this quest's way n (its moves).
    Start(String, usize, Value),
    Stop,
    Speed(f64),
}

/// The live run as the panel shows it (read once a frame).
struct LiveView {
    quest: String,
    moves: Vec<String>,
    next: usize,
    playing: bool,
    speed: f64,
    doing: String,
    failure: Option<(String, String)>,
    ended: Option<String>,
    clock: f64,
    log: Vec<(f64, &'static str, String)>,
}

impl LiveView {
    fn of(r: &LiveRun) -> Self {
        let skip = r.log.len().saturating_sub(60);
        Self {
            quest: r.quest.clone(),
            moves: r.moves.clone(),
            next: r.next,
            playing: r.playing,
            speed: r.speed,
            doing: r.doing(),
            failure: r.failure.clone(),
            ended: r.ended.clone(),
            clock: r.clock,
            log: r
                .log
                .iter()
                .skip(skip)
                .map(|l| (l.t, l.kind, l.text.clone()))
                .collect(),
        }
    }
}

/// ▶ Live: the way being played, move by move, what it is doing, and its log (✔ a move made,
/// ✖ what stopped it and whose fault: the story's, the world's or the player's).
/// A quest's rewards in words, as the Quests panel lists them (None: it pays nothing).
fn rewards_words(r: &Value) -> Option<String> {
    let mut out = Vec::new();
    let n = |k: &str| r.get(k).and_then(Value::as_f64).filter(|x| *x > 0.0);
    if let Some(x) = n("xp") {
        out.push(format!("{} xp", num(x)));
    }
    if let Some(x) = n("chits") {
        out.push(format!("{} chits", num(x)));
    }
    if let Some(Value::Object(m)) = r.get("items") {
        for (k, v) in m {
            out.push(format!("{k} ×{}", v.as_f64().map_or("1".into(), num)));
        }
    }
    let deeds: Vec<&Value> = r
        .get("deed")
        .into_iter()
        .chain(
            r.get("deeds")
                .and_then(Value::as_array)
                .into_iter()
                .flatten(),
        )
        .collect();
    for d in deeds {
        let kind = d.get("kind").and_then(Value::as_str).unwrap_or("?");
        match d.get("to").and_then(Value::as_str) {
            Some(to) => out.push(format!("a deed: {kind}, for {to}")),
            None => out.push(format!("a deed: {kind}")),
        }
    }
    if let Some(Value::Object(m)) = r.get("standing") {
        for (k, v) in m {
            out.push(format!(
                "{} standing with {k}",
                signed(v.as_f64().unwrap_or(0.0))
            ));
        }
    }
    for (k, said) in [("join", "joins"), ("promote", "promoted in")] {
        if let Some(f) = r.get(k).and_then(Value::as_str) {
            out.push(format!("{said} {f}"));
        }
    }
    if r.get("pardon")
        .is_some_and(|p| !p.is_null() && *p != Value::Bool(false))
    {
        out.push("a pardon".into());
    }
    if out.is_empty() {
        return None;
    }
    let mut s = out.join(" · ");
    if let Some(what) = r.get("stand_in").and_then(Value::as_str) {
        s.push_str(&format!(" (stand-in: {what})"));
    }
    Some(s)
}

fn live_panel(
    ui: &mut egui::Ui,
    drawn_at: &mut HashMap<String, Rect>,
    scroll_to: &mut Option<String>,
    v: &LiveView,
) -> Option<LiveAsk> {
    let mut ask = None;
    let r = egui::Frame::new()
        .fill(Color32::from_rgb(0x14, 0x1d, 0x18))
        .stroke(egui::Stroke::new(
            1.0,
            if v.failure.is_some() {
                ERROR
            } else if v.playing {
                NOW
            } else {
                TAKEN
            },
        ))
        .corner_radius(4.0)
        .inner_margin(6.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (head, color) = match (&v.failure, &v.ended, v.playing) {
                    (Some(_), _, _) => ("✖ Stopped".to_string(), ERROR),
                    (_, Some(e), _) => (format!("🏁 Played live: {e}"), NOW),
                    (_, _, true) => ("▶ Playing live".to_string(), NOW),
                    _ => ("■ Stopped".to_string(), theme::TEXT_DIM),
                };
                ui.label(RichText::new(head).small().strong().color(color));
                ui.label(
                    RichText::new(format!(
                        "move {} of {} · {:.0} s",
                        (v.next + 1).min(v.moves.len()),
                        v.moves.len(),
                        v.clock
                    ))
                    .small()
                    .color(theme::TEXT_DIM),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if v.playing && ui.small_button("■ Stop").clicked() {
                        ask = Some(LiveAsk::Stop);
                    }
                    for x in [4.0, 2.0, 1.0] {
                        let on = (v.speed - x).abs() < 0.01;
                        if ui
                            .selectable_label(on, RichText::new(format!("{x}×")).small())
                            .on_hover_text("How fast it plays (the player's walk, reading)")
                            .clicked()
                        {
                            ask = Some(LiveAsk::Speed(x));
                        }
                    }
                });
            });
            // The way, move by move: made, being made, to come.
            for (i, m) in v.moves.iter().enumerate() {
                let (mark, color) = if i < v.next {
                    ("✔", NOW)
                } else if i == v.next && v.playing {
                    ("▶", PICKED)
                } else if i == v.next && v.failure.is_some() {
                    ("✖", ERROR)
                } else {
                    ("○", theme::TEXT_DIM)
                };
                ui.label(
                    RichText::new(format!("{mark} {m}"))
                        .monospace()
                        .small()
                        .color(color),
                );
            }
            if v.playing && !v.doing.is_empty() {
                ui.label(
                    RichText::new(format!("   doing: {}", v.doing))
                        .small()
                        .italics()
                        .color(PICKED),
                );
            }
            if let Some((kind, why)) = &v.failure {
                let whose = match kind.as_str() {
                    "story" => "the story's",
                    "world" => "the world's",
                    _ => "the player's",
                };
                ui.label(
                    RichText::new(format!("✖ {why} ({whose} fault)"))
                        .small()
                        .strong()
                        .color(ERROR),
                );
            }
            ui.add_space(2.0);
            egui::ScrollArea::vertical()
                .id_salt("live log")
                .max_height(220.0)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for (t, kind, text) in &v.log {
                        let (mark, color) = match *kind {
                            "move" => ("➡", theme::ACCENT),
                            "step" => ("•", theme::TEXT),
                            "pick" => ("💬", OPTION),
                            "ok" => ("✔", NOW),
                            "fail" => ("✖", ERROR),
                            "end" => ("🏁", NOW),
                            _ if text.starts_with("stand-in") => ("⚠", WHEN),
                            _ => ("ℹ", COMMENT),
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            ui.label(
                                RichText::new(format!("{t:>5.1}"))
                                    .monospace()
                                    .small()
                                    .color(COMMENT),
                            );
                            ui.label(RichText::new(format!("{mark} {text}")).small().color(color));
                        });
                    }
                });
        });
    let key = format!("live panel {}", v.quest);
    if scroll_to.as_ref() == Some(&key) {
        r.response.scroll_to_me(Some(egui::Align::Center));
        *scroll_to = None;
    }
    drawn_at.insert(key, r.response.rect);
    ask
}

fn toast(ui: &egui::Ui, text: &str, error: bool) {
    let rect = ui.max_rect();
    egui::Area::new(egui::Id::new("story toast"))
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::new(rect.center().x - 220.0, rect.top() + 40.0))
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style())
                .fill(if error {
                    Color32::from_rgb(0x4a, 0x16, 0x16)
                } else {
                    Color32::from_rgb(0x15, 0x3a, 0x24)
                })
                .show(ui, |ui| {
                    ui.set_max_width(440.0);
                    ui.label(RichText::new(text).color(Color32::WHITE));
                });
        });
}

// ---------------------------------------------------------------- choices made by walking

/// A [`StorySpot`] in the world: where (world meters) and how big.
struct SpotAt {
    entity: Entity,
    name: String,
    at: DVec3,
    radius: f32,
}

fn spots_in(world: &mut World) -> Vec<SpotAt> {
    let mut q = world.query::<(Entity, &StorySpot, &GlobalTransform)>();
    q.iter(world)
        .map(|(entity, s, g)| SpotAt {
            entity,
            name: s.name.clone(),
            at: g.0.translation,
            radius: s.radius_m.max(0.2),
        })
        .collect()
}

fn find_named(world: &mut World, name: &str) -> Option<Entity> {
    let mut q = world.query::<(Entity, &Name)>();
    q.iter(world)
        .find(|(_, n)| n.as_str() == name)
        .map(|(e, _)| e)
}

fn world_pos(world: &World, e: Entity) -> Option<DVec3> {
    world.get::<GlobalTransform>(e).map(|g| g.0.translation)
}

/// The heading (yaw about up) a camera turned by `rotation` looks along.
fn heading_of(rotation: Quat) -> f32 {
    let f = rotation * Vec3::NEG_Z;
    (-f.x).atan2(-f.z)
}

/// Right and ahead on the ground for heading `yaw`.
fn ground_axes(yaw: f32) -> (DVec3, DVec3) {
    let (s, c) = (yaw.sin() as f64, yaw.cos() as f64);
    (DVec3::new(c, 0.0, -s), DVec3::new(-s, 0.0, -c))
}

/// A ring on the ground round `at` from `from` to `to` turns, clockwise seen from above and
/// starting on its far side for a camera heading `yaw`; in pieces where it goes behind the
/// camera.
fn ground_arc(view: &ViewInfo, yaw: f32, at: DVec3, r: f64, from: f32, to: f32) -> Vec<Vec<Pos2>> {
    let (right, ahead) = ground_axes(yaw);
    let n = (((to - from).abs() * 72.0).ceil() as usize).max(2);
    let mut runs = vec![Vec::new()];
    for i in 0..=n {
        let a = ((from + (to - from) * i as f32 / n as f32) * std::f32::consts::TAU) as f64;
        let p = at + (right * a.sin() + ahead * a.cos()) * r + DVec3::new(0.0, 0.03, 0.0);
        match view.project(p) {
            Some(q) => runs.last_mut().expect("one run").push(q),
            None if runs.last().is_some_and(|r| !r.is_empty()) => runs.push(Vec::new()),
            None => {}
        }
    }
    runs.retain(|r| r.len() > 1);
    runs
}

/// The scene view's part, drawn with the script handles: each spot a dashed ring on the ground
/// with its name (an editor helper, so not in Game view); while a walk-to choice is open, what
/// the game shows over the world, as the UI markers don't draw in the editor's view: the rings,
/// the speaker's prompt, each option over its ring with its check, the rolls, and the barks over
/// the speakers. Those labels make room for each other and for the corner preview.
pub fn overlay(ui: &egui::Ui, world: &mut World, editor: &Editor, view: &ViewInfo) {
    if let Some(mut tab) = world.get_resource_mut::<StoryTab>() {
        tab.view_aspect = view.aspect();
    }
    let choice = world
        .get_resource::<SpotChoices>()
        .and_then(|c| c.choices.first().cloned());
    pin_view(world, editor, choice.as_ref());
    let p = ui.painter().with_clip_rect(view.screen);
    let yaw = heading_of(view.rotation);
    // Below the scene view's toolbar; what is placed first keeps its place.
    let bounds =
        Rect::from_min_max(view.screen.min + Vec2::new(4.0, 34.0), view.screen.max).shrink(4.0);
    let mut taken: Vec<Rect> = preview_corner(world, view.screen).into_iter().collect();
    if let Some(c) = &choice {
        choice_rings(&p, view, yaw, c);
        prompt_bubble(&p, world, view, c, bounds, &mut taken);
    }
    film_thirds(&p, world, view);
    bark_bubbles(&p, world, view, bounds, &mut taken);
    npc_bark_bubbles(&p, world, view, bounds, &mut taken);
    roll_labels(&p, world, view, bounds, &mut taken);
    quest_markers(&p, world, editor, view, bounds, &mut taken);
    if let Some(c) = choice.as_ref().filter(|c| c.is_open()) {
        option_labels(&p, world, view, c, bounds, &mut taken);
    }
    if choice.is_some() || editor.game_view {
        return;
    }
    for s in spots_in(world) {
        let lit = editor.selection.contains(&s.entity);
        let color = if lit {
            SPOT_WARM
        } else {
            SPOT_WARM.gamma_multiply(0.7)
        };
        let stroke = Stroke::new(if lit { 2.4 } else { 1.6 }, color);
        for run in ground_arc(view, yaw, s.at, s.radius as f64, 0.0, 1.0) {
            p.extend(Shape::dashed_line(&run, stroke, 7.0, 5.0));
        }
        if let Some(c) = view.project(s.at + DVec3::new(0.0, 0.03, 0.0)) {
            let g = p.layout_no_wrap(s.name.clone(), FontId::proportional(12.0), color);
            let r = Rect::from_center_size(c, g.size() + Vec2::new(10.0, 4.0));
            p.rect_filled(r, 4.0, Color32::from_black_alpha(160));
            p.galley(r.min + Vec2::new(5.0, 2.0), g, color);
        }
    }
}

/// Where the scene view's corner preview is while a camera is pinned there (placed as
/// `camera_preview` places it), so labels keep out from under it.
fn preview_corner(world: &World, screen: Rect) -> Option<Rect> {
    world
        .get_resource::<crate::camera_preview::CameraPreview>()?
        .pinned?;
    let aspect = world.get_resource::<Window>().map_or(16.0 / 9.0, |w| {
        (w.width.max(1) as f32 / w.height.max(1) as f32).clamp(0.5, 3.0)
    });
    let width = (screen.width() * 0.3).clamp(220.0, 440.0);
    let size = Vec2::new(width, width / aspect + 24.0);
    Some(Rect::from_min_size(screen.right_bottom() - size - Vec2::splat(10.0), size).expand(6.0))
}

/// An open (or closing) walk-to choice's rings on the ground, filling as the chooser stands in
/// them; at the pick the others fade and the picked one fills, as in the game.
fn choice_rings(p: &egui::Painter, view: &ViewInfo, yaw: f32, c: &SpotChoice) {
    let k = c.closing.map_or(0.0, |t| (t / 0.45).clamp(0.0, 1.0));
    for (i, o) in c.options.iter().enumerate() {
        if o.spot.is_none() {
            continue;
        }
        let picked = c.picked == Some(i);
        let fade = if c.closing.is_some() && !picked {
            1.0 - k
        } else {
            1.0
        };
        if fade < 0.02 {
            continue;
        }
        let color = if o.fallback { SPOT_COOL } else { SPOT_WARM }.gamma_multiply(fade);
        let r = o.radius as f64;
        for run in ground_arc(view, yaw, o.at, r, 0.0, 1.0) {
            p.add(Shape::line(
                run,
                Stroke::new(if o.inside { 3.0 } else { 2.0 }, color),
            ));
        }
        let fill = if picked && c.closing.is_some() {
            1.0
        } else {
            o.progress
        };
        if fill > 0.01 {
            for run in ground_arc(view, yaw, o.at, r * 0.8, 0.0, fill) {
                p.add(Shape::line(run, Stroke::new(5.0, color)));
            }
        }
    }
}

/// The speaker's prompt over their head while the choice is open.
fn prompt_bubble(
    p: &egui::Painter,
    world: &World,
    view: &ViewInfo,
    c: &SpotChoice,
    bounds: Rect,
    taken: &mut Vec<Rect>,
) {
    if !c.is_open() {
        return;
    }
    let Some(sp) = c.speaker else { return };
    let Some(at) = world_pos(world, sp).and_then(|q| view.project(q + DVec3::new(0.0, 2.35, 0.0)))
    else {
        return;
    };
    let who = if c.prompt_speaker.is_empty() {
        world
            .get::<Name>(sp)
            .map(|n| n.as_str().to_string())
            .unwrap_or_default()
    } else {
        c.prompt_speaker.clone()
    };
    // The name as shown, in the language shown.
    let who = engine_script::translate::name(world, &who);
    let r = bubble(p, at, &who, &c.prompt, 14.0, bounds, taken);
    taken.push(r);
}

/// Each bark being said, over its speaker's head.
fn bark_bubbles(
    p: &egui::Painter,
    world: &World,
    view: &ViewInfo,
    bounds: Rect,
    taken: &mut Vec<Rect>,
) {
    let Some(barks) = world.get_resource::<StoryBarks>() else {
        return;
    };
    for l in &barks.lines {
        let Some(q) = l.entity.and_then(|e| world_pos(world, e)) else {
            continue;
        };
        let head = view
            .project(q + DVec3::new(0.0, 0.9, 0.0))
            .filter(|h| bounds.contains(*h));
        let Some(mut at) = view.project(q + DVec3::new(0.0, 2.1, 0.0)).or(head) else {
            continue;
        };
        // A close shot (a film's medium shot) has the spot over their head above the view:
        // the bubble comes down into it, over them.
        if head.is_some() {
            at.y = at.y.max(bounds.top() + 72.0);
            at.x = at.x.clamp(bounds.left() + 60.0, bounds.right() - 60.0);
        }
        let who = engine_script::translate::name(world, &l.speaker);
        let r = bubble(p, at, &who, &l.text, 13.0, bounds, taken);
        taken.push(r);
    }
}

/// The stand-in words of NPC AI's shouts (its barks carry none: the game voices and subtitles
/// them; these are the words its docs give each line).
fn npc_bark_words(line: &str) -> Option<&'static str> {
    Some(match line {
        "hue_and_cry" => "Thief! Stop, thief!",
        "fetch_guard" => "Guard! Come quick!",
        "halt" => "Stop right there!",
        "get_out" => "Get out of my house!",
        "greet" => "Good day.",
        "gossip" => "Did you hear...?",
        "wary" => "That's the one...",
        "watch_it" => "Watch it!",
        "with_you" => "Right behind you.",
        "wait_here" => "I'll wait here.",
        "on_it" => "On it.",
        "parting" => "Fare you well.",
        "flush" => "Flush them out!",
        "going_round" => "Going round!",
        "volley" => "On my mark... loose!",
        "lob" => "Arrow over!",
        "fall_back" => "Fall back!",
        "flank" => "Get behind them!",
        "run" => "Run! Get inside!",
        "hour" => "All's well!",
        "challenge" => "Who goes there?",
        "who_there" => "Who's there?",
        "murder" => "Murder! Murder! Help, here!",
        "found_dead" => "Help! Over here, quick!",
        "keen" => "No... no...",
        "stand_back" => "Stand back, all of you!",
        "who_did_this" => "Who saw this?",
        "saw_it" => "It was them! I saw it!",
        "hail" => "Well met! An honour!",
        "welcome" => "Welcome back! For you, the best.",
        "eye_on_you" => "I've my eye on you.",
        "huh" => "Hm? What was that?",
        "nothing" => "Must have been the wind.",
        _ => return None,
    })
}

/// What NPC AI's people shout (a witness's hue and cry, a guard's halt), over them for the
/// 3 s after, the newest line of each: the editor's view has no UI markers to show them.
fn npc_bark_bubbles(
    p: &egui::Painter,
    world: &World,
    view: &ViewInfo,
    bounds: Rect,
    taken: &mut Vec<Rect>,
) {
    let Some(barks) = world.get_resource::<engine_npc::bark::Barks>() else {
        return;
    };
    let now = world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.elapsed_secs_f64());
    let mut shown: Vec<Entity> = Vec::new();
    for b in barks.said.iter().rev() {
        if now - b.time > 3.0 || shown.contains(&b.speaker) {
            continue;
        }
        shown.push(b.speaker);
        let Some(words) = npc_bark_words(b.line.name()) else {
            continue;
        };
        let over = world_pos(world, b.speaker)
            .map_or(b.at + DVec3::Y * 0.5, |q| q + DVec3::new(0.0, 2.1, 0.0));
        let Some(at) = view.project(over) else {
            continue;
        };
        let who = world
            .get::<Name>(b.speaker)
            .map(|n| n.as_str().to_string())
            .unwrap_or_default();
        let r = bubble(p, at, &who, words, 13.0, bounds, taken);
        taken.push(r);
    }
}

/// The Thirds toggle over a watched film: the frame's thirds (where a camera operator puts eyes and
/// people) and a ring on the eyes of the player and of everyone who talks near the camera.
fn film_thirds(p: &egui::Painter, world: &mut World, view: &ViewInfo) {
    let on = world
        .get_resource::<StoryTab>()
        .is_some_and(|t| t.film_thirds && t.film_watch);
    let filming = world
        .get_resource::<Filming>()
        .is_some_and(|f| f.showing() && !f.own_view);
    if !on || !filming {
        return;
    }
    let r = view.screen;
    let line = Stroke::new(1.5, Color32::from_white_alpha(120));
    for k in [1.0 / 3.0, 2.0 / 3.0] {
        let x = r.left() + r.width() * k;
        let y = r.top() + r.height() * k;
        p.line_segment([Pos2::new(x, r.top()), Pos2::new(x, r.bottom())], line);
        p.line_segment([Pos2::new(r.left(), y), Pos2::new(r.right(), y)], line);
    }
    let mut people: Vec<Entity> = world
        .query_filtered::<Entity, With<engine_script::quest_world::Talk>>()
        .iter(world)
        .collect();
    people.extend(engine_script::quest_world::player(world));
    let eye = DVec3::Y * engine_script::quest_sight::EYE_M;
    for e in people {
        let Some(at) = engine_script::quest_world::feet_of(world, e).map(|f| f + eye) else {
            continue;
        };
        if at.distance(view.origin) > 15.0 {
            continue;
        }
        if let Some(q) = view.project(at).filter(|q| r.contains(*q)) {
            p.circle_stroke(q, 9.0, Stroke::new(3.5, Color32::from_black_alpha(140)));
            p.circle_stroke(q, 9.0, Stroke::new(2.0, SPOT_WARM));
        }
    }
}

/// Each check rolled at a ring, over it for a moment: SUCCESS or FAILURE and the roll.
fn roll_labels(
    p: &egui::Painter,
    world: &World,
    view: &ViewInfo,
    bounds: Rect,
    taken: &mut Vec<Rect>,
) {
    let Some(choices) = world.get_resource::<SpotChoices>() else {
        return;
    };
    for r in &choices.rolls {
        let Some(at) = view.project(DVec3::new(r.at[0], r.at[1] + 0.9, r.at[2])) else {
            continue;
        };
        let color = if r.passed { ODDS_GOOD } else { ODDS_BAD };
        let l = label(
            p,
            &format!("🎲 {}", r.title),
            color,
            &[(r.text.clone(), theme::TEXT)],
        );
        let rect = place(l.size, &tries_over(at, l.size), taken, bounds);
        draw_label(p, l, rect, color, true, at);
        taken.push(rect);
    }
}

/// Where an objective's `at` (or `reach`) is in the world: each named entity, or the position.
fn target_points(world: &mut World, target: &Value) -> Vec<DVec3> {
    let names: Vec<&str> = match target {
        Value::String(n) => vec![n.as_str()],
        Value::Array(a) if a.iter().all(Value::is_string) => {
            a.iter().filter_map(Value::as_str).collect()
        }
        Value::Array(a) => {
            let v: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
            return if v.len() == 3 {
                vec![DVec3::new(v[0], v[1], v[2])]
            } else {
                Vec::new()
            };
        }
        _ => Vec::new(),
    };
    let found: Vec<Entity> = names
        .into_iter()
        .filter_map(|n| find_named(world, n))
        .collect();
    found
        .into_iter()
        .filter_map(|e| world_pos(world, e))
        .collect()
}

/// The quests' objective markers over their places, as the game's HUD shows them (the UI's
/// markers don't draw in the editor's view): a gold diamond 2 m over each place an objective
/// to be done points at, with the objective and how far the player is, held at the view's
/// edge when it is off to the side (Skyrim's compass targets, Ghost of Tsushima keeping the
/// way readable). With a quest file open in the Story tab and the game stopped, every stage's
/// places show, dimmed, named by their stage.
fn quest_markers(
    p: &egui::Painter,
    world: &mut World,
    editor: &Editor,
    view: &ViewInfo,
    bounds: Rect,
    taken: &mut Vec<Rect>,
) {
    let Some(book) = world.get_resource::<QuestBook>().cloned() else {
        return;
    };
    // (where it points, the objective, the line under it, live)
    let mut marks: Vec<(Value, String, String, bool)> = Vec::new();
    for d in &book.defs {
        let Some(run) = book.runs.get(&d.id) else {
            continue;
        };
        if run.state != QuestState::Active {
            continue;
        }
        let stages = d.stage_list();
        let offsets = d.offsets();
        for (k, st) in stages.iter().enumerate() {
            if !run.active.contains(&st.id) {
                continue;
            }
            for (j, o) in st.objectives.iter().enumerate() {
                if !run.done.get(offsets[k] + j).copied().unwrap_or(false) {
                    marks.push((o.target(), o.text.clone(), d.title.clone(), true));
                }
            }
        }
    }
    if editor.mode == Mode::Edit
        && let Some(q) = world
            .get_resource::<StoryTab>()
            .and_then(|t| t.doc.as_ref()?.quest.clone())
    {
        // One mark per place, listing the stages that send the player there.
        let mut places: Vec<(Value, Vec<String>)> = Vec::new();
        for st in q.stage_list() {
            for o in st.objectives.iter().filter(|o| !o.target().is_null()) {
                let t = o.target();
                match places.iter_mut().find(|(p, _)| *p == t) {
                    Some((_, stages)) if !stages.contains(&st.id) => stages.push(st.id.clone()),
                    Some(_) => {}
                    None => places.push((t, vec![st.id.clone()])),
                }
            }
        }
        for (t, stages) in places {
            let name = match &t {
                Value::String(n) => n.clone(),
                Value::Array(a) if a.iter().all(Value::is_string) => a
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(", "),
                _ => "a place".into(),
            };
            let under = format!(
                "{} {}",
                if stages.len() == 1 { "stage" } else { "stages" },
                stages.join(" · ")
            );
            marks.push((t, format!("📍 {name}"), under, false));
        }
    }
    if marks.is_empty() {
        return;
    }
    let player = engine_script::spots::find_chooser(world, None).and_then(|e| world_pos(world, e));
    let edge = bounds.shrink(18.0);
    for (target, text, under, live) in marks {
        for at in target_points(world, &target) {
            let top = at + DVec3::new(0.0, 2.0, 0.0);
            let Some(s) = view.project(top) else {
                continue;
            };
            let off = !edge.contains(s);
            let s = edge.clamp(s);
            let color = if live {
                QUEST_MARK
            } else {
                QUEST_MARK.gamma_multiply(0.55)
            };
            // The diamond, its stem down to the place.
            if !off && let Some(g) = view.project(at) {
                p.line_segment([s, g], Stroke::new(1.0, color.gamma_multiply(0.5)));
            }
            let r = if live { 9.0 } else { 6.5 };
            let diamond = vec![
                s + Vec2::new(0.0, -r),
                s + Vec2::new(r * 0.8, 0.0),
                s + Vec2::new(0.0, r),
                s + Vec2::new(-r * 0.8, 0.0),
            ];
            p.add(Shape::convex_polygon(
                diamond,
                color,
                Stroke::new(1.5, Color32::from_black_alpha(200)),
            ));
            let mut line = under.clone();
            if live && let Some(pl) = player {
                let d = (at - pl) * DVec3::new(1.0, 0.0, 1.0);
                line = format!("{under} · {} m", d.length().round() as i64);
            }
            let l = label(p, &text, color, &[(line, theme::TEXT_DIM)]);
            let above = s - Vec2::new(0.0, r + 4.0);
            let rect = place(l.size, &tries_over(above, l.size), taken, bounds);
            draw_label(p, l, rect, color, live, above);
            taken.push(rect);
        }
    }
}

/// Each option over its ring: its text, its check and odds, the fallback's time left.
fn option_labels(
    p: &egui::Painter,
    world: &World,
    view: &ViewInfo,
    c: &SpotChoice,
    bounds: Rect,
    taken: &mut Vec<Rect>,
) {
    let checks: Vec<CheckInfo> = world
        .get_resource::<StoryRuns>()
        .and_then(|r| r.get(c.run))
        .map(|r| r.checks.clone())
        .unwrap_or_default();
    for (i, o) in c.options.iter().enumerate() {
        if o.spot.is_none() {
            continue;
        }
        let Some(at) = view.project(o.at + DVec3::new(0.0, 0.3, 0.0)) else {
            continue;
        };
        let color = if o.fallback { SPOT_COOL } else { SPOT_WARM };
        let mut lines = Vec::new();
        if let Some(k) = checks.iter().find(|k| k.option == i + 1) {
            lines.push((
                // As the game's label says it.
                format!(
                    "🎲 {}{} {} · {}",
                    if k.red { "RED · " } else { "" },
                    story::skill_title(&k.skill).to_uppercase(),
                    num(k.target),
                    percent(k.chance)
                ),
                odds_color(k.chance),
            ));
        } else if let Some(text) = &o.check {
            lines.push((format!("🎲 {text}"), CHECK_WHITE));
        }
        if o.fallback {
            lines.push((
                match c.seconds_left() {
                    Some(s) => format!("if you wait · {} s", s.ceil() as i32),
                    None => "where you stand".to_string(),
                },
                color,
            ));
        }
        let l = label(p, &o.text, Color32::WHITE, &lines);
        let rect = place(l.size, &tries_over(at, l.size), taken, bounds);
        draw_label(p, l, rect, color, o.inside, at);
        taken.push(rect);
    }
}

/// A label laid out: its title and the lines under it, each in its color.
struct Label {
    title: Arc<Galley>,
    lines: Vec<Arc<Galley>>,
    size: Vec2,
}

fn label(p: &egui::Painter, title: &str, color: Color32, lines: &[(String, Color32)]) -> Label {
    let title = p.layout(title.to_string(), FontId::proportional(13.0), color, 230.0);
    let lines: Vec<Arc<Galley>> = lines
        .iter()
        .map(|(t, c)| p.layout_no_wrap(t.clone(), FontId::proportional(11.0), *c))
        .collect();
    let w = lines
        .iter()
        .map(|g| g.size().x)
        .fold(title.size().x, f32::max);
    let h = title.size().y + lines.iter().map(|g| g.size().y + 1.0).sum::<f32>();
    Label {
        title,
        lines,
        size: Vec2::new(w + 18.0, h + 8.0),
    }
}

/// Draws `l` in `rect`, edged in `color`; a line down to `at` when it had to stand aside.
fn draw_label(p: &egui::Painter, l: Label, rect: Rect, color: Color32, lit: bool, at: Pos2) {
    leader(p, rect, at, color);
    p.rect_filled(
        rect,
        5.0,
        Color32::from_black_alpha(if lit { 225 } else { 190 }),
    );
    p.rect_stroke(
        rect,
        5.0,
        Stroke::new(
            if lit { 2.0 } else { 1.0 },
            color.gamma_multiply(if lit { 1.0 } else { 0.75 }),
        ),
        StrokeKind::Inside,
    );
    let mut y = rect.top() + 4.0;
    let th = l.title.size().y;
    p.galley(
        Pos2::new(rect.center().x - l.title.size().x / 2.0, y),
        l.title,
        Color32::WHITE,
    );
    y += th + 1.0;
    for g in l.lines {
        let h = g.size().y;
        p.galley(
            Pos2::new(rect.center().x - g.size().x / 2.0, y),
            g,
            Color32::WHITE,
        );
        y += h + 1.0;
    }
}

/// A thin line from a label moved off its place to the point it is about.
fn leader(p: &egui::Painter, rect: Rect, at: Pos2, color: Color32) {
    let from = rect.clamp(at);
    if from.distance(at) < 6.0 {
        return;
    }
    p.line_segment([from, at], Stroke::new(1.2, color.gamma_multiply(0.7)));
    p.circle_filled(at, 2.5, color);
}

/// Who says it and what, in a speech bubble over `at` (moved aside, its tail a line, when the
/// place is taken). Returns where it went.
fn bubble(
    p: &egui::Painter,
    at: Pos2,
    who: &str,
    text: &str,
    size: f32,
    bounds: Rect,
    taken: &[Rect],
) -> Rect {
    let name = p.layout_no_wrap(who.to_string(), FontId::proportional(12.0), SPEAKER);
    let said = p.layout(
        text.to_string(),
        FontId::proportional(size),
        Color32::WHITE,
        300.0,
    );
    let nh = name.size().y;
    let dims = Vec2::new(
        name.size().x.max(said.size().x) + 22.0,
        name.size().y + said.size().y + 15.0,
    );
    let rect = place(
        dims,
        &tries_over(at - Vec2::new(0.0, 9.0), dims),
        taken,
        bounds,
    );
    let fill = Color32::from_rgba_unmultiplied(0x22, 0x1d, 0x18, 232);
    let tail = rect.center_bottom();
    if (tail - (at - Vec2::new(0.0, 9.0))).length() < 2.0 {
        p.add(Shape::convex_polygon(
            vec![
                tail + Vec2::new(-8.0, -0.5),
                tail + Vec2::new(8.0, -0.5),
                at,
            ],
            fill,
            Stroke::NONE,
        ));
    } else {
        leader(p, rect, at, Color32::from_rgb(0x9a, 0x88, 0x6c));
    }
    p.rect_filled(rect, 7.0, fill);
    p.rect_stroke(
        rect,
        7.0,
        Stroke::new(1.0, Color32::from_rgb(0x6a, 0x5c, 0x4a)),
        StrokeKind::Inside,
    );
    p.galley(rect.min + Vec2::new(11.0, 6.0), name, SPEAKER);
    p.galley(rect.min + Vec2::new(11.0, 9.0 + nh), said, Color32::WHITE);
    rect
}

/// Where a label of `size` goes: the first of `tries` (top-left corners, best first) that
/// stays in `bounds` and covers nothing in `taken`, else the one that covers least.
fn place(size: Vec2, tries: &[Pos2], taken: &[Rect], bounds: Rect) -> Rect {
    let cost = |r: Rect| {
        let covered: f32 = taken.iter().map(|t| overlap(*t, r)).sum();
        covered + 3.0 * (r.area() - overlap(bounds, r))
    };
    let mut best = (f32::MAX, Rect::from_min_size(tries[0], size));
    for &at in tries {
        let r = Rect::from_min_size(at, size);
        let c = cost(r);
        if c < 1.0 {
            return r;
        }
        if c < best.0 {
            best = (c, r);
        }
    }
    best.1
}

fn overlap(a: Rect, b: Rect) -> f32 {
    let i = a.intersect(b);
    if i.is_positive() { i.area() } else { 0.0 }
}

/// Places for a label standing on `at` (its bottom middle): right over it, higher, then to
/// the sides, then under it.
fn tries_over(at: Pos2, size: Vec2) -> Vec<Pos2> {
    let base = at - Vec2::new(size.x / 2.0, size.y);
    let (up, side) = (size.y + 5.0, size.x * 0.5 + 8.0);
    let mut v = vec![base];
    for k in 1..=3 {
        let k = k as f32;
        v.push(base - Vec2::new(0.0, up * k));
        v.push(base + Vec2::new(side * k, 0.0));
        v.push(base - Vec2::new(side * k, 0.0));
        v.push(base + Vec2::new(side * k, -up * k));
        v.push(base - Vec2::new(side * k, up * k));
    }
    v.push(base + Vec2::new(0.0, size.y + 46.0));
    v
}

/// Places for a label beside a circle (`c`, radius `r` on screen): right, left, under, over,
/// then the corners, then further out.
fn tries_round(c: Pos2, r: f32, size: Vec2) -> Vec<Pos2> {
    let mut v = Vec::new();
    for k in 0..3 {
        let d = r + 3.0 + k as f32 * (size.y + 4.0);
        let e = d * 0.72;
        v.push(Pos2::new(c.x + d, c.y - size.y / 2.0));
        v.push(Pos2::new(c.x - d - size.x, c.y - size.y / 2.0));
        v.push(Pos2::new(c.x - size.x / 2.0, c.y + d));
        v.push(Pos2::new(c.x - size.x / 2.0, c.y - d - size.y));
        v.push(Pos2::new(c.x + e, c.y + e));
        v.push(Pos2::new(c.x - e - size.x, c.y + e));
        v.push(Pos2::new(c.x + e, c.y - e - size.y));
        v.push(Pos2::new(c.x - e - size.x, c.y - e - size.y));
    }
    v
}

/// While a walk-to choice is on in the game, the corner preview looks through its camera (what
/// the player sees from above), unless something else is pinned there.
fn pin_view(world: &mut World, editor: &Editor, choice: Option<&SpotChoice>) {
    let want = choice.filter(|_| editor.mode != Mode::Edit).and_then(|c| {
        let mut q = world.query::<(Entity, &SpotView)>();
        q.iter(world)
            .find(|(_, v)| v.choice == c.id)
            .map(|(e, _)| e)
    });
    let ours = world.get_resource::<StoryTab>().and_then(|t| t.pinned);
    if want.is_none() && ours.is_none() {
        return;
    }
    let took = {
        let Some(mut preview) = world.get_resource_mut::<crate::camera_preview::CameraPreview>()
        else {
            return;
        };
        let take = preview.pinned == want || preview.pinned.is_none() || preview.pinned == ours;
        if take {
            preview.pinned = want;
        }
        take
    };
    if took && let Some(mut tab) = world.get_resource_mut::<StoryTab>() {
        tab.pinned = want;
    }
}

/// "Walked to": the plan of a choice made by walking, from above and turned like the scene view
/// (up is where it looks): the speaker (the script that talks from this file), the people round
/// them, the player and each option's spot (the open choice live: rings filling, time left).
/// Before Play a spot is dragged to move it (one undo step) and a missing one placed.
fn walk_plan(ui: &mut egui::Ui, world: &mut World, editor: &mut Editor, tab: &mut StoryTab) {
    let Some(doc) = tab.doc.as_ref() else {
        return;
    };
    let nodes = &doc.compiled.nodes;
    let walked = |n: &NodeInfo| n.options.iter().any(|o| o.spot.is_some());
    if !nodes.iter().any(walked) {
        return;
    }
    let run = live(world, tab).run.filter(|r| !r.done);
    let node = tab
        .selected
        .filter(|&i| nodes.get(i).is_some_and(walked))
        .or_else(|| {
            let r = run.as_ref()?;
            nodes.iter().position(|n| n.title == r.node && walked(n))
        })
        .or_else(|| nodes.iter().position(walked));
    let Some(n) = node.map(|i| &nodes[i]) else {
        return;
    };
    let set = n
        .options
        .iter()
        .find(|o| o.spot.is_some())
        .map_or(0, |o| o.set);
    let options: Vec<OptionInfo> = n.options.iter().filter(|o| o.set == set).cloned().collect();
    let title = n.title.clone();
    let declares = doc.compiled.declares.clone();
    let path = tab.path.clone();
    let editing = editor.mode == Mode::Edit;
    let choice = run
        .as_ref()
        .filter(|r| r.node == title)
        .and_then(|r| world.get_resource::<SpotChoices>()?.of_run(r.id).cloned());

    heading(ui, "👣 Walked to");
    ui.label(theme::dim(format!(
        "{title}'s options are picked by walking to their spots (#spot:name), the view from \
         above. {}",
        if editing {
            "Drag a spot to move it."
        } else {
            "Live: the rings fill as you stand in them."
        }
    )));

    // Who and what it shows.
    let owner = owner_of(world, &path).and_then(|name| find_named(world, &name));
    let owner_at = owner.and_then(|e| world_pos(world, e));
    let chooser = match &choice {
        Some(c) => Some(c.chooser),
        None => engine_script::spots::find_chooser(world, None),
    };
    let chooser_at = chooser.and_then(|e| world_pos(world, e));
    let all = spots_in(world);
    let near = owner_at.or(chooser_at).unwrap_or(DVec3::ZERO);
    // Each option's spot: the one of its name nearest the speaker.
    let placed: Vec<(usize, &SpotAt)> = options
        .iter()
        .enumerate()
        .filter_map(|(i, o)| {
            let name = o.spot.as_ref()?;
            let s = all.iter().filter(|s| &s.name == name).min_by(|a, b| {
                a.at.distance_squared(near)
                    .total_cmp(&b.at.distance_squared(near))
            })?;
            Some((i, s))
        })
        .collect();
    let people: Vec<DVec3> = match owner {
        Some(o) => {
            let mut q = world.query_filtered::<(&ChildOf, &GlobalTransform), Without<StorySpot>>();
            q.iter(world)
                .filter(|(c, _)| c.parent() == o)
                .map(|(_, g)| g.0.translation)
                .collect()
        }
        None => Vec::new(),
    };
    let mut points: Vec<(DVec3, f64)> = placed
        .iter()
        .map(|(_, s)| (s.at, s.radius as f64))
        .collect();
    points.extend(owner_at.map(|p| (p, 0.4)));
    points.extend(chooser_at.map(|p| (p, 0.35)));
    points.extend(people.iter().map(|p| (*p, 0.25)));

    let yaw = world
        .get::<Transform>(editor.camera)
        .map_or(0.0, |t| heading_of(t.rotation));
    let (right, ahead) = ground_axes(yaw);
    let w = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(w, (w * 0.85).clamp(200.0, 360.0)),
        Sense::click_and_drag(),
    );
    tab.drawn_at.insert("walk plan".into(), rect);
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 6.0, Color32::from_rgb(0x18, 0x19, 0x1c));
    if points.is_empty() {
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "No spots in the scene yet",
            FontId::proportional(13.0),
            theme::TEXT_DIM,
        );
    }
    let origin = points.first().map_or(DVec3::ZERO, |p| p.0);
    let (mut lo, mut hi) = (egui::Vec2::splat(f32::MAX), egui::Vec2::splat(f32::MIN));
    for (q, r) in &points {
        let d = *q - origin;
        let (u, v) = (d.dot(right) as f32, d.dot(ahead) as f32);
        lo = lo.min(Vec2::new(u, v) - Vec2::splat(*r as f32));
        hi = hi.max(Vec2::new(u, v) + Vec2::splat(*r as f32));
    }
    let margin = 0.7;
    let span = (hi - lo + Vec2::splat(2.0 * margin)).max(Vec2::splat(1.0));
    let scale = (rect.width() / span.x)
        .min(rect.height() / span.y)
        .min(90.0);
    let mid_uv = (lo + hi) * 0.5;
    let mid = origin + right * mid_uv.x as f64 + ahead * mid_uv.y as f64;
    let to_screen = |q: DVec3| {
        let d = q - mid;
        Pos2::new(
            rect.center().x + d.dot(right) as f32 * scale,
            rect.center().y - d.dot(ahead) as f32 * scale,
        )
    };
    // A meter grid, for size.
    if scale > 12.0 {
        let grid = Stroke::new(1.0, GRID);
        let mut x = rect.center().x % scale;
        while x < rect.right() {
            p.line_segment(
                [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                grid,
            );
            x += scale;
        }
        let mut y = rect.center().y % scale;
        while y < rect.bottom() {
            p.line_segment(
                [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
                grid,
            );
            y += scale;
        }
    }
    let corner = match choice.as_ref().and_then(SpotChoice::seconds_left) {
        Some(s) => format!("{title} · {} s left", s.ceil() as i32),
        None => format!("{title} · 1 square = 1 m"),
    };
    let g = p.layout_no_wrap(corner, FontId::proportional(11.0), theme::TEXT_DIM);
    let corner = Rect::from_min_size(rect.left_top() + Vec2::new(8.0, 6.0), g.size());
    p.galley(corner.min, g, theme::TEXT_DIM);
    // What is drawn keeps its room; the labels then go where they cover nothing (or least).
    let bounds = rect.shrink(3.0);
    let mut taken = vec![corner.expand(2.0)];
    for q in &people {
        let c = to_screen(*q);
        let r = (0.17 * scale).clamp(2.5, 7.0);
        p.circle_filled(c, r, PERSON);
        taken.push(Rect::from_center_size(c, Vec2::splat(2.0 * r)));
    }
    // The spots, under the speaker and the player; each one's label says its name, its option
    // and a check's odds (live once offered, else with the scene's facts).
    let facts = world
        .get_resource::<StoryFacts>()
        .cloned()
        .unwrap_or_default();
    let settings = world
        .get_resource::<StorySettings>()
        .cloned()
        .unwrap_or_default();
    let offered = run.as_ref().filter(|r| r.node == title);
    let pointer = response.hover_pos();
    let mut over = None;
    let mut labels: Vec<(Pos2, f32, LayoutJob, Color32)> = Vec::new();
    for (i, s) in &placed {
        let o = &options[*i];
        let live_opt = choice.as_ref().and_then(|c| c.options.get(*i));
        let c = to_screen(s.at);
        let r = s.radius * scale;
        let color = if o.fallback { SPOT_COOL } else { SPOT_WARM };
        if pointer.is_some_and(|q| q.distance(c) <= r + 5.0) {
            over = Some(s.entity);
        }
        let lit = live_opt.is_some_and(|l| l.inside)
            || editor.selection.contains(&s.entity)
            || tab.plan_drag.is_some_and(|(e, _)| e == s.entity);
        p.circle_filled(c, r, color.gamma_multiply(0.09));
        if let Some(l) = live_opt.filter(|l| l.progress > 0.0) {
            p.circle_filled(c, r * l.progress, color.gamma_multiply(0.4));
        }
        p.circle_stroke(c, r, Stroke::new(if lit { 2.6 } else { 1.6 }, color));
        taken.push(Rect::from_center_size(c, Vec2::splat(2.0 * r)));
        tab.drawn_at.insert(
            format!("plan spot {}", s.name),
            Rect::from_center_size(c, Vec2::splat(2.0 * r)),
        );
        let mut job = LayoutJob::default();
        job.append(
            &s.name,
            0.0,
            TextFormat::simple(FontId::monospace(11.0), color),
        );
        job.append(
            &short(&o.text, 24),
            6.0,
            TextFormat::simple(FontId::proportional(10.5), theme::TEXT_DIM),
        );
        let odds = offered
            .and_then(|run| {
                run.checks
                    .iter()
                    .find(|k| run.options.get(k.option.wrapping_sub(1)) == Some(&o.text))
            })
            .map(|k| k.chance)
            .or_else(|| {
                let (skill, d) = o.check.as_ref()?;
                Some(static_odds(&declares, &facts, &settings, skill, *d).1)
            });
        if let Some(chance) = odds {
            job.append(
                &format!("🎲 {}", percent(chance)),
                6.0,
                TextFormat::simple(
                    FontId::proportional(10.5),
                    if o.red { CHECK_RED } else { odds_color(chance) },
                ),
            );
        }
        labels.push((c, r, job, color));
    }
    let mut named: Vec<(Pos2, f32, String, Color32)> = Vec::new();
    if let (Some(e), Some(q)) = (owner, owner_at) {
        let c = to_screen(q);
        let r = (0.24 * scale).clamp(4.0, 10.0);
        p.circle_filled(c, r, OWNER);
        taken.push(Rect::from_center_size(c, Vec2::splat(2.0 * r)));
        let name = world
            .get::<Name>(e)
            .map(|n| n.as_str().to_string())
            .unwrap_or_default();
        named.push((c, r, name, OWNER));
    }
    if let (Some(e), Some(q)) = (chooser, chooser_at) {
        let c = to_screen(q);
        let r = (0.2 * scale).clamp(3.5, 8.0);
        p.circle_filled(c, r, NOW);
        taken.push(Rect::from_center_size(c, Vec2::splat(2.0 * r)));
        let who = if world.get::<engine::world::Interactor>(e).is_some() {
            "you".to_string()
        } else {
            world
                .get::<Name>(e)
                .map(|n| n.as_str().to_string())
                .unwrap_or_default()
        };
        named.push((c, r, who, NOW));
    }
    for (c, r, text, color) in named {
        let g = p.layout_no_wrap(text, FontId::proportional(11.5), color);
        let at = place(g.size(), &tries_round(c, r, g.size()), &taken, bounds);
        p.galley(at.min, g, color);
        taken.push(at);
    }
    for (c, r, job, color) in labels {
        let g = p.layout_job(job);
        let size = g.size() + Vec2::new(8.0, 4.0);
        let at = place(size, &tries_round(c, r, size), &taken, bounds);
        // A line to its ring when it had to go further off.
        let from = at.clamp(c);
        if from.distance(c) > r + 6.0 {
            let edge = c + (from - c).normalized() * r;
            p.line_segment([from, edge], Stroke::new(1.0, color.gamma_multiply(0.6)));
        }
        p.rect_filled(at, 3.0, Color32::from_black_alpha(150));
        p.galley(at.min + Vec2::new(4.0, 2.0), g, color);
        taken.push(at);
    }

    // Dragging a spot (before Play): it follows the pointer on the ground; letting go is one
    // undo step. A click selects it.
    if editing {
        if response.drag_started_by(egui::PointerButton::Primary)
            && let Some(e) = over
            && let Some(t) = world.get::<Transform>(e).copied()
        {
            tab.plan_drag = Some((e, t));
            editor.select(Some(e));
        }
        if response.dragged()
            && let (Some((e, _)), Some(q)) = (tab.plan_drag, response.interact_pointer_pos())
            && let Some(now_at) = world_pos(world, e)
        {
            let u = ((q.x - rect.center().x) / scale) as f64;
            let v = ((rect.center().y - q.y) / scale) as f64;
            let mut target = mid + right * u + ahead * v;
            target.y = now_at.y;
            let local = match world
                .get::<ChildOf>(e)
                .and_then(|c| world.get::<GlobalTransform>(c.parent()))
            {
                Some(g) => g.0.inverse().transform_point3(target),
                None => target,
            };
            if let Some(mut t) = world.get_mut::<Transform>(e) {
                t.translation = local;
            }
        }
        if response.drag_stopped()
            && let Some((e, before)) = tab.plan_drag.take()
            && let Some(after) = world.get::<Transform>(e).copied()
            && after != before
            && let (Ok(b), Ok(a)) = (serde_json::to_value(before), serde_json::to_value(after))
        {
            let t = editor::now(world);
            editor.history.record(
                world,
                Command::Component {
                    entity: e,
                    name: "Transform".into(),
                    before: Some(b),
                    after: Some(a),
                },
                t,
            );
        }
        if response.clicked()
            && let Some(e) = over
        {
            editor.select(Some(e));
        }
    } else {
        tab.plan_drag = None;
    }

    // Spots the options name that the scene hasn't got.
    let mut place = None;
    for (k, o) in options.iter().enumerate() {
        let Some(name) = &o.spot else { continue };
        if all.iter().any(|s| &s.name == name) {
            continue;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("⚠ no spot '{name}' in the scene")).color(ERROR));
            if editing
                && ui
                    .small_button("+ Place it")
                    .on_hover_text(match owner {
                        Some(_) => "A StorySpot beside the speaker, as their child (so it goes where they go)",
                        None => "A StorySpot where the scene view looks",
                    })
                    .clicked()
            {
                place = Some((name.clone(), k));
            }
        });
    }
    ui.horizontal(|ui| {
        let b = ui
            .button("👁 View from above")
            .on_hover_text("The scene view looks down on the spots, as the game's view does");
        tab.drawn_at.insert("view from above".into(), b.rect);
        if b.clicked() {
            look_down_on(world, editor, &points, tab.view_aspect);
        }
    });
    if let Some((name, k)) = place {
        let at = match owner {
            Some(_) => DVec3::new(1.2 + 0.9 * k as f64, 0.0, 0.0),
            None => world
                .get::<Transform>(editor.camera)
                .map_or(DVec3::ZERO, |t| {
                    let mut q = t.translation + t.forward().as_dvec3() * 6.0;
                    q.y = 0.0;
                    q
                }),
        };
        place_spot(world, editor, owner, &name, at, 0.6);
    }
    ui.add_space(8.0);
}

/// A [`StorySpot`] named `name` in the scene (one undo step), under `parent` when given (`at`
/// in its space then), selected.
pub fn place_spot(
    world: &mut World,
    editor: &mut Editor,
    parent: Option<Entity>,
    name: &str,
    at: DVec3,
    radius_m: f32,
) -> Entity {
    let mut e = world.spawn((
        InScene,
        SceneOrder::next(),
        Name::new(format!("Spot {name}")),
        Transform::from_translation(at),
        StorySpot {
            name: name.to_string(),
            radius_m,
        },
    ));
    if let Some(p) = parent {
        e.insert(ChildOf(p));
    }
    let id = e.id();
    let saved = scene_ops::save_entity(world, id);
    let t = editor::now(world);
    editor
        .history
        .record(world, Command::Spawned { saved, parent }, t);
    editor.select(Some(id));
    editor.info(t, format!("Placed spot '{name}'"));
    id
}

/// The scene view looks down on `points` (each with room round it) as the game's view from
/// above does: 64 degrees down, keeping its heading.
fn look_down_on(world: &mut World, editor: &Editor, points: &[(DVec3, f64)], aspect: f32) {
    let Some(mut t) = world.get::<Transform>(editor.camera).copied() else {
        return;
    };
    if points.is_empty() {
        return;
    }
    let yaw = heading_of(t.rotation);
    let (right, ahead) = ground_axes(yaw);
    let (mut lo, mut hi) = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
    for (q, _) in points {
        lo = lo.min(*q);
        hi = hi.max(*q);
    }
    let mut mid = (lo + hi) * 0.5;
    mid.y = lo.y;
    let (mut across, mut along) = (0.0f64, 0.0f64);
    for (q, r) in points {
        let d = *q - mid;
        across = across.max(d.dot(right).abs() + r);
        along = along.max(d.dot(ahead).abs() + r);
    }
    let fov = match world.get::<Camera>(editor.camera).map(|c| c.projection) {
        Some(Projection::Perspective { fov_y_deg, .. }) => fov_y_deg,
        _ => 60.0,
    };
    let pitch = -64f32.to_radians();
    let half = (fov.to_radians() as f64 * 0.5).tan();
    let dist = ((along + 1.1) * (-pitch as f64).sin() / half)
        .max((across + 1.1) / (half * aspect.max(0.3) as f64))
        .max(4.0);
    let rotation = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch);
    let at = mid - (rotation * Vec3::NEG_Z).as_dvec3() * dist;
    if let Some(mut cam) = world.get_mut::<EditorCamera>(editor.camera) {
        cam.jump(&mut t, at, yaw, pitch, dist);
    }
    if let Some(mut tr) = world.get_mut::<Transform>(editor.camera) {
        *tr = t;
    }
}

// --------------------------------------------------------------- .yarn in the Scripts tab

/// A `.yarn` file's text colored for the Scripts tab: headers, `---` and `===`, speakers,
/// options and line groups, commands, `{expressions}`, `$facts`, `#tags` and comments.
pub fn highlight_yarn(text: &str, font: &FontId, find: Option<&str>) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    let mut in_body = false;
    let find_bg = Color32::from_rgb(0x5a, 0x4a, 0x10);
    let mut push = |job: &mut LayoutJob, s: &str, color: Color32| {
        if s.is_empty() {
            return;
        }
        match find.filter(|f| !f.is_empty() && s.contains(*f)) {
            Some(f) => {
                let mut rest = s;
                while let Some(i) = rest.find(f) {
                    job.append(&rest[..i], 0.0, TextFormat::simple(font.clone(), color));
                    let mut fmt = TextFormat::simple(font.clone(), color);
                    fmt.background = find_bg;
                    job.append(&rest[i..i + f.len()], 0.0, fmt);
                    rest = &rest[i + f.len()..];
                }
                job.append(rest, 0.0, TextFormat::simple(font.clone(), color));
            }
            None => job.append(s, 0.0, TextFormat::simple(font.clone(), color)),
        }
    };
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let end = &line[body.len()..];
        let t = body.trim_start();
        let indent = &body[..body.len() - t.len()];
        push(&mut job, indent, theme::TEXT);
        if t.starts_with("//") {
            push(&mut job, t, COMMENT);
        } else if t == "---" {
            in_body = true;
            push(&mut job, t, theme::TEXT_DIM);
        } else if t == "===" {
            in_body = false;
            push(&mut job, t, theme::TEXT_DIM);
        } else if !in_body {
            match t.split_once(':') {
                Some((k, v)) => {
                    push(&mut job, k, if k.trim() == "title" { OPTION } else { WHEN });
                    push(&mut job, ":", theme::TEXT_DIM);
                    push(
                        &mut job,
                        v,
                        if k.trim() == "title" {
                            Color32::WHITE
                        } else {
                            theme::TEXT
                        },
                    );
                }
                None => push(&mut job, t, theme::TEXT),
            }
        } else {
            yarn_body_line(&mut job, t, &mut push);
        }
        push(&mut job, end, theme::TEXT);
    }
    job
}

fn yarn_body_line(
    job: &mut LayoutJob,
    t: &str,
    push: &mut impl FnMut(&mut LayoutJob, &str, Color32),
) {
    let (lead, rest, base) = if let Some(r) = t.strip_prefix("->") {
        ("->", r, OPTION)
    } else if let Some(r) = t.strip_prefix("=>") {
        ("=>", r, GROUP_LINE)
    } else {
        ("", t, theme::TEXT)
    };
    push(job, lead, base);
    let mut rest = rest;
    // A speaker before the first ": ".
    if let Some((who, _)) = rest.split_once(": ")
        && !who.trim().is_empty()
        && who.len() <= 40
        && !who.contains(['{', '<', '$', '"', '#'])
    {
        push(job, who, SPEAKER);
        push(job, ":", theme::TEXT_DIM);
        rest = &rest[who.len() + 1..];
    }
    // Commands, {expressions}, $facts and #tags, the rest in the line's color.
    let mut plain_start = 0;
    let b = rest.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let (end, color) = if b[i] == b'<' && b.get(i + 1) == Some(&b'<') {
            (
                rest[i..].find(">>").map_or(rest.len(), |k| i + k + 2),
                COMMAND,
            )
        } else if b[i] == b'{' {
            (rest[i..].find('}').map_or(rest.len(), |k| i + k + 1), FACT)
        } else if b[i] == b'$' {
            let mut e = i + 1;
            while e < b.len() && (b[e].is_ascii_alphanumeric() || b[e] == b'_') {
                e += 1;
            }
            (e, FACT)
        } else if b[i] == b'#' && (i == 0 || b[i - 1] == b' ') {
            let e = rest[i..].find(' ').map_or(rest.len(), |k| i + k);
            (e, COMMENT)
        } else {
            i += 1;
            continue;
        };
        push(job, &rest[plain_start..i], base);
        let inner = &rest[i..end];
        if color == COMMAND {
            // `$facts` inside commands too.
            let mut last = 0;
            let ib = inner.as_bytes();
            let mut k = 0;
            while k < ib.len() {
                if ib[k] == b'$' {
                    push(job, &inner[last..k], COMMAND);
                    let mut e = k + 1;
                    while e < ib.len() && (ib[e].is_ascii_alphanumeric() || ib[e] == b'_') {
                        e += 1;
                    }
                    push(job, &inner[k..e], FACT);
                    last = e;
                    k = e;
                } else {
                    k += 1;
                }
            }
            push(job, &inner[last..], COMMAND);
        } else {
            push(job, inner, color);
        }
        i = end;
        plain_start = end;
    }
    push(job, &rest[plain_start..], base);
}

/// Stop: the conversations ended with the scripts that ran them (the facts and quests go back
/// to the scene's with the rest of its resources).
pub fn reset(world: &mut World) {
    engine_script::spots::reset(world);
    if let Some(mut runs) = world.get_resource_mut::<StoryRuns>() {
        runs.runs.clear();
        runs.version += 1;
    }
    if let Some(mut tab) = world.get_resource_mut::<StoryTab>() {
        tab.talking = None;
        tab.fact_edit = None;
        tab.plan_drag = None;
    }
}

/// The reeve's chase (Round 58, chase.rs): the beasts taken in it and how each stands, the
/// keeper's inquest on a found kill, those attached for the woodmote with their pledges and
/// what the woodmote did, the lord's leave, and what the player knows of the poacher.
fn chase_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::case::hour_words;
    use engine_script::chase::{Chase, fence_now, manner_words};
    let Some(ch) = world.get_resource::<Chase>().cloned() else {
        return;
    };
    let defs = world
        .get_resource::<engine_script::quest_world::StoryWorld>()
        .map(|w| w.chase.clone())
        .unwrap_or_default();
    let Some(c) = defs.chases.first().cloned() else {
        return;
    };
    if ch.kills.is_empty()
        && ch.attachments.is_empty()
        && ch.leaves.is_empty()
        && ch.poaches.is_empty()
        && ch.notes.is_empty()
    {
        return;
    }
    let fence = fence_now(world, &c);
    let saying = !ch.queue.is_empty();
    let who_words = |w: &str| {
        if w == "player" {
            "you".to_string()
        } else {
            w.to_string()
        }
    };
    let beast_words = |kind: &str| {
        c.beasts
            .iter()
            .find(|b| b.kind.eq_ignore_ascii_case(kind))
            .map(|b| b.words.clone())
            .unwrap_or_else(|| format!("a {kind}"))
    };
    ui.add_space(8.0);
    let top = ui.vertical(|ui| heading(ui, "The reeve's chase")).response;
    if tab.scroll_to.as_deref() == Some("chase") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let panel = egui::Frame::new()
        .fill(Color32::from_rgb(0x16, 0x1a, 0x14))
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x6a, 0x7c, 0x3e)))
        .inner_margin(egui::Margin::same(8))
        .corner_radius(4.0);
    panel.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(c.name.clone())
                    .strong()
                    .size(15.0)
                    .color(SPEAKER),
            );
            ui.label(
                RichText::new(format!("{}'s, kept by {}", c.lord, c.keeper)).color(theme::TEXT_DIM),
            );
            if fence {
                ui.label(
                    RichText::new("the fence month: fines doubled")
                        .strong()
                        .color(ODDS_BAD),
                );
            }
            if saying {
                ui.label(RichText::new("(said over heads now)").color(theme::TEXT_DIM));
            }
        });
        let fines = c
            .beasts
            .iter()
            .map(|b| format!("{} {}", b.words, b.fine))
            .collect::<Vec<_>>()
            .join(", ");
        ui.label(
            RichText::new(format!(
                "The woodmote's fines: {fines} chits, doubled for each offence. No one loses \
                 life or limb for venison."
            ))
            .color(theme::TEXT_DIM),
        );
        // The beasts taken, the last few.
        let shown: Vec<_> = ch.kills.iter().rev().take(3).rev().cloned().collect();
        if !shown.is_empty() {
            ui.separator();
            ui.label(
                RichText::new("Taken in the chase")
                    .strong()
                    .size(15.0)
                    .color(SPEAKER),
            );
        }
        for k in shown {
            let (t, col) = match k.state.as_str() {
                "leave" => ("by the lord's leave".to_string(), ODDS_GOOD),
                "fresh" => ("lying where it fell".to_string(), WHEN),
                "seeking" => ("the keeper walking to it".to_string(), WHEN),
                "found" => ("found on the keeper's round".to_string(), SPOT_COOL),
                "taken" => (
                    format!("taken with the manner: {}", manner_words(&k.manner)),
                    ODDS_BAD,
                ),
                "named" => ("named at the inquest".to_string(), ODDS_BAD),
                "unknown" => ("by persons unknown".to_string(), theme::TEXT_DIM),
                s => (s.to_string(), theme::TEXT_DIM),
            };
            ui.horizontal_wrapped(|ui| {
                ui.add_space(10.0);
                ui.label(
                    RichText::new(format!(
                        "{} by {}",
                        beast_words(&k.beast),
                        who_words(&k.who)
                    ))
                    .strong()
                    .color(theme::TEXT),
                );
                ui.label(RichText::new(t).color(col));
                let mut more = format!("at {}", hour_words(k.h.rem_euclid(24.0)));
                if k.fence {
                    more += ", in the fence month";
                }
                if k.carried {
                    more += ", carried off";
                }
                if !k.saw.is_empty() {
                    let saw: Vec<String> = k.saw.iter().map(|s| who_words(s)).collect();
                    more += &format!("; seen by {}", saw.join(", "));
                }
                ui.label(RichText::new(more).color(theme::TEXT_DIM));
            });
        }
        // The inquest on a found kill, the last one.
        if let Some(q) = ch.inquests.last() {
            ui.separator();
            let (t, col) = match q.state.as_str() {
                "set" => (
                    format!("called for {}", hour_words(q.due_h.rem_euclid(24.0))),
                    WHEN,
                ),
                "summoned" | "gathering" => {
                    ("the townships gathering at the kill".to_string(), WHEN)
                }
                "saying" => ("sitting over the kill".to_string(), SPOT_COOL),
                _ if !q.named.is_empty() => (format!("{} named", who_words(&q.named)), ODDS_BAD),
                _ => ("by persons unknown".to_string(), theme::TEXT_DIM),
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("The inquest")
                        .strong()
                        .size(15.0)
                        .color(SPEAKER),
                );
                ui.label(RichText::new(t).strong().color(col));
            });
            if !q.townships.is_empty() {
                let came: Vec<&String> = q
                    .townships
                    .iter()
                    .filter(|t| !q.absent.contains(t))
                    .collect();
                let came: Vec<String> = came.into_iter().cloned().collect();
                ui.label(
                    RichText::new(format!(
                        "The townships called: {}{}",
                        came.join(", "),
                        if came.is_empty() { "none came" } else { "" }
                    ))
                    .color(theme::TEXT),
                );
            }
            if !q.absent.is_empty() {
                ui.label(
                    RichText::new(format!(
                        "Sent nobody: {} (amerced {} chits{})",
                        q.absent.join(", "),
                        c.absent_fine,
                        if q.absent.len() > 1 { " each" } else { "" }
                    ))
                    .color(ODDS_BAD),
                );
            }
            if !q.told.is_empty() {
                let how = match q.told.as_str() {
                    "trail" => "followed the blood trail to their door",
                    "bought" => "bought the venison at their back door",
                    "saw" => "saw it done",
                    s => s,
                };
                ui.label(RichText::new(format!("The player told it: {how}")).color(SPOT_COOL));
            }
            if !q.witnesses.is_empty() {
                let w: Vec<String> = q.witnesses.iter().map(|s| who_words(s)).collect();
                ui.label(
                    RichText::new(format!("Who saw it: {}", w.join(", "))).color(theme::TEXT_DIM),
                );
            }
            if q.state == "done" {
                ui.label(
                    RichText::new(format!("The flesh to {}, the poor of the chase", c.poor))
                        .color(theme::TEXT_DIM),
                );
            }
        }
        // Those attached for the woodmote, the last two.
        let atts: Vec<_> = ch.attachments.iter().rev().take(2).rev().cloned().collect();
        for a in atts {
            ui.separator();
            let (t, col) = match (a.state.as_str(), a.verdict.as_str()) {
                ("pledges", _) => (
                    format!("{} of {} pledges found", a.pledges.len(), a.need),
                    WHEN,
                ),
                ("on_pledges", _) => ("free on pledges till the woodmote".to_string(), SPOT_COOL),
                ("held", _) => ("held in the lockup till the woodmote".to_string(), ODDS_BAD),
                ("summoned" | "gathering", _) => {
                    ("the woodmote gathering under the oak".to_string(), WHEN)
                }
                ("saying", _) => ("before the woodmote".to_string(), SPOT_COOL),
                (_, "amerced") => (
                    format!(
                        "amerced {} chits{}",
                        a.fine,
                        if a.paid {
                            ", paid"
                        } else if a.came {
                            ""
                        } else {
                            ", owed (not come)"
                        }
                    ),
                    ODDS_BAD,
                ),
                (_, "cleared") => ("cleared: the lord's leave".to_string(), ODDS_GOOD),
                (_, "not_proved") => ("not proved".to_string(), ODDS_GOOD),
                (_, "held") => ("could not pay: held".to_string(), ODDS_BAD),
                (s, _) => (s.to_string(), theme::TEXT_DIM),
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("Attached: {}", who_words(&a.who)))
                        .strong()
                        .size(15.0)
                        .color(SPEAKER),
                );
                ui.label(RichText::new(t).strong().color(col));
            });
            let nth = match a.offence {
                1 => "first",
                2 => "second",
                3 => "third",
                _ => "fourth or more",
            };
            ui.label(
                RichText::new(format!(
                    "{}, {nth} offence, by {}; the woodmote at {}",
                    manner_words(&a.how),
                    who_words(&a.by),
                    hour_words(a.court_h.rem_euclid(24.0))
                ))
                .color(theme::TEXT),
            );
            if a.need > 0 || !a.pledges.is_empty() {
                ui.label(
                    RichText::new(format!(
                        "Pledges ({} wanted): {}",
                        a.need,
                        if a.pledges.is_empty() {
                            "nobody yet".to_string()
                        } else {
                            a.pledges.join(", ")
                        }
                    ))
                    .color(if a.pledges.len() >= a.need {
                        ODDS_GOOD
                    } else {
                        theme::TEXT_DIM
                    }),
                );
            }
        }
        // The lord's leave.
        for l in ch.leaves.iter().filter(|l| l.left > 0 || l.used > 0) {
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("The lord's leave")
                        .strong()
                        .size(15.0)
                        .color(SPEAKER),
                );
                ui.label(
                    RichText::new(if l.told {
                        "told to the keeper"
                    } else {
                        "not told to the keeper"
                    })
                    .strong()
                    .color(if l.told { ODDS_GOOD } else { WHEN }),
                );
            });
            ui.label(
                RichText::new(format!(
                    "{} of {} left to take, {} taken",
                    l.left,
                    beast_words(&l.beast),
                    l.used
                ))
                .color(theme::TEXT),
            );
        }
        // The poachers, and what the player knows of them.
        for d in c.poachers.iter() {
            let k = ch.known.get(&d.who).cloned().unwrap_or_default();
            let going = ch
                .poaches
                .iter()
                .rev()
                .find(|p| p.who == d.who)
                .map(|p| p.state.clone())
                .unwrap_or_default();
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("{} poaches", d.who))
                        .strong()
                        .size(15.0)
                        .color(SPEAKER),
                );
                let (t, col) = match going.as_str() {
                    "going" => ("out to the stand now", WHEN),
                    "taken" => ("a beast taken, the trail laid", ODDS_BAD),
                    "home" => ("home with the venison", theme::TEXT_DIM),
                    _ => ("", theme::TEXT_DIM),
                };
                if !t.is_empty() {
                    ui.label(RichText::new(t).strong().color(col));
                }
            });
            ui.label(
                RichText::new(format!(
                    "Every {} days at {}, {} from the stand; sells at {} chits",
                    d.every,
                    hour_words(d.hour),
                    beast_words(&d.beast),
                    d.sells
                ))
                .color(theme::TEXT_DIM),
            );
            let mut knows = Vec::new();
            if k.saw {
                knows.push("saw them at it".to_string());
            }
            if k.trail {
                knows.push("followed the blood trail to their door".to_string());
            }
            if k.bought > 0 {
                knows.push(format!("bought their venison {} times", k.bought));
            }
            if !k.told.is_empty() {
                knows.push(format!("told {}", k.told));
            }
            if !knows.is_empty() {
                ui.label(
                    RichText::new(format!("The player {}", knows.join(", "))).color(SPOT_COOL),
                );
            }
        }
        if !ch.notes.is_empty() {
            ui.separator();
            for n in ch.notes.iter().rev().take(4).rev() {
                ui.label(RichText::new(n).size(11.5).color(theme::TEXT_DIM));
            }
        }
    });
}

/// Strangers (Round 59): where the player has slept, who answers for them, the reeve's court
/// that receives them, the houses that said no or turned them out, and the letter from home.
fn stranger_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::case::hour_words;
    use engine_script::stranger::{FAULTS_OUT, Strangers, THIRD};
    let Some(s) = world.get_resource::<Strangers>().cloned() else {
        return;
    };
    if !s.decided || (!s.stranger && !s.received && s.notes.is_empty()) {
        return;
    }
    let defs = world
        .get_resource::<engine_script::quest_world::StoryWorld>()
        .map(|w| w.strangers.clone())
        .unwrap_or_default();
    let now = engine_script::quest_world::game_hours(world);
    let saying = !s.queue.is_empty() || s.saying;
    ui.add_space(8.0);
    let top = ui
        .vertical(|ui| heading(ui, "A stranger in the Valley"))
        .response;
    if tab.scroll_to.as_deref() == Some("stranger") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let panel = egui::Frame::new()
        .fill(Color32::from_rgb(0x1a, 0x17, 0x12))
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x8c, 0x6e, 0x3a)))
        .inner_margin(egui::Margin::same(8))
        .corner_radius(4.0);
    panel.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            let (t, col) = if s.received {
                ("received: of the Valley".to_string(), ODDS_GOOD)
            } else if !s.host.is_empty() {
                (format!("answered for by {}", s.host), SPOT_COOL)
            } else if s.stranger {
                ("a stranger nobody answers for".to_string(), ODDS_BAD)
            } else {
                ("born here".to_string(), theme::TEXT_DIM)
            };
            ui.label(RichText::new(t).strong().size(15.0).color(col));
            if !s.origin.is_empty() {
                ui.label(
                    RichText::new(format!("came as the {}", s.origin.replace('_', " ")))
                        .color(theme::TEXT_DIM),
                );
            }
            if saying {
                ui.label(RichText::new("(said over heads now)").color(theme::TEXT_DIM));
            }
        });
        ui.label(
            RichText::new(
                "\u{201c}Twa night gest, thrid night agenhine\u{201d}: two nights a guest, the \
                 third night of the household, and the house answers for them.",
            )
            .italics()
            .color(theme::TEXT_DIM),
        );
        // The nights: the roof slept under last, counted toward the third.
        if s.stranger && !s.received {
            ui.separator();
            let roof = if s.nights.host.is_empty() {
                "no roof".to_string()
            } else {
                format!("under {}'s roof", s.nights.host)
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Nights in a row").strong().color(SPEAKER));
                for i in 1..=THIRD {
                    let lit = i <= s.nights.n;
                    let col = if !lit {
                        theme::TEXT_DIM
                    } else if i == THIRD {
                        ODDS_GOOD
                    } else {
                        WHEN
                    };
                    ui.label(
                        RichText::new(if lit { "\u{25cf}" } else { "\u{25cb}" })
                            .size(16.0)
                            .color(col),
                    );
                }
                ui.label(RichText::new(roof).color(theme::TEXT));
            });
            if !s.slept.is_empty() {
                let all = s
                    .slept
                    .iter()
                    .map(|(w, n)| format!("{w} {n}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                ui.label(
                    RichText::new(format!("Every night by roof: {all}")).color(theme::TEXT_DIM),
                );
            }
        }
        // Who answers, and the court.
        if !s.host.is_empty() {
            ui.separator();
            let how = match s.how.as_str() {
                "third_night" => "a third night under their roof",
                "asked" => "asked outright",
                "offered" => "offered it",
                _ => "",
            };
            let kind = defs
                .host(&s.host)
                .map(|h| h.kind.clone())
                .unwrap_or_default();
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(s.host.clone()).strong().color(SPEAKER));
                ui.label(
                    RichText::new(format!("answers for the player ({how}; {kind})"))
                        .color(theme::TEXT),
                );
            });
            if s.received {
                ui.label(
                    RichText::new(format!(
                        "Received at the court by {}, {}",
                        if defs.reeve.is_empty() {
                            "the reeve"
                        } else {
                            &defs.reeve
                        },
                        hour_words(s.received_h.rem_euclid(24.0))
                    ))
                    .color(ODDS_GOOD),
                );
            } else {
                let left = s.court_h - now;
                ui.label(
                    RichText::new(format!(
                        "The reeve's court receives them at the cross {}{}",
                        hour_words(s.court_h.rem_euclid(24.0)),
                        if left > 0.0 {
                            format!(" (in {left:.1} h)")
                        } else {
                            " (now)".to_string()
                        }
                    ))
                    .color(WHEN),
                );
            }
            let marks = (0..FAULTS_OUT)
                .map(|i| if i < s.faults { "\u{25a0}" } else { "\u{25a1}" })
                .collect::<String>();
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Shame on the house").color(theme::TEXT_DIM));
                ui.label(RichText::new(marks).size(14.0).color(if s.faults > 0 {
                    ODDS_BAD
                } else {
                    theme::TEXT_DIM
                }));
                ui.label(
                    RichText::new(format!("{FAULTS_OUT} and the host turns them out"))
                        .color(theme::TEXT_DIM),
                );
            });
        }
        if !s.refused.is_empty() || !s.turned_out.is_empty() {
            ui.separator();
            for r in &s.refused {
                let why = match r.why.as_str() {
                    "stranger" => "doesn't know them yet",
                    "grudge" => "holds a grudge",
                    "distrust" => "has heard too much of them",
                    "refused" => "said no once already",
                    w => w,
                };
                ui.label(
                    RichText::new(format!("{} won't answer for them: {why}", r.who))
                        .color(ODDS_BAD),
                );
            }
            for t in &s.turned_out {
                ui.label(
                    RichText::new(format!("{t} turned them out for shaming the house"))
                        .strong()
                        .color(ODDS_BAD),
                );
            }
        }
        if !s.letter.is_empty() || s.work_h > 0.0 {
            ui.separator();
            if s.work_h > 0.0 {
                let done = now >= s.work_h + engine_script::stranger::WORK_H;
                ui.label(
                    RichText::new(format!(
                        "Working for their keep for {}{}",
                        s.work_for,
                        if done { ": done" } else { "" }
                    ))
                    .color(if done { ODDS_GOOD } else { WHEN }),
                );
            }
            if !s.letter.is_empty() {
                ui.label(
                    RichText::new(format!("The letter from {} opened", s.letter)).color(SPOT_COOL),
                );
            }
        }
        if !s.notes.is_empty() {
            ui.separator();
            for n in s.notes.iter().rev().take(4).rev() {
                ui.label(RichText::new(n).size(11.5).color(theme::TEXT_DIM));
            }
        }
    });
}

/// The toll book (warrant.rs, Round 60): every sale the steward wrote (who sold, who bought,
/// what, who warranted it, whether it was stolen, and who the book names when read back), who
/// would warrant the player's goods now, what the fence holds, and the notes.
/// Fish days (fish.rs): the day of the week and what the table pays, whose each water is
/// (leave to fish the lord's), the catches carried and how fresh, the stick of eels owed, and
/// the kiddle across the common river.
fn fish_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::case::hour_words;
    use engine_script::fish::{Fish, fish_day, fish_words, open_catches, weekday};
    let Some(f) = world.get_resource::<Fish>().cloned() else {
        return;
    };
    let defs = world
        .get_resource::<engine_script::quest_world::StoryWorld>()
        .map(|s| s.fish.clone())
        .unwrap_or_default();
    if defs.is_empty() || (f.catches.is_empty() && f.notes.is_empty()) {
        return;
    }
    let now = engine_script::quest_world::game_hours(world);
    let today = weekday(world);
    let fish_today = fish_day(world);
    let carried = open_catches(world);
    let title = |world: &World, id: &str| {
        world
            .get_resource::<engine_script::quest_world::StoryWorld>()
            .and_then(|s| s.place(id).map(|p| p.title()))
            .unwrap_or_else(|| id.replace('_', " "))
    };
    ui.add_space(8.0);
    let top = ui.vertical(|ui| heading(ui, "Fish days")).response;
    if tab.scroll_to.as_deref() == Some("fish") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let ink = Color32::from_rgb(0xd8, 0xe4, 0xe0);
    let panel = egui::Frame::new()
        .fill(Color32::from_rgb(0x10, 0x18, 0x1a))
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x4a, 0x7a, 0x80)))
        .inner_margin(egui::Margin::same(8))
        .corner_radius(4.0);
    panel.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!("{today}, {}", hour_words(now.rem_euclid(24.0))))
                    .strong()
                    .size(15.0)
                    .color(SPEAKER),
            );
            let buyer = defs.buyers.first();
            let (t, col) = if fish_today {
                let k = buyer.map_or(2.0, |b| if b.fish_day > 0.0 { b.fish_day } else { 2.0 });
                (
                    format!("a fish day: the table takes all it wants at \u{00d7}{k}"),
                    ODDS_GOOD,
                )
            } else {
                (
                    "a meat day: the table takes one".to_string(),
                    theme::TEXT_DIM,
                )
            };
            ui.label(RichText::new(t).color(col));
        });
        ui.label(
            RichText::new(
                "A lord's water fished by leave, the common river anyone's; no fish sold past a \
                 day (London, 1390); every kiddle out of the rivers (Magna Carta, clause 33).",
            )
            .italics()
            .color(theme::TEXT_DIM),
        );
        ui.separator();
        for w in &defs.waters {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new(&w.words).strong().color(ink));
                ui.label(
                    RichText::new(format!("({})", title(world, &w.place))).color(theme::TEXT_DIM),
                );
                if w.kind == "several" {
                    ui.label(
                        RichText::new(format!("{}'s, kept by {}", w.lord, w.keeper)).color(WHEN),
                    );
                    match f.leaves.iter().find(|l| l.water == w.place) {
                        Some(l) => ui.label(
                            RichText::new(format!(
                                "\u{00b7} leave for {:.0} more days",
                                ((l.until_h - now) / 24.0).max(0.0).ceil()
                            ))
                            .color(SPOT_COOL),
                        ),
                        None => ui.label(RichText::new("\u{00b7} no leave").color(ODDS_BAD)),
                    };
                } else {
                    ui.label(RichText::new("common: anyone's").color(ODDS_GOOD));
                }
            });
        }
        let shown: Vec<_> = f.catches.iter().rev().take(6).collect();
        if !shown.is_empty() {
            ui.separator();
            for c in shown {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(
                        RichText::new(hour_words(c.h.rem_euclid(24.0)))
                            .size(11.5)
                            .color(WHEN),
                    );
                    ui.label(
                        RichText::new(format!("{}, {:.1} kg", fish_words(&c.item), c.kg))
                            .strong()
                            .color(ink),
                    );
                    let water = defs
                        .water(&c.water)
                        .map(|w| w.words.clone())
                        .unwrap_or_else(|| "no one's water".into());
                    ui.label(RichText::new(format!("from {water}")).color(theme::TEXT_DIM));
                    if !c.seen_by.is_empty() {
                        ui.label(
                            RichText::new(format!("\u{00b7} seen by {}", c.seen_by))
                                .color(ODDS_BAD),
                        );
                    } else if c.leave {
                        ui.label(RichText::new("\u{00b7} by leave").color(SPOT_COOL));
                    }
                    let (t, col) = if !c.sold_to.is_empty() {
                        (format!("sold to {} for {}", c.sold_to, c.price), ODDS_GOOD)
                    } else if !c.given_to.is_empty() {
                        (format!("given to {}", c.given_to), WHEN)
                    } else if !carried.iter().any(|x| x.id == c.id) {
                        ("gone from the pack".to_string(), theme::TEXT_DIM)
                    } else if now - c.h <= defs.keeps() {
                        (
                            format!("fresh, {:.0} h left", (defs.keeps() - (now - c.h)).max(0.0)),
                            ODDS_GOOD,
                        )
                    } else {
                        ("stale: nobody will buy it".to_string(), ODDS_BAD)
                    };
                    ui.label(RichText::new(format!("\u{00b7} {t}")).color(col));
                });
            }
        }
        if !defs.rents.is_empty() || !defs.kiddles.is_empty() {
            ui.separator();
        }
        for (def, r) in defs
            .rents
            .iter()
            .filter_map(|d| f.rents.iter().find(|r| r.payer == d.payer).map(|r| (d, r)))
        {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new(&def.payer).strong().color(ink));
                ui.label(
                    RichText::new(format!("owes {} {}:", def.lord, def.words))
                        .color(theme::TEXT_DIM),
                );
                ui.label(
                    RichText::new(format!("{} of {}", r.has.min(def.count), def.count))
                        .strong()
                        .color(if r.has >= def.count { ODDS_GOOD } else { WHEN }),
                );
                let (t, col) = if r.paid {
                    ("made up".to_string(), ODDS_GOOD)
                } else if r.short {
                    (format!("short on {}, amerced", def.due_day), ODDS_BAD)
                } else {
                    (
                        format!("due {} {}", def.due_day, hour_words(def.due_hour)),
                        theme::TEXT_DIM,
                    )
                };
                ui.label(RichText::new(format!("\u{00b7} {t}")).color(col));
                if r.given > 0 {
                    ui.label(
                        RichText::new(format!("\u{00b7} {} brought by the player", r.given))
                            .color(SPOT_COOL),
                    );
                }
            });
        }
        for (def, k) in defs.kiddles.iter().filter_map(|d| {
            f.kiddles
                .iter()
                .find(|k| k.place == d.place)
                .map(|k| (d, k))
        }) {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new(&def.words).strong().color(ink));
                let (t, col) = match (k.standing, k.found, k.how.as_str()) {
                    (true, _, "share") => (
                        format!(
                            "standing: the player keeps quiet for {}'s share",
                            def.builder
                        ),
                        ODDS_BAD,
                    ),
                    (true, true, _) => (format!("found: {}'s stakes", def.builder), WHEN),
                    (true, false, _) => (
                        "standing, unfound: the river below it is empty".to_string(),
                        ODDS_BAD,
                    ),
                    (false, _, "told") => (
                        format!("pulled on the reeve's word, {} amerced", def.builder),
                        ODDS_GOOD,
                    ),
                    (false, _, "builder") => (
                        format!("pulled by {}, the stick made up", def.builder),
                        ODDS_GOOD,
                    ),
                    _ => ("pulled out by the player".to_string(), ODDS_GOOD),
                };
                ui.label(RichText::new(format!("\u{00b7} {t}")).color(col));
            });
        }
        if !f.notes.is_empty() {
            ui.separator();
            for n in f.notes.iter().rev().take(4).rev() {
                ui.label(RichText::new(n).size(11.5).color(theme::TEXT_DIM));
            }
        }
    });
}

fn bones_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::bones::Bones;
    use engine_script::case::hour_words;
    let Some(b) = world.get_resource::<Bones>().cloned() else {
        return;
    };
    let defs = world
        .get_resource::<engine_script::quest_world::StoryWorld>()
        .map(|s| s.bones.clone())
        .unwrap_or_default();
    if defs.is_empty() || (b.games.is_empty() && b.notes.is_empty()) {
        return;
    }
    let now = engine_script::quest_world::game_hours(world);
    let in_pillory = |world: &World, who: &str| engine_script::fair::in_pillory(world, who);
    ui.add_space(8.0);
    let top = ui.vertical(|ui| heading(ui, "Bones")).response;
    if tab.scroll_to.as_deref() == Some("bones") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let ink = Color32::from_rgb(0xe6, 0xdc, 0xc8);
    let bone = Color32::from_rgb(0xe8, 0xe0, 0xcc);
    let panel = egui::Frame::new()
        .fill(Color32::from_rgb(0x1a, 0x14, 0x10))
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x8a, 0x6a, 0x40)))
        .inner_margin(egui::Margin::same(8))
        .corner_radius(4.0);
    panel.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "The book of games, {}",
                    hour_words(now.rem_euclid(24.0))
                ))
                .strong()
                .size(15.0)
                .color(SPEAKER),
            );
            ui.label(RichText::new(format!("{} played", b.games.len())).color(theme::TEXT_DIM));
        });
        ui.label(
            RichText::new(format!(
                "{} lost in a row to one player is talked about; dice taken are thrown {} times \
                 each, and a die that shows a one {} times (a fair one about {}) is thrown \
                 again, false if it does it twice. The pillory three days with the dice round \
                 the neck (London, 1382).",
                defs.runs(),
                defs.tries(),
                defs.false_at(),
                defs.tries() / 6
            ))
            .italics()
            .color(theme::TEXT_DIM),
        );
        ui.separator();
        for g in b.games.iter().rev().take(6) {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    RichText::new(hour_words(g.h.rem_euclid(24.0)))
                        .size(11.5)
                        .color(WHEN),
                );
                let (t, col) = if g.won {
                    (format!("won {} off {}", g.stake, g.with), ODDS_GOOD)
                } else {
                    (format!("lost {} to {}", g.stake, g.with), ODDS_BAD)
                };
                ui.label(RichText::new(t).strong().color(col));
                let at = if g.words.is_empty() {
                    &g.table
                } else {
                    &g.words
                };
                ui.label(RichText::new(format!("at {at}")).color(theme::TEXT_DIM));
                if g.crooked {
                    ui.label(RichText::new("\u{00b7} false dice").color(ODDS_BAD));
                }
                if !g.brought_by.is_empty() {
                    ui.label(
                        RichText::new(format!("\u{00b7} brought by {}", g.brought_by)).color(WHEN),
                    );
                }
                if g.servant {
                    ui.label(
                        RichText::new(format!("\u{00b7} in {}'s hours", defs.servants.master))
                            .color(WHEN),
                    );
                }
                if g.paid_back {
                    ui.label(RichText::new("\u{00b7} paid back").color(SPOT_COOL));
                }
            });
        }
        for r in &b.runs {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    RichText::new(format!("{} straight to {r}", defs.runs()))
                        .strong()
                        .color(ink),
                );
                let lost: u64 = b
                    .games
                    .iter()
                    .filter(|g| g.with == *r && !g.won)
                    .map(|g| g.stake)
                    .sum();
                ui.label(RichText::new(format!("\u{00b7} {lost} chits lost")).color(ODDS_BAD));
            });
        }
        for x in &b.dicers {
            if x.trial.is_none() && !x.refused && !x.taken {
                continue;
            }
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    RichText::new(format!("{}'s dice", x.who))
                        .strong()
                        .color(ink),
                );
                let (t, col) = match (x.how.as_str(), x.refused) {
                    ("seized", _) => (format!("taken off the table by {}", x.held_by), WHEN),
                    ("lifted", _) => ("lifted by the player".to_string(), WHEN),
                    ("shown", _) => ("shown to the player".to_string(), ODDS_GOOD),
                    (_, true) => ("won't let the player see them".to_string(), ODDS_BAD),
                    _ => (String::new(), theme::TEXT_DIM),
                };
                if !t.is_empty() {
                    ui.label(RichText::new(format!("\u{00b7} {t}")).color(col));
                }
            });
            if let Some(t) = &x.trial {
                ui.label(
                    RichText::new(format!(
                        "thrown {} times each by {}: the ones each showed",
                        t.n,
                        if t.by == "you" || t.by == engine_script::case::PLAYER {
                            "the player".to_string()
                        } else {
                            t.by.clone()
                        }
                    ))
                    .size(11.5)
                    .color(theme::TEXT_DIM),
                );
                // Six dice: a bar for each die's ones, the false line across them.
                let w = ui.available_width().min(330.0);
                let h = 74.0;
                let (rect, _) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
                let p = ui.painter_at(rect);
                let n = t.n.max(1) as f32;
                let cell = w / 6.0;
                let base = rect.bottom() - 16.0;
                let tall = h - 26.0;
                let line_y = base - tall * defs.false_at() as f32 / n;
                for (i, ones) in t.ones.iter().enumerate() {
                    let x0 = rect.left() + cell * i as f32 + 6.0;
                    let x1 = x0 + cell - 12.0;
                    let top = base - tall * (*ones as f32 / n);
                    let bad = t.false_die == Some(i);
                    let fill = if bad { ODDS_BAD } else { bone };
                    p.rect_filled(
                        egui::Rect::from_min_max(egui::pos2(x0, top), egui::pos2(x1, base)),
                        2.0,
                        fill,
                    );
                    p.text(
                        egui::pos2((x0 + x1) / 2.0, top - 2.0),
                        egui::Align2::CENTER_BOTTOM,
                        format!("{ones}"),
                        egui::FontId::proportional(12.0),
                        if bad { ODDS_BAD } else { ink },
                    );
                    p.text(
                        egui::pos2((x0 + x1) / 2.0, base + 2.0),
                        egui::Align2::CENTER_TOP,
                        format!("die {}", i + 1),
                        egui::FontId::proportional(10.5),
                        theme::TEXT_DIM,
                    );
                }
                p.line_segment(
                    [
                        egui::pos2(rect.left(), line_y),
                        egui::pos2(rect.left() + w, line_y),
                    ],
                    egui::Stroke::new(1.0, WHEN),
                );
                let verdict = match t.false_die {
                    Some(i) => (
                        format!(
                            "false: die {} showed a one {} times in {}, and {} thrown again",
                            i + 1,
                            t.ones[i],
                            t.n,
                            t.again
                        ),
                        ODDS_BAD,
                    ),
                    None => ("fair: no die stands out".to_string(), ODDS_GOOD),
                };
                ui.label(RichText::new(verdict.0).strong().color(verdict.1));
            }
            if x.charged || x.heard {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if x.heard {
                        ui.label(
                            RichText::new(format!(
                                "sentenced: {} chits paid back to the player",
                                x.paid_back
                            ))
                            .color(ODDS_GOOD),
                        );
                        let left = x.pillory_left;
                        let t = if in_pillory(world, &x.who) {
                            format!(
                                "in the pillory now, the dice round their neck ({left} more days)"
                            )
                        } else if left > 0 {
                            format!("the pillory {left} more days")
                        } else {
                            "the pillory served".to_string()
                        };
                        ui.label(RichText::new(format!("\u{00b7} {t}")).color(WHEN));
                        if x.barred_until > now {
                            ui.label(
                                RichText::new(format!(
                                    "\u{00b7} barred from the tables {:.0} days",
                                    ((x.barred_until - now) / 24.0).ceil()
                                ))
                                .color(ODDS_BAD),
                            );
                        }
                    } else {
                        ui.label(
                            RichText::new(format!(
                                "charged: the reeve's court at the cross, {}",
                                hour_words(x.court_h.rem_euclid(24.0))
                            ))
                            .color(WHEN),
                        );
                    }
                });
            }
        }
        if let Some(br) = &b.brought {
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new(&br.taker).strong().color(ink));
                ui.label(
                    RichText::new(format!(
                        "brought the player to {}'s table and stood a first stake",
                        br.dicer
                    ))
                    .color(theme::TEXT_DIM),
                );
                if br.named {
                    ui.label(RichText::new("\u{00b7} named at the court").color(ODDS_GOOD));
                }
            });
        }
        if b.master_heard {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new(&defs.servants.master).strong().color(ink));
                ui.label(
                    RichText::new("heard the player was at the bones in working hours")
                        .color(theme::TEXT_DIM),
                );
                let (t, col) = if b.master_twice {
                    ("again, after a promise", ODDS_BAD)
                } else if b.promised {
                    ("promised: not in their hours", ODDS_GOOD)
                } else {
                    ("wants a word", WHEN)
                };
                ui.label(RichText::new(format!("\u{00b7} {t}")).color(col));
            });
        }
        if !b.notes.is_empty() {
            ui.separator();
            for n in b.notes.iter().rev().take(4).rev() {
                ui.label(RichText::new(n).size(11.5).color(theme::TEXT_DIM));
            }
        }
    });
}

/// The state colour of a wound (unhurt, scratch, injured, crippled, severed).
fn wound_colour(state: &str) -> Color32 {
    match state {
        "scratch" => Color32::from_rgb(0xd8, 0xc2, 0x5a),
        "injured" => Color32::from_rgb(0xe8, 0x8c, 0x3c),
        "crippled" => Color32::from_rgb(0xd8, 0x3c, 0x3c),
        "severed" => Color32::from_rgb(0x12, 0x0c, 0x0c),
        _ => Color32::from_rgb(0x30, 0x33, 0x36),
    }
}

/// A body seen from the front, each of the RPG's sixteen parts coloured by its wound (the
/// figure's left on the viewer's right), a drop by a part that bleeds, a bar by a locked joint.
fn wound_body(ui: &mut egui::Ui, hurts: &[engine_script::wounds::Hurt], name: &str, h: f32) {
    let u = h / 16.0;
    let w = (6.4 * u).max(78.0);
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, h + 16.0), Sense::hover());
    let painter = ui.painter_at(r);
    let cx = r.center().x;
    let top = r.top();
    let at = |x0: f32, y0: f32, x1: f32, y1: f32| {
        Rect::from_min_max(
            Pos2::new(cx + x0 * u, top + y0 * u),
            Pos2::new(cx + x1 * u, top + y1 * u),
        )
    };
    let find = |zone: &str| hurts.iter().find(|x| x.zone == zone);
    let edge = Color32::from_rgb(0x6a, 0x6e, 0x72);
    let part = |zone: &str, rect: Rect| {
        let hurt = find(zone);
        let state = hurt.map_or("", |x| x.state.as_str());
        painter.rect_filled(rect, 0.35 * u, wound_colour(state));
        let stroke = if state == "severed" {
            Stroke::new(1.5, Color32::from_rgb(0xd8, 0x3c, 0x3c))
        } else {
            Stroke::new(1.0, edge)
        };
        painter.rect_stroke(rect, 0.35 * u, stroke, StrokeKind::Inside);
        if let Some(x) = hurt {
            if x.bleeding && !x.dressed {
                painter.circle_filled(
                    Pos2::new(rect.center().x, rect.bottom() + 0.35 * u),
                    0.28 * u,
                    Color32::from_rgb(0xff, 0x40, 0x40),
                );
            }
            if x.locked {
                painter.line_segment(
                    [rect.left_center(), rect.right_center()],
                    Stroke::new(3.0, Color32::WHITE),
                );
            }
        }
    };
    // The figure's right is on the viewer's left.
    part("neck", at(-0.35, 2.05, 0.35, 2.75));
    part("chest", at(-1.3, 2.75, 1.3, 5.4));
    part("belly", at(-1.1, 5.45, 1.1, 7.6));
    for (side, s) in [("right", -1.0f32), ("left", 1.0f32)] {
        let x = |a: f32, b: f32| if s < 0.0 { (-b, -a) } else { (a, b) };
        let (a, b) = x(1.4, 2.1);
        part(&format!("{side} upper arm"), at(a, 2.8, b, 5.0));
        let (a, b) = x(1.55, 2.3);
        part(&format!("{side} forearm"), at(a, 5.1, b, 7.3));
        let (a, b) = x(1.6, 2.45);
        part(&format!("{side} hand"), at(a, 7.4, b, 8.3));
        let (a, b) = x(0.1, 1.1);
        part(&format!("{side} thigh"), at(a, 7.7, b, 10.1));
        let (a, b) = x(0.15, 1.05);
        part(&format!("{side} knee"), at(a, 10.2, b, 11.4));
        let (a, b) = x(0.25, 0.95);
        part(&format!("{side} shin"), at(a, 11.5, b, 14.8));
    }
    let head = find("head");
    let hs = head.map_or("", |x| x.state.as_str());
    let c = Pos2::new(cx, top + 1.1 * u);
    painter.circle_filled(c, 0.9 * u, wound_colour(hs));
    painter.circle_stroke(c, 0.9 * u, Stroke::new(1.0, edge));
    painter.text(
        Pos2::new(cx, r.bottom() - 7.0),
        Align2::CENTER_CENTER,
        name,
        egui::FontId::proportional(11.5),
        theme::TEXT_DIM,
    );
}

/// Wounds before the reeve, wear at the anvil (Round 64, wounds.rs): the healer's look at the
/// player's wounds on a body, each fray (who struck first, what each took, the court's
/// judgement, held till out of danger), and the smith's book.
fn wounds_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::case::hour_words;
    use engine_script::wounds::{Wounds, days_words, hurts_words};
    let Some(s) = world.get_resource::<Wounds>().cloned() else {
        return;
    };
    let defs = world
        .get_resource::<engine_script::quest_world::StoryWorld>()
        .map(|w| w.wounds.clone())
        .unwrap_or_default();
    if defs.is_empty()
        || (s.look.is_none() && s.frays.is_empty() && s.anvil.is_none() && s.mends.is_empty())
    {
        return;
    }
    let now = engine_script::quest_world::game_hours(world);
    ui.add_space(8.0);
    let top = ui
        .vertical(|ui| heading(ui, "Wounds and the anvil"))
        .response;
    if tab.scroll_to.as_deref() == Some("wounds") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let ink = Color32::from_rgb(0xe6, 0xdc, 0xc8);
    let blood = Color32::from_rgb(0xd8, 0x4a, 0x4a);
    let when = |h: f64| {
        let d = (now / 24.0).floor() - (h / 24.0).floor();
        let day = match d as i64 {
            i64::MIN..=0 => String::new(),
            1 => "yesterday ".to_string(),
            n => format!("{n} days ago "),
        };
        format!("{day}{}", hour_words(h.rem_euclid(24.0)))
    };
    let frame = |fill: Color32, edge: Color32| {
        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, edge))
            .inner_margin(egui::Margin::same(8))
            .corner_radius(4.0)
    };
    let key = |ui: &mut egui::Ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (st, word) in [
                ("scratch", "scratch"),
                ("injured", "injured"),
                ("crippled", "crippled"),
                ("severed", "cut off"),
            ] {
                ui.label(RichText::new("\u{25a0}").color(if st == "severed" {
                    blood
                } else {
                    wound_colour(st)
                }));
                ui.label(RichText::new(word).size(11.0).color(theme::TEXT_DIM));
            }
            ui.label(RichText::new("\u{25cf} bleeding").size(11.0).color(blood));
        });
    };
    // The healer's look.
    if let Some(l) = s.look.as_ref() {
        frame(
            Color32::from_rgb(0x12, 0x18, 0x12),
            Color32::from_rgb(0x5a, 0x7a, 0x48),
        )
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("{} looked at your wounds", l.healer))
                        .strong()
                        .size(15.0)
                        .color(SPEAKER),
                );
                ui.label(RichText::new(when(l.h)).size(11.5).color(WHEN));
            });
            ui.horizontal(|ui| {
                wound_body(ui, &l.hurts, "you", 220.0);
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    if l.hurts.is_empty() {
                        ui.label(RichText::new("Nothing open.").color(theme::TEXT_DIM));
                    }
                    for x in &l.hurts {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            ui.label(RichText::new("\u{25a0}").color(wound_colour(&x.state)));
                            ui.label(RichText::new(&x.zone).strong().color(ink));
                            let how = if x.how.is_empty() { "wound" } else { &x.how };
                            ui.label(
                                RichText::new(format!("{} {how}", x.state))
                                    .size(11.5)
                                    .color(wound_colour(&x.state)),
                            );
                            if !x.by.is_empty() {
                                ui.label(
                                    RichText::new(format!("from {}", x.by))
                                        .size(11.5)
                                        .color(theme::TEXT_DIM),
                                );
                            }
                            if x.bleeding && !x.dressed {
                                ui.label(RichText::new("bleeding").size(11.5).color(blood));
                            } else if x.dressed {
                                ui.label(RichText::new("bound").size(11.5).color(SPOT_COOL));
                            }
                        });
                    }
                    ui.add_space(4.0);
                    let mut terms = Vec::new();
                    if l.price > 0 {
                        terms.push(format!("close {} chits", l.price));
                    }
                    if l.hurts.iter().any(|x| x.bleeding && !x.dressed) {
                        terms.push(format!("bind {}", defs.bind()));
                    }
                    if l.scars > 0 {
                        terms.push(format!(
                            "scars {} \u{00d7} {}",
                            l.scars,
                            engine_script::wounds::SCAR_CHITS
                        ));
                    }
                    terms.push(format!("has {}", l.have));
                    ui.label(RichText::new(terms.join(" \u{00b7} ")).color(theme::TEXT_DIM));
                    key(ui);
                });
            });
        });
        ui.add_space(6.0);
    }
    // The frays, newest first.
    let shown: Vec<_> = s
        .frays
        .iter()
        .rev()
        .filter(|f| f.closed && f.wounded() && !f.died)
        .take(2)
        .cloned()
        .collect();
    for f in shown {
        frame(
            Color32::from_rgb(0x1a, 0x12, 0x10),
            Color32::from_rgb(0x8a, 0x48, 0x3c),
        )
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("A fray with {}", f.other))
                        .strong()
                        .size(15.0)
                        .color(SPEAKER),
                );
                ui.label(RichText::new(when(f.from_h)).size(11.5).color(WHEN));
                let first = if f.me_first() {
                    "you struck first".to_string()
                } else {
                    format!("{} struck first", f.other)
                };
                ui.label(
                    RichText::new(format!("\u{00b7} {first}"))
                        .strong()
                        .color(blood),
                );
                ui.label(
                    RichText::new(format!("\u{00b7} blows {} / {}", f.blows_me, f.blows_them))
                        .color(theme::TEXT_DIM),
                );
            });
            ui.horizontal(|ui| {
                wound_body(ui, &f.on_me, "you", 170.0);
                wound_body(ui, &f.on_them, &f.other, 170.0);
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    let took = |hurts: &[engine_script::wounds::Hurt]| {
                        if hurts.is_empty() {
                            "nothing".to_string()
                        } else {
                            hurts_words(hurts, "the").to_lowercase()
                        }
                    };
                    ui.label(RichText::new(format!("You took {}.", took(&f.on_me))).color(ink));
                    ui.label(
                        RichText::new(format!("{} took {}.", f.other, took(&f.on_them))).color(ink),
                    );
                    if f.harder() {
                        ui.label(
                            RichText::new("struck back harder than they were struck (1287)")
                                .italics()
                                .color(WHEN),
                        );
                    }
                    let (t, col) = if f.dropped {
                        ("let lie: you didn't come".to_string(), theme::TEXT_DIM)
                    } else if f.heard {
                        ("heard at the noon court".to_string(), ODDS_GOOD)
                    } else if f.complaint == engine_script::case::PLAYER {
                        (
                            format!("you went to the reeve: court {}", when(f.court_h)),
                            WHEN,
                        )
                    } else if !f.complaint.is_empty() {
                        (
                            format!("{} went to the reeve: court {}", f.other, when(f.court_h)),
                            WHEN,
                        )
                    } else if f.let_lie {
                        (format!("{} let it lie", f.other), theme::TEXT_DIM)
                    } else {
                        ("not taken to the reeve".to_string(), theme::TEXT_DIM)
                    };
                    ui.label(RichText::new(t).strong().color(col));
                    if let Some(h) = f.them_healed_h {
                        ui.label(
                            RichText::new(format!("{} closed by the healer {}", f.other, when(h)))
                                .size(11.5)
                                .color(SPOT_COOL),
                        );
                    }
                });
            });
            if let Some(j) = f.judgement.as_ref() {
                ui.separator();
                let line = |ui: &mut egui::Ui,
                            who: &str,
                            bot: u64,
                            leech: u64,
                            days: u64,
                            wage: u64,
                            col: Color32| {
                    if bot + leech + wage == 0 {
                        return;
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(RichText::new(who).strong().color(col));
                        ui.label(
                            RichText::new(format!(
                                "bot {bot} \u{00b7} healer {leech}{} = {}",
                                days_words(days, wage).replace(", ", " \u{00b7} "),
                                bot + leech + wage
                            ))
                            .color(ink),
                        );
                    });
                };
                line(
                    ui,
                    &format!("{} pays you", f.other),
                    j.bot_to_me,
                    j.leech_to_me,
                    j.days_to_me,
                    j.wage_to_me,
                    ODDS_GOOD,
                );
                line(
                    ui,
                    &format!("You pay {}", f.other),
                    j.bot_from_me,
                    j.leech_from_me,
                    j.days_from_me,
                    j.wage_from_me,
                    ODDS_BAD,
                );
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let mut bits = Vec::new();
                    if j.mercy_them > 0 {
                        bits.push(format!("{} in mercy {}", f.other, j.mercy_them));
                    }
                    if j.mercy_me > 0 {
                        bits.push(format!("you in mercy {}", j.mercy_me));
                    }
                    if j.got > 0 {
                        bits.push(format!("you got {}", j.got));
                    }
                    if j.paid > 0 {
                        bits.push(format!("you paid {}", j.paid));
                    }
                    if j.owed > 0 && !j.settled {
                        bits.push(format!("{} owed", j.owed));
                    }
                    ui.label(RichText::new(bits.join(" \u{00b7} ")).color(theme::TEXT_DIM));
                });
                if f.held || f.pledge > 0 {
                    let who = if f.held {
                        format!("{} held", f.other)
                    } else {
                        format!("your pledge of {}", f.pledge)
                    };
                    let (t, col) = match f.out_h {
                        Some(h) => (format!("{who}: sworn out of danger {}", when(h)), ODDS_GOOD),
                        None if f.out_court_h > 0.0 => (
                            format!("{who}: to be sworn out of danger {}", when(f.out_court_h)),
                            WHEN,
                        ),
                        None => (format!("{who} till the wounded is out of danger"), blood),
                    };
                    ui.label(RichText::new(t).strong().color(col));
                }
            }
        });
        ui.add_space(6.0);
    }
    // The smith.
    if s.anvil.is_some() || !s.mends.is_empty() {
        let smith = defs
            .smiths
            .first()
            .map(|x| x.who.clone())
            .unwrap_or_default();
        frame(
            Color32::from_rgb(0x16, 0x14, 0x12),
            Color32::from_rgb(0x8a, 0x78, 0x5a),
        )
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("{smith}'s book"))
                        .strong()
                        .size(15.0)
                        .color(SPEAKER),
                );
                let n = s.mends.len();
                ui.label(RichText::new(format!("{n} mended",)).color(theme::TEXT_DIM));
                if !s.broke.is_empty() {
                    ui.label(
                        RichText::new(format!("\u{00b7} {} broken", s.broke.len())).color(blood),
                    );
                }
            });
            ui.label(
                RichText::new("A tenth of its worth to make it whole, broken or battered.")
                    .italics()
                    .color(theme::TEXT_DIM),
            );
            if let Some(a) = s.anvil.as_ref() {
                for x in &a.worn {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let (r, _) = ui.allocate_exact_size(Vec2::new(90.0, 10.0), Sense::hover());
                        let p = ui.painter();
                        p.rect_filled(r, 3.0, Color32::from_rgb(0x2a, 0x2a, 0x2a));
                        let c = x.condition.clamp(0.0, 1.0) as f32;
                        let col = if c <= 0.0 {
                            blood
                        } else if c < 0.5 {
                            WHEN
                        } else {
                            ODDS_GOOD
                        };
                        let mut fill = r;
                        fill.set_width((r.width() * c).max(2.0));
                        p.rect_filled(fill, 3.0, col);
                        ui.label(RichText::new(&x.name).strong().color(ink));
                        let word = if x.broke() {
                            "broken".to_string()
                        } else {
                            x.word.to_lowercase()
                        };
                        ui.label(
                            RichText::new(format!("{word} \u{00b7} {} chits", x.price))
                                .size(11.5)
                                .color(col),
                        );
                    });
                }
                if a.worn.is_empty() {
                    ui.label(RichText::new("Nothing wants the hammer.").color(theme::TEXT_DIM));
                }
            }
            if !s.mends.is_empty() {
                ui.separator();
                for m in s.mends.iter().rev().take(5) {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(RichText::new(when(m.h)).size(11.5).color(WHEN));
                        ui.label(RichText::new(&m.name).strong().color(ink));
                        let was = if m.before <= 0.0 {
                            "was broken".to_string()
                        } else {
                            format!("was at {}%", (m.before * 100.0).round())
                        };
                        ui.label(
                            RichText::new(format!("{was}, made whole \u{00b7} {} chits", m.price))
                                .color(ODDS_GOOD),
                        );
                    });
                }
            }
        });
    }
}

/// Armed in the market, what folk notice, the view of arms (Round 65, arms.rs): the market's
/// rule now (open, in the square, what the player goes armed with, the host), each time the
/// watch took arms and what the court made of it, what is left with a host, what folk said of
/// the player, and the view's roll.
fn arms_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::arms::{Arms, Piece};
    use engine_script::case::hour_words;
    let Some(s) = world.get_resource::<Arms>().cloned() else {
        return;
    };
    let defs = world
        .get_resource::<engine_script::quest_world::StoryWorld>()
        .map(|w| w.arms.clone())
        .unwrap_or_default();
    if defs.is_empty()
        || (s.seized.is_empty()
            && s.views.is_empty()
            && s.noticed.is_empty()
            && s.left.is_empty()
            && s.warned_day < 0
            && s.lodged.is_empty())
    {
        return;
    }
    let now = engine_script::quest_world::game_hours(world);
    let today = (now / 24.0).floor() as i64;
    let open = engine_script::arms::market_open(world);
    let in_square = engine_script::arms::in_square(world);
    let armed = engine_script::arms::armed(world);
    let excused = engine_script::arms::excused(world);
    let host = engine_script::arms::host_now(world);
    ui.add_space(8.0);
    let top = ui
        .vertical(|ui| heading(ui, "Arms at the market, and the view"))
        .response;
    if tab.scroll_to.as_deref() == Some("arms") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let ink = Color32::from_rgb(0xe6, 0xdc, 0xc8);
    let blood = Color32::from_rgb(0xd8, 0x4a, 0x4a);
    let steel = Color32::from_rgb(0xa8, 0xb8, 0xc8);
    let when = |h: f64| {
        let d = (now / 24.0).floor() - (h / 24.0).floor();
        let day = match d as i64 {
            i64::MIN..=0 => String::new(),
            1 => "yesterday ".to_string(),
            n => format!("{n} days ago "),
        };
        format!("{day}{}", hour_words(h.rem_euclid(24.0)))
    };
    let frame = |fill: Color32, edge: Color32| {
        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, edge))
            .inner_margin(egui::Margin::same(8))
            .corner_radius(4.0)
    };
    let pill = |ui: &mut egui::Ui, text: &str, col: Color32| {
        egui::Frame::new()
            .fill(col.gamma_multiply(0.18))
            .stroke(egui::Stroke::new(1.0, col))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .corner_radius(8.0)
            .show(ui, |ui| {
                // Never squeezed into a column at a row's end: it wraps to the next row whole.
                ui.add(
                    egui::Label::new(RichText::new(text).size(11.5).strong().color(col))
                        .wrap_mode(egui::TextWrapMode::Extend),
                );
            });
    };
    let piece_row = |ui: &mut egui::Ui, p: &Piece| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (r, _) = ui.allocate_exact_size(Vec2::new(70.0, 9.0), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(r, 3.0, Color32::from_rgb(0x2a, 0x2a, 0x2a));
            let c = p.condition.clamp(0.0, 1.0) as f32;
            let col = if c <= 0.0 {
                blood
            } else if c < 0.5 {
                WHEN
            } else {
                ODDS_GOOD
            };
            let mut fill = r;
            fill.set_width((r.width() * c).max(2.0));
            painter.rect_filled(fill, 3.0, col);
            ui.label(RichText::new(&p.name).strong().color(ink));
            let word = p.word();
            let what = match (p.kind.as_str(), p.heavy) {
                ("armour", true) => "iron on the body",
                ("armour", false) => "armour",
                ("shield", _) => "shield",
                _ => "weapon",
            };
            let mut bits = vec![what.to_string(), format!("{} chits", p.value)];
            if !word.is_empty() {
                bits.insert(0, word.to_string());
            }
            ui.label(
                RichText::new(bits.join(" \u{00b7} "))
                    .size(11.5)
                    .color(theme::TEXT_DIM),
            );
        });
    };
    // The market's rule now.
    frame(
        Color32::from_rgb(0x14, 0x14, 0x18),
        Color32::from_rgb(0x6a, 0x6a, 0x88),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new("No one goes armed in the market")
                .strong()
                .size(15.0)
                .color(SPEAKER),
        );
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            pill(
                ui,
                if open { "market open" } else { "market shut" },
                if open { ODDS_GOOD } else { theme::TEXT_DIM },
            );
            pill(
                ui,
                if in_square {
                    "you're in the square"
                } else {
                    "you're away"
                },
                if in_square { WHEN } else { theme::TEXT_DIM },
            );
        });
        ui.label(
            RichText::new(
                "Northampton, 1328: forfeit the arms, and the body to prison. Here: warned \
                 once, taken a quarter hour on, back at the noon court for a fifth of their \
                 worth.",
            )
            .italics()
            .size(11.5)
            .color(theme::TEXT_DIM),
        );
        if armed.is_empty() {
            ui.label(RichText::new("Nothing on you they'd call arms.").color(ODDS_GOOD));
        } else {
            let col = if open && in_square && excused.is_empty() {
                blood
            } else {
                ink
            };
            ui.label(RichText::new("You go armed with").strong().color(col));
            for p in &armed {
                piece_row(ui, p);
            }
        }
        // One to a row: a pill doesn't wrap, and a wide row would widen the whole tab.
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            match excused {
                "cry" => pill(ui, "answering a cry: let by", ODDS_GOOD),
                "leave" => pill(ui, "the reeve's leave today", ODDS_GOOD),
                "view" => pill(ui, "bearing arms to the view", ODDS_GOOD),
                _ => {}
            }
            if s.warned_day == today {
                pill(ui, &format!("warned {}", when(s.warned_h)), WHEN);
            }
            if !host.is_empty() {
                let warned = s.host_warned_day == today;
                pill(
                    ui,
                    &if warned {
                        format!("{host} warned you this morning")
                    } else {
                        format!("slept under {host}'s roof; not warned")
                    },
                    if warned { ODDS_GOOD } else { WHEN },
                );
            }
        });
    });
    ui.add_space(6.0);
    // Each time the watch took arms.
    for x in s.seized.iter().rev().take(4) {
        let edge = if x.forfeit {
            blood
        } else if x.handed {
            ODDS_GOOD
        } else {
            WHEN
        };
        frame(Color32::from_rgb(0x18, 0x14, 0x12), edge).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(format!("Taken by the watch {}", when(x.h)))
                    .strong()
                    .size(14.0)
                    .color(SPEAKER),
            );
            if x.second {
                pill(ui, "twice in a week", blood);
            }
            for p in &x.pieces {
                piece_row(ui, p);
            }
            let status = if x.forfeit {
                ("never bought back: sold".to_string(), blood)
            } else if x.handed {
                (format!("{} chits paid, given back", x.fine), ODDS_GOOD)
            } else if x.heard && x.absent {
                (
                    format!("heard with you absent: {} chits to have them back", x.fine),
                    WHEN,
                )
            } else if x.heard {
                (
                    format!("{} keeps them till {} chits are paid", x.keeper, x.fine),
                    WHEN,
                )
            } else {
                (
                    format!("with {}; the court sits {}", x.keeper, when(x.court_h)),
                    steel,
                )
            };
            ui.label(RichText::new(status.0).strong().color(status.1));
            if !x.host.is_empty() {
                let (t, col) = if x.host_warned {
                    (format!("{} had warned you", x.host), ODDS_GOOD)
                } else if x.host_fined {
                    (
                        format!("{} never warned you: amerced {}", x.host, defs.host_fine()),
                        blood,
                    )
                } else {
                    (format!("{} never warned you", x.host), WHEN)
                };
                ui.label(RichText::new(t).color(col));
            }
            match x.bail.as_str() {
                "pledge" => {
                    ui.label(
                        RichText::new(format!("{} chits pledge for the peace", defs.pledge()))
                            .color(WHEN),
                    );
                }
                "lockup" => {
                    ui.label(RichText::new("No pledge: a night in the lockup").color(blood));
                }
                _ => {}
            }
        });
        ui.add_space(6.0);
    }
    // Left with a host.
    for l in &s.left {
        frame(
            Color32::from_rgb(0x12, 0x16, 0x14),
            Color32::from_rgb(0x5a, 0x7a, 0x48),
        )
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(format!("Left with {} {}", l.host, when(l.h)))
                    .strong()
                    .color(SPEAKER),
            );
            for p in &l.pieces {
                piece_row(ui, p);
            }
        });
        ui.add_space(6.0);
    }
    // What folk said.
    if !s.noticed.is_empty() {
        frame(
            Color32::from_rgb(0x14, 0x14, 0x14),
            Color32::from_rgb(0x55, 0x55, 0x55),
        )
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("What folk noticed")
                    .strong()
                    .size(14.0)
                    .color(SPEAKER),
            );
            for n in s.noticed.iter().rev().take(6) {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new(when(n.h)).size(11.5).color(WHEN));
                    ui.label(RichText::new(&n.who).strong().color(ink));
                    let col = if n.kind == "Mine" { blood } else { steel };
                    let kind = match n.kind.as_str() {
                        "Mine" => "knew their own stolen",
                        "Bleeding" => "saw you bleeding:",
                        "Blade" => "a blade in your hand:",
                        "Broken" => "broken:",
                        "Battered" => "battered:",
                        "Title" => "knew you as",
                        "Armour" => "your armour:",
                        "Bound" => "a binding on your",
                        "Scar" => "a scar on your",
                        "Office" => "greeted you as",
                        _ => "fine work:",
                    };
                    ui.label(RichText::new(format!("{kind} {}", n.what)).color(col));
                });
            }
        });
        ui.add_space(6.0);
    }
    // The view's roll.
    if let Some(v) = s.views.last() {
        frame(
            Color32::from_rgb(0x16, 0x14, 0x10),
            Color32::from_rgb(0x9a, 0x80, 0x4a),
        )
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(format!("The view of arms, {}", when(v.h)))
                    .strong()
                    .size(15.0)
                    .color(SPEAKER),
            );
            {
                let n = v.defaults();
                pill(
                    ui,
                    &if v.done {
                        format!("{n} default{}", if n == 1 { "" } else { "s" })
                    } else {
                        "viewing".to_string()
                    },
                    if n > 0 { WHEN } else { ODDS_GOOD },
                );
            }
            ui.label(
                RichText::new(
                    "The Assize of Arms, 1181; Winchester, 1285: arms by worth, viewed at the \
                     cross, defaults presented.",
                )
                .italics()
                .size(11.5)
                .color(theme::TEXT_DIM),
            );
            // A row each: the household and how it stood, what it keeps under it (wrapped: the
            // tab is narrow).
            for (i, r) in v.rows.iter().enumerate() {
                let fill = if i % 2 == 0 {
                    Color32::from_rgb(0x1c, 0x19, 0x14)
                } else {
                    Color32::TRANSPARENT
                };
                egui::Frame::new()
                    .fill(fill)
                    .inner_margin(egui::Margin::symmetric(4, 2))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let name_col = if r.me { SPEAKER } else { ink };
                            ui.label(RichText::new(&r.who).strong().color(name_col));
                            if r.absent && !r.me {
                                ui.label(RichText::new("not at the view").color(WHEN));
                            } else if !v.viewed && !r.me {
                                ui.label(RichText::new("waiting").color(theme::TEXT_DIM));
                            } else if r.default.is_empty() {
                                ui.label(RichText::new("in order").color(ODDS_GOOD));
                            } else {
                                ui.label(
                                    RichText::new(format!(
                                        "{}{} \u{00b7} {} chits",
                                        if r.still { "still " } else { "" },
                                        r.default,
                                        r.fine
                                    ))
                                    .color(blood),
                                );
                            }
                        });
                        if !r.arms.is_empty() {
                            ui.label(RichText::new(&r.arms).size(11.5).color(theme::TEXT_DIM));
                        }
                    });
            }
            if !v.class.is_empty() {
                let class = match v.class.as_str() {
                    "substance" => "a person of substance",
                    "householder" => "a householder",
                    _ => "the poorest",
                };
                ui.label(
                    RichText::new(format!("By your worth, {class}: {}", v.needs))
                        .size(12.0)
                        .color(steel),
                );
            }
            if s.owed > 0 {
                ui.label(RichText::new(format!("You owe the court {}", s.owed)).color(blood));
            }
        });
    }
}

/// Titles the Valley gives (offices.rs, Round 66): what the Valley calls the player, their
/// tithing, the ale-taster's office, each brew tasted and the last view's account.
fn offices_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::offices::{Offices, fault_words, style};
    let Some(s) = world.get_resource::<Offices>().cloned() else {
        return;
    };
    let defs = world
        .get_resource::<engine_script::quest_world::StoryWorld>()
        .map(|w| w.offices.clone())
        .unwrap_or_default();
    let due = world
        .get_resource::<engine_script::stranger::Strangers>()
        .is_some_and(|x| x.stranger && x.received);
    if defs.is_empty() || (!s.sworn && !due && s.leets.is_empty() && s.brews.is_empty()) {
        return;
    }
    let now = engine_script::quest_world::game_hours(world);
    let today = (now / 24.0).floor() as i64;
    let styled = style(world);
    ui.add_space(8.0);
    let top = ui
        .vertical(|ui| heading(ui, "Titles the Valley gives"))
        .response;
    if tab.scroll_to.as_deref() == Some("offices") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let ink = Color32::from_rgb(0xe6, 0xdc, 0xc8);
    let blood = Color32::from_rgb(0xd8, 0x4a, 0x4a);
    let ale = Color32::from_rgb(0xd8, 0xa8, 0x48);
    let frame = |fill: Color32, edge: Color32| {
        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, edge))
            .inner_margin(egui::Margin::same(8))
            .corner_radius(4.0)
    };
    let pill = |ui: &mut egui::Ui, text: &str, col: Color32| {
        egui::Frame::new()
            .fill(col.gamma_multiply(0.18))
            .stroke(egui::Stroke::new(1.0, col))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .corner_radius(8.0)
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(RichText::new(text).size(11.5).strong().color(col))
                        .wrap_mode(egui::TextWrapMode::Extend),
                );
            });
    };
    let day_words = |day: i64| match today - day {
        i64::MIN..=-2 => format!("in {} days", day - today),
        -1 => "tomorrow".to_string(),
        0 => "today".to_string(),
        1 => "yesterday".to_string(),
        n => format!("{n} days ago"),
    };
    // What the Valley calls the player.
    frame(
        Color32::from_rgb(0x18, 0x15, 0x10),
        Color32::from_rgb(0x8a, 0x74, 0x4a),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new("What the Valley calls you")
                .size(11.5)
                .color(theme::TEXT_DIM),
        );
        let (words, col) = if styled.is_empty() && due {
            ("a newcomer, in no tithing yet".to_string(), theme::TEXT_DIM)
        } else if styled.is_empty() {
            ("a stranger, in no tithing".to_string(), theme::TEXT_DIM)
        } else {
            (styled.clone(), SPEAKER)
        };
        ui.label(RichText::new(words).strong().size(17.0).color(col));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            if s.sworn {
                let how = if s.how == "born" {
                    "since you were twelve".to_string()
                } else {
                    format!("sworn at the view {}", day_words(s.sworn_day))
                };
                pill(ui, &format!("in {}'s tithing, {how}", s.pledge), ODDS_GOOD);
                if !s.tithing_of.is_empty() {
                    ui.label(
                        RichText::new(format!("Ten households: {}", s.tithing_of))
                            .size(11.5)
                            .color(ink),
                    );
                }
            } else if due {
                pill(ui, "received; to be sworn at the next view", WHEN);
            }
            if s.taster() {
                let with = if defs.with.is_empty() {
                    String::new()
                } else {
                    format!(", with {}", defs.with)
                };
                pill(ui, &format!("ale-taster{with}"), ale);
                let answer = match s.answer.as_str() {
                    "" => ("chosen: not answered (silence is serving)", WHEN),
                    _ if s.again => ("serving another year", ODDS_GOOD),
                    _ => ("sworn to the office", ODDS_GOOD),
                };
                pill(ui, answer.0, answer.1);
            } else if s.discharged > 0 {
                pill(ui, "discharged of the office", blood);
            }
            if s.terms > 0 {
                pill(
                    ui,
                    &format!(
                        "{} term{} served",
                        s.terms,
                        if s.terms == 1 { "" } else { "s" }
                    ),
                    ODDS_GOOD,
                );
            }
            if s.owed > 0 {
                pill(ui, &format!("owes the court {} chits", s.owed), blood);
            }
        });
        ui.label(
            RichText::new(
                "Every one of twelve and over in a tithing (the Laws of Henry I); ale-tasters \
                 chosen at the view, sworn to taste each brew before it's sold.",
            )
            .italics()
            .size(11.5)
            .color(theme::TEXT_DIM),
        );
    });
    // The brews tasted, newest first.
    let brews: Vec<_> = s.brews.iter().rev().take(5).cloned().collect();
    if !brews.is_empty() {
        ui.add_space(6.0);
        frame(
            Color32::from_rgb(0x16, 0x14, 0x10),
            Color32::from_rgb(0x6a, 0x58, 0x38),
        )
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("The ale-stake: brews put up")
                    .strong()
                    .size(14.0)
                    .color(ale),
            );
            for b in &brews {
                ui.add_space(3.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(RichText::new(&b.who).strong().color(ink));
                    ui.label(
                        RichText::new(day_words(b.day))
                            .size(11.5)
                            .color(theme::TEXT_DIM),
                    );
                });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    if b.untasted {
                        pill(ui, "sold untasted: the taster never came", blood);
                        return;
                    }
                    if !b.tasted {
                        pill(ui, "up, waiting for the taster", WHEN);
                        return;
                    }
                    let q = match b.quality.as_str() {
                        "good" => ("good ale", ODDS_GOOD),
                        "thin" => ("thin", WHEN),
                        _ => ("sour", blood),
                    };
                    let price = match b.verdict.as_str() {
                        "full" => "the full price",
                        "half" => "half the price",
                        "none" => "not to be sold",
                        _ => "price not set",
                    };
                    pill(ui, &format!("{}: {price}", q.0), q.1);
                    if b.bribed {
                        pill(ui, "a gallon taken to pass it", blood);
                    } else if b.passed() {
                        pill(ui, "let go at the full price", WHEN);
                    }
                    for f in &b.noted {
                        pill(ui, &format!("for the court: {}", fault_words(f)), ale);
                    }
                    for f in &b.let_go {
                        pill(ui, &format!("let go: {}", fault_words(f)), theme::TEXT_DIM);
                    }
                    if b.sealed {
                        ui.label(RichText::new("quart sealed").size(11.5).color(ODDS_GOOD));
                    }
                });
            }
        });
    }
    // The last view of frankpledge.
    if let Some(l) = s.leets.last() {
        ui.add_space(6.0);
        frame(
            Color32::from_rgb(0x14, 0x14, 0x18),
            Color32::from_rgb(0x6a, 0x6a, 0x88),
        )
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(format!("The view of frankpledge, {}", day_words(l.day)))
                    .strong()
                    .size(14.0)
                    .color(SPEAKER),
            );
            let oath = match l.oath.as_str() {
                "sworn" if !s.sworn => Some(("taking the oath", WHEN)),
                "sworn" => Some(("you swore, the penny paid", ODDS_GOOD)),
                "absent" => Some(("you weren't there to swear", blood)),
                _ => None,
            };
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                if let Some((t, c)) = oath {
                    pill(ui, t, c);
                }
                if l.chose == "you" {
                    pill(ui, "the homage named you ale-taster", ale);
                }
                if l.discharged {
                    pill(ui, "discharged of the office", blood);
                }
                if l.done {
                    pill(ui, "over", theme::TEXT_DIM);
                }
            });
            for p in &l.presented {
                ui.label(
                    RichText::new(format!(
                        "Presented: {} {}{}, {} chit{}",
                        p.who,
                        fault_words(&p.fault),
                        if p.still { " (again)" } else { "" },
                        p.fine,
                        if p.fine == 1 { "" } else { "s" }
                    ))
                    .size(12.0)
                    .color(ink),
                );
            }
            for c in &l.concealed {
                ui.label(
                    RichText::new(format!(
                        "Told on you: {} {}, concealed; {} chits",
                        c.who,
                        fault_words(&c.fault),
                        c.fine
                    ))
                    .size(12.0)
                    .color(blood),
                );
            }
            for b in &l.bribes {
                ui.label(
                    RichText::new(format!("Told on you: a gallon from {b}"))
                        .size(12.0)
                        .color(blood),
                );
            }
            if l.neglect > 0 {
                ui.label(
                    RichText::new(format!("Brews left untasted: {}", l.neglect))
                        .size(12.0)
                        .color(WHEN),
                );
            }
            if l.accounted && l.presented.is_empty() && l.taster_fine == 0 && s.terms > 0 {
                ui.label(RichText::new("The office done well.").color(ODDS_GOOD));
            }
            // What the watch and the neighbours brought (Round 67).
            for p in &l.watch {
                let me = p.who == engine_script::case::PLAYER;
                ui.label(
                    RichText::new(format!(
                        "{} presented {}: {}, {} chit{}{}",
                        if p.by.is_empty() { "The watch" } else { &p.by },
                        if me { "you" } else { &p.who },
                        p.fault,
                        p.fine,
                        if p.fine == 1 { "" } else { "s" },
                        match (me, p.paid) {
                            (true, true) => ", paid",
                            (true, false) => ", owed",
                            _ => "",
                        }
                    ))
                    .size(12.0)
                    .color(if me { blood } else { ink }),
                );
            }
        });
    }
    if !s.notes.is_empty() {
        ui.add_space(4.0);
        for n in s.notes.iter().rev().take(4) {
            ui.label(RichText::new(n).size(11.5).color(theme::TEXT_DIM));
        }
    }
}

/// After the bell (Round 67, curfew.rs): tonight's bell and the tavern, what the watch met
/// the player doing, the eaves, and what waits for the next view of frankpledge.
fn curfew_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::curfew::{Curfew, after_bell, defs, met_words, night_of};
    let Some(s) = world.get_resource::<Curfew>().cloned() else {
        return;
    };
    let d = defs(world);
    let waiting = world
        .get_resource::<engine_script::offices::Offices>()
        .map(|o| o.presents.clone())
        .unwrap_or_default();
    if d.is_empty()
        && world
            .get_resource::<engine_script::curfew::CurfewPlaces>()
            .is_none()
    {
        return;
    }
    if s.rung < 0 && s.nights.is_empty() && waiting.is_empty() {
        return;
    }
    let now = engine_script::quest_world::game_hours(world);
    let tonight = night_of(world, now);
    let late = after_bell(world);
    ui.add_space(8.0);
    let top = ui.vertical(|ui| heading(ui, "After the bell")).response;
    if tab.scroll_to.as_deref() == Some("curfew") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let ink = Color32::from_rgb(0xe6, 0xdc, 0xc8);
    let blood = Color32::from_rgb(0xd8, 0x4a, 0x4a);
    let lamp = Color32::from_rgb(0xe8, 0xb0, 0x5a);
    let frame = |fill: Color32, edge: Color32| {
        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, edge))
            .inner_margin(egui::Margin::same(8))
            .corner_radius(4.0)
    };
    let pill = |ui: &mut egui::Ui, text: &str, col: Color32| {
        egui::Frame::new()
            .fill(col.gamma_multiply(0.18))
            .stroke(egui::Stroke::new(1.0, col))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .corner_radius(8.0)
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(RichText::new(text).size(11.5).strong().color(col))
                        .wrap_mode(egui::TextWrapMode::Extend),
                );
            });
    };
    let night_words = |n: i64| match tonight - n {
        0 => "tonight".to_string(),
        1 => "last night".to_string(),
        k => format!("{k} nights ago"),
    };
    let bell = engine_script::case::hour_words(d.bell_h());
    // Tonight.
    frame(
        Color32::from_rgb(0x10, 0x12, 0x1a),
        Color32::from_rgb(0x5a, 0x62, 0x8a),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new(if late {
                format!("The curfew rang at {bell}")
            } else {
                format!("The curfew bell rings at {bell}")
            })
            .strong()
            .size(14.0)
            .color(SPEAKER),
        );
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            if late {
                pill(ui, "fires covered, doors barred, the watch out", lamp);
            } else {
                pill(ui, "day: the streets are anyone's", theme::TEXT_DIM);
            }
            for t in s.told.iter().filter(|t| t.1 == tonight) {
                pill(
                    ui,
                    &format!(
                        "{} turned you out{}",
                        t.0,
                        if t.2 > 1 { ", and again" } else { "" }
                    ),
                    WHEN,
                );
            }
            if let Some(k) = s.kept.iter().rev().find(|k| tonight - k.night <= 1) {
                let (t, c) = if k.found {
                    (
                        format!(
                            "the watch knows {} kept you: they'll answer at the view",
                            k.who
                        ),
                        blood,
                    )
                } else if k.quiet {
                    (
                        format!("sat on at {}'s, and nobody the wiser", k.who),
                        ODDS_GOOD,
                    )
                } else if k.left {
                    (
                        format!(
                            "out of {}'s after the bell, the shutters closed behind you",
                            k.who
                        ),
                        WHEN,
                    )
                } else {
                    (
                        format!(
                            "sitting on at {}'s, the shutters closed (on their head)",
                            k.who
                        ),
                        WHEN,
                    )
                };
                pill(ui, &t, c);
            }
        });
        ui.label(
            RichText::new(
                "None abroad after curfew tolled without a light (London, 1285); out of the \
                 house after the ninth hour, 12d (Earls Colne, 1578).",
            )
            .italics()
            .size(11.5)
            .color(theme::TEXT_DIM),
        );
    });
    // The watch's book.
    if !s.nights.is_empty() || !s.eaves.is_empty() {
        ui.add_space(6.0);
        frame(
            Color32::from_rgb(0x16, 0x13, 0x0e),
            Color32::from_rgb(0x8a, 0x6a, 0x3a),
        )
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("The watch's book")
                    .strong()
                    .size(14.0)
                    .color(SPEAKER),
            );
            for m in s.nights.iter().rev().take(5) {
                let bad = m.how == "held" || m.how == "evaded" || (m.how == "passed" && m.dark);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{}, {}",
                            night_words(m.night),
                            engine_script::case::hour_words(m.h)
                        ))
                        .size(12.0)
                        .color(theme::TEXT_DIM),
                    );
                    ui.label(RichText::new(met_words(m)).size(12.0).color(if bad {
                        blood
                    } else {
                        ink
                    }));
                });
                if !m.from.is_empty() {
                    ui.label(
                        RichText::new(format!("knew you came out of {}'s", m.from))
                            .size(11.5)
                            .color(WHEN),
                    );
                }
            }
            for e in s.eaves.iter().rev().take(3) {
                let (t, c) = match e.how.as_str() {
                    "seen" => (
                        format!("{} saw you under the eaves of {}", e.who, e.house),
                        blood,
                    ),
                    "gone" => (
                        format!(
                            "at the wall of {}: gone before {} looked out",
                            e.house, e.who
                        ),
                        ODDS_GOOD,
                    ),
                    _ => (
                        format!("{} heard someone at the wall of {}", e.who, e.house),
                        WHEN,
                    ),
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(night_words(e.night))
                            .size(12.0)
                            .color(theme::TEXT_DIM),
                    );
                    ui.label(RichText::new(t).size(12.0).color(c));
                });
            }
        });
    }
    // For the next view of frankpledge.
    if !waiting.is_empty() {
        ui.add_space(6.0);
        frame(
            Color32::from_rgb(0x1a, 0x10, 0x10),
            Color32::from_rgb(0x9a, 0x4a, 0x4a),
        )
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("For the next view of frankpledge")
                    .strong()
                    .size(14.0)
                    .color(SPEAKER),
            );
            for p in &waiting {
                let me = p.who == engine_script::case::PLAYER;
                ui.label(
                    RichText::new(format!(
                        "{} will present {}: {}, {} chit{}{}",
                        if p.by.is_empty() { "the watch" } else { &p.by },
                        if me { "you" } else { &p.who },
                        p.fault,
                        p.fine,
                        if p.fine == 1 { "" } else { "s" },
                        if p.still { " (doubled: again)" } else { "" }
                    ))
                    .size(12.0)
                    .color(if me { blood } else { ink }),
                );
            }
        });
    }
    if !s.notes.is_empty() {
        ui.add_space(4.0);
        for n in s.notes.iter().rev().take(4) {
            ui.label(RichText::new(n).size(11.5).color(theme::TEXT_DIM));
        }
    }
}

/// The lights on the barrow (Round 68, necromancer.rs): the hill-digger, what the Valley saw,
/// the reeve's warrant, and what came of it (taken and the court, slain, or a share for
/// silence), and where the head is.
fn necro_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::necromancer::{Necromancer, SIGNS, defs, digging, nights_dug};
    let Some(s) = world.get_resource::<Necromancer>().cloned() else {
        return;
    };
    let d = defs(world);
    if d.is_empty() || (s.told.is_empty() && s.meetings == 0 && !digging(world)) {
        return;
    }
    let dug = nights_dug(world);
    let now_digging = digging(world);
    let outcome = engine_script::necromancer::outcome_words(world);
    let place = world
        .get_resource::<engine_script::quest_world::StoryWorld>()
        .and_then(|w| w.place(&d.at).map(|p| p.title()))
        .unwrap_or_else(|| "the barrows".into());
    ui.add_space(8.0);
    let top = ui
        .vertical(|ui| heading(ui, "The lights on the barrow"))
        .response;
    if tab.scroll_to.as_deref() == Some("necromancer") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let ink = Color32::from_rgb(0xe6, 0xdc, 0xc8);
    let blood = Color32::from_rgb(0xd8, 0x4a, 0x4a);
    let lamp = Color32::from_rgb(0xe8, 0xb0, 0x5a);
    let grave = Color32::from_rgb(0x9a, 0xb8, 0xa0);
    let frame = |fill: Color32, edge: Color32| {
        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, edge))
            .inner_margin(egui::Margin::same(8))
            .corner_radius(4.0)
    };
    let pill = |ui: &mut egui::Ui, text: &str, col: Color32| {
        egui::Frame::new()
            .fill(col.gamma_multiply(0.18))
            .stroke(egui::Stroke::new(1.0, col))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .corner_radius(8.0)
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(RichText::new(text).size(11.5).strong().color(col))
                        .wrap_mode(egui::TextWrapMode::Extend),
                );
            });
    };
    // The digger.
    frame(
        Color32::from_rgb(0x0e, 0x14, 0x12),
        Color32::from_rgb(0x4a, 0x6a, 0x5a),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&d.who).strong().size(14.0).color(SPEAKER));
            ui.label(RichText::new(&d.words).size(12.5).color(ink));
        });
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            let (t, c) = match s.outcome.as_str() {
                "" | "fight" if now_digging => (format!("digging on {place} now"), lamp),
                "" => (format!("abed by day; at {place} by night"), theme::TEXT_DIM),
                _ => (outcome.clone(), WHEN),
            };
            pill(ui, &t, c);
            pill(
                ui,
                &format!(
                    "{dug} night{} dug{}",
                    if dug == 1 { "" } else { "s" },
                    if s.meetings > 0 {
                        format!(
                            "; met {} time{}",
                            s.meetings,
                            if s.meetings == 1 { "" } else { "s" }
                        )
                    } else {
                        String::new()
                    }
                ),
                theme::TEXT_DIM,
            );
            if s.harm {
                pill(ui, "the dead killed a ewe on the flats: harm done", blood);
            } else if s.ended() {
                pill(ui, "no harm done to any living thing", ODDS_GOOD);
            } else {
                pill(
                    ui,
                    &format!("harm comes after {} nights", d.harm_days()),
                    theme::TEXT_DIM,
                );
            }
        });
    });
    // What the Valley saw.
    ui.add_space(6.0);
    frame(
        Color32::from_rgb(0x14, 0x12, 0x0e),
        Color32::from_rgb(0x7a, 0x6a, 0x4a),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new("What the Valley saw")
                .strong()
                .size(14.0)
                .color(SPEAKER),
        );
        for key in SIGNS {
            let who = d.teller(key).unwrap_or("someone");
            let words = match key {
                "lights" => "a lantern on the barrow by night",
                "lodger" => "a lodger out every night, paying in old silver",
                "grave" => "a grave by the shrine opened, the skull gone",
                "cockerel" => "a stranger who asked to christen a cockerel",
                "dead" => "the dead standing in the reeds at dusk",
                "ewe" => "a ewe torn open by bony hands",
                _ => key,
            };
            let told = s.told.iter().any(|t| t.key == key);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(if told { "✔" } else { "·" })
                        .size(12.0)
                        .color(if told { ODDS_GOOD } else { theme::TEXT_DIM }),
                );
                ui.label(RichText::new(who).size(12.0).strong().color(if told {
                    SPEAKER
                } else {
                    theme::TEXT_DIM
                }));
                ui.label(RichText::new(words).size(12.0).color(if told {
                    ink
                } else {
                    theme::TEXT_DIM
                }));
            });
        }
        ui.add_space(2.0);
        if s.warrant() {
            pill(
                ui,
                &format!(
                    "{}'s warrant: {} chits on the digger{}",
                    d.reeve,
                    d.bounty(),
                    if s.bounty_paid > 0 { ", paid" } else { "" }
                ),
                lamp,
            );
        } else {
            pill(
                ui,
                &format!(
                    "{} of {} signs for the reeve's warrant",
                    s.told.len().min(engine_script::necromancer::WARRANT_SIGNS),
                    engine_script::necromancer::WARRANT_SIGNS
                ),
                theme::TEXT_DIM,
            );
        }
    });
    // The court, and the head.
    if s.court.is_some() || !s.bag.is_empty() || s.share_paid > 0 {
        ui.add_space(6.0);
        frame(
            Color32::from_rgb(0x12, 0x10, 0x16),
            Color32::from_rgb(0x6a, 0x5a, 0x8a),
        )
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some(c) = &s.court {
                ui.label(
                    RichText::new("The court at the cross")
                        .strong()
                        .size(14.0)
                        .color(SPEAKER),
                );
                let t = match c.verdict.as_str() {
                    "released" => {
                        "no harm done: sworn on the book never to do the like, and let go"
                    }
                    "held" => "harm done: held for the king's justices",
                    _ => "sits at noon",
                };
                ui.label(RichText::new(t).size(12.0).color(ink));
                if c.sat {
                    pill(ui, "the book and the bag burned at the cross", lamp);
                }
            }
            let (t, c) = match s.bag.as_str() {
                "carried" => (
                    "you carry the bag: a head in it, and a book".to_string(),
                    WHEN,
                ),
                "keeper" => (format!("{} has the head to lay", d.keeper), WHEN),
                "laid" => (
                    "the head laid in its grave again, an absolution on its breast".into(),
                    grave,
                ),
                "gone" => ("gone from the Valley with the digger".into(), blood),
                _ => (String::new(), ink),
            };
            if !t.is_empty() {
                pill(ui, &t, c);
            }
            if s.share_paid > 0 {
                pill(
                    ui,
                    &format!(
                        "your share: {} chits of old silver{}",
                        s.share_paid,
                        match s.trove.as_str() {
                            "presented" => ", and word got round",
                            "quiet" => ", and nobody the wiser",
                            _ => "",
                        }
                    ),
                    if s.trove == "presented" { blood } else { WHEN },
                );
            }
        });
    }
    ui.label(
        RichText::new(
            "John Crok, 1371: taken with a Saracen's head in a bag and a book, to shut a spirit \
             in it and dig for treasure; no harm done, so Crok swore and went free, and the head \
             and the book were burned (King's Bench).",
        )
        .italics()
        .size(11.5)
        .color(theme::TEXT_DIM),
    );
    if !s.notes.is_empty() {
        ui.add_space(4.0);
        for n in s.notes.iter().rev().take(4) {
            ui.label(RichText::new(n).size(11.5).color(theme::TEXT_DIM));
        }
    }
}

/// The dead who walk (Round 69, revenant.rs): the dead and where they lie, the nights walked
/// and the doors called at, what the West End told, the keeper's way (the watch, the
/// confession, the wrong set right) and the bold's (the reeve's leave, the wound), and how it
/// ended.
fn rev_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::revenant::{Revenant, SIGNS, defs, nights_walked, walking};
    let Some(s) = world.get_resource::<Revenant>().cloned() else {
        return;
    };
    let d = defs(world);
    if d.is_empty() || (s.told.is_empty() && s.walks.is_empty() && !walking(world)) {
        return;
    }
    let walked = nights_walked(world);
    let now_walking = walking(world);
    let outcome = engine_script::revenant::outcome_words(world);
    let grave_words = world
        .get_resource::<engine_script::quest_world::StoryWorld>()
        .and_then(|w| w.place(&d.grave).map(|p| p.title()))
        .unwrap_or_else(|| "the graves".into());
    ui.add_space(8.0);
    let top = ui.vertical(|ui| heading(ui, "The dead who walk")).response;
    if tab.scroll_to.as_deref() == Some("revenant") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let ink = Color32::from_rgb(0xe6, 0xdc, 0xc8);
    let blood = Color32::from_rgb(0xd8, 0x4a, 0x4a);
    let lamp = Color32::from_rgb(0xe8, 0xb0, 0x5a);
    let grave = Color32::from_rgb(0x9a, 0xb8, 0xa0);
    let pale = Color32::from_rgb(0xb8, 0xc4, 0xd8);
    let frame = |fill: Color32, edge: Color32| {
        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, edge))
            .inner_margin(egui::Margin::same(8))
            .corner_radius(4.0)
    };
    let pill = |ui: &mut egui::Ui, text: &str, col: Color32| {
        egui::Frame::new()
            .fill(col.gamma_multiply(0.18))
            .stroke(egui::Stroke::new(1.0, col))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .corner_radius(8.0)
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(RichText::new(text).size(11.5).strong().color(col))
                        .wrap_mode(egui::TextWrapMode::Extend),
                );
            });
    };
    let check = |ui: &mut egui::Ui, done: bool, who: &str, words: &str| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(if done { "✔" } else { "·" })
                    .size(12.0)
                    .color(if done { ODDS_GOOD } else { theme::TEXT_DIM }),
            );
            if !who.is_empty() {
                ui.label(RichText::new(who).size(12.0).strong().color(if done {
                    SPEAKER
                } else {
                    theme::TEXT_DIM
                }));
            }
            ui.label(RichText::new(words).size(12.0).color(if done {
                ink
            } else {
                theme::TEXT_DIM
            }));
        });
    };
    // The dead.
    frame(
        Color32::from_rgb(0x0e, 0x11, 0x16),
        Color32::from_rgb(0x5a, 0x66, 0x80),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&d.who).strong().size(14.0).color(SPEAKER));
            ui.label(RichText::new(&d.words).size(12.5).color(ink));
        });
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            let (t, c) = if s.ended() {
                (
                    outcome.clone(),
                    if s.outcome == "laid" { grave } else { blood },
                )
            } else if now_walking {
                (format!("up out of {grave_words}, walking now"), pale)
            } else if s.opening.is_some() {
                (outcome.clone(), WHEN)
            } else if s.confessed() {
                (
                    format!("quiet in {grave_words}; it has said its wrong"),
                    grave,
                )
            } else {
                (
                    format!("in {grave_words} by day; walks after midnight"),
                    theme::TEXT_DIM,
                )
            };
            pill(ui, &t, c);
            let called: Vec<&str> = s
                .walks
                .iter()
                .filter(|w| w.called)
                .map(|w| w.to.as_str())
                .collect();
            pill(
                ui,
                &format!(
                    "{walked} night{} walked{}",
                    if walked == 1 { "" } else { "s" },
                    if called.is_empty() {
                        String::new()
                    } else {
                        format!("; called at {}", called.join(", "))
                    }
                ),
                theme::TEXT_DIM,
            );
            if !s.sick.is_empty() {
                pill(
                    ui,
                    &format!(
                        "{} {}",
                        s.sick.join(", "),
                        if s.ended() {
                            "mending"
                        } else {
                            "abed, cold and sickening"
                        }
                    ),
                    if s.ended() { grave } else { blood },
                );
            } else if !s.ended() && !s.confessed() {
                pill(
                    ui,
                    &format!("the bold won't wait past {} nights", d.burn_nights()),
                    theme::TEXT_DIM,
                );
            }
        });
    });
    // What the West End told.
    ui.add_space(6.0);
    frame(
        Color32::from_rgb(0x14, 0x12, 0x0e),
        Color32::from_rgb(0x7a, 0x6a, 0x4a),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new("What the West End told")
                .strong()
                .size(14.0)
                .color(SPEAKER),
        );
        for key in SIGNS {
            let (who, words) = match key {
                "bed" => (
                    d.kin.clone(),
                    "a weight on the bed in the night, cold hands",
                ),
                "dogs" => (d.watch.clone(), "the dogs mad at midnight, a limping shape"),
                "called" => (
                    s.told
                        .iter()
                        .find(|t| t.key == "called")
                        .map(|t| t.who.clone())
                        .unwrap_or_else(|| "the called".into()),
                    "a name called at the door",
                ),
                _ => (d.keeper.clone(), "died unshriven: something holds the dead"),
            };
            check(ui, s.heard(key), &who, words);
        }
    });
    // The keeper's way and the bold's.
    ui.add_space(6.0);
    frame(
        Color32::from_rgb(0x10, 0x14, 0x12),
        Color32::from_rgb(0x4a, 0x6a, 0x5a),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new("The keeper's way")
                .strong()
                .size(14.0)
                .color(SPEAKER),
        );
        check(
            ui,
            s.watch_night.is_some(),
            &d.keeper,
            "watches the grave with you after midnight",
        );
        check(ui, s.conjured, "", "the dead conjured in God's name");
        check(
            ui,
            s.confessed(),
            "",
            &format!("confessed: a merestone moved into {}'s field", d.wronged),
        );
        check(
            ui,
            s.righted(),
            &d.reeve,
            "sets the stone back where it stood",
        );
        check(
            ui,
            s.outcome == "laid",
            &d.keeper,
            "lays an absolution on the corpse's breast",
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new("The bold's way")
                .strong()
                .size(14.0)
                .color(SPEAKER),
        );
        check(
            ui,
            s.leave(),
            &d.reeve,
            &format!("gives {} leave to dig it up", d.bold.join(", ")),
        );
        if s.wound {
            pill(
                ui,
                "struck by night: the wound will show on the corpse",
                blood,
            );
        }
        check(
            ui,
            s.outcome == "burned",
            "",
            "the heart cut out and burned",
        );
        if let Some(o) = &s.opening
            && !o.done
        {
            pill(
                ui,
                &format!(
                    "the grave opened {} to {}",
                    engine_script::revenant::open_words(world),
                    if o.how == "lay" {
                        "lay the dead"
                    } else {
                        "burn the heart"
                    }
                ),
                lamp,
            );
        }
    });
    ui.label(
        RichText::new(
            "William of Newburgh, Historia V.22: the Buckingham dead came by night to the bed and \
             lay on the sleeper; Bishop Hugh had a charter of absolution laid on the corpse's \
             breast, and it walked no more.",
        )
        .italics()
        .size(11.5)
        .color(theme::TEXT_DIM),
    );
    if !s.notes.is_empty() {
        ui.add_space(4.0);
        for n in s.notes.iter().rev().take(4) {
            ui.label(RichText::new(n).size(11.5).color(theme::TEXT_DIM));
        }
    }
}

/// The constable's staff (Round 70): the office, the watch nights and who kept them, the
/// pennies for the stocks house by house, the hue as it went, and what waits for the next
/// view (presented, kept quiet, or known to the jurors anyway).
fn con_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::constable::{Constable, defs, night_words};
    let Some(s) = world.get_resource::<Constable>().cloned() else {
        return;
    };
    let d = defs(world);
    if d.is_empty() || s.office.is_empty() {
        return;
    }
    let office = engine_script::constable::office_words(world);
    let stocks = engine_script::constable::stocks_words(world);
    let hue = engine_script::constable::hue_words(world);
    ui.add_space(8.0);
    let top = ui
        .vertical(|ui| heading(ui, "The constable's staff"))
        .response;
    if tab.scroll_to.as_deref() == Some("constable") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let ink = Color32::from_rgb(0xe6, 0xdc, 0xc8);
    let ash = Color32::from_rgb(0xc8, 0xa8, 0x78);
    let lamp = Color32::from_rgb(0xe8, 0xb0, 0x5a);
    let green = Color32::from_rgb(0x9a, 0xb8, 0xa0);
    let frame = |fill: Color32, edge: Color32| {
        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, edge))
            .inner_margin(egui::Margin::same(8))
            .corner_radius(4.0)
    };
    let pill = |ui: &mut egui::Ui, text: &str, col: Color32| {
        egui::Frame::new()
            .fill(col.gamma_multiply(0.18))
            .stroke(egui::Stroke::new(1.0, col))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .corner_radius(8.0)
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(RichText::new(text).size(11.5).strong().color(col))
                        .wrap_mode(egui::TextWrapMode::Extend),
                );
            });
    };
    // A row: a mark, a name, what of them.
    let row = |ui: &mut egui::Ui, mark: &str, col: Color32, who: &str, words: &str| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(mark).size(12.0).color(col));
            if !who.is_empty() {
                ui.label(RichText::new(who).size(12.0).strong().color(SPEAKER));
            }
            ui.label(RichText::new(words).size(12.0).color(ink));
        });
    };
    // The office.
    frame(
        Color32::from_rgb(0x14, 0x11, 0x0c),
        Color32::from_rgb(0x8a, 0x6e, 0x46),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("You").strong().size(14.0).color(SPEAKER));
            ui.label(RichText::new(&office).size(12.5).color(ink));
        });
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            let col = match s.office.as_str() {
                "serving" => ash,
                "done" => green,
                "chosen" => WHEN,
                _ => theme::TEXT_DIM,
            };
            pill(
                ui,
                &format!("named at the view of day {}, by {}", s.term_day, d.reeve),
                col,
            );
            ui.label(
                RichText::new(format!("The stocks: {stocks}."))
                    .size(12.0)
                    .color(ink),
            );
            ui.label(
                RichText::new(format!("{hue}."))
                    .size(12.0)
                    .color(if s.hue.open() { ODDS_BAD } else { ink }),
            );
        });
    });
    // The watch.
    if !s.nights.is_empty() {
        ui.add_space(6.0);
        frame(
            Color32::from_rgb(0x0e, 0x10, 0x16),
            Color32::from_rgb(0x4a, 0x58, 0x78),
        )
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("The watch at the cross")
                    .strong()
                    .size(14.0)
                    .color(SPEAKER),
            );
            for n in &s.nights {
                ui.label(
                    RichText::new(night_words(n.night - s.term_day))
                        .size(12.0)
                        .italics()
                        .color(lamp),
                );
                for w in &n.on {
                    let told = n.told.contains(w);
                    let (mark, col, words) = if n.defaulted.contains(w) {
                        ("×", ODDS_BAD, "told, and never came")
                    } else if n.kept.contains(w) {
                        ("✔", ODDS_GOOD, "kept the watch with a lantern")
                    } else if told {
                        ("·", ODDS_GOOD, "told; at the cross at the bell")
                    } else if n.judged {
                        ("×", ODDS_BAD, "never told: your neglect")
                    } else {
                        ("·", theme::TEXT_DIM, "not told yet")
                    };
                    row(ui, mark, col, w, words);
                }
            }
        });
    }
    // The stocks.
    if !s.stocks.is_empty() {
        ui.add_space(6.0);
        frame(
            Color32::from_rgb(0x12, 0x10, 0x0c),
            Color32::from_rgb(0x6a, 0x5a, 0x3a),
        )
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("A penny a house for the stocks")
                    .strong()
                    .size(14.0)
                    .color(SPEAKER),
            );
            for h in &d.houses {
                let (mark, col, words) = if s.refused.contains(h) {
                    ("×", ODDS_BAD, "would not pay")
                } else if s.asked.contains(h) {
                    ("✔", ODDS_GOOD, "paid a penny")
                } else {
                    ("·", theme::TEXT_DIM, "not asked")
                };
                row(ui, mark, col, h, words);
            }
            let (mark, col) = match s.stocks.as_str() {
                "mended" => ("✔", ODDS_GOOD),
                "kept" => ("×", ODDS_BAD),
                _ => ("·", theme::TEXT_DIM),
            };
            row(
                ui,
                mark,
                col,
                &d.wright,
                &format!("makes new stocks for {} chits", d.cost()),
            );
        });
    }
    // The hue.
    if s.hue.raised() {
        ui.add_space(6.0);
        frame(
            Color32::from_rgb(0x16, 0x0e, 0x0e),
            Color32::from_rgb(0x88, 0x4a, 0x44),
        )
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("Hue and cry")
                    .strong()
                    .size(14.0)
                    .color(SPEAKER),
            );
            let h = &d.hue;
            let step = |ui: &mut egui::Ui, done: bool, who: &str, words: &str| {
                row(
                    ui,
                    if done { "✔" } else { "·" },
                    if done { ODDS_GOOD } else { theme::TEXT_DIM },
                    who,
                    words,
                );
            };
            step(
                ui,
                true,
                &h.by,
                &format!("raised it on {}: {} gone", h.on, h.what),
            );
            step(ui, s.hue.heard, "", "you heard it");
            step(ui, s.hue.came, "", "you came");
            if !s.hue.asked.is_empty() {
                step(
                    ui,
                    true,
                    "",
                    &format!("you asked {}", s.hue.asked.join(", ")),
                );
            }
            step(ui, s.hue.found, "", &format!("{} found", h.what));
            let word = match (s.hue.word.as_str(), s.hue.right) {
                ("justly" | "unjustly", Some(true)) => {
                    format!("your word: raised {}; the truth", s.hue.word)
                }
                ("justly" | "unjustly", _) => format!("your word: raised {}; wrong", s.hue.word),
                ("cold", _) => "it went cold; you never came".to_string(),
                _ => "your word to the reeve: justly or unjustly?".to_string(),
            };
            let col = match s.hue.right {
                Some(true) => ODDS_GOOD,
                Some(false) => ODDS_BAD,
                None => theme::TEXT_DIM,
            };
            row(ui, "»", col, "", &word);
            if !h.idle.is_empty() {
                row(ui, "×", ODDS_BAD, &h.idle, "heard it and stayed at work");
            }
        });
    }
    // For the next view.
    if !s.faults.is_empty() {
        ui.add_space(6.0);
        frame(
            Color32::from_rgb(0x10, 0x12, 0x10),
            Color32::from_rgb(0x5a, 0x6a, 0x5a),
        )
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(if s.presented {
                    "What the view heard"
                } else {
                    "For the next view"
                })
                .strong()
                .size(14.0)
                .color(SPEAKER),
            );
            for f in &s.faults {
                let mine = f.who == engine_script::case::PLAYER;
                ui.horizontal_wrapped(|ui| {
                    let (t, c) = match f.state.as_str() {
                        "presented" if mine => ("the jurors presented you", ODDS_BAD),
                        "presented" => ("presented", ash),
                        "kept" => ("kept quiet", green),
                        "known" => ("kept quiet; the jurors knew", ODDS_BAD),
                        _ if mine => ("your own", ODDS_BAD),
                        _ => ("yours to present", theme::TEXT_DIM),
                    };
                    pill(ui, t, c);
                    ui.label(
                        RichText::new(if mine { "you" } else { f.who.as_str() })
                            .size(12.0)
                            .strong()
                            .color(SPEAKER),
                    );
                });
                ui.label(
                    RichText::new(format!("{}; in mercy {}", f.fault, f.fine))
                        .size(12.0)
                        .color(ink),
                );
            }
        });
    }
    ui.label(
        RichText::new(
            "Statute of Winchester (1285): the watch kept in every town, the hue followed by all \
             who hear it. Downham court rolls: three men presented for not keeping the watch \
             after the constable's summons (1363); two constables amerced for gathering money \
             for stocks and keeping it (1412).",
        )
        .italics()
        .size(11.5)
        .color(theme::TEXT_DIM),
    );
    if !s.notes.is_empty() {
        ui.add_space(4.0);
        for n in s.notes.iter().rev().take(4) {
            ui.label(RichText::new(n).size(11.5).color(theme::TEXT_DIM));
        }
    }
}

/// Beating the bounds (Round 72): the walk's stations as a track, what came of each (the
/// bump and the crept stone, the hedge, the ford), and whether the player kept up.
fn bd_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::bounds::{Bounds, asking, defs};
    let Some(s) = world.get_resource::<Bounds>().cloned() else {
        return;
    };
    let d = defs(world);
    if d.is_empty() || (!s.asked && !s.began && !s.ended && !asking(world)) {
        return;
    }
    ui.add_space(8.0);
    let top = ui.vertical(|ui| heading(ui, "Beating the bounds")).response;
    if tab.scroll_to.as_deref() == Some("bounds") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let ink = Color32::from_rgb(0xe6, 0xdc, 0xc8);
    let leaf = Color32::from_rgb(0x8c, 0xc0, 0x6a);
    let stone_col = Color32::from_rgb(0xb8, 0xb0, 0xa0);
    let frame = |fill: Color32, edge: Color32| {
        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, edge))
            .inner_margin(egui::Margin::same(8))
            .corner_radius(4.0)
    };
    let pill = |ui: &mut egui::Ui, text: &str, col: Color32| {
        egui::Frame::new()
            .fill(col.gamma_multiply(0.18))
            .stroke(egui::Stroke::new(1.0, col))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .corner_radius(8.0)
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(RichText::new(text).size(11.5).strong().color(col))
                        .wrap_mode(egui::TextWrapMode::Extend),
                );
            });
    };
    let row = |ui: &mut egui::Ui, mark: &str, col: Color32, who: &str, words: &str| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(mark).size(12.0).color(col));
            if !who.is_empty() {
                ui.label(RichText::new(who).size(12.0).strong().color(SPEAKER));
            }
            ui.label(RichText::new(words).size(12.0).color(ink));
        });
    };
    frame(
        Color32::from_rgb(0x10, 0x12, 0x0e),
        Color32::from_rgb(0x6a, 0x7a, 0x52),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("The Valley's bounds")
                    .strong()
                    .size(14.0)
                    .color(SPEAKER),
            );
            ui.label(
                RichText::new("walked behind the cross every Rogation Monday")
                    .size(12.5)
                    .color(ink),
            );
        });
        ui.horizontal_wrapped(|ui| {
            let at = s
                .reached
                .last()
                .and_then(|id| d.stations.iter().find(|st| &st.id == id))
                .map(|st| st.name.clone())
                .unwrap_or_default();
            let (t, c) = if s.ended && s.walked {
                ("walked: the bounds beaten".to_string(), ODDS_GOOD)
            } else if s.ended {
                ("beaten without you".to_string(), ODDS_BAD)
            } else if s.began {
                (format!("walking: at {at}"), WHEN)
            } else if s.asked {
                ("you said you'd walk".to_string(), leaf)
            } else {
                ("the keeper is asking".to_string(), theme::TEXT_DIM)
            };
            pill(ui, &t, c);
        });
        ui.label(
            RichText::new(format!(
                "Day {}, from {} at {}, a station every {}; the keeper {}, the reeve {}, the \
                 eldest {}.",
                d.day,
                d.stations
                    .first()
                    .map(|st| st.name.clone())
                    .unwrap_or_default(),
                engine_script::case::hour_words(d.start_h()),
                if d.pace_h() == 1.0 {
                    "hour".to_string()
                } else {
                    format!("{} hours", d.pace_h())
                },
                d.keeper,
                d.reeve,
                d.eldest
            ))
            .size(12.0)
            .color(ink),
        );
        // The walk as a track: a stone for each station, filled once reached (bright where the
        // player was there), ringed in gold for the next.
        ui.add_space(6.0);
        let n = d.stations.len().max(1);
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 22.0), egui::Sense::hover());
        let p = ui.painter();
        let x_of = |i: usize| {
            rect.left() + 11.0 + (rect.width() - 22.0) * i as f32 / (n.max(2) - 1) as f32
        };
        let y = rect.center().y;
        p.line_segment(
            [egui::pos2(x_of(0), y), egui::pos2(x_of(n - 1), y)],
            egui::Stroke::new(2.0, Color32::from_rgb(0x4a, 0x44, 0x36)),
        );
        for (i, st) in d.stations.iter().enumerate() {
            let c = egui::pos2(x_of(i), y);
            let reached = s.reached.contains(&st.id);
            let kept = s.kept.contains(&st.id);
            if reached {
                if i > 0 {
                    p.line_segment(
                        [egui::pos2(x_of(i - 1), y), c],
                        egui::Stroke::new(2.0, leaf.gamma_multiply(0.7)),
                    );
                }
                p.circle_filled(
                    c,
                    7.0,
                    if kept {
                        leaf
                    } else {
                        Color32::from_rgb(0x5a, 0x56, 0x4a)
                    },
                );
            } else {
                p.circle_filled(c, 7.0, Color32::from_rgb(0x1a, 0x1a, 0x16));
                p.circle_stroke(
                    c,
                    7.0,
                    egui::Stroke::new(
                        if i == s.next && !s.ended { 2.0 } else { 1.0 },
                        if i == s.next && !s.ended {
                            WHEN
                        } else {
                            theme::TEXT_DIM
                        },
                    ),
                );
            }
        }
        ui.label(
            RichText::new(format!(
                "You were at {} of {} stations (miss one and you still walked them).",
                s.kept.len(),
                d.stations.len()
            ))
            .size(11.5)
            .color(theme::TEXT_DIM),
        );
    });
    // Station by station.
    ui.add_space(6.0);
    frame(
        Color32::from_rgb(0x12, 0x11, 0x0e),
        Color32::from_rgb(0x6a, 0x60, 0x48),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new("Station by station")
                .strong()
                .size(14.0)
                .color(SPEAKER),
        );
        for (i, st) in d.stations.iter().enumerate() {
            let reached = s.reached.contains(&st.id);
            let kept = s.kept.contains(&st.id);
            let hour = engine_script::case::hour_words(d.at_h(i));
            let what: String = match st.kind.as_str() {
                "start" => "bells first, then the banners, then the cross".into(),
                "gospel" => "the gospel read; the boys switched and given halfpence".into(),
                "stone" => {
                    let bump = match s.bumped.as_str() {
                        "you" => "you were bumped on it like the boys",
                        "paid" => "a boy took your bump for a chit",
                        "refused" => "you wouldn't be bumped",
                        _ => "the newcomer is bumped on it",
                    };
                    let stone = match (s.stone.as_str(), s.stone_told) {
                        ("true", _) => "it stands true".to_string(),
                        ("wrong", _) => format!(
                            "it has crept {} feet into {}'s ground",
                            d.stone.feet, d.stone.wronged
                        ),
                        ("set_back", true) => format!(
                            "you named {}; set back {} feet under the curse",
                            d.stone.by, d.stone.feet
                        ),
                        ("set_back", false) => {
                            format!(
                                "set back {} feet where {} remembers it",
                                d.stone.feet, d.eldest
                            )
                        }
                        _ => String::new(),
                    };
                    if stone.is_empty() {
                        bump.to_string()
                    } else {
                        format!("{bump}; {stone}")
                    }
                }
                "hedge" => match s.hedge.as_str() {
                    "down" => format!("{}'s hedge thrown down; the old way open", d.hedge.who),
                    "left" => format!(
                        "{}'s hedge left standing on {}'s word",
                        d.hedge.who, d.reeve
                    ),
                    "merrit" => format!("you said you'd go to {}", d.hedge.who),
                    "taken" => format!("{} will take the hedge up", d.hedge.who),
                    "kept" => format!("{} keeps the hedge", d.hedge.who),
                    "standing" => format!("a new hedge across the old way: {}'s", d.hedge.who),
                    _ => "the old way onto the common".into(),
                },
                "neighbour" => match s.ford.as_str() {
                    "shared" => "the crosses lowered; one gospel, a foot each on the stone".into(),
                    "settled" => format!("{} said where the bound ran", d.eldest),
                    "peace" => "the constable kept the peace".into(),
                    "ours" => format!("{}'s walk pushed back over the water", d.neighbour.place),
                    "theirs" => format!(
                        "a bloody nose, and {} {}'s",
                        d.neighbour.strip, d.neighbour.place
                    ),
                    "fought" => "blows at the ford, and nothing settled".into(),
                    _ => format!("{}'s walk, and {}", d.neighbour.place, d.neighbour.strip),
                },
                "drink" => "bread and ale".into(),
                _ => String::new(),
            };
            let (mark, col) = if kept {
                ("✔", ODDS_GOOD)
            } else if reached {
                ("×", theme::TEXT_DIM)
            } else if i == s.next && s.began {
                ("»", WHEN)
            } else {
                ("·", theme::TEXT_DIM)
            };
            let name = if reached || kept {
                st.name.clone()
            } else {
                format!("{} ({hour})", st.name)
            };
            let col = if st.kind == "stone" && s.stone == "wrong" {
                stone_col
            } else {
                col
            };
            row(ui, mark, col, &name, &what);
        }
    });
    ui.label(
        RichText::new(
            "In Rogation week the parish walked its bounds behind its cross and bells, reading \
             the gospel at marked trees and stones; the boys were switched or bumped so they \
             would remember them, hedges across the way were thrown down, and where two walks \
             met they lowered their crosses, or fought (Mirk 1483; Yardley 1495; Coleby 1616; \
             Runwell 1578; Turnworth 1747).",
        )
        .italics()
        .size(11.5)
        .color(theme::TEXT_DIM),
    );
    if !s.notes.is_empty() {
        ui.add_space(4.0);
        for n in s.notes.iter().rev().take(4) {
            ui.label(RichText::new(n).size(11.5).color(theme::TEXT_DIM));
        }
    }
}

/// The harvest (Round 73): the boon's stations as a track, the acre's corn cut (the player's
/// share in it), what came of the meal, the tithe and the neck, and the gleaning after.
fn hv_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::harvest::{Harvest, asking, defs};
    let Some(s) = world.get_resource::<Harvest>().cloned() else {
        return;
    };
    let d = defs(world);
    if d.is_empty() || (!s.asked && !s.began && !s.ended && !asking(world)) {
        return;
    }
    ui.add_space(8.0);
    let top = ui.vertical(|ui| heading(ui, "The harvest")).response;
    if tab.scroll_to.as_deref() == Some("harvest") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let ink = Color32::from_rgb(0xe6, 0xdc, 0xc8);
    let straw = Color32::from_rgb(0xd8, 0xb8, 0x5a);
    let corn = Color32::from_rgb(0xa8, 0x8a, 0x3a);
    let frame = |fill: Color32, edge: Color32| {
        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, edge))
            .inner_margin(egui::Margin::same(8))
            .corner_radius(4.0)
    };
    let pill = |ui: &mut egui::Ui, text: &str, col: Color32| {
        egui::Frame::new()
            .fill(col.gamma_multiply(0.18))
            .stroke(egui::Stroke::new(1.0, col))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .corner_radius(8.0)
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(RichText::new(text).size(11.5).strong().color(col))
                        .wrap_mode(egui::TextWrapMode::Extend),
                );
            });
    };
    let row = |ui: &mut egui::Ui, mark: &str, col: Color32, who: &str, words: &str| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(mark).size(12.0).color(col));
            if !who.is_empty() {
                ui.label(RichText::new(who).size(12.0).strong().color(SPEAKER));
            }
            ui.label(RichText::new(words).size(12.0).color(ink));
        });
    };
    frame(
        Color32::from_rgb(0x14, 0x11, 0x0a),
        Color32::from_rgb(0x8a, 0x74, 0x3a),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            let acre = if d.acre.is_empty() {
                "The boon".to_string()
            } else {
                let mut c = d.acre.chars();
                c.next()
                    .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                    .unwrap_or_default()
            };
            ui.label(RichText::new(acre).strong().size(14.0).color(SPEAKER));
            ui.label(
                RichText::new("reaped by boon: every house a hand, the acre first")
                    .size(12.5)
                    .color(ink),
            );
        });
        ui.horizontal_wrapped(|ui| {
            let (t, c) = if s.ended && s.reaped {
                ("reaped: the harvest home".to_string(), ODDS_GOOD)
            } else if s.ended {
                ("home without you".to_string(), ODDS_BAD)
            } else if s.neck_cut() {
                ("the neck cried; the hock-cart next".to_string(), straw)
            } else if s.began {
                (format!("reaping: {}% cut", s.cut_pct()), WHEN)
            } else if s.asked {
                ("you said you'd reap".to_string(), straw)
            } else {
                ("the reeve is asking".to_string(), theme::TEXT_DIM)
            };
            pill(ui, &t, c);
            if !s.glean.is_empty() {
                let g = match s.glean.as_str() {
                    "gleaned" => "you gleaned, and were fined",
                    "turned_out" => "an able gleaner sent off",
                    "carried" => "you carried the poorest's gleanings",
                    "left" => "the gleaners left be",
                    _ => "the gleaning bell rang",
                };
                pill(ui, g, corn);
            }
        });
        ui.label(
            RichText::new(format!(
                "Day {}, from the hayward's horn at {}; the reeve {}, the hayward {}, the eldest \
                 {}; {} reapers and {} binders.",
                d.day,
                engine_script::case::hour_words(d.h("horn", 6.0)),
                d.reeve,
                d.hayward,
                d.eldest,
                d.hands().len(),
                d.binders.len()
            ))
            .size(12.0)
            .color(ink),
        );
        // The acre as a bar: the corn cut (the player's share brighter), the rest standing.
        ui.add_space(6.0);
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 16.0), egui::Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, 3.0, Color32::from_rgb(0x5a, 0x4a, 0x1e));
        let cut = s.cut.clamp(0.0, 1.0) as f32;
        let mine = (s.mine.clamp(0.0, 1.0) as f32).min(cut);
        let stubble = Color32::from_rgb(0xe8, 0xd8, 0xa0);
        p.rect_filled(
            egui::Rect::from_min_size(rect.min, egui::vec2(rect.width() * cut, rect.height())),
            3.0,
            stubble.gamma_multiply(0.55),
        );
        p.rect_filled(
            egui::Rect::from_min_size(rect.min, egui::vec2(rect.width() * mine, rect.height())),
            3.0,
            stubble,
        );
        p.rect_stroke(
            rect,
            3.0,
            egui::Stroke::new(1.0, corn),
            egui::StrokeKind::Inside,
        );
        ui.label(
            RichText::new(format!(
                "{}% of the acre cut, {}% of it by you. Eight hands cut it by six; fewer, or a \
                 strike, and the last handful stands later.",
                s.cut_pct(),
                (s.mine.clamp(0.0, 1.0) * 100.0).round() as i64
            ))
            .size(11.5)
            .color(theme::TEXT_DIM),
        );
        // The stations as a track.
        ui.add_space(6.0);
        let n = d.stations.len().max(1);
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 22.0), egui::Sense::hover());
        let p = ui.painter();
        let x_of = |i: usize| {
            rect.left() + 11.0 + (rect.width() - 22.0) * i as f32 / (n.max(2) - 1) as f32
        };
        let y = rect.center().y;
        p.line_segment(
            [egui::pos2(x_of(0), y), egui::pos2(x_of(n - 1), y)],
            egui::Stroke::new(2.0, Color32::from_rgb(0x4a, 0x40, 0x26)),
        );
        for (i, st) in d.stations.iter().enumerate() {
            let c = egui::pos2(x_of(i), y);
            let reached = s.reached.contains(&st.id);
            let kept = s.kept.contains(&st.id);
            if reached {
                if i > 0 {
                    p.line_segment(
                        [egui::pos2(x_of(i - 1), y), c],
                        egui::Stroke::new(2.0, straw.gamma_multiply(0.7)),
                    );
                }
                p.circle_filled(
                    c,
                    7.0,
                    if kept {
                        straw
                    } else {
                        Color32::from_rgb(0x5a, 0x52, 0x40)
                    },
                );
            } else {
                p.circle_filled(c, 7.0, Color32::from_rgb(0x1a, 0x18, 0x12));
                let next = i == s.next;
                p.circle_stroke(
                    c,
                    7.0,
                    egui::Stroke::new(
                        if next { 2.0 } else { 1.0 },
                        if next { WHEN } else { theme::TEXT_DIM },
                    ),
                );
            }
        }
    });
    // Station by station.
    ui.add_space(6.0);
    frame(
        Color32::from_rgb(0x12, 0x10, 0x0c),
        Color32::from_rgb(0x6a, 0x5c, 0x40),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new("Station by station")
                .strong()
                .size(14.0)
                .color(SPEAKER),
        );
        for (i, st) in d.stations.iter().enumerate() {
            let reached = s.reached.contains(&st.id);
            let kept = s.kept.contains(&st.id);
            let hour = engine_script::case::hour_words(st.h);
            let what: String = match st.kind.as_str() {
                "horn" => "the hayward's horn: every house a hand at the acre".into(),
                "meal" => match s.meal.as_str() {
                    "short" => format!(
                        "{} loaves to {}, the custom {}: eaten short",
                        d.loaves.baked, d.loaves.per, d.loaves.custom
                    ),
                    "custom" => format!(
                        "the custumal read: {} loaves to every {}; more bread sent for",
                        d.loaves.custom, d.loaves.per
                    ),
                    "shared" => "you gave your own loaf".into(),
                    "struck" => "sickles downed over the bread; an hour lost".into(),
                    "back" => format!("back to work on {}'s word", d.reeve),
                    _ => "the boon meal in the field".into(),
                },
                "tithe" => {
                    let n = d.tithe.hidden;
                    let who = &d.tithe.who;
                    match s.tithe.as_str() {
                        "seen" => format!("{n} boughed sheaves in {who}'s cart"),
                        "set_out" => format!("{who} set the {n} boughed sheaves out"),
                        "told" => format!("the hayward fined {who} for {n} of the shrine's"),
                        "hid" => format!("{n} of the shrine's sheaves went home with {who}"),
                        _ => "every tenth sheaf boughed for the shrine".into(),
                    }
                }
                "neck" => match s.neck.as_str() {
                    "you" => "you cut the last handful and cried the neck".into(),
                    "eldest" => format!("{} cut it and cried the neck", d.eldest),
                    _ => "the last handful, when the acre's cut".into(),
                },
                "home" => "the hock-cart crowned; beef, frumenty and ale".into(),
                "glean" => match s.glean.as_str() {
                    "gleaned" => format!("you gleaned and paid {} a chit", d.hayward),
                    "turned_out" => format!("{} sent off the stubble by the bylaw", d.able),
                    "carried" => format!("you carried {}'s gleanings home", d.poor()),
                    "left" => "the gleaners left be".into(),
                    "rung" => "the gleaning bell: the bylaw and the stubble".into(),
                    _ => "the gleaning bell, the morning after".into(),
                },
                _ => String::new(),
            };
            let (mark, col) = if kept {
                ("✔", ODDS_GOOD)
            } else if reached {
                ("×", theme::TEXT_DIM)
            } else if i == s.next && s.began {
                ("»", WHEN)
            } else {
                ("·", theme::TEXT_DIM)
            };
            let name = if reached || kept {
                st.name.clone()
            } else {
                format!("{} ({hour})", st.name)
            };
            row(ui, mark, col, &name, &what);
        }
    });
    ui.label(
        RichText::new(
            "The lord's corn was reaped first, by boon, the reapers fed in the field; every \
             tenth sheaf was marked with a green bough for the tithe; the last handful was cut \
             and cried; and the stubble was gleaned only by those who could not earn a penny a \
             day (Elton 1298; Broughton 1291; Islip 1407; Herrick 1648).",
        )
        .italics()
        .size(11.5)
        .color(theme::TEXT_DIM),
    );
    if !s.notes.is_empty() {
        ui.add_space(4.0);
        for n in s.notes.iter().rev().take(4) {
            ui.label(RichText::new(n).size(11.5).color(theme::TEXT_DIM));
        }
    }
}

/// Michaelmas (Round 74): the court's stations as a track, the reeve's roll against the
/// hayward's tally (the boon bread notched on stock and foil), the reeve taken for the year,
/// and the hiring on the green with the servants' tokens and ribbons.
fn mc_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::michaelmas::{Michaelmas, asking, defs, loaves};
    let Some(s) = world.get_resource::<Michaelmas>().cloned() else {
        return;
    };
    let d = defs(world);
    if d.is_empty() || (!s.asked && !s.began && !s.ended && !asking(world)) {
        return;
    }
    let (charged, foil) = loaves(world);
    ui.add_space(8.0);
    let top = ui.vertical(|ui| heading(ui, "Michaelmas")).response;
    if tab.scroll_to.as_deref() == Some("michaelmas") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let ink = Color32::from_rgb(0xe6, 0xdc, 0xc8);
    let hazel = Color32::from_rgb(0xc8, 0xa0, 0x6a);
    let ribbon = Color32::from_rgb(0xd8, 0x6a, 0x5a);
    let frame = |fill: Color32, edge: Color32| {
        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, edge))
            .inner_margin(egui::Margin::same(8))
            .corner_radius(4.0)
    };
    let pill = |ui: &mut egui::Ui, text: &str, col: Color32| {
        egui::Frame::new()
            .fill(col.gamma_multiply(0.18))
            .stroke(egui::Stroke::new(1.0, col))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .corner_radius(8.0)
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(RichText::new(text).size(11.5).strong().color(col))
                        .wrap_mode(egui::TextWrapMode::Extend),
                );
            });
    };
    let row = |ui: &mut egui::Ui, mark: &str, col: Color32, who: &str, words: &str| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(mark).size(12.0).color(col));
            if !who.is_empty() {
                ui.label(RichText::new(who).size(12.0).strong().color(SPEAKER));
            }
            ui.label(RichText::new(words).size(12.0).color(ink));
        });
    };
    let reader = engine_script::michaelmas::reader(world);
    frame(
        Color32::from_rgb(0x12, 0x10, 0x0c),
        Color32::from_rgb(0x8a, 0x6a, 0x3e),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("The Michaelmas court")
                    .strong()
                    .size(14.0)
                    .color(SPEAKER),
            );
            ui.label(
                RichText::new("the year's account, a reeve for the next, the year hired")
                    .size(12.5)
                    .color(ink),
            );
        });
        ui.horizontal_wrapped(|ui| {
            let (t, c) = match s.account.as_str() {
                "true" => (format!("{} quit: the tallies fit", d.reeve), ODDS_GOOD),
                "found" => (
                    format!("roll disallowed: {} loaves short", s.owed),
                    ODDS_GOOD,
                ),
                "vouched" => ("you swore to a false roll".to_string(), ODDS_BAD),
                "quiet" => ("a false roll stood, and you knew".to_string(), ODDS_BAD),
                "passed" => ("the roll read without you".to_string(), theme::TEXT_DIM),
                _ if s.began => ("the court is sitting".to_string(), WHEN),
                _ if s.asked => ("you said you'd keep suit".to_string(), hazel),
                _ => ("the reeve is asking".to_string(), theme::TEXT_DIM),
            };
            pill(ui, &t, c);
            if !s.reeve.is_empty() {
                pill(ui, &format!("reeve for the year: {}", s.reeve), hazel);
            }
            if s.vill_paid {
                pill(ui, "the vill paid a penny a house", theme::TEXT_DIM);
            }
        });
        ui.label(
            RichText::new(format!(
                "Day {}, the court at {} under the oak; {} reads the roll, {} renders it, {} \
                 holds the foil; the homage's foreman {}.",
                d.day,
                engine_script::case::hour_words(d.h("account", 9.0)),
                reader,
                d.reeve,
                d.hayward,
                d.foreman
            ))
            .size(12.0)
            .color(ink),
        );
        // The tally: the reeve's stock above, the hayward's foil below, a notch a loaf. Laid
        // together, a notch on one that isn't on the other shows.
        if charged > 0 {
            ui.add_space(6.0);
            let laid = matches!(s.account.as_str(), "true" | "found");
            let w = ui.available_width();
            let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 46.0), egui::Sense::hover());
            let p = ui.painter();
            let stick = |y: f32, h: f32| {
                egui::Rect::from_min_size(
                    egui::pos2(rect.left() + 4.0, y),
                    egui::vec2(rect.width() - 8.0, h),
                )
            };
            let stock = stick(rect.top() + 4.0, 16.0);
            let foil_r = stick(rect.top() + 24.0, 16.0);
            p.rect_filled(stock, 3.0, Color32::from_rgb(0x6a, 0x52, 0x34));
            p.rect_filled(foil_r, 3.0, Color32::from_rgb(0x7a, 0x60, 0x3e));
            let n = charged.max(foil) as f32;
            let x_of = |i: u64| stock.left() + 18.0 + (stock.width() - 36.0) * i as f32 / n;
            for i in 0..charged {
                let x = x_of(i);
                let odd = i >= foil;
                let col = if odd && laid {
                    ODDS_BAD
                } else {
                    Color32::from_rgb(0x2a, 0x1e, 0x12)
                };
                p.line_segment(
                    [
                        egui::pos2(x - 3.0, stock.bottom()),
                        egui::pos2(x, stock.top() + 5.0),
                    ],
                    egui::Stroke::new(2.0, col),
                );
                p.line_segment(
                    [
                        egui::pos2(x + 3.0, stock.bottom()),
                        egui::pos2(x, stock.top() + 5.0),
                    ],
                    egui::Stroke::new(2.0, col),
                );
            }
            for i in 0..foil {
                let x = x_of(i);
                p.line_segment(
                    [
                        egui::pos2(x - 3.0, foil_r.top()),
                        egui::pos2(x, foil_r.bottom() - 5.0),
                    ],
                    egui::Stroke::new(2.0, Color32::from_rgb(0x2a, 0x1e, 0x12)),
                );
                p.line_segment(
                    [
                        egui::pos2(x + 3.0, foil_r.top()),
                        egui::pos2(x, foil_r.bottom() - 5.0),
                    ],
                    egui::Stroke::new(2.0, Color32::from_rgb(0x2a, 0x1e, 0x12)),
                );
            }
            ui.label(
                RichText::new(format!(
                    "The boon bread: {charged} loaves on {}'s stock, {foil} on {}'s foil{}.",
                    d.reeve,
                    d.hayward,
                    if charged == foil {
                        ": they fit, notch for notch".to_string()
                    } else if laid {
                        format!(": {} notches with no match", charged - foil)
                    } else {
                        String::new()
                    }
                ))
                .size(11.5)
                .color(theme::TEXT_DIM),
            );
        }
        // The stations as a track.
        ui.add_space(6.0);
        let n = d.stations.len().max(1);
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 22.0), egui::Sense::hover());
        let p = ui.painter();
        let x_of = |i: usize| {
            rect.left() + 11.0 + (rect.width() - 22.0) * i as f32 / (n.max(2) - 1) as f32
        };
        let y = rect.center().y;
        p.line_segment(
            [egui::pos2(x_of(0), y), egui::pos2(x_of(n - 1), y)],
            egui::Stroke::new(2.0, Color32::from_rgb(0x4a, 0x40, 0x26)),
        );
        for (i, st) in d.stations.iter().enumerate() {
            let c = egui::pos2(x_of(i), y);
            let reached = s.reached.contains(&st.id);
            let kept = s.kept.contains(&st.id);
            if reached {
                if i > 0 {
                    p.line_segment(
                        [egui::pos2(x_of(i - 1), y), c],
                        egui::Stroke::new(2.0, hazel.gamma_multiply(0.7)),
                    );
                }
                p.circle_filled(
                    c,
                    7.0,
                    if kept {
                        hazel
                    } else {
                        Color32::from_rgb(0x5a, 0x52, 0x40)
                    },
                );
            } else {
                p.circle_filled(c, 7.0, Color32::from_rgb(0x1a, 0x18, 0x12));
                let next = i == s.next;
                p.circle_stroke(
                    c,
                    7.0,
                    egui::Stroke::new(
                        if next { 2.0 } else { 1.0 },
                        if next { WHEN } else { theme::TEXT_DIM },
                    ),
                );
            }
        }
    });
    // Station by station.
    ui.add_space(6.0);
    frame(
        Color32::from_rgb(0x12, 0x10, 0x0c),
        Color32::from_rgb(0x6a, 0x5c, 0x40),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new("Station by station")
                .strong()
                .size(14.0)
                .color(SPEAKER),
        );
        for (i, st) in d.stations.iter().enumerate() {
            let reached = s.reached.contains(&st.id);
            let kept = s.kept.contains(&st.id);
            let hour = engine_script::case::hour_words(st.h);
            let l = &d.lure;
            let what: String = match st.kind.as_str() {
                "account" => match s.account.as_str() {
                    "true" => format!("{}'s roll true to the tally: quit", d.reeve),
                    "found" => format!(
                        "{} loaves disallowed; {} can't pay, the vill answers",
                        s.owed, d.reeve
                    ),
                    "vouched" => "you swore to the roll; it stood".into(),
                    "quiet" => "you held your tongue; the roll stood".into(),
                    "passed" => "the roll stood".into(),
                    _ => "the reeve's roll read against the tallies".into(),
                },
                "choose" => {
                    let named = if s.named.is_empty() {
                        "the homage names three".to_string()
                    } else {
                        format!("named {}", s.named.join(", "))
                    };
                    let how = match s.chose.as_str() {
                        "again" => "taken again, a clean roll",
                        "better" => "the better taken: the most land",
                        "holder" => "taken on your word",
                        "poor" => "taken on your word; the vill answers",
                        "struck" => "the richest struck for the shrine's sheaves",
                        _ => "",
                    };
                    if s.reeve.is_empty() {
                        named
                    } else {
                        format!("{named}: {} {how}", s.reeve)
                    }
                }
                "fair" => match s.lure.as_str() {
                    "statute" | "constable" => format!(
                        "{} offered {} {} shillings; held to the statute's {}",
                        l.by, l.who, l.offer, l.statute
                    ),
                    "sold" => format!(
                        "{} went to {} for {} shillings, twice the statute",
                        l.who, l.by, l.offer
                    ),
                    "seen" => format!(
                        "{} bids {} shillings for {}'s carter",
                        l.by, l.offer, l.from
                    ),
                    "passed" => format!("{} went to {}", l.who, l.by),
                    _ => "the hiring: the statute's wages cried".into(),
                },
                "ribbons" => match s.ash.as_str() {
                    "you" => format!("you fastened {}", d.seeker),
                    "corin" => format!("{} went to {} as their carter", d.seeker, l.from),
                    "orm" => format!("{} fastened {}", d.hires_seeker, d.seeker),
                    "unhired" | "passed" => format!("{} stood all day unhired", d.seeker),
                    _ => "the hired in ribbons, the year bound".into(),
                },
                _ => String::new(),
            };
            let (mark, col) = if kept {
                ("✔", ODDS_GOOD)
            } else if reached {
                ("×", theme::TEXT_DIM)
            } else if i == s.next && s.began {
                ("»", WHEN)
            } else {
                ("·", theme::TEXT_DIM)
            };
            let name = if reached || kept {
                st.name.clone()
            } else {
                format!("{} ({hour})", st.name)
            };
            row(ui, mark, col, &name, &what);
        }
        // The servants at the hiring, by their tokens; ribbons on the hired.
        if s.reached
            .iter()
            .any(|r| d.station("fair").is_some_and(|f| &f.id == r))
        {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for sv in &d.servants {
                    let hired = s.hired.contains(&sv.who);
                    let t = format!("{} · {} ({})", sv.who, sv.token, sv.trade);
                    pill(ui, &t, if hired { ribbon } else { theme::TEXT_DIM });
                }
                if !d.seeker.is_empty() {
                    let hired = s.hired.contains(&d.seeker);
                    let t = format!("{} · mop head (no trade)", d.seeker);
                    pill(ui, &t, if hired { ribbon } else { theme::TEXT_DIM });
                }
            });
        }
    });
    ui.label(
        RichText::new(
            "At Michaelmas the reeve rendered the year's account against the tallies (nothing \
             to pass \"unless by tally and good witness\"); the vill answered for the reeve it \
             chose; the homage named two or three and the lord took the better; and servants \
             stood at the hiring with the tokens of their trades, bound for a year by the \
             fasten-penny (the Seneschaucy; Redgrave 1260; Coltishall 1309; the Statute of \
             Labourers 1351).",
        )
        .italics()
        .size(11.5)
        .color(theme::TEXT_DIM),
    );
    if !s.notes.is_empty() {
        ui.add_space(4.0);
        for n in s.notes.iter().rev().take(4) {
            ui.label(RichText::new(n).size(11.5).color(theme::TEXT_DIM));
        }
    }
}

/// Martinmas (Round 75): the pigs counted into the wood house by house (notched on the
/// reeve's stock and the player's foil, rings in their snouts or not), the stations as a
/// track, rent day's debtor and the beast distrained, and where the last share went.
fn mt_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::martinmas::{Martinmas, asking, defs, reeve};
    let Some(s) = world.get_resource::<Martinmas>().cloned() else {
        return;
    };
    let d = defs(world);
    if d.is_empty() || (!s.asked && !s.began && !s.ended && !asking(world)) {
        return;
    }
    let reeve = reeve(world);
    ui.add_space(8.0);
    let top = ui.vertical(|ui| heading(ui, "Martinmas")).response;
    if tab.scroll_to.as_deref() == Some("martinmas") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let ink = Color32::from_rgb(0xe6, 0xdc, 0xc8);
    let hazel = Color32::from_rgb(0xc8, 0xa0, 0x6a);
    let pork = Color32::from_rgb(0x9a, 0x7a, 0x6a);
    let iron = Color32::from_rgb(0xa8, 0xb0, 0xb8);
    let frame = |fill: Color32, edge: Color32| {
        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, edge))
            .inner_margin(egui::Margin::same(8))
            .corner_radius(4.0)
    };
    let pill = |ui: &mut egui::Ui, text: &str, col: Color32| {
        egui::Frame::new()
            .fill(col.gamma_multiply(0.18))
            .stroke(egui::Stroke::new(1.0, col))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .corner_radius(8.0)
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(RichText::new(text).size(11.5).strong().color(col))
                        .wrap_mode(egui::TextWrapMode::Extend),
                );
            });
    };
    let row = |ui: &mut egui::Ui, mark: &str, col: Color32, who: &str, words: &str| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(mark).size(12.0).color(col));
            if !who.is_empty() {
                ui.label(RichText::new(who).size(12.0).strong().color(SPEAKER));
            }
            ui.label(RichText::new(words).size(12.0).color(ink));
        });
    };
    frame(
        Color32::from_rgb(0x12, 0x10, 0x0c),
        Color32::from_rgb(0x8a, 0x6a, 0x3e),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("The pannage")
                    .strong()
                    .size(14.0)
                    .color(SPEAKER),
            );
            ui.label(
                RichText::new("a penny a pig for the mast, and iron in every snout")
                    .size(12.5)
                    .color(ink),
            );
        });
        ui.horizontal_wrapped(|ui| {
            let (t, c) = match s.count.as_str() {
                "true" => ("a true tally: every snout notched".to_string(), ODDS_GOOD),
                "let" => ("you notched what they said".to_string(), WHEN),
                "bribed" => ("a penny in your hand, a short foil".to_string(), ODDS_BAD),
                "passed" => ("the pigs went in on one tally".to_string(), theme::TEXT_DIM),
                "seen" => ("the houses at the gate".to_string(), WHEN),
                _ if s.asked => ("you said you'd keep the second tally".to_string(), hazel),
                _ => ("the reeve is asking".to_string(), theme::TEXT_DIM),
            };
            pill(ui, &t, c);
            let rings = match s.rings.as_str() {
                "rung" => Some(("you paid for the rings", ODDS_GOOD)),
                "pinfold" | "passed" => Some(("unringed: to the pinfold", WHEN)),
                "unringed" => Some(("let in unringed", ODDS_BAD)),
                _ => None,
            };
            if let Some((t, c)) = rings {
                pill(ui, t, c);
            }
            pill(ui, &format!("reeve for the year: {reeve}"), hazel);
        });
        ui.label(
            RichText::new(format!(
                "Day {}, the gate at {}; {} counts the pigs in, {} keeps the custom, {} has the \
                 horn. Martinmas, day {}: the rent at {} under the oak, the killing at {}.",
                d.pannage_day,
                engine_script::case::hour_words(d.h("pannage", 8.0)),
                reeve,
                d.hayward,
                d.swineherd,
                d.day,
                engine_script::case::hour_words(d.h("rent", 9.0)),
                engine_script::case::hour_words(d.h("slaughter", 13.0)),
            ))
            .size(12.0)
            .color(ink),
        );
        // House by house: a pig for every one driven, filled once notched; the pigs driven
        // but never notched ring red once the count is done; iron in the snout or none.
        if s.began {
            ui.add_space(6.0);
            let settled = !matches!(s.count.as_str(), "" | "seen");
            for h in &d.houses {
                let notched = if h.says() < h.pigs && s.count == "true" {
                    h.pigs
                } else {
                    h.says()
                };
                ui.horizontal(|ui| {
                    ui.add_sized(
                        egui::vec2(110.0, 16.0),
                        egui::Label::new(RichText::new(&h.who).size(12.0).color(SPEAKER)),
                    );
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(18.0 * h.pigs as f32 + 4.0, 16.0),
                        egui::Sense::hover(),
                    );
                    let p = ui.painter();
                    for k in 0..h.pigs {
                        let c = egui::pos2(rect.left() + 10.0 + 18.0 * k as f32, rect.center().y);
                        let body = egui::Rect::from_center_size(c, egui::vec2(14.0, 9.0));
                        if k < notched {
                            p.rect_filled(body, 4.5, pork);
                        } else {
                            p.rect_stroke(
                                body,
                                4.5,
                                egui::Stroke::new(
                                    1.5,
                                    if settled { ODDS_BAD } else { theme::TEXT_DIM },
                                ),
                                egui::StrokeKind::Inside,
                            );
                        }
                        // The snout, and its ring.
                        let snout = egui::pos2(body.right() + 1.0, c.y);
                        let ringed = !h.unringed || s.rings == "rung";
                        p.circle_stroke(
                            snout,
                            2.2,
                            egui::Stroke::new(
                                1.2,
                                if ringed {
                                    iron
                                } else {
                                    Color32::from_rgb(0x4a, 0x3a, 0x30)
                                },
                            ),
                        );
                    }
                    let mut words = format!("drove {}", h.pigs);
                    if h.says() < h.pigs {
                        words.push_str(&format!(", says {}", h.says()));
                    }
                    if h.unringed {
                        words.push_str(match s.rings.as_str() {
                            "rung" => ", rung at the gate",
                            "pinfold" | "passed" => ", in the pinfold",
                            "unringed" => ", rooting unringed",
                            _ => ", no rings",
                        });
                    }
                    ui.label(RichText::new(words).size(11.5).color(theme::TEXT_DIM));
                });
            }
            ui.label(
                RichText::new(format!(
                    "{} notches on {}'s stock, {} on your foil: {} pennies to the lord.",
                    s.stock,
                    reeve,
                    s.foil,
                    s.stock * d.penny()
                ))
                .size(11.5)
                .color(theme::TEXT_DIM),
            );
        }
        // The stations as a track.
        ui.add_space(6.0);
        let n = d.stations.len().max(1);
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 22.0), egui::Sense::hover());
        let p = ui.painter();
        let x_of = |i: usize| {
            rect.left() + 11.0 + (rect.width() - 22.0) * i as f32 / (n.max(2) - 1) as f32
        };
        let y = rect.center().y;
        p.line_segment(
            [egui::pos2(x_of(0), y), egui::pos2(x_of(n - 1), y)],
            egui::Stroke::new(2.0, Color32::from_rgb(0x4a, 0x40, 0x26)),
        );
        for (i, st) in d.stations.iter().enumerate() {
            let c = egui::pos2(x_of(i), y);
            let reached = s.reached.contains(&st.id);
            let kept = s.kept.contains(&st.id);
            if reached {
                if i > 0 {
                    p.line_segment(
                        [egui::pos2(x_of(i - 1), y), c],
                        egui::Stroke::new(2.0, hazel.gamma_multiply(0.7)),
                    );
                }
                p.circle_filled(
                    c,
                    7.0,
                    if kept {
                        hazel
                    } else {
                        Color32::from_rgb(0x5a, 0x52, 0x40)
                    },
                );
            } else {
                p.circle_filled(c, 7.0, Color32::from_rgb(0x1a, 0x18, 0x12));
                let next = i == s.next;
                p.circle_stroke(
                    c,
                    7.0,
                    egui::Stroke::new(
                        if next { 2.0 } else { 1.0 },
                        if next { WHEN } else { theme::TEXT_DIM },
                    ),
                );
            }
        }
    });
    // Station by station.
    ui.add_space(6.0);
    frame(
        Color32::from_rgb(0x12, 0x10, 0x0c),
        Color32::from_rgb(0x6a, 0x5c, 0x40),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new("Station by station")
                .strong()
                .size(14.0)
                .color(SPEAKER),
        );
        let short = d.short().cloned().unwrap_or_default();
        let unringed = d.unringed().cloned().unwrap_or_default();
        for (i, st) in d.stations.iter().enumerate() {
            let reached = s.reached.contains(&st.id);
            let kept = s.kept.contains(&st.id);
            let hour = engine_script::case::hour_words(st.h);
            let what: String = match st.kind.as_str() {
                "pannage" => {
                    let count = match s.count.as_str() {
                        "true" => format!("{} paid for all {}", short.who, short.pigs),
                        "let" | "bribed" | "passed" => {
                            format!("{} paid for {} of {}", short.who, short.says(), short.pigs)
                        }
                        _ => format!("{} pigs into the chase for the mast", d.pigs()),
                    };
                    let rings = match s.rings.as_str() {
                        "rung" => format!("; {}'s pigs rung at the gate", unringed.who),
                        "pinfold" | "passed" => {
                            format!("; {}'s unringed pigs to the pinfold", unringed.who)
                        }
                        "unringed" => format!("; {}'s pigs in unringed", unringed.who),
                        _ => String::new(),
                    };
                    format!("{count}{rings}")
                }
                "rent" => {
                    let beast = if s.taken == "ox" {
                        "the plough ox"
                    } else {
                        "the pig"
                    };
                    match s.rent.as_str() {
                        "none" => "every house paid".into(),
                        "paid" => format!("you paid {}'s {} pennies", s.debtor, s.owed),
                        "grace" => format!("{} given till Christmas", s.debtor),
                        "pig" | "ox" | "passed" if !s.taken.is_empty() => {
                            format!("{} can't pay: {beast} to the pinfold", s.debtor)
                        }
                        "seen" => format!("{} can't pay {} pennies", s.debtor, s.owed),
                        _ => "the rent under the oak".into(),
                    }
                }
                "slaughter" => match s.share.as_str() {
                    "poor" => format!("the last share to {}'s door", d.poor),
                    "debtor" => format!("the last share to {}", s.debtor),
                    "reeve" => format!("the last share to {reeve}'s table"),
                    "kept" => "you kept the last share".into(),
                    "passed" => "the last share went where it always goes".into(),
                    _ => "the mart cow and the pig; puddings round the doors".into(),
                },
                _ => String::new(),
            };
            let (mark, col) = if kept {
                ("✔", ODDS_GOOD)
            } else if reached {
                ("×", theme::TEXT_DIM)
            } else if i == s.next && s.began {
                ("»", WHEN)
            } else {
                ("·", theme::TEXT_DIM)
            };
            let name = if reached || kept {
                st.name.clone()
            } else {
                format!("{} ({hour})", st.name)
            };
            row(ui, mark, col, &name, &what);
        }
    });
    ui.label(
        RichText::new(
            "Pigs went into the lord's wood for the mast from Michaelmas to Martinmas, a penny \
             a pig and iron rings in their noses, and an unringed pig went to the pinfold; \
             Martinmas was a rent day, and a distress taken for rent had to be reasonable; then \
             the killing, the beef hung in the chimney and the puddings sent round, and Martin's \
             half cloak at the gate of Amiens (the Yalding custumal; Earls Colne 1453; the \
             Statute of Marlborough 1267; Hone; Sulpicius Severus).",
        )
        .italics()
        .size(11.5)
        .color(theme::TEXT_DIM),
    );
    if !s.notes.is_empty() {
        ui.add_space(4.0);
        for n in s.notes.iter().rev().take(4) {
            ui.label(RichText::new(n).size(11.5).color(theme::TEXT_DIM));
        }
    }
}

/// Christmas (Round 76): the Yule log and the fire it makes, the Christmas hens house by house,
/// the rent given grace at Martinmas, the lord's two candles burning down, the cloth, and the
/// stations from Christmas Eve to the plough.
fn ch_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::christmas::{Christmas, asking, defs, reeve};
    let Some(s) = world.get_resource::<Christmas>().cloned() else {
        return;
    };
    let d = defs(world);
    if d.is_empty() || (!s.asked && !s.began && !s.ended && !asking(world)) {
        return;
    }
    let reeve = reeve(world);
    let now = engine_script::quest_world::game_hours(world);
    ui.add_space(8.0);
    let top = ui.vertical(|ui| heading(ui, "Christmas")).response;
    if tab.scroll_to.as_deref() == Some("christmas") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let ink = Color32::from_rgb(0xe6, 0xdc, 0xc8);
    let holly = Color32::from_rgb(0x6a, 0xa8, 0x5a);
    let berry = Color32::from_rgb(0xc8, 0x3a, 0x30);
    let flame = Color32::from_rgb(0xf0, 0xb0, 0x48);
    let wax = Color32::from_rgb(0xe8, 0xdc, 0xb8);
    let hen = Color32::from_rgb(0xa8, 0x70, 0x40);
    let copper = Color32::from_rgb(0xc8, 0x8a, 0x4a);
    let frame = |fill: Color32, edge: Color32| {
        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, edge))
            .inner_margin(egui::Margin::same(8))
            .corner_radius(4.0)
    };
    let pill = |ui: &mut egui::Ui, text: &str, col: Color32| {
        egui::Frame::new()
            .fill(col.gamma_multiply(0.18))
            .stroke(egui::Stroke::new(1.0, col))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .corner_radius(8.0)
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(RichText::new(text).size(11.5).strong().color(col))
                        .wrap_mode(egui::TextWrapMode::Extend),
                );
            });
    };
    let row = |ui: &mut egui::Ui, mark: &str, col: Color32, who: &str, words: &str| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(mark).size(12.0).color(col));
            if !who.is_empty() {
                ui.label(RichText::new(who).size(12.0).strong().color(SPEAKER));
            }
            ui.label(RichText::new(words).size(12.0).color(ink));
        });
    };
    frame(
        Color32::from_rgb(0x10, 0x12, 0x0e),
        Color32::from_rgb(0x4a, 0x7a, 0x44),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("The Twelve Days")
                    .strong()
                    .size(14.0)
                    .color(SPEAKER),
            );
            ui.label(
                RichText::new("a fowl or a penny with the rent, and dinner in the lord's hall")
                    .size(12.5)
                    .color(ink),
            );
        });
        ui.horizontal_wrapped(|ui| {
            let (t, c) = match s.yule.as_str() {
                "dead" => ("the dead oak, on every back", ODDS_GOOD),
                "gerda" => ("the dead oak, and a faggot for the poor house", ODDS_GOOD),
                "green" => ("the standing ash felled", ODDS_BAD),
                "passed" => ("the reeve felled the ash", ODDS_BAD),
                "late" => ("the oak came in late", WHEN),
                "seen" => ("at the chase", WHEN),
                _ if s.asked => ("you said you'd carry the log", holly),
                _ => ("the keeper is asking", theme::TEXT_DIM),
            };
            pill(ui, t, c);
            match s.fire() {
                "bright" => pill(ui, "the hall fire: bright", flame),
                "smoke" => pill(ui, "the hall fire: green wood smoking", theme::TEXT_DIM),
                "low" => pill(ui, "the hall fire: low", WHEN),
                _ => {}
            }
            let due = match s.due.as_str() {
                "paid" => Some(("the rent paid for them", ODDS_GOOD)),
                "twelve" => Some(("grace for the Twelve Days", WHEN)),
                "ploughed" => Some(("the plough pennies paid it", ODDS_GOOD)),
                "pot" | "passed" => Some(("the brass pot taken", ODDS_BAD)),
                "seen" => Some(("a rent due from Martinmas", WHEN)),
                _ => None,
            };
            if let Some((t, c)) = due {
                pill(ui, t, c);
            }
            pill(ui, &format!("reeve: {reeve}"), holly);
        });
        ui.label(
            RichText::new(format!(
                "Christmas Eve, day {}: the Yule log out of the chase at {} with {}, the hens \
                 under the oak at {}. Christmas Day: the lord's dinner at {}, {} serving. The \
                 plough goes out on day {}.",
                d.eve,
                engine_script::case::hour_words(d.h("yule", 9.0)),
                d.foreman,
                engine_script::case::hour_words(d.h("hens", 15.0)),
                engine_script::case::hour_words(d.h("dinner", 12.0)),
                d.keeper,
                d.plough_day,
            ))
            .size(12.0)
            .color(ink),
        );
        // House by house: a hen, or a penny for one; filled once brought.
        ui.add_space(6.0);
        let brought = s.hens + s.pennies > 0;
        for h in &d.houses {
            ui.horizontal(|ui| {
                ui.add_sized(
                    egui::vec2(110.0, 16.0),
                    egui::Label::new(RichText::new(&h.who).size(12.0).color(SPEAKER)),
                );
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(22.0, 16.0), egui::Sense::hover());
                let p = ui.painter();
                let c = rect.center();
                if h.hen {
                    let body = egui::Rect::from_center_size(c, egui::vec2(13.0, 9.0));
                    if brought {
                        p.rect_filled(body, 4.5, hen);
                    } else {
                        p.rect_stroke(
                            body,
                            4.5,
                            egui::Stroke::new(1.2, theme::TEXT_DIM),
                            egui::StrokeKind::Inside,
                        );
                    }
                    p.circle_filled(egui::pos2(body.right() + 1.5, c.y - 4.0), 2.6, hen);
                    p.circle_filled(egui::pos2(body.right() + 1.5, c.y - 7.0), 1.6, berry);
                } else if brought {
                    p.circle_filled(c, 5.5, copper);
                } else {
                    p.circle_stroke(c, 5.5, egui::Stroke::new(1.2, theme::TEXT_DIM));
                }
                let mut words = if h.hen {
                    "a hen".to_string()
                } else {
                    "a penny for a hen".to_string()
                };
                if h.who == s.debtor {
                    words.push_str(&match s.due.as_str() {
                        "paid" => format!("; {} pennies paid by you", s.owed),
                        "twelve" => format!("; {} pennies at the plough", s.owed),
                        "ploughed" => "; the plough paid the rent".to_string(),
                        "pot" | "passed" => "; the brass pot taken".to_string(),
                        _ => format!("; owes {} from Martinmas", s.owed),
                    });
                }
                if h.who == d.poor && s.faggot {
                    words.push_str("; a faggot for the fire");
                }
                ui.label(RichText::new(words).size(11.5).color(theme::TEXT_DIM));
            });
        }
        // The lord's two candles, burning one after the other.
        if s.lit > 0.0 {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let ch = d.candle_h();
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(52.0, 44.0), egui::Sense::hover());
                let p = ui.painter();
                for k in 0..2 {
                    let start = s.lit + ch * k as f64;
                    let left = if s.out {
                        0.0
                    } else {
                        (1.0 - ((now - start) / ch).clamp(0.0, 1.0)) as f32
                    };
                    let x = rect.left() + 12.0 + 26.0 * k as f32;
                    let base = rect.bottom() - 2.0;
                    let h = 30.0 * left;
                    let body = egui::Rect::from_min_max(
                        egui::pos2(x - 4.0, base - h.max(1.0)),
                        egui::pos2(x + 4.0, base),
                    );
                    p.rect_filled(body, 1.0, wax);
                    let burning = left > 0.0 && now >= start;
                    if burning {
                        p.circle_filled(egui::pos2(x, body.top() - 4.0), 3.2, flame);
                    }
                }
                let words = match s.candle(now, ch) {
                    1 => "the first candle burning: they sit and drink",
                    2 => "the second candle burning",
                    3 => "both candles out, and the drinking done",
                    _ => "",
                };
                let cloth = match s.cloth.as_str() {
                    "cloth" => format!("; your cloth went home with {}", d.poor),
                    "share" => format!("; you and {} shared a cloth", d.poor),
                    "none" | "passed" => format!("; {} at the door end", d.poor),
                    "seen" => format!("; {} has no cloth", d.poor),
                    _ => String::new(),
                };
                ui.label(
                    RichText::new(format!("{words}{cloth}"))
                        .size(12.0)
                        .color(ink),
                );
            });
        }
        // The stations as a track.
        ui.add_space(6.0);
        let n = d.stations.len().max(1);
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 22.0), egui::Sense::hover());
        let p = ui.painter();
        let x_of = |i: usize| {
            rect.left() + 11.0 + (rect.width() - 22.0) * i as f32 / (n.max(2) - 1) as f32
        };
        let y = rect.center().y;
        p.line_segment(
            [egui::pos2(x_of(0), y), egui::pos2(x_of(n - 1), y)],
            egui::Stroke::new(2.0, Color32::from_rgb(0x2e, 0x44, 0x2a)),
        );
        for (i, st) in d.stations.iter().enumerate() {
            let c = egui::pos2(x_of(i), y);
            let reached = s.reached.contains(&st.id);
            let kept = s.kept.contains(&st.id);
            if reached {
                if i > 0 {
                    p.line_segment(
                        [egui::pos2(x_of(i - 1), y), c],
                        egui::Stroke::new(2.0, holly.gamma_multiply(0.7)),
                    );
                }
                p.circle_filled(
                    c,
                    7.0,
                    if kept {
                        holly
                    } else {
                        Color32::from_rgb(0x44, 0x50, 0x40)
                    },
                );
                if kept {
                    p.circle_filled(c + egui::vec2(4.0, -4.0), 2.4, berry);
                }
            } else {
                p.circle_filled(c, 7.0, Color32::from_rgb(0x12, 0x18, 0x12));
                let next = i == s.next;
                p.circle_stroke(
                    c,
                    7.0,
                    egui::Stroke::new(
                        if next { 2.0 } else { 1.0 },
                        if next { WHEN } else { theme::TEXT_DIM },
                    ),
                );
            }
        }
    });
    // Station by station.
    ui.add_space(6.0);
    frame(
        Color32::from_rgb(0x10, 0x12, 0x0e),
        Color32::from_rgb(0x44, 0x5a, 0x40),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new("Station by station")
                .strong()
                .size(14.0)
                .color(SPEAKER),
        );
        for (i, st) in d.stations.iter().enumerate() {
            let reached = s.reached.contains(&st.id);
            let kept = s.kept.contains(&st.id);
            let hour = engine_script::case::hour_words(st.h);
            let what: String = match st.kind.as_str() {
                "yule" => match s.yule.as_str() {
                    "dead" => "the dead oak limb carried in by noon".into(),
                    "gerda" => format!("the dead oak, and a faggot for {}", d.poor),
                    "green" => "the standing ash felled: the lord's timber".into(),
                    "passed" => format!("{reeve} had the standing ash down"),
                    "late" => "the dead oak came in late".into(),
                    _ => "the Yule log out of the chase".into(),
                },
                "hens" => {
                    let pennies = match s.pennies {
                        1 => "a penny".to_string(),
                        n => format!("{n} pennies"),
                    };
                    let hens = format!("{} hens and {pennies}", s.hens);
                    match s.due.as_str() {
                        "none" => format!("{hens}; nothing owing"),
                        "paid" => format!("{hens}; you paid {}'s {} pennies", s.debtor, s.owed),
                        "twelve" | "ploughed" => {
                            format!("{hens}; {} given the Twelve Days", s.debtor)
                        }
                        "pot" | "passed" => format!("{hens}; {}'s pot taken", s.debtor),
                        "seen" => format!("{hens}; {} owes {} pennies", s.debtor, s.owed),
                        _ => "a fowl or a penny from every house".into(),
                    }
                }
                "dinner" => match s.cloth.as_str() {
                    "cloth" => format!("{} took your cloth home, and what was on it", d.poor),
                    "share" => format!("you and {} ate off one cloth", d.poor),
                    "none" | "passed" => format!("{} ate at the door end", d.poor),
                    _ => "faggots on the fire, two candles, two kinds of meat".into(),
                },
                "plough" => match s.due.as_str() {
                    "ploughed" => format!("the plough pennies paid {}'s rent", s.debtor),
                    _ if s.ploughed => "the plough drawn forth; the works begin".into(),
                    _ => "the plough drawn forth".into(),
                },
                _ => String::new(),
            };
            let (mark, col) = if kept {
                ("✔", ODDS_GOOD)
            } else if reached {
                ("×", theme::TEXT_DIM)
            } else if i == s.next && s.began {
                ("»", WHEN)
            } else {
                ("·", theme::TEXT_DIM)
            };
            let name = if reached || kept {
                st.name.clone()
            } else {
                format!("{} ({hour})", st.name)
            };
            row(ui, mark, col, &name, &what);
        }
    });
    ui.label(
        RichText::new(
            "Christmas was a rent day, with a fowl or a penny from the bond tenants; no works \
             were owed in the Twelve Days; the tenants carried the Yule log and each brought a \
             faggot, a dish, a mug and a cloth to the lord's dinner, two candles burned while \
             they sat and drank, and the poorer took home what was left on their own cloth; \
             dead wood was taken by hook and crook; then the plough was drawn forth with ale \
             and food (Acklington; Glastonbury custumals; Bennett; Gies, after Wells; the Bodmin \
             petition; Bewley and Billingham 1296-7).",
        )
        .italics()
        .size(11.5)
        .color(theme::TEXT_DIM),
    );
    if !s.notes.is_empty() {
        ui.add_space(4.0);
        for n in s.notes.iter().rev().take(4) {
            ui.label(RichText::new(n).size(11.5).color(theme::TEXT_DIM));
        }
    }
}

/// Candlemas (Round 77): the candles at the shrine, the meadow put in defence with whatever
/// beast stays on it, the gap in its hedge, the lambing fold ewe by ewe and lamb by lamb, and
/// the stations from the candles to the count.
fn cm_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::candlemas::{Candlemas, asking, defs, reeve};
    let Some(s) = world.get_resource::<Candlemas>().cloned() else {
        return;
    };
    let d = defs(world);
    if d.is_empty() || (!s.asked && !s.began && !s.ended && !asking(world)) {
        return;
    }
    let reeve = reeve(world);
    ui.add_space(8.0);
    let top = ui.vertical(|ui| heading(ui, "Candlemas")).response;
    if tab.scroll_to.as_deref() == Some("candlemas") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let ink = Color32::from_rgb(0xe2, 0xe0, 0xd2);
    let grass = Color32::from_rgb(0x6c, 0x9a, 0x50);
    let bitten = Color32::from_rgb(0x8a, 0x7a, 0x48);
    let hedge = Color32::from_rgb(0x3c, 0x5a, 0x30);
    let hurdle = Color32::from_rgb(0xa8, 0x8a, 0x5a);
    let wool = Color32::from_rgb(0xe6, 0xe0, 0xcc);
    let horse_col = Color32::from_rgb(0x8a, 0x5a, 0x34);
    let wax = Color32::from_rgb(0xf0, 0xc8, 0x60);
    let frame = |fill: Color32, edge: Color32| {
        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, edge))
            .inner_margin(egui::Margin::same(8))
            .corner_radius(4.0)
    };
    let pill = |ui: &mut egui::Ui, text: &str, col: Color32| {
        egui::Frame::new()
            .fill(col.gamma_multiply(0.18))
            .stroke(egui::Stroke::new(1.0, col))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .corner_radius(8.0)
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(RichText::new(text).size(11.5).strong().color(col))
                        .wrap_mode(egui::TextWrapMode::Extend),
                );
            });
    };
    let row = |ui: &mut egui::Ui, mark: &str, col: Color32, who: &str, words: &str| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(mark).size(12.0).color(col));
            if !who.is_empty() {
                ui.label(RichText::new(who).size(12.0).strong().color(SPEAKER));
            }
            ui.label(RichText::new(words).size(12.0).color(ink));
        });
    };
    frame(
        Color32::from_rgb(0x0e, 0x12, 0x10),
        Color32::from_rgb(0x50, 0x74, 0x48),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("The meadow into defence")
                    .strong()
                    .size(14.0)
                    .color(SPEAKER),
            );
            ui.label(
                RichText::new("not a hoof on it from Candlemas to Lammas, and lambing in the fold")
                    .size(12.5)
                    .color(ink),
            );
        });
        ui.horizontal_wrapped(|ui| {
            match s.mead() {
                "kept" => pill(ui, "the meadow kept", ODDS_GOOD),
                "bitten" => pill(ui, "the meadow bitten", ODDS_BAD),
                _ if s.asked => pill(ui, "you said you'd help", grass),
                _ => pill(ui, "the hayward is asking", theme::TEXT_DIM),
            }
            let horse = match s.horse.as_str() {
                "driven" => Some(("the horse driven off", ODDS_GOOD)),
                "pound" => Some(("the horse in the pinfold", WHEN)),
                "left" | "passed" => Some(("the horse grazing on", ODDS_BAD)),
                "seen" => Some(("a horse on the meadow", WHEN)),
                _ => None,
            };
            let ewe = match s.ewe.as_str() {
                "truss" => Some(("a truss of hay for the ewe", ODDS_GOOD)),
                "verge" => Some(("the ewe on the lane verge", ODDS_GOOD)),
                "pound" | "passed" => Some(("the ewe to the pinfold", ODDS_BAD)),
                "seen" => Some(("a ewe with no hay", WHEN)),
                _ => None,
            };
            let gap = match s.gap.as_str() {
                "stopped" => Some(("the gap stopped", ODDS_GOOD)),
                "presented" => Some(("the gap presented", WHEN)),
                "left" | "passed" => Some(("the gap left open", ODDS_BAD)),
                "seen" => Some(("a gap in the hedge", WHEN)),
                _ => None,
            };
            for (t, c) in [horse, ewe, gap].into_iter().flatten() {
                pill(ui, t, c);
            }
            pill(ui, &format!("reeve: {reeve}"), grass);
        });
        ui.label(
            RichText::new(format!(
                "Candlemas, day {}: the candles at the shrine at {}, the meadow put in defence \
                 at {} with {}, the hedge at {}, the lambing fold at {} with {}, and the count \
                 at first light.",
                d.day,
                engine_script::case::hour_words(d.h("candles", 8.0)),
                engine_script::case::hour_words(d.h("mead", 10.0)),
                d.hayward,
                engine_script::case::hour_words(d.h("gap", 13.0)),
                engine_script::case::hour_words(d.h("fold", 20.0)),
                d.shepherd,
            ))
            .size(12.0)
            .color(ink),
        );
        // The meadow as a field: its hedge along the top with the gap, and whatever beast is
        // still on it.
        ui.add_space(6.0);
        let w = ui.available_width().min(360.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 64.0), egui::Sense::hover());
        let p = ui.painter();
        let field = egui::Rect::from_min_max(rect.min + egui::vec2(0.0, 8.0), rect.max);
        let eaten = s.mead() == "bitten";
        p.rect_filled(
            field,
            3.0,
            if eaten { bitten } else { grass }.gamma_multiply(0.45),
        );
        for k in 0..28 {
            let x = field.left() + 8.0 + (field.width() - 16.0) * (k as f32 + 0.5) / 28.0;
            let y = field.top() + 14.0 + 26.0 * ((k * 7 % 5) as f32 / 4.0);
            let h = if eaten && k % 3 != 0 { 2.0 } else { 6.0 };
            p.line_segment(
                [egui::pos2(x, y + h), egui::pos2(x + 1.0, y)],
                egui::Stroke::new(1.2, if eaten { bitten } else { grass }),
            );
        }
        let gap0 = field.left() + field.width() * 0.62;
        let gap1 = gap0 + 30.0;
        for (a, b) in [(field.left(), gap0), (gap1, field.right())] {
            p.line_segment(
                [egui::pos2(a, field.top()), egui::pos2(b, field.top())],
                egui::Stroke::new(5.0, hedge),
            );
        }
        match s.gap.as_str() {
            "stopped" => {
                for k in 0..4 {
                    let x = gap0 + 3.0 + 8.0 * k as f32;
                    p.line_segment(
                        [
                            egui::pos2(x, field.top() - 4.0),
                            egui::pos2(x, field.top() + 4.0),
                        ],
                        egui::Stroke::new(1.5, hurdle),
                    );
                }
                p.line_segment(
                    [egui::pos2(gap0, field.top()), egui::pos2(gap1, field.top())],
                    egui::Stroke::new(1.5, hurdle),
                );
            }
            "" => {}
            _ => {
                p.line_segment(
                    [egui::pos2(gap0, field.top()), egui::pos2(gap1, field.top())],
                    egui::Stroke::new(1.0, ODDS_BAD),
                );
            }
        }
        let beast = |p: &egui::Painter, c: egui::Pos2, col: Color32| {
            let body = egui::Rect::from_center_size(c, egui::vec2(20.0, 10.0));
            p.rect_filled(body, 4.0, col);
            p.circle_filled(egui::pos2(body.right() + 3.0, c.y - 3.0), 3.6, col);
            for dx in [-7.0, -3.0, 4.0, 8.0] {
                p.line_segment(
                    [
                        egui::pos2(c.x + dx, body.bottom()),
                        egui::pos2(c.x + dx, body.bottom() + 4.0),
                    ],
                    egui::Stroke::new(1.5, col),
                );
            }
        };
        if matches!(s.horse.as_str(), "seen" | "left" | "passed") {
            beast(
                p,
                egui::pos2(field.left() + 60.0, field.center().y + 4.0),
                horse_col,
            );
        }
        if s.ewe == "seen" {
            beast(
                p,
                egui::pos2(field.left() + 120.0, field.center().y + 8.0),
                wool,
            );
        }
        // The candles, the plough light among them.
        if s.began {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let n = d.houses.len() + usize::from(s.plough_light);
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(12.0 * n as f32 + 4.0, 22.0),
                    egui::Sense::hover(),
                );
                let p = ui.painter();
                for (k, who) in d
                    .houses
                    .iter()
                    .map(String::as_str)
                    .chain(s.plough_light.then_some("plough"))
                    .enumerate()
                {
                    let x = rect.left() + 8.0 + 12.0 * k as f32;
                    let lit = who != s.unlit;
                    let tall = if who == "plough" { 16.0 } else { 12.0 };
                    let body = egui::Rect::from_min_max(
                        egui::pos2(x - 2.5, rect.bottom() - tall),
                        egui::pos2(x + 2.5, rect.bottom()),
                    );
                    if lit {
                        p.rect_filled(body, 1.0, wax.gamma_multiply(0.8));
                        p.circle_filled(egui::pos2(x, body.top() - 3.0), 2.4, wax);
                    } else {
                        p.rect_stroke(
                            body,
                            1.0,
                            egui::Stroke::new(1.0, theme::TEXT_DIM),
                            egui::StrokeKind::Inside,
                        );
                    }
                }
                let mut words = format!("{} candles blessed", n - usize::from(!s.unlit.is_empty()));
                if s.plough_light {
                    words.push_str(", the plough light among them");
                }
                if !s.unlit.is_empty() {
                    words.push_str(&format!("; {} came without one", s.unlit));
                }
                ui.label(RichText::new(words).size(11.5).color(theme::TEXT_DIM));
            });
        }
        // The fold: ewe by ewe and lamb by lamb, the dead ewe and the dead lamb crossed.
        if !s.fold.is_empty() {
            ui.add_space(4.0);
            let ewes = d.ewes.max(1) as usize;
            let lambs = (d.lambs + u64::from(s.fostered())) as usize;
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width().min(360.0), 40.0),
                egui::Sense::hover(),
            );
            let p = ui.painter();
            let per = ((rect.width() - 8.0) / ewes as f32).min(11.0);
            for k in 0..ewes {
                let c = egui::pos2(rect.left() + 6.0 + per * k as f32, rect.top() + 10.0);
                if k + 1 == ewes {
                    p.circle_stroke(c, 4.0, egui::Stroke::new(1.0, theme::TEXT_DIM));
                    p.line_segment(
                        [c + egui::vec2(-4.0, -4.0), c + egui::vec2(4.0, 4.0)],
                        egui::Stroke::new(1.2, ODDS_BAD),
                    );
                } else {
                    p.circle_filled(c, 4.0, wool);
                }
            }
            for k in 0..lambs + 1 {
                let c = egui::pos2(rect.left() + 6.0 + per * k as f32, rect.top() + 28.0);
                if k == lambs {
                    p.circle_stroke(c, 2.8, egui::Stroke::new(1.0, theme::TEXT_DIM));
                    p.line_segment(
                        [c + egui::vec2(-3.0, -3.0), c + egui::vec2(3.0, 3.0)],
                        egui::Stroke::new(1.2, ODDS_BAD),
                    );
                } else {
                    p.circle_filled(c, 2.8, wool);
                }
            }
            let words = match s.fold.as_str() {
                "lantern" | "ewe" => format!(
                    "{} ewes and {lambs} lambs: one ewe died lambing, and her twin was set on \
                     the ewe whose lamb was born dead",
                    ewes - 1
                ),
                "home" | "passed" => format!(
                    "{} ewes and {lambs} lambs: one ewe died lambing, and her twin with no \
                     ewe to suck",
                    ewes - 1
                ),
                _ => format!("{ewes} ewes in the fold"),
            };
            ui.label(RichText::new(words).size(11.5).color(theme::TEXT_DIM));
        }
        // The stations as a track.
        ui.add_space(6.0);
        let n = d.stations.len().max(1);
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 22.0), egui::Sense::hover());
        let p = ui.painter();
        let x_of = |i: usize| {
            rect.left() + 11.0 + (rect.width() - 22.0) * i as f32 / (n.max(2) - 1) as f32
        };
        let y = rect.center().y;
        p.line_segment(
            [egui::pos2(x_of(0), y), egui::pos2(x_of(n - 1), y)],
            egui::Stroke::new(2.0, Color32::from_rgb(0x2a, 0x40, 0x2c)),
        );
        for (i, st) in d.stations.iter().enumerate() {
            let c = egui::pos2(x_of(i), y);
            let reached = s.reached.contains(&st.id);
            let kept = s.kept.contains(&st.id);
            if reached {
                if i > 0 {
                    p.line_segment(
                        [egui::pos2(x_of(i - 1), y), c],
                        egui::Stroke::new(2.0, grass.gamma_multiply(0.7)),
                    );
                }
                p.circle_filled(
                    c,
                    7.0,
                    if kept {
                        grass
                    } else {
                        Color32::from_rgb(0x44, 0x50, 0x40)
                    },
                );
            } else {
                p.circle_filled(c, 7.0, Color32::from_rgb(0x12, 0x18, 0x12));
                let next = i == s.next;
                p.circle_stroke(
                    c,
                    7.0,
                    egui::Stroke::new(
                        if next { 2.0 } else { 1.0 },
                        if next { WHEN } else { theme::TEXT_DIM },
                    ),
                );
            }
        }
    });
    // Station by station.
    ui.add_space(6.0);
    frame(
        Color32::from_rgb(0x0e, 0x12, 0x10),
        Color32::from_rgb(0x44, 0x5a, 0x40),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new("Station by station")
                .strong()
                .size(14.0)
                .color(SPEAKER),
        );
        for (i, st) in d.stations.iter().enumerate() {
            let reached = s.reached.contains(&st.id);
            let kept = s.kept.contains(&st.id);
            let hour = engine_script::case::hour_words(st.h);
            let what: String = match st.kind.as_str() {
                "candles" if !s.unlit.is_empty() => {
                    format!("every house a candle but {}", s.unlit)
                }
                "candles" => "every house a candle to be blessed".into(),
                "mead" => {
                    let horse = match s.horse.as_str() {
                        "driven" => format!("you drove {}'s horse off", d.horse_owner),
                        "pound" => format!("{}'s horse to the pinfold", d.horse_owner),
                        "left" | "passed" => format!("{}'s horse grazed on", d.horse_owner),
                        _ => "every beast off it till Lammas".into(),
                    };
                    match s.ewe.as_str() {
                        "truss" => format!("{horse}; you bought {} a truss of hay", d.poor),
                        "verge" => format!("{horse}; {}'s ewe on the lane verge", d.poor),
                        "pound" | "passed" => format!("{horse}; {}'s ewe to the pinfold", d.poor),
                        _ => horse,
                    }
                }
                "gap" => match s.gap.as_str() {
                    "stopped" => "you stopped it with hurdles".into(),
                    "presented" => format!("{} presented at the next court", d.gap_house),
                    "left" | "passed" => "left open: beasts in by night".into(),
                    _ => "a stretch of the hedge unmended".into(),
                },
                "fold" => match s.fold.as_str() {
                    "lantern" => "you held the lantern: the twin set on".into(),
                    "ewe" => "you held the ewe: the twin set on".into(),
                    "home" | "passed" => "the twin died".into(),
                    _ => "a night with the ewes".into(),
                },
                "count" => match s.count.as_str() {
                    "vouched" => format!("you vouched: {} had their lamb", d.shepherd),
                    "believed" => format!("{}'s word taken", d.shepherd),
                    "docked" => format!("{}'s lamb kept back for the ewe", d.shepherd),
                    _ => "one ewe short on the roll".into(),
                },
                _ => String::new(),
            };
            let (mark, col) = if kept {
                ("✔", ODDS_GOOD)
            } else if reached {
                ("×", theme::TEXT_DIM)
            } else if i == s.next && s.began {
                ("»", WHEN)
            } else {
                ("·", theme::TEXT_DIM)
            };
            let name = if reached || kept {
                st.name.clone()
            } else {
                format!("{} ({hour})", st.name)
            };
            row(ui, mark, col, &name, &what);
        }
    });
    ui.label(
        RichText::new(
            "The meadow was common from the hay harvest to Candlemas, then in defence till \
             Lammas, every beast off it and the gaps stopped; lambs died in numbers in the \
             fold, and shepherds were paid in wages, grain and lambs (Eynsham 1369 and \
             Shifford, after Vinogradoff; Yatesbury 1309 and the bishop of Winchester's manors \
             1235, VCH Wilts iv; Jean de Brie 1379).",
        )
        .italics()
        .size(11.5)
        .color(theme::TEXT_DIM),
    );
    if !s.notes.is_empty() {
        ui.add_space(4.0);
        for n in s.notes.iter().rev().take(4) {
            ui.label(RichText::new(n).size(11.5).color(theme::TEXT_DIM));
        }
    }
}

/// Lady Day and Easter (Round 78): the spring field strip by strip (the poor house's strip
/// sown or bare, the harrow, the rooks on whatever seed lies on top), the Easter eggs house by
/// house, and the stations from the sowing to the Easter court.
fn ld_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::lady_day::{LadyDay, asking, defs, reeve};
    let Some(s) = world.get_resource::<LadyDay>().cloned() else {
        return;
    };
    let d = defs(world);
    if d.is_empty() || (!s.asked && !s.began && !s.ended && !asking(world)) {
        return;
    }
    let reeve = reeve(world);
    ui.add_space(8.0);
    let top = ui
        .vertical(|ui| heading(ui, "Lady Day and Easter"))
        .response;
    if tab.scroll_to.as_deref() == Some("lady_day") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let ink = Color32::from_rgb(0xe2, 0xe0, 0xd2);
    let soil = Color32::from_rgb(0x6a, 0x4e, 0x34);
    let sprout = Color32::from_rgb(0x7c, 0xa0, 0x4c);
    let seed_col = Color32::from_rgb(0xd8, 0xc8, 0x8a);
    let rook = Color32::from_rgb(0x18, 0x18, 0x1c);
    let harrow_col = Color32::from_rgb(0xa8, 0x8a, 0x5a);
    let shell = Color32::from_rgb(0xec, 0xe2, 0xc8);
    let frame = |fill: Color32, edge: Color32| {
        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, edge))
            .inner_margin(egui::Margin::same(8))
            .corner_radius(4.0)
    };
    let pill = |ui: &mut egui::Ui, text: &str, col: Color32| {
        egui::Frame::new()
            .fill(col.gamma_multiply(0.18))
            .stroke(egui::Stroke::new(1.0, col))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .corner_radius(8.0)
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(RichText::new(text).size(11.5).strong().color(col))
                        .wrap_mode(egui::TextWrapMode::Extend),
                );
            });
    };
    let row = |ui: &mut egui::Ui, mark: &str, col: Color32, who: &str, words: &str| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(mark).size(12.0).color(col));
            if !who.is_empty() {
                ui.label(RichText::new(who).size(12.0).strong().color(SPEAKER));
            }
            ui.label(RichText::new(words).size(12.0).color(ink));
        });
    };
    frame(
        Color32::from_rgb(0x12, 0x10, 0x0c),
        Color32::from_rgb(0x74, 0x5a, 0x3c),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("The spring sowing")
                    .strong()
                    .size(14.0)
                    .color(SPEAKER),
            );
            ui.label(
                RichText::new("oats and barley, the etch corn, and eggs at Easter")
                    .size(12.5)
                    .color(ink),
            );
        });
        ui.horizontal_wrapped(|ui| {
            match s.field() {
                "sown" => pill(ui, "the field sown", ODDS_GOOD),
                "thin" => pill(ui, "the field sown thin", ODDS_BAD),
                _ if s.asked => pill(ui, "you said you'd help", sprout),
                _ => pill(ui, "the hayward is asking", theme::TEXT_DIM),
            }
            let seed = match s.seed.as_str() {
                "lent" => Some(("seed lent on your word", ODDS_GOOD)),
                "bought" => Some(("a bushel bought", ODDS_GOOD)),
                "told" => Some(("sown, and amerced", WHEN)),
                "unsown" | "passed" => Some(("a strip unsown", ODDS_BAD)),
                "seen" => Some(("a strip with no seed", WHEN)),
                _ => None,
            };
            let harrow = match s.harrow.as_str() {
                "lent" => Some(("the horse lent", ODDS_GOOD)),
                "hired" => Some(("a hired horse", ODDS_GOOD)),
                "hand" | "passed" => Some(("harrowed by hand", ODDS_BAD)),
                "seen" => Some(("no horse lent", WHEN)),
                _ => None,
            };
            let crows = match s.crows.as_str() {
                "slung" => Some(("the rooks slung off", ODDS_GOOD)),
                "paid" => Some(("the crow-keeper paid", ODDS_GOOD)),
                "missed" | "left" | "passed" => Some(("the rooks fed", ODDS_BAD)),
                "seen" => Some(("rooks on the seed", WHEN)),
                _ => None,
            };
            let eggs = match s.eggs.as_str() {
                "given" => Some(("the eggs made good", ODDS_GOOD)),
                "pleaded" => Some(("the eggs till Michaelmas", ODDS_GOOD)),
                "distrained" | "passed" => Some(("a pot taken for eggs", ODDS_BAD)),
                "seen" => Some(("eggs short", WHEN)),
                _ => None,
            };
            for (t, c) in [seed, harrow, crows, eggs].into_iter().flatten() {
                pill(ui, t, c);
            }
            pill(ui, &format!("reeve: {reeve}"), sprout);
        });
        ui.label(
            RichText::new(format!(
                "Lady Day, day {}: the sowing at {} with {}, the boon harrow at {}, the rooks at \
                 {}; Easter, day {}, the eggs under the oak at {}.",
                d.day,
                engine_script::case::hour_words(d.h("sow", 8.0)),
                d.hayward,
                engine_script::case::hour_words(d.h("harrow", 9.0)),
                engine_script::case::hour_words(d.h("crows", 11.0)),
                d.easter(),
                engine_script::case::hour_words(d.h("eggs", 10.0)),
            ))
            .size(12.0)
            .color(ink),
        );
        // The spring field as strips: the poor house's strip second, bare or sown; seed on top
        // where the harrow didn't cover it; rooks on it while nobody keeps them off.
        ui.add_space(6.0);
        let w = ui.available_width().min(360.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 70.0), egui::Sense::hover());
        let p = ui.painter();
        let strips = 6;
        let sh = rect.height() / strips as f32;
        let harrowed = matches!(s.harrow.as_str(), "lent" | "hired");
        let bare_strip = matches!(s.seed.as_str(), "unsown" | "passed");
        let fed = matches!(s.crows.as_str(), "missed" | "left" | "passed");
        let rooks_on = s.crows == "seen" || fed;
        for k in 0..strips {
            let band = egui::Rect::from_min_size(
                egui::pos2(rect.left(), rect.top() + sh * k as f32),
                egui::vec2(rect.width(), sh - 1.5),
            );
            p.rect_filled(
                band,
                1.5,
                soil.gamma_multiply(if k % 2 == 0 { 0.8 } else { 0.65 }),
            );
            let sown = !(k == 1 && bare_strip) && s.began;
            for j in 0..24 {
                let x = band.left() + 6.0 + (band.width() - 12.0) * j as f32 / 23.0;
                let y = band.center().y + if j % 2 == 0 { -1.5 } else { 1.5 };
                // Where the rooks fed, two seeds in three are gone.
                if !sown || fed && j % 3 != 0 {
                    continue;
                }
                if s.ended {
                    p.line_segment(
                        [egui::pos2(x, y + 2.0), egui::pos2(x, y - 2.0)],
                        egui::Stroke::new(1.0, sprout),
                    );
                } else if !harrowed {
                    p.circle_filled(egui::pos2(x, y), 1.2, seed_col);
                }
            }
            if k == 1 && bare_strip {
                p.text(
                    band.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("{}'s strip, unsown", d.poor),
                    egui::FontId::proportional(10.0),
                    theme::TEXT_DIM,
                );
            }
        }
        if !s.harrow.is_empty() && s.harrow != "seen" {
            // The harrow left at the field's end: a frame with its tines.
            let h = egui::Rect::from_min_size(
                egui::pos2(rect.right() - 26.0, rect.top() + 4.0),
                egui::vec2(20.0, 20.0),
            );
            p.rect_stroke(
                h,
                0.0,
                egui::Stroke::new(1.5, harrow_col),
                egui::StrokeKind::Inside,
            );
            for t in 1..4 {
                let x = h.left() + 5.0 * t as f32;
                p.line_segment(
                    [egui::pos2(x, h.top()), egui::pos2(x, h.bottom())],
                    egui::Stroke::new(1.0, harrow_col),
                );
            }
        }
        if rooks_on {
            for k in 0..9 {
                let x = rect.left() + 30.0 + (k * 37 % 280) as f32;
                let y = rect.top() + 10.0 + (k * 23 % 50) as f32;
                let c = egui::pos2(x.min(rect.right() - 10.0), y);
                p.line_segment(
                    [c + egui::vec2(-4.0, -2.0), c],
                    egui::Stroke::new(1.6, rook),
                );
                p.line_segment([c, c + egui::vec2(4.0, -2.0)], egui::Stroke::new(1.6, rook));
            }
        }
        // The Easter eggs: a score a house, the short house's hollow where the fox had them.
        if !s.eggs.is_empty() {
            ui.add_space(4.0);
            let houses: Vec<&str> = d
                .houses
                .iter()
                .map(String::as_str)
                .chain([d.short_house.as_str()])
                .collect();
            let due = d.eggs() as usize;
            let have = due.saturating_sub(d.short as usize);
            for who in houses {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(6.0 * due as f32 + 4.0, 12.0),
                        egui::Sense::hover(),
                    );
                    let p = ui.painter();
                    for k in 0..due {
                        let c = egui::pos2(rect.left() + 4.0 + 6.0 * k as f32, rect.center().y);
                        let r = egui::Rect::from_center_size(c, egui::vec2(4.0, 5.4));
                        let made_good = who == d.short_house && s.eggs == "given";
                        if who != d.short_house || k < have || made_good {
                            p.rect_filled(
                                r,
                                2.0,
                                shell.gamma_multiply(if k >= have && made_good {
                                    0.7
                                } else {
                                    1.0
                                }),
                            );
                        } else {
                            p.rect_stroke(
                                r,
                                2.0,
                                egui::Stroke::new(1.0, theme::TEXT_DIM),
                                egui::StrokeKind::Inside,
                            );
                        }
                    }
                    ui.label(RichText::new(who).size(11.0).color(theme::TEXT_DIM));
                });
            }
            ui.label(
                RichText::new(format!(
                    "{} pays the rental penny: no hens at the saddler's",
                    d.penny_house
                ))
                .size(11.5)
                .color(theme::TEXT_DIM),
            );
        }
        // The stations as a track.
        ui.add_space(6.0);
        let n = d.stations.len().max(1);
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 22.0), egui::Sense::hover());
        let p = ui.painter();
        let x_of = |i: usize| {
            rect.left() + 11.0 + (rect.width() - 22.0) * i as f32 / (n.max(2) - 1) as f32
        };
        let y = rect.center().y;
        p.line_segment(
            [egui::pos2(x_of(0), y), egui::pos2(x_of(n - 1), y)],
            egui::Stroke::new(2.0, Color32::from_rgb(0x40, 0x34, 0x24)),
        );
        for (i, st) in d.stations.iter().enumerate() {
            let c = egui::pos2(x_of(i), y);
            let reached = s.reached.contains(&st.id);
            let kept = s.kept.contains(&st.id);
            if reached {
                if i > 0 {
                    p.line_segment(
                        [egui::pos2(x_of(i - 1), y), c],
                        egui::Stroke::new(2.0, sprout.gamma_multiply(0.7)),
                    );
                }
                p.circle_filled(
                    c,
                    7.0,
                    if kept {
                        sprout
                    } else {
                        Color32::from_rgb(0x50, 0x48, 0x3c)
                    },
                );
            } else {
                p.circle_filled(c, 7.0, Color32::from_rgb(0x18, 0x14, 0x10));
                let next = i == s.next;
                p.circle_stroke(
                    c,
                    7.0,
                    egui::Stroke::new(
                        if next { 2.0 } else { 1.0 },
                        if next { WHEN } else { theme::TEXT_DIM },
                    ),
                );
            }
        }
    });
    // Station by station.
    ui.add_space(6.0);
    frame(
        Color32::from_rgb(0x12, 0x10, 0x0c),
        Color32::from_rgb(0x5a, 0x4a, 0x38),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new("Station by station")
                .strong()
                .size(14.0)
                .color(SPEAKER),
        );
        for (i, st) in d.stations.iter().enumerate() {
            let reached = s.reached.contains(&st.id);
            let kept = s.kept.contains(&st.id);
            let hour = engine_script::case::hour_words(st.h);
            let what: String = match st.kind.as_str() {
                "sow" => match s.seed.as_str() {
                    "lent" => format!("{}'s strip sown with seed lent on your word", d.poor),
                    "bought" => format!("you bought {} a bushel of seed", d.poor),
                    "told" => format!("{}'s strip sown from the granary, and amerced", d.poor),
                    "unsown" | "passed" => format!("{}'s strip left unsown", d.poor),
                    _ => "four bushels of oats to the acre".into(),
                },
                "harrow" => match s.harrow.as_str() {
                    "lent" => format!("{}'s horse drew it", d.horse_owner),
                    "hired" => format!("you hired {}'s horse", d.stable),
                    "hand" | "passed" => "raked by hand, the seed lying bare".into(),
                    _ => "the harrow behind the sower".into(),
                },
                "crows" => match s.crows.as_str() {
                    "slung" => "you kept them off with the sling".into(),
                    "paid" => format!("you paid {} for the week", d.crow_keeper),
                    "missed" | "left" | "passed" => "the rooks had the seed".into(),
                    _ => format!("{} asleep under the hedge", d.crow_keeper),
                },
                "eggs" => match s.eggs.as_str() {
                    "given" => format!("you made {}'s score good", d.short_house),
                    "pleaded" => format!("{}'s eggs let stand till Michaelmas", d.short_house),
                    "distrained" | "passed" => {
                        format!("{}'s pot taken for the eggs", d.short_house)
                    }
                    _ => "a score of eggs a house".into(),
                },
                _ => String::new(),
            };
            let (mark, col) = if kept {
                ("✔", ODDS_GOOD)
            } else if reached {
                ("×", theme::TEXT_DIM)
            } else if i == s.next && s.began {
                ("»", WHEN)
            } else {
                ("·", theme::TEXT_DIM)
            };
            let name = if reached || kept {
                st.name.clone()
            } else {
                format!("{} ({hour})", st.name)
            };
            row(ui, mark, col, &name, &what);
        }
    });
    ui.label(
        RichText::new(
            "The spring or etch corn was sown with customary harrowing services, the hayward \
             over the sowers and harrowers, a slinger behind the harrow keeping the crows off; \
             at Easter the tenants brought eggs, and a rental penny (VCH Wilts iv; Walter of \
             Henley c.1275; Luttrell Psalter f.171; Rochester c.1235).",
        )
        .italics()
        .size(11.5)
        .color(theme::TEXT_DIM),
    );
    if !s.notes.is_empty() {
        ui.add_space(4.0);
        for n in s.notes.iter().rev().take(4) {
            ui.label(RichText::new(n).size(11.5).color(theme::TEXT_DIM));
        }
    }
}

/// The shrine ale (Round 71): the roof and what is in hand toward it, the houses asked, the
/// day on the green (the barrels, the King, the games, the football), the King's box, the
/// count.
fn sa_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::shrine_ale::{ShrineAle, asking, defs, short_chits};
    let Some(s) = world.get_resource::<ShrineAle>().cloned() else {
        return;
    };
    let d = defs(world);
    if d.is_empty() || (!s.began && s.asked.is_empty() && !s.opened && !asking(world)) {
        return;
    }
    ui.add_space(8.0);
    let top = ui.vertical(|ui| heading(ui, "The shrine ale")).response;
    if tab.scroll_to.as_deref() == Some("shrine_ale") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let ink = Color32::from_rgb(0xe6, 0xdc, 0xc8);
    let malt = Color32::from_rgb(0xd8, 0xa8, 0x5a);
    let leaf = Color32::from_rgb(0x8c, 0xc0, 0x6a);
    let frame = |fill: Color32, edge: Color32| {
        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, edge))
            .inner_margin(egui::Margin::same(8))
            .corner_radius(4.0)
    };
    let pill = |ui: &mut egui::Ui, text: &str, col: Color32| {
        egui::Frame::new()
            .fill(col.gamma_multiply(0.18))
            .stroke(egui::Stroke::new(1.0, col))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .corner_radius(8.0)
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(RichText::new(text).size(11.5).strong().color(col))
                        .wrap_mode(egui::TextWrapMode::Extend),
                );
            });
    };
    let row = |ui: &mut egui::Ui, mark: &str, col: Color32, who: &str, words: &str| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(mark).size(12.0).color(col));
            if !who.is_empty() {
                ui.label(RichText::new(who).size(12.0).strong().color(SPEAKER));
            }
            ui.label(RichText::new(words).size(12.0).color(ink));
        });
    };
    // The roof: what is in hand toward it, as a bar.
    let so_far = s.so_far(&d);
    frame(
        Color32::from_rgb(0x14, 0x12, 0x0c),
        Color32::from_rgb(0x8a, 0x74, 0x46),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("The shrine's roof")
                    .strong()
                    .size(14.0)
                    .color(SPEAKER),
            );
            ui.label(
                RichText::new(format!(
                    "lets the rain in on the altar; the thatcher wants {} chits",
                    d.roof
                ))
                .size(12.5)
                .color(ink),
            );
        });
        ui.horizontal_wrapped(|ui| {
            let (t, c) = match (s.counted, s.roof.as_str()) {
                (true, "mended") => ("counted: the roof paid for", ODDS_GOOD),
                (true, _) => ("counted: half a roof", ODDS_BAD),
                _ if s.opened => ("the ale open on the green", malt),
                _ => ("gathering for the ale", WHEN),
            };
            pill(ui, t, c);
        });
        ui.label(
            RichText::new(format!(
                "On the green on day {}, {} to {}; the wardens {}.",
                d.day,
                engine_script::case::hour_words(d.open_h()),
                engine_script::case::hour_words(d.close_h()),
                d.wardens.join(" and ")
            ))
            .size(12.0)
            .color(ink),
        );
        ui.add_space(4.0);
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 16.0), egui::Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, 3.0, Color32::from_rgb(0x2a, 0x24, 0x1a));
        let part = |n: u64| (n as f32 / d.roof.max(1) as f32).min(1.0) * rect.width();
        let mut x = rect.left();
        for (n, col) in [
            (s.pence, Color32::from_rgb(0xc8, 0xb0, 0x70)),
            (s.takings(&d), malt),
            (s.fees, Color32::from_rgb(0x9a, 0x8a, 0xc8)),
            (
                if s.counted {
                    s.total.saturating_sub(s.pence + s.takings(&d) + s.fees)
                } else {
                    s.handed_chits
                },
                leaf,
            ),
        ] {
            let wpx = part(n).min(rect.right() - x);
            if wpx > 0.0 {
                p.rect_filled(
                    egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(wpx, 16.0)),
                    2.0,
                    col,
                );
                x += wpx;
            }
        }
        p.rect_stroke(
            rect,
            3.0,
            egui::Stroke::new(1.0, Color32::from_rgb(0x8a, 0x74, 0x46)),
            egui::StrokeKind::Inside,
        );
        ui.label(
            RichText::new(format!(
                "{so_far} of {} chits: {} pence from the houses, {} from the ale, {} from the \
                 games, {} from the King's box",
                d.roof,
                s.pence,
                s.takings(&d),
                s.fees,
                if s.counted {
                    s.total.saturating_sub(s.pence + s.takings(&d) + s.fees)
                } else {
                    s.handed_chits
                }
            ))
            .size(11.5)
            .color(theme::TEXT_DIM),
        );
    });
    // Round the houses.
    ui.add_space(6.0);
    frame(
        Color32::from_rgb(0x12, 0x10, 0x0c),
        Color32::from_rgb(0x6a, 0x5a, 0x3a),
    )
    .show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new("Round the houses for malt and pence")
                .strong()
                .size(14.0)
                .color(SPEAKER),
        );
        for h in &d.houses {
            let (mark, col, words) = if s.refused.contains(&h.who) {
                ("×", ODDS_BAD, "gave nothing".to_string())
            } else if s.asked.contains(&h.who) {
                let w = match h.gives.as_str() {
                    "malt" => format!("a measure of malt ({} quarts more)", d.malt_quarts),
                    "more" => "three pence".to_string(),
                    _ => "a penny".to_string(),
                };
                ("✔", ODDS_GOOD, w)
            } else {
                ("·", theme::TEXT_DIM, "not asked".to_string())
            };
            row(ui, mark, col, &h.who, &words);
        }
        let (mark, col, words) = if s.bower {
            ("✔", leaf, "green boughs cut and the bower up on the green")
        } else if s.boughs_cut {
            ("·", leaf, "green boughs cut; bring them to the wardens")
        } else {
            (
                "·",
                theme::TEXT_DIM,
                "green boughs for the bower, at the woodline",
            )
        };
        row(ui, mark, col, "", words);
    });
    // The day on the green.
    if s.opened {
        ui.add_space(6.0);
        frame(
            Color32::from_rgb(0x10, 0x12, 0x0c),
            Color32::from_rgb(0x6a, 0x7a, 0x3a),
        )
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("The day on the green")
                    .strong()
                    .size(14.0)
                    .color(SPEAKER),
            );
            row(
                ui,
                "·",
                malt,
                "",
                &format!(
                    "{} quarts brewed: {} sold, {} to you, {} spilled, {} left",
                    d.brew(s.malt),
                    s.sold,
                    s.bought,
                    s.spilled,
                    s.left(&d)
                ),
            );
            match s.king.as_str() {
                "" => row(
                    ui,
                    "·",
                    theme::TEXT_DIM,
                    "",
                    "the King not named yet (noon)",
                ),
                "you" => row(
                    ui,
                    "»",
                    SPEAKER,
                    "",
                    "you are King of the ale, crowned with leaves",
                ),
                k => row(ui, "»", ink, k, "King of the ale"),
            }
            for (which, words) in [("butts", "at the butts"), ("ring", "in the ring")] {
                let Some(g) = d.game(which) else { continue };
                let result = if which == "butts" { &s.butts } else { &s.ring };
                let (mark, col, t) = match result.as_str() {
                    "won" => ("✔", ODDS_GOOD, format!("you beat {} {words}", g.rival)),
                    "lost" => ("×", ODDS_BAD, format!("{} beat you {words}", g.rival)),
                    _ => (
                        "·",
                        theme::TEXT_DIM,
                        format!(
                            "{words} from {}: a penny, {} chits to whoever beats {}",
                            engine_script::case::hour_words(g.h),
                            g.prize,
                            g.rival
                        ),
                    ),
                };
                row(ui, mark, col, "", &t);
            }
            let (mark, col, t) = match s.football.as_str() {
                "kicking" => ("!", WHEN, "football by the trestles"),
                "stopped" => ("✔", ODDS_GOOD, "you sent the football off the green"),
                "joined" => ("×", ODDS_BAD, "you kicked it, and the trestle went over"),
                "over" => ("×", ODDS_BAD, "the football put the trestle over"),
                _ => ("·", theme::TEXT_DIM, "the young, and their bladder ball"),
            };
            row(ui, mark, col, "", t);
        });
    }
    // The King's box.
    if s.king_you() {
        ui.add_space(6.0);
        frame(
            Color32::from_rgb(0x0e, 0x12, 0x10),
            Color32::from_rgb(0x4a, 0x7a, 0x5a),
        )
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("The King's box, round Halfbell")
                    .strong()
                    .size(14.0)
                    .color(SPEAKER),
            );
            for g in &d.gather.givers {
                let given = s.box_given.contains(&g.who);
                row(
                    ui,
                    if given { "✔" } else { "·" },
                    if given { ODDS_GOOD } else { theme::TEXT_DIM },
                    &g.who,
                    &if given {
                        format!("put {} in the box", g.gives)
                    } else {
                        "not asked".to_string()
                    },
                );
            }
            let (mark, col, t) = match s.handed.as_str() {
                "all" => (
                    "✔",
                    ODDS_GOOD,
                    format!("you handed in all {} chits", s.handed_chits),
                ),
                "short" => (
                    "×",
                    ODDS_BAD,
                    format!(
                        "you handed in {} and kept {}{}",
                        s.handed_chits,
                        s.kept,
                        if s.short_known {
                            "; Halfbell knew what it gave"
                        } else {
                            ""
                        }
                    ),
                ),
                _ => (
                    "·",
                    theme::TEXT_DIM,
                    format!(
                        "{} in the box; hand it to {} (or {} and keep the rest)",
                        s.box_chits,
                        d.warden(),
                        short_chits(&s)
                    ),
                ),
            };
            row(ui, mark, col, "", &t);
        });
    }
    ui.label(
        RichText::new(
            "Churchwardens paid for the church's fabric with ales: malt and pence gathered, \
             ale sold on the green with games, a bower of green boughs and a King for the day \
             (Berkshire churchwardens' accounts; the Robin Hood ales, Exeter 1426-27). Edward \
             III had men shoot at the butts on holy days and forbade football in 1363.",
        )
        .italics()
        .size(11.5)
        .color(theme::TEXT_DIM),
    );
    if !s.notes.is_empty() {
        ui.add_space(4.0);
        for n in s.notes.iter().rev().take(4) {
            ui.label(RichText::new(n).size(11.5).color(theme::TEXT_DIM));
        }
    }
}

/// The healer's book (what they found, the cures and their terms, what the player caught) and
/// the beast (its nights: who saw who it was and what they did with it, who saw a beast; the
/// hunt and its purse; the bitten).
fn sick_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::case::hour_words;
    use engine_script::sick::{Sick, and_list, id_words};
    let Some(s) = world.get_resource::<Sick>().cloned() else {
        return;
    };
    let defs = world
        .get_resource::<engine_script::quest_world::StoryWorld>()
        .map(|w| w.sick.clone())
        .unwrap_or_default();
    if defs.is_empty()
        || (s.look.is_none()
            && s.last_look.is_none()
            && s.cures.is_empty()
            && s.nights.is_empty()
            && s.bites.is_empty())
    {
        return;
    }
    let now = engine_script::quest_world::game_hours(world);
    ui.add_space(8.0);
    let top = ui
        .vertical(|ui| heading(ui, "The healer and the beast"))
        .response;
    if tab.scroll_to.as_deref() == Some("sick") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let ink = Color32::from_rgb(0xe6, 0xdc, 0xc8);
    let herb = Color32::from_rgb(0x9c, 0xc8, 0x84);
    let blood = Color32::from_rgb(0xd0, 0x4a, 0x4a);
    let when = |h: f64| {
        let d = (now / 24.0).floor() - (h / 24.0).floor();
        let day = match d as i64 {
            i64::MIN..=0 => String::new(),
            1 => "yesterday ".to_string(),
            n => format!("{n} days ago "),
        };
        format!("{day}{}", hour_words(h.rem_euclid(24.0)))
    };
    let panel = egui::Frame::new()
        .fill(Color32::from_rgb(0x12, 0x18, 0x12))
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x5a, 0x7a, 0x48)))
        .inner_margin(egui::Margin::same(8))
        .corner_radius(4.0);
    let healer = defs.healers.first().cloned().unwrap_or_default();
    if s.look.is_some() || s.last_look.is_some() || !s.cures.is_empty() || !s.caught.is_empty() {
        panel.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("{}'s book", healer.who))
                        .strong()
                        .size(15.0)
                        .color(SPEAKER),
                );
                let n = s.cures.len();
                let cures = if n == 1 { "cure" } else { "cures" };
                ui.label(RichText::new(format!("{n} {cures}")).color(theme::TEXT_DIM));
                let owed = s.owed("");
                if owed > 0 {
                    ui.label(RichText::new(format!("\u{00b7} {owed} owed")).color(WHEN));
                }
                if s.defaulted {
                    ui.label(RichText::new("\u{00b7} no more trust").color(ODDS_BAD));
                }
            });
            ui.label(
                RichText::new(format!(
                    "Half now and the rest in {} days (Bologna, 1326); for nothing under {} \
                     chits, once a month; what comes back within the week mended again for \
                     nothing. The blood is past every healer's jars.",
                    healer.credit().round(),
                    healer.poor()
                ))
                .italics()
                .color(theme::TEXT_DIM),
            );
            if let Some(l) = s.look.as_ref().or(s.last_look.as_ref()) {
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(
                        RichText::new(format!("{} looked the player over", l.healer))
                            .strong()
                            .color(ink),
                    );
                    ui.label(RichText::new(when(l.h)).size(11.5).color(WHEN));
                });
                if !l.refused.is_empty() {
                    ui.label(RichText::new(&l.refused).color(ODDS_BAD));
                }
                // Each thing found as a chip: what it is, what it costs, whether it shows.
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    for a in l.can.iter().chain(l.cannot.iter()) {
                        let mendable = l.can.iter().any(|c| c.id == a.id);
                        let (fill, edge, tail) = if a.blood {
                            (
                                Color32::from_rgb(0x3a, 0x12, 0x12),
                                blood,
                                "in the blood".to_string(),
                            )
                        } else if !mendable {
                            (
                                Color32::from_rgb(0x2a, 0x26, 0x18),
                                WHEN,
                                if a.cures.is_empty() {
                                    "no cure known".to_string()
                                } else {
                                    format!("wants {}", a.cures)
                                },
                            )
                        } else if a.relapse {
                            (
                                Color32::from_rgb(0x14, 0x26, 0x2a),
                                SPOT_COOL,
                                "back again: free".to_string(),
                            )
                        } else {
                            (
                                Color32::from_rgb(0x16, 0x2a, 0x16),
                                herb,
                                format!("{} chits", a.chits),
                            )
                        };
                        egui::Frame::new()
                            .fill(fill)
                            .stroke(egui::Stroke::new(1.0, edge))
                            .inner_margin(egui::Margin::symmetric(6, 3))
                            .corner_radius(9.0)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    let dot = if a.shown || a.blood || !mendable {
                                        "\u{25cf}"
                                    } else {
                                        "\u{25cb}"
                                    };
                                    ui.label(RichText::new(dot).color(edge));
                                    ui.label(RichText::new(&a.name).strong().color(ink));
                                    ui.label(RichText::new(tail).size(11.5).color(edge));
                                });
                            });
                    }
                });
                if !l.can.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(
                            RichText::new(format!("asks {} chits", l.price))
                                .strong()
                                .color(ink),
                        );
                        ui.label(
                            RichText::new(format!(
                                "\u{00b7} half now {} \u{00b7} the player has {}",
                                l.half(),
                                l.have
                            ))
                            .color(theme::TEXT_DIM),
                        );
                        if l.can.iter().any(|a| !a.shown) {
                            ui.label(
                                RichText::new("\u{00b7} \u{25cb} found before it shows")
                                    .color(SPOT_COOL),
                            );
                        }
                    });
                }
            }
            if !s.cures.is_empty() {
                ui.separator();
                for c in s.cures.iter().rev().take(5) {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(RichText::new(when(c.h)).size(11.5).color(WHEN));
                        ui.label(RichText::new(and_list(&c.names)).strong().color(herb));
                        let (t, col) = match c.how.as_str() {
                            "paid" => (format!("paid {}", c.paid), ink),
                            "half" if c.settled => {
                                (format!("half now, the rest paid: {}", c.paid), ODDS_GOOD)
                            }
                            "half" if c.defaulted => {
                                (format!("{} now, {} never paid", c.paid, c.owed), ODDS_BAD)
                            }
                            "half" => (
                                format!(
                                    "{} now, {} owed, due {}",
                                    c.paid,
                                    c.owed,
                                    engine_script::sick::due_words(c.due_h, now)
                                ),
                                WHEN,
                            ),
                            "charity" => ("for nothing: poor".to_string(), SPOT_COOL),
                            _ => ("again, for nothing".to_string(), SPOT_COOL),
                        };
                        ui.label(RichText::new(format!("\u{00b7} {t}")).color(col));
                    });
                }
            }
            if !s.caught.is_empty() {
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new("Caught").strong().color(ink));
                    for c in s.caught.iter().rev().take(6) {
                        let (t, col) = if c.ended_h > 0.0 {
                            (format!("{} ({})", id_words(&c.id), c.how), theme::TEXT_DIM)
                        } else if c.shown_h > 0.0 {
                            (format!("{} (shows)", id_words(&c.id)), WHEN)
                        } else {
                            (format!("{} (not yet showing)", id_words(&c.id)), SPOT_COOL)
                        };
                        ui.label(RichText::new(format!("\u{00b7} {t}")).color(col));
                    }
                });
            }
        });
    }
    if !s.nights.is_empty() || !s.bites.is_empty() {
        ui.add_space(6.0);
        let night_panel = egui::Frame::new()
            .fill(Color32::from_rgb(0x10, 0x10, 0x18))
            .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x70, 0x40, 0x48)))
            .inner_margin(egui::Margin::same(8))
            .corner_radius(4.0);
        night_panel.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("The beast in the lanes")
                        .strong()
                        .size(15.0)
                        .color(SPEAKER),
                );
                ui.label(
                    RichText::new(match s.nights.len() {
                        1 => "1 night out".to_string(),
                        n => format!("{n} nights out"),
                    })
                    .color(theme::TEXT_DIM),
                );
                if s.named {
                    ui.label(
                        RichText::new(format!("\u{00b7} named the beast by {}", s.named_by))
                            .strong()
                            .color(blood),
                    );
                }
            });
            ui.label(
                RichText::new(format!(
                    "Within {} m when it comes they see whose face it had; within {} m they see a \
                     beast. Told at the morning bell; a chit a house for its head (Scotland, \
                     1457); the watch walks {} nights.",
                    engine_script::sick::KNOW_M,
                    engine_script::sick::SAW_M,
                    defs.nights()
                ))
                .italics()
                .color(theme::TEXT_DIM),
            );
            let choice_col = |c: &str| match c {
                "kept" => ODDS_GOOD,
                "paid" => SPOT_COOL,
                "asks" => WHEN,
                _ => blood,
            };
            if let Some(n) = s.nights.last() {
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new(when(n.from_h)).size(11.5).color(WHEN));
                    let place = engine_script::sick::where_words(world, &n.place);
                    ui.label(
                        RichText::new(format!(
                            "the beast {} {place}",
                            if n.forced {
                                "forced out by the moon"
                            } else {
                                "let out"
                            }
                        ))
                        .strong()
                        .color(ink),
                    );
                    let t = if n.to_h <= 0.0 {
                        "out now".to_string()
                    } else if n.told {
                        format!("told at the cross {}", when(n.tell_h))
                    } else {
                        format!("to be told {}", when(n.tell_h))
                    };
                    ui.label(RichText::new(format!("\u{00b7} {t}")).color(WHEN));
                });
                // The rings: those near enough to see who, those who saw a beast.
                let w = ui.available_width().min(340.0);
                let h = 176.0;
                let (rect, _) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
                let p = ui.painter_at(rect);
                let c = egui::pos2(rect.left() + w * 0.5, rect.top() + h * 0.5 + 6.0);
                let r_know = 34.0;
                let r_saw = 70.0;
                p.circle_filled(c, r_saw, Color32::from_rgb(0x1c, 0x18, 0x24));
                p.circle_stroke(c, r_saw, egui::Stroke::new(1.0, WHEN));
                p.circle_filled(c, r_know, Color32::from_rgb(0x30, 0x16, 0x1c));
                p.circle_stroke(c, r_know, egui::Stroke::new(1.0, blood));
                p.circle_filled(c, 6.0, blood);
                p.text(
                    c + egui::vec2(0.0, 9.0),
                    egui::Align2::CENTER_TOP,
                    "the beast",
                    egui::FontId::proportional(10.5),
                    ink,
                );
                // Those who knew down the left, those who only saw down the right: names never
                // meet.
                let place = |list: &[String], r: f32, mid: f32| -> Vec<(String, egui::Pos2)> {
                    let n = list.len();
                    let spread = if n > 3 { 2.4 } else { 0.8 * n as f32 };
                    list.iter()
                        .enumerate()
                        .map(|(i, w)| {
                            let t = if n > 1 {
                                i as f32 / (n - 1) as f32 - 0.5
                            } else {
                                0.0
                            };
                            let a = mid + spread * t;
                            (w.clone(), c + egui::vec2(a.cos() * r, a.sin() * r))
                        })
                        .collect()
                };
                let only_saw: Vec<String> = n
                    .saw
                    .iter()
                    .filter(|w| !n.knew.contains(w))
                    .cloned()
                    .collect();
                for (who, at) in place(&n.knew, r_know, std::f32::consts::PI) {
                    let choice = s
                        .knowers
                        .iter()
                        .rev()
                        .find(|k| k.who == who && k.night == n.id)
                        .map(|k| k.choice.clone())
                        .unwrap_or_default();
                    let col = if choice.is_empty() {
                        ink
                    } else {
                        choice_col(&choice)
                    };
                    p.circle_filled(at, 4.5, col);
                    let right = at.x >= c.x;
                    p.text(
                        at + egui::vec2(if right { 7.0 } else { -7.0 }, 0.0),
                        if right {
                            egui::Align2::LEFT_CENTER
                        } else {
                            egui::Align2::RIGHT_CENTER
                        },
                        if choice.is_empty() {
                            who.clone()
                        } else {
                            format!("{who} ({choice})")
                        },
                        egui::FontId::proportional(11.0),
                        col,
                    );
                }
                for (who, at) in place(&only_saw, r_saw, 0.0) {
                    p.circle_filled(at, 3.5, WHEN);
                    let right = at.x >= c.x;
                    p.text(
                        at + egui::vec2(if right { 6.0 } else { -6.0 }, 0.0),
                        if right {
                            egui::Align2::LEFT_CENTER
                        } else {
                            egui::Align2::RIGHT_CENTER
                        },
                        who,
                        egui::FontId::proportional(10.5),
                        theme::TEXT_DIM,
                    );
                }
                p.text(
                    rect.left_top() + egui::vec2(2.0, 2.0),
                    egui::Align2::LEFT_TOP,
                    format!("{} m: saw who it was", engine_script::sick::KNOW_M),
                    egui::FontId::proportional(10.0),
                    blood,
                );
                p.text(
                    rect.left_top() + egui::vec2(2.0, 15.0),
                    egui::Align2::LEFT_TOP,
                    format!("{} m: saw a beast", engine_script::sick::SAW_M),
                    egui::FontId::proportional(10.0),
                    WHEN,
                );
            }
            for k in s.knowers.iter().rev().take(4) {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new(&k.who).strong().color(ink));
                    let t = match k.choice.as_str() {
                        "kept" => "saw the player turn, and keeps it".to_string(),
                        "asks" => format!("saw the player turn, and asks {} chits", k.price),
                        "paid" => format!("was paid {} chits to have seen nothing", k.price),
                        _ => "saw the player turn, and told the reeve".to_string(),
                    };
                    ui.label(RichText::new(t).color(choice_col(&k.choice)));
                    if k.came && k.choice == "kept" {
                        ui.label(RichText::new("\u{00b7} came to say so").color(theme::TEXT_DIM));
                    }
                });
            }
            if let Some(hu) = &s.hunt {
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let title = if hu.kind == "marks" {
                        "The watch for the bitten".to_string()
                    } else {
                        format!("The hunt: {} chits for its head", hu.purse)
                    };
                    ui.label(RichText::new(title).strong().color(ink));
                    if hu.kind != "marks" {
                        ui.label(
                            RichText::new(format!(
                                "\u{00b7} {} houses at {} each",
                                hu.houses,
                                defs.penny()
                            ))
                            .color(theme::TEXT_DIM),
                        );
                    }
                    let (t, col) = if hu.paid {
                        ("killed, and paid".to_string(), ODDS_GOOD)
                    } else if hu.slain {
                        ("killed: claim it of the reeve".to_string(), ODDS_GOOD)
                    } else if hu.over {
                        (
                            "the nights walked: it got away".to_string(),
                            theme::TEXT_DIM,
                        )
                    } else if hu.out {
                        (
                            format!("the watch is out ({} nights left)", hu.nights_left),
                            WHEN,
                        )
                    } else {
                        (format!("{} nights to walk", hu.nights_left), WHEN)
                    };
                    ui.label(RichText::new(format!("\u{00b7} {t}")).color(col));
                });
                // A pip a night: walked, out now, to come.
                let all = defs.nights().max(1);
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width().min(200.0), 16.0),
                    egui::Sense::hover(),
                );
                let p = ui.painter_at(rect);
                let walked = all.saturating_sub(hu.nights_left);
                for i in 0..all {
                    let x = rect.left() + 8.0 + i as f32 * 22.0;
                    let at = egui::pos2(x, rect.center().y);
                    if i < walked {
                        p.circle_filled(at, 5.0, WHEN);
                    } else if i == walked && hu.out {
                        p.circle_filled(at, 5.0, SPEAKER);
                        p.circle_stroke(at, 7.5, egui::Stroke::new(1.0, SPEAKER));
                    } else {
                        p.circle_stroke(at, 5.0, egui::Stroke::new(1.0, theme::TEXT_DIM));
                    }
                }
            }
            if !s.bites.is_empty() {
                ui.separator();
                for b in s.bites.iter().rev().take(3) {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(RichText::new(when(b.h)).size(11.5).color(WHEN));
                        ui.label(
                            RichText::new(format!("{} fed on in their sleep", b.target))
                                .strong()
                                .color(blood),
                        );
                        let t = if b.blew_over {
                            "blew over".to_string()
                        } else if b.found {
                            format!("found two marks, went to {}", healer.who)
                        } else {
                            "asleep still".to_string()
                        };
                        ui.label(RichText::new(format!("\u{00b7} {t}")).color(theme::TEXT_DIM));
                    });
                }
            }
            if !s.notes.is_empty() {
                ui.separator();
                for n in s.notes.iter().rev().take(4).rev() {
                    ui.label(RichText::new(n).size(11.5).color(theme::TEXT_DIM));
                }
            }
        });
    }
}

fn warrant_panel(ui: &mut egui::Ui, world: &mut World, tab: &mut StoryTab) {
    use engine_script::case::hour_words;
    use engine_script::warrant::Warrant;
    let Some(w) = world.get_resource::<Warrant>().cloned() else {
        return;
    };
    if w.entries.is_empty() && w.fenced.is_empty() && w.refused.is_empty() && w.notes.is_empty() {
        return;
    }
    let defs = world
        .get_resource::<engine_script::quest_world::StoryWorld>()
        .map(|s| s.warrant.clone())
        .unwrap_or_default();
    let book = defs.book("").cloned();
    let (voucher, how) = match &book {
        Some(b) => engine_script::warrant::voucher_for(world, b),
        None => (String::new(), String::new()),
    };
    ui.add_space(8.0);
    let top = ui.vertical(|ui| heading(ui, "The toll book")).response;
    if tab.scroll_to.as_deref() == Some("warrant") {
        top.scroll_to_me(Some(egui::Align::TOP));
        tab.scroll_to = None;
    }
    let ink = Color32::from_rgb(0xe8, 0xdc, 0xc0);
    let panel = egui::Frame::new()
        .fill(Color32::from_rgb(0x1c, 0x18, 0x10))
        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(0x9a, 0x7a, 0x44)))
        .inner_margin(egui::Margin::same(8))
        .corner_radius(4.0);
    panel.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            let keeper = book.as_ref().map(|b| b.keeper.clone()).unwrap_or_default();
            ui.label(
                RichText::new(format!("Kept by {keeper}"))
                    .strong()
                    .size(15.0)
                    .color(SPEAKER),
            );
            let (t, col) = match how.as_str() {
                "known" => ("the steward knows the player".to_string(), ODDS_GOOD),
                "vouched" => (format!("{voucher} warrants the player's goods"), SPOT_COOL),
                _ => ("nobody warrants the player's goods".to_string(), ODDS_BAD),
            };
            ui.label(RichText::new(t).color(col));
        });
        ui.label(
            RichText::new(
                "Buyer, seller, what, and who warranted it: the 1589 toll books made a seller \
                 bring a voucher who knew them, unless the toll-gatherer did.",
            )
            .italics()
            .color(theme::TEXT_DIM),
        );
        if !w.entries.is_empty() {
            ui.separator();
            // One wrapped row an entry: a grid of seven columns is wider than the side panel.
            let who = |s: &str| {
                if s == "player" {
                    "the player".to_string()
                } else {
                    s.to_string()
                }
            };
            for (i, e) in w.entries.iter().rev().take(8).enumerate() {
                if i > 0 {
                    ui.add_space(4.0);
                }
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(
                        RichText::new(hour_words(e.day_h.rem_euclid(24.0)))
                            .size(11.5)
                            .color(WHEN),
                    );
                    ui.label(RichText::new(who(&e.seller)).strong().color(ink));
                    if !e.fenced_from.is_empty() {
                        ui.label(
                            RichText::new(format!("(bought of {})", who(&e.fenced_from)))
                                .color(ODDS_BAD),
                        );
                    }
                    let what = if e.count > 1 {
                        format!("{} \u{00d7}{}", e.words, e.count)
                    } else {
                        e.words.clone()
                    };
                    ui.label(RichText::new(format!("sold {what} to")).color(theme::TEXT_DIM));
                    ui.label(RichText::new(who(&e.buyer)).strong().color(ink));
                    ui.label(
                        RichText::new(format!("for {} chits", e.price)).color(theme::TEXT_DIM),
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.add_space(12.0);
                    if e.voucher.is_empty() {
                        ui.label(RichText::new("known to the steward").color(theme::TEXT_DIM));
                    } else {
                        ui.label(
                            RichText::new(format!("warranted by {}", e.voucher)).color(SPOT_COOL),
                        );
                    }
                    if e.traced {
                        let mut t = format!("\u{00b7} read back: names {}", who(&e.named));
                        if !e.charged.is_empty() {
                            t.push_str(", held");
                        }
                        ui.label(RichText::new(t).color(ODDS_BAD));
                    } else if !e.stolen_from.is_empty() {
                        ui.label(
                            RichText::new(format!("\u{00b7} stolen from {}", e.stolen_from))
                                .color(WHEN),
                        );
                    }
                });
            }
        }
        if !w.refused.is_empty() || !w.fenced.is_empty() || !w.vouchers.is_empty() {
            ui.separator();
            if !w.refused.is_empty() {
                ui.label(
                    RichText::new(format!(
                        "Refused: {}, a stranger's goods nobody warranted",
                        defs.goods(&w.refused)
                            .map(|g| g.words.clone())
                            .unwrap_or_else(|| w.refused.replace('_', " "))
                    ))
                    .color(ODDS_BAD),
                );
            }
            let fence = book.as_ref().map(|b| b.fence.clone()).unwrap_or_default();
            for f in &w.fenced {
                ui.label(
                    RichText::new(format!(
                        "{fence} bought {} of the player{}",
                        f.words,
                        if f.sold_on {
                            ", sold it on under the fence's name"
                        } else {
                            ", to sell on at the next bell"
                        }
                    ))
                    .color(WHEN),
                );
            }
            for v in &w.vouchers {
                ui.label(
                    RichText::new(format!("{} warrants the player's goods today", v.who))
                        .color(SPOT_COOL),
                );
            }
        }
        if !w.notes.is_empty() {
            ui.separator();
            for n in w.notes.iter().rev().take(4).rev() {
                ui.label(RichText::new(n).size(11.5).color(theme::TEXT_DIM));
            }
        }
    });
}
